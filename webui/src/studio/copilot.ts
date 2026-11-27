/**
 * 画布 AI 面板的本地指令解析。
 *
 * 只负责「能从一句话里确定地抽出创建意图」这一小段；抽不出就返回 null，
 * 交给真实聊天链路回答。这样创建类指令不依赖模型是否听话，也不会把
 * 「随便聊聊」误判成写项目。
 */

export interface CopilotShotSpec {
  title: string
  action: string
}

export interface CopilotShotPlan {
  kind: 'create-shots'
  specs: CopilotShotSpec[]
}

const CN_DIGITS: Record<string, number> = {
  零: 0,
  一: 1,
  二: 2,
  两: 2,
  三: 3,
  四: 4,
  五: 5,
  六: 6,
  七: 7,
  八: 8,
  九: 9,
}

const CN_UNITS: Record<string, number> = { 十: 10, 百: 100 }

/** 「3」「三」「十二」「二十三」→ 数字；无法识别返回 null。 */
export function parseCopilotCount(raw: string): number | null {
  const text = raw.trim()
  if (!text) return null
  if (/^\d+$/.test(text)) return Number.parseInt(text, 10)
  let total = 0
  let current = 0
  for (const char of text) {
    if (char in CN_DIGITS) {
      current = CN_DIGITS[char]
      continue
    }
    const unit = CN_UNITS[char]
    if (!unit) return null
    total += (current || 1) * unit
    current = 0
  }
  return total + current || null
}

function summarize(text: string): string {
  return (
    text
      .replace(/^(请|请帮我|帮我|给我|麻烦|劳驾)+/g, '')
      .replace(/^(新建|创建|添加|加|生成|做|来)\s*/g, '')
      .replace(/[。！!？?]+$/g, '')
      .trim()
      .slice(0, 24) || '新分镜'
  )
}

function splitTitles(tail: string): string[] {
  return tail
    .split(/[、,，;；\n/|]+/)
    .map(item => item.replace(/^(?:第[一二三四五六七八九十\d]+[个条张]?|[-•*\d.、\s]+)/, '').trim())
    .filter(Boolean)
}

/**
 * 识别创建分镜 / 节点的指令：
 * - 新建 3 个分镜
 * - 创建分镜：雨夜街头、便利店、出租车
 * - 把这段拆成三个镜头：……
 * - 加一个节点
 * 返回 null 表示不是创建指令（交给聊天链路）。
 */
export function parseCanvasCommand(text: string): CopilotShotPlan | null {
  const input = text.trim()
  if (!input) return null
  if (!/(分镜|镜头|节点|画面)/.test(input)) return null

  const hasCreateVerb = /(新建|创建|添加|加|拆成|拆|做|来|补|生成)/.test(input)
  if (!hasCreateVerb) return null
  // 「生成第 3 个分镜」「生成 S3」是执行已有节点，不是新建。
  if (/(?:生成|渲染|跑)\s*(?:第|S\s*\d)/i.test(input)) return null
  if (/(删除|删掉|移除|重命名|改名)\s*(?:第|S\s*\d|\d)/i.test(input)) return null

  const countMatch = input.match(
    /(\d+|[零一二两三四五六七八九十百]+)\s*(?:个|条|张|组|幕)?\s*(?:新的?)?\s*(?:分镜|镜头|节点|画面)/,
  )
  let count = countMatch ? parseCopilotCount(countMatch[1]) : null

  const colon = input.search(/[：:]/)
  const titles = colon >= 0 ? splitTitles(input.slice(colon + 1)) : []
  if (!count && titles.length) count = titles.length
  if (!count) count = 1
  if (count <= 0) return null

  // 用「数量」与「标题列表」的较大值，避免「创建 3 个：A、B」只落两个。
  const total = Math.min(Math.max(count, titles.length), 20)
  const specs: CopilotShotSpec[] = []
  for (let index = 0; index < total; index += 1) {
    const title = titles[index] || (total === 1 ? summarize(input) : `分镜 ${index + 1}`)
    specs.push({ title, action: titles[index] || input })
  }
  return { kind: 'create-shots', specs }
}
