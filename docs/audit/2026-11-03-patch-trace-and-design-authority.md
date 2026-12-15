# Marguerite 补丁痕迹审计与设计权威（2026-11-03）

> **只读审计**：本轮没有修改任何产品代码，只新增了本文件、`scripts/check-design-authority.py` 与 `scripts/design-authority-baseline.json`。
> **零构建**：没有运行 cargo/npm，不存在 target 写盘；D 盘只落了这三个文本交付物。
> **快照**：首轮扫描 08:12–08:22（基线写入 08:22），最终复跑 10:25。审计期间检测到其他会话持续在写 `webui/` 与 `core/`（08:13 新增 `webui/src/styles/chat-surface-v2.css`，之后又改 `ChatComposer.vue`、`ChatView.vue`、`core/src/agent/worktree.rs`、`core/src/schedule/**` 等），因此文中同时给出「首跑基线」与「当前漂移」两组数值，不把并发改动算成本轮成果。

## 0. 结论先说

**最该先重写的 5 处**

| # | 位置 | 为什么是补丁 | 重写方向 |
|---|---|---|---|
| 1 | [`foundation.css:88-93`](file:///d:/Downloads/Marguerite/webui/src/assets/foundation.css#L88-L93) + [`shell-a11y.css:17-18`](file:///d:/Downloads/Marguerite/webui/src/styles/shell-a11y.css#L17-L18) + [`chat-surface-v2.css:24-35`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-surface-v2.css#L24-L35) | 三套并行字号权威：`--fs-*` 从 13px 起、`--shell-font-body` 12px/`secondary` 11px、新层又加 `--chat-content-size:15px`。49 个不同字号、306 条 <11px 声明，靠逐组件挑数值维持 | 合并为**一套 6 级字阶**（11/12/14/16/19/26），删 `--shell-font-*`，把 11/12px 直写全部收进 token；显示型 clamp 单独一层 |
| 2 | [`base.css:2103`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css#L2103) / [`base.css:2474`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css#L2474) / [`chat-view.css:1294`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-view.css#L1294) / [`chat-view.css:1367`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-view.css#L1367) / [`control-visual-system.css:54`](file:///d:/Downloads/Marguerite/webui/src/styles/control-visual-system.css#L54) | 20 个断点字面值、174 次出现；479/480、768/769 互为补丁，768px 单值重复 30 次。新层 `chat-surface-v2.css` 又添 900/768 两个 | 建 4 个断点 token（480/640/768/1100），CSS 用 `@custom-media`、TS 用同一常量；479/769 归并到 480/768 |
| 3 | [`ChatComposer.vue:1596-1603`](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatComposer.vue#L1596-L1603) / [`ChatComposer.vue:2267-2277`](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatComposer.vue#L2267-L2277) / [`apple-modern.css:793-836`](file:///d:/Downloads/Marguerite/webui/src/styles/apple-modern.css#L793-L836) / [`marguerite-night/world.css:373-382`](file:///d:/Downloads/Marguerite/webui/src/themes/marguerite-night/world.css#L373-L382) | composer 表面在 6 个文件、101 处规则里被逐层加码；注释直接写「`!important` 压过 apple-modern 的 `#app .chat…`」「选择器必须带上 `#app` 才压得住 Vite 注入顺序」 | 收成一个 composer 表面组件 + `--composer-bg/--composer-blur/--composer-min-h` token；主题只改 token，删 `#app .chat` 与 `!important` |
| 4 | [`ConfirmModal.vue:63`](file:///d:/Downloads/Marguerite/webui/src/components/ConfirmModal.vue#L63) / [`DiagnosticsBundleDialog.vue:131`](file:///d:/Downloads/Marguerite/webui/src/components/DiagnosticsBundleDialog.vue#L131) / [`AgentsView.vue:972`](file:///d:/Downloads/Marguerite/webui/src/views/AgentsView.vue#L972) / [`CronView.vue:2228`](file:///d:/Downloads/Marguerite/webui/src/views/CronView.vue#L2228) / [`ProjectWorkspaceCreateDialog.vue:140`](file:///d:/Downloads/Marguerite/webui/src/components/ProjectWorkspaceCreateDialog.vue#L140) / [`ProjectWorkspaceEditDialog.vue:60`](file:///d:/Downloads/Marguerite/webui/src/components/ProjectWorkspaceEditDialog.vue#L60) / [`ProjectWorkspacePickerDialog.vue:802`](file:///d:/Downloads/Marguerite/webui/src/components/ProjectWorkspacePickerDialog.vue#L802) | `.modal-overlay` 被复制 7 份：两种 z-index（`--layer-modal` / `--layer-modal-top`）、两种布局（flex / grid）、有的带 padding 有的不带 | 一个 `ModalShell`（或全局 `.modal-overlay`）统一 fixed/inset/scrim/z-index；`ConfirmModal` 用 prop 选 `modal-top`，其余同一层级 |
| 5 | [`budget_policy.rs:63-97`](file:///d:/Downloads/Marguerite/core/src/agent/budget_policy.rs#L63-L97) + [`update.rs:37`](file:///d:/Downloads/Marguerite/core/src/gateway/update.rs#L37) / [`custom_providers.rs:39`](file:///d:/Downloads/Marguerite/core/src/gateway/custom_providers.rs#L39) / [`market_install.rs:43`](file:///d:/Downloads/Marguerite/core/src/gateway/market_install.rs#L43) / [`sidecar_proxy.rs:49-52`](file:///d:/Downloads/Marguerite/core/src/gateway/sidecar_proxy.rs#L49-L52) | 已有统一 `BudgetPolicy`（轮数/单步/整轮/读超时/重试），但 gateway 仍另写 16 个 TIMEOUT 常量：HTTP 10/15/30/300s、sidecar 2/3/5/30s、turn 180s | 建 `GatewayBudget` 语义档（http / sidecar / stream / turn / probe），gateway 只调档；`Duration::from_secs` 只允许出现在该模块 |

**门禁首跑与基线**

- 首跑：**0 条回归、11 项未达设计目标**（17 项指标，6 PASS）。基线已写入 `scripts/design-authority-baseline.json`。
- 10:25–10:31 复跑：**5 条回归**——`!important` 90→93、断点出现数 174→176、单值最大重复 30→31、补丁考古注释 600→603、非测试 `let _ =` 555→564；全部来自并发会话的样式/核心改动，且后两项仍在增长。门禁按「只许变好」**拒绝**把变差值写进基线。
- 严格档：`--strict` 会因 8 项设计目标未达而 FAIL（默认档只拦回归，`TARGET` 不阻断）。

---

## 1. 方法与口径

| 项 | 口径 |
|---|---|
| 样式范围 | `webui/src/**/*.css` + `webui/src/**/*.vue` 的 `<style>` 块；`/* */` 注释先剥离但保留换行，保证 `file:line` 与原文一致 |
| 间距覆盖率 | 只用 `var(--sp-*)` 的间距声明 ÷ 所有带绝对长度的间距声明（padding/margin/gap 及长写；`0`/`auto`/`%`/纯 `calc()` 不计入分母；token+px 混合算未覆盖） |
| 字号层级 | `var(--fs-*)` / `var(--shell-font-*)` / px / rem 解析为 px 后的不同取值数；`em`/`clamp`/`inherit`/无 fallback 的 token 计入「未解析」，不混入层级数 |
| 动效超限 | `transition` / `animation` / `*-duration` 中数值 >400ms 的声明数；`var(--dur-*)` 不计 |
| 断点 | `@media` / `@container` 的完整 prelude 中所有 `min|max-width: Npx`；换行、逗号列表、`screen and`、嵌套、注释夹中间均覆盖；767.98 归一化为 768，只统计不同取值数 |
| 后端非测试 | 排除 `tests/`、`*_tests.rs`、`*.test.ts`、`test_*.py`，并排除文件内 `#[cfg(test)]` / `#[test]` 块；只统计代码行，不统计注释行 |
| 静默 catch | `except` 块体只有 `pass` / `continue` / `...`（无日志、无返回）的块数 |
| 补丁考古注释 | 注释行出现「此前/修复前/旧实现/历史遗留/临时方案/临时补丁/绕开/绕过」；严格 `TODO/FIXME/HACK` 另计 |

**扫描规模（首跑）**：38 个 CSS 文件、310 个 Vue `<style>` 块、642 个 Rust 文件、1,018 个 pyengine Python 文件。10:25 复跑时 CSS 文件/源码行仍在增长，具体以门禁输出为准。
**复现**：

```bash
python scripts/check-design-authority.py              # 默认：只拦回归
python scripts/check-design-authority.py --strict     # 设计目标未达也 FAIL
python scripts/check-design-authority.py --list       # 打印热点
python scripts/check-design-authority.py --write-baseline  # 只接受更好的值
```

---

## 2. 分类证据

### 2.1 硬编码阈值散落且取值不一致

#### 布局断点：20 个值、174 次出现、单值最多 30 次

首跑统计：`distinct=20`，`occurrences=174`，`max_repeat=30`（均为 768px）。复跑因并发的 `chat-surface-v2.css` 增加 900/768 两个断点，变为 `176 / 31`。

| 断点 | 次数 | 代表位置 |
|---|---|---|
| 768px | 30→31 | [`base.css:2103`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css#L2103)、[`chat-view.css:1294`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-view.css#L1294)、[`chat-surface-v2.css:427`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-surface-v2.css#L427) |
| 640px | 28 | [`chat-view.css:807`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-view.css#L807)、[`ChatComposer.vue:1718`](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatComposer.vue#L1718) |
| 720px | 26 | [`attention-system.css:44`](file:///d:/Downloads/Marguerite/webui/src/styles/attention-system.css#L44)、[`BootOrchestra.vue:579`](file:///d:/Downloads/Marguerite/webui/src/components/boot/BootOrchestra.vue#L579) |
| 760px | 16 | [`control-visual-system.css:694`](file:///d:/Downloads/Marguerite/webui/src/styles/control-visual-system.css#L694) |
| 480px | 13 | [`ActivityDisclosure.vue:437`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/spine/ActivityDisclosure.vue#L437) |
| 560px | 10 | [`control-visual-system.css:962`](file:///d:/Downloads/Marguerite/webui/src/styles/control-visual-system.css#L962) |
| 520px | 9 | [`LineComposer.vue:669`](file:///d:/Downloads/Marguerite/webui/src/components/chat/line/LineComposer.vue#L669) |
| 479px | 8 | [`base.css:2474`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css#L2474)、[`chat-view.css:1367`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-view.css#L1367) |
| 900px | 7→8 | [`ChannelsView.vue:2116`](file:///d:/Downloads/Marguerite/webui/src/views/ChannelsView.vue#L2116)、[`chat-surface-v2.css:420`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-surface-v2.css#L420) |

近邻重复：`479` vs `480`、`768` vs `769`（[`control-visual-system.css:54`](file:///d:/Downloads/Marguerite/webui/src/styles/control-visual-system.css#L54)、[`RouteHubShell.vue:208`](file:///d:/Downloads/Marguerite/webui/src/components/RouteHubShell.vue#L208)），以及 `760`/`768`。这不是「多一个断点」的问题，是每个组件各自决定「手机/窄屏」的定义。

#### 间距：token 覆盖率 35.1%，6px/10px 是事实上的第二套阶梯

- 首跑：`token=1821`、`raw=3264`、`mixed=92`，覆盖率 **35.1%**。
- 直写 px 的前 5 名：`6px` 318 次、`8px` 302 次、`4px` 210 次、`2px` 174 次、`10px` 165 次。
- token 阶梯是 `4/8/12/18/24/30/40`；`6px` 与 `10px` 根本不在阶梯上，却各出现 300+/165 次。
- 单个组件内的例子：[`DeliveryReceiptCard.vue:347`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L347) `padding:1px 7px`、[`:365`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L365) `0 10px 8px`、[`:371`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L371) `2px 10px 8px`、[`:380`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L380) `0 0 4px` —— 四行里出现 1/2/4/7/8/10 六个值，其中 1/2/7/10 都不在阶梯上。

#### 超时：16 个 TIMEOUT 常量，HTTP 族 10/15/30/300s

| 语义 | 值 | 位置 |
|---|---|---|
| 更新检查 HTTP | 10s | [`update.rs:37`](file:///d:/Downloads/Marguerite/core/src/gateway/update.rs#L37) |
| 自定义服务商默认 | 15s | [`custom_providers.rs:39`](file:///d:/Downloads/Marguerite/core/src/gateway/custom_providers.rs#L39) |
| 市场安装 HTTP | 30s | [`market_install.rs:43`](file:///d:/Downloads/Marguerite/core/src/gateway/market_install.rs#L43) |
| sidecar JSON / stream | 30s / 300s | [`sidecar_proxy.rs:49-52`](file:///d:/Downloads/Marguerite/core/src/gateway/sidecar_proxy.rs#L49-L52) |
| sidecar 审批 list / resolve | 2s / 5s | [`approvals.rs:49`](file:///d:/Downloads/Marguerite/core/src/gateway/approvals.rs#L49)、[`:53`](file:///d:/Downloads/Marguerite/core/src/gateway/approvals.rs#L53) |
| sidecar clarify | 3s | [`clarify.rs:56`](file:///d:/Downloads/Marguerite/core/src/gateway/clarify.rs#L56) |
| MCP 探测 | 8s | [`mcp.rs:20`](file:///d:/Downloads/Marguerite/core/src/gateway/mcp.rs#L20) |
| 服务端 idle | 180s | [`server.rs:560`](file:///d:/Downloads/Marguerite/core/src/gateway/server.rs#L560) |
| 团队整轮 | 180s 默认 | [`bridge.rs:42`](file:///d:/Downloads/Marguerite/core/src/team/bridge.rs#L42) |
| provider 读超时 | 由 `BudgetPolicy::Standard` 推导（180s） | [`llm.rs:193`](file:///d:/Downloads/Marguerite/core/src/model/llm.rs#L193) |

**为什么算补丁**：`BudgetPolicy` 已经存在（[`budget_policy.rs:63-97`](file:///d:/Downloads/Marguerite/core/src/agent/budget_policy.rs#L63-L97)、[`:195-213`](file:///d:/Downloads/Marguerite/core/src/agent/budget_policy.rs#L195-L213)），但 gateway 没有接它，继续按模块各自写常量。HTTP 族 10/15/30/300 四个值没有任何一处说明「谁该用哪个档」；sidecar 2/3/5/30 同理。

#### 重试：5 出现两次，另有 2/1 与按档位 2–5

- [`budget_policy.rs:81`](file:///d:/Downloads/Marguerite/core/src/agent/budget_policy.rs#L81) `MAX_RETRIES=5`
- [`long_running.rs:19`](file:///d:/Downloads/Marguerite/core/src/automation/long_running.rs#L19) `MAX_RETRIES=5`（同名同值、不同模块各定义一次）
- [`cache/selfcheck.rs:79`](file:///d:/Downloads/Marguerite/core/src/cache/selfcheck.rs#L79) `max_retries=2`
- [`chain/templates.rs:231`](file:///d:/Downloads/Marguerite/core/src/chain/templates.rs#L231) `max_retries=1`
- [`budget_policy.rs:199-204`](file:///d:/Downloads/Marguerite/core/src/agent/budget_policy.rs#L199-L204) 按档位 Simple/Standard/Complex/Deep 给 2/3/4/5

#### 缓存 TTL：5s / 60s / 600s 三套

- 召回记忆 KB 进程缓存 5s：[`chat.rs:2318`](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L2318)
- MCP 工具清单 60s：[`mcp.rs:26`](file:///d:/Downloads/Marguerite/core/src/gateway/mcp.rs#L26)
- 导入预览 10 分钟：[`memory_import.rs:39`](file:///d:/Downloads/Marguerite/core/src/gateway/memory_import.rs#L39)

#### 阈值比例：有分散，但没有发现同语义冲突

- [`budget_policy.rs:186-192`](file:///d:/Downloads/Marguerite/core/src/agent/budget_policy.rs#L186-L192) 用分数带 `0..=1 / 2..=3 / 4..=6 / else` 划档；
- [`debate.rs:85`](file:///d:/Downloads/Marguerite/core/src/team/debate.rs#L85) `budget_ratio=0.20`，[`:421/:430`](file:///d:/Downloads/Marguerite/core/src/team/debate.rs#L421) 又给两个方案 `score=0.8`；
- [`team/executor.rs:913`](file:///d:/Downloads/Marguerite/core/src/team/executor.rs#L913) 用 `/10000` 做百分比。

这些比例分属不同语义（任务体量、辩论代价、预算占用），**不能证明它们「应当一致」**，所以本轮只记录分布，不把它们判成缺陷（见 §5）。

### 2.2 特判分支（按具体文案 / 具体 id 判断）

| 位置 | 分支 | 为什么算补丁 | 重写方向 |
|---|---|---|---|
| [`AgentPersonaBadge.vue:25`](file:///d:/Downloads/Marguerite/webui/src/components/chat/AgentPersonaBadge.vue#L25)、[`EmptyStateChips.vue:261`](file:///d:/Downloads/Marguerite/webui/src/components/chat/EmptyStateChips.vue#L261)、[`AgentsView.vue:106`](file:///d:/Downloads/Marguerite/webui/src/views/AgentsView.vue#L106)、[`ChatView.vue:1536`](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L1536)、[`ExpertCenterView.vue:244`](file:///d:/Downloads/Marguerite/webui/src/views/ExpertCenterView.vue#L244)/[`:249`](file:///d:/Downloads/Marguerite/webui/src/views/ExpertCenterView.vue#L249)/[`:365`](file:///d:/Downloads/Marguerite/webui/src/views/ExpertCenterView.vue#L365)、[`App.vue:1302`](file:///d:/Downloads/Marguerite/webui/src/App.vue#L1302) | 8 处代码按 `id === 'main'` 分叉文案/样式/选择 | 「主智能体」是领域身份，不是字符串字面量；分散 6 个文件后，新增默认应答者要改 8 处 | agent 元数据加 `isDefaultResponder`，由一个 selector 输出；组件只读布尔 |
| [`useSessions.ts:255-259`](file:///d:/Downloads/Marguerite/webui/src/composables/useSessions.ts#L255-L259) | `key.includes(':webchat:')` / `:subagent:` / `:cli:` 决定 surface | 行为从会话 key 文本反推；key 格式一变，分组/标签就错 | 后端落库 `surface` 字段；旧行用一次性解析器，组件不再嗅字符串 |
| [`approvals.rs:393-395`](file:///d:/Downloads/Marguerite/core/src/gateway/approvals.rs#L393-L395) | `key.contains("fingerprint") || key.starts_with("review")` 决定是否进展示面 | 安全相关的展示策略靠字段名子串判断，改名即失效 | 显式 `review_metadata` 布尔或字段 allowlist；解析在边界层做一次 |
| [`formation.rs:46`](file:///d:/Downloads/Marguerite/core/src/gateway/formation.rs#L46)/[`:53`](file:///d:/Downloads/Marguerite/core/src/gateway/formation.rs#L53)/[`:59`](file:///d:/Downloads/Marguerite/core/src/gateway/formation.rs#L59) | 3 处硬编码 `"lead"` 角色 id | 角色标识与路由枚举 `RoleKind::Lead` 两套真源 | 用 `RoleKind::Lead` 常量/构造器，节点 id 由工厂生成 |

**没找到**：形如 `if (xxx === 'special')` 的产品特判；上述是「具体 id / 字段名 / key 文本」三类里最可复核的样本。特判是否合理无法静态判定（见 §5）。

### 2.3 重复样式与样式补丁

- **`!important` 90 处**（首跑）。当前热点：[`base.css`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css) 17、[`ChatComposer.vue`](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatComposer.vue) 15、[`DesktopPet.vue`](../../artifacts/recovery-staging-2026-11-13/DesktopPet.vue) 8、[`MetaSkillSetupCard.vue`](file:///d:/Downloads/Marguerite/webui/src/components/chat/MetaSkillSetupCard.vue) 5、[`PetOverlayView.vue`](file:///d:/Downloads/Marguerite/webui/src/views/PetOverlayView.vue) 4。
- **composer 表面 6 个文件、101 处匹配**：`ChatComposer.vue` 57、`apple-modern.css` 17、`chat-view.css` 13、`chat-surface-v2.css` 8、`marguerite-night/world.css` 7、`ChatView.vue` 1。
- **`.modal-overlay` 7 份复制**（见 §0 第 4 条）。
- **reduced-motion 160 处 / 127 文件**：每个组件自己写 `@media (prefers-reduced-motion: reduce)`，而不是一个全局 kill-switch + 少量例外。全局兜底在 [`base.css:2548-2552`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css#L2548-L2552)、[`a11y-overrides.css:25-27`](file:///d:/Downloads/Marguerite/webui/src/styles/a11y-overrides.css#L25-L27)，但复制没有停止。
- **focus-visible 353 处 / 142 文件**：全局统一 outline 在 [`base.css:2562-2575`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css#L2562-L2575)，组件又各自补一套。

**样式补丁的典型对话**：
- [`ChatComposer.vue:1596-1597`](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatComposer.vue#L1596-L1597) 注释原文：「`!important` beats apple-modern's `#app .chat .chat-input-panel:focus-within` id-scoped surface.」
- [`ChatComposer.vue:2267-2269`](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatComposer.vue#L2267-L2269)：「`!important` 用于压过 apple-modern 的 `#app .chat .chat-input-panel .btn--icon`」。
- [`marguerite-night/world.css:373-377`](file:///d:/Downloads/Marguerite/webui/src/themes/marguerite-night/world.css#L373-L377)：解释「只写 `[data-theme] .chat-input-panel` 实测仍是 16px 模糊 + 72% 底色」，所以选择器必须带 `#app .chat .chat-composer--floating`。
- 并发会话 08:13 新增的 [`chat-surface-v2.css:8-11`](file:///d:/Downloads/Marguerite/webui/src/styles/chat-surface-v2.css#L8-L11) 又把「选择器一律带 `.chat.chat-surface-v2`，保证高于各组件 scoped 规则」写成纪律——这是同一模式的第三次加码，不是本轮改动，但正好证明问题在继续。

### 2.4 字号层级：49 级，306 条 <11px

- 解析后的不同字号：**49 个**；其中 8–32px 文本区间 45 个。
- 最高频：13px 898 次、14px 516 次、11px 354 次、12px 313 次、10px 190 次、10.5px 82 次、16px 68 次、11.5px 60 次、19px 39 次、12.5px 28 次。
- **<11px 声明 306 条**。其中 1 条是 SVG 地图标签 [`IslandView.vue:688`](file:///d:/Downloads/Marguerite/webui/src/views/IslandView.vue#L688) `2.6px`，1 条是把警告三角当文字画 [`SettingsDialog.vue:1130`](file:///d:/Downloads/Marguerite/webui/src/components/settings/SettingsDialog.vue#L1130) `7px`；其余是 8–10.5px 的 UI 标签，例如 [`RouterFxStrip.vue:861`](file:///d:/Downloads/Marguerite/webui/src/components/chat/RouterFxStrip.vue#L861) `8.5px`、[`DeliveryReceiptCard.vue:349`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/receipt/DeliveryReceiptCard.vue#L349) `10.5px`。
- **29 条无法静态解析**（`em`/`clamp`/`inherit`/无 fallback token），所以真实层级数只可能比 49 更高。
- **两套/三套 token 家族**：`--fs-*`（13/14/16/19/26/32）与 `--shell-font-*`（12/11）并存；`chat-surface-v2.css:32` 又加 `--chat-content-size:0.9375rem`（15px）。这直接违反「正文 12 / 次要 11 起」的单一权威：`--fs-xs` 从 13 起，shell 从 12/11 起，新层从 15 起。
- **7 条引用未定义 token**：`--fs-2xs` 5 次（[`OrchestrationRunCard.vue:893`](file:///d:/Downloads/Marguerite/webui/src/components/chat/OrchestrationRunCard.vue#L893) 等，靠 fallback 11px）、`--fs-base` 1 次（[`ClarifyCard.vue:714`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/interrupt/ClarifyCard.vue#L714)）、`--font-size-sm` 1 次（[`TerminalPanel.vue:367`](file:///d:/Downloads/Marguerite/webui/src/components/workbench/TerminalPanel.vue#L367)）。

### 2.5 动效时长：90 条 >400ms，全部是 animation

- 首跑 `motion_over_limit=90`；`--list` 前 20 条全部是 `animation`，`transition` 未发现 >400ms 的字面值。
- 最长清单：

| 时长 | 位置 | 用途 |
|---|---|---|
| 142s / 132s / 118s / 108s / 96s | [`GlassBackdrop.vue:111`](file:///d:/Downloads/Marguerite/webui/src/components/GlassBackdrop.vue#L111)/[`:90`](file:///d:/Downloads/Marguerite/webui/src/components/GlassBackdrop.vue#L90)/[`:81`](file:///d:/Downloads/Marguerite/webui/src/components/GlassBackdrop.vue#L81)/[`:100`](file:///d:/Downloads/Marguerite/webui/src/components/GlassBackdrop.vue#L100)/[`:66`](file:///d:/Downloads/Marguerite/webui/src/components/GlassBackdrop.vue#L66) | 玻璃背景漂移 |
| 60s | [`SplashView.vue:473`](file:///d:/Downloads/Marguerite/webui/src/views/SplashView.vue#L473)、[`CronView.vue:1862`](file:///d:/Downloads/Marguerite/webui/src/views/CronView.vue#L1862) | 射线旋转 / 表盘旋转 |
| 46s / 34s / 32s / 26s / 24s | [`marguerite-night/world.css:185`](file:///d:/Downloads/Marguerite/webui/src/themes/marguerite-night/world.css#L185)、[`ember/world.css:143`](file:///d:/Downloads/Marguerite/webui/src/themes/ember/world.css#L143)、[`miami/world.css:105`](file:///d:/Downloads/Marguerite/webui/src/themes/miami/world.css#L105)、[`SplashView.vue:437`](file:///d:/Downloads/Marguerite/webui/src/views/SplashView.vue#L437)、[`vapor/world.css:160`](file:///d:/Downloads/Marguerite/webui/src/themes/vapor/world.css#L160) | 主题极光/漂移 |
| 3.8s / 3.2s | [`ChatEffortSlider.vue:446`](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatEffortSlider.vue#L446)、[`DesktopPet.vue:1719`](file:///d:/Downloads/Marguerite/webui/src/components/pet/DesktopPet.vue#L1719) | 扫光 / 桌宠呼吸 |

**判断**：这些多数是环境动效，不是错；错在**没有 token 权威**。`--dur-slow:1200ms`、`--dur-pulse:1800ms` 只覆盖两个档，90 条环境动效全部写裸值，改主题或做 reduced-motion 时无法一处收口。

### 2.6 三态覆盖：20 个主要视图，10 个齐全（50%）

口径：首屏加载 / 错误 / 空是否有**独立的可见分支**；Chat 的错误态是消息级 `.msg-error-card`（不是页面级），仍计入。

| 视图 | 载 | 错 | 空 | 缺口 |
|---|---|---|---|---|
| ChatView | ✓ | ✓ | ✓ | — |
| ChannelsView | ✓ | ✓ | ✓ | — |
| PluginsView | — | ✓ | ✓ | 主列表无 loading（只有抽屉 detailLoading） |
| SkillsView | ✓ | ✓ | ✓ | — |
| CronView | ✓ | ✓ | ✓ | — |
| OverviewView | ✓ | — | ✓ | 无页面级错误分支；[`healthLoading`](file:///d:/Downloads/Marguerite/webui/src/views/OverviewView.vue#L11) 与 [`health-empty`](file:///d:/Downloads/Marguerite/webui/src/views/OverviewView.vue#L107) 有 |
| ExpertCenterView | ✓ | ✓ | ✓ | — |
| EngineHealthView | — | ✓ | — | 只有 [`error`](file:///d:/Downloads/Marguerite/webui/src/views/EngineHealthView.vue#L15)；无 loading/页面空态 |
| LogsView | ✓ | ✓ | ✓ | — |
| LocalModelsView | ✓ | ✓ | — | [`error`](file:///d:/Downloads/Marguerite/webui/src/views/LocalModelsView.vue#L13) + 成本卡 [`loading`](file:///d:/Downloads/Marguerite/webui/src/views/LocalModelsView.vue#L44)；无空态 |
| ControlCenterView | — | ✓ | ✓ | 无 loading；[`error`](file:///d:/Downloads/Marguerite/webui/src/views/ControlCenterView.vue#L390) + `cc-empty` |
| McpView | — | ✓ | ✓ | 无 loading；[`serversError`](file:///d:/Downloads/Marguerite/webui/src/views/McpView.vue#L18) + [`EmptyState`](file:///d:/Downloads/Marguerite/webui/src/views/McpView.vue#L112) |
| AgentsView | ✓ | ✓ | ✓ | — |
| HarnessView | — | ✓ | ✓ | 无 loading；空态/错误态有 |
| ToolsView | ✓ | ✓ | ✓ | — |
| SessionsView | ✓ | ✓ | ✓ | — |
| UsageView | ✓ | ✓ | ✓ | — |
| FleetView | ✓ | ✓ | — | [`loading`](file:///d:/Downloads/Marguerite/webui/src/views/FleetView.vue#L27) + [`error`](file:///d:/Downloads/Marguerite/webui/src/views/FleetView.vue#L25)；无空态 |
| KnowledgePagesView | — | ✓ | ✓ | 无 loading；多处 error/empty |
| TaskWorkspaceView | — | ✓ | ✓ | 无 loading；[`switchError`](file:///d:/Downloads/Marguerite/webui/src/views/TaskWorkspaceView.vue#L145) 由子卡展示，[空态](file:///d:/Downloads/Marguerite/webui/src/views/TaskWorkspaceView.vue#L156) 有 |

**汇总**：三态齐全 **10/20（50%）**；载 13/20、错 19/20、空 17/20。最普遍缺口是 loading（7 个视图缺），不是错误态。

### 2.7 键盘可达

- 全局可配置快捷键 **8 个**（[`shortcuts.ts:42-105`](file:///d:/Downloads/Marguerite/webui/src/stores/shortcuts.ts#L42-L105)）。
- 20 个主视图里只有 **4 个**自身声明 `@keydown`（Chat / Channels / Logs / Fleet）；其余依赖全局/子组件。
- `focus-visible` 353 处 / 142 文件；20 个主视图里 **14 个自身没有 focus-visible 规则**，靠 [`base.css:2562-2575`](file:///d:/Downloads/Marguerite/webui/src/assets/base.css#L2562-L2575) 的全局 universal outline 兜底。
- **明确的键盘缺口**：
  - [`WorkspaceEditorView.vue:69`](file:///d:/Downloads/Marguerite/webui/src/views/WorkspaceEditorView.vue#L69)：`<span class="editor-tab__close" @click.stop>` 嵌在 `<button>` 里；关闭 tab 只能鼠标点，且嵌套交互元素本身不合法。
  - [`GraphView.vue:65`](file:///d:/Downloads/Marguerite/webui/src/views/GraphView.vue#L65)：`<span @click="pick(r)">` 无 `tabindex`/`role`/`keydown`。
  - [`BrowserCockpitView.vue:42`](file:///d:/Downloads/Marguerite/webui/src/views/BrowserCockpitView.vue#L42)：`<div class="cockpit-shot-wrap" @click>` 无键盘入口。
  - [`SplashView.vue:265`](file:///d:/Downloads/Marguerite/webui/src/views/SplashView.vue#L265)：整屏 `@click="enter"`，文件内无 `@keydown`/`tabindex`。
  - `CronView` 两个 `role="dialog" aria-modal="true"` 弹窗（[`:49`](file:///d:/Downloads/Marguerite/webui/src/views/CronView.vue#L49)、[`:138`](file:///d:/Downloads/Marguerite/webui/src/views/CronView.vue#L138)）没有 `useDialogA11y`，也没有 Esc/焦点陷阱；对照 `ConfirmModal` 用了 [`useDialogA11y`](file:///d:/Downloads/Marguerite/webui/src/components/ConfirmModal.vue#L59)。

### 2.8 后端错误丢弃

| 指标 | 非测试路径计数 | 热点 |
|---|---|---|
| `let _ =` | **555** | [`cli/program.rs`](file:///d:/Downloads/Marguerite/core/src/cli/program.rs) 49、[`model/llm.rs`](file:///d:/Downloads/Marguerite/core/src/model/llm.rs) 22、[`agent/stream_loop.rs`](file:///d:/Downloads/Marguerite/core/src/agent/stream_loop.rs) 19、[`gateway/local_models.rs`](file:///d:/Downloads/Marguerite/core/src/gateway/local_models.rs) 14、[`gateway/market_install.rs`](file:///d:/Downloads/Marguerite/core/src/gateway/market_install.rs) 13、[`gateway/chat.rs`](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs) 12 |
| `.unwrap()` | **87** | [`guard/escalation_registry.rs`](file:///d:/Downloads/Marguerite/core/src/guard/escalation_registry.rs) 8、[`guard/gateway.rs`](file:///d:/Downloads/Marguerite/core/src/guard/gateway.rs) 8、[`intent/classifier.rs`](file:///d:/Downloads/Marguerite/core/src/intent/classifier.rs) 7、[`vision/mod.rs`](file:///d:/Downloads/Marguerite/core/src/vision/mod.rs) 7、[`guard/approval_registry.rs`](file:///d:/Downloads/Marguerite/core/src/guard/approval_registry.rs) 6 |
| Python 静默 catch | **573** | [`gateway/boot.py`](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/gateway/boot.py) 39、[`migration/opensquilla_home.py`](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/migration/opensquilla_home.py) 23、[`artifacts.py`](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/artifacts.py) 16、[`engine/runtime.py`](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/engine/runtime.py) 16、[`gateway/websocket.py`](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/gateway/websocket.py) 13 |

**不是每一条都是缺陷**。例如 `remove_dir_all` 清理失败、事件通道关闭失败，很多是有意忽略。真正需要盯的是「状态/持久化」类： [`chat.rs:854`](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L854) 任务检查点、[`:947`](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L947)/[`:1043`](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L1043) 任务终态、[`:2618`](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L2618) 轮次落库；Python 侧 [`approval_queue.py:351`](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/application/approval_queue.py#L351)、[`artifacts.py:1278`](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/artifacts.py#L1278) 的 `except ...: pass`。这些一旦失败，界面只表现为「状态没更新」。

### 2.9 TODO/FIXME 与补丁考古注释

- 严格注释标记（`TODO/FIXME/HACK/XXX/临时方案/临时补丁/特判`）：**仅 4 条**，其中 3 条是元文本/模板：
  - [`protocol.rs:615`](file:///d:/Downloads/Marguerite/core/src/gateway/protocol.rs#L615) 解释「同名特判」的历史；
  - [`brief.rs:54`](file:///d:/Downloads/Marguerite/core/src/governance/brief.rs#L54) 规定「产物中不得出现 TODO」；
  - `init_skill.py:62/124` 是技能模板里的占位示例。
- 真正多的是**补丁考古注释**：注释行出现「此前/修复前/旧实现/历史遗留/临时方案/临时补丁/绕开/绕过」共 **600 条**；热点：[`gateway/chat.rs`](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs) 25、[`orchestration/mod.rs`](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs) 25、[`gateway/methods.rs`](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs) 20、[`ChatView.vue`](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue) 12。
- 结论：本仓不靠 TODO 记账，靠「修复后再写一段此前如何」记账。注释有价值，但它是**事后解释**，不是**设计权威**；重写时应把重复出现的「为什么现在这样」提炼成规则，而不是继续追加考古段。

---

## 3. 门禁首跑数值与基线

基线文件：[`scripts/design-authority-baseline.json`](file:///d:/Downloads/Marguerite/scripts/design-authority-baseline.json)。首跑 17 项、**0 回归、11 项未达设计目标**。

| 指标 | 首跑/基线 | 设计目标 | 首跑状态 | 并发漂移（观察值，非最终） |
|---|---|---|---|---|
| 间距 token 覆盖率 | 35.1% | ≥70% | TARGET | 35.1% |
| 字号层级数 | 49 | ≤8 | TARGET | 49 |
| <11px 字号声明 | 306 | 0 | TARGET | 306 |
| 无法解析字号声明 | 29 | 仅棘轮 | PASS | 29 |
| 字号 token 家族 | 2 | ≤1 | TARGET | 2 |
| 未定义字号 token 引用 | 7 | 0 | TARGET | 7 |
| 动效 >400ms | 90 | 0 | TARGET | 90 |
| `!important` | 90 | 0 | TARGET | **93 → FAIL** |
| 断点不同值 | 20 | ≤4 | TARGET | 20 |
| 断点出现数 | 174 | ≤40 | TARGET | **176 → FAIL** |
| 单断点最大重复 | 30 | ≤10 | TARGET | **31 → FAIL** |
| `.modal-overlay` 文件数 | 7 | ≤1 | TARGET | 7 |
| 补丁考古注释 | 600 | 仅棘轮 | PASS | **601→603 → FAIL** |
| 非测试 `let _ =` | 555 | 仅棘轮 | PASS | **557→564 → FAIL** |
| 非测试 `.unwrap()` | 87 | 仅棘轮 | PASS | 87 |
| Python 静默 catch | 573 | 仅棘轮 | PASS | 573 |
| gateway TIMEOUT 常量 | 16 | 仅棘轮 | PASS | 16 |

**怎么读**：
- 默认档只把「比基线更差」判 `FAIL`；`TARGET` 是设计债，不阻断，但会在每次运行里重复出现，避免被忘记。
- `--strict` 把 `TARGET` 也判 FAIL；10:31 严格档是 **8 目标未达 + 5 回归**。
- `--write-baseline` **只接受更好的值**；当前 `93 / 176 / 31 / 603 / 564` 不会被写进去。若并发会话的新断点是设计决定，需要人工确认后改基线，脚本不会自动接受变差。

**并发说明**：10:25–10:31 复跑的 5 个 FAIL 全部来自其他会话在 08:13–10:31 期间新增/修改的文件（`webui/src/styles/chat-surface-v2.css`、`ChatComposer.vue`、`core/src/agent/worktree.rs`、`core/src/schedule/**` 等），不是本轮脚本改动。`--write-baseline` 运行时明确打印了：
```
[KEEP] important_count: current 93 is not better than baseline 90; baseline unchanged
[KEEP] breakpoint_occurrences: current 176 is not better than baseline 174; baseline unchanged
[KEEP] breakpoint_max_repeat: current 31 is not better than baseline 30; baseline unchanged
[KEEP] patch_history_comments: current 603 is not better than baseline 600; baseline unchanged
[KEEP] rust_non_test_let_discard: current 564 is not better than baseline 555; baseline unchanged
```

> 这 5 项里补丁注释与 `let _ =` 仍在随时间增长（600→601→602→603、555→557→562→564）。基线仍是 600/555，没有接受这些变差值；这是并发写盘导致的输入漂移，不是脚本随机性。

---

## 4. P0–P3 重写顺序与「改完怎么验证没变差」

> 排序原则：**先做零视觉风险、能立刻降门禁数的机械收口；再做会改变布局/观感、必须看截图的设计收口；最后做行为与错误处理**。

### P0 — 机械收口（零/近零视觉变化）

| # | 做什么 | 改哪里 | 改完怎么验证没变差 |
|---|---|---|---|
| P0-1 | 7 份 `.modal-overlay` 收成 1 个 `ModalShell` / 全局类；`ConfirmModal` 保留 `modal-top` prop | §0 第 4 条的 7 个文件 | `npx vitest run webui/src/components/ConfirmModal.a11y.test.ts webui/src/styles/layers.contract.test.ts`；7 个弹窗截图逐一对比；门禁 `modal_overlay_files=1` |
| P0-2 | 90 条裸动效时长改为 token（值不变，只换写法） | §2.5 清单 | 门禁 `motion_over_limit=0`；同一页面在 `prefers-reduced-motion: reduce` 下截图；不新增 `!important` |
| P0-3 | 消除 7 条未定义字号 token：定义 `--fs-2xs` 或改用 11px token；删 `--fs-base`/`--font-size-sm` 的 fallback 依赖 | [`OrchestrationRunCard.vue:893`](file:///d:/Downloads/Marguerite/webui/src/components/chat/OrchestrationRunCard.vue#L893)、[`ClarifyCard.vue:714`](file:///d:/Downloads/Marguerite/webui/src/components/chat/turn/interrupt/ClarifyCard.vue#L714)、[`TerminalPanel.vue:367`](file:///d:/Downloads/Marguerite/webui/src/components/workbench/TerminalPanel.vue#L367) | 门禁 `undefined_font_token_usages=0`；`vue-tsc`；三处组件截图对比 |

### P1 — 设计权威收口（会改变布局，必须看截图）

| # | 做什么 | 改哪里 | 改完怎么验证没变差 |
|---|---|---|---|
| P1-1 | 字号合并成一套 6 级字阶；删 `--shell-font-*`；把 11/12/10.5px 直写映射到 token | [`foundation.css:88-93`](file:///d:/Downloads/Marguerite/webui/src/assets/foundation.css#L88-L93)、[`shell-a11y.css:17-18`](file:///d:/Downloads/Marguerite/webui/src/styles/shell-a11y.css#L17-L18)、各组件 font-size | 门禁 `font_size_levels≤8`、`sub_11px=0`、`font_scale_families=1`；`npx vitest run`；聊天/设置/技能三页在 390/768/1440 截图；字号变化处逐条列出并人工确认 |
| P1-2 | 断点收成 4 个：480/640/768/1100；479→480、769→768、760→768 | §2.1 断点表 | 门禁 `distinct≤4`；完整 prelude 清单与门禁匹配漏算=0；777 探针退出 1→0；390/430/640/768/900/1024/1440 七档截图；`sidebar-layout.contract.test.ts`、`chat-reading-column.contract.test.ts` |
| P1-3 | composer 表面收成一个组件 + token；删 `#app .chat` 与 `!important`；主题只改 token | §2.3 composer 6 文件 | 门禁 `important_count` 下降；三个主题的 composer 计算样式对比（背景/模糊/高度）；`ChatComposer.popovers.test.ts`、`chat-reading-column.contract.test.ts`；截图 |

### P2 — 系统收口（有轻微观感/行为变化）

| # | 做什么 | 改哪里 | 改完怎么验证没变差 |
|---|---|---|---|
| P2-1 | 间距从「6/10/2/5px 直写」迁到 `--sp-*` 阶梯；新增需要的档（如 6/10 作为 `--sp-1-5`/`--sp-2-5`）或把 6→8、10→12 | §2.1 间距 | 门禁覆盖率上升；每个改动页在 390/768/1440 截图，逐条标注「预期位移 ≤2px」；`vue-tsc` + 全量 vitest |
| P2-2 | `!important` 90→0：先清 composer，再清 base/DesktopPet；只保留 reduced-motion/forced-colors 的 kill-switch 例外 | §2.3 | 门禁 `important_count=0`；每个被清文件截图；`layers.contract.test.ts` / a11y tests |
| P2-3 | gateway 超时/重试/TTL 收进 `GatewayBudget` 语义档；16 个 TIMEOUT 常量改为档位引用 | §2.1 超时/重试/TTL | `cargo test -p marguerite-core`（独立 `target-verify-orch`）；超时/重试用例逐条跑；clippy 零警告；行为矩阵（http/sidecar/stream/turn）不变 |
| P2-4 | reduced-motion 160 处 / focus-visible 353 处收成全局策略 + 少量例外 | §2.3 | 门禁新增计数下降；`prefers-reduced-motion` 截图；键盘 Tab 走查（至少 18 个停点） |

### P3 — 行为与债务

| # | 做什么 | 改哪里 | 改完怎么验证没变差 |
|---|---|---|---|
| P3-1 | 补 7 个 loading 缺口 + 3 个空态缺口，三态覆盖 10/20→20/20 | §2.6 | 每个视图加 loading/empty 分支；门禁/脚本统计 20/20；逐页截图；慢网/断网/空数据三场景手动走查 |
| P3-2 | 键盘缺口：关闭 tab 改 `<button>`；Graph 标签加 `role/tabindex/keydown`；Cockpit 截图区加键盘入口；Splash 加 Enter/Space；Cron 两个弹窗接 `useDialogA11y` | §2.7 | 键盘 Tab/Shift-Tab/Esc 走查；`ConfirmModal.a11y.test.ts` 同类测试；门禁 focus 统计不下降 |
| P3-3 | 错误丢弃分诊：`let _ =` 555 / `unwrap` 87 / silent catch 573 逐条标「可忽略 / 需日志 / 需上抛」；先改状态/持久化类 | §2.8 | 每条改动加日志/错误返回；对应单测断言日志或错误码；门禁三项计数只降不升；`cargo test -p marguerite-core` |
| P3-4 | 600 条补丁考古注释提炼为设计规则；重复的「此前/旧实现」合并进 `docs/design/**`，代码处只留一句规则引用 | §2.9 | 文档评审；门禁 `patch_history_comments` 下降；不改行为，不需要运行产品测试，但需 `check-doc-links.py` 通过 |

---

## 5. 本轮量化不了的指标

以下不是「没做」，是**静态扫描无法证明**，所以没有编指标充数：

1. **同一语义的阈值是否真的该一致**：HTTP 10/15/30/300s、sidecar 2/3/5/30s 可能各自有合理 scope；静态扫描只能列值，不能证明语义等价。需要按调用链标注 scope 后才能判「冲突」。
2. **特判分支是否合理**：`id === 'main'`、`key.includes(':webchat:')`、`fingerprint` 子串都可能是合法协议；静态扫描能定位，不能判对错。需要契约/行为测试。
3. **样式覆盖的实际 cascade 结果**：`!important` 90、`.modal-overlay` 7 份、composer 6 文件是静态计数；最终哪条规则赢取决于加载顺序、scoped 哈希、主题注入时机。只有浏览器 computed style / 截图能证明。
4. **动效超限的性能代价**：90 条 >400ms 是时长事实，不是掉帧事实；没有运行时 FPS/合成层数据。
5. **键盘可达的真实 Tab 顺序/焦点陷阱**：只统计了 `@keydown`/`focus-visible`/非按钮点击；没有跑浏览器 Tab 走查。`CronView` 缺 `useDialogA11y` 是静态事实，实际是否可用需运行时验证。
6. **三态的「质量」**：只统计「有没有独立分支」，没统计文案是否说人话、错误是否可恢复、空态是否有下一步。10/20 是覆盖率，不是质量分。
7. **字号的可读性/观感**：49 级、306 条 <11px 是计数；「读起来是否像作品」需要设计评审与截图，不是脚本能量化的。
8. **`let _ =` 的意图**：555 条里大量是清理/事件通道的有意忽略；静态扫描不能区分「有意」与「漏了」。只能逐条分诊。
9. **重复选择器的真实冲突面**：`.modal-overlay` 7 份、`.chat-composer` 6 文件是重复事实；是否造成视觉冲突要看具体页面与主题。
10. **`clamp`/`em` 字号的最终渲染值**：29 条无法静态解析，所以 49 级是下限，不是上限。

---

## 6. 交付物与复现

- 审计文档：本文件。
- 门禁：`scripts/check-design-authority.py`（纯 Python 标准库、无网络、无 npm；`--json` 可机读）。
- 基线：`scripts/design-authority-baseline.json`（当前 15 项；旧的断点出现数/单值重复数已退役，因为它们会惩罚规范值复用；只接受更好的值）。
- 确定性：脚本对**同一份输入**是确定性的（固定文件排序、固定指标顺序、无时间戳写入结果）。树稳定时连续两次 `--json` 的 SHA256 一致（早期实测 `D279F54A…379E` 两次相同）。10:25 后两次复跑差 1 个 `rust_non_test_let_discard`（561→562），差异来自并发会话新增了一个 Rust 文件（`rust_files 648→649`），不是脚本随机性；见 §3 的并发说明。
- 复跑：

```bash
python scripts/check-design-authority.py
python scripts/check-design-authority.py --strict --list
```

> 再次提醒：审计期间并发会话仍在写 `webui/`。若你看到门禁的 `!important`/断点数比本文表格更大，先看 `webui/src/styles/chat-surface-v2.css` 与 `ChatComposer.vue` 的 mtime；那不是本轮审计的改动，也不应被 `--write-baseline` 静默接受。

---

## 7. 监工巡检复核（2026-11-03）

### 7.1 断点：先纠正事实，再修真实漏算

- 修复前 `check-design-authority.py:104` 是 `@(media|container)[^{;]*?\((?:min|max)-width...`，已经能覆盖 `@container`、换行、`screen and`、嵌套与注释剥离，但**每个 at-rule 只消费第一个宽度条件**；逗号列表第二项及 `(` 后空白会漏。现改为 `AT_RULE_RE` 先取完整 prelude、`WIDTH_IN_PRELUDE_RE` 枚举全部宽度（脚本 105–106、314–319 行）。
- 当前 `breakpoint_distinct=4` 不是因为 720/760/820 仍漏算，而是这些 at-rule 已在 P1 改完。`git grep` 对 HEAD 的实测只有三处相关旧 at-rule：
  - `webui/src/styles/attention-system.css:44`：`max-width:720px` → `767.98px`；
  - `webui/src/styles/control-visual-system.css:694`：`760px` → `767.98px`；
  - `webui/src/styles/settings-forms.css:207`：`760px` → `767.98px`。
  - HEAD 的 `chat-view.css:19/690/839` 虽有 820px，但全是 composer 栏宽，不是断点，不能改。
- 完整清单见 `docs/audit/2026-11-03-breakpoint-preludes.md`：349 个样式文件、353 条 prelude、187 个宽度条件；门禁也匹配 187，漏算 0、多算 0；480/640/768/1100 分别 24/58/80/25 次，720/760/820 宽度条件 0。
- 命令 `python E:\tmp\scan_at_rules.py`：`INVENTORY_EXIT=0`。
- 受控反向自证 `python E:\tmp\probe_design_breakpoints.py`：套件退出 0；`@container (max-width:777px)` 插入时 `breakpoint_distinct=5`、退出 1，删除后 4、退出 0；逗号列表第二项 778px 同样 1→0。baseline fixture 还覆盖了换行、注释、`screen and`、嵌套和列表。
- 已保存的 P1 断点前后几何（`p1-before-bp-metrics.json` / `p1-bp-final-metrics.json`）并非全部相同，逐值如下，不拿“截图存在”冒充几何一致：
  - 767px：topbar top 4→8，composer top 571→622，inputPanel top 579→630，chat bottom 840→896；各对应宽度不变，horizontalScroll 均 false。这是移动规则从 720/760 扩到 `<768` 后会命中 767 的实际布局差异。
  - 769px：topbar/sidebar/chat 五元几何完全一致；composer top 627→628、inputPanel top 635→636（宽、高、左右不变）；horizontalScroll 均 false。
  - 上述证据只覆盖保存的聊天页，不冒充设置页逐组件几何证明。

### 7.2 断言强度：匹配已引号无关，补回归自检而不伪造降分

- `check-assertion-strength.mjs:136` 一直是 `/\bexpect\s*\(/g`，并不检查断言参数的引号；`toBe` / `toThrow` 都是 `expect(` 的 matcher，无需另算。
- 新增自检（脚本 546–547、568–570 行）：双引号 + 模板串 + `toThrow` 的 3 条断言删到 1 条必须 FAIL。
- `node scripts/check-assertion-strength.mjs --self-check`：8/8 PASS，`ASSERT_SELF_EXIT=0`。
- 独立临时 git 反例 `node scripts/check-assertion-strength.mjs --root E:\tmp\assert-test --base HEAD`：`assertions 2 → 1 (-1)`，`DOUBLE_QUOTE_PROBE_EXIT=1`。
- 全仓真实计数 `node scripts/check-assertion-strength.mjs`：TS 18946 / Python 62185 / Rust 18105 条断言；205 个变更测试文件，退出 0。因为不存在“单引号专用”实现，没有监工预言的修正后降分；不制造一个虚假的低分。

### 7.3 假数据：目录白名单 + 逐行理由豁免

- `check-placeholder-data.py` 的 composables/utils 与 docs 宽泛 INFO 豁免均已删除；只有 `TEST_FIXTURE_DIRS` 的显式目录降级为 INFO，生产目录里的 `.test.ts` 不再凭文件名豁免，文档规范讨论也必须逐行写理由。
- `fake-data-ok` 从“文件任意位置出现就豁免整份”修为逐行：必须有非空理由，且只跳过标记所在行；下一条未标记的 Agent B 仍会 FAIL。<!-- // fake-data-ok: 审计反例，非产品数据 -->
- `python E:\tmp\compare_placeholder_probe.py`：生产 composable 仅含 `// mock 数据` 时，旧逻辑 `BEFORE_EXIT=0`，新逻辑 `AFTER_EXIT=1`，反证套件退出 0。<!-- // fake-data-ok: 审计反例，非产品数据 -->
- `python scripts/check-placeholder-data.py --self-check`：11/11 PASS，退出 0；包含目录白名单、文档硬拦、注释命中、逐行豁免、空理由拒绝。
- `python scripts/check-placeholder-data.py`：最新复测扫描 2827 个文件，硬拦 0、INFO 1（唯一 INFO 是 pyengine 测试夹具），`PLACEHOLDER_STRICTER_EXIT=0`。

### 7.4 字号文档

- `docs/audit/2026-11-03-font-scale-map.md:1,77-80` 已统一为：49 → 6 级 UI（11/12/14/16/19/26）+ 1 个 42px 展示例外 = 7 个 CSS 字号值；2.6 SVG 用户单位不计入 CSS 字号。门禁同时断言实际集合逐项等于 `11/12/14/16/19/26/42`，不再只数数量。

### 7.5 基线棘轮与全项复测

- `motion_over_limit` 的 `first_measured=90` 是历史首测，现行 `baseline=0`；不是仍保留 90 作为门禁基线。
- `python scripts/check-design-authority.py --write-baseline`：`15 metrics, 0 ratcheted`，退出 0。没有“实测已降但基线未收”的项；两项更差值被拒绝写回。
- 401ms 动效探针：`motion_over_limit: 1 (baseline 0)`、退出 1；删除后 0、退出 0。因此 0 基线仍满足“>0 即红”。

| 指标 | 写前 baseline | 本次实测 | 写后 baseline | 处理 |
|---|---:|---:|---:|---|
| spacing_token_coverage_pct | 35.1 | 35.1 | 35.1 | 不变 |
| font_size_levels | 7 | 7 | 7 | 不变 |
| sub_11px_font_declarations | 0 | 0 | 0 | 不变 |
| font_unresolved_declarations | 29 | 29 | 29 | 不变 |
| font_scale_families | 1 | 1 | 1 | 不变 |
| undefined_font_token_usages | 0 | 0 | 0 | 不变 |
| motion_over_limit | 0 | 0 | 0 | 不变；401ms 探针仍红 |
| important_count | 86 | 86 | 86 | 不变 |
| breakpoint_distinct | 4 | 4 | 4 | 不变 |
| modal_overlay_files | 1 | 1 | 1 | 不变 |
| patch_history_comments | 600 | 606 | 600 | `[KEEP]`，拒绝变差 |
| rust_non_test_let_discard | 555 | 564 | 555 | `[KEEP]`，拒绝变差 |
| rust_non_test_unwrap | 79 | 79 | 79 | 不变 |
| python_silent_catch | 573 | 573 | 573 | 不变 |
| gateway_hardcoded_timeout_consts | 16 | 16 | 16 | 不变 |

### 7.6 门禁内置反例与仍未通过项

`python scripts/check-design-authority.py --self-check` 已实现，实测 `DESIGN_SELF_CHECK_EXIT=0`，三条都是真实扫描函数产出的数值差：

- `breakpoint_container_777`：`breakpoint_distinct 4 → 5 → 4`，`container_777_count=1`；
- `assertion_double_quote`：`assertions 3 → 1`；
- `production_comment_mock`：`hard_hits 0 → 1 → 0`，级别为 `fail`。

`python scripts/check-design-authority.py --strict` 实测 `DESIGN_STRICT_EXIT=1`：11 PASS，仍有 2 个 regression + 2 个 TARGET。逐项分类如下；这些是实现债，不是基线可代背，也不是扫描器算错：

| 项目 | 当前 / baseline 或目标 | 分类与证据 |
|---|---|---|
| `patch_history_comments` | 606 / baseline 600 | 实现未清；`--list` 热点为 gateway/chat.rs 25、orchestration/mod.rs 25、gateway/methods.rs 20。保持 baseline 600，不写 606。 |
| `rust_non_test_let_discard` | 564 / baseline 555 | 实现未清；`--list` 热点为 cli/program.rs 49、model/llm.rs 22、agent/stream_loop.rs 20。保持 baseline 555，不写 564。 |
| `spacing_token_coverage_pct` | 35.1% / target ≥70% | 实现未达；原始间距仍有 6px×318、8px×302、4px×212 等，不能用基线冒充达标。 |
| `important_count` | 86 / target 0 | 实现未达；当前 86 条仍需逐项清理，不能改成 0 基线后宣称债务消失。 |
