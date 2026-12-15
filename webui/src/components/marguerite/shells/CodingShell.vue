<!-- CodingShell.vue — 编程模式主区骨架（Task 1.3.1 · 三栏工程台）。
     栏数 3：queue（左请求轨）+ main（中编辑区，首屏主对象）+ panel（右运行面板）；
     主操作位置：command —— **顶部**通栏命令条（区别于 Video 的舞台下方动作条）。
     骨架只负责布局：内容与事件由宿主（ModesView）通过具名插槽提供。 -->
<template>
  <section
    class="mode-shell mode-shell--coding"
    data-testid="shell-coding"
    data-skeleton="command-queue-main-panel"
    data-columns="3"
    data-primary-action="above-main"
    data-primary-region="command"
    data-main-object="main"
  >
    <div class="mode-shell__command" data-region="command">
      <slot name="command" />
    </div>
    <aside class="mode-shell__queue" data-region="queue">
      <slot name="queue" />
    </aside>
    <div class="mode-shell__main" data-region="main">
      <slot name="main" />
    </div>
    <aside class="mode-shell__panel" data-region="panel">
      <slot name="panel" />
    </aside>
  </section>
</template>

<script setup lang="ts">
// 布局骨架：无状态、无事件；区域顺序即 DOM 顺序。
</script>

<style scoped>
.mode-shell--coding {
  display: grid;
  grid-template-columns: 220px minmax(0, 1fr) 300px;
  grid-template-areas:
    'command command command'
    'queue main panel';
  gap: var(--sp-3);
  min-height: 420px;
  padding: var(--sp-3);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-lg);
  font-family: var(--font-mono);
}
.mode-shell__command {
  grid-area: command;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.mode-shell__queue {
  grid-area: queue;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2);
  border-right: 2px solid var(--mode-border);
  font-size: var(--fs-xs);
}
.mode-shell__main {
  grid-area: main;
  min-width: 0;
}
.mode-shell__panel {
  grid-area: panel;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  border-left: 2px solid var(--mode-border);
  background: var(--mode-surface);
  border-radius: var(--radius-md);
  font-size: var(--fs-xs);
}
@media (max-width: 1100px) {
  .mode-shell--coding {
    grid-template-columns: minmax(0, 1fr);
    grid-template-areas:
      'command'
      'queue'
      'main'
      'panel';
  }
  .mode-shell__queue {
    border-right: none;
    border-bottom: 2px solid var(--mode-border);
  }
  .mode-shell__panel {
    border-left: none;
    border-top: 2px solid var(--mode-border);
  }
}
</style>
