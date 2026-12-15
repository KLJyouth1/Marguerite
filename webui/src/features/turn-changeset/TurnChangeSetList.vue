<!--
  回合变更清单（紧凑、默认折叠）。

  与「本轮小结」共用同一张卡：这里只负责清单本身，指标由 TurnSummaryCard 渲染。
  每一条都必须带 `evidence.source`（文件台账 / 工件台账）——没有真实来源的行不会
  出现在这个列表里；空回合明确显示「本轮未修改任何文件」。
-->
<template>
  <section class="tcs" data-testid="turn-changeset" :data-state="state">
    <div class="tcs__bar">
      <button
        type="button"
        class="tcs__toggle"
        :aria-expanded="expanded"
        :title="t('chat.turnChangeset.toggle')"
        data-testid="turn-changeset-toggle"
        @click="toggleExpanded"
      >
        <Icon name="fileText" :size="12" aria-hidden="true" />
        <span class="tcs__title">{{ headline }}</span>
        <span v-if="summary.added || summary.removed" class="tcs__delta">
          <span v-if="summary.added" class="tcs__delta--add">+{{ summary.added }}</span>
          <span v-if="summary.removed" class="tcs__delta--del">−{{ summary.removed }}</span>
        </span>
        <Icon
          v-if="entries.length"
          :name="expanded ? 'chevronDown' : 'chevronRight'"
          :size="11"
          aria-hidden="true"
        />
      </button>

      <button
        v-if="canRevert && !confirming"
        type="button"
        class="tcs__action tcs__action--danger"
        :disabled="reverting"
        data-testid="turn-changeset-revert"
        @click="askRevert()"
      >
        <Icon name="skipBack" :size="11" aria-hidden="true" />
        <span>{{ t('chat.turnChanges.revert') }}</span>
      </button>
    </div>

    <p v-if="state === 'unscoped'" class="tcs__note" data-testid="turn-changeset-unscoped">
      {{ t('chat.turnChangeset.unscoped') }}
    </p>
    <p v-else-if="state === 'degraded'" class="tcs__note" data-testid="turn-changeset-degraded">
      {{ t('chat.turnChangeset.degraded') }}
    </p>
    <p v-else-if="state === 'error'" class="tcs__note tcs__note--danger" data-testid="turn-changeset-error">
      {{ errorMessage || t('chat.turnChangeset.error') }}
    </p>
    <p
      v-else-if="state !== 'loading' && entries.length === 0"
      class="tcs__note"
      data-testid="turn-changeset-empty"
    >
      {{ t('chat.turnChangeset.empty') }}
    </p>
    <p v-else-if="state === 'loading'" class="tcs__note">{{ t('chat.turnChangeset.loading') }}</p>

    <ul v-if="expanded && entries.length" class="tcs__list" data-testid="turn-changeset-list">
      <li
        v-for="entry in visibleEntries"
        :key="entry.id"
        class="tcs__row"
        data-testid="turn-changeset-row"
        :data-kind="entry.kind"
        :data-op="entry.op"
        :data-source="entry.evidence.source"
      >
        <span class="tcs__op" :class="`tcs__op--${entry.op}`">{{ opLabel(entry.op) }}</span>
        <code class="tcs__path" :title="evidenceTitle(entry)">{{ entry.path }}</code>
        <span class="tcs__stats">
          <template v-if="entry.kind === 'artifact'">
            <span>{{ formatSizeLabel(entry.size) }}</span>
            <span v-if="entry.evidence.version" class="tcs__version">
              {{ t('chat.turnChangeset.version', { v: entry.evidence.version }) }}
            </span>
          </template>
          <template v-else>
            <span class="tcs__delta--add">+{{ entry.added ?? 0 }}</span>
            <span class="tcs__delta--del">−{{ entry.removed ?? 0 }}</span>
          </template>
        </span>
        <span class="tcs__source">{{ sourceLabel(entry) }}</span>
        <button
          v-if="entry.revertable && canRevert"
          type="button"
          class="tcs__row-action"
          :title="t('chat.turnChangeset.revertOne')"
          :aria-label="t('chat.turnChangeset.revertOne')"
          :disabled="reverting"
          data-testid="turn-changeset-revert-row"
          @click="askRevert(entry.path)"
        >
          <Icon name="skipBack" :size="11" aria-hidden="true" />
        </button>
        <span
          v-else-if="entry.kind === 'artifact'"
          class="tcs__lock"
          :title="t('chat.turnChangeset.artifactNoSnapshot')"
          data-testid="turn-changeset-artifact-lock"
        >
          <Icon name="lock" :size="11" aria-hidden="true" />
        </span>
      </li>
    </ul>

    <!-- 清单上限（设计稿 §三：改动 L1 ≤5 行）：超出的部分不铺开，但必须写明
         「另有 N 项」并给一个真实可点的展开 —— 不给一个指向别处、却查不到这几项的入口。 -->
    <button
      v-if="expanded && (hiddenCount > 0 || showAll)"
      type="button"
      class="tcs__more"
      data-testid="turn-changeset-more"
      :data-hidden="hiddenCount"
      @click="showAll = !showAll"
    >
      {{ showAll ? t('chat.turnChangeset.fewerRows') : t('chat.turnChangeset.moreRows', { n: hiddenCount }) }}
    </button>

    <div v-if="confirming" class="tcs__confirm">
      <p class="tcs__note">
        {{ confirmingPath
          ? t('chat.turnChangeset.confirmOne', { path: confirmingPath })
          : t('chat.turnChanges.confirmHint') }}
      </p>
      <button type="button" class="tcs__action" :disabled="reverting" @click="cancelRevert">
        {{ t('common.cancel') }}
      </button>
      <button
        type="button"
        class="tcs__action tcs__action--solid"
        :disabled="reverting"
        data-testid="turn-changeset-confirm"
        @click="confirmRevert"
      >
        {{ reverting ? t('chat.turnChanges.reverting') : t('chat.turnChanges.revert') }}
      </button>
    </div>

    <p v-if="reverting" class="tcs__note" role="status" aria-live="polite">
      {{ t('chat.turnChanges.revertingStatus', { n: entries.length }) }}
    </p>
    <p v-if="failureText" class="tcs__note tcs__note--danger" role="alert">
      {{ failureText }}
    </p>
  </section>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useTurnSurface } from '@/composables/chat/turnSurfaceExclusion'
import type { ChangeSetEntry, ChangeSetSummary } from './model'
import { formatSizeLabel } from './model'
import type {
  ChangeSetRevertFailure,
  ChangeSetState,
} from './useTurnChangeSet'

const props = defineProps<{
  entries: ChangeSetEntry[]
  summary: ChangeSetSummary
  state: ChangeSetState
  errorMessage?: string
  canRevert: boolean
  reverting: boolean
  failures: ChangeSetRevertFailure[]
  /** 同一回合的展开互斥键；缺省时退化为本组件内部折叠，不影响他人。 */
  exclusiveKey?: string
}>()

const emit = defineEmits<{
  revert: [paths?: string[]]
}>()

const { t } = useI18n()
const expanded = ref(false)
const confirming = ref(false)
const confirmingPath = ref('')

/**
 * 展开后的行数上限（设计稿 §三：改动 L1 ≤5 行）。
 * 超过就写明「另有 N 项」并给一个真实可点的展开；摘要里的总数与展开后的行数
 * 因此始终对得上（被折叠的部分有明确计数，不会悄悄消失）。
 */
const MAX_ROWS = 5
const showAll = ref(false)
const visibleEntries = computed(() =>
  showAll.value ? props.entries : props.entries.slice(0, MAX_ROWS),
)
const hiddenCount = computed(() => props.entries.length - visibleEntries.value.length)

// 换一轮 / 重新加载时回到「只列前 5 行」，不把上一次的「全部展开」带过来。
watch(() => props.entries, () => { showAll.value = false })
const surface = useTurnSurface(() => props.exclusiveKey || '', 'changeset')
watch(surface.isActive, (active) => {
  if (!active && expanded.value) expanded.value = false
})

/** 展开任一证据面时，把同一回合的其余证据面收起来。 */
function toggleExpanded() {
  if (expanded.value) {
    expanded.value = false
    surface.release()
    return
  }
  expanded.value = true
  if (props.exclusiveKey) surface.claim()
}

const headline = computed(() => {
  if (props.state === 'loading') return t('chat.turnChangeset.loading')
  if (!props.entries.length) return t('chat.turnChangeset.label')
  return t('chat.turnChangeset.title', { n: props.entries.length })
})

const failureText = computed(() => {
  const first = props.failures[0]
  if (!first) return ''
  let text = ''
  if (first.code === 'no_snapshot') {
    text = t('chat.turnChanges.noSnapshot', { path: first.path })
  } else if (first.code === 'ledger_unavailable') {
    text = t('chat.turnChanges.ledgerUnavailable', { path: first.path })
  } else if (first.code === 'artifact_no_snapshot') {
    text = t('chat.turnChangeset.artifactNoSnapshot')
  } else {
    text = first.error
      ? t('chat.turnChanges.revertFailedWithError', { path: first.path, error: first.error })
      : t('chat.turnChanges.revertFailed', { path: first.path })
  }
  const rest = props.failures.length - 1
  return rest > 0 ? `${text} ${t('chat.turnChanges.moreFailures', { n: rest })}` : text
})

function opLabel(op: ChangeSetEntry['op']): string {
  if (op === 'create' || op === 'modify' || op === 'delete') {
    return t(`chat.fileChange.${op}`)
  }
  return t(`chat.turnChangeset.op.${op}`)
}

function sourceLabel(entry: ChangeSetEntry): string {
  if (entry.evidence.source === 'artifacts.list') return t('chat.turnChangeset.source.artifact')
  return entry.kind === 'config'
    ? t('chat.turnChangeset.source.config')
    : t('chat.turnChangeset.source.file')
}

function evidenceTitle(entry: ChangeSetEntry): string {
  const parts = [entry.path, entry.evidence.source]
  if (entry.evidence.tool) parts.push(entry.evidence.tool)
  if (entry.evidence.ts) parts.push(new Date(entry.evidence.ts * 1000).toLocaleString())
  return parts.join('\n')
}

function askRevert(path = '') {
  confirmingPath.value = path
  confirming.value = true
  expanded.value = true
}

function cancelRevert() {
  confirming.value = false
  confirmingPath.value = ''
}

function confirmRevert() {
  const paths = confirmingPath.value ? [confirmingPath.value] : undefined
  confirming.value = false
  confirmingPath.value = ''
  emit('revert', paths)
}

/** 供「下一步建议」复用同一条回退入口：打开两段式确认，而不是另起一套逻辑。 */
function requestRevert() {
  if (!props.canRevert || props.reverting) return
  askRevert()
}

defineExpose({ requestRevert })
</script>

<style scoped>
.tcs {
  width: 100%;
  min-width: 0;
  border-top: 1px solid var(--hairline);
  font-size: var(--fs-xs);
}

.tcs__bar {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  padding-top: var(--sp-1);
}

.tcs__toggle {
  display: flex;
  flex: 1 1 auto;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  padding: 2px 0;
  border: 0;
  background: transparent;
  color: var(--text);
  font: inherit;
  text-align: start;
  cursor: pointer;
}

.tcs__toggle:focus-visible,
.tcs__action:focus-visible,
.tcs__row-action:focus-visible,
.tcs__more:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

.tcs__title {
  min-width: 0;
  overflow: hidden;
  color: var(--text-muted);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tcs__delta,
.tcs__stats {
  display: inline-flex;
  flex: 0 0 auto;
  gap: var(--sp-1);
  font-family: var(--font-mono);
  font-variant-numeric: tabular-nums;
}

.tcs__delta--add {
  color: var(--ok);
}

.tcs__delta--del {
  color: var(--danger);
}

.tcs__action {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  gap: var(--sp-1);
  padding: 1px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  cursor: pointer;
}

.tcs__action:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text);
}

.tcs__action:disabled {
  opacity: var(--state-disabled-opacity);
  cursor: not-allowed;
}

.tcs__action--danger {
  border-color: color-mix(in srgb, var(--danger) 30%, transparent);
  color: var(--danger);
}

.tcs__action--solid {
  background: var(--danger);
  border-color: var(--danger);
  color: var(--bg);
}

.tcs__note {
  margin: 0;
  padding: var(--sp-1) 0 0;
  color: var(--text-muted);
  line-height: 1.5;
}

.tcs__note--danger {
  color: var(--danger);
}

.tcs__list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin: var(--sp-1) 0 0;
  padding: var(--sp-1) 0 0;
  border-top: 1px dashed var(--hairline);
  list-style: none;
}

.tcs__row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  padding: 1px 0;
}

.tcs__op {
  flex: 0 0 auto;
  min-width: 2.4em;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-xs);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-weight: 600;
  text-align: center;
}

.tcs__op--create {
  background: color-mix(in srgb, var(--ok) 14%, transparent);
  color: var(--ok);
}

.tcs__op--modify {
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  color: var(--warn);
}

.tcs__op--delete {
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
}

.tcs__op--move,
.tcs__op--copy {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--accent);
}

.tcs__path {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tcs__stats {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.tcs__version {
  color: var(--text-dim);
}

.tcs__source {
  flex: 0 0 auto;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.tcs__row-action,
.tcs__lock {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  width: 1.4rem;
  height: 1.4rem;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-dim);
}

.tcs__row-action {
  cursor: pointer;
}

.tcs__row-action:hover:not(:disabled) {
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  color: var(--danger);
}

.tcs__row-action:disabled {
  cursor: not-allowed;
  opacity: var(--state-disabled-opacity);
}

/* 行数上限的展开入口：与 `.tcs__action` 同一套按钮语法，只是更轻（无危险色）。 */
.tcs__more {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  margin-top: var(--sp-1);
  padding: 1px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  cursor: pointer;
  transition:
    color var(--dur-fast) var(--ease-standard),
    background-color var(--dur-fast) var(--ease-standard);
}

.tcs__more:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.tcs__confirm {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
  margin-top: var(--sp-1);
}

.tcs__confirm .tcs__note {
  flex: 1 1 100%;
}

@media (max-width: 640px) {
  .tcs__source {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .tcs__more {
    transition: none;
  }
}
</style>
