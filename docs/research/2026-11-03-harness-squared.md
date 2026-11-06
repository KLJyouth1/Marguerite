# Harness² 机制核查、RRSI 约束与 Marguerite/DSH 差距

> 调研日期：2026-11-03。结论是**可以借鉴机制，不应移植论文收益数字，也不应另起一套自进化内核**。Marguerite 已有 `selfevolve.*`、Trust 锁、编辑预算、隔离子代理和版本台账；真正缺口是候选 bundle、真实双轨迹、可计算对照、任务特化识别与原子生效链。

## 1. 可核性与证据边界

### 1.1 Harness² 论文与代码仓已核实

本机已直接读取 arXiv 摘要页、HTML 全文和作者代码仓，不是仅依据二手转述：

- 标题：**Harness²: Recursive Agent Harnessing for an Open World**。
- 编号与版本：arXiv:2610.14224v1。
- 提交时间：2026-10-09；摘要页 submission history 为 `Fri, 9 Oct 2026 18:34:25 UTC`。[cite:1]
- 全文：[arXiv HTML §2](https://arxiv.org/html/2610.14224v1#S2)，代码：[google-research/harness2](https://github.com/google-research/harness2)。[cite:2][cite:3]
- 代码仓 README 提供无模型凭据的确定性 demo；这只说明官方提供了机制演示入口，**本方案没有据此声称已复现官方 benchmark**。[cite:3]

arXiv 页面标注论文许可为 **CC BY 4.0**。协议原文的关键段落为：[cite:4]

> “You are free to: Share — copy and redistribute the material in any medium or format for any purpose, even commercially. Adapt — remix, transform, and build upon the material for any purpose, even commercially.”

> “Attribution — You must give appropriate credit, provide a link to the license, and indicate if changes were made.”

协议链接：<https://creativecommons.org/licenses/by/4.0/>。代码仓另标 **Apache 2.0**，第三方代码、benchmark 与数据集保留各自上游许可；论文许可和代码许可不能混为一谈。[cite:3]

### 1.2 RRSI 是另一篇论文，不是 Harness² 的内置章节

本方案所需的价值漂移防护来自 **RRSI: Regularized Recursive Self-Improvement of Agent Harnesses**，arXiv:2609.24972；v1 提交于 2026-09-21，v3 修订于 2026-10-04。其 proposer 使用退火编辑预算，selector 使用泄漏审查、噪声门、成本规则和结构剪枝。[cite:5][cite:6]

因此本文把内容分成三类：

1. **Harness² 论文事实**：双层递归、Propose–Probe–Compose、八组件文件面、改进经验库。
2. **RRSI 论文事实**：限制单轮改动量、泄漏/任务特化审查、噪声与成本约束、结构剪枝。
3. **Marguerite 工程决策**：五类不可变白名单、确定性强隔离、可计算公式、评审池、原子切换、CLI 门禁。第三类不是论文原样算法，也不借论文名义保证效果。

### 1.3 数字口径

摘要报告“最高 +11.5 分”等结果属于作者在指定模型、harness、benchmark 与预算下的实验结果。[cite:1] 本次只核实了论文与代码可访问性，**没有复现这些实验，也没有 Marguerite 的真实模型对照数据**。后文所有阈值均为保守工程初值，效果统一标为“待验证”。

## 2. Harness² 机制拆解

### 2.1 优化对象

论文将 Agent 写成 `Model + Harness`，冻结模型参数，只编辑外围 harness。执行 harness 为 \(\mathcal{H}=(c^1,\ldots,c^8)\)，八类组件都挂载为文件，因此改动天然表现为可审 diff：[cite:2]

1. system prompt；
2. guardrails；
3. memory；
4. skills；
5. tool guidance；
6. scripts；
7. subagents；
8. middleware plugin。

每个任务从公共执行 harness \(\mathcal{H}_0\) 开始；任务内可重跑，但模型、环境与任务内的 improvement harness 保持不变。全局层更新的是“以后如何改 harness”的经验库，不是把上一任务高度定制的执行 harness 原样继承下去。[cite:2]

### 2.2 Propose：先拿参考轨迹，再产生两个作用域不同的候选

| 项 | 论文机制 |
|---|---|
| 输入 | 当前任务 \(q_t\)、当前 harness \(\mathcal{H}\)、任务内历史 \(\mathcal{E}\)、改进库 \(\mathcal{R}_t\)，以及当前 harness 的参考执行 \(e^0=(\tau^0,y^0)\) |
| 处理 | 参考轨迹只揭示“当前 harness 如何行动”，不假定其交付物正确；据此编辑组件文件 |
| 输出 | 两个可执行候选：invariant 候选针对规划、工具、上下文、委派等跨域缺陷；domain-specific 候选针对当前领域知识、流程与约束 |
| 防特化约束 | 可复用库组件，但任务事实必须由当前任务证据重新支持 |

关键点是**先执行原始 harness，再让编辑器看真实轨迹**，不是凭空改提示词。[cite:2]

### 2.3 Probe：对照的是行为变化，不是标准答案

| 项 | 论文机制 |
|---|---|
| 输入 | 同一任务、参考 harness 与候选 harness |
| 匹配条件 | 相同模型与环境配置 |
| 输出 | 每个候选的轨迹 \(\tau\) 和交付物 \(y\) |
| 判优信号 | 原始与候选的 **behavioral contrast**：目标缺陷是否减轻、相关行为是否不变、是否出现回归 |

这里没有一个 magically reliable 的正确性分数。论文明确说对照用于后续 Compose，**不验证任务正确性**；执行随机性和共享模型偏差都会限制证据可靠性。[cite:2]

### 2.4 Compose：按证据选择、合并或保守保留

Compose 读取参考执行、候选 harness、候选 diff 和全部任务内证据，可以：

- 合并有证据支持的改动；
- 修订互相冲突的改动；
- 采纳某一个候选；
- 保留当前 harness。

每项决定必须挂到具体观察，而不是“ presumed score gain”。组合后的 harness 还要再执行一次，并把决定与证据写入步骤记录 \(\xi\)。[cite:2]

并行递归在同一轮探索多个 invariant/domain 候选并独立 Compose；顺序递归把上一轮的 harness 与历史带入下一轮。\(k>1\) 时，最终 selector 对匿名交付物做选择，只能返回已有输出，不能新编内容；选中的 harness 标为 \(\mathcal{H}_t^\star\)，星号表示“采纳”，**不表示已证明最优**。[cite:2]

### 2.5 全局层：沉淀“怎么改”的经验，而非继承任务答案

任务结束后，全局层读取完整改进记录 \(\mathcal{D}_t\)：参考轨迹、候选与探针、Compose 决策和最终选择。只有被执行对照支持的经验才进入库；证据不足则不新增经验。[cite:2]

每个库条目包含：

- 被采纳的完整可执行 harness；
- `EXPERIENCE.md`：适用情形、经验教训、支持证据；
- 供后续任务按需检索的索引。

下一任务仍从 \(\mathcal{H}_0\) 开始，仅在 Propose/Probe/Compose 中选择性复用旧组件和经验。模型权重、阶段指令和决策规则固定，库持续演化。这就是第二层递归：**优化改进器所用的知识与经验，而不是自我放宽判定规则**。[cite:2]

## 3. 如何避免过拟合考题，以及它不能避免什么

### 3.1 Harness² 已有的防线

| 防线 | 实际作用 | 边界 |
|---|---|---|
| invariant 与 domain-specific 双作用域提案 | 把通用智能体缺陷与领域适配分开，减少所有改动都挤向任务答案 | 不是数学保证，仍可能生成特化 diff |
| 文件级 diff 与组件校验 | 无效 skill、不可编译脚本、缺失 helper 会被拒绝；一次重试后回退原树 | 只证明结构有效，不证明质量提升 |
| 改进工作目录屏蔽 grader verdict、rubric、score | 降低编辑器直接背评分规则的泄漏风险 | 官方 README 还提醒执行器可能联网看到公开 rubric，评测时必须另配网络限制[cite:3] |
| Compose 可保留原 harness | 证据不支持时允许不改 | 仍受模型判断与轨迹噪声影响 |
| 经验须有执行对照，下一任务从 \(\mathcal{H}_0\) 开始 | 不把单任务定制直接变成全局默认 | 库本身仍会积累错误经验，需要持续管理 |

论文限制章节明确承认：额外执行和编辑会增加成本；无 ground-truth 的行为对照与模型判断**不保证正确，也不保证跨任务迁移**。[cite:2]

### 3.2 RRSI 的正则化做法

RRSI 不缩小“最终可编辑什么”，而是约束搜索如何走：[cite:5]

1. **退火编辑预算**：第 \(t\) 轮最多包含 \(b_t\) 个可独立归因的编辑，
   \[
   b_t=\left\lceil b_{\min}+(b_{\max}-b_{\min})\cdot\frac{1+\cos(\pi t/T)}{2}\right\rceil.
   \]
   早期允许少量协调改动，后期收紧为更易归因的小步修改；它是对更新基数施加类似 \(L_0\) 的约束，不是在优化一个 \(L_0\) 正则目标。
2. **证据台账**：每个候选记录组件、假设、diff、分数变化、成本变化和采纳结果，避免重复测试已证伪机制。
3. **停滞时探索未触及组件**：若连续窗口仍处噪声带，把少量提案预算分给本轮尚未探索的组件。
4. **泄漏/特化审查**：在完整评分前拒绝写入任务名、实体名、任务特定值、答案或 benchmark 专用逻辑的 diff；通用提示或工具说明改进不在此禁令内。
5. **噪声调整门**：先重复测量未修改基线得到噪声带 \(\delta\)，候选须满足 \(\hat S(H')\ge S^\star-\delta\)，避免连续小回归被当成噪声接受。
6. **成本规则**：当 \(\Delta S>\delta\) 时，要求 \(\Delta C\le\beta_0+\beta_1\Delta S\)；增加的推理成本必须由实测收益支付。
7. **结构剪枝**：在固定窗口内没有正贡献的组件成为后续删除候选，避免 harness 只增不减。

Marguerite 应借用“稀疏更新 + 泄漏审查 + 噪声/成本门 + 剪枝”的判定结构，但**五类安全路径不可编辑是比 RRSI 更严格的本地安全决策**，不能为了照搬论文而取消。

## 4. 与本机 DSH 的逐条差异

### 4.1 本机 DSH 证据口径

本机读取的是 `dsh-data/profiles/web/node_modules/@deepseek-ai/` 下已安装的 **0.2.1-rc.5** 包。该目录被 `.gitignore` 排除，不随 Marguerite 仓库发布，所以以下路径只作为本次本机证据坐标，不作为 clone 可打开链接：

- `dsh-agent-loop/package.json:30-39`：主循环通过 peer dependencies 依赖 agent、LLM、scope、session、persistence、projection、system-prompt、tools 和 cordis。
- `dsh-base/package.json:36-131`：base bundle 把主循环、压缩、技能、子代理、沙箱、权限、工作流等拆成独立包。
- `dsh-base/cordis.patch.yml:1-13`：组合单元是 `{id,name,disabled,config}`，按 id 寻址、后写覆盖，行顺序不承担加载语义。
- 同文件 `:27-32`：profile 配置默认热重载，模块 root 需 opt-in。
- `dsh-system-prompt/package.json:1-35`：system prompt 是独立装配注册表，而不是主循环里的一段私有字符串。

“本机已读材料未见某机制”只表示本次证据边界，**不等于断言 DSH 官方仓库没有该机制**。

### 4.2 能指导动手的对比表

| 维度 | DSH 已核形态 | Marguerite 当前形态 | Harness² 多出什么 / 我们缺什么 / 动作 |
|---|---|---|---|
| 包粒度 | 一件事一个包；主循环只经接口依赖其他能力 | Rust 模块 + 原生 trait + JSON/YAML；`harness/` 已有聚合门面 | 不缺“再造插件名”，缺统一候选 bundle 清单。**动作**：用 manifest 描述八组件版本与读取适配，不复制 DSH 包树 |
| 组合边界 | `cordis.patch.yml` 按 id 组合，配置与模块加载分离 | `plugins/patch.rs` 有 patch layer，`PluginSlot` 负责装配；部分 patch 执行器仍是显式未实现 | Harness² 要每次候选都是完整可执行树。**动作**：候选先限声明式 overlay，禁止把未实现 patch 当可执行 harness |
| System prompt | 独立 `dsh-system-prompt` 注册表 | `runtime.rs` 多段 System 装配；`MasterCharter` 在 orchestration 注入 | 论文把 system prompt 当文件候选。**动作**：新增版本化附加段，不改写安全段；以字节 diff 和稳定前缀漂移为证据 |
| 工具/技能 | `dsh-tools`、`dsh-skill*` 独立包 | 工具注册表 + `skills/*.yaml` / `SKILL.md` + 稀疏路由 | 论文同时允许改 tool guidance 与 skills。**动作**：先分“工具说明文本”和“工具执行契约”，后者不进首轮候选 |
| 子代理 | `dsh-subagent` 与 fork/spawn 两种执行器分包 | `SubAgentManager`、orchestration、WorkflowEngine、Harness 隔离层 | 缺“同一任务双轨且副作用完全命名空间化”的证明。**动作**：复用 worktree/隔离预算，新增 Probe 规格与轨迹 schema |
| 工作流 | `dsh-tool-workflow` / `workflow-ptc` / `ptc-runtime-node` 分包 | JSON WorkflowSpec 与 ChainPlan 已存在；schedule runner 主要是提醒投递 | 论文把 scripts 当可编辑执行组件。**动作**：候选只允许沙箱内声明式 workflow；不得借 schedule runner 偷跑未审脚本 |
| 插件/拦截器 | 插件 + 生命周期 + HMR | `Plugin`、`PluginSlot`、五阶段 `HookRunner` 已有 | 中间件既能改进也能拆护栏。**动作**：首轮只允许追加只读观测 hook；PreToolCall 安全 hook 永久不可删改 |
| 改进闭环 | 本次已读包不构成 Propose–Probe–Compose 证据 | `selfevolve.*` 已有信号→诊断→规划→外部评估→审核/版本 | Harness² 多出参考/候选双轨迹与 Compose。**动作**：扩展现有 `selfevolve`，不新建第三套 MetaAgent |
| 评分输入 | DSH 包边界不回答自改进判优 | `EvalOutcome{passed,total,tokens,ms}` 由调用方提供 | 当前缺“分数如何由真实轨迹算出”。**动作**：新增 trace schema 与确定性 score，禁止 RPC 调用方直接填一个分数就当证据 |
| 全局经验 | DSH 的 session/projection 是执行数据层，不等于改进经验库 | 已有多层 memory 与 experience ledger | Harness² 多出“被采纳 harness + 适用条件 + 对照证据”的库。**动作**：新建独立 improvement library，禁止把普通会话记忆当改进经验 |
| 防过拟合 | 插件边界本身不防任务特化 | Trust 锁限制 core/src 与文件/提案数 | RRSI 的泄漏审查、噪声带、成本门尚未形成完整闭环。**动作**：加入特化判定、通用回归集、逐维回归拒绝 |
| 生效与回滚 | profile patch 可覆盖配置 | `MetaLedger` 有 Proposed/Approved/Canary/Live/RolledBack；Git checkpoint 有短期边界 | 台账状态不等于真实文件原子切换。**动作**：版本目录 + 当前版本指针原子替换 + 回读 hash + 上一版回滚 |
| 审计 | 插件各自职责清晰 | `audit.db` 哈希链、`harness.db` 追加台账已存在 | 缺候选 diff、双轨迹摘要、公式分项与审核者关联。**动作**：增加关联 id 和证据路径，不复制敏感正文 |

## 5. 能力上限与落地判断

Harness² 改的是模型外围，不会凭空产生底座模型没有的推理能力、知识、视觉能力或工具执行能力。它能尝试减少提示、工具选择、上下文、编排等脚手架造成的损失；底座模型无法理解的领域推理、无法执行的模态和不存在的外部权限，不会因为递归编辑而出现。

因此：

- “提升 Marguerite X 分”一律是**待验证**，不能引用论文的 +11.5 作为预期收益。
- 第一项可落地切片是 **Probe 轨迹规范 + 不可变白名单 + 确定性打分 + 评审池**，先证明机制会拒绝危险与特化候选。
- 最大风险不是“改不出更好 prompt”，而是**把噪声或 benchmark 特化当收益，并让它获得真实副作用**。
- 全局经验库必须后于双轨迹证据链落地；没有可靠证据时允许空库，不允许为了展示“递归”而写入经验。

## Sources

- [cite:1] [arXiv:2610.14224 — Harness² 摘要、提交日期与作者实验口径](https://arxiv.org/abs/2610.14224)
- [cite:2] [Harness² v1 HTML 全文，§2、附录 D/F/H](https://arxiv.org/html/2610.14224v1)
- [cite:3] [google-research/harness2 — 官方代码仓、demo、许可与联网风险提示](https://github.com/google-research/harness2)
- [cite:4] [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/)
- [cite:5] [arXiv:2609.24972 — RRSI v3 全文，§3 与附录 D](https://arxiv.org/html/2609.24972v3)
- [cite:6] [RRSI 项目页 — proposal/selection regularization 概览](https://regularized-rsi.com/)
