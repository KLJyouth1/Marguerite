import { computed, ref, type Ref } from 'vue'
import i18n from '@/i18n'
import type { RpcCallOptions, RpcClientError, RpcConnectionWaitOptions } from '@/lib/rpc'
import type { HiddenControlDispatchResult } from '@/types/chat'
import type { MetaSetupReadiness } from '@/types/metaSetup'
import type { MetaLaunchDraftPayload } from '@/types/rpc'
import { createClientRequestId } from '@/utils/chat/messageIdentity'
import { composeHandoffMarkdown } from '@/utils/chat/handoff'
import {
  waitForSessionRpcConnection,
} from '@/composables/chat/sessionBootstrapAdmission'

type RpcClient = {
  waitForConnection: (
    timeoutMs?: number,
    signal?: AbortSignal,
    actions?: RpcConnectionWaitOptions,
  ) => Promise<void>
  call: <T = unknown>(
    method: string,
    params?: Record<string, unknown>,
    callOptions?: RpcCallOptions,
  ) => Promise<T>
}

export interface ArgumentChoice {
  value: string
  description: string
  status?: 'ready' | 'needs_setup'
  missingBins?: string[]
  missingEnv?: string[]
  missingEnvAny?: string[][]
  missingSkills?: string[]
  missingCapabilities?: string[]
}

export interface ChatSlashCommand {
  name: string
  cmd: string
  label: string
  desc: string
  aliases: string[]
  execution?: {
    action?: string
  }
  // Tab-completable argument candidates for this command (e.g. meta-skill names).
  argumentChoices?: ArgumentChoice[]
  // Set on synthetic entries that represent a chosen argument ("/meta <skill>").
  argValue?: string
  metaStatus?: 'ready' | 'needs_setup'
  missingBins?: string[]
  missingEnv?: string[]
  missingEnvAny?: string[][]
  missingSkills?: string[]
  missingCapabilities?: string[]
  [key: string]: unknown
}

interface SlashCommandPayload extends Record<string, unknown> {
  name?: string
  cmd?: string
  label?: string
  description?: string
  desc?: string
  usage?: string
  aliases?: unknown
  execution?: {
    action?: string
  }
}

interface UsageStatusResult {
  totals?: {
    tokens?: number
  }
  totalTokens?: number
  total_tokens?: number
}

export interface UseChatSlashCommandsOptions {
  rpc: RpcClient
  catalogCallOptions?: RpcCallOptions
  inputText: Ref<string>
  sessionKey: Ref<string>
  autoResizeTextarea: () => void
  newSession: () => void
  resetCurrentSession: () => void
  setCompactInFlight: (active: boolean, key?: string) => void
  showCompactStatus: (
    status: string,
    message: string,
    options?: { tone?: string; detail?: string; dismissMs?: number; source?: string },
  ) => void
  showCompactionToast: (payload: Record<string, unknown>, meta?: Record<string, unknown>) => void
  // Surface a short, client-side notice (e.g. the meta-skill list). No provider call.
  notify: (message: string) => void
  // Send a turn whose provider text bypasses slash parsing (mirrors the TUI
  // override path). Used by /meta <name> to trigger the launch after meta.run.
  dispatchHidden: (
    providerText: string,
    displayText: string,
    clientRequestId?: string,
    targetSessionKey?: string,
  ) => void | HiddenControlDispatchResult | Promise<void | HiddenControlDispatchResult>
  // Recover a request removed from the composer when launch cannot proceed.
  // The callback owns same-session queueing and cross-session persistence.
  restoreDraft?: (launchText: string, sessionKey: string) => void
  // Open a persistent, explicitly-confirmed setup flow. Older embeddings can
  // omit this callback and keep the compact toast fallback.
  requestMetaSetup?: (
    name: string,
    readiness: MetaSetupReadiness,
    originatingSessionKey: string,
    launchText: string,
    clientRequestId?: string,
  ) => void | 'visible' | 'deferred' | Promise<void | 'visible' | 'deferred'>
  // Send the optional text after "/plan" through the normal composer path so
  // attachments, intent, optimistic rendering, and retry restoration are kept.
  dispatchPlanPrompt: (prompt: string, composerText: string) => void
  activatePlanMode?: () => boolean | Promise<boolean>
  planModeAvailable?: () => boolean
  codingModeEnabled: Ref<boolean>
  setCodingModeEnabled: (enabled: boolean) => Promise<boolean>
}

export interface MetaCommandInvocation {
  skillName: string
  launchText: string
}

export type DurableMetaDraft = MetaLaunchDraftPayload

export function parseMetaCommandInvocation(args: string): MetaCommandInvocation | null {
  const trimmed = String(args || '').trim()
  if (!trimmed) return null

  const firstWhitespace = trimmed.search(/\s/)
  const skillName = firstWhitespace === -1 ? trimmed : trimmed.slice(0, firstWhitespace)
  const suffix = firstWhitespace === -1 ? '' : trimmed.slice(firstWhitespace).trim()
  const requestMatch = suffix.match(/^--(?:\s+([\s\S]*))?$/)
  const request = requestMatch ? String(requestMatch[1] || '').trim() : ''
  return {
    skillName,
    launchText: request ? `/meta ${skillName} -- ${request}` : `/meta ${skillName}`,
  }
}

function slashCommandKey(value: string): string {
  const raw = String(value || '').trim().split(/\s+/, 1)[0].toLowerCase()
  if (!raw) return ''
  return raw.startsWith('/') ? raw : '/' + raw
}

function slashCommandKeys(command: Pick<ChatSlashCommand, 'aliases' | 'cmd' | 'name'>): string[] {
  return [command.name, command.cmd, ...command.aliases]
    .map(slashCommandKey)
    .filter(Boolean)
}

// 命令描述来自 pyengine 命令目录（`engine/commands.py`），那份目录对所有界面
// 只说英文——CLI/TUI 本来就是英文产品，但 Web 中文界面直接透传就会出现
// 「/compact Compact older context…」这种混排。
//
// 为何不放进 locale：`webui/scripts/check-i18n.mjs` 要求六份 locale 键完全对齐，
// 而这条描述只有中文界面需要覆盖；把同一句英文原样复制进 de/es/fr/ja 只为让闸门
// 变绿，那是假翻译。这里按命令名存一份中文覆盖，只在 zh* 界面生效；其余语言
// 原样用目录文本（en 本就正确，其他语言与改造前一致）。
const SLASH_DESCRIPTION_ZH: Record<string, string> = {
  '/new': '开始一个新的对话会话。',
  '/reset': '清空当前对话上下文。',
  '/compact': '压缩当前会话中较早的上下文。',
  '/coding': '开启或关闭编程模式。',
  '/help': '查看可用命令。',
  '/keys': '查看键盘快捷键。',
  '/theme': '查看或切换终端配色主题。',
  '/strategy': '查看或选择共享模型策略。',
  '/router': '查看或切换共享模型路由策略。',
  '/ensemble': '查看或切换多模型协作策略。',
  '/status': '查看当前会话、模型与模式。',
  '/model': '列出可用模型。',
  '/models': '列出网关提供的全部模型。',
  '/cost': '查看本次会话的用量与费用。',
  '/usage': '查看网关汇总用量。',
  '/file': '从本机上传一个文件。',
  '/save': '把当前对话导出为 Markdown。',
  '/image': '附上一张图片并发送提示。',
  '/approvals': '查看或重置审批状态。',
  '/permissions': '查看或设置本次会话的权限覆盖。',
  '/forget': '兼容占位：审批缓存已移除。',
  '/sessions': '列出最近的会话。',
  '/resume': '继续一个已有会话。',
  '/delete': '删除一个会话。',
  '/exit': '退出终端。',
  '/abort': '中止当前正在执行的回合。',
  '/history': '查看最近的对话记录。',
  '/memory': '查看记忆子系统状态。',
  '/sandbox': '设置渠道会话的沙箱模式。',
  '/meta': '列出元技能，或用 /meta <技能名> [需求] 启动一个。',
  '/skills': '列出已加载的技能。',
}

function localizedSlashDescription(name: string, fallback: string): string {
  if (!String(i18n.global.locale.value).startsWith('zh')) return fallback
  return SLASH_DESCRIPTION_ZH[slashCommandKey(name)] || fallback
}

function normalizeSlashCommand(cmd: SlashCommandPayload): ChatSlashCommand {
  const name = cmd?.name || cmd?.cmd || ''
  const rawChoices = Array.isArray((cmd as { argument_choices?: unknown })?.argument_choices)
    ? (cmd as { argument_choices: Array<Record<string, unknown>> }).argument_choices
    : []
  return {
    ...cmd,
    name,
    cmd: name,
    label: cmd?.label || name,
    desc: localizedSlashDescription(name, cmd?.description || cmd?.desc || cmd?.usage || ''),
    aliases: Array.isArray(cmd?.aliases) ? cmd.aliases : [],
    argumentChoices: rawChoices
      .map((c) => ({
        value: String(c?.value ?? ''),
        description: String(c?.description ?? ''),
        status: c?.status === 'needs_setup' ? 'needs_setup' as const : 'ready' as const,
        missingBins: Array.isArray(c?.missing_bins) ? c.missing_bins.map(String) : [],
        missingEnv: Array.isArray(c?.missing_env) ? c.missing_env.map(String) : [],
        missingEnvAny: Array.isArray(c?.missing_env_any)
          ? c.missing_env_any.map(group => Array.isArray(group) ? group.map(String) : [])
          : [],
        missingSkills: Array.isArray(c?.missing_skills) ? c.missing_skills.map(String) : [],
        missingCapabilities: Array.isArray(c?.missing_capabilities)
          ? c.missing_capabilities.map(String)
          : [],
      }))
      .filter((c) => c.value),
  }
}

function makeArgCandidate(parent: ChatSlashCommand, choice: ArgumentChoice): ChatSlashCommand {
  const full = parent.cmd + ' ' + choice.value
  return {
    name: full,
    cmd: full,
    label: full,
    desc: localizedMetaDescription(choice),
    aliases: [],
    execution: parent.execution,
    argValue: choice.value,
    metaStatus: choice.status,
    missingBins: choice.missingBins,
    missingEnv: choice.missingEnv,
    missingEnvAny: choice.missingEnvAny,
    missingSkills: choice.missingSkills,
    missingCapabilities: choice.missingCapabilities,
  }
}

function localizedMetaDescription(choice: ArgumentChoice): string {
  const keys: Record<string, string> = {
    AwesomeWebpageMetaSkill: 'chat.metaDescriptions.webpage',
    'meta-kid-project-planner': 'chat.metaDescriptions.kidsProject',
    'meta-short-drama': 'chat.metaDescriptions.shortDrama',
    'meta-skill-creator': 'chat.metaDescriptions.skillCreator',
    'meta-paper-write': 'chat.metaDescriptions.paperWriting',
  }
  const key = keys[choice.value]
  return key ? i18n.global.t(key) : choice.description
}

export function useChatSlashCommands(options: UseChatSlashCommandsOptions) {
  const slashOpen = ref(false)
  const slashIdx = ref(0)
  const slashCmds = ref<ChatSlashCommand[]>([])
  const filteredSlashCmds = ref<ChatSlashCommand[]>([])
  const slashCatalogLoaded = ref(false)
  const metaSkillChoices = computed(() => {
    const command = slashCmds.value.find(c => slashCommandKey(c.name) === '/meta')
    const choices = command?.argumentChoices || []
    const preferred = [
      'AwesomeWebpageMetaSkill',
      'meta-short-drama',
      'meta-paper-write',
    ]
    return preferred
      .map(name => choices.find(choice => choice.value === name))
      .filter((choice): choice is ArgumentChoice => Boolean(choice))
  })

  async function runMetaInvocation(input: {
    skillName: string
    launchText: string
    originatingSessionKey: string
    clientRequestId: string
  }): Promise<'accepted' | 'queued' | 'setup' | 'failed' | 'discarded'> {
    const {
      skillName,
      launchText,
      originatingSessionKey,
      clientRequestId,
    } = input
    const retainStableRetry = async (error: string): Promise<void> => {
      if (options.requestMetaSetup) {
        try {
          const disposition = await options.requestMetaSetup(
            skillName,
            {
              ready: false,
              status: 'needs_setup',
              reasons: [error],
              setup_actions: [],
              manual_setup_actions: [],
            },
            originatingSessionKey,
            launchText,
            clientRequestId,
          )
          if (disposition === 'deferred') {
            options.notify(i18n.global.t('chat.metaRuns.savedForRetry', { skill: skillName }))
          }
          return
        } catch {
          // The Gateway outbox still owns this identity. Fall through to an
          // explicit notice, never to ordinary composer text with a new id.
        }
      }
      options.notify(i18n.global.t('chat.metaRuns.couldNotRunSkillError', { error }))
    }
    try {
      const result = await options.rpc.call<{
        ok?: boolean
        error?: string
        drafted?: boolean
        setup_required?: boolean
        readiness?: MetaSetupReadiness
      }>('meta.run', {
        name: skillName,
        sessionKey: originatingSessionKey,
        clientRequestId,
        launchText,
      })
      if (result?.ok) {
        const dispatchResult = await options.dispatchHidden(
          launchText,
          launchText,
          clientRequestId,
          originatingSessionKey,
        )
        if (dispatchResult?.status === 'rejected') {
          await retainStableRetry(dispatchResult.reason)
          return 'failed'
        }
        if (dispatchResult?.status === 'unknown') {
          // The server and browser outboxes retain the exact id and payload.
          // Surface uncertainty without creating a second sendable draft.
          options.notify(i18n.global.t('chat.metaRuns.couldNotRunSkillError', {
            error: dispatchResult.reason,
          }))
          return 'queued'
        }
        return dispatchResult?.status === 'queued' ? 'queued' : 'accepted'
      }
      if (result?.setup_required) {
        const readiness = result.readiness || {}
        if (options.requestMetaSetup) {
          const disposition = await options.requestMetaSetup(
            skillName,
            readiness,
            originatingSessionKey,
            launchText,
            clientRequestId,
          )
          if (disposition === 'deferred') {
            options.notify(i18n.global.t('chat.metaRuns.savedForRetry', { skill: skillName }))
          }
          return 'setup'
        }
        const dependencies = [
          ...(readiness.missing_bins || []),
          ...(readiness.missing_env || []),
          ...(readiness.missing_env_any || []).map(group => group.join(' / ')),
          ...(readiness.missing_skills || []),
          ...(readiness.missing_capabilities || []),
        ].join(', ') || i18n.global.t('chat.metaRuns.unknownDependency')
        options.notify(i18n.global.t('chat.metaRuns.setupRequired', {
          skill: skillName,
          dependencies,
        }))
        return 'setup'
      }
      const error = result?.error
        || i18n.global.t('chat.metaRuns.couldNotRunSkill', { skill: skillName })
      if (result?.drafted) {
        await retainStableRetry(error)
        return 'failed'
      }
      // Disabled/unknown skills are rejected before the Gateway stages a raw
      // request, so returning those to the composer cannot create two ids.
      options.restoreDraft?.(launchText, originatingSessionKey)
      options.notify(
        error,
      )
      return 'failed'
    } catch (err: unknown) {
      const rpcError = err as RpcClientError | undefined
      if (rpcError?.code === 'META_DRAFT_DISCARDED') {
        // Another tab already committed the user's cancellation. This identity
        // is terminal: never recreate a setup card or a sendable composer copy.
        options.notify(i18n.global.t('chat.metaRuns.couldNotRunSkillError', {
          error: rpcError.message,
        }))
        return 'discarded'
      }
      // A transport error can happen after the Gateway commits the draft. Keep
      // the same request id in a retry card; restoring plain text would race
      // server recovery and create a second logical request.
      await retainStableRetry(err instanceof Error ? err.message : String(err))
      return 'failed'
    }
  }

  async function restoreDurableMetaDrafts(
    drafts: DurableMetaDraft[],
    isCurrent: () => boolean = () => true,
  ): Promise<string[]> {
    const attemptedRequestIds: string[] = []
    for (const draft of drafts) {
      if (!isCurrent() || draft.sessionKey !== options.sessionKey.value) {
        return attemptedRequestIds
      }
      if (
        !draft.name
        || !draft.launchText
        || !/^\S{1,256}$/.test(draft.clientRequestId)
      ) continue
      attemptedRequestIds.push(draft.clientRequestId)
      const outcome = await runMetaInvocation({
        skillName: draft.name,
        launchText: draft.launchText,
        originatingSessionKey: draft.sessionKey,
        clientRequestId: draft.clientRequestId,
      })
      if (!isCurrent()) return attemptedRequestIds
      if (outcome === 'discarded') continue
      // A setup card or queued hidden turn owns the next user-visible slot.
      // Remaining server drafts stay durable and will be resumed later.
      if (outcome !== 'accepted') return attemptedRequestIds
    }
    return attemptedRequestIds
  }

  async function loadSlashCommands() {
    try {
      await waitForSessionRpcConnection(options.rpc, options.catalogCallOptions)
      const params = { surface: 'web_chat' }
      const res = options.catalogCallOptions
        ? await options.rpc.call<{ commands?: ChatSlashCommand[] }>(
            'commands.list_for_surface',
            params,
            options.catalogCallOptions,
          )
        : await options.rpc.call<{ commands?: ChatSlashCommand[] }>(
            'commands.list_for_surface',
            params,
          )
      slashCmds.value = (Array.isArray(res?.commands) ? res.commands : []).map(normalizeSlashCommand)
      if (
        options.activatePlanMode
        && (options.planModeAvailable?.() ?? true)
        && !slashCmds.value.some(command => slashCommandKeys(command).includes('/plan'))
      ) {
      slashCmds.value.push({
        name: '/plan',
        cmd: '/plan',
        label: '/plan',
        desc: i18n.global.t('chat.planMode.commandDescription'),
        aliases: [],
        execution: { action: 'plans.setMode' },
      })
    }
    // 工作区交接单（docs/plans/2026-10-27-final-remediation-plan.md A1）：会话
    // 只做调度，产物与交接上下文落盘共享。前端兜底注册，网关 catalog 有同名
    // 命令时以 catalog 为准。
    if (!slashCmds.value.some(command => slashCommandKeys(command).includes('/handoff'))) {
      slashCmds.value.push({
        name: '/handoff',
        cmd: '/handoff',
        label: '/handoff',
        desc: i18n.global.t('chat.handoff.commandDescription'),
        aliases: [],
        usage: i18n.global.t('chat.handoff.usage'),
        execution: { action: 'handoff.write' },
      })
    }
      slashCatalogLoaded.value = true
      if (options.inputText.value.startsWith('/') && !options.inputText.value.startsWith('//')) {
        handleSlashInput()
      }
    } catch {
      slashCmds.value = []
      slashCatalogLoaded.value = false
    }
  }

  function openWith(cmds: ChatSlashCommand[]): void {
    filteredSlashCmds.value = cmds
    if (cmds.length > 0) {
      slashOpen.value = true
      slashIdx.value = 0
    } else {
      closeSlashMenu()
    }
  }

  function withLiveDescription(command: ChatSlashCommand): ChatSlashCommand {
    const action = command?.execution?.action || command.cmd || command.name
    if (action !== 'coding.mode' && action !== '/coding') return command
    return {
      ...command,
      desc: i18n.global.t(
        options.codingModeEnabled.value
          ? 'chat.codingMode.commandDisable'
          : 'chat.codingMode.commandEnable',
      ),
    }
  }

  function handleSlashInput() {
    const val = options.inputText.value
    if (val.startsWith('//') || !val.startsWith('/')) {
      closeSlashMenu()
      return
    }
    const firstSpace = val.indexOf(' ')
    if (firstSpace === -1) {
      // Command-name completion: "/me" -> matching commands.
      const query = val.slice(1).toLowerCase()
      const matches = slashCmds.value
        .filter(command =>
          slashCommandKeys(command).some(key => key.slice(1).startsWith(query)),
        )
        .map(withLiveDescription)
      const exactKey = slashCommandKey(val)
      const exactMatches = matches.filter(command =>
        slashCommandKeys(command).includes(exactKey),
      )
      openWith(exactMatches.length > 0 ? exactMatches : matches)
      return
    }
    // Argument completion: "/meta <partial>" -> the command's argument choices.
    const head = '/' + val.slice(1, firstSpace).toLowerCase()
    const partial = val.slice(firstSpace + 1).trimStart().toLowerCase()
    const parent = slashCmds.value.find(c => slashCommandKey(c.name) === slashCommandKey(head))
    const choices = parent?.argumentChoices || []
    if (parent && choices.length > 0) {
      openWith(
        choices
          .filter(ch => ch.value.toLowerCase().startsWith(partial))
          .map(ch => makeArgCandidate(parent, ch)),
      )
      return
    }
    closeSlashMenu()
  }

  function closeSlashMenu() {
    slashOpen.value = false
    filteredSlashCmds.value = []
  }

  function completeSlashCmd(cmd: ChatSlashCommand) {
    closeSlashMenu()
    const needsArgument = !cmd.argValue && (cmd.argumentChoices?.length ?? 0) > 0
    options.inputText.value = cmd.cmd + (needsArgument ? ' ' : '')
    options.autoResizeTextarea()
    if (needsArgument) handleSlashInput()
  }

  function activateSlashCmd(cmd: ChatSlashCommand) {
    if (cmd.argValue) {
      completeSlashCmd(cmd)
      return
    }
    const typedKey = slashCommandKey(options.inputText.value)
    const isExact = slashCommandKeys(cmd).includes(typedKey)
    if (!isExact) {
      completeSlashCmd(cmd)
      return
    }
    selectSlashCmd(cmd)
  }

  function selectSlashCmd(cmd: ChatSlashCommand, args = '') {
    const action = cmd?.execution?.action || cmd.cmd || cmd.name
    // Argument candidate ("/meta <skill>"): Tab-completes into the composer;
    // the user presses Enter to run it.
    if (cmd.argValue) {
      completeSlashCmd(cmd)
      return
    }
    // A command that takes arguments, selected with none yet: complete to
    // "/cmd " and reopen the menu showing its argument candidates.
    if (
      action !== 'coding.mode'
      && action !== '/coding'
      && !args
      && (cmd.argumentChoices?.length ?? 0) > 0
    ) {
      closeSlashMenu()
      options.inputText.value = cmd.cmd + ' '
      options.autoResizeTextarea()
      handleSlashInput()
      return
    }

    if (
      action === 'plans.toggleMode'
      || action === 'plans.setMode'
      || action === '/plan'
    ) {
      closeSlashMenu()
      const originalInput = options.inputText.value
      const planPrompt = String(args || '').trim()
      void Promise.resolve(options.activatePlanMode?.() ?? false).then((accepted) => {
        if (!accepted || options.inputText.value !== originalInput) return
        if (planPrompt) {
          options.dispatchPlanPrompt(planPrompt, originalInput)
          return
        }
        options.inputText.value = ''
        options.autoResizeTextarea()
      })
      return
    }
    if (action === 'coding.mode' || action === '/coding') {
      closeSlashMenu()
      const mode = String(args || '').trim().toLowerCase()
      options.inputText.value = ''
      options.autoResizeTextarea()
      if (mode === 'status') {
        options.notify(i18n.global.t(
          options.codingModeEnabled.value
            ? 'chat.codingMode.enabled'
            : 'chat.codingMode.disabled',
        ))
        return
      }
      if (mode !== 'on' && mode !== 'off') {
        if (mode === '') {
          const enabled = !options.codingModeEnabled.value
          void options.setCodingModeEnabled(enabled).then((updated) => {
            options.notify(i18n.global.t(
              updated
                ? (enabled ? 'chat.codingMode.enabled' : 'chat.codingMode.disabled')
                : 'chat.codingMode.updateFailed',
            ))
          })
          return
        }
        options.notify(i18n.global.t('chat.codingMode.usage'))
        return
      }
      void options.setCodingModeEnabled(mode === 'on').then((updated) => {
        options.notify(i18n.global.t(
          updated
            ? (mode === 'on' ? 'chat.codingMode.enabled' : 'chat.codingMode.disabled')
            : 'chat.codingMode.updateFailed',
        ))
      })
      return
    }

    closeSlashMenu()
    options.inputText.value = ''
    options.autoResizeTextarea()

    switch (action) {
      case 'new_chat':
      case '/new':
        options.newSession()
        break
      case 'reset_session':
      case 'sessions.reset':
      case '/reset':
        options.rpc.call<{ ok?: boolean; error?: string }>('sessions.reset', { key: options.sessionKey.value })
          .then((result) => {
            if (result?.ok === false) throw new Error(result.error || 'Reset failed')
            options.resetCurrentSession()
          })
          .catch((err: unknown) => {
            const detail = err instanceof Error ? err.message : String(err)
            console.warn('Reset failed:', detail)
            options.notify(`Reset failed: ${detail}`)
          })
        break
      case 'handoff.write':
      case '/handoff': {
        // 工作区交接单：产物清单 + 交接说明落盘为 handoff/<时间戳>.md，并登记
        // 产物台账。接手方（任何模型/会话/角色）直接读工作区承接，不经对话传
        // 文件；人保决策权——"交接说明"来自用户输入，AI 不代写审核结论。
        const handoffKey = options.sessionKey.value
        const handoffNote = args.trim()
        const run = async (): Promise<void> => {
          try {
            const listed = await options.rpc.call<{ artifacts?: Array<Record<string, unknown>> }>(
              'artifacts.list',
              { sessionKey: handoffKey, limit: 50 },
            )
            const artifacts = Array.isArray(listed?.artifacts) ? listed.artifacts : []
            const md = composeHandoffMarkdown(
              handoffKey,
              handoffNote,
              artifacts as Array<{ path?: string; kind?: string; mime?: string }>,
              new Date().toISOString(),
            )
            const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19)
            const relPath = `handoff/${stamp}.md`
            const written = await options.rpc.call<{ ok?: boolean; path?: string; error?: string }>(
              'workspace.file.write',
              { path: relPath, content: md },
            )
            if (!written?.ok) {
              options.notify(i18n.global.t('chat.handoff.toastFail', { error: written?.error || 'unknown' }))
              return
            }
            // 登记进产物台账（尽力而为）：登记失败不影响交接单已落盘。
            if (written.path) {
              try {
                await options.rpc.call('artifacts.register', {
                  session_key: handoffKey,
                  path: written.path,
                  kind: 'handoff',
                })
              } catch { /* 台账登记失败仅跳过 */ }
            }
            options.notify(i18n.global.t('chat.handoff.toastOk', { path: relPath }))
          } catch (err: unknown) {
            options.notify(i18n.global.t('chat.handoff.toastFail', {
              error: err instanceof Error ? err.message : String(err),
            }))
          }
        }
        void run()
        break
      }
      case 'compact_context':
      case 'sessions.contextCompact':
      case '/compact': {
        const compactKey = options.sessionKey.value
        options.setCompactInFlight(true, compactKey)
        options.showCompactStatus('started', i18n.global.t('chat.compact.compacting'), {
          tone: 'info',
          source: 'manual',
        })
        // 走网关自己登记并实现的 `context.compact`（`core/src/gateway/methods.rs`）：
        // 它在**回包里**就给了 `compaction_id` / `compacted`，界面可以从回包收尾。
        //
        // 为何不再用 `sessions.contextCompact`：那个方法也存在（pyengine
        // `gateway/rpc_sessions.py`，write scope，实测 6ms 回包），但 `wait:false`
        // 只回 `status:"started"` 的 ack，终止事件走侧车自己的事件流、没到 WebUI，
        // 于是 in-flight 永远清不掉、界面停在「正在整理」。2026-11-16 实测回包见
        // `audit/dialogue-page/readings/probe-compact-payload.json`。
        options.rpc.call<Record<string, unknown>>('context.compact', {
          sessionKey: compactKey,
        }, {
          // 墙钟只是「挂在无名方法/断链」的保险，不是对压缩耗时的判断：
          // 大上下文真在压缩时可能跑很久，所以给到 120s；到点报失败时文案会
          // 带上 detail，用户至少知道这一轮没有静默消失。
          timeoutMs: 120_000,
          timeoutAction: 'reject',
          // 有副作用，断链后不自动重放，避免重连时又压一次。
          queue: false,
        })
          .then((result) => {
            if (compactKey !== options.sessionKey.value) return
            options.showCompactionToast({ key: compactKey, source: 'manual', ...result })
          })
          .catch((err: unknown) => {
            if (compactKey !== options.sessionKey.value) return
            options.showCompactionToast({
              key: compactKey,
              source: 'manual',
              status: 'failed',
              detail: err instanceof Error ? err.message : String(err),
            })
          })
        break
      }
      case 'usage_status':
      case 'usage.status':
      case '/usage':
        options.rpc.call<UsageStatusResult>('usage.status')
          .then((result: UsageStatusResult) => {
            const totals = result?.totals || {}
            const tokens = Number(result?.totalTokens ?? result?.total_tokens ?? totals.tokens ?? 0)
            console.info(`Usage: ${tokens.toLocaleString()} tokens`)
          })
          .catch((err: unknown) => console.warn('Usage failed:', err instanceof Error ? err.message : String(err)))
        break
      case 'meta.menu': {
        // Bare "/meta" is handled by the argument-completion branch above
        // (it reopens the menu with the skill choices). Here we only reach the
        // run path, with a skill name supplied (e.g. Enter on "/meta <skill>").
        const invocation = parseMetaCommandInvocation(args)
        if (!invocation) break
        const { skillName, launchText } = invocation
        const originatingSessionKey = options.sessionKey.value
        const clientRequestId = createClientRequestId()
        // Save the exact request server-side before readiness/setup and retain
        // its stable identity through the eventual hidden turn.
        void runMetaInvocation({
          skillName,
          launchText,
          originatingSessionKey,
          clientRequestId,
        })
        break
      }
    }
  }

  async function executeSlashCommand(text: string): Promise<boolean> {
    if (!slashCatalogLoaded.value) await loadSlashCommands()
    const trimmed = text.trim()
    const firstWhitespace = trimmed.search(/\s/)
    const cmdText = firstWhitespace === -1 ? trimmed : trimmed.slice(0, firstWhitespace)
    const args = firstWhitespace === -1 ? '' : trimmed.slice(firstWhitespace).trimStart()
    const commandKey = slashCommandKey(cmdText)
    const cmd = slashCmds.value.find(command =>
      slashCommandKeys(command).includes(commandKey),
    )
    if (!cmd) {
      closeSlashMenu()
      options.notify(i18n.global.t('chat.slashCommands.unknown', { command: cmdText }))
      return true
    }
    selectSlashCmd(cmd, args)
    return true
  }

  return {
    slashOpen,
    slashIdx,
    metaSkillChoices,
    filteredSlashCmds,
    loadSlashCommands,
    handleSlashInput,
    closeSlashMenu,
    completeSlashCmd,
    activateSlashCmd,
    selectSlashCmd,
    executeSlashCommand,
    restoreDurableMetaDrafts,
  }
}
