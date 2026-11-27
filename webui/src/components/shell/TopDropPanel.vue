<!--
  顶部下拉：通知 / 审批 / 系统状态（M2）。

  语义：**非模态**下拉（`role="dialog"`，不设 `aria-modal`），只占对话列左侧，
  不覆盖顶栏、底栏或右槽；打开时把焦点移入面板，Esc/外点关闭后由 App 还给
  顶栏触发按钮。层级只用 `--layer-drawer`，不写裸 z-index。

  互斥见 `stores/shellLayout.ts`：打开时关闭底部上拉面板与右槽；打开右槽或
  底部面板时本下拉自动关闭。
-->
<template>
  <Transition name="shell-top-drop">
    <div
      v-if="open"
      id="shell-top-drop-panel"
      ref="panelRef"
      class="shell-top-drop"
      role="dialog"
      data-modal="false"
      :aria-label="copy.sheet.topTitle"
      data-testid="top-drop-panel"
      tabindex="-1"
    >
      <header class="shell-top-drop__head">
        <div class="shell-top-drop__identity">
          <Icon name="listChecks" :size="16" aria-hidden="true" />
          <strong>{{ copy.sheet.topTitle }}</strong>
        </div>
        <span class="shell-top-drop__spacer" />
        <span v-if="shortcutHint" class="shell-top-drop__hint">{{ shortcutHint }}</span>
        <button
          type="button"
          class="shell-top-drop__close"
          :aria-label="copy.sheet.topClose"
          data-testid="top-drop-close"
          @click="emit('close')"
        >
          <Icon name="x" :size="14" aria-hidden="true" />
        </button>
      </header>

      <div class="shell-top-drop__body">
        <section class="shell-top-drop__section" :aria-label="copy.sheet.topStatus">
          <h3 class="shell-top-drop__title">{{ copy.sheet.topStatus }}</h3>
          <dl class="shell-top-drop__status">
            <div class="shell-top-drop__row">
              <dt>{{ copy.sheet.topConnection }}</dt>
              <dd class="shell-top-drop__value">
                <i class="shell-top-drop__dot" :class="`is-${connection}`" aria-hidden="true" />
                {{ connectionLabel }}
              </dd>
            </div>
            <div class="shell-top-drop__row">
              <dt>{{ copy.sheet.topModel }}</dt>
              <dd class="shell-top-drop__value">{{ modelLabel }}</dd>
            </div>
            <div class="shell-top-drop__row">
              <dt>{{ copy.sheet.topRunning }}</dt>
              <dd class="shell-top-drop__value">{{ runningLabel }}</dd>
            </div>
            <div v-if="project" class="shell-top-drop__row">
              <dt>{{ copy.sheet.topProject }}</dt>
              <dd class="shell-top-drop__value">{{ project }}</dd>
            </div>
            <div v-if="branch" class="shell-top-drop__row">
              <dt>{{ copy.sheet.topBranch }}</dt>
              <dd class="shell-top-drop__value">{{ branch }}</dd>
            </div>
          </dl>
        </section>

        <section class="shell-top-drop__section" :aria-label="copy.sheet.topApprovals">
          <h3 class="shell-top-drop__title">
            {{ copy.sheet.topApprovals }}
            <span v-if="approvalsCount > 0" class="shell-top-drop__count">{{ approvalsCount }}</span>
          </h3>
          <p v-if="approvals.length === 0" class="shell-top-drop__empty">
            {{ copy.sheet.topNoApprovals }}
          </p>
          <ul v-else class="shell-top-drop__list" data-testid="top-drop-approvals">
            <li v-for="approval in approvals" :key="approval.approvalId" class="shell-top-drop__approval">
              <div class="shell-top-drop__approval-copy">
                <strong>{{ approval.tool }}</strong>
                <span>{{ approval.command }}</span>
              </div>
              <button
                type="button"
                class="shell-top-drop__action"
                :data-testid="`top-drop-approval-${approval.approvalId}`"
                @click="emit('open-approval', approval)"
              >{{ copy.sheet.topOpenApproval }}</button>
            </li>
          </ul>
        </section>

        <section class="shell-top-drop__section" :aria-label="copy.sheet.topNotifications">
          <h3 class="shell-top-drop__title">{{ copy.sheet.topNotifications }}</h3>
          <p v-if="notifications.length === 0" class="shell-top-drop__empty">
            {{ copy.sheet.topNoNotifications }}
          </p>
          <ul v-else class="shell-top-drop__notices" data-testid="top-drop-notices">
            <li v-for="notice in notifications" :key="notice.id" class="shell-top-drop__notice">
              <i class="shell-top-drop__dot" :class="`is-${notice.tone}`" aria-hidden="true" />
              <span>{{ notice.text }}</span>
            </li>
          </ul>
        </section>
      </div>

      <footer class="shell-top-drop__foot">
        <button
          type="button"
          class="shell-top-drop__footer-action"
          data-testid="top-drop-open-sessions"
          @click="emit('open-sessions')"
        >{{ copy.sheet.topOpenSessions }}</button>
        <button
          type="button"
          class="shell-top-drop__footer-action"
          data-testid="top-drop-open-connection"
          @click="emit('open-connection')"
        >{{ copy.sheet.topConnection }}</button>
      </footer>
    </div>
  </Transition>
</template>

<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from 'vue'
import Icon from '@/components/Icon.vue'
import { useShellCopy, fillCopy, type ShellConnectionState } from '@/composables/shell/shellCopy'
import type { PendingApproval } from '@/stores/app'

const props = withDefaults(defineProps<{
  open: boolean
  connection?: ShellConnectionState
  model?: string | null
  runningCount?: number | null
  approvalCount?: number | null
  sidecarOfflineApprovals?: number
  project?: string
  branch?: string
  approvals?: readonly PendingApproval[]
  shortcutHint?: string
}>(), {
  connection: 'ready',
  model: null,
  runningCount: 0,
  approvalCount: 0,
  sidecarOfflineApprovals: 0,
  project: '',
  branch: '',
  approvals: () => [],
  shortcutHint: '',
})

const emit = defineEmits<{
  close: []
  'open-approval': [approval: PendingApproval]
  'open-sessions': []
  'open-connection': []
}>()

const copy = useShellCopy()
const panelRef = ref<HTMLElement | null>(null)

function normalizeCount(value: number | null | undefined): number {
  return Number.isFinite(value) ? Math.max(0, Math.trunc(value as number)) : 0
}

const approvalsCount = computed(() => normalizeCount(props.approvalCount))
const running = computed(() => normalizeCount(props.runningCount))
const connectionLabel = computed(() => copy.value.status.connection[props.connection])
const modelLabel = computed(() => props.model?.trim() || '—')
const runningLabel = computed(() => fillCopy(copy.value.status.running, { count: running.value }))
const offline = computed(() => normalizeCount(props.sidecarOfflineApprovals))

const notifications = computed(() => {
  const rows: Array<{ id: string; tone: string; text: string }> = []
  if (offline.value > 0) {
    rows.push({
      id: 'sidecar-offline',
      tone: 'not_ready',
      text: fillCopy(copy.value.sheet.topOfflineApprovals, { count: offline.value }),
    })
  }
  if (props.connection !== 'ready') {
    rows.push({
      id: 'connection',
      tone: props.connection,
      text: props.connection === 'preview_only'
        // 「预览后端」不是「未就绪」：这条也不许写成故障口吻。
        ? fillCopy(copy.value.sheet.topPreviewBackend, { state: connectionLabel.value })
        : fillCopy(copy.value.sheet.topConnectionNotReady, {
          state: connectionLabel.value,
        }),
    })
  }
  if (running.value > 0) {
    rows.push({
      id: 'running',
      tone: 'running',
      text: fillCopy(copy.value.sheet.topRunningNotice, { count: running.value }),
    })
  }
  return rows
})

function onDocumentPointerDown(event: PointerEvent) {
  if (!props.open) return
  const target = event.target
  if (!(target instanceof Node)) return
  if (panelRef.value?.contains(target)) return
  // 触发按钮自己负责 toggle；外点只关下拉，避免同一次点击“先关后开”。
  if ((target as Element).closest?.('[data-testid="topbar-dropdown-trigger"]')) return
  emit('close')
}

function onDocumentKeydown(event: KeyboardEvent) {
  if (!props.open) return
  if (event.key !== 'Escape') return
  event.preventDefault()
  event.stopPropagation()
  emit('close')
}

watch(() => props.open, async (open) => {
  if (!open) return
  await nextTick()
  panelRef.value?.focus()
}, { immediate: true })

if (typeof document !== 'undefined') {
  document.addEventListener('pointerdown', onDocumentPointerDown, true)
  document.addEventListener('keydown', onDocumentKeydown, true)
}
onUnmounted(() => {
  document.removeEventListener('pointerdown', onDocumentPointerDown, true)
  document.removeEventListener('keydown', onDocumentKeydown, true)
})
</script>

<style scoped>
/* 左对齐对话列，宽 420 上限：即使右槽仍开着也不会压过去；本组件的互斥
   规则还会在打开时先让右槽退场。 */
.shell-top-drop {
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-panel);
  box-shadow: var(--shadow-xl);
  box-sizing: border-box;
  color: var(--text);
  display: flex;
  flex-direction: column;
  /* 面板由右侧“通知与状态”按钮触发，必须锚在触发器的同一侧。
     旧写法 left:12px 会把面板甩到顶栏最左侧（x≈272），与被点按钮
     相距一千多像素，用户会以为点错了东西。 */
  left: auto;
  right: 12px;
  max-height: calc(100vh - var(--shell-topbar-h, 48px) - 120px);
  overflow: hidden;
  position: absolute;
  top: calc(var(--shell-topbar-h, 48px) + 16px);
  width: min(420px, calc(100% - 24px));
  z-index: var(--layer-drawer);
}

.shell-top-drop:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.shell-top-drop__head {
  align-items: center;
  border-bottom: 1px solid var(--hairline);
  display: flex;
  flex: 0 0 38px;
  gap: var(--sp-2);
  min-width: 0;
  padding: 0 var(--sp-3);
}

.shell-top-drop__identity {
  align-items: center;
  color: var(--text-muted);
  display: flex;
  gap: var(--sp-2);
  min-width: 0;
}

.shell-top-drop__identity strong {
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 600;
  white-space: nowrap;
}

.shell-top-drop__spacer {
  flex: 1 1 auto;
}

.shell-top-drop__hint {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  white-space: nowrap;
}

.shell-top-drop__close {
  align-items: center;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-grid;
  height: 28px;
  place-items: center;
  width: 28px;
}

.shell-top-drop__close:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.shell-top-drop__close:focus-visible,
.shell-top-drop__action:focus-visible,
.shell-top-drop__footer-action:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.shell-top-drop__body {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-2) var(--sp-3);
}

.shell-top-drop__section {
  border-bottom: 1px solid var(--hairline);
  padding: var(--sp-2) 0;
}

.shell-top-drop__section:last-child {
  border-bottom: 0;
}

.shell-top-drop__title {
  align-items: center;
  color: var(--text-muted);
  display: flex;
  font-size: var(--fs-xs);
  font-weight: 600;
  gap: var(--sp-2);
  margin: 0 0 var(--sp-2);
}

.shell-top-drop__count {
  background: var(--danger);
  border-radius: var(--radius-pill);
  color: var(--bg);
  display: inline-grid;
  font-size: var(--fs-2xs);
  font-weight: 700;
  height: 16px;
  min-width: 24px;
  padding: 0 var(--sp-1);
  place-items: center;
}

.shell-top-drop__status {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin: 0;
}

.shell-top-drop__row {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
  justify-content: space-between;
  min-width: 0;
}

.shell-top-drop__row dt {
  color: var(--text-dim);
  flex: 0 0 auto;
  font-size: var(--fs-2xs);
  margin: 0;
}

.shell-top-drop__value {
  align-items: center;
  color: var(--text);
  display: inline-flex;
  font-size: var(--fs-2xs);
  gap: 5px;
  justify-content: flex-end;
  margin: 0;
  min-width: 0;
  overflow: hidden;
  text-align: right;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.shell-top-drop__dot {
  background: var(--text-dim);
  border-radius: var(--radius-pill);
  flex: 0 0 auto;
  height: 6px;
  width: 6px;
}

.shell-top-drop__dot.is-ready {
  background: var(--ok);
}

.shell-top-drop__dot.is-connecting,
.shell-top-drop__dot.is-not_ready {
  background: var(--warn);
}

.shell-top-drop__dot.is-preview_only {
  background: var(--accent);
}

.shell-top-drop__dot.is-disconnected {
  background: var(--danger);
}

.shell-top-drop__dot.is-running {
  background: var(--info);
}

.shell-top-drop__empty {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  margin: 0;
}

.shell-top-drop__list,
.shell-top-drop__notices {
  display: flex;
  flex-direction: column;
  gap: 4px;
  list-style: none;
  margin: 0;
  padding: 0;
}

.shell-top-drop__approval {
  align-items: center;
  background: var(--bg-surface-2);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  display: flex;
  gap: var(--sp-2);
  min-width: 0;
  padding: 6px var(--sp-2);
}

.shell-top-drop__approval-copy {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.shell-top-drop__approval-copy strong {
  color: var(--text);
  font-size: var(--fs-2xs);
  font-weight: 600;
}

.shell-top-drop__approval-copy span {
  color: var(--text-dim);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.shell-top-drop__action {
  background: var(--accent-deep);
  border: 0;
  border-radius: var(--radius-pill);
  color: var(--text);
  cursor: pointer;
  flex: 0 0 auto;
  font-size: var(--fs-2xs);
  min-height: 26px;
  padding: 0 var(--sp-2);
}

.shell-top-drop__action:hover {
  background: color-mix(in srgb, var(--accent-deep) 80%, var(--accent));
}

.shell-top-drop__notice {
  align-items: center;
  color: var(--text-muted);
  display: flex;
  font-size: var(--fs-2xs);
  gap: var(--sp-2);
  min-width: 0;
}

.shell-top-drop__notice span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.shell-top-drop__foot {
  border-top: 1px solid var(--hairline);
  display: flex;
  flex: 0 0 auto;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
}

.shell-top-drop__footer-action {
  background: var(--bg-surface-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  cursor: pointer;
  font-size: var(--fs-2xs);
  min-height: 28px;
  padding: 0 var(--sp-2);
}

.shell-top-drop__footer-action:hover {
  background: var(--bg-hover);
  color: var(--text);
}

/* 向下 6px 进入，起点更低，不会压到顶栏。 */
.shell-top-drop-enter-active,
.shell-top-drop-leave-active {
  transition: opacity var(--dur-base) var(--ease-standard),
              transform var(--dur-enter) var(--ease-out);
}

.shell-top-drop-enter-from,
.shell-top-drop-leave-to {
  opacity: 0;
  transform: translateY(6px);
}

@media (max-width: 767.98px) {
  .shell-top-drop__hint {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .shell-top-drop-enter-active,
  .shell-top-drop-leave-active {
    transition: none;
  }
  .shell-top-drop-enter-from,
  .shell-top-drop-leave-to {
    transform: none;
  }
}
</style>
