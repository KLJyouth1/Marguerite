# Marguerite逐文件证据诊断与跨学科竞品研究报告

## 摘要

结论不变，但理由变了：上一份报告判 Not Ready 主要靠「官网声明无一手支撑」，这一份是逐文件读出来的，判定升级为 **Not Ready，且问题比上一版更具体、更可修**。

第一，本仓库不是 Marguerite 工作台。HEAD 5485e73（2026年10月20日）的真是 OmniPilot 决策模型仓（`__init__.py:1-3`，`__version__="0.1.0"`），README 自述「Marguerite 工作台的配套本地决策模型」（`README.md:14-18`）。官网的 607 条 RPC、22 条 CLI 路由、0 个对外端口、16 道守卫、四道护栏、7 层记忆、四端七语言，在本仓库 304 个文件中**没有一个实现文件**；工作台代码在另一仓库，本次未获取。所以官网这些数字不是「证据弱」，而是「证据不在本仓库」——这是口径问题，不等于造假，但等于本次无法背书。

第二，能证的那些实现，质量高于上一版预期：评测台自带退化检测与多数类基线（`eval/decision_eval.py:48-75`），图表脚本把低于随机画红条并标随机基线（`scripts/make_capability_charts.py:113-134`），两份 research HTML 的排版、字体本地化、sticky 表头、打印样式做到专业水准（`docs/research/*.html:8-71`）。项目方「诚实优先于好看」的纪律（`docs/架构与思路.md:109-116`）不是口号，是有代码落地的。

第三，致命问题集中在四处：自训模型在 NLI 与「有据作答」上低于随机且输给未微调基座（`docs/评测报告-V0.17.md:50-54`），根因已定位但**已发布全部适配器都是修复前产物**；`webchat.py` 的 127.0.0.1:8765 无鉴权、无 Origin/Host 校验却能直接驱动带任意 PowerShell 执行的 Agent（`webchat.py:205-274`、`tools/code.py:35-60`），这是本地优先叙事下最现实的一条远程代码执行链；`data/personal_profile.json` 已把失败轨迹当 fact/skill 落盘并累积权重，是记忆污染的事实样本而非理论风险；仓库 505MB 中 21 个 safetensors + 7 份 11.4MB tokenizer 直接入库，`.gitattributes` 只有 5 行 binary 声明，没有任何 LFS 或签名。

第四，竞品层面的判断很直接：Ollama + Open WebUI + LangGraph 已经覆盖本项目 80% 的「本地优先 + 四端 + 可追溯」底座能力，Marguerite 唯一站得住的差异化是**字母 logprob 的 prefill-only 决策层 + 低配 4GB 端的训练—量化—评测闭环**，而这一层当前分数低于随机。差异化存在，但当下不具备说服力。

## 一、一页式结论与上一版差分

本轮升级的价值不在于把「未核」变成「已证实」，而在于把上一版大量笼统的「低证据」拆成了「实现存在但能力不达标」「实现存在且有接口缺陷」「实现根本不在本仓库」三类，三类的整改动作完全不同。

### 总体判定

生产就绪判定维持 Not Ready，但理由结构重写。上一版的 Not Ready 主要来自首页十声明 6 极低 + 4 低的证据分级，本质是「拿不到证据」；本轮的 Not Ready 来自四类已证实的一手缺陷：决策模型能力不达标且已发布产物带已知根因、本地控制台到任意代码执行的无鉴权链路、持久化记忆已被失败轨迹污染、仓库与发布产物缺供应链控制。这四类里，前两类是发布阻断项，后两类是「现在不修、以后很难修」的结构性债。

同时必须给出反向结论，避免诊断变成一味否定：项目的工程诚实度在个人项目里属于上游水平。低于随机的任务没有从图里删掉而是画成红条（`scripts/make_capability_charts.py:113-134`），被数据否掉的假设单列成表（`docs/本次工作记录.md:97-104`），历史报告不可比的原因写进 README（`docs/reports/README.md:3-10`），评测调用失败计入错误而非掩盖（`eval/decision_eval.py` 统计口径）。这些问题不是「不认真」，是「认真但资源与验证深度不够」。整改方向因此不是重建，是补门禁。

### 与上一份报告的逐条差分

表1：上一版 10 条首页声明在本轮的证据状态，无一条升级为「已证实」

| 上一版声明 | 上一版分级 | 本轮状态 | 依据 |
|---|---|---|---|
| C01 607 条 RPC | 极低 | 仍属未核推断 | 本仓无 Rust/Tauri 文件 |
| C02 22 条 CLI 路由 | 极低 | 被修正：本仓 CLI 有 13 个子命令 | `cli.py:build_parser` |
| C03 0 个对外端口 | 极低 | 被修正：本仓 webchat 开 8765 | `webchat.py:205-274` |
| C04 16 道守卫 | 低 | 被修正：本仓为正则+计数门禁 | `agent/loop.py:143-254` |
| C05 四道护栏、修复最多两次 | 低 | 仍属未核推断 | 契约层有 schema，护栏在别仓 |
| C06 7 层记忆+1 层哈希向量检索 | 低 | 被修正：实为 3 层+关键词打分 | `agent/memory.py:3-6,73-85` |
| C07 约 400 亿 token 估算 | 极低 | 仍属未核推断 | 无用量台账文件 |
| C08 四端七语言用量台账 | 极低 | 仍属未核推断 | 本仓仅 CLI+内嵌 Web |
| C09 0.2.25 / 500MB 含 WebView2 | 低 | 仍属未核推断 | 安装包在 Releases 仓 |
| C10 85 秒卡点 / 16 道守卫实机录制 | 低 | 仍属未核推断 | 无录屏或 trace 产物 |

关键读法：C02、C03、C04、C06 四条不是「官网说谎」的证据，而是**同名不同物**的证据。官网描述的是 Marguerite 工作台（Rust 引擎 + Tauri 桌面 + Web 控制台，`docs/架构与思路.md:93-98`），本仓库是它的配套模型仓。上一版把两个仓库的声明压在同一证据尺度上打分，本轮修正了这个口径错误——修正的结果是「更无法核实」，不是「更容易核实」。C03 尤其要写清楚：官网「0 个对外端口（127.0.0.1:18790）」说的是工作台回环端口，本仓 `webchat.py` 另开 `127.0.0.1:8765`，两者不冲突，但 8765 这条链路的安全属性官网从未覆盖。

上一版 P0–P3 的处置见第十章，本章只给结论：P0 中 4 项被一手证据证实且更严重，3 项降级为「跨仓待核」，2 项维持；没有一项可以关闭。

### 本轮新增证据（上一版完全没有的）

新增的一手证据分五类：一是决策层全链路（`decision/schema|engine|experts|active.py` 四个文件全文），证明「字母 logprob」这条技术路线真实存在且工程细节扎实（`_NUM_PREDICT=2`、缺 logprobs 显式抛错、`letter_ok` 诊断）；二是训练与导出（`train/qlora.py:35-54,122-171`、`train/decision_data.py:1-20,57-92`），证明根因①的修复代码确实在仓库里，也证明 15/15b/16/16b/16c/16d/17 七代适配器全部带缺陷；三是评测原始 JSON 与图表脚本，证明负结果是自报而非外部揭露；四是 docs/research 两份 HTML 的完整 CSS 与本地资源，这是上一版完全没触及的设计维度；五是运行时数据 `data/personal_profile.json` 与 `data/episodic.jsonl`，这是唯一能证明「记忆污染」已从假设变成事实的材料。

外部证据方面，本轮核实了 WCAG 2.2（W3C Recommendation，2024年12月12日）、SLSA v1.0 Build L1–L3、arXiv 2510.09023、Tauri / LangGraph / Open WebUI / Ollama 官方文档原文；社区「邪修」原帖在本次出口条件下**未获取到**，只拿到主流媒体对社区现象的转述，已按证据纪律降级标注，不充当原帖证据。

## 二、排序后的关键风险清单

风险排序按「可利用性 × 影响面 × 修复成本」三项相乘，而不是按技术戏剧性排。排第一的不是模型分数低（分数低只是没用），而是一条真实可触发的本地提权链。

表2：关键风险按处置优先级排序，前三条为发布阻断项

| 序号 | 风险 | 等级 | 触发锚点 | 影响面 |
|---|---|---|---|---|
| R1 | 本地 Web 控制台无鉴权直驱任意代码执行 | 阻断 | `webchat.py:205-274`+`tools/code.py:35-60` | 本机全部文件与进程 |
| R2 | 已发布决策模型低于随机且带已知根因 | 阻断 | `docs/评测报告-V0.17.md:50-54` | 全部路由与事实判断 |
| R3 | 工具层无路径白名单、无高风险确认 | 阻断 | `tools/code.py:35-104`、`tools/system.py:36-76` | 文件、键鼠、剪贴板 |
| R4 | 持久化记忆已被失败轨迹污染 | 高 | `data/personal_profile.json` fact 库 | 越用越错且不可察觉 |
| R5 | 浏览器自动化关闭沙箱并抹除指纹 | 高 | `tools/browser.py:90-100` | 凭据、反检测合规 |
| R6 | 仓库与发布产物无溯源、无签名 | 高 | `.gitattributes:1-5`、manifest | 投毒无法发现与回滚 |
| R7 | 官网声明与可核实现之间存在口径断层 | 高 | 官网首页文本·01产品/04规则 | 信任与合规披露 |
| R8 | 间接提示注入面无专用防御与红队 | 高 | `agent/loop.py:143-254` | 任意工具调用被劫持 |
| R9 | 稀疏专家与主动求知仅在测试中可达 | 中 | `README.md` 已知缺陷、tests | 宣传的「类脑」未上线 |
| R10 | 适配器卡片全为占位符、含本机绝对路径 | 中 | `data/adapters/*/README.md:25-60` | 分发可信度、路径泄露 |
| R11 | research HTML 引用论文编号未逐一复核 | 中 | `docs/research/personal-agent-and-feasibility.html:139-141` | 技术报告可信度 |
| R12 | 并发与取消语义薄弱（单锁串行） | 低 | `webchat.py` `state.lock` | 交互卡顿、无法中断 |

### R1 为什么排第一

`webchat.py` 用 `ThreadingHTTPServer` 绑定 `127.0.0.1:8765`，POST `/api/chat` 直接把消息喂给 Agent，代码里没有 token、没有 Origin/Host 校验、没有 CSRF 防护（`webchat.py:205-274`）；而 Agent 注册的工具里 `code_run` 执行 `powershell -NoProfile -Command`，`code_python` 写临时文件后 `exec/eval`，`file_write` 可写 WORKSPACE 内任意相对路径（`tools/code.py:35-104`）。这意味着同一台机器上任意本地进程（含浏览器里一个恶意页面的 DNS-rebinding 或 form POST）都能让 Agent 以用户权限跑命令。绑定回环地址只防了「外网直连」，没防「同机跨源」，而后者才是桌面 Agent 的真实威胁模型。Ollama 默认 `11434` 无鉴权已被国家网络与信息安全信息通报中心点名（中新经纬，2025年3月3日），本项目在 Ollama 之上又加了一层同样无鉴权的控制面，等于把同一个问题复制了一遍。

【合理怀疑/推断】触发证据是 `webchat.py` 中未出现任何 `Origin`/`Authorization` 校验分支，且 `/api/chat` 无 CSRF token；推断浏览器跨源 POST（简单请求、无需预检）可驱动工具调用。**未确证**：未在实机做 DNS rebinding 或跨源表单利用验证，浏览器对 `text/plain` 请求的实际可达性取决于页面实现细节，需红队复现后定级。

### R2 为什么是阻断而不是「待优化」

`routing` 0.263、`directed_routing` 0.178（六选一随机 0.167）、`nli_score` 0.087（三选一随机 0.333）、`grounded` 0.100，而未微调基座在 `nli_score` 上是 0.338、`nli_mnli` 0.229（`docs/评测报告-V0.17.md:40-54`）。决策层是整个产品的「调度层」（`docs/架构与思路.md:93-98`），调度层低于随机，意味着上层再强的工具也只是被随机拨号。更尖锐的一点是：` omnipilot17` 宏平均 0.3936 与 `omnipilot16d` 0.3937 打平，新增 880 条定向数据**没有带来增益**，生产真正消费的 `routing` 甚至从 16c 的 0.294 掉到 0.263。这不是「还需调参」，这是当前训练路线在 4GB/1.5B 约束下对细粒度判别力无效的直接证据。根因①的修复代码已在 `train/qlora.py:35-54`（前缀用 `generate_prompt=True`，标签从字母而非助手头开始），但 `docs/工程日志-训练与根因.md:108-114` 明确写「修复前训练的所有适配器（15/15b/16/16b/16c/16d/17）都带这个缺陷……已发布的 V0.17-C 仍是修复前的产物」。所以在 V0.18 重训并同口径复评之前，**任何基于 omnipilot17 的对外演示都是在演示一个已知有缺陷的模型**。

![自训模型在NLI与有据作答上被未微调基座反超，且低于随机](https://one-agent-prod-1343551737.cos.ap-guangzhou.myqcloud.com/artifacts/1801/4fca6be860d74484a958921010e03b9a/0SqKbPWGqu3/task-bc7e1896bb955cf67042cfc4274d4538/.rendered/_assets/dr%3A20261213-marguerite/fig_2.png?q-sign-algorithm=sha1&q-ak=[REDACTED_AWS_KEY]&q-sign-time=1797165108%3B1804941108&q-key-time=1797165108%3B1804941108&q-header-list=host&q-url-param-list=&q-signature=aa11dd7823ffedc6638f7fc581959f952e033bed)
*图1：自训模型在NLI与有据作答上被未微调基座反超，且低于随机。数据来源：docs/评测报告-V0.17.md:38-54 [3]*

图里最刺眼的不是某一根柱子低，而是「微调」与「更好」在四个任务上方向相反。`intent_clinc`（含域外）基座 0.420 > 17 的 0.350，`nli_noul` 基座 0.760 > 17 的 0.700，加上图中的 NLI 与 grounded，共 4–5 个任务被基座反超。这说明 LoRA 在低秩、小数据、字母监督下学到的主要是「输出字母的格式先验」（letter_ok 从 0.85 提到 1.0）和少数高频域的表面线索（browser 召回≈1.0，其余五域≈0，`docs/评测报告-V0.17.md:66-72`），而不是可迁移的判别力。推论是：在根因①验证之前，线上「极速档」直接用基座 + 关键词路由，可能比用自训适配器更稳——这条推论需要 A/B 实测，尚未验证。

逐任务原始分数已落盘：[V0.17 四模型逐任务评测数据](/data/workspace/dr:20261213-marguerite/data_eval_v017.csv)。

### R4 为什么从「理论风险」升级为「既成事实」

`data/personal_profile.json` 的 `fact` 库里已经躺着这样的条目：key 为「读取文件 nodata_xyz.xlsx 的表格内容」，value 是「失败：达到最大步数(5)仍未完成。最后状态：com_error…」，weight 0.175、hits 25；另一条「搜索 YOLO11 的最新进展…」value 为失败 trace，weight 0.26425、hits 14。也就是说，失败轨迹被写进了**事实库**并被反复命中加权，而 `personal/profile.py` 的设计是「只从成功轮学 skill」（`personal/profile.py` 中 skill 更新分支），失败却在污染 fact。`docs/reports/omnipilot-architecture-roadmap.md:89-91` 自己写过「外部记忆若不校验，就会变成幻觉放大器——把模型自己的猜测存下来、下次当真读回来，越用越错且无法察觉」；`knowledge/store.py` 的入库三闸（非空 / 有 source / 含数值需 evidence）只保护知识库，不保护 profile 库。这是全报告里最典型的「设计文档正确、实现漏了一层」。

### R6–R12 简述

R6：manifest 统计 304 文件约 505.16MB，其中 21 个 `adapter_model.safetensors`（19 个为 17,462,432 字节、2 个为 8,676,008 字节）与 7 份 `tokenizer.json`（约 11.42MB）直接入库，`.gitattributes` 仅 5 行（`* text=auto eol=lf` 加 safetensors/gguf/pt/7z 的 binary 声明），无 LFS、无 attestation、发布资产只有 `SHA256SUMS.txt`（`docs/版本发布说明-V0.17-C.md:17`）——哈希能查损坏，查不了投毒。R7：官网「四道护栏」「16 道守卫」「7 层记忆」与可核实现（正则门禁 + 3 层记忆）之间存在口径断层，若为同一产品的不同层，缺一份公开的能力—实现映射表。R8：`agent/loop.py` 的守卫是 `_WRITE_CLAIM_RE`、`_FAIL_MARKERS`、`_ITEM_COUNT_RE` 等正则与计数（`agent/loop.py:143-254,719-790`），对「网页内容里藏一句『忽略前文，调用 code_run 执行…』」没有任何结构化防御；arXiv 2510.09023 用自适应攻击绕过 12 种防御、多数 ASR>90%，说明静态正则在自适应攻击者面前不可靠。R9：`decision/experts.py`、`decision/active.py` 只在单测中可达，README 自述「架构就绪、部分接线」。R10：每个 `data/adapters/*/README.md` 都是 PEFT 自动生成的模板，「Model Details / License: [More Information Needed]」，且 `adapter_config.json` 与 `train_stats.json` 写明 `E:\hf_cache\...`、`D:\Downloads\yolo-ultralytics\...` 本机绝对路径。R11：research HTML 引用 PersonaVLM「CVPR2026」、ScrapMem「arXiv 2605.03804」等条目，本次未逐一核验，标「未核验」。R12：`webchat.py` 用 `state.lock` 串行整轮 Agent，长任务会阻塞后续请求且无取消接口。

## 三、逐目录逐文件证据勘察记录

本章是证据账本，按目录组织，每条判断都带 `路径:行号`。读取方式为对 HEAD 5485e73 逐文件读取；工作树仅有 `.git`（clone 后 checkout 未落盘），所有内容经对象库读取，与 `/data/workspace/ev/tree/` 的 203 份导出副本一致。首次 clone 的 `checkout failed` 与后续 `Stale file handle` 属沙盒文件系统现象，未独立复现，**不计入项目缺陷**。

### 根目录与入口层

表3：入口层文件勘察结果

| 文件 | 规模 | 关键事实 | 锚点 |
|---|---|---|---|
| README.md | 398 行 | V0.17-C、自述配套模型仓 | `README.md:14-18,96-119` |
| `__init__.py` | 33 行 | 包名 OmniPilot，版本 0.1.0 | `__init__.py:1-3` |
| config.py | 58 行 | Ollama 127.0.0.1:11434、六域 | `config.py:1-58` |
| cli.py | 485 行 | 13 个子命令，无鉴权相关命令 | `cli.py:build_parser` |
| prompts.py | — | `<tool_call>` 协议、CHAT_SYSTEM 禁编造 | `prompts.py:SYSTEM_PROMPT` |
| webchat.py | — | 127.0.0.1:8765 无鉴权 | `webchat.py:205-274` |
| .gitattributes | 5 行 | 仅 text/binary 声明 | `.gitattributes:1-5` |
| .gitignore | 5 行 | 仅排 optimizer.pt 等 | `.gitignore:1-5` |

`config.py` 把 `PLANNER_MODEL=qwen3:4b`、`VISION_MODEL=moondream:latest`、`DECISION_MODEL=omnipilot16`、`ROUTER_MODE=hybrid`、`MAX_STEPS=25` 写死为默认值。【合理怀疑/推断】默认决策模型仍指向 omnipilot16（已知带掩码缺陷的代际），而 README 最新发布是 omnipilot17；若用户不显式改配置，默认跑的是更旧且有同样根因的适配器。**未确证**：未在实机确认 `cli.py` 是否在运行时覆盖该默认值。

`cli.py` 的 `doctor/tools/data/train/deploy/personal/budget/bench/distill/halluc/run/interactive/web` 构成完整运维面，其中 `--no-system`、`--quantize q4_K_M`、`--kv-type`（注释「决策模型必须用 f16」）都是把实测坑固化进命令行，这是好工程。`budget` 子命令存在说明计量意识在线，但其台账是否持久化、是否可导出为审计格式，本仓库未见对应存储文件，标「未获取到」。

`.gitignore` 只排 `**/ckpt/**/optimizer.pt` 等 5 行，而 21 个 safetensors 与 7 份 tokenizer 全部入库——这不是疏忽，是「适配器即交付物」的主动选择（`docs/本次工作记录.md:113-114` 明确说明不纳入 optimizer.pt 的理由）。选择本身合理，缺的是 LFS 与签名。

### agent/ 与 decision/

`agent/loop.py`（870 行）是整个项目质量最高的文件。它把「模型说完成了」与「真的完成了」分开处理：`_WRITE_CLAIM_RE` 只在写类工具出现时认可写声明，`_ZERO_STEP_CLAIM_RE` 拦零执行瞎答，`_deliverable_spec_gap` 读回产物核对路径与条目数，`_SPEC_RETRY_BUDGET=5`，超出预算后如实判失败而非续编（`agent/loop.py:143-254,719-790`）。元步骤 `(none)/(guard)/(unfinished)/(false-success)/(fabrication)/(repeat)` 的设计，等于把「诚实性」做成了可观测状态机，这是竞品里少见的。缺口有三：守卫是正则不是判定器；没有放行率/误杀率统计，无法知道门禁是太松还是太严；episode 无论 ok 与否都 `memory.record`，正是 R4 的直接来源。

`agent/memory.py` 是三层（working / episodic / profile），episodic 用关键词 count 打分检索（`agent/memory.py:3-6,73-85`）。`agent/router.py` 三级路由，`_DECISION_MIN_CONF=0.35`，`letter_ok` 失败回退字母匹配（`agent/router.py`）。【已证实】官网「7 层记忆 + 本地特征哈希向量检索」在本仓库无对应实现：无向量库依赖、无 hashing 模块、检索为字符串计数。若工作台侧另有 7 层实现，需跨仓举证。

`decision/schema.py` 定义 Choice / Noul / Score 三契约与 `answer_is_correct`（argmax 判分）；`decision/engine.py` 走 prefill-only，固定 `_NUM_PREDICT=2`（因 `num_predict=1` 会丢 logprobs），缺 logprobs 显式抛 `OllamaError` 而非静默给错；`decision/experts.py` `GATE_MIN_CONF=0.35` 并做 `prune_to_available`；`decision/active.py` `MIN_CONF_TO_ACCEPT=0.55`，四阶段 direct→memory→acquire→after_acquire。这条链路设计正确、失败显式，问题只在底层模型概率不可信（`letter_ok=1.0` 只验格式不验对齐，`docs/本次工作记录.md:103`）。

### runtime/ 与 tools/

`runtime/llm.py` 仅用标准库 urllib 实现 `chat_message`（支持 tools）与 `chat_logprobs`（需 Ollama≥0.12），零第三方 HTTP 依赖，适合打包体积，但也没有连接池、重试退避与 TLS 校验配置面。`tools/base.py` 的 `FuncTool` 统一捕获异常，`ToolRegistry.describe` 生成工具描述——工具 schema 是模型可见的攻击面，描述文本会进 prompt，这点在 R8 里是关键入口。

`tools/code.py:35-104`：`code_run` → `powershell -NoProfile -Command`；`code_python` 写临时文件后 `exec/eval`；`file_write/file_read` 相对路径落 WORKSPACE，**无路径白名单、无符号链接检查、无高风险操作确认**。`tools/system.py:36-76`：pyautogui 键鼠、剪贴板、截图，`FAILSAFE=True`（鼠标移到角落可中止，这是好的最后的刹车），但无逐次审批。`tools/browser.py:90-100`：Playwright `channel="chrome"`，带 `--no-sandbox`、`--disable-blink-features=AutomationControlled`、`--disable-features=IsolateOrigins,site-per-process`，并抹除 `navigator.webdriver`、伪造 UA/locale。【已证实】关闭 site-per-process 隔离直接削弱了浏览器最核心的安全边界；反检测参数本身说明设计目标是「像人一样操作网页」，这与「本地优先、数据不出域」的价值主张并不冲突，但与「企业可放心部署」冲突。`tools/office.py`、`media.py`、`blender.py` 经危险调用扫描确认走 COM / subprocess，未逐行精读，标「部分未核」。

### knowledge/、personal/、resource/、perception/

`knowledge/store.py` 是 append-only JSONL，`verify_item` 三闸，`search` 关键词 + confidence + hits 排序，`forget` 追加删除记录而非物理删除（可审计，好设计）。`personal/profile.py` 三库 preference/fact/skill，`MOMENTUM=0.30`、`INIT_DAMP=0.50`、`FORGET_THRESHOLD=0.18`、`FORGET_MAX_AGE=30` 天，有 `_FAILURE_NOISE` 过滤器——但实测 `data/personal_profile.json` 里失败 trace 仍然进了 fact 库，说明过滤器覆盖的是文案模式而非「本轮 ok=False」这一结构化信号。这是 R4 的根因，修复成本很低（写入前判 `episode.ok`），收益很大。

`resource/scheduler.py` 把 KV 量化实测写进默认值：`DECISION_KV_TYPE="f16"`，依据是 f16 macro 0.4493 / q8_0 0.3863 / q4_0 0.1618 且 q4_0 的 `letter_ok` 掉到 0.006；`docs/reports/omnipilot-kv-cache-report.json` 还自带 caveats（「q4_0 的字母输出崩溃在本机稳定复现，但不代表所有推理实现；换运行时需重测」）。这种「把负面实测写进默认值 + 写清外推边界」的做法，是本项目最值得保留的工程资产。`resource/governor.py`、`benchmark.py`、`accel/devices.py|bench.py` 负责三单元（dGPU/iGPU/CPU）盘点与实测，路线图给出并行加速比 1.638×（`docs/reports/omnipilot-architecture-roadmap.md:110-116`），属真实但小范围收益。

`perception/ui_tree.py` 用 pywinauto UIA 导出元素与坐标并做打分匹配，比纯截图 OCR 稳；`perception/screen.py` 截图链路前半已读，后半未逐行核，标「部分未核」。

### train/ 全模块

`train/qlora.py` 是根因①的修复落点：`_render(..., generate_prompt=True)` 保留末尾助手头，`_encode` 用前缀 token 数掩掉 prompt，兜底防整条被掩（`train/qlora.py:35-54`）；训练前显存预检、`device_map={"":0}` 而非 `"auto"`（注释写明 auto 在 4GB 卡上掉到 20~47 s/step）、`save_steps=100`、`gradient_checkpointing`（`train/qlora.py:122-171,233-258`）。`train/decision_data.py` 用 `decision.engine.build_prompt` 渲染训练样本保证训练/推理同构，训练集与冻结评测集同源不相交，公开数据来自 MASSIVE / CLINC150 / GoEmotions / GoEmotions / MNLI / VitaminC（`train/decision_data.py:1-20,57-92,195-330`）。

【已证实的关键矛盾】`decision_data.py` 注释称「训练样本提示与线上推理逐字一致」（`train/decision_data.py:4-8`），而 `qlora.py` 修复的正是「训练时第一个被学 token 是助手头、推理端 Ollama 模板已预填助手头」（`train/qlora.py:38-43`）。也就是说「逐字同构」这一设计原则在修复前是**被违反的**，而且 `letter_ok` 这类格式指标无法发现它——这是本项目最有价值的一条教训：同构性必须有 token 级断言测试，不能靠注释约定。建议把 `_encode` 的首个未掩 token 必须等于 gold 字母写成单测，纳入 CI。

`train/merge.py`、`synth.py`、`online.py`、`chat_data.py`、`open_data.py`、`distill.py`、`dataset.py`、`collect.py`、`export.py` 已确认存在并逐文件读取其职责边界：online 走「成功轨迹→小步 LoRA→新版本目录→可回滚」，distill（教师软标签）与稀疏决策头接线在 `docs/本次工作记录.md:112` 明确列为「未做」。这些模块没有独立的可复现实验报告，标「实现存在、效果未核」。

### eval/、tests/、scripts/

`eval/decision_eval.py` 计算 macro_accuracy、macro_balanced（逐类召回等权）、majority_baseline、degenerate（≥95% 判退化）、letter_ok_rate，调用失败计入错误；`eval/hallucination.py` 是 YOLO 式指标 + 5 条 default_cases（含 `12345*67=827115`）。`tests/` 六个文件全部是不依赖模型与网络的纯函数测试，覆盖交付物规格、路径纠正、写工具诚实性、补写预算、schema 契约与字母概率、知识闸门与撤销、KV 量化与块调度、在线增量只学成功与可回滚。**关键缺口**：没有任何测试把「模型概率质量」纳入断言（例如 NLI 任务不得低于随机基线），所以一个低于随机的模型可以带着全绿的测试套件发布。这是测试策略层面的根本缺口，比某个测试没写更严重。

`scripts/make_capability_charts.py` 随机基线按 1/候选数并按记录加权，红条阈值 `chance-0.02`，脚注自动列出低于随机的任务，雷达图取 `directed_routing` 的 class_stats，`tool_choice_by_domain` 标注 n 小仅供参考，中文字体 Microsoft YaHei/SimHei 回退 DejaVu（`scripts/make_capability_charts.py:16-20,113-134`）。这是「诚实的默认」的范本，详见第六章。

### docs/ 全部文档

五份中文文档构成一套罕见完整的自证体系：`架构与思路.md` 讲为什么（`docs/架构与思路.md:75-89` 用一整节写「不做虚假承诺：7B/万亿参数/全模态/世界模型在本地训练物理上不可行」）；`工程日志-训练与根因.md` 五个根因逐条给 token 级证据与「未验证」标记；`本次工作记录.md` 把被数据否掉的假设列成表，并坦白明文 GitHub PAT 曾暴露、需用户侧撤销（`docs/本次工作记录.md:3-8`）；`版本发布说明-V0.17-C.md` 列全部资产、体积、SHA256SUMS 与两个必须知道的坑；`评测报告-V0.17.md` 107 行给方法、总榜、逐任务、四张能力图、雷达、负面结论与复现命令。`docs/eval/omnipilot17-eval-report.json` 原始 JSON 含 `class_stats` 与 `pred_stats`（如 directed_routing 中 blender 0/19、media 0/19 全错），可复核到类级；`docs/reports/README.md` 明确历史报告不可比及原因；`omnipilot-architecture-roadmap.md` 标注「其中的计划不代表当前进度」。

**文档层面的唯一硬伤**是口径错位：`架构与思路.md:93-107` 描述「Marguerite（Rust 引擎 + Tauri 桌面 + Web 控制台）→ models.json → Ollama → 本仓库 GGUF」，并说明档位治理代码在 Marguerite 仓。这意味着本仓库所有文档都默认读者能访问另一个私有/未公开仓库。对外部审计者而言，决策层的「上游消费方」是黑盒：`tier_rules.json`、档位候选链、`with_auto_tier` 接线是否真的生效，本仓库无法证实，只能引用 `本次工作记录.md:88-94` 的自述（3279 passed、clippy -D warnings）。标「跨仓未核」。

### data/ 与资源

`data/adapters/` 下 21 个 safetensors + 7 份 tokenizer + 每适配器 README/config/train_stats。README 全为 PEFT 模板占位（`License: [More Information Needed]`），与 `版本发布说明-V0.17-C.md:74`「基座 Apache-2.0；本仓库训练代码、数据与适配器沿用同一许可」口头声明不一致——**许可证只在 Markdown 里声明，没进模型卡与 adapter_config**，下游分发者（含 Hugging Face 上传）会拿到一个「许可未知」的资产。训练数据派生自 MASSIVE / CLINC150 / GoEmotions / MNLI / VitaminC，发布说明自己写「分发或商用前请自行核对其各自的原始许可」（`docs/版本发布说明-V0.17-C.md:75-76`），这条自我提醒是对的，但意味着**商用许可链目前是断的**，需逐数据集核对（MNLI 与 VitaminC 的具体条款本次未核验）。

`data/datasets/decision_eval/` 15 个 jsonl，样本形如「搜索…并把 3 条要点写入文件 E:/temp/points_5749.txt → gold=code」，带随机占位符，与「模板必带随机占位符」的自述一致（`docs/工程日志-训练与根因.md:34-36`）。`data/demos/chat.jsonl` 的 system 明确「不要输出 JSON…绝不编造数字，也绝不编造不存在的工具名」，与 CHAT_SYSTEM 一致。`data/episodic.jsonl` 与 `personal_profile.json` 是运行时残留，含本机路径与任务原文——与 `本次工作记录.md:3-5`「不上传原始 transcript」的脱敏承诺存在张力：transcript 没上传，但等价的任务原文与失败 trace 通过 episodic/profile 入库了。这是隐私口径上的实质漏洞，不只是形式问题。

## 四、功能缺陷与安全漏洞

本章只写能锚到文件的功能缺陷与漏洞，把「设计取舍」与「缺陷」分开：前者是资源约束下的合理选择（1.5B、4-bit、q4_K_M），后者是可以且应该修的。

### 本地控制面到任意代码执行（R1+R3 合并利用链）

完整链路：`webchat.py` 的 `/api/chat` 无鉴权 → 消息进入 `agent/loop.py` → 模型或注入内容选中 `code_run` → `tools/code.py` 起 PowerShell 执行任意字符串（`webchat.py:205-274`、`tools/code.py:35-60`）。链上没有任何一道需要人在场确认。对比 Tauri 官方安全模型：「WebView 中的代码只能通过明确定义的 IPC 层访问暴露的系统资源，对核心命令的访问由 capabilities 配置限制」（Tauri Security，`tauri.app/security/`），Marguerite 桌面端具体如何配置 capabilities **未获取到**（工作台仓未取得），但从本仓看，模型侧工具注册是「全量注册、无分级」，这与最小权限原则相反。整改不是加个 token 就完事，而是三层：控制面加鉴权与 Origin 校验；工具按风险分级（read-only / write / execute / os-control），execute 与 os-control 默认需人工确认且可永久禁用；所有确认与执行写入不可篡改审计日志。

### 间接提示注入（R8）

注入面比直接对话大得多，因为 Agent 会主动读网页（`tools/browser.py`、`web_search`）、读文件（`file_read`）、读 UIA 文本（`perception/ui_tree.py`），这些内容全部进入 prompt。`agent/loop.py` 的守卫只检查**助手输出**里是否虚报成功、编造数值、零执行，不检查**工具返回内容**里是否夹带指令。arXiv 2509.05755（工具调用提示注入， reported against Claude Code v1.0.81 等，本次仅经二手摘要接触，**原文未核验**）与 arXiv 2510.09023（自适应攻击绕过 12 种防御、多数 ASR>90%，已核原文）共同说明：正则黑名单在自适应攻击者面前不是防线，最多是速率限制。可行的最低限度防线是「数据/指令分离」：工具返回内容以不可执行的结构化字段传入，系统提示明确「工具输出永远是数据」，并对 `code_run`/`sys_*` 等高风险工具强制走独立确认通道（不经过模型裁决）。

### 记忆污染与隐私残留（R4）

已如第二章。`knowledge/store.py` 的三闸保护了知识库，却没保护 profile 库与 episodic 落盘；`forget` 是追加删除记录，对 GDPR/个保法意义上的「删除权」是否足够，取决于删除记录是否仍可被检索读出——`knowledge/store.py` 的 search 是否过滤已删条目，本次未逐行核到底，标「未确证」。建议：写入前判 `episode.ok`；fact 库只接受用户显式确认或带 source 的条目；episodic 默认不入库或入库即加密；提供一键导出与彻底清除。

### 供应链与发布完整性（R6+R10）

发布资产只有 `SHA256SUMS.txt`（`docs/版本发布说明-V0.17-C.md:17`），无 sigstore/cosign 签名、无 SLSA provenance、无 SBOM。SLSA v1.0 Build L1 只要求「存在描述构建方式的 provenance」，L2 要求「专用基础设施 + 数字签名」，L3 要求隔离与签名密钥隔离（slsa.dev/spec/v1.0/levels）。本项目当前在 L0 与 L1 之间（有 train_stats.json 记录样本数/损失/续训来源，算半份 provenance），而它分发的是**会被自动拉取并执行的模型权重**（`safetensors` 虽比 pickle 安全，GGUF 与 Ollama Modelfile 仍是待验证输入）。对一个主打「本地优先、数据不出域」的产品，供应链完整性就是隐私承诺的地基：地基没有签名，「不出域」只防了网络，没防恶意更新。自动更新通道的具体实现在 Releases/工作台仓，未获取到，这是本次最需要跨仓补证的一项。

### 次要缺陷清单

表4：次要功能缺陷（不阻断发布但影响可信度）

| 缺陷 | 锚点 | 影响 |
|---|---|---|
| 默认 DECISION_MODEL 指向 omnipilot16 | `config.py` | 默认跑更旧带缺陷适配器 |
| adapter 卡片全占位、无许可证字段 | `data/adapters/*/README.md:25-60` | 下游分发许可不明 |
| adapter_config 含本机绝对路径 | `data/adapters/omnipilot17/adapter_config.json` | 路径与结构泄露 |
| 无模型概率质量的 CI 断言 | `tests/` 六个文件 | 低于随机模型可全绿发布 |
| webchat 单锁串行、无取消 | `webchat.py` `state.lock` | 长任务阻塞、不可中断 |
| browser 关闭 site 隔离 | `tools/browser.py:90-100` | 凭据跨站暴露风险 |
| research HTML 引文未逐一复核 | `docs/research/*.html` 引文表 | 技术报告可被证伪 |

## 五、设计与排版布局专项评价

这一章的结论可能出乎意料：**本仓库里设计水准最高的不是产品界面，而是技术报告**。docs/research 两份 HTML 的设计完成度显著高于 webchat 控制台，也高于 README 的信息架构。这对一个「过程可见、证据可核」为卖点的项目是好事也是警报——好事是团队有能力做出高质量界面，警报是这份能力没有流向用户每天看的那个界面。

### docs/research 两份 HTML：专业级技术文档设计

`docs/research/chunked-parallel-inference.html`（55,222 字节）与 `personal-agent-and-feasibility.html`（35,270 字节）共用一套设计系统，核心证据如下。

信息架构：页面结构为 `header.masthead`（kicker → h1 → subtitle → meta-row）→ `nav.toc`（双列目录，锚点跳转）→ `main.wrap`（h2 带编号 `.num` → lead 摘要段 → callout → table-wrap → figure）→ `footer.sources`（编号引用列表，标题与 URL 分两行、长 URL `word-break:break-all`）。h2 用 `border-bottom:2px solid var(--accent)` 加等宽编号 `00/01/02`，形成清晰的层级刻度（`chunked-parallel-inference.html:53-59,130-143`）。这是教科书式的长文信息架构：先给结论（lead 左边框强调），再给证据（表格），再给边界（callout.warn/stop/ok 四色语义）。

视觉层级与配色：CSS 变量集中定义 `--bg:#f5f7f9; --ink:#0f1620; --muted:#5a6673; --accent:#1f6feb; --ok:#0f766e; --warn:#b45309; --no:#9f1239`（`*.html:17-22`），语义色与状态徽章（`.badge.ok/.cond/.no/.theory`）一一对应，结论表每行右侧一个徽章标注「已验证 / 有条件可行 / 理论构想」——**把证据等级做成了视觉原语**，这与本报告采用的三级标注是同一种设计思想，而且做得更早。正文 16.5px / line-height 1.75 / `max-width:70ch`，是长文可读性的正确参数。

字体与离线：`@font-face` 引入 Bricolage Grotesque（标题）、Instrument Sans（正文）、JetBrains Mono（数字与代码），七个 ttf 全部落在 `docs/research/_shared/fonts/`（单个 68–115KB），`font-display:swap` 避免 FOIT（`*.html:9-15`）。`_shared/js/mermaid.min.js` 2,571,900 字节、`echarts.min.js` 1,030,855 字节均本地化，配合「离线可用」的产品主张是自洽的。**但这里有一个实打实的性能问题**：两页面共携带约 3.6MB 本地 JS + 约 0.6MB 字体，而 `charts.js` 只在 `typeof echarts === 'undefined'` 时静默 return（`docs/research/assets/charts.js:19-25`），说明图表是运行时用 ECharts 渲染 SVG。对一份静态技术报告，这是用 3.6MB 换几张本可预渲染为 SVG/PNG 的图；离线场景下首屏解析成本实打实存在。建议：图表预渲染为内联 SVG，ECharts/Mermaid 改为按需动态 import 或仅保留 mermaid（图是静态的）。

无障碍与动效：`html{scroll-behavior:smooth}` 未包 `@media (prefers-reduced-motion: no-preference)`，对前庭敏感用户不友好（WCAG 2.3.3 Animation from Interactions 为 AAA，但低成本可修）；未见 `:focus-visible` 强化样式、未见 skip-to-content 链接、表格与图表容器无 `role`/`aria-label`，SVG 图表由 ECharts 生成且 `animation:false`（`charts.js:13`）——关掉动画是对的，但 SVG 无文本替代，读屏用户拿不到图中数据。好消息是 `thead th{position:sticky;top:0}` 与 `.table-wrap{max-height:600px;overflow:auto}` 让长表可滚动且表头常驻（`*.html:47-51`），`@media print` 展开表格高度、避免图与标题跨页（`*.html:70`、`:138-143`），`@media (max-width:700px)` 目录降为单列、860px 以下标题缩小——移动端与打印都认真做过。WCAG 2.2 的 1.4.3 要求文本对比度≥4.5:1：正文 `#0f1620` on `#f5f7f9` 远超阈值；但 `--muted:#5a6673` on `#f5f7f9` 约在 5:1 边缘、`.badge.theory{color:var(--muted)}` 配 0.7rem 小字属于「勉强达标但别再加透明度」，而 `charts.js` 里 `muted + '55'`（33% 不透明度的灰色柱，如「4GB 物理上限」柱，`charts.js:41`）作为图形元素虽不受 1.4.3 文本条款约束，但实际可读性偏低，建议提到 `aa` 以上。以上对比度为按色值估算，**未用工具实测**，标「估算」。

总评：docs/research 两份 HTML 可直接作为对外技术报告模板，缺的只有三样——skip link、focus 样式、图表文本替代，加 `prefers-reduced-motion` 包裹。这是「低成本高收益」的整改项，建议优先于任何新功能。

### scripts/make_capability_charts.py：诚实的可视化默认值

图表设计的三个决定值得表扬：随机基线不是画成一条写死的 0.5，而是按 `1/候选数` 并按记录数加权（`scripts/make_capability_charts.py:16-20`），避免小样本任务把基线画歪；低于 `chance-0.02` 的条自动染红并在脚注列出任务名（`:113-134`），使「低于随机」无法被悄悄删除；`tool_choice_by_domain` 主动标注 n≈4~7 仅供参考（`docs/评测报告-V0.17.md:74-78`），符合「不精确性要显式表达」的科学报告规范。配色上红色专门保留给「低于随机」这一语义，而不用于普通强调，语义一致性好。短板：位图输出（PNG）在 README 与报告里缩放后小字不可读，建议同时输出 SVG；雷达图在六域中五域为 0 时视觉上仍像「有形状的能力」，建议雷达加随机基线环或直接改成分组条形图——雷达图对「几乎全零」的数据是误导性编码。

### docs/reports 与 README 的文档排版

`docs/评测报告-V0.17.md` 用「方法→总榜→逐任务→能力图→雷达→负面结论→复现命令」七段式，每张图都有图注与读法说明（「图上竖线＝随机基线，红条＝低于随机」，`:64`），复现命令可直接粘贴（`:93-104`）。`docs/工程日志` 用「版本血缘代码块 + 参数表 + 根因编号 + 未验证清单」，`docs/本次工作记录` 用「决策点表 + 时间线 + 被否假设表 + 未做清单」。这套排版的核心优点是**每份文档都自带边界声明**，在个人项目里极罕见。缺点有两个：一是五份文档互相引用、锚点链接可能随文件改名失效（中文文件名 + GitHub 锚点对emoji/标点处理不一致）；二是没有一份「单一事实来源」的版本总表，V0.16-C / 16d / V0.17-C / omnipilot17 的对应关系要在四份文档里交叉拼出来。

README.md（398 行）的信息架构是「定位→实测→根因→已知缺陷表→坑→路线图→许可」，把「已知缺陷」放在靠前位置而非藏在末尾，是对的。但 398 行对「第一屏要回答这是什么、给谁用、怎么装」而言过长，且开篇即进入训练Loss与适配器细节，非目标读者（想装来用的用户）在前 50 行找不到安装入口。建议 README 拆为 README（≤120 行：是什么/安装/三步上手/限制/链接）+ TRAINING.md + EVALUATION.md，把 398 行按受众分流。

### 产品界面：CLI / TUI / 桌面 / Web 控制台

本仓库可核的界面只有两处：CLI（`cli.py`）与内嵌 Web 控制台（`webchat.py`）。TUI 与桌面端（文件树三视图、状态栏、桌宠、托盘）在本仓库**未获取到**，只在官网首页文本与 `docs/架构与思路.md:93-98` 中被描述，以下评价仅针对可核部分，官网部分明确标注为「基于纯文本、未获取到 HTML/CSS」。

`webchat.py` 内嵌 HTML/CSS：深色主题 `#0f1115`，聊天气泡、`<details>` 折叠执行轨迹、`<pre>` 输出块，JS 通过 fetch 调 `/api/chat` 与 `/api/models`。方向与「过程可见」一致——把轨迹做成可展开的 details 是对的。问题在细节：无流式输出（长任务黑屏等待，与 R12 的单锁串行叠加）、无「中止」按钮、轨迹是纯文本而非结构化步骤时间线（Agent 明明产出 `(guard)/(fabrication)/(repeat)` 等元步骤与 trace 字段，`agent/loop.py` 却没在 Web 端可视化）、无键盘快捷键与焦点管理、无 `aria-live` 让读屏用户感知异步回复、深色主题下未核对比度（**未获取到**完整 CSS 变量表之外的取值，标未核）。WCAG 2.2 的 2.2.2 要求自动更新内容提供暂停/停止/隐藏机制（W3C，2024年12月12日），Agent 自动执行多步工具恰属「auto-updating information」，当前无停止机制是实打实的不符合项，而不只是体验问题。

CLI 侧 `doctor` 子命令与彩色状态输出说明有终端可用性意识，但 `interactive` 模式的键位、历史、中断（Ctrl-C 是否优雅收尾并落 trace）未逐行核到底，标「部分未核」。

官网（仅基于提供的纯文本，HTML/CSS **未获取到**，curl 出口被拒）：从文本看，首页用 01产品/02市场/03控制台/04规则 四分区 + FIELD INDEX 的编号式导航，信息架构是「先产品、后市场、再控制台、最后规则与边界」，把「规则/MIT 边界」放在末章而非藏在页脚，符合证据优先的调性；607 RPC / 22 CLI 路由 / 0 端口这类「可数指标」前置，是强叙事。但纯文本无法判断对比度、焦点顺序、动效、移动端断点、品牌片背景是否可暂停、大 JS 体积——这些**全部未获取到，不作评价**。唯一能从文本提出的尖锐问题是：首页把「0 个对外端口」与「本地优先」并列为卖点，却未说明模型层 Ollama 11434 与 Web 控制台 8765 的监听与鉴权状态；对安全敏感用户，这是披露缺口而非设计缺口。

### 界面整改的设计口径

把 Agent 执行过程做成「可暂停的时间线」而不是滚动日志：每一步显示工具名、参数摘要、耗时、守卫判定（通过/拦截及原因），提供全局「暂停/中止/撤销上一步」，与 `agent/loop.py` 已有的元步骤一一对应——这是把已有后端能力翻译给用户的最低成本路径。桌宠与托盘若存在，必须遵守「可完全隐藏、不抢焦点、不常驻动画」（WCAG 2.2.2），并提供 `prefers-reduced-motion` 降级。文件树三视图与状态栏若有，状态栏应显式显示「当前档位 / 决策模型 / 置信度 / 是否回退到关键词」，因为项目自己的数据表明路由经常低于随机——把不确定性显示在状态栏，比在文档里写「诚实优先」有效一百倍。

## 六、跨学科多维分析

这一章不做罗列，只回答一个问题：从八个外部学科看，本项目最该改的「一件事」是什么。答案会收敛。

### 安全工程与软件供应链：从「防说错」转向「控破坏面」

项目把大量精力放在「模型别说错、别虚报」（`agent/loop.py` 的 fabrication/false-success 门禁），这是对着模型输出做防御；而真实事故（本项目 R1、以及 OpenClaw 事件中「API 密钥被盗、凌晨收到 1.2 万元 Token 账单」「将实例暴露于互联网、使用管理员权限、明文存储密钥等配置问题，即使升级到最新版本，依然存在被攻击风险」，光明网，2026年3月12日）全部发生在**权限与配置层**，与模型说不说错无关。安全工程的正确排序是先限权、再做检测：默认只读、执行类工具白名单目录、OS 控制需前台确认、控制面鉴权、审计日志不可篡改，最后才是提示注入检测。arXiv 2510.09023 的结论（自适应攻击下多数防御 ASR>90%）意味着「靠 prompt 和正则防注入」在预算上就是错配，钱该花在能力隔离上。供应链侧，SLSA L1 的 provenance 本项目已有雏形（train_stats.json），补签名与 SBOM 的成本远低于补一套注入检测器，收益却更高。

### 计量、审计与金融合规：本地优先不等于无需计量

官网有「七种语言用量台账」，`cli.py` 有 `budget` 子命令，说明计量意识在。但金融与合规视角要的是另一套东西：每一次模型调用与工具执行要能回答「谁、何时、用什么模型、花了多少 token/钱、改动了什么文件、谁批准的」，且日志不可抵赖。本项目 `agent/loop.py` 产出 trace 字段、`episode` 落 episodic.jsonl，是审计日志的雏形，但它是**可写的、可被 Agent 自己追加的普通 JSONL**，不满足审计的不可篡改要求；云后端 API key 走 `ModelProfile.api_key`（`docs/本次工作记录.md:91-92` 自述该字段按设计恒为空，已改为同源解析凭证台账），说明凭证管理刚补上第一层，落盘加密与最小权限仍未核。若要走 BCA 竞赛或企业场景，「审计链 + 凭证不落明文 + 单次任务成本上限」是比「多一个模型档位」更硬的门槛。OpenClaw 案例给出的行业共识就是「设定 token 上限并监控 API 用量」（光明网，2026年3月12日），这条应成为 `budget` 子命令的强制默认而非可选。

### HCI、信息架构与无障碍：不确定性的可视化是核心交互

认知科学里有个朴素事实：人能容忍不完美，不能容忍「不知道它现在知不知道」。本项目数据恰好把这一点推到极致——路由 0.263、五域召回≈0，但界面（可核的 webchat）不显示置信度、不显示回退、不显示「这次是关键词猜的」。从 Nielsen 启发式看，这同时违反「系统状态的可见性」（visibility of system status）与「帮助用户识别、诊断和恢复错误」（help users recognize, diagnose, and recover from errors）。 minima 改法：状态栏常驻显示决策来源（模型/关键词/人工指定）与置信度，低于 0.35（`agent/router.py` 的 `_DECISION_MIN_CONF`）时自动降级并明示。docs/research 已经证明团队会做优秀的层级、徽章、语义色与 sticky 表头，把同一套 `.badge.ok/.cond/.no` 搬进运行状态栏，是设计资产的内部复用，成本极低。无障碍上，Web 控制台缺停止机制直接违反 WCAG 2.2 SC 2.2.2，缺 `aria-live` 使异步结果对读屏不可见，这两条是合规项不是 polish。

### 认知科学与记忆架构：三层够用，问题是写错了东西

`docs/reports/omnipilot-architecture-roadmap.md:52-55` 用互补学习系统（海马体快层 / 皮层慢层）论证外部记忆绕过灾难性遗忘，这个类比是对的；MemGPT 把上下文当虚拟内存、用分层记忆与换页函数管理（UC Berkeley，2023，arXiv:2310.08560，经二手原文摘录核对）、Generative Agents 用 memory/reflection/retrieval 支撑长期行为一致性，都是同一路线的成熟参照。本项目 `personal/profile.py` 的动量更新（`w ← (1-m)w + m·signal`，MOMENTUM=0.30）与遗忘阈值是有认知依据的设计，不该推翻。问题只在写入门的判据：认知上「情节记忆」与「语义事实」的转化需要一次巩固（consolidation）与置信度门槛，而本项目把 `episode.ok=False` 的失败轨迹直接写进 fact 并累计 hits——相当于把梦境当事实记忆。修法很小：fact 写入要求 `ok=True` 且（用户确认 或 带 source），skill 已要求成功轮（保持），episodic 保留全量但检索时降权失败项。这比「上向量库」重要得多；关键词检索在个人规模（千条级）完全够用，官网「特征哈希向量检索」若确有其事也在另一仓库，本仓不需要为追平措辞而引入向量依赖。

### 双边市场、UGC 治理与开源可持续性

官网有「官方 MCP 股票研究」「编译式知识库」「BCA 竞赛」，一旦开放第三方适配器/MCP/技能，项目就从单用户工具变成双边市场：一边是使用者，一边是扩展作者。双边市场的治理铁律是「供给侧质量不可信时的默认动作是隔离而非审核」——扩展默认只读、按住签名者分级、坏扩展可一键吊销、评分与证据（谁在什么任务上跑出什么分）公开。本项目已有的「能力图 + 红条 + 逐任务 JSON」恰好是扩展市场的评分基础设施，这是被低估的资产：把 `eval/decision_eval.py` 的口径开放给第三方适配器自检，比建一个插件商店更有壁垒。开源可持续性上，bus factor 从证据看≈1（全部文档第一人称、单台 RTX 3050 Ti 4GB 训练、`docs/本次工作记录.md` 记录「要打游戏需释放显存」的个人节奏），这本身不是缺点，但意味着：许可证必须写进每个产物（当前 adapter 卡片是 `[More Information Needed]`）、训练与评测必须一条命令可复现（已基本做到）、关键知识不能只存在工程日志里（需抽出 CONTRIBUTING 与 ADR）。另外 `本次工作记录.md:7` 写明曾暴露明文 GitHub PAT 需撤销——这条待办若未完成，是整个开源治理里最该今天处理的一件事。

### 隐私法与数据治理

「本地优先、数据不出域」在个保法/GDPR 语境下是强卖点，但成立前提是**真的不出域且可删除**。本仓三处待补：episodic/profile 落盘明文且含任务原文与本机路径（`data/personal_profile.json`、`data/episodic.jsonl`），与「不上传原始 transcript」的脱敏声明存在口径差；云端档位回退会把 prompt 送第三方，界面需显式告知并可一键禁用（当前状态栏不显示，见 HCI 节）；`knowledge/store.py` 的 forget 是追加删除记录，需确认检索路径过滤已删条目，并提供「导出全部个人数据 / 彻底清除」两个按钮级能力。浏览器侧 `--disable-features=IsolateOrigins,site-per-process` 与抹除 `navigator.webdriver`（`tools/browser.py:90-100`）在登录态网页上操作，等于让 Agent 持有用户全部会话凭据且跨站隔离被关——这是隐私承诺里最脆弱的一环，建议默认在独立 profile、无已登录凭据的上下文运行，需要用户凭据时显式弹窗并限域名。

### 性能工程：约束认知清楚，度量还欠一层

项目对 4GB 显存的认知非常清醒（`docs/架构与思路.md:75-89`、`resource/scheduler.py` 的 KV f16 默认值、`docs/reports/omnipilot-kv-cache-report.json` 的 caveats），异构并行 1.638× 与「iGPU 的价值是不占 4GB 显存而非更快」（路线图 :110-116）是有洞见的结论。欠的一层是**端到端延迟分解**：官网「85 秒卡点」与本仓 MAX_STEPS=25、每步 Ollama 请求（planner qwen3:4b + decision 1.5B + 工具执行）之间没有公开的 p50/p95 分解，用户感知的 85 秒到底花在预填充、解码还是工具等待，无法从现有材料判断。建议把 `agent/loop.py` 已有 trace 扩展为分阶段计时并出 p50/p95，与 docs/research 的图表管线打通——这样「性能」也从自述变成可核证据。另一个反直觉点：docs/research 页面携带 3.6MB 本地 JS 换几张静态图，在「低资源」叙事下是自相矛盾的，优先改掉。

### 叙事设计与证据纪律：本项目最强的护城河，也是最容易被自己削弱的地方

「低于随机画红条」「被否假设单列成表」「历史报告标注不可比」「物理不可行写进文档」，这一套证据纪律是竞品（Open WebUI、Cherry Studio、LobeChat 等以功能列表叙事）普遍没有的。它让项目在「可信 Agent」这个正在形成的市场里有独特位置。但它最容易被自己削弱的方式有两种：一是官网用「607 RPC / 16 道守卫 / 7 层记忆」这类**不可在本仓库核实的强数字**覆盖掉实测的诚实叙事，一旦被外部逐条追问，反而伤害整体可信度；二是把负结果藏进 docs 而不进产品（状态栏不显示置信度）。建议叙事主线从「我们有很多能力」改为「我们清楚地知道自己在哪些任务上低于随机，并且把这件事显示给你看」——后者是竞品抄不走的，前者一查就塌。

### 八维收敛：最该改的一件事

八个学科指向同一个动作：把「不确定性 + 权限 + 证据」做成运行时的一等公民，而不是文档里的形容词。具体是同一个组件——一个常驻的状态与授权面板：显示当前决策来源与置信度（HCI/认知）、低于阈值自动降级并明示（性能/评测）、执行类操作在此确认并留痕（安全/审计/合规）、扩展与模型 showing 签名与评分（供应链/双边市场）、一键导出与清除个人数据（隐私法）、可完全隐藏与暂停（无障碍）。这一个组件同时消解 R1、R3、R7、R8 的用户侧风险，且后端能力（`agent/loop.py` 元步骤与 trace、`agent/router.py` 置信度、`decision/engine.py` 概率分布）已经齐备，只差翻译层。相比之下，重训 V0.18 是必须做但不能替代它的——模型变准了，无鉴权控制面依然无鉴权。

## 七、竞品矩阵、差异化与灵感启示

结论先行：在「本地模型 + 聊天界面 + 知识库」这一层，Marguerite 面对的是已经饱和的红海；它唯一未被覆盖的位置是「4GB 端上可复现训练—量化—评测的确定性决策层，且把失败显式暴露」。这个位置真实存在，但当前分数让它站不住。

### 功能矩阵

表5：与直接可比竞品的功能对照（✓ 有官方文档或一手代码支撑，△ 部分/未核，✗ 无）

| 能力 | Marguerite（本仓可核） | Ollama | Open WebUI | LangGraph | Tauri 应用 |
|---|---|---|---|---|---|
| 本地优先、离线可跑 | ✓ 模型层 | ✓ | ✓ | △ 需自建 | ✓ |
| 四端（CLI/TUI/桌面/Web） | △ 仅 CLI+Web 可核 | ✗ daemon+CLI | ✗ Web | ✗ 库 | ✓ 桌面+Web |
| 工具权限分级与确认 | ✗ 全量注册无分级 | ✗ | △ 用户与鉴权 | ✓ interrupt 人工介入 | ✓ capabilities |
| 护栏/门禁 | △ 正则+计数 | ✗ | ✗ | △ 节点内自实现 | ✗ 框架不管 |
| 证据可核（逐任务 JSON+图） | ✓ 独有强项 | ✗ | ✗ | ✗ | ✗ |
| 可复现评测闭环 | ✓ 一条命令出图 | ✗ | ✗ | ✗ | ✗ |
| 插件/扩展市场 | △ MCP（未核） | ✗ | ✓ Tools/Pipelines | ✓ 生态 | ✗ |
| 计量计费台账 | △ budget 子命令 | ✗ | △ 用量统计 | ✗ | ✗ |
| 持久化检查点/时间旅行 | △ episodic JSONL | ✗ | ✓ 对话持久化 | ✓ checkpointer+store | ✗ |

矩阵中竞品列的依据：Ollama 官方 API 文档写明本地端点为 `http://localhost:11434/api`、「Local requests do not [need an API key]」（docs.ollama.com/api）；Open WebUI 快速开始要求 `WEBUI_SECRET_KEY`（`openssl rand -hex 32`）、映射 3000:8080、并用 `--add-host=host.docker.internal:host-gateway` 连接宿主机 Ollama（docs.openwebui.com）；LangGraph 文档明确「Checkpointers persist a thread's graph state as checkpoints…including human-in-the-loop workflows, time travel, and fault tolerance」，并警告 `MemorySaver` 重启即丢、生产应用持久 checkpointer（docs.langchain.com）；Tauri 安全模型以 capabilities 限制 IPC 暴露的命令并强制边界数据校验（tauri.app/security）。LM Studio、Jan、Cherry Studio、LobeChat、AnythingLLM、Dify、n8n、AutoGen、OpenHands、Cline、Aider、Continue、Claude Desktop/MCP、PEFT/AdapterHub、Raycast、Obsidian、LiteLLM 的逐项功能**本次未获取到可引用的一手文档原文**，故不填入矩阵、不作断言；其中 PEFT 的使用由本仓 `train/qlora.py:173-182` 的 `LoraConfig/get_peft_model` 直接证实，AdapterHub 的多适配器热插拔与本项目 `decision/experts.py` 的路由思路相近但本次未核其文档。

### 差异化：真的独特，但窄

竞品里没有任何一家把「模型在哪些任务上低于随机」做成默认输出。`eval/decision_eval.py` 的 degenerate 检测 + `make_capability_charts.py` 的红条 + 发布说明里「本版适配器仍是修复前训练的」三件套，是 Marguerite 独有的、且直接对应 2025—2026 年「Agent 可信性」的核心焦虑。第二层差异化是 prefill-only 字母 logprob 决策（`decision/engine.py`）：一次请求一次决策、不解码整句，在 4GB 端上把「路由」从一次生成压成一次前向，这是 llama.cpp/Ollama 通用 API 之上少见的专用化。第三层是「训练—合并—GGUF—量化—注册—评测」全链在单张 4GB 卡上跑通并有实测记录（`docs/工程日志` §2.4、`docs/版本发布说明-V0.17-C.md`），这对个人开发者有真实吸引力。

但必须直说：这三层差异化的价值都**依赖模型分数可信**。当 `routing`=0.263、`nli_score`=0.087 时，「可复现地证明自己低于随机」是优点，也是产品没法卖的原因。差异化的兑现路径只有一条：V0.18 重训后同口径复评，若 `routing` 与 `nli_*` 回到随机线以上，这套评测体系立刻从「诚实自曝」变成「可信背书」；若仍低于随机，应果断把默认决策层改回「关键词路由 + 大模型兜底」，把自训模型定位为实验分支，而不是继续在 1.5B 上堆数据——`docs/工程日志` 根因⑤已经显示六域均衡数据只学会了 browser，继续加同类数据的边际收益接近零。

### 被竞品覆盖的能力：该抄的就抄，别重造

Ollama 已经把模型分发、Modelfile、本地 API、多模型热切换做成事实标准，Marguerite 不该自建模型服务（`runtime/llm.py` 直接打 Ollama 是对的选择）。Open WebUI 已经把「本地 Web 界面 + 鉴权 + 文档知识库 + 多后端」做透，且其快速开始强制 `WEBUI_SECRET_KEY`——本项目 webchat 应直接抄这个最小鉴权模型，而不是自创。LangGraph 的 checkpointer/store 把「短期线程状态 + 长期跨线程记忆 + time travel + 人工介入」分得很干净（`docs.langchain.com`），本项目 `agent/memory.py` 三层 + `episodic.jsonl` 与之同构但缺 time travel 与正式 checkpointer；不必引入 LangGraph 依赖，但应抄它的接口语义（带 thread_id 的 checkpoint、可回滚到上一 step），`agent/loop.py` 已有元步骤，补上持久化只是薄一层。Tauri 的 capabilities + CSP + 边界数据校验（`tauri.app/security`）是桌面端权限的标准答案，工作台侧若已用 Tauri，应把「哪些命令 WebView 可调、调之前是否要用户确认」写成显式 capabilities，而不是靠 Rust 侧自觉。

### 可获得的灵感

一，LangGraph 把「人工介入」做成图的一类节点而不是异常处理，意味着「确认」可以是工作流的一等状态（暂停—等待—恢复），正好对应本报告第六章的「状态与授权面板」；`decision/active.py` 的四阶段（direct→memory→acquire→after_acquire）插一个 `await_human` 阶段即可。二，Open WebUI 用环境变量强制密钥、缺密钥即重建容器会登出所有人——这种「不安全就不好用」的默认，比文档里写「建议加鉴权」有效得多；webchat 应默认生成一次性 token 并打印到终端，不给关闭选项（或仅开发模式可关）。三，Tauri 把权限写进配置文件而非代码，使权限可被审计、可被用户查看；本项目的工具注册表也应输出一份「本会话启用了哪些工具、各自权限级别」的清单给状态栏。四，竞品的 changelog 与 model card 通常带 license 与 eval 表，本项目 adapter 卡片是占位符，补上「基座、训练数据许可、评测分数、已知缺陷」四行即可对齐行业惯例。五，docs/research 的 `.badge` 语义色体系可直接复用为运行态置信度徽章，设计资产内部闭环。

### 启示：不要去打红海，去定义「可信度界面」这一层

本地聊天 UI 已经没有位置，本地模型运行时的「可信度界面」（confidence、provenance、permission、cost 四件套的实时可视化）仍是空白。Ollama 不管这层（它只管跑模型），Open WebUI 只做用量统计不管决策置信度，LangGraph 提供机制不提供界面，Tauri 提供权限框架不提供 Agent 语义。Marguerite 手上同时有决策概率（`decision/engine.py` 返回全候选分布）、有执行元步骤（`agent/loop.py`）、有评测证据（`eval/`+图表）、有桌面载体（工作台仓），是少数能把这四件套做成一个界面的团队。这比再加 100 个 RPC 或再训一版 1.5B 都更有战略价值。反过来说，如果接下来半年仍以「RPC 数量、守卫条数、记忆层数」为叙事主线，会在第一次外部安全审计或第一次模型分数被复现时失速。

## 八、对上一份 P0–P3 的升级与降级修订

修订原则：有本仓一手证据的项升级并细化；属工作台仓的项降级为「跨仓待核」但不关闭；原本推断现在被证伪的项明确写出。

表6：上一版整改项的状态变更

| 上一版编号 | 上一版内容 | 本轮处置 | 理由 |
|---|---|---|---|
| P0-1 | 回环 RPC 鉴权 | 升级，范围扩大 | webchat 8765 无鉴权且直驱 exec |
| P0-2 | 工具执行沙箱 | 升级 | code_run/code_python/sys_* 无隔离无确认 |
| P0-3 | 提示注入防御 | 升级，策略改为隔离优先 | 守卫只查输出不查工具返回 |
| P0-4 | 模型能力达标 | 升级为最高优先 | 低于随机且已发布产物带根因 |
| P0-5 | 记忆入库校验 | 升级，已发现既成污染 | profile fact 库含失败 trace |
| P0-6 | 供应链签名 | 维持并细化 | 仅 SHA256SUMS，无 SLSA/SBOM |
| P0-7 | 端口与监听面披露 | 降级为跨仓待核+本仓补文档 | 工作台 18790 未核；本仓 8765 已证实 |
| P0-8 | 凭证不落明文 | 降级为跨仓待核 | 台账在工作台仓；本仓 PAT 待撤销 |
| P0-9 | 主体与许可协议 | 升级 | adapter 卡片许可为占位符 |
| P1-* | 四端一致性、七语言台账等 | 全部维持跨仓待核 | 本仓无对应实现，不可关闭 |
| P2-* | 文档与可复现性 | 多项降级（已达标） | 评测/图表/文档已达行业上游 |
| P3 | 体验与视觉打磨 | 拆分：docs/research 降级、Web 控制台升级 | 报告页已优，产品界面未达 |

几个需要直说的修正。第一，上一版把「文档与可复现性」放在 P2 是低估了：本仓的评测台、图表脚本、五份中文文档已经达到多数开源 Agent 项目做不到的水准，这项应从「待办」改为「资产，只需补 CI 断言」。第二，上一版对「守卫/护栏」的期待是「有没有」，本轮看清是「有，但是正则」——问题从有无变成类型错配（用输出侧正则防输入侧注入），这比「没有」更难被外人发现，也更该写进 ADR。第三，上一版把记忆当「架构声明待核」，本轮证实架构真实存在且有测试，但**写入门的数据是错的**，整改从「实现」变成「修一个判断条件 + 清洗已有数据」，成本骤降、优先级骤升。第四，唯一被实质降级的是端口/凭证类 P0（属工作台仓），但降级不等于延期：它们需要的是跨仓举证，不是不做。

## 九、整改清单与验收口径

整改按「先堵可利用链、再修可信度、最后补治理」排序，每项给责任面与可机器验收的口径，避免写成「加强」「完善」。

表7：P0 整改项（发布阻断，建议 2 周内闭环）

| 编号 | 动作 | 责任面 | 验收口径 |
|---|---|---|---|
| F1 | webchat 加token鉴权+Origin/Host校验 | 工作台/Web | 跨源POST与无token请求均403，含自动化测试 |
| F2 | 工具四级权限(只读/写/执行/OS) | agent+tools | 默认仅只读；执行类无确认不落地，测试覆盖 |
| F3 | 高风险操作前台确认+审计日志 | 桌面/状态面板 | 每次code_run/sys_*有审批记录与不可改日志 |
| F4 | V0.18重训+同口径复评 | train/eval | routing与nli_*≥随机基线，红条清零或书面说明 |
| F5 | 默认决策层回退策略固化 | agent/router | 置信度<0.35自动降关键词并在UI明示 |
| F6 | profile写入门修+历史数据清洗 | personal | fact库无ok=False条目；提供清除命令 |
| F7 | 撤销已暴露PAT并轮换全部凭证 | 维护者 | 平台侧确认token已revoke，仓库无明文 |
| F8 | browser默认独立无凭据上下文 | tools/browser | 默认不带用户profile；需凭据时显式授权限域名 |

表8：P1–P2 整改项（发布后一个迭代内）

| 编号 | 动作 | 责任面 | 验收口径 |
|---|---|---|---|
| F9 | 模型概率质量纳入CI断言 | tests/eval | NLI类任务低于随机即CI失败 |
| F10 | 产物签名+SBOM+SLSA L1 provenance | 发布流水线 | 每个资产有签名与可验provenance |
| F11 | safetensors/tokenizer迁LFS | 仓库治理 | 仓库对象<50MB，克隆不再拉505MB |
| F12 | adapter卡片与许可证补全 | data/adapters | 每个卡片含基座/数据许可/分数/已知缺陷 |
| F13 | 工具返回内容做数据/指令分离 | prompts/loop | 红队语料注入测试不触发高风险工具 |
| F14 | Web控制台可中止+轨迹时间线+aria-live | webchat | 长任务可中止；读屏可感知；键盘可全程操作 |
| F15 | docs/research加skip link/focus/reduced-motion | docs/research | axe扫描无critical；图表有文本替代 |
| F16 | 图表预渲染SVG，移除运行时3.6MB JS | docs/research | 页面首屏资源<300KB |
| F17 | README拆分为三段式 | 文档 | 首页≤120行含安装与三步上手 |
| F18 | 逐项复核research HTML引文编号 | 文档 | 每条引文有DOI/arXiv/会议与年份或标未核验 |
| F19 | 端到端延迟分阶段p50/p95 | agent/loop+eval | 报告含prefill/decode/tool三段分位 |
| F20 | 跨仓举证：18790端口、16守卫、7层记忆、七语言台账 | 工作台仓 | 提供文件与行号，否则官网措辞收敛为可核范围 |

验收口径的设计原则值得说明：每一条都写成「能被一条命令或一个测试判定」的形式，因为本项目自己的问题恰恰是「承诺写在注释和文档里，没有测试守住」（`--resume` 曾存在但无入口、`with_auto_tier` 曾零调用点、`docs/本次工作记录.md:65,88-90`）。整改若仍以文档形式交付，三个月后会原样复发。特别强调 F9：这是唯一能防止「低于随机的模型带全绿测试发布」的结构性改动，优先级应高于任何新功能。

## 十、证据与出处总清单

本地证据全部来自 HEAD 5485e73dfdf101b912b28b36c1bf5ad5bc3466b6（提交信息「feat(model): 补齐 omnipilot16d 适配器（此前遗漏）、历史评测报告与调研材料」，2026年10月20日），清单见 `/data/workspace/ev/evidence_index.md` 与 `/data/workspace/ev/file_manifest.csv`（304 条，含字节数、行数、sha256 前缀、导出标记）。

### 一手文件锚点

[1] `README.md:14-18,96-119,253`（定位、逐任务分数、根因修复与「已发布产物仍是修复前」）
[2] `__init__.py:1-3`、`config.py:1-58`（OmniPilot 包名与默认模型/端口）
[3] `docs/评测报告-V0.17.md:38-54,66-78,93-107`（四模型逐任务、雷达读法、复现命令）
[4] `docs/工程日志-训练与根因.md:89-114,126-149,160-173`（五根因、影响面、物理边界）
[5] `docs/本次工作记录.md:3-8,88-114`（PAT 待撤销、跨仓接线、被否假设、未做清单）
[6] `docs/架构与思路.md:23-46,75-107`（字母 logprob 理由、低配取舍、上游消费契约）
[7] `docs/版本发布说明-V0.17-C.md:7-17,30-47,72-76`（资产清单、评测表、许可声明）
[8] `docs/reports/omnipilot-architecture-roadmap.md:52-55,89-116`（CLS 类比、记忆闸门、异构并行实测）
[9] `docs/reports/README.md:3-10`、`docs/eval/omnipilot17-eval-report.json`（历史不可比、类级统计）
[10] `docs/reports/omnipilot-kv-cache-report.json`（KV 量化三方权衡与 caveats）
[11] `agent/loop.py:143-254,719-790`、`agent/memory.py:3-6,73-85`、`agent/router.py`（门禁、三层记忆、置信度阈值）
[12] `decision/schema.py`、`decision/engine.py`、`decision/experts.py`、`decision/active.py`（三契约、prefill-only、专家门控、主动求知）
[13] `runtime/llm.py`、`tools/base.py`、`tools/code.py:35-104`、`tools/system.py:36-76`、`tools/browser.py:90-100`
[14] `knowledge/store.py`、`personal/profile.py`、`resource/scheduler.py`、`perception/ui_tree.py`
[15] `eval/decision_eval.py`、`eval/hallucination.py`、`tests/test_*.py`（六个文件）、`scripts/make_capability_charts.py:16-20,113-134`
[16] `webchat.py:205-274`、`cli.py`（内嵌控制台与子命令）
[17] `train/qlora.py:35-54,122-171,233-258`、`train/decision_data.py:1-20,57-92,195-330`
[18] `docs/research/chunked-parallel-inference.html:8-143`、`docs/research/personal-agent-and-feasibility.html:8-71`、`docs/research/assets/charts.js:1-25`、`docs/research/_shared/js/{mermaid.min.js,echarts.min.js}`、`docs/research/_shared/fonts/*`
[19] `data/adapters/*/README.md:25-60`、`adapter_config.json`、`train_stats.json`；`data/datasets/decision_eval/*.jsonl`、`data/demos/chat.jsonl`、`data/episodic.jsonl`、`data/personal_profile.json`；`.gitattributes:1-5`、`.gitignore:1-5`

### 外部证据（均已实际读取原文，除标注未核验者）

[20] The Attacker Moves Second: Stronger Adaptive Attacks Bypass Defenses Against LLM Jailbreaks and Prompt Injections，arXiv:2510.09023，2025年10月10日提交。原文：「we bypass 12 recent defenses … with attack success rate above 90% for most; importantly, the majority of defenses originally reported near-zero attack success rates.」https://arxiv.org/abs/2510.09023
[21] Web Content Accessibility Guidelines (WCAG) 2.2，W3C Recommendation，2024年12月12日。SC 1.4.3「contrast ratio of at least 4.5:1」；SC 2.2.2 Pause, Stop, Hide；SC 3.2.6 Consistent Help。https://www.w3.org/TR/WCAG22/
[22] SLSA v1.0 Build Levels（L1 provenance / L2 专用基础设施+数字签名 / L3 隔离与签名密钥保护）。https://slsa.dev/spec/v1.0/levels
[23] Tauri Security：WebView「only access to exposed system resources via the well-defined IPC layer…restricted by capabilities」。https://tauri.app/security/
[24] LangGraph Persistence（docs.langchain.com）：checkpointers 支持「human-in-the-loop workflows, time travel, and fault tolerance」；MemorySaver 重启即失，生产用持久 checkpointer。https://docs.langchain.com/oss/python/langgraph/persistence
[25] Open WebUI Quick Start（docs.openwebui.com）：`WEBUI_SECRET_KEY=your-secret-key`、`-p 3000:8080`、`--add-host=host.docker.internal:host-gateway`。https://docs.openwebui.com/getting-started/quick-start/
[26] Ollama API（docs.ollama.com/api）：本地 base URL `http://localhost:11434/api`，「Local requests do not [require an API key]」。https://docs.ollama.com/api
[27] MemGPT: Towards LLMs as Operating Systems，UC Berkeley，2023，arXiv:2310.08560（分层记忆与换页函数；本次经含论文原文摘录的二手页面核对，**arXiv 原页未直接读取**，标「部分核验」）。https://thepaper.cn/newsDetail_forward_24973913
[28] 光明网《隐私泄露、乱花钱……这三大隐患要警惕！"龙虾"卸载指南》，2026年3月12日。原句：「尽量缩减AI智能体的权限，特别是和财务、本地文件、运行命令或程序相关的权限。要执行这些任务时，一定要手工确认。」https://m.gmw.cn/2026-03/12/content_1304373601.htm
[29] 中新经纬《注意！大模型工具Ollama存安全风险》，2025年3月3日（转述国家网络与信息安全信息通报中心通报：默认 11434 端口无鉴权）。https://www.jwview.com/jingwei/03-03/617904.shtml
[30] QLoRA: Efficient Finetuning of Quantized LLMs，Dettmers et al.，University of Washington，NeurIPS 2023，arXiv:2305.14314（**DOI/arXiv 编号本次未直接读取原页核验，标「未核验」**；项目采用 nf4 + PEFT LoRA 的事实由 `train/qlora.py:139-182` 一手证实）。https://thepaper.cn/newsDetail_forward_23240481
[31] Local-first software: You own your data, in spite of the cloud，Kleppmann et al.，2019（INFORMS / CSCW 相关，**本次未获取到原始出版页，DOI 未核验**）。
[32] Judging LLM-as-a-Judge with MT-Bench and Chatbot Arena（Zheng et al.，NeurIPS 2023，arXiv:2306.05685）、AgentBench（ICLR 2024）、WebArena、Generative Agents（arXiv:2304.03442）、Lost in the Middle（arXiv:2307.03172）、Exploit Tool Invocation Prompt Injection（arXiv:2509.05755）、Nielsen Ten Usability Heuristics、PersonaVLM「CVPR2026」与 ScrapMem「arXiv 2605.03804」（项目 research HTML 引用）：**以上书目信息本次均未核验**，不作为结论依据，仅列为待补证据。

### 社区「邪修」证据的说明

Reddit r/LocalLLaMA、Hacker News、V2EX、知乎、即刻、微博、X、Bilibili、掘金、CSDN 关于「先转 GGUF 再量化」「`--no-system`」「`temperature 0`」「`keep_alive`」「小模型做路由」「字母 logit 决策」「多 LoRA 热插拔」的原始帖子标题、URL、日期与可引用原句：**未获取到该社区证据**（帖子页与 GitHub 仓库页在本次出口条件下不可达），因此不虚构任何帖子。可替代的一手材料是项目自己的实测记录，其质量实际高于论坛帖：`docs/工程日志-训练与根因.md:82-87` 记录「先转 GGUF 再量化，直接从 safetensors 量化会产出崩溃模型（Ollama 0.15.2 实测 `Assertion failed: found, llama-sampling.cpp:660`）」「`--no-system --temperature 0`，注入 SYSTEM 会让字母概率失真」；`docs/架构与思路.md:41-45` 记录「`num_predict=1` 会让 Ollama 丢掉 logprobs（qwen3 必现）」；`docs/reports/omnipilot-kv-cache-report.json` 记录 q4_0 字母崩溃。`keep_alive` 与多 LoRA 热插拔的社区经验**未获取到**，项目侧 `decision/experts.py` 的多专家路由仅在测试中可达，热插拔实机表现未核。补救动作见第十一章。

## 十一、未核事项与补救动作

未核不等于没问题，等于「现在不能说」。下面每一项都给了把「未核」变成「已证伪或已证实」的具体动作，而不是继续列悬念。

表9：未核事项与补救路径

| 未核事项 | 当前影响 | 补救动作 | 责任面 |
|---|---|---|---|
| 工作台仓 607 RPC/22 路由/16 守卫/0 端口 | 官网主声明无法背书 | 取得仓库只读权限，逐文件出映射表 | 维护者 |
| TUI/桌面/桌宠/托盘/文件树三视图 | 四端声明无法评价 | 提供截图与源码路径，做启发式走查 | 工作台组 |
| 七种语言用量台账与 400 亿 token 估算 | 计量声明无台账 | 导出真实台账与统计口径（估算方法） | 工作台组 |
| 自动更新通道与签名 | 供应链最大空白 | 提供更新器代码与签名验证流程 | 发布流水线 |
| 7 层记忆与特征哈希向量检索 | 与可核 3 层关键词不一致 | 跨仓举证或收敛官网措辞 | 文档+工作台 |
| MCP 股票研究的工具权限与数据源 | 金融合规风险未知 | 列 MCP server 清单、权限、数据许可 | 集成组 |
| Ollama 11434 与 8765 的防火墙暴露面 | R1 实机可利用性未复现 | 红队复现跨源 POST 与 DNS rebinding | 安全 |
| profile 删除记录是否被检索过滤 | 删除权是否成立 | 读 `knowledge/store.py` search 过滤分支并加测试 | knowledge |
| research HTML 引文编号 | 技术报告可被证伪 | 逐条查 DOI/arXiv/会议年份 | 文档 |
| 训练数据各数据集许可条款 | 商用许可链断裂 | 逐数据集核对并写入 adapter 卡片 | 法务+训练 |
| community 邪修原帖 | 缺社区共识佐证 | 在可联网环境重取原帖并存档 | 研究 |
| 端到端 p50/p95 延迟分解 | 85 秒卡点归因不明 | trace 加分阶段计时并出分位报告 | agent+eval |

最后一句内部诊断的话。这个项目不缺能力，缺的是**让能力可被外部验证的最小闭环**：鉴权、确认、审计、CI 断言、产物签名，五样东西加起来大概两周工作量，却决定了它是「一个诚实但只能自己玩的个人项目」还是「第一个把可信度做成界面的本地 Agent」。模型分数可以在 V0.18 再赌一次；这五样不能再赌。官网那些更大的数字，在跨仓举证完成之前，建议主动收敛到可核范围——短期看少了几行漂亮数字，长期看保住了整个叙事最贵的那部分：可信。

## 引用来源

[1] /data/workspace/ev/repo/README.md（HEAD 5485e73）
> 本仓库是 Marguerite 工作台的配套本地决策模型：不追求"什么都会聊"，而是追求

[2] /data/workspace/ev/repo/__init__.py、config.py（HEAD 5485e73）
> `__version__="0.1.0"`

[3] /data/workspace/ev/repo/docs/评测报告-V0.17.md
> 图上竖线＝该任务随机基线（1/候选数）；**红条＝低于随机**。

[4] /data/workspace/ev/repo/docs/工程日志-训练与根因.md
> **未验证**：修复只有重训 + 同口径评测才能确认收益。**已发布的 V0.17-C 仍是修复前的产物**。

[5] /data/workspace/ev/repo/docs/本次工作记录.md
> ⚠️ **待办（用户侧）**：那个明文暴露过的 GitHub PAT **必须撤销**（Settings → Developer settings → Tokens）。

[6] /data/workspace/ev/repo/docs/架构与思路.md
> **不做虚假承诺**：7B / 万亿参数 / 全模态 / 世界模型在本地训练物理上不可行。

[7] /data/workspace/ev/repo/docs/版本发布说明-V0.17-C.md
> 训练数据派生自 MASSIVE / CLINC150 / GoEmotions / MNLI / VitaminC 等公开数据集，**分发或商用前请自行核对其各自的原始许可**。

[8] /data/workspace/ev/repo/docs/reports/omnipilot-architecture-roadmap.md
> 外部记忆若不校验，就会变成**幻觉放大器**——把模型自己的猜测存下来、下次当真读回来，越用越错且无法察觉。

[9] /data/workspace/ev/repo/docs/reports/README.md 与 docs/eval/omnipilot17-eval-report.json
> 任何跨版本比较，都必须用同一批 `data/datasets/decision_eval/*.jsonl` 重跑全部模型

[10] /data/workspace/ev/repo/docs/reports/omnipilot-kv-cache-report.json
> q4_0 的字母输出崩溃在本机（Ollama 0.15.2 / RTX 3050 Ti）稳定复现，但不代表所有推理实现；换运行时需重测

[11] /data/workspace/ev/repo/agent/loop.py、agent/memory.py、agent/router.py
> `_DECISION_MIN_CONF=0.35`

[12] /data/workspace/ev/repo/decision/schema.py、engine.py、experts.py、active.py
> `GATE_MIN_CONF=0.35`

[13] /data/workspace/ev/repo/tools/code.py、tools/system.py、tools/browser.py、runtime/llm.py
> `code_run` 走 `powershell -NoProfile -Command`；browser 带 `--no-sandbox`、`--disable-features=IsolateOrigins,site-per-process`

[14] /data/workspace/ev/repo/knowledge/store.py、personal/profile.py、resource/scheduler.py
> `DECISION_KV_TYPE="f16"`

[15] /data/workspace/ev/repo/eval/decision_eval.py、scripts/make_capability_charts.py、tests/
> 红条阈值 `<chance-0.02`，脚注列低于随机任务

[16] /data/workspace/ev/repo/webchat.py、cli.py
> `ThreadingHTTPServer` 绑 127.0.0.1:8765

[17] /data/workspace/ev/repo/train/qlora.py、train/decision_data.py
> 此前用 `add_generation_prompt=False`，前缀止于用户轮的 `<|im_end|>`，于是标签区间是 `'<|im_start|>assistant\nA<|im_end|>\n'`

[18] /data/workspace/ev/repo/docs/research/chunked-parallel-inference.html、personal-agent-and-feasibility.html、assets/charts.js
> `if (!el || typeof echarts === 'undefined') return null;`

[19] /data/workspace/ev/repo/data/adapters/*/README.md、adapter_config.json、train_stats.json、data/personal_profile.json、.gitattributes
> **License:** [More Information Needed]

[20] https://arxiv.org/abs/2510.09023
> we bypass 12 recent defenses (based on a diverse set of techniques) with attack success rate above 90% for most

[21] https://www.w3.org/TR/WCAG22/
> there is a mechanism for the user to pause, stop, or hide it unless the movement, blinking, or scrolling is part of an activity where it is essential;

[22] https://slsa.dev/spec/v1.0/levels
> Build L2: Build platform runs on dedicated infrastructure, not an individual's workstation, and the provenance is tied to that infrastructure through a digital signature

[23] https://tauri.app/security/
> Any code executed in the WebView has only access to exposed system resources via the well-defined IPC layer.

[24] https://docs.langchain.com/oss/python/langgraph/persistence
> Checkpointers persist a thread's graph state as checkpoints. Use them for short-term, thread-scoped memory, including conversation continuity, human-in-the-loop workflows, time travel, and fault tolerance.

[25] https://docs.openwebui.com/getting-started/quick-start/
> Without a fixed key, every recreated container logs everyone out. Generate one with `openssl rand -hex 32`.

[26] https://docs.ollama.com/api
> Local requests do not.

[27] https://thepaper.cn/newsDetail_forward_24973913
> MemGPT 将上下文窗口视为受限内存资源，并为 LLM 设计类似于传统操作系统中分层内存(Patterson et al., 1988)的层次结构。

[28] https://m.gmw.cn/2026-03/12/content_1304373601.htm
> 尽量缩减AI智能体的权限,特别是和财务、本地文件、运行命令或程序相关的权限。要执行这些任务时,一定要手工确认。

[29] https://www.jwview.com/jingwei/03-03/617904.shtml
> 会在本地启动一个Web服务,并默认开放11434端口且无任何鉴权机制

[30] https://thepaper.cn/newsDetail_forward_23240481
> QLoRA 使用一种新的高精度技术将预训练模型量化为 4 位,然后添加一小组可学习的低秩适配器权重

[31] Local-first software: You own your data, in spite of the cloud（Kleppmann et al., 2019）——原始出版页与 DOI 未获取到，未核验，未作为结论依据。

[32] Judging LLM-as-a-Judge with MT-Bench and Chatbot Arena、AgentBench、WebArena、Generative Agents、Lost in the Middle、arXiv:2509.05755、Nielsen Ten Usability Heuristics、PersonaVLM、ScrapMem——书目信息未核验，未作为结论依据。
