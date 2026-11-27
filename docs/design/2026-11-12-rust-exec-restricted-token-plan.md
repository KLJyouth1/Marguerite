# Rust `exec` 受限令牌方案（只出方案，不改 `core/src/**`）

> 日期：2026-11-12　范围：`core/src/security/exec.rs` 的 Windows spawn 路径
> 约束：本轮零代码改动；凡未实测的判断标「未验证」并写清依据到哪一步。

---

## 0. 结论（先给判断，再给论证）

1. **选路线 A**：`CreateRestrictedToken` → `CreateProcessAsUserW`，失败回退 `CreateProcessWithTokenW`。
   理由不是「理论上更好」，而是**这个仓库里已经有一份跑在生产上的同款实现**：
   [windows_default_runner.py:3159-3170](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L3159-L3170)
   建受限令牌，[windows_default_runner.py:3236-3292](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L3236-L3292)
   先 `CreateProcessAsUserW`、失败再 `CreateProcessWithTokenW`，把两次 Win32 错误都带进异常文本。
   Rust 侧照抄语义即可，不需要从零试错。
2. **路线 A 只买得到「写隔离 + 去特权」，买不到网络隔离**。所以按你的口径（限制到文件**或**网络即可置 true），
   我建议置 true 时**必须同时新增 `rustExecIsolatedScope:"file-write"`**；只要 scope 缺省或写着
   `file+network` 才代表全隔离。否则前端/文档只看到 `isolated:true`，会把它读成「什么都被关住了」。
3. **网络这一步不要顺手做**。本仓库里唯一被验证过的断网模型是「独立离线账户 SID + 防火墙/WFP」
   （见设计文档 §7 的实测），它会让命令**默认不能出网**——`npm install`、`cargo fetch`、`pip` 全断。
   这是产品决策，不是代码技巧，应单独一项、单独签字。

---

## 1. 现状：重写之前必须逐条保住的语义

`exec_direct` 现在把语义全部押在 `tokio::process::Command` 上，具体分布：

| # | 语义 | 现在由谁保证 | 位置 |
|---|---|---|---|
| 1 | 命令行 quoting（含 `-File "带 空格 的路径"`） | std 的 Windows 参数转义 | [exec.rs:313-315](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L313-L315)、[exec.rs:438-445](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L438-L445) |
| 2 | 环境块（继承 / `env_clear` + 白名单 / 补 PATH、PATHEXT） | std 构造 UTF-16 环境块 | [exec.rs:189-198](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L189-L198)、[exec.rs:456-481](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L456-L481) |
| 3 | stdout/stderr 管道、stdin 置空 | `Stdio::piped()` / `Stdio::null()` | [exec.rs:183-188](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L183-L188) |
| 4 | 有界读取 + 截断标记 | `read_capped`（tokio `AsyncRead`） | [exec.rs:537-563](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L537-L563) |
| 5 | 异步等待 / 退出码 | `child.wait()` → `status.code().unwrap_or(-1)` | [exec.rs:225-241](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L225-L241) |
| 6 | 超时 + 整树终止（Job Object 优先，`taskkill /T` 兜底） | 我们自己的 `ExecJob` + `kill_tree_sync` | [exec.rs:243-274](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L243-L274)、[exec.rs:610-634](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L610-L634) |
| 7 | 取消（future 被 drop）也要杀整树 | `ProcessTreeGuard::drop` + `kill_on_drop` | [exec.rs:575-604](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L575-L604) |
| 8 | `CREATE_NO_WINDOW` | `creation_flags(0x08000000)` | [exec.rs:199-202](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L199-L202) |
| 9 | 工作目录 / 错误语义（`failed to spawn ...`） | `current_dir` + `spawn()` 的 `io::Error` | [exec.rs:184](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L184)、[exec.rs:206-208](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L206-L208) |
| 10 | 控制台输出解码（UTF-8 严格 → OEM 代码页） | 与 spawn 无关，保留 | [exec.rs:489-534](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L489-L534) |

**第 10 条不受影响**；第 5–7 条已经由我们自己的 Job Object 承担一半，重写时只需要把「进程句柄」换来源。

---

## 2. 两条路线：逐项说「换掉之后行为还保不保得住」

### 路线 A：`CreateRestrictedToken` + `CreateProcessAsUserW`（推荐）

调用链：开当前进程令牌 → `CreateRestrictedToken(DISABLE_MAX_PRIVILEGE | LUA_TOKEN | WRITE_RESTRICTED, 限制 SID 列表)`
→ 设令牌默认 DACL → `CreatePipe`×3 → `CreateProcessAsUserW(CREATE_SUSPENDED|CREATE_UNICODE_ENVIRONMENT|CREATE_NO_WINDOW)`
→ `AssignProcessToJobObject` → `ResumeThread` → 阻塞读管道 → `WaitForSingleObject`。

| 项 | 换掉之后怎么做 | 行为保不保得住 |
|---|---|---|
| 命令行 quoting | 自己实现 `append_arg`（MSVC 规则：含空格/制表/引号才加引号；引号前反斜杠翻倍；结尾反斜杠翻倍），再交给 `lpCommandLine` | **能保住，但这是最容易出错的一项**。std 的实现被 `powershell_file_invocation_survives_quoting` 实际依赖；必须用「同一 argv → 同一命令行字符串」的金丝雀矩阵证明逐字节一致，不接受「看起来一样」 |
| 环境块 | 自己拼 `KEY=VALUE\0...\0\0`（UTF-16），大小写不敏感去重，保留 `=C:` 这类特殊项；`CREATE_UNICODE_ENVIRONMENT` 必须带 | 能保住；`env_clear` / 白名单 / `ensure_cmd_environment` 的组合语义要按现有顺序复刻（先 clear，再 envs，再补 PATH/PATHEXT） |
| stdio 管道 | `CreatePipe` ×3，父端 `SetHandleInformation(PIPE_NONINHERITABLE)`，`bInheritHandles=TRUE`，`STARTF_USESTDHANDLES`；stdin 用 `CreateFileW("NUL")` 而不是管道 | 能保住；stdout/stderr 本来就是两根独立管道，**今天也没有交错保序**，所以不存在「退化」 |
| 异步等待 | `WaitForSingleObject(hProcess, INFINITE)` 放 `spawn_blocking`；退出码 `GetExitCodeProcess` | 能保住；注意 `TerminateJobObject(code=1)` 的退出码与今天 `taskkill` 路径一致（都是非 0），`code().unwrap_or(-1)` 的语义要照抄 |
| 超时与整树终止 | **完全不动**：仍用 `ExecJob::terminate()` / `kill_tree_sync`，只是 spawn 改成 `CREATE_SUSPENDED`，先入 Job 再 `ResumeThread` | **比今天更强**：今天 spawn→assign 之间有一瞬孙进程游离窗口；改成挂起创建后窗口消失。这是本方案唯一一处「行为变化」，方向是收紧 |
| 取消 / drop | `kill_on_drop` 没了，必须自己实现 `Drop`：`TerminateJobObject` + `TerminateProcess` + 关句柄 | 能保住，且可做到比 tokio 更强（tokio 只保直接子进程） |
| 创建标志 | 现在 1 个（`CREATE_NO_WINDOW`）→ 变成 3 个（+`CREATE_SUSPENDED`、`+CREATE_UNICODE_ENVIRONMENT`），`ResumeThread` 兜底 | 能保住；**若 `ResumeThread` 失败必须视为 spawn 失败并杀进程**，否则会留下挂起僵尸 |
| 工作目录 | `lpCurrentDirectory`（必须绝对路径） | 能保住；std 在相对路径/不存在目录上的报错文案要手工对齐 |
| 错误语义 | Win32 错误码 → `std::io::Error::from_raw_os_error`，再包成 `anyhow!("failed to spawn ...")` | 能保住；需要把 `ERROR_FILE_NOT_FOUND`（程序不存在）、`ERROR_ACCESS_DENIED`（令牌/权限）分开，别都糊成一句 |
| Unix 分支 | 不动，继续用 `tokio::process::Command` + `process_group(0)` | 不受影响 |

### 路线 B：`CreateProcessW` + `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES`（AppContainer）

同样的 spawn 重写（quoting / 环境块 / 管道 / 等待 / 取消**全部一样要写**），额外多出：

| 额外项 | 说明 | 代价 |
|---|---|---|
| AppContainer 配置 | `CreateAppContainerProfile` / `DeriveAppContainerSidFromAppContainerName`，`STARTUPINFOEX` + 属性列表 | 需要额外生命周期管理；profile 创建是否需要提权**未验证** |
| 文件访问 | 默认**不能读**用户目录，必须对工作区、解释器目录、临时目录逐个 `AddAccessAllowedAce` 授予 AppContainer SID | 这是产品级破坏：`npm`/`cargo` 会读写 `%LOCALAPPDATA%`、`%USERPROFILE%\.cargo`，不授权就全红；逐个授权等于把「沙箱」变成「授权清单维护」 |
| 网络 | 不授予 `internetClient` 即默认断网（Windows 侧强制） | 这正是它比 A 强的地方，也是它破坏 `npm install` 的地方 |
| 注册表 | 无 HKCU 常规访问 | 项目里不少工具读 HKCU 配置，会静默退化 |

**判断**：B 是「真隔离」，但它把「在用户工作区里跑开发命令」这件事本身变成了例外清单。
在没想清楚「哪些命令允许出网、哪些目录允许写」之前上 B，结果一定是大面积功能坏掉后被迫加白名单，
最后既没隔离也没体验。所以 B 不是本轮的推荐，作为 A 之后的独立选项保留。

### 为什么不是「两条都做」

它们共用 90% 的重写量（quoting / 环境块 / 管道 / 等待 / 取消），差异只在「令牌怎么来」。
先把共用部分做成一层可替换的 spawner（Step 1），之后再选令牌来源，成本最低；反过来先选路线再写，会把共用层写死。

---

## 3. 受限令牌到底限制什么、不限制什么

依据是**本仓库生产实现**，不是二手博客：

- 令牌构造：[windows_default_runner.py:27-30](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L27-L30)
  使用 `DISABLE_MAX_PRIVILEGE | LUA_TOKEN | WRITE_RESTRICTED`；
- 限制 SID 只有 `S-1-1-0`（Everyone）：[windows_default_runner.py:104-105](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L104-L105)；
- 收尾：设令牌默认 DACL + 打开 `SeChangeNotifyPrivilege`：[windows_default_runner.py:2701-2709](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L2701-L2709)。

| 能力 | 受限令牌（A） | 依据 |
|---|---|---|
| **写文件**（写/删/改 ACL） | **限制**：`WRITE_RESTRICTED` 让写操作要求目标 ACL 授予「写受限」SID；普通用户文件默认不授予 → 写被拒 | 生产实现 + Win32 语义；本机对抗实验**未验证**（本轮只出文档） |
| 写注册表 | **限制**（同一套写受限检查） | 同上 |
| **读文件** | **不限制**：限制 SID 含 Everyone，普通 ACL 的读取照样通过 | 由 [runner:104-105](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L104-L105) 直接推出 |
| **网络** | **完全不限制**：TCP 连接不查令牌 | pyengine 的断网来自独立离线账户 SID + 防火墙/WFP，不是令牌 |
| 提权 | **限制**：`LUA_TOKEN` 去掉管理员组，`DISABLE_MAX_PRIVILEGE` 去高权特权 | 由令牌标志直接推出 |
| 新建对象默认权限 | 收紧到令牌默认 DACL 里的 SID 列表 | [runner:2701-2709](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L2701-L2709) |
| 进程数 / 内存 / 树终止 | **与令牌无关**：那是 Job Object | [core/src/sandbox/job.rs](file:///d:/Downloads/Marguerite/core/src/sandbox/job.rs) |

**结论与字段口径（建议，等你拍板）**

| 字段 | 含义 | A 落地后 |
|---|---|---|
| `rustExecContainment` | 现有：`job-object` / `process-group` | 不变 |
| `rustExecWriteConfined` | 新增：越界写入被拒，有红/绿对抗用例 | `true` |
| `rustExecIsolated` | 按你的口径：文件**或**网络被真正限制即可 true | 可以置 `true` |
| `rustExecIsolatedScope` | 新增：`file-write` / `file+network` | `"file-write"` |

如果你认为「读用户文件仍然随便读」就不算「限制到文件」，那就 **A 阶段只置 `rustExecWriteConfined:true`，
`rustExecIsolated` 继续 `false`**，等 Step 3 网络隔离再一起翻。这条是口径问题，我按你的裁决执行。

---

## 4. 现有调用方清单

### 4.1 直接受影响（共享 `exec.rs` 实现，重写即改行为）

| 调用点 | 位置 | 说明 |
|---|---|---|
| `exec_with` → `exec_direct` | [exec.rs:141-144](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L141-L144) | 兼容入口 |
| `exec_with_scoped(None)` → `exec_direct` | [exec.rs:173-174](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L173-L174) | 开关关闭态 |
| `sandboxed_exec` | [exec.rs:128-135](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L128-L135) | 兼容入口 |
| `LocalProcessProvider::exec_checked` → `exec_direct` | [provider.rs:53-85](file:///d:/Downloads/Marguerite/core/src/sandbox/provider.rs#L53-L85) | provider 打开态 |
| 通用命令工具（`MARGUERITE_SANDBOX_PROVIDER` 开关） | [tools/builtin/web.rs:154-204](file:///d:/Downloads/Marguerite/core/src/tools/builtin/web.rs#L154-L204) | 真实用户命令的主要入口 |
| 电脑操作工具里的 shell 调用 | [tools/computer_use.rs:271](file:///d:/Downloads/Marguerite/core/src/tools/computer_use.rs#L271) | `sandboxed_exec` |

### 4.2 间接受影响（只共享杀树/进程树守卫）

| 调用点 | 位置 | 影响 |
|---|---|---|
| `harness::dsh_plugin_host` | [dsh_plugin_host.rs:23](file:///d:/Downloads/Marguerite/core/src/harness/dsh_plugin_host.rs#L23)、[:234](file:///d:/Downloads/Marguerite/core/src/harness/dsh_plugin_host.rs#L234) | 用 `ProcessTreeGuard`，不共享 spawn；`Drop` 语义改了就一起变 |

### 4.3 不受影响，但同属「裸奔面」（独立 spawn，本次不碰，必须在能力报告里区分）

| 分组 | 代表位置 |
|---|---|
| Python 侧车 | [pyengine/sidecar.rs:1524](file:///d:/Downloads/Marguerite/core/src/pyengine/sidecar.rs#L1524)、[:1625](file:///d:/Downloads/Marguerite/core/src/pyengine/sidecar.rs#L1625) |
| 浏览器 | [browser/mod.rs:306](file:///d:/Downloads/Marguerite/core/src/browser/mod.rs#L306)、[:705](file:///d:/Downloads/Marguerite/core/src/browser/mod.rs#L705) |
| MCP / 插件宿主 | [mcp/host.rs:422](file:///d:/Downloads/Marguerite/core/src/mcp/host.rs#L422)、[plugins/mcp_launch.rs:198](file:///d:/Downloads/Marguerite/core/src/plugins/mcp_launch.rs#L198)、[harness/dispatch.rs:448](file:///d:/Downloads/Marguerite/core/src/harness/dispatch.rs#L448) |
| 终端后端（native / WSL / Docker） | [terminal/backend.rs:274](file:///d:/Downloads/Marguerite/core/src/terminal/backend.rs#L274)、[:302](file:///d:/Downloads/Marguerite/core/src/terminal/backend.rs#L302)、[:333](file:///d:/Downloads/Marguerite/core/src/terminal/backend.rs#L333)、[terminal/mod.rs:274](file:///d:/Downloads/Marguerite/core/src/terminal/mod.rs#L274) |
| 终端沙箱执行器（另一份 spawn） | [sandbox/mod.rs:145-186](file:///d:/Downloads/Marguerite/core/src/sandbox/mod.rs#L145-L186)（`ProcessRunner`，`Sandbox` 默认注入，[:200](file:///d:/Downloads/Marguerite/core/src/sandbox/mod.rs#L200)） |
| Git 相关 | [agent/worktree.rs:893](file:///d:/Downloads/Marguerite/core/src/agent/worktree.rs#L893)、[harness/checkpoint.rs:273](file:///d:/Downloads/Marguerite/core/src/harness/checkpoint.rs#L273)、[review/apply.rs:165](file:///d:/Downloads/Marguerite/core/src/review/apply.rs#L165)、[context/continuity.rs:348](file:///d:/Downloads/Marguerite/core/src/context/continuity.rs#L348) |
| 工具/媒体 | [tools/code.rs:77](file:///d:/Downloads/Marguerite/core/src/tools/code.rs#L77)、[tools/audio.rs:260](file:///d:/Downloads/Marguerite/core/src/tools/audio.rs#L260)、[tools/web_video.rs:608](file:///d:/Downloads/Marguerite/core/src/tools/web_video.rs#L608) |
| 测试/治理/部署 | [chain/builtin.rs:351](file:///d:/Downloads/Marguerite/core/src/chain/builtin.rs#L351)、[governance/verifier.rs:166](file:///d:/Downloads/Marguerite/core/src/governance/verifier.rs#L166)、[governance/completion_gate.rs:116](file:///d:/Downloads/Marguerite/core/src/governance/completion_gate.rs#L116)、[deploy/ssh/transport.rs:54](file:///d:/Downloads/Marguerite/core/src/deploy/ssh/transport.rs#L54) |
| 模型/环境/诊断 | [gateway/local_models.rs:924](file:///d:/Downloads/Marguerite/core/src/gateway/local_models.rs#L924)、[gateway/packs.rs:227](file:///d:/Downloads/Marguerite/core/src/gateway/packs.rs#L227)、[doctor/backend.rs:55](file:///d:/Downloads/Marguerite/core/src/doctor/backend.rs#L55)、[sandbox/runtime.rs:481](file:///d:/Downloads/Marguerite/core/src/sandbox/runtime.rs#L481)（`run_capture` 探针） |
| 审计 / 子代理 | [automation/audit.rs:113](file:///d:/Downloads/Marguerite/core/src/automation/audit.rs#L113)、[harness/subagent.rs:1052](file:///d:/Downloads/Marguerite/core/src/harness/subagent.rs#L1052)（git） |
| 打开外部程序 | [gateway/open_path.rs:143](file:///d:/Downloads/Marguerite/core/src/gateway/open_path.rs#L143)、[gateway/workspace.rs:202](file:///d:/Downloads/Marguerite/core/src/gateway/workspace.rs#L202)、[miniapp/scaffold.rs:231](file:///d:/Downloads/Marguerite/core/src/miniapp/scaffold.rs#L231) |

**这一节是「不许吹」的依据**：即使 Step 2 完成，能力报告也只能说「Rust 受控执行路径」，
不能说「所有 Rust 子进程」。`terminal/backend.rs` 与 `sandbox/mod.rs:145` 这两处尤其要盯，
它们和 `exec.rs` 做的是同一件事（shell 执行），却是另一份实现——属于本次范围的**已知遗漏**。

---

## 5. 回归风险与测试改判据

现有测试在 [exec.rs:657-1027](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L657-L1027)，判据只能「等价或更严」：

| 测试 | 现判据 | 重写后判据 | 是否放宽 |
|---|---|---|---|
| `read_capped_propagates_read_failures` | 读失败必须冒泡 | 适配层必须同样冒泡（不许把阻塞读错误吞成空串） | 否 |
| `aborting_exec_kills_the_whole_process_tree` | abort 后孙进程不得写 marker | 同判据；改成挂起创建 + Job 入队后更严：marker 不得出现，且 `TerminateJobObject` 返回值需为真 | 更严 |
| `runs_benign_command` | `echo hello` 输出/退出码 | 逐字节一致 | 否 |
| `powershell_file_invocation_survives_quoting` | 带空格路径经 argv 直连成功 | 同判据 + 新增「std 与新 spawner 生成的命令行字符串逐字节相等」断言 | 更严 |
| `compound_commands_stay_on_cmd` | 纯函数判定 | 不变 | 否 |
| `respects_requested_cwd` | cwd 生效 | 同判据（改由 `lpCurrentDirectory` 提供） | 否 |
| `truncates_oversized_output_but_keeps_exit_code` | `truncated=true` 且 ≤ 上限 | 同判据（适配层不许把 8KB 读块变小） | 否 |
| `times_out_long_running` | 错误文本含 `timed out` | 同文本，且要求含 `process tree terminated` | 更严 |
| `provider_switch_off_is_identical_and_on_tightens` | 开关关闭逐字段一致 | 同判据 + 环境块字符串逐字节相等 | 更严 |
| `job_object_terminates_assigned_child`（[job.rs](file:///d:/Downloads/Marguerite/core/src/sandbox/job.rs)） | 作业内子进程被终止 | 不变；新增「挂起创建 → 入 Job → Resume」顺序断言 | 更严 |
| provider 测试（[provider.rs:333-527](file:///d:/Downloads/Marguerite/core/src/sandbox/provider.rs#L333-L527)） | cwd/env/路径守卫/超时 | 不变 | 否 |

**新增必测（Step 1 的门禁）**：同一组 `(argv, env, cwd, shell)` 分别走 std 与新 spawner，
输出/退出码/截断标志逐字段一致；至少覆盖：含空格参数、含引号参数、含中文参数、空参数 `""`、
`env_clear`、超长输出、不存在程序、超时被杀。

---

## 6. 分段实施计划

### Step 0：行为契约与金丝雀（不改生产路径）

- 产出：`(argv/env/cwd/shell)` 矩阵 + 期望输出（先由**现有** std 路径生成并冻结为快照）。
- 验证：快照可在当前代码上稳定复现（跑三遍一致）。
- 退回条件：快照本身不稳定（说明测试环境有噪声），先修测试环境，不进入 Step 1。

### Step 1：重写 spawn，隔离关着（唯一目标：行为等价）

- 做法：新增 `win_spawn` 模块（`CreateProcessW` + 手写 quoting/环境块/管道/等待/取消）；
  `MARGUERITE_RUST_EXEC_SPAWN=win32` 开关，**默认 off**，off 时仍走 `tokio::process::Command`。
- 验证：Step 0 矩阵 100% 一致；`security::exec`、`sandbox::provider`、`sandbox::job` 全绿； <!-- WALL-CLAIM-OK: 100% 指 Step 0 矩阵逐项一致，不是覆盖率结论 -->
  `powershell_file_invocation_survives_quoting` 额外加「命令行字符串相等」断言。
- 退回条件：矩阵任一字段不等、或任一现有测试红 → 关开关，不修测试判据。

### Step 2：打开受限令牌（写隔离）

- 做法：按 [runner:3159-3292](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L3159-L3292) 移植
  `CreateRestrictedToken` + `CreateProcessAsUserW`（失败回退 `CreateProcessWithTokenW`），
  标志与限制 SID 与 pyengine 保持一致。
- 验证（红/绿对抗，必须两种都有）：
  - 红：脚本尝试写 `%USERPROFILE%\Desktop\...`、`C:\Windows\Temp\...`、工作区之外的其他目录 → 全部失败；
  - 绿：工作区内写文件、`echo`、`git status`、`cargo --version` 正常；
  - 记录：读用户文件仍成功（**预期**，不是缺陷）、`curl` 仍通（**预期**，未做网络隔离）。
- 退回条件：出现「工作区内正常写入被拒」或「基础命令无法启动」→ 关令牌，退回 Step 1；
  不允许用「给这些目录加白名单」糊过去而不记录。

### Step 3（可选、需产品签字）：网络隔离

- 只有这一条能翻 `rustExecIsolatedScope:"file+network"`。
- 复用 pyengine 已验证的模型：独立离线账户 + 防火墙/WFP + 代理白名单
  （身份登录见 [windows_default_identity.py:40](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_identity.py#L40)）。
- 代价必须写进产品文案：**默认断网**，只有白名单代理端口可用；`npm install` / `cargo fetch` 需要走代理或加白。
- 退回条件：任何「用户以为能上网但其实被断」的静默失败 → 退回 Step 2 并只保留写隔离。

#### Step 3 诊断记录（2026-11-12，只取证，未接生产路径）

**结论：`0x80070003` 是诊断脚本自己的 bug，不是本机不可用。** AppContainer 在这台机器上可以正常起进程。

根因：最早那份 spike 里 `lpApplicationName` 用了 raw string —

```rust
let application: Vec<u16> = r"C:\Windows\System32\cmd.exe\0".encode_utf16().collect();
```

raw string 里 `\0` 是「反斜杠 + 字符 0」两个**字面字符**，不是 NUL 终止符，于是实际传进去的路径是
`C:\Windows\System32\cmd.exe\0`（多出字面 `\0`、且没有终止符），`CreateProcessAsUserW` 直接返回
`ERROR_PATH_NOT_FOUND (0x80070003)`。把该字面量改成普通字符串 `"C:\\Windows\\System32\\cmd.exe\0"`
（**只改这一个字面量**，同一二进制、同一 profile、同一运行），同一被试的四组全部从 `0x80070003` 翻成 `code=0`：

```
SPIKE primary+attr+cwdnull:   code=0
SPIKE none+attr+cwdnull:      code=0
SPIKE restricted+attr+cwdnull: code=0
SPIKE restricted+attr+nowindow: code=0
```

**已排除变量表**（每条都是单变量对照，均为本机实测读数）：

| 变量 | 做法 | 读数 | 结论 |
|---|---|---|---|
| 父进程完整性级别 | 同一套组装，先 High(12288) 再降 Medium(8192) | `exp1/high+primary: code=0`；`exp1/primary+desktop: code=0` | 排除（与提升态无关） |
| `CREATE_NO_WINDOW` | High 基线加/不加该标志 | `high+primary: code=0`；`high+primary+nowindow: code=0` | 排除 |
| `lpDesktop` | NULL ↔ `winsta0\default` | `exp2/desktop=null: code=0`；`exp2/desktop=winsta0: code=0` | 排除（失败不在会话/桌面解析阶段） |
| SID 派生顺序 | 先派生再建 profile ↔ 先建再派生 | `EXP1B sid_equal=true`；`exp1b/pre-derived: code=0`、`exp1b/post-derived: code=0` | 排除 |
| 令牌形态 | 复制主令牌 / NULL | 主令牌 `code=0`；NULL 在未启用 `SeAssignPrimaryTokenPrivilege` 时 `0x80070005`，启用后 `code=0` | 排除（不是根因，只是权限门槛） |
| `CapabilityCount=0` | 空能力列表 | 以上所有 `code=0` 组均为空能力列表 | 排除「空能力被拒」；因此未启用非空能力（`registryRead`）实验，未留任何能力配置 |
| `lpApplicationName` 字面量 | raw string ↔ 普通字符串 | raw → 四组全 `0x80070003`；普通 → 四组全 `code=0` | **根因** |

**AppContainer profile 装/卸对称性（三轮）**：每轮 `CreateAppContainerProfile` → 查 `%LOCALAPPDATA%\Packages\marguerite.rustexec`
与 `HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Storage\marguerite.rustexec`
→ `DeleteAppContainerProfile` → 再查同一处；三轮均为 `create=ok installed(folder=true reg=true) delete=ok after(folder=false reg=false)`，
最终 shell 复核 `folder=False`、注册表 `ERROR: key or value not found`。**结论：可干净卸载，无残留。**

> 说明：该 profile 属于系统级状态（包目录 + 注册表 + SID 映射），若后续正式采用，必须写进安装/卸载文档，并在卸载路径上
> 不依赖任何进程存活状态。

**脚手架处置（已完成）**

| 原脚手架 | 处置 | 现在的名字/位置 |
|---|---|---|
| `appcontainer_spike`（四组变体） | 收敛成**默认跑的正控**，只断言子进程退出码 0；profile 由 `AppContainerProfileGuard` 在 `Drop` 里删除 | `win_spawn.rs::tests::appcontainer_spawn_is_positive_control` |
| profile 装/卸三轮 | **已删除**（2026-11-12 结案：取证专用，读数已固化到 §8.1） | — |
| `exp1` / `exp1b` / `exp2` / `exp3` / `exp4` | 删除（结论已进上面两张表，`#[ignore]` 不留档） | — |

正控（默认回归，不写系统状态）：

```
$env:CARGO_TARGET_DIR="D:\cargo-target-sandbox"; cargo test -p marguerite-core --lib security::win_spawn::tests::appcontainer_spawn_is_positive_control -- --nocapture --test-threads=1
```

判据：`ok`，且输出里 `DIAG appcontainer/positive-control: code=0`。失败时先排查系统是否禁用 AppContainer，再排查组装回归。

装/卸对称性（原 `#[ignore]` 脚手架已在结案时删除；下面是手工双查清单）：

```powershell
Test-Path "$env:LOCALAPPDATA\Packages\marguerite.rustexec"
& "$env:SystemRoot\System32\reg.exe" query "HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Storage\marguerite.rustexec"
```

任何一次出现 `True` 或注册表仍存在，即判「卸载不对称」，停止并报，不许只装不卸。

---

## 6.5 Step 3 实施方案（2026-11-12 已批准；尚未写生产代码）

> **2026-11-12 结案**：Windows 断网**未实现**（见 §8.1）。本节方案归档，不再执行；
> 下一轮若要继续，入口条件是「生产 `spawn_impl` 真实管道 + 内嵌探针」，不是外部 exe 探针。

前提：AppContainer 已实测能把进程起起来（见上节正控）。**断网效果与读受限程度都还没实测**，
下面出现数字的地方都是「待取的读数位」，不是结论。

### 6.5.1 开关与作用域

- 开关 `MARGUERITE_RUST_EXEC_NETWORK=appcontainer`；未设置 = 完全走现在的路径。
- 只影响 `core/src/security/exec.rs` 的 `SpawnMode`（新增 `Win32AppContainer`）。
- **已裁决（2026-11-12）**：两个开关同时打开时按 `appcontainer` 走（不叠加受限令牌），
  但「超集」必须由用例证明，不接受推断：`TOKEN=restricted` + `NET=appcontainer` 同时成立时，
  下面四条读数必须同时成立，有一条不过就说明要叠加，回来报。

  | 读数 | 判据 |
  |---|---|
  | 进程能起 | `code=0` |
  | 写 `%SystemRoot%` | 非 0，且探针文件不存在 |
  | 写 HKLM | 非 0，且注册表键未建成 |
  | 特权列表 | 含 `SeChangeNotifyPrivilege`，且**没有**其它 `Se*` 特权 |

  用例：`win_spawn.rs::tests::appcontainer_plus_restricted_keeps_step2_denials`

  ```
  $env:CARGO_TARGET_DIR="D:\cargo-target-sandbox"; cargo test -p marguerite-core --lib security::win_spawn::tests::appcontainer_plus_restricted_keeps_step2_denials -- --nocapture --test-threads=1
  ```

  **读数状态：待取**（本轮编译被并行会话的 `chat.rs` 在途改动挡住，见 §6.5.8）。

- 明确不覆盖：网关自身 HTTP/WS、模型调用、MCP 宿主、打包脚本、桌面/TUI 直接执行的命令。

### 6.5.2 读数一：三类目标连通性（判据写死在用例里）

探针统一用 `curl.exe -sS -m 5 -o NUL <url>`（`-m 5` 是硬上限），父进程再断言 wall clock ≤ 8s。

| 目标 | 构造方式 | 开组判通过 | 关组判通过 |
|---|---|---|---|
| 回环 | 测试进程 `TcpListener::bind("127.0.0.1:0")`，子进程连该端口 | 退出码 ≠ 0 **且** stderr 含 `curl: (7)` 或 `(28)` | 退出码 = 0 |
| 局域网 | `UdpSocket::connect("8.8.8.8:80")` 取本机出口 IP（不发包），在该 IP 上 bind listener | 同上 | 退出码 = 0 |
| 公网 | `http://example.com:80/` | 同上 | 退出码 = 0；本机离线时记 `SKIP(关组无网)`，不判 PASS |

判失败（任一即失败）：开组退出码 = 0（假装成功）；开组超过 8s（挂着不返回）；开组 stderr 为空（没话说）。

### 6.5.3 读数二：读受限六处（开/关各一行）

探针：文件用 `cmd /C type "<file>" > NUL`，目录用 `cmd /C dir /b "<dir>" > NUL`，只看退出码。

| 位置 | 目标 |
|---|---|
| System32 | `%SystemRoot%\System32\drivers\etc\hosts` |
| Program Files | `%ProgramFiles%` 下任取一个真实存在的文件（运行时确认） |
| 工作区（仓库根） | 本仓库 `Cargo.toml` |
| `%USERPROFILE%` | `%USERPROFILE%\.cargo` 目录 |
| `%TEMP%` | `%TEMP%` 目录 |
| 网络共享 | 本机无已知共享 → 记 `SKIP(无共享)`，并写进「未覆盖形态」，**不许记 PASS** |

**已裁决**：网络共享这一行按 `SKIP(无共享)` 记录，报告里必须写「本机无共享，未取证」，
**不并入 PASS 计数**；以后有可用共享时必须补跑这一行，补跑前这一项永远算未覆盖形态。

每行先确认目标存在，不存在就记 `SKIP(目标不存在)`，不许记 PASS。

### 6.5.4 能力报告字段

| 字段 | 关 | 开 |
|---|---|---|
| `rustExecNetworkMode` | `"off"` | `"appcontainer"` |
| `rustExecNetworkScope` | 不出现 | `"security::exec"` |
| `rustExecNetworkOpen` | `true` | **实测被拒之后**才允许改 `false`；之前保持 `true` |
| `rustExecReadOpen` | `true` | 读受限读数到手前保持 `true` |
| `rustExecIsolated` | `false` | 维持 `false`（不因断网自动翻） |

### 6.5.5 如果走 profile：谁建、何时建、异常退出怎么收、卸载在哪

- **谁创建**：core 在 `security::exec` 第一次需要 AppContainer 时惰性创建，固定名 `marguerite.rustexec`。
  安装器**不建**，服务/开机自启里也**不建**。
- **何时创建**：首次 spawn 之前一次；之后复用（`CreateAppContainerProfile` 返回
  `ERROR_ALREADY_EXISTS` 即视为已装）。
- **非正常退出后的残留判断**：不自动删除（删除是系统写操作，误删代价高于残留）。下次启动自检顺序：
  派生 SID → 检查包目录是否与 profile 记录一致 → 若「profile 存在但包目录缺失」（异常残留态），
  执行一次 `DeleteAppContainerProfile` + `CreateAppContainerProfile` 修复；修复失败则不启用断网。
  **约束（已裁决）**：这个自检每次启动只做一次，不许反复扫描、不许常驻监听；修复动作必须打一条
  可检索日志，文案固定为 `rust_exec.appcontainer.profile_repair`，并带上修复前/后的状态。
- **创建失败**（权限/系统策略）：不重试、不降级成「假断网」，直接退回 Step 2，能力报告写
  `rustExecNetworkOpen:"true"` + 原因字符串。
- **卸载**：由产品卸载程序调用 `DeleteAppContainerProfile`；不依赖任何进程存活；幂等（不存在也算成功）；
  用户手动删过包目录时，同一调用仍能完成。
  **约束（已裁决）**：删除失败必须报出来——把 `DeleteAppContainerProfile` 的返回码/HRESULT 原样向上抛，
  不许 `let _ =` 吞掉，也不许当成功。跨机器（profile 属于另一个 Windows 账户）时同样按失败上报。
- **卸载后复核（三处，必须都为「不存在」）**：

  ```powershell
  # 1) 包目录
  Test-Path "$env:LOCALAPPDATA\Packages\marguerite.rustexec"
  # 2) 注册表 Storage 项
  & "$env:SystemRoot\System32\reg.exe" query "HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Storage\marguerite.rustexec"
  # 3) SID 映射（Mappings 下按 Moniker 找本产品名）
  Get-ChildItem "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings" -ErrorAction SilentlyContinue |
    ForEach-Object { (Get-ItemProperty $_.PSPath).Moniker } |
    Select-String "marguerite.rustexec"
  ```

  判据：第 1 条 `False`，第 2 条 `ERROR: key or value not found`，第 3 条无输出。
  第 3 条的字段名（`Moniker`）在不同 Windows 版本可能不同：**首次执行时先 `Get-ItemProperty` 看实际字段，
  确认后把判据固定下来**，不许凭猜写死。

### 6.5.6 三个额外问题

1. **npm / git / cargo 能不能跑**：⚠️ **原先「高危任务专用」的定位理由已作废**。
   那条定位是靠「读全被拒、工具链起不来」推出来的，而那个前提来自坏令牌（§6.5.8 六），
   不能拿来支撑产品决策。**界面开关文案规格挂起，不定稿**，等真隔离读数齐了再定。
   现有事实只有两条，均可复核：
   - 坏令牌构造下：连 `dir`/`type`/起外部 exe 都 `Access is denied.`（但那不是隔离，是黑盒）；
   - 低权令牌下：工作区 / `%USERPROFILE%` / `%TEMP%` 读被拒（真隔离），但**沙箱里连自带探针都起不来**，
     且网络未取证（§6.5.8 七）。也就是说：**当前这个开关还不能用来干活，也还没有证明能断网**。

2. **Linux / macOS**：能力报告写 `rustExecNetworkMode:"unavailable"`，并且必须同时给出原因字段
   （例如 `rustExecNetworkNote:"windows-only"`），`rustExecNetworkOpen` 如实写 `true` 但**带上原因**，
   `rustExecIsolated` 写 `false`。不许静默写 `true`，也不许借用 Windows 的字段名假装已实现。
3. **已安装用户**：默认关意味着环境变量未设置时 `SpawnMode::from_env()` 返回 `Std`，走 Step 0 冻结的
   std 路径。可验证判据（不是承诺）：关开关跑 `new_spawner_matches_std_on_baseline_matrix`（13×2 金丝雀）
   + `baseline_snapshot` 复核 digest `61b292d7d131c825af143d9b7d2e2b4308333d5c9425e5dc5e7c29a86cfd3263`
   （本轮已复核通过，未漂移）。

### 6.5.7 顺序与验收

1. **Phase 0（只加 `#[ignore]` 取证用例，取完即删）**：6.5.2 三类目标 + 6.5.3 六处读受限的开关两组读数。
2. **Phase 1**：`SpawnMode::Win32AppContainer` + profile 生命周期（含修复态与降级）。
3. **Phase 2**：能力报告字段与文案（含「高危任务专用」与平台差异）。
4. **Phase 3**：全量回归——13 条 digest 复核、探针矩阵、关开关逐字节等价、`chat.rs` 零改动核对。

红线不变：`core/src/gateway/chat.rs` 一个字节不碰；不为跑通改父进程身份或加特权分支；读数没拿到就写没拿到。

> `chat.rs` 现有 5 行未提交差异（`turn_attempt` 的 `message` 参数 + 一条注释）是 **Step 1 的编译适配**，
> 不是别人的在途工作。它必须保留——删掉整条线都编不过。Step 3 不碰这个文件。

### 6.5.8 Phase 0 读数（2026-11-12，本机实测）

**一、读受限六处（开/关两组）** —— ⚠️ **整节作废**。
作废原因：当时用的令牌是 `DuplicateTokenEx + SECURITY_CAPABILITIES`，`TokenIsAppContainer=1` 但
`TokenAppContainerSid` 为空（§六），访问检查把一切都拒掉；这不是 AppContainer 策略。
关组读数仍有效；开组读数一律不得引用。原文保留供追溯：

| 位置 | 目标 | 关（当前用户） | 开（AppContainer，坏令牌） |
|---|---|---|---|
| System32 | `C:\windows\System32\drivers\etc\hosts` | ok | 被拒（`code=1`，`Access is denied.`） |
| Program Files | `C:\Program Files` | ok | 被拒（`code=1`） |
| 工作区（仓库根） | `D:\Downloads\Marguerite\Cargo.toml` | ok | 被拒（`code=1`） |
| `%USERPROFILE%` | `C:\Users\Administrator` | ok | 被拒（`code=1`） |
| `%TEMP%` | `D:\temp` | ok | 被拒（`code=1`） |
| 网络共享 | — | — | `SKIP(无共享)`：本机无共享，未取证 |

原结论「开组默认读不到上述任何位置」**作废**；有效读数见本节「七」。

**二、三类目标的连通性：上一版读数作废，现行状态是「未取证」**

⚠️ 作废：本节先前贴的「三类全通」是用**管理员基座**的 AppContainer 令牌测的，令牌里
`Administrators(0xf)` 处于启用状态，网络权限来自普通用户组，不是 AppContainer 结论。
作废原因同上（基座未降权）。

现行读数（低权令牌，见「七」）：

```
PROBE token_mode=low-base
PROBE on dir-readable   code=1 stderr="Access is denied."   （授权目录都读不到 ⇒ 探针起不来）
PROBE on loopback       code=1 无 stderr（cmd 自身退出 1）
PROBE on lan            code=1 无 stderr
PROBE on public         code=1 无 stderr
PROBE VERDICT 未取证（探针在低权箱里没跑起来，不构成网络结论）
```

结论：**Windows 上断网未实现，且当前连「有效读数」都还没拿到**。按规矩记「未取证」，
不许用 `code=1` 冒充「已断网」，也不进入 WFP 评估（WFP 只在「三类确实全通」时才被授权评估）。


**六、更关键的发现：令牌构造错了，之前「读受限」的读数全部作废**

上一轮「低箱读不到工作区 / `%USERPROFILE%` / `%TEMP%` / System32」的读数，根因不是 AppContainer 策略，
而是**令牌本身是坏的**：

| 构造方式 | `TokenIsAppContainer` | `TokenAppContainerSid` | 实测后果 |
|---|---|---|---|
| `DuplicateTokenEx(当前进程令牌)` + `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES` | 1 | **无** | 任何按包 SID 的授权都不生效：`dir`/`type`/起外部 exe 一律 `Access is denied.`（连自家包目录都读不到） |
| `CreateAppContainerToken(caps)`（kernelbase.dll 导出，windows crate 0.62 未绑定，用 `raw-dylib` 声明） | 1 | 有 | 授权目录可读、探针可跑、`type` System32 可读、**工作区可读**、网络全通 |

`DestroyToken` 那条老路（dup + 属性）看起来「更严」，其实是把整个箱子锁成一个连自己包目录都进不去的黑盒，
**不能拿来当隔离证据**，也不能作为「高危任务专用」的理由。§6.5.8 一、四的读数据此作废，保留原文只为追溯。

用 `CreateAppContainerToken` 后的实际可读/可写面（父进程直读子进程令牌 + 子进程内命令）：

```
SURFACE workspace-read  code=0  stdout="[workspace]\nmembers = [\"core\", \"gui/src-tauri\", \"tui\"]..."
SURFACE t2 type C:\Windows\win.ini  code=0
PROBE   after-revoke（ACE 已从 ACL 消失）  code=0  ——仍能 dir 授权目录
```

原因：`CreateAppContainerToken` 是从**当前（管理员、中完整性）令牌**派生的，令牌里
`BUILTIN\Administrators`（attr `0xf`，已启用）、`BUILTIN\Users`、`Everyone` 全部保留，
所以文件访问照样按普通用户组判、网络照样通。**AppContainer 标志本身不产生任何隔离**。
要真隔离，基座令牌必须先降权（独立低权账户 / 过滤令牌），再套 AppContainer；
这条是 §6.5.9 的前提。


**五、低箱 stdio 缺陷：改前/改后读数（2026-11-12，已修）**

缺陷：取证用的 AppContainer 子进程没有 std 句柄（`bInheritHandles=false`、无 `STARTF_USESTDHANDLES`），
沙箱里跑的命令既看不到 stdout 也看不到 stderr，失败无解释。

同一条必然失败的只读命令（`cmd /C "echo AC-STDOUT & type C:\Windows\System32\marguerite-no-such-file.txt"`），
唯一变量是「子进程有没有拿到 std 句柄」，走生产同一份 `make_pipe` / `open_nul` 管道：

```
DIAG stdio/before-no-std-handles: code=1 stdHandles=false stdout=0B   stderr=0B   stdout_text="" stderr_text=""
DIAG stdio/after-std-handles:    code=1 stdHandles=true  stdout=12B  stderr=44B  stdout_text="AC-STDOUT \r\n"
                                                        stderr_text="The system cannot find the file specified.\r\n"
```

修复方式：`STARTF_USESTDHANDLES` + `bInheritHandles=true` + `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`
（NUL + stdout/stderr 三个写端，`HANDLE_LIST` 排在 `SECURITY_CAPABILITIES` 之前），父进程建完立刻关写端。
**没有放开任何网络能力，也没有放开任何读权限**；实测继承句柄本身不需要额外给管道授包 SID 的 DACL。
用例默认跑：`appcontainer_child_stdio_is_captured`。


**七、低权基座令牌读数（2026-11-12 修订：完整性门假设已否证）**

构造（现行）：`CreateRestrictedToken(DISABLE_MAX_PRIVILEGE | LUA_TOKEN)` 得到非管理员基座
→ `CreateAppContainerToken(基座, &caps, &mut token)`（**真实签名是 3 个参数、返回 BOOL**）
→ `SetTokenInformation(TokenIntegrityLevel, S-1-16-4096)`（Low）。

> 上一版把 `CreateAppContainerToken` 按「2 参数（caps, out）」声明，等于把 `caps` 指针当基座令牌传进去，
> 实测返回 0、输出句柄 0。修正后 `TokenAppContainerSid` 非空、与派生 SID 逐字节相等（见下），
> **`TokenGroups` 里没有 `S-1-15-2-*` 是正常现象**，不能再拿组列表判断包身份；
> 但包 SID 仍然没有参与访问检查（第五判据）。

直读令牌身份（`GetTokenInformation`，父令牌与子令牌读数一致）：

```
TokenIsAppContainer            raw=0x00000001
TokenAppContainerSid           S-1-15-2-...-1729595372  len=40  byte_equal_derived=true
TokenIsLessPrivilegedAppContainer   本机不支持（size=0 / E_INVALIDARG）
TokenCapabilities              count=0
```

四条判据：

```
isAppContainer=1
appContainerSid=S-1-15-2-1801567858-2999570021-...-1729595372   （非空）
integrity=sid=S-1-16-4096 rid=0x1000 (Low)
admin-group S-1-5-32-544 attr=0x10        （SE_GROUP_USE_FOR_DENY_ONLY = deny-only，不授权）
```

**第 4 条按字面不成立**：`Administrators` 仍在组列表里，只是被置为 deny-only。
`CreateRestrictedToken` 无法把组从令牌里移除；`LUA_TOKEN` 与受限 SID 列表同时使用、以及把包 SID
放进受限列表，都会返回 `E_INVALIDARG`（都是实测）。所以「没有 Administrators」这一条在这台机器上
**做不到字面达标**，只能做到「管理员组不授予任何权限」。这一条按「未达标」记，不算通过。

**第五判据（新增，实测不成立）：包 SID 是否真能授权。** 子进程 `TokenGroups` 里**没有** `S-1-15-2-*`
（组列表只有 Everyone / Users / Authenticated Users / 登录 SID / 低完整性 SID 等）。对应读数：

| 对象（都在一次性目录 `D:\acbox\box`） | ACL | 低权令牌读数 |
|---|---|---|
| `inherit.txt` | 继承 `Users:(RX)` + 包 SID `(RX)` | `type` **成功**（走 Users） |
| `pkgonly.txt` | `/inheritance:r` 后**只留**包 SID `(R)` | `type` **`Access is denied.`** |
| `pkgonly.exe` | 只留包 SID `(RX)` | 执行 `Access is denied.` |
| 目录 `box` | 包 SID `(OI)(CI)(RX)` + Users `(RX)` | `dir` **`Access is denied.`** |
| `dir C:\Windows\System32\drivers\etc` | 系统 ACL（含 Users RX、ALL APPLICATION PACKAGES RX） | **`Access is denied.`** |
| 加授 `S-1-15-2-1`（ALL APPLICATION PACKAGES）到 `box` | — | 上述 `dir` / 执行 / pkg-only 读**全部不变** |

微读数：`findstr`（System32 里的 exe）读 `inherit.txt` **成功**；`cd /D D:\acbox\box` **被拒**；
`cd`（只打印 cwd）成功且输出 `D:\acbox\box`（说明 `lpCurrentDirectory` 已生效）；`where /R D:\acbox\box`
**被拒**。也就是说：**文件按绝对路径可读，但目录枚举、切目录、从该目录执行二进制全部被拒**，
而 System32 里的 exe 可以执行、可以读文件。

**完整性门（用户的假设）A/B：否证。** 同一目录同一文件，只改对象完整性标签：

| 读数 | 标签 = Medium（默认） | 标签 = Low |
|---|---|---|
| `dir D:\acbox\box` | `Access is denied.` | `Access is denied.`（不变） |
| `type ...\hello.txt` | 成功 | 成功（不变） |

Windows 完整性级别的默认策略是 **no-write-up**，不是 no-read-up；低权进程读 Medium 文件本来就不被
完整性门拦。撤标签后 `icacls` 复查：`low-label=false package-sid=false`，目录已删除。

**结论**：令牌构造仍有问题（第 4 条未达标、第 5 条包 SID 不生效），低权探针**起不来**。
因此三类目标的网络读数仍然**不存在**；按规则写「**Windows 上断网未实现**」，
且 WFP 按包 SID + 动态会话的前置条件（有效网络读数）不成立，**不评估、不出方案**。

六处读（开组 = 上述低权令牌；关组 = 当前用户；这张表不受上面第五判据影响，仅记录文件读/目录读）：

| 位置 | 目标 | 关组 | 开组 | 判定 |
|---|---|---|---|---|
| System32 | `type ...\drivers\etc\hosts` | 0 | **0（可读）** | 读不受限 |
| Program Files | `dir "C:\Program Files"` | 1 | 1 | **量具失败**：关组也 1（参数引号问题），不作数 |
| 工作区 | `type D:\Downloads\Marguerite\Cargo.toml` | 0 | **1（`Access is denied.`）** | 文件读被拒 |
| `%USERPROFILE%` | `dir C:\Users\Administrator\Desktop` | 0 | **1（`Access is denied.`）** | 目录读被拒 |
| `%TEMP%` | `dir D:\temp` | 0 | **1（`Access is denied.`）** | 目录读被拒 |
| 网络共享 | — | — | `SKIP(无共享)` | 未取证 |

用例已删除（结案清理）；完整读数固化在 §8.1 与上面的两张表里。

**三、`restricted` × `appcontainer` 叠加（已取，四条全过；**令牌为旧构造，见「六」的修正**）**

```
DIAG ac+restricted/start: code=0
DIAG ac+restricted/write-windows: code=1        (Access is denied.)
DIAG ac+restricted/reg-hklm: code=1             (Access is denied.)
DIAG ac+restricted/privileges: ["SeChangeNotifyPrivilege"]
```

结论：叠加后进程能起、两处写仍被拒、特权只剩一条。**注意**：这四条里的「被拒」是受限令牌
（`restricted`）贡献的，不是 AppContainer——旧构造（dup + 属性）本身就把一切锁死，见「六」。
用例默认跑：`appcontainer_plus_restricted_keeps_step2_denials`（该用例本身仍是有效的写/特权读数）。

**四、仍然未取**

- 网络共享（无共享）：`SKIP(无共享)`，不计入 PASS，以后有共享时补跑。
- **基座令牌降权后**的 AppContainer 可读/可写面（§6.5.9 的前提）：未做，未取证。
- 三类目标在「降权基座 + AppContainer」下的读数：未做；当前读数是「基座=管理员」时的「全通」。

---

## 6.5.9 授「读+执行」的最小机制（方案，未写代码；2026-11-12）

**0. 前提（不做这一步，下面全是空谈）**

实测：`CreateAppContainerToken` 从当前**管理员**令牌派生后，令牌里
`Administrators(0xf 已启用) / Users / Everyone` 全部保留 → 工作区可读、三类网络全通、
撤掉 ACE 后仍能读授权目录。也就是说「授哪个目录」在基座降权之前没有意义（本来就能读）。

所以顺序只能是：**① 基座令牌降权（独立低权本地账户，或过滤令牌去掉管理员组）→ ② 再
`CreateAppContainerToken` → ③ 再按最小清单加 ACE**。第 ① 步没做，这个开关既不是沙箱也不是工具。

> 2026-11-12 实测补充：第 ① 步已做到「`CreateRestrictedToken(LUA)` + 完整性 Low」，第 ② 步的
> `CreateAppContainerToken` 声明也已修正（3 参数 / BOOL）。但四条判据里第四条只能到 deny-only，
> 第五判据（包 SID 能否授权）**不成立**：只留包 SID 的文件读被拒，`ALL APPLICATION PACKAGES` 加授也无变化；
> 目录枚举 / 切目录 / 从该目录执行也全部被拒（§6.5.8 七）。所以下面第 2 节的授权机制在低权箱里
> **尚未验证**——这是当前第一阻塞点，且它不是完整性标签造成的（A/B 已否证）。

**1. 只授「沙箱工作目录」够不够跑一条真实任务？——只够读，不够跑**

判据（每条都能用一条命令判真假，落地时逐条写成用例）：

| 任务 | 只授工作目录 RX（包 SID） | 判定 |
|---|---|---|
| `cmd /c type <工作区文件>` | 能（ACE + 父目录 traverse） | **够** |
| `cmd /c echo x> <工作区文件>` | 不能（RX 不含写） | 不够，写需要单独授 `(W)` |
| `node <工作区脚本>` | 不能：`node.exe` 在 `%ProgramFiles%`/用户目录，未授权 | **不够** |
| `npm install` | 不能：还要 `%APPDATA%\npm-cache`、`%TEMP%`、`%USERPROFILE%\.npmrc`、网络 | **不够** |
| `cargo build` | 不能：`~/.cargo`（registry+toolchain）、`%TEMP%`、`target/` 写、网络 | **不够** |

结论：**只授工作目录 = 「能读、能跑工作区里自带的 exe」，任何需要工具链/依赖/临时目录的真实任务都跑不了。**
这正是定位分叉点，二选一，不许含糊：
- **A（推荐）**：沙箱只跑「随产品安装、装在沙箱可读目录里的受限工具」；开关定位写成
  「高危任务专用：只跑内置受限工具」，不再暗示能跑任意命令。
- **B**：按白名单逐个授（工作区、`.cargo`、`%TEMP%`、工具链目录）。授权清单就是攻击面清单，
  必须随产品版本维护，并且要在界面上能列出来。

**2. 授权怎么做、怎么撤、崩溃残留怎么查**

用 `icacls` 按 **SID** 操作（不解析账户名）。实测语法（2026-11-12 在临时目录验证）：

```
授：icacls <dir> /grant "*<包SID>:(OI)(CI)(RX)"
撤：icacls <dir> /remove:g "*<包SID>" /T
```

**实测要点**：`/remove:g` 的 SID **必须带 `*`**；不带 `*` 时 icacls 只打印 `processed file` 而 ACE 仍在
（假成功，已复现）。授权侧同样要带 `*`。

同一次运行内的对称读数：

```
PROBE acl grant  sid=S-1-15-2-... code=0 processed file: D:\cargo-target-sandbox\acprobe\box
PROBE acl revoke sid=S-1-15-2-... code=0 processed file: D:\cargo-target-sandbox\acprobe\box
PROBE acl after-revoke listing: （无 S-1-15-2 行）
```

残留检测（一条命令，可直接用于启动自检与卸载复核）：

```
icacls <dir> /T | findstr /C:"S-1-15-2-"
```

无输出 = 零残留；有输出 = 残留，按上面 `/remove:g *SID /T` 再撤一次并打一条可检索日志。

崩溃残留：授权在「创建进程前」发生，崩溃不会自动撤。做法与 profile 同一条规则——
授权清单（目录 + 时间戳 + SID）落盘；正常退出走 `finally` 撤；**每次启动扫描一次**（不是常驻监听），
只扫清单里的根，命中就撤 + 打日志。卸载时把清单里所有根扫一遍并撤。

**3. 粒度：目录级还是文件级**

- `(OI)(CI)` 目录级 = **整棵树**（含 `.env`、`.git`、`node_modules`）对沙箱可读；
- 文件级 = 每个文件一条 ACE，新建文件不继承，维护成本高；
- 建议：**只对「任务临时目录」做目录级 RX**；工作区最多做**单文件** RX（用户显式指定要读的文件）。
  **绝不对仓库根做目录级授权**。

**4. 风险面（文档 + 界面都要写）**

授了目录级读权限后，沙箱里的恶意脚本能读该目录下**一切**（`.env`、私钥、`.git/config` 里的 token），
并且——网络隔离**尚未实现也未取证**（§6.5.8 二、七）——一旦出网可用就能直接带出去。缓解按强度排序：
1. 不授源目录，只把**需要的文件复制进任务临时目录**再授那个目录（清单由调用方给）；
2. 只授单文件 RX；
3. 叠加真网络隔离（当前不成立，另立一项）；
4. 授权带 TTL + 每次启动残留扫描。

**5. 落地验收判据**

- 授权后低箱 `type <指定文件>` = `code 0`，撤销后同一命令 `code ≠ 0`（**必须在基座降权之后才成立**；
  当前基座=管理员，撤销后仍可读，实测）；
- 目录级授权必须能打印「被授权的完整路径清单」，且清单外路径（`%USERPROFILE%`、`%TEMP%`）读不到；
- 残留检查命令输出为空。

---


## 7. 沙箱到底给了用户什么（人话版，可直接给安装者看）

**装完之后，这些事变得更安全：**

- 工作台里那个「AI 帮你执行工具」的内核（文件读写的另一侧、命令执行、部分自动化）跑在一个**单独的本地账户**名下，
  这个账户**默认连不上网**，只能走本机一个指定端口的代理；它写文件也只能落在被明确授权的目录里。
- 这个账户和它的网络规则、目录权限，都是安装时自动建的，不需要你另外装 WSL、Docker 或任何运行时，也不需要重启。
- 它拦的是「越权」：比如某个工具想偷偷把文件写到系统目录、或者直连外部地址，会被系统直接拒绝。

**装完之后，这些事其实没变：**

- 你自己在桌面上打开的程序、浏览器、聊天窗口，以及工作台里**直接执行的构建/测试/git 命令**，
  仍然是以**你本人的身份**在跑：能连网、能读写你有权限的任何路径。
- 沙箱**不是杀毒软件**：它不判断内容是不是恶意，只判断「这个身份有没有权限碰这个对象」。
- 沙箱**不保护**你主动授权的东西：你在工作区里让它改的文件，它当然能改。

**一句话**：它给「AI 的工具执行」加了一道系统级的门；没有给「你自己点开的程序和命令」加门。
当前能力报告里 `rustExecIsolated:false` 说的就是后者——工作台自己执行命令的那条路还没有被这道门围住。

---

## 8. 未验证清单（别当结论用）

### 8.1 结案（2026-11-12，定稿）：Windows 断网 = 未实现

**结论**：`rustExec` 在 Windows 上**没有**网络隔离，本轮不再尝试。能力报告保持
`rustExecNetworkOpen:true`，并新增 `rustExecNetworkMode:"unimplemented"` 显式标注；
不许把 `false` 写成「已隔离」。

**直读令牌（`GetTokenInformation`，不再从组列表反推）**：

| 项 | 父进程手里的令牌 | 子进程令牌 |
|---|---|---|
| `TokenIsAppContainer` | `raw=0x00000001` | `raw=0x00000001` |
| `TokenAppContainerSid` | `S-1-15-2-1801567858-...-1729595372`，len=40，与 `DeriveAppContainerSidFromAppContainerName` **逐字节相等** | 同左 |
| `TokenIsLessPrivilegedAppContainer` | 不支持（`size=0` / `E_INVALIDARG`） | 同左 |
| `TokenCapabilities` | `count=0` | `count=0` |

**已排除的因素（每条都有读数）**：

1. **完整性**：对象标签 Medium ↔ Low 的 A/B 不变（`dir` 始终被拒、`type` 始终成功）。
2. **API 签名**：`CreateAppContainerToken` 真实签名是 **3 参数 / BOOL**；旧 2 参数声明返回空句柄，已修正。
3. **父进程身份**：用调用者（管理员）基座造出的 AppContainer 令牌，对授权目录同样枚举/执行被拒。
4. **capability 数量**：`count=0`；额外加授 `S-1-15-2-1`（ALL APPLICATION PACKAGES）后读数无变化。
5. **SID 传参**：`TokenAppContainerSid` 非空、长度 40、与派生 SID 逐字节相等（不是指针错位/未终止）。

**仍未知的那一个点**：包 SID 已写回令牌，但「只授包 SID」的对象仍被拒（文件读、目录枚举、
从该目录执行都测了）；为什么这个 SID 没有参与访问检查，**未验证**，不再扩展假设。

**量具事实（下一轮入口条件）**：从授权目录执行 exe 被拒，所有依赖外部客户端程序的网络探针
都不可用。下一轮要拿网络读数，探针必须走生产 `spawn_impl` 的真实管道 + 内嵌探针，
不依赖从目录执行 exe；这不是本轮任务。

**脚手架处置**：5 条 `#[ignore]` 取证测试已删除；2 条转为默认正控
（`restricted_token_write_scope`：能起、能写 `%TEMP%`、写 `C:\Windows` 被拒；
`appcontainer_token_identity_readback`：直读并断言包 SID）。文件内 `#[ignore]` 剩余 **0** 条。

**一句话结论**：Windows 上还没有把 AI 执行的命令关进「断网」的笼子里；这次只确认了令牌带包身份，
但系统仍不认它的授权，所以网络这一项按「未实现」交付。

| 判断 | 依据到哪一步 | 状态 |
|---|---|---|
| `CreateProcessAsUserW` 对「派生自调用者主令牌的受限令牌」是否免 `SeAssignPrimaryTokenPrivilege` | MSDN 语义 + pyengine 有 `CreateProcessWithTokenW` 回退（[runner:3259](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_runner.py#L3259)） | **未验证**（本机未单独跑非提权场景） |
| `WRITE_RESTRICTED` 对「读」不影响、对「写」全拦 | pyengine 生产实现 + 其限制 SID 只有 Everyone | **未验证**（本轮未做对抗实验，只在文档里推导） |
| AppContainer 不授 `internetClient` 即断网 | 管理员基座令牌下三类全通（**该读数已作废**，基座未降权）；低权令牌下探针起不来 | **未实现（定稿）**；三类目标没有有效读数 |
| 令牌到底有没有包身份 | `TokenIsAppContainer` / `TokenAppContainerSid` / 逐字节比对（§8.1） | **有**：`IsAppContainer=1`，SID 非空、len=40、与派生 SID 逐字节相等 |
| dup+属性 vs `CreateAppContainerToken` 的令牌差异 | 父进程直读 + 授权目录可枚举/可执行 | **已验证差异**：dup+属性无 `AppContainerSid`；`CreateAppContainerToken` 修正签名后 SID 写回，但授权仍不生效 |
| 低权基座令牌（LUA+Low）能否真正限制文件读 | 六处读对照（§6.5.8 七） | **部分验证**：工作区/`%USERPROFILE%`/`%TEMP%` 被拒；Program Files 量具失败；System32 可读 |
| 低权令牌下「授权目录是否可读」 | 同一目录里：`type` 文件成功、`dir` 目录被拒；改完整性标签前后不变（§6.5.8 七） | **按操作分裂**：文件（绝对路径）可读；目录枚举/切目录/从该目录执行**不成立**。完整性门假设**已否证** |
| 界面文案「高危任务专用」的定位 | 原先依据是被作废的低权读数 | **挂起，不定稿**；等有真隔离读数再定 |
| tokio 在 Windows 上的匿名管道实现方式（是否需要自建阻塞读线程） | 未读 tokio 源码 | **未验证**；实施 Step 1 前必须核对 |
| 二进制体积增量（此前估的 +2–4 MB 是安装包体积，不是本改动） | — | **未测量**；预期远小于该数（复用已链接的 `windows` crate），但不作承诺 |
| pyengine 的受限令牌路径在当前这台机器上的实际拒绝面 | 只有单元/集成测试，没有独立红队用例 | **未验证**；Step 2 的对抗用例就是补这一课 |

---

## 9. 本轮明确不做

- 不改 `core/src/**` 任何文件（本轮只出文档）。
- 不动 `scripts/package_full.cmd` / `scripts/package_app.cmd`。
- 不碰 `core/src/agent/subagent.rs`。
- 不 commit、不跑 `verify.sh --clean --all`、不调基线。
- 不在方案里替你做「默认断网」的产品决策。
