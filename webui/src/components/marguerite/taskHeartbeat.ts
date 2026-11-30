/**
 * taskHeartbeat.ts — TaskHeartbeatBar.vue 的纯逻辑。
 * 单独成模块的原因：`<script setup>` 里不能有 ES 模块值导出。
 */
export type ScheduledTaskStatus =
  | 'scheduled'
  | 'running'
  | 'done'
  | 'missed'
  | 'cancelled'

export function scheduledStatusLabel(status: ScheduledTaskStatus): string {
  switch (status) {
    case 'scheduled':
      return '已预定'
    case 'running':
      return '进行中'
    case 'done':
      return '已完成'
    case 'missed':
      return '已错过'
    case 'cancelled':
      return '已取消'
  }
}
