import { ref } from 'vue'

/** 输入框里的结构化引用实体；kind + id 是稳定身份，label 只用于展示。 */
export interface ContextRefItem {
  /** file/folder/rule/session/artifact 为材料；skill/mcp/plugin 为本轮能力。 */
  kind: string
  id: string
  label: string
  description?: string
  path?: string
  /** 恢复草稿后目录核验失败：保留 chip 并明示，不静默丢弃。 */
  unavailable?: boolean
  unavailableReason?: string
}

const items = ref<ContextRefItem[]>([])
const CAPABILITY_KINDS = new Set(['skill', 'mcp', 'plugin'])
export type CapabilityRefItem = ContextRefItem & { kind: 'skill' | 'mcp' | 'plugin' }

export function useContextRefs() {
  return items
}

export function isCapabilityRef(item: ContextRefItem): item is CapabilityRefItem {
  return CAPABILITY_KINDS.has(item.kind)
}

export function addContextRef(item: ContextRefItem) {
  const dup = items.value.some((x) => x.kind === item.kind && x.id === item.id)
  if (!dup) items.value = [...items.value, { ...item, unavailable: false, unavailableReason: undefined }]
}

export function removeContextRef(kind: string, id: string) {
  items.value = items.value.filter((x) => !(x.kind === kind && x.id === id))
}

export function clearContextRefs() {
  items.value = []
}

/** 发送时快照，避免异步过程中用户继续增删导致负载与 UI 不一致。 */
export function snapshotContextRefs(): ContextRefItem[] {
  return items.value.filter(item => !item.unavailable).map((x) => ({ ...x }))
}

export function snapshotCapabilityRefs(): CapabilityRefItem[] {
  return snapshotContextRefs().filter(isCapabilityRef)
}

export function snapshotMaterialRefs(): ContextRefItem[] {
  return snapshotContextRefs().filter(item => !isCapabilityRef(item))
}
