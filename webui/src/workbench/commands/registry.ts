import type {
  CommandAdapter,
  CommandExecution,
  CommandReceipt,
  CommandRequest,
} from './types'
import { CommandFailure } from './types'

const MIN_DURATION_MS = 0

interface HistoryEntry {
  adapter: CommandAdapter
  undo: CommandExecution['undo']
  timeoutMs: number
}

function stable(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(stable).join(',')}]`
  if (value && typeof value === 'object') {
    return `{${Object.entries(value as Record<string, unknown>)
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([key, item]) => `${JSON.stringify(key)}:${stable(item)}`)
      .join(',')}}`
  }
  return JSON.stringify(value)
}

function commandId(): string {
  return globalThis.crypto?.randomUUID?.() ?? `cmd-${Date.now()}-${Math.random().toString(36).slice(2)}`
}

function failureReceipt(
  request: CommandRequest,
  id: string,
  started: number,
  code: string,
  message: string,
  retryable = false,
  details?: Record<string, unknown>,
): CommandReceipt {
  return {
    ok: false,
    command_id: id,
    name: request.name,
    status: 'failed',
    revision: 0,
    result: {},
    error: { code, message, retryable, ...(details ? { details } : {}) },
    rollback: { available: false },
    duration_ms: Math.max(MIN_DURATION_MS, Math.round(performance.now() - started)),
  }
}

export class CommandRegistry {
  private readonly adapters = new Map<string, CommandAdapter>()
  private readonly requests = new Map<string, { fingerprint: string; receipt: CommandReceipt }>()
  private readonly history = new Map<string, HistoryEntry>()

  catalog(): Array<Pick<CommandAdapter, 'name' | 'timeout_ms' | 'rollback'>> {
    return [...this.adapters.values()]
      .map(({ name, timeout_ms, rollback }) => ({ name, timeout_ms, rollback }))
      .sort((left, right) => left.name.localeCompare(right.name))
  }

  register(adapter: CommandAdapter): void {
    if (!adapter.name || this.adapters.has(adapter.name)) {
      throw new CommandFailure('COMMAND_ALREADY_REGISTERED', adapter.name || '(empty)')
    }
    this.adapters.set(adapter.name, adapter)
  }

  async execute(request: CommandRequest): Promise<CommandReceipt> {
    const started = performance.now()
    const id = request.command_id || commandId()
    if (!request || typeof request !== 'object' || typeof request.name !== 'string' || !request.name) {
      return failureReceipt(request, id, started, 'INVALID_PARAMS', 'name 必须是非空字符串')
    }
    const allowed = new Set(['command_id', 'name', 'args', 'request_key', 'dry_run', 'timeout_ms'])
    const unknown = Object.keys(request).filter(key => !allowed.has(key))
    if (unknown.length > 0 || !request.args || typeof request.args !== 'object' || Array.isArray(request.args)) {
      return failureReceipt(request, id, started, 'INVALID_PARAMS', `非法命令包络或未知字段：${unknown.join(',')}`)
    }
    if (typeof request.request_key !== 'string' || !request.request_key.trim()) {
      return failureReceipt(request, id, started, 'INVALID_PARAMS', 'request_key 不能为空')
    }
    const adapter = this.adapters.get(request.name)
    if (!adapter) return failureReceipt(request, id, started, 'UNKNOWN_OPERATION', request.name)

    const dryRun = request.dry_run === true
    const fingerprint = stable({ name: request.name, args: request.args, dry_run: dryRun })
    const previous = this.requests.get(request.request_key)
    if (previous) {
      if (previous.fingerprint !== fingerprint) {
        return failureReceipt(request, id, started, 'IDEMPOTENCY_CONFLICT', '同一 request_key 对应不同 payload')
      }
      return previous.receipt
    }

    const timeoutMs = request.timeout_ms ?? adapter.timeout_ms
    try {
      const runner = dryRun
        ? adapter.preview ?? (() => ({ result: { preview: true, note: '该命令未提供额外预演计算；未执行任何变更' }, revision: 0 }))
        : adapter.execute
      const execution = await Promise.race([
        Promise.resolve(runner.call(adapter, request.args)),
        new Promise<never>((_, reject) => {
          const timer = setTimeout(() => reject(new CommandFailure('TIMEOUT', `命令超过 ${timeoutMs}ms`, true)), timeoutMs)
          timer.unref?.()
        }),
      ])
      const receipt: CommandReceipt = {
        ok: true,
        command_id: id,
        name: request.name,
        status: dryRun ? 'preview' : 'completed',
        revision: execution.revision ?? 0,
        result: execution.result ?? {},
        error: null,
        rollback: {
          available: !dryRun && typeof execution.undo === 'function',
          ...(execution.rollbackUnavailableReason ? { reason: execution.rollbackUnavailableReason } : {}),
        },
        duration_ms: Math.max(MIN_DURATION_MS, Math.round(performance.now() - started)),
      }
      this.requests.set(request.request_key, { fingerprint, receipt })
      if (!dryRun) this.history.set(id, { adapter, undo: execution.undo, timeoutMs })
      return receipt
    } catch (error) {
      // 回执本身会带着错误码回到调用方；控制台补命令名与 request_key，便于事后定位。
      console.error('[workbench-command] 命令执行失败', request.name, request.request_key, error)
      if (error instanceof CommandFailure) {
        return failureReceipt(request, id, started, error.code, error.message, error.retryable, error.details)
      }
      return failureReceipt(request, id, started, 'INTERNAL_ERROR', error instanceof Error ? error.message : String(error))
    }
  }

  async rollback(id: string): Promise<CommandReceipt> {
    const started = performance.now()
    const entry = this.history.get(id)
    const original = [...this.requests.values()].find(item => item.receipt.command_id === id)?.receipt
    const request: CommandRequest = { name: original?.name ?? '(unknown)', args: {}, request_key: `rollback:${id}` }
    if (!entry || !entry.undo) {
      return failureReceipt(request, id, started, 'ROLLBACK_UNAVAILABLE', '命令不存在、已撤回或不可撤回')
    }
    try {
      const result = await Promise.race([
        Promise.resolve(entry.undo()),
        new Promise<never>((_, reject) => {
          const timer = setTimeout(() => reject(new CommandFailure('TIMEOUT', `撤回超过 ${entry.timeoutMs}ms`, true)), entry.timeoutMs)
          timer.unref?.()
        }),
      ])
      const receipt: CommandReceipt = {
        ok: true,
        command_id: id,
        name: original?.name ?? '(unknown)',
        status: 'rolled_back',
        revision: 0,
        result,
        error: null,
        rollback: { available: false },
        duration_ms: Math.max(MIN_DURATION_MS, Math.round(performance.now() - started)),
      }
      this.history.delete(id)
      return receipt
    } catch (error) {
      // 撤回失败同样回执给调用方；控制台留命令名与 request_key 供对账。
      console.error('[workbench-command] 撤回失败', request.name, request.request_key, error)
      if (error instanceof CommandFailure) {
        return failureReceipt(request, id, started, error.code, error.message, error.retryable, error.details)
      }
      return failureReceipt(request, id, started, 'INTERNAL_ERROR', error instanceof Error ? error.message : String(error))
    }
  }
}
