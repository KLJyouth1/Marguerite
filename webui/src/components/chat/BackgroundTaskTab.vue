<template>
  <div class="bg-tasks" data-testid="bg-tasks-tab">
    <!-- ① 任务卡列表：编排 runs（props，来自 ChatView 的 useOrchestrationRuns）
         + 交付流水线 steps（useTaskWorkspace 共享 store，bindToRpc 幂等）。
         数据只来自既有事件流，不新增 RPC。 -->
    <section class="bg-tasks__group" data-testid="bg-tasks-runs">
      <h4 class="bg-tasks__heading">{{ t('chat.bgTasks.runsHeading') }}</h4>
      <div v-if="runs.length === 0 && pipelineSteps.length === 0" class="bg-tasks__empty" data-testid="bg-tasks-empty">
        <Icon name="timer" :size="28" :opacity="0.3" />
        <p>{{ t('chat.bgTasks.empty') }}</p>
      </div>
      <ul v-else class="bg-tasks__list">
        <li
          v-for="run in runs"
          :key="run.runId"
          class="bg-task"
          :class="`bg-task--${stateKey(run)}`"
          :data-testid="`bg-task-${run.runId}`"
        >
          <div class="bg-task__head">
            <Icon :name="statusIcon(run)" :size="13" aria-hidden="true" class="bg-task__icon" />
            <span class="bg-task__goal" :title="run.goal || run.runId">{{ run.goal || run.runId }}</span>
            <span class="bg-task__badge" :data-state="stateKey(run)" data-testid="bg-task-status">
              {{ statusText(run) }}
            </span>
          </div>
          <dl class="bg-task__facts" data-testid="bg-run-facts">
            <div class="bg-task__fact">
              <dt>{{ t('chat.bgTasks.elapsed') }}</dt>
              <dd
                data-testid="bg-run-elapsed"
                :data-empty="runElapsedSeconds(run, now) === null"
                :data-seconds="runElapsedSeconds(run, now) ?? undefined"
              >{{ elapsedText(run) }}</dd>
            </div>
            <div class="bg-task__fact bg-task__fact--step">
              <dt>{{ t('chat.bgTasks.currentStep') }}</dt>
              <dd
                data-testid="bg-run-current-step"
                :data-kind="currentRunStep(run)?.kind ?? 'none'"
                :data-empty="currentRunStep(run) ? 'false' : 'true'"
                :title="currentStepTitle(run)"
              >{{ currentStepText(run) }}</dd>
            </div>
            <div class="bg-task__fact">
              <dt>{{ t('chat.bgTasks.lastActivity') }}</dt>
              <dd
                data-testid="bg-run-last-activity"
                :data-source="lastRunActivity(run)?.source ?? 'none'"
                :data-empty="lastRunActivity(run) ? 'false' : 'true'"
                :data-at-ms="lastActivityAtMs(run)"
              >{{ lastActivityText(run) }}</dd>
            </div>
            <div
              class="bg-task__fact bg-task__fact--message"
              data-testid="bg-run-blocked"
              :data-state="runBlockedState(run)"
            >
              <dt>{{ t('chat.bgTasks.blocked') }}</dt>
              <dd :title="blockedText(run)">{{ blockedText(run) || '—' }}</dd>
            </div>
            <div
              class="bg-task__fact bg-task__fact--message"
              data-testid="bg-run-error"
              :data-state="runErrorState(run)"
            >
              <dt>{{ t('chat.bgTasks.error') }}</dt>
              <dd :title="run.error || ''">{{ runErrorText(run) }}</dd>
            </div>
          </dl>
          <div
            v-if="memberTotal(run) > 0"
            class="bg-task__meter"
            :data-progress="progressDeterminate(run) ? 'determinate' : 'indeterminate'"
          >
            <!-- D11 谎报防线（与 OrchestrationRunCard 同规）：分母不真实时不打百分比，
                 aria 数值一并省略，只留一段来回走的轨道。 -->
            <div
              class="bg-task__track"
              role="progressbar"
              :aria-label="progressLabel(run)"
              :aria-valuemin="progressDeterminate(run) ? 0 : undefined"
              :aria-valuemax="progressDeterminate(run) ? 100 : undefined"
              :aria-valuenow="progressDeterminate(run) ? progressPercent(run) : undefined"
            >
              <span
                v-if="progressDeterminate(run)"
                class="bg-task__fill"
                :style="{ width: progressPercent(run) + '%' }"
              />
            </div>
            <span v-if="progressDeterminate(run)" class="bg-task__ratio">
              {{ doneMembers(run) }}/{{ memberTotal(run) }}
            </span>
            <span v-else class="bg-task__ratio-unknown">{{ t('chat.orchestration.runProgressIndeterminate') }}</span>
          </div>
        </li>
        <li
          v-if="pipelineSteps.length > 0"
          class="bg-task bg-task--pipeline"
          :data-state="pipelineState"
          data-testid="bg-task-pipeline"
        >
          <div class="bg-task__head">
            <Icon name="listChecks" :size="13" aria-hidden="true" class="bg-task__icon" />
            <span class="bg-task__goal">{{ t('chat.bgTasks.pipelineHeading') }}</span>
            <span v-if="pipelineState" class="bg-task__badge" :data-state="pipelineState" data-testid="bg-pipeline-status">
              {{ t(`chat.bgTasks.taskStatus.${pipelineState}`) }}
            </span>
          </div>
          <ol class="bg-task__steps">
            <li
              v-for="step in pipelineSteps"
              :key="step.id"
              class="bg-task__step"
              :data-status="step.status"
              data-testid="bg-step-row"
            >
              <span class="bg-task__step-title">{{ step.title || step.role }}</span>
              <span class="bg-task__step-status">{{ t(`chat.bgTasks.stepStatus.${step.status}`) }}</span>
              <span
                class="bg-task__step-elapsed"
                :data-empty="step.elapsedMs === undefined"
                data-testid="bg-step-elapsed"
              >{{ stepElapsed(step) }}</span>
            </li>
          </ol>
          <p v-if="gate" class="bg-task__gate" :data-verdict="gate.verdict" data-testid="bg-pipeline-gate">
            {{ t(`chat.bgTasks.gate.${gate.verdict}`) }}
            <span v-if="gate.missing.length > 0" class="bg-task__gate-missing">
              ({{ gate.missing.join(', ') }})
            </span>
          </p>
        </li>
      </ul>
    </section>

    <!-- ② 产物与改动区：复用侧栏既有数据（sessionArtifacts / workspace.file_changes.list），
         不新增 RPC，只是把两块既有面板在本标签内并置。 -->
    <section class="bg-tasks__group" data-testid="bg-tasks-artifacts-group">
      <h4 class="bg-tasks__heading">{{ t('chat.bgTasks.artifactsHeading') }}</h4>
      <p v-if="artifacts.length === 0" class="bg-tasks__mini-empty" data-testid="bg-artifacts-empty">
        {{ t('chat.bgTasks.artifactsEmpty') }}
      </p>
      <ul v-else class="bg-tasks__mini-list">
        <li v-for="(a, i) in artifacts" :key="artifactKey(a, i)" class="bg-tasks__mini-row">
          <span class="bg-tasks__mini-name" :title="a.name || a.path">{{ a.name || basename(a.path ?? '') }}</span>
          <span v-if="a.path" class="bg-tasks__mini-sub" :title="a.path">{{ formatPathForDisplay(a.path) }}</span>
        </li>
      </ul>
    </section>

    <section class="bg-tasks__group" data-testid="bg-tasks-changes-group">
      <h4 class="bg-tasks__heading">{{ t('chat.bgTasks.changesHeading') }}</h4>
      <p v-if="changes.length === 0" class="bg-tasks__mini-empty" data-testid="bg-changes-empty">
        {{ t('chat.bgTasks.changesEmpty') }}
      </p>
      <ul v-else class="bg-tasks__mini-list">
        <li v-for="c in changes" :key="c.path" class="bg-tasks__mini-row">
          <span class="bg-tasks__mini-name" :title="c.path">{{ c.name || c.path }}</span>
          <span v-if="c.additions > 0" class="bg-tasks__add">+{{ c.additions }}</span>
          <span v-if="c.deletions > 0" class="bg-tasks__del">-{{ c.deletions }}</span>
        </li>
      </ul>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { formatPathForDisplay } from '@/utils/displayPath'
import type { OrchestrationRun } from '@/composables/chat/useOrchestrationRuns'
import type { TaskGate, TaskStep } from '@/types/rpc'
import { useTaskWorkspaceStore } from '@/composables/task/useTaskWorkspace'
import { useRpcStore } from '@/stores/rpc'
import type { RsArtifact, RsChange } from './RightSidebar.vue'
import {
  currentRunStep,
  lastRunActivity,
  runBlockedState,
  runBlockers,
  runElapsedSeconds,
  runErrorState,
  type RunActivity,
} from './taskRunActivity'
import { BLOCKED_DISPLAY_KEY, fillParams } from '@/utils/orchestrationBlocked'

/**
 * 后台任务面板（task #20 · 右栏次级标签）。
 *
 * 数据来源刻意全部复用既有通道：
 *   · 编排 runs —— ChatView 的 `useOrchestrationRuns` 实例经 props 传入。
 *     不在这里重新 new 一份：`sessionRuns` 是模块级 Map，但每个实例的 ref
 *     不会跟踪别的实例对数组的替换，双实例会看到两份不同步的列表。
 *   · 流水线 steps/gate/elapsedMs —— `useTaskWorkspaceStore` 全局单例，
 *     `bindToRpc` 幂等（重复挂载不会双订阅），本面板只读不写。
 *   · 产物 / 改动 —— 侧栏既有 props（sessionArtifacts、workspace.file_changes.list），
 *     零新增 RPC。
 *
 * 计时器不在本组件跑 setInterval：`now` 由父级（orchestrationNow）驱动，
 * 没有 running 时父级自动停表，面板卸载/隐藏都不产生新定时器。
 */
const props = withDefaults(defineProps<{
  runs?: OrchestrationRun[]
  now?: number
  artifacts?: RsArtifact[]
  changes?: RsChange[]
}>(), {
  runs: () => [],
  now: 0,
  artifacts: () => [],
  changes: () => [],
})

const { t } = useI18n()

const workspace = useTaskWorkspaceStore()
workspace.bindToRpc(useRpcStore())

const pipelineSteps = computed<TaskStep[]>(() => workspace.steps)
const gate = computed<TaskGate | null>(() => workspace.gate)
const pipelineState = computed(() => {
  const status = workspace.status
  return status === 'idle' ? '' : status
})

function elapsedSeconds(run: OrchestrationRun): number | null {
  return runElapsedSeconds(run, props.now)
}

function elapsedText(run: OrchestrationRun): string {
  const seconds = elapsedSeconds(run)
  return seconds === null ? '—' : `${seconds}s`
}

function currentStepText(run: OrchestrationRun): string {
  const step = currentRunStep(run)
  if (!step) return '—'
  return step.kind === 'tool'
    ? t('chat.bgTasks.currentStepTool', { member: step.memberLabel, step: step.label })
    : t('chat.bgTasks.currentStepMember', { member: step.memberLabel, step: step.label })
}

function currentStepTitle(run: OrchestrationRun): string {
  const step = currentRunStep(run)
  if (!step) return ''
  return step.memberId ? `${step.memberLabel} · ${step.memberId}` : step.memberLabel
}

function formatActivityTime(activity: RunActivity): string {
  if (activity.source === 'tool') return activity.at
  const date = new Date(activity.atMs)
  if (Number.isNaN(date.getTime())) return '—'
  return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

function lastActivityText(run: OrchestrationRun): string {
  const activity = lastRunActivity(run)
  return activity ? formatActivityTime(activity) : '—'
}

function lastActivityAtMs(run: OrchestrationRun): number | undefined {
  const activity = lastRunActivity(run)
  return activity && 'atMs' in activity ? activity.atMs : undefined
}

function blockedText(run: OrchestrationRun): string {
  const blockers = runBlockers(run)
  if (!blockers.length) return ''
  return blockers.map((blocker) => {
    if (blocker.state === 'empty') {
      return blocker.scope === 'run'
        ? '—'
        : t('chat.bgTasks.blockedByMember', { member: blocker.memberLabel, reason: '—' })
    }
    const resolved = blocker.resolution
    const label = t(
      `chat.orchestration.blocked.${BLOCKED_DISPLAY_KEY[resolved.code]}`,
      fillParams(resolved.code, resolved.params),
    )
    const reason = resolved.rawCode ? `${label} · ${resolved.rawCode}` : label
    return blocker.scope === 'run'
      ? reason
      : t('chat.bgTasks.blockedByMember', { member: blocker.memberLabel, reason })
  }).join('; ')
}

function runErrorText(run: OrchestrationRun): string {
  const state = runErrorState(run)
  if (state === 'absent' || state === 'empty') return '—'
  return run.error.trim()
}

function doneMembers(run: OrchestrationRun): number {
  return (Array.isArray(run.members) ? run.members : []).filter(member => member.status === 'ok').length
}

function memberTotal(run: OrchestrationRun): number {
  const reported = Array.isArray(run.members) ? run.members.length : 0
  return reported || (typeof run.memberEstimate === 'number' && run.memberEstimate > 0 ? run.memberEstimate : 0)
}

/** D11 同款诚实规则：运行中且分母只是「此刻报到的人」→ 不给百分比。 */
function progressDeterminate(run: OrchestrationRun): boolean {
  if (run.status !== 'running') return true
  const estimate = typeof run.memberEstimate === 'number' && run.memberEstimate > 0 ? run.memberEstimate : 0
  return estimate > 0 && (Array.isArray(run.members) ? run.members.length : 0) >= estimate
}

function progressPercent(run: OrchestrationRun): number {
  if (run.status === 'completed') return 100
  const total = memberTotal(run)
  if (!total) return run.status === 'failed' ? 100 : 0
  return Math.min(100, Math.round((doneMembers(run) / total) * 100))
}

function progressLabel(run: OrchestrationRun): string {
  return progressDeterminate(run)
    ? String(t('chat.bgTasks.runProgressLabel', { done: doneMembers(run), total: memberTotal(run) }))
    : String(t('chat.orchestration.runProgressIndeterminate'))
}

function failedMembers(run: OrchestrationRun): number {
  return (Array.isArray(run.members) ? run.members : []).filter(member => member.status === 'error').length
}

function stateKey(run: OrchestrationRun): 'running' | 'ok' | 'partial' | 'failed' {
  if (run.status === 'failed') return 'failed'
  if (run.status === 'completed' && failedMembers(run) > 0) return 'partial'
  if (run.status === 'completed') return 'ok'
  return 'running'
}

function statusText(run: OrchestrationRun): string {
  if (run.status === 'failed') return t('chat.bgTasks.runFailed')
  if (stateKey(run) === 'partial') return t('chat.bgTasks.runPartial', { n: failedMembers(run) })
  const seconds = elapsedSeconds(run)
  if (run.status === 'completed') {
    return seconds === null
      ? String(t('chat.bgTasks.runCompleted'))
      : `${String(t('chat.bgTasks.runCompleted'))} ${seconds}s`
  }
  if (run.synthesizing) return t('chat.orchestration.runSynthesizing')
  return seconds === null
    ? String(t('chat.bgTasks.runRunningUnknownDuration'))
    : t('chat.bgTasks.runRunning', { s: seconds })
}

function statusIcon(run: OrchestrationRun): 'check' | 'alertTriangle' | 'play' {
  const key = stateKey(run)
  if (key === 'failed' || key === 'partial') return 'alertTriangle'
  if (key === 'ok') return 'check'
  return 'play'
}

function stepElapsed(step: TaskStep): string {
  if (typeof step.elapsedMs !== 'number' || !Number.isFinite(step.elapsedMs)) return '—'
  return `${(step.elapsedMs / 1000).toFixed(1)}s`
}

function basename(path: string): string {
  const normalized = String(path || '').replace(/\\/g, '/')
  return normalized.split('/').filter(Boolean).pop() || normalized
}

function artifactKey(a: RsArtifact, index: number): string {
  return String(a.key ?? a.id ?? `${a.name ?? 'artifact'}-${a.path ?? index}`)
}
</script>

<style scoped>
/* 与 rs-section 既有密度一致：--sp/--fs/--radius token + color-mix，无新色值。 */
.bg-tasks {
  display: grid;
  gap: var(--sp-4);
}

.bg-tasks__heading {
  margin: 0 0 var(--sp-2);
  font-size: var(--fs-xs);
  font-weight: 600;
  letter-spacing: 0.02em;
  text-transform: uppercase;
  color: var(--text-dim);
}

.bg-tasks__list {
  margin: 0;
  padding: 0;
  list-style: none;
  display: grid;
  gap: var(--sp-2);
}

.bg-task {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: var(--sp-2) var(--sp-3);
  background: color-mix(in srgb, var(--bg-surface) 70%, transparent);
  display: grid;
  gap: var(--sp-2);
}

.bg-task__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
}

.bg-task__icon {
  flex-shrink: 0;
  color: var(--text-muted);
}

.bg-task--running .bg-task__icon {
  color: var(--accent);
}

.bg-task--ok .bg-task__icon {
  color: var(--ok);
}

.bg-task--failed .bg-task__icon,
.bg-task--partial .bg-task__icon {
  color: var(--warning, var(--danger));
}

.bg-task__goal {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.bg-task__badge {
  flex-shrink: 0;
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  padding: 1px var(--sp-2);
  border-radius: var(--radius-full);
  background: color-mix(in srgb, var(--text-muted) 12%, transparent);
  color: var(--text-muted);
}

.bg-task__badge[data-state='running'] {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--accent);
}

.bg-task__badge[data-state='ok'] {
  background: color-mix(in srgb, var(--ok) 14%, transparent);
  color: var(--ok);
}

.bg-task__badge[data-state='failed'],
.bg-task__badge[data-state='partial'] {
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
}

.bg-task__facts {
  display: grid;
  grid-template-columns: minmax(58px, auto) minmax(0, 1.5fr) minmax(76px, auto);
  gap: var(--sp-1) var(--sp-2);
  margin: 0;
  font-size: var(--fs-xs);
}

.bg-task__fact {
  display: flex;
  align-items: baseline;
  gap: var(--sp-1);
  min-width: 0;
}

.bg-task__fact dt {
  flex-shrink: 0;
  color: var(--text-dim);
}

.bg-task__fact dd {
  min-width: 0;
  margin: 0;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.bg-task__fact--step dd {
  color: var(--text);
}

.bg-task__fact--message {
  grid-column: 1 / -1;
}

.bg-task__fact--message dd {
  white-space: normal;
  overflow-wrap: anywhere;
}

.bg-task__fact--message[data-state='present'] dd {
  color: var(--warning, var(--text-muted));
}

.bg-task__fact--message[data-state='present']:last-child dd {
  color: var(--danger);
}

.bg-task__fact dd[data-empty='true'] {
  color: var(--text-dim);
}

.bg-task__meter {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.bg-task__track {
  position: relative;
  flex: 1;
  height: 4px;
  border-radius: var(--radius-full);
  overflow: hidden;
  background: color-mix(in srgb, var(--text-muted) 15%, transparent);
}

.bg-task__fill {
  position: absolute;
  inset: 0 auto 0 0;
  border-radius: inherit;
  background: var(--accent);
  transition: width var(--dur-fast) var(--ease-standard);
}

.bg-task--ok .bg-task__fill {
  background: var(--ok-fill);
}

.bg-task--failed .bg-task__fill,
.bg-task--partial .bg-task__fill {
  background: var(--danger);
}

/* 不确定态：没有可信分母，轨道自身来回游走，不给宽度与数字。 */
.bg-task__meter[data-progress='indeterminate'] .bg-task__track {
  background: color-mix(in srgb, var(--text-muted) 15%, transparent);
}

.bg-task__meter[data-progress='indeterminate'] .bg-task__track::after {
  content: '';
  position: absolute;
  inset: 0;
  width: 38%;
  border-radius: inherit;
  background: var(--accent);
  animation: bg-task-sweep var(--dur-ambient-1400) ease-in-out infinite;
}

@keyframes bg-task-sweep {
  0% { transform: translateX(-110%); }
  100% { transform: translateX(310%); }
}

@media (prefers-reduced-motion: reduce) {
  .bg-task__meter[data-progress='indeterminate'] .bg-task__track::after { animation: none; }
  .bg-task__fill { transition: none; }
}

.bg-task__ratio,
.bg-task__ratio-unknown {
  flex-shrink: 0;
  font-size: var(--fs-xs);
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}

.bg-task__steps {
  margin: 0;
  padding: 0;
  list-style: none;
  display: grid;
  gap: 2px;
}

.bg-task__step {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
  color: var(--text-muted);
}

.bg-task__step-title {
  flex: 1;
  min-width: 0;
  color: var(--text);
  overflow-wrap: anywhere;
}

.bg-task__step[data-status='done'] .bg-task__step-status {
  color: var(--ok);
}

.bg-task__step[data-status='failed'] .bg-task__step-status {
  color: var(--danger);
}

.bg-task__step[data-status='in_progress'] .bg-task__step-status {
  color: var(--accent);
}

.bg-task__step-elapsed {
  flex-shrink: 0;
  font-variant-numeric: tabular-nums;
}

.bg-task__step-elapsed[data-empty='true'] {
  color: var(--text-dim);
}

.bg-task__gate {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-muted);
}

.bg-task__gate[data-verdict='pass'] {
  color: var(--ok);
}

.bg-task__gate[data-verdict='fail'] {
  color: var(--danger);
}

.bg-task__gate-missing {
  color: var(--text-dim);
}

.bg-tasks__mini-empty {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-dim);
  font-style: italic;
}

.bg-tasks__mini-list {
  margin: 0;
  padding: 0;
  list-style: none;
  display: grid;
  gap: var(--sp-1);
}

.bg-tasks__mini-row {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
  min-width: 0;
}

.bg-tasks__mini-name {
  flex: 1;
  min-width: 0;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.bg-tasks__mini-sub {
  flex: 0 1 auto;
  max-width: 50%;
  color: var(--text-dim);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.bg-tasks__add {
  flex-shrink: 0;
  color: var(--ok);
  font-variant-numeric: tabular-nums;
}

.bg-tasks__del {
  flex-shrink: 0;
  color: var(--danger);
  font-variant-numeric: tabular-nums;
}

.bg-tasks__empty {
  display: grid;
  justify-items: center;
  gap: var(--sp-2);
  padding-block: var(--sp-4);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  text-align: center;
}

.bg-tasks__empty p {
  margin: 0;
}
</style>
