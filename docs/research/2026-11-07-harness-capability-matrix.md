# Marguerite 四线 Harness 能力矩阵

> 日期：2026-11-07  
> 范围：工具面、技能面、记忆、上下文；对照 Kimi、Claude / Claude Code、OpenAI / Codex、Gemini、DeepSeek、阶跃星辰（StepFun / Step Code）。  
> 证据口径：Marguerite 以当前工作树源码为准；外部产品只采用本次获取到的官方文档，未获取到可验证资料的项目明确标注，不用营销话术或印象补齐。  
> 成本口径：**S** = 单模块及测试；**M** = 2–4 个模块及集成测试；**L** = 跨层协议、数据迁移或多运行时改造。成本不是工期。

## 0. 结论先行

**目前不能证明四条线整体“不比前沿模型自带 harness 差”。** 更准确的判断是：

- Marguerite 已有若干可用的长板：8 层记忆的唯一事实源与开关、工具审批、工具结果压缩与原文 spool、会话压缩、turn checkpoint / 续跑、真实 `cached_tokens` 类用量字段。
- 但“代码里存在”不等于“生产路径生效”：工具并行执行器存在，生产流式回路仍逐个执行；失败策略与超时策略默认关闭；`tiered` 默认关闭；上下文 M2 预算开关默认关闭。
- 主要短板是：**生产并行执行、统一入参 Schema 校验、技能 L3 按需读取与依赖约束、统一上下文预算、真实缓存命中测量、记忆相关性 / 冲突 / 遗忘 / 会话隔离**。
- 本文是静态能力与官方资料矩阵，**不是同模型对照实验结论**。在完成第三部分的配对实验前，不能声称 Marguerite 已让任何模型“达到极致效能”，更不能声称提高模型内生推理或知识上限。

可检验的目标应写成：**同一模型、同一任务、同一推理参数下，Marguerite harness 相比裸调用的任务完成率更高、工具调用更准确、单位有效产出 token 更低，且 TTFT / 总延时可接受。**

---

## 1. 工具面

| 具体项 | Marguerite 现状（生产可达性） | 前沿产品公开做法（官方资料） | 差距 | 补齐成本 |
|---|---|---|---|---|
| 工具描述质量 | `ToolDef` 只有 `name / description / parameters`（`core/src/model/llm.rs:297-306`）；有固定首轮工具面与发现器（`core/src/agent/tool_schema.rs`），但没有跨工具统一的描述质量评分、示例与负例契约。 | OpenAI 要求名称、描述和参数清晰，并支持 strict function calling [O1]；Claude 文档强调详细描述、输入 Schema 与工具选择 [C1]；Kimi 支持动态工具加载 [K3]。 | 有目录和渐进披露，缺“描述是否让模型选对”的离线质量门禁与 bad case 集。 | M |
| 参数 Schema 与执行前校验 | 能携带 JSON Schema；发现工具后补完整 schema。除 structured output 子集校验外，未找到所有工具执行前统一 JSON Schema 校验与可机器消费的错误回传。 | OpenAI strict 模式保证输出符合所支持 Schema 子集 [O1]；DeepSeek 支持 `strict` 工具调用 [D1]；Claude 使用 `input_schema` 定义并校验工具输入 [C1]。 | 不能把“模型给了合法 JSON”误当“参数符合工具契约”；错误也难被模型稳定修复。 | M |
| 并行调用 | `ToolCycle` 有并行实现（`core/src/agent/tool_cycle.rs:753-824`）；但生产 `runtime.rs:1384-1453` 与 `stream_loop.rs:1421-1442` 仍逐个 `execute_sequential`。 | OpenAI、Claude、Gemini、DeepSeek 均公开并行工具调用能力；DeepSeek Responses 当前为并行总开关而非逐调用控制 [O1][C1][G1][D2]。 | **模型一次返回多个调用 ≠ Marguerite 生产并行执行**；缺副作用分组、屏障与结果顺序保证。 | M |
| 错误回传 | `tools/reliability.rs` 有统一错误码与失败策略骨架；工具结果最终进入 `Message::Tool`（`stream_loop.rs:1604-1656`）。尚缺全工具一致的 `code / retryable / retry_after / details / failed_call_id` 回灌契约。 | Claude 公开 `tool_result` 的 `is_error` 回传方式 [C1]；OpenAI 以 function call output 回传工具结果 [O1]；Step Code release notes 公开提到失败重试 [S3]。 | 有基础设施，但错误分类和“给模型看的修复提示”未成为所有生产工具的硬契约。 | M |
| 超时与重试 | `TOOL_TIMEOUT_POLICY` 与 `FAILURE_POLICY` 存在，但默认关闭（`tools/reliability.rs:11-18,2023-2085`）。不同工具的超时、可重试性和降级未统一接入生产策略。 | Step Code release notes 提到工具失败重试 [S3]；其余厂商公开工具文档主要定义调用协议，**未获取到其完整 harness 重试策略的可验证资料**。 | 默认路径不能证明“失败可重试”；也没有按错误码区分重试、换工具、问用户、终止。 | M |
| 幂等与重复副作用 | 可靠性模块有幂等账本；聊天发送有 `clientRequestId` 重放保护。未证明所有写文件、shell、浏览器、网络写操作都使用同一幂等键和副作用账本。 | OpenAI Sessions / Responses 提供状态与续接机制 [O5][O6]；**本次未获取到各厂商对任意自定义工具统一幂等保证的资料**，不能推定其提供。 | 会话请求幂等较强，工具副作用幂等覆盖不全；重试可能重复执行危险写操作。 | L |
| 危险操作确认 | `ToolCycle` 有审批流程（`tool_cycle.rs:957-1008,1096-1310`），并按权限决策阻断 / 请求确认。 | Kimi Code 公开内置工具审批 [K5]；Claude 工具文档定义客户端执行与权限边界 [C1]。 | 机制已有；仍需证明流式生产路径的每一种危险工具都经过同一策略，且超时 / 取消 / 重试不会绕过审批。 | M |
| 工具结果折叠与结构化回灌 | `tool_compress.rs` 默认对超过 2000 字符的 JSON / 日志折叠；`middle_truncate.rs` 默认保留头 20k + 尾 4k 并 spool 原文；结果回灌 `Message::Tool`。 | Step Code 公开工具输出预览与全文路径 [S3]；Claude context editing 公开清理旧工具结果 [C5]；OpenAI compaction 公开压缩长对话状态 [O4]。 | 长板是原文可追；短板是阈值主要按字符，不按工具语义、后续任务相关性与上下文剩余预算联动。 | M |
| 工具发现与结果引用 | 首轮固定最多 20 个真实工具，发现单次最多 8 个，并按名称排序；发现会扩展顶层 `tools` 数组。 | Kimi 动态工具加载 [K3]、OpenAI tool search [O1]、Claude tool search / tool use 资料 [C1] 都把大工具目录按需暴露。 | 方向一致；但发现导致前缀变化，缺“工具面版本 + 缓存断点 + 调用准确率”联合测量。 | M |

## 2. 技能面

| 具体项 | Marguerite 现状 | 前沿产品公开做法 | 差距 | 补齐成本 |
|---|---|---|---|---|
| 发现与渐进披露 | L1 索引描述最多 320 字符；`use_skill` 正文最多 4000 字符（`skills/loader.rs:15-29,140-218`）；`tool_catalog.rs:208-313` 仅展示前 60 个技能、描述截为 96 字符。 | Claude Agent Skills 明确三级渐进披露：metadata → SKILL.md → 捆绑资源 [C2]；Kimi Code [K1]、Codex [O2]、Step Code [S4] 均公开技能机制。 | 已有 L1/L2，但 L2 有 4000 字符硬截断，**没有完整的 SKILL.md 与 references / scripts / assets L3 按需读取闭环**；大技能可能丢失指令。 | M |
| 组合与嵌套 | `engine.rs:305-340` 是顺序独立调用；生产 chain executor 可执行 Skill 步骤并 fallback（`chain/executor.rs:650-689,758-777`）。未见通用嵌套技能调用图、深度 / 循环限制与共享预算。 | Codex 与 Claude 公开技能可包含资源并由代理在任务中使用 [O2][C2]；**未获取到其通用“技能嵌套技能”的形式化语义资料**。 | 有链式执行，不等于可组合技能图；输入 / 输出契约、嵌套限制与跨步骤上下文未统一。 | M |
| 失败兜底 | chain executor 对 Skill 步骤有 fallback；`use_skill` 本身是返回渲染 prompt，不是另起模型调用。 | Claude / Codex 技能文档公开技能加载与资源组织，**未获取到统一技能失败降级策略的可验证细节**。 | 已有执行链 fallback，但技能正文截断、依赖缺失、脚本失败、模型不理解指令不会自动进入同一降级分类。 | M |
| 版本与依赖 | Skill 有 `version / dependencies`；YAML 能读依赖，SKILL.md frontmatter 的 dependencies 在 `loader.rs:204-217` 被 `Vec::new()` 忽略；version 未形成 semver 约束。registry 有依赖拓扑 / 回滚，engine init 使用逐个 `register` 而非原子 batch。 | Codex 公开技能目录与资源约定 [O2]，Claude 公开技能结构 [C2]；**本次未获取到它们完整依赖求解与版本兼容协议**。 | 元数据存在但两种格式语义不一致；缺版本约束、锁文件、原子安装与冲突报告。 | M |
| 自定义技能校验 | YAML 有 L2 恶意内容扫描（`loader.rs:981-1033`、`security/skill_scan.rs`）；未找到 SKILL.md 路径同源扫描。`invocation_policy` 四象限主要停留在纯函数 / 测试，未接生产。 | Claude 与 Codex 文档给出技能 authoring / 结构约束 [C2][O2]；Kimi 公开自定义技能约定 [K1]。 | 格式间安全覆盖不一致；缺统一 lint（frontmatter、路径逃逸、资源上限、依赖、危险指令）和生产启用前门禁。 | M |
| 技能效果观测 | 能看到 `list_skills / use_skill` 工具，但没有统一的“加载后是否被遵循、是否提高任务成功率”计量。 | 官方文档说明如何创建和加载技能；**未获取到可横向比较的技能收益测量协议**。 | 无法识别“加载了但没用”或技能反而干扰模型。 | S–M |

## 3. 记忆

| 具体项 | Marguerite 现状 | 前沿产品公开做法 | 差距 | 补齐成本 |
|---|---|---|---|---|
| 分层结构 | `memory/layers.rs:14-47` 是 **7 层记忆 + 1 层经验 = 8 层**唯一事实源；不是文档所写的三层，也不应把辅助写入 Hooks 凑成第 9 注入层。 | Claude Code 公开 memory 文件层级与 imports [C4]；OpenAI Agents 文档公开会话状态与记忆资源 [O5][O6]；Gemini CLI 公开 memory files [G3]。 | Marguerite 层数不落后，问题是每层质量、默认状态与观测是否成立，而不是继续加层。 | S（修正文档）；M–L（补质量） |
| 写入时机 | `persist_session → consolidate_runtime_memory` 真实写入长期 / 短期（`gateway/chat.rs:1591-1670,2850-2894`）；MemoryHooks 是辅助写入，不是独立注入层。 | Claude memory tool 由模型在上下文中读写持久文件 [C3]；OpenAI Agents 公开两阶段记忆与渐进摘要 [O5]。 | 有自动沉淀，但长期层逐条消息 ≥20 字写入，短期“摘要”只取最后一条消息（`chat.rs:1640-1648`），不是会话摘要。 | M |
| 召回时机与相关性 | cross_project / long+short / recall / experience / behavior / tiered 并行召回（`chat.rs:2080-2303`）；sensory 由 `session_history_messages:2420-2460` 提供。 | OpenAI Agents 公开 recall 与会话记忆流程 [O5][O6]；Claude memory tool 由模型主动查看 / 检索记忆 [C3]。 | 召回入口完整，但缺按当前任务的相关性阈值、token 配额、去重后排序与“注入后是否被使用”反馈。 | M |
| 冲突与去重 | 长期层逐条消息精确去重（`long_term.rs:505-530`）；tiered 有 `superseded` 冲突语义和容量淘汰，但默认关闭。 | OpenAI Agents 公开记忆合并 / 容量遗忘等机制 [O5]；Claude 文件记忆可由工具更新文件 [C3]。 | 精确去重不能解决语义重复、事实冲突与新旧版本；通用层缺统一冲突解决。 | M |
| 过期与遗忘 | short 主要按容量 2000 淘汰；experience 容量 1000，未验证内容也可能先被淘汰；tiered 有容量策略但默认关。 | OpenAI Agents 公开容量遗忘 [O5]；**未获取到 Step Code 长期记忆冲突 / 遗忘机制的可验证资料**。 | 缺 TTL、有效性复核、按项目单键遗忘、用户可审计删除与“遗忘后不再被其它层复活”。 | M |
| 跨会话与跨项目隔离 | long / short / experience 有 bot scope；recall 有 user / feedback / auto / project 类型，Project 不能按单键遗忘（`recall.rs:309-324`）。行为注入使用全局 `recent_events(3)`，未按当前会话过滤（`chat.rs:2233-2246`）。 | OpenAI Agents 公开 layout 隔离 [O5]；Claude Code memory 按项目 / 用户文件层级组织 [C4]。 | **行为层存在串会话风险**；scope 字段存在不等于所有召回键都包含 tenant / project / session。 | M |
| 注入可观测性 | WebUI 有 MemoryFloorsPopover / MemoryLayersPanel，RPC 暴露楼层开关与注入 hits / kept。 | Claude / OpenAI 有记忆文件或状态接口 [C3][O5]；**未获取到各产品统一的注入命中指标定义**。 | 已具备观测基础；hits 不是“对答案有贡献”，需补引用 / 采纳 / 反事实指标。 | S–M |

### 3.1 用户可见 8 层逐层有效性

| 楼层 | 当前实现 | 判定 |
|---|---|---|
| 1 感知 sensory | 当前会话历史进入 prompt；锁定开启。 | **真实注入路径存在**；受压缩策略影响。 |
| 2 短期 short_term | SQLite FTS 召回；persist 时写入。 | **真实路径存在，但“摘要”名不副实**：当前主要保存最后一条消息。 |
| 3 长期 long_term | 向量长时池召回；逐条消息写入并精确去重。 | **真实路径存在**；相关性、冲突、TTL 仍不足。 |
| 4 召回 recall | user / feedback / auto / project 四类召回。 | **真实路径存在**；项目遗忘粒度不足。 |
| 5 跨项目 cross_project | 从其它项目召回经验。 | **真实路径存在**；必须显式控制隔离与相关性，不能默认越多越好。 |
| 6 行为 behavior | 最近动作台账注入。 | **真实路径存在，但有隔离缺陷**：当前全局最近 3 条未按会话过滤。 |
| 7 分层稀疏 tiered | flyhash 近邻粗排 + 精排；沿用 `memory.tiered_enabled`。 | **实现存在、默认关闭**；关闭时不能计为本轮有效注入。 |
| 8 经验 experience | 踩坑 / 决策 / 模式台账召回。 | **真实路径存在**；容量淘汰和验证状态需要治理。 |

**文档漂移已定位**：`README.md:166`、`README.zh-Hans.md:148,301`、`docs/architecture.md:20,130-135,202`、`docs/development.md:37`、`docs/memory.md:3`、`website/docs.html:655` 仍写三层。正确收敛方向是文档对齐代码的 8 层，不是删层，也不是虚构第 9 层。

## 4. 上下文

| 具体项 | Marguerite 现状 | 前沿产品公开做法 | 差距 | 补齐成本 |
|---|---|---|---|---|
| 预算分配 | `prompt_contract.rs:457-565` 管稳定四段、动态切片与当前输入同池；M2 开关默认关（`:34-39`）。没有系统提示 / 全工具 schema / 记忆 / 历史 / 工具结果 / 输出预留的统一账。 | OpenAI / Claude 公开 compaction 与上下文管理 [O4][C5][C6]；Kimi Code 公开 sessions compact [K2]。 | 有局部仲裁和 evictions，但超预算时无法全局决定先砍谁，也难解释每类 token 花在哪里。 | M |
| 输出预留与小窗口 | `compaction_policy` 有输出预留与 headroom，但默认 headroom 65536 会使小窗口直接无法满足；未见按模型窗口、请求 max_tokens 与当前任务动态分配的统一入口。 | OpenAI / Claude 的压缩机制用于给后续生成释放空间 [O4][C6]；各供应商窗口与 max output 约束由其 API 文档分别定义。 | 大窗口策略不能直接套小窗口；需要可解释的输出预留、headroom 和超限拒绝 / 降级。 | S–M |
| 压缩与摘要 | `session.rs` 有 4 层压缩，80% 告警 / 85% 触发 / 92% 硬压，保留最近 8 轮并支持快照回滚；`compaction_policy` 有输出预留与 headroom。 | Claude 公开 compaction [C6]、context editing [C5]；OpenAI 公开 compaction [O4]；Kimi Code 公开 `/compact` 等会话压缩 [K2]。 | 机制不落后；缺任务状态结构化摘要、工具结果独立生命周期、压缩前后任务保持率评测。 | M |
| 长工具输出折叠 | JSON / 日志折叠 + 中段截断 + 原文 spool，且结果可回灌。 | Claude context editing 清理旧工具结果 [C5]；Step Code 输出预览 / 全文路径 [S3]。 | 方向一致；需从固定字符阈值升级为按语义、年龄、引用和预算的分级折叠。 | M |
| 前缀缓存命中测量 | `TokenUsage` 有 cache_read / creation / cache_reported（`llm.rs:273-295`），覆盖 DeepSeek / OpenAI / Anthropic 响应字段；`PrefixCacheTrackerStats.cache_coverage_pct` 是正确主指标（`cache/mod.rs:731-750`）。 | OpenAI 公开 prompt caching 与诊断 [O7]；Claude 显式 cache breakpoints [C7]；DeepSeek 自动缓存并返回真实字段 [D3]；Kimi [K4]、StepFun [S2]、Gemini [G2] 也有公开缓存机制。 | 有真实字段，但旧 `hit_rate = read/(read+creation)` 会假 100%；PrefixPin 只证明结构 SHA，不证明供应商命中。 | S–M |
| 跨轮前缀稳定性 | 工具面按会话冻结、按名排序；动态记忆 / 当前输入与稳定段有切分意识。 | Step Code release notes 提到稳定工具前缀 [S3]；各厂商缓存文档均要求前缀内容匹配（显式或隐式机制不同）[K4][C7][O7][D3][S2][G2]。 | 工具发现、热插拔、时间戳 / 随机 ID / 动态记忆插入点仍可能破坏前缀；缺字节级漂移归因与供应商缓存字段联合验收。 | M |
| 跨轮复用与续跑 | turn checkpoint 保存转录、pending、副作用和 fence CAS；stream_loop 可续跑。 | OpenAI Responses / Sessions 提供服务端或会话状态续接 [O5][O6]；Kimi Code 有 sessions [K2]。 | 本地可恢复性是长板；缺与压缩、缓存、工具副作用联合的故障注入对照。 | M |
| 请求级缓存控制 | 未统一映射 `prompt_cache_key`、显式 cache options、`context_management`、`compact_threshold`、`cache_write_tokens` 等供应商能力。 | OpenAI / Claude / Kimi 等提供各自缓存或压缩控制 [O7][C7][C5][K4]。 | 能读用量不等于能控制缓存；需要 provider capability 适配而非伪造统一字段。 | M–L |

---

## 5. 外部官方证据索引

> 链接是本次矩阵的外部事实来源。文档只证明对应公开机制存在；没有文档支持的重试、记忆冲突、内部调度等细节一律不外推。

| 编号 | 产品 / 主题 | 官方来源与本文采用的要点 |
|---|---|---|
| K1 | Kimi Code Skills | [Skills](https://moonshotai.github.io/kimi-cli/en/customization/skills)：自定义技能与加载约定。 |
| K2 | Kimi Code Sessions | [Sessions](https://moonshotai.github.io/kimi-code/en/guides/sessions)：会话与 compact。 |
| K3 | Kimi 动态工具 | [Dynamic Tool Loading](https://platform.kimi.ai/docs/guide/use-dynamic-tool-loading)：按需加载工具。 |
| K4 | Kimi Context Caching | [Context Caching](https://platform.kimi.ai/docs/guide/context-caching)：上下文缓存机制。 |
| K5 | Kimi Code 工具审批 | [Tools Reference](https://www.kimi.com/code/docs/en/kimi-code-cli/reference/tools.html)：内置工具及审批。 |
| K6 | Kimi AGENTS | [CLI Customization](https://www.kimi.com/en/help/kimi-code/cli-customization)：AGENTS 自定义上下文。 |
| C1 | Claude Tool Use | [Implement Tool Use](https://platform.claude.com/docs/en/agents-and-tools/tool-use/implement-tool-use)：工具定义、`input_schema`、`tool_result` 与错误。 |
| C2 | Claude Agent Skills | [Agent Skills Overview](https://platform.claude.com/docs/en/agents-and-tools/agent-skills/overview)：metadata / SKILL.md / 捆绑资源三级渐进披露。 |
| C3 | Claude Memory Tool | [Memory Tool](https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool)：通过工具读写持久记忆文件。 |
| C4 | Claude Code Memory | [Memory](https://code.claude.com/docs/en/memory)：用户 / 项目等 memory 文件与 imports。 |
| C5 | Claude Context Editing | [Context Editing](https://platform.claude.com/docs/en/build-with-claude/context-editing)：清理旧工具结果等上下文编辑。 |
| C6 | Claude Compaction | [Compaction](https://platform.claude.com/docs/en/build-with-claude/compaction)：长对话压缩。 |
| C7 | Claude Prompt Caching | [Prompt Caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)：显式缓存断点与命中字段。 |
| O1 | OpenAI Function Calling | [Function Calling](https://developers.openai.com/api/docs/guides/function-calling)：strict、并行工具、tool search、调用输出。 |
| O2 | Codex Skills | [Codex Skills](https://developers.openai.com/codex/skills)：技能结构与使用。 |
| O3 | Codex AGENTS | [AGENTS.md](https://developers.openai.com/codex/guides/agents-md)：指令文件及大小约定。 |
| O4 | OpenAI Compaction | [Compaction](https://developers.openai.com/api/docs/guides/compaction)：压缩对话状态。 |
| O5 | OpenAI Agents Memory | [Memory](https://openai.github.io/openai-agents-js/guides/sandbox-agents/memory/)：两阶段记忆、渐进摘要、容量遗忘、layout 隔离。 |
| O6 | OpenAI Agents Sessions | [Sessions](https://openai.github.io/openai-agents-python/sessions/)：会话历史与续接。 |
| O7 | OpenAI Prompt Caching | [Prompt Caching](https://developers.openai.com/api/docs/guides/prompt-caching)：缓存与诊断字段。 |
| D1 | DeepSeek Tool Calls | [Tool Calls](https://api-docs.deepseek.com/guides/tool_calls/)：工具调用与 strict。 |
| D2 | DeepSeek Responses | [Responses API](https://api-docs.deepseek.com/guides/responses_api/)：Responses 能力与并行工具总开关；本次未据此获得 `previous_response` / `conversation` / `context_management` 支持证据。 |
| D3 | DeepSeek KV Cache | [KV Cache](https://api-docs.deepseek.com/guides/kv_cache/)：自动缓存与真实缓存用量字段。 |
| S1 | StepFun Tool Call | [Tool Call](https://platform.stepfun.com/docs/zh/api-reference/tool-call)：工具调用协议。 |
| S2 | StepFun Prompt Cache | [Prompt Cache](https://platform.stepfun.com/docs/zh/guides/developer/prompt-cache)：256 token 粒度与 `cached_tokens`。 |
| S3 | Step Code Release Notes | [Release Notes](https://platform.stepfun.com/docs/zh/step-code/release-notes)：CLM、工具输出预览 / 全文路径、稳定工具前缀、失败重试。 |
| S4 | Step Code Skills | [Skills](https://platform.stepfun.ai/docs/en/step-code/customization/skills)：技能自定义。 |
| G1 | Gemini Function Calling | [Function Calling](https://ai.google.dev/gemini-api/docs/function-calling)：函数声明与并行调用。 |
| G2 | Gemini Caching | [Context Caching](https://ai.google.dev/gemini-api/docs/caching)：显式 / 隐式缓存机制。 |
| G3 | Gemini CLI Memory | [Memory Files](https://geminicli.com/docs/tools/memory/)：记忆文件。 |

### 明确未获取到可验证资料的项目

- DeepSeek 官方技能系统及长期记忆 harness 的发现、写入、冲突与遗忘细节。
- Step Code 长期记忆的冲突解决、TTL 与跨项目隔离细节。
- 各厂商对任意自定义工具的统一幂等保证与完整生产重试状态机。
- 各厂商技能“嵌套技能”的通用形式化语义与技能收益测量协议。
- “Kimi-K3.1-Pro Max”这一精确型号的官方 harness 技术报告；本文只引用可访问的 Kimi 官方产品 / 平台文档，不把型号名称当作能力证据。

这些空白表示**本次未获取到**，不表示对应产品一定没有该能力。
