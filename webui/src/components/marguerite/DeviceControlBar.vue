<!--
  DeviceControlBar.vue — Marguerite 设备与系统操控的控制条。
  设计见 docs/design/device-control-2026-11-30.md §6。

  复用 BrowserControlPanel 的同一套语言（顶部控制提示条、控制权交接、
  Mallow 娃娃按控制状态换表情），控制权状态机复用 useAgentControl
  （经 useDeviceControl 扩展），不另起一套。

  诚实边界：
  - 本组件只管理前端本地控制权状态与审批队列；它本身不操控任何
    真实桌面。`backendWired` 为 false（默认）时，“开始控制”禁用并
    明示未接线；接管/停止仍可用（本地安全动作）。
  - 接管与停止是本地同步动作：点下即刻生效，不等待后端；宿主通过
    `control-changed` 事件再去通知后端。
  - “允许一次”只发 `approval-decided` 事件，不在前端把审批写成
    已批准：批准是后端 `approval_decide` 的事实，宿主批准后须调
    `markApprovalGranted`（经 defineExpose 暴露的 device 实例）
    把后端返回的 approvalId 填进来，执行门禁才放行。
  - 危险动作没有审批记录就不得执行：门禁在 `useDeviceControl` 里，
    不在本组件的按钮禁用状态里。
-->
<template>
  <aside
    class="device-bar"
    :data-mode="mode"
    :data-control-state="device.control.state.value"
    :data-backend-wired="backendWired ? 'true' : 'false'"
    :style="cssVars"
    :aria-label="t('deviceControlBar.x1')"
  >
    <!-- 顶部控制提示条：只要不在 idle 就常驻、显眼、可随时接管/停止。 -->
    <div
      v-if="device.control.state.value !== 'idle'"
      class="device-bar__strip"
      data-testid="device-strip"
      role="status"
    >
      <span class="device-bar__strip-dot" aria-hidden="true" />
      <span class="device-bar__strip-text">{{ device.bannerText.value }}</span>
      <span class="device-bar__strip-scope" data-testid="device-strip-scope">
        {{ scopeLabel }}
      </span>
      <button
        v-if="device.control.isAgentControlling.value"
        type="button"
        class="device-bar__strip-takeover"
        data-testid="device-takeover-strip"
        @click="onTakeControl"
      >
{{ t('browserControlPanel.x30') }}
      </button>
      <button
        type="button"
        class="device-bar__strip-stop"
        data-testid="device-stop-strip"
        @click="onStop"
      >
{{ t('plugins.toggle.mcpStop') }}
      </button>
    </div>

    <!-- 未接线说明：默认状态，第一眼就要看见。 -->
    <p
      v-if="!backendWired"
      class="device-bar__not-wired"
      data-testid="device-not-wired"
      role="note"
    >
{{ t('deviceControlBar.x2') }}
{{ t('deviceControlBar.x3') }}
    </p>

    <header class="device-bar__header">
      <DollCompanion
        :state="device.dollState.value"
        :mode="mode"
        :size="56"
        data-testid="device-doll"
      />
      <div class="device-bar__header-text">
        <h2 class="device-bar__title">{{ t('deviceControlBar.x4') }}</h2>
        <p class="device-bar__banner" data-testid="device-banner">
          {{ device.bannerText.value }}
        </p>
        <p class="device-bar__scope" data-testid="device-scope">
{{ t('deviceControlBar.x5') }} {{ scopeLabel }}
        </p>
        <p
          v-if="device.currentAction.value"
          class="device-bar__current"
          data-testid="device-current-action"
        >
{{ t('deviceControlBar.x6') }} {{ device.currentAction.value.label }}
        </p>
      </div>
    </header>

    <!-- 控制权交接：所有按钮常驻可见，状态变化即刻可视化。 -->
    <section class="device-bar__controls" :aria-label="t('browserControlPanel.x35')">
      <button
        type="button"
        class="device-bar__btn device-bar__btn--primary"
        data-testid="device-start"
        :disabled="!backendWired || device.control.state.value !== 'idle'"
        :title="backendWired ? t('deviceControlBar.x7') : t('deviceControlBar.x8')"
        @click="onStart"
      >
{{ t('browserControlPanel.x38') }}
      </button>
      <button
        v-if="device.control.state.value === 'running'"
        type="button"
        class="device-bar__btn"
        data-testid="device-pause"
        @click="onPause"
      >
{{ t('workbench.goal.pause') }}
      </button>
      <button
        v-if="device.control.state.value === 'paused'"
        type="button"
        class="device-bar__btn"
        data-testid="device-resume"
        @click="onResume"
      >
{{ t('workbench.goal.resume') }}
      </button>
      <button
        v-if="device.control.isAgentControlling.value"
        type="button"
        class="device-bar__btn device-bar__btn--takeover"
        data-testid="device-takeover"
        @click="onTakeControl"
      >
{{ t('browserControlPanel.x30') }}
      </button>
      <button
        v-if="device.control.state.value === 'user-control'"
        type="button"
        class="device-bar__btn device-bar__btn--primary"
        data-testid="device-hand-back"
        @click="onHandBack"
      >
{{ t('browserControlPanel.x40') }}
      </button>
      <button
        v-if="device.control.state.value !== 'idle'"
        type="button"
        class="device-bar__btn device-bar__btn--danger"
        data-testid="device-stop"
        @click="onStop"
      >
{{ t('browserControlPanel.x41') }}
      </button>
    </section>

    <!-- 审批卡入口：待批请求列表。批准是后端事实，这里只发事件。 -->
    <section class="device-bar__approvals" :aria-label="t('chat.timeline.status.pending')">
      <h3 class="device-bar__section-title">
{{ t('deviceControlBar.x9') }} {{ device.pendingApprovals.value.length }}）
      </h3>
      <ul v-if="device.pendingApprovals.value.length" class="device-bar__approval-list">
        <li
          v-for="req in device.pendingApprovals.value"
          :key="req.id"
          class="device-bar__approval"
          :data-testid="`device-approval-${req.id}`"
        >
          <p class="device-bar__approval-title">
            {{ req.action.label }}（{{ tierLabel(req.tier) }}）
          </p>
          <p class="device-bar__approval-target">{{ t('expertCenter.rerunGoalOnly') }} {{ req.action.target }}</p>
          <p v-if="req.action.detail" class="device-bar__approval-detail">
            {{ req.action.detail }}
          </p>
          <div class="device-bar__approval-actions">
            <button
              type="button"
              class="device-bar__btn device-bar__btn--primary"
              :data-testid="`device-approve-${req.id}`"
              @click="onApprove(req.id)"
            >
{{ t('chat.approval.allowOnce') }}
            </button>
            <button
              type="button"
              class="device-bar__btn device-bar__btn--danger"
              :data-testid="`device-deny-${req.id}`"
              @click="onDeny(req.id)"
            >
{{ t('evolve.recordRejected') }}
            </button>
          </div>
        </li>
      </ul>
      <p v-else class="device-bar__approvals-empty">
{{ t('deviceControlBar.x10') }}
      </p>
    </section>
  </aside>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { CSSProperties } from 'vue'
import DollCompanion from './DollCompanion.vue'
import { modeCssVars } from './tokens'
import type { ModeId } from './tokens'
import { tierLabel, useDeviceControl } from '../../composables/useDeviceControl'

export interface DeviceControlBarProps {
  mode?: ModeId
  /**
   * 真实设备控制后端是否已接线。默认 false：未接线时开始控制禁用并
   * 明示原因；接管/停止仍可用（本地安全动作）。
   */
  backendWired?: boolean
  /** 应用 allowlist（应用名或路径片段），透传给执行门禁。 */
  allowedTargets?: string[]
  /** 控制范围文案，如“当前项目 · 微信开发者工具”。 */
  scopeLabel?: string
}

const props = withDefaults(defineProps<DeviceControlBarProps>(), {
  mode: 'home',
  backendWired: false,
  allowedTargets: () => [],
  scopeLabel: '未指定项目',
})

const { t } = useI18n()

const emit = defineEmits<{
  /** 每次控制权变化：宿主借此通知后端；后端失败不影响本地状态。 */
  (e: 'control-changed', payload: { state: string; event: string }): void
  /** 用户在审批卡上点了允许/拒绝：宿主据此调 approval_decide；
   *  批准后宿主须调 device.markApprovalGranted 填入后端 approvalId。 */
  (e: 'approval-decided', payload: { requestId: string; approved: boolean }): void
  /** 用户点了停止：宿主借此调 device_action_stop（后端紧急停止）。 */
  (e: 'stop-device-action'): void
}>()

const device = useDeviceControl({
  backendWired: props.backendWired,
  allowedTargets: props.allowedTargets,
  onChange: (entry) => {
    emit('control-changed', { state: entry.to, event: entry.event })
  },
})

const cssVars = computed<CSSProperties>(() => modeCssVars(props.mode) as CSSProperties)

function onStart(): void {
  if (!props.backendWired || device.control.state.value !== 'idle') return
  // 控制会话本身就是“当前任务”：传 taskId 使交还时能回到 running
  // （无任务时交还会回到 idle，见 useAgentControl 的 hand-back 规则）。
  device.control.start('device-session')
}

function onPause(): void {
  device.control.pause()
}

function onResume(): void {
  device.control.resume()
}

function onTakeControl(): void {
  device.control.takeControl()
}

function onHandBack(): void {
  device.control.handBack()
}

function onStop(): void {
  device.stopAll()
  emit('stop-device-action')
}

function onApprove(requestId: string): void {
  emit('approval-decided', { requestId, approved: true })
}

function onDeny(requestId: string): void {
  device.markApprovalDenied(requestId)
  emit('approval-decided', { requestId, approved: false })
}

/** 宿主用它把后端批准的 approvalId 填进审批请求（批准是后端事实）。 */
defineExpose({ device })
</script>

<style scoped>
.device-bar {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  padding: var(--sp-4);
  background: var(--mode-surface);
  color: var(--mode-ink);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-md);
  font-family: var(--font-body);
}
.device-bar__strip {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-radius: 999px;
  background: var(--mode-accent-soft);
  border: 1px solid var(--mode-accent);
  font-size: 13px;
}
.device-bar__strip-dot {
  width: 8px;
  height: 8px;
  border-radius: 999px;
  background: var(--mode-accent);
  flex: none;
}
.device-bar__strip-text {
  flex: 1;
  min-width: 0;
}
.device-bar__strip-scope {
  color: var(--mode-muted);
  font-size: 12px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.device-bar__strip-takeover,
.device-bar__strip-stop,
.device-bar__btn {
  cursor: pointer;
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  background: var(--mode-surface-raised);
  color: var(--mode-ink);
  padding: var(--sp-2) var(--sp-4);
  font: inherit;
  font-size: 13px;
}
.device-bar__btn--primary {
  background: var(--mode-accent);
  color: var(--mode-bg);
  border-color: transparent;
}
.device-bar__btn--takeover {
  border-color: var(--mode-accent);
}
.device-bar__btn--danger {
  border-color: var(--mode-error);
  color: var(--mode-error);
}
.device-bar__btn:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.device-bar__not-wired {
  margin: 0;
  padding: var(--sp-3) var(--sp-3);
  border-radius: var(--radius-sm);
  border: 1px dashed var(--mode-border);
  color: var(--mode-muted);
  font-size: 13px;
  line-height: 1.5;
}
.device-bar__header {
  display: flex;
  gap: var(--sp-3);
  align-items: center;
}
.device-bar__title {
  margin: 0;
  font-size: 16px;
}
.device-bar__banner,
.device-bar__scope,
.device-bar__current {
  margin: var(--sp-1) 0 0;
  color: var(--mode-muted);
  font-size: 13px;
}
.device-bar__controls,
.device-bar__approval-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.device-bar__section-title {
  margin: 0 0 var(--sp-2);
  font-size: 13px;
  color: var(--mode-muted);
}
.device-bar__approval-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.device-bar__approval {
  border: 1px solid var(--mode-error);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  background: var(--mode-bg);
}
.device-bar__approval-title {
  margin: 0;
  font-weight: 600;
  font-size: 14px;
}
.device-bar__approval-target,
.device-bar__approval-detail {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  color: var(--mode-muted);
}
.device-bar__approval-actions {
  margin-top: var(--sp-3);
}
.device-bar__approvals-empty {
  color: var(--mode-muted);
  font-size: 13px;
  margin: 0;
}
</style>
