<!--
  停靠区最小真实内容（M1）：把本会话已有的任务流投影成三行一组的可滚动列表。
  不是假数据：数据来自 ChatView 的 `sidebarExecutions`（实时工具事件流）。
  右栏「任务」轴讲编排进度，本停靠区讲命令执行，两者不混用同一份数据。
  三个标签只是同一份事实的不同切面：
    · queue    全部任务 + 状态（后台活动队列）
    · terminal 带命令/工具的条目（原始执行）
    · logs     带 detail/output 的条目（日志尾部）
  完整终端与日志流在后续里程碑接入，这里只保证三态切换时内容不塌。
-->
<template>
  <div class="dock-feed" :data-mode="mode" data-testid="dock-task-feed">
    <p v-if="rows.length === 0" class="dock-feed__empty" data-testid="dock-feed-empty">
      {{ emptyText }}
    </p>
    <ol v-else class="dock-feed__list" data-testid="dock-feed-list">
      <li
        v-for="row in rows"
        :key="row.key"
        class="dock-feed__row"
        :data-status="row.status"
        :data-testid="`dock-feed-row-${row.key}`"
      >
        <i class="dock-feed__dot" :class="`is-${row.status}`" aria-hidden="true" />
        <span class="dock-feed__title" :title="row.title">{{ row.title }}</span>
        <span class="dock-feed__status">{{ copy.dock.feed.status[row.status] }}</span>
        <span v-if="row.duration" class="dock-feed__time">{{ row.duration }}</span>
        <span v-if="row.detail" class="dock-feed__detail">{{ row.detail }}</span>
      </li>
    </ol>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useShellCopy } from '@/composables/shell/shellCopy'
import type { ShellDockTab } from '@/stores/shellLayout'

export interface DockFeedTask {
  title: string
  detail?: string
  status: 'running' | 'done' | 'error' | 'pending'
  duration?: string
  tools?: string[]
  kind?: 'tool' | 'thinking' | 'summary' | 'step'
  input?: string
  output?: string
  id?: string
}

const props = withDefaults(defineProps<{
  tasks?: readonly DockFeedTask[]
  mode?: ShellDockTab
}>(), {
  tasks: () => [],
  mode: 'queue',
})

const copy = useShellCopy()

const MAX_ROWS = 20

interface FeedRow {
  key: string
  title: string
  detail?: string
  status: DockFeedTask['status']
  duration?: string
}

const rows = computed<FeedRow[]>(() => {
  const all = props.tasks.map((task, index) => {
    // 「日志尾部」只认 detail / output；input 属于命令（terminal 切面），
    // 不能因为一条命令没有输出就把它算成一条日志。
    const detail = task.detail || task.output || ''
    return {
      key: task.id || `${task.kind || 'step'}:${task.title || index}`,
      title: task.title || task.tools?.[0] || task.kind || '',
      detail: detail || undefined,
      status: task.status,
      duration: task.duration,
      kind: task.kind,
      hasCommand: Boolean(task.input || task.tools?.length),
    }
  })

  const selected = props.mode === 'terminal'
    ? all.filter(row => row.hasCommand)
    : props.mode === 'logs'
      ? all.filter(row => Boolean(row.detail))
      : all

  return selected.slice(-MAX_ROWS).map(row => ({
    key: row.key,
    title: row.title,
    detail: row.detail,
    status: row.status,
    duration: row.duration,
  }))
})

const emptyText = computed(() => {
  if (props.mode === 'terminal') return copy.value.dock.feed.terminalEmpty
  if (props.mode === 'logs') return copy.value.dock.feed.logsEmpty
  return copy.value.dock.feed.queueEmpty
})
</script>

<style scoped>
.dock-feed {
  min-height: 0;
  overflow: auto;
}

.dock-feed__empty {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
  padding: var(--sp-2) 0;
}

.dock-feed__list {
  display: flex;
  flex-direction: column;
  gap: 1px;
  list-style: none;
  margin: 0;
  padding: 0;
}

.dock-feed__row {
  align-items: baseline;
  border-bottom: 1px solid var(--hairline);
  color: var(--text-muted);
  display: grid;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  grid-template-columns: 8px minmax(0, 1fr) auto auto;
  padding: 4px 2px;
}

.dock-feed__row:last-child {
  border-bottom: 0;
}

.dock-feed__dot {
  align-self: center;
  background: var(--text-dim);
  border-radius: var(--radius-pill);
  height: 6px;
  width: 6px;
}

.dock-feed__dot.is-running {
  background: var(--info);
}

.dock-feed__dot.is-error {
  background: var(--danger);
}

.dock-feed__dot.is-done {
  background: var(--ok);
}

.dock-feed__dot.is-pending {
  background: var(--queued);
}

.dock-feed__title {
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dock-feed__status,
.dock-feed__time {
  color: var(--text-dim);
  white-space: nowrap;
}

.dock-feed__detail {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  grid-column: 2 / -1;
  line-height: 1.5;
  max-height: 3em;
  overflow: hidden;
  white-space: pre-wrap;
}
</style>
