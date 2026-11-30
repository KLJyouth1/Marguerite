# 浏览器控制模式 — 交付说明（review）

- 日期：2026-11-30
- 来源：Noah 发来的两张 Muse 产品截图（Chrome 扩展侧栏、Muse 桌面应用）
- 状态：**全部 staged，未推送，未改仓库既有文件，未创建账号，未发真实请求**
- 设计稿：`docs/design/browser-control-mode-2026-11-30.md`

只借鉴通用交互模式（代理侧栏、任务卡片、控制权交接、顶部控制提示条、
任务与心跳栏），绝不复制 Muse 的图片、字体、代码、文案与商标；
Mallow 仍是 Marguerite 自己的原创角色。

## 文件清单

| 文件 | 说明 |
|---|---|
| `docs/design/browser-control-mode-2026-11-30.md` | 设计稿：① 内置浏览器控制 ② web 应用测试 ③ 任务与心跳栏 ④ 三模式复用设计语言 ⑤ 与 toolchain_probe / packs.execute / MCP 授权状态机的关系 |
| `webui/src/composables/useAgentControl.ts` | 共用控制权状态机：`idle/running/paused/user-control` 纯转换函数 + 响应式 composable + 任务卡片类型/文案 + Heartbeat 节流纯函数 |
| `webui/src/components/marguerite/BrowserControlPanel.vue` | 代理侧栏 + 控制权交接 + 任务卡片（Mallow 娃娃按控制状态换表情） |
| `webui/src/components/marguerite/WebAppTester.vue` | 测试流程、断言列表、报告（runner 未注入时诚实显示未接线） |
| `webui/src/components/marguerite/TaskHeartbeatBar.vue` | 预定任务、Heartbeat、今日列表 |
| `webui/src/components/marguerite/webAppTester.ts` | WebAppTester 的纯逻辑（结果映射/汇总；`<script setup>` 不能有值导出，故单列模块） |
| `webui/src/components/marguerite/taskHeartbeat.ts` | TaskHeartbeatBar 的纯逻辑（预定任务状态文案） |
| `webui/src/composables/useAgentControl.test.ts` | 状态机测试（21） |
| `webui/src/components/marguerite/BrowserControlPanel.test.ts` | 面板测试（11，DollCompanion 用 stub） |
| `webui/src/components/marguerite/WebAppTester.test.ts` | 测试器测试（7） |
| `webui/src/components/marguerite/TaskHeartbeatBar.test.ts` | 心跳栏测试（10） |
| `webui/src/components/marguerite/tokens.ts` | **原样拷贝**（已推送的 batch-3 版本，`diff` 验证一致）：三件组件复用同一份 mode tokens；不是本批新写 |
| `webui/src/components/marguerite/DollCompanion.vue` | **原样拷贝**（已推送的 batch-3 版本，`diff` 验证一致）：仅供 harness 自包含；不是本批新写 |
| `harness/` | 独立验证 harness（package.json / vitest.config.ts / tsconfig.check.json / vitest.setup.ts；复用 `marguerite-sprint-7h/design/harness` 的已验证模式） |

**没有改动的文件**：`CodingWorkspace.vue` / `ModesView.vue` 的已 staged
副本一律未动（避免与并行一路的 iOS 开关改动冲突）。集成点只写在设计稿 §6。

## 测试结果（独立 harness，2026-11-30 实跑）

```bash
cd review/harness && npm install && npm test && npm run typecheck
```

- **vitest：49/49 通过**（4 个文件）
  - `useAgentControl.test.ts` 21：纯转换（接管、交还、停止、重复接管幂等、
    非法转换空操作）、composable 同步接管/停止、历史上限 50、Heartbeat
    节流（未跑过/间隔内/恰满间隔/时钟回拨/间隔 ≤ 0）
  - `BrowserControlPanel.test.ts` 11：未接线诚实态（开始控制与打开标签页
    禁用、无“正在控制”断言）、开始/暂停/继续/接管/交还/停止全流程、
    顶部提示条接管、`control-changed` / `open-tab` 事件
  - `WebAppTester.test.ts` 7：无 runner 时全断言保持“未跑”且无报告、
    注入 runner 后 1 通过 1 失败 1 未跑如实汇总、runner 抛错不编造报告、
    未知 id/非法状态丢弃或降级
  - `TaskHeartbeatBar.test.ts` 10：三栏渲染、从未运行过的心跳、未到间隔
    时“立即运行心跳”禁用、已满间隔可用、心跳暂停态、三类事件
- **vue-tsc：0 报错**（`npm run typecheck`，exit 0）
- 测试时间固定用 `TZ=Asia/Shanghai`（写在 harness `test` 脚本里），
  因 `TaskHeartbeatBar` 的时间文案用本地时区格式化。

注意：以上只验证了前端状态机与组件渲染（jsdom），**未实测真浏览器**；
仓库级 `npm run typecheck`（含架构守卫）与全量门禁须在完整检出上跑。

## 集成点（宿主合并时接线，本批不改既有文件）

1. **ModesView 右侧 rail**（三模式共用）：挂 `BrowserControlPanel`
   （`backendWired` 先传 `false`）与 `TaskHeartbeatBar`；
   `control-changed` 事件接后端通知，`open-tab` 事件接标签页打开。
2. **CodingWorkspace 的 web 目标卡片内**：嵌 `WebAppTester`，
   `targetUrl` 取当前 web 应用地址，`runner` 待后端命令落地后注入。
3. **Home 模式**：`TaskHeartbeatBar` 为主；数据由宿主从调度器/本地存储提供。

## 遗留风险（诚实边界）

- **WebView 真实控制需 Tauri 后端命令，尚未实现。** 本批只有前端本地
  状态机；`backendWired` 默认 `false`，开始控制与打开标签页禁用并明示
  未接线。拟议命令名（仅命名，无 invoke 调用）：
  `browser_control_start/stop/takeover/handback`、`browser_tab_open`、
  `webapp_test_run`，实现时遵循 `toolchain_probe` 的诚实写法。
- **测试执行器需后端或浏览器驱动，当前为 honest 占位状态机。**
  runner 注入前 `WebAppTester` 只能展示断言清单，不能跑；不伪造任何
  “测试已通过”的状态。
- **预定任务 / Heartbeat 无调度器。** 本批只展示计划与上次运行时间，
  不调度、不执行、不声称任务已跑过。
- **控制权 ≠ 服务授权。** 浏览器控制不授予任何 MCP 服务调用权；
  控制期间调服务必须先过 MCP 授权状态机（目前 `canCallService()` 全
  false），未授权明确拒绝。本批不写任何授权状态，不伪造 `authorized`。
- **i18n**：三件组件文案为中文硬编码，与仓库现有组件同款技术债，
  待仓库级 i18n 补齐时一并抽 key。
- **真机验证待 Windows**：真实浏览器控制、后端命令、`cargo check /
  cargo test` 均须在 Windows 本机做，VM 上无法验证。
