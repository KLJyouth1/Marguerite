# 两天经验蒸馏（2026-11-09 ～ 2026-11-10）

> 口径：每条按「**反模式 → 真实案例（带出处）→ 判据（可复算）→ 该改哪**」四块写。
> 出处一律给「文件 + 行号或章节」；本机读不到、对不上的，写在 §3「未核实」，**不补猜**。
> 本文件**不是规则载体**：可执行条文落在 `docs/agents/08-kickoff-contract.md`（顺延 R28 起）、
> `docs/agents/skills/marguerite-kickoff-contract/SKILL.md` 与 `docs/agents/gotchas/07-two-day-failure-modes.md`。
> 本文件**不声称任何修复已完成**；「已改」只写有新鲜证据的那几条，其余写「该改哪」。

---

## 时效声明（先读这段，再读正文）

**核实时刻**：2026-11-10（本文写作会话内实测；同日第二轮复核已更新为下列读数）。**基线 commit**：`2101092`（`git rev-parse --short HEAD`）。
**工作树状态**：`git status --short` 共 **262** 条未提交项（写作时为 255，第二轮复核时 262——这个数字本身就是「现状会腐烂」的演示）。
→ 本册所有「现状」都是「**某棵工作树在某一分钟的样子**」，不是「仓库已发布的状态」。

**为什么写这一段**：并行线一推进，正文里的「现状」就会腐烂。本册是 2026-11-09～10 的切片，
其中若干条在写完后几小时内就被别的线改掉了。**腐烂的现状比没有现状更危险**——它看起来像新鲜证据。

### 时效四条规则（读者与后续维护者都按这四条办）

- **现状类结论必须带一条自查命令**，读者一条命令就能判断它是否还成立（下表）。
- **命令读数与正文冲突时以命令读数为准**：先确认「是不是同一棵树」，再当场把正文改成新读数并标 `[已过期]`。
- **被后续改动作废的条目一律标 `[已过期]`，不删原文**——删掉等于抹掉教训，下一个人会把同一个坑再踩一遍。
- **未合并 = 不存在**：凡写「某门禁已能……」必须同时写清它所在的**分支 / 提交 / 工作区**；
  修好但躺在 worktree 里的东西，对任何 clone、任何 CI、包括下一个读册子的人，**都等于没有**。
  这条是 2026-11-10 最贵的一课：两个人各拿一棵树互相纠正「9 条 vs 13 条」，两句读数都真，错在没有标树。

### 现状类结论 ↔ 自查命令（逐条可复算）

> 命令按 Windows PowerShell 写（本机环境）；bash 把 `$LASTEXITCODE` 换成 `$?`。

| # | 正文位置 | 本册写的现状 | 自查命令 | 判据（满足即「仍成立」） |
|---|---|---|---|---|
| S1 | §0 两条链表 | 主树 `--all` 调度 **56** 项 | `python scripts/check-gate-facts.py; echo "EXIT=$LASTEXITCODE"` | exit 0，且与 `scripts/gate-facts.json` 的 `value` 一致 |
| S2 | §0 两条链表 | 治理层**七**守卫 | `python -c "import json;d=json.load(open('scripts/gate-guard-manifest.json',encoding='utf-8'));print(len(d.get('guardians') or d.get('guards') or []))"` | 打印 7 |
| S3 | L03 现状更正 | 五个「被声称」脚本均已存在 | `python -c "import os;print(sum(os.path.isfile('scripts/check-%s.py'%n) for n in ['gate-facts','universal-claims','skill-manifest','wallclock-assertions','ps1-encoding']))"` | 打印 5 |
| S4 | L03 现状更正 | 墙钟门禁「还缺一次会红的自检」 | `python scripts/check-wallclock-assertions.py --self-test; echo "EXIT=$LASTEXITCODE"` | 每条 `[PASS]` + exit 0 → **原文已过期**，见更正 1 |
| S5 | L03 / T01 | 主树墙钟门禁对 `runner.rs` 的**折行**断言仍盲（0 命中）；改进版在 `Marguerite-wt-wallclock` 工作区，对同一文件命中 **2** 处 | 两棵树同一条命令，只换脚本路径：`python -c "import importlib.util as u,sys;from pathlib import Path;s=u.spec_from_file_location('w',sys.argv[1]);m=u.module_from_spec(s);sys.modules['w']=m;s.loader.exec_module(m);print(len(m.scan_file(Path('core/src/plan/runner.rs'))))" <脚本路径>` | 主树脚本 → `0`；`D:\Downloads\Marguerite-wt-wallclock\scripts\check-wallclock-assertions.py` → `2`（`2566` / `2695`）。见更正 2 |
| S6 | L06 | 版本镜像 **15** 处全一致 | `python scripts/check-version-sync.py --print; echo "EXIT=$LASTEXITCODE"` | `SCANNED=15` + 15 行 `ok` + exit 0 |
| S7 | L18 / G06 | `--fix` 遇 website 漂移必然 exit 1 | `python scripts/check-version-sync.py --fix; echo "EXIT=$LASTEXITCODE"` | **本树已 exit 0** → 原文已过期，见更正 3 |
| S8 | L07 | `toBeTruthy()` 仍在 `:233` / `:235` | `git grep -n toBeTruthy -- webui/src/views/ReviewReportView.test.ts` | 仍命中 `:233`/`:235` |
| S9 | L13 | 覆盖率基线 floor 99% 在守 | `python scripts/check-hardcoded-values.py; echo "EXIT=$LASTEXITCODE"` | exit 0，且输出含覆盖读数 |
| S10 | L17 | 243 个脏文件 | `git status --short \| Measure-Object -Line` | 本次 255（见文首）→ 这条只能当**历史切片**读 |
| S11 | §4 | `check-action-evidence.py` 已接线 | `python -c "import io;t=io.open('scripts/verify.sh',encoding='utf-8').read();print([l.strip() for l in t.splitlines() if 'check_action_evidence' in l][:3])"` | 打印真实执行行（非注释、非 echo） |

### 已被后续改动作废的条目（保留原文 + 更正）

**更正 1 · L03「还缺一次会红的自检」`[已过期]`**

原文（L03 现状更正段末）：「必须补一次 `--self-test` 红证（拿已知违规当夹具，脚本报红才算这道闸活了）」——
**该缺口已关闭**。2026-11-10 第二轮**两棵树各跑一次**，两次都 exit 0：

| 树 | 脚本 | `--self-test` 条数 |
|---|---|---|
| 主树 `D:\Downloads\Marguerite`（HEAD `2101092`） | `scripts/check-wallclock-assertions.py`（18,485 B） | **9** 条全 `[PASS]` |
| `D:\Downloads\Marguerite-wt-wallclock`（HEAD `2101092`，detached） | 同路径（25,636 B，**未跟踪**） | **13** 条全 `[PASS]` |

> 口径更正：本册第一版把「13 条」写成「对方记错了」，**这个说法是错的**。13 条确实存在，只是存在另一棵树里；
> 两句话都真，错在两边都没标树。这就是下面「更正 2」要立的规矩——**未合并 = 不存在**。

**更正 2 · T01 的两处墙钟断言：主树仍「看不见」，改进版在另一棵工作区里看得见**

这不是「谁测错了」，而是**两棵树各有一个版本**。2026-11-10 第二轮两棵树都实测过，读数并列如下：

| 观察项 | 主树 `D:\Downloads\Marguerite` | `D:\Downloads\Marguerite-wt-wallclock` |
|---|---|---|
| 脚本状态 | 已提交（tracked） | **未跟踪 `??`**，worktree HEAD `2101092`（detached） |
| 脚本字节数 | 18,485 B | 25,636 B |
| 判据 | `assert!(` 与 `elapsed(` **必须同一行** | 从 `assert*!(` 起**按括号配平取整个调用体**（`_assert_span`，可跨行） |
| `--self-test` | **9** 条全 PASS | **13** 条全 PASS（多出的一条正是「跨行 assert（T01 形状）」夹具） |
| 全量扫描 | 2,523 文件 / 132 处已登记 / 基线 42 文件 → `[PASS]` | 2,088 文件 / 123 处已登记 / 基线 47 文件 + 9 条存量 → `[PASS]` |
| 对**主树** `core/src/plan/runner.rs` 的命中 | **0**（`:2565 assert!(` 与 `:2566 t0.elapsed()…` 被折行拆开） | **2**（`2566` / `2695`，与 T01 登记完全对上） |
| 用改进版扫**主树**全量（配主树的旧基线） | — | **10 个文件、12 处越基线** → 会 `[FAIL]`（其中 `runner.rs` 0→2）。注：用它自己的 47 文件基线扫它自己的树是 `[PASS]`；基线已按新判据重算过 |

**树内事实（四条，全部有命令可复算）**

- 主树这道闸**今天仍然对 rustfmt 折行的墙钟断言是盲的**：S5 命令在主树脚本上打印 `0`。
- 改进版确实修好了这个盲区：拿它扫主树的 `runner.rs`，打印 `2`，行号就是 `2566` / `2695`。
- 但它**不在任何分支、任何提交上**：那份工作区里 `git status --short` 是 `?? scripts/check-wallclock-assertions.py`；
  worktree 是 detached HEAD（`git rev-parse --abbrev-ref HEAD` = `HEAD`），
  `git cat-file -t c66cda2b` 在本仓对象库里直接 `fatal: Not a valid object name`（该 hash 可能来自另一份 clone，
  以磁盘上的未跟踪文件为准）。→ **「修好了」与「生效了」之间隔着一个合并。**
- 该线还顺手把 `runner.rs` 那两条墙钟断言**换成了路由完整性断言**（`git diff --numstat` = `19 16`），
  所以它自己那棵树扫出来是 0 命中——**不是它漏了，是它修了**。

**由此得到的两条判据**

- 引用「某门禁已能……」时必须写清**树 / 分支 / 提交**，否则读数无法复核（见文首规则四）。
- **基线与判据版本绑定，不可互换**：同一份主树代码，旧判据 132 处、新判据 130 处——总数变少而越基线文件变多。
  `132 → 130` 是**三件事叠加**，不是「代码变少」：**−13** 旧判据假阳（`budget_policy.rs` 3、`media.rs` 3、
  `video_gen.rs` 3、`turn_budget.rs` 2、`subagent.rs` 1、`macros.rs` 1；全是 `as_secs()` 读配置值、
  `duration` 出现在序列化字符串里、`Instant::now()` 当入参）；**−1** 同一调用体里的两处 `elapsed()` 旧判据算两次
  （`tool_cycle.rs` 4→3）；**+12** 折行断言（真命中，清单见分层清单「合并收件箱」一节）。
  把旧基线套到新判据上会**假绿**（13 处假阳与 12 处漏报互相遮蔽），把新基线套到旧判据上会**假红**。
  > 本册上一版把 `132→130` 只解释成「同一调用体算两次」，那只占 **1 处**；真正的大头是旧判据把非墙钟用法也算成了命中。

**合并收件箱（2026-11-10 已落盘，仓库外，故 `git status` 看不到它，也不会随 clone 走）**：
`D:\Downloads\Marguerite-merge-inbox\wallclock\`

| 文件 | 字节 | SHA256 |
|---|---:|---|
| `check-wallclock-assertions.py` | 25,636 | `B320BB6C8866CE151124DFBD9740ED6F9A570A81AACD5B0C0B374E7A6799AA14` |
| `wallclock-baseline.json` | 4,844 | `5B071276802B7D81421EE10B1786546F42434D21BD58E978C3373F595553FA19` |
| `2026-11-10-wallclock-stock.md` | 5,822 | `62036F8BA41BB2B91047BD03BCFD2185D294E07C125A36967FBB6EEB686D2306` |
| `wallclock-code-fixes.patch` | 8,704 | `E0DD4223D385B0240AB33F9D1317EA3B1410FC6F5F8B94DFE5AB10D005A40FD4` |

与源文件逐字节一致（复制前后 SHA256 相同）；副本 `--self-test` = **13/13 PASS**（exit 0）。
后两项不是顺手多抄：stock 台账是基线 `_policy` 的指向物（缺了成死链）；patch 是 wt 树里 3 个 `M` 文件的
**未提交**修复（`escalation.rs` / `runner.rs` / `sidecar.rs`，`39 insertions(+) / 34 deletions(-)`）——
不抄走，它们会随 worktree 一起消失。

> **这是唯一副本。任何清理 worktree（`git worktree remove` / `prune` / 删目录 / 重装环境）的动作前，
> 必须先确认它已在主树落地。**

**四种组合的预期读数**（12 处逐条清单、判定与分布见分层清单「合并收件箱」一节）：

| 组合 | 结果 |
|---|---|
| 只换判据（新脚本 + 主树 42 文件旧基线） | **FAIL**：10 文件 / 12 处越基线 |
| 判据 + wt 的 47 文件基线 | **FAIL**：4 文件 / 5 处（`guard/escalation.rs` 1、`harness/dsh_plugin_host.rs` 1、`plan/runner.rs` 2、`pyengine/sidecar.rs` 1）——那 47 条是在 **wt 树**上算的，它已修掉 3 个文件 |
| 判据 + 基线（按**主树**重算，不并代码修复） | **PASS**：`files` 42 → **45**，`合计` 132 → **130**，`stock` 14 条（等于给 5 处未处置命中发「允许存在」许可） |
| 判据 + 基线（先并 3 个代码修复再重算） | **PASS**（推荐）：`files` 42 → **42**，`合计` 132 → **126**，`stock` 10 条 |

**待办（不在本册声称已修）**：执行上表第 4 行——要动 `scripts/check-wallclock-assertions.py`、
`scripts/wallclock-baseline.json` 与那 3 个 `core/src` 文件，本轮红线：另一条线正在改，**不碰**。

**更正 3 · L18 第一条（G06）`[已过期]`**

原文：「`check-version-sync.py --fix` 只要 website 漂移就必然 exit 1」。**已修**（本轮改动，2026-11-10）：
`--fix` 的重写阶段仍不碰官网（官网 `data-ver` 是人工文案，同一元素可能同时写应用版本/引擎版本/年份，
按三段数字机械替换会误伤），但复验阶段把 website 单列为 `MANUAL:` 逐条打印、**不再阻塞 exit 0**；
普通模式（无 `--fix`）**仍把它算进 `drifted` 并 exit 1**，门禁强度不降。
证据：把 `website/index.html` 一处 `data-ver` 改成 `9.9.9` 后 → `--fix` exit 0 + 一行 `MANUAL`；无 `--fix` exit 1；
还原后 `--print` 15/15 全一致、`--fix` exit 0。

---

## 0. 先看这段：这两天的最大教训不是「有 bug」

**是「判定本身会坏，而且坏得比 bug 更像绿的」。**

18 条里有 6 条（L03 门禁只有名字 / L04 判红三成因 / L13 词法吞并 / L14 测错流 / L15 松绑定 /
L18 门禁自身 bug）坏在**量具**而不是产品；另有 4 条（L01 / L02 / L16 / L17）坏在
**返回值与最终状态脱钩**。真正坏在业务逻辑上的只有 L08 一条（越权）。

> **一句话总纲**：**「绿」只证明「这道闸在当前扫描面上没报红」，不证明「产品对」；「红」也只证明
> 「某个读数越界」，不证明「产品坏」。两种情况都必须先问「这是谁的错」。**

### 两条链必须先分清（这是本轮所有数字打架的根源）

| 观察点 | 提交树 `2101092`（任何 clone） | 主树工作副本（未提交） |
|---|---|---|
| `AGENTS.md` §8 `--all` 条目 | 50 项 / 治理层四守卫 | **56 项 / 治理层七守卫**（`scripts/gate-facts.json:4` 实测值） |
| 五个「被声称」的门禁 | 0 命中 | 四个已暂存、wallclock 当时缺失 |
| 结论 | 这些闸**不在调度里** → 既不会绿也不会红 | 缺脚本走 fail-closed → 必然红 |

出处：`2026-11-10-gate-claim-reconciliation.md` §2（L66-80）。该文件在 worktree `Marguerite-wt-capability-playbook` 的 `docs/audit/` 下，**未随本仓发布**，故不给可点链接（本机路径不入库）。
-> 本文所有「现状」判断都以**主树磁盘实测**为准，并在 §3 标注与提交树的差异。

---

## 1. 十二条已知反模式（逐条核实）

### L01 假成功：回 `ok:true` 但最终状态没变（含用户感知层）

**反模式**：成功路径上「写参数被丢弃 / 只写运行态标记 / 不发起真实动作」，却照样 `ok:true`。
更隐蔽的一层是**后端已经诚实、前端仍弹「已触发」**——用户看到的就是假成功。

**真实案例**

1. **RPC 层（后端）**：192 条写类方法里确认 **4 条**假成功——
   `models.local.download`（不发起下载，只把台账写回 `not_installed`）、
   `models.local.start` / `models.local.stop`（共用一个函数体，只写 `m.started`）、
   `desktop.stop`（`close_apps=true` 回 `closed_apps:true`，实际 UIA 驱动只解绑窗口、COM 驱动自认 no-op）。
   出处：[2026-11-10-rpc-write-path-readback-sweep.md](2026-11-10-rpc-write-path-readback-sweep.md#L608-L617)（§7.3 表）；
   口径定义在同文件 [L13-18](2026-11-10-rpc-write-path-readback-sweep.md#L13-L18)。
2. **用户感知层（前端）**：`createAndStart()` 只判 `created.ok`，随后 `poker.join`×3、
   `poker.start`、`poker.auto` 的返回值**全部丢弃**，最后才 `poker.state` 拉一次状态。
   出处：[PokerView.vue:190-205](../../webui/src/views/PokerView.vue#L190-L205)（关键行 `:199` 只判 create，`:200-204` 丢弃五个返回值）。
3. **语义侧**：`terminal.backend.exec` 真执行并回 `exitCode`，但 `ok:true` **不随退出码变化**
   （退出码 1 也回 ok）——只看 `ok` 的消费方会误判成功。出处：rpc sweep §8.3.5 表（`terminal.backend.exec` 行）。

**判据**

- 后端：`ok:true` 必须由**最终状态**决定，不由「写动作是否返回 Ok」决定。
  可执行形式见 rpc sweep §8.3.2 的 `EVIDENCE_TOKENS` 与 §8.3.3 的运行时取证表（进程在跑 / 端口在听 / 行数 +1 / 文件非空）。
- 前端：`ok` 是**入参**不是**结论**——每个写类 RPC 的返回值必须被读一次并参与 UI 状态；
  禁止「调完不看、末尾另拉一次 state 掩盖」。
- 用户感知：用户可见文案里的「已触发 / 已完成 / 已保存」必须能指到一次回读或一条取证。

**该改哪**

- 代码：`models.local.{start,stop,download}`、`desktop.stop` 四条补真实动作或改回 `ok:false` 明确「未实现」；
  `PokerView.vue` 的五个返回值逐个判定。**这两处已被在跑的线覆盖**（见 §4）。
- 规则载体：`08-kickoff-contract.md` 新增 R28（成功判据 = 最终状态，不是返回码）；本册 L01 提供反例。

---

### L02 假失败：动作做成了却回「未实现」

**反模式**：成功态是 `()`，序列化为 `Value::Null`；而 dispatch 的判据是「返回值非 null 才算实现」，
于是**成功被当成未实现**。后果比假成功更吵：客户端重试 → 重复执行。

**真实案例**：`poker.start` 六环链条逐字可读——

1. [native.rs:66-73](../../core/src/gateway/native.rs#L66-L73) `ok_or_err(hub.start_room(room_id))`
2. [poker.rs:911](../../core/src/poker.rs#L911) `start_room(...) -> Result<(), String>`
3. [_helpers.rs:13-17](../../core/src/gateway/_helpers.rs#L13-L17) `serde_json::to_value(())` = `Value::Null`
4. [methods.rs:1375-1377](../../core/src/gateway/methods.rs#L1375-L1377) `if !res.is_null() { return Ok(res); }`
5. [methods.rs:1386-1393](../../core/src/gateway/methods.rs#L1386-L1393) 落进「Rust 未实现」→ 尝试 Python 侧车 → `py_unavailable`
6. [methods.rs:3827-3832](../../core/src/gateway/methods.rs#L3827-L3832) 同步路径 `if v.is_null() { Err(not_implemented) }`

出处：[rpc sweep §9](2026-11-10-rpc-write-path-readback-sweep.md#L782-L819)（含「上一轮误把 `poker.join` 也算进来，读签名后纠正」——`join_room` 返回 `Result<Seat,_>`，不受影响）。
影响面：`poker.start` 与 `poker.action`（`poker.rs:918-924`）。

**判据**

- 成功返回值**不可为 Null**：`dispatch_sync(&c, "poker.start", …)` 必须是对象且含 `ok`。
- 反向断言（比正向更有效）：对每个 `Result<(), _>` 型 RPC，断言 `result.is_object()`；空对象 `{}` 也要能表达「成功无载荷」。
- 与 L01 合起来就是一条：**「Null / 非 Null」不能承载「实现 / 未实现」，必须有独立的第三态。**

**该改哪**

- 局部：`poker_start` / `poker_action` 成功态显式回 `json!({ "ok": true })`。
- 全局（更正确）：handler 返回 `Option<Value>`，`None` = 未实现，`Some(Null)` = 成功无载荷。
- 已被在跑的「两条假失败修复」线覆盖（§4），本册只补判据。

---

### L03 门禁只有名字：文档声称的闸在树里不存在

**反模式**：文档按「已入库、已在 `--all` 里跑」描述某道闸，但脚本在任何分支的提交历史里都不存在。
不是「被删」，是**从未入库 + 文档先写成已完成**——这两种的修法成本差一个量级。

**真实案例**

- 五个名字（`check-gate-facts` / `check-universal-claims` / `check-skill-manifest` /
  `check-wallclock-assertions` / `check-ps1-encoding`）在 worktree `@2101092` 全部 `Test-Path=False`；
  其中**只有 `check-wallclock-assertions.py` 连任何一棵树的工作副本都没有**，而它的基线
  `wallclock-baseline.json`（42 条）却已存在、没人读。
  出处：`gate-claim-reconciliation` §1 表 L30-36、§3 L98（「拦截它的脚本从未存在于任何一棵树」）——该文件在
  worktree `Marguerite-wt-capability-playbook` 的 `docs/audit/` 下，**未随本仓发布**。
- 直接后果：`T01` 那条 320 ms 墙钟断言
  （[plan/runner.rs:2695-2698](../../core/src/plan/runner.rs#L2695-L2698)，
  登记于 [known-defects-backlog.md:57](2026-11-09-known-defects-backlog.md#L57)）在任何一次 `--all` 里都不会被看见。
- 第五个名字 `check-ps1-encoding.py` 是**自我更正项**：它没有任何 md 提到过，属「存在但无文档声称」，
  不该算「文档撒谎」（同文件 §1.3 L58-62）。这条自证比五条清单更有价值：**先确认「声称」本身是否成立**。

**判据（三要素，缺一不算存在）**

> 脚本存在（`Test-Path` True）**+** `verify.sh` 有真实执行行（不是注释、不是 echo）**+** 基线存在且覆盖已知违规。
> 三者缺一，文档里就不能写「已接入」。

**现状更正（必须写清，否则本册自己就在撒谎）**：截至本文写作时，主树磁盘实测——
`check-wallclock-assertions.py` 18,485 B、`check-action-evidence.py` 36,749 B、`check-gate-facts.py` 10,694 B 均**已存在**；
`gate-guard-manifest.json:68-96` 已登记 wallclock / universal-claims / gate-facts / action-evidence；
`verify.sh:1708-1719` 已有 `check_wallclock_assertions()`（`:1710` fail-closed）、`verify.sh:1821-1834` 已有 `check_action_evidence()`。
→ **「只有名字」是本轮之前的事实，不是现在的状态；但「已存在」仍不等于「拦到过」**——
必须补一次 `--self-test` 红证（拿已知违规当夹具，脚本报红才算这道闸活了）。
`[已过期 2026-11-10]` 该红证已补：主树 `--self-test` **9** 条、`Marguerite-wt-wallclock` 工作区 **13** 条，
两棵树各自全 PASS + exit 0。但 T01 的两处折行断言**在主树仍未被看见**（主树判据要求 `assert!(` 与 `elapsed(` 同行）；
能看见它们的改进版只以**未跟踪文件**形式存在那棵 worktree 里，尚未进入任何分支 / 提交——
见文首「更正 1 / 更正 2」与规则四「未合并 = 不存在」。

**该改哪**

- 规则载体：R4「判据集合 = 全量调度项」补一条**三要素**定义（脚本 / 调度行 / 基线）。
- 本册 L03 的「现状更正」段落应作为范例保留：**当文档与磁盘冲突时，先更正文档，不许让读者自己猜哪边是真的。**

---

### L04 判红三成因：真回归 / 判据过严 / 判据自身有 bug

**反模式**：一看到红就修产品。三天里绝大多数红都不是产品回归。

**真实案例（本轮遇到的全是第三类：判据自身有 bug）**

| 红 | 真实成因 | 证据 |
|---|---|---|
| `check-hardcoded-values.py` exit 2「11 条基线失效」 | 其中 **7 条是判定规则变化**（新增 `Vec::with_capacity(..+1|2)` 豁免），**3 条只在测试夹具里**，**1 条真的消失** | [gate-hardening §2 L29-45](2026-11-09-gate-hardening.md#L29-L45) |
| `check-version-sync.py --fix` 必然 exit 1 | `--fix` 后把 website 重新计入 `still`，而重写阶段明确跳过 `WEBSITE_FILES` —— **修复器自相矛盾** | [known-defects-backlog.md:51](2026-11-09-known-defects-backlog.md#L51)（G06） |
| `check-doc-cli-drift` 恒红 | 分类表未覆盖新增 docs 子目录 → Tier0 恒红；扫描范围含会话导出 md → 10 条重复 + 4 条假阳 | [known-defects-backlog.md:48](2026-11-09-known-defects-backlog.md#L48)（G03） |
| `cli_bench` 3 failed | 断言去 **stdout** 读错误信封，而契约是 **stderr** —— 测错流 | [cli-bench-test-stream-fix.md §一 L9-15、§二 L25-32](2026-11-10-cli-bench-test-stream-fix.md#L9-L32) |
| 全量并行下 `c3_cancel` 报 320 ms | 满载下调度饿死，单跑通过（控制组） → 墙钟断言本身是坏量具 | [known-defects-backlog.md:57](2026-11-09-known-defects-backlog.md#L57)（T01） |

**判据（三步归因，缺一步不许定性）**

1. **对照组**：同一命令在「改动前快照 / 单线程 / 干净环境」各跑一次，读数差异是否落在代码差异上？
2. **量具自检**：这道闸有没有 `--self-test`？`--self-test` 拿已知违规跑会不会红？（`gate-credibility-audit`）
3. **归属三分类**：真回归 / 判据过严 / 判据自身 bug。写成一句话，且必须能指出**哪一行判据**导致了这一分类。

**该改哪**

- 规则载体：R11（根因分层）补「判红三成因」枚举；R1 补「红 ≠ 产品坏」。
- 门禁侧：每道 `check-*` 必须有 `--self-test` 且自检里至少一条**已知违规夹具**（会红的）。
- 本册要求：以后任何「修红」的交付卡，必须写明三分类与对照组读数。

---

### L05 台账靠「构建前探针 + 写死值」拼

**反模式**：台账（manifest / ledger / 计数）里的字段不是从成品读出来的，而是打包前探一次、或由调用方传参、
或干脆写死常量。于是台账能与实际出货字节矛盾。

**真实案例（正反两例都在同一个文件里）**

- **反例（历史形态）**：`build-manifest.json` 的 `gate` 段由调用方用 `-GateLog` / `-GateExitCode` **外部传入**
  （[package_channel.ps1:71-75](../../scripts/package_channel.ps1#L71-L75)、`:387-389`）；
  `-LedgerOnly` 时「Build facts 从既有 manifest **verbatim 复制**」（`:84-88`）——这两条本身不是错，
  但如果**没人做对账**，台账就会与磁盘脱钩。
- **正例（已修正的形态）**：`Write-PackageLedger` 的注释把正确做法写死了——
  「Everything that describes an artifact is **measured on disk** here, so the ledger can never disagree with the shipped bytes」，
  并明确 `installers.msi / installers.nsis` **derived from the shipped file names, not from a pre-build probe**
  （[package_channel.ps1:128-137](../../scripts/package_channel.ps1#L128-L137)）。
- **对账缺口仍在**：`-GateExitCode` 与 stamp 的一致性**已有一道**（`:370-374`：stamp 绿但 exit code ≠ 0 → 判红），
  但「stamp 本身是不是本次构建的」仍靠写进 manifest 的 `measuredAt`，没有签名/时间窗校验。

**判据**

- 台账每个字段必须能回答「**这个数字是从哪个磁盘对象上量的**」，答不出就不许进 manifest。
- 反向断言：篡改一个成品文件（改大小/删签名），台账**必须**随之变化；不变就是台账在撒谎。
- `-LedgerOnly`（只重算不重编）必须有「产物集合与 manifest 集合相等」的断言。

**该改哪**

- 代码：`scripts/package_channel.ps1` 的 `gate` 段补「stamp 时间窗 + 产物集合相等」两项；属**新增、可独立落**（见分层清单 C-4）。
- 规则载体：R6（静默失败可见）扩一条「台账字段必须可溯源到磁盘对象」。

---

### L06 版本单一真源是 `core/Cargo.toml`，15 处镜像

**反模式**：只改 `tauri.conf.json` 与 `gui/src-tauri/Cargo.toml`，以为版本就变了；
实际出包版本读的是 `core/Cargo.toml`，两处镜像改了等于没改。

**真实案例**

- 出包侧硬证据：`$coreToml = … core\Cargo.toml` → 正则取 `version` → **`canonical`**
  （[package_channel.ps1:394-403](../../scripts/package_channel.ps1#L394-L403)）。
  所以只改两处镜像 → 出包版本仍是旧的。
- 镜像清单（可复算）：`check-version-sync.py` 的真源声明在
  [L2-15](../../scripts/check-version-sync.py#L2-L15)（`CANON = "core/Cargo.toml"` 在 `:42`）；
  校验位点合计 **15** 处 = `TARGETS` 7（`:47-56`）+ `NPM_LOCKFILES` 2（`:63-66`）+ `README_CLAIMS` 4（`:71-76`）+ `WEBSITE_FILES` 2（`:82`）。
- `--fix` 只覆盖其中 **13** 处（不含两个 website 文件，`：288-290` 明确「participate in drift detection but are not rewritten」），
  这正是 G06 里「其余 13 处已被 `--fix` 改对、website 的展示位由人工带齐」的数字来源
  （[known-defects-backlog.md:51](2026-11-09-known-defects-backlog.md#L51)）。
- 另有一处**门禁不覆盖**的版本残留：`website/index.en.html:181,190` 正文仍写 `0.2.23`，
  不在 `data-ver` 口径内所以不会拦（[known-defects-backlog.md:63](2026-11-09-known-defects-backlog.md#L63)，P01）。

**判据**

- 判据一：`git grep -n '0\.2\.24'` 命中的文件集合 ⊆ `check-version-sync.py` 的 15 个位点集合。
- 判据二：改版本后 `python scripts/check-version-sync.py --print` 的对照表 15 行全一致。
- 判据三（出包口径）：`build-manifest.json` 的 `version` 与 `core/Cargo.toml` 相等——**这条才算「出包版本对了」**。

**该改哪**

- 代码：给 `check-version-sync.py` 的 `--fix` 补 website 重写或明确「待手改」清单（G06 二选一），**新增、可独立落**（分层清单 C-5）。
- 规则载体：R15（版本号单一真源）补「15 个位点 + 13 可自动 / 2 需手改」这张表。

---

### L07 断言强度：`toBeTruthy()` 掩盖真值

**反模式**：`expect(el.querySelector(...)).toBeTruthy()` 吞掉「存在但内容错」；
修法不是调基线，是把弱断言换成**真值断言**。

**真实案例**：[ReviewReportView.test.ts:227-235](../../webui/src/views/ReviewReportView.test.ts#L227-L235)——
`:233` 断言 `[role="alert"]` truthy、`:235` 断言 `[data-testid="review-gateway"]` truthy。
两条在「弹了个空 alert」或「弹了错误的 alert」时**都会绿**。**同一测试块**内 `:234` 已经是正确的真值形态
（`expect(el.textContent).toContain('Gateway not connected')`）——说明作者知道怎么写，只是 `:233`/`:235` 两处漏了强度。

**判据**

- 每个 `toBeTruthy()` 旁边必须能回答「它到底该等于什么」；能回答就换成 `toBe/toContain/toHaveAttribute`。
- 门禁侧：`scripts/check-assertion-strength.mjs`（31,537 B，已存在）应有「新增弱断言」判红，
  且**不许**靠调 `webui-absence-assertions-baseline.json` 过关。
- 反向断言：把被测真值改错（如把文案改成别的），真值断言必须红；`toBeTruthy()` 不会红——这就是判据的判别力测试。

**该改哪**

- 代码：该文件 `:233`/`:235` 换真值断言；属**新增、可独立落**（分层清单 W-3），但要避开 4 条前端已知红。
- 规则载体：R13（禁止为过测改测试）补「弱断言 → 真值断言」的具体替换表，而不是只写「不许改测试」。

---

### L08 越权：客户端声明的 `agentId` 不是服务端主体

**反模式**：归属校验比对的是**调用方参数里声称的** `agentId`，服务端没有从会话主体派生 bot 身份。
于是「不同 `agentId` 被拒」的测试绿了，但**伪造 `agentId` 仍可越权**。

**真实案例**：[known-defects-backlog.md:38](2026-11-09-known-defects-backlog.md#L38)（D17）——
`cron.update` / `cron.remove` 的归属校验口径与既有 `cron.run` / `cron_set_enabled` 一致；
2026-11-10 合并的 `fix/rpc-honesty` 只是把同一口径补齐到这两条新方法。
两条测试 `cron_update_refuses_a_reminder_owned_by_another_bot` /
`cron_remove_refuses_a_reminder_owned_by_another_bot` **只证明「不同 agentId 被拒」**，
不证明「agentId 不可伪造」。

**判据**

- 安全类测试的判别力判据：**同一主体的两种写法必须同时成立**——
  「合法主体 → 允许」且「伪造声明 → 拒绝」。只测后者不测前者，等于没测主体。
- 静态判据：服务端每个归属校验点，其比较对象必须来自**鉴权层派生的 session principal**，
  不能来自 `params.get("agentId")`。可用 grep 落成门禁：
  `归属校验函数体内出现 params.get("agentId") 且未出现 principal/session_owner → 判红`。

**该改哪**

- 代码：鉴权层派生 bot 身份并注入请求上下文；`cron.*` 四条改为读 principal。
  属**新增、可独立落**，但**依赖鉴权层**（分层清单 C-2，代价最高的一条）。
- 规则载体：R16（密钥与本机路径不入库）同族补一条「主体不可由客户端声明」。

---

### L09 「靠人记得」的开关必须改成脚本强制

**反模式**：某项约束写在文档里、靠发布者记得执行。人一忙就漏，且漏了没人知道。

**真实案例（这条已经修好，是正例）**：内测渠道必须跳过 MSI——
WiX 拒绝 prerelease 版本标识符（`0.2.24-beta.N`）。现状是**脚本强制**，不是文档提醒：

- `[switch]$NoMsi` 的注释写明「**Forced on for the internal channel**」（[package_channel.ps1:77-82](../../scripts/package_channel.ps1#L77-L82)）；
- `if ($Channel -eq 'internal') { … }` 分支显式
  `Write-Step "internal channel forces -NoMsi: WiX rejects pre-release version identifiers."`
  （[package_channel.ps1:422-425](../../scripts/package_channel.ps1#L422-L425)）；
- 同族还有一条更强的 fail-closed：内测渠道**禁止**发到公网仓
  （`:531-532`「internal channel must not publish to the public repository」）。

**判据**

- 任何「必须在某个场景下做/不做 X」的约束，判据是：**去掉人的注意力，它还会发生吗？**
  会 → 脚本强制 / 分支 fail-closed；不会 → 还只是文档。
- 可复算检查：把该分支改成 `if ($false)`，对应行为必须出错（红/缺产物），否则这条约束没被执行过。

**该改哪**

- 规则载体：R9（并发隔离）之后补一条「靠人记得 ⇒ 脚本强制」，并把 MSI 这一例写成正例模板。
- 清查：把 15 处「人工同步」类约束（website 版本展示位、README 徽章、发布说明）逐个判定归属，
  能在脚本里断言的不要留在 checklist 里。

---

### L10 退出码必须直取，管道或 `--all` 报的绿不算绿

**反模式**：`cmd | tail -30` 报的是 `tail` 的退出码；`--all` 的绿是**聚合**结论，
不指向任何单项证据；`[SKIP]` 混进 PASS 计数等于静默变绿。

**真实案例**

- 本仓已固化：[AGENTS.md:131-134](../../AGENTS.md#L131-L134)——
  「`cargo clippy … | tail -30` 后显示 exit code 0，而 clippy 实际在
  `core/src/tools/computer_use.rs:1533` 因 `unnecessary_cast` 失败」。
- 口径五条写在 `capability-playbook` §0.3 L24-28（worktree `Marguerite-wt-capability-playbook` 的 `docs/audit/`，未随本仓发布）：
  退出码直取 / 读数可复算 / 日志不随仓库发布 / `[SKIP]` 不算通过 / 只改必要处。
- `package_channel.ps1:312-313` 把同一教训写进了打包侧：
  「an exit code alone does not say which mode ran (**a `--fast` 0 looks identical to an `--all` 0**)」。

**判据**

- 命令形态固定：`<cmd> > logs/<name>.log 2>&1; echo <NAME>_EXIT=$?`（Bash）或
  `$LASTEXITCODE`（PowerShell）；报告引用的是这个数，不是尾部输出。
- 完成声明必须同时给：**档位 + 条目数 + 每条 `[PASS]` + exit 0 + `SKIPPED` 为空**。
- 禁止：`| tail`、`| grep`、`--fast` 冒充 `--all`、`--governance` 冒充全量（`AGENTS.md` §8 已写死）。

**该改哪**

- 规则载体：R1 已有**部分覆盖**（「完成声明必须给档位」）；缺的是「档位 → 可支撑的结论强度」对照表（`--fast` 只能支撑「提交前快检通过」，不能支撑「全量通过」）。
- 本册要求：任何交付卡里的每条读数都必须带命令、档位、退出码三元组。

---

### L11 体积/性能判断必须实测：三个旧判断全被推翻

**反模式**：用「常识」估算体积与耗时（「没 strip 所以大」「重复打包所以翻倍」「安装器占几十 MB」），
三个都被成品实测推翻。

**真实案例**（对象：`Marguerite 0.2.23` 双渠道 Windows 安装包，**直接对成品取字节，未重新打包**）

| 旧判断 | 实测 | 出处 |
|---|---|---|
| 「本体 101.7 MB 是没 `strip`」 | `strip` **省 0 B**（`rust-objcopy --strip-all` 前后同为 101,722,624 B；MSVC 链接器本就丢 COFF 符号表，包内 `.pdb` 命中 0） | `installer-size` §3.2 L136-137、§4 A3 L240（worktree `Marguerite-wt-size-attr`，未随本仓发布） |
| 「两份 `webui/dist` 重复 → 安装包多 39.9 MB」 | 两份**紧邻**，LZMA 对消，第二份**只值 5,661 B**；白占的是**安装后磁盘 39.9 MB**，不是安装包 | 同文件 §1.6 L28、§3.7 L212-220（含「相隔 209 MB」对照实验：第二份 +30,727,599 B） |
| 「安装器容器本身占几十 MB」 | NSIS 容器外开销 **52,740 B** ≈ `Embedded Stub Size 52,736` + 4 B，可忽略 | 同文件 §2 L48、§3.8 L224 |

- 最大单一成因是 **WebView2 离线安装器 214,990,032 B（占 50.4%）**，且它自身已压缩，
  「再压一次反而大 1.31%」（§1.1 L23、§3.1 L105-106）。
- **不砍能力能动的是 ~2.78 MB**；要压到 150 MB 量级只能动 WebView2 安装策略（−213.3 MB）——
  而这是**用「离线可装」换体积**，不是免费优化（§3.1 L118）。
- 测量纪律自带边界：`lto`/`opt-level=z`/`panic=abort` 的真实收益**未实测**，只给「估算 5–13 MB」
  并写明依据（§3.2 L138、§6 L277）——**估算必须标估算**。

**判据**

- 体积类结论必须给「对象路径 + 字节数 + 测量工具与版本 + 测量时刻」四元组；
  估算项必须与实测项**分表**，且写「需要什么才能测」。
- 性能类结论必须有容差与对照组（同机、同参数、两次读数），禁止「感觉快了」。
- 反向断言：拿一个已知「看起来该省」的项去实测，若结果与常识相反，常识错——本表三项都是这么翻的。

**该改哪**

- 规则载体：R14（文档数字对账）补「估算/实测必须分表」。
- 代码：`[profile.release]` 补 `lto`/`codegen-units`/`opt-level` 属**新增、需重编核准**（分层清单 C-6，标注「估算未实测」）。
- **明确不改**：`strip = true`（0 收益）、去重 dist（安装包只省 5,661 B）、裁 `tcl/tkinter`（会打断目录选择器，
  §3.4 L174）。

---

### L12 语义歧义：「等等」是列举省略还是等待

**反模式**：把「等等」一律当「列举未穷尽」（etc.），在「你等等」这种**等待**语义上会凭空发明需求；
反之把它一律当修辞（wait），会把真的遗漏需求吞掉。

**真实案例**

- 现有规则只覆盖 etc. 一侧：[senior-dev-engineer.md:19-21](../../core/src/agent/personas/senior-dev-engineer.md#L19-L21)——
  「A6『等等』定律：…『等等/还有/顺便/另外/并且』之后**一律按「存在未列出需求」处理**…**绝不把『等等』当修辞**」。
  该文书 `:165` 处有同族条款（按摘要记录，**行号未逐字复核**，见 §3）。
- **wait 一侧没有任何载体**：`wait` / 等待 / 稍候 相关判定在 `core/src` 的提示词与意图规则里未检出对应条款
  （本轮 grep 未命中，标「未核实」而不是「不存在」）。
- 歧义消解判据（用户给的，落成本体规则时应逐条给出）：

| 语境 | 判为 | 依据 |
|---|---|---|
| 跟在列举之后（`A、B、C 等等`） | etc. | 前面有 ≥2 个同类项 |
| 句末（`…配置文件等等。`） | etc. | 无后续动作 |
| 带「、如 / 以及」并列 | etc. | 并列标记在场 |
| **单独成句**（`等等。`） | wait | 无列举对象 |
| **前面是「你 / 先」**（`你先等等`） | wait | 祈使 + 等待动词位 |
| **带宾语**（`等等我`） | wait | 及物用法 |

- 补全纪律：用户没说完时的补全必须**标明是推断**、**可一句话撤销**、**绝不当作原话**——
  这与仓库里已有的「推测补充（待确认）」台账格式一致（同文件 `:21`）。

**判据**

- 本体侧：歧义消解必须是**可判定的规则表**（上面 6 行），不是形容词。
- 输出侧：凡是补全出来的需求，必须与用户原话**分开呈现**，并且用户一句「不是这个」就能整段撤销。
- 反向断言：构造 6 条语料（3 etc. + 3 wait），规则表必须 6/6 判对；错一条即规则表不完备。

**该改哪**

- 智能体层：把 6 行表落进 `docs/agents/` 的语义规则分册，并由 `senior-dev-engineer.md` 的 A6 条款指向它
  （现状 A6 只覆盖 etc.，属**单向规则**）。
- 属**新增、可独立落**（分层清单 A-4），与代码线无冲突（改的是 md 载体 + 一份语料）。

---

## 2. 自挖条目（本轮新发现，六条）

### L13 词法器把生命周期当字符串：命中数正常，覆盖面少 19.41%

**反模式**：门禁「绿」，但扫描面被自己的词法器吞掉一大块。绿的分子分母都错，且**看起来完全正常**。

**真实案例**：`check-hardcoded-values.py` 的 `lex()` 把 Rust 的 `'` 一律当字符字面量起点，
遇 `'static` / `'a` 会一路吞到下一个 `'`。

- 被伪生命周期区间吞掉 **2,700,637 字符 = 19.41%**，受影响 **262 / 665** 个 Rust 文件（[hardcoded-lexer-lifetime-fix §2 L21-27](2026-11-09-hardcoded-lexer-lifetime-fix.md#L21-L27)）。
- 最重三处：`core/src/gateway/methods.rs` 98,280 / 195,493；`core/src/gateway/server.rs` 88,143 / 152,377；
  `core/src/plan/runner.rs` 86,700 / 142,565（同表 L31-35）。
- 修复后 `hits` 1190 → 1382、`new` 0 → 175：**这是修复暴露的存量，不是新增违规**（§5 L83-86）。
- 修补方式不是「干脆不认 `'`」，而是 `rust_char_literal_end()` 前瞻判定（§3 L42-46），
  且自证用例先用**旧词法**验证会 FAIL（§3 L51-52）——**自证有判别力**。

**判据**

- 扫描器必须报「扫了多少」而不只报「命中多少」：覆盖率基线
  （`scripts/hardcoded-coverage-baseline.json`，四项指标，floor 99%，§4 L60-66）。
- 覆盖量必须量 `code` 视图，不能量 `visible`——「量 `visible` 看不出这个 bug」（§4 L68-69）。
- 退化判据：故意把词法改回旧版，覆盖护栏**必须**红（§4 L77-79 的反向自证）。

**该改哪**

- 已修（词法 + 覆盖基线 + 7 条裸字符串自证）。**剩余缺口**：TS/JS 正则里的 `'` 仍未处理，
  且**不得**写成「已覆盖」（§6 L109-118）。
- 规则载体：R14 补「扫描器必须报覆盖量，不只报命中量」。

#### 补测（2026-11-10）：80% 这个读数已过期，残余盲区换成另外四类

**先纠正口径**：19.41% 是**词法 bug 造成的丢失**，2026-11-09 已修。本轮实测门禁自身报
`SCANNED=1631` / `COVERAGE files=1631 chars=13,965,905 rust_files=671 rust_chars=6,748,244 floor=99%`。
所以「只有约 80% 覆盖」**今天不再成立** `[已过期]`；现在看不见的是**作用域之外**的东西，不是词法器吐掉的东西。
自查：`python scripts/check-hardcoded-values.py | Select-String 'SCANNED|COVERAGE|KIND|SUMMARY'`。

| 盲区类别 | 本仓实测规模 | 跳过原因（代码） | 合理性 | 最坏漏掉哪种真违规 |
|---|---|---|---|---|
| 作用域未纳入 | **1113** 个可扫描文件：`pyengine/src` 1084、`workbench/backend` 24、`gui/src-tauri/src` 4、`tui/src` 1 | `SCOPES` 只有 4 个（`scripts/check-hardcoded-values.py:25`） | 一半合理（pyengine 是侧车、含 bundled skills 大树），一半不合理（gui 壳与 core 同仓同版本线） | gui 壳里真实端口/URL；pyengine 的外部 API 基址（见下「真违规」） |
| 后缀未纳入 | 全仓 **137** 处 `loopback:port` 在 `.ps1/.sh/.bat/.cmd`；另有 187 个 `.toml/.yaml/.json` | `SOURCE_SUFFIXES`（L26）不含 shell；`is_excluded()` 整类排除 `CONFIG_SUFFIXES`（L302） | 配置后缀**合理**（值本就该在那，且密钥另有门禁）；shell 未纳入**不合理但优先级低**——137 处里仓库自有的只有 `scripts/verify.sh:1200` 那句注释，其余全在 `_archive/`、`third_party/`、`.tmp/` | 打包/启动脚本改了端口而脚本没跟着改（今天靠人眼，无门禁） |
| 目录排除 | 1412 个 `.venv/site-packages`、683 个测试文件、34 个 `tests/` 目录 | `EXCLUDED_PARTS` / `TEST_FILE`（L31-37） | 合理（第三方代码与夹具不是产品债） | **测试里写死的生产地址/端口没有任何门禁在看**（夹具豁免是全局的） |
| 编码 / 大小 / 生成物 | 读盘 `errors="replace"`（L732）、无 size cap、`dist` 仅 2 个 | — | 合理 | 编码只影响中文文案（URL/IP/端口是 ASCII，照旧命中）；**不构成盲区** |

**扩面重跑（只测量：不改 `SCOPES`、不碰基线、脚本放仓库外）**

复现（一条命令，扩到 8 个作用域）：
`python -c "import importlib.util as u,sys;s=u.spec_from_file_location('h','scripts/check-hardcoded-values.py');m=u.module_from_spec(s);sys.modules['h']=m;s.loader.exec_module(m);m.SCOPES=('core/src','webui/src','server','website','tui/src','pyengine/src','workbench/backend','gui/src-tauri/src');print('FILES',len(m.source_files()))"`

| 作用域 | 可扫描文件 | 命中 | 命中构成 |
|---|---|---|---|
| 基线（4 作用域） | 1631 | 1572 | 与门禁 `SUMMARY hits=` 一致 |
| `tui/src` | +1 | 0 | — |
| `pyengine/src` | +1084 | +1582 | magic 1289 / url 138 / port 66 / domain 46 / ip 43 |
| `workbench/backend` | +24 | +22 | magic 21 / ip 1 |
| `gui/src-tauri/src` | +4 | +35 | url 9 / ip 13 / magic 12 / port 1 |
| **合计** | **2744（+1113）** | **3211（+1639）** | — |

**新增命中逐条判定（只有第 1 条是缺陷，其余是合法默认值）**

| # | 位置 | 覆盖链路（实测） | 判定 |
|---|---|---|---|
| 1 | [dingtalk.py:330](../../pyengine/src/opensquilla/channels/dingtalk.py#L330) `sock.connect(("8.8.8.8", 80))` | **无**：行为写死，没有配置项 | **真缺陷**（把本机探测发给第三方 DNS，离线/纯内网必失败）。**本轮已修**：改为只读本机主机名解析，跳过回环/链路本地，读不到就回 `"unknown"`，不再拿 `127.0.0.1` 冒充 |
| 2 | [model_catalog_refresh.py:689](../../pyengine/src/opensquilla/gateway/model_catalog_refresh.py#L689) `:700` | 有：`request.base_url` 优先，默认值只在无请求时兜底 | 合法默认值 |
| 3 | [embedding.py:98](../../pyengine/src/opensquilla/memory/embedding.py#L98)、[embedding_resolver.py:126](../../pyengine/src/opensquilla/memory/embedding_resolver.py#L126) `:211` | 有：`memory.embed.remote.base_url` → `embed.base_url` → 默认 | 合法默认值 |
| 4 | [pricing.py:40](../../pyengine/src/opensquilla/engine/pricing.py#L40) | 有：构造参数，但**全仓无生产调用点**（只有 `tests/test_engine/test_pricing.py:39` 用默认值） | 合法默认值（顺带是死代码候选） |
| 5 | [audio_transcription.py:30](../../pyengine/src/opensquilla/gateway/audio_transcription.py#L30) | 有：`config.audio.providers.elevenlabs.base_url`（`getattr` 第三参仅在字段缺失时生效） | 合法默认值 |
| 6 | `ark.cn-beijing.volces.com` / `ark.ap-southeast.bytepluses.com`（各 3 处，`provider/registry.py`） | 有：provider profile 的 `base_url`；seedance 技能另有 `--base-url`，且用 `_require_same_api_origin` 限同源 | 合法默认值 |

> 判据：**「能被配置覆盖的默认值」不是债**——把它改掉只会让默认安装少一个能用的基址。
> 真正的债只有「无覆盖入口 + 有外部副作用」这一种形态（第 1 条），其余记「合法默认值」结案。
>
> 修复证据（第 1 条）：`test_dingtalk_auth_validation.py` 新增两条回归（断言不创建 socket；解析失败回 `"unknown"`），
> 该文件 + `test_dingtalk_reply_routing.py` 共 **17 passed**（原 15）。
> 「以前为什么没拦住」：扫描器 `SCOPES` 不含 `pyengine/src`，这条**从来没有门禁在看**；
> 即使纳面，它也会作为一条 `ip` 命中进基线，而不是被当成「行为依赖外部主机」的缺陷。

**误报增量（必须一起报，不许只报覆盖率）**

- `magic` 随机抽 20 条（种子 7）：**7 条误报（35%）** —— `maximum - 1`、`min(max(limit,1),…)`、
  `duration_ms / 1000`、`2 ** attempt`、`0x00000040` 位掩码、`terminalWidth ?? 80`。
  其余 13 条是「函数签名默认值」（`timeout_seconds: float = 120.0`），**是真命中**（core 同款值也在基线里）。
- `url` 2 条误报：`f"http://p-{token}.localhost:{port}"` 被截成 `http://p-`。
- `ip` 57 条里 50 条是回环地址（消息文案 / CLI `help=` 串 / `host == "0.0.0.0"` 分支比较）；
  1 条是**安全白名单**（[network_guard.py:44](../../pyengine/src/opensquilla/sandbox/network_guard.py#L44)
  的 `169.254.169.254` 元数据地址集）——把这条「配置化」反而是安全缺陷。
- 外推：1639 条里约三成（500～600）是误报。**结论：不得为了覆盖率把它们塞进基线**，
  一次性全量纳管等于给门禁加 1600 条永不收敛的新债。

**本节结论（三句话，别只读「+1639」）**

- `+1113` 个文件 / `+1639` 条命中，**不是 1639 个缺陷**：`magic` 抽样误报率 **35%**（20 抽 7 误），
  另有 50/57 条 `ip` 是回环文案、2 条 `url` 是截断假阳；按同口径外推，真违规只是这堆里的少数。
- 真违规已经逐条列在上面（6 组，逐条判过覆盖链路）：**只有 `dingtalk.py:330` 是真缺陷且已修**，
  其余 5 组都能被配置覆盖，按「合法默认值」结案。
- 扩面的价值在**让盲区可数**，不在提高那个 99% 的读数；把误报塞进基线 = 把尺子弄钝，
  所以本轮**只测量、不改 `SCOPES`、不碰基线**。

**建议（不在本轮落地，需单独立项）**

1. 先纳 `gui/src-tauri/src`（4 文件 / 35 命中）：13 条 `ip`（`127.0.0.1`，多在中文提示串与手写 HTTP 请求行）、
   9 条 `url`（6 处 `localhost:{DEFAULT_PORT}/control/...` 模板 + 2 条 GitHub issues + 1 条中文提示）、
   12 条 `magic`、1 条 `port`。端口**已经**参数化了（`{DEFAULT_PORT}`），重复的只是主机名字面量 →
   抽一个 `const LOOPBACK: &str = "127.0.0.1";` 复用即可，预计从 35 降到个位数。
2. `pyengine/src` 单独立项：1084 文件里含 bundled skills 大树，须先定「哪些目录算产品代码」，
   否则扩的是噪声不是控制面。
3. 补一类**测试里的生产地址**规则（当前完全无人看管）：只拦「测试文件的字符串里出现非回环主机名」，
   不拦夹具数值。

---

### L14 量具坏伪装成产品坏：断言读错流

**反模式**：测试红，第一反应改产品。实际是**读数方向错**。

**真实案例**：`cargo test -p marguerite-core --test cli_bench` 报 3 failed，
失败点是「stdout 必须是合法 JSON」的 panic。真相：契约规定**错误信封走 stderr**
（`docs/cli-reference.md:380/384`、`core/src/cli/output.rs:86`），产品行为正确，测试去 stdout 读。
修法是改用 `stderr_json()`，并**加严**（新增 `assert!(out.stdout.is_empty())`，双写脏流现在会红）。
出处：[cli-bench-test-stream-fix §一 L9-23、§三 L34-38](2026-11-10-cli-bench-test-stream-fix.md#L9-L38)。

**判据**

- 修测试必须回答四问：改了哪条 / 原断言 / 新断言 / **是修量具还是改语义**（同文件 §五 L46-49）。
- 判别力：修完断言强度只增不减——「数一条没删 + 新增至少一条更严的」（§三三条自证）。
- 禁止形态：`stdout_json()` 解析失败就 `unwrap_or_default()`；read 不到就跳过。

**该改哪**

- 已修（13 passed）。规则载体：R13 补「修测试四问 + 强度只增」。

---

### L15 松绑定依赖让「全绿」不可复现

**反模式**：`server/tests` 76 passed 用的是某个本地 venv 的偶然组合，仓库里**没有任何依赖声明**。
换机器就崩，且崩得像产品 bug。

**真实案例**：`pyengine/.venv`（3.12.13 + fastapi 0.159.1 + starlette 1.9.0）76 passed；
系统默认（3.14 + fastapi 0.115.0 + starlette 1.6.0）收集期 `TypeError: Router.__init__() got an unexpected keyword argument 'on_startup'`。
根因：**fastapi 与 starlette 必须成对钉死**，只钉一个仍会炸；而 `workbench/.../requirements.txt`
用的是 `fastapi>=0.110` 松绑定，正是事故成因。
出处：[gate-hardening §7.1 L88-100](2026-11-09-gate-hardening.md#L88-L100)。
处置：新建 `server/requirements.txt`，全部 `==` 精确钉版，并把「两者必须成对升级」写在文件头注释里（§7.2 L102-110）。

**判据**

- 「可复现」判据：干净环境按锁文件装依赖后复跑，读数与开发机一致；缺锁文件即视为不可复现。
- 门禁侧：模块缺失走 `[SKIP]`，**`[SKIP]` 不算通过**（§7.3 第 2 步）。
- 反向断言：只删 starlette 一行钉版，安装应解析出不同版本，测试应红。

**该改哪**

- 已落 `server/requirements.txt`；`--server` 层接入 `--all` 因**并发会话抢 `verify.sh` 计数**而暂缓
  （§7.3 L121-123 明确写出暂缓理由）。属**已被在跑的线覆盖**（§4）。
- `pyengine` 侧此前全是 `>=` 且**没有 lock** → 见下「本轮落地」。
- 规则载体：R9（并发隔离）补一条「依赖必须精确钉版，`>=` 不算锁」。

#### 本轮落地（2026-11-10，已取证）

**改了什么**

1. 新增 [`pyengine/requirements.lock`](../../pyengine/requirements.lock)：112 个包**全部 `==`**，
   由实测 venv `pip freeze` 生成。剔除 `-e git+https://…#egg=opensquilla` 一行——那是本仓自身的可编辑安装，
   写进锁文件等于把外部 URL 与某个 commit 固化进仓库；测试不依赖它（`pyproject.toml` 里 `pythonpath = ["src"]`）。
2. [`pyengine/pyproject.toml`](../../pyengine/pyproject.toml) 把 9 条高风险约束
   从「只有下界」收窄为 `>=<实测通过版本>,<<下一个大版本>`：

| 包 | 改前 | 改后 | 钉的依据 |
|---|---|---|---|
| starlette | `>=0.40` | `>=1.9,<2` | 实测 1.9.0 跑过 unit+gateway；0.x 从未实测，不能当下界 |
| uvicorn[standard] | `>=0.30` | `>=0.54,<1` | 实测 0.54.0 |
| pydantic / pydantic-settings | `>=2.0` / `>=2.0` | `>=2.14,<3` / `>=2.16,<3` | 实测 2.14.1 / 2.16.1；v3 会改校验语义 |
| sqlalchemy | `>=2.0` | `>=2.1,<3` | 实测 2.1.6 |
| sqlmodel | `>=0.0.20` | `>=0.0.48,<0.1` | 实测 0.0.48 |
| anyio | `>=4.0` | `>=4.15,<5` | 实测 4.15.1 |
| httpx | `>=0.27` | `>=0.28,<1` | 实测 0.28.1（0.x 的 API 变更频繁） |
| python-multipart | `>=0.0.20` | `>=0.0.20,<1` | 只补上界（0.0.20 本身是 CVE 修复版） |

**判据与证据（逐条对）**

> 先读一条边界，别把它当附录：**这份锁只在 CPython 3.12 上有意义**（本机默认解释器 3.14 装同一份锁会缺轮子）。
> 判据是「可复现」，不是「版本新」；换解释器大版本就要重新取证。

| 判据 | 做法 | 实测结果 |
|---|---|---|
| 同一份声明装两次，版本一致 | ① 现有 venv 的 `pip freeze`；② 用 `cpython-3.12.13` 新建空 venv 装 `requirements.lock` | 两边都是 **112 个包**，`installed == lock` **完全相等**（`EQUAL True`，双向差集为空） |
| 跑出来的测试数一致 | 同一套 marker 过滤，两个环境各跑一次 `tests/unit` | 现有 env：**884 passed / 7 skipped / 16 deselected**；干净 env：**884 passed / 7 skipped / 16 deselected**（逐项相同） |
| 区间确实包含实测版本 | 用 `packaging` 的 `Requirement(...).specifier` 逐条校验 | 9 条全部 `OK`（`ALL_SATISFIED=True`） |
| 解析可重复 | `pip install --dry-run --ignore-installed --report` 跑两次 | 两次都是 112 个包、集合相等 |
| 没把功能跑坏 | `tests/test_gateway` 全量（含一次复跑） | **2969 passed / 11 skipped**，exit 0（7m37s；复跑同为 2969 passed） |

**已知边界（不写这几点就成了全称断言）**

- 锁文件**只在 CPython 3.12 上有意义**：本机系统默认解释器是 3.14，用它装同一份锁会因缺轮子失败。
  「装两次一致」的前提是**同一个解释器大版本**，已写进 lock 文件头注释。
- `workbench/`（独立版本线）与 `server/`（已钉但无 lock）**不在本次范围**。
- 收窄的是**可达区间**，不是「这些版本之外一定不能用」：上界取下一个大版本是**保守假设**而非实测结论，
  要放宽必须先跑同一套测试拿证据。
- 自查：`Get-Content pyengine/requirements.lock | Measure-Object -Line`（应 112 + 注释行）；
  `python -c "import io;print(sum(1 for l in io.open('pyengine/requirements.lock',encoding='utf-8') if l.strip() and not l.startswith('#')))"` → 112。

---

### L16 同一方法两个版本双态：「已修」必须绑定指纹

**反模式**：说「`cron.run` 已修」。事实是 **HEAD 版确认假成功，工作区版已改**——
两个版本同时存在，说「已修」而不说「哪个版本、哪次改动」等于没说。

**真实案例**：HEAD（`2101092`）的 `cron.run`（`git show HEAD:core/src/gateway/methods.rs:2842-2872`）
忽略入参 `id`、不触发任何东西、`triggered` 是「此刻已到期」的列表，无到期项也回 `ok:true`。
工作区 16:42 已被另一线改写为 `publish_delivery(...)` 真投递（`methods.rs:2984` 起，
`runner.rs:105/114` 用 `append_message_with_client_id` 的返回值算 `persisted`）。
出处：[rpc sweep §8.2 L627-667](2026-11-10-rpc-write-path-readback-sweep.md#L627-L667)。

**判据**

- 「已修」必须带三元组：**基线 commit / 工作区指纹 / 证明命令的读数**。缺一算未修。
- 采集期并发改写必须显式声明：「本报告行号取 16:42 实时读取」（同文件 L6-8）。
- 同一方法两版本**不重复计数**，但也不许把工作区版算进「已修」（§8.2 L667 末句）。

**该改哪**

- 规则载体：R1 补「完成声明必须带 commit 或工作区指纹」。
- 工具侧：交付卡模板加 `base_commit` / `worktree_fingerprint` 两字段（分层清单 C-7）。

---

### L17 并发施工下的归属误判：243 个脏文件、12 个交叉文件

**反模式**：`git status` 一堆改动，凭印象分组提交；同一文件里两条线各改一段，被当成一条线。

**真实案例**：worktree `Marguerite-wt-silent` 实测 **243** 个脏文件 = 已跟踪 233 + 未跟踪 10，
切成 9 组，**真正会出事的是 12 个「同一文件两条线各改一段」的文件**（`commit-plan-2026-11-10` §0 L8-11，worktree `Marguerite-wt-silent` 的 `artifacts/`，未随本仓发布）。
其中两条线是：①「静默失败清账」（188 + 4）②「前端断言/固定等待门禁 + 首屏 30 s」（12 + 4）。
另有 3 条必须同批才绿的小线（i18n / core 响应字段 / 断点真源）。

**判据**

- 归属判据必须是**逐文件 `git diff -U0` 新增行**，不是文件名或目录（同文件 §2 每组的「判定依据」行）。
- 交叉文件必须单列成表，并在提交说明里写清「本提交只含 A 线那几段」。
- 禁止 `git add -A`；`artifacts/` 整目录被 `.gitignore:127` 忽略，`git add -A` 也带不进去。

**该改哪**

- 规则载体：R17（提交纪律）补「交叉文件必须单列」；R9（并发隔离）补「同一文件多线改动 → 独立 worktree」。
- 已有一份可复用的分组方法（commit-plan 九组模板），下次直接套。

---

### L18 门禁自身有 bug：修复器自相矛盾 / 假阳恒红

**反模式**：把门禁当法官，不先审门禁。

**真实案例**（三条，全部登记在 G 系列）

- `check-version-sync.py --fix` **自相矛盾**：`--fix` 后把 website 重新计入 `still`，而重写阶段明确跳过
  `WEBSITE_FILES` → 只要 website 漂移，`--fix` **必然** exit 1（`scripts/check-version-sync.py:288-296`，
  [known-defects-backlog.md:51](2026-11-09-known-defects-backlog.md#L51)）。
  `[已过期 2026-11-10]` 已修：website 移入 `MANUAL` 单列（打印但不阻塞 `--fix` 的 exit 0），普通模式仍 exit 1；
  对照证据见文首「时效声明 · 更正 3」。
- `check-doc-cli-drift` **恒红/假阳**：分类表未覆盖新增 docs 子目录 → Tier0 恒红；扫描范围含会话导出 md
  → 10 条重复 + 4 条假阳（[known-defects-backlog.md:48](2026-11-09-known-defects-backlog.md#L48)）。
- **6 个较新门禁脚本未接入 `verify.sh`**、`check-commit-consistency.py` **零接线**
  （[known-defects-backlog.md:46-47](2026-11-09-known-defects-backlog.md#L46-L47)，G01/G02）。

**判据**

- 门禁必须先证「会红」：`--self-test` 里至少一条**已知违规夹具**，且该夹具在旧实现下必红。
- 门禁必须能报「扫描了多少」——只报「0 问题」而不报分母的，**在本仓门禁语境下**判为不可信（同 L13；不覆盖外部工具输出与人工复核）。
- 「修复器」类脚本必须自己跑一遍修复再验证幂等：`--fix` 后 `--print` 应全一致，不一致就是自相矛盾。

**该改哪**

- 代码：G06 二选一（给 website 加重写 / `--fix` 后单列「待手改」）；G03 修分类表与扫描范围。
  两条都**新增、可独立落**（分层清单 C-8 / C-9），但**会碰 `check-*` 文件**，需避开正在改门禁的线。
- 规则载体：R4 补三要素（同 L03）+「门禁必须先证会红」。

---

## 3. 未核实清单（读不到 / 对不上，一律不编）

| # | 声称 | 状态 | 说明 |
|---|---|---|---|
| U1 | `capability-playbook.md` / `gate-claim-reconciliation.md` / `installer-size-attribution.md` / `commit-plan-2026-11-10.md` | **已核实（不在主树）** | 前三者在 worktree `Marguerite-wt-capability-playbook` / `Marguerite-wt-size-attr`，第四者在 `Marguerite-wt-silent`；主树 `docs/audit/` 无同名文件。本文引用这些文件时只给 worktree 名 + 章节/行号，**不给可点链接**（本机路径不入库）。 |
| U2 | 「15 处镜像」 | **已核实（可复算）** | 7 + 2 + 4 + 2 = 15，见 L06；`--fix` 覆盖 13，website 2 处不在重写范围。 |
| U3 | 「台账靠构建前探针 + 写死值」的**原始缺陷登记** | **部分未核实** | 反例形态在 `package_channel.ps1:71-88` 可见（外部传参 + verbatim 复制），正例在 `:128-137`（全字段磁盘实测）；但「曾经因此出过事故」的原始登记在 `docs/audit/` 内**未找到**。 |
| U4 | `senior-dev-engineer.md` 第 165 行同族条款 | **未逐字复核** | 本轮只逐字读了 `:12-42`；`：165` 的内容按上一轮记忆转述，**不作为本文判据的唯一依据**。 |
| U5 | 「等等」的 **wait 一侧**在提示词/本体里的载体 | **未核实（grep 未命中）** | 只确认 etc. 一侧有载体；「`core/src` 内无 wait 条款」只代表本轮 grep 未命中，不等于不存在。 |
| U6 | MSI「靠人记得」的**历史事故记录** | **未核实** | 现状是脚本强制（`package_channel.ps1:77-82/422-425`）；当初靠人记得、漏了哪次，未在 `docs/audit/` 找到原始记录。 |
| U7 | `installer-size-attribution.md` 的**复算** | **未复跑** | 本文只引用其读数（字节数/压缩比），**未重新执行** §附录 A 的 7z 命令。所有字节数采信该报告，标注「引用」而非「本轮实测」。 |
| U8 | `rpc sweep` 的 526 / 192 计数 | **未复跑** | 同上：采信报告，未重跑 §1.1/§1.2 脚本。 |
| U9 | 4 条前端已知红的具体内容 | **未核实** | 本轮按要求「不碰」，因此未逐条读取其现状；分层清单里所有前端项都标注「须避开这 4 条」。 |

---

## 4. 与正在跑的线的关系（避免重复派活）

| 在跑线 | 覆盖本文哪几条 | 处置 |
|---|---|---|
| **RPC 合支**（`fix/rpc-honesty` 等） | L01（后端 4 条）、L08（`cron.*` 归属） | **不要再派**。本文只补判据（L01 的用户感知层、L08 的主体派生） |
| **四条假成功 + 两条假失败修复** | L01 的 `models.local.*` / `desktop.stop`、L02 的 `poker.*` | **不要再派**。本文只补「成功值不可为 Null」的判据 |
| **`check-action-evidence.py`** | L01 的动作类取证 | **已存在且已接线**（`verify.sh:1821-1834`）。要派的是「补一次会红的 `--self-test` 夹具」，不是重写脚本 |
| **墙钟门禁** | L03、L04 的 T01 | **已落地**（脚本 18,485 B / manifest `:68` / `verify.sh:1708-1719`）。要派的是「确认它现在会红」，不是再建脚本 |
| **主智能体本体与蜂群** | L12（「等等」语义） | `PRIME_DIRECTIVE` / `HARD_ENGINEERING_DIRECTIVE` / `CHIEF_DIRECTIVE` 已注入 worktree `Marguerite-wt-chief` 的 `core/src/agent/runtime.rs:51-86`（未随本仓发布）；L12 的 6 行歧义表**尚未**进本体，属新增 |
| **领域专家包**（`Marguerite-wt-domain-experts`） | 分层清单 A 层的专家路由 | **不要再派**同一条 |
| **四层对标调研** | 分层清单 W 层的 IA / 间距 / 字阶 | 已有 `2026-11-10-evoflow-design-research.md` §5 的 D1–D8 决策表；**不要重做调研**，只做落点 |
| **并发施工本身** | L17 | 这是**元教训**，不是待办：本文所有代码建议都放在独立 worktree |

---

## 5. 一句话验收：这本册子什么时候算「有用」

不是「读完了」，而是**下一次同类事件被提前拦住**。可判定的三条：

1. `docs/agents/08-kickoff-contract.md` 里新增的条文，每条都有「判据 + 反例」两段；只有口号的条文不许入库。
2. 任一道新门禁/新判据落地时，必须附一次「删掉它 / 改坏它 → 变红」的实测记录（本册 L03/L13/L18 是模板）。
3. 下一次出现红时，交付卡里必须出现 L04 的三分类与对照组读数，而不是直接开始改产品。

---

## 附：本文引用的主树文件（便于点开）

- [2026-11-10-rpc-write-path-readback-sweep.md](2026-11-10-rpc-write-path-readback-sweep.md)
- [2026-11-09-known-defects-backlog.md](2026-11-09-known-defects-backlog.md)
- [2026-11-09-gate-hardening.md](2026-11-09-gate-hardening.md)
- [2026-11-09-hardcoded-lexer-lifetime-fix.md](2026-11-09-hardcoded-lexer-lifetime-fix.md)
- [2026-11-10-cli-bench-test-stream-fix.md](2026-11-10-cli-bench-test-stream-fix.md)
- [2026-11-09-cli-capability-benchmark.md](2026-11-09-cli-capability-benchmark.md)（本册未逐条引用，留作能力基线）
- [2026-11-09-ppt-capability-grading.md](2026-11-09-ppt-capability-grading.md)（同上）
- [../research/2026-11-10-evoflow-design-research.md](../research/2026-11-10-evoflow-design-research.md)
- [../agents/08-kickoff-contract.md](../agents/08-kickoff-contract.md)
- [../agents/04-gotchas.md](../agents/04-gotchas.md)
