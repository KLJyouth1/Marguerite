import { nextTick } from 'vue'
import type { Router } from 'vue-router'
import type { LineSpec } from '@/composables/line/types'
import { LINE_PATTERNS } from '@/composables/line/types'
import { validateLocal } from '@/composables/line/lineSpec'
import { normalizeUsageRange, storedUsagePreferences } from '@/composables/usage/useUsagePreferences'
import { useWorkbenchStore } from '../store'
import type { WorkbenchItem } from '../types'
import { currentPreference, currentScript, currentSelection, currentWorkflow } from './adapters'
import { CommandRegistry } from './registry'
import type { CommandExecution, CommandRequest, CommandReceipt } from './types'
import { CommandFailure } from './types'

const STATE_UPDATE_TIMEOUT_MS = 1000
const UI_ACTION_TIMEOUT_MS = 1500
const ROUTE_NAVIGATION_TIMEOUT_MS = 3000

export interface ToolRow {
  key: string
  name: string
  description: string
  server: string
  origin: 'builtin' | 'mcp' | 'other'
  enabled?: boolean
  toggleable: boolean
}

function keys(args: Record<string, unknown>, allowed: string[]): void {
  const unknown = Object.keys(args).filter(key => !allowed.includes(key))
  if (unknown.length) throw new CommandFailure('INVALID_PARAMS', `未知参数：${unknown.join(',')}`)
}

function uiError(error: unknown): never {
  const message = error instanceof Error ? error.message : String(error)
  if (message.startsWith('UI_CLIENT_UNAVAILABLE')) {
    throw new CommandFailure('UI_CLIENT_UNAVAILABLE', message)
  }
  throw error
}

function requireRevision(args: Record<string, unknown>, current: number): void {
  const expected = args.expected_revision
  if (expected === undefined) return
  if (!Number.isInteger(expected) || Number(expected) < 0) {
    throw new CommandFailure('INVALID_PARAMS', 'expected_revision 必须是非负整数')
  }
  if (Number(expected) !== current) {
    throw new CommandFailure('REVISION_CONFLICT', `当前 revision=${current}，请求 expected_revision=${String(expected)}`, false, { current_revision: current })
  }
}

function validateSpec(value: unknown): LineSpec {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new CommandFailure('INVALID_PARAMS', 'spec 必须是对象')
  }
  const spec = value as LineSpec
  if (typeof spec.specId !== 'string' || !spec.specId || typeof spec.goal !== 'string') {
    throw new CommandFailure('INVALID_PARAMS', 'spec.specId/goal 形状不合法')
  }
  if (!Array.isArray(spec.stages) || spec.stages.length === 0 || spec.stages.length > 3) {
    throw new CommandFailure('INVALID_PARAMS', 'spec.stages 必须包含 1–3 个阶段')
  }
  if (!Array.isArray(spec.acceptance) || spec.acceptance.some(item => typeof item !== 'string')) {
    throw new CommandFailure('INVALID_PARAMS', 'spec.acceptance 必须是字符串数组')
  }
  for (const stage of spec.stages) {
    if (!stage || typeof stage.id !== 'string' || !stage.id || !LINE_PATTERNS.includes(stage.pattern)) {
      throw new CommandFailure('INVALID_PARAMS', '阶段 id/pattern 不合法')
    }
    if (!Number.isInteger(stage.width) || stage.width < 1 || stage.width > 16) {
      throw new CommandFailure('INVALID_PARAMS', `${stage.id} 的 width 必须在 1–16`)
    }
    if (!Array.isArray(stage.roster) || !Array.isArray(stage.facets)) {
      throw new CommandFailure('INVALID_PARAMS', `${stage.id} 的 roster/facets 必须是数组`)
    }
  }
  const criteria = spec.criteria
  if (!criteria || typeof criteria.maxFailProbability !== 'number' || criteria.maxFailProbability < 0 || criteria.maxFailProbability > 1) {
    throw new CommandFailure('INVALID_PARAMS', 'criteria.maxFailProbability 必须在 0–1')
  }
  return spec
}

function safeItem(value: unknown): WorkbenchItem {
  if (!value || typeof value !== 'object') throw new CommandFailure('INVALID_PARAMS', 'item 必须是 WorkbenchItem')
  const item = value as WorkbenchItem
  if (item.hostKind !== 'dom' || !['file', 'artifact-preview', 'diff'].includes(item.kind)) {
    throw new CommandFailure('DANGEROUS_ACTION_DISABLED', '首批只允许无进程/无原生表面的 file、artifact-preview、diff 面板')
  }
  return item
}

function navigationPreview(args: Record<string, unknown>, router: Router): CommandExecution {
  keys(args, ['route'])
  if (typeof args.route !== 'string' || !args.route.startsWith('/') || args.route.startsWith('//') || args.route.includes('..') || /[?#]/.test(args.route)) {
    throw new CommandFailure('INVALID_PARAMS', 'route 必须是不含 query/hash 的站内绝对路径')
  }
  const resolved = router.resolve(args.route)
  if (resolved.name === 'not-found') throw new CommandFailure('INVALID_PARAMS', `未知路由：${args.route}`)
  return { result: { preview: true, from: router.currentRoute.value.fullPath, to: args.route }, revision: 0 }
}

function registerCoreCommands(registry: CommandRegistry, router: Router): void {
  registry.register({
    name: 'workflow.update',
    timeout_ms: STATE_UPDATE_TIMEOUT_MS,
    rollback: 'inverse',
    preview(args) {
      keys(args, ['spec', 'expected_revision'])
      const adapter = currentWorkflow()
      const spec = validateSpec(args.spec)
      requireRevision(args, adapter.getRevision())
      const validation = validateLocal(spec, adapter.getCatalog())
      return { result: { preview: true, validation, revision: adapter.getRevision() + 1 }, revision: adapter.getRevision() + 1 }
    },
    async execute(args) {
      try {
        keys(args, ['spec', 'expected_revision'])
        const adapter = currentWorkflow()
        const spec = validateSpec(args.spec)
        requireRevision(args, adapter.getRevision())
        const validation = validateLocal(spec, adapter.getCatalog())
        if (validation.errors.length) throw new CommandFailure('INVALID_PARAMS', validation.errors.join('；'), false, { validation })
        const previous = adapter.getSpec()
        if (JSON.stringify(previous) === JSON.stringify(spec)) {
          return { result: { goal: spec.goal, revision: adapter.getRevision(), unchanged: true }, revision: adapter.getRevision() }
        }
        adapter.setSpec(spec)
        await nextTick()
        const revision = adapter.getRevision()
        return {
          result: { goal: spec.goal, revision },
          revision,
          undo: async () => {
            adapter.setSpec(previous)
            await nextTick()
            return { goal: previous.goal, revision: adapter.getRevision() }
          },
        }
      } catch (error) { throw uiError(error) }
    },
  })

  registry.register({
    name: 'script.update',
    timeout_ms: STATE_UPDATE_TIMEOUT_MS,
    rollback: 'inverse',
    preview(args) {
      keys(args, ['path', 'content', 'expected_revision'])
      const adapter = currentScript()
      requireRevision(args, adapter.getRevision())
      return { result: { preview: true, path: adapter.getPath(), revision: adapter.getRevision() + 1 }, revision: adapter.getRevision() + 1 }
    },
    async execute(args) {
      try {
        keys(args, ['path', 'content', 'expected_revision'])
        const adapter = currentScript()
        if (adapter.isReadonly()) throw new CommandFailure('CAPABILITY_UNAVAILABLE', '当前编辑器为只读')
        if (args.path !== undefined && args.path !== adapter.getPath()) {
          throw new CommandFailure('OBJECT_NOT_FOUND', `活动编辑器路径为 ${adapter.getPath()}`)
        }
        if (typeof args.content !== 'string') throw new CommandFailure('INVALID_PARAMS', 'content 必须是字符串')
        requireRevision(args, adapter.getRevision())
        const previous = adapter.getValue()
        if (previous === args.content) {
          return { result: { path: adapter.getPath(), revision: adapter.getRevision(), unchanged: true }, revision: adapter.getRevision() }
        }
        adapter.setValue(args.content)
        await nextTick()
        const revision = adapter.getRevision()
        return {
          result: { path: adapter.getPath(), revision, content_length: args.content.length },
          revision,
          undo: async () => {
            adapter.setValue(previous)
            await nextTick()
            return { path: adapter.getPath(), revision: adapter.getRevision() }
          },
        }
      } catch (error) { throw uiError(error) }
    },
  })

  const ownedItems = new Set<string>()
  registry.register({
    name: 'ui.workbench.control',
    timeout_ms: UI_ACTION_TIMEOUT_MS,
    rollback: 'inverse',
    execute(args): CommandExecution {
      keys(args, ['action', 'item', 'value', 'item_id', 'width'])
      const store = useWorkbenchStore()
      const action = args.action
      if (action === 'open') {
        const item = safeItem(args.item)
        const previous = store.activeItemId
        store.openItem(item)
        ownedItems.add(item.id)
        return {
          result: { action, item_id: item.id, active_item_id: store.activeItemId, expanded: store.expanded },
          undo: () => {
            store.closeItem(item.id)
            ownedItems.delete(item.id)
            if (previous && store.items.some(candidate => candidate.id === previous)) store.activateItem(previous)
            return { item_id: item.id, active_item_id: store.activeItemId, expanded: store.expanded }
          },
        }
      }
      if (action === 'close') {
        const id = typeof args.item_id === 'string' ? args.item_id : ''
        const item = store.items.find(candidate => candidate.id === id)
        if (!item) throw new CommandFailure('OBJECT_NOT_FOUND', id || '(empty item_id)')
        safeItem(item)
        if (!ownedItems.has(id)) throw new CommandFailure('DANGEROUS_ACTION_DISABLED', '只允许关闭本命令总线创建的拥有者面板；其他标签可能含未保存内容')
        store.closeItem(id)
        ownedItems.delete(id)
        return { result: { action, item_id: id, active_item_id: store.activeItemId, expanded: store.expanded }, rollbackUnavailableReason: '关闭面板后的草稿/运行时状态不可通用撤回' }
      }
      if (action === 'set_expanded') {
        if (typeof args.value !== 'boolean') throw new CommandFailure('INVALID_PARAMS', 'value 必须是 boolean')
        const previous = store.expanded
        store.setExpanded(args.value)
        return { result: { action, expanded: store.expanded }, undo: () => { store.setExpanded(previous); return { expanded: store.expanded } } }
      }
      if (action === 'activate') {
        const id = typeof args.item_id === 'string' ? args.item_id : ''
        const previous = store.activeItemId
        if (!store.activateItem(id)) throw new CommandFailure('OBJECT_NOT_FOUND', id || '(empty item_id)')
        return { result: { action, active_item_id: store.activeItemId }, undo: () => {
          if (previous) store.activateItem(previous)
          else if (ownedItems.has(id)) store.closeItem(id)
          return { active_item_id: store.activeItemId }
        } }
      }
      if (action === 'set_width') {
        if (typeof args.width !== 'number' || !Number.isFinite(args.width)) throw new CommandFailure('INVALID_PARAMS', 'width 必须是有限数值')
        const previous = { ...store.widthPreference }
        store.setWidth(args.width)
        return { result: { action, width: store.widthPreference.width }, undo: () => {
          if (previous.source === 'user') store.setWidth(previous.width)
          else store.resetWidth()
          return { width: store.widthPreference.width }
        } }
      }
      throw new CommandFailure('INVALID_PARAMS', `未知 action：${String(action)}`)
    },
  })

  registry.register({
    name: 'ui.view.navigate',
    timeout_ms: ROUTE_NAVIGATION_TIMEOUT_MS,
    rollback: 'inverse',
    preview: args => navigationPreview(args, router),
    async execute(args) {
      navigationPreview(args, router)
      const previous = router.currentRoute.value.fullPath
      if (previous !== args.route) await router.push(args.route as string)
      return {
        result: { from: previous, to: router.currentRoute.value.fullPath },
        undo: async () => {
          await router.push(previous)
          return { from: args.route as string, to: router.currentRoute.value.fullPath }
        },
      }
    },
  })

  registry.register({
    name: 'workflow.select',
    timeout_ms: UI_ACTION_TIMEOUT_MS,
    rollback: 'inverse',
    execute: async (args) => {
      try {
        keys(args, ['query', 'source', 'status', 'tool_name', 'open_detail'])
        const adapter = currentSelection()
        const previous = adapter.getState()
        const next = {
          query: typeof args.query === 'string' ? args.query : previous.query,
          source: (args.source ?? previous.source) as typeof previous.source,
          status: (args.status ?? previous.status) as typeof previous.status,
          activeTool: previous.activeTool,
        }
        if (!['all', 'builtin', 'mcp'].includes(next.source) || !['all', 'enabled', 'disabled'].includes(next.status)) {
          throw new CommandFailure('INVALID_PARAMS', 'source/status 不在允许枚举内')
        }
        if (args.open_detail === true) {
          if (typeof args.tool_name !== 'string' || !args.tool_name) throw new CommandFailure('INVALID_PARAMS', 'open_detail=true 时 tool_name 必填')
          next.activeTool = { key: '', name: args.tool_name, description: '', server: '', origin: 'other', toggleable: false }
        } else if (args.tool_name !== undefined) {
          throw new CommandFailure('INVALID_PARAMS', 'tool_name 只能与 open_detail=true 一起使用')
        }
        const outcome = await adapter.setState(next)
        return {
          result: outcome,
          undo: async () => adapter.setState(previous),
        }
      } catch (error) { throw uiError(error) }
    },
  })

  registry.register({
    name: 'preferences.set',
    timeout_ms: STATE_UPDATE_TIMEOUT_MS,
    rollback: 'inverse',
    execute(args) {
      try {
        keys(args, ['key', 'value'])
        if (typeof args.key !== 'string') throw new CommandFailure('INVALID_PARAMS', 'key 必须是字符串')
        if (/credential|secret|password|api[_-]?key|token|邀请码/i.test(args.key)) {
          throw new CommandFailure('SENSITIVE_KEY_FORBIDDEN', '敏感凭据键禁止写入命令总线')
        }
        if (!['usage.range', 'usage.currency'].includes(args.key)) {
          throw new CommandFailure('KEY_FORBIDDEN', args.key)
        }
        const adapter = currentPreference() ?? storedUsagePreferences()
        if (args.key === 'usage.range') {
          if (typeof args.value !== 'string' || normalizeUsageRange(args.value) !== args.value) {
            throw new CommandFailure('INVALID_PARAMS', 'usage.range 只允许 all/7/14/30')
          }
          const previous = adapter.getRange()
          adapter.setRange(args.value)
          return {
            result: { key: args.key, value: adapter.getRange(), previous },
            undo: () => {
              const target = currentPreference() ?? storedUsagePreferences()
              target.setRange(previous)
              return { key: args.key as string, value: target.getRange() }
            },
          }
        }
        if (args.value !== 'USD' && args.value !== 'CNY') throw new CommandFailure('INVALID_PARAMS', 'usage.currency 只允许 USD/CNY')
        const previous = adapter.getCurrency()
        adapter.setCurrency(args.value)
        return {
          result: { key: args.key, value: adapter.getCurrency(), previous },
          undo: () => {
            const target = currentPreference() ?? storedUsagePreferences()
            target.setCurrency(previous)
            return { key: args.key as string, value: target.getCurrency() }
          },
        }
      } catch (error) { throw uiError(error) }
    },
  })
}

export interface WorkbenchCommandApi {
  catalog(): ReturnType<CommandRegistry['catalog']>
  register(adapter: Parameters<CommandRegistry['register']>[0]): void
  execute(request: CommandRequest): Promise<CommandReceipt>
  rollback(commandId: string): Promise<CommandReceipt>
}

export function installWorkbenchCommandBus(router: Router): WorkbenchCommandApi {
  const registry = new CommandRegistry()
  registerCoreCommands(registry, router)
  const api: WorkbenchCommandApi = {
    catalog: () => registry.catalog(),
    register: adapter => registry.register(adapter),
    execute: request => registry.execute(request),
    rollback: commandId => registry.rollback(commandId),
  }
  if (typeof window !== 'undefined') {
    ;(window as unknown as { MargueriteWorkbenchCommands?: WorkbenchCommandApi }).MargueriteWorkbenchCommands = api
  }
  return api
}
