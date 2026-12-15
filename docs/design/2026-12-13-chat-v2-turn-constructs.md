# 对话面 v2 · P6 六构件重构落地记录（2026-12-13）

> 依据：设计稿 `.trae/specs/rebuild-desktop-and-app/design/chat-v2/index.html` §十五（v2.3，R30–R35）。
> 本文件是硬编码基线改名（`scripts/hardcoded-baseline.json` 的 `change_log`）与静默失败基线改名的证据。

## 做了什么

一轮助手回复（已收口的历史轮）现在只经六个构件渲染，`AssistantMessage.vue` 不再直接引用被吸收的部件：

| 构件 | 吸收的现有组件（新位置 `webui/src/components/chat/turn/<construct>/`） |
|---|---|
| `TurnHead.vue` | 角色行 + effort 提示（原为 AssistantMessage 模板）；`TurnOutcomeStatus` 留在 `chat/`（R31，两轮共用） |
| `TurnAnswer.vue` | `parts/TextPart.vue` → `turn/answer/` |
| `TurnSpine.vue` | `ActivityDisclosure` · `AssistantActivityTimeline` · `ToolCallTimeline` · `ActivityNarration` · `parts/ReasoningPart` · `parts/StatusHistoryPart` · `PlanCard` · `ComputerUseActivityCard` → `turn/spine/` |
| `TurnTray.vue` | `ChatArtifactList` · `ArtifactChip` · `AudioArtifactCard` · `VideoArtifactCard` · `SourcesRow` · `FileChangeDiffViewer` → `turn/tray/`；并接管 `.msg-ai-ending` 容器、截断提示与本轮小结脚注 |
| `TurnReceipt.vue` | `DeliveryReceiptCard` · `receiptViewModel.ts` → `turn/receipt/` |
| `TurnInterrupt.vue` | `parts/InterruptPart` · `ApprovalCard` · `ClarifyCard` → `turn/interrupt/` |

20 个组件文件从旧路径删除并落到上述目录；`AssistantMessage.vue` · `partRegistry.ts` ·
`ChatView.vue` · `SideChatPanel.vue` · `ChatMessageList.virtual.test.ts` · `AssistantMessage.receipt.test.ts` ·
`run/RunTrace.*.test.ts` · `useChatShareExport.test.ts` 的引用路径同步。

**测试文件不随组件搬迁**（22 个）：`scripts/check-assertion-strength.mjs` 按 `git diff HEAD -M` 归因，
未暂存的搬迁在 git 眼里是「旧路径删除 + 新路径未跟踪」，于是每个测试文件都被判成「断言数归零」。
两条出路都会削弱门禁或污染工作区（新增 allowlist 豁免 = 这些文件以后删断言不再被拦；
暂存重命名 = 用户明确要求不提交时，后续任何提交都可能把它一起带走）。因此测试留在原路径、
只把 import 指向新位置，断言内容一字未改。登记为后续项：若要把测试也搬进 `turn/`，须先让 git 识别为
重命名（暂存）并由人工确认。

## 不变量（实现时逐条守住的）

- **DOM 不变**：构件一律多根片段渲染，不新增包裹元素；类名、`data-testid`、props/emits 语义不变。
  因此 `.msg-ai-main > :deep(.approval-card)`、`.msg-ai-ending--done + .msg-ai-footer`、
  「待决 interrupt 必须是 `.msg-ai-main` 的最后一个子元素」（R30）继续成立。
- **样式留在 AssistantMessage**：指向已搬出块的选择器改写为 `:deep(...)`。用 `@vue/compiler-sfc` 实测编译结果：
  `.x[data-v]` → `[data-v] .x`、`.a .b .c[data-v]` → `.a .b[data-v] .c`，**特异性逐条不变**，
  与 `chat-surface-v2.css` 的层叠关系不动。
- **逻辑不搬**：回合级判断（活动投影、标签、计时、回执戳记）仍只有 `AssistantMessage` 一份实现，
  构件只接收一个 `model` 对象并原样上抛事件。

## 按路径记账的两条基线：纯改名

两条基线都以「文件路径」为键，搬迁后必须同步，否则会被判成「基线失效 / 新增」。本次**只改路径**，
条目数、字面量、计数、`since` / `expires` / `renew_count` 全部不变：

- `scripts/hardcoded-baseline.json`：8 条（`ActivityDisclosure` 4 · `ApprovalCard` 1 · `DeliveryReceiptCard` 1 ·
  `SourcesRow` 1 · `parts/ReasoningPart` 1），逐条在 `change_log` 登记 `prune`（旧路径）+ `add`（新路径）。
- `scripts/silent-failures-baseline.json`：10 条（`ChatArtifactList` 1 · `DeliveryReceiptCard` 1 ·
  `FileChangeDiffViewer` 1 · `SourcesRow` 3 · `parts/TextPart` 1 · `VideoArtifactCard` 3）。

## 门禁

- 新增 `webui/scripts/check-turn-constructs.mjs` 并接入 `npm run check:architecture`：
  六个构件必须存在；`AssistantMessage.vue` 不得直接 import 被吸收部件；被吸收组件的旧路径必须不存在；
  `turn/**` 的外部引用方必须在冻结白名单内（新增即红）；`--self-test` 用正负例证明判据会红。
- `webui/scripts/check-chat-security.mjs` 与 `webui/src/styles/chat-reading-column.contract.test.ts`
  的路径/选择器同步（断言强度不变：`.plan-message-card` 的复位规则改为读 `:deep(.plan-message-card)`）。
- `scripts/change-ownership.json` 同步（登记路径必须存在）。

## 门禁第 2 轮的唯一红项与修复（pyengine 静态契约）

完整门禁第 2 轮（292 PASS / 1 FAIL / 0 SKIP）唯一的红项是 pyengine 网关契约：
`pyengine/tests/test_gateway/test_webui_sources_row_static.py` 静态读取
`webui/src/components/chat/SourcesRow.vue` 与 `webui/src/components/chat/parts/TextPart.vue`，
两条路径随本轮搬迁失效，3 个用例 `FileNotFoundError`（rc=1, 239s）。

修复只改两行 `spa(...)` 路径（→ `turn/tray/SourcesRow.vue` / `turn/answer/TextPart.vue`），
断言与用例数一字未改；`tests/test_gateway` 复跑 **3281 passed / 11 skipped**（exit 0，
修复前为 3 failed / 3278 passed）。该文件已在 `scripts/change-ownership.json` 登记为「本路修复」。

教训（写给下一次搬迁）：本轮的引用图扫描只覆盖 `webui/` · `scripts/` · `docs/` · `.trae/`，
漏了 `pyengine/` —— **跨栈静态读取源文件的契约测试必须进搬迁清单**（全仓扫描
20 条旧路径共 408 处命中，其中受跟踪位置只剩历史审计文档的纯文本提及与本轮自己的
`change_log` 理由文本）。

## 真机目检（2026-12-13）

- **Chromium（Playwright，隔离网关 + 重建后的 `webui/dist`）**：1440 / 390 两个宽度 × 浅 / 暗两套主题，
  各截回合顶部与底部。DOM 读数：`.msg-ai-main` 子元素依次为 `msg-role-head` →
  `assistant-answer assistant-answer--separated assistant-answer--lead` →
  `assistant-activity assistant-activity--settled` →
  `turn-summary turn-summary-footnote turn-summary-footnote--empty-changes` →
  `msg-ai-ending msg-ai-ending--done` → `msg-ai-footer`（六构件多根片段渲染，无新增包裹元素）；
  纯文本回合的 `.msg-ai-ending` 只含注释/空文本节点且 `display: none`（空收口块仍折叠）。
- **Tauri WebView2 真机（`marguerite-gui.exe`，隔离 home + 隔离网关）**：壳附着隔离网关并加载新构建控制台，
  一轮已收口回合在真实 WebView2 窗口里完整渲染（角色行量子标、正文、代码块、活动脊、回合小结脚注、
  托盘产物卡、来源条、交付回执），与 Chromium 读数一致；默认 1296×829 与最大化 1936×1048 两档各截一张。

### 目检的已知缺口（如实登记）

1. **壳的 `MARGUERITE_CDP_PORT` 调试开关在本机 WebView2 158 上不产生 CDP 端口**。实测浏览器进程命令行
   只有 wry 默认参数（`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection` 与
   `--autoplay-policy=no-user-gesture-required`），没有 `--remote-debugging-port`；
   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 同样无效。根因定位：Tauri 2.12.5 的
   `WebviewBuilder::from_config` → `WebviewAttributes::from(&WindowConfig)` 没有映射
   `additional_browser_args`（`tauri-runtime-wry` 里读不到该字段），所以改
   `context.config_mut().app.windows[i].additional_browser_args` 对 config 创建的窗口无效。
   因此 WebView2 目检改用**壳外的历史改写代理**（HTTP 转发 + `/control/` 注入跳转 + WS 改写
   `chat.history` / `sessions.list`）注入已收口回合，不是 CDP 自动化。
   本轮**未修**壳的这个开关（要改成用 `WebviewWindowBuilder::additional_browser_args` 建窗，
   会动到窗口创建流程）—— 登记为后续项。
2. WebView2 里没有跑 390 窄屏（壳窗口 `minWidth 960`），窄屏证据只有 Chromium。
3. 未做：真实模型回合（隔离环境无 key）、流式/思考态、interrupt（待决审批）路径的真机目检。
