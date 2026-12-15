<!--
  交付回执卡片（FR-07）。

  一回合结束后回答四个问题：改了什么 / 产出了什么 / 验证了什么 / 花了多少。
  顶栏只读后端统一 `delivery.status`；产物、哈希、台账或机器验证任一不齐都显示「未交付」，
  详细区保留各项证据，不用模型自述冒充证据。

  设计取舍：
  · 默认折叠：正常回合只占一行，不打断阅读；
  · 验证结论用颜色 + 文字双编码（不只靠颜色区分）；
  · 列表里出现的产物会标注「磁盘上是否还在」，登记过但已消失的会单独点名；
  · 后端不可用时降级为一行说明，不弹 toast、不伪造数据。
-->
<template>
  <section v-if="visible" class="receipt" :class="`receipt--${tone}`">
    <DisclosureCapsule
      head-class="receipt__head"
      :expanded="open || accepted"
      :disabled="accepted"
      :title="scopeTitle"
      @click="toggleOpen"
      @escape="closeOnEscape"
    >
      <template #icon><Icon name="listChecks" :size="13" aria-hidden="true" /></template>
      <template #title><span class="receipt__title">{{ t('chat.receipt.title') }}</span></template>
      <template #status>
        <span class="receipt__verdict">{{ verdictLabel }}</span>
        <span
          v-if="receipt?.ok && !emptyReceipt"
          class="receipt__completion-gate"
          data-testid="receipt-completion-gate"
          :data-can-claim-complete="completionGate.allowed ? 'true' : 'false'"
          :data-external-effects="externalEffects"
          :data-gate-reasons="completionGate.reasons.join(',')"
          :title="completionGate.reasons.join(', ')"
        >{{ completionLabel }}</span>
      </template>
      <template #summary>
        <span v-if="summaryText" class="receipt__summary" :title="summaryText">{{ summaryText }}</span>
      </template>
      <template #trailing>
        <span class="receipt__spacer" />
        <span v-if="loading" class="receipt__hint">{{ t('chat.receipt.loading') }}</span>
        <Icon v-if="!accepted" :name="open ? 'chevronDown' : 'chevronRight'" :size="13" aria-hidden="true" />
      </template>
    </DisclosureCapsule>

    <!--
      证据行（第二行）：档位 / SKIP / 扫描面 / 时间。固定单行高度、默认不展开明细；
      四态只反映"验证到什么程度"，不替代上面的交付裁决。
    -->
    <div class="receipt__evidence" data-testid="receipt-evidence" :data-verdict="verdict">
      <span class="receipt__evidence-state">{{ evidenceLabel }}</span>
      <span v-if="evidenceMeta" class="receipt__evidence-meta" :title="evidenceMeta">{{ evidenceMeta }}</span>
    </div>

    <dl
      v-if="receipt?.ok && !emptyReceipt && !loadError"
      class="receipt__glance"
      data-testid="receipt-glance"
      :data-result="glance.result"
      :data-can-claim-complete="glance.completion.allowed ? 'true' : 'false'"
    >
      <div class="receipt__glance-item" data-testid="receipt-glance-result" :data-state="glance.result">
        <dt>{{ t('chat.receipt.glance.result') }}</dt>
        <dd>{{ glanceResultText }}</dd>
      </div>
      <div class="receipt__glance-item" data-testid="receipt-glance-unfinished">
        <dt>{{ t('chat.receipt.glance.unfinished') }}</dt>
        <dd :title="unfinishedTitle">{{ unfinishedText }}</dd>
      </div>
      <div class="receipt__glance-item" data-testid="receipt-glance-verification" :data-state="verificationGlanceState">
        <dt>{{ t('chat.receipt.glance.verification') }}</dt>
        <dd :title="verificationTitle">{{ verificationText }}</dd>
      </div>
      <div class="receipt__glance-item" data-testid="receipt-glance-cost">
        <dt>{{ t('chat.receipt.glance.cost') }}</dt>
        <dd :title="budgetText">{{ costText }}</dd>
      </div>
      <div class="receipt__glance-item receipt__glance-item--next" data-testid="receipt-glance-next" :data-action="glance.next">
        <dt>{{ t('chat.receipt.glance.next') }}</dt>
        <dd>{{ nextActionText }}</dd>
      </div>
    </dl>

    <p v-if="loadError" class="receipt__note">{{ loadError }}</p>
    <p v-else-if="emptyReceipt" class="receipt__note">{{ t('chat.receipt.noReceipt') }}</p>

    <div v-else-if="(open || accepted) && receipt" class="receipt__body">
      <!-- 人工终态（Q2）：可见、不可折叠、永远写明"不等于完成"。 -->
      <div v-if="accepted" class="receipt__section receipt__section--accept" data-testid="receipt-acceptance">
        <h4 class="receipt__label">{{ t('chat.receipt.accept.title') }}</h4>
        <p class="receipt__note">{{ t('chat.receipt.accept.detail') }}</p>
        <ul v-if="receipt.acceptance?.missing?.length" class="receipt__list">
          <li v-for="(item, i) in receipt.acceptance.missing" :key="`acc-${i}`" class="receipt__row">
            <span class="receipt__dot is-warn" />
            <code class="receipt__cmd" :title="item">{{ item }}</code>
          </li>
        </ul>
        <button
          type="button"
          class="receipt__link"
          :disabled="accepting"
          data-testid="receipt-revoke-acceptance"
          @click="revokeAcceptance"
        >
          {{ t('chat.receipt.accept.revoke') }}
        </button>
      </div>

      <!-- 验证 -->
      <div class="receipt__section">
        <h4 class="receipt__label">{{ t('chat.receipt.verification') }}</h4>
        <p class="receipt__criteria" data-testid="receipt-criteria">
          <span>{{ criteriaText }}</span>
          <span class="receipt__meta">· {{ t('chat.receipt.criteria.reverseUnknown') }}</span>
        </p>
        <p class="receipt__criteria receipt__criteria--version" data-testid="receipt-criteria-version">
          <span class="receipt__meta">{{ criteriaVersionText }}</span>
        </p>
        <p v-if="!checks.length" class="receipt__note">{{ t('chat.receipt.noVerification') }}</p>
        <ul v-else class="receipt__list">
          <li v-for="(check, i) in checks" :key="`v-${i}`" class="receipt__row">
            <span class="receipt__dot" :class="check.ok === true ? 'is-ok' : check.ok === false ? 'is-fail' : 'is-unknown'" />
            <code class="receipt__cmd" :title="check.command">{{ check.command }}</code>
            <span class="receipt__meta">
              {{ check.ok === true
                ? t('chat.receipt.checkPassed')
                : check.ok === false
                  ? t('chat.receipt.checkFailed')
                  : t('chat.receipt.checkUnknown') }}
              <template v-if="check.elapsedMs > 0"> · {{ formatDuration(check.elapsedMs) }}</template>
            </span>
          </li>
        </ul>
      </div>

      <!-- 降级：凡是跳过 / 未执行 / 兜底的检查，必须在这里点名，不能只留在日志里。 -->
      <div v-if="degradations.length" class="receipt__section" data-testid="receipt-degradations">
        <h4 class="receipt__label">{{ t('chat.receipt.degradation.count', { n: degradations.length }) }}</h4>
        <ul class="receipt__list">
          <li v-for="(item, i) in degradations" :key="`d-${i}`" class="receipt__row">
            <span class="receipt__dot is-warn" />
            <code class="receipt__cmd" :title="item.id">{{ item.id }}</code>
            <span class="receipt__meta">{{ item.status }}</span>
          </li>
        </ul>
      </div>

      <!-- 改动：每一行都可点开内联 diff（+绿 / -红 / hunk 中性 / 黄色 gutter）。 -->
      <div v-if="changes.length || externalChanges.length" class="receipt__section">
        <h4 class="receipt__label">{{ t('chat.receipt.changes', { n: changes.length }) }}</h4>
        <ul class="receipt__list">
          <li v-for="(change, i) in changes" :key="`c-${i}`">
            <button
              type="button"
              class="receipt__row receipt__row--change"
              :class="{ 'is-open': openedChangePath === change.path }"
              :aria-expanded="openedChangePath === change.path"
              data-testid="receipt-change-row"
              @click="toggleChange(change.path)"
            >
              <span class="receipt__kind" :class="`is-${change.kind}`">{{ kindLabel(change.kind) }}</span>
              <code class="receipt__path" :title="change.path">{{ change.path }}</code>
              <span class="receipt__meta">{{ change.tool }}</span>
              <Icon
                :name="openedChangePath === change.path ? 'chevronDown' : 'chevronRight'"
                :size="11"
                aria-hidden="true"
              />
            </button>
          </li>
        </ul>
        <FileChangeDiffViewer
          v-if="openedChangePath"
          :session-key="sessionKey"
          :only-path="openedChangePath"
          :initial-open-path="openedChangePath"
          embedded
        />
        <!-- 归属：默认只给数量，点开才给路径；差集不并入上面的改动计数。 -->
        <div v-if="externalChanges.length" class="receipt__external" data-testid="receipt-external-changes">
          <span>{{ t('chat.receipt.external.count', { n: externalChanges.length }) }}</span>
          <button
            type="button"
            class="receipt__link"
            :aria-expanded="externalOpen"
            @click="externalOpen = !externalOpen"
          >
            {{ externalOpen ? t('chat.receipt.external.collapse') : t('chat.receipt.external.expand') }}
          </button>
          <span class="receipt__meta">· {{ t('chat.receipt.external.note') }}</span>
        </div>
        <ul v-if="externalOpen" class="receipt__list receipt__list--external">
          <li v-for="(change, i) in externalChanges" :key="`x-${i}`" class="receipt__row">
            <span class="receipt__kind" :class="`is-${change.kind}`">{{ kindLabel(change.kind) }}</span>
            <code class="receipt__path" :title="change.path">{{ change.path }}</code>
            <span class="receipt__meta">{{ change.tool }}</span>
          </li>
        </ul>
      </div>

      <!-- 产物 -->
      <div v-if="artifacts.length" class="receipt__section">
        <h4 class="receipt__label">{{ t('chat.receipt.artifacts', { n: artifacts.length }) }}</h4>
        <ul class="receipt__list">
          <li v-for="(artifact, i) in artifacts" :key="`a-${i}`" class="receipt__row">
            <span class="receipt__dot" :class="artifact.present ? 'is-ok' : 'is-fail'" />
            <code class="receipt__path" :title="artifact.name">{{ artifact.name }}</code>
            <span class="receipt__meta">
              {{ formatBytes(artifact.size) }}
              <template v-if="!artifact.present"> · {{ t('chat.receipt.missingOnDisk') }}</template>
              <template v-else-if="artifact.hashMatches === false"> · {{ t('chat.receipt.hashNotReconciled') }}</template>
            </span>
          </li>
        </ul>
      </div>

      <!-- 产物验收：检查了哪些项、哪些没覆盖、每条问题的证据与回炉轮次 -->
      <div class="receipt__section">
        <ArtifactAcceptancePanel :session-key="sessionKey" />
      </div>

      <!-- 用量 -->
      <div class="receipt__section receipt__section--budget">
        <h4 class="receipt__label">{{ t('chat.receipt.budget') }}</h4>
        <p class="receipt__note">
          {{ budgetText }}
        </p>
      </div>

      <!-- 人工接受（Q2）：只在「未通过」且未接受时出现；动作与完成严格分开。 -->
      <div v-if="canAccept && !accepted" class="receipt__section receipt__section--accept-action">
        <p class="receipt__note">{{ t('chat.receipt.accept.hint') }}</p>
        <button
          type="button"
          class="receipt__accept-btn"
          :disabled="accepting"
          data-testid="receipt-accept-unverified"
          @click="acceptUnverified"
        >
          {{ accepting ? t('chat.receipt.accept.saving') : t('chat.receipt.accept.action') }}
        </button>
        <p v-if="acceptError" class="receipt__note receipt__note--error">{{ acceptError }}</p>
      </div>

      <!-- 外部副作用（REQ-CHAT-06 / R6）：后端没报 ≠ 没有；报了但没逐条回执 ≠ 已证实。 -->
      <div
        class="receipt__section"
        data-testid="receipt-external-effects"
        :data-state="externalEffects"
      >
        <h4 class="receipt__label">{{ t('chat.receipt.externalEffects.title') }}</h4>
        <p class="receipt__note receipt__note--inline">{{ externalEffectsText }}</p>
      </div>

      <!-- 未证实项 -->
      <div v-if="gaps.length" class="receipt__section">
        <h4 class="receipt__label">{{ t('chat.receipt.unattested') }}</h4>
        <ul class="receipt__list">
          <li v-for="(gap, i) in gaps" :key="`g-${i}`" class="receipt__row receipt__row--gap">
            <span class="receipt__dot is-warn" />
            <span class="receipt__gap">{{ gapText(gap) }}</span>
          </li>
        </ul>
      </div>
    </div>

    <button
      v-if="(open || accepted) && receipt"
      type="button"
      class="receipt__refresh"
      :disabled="loading"
      @click="load()"
    >
      <Icon name="refresh" :size="12" aria-hidden="true" />
      <span>{{ t('chat.receipt.refresh') }}</span>
    </button>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import DisclosureCapsule from '@/components/chat/DisclosureCapsule.vue'
import ArtifactAcceptancePanel from '@/components/chat/ArtifactAcceptancePanel.vue'
import FileChangeDiffViewer from '@/components/chat/turn/tray/FileChangeDiffViewer.vue'
import { useRpcStore } from '@/stores/rpc'
import { useTurnSurface } from '@/composables/chat/turnSurfaceExclusion'
import {
  type ReceiptAcceptance,
  type ReceiptChange,
  type ReceiptGap,
  type TaskReceipt,
  formatBytes,
  hasReceiptContent,
  isAcceptedUnverified,
  receiptCounts,
  receiptTone,
  sortGaps,
  canClaimTaskComplete,
  externalEffectsState,
  receiptSummary,
} from './receiptViewModel'
import {
  formatStampTime,
  parseVerifyStamp,
  stampCriteria,
  stampCriteriaVersion,
  stampDegradations,
  stampSkipped,
  stampVerdict,
  stampWorkspacePath,
  type VerifyStamp,
} from '@/utils/chat/verifyStamp'

const props = withDefaults(defineProps<{
  sessionKey: string
  /** 本回合起始（通常为用户消息时间戳） */
  since?: string | number | null
  /** 本回合结束（通常为这条助手消息时间戳） */
  until?: string | number | null
  /** `verify.sh` 结尾打印的 `STAMP=` 路径；由 AssistantMessage 从工具结果里取。 */
  stampPath?: string
}>(), { since: null, until: null, stampPath: '' })

const { t } = useI18n()
const rpc = useRpcStore()

const loading = ref(false)
const loadError = ref('')
const receipt = ref<TaskReceipt | null>(null)
const open = ref(false)
/** 交付回执里点开的那一行文件；空串表示没有展开。 */
const openedChangePath = ref('')
/** 同一回合内证据明细 / 变更清单 / 缓存指标只允许展开一个。 */
const turnKey = computed(() => `${props.sessionKey}|${String(props.since ?? '')}|${String(props.until ?? '')}`)
const surface = useTurnSurface(() => turnKey.value, 'receipt')
watch(surface.isActive, (active) => {
  // 已接受（未验证）是终态，回执不允许被折叠隐藏（Q2）。
  if (!active && open.value && !accepted.value) open.value = false
})

function toggleOpen() {
  if (accepted.value) return
  if (open.value) {
    open.value = false
    surface.release()
    return
  }
  open.value = true
  surface.claim()
}

/** Esc 收起（§3.8 键盘契约）：只收起、不展开，且不越过已接受的终态。 */
function closeOnEscape() {
  if (accepted.value || !open.value) return
  open.value = false
  surface.release()
}
/** 后端没有 `task.receipt`（旧二进制）：整张卡静默隐藏，不把「方法不存在」当成错误刷屏。 */
const unsupported = ref(false)
/** 戳记 JSON；缺失 / 读不到时保持 null，回执按「无戳记」如实显示。 */
const stamp = ref<VerifyStamp | null>(null)
/** 本回执之外的改动（进程级台账差集）；默认只显示数量。 */
const externalChanges = ref<ReceiptChange[]>([])
const externalOpen = ref(false)
/** Q2：人工「接受（未验证）」——独立终态，永不并入 delivered/passed。 */
const accepted = computed(() => isAcceptedUnverified(receipt.value))
const completionGate = computed(() => canClaimTaskComplete(receipt.value))
const externalEffects = computed(() => externalEffectsState(receipt.value))
const completionLabel = computed(() => {
  if (completionGate.value.allowed) return t('task.gate.verdict.pass')
  if (accepted.value) {
    return `${t('chat.receipt.accept.label')} · ${t('chat.receipt.accept.notCompletion')}`
  }
  if (externalEffects.value === 'unreported' && completionGate.value.reasons.length === 1) {
    return `${t('chat.receipt.unattested')} · external_effects_unreported`
  }
  if (externalEffects.value === 'unreceipted') {
    return `${t('chat.receipt.unattested')} · external_effects_unreceipted`
  }
  return `${t('workbench.runtime.quality.verdictValue.unverified')} · ${t('chat.receipt.accept.notCompletion')}`
})

/**
 * 展开区的外部副作用说明（R6）。
 *
 * 三态与 `externalEffectsState` 一一对应，不做第四种「看起来没事」：
 *   · reported      —— 后端显式给了空数组：没有已知外部副作用；
 *   · unreceipted   —— 有条目但没有逐条回执（或形状不可核验）：不计入已证实；
 *   · unreported    —— 后端没这个字段：不能据此认为没有。
 */
const externalEffectsText = computed(() => {
  const state = externalEffects.value
  if (state === 'reported') return t('chat.receipt.externalEffects.reported')
  if (state === 'unreceipted') {
    const raw = receipt.value?.externalEffects
    const n = Array.isArray(raw) ? raw.length : 0
    return n > 0
      ? t('chat.receipt.externalEffects.unreceipted', { n })
      : t('chat.receipt.externalEffects.unreceiptedMalformed')
  }
  return t('chat.receipt.externalEffects.unreported')
})

/**
 * 「等待证据核验」态（R6 / §5.2.3）：回合已终态、证据还在路上。
 *
 * 必须与「回执不可用」（读失败 / 空回执）分开：把等待画成不可用是谎报失败，
 * 把等待画成已交付则是先全绿再改回。这里只给中性等待词，裁决区不出绿。
 */
const awaitingEvidence = computed(() => loading.value && !receipt.value && !loadError.value)
const accepting = ref(false)
const acceptError = ref('')
const canAccept = computed(() => {
  // 必须有可定位的回合窗，否则接受记录无法与回执对上（后端也会拒绝空窗）。
  const hasWindow = Boolean(props.since) || Boolean(props.until)
  return Boolean(receipt.value?.ok) && hasWindow && !accepted.value && verdict.value !== 'passed'
})

/** 四态判定只认戳记 + 回执命令，不看模型自述。 */
const verdict = computed(() => stampVerdict(stamp.value, checks.value.length))
const hasContradictoryItemEvidence = computed(() => {
  const value = receipt.value
  if (!value) return false
  const artifacts = Array.isArray(value.artifacts) ? value.artifacts : []
  const checks = Array.isArray(value.verification?.checks) ? value.verification.checks : []
  const badArtifact = artifacts.some(artifact =>
    artifact.present === false
    || artifact.hashMatches === false
    || Boolean(artifact.validationError)
    || artifact.actualSize === 0,
  )
  const badCheck = checks.some(check =>
    check.ok === false || (typeof check.exitCode === 'number' && check.exitCode !== 0),
  )
  return badArtifact || badCheck || (value.delivery?.reasons?.length ?? 0) > 0
})
const tone = computed(() => {
  // 人工接受是独立终态：颜色/文案永远与「完成（ok）」区分，也不借用失败红。
  if (accepted.value) return 'accepted'
  if (hasContradictoryItemEvidence.value) return 'danger'
  return receiptTone(receipt.value?.delivery?.status ?? (receipt.value ? 'not_delivered' : undefined))
})
const verdictLabel = computed(() => {
  if (awaitingEvidence.value) return t('chat.receipt.verdict.awaitingEvidence')
  if (!receipt.value?.ok || emptyReceipt.value) return t('chat.receipt.verdict.unavailable')
  if (accepted.value) return t('chat.receipt.accept.label')
  // Contradictory item evidence vetoes an optimistic top-level `delivered`.
  // Missing whole-task fields alone are left to the separate completion gate.
  return receipt.value.delivery?.status === 'delivered' && !hasContradictoryItemEvidence.value
    ? t('chat.receipt.verdict.delivered')
    : t('chat.receipt.verdict.notDelivered')
})
const checks = computed(() => receipt.value?.verification?.checks || [])
const changes = computed(() => receipt.value?.changes || [])
const artifacts = computed(() => receipt.value?.artifacts || [])
const gaps = computed(() => sortGaps(receipt.value?.unattested))
const visible = computed(() =>
  !unsupported.value
  && (loading.value || Boolean(loadError.value) || Boolean(receipt.value)),
)
const emptyReceipt = computed(() =>
  Boolean(receipt.value?.ok) && !hasReceiptContent(receipt.value),
)

const evidenceLabel = computed(() => {
  if (awaitingEvidence.value) return t('chat.receipt.verdict.awaitingEvidence')
  return accepted.value ? t('chat.receipt.accept.evidence') : t(`chat.receipt.evidence.${verdict.value}`)
})

const evidenceMeta = computed(() => {
  const parts: string[] = []
  const current = stamp.value
  if (accepted.value) {
    const record = receipt.value?.acceptance
    if (record?.acceptedBy) parts.push(t('chat.receipt.accept.by', { who: record.acceptedBy }))
    const at = formatStampTime(record?.acceptedAt || '')
    if (at) parts.push(at)
    const missing = record?.missing?.length ?? 0
    if (missing > 0) parts.push(t('chat.receipt.accept.missingCount', { n: missing }))
    parts.push(t('chat.receipt.accept.notCompletion'))
    return parts.join(' · ')
  }
  if (current) {
    if (current.mode) parts.push(current.mode)
    if (verdict.value === 'partial') parts.push(t('chat.receipt.evidence.notCompletionTier'))
    parts.push(t('chat.receipt.evidence.skipped', { n: stampSkipped(current) }))
    parts.push(t('chat.receipt.evidence.scanned', { n: current.checks.length }))
    const time = formatStampTime(current.finished)
    if (time) parts.push(time)
  } else {
    parts.push(t('chat.receipt.evidence.noStamp'))
    if (checks.value.length) parts.push(t('chat.receipt.evidence.scanned', { n: checks.value.length }))
  }
  return parts.join(' · ')
})

/** M11：判据版本。戳记没有该字段时明确说「未知」，不显示 0、不省略。 */
const criteriaVersionText = computed(() => {
  const version = stampCriteriaVersion(stamp.value)
  return version
    ? t('chat.receipt.criteria.version', { version })
    : t('chat.receipt.criteria.versionUnknown')
})

/** 判据集合：本次实际执行过的门禁项；缺失时说"未声明"，不编造标准。 */
const criteria = computed(() => stampCriteria(stamp.value, checks.value.length))
const criteriaText = computed(() => {
  if (criteria.value.source === 'none') return t('chat.receipt.criteria.none')
  const source = criteria.value.source === 'stamp'
    ? t('chat.receipt.criteria.sourceStamp')
    : t('chat.receipt.criteria.sourceReceipt')
  return t('chat.receipt.criteria.items', { n: criteria.value.count, source })
})

/** 降级清单：戳记里非 pass 的项 + 回执标记的窗口退化。 */
const degradations = computed(() => {
  const list = stampDegradations(stamp.value).map(item => ({ id: item.id, status: item.status }))
  if (receipt.value?.scope?.degraded) {
    list.push({ id: 'scope', status: 'degraded' })
  }
  return list
})

const summaryText = computed(() => {
  if (!receipt.value?.ok) return ''
  const c = receiptCounts(receipt.value)
  const parts: string[] = []
  if (c.changes) parts.push(t('chat.receipt.metric.changes', { n: c.changes }))
  if (c.artifacts) parts.push(t('chat.receipt.metric.artifacts', { n: c.artifacts }))
  if (c.tools) parts.push(t('chat.receipt.metric.tools', { n: c.tools }))
  return parts.join(' · ')
})

/** 折叠态五格：结果 / 未完成 / 验证 / 成本 / 下一步，全部来自本回执。 */
const glance = computed(() => receiptSummary(receipt.value))
const glanceResultText = computed(() => {
  const state = glance.value.result
  let label: string
  if (state === 'complete') label = t('chat.receipt.glance.resultComplete')
  else if (state === 'partial') label = t('chat.receipt.glance.resultPartial')
  else if (state === 'failed') label = t('chat.receipt.glance.resultFailed')
  else if (state === 'accepted') label = t('chat.receipt.glance.resultAccepted')
  else if (state === 'unavailable') label = t('chat.receipt.verdict.unavailable')
  else label = t('chat.receipt.glance.resultUnverified')
  const outputs: string[] = []
  if ((glance.value.changes ?? 0) > 0) {
    outputs.push(t('chat.receipt.metric.changes', { n: glance.value.changes }))
  }
  if ((glance.value.artifacts ?? 0) > 0) {
    outputs.push(t('chat.receipt.metric.artifacts', { n: glance.value.artifacts }))
  }
  return outputs.length ? `${label} · ${outputs.join(' · ')}` : label
})

function countOrUnprovided(value: number | null): string {
  return value === null ? t('chat.receipt.glance.notProvided') : String(value)
}

const unfinishedText = computed(() => {
  const s = glance.value
  if (s.result === 'complete') return t('chat.receipt.glance.none')
  const parts: string[] = []
  if (s.missingArtifacts > 0) {
    parts.push(t('chat.receipt.glance.missingArtifacts', { n: s.missingArtifacts }))
  }
  if (s.invalidArtifacts > 0) {
    parts.push(t('chat.receipt.glance.invalidArtifacts', { n: s.invalidArtifacts }))
  }
  if ((s.checks?.failed ?? 0) > 0) {
    parts.push(t('chat.receipt.glance.failedChecks', { n: s.checks!.failed }))
  }
  if ((s.checks?.unknown ?? 0) > 0) {
    parts.push(t('chat.receipt.glance.unknownChecks', { n: s.checks!.unknown }))
  }
  if (s.completion.reasons.includes('external_effects_unreported')) {
    parts.push(t('chat.receipt.glance.externalUnreported'))
  } else if (s.completion.reasons.includes('external_effects_unreceipted')) {
    parts.push(t('chat.receipt.glance.externalUnreceipted'))
  }
  if (s.gaps === null) parts.push(t('chat.receipt.glance.gapsUnprovided'))
  else if (s.gaps > 0) parts.push(t('chat.receipt.glance.gaps', { n: s.gaps }))
  if (!parts.length) {
    if (!s.completion.allowed) return t('chat.receipt.glance.completionEvidencePending')
    if (s.changes === null || s.artifacts === null || s.checks === null) {
      return t('chat.receipt.glance.notProvided')
    }
    return t('chat.receipt.glance.noneRecorded')
  }
  return parts.join(' · ')
})

const unfinishedTitle = computed(() => {
  const s = glance.value
  return [
    t('chat.receipt.glance.changesCount', { n: countOrUnprovided(s.changes) }),
    t('chat.receipt.glance.artifactsPresent', {
      present: countOrUnprovided(s.artifactsPresent),
      total: countOrUnprovided(s.artifacts),
    }),
  ].join(' · ')
})

const verificationGlanceState = computed(() => {
  const checks = glance.value.checks
  if (!checks) return 'unprovided'
  if (checks.failed > 0) return 'failed'
  if (checks.unknown > 0 || checks.passed !== checks.total || checks.total === 0) return 'unverified'
  return receipt.value?.verification?.status === 'passed' ? 'passed' : 'unverified'
})

const verificationText = computed(() => {
  const checks = glance.value.checks
  if (!checks) return t('chat.receipt.glance.notProvided')
  if (checks.total === 0) return t('chat.receipt.glance.noChecks')
  return t('chat.receipt.glance.checksSummary', {
    passed: checks.passed,
    failed: checks.failed,
    unknown: checks.unknown,
    total: checks.total,
  })
})

const verificationTitle = computed(() => {
  if (verdict.value === 'passed') return t('chat.receipt.evidence.verified')
  if (verdict.value === 'failed') return t('chat.receipt.evidence.failed')
  if (verdict.value === 'partial') return t('chat.receipt.evidence.partial')
  return t('chat.receipt.evidence.unverified')
})

const costText = computed(() => {
  const cost = glance.value.cost
  if (!cost) return t('chat.receipt.glance.notProvided')
  if (cost.tokensIn === null && cost.tokensOut === null) {
    return t('chat.receipt.glance.notProvided')
  }
  return t('chat.receipt.glance.tokens', {
    in: cost.tokensIn === null ? '—' : cost.tokensIn,
    out: cost.tokensOut === null ? '—' : cost.tokensOut,
  })
})

const nextActionText = computed(() => {
  const next = glance.value.next
  if (next === 'none') return t('chat.receipt.glance.nextNone')
  if (next === 'verify') return t('chat.receipt.glance.nextVerify')
  if (next === 'artifacts') return t('chat.receipt.glance.nextArtifacts')
  if (next === 'gaps') return t('chat.receipt.glance.nextGaps')
  if (next === 'acceptance') return t('chat.receipt.glance.nextAcceptance')
  if (next === 'review') return t('chat.receipt.glance.nextReview')
  return t('chat.receipt.glance.nextUnavailable')
})

/** 证据行固定单行：档位 / SKIP / 扫描面 / 时间。 */

const budgetText = computed(() => {
  const b = receipt.value?.budget
  if (!b) return t('chat.receipt.budgetUnavailable')
  const parts: string[] = []
  if (typeof b.tokensIn === 'number' || typeof b.tokensOut === 'number') {
    parts.push(t('chat.receipt.tokens', { in: b.tokensIn ?? 0, out: b.tokensOut ?? 0 }))
  }
  if (b.model) parts.push(b.model)
  if (b.policy) parts.push(b.policy)
  if (b.runsElapsedMs && b.runsElapsedMs > 0) parts.push(formatDuration(b.runsElapsedMs))
  if (!parts.length) return t('chat.receipt.budgetUnavailable')
  return parts.join(' · ')
})

const scopeTitle = computed(() => receipt.value?.scope?.note || '')

function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`
  const secs = ms / 1000
  if (secs < 60) return `${Math.round(secs * 10) / 10} s`
  const mins = Math.floor(secs / 60)
  return `${mins} min ${Math.round(secs - mins * 60)} s`
}

function toggleChange(path: string) {
  openedChangePath.value = openedChangePath.value === path ? '' : path
}

function kindLabel(kind: string): string {
  const key = kind === 'create' || kind === 'modify' || kind === 'delete' ? kind : 'modify'
  return t(`chat.receipt.kind.${key}`)
}

/** 缺口文案：优先用 i18n 的 code 映射，未知 code 退回后端 detail。 */
function gapText(gap: ReceiptGap): string {
  const key = `chat.receipt.gap.${gap.code}`
  const translated = t(key, { n: gap.count ?? 0 })
  if (translated && translated !== key) return translated
  return gap.detail || gap.code
}

/**
 * 判定「这个方法在当前后端不存在」：老安装版没有 `task.receipt`，
 * 属于**版本差异**而非故障，静默隐藏卡片比每条回复下面挂一行红字更诚实。
 */
function isMethodMissing(code: string | undefined, message: string | undefined): boolean {
  const c = (code || '').toUpperCase()
  if (c === 'NOT_IMPLEMENTED' || c === 'METHOD_NOT_FOUND') return true
  return /not[_ ]?implemented|unknown method|method not found|方法不存在|未实现/i.test(message || '')
}

async function ensureConnected(): Promise<boolean> {
  if (rpc.isConnected) return true
  try {
    await rpc.waitForConnection(10_000)
    return rpc.isConnected
  } catch {
    return false
  }
}

/**
 * 读本回合的 `verify.sh` 戳记。
 * 拿不到就保持 null —— 证据行会写「无戳记」，绝不沿用上一次的结论、也不推断档位。
 */
async function loadStamp(): Promise<void> {
  stamp.value = null
  const path = stampWorkspacePath(props.stampPath)
  if (!path || !rpc.isConnected) return
  try {
    const res = await rpc.call<{ ok?: boolean, content?: string }>('workspace.file.read', { path })
    if (!res || res.ok === false || typeof res.content !== 'string') return
    stamp.value = parseVerifyStamp(res.content)
  } catch (error) {
    // 读取失败与"没有戳记"同义：回执保持未验证，不弹错、不伪造。留痕供诊断。
    console.warn('[delivery-receipt] 校验戳记读取失败，回执按未验证处理', path, error)
  }
}

/**
 * 本回执之外的改动（进程级台账 − 本会话改动）。
 * 台账没有会话键，所以只敢说「本回执外」，不敢声称归属某条会话。
 */
async function loadExternalChanges(): Promise<void> {
  externalChanges.value = []
  externalOpen.value = false
  if (!rpc.isConnected) return
  try {
    const res = await rpc.call<{ items?: ReceiptChange[] }>('workspace.file_changes.list', { limit: 200 })
    if (!res || !Array.isArray(res.items)) return
    const own = new Set(changes.value.map(change => change.path))
    externalChanges.value = res.items.filter(
      item => item && typeof item.path === 'string' && !own.has(item.path),
    )
  } catch (error) {
    // 台账不可用时不显示任何断言（既不说有，也不说没有）。留痕供诊断。
    console.warn('[delivery-receipt] workspace.file_changes.list 不可用，外部改动不显示', error)
  }
}

/** 接受时把「仍然缺什么」原样留存：后端只存字符串，不做二次解释。 */
const acceptanceMissing = computed(() => {
  const list: string[] = []
  for (const item of degradations.value) list.push(item.id)
  for (const gap of gaps.value) {
    const code = gap.code || ''
    if (code) list.push(code)
  }
  if (!list.length && verdict.value !== 'passed') list.push(`verification.status=${verdict.value}`)
  return [...new Set(list)].slice(0, 20)
})

/**
 * Q2 动作：人工接受「未验证」。
 * 落盘走 `session.acceptance.set`（Rust 原生，旧二进制会返回方法不存在 →
 * 这里只报失败，不退化成「假装已接受」）。
 */
async function acceptUnverified(): Promise<void> {
  if (!canAccept.value || accepting.value || !receipt.value?.ok) return
  accepting.value = true
  acceptError.value = ''
  try {
    if (!(await ensureConnected())) {
      acceptError.value = t('chat.receipt.notConnected')
      return
    }
    const params: Record<string, unknown> = {
      sessionKey: props.sessionKey,
      since: props.since ?? '',
      until: props.until ?? '',
      missing: acceptanceMissing.value,
      mode: stamp.value?.modeClass || stamp.value?.mode || '',
    }
    const res = await rpc.call<{
      ok?: boolean
      error?: string
      acceptance?: ReceiptAcceptance
    }>('session.acceptance.set', params)
    if (!res || res.ok === false) {
      acceptError.value = res?.error || t('chat.receipt.accept.failed')
      return
    }
    receipt.value = {
      ...receipt.value,
      acceptance: res.acceptance ?? {
        status: 'accepted_unverified',
        missing: acceptanceMissing.value,
      },
      terminalStatus: 'accepted_unverified',
    }
    // 终止态不可折叠：立刻展开并占住本回合的展开面。
    open.value = true
    surface.claim()
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    acceptError.value = isMethodMissing(undefined, msg) ? t('chat.receipt.accept.unsupported') : msg
  } finally {
    accepting.value = false
  }
}

/** 撤销接受：只回到「未验证」，不会变成完成。 */
async function revokeAcceptance(): Promise<void> {
  if (!accepted.value || accepting.value || !receipt.value?.ok) return
  accepting.value = true
  acceptError.value = ''
  try {
    if (!(await ensureConnected())) {
      acceptError.value = t('chat.receipt.notConnected')
      return
    }
    const res = await rpc.call<{ ok?: boolean, error?: string }>('session.acceptance.clear', {
      sessionKey: props.sessionKey,
      since: props.since ?? '',
      until: props.until ?? '',
    })
    if (!res || res.ok === false) {
      acceptError.value = res?.error || t('chat.receipt.accept.revokeFailed')
      return
    }
    receipt.value = { ...receipt.value, acceptance: null, terminalStatus: 'unverified' }
  } catch (err) {
    acceptError.value = err instanceof Error ? err.message : String(err)
  } finally {
    accepting.value = false
  }
}

async function load(): Promise<void> {
  if (!props.sessionKey) return
  if (!(await ensureConnected())) {
    loadError.value = t('chat.receipt.notConnected')
    return
  }
  loading.value = true
  loadError.value = ''
  try {
    const params: Record<string, unknown> = { sessionKey: props.sessionKey, limit: 50 }
    if (props.since !== null && props.since !== undefined && props.since !== '') params.since = props.since
    if (props.until !== null && props.until !== undefined && props.until !== '') params.until = props.until
    const res = await rpc.call<TaskReceipt>('task.receipt', params)
    if (!res || res.ok === false) {
      if (isMethodMissing(res?.code, res?.error)) {
        unsupported.value = true
        return
      }
      loadError.value = res?.error || t('chat.receipt.loadFailed')
      receipt.value = null
      return
    }
    receipt.value = res
    // 人工接受是终态：回执必须始终可见、不可折叠隐藏（Q2）。
    // 未交付/验证失败仍然默认折叠：历史会话首屏要留给对话，失败已在顶栏
    // 裁决与证据行写明，点开折叠头即可查证据，不靠自动展开抢占版面。
    if (isAcceptedUnverified(res)) {
      open.value = true
      surface.claim()
    }
    await loadStamp()
    await loadExternalChanges()
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    if (isMethodMissing(undefined, msg)) {
      unsupported.value = true
      return
    }
    loadError.value = msg
  } finally {
    loading.value = false
  }
}

watch(() => [props.sessionKey, props.since, props.until, props.stampPath], () => {
  receipt.value = null
  stamp.value = null
  externalChanges.value = []
  externalOpen.value = false
  open.value = false
  surface.release()
  openedChangePath.value = ''
  void load()
})

onMounted(() => { void load() })
onBeforeUnmount(() => { surface.release() })
</script>

<style scoped>
.receipt {
  margin-top: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  font-size: var(--fs-xs);
  overflow: hidden;
}

.receipt--ok { border-color: color-mix(in srgb, var(--ok) 34%, var(--border)); }
.receipt--accepted { border-color: color-mix(in srgb, var(--accent) 40%, var(--border)); }
.receipt--danger { border-color: color-mix(in srgb, var(--danger) 40%, var(--border)); }
.receipt--warn { border-color: color-mix(in srgb, var(--warn) 36%, var(--border)); }

.receipt__head {
  display: flex;
  width: 100%;
  height: 24px;
  min-height: 24px;
  align-items: center;
  gap: var(--sp-2);
  padding: 0 var(--sp-3);
  border: 0;
  background: transparent;
  color: var(--text);
  cursor: pointer;
  font: inherit;
  text-align: left;
  white-space: nowrap;
  overflow: hidden;
}

.receipt__head:hover { background: var(--bg-hover); }

.receipt__title { font-weight: 600; color: var(--text); }

.receipt__verdict {
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xs);
  background: var(--bg-hover);
  color: var(--text-muted);
}

.receipt__completion-gate {
  padding: 1px 7px;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}

.receipt__completion-gate[data-can-claim-complete='true'] {
  border-color: color-mix(in srgb, var(--ok) 45%, var(--hairline));
  color: var(--ok);
}

.receipt--ok .receipt__verdict { background: color-mix(in srgb, var(--ok) 16%, transparent); color: var(--ok); }
.receipt--accepted .receipt__verdict {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--accent);
}
.receipt--danger .receipt__verdict { background: color-mix(in srgb, var(--danger) 16%, transparent); color: var(--danger); }
.receipt--warn .receipt__verdict { background: color-mix(in srgb, var(--warn) 18%, transparent); color: var(--warn); }

/* 已接受是终态：头部只读，不再表现为可折叠控件。 */
.receipt__head[aria-disabled='true'] { cursor: default; }
.receipt__head[aria-disabled='true']:hover { background: transparent; }

.receipt__hint { color: var(--text-dim); }

.receipt__summary {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--text-dim);
}

.receipt__evidence {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  height: 24px;
  min-height: 24px;
  padding: 0 var(--sp-3);
  border-top: 1px solid var(--border);
  overflow: hidden;
  white-space: nowrap;
  font-size: var(--fs-xs);
  color: var(--text-dim);
}

.receipt__evidence-state { font-weight: 600; }
.receipt__evidence[data-verdict='passed'] .receipt__evidence-state { color: var(--ok); }
.receipt__evidence[data-verdict='partial'] .receipt__evidence-state { color: var(--warn); }
.receipt__evidence[data-verdict='failed'] .receipt__evidence-state { color: var(--danger); }
.receipt__evidence[data-verdict='unverified'] .receipt__evidence-state { color: var(--text-dim); }

.receipt__evidence-meta {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.receipt__glance {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(128px, 1fr));
  gap: var(--sp-2);
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border-top: 1px solid var(--border);
}

.receipt__glance-item {
  min-width: 0;
}

.receipt__glance-item dt {
  margin-bottom: 2px;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.02em;
  text-transform: uppercase;
}

.receipt__glance-item dd {
  margin: 0;
  color: var(--text-muted);
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.receipt__glance-item[data-state='complete'] dd,
.receipt__glance-item[data-state='passed'] dd { color: var(--ok); }
.receipt__glance-item[data-state='partial'] dd,
.receipt__glance-item[data-state='accepted'] dd,
.receipt__glance-item[data-state='unverified'] dd { color: var(--warn); }
.receipt__glance-item[data-state='failed'] dd { color: var(--danger); }

.receipt__criteria {
  display: flex;
  align-items: baseline;
  gap: var(--sp-1);
  margin: 0 0 var(--sp-1);
  color: var(--text-muted);
  line-height: 1.5;
}

.receipt__external {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
  color: var(--text-muted);
  line-height: 1.5;
}

.receipt__link {
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text);
  cursor: pointer;
  font: inherit;
  text-decoration: underline;
}

.receipt__link:hover { color: var(--text); }
.receipt__link:focus-visible { outline: none; box-shadow: var(--focus-ring); }

.receipt__list--external { margin-top: var(--sp-1); }

.receipt__spacer { flex: 1 1 auto; }

.receipt__note {
  margin: 0;
  padding: 0 var(--sp-3) var(--sp-2);
  color: var(--text-muted);
  line-height: 1.6;
}

/* 分区内的小节说明：外层已经给了内边距，这里不再叠一层。 */
.receipt__note--inline { padding: 0; }

.receipt__body {
  padding: 2px 10px 8px;
  border-top: 1px solid var(--border);
}

.receipt__section { margin-top: var(--sp-2); }

.receipt__section--budget .receipt__note { padding: 0; }

/* Q2：人工接受区——视觉上是「已裁决但未验证」，既不用完成绿，也不用失败红。 */
.receipt__section--accept,
.receipt__section--accept-action {
  border-left: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
  padding-left: var(--sp-2);
}

.receipt__accept-btn {
  margin-top: var(--sp-1);
  padding: 3px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-muted);
  font: inherit;
  cursor: pointer;
}

.receipt__accept-btn:hover { background: var(--bg-active, var(--bg-hover)); color: var(--text); }
.receipt__accept-btn:disabled { opacity: 0.6; cursor: default; }

.receipt__note--error { color: var(--danger); }

.receipt__criteria--version { margin-top: 2px; }

.receipt__label {
  margin: 0 0 var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.02em;
  text-transform: uppercase;
}

.receipt__list {
  margin: 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.receipt__row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
}

.receipt__dot {
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--text-dim);
}

.receipt__dot.is-ok { background: var(--ok); }
.receipt__dot.is-fail { background: var(--danger); }
.receipt__dot.is-unknown { background: var(--warn); }
.receipt__dot.is-warn { background: var(--warn); }

.receipt__cmd,
.receipt__path {
  font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.receipt__meta { flex: 0 0 auto; color: var(--text-dim); }

.receipt__kind {
  flex: 0 0 auto;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-sm);
  font-size: var(--fs-2xs);
  background: var(--bg-hover);
  color: var(--text-muted);
}

.receipt__kind.is-create { background: color-mix(in srgb, var(--ok) 16%, transparent); color: var(--ok); }
.receipt__kind.is-delete { background: color-mix(in srgb, var(--danger) 14%, transparent); color: var(--danger); }
.receipt__kind.is-modify { background: color-mix(in srgb, var(--warn) 16%, transparent); color: var(--warn); }

.receipt__row--change {
  width: 100%;
  margin-inline: -4px;
  padding: 2px 4px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.receipt__row--change:hover,
.receipt__row--change.is-open {
  background: var(--bg-hover);
}

.receipt__row--change:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

.receipt__row--change > svg {
  flex: 0 0 auto;
  color: var(--text-dim);
}

.receipt__row--gap { align-items: flex-start; }
.receipt__gap { color: var(--text-muted); line-height: 1.55; }

.receipt__refresh {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  margin: 0 var(--sp-3) var(--sp-2);
  padding: 2px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-2xs);
}

.receipt__refresh:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
.receipt__refresh:disabled { opacity: 0.5; cursor: not-allowed; }

@media (max-width: 1100px) {
  .receipt__glance { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .receipt__glance-item--next { grid-column: 1 / -1; }
}

@media (max-width: 640px) {
  .receipt__glance { grid-template-columns: minmax(0, 1fr); }
  .receipt__glance-item--next { grid-column: auto; }
}
</style>
