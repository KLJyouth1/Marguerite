# Marguerite 主智能体能力升级：现状、强制门禁与最小改造清单

日期：2026-11-06  
状态：第一阶段设计稿；仅静态审计与新增前置红灯，未放行生产代码改造  
范围：主智能体日常、开发、工程、办公、创新创造与长程复合任务

## 0. 本阶段边界与证据口径

- 未修改 `core/src/persistence/upgrade_guard.rs`、`gui/src-tauri/src/main.rs`、`gui/src-tauri/src/lib.rs`，未重构 core 启动路径。
- 生产代码、既有测试、依赖、路由与页面均未改动；未 commit、未 push；用户真实数据目录未读取。
- 仅新增：
  - `core/tests/main_agent_capability_upgrade.rs`；
  - `scripts/test_main_agent_capability_upgrade.py`；
  - 本文档。
- 结论分三级：
  1. **定义存在**：磁盘上有类型、函数或工具实现；
  2. **生产可达**：沿真实调用链能到注册、分派或执行点；
  3. **行为已证**：存在针对该行为的测试，或本阶段取得了可复跑输出。
- “有测试”不等于“本阶段重跑过”。本阶段只运行了新增的 7 个前置测试，未跑全量基线，未运行 `verify.sh --clean --all`。

## 1. 方案取舍

| 方案 | 判断 | 原因 |
|---|---|---|
| A. 继续追加人设与提示词 | 不采用 | 无法修复空验证假绿、明文密钥落盘、续跑不执行、预算只告警等问题；与任务要求直接冲突。 |
| B. 复用现有 Orchestrator / ToolCycle / CompletionGate / Plan checkpoint，按缺口做小步纵向改造 | **采用** | 已有主链、审批、预算、检查点和办公工具可复用；每一步都能由断言证明，不需要重写引擎。 |
| C. 新建统一 Agent Kernel 并替换启动与执行路径 | 第一阶段不采用 | 影响面大，与另一会话的启动预检工作冲突；会把可独立验证的小缺口变成全量迁移。 |

实施原则：先修“会假成功、会泄密、会重复副作用”的 P0，再修证据、续跑、成本与诊断；不为能力新增页面、路由或装饰性开关。

## 2. 现状地图

### 2.1 主循环与真实调用链

桌面/Web 主路径：

```text
core/src/gateway/chat.rs::send
  → tokio::spawn 内 run_turn
  → Orchestrator::dispatch
  → dispatch_core / dispatch_bloom / team kernel（按模式与灰度）
  → Solo 时 run_solo_tool_loop
  → AgentRuntime::run_tool_loop[_stream]_with_limits
      ├─ build_model_messages
      ├─ ModelRouter::chat_with_tools[_capped]
      ├─ ToolCycle::execute_sequential
      │    └─ dispatch_cached
      │         ├─ scope / mode / approval 前置判定
      │         ├─ ToolRegistry::execute_local_tool 或 MCP Tool::execute
      │         └─ timeout / error 归一化
      ├─ ToolResult → Message::Tool 回填历史
      ├─ 无 tool_calls → Message::Assistant 并返回
      └─ 达到轮数/预算/重复调用/熔断条件 → Err
  → Orchestrator::finish_dispatch → CompletionGate::evaluate
  → gateway 持久化 assistant、发布终态事件
```

关键证据：

| 模块 | 文件：行号 | 当前职责 |
|---|---|---|
| 网关入口 | `core/src/gateway/chat.rs:432-450` | `chat.send` 接收请求；同会话运行互斥见 `:737-753`，用户消息先落盘见 `:754-756`。 |
| 回合执行 | `core/src/gateway/chat.rs:798-849` | spawn 回合，建立会话/思考/检查点作用域并调用 `run_turn`；编排调用点见 `:3705`。 |
| 编排分流 | `core/src/orchestration/mod.rs:1244-1270` | `dispatch` 统一入口；`dispatch_core` 位于 `:1453-1535`，按 Solo / DualLeader / ExpertTeam / Cluster / Pipeline 分流。 |
| Solo 工具回路 | `core/src/orchestration/mod.rs:1643-1722` | 构造历史与 turn 预算，选择流式或非流式 `AgentRuntime` 回路。 |
| 非流式回路 | `core/src/agent/runtime.rs:1079-1145` | 创建 `ToolCycle`、解析轮数与预算；模型请求在 `:1190-1215`；无工具调用时收敛见 `:1247-1256`。 |
| 工具结果回填 | `core/src/agent/runtime.rs:1556-1655` | 先补 assistant thinking 轮，再写 `Message::Tool`；成功、错误、超时均形成模型可读输出。 |
| 终止条件 | `core/src/agent/runtime.rs:1263-1318`、`:1492-1544`、`:1659-1662` | 同参重复、审批后重试、熔断、预算和最大轮数均能终止；不是仅靠模型自行停止。 |
| 工具分派 | `core/src/agent/tool_cycle.rs:955-1061` | `dispatch_cached` 统一做作用域、审批、超时与错误归一化；审批在超时之外，避免批准到达前已超时。 |
| 工具注册与执行 | `core/src/mcp/registry.rs:817-849` | `execute_local_tool` 先过 scope，再过 reliability；工具描述合并与排序见 `:864-952`。 |
| 内置工具装配 | `core/src/orchestration/mod.rs:635-659`、`core/src/tools/builtin.rs:181-214` | 注册原生、技能与 SSH 工具；工具补丁在下一轮生效。 |
| 完成收口 | `core/src/orchestration/mod.rs:3278-3305` | `finish_dispatch` 调完成门禁；主 Solo 路径是“可见警告但不硬阻断”，计划路径按产物硬判失败。 |

### 2.2 系统提示词在哪里拼、固定段与动态段

统一装配函数为 `AgentRuntime::build_model_messages`，四个入口共用（`core/src/agent/runtime.rs:680-707`）。

| 顺序 | 内容 | 证据 |
|---|---|---|
| 固定段 | 模式提示 | `core/src/agent/runtime.rs:730-738` |
| 固定段 | 思考档位指令 | `:739-748` |
| 固定段 | 工作区指引 | `:749-758` |
| 固定段 | 用户个人/项目规则 | `:759-767` |
| 固定段 | 真实工具面与能力自述 | `:768-776` |
| 固定段 | 不可信内容声明 | `:777-784` |
| 固定段 | 工具与技能指引 | `:785-794` |
| 历史 | 运行中插话、已有 User/Assistant/Tool 消息 | `:795-821` |
| 动态段 | 记忆召回前缀 | `:822-837` |
| 动态段 | 经验提示 | `:838-847` |
| 动态段 | Track A 路由策略片段 | `:848-858` |
| 尾部控制 | token 分类记账与滑动窗口 | `:859-877` |

人设不是只存在于一句静态字符串：`core/src/agent/store.rs:154-177` 将主智能体人设作为内容资产内嵌，网关再按会话解析 persona。真正决定行为的是上述装配、工具面、门禁和执行状态机，因此后续改造不采用“再写一段更强提示词”。

### 2.3 工具面：办公、代码与工程

| 类别 | 已有且生产注册的工具 | 证据与边界 |
|---|---|---|
| 文件/代码 | read/write/edit/patch/list/find/grep/codebase_search/code_intel/diff/git | 分组目录见 `core/src/agent/tool_catalog.rs:34-63`；git 使用 argv 与白名单，见 `core/src/tools/git.rs:28-39`、`:91-123`。 |
| 执行/终端 | shell_exec、code_exec、常驻 terminal | `core/src/agent/tool_catalog.rs:63`；PTY 输入统一安全判定见 `core/src/tools/terminal.rs:145-249`。 |
| 浏览器/网络 | browser、web_fetch、web_search、web_research、http_request | `core/src/agent/tool_catalog.rs:65-73`；搜索实现与回退见 `core/src/tools/builtin/web_search.rs:36-110`、`:151-180`。 |
| 工程协同 | ssh_hosts、ssh_exec、自动化注册/触发 | SSH 注册见 `core/src/tools/ssh.rs:47-117`；自动化工具见 `core/src/tools/builtin.rs:341-395`。 |
| 办公 | office_automation：Word/Excel/PPT 创建、打开、保存、PDF 导出 | 注册见 `core/src/tools/builtin.rs:181-190`；Windows COM 路径见 `core/src/tools/builtin/win_auto.rs:301-453`；Python 回退见 `:456-570`。 |
| 创新/多模态 | media、image/video/audio、code/web/manim video、Blender、vision | 注册见 `core/src/tools/builtin.rs:195-243`；Blender 缺安装只跳过本域，不拖垮全部工具。 |
| 记忆/计划 | memory、todo_write、research、automation、技能发现 | 分组见 `core/src/agent/tool_catalog.rs:102-130`。 |

邮件与日程：本轮未找到与 `office_automation` 同级的原生“发邮件/建日程”生产工具。`schedule` 是提醒调度，不应冒充完整日历系统；`send_email` 只在缓存分类名单中出现，不能据此宣称可调用。

### 2.4 规划、进度、长任务续跑

- 有显式规则分析：`Orchestrator::analyze` 生成策略、子任务与交付契约（`core/src/orchestration/mod.rs:1221-1235`）。
- 有持久化计划修订与运行实例：`plans_create`（`core/src/plan/mod.rs:2431-2458`）、`plans_run`（`:2781-2810`）。
- runner 逐步执行、发布 `step_progress`、失败重试与自动重规划：`core/src/plan/runner.rs:885-1289`；75% 步数预警见 `core/src/plan/mod.rs:3036-3040`。
- 每步先写检查点再推进：`core/src/plan/runner.rs:1114-1167`；检查点同时写 JSON 与 append-only 台账，见 `core/src/plan/checkpoint.rs:51-113`。
- 计划恢复是真恢复：`plans_resume` 只重开 Paused/Partial/Failed run，并跳过已完成步骤（`core/src/plan/mod.rs:2898-2937`）；真正继续执行由 `plans.implement` 或 runner 接管，注释明确见 `:2899-2901`。
- 通用 `long_running.resume` 不是同等能力：它只把任务改为 `Resumed` 并 retry+1（`core/src/automation/long_running.rs:237-256`），RPC 仅返回任务视图（`core/src/gateway/long_running.rs:41-56`），未在该调用点重新排队执行。
- 长任务写盘有降级缺口：`persist_quiet` 在 SQLite 失败时只告警并继续内存态（`core/src/automation/long_running.rs:536-540`）；因此“已保存检查点”不必然等于“重启后可恢复”。

### 2.5 记忆：写入、召回与降级

- 会话首轮/每轮召回总装：`memory_stable_prefix_with_layers`（`core/src/gateway/chat.rs:2016-2203`）。
- 召回包含跨项目、长期语义、短期 FTS、召回库、经验、行为与可选 tiered；各楼层关闭时不发起检索（`:2028-2064`）。
- tiered 默认关闭，开启后“先召回、后写入”，避免本轮原文自命中（`:2053-2064`）；生产写入落 SQLite，失败返回 false 并告警（`core/src/memory/inject.rs:155-192`）。
- tiered 召回失败返回 `None`，不会让主对话失败（`core/src/memory/inject.rs:303-328`）；并行召回线程 panic 经 `join().unwrap_or_default()` 降级为空组（`core/src/gateway/chat.rs:2184-2203`）。
- 降级可观测性有限：有 hits/kept/tokens 快照（`:2207-2215`），但没有统一的 `degraded=true + failed_layers + reason` 契约；“全空”可能表示真无记忆，也可能表示所有召回失败。
- 另一套 `MemoryHooks` 会记录 prompt、工具输出预览与摘要（`core/src/memory/hooks.rs:153-235`），JSONL 写入在 `:268-299`；当前没有经过统一脱敏，是已钉红的真实缺口。

### 2.6 子智能体委派

- 管理器状态与边界：`core/src/agent/subagent.rs:260-312`。
- 并发：Semaphore 限制同时执行数，获取许可后才运行（`:733-745`）；不是只限制成员名单数量。
- 工作区隔离：`scoped_to_root` 使用 scoped registry，把写类工具根真实限定到 root（`:344-375`）。
- 审批与无人值守：审批门可注入并传入 `ToolCycle`（`:385-391`、`:1272-1357`）。
- 超时与取消：spawn 内以 `tokio::time::timeout` 与 cancel signal 竞速（`:760-835`）。
- 多轮工具回路：`:1358-1464`；工具错误回灌，不立即中断整个子专家；thinking assistant 轮在 Tool 消息前补齐（`:1410-1455`）。
- 轮数耗尽有部分正文时返回“阶段性结论”，无正文才 Err（`:64-76`）。这不是 `done_verified`，后续应由统一完成契约承接，不能只凭非空文本判完成。

### 2.7 验证、自证与三态

已有四套局部机制：

1. Playwright 默认 reporter 已有 PASS / FAILED / UNVERIFIED，UNVERIFIED 排除分母且默认 strict 非零退出（`webui/e2e/three-state-reporter.mjs:4-44`），并接入默认配置（`webui/playwright.config.ts:52-60`）。
2. `TaskContract` 只有 `done_verified` 算成功（`core/src/governance/task_contract.rs:53-81`），证据判定见 `:193-290`。
3. `CompletionGate` 能核验自报文件与必需产物（`core/src/governance/completion_gate.rs:673-837`）。
4. `scripts/verify.sh` 将 SKIP 单列（`:143-153`、`:1454-1457`）。

但三态并未贯通：

- `CompletionGate::verify_criteria(&[])` 直接返回 `all_passed=true`（`core/src/governance/completion_gate.rs:442-448`），属于明确假绿。
- Error/Skipped 没分别计数（`:454-478`）。
- `verify.sh` 即使有 SKIPPED，最终仍 `exit 0`，且 0 PASS + SKIPPED 也 `exit 0`（`:1466-1475`）。没有 strict 非零语义。

### 2.8 预算、错误与自诊断

- turn 预算覆盖步数、工具调用、token、可选墙钟与无进展停滞（`core/src/agent/turn_budget.rs:120-237`）。
- 软上限提示、自动扩容与硬停状态机见 `:477-547`；结构化 breach 含 `can_continue`（`:308-347`）。
- 前端已有“继续本轮”动作，不是只能重试（`webui/src/components/chat/SystemMessage.vue:40-50`；`webui/src/composables/chat/useChatRpcEventHandlers.ts:1794-1817`）。
- usage 台账另有 token/USD 阈值，超阈值只发 warning（`core/src/usage/mod.rs:642-775`）；它不是模型调用前的硬阻断。
- provider 错误有稳定码、语义类、request_id、HTTP/provider/model 上下文（`core/src/model/error_taxonomy.rs:163-345`）。
- 前端错误卡已有“人话结论 + 下一步 + 技术详情”三层（`webui/src/components/chat/SystemMessage.vue:24-92`）。
- 一般工具错误仍多为 `code + message`，最大轮数错误为“超过最大轮数，未收敛”（`core/src/agent/runtime.rs:1659-1662`）；尚未统一提供“现象 + 定位 + 最小下一步”。

## 3. 12 条教训：现有机制 / 缺口 / 最小落地

| # | 现有强制机制 | 缺口 | 最小落地与验收 |
|---|---|---|---|
| 1. 结论三态 | E2E reporter 已三态且 strict 非零（`three-state-reporter.mjs:16-43`）；TaskContract 只认 verified。 | `CompletionGate` 空判据假绿；Error/Skipped 不分账；`verify.sh` SKIP 仍 exit 0。 | **P0**。改 `completion_gate.rs:435-478`：汇总 passed/failed/unverified 三计数，Skipped/Error→unverified，空判据→unverified。改 `verify.sh:1454-1475`：`VERIFY_STRICT=1` 时任何 skipped 或 0 PASS 非零，禁止打印“全绿”。验收：新增 Rust 1 项 + Python 2 项由红转绿；另加“1 PASS+1 UNVERIFIED 不计入分母”的汇总断言。 |
| 2. 失败即停 | 同工具同参三次停止（`runtime.rs:1263-1318`）；网络恢复最多 8 次/120s 且指数退避（`network_recovery.rs:57-121`）；计划步骤有界重试并保留 last_err（`plan/runner.rs:995-1055`、`:1180-1188`）。主 E2E 门禁显式 `--retries=0`（`verify.sh:819-823`）。 | 这些机制分布在不同路径，不能互相替代；工具 reliability 的分级重试默认关闭（`tools/reliability.rs:11-18`），不能宣称所有动作都有自动恢复。 | **P1**。不新建通用重试器。只在现有 `ToolReliability`/`NetworkRecovery` 输出中统一记录 attempts、last_code、last_message；非幂等写继续 0 重试。验收：同一只读错误到上限后调用数等于上限，最终事件含最后一次错误原文与 exit/code；策略拒绝零重试。 |
| 3. 证据优先 | `run_check` 读取真实退出码（`verify.sh:79-113`）；`assert-deliverables.sh:21-49` 查缺失/空文件；CompletionGate 查自报产物。 | CommandSucceeds 只保留 500 字输出（`completion_gate.rs:571-585`）；`verify.sh` 只打印尾部，完整原始输出未形成稳定证据路径。 | **P0**。复用 `agent/task_checkpoint` 证据目录：保存脱敏后的原始 stdout/stderr、exit_code、命令、SHA256；`VerificationOutcome.evidence` 只内联路径/哈希/退出码，不限制原文件为 500 字。验收：长输出与失败输出均可按路径原样复读，缺证据只能产 UNVERIFIED。 |
| 4. 长程分段与续跑 | PlanRevision、step_progress、PlanRun、artifact.updated 已有；计划检查点可跳过已完成步骤。 | 没有统一里程碑语义；通用 long_running.resume 只改状态；`persist_quiet` 可能让“已保存”实际未落盘。 | **P0**。复用现有 Progress/PlanRun/Error，不新增页面：映射 design_ready / runnable_preview / artifact_ready / change_ready / blocked 到既有事件 kind。`save_checkpoint` 返回持久化结果，失败不得标可恢复。`gateway/long_running.rs:41-56` 对有 runId 的任务接回现有 plan runner；无执行器时返回 `accepted:false`，不得只显示 resumed。验收：杀死进程后同一 runId 从下一步执行，完成步骤零重复副作用。 |
| 5. 环境隔离 | 统一测试串行闸、RAII env、唯一临时目录（`core/src/tests/test_serialization.rs:11-105`）；E2E 同时隔离 CONFIG/DATA（`verify.sh:762-779`）。 | 生产 `ExecRequest::new` 默认继承宿主环境（`security/exec.rs:80-90`）；Windows 系统命令仍可被 PATH 中的同名片/脚本抢占。测试锁不能解决生产问题。 | **P1**。先在 `security/exec.rs` 为 Windows 已知系统命令（ping/ipconfig/netstat/tasklist/taskkill）解析并核验 `%SystemRoot%\System32` 绝对路径，其他命令保持现状，不宣称全 PATH 已解决。验收：临时目录前置 `ping.py` 与伪 `ping.exe` 时仍执行真实系统 ping；并行/单线程测试均无共享 env 污染。 |
| 6. 秘密脱敏 | 全仓统一 `observability::redact::scrub_text` 覆盖 Bearer、sk-、赋值、URL 等（`observability/redact.rs:225-287`）。 | 不覆盖 PEM 私钥块；MemoryHooks 在 `:153-235` 直接保存原文；工具事件/回复并非全部经过同一出口。 | **P0**。在 redact 增加 PEM 块规则；MemoryHooks 在字段进入事件前调用统一实现，比较处理前后文本并在 JSONL 增加 `redacted:true`，不记录原文。验收：新增 3 项 Rust 测试转绿，JSONL 可解析、含留痕、无 sk-/Bearer/PEM 原文。 |
| 7. 不可逆动作排序 | `guard/tool_intent.rs:59-91` 能识别不可逆/破坏性；审批在工具执行前（`tool_cycle.rs:979-1007`）；git 白名单拒绝 reset 等（`tools/git.rs:28-39`）。 | `ops/rollback_policy.rs:104-161` 的快照/确认守卫只有定义和自测，**生产调用点为 0**；PlanGate 当前明确只记录并自动放行（`orchestration/mod.rs:1184-1207`、`:1484-1487`）。 | **P0**。在 `dispatch_cached` 的真实执行前接 `RollbackPlan`：迁移/永久删除/历史改写必须先有可验证快照或明确 irreversible confirmation；无快照能力就 fail-closed。文件删除继续优先 TrashStore，不把“可恢复”伪装成快照。验收：无快照迁移拒绝且副作用计数为 0；有快照才允许；顺序颠倒在运行期 fail-closed 并留下审计。 |
| 8. 能力收敛 | `check-page-budget.py:98-133` 锁页面/路由；`audit-wiring.py:2-44` 对账幽灵声明、零消费、仅测试消费与零调用模块。 | 静态字面消费者不能证明真实运行；存量死能力不会因棘轮自动消失。 | **P1**。新增能力必须同时提交 registry→dispatch→生产调用→非 mock 行为测试证据；缺一项不接能力目录。页面预算保持不变，不新增路由。验收：故意删除 dispatch 或行为测试，门禁具名失败；只在提示词/文档声明不算证据。 |
| 9. 假开关禁令 | `check-setting-readpoints.py:388-407` 拦未登记 UI 开关；`check-placeholder-data.py:4-31` 拦部分假数据；audit-wiring 拦幽灵方法。 | Rust 后端固定返回值/空数组缺少统一语义审计；但空数组可能是真空，internal 许可的 NOT_APPLICABLE 是合法契约，不能一刀切。 | **P1**。扩展 `check-capability-claims.py`：固定成功值必须附 `availability/status/reason`；空列表在“未初始化/未支持”分支必须同时有显式状态；internal 许可按 channel 精确豁免。验收：固定 `ok:true`、伪支持空数组命中；真实空列表和 internal NOT_APPLICABLE 不误报。 |
| 10. 预算与成本 | turn steps/tools/token/time 有硬顶与预警；usage 有 token/USD 台账和超阈值 warning；前端有继续按钮。 | usage 的 USD/token 阈值只在超额后告警，不能在下一次模型调用前硬停；自动扩容不是用户逐次确认。 | **P1**。在 `orchestration/mod.rs:1669-1676` 推导 turn 限制时合并 usage 快照；80% 发预警，100% 在下一次 LLM 调用前返回 budget_exhausted，保留 partial 和 can_continue。验收：小额度 mock 台账下零额外模型请求；只有用户“继续本轮”后才增加预算。未定价继续缺省，不能写成 0 美元。 |
| 11. 产物交付 | office_automation 真实调用 COM/Python；CompletionGate 校验 OOXML 必需 ZIP 条目（`tools/ooxml.rs:117-158`）和产物非空（`completion_gate.rs:811-837`）。 | PDF 只检查 `%PDF-` 头（`ooxml.rs:128-135`），伪文件可通过；Windows 只走 COM，本阶段没有真实 Word/Excel/PPT/PDF 打开证据；邮件/日程原生工具未取得。 | **P0**。PDF 至少校验 startxref/xref/EOF 结构，容器不合规即 invalid；COM 不可用时复用已有 Python 回退，不新增依赖。增加真实 docx/xlsx/pptx/pdf 生成→独立解析/打开→内容断言。邮件/日程未证前只能标未取得，不得用固定成功响应补齐。 |
| 12. 失败可诊断 | provider 错误分类与前端三层错误卡已较完整；计划失败包含 step_id/title。 | 普通工具与最大轮数/通用 anyhow 错误没有统一定位和下一步；部分消息仍只是“失败/重试”。 | **P1**。复用 `Envelope::error_structured` 的 context，不新建页面：补 `failure_kind`、`operation`、`location`、`next_action`、`last_error`；前端在既有技术详情展示。验收：预算耗尽、工具未找到、命令非零、审批拒绝各有一例，正文包含现象和最小下一步，技术详情保留原始脱敏错误。 |

## 4. 六类任务差距与最小改造

### 4.1 日常问答与整理

**现在能做到**

- 自省问题有轻量直答，不挂工具链（`orchestration/mod.rs:1452-1475`）。
- 有联网搜索/抓取、会话历史、五路以上记忆召回和轻量预算档。
- 有基本文件读写与 Markdown/文本交付能力。

**卡点**

- 记忆召回全空时无法区分“无记忆”和“召回失败”。
- MemoryHooks 可能把日常提示里的账号/密钥原文落盘。
- 文本结论缺少统一三态，容易把未核验答案说成已验证事实。

**最小改造顺序**

1. P0：先修秘密脱敏与三态。
2. P1：记忆快照增加 `degraded/failed_layers/reason`，无记忆时继续直答，不阻塞对话。
3. P2：为整理类任务复用现有 artifact 登记，要求“整理结果文件”真实落盘而非只给建议。

### 4.2 开发（写码 / 查 bug / 审查 / 提交）

**现在能做到**

- 文件、搜索、补丁、git、shell、代码索引均已注册并可达。
- git runner 直接 argv 且有子命令/参数白名单（`tools/git.rs:28-91`），有 RecordingGitRunner 与真实临时仓库测试（`:318-364`）。
- 工具错误会回灌，主回路支持多轮修复。

**卡点**

- 验证汇总 API 对空判据假绿；没有强制“测试命令→退出码→原始输出”的交付包。
- PATH 抢占可能让错误工具观测进入模型历史。
- 审查/提交是否执行了正确测试集，当前主要由模型自行选择，缺少按改动面映射的最小门禁。

**最小改造顺序**

1. P0：三态 + 原始证据包。
2. P1：按改动扩展名/模块复用现有 verify 分层，生成可复跑命令清单；提交前必须附真实退出码。
3. P1：系统命令绝对路径核验；禁止 traceback 被当作成功观测。
4. P2：将 review 结果与具体文件:行号、复现测试绑定，未复现项标 UNVERIFIED。

### 4.3 工程（构建 / 部署 / 长任务运维）

**现在能做到**

- shell、常驻 PTY、SSH、自动化调度与长任务心跳已存在。
- 计划步骤有超时、重试、退避、自动重规划和断点恢复。

**卡点**

- 通用 long_running.resume 并不重新执行；持久化失败可能只留内存。
- 部署/迁移等不可逆动作缺少生产级快照顺序约束。
- USD 与跨步总成本不会在下一次调用前硬停。

**最小改造顺序**

1. P0：恢复执行语义与不可逆前置快照。
2. P1：预算合并、最后一次失败原样上报。
3. P1：部署任务每个阶段落 `runId/stepId/artifact/exit_code`，重放只跳过已验证完成步骤。
4. P2：远程部署增加只读预检→快照→执行→健康检查的同 runId 证据链。

### 4.4 办公（docx / xlsx / pptx / pdf / 邮件 / 日程）

**现在能做到**

- OOXML/PDF 工具实现与生产注册均存在。
- 能拒绝“纯文本改名 pptx/docx/xlsx”；产物登记要求命令成功且文件存在（`win_auto.rs:438-449`、`:561-568`）。
- 非 Windows 有 python-docx/openpyxl/python-pptx 回退，未引入新构建依赖。

**卡点**

- PDF 头检查过弱；本阶段没有独立打开四种真实产物的证据。
- Windows COM 缺失时没有复用已有 Python 回退。
- 邮件与完整日历生产工具未取得，不能用 browser/computer_use 的通用能力冒充原生合同。

**最小改造顺序**

1. P0：PDF 结构校验与真实四件套生成/独立打开测试。
2. P1：COM 失败后才尝试已有 Python 回退，明确实际 backend；失败给缺失模块与下一步。
3. P2：邮件/日程先完成真实只读能力盘点，再决定是否复用浏览器自动化；没有真实发件/建会证据就不宣称支持。

### 4.5 创新创造（检索 / 方案 / 原型 / 内容生成）

**现在能做到**

- web_search/web_research/research、图像/视频/音频、code/web/manim video、Blender 已注册。
- Blender 工具要求真实二进制、工作区边界和非空产物（`tools/blender.rs:265-297`、`:469-486`）。
- 能力目录测试证明可选域缺失不会拖垮全部工具（`tools/builtin/tests.rs:208-258`）。

**卡点**

- 多数外部 provider / Blender / 重型媒体的真实端到端测试需要本机条件；本阶段未运行 ignored/live 测试，不能写成已验证。
- 研究结论的来源、时效与相关性没有统一进入完成证据包。
- 原型是否“可运行”与图片/视频是否“可打开”仍需分类型验收，不是文件非空就够。

**最小改造顺序**

1. P1：研究输出保存 query、来源 URL、抓取时间、原始摘要与引用映射；搜索首页/导航页不得算答案。
2. P1：原型必须有启动命令、HTTP 首屏或渲染证据；媒体用 ffprobe/独立解码验证。
3. P2：对 Blender/视频生成等建立按环境分层的 live 验收，未运行项严格落 UNVERIFIED。

### 4.6 长程复合任务

**现在能做到**

- 有计划 DAG、步骤状态、子代理并发/取消/审批、检查点、预算与完成门禁的完整组件。
- 计划路径可以从检查点跳过已完成步骤，子代理多轮 thinking 缺陷已有对应修复代码。

**卡点**

- 这些组件尚未共享同一个“可恢复且已验证”的终态；空验证、持久化失败和只改状态的 resume 会各自制造假进展。
- 里程碑回报、费用硬停、记忆降级与最终证据包未形成一个闭环。

**最小改造顺序**

1. P0：统一三态、持久化确认、真 resume、不可逆顺序。
2. P1：里程碑即时事件 + 费用/步数硬停 + 可复跑证据包。
3. P1：终态必须同时满足“所有必需产物有效 + 所有必需验证通过 + 无未处理 UNVERIFIED”。
4. P2：做一次真实进程 kill/restart 的长程复合验收，覆盖模型、工具、子代理与办公产物，而非只测状态结构。

## 5. 排序后的改造清单

| 优先级 | 改造包 | 涉及文件 | 主要验收 |
|---|---|---|---|
| P0-1 | 三态与 strict | `core/src/governance/completion_gate.rs`、`scripts/verify.sh`、新增两份测试 | 空判据不再假绿；SKIP/0 PASS 在 strict 非零；UNVERIFIED 独立计数。 |
| P0-2 | 秘密脱敏闭环 | `core/src/observability/redact.rs`、`core/src/memory/hooks.rs` | sk-/Bearer/PEM 不明文落盘；JSONL 有 redacted 留痕且可解析。 |
| P0-3 | 真实产物下限 | `core/src/tools/ooxml.rs`、`core/src/tools/builtin/win_auto.rs` | 伪 PDF 拒绝；docx/xlsx/pptx/pdf 独立打开与内容断言。 |
| P0-4 | 持久化与恢复诚实性 | `core/src/automation/long_running.rs`、`core/src/gateway/long_running.rs`、`core/src/plan/runner.rs` | 写盘失败不得报可恢复；resume 真执行或 accepted:false；重启无重复副作用。 |
| P0-5 | 不可逆动作顺序 | `core/src/agent/tool_cycle.rs`、`core/src/ops/rollback_policy.rs`、`core/src/harness/checkpoint.rs` | 无快照/确认则副作用为 0；先快照后执行有真实证据。 |
| P0-6 | 原始证据包 | `core/src/governance/completion_gate.rs`、`core/src/agent/task_checkpoint.rs`、`scripts/verify.sh` | 命令、退出码、脱敏原始输出、SHA256 可复跑/复读。 |
| P1-1 | 里程碑与成本硬停 | `core/src/plan/runner.rs`、`core/src/orchestration/mod.rs`、`core/src/usage/mod.rs` | 里程碑即时可见；80% 预警、100% 前停；继续需用户动作。 |
| P1-2 | 生产 PATH 隔离第一期 | `core/src/security/exec.rs` | 伪造 ping.py/ping.exe 不抢占系统命令；测试并行无污染。 |
| P1-3 | 能力证据与假支持守卫 | `scripts/audit-wiring.py`、`scripts/check-capability-claims.py`、`scripts/check-setting-readpoints.py` | 无 dispatch/无真实行为测试的能力不能发布；合法空态不误报。 |
| P1-4 | 失败诊断统一 | `core/src/agent/runtime.rs`、`core/src/agent/tool_cycle.rs`、`webui/src/components/chat/SystemMessage.vue` | 四类失败均有现象、定位、最小下一步与脱敏 last_error。 |
| P1-5 | 记忆降级可观测 | `core/src/gateway/chat.rs`、`core/src/memory/inject.rs` | 无命中与召回失败可区分；失败不阻断主对话。 |
| P2-1 | 分类型真实验收 | 现有 tools/builtin tests、media/blender live tests | Office、原型、音视频、Blender 各自有真实打开/运行证据；未跑即 UNVERIFIED。 |
| P2-2 | 邮件/日程能力决策 | 待只读盘点后确定，不预写新页面/工具 | 只有真实只读与写入链路证据齐备后才进入目录；否则持续标未取得。 |

## 6. 本阶段新增测试与当前红绿状态

### 6.1 Rust：`core/tests/main_agent_capability_upgrade.rs`

运行命令：

```powershell
$env:CARGO_TARGET_DIR='D:\cargo-target\main-agent-capability-audit'
cargo test -p marguerite-core --test main_agent_capability_upgrade -- --test-threads=1
```

结果：`CARGO_TEST_EXIT=101`；`0 passed; 5 failed; 0 ignored`。编译成功，5 项均因目标缺口失败，不是夹具或语法错误。

| 测试 | 钉住的缺口 | 当前状态 |
|---|---|---|
| `empty_verification_criteria_are_unverified_not_passed` | 空判据当前返回 `all_passed=true` | **RED**，实际输出含 `summary: "无验证判据，跳过验证"`。 |
| `memory_hook_jsonl_never_contains_raw_secret_shapes` | prompt 的 sk- 与工具输出 Bearer 原文进入 JSONL | **RED**，日志中可见原始 fake 密钥。 |
| `memory_hook_redaction_leaves_structural_audit_marker` | 脱敏无结构化留痕 | **RED**，无 `redacted:true`。 |
| `private_key_blocks_are_redacted_before_leaving_the_process` | PEM 私钥块未脱敏 | **RED**，正文原样返回。 |
| `pdf_header_alone_is_not_openable_delivery_evidence` | 只有 PDF 头也被视为有效产物 | **RED**，当前 validator 返回 Ok。 |

本轮复核日志：`E:\agent-work\main-agent-capability-upgrade\cargo-red-verified.log`。空间释放后继续使用 `D:\cargo-target\main-agent-capability-audit` 重跑，结果为 `CARGO_TEST_EXIT=101`、`0 passed; 5 failed`，五个用例均进入各自断言并给出目标失败原文。此前 `LNK1180` 的 UNVERIFIED 记录仅作历史环境说明，不覆盖本轮有效红灯。

### 6.2 Python：`scripts/test_main_agent_capability_upgrade.py`

运行命令：

```powershell
python scripts/test_main_agent_capability_upgrade.py
```

结果：`PYTHON_TEST_EXIT=1`；`Ran 2 tests ... FAILED (failures=2)`。

| 测试 | 钉住的缺口 | 当前状态 |
|---|---|---|
| `test_strict_mode_rejects_unverified_even_when_checks_passed` | 1 PASS + 1 SKIP 仍打印全绿并 exit 0 | **RED**，实际 returncode=0。 |
| `test_strict_mode_rejects_zero_passed_checks` | 0 PASS + SKIP 仍 exit 0 | **RED**，实际 returncode=0。 |

本轮复核日志：`E:\agent-work\main-agent-capability-upgrade\python-red-verified.log`。

说明：第一次 Python 运行因当前 PowerShell PATH 找不到 bash，属于 UNVERIFIED 夹具问题，未作为缺口证据；补上 Git Bash 路径后又发现 `/dev/stdin` 在本环境不可用作 source，改用 stdin + eval 执行同一段现有汇总代码，最终两次失败均为预期 strict 缺口。

### 6.3 这些红灯的意义与边界

- 红灯只证明“当前实现不满足本文写明的目标契约”，不表示整个项目测试套件只有这些失败。
- 本阶段不改生产实现，因此这些测试**有意保持红色**，等待设计确认后按 P0/P1 顺序转绿。
- 新 Rust 集成测试尚未加入 `verify.sh` 的固定 integration 列表；在接线前必须显式运行上述命令，不能声称它们已进入全量门禁。

## 7. 建议放行顺序与需要拍板的事项

默认建议按以下顺序放行，避免与现有并发工作互相覆盖：

1. **第一批可独立进行**：启动修复批完整门禁与单独提交结束后，按 P0-2 脱敏 → P0-3 产物校验 → P0-1 三态的顺序实施，最后一次性接入全部 7 个前置测试。这样不会把 `main_agent_capability_upgrade` 中尚未修复的其余红灯提前塞进完整门禁。
2. **第二批**：P0-6 原始证据包与 P0-5 不可逆顺序。先在 `tool_cycle` 单点接入，不碰 core 启动路径。
3. **第三批**：P0-4 真续跑。`plan/runner.rs`、`gateway/long_running.rs` 与当前断网续跑/计划工作线相邻，执行前必须重新核对工作树交集；若仍被占用，先等对应改动落盘，不同时编辑。
4. **第四批**：P1 预算、PATH、能力证据、诊断与记忆降级。每批只接一条生产链并立即跑相应测试。
5. **最后**：P2 live 验收和邮件/日程决策；没有真实环境证据就不扩能力目录。

需要用户确认的只是**按上述顺序放行哪些生产文件**；技术方案本身不需要额外分叉。三个禁改文件在本清单中没有前置依赖，继续冻结，直至启动预检工作线明确解除。

## 8. 未取得项

1. 未运行全量 Rust/Web/Python 基线，也未运行 `verify.sh --clean --all`；本阶段没有全绿声明。
2. 未在真实 Office/WPS 中生成并打开 docx/xlsx/pptx/pdf；当前只有实现、容器校验与新增伪 PDF 红灯证据。
3. 未运行真实云端图像/视频/音频 provider，未取得成功率、费用或真实缓存命中率。
4. 未运行 Blender、Manim 等 live/ignored 端到端测试；它们只能记为生产已注册，不能记为本阶段行为已证。
5. 未执行真实进程 kill/restart 的长任务恢复；恢复结论来自 runner/RPC 调用链，仍需 P0-4 后实测。
6. 未找到原生邮件发送与完整日历生产工具；是否存在未迁移的 Python 侧车同类能力，本轮未取得充分证据。
7. 未证明所有日志、事件、截图和回复出口都已经统一脱敏；目前已证实统一 redactor 存在，也证实 MemoryHooks 绕过它。
8. 未取得真实长程任务 token/USD 曲线；预算差距来自控制点审计，不能替代成本实测。
9. 未对全部六类任务做真实模型端到端评分；本文“现在能做到”仅指代码可达与已有测试范围，不代表任务成功率。

## 9. P0-1 / P0-2 / P0-3 可施工补丁说明

以下均为设计，不在本阶段落生产代码。行号以 2026-11-06 本轮读取的工作树为准，施工前必须回读目标段。

### 9.1 共同的 `verify.sh` 接线方式

为避免多出一个顶层 `[PASS]` 项而触发既有门禁项数对账，**不新增 `run_check` 检查项**。在三个补丁都落地后一次性做两处修改：

1. `scripts/verify.sh:175-188` 的 `check_core_integration_tests`：
   - 在 `local tests="e2e plugin_manifest_gate plugin_patch_gate tui_model_panel"` 末尾追加 `main_agent_capability_upgrade`；
   - 保留现有检查名与 `PASSED/FAILED` 项数，把 Python strict 测试包进同一个 `run_check` 命令，而不是再写一条 `run_check`。目标命令形如下：

```bash
bash -c 'py="$1"; shift; cargo test -p marguerite-core "$@" && "$py" scripts/test_main_agent_capability_upgrade.py' \
  _ "$PY" "${args[@]}"
```

   - 这样 Cargo 与 Python 任一失败，现有“core 集成测试”检查项即失败；`check-gate-coverage.py` 不会把 `test_*.py` 当成新的孤儿 checker，门禁总项数也不变。
2. `scripts/verify.sh:1465`（FAILED 提前退出之后、最终全绿输出之前）插入 strict 判定：

```bash
unverified=${#SKIPPED[@]}
if [ "${#PASSED[@]}" -eq 0 ] && [ "$unverified" -eq 0 ]; then
  unverified=1
fi
if [ "${VERIFY_STRICT:-0}" = "1" ] && [ "$unverified" -gt 0 ]; then
  echo "${C_FAIL}闸门结果: UNVERIFIED（PASS=${#PASSED[@]} FAILED=${#FAILED[@]} UNVERIFIED=${unverified}）—— strict 禁止声称完成。${C_RST}"
  exit 1
fi
```

   - `FAILED>0` 仍在原位置 `exit 1`；strict 下任何 SKIP 或零 PASS 都 `exit 1`。`unverified` 先取 SKIP 数；零 PASS 且零 SKIP 时也显式记为 1，文案不会出现“UNVERIFIED=0 却被判未验证”的矛盾。非 strict 保持现状。
   - `--fast` 不调用 `check_core_integration_tests`，因此启动修复批的 fast 八项不受这条接线影响；`--core` 与 `--all` 会覆盖新增集成测试。

### 9.2 P0-1：三态 PASS / FAILED / UNVERIFIED

#### 文件、函数与目标签名

**文件 1：`core/src/governance/completion_gate.rs`**

- 改 `CompletionGate::verify_criteria`（当前 `:435-479`）。
- 复用现有 `VerificationStatus::{Passed,Failed,Skipped,Error}`，**不新增枚举、不给 `VerificationSummary` 加字段**。后者是为了避免破坏 `verification_failed_blocks_completion` 在 `:961-966` 的 struct 字面量构造。
- 只新增三个只读计数方法：

```rust
impl VerificationSummary {
    pub fn passed(&self) -> usize;
    pub fn failed(&self) -> usize;
    pub fn unverified(&self) -> usize;
}
```

计数口径：

```text
passed     = results 中 Passed 的数量
failed     = results 中 Failed 的数量
unverified = results 为空时为 1（本次汇总未验证），否则为 Skipped + Error 的数量
all_passed = passed > 0 && failed == 0 && unverified == 0
```

- `verify_criteria` 的公开签名不变；空 `criteria` 也走同一汇总逻辑，得到 `all_passed=false`、`summary="SUMMARY PASS=0 FAILED=0 UNVERIFIED=1"`（零有效证据时，本次汇总自身记 1 项 UNVERIFIED，不伪造 outcome，也不得冒充 PASS）。
- 非空结果的 summary 统一为 `SUMMARY PASS=<p> FAILED=<f> UNVERIFIED=<u>`；通过率若后续展示，只用 `passed/(passed+failed)`，UNVERIFIED 不进分母。
- `CompletionGate::evaluate` 不因“没有自报文件的解释性回复”新增阻断；本补丁只修验证汇总语义，不改变正常问答放行策略。

**文件 2：`scripts/verify.sh`**

- 按 §9.1 在 `:1465` 前接 strict 汇总，SKIPPED 对应 UNVERIFIED。
- 按 §9.1 把 `main_agent_capability_upgrade` 与 Python strict 用例纳入现有 core integration 检查项。

#### 验收命令与预期输出

```powershell
$env:CARGO_TARGET_DIR='D:\cargo-target\main-agent-capability-audit'
cargo test -p marguerite-core --test main_agent_capability_upgrade empty_verification_criteria_are_unverified_not_passed -- --exact
python scripts/test_main_agent_capability_upgrade.py
```

预期：

```text
Rust: 1 passed; 0 failed
Python: Ran 2 tests ... OK（外层 2 passed；两个内部 shell 场景仍断言 strict 非零退出）
```

再补一组施工时新增的纯逻辑用例（只新增测试，不改旧断言）：一个 Passed、一个 Failed、一个 Skipped、一个 Error，预期计数为 `1/1/2`，且通过率分母只含前两项。

#### 回归风险

- `governance::completion_gate::tests::verification_failed_blocks_completion`：最高风险是新增字段导致编译失败；本设计不加字段，因此该风险被排除。
- `file_exists_passes_when_present`、`file_contains_checks_count`、`command_succeeds_uses_shell`：行为应保持绿色，预期 `passed=1 failed=0 unverified=0`。
- `file_exists_fails_when_absent`、`verify_criteria_detects_hallucination`、`extraction_feeds_real_verification`：仍应 `all_passed=false`，但 FAILED 与 UNVERIFIED 不得混计。
- `orchestration` 与 `plan::runner` 只经 `evaluate` 消费时，解释性回复路径不变；P0-2/P0-3 实施后本次全量 lib 实测为 **5444 passed / 0 failed / 34 ignored**，新集成测试不计入 lib 数。
- 非 strict 的 `verify.sh` 行为不变；只有显式 `VERIFY_STRICT=1` 才会把既有 SKIP 变成非零退出，避免无差别弄红历史工作流。

### 9.3 P0-2：密钥脱敏与留痕

#### 文件、函数与目标签名

**文件 1：`core/src/observability/redact.rs`**

- 新增私有正则入口：

```rust
fn private_key_re() -> &'static regex::Regex;
```

- 匹配完整 PEM 块，至少覆盖 `PRIVATE KEY`、`RSA PRIVATE KEY`、`EC PRIVATE KEY`、`OPENSSH PRIVATE KEY`、`ENCRYPTED PRIVATE KEY`、`PGP PRIVATE KEY BLOCK`；dot-all 匹配正文，不要求回溯或 look-around。
- `pub fn scrub_text(text: &str) -> String` 签名不变；PEM 整块替换为 `[redacted]`，且在其他规则之前处理，防止块内文本先被拆坏。二次脱敏必须仍是同一字符串。

**文件 2：`core/src/memory/hooks.rs`**

- 新增私有递归助手，不公开新类型：

```rust
fn scrub_json_strings(value: &mut serde_json::Value) -> bool;
```

  - String：调用统一 `scrub_text`，返回是否发生变化；
  - Array/Object：递归处理；
  - 其他 primitive：原样保留。
- 改 `MemoryHooks::append_event`（当前 `:268-299`）：先把事件 `serde_json::to_value`，递归脱敏；若任一字段变化，在根对象仅追加一次 `redacted: true`，再序列化为 JSONL。`append_event` 的签名不变。
- `redacted` 只在发生脱敏时出现，普通事件 JSON shape 不变。
- `on_session_start/on_user_prompt/on_post_tool_use/on_summary/on_session_end` 中原先 `debug!(?event)` 会绕过文件收口，改成不含事件正文的静态 debug 文案；不得只在文件里脱敏而继续把原文写进 tracing。
- `on_post_tool_use` 在保存 `ToolCallRecord` 与失败观察前先对 200 字预览调用 `scrub_text`，避免原始值留在进程内后续观察出口；`on_summary` 同样先处理 assistant 文本。

#### 门禁接入

- 复用 §9.1 的同一个 core integration 检查项，三个 Rust 用例直接证明 PEM、sk-/Bearer 与 `redacted:true`。
- 现有 `check_secrets` 继续负责仓库内容扫描，**不得**把它说成运行时日志验证；本补丁的行为证据来自集成测试。
- 任一断言失败：直接 `cargo test` 为 exit 101；接入后 `verify.sh` 汇总为 exit 1。

#### 验收命令与预期输出

```powershell
$env:CARGO_TARGET_DIR='D:\cargo-target\main-agent-capability-audit'
cargo test -p marguerite-core --test main_agent_capability_upgrade memory_hook_jsonl_never_contains_raw_secret_shapes -- --exact
cargo test -p marguerite-core --test main_agent_capability_upgrade memory_hook_redaction_leaves_structural_audit_marker -- --exact
cargo test -p marguerite-core --test main_agent_capability_upgrade private_key_blocks_are_redacted_before_leaving_the_process -- --exact
cargo test -p marguerite-core --lib memory::hooks::tests
cargo test -p marguerite-core --lib observability::redact::tests
```

预期：前三项各 `1 passed; 0 failed`；hooks 现有 2 项通过；redact 现有 16 项通过。JSONL 每行可独立 `serde_json` 解析，含 `[redacted]` 与必要的 `redacted:true`，不含 fake sk-/Bearer/PEM 原文。

#### 回归风险

- `memory::hooks::tests::test_hooks_lifecycle`：仍应读到五类事件且观察数为 1；`test_disabled_hooks_noop` 仍零写入。
- `observability::redact::tests::is_idempotent`：PEM 占位符不能被二次匹配；`handles_large_tail_without_degenerating` 用来防止 dot-all 规则引入病态性能。
- `leaves_ordinary_prose_alone`、`keeps_benign_identifiers_readable`：不得因 `PRIVATE KEY` 文案误伤普通说明，只匹配完整 PEM 边界。
- 全仓只发现 `MemoryHookEvent` 的生产构造位于本文件，未发现其他反序列化消费者；可选 `redacted` 字段对普通日志无影响。 tracing 文案变化是刻意安全修复，不属于功能删减。

### 9.4 P0-3：PDF/OOXML 产物校验

#### 文件、函数与目标签名

**文件：`core/src/tools/ooxml.rs`**

- 保留 `pub fn validate_office_container(path: &Path) -> Result<(), String>` 签名。
- 新增两个私有函数：

```rust
fn validate_pdf_container(path: &Path) -> Result<(), String>;
fn validate_pdf_bytes(bytes: &[u8]) -> Result<(), String>;
```

- `pdf` 分支改调 `validate_pdf_container`。最低判据：
  1. `%PDF-` 文件头；
  2. 尾部忽略 ASCII 空白后为 `%%EOF`；
  3. 最后一个 `startxref` 位于 EOF 前，后随十进制偏移；
  4. 偏移指向文件内的 `xref`，或指向带 `/Type /XRef` 的交叉引用流对象；
  5. 越界、缺失、伪偏移都返回具体 `Err`，不静默放行。
- 本补丁只做结构真实性校验，不宣称已经完成渲染器级“可打开”验证；后者仍由后续独立 PDF 阅读器/解析器验收承担。
- OOXML 的 docx/xlsx/pptx 分支不改。

**测试夹具（施工时）**

- `core/src/tools/ooxml.rs::tests::pdf_header_is_required` 的 `good` 不能继续是 `%PDF-1.7\n...`。新增 `fn minimal_pdf_bytes() -> Vec<u8>` 测试助手，在构造 xref 前记录真实 byte offset，再写 trailer/startxref/EOF；**只替换夹具内容，不放宽断言、不改断言含义**。

#### 门禁接入

- 复用 §9.1 的 core integration 检查项；`pdf_header_alone_is_not_openable_delivery_evidence` 必须进入该 target。
- `CompletionGate::verify_required_artifacts` 已在 `:811-837` 调用本 validator，无需新增 RPC、页面或脚本；invalid PDF 自动进入 `report.invalid` 并使完成 verdict 为 false。
- 直接测试失败 exit 101；接入后 `verify.sh` exit 1。

#### 验收命令与预期输出

```powershell
$env:CARGO_TARGET_DIR='D:\cargo-target\main-agent-capability-audit'
cargo test -p marguerite-core --test main_agent_capability_upgrade pdf_header_alone_is_not_openable_delivery_evidence -- --exact
cargo test -p marguerite-core --lib tools::ooxml::tests
cargo test -p marguerite-core --lib governance::completion_gate::tests
```

预期：新增用例 `1 passed; 0 failed`；ooxml 现有 9 项通过；CompletionGate 模块现有用例全部通过。`pdf_header_is_required` 的 bad 仍被拒绝，good 使用结构完整的最小 PDF 后通过。

#### 回归风险

- `tools::ooxml::tests::pdf_header_is_required`：是**确定需要换真实夹具**的用例；若只改实现不换 `%PDF-1.7\n...`，它会按预期变红。
- `verify_required_artifacts_leaves_txt_unaffected`、真假 PPTX 两组、ZIP 条目测试：不受影响，必须保持绿色。
- `webui/e2e/artifact-card.spec.ts` 与 `workbench.spec.ts` 的简化 PDF body 没有直接调用 Rust CompletionGate validator，本补丁不直接触及；若以后把同一 validator 接到预览入口，这些夹具也必须升级为真实 PDF，不能放宽新校验。
- pyengine 的 `%PDF-` magic 检查是独立实现，本补丁不改 Python，因此其测试不在直接影响面。

## 10. 受影响测试预判清单

| 测试/套件 | 影响判断 | 施工动作 |
|---|---|---|
| `governance::completion_gate::tests::verification_failed_blocks_completion` | 若给 `VerificationSummary` 加字段会编译失败；本设计不加字段 | 只复核，无需改构造、无需改断言。 |
| `file_exists_*` / `file_contains_checks_count` / `command_succeeds_uses_shell` | 应保持绿色 | 核对三态计数，不改断言。 |
| `verify_criteria_detects_hallucination` / `extraction_feeds_real_verification` | FAILED 行为保持，不再与 UNVERIFIED 混计 | 复核错误分类。 |
| `memory::hooks::tests::{test_hooks_lifecycle,test_disabled_hooks_noop}` | 应保持绿色 | 验证普通事件不多出 `redacted`，失败观察仍保留。 |
| `observability::redact::tests` 16 项 | 应保持绿色；idempotent 与大文本最敏感 | 全跑，重点检查 PEM 幂等与性能。 |
| `tools::ooxml::tests::pdf_header_is_required` | **会红，除非换真实夹具** | 用动态计算 offset 的最小 PDF 替换 `%PDF-1.7\n...`，不改断言。 |
| ooxml 其余 8 项 | 应保持绿色 | 全跑。 |
| 现有 core lib 总体 | 新 5 项在 integration target，不增加 lib 计数 | 目标是本次实测的 5444 条继续保持 0 failed；若数量被其他并发工作线改变，以当次清单对账，不硬写死新基线。 |
| `verify.sh` 门禁项数/README 对账 | 若新增独立 `run_check` 会多一项并引发漂移 | §9.1 复用现有检查项，项数不变。 |
| Web/Python 其他 PDF 测试 | 当前不经本 validator，无直接影响 | 不修改；未来共用 validator 时再统一升级夹具。 |

## 11. 事实上的执行顺序建议

0. **先等启动修复批完成完整门禁并单独提交。** 当前不碰 `core/src`，这是避免提交范围混入半截改动的硬前置。
1. **先实施 P0-2 脱敏。** 它正在造成真实的明文落盘风险，且改动局限在 `redact.rs` 与 `memory/hooks.rs`；先跑 3 个目标用例和两组既有模块测试，不接 `verify.sh`。
2. **再实施 P0-3。** 同时替换 `pdf_header_is_required` 的真实夹具，跑新增 PDF 用例和 ooxml/CompletionGate 回归；仍不接 `verify.sh`。
3. **然后实施 P0-1。** 不加 `VerificationSummary` 字段，修空判据与三态汇总，再改 strict 汇总；跑 1 个 Rust 与 2 个 Python 目标用例。
4. **最后一次性按 §9.1 接入全部 7 个测试。** 这个顺序是关键：若 P0-1 先把整个 `main_agent_capability_upgrade` target 接入完整门禁，P0-2/P0-3 的红灯会把 `--core/--all` 卡住，制造不必要的中间红态。
5. 先跑目标集成测试，再跑相关模块测试与 core lib；只有这些证据都绿后才运行 `VERIFY_STRICT=1 bash scripts/verify.sh --core`。strict 下任何 SKIP 都必须具名处理，不能用“跳过不算失败”继续放行。

P0-1 与 P0-2/P0-3 没有类型级依赖，以上顺序不是架构强迫，而是为了**先止泄漏、再堵假产物、最后改报告口径，并始终避免把未完成用例提前接入全量门禁**。

## 12. Agent Chat UI 七类能力对照（只读评审）

> 本节按用户列出的 Agent Chat UI 能力项核对当前工作树，不把截图里的存在性当成 Marguerite 已具备。
> 本轮只读与补设计，没有继续 A/B 代码接线，也没有 commit。状态只描述代码与入口是否真实可达，不用测试数量代替产品能力。

### 12.1 对照表

| 能力项 | 现状 | 可核对证据 | 缺口性质 |
|---|---|---|---|
| Thread 独立状态 / 上下文 / 工具执行快照 | **部分实现** | 分支实现声明父会话只读并复制转录/上下文：`core/src/session/fork.rs:4-21`；按会话隔离的工作区 SideGit：`core/src/session/rollback.rs:60-76`。但分支明确不复制预压缩快照：`core/src/session/fork.rs:351`，且未复制 SideGit / 未完成工具批次。 | **产品语义未闭合**：独立转录与上下文有，完整工具执行现场没有；不能把 fork 当成带副作用现场的确定性分支。 |
| fork / 回溯 / 重放 / 断点续跑 | **部分实现；其中 resume/replay 入口只有形式动作** | Rust RPC 与 dispatch：`core/src/gateway/assistant.rs:195-297`、`core/src/gateway/methods.rs:2642-2645`；fork 后真实导航到子会话：`webui/src/composables/chat/useChatForkController.ts:221-234`。真正的工具级断点恢复：`core/src/agent/turn_checkpoint.rs:5-29`、`core/src/agent/stream_loop.rs:454-489`。但抽屉里的 resume/replay 只发 RPC 后弹 toast，没有恢复 UI 状态或播放器：`webui/src/components/sessions/SessionInspectDrawer.vue:280-307`。 | **后端有、产品动作不完整**。fork 与 `chat.retry` 是真能力；resume/replay 的可视化动作未闭环；任意节点重跑也不存在，时间轴明确 `rerun=false`：`core/src/gateway/session_timeline.rs:20-28`。 |
| 工具调用可视化分层 | **部分实现** | 思考原文、复制与折叠：`webui/src/components/chat/parts/ReasoningPart.vue:1-47`；工具入参/输出/耗时/详情展开：`webui/src/components/run/RunTrace.vue:149-205`；转录导出保留 `thinking/tool_input/tool_output/elapsed_ms`：`core/src/gateway/sessions_portability.rs:67-76`。 | **不是缺底层数据，而是缺分层契约**：没有普通/高级两套明确呈现策略，也没有完整错误栈/因果链视图；普通用户和高级用户看到的是同一套可展开原始信息。 |
| 完成后自动返回可下载资源链接（交付卡） | **已实现** | 助手消息自动挂产物列表：`webui/src/components/chat/AssistantMessage.vue:198-207`；卡片提供 Open/Download：`webui/src/components/chat/ArtifactChip.vue:47-98`；实际下载带同源会话头与 Bearer：`webui/src/composables/chat/useChatArtifactShareController.ts:99-125`；交付回执：`webui/src/components/chat/DeliveryReceiptCard.vue:35-121`。 | 无阻断性缺口。应继续保证只列真实落盘文件，不能退化为模型自报路径。 |
| 「新建助手」绑定 Skill / 权限 / 缓存 / 配额 | **部分实现** | 记录有 tools/skills/system_prompt/workspace/model：`core/src/agent/store.rs:20-44`；现有抽屉可编辑：`webui/src/views/AgentsView.vue:189-228`。关键限制：tools 只是提示词里的偏好，不是可用性/权限裁决：`core/src/agent/store.rs:572-575`。 | **产品能力缺失，不只是 UI 缺字段**：没有独立 permission policy、cache policy、quota 字段与执行期裁决。新增输入框不会自动变成权限或预算。 |
| 全链路 Trace | **部分实现** | 时间轴聚合工具、审批、编排、失败与耗时：`core/src/gateway/session_timeline.rs:109-145`；预算记录 prompt/completion/tool/steps：`core/src/agent/energy_budget.rs:411-441`、`core/src/agent/energy_budget.rs:527-568`；UI 有 RunTrace：`webui/src/components/run/RunTrace.vue:10-58`。但 `Envelope::new` 每条事件生成新的随机 trace_id：`core/src/events/envelope.rs:310-320`。 | **缺因果关联模型**：有事件流和会话时间轴，没有贯穿 turn/round/tool 的稳定 traceId/spanId/parentSpanId；也没有逐步 token 的统一 span 台账。 |
| 文件上传 | **已实现（依赖 Python 侧车在线）** | 前端 multipart POST：`webui/src/composables/chat/useChatAttachments.ts:228-243`；Rust 通配代理：`core/src/gateway/server.rs:304-310`；上传走流式超时档：`core/src/gateway/sidecar_proxy.rs:62-79`；新旧会话头都接受：`pyengine/src/opensquilla/gateway/session_key.py:14-36`。 | 不是只有界面。侧车离线时必须如实显示不可用，不能把 501 包装成上传成功；不需要为“原生 Rust”再写一套重复实现。 |
| SSE 流式输出 | **零实现（作为 Marguerite 服务端输出协议）；WebSocket 流式已实现** | 只有通用 `Envelope::to_sse/from_sse` 序列化工具：`core/src/events/envelope.rs:328-340`，生产没有 `Sse::new` 或 `text/event-stream` 路由。真实前端事件经 WS 映射：`core/src/gateway/events.rs:68-97`。 | **协议兼容缺口，不是流式能力缺口**。不应为截图相似而把 WS 重写掉；若第三方客户端必须 SSE，再增加薄适配层。 |
| MCP 协议接入 | **已实现** | URL/stdio 配置、探测、启停与工具目录：`core/src/gateway/mcp.rs:171-181`、`core/src/gateway/mcp.rs:212-241`、`core/src/gateway/mcp.rs:405-448`；MCP 工具进入真实执行注册表：`core/src/mcp/registry.rs:565-585`、`core/src/mcp/registry.rs:614-639`；完整管理界面：`webui/src/views/McpView.vue:38-100`、`webui/src/views/McpView.vue:125-147`。 | 无需为“支持 MCP”重复建设。后续只补真实 server 互操作与权限回归，不能把管理面 `plugins.mcp.list` 误当模型工具本身。 |

### 12.2 「门禁有、产品点不到」的假绿项

| 假绿项 | 真相 | 优先处理 |
|---|---|---|
| `sessions.resume` / `sessions.replay` | 后端与测试存在，抽屉按钮也存在，但按钮只 toast；不恢复工作台状态、不播放帧，用户没有获得对应结果。 | **P0：接通真实动作，或先改成准确的“读取帧”文案，禁止伪 resume/replay。** |
| SSE | `to_sse` 有 roundtrip 测试，但生产没有 SSE endpoint。 | 不宣称支持 SSE；确需兼容时再做协议适配。 |
| Agent 的 tools 列表 | UI 能编辑，数据能落盘，但执行期只是提示词偏好，不是权限集。 | 若要叫“权限”，必须接 `guard::approval_policy` 与 ToolCycle；否则改名“工具偏好”。 |
| 全链路 Trace 的 `trace_id` | 每条事件都有 ID，看似可追踪，实际每条随机，无法把同一 turn 的模型、工具、异常串起来。 | 先修因果 ID，再谈 Trace 可视化增强。 |
| MemoryHooks | 当前生产构造点不存在；已有测试只能证明直接调用时的脱敏行为。 | 先完成真实会话接线与开/关零写入证据，再记能力。 |
| PDF 容器校验 | 单测能识别伪 PDF，不等于真实交付链已经拒绝它；本轮工作树的接线尚缺新的四次生产终态证据。 | 不以单测绿宣布交付，先完成真实 runId/终态闭环。 |

### 12.3 改造顺序与影响面

| 优先级 | 改法 | 影响面与验收 |
|---|---|---|
| **P0-1 先消灭已知假绿** | 先完成 PDF 必需产物、MemoryHooks 的真实生产接线；不扩新能力。 | `completion_gate.rs` / `plan/runner.rs` / `memory/hooks.rs` 与真实会话调用点。验收必须含伪 PDF 非完成终态、hooks 开关零写入与脱敏 JSONL，不能只跑单测。 |
| **P0-2 建立因果 Trace** | 给 Envelope 增加显式继承/派生 trace 的构造方式，而不是每次随机；以现有 `session + turn_anchor + round + tool_call_id` 为关联键，把模型请求、工具调用、用量和异常写入同一时间轴。 | `events/envelope.rs`、`agent/stream_loop.rs`、`persistence/session.rs`、`gateway/session_timeline.rs`。UI 复用 `RunTrace.vue` 与 Logs/SessionInspect，不新增页面。验收：同一 turn 的模型/工具/异常共享 traceId，span 有父子关系，token 来自真实 usage。 |
| **P0-3 让 resume/replay 真产生结果** | `resume` 在现有 SessionInspectDrawer 内恢复消息帧、压缩交接和可继续状态，再跳到既有 ChatView；`replay` 在同一抽屉内做只读逐帧播放，不执行工具、不重新发送。运行中会话必须先确认，避免双 writer。 | `SessionInspectDrawer.vue`、`useSessionInspect.ts`、`session/fork.rs`。验收：不是 toast；断点恢复不重复副作用，回放期间写 RPC 为零。 |
| **P1-1 补齐助手策略而不仅是人设** | AgentRecord 增加可选 permission/cache/quota 策略（`serde(default)`，不新增既有字面量必填字段）；执行时分别映射到 `guard::approval_policy`、现有 PrefixCache/ToolCache 与 `energy_budget`。 | `agent/store.rs`、ToolCycle、缓存与预算入口、现有 `AgentsView.vue` 抽屉。验收：超限工具被真实拒绝、缓存按策略命中/旁路、配额超限停止并给出原因。 |
| **P1-2 明确 Thread 的执行现场语义** | fork 默认复制转录与上下文、开启全新工具执行现场；只有显式“带现场分支”才复制 SideGit/turn checkpoint，并先冻结父会话 writer。不得复制审批凭据或重放副作用。 | `session/fork.rs`、`session/rollback.rs`、`agent/turn_checkpoint.rs`。验收：默认 fork 不重放工具；带现场 fork 有唯一 writer 与可核对快照边界。 |
| **P2 协议兼容按需补 SSE** | 仅当外部客户端确实要求 SSE 时，在现有 WS 事件发布点加一层 `Envelope::to_sse` 适配；不重写主循环、不替换 WS。 | 网关事件出口与协议契约。验收：同一 turn 的 token/tool/done 帧与 WS 语义一致，断连可取消，不能只有 `to_sse` 单测。 |

### 12.4 明确不做

- 不为截图相似度新建 Thread、Trace、Assistant、MCP 页面或路由；全部复用 ChatView、SessionInspectDrawer、LogsView、AgentsView、McpView。
- 不把 `Envelope::to_sse` 当成 SSE 产品能力，不把随机 trace_id 当成全链路 Trace，不把 tools 文案当成权限。
- 不为“原生 Rust 文件上传”再造第二套附件库；现有侧车代理已是完整链路，重点是健康状态如实反馈。
- 不在 Trace 中默认暴露完整秘密、凭据或未脱敏工具入参；高级视图也沿用统一脱敏规则。
