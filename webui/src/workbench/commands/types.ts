export interface CommandRequest {
  command_id?: string
  name: string
  args: Record<string, unknown>
  request_key: string
  dry_run?: boolean
  timeout_ms?: number
}

export interface CommandError {
  code: string
  message: string
  retryable: boolean
  details?: Record<string, unknown>
}

export interface CommandReceipt {
  ok: boolean
  command_id: string
  name: string
  status: 'preview' | 'completed' | 'rolled_back' | 'failed'
  revision: number
  result: Record<string, unknown>
  error: CommandError | null
  rollback: { available: boolean; reason?: string }
  duration_ms: number
}

export interface CommandExecution {
  result?: Record<string, unknown>
  revision?: number
  undo?: () => Promise<Record<string, unknown>> | Record<string, unknown>
  rollbackUnavailableReason?: string
}

export interface CommandAdapter {
  name: string
  timeout_ms: number
  rollback: 'inverse' | 'new_version' | 'none'
  preview?(args: Record<string, unknown>): Promise<CommandExecution> | CommandExecution
  execute(args: Record<string, unknown>): Promise<CommandExecution> | CommandExecution
}

export class CommandFailure extends Error {
  constructor(
    public readonly code: string,
    message: string,
    public readonly retryable = false,
    public readonly details?: Record<string, unknown>,
  ) {
    super(message)
    this.name = 'CommandFailure'
  }
}
