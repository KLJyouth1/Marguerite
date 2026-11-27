<!--
  顶栏状态带（M0）：只承载四件全局状态 —— 连接、当前模型、运行中任务数、待审批数。
  不接管现有顶栏、不放任务标题/语言/主题；容器宽进入 compact（≤1080）或 ultra（≤480）
  时按规格降级：
    · compact：模型只留图标；任务 + 审批合并为「状态 N」（审批计数不丢，含水印属性）。
    · ultra：连接只留 8px 点；模型隐藏；状态合并为计数徽标；高度 40。
  判定用**本组件容器宽**（ResizeObserver / 可选 prop），不看 window.innerWidth。
-->
<template>
  <div
    ref="rootRef"
    class="status-band"
    :class="[`status-band--${tier}`, { 'status-band--embedded': embedded }]"
    :data-tier="tier"
    :data-connection="connection"
    :data-running-count="running === null ? '—' : running"
    :data-approval-count="approvals === null ? '—' : approvals"
    :style="embedded ? undefined : { height: `${bandHeight}px` }"
    data-testid="topbar-status-band"
  >
    <button
      type="button"
      class="status-band__chip status-band__chip--conn"
      :aria-label="connectionText"
      v-tip="{ text: connectionText, placement: 'bottom' }"
      data-testid="status-band-connection"
      @click="emit('open-connection')"
    >
      <i class="status-band__dot" :class="`is-${connection}`" aria-hidden="true" />
      <span v-if="tier !== 'ultra'" class="status-band__label" :title="copy.status.connection[connection]">{{ copy.status.connection[connection] }}</span>
    </button>

    <button
      v-if="tier !== 'ultra' && showModel"
      type="button"
      class="status-band__chip status-band__chip--model"
      :aria-label="modelText"
      v-tip="{ text: modelText, placement: 'bottom' }"
      data-testid="status-band-model"
      @click="emit('open-model')"
    >
      <Icon name="model" :size="14" aria-hidden="true" />
      <span v-if="tier === 'full'" class="status-band__label" :title="modelLabel">{{ modelLabel }}</span>
    </button>

    <template v-if="tier === 'full'">
      <button
        v-if="running === null || running > 0"
        type="button"
        class="status-band__chip status-band__chip--run"
        :aria-label="runningText"
        v-tip="{ text: runningText, placement: 'bottom' }"
        data-testid="status-band-running"
        @click="emit('filter-running')"
      >
        <Icon name="play" :size="14" aria-hidden="true" />
        <span class="status-band__label" :title="runningPrefix">{{ runningPrefix }}</span><span class="status-band__num">{{ running === null ? MISSING_VALUE : running }}</span>
      </button>
      <button
        v-if="approvals === null || approvals > 0"
        type="button"
        class="status-band__chip status-band__chip--alert"
        :class="{ 'status-band__chip--unknown': approvals === null }"
        :aria-label="approvalsText"
        v-tip="{ text: approvalsText, placement: 'bottom' }"
        data-testid="status-band-approvals"
        @click="emit('open-approvals')"
      >
        <Icon name="alertTriangle" :size="14" aria-hidden="true" />
        <span class="status-band__label" :title="approvalsPrefix">{{ approvalsPrefix }}</span><span class="status-band__num">{{ approvals === null ? MISSING_VALUE : approvals }}</span>
      </button>
    </template>

    <button
      v-else-if="signalTotal > 0 || running === null || approvals === null"
      type="button"
      class="status-band__chip status-band__chip--summary"
      :class="{ 'is-blocking': approvals !== null && approvals > 0 }"
      :aria-label="statusText"
      v-tip="{ text: statusText, placement: 'bottom' }"
      data-testid="status-band-summary"
      @click="emit('open-status')"
    >
      <Icon :name="approvals !== null && approvals > 0 ? 'alertTriangle' : 'play'" :size="14" aria-hidden="true" />
      <span class="status-band__badge">{{ signalTotal > 0 ? signalTotal : MISSING_VALUE }}</span>
    </button>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import Icon from '@/components/Icon.vue'
import { vTip } from '@/directives/tip'
import { shellTopbarHeight, shellTopbarTier } from '@/composables/shell/shellLayout'
import {
  fillCopy,
  useShellCopy,
  type ShellConnectionState,
} from '@/composables/shell/shellCopy'

const props = withDefaults(defineProps<{
  connection?: ShellConnectionState
  model?: string | null
  runningCount?: number | null
  approvalCount?: number | null
  /**
   * 顶栏自身容器宽（可选）。不传时用 ResizeObserver 实测；
   * 传入时以 prop 为准，便于单测与故事式挂载。
   */
  containerWidth?: number
  /**
   * 嵌入真实顶栏时置 true：只保留状态 chip，自身不再画背景 / 下边框，
   * 也不吃满整档高度（并入 `.topbar-right` 的 flex 行）。
   * 默认 false 保持 M0 独立状态带（自带高度与底部分隔线）。
   */
  embedded?: boolean
  /**
   * 是否渲染「当前模型」chip。聊天路由的标题栏已经常驻模型指示时置 false，
   * 避免同一模型信息在顶栏出现两次（单一来源：路由标题栏）。
   */
  showModel?: boolean
}>(), {
  connection: 'ready',
  model: null,
  runningCount: 0,
  approvalCount: 0,
  showModel: true,
})

const emit = defineEmits<{
  (event: 'open-connection'): void
  (event: 'open-model'): void
  (event: 'filter-running'): void
  (event: 'open-approvals'): void
  (event: 'open-status'): void
}>()

const copy = useShellCopy()

function count(value: number | null | undefined): number | null {
  if (value === null || value === undefined) return null
  return Number.isFinite(value) ? Math.max(0, Math.trunc(value)) : null
}

const running = computed(() => count(props.runningCount))
const approvals = computed(() => count(props.approvalCount))
const signalTotal = computed(() => (running.value ?? 0) + (approvals.value ?? 0))

const connectionText = computed(() => fillCopy(copy.value.status.connectionLabel, {
  state: copy.value.status.connection[props.connection],
}))
/** 取不到模型时显示「—」，不渲染「未选择模型」这类推断文案。 */
const MISSING_VALUE = '—'
const modelLabel = computed(() => props.model?.trim() || MISSING_VALUE)
const modelText = computed(() => fillCopy(copy.value.status.modelLabel, { model: modelLabel.value }))
const runningText = computed(() => running.value === null
  ? fillCopy(copy.value.status.runningLabel, { count: MISSING_VALUE })
  : fillCopy(copy.value.status.runningLabel, { count: running.value }))
const approvalsText = computed(() => approvals.value === null
  ? fillCopy(copy.value.status.approvalsLabel, { count: MISSING_VALUE })
  : fillCopy(copy.value.status.approvalsLabel, { count: approvals.value }))
/** 数字单独成节点：字重/字号可与文案分开，三个计数列宽一致（tabular-nums）。
    文案模板里 `{count}` 都在句尾，取前半段作文本标签；改动模板结构而不改 i18n 资源。 */
function copyPrefix(template: string): string {
  return template.split('{count}')[0].trimEnd()
}
const runningPrefix = computed(() => copyPrefix(copy.value.status.runningLabel))
const approvalsPrefix = computed(() => copyPrefix(copy.value.status.approvalsLabel))
const statusUnknown = computed(() => running.value === null || approvals.value === null)
const statusText = computed(() => fillCopy(copy.value.status.statusLabel, {
  count: statusUnknown.value ? MISSING_VALUE : signalTotal.value,
}))

const rootRef = ref<HTMLElement | null>(null)
const measuredWidth = ref(0)

const effectiveWidth = computed(() => {
  const provided = props.containerWidth
  return typeof provided === 'number' && Number.isFinite(provided)
    ? provided
    : measuredWidth.value
})
const tier = computed(() => shellTopbarTier(effectiveWidth.value))
const bandHeight = computed(() => shellTopbarHeight(tier.value))

let observer: ResizeObserver | null = null

function syncWidth() {
  const provided = props.containerWidth
  if (typeof provided === 'number' && Number.isFinite(provided)) return
  const element = rootRef.value
  if (!element) return
  const rect = typeof element.getBoundingClientRect === 'function'
    ? element.getBoundingClientRect()
    : null
  measuredWidth.value = element.clientWidth || rect?.width || 0
}

onMounted(() => {
  syncWidth()
  if (typeof ResizeObserver !== 'undefined' && rootRef.value) {
    observer = new ResizeObserver(syncWidth)
    observer.observe(rootRef.value)
  }
})

onUnmounted(() => {
  observer?.disconnect()
  observer = null
})

watch(() => props.containerWidth, syncWidth)
</script>

<style scoped>
/* 高度由 shellLayout 的档位函数给出（内联 style），这里不写死 52/48/40。
   token 纪律：颜色全部来自语义 token / color-mix，圆角只用 --radius-*。 */
.status-band {
  box-sizing: border-box;
  align-items: center;
  background: color-mix(in srgb, var(--bg-surface) 88%, transparent);
  border-bottom: 1px solid var(--border);
  color: var(--text-muted);
  display: flex;
  flex-wrap: nowrap;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  min-width: 0;
  overflow: hidden;
  padding: 0 var(--sp-3);
  width: 100%;
}

/* 嵌入真实顶栏：不画独立条带的背景/下边框，也不吃满 52/48/40 整档高度，
   chip 作为 `.topbar-right` 的普通 flex 项参与排布。 */
.status-band--embedded {
  background: transparent;
  border-bottom: 0;
  height: auto;
  padding: 0;
  width: auto;
}

.status-band__chip {
  align-items: center;
  background: var(--bg-surface-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  cursor: pointer;
  display: inline-flex;
  flex: 0 0 auto;
  gap: 5px;
  /* 32px 点击目标下限（batch-5 触达审计）。chip 自带 overflow:hidden，无法用
     ::after 扩点击区，因此直接把 28px 轨道抬到 32px；顶栏高 36px，仍居中不换行。 */
  height: 32px;
  /* 窄屏只留图标时宽度会塌到 20px，低于 WCAG 2.5.8 的 24×24 下限
     （390 / 320 实测：w=20 h=32）。min-width 撑住热区，图标仍居中；
     max-width 仍负责长标签截断。 */
  min-width: 32px;
  max-width: 480px;
  overflow: hidden;
  padding: 0 var(--sp-2);
  white-space: nowrap;
}

.status-band__chip:hover {
  background: var(--bg-elevated);
  color: var(--text);
}

.status-band__chip:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.status-band__chip--alert,
.status-band__chip--summary.is-blocking {
  background: color-mix(in srgb, var(--danger) 9%, var(--bg-surface-2));
  border-color: color-mix(in srgb, var(--danger) 35%, var(--border));
  color: color-mix(in srgb, var(--danger) 85%, var(--text));
}

/* 「未知」不是「有阻塞」：计数读不到时保持中性 chip，只有真实 >0 才染红。 */
.status-band__chip--unknown {
  background: var(--bg-surface-2);
  border-color: var(--border);
  color: var(--text-muted);
}

.status-band__chip--summary {
  border-color: var(--border-strong);
  color: var(--text);
}

.status-band__chip--summary .status-band__badge {
  background: var(--accent-deep);
  border-radius: var(--radius-pill);
  color: var(--text);
  display: inline-grid;
  font-size: var(--fs-2xs);
  font-weight: 700;
  height: 16px;
  min-width: 24px;
  padding: 0 var(--sp-1);
  place-items: center;
}

.status-band__chip--summary.is-blocking .status-band__badge {
  background: var(--danger);
  color: var(--bg);
}

.status-band__dot {
  border-radius: var(--radius-pill);
  flex: 0 0 auto;
  height: 6px;
  width: 6px;
}

.status-band__dot.is-ready {
  background: var(--ok);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--ok) 14%, transparent);
}

.status-band__dot.is-connecting,
.status-band__dot.is-not_ready {
  background: var(--warn);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--warn) 14%, transparent);
}

.status-band__dot.is-disconnected {
  background: var(--danger);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--danger) 14%, transparent);
}

/* 预览后端：既不是故障（红）也不是就绪（绿），用中性强调色。 */
.status-band__dot.is-preview_only {
  background: var(--accent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 14%, transparent);
}

.status-band--ultra .status-band__chip--conn {
  gap: 0;
  height: 22px;
  padding: 0 6px;
}

.status-band__label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  font-size: var(--fs-2xs);
  font-weight: 500;
  color: var(--text-dim);
}

/* 计数是这一带唯一需要「扫读」的东西：比标签大一档、比标签重一档，
   等宽数字让 2/3/10 这类切换不推挤相邻 chip。 */
.status-band__num {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text);
  font-variant-numeric: tabular-nums;
}
</style>
