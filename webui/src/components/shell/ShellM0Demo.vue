<!--
  组件级演示页（仅用于 M0 验收截图，不接主布局、不注册路由）。
  文案全部来自脚本常量：`check-i18n` 的 CJK-in-template 守卫把模板里的中文当
  未翻译 UI 处理，而演示页不属于 6 locale 的发布面。
-->
<template>
  <div
    class="demo"
    :style="{ gridTemplateColumns: `${plan.leftTrackWidth}px minmax(0, 1fr)` }"
    data-testid="shell-m0-demo"
  >
    <aside class="demo__left" data-testid="demo-left-rail">
      <div class="demo__brand">{{ demo.brand }}</div>
      <p class="demo__note">{{ demo.leftNote(plan) }}</p>
    </aside>

    <div class="demo__column">
      <TopbarStatusBand
        connection="ready"
        model="DeepSeek V4.1 Flash"
        :running-count="2"
        :approval-count="2"
        :container-width="plan.topbarWidth"
      />

      <main class="demo__main">
        <p class="demo__kicker">{{ demo.kicker }}</p>
        <h1 class="demo__title">{{ demo.title }}</h1>
        <p class="demo__lede">{{ demo.lede }}</p>
        <dl class="demo__metrics" data-testid="demo-metrics">
          <div v-for="item in demo.metrics(plan)" :key="item.label" class="demo__metric">
            <dt>{{ item.label }}</dt>
            <dd>{{ item.value }}</dd>
          </div>
        </dl>
      </main>

      <DockHost
        :mode="dockMode"
        :tab="dockTab"
        project="Marguerite"
        branch="master"
        :running-count="2"
        connection="ready"
        :container-width="plan.containerWidth"
        :container-height="plan.containerHeight"
        :topbar-height="plan.topbarHeight"
        :shortcut-hint="demo.shortcutHint"
        @update:mode="dockMode = $event"
        @update:tab="dockTab = $event"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import TopbarStatusBand from './TopbarStatusBand.vue'
import DockHost from './DockHost.vue'
import {
  shellLayoutPlan,
  type ShellDockMode,
  type ShellLayoutPlan,
} from '@/composables/shell/shellLayout'
import type { ShellDockTab } from '@/stores/shellLayout'

const props = withDefaults(defineProps<{
  viewportWidth: number
  viewportHeight: number
  dockMode?: ShellDockMode
}>(), {
  dockMode: 'expanded',
})

const dockMode = ref<ShellDockMode>(props.dockMode)
const dockTab = ref<ShellDockTab>('terminal')

const plan = computed(() => shellLayoutPlan({
  containerWidth: props.viewportWidth,
  containerHeight: props.viewportHeight,
  leftMode: 'expanded',
  leftWidth: 260,
  rightOpen: true,
  rightWidth: 340,
  rightKind: 'inspector',
  dockMode: dockMode.value,
}))

const demo = {
  brand: 'Marguerite',
  kicker: 'SHELL M0 · COMPONENT DEMO',
  title: '四向侧栏 · 顶栏状态带与底栏停靠区',
  lede: '纯组件挂载：不接 ChatView / App.vue。阈值由 shellLayout 推导（不是常数 924）。',
  shortcutHint: 'Ctrl+J 展开/收起',
  leftNote: (value: ShellLayoutPlan) => `左栏占位 · ${value.leftTrackWidth}px`,
  metrics: (value: ShellLayoutPlan) => [
    { label: '容器', value: `${value.containerWidth} × ${value.containerHeight}` },
    {
      label: '顶栏容器',
      value: `${value.topbarWidth} → ${value.topbarTier} / ${value.topbarHeight}px`,
    },
    { label: '主列', value: `${value.mainWidth}px` },
    {
      label: '右栏计划',
      value: `${value.rightPlacement} · ${value.rightPanelWidth}px · 门槛 ${value.splitThreshold}`,
    },
    { label: '底栏', value: `${value.dockHeight}px · 主内容 ${value.contentHeight}px` },
    { label: '内容最小高', value: `${value.contentMinHeight}px` },
  ],
}
</script>

<style scoped>
.demo {
  background: var(--bg);
  color: var(--text);
  display: grid;
  height: 100vh;
  inset: 0;
  margin: 0;
  position: fixed;
  width: 100vw;
}

.demo__left {
  background: var(--bg-surface);
  border-right: 1px solid var(--border);
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
  overflow: hidden;
  padding: var(--sp-4) var(--sp-3);
}

.demo__brand {
  font-family: var(--font-display, var(--font-sans));
  font-size: var(--fs-sm);
  font-weight: 600;
}

.demo__note {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
}

.demo__column {
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}

.demo__main {
  background: var(--bg);
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-6) var(--sp-5);
}

.demo__kicker {
  color: var(--accent);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xs);
  letter-spacing: 0.08em;
  margin: 0 0 var(--sp-2);
  text-transform: uppercase;
}

.demo__title {
  font-family: var(--font-display, var(--font-sans));
  font-size: var(--fs-xl);
  font-weight: 600;
  line-height: 1.2;
  margin: 0 0 var(--sp-2);
}

.demo__lede {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  line-height: 1.6;
  margin: 0 0 var(--sp-5);
  max-width: 60ch;
}

.demo__metrics {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
  margin: 0;
}

.demo__metric {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-3);
}

.demo__metric dt {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  letter-spacing: 0.06em;
  text-transform: uppercase;
}

.demo__metric dd {
  color: var(--text);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-sm);
  margin: 0;
}
</style>
