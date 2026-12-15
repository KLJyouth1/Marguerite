// 必须是第一个 import：router/index.ts 在模块顶层就 getPlatform() 并捕走结果，
// 晚于 import 求值安装桥会被永久固化成 web 平台。详见该文件头部注释。
import './platform/desktopBridgeBoot'
import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { router } from './router'
import i18n from './i18n'
import { migrateLegacyStorageKeys } from './utils/storageMigration'
import { installAppControl } from './utils/appControl'
import { installAttentionLayer } from './components/ui/registerAttentionLayer'
import { installProvenanceDrawer } from './components/shell/registerProvenance'
import { installTipLayer, vTip } from './directives/tip'
import { useAppStore } from './stores/app'
import { useRpcStore } from './stores/rpc'
import { startBootWatchdog } from './shell/boot/watchdog'
import { installDesktopLicenseSync } from './composables/desktopLicenseSync'
import 'katex/dist/katex.min.css'
// 应用级层级 token（z-index 唯一真源）：必须先于各样式表定义。
import './styles/layers.css'
// 视觉基线令牌层（Task 0.3 定义 / Task 1.1 引入）：definition-only，只含 :root 的
// --vb-* 自定义属性，没有任何选择器规则，因此与下面的主题层不抢优先级。
// 消费面是**文档级表面**（BCA / 表格 / 封面）；控制台界面继续用既有 --fs-* / --sp-*，
// 所以把它放在 token 层（layers 之后、base.css 之前）而不是任何组件样式之后。
import './styles/visual-baseline.css'
import './assets/base.css'
import './assets/boot.css' // boot splash: first-paint → mount handoff
// 工作台模式识别层（Video / Coding / Office / Home）：只提供 --mode-accent，
// 不接管主题令牌；全局钩子由 App.vue 写入 html[data-ws-mode]。
import './styles/mode-shell.css'
import './themes/tokens' // eagerly bundles every value theme's token block
import './styles/control-visual-system.css'
import './styles/route-fx.css'
import './styles/chat-markdown.css'
import './styles/ink-typeset.css' // Track F: ink/CLReq typography layer (ink theme only)
import './styles/chat-shared.css'
// 对话画布设计层（间距/字号/版式/动效/四档视口）：只作用于 .chat.chat-surface-v2。
import './styles/chat-surface-v2.css'
import './styles/apple-modern.css'
// 外壳可读性下限：字号 / 点击热区 / 背景 scrim（不接管业务组件排版）。
import './styles/shell-a11y.css'
// 注意力系统：货架的布局 + 因果动效语态 （tokens 全走 foundation.css）。
import './styles/attention-system.css'
// 控制台刷新层：页头/章节/卡片/表格/空状态/焦点环的统一版式原语（只加法，不改结构）。
import './styles/console-refresh.css'

// 桌面桥已在首个 import（desktopBridgeBoot）中安装完毕，此处不再重复。

// 旧版 marguerite.* 存储键 → marguerite.* 一次性迁移，必须在任何读取
// storage 的模块（appStore.initTheme / rpcStore.init）初始化之前执行。
migrateLegacyStorageKeys()

const app = createApp(App)
app.use(createPinia())
app.use(router)
app.use(i18n)

// 应用自控：把「枚举/点击/填写/按键/逐路由巡检」挂到 window.MargueriteAppControl，
// 供页面内面板与外部浏览器自动化共用（router 就绪后安装，避免循环依赖）。
installAppControl(router)

// 注意力货架：注册进 shell.overlay 插槽（幂等，HMR 重跑不会重复注册）。
installAttentionLayer()
// 记忆溯源抽屉：同一个 shell.overlay 插槽，独立的 append-only 贡献（幂等）。
installProvenanceDrawer()

// 统一悬停提示层：把原生 `title=`（~1s、不可样式化、键盘不可达）换成 420ms 的
// 深色药丸。单例节点 + 全局指令，两者都幂等（HMR 重跑不会重复挂载）。
installTipLayer()
app.directive('tip', vTip)

const appStore = useAppStore()
appStore.initTheme()

const rpcStore = useRpcStore()
rpcStore.init()
router.afterEach(() => {
  rpcStore.applyLinkTokenFromUrl()
})

// Resolve + load the active locale before mounting so the first paint is
// already in the right language (no English flash). initLocale never rejects
// (it falls back to en internally); finally() guarantees the app still mounts.
appStore.initLocale().finally(() => {
  app.mount('#app')
  // 订阅/权益自动同步：桌面壳内启动即拉一次，之后按焦点 + 15s 周期刷新。
  installDesktopLicenseSync()
})

// Safety net: if the app never mounts (failed locale chunk, a throwing import, a
// half-served bundle), replace the stuck splash with a recovery card instead of
// leaving the user on a dead screen. Armed synchronously right after the mount
// attempt is queued, so it cannot race the normal path.
startBootWatchdog()
