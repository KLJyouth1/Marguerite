# Marguerite 长任务、记忆与评测方法扫描

- 日期：2026-11-07
- 范围：长任务可靠性、记忆与上下文工程、智能体评测方法论、可复现实验。
- 证据口径：共保留 20 项原始论文或官方工程文章；均读取全文中的方法、实验及相关附录，不以摘要推断实验细节。数字均为原文自报，未由本次扫描复跑。
- 边界：只做方法与评测协议对照，不重复模型能力排名或工具/技能能力矩阵；不修改产品代码，不提交。

## 结论摘要

1. **长任务首先需要“终态与副作用的同一份可恢复事实”，不是更多重试。** Resume Contract 与 RIFL 共同指向：稳定操作 ID、共享存储中的原子认领、操作结果与状态变更原子提交、重试读取原终态。Marguerite 当前诊断中的后台早退永久 `running`、四套状态分叉和过早 `executed:true`，与这两条原则直接冲突。[cite:1][cite:2]
2. **`partial` 不能只由“完成了几步”推导。** Saga 说明部分执行可能已对外可见，补偿也不是恢复旧快照。执行进度、验收结论、补偿进度应是三个正交维度；否则“全部步骤完成但验收失败”和“中途异常但有部分产物”会挤在一个含义不清的状态里。[cite:3]
3. **本地指标最强的是证据诚实，最弱的是全集分母与归因。** 失败、超时留在执行分母、无模型时 Token 置空、恢复前后写集合去重，都比常见自评严格；但未运行任务不进入分母会形成 `7/7=100%` 与全集 `7/13` 并存，未判定工具调用又被排除，弱于 SWE-bench 的“缺测试即失败”。[cite:6][cite:13]
4. **当前 `tool_wrong` 是执行失败的同义反复，不是“工具选错”。** `run.py` 把任何 `failed/timeout/interrupted` 都归入 `tool_wrong`，所以它与执行成功率下降重复；`model_decision` 在当前 runner 中没有赋值路径。四分类需要从“事件状态”改成“首个可证分歧点”的归因。
5. **小样本不能靠一个漂亮百分比。** 5–13 个任务可以报告冻结集合上的原始结果、效应量和区间，但不能据此宣称普遍胜出。重复运行方差与任务抽样方差要分开，开发集、冻结测试集和外部新任务要分开。[cite:16][cite:17][cite:18][cite:19][cite:20]

## 1. 长任务可靠性

### 1.1 Resume Means Resume: A Machine-Checked Conformance Contract for Checkpoint, Interrupt, and Resume Semantics in Workflow Persistence Layers

Sajjad Khan，独立研究者；arXiv v3，2026-08-08；[原文](https://arxiv.org/html/2608.03836v3)。预印本，已读全文方法、实验与限制章节。[cite:1]

- **问题与机制**：checkpoint 存在不等于恢复正确。论文把恢复契约拆成六个性质：前缀连续（PC）、效果不重复（EO）、分叉确定（FD）、checkpoint 合法（CV）、审批只消费一次（CO）、恢复由持久日志决定（RD）。跨进程恢复必须先在共享库用唯一约束/CAS 认领，再允许节点执行；副作用写入外部效果账本，不能只看框架自己的状态。
- **原文实测**：确定性、无 LLM 的探针在 racer 数 `k={2,3,4,8,16}`、抖动 `{0,1,5,25}ms`、两种持久后端上运行；40 格、每格 10 次，共 400 次协议执行。exactly-once 预期 400 次效果，实际出现 **2,628 次**；36/40 格饱和度为 1.0，最低 0.933。共享库认领修复后，SQLite/Postgres 均 **10/10 只执行一次**，失败 racer 在节点执行前被拒绝（§VI、Table VI、§VII-B）。作者明确不把探针结果外推为生态发生率，也不声称端到端形式化精化。
- **可用性**：六性质和故障矩阵可**直接借用**；TLA+/Verus 不是落地前置条件。
- **与 Marguerite 的冲突**：[PlanRun 终态诊断](../audit/2026-11-06-planrun-terminal-state-diagnosis.md) 的静态逐行证据表明，后台 `Err` 可无人收尾、四套状态无统一裁决点，且 `executed:true` 在真实执行前返回。前两者使恢复无法只由持久事实确定，后者与诚实终态契约不一致；本地是否违反 EO 仍需并发副作用探针，不能由静态诊断直接宣布已经证伪。现有 `RECOVERY-011` 只证明一条真实 checkpoint/resume/去重路径，**没有覆盖两个进程同时消费同一审批、不同 resume 值竞争、效果已发生但 checkpoint 尚未提交**这些探针。

### 1.2 Implementing Linearizability at Large Scale and Low Latency（RIFL）

Collin Lee、Seo Jin Park、Ankita Kejriwal、Satoshi Matsushita、John Ousterhout，Stanford University / NEC；SOSP，2015-10-04 至 07；[论文 PDF](https://stanford.edu/~ouster/cgi-bin/papers/rifl.pdf)。已读全文设计与 §7 实验。[cite:2]

- **问题与机制**：丢响应后重试会把 at-least-once 变成重复执行。RIFL 用 `64 位 clientId + 64 位序号` 标识 RPC，把完成记录（含原返回值）与操作变更原子持久化，并随锚对象迁移；重试读取原完成记录，不重新执行。事务恢复中的 `requestAbort` 复用 `prepare` 的 ID，保证假死客户端与恢复协调者得到同一裁决。
- **原文实测**：四节点、100B、100 万次顺序写、三副本，原 RAMCloud 与 RIFL 对照的中位延迟为 **13.5µs → 14.0µs**，增加 530ns、低于 4%；吞吐实验各运行 5 次，差异小于实验误差（§7.1、Fig.7/8）。这不是智能体任务收益，而是证明“持久化去重”本身可以有很低成本。
- **可用性**：`operation_id + terminal_outcome` 同事务写入、重复 finalize 返回原终态，可**直接借用**。外部工具副作用无法与本地 SQLite 原子提交时，**必须改造**为下游幂等键、outbox 或可回收凭证，不能宣称端到端 exactly-once。
- **与 Marguerite 的冲突**：PlanRun、LongRunningTask、TaskCheckpoint、Done/turn attempt 当前可分别写入，正是 RIFL 要避免的“状态变更与完成记录不原子”。`accepted` 与最终完成也必须分开；重复完成请求应返回已保存终态，而不是再起一个后台执行体。

### 1.3 Sagas

Hector Garcia-Molina、Kenneth Salem，Princeton University；SIGMOD，1987-12；[论文 PDF](https://sigmodrecord.org/publications/sigmodRecord/8712/pdfs/38714.38742.pdf)。已读全文机制章节。[cite:3]

- **问题与机制**：长事务拆成一串短事务 `T1…Tn`，每个已提交步骤记录补偿入口及参数；失败时逆序执行补偿 `Ci`。补偿是业务语义撤销，**不必也不能保证恢复旧数据库快照**；其他事务可能已经看到部分执行。savepoint 则支持补偿到最近点后继续前进。
- **原文实测**：原文未给受控效果数字，贡献是机制与日志设计。
- **可用性**：**需要改造**为逐步声明 `compensable / irreversible / verification_only`，补偿参数随 checkpoint 持久化。`partial` 不应自动等价为“已回滚”或“可安全继续”。
- **与 Marguerite 的冲突**：PlanRun 的 `partial` 同时可能表示“中途异常但有完成步骤”和“步骤全完成但验收否决”，信息不足。[HarnessMM EDG schema](../design/harnessmm/01-edg-schema.md) 的 `edg_runs.status` 又只有 `running/succeeded/failed/aborted`，没有 partial/compensated；若采用 Saga，不能拿 `aborted` 冒充“补偿完成”。建议分开记录执行进度、验收结果、补偿状态，而非继续加含义重叠的终态。

### 1.4 The Tail at Scale

Jeffrey Dean、Luiz André Barroso，Google；Communications of the ACM，2013-02；[论文 PDF](https://www.barroso.org/publications/TheTailAtScale.pdf)。已读全文相关章节。[cite:4]

- **问题与机制**：扇出放大尾延迟。论文提出在历史 p95 后向另一副本发 hedged request，首个结果到达即取消其余；tied request 跨副本互消；大扇出先发 1–2 个 canary；只对非关键分支允许带缺失说明的 good-enough 结果。
- **原文实测**：BigTable 跨 100 台服务器读取 1,000 个键，10ms 后对冲使 p99.9 从 **1,800ms 降到 74ms**，请求量只增加 **2%**（§Within Request，p.77）。该结果依赖副本延迟不相关、操作只读且可取消。
- **可用性**：只读检索、健康探测可**直接借用**；模型调用、写文件、审批、支付、设备动作等**不适用对冲**。canary 适合大型并行扇出。
- **与 Marguerite 的冲突**：手动串行 `dispatch` 仍有无界 `await`，但答案不是给所有 dispatch 加第二份请求。应先补齐单步期限、整 run 期限、心跳停滞 watchdog 与超时终态持久化；只有只读且幂等的分支才可讨论对冲。HarnessMM 的 EDG lookup/guard/audit 各自有预算且不缩短原生工具预算，方向更一致。

### 1.5 Effective harnesses for long-running agents

Justin Young，Anthropic；2025-11-26；[官方工程文章](https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents)。已读官方全文。[cite:5]

- **问题与机制**：跨上下文会话留下半成品、过早宣布完成、未做端到端验证。初始化代理建立启动脚本、全为 failing 的 JSON 特性表、进度日志和初始 commit；后续会话每次只做一个特性，开始先读日志、特性表和 git 历史并跑基础 E2E，结束留下代码与进度。
- **原文实测**：原文未给受控效果数字；“性能显著提升”等表述没有配对照表，不能转换成百分比。
- **可用性**：交接骨架可**直接借用**，与本地 `next_step`、`failed_attempts`、工作区快照的 handoff 设计一致。
- **与 Marguerite 的冲突**：文章允许代理自己改 `passes`，Marguerite 应由引擎根据验证证据写终态，不能让模型自报成功成为事实源。文章还把 git commit/恢复作为交接手段；本地长期存在未提交工作，不能照搬自动 commit 或 `git restore` 作为恢复协议。

## 2. 记忆与上下文工程

### 2.1 MemGPT: Towards LLMs as Operating Systems

Charles Packer 等，UC Berkeley；arXiv v2，2024-02-12；[原文](https://arxiv.org/html/2310.08560)。已读全文方法与实验。[cite:6]

- **问题与机制**：新消息同时进入 FIFO 与 recall storage；达到约 70% 窗口时给出 memory-pressure 警告，由 LLM 函数写入 working/archival memory；达到 flush 阈值时可淘汰约 50% 消息，并与既有摘要递归汇总。原始消息仍无限期保留，模型通过分页函数和 `request_heartbeat` 多跳取回。
- **原文实测**：MSC 五个会话后，在第六会话做 Deep Memory Retrieval；GPT-4-0613/8K 下，固定上下文基线与 MemGPT 的准确率为 **32.1% → 92.5%**，ROUGE-L(R) 为 **0.296 → 0.814**（Table 2）。该结果来自特定合成检索任务，不能直接外推为所有长期记忆收益。
- **可用性**：原始留存、压力分层、递归摘要、按需分页召回可**直接借用**；70%/50% 只是示例参数，必须重新做本地 A/B。
- **与 Marguerite 的冲突**：本地已有 handoff→compaction→hard compaction 的分级，以及原文 spool，方向一致；但短期层目前存在“摘要主要保存最后一条消息”的缺口，不能自称已有递归摘要。稳定前缀和缓存命中还意味着“少 token”不一定等于“低费用”。

### 2.2 Generative Agents: Interactive Simulacra of Human Behavior

Joon Sung Park 等，Stanford University / Google；arXiv v2，2023-08-06；[原文](https://arxiv.org/html/2304.03442v2)。已读全文架构与受控评估。[cite:7]

- **问题与机制**：记忆对象记录创建/最近访问时间，写入时由 LLM 评重要性 1–10。召回把 `0.995^距上次检索小时数`、重要性、查询向量余弦相关度分别 min-max 归一后等权相加。近期重要性累计超过 150 时，以最近 100 条生成 3 个高层问题，再检索并生成 5 条带证据指针的反思；反思也写回记忆流。
- **原文实测**：ChatGPT、25 个智能体、两个游戏日，100 名评估者排序；完整架构 TrueSkill **29.89**，无反思 **26.88**，无记忆/规划/反思 **21.21**（Fig.8、§6.5.1）。该指标是行为“可信度”，不是事实召回率或任务完成率。
- **可用性**：三因子评分和反思证据指针可**需要改造后借用**；权重、阈值应配置化并做反事实评估。逐条 LLM 评重要性和全量扫描不适合默认高吞吐路径。
- **与 Marguerite 的冲突**：本地已有 recency/importance/混合召回与衰减骨架，不应再叠一套独立评分真相源。可复用的是公式和证据指针，不是另起一套“反思记忆”并绕过既有写入闸门。

### 2.3 A-Mem: Agentic Memory for LLM Agents

Wujiang Xu 等，Rutgers University / AIOS；arXiv v8，2025-05-27；[原文](https://arxiv.org/html/2502.12110v8)。已读全文方法、主表与消融。[cite:8]

- **问题与机制**：每次交互写入原文、时间、关键词、标签、上下文描述、向量与链接；新记忆以余弦相似度取近邻，由 LLM 建链并改写邻居的上下文/关键词/标签，随后**用演化后的记忆替换旧记忆**；查询取 top-k，同链接记忆可一并取出。
- **原文实测**：LoCoMo 7,512 个 QA，平均约 9K tokens、至多 35 个会话；GPT-4o-mini 下 Multi-Hop F1 为 **45.85**，MemGPT 为 **25.52**；去掉 memory evolution 后为 **31.24**（Table 1/3）。这是同模型、同数据集的对照，不证明跨任务普遍收益。
- **可用性**：动态建链可**需要改造后借用**；真值冲突、版本与证据处理不能直接照搬。
- **与 Marguerite 的冲突**：直接替换旧记忆违反本地 `writeback` 的 `superseded_by` 留痕，也违反 HarnessMM 的不可变版本、`parent_id`、内容 hash 与审计复现要求。工程实现应改为 append-only 版本链、`supersedes`、来源、有效时间和可回放证据，而不是覆盖旧对象。

### 2.4 MemoryBank: Enhancing Large Language Models with Long-Term Memory

Wanjun Zhong 等，中山大学等；arXiv v3，2023-05-21；[原文](https://arxiv.org/html/2305.10250v3)。已读全文方法与实验。[cite:9]

- **问题与机制**：逐轮带时间写入，日事件汇总为全局摘要、日画像汇总为全局画像；双塔向量加 FAISS 召回。遗忘强度为 `R=e^(-t/S)`，S 初始为 1，每次 recalled 后 S 加 1、t 清零。
- **原文实测**：15 个虚拟用户、10 天对话、194 个人工探针；英文 ChatGPT 的检索准确率 **0.763**、回答正确性 **0.716**、连贯性 **0.912**（Table 2）。**没有无记忆或无遗忘对照，不能据此证明遗忘机制有效。**
- **可用性**：衰减只适合作为召回降权或分层降级信号，**不宜自动硬删用户事实**。
- **与 Marguerite 的冲突**：本地 `promote` 的“降级不删除”比硬遗忘更适合可审计工作台，但现有衰减并未覆盖所有长期检索路径，容量淘汰也不等于时间有效性。应补 `valid_from/valid_to`、证据状态与“遗忘后不被另一层复活”的联合测试。

### 2.5 LongLLMLingua: Accelerating and Enhancing LLMs in Long Context Scenarios via Prompt Compression

Huiqiang Jiang 等，Microsoft；arXiv v2，2024-08-12；[原文](https://arxiv.org/html/2310.06839v2)。已读全文方法、主表与附录设置。[cite:10]

- **问题与机制**：先用问题条件概率粗筛文档，再用有/无问题条件的对比 perplexity 精筛 token；按文档排名分配压缩预算并重排，最后通过子序列恢复把压缩实体映射回原文。
- **原文实测**：NaturalQuestions 20 文档，答案在第 10 位；LLaMA-2-7B-Chat 压缩、GPT-3.5-Turbo-0613 回答、温度 0。准确率 **54.1% → 71.2%**，输入 **2,946 → 748 tokens（3.9×）**（Table 1）。收益同时包含重排和问题感知压缩，不能单独归因于摘要。
- **可用性**：只压缩检索证据块时**需要改造后可用**；系统指令、工具 schema、代码、审批条件不压，并保留原文指针。
- **与 Marguerite 的冲突**：本地已有固定字符阈值、确定性/LLM 摘要和 handoff，缺问题感知选择与压缩后任务保持率；但额外运行 7B 压缩模型与低硬件默认目标冲突。应把它作为可选实验臂，与 handoff 比较质量、总 token、缓存命中和总延迟，而不是全局启用。

## 3. 评测方法论

### 3.1 τ-bench: A Benchmark for Tool-Agent-User Interaction in Real-World Domains

Shunyu Yao 等，Sierra；2024-06-17；[原文](https://arxiv.org/html/2406.12045)。已读全文 §3–5 与附录。[cite:11]

- **协议与机制**：`r=r_action×r_output∈{0,1}`，最终数据库须等于唯一目标状态，且必要回答齐全。`pass^k=E_task[C(c,k)/C(n,k)]` 估计 **k 次独立试验全部成功**，与“至少成功一次”的 pass@k 不同。作者同时承认 `r=1` 仍可能漏掉未经用户确认等过程违规。
- **原文实测**：115 个 retail + 50 个 airline 任务；主表每任务至少 3 次，agent 温度 0、用户 GPT-4-0613 温度 1、最多 30 个动作。GPT-4o pass^1 分别为 **61.2%/35.2%**，retail pass^8 **<25%**（Table 2、Fig.4）。另抽查 115 条单试轨迹：40 个失败中剔除 4 个数据问题，余 36 个分为参数/信息错误约 55%、错误决策 25%、复合请求部分完成 19%（§5.2、Fig.5）。
- **可用性**：终态核验、过程策略断言、pass^1 与 pass^k 同报可**直接借用**。
- **与 Marguerite 的冲突**：本地一次运行难以观察“同一任务是否稳定”，且全集未运行项被排除。pass^1 高不代表可靠，pass@k 更不能替代 pass^k。

### 3.2 OSWorld: Benchmarking Multimodal Agents for Open-Ended Tasks in Real Computer Environments

Tianbao Xie 等，HKU / CMU / Salesforce 等；arXiv v2，2024-05-30；[原文](https://arxiv.org/html/2404.07972)。已读全文 §2–5 与附录相关部分。[cite:12]

- **协议与机制**：getter 从 VM/云端提取文件、cookie、a11y tree，再由 evaluator 核终态；其他情况奖励为 0，因此 `DONE` 自述不构成成功证据。不可行任务允许“正确 FAIL”得分，但需要独立判定不可行性。
- **原文实测**：369 个 Ubuntu 任务、134 个评估函数；最佳基线为 **12.24%**、人类为 **72.36%**；实验最多 15 步，未报告独立重复次数（Table 3/5、附录）。作者还观察到不可行任务上的假 FAIL，并承认破坏性副作用检测不足。
- **可用性**：独立环境读取器、执行后状态核验、不可行任务独立证明可**直接借用**。
- **与 Marguerite 的冲突**：本地受控工具失败/超时任务即使“任务判定完成”，也不能把执行状态写成成功；这一点本地分指标处理是对的。需要补的是副作用负空间和评测器自身的正反例，而不是只增加 DONE 断言。

### 3.3 SWE-bench: Can Language Models Resolve Real-World GitHub Issues?

Carlos E. Jimenez 等，Princeton University 等；2023-10-10，ICLR 2024；[原文 v1](https://arxiv.org/html/2310.06770v1)。已读全文 §2、A.4、D.2。[cite:13]

- **协议与机制**：patch 必须可应用，所有 FAIL_TO_PASS/PASS_TO_PASS 测试均存在且通过；**测试 missing 或非 pass 都按失败**，不得从分母剔除。
- **原文实测**：v1 有 2,294 题、12 个仓库；Claude 2 在 BM25/oracle 下分别解决 **1.96%/4.80%**；每题仅生成一个 greedy patch，无重复试验（Table 5、D.2）。
- **可用性**：冻结测试与评测器、缺失结果计失败、基础设施失败单独归因但仍计未完成，可**直接借用**。
- **与 Marguerite 的冲突**：本地“未运行项不进入分母”比 SWE-bench 宽松。可以另报 eligible 子集，但主结果必须同时给预注册全集 N、执行覆盖率与未完成数，不能只展示 eligible 100%。

### 3.4 The Berkeley Function Calling Leaderboard（BFCL）: From Tool Use to Agentic Evaluation of Large Language Models

Shishir G. Patil 等，UC Berkeley；ICML，2025-07；[论文与 PDF 入口](https://proceedings.mlr.press/v267/patil25a.html)。已读全文 §4–5 与附录 F/H。[cite:14]

- **协议与机制**：AST 要求函数名精确、参数属于合法集合，必需调用缺一则整题失败。多轮每轮同时通过**终态检查 + 最小必要只读工具路径**，且必须 “both checks in all turns”。AST 本身不执行工具，因此不能替代业务终态核验。
- **原文实测**：5,551 对样本；Table 1 中 GPT-4o Prompt 总体准确率 **66.4%**，未报告重复试验。800 条多轮条目另有 5 类机械错误；LLM 根因分析分环境状态、用户请求、函数文档 3 类，但**未报告人类校准**。
- **可用性**：把工具调用正确性、执行成功、业务成功拆成三层，可**直接借用**。
- **与 Marguerite 的冲突**：本地工具准确率把 missing 放入分母是好的，但 unjudged 调用另计会留下刷分口；`tool_wrong` 又把执行失败误当工具选择错误。应分别为 `selection_or_args_wrong`、`execution_failed`、`postcondition_failed` 记账。

### 3.5 Judging LLM-as-a-Judge with MT-Bench and Chatbot Arena

Lianmin Zheng 等，UC Berkeley 等；2023-06-09，NeurIPS 2023；[原文](https://arxiv.org/html/2306.05685)。已读全文 §3–4、Table 2/4/5。[cite:15]

- **协议与机制**：成对评审换序调用两次，两次同方才判胜，否则记 tie。位置偏差、冗长偏差、自我增强与有限推理分别检验；参考答案用于校准数学评审。
- **原文实测**：80 题×6 模型、58 名专家、约 3K 票。首轮 S2 **只保留 non-tie** 时 GPT-4–人 **85%**、人–人 **81%**；但 S1 把 tie 与换序不一致纳入时，对应为 **66%** 与 **63%**（Table 5）。10 道数学题×双序中，默认误判 **14/20**，CoT 为 **6/20**，参考答案引导降至 **3/20**（Table 4）。
- **可用性**：双序评审、保留 tie/无法解析、分层人工校准可**直接借用**。
- **与 Marguerite 的冲突**：若未来用 LLM 给 Bad Case 归因，不能把单次输出当真值，也不能只报 non-tie 高分。无法解析、换序不一致、证据不足必须留在 `unattributed`，不能丢弃。

## 4. 可复现实验与小样本统计

### 4.1 The Hitchhiker’s Guide to Testing Statistical Significance in Natural Language Processing

Rotem Dror、Gili Baumer、Segev Shlomov、Roi Reichart，Technion；ACL，2018-07；[论文 PDF](https://aclanthology.org/P18-1128.pdf)。已读全文方法、调查与附录。[cite:16]

- **方法**：按指标分布、是否配对、样本独立性选择参数检验、符号/Wilcoxon、Pitman 置换或配对 bootstrap；明确指出 bootstrap **“less effective for small test sets”**。配对小任务集可枚举符号翻转，而不是默认正态近似。
- **原文实测**：对 2017 年实验论文的调查中，ACL 180 篇、TACL 33 篇里，仅 **63/180** 与 **18/33** 做了显著性检验；论文还单列多重比较校正的缺失。数字说明“做了 p 值”本身不是默认规范，更不能替代效应量。
- **可用性**：5–13 个配对任务可用精确符号翻转或合适的配对检验；同源仓库、相似模板任务不能默认独立。**需要改造**，不能把普通 bootstrap 当精确区间。

### 4.2 Replicability Analysis for Natural Language Processing: Testing Significance with Multiple Datasets

Rotem Dror、Gili Baumer、Segev Shlomov、Roi Reichart，Technion；TACL，2017；[论文 PDF](https://aclanthology.org/Q17-1033.pdf)。已读全文 §3–6。[cite:17]

- **方法**：用部分合取检验估计“至少 `u/N` 个数据集有效”的置信下界；依赖关系未知时用 Bonferroni，识别具体数据集用 Holm 控制 FWER，而不是数“多少个单任务 p<0.05”。
- **原文实测**：`N=100`、1,000 次零假设且含相关数据的模拟中，天真计数、Bonferroni、Fisher 的高估概率分别为 **0.943、0.046、0.234**（§5）。这说明 Fisher 在依赖假设被破坏时会失效，Bonferroni 保守但更稳。
- **可用性**：多模型、多指标或多任务族比较时**需要改造后可用**。前提是每个任务先有有效配对检验；单次二元结果不能硬造每任务 p 值。

### 4.3 Deep Reinforcement Learning at the Edge of the Statistical Precipice

Rishabh Agarwal 等，Google Research Brain Team / MILA / Université de Montréal；NeurIPS 2021；[论文 PDF](https://proceedings.neurips.cc/paper/2021/file/f514cec81cb148559cf475e7426eed5e-Paper.pdf)。已读全文 §2–5 与附录相关部分。[cite:18]

- **方法**：任务内重复运行用分层 bootstrap，跨任务用任务簇重采样；报告 IQM、区间和性能剖面，区分“换随机种子”和“换任务总体”两种不确定性。
- **原文实测**：5 个算法、26 个 Atari 游戏，每算法 **100 次独立运行**，每次运行取 100 个评估 episode 均值，再重采样为 3–100 次。SPR 的 5 次与 100 次运行中位数期望差 **+0.03**，约为其对 DrQ(ε) 平均提升 **+0.08** 的 **36%**；该设置下 median 要 50–100 次才较稳定（§3、Fig.2/3）。这不是通用的“必须 100 次”门槛。
- **可用性**：任务簇区间、IQM、逐任务剖面可**直接借用**；不能把 26 游戏上的运行数结论外推为“5–13 个智能体任务足够”。

### 4.4 LiveBench: A Challenging, Contamination-Limited LLM Benchmark

Colin White 等，Abacus.AI / NYU / NVIDIA / UMD / USC / Columbia；arXiv v2，2025-04-18，ICLR 2025；[原文](https://arxiv.org/pdf/2406.19314v2)。已读全文 §2–3 与附录 A。[cite:19]

- **方法**：从近期竞赛、论文、新闻和数据集构造新题；每月平均替换 1/6，约半年全换，新题延迟公开一个月，保留私有部分并冻结版本。
- **原文实测**：40 个模型、18 个任务、1,000 题，通常 temperature 0 单轮，未报告生成重复运行。两次更新间排名相关均 **>0.997**，首版至最新版的均分和中位数约降 **1.2%**（§3.4）。附录 A.7 明确承认 **“a limited fraction of LiveBench is likely contaminated”**，所以它不是无污染证明。
- **可用性**：时间切片、私密留出、版本冻结可**直接借用**；不同版本不能混成同一个分数，排名稳定也不能证明小任务集充分。

### 4.5 A Careful Examination of Large Language Model Performance on Grade School Arithmetic（GSM1k）

Hugh Zhang 等，Scale AI；NeurIPS 2024；[原文 v4](https://arxiv.org/pdf/2405.00332v4)。已读全文 §3–5 与附录相关部分。[cite:20]

- **方法**：用人工新题匹配既有公开基准的难度、解题步数和答案分布，构造同分布外部测试，而不是只在原题上换随机数。
- **原文实测**：2,108 道初始题经多层审核与分布筛选后剩 **1,205** 道；14 名标注者各限时 15 分钟，GSM8k/GSM1k 解题数为 **4.07±0.93 / 4.36±1.11**。统一评测下最大准确率下降 **8%（原文口径）**；污染代理与分差的原文符号为 **Spearman’s \(r^2=0.36\)**。作者同时说明两集只是高度相似、并非完全同分布。
- **可用性**：可借用“同分布外部新集 + 人工难度校验”；小任务集的分差不能单独证明污染、记忆或过拟合。

## 5. 值得照做的 5 条

1. **把恢复与终态合并成同一个原子协议。** 采用稳定 `operation_id`、共享库唯一约束/CAS 认领、append-only 效果账本和 `terminal_outcome` 原子提交；完成门禁先裁决，再统一写 PlanRun/LongRunningTask/checkpoint/Done。重复 finalize 返回原终态，provisional `completed` 不对外发布。[cite:1][cite:2]
2. **把主指标改成“预注册全集 + 独立终态/过程/副作用核验”。** 冻结任务全集 N；timeout、crash、missing、malformed、unjudged、not_run 在主指标中均不计完成。另报执行覆盖率和 eligible 子集，但不以子集 100% 替代全集结果。评测器同时检查最终状态、必要工具路径、过程策略与非预期写集合。[cite:11][cite:12][cite:13][cite:14]
3. **把错误归因改成“首个可证分歧点”，并把 LLM 归因当待校准标注器。** 先区分模型决策、工具选择/参数、执行基础设施、上下文缺失、验收器/环境问题；证据冲突或不足归 `unattributed`。主观归因采用双序 LLM + 分层人工样本校准，保留 tie 与无法解析。[cite:11][cite:14][cite:15]
4. **记忆采用“不可变版本 + 双时态失效 + 原文留底 + 按需召回”。** A-MEM 的建链只能新增版本与证据指针，不能覆盖旧记忆；遗忘只做降级/失效，不做跨层硬删。上下文继续“能 handoff 就不压缩”，必须压缩时只处理证据块，保留原文 spool 和取回指针。[cite:6][cite:8][cite:9][cite:10]
5. **重复运行与外部新任务同时做，分开两种方差。** 同任务配对种子估计运行不确定性，任务簇重采样估计任务总体不确定性；报告逐任务结果、pass^1/pass^k、IQM/区间。开发任务、冻结任务、时间后移或新写外部任务不得混用，多重比较用 Holm。[cite:11][cite:16][cite:17][cite:18][cite:19][cite:20]

## 6. 看着好但不该照搬的 3 条

1. **对非幂等工具做 hedging、并发重试或“超时再发一次”。** Tail at Scale 的收益来自只读副本与可取消请求；把它套到写文件、审批、支付或设备动作，会把尾延迟优化变成重复副作用。[cite:4]
2. **让 LLM 自主覆盖旧记忆，或按遗忘曲线物理删除事实。** A-MEM 的 replacement 与 MemoryBank 的遗忘直觉都缺少工作台式版本/审计保证；一旦旧证据消失，冲突裁决、复现和错误归因都失去依据。[cite:8][cite:9]
3. **用单次 LLM 评审、non-tie 高分或 pass@k 证明可靠性。** MT-Bench 的 85% 来自 S2 non-tie 子集，放回 tie/不一致后明显下降；τ-bench 的 pass^k 才测连续成功。丢弃分歧样本和取最好一次，都会系统性美化结果。[cite:11][cite:15]

## 7. 当前五指标与 Bad Case 四分类对照

本地定义来自 [run.py](../design/harnessmm/04-bench/real-tasks/run.py#L288-L444) 与 [model-free 基线](../design/harnessmm/04-bench/real-tasks/baseline-report.md)。所谓“五指标”实际是 **3 个比率 + TTFT/总时长 2 个效率指标，Token 作为第 6 个附加键**；建议固定文案，避免后续对账时把 Token 漏掉或重复计数。

### 7.1 五指标：哪里更严、哪里更松

| 指标 | 当前口径 | 比文献更严之处 | 更松或歧义 | 建议主口径 |
|---|---|---|---|---|
| 任务完成率 | `passed / 已运行 eligible episodes`；episode 若 unjudged 不计完成 | 产物、退出码、写集合与真实恢复证据优先，不信模型自述 | **not_run 完全不进 N**，所以 `7/7=100%` 不等于全集 `7/13=100%`；与 SWE-bench 的 missing=fail 相比更松 | 主报 `completed / N_preregistered`；另报 `judged/N`、eligible 子集及未运行原因 |
| 工具调用准确率 | `correct / (correct + wrong + missing)`；unjudged 另计 | missing 在分母，且保存 expected/actual | unjudged 被排除可抬高分数；model-free 脚本生成调用时，100% 只证明 fixture 一致，不证明模型会选工具 | `correct / all_required_and_observed`，unjudged 在主指标按不正确；另报判定覆盖率。AST、执行、业务终态三层分开 |
| 执行成功率 | `succeeded / all_calls`，失败、超时、中断保留 | **比剔除异常值的报告严格**；真实 exit 23 和 1,000ms 超时可核对 | 受控“预期失败”任务与真实任务混算时，不能解释为 Agent 执行能力 | 保留现口径，但按正常任务/故障注入分层；unknown 也留分母 |
| TTFT | 模型调用为零时 `NOT_APPLICABLE` | 不写 0 冒充零延迟 | 当前 runner 只保存数值列表；文献也无统一 TTFT 协议。起点、首个 reasoning/content/tool token、重试是否重算需固定 | 记录 request_start、首个事件类型与时间；按调用和按 episode 分开，给 p50/p95 与样本数 |
| 总时长 | mean/median/p95，nearest-rank；每 episode 留值 | 失败、超时、上下文停止均有真实时长，不只统计成功样本 | `n=7` 的 p95 只是描述性次序统计量，不能当稳定尾延迟 | 保留逐任务分布与定义；增加重复运行区间，禁止只报均值 |
| Token（附加） | 无模型时 prompt/completion/total 置空，`NO_MODEL_CALLS` | **明确 unknown/not-applicable，优于填 0** | 有模型但 usage 不完整时，不能把部分和写成全集总量；还需与缓存、检索、压缩、评审成本同账 | 仅聚合 usage-complete 子集并列覆盖率；全集缺失标 `NOT_MEASURABLE` |

### 7.2 Bad Case 四分类：同义反复与证据缺口

四分类中，**保留 `unattributed`、对上下文缺失要求确定性证据并核对空写集合，比 BFCL 那种未报告人类校准的 LLM 根因分析更严格**；较松的是 `tool_wrong` 的粗映射、`model_decision` 没有生成路径，以及缺少可复核的归因标签集与校准协议。

| 类别 | 文献中可承接到什么 | 当前实现的问题 | 更可靠的定义 |
|---|---|---|---|
| `model_decision` | τ-bench 的 wrong decision、错误计划或复合请求漏做 | 当前 `run.py` **没有任何赋值路径**，所以该列在这套 runner 中恒为 0；未来若把“选错工具”也放这里，会与 `tool_wrong` 重叠 | 必须有计划/消息/轨迹证据证明模型在已具备必要上下文时作出错误决策 |
| `tool_wrong` | BFCL 的函数名/参数 mismatch、缺必需调用 | 当前任何执行 `failed/timeout/interrupted` 都归这里，**与执行成功率下降是同一件事**，并非工具选错 | 仅表示工具选择、参数、顺序或必要调用错误；执行失败另记 `execution_failed`，不做因果重复计数 |
| `context_insufficient` | 缺参数、缺工具文档、缺必要环境状态；τ-bench 的 wrong info 需另行区分 | 当前只对特定任务 ID + read 失败硬编码，无法覆盖一般情况；未配置模型、RPC 未接线是基础设施状态，不一定是模型上下文不足 | 必须有“必要输入缺失且阻止合理决策”的正面证据；区分 `input_missing`、`capability_not_configured`、`telemetry_missing` |
| `unattributed` | 残差类；BFCL 的 LLM 根因分类未经校准时也应回落到这里 | 当前主要是任务失败/缺调用但没有已知执行失败；还没有 judge 分歧与遥测缺失的完整路径 | 证据冲突、无法解析、双序评审不一致、无法定位首个分歧点；不得让 LLM 为消灭本类而猜原因 |

### 7.3 哪些是同义反复或混合了不同实验目的

1. **`tool_wrong` 与执行失败重复。** 同一次超时同时降低执行成功率并增加 `tool_wrong`，不会提供第二种因果信息。
2. **`model_decision=0` 是当前分类器结构的结果，不是“模型没有犯错”。** model-free 批次这样计数合理，但不能拿它做模型能力结论。
3. **model-free fixture 的 100% 工具准确率与任务完成率只衡量评测器/工具链。** 本地基线已主动声明这一点，边界是对的；后续 live 批次必须把 fixture 验收与模型决策评测分开，不能沿用同一标题造成误读。
4. **故意制造失败的任务会必然产生 Bad Case。** TOOL-FAIL-009/010 的任务目标是验证失败能否被诚实保留，因此“任务完成 + 执行失败 + Bad Case”可以同时成立。它们应与真实任务失败分层，不然会把故障注入覆盖率误当产品退化。
5. **当前分类不是文献中的统一 taxonomy。** 四分类是本地工程分类，可以保留为展示层，但底层事件必须另存执行状态、证据来源、首个分歧点和判定置信度，否则无法审计。
6. **两套本地评测的统计能力不能互相借用。** [EDG bench 协议](../design/harnessmm/04-bench/README.md) 已为命中率、误复用率等提供 Wilson 95% 区间，但 real-tasks 的 `run.py` 五指标没有沿用；不能把前一协议的统计严谨性写进后一实验的完成声明。

## 8. 最小可执行评测协议

1. **冻结**：任务全集、任务版本、模型与参数、工具面 hash、种子、预算、主指标、最小实际效应和比较族预先固定；调参任务不再进入最终测试。
2. **运行**：A/B 在相同任务与配对种子上执行；保留全部独立运行，禁止挑最好一次。故障注入与正常任务分栏。
3. **验收**：独立评测器核终态、必要工具路径、过程策略、写集合与副作用；not_run、unjudged、crash、timeout、missing 都保留原始状态，主完成率不剔除。
4. **归因**：先由确定性证据定位首个分歧点，再做双序 LLM 辅助归因；抽样人工校准，无法确定则 `unattributed`。
5. **统计**：同时给每任务原始结果、全集覆盖率、pass^1/pass^k、任务簇区间和外部新任务结果。小样本只支持冻结集合上的描述与明确假设下的推断，不把 `p>0.05` 写成等效，也不把 `p<0.05` 写成有实际价值。

## Sources

- [cite:1] [Resume Means Resume: A Machine-Checked Conformance Contract for Checkpoint, Interrupt, and Resume Semantics in Workflow Persistence Layers](https://arxiv.org/html/2608.03836v3)
- [cite:2] [Implementing Linearizability at Large Scale and Low Latency](https://stanford.edu/~ouster/cgi-bin/papers/rifl.pdf)
- [cite:3] [Sagas](https://sigmodrecord.org/publications/sigmodRecord/8712/pdfs/38714.38742.pdf)
- [cite:4] [The Tail at Scale](https://www.barroso.org/publications/TheTailAtScale.pdf)
- [cite:5] [Effective harnesses for long-running agents](https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents)
- [cite:6] [MemGPT: Towards LLMs as Operating Systems](https://arxiv.org/html/2310.08560)
- [cite:7] [Generative Agents: Interactive Simulacra of Human Behavior](https://arxiv.org/html/2304.03442v2)
- [cite:8] [A-Mem: Agentic Memory for LLM Agents](https://arxiv.org/html/2502.12110v8)
- [cite:9] [MemoryBank: Enhancing Large Language Models with Long-Term Memory](https://arxiv.org/html/2305.10250v3)
- [cite:10] [LongLLMLingua: Accelerating and Enhancing LLMs in Long Context Scenarios via Prompt Compression](https://arxiv.org/html/2310.06839v2)
- [cite:11] [τ-bench: A Benchmark for Tool-Agent-User Interaction in Real-World Domains](https://arxiv.org/html/2406.12045)
- [cite:12] [OSWorld: Benchmarking Multimodal Agents for Open-Ended Tasks in Real Computer Environments](https://arxiv.org/html/2404.07972)
- [cite:13] [SWE-bench: Can Language Models Resolve Real-World GitHub Issues?](https://arxiv.org/html/2310.06770v1)
- [cite:14] [The Berkeley Function Calling Leaderboard (BFCL): From Tool Use to Agentic Evaluation of Large Language Models](https://proceedings.mlr.press/v267/patil25a.html)
- [cite:15] [Judging LLM-as-a-Judge with MT-Bench and Chatbot Arena](https://arxiv.org/html/2306.05685)
- [cite:16] [The Hitchhiker’s Guide to Testing Statistical Significance in Natural Language Processing](https://aclanthology.org/P18-1128.pdf)
- [cite:17] [Replicability Analysis for Natural Language Processing: Testing Significance with Multiple Datasets](https://aclanthology.org/Q17-1033.pdf)
- [cite:18] [Deep Reinforcement Learning at the Edge of the Statistical Precipice](https://proceedings.neurips.cc/paper/2021/file/f514cec81cb148559cf475e7426eed5e-Paper.pdf)
- [cite:19] [LiveBench: A Challenging, Contamination-Limited LLM Benchmark](https://arxiv.org/pdf/2406.19314v2)
- [cite:20] [A Careful Examination of Large Language Model Performance on Grade School Arithmetic](https://arxiv.org/pdf/2405.00332v4)
