<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import ControlSwitch from '@/components/ControlSwitch.vue'
import MemoryLearningGroup from '@/components/settings/MemoryLearningGroup.vue'
import { fetchApprovalPolicyStatus, type ApprovalEvaluation, type ApprovalPolicyStatus } from '@/api/approvalPolicy'
import { usePlatform } from '@/platform'
import { getTauriInvoke, isDesktopShell } from '@/utils/tauriBridge'

const { t } = useI18n()

// ── 开机自启动（**仅桌面壳可用**）──
// web 包没有 `@tauri-apps/api`（静态 import 会让 vite build 失败），所以走 utils/tauriBridge
// 的动态取法；拿不到 invoke 就说明当前是浏览器形态，入口直接不渲染（见模板 v-if）。
const desktopShell = isDesktopShell()
const tauriInvoke = getTauriInvoke()
const autostartOn = ref(false)
const autostartError = ref('')

// ── 内测调试入口（buildChannel === 'internal' 才渲染）──
// 公测包未启用 tauri/devtools，命令会如实返回错误，不做假成功。
const buildChannel = ref<'public' | 'internal'>('public')
const devToolsError = ref('')

async function loadBuildChannel() {
  try {
    const channel = await usePlatform().license.getBuildChannel?.()
    buildChannel.value = channel === 'internal' ? 'internal' : 'public'
  } catch {
    buildChannel.value = 'public'
  }
}

async function openDevTools() {
  if (!tauriInvoke) return
  devToolsError.value = ''
  try {
    await tauriInvoke('open_devtools')
  } catch (e) {
    devToolsError.value = e instanceof Error ? e.message : String(e)
  }
}

async function loadAutostart() {
  if (!tauriInvoke) return
  try {
    autostartOn.value = Boolean(await tauriInvoke('autostart_status'))
  } catch (e) {
    autostartError.value = e instanceof Error ? e.message : String(e)
  }
}

/**
 * 切换开机自启动。
 *
 * 两处刻意的"不撒谎"：
 * 1. 失败时回滚 UI 并**如实显示错误**（组策略会拦 HKCU Run 键，不能装成功）；
 * 2. 成功后**回读真值**（`autostart_status`）而不是直接相信"调用没报错就等于已生效"——
 *    注册表写入与查询是两条独立路径，回读才能证明确实写进去了。
 */
async function setAutostart(next: boolean) {
  if (!tauriInvoke) return
  autostartError.value = ''
  const previous = autostartOn.value
  autostartOn.value = next
  try {
    await tauriInvoke('autostart_set', { enabled: next })
    autostartOn.value = Boolean(await tauriInvoke('autostart_status'))
  } catch (e) {
    autostartOn.value = previous
    autostartError.value = e instanceof Error ? e.message : String(e)
  }
}

onMounted(() => {
  void loadAutostart()
  void loadBuildChannel()
  void loadApprovalPolicy()
})

// ── 审批策略观测面（guard.approval.policy，只读）──
// 与上面的审批轮询开关同属「审批」语义：开关决定聊天里怎么等审批，
// 这里回答「哪条规则在管我」。ok:false / 抛错都如实展示，不静默吞。
const policyStatus = ref<ApprovalPolicyStatus | null>(null)
const policyBusy = ref(false)
const policyError = ref('')
const probeTool = ref('')
const probeArgs = ref('')
const probeUnattended = ref(false)
const probeBusy = ref(false)
const probeError = ref('')
const evaluation = ref<ApprovalEvaluation | null>(null)

async function loadApprovalPolicy() {
  if (policyBusy.value) return
  policyBusy.value = true
  policyError.value = ''
  try {
    const data = await fetchApprovalPolicyStatus()
    if (!data || data.ok === false) {
      policyStatus.value = null
      policyError.value = `guard.approval.policy: ${data?.error || 'no data'}`
      return
    }
    policyStatus.value = data
  } catch (e) {
    policyStatus.value = null
    policyError.value = `guard.approval.policy: ${e instanceof Error ? e.message : String(e)}`
  } finally {
    policyBusy.value = false
  }
}

/** 单次裁决解释：带 tool（可选 args JSON / unattended）问「这条会被怎么处理」。 */
async function evaluateApproval() {
  const tool = probeTool.value.trim()
  if (!tool || probeBusy.value) return
  probeBusy.value = true
  probeError.value = ''
  evaluation.value = null
  try {
    const data = await fetchApprovalPolicyStatus({
      tool,
      args: probeArgs.value.trim() || undefined,
      unattended: probeUnattended.value,
    })
    if (!data || data.ok === false) {
      probeError.value = `guard.approval.policy: ${data?.error || 'no data'}`
      return
    }
    if (!data.evaluation) {
      probeError.value = 'guard.approval.policy: no evaluation returned'
      return
    }
    evaluation.value = data.evaluation
  } catch (e) {
    probeError.value = `guard.approval.policy: ${e instanceof Error ? e.message : String(e)}`
  } finally {
    probeBusy.value = false
  }
}
const emit = defineEmits<{
  'open-agent-configuration': []
  'open-data-maintenance': []
}>()

// Desktop-only Computer Use & FPS 助手：Web 下没有 system_control 工具
const isDesktop = usePlatform().capabilities.isDesktop

// Client-only "Labs" preferences. Each row reads/writes ONE localStorage key
// directly. The chat composables that consume these read the value once at
// construction and live behind an architecture import-fence, so writing the raw
// key here is the safe, decoupled way to surface them (no chat imports). Applies
// instantly; the reload-gated ones are labelled. Never enters the dirty bar.

// --- boolean '1'/'0' flags (absent => off) ---
const APPROVAL_KEY = 'marguerite.chat.approvalPoll'
const RUNTRACE_KEY = 'marguerite.logs.runTrace'
const BAOTA_KEY = 'marguerite.labs.baota'
const DESKTOP_CONTROL_KEY = 'marguerite.labs.desktopControl'
const FPS_ASSISTANT_KEY = 'marguerite.labs.fpsAssistant'

function readBool(key: string): boolean {
  try { return localStorage.getItem(key) === '1' } catch { return false }
}
function writeBool(key: string, on: boolean) {
  try { localStorage.setItem(key, on ? '1' : '0') } catch { /* private mode */ }
}

const approvalPoll = ref(readBool(APPROVAL_KEY))
const runTrace = ref(readBool(RUNTRACE_KEY))
const baota = ref(readBool(BAOTA_KEY))
const desktopControl = ref(readBool(DESKTOP_CONTROL_KEY))
const fpsAssistant = ref(readBool(FPS_ASSISTANT_KEY))
function setApprovalPoll(on: boolean) { approvalPoll.value = on; writeBool(APPROVAL_KEY, on) }
function setRunTrace(on: boolean) { runTrace.value = on; writeBool(RUNTRACE_KEY, on) }
function setBaota(on: boolean) { baota.value = on; writeBool(BAOTA_KEY, on) }
function setDesktopControl(on: boolean) {
  desktopControl.value = on
  writeBool(DESKTOP_CONTROL_KEY, on)
  // Computer Use 关闭时，依赖它的 FPS 助手自动跟随关闭，避免悬空
  if (!on && fpsAssistant.value) {
    fpsAssistant.value = false
    writeBool(FPS_ASSISTANT_KEY, false)
  }
}
function setFpsAssistant(on: boolean) {
  if (on && !desktopControl.value) {
    // 需先开启 Computer Use；连带打开 Computer Use 并标记联动语义
    desktopControl.value = true
    writeBool(DESKTOP_CONTROL_KEY, true)
  }
  fpsAssistant.value = on
  writeBool(FPS_ASSISTANT_KEY, on)
}

// --- foldLiveTurn: default ON; '0' is the only OFF value ---
const FOLD_KEY = 'marguerite.chat.foldLiveTurn'
const foldOn = ref(localStorageGet(FOLD_KEY) !== '0')
function setFold(on: boolean) {
  foldOn.value = on
  try { localStorage.setItem(FOLD_KEY, on ? '1' : '0') } catch { /* private mode */ }
}

// --- answerReveal: "min,max" milliseconds, min >= 0 and max >= min ---
const REVEAL_KEY = 'marguerite.chat.answerReveal'
const REVEAL_DEFAULT: [number, number] = [1800, 4000]
function readReveal(): [number, number] {
  const raw = localStorageGet(REVEAL_KEY)
  if (raw) {
    const parts = raw.split(',').map(Number)
    if (parts.length === 2 && parts.every(Number.isFinite) && parts[0] >= 0 && parts[1] >= parts[0]) {
      return [parts[0], parts[1]]
    }
  }
  return [...REVEAL_DEFAULT]
}
const initialReveal = readReveal()
const revealMin = ref(initialReveal[0])
const revealMax = ref(initialReveal[1])
const revealValid = computed(() =>
  Number.isFinite(revealMin.value) && Number.isFinite(revealMax.value) &&
  revealMin.value >= 0 && revealMax.value >= revealMin.value,
)
function commitReveal() {
  if (!revealValid.value) return
  try {
    localStorage.setItem(REVEAL_KEY, `${Math.round(revealMin.value)},${Math.round(revealMax.value)}`)
  } catch { /* private mode */ }
}

function localStorageGet(key: string): string | null {
  try { return localStorage.getItem(key) } catch { return null }
}

const agentConfigAriaLabel = computed(() =>
  `${t('setup.advanced.agentConfigAction')}: ${t('setup.advanced.agentConfigLabel')}`,
)
</script>

<template>
  <section class="control-section">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('setup.advanced.title') }}</h3>
      <p class="control-section__desc">{{ t('setup.advanced.desc') }} <em>{{ t('setup.advanced.reload') }}</em> {{ t('setup.advanced.descReloadSuffix') }}</p>
    </div>

    <label class="control-row">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.foldLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.foldDesc') }}</span>
      </div>
      <div class="control-row__control">
        <span class="labs-hint">{{ t('setup.advanced.reload') }}</span>
        <ControlSwitch name="labs_fold_live_turn" :checked="foldOn" :aria-label="t('setup.advanced.foldAria')" @change="setFold" />
      </div>
    </label>

    <label v-if="desktopShell" class="control-row">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.autostartLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.autostartDesc') }}</span>
      </div>
      <div class="control-row__control">
        <ControlSwitch
          name="desktop_autostart"
          :checked="autostartOn"
          :aria-label="t('setup.advanced.autostartLabel')"
          @change="setAutostart"
        />
        <span v-if="autostartError" class="labs-hint" role="alert">{{ autostartError }}</span>
      </div>
    </label>

    <div class="control-row control-row--stack">
      <div class="control-row__label-block">
        <span id="labs-reveal-label" class="control-row__label">{{ t('setup.advanced.revealLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.revealDesc') }}</span>
      </div>
      <div class="control-row__control labs-range" role="group" aria-labelledby="labs-reveal-label">
        <input
          class="control-input control-input--narrow"
          name="labs_reveal_min"
          type="number" min="0" step="100" inputmode="numeric"
          v-model.number="revealMin"
          :aria-label="t('setup.advanced.revealMinAria')"
          :aria-invalid="!revealValid ? 'true' : 'false'"
          aria-describedby="labs-reveal-error"
          @change="commitReveal"
        >
        <span class="labs-range__sep" aria-hidden="true">&ndash;</span>
        <input
          class="control-input control-input--narrow"
          name="labs_reveal_max"
          type="number" min="0" step="100" inputmode="numeric"
          v-model.number="revealMax"
          :aria-label="t('setup.advanced.revealMaxAria')"
          :aria-invalid="!revealValid ? 'true' : 'false'"
          aria-describedby="labs-reveal-error"
          @change="commitReveal"
        >
        <span v-if="!revealValid" id="labs-reveal-error" class="labs-invalid" role="alert">{{ t('setup.advanced.revealInvalid') }}</span>
      </div>
    </div>

    <label class="control-row">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.approvalPollLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.approvalPollDesc') }}</span>
      </div>
      <div class="control-row__control">
        <ControlSwitch name="labs_approval_poll" :checked="approvalPoll" :aria-label="t('setup.advanced.approvalPollLabel')" @change="setApprovalPoll" />
      </div>
    </label>

    <!-- 审批策略观测面（guard.approval.policy）：只读规则表 + 单次裁决解释。
         紧挨审批轮询开关 —— 用户关心「这条为什么被拦 / 为什么没拦」时，
         在这里直接读到生效规则与 fail-closed 默认。读取失败必须可见。 -->
    <div class="advanced-policy" data-testid="advanced-approval-policy">
      <div class="advanced-policy__head">
        <span class="control-row__label">Approval policy rules</span>
        <code class="advanced-policy__method">guard.approval.policy</code>
        <button
          type="button"
          class="btn btn--ghost btn--sm"
          :disabled="policyBusy"
          data-testid="approval-policy-refresh"
          @click="void loadApprovalPolicy()"
        >
          {{ policyBusy ? t('shared.loading') : t('engineHealth.refresh') }}
        </button>
      </div>
      <p v-if="policyError" class="advanced-policy__error" role="alert" data-testid="approval-policy-error">{{ policyError }}</p>
      <template v-if="policyStatus && policyStatus.ok">
        <p class="advanced-policy__summary" data-testid="approval-policy-summary">
          rules={{ policyStatus.ruleCount }} ·
          unattendedAllowlist={{ policyStatus.unattendedAllowlist }} ·
          levels: {{ (policyStatus.levels || []).join('/') }} ·
          layers: {{ (policyStatus.layers || []).join('/') }}
        </p>
        <table v-if="policyStatus.rules && policyStatus.rules.length" class="advanced-policy__table">
          <thead>
            <tr>
              <th>id</th>
              <th>layer</th>
              <th>tool</th>
              <th>arg</th>
              <th>level</th>
              <th>reason</th>
              <th>unattended_only</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="rule in policyStatus.rules" :key="rule.id" :data-testid="`approval-rule-${rule.id}`">
              <td><code>{{ rule.id }}</code></td>
              <td>{{ rule.layer }}</td>
              <td><code>{{ rule.tool }}</code></td>
              <td class="advanced-policy__arg">{{ rule.arg ? JSON.stringify(rule.arg) : '—' }}</td>
              <td :class="`advanced-policy__level advanced-policy__level--${rule.level}`">{{ rule.level }}</td>
              <td>{{ rule.reason }}</td>
              <td>{{ rule.unattended_only }}</td>
            </tr>
          </tbody>
        </table>
        <div class="advanced-policy__probe">
          <input
            v-model="probeTool"
            class="control-input"
            type="text"
            placeholder="tool name, e.g. shell.exec"
            aria-label="Tool to evaluate"
            data-testid="approval-probe-tool"
          />
          <input
            v-model="probeArgs"
            class="control-input"
            type="text"
            placeholder='args JSON (optional), e.g. {"command":"rm -rf /"}'
            aria-label="Tool args JSON"
            data-testid="approval-probe-args"
          />
          <label class="advanced-policy__unattended">
            <input v-model="probeUnattended" type="checkbox" data-testid="approval-probe-unattended" />
            unattended
          </label>
          <button
            type="button"
            class="btn btn--ghost btn--sm"
            :disabled="probeBusy || !probeTool.trim()"
            data-testid="approval-probe-run"
            @click="void evaluateApproval()"
          >
            {{ probeBusy ? t('shared.loading') : 'Evaluate' }}
          </button>
        </div>
        <p v-if="probeError" class="advanced-policy__error" role="alert" data-testid="approval-probe-error">{{ probeError }}</p>
        <p v-if="evaluation" class="advanced-policy__evaluation" data-testid="approval-probe-result">
          <span :class="`advanced-policy__level advanced-policy__level--${evaluation.level}`">{{ evaluation.level }}</span>
          hit={{ evaluation.hit }}<template v-if="evaluation.rule"> · rule={{ evaluation.rule }}</template><template v-if="evaluation.layer"> · layer={{ evaluation.layer }}</template>
          — {{ evaluation.reason }}
        </p>
      </template>
    </div>

    <MemoryLearningGroup />

    <label class="control-row">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.runTraceLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.runTraceDesc') }}</span>
      </div>
      <div class="control-row__control">
        <span class="labs-hint">{{ t('setup.advanced.reload') }}</span>
        <ControlSwitch name="labs_run_trace" :checked="runTrace" :aria-label="t('setup.advanced.runTraceAria')" @change="setRunTrace" />
      </div>
    </label>

    <div class="control-section__subhead">
      <h4 class="control-section__subhead-title">{{ t('setup.advanced.experimental') }}</h4>
      <span class="control-section__subhead-hint">{{ t('setup.advanced.experimentalHint') }}</span>
    </div>

    <label class="control-row control-row--experimental">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.baotaLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.baotaDesc') }}</span>
      </div>
      <div class="control-row__control">
        <span class="labs-hint">{{ t('setup.advanced.reload') }}</span>
        <ControlSwitch name="labs_baota" :checked="baota" :aria-label="t('setup.advanced.baotaAria')" @change="setBaota" />
      </div>
    </label>

    <label v-if="isDesktop" class="control-row control-row--experimental">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.desktopControlLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.desktopControlDesc') }}</span>
      </div>
      <div class="control-row__control">
        <span class="labs-hint">{{ t('setup.advanced.reload') }}</span>
        <ControlSwitch name="labs_desktop_control" :checked="desktopControl" :aria-label="t('setup.advanced.desktopControlAria')" @change="setDesktopControl" />
      </div>
    </label>

    <label v-if="isDesktop" class="control-row control-row--experimental">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.fpsAssistantLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.fpsAssistantDesc') }}</span>
      </div>
      <div class="control-row__control">
        <span class="labs-hint">{{ t('setup.advanced.reload') }}</span>
        <ControlSwitch name="labs_fps_assistant" :checked="fpsAssistant" :aria-label="t('setup.advanced.fpsAssistantAria')" :disabled="false" @change="setFpsAssistant" />
      </div>
    </label>

    <div v-if="desktopShell && buildChannel === 'internal'" class="control-row">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.devToolsLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.devToolsDesc') }}</span>
        <span v-if="devToolsError" class="control-row__desc">{{ devToolsError }}</span>
      </div>
      <div class="control-row__control">
        <button type="button" class="btn btn--ghost" @click="openDevTools">
          {{ t('setup.advanced.devToolsAction') }}
        </button>
      </div>
    </div>

    <div class="control-row">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.agentConfigLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.agentConfigDesc') }}</span>
      </div>
      <div class="control-row__control">
        <button
          type="button"
          class="btn btn--ghost"
          :aria-label="agentConfigAriaLabel"
          @click="emit('open-agent-configuration')"
        >
          {{ t('setup.advanced.agentConfigAction') }}
        </button>
      </div>
    </div>

    <div class="control-row advanced-maintenance" data-testid="advanced-data-maintenance">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('setup.advanced.dataMaintenanceLabel') }}</span>
        <span class="control-row__desc">{{ t('setup.advanced.dataMaintenanceDesc') }}</span>
      </div>
      <div class="control-row__control">
        <button
          type="button"
          class="btn btn--ghost"
          :aria-label="t('setup.advanced.dataMaintenanceAria')"
          @click="emit('open-data-maintenance')"
        >
          {{ t('setup.advanced.dataMaintenanceAction') }}
        </button>
      </div>
    </div>
  </section>
</template>

<style scoped>
.labs-hint {
  border: 1px solid color-mix(in srgb, var(--warn) 35%, var(--border));
  border-radius: var(--radius-full);
  color: var(--warn);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.03em;
  padding: 1px 7px;
  text-transform: uppercase;
}

.labs-range {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.labs-range__sep {
  color: var(--text-dim);
}

.labs-invalid {
  color: var(--danger);
  font-size: var(--fs-xs);
  width: 100%;
}

.advanced-maintenance {
  margin-top: var(--sp-3);
  opacity: 0.82;
}

.advanced-maintenance:focus-within,
.advanced-maintenance:hover {
  opacity: 1;
}

.control-section__subhead {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
  margin: var(--sp-3) var(--sp-3) var(--sp-2) var(--sp-1);
}
.control-section__subhead-title {
  font-size: var(--fs-sm);
  font-weight: 700;
  letter-spacing: 0.02em;
  margin: 0;
  text-transform: uppercase;
}
.control-section__subhead-hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.control-row--experimental .control-row__label-block::before {
  background: linear-gradient(135deg, var(--accent), color-mix(in srgb, var(--accent) 55%, transparent));
  border-radius: 999px;
  content: '';
  display: inline-block;
  height: 6px;
  margin-right: var(--sp-2);
  vertical-align: middle;
  width: 6px;
}

/* ── 审批策略观测面（guard.approval.policy）── */
.advanced-policy {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin: var(--sp-2) var(--sp-1);
  padding: var(--sp-2) var(--sp-3);
}
.advanced-policy__head {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.advanced-policy__method {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.advanced-policy__error {
  color: var(--danger);
  font-size: var(--fs-xs);
  margin: 0;
}
.advanced-policy__summary {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
}
.advanced-policy__table {
  border-collapse: collapse;
  font-size: var(--fs-xs);
  width: 100%;
}
.advanced-policy__table th,
.advanced-policy__table td {
  border-bottom: 1px solid var(--border);
  padding: 3px 6px;
  text-align: left;
  vertical-align: top;
}
.advanced-policy__table th {
  color: var(--text-dim);
  font-weight: 600;
}
.advanced-policy__arg {
  font-family: var(--font-mono, monospace);
  max-width: 260px;
  overflow-wrap: anywhere;
}
.advanced-policy__level {
  border-radius: var(--radius-full);
  font-weight: 700;
  padding: 0 6px;
}
.advanced-policy__level--allow {
  color: var(--ok);
}
.advanced-policy__level--ask {
  color: var(--warn);
}
.advanced-policy__level--deny {
  color: var(--danger);
}
.advanced-policy__probe {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.advanced-policy__probe .control-input {
  flex: 1 1 180px;
  min-width: 0;
}
.advanced-policy__unattended {
  align-items: center;
  color: var(--text-dim);
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: 4px;
}
.advanced-policy__evaluation {
  font-size: var(--fs-xs);
  margin: 0;
}
</style>
