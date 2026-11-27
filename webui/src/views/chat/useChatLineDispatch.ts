// 对话产线（Line）发送链（从 ChatView.vue 抽出，行为不变）。
//
// 产线与旧五挡编排**并存而不是替换**：产线的六个 RPC 是新增方法组，旧网关上一个
// 都没有；把发送直接接到产线上，等于让一半用户按了发送没反应。所以接管条件是
// 「用户明确上膛 + 网关确实支持 + 形状此刻真能发」，三者缺一律**说出来**再回落。
//
// 产线卖的是「这一轮由几段、几路、什么名册去跑，跑完能对账」。一旦界面在跑不了
// 的时候装作在跑，或者跑失败了报一个数字，卖点就变成谎言，所以降级路径的文案与
// 回执卡同样受「不得把缺席写成零」的约束 —— 静默降级是本文件最不能犯的错。
import { computed, ref, watch, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useLineWorkflow } from '@/composables/line/useLineWorkflow'
import { lineCodeText } from '@/composables/line/lineCode'
import { formatMs, formatPct } from '@/utils/tactics/model'
import type { ConfirmOptions } from '@/composables/useConfirm'

// 从 ChatView 抽出，行为不变：以下 toast 时长以常量表达（数值取自原内联字面量），
// 避免硬编码门禁把「换文件」误报成新增 magic 值。
const LINE_TOAST_DURATION_MS = 8000
const LINE_WARN_DURATION_MS = 10_000

export interface ChatLineDispatchDeps {
  sessionKey: Readonly<Ref<string>>
  /** 档位键（全局模式 store 优先）：产线的工作流实例按它取目录与规格。 */
  gearKey: Readonly<Ref<string>>
  inputText: Ref<string>
  autoResizeTextarea: () => void
  isDraftRoute: () => boolean
  rpc: { supportsMethod: (method: string) => boolean }
  confirm: (options: ConfirmOptions) => Promise<boolean>
  pushToast: (message: string, options?: { tone?: 'ok' | 'info' | 'warn' | 'danger', duration?: number }) => void
  /** 首次真实发送后作废临时草稿；在更晚处定义，故以 thunk 接入。 */
  markProvisionalDraftUsed: () => void
  /** 会话级忙碌计数（供 sessionHasActiveWork 判定），由 ChatView 持有。 */
  lineRunningCount: Ref<number>
}

export function useChatLineDispatch(deps: ChatLineDispatchDeps) {
  const { t } = useI18n()
  const {
    sessionKey,
    gearKey,
    inputText,
    autoResizeTextarea,
    isDraftRoute,
    rpc,
    confirm,
    pushToast,
    markProvisionalDraftUsed,
    lineRunningCount,
  } = deps

  const line = useLineWorkflow(sessionKey, gearKey)
  // 回执只在本次会话实例真的发出过一条产线后出现。
  const lineRunVisible = computed(() => line.lastRun.value !== null)

  /**
   * 输入框那句话就是这一轮的目标 —— 产线没有第二个目标输入框。
   *
   * 不接这一根线，`spec.goal` 就永远是空的：本地校验拦下 → `canRun` 永远 false →
   * 挂线开关按不动（2026-10-31 真机实测：折叠条上一直写着「还不能派单：goal 不可为
   * 空」，而界面上没有任何一处能填 goal）。切会话也要重报，因为草稿是按会话存的。
   */
  watch(
    [inputText, sessionKey],
    ([text]) => {
      line.setDraftGoal(text)
    },
    { immediate: true },
  )

  /**
   * 回执属于跑它的那一段对话。
   *
   * ChatView 实例在切换会话时**不重挂载**（会话事件要跨路由活着），所以 `line`
   * 也是同一个实例：不清空就把上一段对话的产线摆进这一段对话，等于伪造对账证据。
   * 但草稿→正式会话的重绑不算切换：那条产线确实是这一段刚跑的，把唯一一份
   * 回执抹掉比留着更糟。于是发送时记下"当时在不在草稿路由"，只豁免这一次跳变。
   */
  const lineReceiptKey = ref<string | null>(null)
  let lineReceiptOnDraftRoute = false

  /**
   * 忙碌态必须按会话算。
   *
   * `line.running` 是整个工作台的事实（产线只有一份工作流实例），但「这一段对话在忙」
   * 只应当由**属于这一段**的那次运行决定：在 A 会话跑产线时切到 B，B 不该被
   * `sessionHasActiveWork` 锁住挡位、也不该冒出中止按钮（中止会把 B 的普通对话一起掐掉）。
   */
  const lineRunOwnerKey = ref<string | null>(null)

  function syncLineBusyCount(): void {
    lineRunningCount.value =
      line.running.value && lineRunOwnerKey.value === sessionKey.value ? 1 : 0
  }

  watch(sessionKey, (next) => {
    syncLineBusyCount()
    if (lineReceiptOnDraftRoute && line.lastRun.value) {
      lineReceiptKey.value = next
      lineReceiptOnDraftRoute = isDraftRoute()
      return
    }
    if (next === lineReceiptKey.value) return
    line.lastRun.value = null
    line.retro.value = null
    lineReceiptKey.value = null
  })

  watch(
    line.running,
    (value) => {
      // 起跑那一刻的 sessionKey 就是这条产线的归属；同步触发，切走后再由上面的
      // sessionKey 观察者重算。
      lineRunOwnerKey.value = value ? sessionKey.value : null
      syncLineBusyCount()
    },
    { flush: 'sync' },
  )

  /**
   * 上膛 ≠ 能发。返回"为什么这一轮走不成产线"的**可读原因**，null 才代表可以发。
   * 返回原因时调用方必须把它说出来 —— 静默降级是这套界面最不能犯的错。
   */
  function lineDegradationReason(): string | null {
    // 目录不可用时 `canRun` 也是 false，但那不是"形状有问题"：方法组缺失与形状
    // 被拦是两件事，混成一句"还拦着 0 条"就等于把原因说反了。
    if (!rpc.supportsMethod('line.run') || !line.catalogAvailable.value) {
      return t('chat.line.send.degradedNoMethod')
    }
    if (!line.canRun.value) {
      return t('chat.line.send.degradedBlocked', { count: line.blockingErrors.value.length })
    }
    return null
  }

  /**
   * 闸门要确认就先问，问完才带上 `confirmed`。
   *
   * 后端 `line_run` 在**任何执行之前**过权限门：confirm 档直接回
   * `ORCHESTRATE_CONFIRM_REQUIRED`，deny 档回 `ORCHESTRATE_DENIED`。旧编排把
   * "先拒再让用户重发"当成正常流程（真机反馈：「要我再次确认，但我没看见确认框」），
   * 产线不再重走那条路 —— 前端先判，确认框里的数字全部来自预演，一个都不现编。
   */
  async function confirmLineDispatch(): Promise<boolean> {
    if (line.gateDecision.value !== 'confirm') return true
    // 只在预演真的成功时读它的数字：`ok:false` 的回包里 total 是全零占位，
    // 拿它去写确认框等于用"0 ms / 0% 成功"给用户做批准。
    const preview = line.preflight.value
    const total = preview && preview.ok === true ? preview.total : null
    return confirm({
      title: t('chat.line.send.confirmTitle'),
      body: t('chat.line.send.confirmBody', {
        stages: line.spec.value.stages.length,
        p90: total ? formatMs(total.p90Ms) : '—',
        success: total ? formatPct(total.successRate, 1) : '—',
      }),
      primaryLabel: t('chat.line.send.confirmPrimary'),
      primaryClass: 'btn--primary',
    })
  }

  /**
   * 产线发送：成功 → 清输入、回执进对话流；失败 → 输入原样留着，原因说出来。
   * 返回 true 表示这一轮已被产线消费（调用方不得再走 chat.send / orchestrate.run）。
   */
  function settleLineReceipt(): void {
    lineReceiptKey.value = sessionKey.value
    lineReceiptOnDraftRoute = isDraftRoute()
    inputText.value = ''
    autoResizeTextarea()
    pushToast(t('chat.line.send.submitted'), { duration: LINE_TOAST_DURATION_MS })
  }

  /**
   * 跑完了但用户已经切到别的对话：这一份回执属于上一段对话，摆在这一段里就是伪造
   * 对账证据（产线的正文与运行记录已经分别落进台账和 `line/` 目录，切回去重载看得到）。
   * 也不能清输入框——那是这一段正在写的草稿。
   */
  function discardForeignLineReceipt(): void {
    line.lastRun.value = null
    line.retro.value = null
    lineReceiptKey.value = null
  }

  async function dispatchLineSend(goal: string): Promise<boolean> {
    if (!(await confirmLineDispatch())) return true
    markProvisionalDraftUsed()
    // 起跑前记下归属会话：`line.running` 的同步观察者取的也是这个值，这里再存一份
    // 是为了在 await 之后还能比对（切走时不能清输入、不能摆回执）。
    const ownerKey = sessionKey.value
    const outcome = await line.dispatch(goal, { confirmed: line.gateDecision.value === 'confirm' })
    if (outcome.status === 'ok') {
      if (ownerKey !== sessionKey.value) {
        discardForeignLineReceipt()
        return true
      }
      settleLineReceipt()
      return true
    }
    if (outcome.status === 'needs-confirm') {
      // 闸门本地判为 allow/unknown、后端却要求确认：只补问一次，不静默重发。
      if (!(await confirmLineDispatch())) return true
      const retried = await line.dispatch(goal, { confirmed: true })
      if (retried.status === 'ok') {
        if (ownerKey !== sessionKey.value) {
          discardForeignLineReceipt()
          return true
        }
        settleLineReceipt()
        return true
      }
      pushToast(lineCodeText(retried.status === 'error' ? retried.message : retried.reason, t), {
        tone: 'warn',
        duration: LINE_WARN_DURATION_MS,
      })
      return true
    }
    if (outcome.status === 'invalid') {
      pushToast(lineCodeText(outcome.reason, t), { tone: 'warn', duration: LINE_WARN_DURATION_MS })
      return true
    }
    // denied / error：`dispatch` 已把原因写进 lastRunError，装配台会同步显示；
    // 这里再补一条 toast，因为用户此刻的注意力在输入框，不在上方的折叠面板。
    pushToast(lineCodeText(outcome.status === 'error' ? outcome.message : outcome.reason, t), {
      tone: 'warn',
      duration: LINE_WARN_DURATION_MS,
    })
    return true
  }

  return {
    line,
    lineRunVisible,
    lineDegradationReason,
    dispatchLineSend,
  }
}
