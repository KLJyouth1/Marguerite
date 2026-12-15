# 构建 / 测试复核报告 — `gateway/session_refs/parser`（2026-12-05）

- **执行者**：build-verify（只读复核，未修改任何源码；仅写本报告与命令日志）
- **工作树**：`D:\Downloads\Marguerite`，HEAD `55c28b78`；`core/src/gateway/session_refs/**` 目前**全部是未跟踪文件**（`git status` 显示 `??`），即上一轮会话尚未提交的新代码
- **时间窗**：2026-12-05 08:55:40 → 09:16:00（America/Los_Angeles，本机时钟）
- **目标目录**：`E:\cargo-target`（按任务指定的一次性环境变量；未写入任何脚本/配置，故 `check_drive_policy` 门禁不受影响）
- **结论**：**库（lib）可编译；clippy 门禁未通过；当前树的 test-profile 编译未取证（验证期间源码被外部会话改动）**

---

## 0. 一句话结论

| 判定 | 结果 |
|---|---|
| `cargo check -p marguerite-core --lib` | ✅ PASS（exit 0） |
| `cargo clippy -p marguerite-core -p marguerite-tui --all-targets -- -D warnings` | ❌ FAIL（exit 101，core 4 条 clippy 错误） |
| `cargo clippy -p marguerite-tui --all-targets --no-deps -- -D warnings`（隔离复测） | ✅ PASS（exit 0，tui 自身零告警） |
| `cargo test -p marguerite-core --lib --no-run` | ✅ PASS（exit 0，7m12s，已生成测试可执行文件） |
| **当前树是否可构建** | **库可以构建**（09:15:58 在冻结快照上复测 exit 0）；但 **clippy `-D warnings` 未绿**，按 AGENTS.md §8 不能声明「通过/完成」 |

> ⚠️ **必须先读 §2**：验证期间另有一个会话在改 `markdown.rs`（09:10:03）与 `structured.rs`（09:09:44），因此 §3 的 clippy/test 结果对应的是**改动前快照**；只有 §3 第 5 行（round-2 `cargo check`）是在**哈希冻结的当前快照**上取的证。

---

## 1. 环境与工具链

| 项 | 值 |
|---|---|
| cargo | `1.95.0 (f2d3ce0bd 2026-03-21)` |
| rustc | `1.95.0 (59807616e 2026-04-14)` |
| cargo 绝对路径 | `C:\Users\Administrator\.cargo\bin\cargo.exe` |
| `CARGO_TARGET_DIR` | `E:\cargo-target`（该目录已有历史构建产物，非全新编译） |
| 复核开始时在跑的进程 | 仅 `rust-analyzer`（PID 35000，07:57 启动）；**无 cargo / rustc 在跑**，无锁争用 |
| 复核结束时的进程 | 09:10 后外部会话开始自行编译（lead 于 09:16 通知），本复核随即停手，未再启动新的 cargo |

**环境坑（可复现）**：本会话的 PowerShell `PATH` **不含** `%USERPROFILE%\.cargo\bin`，
直接执行 `cargo check ...` 会报 `CommandNotFoundException`。所有命令均先执行
`$env:PATH = "C:\Users\Administrator\.cargo\bin;" + $env:PATH` 后才运行。

---

## 2. 验证期间源码发生漂移（关键证据）

parser 目录文件的 **SHA-256 前 12 位 + 修改时间**：

| 文件 | 08:55:59（复核开始） | 09:15:58（复核结束） | 变化 |
|---|---|---|---|
| `archive.rs` | `5A9A18E221B6` 08:30:20 | `5A9A18E221B6` 08:30:20 | 未变 |
| `markdown.rs` | `8783A1EEAE06` 08:34:19 | `F1983C3E2FDD` **09:10:03** | **被改** |
| `mod.rs` | `20090E048FAC` 08:54:40 | `20090E048FAC` 08:54:40 | 未变 |
| `structured.rs` | `6E1079B21BCB` 08:39:21 | `AA6906BDCC10` **09:09:44** | **被改** |

时间线：

```
08:55:40  复核开始（任务称文件停在 8:30-8:39）
08:54:40  mod.rs 最后一次修改（已晚于任务描述的时间窗）
08:56:24  round-1 cargo check        → 08:58:04 结束（100.5 s，exit 0）
08:58:13  clippy(core+tui)            → 09:03:40 结束（326.6 s，exit 101，4 条错误）
09:03:54  cargo test --lib --no-run   → 09:11:07 结束（433 s，exit 0）
09:09:44  structured.rs 被外部会话改写   ← 发生在 test 编译期间
09:10:03  markdown.rs 被外部会话改写     ← 发生在 test 编译期间
09:13:43→09:15:13  两次采样哈希完全一致，确认此刻已静止
09:15:20  round-2 cargo check（前后哈希钉死一致）→ 09:15:58 exit 0
```

**由此得到两条重要推论**：

1. clippy 的 4 条错误里，`markdown.rs:92`（`trim_split_whitespace`）在 09:10 编辑后**已从当前文件中消失**；
   另有一条行号从 386 移到 385。**当前树实际大概率只剩 3 条**（需复跑 clippy 确认，见 §7）。
2. `cargo test --no-run` 生成的二进制对应 **09:04 的快照**，不保证包含 09:09/09:10 的两次编辑；
   ⚠️ **「测试可编译」这一结论对当前树未取证**。

---

## 3. 命令 / 退出码 / 用时

| # | 命令 | 结果 | 退出码 | 用时 | 日志 |
|---|---|---|---|---|---|
| 1 | `cargo check -p marguerite-core --lib` | PASS（0 error / 0 warning，`Finished dev ... in 1m 40s`） | **0** | **100.5 s** | `cargo-check.log`（8 行） |
| 2 | `cargo clippy -p marguerite-core -p marguerite-tui --all-targets -- -D warnings` | FAIL（core lib 4 条 lint→error） | **101** | **326.6 s** | `cargo-clippy.log`（54 行） |
| 3 | `cargo clippy -p marguerite-tui --all-targets --no-deps -- -D warnings` | PASS（tui 自身零告警，`Finished ... in 2m 16s`） | **0** | **136.5 s** | `cargo-clippy-tui.log` |
| 4 | `cargo test -p marguerite-core --lib --no-run` | PASS（`Finished test profile ... in 7m 12s`，产出 `marguerite_core-ac512c64f7df6053.exe`，167,519,744 B） | **0** | **433 s** | `cargo-test-norun.log` |
| 5 | `cargo check -p marguerite-core --lib`（**当前冻结快照复测**） | PASS（前后哈希一致） | **0** | **36.9 s** | `cargo-check-r2.log` |

> 说明：第 2 行是任务要求的 core+tui 合并 clippy；core 先失败，**tui 在该次运行中未被 lint**。
> 为区分责任，另跑了第 3 行（`--no-deps` 只 lint `marguerite-tui` 本包），结论是 **tui 自身干净**。
> 所有退出码均为 `cmd /c "... > log 2>&1"` 后取 `$LASTEXITCODE`，**未经管道**。

---

## 4. `cargo check` 详情（前 60 行错误）

**错误数 = 0，警告数 = 0**，故「前 60 行错误」为空。`cargo-check.log` 全文（已去掉 PowerShell 对 stderr 的包装噪声）：

```
    Checking marguerite-core v0.2.25 (D:\Downloads\Marguerite\core)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 40s
```

round-2（当前快照）同样为 `Finished ... `，36.9 s 完成（增量命中）。

---

## 5. clippy 4 条错误（`-D warnings`，exit 101）

### 5.1 `core/src/gateway/session_refs/parser/archive.rs:156:19` — `clippy::manual_checked_ops`
```rust
152  let ratio = if declared == 0 {
153      0
154  } else if compressed == 0 {          // ← 手工判零
155      u64::MAX
156  } else {
157      declared / compressed            // ← 这里做除法（clippy 指 156:19 的守卫）
158  };
```
- **在当前文件中仍存在**（哈希 `5A9A18E221B6` 全程未变，行号 156 已用 .NET 逐行核对）
- 建议：`let ratio = if declared == 0 { 0 } else { declared.checked_div(compressed).unwrap_or(u64::MAX) };`

### 5.2 `core/src/gateway/session_refs/parser/markdown.rs:92:61` — `clippy::trim_split_whitespace`
```rust
92  if head.trim().len() > 40 || head.contains(' ') && head.trim().split_whitespace().count() > 2 {
```
- **已被 09:10:03 的编辑修掉**：当前文件中 `Select-String 'trim\(\)\.split_whitespace'` **零命中**（需复跑确认）

### 5.3 `core/src/gateway/session_refs/parser/markdown.rs:386:58`（当前行号 **385**）— `clippy::map_identity`
```rust
385  let detected = heading_role.or_else(|| inline.map(|(role, content)| (role, content)));
```
- **在当前文件中仍存在**（仅行号 386→385）
- 建议：`let detected = heading_role.or(inline);`（`Option` 原样传入，去掉恒等 `map`）

### 5.4 `core/src/gateway/session_refs/parser/mod.rs:245:1` — `clippy::too_many_arguments`（10/7）
```rust
245  pub(super) fn push_message(
246      document: &mut Document,
247      context: &mut Context,
248      role: &str,
249      text: impl AsRef<str>,
250      created_at: Option<String>,
251      _entry: Option<usize>,
252      _line: Option<usize>,
253      unparsed: bool,
254      tool_events: Vec<ToolEvent>,
255      extra: Map<String, Value>,
256  ) {
```
- **在当前文件中仍存在**（哈希 `20090E048FAC` 全程未变，行号 245 已核对）
- 建议（按侵入性从小到大）：
  1. 把 `created_at/_entry/_line/unparsed/tool_events/extra` 合并成 `struct MessageMeta`（最干净，改 3-4 处调用点）；
  2. 临时 `#[allow(clippy::too_many_arguments)]`（能过门禁，但属于绕过，需在 PR 说明里留痕）。

---

## 6. `cargo test --lib --no-run` 详情

```
   Compiling marguerite-core v0.2.25 (D:\Downloads\Marguerite\core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7m 12s
  Executable unittests src\lib.rs (E:\cargo-target\debug\deps\marguerite_core-ac512c64f7df6053.exe)
```
- 退出码 **0**，用时 **433 s**；产物存在：`E:\cargo-target\debug\deps\marguerite_core-ac512c64f7df6053.exe`（167,519,744 B，09:11:04）
- **未运行**任何测试（按任务要求，避免全量测试过慢）
- ⚠️ 该产物基于 09:04 快照，**不覆盖** 09:09:44 / 09:10:03 两次编辑（见 §2）

---

## 7. 阻塞清单（阻塞文件:行）

| 严重度 | 文件:行 | lint | 当前是否仍存在 |
|---|---|---|---|
| 阻塞 clippy 门禁 | `core/src/gateway/session_refs/parser/archive.rs:156` | `manual_checked_ops` | ✅ 是 |
| 阻塞 clippy 门禁 | `core/src/gateway/session_refs/parser/markdown.rs:385`（clippy 报 386） | `map_identity` | ✅ 是 |
| 阻塞 clippy 门禁 | `core/src/gateway/session_refs/parser/mod.rs:245` | `too_many_arguments`（10/7） | ✅ 是 |
| ~~阻塞~~ | ~~`markdown.rs:92`~~ | `trim_split_whitespace` | ❌ 已被 09:10 编辑修掉（待复跑确认） |

- **编译错误阻塞**：无。`archive.rs / markdown.rs / mod.rs / structured.rs` 在 `cargo check --lib` 下 **0 error**；上一轮会话曾导致的 `cargo check` 失败**已消失**。
- **真正的门禁阻塞**是 clippy `-D warnings`（AGENTS.md §8：`--all` 用 `--workspace --all-targets -- -D warnings`）。

---

## 8. 下一步最小修复

1. `archive.rs:156`：把「手工判零 + 除」换成 `declared.checked_div(compressed).unwrap_or(u64::MAX)`（保留 `declared == 0 → 0` 分支）。
2. `markdown.rs:385`：`heading_role.or_else(|| inline.map(|(r, c)| (r, c)))` → `heading_role.or(inline)`。
3. `mod.rs:245`：把 10 个入参收成 `struct MessageMeta`（首选），或显式 `#[allow(clippy::too_many_arguments)]` + 注释理由。
4. 修完后**在一份冻结快照上**按序复测（外部会话不再改文件时）：
   ```powershell
   $env:PATH = "C:\Users\Administrator\.cargo\bin;" + $env:PATH
   $env:CARGO_TARGET_DIR = "E:\cargo-target"
   cargo clippy -p marguerite-core -p marguerite-tui --all-targets -- -D warnings
   cargo test  -p marguerite-core --lib --no-run
   ```

---

## 9. 未验证 / 残余风险

| 项 | 状态 | 原因 |
|---|---|---|
| 当前树（09:10 版）的 clippy | **未取证** | clippy 跑在 09:03（改动前）；据源码静态核对预计剩 3 条，需复跑 |
| 当前树（09:10 版）的 test-profile 编译 | **未取证** | 测试二进制编译于 09:04–09:11，跨过了 09:09/09:10 两次编辑 |
| `cargo build --workspace` / 其它 crate 的 bin | **未验证** | 超出本次范围（任务只要求 core lib + core/tui clippy） |
| 全量测试通过率 | **未验证** | 任务明确「不要跑全量测试」 |
| `scripts/verify.sh --clean --all` | **未运行** | 本次是定向复核，**不构成 AGENTS.md §8 的完成声明证据** |
| 外部会话仍在编辑 | **风险** | 09:09–09:10 有两次写入；09:13:43→09:15:13 已静止，但随时可能继续 |

---

## 10. 证据文件

| 文件 | 内容 |
|---|---|
| `reports/cargo-check.log` | round-1 `cargo check`（exit 0） |
| `reports/cargo-check-r2.log` | round-2 `cargo check`（当前冻结快照，exit 0） |
| `reports/cargo-clippy.log` | core+tui clippy（exit 101，4 条错误全文） |
| `reports/cargo-clippy-tui.log` | tui 隔离 clippy（exit 0） |
| `reports/cargo-test-norun.log` | `cargo test --lib --no-run`（exit 0，7m12s） |

> 备注：`cargo-check.log` 中出现的 `NativeCommandError` 是 PowerShell 把 cargo 的 stderr 当错误记录包装所致，
> 非 cargo 报错；判定以 `$LASTEXITCODE` 与 `Finished` 行为准（本报告所有退出码均取 `$LASTEXITCODE`）。
