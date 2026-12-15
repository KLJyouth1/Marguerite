<!-- VideoShell.vue — 视频模式主区骨架（Task 1.3.1 · 舞台优先，两栏）。
     栏数 2：stage（镜头节点画布，首屏主对象）+ rail（右侧分镜轨）；
     主操作位置：actions —— 舞台**下方**的通栏动作条（区别于 Coding 的顶部命令条）。
     骨架只负责布局：内容与事件全部由宿主（ModesView）通过具名插槽提供，
     这样 KeepAlive 缓存的是整个骨架子树，子工作区组件的内部状态随模式切换保留。 -->
<template>
  <section
    class="mode-shell mode-shell--video"
    data-testid="shell-video"
    data-skeleton="stage-rail"
    data-columns="2"
    data-primary-action="below-main"
    data-primary-region="actions"
    data-main-object="stage"
  >
    <div class="mode-shell__stage" data-region="stage">
      <slot name="stage" />
    </div>
    <aside class="mode-shell__rail" data-region="rail">
      <slot name="rail" />
    </aside>
    <div class="mode-shell__actions" data-region="actions">
      <slot name="actions" />
    </div>
  </section>
</template>

<script setup lang="ts">
// 布局骨架：无状态、无事件；区域顺序即 DOM 顺序，隐藏文字与强调色后仍可判定骨架。
</script>

<style scoped>
.mode-shell--video {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 280px;
  grid-template-areas:
    'stage rail'
    'actions actions';
  gap: var(--sp-4);
  min-height: 420px;
}
.mode-shell__stage {
  grid-area: stage;
  min-width: 0;
}
.mode-shell__rail {
  grid-area: rail;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  border-left: 1px dashed var(--mode-border);
  background: var(--mode-surface);
  border-radius: var(--radius-md);
  font-size: var(--fs-xs);
}
.mode-shell__actions {
  grid-area: actions;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
@media (max-width: 1100px) {
  .mode-shell--video {
    grid-template-columns: minmax(0, 1fr);
    grid-template-areas:
      'stage'
      'rail'
      'actions';
  }
  .mode-shell__rail {
    border-left: none;
    border-top: 1px dashed var(--mode-border);
  }
}
</style>
