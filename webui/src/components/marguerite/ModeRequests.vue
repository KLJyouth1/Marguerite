<!-- ModeRequests.vue — 请求台账面板（四模式共用的唯一状态出口的第三级披露）。
     它被放进每个模式骨架的**不同区域**（Video 右轨 / Coding 左轨 / Office 页脚 / Home 花圃区），
     所以面板位置本身也是骨架差异的一部分；内容与状态仍归宿主 ModesView 单一持有，
     切换模式既不丢也不分叉。 -->
<template>
  <section
    v-if="open"
    id="modes-task-list"
    class="modes__tasks"
    data-testid="mode-task-list"
    :aria-label="t('modesView.x74')"
  >
    <h2 class="modes__tasks-title">{{ t('modesView.x75') }}</h2>
    <ul v-if="requests.length" class="modes__tasks-list">
      <li v-for="req in requests" :key="req.id" class="modes__task" data-testid="mode-task">
        <span class="modes__task-dot" aria-hidden="true" />
        <span class="modes__task-label">{{ req.label }}</span>
        <span class="modes__task-state">{{ t('modesView.x76') }}</span>
      </li>
    </ul>
    <p v-else class="modes__tasks-empty">{{ t('modesView.x77') }}</p>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

defineProps<{
  /** 已发出的请求（只读展示；写入方是宿主）。 */
  requests: ReadonlyArray<{ id: string; label: string; at: string }>
  /** 第三级披露开关：点状态行展开/收起。 */
  open: boolean
}>()
</script>

<style scoped>
.modes__tasks {
  padding: var(--sp-3) var(--sp-4);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-lg);
  background: var(--mode-surface);
}
.modes__tasks-title {
  margin: 0 0 var(--sp-2);
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--mode-muted);
}
.modes__tasks-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.modes__task {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
}
.modes__task-dot {
  width: 7px;
  height: 7px;
  flex-shrink: 0;
  border-radius: var(--radius-pill);
  background: var(--mode-accent);
}
.modes__task-state {
  margin-left: auto;
  color: var(--mode-muted);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.modes__tasks-empty {
  margin: 0;
  color: var(--mode-muted);
  font-size: var(--fs-xs);
}
</style>
