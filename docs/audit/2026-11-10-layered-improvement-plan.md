# 分层改进清单（2026-11-10）

> 配套：[2026-11-10-lessons-two-days.md](2026-11-10-lessons-two-days.md)（反模式与出处在这里，本文件只管「改哪、怎么算改好、多贵、撞不撞车」）。
>
> **读法**：每条四格——**落点**（文件:行 / 函数）· **判据**（怎么算改好了，可复算）· **代价** · **冲突标记**。
> 冲突标记只有两种结论：**已被覆盖（不派）** 或 **新增 / 可独立落**。被覆盖的条目保留在表里，是为了防止下一个人重复派活。
>
> 六条在跑的线（下称「在跑线」）：① RPC 合支（`fix/rpc-honesty` 等）② 四条假成功 + 两条假失败修复
> ③ `check-action-evidence.py` ④ 墙钟门禁（`check-wallclock-assertions.py`）⑤ 主智能体本体与蜂群
> ⑥ 领域专家包 ⑦ 四层对标调研（EvoFlow）。另有一条硬约束：**4 条前端已知红不得触碰**。

---

## 核心层（core/Rust + pyengine/Python）

| ID | 落点 | 判据 | 代价 | 冲突标记 |
|---|---|---|---|---|
| **C-1** `poker.start` / `poker.action` 成功态不可为 Null | `core/src/gateway/native.rs:65-73`、`core/src/gateway/_helpers.rs:13-17`、`core/src/gateway/methods.rs:1375-1393` | `dispatch_sync(&c,"poker.start",…).is_object()` 为真；`poker.action` 同；旧行为（Null→`py_unavailable`）有回归用例 | 小（3 文件，局部） | **已被覆盖（在跑线②）**。不派；本文只提供判据 |
| **C-2** `cron.update` / `cron.remove` 归属改读服务端主体 | `core/src/gateway/methods.rs` 的 `cron_update` / `cron_remove` 归属校验段；鉴权层派生 principal 的注入点 | ① 合法主体允许 ② **伪造 `agentId` 声明被拒**（两条测试同时存在，缺一不算）；③ grep 门禁：归属函数体内出现 `params.get("agentId")` 且无 principal → 判红 | **大**（跨鉴权层，改请求上下文） | **新增**，但与在跑线①有交集（它只补齐了同一口径）。**建议单独立项**，不要塞进 RPC 合支 |
| **C-3** 扫描器覆盖量护栏补齐 TS/JS | `scripts/check-hardcoded-values.py` `lex()`；`scripts/hardcoded-coverage-baseline.json` | 覆盖率仍 ≥ floor 99%；新增一条 TS 语料（含 `'` 在正则内）能被正确分词；反向：改回旧词法 → 护栏必红 | 中（词法器是热路径，误判会连锁） | **新增 / 可独立落**。Rust 侧已完成（L13），TS 侧**未覆盖**且不许写成「已覆盖」 |
| **C-4** 打包台账 `gate` 段补「时间窗 + 产物集合相等」 | `scripts/package_channel.ps1:370-374`（已有 exit code 对账）之上加两项 | ① stamp 的 `measuredAt` 落在本次构建窗口内，否则判红；② manifest 的产物集合 == 磁盘实际产物集合（多一个/少一个都红）；③ 故意删一个产物文件 → 台账判红 | 小（纯 PowerShell，无编译） | **新增 / 可独立落**（不碰 core、不碰 webui）。对应 L05 |
| **C-5** `check-version-sync.py --fix` 自相矛盾 | `scripts/check-version-sync.py` 的 `--fix` 复验段 + 普通模式分流 | 二选一必须落定：**(a)** 给 `WEBSITE_FILES` 加 data-ver 重写；**(b)** `--fix` 后把 website 单列「待手改」并不计入 `still`。判据：干净树上 `--fix` 后 `--print` 15 行全一致且 exit 0 | 小 | **已完成 2026-11-10**：选 **(b)+强化**——`--fix` 仍不重写官网文案，但把漂移逐条打成 `MANUAL:` 且不阻塞 exit 0；**普通模式仍 exit 1**（门禁强度不降）。证据见经验册「更正 3」 |
| **C-6** release profile 调优（`lto` / `codegen-units` / `opt-level`） | `Cargo.toml` `[profile.release]` | 以**实测**为准：改后 `marguerite-core.exe` 字节数与构建耗时同机对照；收益写进 `installer-size-attribution` 的实测表，**估算项必须标「估算」** | **中**（需全量重编 + 重新量体积，且可能与 `strip` 无关——strip 已实测 0 B） | **新增 / 需重编核准**。对应 L11；不许把估算写成实测 |
| **C-7** 交付卡加 `base_commit` / `worktree_fingerprint` 两字段 | 交付模板（`docs/agents/08-kickoff-contract.md` 的交付节）+ 若有脚本化模板则同步 | 任何「已修」声明必须三元组齐全（基线 commit / 工作区指纹 / 证明命令读数）；缺一则交付卡不合格 | 小（纯文档 + 模板） | **新增 / 可独立落**。对应 L16；与在跑线无交集 |
| **C-8** `check-doc-cli-drift` 分类表与扫描范围 | `scripts/check-doc-cli-drift.py`（分类表 + 扫描根） | ① 新增 docs 子目录后 Tier0 不再恒红；② 会话导出 md 不进入扫描根；③ 现有 10 条重复 + 4 条假阳归零 | 中（门禁类，需 dogfood 全树） | **新增**，但**会碰 `check-*`** → 与 C-5 同批排期。对应 L18 / G03 |
| **C-9** 六个未接入 `verify.sh` 的门禁接线 | `scripts/verify.sh` 的 `--all` / `--core` dispatch；`scripts/gate-guard-manifest.json` | 每个脚本三要素齐全（存在 / 真实执行行 / 基线）；`check-commit-consistency.py` 零接线必须先修 | 中（改 `verify.sh` 会牵动**门禁计数**：`gate-facts.json` 与六处文档断言要同步，否则 `check-gate-facts` 判红） | **部分已被覆盖**（gate-claim-reconciliation 已给补法，wallclock/action-evidence 已接）。**剩余项先查现状再派**，别重复接 |
| **C-10** pyengine 依赖精确钉版 | `pyengine/requirements.lock`（新增）、`pyengine/pyproject.toml`、`server/requirements.txt`（已钉但无 lock） | 干净 venv 按锁文件装 → 与开发机同版本；`>=` 全部改 `==` 或加 lock | 中（要重建 venv 验证） | **已完成 2026-11-10**：`requirements.lock` 112 个 `==` + `pyproject.toml` 9 条区间（实测版本 + 下一大版本上界）；干净环境装两次集合相等、`tests/unit` 884 / `tests/test_gateway` 2969 两次一致（证据见经验册 L15）。**新待办**：`server/requirements.lock` 仍缺 |

---

## 工作台层（webui / GUI 前端与交互）

| ID | 落点 | 判据 | 代价 | 冲突标记 |
|---|---|---|---|---|
| **W-1** `PokerView.createAndStart` 五个返回值逐个判定 | `webui/src/views/PokerView.vue:190-205` | ① `join`×3 / `start` / `auto` 的 `ok` 被读；② 任一步失败 → UI 停在可恢复态并给具体步骤名（不是笼统 error）；③ 单测覆盖「start 返 ok:false 时不得进入牌桌」 | 小 | **已被覆盖（在跑线②的前端侧）**。不派；只把判据登记进验收清单 |
| **W-2** 多步写操作抽成「回读校验」的 saga | `webui/src/views/PokerView.vue` 及同族多步页（`stores/` 中调用链 ≥3 的写操作） | 每个 saga 末步必须回读一次并与期望态比对；比对失败即回滚或明示「部分完成」；禁止「调完不看、末尾另拉 state」 | 中（涉多处页面，需统一 helper） | **新增**，但与在跑线②边界重叠。**建议只做 helper + 一条示范页**，不要全量铺开 |
| **W-3** `toBeTruthy()` 换真值断言 | `webui/src/views/ReviewReportView.test.ts:227-235`（`:233`/`:235`） | 两条改成 `toContain` / `toHaveAttribute`；**反向**：把被测文案改错 → 断言必红（当前不会红） | 小（仅测试） | **新增 / 可独立落**。**必须避开 4 条前端已知红**；跑 `--webui` 时先确认这 4 条不在本文件 |
| **W-4** 用户可见「已触发/已保存/已完成」必须有取证 | `webui/src/locales/*` 的完成类文案 + 触发点（grep `已触发`/`已保存`/`已完成`） | 每处完成文案能指到一次回读或一条 action evidence；指不到的改文案（「已提交，结果待确认」） | 中（文案面广，需逐条过） | **新增**，与 `check-action-evidence.py`（在跑线③）互补：后者管后端，这里管**用户感知层**（L01 第 2 段） |
| **W-5** 空状态改为功能导览卡 | `webui/src/views/ChatView.vue`（或 `/chat` 空态组件） | 空态有 3–6 张可点击导览卡，点击直达对应功能；不替代纯文本提示 | 小 | **新增**。依据 EvoFlow 调研 D5（`docs/research/2026-11-10-evoflow-design-research.md:379`）——**调研已完成，不要重做** |
| **W-6** 按钮四态 + 骨架屏统一 | `webui/src/style/*.css` 的按钮类；列表/详情加载态组件 | 四态（主/次/危险/加载）与骨架屏各一处 token 化实现，页面不再各写一套 | 中（会扫较多页面） | **新增**，但与「4 条前端已知红」区域**可能重叠** → 先列清单再动 |
| **W-7** 间距收敛到 4/8/12/16/20/24 阶 | `webui/src/style/*.css` | 散值（13/17/22 等）归零或进白名单；有 token 别名 | 中 | **新增**。EvoFlow D1（同文件 `:375`）。**与 W-6 同批做才省事** |
| **W-8** 过渡时长三档 token | 同上 | 140/200/300ms 三档，无散值 | 小 | **新增**。EvoFlow D7（同文件 `:381`），价值最低，可最后做 |

---

## 智能体层（本体 / 主管链路 / 子体蜂群 / 技能与提示词）

| ID | 落点 | 判据 | 代价 | 冲突标记 |
|---|---|---|---|---|
| **A-1** 常驻「第一性职责」注入 | `core/src/agent/runtime.rs:51-58` `PRIME_DIRECTIVE`；注入点 `:811-815` | 六档模式全部在场；删块 → 6 条测试红（已实测）；静态前缀逐字节一致 | — | **已完成**（在 `Marguerite-wt-chief`）。不派 |
| **A-2** 硬核工程七条 | 同文件 `:65-72` `HARD_ENGINEERING_DIRECTIVE`；`:817-821` | 同上；`PRIME+HARD ≤ 1024` token（实测 926） | — | **已完成**。不派 |
| **A-3** 主管条款（仅协作模式注入） | 同文件 `:79-86` `CHIEF_DIRECTIVE`；`:824`；开关 `Orchestrator::collaborative()`（`core/src/orchestration/mod.rs:812`） | 关：一条不加；开：在场；删块 → 1 条测试红（已实测）；`set_mode`/`set_force_solo` 三处传播 | — | **已完成**。不派 |
| **A-4** 「等等」歧义消解 6 行表进本体 | 新载体 `docs/agents/gotchas/07-two-day-failure-modes.md` + `core/src/agent/personas/senior-dev-engineer.md:19-21` 的 A6 条款加指向 | 6 条语料（3 etc. + 3 wait）**6/6 判对**；补全内容与用户原话分开呈现，一句话可撤销 | 小（md + 语料；若进运行时本体则中等） | **新增 / 可独立落**。现状 A6 只覆盖 etc. 一侧（L12） |
| **A-5** 主管派活模板（验收判据 + 禁止改动清单） | `CHIEF_DIRECTIVE` 第 7 条已写；缺**可复用模板**（新子体提示词的骨架） | 每次派活产出三件：任务 / 验收判据 / 禁止改动清单；模板有反例（「做得更好」不算判据） | 小（md 模板） | **部分已被覆盖（在跑线⑤）**：条款已进 `CHIEF_DIRECTIVE`。**要派的是模板文件，不是改条款** |
| **A-6** 子体连续失败两次 → 换策略/换子体的**运行时计数** | `core/src/orchestration/` 的调度回路（现状只有条款，无计数器） | 同一子体同一问题第 3 次分派被拒绝或强制换人；日志可见计数 | 中（要碰调度状态机） | **新增**，但与在跑线⑤**同文件** → **必须等它落再动**，否则冲突 |
| **A-7** 技能清单自检 | `scripts/check-skill-manifest.py`（19,316 B，已存在并登记 `gate-guard-manifest.json:75`） | 五条断言 + 自证；新增技能时 frontmatter/触发词/描述相似度/目录名/文档引用全过 | — | **已完成**。不派 |
| **A-8** 领域专家包路由 | `core/src/agent/personas/` + 专家包 worktree | — | — | **已被覆盖（在跑线⑥）**。**不派** |
| **A-9** IA / 间距 / 字阶的四层对标结论 | `docs/research/2026-11-10-evoflow-design-research.md:373-395`（D1–D8） | 每条决策有落点；**不重做调研** | — | **调研已完成**。落点见 W-5/W-6/W-7/W-8 |
| **A-10** 判红三成因写进本体 | `runtime.rs` 的 `HARD_ENGINEERING_DIRECTIVE` 第 4 条（"深层隐形缺陷先假设再取证"）已近似覆盖 | 遇到红先给三分类 + 对照组读数，再动手 | 小（改一段常量文案） | **新增**，但与 A-2 **同文件同函数** → 若 A-2 未合入，等合入后加一句；**不要并行改同一常量** |

---

## 排期建议（只给顺序，不给时间）

1. **先做零冲突的三条**：C-4（打包台账）、C-7（交付卡字段）、W-3（弱断言）——都不碰 core 编译、不碰在跑线。
2. **再做门禁类**：C-5 已完成（2026-11-10）；剩 C-8 + C-9 同批（都改 `check-*` / `verify.sh`，且都要同步 `gate-facts.json` 与文档数字）。
3. **等线**：C-2（依赖鉴权层）、A-6（与在跑线⑤同文件）、W-6/W-7（可能压到 4 条已知红）。
   可做可不做的两项是 C-6（需重编核准）与 W-8（价值最低），不影响前两条的顺序。
4. ~~等授权~~ **已完成（2026-11-10，见 M7）**：墙钟「判据 + 基线」连同 wt 树 3 个未提交的代码修复已按文末「合并收件箱」顺序一次落完；
   判据（`--self-test` 13/13、判据跨行、基线 `reason` 与 `changedAt` 同改）与逐项读数见 M7 行。

## 目标

把 2026-11-09～11-10 两天里暴露的 18 条失败模式，逐条落到「核心 / 工作台 / 智能体」三层，
每条给出**落点 + 判据 + 代价 + 冲突标记**，使下次同类事件能被**提前拦住**而不是事后复盘。
不追求一次改完：本文件的首要产出是「**别把已经在做的再派一遍**」。

## 范围

- **在内**：core/Rust、pyengine/Python、webui/GUI、智能体本体/主管链路/子体蜂群/技能与提示词。
- **不在内**：① 4 条前端已知红（明确禁碰，所有前端项都标「须避开」）；② 已由在跑线覆盖的实现
  （**边界：仅指经验册 §4 表里点名的那几条**，未列出的实现不在内；只保留判据用于验收，不派活）；
  ③ 本轮不做代码实施——本文件只给落点与判据，实施另起 worktree。
- **判据来源**：`docs/audit/2026-11-10-lessons-two-days.md` 的 L01–L18。

## 里程碑 / 进度

| 阶段 | 内容 | 状态 |
|---|---|---|
| M1 | 经验册 `lessons-two-days.md`（18 条，带出处/判据/未核实清单） | **已完成**（2026-11-10） |
| M2 | 本分层清单（三层 28 条：C 10 / W 8 / A 10 + 排期） | **已完成**（2026-11-10） |
| M3 | 三条低冲突规则载体（R28/R29/R30 + SKILL 一行版 + gotchas/07） | **已完成**（2026-11-10） |
| M4 | 零冲突代码项 C-4 / C-7 / W-3 | 待排期 |
| M5 | 门禁类 C-5 / C-8 / C-9 同批 | C-5 **已完成**（2026-11-10）；C-8 / C-9 待排期（需同步 `gate-facts.json`） |
| M6 | 等线项 C-2 / A-6 / W-6 / W-7 | 阻塞中（依赖在跑线） |
| M7 | 墙钟判据 + 基线合并（含 wt 树 3 个未提交代码修复） | **已完成**（2026-11-10）。三条判据：① 换入脚本 `--self-test` **13/13**、退出码 0；② 判据由「单行正则（assert 与 elapsed 同行）」改为「整个 `assert*!` 调用体按括号配平跨行」，主树实测重算 `files` 42 / `合计` 126；③ 基线 `reason` 与 `changedAt` 同一次改，且 `reason` 写明「−13 假阳 / −1 重复计数 / +12 折行真命中 / −4 随修复消失」，不把净差 −6 说成「修好了 6 处」 |

## 风险

| 风险 | 触发条件 | 应对 |
|---|---|---|
| 与在跑线撞同一文件 | C-2 碰 `methods.rs`、A-6 碰 `orchestration/`、W-6/W-7 碰已知红区域 | 冲突标记已逐条写明；等线项不并行 |
| 门禁计数漂移 | C-9 改 `verify.sh` 的 dispatch | 同批改 `scripts/gate-facts.json` + 六处文档断言，否则 `check-gate-facts` 判红 |
| 文档体积超限 | `08-kickoff-contract.md` 已 31,559 B（上限 32,768） | 再加规则前先按 §D 拆到 `docs/agents/kickoff/` |
| 台账/体积结论被当成实测 | C-6 只有估算 | 估算与实测分表，估算项写明「需要什么才能测」 |
| 把「对方自述已完成」误读成「真完成」 | 验收时采信对方自述 | 验收一律用本表判据，不看对方完成声明（对方声明的范围需逐条对 `file:line`） |
| 收件箱副本丢失 | 清理 wt 工作区（`remove` / `prune` / 删目录）前未核对 | 副本已移出仓库到 `D:\Downloads\Marguerite-merge-inbox\wallclock\`；清理前先比对 SHA256（见文末「合并收件箱」） |

## 验收

本文件算「有用」的四条可判定标准：

1. 每条都四格齐全（落点 / 判据 / 代价 / 冲突标记），缺一格即不合格。
2. 冲突标记只允许两种结论：**已被覆盖（不派）** 或 **新增 / 可独立落**；出现第三种措辞视为未判定。
3. 被覆盖的 8 条（C-1 / C-9 部分 / W-1 / A-1 / A-2 / A-3 / A-7 / A-8）在下一轮里**不得**再被派活。
4. M4 起的每项落地时，必须附「删掉它 / 改坏它 → 变红」的实测记录（模板见经验册 L03 / L13 / L18）。

## 与「已被覆盖」条目的纪律

被覆盖 ≠ 已完成。被覆盖的条目在本文件里只保留**判据**，用于验收别人那条线——**验收时用的是本表的判据，不是对方的自述**。

---

## 合并收件箱（wallclock 判据 + 基线，2026-11-10 登记 → 2026-11-10 已合并）

> 本节最初只**登记**；**2026-11-10 已按 §4 顺序合并完毕**（M7 已完成），下面保留当时的登记读数与预期判据，
> 供事后复算。读数只对 `D:\Downloads\Marguerite-wt-wallclock`（detached HEAD `2101092`）与
> 主树 `D:\Downloads\Marguerite` 当日磁盘内容成立；按经验册「时效四条规则」，引用时必须连树一起引用。
> ⚠️ 收件箱里 4 条 SHA256 是**合并前**的 wt 树副本；合并后主树基线为 5,599 B（重算过 `files`/`stock`），
> 脚本仍为 25,636 B，两者与收件箱不再逐字节相同——复核以主树文件为准，收件箱仅作历史留档。

### 0. 唯一副本（已移出仓库）

`D:\Downloads\Marguerite-merge-inbox\wallclock\`（仓库外，`git status` 看不到，也不会随 clone 走）：

| 文件 | 字节 | SHA256 | 来源 |
|---|---:|---|---|
| `check-wallclock-assertions.py` | 25,636 | `B320BB6C8866CE151124DFBD9740ED6F9A570A81AACD5B0C0B374E7A6799AA14` | wt 树 `scripts/`（`??` 未跟踪） |
| `wallclock-baseline.json` | 4,844 | `5B071276802B7D81421EE10B1786546F42434D21BD58E978C3373F595553FA19` | wt 树 `scripts/`（`??` 未跟踪） |
| `2026-11-10-wallclock-stock.md` | 5,822 | `62036F8BA41BB2B91047BD03BCFD2185D294E07C125A36967FBB6EEB686D2306` | wt 树 `docs/audit/`（`??`，基线 `_policy` 指向它） |
| `wallclock-code-fixes.patch` | 8,704 | `E0DD4223D385B0240AB33F9D1317EA3B1410FC6F5F8B94DFE5AB10D005A40FD4` | `git -C wt diff` 三个 `M` 文件（见 §3） |

核对项：两个脚本副本与源文件**逐字节一致**（复制前后 SHA256 相同）；副本 `--self-test` = **13/13 PASS**（exit 0）；
脚本字节数 **25,636** 与「自检 13 条」两项都能对上 wt 树原件。

> **这是唯一副本。任何清理 worktree（`git worktree remove` / `prune` / 删目录 / 重装环境）的动作前，
> 必须先确认它已在主树落地。** 另外三项不是「顺手多抄的」：少了 stock 台账，合并后的基线 `_policy`
> 就是一条死链；少了 patch，那 3 个文件里**未提交**的修复会随 worktree 一起消失。

### 1. 改进版判据扫主树：10 个文件 / 12 处越基线

（合计命中 14 处：`uia_driver.rs` 记 3 处，主树基线允许 2 处，越界的是 `:1446` 那条**折行**断言。）

| # | 文件:行 | 断言原文（抽取行） | 主树基线 | 判定 |
|---|---|---|---:|---|
| 1 | `core/src/automation/audit.rs:1007` | `started.elapsed() < Duration::from_secs(10)` | 0 | 存量：预算 1s，阈值 10×，失败只可能由挂死触发 |
| 2 | `core/src/cli/pipe_input.rs:237` | `sw.elapsed() < Duration::from_secs(2)` | 0 | 存量：探「没走 300s 空闲超时 / 5s 读超时」；语义已由 `!got.timed_out` 断言，实测毫秒级 |
| 3 | `core/src/desktop_automation/uia_driver.rs:1446` | `start.elapsed() >= Duration::from_millis(120)` | 2 | 存量：**下界**断言（验证真的轮询近预算），负载只会让它更慢→仍通过；`:1450`/`:1475` 在基线内 |
| 4 | `core/src/gateway/chat.rs:6484` | `tokio::time::Instant::now() < deadline` | 0 | 存量：5s 截止 + 50ms 轮询的挂死守卫（100×） |
| 5 | `core/src/gateway/chat.rs:6748` | `std::time::Instant::now() < deadline` | 0 | 存量：同上（`std` 版） |
| 6 | `core/src/guard/escalation.rs:480` | `t0.elapsed().as_millis() < 200` | 0 | **真缺陷**：200ms 订阅→发布 SLA；`timeout(500ms)` 已保证「收到」，200ms 只增加假红 |
| 7 | `core/src/harness/dsh_plugin_host.rs:442` | `started.elapsed() < Duration::from_secs(5)` | 0 | 存量：预算 400ms（12.5×）；**wt 树没有这个文件**（晚于那棵树），故从未登记 |
| 8 | `core/src/plan/runner.rs:2566` | `t0.elapsed().as_millis() < 200` | 0 | **真缺陷**：同 6 的 200ms 族；wt 已改写成路由完整性断言 |
| 9 | `core/src/plan/runner.rs:2695` | `t0.elapsed().as_millis() < 200` | 0 | **真缺陷**：同上 |
| 10 | `core/src/pyengine/client.rs:739` | `started.elapsed() < Duration::from_millis(500)` | 0 | 存量：200 次同步发送的「不阻塞」读数，500ms vs 微秒级（≥100×） |
| 11 | `core/src/pyengine/sidecar.rs:2381` | `started.elapsed() < Duration::from_secs(5)` | 0 | **真缺陷**：预算 200ms；wt 已改成非墙钟断言 |
| 12 | `core/src/sandbox/provider.rs:495` | `started.elapsed() < Duration::from_secs(30)` | 0 | 存量：注释明写「只挡真正的挂死（>30s）」 |

**分布：真缺陷 4 处（3 文件：`escalation.rs` 1、`runner.rs` 2、`sidecar.rs` 1）／存量 8 处（7 文件）。**

判定用的一条可复算口径：**阈值 ≥5× 该路径操作预算、或本身就是下界断言、且失败只可能由「挂死 / 走了错误超时分支」触发 → 存量；
阈值就是性能 SLA（这里全是 200ms 级）→ 真缺陷。** 边界注：`pipe_input.rs:237` 的 2s 不是 SLA，是「没走进 300s 空闲超时」的探针
（若将来只留 `!timed_out`，这条可直接删）。

> **关键发现（比「判据+基线」更急）**：那 4 处真缺陷在 wt 树里**已经修好**——`escalation.rs`、`sidecar.rs` 被改写，
> `runner.rs` 两条换成路由完整性断言；三个文件在 wt 树是 `M`（**未提交**），合计 `39 insertions(+) / 34 deletions(-)`。
> 也就是说 wt 树不只有「新判据」，还有「新判据逼出来的代码修复」。只搬脚本会把它们留在原地烂掉。

### 2. 四种组合的预期读数（前两行是坑）

| 组合 | 主树读数 | 结论 |
|---|---|---|
| 只换判据（新脚本 + 主树 42 文件旧基线） | **10 文件 / 12 处**越基线 | **FAIL**——现在直接覆盖脚本就会撞这面墙 |
| 判据 + wt 的 47 文件基线 | **4 文件 / 5 处**（`escalation` 1、`dsh_plugin_host` 1、`runner` 2、`sidecar` 1） | **FAIL**——那 47 条是在 **wt 树**上算的，那棵树已经修掉了 3 个文件；`dsh` 那棵树里根本没这个文件 |
| 判据 + 基线（按主树重算，不并代码修复） | `files` 42 → **45**，`合计` 132 → **130**，`stock` **14** 条 | **PASS**，但等于给 5 处未处置命中发「允许存在」许可 |
| 判据 + 基线（先并 3 个代码修复，再按主树重算） | `files` 42 → **42**，`合计` 132 → **126**，`stock` **10** 条 | **PASS**（推荐）——2 条真缺陷进台账标「已处置」，2 条随 `runner.rs` 改写消失 |

`合计` 变小的三笔账（**不是「代码变少」**）：

- **−13**：旧判据假阳，6 个文件在新判据下 0 命中——`budget_policy.rs` 3、`media.rs` 3、`video_gen.rs` 3、
  `turn_budget.rs` 2、`subagent.rs` 1、`macros.rs` 1（全是 `as_secs()` 读配置值、`duration` 出现在序列化字符串里、
  `Instant::now()` 当入参）；
- **−1**：同一调用体里的两处 `elapsed()` 旧判据算两次（`tools/tool_cycle.rs` 4→3）；
- **+12**：折行断言（上表）。

### 3. 合并时基线怎么写（`reason` / `changedAt` 原文）

按「并代码修复」那一档（推荐），`reason` 建议原文：

> 判据由「单行正则（assert 与 elapsed 同行）」改为「整个 `assert*!` 调用体按括号配平跨行」，
> 并排除 `as_secs()`、序列化字符串里的 `duration`、作为入参的 `Instant::now()`；基线按主树重算：
> files 42→42、合计 132→126（−13 旧判据假阳、−1 同调用体重复计数、+12 折行真命中，再 −4 随代码修复消失）。
> 这不是放宽：删除的 13 条是旧判据假阳，新增的 12 条是尺子变宽后露出的真实存量。

- `generated` / `changedAt` 同为 `2026-11-10`，**必须与 `reason` 同一次改动**；
- `files`：按主树重算后逐文件写入（**不要**沿用 wt 的 47 条，也不要在旧 42 条上做「+12 不动 −13」的半改）；
- `stock`：wt 的 9 条按主树行号校正（`chat.rs` `6392/6656` → **`6484/6748`**；`uia_driver.rs` 三条不变），
  加上 `dsh_plugin_host.rs:442`（共 **10** 条）；`escalation.rs` / `sidecar.rs` 两行保留在台账里标「已处置」。

> 规矩重申：**基线只因「尺子变宽」才可增长，且 `reason` 与 `changedAt` 必须同时改。**
> 判据没变而数字变大，永远是缺陷；这次是前者，理由要写「单行正则 → 整个调用体跨行配平」，不能写「代码变多」。

### 4. 合并步骤（2026-11-10 已按此顺序执行完毕；保留为可复算记录）

顺序不能换：第 2 步（代码修复）必须排在第 3 步（重算基线）之前，否则基线会把那 4 处真缺陷登记成「允许存在」。

1. 从收件箱把脚本 + 基线拷回 `scripts/`，**同一次**替换；
2. 应用 `wallclock-code-fixes.patch`（3 个文件），先跑它们各自的单测；
3. 按主树重算基线（`files` 42 / `合计` 126 / `stock` 10），写 `reason` + `changedAt`（见 §3）；
4. `python scripts/check-wallclock-assertions.py` → 期望 `[PASS]`；`--self-test` → **13/13**；
5. 把 `docs/audit/2026-11-10-wallclock-stock.md` 补进主树（基线 `_policy` 指向它，缺了就是死链）；
6. 最后跑 `bash scripts/verify.sh --clean --all`（发版前）。

---

## 附：`check-doc-quality` 的去留与证据（2026-11-10）

**结论：不接线、不删除。** 它是**交付物**质量清单（pptx / docx / md 交付件），不是仓库文档 linter；
`--kind auto` 已收紧成**只看文件名 + 首个标题**，正文用词不再参与分类。

**为什么不能接进 `verify.sh`（证据，别只留结论）**：旧实现拿 `text[:2000]` 找关键词，同一份文档的判定随段落位置翻转。
可复现实验（2026-11-10 实测，旧逻辑与新实现同跑）：

| 用例 | 旧实现 | 新实现 |
|---|---|---|
| `quarterly-notes.md`，标题「季度计划书」，「演示」在 3,055 字符处 | `plan` | `plan` |
| **同一份正文**，只把「演示」挪到 174 字符处 | **`ppt`** | `plan` |
| `report.md`（无类型词），「演示」在 3,055 字符处 | `generic` | `generic` |
| 同一份正文，「演示」挪到 174 字符处 | **`ppt`** | `generic` |
| 真实文件 `docs/audit/2026-11-10-lessons-two-days.md` | **`ppt`**（首段列举「说明书 / 计划书 / PPT 大纲」） | `generic` |
| 真实文件 `docs/audit/2026-11-10-layered-improvement-plan.md` | `plan` | `plan` |

→ 同一份「计划书」，只把一句话从 3,055 字符处挪到 174 字符处，旧实现就从 `plan` 翻成 `ppt`。
**读数不可预期的量具接进 CI，只会逼人写注水文档**；要接线，先让分类只依赖文件名与标题（已做），
再补反向用例（旧实现下必红——新 selftest 已含 3 条，共 9 条全 PASS）。

当前读数：两本审计册在新分类器下 `[PASS]`（通用文档 34 节 / 34,474 字；计划书 12 节 / 8,066 字）。
