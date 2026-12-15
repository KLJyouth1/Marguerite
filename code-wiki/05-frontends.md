# 05 · 四入口（CLI / TUI / 桌面壳 / Web 控制台）

## 1. CLI（bin `marguerite-core`）

- 路由与输出契约见 [03-core-engine.md](03-core-engine.md) §1。
- 启动：`core/src/main.rs:32` `run_main()`。无参数 → TUI；带参数 → `Program::run()`。
- 权威手册：`docs/cli-reference.md`（该文件自述对应 v0.1.5，当前引擎为 0.2.25；文档/代码冲突时以代码为准，见 `docs/agents/05-contributing-workflow.md:8`）。
- 全局旗标（`docs/cli-reference.md:24-40`）：`-h/--help`、`-V/--version`、`-p <指令>`、`-f <文件>`、`--pipe`、`--json` / `--output-format json`、`-c/--continue`、`--resume <id>`、`-t/--tools`、`--approve ask|auto|never`。
- 退出码（`docs/cli-reference.md:59-71`）：0 成功 / 1 一般错误 / 2 用法错误 / 3 认证失败 / 4 资源未找到 / 5 临时失败可重试 / 9 冲突。
- Safe Mode：`--safe`（`core/src/persistence/safe_mode.rs`），同时隔离 config/data/sidecar-log 三个目录。
- 排障回退：`MARGUERITE_LEGACY_UI=1` → 旧版单栏 TUI（`core/src/main.rs:131`、`tui/src/main.rs:31`）。

## 2. TUI（bin `marguerite-tui`）

- `tui/Cargo.toml`：仅依赖 `marguerite-core`（path）与 `anyhow`。
- `tui/src/main.rs:15-38`：`--help` / `--version` 复用 core 的 `print_top_help` / `CLI_VERSION`；随后 `apply_effective_model(&Config::load()?)` → `WorkbenchApp::from_config`（默认）或 `App::with_config`（`MARGUERITE_LEGACY_UI=1`）。
- 引擎侧实现在 `core/src/tui/`：`app.rs`（v1 单栏）、`workbench/`（三栏工作台，`WorkbenchApp` 在 `workbench/mod.rs:673`，`from_config` 在 `:749`）、`bloom/`（粒子/光谱/主题/能力）、`workbench/region/`（`activity` `main` `rail` `sidebar` `status` `topbar` 六个区）。
- `RealEngine`（`core/src/tui/workbench/mod.rs:122`）：`from_config`（`:157`）、`run_turn_reply`（`:255`）—— **网关 `chat.send` 也复用它**（`core/src/gateway/chat.rs:35`）。
- 技术栈：ratatui 0.28 + crossterm 0.28（`core/Cargo.toml:33-34`），不升级、不引入新依赖（`core/src/tui/workbench/mod.rs:4`）。

## 3. Tauri 桌面壳（bin `marguerite-gui`）

### 3.1 定位：纯壳

- `gui/package.json:6` 自述「界面是 webui/（Vue 3），本包不再包含前端源码」；`verify:no-frontend`（`:12`）在 `gui/src` 存在时直接失败。
- React 前端已于 2026-10-21 归档到 `docs/legacy/gui-react-2026-10-21/`（`AGENTS.md` §1）。
- `gui/package.json` 仍保留 react/react-dom 与 vite/react 插件依赖（`:14-39`），但没有 typecheck/lint/test/build 脚本——CI 的 `gui` job 因此只跑 lockfile 自洽 + no-frontend + shell 配置守卫（`.github/workflows/ci.yml:298-328`）。

### 3.2 `tauri.conf.json`

| 项 | 值 |
|---|---|
| `productName` / `version` / `identifier` | `Marguerite` / `0.2.25` / `com.marguerite.workbench` |
| `build.devUrl` | `http://localhost:18790/control/` |
| `build.frontendDist` | `webui/dist` |
| `build.beforeBuildCommand` | `echo front-end is prebuilt into webui/dist by scripts/package_app.cmd` |
| `app.windows[0]` | label `main`，1280×820（min 960×640），`decorations: false`，`url: "splash.html"` |
| `app.windows[1]` | label `agent-layer`，1920×1080，透明、置顶、跳过任务栏、默认不可见 |
| `app.windows[2]` | label `agent-dock`，360×760，透明、置顶、跳过任务栏、默认不可见 |
| `app.security.csp` | `default-src 'self'; script-src 'self'; … connect-src 'self' ipc: http://ipc.localhost ws: wss:; frame-ancestors 'none'` |
| `bundle.targets` | `msi`、`nsis` |
| `bundle.resources` | `webui/dist` `skills` `resources` `resources/modes` `resources/pyengine` `resources/btpanel-mcp` `resources/docs` `resources/scripts` `scripts/packs` |
| `bundle.windows.webviewInstallMode` | `offlineInstaller` + `silent: true` |
| `bundle.windows.wix` | `wix/locale/en-US.wxl` + `wix/fragments/shortcuts.wxs` |
| `plugins.updater` | endpoint `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/latest.json`，`windows.installMode: passive` |

> 注意：主窗口 `url` 是 `splash.html`，控制台地址由壳通过 `app_control_url` 命令下发（`gui/src-tauri/src/lib.rs:7029` 注释「地址与端口由壳下发（单一事实源 control_url）」）。`AGENTS.md:63-65` 描述「主窗口加载网关地址 `http://localhost:18790/control/`」对应的是 `devUrl` 与运行期导航，本次未做运行时取证。

### 3.3 Rust 壳源码

| 文件 | 行数/大小 | 职责 |
|---|---|---|
| `src/lib.rs` | 8030 行 / 331 KB（工作树；HEAD 7805 行） | 全部 `#[tauri::command]`（本次 grep 到 80+ 处 `#[tauri::command]`）与 `invoke_handler` 注册（`:6923-7041`） |
| `src/licensing.rs` | 61 KB | 许可：status / activate / device_start / device_poll / refresh / logout / store / order / purchases / assets_list / asset_download |
| `src/device_control.rs` | 47 KB | 设备控制 |
| `src/recovery.rs` | 24 KB | 更新恢复 |
| `src/tray_menu.rs` | 16 KB | 托盘菜单 |
| `src/edition.rs` | 14 KB | 版本/edition |
| `src/gateway_discovery.rs` | 13 KB | 网关发现 |
| `src/mallow_pet.rs` | 8 KB | Mallow 桌宠（168×208 独立小窗） |
| `src/tray_probe.rs` | 6 KB | 托盘图标定位（`Shell_NotifyIconGetRect`） |
| `src/commands/mcp_oauth_keyring.rs` | 5 KB | MCP OAuth 密钥环 |
| `src/main.rs` | 1 KB | 入口 |

`generate_handler!` 注册的命令分组（`lib.rs:6923-7041`）：守卫与托盘（`guard_check` `tray_probe_state` `autostart_status` `autostart_set`）、审批（`approval_approve` `approval_deny` `approval_decide`）、窗口（`toggle_window` `show_window` `hide_window` `open_devtools`）、桌宠（`mallow_pet_*`）、任务悬浮球（`task_overlay_*`）、模型（`model_list` `model_use` `model_copilot` `model_remove` `model_add` `model_path` `model_tier_get` `model_tier_set`）、能力与 harness、侧车（`sidecar_status` `sidecar_log_dir` `sidecar_start` `sidecar_stop`）、诊断（`doctor_check` `toolchain_probe` `runtime_status` `app_startup_diagnostics`）、MCP/技能/会话、文件（`fs_list_dir` `fs_read_file` `fs_write_file` `fs_mkdir` `fs_delete`）、执行（`exec_command` `sandbox_info` `computer_use_action`）、KB（`kb_search` `kb_add` `kb_graph_view` `kb_graph_related`）、fleet/evolve/plugins、扑克（`poker_*`）、用量、cron、通知、更新（`check_for_updates` `download_and_install_update` `restart_app` `update_preflight` `download_update` `install_downloaded_update` `update_recovery_state` `rollback_update` `dismiss_update_recovery`）、诊断导出（`export_diagnostics_bundle` `diagnostics_export_status` `app_version_info`）、`app_control_url`、`licensing::*`。

### 3.4 权限与能力

- `capabilities/`：`default.json` `agent-layer.json` `conversation-float.json` `task-overlay.json`。
- `permissions/`：46 个 `.toml`（`pet_overlay_show/hide/toggle/move/reset_background`、`mallow_pet_*`、`task_overlay_*`、`license_*`、`sidecar_*`、`update_*`、`app_*`、`autostart_*`、`notify_*`、`open_url` `open_devtools` `reveal_path` `restart_app` `toolchain_probe` 等）。

### 3.5 Cargo 特性

`gui/src-tauri/Cargo.toml:40-43`：`default = ["public"]`；`public = ["dep:ring", "dep:ureq"]`；`internal = ["tauri/devtools"]`。打包时用 `--no-default-features --features <channel>`（`scripts/package_full.cmd:444-446`）。

## 4. Web 控制台（`webui/`）

### 4.1 技术栈与脚本

`webui/package.json`：`name: marguerite-webui`、`version: 0.2.25`、`type: module`、`engines.node >= 22.12.0`。

| 脚本 | 命令 |
|---|---|
| `dev` | `vite` |
| `build` | `npm run typecheck && npm run build:artifact` |
| `build:artifact` | `check-splash-i18n` → `vite build` → `normalize-dist` → `check-theme-bundle` → `check-runtime-bundle` → `verify-dist --write` |
| `typecheck` | `npm run check:architecture && vue-tsc --noEmit` |
| `check:architecture` | 16 个守卫（见下） |
| `test:unit` | `vitest run` |
| `test:e2e` | `playwright test` |
| `security:audit` | `node scripts/security-audit.mjs` |
| `deps:lockfile-sync` | `npm ci --dry-run` |
| `verify:dist` / `verify:release-dist` | `verify-dist.mjs`（后者加 `--forbid-personal-bgm`） |

依赖（`:32-61`）：`vue ^3.5` `pinia ^2.1.7` `vue-router ^4.3` `vue-i18n ^11.4.6` `three ^0.185` `marked ^18` `dompurify ^3.4` `katex 0.19` `highlight.js` `html-to-image` `@codemirror/*`（8 个包）`@lezer/highlight` `@tauri-apps/api ^2`。
开发依赖（`:62-72`）：`vite 8.3.5` `vitest ^4.1.9` `vue-tsc ^3.3.9` `@vitejs/plugin-vue ^6` `@playwright/test ^1.60` `happy-dom ^21` `axe-core` `typescript ^5.4.5` `@vue/test-utils`。

### 4.2 架构守卫（`check:architecture`，`package.json:14`）

`check-architecture` `check-chat-security` `check-webui-colors` `check-webui-motion` `check-webui-radius` `check-theme-contract` `check-theme-differentiation` `check-theme-scope` `check-cross-surface-tokens` `check-i18n` `check-channel-catalog-i18n` `check-rpc-contract` `check-index-injection-contract` `check-splash-i18n` `check-splash-media` `check-status-event-kinds`（共 16 个）。

> `docs/agents/02-build-and-test.md:19` 写的是「14 项守卫」，`webui/package.json:14` 实测为 16 个 —— 文档与脚本存在差异，以 `package.json` 为准。

### 4.3 启动链路（`src/main.ts`）

1. 首个 import 必须是 `./platform/desktopBridgeBoot`（`:1-3`：router 在模块顶层 `getPlatform()` 并捕走结果）。
2. `migrateLegacyStorageKeys()`（`:41`）—— 必须早于任何读 storage 的模块。
3. `createApp(App)` → `use(createPinia())` → `use(router)` → `use(i18n)`（`:43-46`）。
4. `installAppControl(router)`（`:50`）、`installAttentionLayer()`（`:53`）、`installProvenanceDrawer()`（`:55`）、`installTipLayer()` + `vTip` 指令（`:59-60`）。
5. `appStore.initTheme()`（`:63`）、`rpcStore.init()`（`:66`）、`router.afterEach(() => rpcStore.applyLinkTokenFromUrl())`（`:67-69`）。
6. `appStore.initLocale().finally(() => { app.mount('#app'); installDesktopLicenseSync() })`（`:74-78`）。
7. `startBootWatchdog()`（`:84`）——挂载失败时用恢复卡片替换卡住的 splash。
8. 样式层按顺序 import（`:19-35`）：`layers.css`（z-index 唯一真源）→ `base.css` → `boot.css` → `themes/tokens` → `control-visual-system.css` → `route-fx.css` → `chat-markdown.css` → `ink-typeset.css` → `chat-shared.css` → `chat-surface-v2.css` → `apple-modern.css` → `shell-a11y.css` → `attention-system.css`。

### 4.4 路由（`src/router/`）

`index.ts:17-21`：`basePath` 取自 `#Marguerite-data` 的 `data-base-path`（默认 `/control`，末尾补 `/`）。

`index.ts:26-42` 路由合成：

```
sharedRoutes
+ (platform.capabilities.hasWebConfig ? webRoutes : [])
+ (platform.capabilities.isDesktop  ? desktopRoutes : [])
+ 三个直觉 URL redirect：/models → /local-models、/capabilities → /capabilities-hub、/cache → /control-center
+ catch-all → NotFoundView
```

守卫（`:57-115`）：进入 chat 前 `primeSessionBootstrapAdmission()`（避免可选 shell RPC 抢在 session subscribe/snapshot/history 之前进入网关串行调度队列）、离开时 `captureContentScroll`、旧 `#channel-…` 书签重定向、`afterEach` 写标题与 `saveLastRoute`、`onError` 清理 admission。

`nav.ts`：

| 符号 | 位置 | 说明 |
|---|---|---|
| `NavGroupId` | `:22` | `Work` `Operate` `Observe` `Settings` `Extras` |
| `NavCategory` / `NAV_CATEGORY` / `CATEGORY_ORDER` / `CATEGORY_TITLES` | `:28` / `:30` / `:38` / `:42` | 三层分类：`core`（Work+Operate）、`governance`（Observe+Settings）、`lab`（Extras） |
| `getNavigationItems(slot)` | `:112` | 按 `meta.nav` 槽位 + 平台过滤 + `navOrder` 排序 |
| `PRIMARY_RAIL_PATHS` / `PRIMARY_SIDEBAR_ENTRY_LIMIT` / `getPrimaryRail` | `:141` / `:144` / `:146` | 主 rail：`/sessions` `/task` `/artifacts` `/market` |
| `getNavLabelForPath` | `:161` | |
| `getWorkNavigationSection()` | `:171` | 平铺核心 rail（仅 group:Work 的 nav:primary 项） |
| `getGroupedNavigation()` | `:189` | 可折叠四组，收纳所有深链能力；**新增深链能力必须设 `meta.group`，否则不可见于导航**（`docs/agents/03-invariants.md:13`） |
| `navPathOf` | `:108` | 把 `/modes/:mode?` 这类可选参数路径收敛成静态前缀 |

### 4.5 RPC 客户端

`src/lib/rpc.ts`：

| 符号 | 位置 | 说明 |
|---|---|---|
| `RpcErrorDetail` / `RpcClientError` | `:3` / `:12` | |
| `ReconnectHaltedInfo` | `:27` | 自动重连被主动停止（握手 `UNAUTHORIZED` 或错误显式 `retryable=false`） |
| `RpcCallOptions` | `:37` | `queue`（断线是否进 outbox 排队重放，默认 true，仅幂等读安全） |
| `RpcConnectionWaitOptions` | `:57` | |
| `RpcTimeoutError` / `RpcAbortError` | `:62` / `:74` | |
| `RpcFrame` / `ConnectionState` / `RpcEventHandler` | `:83` / `:103` / `:104` | |
| `RpcCallObserver` / `observeRpcCalls` | `:115` / `:122` | 旁路观察者（能力包按意图选包用），不得修改 params、不得阻断/重发 |
| `RpcClient` | `:205` | 连接回收导致的只读请求重放上限 2 次（`:238-249`） |

`src/stores/rpc.ts`（Pinia）：`getDefaultRpcUrl()`（`:16`，`ws(s)://<host>/ws`）、`injectedWsToken()`（`:30`，读 `#Marguerite-data[data-ws-token]`）、`consumeLinkTokenFromUrl()`（`:58`，`?token=` 深链，写 sessionStorage 并从地址栏抹掉）、`loadConnectionSettings` / `saveConnectionSettings`（`:93` / `:101`）、`useRpcStore` 的 init/connect/reconnect/resumeReconnect/applyLinkTokenFromUrl（`:132-278`）。

### 4.6 视图与组件规模

- `src/views/`：56 个 `.vue` 视图（`AgentsView` `AppControlView` `ArtifactsView` `BrainView` `BrowserCockpitView` `CapabilitiesHubView` `ChangelogView` `ChannelsView` `ChatView` `ComputerUseView` `ControlCenterView` `ConversationFloatView` `CronView` `DesignView` `EngineHealthView` `EvolveView` `ExpertCenterView` `FleetView` `GamesView` `GraphView` `HarnessView` `IslandGameView` `IslandView` `KnowledgePagesView` `LocalModelsView` `LogsView` `MallowPetView` `McpView` `MemoryView` `MiniappView` `NotFoundView` `OpsView` `OverviewHubView` `OverviewView` `PluginsView` `PokerView` `ReviewReportView` `RiftStrikeView` `RulesView` `SandboxView` `SessionsView` `SkillsChannelsHubView` `SkillsView` `SplashView` `SshCollabView` `StudioView` `TacticsView` `TaskOverlayView` `TaskWorkspaceView` `TeamBoardView` `TerminalView` `ToolsView` `UsageView` `VmConsoleView` `WallpaperView` `WorkspaceEditorView`）。
- `src/components/`：324 个 `.vue`；`src/composables/`：407 个 `.ts`；`src/utils/`：214 个文件；`src/stores/`：9 个非测试 store。
- 页面预算由 `scripts/check-page-budget.py` + `scripts/page-budget.json` 守卫（视图数与路由数只许不增，新名字必须进 `approved` 并写非空理由）。

### 4.7 主题与 i18n

- 主题：17 套（`src/themes/`），设计方法论见 `docs/agents/03-invariants.md` §3.2（液态玻璃四条克制原则、参数面板七步工作流、禁止清单、改世界层前 5 项检查、5 条守卫命令）。
- i18n：`src/i18n/index.ts` —— `en` 急切打包（`:3`），`zh-Hans` `ja` `fr` `de` `es` 五个懒加载 chunk（`:41-45`）；`initLocale` 先 `loadLocaleMessages` 再切 locale（`:53`）。
- 语言包：`src/locales/{de,en,es,fr,ja,zh-Hans}.json`（另有 `mcp-oauth-keys.json` 与两个 `sess_*.json`）。

### 4.8 与网关的边界

- 构建产物由网关同源托管（`http://127.0.0.1:18790/control/`），前端不直接访问文件系统或外网。
- `npm run dev` 时 Vite 在 517x 端口供页面，把 `/api`、`/ws`、`/control/static` 反代到回环网关（`webui/vite.config.ts:72-103`），并**剥掉 `Origin` 头**（否则网关同源守卫拒绝跨端口请求）。dev 模式下若用 IP 字面量打开，WS 握手会被 403（`vite.config.ts:86-89` 注释）。
- 网关目标解析：`OPENSQUILLA_GATEWAY_URL` 显式覆盖 → 约定端口 18790 → 探测 18790..18813（`vite.config.ts:23-56`）。
- 桌面专属路由按 `platform.capabilities.isDesktop` 注册（不是 `hasDesktopOnboarding`），否则悬浮窗会落到 NotFound（`router/index.ts:29-34`）。

## 5. 未证实 / 边界

- 未运行 `npm run typecheck` / `test:unit` / `build`；`webui/dist` 当前是否存在未核验。
- 未启动桌面壳或 Web 控制台做渲染取证；`tauri.conf.json` 主窗口 `splash.html` 与 `AGENTS.md` 描述的差异仅作记录。
- `docs/agents/02-build-and-test.md` 记录的 webui 测试基线（5854 passed / 6 failed / 627 files，2026-11-09）是历史测期；当天 `src/**/*.test.ts` 实测 736 个文件、`e2e/*.spec.ts` 71 个，**用例通过数未测**。
