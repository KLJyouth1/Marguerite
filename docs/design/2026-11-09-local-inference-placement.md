# 本地推理的 CPU/GPU 混合调度与界面（设计 + 现状盘点）

- 日期：2026-11-09
- 状态：设计稿（本版**不改 `core/`**，处于出包冻结期）
- 范围：设备能力探测、放置阶梯、诚实边界、指标口径、设置页与聊天状态条
- 关联现行实现：`core/src/gateway/local_models.rs`、`webui/src/views/LocalModelsView.vue`、
  `docs/internal/LOCAL_MODEL_WORKBENCH.md`

---

## 0. 结论摘要

1. **情报基本为真，但有一处关键细节被误读。** `kimi-k3-in-c` 确实存在（Apache-2.0，C99，176 KB 引擎，2.78T 参数，
   8.24 GB 峰值 RSS）。但"8.24 GB 装下 2.78T"不是压缩魔法，而是 **93% 的权重（1.447 TB 路由专家）从不进内存**，
   加上**稠密主干按层流式读盘**；而且它用的是 **`O_DIRECT` 显式预读，不是 mmap**。
   代价是 26.5–32.7 秒/token（≈0.03 tok/s），一次 500 token 回复约 3.7 小时。
2. **我们自己的本地模型能力目前是"托管壳"，不是推理引擎。** 真正跑模型的是外部的 Ollama（HTTP + Chat Completions）；
   放置、量化、显存策略、KV 复用、设备算力探测**全部为零**。启动/停止只翻转一个布尔标记，下载不派发进程。
   按四级定级：**设备探测=半程，其余（放置/量化/混合/KV）=未建**。
3. **CPU+GPU 同时算同一个模型，在单请求 decode 上通常不会更快。** 解码是带宽受限，把模型劈开等于把一份带宽需求
   摊到两条更窄、还要跨 PCIe 的通道上。真正有效的只有三类：batch>1 的流水线并行、**热层/冷层分层**
   （GPU 放"每 token 必过"的部分，CPU/SSD 放"每 token 只碰 1/56"的路由专家）、以及 prefill 与 decode 分工。
4. **界面必须在用户按发送之前给出数字。** 设置页一张表（放置方案 / 显存占用 / 预估 TTFT / 预估 tok/s / 降级原因），
   聊天输入框上方一条状态条（本地或云端、设备、预估速度、降级原因）。低于 3 tok/s 时直接把"这条回复大约要 X 分钟"写出来。

---

## 1. 情报核实：`kimi-k3-in-c`

### 1.1 我实际核到什么

| # | 来源 | 性质 | 核到的事实 |
|---|---|---|---|
| 1 | `github.com/FareedKhan-dev/kimi-k3-in-c` 仓库首页 README（直接抓取） | **一手** | 标题 `A 2.78-trillion-parameter model. One CPU. 8 GB of RAM.`；徽章表：**2.78T** 参数 / **1.56 TB** checkpoint / **8.24 GB** peak RSS / **176 KB** the whole engine / **0** GPUs；License Apache-2.0；version 1.1.0；要求 x86-64 **AVX2 + FMA**（或 arm64 NEON），"AVX-512 unnecessary"；RAM "8 GB and up"；磁盘约 1.7 TB（1.56 TB checkpoint + 109 GB packed trunk）。 |
| 2 | 同上，实测片段 | **一手** | `8 tokens in 261.5 s, 32.69 s/token average` / `PEAK RSS for the whole run: 8.24 GB`；`--preset server` 同题 `28 tokens in 299.3 s, 10.69 s/token` / `PEAK RSS 127.92 GB`。 |
| 3 | 同上，设计说明 | **一手** | 「dense trunk stays in memory to whatever depth you choose and streams the rest; the **1.45 TB of routed experts are never resident**, and are multiplied straight out of their packed 4-bit form」；不同内存预算下输出 **byte-identical**。 |
| 4 | 同上，选项表 | **一手** | `--preset` = laptop / desktop / workstation / server / max（外加 `ultra` = `--ultra-low-memory` + 2.5 GB trunk ring + 0.31 GB expert cache）；`--trunk` 缺失时主干全驻留约 113.5 GB；`--incremental` 才携带 KV cache 与 KDA 递归状态。 |
| 5 | 同上，运行限制 | **一手** | 「Context costs about **2.37 MB per position** regardless of budget, and the engine computes that up front rather than discovering it an hour in」；引擎拒绝超过可用内存 **95%** 的放置计划。 |
| 6 | 第三方拆解 `k3-kimi.com/blog/kimi-k3-8gb-ram/`（2026-09-25） | 二手（数字与一手交叉一致） | 专家普查：**92 个 MoE 层 × 896 路由专家 = 82,432 个**，每个 **17,547,264 B**，合计 **1.447 TB**（占 checkpoint 93%）；常驻集 **113.49 GB @ BF16**（108.81 主干 + 4.70 embedding/输出头）；**`O_DIRECT` 直读 3.2 GB/s vs buffered 2.3 GB/s**；磁盘等待占墙钟 **41%–61%**；同配置两次测得 2,709 vs 5,874 MB/s → 29.40 vs 18.37 s/token；三次相同运行 14.78/14.67/20.14 s/token（**33% 抖动**）；内存 <36 GB 时专家缓存**真实驻留命中率 0.0%**；8 GB 档每 token 读 **25.83 GB 专家 + 未驻留主干全量重读 108.81 GB**。 |
| 7 | 同上，内存阶梯 | 二手（引自一手 `docs/data/`） | 8 GB→32.69 s/t；16 GB→32.21；32 GB→31.44；64 GB→28.60；96 GB→24.40；192 GB→21.32；224 GB→19.21。作者自己的结论：**28 倍内存换 1.70 倍速度**。 |
| 8 | 同上，另一实现 `JustVugg/colibri` 的 `docs/kimi_k3.md` | 一手（第三方项目） | K3 架构旁证：**2.8T 总参数 / 104B 激活 / 93 层**；69 层 KDA + 24 层 gated MLA（每 4 层一次 + 末层）；**NoPE**（无位置编码）；Decode 状态 96×128×128 f32 每层。 |

### 1.2 判断核对：哪几条成立、哪一条要改

| 原判断 | 裁定 | 依据 |
|---|---|---|
| 「2.78T 只用 8.24 GB」在物理上不可能字面成立（2.78T × 1 bit ≈ 347 GB） | **成立** | 算术无误：2.78e12 bit = 347.5 GB。8.24 GB 装不下任何字面意义的"全部参数"。 |
| 真相是 MoE 稀疏激活 | **成立** | 896 专家/层、每 token 取 16（约 1.8%），1.447 TB 专家从不驻留（证据 1.3）。 |
| 真相是权重驻留 SSD | **成立** | 1.56 TB checkpoint 留在盘上不动，README 明说 93% 权重在 NVMe。 |
| 真相是 **mmap 按需加载** | **需修正** | 不是 mmap。专家走 **`O_DIRECT` 直读**绕过页缓存，主干被**一次性重打包成 109 GB 单文件**后按层整块读（一次读一层）。这是"显式流式读取"，不是缺页驱动的 mmap。差别对我们很重要：mmap 的预读不可控，而 `O_DIRECT` + 自管 LRU 可以精确控制每 token 读多少字节。 |
| 8.24 GB 是驻留集 | **成立** | 是进程峰值 RSS（含 8.24 GB 的 cgroup 上限测量环境），不是模型大小。 |
| 176 KB 是推理运行时而非模型 | **成立** | 176 KB 是整个引擎二进制；模型是 1.56 TB。 |

### 1.3 二次修正：真正主导成本的不是专家，是没钉住的主干

这条比原情报更值钱，也直接影响我们的设计：

- 8 GB 档：每 token 读 **25.83 GB 专家 + 108.81 GB 主干**。主干（稠密层）才是大头。
- 「专家 LRU 缓存」在 36 GB 以下**真实驻留命中率 0.0%** —— K3 的负载均衡把专家访问摊得很均匀，
  没有"热专家"可利用。**所以内存应该优先给主干，不是给专家缓存。**
- 作者的原话式结论：**28 倍内存只换来 1.70 倍速度**；8 GB→64 GB 只快 14%。

### 1.4 能迁移到 Marguerite 的，和不能的

**能迁移（作为设计原则）：**
1. **放置只改时钟，不改答案。** 该引擎在 8 GB–224 GB 十二档预算下输出 token id 逐字节一致。
   我们的放置策略也必须保证同模型同量化下，换放置不改数值结果。
2. **按"每 token 是否必过"给字节分级**：必过（embedding、attention、norm、共享专家）vs 偶发（路由专家）。
   前者放快介质，后者才适合流式。
3. **显式 I/O 优于隐式缺页**：能控"这一层读多少"就别交给页缓存猜。
4. **TTFT 与稳态要分开报**：首 token 要付"钉住的层从盘上装进来"的一次性成本（server 档约 108 GB），
   它不是每 token 成本。
5. **给用户看降级原因，而不是只给一个"慢"字。**

**不能迁移：**
- 那是个**单模型专用**引擎（K3 的 KDA/MLA/AttnRes 硬编码），不是通用运行时。
- 它没有 GPU 路径、没有批处理、没有 HTTP 服务、没有工具调用、prompt 上限 32K 且无 chunked prefill。
- 它的 0.03 tok/s 对我们"聊天可用"的产品目标毫无意义——它的价值是**方法论**，不是速度。

### 1.5 没核实到的（明确列出）

- **全套 checkpoint 的逐层数值一致性没有独立复现。** 仓库 CI 只跑 13 层小参考模型；第三方审计（Kingy AI）
  也写明"full-checkpoint parity had not been independently reproduced"。只有作者自己的日志。
- **8.24 GB 不是笔记本实测。** 所有数字来自 2×EPYC 7763 / 124 核 / 228 GB RAM 的服务器，用 cgroup 把内存上限压到 8 GB。
  真实 8 核笔记本会更慢，SSD 跟不上还会更慢。
- **我没有在本机编译或运行该项目。** 本节所有数字来自仓库 README 与上述第三方拆解的交叉比对。
- 该仓库的 `raw.githubusercontent.com` 直链在本环境取回为空，最终用 GitHub HTML 页面取得正文；
  `docs/data/` 下的原始测量文件我没有逐一下载核对。

---

## 2. 现状盘点（四级定级）

定级口径：**已有可用** = 端到端能跑且经测试；**半程** = 有真实实现但关键链路缺失；
**空壳** = 有函数/字段/按钮但无实际行为；**未建** = 零代码。

| # | 能力 | 定级 | 代码证据 | 实际到什么程度 |
|---|---|---|---|---|
| 1 | 本地推理后端 | **半程**（外部托管） | `core/src/gateway/local_models.rs:1239` `local_deploy` 只写 `ModelProfile{ kind: Local, base_url: "http://localhost:11434/v1" }`；`:12-13` 注释"真正下载/启动依赖 Ollama CLI 是否可用" | 我们不跑推理。真正算的是 Ollama（其内部才是 llama.cpp）；我们只是把它注册成一条 OpenAI 兼容路由。全仓 `llama-server` / `llama.cpp` / `gguf` 在 `core/src` 下 **0 命中**。 |
| 2 | 量化支持 | **未建** | `local_models.rs:43-46` 只有 `size_gb` 与注释"最低内存（GB）—— Q4_K_M 起步经验值"；`:57` `quantized: bool` 是目录徽章 | 量化只是**目录元数据**，不是运行时旋钮。没有任何"选 Q4 还是 Q8"的参数会传到后端。 |
| 3 | 显存/内存放置策略 | **未建** | 全仓 `n_gpu_layers` / `gpu_layers` / `num_gpu` 在 `core/src` 下 **0 命中** | 连给 Ollama 传 `num_gpu` 的通道都没有。放置完全由 Ollama 自己黑盒决定。 |
| 4 | 设备能力探测 | **半程** | `local_models.rs:797` `host_system_spec()`；`:486` `detect_ram_bytes()`；`:544` `detect_cores()`；`:585` `detect_gpu()` | 有 4 项：OS / 物理内存 / 逻辑核数 / GPU 名字。**缺**：CPU 型号与指令集（AVX2/AVX-512）、物理核 vs 逻辑核、NUMA、可用内存（只有总量）、**VRAM**（只取名字，不取显存）、统一内存、磁盘/NVMe 带宽、磁盘余量。`nvcc`/CUDA 版本也没有。 |
| 5 | KV cache 复用（本地） | **未建** | `core/src/cache/mod.rs:1` 是**客户端前缀/语义缓存**，服务端 KV 复用靠 `report_prefix_cache_usage`（`cache/mod.rs:818`）**读云端返回的 `prompt_cache_hit_tokens`** | `llm.rs:309` 明确注释"服务端前缀缓存命中 token（DeepSeek `prompt_cache_hit_tokens` / OpenAI `cache_read_input_tokens`）"。**我们只统计云端命中，不管理本地 KV。** |
| 6 | prefix cache（本地） | **未建** | 同上 + `llm.rs:2162/2566/3044` 只是记账点 | 本地场景没有"同前缀复用 KV"的任何实现；Ollama 侧是否有、命中多少，我们既不看也不报。 |
| 7 | `local_models` RPC 面 | **半程** | `methods.rs:472-487` 注册 14 个方法；`:2498-2508` 分发 | 14 个方法里，真正有副作用的只有 `local_deploy` / `local_ollama_deploy`（校验 tag 存在 → 事务式注册 → 失败回滚）。**但** `local_download` **不下载**（`:1144` "未启动下载；当前版本不管理 Ollama 下载进程"），`local_set_started` **不启停**（`:1413` "记录运行标记，不管理真实进程"）。 |
| 8 | 前端面板 | **半程** | `webui/src/views/LocalModelsView.vue`（39.7 KB） | 有：系统卡（OS/内存/核数/GPU/档位/Ollama 态）、成本卡、已部署档案、Ollama live tags 网格、智能推荐、目录、微调任务。**没有**：放置方案、显存占用、TTFT、tok/s、降级原因。目录卡只显示 `size_gb · context · license`（`:140`）。 |
| 9 | 聊天输入框状态条 | **未建** | `ChatComposer.vue:37-44` 有 `chat-context-status-row`（上下文计量）；`:54` 有 `ChatComposerContextBar`（工作区/分支/运行模式） | 位置现成，但**没有**"本地/云端 + 设备 + 预估速度 + 降级原因"这一条。用户发消息前对"这条会不会很慢"零信息。 |
| 10 | 延迟/吞吐指标 | **未建** | 全仓无 TTFT / tok/s 采集点；`support` 侧只有 `usage` token 计数 | 连"这一轮用了多久"都没有按本地/云端分口径统计，更谈不上换出导致的重复读盘。 |
| 11 | 设备总线 | **已有可用（但不同用途）** | `core/src/gateway/devices.rs` `devices.list/status/call` | 这是**设备实体与执行回执**的总线（WP1），不是硬件算力探测。不要混淆，也不要复用它来做 VRAM 探测。 |

### 2.1 一句话总账

> 我们的"本地模型"是**目录 + 推荐 + 一条指向 Ollama 的路由 + 一块展示面板**。
> 从"决定谁在哪算"到"量出算得多快"这整条链，**全部缺失**。

### 2.2 这决定了两件事

1. **本期不能声称"混合推理"**。我们连单设备放置都控制不了，谈混合就是话术。
2. **但探测与预估可以先建**：它们是只读的，不改推理路径，冻结期也能做。

---

## 3. 设计

### 3.1 设备能力探测

#### 3.1.1 采集项

| 组 | 字段 | 采集方式（跨平台） | 失败降级 |
|---|---|---|---|
| CPU | 型号 | Win: `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString`；Linux: `/proc/cpuinfo` `model name`；macOS: `sysctl -n machdep.cpu.brand_string` | `unknown`，不参与决策，只在 UI 显示"未知" |
| CPU | 指令集 | Rust 内置宏 `is_x86_feature_detected!("avx2"/"avx512f"/"fma")`、`is_aarch64_feature_detected!("neon"/"dotprod"/"i8mm")` —— 走 CPUID + OSXSAVE/XCR0，零依赖、不会误报"CPU 支持但 OS 没开" | 视为**基线**（x86-64 的 SSE2 / arm64 的 NEON），置信度 `assumed`，并在 UI 标"按基线估" |
| CPU | 物理核 / 逻辑核 | `available_parallelism()`（已有，`:544`）；物理核：Linux `/proc/cpuinfo` `cpu cores`、Win `Win32_Processor.NumberOfCores`、macOS `hw.physicalcpu` | 物理核 := 逻辑核，置信度 `estimated` |
| CPU | NUMA 节点数 | Linux `/sys/devices/system/node/node*/`；Win `GetNumaHighestNodeNumber`（或 `Win32_NumaNode`） | `1`，置信度 `assumed`。**N>1 时在 UI 提示"跨节点放置会掉带宽"，但本期不做绑核** |
| 内存 | 总物理内存 | 已有（`:486`），三平台齐 | 保守 16 GiB（现有兜底） |
| 内存 | **可用**内存 | Win `Win32_OperatingSystem.FreePhysicalMemory`；Linux `MemAvailable`；macOS `vm_stat` + `hw.memsize` | 总内存 × 0.6，置信度 `estimated` |
| GPU | 型号 / **VRAM** / 驱动 | `nvidia-smi --query-gpu=name,memory.total,memory.used,memory.free,driver_version --format=csv,noheader,nounits`；`rocm-smi --showmeminfo vram --json`；macOS `system_profiler SPDisplaysDataType -json` | Win 回退 `Win32_VideoController.AdapterRAM` —— **注意这是 32 位字段，>4 GB 的卡会读回 ~4 GB 或 0**，必须标 `estimated` 且**不允许**据此做 L0 判定。全失败 → `vram=0`，只能走 L2/L3 |
| GPU | 统一内存 | arm64 + macOS → true；`nvidia-smi` 名含 `Grace`/`GH200` → true | false |
| GPU | 可用算力后端 | `nvidia-smi` 成功 → CUDA；`rocm-smi` 成功 → ROCm；否则 none | none |
| 磁盘 | **顺序读带宽** | 对模型文件（或 `data_dir` 下 512 MB 探针文件）做**冷读**：Win `FILE_FLAG_NO_BUFFERING`、Linux `O_DIRECT`，测 4 MB 块；重复 3 次取 p50 | 用介质类别经验值：NVMe Gen4 ≈ 5.5 GB/s、Gen3 ≈ 2.8、SATA SSD ≈ 0.5、HDD ≈ 0.15；标"估" |
| 磁盘 | **随机读带宽（块大小 = 专家块，不是 4K）** | 同一探针，按 1 MB / 4 MB / 16 MB 三种块随机跳读，QD=1 | 同上表 × 0.6（随机惩罚），标"估" |
| 磁盘 | 剩余空间 | 已有 `doctor::disk::check_disk_free` 的实现路径可复用 | `unknown` → 拒绝 L3，除非用户显式确认 |
| 内存 | **内存带宽** | 无可靠 OS 接口。做 2 秒 STREAM 式探针（读 + 写 256 MB），或按「DDR 代际 × 通道数 × 0.55 效率」估 | 按核数给保守上界（如 8 核 ≈ 35 GB/s），标"估" |

> **为什么随机读要按 1–16 MB 块测，而不是 4K QD1：**
> 流式 MoE 每次读的是一个**专家整块**（K3 的每个专家是 17.5 MB）。决定速度的是"大块随机读的稳态吞吐"，
> 4K 随机 IOPS 反映不了它，还会给出过于悲观的结论。

#### 3.1.2 置信度与降级判据

每个字段带 `confidence ∈ {measured, estimated, assumed, unknown}`，**并且必须传到 UI**。

| 情况 | 决策影响 |
|---|---|
| VRAM 是 `estimated`（WMI 回退）或 `unknown` | **禁止**判 L0（全 GPU）。最高只能 L1，且 L1 的 GPU 层数按 `vram_used = 0.5 × 名义值` 保守算 |
| 磁盘带宽 `estimated` | L3 的预估 tok/s 乘 0.6 的保守系数，并标注"按介质类别估，未实测" |
| 内存可用量 `estimated` | 常驻预算取 `0.75 × 总内存`（而不是 `0.85 × 可用`） |
| 任何一项 `unknown` 且该级方案依赖它 | 该级**不可选**，直接跳到下一级，并在原因里写"缺少 X，无法判断能否放到 GPU" |

**降级探测本身也要分级**：探测进程加硬超时（`nvidia-smi` 2 s、磁盘探针 5 s），超时即 `unknown`，
**不允许**因为探测慢就把整个设置页卡住。

---

### 3.2 放置阶梯

#### 3.2.1 记号

| 符号 | 含义 |
|---|---|
| `W` | 模型量化后总权重字节（含所有专家） |
| `W_act` | 单 token 实际参与计算的权重字节（MoE 只算激活专家） |
| `W_dense` | 每 token 必过的部分（embedding、attention、norm、共享专家、路由） |
| `W_exp` | 路由专家总字节 = `W − W_dense` |
| `KV` | 上下文 KV 字节（按目标 ctx 算，含 KDA/线性注意力层的递归状态） |
| `V_eff` | 可用显存 = `vram_free × 0.90` |
| `R_eff` | 常驻内存预算 = `available_ram × 0.85`（置信度低时 × 0.75） |
| `BW_v` / `BW_m` / `BW_p` / `BW_d` | 显存 / 内存 / PCIe / 磁盘带宽 |
| `D_token` | 每 token 需要从磁盘读的权重字节 |

#### 3.2.2 四级阶梯

| 级 | 方案 | 触发条件（全部满足） | 预估指标 | 降级到下一级的原因（用户可读） |
|---|---|---|---|---|
| **L0** | 全 GPU | `W + KV + 激活 ≈ ≤ V_eff` **且** VRAM 为 `measured` | `tok/s ≈ BW_v / W_act`；`TTFT ≈ prefill_flops / GPU_flops` | "显存只有 8.0 GB，这个模型要 12.4 GB（含 8K 上下文），放不下整份。" |
| **L1** | GPU 热层 + CPU 冷层 | `W + KV ≤ R_eff`（能全进内存）**且** `V_eff ≥ W_dense + KV` **且** `BW_p` 足够 | 串行估计 `t = Σ_gpu(W_i/BW_v) + Σ_cpu(W_j/BW_m) + Σ_offload(W_j/BW_p)`；有预取时 PCIe 项可与计算重叠 | "显存装不下整份，但能装下每 token 都要过的部分（attention + 共享专家）。剩下 X GB 放内存，每次要从 CPU 搬 1 次。" |
| **L2** | 全 CPU（mmap） | `W + KV ≤ R_eff`，或 GPU 不可用 | `tok/s ≈ BW_m / W_act`；**首 token 要付一次性 page-in**，`TTFT ≈ W / BW_d` | "没有可用的独立 GPU（只找到集显），全部在 CPU 上算。" / "模型 42 GB，显存 0 GB，内存 64 GB，全 CPU 反而最短路径。" |
| **L3** | SSD 流式（稀疏激活） | `W + KV > R_eff` **且** 磁盘余量足够 | `tok/s ≈ min(BW_m / W_dense, BW_d / D_token)`；`TTFT ≈ (W_dense + 首页专家) / BW_d` | "模型 60 GB，可用内存 30 GB。每个 token 要从盘上读约 9.8 GB，预计 1.8 s/token —— **这条回复大约需要 6 分钟**。" |

#### 3.2.3 选择不是"贪心取最高能塞下的"

```
for level in [L0, L1, L2, L3]:
    if not feasible(level): continue
    est[level] = estimate(level)
# 选「最快的那级」，但要有滞回，避免在两档之间反复横跳
best = argmax(est)
if est[best] < 1.15 * est[next_better_alternative]:
    pick 更保守的一级（更少跨设备搬运）
```

为什么需要滞回：L1 与 L2 的预估差常常在 ±20% 以内，而实测抖动本身就有 30%（kimi-k3 三次同配置跑出
14.78/14.67/20.14 s/token）。没有滞回，用户每次打开设置页看到的推荐都会变。

#### 3.2.4 分层怎么切（L1 的关键）

按「每 token 是否必过」切，不按层号简单对半：

1. **先钉 `W_dense`**（embedding + 所有 attention + norm + 共享专家 + 路由门）。
   证据：kimi-k3 的实测里，8 GB 档每 token 读 108.81 GB 主干 + 25.83 GB 专家 —— **主干是大头**。
2. **再按从后往前的顺序多钉整层**（末层先钉，因为采样头在末尾，晚钉的层更可能被换出）。
3. **专家缓存最后给**，且要预期它**基本不命中**：路由均衡时没有热专家（kimi-k3 在 <36 GB 时真实命中率 0.0%）。
   如果我们的模型是 top-2/top-8 的均衡路由，就别把内存浪费在专家 LRU 上。

#### 3.2.5 预估公式的诚实边界

- 上表都是**下界式**估算（按带宽算），不按峰值算力算 decode —— decode 本来就是带宽受限。
- **必须乘效率系数**：内存带宽实际利用 0.5–0.6，PCIe 有效带宽取标称 0.7（Gen4 x16 标称 32 GB/s → 实测约 22）。
- **必须给区间**，不给单点：`tok/s` 显示成 `1.6–2.1`，`TTFT` 显示成 `1.2–1.9 s`。
  单点数字会立刻被用户当承诺。

---

### 3.3 诚实边界：什么时候混合真的有效

#### 3.3.1 先说结论

> **单请求、单流的 decode 是带宽受限的。把同一个模型切给 CPU 和 GPU，不会把带宽相加，
> 只会让每份权重走一条更窄的路，还多付一次 PCIe 搬运。**

具体地：
- 全 GPU：`t = W_act / BW_v`（`BW_v` = 500–3000 GB/s）
- 全 CPU：`t = W_act / BW_m`（`BW_m` = 30–90 GB/s）
- 混合：`t = Σ_gpu + Σ_cpu + Σ_pcie`，其中 PCIe 项是**新增**的（Gen4 x16 有效约 22 GB/s，
  比内存带宽还窄）。只要被换出的字节不是"本来就不用算"的，混合就是净亏。

#### 3.3.2 真正有效的四类场景

| 场景 | 为什么有效 | 适用判据 |
|---|---|---|
| **热层 / 冷层分层**（MoE） | GPU 承担 `W_dense`（每 token 必过），CPU/SSD 承担 `W_exp`（每 token 只碰 1/top_k）。GPU 的加速比是确定的，且不需要每 token 把专家搬上卡 | `W_dense + KV ≤ V_eff` 且 `top_k / n_experts ≤ 1/8` |
| **batch > 1 的流水线并行** | 两个 batch 之间无数据依赖，GPU 算 A 批、CPU 算 B 批是**真并行**，吞吐近似相加 | 并发会话 ≥ 2，且各自 batch ≥ 1；**单流对话不适用** |
| **prefill / decode 分工** | prefill 是 compute-bound（吃 GPU），decode 是 bandwidth-bound（吃大内存）。长 prompt 场景能各取所长 | prompt > 4K 且需长输出；hidden state 来回一次只有几十 KB |
| **统一内存**（Apple Silicon / Grace Hopper） | 没有 PCIe 边界，"放置"退化成容量与带宽的分配问题，混合的代价模型完全不同 | `uma = true` |

#### 3.3.3 应该老实选一边的场景

| 场景 | 该怎么做 | 理由 |
|---|---|---|
| 模型能全放进显存 | **全 GPU**，不要混合 | 混合只增搬运 |
| 模型能全放进内存、单流对话 | **全 CPU**（或全 GPU if fits） | L1 的 PCIe 往返会吃掉收益；除非 `W_dense` 很小而 `W_exp` 很大 |
| 只有集显 | **全 CPU** | 集显与 CPU 争同一条内存带宽，混合是零和 |
| 模型大于内存 3 倍以上 | **别在本机跑**，建议云端 | 会退化成 0.0x tok/s，UI 应该直说 |

#### 3.3.4 我们不做的事

- **不做"自动张量切分"**（把单个矩阵按列劈到两设备）—— 每 token 都要跨设备求和，PCIe 成为串行瓶颈。
- **不做"动态换入换出"**（运行中把层在 GPU/CPU 之间搬）—— 抖动不可预测，且用户无法理解。
- **不做"混合=更快"的宣传语**。文案只能是"这条会以 X tok/s 跑，因为 Y"。

---

### 3.4 指标

#### 3.4.1 主指标

| 指标 | 定义 | 采集点 | 为什么不用别的 |
|---|---|---|---|
| **TTFT** | 请求被接受 → 第一个 token 吐出。**拆三段**：排队等待 / prefill 计算 / 冷页装入 | 网关侧时间戳；本地还要额外记"首次从盘装入的字节数" | 平均延迟会被长输出稀释，TTFT 才是"点了发送之后要等多久" |
| **稳定 tok/s** | 跳过前 8 个 token（预热与冷页），之后按 32-token 滑窗取 **p50**，同时报 **p10** | 流式 chunk 时间戳 | **不用峰值、不用全程均值**：峰值是噪声，均值被首 token 污染 |
| **`disk_read_bytes_per_token`** | 每个 decode step 从模型文件读出的字节数 | 引擎计数器（自有 runtime 时）或 OS 进程 I/O 计数（托管时） | 这是"换出导致重复读盘"的直接度量 |
| **`resident_hit_rate`** | 权重字节里**真从内存命中**的比例 | 引擎侧；**必须排除预取刚读上来的** | kimi-k3 踩过：原始 `hits` 因为算了预取，恒等于 100%，是假指标 |
| **`refault_rate`** | 每 token 被换出后又重新装入的页数 | OS 缺页计数 / 引擎 LRU 统计 | 区分"一次装好"与"反复抖" |
| **`vram_peak` / `ram_peak`** | 进程峰值 | OS | 用来校验预估是否离谱（预估偏差 > 40% 要自动降级展示为"估"） |

#### 3.4.2 报告纪律

1. **测 vs 估**必须分开标注。`measured` 用「测」，`estimated` 用「估」，`assumed` 用「按基线估」。
2. **抖动要露出来**：同一配置三次运行的离散度 > 25% 时，UI 显示区间而不是中位数。
   kimi-k3 的 33% 抖动说明这不是理论洁癖。
3. **不报峰值**。峰值 tok/s 只在"设备基准"页面出现，聊天与设置页一律 p50。
4. **换出成本必须可见**：L3 方案下，状态条要同时显示 `tok/s` 与 `每 token 读盘 X GB`。
   用户看到"1.8 s/token"可能无感，看到"每个字要从硬盘读 9.8 GB"立刻有判断。

---

### 3.5 界面

#### 3.5.1 设置 → 本地推理（一张表）

列：

| 列 | 内容 | 规则 |
|---|---|---|
| 模型 | 名称 + 量化档（如 `Qwen3.8-27B · Q4_K_M`） | 量化档现在没有 → 本期显示"—"，**不编造** |
| 放置方案 | `全 GPU` / `GPU 热层 + CPU 冷层` / `全 CPU` / `SSD 流式` | 四选一，配一个短标签（如 `L1`） |
| 显存 / 内存预估 | `6.2 GB / 18.0 GB` | 两个数分开，别合并成"内存占用" |
| 预估 TTFT | `1.2–1.9 s` | 区间；`估` 徽章 |
| 预估 tok/s | `14–18` | 区间；p50 口径 |
| 状态 / 降级原因 | `未降级` 或 amber 徽章 + 一句话 | **必须在一行内说完**，不能只藏在 tooltip 里 |

行可展开，显示：分层明细（GPU 几层 / CPU 几层 / 流式多少专家）、探测置信度逐项、`重新探测` 按钮。

空态：没有本地模型时，这张表显示**设备体检结果**（CPU 指令集 / 显存 / 内存 / 磁盘顺序与随机带宽），
外加"这台机器最多能全 GPU 跑 X B 的 Q4 模型 / 最多能全 CPU 跑 Y B"。这比一个空白表格有用。

排序：默认按"预计可用性"，能 L0 的在前，L3 的在后并单独分组，标题写「能跑，但会慢」。

#### 3.5.2 聊天输入框上方状态条

位置：`webui/src/components/chat/ChatComposer.vue:37` 的 `chat-context-status-row` 同一行（右侧），
或紧随 `ChatComposerContextBar`（`:54`）之下 —— 复用现有排版，不新增一层容器。

内容（单行，从左到右）：

```
[本地] RTX 4070 · 8 GB  |  i7-13700 · AVX2  |  NVMe 4.1 GB/s  |  预计 14–18 tok/s · 首字 1.2 s   [降级]
```

- 云端时：`[云端] DeepSeek`，不显示预估（云端速度不由我们决定，显示就是编）。
- 有降级时，末尾徽章可直接点开，展开一句原因 + "为什么这么判断"。
- **低于 3 tok/s 时整条变色**，并把文案换成时间口径：
  `这条回复预计约 6 分钟（1.8 s/token，每个 token 从硬盘读 9.8 GB）`。
- 预估偏差 > 40% 时，在**下一轮**状态条上加一行小字：`上一轮实测 2.4 s/token（预估 1.8）`。

#### 3.5.3 文案规则

| 不要 | 要 |
|---|---|
| "GPU 加速已启用" | "14 层在 GPU，79 层在 CPU；预计 6.1 tok/s" |
| "内存不足，已降级" | "显存 8.0 GB 装不下 12.4 GB 的权重，所以把 42 层放到了内存" |
| "offload ratio 0.68" | "每 token 要从 CPU 搬 3.1 GB 到显卡，约 0.14 s" |
| 一个确定数字 "12.4 tok/s" | 区间 "10–14 tok/s（估）" |

---

## 4. 分期（冻结期约束下的落地顺序）

| 期 | 内容 | 是否碰 `core/` | 前置 |
|---|---|---|---|
| **P0（本期）** | 本文档；前端在原型的静态数据上把这套界面做成可看的形状 | 否 | 无 |
| **P1** | 扩 `models.local.system` 的**只读**字段：`cpu_model`、`avx2/avx512/fma`、`physical_cores`、`numa_nodes`、`vram_total`、`uma`、`disk_seq_gbps`、`disk_rand_gbps`、`free_disk_gb`，每项带 `confidence` | 是（只加字段） | 冻结结束 |
| **P2** | 目录项加 `placement` 只读字段（方案 + 预估），由 P1 的探测结果算 | 是（只读计算） | P1 |
| **P3** | 真正控制放置：先实现对 Ollama 传 `num_gpu` / `num_ctx`，再做自有 runtime 的分层 | 是（改推理路径） | 有自有 runtime 或 Ollama 参数通道 |

**P1 之前不能做的事**：不要在任何界面写"混合推理""智能放置"。我们目前没有这个能力，
写了就是 §8 明令禁止的"机制宣称"。

---

## 5. 验收标准

本期（文档 + 设计）的验收：

- [x] 情报核实给出**一手来源**与**明确未核实项**，且指出原判断中"mmap"这一处需要修正。
- [x] 现状盘点 11 条，每条有 `文件:行` 证据与四级定级。
- [x] 放置阶梯四级，每级有触发条件、预估公式、降级原因文案。
- [x] 诚实边界写清"什么时候不该混合"。
- [x] 指标以 TTFT 与 p50 tok/s 为主，且显式拒绝峰值与假命中率。
- [x] 两处界面的列定义与文案规则。
- [x] 未改 `core/` 任何一行。

后续（P1 起）需要补齐的验证：

- 探测字段在 Windows / Linux / macOS 三平台各跑一次，记录 `measured` 覆盖率。
- 预估 tok/s 与实测 tok/s 的偏差分布（目标：p50 偏差 ≤ 35%，否则调整效率系数）。
- L1 滞回阈值重放：同一机器同一模型连续打开设置页 10 次，推荐方案变化次数应为 0。

---

## 6. 参考

- 一手：`https://github.com/FareedKhan-dev/kimi-k3-in-c`（README，v1.1.0，Apache-2.0）
- 二手拆解：`https://k3-kimi.com/blog/kimi-k3-8gb-ram/`（2026-09-25，含内存阶梯与细项审计）
- 旁证（另一实现的架构说明）：`https://github.com/JustVugg/colibri/blob/master/docs/kimi_k3.md`
- 本仓现状：`core/src/gateway/local_models.rs`、`core/src/gateway/methods.rs`、
  `core/src/cache/mod.rs`、`core/src/model/llm.rs`、`webui/src/views/LocalModelsView.vue`、
  `webui/src/components/chat/ChatComposer.vue`、`docs/internal/LOCAL_MODEL_WORKBENCH.md`
