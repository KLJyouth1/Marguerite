# Grok Bot 团队类 GitHub 项目核实与借鉴评估

- **核实时刻**：2026-11-10（Asia/Shanghai）
- **对象**：用户提供的推荐截图，共 15 项，截图仅可见 01–10；**11–15 被截断，本报告无法核实**。
- **性质**：只读调研。未修改任何源码 / 配置，未新增依赖，未 commit，未运行 `verify.sh`。
- **结论一句话**：10 个可核实项里，**5 个是真代码，2 个是半成品脚手架，3 个是提示词/文档包装**；其中「05 Foreman 的停滞判定 + 独立验收」与「09 的四角色交接纪律」是本次唯二值得落地的东西，且**都不需要照搬它们的代码**。

---

## 0. 方法与局限（先说清楚，避免把匹配当事实）

| 项 | 说明 |
|---|---|
| t.co 短链 | **未能解析**。本机 `curl` 无出网（exit 6，DNS 失败），WebFetch 抓 `t.co/*` 一律返回空。故未拿到截图里 10 条链接的原始指向。 |
| 替代核实方式 | 用项目名 + 描述特征在 GitHub Search API 反查候选仓库（`api.github.com/search/repositories`），再用 `repos/{owner}/{repo}` 取 stars / pushed_at / language / size，用 `git/trees/main?recursive=1` 统计文件构成，用 `blob/main/<path>` 读源码。 |
| 匹配置信度 | 08/09/10 描述高度唯一 → **高**；02/03/04/05/06/07 描述与仓库自述逐词对应 → **高**；**01 有歧义（中）**，见 §2.3。 |
| star 量级 | 均为 2026-11-10 当次 API 读数，非「百万级」量级估计。生态里体量最大的是 `stablyai/orca`（约 12.1 万★），**不在本清单内**。 |
| 「真伪」判据 | 统计 `.md` 文件数 vs 代码文件数（`.rs/.py/.ts/.js/.sh`），并实际读关键源文件；只统计不看代码不算核实。 |

---

## 1. 总表

| # | 项目 | 真实仓库 | 真伪 | 宣称 vs 实现 | 我们的现状 | 借鉴等级 | 最小落点 |
|---|---|---|---|---|---|---|---|
| 01 | Agent Org Chart | **`mergisi/awesome-grokbot`**（34★，2026-08-20，无 language，225 KB） | 纯 markdown：**157 个 .md，0 行调度代码** | 宣称「发一个链接给 Setup bot 就把整队建好」；实现是让宿主 bot 读 `START.md` 自己建 bot，仓库内无任何编排代码 | 已有编排卡 + 子代理树（见 §2.3），但**没有按部门分组的组织视图** | **低** | 只借「部门 Starter teams 岗位清单」当角色库文案；不借代码 |
| 02 | Grok Factory | `jaredtrichard/grok-factory`（73★，2026-10-05，无 language） | 纯提示词：**14 个 .md，0 代码**（仅一个 ci.yml） | 宣称「协调者把编程/研究分派给专业智能体」；实现是 4 份 bot 章程（Firstmate/Crewmate/Scanner/Researcher），派发靠宿主模型自觉 | 我们的派发是 Rust 状态机（`subagent.rs` / `orchestration/mod.rs`），强度不在一个量级 | **不借** | — |
| 03 | Multibot | `simo255/multiBot`（67★，2026-09-02，Shell，28 KB） | 薄壳：**10 .md + 3 .sh（约 350 行）** | 宣称「创建 teammate 并派活给 CLI」；实现是 `bin/multibot` 按 intent 选模型后 `exec` 转发，**没有 agent 创建、没有并发、没有状态** | 我们已有子代理注册表 + 派发 + 状态机（`subagent.rs:293-370`） | **低** | 只看它「intent → model」的选型映射，其余不借 |
| 04 | Grok Bot Second Brain | `mKay00/grok-bot-second-brain`（69★，2026-08-30，TypeScript，139 KB） | 半成品：39 .md vs 13 .ts（4 个非测试），5 个具名角色只在提示词层 | README **自认「not a live second brain」**；五个 bot 靠人在 UI 手工创建，代码只做提示词插值 + 版本迁移 | 我们有 30+ 个记忆模块、分层齐全（`core/src/memory/{tiered,sensory,short_term,long_term,experience,federated,promote}.rs`） | **不借** | — |
| 05 | **Foreman** | **`uddipan978/toolshed` 的 `foreman/` 插件**（0★，2026-09-05，Python，505 KB） | **真代码**：68 .md / 44 代码文件，含 `supervise.py` / `verify.py` / `verify_gate.py` / `delivery.py` / `handover.py` + 测试 | 宣称四项（budgets / deadlines / stuck-detection / handover compaction）**均有实现**；但 supervise 里**没有任何 kill 代码**，`POKE` 只打印，真终止靠 manager LLM | 我们有心跳超时（倍数 3）、检查点、重试 5 次；**没有「日志静默三档」、没有产物哈希失效判定** | **高** | 见 §2.1，落 3 条判据，约 150–250 行 Rust + 1 条前端展示 |
| 06 | Grokbot-X | `YannisKiefer/grokbot-x`（73★，2026-11-09，Python） | 真代码：32 .md / 9 .py，`skillopt/` 39.9 KB 算法 + 6 个测试 | 宣称「with your approval」；**原创发布路径无审批门**，只有回复走「人点 draft 的 Publish」；`SkillOpt` 是真算法（RLVR 奖励 + bootstrap 区间） | 我们有技能体系（`.trae/skills/` 8 个），无「技能自进化 + 统计显著性门槛」 | **中** | 只借 SkillOpt 的**接受判据**（均值改善且 bootstrap 区间下界 > 0 才接受），约 80 行 |
| 07 | PhoneZero | `function1st/PhoneZero`（46★，2026-08-26，Shell） | 真代码：真实 Telnyx + TeXML 通话链路（`place-call.sh` 直打 `/v2/texml/.../Calls`） | 宣称「设审批环节」；**审批只在 README/SKILL.md 里**，脚本只有 `--dry-run` 预览，无票据校验 | 未见电话能力（也不需要） | **低** | 不借能力，只借「动作前 dry-run + 人读回执」的形态 |
| 08 | BotRoster | `mandarwagh9/botroster`（46★，2026-10-02，Rust，31.2 MB） | **真产品**：101 个 .rs、9 个 crate（`botrosterd` 控制面 / `guest` 执行面 / `agent` / `bots` / `store` / `proto` / `cli` / `desktop`）；Apache-2.0 | 自认 pre-alpha：hypervisor 未实现（guest 实为同机进程）、安装包未签名、内置共享 API key | 我们已有 `automation/cron.rs`、会话存储、记忆分层，但**角色 brief 每轮重放**、**内容寻址产物存储**这两点我们没有对应实现 | **中** | 借两点：① `bot.json` 常驻 brief 每轮重放；② `blobs/<hash>` + `manifests/<sid>.json` 原子替换（`store` 层，约 200 行） |
| 09 | **Grok Bot Profiles** | `HAEGONG/grok-bot-profiles`（61★，2026-08-27，无 language，22 .md + 1 个 `check-links.sh`） | 提示词载体，但**流程是真串起来的** | 宣称「separate specification, implementation, and verification roles」→ 属实：`spec v1 → 人批具名版本 → PR Producer 只交 URL → 独立会话 PR Verifier → 人决定 merge` | 我们**没有独立 PR 验证者角色**，也没有「禁止自我批准」的机制约束 | **高** | 见 §2.2，落「PR 验证者」角色 + 三值返回 + 重验证据，约 120 行提示词 + 1 条 skill，不改协议 |
| 10 | HyperGrok Trading Desk | `galleonlabs/hypergrok-trading-desk`（479★，2026-11-04，Python） | 真代码：66 .md / 25 .py；**实测 7 个 `agents/*.md`、17 个 `skills/*/SKILL.md`——数字不注水** | 宣称「execution requires approved tickets」；实现是 `hooks/exchange_write_gate.py` 兜底 + markdown 纪律，脚本**无 ticket 校验器**，hook 自述「not the approval」 | 我们有动作证据门禁（`scripts/check-action-evidence.py`），比它强 | **中** | 只借 `writes_to_exchange: false` 这种**声明式能力边界字段**（6/7 角色写死不可写，只有执行角色可写） |
| 11–15 | 截图截断 | **无法核实** | — | 截图只到 10，未提供名称/链接 | — | — | 需要用户补截图下半部分 |

---

## 2. 三个重点项详析

### 2.1 05 Foreman：停滞怎么判、完成怎么验（真代码，但有一处宣称落空）

**它是谁**：`uddipan978/toolshed` 仓库里的 `foreman/` 插件（Claude Code 插件 + Grok Build 插件）。运行形态：worker 用 `claude -p` / `grok --prompt-file` 起，每人一个独立 git worktree，Python3 标准库 + git，零第三方依赖。

**A. 怎么判「停滞」——不是心跳，是「日志静默 + 进程存活」双因素**

`foreman/scripts/supervise.py`：

```python
QUIET_LOG     = 10 * 60   # 600s  记一笔 quiet
QUIET_POKE    = 15 * 60   # 900s  催一次
QUIET_ESCALATE = 30 * 60  # 1800s  判 stuck
quiet = now - (stream["last_event_ts"] or status.get("started_at", now))
...
elif deadline_ts and now > deadline_ts: state = "overdue"
elif quiet > QUIET_ESCALATE:            state = "stuck"
elif quiet > QUIET_POKE:                state = "quiet"
```

关键在 `last_event_ts`：它读的是 `stream.jsonl` 的**最后一条事件时间**，不是 worker 自己报的「我还活着」。进程存活另由 `session_alive / pid_alive` 判——两条独立信号，避免「进程死了但没人发现」和「进程活着但刷心跳不干活」两种假象。

**B. 怎么验「完成」——有独立验收，且验收绑定产物哈希**

`foreman/scripts/verify_gate.py` 是 Claude 的 **Stop 钩子**：未过闸就 `return 2` 阻塞停止，`MAX_BLOCKS = 3`（最多拦 3 次）。`verify.py` 做真正的取证：

- 真跑任务里 `## Verify` 段的命令：`subprocess.run(["bash","-c",command], timeout=600)`，记录 `returncode`；
- 对 `task.files` 逐文件算 **sha256**，汇成 `product_digest`；
- `evidence_problems` 四条判红：`recorded Verify did not pass` / `Verify record belongs to a different task/command` / **`product changed after Verify; rerun verify.py`** / `Verify output changed after recording`。

第三条最值钱：**验完之后产物又变了，验收记录自动作废**。这正好打我们「回了成功但没做事」那一类。

**C. 宣称 vs 实现（点名）**

- README 阶梯写着 `deadline/budget → STOP`，但 `supervise.py` 全文（319 行，仅 import `argparse/sys/time/pathlib`）**没有任何终止进程的代码**；`POKE` 也只 `pokes += 1` 然后打印。真正的 kill/重启由上层 manager（LLM）执行。
- 「manager 至少每 5 分钟查一次 outbox」无强制实现，只有每 300s 打一条 `HEARTBEAT` 提醒。
- **保留项**：tester 的 `Verdict: pass` 仍是 agent 自填字段，代码只校验「字段等于 pass 且与验收勾选数一致」——**自我声明没有被完全消除**，只是被包围了。

**对我们的判断**：判据可借，代码不借（我们不该引入 Python 插件到 Rust 引擎里）。

**最小落点（建议排期 P0）**

1. **静默三档**：`core/src/automation/long_running.rs:19-23` 现在只有 `HEARTBEAT_TIMEOUT_MULTIPLIER = 3`（心跳倍率）一种判据。补 `quiet / poke / stuck` 三档，判据取「最后一条事件时间」（我们已有 `MemberProgress.checkpoint`，`core/src/orchestration/task_state.rs:261-288`），约 60 行。
2. **产物哈希失效**：子代理交结果时记 `product_digest`（逐文件 sha256），复核时若产物变了则验收记录作废。落点 `core/src/agent/subagent.rs:295-343`（`register_member` / `commit_start` 成员收口处），约 100 行。
3. **阻塞态上屏**：把新判定的 `quiet/overdue` 映射到已有七码里的 `resource` / `unknown` 之外的**新语义**需谨慎——建议**不改七码**，用 `blockedOn.params` 带 `silent_seconds`，前端在 `webui/src/utils/orchestrationBlocked.ts` 加一条渲染，约 40 行。**不动协议**。

### 2.2 09 Grok Bot Profiles：它是真流水线，不是四个模板

**证据链**（全部来自仓库原文）：

1. README 给出有向流程：`spec / bug → Human approves a named version → PR Producer →|"Pull request URL only"| PR Verifier（its own conversation）→ Human merge decision`。
2. **交接物是具名版本，不是「把文件丢过去」**：
 - `bots/development/spec-writer/PROFILE.md`：`Under Version, label the specification v1 and increase the number every time you revise it`；复现侧要回 `a Reproduction label in the form repro-N-vM`。
 - `pr-producer/PROFILE.md`：无规格时自写 `a brief v1 label ... numbered acceptance criteria as AC-1, AC-2`。
3. **验收判据可机器比对**：`pr-verifier/PROFILE.md` 只审 `Tests / Contracts / Regressions` 三道闸，只回 `PASS` / `BLOCK` / `HOLD`，并且写明 `On re-review, verify the evidence again instead of trusting the claim that it was fixed.`
4. **禁止自我批准（多处原文）**：
 - README：`The PR Producer and PR Verifier must never be the same bot, share a conversation, or sit in the same group chat.`
 - `pr-producer/PROFILE.md`：`Do not review or approve your own work.`
 - `pr-verifier/PROFILE.md`：`Never review a pull request produced by this same Bot`；`If it carries producer-authored text ... return HOLD and require a fresh PR Verifier Bot to receive a clean URL-only handover.`
 - `spec-writer/PROFILE.md`：`Handing a draft to another bot is not approval.`

**但载体全是提示词**：22 个 `.md`，唯一的可执行物是 `.github/scripts/check-links.sh`（47 行链接检查），**没有任何角色/契约校验器**。所以它的「流水线」靠的是宿主模型守纪律，不是代码强制。

**对我们的判断**：这才是「别人有、我们没有」的形状——我们有多代理派发，但**没有「独立验证者」这个一等公民**，`blockedOn` 的 `contract_unmet` 也只是个码，没有对应的验证角色去产出它。

**最小落点（建议排期 P1）**：新增一个 `pr-verifier` 技能（`.trae/skills/` 下），不改任何协议：

- 输入只接收「产物路径 + 验收项编号」，**不接收生产者写的解释文字**（对应它的 URL-only handover）；
- 输出三值 `PASS / BLOCK / HOLD`，`BLOCK` 必须附「哪条断言、什么证据、怎么复现」；
- 复审时**重新取证**，不复述上一次结论；
- 与生产者**不同会话**（我们已有会话隔离，落 `core/src/agent/subagent.rs` 的成员注册，禁止同一 run 内自审）。

规模约 120 行提示词 + 1 条调度约束。

### 2.3 01 Agent Org Chart：纯 markdown，且名字最像的三个候选都不匹配

四个候选的实测：

| 候选 | ★ | pushed | 形态 |
|---|---|---|---|
| `mergisi/awesome-grokbot` | 34 | 2026-08-20 | **157 .md / 0 代码**，Starter teams = Sales / Eng / Success / Marketing / Ops |
| `Ridarketh/-real-world-agents` | 10 | 2026-09-04 | 15 .md，6 份 charter（Atlas/Scout/Quill/Pitch/Vault/Ledger），纯人读交接 |
| `siriusbontea/grok-bot-task-org` | 0 | 2026-10-27 | `index.html + app.js(31KB) + 测试`，**静态组织图展示页，无后端无派发** |
| `danglenoir/fabrik` | 1 | 2026-11-08 | TypeScript 35 文件，**唯一有真调度**：daemon 轮询 Plane，herdr 报 idle 才唤醒对应 tab |

**判定**：截图文案「为工程、市场、客户支持和销售部门提供现成的智能体团队」对应的是 `mergisi/awesome-grokbot` 的 Starter teams（**纯 markdown，0 行调度代码**）。名字最像「org chart」的两个——`Ridarketh`（个人编制）与 `siriusbontea`（展示页）——反而对不上。**置信度：中**，因为 t.co 未解析。

**我们的现状（已具备的）**：

- 编排卡：`webui/src/components/chat/OrchestrationRunCard.vue:1-55`——卡片头（形态/目标/状态/成员计数/耗时）+ 分工网格（每个代理一张小卡）+ 点进单个代理看完整工具调用与产出；
- 子代理卡：`webui/src/components/chat/SubagentCard.vue`；
- 帧消费：`webui/src/composables/chat/useOrchestrationRuns.ts`；
- 阻塞渲染：`webui/src/utils/orchestrationBlocked.ts`（含 `resolveBlockedOn` / `fillParams`）。

**我们没有做到的（诚实清单）**：

1. **没有「按部门分组」的组织视图**——现在是「一次 run 的平铺分工网格」，跨 run 没有常驻的组织架。
2. **没有「卡住的任务置顶突出」**——阻塞信息在成员卡内，需点开才看见，不做全局高亮。
3. **没有按状态上色的统一图例**——状态色散在各卡片内。

**最小落点（建议排期 P2，且明确「先不建新页面」）**：不新增页面，在现有编排卡头部加一行「异常聚合计」（如 `2 阻塞 · 1 超时`，点击展开筛出异常成员），复用 `orchestrationBlocked.ts` 的码表。约 60 行前端。**部门分组视图暂不做**——它是新页面，与「不增加页面」的产品约束冲突。

---

## 3. 明确不借的与理由

| 项目 | 不借的理由 |
|---|---|
| 01 `mergisi/awesome-grokbot` | 157 个 markdown、0 行调度代码。它的「组织架构」是文案分类，不是系统能力。抄它等于抄一份岗位名清单。 |
| 02 `jaredtrichard/grok-factory` | 4 份 bot 章程 + 0 代码，派发完全依赖宿主模型自觉。我们的 `subagent.rs` 是状态机级实现，回退到提示词派发是倒退。 |
| 03 `simo255/multiBot` | 350 行 shell，核心只有一句 `exec "$AGENT_BIN" --model "$MODEL_ID"`。没有 agent 生命周期、没有并发控制、没有状态持久化——我们三样都有。 |
| 04 `mKay00/grok-bot-second-brain` | README 自认「not a live second brain」，5 个角色靠人在 UI 手工建。我们的记忆层有 30+ 模块（分层/感官/短期/长期/经验/联邦/提升），它只有提示词插值。 |
| 06 `grokbot-x` 的发布流程 | Twitter/Typefully 专属，且审批是**人手动跑脚本**——它的 README 承诺在原创路径上不成立。只借 SkillOpt 的统计门槛，不借流程。 |
| 07 `PhoneZero` | 能力域不对口（电话），且「审批」只是提示词，脚本只 `--dry-run`。我们若要做电话，需要的是票据级校验，它给不了。 |
| 08 `botroster` 整仓 | pre-alpha、安装包未签名、**内置共享 API key**。整仓照搬会引入安全债。只借两个设计（brief 重放 / 内容寻址产物）。 |
| 10 `hypergrok` 的执行审批 | 它的「approved tickets」没有校验器，靠 hook 兜底且 hook 自述「not the approval」。我们的 `scripts/check-action-evidence.py` 比它严。只借声明式能力边界字段。 |
| 11–15 | 截图截断，**无法核实**。不猜、不补。 |

---

## 4. 可排期结论

| 优先级 | 事项 | 落点 | 规模 | 是否改协议 |
|---|---|---|---|---|
| **P0** | 静默三档（quiet / poke / stuck），判据取最后事件时间 | `core/src/automation/long_running.rs` | ~60 行 | 否 |
| **P0** | 产物 `product_digest` 失效判定（验完产物变了＝验收作废） | `core/src/agent/subagent.rs` | ~100 行 | 否 |
| **P1** | 新增 `pr-verifier` 独立验证角色（三值 + 重验证据 + 异会话） | `.trae/skills/` + 调度约束 | ~120 行 | 否 |
| **P1** | 阻塞态带 `silent_seconds` 参数并在前端渲染 | `orchestrationBlocked.ts` + `task_state.rs` | ~40 行 | **否（复用 `params`）** |
| **P2** | 编排卡头部「异常聚合计」入口 | `OrchestrationRunCard.vue` | ~60 行 | 否 |
| **P2** | 角色 brief 每轮重放 + 内容寻址产物存储 | `store` 层 | ~200 行 | 否 |
| **不做** | 部门分组组织视图（新页面）、电话能力、Twitter 发布流、整仓 botroster | — | — | — |

**唯一需要动架构判断的一条**：`DAG 边绑定验收断言`。仓库里现在只有 `BlockedCode::ContractUnmet` 这个**枚举注释**（`core/src/orchestration/task_state.rs:45-69`、`:156`），全仓 grep 不到任何「节点产物过断言才置 Done」的实现。05 与 09 都指向同一件事：**验收必须独立于生产者**。这不是新增模块，而是把 `artifact_acceptance`（`pyengine/src/opensquilla/artifact_acceptance/report.py:177-248`，已有「零项通过即 fail」守卫，见 `rework.py:164`）接到 DAG 边上。建议**单独排一个 P0 项**，因为它同时覆盖我们已知的三个真缺陷：`memberEstimate` 曾永久 `null`、`blocked_on` 七码落不了地、以及「回了成功但没做事」。

---

## 5. 那句实话

**10 个可核实项里，5 个是真东西**（05 toolshed/foreman、06 grokbot-x、07 PhoneZero、08 botroster、10 hypergrok），
**2 个是半成品脚手架**（03 multiBot 只有 350 行 shell 路由、04 second-brain 自认 not live），
**3 个是包装**（01 是 157 个 markdown、02 是 4 份章程、09 是 22 个 markdown）。

但要说清楚：**09 虽然是「包装」，它的流程纪律比很多真代码项目还值钱**——「交接 ≠ 批准」「验 PR 的 bot 必须换会话」「复审要重取证据」这三条，正是我们缺的那块。反过来 **05 虽然是真代码，它最核心的 kill 逻辑并不存在**，真正能用的只有「日志静默三档 + 产物哈希失效」两个判据。

所以结论不是「抄哪个项目」，而是**「把两条判据搬进我们已有的状态机」**：我们的编排层已经比这 10 个仓库里的 9 个都强，缺的只是「独立验收」这一道闸。
