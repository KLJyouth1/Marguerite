<template>
  <div class="modes" :data-mode="mode" :style="cssVars">
    <header class="modes__header">
      <DollCompanion :state="dollState" :mode="mode" :size="96" />
      <div class="modes__title">
        <h1>Marguerite 模式</h1>
        <p>视频 · 编程 · 办公 —— 三种模式，三种布局与视觉语言。</p>
      </div>
      <nav class="modes__switch" aria-label="模式切换">
        <button
          v-for="m in modes"
          :key="m.id"
          type="button"
          :class="{ 'is-active': mode === m.id }"
          :aria-pressed="mode === m.id"
          :data-testid="`mode-switch-${m.id}`"
          @click="switchMode(m.id)"
        >
          {{ m.label }}
        </button>
      </nav>
    </header>

    <main class="modes__body">
      <VideoCanvas v-if="mode === 'video'" @regenerate-requested="onWorking" @request-generation="onWorking" />
      <CodingWorkspace v-else-if="mode === 'coding'" />
      <OfficeStudio v-else-if="mode === 'office'" />
      <section v-else class="modes__home">
        <p>选一个模式开始吧。娃娃会一直陪着你。</p>
      </section>
    </main>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import DollCompanion from './DollCompanion.vue'
import VideoCanvas from './VideoCanvas.vue'
import CodingWorkspace from './CodingWorkspace.vue'
import OfficeStudio from './OfficeStudio.vue'
import { isModeId, modeCssVars, type ModeId } from './tokens'
import type { DollState } from './DollCompanion.vue'

/**
 * initialMode exists so the router can deep-link straight into a mode,
 * e.g. a `/modes/coding` route (or `?mode=coding`) rendering
 * `<ModesView initial-mode="coding" />`. Without it, every route entry
 * would always land on Video and the nav could not link to Coding/Office
 * directly. Invalid values fall back to 'video' at runtime.
 */
const props = withDefaults(defineProps<{ initialMode?: ModeId }>(), {
  initialMode: 'video',
})

const modes: Array<{ id: ModeId; label: string }> = [
  { id: 'home', label: '主页' },
  { id: 'video', label: '视频' },
  { id: 'coding', label: '编程' },
  { id: 'office', label: '办公' },
]

const mode = ref<ModeId>(isModeId(props.initialMode) ? props.initialMode : 'video')
const dollState = ref<DollState>('idle')

const cssVars = computed(() => modeCssVars(mode.value))

function switchMode(next: ModeId): void {
  mode.value = next
  dollState.value = 'working'
  window.setTimeout(() => {
    dollState.value = 'idle'
  }, 900)
}

function onWorking(): void {
  dollState.value = 'working'
  window.setTimeout(() => {
    dollState.value = 'done'
  }, 1200)
  window.setTimeout(() => {
    dollState.value = 'idle'
  }, 2400)
}
</script>

<style scoped>
.modes {
  min-height: 100%;
  background: var(--mode-bg);
  color: var(--mode-ink);
  font-family: var(--font-body);
}
.modes__header {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 16px 20px;
  border-bottom: 1px solid var(--mode-muted);
}
.modes__title h1 {
  font-family: var(--font-display);
  font-size: 20px;
  margin: 0;
}
.modes__title p {
  margin: 4px 0 0;
  opacity: 0.75;
  font-size: 13px;
}
.modes__switch {
  margin-left: auto;
  display: flex;
  gap: 8px;
}
.modes__switch button {
  border: 1px solid var(--mode-muted);
  background: transparent;
  color: var(--mode-ink);
  border-radius: 12px;
  padding: 8px 14px;
  cursor: pointer;
  font: inherit;
}
.modes__switch button.is-active {
  background: var(--mode-accent);
  color: var(--mode-bg);
  border-color: var(--mode-accent);
}
.modes__body {
  padding: 16px 20px;
}
.modes__home {
  padding: 48px 0;
  text-align: center;
  opacity: 0.8;
}
</style>
