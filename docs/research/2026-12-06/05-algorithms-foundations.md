# 05 · 算法与模型原理：哪些真正反哺智能体产品

> 研究日期：2026-12-06 ｜ 类型：只读联网深度研究（外部证据）+ 仓库现状只读盘点
> 方法：所有关键结论均附一手来源 URL（论文原文页 / 官方文档 / 官方博客）。仓库侧只读取源码，未做任何写入、提交或构建。
> 读法：**这不是教科书**。每项技术只回答一件事——「放进 Marguerite 这种桌面智能体产品里，能拿到什么可验证的收益；拿不到就别投」。
> 仓库现状锚点（只读确认）：
> - 路由：`core/src/router/classify.rs`（规则打分，弱路由阈值 0.5，`core/src/router/classify.rs:9`）、信号构造 `core/src/router/signals.rs`、决策日志 `core/src/router/decision_log.rs`
> - 档位与思考预算：`core/src/model/tier.rs`（Flagship/Balanced/Turbo，`core/src/model/tier.rs:28`）、`core/src/model/thinking.rs`（ThinkingEffort Off→Max，`core/src/model/thinking.rs:36`）、规则表 `core/src/model/routing_rules.json` / `tier_rules.json`
> - 检索：`core/src/kb/hybrid.rs`（BM25 + 向量 + RRF）、`core/src/kb/fusion.rs`（RRF_K=60）、记忆打分 `core/src/memory/scoring.rs`（`WEAK_EVIDENCE=0.35`，`core/src/memory/scoring.rs:65`）、嵌入后端 `core/src/memory/embedding.rs`
> - 缓存：`core/src/cache/semantic.rs`（三层缓存，语义阈值 0.92，`core/src/cache/semantic.rs:659`；网关路径强制 `semantic_enabled=false`，`core/src/cache/semantic.rs:593`）
> - 能力台账（最权威的现状声明）：`core/src/domain/capabilities.rs:176`
> - ANN 决策记录：`docs/prd/2026-11-30-kb-sqlite-vec-ann-evaluation.md`

---

## 1. 结论摘要

1. **这一轮最值钱的不是新模型，而是「已有模型 + 正确路由/预算」。** 智能体产品的成本与质量曲线，主要由「哪一档模型 × 多少思考预算」决定，而不是由你在本地实现什么算法决定。Marguerite 已有 `ModelTier` 三档与 `ThinkingEffort` 五档，缺的只是**把难度信号接到这两根旋钮上**，这不需要任何机器学习基础设施。
2. **GBDT/提升树是唯一值得引入的「学习算法」，但它的价值不在算法本身，在于把已有的手写打分换成有数据支撑的打分。** 学术侧有直接证据：RouteLLM 的路由器在某些场景把成本降低超过 2 倍而不损质量（[arXiv:2406.18665](https://arxiv.org/abs/2406.18665)），FrugalGPT 的级联可做到匹配最强单模型的同时省下高达 98% 成本（[arXiv:2305.05176](https://arxiv.org/abs/2305.05176)）。但**前提是先有决策日志与成功/失败标签**——`core/src/router/decision_log.rs` 已经具备记录能力，先补数据再谈模型。
3. **感知机、SVM 在智能体产品里是纯概念噪音**，唯一用途是帮助团队理解「线性分类器为什么在今天不再够用」（今天连路由都被 GBDT/LLM 取代）。不建议投入任何工程资源。
4. **检索层真正的瓶颈不是 ANN 索引，是「向量是假的」。** `core/src/domain/capabilities.rs:176` 自己写明：默认用 256 维特征哈希离线向量，语料超过 2000 块降级为纯 BM25，未接入 cross-encoder 重排。`docs/prd/2026-11-30-kb-sqlite-vec-ann-evaluation.md` 已把 ANN 迁移的触发条件写成可判定数字（>10 万 chunk 或 p95 > 50 ms）。**先换真嵌入模型，再谈重排，最后才谈 ANN**——顺序反了就是白投。
5. **思考不是免费午餐，而是可调度的算力预算。** test-time compute 综述指出当前模型对简单问题「过度思考」、对难问题「思考不足」，且推理路径的算力消耗常超过标准前向传播的 10 倍（[arXiv:2507.02076](https://arxiv.org/abs/2507.02076)）。产品形态的正确解法是**自适应思考预算**（思考 token 预算 / 思考模式都是这个形态），而不是全量开启。
6. **「验证器/奖励模型」在桌面智能体里，落地形态不是训 PRM，而是「可执行校验」。** DeepSeek-R1 论文明确把过程奖励模型（PRM）列为尝试过但未采用的路线：步骤难以通用定义、正确性难判断、重训奖励模型成本高、且易被 reward hacking（[arXiv:2501.12948](https://arxiv.org/abs/2501.12948)）。**能用测试/类型/结构校验判定的，就用 outcome 校验，不要自训奖励模型。**
7. **单次成功不代表可靠。** τ-bench 显示 SOTA function-calling agent 在真实域上成功率不足 50%，且高度不稳定（零售场景 pass^8 < 25%，[arXiv:2406.12045](https://arxiv.org/abs/2406.12045)）；MAST 用 1600+ 条跨 7 个框架的轨迹归纳出 14 种失败模式（[arXiv:2503.13657](https://arxiv.org/abs/2503.13657)）。产品上应做的是**失败分类 + 可判定的重试前自检**，不是「让模型再想一遍」。
8. **2026 年的行业重心已从「模型更聪明」转向「harness/环境更工程化」。** OpenAI 的 harness engineering 复盘写明：他们用 agent 写出了 0 行手写代码的产品内部 beta，首个提交落在 2025 年 8 月底（[openai.com/index/harness-engineering](https://openai.com/index/harness-engineering)）；Anthropic 的长任务 harness 复盘则明确指出「harness 里为模型能力不足写的补丁会随模型变强而过期」（[anthropic.com/engineering/managed-agents](https://www.anthropic.com/engineering/managed-agents)）。**结论：不要把预算压在自研算法上，压在让模型可被可靠驱动的环境、工具契约、可观测性上。**

---

## 2. 经典机器学习在智能体中的真实用途

总览：经典 ML 在今天的智能体产品里**只剩一个岗位——当「廉价的前置判断器」**。它必须满足三个条件：延迟 < 10ms、输出可解释、可离线评测。只要这个判断器「需要理解自然语言」的成分超过阈值，就应该交给 LLM，而不是继续加特征。

### 2.1 GBDT / 梯度提升树

- **原理一句话**：把多个弱学习器（通常深度 ≤ 几的决策树）串成加法模型，每棵树拟合前一轮的负梯度（残差），靠「提升」把偏差逐步压下去。
- **成熟度**：**生产级、极成熟**。XGBoost 是 2016 年的系统论文（[arXiv:1603.02754](https://arxiv.org/abs/1603.02754)），至今仍是表格数据的事实标准；LightGBM 提供直方图/GOSS/EFB 的工程化提速（[LightGBM 官方文档](https://lightgbm.cn/en/latest/index.html)）。
- **在智能体产品中的真实用途**：**难度估计与路由**——给定「意图 + 上下文长度 + 是否含图 + 历史档位 + 工具历史」等特征，预测「这条请求用便宜档是否会被用户否决」，从而决定调哪一档模型。学术侧的直接对应物是 LLM 路由：RouteLLM 用偏好数据训练轻量路由器，在若干基准上把成本降到 1/2 以下而质量基本不变，且换了强/弱模型后仍能迁移（[arXiv:2406.18665](https://arxiv.org/abs/2406.18665)）；FrugalGPT 的级联策略可做到匹配 GPT-4 表现的同时最高省 98% 成本，或同成本下准确率提升 4%（[arXiv:2305.05176](https://arxiv.org/abs/2305.05176)）。另一处用途是**成本模型**：`core/src/usage/live_counters.rs` 已按会话记 token 与预算占比（`budget_fraction()`），GBDT 可用来预测「这条任务最终会烧多少钱」，把预算熔断从阈值触发变成预测触发。
- **落地建议（Marguerite）**：
  1. **先做数据，不先做模型。** `core/src/router/decision_log.rs` 已能记录每次路由决策（`record(decision, session, turn_id, model_name)`）。补齐**结果标签**（用户是否否决/重试/改写/放弃）后，才谈得上训练。
  2. **训练放在 `server/`（Python 侧）**，导出为一张**决策表/阈值 JSON**，Rust 侧只读表做路由。理由：`core/Cargo.toml` 依赖树里**没有任何 ML 运行时**（无 onnx/xgboost/lightgbm/candle/tract），硬塞进核心引擎等于新增一条 native 依赖分发链路，与「单引擎 + 零额外 native 依赖」的红线冲突；而 `server/requirements.txt` 已是钉版清单，训练侧天然在那边。
  3. **第一版甚至不需要 GBDT**：先把 `routing_rules.json` 的 (intent × complexity) 规则表改成「带校准阈值的打分」（用决策日志回放离线选阈值），拿到收益后再判断复杂度是否值得上升。**这是本报告最高性价比的一步。**
- **不建议投入**：不要为了「路由」引入端到端神经路由器。Anthropic 的工程结论是：先找最简方案，路由这类工作流用规则/分类即可，模型驱动的自主性只在需要灵活决策时才值得（[anthropic.com/engineering/building-effective-agents](https://www.anthropic.com/engineering/building-effective-agents)）。

### 2.2 感知机（Perceptron）

- **原理一句话**：1958 年的线性二分类器，按权重对输入做加权和、过阈值输出类别，错分就调权重——即 SGD 下的一个特殊情形。
- **成熟度**：**教科书级（历史意义远大于工程意义）**。scikit-learn 至今仍提供 `sklearn.linear_model.Perceptron`（[官方 API 文档](https://scikit-learn.org/stable/modules/generated/sklearn.linear_model.Perceptron.html)）。
- **在智能体产品中的真实用途**：**几乎没有直接用途。** 它唯一的现实价值是解释「为什么今天的智能体不需要它」：感知机是硬阈值、线性、无隐层，遇到异或类问题即失败；而智能体的路由/工具选择面对的是高维、语义化、长尾分布的任务——要么用浅层但强特征的 GBDT，要么直接用 LLM。
- **落地建议**：**不建议投入**。保留为团队内部教学素材（用来说明「函数逼近的三个时代：线性→核方法→深度」），不进入代码库、不进入 PRD。

### 2.3 SVM（支持向量机）

- **原理一句话**：找最大间隔超平面把两类分开，靠核函数隐式映射到高维空间；代价由支持向量承担。
- **成熟度**：**成熟但已非默认选择**。scikit-learn 的 SVM 章节仍是最完整的工业级文档之一（[scikit-learn SVM 指南](https://scikit-learn.org/stable/modules/svm.html)）。
- **在智能体产品中的真实用途**：**唯一还站得住的场景是「小样本、低延迟、标签稀缺」的二分类子问题**，例如：给定一条日志/一个工具调用轨迹，判定「这属于失败类别 A 还是 B」。此时样本量可能在几百到几千条，SVM 比 GBDT 更省心，比 LLM 便宜几个数量级。
- **落地建议**：**低优先、条件触发**。若 §2.1 的失败分类确实出现「样本少 + 特征清晰」的子问题，SVM 可作为首选；如果样本过千，直接上 GBDT。**不建议**为了「统一技术栈」把 SVM 铺开。

### 2.4 梯度下降（SGD / Adam / AdamW）

- **原理一句话**：沿损失函数梯度的负方向迭代更新参数以最小化损失；Adam 用梯度的一阶/二阶矩做自适应步长（[arXiv:1412.6980](https://arxiv.org/abs/1412.6980)），AdamW 把权重衰减从梯度自适应解耦出来（[arXiv:1711.05101](https://arxiv.org/abs/1711.05101)）。
- **成熟度**：**成熟**（工程界默认是 AdamW / SGD-momentum）。
- **在智能体产品中的真实用途**：**产品侧几乎为零，供应链侧很重要**。你不需要训练任何模型，但你**选择/微调**嵌入模型、LoRA 适配器、蒸馏小模型时，优化器决定训练成本与稳定性。LoRA 原始论文给出的关键结论正是训练效率：相比 GPT-3 175B 全参数微调，LoRA 把可训练参数减少 10,000 倍、GPU 显存需求减少 3 倍，且**不引入额外推理延迟**（[arXiv:2106.09685](https://arxiv.org/abs/2106.09685)）。
- **落地建议**：**只做了解**（知道 SGD → Adam → AdamW 的演进与「解耦权重衰减」为何重要即可）。**唯一例外**：如果 §5.6 判定需要自训领域嵌入模型，优化器的选择才变成真实决策（此时默认选 AdamW）。

### 2.5 数据预处理（特征工程 / 归一化 / 缺失与异常处理）

- **原理一句话**：把原始输入清洗成尺度一致、无异常、可被模型直接消费的张量/特征表。
- **成熟度**：**成熟且被低估**——在梯度提升时代它往往比模型选择更影响结果。
- **在智能体产品中的真实用途**：**这是所有学习化路由/预测的前置条件**，且在此处恰恰有强约束：智能体的特征必须**不解析用户 prompt 内容**（隐私与注入面）、必须**可在线计算**（毫秒级）、必须**可回放**（能离线复算才能做评测）。`core/src/router/signals.rs` 现有的 `ClassifyInput` 信号（消息文本、路由历史、上一跳决策、粗估 token 数、是否含图）正是这样一个**低维、可回放**的特征面——这是本仓最好的资产。
- **落地建议**：**P0，立即做**。具体三步：(a) 给 `ClassifyInput` 补**不含语义的可观测特征**（档位、思考档、消息字符数桶、工具调用轮数、历史失败计数、是否图片），这些都可以在 `decision_log` 里落盘；(b) 为这些特征建立**离线回放评测集**；(c) 把「路由决策」的离线准确率/成本做成一个常驻指标。**没有这一层，GBDT 与任何学习化路由都无从谈起。**

### 2.6 经典 ML 的四个落点小结

| 落点 | 可用技术 | 成熟度 | Marguerite 现状 | 判断 |
|---|---|---|---|---|
| 路由（选模型/档位） | GBDT > SVM > 感知机 | 高 | 规则打分 `classify.rs`，有决策日志但缺结果标签 | **值得投入**，先补数据与离线回放 |
| 难度估计（要不要开深度思考） | GBDT / 校准打分 | 高 | `ThinkingEffort` 五档已存在但无自适应 | **值得投入**，零新依赖即可先做 |
| 失败预测（要不要重试/降级/上报） | GBDT / 规则分类 | 中高 | `core/src/model/failure_policy.rs` 已有五类失败分级与红线 | **先规则后模型**；`classify_observation()` 已是正确接缝 |
| 工具选择 | LLM 函数调用（主流） | 高 | `core/src/tools/` + MCP 客户端已具备 | **不建议自训**；用检索 + 工具检索（tool search）解决规模问题 |
| 成本模型 | 回归 / GBDT | 中 | `usage/live_counters.rs` 已按会话记账 | **值得投入**：预算熔断从阈值触发升级为预测触发 |

---

## 3. 深度学习与注意力/KV 机制对工程的影响

### 3.1 CNN（卷积网络）

- **原理一句话**：用局部连接的卷积核做特征提取，靠权重共享与层级池化获得平移不变性。
- **成熟度**：**成熟，但在大模型主链路上已被 Transformer 取代**；在视觉分支仍是主力（ResNet 是 2015 年的突破，[arXiv:1512.03385](https://arxiv.org/abs/1512.03385)）。
- **在智能体产品中的真实用途**：**视觉分支与像素级工具**。Marguerite 有 `core/src/tools/computer_use.rs`、`computer_use_loop.rs`、`computer_use_pilot.rs` 与 `core/src/tools/ocr_tool.rs`——屏幕理解与 OCR 是 CNN/ViT 时代的能力，但**产品层不需要自己训练 CNN**，需要的是：(a) 用视觉模型做**截图压缩/裁剪**（只把变化区域喂给模型，省 token）；(b) 用**帧差**（`core/src/tools/frame_diff.rs` 已存在）做 UI 状态判定。
- **落地建议**：**P1**——落地「截图裁剪 + 帧差 + 只喂增量」，这是纯工程（token 成本与延迟），不需要理解 CNN 内部。**不建议**自训 CNN。

### 3.2 CLIP（图文对比预训练）

- **原理一句话**：在海量图文对上用对比损失训练双编码器，把图像与文本映射到同一嵌入空间，从而支持零样本分类与跨模态检索（[arXiv:2103.00020](https://arxiv.org/abs/2103.00020)）。
- **成熟度**：**成熟且仍在被继承**（后续 DINOv2、SigLIP 继续补几何/语言对齐的短板）。
- **在智能体产品中的真实用途**：**视觉工具选择的语义底座**——让「截图里的这个按钮」能被文本检索到；以及**截图资产索引**（用户历史截图按语义检索，而不是靠文件名）。此外 CLIP 的**对比学习范式**（见 §5.5）是「如何用少量标注造出好嵌入」的通用方法论。
- **落地建议**：**P2（了解 + 小规模试用）**。若要做「视觉历史检索」，可直接用现成 CLIP 权重做基线，不要自己训。**不建议**把 CLIP 作为路由或难度判断的输入特征（那是给文本分类器做特征，不是 CLIP 的强项）。

### 3.3 多头注意力 → MHA / MQA / GQA

- **原理一句话**：多头注意力把 Q/K/V 投影到多个子空间并行做缩放点积再拼接；MQA 只保留一个 KV 头，GQA 是介于两者之间的分组折中（GQA 用约 5% 的原始预训练算力把已有 MHA 检查点上采样到质量接近 MQA 的 GQA，[arXiv:2305.13245](https://arxiv.org/abs/2305.13245)）。
- **成熟度**：**成熟且已成为行业标配**。
- **在智能体产品中的真实用途**：**间接但关键——它决定你能不能把长上下文跑便宜。** KV 头数越少，KV Cache 体积越小，于是「1M 上下文 + 多轮工具轨迹」才在预算内可行。FlashAttention 的结论也说明长上下文的真实瓶颈在 **IO 而非 FLOPs**（[arXiv:2205.14135](https://arxiv.org/abs/2205.14135)）。
- **落地建议**：**P2（供应链理解）**。你不实现注意力，但你在选模型时要会看两个数：**KV 头数/上下文单价** 与 **缓存命中价**。这直接决定「长任务是否该分段」。

### 3.4 KV Cache

- **原理一句话**：自回归解码时把历史 token 的 K/V 缓存起来，避免每步重算，把单 token 生成的复杂度从 O(n²) 降到 O(n)。
- **成熟度**：**成熟**。PagedAttention 把 KV Cache 做成虚拟内存式的分页管理，解决预留浪费与碎片（[arXiv:2309.06180](https://arxiv.org/abs/2309.06180)）。
- **在智能体产品中的真实用途**——**这是本节对 Marguerite 最值钱的一条**：
  1. **前缀缓存是省钱主杠杆。** 同一系统提示 + 同一工具定义 + 同一知识库前缀反复出现，命中缓存的读取价远低于输入价（Anthropic 官方定价表与 API Cookbook 记载缓存读取约为输入价的 1/10，即 90% 折扣，见 [platform.claude.com/docs/en/build-with-claude/prompt-caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching) 与 [claude-api-cookbook](https://claude-api-cookbook.vercel.app/claude-prompt-caching-vs-batch-api-savings)）。
  2. **Marguerite 已有对应机制**：`core/src/cache/` 的三层缓存，且 Tier 0 与网关 `gateway_prefix_cache()` 共享同一 `Arc<PrefixCache>`（`Arc::ptr_eq` 为真，见架构不变量 §3.8）。**KV Cache 的正确用法不是「多缓存点」，而是「保证前缀字节级稳定」**——系统提示、工具 schema、知识库注入段的顺序与内容一旦抖动，命中率就崩。
  3. **上下文预算就是 KV Cache 预算。** `core/src/model/context_budget_prompt.rs` 与 `core/src/memory/compact.rs` 决定注入多少历史，直接等于每轮要付的 KV 成本。
- **落地建议（P0，成本收益确定）**：
  - 对 `core/src/cache/` 做一次**前缀稳定性审计**：把「哪些字节在多轮之间会变」列出来（时间戳、会话 ID、随机排序的记忆条目、动态拼装的工具列表），尽量移出可缓存前缀。
  - 把**缓存命中率**当成一等产品指标（`cache.status` 已在回读），而不是内部日志。
  - **不要**把语义近似命中用到工具路径：`core/src/cache/semantic.rs:593` 已强制网关侧 `semantic_enabled=false`，因为近似命中会静默丢弃工具调用——这是正确性缺陷，不是性能问题。**本报告不建议改这一条。**

### 3.5 其它架构（ViT / MoE / SSM 等）

- **原理一句话**：ViT 把图像切成 patch 走 Transformer（[arXiv:2010.11929](https://arxiv.org/abs/2010.11929)）；MoE 让每个 token 只激活部分专家；SSM 用递归状态替代 KV Cache。
- **成熟度**：ViT **成熟**；MoE **已是前沿模型主流架构**；SSM **仍在验证期**。
- **在智能体产品中的真实用途**：ViT → 视觉分支的默认底座（供应链知识）；MoE → 解释「为什么大模型单价能低下来」（稀疏激活）；SSM → 解释「为什么未来可能出现无 KV Cache 的长上下文」。
- **落地建议**：**P3，仅做了解**。对产品决策的唯一影响是选型时的判断力：看到「便宜的大模型」先问是不是 MoE（参数多但激活少），看到「超长上下文很便宜」先问是不是 SSM/线性注意力。**不需要在仓库里实现任何一种。**

---

## 4. 推理、思考与验证机制

### 4.1 深度思考 / 推理模型的原理

- **原理一句话**：让模型在给出答案前先「想」，并用**可自动验证的奖励**（数学答案、代码能否通过测试）做强化学习，从而自发涌现出自我反思、验证、策略切换等推理模式，无需人工标注的思维链轨迹（[arXiv:2501.12948](https://arxiv.org/abs/2501.12948)）。
- **成熟度**：**成熟且已商品化**（各家 API 都提供 thinking 参数）。
- **在智能体产品中的真实用途**：**把「难任务」从「更贵的模型」换成「更长的思考」**，从而在同等模型档位内换质量。但代价明确：思考 token 要钱、要时间。
- **落地建议**：**P0——但产品形态是「预算」不是「开关」。** Marguerite 已有 `ThinkingEffort`（Off/Normal/Deep/XHigh/Max，`core/src/model/thinking.rs:36`）与 `ThinkingEffort::default_effort()` 按档位给默认值（`core/src/model/tier.rs`）。**正确做法是把「难度信号」接到档位上**，而不是给所有请求开 Max。

### 4.2 极限推理 / test-time compute（TTC）

- **原理一句话**：在推理时投入额外算力（多步分解、多路采样、搜索）来换取更高准确率，代价是算力成倍增长。
- **成熟度**：**方法成熟，落地形态仍在收敛**。综述把策略分为 L1 可控性（固定预算下怎么调）与 L2 自适应性（按难度动态伸缩），并指出当前模型的通病是「简单问题过度思考、困难问题思考不足」，推理路径的算力消耗常超过标准前向的 10 倍（[arXiv:2507.02076](https://arxiv.org/abs/2507.02076)）。
- **在智能体产品中的真实用途**：**难度自适应思考**——同一档模型，难题开到 Deep/Max，简单题开到 Off/Normal。产品收益有三块：省钱（避免给简单请求烧思考 token）、提速（降低首字延迟）、提质（难题不被预算掐断）。
- **落地建议（P0）**：
  - **难度信号必须便宜**：先用 `ClassifyInput` 里的廉价信号（意图、长度、是否有图、工具轮数、是否首次失败）做粗分档，不要为了「算准难度」再加一次 LLM 调用。
  - **把「过度思考」当 bug 修**：给 Off/Normal 档设上限，观察「简单请求的思考 token 占比」，这是可直接量化的省钱指标。
  - **不要**在桌面端自己实现多路采样 + 投票。self-consistency 有效但收益随任务而变（数学/组合推理最明显，[arXiv:2203.11171](https://arxiv.org/abs/2203.11171)），在开放式对话/代码库改造上收益常常不明显而成本翻倍。

### 4.3 思维链（CoT）

- **原理一句话**：在回答前生成中间推理步骤，把单一生成问题分解成多步，使模型在有监督的符号操作上表现出零样本推理能力（[arXiv:2201.11903](https://arxiv.org/abs/2201.11903)）。
- **成熟度**：**成熟**（已是推理模型的内建行为）。
- **在智能体产品中的真实用途**：**作为「可见的中间产物」而非「给人看的思考过程」**。产品上真正有用的是 CoT 的**结构化变体**：计划清单、工具调用序列、中间结论。
- **落地建议**：**P1（但不要新造）**：把已有的计划/任务状态（`core/src/plan/`、`core/src/orchestration/task_state.rs`、`core/src/orchestration/dag.rs`）当作 CoT 的载体。Anthropic 的经验是：**工作流（workflow）适合良定义任务，agent 适合需要灵活决策的任务**，并建议优先用最简单的方案、只在必要时增加复杂度（[anthropic.com/engineering/building-effective-agents](https://www.anthropic.com/engineering/building-effective-agents)）。Marguerite 的 `Orchestrator::analyze`（离线、不调 LLM）正是这条纪律的体现。

### 4.4 自洽性（self-consistency）与树搜索

- **原理一句话**：采样多条推理路径，再对答案做边缘化投票，用「多条不同路径殊途同归」作为正确性信号（[arXiv:2203.11171](https://arxiv.org/abs/2203.11171)）；Tree of Thoughts 把搜索显式展开成树并做前瞻评估（[arXiv:2305.10601](https://arxiv.org/abs/2305.10601)）。
- **成熟度**：**自洽性成熟且便宜可用**；ToT **研究成熟、产品化价值有限**。
- **在智能体产品中的真实用途**：**自洽性最实用的副产品不是「更准」，而是「分歧度」**——多条路径不一致 = 高风险信号 = 可以触发升级（换更强模型/开更深度思考）或请求澄清。**这个「分歧即信号」的用法，比用它投票更值钱**，因为它直接服务于失败预测。
- **落地建议（P1）**：在**单次高价值请求**上开 2–3 条候选并比较一致性，用作「是否升级」的触发条件。**不建议**全量开启（成本翻倍，且开放任务上收益差）。

### 4.5 验证器 / 奖励模型

- **原理一句话**：训练一个模型给候选答案打分，用于 Best-of-N 挑选；过程奖励模型（PRM）给推理的**每一步**打分（「Let's Verify Step by Step」用 80 万步级人工标注训练 PRM，在 MATH 子集上解出 78%，[arXiv:2305.20050](https://arxiv.org/abs/2305.20050)）；Generative Verifiers 把奖励建模改写成 next-token 预测以复用 LLM（[arXiv:2408.15240](https://arxiv.org/abs/2408.15240)）。
- **成熟度**：**研究成熟，产品落地弱**。DeepSeek-R1 明确把 PRM 列为尝试过但未采用的路线：步骤在通用推理上难以定义、正确性难判断、重训奖励模型成本高，且其优势相对于额外算力开销有限；同时指出这类模型**仍适合用于候选重排与搜索引导**（[arXiv:2501.12948](https://arxiv.org/abs/2501.12948)）。
- **在智能体产品中的真实用途**：**「验证器」在桌面智能体里应该被替换为「可执行校验器」**——编译通过、测试通过、JSON schema 合法、文件存在、截图目标存在、策略允许。这与 Marguerite 现有的 `core/src/guard/`（`syntax.rs` / `semantic.rs` / `fact.rs` / `permission_matrix.rs` / `tool_intent.rs`）与治理双闭环（PlanGate / CompletionGate）天然同构。
- **落地建议（P0/P1）**：
  - **做**：把「完成判据」从「模型说完成了」换成「校验器通过」。这不训练任何模型，却直接降低不可靠交付。
  - **做（低成本版自洽性）**：用规则化的 outcome 校验做 Best-of-2（例如两次生成都要通过 schema 校验才采纳）。
  - **不建议**：自训 PRM/奖励模型。没有足够的、可验证的领域标注，训出来的奖励模型会引入 reward hacking 且无法审计——与本仓「能力声明必须可验证」的纪律（`scripts/check-capability-claims.py`、`check_mcp_honesty` 门禁）冲突。
  - **不要**用 LLM-as-a-Judge 当唯一验收：其可靠性需要专门评估（MT-Bench/Chatbot Arena 的研究给出了评估方法，[arXiv:2306.05685](https://arxiv.org/abs/2306.05685)），在本仓它只能作为**辅助信号**，不能作为闸门。

### 4.6 可靠性与失败分类（比「更强的模型」更该先投）

- **原理一句话**：真实域智能体的失败不是单点 bug，而是可分类的模式集合：τ-bench 用对话终态比对目标态给出 pass^k 可靠性指标，并指出 SOTA function-calling agent 成功率不足 50%、零售场景 pass^8 < 25%（[arXiv:2406.12045](https://arxiv.org/abs/2406.12045)）；MAST 从 7 个框架的 1600+ 条轨迹中归纳出 14 种失败模式、3 大类（系统设计问题 / 智能体间失配 / 任务验证），标注一致性 kappa = 0.88（[arXiv:2503.13657](https://arxiv.org/abs/2503.13657)）。
- **在智能体产品中的真实用途**：**给失败装上名字**，从而把「偶发抽风」变成「可统计、可归因、可被门禁拦截的问题」。这是 §2.6 中「失败预测」落地的前提。
- **落地建议（P0，零模型成本）**：
  - 把 `core/src/model/failure_policy.rs` 的五类失败（能力不足 / 上下文超限 / 策略拒绝 / 工具缺失 / 传输错误）与 MAST 的三大类做一次映射，写进失败台账。
  - 把 **pass^k 思路**落成常驻指标：同一意图的请求，按 k 次重试统计「每次都过」的比例，而不是只统计平均成功率——**只报平均成功率的验收是不合格的**。
  - `core/src/model/failure_policy.rs` 已有的红线（`PolicyRefused` 永不自动重试、永不静默吞掉）应保持为硬约束，任何学习化重试策略都不得越过。

---

## 5. 检索与表示

### 5.1 稠密（向量）表示

- **原理一句话**：把文本映射到固定维稠密向量，用余弦/内积衡量语义相似度。
- **成熟度**：**成熟**。BEIR 基准显示零样本检索任务差异极大（[arXiv:2104.08663](https://arxiv.org/abs/2104.08663)）；现代嵌入模型已能用弱监督对比学习训练（E5，[arXiv:2212.03533](https://arxiv.org/abs/2212.03533)），BGE-M3 同时支持稠密、多向量与稀疏三种检索并覆盖 100+ 语言（[arXiv:2402.03216](https://arxiv.org/abs/2402.03216)）。
- **在智能体产品中的真实用途**：**语义召回**（用户说法与文档写法不一致时仍能召回）、**记忆召回**（同义改述）、**语义缓存**（近似前缀复用）。
- **落地建议（P0，本报告第一优先）**：**把特征哈希换成真嵌入模型**。依据全部来自本仓自身：
  - `core/src/domain/capabilities.rs:176` 明确写着「默认使用 256 维特征哈希离线向量……未接入独立 cross-encoder 重排模型」；
  - `core/src/memory/scoring.rs` 的文档注释写得更狠：默认后端「在**零词面重合**的句子上根本区分不了『同族改述』和『彻底无关』」（同族改述 p50 0.137 vs 异族无关 p50 0.104），并明确称这是「**诚实的空白，不是退步**——这条能力要靠真嵌入模型拿到，翻那个常量即可」。
  - **因此**：接一个真嵌入后端（`core/src/memory/embedding.rs` 的 `EmbeddingProvider` 已是现成 DI 接缝），先在 `recall_probe` 上复跑那张常驻测量表，让测量自己变红/变绿。**这一步的收益是确定的，代价是接一个 provider。**

### 5.2 稀疏表示

- **原理一句话**：用高维稀疏词项权重（如 BM25 的词频-逆文档频率）表示文档，匹配靠词项重叠。
- **成熟度**：**成熟且不可替代**——精确词、专有名词、路径、报错码、函数名这类 query，稀疏检索显著优于稠密。
- **在智能体产品中的真实用途**：**代码库/知识库的主力检索路径**。代码检索里标识符精确匹配是刚需，稠密检索容易「语义相近但符号不同」。
- **落地建议**：**保持现状并强化**。`core/src/kb/hybrid.rs` 的 BM25 路线已有查询缓存（容量 64）与贡献度回读，方向正确。**注意能力台账里的降级事实**：「语料超过 2000 块时降级为纯 BM25」——即当前语料稍大就只剩词面路径，**这是「记忆像不存在」的直接原因之一**。

### 5.3 混合检索与 RRF

- **原理一句话**：BM25 与向量各自召回，再按名次做 Reciprocal Rank Fusion（`Σ weight/(k+rank)`，标准 k=60）合并次序。
- **成熟度**：**成熟**。RRF 出自 Cormack 等人 2009 年的工作（[论文 PDF](https://plg.uwaterloo.ca/~gvcormac/cormacksigir09-rrf.pdf)）。
- **在智能体产品中的真实用途**：**取长补短的默认解**——词面保精确、语义保召回，融合保次序。
- **落地建议**：**保持现状，不改算法**。`core/src/kb/fusion.rs` 的注释已经踩过两个真实的坑并记录在案：(1) RRF 分数被压进约 `[0, N/61]`，**不能**当「相关性绝对判据」；(2) 记忆侧评审阶段**明确推翻了 RRF 方案**，理由是标度不可比且规则二在 RRF 标度上无法成立（`core/src/memory/scoring.rs` 文档）。**本报告完全同意这一判断，不建议在记忆侧引入 RRF。** 建议只做一件事：把 `Route`/`contributions` 的**多路贡献度**在 UI 上如实回读（已具备字段），让用户能回答「这次是词面救的还是语义救的」。

### 5.4 重排（reranking）

- **原理一句话**：召回阶段粗排 top-k，再用更贵但更准的模型（如 cross-encoder）精排。
- **成熟度**：**成熟、标准组件**（如 Cohere Rerank，[官方文档](https://docs.cohere.com/docs/rerank-overview)）。
- **在智能体产品中的真实用途**：**提升注入上下文的相关性密度**——在长上下文里，减少 5–10 条无关内容就是直接省 token + 降干扰。
- **落地建议（P1，前置条件明确）**：
  - **先决条件**：真嵌入 + 可复现的召回评测集。`core/src/domain/capabilities.rs:176` 已把「未接入独立 cross-encoder 重排模型」记为能力缺口，这是正确的诚实记账方式。
  - **成本控制**：只对 top-10 重排，且对「闲聊/简单问答」路径不重排。
  - **不要**把重排模型塞进 `core` 的依赖树；按 §2.1 的同一条纪律，模型侧放 `server/` 或走 provider，核心只读结果。
  - **风险**：重排会改变注入顺序 → 影响前缀缓存命中 → 抵消掉一部分重排带来的 token 节省。**必须与 §3.4 的前缀稳定性一起评测，否则收益可能为负。**

### 5.5 对比学习

- **原理一句话**：构造「正样本对 vs 负样本对」，拉近正对、推远负对，把表示学习变成自监督任务（SimCLR，[arXiv:2002.05709](https://arxiv.org/abs/2002.05709)）；CLIP 把这招用在图文上，[arXiv:2103.00020](https://arxiv.org/abs/2103.00020)）。
- **成熟度**：**方法成熟，自训成本高**。
- **在智能体产品中的真实用途**：**当通用嵌入在你的领域上不够好时的备选**——用「同一问题的成功轨迹/失败轨迹」「同一工具的不同参数调用」构造正负对。
- **落地建议（P2，条件触发）**：**只有在**「接入现成嵌入模型后，`recall_probe` 仍显示改述档召回不合格」时，才评估自训对比嵌入；且必须先有 §2.5 的标签体系。**不建议**在没有评测基线的情况下自训——那只会得到一个无法证伪的模型。

### 5.6 检索层落地顺序（Marguerite 专用结论）

| 顺序 | 动作 | 触发/依据 | 状态 |
|---|---|---|---|
| 1 | 接真嵌入模型（E5/BGE-M3 类）替换特征哈希 | `core/src/domain/capabilities.rs:176`；`core/src/memory/scoring.rs` 自陈的「诚实空白」 | **立即做** |
| 2 | 复跑 `recall_probe` 常驻测量，按测量结果调阈值 | 仓库既有纪律：改常量前先让测量变红 | 随 1 |
| 3 | 去掉「语料 > 2000 块降级为纯 BM25」的硬降级 | 同上；降级是「记忆像不存在」的直接成因 | 随 1 |
| 4 | 引入 cross-encoder 重排（top-10） | 需先有召回评测集；与前缀稳定性一起评测 | 排在 1–3 之后 |
| 5 | 语义缓存 Tier 2 考虑开启（仍限非工具路径） | `core/src/cache/semantic.rs:593` 的网关硬约束保持不变 | 排在 1 之后 |
| 6 | ANN（sqlite-vec `vec0`） | `docs/prd/2026-11-30-kb-sqlite-vec-ann-evaluation.md` 的 T1/T2/T3 全部满足才启动 | **暂不启动** |

> ⚠️ 一条容易被忽略的事实：`core/Cargo.toml` 里虽然已钉 `sqlite-vec = "0.1.9"`，但同处注释写明「**vec0 只有 brute-force 无 ANN**」。也就是说，即便命中 T1，当前 `vec0` 方案也不是 ANN 方案。**这不改变「暂不引入」的结论，但说明 PRD 的 T1 触发条件需要重新审一次。**

---

## 6. 2015–2026 关键节点时间线（带来源）

| 时间 | 节点 | 来源 | 对 Marguerite 的意义 |
|---|---|---|---|
| 2015-03 | 知识蒸馏（用小模型学大模型的软目标） | [arXiv:1503.02531](https://arxiv.org/abs/1503.02531) | 蒸馏是「本地小模型做草稿」的理论前提；仅在 §4 提到推测解码时需要 |
| 2015-12 | ResNet（残差网络） | [arXiv:1512.03385](https://arxiv.org/abs/1512.03385) | 视觉分支的工程底座 |
| 2017-06 | **Attention Is All You Need**（Transformer） | [arXiv:1706.03762](https://arxiv.org/abs/1706.03762) | 一切后续的共同底座：注意力、K/V、KV Cache 都源于此 |
| 2018-10 | BERT（双向预训练） | [arXiv:1810.04805](https://arxiv.org/abs/1810.04805) | 嵌入质量的第一次跃升；今天选嵌入模型的参照系 |
| 2020-02 | SimCLR（对比学习） | [arXiv:2002.05709](https://arxiv.org/abs/2002.05709) | §5.5 自训嵌入的方法论 |
| 2020-05 | GPT-3（上下文学习） | [arXiv:2005.14165](https://arxiv.org/abs/2005.14165) | 提示工程成为产品手段的起点 |
| 2020-05 | CLIP（图文对比对齐） | [arXiv:2103.00020](https://arxiv.org/abs/2103.00020) | 视觉分支与跨模态检索 |
| 2021-06 | **LoRA**（低秩适配） | [arXiv:2106.09685](https://arxiv.org/abs/2106.09685) | 让「自训适配器」从理论变成可能（可训练参数少 10,000×、显存少 3×、无推理延迟） |
| 2021-10 | ViT | [arXiv:2010.11929](https://arxiv.org/abs/2010.11929) | 视觉分支的当前默认底座 |
| 2022-01 | Chain-of-Thought Prompting | [arXiv:2201.11903](https://arxiv.org/abs/2201.11903) | 推理能力的第一次可编程化 |
| 2022-03 | **InstructGPT / RLHF** | [arXiv:2203.02155](https://arxiv.org/abs/2203.02155) | 「对齐」成为模型能力的一部分；本仓 `skills/`、系统提示纪律的来源 |
| 2022-03 | Self-Consistency | [arXiv:2203.11171](https://arxiv.org/abs/2203.11171) | 多候选 + 投票；更实用的副产品是「分歧即风险信号」 |
| 2022-10 | **ReAct**（推理与行动交织） | [arXiv:2210.03629](https://arxiv.org/abs/2210.03629) | 工具调用型 agent 的范式原型 |
| 2022-11 | **ChatGPT** 发布 | [openai.com/index/chatgpt](https://openai.com/index/chatgpt) | 消费级智能体工作台的普及起点 |
| 2022-11 | 推测解码（草稿模型 + 目标模型并行校验） | [arXiv:2211.17192](https://arxiv.org/abs/2211.17192) | 延迟优化；桌面端自托管草稿模型的唯一路径 |
| 2022-12 | E5（弱监督对比文本嵌入） | [arXiv:2212.03533](https://arxiv.org/abs/2212.03533) | §5.1 真嵌入候选 |
| 2023-02 | Toolformer（模型自学用工具） | [arXiv:2302.04761](https://arxiv.org/abs/2302.04761) | 工具选择的「学习」路线；今天实践中由函数调用接管 |
| 2023-03 | GPT-4 技术报告 | [arXiv:2303.08774](https://arxiv.org/abs/2303.08774) | 工具/多模态能力的工程化基线 |
| 2023-03 | LLM-as-a-Judge / MT-Bench | [arXiv:2306.05685](https://arxiv.org/abs/2306.05685) | 评估手段；**只能作辅助信号，不能当闸门** |
| 2023-05 | Tree of Thoughts | [arXiv:2305.10601](https://arxiv.org/abs/2305.10601) | 显式搜索；研究价值 > 产品价值 |
| 2023-05 | **Let's Verify Step by Step**（PRM800K） | [arXiv:2305.20050](https://arxiv.org/abs/2305.20050) | 过程奖励的开山之作；**产品上不落地**（见 §4.5） |
| 2023-06-13 | **OpenAI 函数调用** | [openai.com/blog/function-calling-and-other-api-updates](https://openai.com/blog/function-calling-and-other-api-updates) | 工具调用的标准化起点；MCP 的直接前身 |
| 2023-09 | **vLLM / PagedAttention** | [arXiv:2309.06180](https://arxiv.org/abs/2309.06180) | KV Cache 分页管理；长上下文的吞吐经济学 |
| 2023-10 | SWE-bench | [arXiv:2310.06770](https://arxiv.org/abs/2310.06770) | 真实代码任务评测；agent 能力的主要分水岭 |
| 2023-11 | Reflexion（语言式强化学习） | [arXiv:2303.11366](https://arxiv.org/abs/2303.11366) | 「把失败写回记忆」的早期形式；与本仓记忆/经验层同源 |
| 2024-02 | BGE-M3（稠密+多向量+稀疏统一） | [arXiv:2402.03216](https://arxiv.org/abs/2402.03216) | §5.1 真嵌入候选（多语言友好） |
| 2024-03 | Anthropic **Prompt Caching** | [anthropic.com/news/prompt-caching](https://www.anthropic.com/news/prompt-caching) / [官方定价文档](https://platform.claude.com/docs/en/build-with-claude/prompt-caching) | **缓存读取约 90% 折扣** → 前缀稳定性直接等于成本 |
| 2024-03 | AgentBench | [arXiv:2308.03688](https://arxiv.org/abs/2308.03688) | 多环境 agent 评测 |
| 2024-08 | **Generative Verifiers** | [arXiv:2408.15240](https://arxiv.org/abs/2408.15240) | 奖励建模的 next-token 化；仍是研究态 |
| 2024-08 | 增强工具使用（Tool Search / Programmatic Tool Calling） | [anthropic.com/engineering/advanced-tool-use](https://www.anthropic.com/engineering/advanced-tool-use) | **工具定义与结果可吞掉 50,000+ token** → 工具规模必须靠检索化解 |
| 2024-10-22 | **Anthropic computer use**（Claude 3.5 Sonnet 公开测试版） | [anthropic.com/news/3-5-models-and-computer-use](https://www.anthropic.com/news/3-5-models-and-computer-use) | 桌面智能体的 GUI 能力线；对应本仓 `tools/computer_use*` |
| 2024-11-25 | **MCP 发布**（开放标准） | [anthropic.com/news/model-context-protocol](https://www.anthropic.com/news/model-context-protocol) | 本仓 `core/src/mcp/` 的标准依据 |
| 2025-01 | **DeepSeek-R1**（纯 RL 激励推理） | [arXiv:2501.12948](https://arxiv.org/abs/2501.12948) | 推理模型路线；也是「PRM 被明确列为未采用路线」的一手来源 |
| 2025-01 | UI-TARS（原生 GUI 智能体） | [arXiv:2501.12326](https://arxiv.org/abs/2501.12326) | GUI agent 的开源基线 |
| 2025-03 | **MAST**（多智能体失败分类法） | [arXiv:2503.13657](https://arxiv.org/abs/2503.13657) | 失败分类 → 本仓失败台账的方法论来源 |
| 2025-06 | RouteLLM（偏好数据训路由器） | [arXiv:2406.18665](https://arxiv.org/abs/2406.18665) | §2.1 学习化路由的直接证据 |
| 2025-07 | **test-time compute 综述**（可控性 L1 / 自适应 L2） | [arXiv:2507.02076](https://arxiv.org/abs/2507.02076) | §4.2 思考预算的产品化框架 |
| 2025-08 | **GPT-5**（思考内建） | [openai.com/gpt-5](https://openai.com/gpt-5/) | 思考成为模型的默认属性 → 预算必须显式管理 |
| 2025-11 | 增强工具使用三件套（Tool Search / Programmatic Tool Calling / Tool Use Examples） | [anthropic.com/engineering/advanced-tool-use](https://www.anthropic.com/engineering/advanced-tool-use) | 工具规模化的官方解法：**按需检索工具定义**，而不是全量塞进上下文 |
| 2025-12-09 | **MCP 捐入 Linux Foundation 下的 Agentic AI Foundation（AAIF）** | [linuxfoundation.org 新闻稿](https://www.linuxfoundation.org/press/linux-foundation-announces-the-formation-of-the-agentic-ai-foundation) / [MCP 官方博客](https://github.com/modelcontextprotocol/modelcontextprotocol) | 协议治理中立化；>10,000 个活跃公共 MCP 服务器、>75 个 Claude 连接器 |
| 2026-01 | **Harness engineering**（OpenAI 复盘） | [openai.com/index/harness-engineering](https://openai.com/index/harness-engineering) | 0 行手写代码的内部产品；首提交 2025-08 末；**行业重心从模型转向 harness** |
| 2026-07-24 | **Claude Opus 5** 上线 | [platform.claude.com release notes](https://platform.claude.com/docs/en/release-notes/claude-apps) / [anthropic.com/news/claude-opus-5](https://www.anthropic.com/news/claude-opus-5) | 智能体档模型继续降价/提效 → 路由策略要能快速重排 |
| 2026-07-28 | **MCP 规范修订 2026-07-28** | [modelcontextprotocol.io/specification/2026-07-28.md](https://modelcontextprotocol.io/specification/2026-07-28.md) | **本仓 `core/src/mcp/` 对标的最新规范版本** |
| 2026-09-01 | Claude Fable 5.1 / Mythos 5.1 上线 | [support.claude.com release notes](https://support.claude.com/en/articles/12138966-release-notes) | 档位继续细分 → `ModelTier` 三档可能需要重新映射 |
| 2026-09 | **GPT-6**（Astra / Sol / Luna） | [openai.com/gpt-5](https://openai.com/gpt-5/)（官方已标注 GPT-6 为最新模型） / [Model Release Notes](https://help.openai.com/en/articles/9624314-model-release-notes) | 选型基线整体上移 |
| 2026-10-22 | **Agent Skills 捐入 AAIF**（70+ 智能体平台采用） | [anthropic.com/news/donating-agent-skills-to-the-agentic-ai-foundation](https://www.anthropic.com/news/donating-agent-skills-to-the-agentic-ai-foundation) | 本仓 `skills/` 目录走的是同一条路线：**技能是渐进披露的知识载体** |
| 2026-12 | Claude 5.2 / 5.5 系列迭代；Anthropic 公开「用预训练 loss 衡量能力以规划前沿」及其取舍 | [anthropic.com/news](https://www.anthropic.com/news) / [Measuring model capabilities for pacing the frontier](https://www.anthropic.com/research/measuring-capabilities-pacing-frontier) | loss 类代理指标**有已知取舍**，不要拿它当能力保证 |

> 时间线只保留与「桌面智能体产品」有工程含义的节点；纯学术节点（如 dropout、batchnorm）已刻意省略。

---

## 7. 投入优先级表

评级口径：**P0 = 立即做（投入小、收益确定、多数不需新依赖）**；**P1 = 排期验证**；**P2 = 了解/条件触发**；**P3 = 不建议投入**。

| 技术 | 原理一句话 | 成熟度 | 对 Marguerite 的现实收益 | 建议 | 首个落地锚点 |
|---|---|---|---|---|---|
| **自适应思考预算（TTC L2）** | 按难度动态伸缩推理时算力 | 高（产品化成熟） | 省钱 + 降首字延迟 + 难题不被掐断；模型已内建 thinking 参数 | **P0** | `core/src/model/thinking.rs:36` + `tier.rs::default_effort()`；用 `ClassifyInput` 廉价信号分档 |
| **前缀稳定性审计 / 前缀缓存** | 命中缓存的读取价约为输入价 1/10 | 高 | 桌面智能体最直接的省钱杠杆；缓存命中的前提是字节级稳定 | **P0** | `core/src/cache/`、`core/src/cache/semantic.rs:593`（网关硬约束保持） |
| **真嵌入模型接入** | 稠密向量表达语义 | 高 | 直接补上「同族改述召回不了」与「KB >2000 块降级纯 BM25」两处硬伤 | **P0** | `core/src/memory/embedding.rs`（`EmbeddingProvider` 接缝）；`core/src/domain/capabilities.rs:176` |
| **可执行校验器（outcome 校验）** | 用测试/schema/权限判定完成 | 高（工程实践） | 把「模型说完成了」换成「校验器通过」，直接降不可靠交付 | **P0** | `core/src/guard/`（syntax/semantic/fact/permission_matrix）+ 治理双闭环 |
| **失败分类与 pass^k 指标** | 把失败装上名字并统计稳定性 | 中高 | 让质量数字可信；只报平均成功率的验收不合格 | **P0** | `core/src/model/failure_policy.rs`（五类失败）、`core/src/usage/live_counters.rs` |
| **特征/信号工程 + 离线回放评测集** | 把可回放的廉价特征变成表 | 高 | **所有学习化的前置条件**；零依赖 | **P0** | `core/src/router/signals.rs`（`ClassifyInput`）、`core/src/router/decision_log.rs` |
| **GBDT / 梯度提升路由** | 加法树模型拟合难度/成败 | 高 | 成本可降一半量级（RouteLLM/FrugalGPT 证据）；替换手写打分 | **P1**（先 P0 数据） | 训练放 `server/`，导出决策表给 `core/src/model/routing_rules.json` |
| **cross-encoder 重排** | 粗排后精排 | 高 | 提升注入相关性密度 → 省 token、降干扰 | **P1** | KB `search_hybrid` 之后；与前缀稳定性一起评测 |
| **混合检索 + RRF** | BM25 与向量按名次融合 | 高 | 已具备；词面保精确、语义保召回 | **维持现状**，不改算法 | `core/src/kb/hybrid.rs`、`fusion.rs`（RRF_K=60） |
| **成本预测模型** | 预测任务最终花费 | 中 | 预算熔断从阈值触发 → 预测触发 | **P1** | `core/src/usage/live_counters.rs`（`budget_fraction()`） |
| **自洽性/多候选（分歧即风险）** | 多路采样后看分歧 | 高 | 分歧度可作为「是否升级/澄清」的触发信号 | **P1**（仅高价值单次请求） | 配合 §4.2 升级路径 |
| **工具定义按需检索（tool search）** | 不全量塞工具定义，改按需加载 | 高（官方能力） | 工具规模化的正解；Anthropic 记载工具定义与结果可吞 50,000+ token | **P1**（对齐 MCP 2026-07-28 规范） | `core/src/mcp/`（catalog/registry）、`core/src/tools/` |
| **LoRA / 适配器微调自有模型** | 低秩增量微调（参数少 10,000×） | 高 | 仅当有**稳定高频**私有任务且有足量标注时才可能回本 | **P2**（条件触发） | 需要先有评测集与 MLOps；`core/` 无 ML 依赖是硬约束 |
| **对比学习自训领域嵌入** | 正负样本对拉近推远 | 高（方法）/ 高（成本） | 仅当现成嵌入在 `recall_probe` 上仍不合格 | **P2**（条件触发） | 必须先有标签体系与评测基线 |
| **推测解码 / 本地草稿模型** | 小模型草稿、大模型并行校验 | 中高（研究成熟，产品需自托管） | 延迟优化 | **P2**（观望） | 供应商不暴露 KV 接口则不可行；桌面端自托管成本高 |
| **ANN 索引（sqlite-vec `vec0`）** | 近似最近邻加速 | 中 | 当前语料规模下**不是瓶颈**；且 `vec0` 只有 brute-force | **暂不启动** | `docs/prd/2026-11-30-kb-sqlite-vec-ann-evaluation.md` 的 T1/T2/T3 |
| **SVM** | 最大间隔 + 核 | 高 | 仅「小样本 + 特征清晰」的二分类子问题 | **P2**（条件触发） | 失败分类子问题出现时再考虑 |
| **自训 PRM / 奖励模型** | 给候选/步骤打分 | 研究成熟、产品弱 | 训练成本高、易 reward hacking、不可审计 | **不建议投入** | R1 论文明确列为未采用路线 |
| **感知机** | 线性硬阈值分类 | 教科书 | 无 | **不建议投入** | 仅作团队教学素材 |
| **CNN / ViT / MoE / SSM 自研实现** | 视觉与高效架构 | 高 | 产品层无需实现 | **不建议投入** | 只需供应链理解与选型判断 |
| **LLM-as-a-Judge 作唯一闸门** | 用 LLM 评 LLM | 中 | 可靠性需专门评估 | **不建议单独使用** | 只能作辅助信号 |

---

## 8. 未覆盖与待验证

### 8.1 本报告的边界（诚实声明）

1. **只做了外部研究 + 仓库只读盘点。** 未运行 `scripts/verify.sh`、未构建、未测试（任务约束）。因此本报告**不构成任何「完成/通过」声明**，也未验证任何仓库改动。
2. **未做代码级审计。** 上面所有「现状」陈述均来自源码阅读与文件头注释（例如 `core/src/memory/scoring.rs` 的 p50/精确率数字来自其文档注释所记录的实测，**未在本次会话复跑 `recall_probe`**）。`docs/prd/2026-11-30-kb-sqlite-vec-ann-evaluation.md` 的 T1 判定条件也**未复测**。
3. **未覆盖的算法主题**：BatchNorm/Dropout 等正则化细节、CNN 具体架构变体（ResNet/ResNeXt/Wide）、目标检测与分割（GUI 元素定位）、强化学习中的 PPO/DPO 具体实现对比、知识图谱嵌入（TransE/R-GCN）、联邦学习、因果推断。其中与智能体产品最相关的一项——**GRPO 与 PPO 在推理训练中的差异**（DeepSeek-R1 使用 GRPO 类方法，[arXiv:2501.12948](https://arxiv.org/abs/2501.12948)）——本报告只做提及，未展开，因为自训推理模型已被判定为 P3。
4. **未做成本核算。** 表中的「收益」均为相对判断（如「成本降一半量级」引自 RouteLLM/FrugalGPT 的公开实验条件），**不是**对 Marguerite 的成本预测。Marguerite 的真实单价、缓存命中率、档位分布需从 `usage/` 的实测数据得出。

### 8.2 待验证清单（按优先级）

| # | 待验证项 | 为什么重要 | 怎么验证（只读/低风险） |
|---|---|---|---|
| V1 | 真嵌入模型能否在 `recall_probe` 上把「同族改述」档从当前 0% 拉起来 | `core/src/memory/scoring.rs` 自陈这是「诚实空白」 | 换 `EmbeddingProvider` 后复跑既有常驻测量，**让测量先变红**再改阈值 |
| V2 | `ClassifyInput` 现有信号与「最终是否被用户否决」的相关性 | 决定 GBDT 是否值得做 | 用 `decision_log` + 会话结果做离线相关性分析 |
| V3 | 前缀抖动的具体字节来源（时间戳 / 记忆顺序 / 工具列表排序） | 直接决定缓存命中率 | 对同一会话连续两轮的实际请求做**字节级 diff** |
| V4 | KB 的「语料 > 2000 块降级为纯 BM25」在真实工作区里触发频率 | 决定 §5.6 第 3 步的优先级 | 读 KB 状态接口的 chunk 计数分布 |
| V5 | `sqlite-vec 0.1.9` 的 `vec0` 是否确为 brute-force（PRD 的 T1 触发条件是否仍成立） | 直接影响 ANN 决策 | 读 crate 文档/源码确认能力边界，必要时重写 PRD 的 T1 |
| V6 | 本仓 MCP 客户端对齐的是哪一版规范（是否有 2026-07-28 修订的新增能力未跟进） | 协议演进快，落后会导致能力缺口 | 对照 `https://modelcontextprotocol.io/specification/2026-07-28.md` 逐条核 `core/src/mcp/` |
| V7 | 当前档位映射（`tier_rules.json` 里的模型名）是否仍对得上 2026 年末的供应商清单 | 模型名漂移会让路由静默落空 | 跑 `model_id_guard.rs` 的清单校验（该守卫已存在） |
| V8 | 「增强工具使用」（tool search / programmatic tool calling）是否已可接入 | 工具规模化的官方解法，成本直接相关 | 查供应商 API 文档是否支持，并与 `core/src/mcp/catalog.rs` 的工具清单规模比对 |

### 8.3 本报告最重要的一句话

> 这一轮最值得做的不是「引入新算法」，而是**把已有的三根旋钮（档位、思考预算、检索质量）接到已有的诚实测量上**。Marguerite 的纪律（`recall_probe` 常驻测量、能力台账如实记账、`check-capability-claims.py` 拦截夸大声明）已经比大多数团队做得更到位；**算法投入的唯一正确方向，是让这些测量能测出一个更好的产品，而不是让台账写出一个更大的故事。**

---

### 附：来源索引（按主题）

- 注意力/架构/KV：Attention ([1706.03762](https://arxiv.org/abs/1706.03762))、GQA ([2305.13245](https://arxiv.org/abs/2305.13245))、FlashAttention ([2205.14135](https://arxiv.org/abs/2205.14135))、PagedAttention ([2309.06180](https://arxiv.org/abs/2309.06180))、ViT ([2010.11929](https://arxiv.org/abs/2010.11929))、ResNet ([1512.03385](https://arxiv.org/abs/1512.03385))
- 视觉/对比学习：CLIP ([2103.00020](https://arxiv.org/abs/2103.00020))、SimCLR ([2002.05709](https://arxiv.org/abs/2002.05709))、UI-TARS ([2501.12326](https://arxiv.org/abs/2501.12326))
- 训练/适配：Adam ([1412.6980](https://arxiv.org/abs/1412.6980))、AdamW ([1711.05101](https://arxiv.org/abs/1711.05101))、LoRA ([2106.09685](https://arxiv.org/abs/2106.09685))、蒸馏 ([1503.02531](https://arxiv.org/abs/1503.02531))
- 经典 ML：XGBoost ([1603.02754](https://arxiv.org/abs/1603.02754))、[LightGBM 文档](https://lightgbm.cn/en/latest/index.html)、[scikit-learn SVM](https://scikit-learn.org/stable/modules/svm.html)、[scikit-learn Perceptron](https://scikit-learn.org/stable/modules/generated/sklearn.linear_model.Perceptron.html)
- 推理/验证：CoT ([2201.11903](https://arxiv.org/abs/2201.11903))、Self-Consistency ([2203.11171](https://arxiv.org/abs/2203.11171))、ToT ([2305.10601](https://arxiv.org/abs/2305.10601))、PRM800K ([2305.20050](https://arxiv.org/abs/2305.20050))、Generative Verifiers ([2408.15240](https://arxiv.org/abs/2408.15240))、TTC 综述 ([2507.02076](https://arxiv.org/abs/2507.02076))、R1 ([2501.12948](https://arxiv.org/abs/2501.12948))
- 路由/成本：RouteLLM ([2406.18665](https://arxiv.org/abs/2406.18665))、FrugalGPT ([2305.05176](https://arxiv.org/abs/2305.05176))
- 检索/嵌入：BEIR ([2104.08663](https://arxiv.org/abs/2104.08663))、E5 ([2212.03533](https://arxiv.org/abs/2212.03533))、BGE-M3 ([2402.03216](https://arxiv.org/abs/2402.03216))、RRF 原论文 ([PDF](https://plg.uwaterloo.ca/~gvcormac/cormacksigir09-rrf.pdf))、[Cohere Rerank](https://docs.cohere.com/docs/rerank-overview)
- 可靠性/评测：τ-bench ([2406.12045](https://arxiv.org/abs/2406.12045))、MAST ([2503.13657](https://arxiv.org/abs/2503.13657))、SWE-bench ([2310.06770](https://arxiv.org/abs/2310.06770))、AgentBench ([2308.03688](https://arxiv.org/abs/2308.03688))、MT-Bench ([2306.05685](https://arxiv.org/abs/2306.05685))
- 智能体范式：ReAct ([2210.03629](https://arxiv.org/abs/2210.03629))、Reflexion ([2303.11366](https://arxiv.org/abs/2303.11366))、Voyager ([2305.16291](https://arxiv.org/abs/2305.16291))、Toolformer ([2302.04761](https://arxiv.org/abs/2302.04761))
- 产业一手：OpenAI 函数调用 ([2023-06](https://openai.com/blog/function-calling-and-other-api-updates))、ChatGPT ([2022-11](https://openai.com/index/chatgpt))、GPT-4 ([2023-03](https://arxiv.org/abs/2303.08774))、GPT-5 ([2025-08](https://openai.com/gpt-5/))、GPT-6 与发布节奏 ([openai.com/gpt-5](https://openai.com/gpt-5/)、[Release Notes](https://help.openai.com/en/articles/9624314-model-release-notes))、Harness engineering ([2026](https://openai.com/index/harness-engineering))；Anthropic computer use ([2024-10](https://www.anthropic.com/news/3-5-models-and-computer-use))、Prompt caching ([2024-03](https://www.anthropic.com/news/prompt-caching)、[定价文档](https://platform.claude.com/docs/en/build-with-claude/prompt-caching))、Building effective agents ([anthropic.com/engineering/building-effective-agents](https://www.anthropic.com/engineering/building-effective-agents))、Advanced tool use ([anthropic.com/engineering/advanced-tool-use](https://www.anthropic.com/engineering/advanced-tool-use))、Managed Agents / 长任务 harness ([anthropic.com/engineering/managed-agents](https://www.anthropic.com/engineering/managed-agents))、Claude Opus 5 ([2026-07-24](https://www.anthropic.com/news/claude-opus-5))、Claude 5.x 迭代 ([Newsroom](https://www.anthropic.com/news))、Agent Skills 捐入 AAIF ([2026-10-22](https://www.anthropic.com/news/donating-agent-skills-to-the-agentic-ai-foundation))
- 协议/治理：MCP 发布 ([2024-11-25](https://www.anthropic.com/news/model-context-protocol))、MCP 规范 2026-07-28 ([规范](https://modelcontextprotocol.io/specification/2026-07-28.md))、MCP → AAIF ([2025-12-09](https://www.linuxfoundation.org/press/linux-foundation-announces-the-formation-of-the-agentic-ai-foundation))
