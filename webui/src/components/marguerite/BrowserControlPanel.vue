<!--
  BrowserControlPanel.vue — Marguerite 浏览器控制模式的代理侧栏。
  借鉴 Muse 截图的通用交互模式（右侧代理面板、任务卡片、控制权交接、
  顶部控制提示条），不复制 Muse 的图片、字体、代码、文案与商标。
  Mallow 是 Marguerite 自己的原创角色（DollCompanion.vue）。

  诚实边界（见设计稿 §1.5）：
  - 本面板只管理前端本地控制权状态机（useAgentControl）；它本身不
    控制任何真实浏览器。`backendWired` 为 false（默认）时，“开始控制”
    与“打开标签页”按钮禁用并明示未接线；面板绝不显示“已控制浏览器”
    之外的任何真实控制断言。
  - 接管与停止是本地同步动作：点下即刻生效，不等待后端；宿主通过
    `control-changed` 事件再去通知后端，后端失败不影响本地已接管的状态。
  - 任务卡片的状态只来自 props；没有后端结果的任务一律是 `not-wired`，
    不写成进行中或已完成。
-->
<template>
  <aside
    class="agent-panel"
    :data-mode="mode"
    :data-control-state="control.state.value"
    :data-backend-wired="backendWired ? 'true' : 'false'"
    :style="cssVars"
    :aria-label="t('browserControlPanel.x29')"
  >
    <!-- 顶部控制提示条：只要不在 idle 就常驻、显眼、可随时接管/停止。
         对应截图 1 顶部“已开始调试此浏览器”提示条的通用模式。 -->
    <div
      v-if="control.state.value !== 'idle'"
      class="agent-panel__strip"
      data-testid="control-strip"
      role="status"
    >
      <span class="agent-panel__strip-dot" aria-hidden="true" />
      <span class="agent-panel__strip-text">{{ control.bannerText.value }}</span>
      <button
        v-if="control.isAgentControlling.value"
        type="button"
        class="agent-panel__strip-takeover"
        data-testid="control-takeover-strip"
        @click="onTakeControl"
      >
{{ t('browserControlPanel.x30') }}
      </button>
      <button
        type="button"
        class="agent-panel__strip-stop"
        data-testid="control-stop-strip"
        @click="onStop"
      >
{{ t('plugins.toggle.mcpStop') }}
      </button>
    </div>

    <!-- 未接线说明：默认状态，第一眼就要看见。 -->
    <p
      v-if="!backendWired"
      class="agent-panel__not-wired"
      data-testid="control-not-wired"
      role="note"
    >
{{ t('browserControlPanel.x31') }}
{{ t('browserControlPanel.x32') }}
    </p>

    <header class="agent-panel__header">
      <DollCompanion
        :state="control.dollState.value"
        :mode="mode"
        :size="72"
        data-testid="control-doll"
      />
      <div class="agent-panel__header-text">
        <h2 class="agent-panel__title">{{ t('browserControlPanel.x33') }}</h2>
        <p class="agent-panel__banner" data-testid="control-banner">
          {{ control.bannerText.value }}
        </p>
        <p v-if="activeTask" class="agent-panel__task-line" data-testid="control-active-task">
{{ t('browserControlPanel.x34') }} {{ activeTask.title }}
        </p>
      </div>
    </header>

    <!-- 控制权交接：所有按钮常驻可见，状态变化即刻可视化。 -->
    <section class="agent-panel__controls" :aria-label="t('browserControlPanel.x35')">
      <button
        type="button"
        class="agent-panel__btn agent-panel__btn--primary"
        data-testid="control-start"
        :disabled="!backendWired || control.state.value !== 'idle'"
        :title="backendWired ? t('browserControlPanel.x36') : t('browserControlPanel.x37')"
        @click="onStart"
      >
{{ t('browserControlPanel.x38') }}
      </button>
      <button
        v-if="control.state.value === 'running'"
        type="button"
        class="agent-panel__btn"
        data-testid="control-pause"
        @click="onPause"
      >
{{ t('workbench.goal.pause') }}
      </button>
      <button
        v-if="control.state.value === 'paused'"
        type="button"
        class="agent-panel__btn"
        data-testid="control-resume"
        @click="onResume"
      >
{{ t('workbench.goal.resume') }}
      </button>
      <button
        v-if="control.isAgentControlling.value"
        type="button"
        class="agent-panel__btn agent-panel__btn--takeover"
        data-testid="control-takeover"
        @click="onTakeControl"
      >
{{ t('browserControlPanel.x39') }}
      </button>
      <button
        v-if="control.state.value === 'user-control'"
        type="button"
        class="agent-panel__btn agent-panel__btn--primary"
        data-testid="control-hand-back"
        @click="onHandBack"
      >
{{ t('browserControlPanel.x40') }}
      </button>
      <button
        v-if="control.state.value !== 'idle'"
        type="button"
        class="agent-panel__btn agent-panel__btn--danger"
        data-testid="control-stop"
        @click="onStop"
      >
{{ t('browserControlPanel.x41') }}
      </button>
    </section>

    <!-- 任务卡片：对应截图 1 右侧的任务卡片（标题 + 状态 + 打开标签页）。 -->
    <section class="agent-panel__tasks" :aria-label="t('review.picker.label')">
      <h3 class="agent-panel__section-title">{{ t('review.picker.label') }}</h3>
      <ul v-if="tasks.length" class="agent-panel__task-list">
        <li
          v-for="task in tasks"
          :key="task.id"
          class="agent-panel__task"
          :class="{ 'is-active': task.id === control.activeTaskId.value }"
          :data-testid="`control-task-${task.id}`"
          :data-task-status="task.status"
        >
          <div class="agent-panel__task-head">
            <span class="agent-panel__task-title">{{ task.title }}</span>
            <span
              class="agent-panel__task-status"
              :data-testid="`control-task-status-${task.id}`"
            >
              {{ taskStatusLabel(task.status) }}
            </span>
          </div>
          <p v-if="task.detail" class="agent-panel__task-detail">{{ task.detail }}</p>
          <div
            v-if="typeof task.progress === 'number'"
            class="agent-panel__task-progress"
            role="progressbar"
            :aria-valuenow="task.progress"
            aria-valuemin="0"
            aria-valuemax="100"
          >
            <span :style="{ width: `${task.progress}%` }" />
          </div>
          <button
            type="button"
            class="agent-panel__task-open"
            :data-testid="`control-open-tab-${task.id}`"
            :disabled="!backendWired"
            :title="backendWired ? t('browserControlPanel.x42') : t('browserControlPanel.x43')"
            @click="onOpenTab(task.id)"
          >
{{ t('browserControlPanel.x44') }}
          </button>
        </li>
      </ul>
      <p v-else class="agent-panel__tasks-empty">{{ t('browserControlPanel.x45') }}</p>
    </section>
  </aside>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { CSSProperties } from 'vue'
import DollCompanion from './DollCompanion.vue'
import { modeCssVars } from './tokens'
import type { ModeId } from './tokens'
import { taskStatusLabel, useAgentControl } from '../../composables/useAgentControl'
import type { AgentTaskItem } from '../../composables/useAgentControl'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

export interface BrowserControlPanelProps {
  mode?: ModeId
  tasks?: AgentTaskItem[]
  /**
   * 真实浏览器控制后端是否已接线。默认 false：未接线时开始控制与
   * 打开标签页禁用并明示原因；接管/停止仍可用（本地安全动作）。
   */
  backendWired?: boolean
}

const props = withDefaults(defineProps<BrowserControlPanelProps>(), {
  mode: 'home',
  tasks: () => [],
  backendWired: false,
})

const emit = defineEmits<{
  /** 每次控制权变化：宿主借此通知后端；后端失败不影响本地状态。 */
  (e: 'control-changed', payload: { state: string; event: string; taskId: string | null }): void
  (e: 'open-tab', taskId: string): void
}>()

const control = useAgentControl({
  onChange: (entry) => {
    emit('control-changed', {
      state: entry.to,
      event: entry.event,
      taskId: control.activeTaskId.value,
    })
  },
})

const cssVars = computed<CSSProperties>(() => modeCssVars(props.mode) as CSSProperties)

const activeTask = computed(
  () =>
    props.tasks.find((t) => t.id === control.activeTaskId.value) ??
    props.tasks.find((t) => t.status === 'running') ??
    null,
)

function onStart(): void {
  if (!props.backendWired || control.state.value !== 'idle') return
  const first = props.tasks.find((t) => t.status === 'queued' || t.status === 'running')
  control.start(first?.id)
}

function onPause(): void {
  control.pause()
}

function onResume(): void {
  control.resume()
}

function onTakeControl(): void {
  control.takeControl()
}

function onHandBack(): void {
  control.handBack()
}

function onStop(): void {
  control.stop()
}

function onOpenTab(taskId: string): void {
  if (!props.backendWired) return
  emit('open-tab', taskId)
}
</script>

<style scoped>
.agent-panel {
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
.agent-panel__strip {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-radius: 999px;
  background: var(--mode-accent-soft);
  border: 1px solid var(--mode-accent);
  font-size: 13px;
}
.agent-panel__strip-dot {
  width: 8px;
  height: 8px;
  border-radius: 999px;
  background: var(--mode-accent);
  flex: none;
}
.agent-panel__strip-text {
  flex: 1;
  min-width: 0;
}
.agent-panel__strip-takeover,
.agent-panel__strip-stop,
.agent-panel__btn,
.agent-panel__task-open {
  cursor: pointer;
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  background: var(--mode-surface-raised);
  color: var(--mode-ink);
  padding: var(--sp-2) var(--sp-4);
  font: inherit;
  font-size: 13px;
}
.agent-panel__btn--primary {
  background: var(--mode-accent);
  color: var(--mode-bg);
  border-color: transparent;
}
.agent-panel__btn--takeover {
  border-color: var(--mode-accent);
}
.agent-panel__btn--danger {
  border-color: var(--mode-error);
  color: var(--mode-error);
}
.agent-panel__btn:disabled,
.agent-panel__task-open:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.agent-panel__not-wired {
  margin: 0;
  padding: var(--sp-3) var(--sp-3);
  border-radius: var(--radius-sm);
  border: 1px dashed var(--mode-border);
  color: var(--mode-muted);
  font-size: 13px;
  line-height: 1.5;
}
.agent-panel__header {
  display: flex;
  gap: var(--sp-3);
  align-items: center;
}
.agent-panel__title {
  margin: 0;
  font-size: 16px;
}
.agent-panel__banner {
  margin: var(--sp-1) 0 0;
  color: var(--mode-muted);
  font-size: 13px;
}
.agent-panel__task-line {
  margin: var(--sp-1) 0 0;
  font-size: 13px;
}
.agent-panel__controls {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.agent-panel__section-title {
  margin: 0 0 var(--sp-2);
  font-size: 13px;
  color: var(--mode-muted);
}
.agent-panel__task-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.agent-panel__task {
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
  background: var(--mode-bg);
}
.agent-panel__task.is-active {
  border-color: var(--mode-accent);
}
.agent-panel__task-head {
  display: flex;
  justify-content: space-between;
  gap: var(--sp-2);
}
.agent-panel__task-title {
  font-weight: 600;
  font-size: 14px;
}
.agent-panel__task-status {
  font-size: 12px;
  color: var(--mode-muted);
  white-space: nowrap;
}
.agent-panel__task-detail {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
  color: var(--mode-muted);
}
.agent-panel__task-progress {
  height: 4px;
  border-radius: 999px;
  background: var(--mode-border);
  margin-top: var(--sp-2);
  overflow: hidden;
}
.agent-panel__task-progress span {
  display: block;
  height: 100%;
  background: var(--mode-accent);
}
.agent-panel__task-open {
  margin-top: var(--sp-3);
}
.agent-panel__tasks-empty {
  color: var(--mode-muted);
  font-size: 13px;
  margin: 0;
}
</style>
