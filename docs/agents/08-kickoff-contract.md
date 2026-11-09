<!-- 2026-11-09 由「172 条规则载体化审计」的结论落成。
     审计口径：284 条原始候选去重为 172 条，其中真规范 78 条、过期任务边界/状态快照 76 条、
     已知缺陷 18 条（缺陷不是规则）；gotchas 70 条中约 50 条只是排障记录、无 SHOULD/NEVER 语式；
     载体分布里「技能触发」为 0 条（本册配套技能 .trae/skills/marguerite-kickoff-contract 就是为补这个空集）。
     本册只放 20 条核心规则；每条必须写清「什么时候触发」与「违反的判据」。
     维护：本册 ≤ 32 KiB（scripts/check-doc-size.py 机械核对）；涨破时按 R 组拆到 docs/agents/kickoff/。
     本册不替代 AGENTS.md §8（发布门槛权威），而是它的判定细则。 -->

# 8 分册 · 开工契约（20 条可判定规则）

> 为什么存在：本项目 159 KB 的 AGENTS.md 加上长期记忆，把真规范稀释到「读不到第 60 条之后」；
> 而规则失效的真实机制不是执行力，是**判据与门禁方向相反、规则互相冲突、有效规则被无关内容淹没**。
> 所以这里只留 20 条，每条都是可判定的：给你「什么时候该想起它」和「违反时长什么样」，
> 不给口号，不再写某天某次的执行结果。

## A. 开工 30 秒：触发词 → 规则

| 你正在做 / 听到的话 | 先读 |
|---|---|
| 说「完成 / 已修复 / 通过 / 构建好了」 | R1 R2 R3 |
| 跑 `verify.sh`、看到 `[SKIP]`、想「先跑个快的」 | R2 R3 R4 |
| 新增/修改门禁脚本、调 `--all`、动基线 | R4 R7 R17 |
| 门禁变红、想放宽断言 / 改测试 / 加 `#[allow]` | R7 R13 |
| 工作区有别人的改动、并发会话、构建锁冲突 | R8 R9 |
| 用户说「还是有问题」、改了配置没生效、交付安装包 | R10 R11 |
| 修一类缺陷（静默失败、越界、审批绕过） | R5 R6 |
| 写测试：单例、环境变量、临时目录、git 对象库 | R12 R13 |
| 改 README / docs / 官网 / CLI 手册里的数字 | R14 R17 |
| 写「已接入 / 支持 / 可用」 | R15 |
| 提交、打包、发版 | R16 R17 R18 |
| 新增 socket 监听、改网关/ACP/Tauri 壳 | R19 |
| 只改 Rust 或只改 pyengine 一侧的能力 | R20 |

## B. 20 条规则

每条固定三段：**触发**（什么时候必须想起）/ **违反判据**（出现即违约，不看动机）/ **载体与复核**（去哪查、跑什么）。

### R1 无新鲜验证证据，不得声称完成

- **触发**：任何准备说出「完成 / 通过 / 已修复 / 已构建」之前；用户说「还是不行」之后要复答时。
- **违反判据**：出现「应该没问题 / 大概可以 / 看起来对了 / 似乎通过了」；用「之前跑过」「linter 过了」「文件存在」代替本次验证；给出结论却没有本次运行的退出码与计数；把子代理回传的「我改好了」当作完成证据。
- **载体与复核**：`AGENTS.md` §8 铁律；`core/src/governance/completion_gate.rs`（产出后四检查 + 自报文件落盘核验）；技能 [`docs/agents/skills/marguerite-kickoff-contract/`](skills/marguerite-kickoff-contract/SKILL.md)（`.trae/skills/` 只是本机安装副本）。

### R2 完成凭据 = `--clean --all` 全绿 + 机器戳记

- **触发**：宣布完成前；交付二进制、安装包、报告等产物前。
- **违反判据**：只跑 `--fast` / `--core` / `--governance` 就宣称「全量绿」；缺 `--clean`（增量缓存会掩盖库级编译错误，使「上次绿」误导本次）；退出码经管道取得（`cmd | tail -30` 报的是 `tail` 的状态）；凭据里没有「时间戳 + 每条 `[PASS]` + 退出码 0 + 测试计数」四件。
- **载体与复核**：

  ```bash
  bash scripts/verify.sh --clean --all > /tmp/verify.log 2>&1; echo VERIFY_EXIT=$?
  ```

  报告时引用 `VERIFY_EXIT` 与汇总行，不引用管道尾部。

### R3 `[SKIP]` 永不算通过

- **触发**：汇总里出现 `SKIPPED`；本机缺 cargo / npm / python / ffmpeg 等工具。
- **违反判据**：把「未验证，不计入通过」写成「通过」；因工具缺失静默变绿；用 `|| true`、`-ErrorAction SilentlyContinue`、空 catch 把跳过原因吞掉；`--governance` 的 exit 0 被当作完成声明（它不含编译与测试）。
- **载体与复核**：`scripts/verify.sh` 的独立 `SKIPPED` 列表与汇总行；`AGENTS.md` §8「跳过 ≠ 通过」。

### R4 判据集合 = 全量调度项

- **触发**：新增/修改任何门禁脚本；调整 `--all` 组合；声明「全量门禁通过」。
- **违反判据**：脚本写好了但没被 `verify.sh` 调度（审计实测：**6 个较新门禁脚本未接线**，`check-commit-consistency.py` 零接线，见 [已知缺陷 backlog](../audit/2026-11-09-known-defects-backlog.md)）；`--all` 的条目数与 `python scripts/check-readme-claims.py` 实测不一致（2026-11-09 实测 **48 项**，以该脚本输出为准，不抄旧数字）；具名守卫从 `--all` dispatch 摘除而覆盖审计仍绿。
- **载体与复核**：`scripts/verify.sh`；`scripts/gate-guard-manifest.json`；`scripts/check-gate-coverage.py`；`scripts/check-readme-claims.py`。

### R5 半修禁令

- **触发**：修一类缺陷时发现同类不止一处（静默失败、越界写、审批绕过、拷贝函数…）。
- **违反判据**：只改被点名的那一处，同类仍在（如 `build.rs` 多个拷贝函数只加固一个）；「先交这个，剩下的下次」却没有落进 backlog；同一批里改一半留一半，且没有在交付说明里写明剩余面。
- **载体与复核**：[gotchas/05-release-hygiene-and-delivery.md](gotchas/05-release-hygiene-and-delivery.md)（半修陷阱实例）；本册 R6。

### R6 静默失败必须可见

- **触发**：写盘、网络、持久化、RPC 返回处理；看到 `let _ =`、`unwrap_or(true)`、`if let Ok(_)`、`|| true`、空 `catch`。
- **违反判据**：失败被吞后仍返回成功；修复没有配套「先红后绿」的测试（构造写失败并断言不再返回成功）；为了编译通过又把错误吞回去；远程/本地失败被同一种「已降级」文案掩盖。
- **载体与复核**：`scripts/check-silent-failures.mjs`；`core/src/governance/completion_gate.rs`；[gotchas/04-gateway-sidecar-and-engine-semantics.md](gotchas/04-gateway-sidecar-and-engine-semantics.md)。

### R7 门禁只许收紧

- **触发**：想让门禁变绿；想改基线、扫描器规则、断言阈值、allowlist。
- **违反判据**：改 `scripts/hardcoded-baseline.json` 让命中变少；放宽扫描器直到「不报」而不是修真实缺陷；给断言加 `#[allow]` / `#[ignore]`；把期望值改成「当前实现」；删掉检查项而不写 NOT_RUN。
- **载体与复核**：`scripts/check-hardcoded-values.py`；`scripts/check-assertion-strength.mjs` + `scripts/assertion-weakening-baseline.json`；`AGENTS.md` §8。

### R8 归属判定三分类

- **触发**：工作区有并发/他人改动；门禁变红；准备「清理工作区」。
- **违反判据**：报告里出现「无法判断归属」的条目；把他人改动算作本路修复；用 `git checkout / restore / stash` 清场（本仓长期有未提交改动，明令禁止）；未看 `git status --short` + `git diff --stat` + 文件 mtime 就假定红的是自己改的。
- **载体与复核**：每个文件必须标为「本路修复」/「他人改动（未动）」/「已读无问题」；`git status --short`、`git diff --stat`。

### R9 并发隔离

- **触发**：与其他会话/任务同仓并行；启动 cargo / tauri / 测试；提交前。
- **违反判据**：共用默认 `target/` 导致锁冲突或误杀他人构建；**为避冲突而跳过全量门禁**（旧记忆里的「禁止运行完整 `--clean --all`」已于 2026-11-09 撤销，正确做法是本条）；后台长任务与前端命令共用同一终端（RunCommand 会 kill 正在跑的命令）；提交前未做「待提交 ∩ 他人正在改」交集检查。
- **载体与复核**：独立 `CARGO_TARGET_DIR`（`D:\cargo-target\<任务名>`，经 `scripts/build-target.cmd`）；长任务 `Out-File` 落盘后 Grep 读结果；依赖树被并发改动触发的 `ring/rustls/tokenizers` 重编译（10+ 分钟）不是 hang。

### R10 生效链四层指纹对账

- **触发**：用户说「还是有问题」；改了源码或配置；切换模型配置；交付安装包。
- **违反判据**：只改了源码就宣称修好；没有同时采集「源码 / 构建产物 / 部署副本 / 运行进程」四层的时间戳·哈希·PID；用户重启后看到的仍是旧二进制；配置已保存但引擎仍用旧值（写入 ≠ 生效，必须调用生效发布点）。
- **载体与复核**：`scripts/check-effective-chain.py`、`check-binary-freshness.py`、`check-installed-build.py`；`AGENTS.md` §8 的 `--release` 侧车冒烟。

### R11 根因分层

- **触发**：排障；要下结论；同一动作已经失败过一次。
- **违反判据**：把现象当根因（「超时」→「加 timeout」）；结论里不区分 `hypothesis` / `confirmed`；同一命令原样重试第三次；没读真实磁盘 / 真实进程 / 真实日志就断言「应该是缓存」。
- **载体与复核**：[gotchas/02-test-isolation-and-gate-coverage.md](gotchas/02-test-isolation-and-gate-coverage.md)（断言过窄伪装成超时抖动）；[gotchas/01-toolchain-and-environment.md](gotchas/01-toolchain-and-environment.md)（环境假象）。

### R12 测试隔离四件套

- **触发**：新增/修复涉及全局单例、环境变量、临时目录、git 对象库、固定端口的测试。
- **违反判据**：为不同模块各造一把锁（死锁风险）；复用固定临时目录名；env 改动无 RAII 恢复；与真实 git 对象库交互却不调 `sanitize_git_env`；用 `--test-threads=1` / sleep / retry / 放宽断言掩盖污染。
- **载体与复核**：`core/src/tests/test_serialization.rs` 的统一串行闸（复用 `c1_registry_lock()`，毒化用 `unwrap_or_else(|e| e.into_inner())` 容忍）；临时路径 `pid + nanos + 原子序号`；`AGENTS.md` §2。

### R13 禁止为过测改测试

- **触发**：测试红了、想先让它过。
- **违反判据**：放宽或删除断言；加 `#[ignore]`；加 sleep / retry；改期望值迎合实现；改 `.clippy.toml` 或 crate 级 lint 配置；用 `#[allow(...)]` 压 clippy 警告（含 `await-holding-lock`）。
- **载体与复核**：`scripts/check-assertion-strength.mjs`；`scripts/assertion-weakening-baseline.json`；`AGENTS.md` §8 clippy 范围说明。

### R14 文档数字与实测对账

- **触发**：写/改 README、`docs/**`、官网、CLI 手册里的数字、命令、路由。
- **违反判据**：抄旧报告的数字；为「凑文档示例」虚构未实现的 CLI 动词；改了路由/计数不更新断言与手册；多语言页面只改一处；文档与代码冲突时改代码去迎合文档。
- **载体与复核**：`scripts/check-readme-claims.py`、`check-doc-cli-drift.py`、`check-doc-claim-contracts.py`、`check-website-claims.py`；`AGENTS.md` §5 第 4/5 条。

### R15 能力文案对应真实调用点

- **触发**：写「已接入 / 支持 / 可用 / 已发布」；新增 RPC、工具、技能、面板。
- **违反判据**：文案有、生产调用点为 0（幽灵声明）；方法注册了但不可达；用 mock 冒充真实执行；把「函数被调用」当作完成证据（必须给同一操作在带策略/不带策略下的双向证据）。
- **载体与复核**：`scripts/check-capability-claims.py`、`scripts/check_wiring_claims.py`；`AGENTS.md` §3.6「治理双闭环」。

### R16 密钥与本机路径不入库

- **触发**：新增配置、日志、文档、测试夹具；提交前；打包前。
- **违反判据**：`sk-` / `sk-nous-` 前缀密钥进暂存区；作者本机路径（`C:\Users\...`、`D:\Downloads\...`）随代码或文档发布；凭据目录被当作默认工作区；历史提交有密钥却去重写历史而不是轮换。
- **载体与复核**：`scripts/check-secrets.py`；`core/src/observability/redact.rs`；[gotchas/05-release-hygiene-and-delivery.md](gotchas/05-release-hygiene-and-delivery.md)。

### R17 版本号单一真源

- **触发**：改版本号；打包；写含版本号的文案。
- **违反判据**：只改 `core/Cargo.toml`，漏掉 `gui/src-tauri/Cargo.toml`、`gui/src-tauri/tauri.conf.json`、`webui/package.json`、安装器、README、website；机械替换历史记录、第三方依赖或测试夹具里的版本字样；把 `workbench/VERSION` 的独立版本线算进引擎的同步面。
- **载体与复核**：`scripts/check-version-sync.py`（9 处同步面）；`workbench/VERSION` 独立。

### R18 提交纪律

- **触发**：要提交；被要求「整理一下工作区」。
- **违反判据**：`git add -A` / `git add .`；用户没要求就 commit；`--amend` 既有提交；提交说明隐去骑带改动（如整文件提交里的无关 hunk）；pre-commit 失败后 `--no-verify`；`reset --hard` / `clean -f` / `push --force` 未经明确要求；提交前未做 R8 的归属与交集检查。
- **载体与复核**：`AGENTS.md` §0 铁律 3；git hook；`scripts/check-commit-consistency.py`（当前零接线，见 backlog）。

### R19 只监听 `127.0.0.1`

- **触发**：新增或修改任何 socket 监听：统一网关、ACP `serve`、Tauri 壳、Web 控制台托管。
- **违反判据**：`0.0.0.0` / 公网 / 局域网监听；前端直连非回环地址；「为了方便调试」把网关暴露出去；桌面端加载非回环地址。
- **载体与复核**：`AGENTS.md` §3 不变量 1/2；默认端口 18790；`docs/agents/03-invariants.md`。

### R20 双引擎对等

- **触发**：改动 Rust core 或 `pyengine/` 任一侧的能力、安全响应头、审批队列、会话键、REST 面。
- **违反判据**：只改一侧（会话键请求头只改前端、不认新名 → 按会话取附件 404）；两侧审批队列各说各话；一侧下发安全响应头另一侧没有；Python 侧能力在 UI 不可见或反之；状态查询被转给不持有它的一侧。
- **载体与复核**：[gotchas/03-dual-engine-and-approval.md](gotchas/03-dual-engine-and-approval.md)；`pyengine/tests/test_gateway`；`AGENTS.md` §1 的双引擎事实。

## C. 冲突裁决与真源

1. **本册 vs `AGENTS.md` §8**：§8 是发布门槛的权威（命令、闸门分层、验收格式），本册是判定细则。两者冲突时**以更严格者为准**，并把差异写进本节。
2. **已消除的冲突**：旧记忆条「禁止运行完整的 `--clean --all`」与 §8「完成必须 `--clean --all` 全绿」正面冲突。裁决：**删除旧条**（2026-11-09 记忆瘦身）。并发抢锁用 R9 的独立 `CARGO_TARGET_DIR` 解决，**不得**以抢锁为由跳过全量门禁。
3. **文档 vs 代码**：以代码为权威，回改文档（§5 第 4 条）；但文档里「已接线 / 已实现」的宣称受 R15 约束。
4. **gotchas 不是规则**：`docs/agents/gotchas/**` 是排障记录与实例，可作 R5/R6/R10-R12/R16/R20 的证据来源；**不得**把新坑写成规则塞回索引或本册，规则只在本册与 §8。
5. **本册不收录**：某天某次的执行结果、一次性任务边界（「本轮只许改 X 文件」）、已知缺陷（在 backlog 里）。

## D. 维护约定

- 新增核心规则：先进本册，编号顺延 **R21**；同一条规则不得同时活在记忆与 gotchas 两处。
- 本册体积上限 32 KiB，由 `scripts/check-doc-size.py` 核对；涨破时按 R1-R4（完成/门禁）、R5-R7（诚实性）、R8-R13（并发与测试）、R14-R20（发布面）拆到 `docs/agents/kickoff/` 并在本册留索引。
- 触发词表（§A）与配套技能同步修改：技能**源**在 `docs/agents/skills/marguerite-kickoff-contract/SKILL.md`（随仓库走，安装说明见同目录 README），`.trae/skills/` 只是被 `.gitignore:150` 忽略的本机安装副本；技能负责「被命中」，本册负责「判据全文」。
