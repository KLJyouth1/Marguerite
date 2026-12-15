# scripts / .github / docs / 根文档 审计报告（门禁与文档可信度）

> scope：`audit/full-scan-2026-12-05/scopes/scripts-docs.txt`（**3,177** 条）
> 只读审计：未修改任何仓库文件（本报告除外）；未运行 cargo / npm / pytest / verify.sh / 任何 check-*.py / 构建；未执行任何 git 写操作；未 kill 任何进程。
> 实测时间：2026-12-05 06:2x America/Los_Angeles。分支 `muse-bridge`，HEAD `55c28b78`（提交时间 **2026-12-02 05:07:45**，领先 origin/master 166、落后 0）。
> 与已交付报告的分工：`reports/core-tests-examples.md` 已覆盖「verify.sh 只跑 4/20 集成测试」、`reports/server-stack.md` 已覆盖 server/deploy；本报告**不重复**这两条，只在其之外审计「门禁本身是否可信、文档是否与代码一致、脚本是否健壮、流程债与仓库规模」。

## 1. 范围与方法

### 1.1 覆盖数字（scope 3,177 = 9 deep + 16 medium + 2,614 scan-only + 538 未读）

| 档位 | 数量 | 依据 |
|---|---|---|
| **deep**（完整读完并逐条核对） | **9** | `scripts/gate-facts.json`(82)、`scripts/gate-guard-manifest.json`(131)、`scripts/check-gate-facts.py`(274)、`scripts/check-gate-coverage.py`(614)、`scripts/check-feature-regression.py`(339)、`scripts/check-test-baselines.py`(430)、`README.md`(650)、`docs/design/open-problem-board-2026-11-30.md`(184)、`.github/pull_request_template.md`(48) |
| **medium**（读结构 / 关键段 / 只核关键行） | **16** | `scripts/verify.sh`（读约 1,300/2,499 行：helper、--all/governance/core/website 调度、汇总、锁、日志、删除路径）、`scripts/check-readme-claims.py`（约 500/644）、`scripts/check-doc-size.py`（1-186）、`scripts/check-assertion-strength.mjs`（974 行结构 + 关键段）、`scripts/check-change-ownership.py`（1-60）、`scripts/change-ownership.json`、`.github/workflows/ci.yml`（on + 6 job + 全部 step 名）、`.github/workflows/release.yml`（on）、`.github/workflows/desktop-installer.yml`（on）、`.github/ISSUE_TEMPLATE/bug_report.yml`（1-40）、`AGENTS.md`、`COORDINATION.md`（1-60）、`CHANGELOG.md`（1-140）、`docs/cli-reference.md`（头 + §4 目录）、`docs/agents/08-kickoff-contract.md`（R4 段）、`.gitignore`（db/log/docs 规则段） |
| **scan-only**（机器扫描 / 目录级判断） | **2,614** | scope 内其余文本：336 个 scripts 的 grep/行数/调用点统计；docs 非 design 的 338 个 .md 与 design 的 221 个 .md 的 grep（版本号、端数、路由数、命令名、路径、已实现/已上线）；根文档其余段落 |
| **未读**（二进制 / 生成物，只核存在性与尺寸） | **538** | docs/design 下 250 个 `.db-wal`、154 个 `.db-shm`、134 个 `.png`（共 538）；均未打开内容 |

补充口径：scope 内 docs 2,815 = docs/design 2,378 + 其余 437；docs/design 在 scope 内的构成是 1,040 json、250 db-wal、221 md、171 jsonl、154 db-shm、134 png、124 yaml、73 py、65 txt、60 lock。磁盘上 docs 共 5,606 文件、305.6 MB，其中 docs/design 5,049 文件 / 254.3 MB（tracked 只有 1,243）。

### 1.2 手法

1. 逐行 `read` 上述 9 个 deep 文件；medium 按关键段读。
2. 用 PowerShell 只读统计：scope 分目录/扩展名分布、文件行数、`git ls-files` 跟踪状态、`git status --porcelain` 计数、`git log -1`、`git rev-list --left-right --count`。
3. 用 `grep`（ripgrep）做跨文件口径：`reconfigure(encoding`、`shutil.rmtree`、`rm -rf`、`Remove-Item -Recurse`、`--update-baseline`、`shell=True`、`D:\Downloads\Marguerite`、`E:\DeepSeek` 等。
4. 静态重算 `verify.sh` 的 `--all` 调度项数（3 个 run_precheck + 45 个阶段 B + 15 个 run_dependent = **63**），与 `gate-facts.json` 的 63 对齐。
5. 用 JSON 解析逐语言统计 `webui/src/locales/*.json` 的 `mcp.catalog` 键数与 items 数（用于核对 open-problem-board 的状态）。
6. 未使用 codegraph（本 workspace 无索引；本 scope 主要问题是门禁/文档/配置，跨语言文本检索更直接）。

---

## 2. 结论摘要（≤10 条，按严重度）

1. **P0 = 0 条**。本 scope 没有能直接造成崩溃/数据损坏/安全事故的缺陷；风险集中在「证据链与现状脱节」。
2. **P1 共 3 条**，核心是「门禁跑不到 / 数字对不上 / 完成档缺守卫」：
   - `ci.yml` 只在 `push: [master, main]` 与 PR 上触发，**当前分支 muse-bridge 的 push 永远不跑 CI**；6 个 job 里没有 server job，也没有 core 集成测试 job；CI 全文只调 `verify.sh --pyengine` 与 `--workbench`——而这两个档自己在输出里写着「不得据此声称完成」。
   - README 同一页存在 **50 / 57 / 63** 三个闸门数、**38 vs 45 ignored**、**5700/10/605 文件 vs 7080/0/735 文件** 两套 webui 基线；`gate-facts` 只锁每份文档的**一个**句式，`check-readme-claims` 只做 EN/ZH **集合相等**，所以这些矛盾全部照绿——正是该台账宣称已经消灭的那类缺陷。
   - 完成档 `--all` **不含** `check_build_disk` / `check_worktree_debt` / `check_cmd_line_endings`（只有 `--governance` 跑）与 `check_film_continuity`（只有 `--core` 跑）；`verify.sh:1935` 的注释直接写明影视连续性预检「放在 core 档而不是 --all 档，**避免改变 --all 的调度项台账（61 项）**」——门禁数字反过来限制了门禁覆盖。
3. **门禁骨架本身是硬的**（见 §6.1）：`run_check` 用真实退出码判 PASS；`run_tests` 在 rc=0 但无 `test result:` 汇总时强制判 FAIL；SKIP 计入 UNVERIFIED 并 exit 1；NOT_RUN 阻断；stamp 四元组（mode/clean/HEAD/worktree_dirty）+ 逐项 rc 落盘；单例锁防并发；没有任何环境变量能关掉一项检查。**没有发现恒真断言或吞错变绿**。
4. **文档层是最大的负债**：docs 已跟踪 1,676 个文件（占全仓 13,470 的 12.4%），docs/design 独占 1,243；`open-problem-board` 39 条里抽查 10 条：5 条已被代码推翻、2 条状态过期、2 条仍成立、1 条待验证；`cli-reference` 还写 v0.1.5 且只覆盖 13/22 个子命令；55 个生效文档里嵌着作者本机路径 `D:\Downloads\Marguerite`。
5. **生成物正在往工作树里灌**：docs/design 的 1,163 条未跟踪条目 = 全仓未跟踪 1,378 的 **84%**；`.gitignore:111` 忽略了 `*.db`，却有 70 个 `.db-wal` + 70 个 `.db-shm` 被跟踪（clone 里拿不到对应 .db）——每次 bench 都污染 git status，`git add -A` 会误提交会话数据库。
6. **断言强度门禁在「长期分叉」这个本仓常态下只剩一半**：分叉时 blocking 只覆盖「工作树 vs HEAD」，本分支 166 个已提交提交全落在 stock 桶（只列不拦）；放行靠 allowlist，37 条全部由「主智能体（会话 lead）」自批。
7. **测试基线对账只比三个整数**（core passed/failed/ignored、webui passed/failed/files 的方向），不比用例名或断言——清空用例体但保持数量仍绿；能兜住的只有断言强度门禁，而它可被 allowlist 放行。
8. **流程债已经停摆**：`COORDINATION.md` 快照 2026-11-17，`artifacts/coordination/claims.json` 最后写入 2026-11-17 02:53，且 `artifacts/` 被 gitignore（claims 无法随仓库共享）；该文件还说「HEAD 停在 2026-11-09」，实测 HEAD 是 2026-12-02。
9. **脚本健壮性总体好于预期**：`verify.sh` 的 `rm -rf` 只作用于 `mktemp -d` 与自己的锁目录，日志清理刻意只删 `*.txt` 且只 `rmdir` 空目录；`disk-hygiene.ps1` 默认 dry-run、`-Permanent` 必须与 `-Apply` 同用；`purge_stale_targets.py` 默认 dry-run。真正的问题是 **18 个门禁脚本缺 UTF-8 重配置**（违反本仓自订规则），失败原因在 Windows 上按 GBK 落盘成乱码。
10. **根目录有 20+ 个日志与 3 个 `.zwork*` 临时脚本**（其中 `.zwork-live-run-stats-check.ts` 已入库），与 README「根目录只放入口/构建清单/构建脚本」的自述相反。

---

## 3. 发现清单

### 3.1 主表（22 条，按 P0 > P1 > P2 > P3 排序；同一问题不重复计数）

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| SD-01 | **P1** | 门禁可达性 / CI | `.github/workflows/ci.yml:31-34`、`ci.yml:54,120,209,298,351,423`、`ci.yml:409,455` | `on: push: branches: [master, main]` + `pull_request`；`git branch --show-current` = `muse-bridge`（`git branch -r` 里也有 origin/muse-bridge），**不在触发列表**；`jobs:` 只有 docs/rust/webui/gui/pyengine/workbench 共 **6** 个，**无 server job**；`rust` job 的测试步骤只有 `Unit tests (marguerite-core lib)`（:163），无 `core/tests/*`；CI 对 `verify.sh` 的两次调用是 `bash ../scripts/verify.sh --pyengine`(:409) 与 `--workbench`(:455)，两个档的输出都自带「不得据此声称完成」；`.github/workflows/desktop-installer.yml:21-22` 仅 `workflow_dispatch`，`release.yml:28-30` 仅 `v*` tag（本地 tag 只有 v0.2.17/18/19 + backup-0.2.25） | 715 条未提交改动 + 166 个领先提交的日常 push 不产生任何 CI 证据；CI 绿既不可能出现，也不等价于 `--clean --all`；server 层与 core 集成测试在任何 CI 里都没有回归 | trigger 增加 `muse-bridge`/`muse-*`；补 server job 与 core 集成测试 job；发布证据只认 `verify.sh --clean --all` 的 stamp，不认 CI |
| SD-02 | **P1** | 文档 vs 台账（数字漂移） | `README.md:14,118,388,412-415,426,428`；`scripts/gate-facts.json:56-81`；`scripts/check-readme-claims.py:155-172,499-519` | 同一份 README：:14「the complete clean **50-check** gate」、:118「dispatch has since grown to **50 checks**」、:388「dispatches **63 checks**」、:414「no all-green claim for the current **57-check** matrix」；:414-415「core 5594/7 failed/**38 ignored**」vs :426「5594/7/**45 ignored**」；:415「webui **5700 passed / 10 failed (605 files)**」vs :428「**7080 passed / 0 failed (735 files)**」。`gate-facts.json` 对 README 只声明一个 pattern `full gate dispatches \*\*(\d+) checks\*\*`（:58-60），50/57 两句不匹配即不受管；`facts()` 把 `ignored`/`baselines` 收成 `sorted(set(...))`（:158-163），`main()` 只比较 EN 与 ZH 的集合是否相等（:514-519），所以「同文档内两个数并存」永远不会红 | 「52/54/55 三个数字并存」被台账宣称消灭，实际 **50/57/63 三个数字仍并存**，且测试基线与实现无关；任何人引用 README 都会得到过期证据，台账的可信度被自己文件里的旁证削弱 | 把每个「N-check / N 项」句式逐条登记进 `declarations`（一个文档多条 pattern）；`facts()` 改为「单值 + 方向」断言，出现两个不同读数直接判红 |
| SD-03 | **P1** | 门禁覆盖（完成档缺守卫） | `scripts/verify.sh:2338-2410`（--all）vs `:2214-2227`（--governance）、`:2283`（--core）、`:1933-1935` | `--all` 的调度表里**没有** `check_build_disk`、`check_worktree_debt`、`check_cmd_line_endings`（这三个只在 `MODE_GOVERNANCE` 块 :2221/2224/2225）与 `check_film_continuity`（只在 `MODE_CORE` :2283）。:1935 注释原文：「放在 core 档而不是 --all 档，**避免改变 --all 的调度项台账（61 项）**」。:2196-2201 记录 2026-11-12 事故：D:\cargo-target 涨到 75.87 GB、D 盘可用归零，`core/src/gateway/chat.rs` 被截断成 0 字节 | `--clean --all` 全绿时仍可能：磁盘可用 <30 GB 就开始构建（有截断源码前科）、`.cmd` 行尾/编码已坏、影视连续性缺陷存在；而排除它们的理由不是「不重要」，是「不想改台账数字」 | 四项接进 `--all`，同步 `gate-facts.json` 与六处文档；台账数字不得成为覆盖决策的约束 |
| SD-05 | **P2** | 门禁可绕过（断言强度） | `scripts/check-assertion-strength.mjs:24-31,749-770`；`scripts/assertion-weakening-allowlist.json:1-226` | 分叉时拆两个 scope：`blocking = 工作树 vs HEAD`，`stock = 共同祖先 vs HEAD`「逐条列出、**不阻断**、不入基线」（:29-31）；实测 `git rev-list --left-right --count HEAD...origin/master` = **166/0**，本分支 166 个提交的弱化全部落 stock 桶。allowlist 37 条，`approved_by` 全为「主智能体（会话 lead）」，其中 `webui/src/components/sessions/SessionsAttentionStrip.test.ts` 一条自述「已如实记录**待用户裁决**」却已生效（:17-27） | 在本仓「长期分叉 + 不 commit」的常态下，棘轮只覆盖未提交改动；弱化与批准可由同一主体完成，等于自证清白 | 对 stock 桶按提交记录 count 基线；或 CI 严格模式（base 为 HEAD 祖先）额外跑一次；allowlist 的 `approved_by` 需外部身份（非本会话） |
| SD-06 | **P2** | 门禁强度（只比数字） | `scripts/check-test-baselines.py:21-31,70-77,124-144`；`scripts/verify.sh:706-709` | 判据只有两个三元组的方向比较：core `(passed 下界, failed 上界, ignored 上界)`、webui `(passed 下界, failed 上界, files 下界)`；注释自述「只拦真正变坏的越界」。`verify.sh:706-709` 调度时**不带** `--self-test`（该脚本的 20+ 条自检只在手动执行时跑） | 把 100 个用例的函数体清空但不减数量，基线照绿；只有断言强度门禁能兜，而它可被 allowlist 放行（SD-05） | 记录 per-file 用例名集合的哈希（只增不减）；把 `--self-test` 接进调度 |
| SD-07 | **P2** | 仓库卫生 / 生成物 | `.gitignore:109-111`；`docs/design/**` | docs/design 磁盘 **5,049 文件 / 254.3 MB**（1,419 json、1,084 `.db`、442 `.db-wal`、337 `.db-shm`、283 jsonl）；`git ls-files` 跟踪 **1,243** 个 design 文件，其中 **70 个 `.db-wal` + 70 个 `.db-shm`**；`git ls-files 'docs/**/*.db'` = **0**（`.gitignore:111 *.db` 挡掉）；`git status --porcelain -uall -- docs/design` = **1,163 条**，占全仓 untracked 1,378 的 84%；`.gitignore` 无 `docs/design/harnessmm/real-results` 规则（只有 `:333 /bench/runs/`） | clone 拿到 70 对无法使用的 SQLite 边车；每次 bench 往 git status 灌上千条，`git add -A` 会误提交含真实会话数据的 DB/WAL；worktree-debt 门禁又不在 --all（SD-03） | 整目录 ignore `docs/design/**/real-results/`；`git rm --cached` 清掉 WAL/SHM 并入 ignore；基准只留 summary |
| SD-08 | **P2** | 文档规模 / 无总闸 | `scripts/check-doc-size.py:26-30,55-56`；`docs/audit/2026-11-04-secret-history-scan.md`、`docs/audit/2026-11-04-closeout-prep.md` | 32 KiB 上限的 scope **只有** `docs/agents/**/*.md`（`VOLUME_ROOT = docs/agents`, `:55-56`），根 `AGENTS.md` 被显式排除为 `[INFO]`（:28-30,180-183）。docs 共 **860 个 .md / 18.5 MB**；`docs/audit` 93 个 md / **3.5 MB**，前五名 595 KB（secret-history-scan，含密钥扫描过程）、527 KB（closeout-prep）、131、127、101 KB；其中 92 个已跟踪 | 文档注入/检索成本与 review 噪声持续上升；密钥扫描的原始输出入库；没有闸门覆盖真正的体积热点 | 给 `docs/audit`/`docs/plans` 设单文件上限（如 128 KB），超限改摘要 + 证据进 `artifacts/`；secret 扫描报告不入库 |
| SD-09 | **P2** | 文档卫生（本机路径） | `docs/M3_产品化_验收报告.md`、`docs/M4_分发闭环_验收说明.md`、`docs/agents/gotchas/05-release-hygiene-and-delivery.md` 等 55 个文件 | `grep 'D:\Downloads\Marguerite'` 在 docs/ 命中 **55 文件 / 344 处**；`grep 'E:\DeepSeek|C:\Users\'` 命中 **22 文件 / 83 处**。PR 模板第 40 行明令「No secrets, tokens or personal absolute paths were added」 | 发布仓库泄露本机目录结构与用户名；与「作者本机路径不得随代码发布」的已知坑（AGENTS §4）直接冲突 | 统一替换为占位符；把该模式加入 `check-placeholder-data.py` 的判据 |
| SD-10 | **P2** | 半成品文档（状态过期） | `docs/design/open-problem-board-2026-11-30.md:3,6,22,34,60,61,69-71,79,88,106,108` | :22 写「可公开问题（**共 30 项**）」，实际 P-01..P-39 = **39 行**；:6 核查基准 `e6b8157d`（现 HEAD `55c28b78`）。抽查 10 条见 §4.2：**P-15 / P-18 / P-19 / P-20 已被代码推翻**（`webui/src/components/marguerite/mcpCatalogData.ts:4-14`：全量 44 项、「This is NOT a curated 12 subset」、所有用户可见文案已进 locale；实测六语言各 **29 个 mcp.catalog 键 / 44 items**）；**P-35「仓库级门禁一次没跑过」不成立**（README:412-431 有分层结果）；**P-37「CI 一次运行记录都没有」被 `CHANGELOG.md:432` 推翻**（CI 在 `e7d2f14` 已 failure）；**P-03「待集成」已集成**（`webui/src/composables/useVideoExportHonesty.ts:40-41` + `ModesView.vue:101`）；**P-14 / P-23 仍成立** | 若按此对外发布「公开问题榜单」，会把已修问题当作现状（反向失真）；内部也无法据此排期 | 以当前 HEAD 重核 39 条，逐条加「证据链接 + 最近核实 commit」；先修 :22 的 30/39 与 :6 的基准 |
| SD-11 | **P2** | 流程债（claims 失效） | `COORDINATION.md:3,12`；`artifacts/coordination/claims.json` | 快照 `:3` = 2026-11-17 22:01；`claims.json` / `thread.md` 最后写入 = **2026-11-17 02:53 / 06:01**（18 天无更新）；`:12` 称「HEAD 停在 **2026-11-09 16:02**，今天 0 次 commit」，实测 HEAD `55c28b78` 提交时间 **2026-12-02 05:07:45**；`artifacts/` 被 `.gitignore:127` 整目录忽略，claims 无法随仓库共享 | 多会话并发时归属与冲突再次不可追踪；把这份文件当现状会得到错误时间线 | 归档为历史文档；改用每轮入库的 `change-ownership` 清单（见 SD-14）+ 提交号；claims 若要共享必须入库 |
| SD-12 | **P2** | 编码健壮性 | `scripts/check-version-sync.py:89,94,227,233` 等 18 个 check-*.py | 全仓 `stdout.reconfigure(encoding=...)` 覆盖了 70 个脚本，但仍有 **18 个 check-*.py 完全没有**：check-batch-parse / check-build-edition / check-cmd-line-endings / check-doc-cli-drift / check-doc-links / check-doc-size / check-effective-chain / check-expert-parity / check-film-continuity / check-masked-artifacts / check-mobile-tokens / check-pyengine-collection / check-secrets / check-shipped-resources / check-sidecar-boot / check-skill-manifest / check-tier-consistency / check-version-sync。`check-version-sync.py:89` 就是 `print(f"[check-version-sync] FAIL: 找不到单一事实源 {CANON}", file=sys.stderr)`。AGENTS.md §8 明令「新写的门禁脚本必须自带 UTF-8 重配置」 | Windows cp936 下中文失败原因按 GBK 落盘（`verify.sh:1790-1796 log_check`），tail 回显为乱码——门禁红时无法诊断，正是 §4 记录过的坑 | 18 个文件统一加 reconfigure；在门禁覆盖审计里加一条「check-*.py 必须 reconfigure」 |
| SD-13 | **P2** | 文档 vs 代码（CLI 权威手册） | `docs/cli-reference.md:1,4,77,92,112,128,145,167,181,203,245,328,336,343,358`；`core/src/cli/argv.rs:96-119` | 手册头 `:1`/`:4` 写 **v0.1.5**（引擎 `core/Cargo.toml:3` = **0.2.25**）；§4 只有 4.1–4.13 共 **13** 个子命令；`SUBCOMMANDS` 有 **22** 个，缺 `ledger / mouse / team / gateway / goal / capabilities / cache / dispatch / export-diagnostics`。README 也自相矛盾：`:88`/`:293` 写「21 subcommands」，`:345-347` 自己只列 **20** 个（漏 ledger、mouse），而代码是 22 | 用户按「权威手册」找不到 9 个子命令（含 mouse 集群、ledger、capabilities 自审）；文档漂移门禁只验「文档提到的 token 在代码里存在」，反向不验 | `check-doc-cli-drift.py` 加反向断言（SUBCOMMANDS ⊆ 手册小节）；版本头改为从 Cargo.toml 注入 |
| SD-14 | **P2** | 流程债（归属清单入库） | `scripts/change-ownership.json:1-10`；`scripts/check-change-ownership.py:19-24` | 脚本 docstring 明写「本清单是**每轮工作区产物，不纳入版本控制**……一旦被提交，这些改动就进了 base_ref，清单自己必然变成假的（`本路修复` 找不到 diff）」；实测该文件被 `git ls-files` 跟踪，且 `round` 停在「2026-12-03 静态门禁四组修复」 | `--all` 每轮用一份 2026-12-03 的清单判「归属一致」；之后新增改动漏标不会被拦（文档自认「拦不住故意漏标」），门禁给的是虚假的完整性 | 从索引移除并加入 `.gitignore`；或固定 `base_ref=origin/master` 且每轮强制重生成，缺失则 exit 2 |
| SD-04 | **P3** | 门禁覆盖审计（子串匹配） | `scripts/check-gate-coverage.py:529,537-554,600-603`；`scripts/gate-guard-manifest.json:3-130` | 机制 1 的 reachable 判据是 `checker.name in code`（:529）——脚本名只要在任意非注释行出现就算 reachable，包括 `require_python` 标签与 `-f` 存在性检查；这正是具名守卫清单 `_policy` 里自认的 D2 洞（manifest :2）。实测 59 个 check-* 脚本中只有 **18** 个在具名清单；41 个靠子串判可达，其中 18 个只以 `run_py_doc_check` 续行出现（如 :569-570 的 check-doc-cli-drift.py），把真实调用降级成标签提及不会被机制 1 发现。（正面：7 个真孤儿与 `gate-coverage-baseline.json` 完全一致，未发现漏记） | 一份门禁脚本可以被「降级成标签」而覆盖审计仍绿 | 机制 1 改用 `executable_lines()`（具名守卫已有该判据） |
| SD-15 | **P3** | 仓库卫生（根目录） | `.zwork-live-run-stats-check.ts`；`.zwork_i18n.py`；`.zwork_check.py`；`verify-release-2026-11-29*.log`×4；`verify-all-2026-11-29*.log`×4；`rustfmt1..12.log`×12；`.zwork-vue-tsc*.log`×3 | `git ls-files -- '.zwork*' 'rustfmt*.log'` 只返回 **`.zwork-live-run-stats-check.ts`**（已入库）；其余为未跟踪本地日志（合计约 0.5 MB verify 日志 + 3 个 zwork 日志 + 12 个空 rustfmt 日志 + 3 个 tsc 日志）；README:617 声称「The repository root holds only entry points, build manifests and build scripts」 | 根目录噪声；新人分不清入口与草稿；已入库的临时脚本成为事实 API | 删除/移入 `artifacts/`；`verify.sh:1804-1828` 的 prune 只清 `artifacts/verify-logs`，可加一条「根目录不允许 `*.log`」守卫 |
| SD-16 | **P3** | 模板过期 | `.github/pull_request_template.md:31`；`.github/ISSUE_TEMPLATE/bug_report.yml:11` | PR 模板让贡献者勾选 `gui/ (Tauri desktop shell / React front end)`，而 README:535-540 与 `check_gui_no_frontend` 明确 `gui/src` 已删除、重现即红；bug 模板写「single Rust engine behind **three** front ends (ratatui TUI, Tauri desktop, Vue console)」，README:5 与 AGENTS 都是**四**端 | 新贡献者按模板改 `gui/src` 会被门禁判红；端数口径不一 | 改为「gui/ (Tauri shell only; gui/src must stay absent)」，端数统一四端 |
| SD-17 | **P3** | 规则册自带假事实 | `docs/agents/08-kickoff-contract.md:74`；`scripts/verify.sh:1898-1907,2341` | R4 的违反判据举例：「审计实测：6 个较新门禁脚本未接线，**`check-commit-consistency.py` 零接线**」；实际 `verify.sh:1898-1907` 定义 `check_commit_consistency()`，`:2341` 在 `--all` 首项以 `run_precheck` 调度 | 开工契约（命中技能时注入）自带一条假事实，会训练人无视该册；R4 正是「判据集合 = 全量调度项」这一条 | 换成当前真实的未接线项，或改为「以 gate-coverage / audit-wiring 输出为准」 |
| SD-18 | **P3** | 自述数字过期 | `AGENTS.md:46`；`README.md:502` | AGENTS.md:46「本文件约 **160 KB**（2026-10-29 实测……）」——实测 **17,080 B**（拆分后早已不是单文件）；README:502 `core/ ... (~265k lines)`——实测 `core/src/**/*.rs` **773 文件 / 521,910 行**（非空 487,777） | 「超过 65536 B 会截断」的告警已不成立，反而遮住真正接近上限的分册（`docs/agents/08` 31,633 B、`02` 30,378 B，上限 32 KiB） | 数字改为脚本注入或删掉具体值；把 32 KiB 余量纳入 check-doc-size 的告警 |
| SD-19 | **P3** | 守卫只报不拦 | `scripts/verify.sh:242-256,258-263` | `report_stale_core_binary` 以 `check-binary-freshness.py --report-only` 调用（:253），失败只 `echo [WARN]`；`check_core_build` 随后才 `cargo build` | 「旧 exe 骗过验证」这条真实事故的防线只是一条警告；e2e 若用既有二进制，过期不会被判红 | 对 e2e 使用的二进制改为硬断言，或强制先 build 再跑 |
| SD-20 | **P3** | 代码注释与台账漂移 | `scripts/verify.sh:1935`；`scripts/gate-facts.json:4` | 注释：「避免改变 `--all` 的调度项台账（**61 项**）」；台账 `value = 63` | 注释漂移已实际导致 SD-03 的排除决策（为了不改数字而不接门禁） | 注释里不写具体数字，改为引用 `gate-facts.json` |
| SD-21 | **P3** | 版本/变更日志流程 | `CHANGELOG.md:12-122`、`CHANGELOG.md:124`、`CHANGELOG.md:76-77`、`README.md:525-526` | `[Unreleased]` 段（:12）里以 `###` 收纳了 **0.2.23 / 0.2.24 / 0.2.25**（:14-122），最后一个真正的发布小节是 `## [0.2.22] - 2026-11-06`（:124）——而 `:76-77` 明确写到「public 0.2.24 与 internal 0.2.24-beta.4 两个包已确认缺鼠标集群」，即 0.2.24/0.2.25 已出过安装包；README:525-526 仍说「Distribution packages are not published yet」 | 已出包的版本在 CHANGELOG 里仍是「未发版」；无人能从 changelog 判断哪个版本装过机 | 为 0.2.23/0.2.24/0.2.25 补发布小节（含日期与产物），并把 README 的「未发布」改成「未在当前渠道公开发布」 |
| SD-22 | **P3** | 脚本目录残留 | `scripts/package_app.cmd.pre-forr.bak-202610282210`、`package_app.cmd.pre-gbk.bak`、`package_app.cmd.utf8-bak-20261029141448`、`package_full.cmd.bak-native-*`×3、`package_full.cmd.pre-gbk.bak*`×2 | 8 个打包脚本的历史副本留在 `scripts/`（`git ls-files 'scripts/*.bak*'` 为空 → 未跟踪）；同目录还有 `.tmp_old_check.py` | 哪份是权威脚本不明确；任何按扩展名/目录扫描的检查都要额外排除；误编辑副本会白干 | 移入 `artifacts/history/` 或删除 |

### 3.2 文档 vs 代码：30 条高价值断言对账

判定口径：**一致** = 与代码/实测相符；**过期** = 曾为真、现在不符；**自相矛盾** = 同一文档内两处互斥；**不存在** = 找不到代码依据。

| # | 文档:行号 | 断言 | 代码/实测证据 | 判定 |
|---|---|---|---|---|
| 1 | README.md:5 | One Rust engine, **four front ends** | `core/`(bin marguerite-core) + `tui/` + `gui/` + `webui/` 均在；三份 bin 名可从 Cargo workspace 读到 | 一致 |
| 2 | README.md:88,293 | **21 subcommands** / all 21 subcommands | `core/src/cli/argv.rs:96-119` `SUBCOMMANDS` = **22**（多 `ledger`、`mouse`） | 过期 |
| 3 | README.md:91 | 控制台由网关在 **127.0.0.1:18790** 提供 | `core/src/cli/program.rs:1159`「默认 18790」；`core/src/audit_store/airgap.rs:144-146` 以 127.0.0.1/localhost/::1 判定 loopback | 一致 |
| 4 | README.md:118 | 调度已增长到 **50 checks** | `gate-facts.json:4` = 63；同文件 :388 = 63 | 自相矛盾 |
| 5 | README.md:388 / README.zh-Hans.md:346 / AGENTS.md:125 / docs/agents/02-build-and-test.md:53 | `--all` 调度 **63 项**（2026-12-04） | 静态重算 `verify.sh` `--all`：3 `run_precheck` + 45 阶段 B + 15 `run_dependent` = **63** | 一致 |
| 6 | README.md:414 | 当前是 **57-check** 矩阵 | 同 #5 = 63 | 过期 |
| 7 | README.md:414-415 vs :426 | core **38 ignored** vs **45 ignored** | 同一文档两处不同；`check-test-baselines` 的 `facts()` 收集合，不判内部一致 | 自相矛盾 |
| 8 | README.md:415 vs :428 | webui **5700/10 failed (605 files)** vs **7080/0 failed (735 files)** | 同为 2026-12 的两个互斥读数；门禁只比 EN/ZH 集合 | 自相矛盾 |
| 9 | README.md:320 | `capabilities` = **95 total / 91 implemented (77 real + 14 partial) / 4 narrative-only** | `core/src/domain/capabilities.rs` `cap!(` 行数 = **95**；其余四项由 `check-capability-claims/readme-claims` 与注册表对账 | 一致（总数） |
| 10 | README.md:502 | `core/` ≈ **265k lines** | `core/src/**/*.rs` 773 文件 **521,910** 行（非空 487,777） | 过期（低报 1.8×） |
| 11 | README.md:507 | workbench FastAPI 在 **:8011** | `workbench/backend/marguerite_workbench/api.py:577` 默认 8011；`cli.py:57 DEFAULT_PORT = 8011` | 一致 |
| 12 | README.md:519 | 引擎版本 **0.2.25** | `core/Cargo.toml:3 version = "0.2.25"` | 一致 |
| 13 | README.md:530 | workbench `VERSION` = **1.1.0** | `workbench/VERSION` = 1.1.0 | 一致 |
| 14 | README.md:418-422 | 「Every layer below runs in CI except the web e2e layer」 | `ci.yml` 6 个 job 的 step 名里没有：core 集成测试、`check-test-baselines`、RPC 契约、server 测试、gui 构建；`docs` job 只跑 8 个静态检查 | 过期（夸大） |
| 15 | README.md:13-15 | 「Verified on 2026-11-06 …／Known red in this run」 | HEAD 提交 2026-12-02、gate-facts 测期 2026-12-04、README 自身 :414 也承认之后没跑过全量 | 过期（陈旧状态段） |
| 16 | README.md:13 vs :433 | 已验证「16 architecture guards」 vs 「the run is currently red: check-i18n ratchet exceeded」 | 同一文档两处互斥 | 自相矛盾 |
| 17 | AGENTS.md:46 | 「本文件约 **160 KB**」 | 实测 **17,080 B** | 过期 |
| 18 | AGENTS.md:125 | `--all` = 63 项检查，单一真源 `gate-facts.json` | 见 #5 | 一致 |
| 19 | docs/cli-reference.md:1,4 | 手册适用于 **v0.1.5** | 引擎 0.2.25 | 过期 |
| 20 | docs/cli-reference.md §4.1-4.13 | 覆盖 **13** 个子命令 | `SUBCOMMANDS` 22 个，缺 ledger/mouse/team/gateway/goal/capabilities/cache/dispatch/export-diagnostics | 过期（缺 9/22） |
| 21 | docs/agents/08-kickoff-contract.md:74 | `check-commit-consistency.py` **零接线** | `verify.sh:1898-1907` 定义、`:2341` 在 `--all` 首项调度 | 不存在（与代码相反） |
| 22 | scripts/verify.sh:1935（注释） | `--all` 台账 **61 项** | `gate-facts.json:4` = 63 | 过期 |
| 23 | .github/pull_request_template.md:31 | `gui/` 是「Tauri desktop shell / **React front end**」 | README:535-540：`gui/src` 已删除、`verify:no-frontend` 守卫；`check_gui_no_frontend` 在 `--all` | 过期 |
| 24 | .github/ISSUE_TEMPLATE/bug_report.yml:11 | 「**three** front ends (ratatui TUI, Tauri desktop, Vue console)」 | README:5 与 AGENTS 都是四端（含 CLI） | 过期 |
| 25 | docs/design/open-problem-board:22 | 可公开问题「**共 30 项**」 | 表格 P-01..P-39 = **39** 行 | 自相矛盾 |
| 26 | open-problem-board:61 (P-15) | MCP 目录只展示 **12 条**，与目录文档 44 项不一致 | `webui/src/components/marguerite/mcpCatalogData.ts:4-9`：全量 **44** 项，「This is NOT a 'curated 12' subset」 | 过期（已解决） |
| 27 | open-problem-board:69-71 (P-18/19/20) | 3 个文案键只在 en/zh；标题/按钮/分类硬编码中文；服务名只有中文 | 六语言 `mcp.catalog` 各 **29 键 / 44 items**（JSON 解析实测）；`mcpCatalogData.ts:11-14`「every user-facing string lives in the locale files … no Chinese is hardcoded here」 | 过期（已解决） |
| 28 | open-problem-board:60 (P-14) | MCP 授权只显示「已记录」，未向服务方发起真实授权 | `webui/src/composables/useMcpOAuth.ts:6-12`：「本文件只做流程与代码框架，**不接通任何真实授权**」「不发任何网络请求」 | 一致 |
| 29 | open-problem-board:79 (P-23) | sitemap 不含登录页、用量页、仪表盘三页 | `website/sitemap.xml` 17 条 `<loc>`，无 login/usage/account；同目录 `login.html`/`usage.html`/`account.html` 均存在 | 一致 |
| 30 | open-problem-board:108 (P-37) | 「CI 工作流文件已上桥，但**一次运行记录都没有**」 | `CHANGELOG.md:432`：「CI 在 `e7d2f14`（2026-10-28）就已是 failure … 存量问题」 | 过期（与仓库记录相反） |

附带核对（不计入 30 条）：`open-problem-board:106` P-35「仓库级门禁一次没跑过」被 README:412-431 的分层结果与 `artifacts/verify-logs/` 存在推翻；`:34` P-03「已 staged 诚实修复，**待集成**」——`useVideoExportHonesty.ts:40-41` 已被 `ModesView.vue:101` 的 `@export-requested` 接线，集成已完成（导出本身仍诚实失败）。

---

## 4. 半成品 / 未接线清单

### 4.1 本 scope 内可确认的半成品

1. **`docs/design/open-problem-board-2026-11-30.md`**：39 条公开问题里，抽查 10 条已有 5 条被代码推翻（见 §4.2），且头部数量写 30、基准 commit 是两个月前的 `e6b8157d`。它自称「已上桥，尚未公开成页」——在更新前不应上线。
2. **`scripts/change-ownership.json`**：设计上「每轮工作区产物、不入库」，实际已入库且停在 2026-12-03；作为一道 `--all` 硬闸的输入，它是半成品（覆盖不全且会自我失效）。
3. **`docs/cli-reference.md`**：v0.1.5 时代的手册（13/22 子命令），被 README:25 与 AGENTS 当作「CLI 权威手册」链接。
4. **`docs/agents/08-kickoff-contract.md:74`** 的 R4 反例：引用了一个早就接线的脚本（SD-17）。
5. **`CHANGELOG.md` 的发布段**：0.2.23/0.2.24/0.2.25 只有 `[Unreleased]` 下的 `###` 小节，没有发布版本头（SD-21）。
6. **`scripts/` 的 8 个 `.bak` 打包脚本副本**与 `.tmp_old_check.py`：历史残留，未跟踪、无说明（SD-22）。
7. **`docs/design/harnessmm/04-bench/real-results/`**：70 对 WAL/SHM 被跟踪而对应 `.db` 被 ignore，属「半提交」状态（SD-07）。

### 4.2 open-problem-board 抽查 10 条（现状判定）

| 条目 | 榜单状态（:行号） | 本次实测 | 结论 |
|---|---|---|---|
| P-03 视频导出无导出器 | `未实现（已 staged 诚实修复，待集成）` :34 | `useVideoExportHonesty.ts:40-41` 已实现「queued → 诚实 failed」收尾，`ModesView.vue:101` 已接 `@export-requested` | **状态过期**（诚实修复已集成；导出器仍无，但「待集成」不成立） |
| P-14 MCP 授权只记录 | `未实现（诚实状态机）` :60 | `useMcpOAuth.ts:6-12` 明写不接通真实授权、不发网络请求 | **仍成立** |
| P-15 目录 12 条 vs 44 项 | `部分通` :61 | `mcpCatalogData.ts:4-9`：44 项全量，非 12 条子集；六语言各 44 items | **已解决（榜单未更新）** |
| P-18 3 个键缺四语 | `部分通` :69 | 六语言 `mcp.catalog` 各 29 键（JSON 解析） | **已解决** |
| P-19 目录内中文硬编码 | `部分通` :70 | `mcpCatalogData.ts:11-14` 声明文案全在 locale；文件内无中文 UI 字符串 | **已解决** |
| P-20 服务名/描述只有中文 | `部分通` :71 | 同上，六语言各 44 items 的 name/description 键 | **已解决** |
| P-23 sitemap 缺 3 页 | `未实现` :79 | sitemap 17 条无 login/usage/account，三个 html 均存在 | **仍成立** |
| P-35 仓库级门禁一次没跑过 | `未实现` :106 | README:412-431 有分层结果；`artifacts/verify-logs/` 有多次运行目录 | **不成立** |
| P-37 CI 无运行记录 | `未核实` :108 | `CHANGELOG.md:432` 记录 CI 在 `e7d2f14` 已 failure；但当前分支 push 不触发（SD-01） | **过期**（曾运行；现状另因 trigger 缺失而不跑） |
| P-39 测试数预期过期 | `未实现（文档过期）` :110 | 未逐份核对 Windows 清单（不在本 scope），无法判定 | **待验证** |

净结果：10 条中 **仍成立 2 条（P-14/P-23）、已被代码或仓库记录推翻 5 条（P-15/P-18/P-19/P-20/P-35）、状态过期 2 条（P-03/P-37）、待验证 1 条（P-39）**。

---

## 5. 长期运行稳定性专项

| 维度 | 结论 | 证据 |
|---|---|---|
| 门禁自身崩溃 | **未见问题** | `verify.sh` 有 workspace 单例锁（`:1743-1768`，mkdir 原子 + 持锁者 PID/起始/模式写入 `holder`），并发第二份 exit 2；每次运行独立日志目录并按 7 天清理（`:1781-1828`） |
| 删除类脚本防呆 | **已缓解** | `verify.sh` 的两处 `rm -rf` 只作用于 `mktemp -d` 出来的 `$home`（`:1205` 创建、`:1313` 删除）与自己的锁目录（`:1761`）；日志清理刻意只删 `*.txt`、只 `rmdir` 空目录（`:1800-1827`，注释引用 2026-11-11 永久删除 111.34 GB 事故）；`disk-hygiene.ps1:50,70,82,111-112` 默认 dry-run、`-Permanent` 必须与 `-Apply` 同用；`purge_stale_targets.py:8,85-89` 默认 dry-run，需 `--apply` |
| 磁盘写满 | **有风险** | `check_build_disk` 存在且判据明确（<30 GB 或落 C 盘即 REFUSE），但**不在 `--all`**（SD-03）；`:2196-2201` 记录过 75.87 GB 撑满 D 盘、源码被截断成 0 字节 |
| 并发 | **已缓解** | `verify.sh` 单例锁；`desktop-installer.yml:41-43` 用 `concurrency: cancel-in-progress: false` 保护共享 `D:\cargo-target`；`COORDINATION.md` 的 claims 机制已停摆（SD-11），但那是归属问题不是数据竞争 |
| 编码（Windows cp936） | **有风险** | 18 个门禁脚本无 UTF-8 reconfigure（SD-12）；失败原因按 GBK 落盘后 tail 为乱码 |
| 路径含空格/中文 | **未见问题（静态）** | `verify.sh` 全篇引号包裹（`"$ROOT"`/`"$PY"`/`"$script"`）；`probe-gate.py:150` 用 `f'"{sys.executable}" "{gate_script}"'` 自带引号；`check-doc-size.py:78` 用 `git -c core.quotePath=false` 处理非 ASCII 路径 |
| 无界增长 | **有风险** | docs 860 个 md / 18.5 MB 且无总闸（SD-08）；docs/design 254.3 MB / 5,049 文件（SD-07）；`docs/audit` 有 595 KB 单文件 |
| 日志轮转 | **部分** | `verify.sh` 自己的日志有 7 天轮转；但 `server.log`（server-stack 报告已提）与**根目录 verify 日志**没有（SD-15） |
| 重试/退避 | 本 scope 不涉及（门禁脚本都是单次执行，失败即红，无静默重试） | — |
| 崩溃恢复 | **已缓解** | 锁目录残留会按「持锁 PID 已不在」回收（`:1759-1761`）；stamp 在汇总前落盘，任何 exit 路径都带证据（`:2423-2424`） |
| 数据损坏 | 本 scope 未见（删除路径均有 dry-run 或作用域限制） | — |
| 供应链/网络 | `ci.yml:238` 有 `npm audit --audit-level=moderate`；`check-dependency-audit` 在 `--all`（`:2385`） | — |

---

## 6. 测试与门禁缺口

### 6.1 门禁真实性核对（逐项结论）

| 核对项 | 结论 | 证据 |
|---|---|---|
| 每个 `[PASS]` 背后是否真有断言 | **是** | `run_check` 用 `out="$("$@" 2>&1)"; rc=$?` 取真实退出码，rc≠0 记 FAIL（`:107-147`）；`run_tests` 额外要求输出含 `test result:`，rc=0 但无汇总则强制 FAIL（`:151-181`） |
| 恒真断言 | **未发现** | 抽查的 9 个门禁脚本都有正反 fixture（check-gate-facts 6 例、check-gate-coverage 13 项、check-feature-regression 9 例、check-doc-links 6 例、check-masked-artifacts 自检、check-doc-size 2 轴）；`check-gate-coverage.py:518-525` 对「扫描面为 0」判红 |
| 只查存在性 | **个别** | `run_py_doc_check` 对「脚本不存在」判 FAIL 而非 SKIP（`:553-566`，注释自述这是收口层留过的门）；但 `report_stale_core_binary` 只报不拦（SD-19），机制 1 对 41 个脚本只做子串可达（SD-04） |
| 吞错 | **未发现** | `check-gate-coverage`/`check-gate-facts`/`check-feature-regression` 的 import 失败一律 exit 2（「无法测量≠通过」）；`run_check` 失败时补打具名失败行（`:127-136`） |
| 可被环境变量关闭 | **未发现** | `MARGUERITE_PYTHON` 显式指定不合格时 `fail_check` 而不是回落（`:536-539`）；`MARGUERITE_VERIFY_LOG_KEEP_DAYS` 只影响日志保留；没有 `SKIP_*`/`NO_*` 开关能跳过检查 |
| 可被 baseline 开关洗绿 | **部分** | `--update-baseline` 只存在于 `check-feature-regression.py`/`audit-wiring.py`/`check_wiring_claims.py`，且要求 `--reason`+`--approved-by`（`check-feature-regression.py:188-199`）；但 approved_by 是自由文本、可与改动同一主体（SD-05）；`check-design-authority.py` 有 `--write-baseline`（不参与 `--all` 的写路径） |
| `--all` 调度项数与 gate-facts 一致 | **一致（63）** | 静态重算 3+45+15=63；`check-gate-facts.py:154-163` 每次从 `verify.sh` 重算，且校验自身 dispatch 在列 |
| `check-gate-coverage` 是否自审 | **是（但只覆盖具名守卫）** | `main()` 每次先跑 `self_test()`（`:507-512`），失败即红；自审覆盖「注释不算执行行 / 摘真实调用即红 / 摘 --all dispatch 即红 / 清单缩水即红」。自审不覆盖机制 1 的子串判据（SD-04） |
| 测试基线对账是否只比数字 | **是** | 见 SD-06：三个整数的方向比较，无比例名/内容 |
| SKIP / NOT_RUN 语义 | **硬** | SKIP 进入 `UNVERIFIED` 并 exit 1（`:2462-2479`）；NOT_RUN（阶段 A 失败导致阶段 C 未跑）exit 1（`:2472-2475`）；`--all` 的 15 个阶段 C 项全部经 `run_dependent`，阻断即具名 |

### 6.2 缺口（不重复 core-tests / server 报告）

1. **CI 不跑完成档**：见 SD-01。这使「CI 绿」在本仓没有完成语义。
2. **完成档缺 4 个守卫**：见 SD-03（磁盘、工作树债、cmd 行尾、影视连续性）。
3. **测试基线只比数字**：见 SD-06；断言强度门禁在分叉下只覆盖未提交改动（SD-05）。
4. **workbench 用例数口径不一**：README:383/532/447 写「73 offline tests / 73 passed」，AGENTS.md:81 仍以「71 个用例」叙述 R28 前状态；`verify.sh --workbench` 的输出才是唯一真源。
5. **`check-readme-claims` 的 dispatch 解析器在第一个 `fi` 处截断**（`check-readme-claims.py:185-187`）：当前 `--all` 块无嵌套 if，结果正确；一旦有人在块内加嵌套 if，计数会静默截短（表现为台账红，不是假绿，但会制造假红）。
6. **`check-gate-coverage` 的 shrink 校验可静默跳过**：`head_baseline_names()` 在 `git show` 失败时返回 None（`check-gate-coverage.py:131-148,540-543`），此时「基线只许减少」不执行。本仓 `gate-coverage-baseline.json` 在 HEAD 中存在，故当前有效；tarball/无 .git 环境下会退化（有 WARN 打印，不算静默）。

---

## 7. 未覆盖边界

1. **docs/design 的 538 个二进制/生成物未打开**：250 个 `.db-wal`、154 个 `.db-shm`、134 个 `.png`。只核了数量、尺寸与 git 跟踪状态，未验证 WAL 内是否含真实会话数据（若含，属数据泄露面，建议单独抽查）。
2. **docs/design 的 517 个 md（scope 内 221 个）未逐篇读**：只做了关键词/路径/数量 grep。其中 `harnessmm` 设计稿与 benchmark 报告可能与代码现状有更多漂移。
3. **docs/audit 的 600 KB / 527 KB 大文件未读**：`2026-11-04-secret-history-scan.md`、`2026-11-04-closeout-prep.md` 只看了大小与标题。前者标题即「secret history scan」，内容若含真实密钥片段属高风险，本次未核（建议用 `check-secrets` 的口径单独扫一遍）。
4. **docs/archive（77）、docs/legacy（61）、docs/research（34）**：只做目录级判断（历史归档，不应作为现状引用），未读内容。
5. **`scripts/` 的 318 个脚本只做机器扫描**：重点覆盖了 verify.sh 与 9 个门禁脚本；`scripts/dev/`(88)、`scripts/qa/`(67)、`scripts/video/`(15)、`scripts/evidence/`(32) 只做了破坏性操作与编码的 grep，未逐个读。
6. **`packaging`/`package_*.cmd`（GBK 编码）未解码阅读**：只通过 `check-batch-parse` 的设计说明与文件大小判断；cmd 转义/路径含空格的行为未实测。
7. **重复度未量化**：`audit/full-scan-2026-12-05/dups.json` 只有 2 字节（空）。docs 内同名/同内容的重复文档（archive 与 design 之间）未做哈希对账。
8. **死链未全量复核**：`check-doc-links.py` 有自检且覆盖根级 *.md/docs/.github/scripts/design；本次未独立重算 1,446 条链接，也未核 `<!-- gitignored-ok -->` 标注是否被滥用。
9. **CI 侧事实只能静态判断**：无法查看 GitHub 上的运行历史；「muse-bridge 的 push 不触发」是从 `on:` 块与分支名推出的强结论，但「是否曾开过 PR 触发」无法验证。
10. **根因未查**：`CHANGELOG` 0.2.23/0.2.24/0.2.25 为何不进发布小节、`change-ownership.json` 为何入库、docs/design 生成物为何不 ignore——只记录现状，未追溯决策记录。

---

## 8. 建议的下一步（按 ROI 排序，最多 10 条）

1. **把 CI 接到真实分支与完成档**（修 SD-01）：`on.push.branches` 加 `muse-bridge`/`muse-*`；补 `server` job 与 core 集成测试 job；加一个 `workflow_dispatch` 的 `verify.sh --clean --all` job，产物只认 `artifacts/verify-stamp.json`。ROI 最高：一次改动让 715 条改动重新有回归。
2. **收紧 README 数字与台账**（修 SD-02）：每个「N-check」句式逐条登记；`facts()` 改单值断言；同步清理 :14/:118/:414 的 50/57 与 38/45、5700/7080 矛盾。
3. **把 4 个缺失守卫接进 `--all`**（修 SD-03/SD-20），并删除「为不改台账而不接门禁」的注释。
4. **清理 docs/design 生成物**（修 SD-07）：ignore `**/real-results/`；`git rm --cached` 70 对 WAL/SHM；把「bench 结果只留 summary」写进贡献指南。
5. **重核 open-problem-board 39 条**（修 SD-10）：先改 :22 的 30→39 与 :6 的基准 commit，再逐条补证据；P-15/P-18/P-19/P-20/P-35/P-37 直接改状态。
6. **给 18 个门禁脚本补 UTF-8 reconfigure**（修 SD-12），并在门禁覆盖审计里加断言。
7. **补齐 CLI 手册**（修 SD-13）：`check-doc-cli-drift` 加反向断言；手册版本头引用 Cargo.toml；补 9 个子命令。
8. **处理断言强度与测试基线的「只比数字」**（修 SD-05/SD-06）：stock 桶按提交建基线；测试基线加用例名集合哈希；allowlist 的 approved_by 要求外部身份。
9. **归属清单去入库 + 归档 COORDINATION**（修 SD-11/SD-14）：`change-ownership.json` 加 ignore、每轮重生成；COORDINATION.md 标记为历史并指向新的协作方式。
10. **根目录与 docs 卫生**（修 SD-08/SD-09/SD-15/SD-16/SD-22）：删根日志、移走 .bak 与 .zwork 脚本、替换作者路径、给 docs/audit 设 128 KB 上限、更新 PR/issue 模板。
