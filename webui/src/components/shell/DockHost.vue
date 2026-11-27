<!--
  底栏 / 停靠区外壳（M0）。
  三态：hidden 0px / compact 32px / expanded 200px（高度不足时压缩或拒绝）。
  高度与「主内容最小高度」的约束全部由 `shellDockPlan()` 计算，组件只把结果写成
  内联 height —— 不用 CSS min-height 硬压内容区。
  内容槽（终端 / 日志 / 队列）留空给后续里程碑，M0 只做外壳、标签与状态。
-->
<template>
  <footer
    class="dock-host"
    :class="[
      `dock-host--${layout.effectiveMode}`,
      {
        'is-expanded': expanded,
        'is-compressed': layout.compressed,
        'is-refused': layout.refused,
        'is-narrow': containerWidth < NARROW_HINT_MAX_WIDTH,
      },
    ]"
    :data-mode="layout.effectiveMode"
    :data-dock-height="layout.height"
    :data-refused="layout.refused ? 'true' : 'false'"
    :data-compressed="layout.compressed ? 'true' : 'false'"
    :aria-hidden="hidden ? 'true' : undefined"
    :inert="hidden ? true : undefined"
    :style="{ height: `${layout.height}px` }"
    data-testid="dock-host"
  >
    <div class="dock-host__head">
      <button
        type="button"
        class="dock-host__toggle"
        :aria-label="expanded ? copy.dock.collapse : copy.dock.expand"
        :aria-expanded="expanded"
        :aria-controls="BODY_ID"
        :aria-keyshortcuts="ariaKeyshortcuts"
        v-tip="{ text: shortcutHintText, placement: 'top' }"
        data-testid="dock-toggle"
        @click="toggle"
      >
        <Icon
          name="chevronDown"
          :size="14"
          class="dock-host__chevron"
          :class="{ 'is-expanded': expanded }"
          aria-hidden="true"
        />
      </button>

      <div class="dock-host__meta">
        <span v-if="project" class="dock-host__item" data-testid="dock-project">
          <Icon name="folder" :size="12" aria-hidden="true" />
          <span class="dock-host__label">{{ project }}</span>
        </span>
        <span v-if="branch" class="dock-host__item dock-host__branch" data-testid="dock-branch">
          <Icon name="gitBranch" :size="12" aria-hidden="true" />
          <span class="dock-host__label">{{ branch }}</span>
        </span>
        <span v-if="running > 0" class="dock-host__item" data-testid="dock-running">
          <i class="dock-host__dot is-ready" aria-hidden="true" />
          {{ runningLabel }}
        </span>
        <span v-if="connection" class="dock-host__item" data-testid="dock-connection">
          <i class="dock-host__dot" :class="`is-${connection}`" aria-hidden="true" />
          <span class="dock-host__label">{{ copy.status.connection[connection] }}</span>
        </span>
        <!-- 空态也要可读：没有运行中任务时给「未开始」，而不是让状态区一片空白。
             这里只做外壳呈现；真实任务事件仍由会话侧接线。 -->
        <span
          v-if="running === 0"
          class="dock-host__item dock-host__idle"
          :title="copy.dock.idleHint"
          data-testid="dock-idle"
        >
          <i class="dock-host__dot is-idle" aria-hidden="true" />
          <span class="dock-host__label">{{ copy.dock.idle }}</span>
        </span>
      </div>

      <div v-if="expanded" v-roving-tabs class="dock-host__tabs" role="tablist" :aria-label="copy.dock.tabsLabel">
        <button
          v-for="item in DOCK_TABS"
          :key="item"
          type="button"
          role="tab"
          class="dock-host__tab"
          :class="{ 'is-active': item === tab }"
          :aria-selected="item === tab"
          :aria-controls="BODY_ID"
          :data-testid="`dock-tab-${item}`"
          @click.stop="emit('update:tab', item)"
        >
          <Icon :name="TAB_ICONS[item]" :size="12" aria-hidden="true" />
          {{ copy.dock[item] }}
        </button>
      </div>

      <span class="dock-host__spacer" />

      <!-- 上拉大面板入口：与 Ctrl+Shift+J 同一动作；面板本体由 ChatView 的
           BottomSheetHost 承载，底栏只负责“从 32px 锚点向上拉”的可见入口。 -->
      <button
        v-if="!hidden"
        type="button"
        class="dock-host__pull-up"
        :aria-label="copy.sheet.bottomOpen"
        :aria-expanded="pullUpOpen ? 'true' : 'false'"
        aria-controls="shell-bottom-sheet"
        :aria-keyshortcuts="pullUpAriaKeyshortcuts"
        v-tip="{ text: pullUpHintText, placement: 'top' }"
        data-testid="dock-pullup"
        @click.stop="emit('open-pull-up')"
      >
        <Icon name="arrowUp" :size="13" aria-hidden="true" />
      </button>

      <span
        v-if="layout.refused"
        class="dock-host__notice is-warning"
        role="status"
        data-testid="dock-refused"
      >{{ copy.dock.refused }}</span>
      <span
        v-else-if="layout.compressed"
        class="dock-host__notice"
        role="status"
        data-testid="dock-compressed"
      >{{ copy.dock.compressed }}</span>
      <span v-else-if="!expanded" class="dock-host__hint" data-testid="dock-hint">
        {{ shortcutHintText }}
      </span>

      <button
        v-if="!hidden"
        type="button"
        class="dock-host__close"
        :aria-label="copy.dock.close"
        v-tip="{ text: copy.dock.close, placement: 'top' }"
        data-testid="dock-close"
        @click.stop="close"
      >
        <Icon name="x" :size="12" aria-hidden="true" />
      </button>
    </div>

    <div
      v-if="expanded"
      :id="BODY_ID"
      class="dock-host__body"
      role="tabpanel"
      :aria-label="activeTabLabel"
      data-testid="dock-body"
    >
      <slot>
        <p class="dock-host__placeholder">{{ copy.dock.contentSlot }}</p>
      </slot>
    </div>
  </footer>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { vRovingTabs } from '@/directives/rovingTabs'
import Icon from '@/components/Icon.vue'
import { vTip } from '@/directives/tip'
import {
  shellDockPlan,
  type ShellDockMode,
} from '@/composables/shell/shellLayout'
import type { ShellDockTab } from '@/stores/shellLayout'
import {
  fillCopy,
  useShellCopy,
  type ShellConnectionState,
} from '@/composables/shell/shellCopy'

const props = withDefaults(defineProps<{
  /** 调用方请求的三态；实际生效态由 shellDockPlan 决定（可能被拒绝/压缩）。 */
  mode?: ShellDockMode
  tab?: ShellDockTab
  containerWidth: number
  containerHeight: number
  /** 顶栏实际高度（由 shellLayout 的档位得出），默认 compact 48。 */
  topbarHeight?: number
  /** 展开目标高度（规格固定 200；保留可调入口给测试）。 */
  expandedHeight?: number
  /** 可见快捷键提示；默认用词表里的 Ctrl+J 文案。 */
  shortcutHint?: string
  /** 实际快捷键的 ARIA 表示，默认 Control+J。 */
  ariaKeyshortcuts?: string
  /** 上拉面板是否已打开（用于 aria-expanded）。 */
  pullUpOpen?: boolean
  /** 上拉快捷键的可见提示；默认用词表里的 Ctrl+Shift+J。 */
  pullUpShortcutHint?: string
  /** 上拉快捷键的 ARIA 表示，默认 Control+Shift+J。 */
  pullUpAriaKeyshortcuts?: string
  project?: string
  branch?: string
  runningCount?: number
  connection?: ShellConnectionState | null
}>(), {
  mode: 'compact',
  tab: 'terminal',
  topbarHeight: 48,
  expandedHeight: 200,
  ariaKeyshortcuts: 'Control+J',
  pullUpOpen: false,
  pullUpAriaKeyshortcuts: 'Control+Shift+J',
  runningCount: 0,
  connection: null,
})

const emit = defineEmits<{
  'update:mode': [mode: ShellDockMode]
  'update:tab': [tab: ShellDockTab]
  'open-pull-up': []
}>()

const BODY_ID = 'dock-host-body'
/** 低于该宽度时头部只保留状态与关闭，不再显示快捷键提示（避免与关闭按钮互压）。 */
const NARROW_HINT_MAX_WIDTH = 720
const DOCK_TABS: readonly ShellDockTab[] = ['terminal', 'logs', 'queue']
const TAB_ICONS = {
  terminal: 'terminal',
  logs: 'logs',
  queue: 'listChecks',
} as const

const copy = useShellCopy()

const layout = computed(() => shellDockPlan({
  containerWidth: props.containerWidth,
  containerHeight: props.containerHeight,
  topbarHeight: props.topbarHeight,
  mode: props.mode,
  expandedHeight: props.expandedHeight,
}))

const expanded = computed(() => layout.value.effectiveMode === 'expanded')
const hidden = computed(() => layout.value.effectiveMode === 'hidden')
const running = computed(() =>
  Number.isFinite(props.runningCount) ? Math.max(0, Math.trunc(props.runningCount)) : 0)
const runningLabel = computed(() => fillCopy(copy.value.status.running, { count: running.value }))
const shortcutHintText = computed(() => props.shortcutHint || copy.value.dock.shortcutHint)
const pullUpHintText = computed(() => props.pullUpShortcutHint || copy.value.sheet.bottomShortcut)
const activeTabLabel = computed(() => copy.value.dock[props.tab])

function toggle() {
  if (hidden.value) {
    emit('update:mode', 'compact')
    return
  }
  // 展开被高度保护拒绝时，点击回到 compact（窗口变高后再次点开即可重试）。
  if (layout.value.refused) {
    emit('update:mode', 'compact')
    return
  }
  emit('update:mode', expanded.value ? 'compact' : 'expanded')
}

function close() {
  emit('update:mode', 'hidden')
}
</script>

<style scoped>
/* 根高度完全来自 shellDockPlan 的内联值；这里不写 min-height / max-height。
   头部固定 32px 是规格值，与内容区最小高度无关。 */
.dock-host {
  background: var(--bg-surface);
  border-top: 1px solid var(--border);
  box-sizing: border-box;
  color: var(--text-dim);
  display: flex;
  flex-direction: column;
  /* 底栏是外壳级停靠层：任何浮层（composer / 右槽）意外溢出时，底栏压在其上，
     而不是被压在下面看不见。层级走 A3 token，不写裸数值。 */
  position: relative;
  z-index: var(--layer-aux);
  flex: 0 0 auto;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
  width: 100%;
}

/* hidden 态高度是 0；border-box 下 1px 边框仍会占一行，悬浮 composer 的
   bottom 与它相抵时形成 1px 重叠（2026-11-02 实测）。收起时连边界线一起收。 */
.dock-host--hidden {
  border-top-width: 0;
}

.dock-host__head {
  align-items: center;
  background: color-mix(in srgb, var(--bg-surface-2) 60%, var(--bg-surface));
  display: flex;
  flex: 0 0 var(--dock-head-height, 32px);
  gap: var(--sp-2);
  height: var(--dock-head-height, 32px);
  min-height: var(--dock-head-height, 32px);
  overflow: hidden;
  padding: 0 var(--sp-2);
}

.dock-host__toggle,
.dock-host__pull-up,
.dock-host__close {
  align-items: center;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-grid;
  /* 28px 点击目标下限（2026-11-02 外壳回归）。 */
  height: 28px;
  place-items: center;
  width: 28px;
}

.dock-host__toggle:hover,
.dock-host__pull-up:hover,
.dock-host__close:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.dock-host__toggle:focus-visible,
.dock-host__pull-up:focus-visible,
.dock-host__close:focus-visible,
.dock-host__tab:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.dock-host__pull-up[aria-expanded="true"] {
  background: var(--bg-elevated);
  color: var(--accent);
}

.dock-host__pull-up {
  flex: 0 0 auto;
}

.dock-host__chevron {
  transform: rotate(0deg);
}

.dock-host__chevron.is-expanded {
  transform: rotate(180deg);
}

.dock-host__meta {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  min-width: 0;
  overflow: hidden;
}

.dock-host__item {
  align-items: center;
  color: var(--text-dim);
  display: inline-flex;
  gap: 4px;
  min-width: 0;
  white-space: nowrap;
}

.dock-host__label {
  overflow: hidden;
  text-overflow: ellipsis;
}

.dock-host__branch {
  color: var(--text-muted);
}

.dock-host__dot {
  background: var(--text-dim);
  border-radius: var(--radius-pill);
  flex: 0 0 auto;
  height: 5px;
  width: 5px;
}

.dock-host__dot.is-ready {
  background: var(--ok);
}

.dock-host__dot.is-connecting,
.dock-host__dot.is-not_ready {
  background: var(--warn);
}

.dock-host__dot.is-disconnected {
  background: var(--danger);
}

.dock-host__dot.is-preview_only {
  background: var(--accent);
}

.dock-host__tabs {
  align-items: center;
  display: flex;
  gap: 2px;
  min-width: 0;
}

.dock-host__tab {
  align-items: center;
  background: transparent;
  border: 0;
  border-radius: var(--radius-xs);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: 4px;
  min-height: 28px;
  padding: 0 8px;
  white-space: nowrap;
}

.dock-host__tab:hover {
  background: var(--bg-hover);
  color: var(--text-muted);
}

.dock-host__tab.is-active {
  background: var(--bg-elevated);
  color: var(--text);
}

.dock-host__spacer {
  flex: 1 1 auto;
  min-width: var(--sp-1);
}

.dock-host__hint,
.dock-host__notice {
  font-size: var(--fs-xs);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 窄容器：快捷键提示让位给状态与关闭按钮，避免文字互压与被裁切。 */
.dock-host.is-narrow .dock-host__hint {
  display: none;
}

.dock-host__idle {
  color: var(--text-muted);
}

.dock-host__dot.is-idle {
  background: var(--text-dim);
}

.dock-host__notice {
  color: var(--warn);
}

.dock-host__close {
  flex: 0 0 auto;
}

.dock-host__body {
  border-top: 1px solid var(--hairline);
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-2) var(--sp-3);
}

.dock-host__placeholder {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
}
</style>
