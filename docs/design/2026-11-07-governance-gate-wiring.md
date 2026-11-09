# 治理层门禁接线 —— 重构评估增量（2026-11-07）

> **设计台账**：轨道 = 重构轨（审计→映射→诊断→方案，增量文档，不复制新建轨 15 章模板）｜框架 = H=(E,T,C,S,L,V)+P，本轮只动 **V 评估接口** 的治理面与 **S 状态** 的登记方式｜经济性三视角 = 已答（§6）｜用户已确认决策 = 授权自主拍板（§7）｜独立评审 = **已执行，通过 2 / 存疑 6 / 证据不足 1（9 个核查主题），一轮回修完成，未发起第二轮复审**（§12）
>
> 上游：[2026-11-06 接线漂移修复与离线标定契约](./2026-11-06-wiring-and-calibration-increment.md)、[测量缺口台账](../audit/2026-11-06-measurement-gap-register.md) G9。

## 0. 拍板与边界

**本轮唯一主题：还 D2「零权威」这笔债。** 不写新的产品架构，不碰 U2 在线标定，不改并发会话的 DIRTY 文件。

理由链（第一性原理）：

```
约束的实际价值 = 约束被执行的概率 × 违反时的可见度
```

11-06 之前几轮把「不可绕过」的条文写全了（DDL CHECK / Rust 判定 / 静态守卫 / 合成基准四层），但两个乘数都接近 0：守卫没有执行入口，且没有任何审计能发现「入口被摘掉」。继续堆第五层约束只会让分子不变、分母变大。**本轮修的是乘数，不是再加约束。**

⚠️ **首版只抬高了第一个乘数**：可达性判据写成「名字出现在非注释行」，而每个守卫在 `verify.sh` 里有 6 处提及、只有 1 处是真实调用——把真实调用注释掉，门禁照样判绿。独立评审当场用内存实验击穿。§12 记录了这一轮回修；下述「摘掉任一守卫即判红」的结论**只对回修后的版本成立**。

U2「省 token 且质量提高」的在线闭环仍不是本轮目标：本沙箱无外网、无密钥、无 CI 触发外部双轨测量，硬做只会造 E1 冒充 E2 的假数据（G1/G2/G3 未关闭）。

## 1. 逆向审计 · 收集（全部为本次实测，非转述）

| 测量 | 命令 / 位置 | 结果 |
|---|---|---|
| 上轮诚实线 | `.workbuddy/memory/2026-11-06.md` 末节 | 「4 个新脚本在 `verify.sh` 中零引用，改回声明时 `--all` 全绿也不会发现」 |
| 工作区 | `git status --short` 计数 | 765 个未提交改动；用户约定不 commit |
| 门禁脚本 | `wc -l scripts/verify.sh` | 1552 行，`--fast`/`--core`/`--all` 各有前置「失败即停」段 |
| 四守卫引用 | `grep -n` 四个文件名于 `verify.sh` | **0 命中** |
| 四守卫实跑 | `C:/Python314/python.exe` 各脚本 | 18/18、8/8、selftest PASS、33/33，全部 `rc=0`；`calibrate_quality_gate.py` 无参 `rc=2`（设计上的「未标定即拒绝」，不是失败） |
| 覆盖审计判据 | `scripts/check-gate-coverage.py` 常量 | `CHECKER_NAME = ^check-...` —— **只认连字符** |
| 覆盖审计现状 | `check-gate-coverage.py` 无参 | `rc=0`，`checkers=39 referenced=27 unreferenced=12`，四项新守卫**一个都不在列表里** |
| 脚本命名分布 | `ls scripts/` | 另有 8 个历史下划线命名脚本与多个 `verify_*.cjs`，同样不被 `CHECKER_NAME` 看见 |
| 硬编码门禁 | `check-hardcoded-values.py` | `rc=1`，3 条 stale 基线 + `new=46`，`BASELINE_CAP 966/966`；扫描目录仅 core/server/website/webui，**不含 scripts/** |

## 2. 现状映射表（四层）

| 层 | 现状 | 定性 |
|---|---|---|
| **L1 执行层** | `verify.sh` 零引用四守卫 | 症状。补 4 行即可，但没人保证这 4 行不被摘掉 |
| **L2 审计层（真根因）** | `CHECKER_NAME` 只匹配 `check-` 前缀；四个 `check_` / `calibrate_` / `verify_` 守卫**根本不在覆盖审计视野内** | **机制性失明**：「门禁覆盖审计 PASS / unreferenced=12」是假安全感。新增同类脚本同样会漏 |
| **L3 时序层** | 三档前置 4 项失败即停，硬编码门禁当前为红 | 守卫挂后面永远跑不到；挂载位置是设计决策而非排版 |
| **L4 提交树层** | 4 个守卫脚本是 `??` untracked；接线后 `check-commit-consistency.py` 报 `referenced_untracked=12 / unique_untracked_targets=4` | **接线制造了 dangling ref**：接线前 `verify.sh` 不引用它们，该审计天然绿；接线才让「这些文件不在提交树」第一次变成可见红项 |

**L4 定性修正（评审 Q7 回修）**：这不是「发现了一个隐藏缺陷」——「未 commit 的文件 clone 拿不到」对全部 765 个改动都成立，是用户约定的既有状态；红项是接线这一动作的直接后果。且随后 `git add` 令其转绿时，HEAD 状态**零变化**。初稿把它写成「本轮最有价值的意外收获 / 揭掉的遮羞布」属定性夸大，已删除。

另修正一处计数：`gate-guard-manifest.json` 在 `verify.sh` 里只出现在注释行，而 `check-commit-consistency.py` 跳过注释，**该审计不检查清单**。所以被判红的是 **4 个 `.py` 目标**，不是「五个文件」；`unique_untracked_targets=4` 正是证据。

## 3. 缺口定级

- **P0 · D2 零权威**：首版只补了执行入口；回修补齐「违反时可见度」后，**本机执行链层已关闭**（三种摘除路径均判红，§8）。发布维度与通用发现维度仍残余，见 §9 U1 / U8。
- **P0 · L4 提交树不可见**：本轮**只满足了审计的 index 判据**，未关闭缺口。完整 `git add`（不 commit）后审计转绿，但 HEAD 与 fresh clone 仍无这 4 个文件、`verify.sh` 的改动也不在 HEAD。初稿「已关闭 L4」与 §9 U1 自相矛盾，已统一措辞。
- **P1 · 硬编码门禁红**（不属本轮 scope）：3 条 stale 基线全在并发 DIRTY 文件，`new=46` 来自并发新写产物，`CAP` 满载不允许登记新债。按仓库纪律「不擅自改基线、不擅自改别人代码」不动。
- **P1 · `--clean --all` 未跑**：前置段第 4 项必然 `exit 1`，跑到底也拿不到编译/测试证据，历史耗时 1h05m。**本轮不跑**，不声称全绿。

## 4. 重构决策卡

| # | 决策 | 选择 | 依据 | 代价 / 可推翻条件 |
|---|---|---|---|---|
| D1 | 如何补可达性 | **显式具名清单** `gate-guard-manifest.json` + 审计读清单 | 铁律 3「逻辑通用、数据可进化」：逻辑是「清单里的守卫必须被真实调用且被 dispatch」，新增守卫只加一行数据 | 多一个 JSON；清单靠人维护（U8） |
| D2 | 是否放宽 `CHECKER_NAME` 正则 | **否** | 一次性把 8+ 历史下划线脚本变成新孤儿 → 门禁立刻红，等于擅自改别人的基线 | 若将来统一命名并清理基线，可推翻 |
| D3 | 是否并入 `audit-wiring.py` 棘轮 | **否** | 符号面与声明面互补，扩展棘轮会改动共享基线 | 无 |
| D4 | 挂载位置 | `check_gate_coverage` 之后、`check_hardcoded_values` 之前，三档一致 | 早于当前红项才能真跑到 | 4 个守卫本身**不做**失败即停：让一次运行看全所有红项，最终由汇总 `exit 1`；与前置段语义略有差异，属有意取舍 |
| D5 | `--governance` 独立档 | **新增**，不依赖 cargo/npm | 治理层能单独取干净 exit 0，不被并发红项与编译耗时污染 | 不是全量门禁替代品；头部注释 + 汇总文案 + AGENTS.md 三处写死禁止宣称线 |
| D6 | `calibrate_quality_gate.py` 怎么接 | **只跑 `--selftest`** | 无输入恒 `rc=2` 是安全默认；接无参会每天染红门禁，逼后来者删守卫 | 门禁验的是**判据形状**；既不证明标定已达成，**也不证明判定逻辑未被改松**（selftest 与 evaluate 同文件、无独立 oracle，12 条向量未覆盖 `MIN_REGRESSION_PASS_BP` 与 rho 范围）。见 U6 |
| D7 | 审计自身会不会失明 | **每次无参运行自动跑 `self_test()`**，回修后 **12 条**反例 | 静默停止匹配的闸门比没有闸门更坏 | 每次多 1 行输出、几毫秒 |
| D8 | 让 L4 红项转绿 | **完整 `git add` 4 个守卫 + 清单，不 commit** | 该审计用 `git ls-files`（index）判 tracked，且专门写了 `staged_empty` 拒 `git add -N` 空 blob；完整 add 是它预期的正规路径 | 改的是共享 index，实测其中本来就有并行会话暂存的 5 个文件；**只 add 这 5 个**，其余 765 个改动一律未碰。评审指出「用 stage 洗绿一个正确红项」——已在 §3/§7/§9/§10 统一改成「仅满足判据，缺口未关闭」。若用户愿撤销，需 `git reset HEAD --`（`restore/stash` 被禁），本轮不擅自回退 |

**未采用但已比较的方案（评审 Q8）**：把 4 个守卫重命名为 `check-` 前缀，直接复用既有 orphan 机制（含 `head_baseline_names()` 防新增棘轮），无需清单与新增审计分支，确实更简、且能消掉「清单缩水」这一类洞。未采用的原因：① 评审自己指出它**不修**漏洞 ①（既有 `references` 同样是子串匹配）；② 需同步 `verify.sh`、CHANGELOG、本设计、台账 G9 及可能的并行会话引用，波及面比补两个判据更大；③ 回修后清单已有 index 缩水棘轮，该类洞已缓解。**列为可推翻选项**，若团队愿意统一命名，此方案值得重评。

## 5. 可编码交付（本轮实际落盘）

| 文件 | 动作 | 要点 |
|---|---|---|
| `scripts/gate-guard-manifest.json` | 新增 | `_policy` + 4 条 `name/dispatch/reason/owner/since`；空清单、重复、非法日期、缺 dispatch、文件不存在均判红 |
| `scripts/check-gate-coverage.py` | 改 | 新增 `load_guard_manifest` / `executable_lines` / `all_dispatch_names` / `guard_reachability` / `index_guard_names` / `self_test`；`main()` 每次先自检，再打印具名守卫节；缺真实执行或缺 dispatch `rc=1`、结构错 `rc=2`；输出 `NAMED_GUARDS` 与 `UNREGISTERED_CANDIDATES`（INFO）；**保留** orphan 只减不增机制与 baseline 不动 |
| `scripts/verify.sh` | 改 | 4 个 `check_*` 函数；挂三档前置段（硬编码之前）；新增 `--governance` 档及参数/默认判定/模式显示/`cargo_optional` 白名单；**汇总文案按档区分**，`--governance` 不再打印「可据此声称完成」 |
| `AGENTS.md` §8 | 改 | 分层表补「治理层四守卫」、新增 `--governance` 行、调度数 43 → **47**（`check-readme-claims.py` 实测） |
| 台账 / CHANGELOG | 改 | G9 标记收口并登记残余；新增本节变更记录 |
| `git add` | 索引 | 5 个新文件进入 index，未创建任何 commit |

关键判定（回修后形状，避免文档与实现漂移）：

```python
# check-gate-coverage.py
EXEC_LINE = re.compile(r"""^\s*(?:["']?\$PY["']?|python3?|bash|node|run_check\b)""")

def executable_lines(name, active):
    # 只认「以可执行起始且含 scripts/<name>」的行；标签 / -f / 注释全部不算
    ...

def guard_reachability(entries, active):
    dispatched = all_dispatch_names(active)   # 解析 --all block，正确处理嵌套 if/fi
    for entry in entries:
        if not executable_lines(entry["name"], active): errors.append("无真实执行行")
        if entry["dispatch"] not in dispatched: errors.append("未在 --all 执行链 dispatch")
```

```bash
# verify.sh（--fast / --core / --all 三处一致）
  check_gate_coverage
  ...
  check_quality_gate
  check_wiring_claims
  check_calibration_protocol
  check_multitenant_ddl
  check_hardcoded_values
```

## 6. 经济性三视角（必答）

| 视角 | 本轮回答 |
|---|---|
| **成本** | 零 LLM / 零推理成本，零新增第三方依赖。复用 4 个既有脚本，只加注册行、一张清单与两个判据；刻意不新增第五份约束文档。相比「再写一份评估报告」，这是把已付出的设计成本转成实际执行力的最低投入路径。 |
| **缓存** | 四个守卫全是只读静态检查，不触碰 cargo 增量缓存、不改 `wiring-baseline.json` 棘轮、不改 `hardcoded-baseline.json`。耗时随 Python 冷启动波动：首轮 `--governance` 各项 3/4/10/4/3s ≈ **24s**，回修后复验 1/0/2/1/1s ≈ **5s**；最重的一项曾达 10s（接线声明对账），初稿写「最重 3s / 总 5s」与首轮日志不符，已按实测更正。 |
| **体感** | 门禁前置段新增约 4s（最终 `--fast` 实测：提交一致性 14s、覆盖审计 0s、四守卫 0+2+1+1s）；换来「摘真实调用 / 摘 dispatch / 缩清单」三种退化当场判红的可复现反馈，而不是靠读文档相信它还在。`--governance` 让单独取证不依赖 cargo/npm 与并发编译锁。 |

## 7. 决策标注

**用户已确认的决策**：多租户后端（U1）；HarnessMM 硬条件 U2；未来 New Beta 三条并入规划。以上沿用，本轮未改。

**用户授权下的自主拍板（可推翻）**：用户「按实际情况拍板」「不用问我了」→ 本轮不发澄清问卷，直接执行 D1–D8 及评审回修。推翻方式：同时改 `verify.sh` 与清单（删清单条目会被缩水棘轮判红，这是有意设计），**不要用 `git checkout/restore/stash`**（仓库铁律禁止）。

**默认假设（已按评审修正）**：① 四守卫继续以 `rc=0` 为通过；② **`git add` 只使文件进入 index（tracked 判据），不改变 HEAD（committed）**——初稿把两者混为一谈，已更正；③ 并行会话不再改写 `scripts/verify.sh`；④ index 是共享可变状态，本轮动作会与并行会话暂存的其它文件共存。

## 8. 验证证据（全部本次亲自跑，未采信任何汇报）

| # | 命令 | 退出码 | 结论 |
|---|---|---|---|
| 1 | 四守卫单跑 | 0 ×4 | 18/18、8/8、selftest PASS、33/33 |
| 2 | `check-gate-coverage.py --self-test`（回修后） | **0** | `SELFTEST: PASS (12/12)`：注释/标签/`-f` 不算执行、摘真实调用即红、摘 `--all` dispatch 即红、结构缺陷即红 |
| 3 | 接线**前** `check-gate-coverage.py` | **1** | 4 个 `MISSING-GATE` 逐一点名，`reachable=0` |
| 4 | 接线后（**首版**，判据有洞） | 0 | `reachable=4`，但每个名字有 6 处提及仅 1 处真实执行 —— 评审随后击穿，此行**不作为完成证据** |
| 5 | **内存反例 A**：中和 4 条真实执行行、保留全部标签提及 | 判红 ×4 | 四守卫 `exec=False`，`errors=4` —— 直接堵住 D2 威胁模型 |
| 6 | **内存反例 B**：移除所有 dispatch 调用、保留函数体 | 判红 ×4 | `未在 --all 执行链 dispatch` ×4 |
| 7 | **内存反例 C**：清单删 1 条 | 判红 | index 棘轮返回 4 个名字，缺项被点名；三个实验均在内存/临时目录，**未改任何仓库文件** |
| 8 | `bash -n scripts/verify.sh` | 0 | 语法 OK |
| 9 | 回修后 `check-gate-coverage.py` | **0** | 四守卫各 `exec=yes`（**恰好 1 行**）+ `all_dispatch=yes` → `NAMED_GUARDS total=4 reachable=4`；`SELFTEST 12/12`；`UNREGISTERED_CANDIDATES total=14`（INFO） |
| 10 | `bash scripts/verify.sh --governance` | **0** | `PASS=5 FAILED=0 UNVERIFIED=0`；汇总为「**治理层全绿 (5 项通过)。该档不含编译 / 测试 / 硬编码门禁，不得据此声称完成。**」；日志 `artifacts/2026-11-07-governance-gate.log` |
| 11 | `bash scripts/verify.sh --fast` | **1** | 四守卫**实际执行且全 PASS**（日志 63/86/100/105/139 行），随后硬编码门禁 FAIL（173 行）并失败即停；日志 `artifacts/2026-11-07-verify-fast.log` |
| 12 | 批量静态守卫 6 项 | 0 ×6 | commit-consistency / readme-claims（47 项调度）/ doc-size / doc-claim-contracts / doc-links（1084 链接）/ license-channel 全绿 |
| 13 | `check-commit-consistency.py` 前后 | 1 → 0 | 前：`referenced_untracked=12 unique_untracked_targets=4`；完整 add 后：`referenced_untracked=0 staged_empty=0` |
| 14 | `check-hardcoded-values.py` | 1 | 3 条 stale + `new=46`；`DIRECTORY core=712 server=56 website=132 webui=467`，**本轮改动文件 0 命中** |

反例取证不通过「临时破坏仓库文件再恢复」实现——用户工作区长期有未提交改动且禁止撤销类 git 操作。改用接线前后真实红绿对照 + 脚本自带内存 selftest + 三条**基于真实 `verify.sh` 文本**的内存反例，既证伪又不碰文件。

## 9. 未知区与诚实线

- **U1 · clone 可见性未关闭**：`git add` 只满足审计的 index 判据；用户约定不 commit，HEAD 里既无 4 个守卫与清单，也无 `verify.sh` 的守卫引用。`check-commit-consistency.py` 用 `git ls-files`（index）判 tracked、却读 worktree 内容，其 docstring 自称判 fresh checkout —— **这是仓库既有判据的属性缺口，不是本轮引入**。**不得把「提交一致性审计 PASS」说成「fresh clone 拿得到硬闸」**。
- **U2 · U2 硬条件仍无在线闭环**：G1/G2/G3 未关闭，`CalibrationState` 恒 `Uncalibrated`，自动复用默认关闭。本轮零新增业务运行时收益、零新增 token 节省。
- **U3 · `--clean --all` 未跑**：被并发红项在前置段挡死，跑到底无新证据；按 AGENTS.md §8 **不声称完成 / 通过 / 全绿**。
- **U4 · 硬编码门禁红项归属**：3 条 stale 基线在 `trellis.rs` / `collab.rs` / `ops_dispatch.rs`（均 DIRTY），`new=46` 来自并发新写产物，`CAP 966/966` 满载。本轮未改、未登记。
- **U5 · `--governance` 语义边界**：不含编译 / 测试 / 硬编码门禁，exit 0 只代表治理层。头部注释、汇总文案、AGENTS.md 三处已写死（回修前汇总串曾复用「可据此声称完成」，已修）。
- **U6 · 第四个守卫只有形状自检**：`calibrate_quality_gate.py --selftest` 与 `evaluate()` 同文件、用内存夹具、无独立 oracle，门禁从不读外部状态。它**能**发现「verifier 成本约束被删」（该向量会让 selftest 变红），但**不能**发现「有人同步改松判据与测试向量」，且 12 条向量未覆盖 `MIN_REGRESSION_PASS_BP` 与 rho 范围。不得说「4 个硬闸都有同等强制力」。
- **U7 · 灰度运行时生效仍未证实**（G6/G8）：`prompt_contract_enabled()` 默认 `unwrap_or(false)`、开启率无遥测、仍有 4 个 `--scan` 候选未核实。接线对账只管声明面。
- **U8 · 清单靠人维护**：新增下划线守卫若忘记登记，审计仍看不见它。回修后已有 `UNREGISTERED_CANDIDATES total=14` 的 INFO 扫描提供**可见性**，但不判红；`index_guard_names()` 只防**已登记条目缩水**。§2 L2 所诊断的「机制性失明」对**新增脚本**仍未修，只修了 4 个具名特例；根治需 Q8 的命名统一。
- **U9 · index 棘轮可被主动 stage 绕过**：缩水对照取 index/HEAD 中先可用的一份，若有人删条目后也 `git add`，棘轮随之下移。与既有 orphan 棘轮（需 commit 才能绕过）同量级，已记录。
- **U10 · 并行会话可能改写 `scripts/verify.sh`**：本轮实测其 mtime 为 00:00:58（早于本轮编辑），若后续被覆盖需重新核对清单引用。

## 10. 禁止宣称线（可直接当评审清单）

1. 不得说「硬闸已生效于生产运行时」——本轮生效的是**门禁执行链**，不是业务流量。
2. 不得说「门禁全绿」——只有 `--governance` 档（治理层）全绿；`--fast` 为 `rc=1`，`--clean --all` 未跑。
3. 不得说「五个文件已进仓库」——只进 index，未 commit；且提交一致性审计只检查其中 4 个 `.py`，不检查清单。
4. 不得说「L4 已关闭」——只满足 index 判据，一红一绿间 HEAD 状态零变化。
5. 不得说「省 token 且质量提高已实现」——U2 在线闭环未标定，本轮零新增运行时收益。
6. 不得说「覆盖审计现在能发现所有守卫」——只能发现清单里具名登记者（U8）。
7. 不得把 `--selftest` 通过说成「标定已完成」或「判定逻辑未被改松」（U6）。
8. 不得把首版「reachable=4」当完成证据——它的判据是子串提及，已被评审击穿，见 §8 第 4 行。

## 11. 解锁顺序（下一轮硬顺序，不重排）

```
G6/G8 灰度开启率遥测 + 4 个 --scan 候选逐项核实
  → G1/G2 真实双轨对照测量（外部依赖：带 LLM 的运行者、触发条件与预算尚未定义）
  → calibrate_quality_gate.py --measurements <实测报告> 判 Calibrated
  → G3 落真实基线行 + 人工核对真实日志 → G4 回填样本下限
  → 人工切 CalibrationState::Calibrated
  → 并发会话结清 hardcoded 基线（3 stale + 46 new）并同步 CAP
  → 统一提交 4 个守卫 + 清单 + verify.sh / check-gate-coverage.py 改动（用户约定不 commit，需其明确授权）
  → 独立 CARGO_TARGET_DIR 重跑 verify.sh --clean --all
```

## 12. 独立评审与一轮回修

评审在全新上下文中只读核查（自跑 `git cat-file` / `ls-files --stage` / 各脚本 / 内存实验），结论：**通过 2 / 存疑 6 / 证据不足 1**，并明确回答「首版**没有**真正关闭 D2，只关闭了很窄的子集」。三个最锋利漏洞与回修映射：

| # | 漏洞（评审原话要点） | 回修 | 复验证据 |
|---|---|---|---|
| ① | `reachable_lines` 是 `name in code` 子串提及；把 4 条真实 dispatch 中和后，4 个名字仍各有 5 处提及、审计判绿。这**正是** D2 的「改回声明」威胁模型 | 改为 `executable_lines`（`EXEC_LINE` 正向匹配可执行起始行）+ `all_dispatch_names`（解析 `--all` block，正确处理嵌套 `if/fi` 深度）+ 清单新增 `dispatch` 字段形成**双条件**；selftest 补两种摘法 | §8 第 2/5/6/9 行；12/12、三条内存反例 PASS |
| ② | 清单无 `head_baseline_names()` 式棘轮，删 1 条即绿；`CHECKER_NAME` 仍只认 `check-`，新增下划线守卫零权威 | `index_guard_names()` 对照 index/HEAD 拒绝缩水（U9 记录其边界）；`UNREGISTERED_CANDIDATES total=14` INFO 扫描提供可见性；Q8 重命名方案已写入 §4 作可推翻选项 | §8 第 7/9 行 |
| ③ | `git cat-file -e HEAD:<5 文件>` 全不在 HEAD；用 stage 洗绿一个正确红项，§3/§8 与 §9/§10 自相矛盾；「五个文件」计数不准 | 撤回「关闭 L4」措辞，统一为「仅满足 index 判据，clone 可见性未关闭」；§7 假设②区分 tracked(index)/committed(HEAD)；全篇把「五个」改为「4 个被引用目标 + 1 个该审计不覆盖的清单」；§2 删除「揭掉遮羞布」定性 | §3、§7、§9 U1、§10 第 3/4 条 |

**其它一并回修**：`verify.sh` 汇总串不再对 `--governance` 打印「可据此声称完成」（§8 第 10 行）；AGENTS.md §8 分层表补 4 守卫与 `--governance` 行、43 → 47；§6 耗时按两轮实测更正；D6/U6 补披露「不代表判定逻辑未被改松」；D4 补「守卫不做失败即停」的有意取舍；§4 补 Q8 未采用方案的比较。

**评审对「是否真的关闭 D2」的回答，回修后我的口径**：**本机执行链层已关闭**（真实调用存在 + 被 `--all` dispatch + 三种摘除路径均判红，第二个乘数已抬高）；**发布维度**（HEAD/fresh clone）与**通用发现维度**（新增下划线守卫）仍未关闭，已分别列为 U1 与 U8，不合并进「已完成」。
**未发起第二轮复审**，上述存疑项均已回修或显式标注残余，按 SKILL.md 工作流不再复审。

---

**设计台账（收工行）**：轨道=重构轨增量｜经济性三视角=§6 已答｜决策标注=§7｜可编码三门槛=交付物均为可执行脚本/清单/门禁调用，接口与判据在 §5 定型，验证命令与退出码在 §8 可复现｜独立评审=已执行（通过 2 / 存疑 6 / 证据不足 1），一轮回修，未复审第二轮，存疑项已回修或标注残余（§12）
