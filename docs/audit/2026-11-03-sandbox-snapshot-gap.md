# 沙箱后端抽象与工作区快照：现状与缺口矩阵

- 盘点时间：2026-11-03 23:06（Asia/Shanghai）
- 范围：`core/src/sandbox/`，并只读追踪其真实执行/RPC 调用点；未改 `memory`、`guard`、`context`、`harness_evo`、`lib.rs`、前端。
- 并发状态：`sandbox/` 中 `provider.rs`、`snapshot.rs`、`docker.rs`、`path_guard.rs` 等本身是未提交新增/修改文件，不能把它们当作本轮新作，也不能覆盖其他写者。

## 一句话结论

**后端抽象与快照都不是空白，本轮不应重复造 trait 或快照实现。** 当前有一个可执行的 `local-process` provider、一个只探测且明确不可用的 Docker provider、一套已注册 RPC 的 tar+zstd 文件快照，以及另一套会话级 SideGit 快照；真正缺口是：默认执行路径不启用 provider、两套命令护栏语义不同、部分 UI 网络/写策略只有类型与持久化而没有执行消费、Windows 没有内核隔离，以及 `sandbox::snapshot` 不是“整目录精确回滚”。

## 实现到底有几种

| 实现 | 真实机制与边界 | 证据 |
|---|---|---|
| 旧版 `Sandbox` + `ProcessRunner` | argv 白名单三分法、git 子命令复核、解释器内联拦截、cwd 包含检查、模式门控、超时与输出截断、JSONL 审计。`ProcessRunner` 只是普通 `tokio::process::Command`，不是 OS 隔离。 | [mod.rs:116-164](../../core/src/sandbox/mod.rs#L116-L164)、[mod.rs:213-305](../../core/src/sandbox/mod.rs#L213-L305)、[whitelist.rs:155-258](../../core/src/sandbox/whitelist.rs#L155-L258) |
| `LocalProcessProvider` | 实现统一 `SandboxProvider`；`CommandGuard` 正则拒绝 + cwd/命令路径静态守卫 + 环境变量白名单 + 超时杀进程树 + 输出截断。明确 `isolated=false`，动态构造路径无法静态证明。 | [provider.rs:46-85](../../core/src/sandbox/provider.rs#L46-L85)、[provider.rs:88-180](../../core/src/sandbox/provider.rs#L88-L180)、[exec.rs:181-238](../../core/src/security/exec.rs#L181-L238) |
| `DockerSandboxProvider` | 只探测 `docker --version`；即使探测到 Docker，执行、快照、恢复、销毁也全部返回 `unsupported`，不是可用容器后端。 | [docker.rs:58-126](../../core/src/sandbox/docker.rs#L58-L126)、[docker.rs:146-188](../../core/src/sandbox/docker.rs#L146-L188)、[docker.rs:197-238](../../core/src/sandbox/docker.rs#L197-L238) |
| 相邻的 `security::OsSandbox`（不属于 `SandboxProvider`） | Linux 有 Landlock、macOS 有 Seatbelt；Windows 返回 `Unsupported`。本仓检索不到 `apply_for_current_platform` 的生产调用点，只有定义与测试，不能算作已接入执行链的第三种 provider。 | [os_sandbox.rs:74-80](../../core/src/security/os_sandbox.rs#L74-L80)、[os_sandbox.rs:83-239](../../core/src/security/os_sandbox.rs#L83-L239) |

## 缺口矩阵

| 能力 | 现在有没有 | 证据位置 | 缺什么 | 风险 |
|---|---|---|---|---|
| 后端 trait / 动态分派 | **有**：`SandboxProvider` 覆盖能力、开通、执行、快照、恢复、销毁；`SandboxScope` 持有 `Arc<dyn SandboxProvider>`。 | [mod.rs:589-632](../../core/src/sandbox/mod.rs#L589-L632) | 无需再加最小 trait。 | 重复抽象只会让并发改动与语义更分散。 |
| 后端配置选择 | **有但默认关闭**：`off/local/docker`；未知值回退 `off` 并告警。 | [provider.rs:183-246](../../core/src/sandbox/provider.rs#L183-L246)、[web.rs:163-202](../../core/src/tools/builtin/web.rs#L163-L202) | 只有显式 `MARGUERITE_SANDBOX_PROVIDER=local-process` 才进入 provider；默认 shell 仍走旧 `exec_with`。 | 把“实现了 provider”误报成“所有命令已被新后端保护”。 |
| 本地进程 cwd 限制 | **有**：legacy 与 provider 各有实现；provider 会 canonicalize cwd 并限定允许根。 | [mod.rs:296-302](../../core/src/sandbox/mod.rs#L296-L302)、[path_guard.rs:28-41](../../core/src/sandbox/path_guard.rs#L28-L41) | 只约束进程工作目录不等于约束所有写路径，需与命令路径守卫一起评估。 | 单独依赖 cwd 可被 `..`、绝对路径、链接跳转绕过。 |
| 命令文本写路径守卫 | **有（provider 开启时）**：解析路径字面量、词法归一、最长已存在祖先 canonicalize；拒绝越界、盘符相对、动态 `%/$/反引号` 路径。 | [path_guard.rs:43-90](../../core/src/sandbox/path_guard.rs#L43-L90)、[path_guard.rs:230-293](../../core/src/sandbox/path_guard.rs#L230-L293)、[provider.rs:58-76](../../core/src/sandbox/provider.rs#L58-L76) | 运行时计算路径、脚本内部间接写入、其他文件工具不在此静态文本边界内。 | 不是内核写隔离；不能宣称“任何越界写都会被拦截”。 |
| 命令白名单 / 写命令门控 | **有，但两套语义未统一**：legacy 默认未知命令拒绝并区分只读/写；provider 使用 `CommandGuard` 高危正则表，没有 legacy 的默认未知拒绝和模式门控。 | [whitelist.rs:19-167](../../core/src/sandbox/whitelist.rs#L19-L167)、[mod.rs:262-339](../../core/src/sandbox/mod.rs#L262-L339)、[command_guard.rs:17-96](../../core/src/security/command_guard.rs#L17-L96) | 需要明确哪套是权威语义，再做兼容映射；不能简单互换。 | 开启 provider 后命令允许集发生变化，可能放宽旧白名单边界。 |
| 环境变量白名单 | **有（provider 开启时）**：`env_clear` 后只注入白名单变量。 | [mod.rs:455-480](../../core/src/sandbox/mod.rs#L455-L480)、[exec.rs:189-198](../../core/src/security/exec.rs#L189-L198) | 默认 legacy 路径 `None` 时继承完整环境。 | 默认路径仍可能把密钥/令牌暴露给子进程。 |
| 超时杀进程树 / 输出截断 | **有**：超时调用 `kill_process_tree`，stdout/stderr 有界读取。 | [exec.rs:181-238](../../core/src/security/exec.rs#L181-L238)、[provider.rs:493-510](../../core/src/sandbox/provider.rs#L493-L510) | 属于资源控制，不是文件系统或网络隔离。 | 不能把超时/截断包装成沙箱隔离。 |
| 子进程数量上限 | **只有字段，没有强制执行**：`max_children` 仅定义与默认值，仓内无其他消费点。 | [mod.rs:57-76](../../core/src/sandbox/mod.rs#L57-L76) | 缺真实进程配额或 Job Object/ cgroup 等机制。 | fork 炸弹不能靠该字段被挡住。 |
| UI 网络总开关、禁写路径、审批前缀、禁用运行时 | **类型与持久化有，执行消费未找到**：`to_typed` 能读出这些值，但 `security::exec` 只调用 `CommandGuard` 与可选 provider；仓内没有 `security::exec_policy` 实现。 | [policy.rs:229-270](../../core/src/sandbox/policy.rs#L229-L270)、[policy_store.rs:75-151](../../core/src/sandbox/policy_store.rs#L75-L151)、[exec.rs:137-175](../../core/src/security/exec.rs#L137-L175) | `policy.rs`/`policy_store.rs` 顶部声称已接线的 `exec_policy`、`effective_with_mode`、`install_from_store` 当前不存在，只有注释引用。 | **高**：界面看似可收紧，实际命令可能不遵守；注释与代码漂移会制造假安全感。 |
| OS 网络/文件隔离 | **Windows 没有；Linux/macOS 有独立实现但未接入 provider 执行链**。 | [os_sandbox.rs:98-151](../../core/src/security/os_sandbox.rs#L98-L151)、[os_sandbox.rs:173-204](../../core/src/security/os_sandbox.rs#L173-L204)、[os_sandbox.rs:211-245](../../core/src/security/os_sandbox.rs#L211-L245) | 缺 Windows Job Object/AppContainer；也缺统一执行前的生产调用证据。 | **高**：本地进程后端无法阻止动态越界写或任意出网。 |
| Docker 隔离 | **没有可用实现**，只有诚实的 unsupported 探测桩。 | [docker.rs:128-238](../../core/src/sandbox/docker.rs#L128-L238) | 缺镜像、挂载、网络、资源限制、生命周期与真实隔离验证。 | 不能把 `detected=true` 当成可执行或已隔离。 |
| legacy 沙箱 RPC 服务 | **处理器有，服务生产调用点未找到**：支持 stdio/HTTP `ping/exec` 与 token；`serve_stdio`/`serve_http` 只有定义。 | [rpc.rs:18-99](../../core/src/sandbox/rpc.rs#L18-L99)、[rpc.rs:110-207](../../core/src/sandbox/rpc.rs#L110-L207) | 若计划作为独立 sidecar 使用，需真实启动入口与部署接线。 | “有 RPC 文件”不等于“线上有服务”。 |
| 审计 | **legacy `Sandbox::execute` 有；终端模块另有用点**。provider 的 `exec_checked` 不经过该 `AuditSink`。 | [mod.rs:213-260](../../core/src/sandbox/mod.rs#L213-L260)、[audit.rs:39-74](../../core/src/sandbox/audit.rs#L39-L74)、[provider.rs:51-85](../../core/src/sandbox/provider.rs#L51-L85) | 统一后端执行审计尚未收口；审计写失败还被刻意忽略。 | 切换后端后难以用同一本账核对 allow/deny。 |
| 可恢复快照：单目录/工作区普通文件 | **有**：递归扫描普通文件，写 `.tar.zst` 与 manifest，逐文件 sha256；恢复前校验清单和归档，恢复后逐文件复核。 | [snapshot.rs:71-191](../../core/src/sandbox/snapshot.rs#L71-L191)、[snapshot.rs:193-290](../../core/src/sandbox/snapshot.rs#L193-L290) | 无新实现必要；本轮只需补“改坏后恢复”验证证据。 | 不能扩展声称为 Git/系统状态快照。 |
| 快照恢复粒度：精确整目录 | **不完整**：恢复归档内文件，但不删除快照后新增文件；空目录不进入文件清单；symlink 被跳过；权限/mtime 被规范为 0644/0。 | [snapshot.rs:115-138](../../core/src/sandbox/snapshot.rs#L115-L138)、[snapshot.rs:231-289](../../core/src/sandbox/snapshot.rs#L231-L289)、[snapshot.rs:332-397](../../core/src/sandbox/snapshot.rs#L332-L397) | 若需求是“目录回到完全相同状态”，需删除额外文件、保留目录/元数据并定义链接策略。 | 恢复后仍留新文件，不能称为整目录精确回滚。 |
| 快照完整性 | **有哈希校验，但扫描错误容忍不完整**：`read_dir` 的逐项错误被 `filter_map(|e| e.ok())` 丢弃。 | [snapshot.rs:332-396](../../core/src/sandbox/snapshot.rs#L332-L396) | 缺扫描失败即失败或不完整标记；创建后也未重新校验归档内字节与扫描时哈希的一致性。 | 源文件并发变化或枚举错误可能产生不可用/不完整快照。 |
| Git 状态快照 | **这套 provider 快照没有**：`.git` 默认排除，恢复也不管理 HEAD/index/refs。 | [mod.rs:35-55](../../core/src/sandbox/mod.rs#L35-L55)、[snapshot.rs:58-69](../../core/src/sandbox/snapshot.rs#L58-L69) | 若需要 Git 状态必须另定义，不可把文件 tar 当 Git 快照。 | 恢复文件不代表恢复提交、暂存区或分支状态。 |
| 会话级 SideGit 回滚 | **另有一套真实实现**：增量 tar、逐文件 hash、恢复覆盖、删除额外文件；支持非 Git 工作区，但也排除 `.git`，不是 Git 数据库快照。 | [rollback.rs:1-84](../../core/src/session/rollback.rs#L1-L84)、[rollback.rs:131-220](../../core/src/session/rollback.rs#L131-L220)、[rollback.rs:223-301](../../core/src/session/rollback.rs#L223-L301)、[rollback.rs:442-446](../../core/src/session/rollback.rs#L442-L446) | 与 `sandbox::snapshot` 语义不同，需要选择权威入口，而不是再写第三套。 | 两套“快照”名称相近但恢复语义不同，容易误用。 |
| 命令前后 `WorkspaceSnapshot` | **有但只是差分元数据**：路径→mtime/ns+bytes，用于登记产物，不保存文件内容，不能恢复。 | [file_change.rs:513-588](../../core/src/tools/file_change.rs#L513-L588)、[web.rs:154-158](../../core/src/tools/builtin/web.rs#L154-L158) | 不应与可恢复快照混称。 | 同名容易造成“已经能回滚”的误判。 |
| 快照 RPC 产品入口 | **已接线**：create/restore 在 async-only、Rust 本地前缀与 async dispatch 三处登记；有经过 gateway handler 的往返测试。 | [sandbox.rs:136-241](../../core/src/gateway/sandbox.rs#L136-L241)、[methods.rs:378-381](../../core/src/gateway/methods.rs#L378-L381)、[methods.rs:505-508](../../core/src/gateway/methods.rs#L505-L508)、[methods.rs:998-1005](../../core/src/gateway/methods.rs#L998-L1005) | 本轮证据是 handler 级，不是外部进程经真实 WebSocket/token 的端到端证据。 | 旧审计中“没有 RPC”的结论已过期，不能继续引用。 |

## 已有测试与本轮新鲜证据

在本轮任何代码改动前执行：

```powershell
$env:CARGO_TARGET_DIR='E:\cargo-target'
cargo test -p marguerite-core --lib sandbox:: -- --test-threads=1
```

结果：`BASELINE_TEST_EXIT=0`，`82 passed; 0 failed; 1 ignored; 5335 filtered out`。其中真实跑过：

- `sandbox::snapshot::tests::roundtrip_restore_verifies_every_sha256`
- `sandbox::snapshot::tests::restore_rejects_tampered_archive`
- `sandbox::provider::tests::out_of_workspace_writes_are_rejected`
- `gateway::sandbox::tests::snapshot_rpc_roundtrip_through_gateway_handlers`

`bench_1gb_snapshot_restore` 为 `ignored`，**不算通过，本轮也未运行 1GB 基准**。

另执行：

```powershell
cargo test -p marguerite-core --lib session::rollback::tests -- --test-threads=1
```

结果：`SIDEGIT_TEST_EXIT=0`，`13 passed; 0 failed`。其中 `test_non_git_workspace` 已覆盖“文件修改后恢复原内容”，`test_restore_deletes_new_files` 已覆盖 SideGit 的额外文件删除。

日志：`E:\agent-work\sandbox-snapshot\baseline-tests.log`、`E:\agent-work\sandbox-snapshot\sidegit-tests.log`。

## 第二步的最小一刀决策

**不新增生产抽象，不重写快照。** 两个条件（“抽象缺失”/“快照缺失”）均不成立；现有实现已覆盖用户要求的最小形状，且这些文件正处并发未提交状态。此时新增一层只会制造第二真相。

本轮只做可验证的一刀：在 `sandbox/snapshot.rs` 增加一个针对现有实现的“快照后改坏多个文件 → restore → 原字节恢复”的回归测试，不改恢复行为；另做一次临时反例变异，证明路径守卫测试确实会红，再恢复源码并复绿。最终若编译或测试暴露其他写者模块错误，只记录，不越界修复。

## 第三步：实际验证证据

### 新增回归测试

- 测试名：`sandbox::snapshot::tests::restore_reverts_corrupted_files_to_original_bytes`，位于 [snapshot.rs:609-645](../../core/src/sandbox/snapshot.rs#L609-L645)。
- 新增前：该测试不存在；已有 `roundtrip_restore_verifies_every_sha256` 覆盖“删除工作区后恢复”，不直接覆盖“原地改坏后恢复”。
- 修后精确测试输出：`running 1 test` → 本测试 `ok` → `1 passed; 0 failed; 5421 filtered out`，`NEW_RESTORE_TEST_EXIT=0`。
- 模块级命令：`cargo test -p marguerite-core --lib sandbox::snapshot::tests -- --test-threads=1`。
- 模块级结果：`6 passed; 0 failed; 1 ignored`，`SNAPSHOT_MODULE_TEST_EXIT=0`。被忽略的是既有 1GB 基准，不计入通过。
- 日志：`E:\agent-work\sandbox-snapshot\new-restore-test.log`、`E:\agent-work\sandbox-snapshot\snapshot-module-tests.log`。

### 反例：故意让路径守卫失效

1. 临时在 `path_guard::within_any` 加入仅测试进程环境变量触发的 `return true`，不放宽任何断言。
2. 运行 `sandbox::path_guard::tests::relative_escape_is_rejected`：输出 `called Result::unwrap_err() on an Ok value: ()`，`0 passed; 1 failed`，`COUNTEREXAMPLE_RED_EXIT=101`。这证明测试确实能抓住“拦不住”。
3. 立即删除临时代码；`path_guard.rs` 的 SHA256 由变异前 `17D0600140115163ECB7F799DEC0F823160797FCFD9F07D2588B53A362FCD68D` 恢复为同一值。
4. 同一测试复跑：`1 passed; 0 failed`，`COUNTEREXAMPLE_RESTORED_GREEN_EXIT=0`。
- 日志：`E:\agent-work\sandbox-snapshot\counterexample-red.log`、`E:\agent-work\sandbox-snapshot\counterexample-restored-green.log`。

### 编译与额外复跑

- 指定命令 `CARGO_TARGET_DIR=E:\cargo-target cargo check -p marguerite-core --lib`：`CARGO_CHECK_LIB_EXIT=0`。
- 编译有 1 条既有警告：`core/src/context/compaction.rs:168` 的 `owns` 未使用；该文件属于禁止触碰的 `context`，本轮未修改，不能声称“零警告”。
- 额外复跑整个 `sandbox::` 测试簇：`82 passed; 1 failed; 1 ignored`，`FINAL_SANDBOX_TEST_EXIT=101`。失败是既有 `sandbox::provider::tests::timeout_is_enforced_by_provider`：测试里的裸 `ping` 在当前机器解析为 `C:\Python314\Scripts\ping.py`，抛 `OSError: illegal IP address string passed to inet_aton` 后以 exit 1 返回，未形成测试预期的超时。`Get-Command ping -All` / `where.exe ping` 同时证实 `ping.py` 排在 `C:\Windows\System32\PING.EXE` 前。本轮没有改这个既有测试或放宽其断言，因此**不能声称整个沙箱测试簇全绿**。
- 日志：`E:\agent-work\sandbox-snapshot\cargo-check-lib.log`、`E:\agent-work\sandbox-snapshot\final-sandbox-tests.log`。

## 明确不在本轮落地的事项

- 把 UI 网络/写策略接入 `security::exec`：会触及 `security`、网关安装点与模式链，超过 `core/src/sandbox/` 边界。
- 统一 legacy 白名单与 `CommandGuard`：是行为变更，不是“无行为变化包装”。
- 实现 Docker、Windows Job Object/AppContainer、精确目录回滚或 Git 状态快照：都不是最小一刀。
- 修改其他快照/检查点子系统：避免把 SideGit、任务 checkpoint、命令差分元数据混成一层。
