/** 对话布局判定（`.topbar--chat` / `.content--chat` / 侧栏与顶栏的对话分支共用）。
 *
 * 为什么不用 `$route.path === '/chat'` 绝对全等：webui 由回环网关挂在 `/control/`
 * 下（见 `router/index.ts` 的 basePath）。vue-router 内部导航会剥掉 base，但任何
 * 在路由解析之外拿到的路径 —— 深链还原、服务端注入、e2e 夹具、以及未走
 * `router.resolve()` 的裸 location —— 仍然是 `/control/chat`。绝对全等会把这些
 * 一概判成「不是对话」，`.topbar--chat` 就会时有时无。
 *
 * 判定顺序：
 *   1. **路由 `name`**：`sharedRoutes.ts` 唯一注册的 `chat` / `chat-new`。名字由
 *      路由表赋值，对挂载前缀、base 剥离、尾斜杠全部免疫 —— 最稳的一档，选它。
 *   2. `name` 缺失（未注册路由 / 路由解析前的裸 location）时回退到**规范化路径**：
 *      只认「裸路径」与网关挂载前缀（`/control`）两种形态，精确全等。
 *
 * 为什么回退不用 `endsWith('/chat')`：它只看字符串形状，`/settings/chat` 这类
 * 页内子路径会被一起判中；而「剥掉首段再比」同样分不清 `/control/chat` 与
 * `/settings/chat`（都是两段）。挂载前缀是有限且已知的（webui 只由回环网关
 * 托管在 `/control`，见 `router/index.ts:16-20`），显式列出来最精确。
 */
export const CHAT_ROUTE_NAMES = ['chat', 'chat-new'] as const

/** 已知的挂载前缀：'' = 直接挂在根（静态托管 / 测试），'/control' = 回环网关。 */
const MOUNT_PREFIXES = ['', '/control'] as const

const CHAT_NAMES = new Set<string>(CHAT_ROUTE_NAMES)

/** 规范化路径兜底：`/control` 前缀与尾斜杠都不影响结果，其余前缀一律不命中。 */
export function isChatRoutePath(path: string): boolean {
  const trimmed = path.replace(/\/+$/, '')
  return MOUNT_PREFIXES.some(
    prefix => trimmed === `${prefix}/chat` || trimmed === `${prefix}/chat/new`,
  )
}

/** 路由对象 → 是否对话布局。`name` 优先，缺失时退回规范化路径。 */
export function isChatRouteLocation(route: { name?: unknown; path?: string }): boolean {
  if (typeof route.name === 'string' && CHAT_NAMES.has(route.name)) return true
  return isChatRoutePath(route.path ?? '')
}

/**
 * 满幅工作区判定（`.content--stage`）：画布这类「内容本身就是工作区」的页面不吃
 * 阅读页的宽边距与居中限宽。判据与对话布局同源：路由 `name` 优先，缺失时退回
 * 规范化路径，对 `/control` 挂载前缀与尾斜杠免疫。
 *
 * 目前只登记制片台：它的画布在 1440×900 下被阅读页边距吃掉左右各约 65px、
 * 底部约 60px（2026-11-25 实测）。其他画布类路由要先核过自身布局再登记。
 */
export const STAGE_ROUTE_NAMES = ['studio'] as const
const STAGE_PATHS = ['/studio'] as const
const STAGE_NAMES = new Set<string>(STAGE_ROUTE_NAMES)

export function isStageRouteLocation(route: { name?: unknown; path?: string }): boolean {
  if (typeof route.name === 'string') return STAGE_NAMES.has(route.name)
  const trimmed = (route.path ?? '').replace(/\/+$/, '')
  return MOUNT_PREFIXES.some(prefix => STAGE_PATHS.some(path => trimmed === `${prefix}${path}`))
}
