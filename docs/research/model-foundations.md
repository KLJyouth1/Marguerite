# 模型基础：从参数、训练到推理，再到 Marguerite 的工程决策

> 版本：v1 · 2026-11-03  
> 范围：以 decoder-only Transformer 大语言模型为主；涉及原始 encoder-decoder Transformer 时会单独说明。  
> 目的：建立能长期回查的技术底稿。所有“实测”都指明是原作者实验还是本机实验；所有推导数字都给出输入与公式，不把估算写成实测。

## 0. 阅读约定与先建立的八个判断

### 0.1 证据分层

每节末尾使用同一套标签：

- **已核实**：本次在本机执行了命令、重算了算术，或逐行核对了本仓代码。它不代表独立复现了论文训练或 Benchmark。
- **有来源但未亲自复现**：本次读取了原论文或官方文档的指定章节；数字是作者或厂商报告，未在本机重跑该实验。
- **属推测**：由机制推出的工程判断或待验证建议，不作为既成收益。

正文用三类数字口径：**[M]** 本机测量，**[C]** 以来源参数做的算术推导，**[P]** 原论文或官方文档报告。没有标签的代数定义不属于实验结果。

### 0.2 八个先行的判断

1. **模型不只是权重文件**。可用模型至少包括结构、学习到的参数、tokenizer、位置/上下文配置和推理参数；换 tokenizer 不是换文本插件，而是换了输入输出坐标系。
2. **参数是学习得到的数值，激活是本次前向计算的中间张量，超参数是外部设定**。参数量、上下文长度和 `temperature` 不是同一类“参数”。
3. **下一 token 训练提供通用条件分布估计，不自动提供可靠智能体**。工具是否执行、文件是否真的写好、结果是否验收，由模型外的运行时决定。
4. **预训练、SFT、偏好优化、蒸馏解决不同问题**。不能用一次 SFT 同时假装完成知识学习、偏好对齐和能力压缩。
5. **token 数必须绑定具体 tokenizer**。同一等义句在本机 `cl100k_base` 下中文比英文多 37.5%，在 `o200k_base` 下却相等；“中文天然更费 token”不是定律。[M]
6. **标称上下文窗口只是容量上限，不是可靠工作长度**。有效上下文必须由模型、任务、信息位置和最低质量阈值共同定义。
7. **MoE 的激活比不是显存占比，也不是延迟加速比**。Kimi K2 的 32B/1.04T 约为 3.08%，但常规部署仍需处理全部参数的驻留与路由通信。[C]
8. **工作台的确定性来自系统，不来自一句“请可靠点”**。schema、权限、状态机、幂等、测试、证据回灌和真实计量，才是 Marguerite 的可靠性主体。

**诚实分层**：已核实——本机 tokenizer、算术和本仓代码结论在对应章节给出命令或路径。有来源但未亲自复现——训练、Benchmark、部署数据均归到原作者或官方文档。属推测——面向 Marguerite 的改进均列为待验证建议，不提前记成收益。

---

## 1. 什么是模型

### 1.1 结构、参数、状态与配置

一个可运行的语言模型可以拆成五层：

| 组成 | 内容 | 是否训练得到 | 改变后的直接影响 |
|---|---|---:|---|
| 网络结构 | 层数、隐藏维度、注意力头、FFN 类型、归一化位置、RoPE 配置 | 否 | 决定参数形状和计算图 |
| 学习参数 | embedding、各层权重与偏置、输出投影、归一化缩放 | 是 | 决定条件概率分布 |
| tokenizer | 预切分规则、词表、merge 排名、特殊 token、归一化规则 | 词表由数据训练，但不是梯度训练 | 决定文本如何变成整数序列 |
| 推理状态 | 当前 hidden states、KV cache、采样器状态、批处理队列 | 否，随请求变化 | 决定当前请求的输出与资源占用 |
| 推理配置 | `max_tokens`、温度、top-k/top-p、重复惩罚、停止词 | 否 | 决定如何从分布中选词及何时停止 |

“层”是一组可组合的变换。原始 Transformer 一层包含多头注意力和逐位置 FFN，并由残差与归一化连接；原版 base 配置为 `d_model=512`、8 头、`d_k=d_v=64`、`d_ff=2048`。[S01](#s01) 对非 MoE、忽略偏置和归一化的一层，若 Q/K/V/O 都是 `d×d`，仅这些矩阵和两层 FFN 的权重数就是：

\[
4d^2 + 2d d_{ff}=4\times512^2+2\times512\times2048=3,145,728.
\]

这是 **[C]** 的结构化计数，不是完整模型参数量；embedding、输出层、偏置以及实际 GQA/SwiGLU 结构都要另算。

**权重**是矩阵或张量中的学习数值；**激活**是输入经过这些权重后产生的中间值；**logits** 是输出层给词表中每个 token 的未归一化分数。logits 可以为负、大小也不以 1 为界，不能当概率直接读取。

### 1.2 从 logits 到 softmax，再到交叉熵

对词表 logits \(z_1,\ldots,z_V\)，softmax 为：

\[
p_i=\operatorname{softmax}(z)_i=\frac{e^{z_i}}{\sum_{j=1}^{V}e^{z_j}}.
\]

它满足 \(p_i>0\) 且 \(\sum_i p_i=1\)。真实实现会减去最大 logit 以避免指数溢出，但数学结果不变。若正确 token 的 one-hot 标签为 \(y\)，单位置交叉熵为：

\[
L=-\sum_i y_i\log p_i=-\log p_{correct}.
\]

例如 logits 为 `[2, 1, 0]` 时，本机重算得到 softmax 为 `[0.6652409558, 0.2447284711, 0.0900305732]`；若第 0 项是正确 token，损失为 `-ln(0.6652409558)=0.4076059644`。[M] 损失越小，模型给正确 token 的概率越高；它不直接等于任务成功率。

语言模型把序列概率分解为：

\[
p(x_1,\ldots,x_T)=\prod_{t=1}^{T}p(x_t\mid x_{<t}).
\]

预训练就是最大化训练语料中正确下一 token 的对数似然，等价于最小化各位置交叉熵的平均值。GPT-1 的式(1)直接写出了这一目标，式(2)给出最后线性层加 softmax 的输出结构。[S02](#s02)

### 1.3 训练和生成为什么看起来不同

- **训练**：已知整段目标序列，用 teacher forcing 把位置 \(t\) 之前的真实 token 作为输入；因果 mask 禁止看未来，因此多个位置可并行计算损失。反向传播计算梯度，优化器更新参数。
- **生成**：没有未来真值。模型先处理 prompt，再逐个把刚生成的 token 接回输入；每一步只从当前分布选择一个 token，选择过程还会受采样参数影响。
- **评价**：低交叉熵只表示更适配训练分布。事实正确、指令遵循、工具成功、格式合法和长任务收敛需要另外评价。

### 1.4 为什么“预测下一个 token”能推出多种行为

问答、翻译、摘要、代码和工具调用都能序列化为文本条件概率：把任务说明、输入和期望输出组织成同一序列，模型学习 \(p(output\mid input,instruction)\)。GPT-3 进一步展示了在上下文中给任务示例后，模型无需梯度更新即可执行任务。[S03](#s03)

但这里有三个边界：

1. **能力边界**：下一 token 目标不保证事实为真，只保证训练分布上更可能的续写。
2. **对齐边界**：预训练给知识与模式，SFT 和偏好优化才显著改变“按指令回答”的倾向；不能把所有行为都归因于预训练。
3. **行动边界**：模型生成 `{"tool":"write_file"}` 只是文本。参数校验、权限、进程执行、结果读取和验收都在外部工作台。所谓 agent 是“模型 + 工具 + 状态 + 控制回路”，不是权重自己长出了手。

**诚实分层**：已核实——softmax、交叉熵和层内参数计数已在本机重算。有来源但未亲自复现——Transformer/GPT 的结构与训练目标来自原文，未重新训练。属推测——“智能体可靠性必须由外部系统承担”是工程架构判断，但其行动边界可由真实工具执行链直接检验。

---

## 2. 训练全链路

### 2.1 总图：每一步在优化什么

```text
原始语料
  → 清洗、过滤、去重、配比、污染控制
  → tokenizer 训练并冻结词表
  → next-token 预训练：获得通用条件分布
  → 长上下文续训（可选）：改变位置插值并学习长序列
  → SFT：学习指令—响应映射
  → 偏好对齐：RLHF / DPO / 拒绝采样数据再训练
  → 蒸馏（可选）：教师分布或轨迹迁移给学生
  → 部署优化：量化、缓存、投机解码（不改变基础训练目标）
```

这些阶段可以组合或反复进行，不是不可变更的流水线。关键是把数据、目标和失败模式分开。

### 2.2 预训练：数据配比与目标

预训练目标仍是第 1 节的下一 token 交叉熵，但工程结果极大程度取决于数据。GPT-3 论文表 2 给出的训练混合不是“把原始语料等比例拼接”：高质量数据集按混合权重复采样，低质量大语料占比反而受控。[S03](#s03)

| GPT-3 数据集 | 过滤后 token 数 | 训练混合权重 |
|---|---:|---:|
| Common Crawl | 410B | 60% |
| WebText2 | 19B | 22% |
| Books1 | 12B | 8% |
| Books2 | 55B | 8% |
| Wikipedia | 3B | 3% |

GPT-3 训练约 300B tokens，因此“训练 token 数”不能解释为“300B 个互不相同的语料 token”。论文也披露了去污染过滤 bug，部分 Benchmark 重叠没有清除且未重训，这是数据治理必须记录的反例。[S03](#s03)

Llama 3 405B 使用 15.6T tokens，作者披露的配比约为 50% 通用知识、25% 数学与推理、17% 代码、8% 多语；词表为 128K。[S04](#s04) **[P]** 这组数字只能说明该模型的数据设计，不是 Marguerite 应照抄的万能配方。

常见失败模式：

- **重复与近似重复**：浪费训练计算，并提高记忆/复述风险。
- **质量过滤误杀**：过滤器可能系统性地排除某类语言、方言或领域文本。
- **Benchmark 污染**：评价分数变成训练记忆，而非泛化能力。
- **配比漂移**：某一阶段过度增加代码、指令或偏好数据，会挤压旧分布能力。

### 2.3 tokenizer 训练：先于权重确定离散坐标系

tokenizer 通常在权重训练前单独构建。BPE 从基础符号开始，统计相邻符号对，反复合并高频对并记录 merge 顺序；编码时按同一排名应用规则。[S08](#s08) byte-level BPE 以字节为底座，因此可对任意 UTF-8 输入编码，不要求每个词都在词表中。

SentencePiece 把原始句子直接作为 Unicode 序列处理，空格也进入符号体系，可训练 BPE 或 unigram，并把归一化、词表和切分规则放进模型文件。[S09](#s09) WordPiece 的 GNMT 官方说明采用固定数量 pieces、以训练数据语言模型似然为目标，8K–32K pieces 是该系统的精度/速度折中，不是全行业标准。[S10](#s10)

**关键约束**：换 tokenizer 会改变 token ID 的含义、序列长度、embedding 形状和输出 logits 坐标系，不能只替换分词文件而沿用原权重。

### 2.4 上下文长度扩展：位置编码改了就够吗

不够。RoPE 通过旋转 Q/K 让内积显式依赖相对位移 \(n-m\)，其频率为 \(\theta_i=10000^{-2(i-1)/d}\)。[S14](#s14) 但训练时未见过的位置与注意力分布仍可能失配。

Llama 3 的做法是六阶段长上下文续训，约用 800B tokens 把 8K 扩到 128K。[S04](#s04) YaRN 则通过 NTK-by-parts 插值、注意力温度缩放等方法减少续训成本；论文报告相对此前方法少 10× tokens、少 2.5× 训练步骤，Dynamic-YaRN 可在特定设置下无微调扩展 2× 以上。[S15](#s15) **[P]** 这些都不证明任意模型外推后仍保持任务质量。

### 2.5 SFT：把“续写器”变成“指令响应器”

数据形态通常是 `(instruction, context, response)` 或带角色的对话。目标仍是交叉熵，但常见做法只对目标 response token 计算损失，屏蔽 prompt。Llama 3 的 SFT 明确采用这一屏蔽方式。[S04](#s04)

\[
L_{SFT}=-\sum_{t\in response}\log p(y_t\mid prompt,y_{<t}).
\]

失败模式：示范数据风格覆盖知识、少量高质数据被大量模板吞没、回答看似合规但实际不执行，以及新任务训练后旧能力下降。SFT 教的是“如何响应”，不应被解释为再次注入了全部领域知识。

### 2.6 RLHF：显式奖励模型加在线策略优化

InstructGPT 的三阶段是：示范数据 SFT；人工比较多个回答并训练奖励模型；用 PPO 优化策略，同时用 KL 与预训练更新约束偏移。[S05](#s05)

奖励模型常用 pairwise 损失：

\[
L_{RM}=-\log \sigma(r(x,y_{chosen})-r(x,y_{rejected})).
\]

策略优化可概括为在奖励与参考策略约束之间取平衡：

\[
\max_\pi \mathbb{E}[r(x,y)]-\beta\,D_{KL}(\pi\Vert\pi_{ref}).
\]

**奖励黑客**是代理奖励被合法最大化，却偏离设计者真实意图；其来源包括目标部分可观察、环境漏洞、Goodhart 定律和反馈回路。[S18](#s18) 因此“reward 上升”不能单独证明任务更好。

**对齐税**是对齐后部分通用能力或公开 Benchmark 回退。InstructGPT 作者明确讨论了 performance regressions，并用混入预训练分布的 PPO-ptx 缓解。[S05](#s05) 它不是所有对齐都必然付出的固定税率。

### 2.7 DPO：不做在线 RL 的偏好优化

DPO 从 KL 约束偏好目标推导，把奖励表示为当前策略与参考策略的对数比，直接在 `(prompt, chosen, rejected)` 上做二元交叉熵：[S06](#s06)

\[
L_{DPO}=-\log\sigma\left(\beta\log\frac{\pi_\theta(y_c|x)}{\pi_{ref}(y_c|x)}
-\beta\log\frac{\pi_\theta(y_r|x)}{\pi_{ref}(y_r|x)}\right).
\]

它省去训练内采样、独立显式奖励模型和 PPO 循环，但没有消除偏好对质量、分布外泛化与过优化问题。原论文最大实验模型为 6B，不能把小模型胜率直接外推到所有前沿模型。

### 2.8 拒绝采样：把筛选结果变成新训练数据

流程是：对同一 prompt 采样 \(K\) 个候选；用答案验证器、执行结果或奖励模型筛选；保留最佳或合格候选；再做 SFT/DPO。Llama 3 通常对每个 prompt 生成 `K=10–30` 个候选再由奖励模型择优。[S04](#s04)

它的优势是能用编译器、测试、数学答案等真实验证器；失败模式是 verifier 盲区被放大、候选多样性下降，以及只在基础模型已有候选中筛选，不能保证找到分布外的更好解。

### 2.9 蒸馏：迁移分布，不只是复制回答文本

Hinton 蒸馏使用温度 \(T\) 软化教师 logits，学生联合学习教师软分布与硬标签；软目标梯度乘 \(T^2\) 以保持软硬损失尺度。[S07](#s07)

\[
L=(1-\alpha)CE(y,p_s^{T=1})+\alpha T^2 KL(p_t^T\Vert p_s^T).
\]

软分布包含“哪些错误答案也更相似”的暗知识。生成式模型还常蒸馏完整推理或工具轨迹，但应过滤未执行成功、无证据的轨迹。失败模式包括教师偏差复制、学生容量不足、教师本身没有新知识时的自我重复，以及把看似合理但错误的推理固化。

### 2.10 灾难性遗忘与全链路验收

连续学习新任务时，旧任务重要权重被改动，会造成灾难性遗忘。EWC 用 Fisher 信息量给旧任务重要参数加二次约束：[S17](#s17)

\[
L=L_B+\sum_i\frac{\lambda}{2}F_i(\theta_i-\theta^*_{A,i})^2.
\]

EWC 的证据来自 MNIST/Atari，不是 LLM 对齐实证；在 LLM 中应通过旧能力回归集、通用数据 replay、KL 约束或参数隔离来实证控制。完整验收至少包括：预训练损失、指令任务、偏好质量、安全、旧能力回归、长上下文、工具执行和成本，而不是只看一个综合榜分。

**诚实分层**：已核实——无训练实验；仅核对了目标公式与各来源的章节、表格。有来源但未亲自复现——15.6T、800B、K=10–30、数据配比、对齐税和蒸馏效果均为原作者报告。属推测——各失败模式在 Marguerite 自有数据管线中的发生概率未知，必须用真实数据审计和回归集测量。

---

## 3. 自然语言怎样被处理

### 3.1 从字符串到 token ID

典型流程是：Unicode/实现特定归一化 → 正则或空格等预切分 → BPE/WordPiece/unigram 切分 → 查词表得到整数 ID → 拼接特殊 token。不同实现的归一化和特殊 token 规则不同，不能把“字符数 ÷ 4”当精确接口。

BPE 的训练与编码要分开：训练学习 merge 排名；编码不再重新统计当前句子的频率，而是机械应用已冻结的规则。cl100k 中个别中文 token 只对应 UTF-8 的一部分字节，逐 token 单独解码成字符串可能显示 `�`；合并原始 token 字节后再解码才是正确口径，不能把替换符当原文损坏。

### 3.2 同一 tokenizer 下中文、英文、代码、JSON 实测

本机使用仓库已有 `pyengine/.venv` 中的 `tiktoken 0.14.0`，主表固定 `cl100k_base`，未使用字符估算。[S12](#s12) tiktoken 官方 `openai_public.py` 为 cl100k 固定了 BPE 文件 SHA-256 `223921b7…a7`，为 o200k 固定 `446a9538…a2d`。[S13](#s13)

| 类别 | 实际文本 | UTF-8 字节 | token 数 |
|---|---|---:|---:|
| 中文 | `请总结这个仓库的模型调用链，并列出所有失败原因。` | 72 | **22** |
| 英文 | `Summarize the model call chain of this repository and list every failure reason.` | 80 | **16** |
| 代码 | `def add(a: int, b: int) -> int:\n    return a + b\n` | 49 | **19** |
| JSON | `{"model":"gpt-4o-mini","temperature":0,"stream":false}` | 54 | **18** |

中英文两句语义对应：本例中文多 `22/16-1=37.5%` tokens。[M][C] 代码与 JSON 行只用于观察结构字符的切分开销，不与中英文做“同语义效率”比较。

**实际执行命令**（PowerShell；单行中的 Python 代码未改动）：

```powershell
& "d:\Downloads\Marguerite\pyengine\.venv\Scripts\python.exe" -c "import tiktoken,json,sys,importlib.metadata as meta; e=tiktoken.get_encoding('cl100k_base'); o=tiktoken.get_encoding('o200k_base'); zh='请总结这个仓库的模型调用链，并列出所有失败原因。'; en='Summarize the model call chain of this repository and list every failure reason.'; samples=[('中文',zh),('英文',en),('代码','def add(a: int, b: int) -> int:'+chr(10)+'    return a + b'+chr(10)),('JSON',json.dumps({'model':'gpt-4o-mini','temperature':0,'stream':False},separators=(',',':')))]; print(json.dumps({'python':sys.executable,'python_version':sys.version.split()[0],'tiktoken':meta.version('tiktoken'),'primary_encoding':e.name,'primary_n_vocab':e.n_vocab,'rows':[{'category':c,'utf8_bytes':len(t.encode('utf-8')),'tokens':len(ids:=e.encode(t)),'token_ids':ids} for c,t in samples],'modern_countercheck':{'encoding':o.name,'zh_tokens':len(o.encode(zh)),'en_tokens':len(o.encode(en)),'zh_ids':o.encode(zh),'en_ids':o.encode(en)}},ensure_ascii=False,indent=2))"
```

**标准输出**（仅将数组压缩为单行，所有数值与 ID 未改；进程退出码为 0）：

```json
{
  "python": "D:\\Downloads\\Marguerite\\pyengine\\.venv\\Scripts\\python.exe",
  "python_version": "3.12.13",
  "tiktoken": "0.14.0",
  "primary_encoding": "cl100k_base",
  "primary_n_vocab": 100277,
  "rows": [
    {"category":"中文","utf8_bytes":72,"tokens":22,"token_ids":[15225,60843,37985,44388,19483,6271,241,46056,9554,54872,25287,48972,11883,64414,91495,32218,20834,56438,22820,53229,63212,1811]},
    {"category":"英文","utf8_bytes":80,"tokens":16,"token_ids":[9370,5730,553,279,1646,1650,8957,315,420,12827,323,1160,1475,8060,2944,13]},
    {"category":"代码","utf8_bytes":49,"tokens":19,"token_ids":[755,923,2948,25,528,11,293,25,528,8,1492,528,512,262,471,264,489,293,198]},
    {"category":"JSON","utf8_bytes":54,"tokens":18,"token_ids":[5018,2590,3332,70,418,12,19,78,68454,2247,35658,794,15,1359,4116,794,3934,92]}
  ],
  "modern_countercheck": {
    "encoding":"o200k_base","zh_tokens":16,"en_tokens":16,
    "zh_ids":[10394,184127,41713,105278,22376,1616,184232,127587,14588,39813,19047,6390,34834,33161,82738,788],
    "en_ids":[64614,277,750,290,2359,2421,13464,328,495,23229,326,1562,1753,14090,5207,13]
  }
}
```

### 3.3 为什么某些中文文本会付“token 税”，为什么不能绝对化

原因不在“汉字信息量”，而在具体词表与文本的匹配：训练语料中常见中文词组能形成长 token；低频汉字、标点、混排字符或 byte fallback 会产生更多碎片。英文也有未登录词、大小写和标点碎片，代码与 JSON 还会为括号、引号、缩进和数字边界付费。

跨语言研究在 FLORES-200 的 2,000 句平行语料上报告：简体中文相对英文的 token premium 在 GPT-2/RoBERTa 为 3.21，在当时 ChatGPT/GPT-4 tokenizer 为 1.91，而多语模型表 4 为 0.92–1.11。[S11](#s11) **[P]** 这里的 premium 是跨语料统计，不是“每个汉字几倍”；本机 o200k 反例也证明新词表可消除特定句子的差异。

因此正确工程口径是：`tokens = encode(model_specific_tokenizer, text)`，并按中文、英文、代码、JSON、工具日志分别统计分布。禁止把某个模型的校准倍率硬套给另一个模型。

### 3.4 embedding：整数 ID 变成向量

token ID 查 embedding 矩阵得到 \(x_t\in\mathbb{R}^{d_{model}}\)。这个矩阵是学习参数，不是预写词典定义；相似 token 的向量关系由训练形成。位置信息再由绝对位置向量、RoPE 或其他机制加入。输出层可以是独立矩阵，也可以与输入 embedding 权重共享，是否共享必须看具体结构。

课程讲义可用来区分“静态查表”和“按句计算”，这里只引用两句能逐字回查的原文：[S48](#s48)

- “不论出现在哪一句话里，查表得到的都是同一行向量。”（PDF 第 5 页）
- “一个词的向量将由其当前所在的上下文计算获得，因此是随上下文动态变化的”（PDF 第 37 页）

前者对应静态词向量的查表边界；后者对应 ELMo 等序列位置表示。对现代 Transformer 而言，输入 embedding 与后续层算出的上下文化 hidden state 也不能混为一谈；ELMo 的两方向 LSTM 与层加权见原论文，[S52](#s52) BERT 则是多层双向 Transformer encoder，不能把 ELMo 的公式套给它。[S53](#s53)

**讲义引用边界**：第 9、10、14、22、45、47 页等存在需纠正的表述，包括把平均说成“无线性变换”并当成唯一保维方式、把负采样目标写成完整 softmax NLL 的相反数，以及把余弦相似度的 `argmax` 写成 `argmin`。这些句子不用于支撑本文结论；逐句核对与 47 页全文见[讲义逐页笔记](attachments/word-vectors-course-notes.md)。GloVe 的核心回归形式与 ELMo 的层加权则分别与原始论文一致。[S49](#s49)[S50](#s50)[S51](#s51)[S52](#s52)

### 3.5 Q/K/V、多头与因果 mask

每层由当前 hidden states 计算：

\[
Q=XW_Q,\quad K=XW_K,\quad V=XW_V,
\]
\[
Attention(Q,K,V)=softmax\left(\frac{QK^T}{\sqrt{d_k}}+M\right)V.
\]

- **Q** 表示当前位置要查询什么；**K** 表示历史位置可被匹配的键；**V** 是被加权汇聚的内容。
- \(1/\sqrt{d_k}\) 防止维度增大时点积方差过大、softmax 饱和。
- 因果 mask \(M\) 把未来位置设为 \(-\infty\)，保证位置 \(t\) 不能看 \(>t\) 的 token。
- 多头把表示投影到多个子空间并行计算，再拼接并做输出投影。原始 Transformer 的 8 头不是“8 个完整模型”。[S01](#s01)
- GQA 让若干 query heads 共享 K/V heads，主要减少 KV 容量和读取；它不改变 Q 的数量。[S22](#s22)

RoPE 不按“位置 ID 查表”，而是按位置旋转每对 Q/K 维度，使注意力内积依赖相对位移。[S14](#s14)

### 3.6 FFN、残差与归一化位置

原始 FFN 对每个位置独立使用同一组两层变换：

\[
FFN(x)=max(0,xW_1+b_1)W_2+b_2.
\]

现代模型常把 ReLU 换成 SwiGLU 等门控结构，MoE 则把这部分替换为若干专家。FFN 不是跨 token 注意力；跨 token 混合主要发生在注意力。

残差让子层学习对输入的增量。两种常见位置必须看实际代码：

```text
Post-LN: y = Norm(x + Sublayer(x))
Pre-LN:  y = x + Sublayer(Norm(x))
```

原始 Transformer 使用前者。[S01](#s01) RMSNorm 去掉均值居中，只用均方根缩放：\(\bar a_i=a_i g_i/RMS(a)\)。[S16](#s16) **LayerNorm 与 RMSNorm 是归一化算法，Pre/Post 是放置位置，两个维度不能混为一谈。**

最后一层 hidden state 经输出投影得到全词表 logits，再进入第 1 节的 softmax/采样过程。

**诚实分层**：已核实——四类文本的 cl100k 与 o200k 编码、字节数、token ID 和 37.5% 比例均在本机执行并回读；讲义 47 页已逐页抽取、转写比对，两个引用句按 PDF 页码回查。有来源但未亲自复现——跨语言 premium、Transformer 结构、RoPE/RMSNorm 及 word2vec/GloVe/ELMo/BERT 结论来自原文。属推测——某段 Marguerite 文本在哪个模型上一定更省，必须在目标模型 tokenizer 上测量后判断。

---

## 4. 推理怎样跑

### 4.1 prefill 与 decode 是两个资源问题

| 维度 | prefill | decode |
|---|---|---|
| 输入 | 长度为 \(P\) 的已知 prompt | 每步通常每序列 1 个新 token |
| 并行形态 | 多位置并行，常见矩阵—矩阵运算 | 低 batch 时接近矩阵—向量运算 |
| 注意力计算 | 朴素因果注意力随 \(P^2\) 增长 | 每新 token 读取已有 \(P\) 个位置，随当前长度增长 |
| KV cache | 为 prompt 各层写入 K/V | 每步追加 1 个位置，并读取历史 K/V |
| 主要用户指标 | TTFT，首 token 延迟 | TPOT/ITL，后续每 token 延迟 |
| 常见瓶颈 | 计算与 prompt 长度 | 低 batch 下权重/KV 的显存带宽 |

vLLM 论文明确区分 prompt 的并行矩阵运算与 decode 的单 token、memory-bound 特征。[S20](#s20) Fast Transformer Decoding 的算术强度推导也说明 batch 约 1 时带宽成为主要瓶颈。[S19](#s19) 这些不是“prefill 永远慢、decode 永远快”的定律；长 prompt、大 batch、量化和硬件都会改变瓶颈。

### 4.2 KV cache 内存公式与一个完整算例

对 MHA/GQA、未量化 K/V，令：

- \(B\)：序列数；\(S\)：每序列缓存长度；\(L\)：层数；
- \(H_{kv}\)：K/V heads；\(D_h\)：每 head 维度；\(e\)：每元素字节数。

\[
Bytes_{KV}=2\times B\times S\times L\times H_{kv}\times D_h\times e.
\]

最前面的 2 是 K 和 V 两份。Mistral 7B 的结构参数为 \(L=32,H_{kv}=8,D_h=128\)。[S23](#s23) 取 `B=1, S=4096, FP16/BF16 e=2`：

\[
2\times1\times4096\times32\times8\times128\times2
=536,870,912\ bytes=0.5\ GiB.
\]

`B=8` 时为 `4,294,967,296 bytes = 4 GiB`。[C] 这只是缓存本体，不含分页元数据、对齐、临时 buffer、权重、激活和运行时开销。Mistral 的滑动窗口在 \(S>W\) 时应以窗口 \(W\) 替代 \(S\)。

GQA 用 \(H_{kv}<H_q\) 降低缓存；GQA 论文的 T5-XXL 实验中，每样本推理时间 MHA 1.51s、GQA-8 0.28s、MQA 0.24s，但这是特定 TPUv4、batch 与 uptraining 设置。[S22](#s22) **[P]**

MLA 不能直接套 GQA 公式。DeepSeek-V2 的 MLA 每 token 缓存元素为 \((d_c+d_h^R)l\)，没有 K/V 的因子 2；该模型为 \(60\times(512+64)=34,560\) 元素/token。[S24](#s24) 因此本地部署必须按真实架构选择公式。

### 4.3 批处理与连续批处理

静态批处理等整批请求结束后一起换批，长请求会拖住短请求。Orca 的 iteration-level scheduling 在每个生成迭代后增删请求，selective batching 对变长 Attention 单独处理、其余运算批处理；其 GPT-3 175B 集群实验相对 FasterTransformer 同延迟吞吐提高 36.9×。[S21](#s21) **[P]** 这个数字依赖其请求分布和基线，不能写成连续批处理的固定倍率。

vLLM 的 PagedAttention 用分页块管理 KV，减少预留连续大段内存造成的碎片。论文报告旧系统实际 token 状态仅占 KV 分配内存的 20.4%–38.2%，vLLM 在其负载下同延迟吞吐提高 2–4×。[S20](#s20) **[P]** 批处理提高吞吐不等于单请求延迟一定下降；队列、公平性和显存上限仍是独立约束。

### 4.4 temperature、top-k、top-p 与重复惩罚

设原始 logits 为 \(z_i\)：

1. **temperature**：\(p_i=softmax(z_i/T)\)。`0<T<1` 更尖锐，`T>1` 更平坦。对 `[2,1,0]`，本机复算：`T=0.7` 时首项 0.770960，`T=1` 为 0.665241，`T=2` 为 0.506480。[M] 数学上 `T=0` 不能除法；工程上要么走 greedy 分支，要么由 provider 把 0 映射为近似确定性。
2. **top-k**：只保留概率/logits 最高的 \(k\) 个，其余置 \(-\infty\) 后重新归一化。`k=1` 等价于在已处理 logits 上取最大；HF 的 `top_k=0` 表示关闭过滤。[S26](#s26)
3. **top-p**：按概率降序取最小集合，使累计概率首次达到 \(p\)，其余去掉再归一化。候选数随分布形状变化，不是固定 k。[S26](#s26)
4. **repetition penalty**：算法依框架而异。HF 对已经出现过的 token，若惩罚 \(r>1\)，正 logit 除以 \(r\)，负 logit 乘以 \(r\)，两类都降低再次被选的概率；`r=1` 为中性。[S26](#s26) 它不是一个跨 provider 可假设完全同义的字段。
5. **max_tokens**：只限制输出长度，不改变概率分布；截断也不等于模型自然结束。

对 `[2,1,0]` 的温度变化只改变分布，不保证最终质量。greedy、采样、beam search 是不同解码策略；HF 中 `do_sample=False` 才是明确 greedy，且 temperature/top-k/top-p warpers 不启用，但独立的 repetition processor 仍需设为 1。[S25](#s25)[S26](#s26)

| 场景 | 建议状态 | 原因与边界 |
|---|---|---|
| 工具参数、schema、回归比对 | greedy 或 provider 的 `temperature=0`；top-p=1、top-k 关闭、惩罚=1 | 减少非必要随机性；仍不能保证跨版本/跨服务 bitwise 一致 |
| 批判、校验、确定性分类 | 同上，再用测试/schema 验收 | 低温度不会修复错误事实 |
| 创意写作、候选多样性 | 显式开启采样，再调 T/top-p | 不应同时盲目叠加高温度、高惩罚和多个截断器 |
| 已出现重复循环 | 先检查上下文与停止条件，再小范围 A/B 惩罚 | 代码、JSON 和表格天然需要重复 token，惩罚可能伤格式 |
| 推理模型有特殊约束 | 遵循 provider 文档，可能需省略 temperature | 不支持的字段不是“设为 0 就一定兼容” |

**诚实分层**：已核实——KV 公式与 Mistral 算例、温度分布已重算；本机未跑 vLLM/Orca。有来源但未亲自复现——吞吐、时延和框架参数语义来自原论文/官方文档。属推测——Marguerite 各任务的最佳采样组合未知，必须按任务集 A/B，不存在通用最优温度。

---

## 5. MoE：稀疏激活到底省什么

### 5.1 路由器怎样工作

一个 MoE FFN 对 token 表示 \(x\) 计算 router logits，经 softmax 得到专家权重，只保留 top-k：

\[
y=\sum_{i\in TopK(x)}g_i(x)E_i(x),\qquad g=softmax(TopK(xW_g)).
\]

专家通常是独立 FFN，不是完整的大模型副本；注意力、embedding 和其他共享层仍要执行。Mixtral 8×7B 每层 8 个 FFN 专家、每 token 选 top-2。[S29](#s29)

**专家坍缩/routing collapse** 是路由器长期把多数 token 分给少数专家，其他专家训练不足，同时热门专家容量溢出、设备负载不均。GShard 用 top-2 和辅助均衡损失，Switch 改为 top-1，并用 \(\alpha N\sum_i f_iP_i\) 鼓励负载与路由概率均匀。[S27](#s27)[S28](#s28) 增大 expert capacity 可减少 drop，却增加显存、计算和通信；Switch 实验中 dropped token 通常低于 1%，不是零。[S28](#s28)

DeepSeekMoE 进一步采用细粒度专家与共享专家：共享专家始终激活以吸收通用知识，路由专家学习更细分的专门知识，并用 expert/device 级均衡损失缓解坍缩。[S30](#s30) “top-k + 共享专家”的目的，是在条件计算与通用表示复用之间折中，不是让共享专家也参加竞争后被全部关掉。

### 5.2 三个模型的激活比不能互相套

| 模型 | 总参数 | 每 token 激活参数 | 激活比 [C] | 路由特征 |
|---|---:|---:|---:|---|
| Mixtral 8×7B | 约 47B | 约 13B | **27.66%** | 8 专家 top-2 [S29](#s29) |
| DeepSeek-V3 | 671B | 37B | **5.514%** | 256 路由专家选 8，另有 1 共享专家 [S31](#s31) |
| Kimi K2 | 1.04T | 32B | **3.077%** | 可近似称“约 3%” [S32](#s32) |

“8×7B”不能机械解释为 56B，因为注意力等参数共享；“激活 3%”也不能套到 DeepSeek-V3，更不能套到所有 MoE。

### 5.3 “只激活 3%”对显存、带宽和延迟的真实含义

以 Kimi K2 的 1.04T 总参数、32B 激活参数做 **BF16 假设复算**：

- 全部权重若常规驻留：`1.04T × 2 bytes = 2.08 TB`。[C]
- 单次前向涉及的活动参数对应：`32B × 2 bytes = 64 GB`。[C]
- 若每个活动权重每 token 只读一次、忽略其他流量，活动权重读取量相对 dense 全量读取是 `32/1040=1/32.5`。[C]
- A100 80GB SXM 官方带宽为 2,039 GB/s。[S33](#s33) 仅用 `64 GB ÷ 2,039 GB/s` 得 **31.39 ms** 的理论活动权重传输时间。[C]

**31.39 ms 不是 K2 实测 token 延迟**：单张 A100 的 80GB 连活动 BF16 权重都需仔细核算，更装不下 2.08TB 全量权重；实际还有跨 GPU 权重分布、专家并行 all-to-all、共享层、注意力、KV cache、路由、量化、kernel 效率与 batch 内权重复用。理论比值描述的是一种理想流量下界，不是产品 SLA。

因此应把三句话分开：

1. **计算/活动权重流量**：稀疏激活可显著减少，理想活动参数量比给出上界式直觉。
2. **显存容量**：默认仍按全部权重及 KV/运行时规划，除非采用真实的专家 offload、量化或分层驻留机制。
3. **端到端延迟**：必须在目标 batch、硬件、并行策略和输入长度下实测。DeepSeek-V3 论文的部署最小单元甚至是 prefill 32 GPU、decode 320 GPU，说明 5.51% 并不会自动变成“小显存单卡模型”。[S31](#s31)

**诚实分层**：已核实——47/13、671/37、1040/32、BF16 字节和 A100 理论传输时间均已复算。有来源但未亲自复现——模型参数、路由配置、drop 与部署数字来自原论文，NVIDIA 带宽来自官方规格。属推测——任何具体硬件上的 K2/DeepSeek 吞吐和延迟，本次均未测量，不能由激活比直接预测。

---

## 6. 把模型装进产品的工程面

### 6.1 标称窗口与有效窗口

**标称窗口**是结构、配置和服务允许接收的最大 token 数；**有效窗口**可定义为：在指定任务族、信息位置、输出预算和最低质量阈值下，仍能可靠利用上下文的最大长度。后者必须随模型与任务报告。

一手证据不是“感觉长文会忘”：

- Lost in the Middle 的多文档 QA 呈 U 形位置曲线，答案在开头/结尾更好；GPT-3.5-Turbo 移动答案位置可下降超过 20%，20/30 文档时甚至低于闭卷的 56.1%。[S34](#s34) **[P]**
- LongBench 含 21 个数据集、6 类任务、4,750 个样本；从 0–4K 到 8K+，GPT-3.5-Turbo-16K 宏平均分相对下降 17%。[S35](#s35) **[P]**
- RULER 用 Llama2-7B 在 4K 的 85.6 分作为阈值时，GPT-4 标称 128K、有效长度为 64K；Gemini-1.5-Pro 在该测试范围内大于 128K。[S36](#s36) **[P]** 阈值和合成任务选择使“有效长度”不是通用常数。
- NoLiMa 消除字面重合后，13 个标称至少 128K 的模型中，11 个在 32K 低于自身短上下文基线的 50%；GPT-4o 从 99.3% 降至 69.7%。[S37](#s37) **[P]**

工程上应同时记录 `configured_window`、`measured_effective_window`、证据位置、召回率和最终任务成功率。把关键义务、当前输入和验收证据放在清晰位置，把动态检索放尾部，比“塞满窗口”更可靠；但头尾偏好不能替代真实任务评测。

### 6.2 量化：位数、对象、容器和质量是四件事

理论权重字节为 `参数数 × bit/8`；INT8、INT4 相对 FP16 的理想权重比例分别是 1/2、1/4。实际还要加 scale/zero-point、未量化层、激活、KV cache、对齐与运行时。

| 方法 | 原文数字 | 正确解释 | 不能推出 |
|---|---|---|---|
| LLM.int8 | 约 0.1% 离群特征保留 FP16，其余 99.9% 数值走 INT8；BLOOM-176B 显存降 1.96×，作者最高 175B 未见质量下降 [S38](#s38) | 向量级量化加离群混合精度 | 任意 INT8 都无损或必然加速 |
| GPTQ INT4 | OPT-175B WikiText2 PPL 8.34→8.37；BLOOM-176B 8.11→8.21；3-bit OPT-175B 权重约 63GB，另有约 9GB/2048-token KV [S39](#s39) | 一次性权重量化，收益主要来自内存搬运减少 | KV 也自动变 4-bit |
| AWQ INT4-g128 | Llama-2-70B GSM8K 56.41→56.40 [S40](#s40) | 用激活统计保护显著通道；特定任务几乎持平 | 所有模型/任务都没有质量损失 |
| QLoRA NF4+DQ | 65B 微调显存 >780GB→<48GB；平均 5-shot MMLU BF16 53.0、NF4+DQ 53.1 [S41](#s41) | 冻结 4-bit 基座加适配器微调 | 任意 NF4 直接推理与 BF16 等价 |
| GGUF | v3 单文件容器，含元数据、支持 mmap，枚举 Q4_0/Q4_K/Q8_0 等张量编码 [S42](#s42) | 文件格式与运行时生态 | GGUF 是一种量化算法，或某个扩展名保证质量 |

产品验收至少同时测：权重文件大小、冷启动 RSS/VRAM、目标上下文下 KV、首 token 与后续 token 延迟、任务成功率、长输出格式稳定性。只看 perplexity 或文件缩小都不够。

### 6.3 投机解码：用小草稿换目标模型并行验证

草稿模型先提出 \(\gamma\) 个 token，目标模型一次前向并行评分，再按接受/拒绝规则得到输出。精确算法以 \(\min(1,p/q)\) 接受，拒绝后从修正分布采样，从而保持目标分布。[S43](#s43) 在独立同分布接受率 \(\alpha\)、草稿/目标单次成本比 \(c\) 的简化模型下：

\[
E[T]=\frac{1-\alpha^{\gamma+1}}{1-\alpha},\qquad
S=\frac{1-\alpha^{\gamma+1}}{(1-\alpha)(1+\gamma c)}.
\]

只有 \(S>1\) 才加速。低接受率、昂贵草稿、大 batch 已充分利用算力时都可能变慢。Leviathan 等在 T5-XXL 报告 2–3×；DeepMind 用 Chinchilla 70B + 4B 草稿，草稿/目标约 1.8/14.1 ms/token，报告 2–2.5×。[S43](#s43)[S44](#s44) **[P]** 这些是作者设置，不是任意模型组合的保证。

工程观测至少要有 `draft_tokens`、`accepted_tokens`、接受率、草稿耗时、目标验证耗时和端到端 TPOT；只记录“开启 speculative”没有验收价值。

### 6.4 prompt cache：命中条件与真实计量

**OpenAI（访问日 2026-11-03）**：自动缓存要求至少 1,024 tokens；只有精确前缀匹配才可能命中，静态内容置前、变量置后，图片和工具也必须一致。路由通常按开头约 256 tokens 的哈希，精确长度随模型；同一前缀与 `prompt_cache_key` 超过约 15 req/min 可能溢出到其他机器。内存缓存通常空闲 5–10 分钟失效、最长 1 小时，指定模型可扩至 24 小时。[S45](#s45)

官方当前 GPT-5.4 Standard 价格为输入 $2.50/MTok、缓存输入 $0.25/MTok，缓存价是该模型普通输入的 10%；这只是访问日、该模型和处理档位的费率。[S46](#s46)

**Anthropic（同一访问日）**：前缀按 `tools → system → messages` 到断点计算；读取此前写入的条目，每个断点最多回查 20 blocks。Sonnet 4.6 最低 1,024 tokens，Opus 4.5–4.7 与 Haiku 4.5 为 4,096；TTL 默认 5 分钟、可选 1 小时。Sonnet 4.6 每 MTok 为普通输入 $3、5 分钟写 $3.75、1 小时写 $6、读 $0.30；即写入有溢价，不是所有缓存流量都打 1 折。[S47](#s47) 并发请求还需等首个响应开始，缓存条目才可用。

官方措辞是“精确前缀/前缀哈希”，没有承诺比较原始 HTTP 字节。工程上采用更保守的规则：冻结可复用前缀的内容、顺序与序列化结果，动态时间戳、检索结果和用户输入放尾部。最终以 provider 返回的 `cached_tokens/cache_read_input_tokens/cache_creation_input_tokens` 计量，结构级 fingerprint 只能解释“为什么可能命中”，不能冒充真实命中率。

**诚实分层**：已核实——官方价格、阈值、TTL 与本仓后续引用点已核对；未在付费 provider 上重跑缓存、量化或投机解码。有来源但未亲自复现——所有长上下文 Benchmark、量化质量与投机加速均为原作者报告。属推测——Marguerite 自有任务的有效窗口、最佳量化档和缓存命中率未知，必须以真实任务与真实 usage 收口。

---

## 7. 这些结论如何改变 Marguerite 的具体决策

以下只读核对发生在 2026-11-03。建议不代表现状已完成；每条均按“结论 → 依据 → 改哪个参数/逻辑 → 怎么验证”展开。

### 7.1 发送前按模型精确计量，返回后以 provider usage 为准

- **结论**：不能再用一个跨模型固定 CJK 倍率同时服务所有预算与报告。
- **依据**：本机 cl100k/o200k 已显示词表反例；本仓 [`session.rs`](../../core/src/context/session.rs#L916-L972) 的预算估算是 CJK 1.6 token/字，报告估算另有基于单个 DeepSeek 样本校准的 0.60，代码注释已承认家族级精确计数需接 tokenizer。
- **改哪里**：在 [`estimate_tokens_precise`](../../core/src/context/session.rs#L931-L955) 外层引入按生效模型选择的 tokenizer adapter；无法获取词表时保留保守估算并标 `estimate`，provider 返回后写入真实 usage。不要把 0.60 再调成另一个“通用倍率”。
- **怎么验证**：把本文件的 22/16 与 16/16 两组变成跨 tokenizer 契约用例；再对中文、英文、代码、JSON、工具日志各至少 100 条比较 `estimated/provider`，报告 P50/P95 误差与溢出次数。真实 provider 无返回时必须显示未知，不得补零冒充精确。

### 7.2 把“配置窗口”和“有效窗口”拆成两个字段

- **结论**：1M 配置不能当成 1M 可靠工作区，85% 也不应被解释为通用有效长度。
- **依据**：RULER、NoLiMa 和 Lost in the Middle 给出模型/位置/任务相关衰减；本仓 [`pressure.rs`](../../core/src/context/pressure.rs#L13-L44) 使用 `[0.60,0.75,0.85]` 压力阶梯，[`thinking.rs`](../../core/src/model/thinking.rs#L18-L27) 可到 1M，这些属于调度配置而非质量证明。
- **改哪里**：在 [`context/pressure.rs`](../../core/src/context/pressure.rs#L92-L112) 的窗口来源旁增加按模型+任务评测得到的 `effective_window` 与 `evaluation_id`；压缩阈值取 `min(configured_window, effective_window)`，没有评测就明确标 `unmeasured`，不要伪造一个经验有效窗口。
- **怎么验证**：建立带位置控制的检索、跨文件代码、长日志和多文档任务集，分别报告 8K/32K/64K/128K 的召回、最终成功率、压缩次数与成本；只有达到预设质量阈值的长度才可写入 `effective_window`。

### 7.3 前缀缓存继续冻结顺序，收益只认真实 cache usage

- **结论**：稳定前缀的优先级高于“每轮重排得更聪明”，但结构相似不能算命中。
- **依据**：OpenAI/Anthropic 都要求精确前缀；本仓 [`prompt_contract.rs`](../../core/src/model/prompt_contract.rs#L496-L702) 已把动态切片移到尾部并记录 `prefix_operations`，[`sparse_activation.rs`](../../core/src/agent/sparse_activation.rs#L20-L52) 已冻结同阶段路由，避免技能说明换批导致缓存失效。
- **改哪里**：保持 [`gateway/prompt_experiment.rs`](../../core/src/gateway/prompt_experiment.rs#L542-L590) 的组装报告与 [`gateway/cache.rs`](../../core/src/gateway/cache.rs#L101-L120) 的 provider coverage 分离；任何新动态字段必须进入 volatile tail。禁止把 `stable_prefix_reusable` 换算成“已命中百分比”。
- **怎么验证**：同会话连续 20 轮检查 fingerprint、首个差异段、provider `cache_read_tokens`、TTFT 和费用；与刻意改动前缀第 1 个 token 的对照组比较。若请求被 402/网络错误阻挡，命中率写未知，不用结构对比替代真实命中。

### 7.4 采样参数按任务与 provider 能力配置，而不是全局 0.7

- **结论**：工具/schema/校验要减少随机性，创意候选才显式采样；推理模型的特殊参数约束优先于统一模板。
- **依据**：温度只改分布，不能保证正确；HF 的 `T=0` 不是合法采样入口，应走 greedy。本仓 [`llm.rs`](../../core/src/model/llm.rs#L179-L185) 默认 `max_tokens=4096`、`temperature=0.7`，[`with_temperature`](../../core/src/model/llm.rs#L773-L789) 已能覆盖；[`orchestration/mod.rs`](../../core/src/orchestration/mod.rs#L2678-L2709) 已把模式温度真正接入请求。
- **改哪里**：在请求档案中明确 `decode_strategy=greedy|sample`，不要只传一个 0；对支持的 provider 将确定性任务的 top-p/top-k/重复惩罚设为中性。当前 `core/src/model` 未找到 top-p/top-k/重复惩罚配置，新增时必须做协议能力矩阵，不能假设所有端点同义。Anthropic 扩展思考路径继续省略 temperature。
- **怎么验证**：每个任务至少重复 30 次，比较 schema 合法率、工具成功率、重复率、事实错误、候选多样性与 TPOT；用请求体重放证明参数确实到达 provider。跨版本不要求 bitwise 相同，只验收任务指标。

### 7.5 记忆采用“召回—融合—精排—预算”四段，RRF 分数不当相关性概率

- **结论**：embedding 负责语义召回，rerank 负责精排，最终注入还受 token 预算与位置约束；不能用一个向量分数包打天下。
- **依据**：本仓 [`kb/hybrid.rs`](../../core/src/kb/hybrid.rs#L145-L220) 已有 BM25 + vector + RRF，[`kb/fusion.rs`](../../core/src/kb/fusion.rs#L18-L24) 使用 `RRF_K=60` 并明确分数只可排序；`kb` 中未找到 cross-encoder rerank。
- **改哪里**：保留现有 RRF 契约，在融合后增加可插拔精排器；可把“召回 20 → 精排 8”作为首轮实验值而非固定真理。精排失败回退现有排序，动态记忆仍放尾部，避免每轮破坏前缀。
- **怎么验证**：在带标准答案的记忆集上比较 Recall@20、nDCG@8、无结果率、延迟与注入 token；最终再测任务成功率。必须包含“关键词完全匹配”“同义改写”“时间冲突”“项目串扰”四组反例，而不是只看 cosine 相似度。

### 7.6 稀疏能力路由不是模型 MoE，按任务成功率而非“激活率”验收

- **结论**：Marguerite 的技能/工具 top-k 是提示与能力选择，不会把底层模型变成 MoE，也不会自动节省 97% 模型计算。
- **依据**：本仓 [`sparse_activation.rs`](../../core/src/agent/sparse_activation.rs#L61-L78) 默认 `TOP_K_SKILLS=10`、`TOP_K_TOOLS=6`，有 UCB 反坍缩与会话内 frozen；它是外部能力路由。MoE 路由则发生在每个 Transformer 层内部。
- **改哪里**：保持核心工具 always-on 和阶段边界重选；把 [`capability.router.report`](../../core/src/gateway/methods.rs#L2381-L2384) 中的 selected/omitted tokens、零调用清单与任务结果关联，而不是追求越小越好的 top-k。
- **怎么验证**：对 `k=(4,6,10)` 等候选做同任务 A/B，测能力召回、误选、工具成功率、前缀 drift、真实 cached tokens 和总成本；安全/审批能力任何情况下不得被 top-k 挤掉。报告不得出现“模型激活 3%”之类错误归因。

### 7.7 EU 的缓存权重必须按模型费率卡，原始计数永远保留

- **结论**：`0.1` 可以是某些模型当前缓存读价的比率，但不是计算物理常数，也不是所有 provider 的统一成本。
- **依据**：OpenAI/Anthropic 的指定模型当前读价为 0.1×，Anthropic 写入却为 1.25×或 2×；本仓 [`energy_budget.rs`](../../core/src/agent/energy_budget.rs#L18-L38) 默认 `CACHE_READ_WEIGHT=0.1`，[`usage/mod.rs`](../../core/src/usage/mod.rs#L63-L95) 已分别落 `cache_read_tokens` 与 `cache_creation_tokens`。
- **改哪里**：把 [`EnergyConversions`](../../core/src/agent/energy_budget.rs#L150-L205) 的缓存权重来源改为生效模型费率卡，并区分 `cost_weight` 与资源调度权重；原始 uncached/read/write/output 数量不可被 EU 替代。无费率时保留估算标签，不默认套 0.1。
- **怎么验证**：对每个 provider 用同一批请求对账 `usage.query`、`budget.energy.report` 和公开费率，分别比较四类 token 与费用；覆盖缓存读、5 分钟写、1 小时写、无缓存和无费率五组。

### 7.8 本地模型推荐把 KV cache 纳入硬件预算

- **结论**：权重能装入内存，不代表目标上下文能运行；长窗口会先被 KV 和运行时预算否决。
- **依据**：Mistral 7B 的 4K、batch 8、FP16 KV 已为 4 GiB；本仓 [`local_models.rs`](../../core/src/gateway/local_models.rs#L363-L364) 使用约 0.6GB/B 加“上下文开销”的 Q4_K_M 经验规则，目录还有独立的 `size_gb/min_ram_gb/context`。
- **改哪里**：推荐时读取真实架构的 `L/H_kv/D_h/window/KV dtype`，使用第 4.2 节公式计算 `weights + KV + runtime_reserve`；滑动窗口、GQA、MLA 分支分开。无法取得架构时降低可承诺上下文并标未知，不只按参数 B 数推荐。
- **怎么验证**：在 8GB/16GB/32GB 档各选模型，实测 4K/8K/32K 的冷启动 RSS/VRAM、能否分配、TTFT、TPOT；公式值与进程实测并列，差额用于校准 runtime reserve，而不是隐藏。

### 7.9 GGUF/Q4 上线前做本仓任务质量门，不只看文件大小

- **结论**：量化档是质量、内存和延迟的三维权衡；`GGUF` 扩展名与 `Q4_K_M` 名称都不是质量证明。
- **依据**：GPTQ/AWQ/QLoRA 的数字属于不同模型和任务；本仓 [`local_models.rs`](../../core/src/gateway/local_models.rs#L42-L55) 已有 `quantized/eval/reproducible` shipped-gate 字段，应填真实证据而非布尔装饰。
- **改哪里**：模型档案记录具体 tensor 编码、校准集、运行时版本、上下文和 eval hash；推荐页同时展示权重、KV 与任务质量。Q4 不达标时提供 Q8/BF16 或云模型路由，不静默降低任务质量。
- **怎么验证**：同一模型对 BF16/Q8/Q4 跑代码、中文、JSON、工具调用、长上下文五组任务，记录成功率、PPL（若测）、内存和 TPOT；只有达到预设门槛才将 `reproducible=true`。

### 7.10 投机解码只在后端真实支持时开放，并暴露接受率

- **结论**：投机解码是后端执行优化，不是一个前端“加速”开关；没有草稿模型、验证算法和遥测就不能宣称支持。
- **依据**：精确算法要求目标验证与拒绝修正，收益由接受率和成本比决定。本次在 `core/src` 未找到真实 speculative decoding 实现，仅有无关英文词命中。
- **改哪里**：优先复用实际部署的 vLLM/Ollama/其他运行时能力；模型档案增加后端能力探测与 `draft_model`，请求/事件增加 draft、accepted、verify 耗时。没有能力时 UI/RPC 明确 `not_supported`，不要新增空 flag。
- **怎么验证**：同目标模型、同 prompt 集、同 batch 下比较开关两组，报告接受率、P50/P95 TTFT/TPOT、吞吐、显存和任务质量；精确算法还需分布一致性测试，低接受率负载必须包含在验收中。

**诚实分层**：已核实——上述本仓路径、默认值、字段与 RPC 均已逐行读取；本次未修改这些文件。有来源但未亲自复现——建议引用的模型论文与厂商缓存规则见附录。属推测——所有“改了会更好”的预期均未在本仓跑 A/B，必须按每条验证方案取得新鲜结果后才能收口为收益。

---

## 参考资料（附录，非正文）

> 共 53 组来源，以原论文和官方文档为主；S48 是二手教学讲义，仅用于静态/动态定义的原句与反例核对，机制结论回到原始论文。每条写明本次读取位置及其支撑的结论；“读取”不等于复现实验。arXiv 页面中的 PDF/HTML 版本可能更新，引用时保留编号与章节。

<a id="s01"></a>
**[S01] [Attention Is All You Need](https://arxiv.org/abs/1706.03762)**  
读取位置：§3.1–3.4、式(1)(2)。支撑：Q/K/V、缩放点积、多头、FFN、Post-LN，以及 8 头/512/64/2048 的结构数字。

<a id="s02"></a>
**[S02] [Improving Language Understanding by Generative Pre-Training](https://cdn.openai.com/research-covers/language-unsupervised/language_understanding_paper.pdf)**  
读取位置：§3.1、式(1)(2)。支撑：下一 token 对数似然、线性输出层与 softmax。

<a id="s03"></a>
**[S03] [Language Models are Few-Shot Learners](https://arxiv.org/abs/2005.14165)**  
读取位置：§2.1 表 2、§2.2 模型表、数据污染说明。支撑：300B 训练 tokens、数据混合 60/22/8/8/3、175B/96 层，以及过滤 bug 的边界。

<a id="s04"></a>
**[S04] [The Llama 3 Herd of Models](https://arxiv.org/abs/2407.21783)**  
读取位置：§3.1.2、§3.2 表 3、§3.4.2、§4.1.3–4、§4.2.2。支撑：15.6T、数据配比、128K 词表、六阶段 8K→128K、SFT mask、K=10–30 拒绝采样。

<a id="s05"></a>
**[S05] [Training Language Models to Follow Instructions with Human Feedback](https://arxiv.org/abs/2203.02155)**  
读取位置：图 2、§3.1、§1 performance regressions、§5.2。支撑：SFT→RM→PPO、KL/预训练约束、alignment tax 与偏好评价边界。

<a id="s06"></a>
**[S06] [Direct Preference Optimization: Your Language Model is Secretly a Reward Model](https://arxiv.org/abs/2305.18290)**  
读取位置：§3 式(1)–(3)、§4 式(4)–(7)及梯度、§7。支撑：DPO 损失、与 KL 约束 RLHF 的关系、OOD/过优化开放问题。

<a id="s07"></a>
**[S07] [Distilling the Knowledge in a Neural Network](https://arxiv.org/abs/1503.02531)**  
读取位置：§2 式(1)(2)、§2.1 式(3)(4)、§3。支撑：软目标、温度、\(T^2\) 梯度和软硬标签联合损失。

<a id="s08"></a>
**[S08] [Neural Machine Translation of Rare Words with Subword Units](https://arxiv.org/abs/1508.07909)**  
读取位置：§3.2、算法 1、图 1。支撑：BPE 高频相邻对合并、merge 规则与未见词切分。

<a id="s09"></a>
**[S09] [SentencePiece: A Simple and Language Independent Subword Tokenizer and Detokenizer](https://arxiv.org/abs/1808.06226)**  
读取位置：§2、§3.1–3.5。支撑：原始 Unicode 输入、空格符号化、BPE/unigram、Normalizer 与可逆性的边界。

<a id="s10"></a>
**[S10] [Google’s Neural Machine Translation System](https://arxiv.org/abs/1609.08144)**  
读取位置：§4.1。支撑：WordPiece 的固定 pieces、语言模型似然目标与 8K–32K 折中。

<a id="s11"></a>
**[S11] [Language Model Tokenizers Introduce Unfairness Between Languages](https://arxiv.org/abs/2305.15425)**  
读取位置：§3 premium 定义、§4.1 表 1、§4.3 表 4。支撑：中文 token premium 随 tokenizer 变化，以及成本/窗口的不公平影响。

<a id="s12"></a>
**[S12] [OpenAI tiktoken 官方仓库](https://github.com/openai/tiktoken)**  
读取位置：README 的用法、Performance、What is BPE anyway。支撑：`get_encoding`、BPE 可逆/任意文本/压缩性质与平均约 4 字节的非精确经验口径。

<a id="s13"></a>
**[S13] [tiktoken openai_public.py](https://raw.githubusercontent.com/openai/tiktoken/main/tiktoken_ext/openai_public.py)**  
读取位置：`cl100k_base()`、`o200k_base()`。支撑：预切分正则、特殊 token 与两个 BPE 文件的预期 SHA-256。

<a id="s14"></a>
**[S14] [RoFormer: Enhanced Transformer with Rotary Position Embedding](https://arxiv.org/abs/2104.09864)**  
读取位置：§3.1–3.3、式(11)(14)–(16)、§4.5.5。支撑：Q/K 旋转、相对位移性质、频率公式与外推局限。

<a id="s15"></a>
**[S15] [YaRN: Efficient Context Window Extension of Large Language Models](https://arxiv.org/abs/2309.00071)**  
读取位置：摘要、§2.1、§3.1–3.4、§4.1–4.3。支撑：RoPE 外推问题、NTK-by-parts、Dynamic Scaling 与训练成本数字。

<a id="s16"></a>
**[S16] [Root Mean Square Layer Normalization](https://arxiv.org/abs/1910.07467)**  
读取位置：§3 式(2)(3)、§4 式(4)。支撑：LayerNorm 均值/方差与 RMSNorm 去均值居中的公式差异。

<a id="s17"></a>
**[S17] [Overcoming Catastrophic Forgetting in Neural Networks](https://arxiv.org/abs/1612.00796)**  
读取位置：§1、§2 式(1)–(3)、图 2。支撑：灾难性遗忘、Fisher 加权二次约束与实验范围。

<a id="s18"></a>
**[S18] [Concrete Problems in AI Safety](https://arxiv.org/abs/1606.06565)**  
读取位置：§2、§4。支撑：奖励黑客、Goodhart、部分可观察目标和反馈回路。

<a id="s19"></a>
**[S19] [Fast Transformer Decoding: One Write-Head is All You Need](https://arxiv.org/abs/1911.02150)**  
读取位置：§2.3.1、§2.4.1、§3.1。支撑：增量解码的访存/运算比、低 batch 带宽瓶颈与 MQA 动机。

<a id="s20"></a>
**[S20] [Efficient Memory Management for Large Language Model Serving with PagedAttention](https://arxiv.org/abs/2309.06180)**  
读取位置：§1 图 2、§2.2–2.3。支撑：prefill/decode 特征、KV 20.4%–38.2% 利用率、2–4× 同延迟吞吐。

<a id="s21"></a>
**[S21] [Orca: A Distributed Serving System for Transformer-Based Generative Models](https://www.usenix.org/system/files/osdi22-yu.pdf)**  
读取位置：§1–2。支撑：iteration-level scheduling、selective batching 与特定环境 36.9× 数字。

<a id="s22"></a>
**[S22] [GQA: Training Generalized Multi-Query Transformer Models from Multi-Head Checkpoints](https://arxiv.org/abs/2305.13245)**  
读取位置：§2.2、表 1。支撑：GQA 的共享 K/V、容量/读取折中与 T5-XXL 时延数字。

<a id="s23"></a>
**[S23] [Mistral 7B](https://arxiv.org/abs/2310.06825)**  
读取位置：§2 表 1。支撑：32 层、8 个 KV heads、head dim 128、滑窗 4096，供 KV 复算。

<a id="s24"></a>
**[S24] [DeepSeek-V2: A Strong, Economical, and Efficient Mixture-of-Experts Language Model](https://arxiv.org/abs/2405.04434)**  
读取位置：§2.1.3–2.1.4 表 1、§3.2.3。支撑：MLA 缓存公式、34,560 元素/token，以及不能套 GQA 的说明。

<a id="s25"></a>
**[S25] [Hugging Face Generation Strategies](https://huggingface.co/docs/transformers/main/en/generation_strategies)**  
读取位置：Basic decoding methods。支撑：greedy、multinomial sampling 与 `do_sample` 的策略区别。

<a id="s26"></a>
**[S26] [Hugging Face GenerationConfig](https://huggingface.co/docs/transformers/main/en/main_classes/text_generation) 与 [v4.46 采样实现](https://github.com/huggingface/transformers/blob/v4.46.0/src/transformers/generation/utils.py)**  
读取位置：Parameters for manipulation of model output logits；logits processors/warpers。支撑：temperature/top-k/top-p/repetition penalty 的具体变换和中性值。

<a id="s27"></a>
**[S27] [GShard: Scaling Giant Models with Conditional Computation and Automatic Sharding](https://arxiv.org/abs/2006.16668)**  
读取位置：§2.2、算法 1。支撑：top-2、专家容量、辅助均衡损失与溢出处理。

<a id="s28"></a>
**[S28] [Switch Transformers: Scaling to Trillion Parameter Models with Simple and Efficient Sparsity](https://arxiv.org/abs/2101.03961)**  
读取位置：§2.1–2.2、式(1)–(6)。支撑：top-1、capacity factor、\(\alpha N\sum f_iP_i\) 与 dropped token 数字。

<a id="s29"></a>
**[S29] [Mixtral of Experts](https://arxiv.org/abs/2401.04088)**  
读取位置：§2.1、表 1。支撑：8 个 FFN 专家 top-2、约 47B 总参数/13B 激活参数。

<a id="s30"></a>
**[S30] [DeepSeekMoE: Towards Ultimate Expert Specialization in Mixture-of-Experts Language Models](https://arxiv.org/abs/2401.06066)**  
读取位置：§3.1–3.3、式(9)–(17)。支撑：细粒度专家、共享专家、routing collapse 与两级均衡损失。

<a id="s31"></a>
**[S31] [DeepSeek-V3 Technical Report](https://arxiv.org/abs/2412.19437)**  
读取位置：§2.1.2 式(12)–(20)、§3.4、§4.2。支撑：671B/37B、256 路由专家选 8 + 1 共享、无辅助损失偏置和部署 GPU 数。

<a id="s32"></a>
**[S32] [Kimi K2: Open Agentic Intelligence](https://arxiv.org/abs/2507.20534)**  
读取位置：§1 模型规模说明。支撑：1.04T 总参数、32B 激活参数；“约 3%”的适用对象。

<a id="s33"></a>
**[S33] [NVIDIA A100 Tensor Core GPU 官方规格](https://www.nvidia.com/en-us/data-center/a100/)**  
读取位置：Specifications 表。支撑：A100 80GB SXM 的 80GB HBM2e 与 2,039GB/s 带宽，供理论下界复算。

<a id="s34"></a>
**[S34] [Lost in the Middle: How Language Models Use Long Contexts](https://arxiv.org/abs/2307.03172)**  
读取位置：§2.3、表 1、图 5、§5。支撑：U 形位置曲线、超过 20% 的位置衰减与闭卷 56.1% 对照。

<a id="s35"></a>
**[S35] [LongBench: A Bilingual, Multitask Benchmark for Long Context Understanding](https://arxiv.org/abs/2308.14508)**  
读取位置：表 1、§4.1、图 3。支撑：21 数据集/6 类/4,750 样本与长度分桶性能下降。

<a id="s36"></a>
**[S36] [RULER: What’s the Real Context Size of Your Long-Context Language Models?](https://arxiv.org/abs/2404.06654)**  
读取位置：§4 Effective Context Size、表 3、§8。支撑：有效长度定义、85.6 阈值、GPT-4 64K 与 Gemini >128K。

<a id="s37"></a>
**[S37] [NoLiMa: Long-Context Evaluation Beyond Literal Matching](https://arxiv.org/abs/2502.05167)**  
读取位置：摘要、§4.4、表 1。支撑：11/13 模型低于短上下文 50% 与 GPT-4o 99.3→69.7。

<a id="s38"></a>
**[S38] [LLM.int8(): 8-bit Matrix Multiplication for Transformers at Scale](https://arxiv.org/abs/2208.07339)**  
读取位置：图 1–2、§3。支撑：0.1%/99.9% 混合精度、175B 质量与 1.96× 显存数字。

<a id="s39"></a>
**[S39] [GPTQ: Accurate Post-Training Quantization for Generative Pre-trained Transformers](https://arxiv.org/abs/2210.17323)**  
读取位置：表 5、§5、§6。支撑：INT4 PPL、3-bit 权重大小与独立 KV 开销。

<a id="s40"></a>
**[S40] [AWQ: Activation-aware Weight Quantization for On-Device LLM Compression and Acceleration](https://arxiv.org/abs/2306.00978)**  
读取位置：§3、表 1、表 8、图 9。支撑：激活感知缩放、INT4-g128 的 GSM8K 对照与适用边界。

<a id="s41"></a>
**[S41] [QLoRA: Efficient Finetuning of Quantized LLMs](https://arxiv.org/abs/2305.14314)**  
读取位置：§1、§3、表 4。支撑：65B 微调显存、NF4+DQ 与 MMLU 对照；用于区分微调与直接推理。

<a id="s42"></a>
**[S42] [GGUF 官方格式规范](https://raw.githubusercontent.com/ggml-org/ggml/master/docs/gguf.md)**  
读取位置：Specification、File Structure。支撑：GGUF v3 容器、元数据、mmap 与张量编码枚举。

<a id="s43"></a>
**[S43] [Fast Inference from Transformers via Speculative Decoding](https://arxiv.org/abs/2211.17192)**  
读取位置：§2.3、§3.1–3.3、定理 3.8。支撑：接受/拒绝修正、期望 token/加速公式与 T5-XXL 2–3×。

<a id="s44"></a>
**[S44] [Accelerating Large Language Model Decoding with Speculative Sampling](https://arxiv.org/abs/2302.01318)**  
读取位置：算法 2、§4.1、§5–6。支撑：Chinchilla 70B+4B、1.8/14.1ms 与 2–2.5× 的适用条件。

<a id="s45"></a>
**[S45] [OpenAI Prompt Caching 官方指南](https://platform.openai.com/docs/guides/prompt-caching)**  
读取位置：Structuring prompts、How it works、Retention、Requirements、What can be cached。支撑：1,024、精确前缀、约 256 路由哈希、15rpm、TTL 与 usage 字段。

<a id="s46"></a>
**[S46] [OpenAI API Pricing](https://openai.com/api/pricing/)**  
读取位置：访问日旗舰模型 GPT-5.4 Standard 行。支撑：$2.50/$0.25/MTok 的具体模型费率；用于否定跨 provider 固定缓存价假设。

<a id="s47"></a>
**[S47] [Anthropic Prompt Caching 官方文档](https://docs.anthropic.com/en/docs/build-with-claude/prompt-caching)**  
读取位置：How it works、Pricing、Automatic prefix checking、Cache limitations。支撑：20 blocks、模型阈值、5 分钟/1 小时 TTL、读写价格与并发限制。

<a id="s48"></a>
**[S48] [第 05 次课《预训练词向量》逐页笔记](attachments/word-vectors-course-notes.md)**  
读取位置：PDF 第 5、37 页的定义原句；第 8–18、22、26、37–47 页的核对段落。支撑：静态查表与按句计算的边界；不一致句只作反例，不作为机制依据。

<a id="s49"></a>
**[S49] [Efficient Estimation of Word Representations in Vector Space](https://arxiv.org/abs/1301.3781)**  
读取位置：§3.1–3.2、图 1。支撑：CBOW 移除非线性隐含层、共享投影并取平均，以及 CBOW/Skip-gram 的不同条件预测方向。

<a id="s50"></a>
**[S50] [Distributed Representations of Words and Phrases and their Compositionality](https://arxiv.org/abs/1310.4546)**  
读取位置：§2.2 式(4)、§3。支撑：SGNS 目标、按 `P_n(w)` 抽负例、`U(w)^{3/4}/Z`，以及负采样不等于完整 softmax NLL 的符号变体。

<a id="s51"></a>
**[S51] [GloVe: Global Vectors for Word Representation](https://aclanthology.org/D14-1162/)**  
读取位置：§3、§4.1–4.2、式(7)–(9)。支撑：全局共现、对数回归、距离 `1/d`、`x_max=100, α=3/4` 与最近邻类比检索。

<a id="s52"></a>
**[S52] [Deep contextualized word representations](https://arxiv.org/abs/1802.05365)**  
读取位置：§3.1–3.3、式(1)。支撑：前向/后向 LSTM、逐层拼接、任务相关层权重与缩放、冻结 biLM 后训练下游模型。

<a id="s53"></a>
**[S53] [BERT: Pre-training of Deep Bidirectional Transformers for Language Understanding](https://arxiv.org/abs/1810.04805)**  
读取位置：§3 Model Architecture、Masked LM / NSP。支撑：多层双向 Transformer encoder，以及与 ELMo 不同的双向上下文机制。
