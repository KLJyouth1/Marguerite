<!-- P2·E 能力组合面板：只做「能力勾选」。
     3×3 档位矩阵已经由输入框旁「模式」弹层（ChatComposerPresets → ModeMatrix）承担，
     此处再画一遍会让同一份 USER_MODE_META 出现两个可写副本 —— 实测两个面板内容完全重复。
     这里保留一行只读的「当前模式」，告诉用户档位在哪里改。 -->
<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import Icon from '@/components/Icon.vue'
import { useI18n } from 'vue-i18n'
import { USER_MODE_META } from '@/stores/activeMode'
import { useRpcStore } from '@/stores/rpc'
import { CAPABILITY_GROUPS } from '@/composables/chat/orchestration'

const props = defineProps<{
  open: boolean
  modeKey: string
  capabilities: string[]
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  'update:capabilities': [value: string[]]
}>()

const { t } = useI18n()

const currentMeta = computed(() => USER_MODE_META[props.modeKey])

/** `mode.capabilities` 的只读投影：由后端按真实 ModeKind 解析出「可触达 / 需确认」。 */
interface ModeCapabilityProjection {
  mode: string
  label: string
  enabledToolGroups: string[]
  requiresConfirmation: string[]
  notes: string
  mismatch?: string | null
}
interface ModeCapabilityReply {
  ok?: boolean
  profile?: ModeCapabilityProjection
  error?: string
}

const rpc = useRpcStore()
const projection = ref<ModeCapabilityProjection | null>(null)
const projectionPending = ref(false)

/** 3×3 矩阵里 plan 档就是 ModeKind::Plan，其余执行档归 Agent；编排形态不在此面板。 */
const projectionMode = computed(() => (currentMeta.value?.working === 'plan' ? 'plan' : 'agent'))

async function loadProjection() {
  const mode = projectionMode.value
  if (projectionPending.value) return
  projectionPending.value = true
  try {
    const reply = await rpc.call<ModeCapabilityReply>('mode.capabilities', { mode })
    // 档位可能在请求途中被切走：只接受与当前口径一致的回复，避免旧结果覆盖新档位。
    if (projectionMode.value === mode && reply?.ok !== false) {
      projection.value = reply?.profile ?? null
    }
  } catch {
    if (projectionMode.value === mode) projection.value = null
  } finally {
    projectionPending.value = false
  }
}

watch(
  () => [props.open, projectionMode.value] as const,
  ([open]) => {
    if (open) void loadProjection()
  },
  { immediate: true },
)

const allIds = CAPABILITY_GROUPS.flatMap((group) => group.items.map((item) => item.id))
const selectedCount = computed(
  () => allIds.filter((id) => props.capabilities.includes(id)).length,
)
const allSelected = computed(
  () => allIds.length > 0 && allIds.every((id) => props.capabilities.includes(id)),
)

function groupIds(group: (typeof CAPABILITY_GROUPS)[number]): string[] {
  return group.items.map((item) => item.id)
}
function groupSelectedCount(group: (typeof CAPABILITY_GROUPS)[number]): number {
  return groupIds(group).filter((id) => props.capabilities.includes(id)).length
}
function groupAllSelected(group: (typeof CAPABILITY_GROUPS)[number]): boolean {
  const ids = groupIds(group)
  return ids.length > 0 && ids.every((id) => props.capabilities.includes(id))
}

function toggleCapability(id: string) {
  const set = new Set(props.capabilities)
  if (set.has(id)) set.delete(id)
  else set.add(id)
  emit('update:capabilities', [...set])
}

/** 分组标题一键：本组已全选则整组移除，否则补齐本组全部 id（保留其他组的选择）。 */
function toggleGroup(group: (typeof CAPABILITY_GROUPS)[number]) {
  const ids = groupIds(group)
  const set = new Set(props.capabilities)
  if (ids.every((id) => set.has(id))) {
    ids.forEach((id) => set.delete(id))
  } else {
    ids.forEach((id) => set.add(id))
  }
  emit('update:capabilities', [...set])
}

/** 顶部批量：全选补齐所有组；已是全选则清空。 */
function toggleAll() {
  if (allSelected.value) {
    emit('update:capabilities', [])
    return
  }
  const set = new Set(props.capabilities)
  allIds.forEach((id) => set.add(id))
  emit('update:capabilities', [...set])
}

function clearAll() {
  emit('update:capabilities', [])
}
</script>

<template>
  <div v-if="open" class="orch-popover orch-mode" role="dialog" :aria-label="t('chat.orchestration.capabilitiesTitle')">
    <div class="orch-popover__head">
      <Icon name="capabilities" :size="14" />
      <span class="orch-popover__title">{{ t('chat.orchestration.capabilitiesTitle') }}</span>
      <span class="orch-popover__count">
        {{ t('chat.orchestration.teamSelected', { n: selectedCount }) }}
      </span>
    </div>
    <div class="orch-popover__body">
      <div class="orch-mode__bulk">
        <button
          type="button"
          class="orch-mode__bulk-btn"
          :disabled="allSelected"
          @click="toggleAll"
        >
          {{ t('contextMenu.selectAll') }}
        </button>
        <button
          type="button"
          class="orch-mode__bulk-btn"
          :disabled="capabilities.length === 0"
          @click="clearAll"
        >
          {{ t('chat.orchestration.teamClear') }}
        </button>
      </div>

      <p class="orch-mode__current">
        <span class="orch-mode__current-label">{{ t('chat.presets.label') }}</span>
        {{ currentMeta?.label || t('chat.orchestration.modeNone') }}
      </p>

      <p v-if="projection" class="orch-mode__projection">
        {{ t('chat.orchestration.modeProjectionEnabled', { n: projection.enabledToolGroups.length }) }}
        <template v-if="projection.requiresConfirmation.length">
          ·
          {{ t('chat.orchestration.modeProjectionConfirm', { n: projection.requiresConfirmation.length }) }}
        </template>
      </p>

      <!-- 空数组是后端真实语义「未选择任何能力组」，不在挂载时自动补成全选，避免语义漂移。 -->
      <div v-if="capabilities.length === 0" class="orch-mode__empty">
        <span class="orch-mode__empty-text">
          {{ t('chat.orchestration.capabilitiesTitle') }} ·
          {{ t('chat.orchestration.teamSelected', { n: 0 }) }}
        </span>
        <button type="button" class="orch-mode__empty-action" @click="toggleAll">
          {{ t('contextMenu.selectAll') }}
        </button>
      </div>

      <div
        v-for="group in CAPABILITY_GROUPS"
        :key="group.id"
        class="orch-mode__group"
      >
        <button
          type="button"
          class="orch-mode__group-title"
          :class="{ 'is-on': groupAllSelected(group) }"
          :aria-pressed="groupAllSelected(group) ? 'true' : 'false'"
          :aria-label="`${group.label} - ${groupAllSelected(group) ? t('chat.orchestration.teamClear') : t('contextMenu.selectAll')}`"
          @click="toggleGroup(group)"
        >
          <Icon :name="group.icon" :size="12" />
          <span class="orch-mode__group-label">{{ group.label }}</span>
          <span class="orch-mode__group-count">
            {{ groupSelectedCount(group) }}/{{ group.items.length }}
          </span>
          <span class="orch-mode__group-toggle">
            {{ groupAllSelected(group) ? t('chat.orchestration.teamClear') : t('contextMenu.selectAll') }}
          </span>
        </button>
        <div class="orch-mode__group-items">
          <button
            v-for="item in group.items"
            :key="item.id"
            type="button"
            class="orch-mode__cap"
            :class="{ 'is-on': capabilities.includes(item.id) }"
            :aria-pressed="capabilities.includes(item.id) ? 'true' : 'false'"
            @click="toggleCapability(item.id)"
          >
            <span class="orch-mode__cap-check" aria-hidden="true">
              <Icon v-if="capabilities.includes(item.id)" name="check" :size="11" />
            </span>
            {{ item.label }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.orch-popover {
  position: absolute;
  right: 0;
  bottom: calc(100% + 6px);
  width: min(320px, calc(100vw - 32px));
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-xl);
  z-index: 40;
  overflow: hidden;
}
.orch-popover__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--border);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-weight: 700;
  letter-spacing: 0.02em;
}
.orch-popover__body {
  padding: var(--sp-3) var(--sp-3) var(--sp-3);
  /* 能力分组较多，高度跟随可用空间并允许滚动，避免看起来像坏掉的半截面板。 */
  max-height: min(520px, calc(100dvh - 14rem));
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  scrollbar-color: var(--border-strong) transparent;
}
.orch-popover__title {
  flex: 1;
  min-width: 0;
}
.orch-popover__count {
  color: var(--text-dim);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}
.orch-mode__bulk {
  display: flex;
  gap: var(--sp-2);
  margin: 0 0 var(--sp-2);
}
.orch-mode__bulk-btn,
.orch-mode__empty-action {
  padding: 3px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
  transition:
    border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
}
.orch-mode__bulk-btn:hover:not(:disabled),
.orch-mode__bulk-btn:focus-visible,
.orch-mode__empty-action:hover,
.orch-mode__empty-action:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  background: var(--bg-hover);
  color: var(--text);
}
.orch-mode__bulk-btn:disabled {
  opacity: 0.4;
  cursor: default;
}
.orch-mode__empty {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  margin: 0 0 var(--sp-3);
  padding: var(--sp-2) var(--sp-2);
  border: 1px dashed var(--border-strong);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg-surface) 60%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.orch-mode__empty-text {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.orch-mode__empty-action {
  flex: none;
}
.orch-mode__current {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  margin: 0 0 var(--sp-3);
  padding-bottom: var(--sp-2);
  border-bottom: 1px solid var(--border);
  color: var(--text);
  font-size: var(--fs-xs);
}
.orch-mode__current-label {
  color: var(--text-dim);
  font-weight: 600;
}
.orch-mode__projection {
  margin: -4px 0 10px;
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.orch-mode__group + .orch-mode__group {
  margin-top: var(--sp-2);
}
.orch-mode__group-title {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  width: 100%;
  margin: 0 0 var(--sp-1);
  padding: 2px 4px;
  border: 1px solid transparent;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  text-align: left;
  cursor: pointer;
  transition:
    border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
}
.orch-mode__group-title:hover,
.orch-mode__group-title:focus-visible {
  outline: 0;
  border-color: var(--border);
  background: var(--bg-hover);
  color: var(--text);
}
.orch-mode__group-title.is-on {
  color: var(--text);
}
.orch-mode__group-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.orch-mode__group-count {
  flex: none;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.orch-mode__group-toggle {
  flex: none;
  color: var(--accent);
  font-weight: 500;
  white-space: nowrap;
}
.orch-mode__group-items {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.orch-mode__cap {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
  transition:
    border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
}
.orch-mode__cap:hover,
.orch-mode__cap:focus-visible {
  outline: 0;
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  background: var(--bg-hover);
}
.orch-mode__cap.is-on {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  color: var(--text);
}
.orch-mode__cap-check {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 13px;
  height: 13px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-xs);
  color: var(--accent);
}
.orch-mode__cap.is-on .orch-mode__cap-check {
  border-color: var(--accent);
  background: var(--accent);
  color: var(--bg-surface);
}
</style>