<template>
  <div ref="rootRef" class="run-mode-panel">
    <button
      type="button"
      class="btn btn--icon btn--ghost run-mode-panel__chip"
      :class="{ 'is-active': open }"
      :title="`${t('chat.composer.runModePanel')}：${summaryLabel}`"
      :aria-label="t('chat.composer.runModePanel')"
      aria-haspopup="dialog"
      :aria-expanded="open ? 'true' : 'false'"
      :aria-describedby="runModeLocked ? 'run-mode-panel-lock-tip' : undefined"
      @click="toggleOpen"
    >
      <Icon name="shield" :size="17" />
      <span
        v-if="showNewBadge"
        class="run-mode-panel__new"
        aria-hidden="true"
      >{{ t('chat.composer.badgeNew') }}</span>
      <span class="run-mode-panel__chip-label" :title="summaryLabel">{{ summaryLabel }}</span>
    </button>
    <span
      v-if="runModeLocked"
      id="run-mode-panel-lock-tip"
      class="run-mode-panel__lock-tip"
      role="tooltip"
    >{{ runModeLockMessage }}</span>

      <section
        v-if="open"
        class="run-mode-panel__popover"
        role="dialog"
        :aria-label="t('chat.composer.runModePanel')"
        @keydown.esc.stop="close"
      >
      <div class="run-mode-panel__head">
        <span>{{ t('chat.composer.runModePanel') }}</span>
        <button
          type="button"
          class="run-mode-panel__close"
          :aria-label="t('chat.closeComposerSettings')"
          @click="closeNow"
        >
          <Icon name="x" :size="14" />
        </button>
      </div>

      <!-- 权限档位：由运行模式 × 协作模式推导（permissionTier.ts），切换它就是同时改动
           那两个既有开关。下面的分段仍是细调入口，档位只是把它们合成一档。 -->
      <div class="run-mode-panel__section">
        <div class="run-mode-panel__section-title">{{ t('chat.permissionTier.label') }}</div>
        <div
          class="run-mode-panel__tiers"
          role="radiogroup"
          :aria-label="t('chat.permissionTier.label')"
        >
          <button
            v-for="option in tierOptions"
            :key="option.value"
            type="button"
            class="run-mode-panel__tier"
            :class="{ 'is-active': currentTier === option.value }"
            :disabled="option.disabled"
            :title="option.disabled && option.disabledReason ? option.disabledReason : undefined"
            role="radio"
            :aria-checked="currentTier === option.value ? 'true' : 'false'"
            :data-tier="option.value"
            @click="selectTier(option.value)"
          >
            <span class="run-mode-panel__tier-main">
              <span class="run-mode-panel__tier-label">{{ option.label }}</span>
              <Icon
                v-if="currentTier === option.value"
                name="check"
                :size="14"
              />
            </span>
            <span class="run-mode-panel__tier-desc">{{ option.description }}</span>
          </button>
        </div>
      </div>

      <!-- 提权确认：档位升高、或关闭人工确认时先问一次；确认之后才把改动发给上层。
           降档不问。 -->
      <div
        v-if="pending"
        class="run-mode-panel__elevate"
        role="group"
        aria-labelledby="run-mode-panel-elevate-title"
        data-testid="run-mode-elevation-confirm"
      >
        <p
          id="run-mode-panel-elevate-title"
          class="run-mode-panel__elevate-title"
        >{{ pending.title }}</p>
        <p class="run-mode-panel__elevate-desc">{{ pending.description }}</p>
        <p class="run-mode-panel__elevate-note">{{ t('chat.permissionTier.elevateNote') }}</p>
        <div class="run-mode-panel__elevate-actions">
          <button
            type="button"
            class="run-mode-panel__elevate-confirm"
            data-testid="run-mode-elevation-ok"
            @click="confirmElevation"
          >
            {{ t('chat.permissionTier.confirm') }}
          </button>
          <button
            type="button"
            class="run-mode-panel__elevate-cancel"
            data-testid="run-mode-elevation-cancel"
            @click="cancelElevation"
          >
            {{ t('chat.permissionTier.cancel') }}
          </button>
        </div>
      </div>

      <div class="run-mode-panel__section">
        <div class="run-mode-panel__section-title">{{ t('chat.composer.runMode') }}</div>
        <p
          v-if="runModeLocked"
          class="run-mode-panel__lock-note"
          role="note"
        >{{ runModeLockMessage }}</p>
        <ChatComposerRunMode
          inline
          :run-mode="runMode"
          :allowed-run-modes="allowedRunModes"
          :safe-setup-available="safeSetupAvailable"
          :safe-setup-state="safeSetupState"
          :run-mode-locked="runModeLocked"
          :run-mode-lock-message="runModeLockMessage"
          @close="requestClose"
          @set-run-mode="requestChange({ runMode: $event })"
        />
      </div>

      <div class="run-mode-panel__section">
        <div class="run-mode-panel__section-title">{{ t('chat.planMode.label') }}</div>
        <div
          class="run-mode-panel__plan"
          role="radiogroup"
          :aria-label="t('chat.planMode.label')"
        >
          <button
            v-for="option in planOptions"
            :key="option.value"
            type="button"
            class="run-mode-panel__plan-option"
            :class="{ 'is-active': effectiveCollaborationMode === option.value }"
            :disabled="option.disabled"
            role="radio"
            :aria-checked="effectiveCollaborationMode === option.value ? 'true' : 'false'"
            @click="selectPlan(option.value)"
          >
            <span class="run-mode-panel__plan-label">{{ option.label }}</span>
            <Icon
              v-if="effectiveCollaborationMode === option.value"
              name="check"
              :size="14"
            />
          </button>
        </div>
        <ChatComposerPlanMode
          v-if="effectiveCollaborationMode === 'plan'"
          :available="planModeAvailable === true"
          :mode="effectiveCollaborationMode"
          :busy="planModeBusy === true"
          :disabled="planModeDisabled === true"
          :applies-next-turn="planModeAppliesNextTurn === true"
          @set-mode="requestChange({ collaborationMode: $event })"
        />
      </div>

      <div class="run-mode-panel__section">
        <div class="run-mode-panel__section-title">{{ t('chat.composer.approvalBypass') }}</div>
        <!-- P2-3：会话级提权开关。真实语义在 Rust 网关 / core::guard::elevated：
             开启后高危工具不再弹确认卡，但放行仍会发 `elevated_skip` 审计事件。
             这里只发出意图，持久化与同步由 ChatView → useChatElevatedMode 完成。
             打开它属于提权，同样先经过上面的确认。 -->
        <button
          type="button"
          class="run-mode-panel__approval-toggle"
          :class="{ 'is-on': approvalBypassOn }"
          role="switch"
          :aria-checked="approvalBypassOn ? 'true' : 'false'"
          @click="requestChange({ approvalBypass: !approvalBypassOn })"
        >
          <span>{{ t('chat.composer.approvalBypass') }}</span>
          <span class="run-mode-panel__approval-state">{{ approvalBypassOn ? t('chat.composer.approvalBypassOn') : t('chat.composer.approvalBypassOff') }}</span>
        </button>
        <p class="run-mode-panel__hint">{{ t('chat.composer.approvalBypassDesc') }}</p>
      </div>

      <div class="run-mode-panel__section">
        <div class="run-mode-panel__section-title">{{ t('chat.composer.modelRouting') }}</div>
        <ChatComposerModelRouting
          inline
          :model-routing-mode="modelRoutingMode"
          :busy="modelRoutingSettingsBusy"
          @close="close"
          @set-model-routing-mode="emit('setModelRoutingMode', $event)"
        />
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ChatComposerRunMode from '@/components/chat/ChatComposerRunMode.vue'
import ChatComposerModelRouting from '@/components/chat/ChatComposerModelRouting.vue'
import ChatComposerPlanMode from '@/components/chat/ChatComposerPlanMode.vue'
import {
  changesForTier,
  isElevatingChange,
  permissionTier,
  type PermissionTier,
} from '@/composables/chat/permissionTier'
import type { SandboxRunMode, SandboxSetupState } from '@/types/sandbox'
import type { ModelRoutingMode } from '@/types/modelRouting'
import type { CollaborationMode } from '@/types/plans'

const { t } = useI18n()

const open = defineModel<boolean>('open', { default: false })

const props = defineProps<{
  runMode: SandboxRunMode
  allowedRunModes: SandboxRunMode[]
  safeSetupAvailable?: boolean
  /** 沙箱 setup 真实状态：未 ready 时 chip 显示「安全·待安装」。 */
  safeSetupState?: SandboxSetupState | null
  runModeLocked: boolean
  runModeLockMessage: string
  collaborationMode?: CollaborationMode
  planModeAvailable?: boolean
  planModeBusy?: boolean
  planModeDisabled?: boolean
  planModeAppliesNextTurn?: boolean
  modelRoutingMode: ModelRoutingMode
  modelRoutingSettingsBusy: boolean
  /** P2-3：当前会话是否已开启审批旁路（bypass/full）。 */
  approvalBypass?: boolean
  /** 模型路由「NEW」角标（首次打开前展示）。 */
  showNewBadge?: boolean
}>()

const emit = defineEmits<{
  setRunMode: [mode: SandboxRunMode]
  setCollaborationMode: [mode: CollaborationMode]
  setModelRoutingMode: [mode: ModelRoutingMode]
  setApprovalBypass: [enabled: boolean]
}>()

const effectiveCollaborationMode = computed<CollaborationMode>(
  () => props.collaborationMode || 'default',
)
const approvalBypassOn = computed(() => props.approvalBypass === true)

const allowedRunModes = computed<SandboxRunMode[]>(() => {
  const allowed = props.allowedRunModes.filter(mode => mode === 'safe' || mode === 'full')
  return allowed.length > 0 ? allowed : ['safe', 'full']
})

const currentTier = computed<PermissionTier>(() =>
  permissionTier(props.runMode, effectiveCollaborationMode.value),
)
/** 离开 / 进入计划模式的开关此刻不可用（更新中，或上层禁用）。 */
const planSwitchLocked = computed(() =>
  props.planModeDisabled === true || props.planModeBusy === true,
)

function tierLabel(tier: PermissionTier): string {
  switch (tier) {
    case 'readonly': return t('chat.permissionTier.readonly')
    case 'workspace': return t('chat.permissionTier.workspace')
    case 'full': return t('chat.permissionTier.full')
  }
}

function tierDescription(tier: PermissionTier): string {
  switch (tier) {
    case 'readonly': return t('chat.planMode.readOnly')
    case 'workspace': return t('chat.composer.runModeSafeDesc')
    case 'full': return t('chat.composer.runModeFullDesc')
  }
}

const tierOptions = computed(() => {
  type Option = {
    value: PermissionTier
    label: string
    description: string
    disabled: boolean
    disabledReason: string
  }
  const options: Option[] = []
  // 只读档靠计划模式实现。部署不支持计划模式时这一档根本选不了，那就不要摆一个
  // 点不动的选项（禁用必须有可见原因，而这里没有一句现成的解释）。
  if (props.planModeAvailable === true) {
    options.push({
      value: 'readonly',
      label: tierLabel('readonly'),
      description: tierDescription('readonly'),
      disabled: planSwitchLocked.value,
      disabledReason: props.planModeBusy === true ? t('chat.planMode.updating') : '',
    })
  }
  const writable: Array<{ tier: PermissionTier; mode: SandboxRunMode }> = [
    { tier: 'workspace', mode: 'safe' },
    { tier: 'full', mode: 'full' },
  ]
  for (const { tier, mode } of writable) {
    const allowed = allowedRunModes.value.includes(mode)
    const stuckInPlan = effectiveCollaborationMode.value === 'plan' && planSwitchLocked.value
    const disabledReason = props.runModeLocked
      ? (props.runModeLockMessage || t('chat.composer.runModeLocked'))
      : !allowed
        ? t('chat.composer.runModePolicyBlocked')
        : props.planModeBusy === true ? t('chat.planMode.updating') : ''
    options.push({
      value: tier,
      label: tierLabel(tier),
      description: tierDescription(tier),
      disabled: !allowed || props.runModeLocked || stuckInPlan,
      disabledReason,
    })
  }
  return options
})

/** 一次待发的改动：只列要动的开关，没列的保持原样。 */
interface PanelChange {
  runMode?: SandboxRunMode
  collaborationMode?: CollaborationMode
  approvalBypass?: boolean
}

interface PendingElevation {
  change: PanelChange
  title: string
  description: string
}

const pending = ref<PendingElevation | null>(null)

function applyChange(change: PanelChange) {
  if (
    change.collaborationMode !== undefined
    && change.collaborationMode !== effectiveCollaborationMode.value
  ) {
    emit('setCollaborationMode', change.collaborationMode)
  }
  if (change.runMode !== undefined && change.runMode !== props.runMode) {
    emit('setRunMode', change.runMode)
  }
  if (change.approvalBypass !== undefined && change.approvalBypass !== approvalBypassOn.value) {
    emit('setApprovalBypass', change.approvalBypass)
  }
}

function requestChange(change: PanelChange) {
  const before = {
    runMode: props.runMode,
    collaborationMode: effectiveCollaborationMode.value,
    approvalBypass: approvalBypassOn.value,
  }
  const after = {
    runMode: change.runMode ?? before.runMode,
    collaborationMode: change.collaborationMode ?? before.collaborationMode,
    approvalBypass: change.approvalBypass ?? before.approvalBypass,
  }
  if (isElevatingChange(before, after)) {
    const tier = permissionTier(after.runMode, after.collaborationMode)
    const onlyTurnsOffApprovals = tier === currentTier.value
    pending.value = onlyTurnsOffApprovals
      ? {
          change,
          title: `${t('chat.composer.approvalBypass')} · ${t('chat.composer.approvalBypassOn')}`,
          description: t('chat.composer.approvalBypassDesc'),
        }
      : {
          change,
          title: t('chat.permissionTier.elevateTitle', { tier: tierLabel(tier) }),
          description: tierDescription(tier),
        }
    return
  }
  applyChange(change)
  close()
}

function confirmElevation() {
  const current = pending.value
  if (!current) return
  pending.value = null
  applyChange(current.change)
  close()
}

function cancelElevation() {
  pending.value = null
}

function selectTier(tier: PermissionTier) {
  const option = tierOptions.value.find(item => item.value === tier)
  if (!option || option.disabled) return
  if (tier === currentTier.value) {
    close()
    return
  }
  requestChange(changesForTier(props.runMode, effectiveCollaborationMode.value, tier))
}

function selectPlan(mode: CollaborationMode) {
  if (props.planModeDisabled || props.planModeBusy) return
  if (mode === 'plan' && !props.planModeAvailable) return
  requestChange({ collaborationMode: mode })
}

const routingShort = computed(() => {
  const map: Record<ModelRoutingMode, string> = {
    off: 'off',
    squilla_router: 'squilla',
    llm_ensemble: 'ensemble',
    bloom_ensemble: 'bloom',
    omni_agent: 'omni',
  }
  return t(`chat.composer.modeShort.${map[props.modelRoutingMode]}`)
})
/**
 * 芯片摘要「<权限档位> · 路由关」：第一段是推导出的权限档位（只读 / 沙箱内可写 /
 * 完全访问），开着审批旁路时在后面补一枚「免确认」，最后一段是模型路由。
 * 运行权限与协作模式合成一档之后，三个独立维度里只剩两段，读起来不再连写。
 */
const summaryLabel = computed(() => [
  tierLabel(currentTier.value),
  ...(approvalBypassOn.value ? [t('chat.permissionTier.bypassShort')] : []),
  routingShort.value,
].join(' · '))

const planOptions = computed(() => [
  {
    value: 'default' as CollaborationMode,
    label: t('chat.composer.modeShort.default'),
    disabled: props.planModeDisabled || props.planModeBusy,
  },
  {
    value: 'plan' as CollaborationMode,
    label: t('chat.composer.modeShort.plan'),
    disabled: props.planModeDisabled || props.planModeBusy || !props.planModeAvailable,
  },
])

function toggleOpen() {
  open.value = !open.value
}

/** 关闭按钮：用户明确要关面板，有待确认的提权也一并丢弃。 */
function closeNow() {
  pending.value = null
  open.value = false
}

function close() {
  // Esc 先取消待确认的提权，再按一次才关面板：一次按键不该同时丢掉确认与面板。
  if (pending.value) {
    pending.value = null
    return
  }
  open.value = false
}

/** 子面板选完会跟着发一次 close：有待确认的提权时面板要留着。 */
function requestClose() {
  if (!pending.value) close()
}

const rootRef = ref<HTMLElement | null>(null)

function eventInsideRoot(event: PointerEvent): boolean {
  const root = rootRef.value
  if (!root) return false
  const path = typeof event.composedPath === 'function' ? event.composedPath() : []
  if (path.includes(root)) return true
  return event.target instanceof Node && root.contains(event.target)
}

function onOutsidePointerDown(event: PointerEvent) {
  if (open.value && !eventInsideRoot(event)) {
    open.value = false
  }
}

watch(open, (isOpen) => {
  if (isOpen) {
    document.addEventListener('pointerdown', onOutsidePointerDown, true)
  } else {
    document.removeEventListener('pointerdown', onOutsidePointerDown, true)
    // 面板已关：待确认的提权不该在下次打开时还挂着。
    pending.value = null
  }
}, { immediate: true })

onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onOutsidePointerDown, true)
})
</script>

<style scoped>
.run-mode-panel {
  position: relative;
  display: inline-flex;
  align-items: center;
  /* Size to the chip's own content. A shrinkable flex item collapsed here to the
     chip's minimum (32px, `.btn--icon`'s square) and clipped the mode summary.
     The neighbouring composer buttons own fixed widths, so nothing else gives. */
  flex: 0 0 auto;
}

.run-mode-panel__chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-height: 34px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font-size: var(--fs-xs);
  font-weight: 650;
  white-space: nowrap;
}

/* Two global rules pin this chip to a 32px square: `.btn--icon` (base.css) and
   the surface-specific `#app .chat .chat-input-panel .btn--icon`
   (apple-modern.css). Its contents — shield glyph + NEW badge + the mode summary
   label — are ~190px wide, so the label used to overflow the circle and print
   across the neighbouring composer button. This is a labelled chip, not an icon
   button, so opt out of both; `!important` is the same escape hatch
   ChatComposer.vue uses against that id-scoped surface rule. */
.run-mode-panel__chip.btn--icon {
  width: auto !important;
  min-width: 0 !important;
  flex: 0 0 auto;
}

.run-mode-panel__chip-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.run-mode-panel__chip:hover:not(:disabled),
.run-mode-panel__chip:focus-visible {
  border-color: var(--border);
  background: var(--bg-hover);
  color: var(--text);
  outline: none;
}

.run-mode-panel__chip:focus-visible {
  box-shadow: var(--focus-ring);
}

.run-mode-panel__chip.is-active {
  border-color: color-mix(in srgb, var(--accent) 30%, var(--border));
  background: color-mix(in srgb, var(--accent) 6%, var(--bg-surface));
  color: var(--text);
}

.run-mode-panel__chip:disabled {
  cursor: not-allowed;
  opacity: var(--state-disabled-opacity);
}

.run-mode-panel__chip-label {
  font-variant-numeric: tabular-nums;
}

.run-mode-panel__new {
  display: inline-flex;
  align-items: center;
  padding: 0 5px;
  height: 16px;
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--accent);
  font-size: var(--fs-2xs);
  font-weight: 800;
  letter-spacing: 0.02em;
  text-transform: uppercase;
}

.run-mode-panel__lock-tip {
  position: absolute;
  /* 【2026-10-29·真机审计 P2-1】这是**提示**，不是常驻标签。
     旧实现只要 `runModeLocked` 为真就无条件渲染一个 `z-index: 50` 的浮层：
     ① 它常驻在工具栏上方，遮挡相邻的「完全·默认」等控件；② 没有
     `pointer-events: none`，于是那块区域的点击被它吃掉（"点了没反应"）；
     ③ 空会话上只要锁定态残留，用户会看到一条说"运行中"的提示而实际没任务在跑。
     改成标准 tooltip 语义：默认不可见且不参与命中测试，只在悬停芯片 / 芯片键盘聚焦 /
     面板展开（`aria-describedby` 指向它）时出现。
     可访问性无回退：芯片在锁定态是 `disabled`（不可聚焦，读屏本就会跳过），同一句文案
     在面板内还有一份 `.run-mode-panel__lock-note`（`role="note"`）可读。 */
  visibility: hidden;
  opacity: 0;
  pointer-events: none;
  /* Pinned into the composer's control band, never over the box the user types
     in. The panel this is anchored to is 0-height (the chip overflows it while
     staying centred on it), so `bottom` is measured down from the chip's vertical
     centre: 17px puts the tip's bottom edge on the chip band, whose top edge sits
     ~5px below the textarea. The run-mode chip is disabled while the session is
     locked, so covering that control row costs nothing, while covering the
     message box would hide the text the user is writing. */
  bottom: 17px;
  left: 0;
  /* `width: max-content` is what makes the message readable: with only
     `max-width`, the absolutely-positioned box shrink-to-fits the 32px-wide
     chip's containing block and collapses to one word per line. The chip is
     icon-only (`.btn--icon` fixes it at 32px), so the tooltip is the only place
     this copy appears. */
  width: max-content;
  max-width: min(340px, calc(100vw - 32px));
  padding: 6px 9px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  box-shadow: var(--shadow-xl);
  color: var(--text);
  font-size: var(--fs-xs);
  line-height: 1.4;
  text-align: left;
  z-index: 50;
}

/* 可见性开关（见上方注释）：悬停芯片、键盘聚焦芯片、或面板展开时显示提示。 */
.run-mode-panel__chip:hover ~ .run-mode-panel__lock-tip,
.run-mode-panel__chip:focus-visible ~ .run-mode-panel__lock-tip,
.run-mode-panel:focus-within .run-mode-panel__lock-tip,
.run-mode-panel:has(> .run-mode-panel__popover) .run-mode-panel__lock-tip {
  visibility: visible;
  opacity: 1;
}

.run-mode-panel__popover {
  position: absolute;
  left: 0;
  bottom: calc(100% + 8px);
  width: min(400px, calc(100vw - 48px));
  padding: 0.75rem;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  box-shadow: var(--shadow-xl);
  z-index: 30;
  display: grid;
  gap: 0.75rem;
  /* 五段内容（权限档位 3 项 + 执行模式 2 项 + PLAN 2 项 + 审批旁路 + 模型路由 5 项）
     实测约 860px：上限放到 900，并给视口留 12rem，窄屏时仍可滚动。 */
  max-height: min(900px, calc(100dvh - 12rem));
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  scrollbar-color: var(--border-strong) transparent;
}

.run-mode-panel__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  font-size: var(--fs-xs);
  font-weight: 700;
  color: var(--text);
}

.run-mode-panel__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: 1px solid transparent;
  border-radius: var(--radius-full);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.run-mode-panel__close:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.run-mode-panel__section {
  display: grid;
  gap: 0.45rem;
}

.run-mode-panel__section-title {
  font-size: var(--fs-2xs);
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-dim);
}

.run-mode-panel__lock-note {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.4;
}

.run-mode-panel__tiers {
  display: grid;
  gap: var(--sp-1);
}

.run-mode-panel__tier {
  display: grid;
  gap: var(--sp-1);
  width: 100%;
  min-height: 58px;
  padding: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}

.run-mode-panel__tier:hover:not(:disabled) {
  background: var(--bg-hover);
}

.run-mode-panel__tier:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
  outline-offset: 2px;
}

.run-mode-panel__tier.is-active {
  border-color: color-mix(in srgb, var(--ok) 55%, var(--border));
  background: color-mix(in srgb, var(--ok) 10%, var(--bg-surface));
}

.run-mode-panel__tier:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

.run-mode-panel__tier:disabled:hover {
  background: transparent;
}

.run-mode-panel__tier-main {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
}

.run-mode-panel__tier-label {
  font-size: var(--fs-xs);
  font-weight: 700;
}

.run-mode-panel__tier-desc {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.35;
  white-space: normal;
}

.run-mode-panel__elevate {
  display: grid;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid color-mix(in srgb, var(--warn) 45%, var(--border));
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--warn) 10%, transparent);
}

.run-mode-panel__elevate-title {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 700;
  line-height: 1.4;
}

.run-mode-panel__elevate-desc {
  margin: 0;
  color: var(--text);
  font-size: var(--fs-xs);
  line-height: 1.4;
}

.run-mode-panel__elevate-note {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.4;
}

.run-mode-panel__elevate-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.run-mode-panel__elevate-confirm,
.run-mode-panel__elevate-cancel {
  min-height: 34px;
  padding: var(--sp-1) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  background: var(--bg-surface);
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 650;
  cursor: pointer;
}

.run-mode-panel__elevate-confirm {
  border-color: color-mix(in srgb, var(--warn) 55%, var(--border));
  color: var(--warn);
}

.run-mode-panel__elevate-confirm:hover,
.run-mode-panel__elevate-cancel:hover {
  background: var(--bg-hover);
}

.run-mode-panel__elevate-confirm:focus-visible,
.run-mode-panel__elevate-cancel:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
  outline-offset: 2px;
}

.run-mode-panel__plan {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 0.375rem;
}

.run-mode-panel__plan-option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-height: 42px;
  padding: 0.5rem 0.625rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}

.run-mode-panel__plan-option:hover:not(:disabled) {
  background: var(--bg-hover);
}

/* P2-3：审批旁路开关（会话级提权）。开启态用 warn 色，和「沙箱/协作/路由」
   的中性选择区分开：它确实会关闭人工确认，必须一眼可见。 */
.run-mode-panel__approval-toggle {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  width: 100%;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: var(--fs-sm);
  text-align: left;
  cursor: pointer;
}

.run-mode-panel__approval-toggle:hover {
  background: var(--bg-hover);
}

.run-mode-panel__approval-toggle:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
  outline-offset: 1px;
}

.run-mode-panel__approval-toggle.is-on {
  border-color: color-mix(in srgb, var(--warn) 45%, var(--border));
  background: color-mix(in srgb, var(--warn) 10%, transparent);
  color: var(--warn);
}

.run-mode-panel__approval-state {
  font-size: var(--fs-xs);
  color: var(--text-muted);
}

.run-mode-panel__approval-toggle.is-on .run-mode-panel__approval-state {
  color: var(--warn);
}

.run-mode-panel__hint {
  margin: var(--sp-1) 0 0;
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--text-muted);
}

.run-mode-panel__plan-option:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
  outline-offset: 2px;
}

.run-mode-panel__plan-option.is-active {
  border-color: color-mix(in srgb, var(--ok) 55%, var(--border));
  background: color-mix(in srgb, var(--ok) 10%, var(--bg-surface));
}

.run-mode-panel__plan-option:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

.run-mode-panel__plan-option:disabled:hover {
  background: transparent;
}

.run-mode-panel__plan-label {
  font-size: var(--fs-xs);
  font-weight: 700;
}

@media (max-width: 640px) {
  .run-mode-panel__popover {
    left: -2.75rem;
    width: calc(100vw - 32px);
  }
}
</style>
