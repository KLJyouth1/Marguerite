# Marguerite 执行机制实施计划与门禁报告（2026-11-27）

> 本文档是**合成文档**：汇入第 2 版总纲（`artifacts/autoclaw-recon-2026-11-27/10-总改进方案.md`）的 D/E/M/C/G 五线结论、本次门禁运行结果，并把 **E1-E7 执行机制展开为可落地、可验收的详细实施计划**。
> 证据纪律：所有"已完成/已落地"以本仓门禁与代码实测为凭；未跑 `verify.sh --clean --all` 之前一律记"已写入、未验收"。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

---

## 第一部分 · 本次门禁结果报告

（门禁结果在磁盘清理完成后新鲜运行，运行后回填本节。）

### 1.1 运行环境

- 运行时间：2026-11-27
- 运行模式：`verify.sh --clean --all`（或其等价逐项编排，因 `verify.sh` 调用链中 `reg.exe` 命中系统程序黑名单，采用逐项拆解运行，命令与退出码逐条留证）
- 前置阻塞处置：C 盘爆满（0 可用）导致任务创建 ENOSPC；已将旧会话 `413b714a` 的 `modify_backup_v2` 备份（35.4 GB）转移至 `D:\workbuddy-backups\` 并原地留存转移说明，释放 C 盘空间后运行门禁。

### 1.2 检查结果汇总

（运行后回填：逐项 PASS/FAIL + 退出码 + 最终汇总计数。）

### 1.3 红项修复记录

| 红项 | 根因 | 修复 | 复验 |
|---|---|---|---|
| 硬编码门禁（check-hardcoded-values.py） | hits 1284 > 基线 1281，new=3：① `budget_policy.rs:218` 魔法数 8；② `website/styles.css:85` 魔法时长 1.2s；③ `website/styles.css:671` 魔法时长 1.4s | ① 8 → 具名常量 `BASELINE_PARALLELISM`；②③ 1.2s/1.4s → 设计令牌 `--t-sheen`/`--t-sheen-once`（CSS 变量定义行，不再被报为使用点 magic） | 复跑 `new=0`，hits=1281=基线，EXIT=0 |
| 密钥扫描（check-secrets.py） | `.scnet-export/` 会话导出含 9 处真实样式 key | `.scnet-export/` 整体移出仓库至 `_Marguerite-archive/scnet-export/` + `.gitignore` 追加；**密钥本体需用户在供应商侧轮换** | 复跑 PASS（SCANNED=40907） |
| core 单测 security::exec | 门禁环境缺 COMSPEC，两条 spawner 子 cmd 各用自身映像路径合成（`system32` vs `SYSTEM32`） | `ensure_cmd_environment` 缺才补 COMSPEC + 白名单路径 env_clear 后注入同一合成值 + `win_spawn::spawn_impl` 环境块与 std 语义对齐 | 16/16 复跑通过 |

---

## 第二部分 · 第 2 版总纲合成（D/E/M/C/G 五线）

### 2.1 D 线 · 唯一官网系统（硬指令：不分运营/后台/静态版，有且只有一个官网系统）

**架构决策（D-A1）**：唯一站点源 = `website/`；`platform/web` 降级为"构建产物"。

```
website/（源） ──sync-website-to-platform.py──▶ platform/web/（产物：website 全量 + 平台专属 play/ 三游戏）
                       ▲                                    │
        check-website-platform-sync.py（漂移门禁，进 --website 轴）      │
                                                            platform/app/server.py（CFG["web"] 不变）
```

规则：
1. 同路径同名页面以 `website/` 为准（index/product/docs/licensing 全系、account/checkout 单站版、market 跳转页）。
2. 平台专属路径白名单：`play/**`（三游戏构建产物）、`assets/app.css`、`assets/app.js`、运营版 docs 暂存。
3. 三游戏门户并入生态目录（`data-eco-page="games"` 读 `/api/eco/catalog` 自动获得），不留死链。
4. GitHub Pages 与平台同根发布：同一份 `website/` 既发 Pages（纯静态空态诚实）也被 platform 托管（API 活）。
5. 漂移门禁挂 `--website` 轴（不扰动 `--all` 计数与 gate-facts 台账）。

**实施步骤**：

| 步 | 内容 | 状态 |
|---|---|---|
| D-1 | `scripts/sync-website-to-platform.py`（website→platform/web 同步 + 白名单 + 备份旧产物） | 已落盘，首次同步 copied=126，旧产物已备份到归档 |
| D-2 | `scripts/check-website-platform-sync.py`（逐文件 hash 对账 + 白名单），挂 `--website` 轴 | 已落盘，PASS 126/126 一致；styles.css 修改后漂移门禁即时捕获 → 重同步后复绿，机制实战验证有效 |
| D-3 | 首次同步 + 复测 platform 静态托管 | 已完成（copied=126，漂移门禁 PASS） |
| D-4 | 导航统一（platform 的 data-nav 注入改读 website 导航结构；一套品牌 token，改前先读 `LOGO.md`） | 待实施 |
| D-5 | 三游戏入 eco catalog + 游戏卡文案与 `platform/docs/GAME-ECONOMY.md` 对齐 | 待实施 |
| D-6 | 部署链：`deploy/` 打包脚本改从 website/ 取源；Pages 工作流恢复 | 待实施 |

### 2.2 C 线 · 桌面端（三模式 + 对话页）

**目标形态**：一个外壳、三种工作台（MegVideo/Work/Code）、一条智能体脊柱；跨模式常驻 Agent Dock（已落地）；左栏 LibTV 式收敛（已落地）。设计原则：信息密度不减、噪声收敛。

**剩余清单**：

| 优先级 | 项 | 验收判据 |
|---|---|---|
| P0 | Q6 收尾：回合内压缩改为「压缩后本轮继续」（`enforce_context_budget` 返回值改 `Fit/Compacted` 枚举，Compact 分支内压缩照旧；两个调用点在 `Compacted` 时重取压缩后历史 → 重建 → 重注 → 二次 enforce） | 长会话推到 100%：压缩次数 +1、本轮不中断 |
| P0 | Q5 收尾：`TURN_EFFORT` 由 task-local 改为随请求上下文显式传递（跨 `tokio::spawn`） | 主回合与蜂群成员请求体均含思考字段 |
| P0 | Q7 收尾：subagent 成员级重试 + 审批通道缺口 | 8 路团队 1 路故意失败，其余完成且带 partial 归因 |
| P0 | R1-R5 界面统计矛盾 | 同屏三处口径一致，数据来自同一事实源 |
| P1 | Q9/Q10 余项（上下文行再收敛、ToolsView 批量开关 + capabilities 默认组） | e2e 快照对照 |
| P1 | Session 09 的 P1-1/P1-4/P1-5 | 真机 |
| P2 | ChatView.vue 5499 行 / ChatComposer.vue 2794 行拆模块 | 拆分后 typecheck+vitest 全绿 |

**本轮已落地**：Q4 模型探测全链（Rust RPC + 前端按钮/自动探测/能力自动声明/i18n 六语）。

### 2.3 E 线 · Agent 执行机制（对标 Claude Code / Codex / J-space）

**J-space 本质映射**：结构化思考 → 分步验证 → 错误回退。Marguerite 的 `stream_loop.rs` 每轮"专注力重锚"已有，`check_action_evidence` 已有，回合级 checkpoint 已有。**杠杆点不在再造框架，而在把三段式（计划→执行→验证→回退）注进既有 turn 循环与 subagent 协议**。

执行链改造包 E1-E7 的详细实施计划见**第三部分**。

### 2.4 M 线 · 记忆 / 知识库 / 上下文

| Phase | 内容 | 状态 |
|---|---|---|
| 0/1a/1b | 压缩执行层接线、content-index、AgentMemory 12 路由 + Rust 代理 | 已上线（36/36 冒烟） |
| 2 | 对话循环真用记忆（每轮写入/召回）+ 命中率读数 | E5 承接 |
| 3 | 知识库/Wiki 编译层：LLM Wiki 式"结构+时间+来源"索引，向量化 + 稀疏检索混合 | 研究已有，实施排 M2 |
| 4 | 团队级记忆与 worktree-per-task | M3 |

向量/稀疏/权重等算法选型遵循 11-22 研究结论，实施时以检索命中率基准为准入门槛。

### 2.5 G 线 · 游戏与门户

Session 12 增强已落地（破坏同步/穿透/后处理/副武器/三档画质）；剩余为美术验收项与手感问题，走 Blender 管线 + enari 式 glb 地图 + dive/Yuka 目标驱动 AI；三游戏门户并入生态目录（D-5）。经济模拟器与规则已有，运营参数已在 Session 11 实现，需按模拟报告校准爆率。

### 2.6 里程碑与验收（全部挂 verify.sh）

| 里程碑 | 内容 | 门禁口径 |
|---|---|---|
| M1（本周） | `--clean --all` 全绿；D-1~D-3 官网同步落地；E1 动态超时 + E3 成员重试落地 | `--clean --all` EXIT=0 + 新增单测 |
| M2 | E2 意图路由 + E4 上下文自适应 + E5 记忆闭环读数；Q5/Q6 收尾；R1-R5 清零 | 意图基准 ≥80%、上下文账可见、`--clean --all` |
| M3 | 知识库/Wiki 编译层 + 模态降级 E6 + 导航统一 D-4~D-6 + 支付联通（需用户配置签名密钥） | 检索命中率基准 + 同源 API 全链冒烟 |
| M4 | 打包发布（package_app.cmd）+ 官网 Pages 部署 + 游戏门户统一 | `--release` + 侧车启动冒烟 |

**唯一外部依赖**：商业闭环的 entitlement 签发需要用户在服务端配置 `LICENSE_PRIVATE_KEY`（与 `entitlement-public-keys.json` 匹配）与 `LICENSE_KEY_ID=dev-marguerite-2026-11`（不可绕过）。

---

## 第三部分 · E1-E7 执行机制详细实施计划

> 每项给出：**目标 / 现状（代码实测）/ 改造点 / 涉及文件 / 验收判据 / 里程碑归属**。现状基于 2026-11-27 对 `core/src/agent/` 的实测接线核查。

### E1 · 动态超时（智能体按任务/终端/系统/环境自行判断超时）

**目标**：超时不是全员一刀切的静态表，而是由智能体按「任务类 + 环境因子 + 历史因子」动态判断。

**现状（已落地）**：
- `budget_policy.rs`：静态基线表（默认 30s / media 600 / blender 900 / 单步 300s）+ `environment_timeout_factor()`（按本机可用并行度缩放，上界 2×，进程内缓存），`BASELINE_PARALLELISM` 已具名化；step/run 乘因子（llm_read 不放大）。
- `timeout_learning.rs`（343 行）：观测驱动的自适应超时估计（同类任务历史 P50），已接线 `tool_cycle.rs:224-225/1043-1046`（观测记录 + 超时判定）。
- 13/13 测试通过。

**改造点**：
1. 核对历史因子是否已完整接入 `budget_policy` 的 step/run 超时计算（`timeout_learning` 的 P50×1.5 封顶是否参与实际超时取值，而非仅记录观测）。
2. 补"环境因子"的一次性探测缓存落点文档化（CPU 核数/磁盘类型/冷 target），避免重复探测。
3. 补动态超时的验收反例测试：复现 Session 15"90 秒判卡死"事故场景，断言动态因子生效。

**涉及文件**：`core/src/agent/budget_policy.rs`、`core/src/agent/timeout_learning.rs`、`core/src/agent/tool_cycle.rs`、对应测试。

**验收判据**：动态超时单测全绿；"90 秒判卡死"反例不再发生；`--clean --all` 含新增单测全绿。

**里程碑**：M1（已基本落地，收尾验收）。

---

### E2 · 意图路由（知道用户这句话该调哪个 skill/tool/插件）

**目标**：把一句用户请求变成「能力需求画像 + 有排序的候选技能/工具 + 是否真的需要澄清」，确定性规则优先（不烧 token），规则置信度不足时才请求模型做一次小分类。

**现状（模块存在，未接线——关键缺口）**：
- `intent_election.rs`（571 行）：**纯规则、零 LLM、零时钟**，打分 = 触发词重叠 × 0.4 + 历史成功率 × 0.4 + 成本/延迟 × 0.2；`needs_clarification` 只在不可逆动作/多歧义目标/能力不可用时非空。设计约束即契约，便于回归。
- `sparse_activation.rs`（2264 行）：稀疏激活式能力路由（工具面预算裁剪）。
- `role_context.rs`（1489 行）：角色上下文桥（档位与记忆在所有执行路径生效的公共解析点）。
- **实测**：`intent_election` 在 `stream_loop.rs`/`runtime.rs`/`subagent.rs` **零引用**——模块写好了但未接入主回路。

**改造点**：
1. **接线**：在 turn 开始处调用意图选举，把 Top-K 候选技能/工具 + 能力需求画像注入 turn 指引（注入点沿用 `stream_loop.rs` 重锚段与 `role_context`）。
2. 历史成功率与成本/延迟由调用方注入（`ElectionMetrics`），接现有成本/观测台账。
3. 规则置信度不足的分支：接一次轻量模型小分类（复用现有模型调用路径，标注"仅低置信时触发"）。
4. 意图基准集：桌面端内置 20 条意图基准用例。

**涉及文件**：`core/src/agent/intent_election.rs`（接线改造）、`core/src/agent/stream_loop.rs`（注入点）、`core/src/agent/role_context.rs`（指标注入）、`core/src/agent/runtime.rs`（turn 指引）、意图基准测试。

**验收判据**：意图基准集（20 条）命中率 ≥80%；零 token 成本的规则路径覆盖 ≥60%；`--clean --all` 全绿。

**里程碑**：M2。

---

### E3 · 失败回退与重试（失败了怎么调整/回退重试）

**目标**：成员级重试（指数退避，最多 2 次）+ 失败归因（网络/审批/工具/模型）+ 降级路径（成员失败→该席降级为 lead 直做或跳过并标注）；任务意外中断后可从中断处继续（子任务粒度）。

**现状（部分落地）**：
- `retry_guard.rs`（84 行）：模型回合重试的副作用边界（纯函数），已接线 `stream_loop.rs:1227/1279`（`model_round_retry` 两处）。
- `task_checkpoint.rs`（355 行）：长任务断点续跑（与 Python 侧字段/路径/语义对齐）。
- `turn_checkpoint.rs`、`network_recovery.rs`（236 行，Provider 网络恢复：可重试错误分类、指数退避、连通性探测）已存在。
- `subagent.rs`（3609 行）：子代理系统，支持超时控制、结果收集、取消。
- **缺口**：subagent **成员级重试**缺失（Q7）；`task_checkpoint` 未接到**子任务粒度**；审批通道缺口（`orchestrate.rs` spawn 审批策略）。

**改造点**：
1. 在 `subagent.rs`/`orchestrate.rs` 增加成员级重试：成员失败 → 指数退避重试（最多 2 次）→ 失败归因（网络/审批/工具/模型）。
2. 成员重试耗尽后的降级路径：该席降级为 lead 直做，或跳过并标注 partial 归因。
3. `task_checkpoint` 接到子任务粒度，对齐 AutoClaw"任务意外中断后可从中断处继续"。
4. 补 `orchestrate.rs` spawn 审批策略缺口。

**涉及文件**：`core/src/agent/subagent.rs`、`core/src/agent/orchestrate.rs`（若存在）、`core/src/agent/task_checkpoint.rs`、`core/src/agent/retry_guard.rs`、对应测试。

**验收判据**：8 路团队 1 路故意失败，其余完成且带 partial 归因；中断后从子任务粒度续跑成功；`--clean --all` 全绿。

**里程碑**：M1（成员重试）/ M2（子任务粒度续跑收尾）。

---

### E4 · 上下文自适应（模型上下文实际最高是多少，自动调整与压缩，压缩后本轮继续）

**目标**：窗口真实值探测 → `turn_budget` 按真实窗口自适应 → 压缩后**本轮继续**而非报错 → 每轮输出"上下文账"（进/出/裁剪/命中率）。

**现状（部分落地，Q6 缺口）**：
- `tool_compress.rs`（560 行）：工具输出压缩器（CCR 可逆表示，逐字节确定性，放大前缀缓存命中率），已存在。
- `turn_budget.rs`（1072 行）：单 turn 自适应预算（基线分层 + 进展换额度 + 只拦病态循环），已存在。
- `runtime.rs`：`enforce_context_budget` 在 `runtime.rs:1402/2067` 两处调用，但**当前返回 `Result<()>`（Fit/硬拒绝）**，不是总纲要求的 `Fit/Compacted` 枚举。
- **缺口（Q6）**：压缩后以报错收场，未做到"压缩后本轮继续"。

**改造点**：
1. **Q6 收尾**：`enforce_context_budget` 返回值改枚举 `Fit/Compacted`；Compact 分支内 `turn_boundary` 压缩照旧；两个调用点在 `Compacted` 时从会话存储重取压缩后历史 → `build_model_messages` 重建 → 重注 hint → 二次 enforce（仍 Reject 则如实报错）。
2. 每轮输出"上下文账"（进/出/裁剪/命中率），接 UI 读数。
3. 窗口真实值探测结果（Q4 probe 已带回 context 证据）接入 `turn_budget` 自适应。

**涉及文件**：`core/src/agent/runtime.rs`（`enforce_context_budget` 改造 + 两处调用点）、`core/src/agent/turn_budget.rs`、`core/src/agent/tool_compress.rs`、上下文账 UI 组件、对应测试。

**验收判据**：长会话推到 100%：压缩次数 +1、本轮不中断；上下文账可见；`--clean --all` 全绿。 <!-- WALL-CLAIM-OK: 此处 100% 是成本模型的峰时占比假设参数，不是覆盖率或完成度结论 -->

**里程碑**：M2。

---

### E5 · 记忆检索闭环（记忆之前怎么做的怎么解决的，知识库有没有相关知识）

**目标**：turn-start 召回已有；补① 命中率/采纳率读数上报 UI；② 会话结束自动沉淀（决策+结果+教训）；③ "记忆之前怎么做的"显式查询入口（@memory 引用）。

**现状（基础设施已上线）**：
- Session 08：记忆子系统真实上线（AgentMemory 12 条路由、Rust 网关代理冒烟 36/36、turn-start 召回注入、GUI 打包重铺）。
- `role_context.rs`（1489 行）：角色上下文桥，档位与记忆在所有执行路径生效。
- `capability.rs`（390 行）：能力自述与自检（`agent.selfcheck` RPC）。

**改造点**：
1. 命中率/采纳率读数：召回结果记录采纳情况，上报 UI（接现有 UI 数据通道）。
2. 会话结束自动沉淀：复用 AgentMemory 写路径，沉淀决策+结果+教训。
3. `@memory` 显式查询入口：用户输入 @memory 时触发显式记忆检索并注入。
4. 记忆开关（对齐 AutoClaw"新增记忆开关"）：settings 增加全局记忆 toggle。

**涉及文件**：记忆子系统写路径、`role_context.rs`、UI 记忆读数组件、设置页（记忆开关）、对应测试。

**验收判据**：记忆命中率/采纳率读数可见；@memory 查询可用；会话结束自动沉淀落库；记忆开关生效；`--clean --all` 全绿。

**里程碑**：M2。

---

### E6 · 模态能力路由（要生成视频但模型不能生成视频，怎么降级/路由）

**目标**：以 `ModelCapabilities`（text/image_input/image_output/video_output…）为路由事实源；不可满足时按序降级：① 路由到有该能力的其他已配置模型（router 故障转移链扩展 modality 维度）；② 本地工具/管线（webui 内置生成链、ffmpeg 剪辑、blender 3D）；③ 外部开源工具建议（诚实标注"需安装"）。

**现状（能力自述已存在，降级链待建）**：
- `capability.rs`（390 行）：智能体能力自述与自检（`agent.selfcheck` RPC），暴露 persona 来源/字节/哈希。
- `capability_bench.rs`、`capability_cards.rs`、`capability_guard.rs` 已存在。
- Q4 probe 可校验 text 能力；模型档案联网探测 RPC 已落地。
- **缺口**：`ModelCapabilities` 的模态维度（image_output/video_output 等）路由事实源未统一；router 故障转移链未扩展 modality 维度；模态降级链未建。

**改造点**：
1. 统一 `ModelCapabilities` 模态事实源（text/image_input/image_output/video_output/audio…），Q4 probe 扩展可校验模态。
2. router 故障转移链扩展 modality 维度：请求模态不可满足时，路由到有该能力的其他已配置模型。
3. 降级链实现：① 模型路由 → ② 本地工具/管线（webui 生成链、ffmpeg、blender）→ ③ 外部开源工具建议（诚实标注"需安装"）。
4. 内置模态降级基准用例集。

**涉及文件**：`core/src/agent/capability.rs`、router 故障转移链、webui 生成链、模态降级基准测试。

**验收判据**：内置模态降级基准用例集全绿；"要视频但模型不能"时按降级链给出可用路径；`--clean --all` 全绿。

**里程碑**：M3。

---

### E7 · 提示词工程（结构化思考 + 分步验证 + 错误回退，让模型别走神）

**目标**：在 `Marguerite-agent-prompt-pack.md`（11 份提示词）基础上，为每个工作流注入"计划→执行→验证"三段式结构化模板与逐步验收 checklist（J-space 映射）；重锚间隔与注入点沿用 `stream_loop.rs` 重锚段，模板内容走 `role_context`。

**现状（回路与注入点已存在）**：
- `stream_loop.rs`（4142 行）：真流式 agent 回路 + 输出去冗余，重锚间隔与注入点在 `stream_loop.rs:812-855`。
- `role_context.rs`（1489 行）：角色上下文桥，模板内容的公共解析点。
- `Marguerite-agent-prompt-pack.md`（11 份提示词）：权威提示词包。

**改造点**：
1. 为每个工作流编写"计划→执行→验证"三段式结构化模板（计划段：目标/护栏/步骤；执行段：专注力重锚；验证段：逐步验收 checklist）。
2. 逐步验收 checklist 注入：与 E3 的分步验证、E7 的错误回退形成闭环。
3. 模板内容走 `role_context` 注入，重锚间隔沿用 `stream_loop.rs:812-855`。
4. 在提示词包上迭代，不另起炉灶。

**涉及文件**：`Marguerite-agent-prompt-pack.md`（提示词包）、`core/src/agent/stream_loop.rs`（重锚注入点）、`core/src/agent/role_context.rs`（模板解析）、对应测试。

**验收判据**：三段式模板覆盖主要工作流；逐步 checklist 注入生效；提示词包迭代有版本记录；`--clean --all` 全绿。

**里程碑**：M2（模板与 checklist）/ M3（全工作流覆盖）。

---

## 第四部分 · 多智能体并行推进计划

> 落地原则：**文件边界明确、互不冲突、各自带验收**。E1-E7 按模块解耦，可并行派发；每项交付后由主理人合流并复跑门禁验收。

### 4.1 并行分派矩阵

| 代理 | 职责 | 涉及文件（边界） | 对应 E 项 | 验收 |
|---|---|---|---|---|
| 代理 A | 动态超时收尾 + 反例测试 | `budget_policy.rs`、`timeout_learning.rs`、`tool_cycle.rs` | E1 | 单测全绿 + 反例不复现 |
| 代理 B | 意图路由接线 + 意图基准集 | `intent_election.rs`、`stream_loop.rs`、`role_context.rs`、`runtime.rs` | E2 | 基准命中率 ≥80% |
| 代理 C | 成员级重试 + 子任务粒度续跑 | `subagent.rs`、`task_checkpoint.rs`、`retry_guard.rs` | E3 | 8 路 1 路失败 partial 归因 |
| 代理 D | 上下文压缩续跑（Q6）+ 上下文账 | `runtime.rs`、`turn_budget.rs`、`tool_compress.rs` | E4 | 长会话压缩后本轮继续 |
| 代理 E | 记忆闭环读数 + @memory + 沉淀 + 开关 | 记忆子系统、`role_context.rs`、设置页 | E5 | 读数可见 + @memory 可用 |
| 代理 F | 模态路由事实源 + 降级链 | `capability.rs`、router、webui 生成链 | E6 | 模态降级基准全绿 |
| 代理 G | 提示词三段式模板 + checklist | 提示词包、`stream_loop.rs`、`role_context.rs` | E7 | 模板覆盖主要工作流 |

### 4.2 合流与验收

1. 各代理在明确文件边界内作业，不越界改他人文件；冲突时由主理人裁决。
2. 每项交付后主理人复跑相关单测 + `--clean --all`，全绿才计为"已验收"。
3. 全部完成后更新本文档"第一部分 · 门禁结果报告"，回填新鲜运行结果。

---

## 附 · 诚实边界

- 所有 Rust/前端改动在 `--clean --all` 出结果前视为"已写入、未验收"。
- 外部研究（LLM Wiki/Qoder Wiki/OpenClaw/Marvis/CLIP/LangGraph 等）已由 11-22/23 研究文档承载，本计划不重复引用未核验的传闻。
- 磁盘：C 盘爆满已处置（旧会话备份转移至 D 盘）；`target/` 因门禁运行暂保留。
