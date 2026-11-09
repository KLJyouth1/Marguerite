import type { LineCatalog, LineSpec } from '@/composables/line/types'
import type { ToolRow } from './install'

export interface WorkflowAdapter {
  getSpec(): LineSpec
  setSpec(next: LineSpec): void
  getCatalog(): LineCatalog
  getRevision(): number
}

export interface ScriptAdapter {
  getPath(): string
  getValue(): string
  setValue(next: string): void
  getRevision(): number
  isReadonly(): boolean
}

export interface WorkflowSelectionState {
  query: string
  source: 'all' | 'builtin' | 'mcp'
  status: 'all' | 'enabled' | 'disabled'
  activeTool: ToolRow | null
}

export interface WorkflowSelectionAdapter {
  getState(): WorkflowSelectionState
  setState(next: WorkflowSelectionState): Promise<{ selected: string | null; matched: number }>
}

export interface PreferenceAdapter {
  getRange(): string
  getCurrency(): string
  setRange(value: string): void
  setCurrency(value: string): void
}

class AdapterSlot<T> {
  private nextId = 0
  private readonly items: Array<{ id: number; adapter: T }> = []

  add(adapter: T): number {
    const id = this.nextId++
    this.items.push({ id, adapter })
    return id
  }

  remove(id: number): void {
    const index = this.items.findIndex(item => item.id === id)
    if (index >= 0) this.items.splice(index, 1)
  }

  current(): T | undefined {
    return this.items[this.items.length - 1]?.adapter
  }
}

const workflow = new AdapterSlot<WorkflowAdapter>()
const script = new AdapterSlot<ScriptAdapter>()
const selection = new AdapterSlot<WorkflowSelectionAdapter>()
const preference = new AdapterSlot<PreferenceAdapter>()

export function registerWorkflowAdapter(adapter: WorkflowAdapter): () => void {
  const id = workflow.add(adapter)
  return () => workflow.remove(id)
}

export function registerScriptAdapter(adapter: ScriptAdapter): () => void {
  const id = script.add(adapter)
  return () => script.remove(id)
}

export function registerWorkflowSelectionAdapter(adapter: WorkflowSelectionAdapter): () => void {
  const id = selection.add(adapter)
  return () => selection.remove(id)
}

export function registerPreferenceAdapter(adapter: PreferenceAdapter): () => void {
  const id = preference.add(adapter)
  return () => preference.remove(id)
}

export function currentWorkflow(): WorkflowAdapter {
  const adapter = workflow.current()
  if (!adapter) throw new Error('UI_CLIENT_UNAVAILABLE: 没有活动 LineComposer')
  return adapter
}

export function currentScript(): ScriptAdapter {
  const adapter = script.current()
  if (!adapter) throw new Error('UI_CLIENT_UNAVAILABLE: 没有活动脚本编辑器')
  return adapter
}

export function currentSelection(): WorkflowSelectionAdapter {
  const adapter = selection.current()
  if (!adapter) throw new Error('UI_CLIENT_UNAVAILABLE: 没有活动工具目录')
  return adapter
}

export function currentPreference(): PreferenceAdapter | undefined {
  return preference.current()
}
