<!-- TaskWorkspaceView (/task) — the live task workspace (T05, P0-4).
     Reads the shared `useTaskWorkspace` store (fed by the router/step/artifact
     events) and lays out: header + mode impact + quality gate + step/deliverable
     list. The store is bound once on mount; the RPC subscription is idempotent so
     the workbench panel can bind the same store without double-subscribing.
     A4 待审查门：done 且落盘产物的步骤由人工给出 通过/打回（台账持久化）。
     诚实边界：chat 编排链后端无步间暂停点，审查台账不阻断流水线 —— hint 原文照说。 -->
<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import { useTaskWorkspaceStore } from '@/composables/task/useTaskWorkspace'
import { createStepReview, stepReviewRunKey, type StepReviewRecord, type StepReviewVerdict } from '@/composables/task/useStepReview'
import { activeMode, switchError } from '@/composables/useActiveMode'
import TaskHeader from '@/components/task/TaskHeader.vue'
import StepList from '@/components/task/StepList.vue'
import DeliverableGateCard from '@/components/task/DeliverableGateCard.vue'
import ModeImpactCard from '@/components/task/ModeImpactCard.vue'
import { useToasts } from '@/composables/useToasts'
import { t } from '@/i18n'

const rpc = useRpcStore()
const { pushToast } = useToasts()
const task = useTaskWorkspaceStore()
const review = createStepReview()

onMounted(() => {
  // Idempotent: safe even if the workbench panel bound the same store first.
  task.bindToRpc(rpc)
})

const viewLabel = computed(() => String(t('task.title')))
const emptyLabel = computed(() => String(t('task.empty')))
const modeKind = computed(() => activeMode.value?.kind ?? activeMode.value?.mode ?? '')

// Show the empty hint only when nothing at all has happened yet — a finished
// task with zero artifacts is NOT empty (its gate/steps carry the outcome).
const hasContent = computed(
  () => task.steps.length > 0 || task.artifacts.length > 0 || task.status !== 'idle',
)

function onRefresh(): void {
  task.refresh()
}

/* ── A4 审查台账接线 ─────────────────────────────────────────── */

const reviewRunKey = computed(() => stepReviewRunKey(task.sessionKey, task.taskId))

const reviewByStepId = computed<Record<string, StepReviewRecord>>(() => {
  const bucket = review.reviews.value[reviewRunKey.value]
  return bucket ?? {}
})

function onReview(stepId: string, verdict: StepReviewVerdict): void {
  review.setReview(reviewRunKey.value, stepId, verdict)
}

function onOpenArtifact(path: string): void {
  if (!path) return
  // 台账 RPC：裸 path 只允许工作区根目录内的普通文件（core W3.2 越界拒绝）。
  if (!rpc.supportsMethod('artifacts.open_in_system')) return
  void rpc.call<{ code?: number; message?: string }>('artifacts.open_in_system', { path })
    .then((result) => {
      if (typeof result.code === 'number' && result.code !== 0) {
        pushToast(`打开产物失败：${result.message || 'unknown'}。可在产物清单中手动复制路径后重试。`, { tone: 'danger' })
      }
    })
    .catch((e: unknown) => {
      // 打开失败不伪造成功，但必须让用户知道“这次没打开”——清单上的路径仍可手动复核。
      const reason = e instanceof Error ? e.message : String(e)
      pushToast(`打开产物失败：${reason}。可在产物清单中手动复制路径后重试。`, { tone: 'danger' })
    })
}

const reviewHint = computed(() => String(t('task.review.hint')))

/* ── 计划与长任务操控（此前 8 条 RPC 在界面上零入口）─────────────
 * 这里是任务工作区的「操作台」：计划拆解/落库、长任务暂停/续跑/检查点、
 * 中断任务回放/放弃。每条都调真实 RPC，结果如实回显，不伪造成功。 */
const planPrompt = ref('')
const planRunId = ref('')
const taskId = ref('')
const opsBusy = ref('')
const opsResult = ref('')

function effectiveTaskId(): string {
  return taskId.value.trim() || task.taskId || ''
}

/** 计划类动作：分析是只读预览，创建会落库（两者参数同形）。 */
async function planOp(method: 'plans.analyze' | 'plans.create') {
  const prompt = planPrompt.value.trim()
  if (!prompt || opsBusy.value) return
  opsBusy.value = method
  opsResult.value = ''
  try {
    const data = await rpc.call<Record<string, unknown>>(method, {
      prompt,
      ...(task.sessionKey ? { sessionKey: task.sessionKey } : {}),
    })
    // plans.* 的失败回执目前是 `{error: ...}`（无 ok/code），按契约变更另排；
    // 前端先同时认 `ok:false` 与 `error`，别把失败展示成成功格式。
    if (data?.ok === false || data?.error) {
      opsResult.value = `${method} 失败：${JSON.stringify(data).slice(0, 240)}`
      return
    }
    opsResult.value = `${method}: ${JSON.stringify(data).slice(0, 240)}`
  } catch (e) {
    opsResult.value = `${method} 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { opsBusy.value = '' }
}

async function planChecklist() {
  const runId = planRunId.value.trim()
  if (!runId || opsBusy.value) return
  opsBusy.value = 'plans.checklist'
  opsResult.value = ''
  try {
    const data = await rpc.call<Record<string, unknown>>('plans.checklist', {
      runId,
      ...(task.sessionKey ? { sessionKey: task.sessionKey } : {}),
    })
    // 同上：plans.checklist 失败回 `{error}`，先在前端认出来，别当成功展示。
    if (data?.ok === false || data?.error) {
      opsResult.value = `plans.checklist 失败：${JSON.stringify(data).slice(0, 240)}`
      return
    }
    opsResult.value = `plans.checklist: ${JSON.stringify(data).slice(0, 240)}`
  } catch (e) {
    opsResult.value = `plans.checklist 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { opsBusy.value = '' }
}

type TaskOp =
  | 'long_running.pause'
  | 'long_running.resume'
  | 'long_running.checkpoint'
  | 'tasks.checkpoint.replay'
  | 'tasks.checkpoint.abandon'

async function taskOp(method: TaskOp) {
  const id = effectiveTaskId()
  if (!id || opsBusy.value) return
  opsBusy.value = method
  opsResult.value = ''
  try {
    const data = await rpc.call<Record<string, unknown>>(method, { taskId: id })
    // `ok:false` 是后端明确拒绝（如 tasks.checkpoint.replay 的 TASK_REPLAY_UNSUPPORTED），
    // 不能和成功响应一样只把 JSON 摊出来，否则读起来像「已执行」。
    opsResult.value = data?.ok === false
      ? `${method} 失败：${JSON.stringify(data).slice(0, 240)}`
      : `${method}: ${JSON.stringify(data).slice(0, 240)}`
  } catch (e) {
    opsResult.value = `${method} 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { opsBusy.value = '' }
}
</script>

<template>
  <section class="task-view" role="region" :aria-label="viewLabel">
    <TaskHeader :status="task.status" @refresh="onRefresh" />
    <dl v-if="task.taskId || task.sessionKey" class="task-source">
      <template v-if="task.taskId"><dt>{{ t('memoryPage.agent.taskId') }}</dt><dd>{{ task.taskId }}</dd></template>
      <template v-if="task.sessionKey"><dt>{{ t('settings.memoryLayers.sessionKey') }}</dt><dd>{{ task.sessionKey }}</dd></template>
    </dl>
    <ModeImpactCard
      :mode-kind="modeKind"
      :mode-route="task.modeRoute"
      :strategy="task.strategy"
      :switch-error="switchError"
    />
    <DeliverableGateCard :gate="task.gate" />
    <StepList
      :steps="task.steps"
      :artifacts="task.artifacts"
      :reviews="reviewByStepId"
      @review="onReview"
      @open-artifact="onOpenArtifact"
    />
    <p v-if="task.steps.length" class="task-view__review-hint" role="note">{{ reviewHint }}</p>
    <p v-if="!hasContent" class="task-view__empty" role="status">{{ emptyLabel }}</p>

    <!-- 操作台：计划拆解/落库 + 长任务生命周期 + 中断检查点。 -->
    <section class="task-ops" data-testid="task-ops">
      <h2 class="task-ops__title">Plans · Long-running</h2>
      <div class="task-ops__row">
        <input v-model="planPrompt" class="task-ops__input" type="text" placeholder="prompt" aria-label="plans.analyze" :disabled="Boolean(opsBusy)" />
        <button type="button" :disabled="Boolean(opsBusy) || !planPrompt.trim()" @click="planOp('plans.analyze')">plans.analyze</button>
        <button type="button" :disabled="Boolean(opsBusy) || !planPrompt.trim()" @click="planOp('plans.create')">plans.create</button>
      </div>
      <div class="task-ops__row">
        <input v-model="planRunId" class="task-ops__input" type="text" placeholder="runId" aria-label="plans.checklist" :disabled="Boolean(opsBusy)" />
        <button type="button" :disabled="Boolean(opsBusy) || !planRunId.trim()" @click="planChecklist">plans.checklist</button>
      </div>
      <div class="task-ops__row">
        <input v-model="taskId" class="task-ops__input" type="text" :placeholder="task.taskId || 'taskId'" aria-label="taskId" :disabled="Boolean(opsBusy)" />
        <button type="button" :disabled="Boolean(opsBusy) || !effectiveTaskId()" @click="taskOp('long_running.pause')">pause</button>
        <button type="button" :disabled="Boolean(opsBusy) || !effectiveTaskId()" @click="taskOp('long_running.resume')">resume</button>
        <button type="button" :disabled="Boolean(opsBusy) || !effectiveTaskId()" @click="taskOp('long_running.checkpoint')">checkpoint</button>
        <button type="button" :disabled="Boolean(opsBusy) || !effectiveTaskId()" @click="taskOp('tasks.checkpoint.replay')">replay</button>
        <button type="button" :disabled="Boolean(opsBusy) || !effectiveTaskId()" @click="taskOp('tasks.checkpoint.abandon')">abandon</button>
      </div>
      <p v-if="opsResult" class="task-ops__result" role="status">{{ opsResult }}</p>
      <p v-else-if="opsBusy" class="task-ops__result" role="status">{{ opsBusy }} · {{ t('shared.loading') }}</p>
    </section>
  </section>
</template>

<style scoped>
.task-view {
  display: grid;
  align-content: start;
  gap: var(--sp-4);
  height: 100%;
  overflow: auto;
  padding: var(--sp-4);
  color: var(--text);
  background: var(--bg);
}
.task-view__empty { margin: 0; color: var(--text-muted); font-size: var(--fs-sm); }
.task-source { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: var(--sp-1) var(--sp-3); margin: 0; font-size: var(--fs-sm); }
.task-source dt { color: var(--text-muted); }
.task-source dd { margin: 0; font-family: var(--font-mono); overflow-wrap: anywhere; }
.task-view__review-hint { margin: 0; color: var(--text-muted); font-size: var(--fs-xs); }
.task-ops { display: grid; gap: var(--sp-2); padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-surface); }
.task-ops__title { margin: 0; font-size: var(--fs-sm); color: var(--text-muted); }
.task-ops__row { display: flex; flex-wrap: wrap; gap: var(--sp-2); align-items: center; }
.task-ops__input { flex: 1 1 200px; min-height: 36px; padding: 0 var(--sp-2); border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--bg-elevated); color: var(--text); }
.task-ops__row button { min-height: 36px; padding: 0 var(--sp-2); border: 1px solid var(--border); border-radius: var(--radius-sm); background: var(--bg-elevated); color: var(--text-muted); cursor: pointer; font-family: var(--font-mono); font-size: var(--fs-xs); }
.task-ops__row button:hover:not(:disabled) { background: var(--bg-hover); color: var(--text); }
.task-ops__row button:disabled { opacity: var(--state-disabled-opacity); cursor: not-allowed; }
.task-ops__result { margin: 0; color: var(--text-muted); font-size: var(--fs-xs); white-space: pre-wrap; word-break: break-word; }
@media (max-width: 640px) { .task-view { padding: var(--sp-3); } }
@media (prefers-reduced-motion: reduce) { .task-view * { transition: none !important; animation: none !important; } }
</style>
