<!-- OfficeShell.vue — 办公模式主区骨架（Task 1.3.1 · 单栏文档页）。
     栏数 1：居中的文档页；主操作位置：pagehead —— **页内**页眉右侧（区别于 Video 的
     舞台下方通栏与 Coding 的顶部通栏）；首屏主对象：document（文档页）。
     文档页是文档级表面：行宽取 --vb-measure、发丝线取 --vb-hairline
     （brand/spec/visual-baseline.json 登记的令牌，不自造数值）。 -->
<template>
  <section
    class="mode-shell mode-shell--office"
    data-testid="shell-office"
    data-skeleton="page"
    data-columns="1"
    data-primary-action="in-page-head"
    data-primary-region="pagehead"
    data-main-object="document"
  >
    <div class="mode-shell__page" data-region="page">
      <header class="mode-shell__pagehead" data-region="pagehead">
        <slot name="pagehead" />
      </header>
      <div class="mode-shell__document" data-region="document">
        <slot name="document" />
      </div>
    </div>
    <div class="mode-shell__foot" data-region="foot">
      <slot name="foot" />
    </div>
  </section>
</template>

<script setup lang="ts">
// 布局骨架：无状态、无事件；区域顺序即 DOM 顺序。
</script>

<style scoped>
.mode-shell--office {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  grid-template-areas:
    'page'
    'foot';
  gap: var(--sp-3);
  min-height: 420px;
}
.mode-shell__page {
  grid-area: page;
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  width: 100%;
  max-width: var(--vb-measure);
  margin-inline: auto;
  padding: var(--sp-4);
  border: 1px solid var(--vb-hairline);
  border-radius: var(--radius-none);
  background: var(--mode-surface);
}
.mode-shell__pagehead {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: var(--sp-2);
  padding-bottom: var(--vb-space-para-after);
  border-bottom: 1px solid var(--vb-hairline);
  font-size: var(--fs-xs);
}
.mode-shell__document {
  min-width: 0;
}
.mode-shell__foot {
  grid-area: foot;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-top: var(--sp-2);
  border-top: 1px solid var(--mode-border);
  color: var(--mode-muted);
  font-size: var(--fs-xs);
}
</style>
