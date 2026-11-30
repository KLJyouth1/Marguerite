<!-- 2026-11-09 由「172 条规则载体化审计」的结论落成。
     审计口径：284 条原始候选去重为 172 条，其中真规范 78 条、过期任务边界/状态快照 76 条、
     已知缺陷 18 条（缺陷不是规则）；gotchas 70 条中约 50 条只是排障记录、无 SHOULD/NEVER 语式；
     载体分布里「技能触发」为 0 条（本册配套技能 .trae/skills/marguerite-kickoff-contract 就是为补这个空集）。
     本册只放 30 条核心规则；每条必须写清「什么时候触发」与「违反的判据」。
     维护：本册 ≤ 32 KiB（scripts/check-doc-size.py 机械核对）；涨破时按 R 组拆到 docs/agents/kickoff/。
     本册不替代 AGENTS.md §8（发布门槛权威），而是它的判定细则。 -->

# 8 分册 · 开工契约（30 条可判定规则）

> 为什么存在：本项目 159 KB 的 AGENTS.md 加上长期记忆，把真规范稀释到「读不到第 60 条之后」；
> 而规则失效的真实机制不是执行力，是**判据与门禁方向相反、规则互相冲突、有效规则被无关内容淹没**。
> 所以这里只留 30 条，每条都是可判定的：给你「什么时候该想起它」和「违反时长什么样」，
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
| 看到「绿 / 通过 / N/N / 已覆盖」想直接转发 | R21 R24 | <!-- WALL-CLAIM-OK: 触发词表，非覆盖率结论 -->
| 测试红了 / 并发红 / 超时 / 「重跑就绿」 | R22 |
| 修完一个缺陷（准备收工） | R23 R6 |
| 拿不准、只有推测、环境受限（缺依赖/无浏览器/无真机） | R25 |
| 引用调研报告 / 外部审计 / 历史会话 / 子代理总结的结论 | R26 R15 |
| 设阈值 / 写断言 / 用「行数、字节数、帧数、文件存在、命令输出条数」当结论 | R27 R21 |
| 看到 `ok:true`、`null`、或前端弹出「已触发 / 已保存」 | R28 |
| 测试或门禁变红、并发红单跑绿、「重跑就绿」 | R29 R22 |
| 写「已接入 / 已有门禁」、新增 `check-*`、改 `verify.sh` 的 dispatch | R30 R4 |

## B. 30 条规则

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

  并行计划在仓库根运行 `python scripts/plan_verify.py status --plan 原计划.md`。阶段用 `stage --plan 原计划.md --task 原编号 --path 变更文件`（可重复 `--path`），按影响运行已有轴。`milestone --plan 原计划.md` 复核多轴。`status` 列出当前验证债。HEAD、计划或工作树输入变化后重算，历史戳记保留。指纹范围为 Git 可见源码，排除运行产物目录和忽略文件。日志和追加式 SQLite 台账在本工作树的 Git 元数据目录 `plan-verify/`。并行成员只跑阶段，协调者独占 `final --coordinator --plan 原计划.md`，调用原 `--clean --all`。中断按相同命令续跑，未确定退出的全量先查原日志。阶段与里程碑只提供局部证据。

### R3 `[SKIP]` 永不算通过

- **触发**：汇总里出现 `SKIPPED`；本机缺 cargo / npm / python / ffmpeg 等工具。
- **违反判据**：把「未验证，不计入通过」写成「通过」；因工具缺失静默变绿；用 `|| true`、`-ErrorAction SilentlyContinue`、空 catch 把跳过原因吞掉；`--governance` 的 exit 0 被当作完成声明（它不含编译与测试）。
- **载体与复核**：`scripts/verify.sh` 的独立 `SKIPPED` 列表与汇总行；`AGENTS.md` §8「跳过 ≠ 通过」。

### R4 判据集合 = 全量调度项

- **触发**：新增/修改任何门禁脚本；调整 `--all` 组合；声明「全量门禁通过」。
- **违反判据**：脚本写好了但没被 `verify.sh` 调度（审计实测：**6 个较新门禁脚本未接线**，`check-commit-consistency.py` 零接线，见 [已知缺陷 backlog](../audit/2026-11-09-known-defects-backlog.md)）；`--all` 的条目数与 `scripts/gate-facts.json` 台账不一致（2026-11-17 实测 **61 项**，由 `scripts/check-gate-facts.py` 每次从 `verify.sh` 重算并比对六处文档断言；改脚本、改台账、改文档任一侧单独漂移都判红，把那句断言删掉也判红）；具名守卫从 `--all` dispatch 摘除而覆盖审计仍绿。
- **载体与复核**：`scripts/verify.sh`；`scripts/gate-guard-manifest.json`；`scripts/check-gate-coverage.py`；`scripts/check-readme-claims.py`；`scripts/gate-facts.json`；`scripts/check-gate-facts.py`。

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

### R21 先验仪器再信读数

- **触发**：看到任何「绿 / 通过 / N/N / 已覆盖 / 已受控」；引用别人（子代理、CI、旧会话、旧日志）的验证结果；准备把一个「已完成」转发出去。<!-- WALL-CLAIM-OK: 规则触发词，非覆盖率结论 -->
- **违反判据**：不确认模式（把 `--fast` / `--core` 的 0 当成 `--clean --all` 的 0）；不看**扫描面**（`SCANNED_FILES` 与 `TOTAL_FILES` 是否相等、覆盖率是否达到 `COVERAGE_FLOOR`）；不看**基线棘轮**与豁免标记，把「已登记旧账」当成「没有新债」；退出码经 `| tail` / `| grep` 取（拿到的是管道尾部状态）；把 `[SKIP]` / `[NOT_RUN]` 计成 `[PASS]`。
- **载体与复核**：`scripts/check-readme-claims.py`（调度项数从 `verify.sh` 重算，不读散文）；`scripts/check-gate-coverage.py`（守卫须有**真实执行行 + `--all` dispatch`**）；`scripts/check-hardcoded-values.py` 的 `coverage_of_code`（`COVERAGE_FLOOR=0.99`）；`check-wallclock-assertions.py` / `check-universal-claims.py` 的 `SCANNED_FILES/TOTAL_FILES` 仪器自检（解码数 < 发现数即红）。读数先问三句：**什么模式、扫了多少、基线多少**。

### R22 失败归因三步 + 强制对照

- **触发**：任何红 —— 测试失败、门禁变红、并发红、超时、「上一次还绿」。
- **违反判据**：不做归因就直接判「产品坏了」或「是别人改的」；**没有对照**（干净 HEAD 复跑 / 最小复现 / 关闭并发单跑）就下结论；不区分三类（**真 bug / 量具坏 / 环境**）；把「重跑就绿」当结论而不解释首跑为何红（若是调度饿死的墙钟断言，那是量具坏，不是产品缺陷，也不是「不稳定」这种含糊说法）。
- **载体与复核**：`scripts/check-wallclock-assertions.py`（墙钟断言 = 量具坏的机械特征）；R11 根因分层；对照手段 = 干净 HEAD 复跑、最小复现、`--test-threads=1` 对照、去掉并发负载对照。**没有对照的实验记录不算结论**。

### R23 修复须答「以前为什么没被拦住」+ 补复发自证

- **触发**：修完任何缺陷、事故、假绿、误报之后（准备收工前）。
- **违反判据**：只改实现，不回答「现有门禁为什么漏掉了它」；没有新增一条**能让同缺陷复发**的检查；新门禁没有 `--self-test`，或没有「**探针注入 → 红 → 删除 → 绿**」的过程证据；用一次性人工核对代替可重复门禁；把基线调大来「修好」。
- **载体与复核**：`check-wallclock-assertions.py` / `check-universal-claims.py` 的 `--self-test` + 探针红→绿写法（本仓两个新门禁即按此实现）；`--bootstrap-baseline` 仅在基线**不存在**时可用（存在即拒绝，防止为变绿重写基线）；R6「先红后绿」。

### R24 全称断言须附边界清单

- **触发**：要写「全部 / 所有 / 一律 / 均已 / 无遗漏 / 已覆盖 / 已受控 / 彻底 / 100% / fully covered / no gaps」。
- **违反判据**：断言同一行及上下 5 行内**没有**「不覆盖什么」（边界 / 不覆盖 / 未覆盖 / 除外 / 仅限 / 局限 / 部分覆盖 / 剩余 / not covered / out of scope / except / partial / limitation）；用「基本上 / 绝大多数 / 几乎」绕过绝对词；删掉证据句代替补边界；把「扫不到」写成「没问题」（结论强度超过证据强度）。
- **载体与复核**：`scripts/check-universal-claims.py`（强词必抓；弱词须同行带覆盖语境；围栏代码不扫；`WALL-CLAIM-OK:<原因>` 行级豁免且要求写原因）；基线 `scripts/universal-claims-baseline.json` 只许减不许增。

### R25 结论强度降级

- **触发**：只有间接证据、拿不准、环境受限（缺依赖 / 无浏览器 / 无真机 / 无网络）、或只是「看起来应该」。
- **违反判据**：把推测写成结论；用「应该 / 大概 / 基本 / 大概率 / 似乎」冒充实测；拿不准却不说「未验证」；把「没跑」写成「通过」；把只做了静态阅读的路径写成「已实测」。
- **载体与复核**：交付说明必须分段列出「**已实测**（附命令与退出码）/ **只做静态核验** / **未验证**」三类；`scripts/verify.sh` 的 `SKIPPED` 与 `NOT_RUN` 两本账；R1 / R3。降级不是免责套话，要写清「哪条路径没验、为什么」。

### R26 调研结论逐条核验代码

- **触发**：引用调研报告、外部审计、历史会话记录、子代理总结里的**事实性**结论（位置 / 是否存在 / 是否已实现 / 是否漏拷 / 是否幂等）。
- **违反判据**：报告说「已实现 / 已存在 / 已修复」就直接转述；不 `Grep` 真实调用点、不 `Read` 源码、不给文件名与行号；把 `artifacts/`、会话导出、旧日志当证据（它们不随仓库发布，且可能早于当前代码）；结论与代码冲突时信报告。**报告不是证据，代码才是。**
- **载体与复核**：`docs/agents/03-invariants.md`（文档 vs 代码以代码为准）；`scripts/check_wiring_claims.py`（文案 ↔ 调用点对账）；核验动作 = `Grep` 调用点 + `Read` 源码 + 结论处引用 `file:///...` 的路径与行号。

### R27 不要用一个容易测的量，去代替你真正想知道的量

- **触发**：为某个性质设阈值 / 写断言 / 定判据时（时长、画面是否空白、包数量、文件是否真的会随仓库发布、是否已接线）；以及看到「这个数涨了/降了就说明……」，准备把它当结论时。
- **违反判据**：判据量与结论想说的性质之间，存在**没写出来的换算或映射**——帧数≠时长、字节数≠画面内容、行数≠条数、本机文件存在≠克隆后存在；被问「这个量在什么条件下失真」答不出来就下了阈值；能换直接观测量却仍用代理量；换不了又不降级为告警、也不写清失真条件。
- **判据三条**：
  1. **问这个量在什么条件下失真**（分辨率、频率、输出格式、版本库状态、locale、时间窗）。答不出条件，说明还没想清它测的是什么。
  2. **能换直接观测量就换**：`Duration` 而不是帧数；`git ls-files` 而不是 `Path::exists`；`len(packages)` 而不是 `len(stdout.splitlines())`。
  3. **换不了就降级为告警，不判决**，并在文档里写清「它在什么条件下会错」。

| 代理量 | 真值 | 失真条件 | 后果 | 复核坐标（本树已实测） |
|---|---|---|---|---|
| 帧数 | 持续时长 | fps 是入参（`MIN_FPS=6` / `MAX_FPS=60`） | 同一帧数在 60 fps 是 X 秒、10 fps 是 6X 秒，同一判据差 6 倍 | [web_video.rs](file:///d:/Downloads/Marguerite/core/src/tools/web_video.rs#L182)（`frame_count(duration, fps)` 按 fps 换算）、[:73](file:///d:/Downloads/Marguerite/core/src/tools/web_video.rs#L73) |
| 硬盘上文件存在 | 克隆后仍存在 | git 跟踪状态 | 未跟踪的守卫文件本机全绿、克隆上「文件不存在」直接炸（`check-gate-facts.py` / `check-drive-policy.py` / `gate-facts.json` 都这样炸过一次）；`artifacts/` 整目录忽略同理 | 反例 [check-gate-coverage.py:192](file:///d:/Downloads/Marguerite/scripts/check-gate-coverage.py#L192)（`.is_file()`）；直接观测量 [:197](file:///d:/Downloads/Marguerite/scripts/check-gate-coverage.py#L197)（`guard_files_tracked()`，`git ls-files --error-unmatch`）、[check-commit-consistency.py:346](file:///d:/Downloads/Marguerite/scripts/check-commit-consistency.py#L346)（`git ls-tree HEAD`）、[:363](file:///d:/Downloads/Marguerite/scripts/check-commit-consistency.py#L363)（空 blob 即 `git add -N` 的假跟踪）；`git ls-files artifacts` = 0 |
| 命令输出行数 | 条目数 | 表头 / 分隔行被算进去 | 同一份清单多报 2 条 | 泛化判据：解析前先按格式剔除表头，或直接用 `--format` 类机读输出 |

**注：同一个 `.exists()`，一处为正一处为反，不要混。** 本规则**不否定** `.exists()` / `.is_file()` 本身 —— [check-doc-links.py:184](file:///d:/Downloads/Marguerite/scripts/check-doc-links.py#L184) 用它是对的，它问的是「文档里写的路径此刻能不能打开」，生成物、外部资源、gitignored 路径本来就该放行；本规则否定的是**拿它替代版本库状态**。当结论是「克隆后还在吗」时，`exists()` 在本机为真、在克隆上为假（除非该文件恰好已被跟踪），这不是偶发偏差而是系统性反相关：本机越绿，克隆上越可能红。

- **载体与复核**：R21（读数可不可信）与本条（测的量对不对）是两条线，不要混：R21 问「这个 0 是从哪来的、仪器开没开够」，R27 问「这个数是不是你要的那个性质」。复发检查挂 R23：改了代理量判据，就要有一条能让「旧代理量」失败的用例。上表坐标本树逐行实测过；原始审计里「浏览器截图字节数 vs 画面空白」「`pip list` 行数 vs 包数量」两行对应的实现不在本树（`core/src/browser/mod.rs` / `core/src/tools/manim_video.rs` 无对应代码），故不搬入，避免留下点不开的坐标。

### R28 成功与失败都由最终状态判定，不由返回值形态推断

- **触发**：写「成功 / 失败 / 未实现」的判定；新增或修改写类 RPC；前端消费写类 RPC 的返回值；看到 `ok:true` 或 `null` 就准备下结论。
- **违反判据**：用 `ok:true` 代替最终状态（方法只写了运行态标记、没发起真实动作）；用「返回值是 `null`」判定「未实现」（`Result<(), _>` 的 `()` 序列化成 `Value::Null`，与「无返回值」撞车）；前端连调多个写方法却只判第一个的 `ok`，其余丢弃后仍弹「已触发」；`ok:true` 不随真实退出码变化。
- **判据三条**：
  1. **成功必须有回读或外部副作用证据**——进程在跑、端口在听、记录行数 +1、产物文件非空，四者至少一项，且能指到采集点。
  2. **「未实现」必须有独立的第三态**（如 `Option<Value>` 的 `None`），**不得**占用 `Value::Null`；成功无载荷要回 `{}` 或显式 `ok:true`。
  3. **每个写类 RPC 的返回值至少被读一次**并参与 UI 状态；禁止「调完不看、末尾另拉一次 state 掩盖」。
- **反例（出现即违规）**：只把台账字段改回 `not_installed` 就回 `ok:true`；成功态回 `Value::Null` 导致 dispatch 落进「Rust 未实现 → 试 Python → `py_unavailable`」；`createAndStart()` 连调 `join`×3 / `start` / `auto` 只判第一个 `ok`；`terminal.backend.exec` 退出码非 0 仍回 `ok:true`。
- **载体与复核**：`scripts/check-action-evidence.py`（动作类 RPC 的副作用证据 token，`models.local.start` 是固定判红夹具）；证据整理见 `docs/audit/2026-11-10-rpc-write-path-readback-sweep.md` §7.3 / §9 与 `docs/audit/2026-11-10-lessons-two-days.md` L01/L02。

### R29 判红先归因三分类，必须给对照组读数

- **触发**：任何测试或门禁变红；「重跑就绿」；同一条命令两次结果不同；并发下红、单跑绿；看到红就准备改产品。
- **违反判据**：把红直接判成产品回归就开始改产品；没做对照（干净 HEAD / 单线程 / 同机两次 / 关闭并发）就下结论；不区分「**真回归 / 判据过严 / 判据自身 bug**」；拿「之前跑过」当对照；量具类红不跑 `--self-test` 就断言仪器没问题。
- **判据三条**：
  1. 给出三分类中的**一类**，并指出**是哪一行判据**导致该分类。
  2. 至少给一组**对照读数**：干净树 / 单线程 / 关闭并发 / 同机重复，任选其一并可复算。
  3. 量具类红必须先用**已知违规夹具**验证它会红（能证明「红了也是真红」）。
- **反例（出现即违规）**：把 `--fix` 后 exit 1 当产品版本错（实为修复器把 website 重新计入 `still`，自相矛盾）；把并行下的 320 ms 墙钟断言当取消逻辑回归（实为满载调度饿死，单跑通过）；把 `cli_bench` 3 failed 当输出层坏了（实为断言去 stdout 读、契约在 stderr）；把恒红的 `check-doc-cli-drift` 当代码漂移（实为分类表漏了新增 docs 子目录）。
- **载体与复核**：`scripts/check-wallclock-assertions.py`（墙钟断言 = 量具坏）、R21 / R22 / R27；证据见 `docs/audit/2026-11-09-gate-hardening.md` §2、`docs/audit/2026-11-10-cli-bench-test-stream-fix.md` 与经验册 L04 / L13 / L14 / L18。

### R30 门禁三要素：脚本在、调度行在、会红

- **触发**：文档想写「已接入 / 已有门禁」；新增 `scripts/check-*.py|mjs`；改 `verify.sh` 的 dispatch；看到门禁报「0 问题」。
- **违反判据**：只有脚本文件、`verify.sh` 里没有**真实执行行**（注释 / `echo` / `|| true` 不算）；只有名字（文档声称，树里不存在，任何分支都没有）；有脚本无基线，或基线是空集；只有正式模式没有 `--self-test`；`--self-test` 里没有**会红的已知违规夹具**；只报「0 问题」不报扫描面（`SCANNED/TOTAL`）。
- **判据三条**：
  1. **三要素齐**：`Test-Path` 为真 + `verify.sh` 非注释执行行 + 基线覆盖至少一条已知违规。
  2. **先证会红**：`--self-test` 里的夹具在旧实现下必须报红；改回旧实现 → 自检失败。
  3. **报分母**：输出必须带扫描面；只给结论不给分母的读数**在本仓门禁语境下**判为不可信（不覆盖外部工具输出与人工复核）。
- **反例（出现即违规）**：`check-wallclock-assertions.py` 曾「连任何一棵树的工作副本都没有」，而它的 42 条基线已存在且无人读；`check-commit-consistency.py` 零接线；`check-doc-cli-drift` 恒红假阳被当成产品缺陷；把 `[SKIP]` 计进 `[PASS]`。
- **载体与复核**：`scripts/gate-guard-manifest.json`（具名守卫 + `--all` dispatch）、`scripts/check-gate-coverage.py`（守卫可达）、`scripts/check-gate-facts.py`（调度项数台账）；证据见 `docs/audit/2026-11-10-lessons-two-days.md` L03 / L18 与 `docs/audit/2026-11-09-known-defects-backlog.md` G01 / G02。

## C. 冲突裁决与真源

1. **本册 vs `AGENTS.md` §8**：§8 是发布门槛的权威（命令、闸门分层、验收格式），本册是判定细则。两者冲突时**以更严格者为准**，并把差异写进本节。
2. **已消除的冲突**：旧记忆条「禁止运行完整的 `--clean --all`」与 §8「完成必须 `--clean --all` 全绿」正面冲突。裁决：**删除旧条**（2026-11-09 记忆瘦身）。并发抢锁用 R9 的独立 `CARGO_TARGET_DIR` 解决，**不得**以抢锁为由跳过全量门禁。
3. **文档 vs 代码**：以代码为权威，回改文档（§5 第 4 条）；但文档里「已接线 / 已实现」的宣称受 R15 约束。
4. **gotchas 不是规则**：`docs/agents/gotchas/**` 是排障记录与实例，可作 R5/R6/R10-R12/R16/R20 的证据来源；**不得**把新坑写成规则塞回索引或本册，规则只在本册与 §8。
5. **本册不收录**：某天某次的执行结果、一次性任务边界（「本轮只许改 X 文件」）、已知缺陷（在 backlog 里）。

## D. 维护约定

- 新增核心规则：先进本册，编号顺延 **R28**；同一条规则不得同时活在记忆与 gotchas 两处。
- 本册体积上限 32 KiB，由 `scripts/check-doc-size.py` 核对；涨破时按 R1-R4（完成/门禁）、R5-R7（诚实性）、R8-R13（并发与测试）、R14-R20（发布面）、R21-R30（读数与证据的诚实性）拆到 `docs/agents/kickoff/` 并在本册留索引。
- 触发词表（§A）与配套技能同步修改：技能**源**在 `docs/agents/skills/marguerite-kickoff-contract/SKILL.md`（随仓库走，安装说明见同目录 README），`.trae/skills/` 只是被 `.gitignore:150` 忽略的本机安装副本；技能负责「被命中」，本册负责「判据全文」。
