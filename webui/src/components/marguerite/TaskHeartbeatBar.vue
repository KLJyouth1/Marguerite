<!--
  TaskHeartbeatBar.vue — 任务与心跳栏。
  借鉴 Muse 桌面应用右侧上下文栏的通用模式（预定任务列表、Heartbeat
  定时心跳、今日任务列表），不复制 Muse 的图片、字体、代码、文案与商标。

  诚实边界：
  - 心跳与预定任务只是“计划 + 上次运行时间”的展示；本组件不调度、
    不执行任何任务，不声称任务已跑过。`heartbeat.lastRunAt` 为 null
    时写“尚未运行过”，不编造上次运行时间。
  - 心跳节流用 useAgentControl.ts 的 shouldFireHeartbeat：未到间隔时
    “立即运行”按钮禁用并显示距下次心跳的剩余分钟数；到间隔才可点。
  - 今日任务的完成状态只来自 props，组件只负责展示与发出切换事件。
-->
<template>
  <aside
    class="task-bar"
    :data-mode="mode"
    :style="cssVars"
    :aria-label="t('taskHeartbeatBar.x111')"
  >
    <!-- 预定任务：对应截图 2 右侧“2项预定任务”。 -->
    <section class="task-bar__section" :aria-label="t('taskHeartbeatBar.x112')">
      <h3 class="task-bar__title">
{{ t('taskHeartbeatBar.x113') }}
        <span class="task-bar__count" data-testid="heartbeat-scheduled-count">
          {{ scheduledTasks.length }} {{ t('taskHeartbeatBar.x114') }}
        </span>
      </h3>
      <ul v-if="scheduledTasks.length" class="task-bar__list">
        <li
          v-for="task in scheduledTasks"
          :key="task.id"
          class="task-bar__item"
          :data-testid="`heartbeat-scheduled-${task.id}`"
          :data-scheduled-status="task.status"
        >
          <span class="task-bar__item-title">{{ task.title }}</span>
          <span class="task-bar__item-time">{{ formatTime(task.scheduledAt) }}</span>
          <span class="task-bar__item-status">{{ scheduledStatusLabel(task.status) }}</span>
          <button
            type="button"
            class="task-bar__run-now"
            :data-testid="`heartbeat-run-now-${task.id}`"
            :disabled="task.status === 'running'"
            @click="onRunNow(task.id)"
          >
{{ t('cronSkills.list.runNow') }}
          </button>
        </li>
      </ul>
      <p v-else class="task-bar__empty">{{ t('taskHeartbeatBar.x115') }}</p>
    </section>

    <!-- Heartbeat：对应截图 2 右侧“Heartbeat 每 30 分钟”。 -->
    <section class="task-bar__section" aria-label="Heartbeat">
      <h3 class="task-bar__title">Heartbeat</h3>
      <p class="task-bar__heartbeat-line" data-testid="heartbeat-interval">
{{ t('taskHeartbeatBar.x116') }} {{ heartbeat.intervalMinutes }} {{ t('cronSkills.panel.minutes') }}
        <span v-if="!heartbeat.enabled">{{ t('taskHeartbeatBar.x117') }}</span>
      </p>
      <p class="task-bar__heartbeat-line" data-testid="heartbeat-last-run">
        上次运行：{{ heartbeat.lastRunAt ? formatTime(heartbeat.lastRunAt) : t('taskHeartbeatBar.x118') }}
      </p>
      <p class="task-bar__heartbeat-line" data-testid="heartbeat-next-run">
{{ t('taskHeartbeatBar.x119') }} {{ nextRunText }}
      </p>
      <button
        type="button"
        class="task-bar__heartbeat-now"
        data-testid="heartbeat-fire-now"
        :disabled="!heartbeat.enabled || !heartbeatDue"
        :title="heartbeatDue ? t('taskHeartbeatBar.x120') : t('taskHeartbeatBar.x121')"
        @click="onHeartbeatNow"
      >
{{ t('taskHeartbeatBar.x122') }}
      </button>
      <button
        type="button"
        class="task-bar__heartbeat-toggle"
        data-testid="heartbeat-toggle"
        :aria-pressed="heartbeat.enabled"
        @click="onToggleHeartbeat"
      >
        {{ heartbeat.enabled ? t('taskHeartbeatBar.x123') : t('taskHeartbeatBar.x124') }}
      </button>
    </section>

    <!-- 今日任务：对应截图 2 右侧“今天”列表。 -->
    <section class="task-bar__section" :aria-label="t('taskHeartbeatBar.x125')">
      <h3 class="task-bar__title">
{{ t('chat.daySep.today') }}
        <span class="task-bar__count" data-testid="heartbeat-today-count">
          {{ doneToday }} / {{ todayTasks.length }} {{ t('workbench.goal.status.completed') }}
        </span>
      </h3>
      <ul v-if="todayTasks.length" class="task-bar__list">
        <li
          v-for="task in todayTasks"
          :key="task.id"
          class="task-bar__item"
          :class="{ 'is-done': task.done }"
          :data-testid="`heartbeat-today-${task.id}`"
          :data-today-done="task.done ? 'true' : 'false'"
        >
          <button
            type="button"
            class="task-bar__today-toggle"
            :data-testid="`heartbeat-today-toggle-${task.id}`"
            :aria-pressed="task.done"
            :aria-label="task.done ? t('taskHeartbeatBar.markUndone', { title: task.title }) : t('taskHeartbeatBar.markDone', { title: task.title })"
            @click="onToggleToday(task.id)"
          >
            {{ task.done ? '✓' : '○' }}
          </button>
          <span class="task-bar__item-title">{{ task.title }}</span>
          <span v-if="task.detail" class="task-bar__item-detail">{{ task.detail }}</span>
          <span v-if="task.time" class="task-bar__item-time">{{ task.time }}</span>
        </li>
      </ul>
      <p v-else class="task-bar__empty">{{ t('taskHeartbeatBar.x126') }}</p>
    </section>
  </aside>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { CSSProperties } from 'vue'
import { modeCssVars } from './tokens'
import type { ModeId } from './tokens'
import { nextHeartbeatAt, shouldFireHeartbeat } from '../../composables/useAgentControl'
import { scheduledStatusLabel } from './taskHeartbeat'
import type { ScheduledTaskStatus } from './taskHeartbeat'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

export interface ScheduledTask {
  id: string
  title: string
  /** ISO 时间戳。 */
  scheduledAt: string
  status: ScheduledTaskStatus
}

export interface HeartbeatConfig {
  /** 分钟；<= 0 表示未配置心跳。 */
  intervalMinutes: number
  /** ISO 时间戳；null 表示尚未运行过。 */
  lastRunAt: string | null
  enabled: boolean
}

export interface TodayTask {
  id: string
  title: string
  detail?: string
  /** 'HH:MM' 显示用时间。 */
  time?: string
  done: boolean
}

export interface TaskHeartbeatBarProps {
  mode?: ModeId
  scheduledTasks?: ScheduledTask[]
  heartbeat?: HeartbeatConfig
  todayTasks?: TodayTask[]
  /**
   * 当前时间（毫秒时间戳），用于计算心跳是否到期。默认 Date.now()；
   * 测试可注入固定值以确定性断言。
   */
  nowMs?: number | null
}

const props = withDefaults(defineProps<TaskHeartbeatBarProps>(), {
  mode: 'home',
  scheduledTasks: () => [],
  heartbeat: () => ({ intervalMinutes: 30, lastRunAt: null, enabled: true }),
  todayTasks: () => [],
  nowMs: null,
})

const emit = defineEmits<{
  (e: 'run-task-now', taskId: string): void
  (e: 'heartbeat-now'): void
  (e: 'toggle-heartbeat'): void
  (e: 'toggle-today-task', taskId: string): void
}>()

const cssVars = computed<CSSProperties>(() => modeCssVars(props.mode) as CSSProperties)

const now = computed(() => props.nowMs ?? Date.now())

const heartbeatDue = computed(() => {
  const intervalMs = props.heartbeat.intervalMinutes * 60_000
  const last = props.heartbeat.lastRunAt ? Date.parse(props.heartbeat.lastRunAt) : null
  return shouldFireHeartbeat(Number.isNaN(last) ? null : last, now.value, intervalMs)
})

const nextRunText = computed(() => {
  if (!props.heartbeat.enabled) return '已暂停'
  const intervalMs = props.heartbeat.intervalMinutes * 60_000
  if (intervalMs <= 0) return '未配置'
  const last = props.heartbeat.lastRunAt ? Date.parse(props.heartbeat.lastRunAt) : null
  if (last === null || Number.isNaN(last)) return '待首次运行'
  const next = nextHeartbeatAt(last, intervalMs)
  if (next === null) return '未配置'
  const remainingMin = Math.max(0, Math.ceil((next - now.value) / 60_000))
  if (remainingMin === 0) return '即将运行'
  return `${formatTime(new Date(next).toISOString())}（约 ${remainingMin} 分钟后）`
})

const doneToday = computed(() => props.todayTasks.filter((t) => t.done).length)

function formatTime(iso: string): string {
  const ms = Date.parse(iso)
  if (Number.isNaN(ms)) return iso
  const d = new Date(ms)
  const month = d.getMonth() + 1
  const day = d.getDate()
  const hh = String(d.getHours()).padStart(2, '0')
  const mm = String(d.getMinutes()).padStart(2, '0')
  return `${month}月${day}日 ${hh}:${mm}`
}

function onRunNow(taskId: string): void {
  emit('run-task-now', taskId)
}

function onHeartbeatNow(): void {
  if (!heartbeatDue.value) return
  emit('heartbeat-now')
}

function onToggleHeartbeat(): void {
  emit('toggle-heartbeat')
}

function onToggleToday(taskId: string): void {
  emit('toggle-today-task', taskId)
}
</script>

<style scoped>
.task-bar {
  display: flex;
  flex-direction: column;
  gap: 20px;
  padding: var(--sp-4);
  background: var(--mode-surface);
  color: var(--mode-ink);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-md);
  font-family: var(--font-body);
}
.task-bar__title {
  margin: 0 0 var(--sp-3);
  font-size: 14px;
}
.task-bar__count {
  color: var(--mode-muted);
  font-weight: 400;
  font-size: 12px;
  margin-left: var(--sp-1);
}
.task-bar__list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.task-bar__item {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-3);
  align-items: baseline;
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-sm);
  padding: var(--sp-3) var(--sp-3);
  background: var(--mode-bg);
  font-size: 13px;
}
.task-bar__item.is-done .task-bar__item-title {
  text-decoration: line-through;
  color: var(--mode-muted);
}
.task-bar__item-title {
  font-weight: 600;
}
.task-bar__item-time,
.task-bar__item-status,
.task-bar__item-detail {
  color: var(--mode-muted);
  font-size: 12px;
}
.task-bar__item-detail {
  width: 100%;
}
.task-bar__run-now,
.task-bar__heartbeat-now,
.task-bar__heartbeat-toggle,
.task-bar__today-toggle {
  cursor: pointer;
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  background: var(--mode-surface-raised);
  color: var(--mode-ink);
  padding: var(--sp-1) var(--sp-3);
  font: inherit;
  font-size: 12px;
}
.task-bar__run-now:disabled,
.task-bar__heartbeat-now:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.task-bar__today-toggle {
  padding: 2px 8px;
}
.task-bar__heartbeat-line {
  margin: 0 0 var(--sp-2);
  font-size: 13px;
  color: var(--mode-muted);
}
.task-bar__heartbeat-now {
  margin-right: var(--sp-2);
}
.task-bar__empty {
  color: var(--mode-muted);
  font-size: 13px;
  margin: 0;
}
</style>
