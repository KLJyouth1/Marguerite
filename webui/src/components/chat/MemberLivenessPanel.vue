<!--
  成员活性与恢复（REQ-RUN-03 / REQ-RUN-04）。

  为什么单独一个组件：活性卡片来自 `run.liveness.get`，是**按需**拉取的——
  点开成员详情不该为每个成员都打一次 RPC；用户想看「它还活着吗 / 为什么不动 /
  怎么处置」时再拉。

  诚实边界：
  · 字段缺失一律显示「—」，不拿本地时差补算（与成员耗时同一套纪律）；
  · 只有卡片 `actions` 里真的给出 `terminate` 且未终态时才出现终止按钮
    （REQ-NAV-06：没有真实行为的按钮不许出现）；
  · 重试 / 改派需要调度方先登记新 run，后端不接受前端凭空造 id，因此这里只给
    诊断面板入口，不做一个注定失败的按钮。
-->
<template>
  <section class="orch-live" data-testid="orchestration-member-liveness">
    <p class="orch-live__label">{{ t('chat.orchestration.liveness.title') }}</p>

    <p v-if="error" class="orch-live__error" role="status">
      {{ t('chat.orchestration.liveness.unavailable', { reason: error }) }}
    </p>

    <dl v-else-if="card" class="orch-live__facts">
      <div class="orch-live__fact">
        <dt>{{ t('chat.orchestration.liveness.startedAt') }}</dt>
        <dd>{{ startedText }}</dd>
      </div>
      <div class="orch-live__fact">
        <dt>{{ t('chat.orchestration.liveness.lastHeartbeat') }}</dt>
        <dd>{{ heartbeatText }}</dd>
      </div>
      <div class="orch-live__fact">
        <dt>{{ t('chat.orchestration.liveness.silence') }}</dt>
        <dd>{{ silenceText }}</dd>
      </div>
      <div class="orch-live__fact">
        <dt>{{ t('chat.orchestration.liveness.threshold') }}</dt>
        <dd>{{ thresholdText }}</dd>
      </div>
      <div class="orch-live__fact">
        <dt>{{ t('chat.orchestration.liveness.steps') }}</dt>
        <dd>{{ stepsText }}</dd>
      </div>
      <div class="orch-live__fact">
        <dt>{{ t('chat.orchestration.liveness.verdict') }}</dt>
        <dd>{{ verdictText }}</dd>
      </div>
      <div class="orch-live__fact">
        <dt>{{ t('chat.orchestration.liveness.evidence') }}</dt>
        <dd>{{ evidenceText }}</dd>
      </div>
    </dl>

    <!-- 判定依据（REQ-RUN-03）：无心跳时长 + 阈值 + 期间无进展的证据。 -->
    <p v-if="stallText" class="orch-live__stall" role="status" :title="stallCode">
      {{ stallText }}
    </p>

    <div v-if="card" class="orch-live__acts">
      <button
        v-if="canTerminate"
        type="button"
        class="orch-live__btn"
        :disabled="controlBusy"
        @click="terminate"
      >
        {{ t('chat.orchestration.liveness.terminate') }}
      </button>
      <RouterLink class="orch-live__link" to="/engine">
        {{ t('chat.orchestration.liveness.openDiagnostics') }}
      </RouterLink>
    </div>

    <p v-if="card" class="orch-live__note">
      {{ t('chat.orchestration.liveness.retryNeedsScheduler') }}
    </p>
    <p v-if="controlError" class="orch-live__error" role="status">
      {{ t('chat.orchestration.liveness.terminateFailed', { reason: controlError }) }}
    </p>
    <p v-if="terminated" class="orch-live__ok" role="status">
      {{ t('chat.orchestration.liveness.terminated') }}
    </p>
  </section>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import type { OrchestrationLivenessCard } from '@/composables/chat/useOrchestrationLiveness'

const props = defineProps<{ runId: string }>()

const { t } = useI18n()
const rpc = useRpcStore()

type LivenessCard = OrchestrationLivenessCard

const card = ref<LivenessCard | null>(null)
const error = ref('')
const controlBusy = ref(false)
const controlError = ref('')
const terminated = ref(false)

function describe(e: unknown): string {
  const err = e as { code?: unknown; message?: unknown } | null
  const message = typeof err?.message === 'string' ? err.message : String(e)
  const code = typeof err?.code === 'string' || typeof err?.code === 'number' ? String(err.code) : ''
  return code ? `${code}: ${message}` : message
}

/** 业务拒绝常放在正常 payload 的 `ok:false` 里，只 catch reject 会把拒绝画成空卡片。 */
function ensureOk<T>(method: string, data: T): T {
  if (!data || typeof data !== 'object' || (data as { ok?: unknown }).ok !== false) return data
  const payload = data as { code?: unknown; message?: unknown; error?: unknown }
  const nested = payload.error && typeof payload.error === 'object'
    ? payload.error as { code?: unknown; message?: unknown }
    : null
  const rawMessage = payload.message ?? (typeof payload.error === 'string' ? payload.error : nested?.message)
  const rawCode = payload.code ?? nested?.code
  const failure = new Error(
    typeof rawMessage === 'string' && rawMessage ? rawMessage : `${method} returned ok:false`,
  ) as Error & { code?: string | number }
  if (typeof rawCode === 'string' || typeof rawCode === 'number') failure.code = rawCode
  throw failure
}

async function load() {
  error.value = ''
  card.value = null
  if (!props.runId) return
  try {
    const data = ensureOk('run.liveness.get', await rpc.call<{ card?: LivenessCard }>(
      'run.liveness.get', { runId: props.runId },
    ))
    card.value = data?.card ?? null
    if (!card.value) error.value = 'no card'
  } catch (e) {
    error.value = describe(e)
  }
}

watch(() => props.runId, () => { void load() }, { immediate: true })

const number = (value: unknown): number | null =>
  typeof value === 'number' && Number.isFinite(value) ? value : null

const seconds = (value: unknown): string => {
  const n = number(value)
  return n === null ? '—' : `${Math.round(n)}s`
}

const startedText = computed(() => {
  const ms = number(card.value?.startedAtMs)
  return ms === null ? '—' : new Date(ms).toLocaleString()
})
const heartbeatText = computed(() => seconds(card.value?.heartbeatAgeSeconds))
const silenceText = computed(() => seconds(card.value?.silenceSeconds))
const thresholdText = computed(() => {
  const ms = number(card.value?.thresholdMs)
  return ms === null ? '—' : `${Math.round(ms / 1000)}s`
})
const stepsText = computed(() => {
  const step = number(card.value?.step)
  const total = number(card.value?.stepsTotal)
  if (step === null && total === null) return '—'
  return `${step ?? '—'}/${total ?? '—'}`
})
const verdictText = computed(() => card.value?.verdict || '—')
const evidenceText = computed(() => {
  const summary = card.value?.evidenceSummary
  if (Array.isArray(summary) && summary.length) return summary.join(' · ')
  return '—'
})
const stallCode = computed(() => card.value?.stallCode || '')
const stallText = computed(() => card.value?.stallReason || '')

const canTerminate = computed(() =>
  !!card.value
  && card.value.isTerminal !== true
  && Array.isArray(card.value.actions)
  && card.value.actions.includes('terminate'))

async function terminate() {
  if (!card.value?.runId || controlBusy.value) return
  controlBusy.value = true
  controlError.value = ''
  try {
    // 写操作不进断线 outbox：自动重放可能对同一 run 重复执行控制动作。
    await ensureOk('run.control', await rpc.call<Record<string, unknown>>(
      'run.control',
      { runId: card.value.runId, action: 'terminate', actor: 'webui' },
      { queue: false },
    ))
    terminated.value = true
    await load()
  } catch (e) {
    controlError.value = describe(e)
  } finally {
    controlBusy.value = false
  }
}
</script>

<style scoped>
.orch-live {
  display: grid;
  gap: var(--sp-2);
}
.orch-live__label {
  margin: 0;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.orch-live__facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--sp-2);
  margin: 0;
}
.orch-live__fact dt {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.orch-live__fact dd {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}
.orch-live__stall {
  margin: 0;
  color: var(--warn);
  font-size: var(--fs-xs);
}
.orch-live__error {
  margin: 0;
  color: var(--danger);
  font-size: var(--fs-xs);
}
.orch-live__ok {
  margin: 0;
  color: var(--ok);
  font-size: var(--fs-xs);
}
.orch-live__note {
  margin: 0;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.orch-live__acts {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
}
.orch-live__btn {
  height: 28px;
  padding: 0 var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--danger);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.orch-live__btn:disabled {
  opacity: 0.6;
  cursor: default;
}
.orch-live__link {
  color: var(--accent);
  font-size: var(--fs-xs);
}
</style>
