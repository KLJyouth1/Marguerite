<!-- 本册于 2026-11-12 从 docs/agents/02-build-and-test.md 按主题拆出（构建 / 磁盘 / 打包前手工检查）。
     正文逐字节搬运，未删改；各节上方 source 注释标出原行区间，可逐行对账。
     原册保留「测试与门禁」主题，见 02-build-and-test.md 顶部指针。 -->
## 2B. 构建、磁盘与打包前手工检查

<!-- source: 02-build-and-test.md L27-L61 -->
### 构建磁盘闸（2026-11-12 事故后强制）

**发生过什么**：2026-11-12 05:10，`D:\cargo-target` 涨到 **75.87 GB**，D 盘可用空间归零，写入返回 `os error 112`（磁盘空间不足），`core/src/gateway/chat.rs` 被写成 **0 字节**，7800 多行源码全丢（`git cat-file -s HEAD:core/src/gateway/chat.rs` = 352,813 字节，可从 HEAD 恢复，但工作区里未提交的改动已不可找回）。构建产物吃满盘会**写坏源码**，这条只能机械拦。

**三条硬规则**：

1. **任何线都不许在 C 盘做全量构建**。`CARGO_TARGET_DIR` / `UV_CACHE_DIR` 落在 C 盘，闸门直接拒绝，不看剩余空间。
2. **D 盘（及各构建盘）的构建目录要定期回收**。`D:\cargo-target` 下按「最久未用 + 体积最大」清，只删构建产物（`target` 类目录可永久删）。`guard-internal` / `guard-public` 是打包线在用的落点，清理前先确认没有 `.cargo-lock` 被持有。
3. **日志里出现 `os error 112` 必须立刻停止全部写入并上报**。不要重试、不要「再跑一次试试」—— 那一刻任何写操作都可能把另一个文件截断成 0 字节；先腾空间，再从 HEAD 恢复被截断的文件。

**闸门脚本**：`scripts/check-build-disk.py`（纯标准库）

```bash
python scripts/check-build-disk.py                       # 检查 CARGO_TARGET_DIR（未设则 D:\cargo-target）
python scripts/check-build-disk.py --path D:\cargo-target\guard-internal
python scripts/check-build-disk.py --threshold-gb 200    # 负控：阈值调高必须 REFUSE + exit 1
```

判据：目标盘可用 < `MARGUERITE_BUILD_MIN_FREE_GB`（默认 **30 GB**）或目标落在 C 盘 → `BUILD-DISK: REFUSE`，exit 1，并打印扫描根下占用前 10 名。通过时只读一次卷信息、不遍历目录（快）；找不到 `python` 也按拒绝处理（读不到剩余空间就不开工，不猜）。

**接线位置**（两者都是 fail-closed，`exit /b 1`）：

- `scripts/build-env-guard.cmd` —— `package_full.cmd` Step 0b 调用，检查 `MARGUERITE_CARGO_TARGET_ROOT`；
- `scripts/build-target.cmd` —— 各构建脚本设置 `CARGO_TARGET_DIR` 的共用入口，检查解析后的 `CARGO_TARGET_DIR`。

**负控（必须能复现拒绝）**：

```bat
set MARGUERITE_BUILD_MIN_FREE_GB=200
call scripts\build-env-guard.cmd internal    :: 期望 exit 1 + REFUSE
```

2026-11-12 实测：默认阈值下 `E:` 300.09 GB / `D:` 66.87 GB 均 PASS；`build-env-guard.cmd` 阈值 200 → REFUSE + exit 1（列 `routing` 4.67 GB / `guard-internal` 3.97 GB / `guard-public` 0）；`build-target.cmd` 阈值 400 → REFUSE + exit 1。



<!-- source: 02-build-and-test.md L143-L196 -->
### 磁盘与任务产物硬约束（2026-11-03；E 盘策略 2026-11-10 废止、2026-11-12 复测后降级为告警）

- **E 盘构建盘判据（2026-11-10 判禁用 → 2026-11-12 复测后降级为告警）**：2026-11-10 曾实测原始读 `4 MB @offset 0` **300 s 不返回**（探测进程只能被杀）、根目录枚举 1–7 s/次，据此把 E 判为「硬件层读不返回」的禁用盘。**2026-11-12 05:51 在同一台机器复测，原判据已过期**：3 轮顺序读（64 MB/轮）**124.3 / 1535.3 / 1515.2 MB/s**，随机读 200×4 KB 的 p50 **0.373 / 0.007 / 0.006 ms**、max 2.176 ms，写入 32 MB + fsync **314.8 / 321.0 / 299.4 MB/s**，回读 **1611.2 / 1510.2 / 1659.2 MB/s**，根目录枚举 517 项 **0.5 ms**、目标目录 18 项 **2.2 ms**，**3 轮 0 错误码、0 超时**，可用空间 300.01 GB 前后不变（探测目录已删）。**因此 `scripts/check-drive-policy.py` 对 E 盘从「判红禁用」降级为「告警、不判红」**（`--strict` 可恢复判红）；但**默认构建盘仍为 D**，不因复测通过就把默认值改回 E。E 盘上已存在的构建产物按「归属未确认 → 只读、不删」处理。**C 盘永久禁止全量构建**，由 `scripts/check-build-disk.py` 独立拒绝对待，不受本条降级影响。**容量读数不许写死成一个数**：同一天不同会话把 E 的可用空间报成 0 B / 0.27 GB / 2.54 GB（同一读数里总量 931.5 GB），引用时必须**带测量时刻、按区间写**，不要拿过期死数推理。
- 所有 agent 任务产物（中间文件、截图、报告、探针输出）必须写入 `D:\agent-work\<task-slug>\`；禁止把任务产物写到 `C:\Users\...`。读取用户明确提供的文件不受此限，用户上传件仍不得修改。
- Rust 构建统一使用 `CARGO_TARGET_DIR=D:\cargo-target`；需要并发隔离时用 `D:\cargo-target\<task-slug>`，禁止在 C 盘新建 target，也禁止再把默认值指回 E 盘。D 盘上正在使用的构建目录不得清理。
- **`CARGO_TARGET_DIR` 的来源（2026-11-10 逐处实测，排查「50 分钟只烧 12 秒 CPU」时定位）**：仓库里**没有任何一处**设置它 —— `.cargo/config.toml` 无 `target-dir`、`scripts/verify.sh` 无该变量、根 `.env` 无 CARGO 相关行。真正生效的是**本机环境变量**：`Process` 级曾指向 **E 盘上的 `cargo-target` 目录**（由启动本会话的父进程继承）、`User` 级已改为 `D:\cargo-target`、`Machine` 级为空。**结论：这是本机环境问题，不是仓库级缺陷，不要在仓库配置里为某台机器改默认值。**
  **后果（不显式设置就会踩）**：继承到满盘的 E 时，cargo 拿 target 锁 → 写产物 → `ENOSPC` → 重试，表现为「长时间不动、CPU 几乎为零」，或直接磁盘不足失败；E 盘上那个 `cargo-target` 目录实测 **110.48 GB / 224,467 个文件**（2026-11-10 只读探测）。所以**在本机开新 shell 后先显式 `CARGO_TARGET_DIR=D:\cargo-target`**（PowerShell：`$env:CARGO_TARGET_DIR='D:\cargo-target'`）再跑任何 cargo 命令。E 盘上那份按「归属未确认 → 只读、不删」处理。
- **构建前置检查：rustup 垫片（2026-11-10）**。`~/.cargo/bin/{rustc,cargo,rustdoc,clippy-driver}.exe` 是 **rustup 垫片**（本机实测：**0 字节符号链接 → `rustup.exe`**，由 rustup 按 `argv[0]` 决定转发哪个工具，`Get-Item` 显示 `LinkType=SymbolicLink`）。它们在调用真实工具链前要解析 `rust-toolchain.toml` / `settings.toml`，这一步可能**以 0 CPU 阻塞**，现象与「磁盘 I/O 卡住」几乎一样。本机 4 组实测**均未复现** 25 s 卡顿（正常 `rustc -vV` **0.58 s**；未安装 channel → 0.48 s 快速报错；`RUSTUP_DIST_SERVER` 指向黑洞 + 未安装 channel → 2.75 s 快速报错；直连真实工具链 0.63 s），所以「垫片卡 25 秒」在本机仍是**未复现报告**，不是结论。
  **一句话探测（构建前先跑，超 5 s 就换直连）**。两种 shell 各一份，**别混用**：本机是 PowerShell，
  `timeout` 在那里解析到 `C:\Windows\System32\timeout.exe`（等按键的暂停命令），把下面的 bash 版贴进
  PowerShell 会直接挂住等你敲键——比不检查更糟。

  ```bash
  # bash / Git Bash
  timeout 5 rustc -vV >/dev/null 2>&1 || { echo "SHIM_STALL"; \
    T=1.95.0-x86_64-pc-windows-msvc; \
    export RUSTC="$HOME/.rustup/toolchains/$T/bin/rustc.exe"; \
    export RUSTDOC="$HOME/.rustup/toolchains/$T/bin/rustdoc.exe"; }
  ```

  ```powershell
  # PowerShell（本机默认；2026-11-10 实测：正常 30 ms 走 OK 分支，模拟卡死 5014 ms 走 SHIM_STALL 并 Kill）
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = 'rustc'; $psi.Arguments = '-vV'
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
  $proc = [System.Diagnostics.Process]::Start($psi)
  if (-not $proc.WaitForExit(5000)) {
      'SHIM_STALL'; try { $proc.Kill() } catch {}
      $T = '1.95.0-x86_64-pc-windows-msvc'
      $env:RUSTC   = "$env:USERPROFILE\.rustup\toolchains\$T\bin\rustc.exe"
      $env:RUSTDOC = "$env:USERPROFILE\.rustup\toolchains\$T\bin\rustdoc.exe"
  }
  ```

  **判别「垫片卡住」还是「已进编译器卡在 I/O」**：看 rustc 进程的可执行文件路径 —— 停在 `~\.cargo\bin\rustc.exe` 且 CPU 增量 0、无子进程 = **垫片解析阶段**；路径是 `~\.rustup\toolchains\<tc>\bin\rustc.exe` = **已进编译器**，卡在别处（如 E 盘 I/O）。
  **代价（版本漂移）**：`RUSTC`/`RUSTDOC` 直连会**绕过** `rust-toolchain.toml` 的自动切换。本仓因 yrs 0.27.3 硬要求 rustc ≥ 1.95.0，直连后若锁文件升级而环境变量没同步改，就会静默用旧编译器（E0658 或产物与 CI 不一致）。因此直连只是「确认垫片卡住」时的临时手段，且必须写完整三平台名；`cargo clippy` 走 `clippy-driver` 垫片，`RUSTC` 直连覆盖不到它。
- **E 盘占用结构未知（2026-11-10，只登记、不处置）**：E 盘除 `cargo-target`（约 110 GB）外，还有约 **819 GB** 归属未明的占用。本轮**没有枚举**（读请求不返回），也**没有得到授权**。它不在任何清理/修复计划里：在用户确认「盘上有没有必须保住的数据」之前，对它**不做遍历、不写入、不删除、不 `chkdsk`**。本条是台账留痕，不是待办。
- 用户级 `TEMP` / `TMP` 固定为 `D:\temp`；npm 缓存为 `D:\caches\npm`，pip / uv / Playwright / Cargo 缓存统一 `D:\caches\...`（原 E 盘缓存目录随 E 盘一并废止）。工具支持 junction 时保留原默认路径的 junction，不得再把数据复制回 C。
- agent 日志必须落在对应 `D:\agent-work\<task-slug>\` 内；单文件达到 **64 MiB** 必须滚动，最多保留 **5 个滚动文件**。`scripts/disk-hygiene.ps1 -Apply` 每日清理超过 **3 天**的临时文件、旧日志与已完成任务的非证据中间产物；`outputs/`、数据库、截图/JSON/文本证据、git、仓库 `node_modules`、`.trae-cn/memory` 与 `.trae-cn/attachments` 永远保留。
- 每日 `-Report` 快照写入 `D:\agent-work\disk-hygiene\`；`python scripts/check-disk-budget.py` 要求 C 可用空间 **≥ 30 GiB** 且最近快照窗口内 C 与受监视目录增长均 **≤ 2 GiB/天**。快照历史不足返回未验证，不得当成通过。
  ⚠️ **它不是 `verify.sh` 的检查项**（2026-11-09 更正口径）：脚本读本机 `%LOCALAPPDATA%\Marguerite\disk-hygiene\latest.json` 的连续快照，干净 clone 与 CI 都没有这份历史，接进统一闸门只会在 CI 里恒为「未验证」。它**仅限**每日磁盘卫生工作流的手动工具（`scripts/disk-hygiene.ps1` 产快照后单独跑，不覆盖 CI 与干净 clone）；`verify.sh` 里没有它的调度，别把它当成 `--all` 已覆盖。
- 路径审计：`verify.sh` 的 `mktemp` 继承 `TMP`（本机现为 D 盘）；`package_app.cmd` 与 `package_full.cmd` 的默认隔离 target 实际取自 `installer/build.ps1` 与 `scripts/package_channel.ps1` 的 `D:\cargo-target` 基线（可用 `MARGUERITE_PACKAGE_TARGET` / `MARGUERITE_FULL_TARGET` 指定子目录，`MARGUERITE_CARGO_TARGET_ROOT` 改根）。修改这些脚本时不得引入 C 盘默认大文件路径，也不得把 E 盘写回默认值。
- **防复发门禁（`scripts/check-drive-policy.py`，2026-11-10 接入）**：扫描「生效指引」范围 —— `AGENTS.md` / `README*.md` / `CONTRIBUTING*.md` / `docs/agents/**` / `docs/*.md` / `scripts/**` / `installer/**` / 根级 `*.cmd|*.ps1|*.sh`，**不含** `docs/audit|docs/design|docs/research|docs/agent|docs/legacy` 与 `artifacts/` 这类历史快照（它们记录的是当时事实，改它等于篡改证据）。只要这些生效位置再出现把 `CARGO_TARGET_DIR` / agent 产物 / 缓存默认指向 E 盘的写法，或 `disk-hygiene.ps1` 的 `-Drives` 默认集合重新含 E，即判红；`--self-test` 带正反 fixture 自证判据会咬人。

### `Cargo.lock` 必须与清单自洽（2026-11-09）

- **规则**：改了任何 `Cargo.toml` 的依赖（**含可选依赖**，如 `gui/src-tauri` 的 `ring` / `ureq`）就必须同步提交 `Cargo.lock`。
  判定命令：`cargo metadata --format-version 1 --locked` 必须 `exit 0`，且运行前后 `git hash-object Cargo.lock` 不变。
- **为什么**：2026-11-09 实测 HEAD 的锁缺 `ring` 的 `constant_time_eq` / `zeroize_derive`，于是**每一次** `cargo build`
  都会静默补两项并把工作区弄脏 —— 发布物于是在「HEAD 的锁」与「构建后的锁」之间说不清来源。靠构建自动补不是修复。
- **还原锁只许字节级**：`git show HEAD:Cargo.lock` 直接重定向到目标文件（PowerShell 的 `>` / `Out-File` 会写成 UTF-16，
  字节立刻对不上）；还原后用 `git hash-object` 与 `git rev-parse HEAD:Cargo.lock` 比对，必须相等。


<!-- source: 02-build-and-test.md L215-L231 -->
### 打包前必须手工跑的检查（不在 `verify.sh` 档位内）

> 判据：这些检查依赖「本机装过 / 正在运行 / 真实产物」，在干净 clone 与 CI 上只能得到 exit 2（UNVERIFIED），
> 而 `[SKIP]` 永远不算通过（AGENTS.md §8）。所以它们不进任何档位，改为**人工执行并留读数**；
> 不进档位 = `gate-facts.json` 的 `--all` 计数（57）不变，无需同步。

| 检查 | 命令 | 通过判据 | 不通过怎么办 |
|---|---|---|---|
| 安装包与源码同源（四层生效链 + 安装包指纹） | 打包前：`python scripts/check-effective-chain.py`；打完包、装完后：`python scripts/check-effective-chain.py --strict-installer` | exit **0**（四层一致，且安装包不旧于运行二进制） | exit 1 = 有 DRIFT，逐条按输出修；exit 2 = **无法验证**，补装 / 启动后再跑，**不得当通过** |
| 门禁探针（证明某道门禁真的会红） | `python scripts/probe-gate.py --gate "<门禁命令>" --file <被守护文件> --append "<注入内容>"` | 末行 `PROBE probe_exit=<n≠0> clean_exit=0 restore_sha_ok=True` | `probe_exit=0` = 这道门禁不会红，按「等于不存在」处理；`restore_sha_ok=False` = 目标文件未逐字节还原，立即从备份恢复 |
| 升级保留策略（`scripts/probe-upgrade-retention.ps1`） | **release/upgrade 线**在**每次改动升级/回滚保留策略后、以及每次打包前**跑：`powershell -NoProfile -File scripts/probe-upgrade-retention.ps1` | exit **0**（保留项与夹具一致） | exit 1 = 策略与实现漂移，按输出修。它是**手动探针**，刻意不接 `verify.sh` 的档位（依赖本机构建产物与安装态，干净 clone 与 CI 取证不了）。2026-11-13 起文件名去掉 `check-` 前缀：`check-gate-coverage.py` 只把 `check-*` 当门禁候选，旧命名让它被报成「未登记孤儿」并判红，进而**阻断阶段 A、使阶段 C 全部真实测试成为 `NOT_RUN`**。改名后功能不变、门禁强度不变、`gate-coverage-baseline.json` 未动；如需恢复门禁身份，改回原名并接进某个档位即可 | <!-- 边界：仅 release/upgrade 线手动执行，不进 verify.sh --all，CI 不取证 -->

> 探针细则（2026-11-11，来自提示词汇编附录 G3.3）：
> 任何「门禁已通过」的声明都要附 `probe_exit` 与 `clean_exit` 两个真实数字，没有这对数字按「未证明」处理。
> `probe-gate.py` 用**备份 + 逐字节还原 + sha256 复核**，不执行 `git checkout --`，因此不会销毁工作区里尚未提交的改动；
> 它只做单文件单次注入，跨文件/跨服务门禁仍需人工设计注入点。工具自带 `--self-check`（8 行内证明它会判红也会放行），
> 自检不通过时工具本身退出 1。**它不进 `verify.sh` 任何档位**（同本节其余项），所以 `--all` 的 57 项计数不变。

