# Marguerite core 人工逐文件审查与缺陷修复（进行中）

> 当前状态：进行中。本文件只登记已经取得的阅读、修改与验证证据；未执行完整测试套件，未执行 commit/push。

## 1. 范围、排除项与原始计数

审查方式为先逐文件阅读产品实现，再按实证修复；测试只用于确认修改，不以全量测试失败列表作为审查线索。

**口径：「已读 / 读完未发现问题」只表示代码阅读覆盖，不等于「已验证」。只有对应断言的新鲜执行证据才记验证结果；没有断言覆盖的结论一律标 `未验证`。0 tests、BUSY、未启动与显式跳过均不计通过。**

- `core/Cargo.toml`：1 个文件。
- `core/build.rs`：不存在，计 0。
- `core/src/**`：扣除 `gateway/**` 和 2 个编辑器临时文件后为 **585 个文件**。
- `core/tests/**`：**11 个文件**（复核 `Glob` 与 `git ls-files` 均为 11；此前记 12 为计数误差，无删除）。
- `core/benches/**`：不存在，计 0。
- 本次审查总范围：**597 个文件**。

排除项及原因：

- `core/src/gateway/**` 共 **94 个文件**：另一路审查，禁止本任务修改。
- `core/src/kb/.project_graph.rs.*.tmpdir/project_graph.rs.tmp` 与 `core/src/mode/.swarm.rs.*.tmpdir/swarm.rs.tmp` 共 **2 个文件**：编辑器临时残留，不是产品源码。
- `target/`、`node_modules/`、`.git/`、`core/marguerite_build_target/`：构建产物、依赖或版本控制数据，不属于本次产品源码。
- `core/examples/**`、根目录二进制素材、运行残留：不在用户指定范围内。

保护区只读不改：`core/src/memory/inject.rs`、`core/src/persistence/session.rs`、`core/src/tests/test_serialization.rs`。它们计入阅读范围，发现的问题只登记到跨界缺陷。

## 2. 覆盖表

| 目录 / 范围 | 文件数 | 已读 | 当前状态 |
|---|---:|---:|---|
| `core/Cargo.toml` + `core/src/*.rs` | 9 | 9 | 已读；根目录定向回归与 check 已取得 GREEN |
| `core/src/agent/**` | 37 | 37 | 审查组已回传，主会话待逐项复核验证 |
| `core/src/model/**` | 34 | 34 | 审查组已回传，主会话待逐项复核验证 |
| `core/src/memory/**` | 31 | 31 | 审查组已回传；`inject.rs` 未修改 |
| `core/src/tools/*.rs` | 37 | 37 | 审查组已回传，主会话待逐项复核验证 |
| `core/src/orchestration/**` + `core/src/plan/**` | 10 | 10 | 已修并取得定向验证；另见终态交接项 |
| `core/src/sandbox/**` | 11 | 11 | 已读并修复；定向 93 passed / 0 failed / 1 ignored |
| `core/src/doctor/**` | 9 | 9 | 已读并修 2 处；46 passed / 0 failed / 显式跳过 1 |
| `core/src/automation/**` | 10 | 10 | 已读并修复；97 passed / 0 failed / 0 ignored |
| `core/src/security/**` | 10 | 10 | 已读并修复；91 passed / 0 failed / 0 ignored |
| `core/src/context/**` | 16 | 16 | 已读并修复；最终定向 189 passed / 0 failed / 0 ignored（含同名邻接模块） |
| `core/src/events/**` | 4 | 4 | 已读并修复；最终定向 51 passed / 0 failed / 0 ignored（含 gateway::events） |
| `core/src/session/**` | 5 | 5 | 已读并修复；最终定向 147 passed / 0 failed / 0 ignored（含同名下游模块） |
| `core/src/chain/**` | 6 | 6 | 已读并修复；最新定向 50 passed / 0 failed / 0 ignored |
| `core/src/guard/**` | 16 | 16 | 已读并修复；最新定向 246 passed / 0 failed / 0 ignored（含同名 guard 模块） |
| `core/src/cli/**` | 8 | 8 | 已读并修复；cli 汇总 132 passed（含 chain::cli 4），真实入口 5 passed |
| `core/src/cache/**` | 4 | 4 | 已读并修复；最新定向 118 passed / 0 failed / 0 ignored（含同名缓存模块） |
| `core/src/rules/**` | 1 | 1 | 已读并修复；定向 15 passed / 0 failed / 0 ignored（含 intent::rules） |
| `core/src/workflow/**` | 2 | 2 | 已读并修复；14 passed / 0 failed / 0 ignored；无关任务屏障隔离缺专门并发反例 |
| `core/src/domain/**` | 2 | 2 | 已读，未需修改；10 passed / 0 failed / 0 ignored |
| `core/src/devices/**` | 4 | 4 | 已读并修复；29 passed / 0 failed / 0 ignored（含 gateway::devices） |
| `core/src/goal/**` | 2 | 2 | 已读并修复；31 passed / 0 failed / 0 ignored（含 gateway::goal） |
| `core/src/browser/**` | 5 | 5 | 已读并修复；29 passed / 0 failed / 6 ignored（真实 Chromium 用例不计通过） |
| `core/src/router/**` | 8 | 8 | 已读并修复；95 passed / 0 failed / 0 ignored（含同名路由模块） |
| `core/src/projection/**` | 1 | 1 | 已读并修复；30 passed / 0 failed / 0 ignored（含同名投影模块） |
| `core/src/recovery/**` | 1 | 1 | 已读并修复；8 passed / 0 failed / 0 ignored（含 network_recovery） |
| `core/src/persona/**` | 1 | 1 | 已读，未需修改；16 passed / 0 failed / 0 ignored（含 model::persona） |
| `core/src/vault/**` | 2 | 2 | 已读；12 passed / 0 failed / 0 ignored；新增重置回归，实现未需修改 |
| `core/src/runtime/**` | 1 | 1 | 已读；本目录无测试，运行时装配与外部模型可用性未验证 |
| `core/src/rbac/**` | 4 | 4 | 已读，未需修改；7 passed / 0 failed / 0 ignored |
| `core/src/games/**` | 4 | 4 | 已读，未需修改；30 passed / 0 failed / 0 ignored；边界见第 23 节 |
| `core/src/dev/**` | 5 | 5 | 已读并修复；6 passed / 0 failed / 0 ignored |
| `core/src/e/**` | 5 | 5 | 已读并修复；四个子模块合计 19 passed / 0 failed / 0 ignored |
| `core/src/mcp/**` | 4 | 4 | 已读并修复；93 passed / 0 failed / 0 ignored（含 gateway::mcp） |
| `core/tests/**` | 11 | 11 | 全部已读；`read_only_cli.rs` 增补真实入口回归，最新 5 passed / 0 failed |
| 其余 `core/src/**` | 277 | 0 | 待逐目录阅读 |

## 3. `plan` 已确认缺陷、修复与验证

### 3.1 并行步骤授权边界

- 原问题：显式步骤 ID 不检查硬依赖；默认并行快照会把依赖未完成的 `pending` 步骤同批执行；显式未知 ID 会被静默忽略，可能形成空批假成功。
- 修复：
  - 新增 `PLAN_STEP_DEPENDENCY_NOT_READY`，错误体包含 `requested`、逐项 `missing`、`blocked_by` 和可操作 `hint`。
  - `include_dependencies` 默认 `false`；仅在显式 `true` 时递归补齐硬依赖，并按拓扑波次执行。
  - 新增 `PLAN_PARALLEL_DEPENDENCIES_INCLUDED` 审计事件，记录原始请求、隐式纳入步骤和触发会话；审计写失败时不启动隐式步骤。
  - 新增 `PLAN_STEP_NOT_FOUND`，显式未知 ID 不再返回空批成功，且 `requested` 保留调用方原始列表。
  - 上游失败的下游不启动，独立旁支继续；未执行项不以 0ms 污染 ETA 样本。
- 硬/软依赖边界：当前模型没有软顺序标记，本轮所有 `deps` 均暂按硬依赖处理。

### 3.2 同目录其他修复

- `checkpoint.rs`：按每步最新记录恢复，后续失败会撤销历史成功，避免续跑跳过失败步骤。
- `runner.rs`：修订/并行步骤使用真实会话工作区并启用产物工具回路；产物失败进入统一收尾；长时任务仅在真实成功时 completed；JoinError 转为对应步骤失败；活跃子集运行不再提前 finalize 为 cancelled。

### 3.3 验证证据

- 新增授权边界回归：`cargo test -p marguerite-core --lib plan::tests::parallel -- --nocapture`
  - **exit 0，4 passed / 0 failed**：依赖拒绝字段齐全、显式 opt-in 拓扑补齐且审计真实落盘、无依赖正常执行、未知 ID 非空批成功。
- 既有并行回归：`cargo test -p marguerite-core --lib plan::tests::test_parallel -- --nocapture`
  - **exit 0，3 passed / 0 failed**。
- 目录收尾：`cargo check -p marguerite-core --lib`
  - **exit 0**；仅见 `gateway/chat.rs` 既有未使用函数警告，未跨界修改。

### 3.4 终态复核后交专人收口的剩余项

另一路排期询问触发了一次 `HEAD` ↔ 当前磁盘对照，确认以下不能混入本批已完成声明：

- 并行 `parallel_snapshot` 预检失败仍在 `run_plan_steps_parallel_with_options` 入口直接 `Err`，`fail_run_before_start` 尚未接到该路径；未知 ID 空批假成功已修，但「提前 Err 后 run 永久 running」仍需终态负责人处理。
- 完成门禁拒绝后，本批只补写长时任务 `fail`；`PlanRun` 与 checkpoint 在门禁前已经结算，外层 `Done` 映射未核实，四态统一未完成。
- `run_autonomous` 的 Goal 停止取消和串行/并行 dispatch 总预算 timeout 是 `HEAD` 既有能力，不算本批新增；`run_plan_revision_steps` 的 Goal 停止仍只 `break`，其串行 dispatch 仍直接 `.await`。
- `executed:true` 在 `HEAD` 已是真实结果聚合后的 `parallel_run_apply` 写入，不是仅派发即置位；离线路径标 `simulated:true`。

**这两个文件自另一路 2026-11-06 的冻结要求起正式冻结，本任务不再修改。** 冻结后验证：`cargo check -p marguerite-core --lib` exit 0；缺失修订 1/1、并行授权边界 4/4、既有并行 3/3 均通过。建议由单一终态负责人继续，避免多路互改。

## 4. 根目录回归现状

已完整阅读 `Cargo.toml`、`lib.rs`、`main.rs`、`errors.rs`、`workspace.rs`、`proc.rs`、`types.rs`、`aris_brain.rs`、`poker.rs`。

已取得 RED 证据：扑克 5 条新增回归失败、工作区普通文件文案 1 条失败、脑状态非法参数 2 条失败。四条命令均为 exit 101，汇总 `ROOT_TEST_EXIT poker=101 workspace=101 circadian=101 interact=101`。

已转绿：普通文件工作区文案、非法昼夜节律、非布尔交互参数、下注行动顺序、未开局动作、小盲全下后的自动跑板。下注顺序修复后，弃牌用例真正走到摊牌，并取得底池 `4 != 6` 的精确 RED；随后已把弃牌玩家纳入各层底池 contributors，同时保留其无获奖资格的语义。三对踢脚与非法盲注修复也已转绿，见下条。

扑克全模块复核：`cargo test -p marguerite-core --lib poker::tests -- --nocapture` **exit 0，11 passed / 0 failed**。覆盖弃牌底池守恒、三对踢脚、未开局动作拒绝、非法盲注/负 Token 拒绝、小盲全下自动跑板及既有牌型/发牌回归。

配置损坏启动：`main.rs` 不再把 `Config::load()` 错误换成默认配置；启动加载入口直接传播错误。`cargo test -p marguerite-core --bin marguerite-core corrupt_tui_config_is_an_error_not_a_default_fallback -- --nocapture` **exit 0，1 passed / 0 failed**。

根目录最终验证：`cargo check -p marguerite-core --all-targets` **exit 0**；`cargo test -p marguerite-core --test read_only_cli -- --nocapture` **exit 0，3 passed / 0 failed**。仅有 `gateway/chat.rs` 的既有未使用函数警告，未跨界修改。

已排除的误报：7 张牌内“四条 + 顺子”与“葫芦 + 顺子”无法同时成立，因此没有为该候选制造实现改动。

## 5. 跨界缺陷与待接线

- `core/src/gateway/methods.rs` 的在线 `plans.parallel.run` 目前在后台任务启动前即返回成功，且未传 `include_dependencies`。`plan` 内已经提供选择、结构化错误和审计实现，但在线入口仍需另一路做同步预检、传递参数并把结构化错误映射给 RPC 调用方。本任务未修改 gateway，不宣称在线前端已经收到该错误。
- `core/src/doctor/tests.rs` 的 `doctor_status_rpc_probe_param_flows_to_model_api_item` 虽给 `GatewayContext` 注入了 loopback mock 配置，但 `core/src/gateway/system.rs::doctor_status` 将参数命名为 `_ctx` 并完全忽略，随后调用 `Config::load()` 与 `apply_effective_model()`，所以测试和 RPC 实际诊断的是本机真实 provider，而不是调用方上下文。根因位于 gateway 保护区，本任务只读登记，未修改实现或用放宽断言的方式掩盖。
- `core/src/gateway/capability_scan.rs` 对 Windows 敏感路径只做原子口子串匹配；定向回归 `mixed_case_rules_still_match_lowercased_source` 实测 **exit 101 / 1 failed**，raw string 中的双反斜杠 `C:\\Users\\alice` 未进入 `unauthorized_paths`。需在 gateway 侧统一归一路径分隔符或同时覆盖转义形态，本任务未越权修改。
- `core/src/guard/elevated.rs::set` 现已返回 `Result` 并在落盘失败时回滚内存，但 `core/src/gateway/elevated.rs` 在线入口仍直接忽略该返回值并返回 HTTP 200。需 gateway 路把持久化失败映射为明确错误响应；在此之前，本任务不宣称在线 API 的失败语义已闭合。

## 6. 后续具名事项

以下由用户补充；当前只登记实际落盘内容与证据状态，不在定向测试前记为完成：

- `missing_revision_settles`：已复现于实现路径——`run_plan_revision_steps` 原先在修订缺失时直接 `bail!`，已创建的 run 永久 running。现新增启动前失败收口：保留取消等既有终态，否则将未启动步骤标为 blocked、run 标为 failed、写入 `terminalReason=revision_not_found` 并持久化；随后广播 PlanRun 终态和 `PLAN_REVISION_NOT_FOUND` 结构化错误。回归另断言事件与步骤终态。**GREEN：`missing_revision_settles_started_run_as_failed` 1 passed / 0 failed；库级 check exit 0。**
- `policy_get_reports`：`SandboxPolicyStore::read` 原先以 `let _ = self.save(...)` 吞掉首次默认策略落盘失败。现拆为 `try_read` 与显式错误面 `read`：RPC `policy_get` 在物化失败时返回 `ok:false / SANDBOX_POLICY_SAVE_FAILED / error`；出网执行链遇到读取或物化失败会 fail-closed，不再把内存默认值当成可信策略。全局 RPC 锁只负责串行化，策略路径每次从当前 `Config::data_dir()` 解析，避免环境隔离测试被首个单例路径污染。**GREEN：包含在 `sandbox::` 定向 93 passed / 0 failed 中。**
- `scale_contract`：实现文案「需先乘」与既有契约断言查找的「需乘」不一致；已把文案改为「需乘」，数值换算未改。**GREEN：按非 exact 测试名重跑，明确执行 1 个用例，1 passed / 0 failed / 0 ignored。** 此前 0 tests 与 BUSY exit 75 均未计通过。
- `capability_scan`：**仍 RED，1 failed / 0 passed。** 回归原文是 raw string 中的 `C:\\Users\\alice`（两个实际反斜杠），`UNAUTH_PATHS` 只有单分隔符形式，逐子串匹配无法命中。根因位于 gateway 保护区，本任务未修改；需要另一路同时覆盖单/双反斜杠或先做统一路径分隔符归一。
- `doctor_status_rpc_probe`：根因已定位为上述 gateway 跨界缺陷，本任务未改 gateway，不能记为已修复。
- `policy_store.rs::load` 对读取错误与 JSON 解析错误一律返回默认策略的问题也已处理：只有 `NotFound` 才生成默认策略；读取/解析失败返回 `SANDBOX_POLICY_READ_FAILED`，更新不再覆盖损坏文件，出网闸门在策略不可信时以 `SANDBOX_POLICY_UNAVAILABLE` fail-closed。**GREEN：两条新增回归均包含在 `sandbox::` 93 passed / 0 failed 中。**

## 7. `sandbox` 子目录审查（11/11 已读，定向 GREEN）

已读文件：`audit.rs`、`docker.rs`、`mod.rs`、`path_guard.rs`、`penetration_tests.rs`、`policy.rs`、`policy_store.rs`、`provider.rs`、`rpc.rs`、`snapshot.rs`、`whitelist.rs`。

除前述策略存储修复外，另取得并处理以下实证缺陷：

- `provider.rs`：`provision` 原先对 `extra_roots` 的 canonicalize 失败或非目录一律静默跳过，调用方声明的授权根会缺失但开通仍成功。现任一额外根不可读/非目录即整体报错；新增无效额外根回归。
- `snapshot.rs`：目录迭代使用 `filter_map(|e| e.ok())`，单个目录项读取失败会被漏出快照，却仍生成完整清单。现逐项错误带目录上下文直接中止，不再产出缺项快照。
- `snapshot.rs`：恢复前只检查原始 `root.join(rel)`，预存的 `root/link -> outside` 符号链接/目录联接可把合法相对条目写出工作区。现用既有 `canonicalize_best_effort` 解析最长已存在祖先后再做根包含检查；新增 Windows 目录联接 / Unix symlink 同一回归，并断言拒绝前外部文件不存在。

阅读后排除的候选：`path_is_within` 的词法回退单独看似不能消解 `..`，但现有命令路径调用方先经 `lexical_normalize` + 最长祖先规范化，恢复条目也由 `safe_rel_path` 拒绝 `..`，未把该孤立候选当成实际缺陷制造改动。恢复后的哈希不匹配由 gateway `restore_payload` 映射为 `ok:false`，也不属于假成功。

验证证据：`cargo check -p marguerite-core --lib` **exit 0**（仅既有 `gateway/chat.rs` 未使用函数警告）；`cargo test -p marguerite-core --lib sandbox:: -- --nocapture` **exit 0，93 passed / 0 failed / 1 ignored**。ignored 是既有 1GB 显式基准，未计入通过。新增损坏策略、出网 fail-closed、无效额外根与预存目录链接逃逸回归均包含在 93 条通过项中。

## 8. `doctor` 子目录审查（9/9 已读，定向 GREEN）

已读 `mod.rs`、`tests.rs`、`appliance.rs`、`auth_probe.rs`、`backend.rs`、`connectivity.rs`、`disk.rs`、`orphan_locks.rs`、`router_weights.rs`。

本目录只修改两处有明确错误行为的路径：

- `appliance.rs` 的数据目录探针：原实现只在系统临时目录创建 `marguerite-doctor-probe-<uuid>`，却把 `Config::data_dir()` 写成「可创建/写入」。因此真实数据目录不可写、甚至只是普通文件时，报告仍可能 OK。现改为在真实目标数据目录下创建独立 `.doctor-probe-<uuid>` 并清理；成功、写入失败、清理失败分别报告 OK / MISSING / DEGRADED。测试通过 `_at` 注入临时目录和普通文件，不写真实用户目录。
- `connectivity.rs` 的地址解析：原实现无论 scheme 是什么，未显式写端口都返回 443，所以 `http://host` 实际探测的是 **443**。现按 `http:// → 80`、`https:// → 443`、显式端口优先处理；空 host 返回 `None`。纯函数回归覆盖 HTTP 默认 80、HTTPS 默认 443、显式 18080 与空 host。

验证证据：整组命令使用唯一临时 `MARGUERITE_DATA_DIR`，结束后恢复环境并清理。`cargo test -p marguerite-core --lib doctor:: -- --skip doctor_status_rpc_probe_param_flows_to_model_api_item --nocapture` 得到 **通过 46 / 失败 0 / 显式跳过 1**；跳过的是 gateway 会忽略 loopback 配置并访问真实 provider 的 RPC 用例，**不计通过**。随后 `cargo check -p marguerite-core --lib` **exit 0**。坐标契约另按非 exact 名称执行，**1 passed / 0 failed**。

## 9. 改了什么、为什么改、改动前是什么行为

| 位置 | 改动前行为 | 为什么改 / 现在行为 |
|---|---|---|
| `workspace.rs` | 工作区路径是普通文件时，对外文案把它描述成「不存在」 | 路径存在但类型不符不是「不存在」；按实际文件类型报错，避免误导排查 |
| `aris_brain.rs` | 非法昼夜节律/交互参数可被当成成功输入 | 在边界拒绝非法参数，不让无效状态进入后续执行 |
| `main.rs` 配置加载 | `Config::load()` 失败后静默使用默认配置 | 损坏配置不再伪装成正常启动；错误直接传播 |
| `poker.rs` | 弃牌筹码漏入底池、三对踢脚错误、未开局/非法盲注可行动、小盲全下后仍要求行动 | 修正行动状态机、底池守恒和牌型比较；不可能牌型组合经复核列为误报，未制造改动 |
| `plan` | 显式步骤可绕过硬依赖或被静默空批；缺失修订入口直接 `bail!` 留下 running run | 增加结构化授权拒绝、显式 opt-in 审计、未知 ID 错误；缺失修订收为 failed 并广播。两文件现已冻结，剩余四态问题交专人 |
| `sandbox/policy_store.rs` | 默认策略落盘失败被 `let _ =` 吞掉；损坏/不可读策略被换成内存默认值 | 首次物化失败返回结构化错误；只有 NotFound 才创建默认策略，损坏策略不被更新覆盖，出网在策略不可信时 fail-closed |
| `sandbox/provider.rs` | 额外授权根不可读/非目录被静默省略，开通仍成功 | 任一声明根无效即整体报错，不静默缩减调用方声明的执行边界 |
| `sandbox/snapshot.rs` | 单项目录读取失败可漏文件仍出快照；预存目录链接可把恢复写到工作区外 | 目录项错误中止；恢复前解析最长已存在祖先并复查根包含，越界在写入前拒绝 |
| `tools/computer_use_pilot.rs` | 坐标契约文案是「需先乘」，既有断言寻找「需乘」 | 统一对外契约文案为「需乘」；坐标数值换算未改，测试结果另列 |
| `doctor/appliance.rs` | **探的是系统临时目录，报的却是 `Config::data_dir()` 可写** | 改为探真实目标数据目录；测试注入临时成功路径与普通文件失败路径，不碰真实用户目录 |
| `doctor/connectivity.rs` | `http://host` 未写端口时实际探测 **443** | 改为 HTTP 默认 **80**、HTTPS 默认 **443**，显式端口仍优先 |
| `automation/mod.rs` | 台账读取失败后继续以空历史运行，下一次 `save()` 会覆盖仍可抢救的原文件 | 读取失败立即中止本次运行，原文件保持逐字节不变 |
| `automation/autofix.rs` | LLM 已生成修复但应用器落盘失败时，仅返回 `Ok(applied=false)`，真实错误丢失 | 应用器错误直接传播；只有真实落盘成功才返回 `applied=true` |
| `automation/task_queue.rs` | 数据库未知状态被当成 `queued`，可能把损坏记录重新调度；全局恢复失败静默为 0 | 未知状态使恢复报错，不重新入队；best-effort 全局恢复失败至少留下告警 |
| `automation/long_running.rs` | 毫秒 ID 可碰撞覆盖任务；未知状态变 `pending`，坏行被 `flatten()` 跳过 | ID 改 UUID；未知状态与坏行使恢复失败，不再静默缺任务 |
| `automation/audit.rs` | 超时后 `join()` 仍等子进程自然退出；`cargo audit` 输出不可解析按 0 漏洞成功 | 超时发起进程终止并立即返回调度线程；不可解析输出降级，不宣称 0 漏洞 |
| `automation/audit.rs`（扫描输入） | 目录/源文件读取失败可被当成 0 文件通过；既有基线读取失败被默认空串并覆盖 | 读取失败统一 Failed；基线读取失败明确不覆盖原基线；合法 `count:0` 也能正确解析 |
| `security/ssrf_guard.rs` | IPv6 link-local 与 IPv4-mapped 回环/私网地址可被判为公网 | link-local 直接拒绝，mapped IPv6 递归复用 IPv4 规则 |
| `security/spotlight.rs` | `http_request` 的外部响应原样进入模型上下文 | 纳入不可信工具清单并包 `<untrusted-external>` 标记 |
| `security/command_guard.rs` | `rm --recursive --force` 不命中只识别短选项的规则 | 增加 GNU `--recursive` 等价拒绝，并覆盖两种参数顺序 |
| `security/scanner_l3.rs` | `.ssh/.aws/.gnupg` 只在写入时拒绝，读取私钥可进入模型上下文；目录名大小写可绕过 | 凭证目录读与写都拒绝，组件名统一大小写不敏感 |
| `security/os_sandbox.rs` | 内核隔离建立失败被标 `Partial`，`has_kernel_isolation()` 反为 true；注释误称 Landlock 覆盖网络 | 建立失败改 `Unsupported`；明确网络须由统一 egress 闸门处理 |
| `security/skill_scan.rs` | 手写 JSON 转义遗漏 U+0000–U+001F 中多数控制字符，可产出非法 JSONL | 改用 `serde_json` 并做全控制字符回环断言 |
| `security/exec.rs` | 读取/Join 失败可压成空输出成功；超时等待管道可二次挂起；终止失败仍固定说“进程树已终止” | 错误向上传播；超时 abort 读取任务；终止与收尸未核实就明确写未核实 |
| `context/paging.rs` | 超长消息同时生成摘要页和完整页；按字节当字符预算，折叠差值可下溢 | 超长只留摘要页；统一字符计数；只在摘要确实更短时折叠 |
| `context/cache.rs` | 每次命中新增堆节点且无界；`max_entries=0` 仍写入 | 超阈值重建有效代堆；零容量拒绝插入 |
| `context/budget.rs` | 加法可回绕成正常值，零预算 alert 为 Normal | checked_add 后保留超限事实，零预算返回 Exceeded |
| `context/compaction.rs` | policy 在等值时应压，执行层在等值时却跳过 | 统一为 `used >= trigger` 才生成计划 |
| `context/session.rs` | 迁移失败仍删旧档、回滚先消费快照、压缩未落盘仍 completed；快照计数 `+1`、reset 留旧 provider/交接状态 | 新增 `persist_checked` 用于这些成功条件路径；按磁盘实数计数；reset 清空相关状态 |
| `context/session.rs`（边界） | 工具 overhead 不随压缩下降；压缩 skipped/failed 仍 `action=compact`；无 PrefixPin 也 `unchanged=true` | overhead 按比例估算收缩；区分 compact/compact_failed/compact_skipped；无 pin 返回 null |
| `context/spool.rs` | 文件存在即视为留底成功，取回不验内容，同名坏文件可冒充原文 | 命中与取回都校验内容哈希；不匹配就重写或返回 None |
| `context/project_docs.rs` | 无 roots 仍返回 Ok；200 个长行裁剪后仍超 256KiB；固定 tmp 的读改写并发可丢进度 | 无 roots 明确报错；按真实字节再封顶；进程内串行化 + 唯一 tmp |
| `context/handoff.rs` | `a:b` 与 `a_b` 共用包文件；单包成功、latest 失败留下半状态 | 清洗/截断时追加会话哈希并保留旧文件读取回退；latest 失败回滚单包 |
| `context/continuity.rs` | 全局扫描不按项目过滤，A 项目目标/脏文件可进入 B 项目简报 | 按 SessionContext 的项目路径与规范化归属过滤 |
| `context/middle_truncate.rs` | 留底失败日志仍称“原文已留底” | 日志改为报告真实 `spooled` 状态，返回标记保留具体降级原因 |
| `context/compact_state.rs` | detached HEAD 无原因；注释称快照为 tar，实际是 JSON | 补 detached HEAD source gap；文档改为 JSON + 内容校验 |
| `context/pressure.rs` | provider 占优时 system/schema/completion 也被算进 chatTokens | provider 占优时聊天分项返回 null，不伪造分区 |
| `events/bus.rs` | 历史与发布时间分锁写入，回放可 zip 错位或漏事件 | 改为同一锁内成对保存 `(Envelope, Instant)`，并发写入保持一致 |
| `events/product.rs` | 先 LIMIT 后过滤会让非产品行挤掉事件；坏行被 `filter_map(ok)` 静默丢弃 | SQL 先过滤产品事件，逐行读取错误显式返回 |
| `session/thinking_prefs.rs` | `a:b` 与 `a_b` 共用思考偏好文件 | 清洗后的名字追加会话哈希，旧文件仍可读回 |
| `session/rollback.rs` | 后一个文件校验失败时，前一个文件已被覆盖，恢复留下半套状态 | 先验证全部内容与目标路径，再开始任何写入 |
| `chain/executor.rs` | 最终失败 `fatal=false`，后续 edit 可用错误文本覆盖源码；修复只看报告不写回 | 最终失败停止后继步骤；修复写回真实文件或唯一输出；succeeded 纳入最终护栏报告 |
| `chain/templates.rs` | 写后语法检查拿“已写入”回执而不是代码 | edit 后插入真实 read_file，再对文件正文检查 |
| `chain/builtin.rs` | 缺 content 默认空串覆盖；搜索 I/O 失败被当成未找到 | content 必填且原子写；目录/文件错误返回 IO_ERROR |
| `chain/executor.rs`（Guard） | target=syntax/semantic 不参与分派，未知语言静默按 JavaScript | 增加 check_layer 单层执行；lang 或文件扩展名缺失即报错 |
| `chain/schema.rs` | 无序 replace 可让 `$file` 截断 `$file2`，替换值还会二次展开 | 长键优先的单遍插值，变量值不再递归替换 |
| `chain/executor.rs`（并行） | fallback 的依赖不参与分组，可在前序输出前执行 | 递归检查 fallback 依赖并独占分组 |
| `guard/elevated.rs` | 提权先改内存，落盘失败仍生效，重启恢复旧提权 | set 返回 Result，同锁原子写，失败回滚旧内存；gateway 错误映射另列 |
| `guard/trust.rs` | 撤销只 upsert，重启恢复旧授权；未知 level 默认 Low | 事务全量镜像删除并重写；未知 level 恢复报错 |
| `guard/approval_policy.rs` | 绝对路径 `root/../outside` 误判根内；fs_write 漏出覆盖/越界规则 | ParentDir 拒绝并规范化路径；fs_write 纳入两类参数规则 |
| `guard/device_perms.rs` | Auto 档对需审批/物理致动也自动放行 | 仅 SafeAuto 自动允许，其余进入审批 |
| `guard/permission_matrix.rs` | 未知工具默认 ReadOnly，Ask 档可放行未知写工具 | 已知只读工具显式登记，未知工具按 HighAutonomy 进入审批；既不默认放行，也不把 read_file 等既有只读工具误升级 |
| `guard/tool_intent.rs` | `rm important.txt` 不带参数时不算高危；truncate 分类不可达 | 识别段首删除动词；truncate 纳入写工具 |
| `guard/contract.rs` | 契约注释自身和任意 if/assert 可证明覆盖 | 仅同一非注释行同时含校验关键字与条件标识符才算覆盖 |
| `guard/fact.rs` | ignore_if 扫全文会豁免其它坏调用；正确 setTimeout(fn,1000) 反被报警 | 豁免缩到命中附近；只抓数字在前的反序 setTimeout |
| `guard/semantic.rs` | member_expression/pair 的所有标识符被排除，漏报对象与值 | 只排除属性名/对象键，保留对象与值的变量引用 |
| `guard/escalation*.rs` | 超时文案用实际耗时当阈值；同 id 覆盖首次事件 | 使用配置阈值；同 id 保留首次事件 |
| `guard/repair.rs` | llm_timeout_secs 配置被固定 30s 覆盖 | 使用配置的真实超时值 |
| `cli/argv.rs` + `main.rs` | `-p/-f` 缺值与非法 `--port` 被静默忽略，可能落默认端口或交互路径 | 新增准确 usage error，退出 2；在预检写链之前早退，非法端口不再变成默认端口 |
| `cli/program.rs` 输入文件 | 显式 `-f` 文件不存在仅警告并继续，JSON 调用也可假成功 | 缺失返回 NotFound（退出 4），JSON stderr 为 `ok:false`，stdout 不混人读文本 |
| `cli/program.rs` 鉴权与状态 | AUTH_FAILED 被离线回显包装成 `ok:true / exit 0`；model tier/budget 的 `state.save()` 错误被丢弃 | 无密钥仍保留离线功能，但上游明确拒绝凭据改为 Auth（退出 3）且固定脱敏文案；两处落盘错误直接传播 |
| `cli/program.rs` 浏览器与部署 | 打开/截图失败只打印错误后 Ok；健康检查失败仍可能打印“服务已上线”并返回成功 | 浏览器错误向上传播；SSH/宝塔健康检查失败统一返回错误，回滚信息仍保留 |
| `cli/repl.rs` | `/save` 落盘失败仍显示已保存；`/sessions` 查询失败被当成空列表 | 显式保存使用 `persist_checked`，成功才显示已保存；列表存储/查询错误显式展示 |
| `cli/pipe_input.rs` | 读取线程 panic 导致通道断开时被当成正常 EOF | 未收到 EOF 的异常断开返回 I/O 错误，不再把崩溃伪装成输入结束 |
| `cache/mod.rs` LRU | 命中只更新克隆体的 `last_used_ms`，map 原条目仍按旧时间驱逐 | 命中直接写回原条目，热点在后续插入时真正按 LRU 保留 |
| `cache/mod.rs` 恢复 | 冷数据 `absorb` 绕过容量上限；多层 `from_snapshot` 丢失 stored token 基线 | 并入后统一 LRU 与 prefix_seen 上限；恢复时按条目重建 stored token |
| `cache/semantic.rs` | 规范化逐字节转 char 破坏中文等 UTF-8 文本；`runtime` 中的 `time` 可被当成易变键 | ASCII 规则仍按字节扫描，但原文按字符边界复制；易变键必须位于独立字段边界 |
| `rules/mod.rs` | 显式 id 可含 `../` / 路径分隔符，读写删可逃逸 rules 目录；名称可换行注入 frontmatter | id 只允许目录内单文件名，get/save/delete 统一校验；名称拒绝换行 |
| `rules/mod.rs` 注入 | 仅在追加前检查 6000 上限，单条长正文仍整体超限，截断标记还可继续增加长度 | 正文与截断标记共享同一字符预算，按 chars 截断且不超上限 |
| `workflow/mod.rs` | 阶段屏障调用全局 `wait_all`，无关子代理未结束会拖住当前工作流 | 改为逐个 `wait_for` 本阶段 spawn 的 id；专门并发反例仍列未验证 |
| `workflow/ralph.rs` | 无 blocker 时 `"not completed"` 也因包含 completed 被当成成功终态 | 检查 completed 前的否定上下文，否定完成继续运行，肯定完成保持原语义 |
| `devices/adapter.rs` | 默认 HA reqwest 客户端没有超时，LAN 对端不响应时请求可无限等待 | 默认客户端增加 15 秒总超时，注入式测试客户端保持不变 |
| `devices/mqtt.rs` | payload_str 注释称 lossy，非法 UTF-8 实际返回空串，报文内容被伪装成空 | 改为 `String::from_utf8_lossy`，非法字节显式变为 U+FFFD |
| `goal/mod.rs` | 毫秒目标 ID 可碰撞；SQLite 写失败仍返回成功并保留内存迁移；未知 phase 恢复成 Active | ID 加 UUID；迁移统一 commit，失败回滚内存与 armed；未知 phase 恢复报错 |
| `browser/collect.rs` | summarize 按字节截断可切坏 UTF-8；搜索无结果仍 Ok，与上层回退约定相反 | 改为 Unicode 字符计数；空结果明确报错让调用方回退 |
| `browser/mod.rs` | relay 未执行 open 已修的显式导航；二次可疑截图仍作为成功产物返回 | relay 补显式 navigate；二次空白/未渲染截图改为明确失败 |
| `browser/gateway.rs` | evaluate/a11y 把 CDP 错误吞成空结果成功；截图 width 实际填字节数 | 错误映射为 RPC 失败；width/height 取真实图像元数据，字节数另列 bytes |
| `browser/cdp.rs` | 标准 CDP boundingBox 对象被当数组，坐标恒为 0 | 支持标准 `{x,y,width,height}`，保留数组兼容 |
| `router/classify.rs` | runtime 不可用时复杂度提升把来源改回 Rule；历史可复活禁用 persona | runtime 降级不再被覆盖；禁用 persona 回退 General 并标 persona_disabled |
| `router/persona.rs` | lookup 不过滤 enabled；纯子串匹配让 hi 命中 this | lookup 只看启用项；ASCII 单词按词边界匹配 |
| `router/vision_gate.rs` | has_recent_image=true 但 turn id 缺失时返回空 ID 的复用成功 | 缺有效 turn id 一律 NeedImage |

## 10. 约束与未做事项

- 未修改版本号、门禁基线或 `scripts/hardcoded-baseline.json`。
- 未新增 `#[ignore]` / `#[allow(...)]`，未删除或放宽既有断言。
- 未运行完整测试套件或硬编码门禁；仅运行本目录定向回归、`cargo check -p marguerite-core --lib`，以及 CLI 收尾的 `cargo check -p marguerite-core --all-targets`。
- 未新建 target 目录，沿用环境既有构建目录；每次编译/测试前检查其他 `cargo` / `rustc` 进程，占用时等待。
- 未执行 `git commit` / `git push`。

## 11. `automation` 子目录审查（10/10 已读，定向 GREEN）

已读 `mod.rs`、`task_queue.rs`、`long_running.rs`、`ledger.rs`、`audit.rs`、`report.rs`、`host_board.rs`、`autofix.rs`、`cron.rs`、`builtin.rs`。

验证证据：`cargo test -p marguerite-core --lib automation:: -- --skip desktop_automation:: --nocapture` **exit 0，97 passed / 0 failed / 0 ignored**；`desktop_automation::` 是过滤名意外带入的邻接模块，显式排除且不计通过。随后 `cargo check -p marguerite-core --lib` **exit 0**。首次中间态编译错误与后续 4 条夹具/解析失败均已重跑到最终 GREEN，未混入通过计数。

已修内容见第 9 节。以下是本目录仍需交接或未验证的边界，未写成已解决：

- `HostBoard` 的全模块生产调用为 0，只有自身测试。`load_from` 对损坏 JSON 回落空看板、空 ID 用毫秒时间戳等问题仍处于**未接线、未验证**状态；未为了测试数量去改一套没有生产入口的 API。
- `TaskQueue::restore_global` 没有启动调用方；gateway `queue_list` 只读全局内存，因此“跨会话恢复”仍有接线缺口。当前只修了未知状态恢复校验与恢复失败日志，启动恢复需由 gateway/启动链负责人接通。
- `LongRunningScheduler` 的 `persist_quiet` 让 `register` 等 API 在 SQLite 写入失败时仍返回成功，仅保留内存态。它涉及“内存动作成功”与“跨会话承诺”如何统一的设计，未擅自改整套状态机；记为**未验证的持久化语义风险**。

## 12. `security` 子目录审查（10/10 已读，定向 GREEN）

已读 `exec.rs`、`ssrf_guard.rs`、`mod.rs`、`scanner_l3.rs`、`os_sandbox.rs`、`preflight.rs`、`spotlight.rs`、`skill_scan.rs`、`command_guard.rs`、`scanner_l2.rs`。

验证证据：`cargo test -p marguerite-core --lib security:: -- --nocapture` **exit 0，91 passed / 0 failed / 0 ignored**；随后 `cargo check -p marguerite-core --lib` **exit 0**。首轮两条失败（GNU 长选项参数顺序、审计环境变量隔离）均修正后重跑，不计入通过。

未扩大处理的候选：`with_extra_deny` / `with_rule` 的非法正则静默忽略、`os_sandbox` 平台应用入口、若干纯扫描 API 只有测试调用；这些属于接线与 API 设计问题，未借安全修复之名改动未使用接口。DNS rebinding 需要运行时连接层固定已验证地址，当前仅做静态记录，未宣称解决。

## 13. `chain` 子目录审查（6/6 已读，定向 GREEN）

已读 `executor.rs`、`cli.rs`、`builtin.rs`、`schema.rs`、`templates.rs`、`mod.rs`。

最新验证证据：`cargo test -p marguerite-core --lib chain:: -- --test-threads=1` **exit 0，50 passed / 0 failed / 0 ignored**；最新 `guard::` 相关族见第 16 节；随后 `cargo check -p marguerite-core --lib` **exit 0**。

本目录修复了最终失败继续执行、写后护栏拿错输入、缺 content 空写、搜索失败假未找到、变量前缀/二次插值、fallback 依赖漏分组、修复结果不写回等问题。空链 `all()` 成功属于明确的 chat 路径，未按候选制造改动。

## 14. `context` 子目录审查（16/16 已读，最终定向 GREEN）

已读并审查 `paging.rs`、`cache.rs`、`budget.rs`、`compaction.rs`、`compaction_policy.rs`、`session.rs`、`spool.rs`、`project_docs.rs`、`handoff.rs`、`continuity.rs`、`middle_truncate.rs`、`compact_state.rs`、`pressure.rs`，以及同目录其余 3 个文件。缺陷与改动原因见第 9 节。

最终验证：`cargo test -p marguerite-core --lib context:: -- --test-threads=1` **exit 0，189 passed / 0 failed / 0 ignored**。该字符串过滤同时命中 `agent::role_context` 等同名邻接模块，因此 189 不是仅 `core/src/context/**` 的独占计数。首次最终重跑为 188 passed / 1 failed，唯一失败来自新测试夹具把 `[user] 你好` 错算为 8 字符；实际为 9 字符 / 13 字节。只修正夹具 `max_chars` 与注释后完整重跑取得上述结果，未改弱产品判断或断言。

## 15. `events` 与 `session` 最终回归

- `cargo test -p marguerite-core --lib events:: -- --test-threads=1`：**exit 0，51 passed / 0 failed / 0 ignored**。过滤器同时包含 `gateway::events`；本任务只修改 `events/bus.rs` 与 `events/product.rs`，不把邻接用例计入本目录独占覆盖。
- `cargo test -p marguerite-core --lib session:: -- --test-threads=1`：**exit 0，147 passed / 0 failed / 0 ignored**。过滤器同时包含 `context::session`、保护区 `persistence::session`、collab 与 ACP session 用例；本任务在 `core/src/session/**` 的修改是 `thinking_prefs.rs` 与 `rollback.rs`，对应新增回归均实际执行并通过。保护区文件未修改。

## 16. `guard` 子目录审查（16/16 已读，最终定向 GREEN）

最终验证：`cargo test -p marguerite-core --lib guard:: -- --test-threads=1` **exit 0，246 passed / 0 failed / 0 ignored**。字符串过滤同时命中 agent/context/goal/harness/persistence/sandbox/security/tools 中带 `guard` 的模块，246 是实际命令总计，不冒充 `core/src/guard/**` 独占计数。随后 `cargo test -p marguerite-core --lib chain:: -- --test-threads=1` **50 passed / 0 failed**，`cargo check -p marguerite-core --lib` **exit 0**。

本轮两处阻断全树编译的半成品已收口：`device_perms.rs` 是测试中的类型重命名残留（`Policy` 未同步为 `DevicePermissionPolicy`）；`repair.rs` 是无 `self` 的关联函数误用 `self.config`，现改为 `&self` 方法并同步调用点，使 `llm_timeout_secs` 真正来自配置。

首次 guard 全组执行为 222 passed / 24 failed，失败未计通过。随后逐项修因：补 `setTimeout` 正则右括号转义；将已知只读工具显式登记，避免“未知工具 fail-closed”误伤 `read_file`；`truncate` 保持既有高风险 `Overwrite` 语义，新增测试改为断言 `Overwrite + high_risk + irreversible`，而非把实现降级成普通 `Write`。中间一次测试字段名 `high` 编译错误也更正为实际字段 `high_risk` 后重跑。未新增忽略、未删除或放宽断言。

库级 check 剩余两条 warning：`gateway/chat.rs:1212` 的既有未使用函数，以及 `gateway/elevated.rs:81` 忽略 `set` 的 `Result`。后者是第 5 节登记的在线失败语义缺口，本任务未越界修改。

## 17. `cli` 子目录审查（8/8 已读，定向与真实入口 GREEN）

已读 `program.rs`、`argv.rs`、`repl.rs`、`pipe_input.rs`、`dslash.rs`、`output.rs`、`route.rs`、`mod.rs`；另修改 `core/src/main.rs` 的用法错误早退和 `core/tests/read_only_cli.rs` 的真实进程回归。改动前行为与修复原因见第 9 节。

最终证据：

- `cargo test -p marguerite-core --lib cli:: -- --test-threads=1`：**exit 0，132 passed / 0 failed / 0 ignored**。其中 4 条来自 `chain::cli`，所以 `core/src/cli/**` 本身对应 128 条，未把邻接模块算成目录独占覆盖。
- 分解证据：argv 46/46、pipe_input 13/13、repl 20/20、program 37/37、dslash 4/4；output 与 route 由上述汇总命令覆盖。
- `cargo test -p marguerite-core --test read_only_cli -- --test-threads=1`：**exit 0，5 passed / 0 failed / 0 ignored**。新增用例真实启动 CLI：7 组缺值/非法参数均退出 2 且不写预检文件；显式缺失 `-f` 返回退出 4，stdout 为空，stderr 是 `ok:false / code:4` 的 JSON。
- `cargo check -p marguerite-core --all-targets`：**exit 0**。剩余 warning 仍仅为第 16 节两处 gateway 项。

中间失败均未计通过：旧“缺失文件仅警告”单测第一次按新退出码 4 结束测试体；随后改为直接验证同一 I/O 边界的 NotFound，并以真实进程集成测试覆盖退出语义。第二次 program 运行 36/1，失败来自隔离配置目录未创建；同时发现该夹具的 doctor 会访问默认 provider，已改为创建独立目录并固定回环地址后完整重跑。真实入口首轮 4/1 是外部 `RUST_LOG=info` 在 stderr 的 JSON 前加入启动日志；按“stderr 可含日志、stdout 保持业务数据”的契约固定测试日志级别后重跑，未通过删除断言掩盖。

未验证边界：未启动真实 Chromium、未执行真实 SSH/宝塔部署、未向真实 provider 发起 401 请求。浏览器错误传播与部署健康检查映射由代码审查和纯函数回归确认；鉴权分类由真实构造的 `ProviderError::from_status(401, ...)` 驱动，不能冒充在线端到端证据。`dslash` 仅修正 7/8 类陈旧注释并补强 schedule 的 kind 断言；预查的 Rust 字节截断候选未复现，现有 `ledger_truncate` 已按 `chars()`，未制造改动。

## 18. `cache` 子目录审查（4/4 已读，定向 GREEN）

已读 `mod.rs`、`semantic.rs`、`hitcache.rs`、`selfcheck.rs`。修复 LRU 命中写回、冷数据容量恢复、快照 stored token 基线、UTF-8 规范化与易变键边界，详见第 9 节。

验证：`cargo check -p marguerite-core --lib` **exit 0**；`cargo test -p marguerite-core --lib cache:: -- --test-threads=1` **exit 0，118 passed / 0 failed / 0 ignored**。该过滤包含 agent/context/gateway 的同名缓存模块，118 是实际命令总计，不是本目录独占计数。新增热点 LRU、absorb 容量、快照统计、中文与 runtime 键名回归均实际执行通过。

`selfcheck` 对 output 与 diagnostics 使用 `AND` 是既有 fail-closed 设计：任一处含确定性治理拒绝都会禁止重试，因此未为增加重试次数改成 `OR`。`hitcache` 的命名空间、TTL 与统计路径经阅读未另造修改。

## 19. `rules`、`workflow` 与 `domain` 审查

- `rules`：1/1 已读。`cargo test -p marguerite-core --lib rules:: -- --test-threads=1` **exit 0，15 passed / 0 failed / 0 ignored**（含 `intent::rules` 邻接用例）。新增目录逃逸、frontmatter 换行与 6000 字符硬上限回归均实际执行。首次删除路径的错误类型映射编译失败已修正并重跑，未计通过。
- `workflow`：2/2 已读。`cargo test -p marguerite-core --lib workflow:: -- --test-threads=1` **exit 0，14 passed / 0 failed / 0 ignored**。否定 completed 新增反例通过。阶段屏障已从全局 `wait_all` 改为本阶段 id 的 `wait_for`，但尚未构造“无关慢任务仍在运行”的专门并发反例，**该隔离行为标未验证**，不只凭阅读写成已验证。
- `domain`：2/2 已读，未需修改。`cargo test -p marguerite-core --lib domain:: -- --test-threads=1` **exit 0，10 passed / 0 failed / 0 ignored**。能力 ID 唯一性、成熟度统计和 3×3 模式映射有实际断言覆盖。
- 上述修改后 `cargo check -p marguerite-core --lib` **exit 0**，warning 仍仅为既有 gateway 两项。

## 20. `devices` 与 `goal` 审查

- `devices`：4/4 已读。`cargo test -p marguerite-core --lib devices:: -- --test-threads=1` **exit 0，29 passed / 0 failed / 0 ignored**（含 `gateway::devices` 邻接用例）。HA 默认请求增加 15 秒超时；MQTT 非法 UTF-8 lossy 反例实际执行。未向真实 HA/MQTT 发起网络请求。
- `goal`：2/2 已读。`cargo test -p marguerite-core --lib goal:: -- --test-threads=1` **exit 0，31 passed / 0 failed / 0 ignored**（含 `gateway::goal` 邻接用例）。新增同毫秒连续重建 ID 唯一性、未知 SQLite phase 拒绝、创建与暂停在数据库不可写时回滚内存/armed 的回归，均实际执行通过。
- 两目录修改后 `cargo check -p marguerite-core --lib` **exit 0**，warning 仍仅为既有 gateway 两项。

## 21. `browser` 与 `router` 审查

- `browser`：实际清单为 5/5 文件（`mod.rs`、`cdp.rs`、`collect.rs`、`control.rs`、`gateway.rs`）。`cargo test -p marguerite-core --lib browser:: -- --test-threads=1` **exit 0，29 passed / 0 failed / 6 ignored**。6 条真实 Chromium 用例显式跳过且不计通过，因此 relay 显式导航、真实截图与 CDP 会话行为没有真机端到端证据。Unicode 摘要与标准 DOM.Rect 反例已执行；网关错误映射、空搜索回退和截图失败语义经实现与编译复核。随后库级 check exit 0。
- `router`：8/8 已读。`cargo test -p marguerite-core --lib router:: -- --test-threads=1` **exit 0，95 passed / 0 failed / 0 ignored**。该过滤包含 gateway/intent/model 的同名路由模块，不是本目录独占计数。runtime 降级保持、禁用 persona 不复活、hi/this 词边界和缺 turn id 的视觉回退均有新增断言实际通过。随后库级 check exit 0。
- 两路探索代理最初只回传关键路径、未列缺陷；上述问题由主会话逐文件复核后确认并修复，未把代理的“已读”当成验证证据。

## 22. `projection`、`recovery`、`persona`、`vault` 与 `runtime` 审查

- `projection`：1/1 已读。新增反例在修复前取得 **exit 101**：损坏的持久化 JSON 被 `state_of` 的 `.ok()` 链当成无记录，`project` 从 `init` 重建并返回 `{"turns":1}`，随后覆盖原行。现 `project` 通过专有读取路径区分无记录、SQLite 错误、非法版本与损坏 JSON；同版本损坏状态返回带投影键的错误，且断言原损坏行未被覆盖。修复后 `cargo test -p marguerite-core --lib projection:: -- --test-threads=1` **exit 0，30 passed / 0 failed / 0 ignored**（含 assistant/memory 同名投影模块）。`state_of` / `view_of` 的 Option 查询签名未改，其读取错误区分能力未验证。
- `recovery`：1/1 已读，两条新增反例修复前均为 **exit 101**。其一，损坏 `recovery-index.json` 原先 `unwrap_or_default()` 成空索引，已有标签全部不可见；现解析失败带索引路径返回错误。其二，索引落盘失败原先先把标签插入内存再返回 Err，`has(label)` 仍为 true；现先克隆索引、成功落盘后再替换内存。修复后 `recovery::` **exit 0，8 passed / 0 failed / 0 ignored**（含 agent::network_recovery）。本目录恢复用例只断言 `restore_by_label` 返回 Ok，文件内容逐字节恢复未由该用例验证；索引写入的断电原子性也未验证。
- `persona`：1/1 已读，未需修改。`persona::` **exit 0，16 passed / 0 failed / 0 ignored**（含 model::persona）。模板未知变量、未闭合标记、complete 阻断和独立标记行有实际断言覆盖。
- `vault`：2/2 已读。针对 Windows 覆盖旧状态文件的候选新增二次重置回归，修复前实测即 **1 passed / 0 failed**，因此未修改实现、未把候选写成缺陷。最终 `vault::` **exit 0，12 passed / 0 failed / 0 ignored**。测试只覆盖临时配置目录内的派生、加密与重置，不证明真实用户 Vault 已初始化或外部模型可用。
- `runtime`：1/1 已读，未需修改。本目录没有测试；`heavy_runtime_status` 的静态 not_installed 清单只经编译检查，doctor/gateway 实际展示与任何 ASR、本地模型下载/推理均**未验证**。
- 本组修改后 `cargo check -p marguerite-core --lib` **exit 0**；warning 仅为既有 `gateway/chat.rs:1212` 未使用函数与 `gateway/elevated.rs:81` 忽略 Result，未越权修改。

## 23. `rbac` 与 `games` 审查

- `rbac`：4/4 已读，未需修改。`cargo test -p marguerite-core --lib rbac:: -- --test-threads=1` **exit 0，7 passed / 0 failed / 0 ignored**。Admin 精确匹配、Developer 前缀、未知方法默认拒绝、角色解析与结构化 RBAC_FORBIDDEN 有实际断言。Actor 仍是本地声明而非认证机制；本组没有验证任何非回环部署的认证边界。
- `games`：4/4 已读，未需修改。`cargo test -p marguerite-core --lib games:: -- --test-threads=1` **exit 0，30 passed / 0 failed / 0 ignored**。2048 合并/计分、井字棋终局/悔棋、贪吃蛇常规移动/增长/碰撞及三个入口有断言覆盖。
- 贪吃蛇 `new(width, height, seed)` 没有尺寸校验，`spawn_food` 使用随机重试且没有满盘分支；零/负尺寸与蛇身占满棋盘的行为没有断言，本组未构造会 panic 或阻塞的反例，均标**未验证**，不写成已确认或已修复。`step` 返回 Dead 后的后续调用语义同样未验证。

## 24. `dev` 子目录审查

- 5/5 已读。英文意图词原先逐子串匹配，新增 `show this prefix` 反例在修复前 **exit 101**：`prefix` 内的 `fix` 使其误判 Coding；同一实现还会让 `this` 命中 `hi`、`show` 命中 `how`。现 ASCII 关键词要求两侧为词边界，中文关键词保持子串匹配；独立 `fix` / `how` 仍有正向断言。
- `TemplateInput` 原有 `with_unknown_field` 只证明辅助函数会返回 InvalidField，真实 `serde_json` 输入却默认忽略未知字段；新增 JSON 反例修复前 **exit 101**。现增加 `deny_unknown_fields`，结构化输入中的 `mystery` 字段被实际拒绝。
- 最终 `cargo test -p marguerite-core --lib dev:: -- --test-threads=1` **exit 0，6 passed / 0 failed / 0 ignored**；`cargo check -p marguerite-core --lib` **exit 0**，warning 仍仅为 gateway 两项。

## 25. `e` 子目录审查

- 5/5 已读，四条新增反例修复前均为 **exit 101**：
  - `context_budget`：`used=u64::MAX`、`max=u64::MAX-1` 的比例被 f64 舍入为 1.0，硬溢出误报 OverLimit；现先用整数比较拦截 `used > max`，再计算软阈值。
  - `learning`：正无穷评分满足 `>= 0.75`，原先即使 `should_gate` 为 true，`should_promote` 仍返回 true；现晋升自身也要求评分有限，不再依赖调用方记得先查另一个函数。
  - `nlp`：NaN/无穷向量及超大有限向量的点积/范数溢出会返回 NaN；现非有限中间值和最终结果统一返回 0.0，正常向量仍保留余弦与 clamp 语义。
  - `recall`：同分命中的排序原先返回 Equal，top_k 截断受 HashMap 随机迭代顺序影响，实测前三项为 `n3,n0,n2`；现同分按 node_id 升序。
- 子模块独立验证：context_budget **5 passed**、learning **5 passed**、nlp **4 passed**、recall **5 passed**，均 **0 failed / 0 ignored**，合计 **19 passed**。`cargo check -p marguerite-core --lib` **exit 0**，warning 仍仅为 gateway 两项。
- 另一次过宽的 `e::` 过滤实际执行 1446 passed / 11 ignored，覆盖大量非本目录模块；该数不用于本目录通过计数，11 条 ignored 不计通过。真实 lgbm/ONNX/bge 推理不在本切片，未验证。

## 26. `mcp` 子目录审查

- 4/4 已读，三条新增反例修复前均为 **exit 101**：
  - 注册表先登记历史别名再检查清洗后同名碰撞，导致被拒的 `a/b` 仍映射到既有 `a_b` 并可派发原工具。现先按清洗名完成 append-only 冲突检查，只有接受注册才登记别名；反例同时断言被拒名派发失败、原名仍可用。
  - scoped 视图执行层明确不执行任何 MCP，但 `list_tools` / `catalog` / `describe_mcp_tools` 仍按白名单广告 MCP，形成“可见但不可调用”。现这些广告面只保留本地工具或返回空 MCP 列表，未新增绕过领地的远端执行。
  - 服务器 `tools/list` 原先枚举本地 + MCP 名称，却把每项 description 置空、input_schema 置 Null；MCP 名称实际又会经 `execute_local_tool` 失败。现只列出可经该服务器派发的本地工具，并返回真实描述与 schema。
- 最终 `cargo test -p marguerite-core --lib mcp:: -- --test-threads=1` **exit 0，93 passed / 0 failed / 0 ignored**（含 gateway::mcp 邻接用例）；`cargo check -p marguerite-core --lib` **exit 0**，warning 仍仅为 gateway 两项。HTTP 使用回环 mock/真实本地监听；未连接外部 MCP 服务，真实第三方 stdio 进程握手未验证。
