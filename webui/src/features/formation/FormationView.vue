<template>
  <div class="formation" :class="{ 'formation--embedded': embedded }">
    <header class="control-stage__header formation__header">
      <div v-if="!embedded" class="control-stage__title-block">
        <span class="formation__eyebrow">{{ C.page.eyebrow }}</span>
        <h1 class="control-stage__title">{{ C.page.title }}</h1>
        <p class="control-stage__subtitle">{{ C.page.subtitle }}</p>
      </div>

      <div class="formation__presets">
        <span class="formation__preset-label">{{ C.page.presetLabel }}</span>
        <div class="formation__preset-list" role="group" :aria-label="C.page.presetLabel">
          <button
            v-for="preset in PRESETS"
            :key="preset.id"
            type="button"
            class="preset"
            :class="{ 'preset--active': activePresetId === preset.id }"
            :aria-pressed="activePresetId === preset.id"
            :data-testid="`formation-preset-${preset.id}`"
            @click="applyPreset(preset.id)"
          >
            <span class="preset__label">{{ preset.label }}</span>
            <span class="preset__hint">{{ preset.hint }}</span>
          </button>
        </div>
      </div>
    </header>

    <section class="formation__runbar control-panel">
      <div class="formation__goalfield">
        <label class="formation__goal-label" for="formation-goal">{{ C.page.goalLabel }}</label>
        <input
          id="formation-goal"
          v-model="goal"
          class="formation__goal"
          type="text"
          :placeholder="C.page.goalPlaceholder"
          data-testid="formation-goal"
        />
      </div>

      <div class="formation__runcontrols">
        <div class="formation__approval">
          <span class="formation__approval-label">{{ C.page.nodeApproval }}</span>
          <button
            type="button"
            role="switch"
            class="toggle"
            :class="{ 'toggle--on': nodeApproval }"
            :aria-checked="nodeApproval"
            :aria-label="C.page.nodeApproval"
            data-testid="formation-node-approval"
            @click="nodeApproval = !nodeApproval"
          >
            <span class="toggle__knob" aria-hidden="true"></span>
          </button>
        </div>
        <span class="formation__approval-hint">{{ C.page.nodeApprovalHint }}</span>

        <span class="control-pill" :class="gatewayPill" data-testid="formation-gateway">
          {{ gatewayState }}
        </span>

        <button
          type="button"
          class="btn btn--primary"
          :disabled="!canRun"
          data-testid="formation-run"
          @click="runNow"
        >
          {{ phase === 'running' ? C.page.running : C.page.run }}
        </button>
      </div>

      <div v-if="error" class="formation__error" data-testid="formation-error">{{ error }}</div>
      <p v-if="phase === 'running'" class="formation__running">{{ C.page.runningHint }}</p>

      <div v-if="run" class="formation__result" data-testid="formation-result">
        <span class="control-pill" :class="runPill">{{ run.verdict.code }}</span>
        <span class="formation__result-text">{{ run.verdict.reason }}</span>
        <span class="formation__result-meta">{{ C.page.elapsed }} {{ (run.elapsedMs / 1000).toFixed(1) }}s</span>
        <span class="formation__result-meta">{{ C.page.sessionKey }} {{ run.session }}</span>
      </div>
    </section>

    <FormationCompilerPanel
      :config="config"
      :compiled="compiled"
      :phase="phase"
      :error="error"
      @update:config="updateConfig"
      @recompile="compileNow"
    />

    <section v-if="pendingApprovals.length" class="formation__approvals control-panel" data-testid="formation-approvals">
      <header class="control-panel__head">
        <div>
          <span class="control-panel__eyebrow">APPROVALS</span>
          <h2 class="control-panel__title">{{ C.approvals.title }}</h2>
        </div>
        <span class="control-pill control-pill--warn">{{ pendingApprovals.length }}</span>
      </header>
      <p class="formation__approvals-hint">{{ C.approvals.hint }}</p>
      <ul class="approval-list">
        <li v-for="approval in pendingApprovals" :key="approval.id" class="approval-row">
          <span class="approval-row__id">{{ approval.id }}</span>
          <span class="approval-row__node">{{ C.approvals.node }} {{ approval.nodeId }}</span>
          <span class="approval-row__role">{{ C.approvals.role }} {{ approval.role }}</span>
          <span class="approval-row__actions">
            <button
              type="button"
              class="btn btn--primary"
              :disabled="resolvingApprovalId === approval.id"
              @click="resolveApproval(approval.id, true)"
            >
              {{ C.approvals.approve }}
            </button>
            <button
              type="button"
              class="btn btn--ghost"
              :disabled="resolvingApprovalId === approval.id"
              @click="resolveApproval(approval.id, false)"
            >
              {{ C.approvals.deny }}
            </button>
          </span>
        </li>
      </ul>
    </section>

    <nav class="formation__tabs" role="tablist" :aria-label="C.page.title" @keydown="onTabKeydown">
      <button
        v-for="tab in TABS"
        :id="`formation-tab-${tab.id}`"
        :key="tab.id"
        type="button"
        role="tab"
        class="formation-tab"
        :class="{ 'formation-tab--active': activeTab === tab.id }"
        :aria-selected="activeTab === tab.id"
        :aria-controls="`formation-panel-${tab.id}`"
        :tabindex="activeTab === tab.id ? 0 : -1"
        :data-testid="`formation-tab-${tab.id}`"
        @click="setTab(tab.id)"
      >
        <span class="formation-tab__label">{{ tab.label }}</span>
        <span class="formation-tab__hint">{{ tab.hint }}</span>
      </button>
    </nav>

    <div class="formation__panels">
      <section
        id="formation-panel-org"
        role="tabpanel"
        aria-labelledby="formation-tab-org"
        class="formation__panel"
        v-show="activeTab === 'org'"
      >
        <FormationOrgGraph
          :nodes="nodes"
          :has-run="run !== null"
          :has-compile="compiled !== null"
          :phase="phase"
          :approvals="pendingApprovals"
          :resolving-id="resolvingApprovalId"
          :focus-node-id="focusNodeId"
          @open-session="openSessionFor"
          @resolve="resolveApproval"
        />
      </section>

      <section
        id="formation-panel-session"
        role="tabpanel"
        aria-labelledby="formation-tab-session"
        class="formation__panel"
        v-show="activeTab === 'session'"
      >
        <FormationSessionTimeline
          :run="run"
          :phase="phase"
          :focus-card-id="focusCardId"
          @open-org="openOrgFor"
        />
      </section>

      <section
        id="formation-panel-budget"
        role="tabpanel"
        aria-labelledby="formation-tab-budget"
        class="formation__panel"
        v-show="activeTab === 'budget'"
      >
        <FormationBudgetPanel
          :budget="budget"
          :tokens="tokens"
          :nodes="nodes"
          :releases="run?.releases ?? []"
          :phase="phase"
        />
      </section>

      <section
        id="formation-panel-timeline"
        role="tabpanel"
        aria-labelledby="formation-tab-timeline"
        class="formation__panel"
        v-show="activeTab === 'timeline'"
      >
        <FormationTimeline :run="run" :phase="phase" />
      </section>
    </div>

    <GroupPanel />
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { C, TABS, type FormationTabId } from './copy'
import { PRESETS } from './presets'
import { useFormationLab } from './useFormationLab'
import type { FormationConfig } from './types'
import FormationBudgetPanel from './components/FormationBudgetPanel.vue'
import FormationCompilerPanel from './components/FormationCompilerPanel.vue'
import FormationOrgGraph from './components/FormationOrgGraph.vue'
import FormationSessionTimeline from './components/FormationSessionTimeline.vue'
import FormationTimeline from './components/FormationTimeline.vue'
import GroupPanel from './GroupPanel.vue'

withDefaults(defineProps<{ embedded?: boolean }>(), { embedded: false })

const {
  config,
  goal,
  nodeApproval,
  compiled,
  run,
  phase,
  error,
  pendingApprovals,
  resolvingApprovalId,
  activePresetId,
  canRun,
  compileNow,
  runNow,
  applyPreset,
  resolveApproval,
} = useFormationLab()

const activeTab = ref<FormationTabId>('org')
const focusNodeId = ref<string | null>(null)
const focusCardId = ref<string | null>(null)

const nodes = computed(() => run.value?.nodes ?? compiled.value?.nodes ?? [])
const budget = computed(() => run.value?.budget ?? compiled.value?.budget ?? null)
const tokens = computed(() => run.value?.tokens ?? null)

const gatewayState = computed(() => {
  if (phase.value === 'disconnected') return C.page.gatewayOffline
  return C.page.gatewayOnline
})

const gatewayPill = computed(() =>
  phase.value === 'disconnected' ? 'control-pill--warn' : 'control-pill--ok',
)

const runPill = computed(() => {
  const code = run.value?.verdict.code
  if (code === 'pass') return 'control-pill--ok'
  if (code === 'failed' || code === 'stopped') return 'control-pill--danger'
  return 'control-pill--info'
})

const TAB_IDS = TABS.map((tab) => tab.id)

function updateConfig(next: FormationConfig) {
  Object.assign(config, next)
}

function setTab(id: FormationTabId) {
  activeTab.value = id
}

function onTabKeydown(event: KeyboardEvent) {
  const index = TAB_IDS.indexOf(activeTab.value)
  let nextIndex = index
  if (event.key === 'ArrowRight') nextIndex = (index + 1) % TAB_IDS.length
  else if (event.key === 'ArrowLeft') nextIndex = (index - 1 + TAB_IDS.length) % TAB_IDS.length
  else if (event.key === 'Home') nextIndex = 0
  else if (event.key === 'End') nextIndex = TAB_IDS.length - 1
  else return

  event.preventDefault()
  const nextId = TAB_IDS[nextIndex]
  activeTab.value = nextId
  void nextTick(() => document.getElementById(`formation-tab-${nextId}`)?.focus())
}

function openSessionFor(nodeId: string) {
  focusCardId.value = nodeId
  activeTab.value = 'session'
}

function openOrgFor(cardId: string) {
  focusNodeId.value = cardId
  activeTab.value = 'org'
}
</script>

<style scoped>
.formation {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  margin: 0 auto;
  max-width: 1100px;
  min-width: 0;
  padding: var(--sp-4) var(--sp-5) var(--sp-8);
}

.formation.formation--embedded {
  max-width: none;
  padding: 0;
}

.formation__header {
  align-items: flex-start;
  gap: var(--sp-4);
}

.formation__eyebrow {
  color: var(--text-dim);
  font-family: var(--label-font);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.08em;
}

.formation__presets {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  max-width: 480px;
  min-width: 0;
}

.formation__preset-label {
  color: var(--text-dim);
  font-family: var(--label-font);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.06em;
}

.formation__preset-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.preset {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  color: var(--text);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: var(--sp-2) var(--sp-3);
  text-align: left;
}

.preset:hover {
  border-color: var(--border-strong);
}

.preset--active {
  background: color-mix(in srgb, var(--accent) 8%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}

.preset:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.preset__label {
  font-size: var(--fs-sm);
  font-weight: 600;
}

.preset__hint {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  line-height: 1.4;
}

.formation__runbar {
  gap: var(--sp-3);
}

.formation__goalfield {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.formation__goal-label {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.formation__goal {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-sm);
  padding: 9px 12px;
}

.formation__goal:focus-visible {
  border-color: var(--accent);
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.formation__runcontrols {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.formation__approval {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
}

.formation__approval-label {
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.formation__approval-hint {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  max-width: 42ch;
}

.toggle {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  cursor: pointer;
  flex: 0 0 auto;
  height: 22px;
  padding: 0;
  position: relative;
  width: 40px;
}

.toggle--on {
  background: color-mix(in srgb, var(--accent) 24%, var(--bg-elevated));
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}

.toggle__knob {
  background: var(--text-dim);
  border-radius: 50%;
  height: 16px;
  left: 2px;
  position: absolute;
  top: 2px;
  width: 16px;
  transition: transform var(--dur-base) var(--ease-out), background-color var(--dur-fast) var(--ease-standard);
}

.toggle--on .toggle__knob {
  background: var(--accent);
  transform: translateX(18px);
}

.toggle:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.formation__error {
  background: color-mix(in srgb, var(--danger) 8%, transparent);
  border: 1px solid color-mix(in srgb, var(--danger) 35%, var(--border));
  border-radius: var(--radius-sm);
  color: var(--danger);
  font-size: var(--fs-xs);
  padding: var(--sp-2) var(--sp-3);
  overflow-wrap: anywhere;
}

.formation__running {
  color: var(--info);
  font-size: var(--fs-xs);
  margin: 0;
}

.formation__result {
  align-items: center;
  border-top: 1px dashed var(--hairline);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding-top: var(--sp-2);
}

.formation__result-text {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  overflow-wrap: anywhere;
}

.formation__result-meta {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
}

.formation__approvals {
  gap: var(--sp-2);
}

.formation__approvals-hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
}

.approval-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  list-style: none;
  margin: 0;
  padding: 0;
}

.approval-row {
  align-items: center;
  border-top: 1px dashed var(--hairline);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding-top: var(--sp-2);
}

.approval-row__id {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.approval-row__node,
.approval-row__role {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
}

.approval-row__actions {
  display: flex;
  gap: var(--sp-2);
  margin-left: auto;
}

.formation__tabs {
  border-bottom: 1px solid var(--hairline);
  display: flex;
  gap: var(--sp-1);
  overflow-x: auto;
  scrollbar-width: none;
}

.formation__tabs::-webkit-scrollbar {
  display: none;
}

.formation-tab {
  background: none;
  border: 0;
  border-bottom: 2px solid transparent;
  color: var(--text-muted);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-bottom: -1px;
  padding: var(--sp-2) var(--sp-3);
  text-align: left;
  white-space: nowrap;
}

.formation-tab:hover {
  color: var(--text);
}

.formation-tab--active {
  border-bottom-color: var(--accent);
  color: var(--text);
}

.formation-tab:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.formation-tab__label {
  font-size: var(--fs-sm);
  font-weight: 600;
}

.formation-tab__hint {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.formation-tab--active .formation-tab__hint {
  color: var(--text-muted);
}

.formation__panels,
.formation__panel {
  min-width: 0;
}

@media (max-width: 1100px) {
  .formation__header {
    align-items: stretch;
    flex-direction: column;
  }

  .formation__presets {
    max-width: none;
    min-width: 0;
  }

  .formation__preset-list {
    display: grid;
    gap: var(--sp-2);
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  }
}

@media (max-width: 767.98px) {
  .formation {
    padding: var(--sp-3) var(--sp-4) var(--sp-8);
  }

  .preset__hint,
  .formation-tab__hint {
    display: none;
  }

  .formation__preset-list {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .formation__preset-list .preset:last-child:nth-child(odd) {
    grid-column: 1 / -1;
  }

  .formation-tab {
    flex: 1 0 auto;
    padding: var(--sp-2);
    text-align: center;
  }

  .formation__approval-hint {
    max-width: none;
  }

  .approval-row__actions {
    margin-left: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .toggle__knob {
    transition: none;
  }
}
</style>
