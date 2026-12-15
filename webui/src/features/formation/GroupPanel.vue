<script setup lang="ts">
/**
 * 群聊面板（`group.*`）：智能建群 + 星型调度观察。
 *
 * 面板只做三件事：建群（看匹配分与置信度）、看成员与轮次、推进一轮（取结构化交接四件）。
 * 它不代打模型 —— `group.turn` 只做确定性调度，执行由调用方完成并回报。
 */
import { computed, ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import { errorMessage } from './api'
import { G, groupKindText } from './copy'
import { requestGroupClose, requestGroupCreate, requestGroupTurn } from './groupApi'
import type {
  GroupRole,
  GroupSnapshot,
  MatchReport,
  TurnGrant,
} from './groupTypes'

const rpc = useRpcStore()
const connected = computed(() => rpc.isConnected)

const goal = ref('')
const creating = ref(false)
const advancing = ref(false)
const createError = ref('')
const turnError = ref('')
const match = ref<MatchReport | null>(null)
const degraded = ref(false)
const soloRole = ref<GroupRole | null>(null)
const snapshot = ref<GroupSnapshot | null>(null)
const grant = ref<TurnGrant | null>(null)

const reportSummary = ref('')
const reportEvidence = ref('')
const reportTokens = ref(0)

const canCreate = computed(() => connected.value && goal.value.trim().length > 0 && !creating.value)
const canAdvance = computed(() => connected.value && !!snapshot.value && !advancing.value)
const canReport = computed(
  () => canAdvance.value && !!grant.value && reportSummary.value.trim().length > 0,
)

function parseEvidence(raw: string): string[] {
  return raw
    .split(/[\s,]+/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

async function create(): Promise<void> {
  if (!canCreate.value) return
  creating.value = true
  createError.value = ''
  try {
    const result = await requestGroupCreate(goal.value.trim())
    match.value = result.match
    degraded.value = result.degraded
    soloRole.value = result.soloRole
    snapshot.value = result.group
    grant.value = null
    if (result.degraded) {
      // 置信度不足：后端不建群，面板如实显示退化，不硬凑成员。
      turnError.value = ''
    }
  } catch (error) {
    createError.value = errorMessage(error)
    snapshot.value = null
    grant.value = null
  } finally {
    creating.value = false
  }
}

async function nextTurn(): Promise<void> {
  if (!canAdvance.value || !snapshot.value) return
  advancing.value = true
  turnError.value = ''
  try {
    const result = await requestGroupTurn(snapshot.value.id)
    snapshot.value = result.group ?? snapshot.value
    grant.value = result.grant
  } catch (error) {
    turnError.value = errorMessage(error)
  } finally {
    advancing.value = false
  }
}

async function submitReport(): Promise<void> {
  if (!canReport.value || !snapshot.value || !grant.value) return
  advancing.value = true
  turnError.value = ''
  try {
    const result = await requestGroupTurn(snapshot.value.id, {
      report: {
        speaker: grant.value.speaker,
        summary: reportSummary.value.trim(),
        evidence: parseEvidence(reportEvidence.value),
        tokens: Math.max(0, Math.trunc(reportTokens.value)),
        toolCalls: 0,
      },
    })
    snapshot.value = result.group ?? snapshot.value
    grant.value = result.grant
    reportSummary.value = ''
    reportEvidence.value = ''
    reportTokens.value = 0
  } catch (error) {
    turnError.value = errorMessage(error)
  } finally {
    advancing.value = false
  }
}

async function closeGroup(): Promise<void> {
  if (!snapshot.value) return
  turnError.value = ''
  try {
    snapshot.value = (await requestGroupClose(snapshot.value.id)) ?? snapshot.value
    grant.value = null
  } catch (error) {
    turnError.value = errorMessage(error)
  }
}
</script>

<template>
  <section class="group" data-testid="group-panel">
    <header class="group__header">
      <p class="group__eyebrow">{{ G.group.eyebrow }}</p>
      <h2 class="group__title">{{ G.group.title }}</h2>
      <p class="group__hint">{{ G.group.hint }}</p>
    </header>

    <p v-if="!connected" class="group__empty" data-testid="group-disconnected">
      {{ G.group.emptyDisconnected }}
    </p>

    <div class="group__create">
      <label class="group__label" for="group-goal">{{ G.group.goalLabel }}</label>
      <input
        id="group-goal"
        v-model="goal"
        class="group__goal"
        type="text"
        data-testid="group-goal"
        :placeholder="G.group.goalPlaceholder"
      />
      <button
        class="btn btn--primary"
        type="button"
        data-testid="group-create"
        :disabled="!canCreate"
        @click="create"
      >
        {{ creating ? G.group.creating : G.group.create }}
      </button>
    </div>

    <p v-if="createError" class="group__error" data-testid="group-create-error">
      {{ G.group.createFailed }} · {{ createError }}
    </p>

    <div v-if="match" class="group__match" data-testid="group-match">
      <h3 class="group__subtitle">{{ G.group.matchTitle }}</h3>
      <dl class="group__metrics">
        <div class="group__metric">
          <dt>{{ G.group.confidence }}</dt>
          <dd data-testid="group-confidence">{{ match.confidenceBp }}</dd>
        </div>
        <div class="group__metric">
          <dt>{{ G.group.threshold }}</dt>
          <dd data-testid="group-threshold">{{ match.thresholdBp }}</dd>
        </div>
        <div class="group__metric">
          <dt>{{ G.group.coverage }}</dt>
          <dd data-testid="group-coverage">{{ match.coverageBp }}</dd>
        </div>
        <div class="group__metric">
          <dt>{{ G.group.margin }}</dt>
          <dd data-testid="group-margin">{{ match.marginBp }}</dd>
        </div>
        <div class="group__metric">
          <dt>{{ G.group.level }}</dt>
          <dd data-testid="group-level">{{ match.level }}</dd>
        </div>
        <div class="group__metric">
          <dt>{{ G.group.llmCalls }}</dt>
          <dd data-testid="group-llm-calls">{{ match.llmCalls }}</dd>
        </div>
      </dl>
      <ul class="group__scores" data-testid="group-scores">
        <li v-for="score in match.scores" :key="score.id" class="group__score">
          <span class="group__score-id">{{ score.id }}</span>
          <span class="group__score-value">{{ score.scoreBp }}</span>
        </li>
      </ul>
    </div>

    <p v-if="degraded" class="group__degraded" data-testid="group-degraded">
      {{ G.group.degraded }}
      <span v-if="soloRole" data-testid="group-solo-role">
        {{ G.group.soloRole }} · {{ soloRole.id }}
      </span>
    </p>

    <div v-if="snapshot" class="group__body" data-testid="group-snapshot">
      <h3 class="group__subtitle">{{ G.group.members }}</h3>
      <ul class="group__members" data-testid="group-members">
        <li v-for="role in snapshot.roles" :key="role.id" class="group__member" :data-role="role.id">
          <span class="group__member-name">{{ role.name }}</span>
          <span class="group__member-kind">{{ groupKindText(role.kind) }}</span>
          <span class="group__member-family">{{ G.group.family }} · {{ role.modelFamily }}</span>
          <span class="group__member-tools">{{ G.group.tools }} · {{ role.toolDomains.join(' / ') }}</span>
        </li>
      </ul>

      <div class="group__actions">
        <button
          class="btn"
          type="button"
          data-testid="group-next"
          :disabled="!canAdvance"
          @click="nextTurn"
        >
          {{ advancing ? G.group.advancing : G.group.next }}
        </button>
        <button
          class="btn"
          type="button"
          data-testid="group-close"
          :disabled="!canAdvance"
          @click="closeGroup"
        >
          {{ G.group.close }}
        </button>
      </div>

      <p v-if="turnError" class="group__error" data-testid="group-turn-error">
        {{ G.group.turnFailed }} · {{ turnError }}
      </p>

      <div v-if="grant" class="group__grant" data-testid="group-grant">
        <h3 class="group__subtitle">{{ G.group.handoffTitle }}</h3>
        <p class="group__grant-speaker" data-testid="group-grant-speaker">
          {{ G.group.speaker }} · {{ grant.speaker }} · {{ groupKindText(grant.kind) }}
        </p>
        <dl class="group__handoff">
          <div class="group__handoff-item">
            <dt>{{ G.group.handoffGoal }}</dt>
            <dd data-testid="group-handoff-goal">{{ grant.handoff.goal }}</dd>
          </div>
          <div class="group__handoff-item">
            <dt>{{ G.group.handoffFormat }}</dt>
            <dd data-testid="group-handoff-format">{{ grant.handoff.outputFormat }}</dd>
          </div>
          <div class="group__handoff-item">
            <dt>{{ G.group.handoffTools }}</dt>
            <dd data-testid="group-handoff-tools">{{ grant.handoff.toolBoundary.join(' / ') }}</dd>
          </div>
          <div class="group__handoff-item">
            <dt>{{ G.group.handoffBudget }}</dt>
            <dd data-testid="group-handoff-budget">{{ grant.handoff.budgetTokens }}</dd>
          </div>
        </dl>
        <p class="group__grant-reason" data-testid="group-grant-reason">
          {{ G.group.reason }} · {{ grant.reasonCode }}
        </p>

        <div class="group__report">
          <label class="group__label" for="group-summary">{{ G.group.summaryLabel }}</label>
          <input
            id="group-summary"
            v-model="reportSummary"
            class="group__goal"
            type="text"
            data-testid="group-report-summary"
            :placeholder="G.group.summaryPlaceholder"
          />
          <label class="group__label" for="group-evidence">{{ G.group.evidenceLabel }}</label>
          <input
            id="group-evidence"
            v-model="reportEvidence"
            class="group__goal"
            type="text"
            data-testid="group-report-evidence"
            :placeholder="G.group.evidencePlaceholder"
          />
          <label class="group__label" for="group-tokens">{{ G.group.tokensLabel }}</label>
          <input
            id="group-tokens"
            v-model.number="reportTokens"
            class="group__goal"
            type="number"
            min="0"
            data-testid="group-report-tokens"
          />
          <button
            class="btn"
            type="button"
            data-testid="group-report-submit"
            :disabled="!canReport"
            @click="submitReport"
          >
            {{ G.group.submitReport }}
          </button>
        </div>
      </div>
      <p v-else class="group__empty" data-testid="group-no-grant">{{ G.group.noGrant }}</p>

      <h3 class="group__subtitle">{{ G.group.turns }}</h3>
      <ul class="group__turns" data-testid="group-turns">
        <li v-for="turn in snapshot.turns" :key="turn.index" class="group__turn" :data-turn="turn.index">
          <span class="group__turn-speaker">{{ turn.speaker }}</span>
          <span class="group__turn-kind">{{ groupKindText(turn.kind) }}</span>
          <span class="group__turn-tokens">{{ G.group.tokens }} · {{ turn.tokens }}</span>
          <span class="group__turn-evidence">{{ G.group.evidence }} · {{ turn.newEvidence }}</span>
          <span class="group__turn-summary">{{ turn.summary }}</span>
        </li>
      </ul>

      <p v-if="snapshot.exit" class="group__exit" data-testid="group-exit">
        {{ G.group.exit }} · {{ snapshot.exit }}
      </p>
    </div>

    <p v-else-if="!degraded && connected" class="group__empty" data-testid="group-empty">
      {{ G.group.empty }}
    </p>
  </section>
</template>

<style scoped>
.group {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-4);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  color: var(--text);
}

.group__header {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.group__eyebrow {
  color: var(--text-dim);
  font-family: var(--label-font);
  font-size: var(--fs-2xs);
  letter-spacing: 0.08em;
}

.group__title {
  font-size: var(--fs-md);
  font-weight: 600;
}

.group__hint,
.group__empty,
.group__degraded,
.group__exit {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.group__subtitle {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.group__create {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: var(--sp-2);
}

.group__label {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.group__goal {
  flex: 1 1 12rem;
  min-width: 0;
  padding: var(--sp-2) var(--sp-3);
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  color: var(--text);
  font-size: var(--fs-sm);
  transition: border-color var(--dur-base) var(--ease-standard);
}

.group__goal:focus-visible {
  border-color: var(--accent);
  outline: 2px solid var(--accent);
}

.group__error {
  color: var(--danger);
  font-size: var(--fs-xs);
}

.group__match,
.group__grant,
.group__body {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.group__metrics,
.group__handoff {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
}

.group__metric,
.group__handoff-item {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 6rem;
}

.group__metric dt,
.group__handoff-item dt {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.group__metric dd,
.group__handoff-item dd {
  color: var(--text);
  font-size: var(--fs-sm);
}

.group__scores,
.group__members,
.group__turns {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.group__score,
.group__member,
.group__turn {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  font-size: var(--fs-xs);
}

.group__score-id,
.group__member-name,
.group__turn-speaker {
  font-weight: 600;
}

.group__score-value,
.group__member-kind,
.group__member-family,
.group__member-tools,
.group__turn-kind,
.group__turn-tokens,
.group__turn-evidence {
  color: var(--text-muted);
}

.group__turn-summary {
  flex: 1 1 100%;
  color: var(--text);
}

.group__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.group__report {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.group__grant-speaker,
.group__grant-reason {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
</style>
