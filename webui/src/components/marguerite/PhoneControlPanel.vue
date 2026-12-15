<!--
  PhoneControlPanel.vue — Marguerite App 端设备操控的权限通道界面（草稿）。
  设计见 docs/design/device-control-2026-11-30.md §7。

  本面板是**设计 + 界面草稿**，不写任何绕过系统权限的代码：
  - 每项能力写清：需要哪项系统权限、用来做什么、当前状态；
  - 状态只来自 props（宿主经平台 API 实读后传入），面板不自报；
  - “去系统设置开启”只发 `open-system-settings` 事件，由宿主调系统
    设置页；面板本身不改任何权限；
  - P3（系统权限模型之外：后台静默操控他人 App、读其他 App 私有数据、
    代输密码、绕过权限弹窗）明确写“Marguerite 不做这个”，不画
    “即将支持”的假入口；
  - 控制权状态机复用 useDeviceControl（与桌面端同一套
    idle/running/paused/user-control，接管/停止本地同步）；
    `backendWired` 默认 false，未接线时开始控制禁用。
-->
<template>
  <section
    class="phone-panel"
    :data-mode="mode"
    :data-control-state="device.control.state.value"
    :data-backend-wired="backendWired ? 'true' : 'false'"
    :style="cssVars"
    :aria-label="t('phoneControlPanel.x91')"
  >
    <div
      v-if="device.control.state.value !== 'idle'"
      class="phone-panel__strip"
      data-testid="phone-strip"
      role="status"
    >
      <span class="phone-panel__strip-dot" aria-hidden="true" />
      <span class="phone-panel__strip-text">{{ device.bannerText.value }}</span>
      <button
        v-if="device.control.isAgentControlling.value"
        type="button"
        class="phone-panel__strip-takeover"
        data-testid="phone-takeover-strip"
        @click="onTakeControl"
      >
{{ t('phoneControlPanel.x92') }}
      </button>
      <button
        type="button"
        class="phone-panel__strip-stop"
        data-testid="phone-stop-strip"
        @click="onStop"
      >
{{ t('plugins.toggle.mcpStop') }}
      </button>
    </div>

    <p
      v-if="!backendWired"
      class="phone-panel__not-wired"
      data-testid="phone-not-wired"
      role="note"
    >
{{ t('phoneControlPanel.x93') }}
{{ t('phoneControlPanel.x94') }}
    </p>

    <header class="phone-panel__header">
      <DollCompanion
        :state="device.dollState.value"
        :mode="mode"
        :size="56"
        data-testid="phone-doll"
      />
      <div class="phone-panel__header-text">
        <h2 class="phone-panel__title">{{ t('phoneControlPanel.x95') }}</h2>
        <p class="phone-panel__banner" data-testid="phone-banner">
          {{ device.bannerText.value }}
        </p>
      </div>
    </header>

    <section class="phone-panel__controls" :aria-label="t('phoneControlPanel.x96')">
      <button
        type="button"
        class="phone-panel__btn phone-panel__btn--primary"
        data-testid="phone-start"
        :disabled="!backendWired || device.control.state.value !== 'idle'"
        :title="backendWired ? t('phoneControlPanel.x97') : t('phoneControlPanel.x98')"
        @click="onStart"
      >
{{ t('phoneControlPanel.x99') }}
      </button>
      <button
        v-if="device.control.isAgentControlling.value"
        type="button"
        class="phone-panel__btn phone-panel__btn--takeover"
        data-testid="phone-takeover"
        @click="onTakeControl"
      >
{{ t('phoneControlPanel.x100') }}
      </button>
      <button
        v-if="device.control.state.value === 'user-control'"
        type="button"
        class="phone-panel__btn phone-panel__btn--primary"
        data-testid="phone-hand-back"
        @click="onHandBack"
      >
{{ t('phoneControlPanel.x101') }}
      </button>
      <button
        v-if="device.control.state.value !== 'idle'"
        type="button"
        class="phone-panel__btn phone-panel__btn--danger"
        data-testid="phone-stop"
        @click="onStop"
      >
{{ t('phoneControlPanel.x102') }}
      </button>
    </section>

    <!-- 权限通道：每项能力一行，分级 P0–P3（见设计稿 §7）。 -->
    <section class="phone-panel__capabilities" :aria-label="t('phoneControlPanel.x103')">
      <h3 class="phone-panel__section-title">{{ t('phoneControlPanel.x104') }}</h3>
      <ul v-if="capabilities.length" class="phone-panel__cap-list">
        <li
          v-for="cap in capabilities"
          :key="cap.id"
          class="phone-panel__cap"
          :data-testid="`phone-cap-${cap.id}`"
          :data-level="cap.level"
          :data-status="cap.status"
        >
          <div class="phone-panel__cap-head">
            <span class="phone-panel__cap-name">{{ cap.name }}</span>
            <span class="phone-panel__cap-status" :data-testid="`phone-cap-status-${cap.id}`">
              {{ capabilityStatusLabel(cap.status) }}
            </span>
          </div>
          <p class="phone-panel__cap-meta">
            {{ phoneLevelLabel(cap.level) }} {{ t('phoneControlPanel.x105') }} {{ cap.permission }}
          </p>
          <p class="phone-panel__cap-desc">{{ cap.description }}</p>
          <p v-if="cap.level === 'P3'" class="phone-panel__cap-refusal">
{{ t('phoneControlPanel.x106') }} {{ cap.description }}
          </p>
          <button
            v-if="cap.level !== 'P3' && cap.status === 'not-granted'"
            type="button"
            class="phone-panel__btn"
            :data-testid="`phone-cap-grant-${cap.id}`"
            @click="emit('open-system-settings', cap.id)"
          >
{{ t('phoneControlPanel.x107') }}
          </button>
          <p v-if="cap.status === 'granted'" class="phone-panel__cap-note">
{{ t('phoneControlPanel.x108') }}
          </p>
          <p v-if="cap.status === 'not-available'" class="phone-panel__cap-note">
{{ t('phoneControlPanel.x109') }}
          </p>
        </li>
      </ul>
      <p v-else class="phone-panel__cap-empty">
{{ t('phoneControlPanel.x110') }}
      </p>
    </section>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { CSSProperties } from 'vue'
import DollCompanion from './DollCompanion.vue'
import { modeCssVars } from './tokens'
import type { ModeId } from './tokens'
import { capabilityStatusLabel, phoneLevelLabel } from './phoneControl'
import type { PhoneCapability } from './phoneControl'
import { useDeviceControl } from '../../composables/useDeviceControl'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

export type { PhoneCapability, PhoneCapabilityStatus, PhonePermissionLevel } from './phoneControl'

export interface PhoneControlPanelProps {
  mode?: ModeId
  backendWired?: boolean
  capabilities?: PhoneCapability[]
}

const props = withDefaults(defineProps<PhoneControlPanelProps>(), {
  mode: 'home',
  backendWired: false,
  capabilities: () => [],
})

const emit = defineEmits<{
  (e: 'control-changed', payload: { state: string; event: string }): void
  /** 用户点了“去系统设置开启”：由宿主调系统设置页，面板不改权限。 */
  (e: 'open-system-settings', capabilityId: string): void
}>()

const device = useDeviceControl({
  backendWired: props.backendWired,
  onChange: (entry) => {
    emit('control-changed', { state: entry.to, event: entry.event })
  },
})

const cssVars = computed<CSSProperties>(() => modeCssVars(props.mode) as CSSProperties)

function onStart(): void {
  if (!props.backendWired || device.control.state.value !== 'idle') return
  // 控制会话本身就是“当前任务”：传 taskId 使交还时能回到 running。
  device.control.start('phone-session')
}

function onTakeControl(): void {
  device.control.takeControl()
}

function onHandBack(): void {
  device.control.handBack()
}

function onStop(): void {
  device.stopAll()
}

defineExpose({ device })
</script>

<style scoped>
.phone-panel {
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
.phone-panel__strip {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-radius: 999px;
  background: var(--mode-accent-soft);
  border: 1px solid var(--mode-accent);
  font-size: 13px;
}
.phone-panel__strip-dot {
  width: 8px;
  height: 8px;
  border-radius: 999px;
  background: var(--mode-accent);
  flex: none;
}
.phone-panel__strip-text {
  flex: 1;
  min-width: 0;
}
.phone-panel__strip-takeover,
.phone-panel__strip-stop,
.phone-panel__btn {
  cursor: pointer;
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  background: var(--mode-surface-raised);
  color: var(--mode-ink);
  padding: var(--sp-2) var(--sp-4);
  font: inherit;
  font-size: 13px;
}
.phone-panel__btn--primary {
  background: var(--mode-accent);
  color: var(--mode-bg);
  border-color: transparent;
}
.phone-panel__btn--takeover {
  border-color: var(--mode-accent);
}
.phone-panel__btn--danger {
  border-color: var(--mode-error);
  color: var(--mode-error);
}
.phone-panel__btn:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.phone-panel__not-wired {
  margin: 0;
  padding: var(--sp-3) var(--sp-3);
  border-radius: var(--radius-sm);
  border: 1px dashed var(--mode-border);
  color: var(--mode-muted);
  font-size: 13px;
  line-height: 1.5;
}
.phone-panel__header {
  display: flex;
  gap: var(--sp-3);
  align-items: center;
}
.phone-panel__title {
  margin: 0;
  font-size: 16px;
}
.phone-panel__banner {
  margin: var(--sp-1) 0 0;
  color: var(--mode-muted);
  font-size: 13px;
}
.phone-panel__controls {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.phone-panel__section-title {
  margin: 0 0 var(--sp-2);
  font-size: 13px;
  color: var(--mode-muted);
}
.phone-panel__cap-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.phone-panel__cap {
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  background: var(--mode-bg);
}
.phone-panel__cap[data-level='P3'] {
  border-style: dashed;
}
.phone-panel__cap-head {
  display: flex;
  justify-content: space-between;
  gap: var(--sp-2);
}
.phone-panel__cap-name {
  font-weight: 600;
  font-size: 14px;
}
.phone-panel__cap-status {
  font-size: 12px;
  color: var(--mode-muted);
  white-space: nowrap;
}
.phone-panel__cap-meta,
.phone-panel__cap-desc,
.phone-panel__cap-note {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  color: var(--mode-muted);
}
.phone-panel__cap-refusal {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  color: var(--mode-error);
}
.phone-panel__cap .phone-panel__btn {
  margin-top: var(--sp-3);
}
.phone-panel__cap-empty {
  color: var(--mode-muted);
  font-size: 13px;
  margin: 0;
}
</style>
