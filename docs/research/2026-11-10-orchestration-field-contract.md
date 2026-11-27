# 编排 / 子代理字段契约（前端 → 后端对齐清单）

- **日期**：2026-11-10
- **产出方**：前端线（W-5 / W-6 暂停期间产出，只读，不含实现）
- **用途**：后端线正在补 `BlockedOn` 与成员级字段，两边先对齐字段名、可空性与降级口径，避免后端交付后前端返工。
- **边界**：本文不修改任何 Rust、不改 `useOrchestrationRuns.ts` 的聚合逻辑、不新增 DOM 节点。文中「前端」侧的行号均为**当前主树**实测位置。
- **证据等级**：【实测】= 本次在主树读过代码/跑过 grep；【建议】= 本文提出、需后端确认；【待确认】= 主树查不到。

---

## 0. 先约定命名：两条表面，两套风格

同一件事在两个表面上用了两种命名，**这是现状，不是笔误**：

| 表面 | 命名风格 | 例子 | 前端读取点 |
|---|---|---|---|
| 编排进度帧（`session.event.progress`，`kind: "orchestration"`） | camelCase | `elapsedMs`、`memberEstimate`、`artifactsTruncated` | [useOrchestrationRuns.ts](file:///d:/Downloads/Marguerite/webui/src/composables/chat/useOrchestrationRuns.ts#L231-L403) |
| 子代理回报 payload | snake_case | `elapsed_ms`、`blocked_on`、`terminal_reason` | [SubagentCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/SubagentCard.vue#L134-L158) |

契约要求：**不要为了统一而改其中一边**。前端对子代理 payload 已经做了双读兜底（`elapsed_ms ?? elapsedMs`、`blocked_on ?? blockedOn`，见 SubagentCard.vue:144、:155）；编排帧只读 camelCase。如果后端要统一成一种，请先改这条契约，而不是直接改帧。

---

## 1. 已有字段盘点（后端当前就在发，前端已在用）

| 帧 / 位置 | 字段 | 前端用途 | 证据 |
|---|---|---|---|
| `run_started` | `runId`、`form`、`goal`、`memberEstimate`（可缺键）、`nodeTotal` | 建卡、形态标签、目标、成员总数、计划节点数 | useOrchestrationRuns.ts:239-264；两字段由 `ProgressReporter::commit_start` 在派发集确定后随首帧发出 |
| `member_started` | `memberId`、`role`、`roleLabel`、`task` | 成员行 | useOrchestrationRuns.ts:272-291 |
| `member_thinking` | `thinking`、`round` | 思考轮次 | useOrchestrationRuns.ts:295-306 |
| `tool_call` | `tool`、`argsPreview` | 工具行 | useOrchestrationRuns.ts:309-322 |
| `tool_result` | `tool`、`ok`、`outputPreview`、`elapsedMs` | 工具行收口 | useOrchestrationRuns.ts:325-335 |
| `member_completed` | `ok`、`elapsedMs`、`summary`、`artifacts`、`artifactsTruncated` | 成员终态、产物清单 | useOrchestrationRuns.ts:338-351；`elapsedMs` 由 `core/src/orchestration/mod.rs:7303-7330` 的测试断言必须存在且非空 |
| `run_completed` | `ok`、`reply`、`summaries[]` | 总结与补收口 | useOrchestrationRuns.ts:360-384 |
| `run_failed` | `error` | 失败原因 | useOrchestrationRuns.ts:387-399 |

> 主树实测（2026-11-10）：`grep -n "blocked_on|blockedOn" core/src` **0 命中**。所以「阻塞原因」在后端是**全新字段**，名字由本清单提出，需后端确认。

---

## 2. 前端期望的字段（D3 / D4）

「缺省展示」列写的是**用户看到什么**；「缺失时降级」列写的是**代码怎么走**。两列都必须成立，否则就是编造。

| 字段 | 所在帧 / payload | 类型 | 可空 | 缺省展示 | 缺失时前端降级 | 归属 |
|---|---|---|---|---|---|---|
| `elapsedMs` | `member_completed` / `tool_result` | `number`（毫秒，≥0） | 是（成员运行中、旧快照） | 运行中显示本地秒表（`42s`）；终态 `12.3s` | 运行中 → 本地秒表（本地观测，允许）；**终态缺失 → `—` + `data-empty`，不再补算**（2026-11-10 起，见 §8 C1/C2/C4） | **后端已有**；2026-11-10 起收口时会给未上报的成员补终态耗时 |
| `elapsed_ms` | 子代理 payload | `number`（毫秒） | 是 | `—`，且 `data-empty="true"` | 直接写 `—`，不估、不取消息时间戳 | **尚未接（见 §7 第 3 条）** |
| `blockedOn` | `member_started`（首帧即阻塞）或成员心跳帧 | **`object`：`{ code: string, params: object }`**（见 §3.1） | 是（`null` / 缺键 = 未阻塞） | 不渲染阻塞行，行高 48px；键在但值为空对象 → 显示 `—` 且行高 72px | 键不存在 → 不渲染阻塞区；`code` 不认识 → 落 `unknown` 档并保留原码（§3.1） | **后端新增（D3）** |
| `blocked_on` | 子代理 payload | 同上（snake_case 表面） | 是 | `—` | 同上，但走 SubagentCard 的降级 | **尚未接（见 §7 第 3 条）** |
| `blockedCode` | 同 `blockedOn` | 七码枚举（见 §3.1） | 是 | 无（仅用于埋点/图例联动） | 缺 → 用 `blockedOn.code`；未知 → `unknown` 档 | **后端新增（D3）** |
| `state` | `member_started` / `member_completed` | 五态枚举（见 §3.2） | 是 | 由 `status` 派生 | 缺 → 退回三态 `running/ok/error`；`blocked` 由 `blockedOn` 派生；成员级 `partial` 不存在 | **后端新增（可选）** |
| `tokens` | `member_completed` | `number`（本成员累计） | 是 | `—` | 仅当 `typeof === 'number' && Number.isFinite` 才显示，否则 `—`（**不写 0**） | **后端新增（D4）** |
| `reported` | `member_completed` | `boolean` | 是 | 无（不影响可见文案） | 缺 → 用 `status !== 'running'` 推断 | **后端新增（建议）** |
| `memberEstimate` | `run_started` | `number`（**整键可缺省**） | 缺键（**不是** `null`） | 缺键 → 进度条不确定态 | 见 §3.3：缺键 = 不声称知道分母；出现 `null` 视为违约 | **后端已有（2026-11-10 改为不可知即缺键）** |
| `nodeTotal` | `run_started` | `number`（计划节点总数） | 是（缺键即未提供） | 可展示「共 N 个节点，已派发 M」 | 缺 → 不展示节点总数；**不得**用它当分母 | **后端新增（2026-11-10）** |
| `tools` | —（不新增） | `OrchestrationToolRow[]` | — | 前端由 `tool_call`/`tool_result` 成对拼出 | 不改 | **前端自算，后端不要上报** |
| `toolCalls` | `member_completed` | `number` | 是 | 用 `tools.length` | 缺 → `tools.length` | **后端可选，非必需** |
| `artifacts` | `member_completed` | `string[]` | 是 | 不显示交付物条 | 旧帧 → 正则从 `argsPreview` 回退（会漏会误，代码里已标明是兜底） | **后端已有** |
| `artifactsTruncated` | `member_completed` | `boolean` | 是 | 不显示「已截断」 | 缺 → 视为未截断 | **后端已有** |

硬性口径（每一条都已有测试锚点，改字段不能把它们弄红）：

1. **没有值写 `—`，不写 `0`、不写 `null`、不写空字符串。** `tokens` 缺失时是 `—`（OrchestrationRunCard.vue:314-317）；子代理耗时缺失时是 `—`（SubagentCard.vue:144-152）。
2. **`data-empty` 与「有没有值」严格同源**：`elapsedText === '—'` / `blockedText === '—'` 才置 `true`（SubagentCard.vue:54、:59）。
3. **阻塞原因不得由前端猜**：`blockedReason()` 只在键存在时返回内容，键不存在返回 `null`（OrchestrationRunCard.vue:302-308）。
4. **耗时真值不得由前端伪造**：终态之外不显示「后端耗时」；本地秒表必须能被识别为本地（见 §4 第 2 条）。

---

## 3. 三张对照表

### 3.1 阻塞原因码 ↔ 展示键（**已裁决：payload 只回 `{code, params}`**）

- **2026-11-10 裁决（后端已按此实现）**：`blockedOn` 的值是结构体 `{ "code": "<稳定码>", "params": { …插值参数… } }`，**不是**字符串。后端**禁止**把中文原句塞进 payload —— 否则英文界面就一定看到中文，而且每加一种语言都要后端发版。
- 展示文案由**前端查表**：`blockedOn.code` → i18n 键 → 六语言文案，`params` 只用于插值。
- 后端的 `BlockedOn::describe_for_logs()` **只服务本地日志**（`tracing`），**不得**出现在任何进度帧 / RPC 返回里。
- `blockedCode` 与 `blockedOn.code` 同源（前者是给埋点/图例联动用的扁平副本），两者必须一致。

完整码表（七个码，顺序固定；后端 `BlockedCode::ALL` 与前端查表必须同步）：

| `code` | 触发条件 | 展示键建议（前端 i18n key） | `params` 键 |
|---|---|---|---|
| `dependency` | 上游成员失败/被阻塞，本成员依赖未满足，调度器不会 spawn 它 | `orchestration.blocked.dependency` | `memberId` |
| `await_approval` | 工具或写文件需要用户批准，执行暂停等批准 | `orchestration.blocked.awaitApproval` | `action` |
| `await_user_input` | 缺少必要信息，等用户补充后才能继续 | `orchestration.blocked.awaitUserInput` | `field` |
| `resource` | 等并发槽位 / 配额 / 外部资源，尚未开始执行 | `orchestration.blocked.resource` | `reason` |
| `tool_retry` | 工具失败后进入重试退避，成员仍在尝试 | `orchestration.blocked.toolRetry` | — |
| `contract_unmet` | 产物未过该节点的验收断言（见 D1 契约边），节点不能置 `Done` | `orchestration.blocked.contractUnmet` | `assertion` |
| `unknown` | 已阻塞但后端未能分类（**也是前端遇到未知识别码时的落点**） | `orchestration.blocked.unknown` | `rawCode`（仅降级时出现） |

规则（每一条都有机器判据，见 §5）：

- **未知 code 的降级必须定死**：后端以后加码、前端没跟上时，界面**不得空白、不得崩**。前端 `switch` 的 `default` 落到 `unknown` 档，并保留原始 `code`（后端把它放在 `params.rawCode`，前端也可自行保留）供诊断。后端侧对应的权威实现是 `BlockedCode::from_code` / `BlockedOn::from_wire`（未知码 → `unknown` + `params.rawCode`），由 `unknown_code_degrades_to_unknown_with_raw_code` 守住。
- **`params` 只放标识符与短参数**，不放文案：`memberId` / `action` / `field` / `reason` / `assertion` 都是稳定标识，不是句子。
- **多语言缺口不再是后端缺口**：后端只发键，缺翻译只影响前端文案表；此前「子代理与编排两个表面都展示后端原文」的写法已作废。

- 阻塞解除时后端必须显式发 `blockedOn: null`（或重发成员帧），前端不会自己超时清除。

### 3.2 五态枚举

图例已经按五态渲染（`running / ok / partial / error / blocked`，OrchestrationRunCard.vue:282-289），但**成员数据目前只有三态**（`status: 'running' | 'ok' | 'error'`，useOrchestrationRuns.ts:49）。缺口：

| 状态 | 成员级今天怎么来 | 后端新增 `state` 后的权威来源 |
|---|---|---|
| `running` | `status === 'running'` | 后端 `state` |
| `ok` | `status === 'ok'` | 后端 `state` |
| `error` | `status === 'error'` | 后端 `state` |
| `blocked` | **无成员级字段**，只有 `blockedOn` 支撑图例 | 后端 `state`（且 `blockedOn` 必须同时给） |
| `partial` | **只在 run 级存在**（`isPartial`），成员级没有 | 后端 `state`；暂不需要，别为了凑五态造一个 |

要求：`state` 与 `status` 同时存在时以 `state` 为准，`status` 保留给旧快照；两者冲突时前端按 `state` 渲染但在控制台告警（不做静默二选一）。

### 3.3 进度分母（D11 的硬约束）

`done / total` 只有在「后端声明的成员数已全部上报」时才是真进度：`memberEstimate > 0 && members.length >= memberEstimate`（OrchestrationRunCard.vue:195-199）。在此之前分母只是「此刻已报到的人」，每多一人上报比值会回退（3/3 → 3/4），所以必须给不确定态（无 `aria-valuenow`、无填充宽度、无百分比文案）。

契约要求：**`memberEstimate` 必须等于实际派发人数**。若后端自己也说不准，**整键省略**（不写 `null`）—— 这比给一个会往回退的百分比诚实，也比给一个已知偏大的「计划数」诚实。

> **2026-11-10 裁决：不可知用缺键，不用 `null`。`memberEstimate: null` 在这些帧里一次都不该出现。**
> 语义差分：缺键 = 后端**不声称**知道分母（前端停不确定态）；`null` 会被读成「后端声称分母为空」。
> 另加 `nodeTotal`（见 §2 表）：计划里的节点总数，**不是分母、不可用于进度百分比**，只做上下文展示（例如「共 6 个节点，已派发 2」）。已观测成员数由前端数帧得出，后端不补。

**实现口径（2026-11-10，后端已落代码）**：不加第二帧修正。`run_started` 的发射点挪到「派发集确定」之后，一帧、一个数字、一个时刻：

- **子代理形态**：逐个 spawn，只登记 `Ok` 的成员，首帧写登记表长度 → 「计划 3 个、启动失败 1 个」时写 **2**（不是 3）；`nodeTotal` 写计划数 **3**。
- **平铺团队 / 集群**（无依赖）：每个成员都会被无条件派发 → 写节点数（= 实际派发数），`nodeTotal` 同值。
- **有依赖的 DAG**：下游是否派发取决于上游成败，首帧时刻**说不准** → `memberEstimate` **整键省略**，只给 `nodeTotal`（计划节点数），进度条停在不确定态。
- 成员帧若抢在提交之前到达，后端不会让首帧去迁就它：成员帧先入队，`run_started` 照常先发、随后按序补发（首帧不变式）。**抢跑的成员帧也不得把 `memberEstimate` 弄丢** —— 真实子代理路径里 `member_started` 由 `tokio::spawn` 内的任务发出，几乎必然早于提交；用「先 flush 首帧」的写法会让分母永久缺键。由 `member_frame_before_commit_still_emits_run_started_first` 守住（断言首帧 `memberEstimate == 1` 且 `run_started` 仍是首帧）。

---

## 4. 谁是唯一真源（禁止两边各算一遍）

| 数据 | 唯一真源 | 前端现状 | 契约动作 |
|---|---|---|---|
| 工具调用次数 | 前端（由帧聚合） | `tools.length` | 后端**不要**再发 `tools` 数组；`toolCalls` 可选，且必须等于前端聚合数 |
| 工具行耗时 | 后端 `tool_result.elapsedMs` | 读取 | 保持 |
| 成员终态耗时 | 后端 `member_completed.elapsedMs` | 读取，但**三处在缺失时用本地时差补算**：useOrchestrationRuns.ts:378（`run_completed`）、:396（`run_failed`）、:452（`markRunLost`） | **已实现（2026-11-10）**：收口时后端给「已启动但没上报终态」的成员各补一条 `member_completed`（真实耗时 + `ok:false` + `reported:false`），再发 `run_completed` / `run_failed`。因此 `:378` / `:396` **可以删**；`:452`（`markRunLost`）**不能删**——那条路径的定义就是后端失联、一个帧都没有，没有任何「后端真值」可读 |
| 成员开始时间 | 前端（收到 `member_started` 的本地时刻，:284） | 本地时刻 | 若需要精确墙钟，后端加 `startedAtMs`；不加则前端始终是「本地观察到的开始时间」，不得展示成后端时间 |
| 成员角色名 | 后端 `roleLabel` | 缺省回退 `role` 或 `id` 前 6 位（:281） | 保持；`roleLabel` 为空串时前端会回退，后端不要发 `"unknown"` 之类占位 |
| 是否已上报 | 后端（建议 `reported`） | `status !== 'running'` 推断 | 加 `reported` 后以它为准；**不要**让前端继续推断终态 |
| 产物路径 | 后端 `artifacts` | 权威优先，正则兜底 | 保持；旧快照仍会走兜底，别删前端兜底 |

---

## 5. 判据：字段到位后，前端只接字段、不改结构

可机器验证的四条（都能在现有单测框架里断言，不需要截图）：

- **A. 结构不变**：同一份成员数据，带全部新字段与不带新字段各渲染一次，`.orch-agent`、`.orch-agent__line`、`.orch-agent__metrics[data-cols="3"]`、`[data-testid="agent-blocked"]` 的存在性与层级一致；只允许文本、`data-*` 值、行高变量变化。
- **B. 降级不变**：不带 `tokens` / `blockedOn` 时仍渲染 `—` 且 `data-empty="true"`（已有用例：SubagentCard.test.ts「后端字段降级」两条；OrchestrationRunCard.test.ts 的 D9 阻塞行两条）。
- **C. 不编造**：无 `tokens` 时文本严格等于 `—`（不是 `0`）；无 `blockedOn` 时 `[data-testid="agent-blocked"]` 不存在，行高为 48。
- **D. 分母诚实**：`memberEstimate` 与实际人数一致时 `data-progress="determinate"` 且有 `aria-valuenow`；不一致时必须是 `indeterminate` 且**没有** `aria-valuenow`（OrchestrationRunCard.test.ts 的 D11 两条已覆盖两个方向）。

满足 A–D 即视为「前端只需接字段」：新增字段一律可选（`?`），读取点集中在 `MemberExtras`（OrchestrationRunCard.vue:294-317）与 `SubagentCard` 的两个 computed（:144、:155），不新增 DOM 节点。 <!-- 边界：仅 MemberExtras 与 SubagentCard 两个组件，不含其他编排面板 -->

---

## 6. 明确不做（避免两边重复实现）

1. 后端不做前端展示层的派生：不拼 `tools` 数组、不算百分比、不做「已上报」以外的推断。
2. 前端不做后端该给的真值：不估算 token、不猜阻塞原因、不在终态伪造耗时（后端已补齐，删除补算的执行单见 §8 C1/C2，`markRunLost` 除外）。
3. 不新增第二套状态词：`chat.tool.running/done/failed` 复用为成员状态文案（OrchestrationRunCard.vue:245-250），阻塞与部分完成只在图例里出现。
4. 本轮不动 Rust、不动 `useOrchestrationRuns.ts` 的聚合分支；W-5 / W-6 待 RPC 诚实性扫查收口后另开。

---

## 7. 后端裁决回执（2026-11-10，已落代码）

1. **字段名采用原文**：`blockedOn`（对象 `{code, params}`）、`blockedCode`（扁平码副本）、`state`、`tokens`、`reported` 均按本契约拼写实现，不改名。出现帧见 §2。前端读的是 **camelCase 编排帧**；子代理 payload 的 snake_case 表面（`blocked_on` / `elapsed_ms`）**尚未接**，见第 3 条。
2. `tokens` 的计数口径：**仅本成员 LLM 调用累计**（含工具输出回喂带来的输入 token；不含缓存命中拆分）。取不到就不发这一键，前端显示 `—`。
3. **子代理 snake_case 表面未接（登记，不催）**：目前只有**编排进度帧**（camelCase）通了；子代理回报 payload 的 `blocked_on` / `elapsed_ms` **尚未接**，两边的字段通路不是同时打通的。已登记进 `docs/audit/2026-11-09-known-defects-backlog.md`，不要按「两边都通了」写验收。
4. `elapsedMs` 与 `elapsed_ms` 按「**并存**」实现，不为了统一而改其中一边（§0）。
5. `memberEstimate`：**不加第二帧**。`run_started` 的发射点已挪到派发集确定之后；平铺形态 = 实际派发人数（只登记 spawn 成功的成员），有依赖形态 = **整键省略**（不写 `null`）；两种形态都带 `nodeTotal`（计划节点数，仅上下文、不是分母）。
6. `blockedOn` 解除时后端显式发 `null` 或重发成员帧，前端不自己超时清除（§3.1）。
7. `sinceMs` 暂不加：没有它前端不显示阻塞时长，只显示原因。

---

## 8. 待执行改动单（2026-11-10 · 构建期冻结，放行后照单执行）

> **状态：只写不做。** 打包线正在出内测包，且当天已因「构建过程中源码被别的线改动」作废过一轮产物。
> **放行信号**：用户明说「内测包已出、构建已结束」。在此之前本单任何一条都不得落到代码里。
> **执行前动作**：`git status` 确认打包线已收工（`webui/dist`、`gui`、`pyengine` 无构建中间态），再开工。
> **越界禁令**：C0–C6 只接字段与查表；**不新增/删除 DOM 节点、不改 class 层级、不拆组件**（§5 判据 A）。C7 例外且仅两处：`ModeBadge` 的别名行（C7-h）与 `OrchestrationRunCard` 的派发行（C7-k），各自一条独立 `role="status"`，不挪既有层级、不复用错误行。不碰 `markRunLost`（C3）；不 commit。
> **顺序**：C1→C6 逐条「先红后绿」——每条先落用例、看它红、再改实现、再跑绿。C0 是前置；C7 排在最后（依赖后端两处 `notice` 合入：`mode.switch`/`mode.changed` 与 `run_started`）。
> **本批的共同前提（2026-11-10 用户裁定）**：C0–C7 依赖的后端改动（`BlockedCode` / 收口补 `member_completed` / `alias_notice` / `notice`）**全部不在主树**，我读的是 worktree 与文档。所以「单子写好了」≠「能用了」——整批的联调与验收都要等后端合入之后再开，不拿清单当交付。

### 8.0 改动总览

| 编号 | 文件:行（当前主树实测） | 动作 | 配套用例 |
|---|---|---|---|
| C0 | `webui/src/utils/orchestrationBlocked.ts`（新建） | 七码表 + 归一化 + 插值填充 | 新增 `orchestrationBlocked.test.ts` |
| C1 | `useOrchestrationRuns.ts:378` | **删整行**（`run_completed` 的本地补算） | `useOrchestrationRuns.test.ts:221` 翻向 |
| C2 | `useOrchestrationRuns.ts:396` | **删整行**（`run_failed` 的本地补算） | `useOrchestrationRuns.test.ts` 的 `run_failed` 用例加断言 |
| C3 | `useOrchestrationRuns.ts:442-457` | **一字不改**，只加锁 | `useOrchestrationRuns.test.ts:240` 加断言 |
| C4 | `OrchestrationRunCard.vue:239-243/399/534-536` | 缺值 → `—` + `data-empty` | `OrchestrationRunCard.test.ts` 新增两条 |
| C5 | `OrchestrationRunCard.vue:294-312` + 六语言 | 阻塞原因改查表 | `OrchestrationRunCard.test.ts:405` 夹具改结构体 + 新增两条 |
| C6 | `SubagentCard.vue:154-157/59-63` | `blocked_on` 按结构体查表 | `SubagentCard.test.ts:94` 夹具改结构体 + 新增未知码 |
| C7 | `stores/activeMode.ts` + `useActiveMode.ts` + `ModeBadge.vue` + `useOrchestrationRuns.ts` + `OrchestrationRunCard.vue` + `utils/modeNotice.ts`（新建）+ 六语言 | 两套提示、两个 carrier：别名类 → `mode.switch` 回包 / `mode.changed` 事件（渲染位 `ModeBadge` 独立 `role="status"` 行）；派发决策类（`cost_gate` / `omni-transcend`）→ **`run_started.notice`**（渲染位 `OrchestrationRunCard` 头部一行） | 新建 `utils/modeNotice.test.ts` / `useActiveMode.notice.test.ts` / `ModeBadge.notice.test.ts`；派发侧并入既有 `useOrchestrationRuns.test.ts` / `OrchestrationRunCard.test.ts` |

---

### C0 七码表（唯一真源，两个组件共用）

**新建** `webui/src/utils/orchestrationBlocked.ts`：

```ts
/** 与后端 `BlockedCode::ALL` 同序同集合（契约 §3.1）。顺序即契约，不许重排。 */
export const BLOCKED_CODES = [
  'dependency',
  'await_approval',
  'await_user_input',
  'resource',
  'tool_retry',
  'contract_unmet',
  'unknown',
] as const
export type BlockedCode = (typeof BLOCKED_CODES)[number]

/** code → i18n 键后缀（纯 ASCII，不含翻译）。 */
export const BLOCKED_DISPLAY_KEY: Record<BlockedCode, string> = {
  dependency: 'dependency',
  await_approval: 'awaitApproval',
  await_user_input: 'awaitUserInput',
  resource: 'resource',
  tool_retry: 'toolRetry',
  contract_unmet: 'contractUnmet',
  unknown: 'unknown',
}

/** 每个码唯一一个插值参数（契约 §3.1 的 `params` 列）；`''` = 无插值。 */
export const BLOCKED_PARAM_KEY: Record<BlockedCode, string> = {
  dependency: 'memberId',
  await_approval: 'action',
  await_user_input: 'field',
  resource: 'reason',
  tool_retry: '',
  contract_unmet: 'assertion',
  unknown: 'rawCode',
}

/** 缺键补 '—'：否则 i18n 会把 `{memberId}` 原样吐到界面上。 */
export function fillParams(code: BlockedCode, params: Record<string, unknown> = {}): Record<string, string> {
  const key = BLOCKED_PARAM_KEY[code]
  if (!key) return {}
  const raw = params[key]
  const value = typeof raw === 'string' && raw.trim() ? raw.trim() : typeof raw === 'number' ? String(raw) : '—'
  return { [key]: value }
}
```

**归一化函数**（`resolveBlockedOn(raw: unknown)`，两个表面共用；入参是 `blockedOn` / `blocked_on` 的原始值）：

| 收到 | 返回 | 渲染 |
|---|---|---|
| 键不存在 | `null` | 不渲染阻塞行，行高 48px |
| `null` | `null` | 同上（§3.1：`null` = 后端显式解除） |
| `{ code: <七码之一>, params }` | `{ code, params }` | 查表 + `params` 插值 |
| `{ code: <未知识别码> }` | `{ code: 'unknown', params, rawCode: <原码> }` | `unknown` 文案 + 原码；原码同时进 `data-raw-code` |
| `{}` / `{ code: '' }` | `{ code: 'unknown', params: {}, rawCode: '' }` | `—`（不编造原因、不显示空括号） |
| 字符串（旧帧） | `{ code: 'unknown', params: {}, rawCode: <该串> }` | `unknown` 文案 + 原串 |

两条硬规则（都要写进函数注释，因为它们是被用户点名的判据）：

1. **未知码不得渲染成空白**：`switch` / 查表必须带 `default` → `unknown` 档，并把原始 `code` 保留到 `params.rawCode`（后端已给则不覆盖）供诊断。
2. **`params` 只做插值**：查表前把会用到的键补成 `'—'`（`typeof v === 'string' && v.trim() ? v.trim() : '—'`），否则 `{memberId}` 会字面外露。

**配对用例**（新建 `webui/src/utils/orchestrationBlocked.test.ts`）：
- 七码逐一 → 返回同码，`BLOCKED_CODES.length === 7` 且顺序与契约表一致（顺序即契约）。
- `{ code: 'future_code', params: { x: 1 } }` → `code === 'unknown'`、`params.rawCode === 'future_code'`、原 `params` 不丢。
- `'等待批准'`（旧字符串帧）→ `unknown` + `rawCode === '等待批准'`。
- `{}` → `unknown` + `rawCode === ''`；`null` / 无键 → `null`。
- `BLOCKED_DISPLAY_KEY` / `BLOCKED_PARAM_KEY` 的 key 集合与 `BLOCKED_CODES` 完全一致（漏一个码就红）。
- `fillParams('dependency', {})` → `{ memberId: '—' }`（缺键不许把 `{memberId}` 原样吐出去）；`tool_retry` → `{}`。

---

### C1 `useOrchestrationRuns.ts:378` —— 删掉 `run_completed` 的本地补算

**现状（实测）**——`run_completed` 分支的成员归约里：

```ts
        return {
          ...m,
          summary,
          status: m.status === 'running' ? status : m.status,
          elapsedMs: m.elapsedMs ?? Math.max(0, Date.now() - m.startedAtMs),   // ← :378 整行删
          tools: m.tools.map(t =>
```

**改成**：**整行删除**（`...m` 已携带 `elapsedMs`）。留成 `elapsedMs: m.elapsedMs` 会让人误以为这里还有逻辑；删干净，diff 里就没有藏身处。

**依据**：后端在发 `run_completed` / `run_failed` 之前，已给「已登记但没发终态」的成员逐个补 `member_completed`（真实耗时 + `ok:false` + `reported:false`），所以这里到手的 `m.elapsedMs` 要么是真值、要么是「真的没有」（§4 第 3 行）。

**同一条禁令**：相邻行（`status` 映射、`tools` 收口）**不许顺手改**——本条只删那一行。

**配对用例** —— `useOrchestrationRuns.test.ts:209-222`，把 `:221` 翻向，并改标题与注释（现在断的正是「不许编造」）：

```ts
  // 后端会在 run_completed 之前给未上报的成员补 member_completed；所以这里
  // elapsedMs 为空 = 真的没有真值，前端必须留空，不许拿本地时差补一个看起来像回执的数。
  it('run_completed 收口状态但不编造耗时（耗时由后端的 member_completed 提供）', () => {
    ...
    expect(run.members[0].elapsedMs).toBeNull()
  })
```

先落用例 → `elapsedMs` 仍是数字 → 红；再删 :378 → 绿。

---

### C2 `useOrchestrationRuns.ts:396` —— 删掉 `run_failed` 的本地补算

**现状**：`run_failed` 分支里 `elapsedMs: m.elapsedMs ?? Math.max(0, Date.now() - m.startedAtMs),`（:396），**整行删除**；`status` 判失败与 `tools` 收口（:395、:397）保持原样。

**配对用例** —— `useOrchestrationRuns.test.ts:224-238` 的 `run_failed` 用例末尾补两条：

```ts
    // m1 有真实 member_completed → 保留后端耗时；m2 没上报 → 留空，不补算
    expect(run.members[0].elapsedMs).toBe(100)
    expect(run.members[1].elapsedMs).toBeNull()
```

---

### C3 `useOrchestrationRuns.ts:452` —— 保留，并把它钉住

`:442-457` 的 `markRunLost` **一个字都不改**。理由已写进 §4：这条路径的定义就是「后端一个帧都没有、连对账都查不到记录」，没有真值可读时用本地观测时差是诚实的。

**配对用例** —— `useOrchestrationRuns.test.ts:240-257` 的 `markRunLost` 用例里加一条**加锁断言**（防后人把它当死代码一起清理）：

```ts
    // 这条路径没有任何后端帧，本地补算是唯一可读的耗时 —— 删它才是撒谎
    expect(run.members[0].elapsedMs).not.toBeNull()
```

---

### C4 渲染层：缺值渲染 `—` + `data-empty`，不许再猜一个数

**问题（实测）**：`memberElapsed(ms, startedAt)`（`OrchestrationRunCard.vue:239-243`）在 `ms === null` 时会退回「本地秒表」。C1/C2 删掉回退后，**已终态但没上报耗时**的成员会落进这个分支，被渲染成一个还在涨的数字——正是用户禁止的「猜一个数」。

**改成**（函数签名改为接整个成员，语义分三支）：

```ts
/** 只有「正在运行」才允许本地秒表；终态没有真值就写 —。 */
function memberElapsed(m: OrchestrationMember): string {
  if (m.elapsedMs !== null) return `${(m.elapsedMs / 1000).toFixed(1)}s`
  if (m.status === 'running') {
    const live = Math.max(0, Math.round((props.now - m.startedAtMs) / 1000))
    return `${live}s`
  }
  return '—'
}
```

调用点同步（只改实参，不改结构）：
- `:399` 详情面板 → `{{ memberElapsed(selectedMember) }}`
- `:535` 指标格 → `{{ memberElapsed(m) }}`
- `:534` 指标格补一个属性（`data-*` 属于 §5 判据 A 允许的变更）：`:data-empty="memberElapsed(m) === '—'"`

**配对用例** —— `OrchestrationRunCard.test.ts`（`D9/D10/D11/D12` 组内新增两条，复用 `plainMember` / `liveRun`）：

```ts
  it('D4 耗时缺真值：终态没有 elapsedMs → 「—」+ data-empty，不是任何数字', () => {
    const m = plainMember('coder', 'ok')      // member() 给的是 120_000，这里显式抹掉
    m.elapsedMs = null
    const { app, el } = mount(liveRun({ members: [m], memberEstimate: 1 }))
    const cell = el.querySelector('[data-metric="elapsed"]')!
    expect(cell.textContent!.trim()).toBe('—')
    expect(cell.getAttribute('data-empty')).toBe('true')
    expect(cell.textContent).not.toMatch(/\d/)   // 关键：一个数字都不许出现
    app.unmount()
  })

  it('D4 运行中的本地秒表仍然保留（它是本地观测，不是伪造回执）', () => {
    const m = plainMember('coder', 'running')  // elapsedMs = null
    const { app, el } = mount(liveRun({ members: [m], memberEstimate: 1 }))
    const cell = el.querySelector('[data-metric="elapsed"]')!
    expect(cell.textContent).toMatch(/\d+s/)
    expect(cell.getAttribute('data-empty')).toBe('false')
    app.unmount()
  })
```

> 第二条不是凑数：它把「本地秒表合法 / 终态补算非法」这条界线钉进测试，否则下次有人为了省事会在终态也保留秒表。

---

### C5 阻塞原因：从「读一句话」改为「查七码表」

**现状（实测）**：`blockedReason(m)`（`OrchestrationRunCard.vue:302-308`）按字符串读 `blockedOn`，`:294-297` 的 `MemberExtras` 也把它定义成 `string | null`。§3.1 已裁决为结构体，这两处必须换形状。

**改成**（同一文件，只动这三段；`:311` 的 `rowHeight` 与模板 `:540`/`:545` 的判定方式不变）：

```ts
interface MemberExtras {
  blockedOn?: { code?: unknown; params?: Record<string, unknown> } | string | null
  tokens?: number | null
}

/** null = 不渲染阻塞行（键不存在 / 显式 null）；'—' = 阻塞了但没给可识别原因。 */
function blockedResolution(m: OrchestrationMember) {
  const extra = extrasOf(m)
  if (!('blockedOn' in extra)) return null
  return resolveBlockedOn(extra.blockedOn)   // C0 的归一化函数；null 原样返回
}

function blockedReason(m: OrchestrationMember): string | null {
  const r = blockedResolution(m)
  if (r === null) return null
  if (!r.rawCode) return '—'                  // {} / {code:''} → 不编造原因
  const key = `chat.orchestration.blocked.${BLOCKED_DISPLAY_KEY[r.code]}`
  return t(key, fillParams(r.code, r.params))
}

/** 未知码的原码留在 DOM 上供诊断（模板里用 :data-raw-code）。 */
function blockedRawCode(m: OrchestrationMember): string {
  const r = blockedResolution(m)
  return r && r.code === 'unknown' ? r.rawCode : ''
}
```

- 归一化规则表见 C0（含「键不存在 / `null` → 不渲染」与「`{}` → `—`」两种情况，二者行高不同：48 / 72）。
- `:540` 的 `v-if="blockedReason(m) !== null"` 与 `:311` 的 `rowHeight` 保持字面不变。
- `[data-testid="agent-blocked"]`（`:539-546`）**不新增结点**，只加属性：`:data-raw-code="blockedRawCode(m) || null"`。

**i18n（六语言各自查表，`append-only`）** —— 加在 `chat.orchestration` 下（`zh-Hans.json:6742` 那个对象内），新增一个 `blocked` 子对象，键名纯 ASCII：

| 键 | en | zh-Hans | ja | fr | es | de |
|---|---|---|---|---|---|---|
| `dependency` | Waiting on upstream member {memberId} | 依赖未满足（{memberId}） | 上流メンバー待ち（{memberId}） | En attente du membre amont {memberId} | Esperando al miembro anterior {memberId} | Warte auf vorgelagertes Mitglied {memberId} |
| `awaitApproval` | Waiting for approval: {action} | 等待批准：{action} | 承認待ち：{action} | En attente d'approbation : {action} | Esperando aprobación: {action} | Warte auf Freigabe: {action} |
| `awaitUserInput` | Waiting for your input: {field} | 等待补充：{field} | 入力待ち：{field} | En attente de votre saisie : {field} | Esperando tu entrada: {field} | Warte auf deine Eingabe: {field} |
| `resource` | Waiting for resources: {reason} | 等待资源：{reason} | リソース待ち：{reason} | En attente de ressources : {reason} | Esperando recursos: {reason} | Warte auf Ressourcen: {reason} |
| `toolRetry` | Retrying tool | 工具重试中 | ツールを再試行中 | Nouvelle tentative de l'outil | Reintentando la herramienta | Tool wird erneut versucht |
| `contractUnmet` | Deliverable failed acceptance: {assertion} | 产物未过验收：{assertion} | 成果物が受け入れ基準を満たしていません：{assertion} | Livrable non conforme : {assertion} | Entregable sin aceptación: {assertion} | Artefakt nicht abgenommen: {assertion} |
| `unknown` | Blocked (unclassified code: {rawCode}) | 阻塞原因未分类（{rawCode}） | 未分類のブロック理由（{rawCode}） | Blocage non classé ({rawCode}) | Bloqueo sin clasificar ({rawCode}) | Unklassifizierter Blockierungsgrund ({rawCode}) |

- `contract_unmet` 是本期新加码，**不许漏**；`unknown` 档必须存在（降级落点）。
- 六份语言文件键集必须完全一致——`i18n.test.ts:293` 的 `catalog parity` 会直接判红，不用另写用例；`zh-Hans` 不得等于英文原文（`:304` 那条同样守着）。
- 契约里的展示键 `orchestration.blocked.dependency` 在仓库内的真实路径是 `chat.orchestration.blocked.dependency`（`chat` 是顶层命名空间，`orchestration` 实测挂在 `zh-Hans.json:6742`）。键名本身仍纯 ASCII、不含中文句子。

**配对用例**：
- `OrchestrationRunCard.test.ts:405-419` 的夹具 `:407` 由字符串改为结构体，断言改为查表结果：

```ts
    Object.assign(blocked, { blockedOn: { code: 'await_approval', params: { action: 'write_file' } } })
    ...
    expect(rows[0].querySelector('[data-testid="agent-blocked"]')?.textContent)
      .toContain(i18n.global.t('chat.orchestration.blocked.awaitApproval', { action: 'write_file' }))
```

- 同组新增两条：

```ts
  it('D3 未知码降级：落到 unknown 档并保留原始码，不渲染空白', () => {
    const m = plainMember('coder')
    Object.assign(m, { blockedOn: { code: 'future_code', params: { x: 1 } } })
    const { app, el } = mount(liveRun({ members: [m], memberEstimate: 1 }))
    const row = el.querySelector('[data-testid="agent-blocked"]')!
    expect(row.textContent).toContain('future_code')
    expect(row.getAttribute('data-raw-code')).toBe('future_code')
    expect(row.textContent!.trim().length).toBeGreaterThan(0)
    expect(el.querySelector('[data-testid="orchestration-agent"]')!.getAttribute('data-row-h')).toBe('72')
    app.unmount()
  })

  it('D3 键在但值为空对象 → 72px + 「—」；显式 null = 已解除 → 无阻塞行、48px', () => {
    const empty = plainMember('a'); Object.assign(empty, { blockedOn: {} })
    const released = plainMember('b'); Object.assign(released, { blockedOn: null })
    const { app, el } = mount(liveRun({ members: [empty, released], memberEstimate: 2 }))
    const rows = Array.from(el.querySelectorAll('[data-testid="orchestration-agent"]'))
    expect(rows[0].getAttribute('data-row-h')).toBe('72')
    expect(rows[0].querySelector('[data-testid="agent-blocked"]')!.textContent).toContain('—')
    expect(rows[1].getAttribute('data-row-h')).toBe('48')
    expect(rows[1].querySelector('[data-testid="agent-blocked"]')).toBeNull()
    app.unmount()
  })
```

---

### C6 `SubagentCard.vue:154-157` —— 同一张表，第二个表面

**现状**：`blockedText` 按字符串读 `blocked_on ?? blockedOn`，非空即原样展示。结构体化后会渲染成 `[object Object]`。

**改成**（只动这一个 computed，模板 `:59-63` 结构不动）：

```ts
const blockedText = computed(() => {
  const r = resolveBlockedOn(payload.value?.blocked_on ?? payload.value?.blockedOn)
  if (r === null) return '—'
  if (!r.rawCode) return '—'
  return t(`chat.orchestration.blocked.${BLOCKED_DISPLAY_KEY[r.code]}`, fillParams(r.code, r.params))
})
```

`data-empty="blockedText === '—'"`（`:59`）保持原样——它本来就和「有没有值」同源（§2 硬性口径 2）。

> **诚实边界**：§7 第 3 条记录「子代理 snake_case 表面后端尚未接」。本条只改**已收到值时的读法**，不承诺后端已发；后端仍未发时界面继续是 `—`（`:80` 那条用例守着）。

**配对用例** —— `SubagentCard.test.ts:94-106`（注意该用例把 locale 设为 `en`）：
- 夹具 `:99` 改为 `blocked_on: { code: 'await_approval', params: { action: 'write_file' } }`；
- 断言 `:105` 改为 `.toContain('Waiting for approval: write_file')`；
- 新增一条未知码：`blocked_on: { code: 'future_code' }` → 文案含 `future_code`、`data-empty === 'false'`、不为空串。

---

### C7 提示通道（别名类 + 派发决策类；别名来源：`2026-11-10-swarm-alias-and-deep-parallel-lower-bound.md` §2.2，另一条线交付，非本线自拟）

> **并单前先核对的事实**（我读的是实现，不是转述）：
> - 后端改动**不在主树**：`grep alias_notice|ModeAliasNotice|alias_deprecated` 在主树 `core/src` **0 命中**；在 worktree `Marguerite-wt-supervisor` 命中 6 个文件。所以 C7 与 C1–C6 同属「等后端合入 + 放行」的清单，**现在无法联调**。
> - 回包形状（worktree `core/src/gateway/mode.rs:293-302`）：`mode.switch` **顶层**追加 `notice { code, input, kind, message }`；规范名（如 `plan`）**不带**该键（同文件用例 `mode_switch_returns_alias_notice` 用反例守住，防「一律加提示」）。
> - 事件通道（worktree `core/src/events/envelope.rs:387-408`）：`mode.changed` 的 payload 里挂同一份 `notice`。`webui` 已订阅该事件（`useActiveMode.ts:181-190`），无需新造通道。
> - `normalizeModePayload`（`stores/activeMode.ts:138`）是 `{ ...record, kind, mode: kind }`，`notice` 会被原样保留 → **不需要改归一化**（原单 #4 的判断正确，我复核过）。

#### C7.1 裁定一：渲染位不是 `ModeMatrix`

原单 #6 把提示放在 `ModeMatrix.vue:101`。**不采用**，理由是实测的：

- `ModeMatrix` 全仓只出现在一处：`ChatComposerPresets.vue:134`，而它外层是 `v-if="open"` 的弹层（`ChatComposerPresets.vue:122-128`），并且 `@picked="close"` —— **点选即关**。`mode.switch` 是异步回包，`notice` 到达时 `ModeMatrix` 已经卸载，渲染位等于不存在。
- 更不能塞进现有错误位：`ModeBadge.vue:181` 那段是 `mode-badge--error` + `role="alert"` + `chrome.modeSwitchFailed` 前缀。**别名说明不是错误**，塞进去会让屏幕阅读器把「这条告诉你 swarm 落到 bloom」读成「切换失败」。
- 裁定：**唯一可见位 = `ModeBadge`**（`App.vue:297` 与 `:404` 顶栏挂载，常驻），新增一条**独立的** `role="status"` 行，与错误行并列、互不复用、不共用配色。原单 #6（`ModeMatrix` 渲染）与 `ModeMatrix.notice.test.ts` 从清单里删除。

「关掉 thinking 也看得见」在这里成立：`notice` 走 store → 顶栏，完全不经过 `thinkingVisible`（`ChatView.vue:592` 的 `v-if="thinkingVisible && answerRevealOpen"` 只盖住 thinking 块）。

#### C7.2 裁定二：成本闸那条**不走同一通道**，别让两套提示长得像一套

用户口径是「成本闸拦下降级也走这个 `notice` 通道」。**实测不是**：worktree `core/src/orchestration/mod.rs:2065-2076` 用的是

```rust
self.emit_thinking(&format!(
    "> 蜂群成本闸未通过（{reason}）：角色 {} 个、估算成员 {} 个 → 退双领队并行。",
    gate.roles, gate.estimated_members
));
```

——纯文本进 thinking 流，不是 `{code, params}` 结构。两条通道差别如下：

| | 别名提示（已实现） | 成本闸提示（当前实现） |
|---|---|---|
| 通道 | `mode.switch` 回包 + `mode.changed` 事件 | `emit_thinking`（thinking 流） |
| 结构 | `{code, input, kind, message}` | 中文句子 + 理由码 + 两个数字，无结构 |
| 关掉 thinking | 可见 | **不可见** |
| 前端能否补救 | 不涉及 | **不能**：数据根本没到 store，渲染位再对也拿不到 |

所以「关掉 thinking 也看得见」这条要求，**前端单独做不到**，必须后端把成本闸也换成 `notice`。**2026-11-10 用户已裁决并按此定死**（不是我提的建议了）。**同一日后端确认了 carrier 与两个码的最终形状**：

```json
{ "code": "cost_gate", "input": "bloom", "kind": "bloom",
  "message": "…非 webui 客户端兜底…",
  "params": { "reason": "roles_below_threshold", "roles": 2, "members": 14, "estimate": null } }
{ "code": "swarm_cost", "input": "omni_transcend", "kind": "omni_transcend",
  "message": "…非 webui 客户端兜底…",
  "params": { "members": 14, "estimate": null } }
```

| code | params | 说明 |
|---|---|---|
| `cost_gate` | `{ reason: "roles_below_threshold" \| "cost_above_cap", roles: int, members: int, estimate: null }` | 成本闸拦下降级；`reason` 只有两个值 |
| `swarm_cost` | `{ members: int, estimate: null }` | 派发前播报成员数；**没有 `roles`**，不得硬塞角色数 |

**`estimate` 恒为 `null` 是设计决定，不是待办**：系统没有「按成员数估美元」的模型，后端宁可空着也不编一个数。因此前端文案必须按此写：

- `estimate` 为空时**只显示成员数、不显示钱**；不写「约 $0.00」，也不降级成「成本未知」那种像出错的措辞。
- 句式：`cost_gate` 用「这次会开 {members} 个成员（角色 {roles} 个）」；`swarm_cost` 只有成员数，「这次会开 {members} 个成员」。
- **中文文案里不许出现美元符号或金额**；即使将来 `estimate` 变成数字，也由前端决定是否/如何格式化，后端只给数（用例按「不变文案」锁，见下）。
- `reason` 只做两个值的映射（角色不足 / 超出预算上限）；遇到没见过的 `reason` 走通用降级（成员数 + 「细节见运行记录」），**不把原始码给用户看**。

`params` 里只放 ASCII 数据（`reason` 是原因码不是句子），文案由前端查表插值 —— 与 C0 的七码表同一套做法，一套外观接两种提示，不做第二套。

**carrier 已定（2026-11-10 用户裁决，不是猜的）：挂在 `run_started` 帧的 `notice` 字段上。** 我原先提的「carrier 未定」作废，分工如下：

| 提示类型 | carrier | 前端读取点 |
|---|---|---|
| 别名类（你确实切换了档位） | `mode.switch` 回包 + `mode.changed` 事件 | `useActiveMode.ts` → `stores/activeMode.ts` |
| 派发决策类（`cost_gate`、`omni-transcend` 的成员数与成本） | **`run_started.notice`** | `useOrchestrationRuns.ts` 的 `run_started` 分支 |

三条理由（验收时可直接拿去对，也是我认它的原因）：

1. **提示挂在它解释的那个决定的载体上**：成本闸决定的正是「这次开几个人」，而 `run_started` 本来就宣布这件事，且已带 `memberEstimate`；理由与结果分在两条帧上，等着漂移。
2. **它必然存在**：闸拦下是退双领队、不是不跑，所以每次都有 `run_started`，没有空档。
3. **不新造事件名**：前端已在消费该帧，不必为一句提示新增订阅与生命周期。

**因此不新造 `session.event.notice` 之类的东西**；`omni-transcend` 与 `cost_gate` 同形，只换 `code`。

**`cost_gate` / `swarm_cost` 的键已按后端确认的形状加入六语言**（2026-11-10 后端确认 carrier 与两码后，用户放开）：

```
chat.orchestration.notice.cost_gate              → 「这次会开 {members} 个成员（角色 {roles} 个）。细节见运行记录。」（通用句）
chat.orchestration.notice.swarm_cost             → 「这次会开 {members} 个成员。」
chat.orchestration.notice.reason.cost_gate.roles_below_threshold → 「角色数不足，先按双领队并行。」
chat.orchestration.notice.reason.cost_gate.cost_above_cap       → 「超出预算上限，先按双领队并行。」
```

`reason` 细分键挂 `reason.<code>.<reason>` 而非 `code.reason.*`：后者会让 `cost_gate` 同时是字符串和对象，JSON 放不下同一键。`noticeText` 的查表顺序是「细分键 → code 主键 → 后端 `message` → code」，所以未知 `reason` 自动落到 code 主键那句通用句（含成员数），**不会把 `roles_below_threshold` 这种原始码拼给用户**。

**即便如此，我仍然不会去解析 thinking 里的中文句子** —— 那是把自然语言当协议：改个措辞、加个括号、换个语言就崩，而且崩的时候不报错，只是数字静默消失。这条是**长期规矩**（用户 2026-11-10 明确：哪怕临时也不许），已记入 §8.8 第 6 条。

同理，`omni-transcend` 派发前「播报成员数与估算成本」这条要求，我在主树和 supervisor worktree **都没找到实现** —— 用户 2026-11-10 确认：那是他刚提给后端的，我搜不到是对的。落地后与 `cost_gate` **同形**（`params` 多 `members` / `estimate`），走同一个渲染位与同一个纯函数；若最终形状不同，用户会告知差别，我不预先造第二套外观。

#### C7.3 逐条改动（文件:行 → 改成什么 → 配哪条用例）

| # | 文件:行（实测） | 改成什么 | 配的用例 |
|---|---|---|---|
| C7-a | `stores/activeMode.ts:23-29`（`ModePayload`） | `ModePayload` 加 `notice?: AppNotice`。**`AppNotice` 不在这里另定义**：从 `@/utils/modeNotice`（C7-g0）`import type` 进来，让别名类与派发决策类共用同一个结构体——`{ code: string; message?: string; input?: string; kind?: string; params?: Record<string, unknown> }`（`input`/`kind` 可缺，因为 `cost_gate` 这类派发提示不一定有「输入别名」） | 类型层，无独立用例 |
| C7-b | `stores/activeMode.ts:173`（`switchError` 定义后） | `const switchNotice = ref<AppNotice \| null>(null)`；并在 `:177-183` 的返回对象里导出（与 `switchError` 并列，理由同注释：顶栏徽标在别的 chunk 里，必须读 store 不能读模块 ref） | 由 C7-e 覆盖 |
| C7-c | `useActiveMode.ts:96`（`switchError` computed 后） | `export const switchNotice = computed(() => activeModeStoreOrNull()?.switchNotice ?? null)` | `useActiveMode.notice.test.ts` |
| C7-d | `useActiveMode.ts:181-190`（`mode.changed` 订阅） | 事件分支同样落 notice：`const notice = (frame as { payload?: { notice?: AppNotice } })?.payload?.notice; if (notice) store.switchNotice = notice` —— **不加这一行，事件路径的提示照样丢**，原单只接了回包路径 | 同文件用例：构造 `session.event.mode.changed` 帧带 `notice`，断言 store 有值 |
| C7-e | `useActiveMode.ts:247`、`:274`（进入处）与 `:249-262`、`:276-291`（成功分支） | 进入时 `store.switchNotice = null`（与 `switchError = null` 并列）；成功时 `store.switchNotice = (r as ModePayload)?.notice ?? null` | 两条入口各一条用例 |
| C7-f | `useActiveMode.ts:294-299`（返回对象） | 追加 `switchNotice` | 同上 |
| C7-g0 | **新建** `utils/modeNotice.ts` | `export interface AppNotice { code: string; message?: string; input?: string; kind?: string; params?: Record<string, unknown> }`<br>`export function noticeText(n: AppNotice \| null \| undefined, tr: (key: string, params?: Record<string, unknown>) => string, has: (key: string) => boolean, keyPrefix: string): string` —— 纯函数，不碰 store、不碰组件：`if (!n?.code) return ''` → `has(keyPrefix + n.code)` 为真则 `tr(keyPrefix + n.code, n.params)` → 结果为空再落 `n.message \|\| n.code`。**前缀必须由调用方给**（别名类 `'mode.aliasNotice.'`、派发类 `'chat.orchestration.notice.'`）：若写死一处前缀，另一个 carrier 就只能再抄一份函数，正是要避免的「三处各写一遍外观和降级规则」。`AppNotice` 也只在这里定义，`stores/activeMode.ts`（C7-a）与 `useOrchestrationRuns.ts`（C7-j）都 `import type` 它，不造两个长得像的结构体 | 新建 `utils/modeNotice.test.ts` |
| C7-g | `ModeBadge.vue:35`（解构）与 `:80`（`failed` 后） | 解构加 `switchNotice`；`import { noticeText as renderNotice } from '@/utils/modeNotice'`；新增 `const aliasNotice = computed(() => renderNotice(switchNotice.value, t, te, 'mode.aliasNotice.'))`、`const noticed = computed(() => Boolean(aliasNotice.value))`（函数名与 ref 名刻意不同，避免组件里 `noticeText` 自指） | `ModeBadge.notice.test.ts` |
| C7-h | `ModeBadge.vue:185`（错误行之后、菜单之前） | `<p v-if="noticed" class="mode-badge__notice" role="status"><Icon name="info" :size="12" aria-hidden="true" /><span>{{ aliasNotice }}</span></p>` | 同上（断言 `role="status"`、不出现 `mode-badge--error`） |
| C7-i | `locales/{zh-Hans,en,ja,de,fr,es}.json` 的 `mode` 命名空间（实测已存在，内有 `userMode`/`userModeHint`/`intensityCollapsed`） | 新增 `mode.aliasNotice.alias_deprecated`，zh-Hans 用后端同一句话：「别名 swarm 指向 bloom：Bloom 下复杂扇出任务才会走蜂群，其余走双领队。需要保证蜂群请用 omni-transcend。」；其余五语对应翻译 | 由 C7-h 覆盖；六份键集一致性由 `i18n.test.ts` 的 parity 用例守 |
| C7-j | `useOrchestrationRuns.ts:238-272`（`run_started` 的新建与重放两个分支）+ `OrchestrationRun` 接口 | 新建分支加 `notice: (payload.notice as AppNotice) ?? null`；重放对账分支（现只更新 `form`/`goal`/`memberEstimate`）补 `if (payload.notice) existing.notice = payload.notice`；接口加 `notice?: AppNotice \| null`。**只读 `payload.notice`**，不从 `goal`/thinking/别名文案里抠字；帧上没这键就写 `null`（不是 `undefined`），渲染层才有一个可判定的「没有」。`payload.notice` 存的是**原样结构体**，不在聚合层做任何文案加工——文案只在 C7-k 用 `t` 查表 | `useOrchestrationRuns.test.ts` 新增三条：① 带 `notice` 的 `run_started` → `run.notice?.code === 'cost_gate'`；② 不带 → `null`；③ 重放帧不覆盖已有 `notice` |
| C7-k | `OrchestrationRunCard.vue:348`（`<p class="orch-run__goal">` 之后、`</header>` 之前） | 新增一行：`<p v-if="runNotice" class="orch-run__notice" role="status" data-testid="run-notice">{{ runNotice }}</p>`，配 `const runNotice = computed(() => renderNotice(run.notice, t, te, 'chat.orchestration.notice.'))`（`renderNotice` 与 C7-g 同一个 import）。**不改 `header` 层级、不动既有 class、不新增嵌套容器**；字号/颜色复用 `orch-run__goal` 已有 token，不加新颜色变量（`check-webui-colors.mjs` 的对比度下限照常覆盖）。空串整行不渲染，不出空行 | `OrchestrationRunCard.test.ts` 新增：① 带 `notice`（`cost_gate`，`estimate: null`）→ 显示成员数/角色数与原因人话，**渲染文本不含金额**、`role="status"`；② 未知 `reason` → 走通用句（含成员数 + 细节见运行记录），**不出现原始 reason 码**；③ `estimate` 换成数字 → 文案不变（将来不会红）；④ 未知 `code` → 落后端 `message`；⑤ 无 notice → `[data-testid="run-notice"]` 不存在。**②③ 只有在 `run_started.notice` 真帧到达后才算联调通过；在此之前仅夹具验证** |

三条设计口径（写进代码注释，不靠记性）：

1. **缺键不空白**：`te(key)` 为假 → 回退后端 `message` → 再空回退 `code`。后端以后加新 `code`、前端没跟上时，用户看到的是后端那句话+原码，**不是一条空行**（与 C0 的 `unknown` 降级同一原则，只是这里的兜底载体是后端文案）。
2. **不自动消失**：常驻到下一次切换（进入即清）。定时淡出会让用户错过唯一一次告知；加「关闭」按钮属于新增交互结构，本期不做。
3. **两条通道各归各位，不合并、也不互相兜底**：C7-h 只承接别名类（`mode.switch` / `mode.changed`），C7-k 只承接派发决策类（`run_started.notice`）。两边都不去嗅探 thinking 流里的中文句子（那需要正则解析自然语言，是第二套真相），也不为「万一哪边漏了」去订阅对方的事件。

**配对用例**（放行后新建两个文件；派发决策侧与徽标渲染并入既有文件。全部被 §8.7 命令覆盖）：
- `webui/src/utils/modeNotice.test.ts`（C7-g0）：① `alias_deprecated` + `params` → 走表、参数被插值；② 未知识别码 `{code:'future_notice', message:'后端原句'}` → 返回「后端原句」（不空白）；③ `message` 也空 → 返回 `code`；④ `null` → `''`（`noticed` 才会是 false，顶栏不出现空行）；⑤ 键未登记的码 → 同样落 `message` 兜底，**证明后端先加新码时不会白屏**；⑥ 前缀是参数不是常量：同一份 `{code:'x'}` 在 `'mode.aliasNotice.'` 与 `'chat.orchestration.notice.'` 下各查各表（把前缀写死这条会红）；⑦ `cost_gate` + `estimate: null` → 文案不含货币符号；⑧ 未知 `reason` → 通用句、不出现原码；⑨ `estimate` 换成数字 → 文案与 null 时逐字相同。
- `webui/src/composables/useActiveMode.notice.test.ts`（含徽标渲染，不另建 `ModeBadge.notice.test.ts`——渲染位就在徽标里，同文件挂载即可，少一个只跑一次的壳文件）：① mock `rpc.call('mode.switch')` 返回 `{ ok:true, kind:'bloom', notice:{…} }` → `switchNotice.value?.code === 'alias_deprecated'`，且徽标出现 `role="status"` 的独立行、无 `mode-badge__error`；② 返回无 `notice` → `switchNotice.value === null`、该行不存在；③ `mode.changed` 帧带 `notice` → store 有值（守 C7-d）；④ 失败不留陈旧提示；⑤ 未知码落后端 `message`；⑥ 对称断言：消费带 `notice` 的 `run_started` 后 `switchNotice` 仍为 `null`、徽标那行不被点亮。
- **并入既有文件**（不新建）：`useOrchestrationRuns.test.ts` 加 C7-j 三条（带 notice / 不带 notice 为 `null` / 重放不覆盖）；`OrchestrationRunCard.test.ts` 加 C7-k 五条（`estimate` 为 null 时渲染不含金额、未知 `reason` 通用降级且不显示原码、`estimate` 变数字文案不变、未知 `code` 落后端 `message`、无 notice 时 `[data-testid="run-notice"]` 不存在）。
- **对称断言（用户点名）**：`useActiveMode.notice.test.ts` 加一条反向用例——消费一条带 `notice` 的 `run_started` 后，`switchNotice.value` 仍为 `null`、顶栏 `[data-testid="mode-notice"]` 不存在。两个 carrier 的 code 空间将来可能重叠（`cost_gate` 若被顶栏当成别名提示渲染，用户会以为「模式切坏了」），这条锁死「不串台」。

### 8.7 验收（放行后按此取证，不得简化）

```bash
cd webui
npx vitest run src/utils/orchestrationBlocked.test.ts \
  src/composables/chat/useOrchestrationRuns.test.ts \
  src/components/chat/OrchestrationRunCard.test.ts \
  src/components/chat/SubagentCard.test.ts \
  src/utils/modeNotice.test.ts \
  src/composables/useActiveMode.notice.test.ts \
  src/i18n/i18n.test.ts
echo VITEST_EXIT=$?
node scripts/check-webui-colors.mjs; echo COLORS_EXIT=$?
npm run typecheck; echo TYPECHECK_EXIT=$?
```

- C7-j / C7-k 的用例已在上面清单的 `useOrchestrationRuns.test.ts` / `OrchestrationRunCard.test.ts` 里，**不新建测试文件**；`run_started.notice` 未合入前这两条只能先红（帧上没有该字段），不得用假帧绕过。
- 退出码必须用 `$LASTEXITCODE` / 显式 `echo` 取，**不得经管道**（AGENTS.md §8）。
- `npm run typecheck` **仍会被别人的未跟踪文件挡住**：`src/views/WorkspaceEditorView.test.ts(100,14) TS2349`。届时只能报「本次改动新增 0 条错误；既有他人错误仍在」，**不得声称 typecheck 通过**，也不得去改他的文件绕过。
- 4 条已知红照旧不碰；不 commit（工作区长期有未提交改动）。

### 8.8 本单明确不做

1. 不读 `blockedCode`（扁平码副本）：目前没有消费点，读了就是造第二真源。等埋点/图例联动真的要用再接。
2. 不接 `state` / `reported` / `sinceMs`：`state` 只影响图例联动（现图例已由 `status` + `blockedReason` 支撑），`reported` 是 §2 的「建议」字段，`sinceMs` 后端明确暂不加。
3. 不动 `webui/dist`、不跑 `vite build`（打包线在出包，构建产物归它）。
4. 不动 W-5 / W-6（空态导览、按钮四态）：仍等 RPC 诚实性扫查收口。
5. **不在 `ModeMatrix` 渲染别名提示**（C7.1：弹层点选即关，渲染位等于不存在），也不复用 `ModeBadge` 的错误行/错误配色。
6. **不解析 thinking 流里的中文提示**（C7.2）：这是**长期规矩，不是本轮的权宜**——从自然语言里抠结构化数据，改个措辞 / 加个括号 / 换个语言就崩，且崩时不报错、只是数字静默消失。要让它可见，只能后端改发 `notice`。用户 2026-11-10 原话：「这条不许做，哪怕临时也不许。」
7. **不为 `omni-transcend` 预先造第二套外观、第二套结构**：主树与 supervisor worktree 均无该实现（用户确认是刚提给后端的）；落地后与 `cost_gate` 同形、同 carrier（`run_started.notice`）、同一个 `noticeText` 与同一条 `run_started` 提示行，零新增外观。若最终形状确实不同，用户会告知差别，我不预先造。
8. **不新造事件名，也不为未确认的码预置外观**：carrier 已由用户 2026-11-10 定死为 `run_started.notice`（C7.2），没有「猜」的余地；`session.event.notice` 之类的新事件**明确不造**。`cost_gate` / `swarm_cost` 两码与 params 形状已由后端确认、键已加；其余未确认的 `omni-transcend` 类提示仍不预置键——落地后与 `cost_gate` 同形即可，前端不需要第二套外观。
