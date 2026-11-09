<!-- 输入区脚注的上下文用量表（M1 Task 5）。
     数据来自网关 `usage.status` 的 `sessions[i].contextStatus`（Task 1/2 的载荷）：
     已用 / 窗口 / 工具占比 / 压力档位 / 窗口来源。

     判据纪律：没有 `contextStatus`、或窗口未知（0）时**整块不渲染**——
     渲染一个 0% 会教用户误读成「窗口很空」，比不显示更糟。
     窗口来自预算回退（`windowSource=budget_fallback`）时必须多一句说明，
     不能把 7500 的预算伪装成模型的真实 10k 窗口。 -->
<template>
  <div
    v-if="visible"
    class="ctx-meter"
    :class="`ctx-meter--${tier}`"
    data-testid="context-meter"
    :title="aria"
    :aria-label="aria"
  >
    <span class="ctx-meter__used" data-testid="context-meter-used">
      <span class="ctx-meter__label">{{ t('chat.contextMeter.usedLabel') }}</span>
      <span v-if="isEstimate" class="ctx-meter__approx-mark" aria-hidden="true">≈</span>{{ usedK }}k
      <span
        v-if="isEstimate"
        class="ctx-meter__estimate"
        data-testid="context-meter-estimate"
        :title="estimateTitle"
      >{{ t('chat.contextMeter.estimateBadge') }}</span>
    </span>
    <span class="ctx-meter__sep" aria-hidden="true">/</span>
    <span class="ctx-meter__window">
      <span class="ctx-meter__label">{{ t('chat.contextMeter.windowLabel') }}</span>{{ windowK }}k
    </span>
    <span class="ctx-meter__pct">({{ pctLabel }})</span>
    <span v-if="toolK !== null" class="ctx-meter__tool" data-testid="context-meter-tool">
      {{ t('chat.contextMeter.tool', { k: toolK }) }}
    </span>
    <span
      v-if="windowApprox"
      class="ctx-meter__approx"
      data-testid="context-meter-window-approx"
    >{{ t('chat.contextMeter.windowApprox') }}</span>
    <button
      v-if="canExpand"
      type="button"
      class="ctx-meter__expand"
      data-testid="context-window-expand"
      :disabled="busy"
      :title="activateTitle"
      :aria-label="activateTitle"
      @click="emit('activate-window', maxTokens)"
    >
      {{ busy
        ? t('chat.contextMeter.activateBusy')
        : t('chat.contextMeter.activate', { window: maxLabel }) }}
    </button>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { ContextStatus } from '@/composables/chat/useChatUsageWidget'
import {
  supportsContextExpansion,
  type ModelCapabilityContract,
} from '@/types/modelCapability'

const props = defineProps<{
  status?: ContextStatus | null
  capability?: ModelCapabilityContract | null
  busy?: boolean
}>()
const emit = defineEmits<{ 'activate-window': [tokens: number] }>()

const { t } = useI18n()

const TIERS = ['normal', 'watch', 'advise', 'compact'] as const
type Tier = typeof TIERS[number]
const DEFAULT_LADDER: [number, number, number] = [0.6, 0.75, 0.85]

/** 取第一个「有限且 > 0」的数值（camel / snake 双拼兼容）。 */
function pickNumber(...values: unknown[]): number | null {
  for (const value of values) {
    const n = Number(value)
    if (Number.isFinite(n) && n > 0) return n
  }
  return null
}

const used = computed(() =>
  pickNumber(props.status?.contextTokens, props.status?.context_tokens) ?? 0,
)
const windowTokens = computed(() =>
  pickNumber(props.status?.contextWindowTokens, props.status?.context_window_tokens) ?? 0,
)
const toolTokens = computed(() =>
  pickNumber(props.status?.toolTokens, props.status?.tool_tokens),
)

const pressure = computed<number | null>(() => {
  const raw = Number(props.status?.pressure)
  if (Number.isFinite(raw)) return Math.min(1, Math.max(0, raw))
  // 网关没给 pressure 时按同一口径自算（used / window），不猜。
  if (windowTokens.value > 0) {
    return Math.min(1, used.value / windowTokens.value)
  }
  return null
})

const visible = computed(() =>
  props.status != null && windowTokens.value > 0 && pressure.value !== null,
)
/**
 * 百分比必须**向上取整到 0.1%**：向下/四舍五入会把「已用 65 / 55k」显示成 0%，
 * 让用户误判窗口还很空。任何 >0 的真实占用至少显示 `<0.1%`，绝不显示 0%。
 * 0 占用才允许显示 0%。
 */
const rawPct = computed(() => (pressure.value ?? 0) * 100)
const pctLabel = computed(() => {
  if (used.value <= 0) return '0%'
  const ceiled = Math.ceil(rawPct.value * 10) / 10
  if (ceiled < 0.1 || rawPct.value < 0.1) return '<0.1%'
  return `${Number.isInteger(ceiled) ? ceiled.toFixed(0) : ceiled.toFixed(1)}%`
})
const ariaPct = computed(() => (used.value <= 0 ? '0%' : pctLabel.value))
const usedK = computed(() => Math.round(used.value / 100) / 10)
const windowK = computed(() => Math.round(windowTokens.value / 100) / 10)
const toolK = computed(() =>
  toolTokens.value === null ? null : Math.round(toolTokens.value / 100) / 10,
)

function sanitizeLadder(raw: unknown): [number, number, number] {
  if (!Array.isArray(raw) || raw.length !== 3) return DEFAULT_LADDER
  const [a, b, c] = raw.map(Number)
  const ok = [a, b, c].every(v => Number.isFinite(v) && v > 0 && v <= 1)
    && a < b && b < c
  return ok ? [a, b, c] : DEFAULT_LADDER
}

const tier = computed<Tier>(() => {
  const explicit = String(props.status?.tier ?? '').trim()
  if ((TIERS as readonly string[]).includes(explicit)) return explicit as Tier
  // 网关没给档位时用同一把尺子算（与 core `context::pressure::tier_for` 同口径）。
  const [watch, advise, compact] = sanitizeLadder(props.status?.ladder)
  const p = pressure.value ?? 0
  if (p >= compact) return 'compact'
  if (p >= advise) return 'advise'
  if (p >= watch) return 'watch'
  return 'normal'
})

const windowApprox = computed(() => {
  const source = String(props.status?.windowSource ?? props.status?.window_source ?? '')
  return source === 'budget_fallback'
})

/**
 * 口径标注：`contextTokens` 在 `session_context_tokens` 下是本地启发式估算；
 * 只有 provider 返回了更大的真实用量（`provider_usage`）时才不是估算。
 * 旧网关没有 `tokenEstimate` 字段时按估算处理（宁标估算，不装精确）。
 */
const isEstimate = computed(() => {
  const declared = props.status?.tokenEstimate?.isEstimate
    ?? props.status?.token_estimate?.is_estimate
  if (typeof declared === 'boolean') return declared
  const source = String(props.status?.tokenSource ?? props.status?.token_source ?? '')
  return source !== 'provider_usage'
})
const estimateMethod = computed(() => {
  const method = props.status?.tokenEstimate?.method
    ?? props.status?.token_estimate?.method
  return typeof method === 'string' && method.trim()
    ? method
    : t('chat.contextMeter.estimateMethod')
})
const estimateTitle = computed(() => t('chat.contextMeter.estimateTitle', {
  method: estimateMethod.value,
}))

/** 模型声明了更大的窗口、而当前会话仍小于上限时才提供一键激活。 */
const maxTokens = computed(() => {
  const max = Number(props.capability?.context?.max_tokens ?? 0)
  return Number.isFinite(max) && max > 0 ? Math.floor(max) : 0
})
const canExpand = computed(() =>
  supportsContextExpansion(props.capability)
  && windowTokens.value > 0
  && maxTokens.value > windowTokens.value,
)
function formatWindow(tokens: number): string {
  if (tokens >= 1_000_000) {
    const millions = Math.round((tokens / 1_000_000) * 10) / 10
    return `${millions % 1 === 0 ? millions.toFixed(0) : millions}M`
  }
  if (tokens >= 1000) return `${Math.round(tokens / 1000)}k`
  return String(tokens)
}
const maxLabel = computed(() => formatWindow(maxTokens.value))
const activateTitle = computed(() => `${t('chat.contextMeter.activateTitle', {
  current: formatWindow(windowTokens.value),
  max: maxLabel.value,
})} · ${t('chat.modelPicker.caps.oneMSessionOnly')}`)

const aria = computed(() => {
  const base = t('chat.contextMeter.aria', {
    used: usedK.value,
    window: windowK.value,
    pct: ariaPct.value,
    tier: t(`chat.contextMeter.tier.${tier.value}`),
  })
  return isEstimate.value ? `${base} · ${estimateTitle.value}` : base
})
</script>

<style scoped>
.ctx-meter {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  min-height: 22px;
  min-width: 0;
  padding: 0 0.5rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-elevated) 70%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.ctx-meter__used {
  color: var(--text);
  font-weight: 600;
}

/* 估算标记：`≈` + 小徽标，避免把本地启发式估算显示成精确值。 */
.ctx-meter__approx-mark {
  margin-left: 0.1rem;
  color: var(--text-dim);
}

.ctx-meter__estimate {
  margin-left: 0.25rem;
  padding: 0 0.25rem;
  border: 1px solid color-mix(in srgb, var(--text-dim) 35%, transparent);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  font-size: 0.9em;
  font-weight: 500;
  cursor: help;
}

.ctx-meter__label {
  margin-right: 0.2rem;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 500;
}

.ctx-meter__sep,
.ctx-meter__pct,
.ctx-meter__tool,
.ctx-meter__approx {
  color: var(--text-dim);
}

.ctx-meter__expand {
  min-height: 20px;
  padding: 0 0.45rem;
  border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border));
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  white-space: nowrap;
}

.ctx-meter__expand:hover:not(:disabled) {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
}

.ctx-meter__expand:disabled {
  cursor: progress;
  opacity: 0.65;
}

.ctx-meter--watch {
  border-color: color-mix(in srgb, var(--warn) 32%, var(--border));
}

.ctx-meter--advise {
  border-color: color-mix(in srgb, var(--warn) 50%, var(--border));
  background: color-mix(in srgb, var(--warn) 8%, transparent);
}

.ctx-meter--advise .ctx-meter__used {
  color: var(--warn);
}

.ctx-meter--compact {
  border-color: color-mix(in srgb, var(--danger) 50%, var(--border));
  background: color-mix(in srgb, var(--danger) 10%, transparent);
}

.ctx-meter--compact .ctx-meter__used {
  color: var(--danger);
}

@media (max-width: 767.98px) {
  .ctx-meter__tool,
  .ctx-meter__approx {
    display: none;
  }
}
</style>
