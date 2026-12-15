<template>
  <article class="file-change-card" :data-kind="safeKind" :data-expanded="expanded ? 'true' : 'false'">
    <button
      type="button"
      class="file-change-card__header"
      :aria-expanded="expanded ? 'true' : 'false'"
      :aria-label="t('chat.fileChange.toggle', { path: safePath })"
      @click="expanded = !expanded"
    >
      <span class="file-change-card__chevron" aria-hidden="true">{{ expanded ? '▾' : '▸' }}</span>
      <span class="file-change-card__badge" :class="`file-change-card__badge--${safeKind}`">{{ kindLabel }}</span>
      <span class="file-change-card__path" data-testid="file-change-path" :title="safePath">{{ safePath || '—' }}</span>
      <span class="file-change-card__meta" data-testid="file-change-summary">{{ summaryLabel }}</span>
    </button>

    <div v-if="expanded" class="file-change-card__diff" role="region">
      <div
        v-for="(line, index) in diffLines"
        :key="index"
        class="file-change-card__line"
        :data-type="line.type"
      >
        <span class="file-change-card__line-mark" aria-hidden="true">{{ lineMark(line.type) }}</span>
        <span class="file-change-card__line-text">{{ line.text || ' ' }}</span>
      </div>
      <div v-if="!diffLines.length" class="file-change-card__empty" data-testid="file-change-empty">
        {{ t('chat.fileChange.noContent') }}
      </div>
    </div>

    <div class="file-change-card__actions">
      <button
        type="button"
        class="file-change-card__action file-change-card__action--accept"
        :disabled="accepted || !safePath"
        @click="accept"
      >
        <Icon v-if="accepted" name="check" :size="13" />
        <span>{{ accepted ? t('chat.fileChange.accepted') : t('chat.fileChange.accept') }}</span>
      </button>
      <button
        type="button"
        class="file-change-card__action file-change-card__action--reject"
        :disabled="rejecting || !safePath"
        @click="reject"
      >
        <span>{{ t('chat.fileChange.reject') }}</span>
      </button>
    </div>
  </article>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { FileChangePayload } from '@/types/rpc'
import { diffLines as computeDiffLines, diffStats } from '@/utils/chat/fileDiff'

const props = withDefaults(defineProps<{
  change: unknown
  /** 回滚进行中：禁用「拒绝」按钮，避免重复提交。 */
  rejecting?: boolean
  /** 由外层（抽屉「接受全部」）控制的已接受状态；不传时沿用卡片本地状态。 */
  accepted?: boolean
}>(), { accepted: undefined })

const emit = defineEmits<{
  accept: [change: FileChangePayload]
  reject: [change: FileChangePayload]
}>()

const { t } = useI18n()

const expanded = ref(false)
const locallyAccepted = ref(false)
const accepted = computed(() => props.accepted ?? locallyAccepted.value)

/** Malformed events must degrade to —/no diff and never emit an action payload. */
const safeChange = computed<Record<string, unknown>>(() =>
  props.change !== null && typeof props.change === 'object' && !Array.isArray(props.change)
    ? props.change as Record<string, unknown>
    : {},
)
const safePath = computed(() => typeof safeChange.value.path === 'string' ? safeChange.value.path : '')
const actionChange = computed(() => props.change as FileChangePayload)
const safeKind = computed(() => {
  const kind = safeChange.value.kind
  return kind === 'create' || kind === 'delete' || kind === 'modify' ? kind : 'modify'
})
const readableDiff = computed(() =>
  typeof safeChange.value.before === 'string' && typeof safeChange.value.after === 'string',
)
const diffLines = computed(() => readableDiff.value
  ? computeDiffLines(safeChange.value.before as string, safeChange.value.after as string)
  : [])

const kindLabel = computed(() => {
  switch (safeKind.value) {
    case 'create': return t('chat.fileChange.create')
    case 'delete': return t('chat.fileChange.delete')
    default: return t('chat.fileChange.modify')
  }
})

const summaryLabel = computed(() => {
  if (!readableDiff.value) return '—'
  const { added, removed } = diffStats(diffLines.value)
  const parts: string[] = []
  if (added) parts.push(`+${added}`)
  if (removed) parts.push(`-${removed}`)
  return parts.length ? parts.join(' ') : t('chat.fileChange.unchanged')
})

function lineMark(type: 'ctx' | 'del' | 'add'): string {
  if (type === 'add') return '+'
  if (type === 'del') return '-'
  return ' '
}

function accept() {
  if (accepted.value || !safePath.value) return
  locallyAccepted.value = true
  emit('accept', actionChange.value)
}

function reject() {
  if (!safePath.value) return
  emit('reject', actionChange.value)
}
</script>

<style scoped>
.file-change-card {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  overflow: hidden;
}

.file-change-card__header {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  padding: var(--sp-2) var(--sp-3);
  border: 0;
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}

.file-change-card__header:hover {
  background: var(--bg-hover);
}

.file-change-card__chevron {
  flex: 0 0 auto;
  width: 12px;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.file-change-card__badge {
  flex: 0 0 auto;
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.file-change-card__badge--create {
  color: var(--ok);
  background: color-mix(in srgb, var(--ok) 12%, transparent);
}

.file-change-card__badge--modify {
  color: var(--accent);
  background: color-mix(in srgb, var(--accent) 12%, transparent);
}

.file-change-card__badge--delete {
  color: var(--danger);
  background: color-mix(in srgb, var(--danger) 12%, transparent);
}

.file-change-card__path {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.file-change-card__meta {
  flex: 0 0 auto;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}

.file-change-card__diff {
  display: flex;
  flex-direction: column;
  max-height: 320px;
  overflow: auto;
  border-top: 1px solid var(--border);
  background: var(--bg);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  line-height: 1.5;
}

.file-change-card__line {
  display: flex;
  min-width: max-content;
  padding: 0 var(--sp-3);
}

.file-change-card__line[data-type='add'] {
  background: color-mix(in srgb, var(--ok) 10%, transparent);
  color: color-mix(in srgb, var(--ok) 80%, var(--text));
}

.file-change-card__line[data-type='del'] {
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  color: color-mix(in srgb, var(--danger) 80%, var(--text));
}

.file-change-card__line[data-type='ctx'] {
  color: var(--text-muted);
}

.file-change-card__line-mark {
  flex: 0 0 auto;
  width: 16px;
  user-select: none;
  text-align: center;
  opacity: 0.6;
}

.file-change-card__line-text {
  white-space: pre;
}

.file-change-card__empty {
  padding: var(--sp-2) var(--sp-3);
  color: var(--text-muted);
  font-family: var(--font-sans);
  font-size: var(--fs-xs);
}

.file-change-card__actions {
  display: flex;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-top: 1px solid var(--border);
}

.file-change-card__action {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  height: 26px;
  padding: 0 var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  font-size: var(--fs-xs);
  cursor: pointer;
}

.file-change-card__action--accept {
  color: var(--ok);
}

.file-change-card__action--reject {
  color: var(--danger);
}

.file-change-card__action:hover {
  border-color: color-mix(in srgb, currentColor 35%, var(--border));
}

.file-change-card__action:disabled {
  cursor: default;
  opacity: 0.6;
}
</style>
