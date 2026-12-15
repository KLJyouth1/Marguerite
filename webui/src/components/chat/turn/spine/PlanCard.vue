<template>
  <article
    class="plan-card"
    :class="{ 'plan-card--superseded': !plan.current }"
    :data-plan-id="plan.planId"
    :data-plan-revision-id="plan.revisionId"
    :data-collapsed="oneLineCollapsed ? 'true' : undefined"
    :aria-labelledby="titleId"
  >
    <header class="plan-card__header">
      <div class="plan-card__identity">
        <span class="plan-card__icon" aria-hidden="true">
          <Icon name="listChecks" :size="17" />
        </span>
        <span class="plan-card__eyebrow">{{ t('chat.plan.label') }}</span>
        <span
          class="plan-card__revision"
          :title="plan.revisionId"
          :aria-label="t('chat.plan.revisionFull', { id: plan.revisionId })"
        >{{ t('chat.plan.revision', { id: revisionShortId }) }}</span>
      </div>
      <div class="plan-card__header-actions">
        <span
          class="plan-card__state"
          :class="{ 'plan-card__state--current': plan.current }"
        >
          {{ plan.current ? t('chat.plan.current') : t('chat.plan.superseded') }}
        </span>
        <DisclosureCapsule
          v-if="isCollapsible"
          head-class="plan-card__disclosure"
          :expanded="expanded"
          :label="expanded ? t('chat.plan.collapse') : t('chat.plan.expand')"
          :title="expanded ? t('chat.plan.collapse') : t('chat.plan.expand')"
          :controls="bodyId"
          @click="toggleBody"
          @escape="collapseOnEscape"
        >
          <Icon
            class="plan-card__disclosure-icon"
            :name="expanded ? 'collapse' : 'expand'"
            :size="15"
            aria-hidden="true"
          />
        </DisclosureCapsule>
      </div>
    </header>

    <h3 :id="titleId" class="plan-card__title">{{ plan.title }}</h3>

    <div
      v-if="hasBody"
      :id="bodyId"
      ref="bodyElement"
      class="plan-card__body"
      :class="{
        'plan-card__body--clipped': bodyClipped,
        'plan-card__body--expanded': expanded,
        'plan-card__body--expanding': bodyMotion === 'expanding',
        'plan-card__body--collapsing': bodyMotion === 'collapsing',
      }"
      :style="bodyStyle"
      :inert="bodyClipped ? true : undefined"
      @transitionend="finishBodyMotion"
    >
      <div ref="bodyContentElement" class="plan-card__body-content">
        <!-- A5：编排形态 / 决策理由由前端按 i18n 渲染（引擎只下发机器键 + 自述文本），
             标签不再硬编码进 Markdown 正文，避免非中文界面冒中文。 -->
        <dl
          v-if="plan.strategy || plan.rationale"
          class="plan-card__meta"
        >
          <template v-if="plan.strategy">
            <dt class="plan-card__meta-label">{{ t('chat.plan.strategyLabel') }}</dt>
            <dd class="plan-card__meta-value">{{ strategyLabel }}</dd>
          </template>
          <template v-if="plan.rationale">
            <dt class="plan-card__meta-label">{{ t('chat.plan.rationaleLabel') }}</dt>
            <dd class="plan-card__meta-value">{{ plan.rationale }}</dd>
          </template>
        </dl>

        <!-- eslint-disable-next-line vue/no-v-html -- useChatTextRendering sanitizes this HTML. -->
        <div
          v-if="renderedMarkdown"
          class="plan-card__markdown msg-ai-text"
          v-html="renderedMarkdown"
        />

        <section
          v-if="plan.steps.length"
          class="plan-card__steps"
          :aria-labelledby="stepsTitleId"
        >
          <h4 :id="stepsTitleId" class="plan-card__steps-title">
            {{ t('chat.plan.steps') }}
            <span
              v-if="editing"
              class="plan-card__editing-badge"
            >
              {{ t('chat.plan.editing') }}
            </span>
          </h4>
          <ol class="plan-card__step-list">
            <li
              v-for="step in plan.steps"
              :key="step.stepId"
              class="plan-card__step"
              :class="{ 'plan-card__step--editing': editing }"
              :data-step-id="step.stepId"
            >
              <span class="plan-card__step-copy">
                <!-- M2-C2：行内重命名（执行前编辑子任务） -->
                <template v-if="editing && renamingStepId === step.stepId">
                  <input
                    :id="`plan-step-title-${step.stepId}`"
                    v-model="renameDraft"
                    class="plan-card__step-input"
                    :placeholder="t('chat.plan.stepTitlePlaceholder')"
                    @keydown.enter.prevent="commitRename(step)"
                    @keydown.esc.prevent="cancelRename"
                  />
                </template>
                <template v-else>
                  <span class="plan-card__step-title">
                    <span>{{ step.title }}</span>
                    <span
                      v-if="editing"
                      class="plan-card__step-rename"
                      role="button"
                      tabindex="0"
                      :aria-label="t('chat.plan.renameStep')"
                      @click="startRename(step)"
                      @keydown.enter.prevent="startRename(step)"
                      @keydown.space.prevent="startRename(step)"
                    >{{ t('chat.plan.renameStep') }}</span>
                  </span>
                </template>
                <span v-if="step.details" class="plan-card__step-details">{{ step.details }}</span>
                <!-- M2-C2：DAG 可视化——展示依赖的前置步骤（空 = 可并行） -->
                <span
                  v-if="stepDependencyTitles(step).length"
                  class="plan-card__step-deps"
                >
                  <span class="plan-card__step-deps-label">{{ t('chat.plan.dependsOn') }}</span>
                  <span
                    v-for="depTitle in stepDependencyTitles(step)"
                    :key="depTitle"
                    class="plan-card__step-dep"
                  >{{ depTitle }}</span>
                </span>
              </span>
              <button
                v-if="editing"
                class="plan-card__step-remove"
                type="button"
                :disabled="actionsDisabled"
                :aria-label="t('chat.plan.removeStep')"
                :title="t('chat.plan.removeStep')"
                @click="emit('step-remove', step.stepId)"
              >
                <Icon name="trash" :size="14" aria-hidden="true" />
              </button>
            </li>
          </ol>
          <!-- M2-C2：执行前添加子任务 -->
          <div v-if="editing" class="plan-card__step-add">
            <template v-if="addingStep">
              <input
                v-model="addDraft"
                class="plan-card__step-input"
                :placeholder="t('chat.plan.stepTitlePlaceholder')"
                @keydown.enter.prevent="commitAdd()"
                @keydown.esc.prevent="addingStep = false"
              />
              <button
                class="btn btn--primary btn--sm"
                type="button"
                :disabled="!addDraft.trim()"
                @click="commitAdd()"
              >
                {{ t('chat.plan.saveStep') }}
              </button>
              <button
                class="btn btn--sm"
                type="button"
                @click="addingStep = false"
              >
                {{ t('chat.plan.cancel') }}
              </button>
            </template>
            <button
              v-else
              class="btn btn--sm"
              type="button"
              :disabled="actionsDisabled"
              @click="addingStep = true"
            >
              {{ t('chat.plan.addStep') }}
            </button>
          </div>
        </section>
      </div>
      <span
        v-if="bodyClipped"
        class="plan-card__body-fade"
        aria-hidden="true"
      />
    </div>

    <footer v-if="plan.current" class="plan-card__actions">
      <button
        v-if="plan.reuseCandidate"
        class="btn plan-card__action--reuse"
        type="button"
        :disabled="actionsDisabled"
        data-testid="plan-card-reuse-last"
        @click="emit('reuse-last', {
          planId: plan.planId,
          revisionId: plan.reuseCandidate.revisionId,
        })"
      >
        {{ t('chat.plan.reuseLast', { title: plan.reuseCandidate.title }) }}
      </button>
      <button
        class="btn btn--primary plan-card__action--primary"
        type="button"
        :disabled="actionsDisabled"
        @click="emitAction('implement-current')"
      >
        {{ actionLabel('implement-current', 'chat.plan.implementCurrent') }}
      </button>
      <button
        class="btn"
        type="button"
        :disabled="actionsDisabled"
        @click="emitAction('implement-new')"
      >
        {{ actionLabel('implement-new', 'chat.plan.implementNew') }}
      </button>
      <button
        class="btn btn--ghost"
        type="button"
        :disabled="actionsDisabled"
        @click="emitAction('replan')"
      >
        {{ actionLabel('replan', 'chat.plan.replan') }}
      </button>
    </footer>
  </article>
</template>

<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  useId,
  watch,
  type CSSProperties,
} from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import DisclosureCapsule from '@/components/chat/DisclosureCapsule.vue'
import { useMediaQuery } from '@/composables/chat/useMediaQuery'
import { useChatTextRendering } from '@/composables/chat/useChatTextRendering'
import type {
  PlanCardAction,
  PlanCardActionTarget,
  PlanRevisionSnapshot,
} from '@/types/plans'
import {
  readPlanDisclosureExpansion,
  writePlanDisclosureExpansion,
} from '@/utils/chat/planDisclosureState'

const props = withDefaults(defineProps<{
  plan: PlanRevisionSnapshot
  disabled?: boolean
  pendingAction?: PlanCardAction | null
  /** M2-C2：执行前是否允许增删改子任务（仅当前计划且无运行中任务时启用） */
  editing?: boolean
  /**
   * 折叠形态（§3.8 P1-5 第 3 项）：
   *  · 'standard'（默认）：折叠高度沿用 `--plan-card-collapsed-height`（220px）；
   *  · 'one-line'：折叠容器打上 `data-collapsed`，折叠高度改用
   *    `--plan-card-collapsed-height-one-line`（≤48px），做单行胶囊展示。
   */
  collapsed?: 'standard' | 'one-line'
}>(), {
  disabled: false,
  pendingAction: null,
  editing: false,
  collapsed: 'standard',
})

const emit = defineEmits<{
  'implement-current': [target: PlanCardActionTarget]
  'implement-new': [target: PlanCardActionTarget]
  replan: [target: PlanCardActionTarget]
  /** D-05/T08：复用「上次跑通」的同需求计划（按钮仅在有复用候选时出现）。 */
  'reuse-last': [target: PlanCardActionTarget]
  'step-add': [step: { stepTitle: string; details?: string; deps?: string[] }]
  'step-remove': [stepId: string]
  'step-update': [step: { stepId: string; stepTitle: string }]
}>()

const { t } = useI18n()
const { renderMarkdown } = useChatTextRendering()
const componentId = useId()
const titleId = `plan-card-title-${componentId}`
const stepsTitleId = `plan-card-steps-${componentId}`
const bodyId = `plan-card-body-${componentId}`
const bodyElement = ref<HTMLElement | null>(null)
const bodyContentElement = ref<HTMLElement | null>(null)
const measured = ref(false)
const isCollapsible = ref(false)
const bodyHeight = ref('')
const bodyMotion = ref<'expanding' | 'collapsing' | null>(null)
const prefersReducedMotion = useMediaQuery('(prefers-reduced-motion: reduce)')
const expanded = ref(readPlanDisclosureExpansion(
  props.plan.planId,
  props.plan.revisionId,
))
let bodyResizeObserver: ResizeObserver | null = null
let bodyAnimationFrame = 0
let bodyAnimationToken = 0

const renderedMarkdown = computed(() => {
  const markdown = props.plan.markdown.trim()
  if (!markdown) return ''
  // The shared renderer permits inert GFM task-list inputs in ordinary chat.
  // A PlanCard is a proposal, not an execution checklist, so remove those
  // already-sanitized inputs and leave their labels as plain list content.
  return renderMarkdown(markdown).replace(/<input\b[^>]*>/gi, '')
})
// A9：版本号只显示短标识（前缀 + 前 8 位），完整 UUID 放回 title / aria-label
// 供复制与无障碍 —— 34 位 UUID 裸露在卡头既噪音又挤占标题行。
const revisionShortId = computed(() => {
  const id = props.plan.revisionId
  const prefix = 'rev-'
  const body = id.startsWith(prefix) ? id.slice(prefix.length) : id
  return id.startsWith(prefix) ? `${prefix}${body.slice(0, 8)}` : body.slice(0, 8)
})
// A5：形态展示名按 i18n 渲染；未知键回退机器键本身，绝不静默留空。
const strategyLabel = computed(() => {
  const key = props.plan.strategy
  if (!key) return ''
  const tKey = `chat.plan.strategy.${key}`
  const translated = t(tKey)
  return translated === tKey ? key : translated
})
const hasBody = computed(() =>
  Boolean(
    renderedMarkdown.value
    || props.plan.steps.length
    || props.plan.strategy
    || props.plan.rationale,
  ),
)
const likelyOverflow = computed(() => {
  const stepCharacters = props.plan.steps.reduce(
    (total, step) => total + step.title.length + (step.details?.length || 0),
    0,
  )
  return props.plan.markdown.length + stepCharacters > 520 || props.plan.steps.length > 3
})
const bodyClipped = computed(() =>
  hasBody.value
  && !expanded.value
  && (!measured.value || isCollapsible.value),
)
const bodyStyle = computed<CSSProperties>(() =>
  bodyHeight.value ? { height: bodyHeight.value } : {},
)
const actionsDisabled = computed(() => props.disabled || props.pendingAction !== null)

/** 单行折叠形态：折叠容器打 `data-collapsed`，折叠高度改用 48px 档位。 */
const oneLineCollapsed = computed(() => props.collapsed === 'one-line')

function collapsedBodyHeight(): number {
  const element = bodyElement.value
  const variable = oneLineCollapsed.value
    ? '--plan-card-collapsed-height-one-line'
    : '--plan-card-collapsed-height'
  const fallback = oneLineCollapsed.value ? 48 : 220
  if (!element) return fallback
  const token = getComputedStyle(element).getPropertyValue(variable)
  const parsed = Number.parseFloat(token)
  return Number.isFinite(parsed) && parsed > 0 ? parsed : fallback
}

/** Esc 收起（仅展开态下生效），与统一胶囊的 `escape` 事件对接。 */
function collapseOnEscape() {
  if (!expanded.value) return
  toggleBody()
}

function measureBodyOverflow() {
  const content = bodyContentElement.value
  if (!content || !hasBody.value) {
    measured.value = true
    isCollapsible.value = false
    return
  }
  const contentHeight = content.scrollHeight
  isCollapsible.value = contentHeight > 0
    ? contentHeight > collapsedBodyHeight() + 1
    : likelyOverflow.value
  measured.value = true
  if (!isCollapsible.value && bodyMotion.value === null) {
    bodyHeight.value = ''
  }
}

function cancelBodyAnimationFrame() {
  if (!bodyAnimationFrame) return
  cancelAnimationFrame(bodyAnimationFrame)
  bodyAnimationFrame = 0
}

async function toggleBody() {
  if (!isCollapsible.value) return
  const element = bodyElement.value
  const content = bodyContentElement.value
  if (!element || !content) return

  cancelBodyAnimationFrame()
  const token = ++bodyAnimationToken
  const nextExpanded = !expanded.value
  const currentHeight = element.getBoundingClientRect().height
  expanded.value = nextExpanded
  writePlanDisclosureExpansion(props.plan.planId, props.plan.revisionId, nextExpanded)

  if (prefersReducedMotion.value) {
    bodyMotion.value = null
    bodyHeight.value = ''
    return
  }

  bodyMotion.value = nextExpanded ? 'expanding' : 'collapsing'
  bodyHeight.value = `${currentHeight}px`
  await nextTick()
  if (token !== bodyAnimationToken) return

  bodyAnimationFrame = requestAnimationFrame(() => {
    bodyAnimationFrame = 0
    if (token !== bodyAnimationToken) return
    const targetHeight = nextExpanded
      ? content.scrollHeight
      : Math.min(content.scrollHeight, collapsedBodyHeight())
    bodyHeight.value = `${targetHeight}px`
  })
}

function finishBodyMotion(event: TransitionEvent) {
  if (event.target !== bodyElement.value || event.propertyName !== 'height') return
  bodyMotion.value = null
  bodyHeight.value = ''
  measureBodyOverflow()
}

function emitAction(action: PlanCardAction) {
  if (actionsDisabled.value) return
  const target: PlanCardActionTarget = {
    planId: props.plan.planId,
    revisionId: props.plan.revisionId,
  }
  if (action === 'implement-current') {
    emit('implement-current', target)
  } else if (action === 'implement-new') {
    emit('implement-new', target)
  } else {
    emit('replan', target)
  }
}

function actionLabel(action: PlanCardAction, key: string): string {
  if (props.pendingAction === action) return String(t('chat.plan.working'))
  return String(t(key))
}

// ── M2-C2：执行前编辑子任务（增删改）──
const renamingStepId = ref<string | null>(null)
const renameDraft = ref('')
const addingStep = ref(false)
const addDraft = ref('')

/** DAG 可视化：把步骤的 deps stepId 映射为前置步骤标题（含序号），供展示依赖边 */
function stepDependencyTitles(step: { stepId: string; deps?: string[] }): string[] {
  const deps = step.deps ?? []
  if (!deps.length) return []
  const byId = new Map(props.plan.steps.map((s, i) => [s.stepId, `#${i + 1} ${s.title}`]))
  return deps
    .map((depId) => byId.get(depId) ?? depId)
}

function startRename(step: { stepId: string; title: string }) {
  renamingStepId.value = step.stepId
  renameDraft.value = step.title
  requestAnimationFrame(() => {
    const input = document.querySelector<HTMLInputElement>(`#plan-step-title-${step.stepId}`)
    input?.focus()
    input?.select()
  })
}

function cancelRename() {
  renamingStepId.value = null
  renameDraft.value = ''
}

function commitRename(step: { stepId: string }) {
  const title = renameDraft.value.trim()
  if (!title) {
    cancelRename()
    return
  }
  emit('step-update', { stepId: step.stepId, stepTitle: title })
  cancelRename()
}

function commitAdd() {
  const title = addDraft.value.trim()
  if (!title) return
  emit('step-add', { stepTitle: title })
  addDraft.value = ''
  addingStep.value = false
}

onMounted(async () => {
  await nextTick()
  measureBodyOverflow()
  if (typeof ResizeObserver !== 'undefined' && bodyContentElement.value) {
    bodyResizeObserver = new ResizeObserver(measureBodyOverflow)
    bodyResizeObserver.observe(bodyContentElement.value)
  }
})

watch(
  () => [props.plan.planId, props.plan.revisionId],
  async () => {
    cancelBodyAnimationFrame()
    bodyAnimationToken += 1
    bodyMotion.value = null
    bodyHeight.value = ''
    measured.value = false
    expanded.value = readPlanDisclosureExpansion(
      props.plan.planId,
      props.plan.revisionId,
    )
    await nextTick()
    measureBodyOverflow()
  },
)

onBeforeUnmount(() => {
  cancelBodyAnimationFrame()
  bodyResizeObserver?.disconnect()
  bodyResizeObserver = null
})
</script>

<style scoped>
.plan-card {
  --plan-card-collapsed-height: 220px;

  /* 会话阅读列（与 `.msg-ai` 同口径，见 styles/chat-view.css 的 --chat-gutter /
     --chat-col-start）：`--chat-col` 只当宽度**上限**，起排固定在阅读起点。
     绝不用 `width: var(--chat-col); margin: … auto` —— 那会把计划卡推到屏幕几何
     中心（宽屏下左右各剩大片空白），而它左右的消息行是左起排的。
     多出来的宽度全部留在右侧；窄屏由 --chat-gutter 的媒体查询退回 24px。
     嵌套在历史行里时由 AssistantMessage 的 `.plan-message-card` 复位为整行宽。 */
  width: 100%;
  max-width: var(--chat-col-start, var(--chat-col, min(calc(100% - 48px), 980px)));
  min-width: 0;
  box-sizing: border-box;
  margin-block: var(--sp-3);
  margin-inline: var(--chat-gutter, 24px) auto;
  padding: var(--sp-4);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  box-shadow: none;
  color: var(--text);
  flex-shrink: 0;
}

.plan-card--superseded {
  border-color: var(--border);
  background: var(--bg-surface);
}

.plan-card__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  min-width: 0;
}

.plan-card__identity {
  display: flex;
  align-items: center;
  min-width: 0;
  gap: var(--sp-2);
}

.plan-card__header-actions {
  display: flex;
  align-items: center;
  flex: 0 0 auto;
  gap: var(--sp-1);
}

.plan-card__icon {
  display: inline-flex;
  color: var(--text-muted);
}

.plan-card__eyebrow {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 650;
  letter-spacing: 0;
  text-transform: none;
}

.plan-card__revision {
  overflow: hidden;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.plan-card__state {
  flex: 0 0 auto;
  padding: 2px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.plan-card__state--current {
  border-color: var(--border);
  background: var(--bg-hover);
  color: var(--text-muted);
}

.plan-card__title {
  margin: var(--sp-3) 0 var(--sp-2);
  font-size: var(--fs-lg);
  line-height: 1.35;
  overflow-wrap: anywhere;
}

.plan-card__body {
  position: relative;
  overflow: visible;
}

.plan-card__body--clipped,
.plan-card__body--expanding,
.plan-card__body--collapsing {
  overflow: clip;
}

.plan-card__body--clipped:not(.plan-card__body--expanding) {
  height: var(--plan-card-collapsed-height);
}

.plan-card__body--expanding {
  transition: height var(--dur-enter) var(--ease-out);
}

.plan-card__body--collapsing {
  transition: height var(--dur-base) var(--ease-in);
}

.plan-card__body-fade {
  position: absolute;
  right: 0;
  bottom: 0;
  left: 0;
  height: 52px;
  pointer-events: none;
  background: linear-gradient(transparent, var(--bg-surface));
}

.plan-card__markdown {
  margin-top: var(--sp-2);
}

/* A5：编排形态 / 决策理由的 i18n 标签 + 引擎自述值（取代正文里的硬编码中文标签）。 */
.plan-card__meta {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 2px var(--sp-2);
  margin: var(--sp-2) 0 0;
}

.plan-card__meta-label {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 650;
}

.plan-card__meta-value {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.plan-card__markdown :deep(ul),
.plan-card__markdown :deep(ol) {
  box-sizing: border-box;
  max-inline-size: 100%;
  margin-block: var(--sp-2);
  margin-inline: 0;
  padding-inline-start: 1.75rem;
  list-style-position: outside;
}

.plan-card__markdown :deep(li) {
  min-inline-size: 0;
  padding-inline-start: var(--sp-1);
  overflow-wrap: anywhere;
}

.plan-card__markdown :deep(li::marker) {
  color: color-mix(in srgb, var(--text-muted) 82%, var(--accent));
}

.plan-card__markdown :deep(li > ul),
.plan-card__markdown :deep(li > ol) {
  margin-block: var(--sp-1);
  padding-inline-start: 1.5rem;
}

.plan-card__steps {
  margin-top: var(--sp-4);
  padding-top: var(--sp-3);
  border-top: 1px solid var(--border);
}

.plan-card__steps-title {
  margin: 0 0 var(--sp-2);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-weight: 650;
  letter-spacing: 0;
  text-transform: none;
}

.plan-card__step-list {
  display: grid;
  gap: var(--sp-2);
  margin: 0;
  padding: 0;
  list-style: none;
  counter-reset: plan-step;
}

.plan-card__step {
  display: grid;
  grid-template-columns: minmax(2rem, auto) minmax(0, 1fr);
  align-items: start;
  gap: var(--sp-2);
  min-inline-size: 0;
  overflow-wrap: anywhere;
  counter-increment: plan-step;
}

.plan-card__step::before {
  content: counter(plan-step) ".";
  min-width: 0;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-weight: 600;
  line-height: 1.45;
  text-align: end;
}

.plan-card__step--editing {
  grid-template-columns: minmax(2rem, auto) minmax(0, 1fr) auto;
}

.plan-card__step-copy {
  display: block;
  min-width: 0;
}

.plan-card__step-title,
.plan-card__step-details {
  display: block;
}

.plan-card__step-title {
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
  line-height: 1.45;
}

.plan-card__step-details {
  margin-top: 2px;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.5;
}

.plan-card__disclosure {
  display: inline-grid;
  width: 34px;
  height: 34px;
  flex: 0 0 auto;
  place-items: center;
  align-items: center;
  justify-content: center;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition:
    background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
}

.plan-card__disclosure:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.plan-card__disclosure:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring-inset);
}

.plan-card__disclosure-icon {
  transition:
    opacity var(--dur-fast) var(--ease-standard),
    transform var(--dur-fast) var(--ease-standard);
}

.plan-card__disclosure:active .plan-card__disclosure-icon {
  transform: scale(0.9);
}

.plan-card__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin-top: var(--sp-4);
  padding-top: var(--sp-3);
  border-top: 1px solid var(--border);
}

.plan-card__action--primary {
  border-color: var(--text);
  background: var(--text);
  color: var(--bg-surface);
}

.plan-card__action--primary:hover:not(:disabled) {
  border-color: var(--text);
  background: var(--text);
  color: var(--bg-surface);
  opacity: 0.88;
}

@media (max-width: 640px) {
  .plan-card {
    --plan-card-collapsed-height: 180px;

    /* 这里不再写 `width: calc(100% - 24px)`：窄屏的左右留边由 chat-view.css 的
       `--chat-gutter` 媒体查询统一退回 24px，硬编码会和阅读列口径打架。 */
    padding: var(--sp-3);
  }

  .plan-card__header {
    align-items: flex-start;
  }

  .plan-card__revision {
    display: none;
  }

  .plan-card__markdown :deep(ul),
  .plan-card__markdown :deep(ol) {
    padding-inline-start: 1.5rem;
  }

  .plan-card__markdown :deep(li > ul),
  .plan-card__markdown :deep(li > ol) {
    padding-inline-start: 1.25rem;
  }

  .plan-card__disclosure {
    width: 44px;
    height: 44px;
  }

  .plan-card__actions .btn {
    flex: 1 1 100%;
  }
}

@media (prefers-reduced-motion: reduce) {
  .plan-card__body--expanding,
  .plan-card__body--collapsing,
  .plan-card__disclosure,
  .plan-card__disclosure-icon {
    transition: none;
  }
}
</style>
