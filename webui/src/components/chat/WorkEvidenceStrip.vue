<!-- 工作证据条（Work Evidence Strip）：把「智能体此刻做了什么」变成一行可读事实。
     竞品实测（2026-11-01，截图见 artifacts/competitive-ui-2026-11-01/）：
     Trae「已读取 14 个文件，执行 12 条命令」/ WorkBuddy 逐行留证据 /
     Qoder「已压缩上下文」。共同点不是动画，而是数量级证据。CommandDeck 只有
     相位与原因，这里补上计数。

     纪律：只在 deriveWorkEvidence 判定 visible 时渲染（零不显示）；失败才是
     danger、上下文告警才是 warn；只有压缩状态带 role="status"/aria-live，
     其余计数不加 live region，避免每次 tick 都刷屏。计数变化只做 opacity 过渡。 -->
<template>
  <div v-if="evidence.visible" class="work-evidence" data-testid="work-evidence">
    <template v-for="(item, index) in evidence.items" :key="item.id">
      <span v-if="index > 0" class="work-evidence__sep" aria-hidden="true">·</span>
      <span
        class="work-evidence__item"
        :class="`work-evidence__item--${item.tone}`"
        :data-testid="`work-evidence-${item.id}`"
        :data-tone="item.tone"
      >
        <Icon :name="ICONS[item.id]" :size="12" />
        <Transition name="we-count" mode="out-in">
          <span :key="item.count" class="work-evidence__text">{{ label(item) }}</span>
        </Transition>
      </span>
    </template>
    <span
      v-if="evidence.compacting"
      class="work-evidence__compacting"
      data-testid="work-evidence-compacting"
      role="status"
      aria-live="polite"
    >
      <Icon name="refresh" :size="12" />
      <span class="work-evidence__text">{{ t('chat.workEvidence.compacting') }}</span>
    </span>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { deriveWorkEvidence, type WorkEvidenceId, type WorkEvidenceItem } from '@/composables/chat/useWorkEvidence'
import type { WorkPhaseKind } from '@/composables/shell/useWorkPhase'
import type { IconName } from '@/utils/icons'

const props = withDefaults(
  defineProps<{
    stepCount?: number
    failureCount?: number
    activeToolCount?: number
    phase?: WorkPhaseKind
    contextAlert?: string
    compacting?: boolean
  }>(),
  {
    stepCount: 0,
    failureCount: 0,
    activeToolCount: 0,
    phase: 'idle',
    contextAlert: '',
    compacting: false,
  },
)

const { t } = useI18n()

const ICONS: Record<WorkEvidenceId, IconName> = {
  steps: 'listChecks',
  failures: 'alertTriangle',
  tools: 'terminal',
  context: 'gauge',
}

// 键名逐条写死，既让 check-i18n 的源码扫描看得见，也避免拼错键时静默渲染原始 key。
const LABEL_KEYS: Record<WorkEvidenceId, string> = {
  steps: 'chat.workEvidence.steps',
  failures: 'chat.workEvidence.failures',
  tools: 'chat.workEvidence.tools',
  context: 'chat.workEvidence.context',
}

const evidence = computed(() =>
  deriveWorkEvidence({
    stepCount: props.stepCount,
    failureCount: props.failureCount,
    activeToolCount: props.activeToolCount,
    phase: props.phase,
    contextAlert: props.contextAlert,
    compacting: props.compacting,
  }),
)

function label(item: WorkEvidenceItem): string {
  return t(LABEL_KEYS[item.id], { count: item.count })
}
</script>

<style scoped>
.work-evidence {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  box-sizing: border-box;
  min-height: 26px;
  padding: 0 var(--sp-4);
  border-top: 1px solid var(--hairline);
  border-bottom: 1px solid var(--hairline);
  background: color-mix(in srgb, var(--bg-elevated) 60%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
}

.work-evidence__item {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  min-width: 0;
  white-space: nowrap;
}

.work-evidence__item--normal {
  color: var(--text-muted);
}

.work-evidence__item--warn {
  color: var(--warn);
}

.work-evidence__item--danger {
  color: var(--danger);
}

.work-evidence__sep {
  color: var(--text-dim);
}

.work-evidence__compacting {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  margin-left: auto;
  color: var(--info);
  white-space: nowrap;
}

.work-evidence__text {
  line-height: 1;
}

/* 计数变化只做 opacity 过渡；不允许位移/弹簧。 */
.we-count-enter-active,
.we-count-leave-active {
  transition: opacity var(--dur-fast) var(--ease-standard);
}

.we-count-enter-from,
.we-count-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .we-count-enter-active,
  .we-count-leave-active {
    transition: none;
  }
}
</style>
