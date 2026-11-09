# Marguerite Harness 机制设计、配对验收与优先级

> 日期：2026-11-07  
> 配套矩阵：`docs/research/2026-11-07-harness-capability-matrix.md`  
> 目标：让同一模型在同一任务上的**有效产出更高**，不是宣称提高模型内生推理或知识上限。  
> 本文中的文件路径是后续实施接缝；本轮没有修改 Rust 生产代码，没有修改 `core/src/plan/`、`core/src/guard/`、`core/src/gateway/methods.rs`、`core/src/gateway/chat.rs`，没有 commit。

## 1. 工具面机制

| 差距 | 具体机制与改动层 | 预期收益 | 验证方式 |
|---|---|---|---|
| 描述质量不可证 | 在 `core/src/tools/` 增加工具契约 lint：名称动词化、描述包含“何时用 / 何时不用”、必填参数含义、错误示例；在 `bench/` 建工具选择 bad-case 集。不要给所有工具机械堆 few-shot。 | 降低选错工具与误用参数，同时避免描述膨胀。 | 同一模型离线工具选择题；对照描述改动前后的选择准确率、schema token 数；lint 反例必须失败。 |
| 执行前 Schema 校验缺口 | 在 `ToolCycle` 执行入口前增加统一 `validate_tool_arguments(tool_name, schema, args)`；错误返回 `ARGUMENT_SCHEMA_INVALID + JSON Pointer + expected + actual`，不进入副作用层。各 provider 的 strict 能力由 `model/llm.rs` capability 适配，不能假设所有端点支持完整 JSON Schema。 | 把“合法 JSON 但错误参数”变成模型可修复的结构化反馈，避免无效副作用。 | 缺必填、错类型、额外字段、嵌套路径、provider 不支持 strict 的降级测试；断言无效调用零执行。 |
| 生产串行 | 在 `agent/runtime.rs` 与 `agent/stream_loop.rs` 接入现有并行执行器：只并行只读工具；相同写路径、写后读、审批、shell / 浏览器等有副作用调用进入屏障；结果按模型原 `tool_call_id` 顺序回灌。 | 降低独立读取 / 搜索的墙钟时间，不牺牲副作用顺序。 | 并发探针记录开始 / 结束时间；写冲突、审批、取消、部分失败、结果顺序测试；生产路径而非只测 `ToolCycle` 辅助函数。 |
| 错误回传不统一 | 在 `tools/reliability.rs` 定义统一 `ToolError {code, retryable, retry_after_ms, effect, details}`；`stream_loop.rs` 回灌精简结构，原文进 spool。 | 模型能区分“修参数 / 等一等 / 换路 / 问用户”，减少盲重试。 | 每类错误快照与回灌测试；错误中不泄露密钥；受控非零退出仍算执行失败，不算调用 schema 错误。 |
| 超时 / 重试默认未接 | 为每个工具登记 `Effect::{ReadOnly, IdempotentWrite, NonIdempotent}` 与超时；只读网络错误、429、5xx 可指数退避 + jitter，遵守 `Retry-After`；非幂等写超时先对账副作用。 | 减少临时故障导致的任务失败，避免重复写入。 | fake clock 测退避；429 / 500 / 连接 reset / 超时 / 未知副作用故障注入；断言最大次数与总 deadline。 |
| 幂等覆盖不全 | 以 `session + turn + tool_call_id + canonical_args_hash` 为执行键，可靠性账本记录 `planned / started / effect_committed / result_returned`；文件 patch、网络写、浏览器提交逐步接入。 | 断点续跑和重试不重复副作用。 | 在 started 后、effect 后、response 前分别杀进程；恢复后检查写集合与外部效果仅一次。 |
| 审批覆盖与重试交叉 | 审批 ID 绑定规范化调用指纹；只有指纹完全一致才能复用批准；重试生成新 attempt 但不绕过审批，超时取消保持终态。 | 防止参数变化后复用旧批准或重试绕过确认。 | 审批等待 / 拒绝 / 超时 / 改参 / 重试 / 恢复矩阵；所有危险工具走生产流式路径。 |
| 固定字符折叠 | 见 §3：语义折叠 + 结构化 envelope + 原文引用。 | 降低工具结果 token，同时保留后续行动所需信息。 | 折叠前后任务完成率、原文 hash、按需取回正确率、错误保留率。 |
| 工具发现破坏缓存 | `SessionToolFace` 固定初始面；已发现工具在同一会话只追加、不重排既有前缀；目录版本变化显式开启新 prefix generation。 | 减少整段 tools 前缀失配，且保留渐进披露。 | 序列化请求字节 diff；同会话无发现时 SHA 不变；发现时仅后缀增长；缓存字段联合验证。 |

### 1.1 可重试与必须换路的判定

| 类别 | 动作 |
|---|---|
| 连接 reset、明确未执行的请求超时、429、可恢复 5xx | 同一调用最多 3 次；初始退避 250ms，指数增长并加 jitter；遵守服务端 `Retry-After` 与任务总 deadline。 |
| 参数 JSON / Schema 错误 | **不盲重试同一参数**；把 JSON Pointer 错误回灌模型一次；再次失败则换更简单工具或请求用户补充。 |
| 文件不存在、路径错误 | 不重复同一读取；先 `list_dir` / 重新定位，再发起不同参数的新调用。 |
| 401 / 403 | 不自动重试；刷新或重配凭证，凭证内容不进错误和日志。 |
| 审批拒绝 / 策略禁止 | 不 retry、不换个工具绕过；停止或请求用户改变范围。 |
| 非幂等写超时 | 状态未知，先查副作用账本 / 目标状态；无法对账时交给人，不直接重放。 |
| 工具能力不存在 | 换已声明的替代工具，例如全文抓取失败后用搜索定位公开来源；不得捏造成功。 |
| 模型持续重复同一失败 | 两次相同指纹失败后进入降级：缩小步骤、换工具或问用户；不得无限工具循环。 |

## 2. 技能面机制

| 差距 | 具体机制与改动层 | 预期收益 | 验证方式 |
|---|---|---|---|
| L2 截断、无 L3 | `skills/loader.rs` 取消 4000 字符静默截断；`use_skill` 返回完整 SKILL.md 或明确预算拒绝。新增 `skill_read(skill_id, path, range)`，只允许清单内 `references/scripts/assets`，路径解析后必须仍在技能根内。 | 技能指令不丢，长参考资料按需读取而非一次塞入。 | 5000+ 字符 SKILL.md、嵌套 reference、`../` 与 symlink 逃逸、缺失文件测试；统计 L1/L2/L3 token。 |
| 组合 / 嵌套语义不足 | 在 `chain/executor.rs` 使用显式步骤输入 / 输出 schema；嵌套深度 ≤3、全局步骤 / token 共享预算、依赖图去重、循环检测。不要新增“技能中任意文本再调用技能”的隐式递归。 | 可复用组合且避免循环与预算爆炸。 | 钻石依赖、循环、深度超限、部分失败、共享预算测试。 |
| 失败兜底不分类 | 将加载失败分为 `NOT_FOUND / INVALID / DEPENDENCY_MISSING / SECURITY_REJECTED / BUDGET_EXCEEDED`；只有前两类可回退“无技能执行”，安全拒绝不得降级绕过。 | 失败可解释，避免静默无技能与安全绕过。 | 每类错误的 chain fallback 测试；安全拒绝必须终止该技能路径。 |
| 版本 / 依赖漂移 | SKILL.md 与 YAML 共用 frontmatter 解析器；依赖改为 semver range，生成 lock（精确版本 + hash）；registry 安装用 batch 拓扑 + 冲突失败 + 原子回滚。 | 可复现技能环境，避免两种格式行为不同。 | 同技能两格式等价测试；冲突、循环、缺失、回滚、hash 改变测试。 |
| 自定义校验不一致 | `security/skill_scan.rs` 同时覆盖 YAML 与 SKILL.md 及 references；启用前 lint frontmatter、路径、资源大小、脚本类型、危险指令。把 `invocation_policy` 接入真实 `use_skill` 决策。 | 降低恶意技能与“测试有策略、生产不调用”的风险。 | 两种格式同一恶意语料均被拒；生产入口反例，不只测纯函数。 |
| 加载后无效不可见 | 为 `use_skill` 记录 `skill_id / version / hash / loaded_tokens / references_read`；paired bench 增加“无技能 / 有技能”同模型 arm。 | 能识别技能带来的收益、无效果或负效果。 | 配对完成率与 token；不把工具调用次数当作技能遵循证据。 |

## 3. 工具结果折叠与结构化回灌

### 3.1 统一 envelope

在 `core/src/tools/tool_compress.rs` 与 `core/src/agent/middle_truncate.rs` 上层收敛为一种结构，避免不同工具各自截断：

```json
{
  "call_id": "tool-call-id",
  "tool": "shell_exec",
  "status": "succeeded",
  "summary": "pytest: 2 failed, 18 passed",
  "preview": "保留给模型的最小行动信息",
  "spool_ref": "内容寻址原文引用",
  "sha256": "原文摘要",
  "original_chars": 50000,
  "returned_chars": 1800,
  "folding": "log_error_clusters_v1",
  "next": "用 read_file 的范围参数读取失败上下文"
}
```

`spool_ref` 必须映射到真实可读原文；没有原文时 `spool_ref=null`，不能伪造“已保存”。

### 3.2 什么时候压、压到什么粒度

| 输入 | 触发 | 保留粒度 |
|---|---|---|
| JSON / JSONL | 超过本类剩余配额，或数组 / 长字符串导致预算超限 | 保留顶层类型、键集合、计数、错误字段、与当前查询相关记录；大数组给代表性样本 + 分页游标，不只截首尾。 |
| 测试 / shell 日志 | 超过配额或进入下一轮后已成为旧结果 | 退出码、失败测试名、首个根因错误簇、每个错误簇上下 3–5 行、通过 / 失败计数；重复堆栈聚类，不保留每条重复。 |
| `read_file` | 文件超出当前步骤所需范围 | 文件路径、语言、行数、符号大纲、当前目标符号 / 命中行 ±上下文、总行范围；模型可再读指定区间。 |
| grep / search | 命中数超配额 | 按文件聚类、保留高相关命中与路径 / 行号；给出剩余命中数与下一页，而不是任意截掉尾部文件。 |
| 浏览器 / 计算机使用 | 大 DOM / 截图描述 / 重复状态 | 当前 URL、可交互元素、状态变化、错误与目标相关文本；原始截图 / DOM 引用保留。 |
| 错误 / 审批 / pending | 无论大小都不做丢关键信息的中段截断 | 错误码、调用 ID、审批 ID、retryable、effect、必要参数与恢复动作完整保留。 |

**硬规则**：小于类别软配额不压；当前轮刚产生且尚未被模型消费的错误不压；待审批 / pending / 副作用对账信息不压；折叠不得改变工具终态。两轮以后且未被引用的成功结果优先再折叠为“摘要 + 引用”。

### 3.3 文件接缝与验收

- `tool_compress.rs`：按内容类型生成语义摘要；`middle_truncate.rs`：只做最后硬安全阀，不再承担首选语义。
- `stream_loop.rs:1604-1656`：将 envelope 回灌 `Message::Tool`，保留调用 ID 和状态；禁改文件若需接线，后续单独授权。
- 验证：构造 50k 日志、深层 JSON、重复堆栈、Unicode 与空输入；回读原文 SHA；让模型回答“哪个测试先失败、下一步读哪里”，比较折叠前后准确率与 token。

## 4. 统一上下文预算

### 4.1 一本账

在 `model/prompt_contract.rs` 建立每次请求的 `ContextLedger`，`session.rs` 与工具结果折叠都消费同一账本。设模型窗口为 `W`：

```text
output_reserve = max(请求 max_tokens, 当前任务最小输出预留)
headroom      = max(1024 tokens, W 的 4%)
input_budget  = W - output_reserve - headroom
```

小窗口若 `input_budget <= 0`，应明确降低输出预留或拒绝请求，不能像当前固定 65536 headroom 那样直接使小窗口不可用。

首个可调的配额基线（是**配置初值，不是实测结论**）：

| 类别 | 占 input_budget | 超预算动作 |
|---|---:|---|
| 系统提示 / 安全 / 稳定项目指令 | 12% | 先移除重复与非必要说明；安全与当前任务硬约束不砍。 |
| 工具 schema | 16% | 先移除未使用且可再发现的 schema；保留当前 pending 调用所需定义。 |
| 记忆 | 8% | 低相关、跨项目、重复、过期先砍；不为凑满配额注入。 |
| 历史会话 | 30% | 最老且未引用轮次先结构化摘要；保留最近 8 轮只是上限，不是不可压缩承诺。 |
| 工具结果 | 24% | 旧的、重复的成功结果先折叠；错误 / pending / 审批后砍。 |
| 当前用户输入 | 10% | 不砍；若单项已超预算，明确提示拆文件 / 分块而不是静默丢弃。 |

未使用配额可以借给当前工具结果与历史；所有借用仍记在同一 ledger。最终输出预留与 headroom 不被动态记忆挤占。

### 4.2 砍序

1. 可重新读取的旧工具输出与完全重复内容；
2. 低相关跨项目记忆、过期记忆、语义重复记忆；
3. 未被当前任务引用的旧历史，先摘要再淘汰；
4. 可再发现、当前未调用的工具 schema 与非必要技能 references；
5. 非必要项目说明与示例；
6. 仍超限则报告 `CONTEXT_BUDGET_EXCEEDED`，不得静默删除当前用户、系统安全约束、pending 副作用或输出预留。

验证：逐类别 token 合计必须等于请求估算；构造小窗口、大工具结果、大记忆、长历史分别测试砍序；压缩前后跑任务保持率与关键事实抽取，而不是只看“请求成功”。

## 5. 前缀稳定与真实缓存命中率

### 5.1 稳定段布局

在 `agent/tool_schema.rs`、`model/prompt_contract.rs` 和 provider 适配层统一：

1. 固定工具面与稳定系统 / 项目指令放稳定前缀；不得出现每轮时间戳、随机 request ID、动态命中计数。
2. 首轮工具按名称规范化；发现的新工具在同一会话只追加，不能把新工具插入既有排序中间。
3. 稳定记忆目录与动态记忆命中分开：前者可入前缀，后者放 cache breakpoint 之后。
4. 工具热插拔、模式切换、技能版本变化都生成显式 `prefix_generation`；不要悄悄改变稳定段。
5. Anthropic 显式断点、OpenAI `prompt_cache_key`、DeepSeek 自动缓存、Kimi / StepFun / Gemini 各自由 provider capability 适配；不支持时标 `UNSUPPORTED`，不能伪造命中。

### 5.2 测什么

主指标：`request_cache_coverage = cache_read_tokens / prompt_tokens`，按请求、会话、prefix generation 汇总；同时报告 `cache_creation_tokens`、总输入、漂移字节数、漂移原因和供应商原始字段覆盖率。

- `PrefixPin` / 本地 SHA 只证明“本地前缀没变”，**不是供应商命中**。
- 旧 `read/(read+creation)` 只作为辅助诊断，不能作为主命中率；分母不同会产生假 100%。
- 供应商没返回字段时记 `NOT_MEASURABLE`，不把 0 当未命中，也不把本地 cache 行当上游命中。
- 冷缓存与热缓存分 cohort；每轮保存请求序列化 SHA、真实 usage、TTFT。

验收复用 `scripts/bench/cache/bench_prefix_cache.py`，补 paired_ab 的 usage 对账：数据库 usage 合计与原始响应合计一致；人为改一个稳定字节必须看到新 generation，不能仍声称命中。

## 6. 记忆注入、冲突与遗忘

### 6.1 先修正确性，再谈更多层

- 在 `memory/behavior.rs` 增加 `recent_events_scoped(tenant, project, session, limit)`；生产调用点在 `gateway/chat.rs:2233-2246`，该文件本轮禁改，正式接线需后续授权。过渡实现可以先加 scoped API 与测试，不能用全局最近 3 条冒充会话记忆。
- `recall.rs` 为 Project 增加单键删除和 tombstone；所有召回先过 `tenant / project / session` scope，再算相关性。
- `long_term.rs` 从“逐条消息 ≥20 字”改成会话结束时的候选事实抽取；`chat.rs` 当前短期只取最后一条消息的位置需要后续授权接线为真实滚动摘要。
- 保持 `memory/layers.rs` 的 8 层唯一事实源；修正 README / architecture / memory / website 三层漂移，不新增“第 9 注入层”。

### 6.2 召回时机与配额

1. 当前用户输入确定后，并行召回；scope 过滤必须先于相似度排序。
2. 记忆总配额初始为 `input_budget` 的 8%，最多 6 条，每层最多 2 条，每条最多 256 token，跨项目最多 1 条；行为事件可打包为 1 条。
3. 排序分由语义相似、当前任务实体重合、时间衰减、用户显式反馈、已验证状态组成；冲突与过期在注入前处理。
4. 低于阈值就空注，未用配额返还工具结果 / 历史；严禁为“每层有 hits”而凑注入。
5. 精确 hash 去重 + 语义近重复合并；同一事实冲突优先当前项目、已验证、较新版本，旧版本标 `superseded` 而非同时注入。
6. TTL 到期进入复核而非立即消失；用户删除写 tombstone，所有层召回都尊重，避免另一层“复活”。

### 6.3 避免“注入了但没用”

- 记录 `candidate / scoped_out / deduped / injected / trimmed / referenced`；`hits` 只表示候选命中，不表示有效。
- 若回答显式引用记忆 ID，可记 `referenced`；没有引用不能反推没用。
- 权威有效性来自同模型反事实：同一任务分别“无该记忆 / 有该记忆”，比较答案与任务 verifier；长期线上用分层抽样而非凭感觉。
- 对“记忆导致错误”的 bad case 记录来源层、版本、scope、冲突与注入位置，支持一键遗忘和重放。

验证：跨会话行为隔离、项目 A 不可见项目 B、删除后不复活、冲突只注入一版、低相关零注入、配额超额砍序、8 层开关逐层 RPC + prompt 证据。

## 7. 可测验收：同一模型裸跑 vs Marguerite

### 7.1 已落地的实验资产

- `docs/design/harnessmm/04-bench/real-tasks/paired_ab.py`：双 arm 执行器与汇总器。
- `paired-task-set.json`：7 个任务，复用 `bench/tasks/` 的 prompt / fixture / budget 与 `bench/verify.py` 的确定性判定。
- `test_paired_ab.py`：离线反例与 SSE / 汇总 / 默认 NOT_RUN 测试。

**本轮真实模型对照状态：NOT_RUN。** 未发起真实模型对照请求，因此没有完成率、工具准确率、token 或 TTFT 效果数字；离线测试数字不能冒充模型效果。

### 7.2 两臂定义

| 项 | bare | Marguerite harness |
|---|---|---|
| 模型 / endpoint / temperature / max_tokens | 完全相同 | 完全相同 |
| 模型入口 | OpenAI-compatible streaming `/chat/completions` | 真实 gateway `chat.send → session.event.done` |
| 工具 | 最小 `read_file / write_file / replace_file / list_dir / shell_exec` 顺序循环 | 生产工具目录、审批、压缩、记忆、技能与上下文机制 |
| 工作区 | 每 task / repeat / arm 独立 fixture | 同一任务使用同一份 fixture 生成器的独立副本 |
| 记忆 | 不跨阶段保留 | 同一隔离 config / data，新 session 检查跨会话召回 |
| 判定 | 同一 `bench/verify.py`、同一预算 | 相同 |

裸臂的固定 24000 字符安全截断只是防止请求无界，不是 Marguerite 的语义折叠。两臂模型参数一致；不使用 Marguerite 自动路由换模型。

### 7.3 运行协议

默认只生成 NOT_RUN 计划：

```powershell
python docs/design/harnessmm/04-bench/real-tasks/paired_ab.py --run-id plan-only
```

真实运行必须显式 `--execute`，提供二进制和凭证环境变量。本地 Ollama 示例（不代表已运行）：

```powershell
python docs/design/harnessmm/04-bench/real-tasks/paired_ab.py --execute --endpoint http://127.0.0.1:11434/v1 --model qwen3:4b --marguerite-binary E:\cargo-target\debug\marguerite-core.exe --repeat 3 --run-id paired-local-001 --output-root E:\agent-work\harness-capability-ab
```

安全边界：真实模型可能执行写文件和测试命令，live 应在一次性 OS 沙箱 / 容器内跑；工作区隔离不等于系统级沙箱。凭证只从指定环境变量进入子进程，不写 config、models、manifest 或报告。

执行顺序按 `repeat + task_index` 做 AB / BA 交替，降低固定顺序与预热偏差。冷缓存与热缓存若需比较，另开 cohort，不混入主完成率。记录模型 digest（可获得时）、Marguerite binary SHA256、task-set SHA256、配置参数、原始事件、usage、verifier 与错误。

### 7.4 指标口径

- **完成率** = verifier 通过且无 runner 错误的 paired episode / 已执行 paired episode。未运行、不可判定、单臂缺失不进入分母。
- **工具调用准确率** = `(known tool + 参数对象合法)` 的调用数 / `(correct + wrong + missing required groups)`。工具自身非零退出 / 503 / 超时另记执行状态，**不自动算模型选错工具**。
- **Token** = 原始响应或 Marguerite `usage.db` 的 prompt / completion / total 合计；任一必要响应缺 usage，该 arm 汇总为 `NOT_MEASURABLE`，不写 0。
- **TTFT** = 每阶段提交用户输入到第一批模型输出（content / reasoning / tool call）的墙钟；harness 包含网关开销。没有可观察输出则该样本为空，报告样本数、median、nearest-rank p95。
- **配对差** = `harness - bare`，同时保留每 task / repeat 原始结果；不只报 aggregate 抵消掉单任务退化。

首轮建议先看逐任务原始表与配对差，不在小样本上宣称统计显著或“极致效能”。若 harness 完成率提高但总 token / TTFT 也提高，应同时报告收益与成本。

## 8. 收益 ÷ 成本 Top 5 最小改造

| 排名 | 最小改造与动点 | 为什么优先 | 验证 | 主要风险 |
|---:|---|---|---|---|
| 1 | **统一 Schema 校验 + 结构化错误 + 有界重试**：`tools/reliability.rs`、`ToolCycle`、`stream_loop.rs`；暂不做全工具幂等大迁移。 | 直接减少无效调用、盲重试和可恢复失败；复用已有底座，成本 M。 | 参数反例零副作用；429/5xx/超时故障注入；paired 工具准确率、恢复率与 token。 | 各工具 schema 不完整会误拒；provider strict 能力差异需降级而非强开。 |
| 2 | **统一 ContextLedger + 工具结果语义折叠**：`prompt_contract.rs`、`session.rs`、`tool_compress.rs`、`middle_truncate.rs`。 | 同时影响 token、长任务可持续性与上下文有效信息；成本 M。 | 分类预算对账、砍序反例、原文 SHA、paired 完成率 / token / 长上下文任务。 | 过度摘要丢根因；先只压旧成功结果，错误与 pending 不压。 |
| 3 | **记忆 scope + 注入配额 + 去重 / tombstone**：`memory/behavior.rs`、`recall.rs`、`long_term.rs`、`memory/inject*`；`chat.rs` 接线需后续授权。 | 先消除串会话与错误记忆，再提升召回收益；正确性收益高，成本 M。 | A/B 项目隔离、删除不复活、冲突单版本、低相关零注入、8 层逐层 prompt 证据。 | scope 键迁移可能漏旧数据；需只读迁移审计与回滚快照。 |
| 4 | **稳定工具前缀 + 真实 coverage 指标**：`tool_schema.rs`、`prompt_contract.rs`、`cache/mod.rs`、provider 适配。 | 改动相对小，直接减少重复预填充并消除假 100%；成本 S–M。 | 字节 SHA、prefix generation、供应商 usage、冷 / 热 cohort、TTFT 与 cache coverage。 | 为缓存保留过期工具 / 记忆； correctness 优先，目录变化必须换 generation。 |
| 5 | **技能完整 L2 + L3 + 同源 lint / 依赖**：`skills/loader.rs`、`security/skill_scan.rs`、`skills/tool_catalog.rs`、`chain/executor.rs`。 | 修复长技能静默截断与安全覆盖不一致，提升技能实际可用性；成本 M。 | 长 SKILL.md、reference 逃逸、恶意双格式、依赖冲突、技能 on/off paired。 | 全文加载增加 token；必须走预算与 L3，而不是简单取消所有限制。 |

**暂不进入前 5：生产并行执行。** 它有明确墙钟收益，但写冲突、审批、取消和副作用顺序的回归风险更高；应在统一 effect / 错误 / 幂等契约之后作为第 6 项接入。

## 9. 完成判据

只有 paired 实验显示同一模型的有效产出改善，且退化任务、token 与 TTFT 成本都被公开，才能说某项机制“有帮助”。即使所有指标改善，也只能结论为：

> 在该模型、该任务集、该参数与该预算下，Marguerite harness 的有效产出优于本次裸最小工具循环。

不能外推为“所有模型所有任务更强”，不能写成“突破模型上下文 / 推理 / 记忆内生极限”。
