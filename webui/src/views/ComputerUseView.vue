<template>
  <div class="control-stage cu-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('computerUse.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('computerUse.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" type="button" data-testid="cu-clear" @click="clearOutput">
          <Icon name="trash" :size="16" /><span>{{ t('computerUse.clearOutput') }}</span>
        </button>
      </div>
    </header>

    <section class="cu-grid">
      <div class="cu-panel">
        <h2 :id="actionGroupLabelId" class="cu-panel__title">{{ t('computerUse.actionGroup') }}</h2>
        <div class="cu-actions" role="radiogroup" :aria-labelledby="actionGroupLabelId">
          <button
            v-for="a in actions"
            :key="a.id"
            class="cu-btn"
            :class="{ 'is-active': action === a.id }"
            type="button"
            role="radio"
            :aria-checked="action === a.id"
            :data-testid="`cu-action-${a.id}`"
            @click="action = a.id"
          >
            <Icon class="cu-btn__icon" :name="a.icon" :size="18" />
            <span>{{ t(`computerUse.actions.${a.id}`) }}</span>
          </button>
        </div>
      </div>

      <div class="cu-panel">
        <h2 class="cu-panel__title">{{ t('computerUse.paramsGroup') }}</h2>
        <div class="cu-params">
          <div v-if="needsCoords" class="cu-param-row">
            <label class="cu-param-row__label" for="cu-x">{{ t('computerUse.coordX') }}</label>
            <input id="cu-x" v-model.number="x" type="number" class="cu-input" data-testid="cu-x" />
            <label class="cu-param-row__label" for="cu-y">{{ t('computerUse.coordY') }}</label>
            <input id="cu-y" v-model.number="y" type="number" class="cu-input" data-testid="cu-y" />
          </div>
          <div v-if="needsDelta" class="cu-param-row">
            <label class="cu-param-row__label" for="cu-dx">{{ t('computerUse.scrollDx') }}</label>
            <input id="cu-dx" v-model.number="dx" type="number" class="cu-input" data-testid="cu-dx" />
            <label class="cu-param-row__label" for="cu-dy">{{ t('computerUse.scrollDy') }}</label>
            <input id="cu-dy" v-model.number="dy" type="number" class="cu-input" data-testid="cu-dy" />
          </div>
          <div v-if="needsText" class="cu-param-row">
            <label class="cu-param-row__label" for="cu-text">{{ t('computerUse.textLabel') }}</label>
            <input
              id="cu-text"
              v-model="text"
              class="cu-input"
              data-testid="cu-text"
              :placeholder="t('computerUse.textPlaceholder')"
            />
          </div>
          <div v-if="needsKey" class="cu-param-row">
            <label class="cu-param-row__label" for="cu-key">{{ t('computerUse.keyLabel') }}</label>
            <input
              id="cu-key"
              v-model="key"
              class="cu-input"
              data-testid="cu-key"
              :placeholder="t('computerUse.keyPlaceholder')"
            />
          </div>
          <!-- 视觉定位：描述驱动 grounding（网关 locate 动作的真实输入） -->
          <div v-if="canGround" class="cu-param-row cu-param-row--stack">
            <label class="cu-param-row__label" for="cu-description">
              {{ t('computerUse.descriptionLabel') }}
            </label>
            <input
              id="cu-description"
              v-model="description"
              class="cu-input"
              data-testid="cu-description"
              :placeholder="t('computerUse.descriptionPlaceholder')"
            />
          </div>
          <div v-if="canGround" class="cu-param-row cu-toggles">
            <label class="cu-toggle">
              <input v-model="vision" type="checkbox" data-testid="cu-vision" />
              <span>{{ t('computerUse.visionLabel') }}</span>
            </label>
            <label class="cu-toggle">
              <input v-model="autoClick" type="checkbox" data-testid="cu-auto-click" />
              <span>{{ t('computerUse.autoClickLabel') }}</span>
            </label>
            <label class="cu-toggle">
              <input v-model="patchGrounding" type="checkbox" data-testid="cu-patch-grounding" />
              <span>{{ t('computerUse.patchLabel') }}</span>
            </label>
          </div>
          <!-- 采集参数：多屏选择 + 分辨率上限（此前完全无处透出） -->
          <div v-if="needsCapture" class="cu-param-row">
            <label class="cu-param-row__label" for="cu-mode">{{ t('computerUse.modeLabel') }}</label>
            <select id="cu-mode" v-model="mode" class="cu-input" data-testid="cu-mode">
              <option v-for="m in captureModes" :key="m" :value="m">
                {{ t(`computerUse.captureMode.${m}`) }}
              </option>
            </select>
            <label class="cu-param-row__label" for="cu-max-edge">
              {{ t('computerUse.maxEdgeLabel') }}
            </label>
            <input
              id="cu-max-edge"
              v-model.number="maxEdge"
              type="number"
              min="0"
              class="cu-input"
              data-testid="cu-max-edge"
              :placeholder="t('computerUse.maxEdgePlaceholder')"
            />
          </div>
          <!-- CLI-Anything：有状态应用 CLI。表单只暴露 app/argv/project 三个契约字段，
               其余路径校验、超时与审批由网关/工具层负责。 -->
          <div v-if="isAppCli" class="cu-appcli" data-testid="cu-appcli">
            <div class="cu-param-row cu-param-row--stack">
              <label class="cu-param-row__label" for="cu-cli-app">
                {{ t('computerUse.appCliAppLabel') }}
              </label>
              <div class="cu-appcli__row">
                <select
                  id="cu-cli-app"
                  v-model="cliApp"
                  class="cu-input"
                  data-testid="cu-cli-app"
                  :disabled="busy || !cliApps.length"
                >
                  <option value="" disabled>{{ t('computerUse.appCliAppPlaceholder') }}</option>
                  <option v-for="item in cliApps" :key="item['app']" :value="item['app']">
                    {{ item.display }} · {{ item['app'] }}
                  </option>
                </select>
                <button
                  class="btn btn--sm btn--ghost"
                  type="button"
                  data-testid="cu-cli-list"
                  :disabled="busy"
                  @click="listCliApps"
                >{{ t('computerUse.appCliList') }}</button>
              </div>
              <p class="cu-field-hint">{{ t('computerUse.appCliHint') }}</p>
            </div>
            <div class="cu-param-row cu-param-row--stack">
              <label class="cu-param-row__label" for="cu-cli-argv">
                {{ t('computerUse.appCliArgvLabel') }}
              </label>
              <textarea
                id="cu-cli-argv"
                v-model="cliArgv"
                class="cu-input cu-textarea"
                rows="3"
                spellcheck="false"
                data-testid="cu-cli-argv"
                :placeholder="t('computerUse.appCliArgvPlaceholder')"
                :aria-invalid="cliArgvInvalid"
                aria-describedby="cu-cli-argv-hint"
              ></textarea>
              <p
                id="cu-cli-argv-hint"
                :class="cliArgvInvalid ? 'cu-field-error' : 'cu-field-hint'"
                data-testid="cu-cli-argv-hint"
              >{{ cliArgvInvalid ? t('computerUse.appCliArgvInvalid') : t('computerUse.appCliArgvHint') }}</p>
            </div>
            <div class="cu-param-row cu-param-row--stack">
              <label class="cu-param-row__label" for="cu-cli-project">
                {{ t('computerUse.appCliProjectLabel') }}
              </label>
              <input
                id="cu-cli-project"
                v-model="cliProject"
                class="cu-input"
                data-testid="cu-cli-project"
                :placeholder="t('computerUse.appCliProjectPlaceholder')"
              />
              <p class="cu-field-hint">{{ t('computerUse.appCliProjectHint') }}</p>
            </div>
          </div>
          <button
            class="btn btn--primary cu-execute"
            type="button"
            data-testid="cu-execute"
            :disabled="busy || cliArgvInvalid || (isAppCli && !cliApp.trim())"
            :aria-busy="busy"
            @click="execute()"
          >
            <Icon :name="busy ? 'pause' : 'play'" :size="16" />
            <span>{{ busy ? t('computerUse.executing') : t('computerUse.execute') }}</span>
          </button>
        </div>
      </div>

      <div class="cu-panel cu-panel--output">
        <h2 class="cu-panel__title">{{ t('computerUse.outputGroup') }}</h2>
        <!-- grounding 结果可视化：坐标/置信度/目标描述（此前只有一行原始文本） -->
        <div v-if="grounding" class="cu-grounding" data-testid="cu-grounding">
          <div class="cu-grounding__head">
            <span class="cu-grounding__title">{{ t('computerUse.groundingTitle') }}</span>
            <span
              v-if="grounding.lowConfidence"
              class="cu-grounding__badge"
              data-testid="cu-grounding-low"
            >{{ t('computerUse.groundingLowConfidence') }}</span>
          </div>
          <div class="cu-grounding__coords" data-testid="cu-grounding-coords">
            x {{ grounding.x.toFixed(1) }} · y {{ grounding.y.toFixed(1) }}
            <span v-if="grounding.confidence !== undefined">
              · {{ t('computerUse.groundingConfidence', { value: grounding.confidence.toFixed(2) }) }}
            </span>
          </div>
          <div v-if="grounding.description" class="cu-grounding__target">
            {{ t('computerUse.groundingDescription', { description: grounding.description }) }}
          </div>
        </div>
        <p
          v-if="visionUnavailable"
          class="cu-hint"
          data-testid="cu-vision-unavailable"
        >{{ t('computerUse.visionUnavailable') }}</p>
        <pre class="cu-output" data-testid="cu-output" aria-live="polite">{{
          lastResult || t('computerUse.outputEmpty')
        }}</pre>
      </div>
    </section>

    <!-- 桌面自动化（UIA）：9 条 desktop.* RPC 此前只有后端与测试，界面零入口。
         这是「电脑操控」页的自然落点：列应用 / 启动 / 附着 / 窗口 / 控件树 /
         动作 / 审计快照 / 急停 / 总开关。 -->
    <section class="cu-desktop" data-testid="cu-desktop">
      <h2 class="cu-panel__title">desktop.* (UIA)</h2>
      <div class="cu-desktop__grid">
        <input v-model="deskAppKind" class="cu-input" placeholder="app_kind (e.g. generic)" aria-label="desktop.launch" />
        <input v-model="deskWindow" class="cu-input" placeholder="window (optional)" aria-label="desktop.attach" />
        <input v-model="deskActionKind" class="cu-input" placeholder="action kind" aria-label="desktop.action" />
        <input v-model="deskParams" class="cu-input" placeholder='params JSON (e.g. {"text":"hi"})' aria-label="desktop.action params" />
        <input v-model="deskSession" class="cu-input" placeholder="session_key (snapshots)" aria-label="desktop.snapshots" />
      </div>
      <label class="cu-toggle">
        <input v-model="deskApproved" type="checkbox" />
        <span>approved=true (second confirmation)</span>
      </label>
      <div class="cu-desktop__actions">
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.list_apps')">desktop.list_apps</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy) || !deskAppKind.trim()" @click="desktopOp('desktop.launch')">desktop.launch</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.attach')">desktop.attach</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.windows')">desktop.windows</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.a11y')">desktop.a11y</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy) || !deskActionKind.trim()" @click="desktopOp('desktop.action')">desktop.action</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.snapshots')">desktop.snapshots</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.stop')">desktop.stop</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.automation.set', true)">automation.set · on</button>
        <button class="btn btn--sm btn--ghost" :disabled="Boolean(deskBusy)" @click="desktopOp('desktop.automation.set', false)">automation.set · off</button>
      </div>
      <pre v-if="deskResult" class="cu-output">{{ deskResult }}</pre>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import Icon from '@/components/Icon.vue'
import type { IconName } from '@/utils/icons'
import { useRpcStore } from '@/stores/rpc'
import {
  buildComputerUseParams,
  CAPTURE_MODES,
  isCliArgvValid,
  isVisionUnavailable,
  // 别名避免与下面的 computed 同名自引用（`needsCoords = computed(() => needsCoords(...))` 会解析到自身）
  needsCapture as actionNeedsCapture,
  needsCoords as actionNeedsCoords,
  needsDelta as actionNeedsDelta,
  needsKey as actionNeedsKey,
  needsText as actionNeedsText,
  parseCliApps,
  parseGrounding,
  supportsGrounding,
  type CaptureMode,
  type CliApp,
  type GroundingView,
} from '@/utils/computerUse'

const { t } = useI18n()
const rpc = useRpcStore()

const actionGroupLabelId = 'cu-action-group-label'

/* ── 桌面自动化（UIA）────────────────────────────────────────── */
const deskAppKind = ref('')
const deskWindow = ref('')
const deskActionKind = ref('')
const deskParams = ref('{}')
const deskSession = ref('')
const deskApproved = ref(false)
const deskBusy = ref('')
const deskResult = ref('')

type DesktopOp =
  | 'desktop.list_apps' | 'desktop.launch' | 'desktop.attach' | 'desktop.windows'
  | 'desktop.a11y' | 'desktop.action' | 'desktop.snapshots' | 'desktop.stop'
  | 'desktop.automation.set'

async function desktopOp(method: DesktopOp, enabled?: boolean): Promise<void> {
  if (deskBusy.value) return
  deskBusy.value = method
  deskResult.value = ''
  try {
    const params: Record<string, unknown> = {}
    if (method === 'desktop.launch') params.app_kind = deskAppKind.value.trim()
    if (method === 'desktop.attach' || method === 'desktop.a11y') {
      if (deskWindow.value.trim()) params.window = deskWindow.value.trim()
    }
    if (method === 'desktop.action') {
      params.kind = deskActionKind.value.trim()
      if (deskWindow.value.trim()) params.window = deskWindow.value.trim()
      try {
        params.params = JSON.parse(deskParams.value || '{}')
      } catch (error) {
        // 用户填的 params JSON 非法时不能静默降级成 {}：否则动作会以空参数执行，
        // 用户却以为自己传的参数生效了。交给外层 catch 显示到 deskResult。
        throw new Error(`params JSON 解析失败：${error instanceof Error ? error.message : String(error)}`)
      }
      params.approved = deskApproved.value
    }
    if (method === 'desktop.snapshots' && deskSession.value.trim()) params.session_key = deskSession.value.trim()
    if (method === 'desktop.automation.set') params.enabled = enabled !== false
    const data = await rpc.call<Record<string, unknown>>(method, params)
    deskResult.value = `${method}: ${JSON.stringify(data).slice(0, 400)}`
  } catch (e) {
    deskResult.value = `${method} 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { deskBusy.value = '' }
}

/**
 * Action ids mirror the `computer_use.action` contract on the gateway; labels
 * come from i18n so the grid is translated, and icons come from the project
 * icon registry (no glyph/emoji icons).
 */
interface ComputerUseAction {
  id: string
  icon: IconName
}

const actions: readonly ComputerUseAction[] = [
  // 结构化优先：有项目模型的应用先走 CLI-Anything，再由 UIA/像素兜底。
  { id: 'app_cli', icon: 'terminal' },
  { id: 'screenshot', icon: 'camera' },
  { id: 'perceive', icon: 'eye' },
  // 视觉 grounding 闭环入口：截图 → VLMM 定位 → 可选自动点击（此前前端无此入口，
  // 网关侧已具备的能力在产品里根本走不到）
  { id: 'locate', icon: 'search' },
  { id: 'click', icon: 'mouse-left' },
  { id: 'double_click', icon: 'mouse-double' },
  { id: 'right_click', icon: 'mouse-right' },
  { id: 'middle_click', icon: 'mouse-middle' },
  { id: 'move', icon: 'move' },
  { id: 'drag', icon: 'drag' },
  { id: 'scroll', icon: 'scroll-vertical' },
  { id: 'type', icon: 'keyboard' },
  { id: 'key', icon: 'key' },
  { id: 'key_combo', icon: 'command' },
  { id: 'clipboard_set', icon: 'clipboard-write' },
  { id: 'clipboard_get', icon: 'clipboard-read' },
  { id: 'window_focus', icon: 'window' },
  { id: 'cursor_pos', icon: 'crosshair' },
  { id: 'key_state', icon: 'gauge' },
  { id: 'idle_time', icon: 'timer' },
]

const action = ref('screenshot')
const x = ref(0)
const y = ref(0)
const dx = ref(0)
const dy = ref(0)
const text = ref('')
const key = ref('')
const cliApp = ref('')
const cliArgv = ref('')
const cliProject = ref('')
const description = ref('')
/** 视觉 grounding：默认开启——关闭后 `locate` 只会拿到「截图已就绪」的降级文案 */
const vision = ref(true)
/** 自动点击默认关闭：它是不可逆操作，必须由用户显式开启 */
const autoClick = ref(false)
const patchGrounding = ref(false)
const mode = ref<CaptureMode>('primary')
const maxEdge = ref(0)
const busy = ref(false)
const lastResult = ref('')
const grounding = ref<GroundingView | null>(null)
const visionUnavailable = ref(false)

const needsCoords = computed(() => actionNeedsCoords(action.value))
const needsDelta = computed(() => actionNeedsDelta(action.value))
const needsText = computed(() => actionNeedsText(action.value))
const needsKey = computed(() => actionNeedsKey(action.value))
const needsCapture = computed(() => actionNeedsCapture(action.value))
const canGround = computed(() => supportsGrounding(action.value))
const isAppCli = computed(() => action.value === 'app_cli')
const cliArgvInvalid = computed(() => isAppCli.value && !isCliArgvValid(cliArgv.value))
const captureModes = CAPTURE_MODES
const cliApps = ref<CliApp[]>([])

/**
 * 一键发现：走只读的 `app_cli_list`，不再伪装成 `app_cli + app=list`。
 *
 * 旧实现会把可写的 `app_cli` 发出去，审批层按 action 只能把它归到 mutate 档，
 * 于是「列应用」也要弹人工批准；现在发现与执行用两个 action 分开，
 * 列表走只读白名单，执行仍走 mutate 审批。
 *
 * 发现结果会直接填进 app 下拉，用户不再需要从原始 JSON 里抄 app id。
 */
function listCliApps(): void {
  if (busy.value) return
  void execute('app_cli_list')
}

function clearOutput() {
  lastResult.value = ''
  grounding.value = null
  visionUnavailable.value = false
}

async function execute(actionId = action.value) {
  if (busy.value) return
  busy.value = true
  lastResult.value = t('computerUse.executing')
  grounding.value = null
  visionUnavailable.value = false
  try {
    const params = buildComputerUseParams({
      action: actionId,
      x: x.value,
      y: y.value,
      dx: dx.value,
      dy: dy.value,
      text: text.value,
      key: key.value,
      app: cliApp.value,
      argv: cliArgv.value,
      project: cliProject.value,
      description: description.value,
      vision: vision.value,
      autoClick: autoClick.value,
      patchGrounding: patchGrounding.value,
      mode: mode.value,
      maxEdge: maxEdge.value,
    })
    const res = await rpc.call<{
      ok: boolean
      data?: string
      error?: string
      code?: string
      grounding?: unknown
    }>('computer_use.action', params)
    // 诚实区分三种结局：真实定位结果 / 未配视觉模型的软失败 / 其它失败
    grounding.value = parseGrounding(res)
    visionUnavailable.value = isVisionUnavailable(res)
    if (visionUnavailable.value) {
      lastResult.value = t('computerUse.visionUnavailable')
    } else {
      lastResult.value = res.ok
        ? res.data || t('computerUse.emptyResult')
        : t('computerUse.failed', { reason: res.error || t('computerUse.unknownError') })
      if (res.ok && actionId === 'app_cli_list') {
        const discovered = parseCliApps(res.data || '')
        cliApps.value = discovered
        if (!discovered.some((item) => item.app === cliApp.value)) {
          cliApp.value = discovered[0]?.app || ''
        }
      }
    }
  } catch (e) {
    // 网关把「请求了视觉但没配视觉模型」作为 `ok:false` + `error.code=VISION_UNAVAILABLE`
    // 返回，`rpc.call` 会把它 reject 成带 `code` 的 Error —— 也就是**走不到**上面那段
    // res 分支。旧实现只在 `res` 上判 isVisionUnavailable，于是这条诚实提示永远不出现，
    // 用户只看到 `Failed: 请求了视觉 grounding…`（2026-11-09 e2e 实测）。
    if (isVisionUnavailable(e)) {
      visionUnavailable.value = true
      lastResult.value = t('computerUse.visionUnavailable')
      return
    }
    lastResult.value = t('computerUse.failed', {
      reason: e instanceof Error ? e.message : String(e),
    })
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.cu-stage {
  padding: 24px 28px;
  max-width: 1200px;
  margin: 0 auto;
}
.cu-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--sp-4);
  margin-top: 20px;
}
.cu-panel {
  background: var(--card);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
  padding: var(--sp-4);
}
.cu-panel--output {
  grid-column: 1 / -1;
}
.cu-panel__title {
  font-size: var(--fs-xs);
  font-weight: 600;
  margin: 0 0 var(--sp-3);
  color: var(--text-dim);
}
.cu-actions {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
  gap: var(--sp-2);
}
.cu-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--sp-1);
  padding: var(--sp-3) var(--sp-2);
  border-radius: var(--radius-sm);
  border: 1px solid var(--hairline);
  background: transparent;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  line-height: 1.3;
  text-align: center;
  cursor: pointer;
  transition:
    border-color var(--dur-fast),
    color var(--dur-fast),
    background-color var(--dur-fast);
}
.cu-btn:hover {
  border-color: var(--accent);
  color: var(--text);
}
.cu-btn:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}
.cu-btn.is-active {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--accent-foreground);
}
.cu-btn__icon {
  opacity: 0.85;
}
.cu-btn.is-active .cu-btn__icon {
  opacity: 1;
}
.cu-params {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.cu-param-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.cu-param-row__label {
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  min-width: 70px;
}
.cu-input {
  flex: 1;
  min-width: 0;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg);
  color: var(--text);
  font-size: var(--fs-xs);
  outline: none;
  transition: border-color var(--dur-fast);
}
.cu-input:focus {
  border-color: var(--accent);
}
.cu-appcli {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg);
}
.cu-appcli__row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.cu-appcli__row .cu-input {
  flex: 1;
}
.cu-textarea {
  min-height: 64px;
  resize: vertical;
  font-family: var(--font-mono, monospace);
  line-height: 1.5;
}
.cu-field-hint {
  margin: 0;
  font-size: var(--fs-2xs);
  line-height: 1.5;
  color: var(--text-dim);
}
.cu-field-error {
  margin: 0;
  font-size: var(--fs-2xs);
  line-height: 1.5;
  color: var(--warn);
}
.cu-execute {
  margin-top: var(--sp-2);
  justify-content: center;
}
.cu-desktop { display: grid; gap: var(--sp-2); margin-top: var(--sp-4); padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-surface); }
.cu-desktop__grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: var(--sp-2); }
.cu-desktop__actions { display: flex; flex-wrap: wrap; gap: var(--sp-2); }
.cu-output {
  margin: 0;
  padding: var(--sp-3);
  background: var(--bg);
  border-radius: var(--radius-sm);
  font-size: var(--fs-2xs);
  font-family: var(--font-mono, monospace);
  color: var(--text);
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 300px;
  overflow-y: auto;
}
/* 视觉定位结果：坐标/置信度/目标（结构化呈现，不埋在原始文本里） */
.cu-grounding {
  margin-bottom: var(--sp-3);
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--accent);
  border-radius: var(--radius-sm);
  background: var(--bg);
}
.cu-grounding__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.cu-grounding__title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text);
}
.cu-grounding__badge {
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  font-size: var(--fs-2xs);
  color: var(--warn);
  border: 1px solid var(--warn);
}
.cu-grounding__coords {
  margin-top: var(--sp-2);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xs);
  color: var(--text);
}
.cu-grounding__target {
  margin-top: var(--sp-1);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}
.cu-hint {
  margin: 0 0 var(--sp-3);
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--warn);
  border-radius: var(--radius-sm);
  font-size: var(--fs-2xs);
  color: var(--warn);
}
/* 参数行可纵向堆叠（描述输入较长，横排会挤压） */
.cu-param-row--stack {
  flex-direction: column;
  align-items: stretch;
  gap: var(--sp-2);
}
.cu-toggles {
  flex-wrap: wrap;
  gap: var(--sp-3);
}
.cu-toggle {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  cursor: pointer;
}

@media (max-width: 1100px) {
  .cu-grid {
    grid-template-columns: 1fr;
  }
}

@media (prefers-reduced-motion: reduce) {
  .cu-btn,
  .cu-input {
    transition: none;
  }
}
</style>
