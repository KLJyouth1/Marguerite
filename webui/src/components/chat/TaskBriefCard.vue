<template>
  <article
    class="brief-card"
    :class="`brief-card--${brief.phase}`"
    :data-brief-id="brief.briefId || undefined"
    data-testid="task-brief-card"
    :aria-labelledby="titleId"
  >
    <header class="brief-card__header">
      <div class="brief-card__identity">
        <span class="brief-card__icon" aria-hidden="true">
          <Icon name="listChecks" :size="17" />
        </span>
        <span class="brief-card__eyebrow">{{ t('chat.brief.label') }}</span>
        <span v-if="brief.briefId" class="brief-card__revision">
          {{ t('chat.brief.revision', { n: brief.revision }) }}
        </span>
        <span class="brief-card__state" :data-phase="brief.phase">
          {{ t(`chat.brief.phase.${brief.phase}`) }}
        </span>
      </div>
      <button
        type="button"
        class="brief-card__disclosure"
        :aria-label="expanded ? t('chat.brief.actions.collapse') : t('chat.brief.actions.expand')"
        :title="expanded ? t('chat.brief.actions.collapse') : t('chat.brief.actions.expand')"
        :aria-expanded="expanded"
        :aria-controls="bodyId"
        data-testid="brief-toggle"
        @click="expanded = !expanded"
      >
        <Icon :name="expanded ? 'collapse' : 'expand'" :size="15" aria-hidden="true" />
      </button>
    </header>

    <!-- answer-first：卡片是过程不是答案。默认收成一行摘要（目标优先，缺失回退
         原话截断，再缺失如实显示「未提供」），七段详情展开才可见。 -->
    <p :id="titleId" class="brief-card__summary" data-testid="brief-summary">
      {{ summaryLine }}
    </p>

    <dl
      v-if="hasGlance"
      class="brief-card__glance"
      data-testid="brief-glance"
      :aria-label="t('chat.brief.glanceLabel')"
    >
      <div class="brief-card__glance-item">
        <dt>{{ t('chat.brief.sections.steps') }}</dt>
        <dd>{{ brief.brief.steps.length }}</dd>
      </div>
      <div class="brief-card__glance-item">
        <dt>{{ t('chat.brief.sections.acceptance') }}</dt>
        <dd>{{ brief.brief.acceptance.length }}</dd>
      </div>
      <div class="brief-card__glance-item brief-card__glance-item--deliverable">
        <dt>{{ t('chat.brief.sections.deliverable') }}</dt>
        <dd :title="brief.brief.deliverableFormat || undefined">
          {{ brief.brief.deliverableFormat || t('chat.brief.empty') }}
        </dd>
      </div>
    </dl>

    <div v-show="expanded" :id="bodyId" class="brief-card__body">
      <p v-if="brief.errorCode" class="brief-card__notice" data-testid="brief-error" :data-code="brief.errorCode">
        <Icon name="alertTriangle" :size="14" aria-hidden="true" />
        <span>{{ errorCopy }}</span>
      </p>
      <p v-if="brief.conflict" class="brief-card__notice brief-card__notice--conflict" data-testid="brief-conflict">
        <Icon name="refresh" :size="14" aria-hidden="true" />
        <span>{{ t('chat.brief.conflict') }}</span>
        <button
          type="button"
          class="brief-card__inline-btn"
          data-testid="brief-reload"
          :disabled="busy"
          @click="emit('reload', brief.briefId)"
        >{{ workingLabel('reload', 'chat.brief.actions.reload') }}</button>
      </p>

      <figure v-if="brief.verbatim" class="brief-card__verbatim" data-testid="brief-verbatim">
        <figcaption class="brief-card__verbatim-label">{{ t('chat.brief.verbatimLabel') }}</figcaption>
        <blockquote>{{ brief.verbatim }}</blockquote>
      </figure>

      <!-- 七段 + openQuestions。空字段一律如实「未提供」，不出现占位假数据。 -->
      <section
        v-for="key in SECTION_KEYS"
        :key="key"
        class="brief-card__section"
        :data-testid="`brief-section-${key}`"
      >
        <div class="brief-card__section-head">
          <h4 class="brief-card__section-label">{{ t(`chat.brief.sections.${key}`) }}</h4>
          <button
            v-if="brief.briefId && editing !== key"
            type="button"
            class="brief-card__inline-btn"
            :data-testid="`brief-edit-${key}`"
            :disabled="busy || brief.conflict"
            @click="startEdit(key)"
          >
            <Icon name="pencil" :size="12" aria-hidden="true" />
            {{ t('chat.brief.actions.edit') }}
          </button>
        </div>

        <!-- 编辑态（同一时刻只开一段，保存走 brief.update 乐观锁） -->
        <div v-if="editing === key && draft" class="brief-card__editor">
          <textarea
            v-if="key === 'goal'"
            v-model="draft.goal"
            class="brief-card__input brief-card__input--area"
            rows="2"
            data-testid="brief-input-goal"
          />
          <textarea
            v-else-if="key === 'background'"
            v-model="draft.background"
            class="brief-card__input brief-card__input--area"
            rows="2"
            data-testid="brief-input-background"
          />
          <input
            v-else-if="key === 'deliverable'"
            v-model="draft.deliverableFormat"
            class="brief-card__input"
            type="text"
            data-testid="brief-input-deliverable"
          />
          <template v-else>
            <div
              v-for="(item, index) in draftRows(key)"
              :key="index"
              class="brief-card__row"
              :data-testid="`brief-row-${key}-${index}`"
            >
              <input
                v-model="item.title"
                class="brief-card__input"
                type="text"
                :placeholder="t('chat.brief.rowTitle')"
              />
              <input
                v-if="key === 'steps'"
                v-model="item.detail"
                class="brief-card__input"
                type="text"
                :placeholder="t('chat.brief.rowDetail')"
              />
              <input
                v-if="key === 'resources'"
                v-model="item.ref"
                class="brief-card__input"
                type="text"
                :placeholder="t('chat.brief.rowRef')"
              />
              <input
                v-if="key === 'constraints'"
                v-model="item.kind"
                class="brief-card__input brief-card__input--narrow"
                type="text"
                :placeholder="t('chat.brief.rowKind')"
              />
              <label v-if="key === 'steps'" class="brief-card__check">
                <input v-model="item.parallelizable" type="checkbox" />
                <span>{{ t('chat.brief.parallelBadge') }}</span>
              </label>
              <label v-if="key === 'openQuestions'" class="brief-card__check">
                <input v-model="item.blocking" type="checkbox" />
                <span>{{ t('chat.brief.blockingBadge') }}</span>
              </label>
              <button
                type="button"
                class="brief-card__inline-btn"
                :aria-label="t('chat.brief.actions.removeRow')"
                :disabled="busy"
                @click="removeRow(key, index)"
              >
                <Icon name="trash" :size="12" aria-hidden="true" />
              </button>
            </div>
            <button
              type="button"
              class="brief-card__inline-btn"
              :data-testid="`brief-add-${key}`"
              :disabled="busy"
              @click="addRow(key)"
            >
              <Icon name="plus" :size="12" aria-hidden="true" />
              {{ t('chat.brief.actions.addRow') }}
            </button>
          </template>
          <div class="brief-card__editor-actions">
            <button
              type="button"
              class="btn btn--sm btn--primary"
              data-testid="brief-save"
              :disabled="busy || Boolean(brief.conflict)"
              @click="saveEdit"
            >{{ workingLabel('update', 'chat.brief.actions.save') }}</button>
            <button
              type="button"
              class="btn btn--sm btn--ghost"
              data-testid="brief-cancel"
              @click="cancelEdit"
            >{{ t('chat.brief.actions.cancel') }}</button>
          </div>
        </div>

        <!-- 只读态 -->
        <template v-else>
          <p v-if="isTextKey(key)" class="brief-card__section-value" :class="{ 'is-empty': !textOf(key) }">
            {{ textOf(key) || t('chat.brief.empty') }}
          </p>
          <p
            v-else-if="rowsOf(key).length === 0"
            class="brief-card__section-value is-empty"
            :data-testid="`brief-empty-${key}`"
          >{{ t('chat.brief.empty') }}</p>
          <ul v-else class="brief-card__rows">
            <li v-for="(item, index) in rowsOf(key)" :key="index" class="brief-card__row-view">
              <template v-if="key === 'resources'">
                <span class="brief-card__row-title">{{ item.label || t('chat.brief.empty') }}</span>
                <code v-if="item.ref" class="brief-card__row-ref">{{ item.ref }}</code>
              </template>
              <template v-else-if="key === 'constraints'">
                <span class="brief-card__row-title">{{ item.text || t('chat.brief.empty') }}</span>
                <span v-if="item.kind" class="brief-card__chip">{{ item.kind }}</span>
              </template>
              <template v-else-if="key === 'steps'">
                <span
                  class="brief-card__step-index"
                  data-testid="brief-step-index"
                  aria-hidden="true"
                >{{ index + 1 }}</span>
                <span class="brief-card__row-title">{{ item.title || t('chat.brief.empty') }}</span>
                <span v-if="item.detail" class="brief-card__row-detail">{{ item.detail }}</span>
                <span
                  v-if="item.parallelizable"
                  class="brief-card__chip brief-card__chip--parallel"
                  data-testid="brief-parallel-badge"
                >{{ t('chat.brief.parallelBadge') }}</span>
              </template>
              <template v-else-if="key === 'openQuestions'">
                <span class="brief-card__row-title">{{ item.text || t('chat.brief.empty') }}</span>
                <span
                  v-if="item.blocking"
                  class="brief-card__chip brief-card__chip--blocking"
                  data-testid="brief-blocking-badge"
                >{{ t('chat.brief.blockingBadge') }}</span>
              </template>
              <template v-else>
                <span class="brief-card__row-title">{{ item.text || t('chat.brief.empty') }}</span>
              </template>
            </li>
          </ul>
        </template>
      </section>
    </div>

    <footer class="brief-card__actions">
      <p
        v-if="brief.phase === 'executing' || brief.phase === 'done'"
        class="brief-card__running-note"
        data-testid="brief-executing-note"
      >
        <Icon name="play" :size="13" aria-hidden="true" />
        <span>{{ t(brief.phase === 'done' ? 'chat.brief.doneNote' : 'chat.brief.executingNote') }}</span>
        <code v-if="brief.runId" class="brief-card__row-ref" :title="brief.runId">{{ shortId(brief.runId) }}</code>
      </p>
      <template v-else>
        <button
          type="button"
          class="btn btn--sm btn--primary"
          data-testid="brief-confirm"
          :disabled="confirmDisabled"
          :title="blockingCount > 0 ? blockingNotice : undefined"
          @click="requestConfirm"
        >{{ workingLabel('confirm', 'chat.brief.actions.confirmRun') }}</button>
        <button
          type="button"
          class="btn btn--sm btn--ghost"
          data-testid="brief-regenerate"
          :disabled="actionsDisabled || !brief.verbatim"
          :title="!brief.verbatim ? t('chat.brief.empty') : undefined"
          @click="emit('regenerate', brief.briefId)"
        >{{ workingLabel('distill', 'chat.brief.actions.regenerate') }}</button>
      </template>
      <p
        v-if="blockingCount > 0 && brief.phase !== 'executing' && brief.phase !== 'done'"
        class="brief-card__blocking-note"
        data-testid="brief-blocking-unresolved"
        role="note"
      >{{ blockingNotice }}</p>
    </footer>
  </article>
</template>

<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import {
  cloneBriefSections,
  unresolvedBlockingQuestions,
  type BriefActionKind,
  type BriefRecord,
  type BriefSections,
} from '@/composables/chat/useBriefState'

/**
 * 任务简报卡（task #20）。纯展示 + 意图上抛：RPC 编排在
 * `useBriefState.createBriefController`，这里只 emit。
 *
 * 展开/收起默认收起（一行摘要），因为「答案先行」纪律：简报是过程，
 * 对话正文才是结果。确认执行后卡片转执行态，实时进度交给既有事件流
 * （live activity），卡片本身不重复造进度条。
 */
const props = withDefaults(defineProps<{
  brief: BriefRecord
  pendingAction?: BriefActionKind
  disabled?: boolean
}>(), {
  pendingAction: null,
  disabled: false,
})

const emit = defineEmits<{
  confirm: [briefId: string]
  regenerate: [briefId: string]
  update: [briefId: string, sections: BriefSections]
  reload: [briefId: string]
}>()

const { t } = useI18n()
const componentId = useId()
const titleId = `brief-card-title-${componentId}`
const bodyId = `brief-card-body-${componentId}`

type SectionKey = 'goal' | 'background' | 'resources' | 'constraints' | 'steps' | 'acceptance' | 'deliverable' | 'openQuestions'
const SECTION_KEYS: SectionKey[] = [
  'goal', 'background', 'resources', 'constraints', 'steps', 'acceptance', 'deliverable', 'openQuestions',
]
const TEXT_KEYS = ['goal', 'background', 'deliverable'] as const

const expanded = ref(false)
const editing = ref<SectionKey | null>(null)
const draft = ref<BriefSections | null>(null)

const busy = computed(() => props.pendingAction !== null)
const actionsDisabled = computed(() => props.disabled || busy.value)
const blockingCount = computed(() => unresolvedBlockingQuestions(props.brief.brief))
// No verified resolution/answer contract exists yet: unresolved stays blocking.
const blockingNotice = computed(() => {
  const questions = props.brief.brief.openQuestions
    .filter(q => q.blocking)
    .map(q => q.text)
    .filter(Boolean)
  const label = t('chat.brief.blockingBadge')
  return questions.length ? `${label}: ${questions.join('; ')}` : label
})
const confirmDisabled = computed(() =>
  actionsDisabled.value
  || !props.brief.briefId
  || props.brief.conflict
  || props.brief.phase === 'confirmed'
  || blockingCount.value > 0,
)

function requestConfirm() {
  // Guard the emit itself too; a disabled DOM button is not a security boundary.
  if (confirmDisabled.value) return
  emit('confirm', props.brief.briefId)
}

const summaryLine = computed(() => {
  const brief = props.brief
  const goal = brief.brief.goal.trim()
  if (goal) return goal
  const verbatim = brief.verbatim.trim()
  if (verbatim) return verbatim.length > 90 ? `${verbatim.slice(0, 90)}…` : verbatim
  return t('chat.brief.empty')
})

const hasGlance = computed(() => {
  const b = props.brief.brief
  return b.steps.length > 0 || b.acceptance.length > 0 || Boolean(b.deliverableFormat.trim())
})

const errorCopy = computed(() => {
  switch (props.brief.errorCode) {
    case 'llm_unavailable': return t('chat.brief.errors.llmUnavailable')
    case 'method_not_found': return t('chat.brief.errors.methodUnavailable')
    case 'unknown': return t('chat.brief.errors.unknown')
    default: return ''
  }
})

/** 切到新简报（distill / regenerate 后）时收起编辑态，避免草稿挂错对象。 */
watch(() => [props.brief.briefId, props.brief.sessionKey] as const, () => {
  editing.value = null
  draft.value = null
})

/**
 * 保存成功后修订号必然前进（controller.markSaved），此时才退编辑态；
 * 冲突时 revision 不动、conflict 翻真 —— 草稿留在原地供重载后对照。
 */
watch(() => props.brief.revision, (next, prev) => {
  if (next > prev && editing.value) {
    editing.value = null
    draft.value = null
  }
})

function workingLabel(kind: Exclude<BriefActionKind, null>, idleKey: string): string {
  return props.pendingAction === kind
    ? String(t(`chat.brief.working.${kind}`))
    : String(t(idleKey))
}

function isTextKey(key: SectionKey): key is typeof TEXT_KEYS[number] {
  return (TEXT_KEYS as readonly string[]).includes(key)
}

function textOf(key: SectionKey): string {
  if (key === 'goal') return props.brief.brief.goal
  if (key === 'background') return props.brief.brief.background
  if (key === 'deliverable') return props.brief.brief.deliverableFormat
  return ''
}

/** 编辑行为各列表条目的结构并集（各段只渲染自己用到的字段）。 */
interface RowItem {
  title?: string
  detail?: string
  label?: string
  ref?: string
  text?: string
  kind?: string
  parallelizable?: boolean
  blocking?: boolean
}

function rowsOf(key: SectionKey): RowItem[] {
  const brief = props.brief.brief
  if (key === 'resources') return brief.resources
  if (key === 'constraints') return brief.constraints
  if (key === 'steps') return brief.steps
  if (key === 'acceptance') return brief.acceptance
  if (key === 'openQuestions') return brief.openQuestions
  return []
}

/** 编辑态行绑定共用一个数组引用（draft 已深拷贝，直接 v-model 到条目）。 */
function draftRows(key: SectionKey): RowItem[] {
  const d = draft.value
  if (!d) return []
  if (key === 'resources') return d.resources
  if (key === 'constraints') return d.constraints
  if (key === 'steps') return d.steps
  if (key === 'acceptance') return d.acceptance
  if (key === 'openQuestions') return d.openQuestions
  return []
}

function startEdit(key: SectionKey) {
  draft.value = cloneBriefSections(props.brief.brief)
  editing.value = key
}

function cancelEdit() {
  editing.value = null
  draft.value = null
}

function addRow(key: SectionKey) {
  const d = draft.value
  if (!d) return
  if (key === 'resources') d.resources.push({ label: '', ref: '' })
  else if (key === 'constraints') d.constraints.push({ text: '', kind: '' })
  else if (key === 'steps') d.steps.push({ title: '', detail: '', parallelizable: false })
  else if (key === 'acceptance') d.acceptance.push({ text: '' })
  else if (key === 'openQuestions') d.openQuestions.push({ text: '', blocking: false })
}

function removeRow(key: SectionKey, index: number) {
  const rows = draftRows(key)
  if (index >= 0 && index < rows.length) rows.splice(index, 1)
}

function saveEdit() {
  const d = draft.value
  if (!d || !props.brief.briefId || busy.value || props.brief.conflict) return
  emit('update', props.brief.briefId, d)
}

function shortId(value: string): string {
  return value.length > 12 ? `${value.slice(0, 8)}…` : value
}
</script>

<style scoped>
/* 与 `.plan-card` 同族：会话阅读列起排（--chat-col-start），只用既有
   间距 / 圆角 / 颜色 token，不新增色值、不引入全局层叠层。 */
.brief-card {
  width: 100%;
  max-width: var(--chat-col-start, var(--chat-col, min(calc(100% - 48px), 980px)));
  min-width: 0;
  box-sizing: border-box;
  margin-block: var(--sp-3);
  margin-inline: var(--chat-gutter, 24px) auto;
  padding: var(--sp-4) var(--sp-5);
  border: 1px solid color-mix(in srgb, var(--accent) 16%, var(--border));
  border-radius: var(--radius-lg);
  background:
    linear-gradient(135deg, color-mix(in srgb, var(--accent) 4%, transparent), transparent 42%),
    var(--bg-surface);
  box-shadow: var(--elev-1);
  color: var(--text);
  flex-shrink: 0;
}

.brief-card__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
}

.brief-card__identity {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
}

.brief-card__icon {
  display: inline-flex;
  color: var(--accent);
}

.brief-card__eyebrow {
  font-size: var(--fs-xs);
  font-weight: 600;
  letter-spacing: 0.02em;
  text-transform: uppercase;
  color: var(--text-muted);
}

.brief-card__revision {
  font-size: var(--fs-xs);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.brief-card__state {
  font-size: var(--fs-xs);
  padding: 1px var(--sp-2);
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--text-muted) 12%, transparent);
  color: var(--text-muted);
}

.brief-card__state[data-phase='executing'] {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--accent);
}

.brief-card__state[data-phase='done'] {
  background: color-mix(in srgb, var(--ok) 14%, transparent);
  color: var(--ok);
}

.brief-card__disclosure {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.brief-card__disclosure:hover {
  background: color-mix(in srgb, var(--text-muted) 10%, transparent);
}

.brief-card__summary {
  margin: var(--sp-3) 0 0;
  font-size: var(--fs-md);
  line-height: 1.5;
  font-weight: 600;
  letter-spacing: -0.01em;
  color: var(--text);
  overflow-wrap: anywhere;
}

.brief-card__glance {
  display: grid;
  grid-template-columns: minmax(72px, auto) minmax(72px, auto) minmax(0, 1fr);
  gap: var(--sp-2);
  margin: var(--sp-3) 0 0;
}

.brief-card__glance-item {
  min-width: 0;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--bg) 72%, var(--bg-surface));
}

.brief-card__glance dt {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.4;
}

.brief-card__glance dd {
  margin: 2px 0 0;
  color: var(--text);
  font-size: var(--fs-md);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
}

.brief-card__glance-item--deliverable dd {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-sm);
}

.brief-card__step-index {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 22px;
  width: 22px;
  height: 22px;
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  color: var(--accent);
  font-size: var(--fs-xs);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.brief-card__body {
  margin-top: var(--sp-3);
  display: grid;
  gap: var(--sp-3);
}

.brief-card__notice {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-2);
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--danger) 10%, transparent);
  color: var(--text);
  font-size: var(--fs-xs);
  line-height: 1.5;
}

.brief-card__notice--conflict {
  background: color-mix(in srgb, var(--warning, var(--accent)) 12%, transparent);
}

.brief-card__verbatim {
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border-left: 3px solid color-mix(in srgb, var(--text-muted) 35%, transparent);
  border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  background: color-mix(in srgb, var(--text-muted) 6%, transparent);
  color: var(--text-muted);
}

.brief-card__verbatim blockquote {
  margin: 0;
  font-size: var(--fs-xs);
  line-height: 1.55;
  overflow-wrap: anywhere;
}

.brief-card__verbatim-label {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-dim);
  margin-bottom: 2px;
}

.brief-card__section {
  border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  padding-top: var(--sp-2);
}

.brief-card__section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
}

.brief-card__section-label {
  margin: 0;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-muted);
}

.brief-card__section-value {
  margin: var(--sp-1) 0 0;
  font-size: var(--fs-sm);
  line-height: 1.55;
  color: var(--text);
  overflow-wrap: anywhere;
}

.brief-card__section-value.is-empty,
.brief-card__row-title.is-empty {
  color: var(--text-dim);
  font-style: italic;
}

.brief-card__rows {
  margin: var(--sp-1) 0 0;
  padding: 0;
  list-style: none;
  display: grid;
  gap: var(--sp-1);
}

.brief-card__row-view {
  display: flex;
  align-items: baseline;
  flex-wrap: wrap;
  gap: var(--sp-2);
  font-size: var(--fs-sm);
}

.brief-card__row-title {
  color: var(--text);
  overflow-wrap: anywhere;
}

.brief-card__row-detail,
.brief-card__row-ref {
  font-size: var(--fs-xs);
  color: var(--text-muted);
  overflow-wrap: anywhere;
}

.brief-card__row-ref {
  font-family: var(--font-mono, monospace);
  background: color-mix(in srgb, var(--text-muted) 8%, transparent);
  padding: 0 4px;
  border-radius: var(--radius-sm);
}

.brief-card__chip {
  font-size: var(--fs-xs);
  padding: 0 var(--sp-2);
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--text-muted) 12%, transparent);
  color: var(--text-muted);
}

.brief-card__chip--parallel {
  background: color-mix(in srgb, var(--info) 14%, transparent);
  color: var(--info);
}

.brief-card__chip--blocking {
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
}

.brief-card__editor {
  margin-top: var(--sp-2);
  display: grid;
  gap: var(--sp-2);
}

.brief-card__row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.brief-card__input {
  flex: 1 1 140px;
  min-width: 0;
  box-sizing: border-box;
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  font-size: var(--fs-sm);
  font-family: inherit;
}

.brief-card__input--area {
  resize: vertical;
}

.brief-card__input--narrow {
  flex: 0 1 110px;
}

.brief-card__check {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-xs);
  color: var(--text-muted);
  white-space: nowrap;
}

.brief-card__editor-actions {
  display: flex;
  gap: var(--sp-2);
}

.brief-card__inline-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  padding: 1px var(--sp-2);
  cursor: pointer;
}

.brief-card__inline-btn:hover:not(:disabled) {
  color: var(--text);
  background: color-mix(in srgb, var(--text-muted) 8%, transparent);
}

.brief-card__inline-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.brief-card__actions {
  margin-top: var(--sp-3);
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex-wrap: wrap;
}

.brief-card__blocking-note {
  flex-basis: 100%;
  margin: 0;
  color: var(--danger);
  font-size: var(--fs-xs);
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.brief-card__running-note {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-muted);
}

@media (max-width: 640px) {
  .brief-card {
    padding: var(--sp-3) var(--sp-4);
  }

  .brief-card__glance {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .brief-card__glance-item--deliverable {
    grid-column: 1 / -1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .brief-card *,
  .brief-card *::before,
  .brief-card *::after {
    transition: none !important;
    animation: none !important;
  }
}
</style>
