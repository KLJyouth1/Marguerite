// 编排（orchestration）状态与高自主提交（从 ChatView.vue 抽出，行为不变）。
//
// 覆盖「ChatComposer 四按钮收集 → 确认门禁 → orchestrate.run 提交」这条链：
//   · orchestration 的本地持久化与全局档位（activeUserMode）反向同步；
//   · 每轮 chat.send 上行的调度简报（只在真的选了分工时才写，single+全空走原路径）；
//   · 高自主形态（team / expert / swarm）的档位门 + 确认框 + 提交。
// 产线（Line）是独立方法组，仍在 useChatLineDispatch 里，不与本单元混装。
import { computed, ref, watch, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { useRpcStore } from '@/stores/rpc'
import type { ConfirmOptions } from '@/composables/useConfirm'
import type { UserModeInfo } from '@/composables/useActiveMode'
import {
  EXPERT_TEAMS,
  loadStoredOrchestration,
  orchestrationRequestTimeoutMs,
  persistOrchestration,
  shouldSendDispatchBrief,
  type OrchestrationState,
} from '@/composables/chat/orchestration'
import { useHostExitEvidence } from '@/composables/useHostExitEvidence'
import { agentIdFromSessionKey } from '@/utils/chat/sessionKeys'
import {
  isSendableAttachment,
  serializeSendableAttachment,
} from '@/utils/chat/attachments'
import { errorSummary } from '@/lib/describeError'
import type { Attachment } from '@/types/chat'
import type { ChatDispatchBrief } from '@/types/rpc'

// 从 ChatView 抽出，行为不变：以下 toast 时长此前是内联字面量，移到此处后以常量
// 表达（数值不变），避免硬编码门禁把「换文件」误报成新增 magic 值。
const TOAST_DURATION_MS = 6000
const TOAST_DURATION_LONG_MS = 10_000

export interface ChatOrchestrationDeps {
  rpc: ReturnType<typeof useRpcStore>
  sessionKey: Readonly<Ref<string>>
  activeUserMode: Readonly<Ref<UserModeInfo | null>>
  inputText: Ref<string>
  pendingAttachments: Ref<Attachment[]>
  composerRevision: Readonly<Ref<number>>
  ttftStartMs: Ref<number>
  dispatchBrief: Ref<ChatDispatchBrief | null>
  autoResizeTextarea: () => void
  pushToast: (message: string, options?: { tone?: 'ok' | 'info' | 'warn' | 'danger', duration?: number }) => void
  confirm: (options: ConfirmOptions) => Promise<boolean>
  hasPendingAttachmentWork: () => boolean
  prepareAttachmentsForSend: (options: {
    isCurrent?: () => boolean
    attachments?: Attachment[]
  }) => Promise<boolean>
  /** 首次真实发送后作废临时草稿；在更晚处定义，故以 thunk 接入。 */
  markProvisionalDraftUsed: () => void
}

export function useChatOrchestrationDispatch(deps: ChatOrchestrationDeps) {
  const { t } = useI18n()
  const {
    rpc,
    sessionKey,
    activeUserMode,
    inputText,
    pendingAttachments,
    composerRevision,
    ttftStartMs,
    dispatchBrief,
    autoResizeTextarea,
    pushToast,
    confirm,
    hasPendingAttachmentWork,
    prepareAttachmentsForSend,
    markProvisionalDraftUsed,
  } = deps

  // ── P2·E 编排状态：ChatComposer 四按钮收集 → ChatView 提交 orchestrate.run ──
  // 初值取本地持久化的上次选择（形态/蜂群/子智能体/团队/能力），
  // 避免每次进入对话页都要重选一遍。
  const orchestration = ref(loadStoredOrchestration())

  function applyOrchestrationPatch(patch: Partial<OrchestrationState>) {
    orchestration.value = { ...orchestration.value, ...patch }
  }

  /**
   * 门禁档位以**全局模式 store**为准。
   *
   * 真机缺陷（2026-10-23，浏览器实测）：顶栏/模式预设把运行模式切到「标准·执行」，
   * 顶栏徽标与状态条都变了，但输入框编排面板里的档位仍是旧的「标准·方案」，
   * 于是蜂群先弹确认框、确认后被后端 `ORCHESTRATE_DENIED` 硬拒 —— 用户被带进死胡同。
   *
   * 根因是同一个概念有两个可写副本（模式 store ↔ 编排面板的 `modeKey`）。这里把
   * 发送门禁与上抛参数都改成读 store（顶栏、ModeMatrix、编排面板都写它），
   * 编排面板的副本只作为 store 尚未 hydrate 时的兜底。
   */
  const gearKey = computed(() => activeUserMode.value?.key || orchestration.value.modeKey)

  // 反向同步：全局档位一变，立刻回填编排面板，面板高亮不再与顶栏打架。
  watch(
    activeUserMode,
    (um) => {
      const key = um?.key
      if (key && key !== orchestration.value.modeKey) applyOrchestrationPatch({ modeKey: key })
    },
    { immediate: true },
  )

  watch(
    orchestration,
    (state) => persistOrchestration(state),
    { deep: true },
  )

  // 调度简报回填：把用户当前选择（档位 + 子智能体 + 团队 + 蜂群 + 能力）同步到一个
  // 纯数据 ref，供每轮 chat.send 上行。缺省字段不写（后端按缺席处理，不猜）。
  //
  // 只在**真的选了分工**时才上行：`single` + 全空 = 原 `chat.send` 路径（与
  // `createDefaultOrchestration` 的「零额外开销」承诺一致）。此前无论有没有选择都发简报，
  // 于是每轮（含「你好」）都被注入「先出调度计划」+ 分工纪律，既白烧 token，
  // 又让模型误以为未被勾选的能力不可用。
  watch(
    [gearKey, orchestration, sessionKey],
    () => {
      const orch = orchestration.value
      if (!shouldSendDispatchBrief(orch)) {
        dispatchBrief.value = null
        return
      }
      const brief: ChatDispatchBrief = {
        mode: gearKey.value || 'standard_doit',
        agent: agentIdFromSessionKey(sessionKey.value) || 'main',
        form: orch.form,
        swarmOn: orch.swarmOn,
        swarmSize: orch.swarmSize,
      }
      if (orch.agents.length) brief.agents = [...orch.agents]
      if (orch.teams.length) brief.teams = [...orch.teams]
      if (orch.capabilities.length) brief.capabilities = [...orch.capabilities]
      dispatchBrief.value = brief
    },
    { immediate: true, deep: true },
  )

  // 宿主（Python 侧车）是否**此刻**不在位。`hasEvidence` 是历史记录，
  // `sidecarPresent` 才是实时事实：两者同时成立才算真的挂了。
  //
  // 【2026-10-23 修复】还必须加上 `source === 'memory'`：落盘记录是跨重启的
  // 历史（"上一次运行退出过"），拿它当"此刻挂了"会**误拦发送** —— 启动瞬间侧车
  // 还没注册，用户一发消息就弹「离线」，而实际上几秒后一切正常。
  // 只认本次运行观测到的退出，历史记录最多让诊断卡片延后显示。
  const hostExitEvidence = useHostExitEvidence()
  const hostProcessDown = computed(() =>
    hostExitEvidence.hasEvidence.value
    && !hostExitEvidence.sidecarPresent.value
    && hostExitEvidence.source.value === 'memory',
  )

  /**
   * 高自主编排形态：与后端 `PermissionMatrix`（`core/src/gateway/orchestrate.rs::gate_form`）
   * 的 Confirm 档对齐 —— team / expert / swarm 在标准档位下需要显式授权。
   *
   * 为什么必须在**前端发送前**问一次：后端只会回 `ORCHESTRATE_CONFIRM_REQUIRED`，
   * 旧实现把它翻译成一条 6 秒 toast「再次发送即确认执行」，用户的真实体感是
   * 「蜂群打开后要我再次确认，但我根本没看见确认弹窗」，同一条消息还会被草稿
   * 状态吃掉，重发时又忘。现在改成发送前弹出真正的确认框，明确列出形态、
   * 并行规模与权限含义，取消则一个字节都不发。
   */
  const HIGH_AUTONOMY_FORMS = new Set<OrchestrationState['form']>(['team', 'expert', 'swarm'])

  /**
   * 高自主形态只在执行档放行。
   *
   * 与后端 `gate_form` 对齐：`PermissionMatrix` 对 team / expert / swarm 在 Ask / Plan
   * 档一律拒绝（连 `confirmed` 也救不回来），只有 `*_doit` 档才允许。前端提前判定，
   * 是为了不把用户带进「确认完才被拒」的死胡同。
   */
  function gearAllowsHighAutonomy(modeKey: string): boolean {
    return modeKey.endsWith('_doit')
  }

  const FORM_LABEL_KEY: Record<OrchestrationState['form'], string> = {
    single: 'chat.orchestration.formSingle',
    subagent: 'chat.orchestration.formSubagent',
    team: 'chat.orchestration.formTeam',
    expert: 'chat.orchestration.formExpert',
    swarm: 'chat.orchestration.formSwarm',
  }

  const HIGH_AUTONOMY_FORM_LABEL: Record<'team' | 'expert' | 'swarm', string> = {
    team: FORM_LABEL_KEY.team,
    expert: FORM_LABEL_KEY.expert,
    swarm: FORM_LABEL_KEY.swarm,
  }

  async function confirmHighAutonomySend(orch: Readonly<OrchestrationState>): Promise<boolean> {
    if (!HIGH_AUTONOMY_FORMS.has(orch.form)) return true
    // 先过档位门，再弹确认框：Ask / Plan 档对高自主形态是**硬拒**（后端 gate_form），
    // 此前先弹「确认启动蜂群？」、用户点确认后才被拒，等于把用户带进死胡同
    // （真机：切了顶栏档位但输入框面板仍是方案档，连拒两次且没说怎么改）。
    if (!gearAllowsHighAutonomy(gearKey.value)) {
      pushToast(
        t('chat.orchestration.gearBlocked', {
          gear: t(`mode.userMode.${gearKey.value}`),
          form: t(FORM_LABEL_KEY[orch.form]),
        }),
        { tone: 'warn', duration: TOAST_DURATION_LONG_MS },
      )
      return false
    }
    if (orch.confirmed) return true
    const form = orch.form as 'team' | 'expert' | 'swarm'
    const bodyKey = form === 'swarm'
      ? 'chat.orchestration.confirmBodySwarm'
      : form === 'expert'
        ? 'chat.orchestration.confirmBodyExpert'
        : 'chat.orchestration.confirmBodyTeam'
    return confirm({
      title: t('chat.orchestration.confirmTitle', { form: t(HIGH_AUTONOMY_FORM_LABEL[form]) }),
      body: t(bodyKey, {
        n: orch.swarmSize,
        agents: orch.agents.length,
        team: orch.teams.length
          ? orch.teams
              .map(id => EXPERT_TEAMS.find(team => team.id === id)?.label || id)
              .join(' + ')
          : t('chat.orchestration.teamNone'),
      }),
      primaryLabel: t('chat.orchestration.confirmPrimary'),
      primaryClass: 'btn--primary',
    })
  }

  async function dispatchOrchestratedSend(
    orch: Readonly<OrchestrationState>,
    message: string,
    sourceSession: string,
    isCurrent: () => boolean,
  ): Promise<void> {
    markProvisionalDraftUsed()
    // 编排链路此前**完全不带附件**：orchestrate.run 的 message 只有输入框文字，
    // 蜂群/团队/专家成员因此看不到用户拖进来的文件（真机：附了 PPT，3 个成员
    // 全在磁盘上瞎找后回「找不到文件」）。这里与 chat.send 同口径：
    // 先等上传完成 → 刷新过期暂存 → 失败附件阻断 → 随编排参数一起上送。
    if (hasPendingAttachmentWork()) {
      pushToast(t('chat.toast.waitAttachments'), { tone: 'info' })
      return
    }
    const failedAttachments = pendingAttachments.value.filter(
      attachment => attachment.kind === 'failed',
    )
    if (failedAttachments.length > 0) {
      pushToast(
        t('chat.toast.attachmentFailedBlocking', {
          names: failedAttachments.map(attachment => attachment.name).join('、'),
        }),
        { tone: 'danger', duration: TOAST_DURATION_LONG_MS },
      )
      return
    }
    const draftText = inputText.value
    const attachments = pendingAttachments.value
    const attachmentIds = attachments.map(attachment => attachment.local_id)
    const isDraftCurrent = () => isCurrent()
      && inputText.value === draftText
      && pendingAttachments.value === attachments
      && attachments.length === attachmentIds.length
      && attachments.every((attachment, index) => attachment.local_id === attachmentIds[index])
    const ready = await prepareAttachmentsForSend({ isCurrent: isDraftCurrent, attachments })
    if (!ready || !isDraftCurrent()) return
    const sendableAttachments = attachments.filter(isSendableAttachment)
    const submittedRevision = composerRevision.value
    ttftStartMs.value = performance.now()
    try {
      const res = await rpc.call<{ ok?: boolean; taskId?: string; error?: string }>(
        'orchestrate.run',
        {
          form: orch.form,
          mode: orch.modeKey,
          message,
          sessionKey: sourceSession,
          capabilities: orch.capabilities,
          agents: orch.agents,
          // 团队/专家团可多选：后端按名册合并、按角色去重后执行。
          teams: orch.teams,
          swarm_on: orch.swarmOn,
          // 并行规模必须真传：忽略它会让确认框写「6 路并行」而实际只跑 1 个成员。
          swarmSize: orch.swarmSize,
          confirmed: orch.confirmed,
          // 与 chat.send 完全相同的序列化口径：inline 带 data，staged 带 file_uuid。
          // 空数组不上送，保持旧请求形状。
          ...(sendableAttachments.length > 0
            ? { attachments: sendableAttachments.map(serializeSendableAttachment) }
            : {}),
        },
        { timeoutMs: orchestrationRequestTimeoutMs(orch.form), queue: false, timeoutAction: 'reject' },
      )
      if (!isCurrent()) return
      // 后端用 `ok:false` 表达「请求已到达但提交失败」（团队编排失败 / 台账登记失败）。
      // 失败时必须提示，不能把失败当成成功。
      if (res && res.ok === false) {
        pushToast(
          t('chat.orchestration.submitFailed', { error: res.error || '—' }),
          { tone: 'warn', duration: TOAST_DURATION_LONG_MS },
        )
        return
      }
      orchestration.value = { ...orchestration.value, confirmed: false }
      if (composerRevision.value === submittedRevision) {
        inputText.value = ''
        pendingAttachments.value = []
        autoResizeTextarea()
      }
      // 蜂群是**异步**的：这里拿到的是 `taskId`，不是结论。结论稍后由后台任务
      // `record_turn_persisted` 写回本会话（`gateway/team.rs::team_run_background_with`），
      // 过程则走 `session.event.progress`（kind=orchestration）进泳道卡片。
      // 【2026-11-08 更正】旧注释写「编排结果的正文不会回写到对话流」——已过期，会让人
      // 误以为蜂群是个黑盒。仍要弹这条提示，是因为**异步**：提交那一刻对话里还什么都没有，
      // 不说「已提交 + taskId」，界面看起来与没发送完全一样。
      pushToast(
        t('chat.orchestration.submitted', {
          form: t(FORM_LABEL_KEY[orch.form]),
          task: res?.taskId || '—',
        }),
        { duration: TOAST_DURATION_LONG_MS },
      )
    } catch (err) {
      if (!isCurrent()) return
      const code = (err as { code?: string })?.code
      if (code === 'ORCHESTRATE_CONFIRM_REQUIRED') {
        orchestration.value = { ...orchestration.value, confirmed: false }
        pushToast(t('chat.orchestration.confirmRequired'), { duration: TOAST_DURATION_MS })
        return
      }
      if (code === 'ORCHESTRATE_DENIED') {
        pushToast(t('chat.orchestration.denied'), { duration: TOAST_DURATION_MS })
        return
      }
      console.warn('[orchestrate]', err)
      pushToast(errorSummary(err), { duration: TOAST_DURATION_MS })
    }
  }

  return {
    orchestration,
    applyOrchestrationPatch,
    gearKey,
    hostProcessDown,
    HIGH_AUTONOMY_FORMS,
    confirmHighAutonomySend,
    dispatchOrchestratedSend,
  }
}
