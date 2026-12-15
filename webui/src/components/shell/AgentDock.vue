<!--
  跨工作台常驻智能体坞（Agent Dock）。

  为什么不是第四个对话实现：`SideChatPanel` + `useSideChatSession` 已经解决了
  独立会话键、WS 帧过滤、审批与失败重试；这里只负责「在哪个工作台出现」和
  「展开/收起」，不复制任何 chat.send 逻辑。

  显示范围由 App.vue 决定：
  · `/chat` 已有主输入框 → 不挂；
  · `/studio` 已有悬浮 Copilot → 不挂；
  · Work / Code 及其他工作页 → 挂这里。
-->
<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import SideChatPanel from '@/components/chat/SideChatPanel.vue'

const props = withDefaults(defineProps<{
  /** 当前主会话键；Work/Code 没有 ?session= 时为空，由侧聊天落到默认 agent。 */
  mainSessionKey?: string
  /** 测试注入点：默认渲染真实的 SideChatPanel。 */
  panelComponent?: Component
}>(), {
  mainSessionKey: '',
  panelComponent: () => SideChatPanel,
})

const { t } = useI18n()

const STORAGE_KEY = 'marguerite.agent-dock.open.v1'

function readOpen(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === '1'
  } catch (error) {
    console.warn('[AgentDock] 读取本地状态失败，按关闭处理', error)
    return false
  }
}

const open = ref(readOpen())

watch(open, value => {
  try {
    localStorage.setItem(STORAGE_KEY, value ? '1' : '0')
  } catch (error) {
    /* 隐私模式 / 配额：本次会话内仍然可用，不阻断交互。 */
    console.warn('[AgentDock] 持久化开关失败，本次会话内仍可正常使用', error)
  }
})

const panelId = 'agent-dock-panel'
const title = computed(() => t('shell.agentDock.title'))

function toggle() {
  open.value = !open.value
}

function close() {
  open.value = false
}

/** Esc 收回面板；输入法组字中的 Esc 不算。 */
function onKeydown(event: KeyboardEvent) {
  if (!open.value || event.key !== 'Escape' || event.isComposing) return
  event.stopPropagation()
  close()
}

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <div class="agent-dock" data-testid="agent-dock">
    <section
      v-if="open"
      :id="panelId"
      class="agent-dock__panel"
      role="dialog"
      :aria-label="title"
      data-testid="agent-dock-panel"
    >
      <header class="agent-dock__head">
        <span class="agent-dock__title">
          <Icon name="sparkles" :size="14" />
          {{ title }}
        </span>
        <span class="agent-dock__hint">{{ t('shell.agentDock.hint') }}</span>
        <button
          type="button"
          class="agent-dock__icon"
          data-testid="agent-dock-close"
          :aria-label="t('shell.agentDock.close')"
          :title="t('shell.agentDock.close')"
          @click="close"
        >
          <Icon name="x" :size="15" />
        </button>
      </header>
      <component
        :is="panelComponent"
        class="agent-dock__body"
        :main-session-key="props.mainSessionKey"
      />
    </section>

    <button
      v-if="!open"
      type="button"
      class="agent-dock__toggle"
      data-testid="agent-dock-toggle"
      :aria-label="t('shell.agentDock.open')"
      :title="t('shell.agentDock.open')"
      :aria-controls="panelId"
      :aria-expanded="false"
      @click="toggle"
    >
      <Icon name="sparkles" :size="15" />
      <span class="agent-dock__toggle-text">{{ t('shell.agentDock.open') }}</span>
    </button>
  </div>
</template>

<style scoped>
.agent-dock {
  position: fixed;
  right: 20px;
  bottom: 52px;
  z-index: 60;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: var(--sp-2);
  pointer-events: none;
}
.agent-dock > * {
  pointer-events: auto;
}

.agent-dock__toggle {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  height: 38px;
  padding: 0 var(--sp-4);
  border: 1px solid color-mix(in srgb, var(--accent) 38%, var(--border));
  border-radius: 999px;
  background: color-mix(in srgb, var(--bg-elevated) 88%, transparent);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  cursor: pointer;
  box-shadow: var(--shadow-md);
  backdrop-filter: blur(14px);
  transition:
    transform var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard);
}
.agent-dock__toggle:hover {
  transform: translateY(-1px);
  border-color: color-mix(in srgb, var(--accent) 70%, var(--border));
  background: color-mix(in srgb, var(--accent) 14%, var(--bg-elevated));
}
.agent-dock__toggle:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.agent-dock__panel {
  display: flex;
  flex-direction: column;
  width: min(390px, calc(100vw - 32px));
  height: min(620px, calc(100vh - 120px));
  min-height: 320px;
  overflow: hidden;
  border: 1px solid color-mix(in srgb, var(--accent) 24%, var(--border));
  border-radius: var(--radius-lg);
  background: color-mix(in srgb, var(--bg-elevated) 96%, transparent);
  box-shadow: var(--shadow-lg);
  backdrop-filter: blur(18px);
  animation: agent-dock-in var(--dur-fast) var(--ease-standard);
}

@keyframes agent-dock-in {
  from {
    opacity: 0;
    transform: translateY(8px) scale(0.98);
  }
  to {
    opacity: 1;
    transform: none;
  }
}

.agent-dock__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-height: 42px;
  padding: 0 var(--sp-2) 0 var(--sp-3);
  border-bottom: 1px solid var(--border);
  background: color-mix(in srgb, var(--accent) 7%, var(--bg-elevated));
}
.agent-dock__title {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 650;
  white-space: nowrap;
}
.agent-dock__hint {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.agent-dock__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}
.agent-dock__icon:hover {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}
.agent-dock__icon:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.agent-dock__body {
  flex: 1;
  min-height: 0;
  border: 0;
}

@media (max-width: 768px) {
  .agent-dock {
    right: 10px;
    bottom: 64px;
    left: 10px;
    align-items: stretch;
  }
  .agent-dock__toggle {
    align-self: flex-end;
  }
  .agent-dock__panel {
    width: 100%;
    height: min(68vh, 560px);
  }
  .agent-dock__hint {
    display: none;
  }
}
</style>