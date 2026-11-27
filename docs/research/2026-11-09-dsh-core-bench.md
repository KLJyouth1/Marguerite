# dsh 核实 · 核心对标 · 本轮落地（2026-11-09）

> 工作区：`D:\Downloads\Marguerite-wt-core-bench`（独立 worktree，分支 `feat/core-bench-dsh`）
> `CARGO_TARGET_DIR=E:\cargo-target-corebench` 不可用（E: 满盘，见 §4.1），实际 `D:\cz-corebench-target`；
> 未在主树跑 cargo，未跑 `verify.sh --clean --all`。

## 1. dsh 到底是什么（已核实，不靠记忆）

| 项 | 值 | 来源 |
|---|---|---|
| 项目 | `@deepseek-ai/dsh`（DeepSeek Harness） | 本地 `dsh-data/profiles/node_modules/@deepseek-ai/dsh/package.json` |
| 仓库 | https://github.com/deepseek-ai/deepseek-harness | `npm view @deepseek-ai/dsh@0.1.0-rc.7 repository.url` |
| 许可 | **MIT** | npm `license` 字段 + GitHub API `license.spdx_id` |
| 版本 | 本地 npm 包 `0.1.0-rc.7`；上游最新 tag `dsh-v0.2.2-rc.1` @ `66491b0` | `npm view` / GitHub `/tags`（默认分支 `master`） |
| 规模 | profile 里实装 **195** 个 `@deepseek-ai/*` 包，全部是 cordis 插件 | `ls dsh-data/profiles/node_modules/@deepseek-ai` |

**插件形态**（不是 JS 沙箱，也不是清单文件驱动）：cordis 依赖注入插件，两种形状——
① `export default class X extends Service`，构造签名 `(ctx, config)`，能力挂在实例方法上（如 `dsh-token-meter` 的 `estimateMessage`）；
② `export default { name, inject, Config, apply(ctx, config) }`（如 `dsh-time-context`）。
包由 npm 分发，运行必须同时有 Node 与 `@deepseek-ai/cordis`，且服务型插件常依赖 peer 服务（`dsh-session` / `dsh-llm`）。

**映射代价**（我们 → dsh 包）

| 我们的概念 | 可直接映射的包 | 代价 |
|---|---|---|
| 工具 | `dsh-tool-*`（bash / pwsh / fs / web / subagent / todo / str-replace-editor / ask-user） | 需 Node 侧车 + cordis 上下文；与我们既有同名工具**重复**，只值得「对照行为」而非全量替换 |
| 技能 | `dsh-skill` / `dsh-skill-filesystem` / `dsh-skill-badge` | 形态是 Markdown 技能目录，可直读；无需执行 JS |
| 能力包（策略/度量） | `dsh-token-meter`、`dsh-compaction`、`dsh-compaction-tool-result-pruner`、`dsh-spill-policy`、`dsh-tool-call-timeout-policy`、`dsh-llm-retry` | 纯策略/纯计算多，适合「真执行」接入；依赖 cordis 但可只实例化其一 |
| **不映射** | `dsh-client-ui-*`（约 40 个） | 是它自己的前端面板，跟我们的 Vue 控制台无对应关系 |

## 2. 后端/核心对标（只写真看过的行）

| 维度 | 状态 | 证据 | 差在哪 |
|---|---|---|---|
| 工具执行超时 | **已有可用** | `core/src/security/exec.rs:177-220` 超时 → `taskkill /T` 整树 + 回收校验 | 无（这条是本仓做得比很多开源 CLI 好的地方） |
| 工具取消 | **此前半程 → 本轮修好** | `core/src/gateway/chat.rs:1419-1445`（`chat.abort` → `handle.abort()`）；`gateway/line.rs:991-996` 只登记取消表 | `kill_on_drop` 只杀直接子进程：`cmd /C node …` 的孙进程在「已取消」后继续跑 |
| 流式输出/打断 | **已有可用** | `core/src/agent/stream_loop.rs:47-127`（`AgentEvent` 分类、doom-loop 阈值） | 打断后的进程收尾依赖上一条，本轮补齐 |
| 上下文管理/压缩 | **已有可用** | `core/src/agent/runtime.rs:705`（`optimize::compact_window`）、`core/src/context/middle_truncate.rs` | 摘要与截断两套口径未统一（本轮未动） |
| 错误恢复/重试 | **已有可用** | `core/src/model/failure_policy.rs:358`（429 → `RateLimited` 分类）、`model/error_taxonomy.rs:102`、`model/router.rs:921`（全候选同类失败时短路） | 重试策略在模型层已按类型分流；**工具层**重试仍由各工具自己写 |
| 沙箱/权限 | **已有可用** | `security/exec.rs` 的 scope 分支、`CommandGuard`、`Preflight`（L2 正则 + L3 扫描）、`SsrfGuard` | 审批超时路径本轮未复核 |
| 并发/资源限制 | **半程** | `core/src/agent/tool_cycle.rs` 顶部引入 `Semaphore` + 每工具超时策略 | 没有「在跑进程树登记表」，会话结束时无法兜底清扫；本轮用 drop 路径覆盖，未做登记表 |

## 3. 本轮落地的两项

### 3.1 取消必须真停下（`core/src/security/exec.rs`）

- 做法：`ProcessTreeGuard` 在**执行 future 被 drop 时**同步 `taskkill /F /T`（Unix 用进程组 `SIGKILL`），
  超时路径与取消路径共用同一个 `kill_tree_sync`，避免两套实现漂移。守卫声明在 `child` 之后，
  保证「先杀树、后由 tokio 收直接子进程」的顺序。
- 用户能感知到：点「停止」后 `npm run dev` / `node` / `ffmpeg` 这类孙进程真的退出，端口、CPU、文件都不再被占用。
- 以前为什么没有：一直只有超时路径杀树，取消走 `handle.abort()` → `kill_on_drop` 只覆盖直接子进程；
  取消表只保证「界面别撒谎」，没保证「进程真死」。
- 用例：`aborting_exec_kills_the_whole_process_tree` —— 命令派一个约 3.5s 后才写文件的孙进程，
  300ms 时 abort，5s 后断言文件不存在；对照组（不 abort）必须先写出文件，否则断言是空断言。

### 3.2 dsh 插件真执行（`tools/dsh-host/host.mjs` + `core/src/harness/dsh_plugin_host.rs` + `dsh_plugin` 工具）

- 做法：Node 侧车按 cordis 两种插件形状加载包并调用一个方法；Rust 侧起进程、喂一行 JSON、收一行 JSON，
  **超时杀进程树**、**失败关闭**（加载失败/方法缺失/抛错/超时都返回错误码）、**每次调用记 plugin/method/elapsed_ms/ok**。
- 真插件验证（已跑）：`@deepseek-ai/dsh-token-meter` 的 `estimateMessage` 返回 `15`，`elapsed_ms=1491`。
- 用户能感知到：模型可以直接用 dsh 生态的真实实现（先落地 token 计量口径），而不是我们在 Rust 里再猜一遍。
- 以前为什么没有：`dist/market/dsh-manifests/*.plugin.json` 每条都写着「不执行 Cordis 插件，entry 恒为 null」——
  只有声明、没有执行面。
- 用例：`dsh_plugin_host::tests`（服务型加载/正常返回、抛错原样上报、未知方法失败关闭、未知插件失败关闭、卡死方法超时且不拖到 30s）。

## 4. 验证（本轮实测，2026-11-09 深夜）

### 4.1 构建环境的三处坑（先说清楚，否则「跑通」不可复现）

| 坑 | 实测证据 | 处理 |
|---|---|---|
| `rustc` **垫片自身卡死** | `rustc -vV`（`~/.cargo/bin/rustc.exe`）25s 不返回、CPU 0；直连 `~/.rustup/toolchains/1.95.0-…/bin/rustc.exe -vV` 26ms 返回 | cargo 必须直连工具链，并设 `RUSTC`/`RUSTDOC` 指直连路径 |
| `E:` 被别的会话塞满 | `E:\cargo-target` = **110.19 GB**，`E:` 仅剩 0.27 GB；进程锁表里 27 个 cargo 全 CPU 0（死等包缓存锁） | 私有 `CARGO_HOME=E:\cargo-home`（registry 用目录联接指向共享缓存，绕开 `~/.cargo/.package-cache-mutate` 的 19 进程死锁） |
| `E:` 放不下产物 | 首批 1159 个依赖编完 `E:` 只剩 0.61 GB，继续会爆盘 | **偏离**：`CARGO_TARGET_DIR=D:\cz-corebench-target`（D: 空余 112 GB），并 `CARGO_PROFILE_DEV_DEBUG=0 / CARGO_PROFILE_TEST_DEBUG=0` 压体积 |

### 4.2 用例结果（真实输出）

```
# dsh 宿主（5 条）
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 5922 filtered out; finished in 1.38s
   service_plugin_method_returns_real_value / method_that_throws_is_reported_not_swallowed
   unknown_method_fails_closed / unknown_plugin_fails_closed / hanging_method_times_out_and_is_killed

# security::exec 整模块（12 条，含既有 11 条无回归）
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 5915 filtered out; finished in 14.94s
   security::exec::tests::aborting_exec_kills_the_whole_process_tree ... ok
```

真插件（Node 侧，两次独立复跑）：`@deepseek-ai/dsh-token-meter` 的 `estimateMessage`
对 41 字符消息返回 `15`，`elapsed_ms` 1445–1491。

### 4.3 「把逻辑改坏 → 用例会红」的反向验证

| 变异 | 期望 | 实测 |
|---|---|---|
| `ProcessTreeGuard::new` 改 `armed: false` | 取消用例红 | `panicked … 取消后孙进程仍在运行并写出了 "D:\temp\…\late.txt"（伪取消）`，`1 failed`（exit 101） |
| `host.mjs` 的方法异常分支改 `return {ok:true, value:null}` | 抛错用例红，其余 4 条绿 | `method_that_throws_is_reported_not_swallowed ... FAILED`，`4 passed; 1 failed`（exit 101） |

两处变异均已还原，还原后上面的 5 绿 / 12 绿即为最终读数。

### 4.4 夹具本身被验证过（两次假通过都被抓住）

1. 第一版夹具用 `call "绝对路径"`：`exec_direct` 走 `cmd /C`，Rust 把内层引号转义成 `\"`，cmd 不认 →
   命令静默失败、退出码 1，对照组断言「测试本身失效」直接红。改为**相对名、不加引号**。
2. 本机 `C:\Python314\Scripts\ping.py`（impacket 版）遮住系统 `ping`，裸写 `ping` 抛 Python traceback →
   退出码 1。夹具改为 `%SystemRoot%\System32\ping.exe`。
3. 对照组被提到实验组**之前**，并加 `exit_code == 0` 断言：夹具坏掉时先红，不会让「取消后文件不存在」
   退化成空断言。

### 4.5 没做的（不写成通过）

- 未跑 `cargo clippy`（本轮只验证用例与行为；clippy 需另起一轮产物，且主树在打包）。
- 未跑 `scripts/verify.sh --clean --all`（任务硬约束明确禁止）。

