# 2026-11-03 监督审计台账（只读）

> 审计窗口：10:30–10:52（Asia/Shanghai）。工作区是**移动靶**：审计期间至少 20 个 `core/src/**` 文件仍在被其他会话改写（取证时最新 mtime 10:48:56），因此本台账所有结论都标注了取证时刻。
> 只读：未修改任何产品代码；未写 C/D 盘构建产物；cargo 使用独立 target `E:\mgt-audit-target`。
> 除补丁痕迹审计线自身留下 `docs/audit/2026-11-03-patch-trace-and-design-authority.md` 外，其余线**没有**在仓库内留下独立报告文件；下文「它声称」引用的是该线交付物/模块文档原文。没有报告的地方直接写「无独立报告」。

## 0. 全局阻断（先看这一条）

**当前 `marguerite-core` 编译不通过，且错误归因于审批策略矩阵线。**

独立命令：

```
$env:CARGO_TARGET_DIR='E:\mgt-audit-target'
cargo check -p marguerite-core --lib --message-format short
```

真实输出（10:43 与 10:45 两次一致）：

```
core\src\guard\approval_policy.rs:222:1: error[E0753]: expected outer doc comment
core\src\guard\approval_policy.rs:537:1: error[E0753]: expected outer doc comment
core\src\guard\approval_policy.rs:538:1: error[E0753]: expected outer doc comment
core\src\guard\approval_policy.rs:539:1: error[E0753]: expected outer doc comment
error: could not compile `marguerite-core` (lib) due to 1 previous error
CHECK5_EXIT=101
```

`rustfmt --check core/src/guard/approval_policy.rs` 独立复现同一 4 处错误（第 222 行 `//!` 出现在 item 之后，应为 `///`；第 537–539 行同类）。

**后果**：本轮所有 Rust 线的测试数字、覆盖率、clippy 结论**都无法在真实工作树上独立重跑**。下文凡写「未独立跑测试」的，都是这个原因，**不是通过**。此前 10:30–10:34 还遇到过一次 `core/src/bot/workspace.rs:50` 的括号未闭合（10:34:14 已由该线修复），说明这些线确实在边改边提交、并非稳定态。

---

## 1. 会话挖掘与主智能体宪章

**它声称**
- `master-charter.yaml` 是「供主智能体在每轮开始时读取的用户宪章」（[master-charter.yaml:6-8](file:///d:/Downloads/Marguerite/docs/persona/master-charter.yaml#L6-L8)）。
- 加载失败要 fail-closed/可读降级，不得静默；从 `docs/persona/master-charter.yaml` 读取原则、决策规则、禁止项与语言规则（[persona_charter.rs:1-17](file:///d:/Downloads/Marguerite/core/src/governance/persona_charter.rs#L1-L17)）。

**我实际看到的**
- YAML 真实存在：59,365 字节，1,169 行；独立用 PyYAML 解析得到 `principles=15 / decision_rules=17 / forbidden=10 / language_style.rules=7 / workmanship_standard=4`。
- 解析器与降级路径真实：`load`/`load_from_path`/`from_yaml_str`/`is_default_fallback` 均有实现，空文件、坏字段、缺文件都返回可读 `load_note`（[persona_charter.rs:149-175](file:///d:/Downloads/Marguerite/core/src/governance/persona_charter.rs#L149-L175)、[:286-298](file:///d:/Downloads/Marguerite/core/src/governance/persona_charter.rs#L286-L298)）。
- **但宪章没有进入 prompt，也没有参与任何决策**：`ReliabilityEngine` 只把 `charter` 存成字段，除 `charter()` getter 外无任何读取（[reliability_engine.rs:45](file:///d:/Downloads/Marguerite/core/src/governance/reliability_engine.rs#L45)、[:93](file:///d:/Downloads/Marguerite/core/src/governance/reliability_engine.rs#L93)）。唯一生产调用点在 `settle_reliability`：回合**结束后**加载并只上报条数（[orchestration/mod.rs:1360-1373](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs#L1360-L1373)），不是「每轮开始时读取」。
- 该线自己的接口文档仍写着「草案，不接线」（[loader-interface.md:3](file:///d:/Downloads/Marguerite/docs/persona/loader-interface.md#L3)）。

**独立命令与输出**
- `python -c "import yaml; ..."` → 上述 15/17/10/7/4（可复现）。
- 源码检索 `self.charter` → 仅 `reliability_engine.rs:94` 一处 getter，无决策分支。

**判定：部分真实**
（解析、降级、计数可观测是真的；「主智能体按宪章行动」不成立。）

**不符点**
- `2026-11-02-user-mind-model.md:7` 写「5 作品标准」，YAML 实际只有 4 条 `workmanship_standard`（W1–W4）；测试只断言 `principles >= 9`（[orchestration/mod.rs:5442-5444](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs#L5442-L5444)），抓不到这个计数偏差。
- YAML 说「每轮开始时读取」，代码在回合末的结算里读，时间点相反。

---

## 2. 补丁痕迹审计与设计权威基线

**它声称**
- 首跑「0 条回归、11 项未达设计目标（17 项指标，6 PASS）」；10:25 复跑「5 条回归」，且门禁拒绝把变差值写进基线（[patch-trace-and-design-authority.md:3-23](file:///d:/Downloads/Marguerite/docs/audit/2026-11-03-patch-trace-and-design-authority.md#L3-L23)）。

**我实际看到的**
- 三个交付物真实存在：41 KB 审计文档、25 KB `check-design-authority.py`、4.5 KB `design-authority-baseline.json`。
- 脚本默认档确实只拦回归，`--strict` 才把设计目标计入 FAIL（[check-design-authority.py:534](file:///d:/Downloads/Marguerite/scripts/check-design-authority.py#L534)）。

**独立命令与输出**

```
python scripts/check-design-authority.py        → DESIGN_DEFAULT_EXIT=1
[FAIL] important_count: 93 (baseline 90, target <= 0) — regressed
[FAIL] breakpoint_occurrences: 176 (baseline 174, target <= 40) — regressed
[FAIL] breakpoint_max_repeat: 31 (baseline 30, target <= 10) — regressed
[FAIL] patch_history_comments: 605 (baseline 600, baseline-only) — regressed
[FAIL] rust_non_test_let_discard: 569 (baseline 555, baseline-only) — regressed
RESULT: FAIL — 4 pass, 5 regression(s), 8 target(s) unmet
```

`--strict` 同样是 `exit 1`，多出 8 项 target unmet。与报告「5 条回归」逐项一致；其中 `patch_history_comments` 与 `rust_non_test_let_discard` 比报告 10:25 的 601/557 又涨到 605/569，是并发线继续改样式/核心造成的漂移。

**判定：真实**
（审计文档的数值可独立复现，门禁也确实会 FAIL。）

**不符点**
- 它被称为「门禁」，但 `scripts/verify.sh` 与 `.github/workflows` 中**没有任何引用**（全仓检索 `check-design-authority` 只命中脚本自身与这份审计文档）。它目前只是手工脚本，不在任何发布闸门里。

---

## 3. 编排与可靠性接进 dispatch

**它声称**
- `Orchestrator::dispatch` 顶部按 `MARGUERITE_TEAM_KERNEL` 灰度把任务交给 `SubAgentNodeExecutor` 真实执行；关闭时「不进入任何编队代码」（[team/mod.rs:5-9](file:///d:/Downloads/Marguerite/core/src/team/mod.rs#L5-L9)）。
- 终态只能由异体复核者给出 `Passed`，执行器自证不算（[bridge.rs:622-661](file:///d:/Downloads/Marguerite/core/src/team/bridge.rs#L622-L661)）。

**我实际看到的**
- 调用链完整：`dispatch → try_team_kernel`（[orchestration/mod.rs:1208-1241](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs#L1208-L1241)）→ `crate::team::execute_team` → `TeamRunner::run_async` + `SubAgentNodeExecutor`（[bridge.rs:594-608](file:///d:/Downloads/Marguerite/core/src/team/bridge.rs#L594-L608)）→ 结算写入 `team_settlement`（[orchestration/mod.rs:1269-1271](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs#L1269-L1271)）。
- 证据不是从 `NodeOutcome::Done` 反推：真实工具轨迹成功后重新 `read + sha256`，且明确标为 `executor_self_check`、**不得**标 `Passed`（[real_executor.rs:348-398](file:///d:/Downloads/Marguerite/core/src/team/real_executor.rs#L348-L398)）。这段是这轮质量最好的实现之一。
- 可靠性观测对**所有**回合都跑：非编队回合走空证据结算为 `blocked`，不会被 `verdict=pass` 冒充（[orchestration/mod.rs:1338-1354](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs#L1338-L1354)）。
- `harness` 回流也真实：只有 `write_hazard=true` 的成员分配 worktree（[harness/mod.rs:268](file:///d:/Downloads/Marguerite/core/src/harness/mod.rs#L268)、[subagent.rs:551](file:///d:/Downloads/Marguerite/core/src/harness/subagent.rs#L551)），合并走 `merge_back` 并把冲突留副本（[subagent.rs:660](file:///d:/Downloads/Marguerite/core/src/harness/subagent.rs#L660)、[worktree.rs:493](file:///d:/Downloads/Marguerite/core/src/agent/worktree.rs#L493)）。

**独立命令与输出**
- 无法跑测试：见 §0（`check5` 因审批线 E0753 失败）。
- 静态检索确认：`execute_team` 在 `dispatch` 内被调用；`merge_back` 在 harness 生产路径内被调用，非仅测试。

**判定：部分真实**
（调用链与证据纪律真实；但因外部编译阻断，未取得本次测试证据。默认 flag 关闭，属于灰度特性。）

---

## 4. 沙箱后端与工作区快照

**它声称**
- 可替换 provider + 工作区快照/恢复；`capabilities` 必须实测，不支持要带原因（[sandbox/mod.rs:382-428](file:///d:/Downloads/Marguerite/core/src/sandbox/mod.rs#L382-L428)、[:589-624](file:///d:/Downloads/Marguerite/core/src/sandbox/mod.rs#L589-L624)）。

**我实际看到的**
- provider 层真实：`LocalProcessProvider` 与 `DockerSandboxProvider` 都实现了 trait；本地后端报 `snapshot:true/restore:true`（[provider.rs:93-107](file:///d:/Downloads/Marguerite/core/src/sandbox/provider.rs#L93-L107)）；Docker 明确 `unsupported`（[docker.rs:197](file:///d:/Downloads/Marguerite/core/src/sandbox/docker.rs#L197)）。
- 快照实现真实：`create_snapshot` 落 `.tar.zst + manifest`，`restore_snapshot` 逐文件校验 sha256（[snapshot.rs:75](file:///d:/Downloads/Marguerite/core/src/sandbox/snapshot.rs#L75)、[:197](file:///d:/Downloads/Marguerite/core/src/sandbox/snapshot.rs#L197)）；单测覆盖排除目录、往返校验、篡改拒绝、1GB 基准（后者 `#[ignore]`）。
- 命令执行侧只在 **`MARGUERITE_SANDBOX_PROVIDER=local-process`** 时才走 provider，默认 `Off` 逐字节旧行为（[tools/builtin/web.rs:159-198](file:///d:/Downloads/Marguerite/core/src/tools/builtin/web.rs#L159-L198)）。
- **快照/恢复没有任何产品入口**：`gateway/sandbox.rs` 只暴露 `sandbox.status` / `sandbox.provider.capabilities`（[gateway/sandbox.rs:90-105](file:///d:/Downloads/Marguerite/core/src/gateway/sandbox.rs#L90-L105)），没有 snapshot/restore RPC；全仓检索 `provider.snapshot(` / `provider.restore(` 只在 trait 实现与测试里出现，**零生产调用点**。

**独立命令与输出**
- 检索 `\.snapshot\(|\.restore\(|create_snapshot\(|restore_snapshot\(` → 生产调用点 0；仅定义/测试。
- 无法跑快照测试（§0 编译阻断）。

**判定：伪完成**
（后端库与单测是真的，但「工作区快照/回滚」作为可交付能力没有调用路径；RPC 还把 `snapshot/restore` 报告为 `true`。）

**不符点**
- `sandbox.provider.capabilities` 对用户说 `snapshot:true, restore:true`，但没有任何命令能触发它——能力声明与可执行面不一致。

---

## 5. 审批策略矩阵

**它声称**
- 把「要不要弹审批卡」收口成三层规则表（工具 → 参数模式 → 无人值守），`deny > ask > allow`，未命中默认 `ask`；无人值守只升级不降级（[approval_policy.rs:1-23](file:///d:/Downloads/Marguerite/core/src/guard/approval_policy.rs#L1-L23)）。

**我实际看到的**
- 规则表是实质实现：只读/普通写/删除终止/桌面远程三组工具规则，加参数层「覆盖/永久删除/批量/破坏性命令/越界路径」，共数百条工具名；无人值守白名单是精确名而非 `classify_tool` 兜底（[approval_policy.rs:225-250](file:///d:/Downloads/Marguerite/core/src/guard/approval_policy.rs#L225-L250)、[default_rules:541](file:///d:/Downloads/Marguerite/core/src/guard/approval_policy.rs#L541)）。
- 执行前判定真的接在工具回路：`suspend_with_risk` 先 `global().evaluate(&input)`，`Deny` 直接拒绝、`Allow` 放行、`Ask` 才挂审批（[tool_cycle.rs:1029-1092](file:///d:/Downloads/Marguerite/core/src/agent/tool_cycle.rs#L1029-L1092)）。
- 多 pending 重构已扩散到 `guard/gateway.rs`（+491/−155）、`approval_registry.rs`、`plan/runner.rs`、`gateway/devices.rs`、`chain/executor.rs`、`gateway/content_moderation.rs`、`team/real_executor.rs`。
- **这条线自己把 crate 编译打断了**：4 处 `//!` 放在 item 之后（E0753），真实工作树 10:45 仍无法编译。

**独立命令与输出**
- `rustfmt --check core/src/guard/approval_policy.rs` → `E0753` at 222/537/538/539，exit 1。
- `cargo check -p marguerite-core --lib` → exit 101。
- 未能跑任何 `guard::approval_policy` 测试（编译阻断）。

**判定：部分真实**
（规则与执行前判定是真的；但当前不可编译、不可测，且把类型迁移风险外溢到 6+ 文件。）

**不符点**
- 文件文档声称「规则表可枚举、可解释」，但此刻连语法都不能通过；任何「审批矩阵已验收」的说法都不成立。

---

## 6. 独立调度与回合级断点续跑

**它声称**
- 调度循环「不依赖对话回合」，启动即补跑、到点即触发（[runner.rs:1-26](file:///d:/Downloads/Marguerite/core/src/schedule/runner.rs#L1-L26)）。
- `chat.retry` 真正重新执行失败轮次；`TurnAttempt` 落库供审计（[chat.rs:1058-1065](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L1058-L1065)、[session.rs:55-70](file:///d:/Downloads/Marguerite/core/src/persistence/session.rs#L55-L70)）。

**我实际看到的**
- 独立调度是真的：`server.rs:361` 启动 `schedule::runner::spawn_default`；`run_loop` 启动补跑 + 到点扫描，投递带 `(reminder_id, next_fire_ms)` 幂等键，事件为 `schedule.due` / `schedule.missed`（[runner.rs:154-208](file:///d:/Downloads/Marguerite/core/src/schedule/runner.rs#L154-L208)）。
- 但它**只发提醒事件**，不执行 bot 的 routine/任务：`publish_delivery` 只 `bus.publish(Status)`（[runner.rs:64-107](file:///d:/Downloads/Marguerite/core/src/schedule/runner.rs#L64-L107)）；`schedule` 没有 Routine 类型，只有 Reminder。
- **回合级断点续跑没有实现**：`TurnAttempt` 只有 `session_id/client_request_id/attempt/task_id/status/error/request_id/started/finished`（[session.rs:57-70](file:///d:/Downloads/Marguerite/core/src/persistence/session.rs#L57-L70)），没有 pending tool call、没有副作用序号、没有 transcript checkpoint。`chat.retry` 是把最后一条未回答的用户消息重新塞回 `send`（[chat.rs:1143-1161](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L1143-L1161)），即「从头重跑」，不是「从断点继续」。`stream_loop.rs` 全文检索 `checkpoint|resume|pending_tool` 无命中；`agent/task_checkpoint.rs` 是既有长任务模块，本线未改。

**独立命令与输出**
- 源码检索：`stream_loop.rs` 无 checkpoint/resume；`TurnAttempt` 字段无续跑所需状态。
- 无法跑 schedule/session 测试（§0）。

**判定：部分真实**
（独立调度=真实；回合级断点续跑=不存在。）

**不符点**
- 若把「chat.retry + 尝试审计」当成「断点续跑」交付，属名不副实：重启后只能重放整轮，不能恢复已完成的工具副作用。

---

## 7. 复用优先前置检查（invocation_policy / codeintel）

**它声称**
- UI 生成/新建组件类技能执行前必须先检索复用清单；查空才允许新建，有命中默认复用（[invocation_policy.rs:8-15](file:///d:/Downloads/Marguerite/core/src/skills/invocation_policy.rs#L8-L15)）。

**我实际看到的**
- 判定规则完整：无证据 → `REUSE_SEARCH_REQUIRED`；命中 0 → 允许新建并留痕；有命中且未声明 → 拦；`new` 无理由 → 拦；无用户明确要求 → 拦（[invocation_policy.rs:148-232](file:///d:/Downloads/Marguerite/core/src/skills/invocation_policy.rs#L148-L232)）。
- 真的接在 `use_skill` 执行前：先 `reuse_snapshot`，再 `evaluate_reuse`，再 `reuse_record_decision`；清单不可用或留痕失败都 fail-closed 拒绝执行（[skill_tools.rs:200-256](file:///d:/Downloads/Marguerite/core/src/tools/skill_tools.rs#L200-L256)）。
- `reuse_search` 作为模型工具注册（[skill_tools.rs:273-300](file:///d:/Downloads/Marguerite/core/src/tools/skill_tools.rs#L273-L300)），`code.reuse.*` RPC 在协议与 dispatch 表里都有（[methods.rs:3110-3113](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs#L3110-L3113)）。
- codeintel 侧还修了一个真实缺陷：Windows verbatim 路径的 `?` 进 SQLite 文件名导致索引库打不开，现用「白名单 + SHA-256 前缀」并加回归测试（[index.rs:212-290](file:///d:/Downloads/Marguerite/core/src/codeintel/index.rs#L212-L290)）。

**独立命令与输出**
- 无法跑测试（§0）。
- 静态检索确认 `use_skill` 有生产调用点，非仅 RPC。

**判定：部分真实**
（主链路真实且 fail-closed；但缺本次测试证据，且同模块的「四象限可见性」只有测试、无生产调用点。）

**不符点**
- `SkillSurface` / `InvocationPolicy::allows` / `filter` 全仓仅测试使用，技能目录与菜单并未按它过滤——四象限能力是「写了但没读取点」。

---

## 8. 对话页视觉重做

**它声称**
- 以 `chat-surface-v2` 重做对话画布，浮层统一走 `layers.css` token（[chat-surface-v2.css:1-10](file:///d:/Downloads/Marguerite/webui/src/styles/chat-surface-v2.css#L1-L10)）。

**我实际看到的**
- 真实接入：`ChatView.vue` 根节点改为 `chat chat-surface-v2`（[ChatView.vue:4](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L4)），`main.ts` 依次导入 `layers.css` / `chat-surface-v2.css` / `shell-a11y.css`；新增 `layers.ts` 与 32 条层级契约测试。
- 前后截图是真实 PNG（非占位），我在审计中直接查看：新版消息有角色头（你/助手 + 头像）、正文限宽 612、气泡与 composer 不再互相压盖；旧版正文 980 宽、composer 覆盖内容。
- 指标文件可读：1440×900 下 `maxTextWidthPx 980→612`、`visibleRows 1→2`、`inkFillRatio 0.79→0.383`、`shell height 738→458`；1024×550 下 `shell 416→299`。

**独立命令与输出**

```
node node_modules/vitest/vitest.mjs run src/styles/layers.contract.test.ts
→ ✓ 32 tests passed
```

（同批还跑了 media-edit model 5 条与 UpdateDialog 4 条，合计 41 passed，exit 0。）

**判定：真实**
（截图、指标、token 接线与契约测试都可独立复现。）

**不符点**
- 这条线与「设计权威基线」直接冲突：新样式层新增了第三套字号（`--chat-content-size:15px`）和 900/768 断点，审计门禁的 5 条回归里 `important_count / breakpoint_occurrences / breakpoint_max_repeat` 正是被这类并发样式改动推高的。两条线需要合并验收标准，不能各做各的。

---

## 9. 对话式剪辑（ffmpeg 出片）

**它声称**
- 真实 ffprobe + ffmpeg 场景切点、分段渲染、版本链与回滚；状态全部来自 `.marguerite/media-edit/<project>/project.json`（[media_edit.rs:1-20](file:///d:/Downloads/Marguerite/core/src/tools/media_edit.rs#L1-L20)、[gateway/media_edit.rs:1-9](file:///d:/Downloads/Marguerite/core/src/gateway/media_edit.rs#L1-L9)）。

**我实际看到的**
- 工具接入真实：`media` 工具把 `EDIT_ACTIONS` 分派给 `media_edit::dispatch`（[tools/media.rs:1297-1298](file:///d:/Downloads/Marguerite/core/src/tools/media.rs#L1297-L1298)）；`media.edit.state` / `media.edit.rollback` 在协议与 dispatch 双登记（[methods.rs:849-852](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs#L849-L852)、[:2853-2854](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs#L2853-L2854)）。
- 前端接入真实：`ChatView.vue` 导入并渲染 `MediaEditPanel`（[ChatView.vue:325-327](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L325-L327)、[:1071](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L1071)）。
- 真实出片证据：`artifacts/media-edit-demo/manual-seg.mp4` 155,906 字节，ffprobe 显示 `h264 640×360 24fps + aac，duration=7.000000`；同目录有 3 段 clip、60 秒 music bed、SRT。

**独立命令与输出**

```
ffprobe manual-seg.mp4 → streams h264 640x360 24/1, aac; format duration 7.000000, size 155906
```

- 但**默认测试不覆盖真实出片**：唯一真实 ffmpeg 端到端用例被 `#[ignore]`（[media_edit.rs:2854-2856](file:///d:/Downloads/Marguerite/core/src/tools/media_edit.rs#L2854-L2856)），默认 `cargo test` 不会跑它。
- 演示工作区里**没有 `project.json`**（全仓 `**/.marguerite/media-edit/**/project.json` 检索 0 命中），而 `media.edit.state` 只从该文件读状态；也就是说这份演示产物无法在版本/回滚面板里被看到。

**判定：部分真实**
（ffmpeg 产物与代码链路真实；版本状态证据缺失，真实端到端测试默认被跳过。）

**不符点**
- `manual-seg.mp4` 能播，但没有 `project.json`，`media.edit.state` 对这份演示返回 `project:null`；「计划/时间线/版本/耗时/SHA 全部来自项目文件」的演示证据链断了。

---

## 10. bot 一等实体与记忆隔离

**它声称**
- bot 归属落到 `sessions/long_term_memory/short_term/experience/reminders` 的 `agent_id`；检索按 `RecallScope` 隔离；每个 bot 有独立工作区（[bot/mod.rs:1-12](file:///d:/Downloads/Marguerite/core/src/bot/mod.rs#L1-L12)）。

**我实际看到的**
- 检索隔离真实且接在对话回路：`consolidate_runtime_memory` 先解析 owner，再用 `consolidate_in_scope` / `store_session_scoped` 写入（[chat.rs:1530-1598](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L1530-L1598)）；召回时 `agent_scope` 传给 long_term/short_term/experience 三路（[chat.rs:2045-2151](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L2045-L2151)）。
- 数据层真实：`long_term_memory` 插入写 `agent_id`（[long_term.rs:288-289](file:///d:/Downloads/Marguerite/core/src/memory/long_term.rs#L288-L289)），short_term（[short_term.rs:433-435](file:///d:/Downloads/Marguerite/core/src/memory/short_term.rs#L433-L435)），experience 唯一键收紧为 `(agent_id, signature)`（[experience.rs:278-288](file:///d:/Downloads/Marguerite/core/src/memory/experience.rs#L278-L288)）。
- 会话归属真实：`bind_agent` 幂等、跨 bot 抢归属拒绝、`ensure_agent_session` 建行绑定；cron 注册时会检查 `cron.agent_scope_conflict`（[session.rs:1393-1489](file:///d:/Downloads/Marguerite/core/src/persistence/session.rs#L1393-L1489)、[methods.rs:2146-2159](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs#L2146-L2159)）。
- 工作区隔离真实：白名单 + `safe_resolve` 双层校验，拒绝 `../`、绝对路径、盘符/ADS、Windows 保留名（[workspace.rs:28-99](file:///d:/Downloads/Marguerite/core/src/bot/workspace.rs#L28-L99)）。
- 但**没有 Bot 实体本身**：`BotRecord` 只出现在模块注释里（[bot/mod.rs:4](file:///d:/Downloads/Marguerite/core/src/bot/mod.rs#L4)），全仓无 Bot CRUD/注册表；bot 身份仍依赖既有的 `agent/store.rs`。调度器也只发提醒，不执行 routine（见 §6）。

**独立命令与输出**
- 检索 `BotRecord|struct Bot|bot_registry` → 仅一处注释，无实现。
- 检索 `provider` 无关；本线无法跑测试（§0）。

**判定：部分真实**
（记忆/会话/工作区隔离真实且接线；「一等实体」缺实体模型与 routine 执行。）

**不符点**
- 「BotRecord + workspaces/<bot>」是注释里的借鉴描述，不是已实现的数据实体；把它当成「bot 一等实体完成」会高估。

---

## 11. 自更新四条故障路径

**它声称**
- 更新链路 `check_for_updates → update_preflight → download_update → install_downloaded_update → update_recovery_state`；失败给重试、安装包路径、回滚、诊断导出（[UpdateDialog.vue:12-20](file:///d:/Downloads/Marguerite/webui/src/components/UpdateDialog.vue#L12-L20)）。

**我实际看到的**
- 后端不是空壳：6 个 Tauri command 全部注册（`update_preflight`/`download_update`/`install_downloaded_update`/`update_recovery_state`/`rollback_update`/`export_diagnostics_bundle`，[lib.rs:3119](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L3119)、[:3200](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L3200)、[:3389](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L3389)、[:3583](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L3583)、[:3646](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L3646)、[:3775](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L3775)）；preflight 真读 updater、磁盘、写权限、网关版本与运行任务（[:3116-3170](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L3116-L3170)）；pending 标记用 tmp+rename 原子写。
- UI 状态保护真实：`updateStatePreservation.ts` 快照主题/布局并恢复缺失项。

**独立命令与输出**

```
node node_modules/vitest/vitest.mjs run src/components/UpdateDialog.test.ts
→ ✓ 4 tests passed (exit 0)
```

但读测试本体可确认：`getTauriInvoke` 被 `vi.mock`，`desktopInvoke()` 用 switch 返回**写死的** `update_preflight`/`download_update`/`install_downloaded_update`/`export_diagnostics_bundle` 结果（[UpdateDialog.test.ts:5-64](file:///d:/Downloads/Marguerite/webui/src/components/UpdateDialog.test.ts#L5-L64)）。4 条「故障路径」绿的是**前端状态机**，没有一条真的触发磁盘不足、下载失败、安装权限拒绝。

**判定：部分真实**
（后端命令与前端状态机真实；四条故障路径只有 mock 级验证。）

**不符点**
- 要求的 `docs/audit/2026-11-03-update-failure-paths.md` **不存在**（10:47 复查仍为 False）；仓库内只有 `artifacts/update-reliability-2026-11-02/update-failure-paths.log`（1.5 KB）记录 4 条 mock 测试通过。若报告称「四条故障路径已真实验证」，不成立。

---

## 汇总

| 判定 | 数量 | 线 |
|---|---|---|
| 真实 | 2 | 补丁痕迹/设计权威基线；对话页视觉重做 |
| 部分真实 | 8 | 宪章；编排可靠性；审批矩阵；独立调度/续跑；复用优先；对话式剪辑；bot 实体；自更新 |
| 伪完成 | 1 | 沙箱后端与工作区快照（能力有声明、产品无入口） |
| 无法验证 | 0 | —— |

> 说明：没有一条线被记为「真实」却缺独立执行证据；两条「真实」都跑了可复现命令（设计门禁 exit 1 / 32 条层级契约测试 exit 0）。其余各线因 §0 的 crate 编译阻断，只能做静态调用链核验，故不升级为「真实」。

## 最该立刻叫停或返工的 3 项

1. **审批策略矩阵：先停下扩散，修平编译再谈验收。**
   真实工作树在 10:41–10:49 一直有 4 处 E0753，`cargo check` exit 101；同时 `ApprovalGate` 多 pending 重构已波及 `plan/runner.rs`、`devices.rs`、`content_moderation.rs`、`chain/executor.rs`、`team/real_executor.rs` 等 6+ 文件。Why：它让**所有** Rust 线的「测试通过/clippy 通过」都无法被独立验证，是本轮唯一的全局阻断。

2. **沙箱工作区快照：能力声明与执行面不一致，必须补入口或降级声明。**
   `provider.rs` 报 `snapshot:true/restore:true`，`sandbox.provider.capabilities` RPC 原样透出，但全仓没有 `provider.snapshot()` / `provider.restore()` 的生产调用点，也没有 snapshot/restore RPC。Why：这是用户会直接读到的「支持」，实际点不到；属于边界不诚实。

3. **回合级断点续跑：当前是「从头重试」，不是「断点续跑」。**
   `TurnAttempt` 无 pending tool call/副作用序号/transcript checkpoint；`chat.retry` 只是把最后一条未回答消息重新 `send`。Why：长任务重启后会重放副作用，和目标能力相反；要么补 checkpoint，要么改名并从「续跑」交付里撤下。

（次优先：宪章只计数不约束、对话页新层与设计权威门禁互相打架，二者应在下一轮统一验收口径。）

## 最典型的「报告说通过但实际不成立」实证

**沙箱能力报告说 `snapshot/restore = true`，实际没有任何可达路径。**

证据链：
- 声明：[provider.rs:106-107](file:///d:/Downloads/Marguerite/core/src/sandbox/provider.rs#L106-L107) `snapshot: true, restore: true`；[gateway/sandbox.rs:90-105](file:///d:/Downloads/Marguerite/core/src/gateway/sandbox.rs#L90-L105) 把同一份 capabilities 作为 `sandbox.provider.capabilities` 返回给前端。
- 实际：`snapshot.rs` 与 `provider.rs` 里确有实现和单测，但全仓检索 `provider.snapshot(` / `provider.restore(` **零生产调用点**；`gateway/sandbox.rs` 没有 snapshot/restore 方法；`media.edit` 等 RPC 也不调用它。
- 结论：这是「有实现、有测试、有 RPC 声明，但没有执行路径」的幽灵能力——按本轮审计口径判 **伪完成**，不能按「工作区快照已支持」记账。
