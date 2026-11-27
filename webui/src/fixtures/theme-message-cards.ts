// 主题消息件夹具的样式入口。
//
// 为什么需要它：对话页的消息级卡片要真实会话才渲染，把「真实网关」当 CI 判据
// 会让守卫随会话数据/网络抖动而红。这里用同一套样式表 + 固定 DOM + `?theme=`
// 参数，把「选择器 → 角色令牌」的解析过程变成确定性可重放的读数。
//
// 只加载审计相关的样式层，顺序与 src/main.ts 保持一致（foundation 由 base.css
// 内的 @import 带入）。不挂 Vue、不发 RPC、不读 localStorage。
import '../assets/base.css'
import '../themes/tokens'
import '../styles/control-visual-system.css'
import '../styles/chat-shared.css'
import '../styles/chat-surface-v2.css'
import '../styles/apple-modern.css'

const THEMES = [
  'light',
  'dark',
  'arctic',
  'ink',
  'terminal',
  'crt-green',
  'ember',
  'liquid-glass',
  'marguerite-night',
  'miami',
  'synthwave',
  'vapor',
]

const requested = new URLSearchParams(location.search).get('theme') || 'light'
document.documentElement.setAttribute(
  'data-theme',
  THEMES.includes(requested) ? requested : 'light',
)
