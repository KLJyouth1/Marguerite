<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { useConfirm } from '@/composables/useConfirm'

/** M2-C6 持久任务队列面板：跨会话 Backlog 的排队 / 暂停 / 恢复 / 取消 / 执行。 */

interface QueueItem {
  id: string
  title: string
  goal: string
  mode: string
  session: string
  status: 'queued' | 'running' | 'paused' | 'completed' | 'failed' | 'cancelled'
  priority: number
  created_at_ms: number
  updated_at_ms: number
  error: string | null
}

const rpc = useRpcStore()
const { confirm } = useConfirm()
const { t } = useI18n()

const items = ref<QueueItem[]>([])
const loading = ref(false)
const error = ref<string | null>(null)
const message = ref<string | null>(null)

// 入队表单
const newTitle = ref('')
const newGoal = ref('')
const newPriority = ref(5)

const statusLabel = computed<Record<string, string>>(() => ({
  queued: t('settings.taskQueue.statusQueued'),
  running: t('settings.taskQueue.statusRunning'),
  paused: t('settings.taskQueue.statusPaused'),
  completed: t('settings.taskQueue.statusCompleted'),
  failed: t('settings.taskQueue.statusFailed'),
  cancelled: t('settings.taskQueue.statusCancelled'),
}))

// 后端 `queue.list` 按调度序返回（priority → created_at_ms → id，与 next_pending 同一排序键），
// 所以渲染序的第一个 queued 项就是调度器下一个要执行的任务 —— 这是真值，不是渲染假象。
const queuedItems = computed(() => items.value.filter(i => i.status === 'queued'))
const queuedIds = computed(() => queuedItems.value.map(i => i.id))
const nextQueuedId = computed<string | null>(() => queuedIds.value[0] ?? null)
const lastQueuedId = computed<string | null>(() => queuedIds.value[queuedIds.value.length - 1] ?? null)

const counts = computed(() => ({
  total: items.value.length,
  running: items.value.filter(i => i.status === 'running').length,
  paused: items.value.filter(i => i.status === 'paused').length,
  queued: items.value.filter(i => i.status === 'queued').length,
}))

// ── 拖拽调序（原生 HTML5 drag + 键盘可达，无第三方依赖）────────────────────
// 仅 Queued 行参与拖拽（它们构成完整的调度序集合，与后端 reorder 校验口径一致）。
// 拖拽只改「预览顺序」draftOrder，落定/键盘放下时一次性提交 queue.reorder；
// 后端持久化成功后再以 queue.list 回读真值，刷新/重启不丢。
const dragId = ref<string | null>(null)
const dragOverId = ref<string | null>(null)
const keyboardGrab = ref(false)
const draftOrder = ref<string[]>([])

const dragging = computed(() => dragId.value !== null)

// 渲染序：非拖拽时直接用后端调度序 items；拖拽中把 Queued 项按 draftOrder 预览重排，
// 非 Queued 项保持原位。这样落点提示（行高亮）与预览顺序一致，提交后回读真值。
const displayItems = computed<QueueItem[]>(() => {
  if (!dragging.value || draftOrder.value.length === 0) return items.value
  const byId = new Map(items.value.map(i => [i.id, i]))
  const queuedRank = new Map(draftOrder.value.map((id, idx) => [id, idx]))
  const queued = items.value
    .filter(i => i.status === 'queued')
    .slice()
    .sort((a, b) => (queuedRank.get(a.id) ?? 0) - (queuedRank.get(b.id) ?? 0))
  const it = queued[Symbol.iterator]()
  return items.value.map(i => (i.status === 'queued' ? byId.get(it.next().value!.id)! : i))
})

function startDraft() {
  draftOrder.value = [...queuedIds.value]
}

function onDragStart(it: QueueItem, e: DragEvent) {
  if (it.status !== 'queued') return
  dragId.value = it.id
  startDraft()
  if (e.dataTransfer) {
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('text/plain', it.id)
  }
}

function onDragOver(it: QueueItem, e: DragEvent) {
  if (!dragId.value || it.status !== 'queued') return
  e.preventDefault()
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
  if (dragOverId.value !== it.id) {
    dragOverId.value = it.id
    moveDraftTo(dragId.value, it.id)
  }
}

function moveDraftTo(sourceId: string, targetId: string) {
  const order = [...draftOrder.value]
  const from = order.indexOf(sourceId)
  const to = order.indexOf(targetId)
  if (from < 0 || to < 0 || from === to) return
  order.splice(from, 1)
  order.splice(to, 0, sourceId)
  draftOrder.value = order
}

function onDrop(it: QueueItem, e: DragEvent) {
  if (!dragId.value || it.status !== 'queued') return
  e.preventDefault()
  // dragover 已按落点把 draftOrder 排到目标位置；此处直接提交终局顺序，
  // 不再重复 moveDraftTo（否则源项已在目标前时会被再次 splice 到目标之后）。
  void commitReorder()
}

function onDragEnd() {
  // 未触发有效 drop 时（Esc / 拖出区域）只清理本地预览，不提交。
  if (dragId.value) cancelDrag()
}

function cancelDrag() {
  dragId.value = null
  dragOverId.value = null
  keyboardGrab.value = false
  draftOrder.value = []
}

async function commitReorder() {
  const ordered = [...draftOrder.value]
  const changed = ordered.join(',') !== queuedIds.value.join(',')
  cancelDrag()
  if (!changed) return
  error.value = null
  message.value = null
  try {
    const data = await rpc.call<{ ok: boolean; error?: string }>('queue.reorder', { ordered_ids: ordered })
    if (data.ok) message.value = t('settings.taskQueue.reordered')
    await refreshAfterOperation(data.ok ? null : data.error ?? t('settings.taskQueue.opFailed'))
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

// 键盘可达：焦点在拖拽手柄上时，空格起拖/放下、↑↓ 移动落点、Esc 取消。
function onHandleKeydown(it: QueueItem, e: KeyboardEvent) {
  if (it.status !== 'queued') return
  if (e.key === ' ' || e.key === 'Spacebar') {
    e.preventDefault()
    if (!keyboardGrab.value) {
      dragId.value = it.id
      keyboardGrab.value = true
      startDraft()
      message.value = t('settings.taskQueue.dragPickedUp', { title: it.title })
    } else {
      void commitReorder()
    }
    return
  }
  if (!keyboardGrab.value || dragId.value !== it.id) return
  if (e.key === 'Escape') {
    e.preventDefault()
    cancelDrag()
    message.value = t('settings.taskQueue.dragCancelled')
    return
  }
  if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    e.preventDefault()
    const order = [...draftOrder.value]
    const idx = order.indexOf(it.id)
    const swap = e.key === 'ArrowUp' ? idx - 1 : idx + 1
    if (idx < 0 || swap < 0 || swap >= order.length) return
    const neighbor = order[swap]!
    moveDraftTo(it.id, neighbor)
    const pos = draftOrder.value.indexOf(it.id) + 1
    message.value = t('settings.taskQueue.dragDropped', { title: it.title, pos })
  }
}

async function refresh() {
  loading.value = true
  error.value = null
  try {
    await rpc.waitForConnection()
    const data = await rpc.call<{ items: QueueItem[] }>('queue.list')
    items.value = data.items ?? []
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

async function refreshAfterOperation(failure: string | null) {
  await refresh()
  if (failure) error.value = failure
}

async function enqueue() {
  if (!newTitle.value.trim()) return
  error.value = null
  message.value = null
  try {
    const data = await rpc.call<{ ok: boolean; error?: string }>('queue.enqueue', {
      title: newTitle.value.trim(),
      goal: newGoal.value.trim() || newTitle.value.trim(),
      priority: newPriority.value,
    })
    if (!data.ok) {
      await refreshAfterOperation(data.error ?? t('settings.taskQueue.opFailed'))
      return
    }
    message.value = t('settings.taskQueue.enqueued')
    newTitle.value = ''
    newGoal.value = ''
    newPriority.value = 5
    await refresh()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

async function runOp(item: QueueItem, op: 'start' | 'pause' | 'resume' | 'cancel') {
  if (op === 'cancel') {
    const ok = await confirm({
      title: t('settings.taskQueue.cancelTitle'),
      body: t('settings.taskQueue.cancelBody', { title: item.title }),
      primaryLabel: t('settings.taskQueue.cancelConfirm'),
      primaryClass: 'btn--danger',
    })
    if (!ok) return
  }
  error.value = null
  message.value = null
  try {
    // 显式方法名（不用模板串）：静态契约扫描必须看得见这四个入口；
    // 旧写法 `queue.${op}` 让审计把它们误判成「仅测试引用」。
    const method = op === 'start'
      ? 'queue.start'
      : op === 'pause'
        ? 'queue.pause'
        : op === 'resume'
          ? 'queue.resume'
          : 'queue.cancel'
    const data = await rpc.call<{ ok: boolean; error?: string }>(method, { id: item.id })
    if (data.ok) {
      const key = op === 'start' ? 'doneStart' : op === 'pause' ? 'donePause' : op === 'resume' ? 'doneResume' : 'doneCancel'
      message.value = t(`settings.taskQueue.${key}`, { title: item.title })
    }
    await refreshAfterOperation(data.ok ? null : data.error ?? t('settings.taskQueue.opFailed'))
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

function fmtTime(ms: number): string {
  if (!ms) return '—'
  return new Date(ms).toISOString().slice(0, 19).replace('T', ' ')
}

async function moveStep(item: QueueItem, direction: 'up' | 'down') {
  // 队首没有再上移的空间、队尾没有再下移的空间：后端只会返回错误，直接不发请求。
  if (direction === 'up' ? item.id === nextQueuedId.value : item.id === lastQueuedId.value) return
  error.value = null
  message.value = null
  try {
    const data = await rpc.call<{ ok: boolean; error?: string }>('queue.move', {
      id: item.id,
      direction,
    })
    if (data.ok) {
      message.value = t(direction === 'up' ? 'settings.taskQueue.movedUp' : 'settings.taskQueue.movedDown', { title: item.title })
    }
    await refreshAfterOperation(data.ok ? null : data.error ?? t('settings.taskQueue.opFailed'))
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

onMounted(refresh)
</script>

<template>
  <section class="control-section">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('settings.taskQueue.title') }}</h3>
      <p class="control-section__desc">
        {{ t('settings.taskQueue.description', counts) }}
      </p>
    </div>

    <div class="control-row control-row--stack">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('settings.taskQueue.enqueueTitle') }}</span>
        <span class="control-row__desc">{{ t('settings.taskQueue.enqueueDesc') }}</span>
      </div>
      <div class="control-row__control queue-enqueue">
        <input v-model="newTitle" class="control-input" :placeholder="t('settings.taskQueue.titlePlaceholder')" :aria-label="t('settings.taskQueue.titleAria')" @keyup.enter="enqueue" />
        <input v-model="newGoal" class="control-input" :placeholder="t('settings.taskQueue.goalPlaceholder')" :aria-label="t('settings.taskQueue.goalAria')" @keyup.enter="enqueue" />
        <input v-model.number="newPriority" class="control-input control-input--narrow" type="number" min="1" max="9" :placeholder="t('settings.taskQueue.priorityPlaceholder')" :aria-label="t('settings.taskQueue.priorityAria')" />
        <button type="button" class="btn" :disabled="loading || !newTitle.trim()" @click="enqueue">{{ t('settings.taskQueue.enqueue') }}</button>
      </div>
    </div>

    <div v-if="error" class="queue-banner queue-banner--err" role="alert">{{ error }}</div>
    <div v-else-if="message" class="queue-banner queue-banner--ok" role="status">{{ message }}</div>

    <div class="queue-toolbar">
      <span class="queue-toolbar__count">{{ t('settings.taskQueue.countLabel', { count: counts.total }) }}</span>
      <button type="button" class="btn btn--ghost" :disabled="loading" @click="refresh">{{ t('settings.taskQueue.refresh') }}</button>
    </div>

    <div v-if="loading" class="queue-empty">{{ t('settings.taskQueue.loading') }}</div>
    <div v-else-if="items.length === 0" class="queue-empty">{{ t('settings.taskQueue.empty') }}</div>
    <p v-else class="queue-drag-hint">{{ t('settings.taskQueue.dragHint') }}</p>
    <table v-if="!loading && items.length > 0" class="queue-table">
      <thead>
        <tr>
          <th>{{ t('settings.taskQueue.colStatus') }}</th>
          <th>{{ t('settings.taskQueue.colTitle') }}</th>
          <th>{{ t('settings.taskQueue.colMode') }}</th>
          <th>{{ t('settings.taskQueue.colPriority') }}</th>
          <th>{{ t('settings.taskQueue.colCreated') }}</th>
          <th>{{ t('settings.taskQueue.colUpdated') }}</th>
          <th>{{ t('settings.taskQueue.colActions') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="it in displayItems"
          :key="it.id"
          :class="{
            'queue-row--drag-source': it.id === dragId,
            'queue-row--drop-target': it.id === dragOverId && it.id !== dragId,
            'queue-row--next': it.id === nextQueuedId,
          }"
          :draggable="it.status === 'queued'"
          @dragstart="onDragStart(it, $event)"
          @dragover="onDragOver(it, $event)"
          @drop="onDrop(it, $event)"
          @dragend="onDragEnd"
        >
          <td>
            <span class="queue-status" :class="'queue-status--' + it.status">{{ statusLabel[it.status] ?? it.status }}</span>
            <span
              v-if="it.id === nextQueuedId"
              class="queue-status queue-status--next"
              :title="t('settings.taskQueue.nextUpHint')"
            >{{ t('settings.taskQueue.nextUp') }}</span>
          </td>
          <td>
            <div class="queue-title">{{ it.title }}</div>
            <div v-if="it.goal && it.goal !== it.title" class="queue-goal">{{ it.goal }}</div>
            <div v-if="it.error" class="queue-error">{{ it.error }}</div>
          </td>
          <td>{{ it.mode }}</td>
          <td>{{ it.priority }}</td>
          <td>{{ fmtTime(it.created_at_ms) }}</td>
          <td>{{ fmtTime(it.updated_at_ms) }}</td>
          <td>
            <span v-if="it.status === 'queued' || it.status === 'paused'" class="queue-ops">
              <button
                v-if="it.status === 'queued'"
                type="button"
                class="btn btn--sm btn--ghost queue-drag-handle"
                :class="{ 'queue-drag-handle--grabbed': keyboardGrab && it.id === dragId }"
                :title="t('settings.taskQueue.dragHint')"
                :aria-label="t('settings.taskQueue.dragAria', { title: it.title })"
                :aria-pressed="keyboardGrab && it.id === dragId ? 'true' : 'false'"
                @keydown="onHandleKeydown(it, $event)"
              >⠿</button>
              <button v-if="it.status === 'paused'" type="button" class="btn btn--sm" @click="runOp(it, 'resume')">{{ t('settings.taskQueue.opResume') }}</button>
              <button v-if="it.status === 'queued'" type="button" class="btn btn--sm" @click="runOp(it, 'start')">{{ t('settings.taskQueue.opStart') }}</button>
              <button v-if="it.status === 'queued'" type="button" class="btn btn--sm btn--ghost" :disabled="it.id === nextQueuedId" :title="t('settings.taskQueue.upTitle')" :aria-label="t('settings.taskQueue.upAria')" @click="moveStep(it, 'up')">↑</button>
              <button v-if="it.status === 'queued'" type="button" class="btn btn--sm btn--ghost" :disabled="it.id === lastQueuedId" :title="t('settings.taskQueue.downTitle')" :aria-label="t('settings.taskQueue.downAria')" @click="moveStep(it, 'down')">↓</button>
              <button type="button" class="btn btn--sm btn--ghost" @click="runOp(it, 'cancel')">{{ t('settings.taskQueue.opCancel') }}</button>
            </span>
            <button v-else-if="it.status === 'running'" type="button" class="btn btn--sm btn--ghost" @click="runOp(it, 'pause')">{{ t('settings.taskQueue.opPause') }}</button>
            <span v-else class="queue-dim">—</span>
          </td>
        </tr>
      </tbody>
    </table>
  </section>
</template>

<style scoped>
.queue-enqueue {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.queue-banner {
  border-radius: var(--radius-sm);
  font-size: var(--fs-sm);
  margin: var(--sp-2) 0;
  padding: var(--sp-2) var(--sp-3);
}
.queue-banner--err { background: color-mix(in srgb, var(--danger) 15%, var(--bg-surface)); color: var(--danger); }
.queue-banner--ok { background: color-mix(in srgb, var(--ok) 15%, var(--bg-surface)); color: var(--ok); }
.queue-toolbar {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  justify-content: flex-end;
  margin: var(--sp-2) 0;
}
.queue-toolbar__count {
  color: var(--text-dim);
  flex: 1;
  font-size: var(--fs-sm);
}
.queue-empty {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  padding: var(--sp-4) 0;
}
.queue-table {
  border-collapse: collapse;
  font-size: var(--fs-sm);
  width: 100%;
}
.queue-table th,
.queue-table td {
  border-bottom: 1px solid var(--hairline, var(--border));
  padding: var(--sp-2);
  text-align: left;
  vertical-align: top;
}
.queue-title { font-weight: 600; }
.queue-goal { color: var(--text-muted); font-size: var(--fs-xs); }
.queue-error { color: var(--danger); font-size: var(--fs-xs); }
.queue-status {
  border-radius: var(--radius-sm);
  display: inline-block;
  font-size: var(--fs-xs);
  font-weight: 600;
  padding: 2px var(--sp-2);
  white-space: nowrap;
}
.queue-status--queued { background: color-mix(in srgb, var(--info) 18%, var(--bg-surface)); color: var(--info); }
.queue-status--running { background: color-mix(in srgb, var(--accent) 20%, var(--bg-surface)); color: var(--accent); }
.queue-status--paused { background: color-mix(in srgb, var(--warn) 18%, var(--bg-surface)); color: var(--warn); }
.queue-status--completed { background: color-mix(in srgb, var(--ok) 18%, var(--bg-surface)); color: var(--ok); }
.queue-status--failed { background: color-mix(in srgb, var(--danger) 18%, var(--bg-surface)); color: var(--danger); }
.queue-status--cancelled { background: color-mix(in srgb, var(--text-dim) 25%, var(--bg-surface)); color: var(--text-dim); }
.queue-status--next {
  background: color-mix(in srgb, var(--ok) 18%, var(--bg-surface));
  color: var(--ok);
  margin-left: var(--sp-1);
}
.queue-ops { display: inline-flex; gap: var(--sp-1); }
.queue-dim { color: var(--text-dim); }
.queue-drag-hint {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: var(--sp-1) 0;
}
.queue-row--next {
  background: color-mix(in srgb, var(--accent) 5%, var(--bg-surface));
}
.queue-row--drag-source {
  opacity: 0.55;
}
.queue-row--drop-target {
  outline: 2px dashed var(--accent);
  outline-offset: -2px;
}
.queue-row--drag-source,
.queue-row--drop-target {
  cursor: grab;
}
.queue-drag-handle {
  cursor: grab;
  letter-spacing: 0;
  padding: 2px var(--sp-2);
}
.queue-drag-handle--grabbed {
  background: color-mix(in srgb, var(--accent) 22%, var(--bg-surface));
  color: var(--accent);
  cursor: grabbing;
}
</style>
