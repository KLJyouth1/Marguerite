<template>
  <div class="compiler">
    <div class="compiler__controls control-panel">
      <header class="control-panel__head">
        <div>
          <span class="control-panel__eyebrow">SWITCHES</span>
          <h2 class="control-panel__title">{{ C.compiler.skeletonTitle }}</h2>
        </div>
        <span class="control-pill" :class="phasePill">{{ phaseLabel }}</span>
      </header>

      <FormationSwitchRow
        v-for="row in skeletonTop"
        :key="row.key"
        :label="row.label"
        :hint="row.hint"
        :checked="config[row.key]"
        @update:checked="(checked) => setBool(row.key, checked)"
      />

      <div class="slider-row">
        <div class="slider-row__head">
          <span class="slider-row__label">{{ C.compiler.switchSubAgents }}</span>
          <span class="slider-row__value">{{ config.subAgents }}<em>/8</em></span>
        </div>
        <p class="slider-row__hint">{{ C.compiler.hintSubAgents }}</p>
        <div class="slider-row__controls">
          <button
            type="button"
            class="stepper"
            :aria-label="C.compiler.decrease"
            :disabled="config.subAgents <= 0"
            @click="setSubAgents(config.subAgents - 1)"
          >
            −
          </button>
          <input
            class="slider"
            type="range"
            min="0"
            max="8"
            step="1"
            :value="config.subAgents"
            :aria-label="C.compiler.sliderAria"
            @input="onSlider"
          />
          <button
            type="button"
            class="stepper"
            :aria-label="C.compiler.increase"
            :disabled="config.subAgents >= 8"
            @click="setSubAgents(config.subAgents + 1)"
          >
            +
          </button>
        </div>
      </div>

      <FormationSwitchRow
        v-for="row in skeletonTail"
        :key="row.key"
        :label="row.label"
        :hint="row.hint"
        :checked="config[row.key]"
        @update:checked="(checked) => setBool(row.key, checked)"
      />

      <div class="compiler__group">
        <header class="compiler__group-head">
          <span class="control-panel__eyebrow">CONTEXT</span>
          <h3 class="compiler__group-title">{{ C.compiler.contextTitle }}</h3>
        </header>
        <FormationSwitchRow
          v-for="row in contextRows"
          :key="row.key"
          :label="row.label"
          :hint="row.hint"
          :checked="config[row.key]"
          @update:checked="(checked) => setBool(row.key, checked)"
        />
      </div>
    </div>

    <aside class="compiler__summary control-panel" data-testid="formation-compile">
      <header class="control-panel__head">
        <div>
          <span class="control-panel__eyebrow">{{ C.compiler.eyebrow }}</span>
          <h2 class="control-panel__title">{{ C.compiler.title }}</h2>
        </div>
        <button type="button" class="btn btn--ghost compiler__refresh" :disabled="phase === 'compiling'" @click="emit('recompile')">
          {{ C.page.recompile }}
        </button>
      </header>

      <div v-if="error" class="compiler__error" data-testid="formation-compile-error">
        <strong>{{ C.page.compileFailed }}</strong>
        <p>{{ error }}</p>
      </div>

      <template v-if="compiled">
        <div class="summary-block">
          <div class="summary-block__head">
            <span class="summary-block__label">{{ C.compiler.rolesLabel }}</span>
            <span class="summary-block__meta">{{ compiled.members.length }}</span>
          </div>
          <div v-if="compiled.members.length" class="role-list" data-testid="formation-roles">
            <span
              v-for="role in compiled.members"
              :key="role.id"
              class="role-chip"
              :class="`role-chip--${role.kind}`"
              :data-role="role.id"
            >
              <span class="role-chip__dot" aria-hidden="true"></span>
              <span class="role-chip__mark" aria-hidden="true">{{ ROLE_META[role.kind].mark }}</span>
              <span class="role-chip__label">{{ role.id }}</span>
              <span class="role-chip__count">{{ ROLE_META[role.kind].label }}</span>
            </span>
          </div>
          <p v-else class="summary-block__empty">{{ C.compiler.rolesEmpty }}</p>
        </div>

        <div class="summary-block">
          <div class="summary-block__head">
            <span class="summary-block__label">{{ C.compiler.widthLabel }}</span>
            <span class="summary-block__value" data-testid="formation-width">
              {{ compiled.formation.widthLimit }}<em>{{ C.compiler.widthUnit }}</em>
            </span>
          </div>
          <span class="summary-block__hint">{{ compiled.formation.widthCode }}</span>
          <span class="summary-block__hint">{{ compiled.formation.widthReason }}</span>
        </div>

        <div class="summary-block">
          <div class="summary-block__head">
            <span class="summary-block__label">{{ C.compiler.budgetLabel }}</span>
            <span class="summary-block__value">
              {{ compiled.budget.limit === null ? C.budget.noData : formatNumber(compiled.budget.limit) }}<em>{{ C.compiler.budgetUnit }}</em>
            </span>
          </div>
          <span class="summary-block__hint">
            {{ compiled.budget.started ? C.budget.used : C.compiler.budgetNotStarted }}
            · {{ compiled.budget.limitSource }}
          </span>
        </div>

        <div v-if="compiled.formation.notes.length" class="summary-block">
          <span class="summary-block__label">{{ C.compiler.notesLabel }}</span>
          <ul class="summary-notes">
            <li v-for="note in compiled.formation.notes" :key="note">{{ note }}</li>
          </ul>
        </div>

        <div v-if="compiled.unsupportedToggles.length" class="summary-block" data-testid="formation-unsupported">
          <span class="summary-block__label">{{ C.compiler.unsupportedLabel }}</span>
          <div class="facet-list">
            <span v-for="item in compiled.unsupportedToggles" :key="item" class="facet-chip">{{ toggleText(item) }}</span>
          </div>
        </div>

        <p v-if="compiled.dagReason === 'tasks_missing'" class="summary-block__hint" data-testid="formation-dag-missing">
          {{ C.compiler.dagMissing }}
        </p>

        <div class="summary-block__foot">
          <span>{{ C.compiler.formationId }}</span>
          <code>{{ compiled.formation.formationId }}</code>
        </div>
      </template>

      <p v-else-if="!error" class="summary-block__empty">
        {{ phase === 'compiling' ? C.compiler.compiling : C.compiler.compileIdle }}
      </p>

      <p class="compiler__note">{{ C.compiler.motto }}</p>
    </aside>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { C, ROLE_META, toggleText } from '../copy'
import type { CompiledFormation, FormationBoolKey, FormationConfig } from '../types'
import FormationSwitchRow from './FormationSwitchRow.vue'

const props = defineProps<{
  config: FormationConfig
  compiled: CompiledFormation | null
  phase: 'disconnected' | 'compiling' | 'ready' | 'running' | 'done' | 'error'
  error: string | null
}>()

const emit = defineEmits<{
  'update:config': [FormationConfig]
  recompile: []
}>()

type BoolRow = { key: FormationBoolKey; label: string; hint: string }

// C.* 是响应式 getter（读时解析当前 locale）；必须在 computed 里取值，
// 不能在 setup 顶层快照成字符串，否则 locale 切换后开关名不刷新。
const boolRows = computed<BoolRow[]>(() => [
  { key: 'mainAgent', label: C.compiler.switchMainAgent, hint: C.compiler.hintMainAgent },
  { key: 'multiModel', label: C.compiler.switchMultiModel, hint: C.compiler.hintMultiModel },
  { key: 'expertTeam', label: C.compiler.switchExpertTeam, hint: C.compiler.hintExpertTeam },
  { key: 'swarm', label: C.compiler.switchSwarm, hint: C.compiler.hintSwarm },
  { key: 'memory', label: C.compiler.switchMemory, hint: C.compiler.hintMemory },
  { key: 'experience', label: C.compiler.switchExperience, hint: C.compiler.hintExperience },
  { key: 'knowledgeBase', label: C.compiler.switchKnowledgeBase, hint: C.compiler.hintKnowledgeBase },
  { key: 'toolDomain', label: C.compiler.switchToolDomain, hint: C.compiler.hintToolDomain },
])

const skeletonTop = computed(() => boolRows.value.filter((row) => row.key === 'mainAgent' || row.key === 'multiModel'))
const skeletonTail = computed(() => boolRows.value.filter((row) => row.key === 'expertTeam' || row.key === 'swarm'))
const contextRows = computed(() =>
  boolRows.value.filter(
    (row) => row.key === 'memory' || row.key === 'experience' || row.key === 'knowledgeBase' || row.key === 'toolDomain',
  ),
)

const phaseLabel = computed(() => {
  switch (props.phase) {
    case 'compiling':
      return C.compiler.compiling
    case 'running':
      return C.page.running
    case 'error':
      return C.page.compileFailed
    case 'disconnected':
      return C.page.gatewayOffline
    default:
      return C.compiler.title
  }
})

const phasePill = computed(() => {
  if (props.phase === 'error') return 'control-pill--danger'
  if (props.phase === 'disconnected') return 'control-pill--warn'
  if (props.phase === 'compiling' || props.phase === 'running') return 'control-pill--info'
  return 'control-pill--ok'
})

function setBool(key: FormationBoolKey, checked: boolean) {
  emit('update:config', { ...props.config, [key]: checked })
}

function setSubAgents(value: number) {
  const next = Math.max(0, Math.min(8, Math.trunc(value)))
  if (next === props.config.subAgents) return
  emit('update:config', { ...props.config, subAgents: next })
}

function onSlider(event: Event) {
  setSubAgents(Number((event.target as HTMLInputElement).value))
}

function formatNumber(value: number): string {
  return value.toLocaleString('en-US')
}
</script>

<style scoped>
.compiler {
  align-items: start;
  display: grid;
  gap: var(--sp-4);
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
}

.compiler__controls,
.compiler__summary {
  min-width: 0;
}

.compiler__refresh {
  flex: 0 0 auto;
  font-size: var(--fs-xs);
}

.compiler__group {
  border-top: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
  padding-top: var(--sp-3);
}

.compiler__group-head {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.compiler__group-title {
  font-size: var(--fs-md);
  font-weight: 600;
  margin: 0;
}

.compiler__summary {
  gap: var(--sp-4);
}

.compiler__error {
  background: color-mix(in srgb, var(--danger) 8%, var(--bg-surface));
  border: 1px solid color-mix(in srgb, var(--danger) 35%, var(--border));
  border-radius: var(--radius-sm);
  padding: var(--sp-3);
}

.compiler__error strong {
  color: var(--danger);
  font-size: var(--fs-sm);
}

.compiler__error p {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: var(--sp-1) 0 0;
}

.summary-block {
  border-top: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-top: var(--sp-3);
}

.summary-block:first-of-type {
  border-top: 0;
  padding-top: 0;
}

.summary-block__head {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
}

.summary-block__label {
  color: var(--text-dim);
  font-family: var(--label-font);
  font-size: var(--fs-xs);
  font-weight: 600;
  letter-spacing: 0.02em;
}

.summary-block__meta {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}

.summary-block__value {
  color: var(--text);
  font-family: var(--font-display);
  font-size: var(--fs-xl);
  font-variant-numeric: tabular-nums;
  font-weight: 700;
  line-height: 1;
}

.summary-block__value em {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  font-style: normal;
  font-weight: 500;
  margin-left: 2px;
}

.summary-block__hint,
.summary-block__empty {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
}

.summary-notes {
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  font-size: var(--fs-xs);
  gap: 3px;
  line-height: 1.5;
  margin: 0;
  padding-left: var(--sp-4);
}

.facet-list {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.facet-chip {
  background: color-mix(in srgb, var(--text) 6%, transparent);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  padding: 3px 9px;
}

.summary-block__foot {
  align-items: baseline;
  border-top: 1px dashed var(--hairline);
  color: var(--text-dim);
  display: flex;
  flex-wrap: wrap;
  font-size: var(--fs-2xs);
  gap: var(--sp-2);
  padding-top: var(--sp-2);
}

.summary-block__foot code {
  color: var(--text-muted);
  font-family: var(--font-mono);
  overflow-wrap: anywhere;
}

.role-list {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.role-chip {
  --role-ch: var(--text-dim);
  align-items: center;
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-pill);
  color: var(--text);
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-3) var(--sp-1) var(--sp-2);
}

.role-chip--lead {
  --role-ch: var(--accent);
}

.role-chip--worker {
  --role-ch: var(--ok);
}

.role-chip--reviewer {
  --role-ch: var(--accent-secondary);
}

.role-chip--swarm_node {
  --role-ch: var(--queued);
}

.role-chip__dot {
  background: var(--role-ch);
  border-radius: 50%;
  flex: 0 0 auto;
  height: 6px;
  width: 6px;
}

.role-chip__mark {
  background: color-mix(in srgb, var(--role-ch) 18%, transparent);
  border-radius: var(--radius-xs);
  color: var(--role-ch);
  font-size: var(--fs-2xs);
  font-weight: 700;
  line-height: 1;
  padding: 2px 4px;
}

.role-chip__count {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.compiler__note {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  line-height: 1.5;
  margin: 0;
}

.slider-row {
  border-top: 1px solid var(--hairline);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3) 0;
}

.slider-row__head {
  align-items: baseline;
  display: flex;
  justify-content: space-between;
}

.slider-row__label {
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
}

.slider-row__value {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-sm);
  font-variant-numeric: tabular-nums;
}

.slider-row__value em {
  color: var(--text-dim);
  font-style: normal;
}

.slider-row__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.45;
  margin: 0;
}

.slider-row__controls {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
}

.slider {
  accent-color: var(--accent);
  flex: 1 1 auto;
  height: 24px;
  min-width: 0;
}

.stepper {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  color: var(--text);
  cursor: pointer;
  font-size: var(--fs-md);
  height: 30px;
  line-height: 1;
  padding: 0;
  width: 30px;
}

.stepper:disabled {
  color: var(--text-dim);
  cursor: not-allowed;
  opacity: 0.6;
}

.stepper:not(:disabled):hover {
  background: var(--bg-hover);
}

.stepper:focus-visible,
.compiler__refresh:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

@media (max-width: 1100px) {
  .compiler {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
