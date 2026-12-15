<!-- HomeShell.vue — 主页模式主区骨架（Task 1.3.1 · 模式卡网格）。
     栏数 0：没有工作区栏，只有一张 2×2 模式卡网格；主操作位置：grid —— 卡片本身；
     首屏主对象：四张模式卡（区别于另外三个模式的工作区主对象）。 -->
<template>
  <section
    class="mode-shell mode-shell--home"
    data-testid="shell-home"
    data-skeleton="card-grid"
    data-columns="0"
    data-grid="2x2"
    data-primary-action="grid"
    data-primary-region="grid"
    data-main-object="grid"
  >
    <div class="mode-shell__intro" data-region="intro">
      <slot name="intro" />
    </div>
    <div class="mode-shell__grid" data-region="grid">
      <slot name="grid" />
    </div>
    <div class="mode-shell__garden" data-region="garden">
      <slot name="garden" />
    </div>
  </section>
</template>

<script setup lang="ts">
// 布局骨架：无状态、无事件；区域顺序即 DOM 顺序。
</script>

<style scoped>
.mode-shell--home {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  grid-template-areas:
    'intro'
    'grid'
    'garden';
  gap: var(--sp-4);
  min-height: 420px;
}
.mode-shell__intro {
  grid-area: intro;
  text-align: center;
  color: var(--mode-muted);
}
.mode-shell__grid {
  grid-area: grid;
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--sp-3);
  align-content: start;
}
.mode-shell__garden {
  grid-area: garden;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
@media (max-width: 1100px) {
  .mode-shell__grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
