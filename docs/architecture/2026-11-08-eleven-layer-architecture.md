# Marguerite 十一层架构总纲与代码实体审计

日期：2026-11-08  
范围：当前工作树的静态架构审计，不含产品代码改动，不把目标设计写成已实现能力。  
配套文档：人类多人协作的身份、权限、冲突与同步见 [2026-11-07-collaboration-model.md](./2026-11-07-collaboration-model.md)；本文只定义系统分层、生产接线与能力缺口，不重复其数据模型和协作路线。

## 0. 结论与审计口径

在编排层与决策复用层之间增加**配对层**后，架构为十一层加一条治理横轴：

> 交付 → 会话 → 网关与计量 → 编排（Harness²）→ **配对** → 决策复用（HarnessMM）→ 记忆 → 上下文装配 → 工具与沙箱 → 证据与账本 → 评测与赛马。  
> 横向治理：版本、回滚、权限继承。

增加配对层的目的，是把 N 个模型与 M 个智能体的适配从 **N×M 个手工组合**压成 **N 份模型契约 + M 份智能体档案 + 一套求解器**。层数本身不构成能力；只有类型、测试或文档而没有生产消费方的层，明确记为“空壳”，不计入已完成。

### 0.1 分级定义

| 分级 | 判定标准 |
|---|---|
| 已有可用 | 在本文限定的当前产品范围内，生产入口、执行与结果消费链均存在；不代表已经完成目标架构。 |
| 半程 | 有真实生产行为，但缺关键协议、闭环、治理或验证，不能按该层完整能力对外宣称。 |
| 空壳 | 有代码实体、算法或测试，但主执行链没有消费方；或只有结构而没有可见生产效果。 |
| 未建 | 未找到承担该职责的代码实体。 |

### 0.2 总览

| # | 层 | 当前定级 | 一句话结论 |
|---|---|---|---|
| 1 | 交付层 | **已有可用（限本机桌面交付）** | WebUI 资源、Tauri 构建和 Windows 安装包链路真实存在。 |
| 2 | 会话层 | **半程** | 会话幂等落盘可用，恢复抽屉仍未真正恢复执行现场。 |
| 3 | 网关与计量层 | **半程** | 请求和 token 有真实入口与存储，成本、预算和失败记账不闭环。 |
| 4 | 编排层（Harness²） | **半程** | 团队与子 Agent 会真实执行，统一演化提供器仍是假实现。 |
| 5 | 配对层 | **空壳** | 四类纯策略算法存在，但生产路由、请求构造和计量没有消费它。 |
| 6 | 决策复用层（HarnessMM） | **半程** | Bloom 文本路径接入精确复用，校准质量门没有进入同一生产链。 |
| 7 | 记忆层 | **半程** | 默认配置启用 7 类，`tiered` 默认关闭；不是默认 8 类全部有效。 |
| 8 | 上下文装配层 | **半程** | 召回、裁剪和动态注入存在，稳定前缀与跨执行面契约尚未统一。 |
| 9 | 工具与沙箱层 | **半程** | 工具真实执行，隔离明确未随包提供，资源限制仍有占位项。 |
| 10 | 证据与账本层 | **半程** | 哈希链、diff、token、回执与局部回放有生产入口；认证身份、真实成本、分级留存与全链关联仍不足。 |
| 11 | 评测与赛马层 | **半程** | 多策略并行与模型选择存在，统一评分、可复现数据集和统计判定未闭环。 |
| 横轴 | 治理与演化 | **半程** | 局部版本身份、恢复代码和角色枚举存在；权限继承端到端未建。 |

计数是：**1 层已有可用、9 层半程、1 层空壳、0 个整层未建**。这不等于“十一层已完成”，更不等于多人云端、自动配对、质量守恒复用或合规审计已经可用。

### 0.3 证据口径

- 行号来自 **2026-11-08 当前工作树**；工作树存在未提交改动，行号可能随后续编辑漂移。
- “生产接入”要求能从网关、编排或模型调用主链到达；`#[cfg(test)]` 中的调用只证明可测试，不证明已接线。
- 缺口按**协议 / 解析 / 预算 / 计量 / 评测**归类；“无”只表示该层没有新增的主要缺口，不表示既有实现没有 bug。
- 本文没有以历史测试计数代替本次验证；最终文档检查与全量门禁结果随交付单独报告。

## 1. 交付层

**职责边界**：把引擎、侧车和 WebUI 固化为可启动、可安装的桌面产品，不负责会话或编排语义。  
**真实路径**：`gui/src-tauri/`、`webui/`、`scripts/package_app.cmd`。

**定级：已有可用，但结论仅限本机 Windows 桌面交付。**

- 打包脚本物化 WebUI 与侧车资源，并执行 Tauri 构建：[package_app.cmd:103-121](../../scripts/package_app.cmd#L103-L121)。
- MSI/NSIS 产物会检查存在性与非空，而非只调用构建命令：[package_app.cmd:173-217](../../scripts/package_app.cmd#L173-L217)。
- Rust 工具侧另有按 `session_key` 分桶的进程内产物台账，说明“运行产物”与“安装包”不是同一概念：[file_change.rs:170-195](../../core/src/tools/file_change.rs#L170-L195)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 安装包内引擎、侧车、WebUI 的统一兼容性契约与迁移失败协议。 |
| 解析 | 无本层新增主要缺口。 |
| 预算 | 安装体积、启动耗时和侧车资源上限尚未形成同一交付预算。 |
| 计量 | 启动成功率、升级失败率和资源占用未接入统一交付台账。 |
| 评测 | 本文证据只能支撑 Windows 本机范围；其他 OS、离线升级与多人发布不能据此宣称。 |

## 2. 会话层

**职责边界**：保存会话身份、消息与恢复锚点，并向编排提供可续接的执行上下文。  
**真实路径**：`core/src/persistence/session.rs`、`core/src/gateway/sessions.rs`、`webui/src/components/sessions/SessionInspectDrawer.vue`。

**定级：半程。**

- 会话持久化包含幂等保存逻辑，不是纯内存结构：[session.rs:984-1059](../../core/src/persistence/session.rs#L984-L1059)。
- 检查抽屉中的 resume 当前只显示提示，不能证明执行状态已恢复：[SessionInspectDrawer.vue:284-295](../../webui/src/components/sessions/SessionInspectDrawer.vue#L284-L295)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 统一的会话快照版本、恢复点、租约和跨端续传协议。 |
| 解析 | 快照到运行时消息、工具状态和 pending approval 的完整重建。 |
| 预算 | 会话历史、快照与回放缓冲的统一容量和保留预算。 |
| 计量 | resume 成功率、恢复耗时与断点漂移未形成指标。 |
| 评测 | 缺“中断—重连—恢复—继续执行”的跨进程验收矩阵。 |

## 3. 网关与计量层

**职责边界**：作为唯一执行入口实施鉴权、路由和事件分发，并把每次调用的用量与成本归因到稳定主体。  
**真实路径**：`core/src/gateway/`、`core/src/usage/mod.rs`、`core/src/model/tier.rs`。

**定级：半程。**

- usage 持久记录已有 `run_id/session/model` 与 token 列：[usage/mod.rs:80-99](../../core/src/usage/mod.rs#L80-L99)。
- 配额耗尽后仍可能选择 Turbo，说明预算约束没有成为硬裁决：[tier.rs:436-449](../../core/src/model/tier.rs#L436-L449)。
- 台账不可用时仍可把调用标成 complete，记账失败与业务完成没有清晰分离：[usage/mod.rs:1461-1467](../../core/src/usage/mod.rs#L1461-L1467)。
- 成本存在静态估算路径，不等于供应商真实账单：[usage/mod.rs:1614-1705](../../core/src/usage/mod.rs#L1614-L1705)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 调用、重试、降级、记账失败的统一状态机及幂等键。 |
| 解析 | 供应商 usage、 reasoning token、缓存 token 与账单汇率的规范化。 |
| 预算 | 组织—项目—任务—配对四级硬上限，以及耗尽后的可见降级。 |
| 计量 | 真实成本、失败调用、重试和缓存节省；`agent×model` 归属见配对层。 |
| 评测 | 用量丢失、重复回调、超支与价格变化的故障注入测试。 |

## 4. 编排层（Harness²）

**职责边界**：把目标拆成主 Agent、子 Agent、专家与团队的受控执行图，并管理并行、回流和生命周期。  
**真实路径**：`core/src/agent/team.rs`、`core/src/orchestration/mod.rs`、`core/src/harness/`、`core/src/harness_evo/`（**注意**：`harness_evo` 已被 git 跟踪但 `core/src/lib.rs` **没有** `mod harness_evo` 声明——2026-12-07 实测 `lib.rs` 模块表只有 `pub mod harness;`——所以它**不在构建产物内**，不参与编译、测试与运行；见下方第 3 条）。

**定级：半程。**

- 团队路径会真实 spawn 成员，而非仅展示编队配置：[team.rs:441-480](../../core/src/agent/team.rs#L441-L480)。
- 编排器有并行子 Agent 执行路径：[orchestration/mod.rs:3214-3245](../../core/src/orchestration/mod.rs#L3214-L3245)。
- `harness_evo` **根本不在构建内**：`core/src/lib.rs` 无 `mod harness_evo` 声明（2026-12-07 实测），因此它没有运行期行为可谈。此前此处写「provider 仍是假实现」低估了缺口——假实现至少还会被调用，而它从未被编译；引用它做演化实验能力判断前必须先确认接线状态：[harness_evo/mod.rs:2-12](../../core/src/harness_evo/mod.rs#L2-L12)。
- worktree 隔离默认未开启，不能把所有并行执行都描述为文件级隔离：[harness/mod.rs:99-118](../../core/src/harness/mod.rs#L99-L118)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 跨主 Agent、子 Agent、团队和蜂群的统一任务租约、取消、恢复与结果协议。 |
| 解析 | 异构执行结果到统一 `Task/Run/Artifact/Decision` 的规范化。 |
| 预算 | 全编排图的 token、成本、并发、深度、墙钟时间联合预算。 |
| 计量 | 每个节点的等待、执行、重试、回流与失败成本归属。 |
| 评测 | 真实 provider 下的团队质量、蜂群扩展曲线和故障恢复对照。 |

## 5. 配对层

**职责边界**：用显式能力契约和约束求解，把每个智能体分配到一个确定的模型、思考档、工具方言和缓存身份，并显式处理降级。  
**真实路径**：`core/src/model/pairing.rs`、`core/src/model/capability_contract.rs`。

**定级：空壳。** 空壳不是“没有代码”，而是**算法存在、生产无消费方**。模块自身明确不改写 `ModelRouter`，上层必须显式消费分配：[pairing.rs:1-8](../../core/src/model/pairing.rs#L1-L8)。当前 LLM 请求仍直接组装并发送工具等字段，未经过配对分配：[llm.rs:1310-1323](../../core/src/model/llm.rs#L1310-L1323)、[llm.rs:1417-1430](../../core/src/model/llm.rs#L1417-L1430)。

| 必答能力 | 已有代码实体 | 定级与缺口 |
|---|---|---|
| 能力契约 | 思考协议、档位、上下文与缓存声明集中在 `ModelCapabilityContract`：[capability_contract.rs:9-17](../../core/src/model/capability_contract.rs#L9-L17)；只有显式声明才映射请求字段：[capability_contract.rs:95-117](../../core/src/model/capability_contract.rs#L95-L117)。 | **协议半程**：任务适配、工具集合与相对成本需由适配层补入候选，不在基础契约内：[pairing.rs:66-77](../../core/src/model/pairing.rs#L66-L77)。生产请求已消费能力契约，但不消费 `pairing::Allocation`；任务、工具和成本档案仍未进入生产配对。 |
| 约束求解 | `resolve` 排除不合格候选，按任务专用性、成本与稳定标识排序，返回确定分配：[pairing.rs:401-500](../../core/src/model/pairing.rs#L401-L500)。理由链含输入、排除、选择和备选原因。 | **解析空壳（生产）**：纯函数可解，但没有从真实 Agent 注册表、模型目录、任务预算生成约束的适配器，也未把理由链接到 RPC/UI。 |
| 降级阶梯 | 故障分为失败、超时、配额耗尽，候选解析保留 fallbacks；模块要求调用方显式执行 degrade：[pairing.rs:203-235](../../core/src/model/pairing.rs#L203-L235)、[pairing.rs:483-500](../../core/src/model/pairing.rs#L483-L500)。 | **协议空壳（生产）**：没有生产重试器消费降级结果，也没有把每次退化事件展示到会话和账本，故“退的过程可见”尚未成立。 |
| 配对级计量 | 复合键为 `PairKey { agent_id, model }`，统计 calls/success/tokens：[pairing.rs:503-564](../../core/src/model/pairing.rs#L503-L564)。 | **计量空壳**：仅为进程内内核，代码注释明确持久化与 RPC 不在当前闭环；生产 usage 也未按该复合键落账。 |

| 缺口类别 | 要达到“已有可用”必须补齐 |
|---|---|
| 协议 | 版本化模型档案与 Agent 档案；请求构造只接受 `Allocation`，禁止旁路猜测能力。 |
| 解析 | 真实注册表到 `PairingConstraints` 的适配、错误分类与 `ResolvedAssignment` 消费。 |
| 预算 | 把金额/速率上限从相对 `CostTier` 扩展为可结算约束，同时保留未知价格不可伪造精确金额的边界。 |
| 计量 | 持久化 `agent_id × model × run_id` 的 token、真实成本、缓存、时延、成功率与降级原因，并提供 RPC/UI。 |
| 评测 | 对 N×M 组合做契约测试、禁止字段快照、故障阶梯和缓存身份一致性测试；证明新增模型只需新增一份档案。 |

**边界结论**：现在不能宣称“登记一次模型即可自动适配全部智能体”。能说的只有：仓库已有把组合适配收敛到纯策略求解器的代码内核，但尚未成为运行时架构。

## 6. 决策复用层（HarnessMM）

**职责边界**：把已验证的模型决策以精确身份和校验条件复用，避免对相同输入重复推理，同时阻止不合格缓存扩散。  
**真实路径**：`core/src/harness/edg.rs`、`core/src/model/ensemble.rs`、`core/src/orchestration/mod.rs`、`core/src/harness/quality_gate.rs`。

**定级：半程，不再是空壳。**

- 生产编排会打开 EDG/usage 存储并创建控制器：[orchestration/mod.rs:2732-2754](../../core/src/orchestration/mod.rs#L2732-L2754)。
- Bloom 文本路径把控制器注入 orchestrator：[orchestration/mod.rs:2794-2819](../../core/src/orchestration/mod.rs#L2794-L2819)。
- `try_reuse` 命中后返回决策，未命中执行原生推理并在成功后记录：[ensemble.rs:244-323](../../core/src/model/ensemble.rs#L244-L323)。
- EDG 复用链包含 lookup、guard/receipt 校验和 decision audit，不是简单 KV 读取：[edg.rs:633-781](../../core/src/harness/edg.rs#L633-L781)。
- 可复用记录不是无条件产生：控制器读取 `current_run`，Verified 记录要求非空 usage 事件对账；缺对账会降为 RecommendOnly：[orchestration/mod.rs:2747-2752](../../core/src/orchestration/mod.rs#L2747-L2752)、[edg.rs:573-629](../../core/src/harness/edg.rs#L573-L629)。因此不能把普通聊天轮次都视为可命中 Bloom 复用。
- 但 `evaluate_with_calibration` 目前只在测试消费，不能把校准质量门说成同一生产链的强制步骤：[quality_gate.rs:494-516](../../core/src/harness/quality_gate.rs#L494-L516)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 全模型/工具/Agent 共用的决策键、失效规则、复用 receipt 与撤回传播协议。 |
| 解析 | 非文本、多轮、工具轨迹的结构化规范化；语义近似不能冒充精确复用。 |
| 预算 | 复用节省与原推理成本对账、存储上限、验证成本上限。 |
| 计量 | 命中率、误复用率、撤回传播、节省 token/金额与校验开销的生产指标。 |
| 评测 | 校准门生产接线，以及模型版本、prompt、工具方言、权限变化时的负例矩阵。 |

## 7. 记忆层

**职责边界**：按会话、项目与经验类型持久保存并召回信息，受楼层开关和注入预算控制，不把记忆本身当作已验证事实。  
**真实路径**：`core/src/memory/`、`core/src/persistence/config.rs`、`core/src/gateway/chat.rs`。

**定级：半程。默认是 7 类启用 + `tiered` 关闭，不是默认 8 类全部有效。**

### 7.1 默认有效楼层核查

默认七项开关均为 true：[layers.rs:90-100](../../core/src/memory/layers.rs#L90-L100)；运行时第八项直接读取 `cfg.memory.tiered_enabled`：[layers.rs:125-136](../../core/src/memory/layers.rs#L125-L136)，而后者默认 false：[config.rs:238-249](../../core/src/persistence/config.rs#L238-L249)。

| 楼层 | 默认 | 存储/来源与生产消费证据 |
|---|---|---|
| sensory | 开，锁定 | 当前会话历史；来源见 [context/session.rs:52-77](../../core/src/context/session.rs#L52-L77)，主网关生成并注入历史消息见 [chat.rs:2559-2600](../../core/src/gateway/chat.rs#L2559-L2600)、[chat.rs:4011-4013](../../core/src/gateway/chat.rs#L4011-L4013)。 |
| short_term | 开 | FTS 快照/摘要，检索实现见 [short_term.rs:533-570](../../core/src/memory/short_term.rs#L533-L570)，主网关检索见 [chat.rs:2286-2315](../../core/src/gateway/chat.rs#L2286-L2315)。 |
| long_term | 开 | 向量长期池，存储见 [long_term.rs:195-219](../../core/src/memory/long_term.rs#L195-L219)，与短期共用主网关检索分支：[chat.rs:2286-2315](../../core/src/gateway/chat.rs#L2286-L2315)。 |
| recall | 开 | user/project/feedback/auto 持久记忆，类别见 [recall.rs:24-54](../../core/src/memory/recall.rs#L24-L54)，主网关分类召回见 [chat.rs:2319-2338](../../core/src/gateway/chat.rs#L2319-L2338)。 |
| cross_project | 开 | 跨项目经验，实现见 [cross_project.rs:34-45](../../core/src/memory/cross_project.rs#L34-L45)，主网关召回见 [chat.rs:2269-2285](../../core/src/gateway/chat.rs#L2269-L2285)。 |
| behavior | 开 | 当前会话动作台账，实现见 [behavior.rs:21-65](../../core/src/memory/behavior.rs#L21-L65)，主网关按 session 过滤并限量注入见 [chat.rs:2372-2385](../../core/src/gateway/chat.rs#L2372-L2385)。 |
| experience | 开 | 踩坑/决策/模式台账，实现见 [experience.rs:28-43](../../core/src/memory/experience.rs#L28-L43)、[experience.rs:175-207](../../core/src/memory/experience.rs#L175-L207)，主网关检索见 [chat.rs:2340-2370](../../core/src/gateway/chat.rs#L2340-L2370)。 |
| tiered | **关** | `memory::inject` 仅在该开关打开时召回：[chat.rs:2253-2264](../../core/src/gateway/chat.rs#L2253-L2264)。开启后是可选第八类，不计入默认有效数。 |

召回结果会按预算裁剪，并记录每层 hits/kept：[chat.rs:2410-2428](../../core/src/gateway/chat.rs#L2410-L2428)。这证明“开关控制检索”已经接入主网关；不证明每条记忆都正确、团队共享已治理或每次都有命中。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 个人/项目/组织作用域、晋升、审批、tombstone、撤回传播与派生缓存失效；人类协作设计见配套文档。 |
| 解析 | 冲突事实、过期事实、来源优先级与引用定位的统一解析。 |
| 预算 | 除 prompt token 外，还缺各层存储、召回时延、写入放大和保留期联合预算。 |
| 计量 | 默认七类的独立命中率、采用率、错误记忆率与撤回时延未形成长期账本。 |
| 评测 | 跨项目串味、错误晋升、撤回后不再命中、权限变化后的负例与回归测试。 |

## 8. 上下文装配层

**职责边界**：把指令、历史、记忆、工具状态和决策证据组装成有优先级、有预算且可解释的模型输入。  
**真实路径**：`core/src/agent/runtime.rs`、`core/src/gateway/chat.rs`、`core/src/context/`。

**定级：半程。**

- 运行时在历史消息之后动态注入记忆，不是无条件构造固定稳定前缀：[runtime.rs:808-876](../../core/src/agent/runtime.rs#L808-L876)。
- 主网关按层裁剪并生成 System 消息：[chat.rs:2410-2442](../../core/src/gateway/chat.rs#L2410-L2442)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 跨 CLI/TUI/Web/子 Agent 的统一上下文块 schema、来源、优先级和失效语义。 |
| 解析 | 稳定前缀、动态块、工具结果和决策复用键的一致规范化；避免同一内容多种序列化。 |
| 预算 | 系统指令、历史、各记忆层、工具结果和输出的端到端分配与抢占策略。 |
| 计量 | 每类上下文的 token、缓存命中、裁剪损失和最终请求指纹。 |
| 评测 | 长上下文遗忘、错误优先级、缓存破坏与模型方言差异的 golden 测试。 |

## 9. 工具与沙箱层

**职责边界**：把模型意图转换为受权限、参数和资源约束的工具调用，并在明确隔离边界内执行。  
**真实路径**：`core/src/tools/`、`core/src/sandbox/`、`core/src/gateway/sandbox.rs`。

**定级：半程。**

- 网关明确报告隔离 `not_bundled`，因此不能把本机工具执行说成已提供完整沙箱：[sandbox.rs:70-87](../../core/src/gateway/sandbox.rs#L70-L87)。
- Web 工具默认仍走 legacy 路径：[web.rs:166-205](../../core/src/tools/builtin/web.rs#L166-L205)。
- `max_children` 仍是占位，不应计为已实施的进程树预算：[sandbox/mod.rs:59-65](../../core/src/sandbox/mod.rs#L59-L65)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 跨 provider 工具方言、审批、取消、超时、幂等与结构化错误的统一契约。 |
| 解析 | 参数校验、流式增量、非文本结果与副作用结果的统一解析和大小限制。 |
| 预算 | 进程树、CPU、内存、磁盘、网络和墙钟时间的硬限制；补掉 `max_children` 占位。 |
| 计量 | 每次调用的资源、时延、重试、审批与副作用成本关联到 run/pair。 |
| 评测 | 逃逸、 symlink、路径穿越、进程泄漏、恶意输出与断网降级的可重复测试。 |

## 10. 证据与账本层

**职责边界**：以可校验、可归因、可留存的记录连接人/Agent、任务、调用、文件与产物，使执行能够复核而非只能观看。  
**真实路径**：`core/src/audit_store/`、`core/src/events/product.rs`、`core/src/persistence/activity_store.rs`、`core/src/usage/mod.rs`、`core/src/gateway/task_receipt.rs`。

**定级：半程。**

- 审计存储有 append-only 与哈希链实现：[audit_store/mod.rs:87-196](../../core/src/audit_store/mod.rs#L87-L196)。
- 产品事件的 actor 仍是 session 维度，不等于认证自然人：[product.rs:227-258](../../core/src/events/product.rs#L227-L258)。
- 活动存储超过 8 MiB 后裁至最近 2000 行，并存在忽略写错误的路径，不满足完整合规账本：[activity_store.rs:47-50](../../core/src/persistence/activity_store.rs#L47-L50)、[activity_store.rs:102-124](../../core/src/persistence/activity_store.rs#L102-L124)、[activity_store.rs:202-219](../../core/src/persistence/activity_store.rs#L202-L219)。
- usage trace 的 `member_id/call_id` 等归因只进入实时事件，不能当作已持久化的组织账本：[usage/mod.rs:53-75](../../core/src/usage/mod.rs#L53-L75)、[usage/mod.rs:1163-1209](../../core/src/usage/mod.rs#L1163-L1209)。
- 任务回执按 session 与时间窗聚合，能支撑局部复核，但不是跨端不可抵赖重放：[task_receipt.rs:142-188](../../core/src/gateway/task_receipt.rs#L142-L188)。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 全局 `trace_id/run_id`、认证 actor、配对分配、审批、工具副作用、不可变产物版本的统一事件契约。 |
| 解析 | 异构审计、活动、usage 与回执的确定性联接；缺字段必须显式 unknown，不能补猜。 |
| 预算 | 分级保留、冷热存储、哈希链检查点和隐私删除/保全策略，替代超阈值后裁至最近 2000 行的单一策略。 |
| 计量 | 供应商真实成本、失败/重试/降级、缓存节省与 `agent×model` 复合归因的持久化。 |
| 评测 | 写盘失败、进程崩溃、乱序事件、篡改、裁剪和撤回场景的恢复与重放测试。 |

### 10.1 2026-11-19 复核：能力边界（能支撑 / 不能支撑）

本节只登记能从生产调用链或库层实现复核的能力；没有因为“代码存在”就上调定级。

| 能力 | 能否支撑 | 证据与边界 |
|---|---|---|
| 本机 append-only 审计库与 SHA-256 哈希链 | **能** | 独立 `audit.db`，逐行 `prev_hash/hash`，并有禁 UPDATE/DELETE 触发器：[audit_store/mod.rs:87-105](../../core/src/audit_store/mod.rs#L87-L105)、[audit_store/mod.rs:123-197](../../core/src/audit_store/mod.rs#L123-L197)。哈希链校验 `verify_chain` 仅在库层与测试调用，未发现 RPC 入口。 |
| 审计生产写入 | **能（限已接入事件类）** | 产品事件总线同源落盘、计划并行依赖审计、网关 WS 拒绝、节点事件：[events/product.rs:227-259](../../core/src/events/product.rs#L227-L259)、[plan/mod.rs:599-607](../../core/src/plan/mod.rs#L599-L607)、[server.rs:1419-1432](../../core/src/gateway/server.rs#L1419-L1432)、[node/mod.rs:573-577](../../core/src/node/mod.rs#L573-L577)。CSV 导出仍标 `#[cfg(test)]`，不是生产能力：[audit_store/mod.rs:14-16](../../core/src/audit_store/mod.rs#L14-L16)。 |
| 文件 diff 台账 | **能（有界）** | 按会话追加 `before/after`；超过 8 MiB 裁剪到最近 2000 行，裁剪失败被忽略：[activity_store.rs:47-50](../../core/src/persistence/activity_store.rs#L47-L50)、[activity_store.rs:89-125](../../core/src/persistence/activity_store.rs#L89-L125)。 |
| token 台账 | **能（按 session/model/run）** | `usage_events` 持久化 `run_id/session/model/tokens/cache/latency`；`member_id/call_id` 只在实时 trace，不落表：[usage/mod.rs:55-68](../../core/src/usage/mod.rs#L55-L68)、[usage/mod.rs:84-97](../../core/src/usage/mod.rs#L84-L97)。 |
| 任务回执 | **能（按会话/时间窗）** | `task.receipt` 聚合改动、产物、验证命令与 token，RPC 已注册；它是局部复核，不是跨端签名回执：[task_receipt.rs:142-189](../../core/src/gateway/task_receipt.rs#L142-L189)、[methods.rs:2891](../../core/src/gateway/methods.rs#L2891)。 |
| harness 台账确定性回放摘要 | **能（限 run 内 items）** | SHA-256 over `seq/type/name/status/tokens_in/tokens_out/elapsed_ms` 按 id 升序串接，时间戳不入摘要；经 `harness.ledger.replay` 暴露：[ledger.rs:680-719](../../core/src/harness/ledger.rs#L680-L719)、[harness_rpc.rs:291-299](../../core/src/gateway/harness_rpc.rs#L291-L299)。 |
| 工件机械重放 | **能（限 sha256 复读）** | 独立复核按工件路径重读并重算 sha256，生产入口在团队复核桥：[independent_review.rs:251-299](../../core/src/governance/independent_review.rs#L251-L299)、[team/bridge.rs:656](../../core/src/team/bridge.rs#L656)。 |
| 反事实回放 | **能（限 harness 台账场景）** | `tactics.replay` 把一次真实运行折算成场景做对照：[tactics_rpc.rs:96-165](../../core/src/gateway/tactics_rpc.rs#L96-L165)。 |
| 完整合规审计 | **不能** | actor 是 session 字符串而非认证自然人；无外部 WORM/时间戳锚、无分级保留与检查点；[product.rs:248-259](../../core/src/events/product.rs#L248-L259)。 |
| 真实成本结算 | **不能** | `nativeBilling.status=unavailable`、`costSource=Marguerite_estimate`，单价来自静态表而非供应商账单：[usage/mod.rs:524-529](../../core/src/usage/mod.rs#L524-L529)、[usage/mod.rs:586](../../core/src/usage/mod.rs#L586)、[usage/mod.rs:818](../../core/src/usage/mod.rs#L818)。 |
| 全链确定性重放 | **不能** | 无统一 `trace_id` 贯穿 audit/usage/activity/harness/产物；现有 replay 只覆盖 run items 摘要、工件 sha256 与 tactics 场景，不重演工具副作用、网络与审批。 |
| 人/团队归因与撤回 | **不能** | `member_id/call_id` 未持久化；无组织→项目→会话的继承账本，也无隐私删除与撤回传播协议。 |

**结论**：第 10 层仍是**半程**。可以讲“本机审计哈希链 + 局部 diff/token/回执 + 局部回放”；不能讲“完整合规审计、真实成本结算、全链确定性重放、自然人/团队归因”。按“不计交付层”的口述编号，本节即第 9 层证据账本。

## 11. 评测与赛马层

**职责边界**：在相同任务、预算和证据标准下比较模型、配对与编排策略，并给出可复现的质量判定。  
**真实路径**：`core/src/agent/multi_strategy.rs`、`core/src/harness_evo/`（**未编译**：`lib.rs` 无 `mod harness_evo` 声明，2026-12-07 实测；把它计入评测层的真实能力会误判）、`webui/src/views/EvolveView.vue`。

**定级：半程。**

- 多策略会真实并行执行，并使用 LLM selector：[multi_strategy.rs:83-190](../../core/src/agent/multi_strategy.rs#L83-L190)。
- 当前选择路径没有统一任务分数，因此“selector 选中”不等于“统计上更优”。
- 演化界面仍需手工粘贴 JSON：[EvolveView.vue:117-136](../../webui/src/views/EvolveView.vue#L117-L136)；假 provider 证据见编排层，不重复展开。

| 缺口类别 | 缺什么 |
|---|---|
| 协议 | 数据集版本、任务 seed、配对分配、预算、评分器和工件引用的统一赛题协议。 |
| 解析 | 不同输出格式、工具轨迹与部分失败的规范化评分输入。 |
| 预算 | 同成本、同时延或同 token 的可选约束，以及全赛程总预算。 |
| 计量 | 质量、成本、时延、成功率、方差、缓存与降级的联合记录。 |
| 评测 | 固定 golden 集、重复试验、置信区间/显著性、人工复核与线上回归门禁。 |

## 12. 横向治理：版本、回滚、权限继承

**职责边界**：治理上述十一层的配置、身份、权限与变更生命周期，而不是再新增一条旁路执行链。  
**真实路径**：`core/src/harness/decision_guard.rs`、`core/src/session/rollback.rs`、`core/src/rbac/`、`server/app/multitenant/`。

**定级：半程；其中“权限继承”端到端未建。**

| 治理项 | 已有证据 | 定级与缺口 |
|---|---|---|
| 版本 | 配对结果要求完整 `ModelIdentity`，不完整会拒绝分配：[pairing.rs:381-398](../../core/src/model/pairing.rs#L381-L398)。 | **半程**：模型缓存身份有内核；缺配置、记忆、工具、EDG、赛题与 WebUI 的统一版本图和兼容策略。 |
| 回滚 | 会话恢复实现存在：[rollback.rs:223-305](../../core/src/session/rollback.rs#L223-L305)。 | **半程**：`enable_safety_net` 未找到生产消费证据，不能宣称所有执行默认受安全网保护；配置、记忆和 EDG 撤回也未统一。 |
| 权限继承 | core `Actor` 是调用方自报：[roles.rs:28-49](../../core/src/rbac/roles.rs#L28-L49)；server 有 mt 角色资源检查：[resources.py:11-44](../../server/app/multitenant/resources.py#L11-L44)。 | **未建（端到端）**：server 身份未接到 core 主执行面，本次未找到组织→项目→会话→任务→工具→记忆继承、收窄与撤权的端到端生产接线证据。具体目标矩阵见配套协作文档。 |

治理的共同缺口是：**协议**上缺统一主体与版本图，**解析**上缺旧配置/事件迁移，**预算**上缺管理员可继承的额度边界，**计量**上缺谁变更、谁批准、谁承担成本，**评测**上缺回滚与撤权后的跨层负例。

## 13. 多出来的三层，能否对外讲

这里按原始问题中的编号回答：**决策复用、记忆、证据账本**；在新十一层顺序中分别对应第 **6、7、10** 层。

| 层 | 实现支撑是否成立 | 现在可以对外讲 | 还不能对外讲 | 升级表述前必须补齐 |
|---|---|---|---|---|
| 决策复用 | **成立，但仅限受 run/usage 等条件约束的 Bloom 文本精确复用子链。** 有生产打开/注入、lookup、guard 和 audit，不能再说空壳。 | “已在特定文本推理路径接入带校验与审计的精确决策复用；命中受运行与用量对账条件约束。” | “HarnessMM 已完整实现”“所有模型和 Agent 都能安全复用”“校准质量守恒已上线”。 | 校准门生产强制接线；统一身份/失效/撤回；非文本与工具轨迹；误复用负例和真实节省账本。 |
| 记忆 | **成立，但默认有效数是 7 类，tiered 是可选第 8 类。** | “主网关默认接入 7 类记忆/历史来源，具有分层开关、检索和注入预算；分层稀疏检索可单独开启。” | “默认 8 层全部生效”“记忆已被验证为事实”“个人/项目/团队治理与撤回已闭环”。 | 团队作用域和撤回协议；来源与冲突解析；按层效果、错误率、串味和撤回的持续评测。 |
| 证据账本 | **有局部实现支撑，但完整证据账本对外命题目前撑不住。** | “已有本机审计哈希链、部分文件 diff、token 台账、session 时间窗任务回执，以及 harness run 摘要与工件 sha256 的局部机械重放。” | “完整合规审计”“任意任务全链确定性重放”“真实成本已结算”“可归因到自然人与团队”。 | 认证 actor 与统一 trace；可审计的分级留存与防静默裁剪；真实成本与配对归因；写失败语义；崩溃、篡改和全链重放验收。 |

**总判断**：三层都不是纯 PPT；决策复用和记忆可以带限定词对外讲，证据账本只能讲“局部证据能力”，不能讲“完整账本”。如果去掉限定词，**三者都撑不住完整平台级宣称**。

配对层则是另一种情况：它的算法比“只有文档”更进一步，但生产消费方缺失使其仍为**空壳**。在接通路由、请求、降级、计量和 UI 之前，不能把“N×M 压回 N+M”写成已经交付的运行时能力，只能写成有代码内核支撑的目标架构。
