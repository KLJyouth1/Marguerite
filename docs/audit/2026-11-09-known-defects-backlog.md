<!-- 2026-11-09 由项目长期记忆 project_memory.md 的「已知缺陷」节迁出。
     为什么迁出：缺陷不是规则。缺陷混在规则集里会让「该怎么做」被「哪里坏了」稀释，
     而规则本身（完成凭据、门禁只许收紧等）在 docs/agents/08-kickoff-contract.md。
     本文件只是待办台账：记录现象与证据，不声称已修复；修复后在此更新状态并写验证证据。 -->

# 已知缺陷 backlog（2026-11-09 迁入）

> 来源：`project_memory.md`「已知缺陷」节（迁出后记忆只保留规则）。
> 计数口径：记忆节实际 **21 条**；审计口径 **20 条**（2026-11-10 补录 D17 一条已知边界、D18 一条低等级可见性缺口）——差异来自 3 组同根因合并（见文末「计数对账」）。
> 2026-11-10 另补 **H 节 2 条**（R01 Cython/PEP 695 资源卫生、R02 `cron.*` pyengine 残留）与 **F 节 O02**（蜂群可达性，已修复），属新增类别，不计入前述 20 条。
> 状态标记只用三种：**未修复** / **已修复（附证据）** / **产品决策待定**。未验证一律写未修复。

## A. 产品与引擎缺陷（14 条）

| # | 缺陷 | 现象 / 证据 | 状态 |
|---|---|---|---|
| D01 | `request_proof.py` token 上限与保守估算档不一致 | 「字符达标但 token 不达标」的请求被拒绝发送；放宽还是收紧属产品决策 | 产品决策待定 |
| D02 | 子代理多轮工具回路 400 | ≥2 次模型请求、thinking 模型下必现；需在推 `Message::Tool` 前补带 thinking 的 assistant 轮 | 未修复 |
| D03 | 会话键请求头品牌改名未贯通 | 品牌改名只改前端，pyengine 四个读取点仍只认 `x-opensquilla-session-key`，按会话取附件/产物全 404 | 未修复 |
| D04 | 侧车 REST 面在 Rust 托管下不可达 | `/api/v1/attachments/*`、`/api/config`、`/api/sessions`、`/api/usage` 等整体不可达 | 未修复 |
| D05 | `build.rs` 无差别拷贝 `skills/` | 将内嵌第三方 git 仓库（含只读文件）带入 Tauri 资源遍历，构建以 os error 5 中止 | 未修复 |
| D06 | 模型配置生效断裂 | `llm_profile_activate` 与 `active.remove` 只写配置文件，未调 `publish_effective_config`，引擎仍用旧模型 | 未修复 |
| D07 | 功能页冷加载竞态 | 插件/编辑器/浏览器驾驶舱/终端四视图挂载时未等 WebSocket 就绪就发 RPC，页面报错不可用 | 未修复 |
| D08 | 医生页契约不一致 | 前端与 Rust 后端对 `/doctor.status` 返回字段定义不匹配，面板无法显示结果 | 未修复 |
| D09 | 启动页音频版权守卫漏检 | `boot/hero.mp3` 随发布产物打包，而私版权音乐守卫只查 `music/` 目录 | 未修复 |
| D10 | 长任务探针缺审批自动放行 | 探针未实现 `GET /api/approvals` + `POST /api/approvals/resolve`，长任务因审批阻塞不收敛 | 未修复 |
| D11 | `chat.send` 重试语义受限 | 仅按 `clientRequestId` 重放原任务，不重发 provider 请求；真正重跑需新增 `chat.retry` 契约 | 未修复 |
| D12 | 桌面 1440×900 下 4px 右出画 | 0.96 安全边距修正未完成 | 未修复 |
| D13 | 移动 HUD 顶部文字重叠 | 移动端 HUD 布局 | 未修复 |
| D18 | `session.thinking.set/clear` 的会话库镜像失败不可见 | 后端如实回 `mirrored:false` + `mirrorError`，但 `webui/src` 全仓 **0 处消费**（`ChatView.vue:3382-3413` 是本地优先的 fire-and-forget，失败只被 `.catch` 丢掉）。用户不会知道「运行时档位已改、会话库未镜像」。等级低：前端并未谎报成功，只是缺一条「未同步到会话库」的可见提示 | 未修复（已登记，暂不做提示，避免过度设计） |

## B. 安全与测试隔离缺陷（3 条）

| # | 缺陷 | 现象 / 证据 | 状态 |
|---|---|---|---|
| D14 | Windows 可执行文件身份核验缺口 | `security/exec.rs` 默认继承 PATH 且不核验可执行文件身份，`ping.py` 的 traceback 可作为工具观测进入模型历史；仅作审计结论记录，暂不修复 | 未修复（已记录） |
| D15 | tiered 记忆跨会话污染 | 首个 chat 用例失败后进程级 tiered 写入未清理，后续串行闸入口判定 `SINGLETON_DIRTY_ON_ACQUIRE`，并行 107 条失败 / 单线程 16 条失败 | 未修复 |
| D16 | 风险：模型名配置与运行时不一致 | `config.yaml` 配置名与运行时实际使用名不匹配，需重新激活才能生效（与 D06 同根因面） | 未修复 |
| D17 | cron 归属校验的 `agentId` 是客户端声明，不是服务端主体（已知边界） | `cron.update` / `cron.remove` 的归属校验比对的是调用方**参数里声称的** `agentId`，服务端没有从会话主体派生 bot 身份，因此伪造 `agentId` 仍可越权改写/删除他人提醒。口径与既有 `cron.run` / `cron_set_enabled` 一致，2026-11-10 合并的 `fix/rpc-honesty` 只是把同一口径补齐到 `cron.update` / `cron.remove`（证据：`core/src/gateway/methods.rs` 的 `cron_update_refuses_a_reminder_owned_by_another_bot` / `cron_remove_refuses_a_reminder_owned_by_another_bot` 只证明「不同 `agentId` 被拒」，不证明「`agentId` 不可伪造」）。**先记不修**：根治需要服务端会话主体（由鉴权层派生 bot 身份），属另一个改动 | 未修复（已登记，本轮不改） |

## C. 门禁自身缺陷（6 条，审计专列）

> 这 6 条是「规则载体本身坏了」，比无载体更危险：它们看起来在守，实际不守。

| # | 缺陷 | 现象 / 证据 | 状态 |
|---|---|---|---|
| G01 | 6 个较新门禁脚本未接入 `verify.sh` | 仅作装饰性闸门存在，需逐个确认调用点并接入对应项 | 未修复 |
| G02 | `check-commit-consistency.py` 零接线 | 自测通过，但未被 `verify.sh` 或 CI 调用跟踪 | 未修复 |
| G03 | `check-doc-cli-drift` 恒红/假阳 | 分类表未覆盖当日新增 5 个 docs 子目录导致 Tier0 恒红；扫描范围含 docs 根目录会话导出 md，产生 10 条重复 Tier0 与 4 条假阳（is/status/terminal/top） | 未修复 |
| G04 | `check-website-claims` 覆盖面不足 | 仅解析 `index.html`，未覆盖其他页面 | 未修复 |
| G05 | `ci.yml` 引用未提交文件 | 新增 silent-failure 步骤引用两个未提交文件（脚本 + 68KB 基线），提交后 webui job 必然失败 | 未修复 |
| G06 | `check-version-sync.py --fix` 遇到 website 漂移必然 exit 1（自相矛盾的修复器） | `scripts/check-version-sync.py:288-296` 在 `--fix` 之后把 website 重新计入 `still`，而重写阶段明确跳过 `WEBSITE_FILES`，于是只要 website 的 `data-ver` 漂移，`--fix` 一定报「--fix 后仍漂移」并 exit 1。2026-11-10 bump 到 `0.2.24` 实测即如此（其余 13 处已被 `--fix` 改对，website 的 4+3 个展示位由人工带齐）。修法二选一：给 website 加重写，或 `--fix` 后不把 website 计入 `still`、但在输出里单列「待手改」项。**先记不修**，理由：改它要碰展示位正则，风险高于收益，且不影响出包 | 未修复（已登记，本轮不改） |

## D. 测试量具（2026-11-10 补录）

| # | 问题 | 现象 / 证据 | 状态 |
|---|---|---|---|
| T01 | `plan::runner::tests::c3_cancel_broadcasts_terminal_plan_run_event` 墙钟断言 | 全量 `cargo test -p marguerite-core --lib` 并行满载下报「取消状态同步延迟应 <200ms，实际 320ms」；单独复跑通过（控制组）。属 `check_wallclock_assertions` 拦的那类墙钟断言，**不是产品回归** | 未修复（已登记，本轮不改） |

## E. 已知缺陷 · 发布内容同步（2026-11-10 补录）

| # | 缺陷 | 现象 / 证据 | 状态 |
|---|---|---|---|
| P01 | `website/index.en.html:181,190` 正文仍写 `0.2.23` | 两处分别为「What shipped in 0.2.23」与「ExpectedSha256 intentionally unchanged until the 0.2.23 payload exists」，属上一版发布说明，不在 `data-ver` 口径内，因此 `check-version-sync.py` 不会拦。v2（`0.2.24`）发布时必须同步改写，否则英文站会同时出现 `0.2.24`（`data-ver` 展示位）与 `0.2.23`（正文）两个版本号 | 未修复（v2 发布时同步更新） |

## F. 编排字段通路（2026-11-10 登记）

| # | 缺陷 | 现象 / 证据 | 状态 |
|---|---|---|---|
| O01 | **编排帧已接、子代理 payload 表面未接** | 字段契约有两条命名表面：编排进度帧（camelCase：`elapsedMs` / `memberEstimate` / `blockedOn`）与子代理回报 payload（snake_case：`elapsed_ms` / `blocked_on`）。**只有前者通了**：`ProgressReporter` 发的 `session.event.progress(kind=orchestration)` 已带 `memberEstimate`（= 实际派发人数）与收口补的 `elapsedMs`；子代理 payload 的 `elapsed_ms` / `blocked_on` 两个键**仍未接**（`grep -n "blocked_on" core/src` 无生产命中）。因此验收口径只能是「编排帧通了」，不得写成「两边都通了」 | 未修复（已登记，不催；见 `docs/research/2026-11-10-orchestration-field-contract.md` §7 第 3 条） |
| O02 | 蜂群（`Swarm`）只在非默认模式 `omni-transcend` 可达，而 Bloom 的两处自述与 `swarm` 别名都声称它可达 | ① `ModeRoute::bias_strategy` 对 `DeepParallel`（Bloom）原恒返回 `DualLeader`（`core/src/gateway/mode_route.rs`），而 `dispatch_bloom` 的扇出判定要求分析形态为 `Cluster` / `ExpertTeam` ⇒ Bloom 下永不命中；② 同一文件 `ModeRoute::DeepParallel` 文档原写「Bloom：锚定深度并行（Captain + Copilot 双模型）**与蜂群 / 自主闭环**」，`ModeKind::Bloom` 文档原写「统一整合锚定/PTC/YOLO/MAX/AUTO/**SWARM**/DEEP」；③ `ModeKind::from_name("swarm")` 映射到 **Bloom**（`core/src/mode/mod.rs`），老配置 / CLI 别名 `swarm` 会静默落到蜂群不可达的模式；④ 默认运行时模式是 `Agent`（`core/src/mode/mod.rs`），根本不进 Bloom 入口 | **已修复（2026-11-10）**：①`bias_strategy(DeepParallel)` 改为「只抬不压」的下界抬升（`Solo→DualLeader`，`Cluster`/`ExpertTeam` 原样放行）；②蜂群触发加成本闸（`choice::swarm_gate_blocker`：角色数 ≥ 2 且既有 `BudgetState` 为 Healthy），闸不过退双领队并在 `run_started.notice` 播报理由码；③别名 `swarm` 的落点不变但 `mode.switch` 回包顶层带 `notice`、`mode.changed` 事件带同一 `notice`、TUI 对话流播报同一文案（webui 渲染改动单见报告 §2.2，待前端线落地）；④自述已与实现对齐 |

可达性矩阵（`choice::bloom_form` 三个出口 × 五档模式）：

| 模式 | `AutoLoop` | `Swarm` | `Deep` |
|---|---|---|---|
| `plan` | 判据不命中 | 判据不命中 | 判据不命中 |
| `agent`（默认） | 判据不命中 | 判据不命中 | 判据不命中 |
| `ensemble` | 判据不命中 | 判据不命中 | 判据不命中 |
| `bloom` | 可达（目标型任务） | 可达（扇出形态 + 成本闸放行；闸不过退 Deep 并播报理由码） | 可达（非目标型默认路径） |
| `omni-transcend` | 可达（目标型任务） | 可达（形态抬到 Cluster，不受成本闸拦截） | 可达（仅非目标型 Pipeline 输入） |

> `plan` / `agent` / `ensemble` 三档不经 Bloom 入口（`uses_bloom_entry()` 为 false），形态由 plan runner / 单 Agent / 团队内核各自决定，`bloom_form` 不会被调用——这不是蜂群缺陷，但不写清就会被读成「三形态在三档下也成立」。

判定性质（可证到什么程度）：钉死原写在 `bias_strategy` 里，该模块的自述目标是「五档映射两两互异」（`mode_route.rs` 文首）——所以钉死首先是为**可观测差异**服务的，代码里没有任何「并行深挖必须双领队」的推导；同一模块里对 Bloom 的自述又明确含蜂群。两处并存 ⇒ 至少是「自述与实现相反」。是否属于「顺手钉死」，现有证据只能到这里：仓库历史是两次整体同步提交（`95f1d3f8` / `79fe795f`），拿不到引入该行的原子提交与理由，故不作更强断言。

最小修法（两条都已落地）：1. **诚实化**：更正 `mode_route.rs` 与 `mode/mod.rs` 的自述，别名 `swarm` 在 `mode.switch` 回包带弃用提示（可见降级，不静默）；2. **恢复 Bloom 内扇出**（2026-11-10 用户批准的行为变更）：`bias_strategy(DeepParallel)` 由「钉死 `DualLeader`」改为「下界抬升」，蜂群触发加成本闸（角色数 ≥ 2 + 预算 `Healthy`，复用 `BudgetState::for_ratio` 与 `swarm_member_plan` 的成员计数）；入口两条护栏：「Bloom + 非目标型扇出任务 → swarm」「Bloom + 简单任务 → 双领队」。代价：Bloom 下复杂扇出任务会真的开多成员（实测三条典型任务 2→5 / 2→6 / 2→2）。

## G. 全量 `--lib` flaky 用例（2026-11-10 登记，本轮不修）

背景：连续三次 `cargo test -p marguerite-core --lib`（5978 用例量级）**每次各挂一条不同用例**，三条**孤立复跑全部通过**（`FUSION_EXIT=0` / `REVIEW_EXIT=0` / model_access 亦通过），三轮耗时 143.52s / 143.52s / 409.99s。按「量具坏了也要登记」的口径，`[孤立复跑通过]` **不能**让它们消失——flaky 的门禁等于半扇门。**下一轮必须有人修**，修法是消除对负载/墙钟/回环端口的隐式依赖，不是加 `#[ignore]`、不是调大超时了事。

| # | 完整用例名 | 失败断言（实测） | 疑似原因 | 状态 |
|---|---|---|---|---|
| F01 | `gateway::model_access::tests::thinking_uses_declared_mapping_not_model_name` | `model_access.rs:1083` `assert_eq!(server.hits(), 2)`：实际 `left: 0, right: 2`（一次探测请求都没落到 mock 端点） | 时间/负载敏感 + 回环 socket：用例用本地 `ScriptedServer`（真 TCP）。满载时首个探测请求可能在握手/超时窗口内失败，`thinking` 维度的第二次探测因此根本不会发出，计数停在 0。对照：孤立复跑恒为 2 | 未修复（下一轮必修） |
| F02 | `gateway::server::tests::e2e_fusion_methods_over_ws` | `server.rs:3753` `assert_eq!(v["ok"], true)`：实际 `Bool(false)`（`memory.list` 返回错误对象） | 共享资源竞争：该 e2e 走真实 WS + `ExperienceLedger` 落盘；并行满载时账本初始化/查询可能失败并回错误帧。同一文件 20+ 条 `ws.next().await` 串行读，任一后台任务抢跑都会错位。对照：孤立复跑 `FUSION_EXIT=0` | 未修复（下一轮必修） |
| F03 | `governance::independent_review::tests::review_timeout_lands_done_unverified` | `independent_review.rs:421` `assert!(matches!(outcome, ReviewOutcome::Unverifiable { .. }))`（超时未按预期判成不可验证） | 墙钟/定时器精度：用例给 30ms 超时、被复核算子 sleep 200ms，高负载下 timer 粒度被压平，30ms 判定线失去区分度。与 `T01` 同族（墙钟断言），但这条是产品行为断言、不是纯计时断言，不能简单删 | 未修复（下一轮必修） |

> 判定口径：三条都**不是**本轮改动引入（改动仅涉及 `agent/subagent.rs` 与 `orchestration/{mod,task_state}.rs`，且三条用例都不经过这些路径）。但「不是我们改坏的」不等于「可以不管」——全量 `--lib` 因此**不能**声称绿。

## H. 资源卫生与残留接线（2026-11-10 登记）

| # | 问题 | 现象 / 证据 | 状态 |
|---|---|---|---|
| R01 | **20 个 Cython 模块编不过，明文 `.py` 随包发布** | `scripts/compile_pyengine_native.py` 在 PEP 695 语法（`type X = …`、`def f[T](...)`）上失败，Cython 不支持这类语法；实测 `compiled 895`、**20 个模块失败**、`167` 个 `.py` 仍暂存、**1,836,299 字节明文**进资源树。属**资源卫生**（源码可读、体积偏大），**不是**安全漏洞（不泄露密钥，仅暴露实现）；别升格、也别当成可忽略 | 未修复（已登记；修法二选一：给这 20 个模块写 `# cython: language_level=3, annotation` 兼容层/降级语法，或在打包时把它们排除出暂存并显式列清单） |
| R02 | `cron.subscribe` / `cron.unsubscribe` 在 pyengine 侧仍存实现，但已不可达 | 2026-11-10 按要求摘除 Rust 原生 handler（`core/src/gateway/methods.rs` 的代理清单 + 分派臂 + 诚实性用例一并删），但 `pyengine/opensquilla/gateway/rpc_cron.py` 与 `websocket.py` 的 topic 订阅仍在；网关只对 PY 前缀方法做代理，`cron.` 不在其中，故该实现**没有任何调用路径**。`audit-wiring.py` 的 B 轴因此仍报 `cron.subscribe` / `cron.unsubscribe` 两项（实现存在、无 UI 消费方） | **已修复（2026-11-10 二次判定：不是对外 API，删）**。判据是调用面而非口味：仓内 0 个客户端调用这两个名字——Rust 网关不再转发、webui `grep cron.subscribe` 零命中、pyengine 自身只注册不调用；`pyengine/pyproject.toml`/README 把 OpenSquilla 定位为**随桌面端启动的侧车**，不是对外发布的 SDK，故不存在仓外契约。已删：`rpc_cron.py` 两个 handler、`scopes.py` 两条 scope、`websocket.py` 的 `_topic_subs`/`subscribe_topic`/`unsubscribe_topic`/`get_topic_subscribers`、`boot.py` 的 `_cron_ws_emitter`（`DeliveryChain.ws_emitter` 参数保留可选）、Rust `protocol.rs` 的 SUPPORTED_METHODS 两条声明。验证：`scripts/audit-wiring.py` B 轴两项消失 |

## I. 本机历史残留（体验类，2026-11-11 登记，不计入 A–H 计数）

| # | 缺陷 | 现象 / 证据 | 状态 |
|---|---|---|---|
| D19 | `Marguerite 0.2.21` 的卸载登记项是死链 | 设置 → 应用 → 已安装的应用里会出现一条 `Marguerite 0.2.21`，点「卸载」没有任何有效动作：`InstallLocation` 指向 `E:\agent-work\smoke-0221\install`，该目录下的 `uninstall.exe` 已不存在。来源是更早版本的 smoke 安装残留；从未装过 0.2.21 的机器看不到这条，也不影响本版的安装 / 运行 / 卸载链路。只读导出留档 `artifacts/release-notes/reg-Uninstall-Marguerite-0.2.21-2026-11-11.reg`（1,094 B） | 未修复（按指示只记录、不删注册表项） |

## 计数对账（21 → 18）

| 合并组 | 原条目 | 合并理由 |
|---|---|---|
| 1 | D06 + D16（模型配置生效 / 模型名不一致） | 同一根因：配置写入未发布进程级生效快照 |
| 2 | G01 + G02（6 脚本未接线 / commit-consistency 零接线） | 同一类：门禁脚本存在但无调度点 |
| 3 | G03 + G04（doc-cli-drift 假阳 / website-claims 只解析首页） | 同一类：文档类门禁的测量面不全 |

## 验收要求（修这些缺陷时）

- 每条修复必须走 `docs/agents/08-kickoff-contract.md` 的 R6（静默失败可见）与 R13（禁止为过测改测试）；
- 修完把本表状态改为「已修复」并写：改动文件、验证命令、原始输出计数；
- 门禁类缺陷（G01-G06）修完必须同时满足 R4（判据集合 = 全量调度项）——脚本接线要在 `verify.sh` 的真实执行行与 `gate-guard-manifest.json` 两处都成立。
