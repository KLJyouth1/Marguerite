<template>
  <div class="presence">
    <button
      v-for="person in people"
      :key="person.actor"
      class="avatar"
      :class="{ 'avatar--paused': person.paused, 'avatar--self': person.isSelf }"
      :style="{ '--actor': colorOf(person.level) }"
      :title="person.label"
      @click.stop="toggle(person)"
    >
      <span class="avatar__dot" />
      <span class="avatar__initial">{{ initial(person.label) }}</span>
      <span v-if="person.status !== 'active'" class="avatar__flag">{{ flagOf(person.status) }}</span>
    </button>

    <div v-if="activePerson" class="pop" @pointerdown.stop>
      <header class="pop__head">
        <span class="pop__name">{{ activePerson.label }}</span>
        <span class="pop__kind">{{ activePerson.kind }}</span>
        <span class="pop__status" :data-status="activePerson.status">{{ statusText(activePerson.status) }}</span>
        <button class="pop__close" :aria-label="t('design.presence.close')" @click="openFor = null">×</button>
      </header>

      <p class="pop__meta">
        {{ activePerson.editing ? t('design.presence.editing', { layer: activePerson.editing.lid }) : t('design.presence.idle') }}
        · {{ t('design.presence.heartbeat', { ms: activePerson.ageMs }) }}
      </p>

      <!-- 改昵称：默认「用户-短id」，回车提交；服务端重名会自动加后缀 -->
      <div v-if="activePerson.isSelf" class="pop__rename">
        <input
          v-model="draft"
          class="pop__input"
          maxlength="24"
          :placeholder="t('design.presence.nicknamePlaceholder')"
          @keydown.enter.prevent="commitRename"
        />
        <button class="pop__btn" @click="commitRename">{{ t('design.presence.rename') }}</button>
      </div>

      <div v-if="activePerson.kind === 'agent'" class="pop__actions">
        <button
          class="pop__btn"
          :disabled="activePerson.status === 'paused'"
          @click="act('pause')"
        >{{ t('design.presence.pause') }}</button>
        <button
          class="pop__btn"
          :disabled="activePerson.status === 'active' || activePerson.status === 'terminated'"
          @click="act('resume')"
        >{{ t('design.presence.resume') }}</button>
        <button
          class="pop__btn"
          :disabled="activePerson.status === 'taken_over' || activePerson.status === 'terminated'"
          @click="act('takeover')"
        >{{ t('design.presence.takeover') }}</button>
        <button
          class="pop__btn pop__btn--danger"
          :disabled="activePerson.status === 'terminated'"
          @click="act('terminate')"
        >{{ t('design.presence.terminate') }}</button>
      </div>
      <p v-else class="pop__hint">{{ t('design.presence.humanHint') }}</p>

      <footer class="pop__stats">
        <span>presence p50 {{ stats.presence.p50 }}ms · p95 {{ stats.presence.p95 }}ms</span>
        <span>op p50 {{ stats.ops.p50 }}ms · p95 {{ stats.ops.p95 }}ms</span>
      </footer>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import type { DesignStore } from '../store'

const props = defineProps<{ store: DesignStore }>()
const { t } = useI18n()
const { participants, stats, selfLabel } = props.store

const openFor = ref<string | null>(null)
const draft = ref('')

const people = computed(() => participants.value)
const activePerson = computed(() => people.value.find((person) => person.actor === openFor.value) ?? null)

function toggle(person: (typeof people.value)[number]) {
  if (openFor.value === person.actor) {
    openFor.value = null
    return
  }
  openFor.value = person.actor
  if (person.isSelf) draft.value = selfLabel.value
}

async function commitRename() {
  if (!activePerson.value?.isSelf) return
  await props.store.renameSelf(draft.value)
  draft.value = selfLabel.value
  openFor.value = null
}

function colorOf(level: number): string {
  const table = ['var(--text)', 'var(--accent)', 'var(--warn)', 'var(--ok)']
  return table[Math.max(0, Math.min(3, level))] ?? 'var(--accent)'
}

function initial(label: string): string {
  return (label || '?').slice(0, 1).toUpperCase()
}

function flagOf(status: string): string {
  if (status === 'paused') return '⏸'
  if (status === 'taken_over') return '✋'
  if (status === 'terminated') return '⛔'
  return ''
}

function statusText(status: string): string {
  return t(`design.presence.status.${status}`)
}

async function act(action: 'pause' | 'resume' | 'takeover' | 'terminate') {
  if (!activePerson.value) return
  await props.store.setAgentLifecycle(activePerson.value.actor, action)
}
</script>

<style scoped>
.presence {
  position: absolute;
  top: 8px;
  right: 8px;
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 3px 5px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-surface) 88%, transparent);
  border: 1px solid var(--border);
  box-shadow: var(--shadow-sm);
  backdrop-filter: blur(8px);
  z-index: 60;
}

.avatar {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border-radius: var(--radius-full);
  border: 1.5px solid var(--actor, var(--accent));
  background: color-mix(in srgb, var(--actor, var(--accent)) 22%, transparent);
  color: var(--actor, var(--accent));
  font-size: 11px;
  font-weight: 700;
  cursor: pointer;
  transition: transform var(--dur-fast) var(--ease-spring), opacity var(--dur-fast) var(--ease-standard);
}

.avatar:hover {
  transform: translateY(-1px);
}

.avatar--paused {
  opacity: 0.45;
  border-style: dashed;
}

.avatar--self {
  border-width: 2px;
}

.avatar__dot {
  position: absolute;
  right: -1px;
  bottom: -1px;
  width: 5px;
  height: 5px;
  border-radius: var(--radius-full);
  background: var(--ok);
  border: 1px solid var(--bg-surface);
}

.avatar--paused .avatar__dot {
  background: var(--warn);
}

.avatar__flag {
  position: absolute;
  top: -6px;
  right: -5px;
  font-size: 11px;
  line-height: 1;
}

.pop {
  position: absolute;
  top: 32px;
  right: 0;
  width: 236px;
  padding: 9px 10px 8px;
  border-radius: var(--radius-card);
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  box-shadow: var(--shadow-lg);
  z-index: 61;
}

.pop__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.pop__name {
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 96px;
}

.pop__kind {
  font-size: 11px;
  color: var(--text-dim);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: 0 3px;
}

.pop__status {
  font-size: 11px;
  color: var(--ok);
  margin-left: auto;
}

.pop__status[data-status='paused'] {
  color: var(--warn);
}

.pop__status[data-status='taken_over'] {
  color: var(--info);
}

.pop__status[data-status='terminated'] {
  color: var(--danger);
}

.pop__close {
  border: none;
  background: transparent;
  color: var(--text-dim);
  font-size: 14px;
  line-height: 1;
  cursor: pointer;
  padding: 0 2px;
}

.pop__meta,
.pop__hint {
  margin: var(--sp-2) 0;
  font-size: 11px;
  color: var(--text-dim);
  line-height: 1.5;
}

.pop__actions {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--sp-1);
}

.pop__rename {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: var(--sp-1);
  margin: var(--sp-2) 0;
}

.pop__input {
  min-width: 0;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text);
  font-size: 11px;
  padding: var(--sp-1) var(--sp-2);
}

.pop__input:focus {
  outline: none;
  border-color: var(--accent);
}

.pop__btn {
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text-muted);
  font-size: 11px;
  padding: var(--sp-1) 0;
  cursor: pointer;
}

.pop__btn:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}

.pop__btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.pop__btn--danger:hover:not(:disabled) {
  border-color: var(--danger);
  color: var(--danger);
}

.pop__stats {
  display: flex;
  flex-direction: column;
  gap: 1px;
  margin-top: var(--sp-2);
  padding-top: var(--sp-2);
  border-top: 1px solid var(--border);
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
</style>
