/**
 * 制片台 AI 对话卡片的默认状态规则，与启动报错的去重。
 *
 * 抽成纯函数的理由：StudioView 要挂载整条子组件树才能测，而「什么时候默认展开」
 * 这件事本身只有几个布尔输入，单独可测才钉得住。
 */

/** 用户在本次会话里对 AI 对话卡片做过的手动选择。 */
export type PanelChoice = 'open' | 'closed'

/** 选择只记在 sessionStorage：换一次会话就回到默认，不替用户长期记住。 */
export const PANEL_CHOICE_KEY = 'marguerite.studio.panelChoice'

function sessionStore(): Storage | null {
  return typeof sessionStorage === 'undefined' ? null : sessionStorage
}

export function readPanelChoice(storage?: Storage | null): PanelChoice | null {
  try {
    const value = (storage === undefined ? sessionStore() : storage)?.getItem(PANEL_CHOICE_KEY)
    return value === 'open' || value === 'closed' ? value : null
  } catch (error) {
    console.warn('[studio] 读取右栏偏好失败，按默认处理', error)
    return null
  }
}

export function savePanelChoice(choice: PanelChoice, storage?: Storage | null): void {
  try {
    ;(storage === undefined ? sessionStore() : storage)?.setItem(PANEL_CHOICE_KEY, choice)
  } catch (error) {
    console.warn('[studio] 保存右栏偏好失败，本次会话内仍然生效', error)
  }
}

export interface PanelDefaultInput {
  /** 本次会话里用户的手动选择；没有则为 null。 */
  choice: PanelChoice | null
  hasProject: boolean
}

/**
 * AI 对话卡片该不该展开。
 *
 * - 没选过：一律收着。落台第一眼只给画布——对话以画布底部的一枚胶囊候着，
 *   点开才浮成卡片。屏宽不再是默认展开的理由：宽屏默认展开同样会把画布夹窄
 *   （2026-11-25 实测 1440×900 下两块悬浮板只剩约 290px 可见画布）。
 * - 用户手动选过：尊重选择；只有「没有项目可渲染」时才不展开。手动点开时即使接口
 *   报错也要打开——面板自己会说明错误，按钮不能看起来像失灵。
 */
export function defaultPanelOpen(input: PanelDefaultInput): boolean {
  return input.choice === 'open' && input.hasProject
}

/**
 * 启动阶段的报错去重：项目接口与能力接口常常因同一个原因失败，
 * 文案一模一样时只留一条，顺序保持传入顺序。
 */
export function uniqueMessages(messages: ReadonlyArray<string | null | undefined>): string[] {
  const out: string[] = []
  for (const raw of messages) {
    const text = raw?.trim()
    if (text && !out.includes(text)) out.push(text)
  }
  return out
}
