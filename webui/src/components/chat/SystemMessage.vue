<template>
  <!-- Error role: distinct left-aligned card so a failed turn is unmissable.
       三层信息：一句人话结论（title + delivery）/ 一行下一步建议（advice）/
       可折叠技术细节（真实字段，缺失显示「未提供」）。
       宽度与圆角跟 composer 同一口径（--composer-col / --radius-modal），
       不再铺满整条阅读列、把右侧 2/3 留成空白。 -->
  <div v-if="message.displayRole === 'error'" class="msg-error-wrap">
    <div
      class="msg-error-card"
      role="alert"
      aria-live="assertive"
      aria-atomic="false"
      :data-failure-kind="failureKind"
      :data-delivery="delivery"
    >
      <div class="msg-error-card__head">
        <span class="msg-error-card__icon" aria-hidden="true">
          <Icon name="info" :size="16" />
        </span>
        <span class="msg-error-card__heading">{{ t('chat.turnFailed') }}</span>
        <time v-if="timeIso" class="msg-error-card__time" :datetime="timeIso" :title="timeFull">{{ timeAbs }}</time>
      </div>

      <div class="msg-error-card__body">
        <p class="msg-error-card__title">{{ cardTitle }}</p>
        <p class="msg-error-card__advice">{{ t(failureCopy.adviceKey) }}</p>
        <!-- 是否还能重试由网关判定（402 额度耗尽 / 401 鉴权失败重试无意义），
             缺失时不猜、不显示，避免把用户推回同一个失败。 -->
        <p
          v-if="retryabilityText"
          class="msg-error-card__retryability"
          :data-retryable="errorDetail.retryable === false ? 'no' : 'yes'"
        >
          {{ retryabilityText }}
        </p>
        <p class="msg-error-card__delivery" :data-delivery="delivery">
          {{ deliveryText }}
        </p>
      </div>

      <div v-if="showResume || showActions || showViewLogs || showReplan" class="msg-error-card__actions">
        <button
          v-if="showResume"
          type="button"
          class="msg-error-card__resume msg-error-card__action--primary"
          :disabled="resolving"
          @click="onResume"
        >{{ t('chat.sandboxPausedResume') }}</button>
        <!-- 主操作：重试本轮（唯一的主按钮，实心强调）；其余入口是次级/文本链接。 -->
        <button
          v-if="showRetry"
          type="button"
          class="msg-error-card__action msg-error-card__action--primary"
          @click="emit('retry')"
        >{{
          message.errorCode === 'budget_exhausted' && message.budgetCanContinue !== false
            ? t('chat.errorActions.continueTurn')
            : t('chat.errorActions.rerunTurn')
        }}</button>
        <!-- T3：三个出口语义分开。重发消息只把原文放回输入框供编辑（不自动发送），
             因为刷新后的历史不可幂等重放，静默重发会多出一条记录。 -->
        <button
          v-if="showRetry"
          type="button"
          class="msg-error-card__action"
          data-testid="error-resend-message"
          @click="emit('resend-message')"
        >{{ t('chat.errorActions.resendMessage') }}</button>
        <button
          v-if="showAuthActions"
          type="button"
          class="msg-error-card__action"
          @click="emit('open-settings')"
        >{{ t('chat.errorActions.openSettings') }}</button>
        <button
          v-if="showReplan"
          type="button"
          class="msg-error-card__link"
          @click="emit('replan')"
        >{{ t('chat.errorActions.rerunStage') }}</button>
        <button
          v-if="showViewLogs"
          type="button"
          class="msg-error-card__link"
          @click="emit('view-logs')"
        >{{ t('chat.errorActions.viewLogs') }}</button>
      </div>

      <details class="msg-error-card__details">
        <summary class="msg-error-card__details-summary">{{ t('chat.errorCard.technical') }}</summary>
        <dl class="msg-error-card__details-list">
          <div class="msg-error-card__details-row">
            <dt>{{ t('chat.errorCard.requestId') }}</dt>
            <dd>{{ detailValue(errorDetail.requestId) }}</dd>
          </div>
          <div class="msg-error-card__details-row">
            <dt>{{ t('chat.errorCard.provider') }}</dt>
            <dd>{{ detailValue(errorDetail.provider) }}</dd>
          </div>
          <div class="msg-error-card__details-row">
            <dt>{{ t('chat.errorCard.model') }}</dt>
            <dd>{{ detailValue(errorDetail.model) }}</dd>
          </div>
          <div class="msg-error-card__details-row">
            <dt>{{ t('chat.errorCard.status') }}</dt>
            <dd>{{ detailValue(errorDetail.status) }}</dd>
          </div>
          <div class="msg-error-card__details-row">
            <dt>{{ t('chat.errorCard.retryableLabel') }}</dt>
            <dd>{{ retryabilityText || t('chat.errorCard.notProvided') }}</dd>
          </div>
          <div class="msg-error-card__details-row">
            <dt>{{ t('chat.errorCard.time') }}</dt>
            <dd>{{ timeAbs || t('chat.errorCard.notProvided') }}</dd>
          </div>
          <div class="msg-error-card__details-row">
            <dt>{{ t('chat.errorCard.raw') }}</dt>
            <dd class="msg-error-card__raw">{{ errorDetail.rawMessage || message.text || t('chat.errorCard.notProvided') }}</dd>
          </div>
        </dl>
      </details>
    </div>
  </div>

  <!-- All other system roles: centered pill (unchanged). -->
  <div v-else class="msg-system-wrap">
    <div class="msg-system" :class="message.displayRole">
      <template v-if="message.displayRole === 'subagent'">
        <SubagentGroupCard
          v-if="subagentGroup && subagentGroup.length > 1"
          :members="subagentGroup"
          @focus="emit('focus-subagent', $event)"
        />
        <SubagentCard v-else :message="message" @focus="emit('focus-subagent', $event)" />
      </template>
      <template v-else-if="message.text">
        <span class="msg-system-label">{{ message.roleLabel }}</span>
        <span class="msg-system__text">{{ message.text }}</span>
        <time v-if="timeIso" class="msg-system-time" :datetime="timeIso" :title="timeFull">{{ timeAbs }}</time>
      </template>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import SubagentCard from '@/components/chat/SubagentCard.vue'
import SubagentGroupCard from '@/components/chat/SubagentGroupCard.vue'
import type { ChatRenderedMessage } from '@/types/chat'
import { absoluteTime, fullTime, isoTime } from '@/utils/messageTime'
import {
  API_KEY_MISSING,
  AUTH_FAILED,
  NETWORK,
  OTHER,
  RATE_LIMITED,
  SERVER,
  TIMEOUT,
} from '@/utils/chat/errors'
import {
  classifyProviderFailure,
  extractProviderCode,
  providerFailureCopy,
  type ErrorDelivery,
} from '@/utils/chat/providerFailure'

const { t } = useI18n()

const props = defineProps<{
  message: ChatRenderedMessage
  canReplan?: boolean
  /**
   * 连续多条子智能体回报（含本行）：由消息列表按连续段分组后传入，
   * 组卡自己按 child_session_key 去重；缺省或只剩一条时仍渲染单卡。
   */
  subagentGroup?: ChatRenderedMessage[]
}>()

// Owner-driven recovery: a run paused by the sandbox denial ledger surfaces as a
// terminal error carrying this code. Offer a Resume action that the parent wires
// to the sandbox.resume RPC. Resume is idempotent, but we disable the button
// after one click to avoid duplicate confirmations.
const emit = defineEmits<{
  resume: []
  'open-settings': []
  retry: []
  /** T3：把上一条用户消息放回输入框供编辑，不自动发送。 */
  'resend-message': []
  replan: []
  'view-logs': []
  'focus-subagent': [payload: { key: string }]
}>()
const resolving = ref(false)
const showResume = computed(
  () =>
    props.message.displayRole === 'error' &&
    props.message.errorCode === 'sandbox_threshold_exceeded',
)
// P0-1c：鉴权失败时展示「前往设置」+「重试」。
const showAuthActions = computed(
  () =>
    props.message.displayRole === 'error' &&
    props.message.errorCode === AUTH_FAILED,
)
// 任何失败轮次都至少给一个出口：重发最后一条用户消息（ChatView.retryAuthFailure）。
// 例外是 sandbox 暂停（它有自己的 Resume，重试语义不同）。
const showRetry = computed(
  () => props.message.displayRole === 'error' && !showResume.value,
)
const showActions = computed(() => showAuthActions.value || showRetry.value)
// B2 次级出口：每次失败都能看日志；只有在会话里存在可修订方案卡时才提供改计划。
const showViewLogs = computed(() => props.message.displayRole === 'error')
const showReplan = computed(
  () => props.message.displayRole === 'error' && props.canReplan === true && !showResume.value,
)

function onResume() {
  if (resolving.value) return
  resolving.value = true
  emit('resume')
}

const timeIso = computed(() => isoTime(props.message.ts))
const timeAbs = computed(() => absoluteTime(props.message.ts))
const timeFull = computed(() => fullTime(props.message.ts))

/** 技术字段只读真实载荷；缺项由 detailValue 统一显示「未提供」。 */
const errorDetail = computed(() => props.message.errorDetail ?? {})
const failureKind = computed(() =>
  classifyProviderFailure(
    props.message.errorCode ?? extractProviderCode(props.message.text),
    props.message.text,
  ))
const failureCopy = computed(() => providerFailureCopy(failureKind.value))
const PROVIDER_CODES = new Set<string>([
  AUTH_FAILED, API_KEY_MISSING, NETWORK, OTHER, RATE_LIMITED, SERVER, TIMEOUT,
])
const isProviderFailure = computed(() => {
  const code = props.message.errorCode ?? extractProviderCode(props.message.text)
  return Boolean(code && PROVIDER_CODES.has(code))
})
/**
 * 非 provider 类错误（计划步骤失败 / 预算耗尽 / 沙箱暂停）保留后端已本地化的
 * 具体结论——把它们压成一句笼统的「本轮执行失败」会丢掉用户最需要的信息。
 *
 * T5：但后端有时只给回一个裸错误码（`rate_limited` / `E_UPSTREAM`），直接当标题
 * 就是把机器码当人话。裸码一律换成「未知错误」人话标题，原始码保留在下面的
 * 技术细节 `raw` 行里，不丢证据。
 */
const cardTitle = computed(() => {
  if (isProviderFailure.value) return t(failureCopy.value.titleKey)
  const raw = (props.message.text || '').trim()
  if (!raw) return t(failureCopy.value.titleKey)
  return isBareErrorCode(raw) ? t('chat.errorCard.unknownTitle') : raw
})

/** 裸码判定：无空白、无 CJK，且要么等于后端 errorCode，要么是常量/蛇形码形状。 */
function isBareErrorCode(value: string): boolean {
  if (!value || /\s/.test(value) || /[\u4e00-\u9fff]/.test(value)) return false
  if (value === (props.message.errorCode || '').trim()) return true
  return /^[A-Z][A-Z0-9_.:-]{3,}$/.test(value) || /^[a-z][a-z0-9]*(?:_[a-z0-9]+)+$/.test(value)
}
const delivery = computed<ErrorDelivery>(() => errorDetail.value.delivery ?? 'unknown')
const retryabilityText = computed(() => {
  const retryable = errorDetail.value.retryable
  if (retryable === undefined) return ''
  return t(retryable ? 'chat.errorCard.retryable' : 'chat.errorCard.notRetryable')
})
const deliveryText = computed(() => {
  if (delivery.value === 'saved') return t('chat.errorCard.deliverySaved')
  if (delivery.value === 'not_sent') return t('chat.errorCard.deliveryNotSent')
  return t('chat.errorCard.deliveryUnknown')
})

function detailValue(value: string | undefined): string {
  return value && value.trim() ? value.trim() : t('chat.errorCard.notProvided')
}
</script>

<style scoped>
.msg-system-wrap {
  display: flex;
  justify-content: center;
  padding: 0.375rem 2rem;
}

.msg-system {
  font-size: var(--fs-xs);
  color: var(--text-dim);
  padding: 0.25rem 0.625rem;
  border-radius: var(--radius-md);
  max-width: 70%;
  text-align: center;
}

.msg-system.error {
  background: color-mix(in srgb, var(--danger) 10%, var(--bg-surface));
  color: var(--danger);
}

.msg-system-label {
  font-weight: 600;
  margin-right: 0.375rem;
}

.msg-system__text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

/* Quiet, hover-revealed timestamp on the centered status pill. */
.msg-system-time {
  margin-left: 0.375rem;
  font-size: var(--fs-xs);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
  opacity: 0;
  transition: opacity var(--dur-fast);
}

.msg-system-wrap:hover .msg-system-time {
  opacity: 1;
}

@media (hover: none) {
  .msg-system-time {
    opacity: 1;
  }
}

/* ── Subagent card: replace the centered pill with a left-aligned card so a
    finished child agent reads as first-class activity, not system chatter. */
.msg-system-wrap:has(.agent-card),
.msg-system-wrap:has(.subagent-group) {
  justify-content: flex-start;
  padding: 0.375rem 1rem;
}

.msg-system:has(.agent-card),
.msg-system:has(.subagent-group) {
  background: transparent;
  padding: 0;
  text-align: left;
  max-width: 100%;
}

/* ── Error card (role: error) ──────────────────────────────────────────
   Left-aligned, danger-tinted card so a failed turn is unmissable.
   宽度/圆角与 composer 面板同一口径：宽度只到 --composer-col，不再铺满
   整条阅读列（真机截图里右侧 2/3 是空白）。 */
.msg-error-wrap {
  display: flex;
  justify-content: flex-start;
  /* 与 composer 面板同列：桌面窗口里 composer-inner 在 820px 上限内居中，
     其左边界比行起点再进「--chat-gutter + 24px」（实测 1024 宽：行 x=69，面板 x=157）。 */
  padding: 0.5rem 0 0.5rem calc(var(--chat-gutter, 24px) + 24px);
}

.msg-error-card {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  box-sizing: border-box;
  width: min(100%, var(--composer-col, 820px));
  min-width: 0;
  /* flex 子项默认会收缩：手机端为了补回 composer 的宽度差，卡片允许略超出
     阅读行，不能被 flex-shrink 又压回 100%。 */
  flex-shrink: 0;
  padding: 0.75rem 1rem;
  border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--border));
  border-left: 3px solid var(--danger);
  border-radius: var(--radius-modal);
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-surface));
  animation: errorCardIn var(--dur-base) var(--ease-out) both;
}

.msg-error-card__head {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.msg-error-card__icon {
  flex-shrink: 0;
  display: inline-flex;
  color: var(--danger);
}

.msg-error-card__heading {
  font-size: var(--fs-xs);
  font-weight: 700;
  color: var(--danger);
  line-height: 1.3;
}

.msg-error-card__time {
  margin-left: auto;
  flex-shrink: 0;
  font-size: var(--fs-xs);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.msg-error-card__body {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  min-width: 0;
}

.msg-error-card__title {
  margin: 0;
  font-size: var(--fs-sm);
  font-weight: 650;
  color: var(--text);
  line-height: 1.4;
}

.msg-error-card__advice {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-muted);
  line-height: 1.5;
}

/* 「已保存 / 未发送」是错误卡的第二层结论：用户据此决定要不要再发一次。 */
.msg-error-card__delivery {
  margin: 0.125rem 0 0;
  font-size: var(--fs-xs);
  line-height: 1.45;
  color: var(--text-dim);
}

.msg-error-card__delivery[data-delivery='saved'] {
  color: var(--ok);
}

.msg-error-card__delivery[data-delivery='not_sent'] {
  color: var(--warn);
}

/* 「还能不能重试」来自网关判定：不可重试时用警示色，避免用户徒劳重跑。 */
.msg-error-card__retryability {
  margin: 0.125rem 0 0;
  font-size: var(--fs-xs);
  line-height: 1.45;
  color: var(--text-dim);
}

.msg-error-card__retryability[data-retryable='no'] {
  color: var(--warn);
}

.msg-error-card__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  margin-top: 0.125rem;
}

/* 次级出口：文本链接式，权重明确低于主按钮。 */
.msg-error-card__link {
  padding: 0;
  border: none;
  background: none;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  text-decoration: underline;
  text-underline-offset: 2px;
  cursor: pointer;
  transition: color var(--dur-fast);
}

.msg-error-card__link:hover {
  color: var(--danger);
}

.msg-error-card__resume,
.msg-error-card__action {
  padding: 0.375rem 0.875rem;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--danger);
  background: color-mix(in srgb, var(--danger) 10%, var(--bg-surface));
  border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--border));
  border-radius: var(--radius-control);
  cursor: pointer;
  transition: background var(--dur-fast), border-color var(--dur-fast);
}

/* 主操作（重试/恢复执行）实心强调，与「查看日志」等次级入口拉开层级。 */
.msg-error-card__action--primary {
  color: var(--accent-foreground);
  background: var(--accent);
  border-color: var(--accent);
}

.msg-error-card__resume:hover:not(:disabled),
.msg-error-card__action:hover:not(:disabled) {
  background: color-mix(in srgb, var(--danger) 20%, var(--bg-surface));
}

.msg-error-card__action--primary:hover:not(:disabled) {
  background: color-mix(in srgb, var(--accent) 88%, var(--text) 12%);
}

.msg-error-card__resume:disabled {
  opacity: 0.55;
  cursor: default;
}

/* 技术细节：默认折叠，只在排障时展开；字段真实，缺项显示「未提供」。 */
.msg-error-card__details {
  margin-top: 0.125rem;
  border-top: 1px solid color-mix(in srgb, var(--danger) 24%, var(--border));
  padding-top: 0.375rem;
}

.msg-error-card__details-summary {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  cursor: pointer;
  user-select: none;
}

.msg-error-card__details-summary:hover {
  color: var(--text-muted);
}

.msg-error-card__details-list {
  display: grid;
  gap: 0.25rem;
  margin: 0.5rem 0 0;
  font-size: var(--fs-xs);
}

.msg-error-card__details-row {
  display: grid;
  grid-template-columns: minmax(5.5rem, max-content) minmax(0, 1fr);
  gap: 0.75rem;
}

.msg-error-card__details-row dt {
  color: var(--text-dim);
}

.msg-error-card__details-row dd {
  margin: 0;
  min-width: 0;
  color: var(--text-muted);
  overflow-wrap: anywhere;
}

.msg-error-card__raw {
  font-family: var(--font-mono);
  white-space: pre-wrap;
}

/* 手机：composer 面板几乎满宽（左右各 ~12px），错误卡也按同一内缩量铺开，
   不再沿用桌面的 48px 左移。 */
@media (max-width: 767.98px) {
  .msg-error-wrap {
    padding-inline: 0;
  }

  .msg-error-card {
    /* 手机 composer 面板比阅读行更宽（它居中且左右各留 ~12px），
       错误卡补回这段差，宽度与面板一致。 */
    width: min(calc(100% + 0.875rem), var(--composer-col, 820px));
  }
}

@keyframes errorCardIn {
  from {
    opacity: 0;
    transform: translateY(6px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .msg-error-card {
    animation: none;
  }

  .msg-error-card__time {
    transition: none;
  }
}
</style>
