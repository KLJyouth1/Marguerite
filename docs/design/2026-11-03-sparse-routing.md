# 稀疏能力路由与反坍缩（设计）

- 日期：2026-11-03
- 状态：只读测量 + 设计；本轮**不改产品代码**
- 范围：工具 schema、技能索引、MCP 工具描述；专家团队不在主前缀（仅 `team.run` 内部成员提示），不在本设计的注入面内
- 禁止触碰：`core/src/tools/media_edit.rs`、`core/src/persistence/session.rs`、`core/src/guard/gateway.rs`、`core/src/agent/stream_loop.rs`

## 0. 结论

1. **大头是工具 schema，不是技能**。按本轮基线完整栈约 **17,050 token**，其中 76 个 tool schema 约 **14,930 token（87.6%）**；60 条技能索引约 **1,895 token（11.1%）**；MCP 当前配置 0 个。
2. **实际调用极窄**：368 个真实会话、8,768 条消息里只有 **224 条工具调用**、**15 种工具**（14 种真实注册工具 + 1 个内部发现器）；`shell_exec` 占 **126 条（56%）**。`use_skill` **0 次**，258 个已安装技能的实际加载率 **0%**。
3. **当前代码已经是 top-k，不是全量**：`sparse_activation.rs` 与 `bootstrap_scoped` 已接线，`MARGUERITE_FEATURE_SPARSE_ACTIVATION` 默认开启（未设置环境变量时 `enabled()==true`）。但**单元测试路径**走 legacy 全量固定面（`cfg!(test)` 分支），生产二进制走 top-k。
4. **当前 top-k 有真实缺陷**：任务分类把“回归测试”判成 `data`，对 Rust 修复任务实际选出了 `office_automation/json_query/diff/...` 等无关工具。设计必须先修分类与相关性，再谈收敛。
5. **设计目标**：一个路由器、一个会话级决策，同时产出 `selected_tools` 与 `selected_skills`；只保留 8 个常驻核心工具 + 6 个 top-k 工具；同一会话/阶段冻结，只在开场、任务类型切换、失败重规划时重选。

> **2026-11-13 修订**：常驻核心改为 **11 个**（新增 `terminal`/`ssh_exec`/`computer_use` 三条对外执行主干——端点/SSH/桌面不该靠模型先「发现」才存在）；理由与预算测算见 `sparse_activation.rs` 的 `CORE_TOOL_NAMES` 注释。下文其余数字均为 2026-11-03 基线，未回填。

## 1. 注入面实测

### 1.1 统计口径

| 项 | 口径 |
|---|---|
| 会话/消息 | `~/.marguerite/sessions.db`：368 个会话、8,768 条消息，时间范围 **2026-08-11 07:05 — 2026-11-02 12:13（UTC）** |
| 工具调用 | `session_messages.role='tool'` 的真实落库行；按 `tool_name` 聚合，共 224 条、25 个会话含调用 |
| provider prompt | `~/.marguerite/usage.db` 的 `usage_events`（12,689 条 provider 回传记录） |
| token | 技能文本用 **DeepSeek 官方词表**（`%LOCALAPPDATA%\Marguerite\tokenizers\deepseek-v3.json`）精确分词；tool schema 用生产 `ToolDef` JSON 精确分词 |
| 工具目录 | 生产 `register_builtin_tools` 真实注册表：**76 个工具**；`mcp.servers=[]`，MCP 工具 **0** |
| 技能 | 真实技能目录扫描：**258 个**；提示截断上限 60 |

### 1.2 一次完整请求的注入面

| 组件 | 数量 | token | 说明 |
|---|---:|---:|---|
| 完整 tool schema（全目录） | 76 | **14,930**（本轮基线）/ 12,995（我方 06:51 精确分词复测） | 最大头；两种口径差约 15%，按 14,930 作保守上界 |
| 首轮可见 tool schema（legacy 固定面） | 17（声明 20，模式过滤后 17） | **4,029**（同一 tokenizer 探针） | `FIXED_FACE` 当前 20 个，探针环境实际可用 17 个 |
| 技能索引（提示内实际列） | 60 / 258 | **1,895** | 96 字摘要口径；全量 258 条索引 **8,751**，完整正文 **20,453** |
| MCP 描述 | 0 | **0** | `config.yaml` 的 `mcp.servers` 为空 |
| 能力自述 brief | 1 | **624** | 真实工具名 + 技能/MCP 计数 |
| 完整能力目录（含 A/B/D/E 规则） | 1 | **2,865** | 其中技能索引 1,895，其余 970 为内置面/工具分组/规则 |

> 两个口径必须分开：
> - **全目录口径**：17,050 token（76 schema 14,930 + 60 技能 1,895 + 其它约 225）占典型长会话 19,513 的 **87.4%**，占单轮解释请求 22,259 的 **76.6%**。这是“如果把全目录都塞进去”的上界。
> - **实际首轮固定面口径**：legacy 首轮只发 17 个 schema（4,029 token），加上 60 条技能（1,895）共 **5,924 token**，占 19,513 的 **30.4%**、22,259 的 **26.6%**。这才是当前真实请求里“能力说明”的占比。
> - 无论哪个口径，tool schema 都是最大单项；技能 1,895 是纯静态开销且 0 次 `use_skill`。

### 1.3 实际用过的工具（真实调用）

全量 224 条调用，30 天内仍是同样的 224 条（消息时间范围本身覆盖最近 30 天）：

| 工具 | 调用 | 成功 | 涉及会话 | 判定 |
|---|---:|---:|---:|---|
| `shell_exec` | 126 | 112 | 21 | 绝对主力 |
| `browser` | 34 | 28 | 3 | research 类集中 |
| `write_file` | 19 | 15 | 7 | 写文件 |
| `str_replace_editor` | 11 | 10 | 4 | 精确编辑 |
| `list_dir` | 9 | 8 | 6 | 目录感知 |
| `web_search` | 8 | 4 | 4 | 联网检索 |
| `computer_use` | 3 | 3 | 1 | 桌面操作 |
| `code_exec` | 3 | 3 | 1 | 代码执行 |
| `read_file` | 2 | 1 | 2 | 读文件 |
| `office_automation` | 2 | 2 | 1 | Office 生成 |
| `grep` | 2 | 1 | 1 | 搜索 |
| `_marguerite_discover_tools` | 2 | 2 | 2 | 内部发现器 |
| `web_fetch` | 1 | 1 | 1 | 抓网页 |
| `memory_search` | 1 | 0 | 1 | 记忆检索（失败） |
| `list_skills` | 1 | 0 | 1 | 技能列表（失败） |
| `use_skill` | **0** | 0 | 0 | **技能加载率为 0** |

- 真实注册工具口径：**14 / 76 = 18.4%** 被调用过；**62 个从未调用**。
- 技能口径：**0 / 258 = 0%** 被 `use_skill` 加载过。
- 会话口径：**25 / 368 = 6.8%** 的会话发生过工具调用；其余 343 个会话零工具调用。

### 1.4 按会话类型看（首条用户消息分类，真实数据）

| 类型 | 有工具调用的会话 | 调用数 | 用到的工具（调用数） |
|---|---:|---:|---|
| desktop | 8 | 30 | `shell_exec` 28、`str_replace_editor` 2 |
| code | 6 | 50 | `shell_exec` 36、`write_file` 9、`list_dir` 3、`list_skills` 1、`memory_search` 1 |
| research | 4 | 36 | `browser` 30、`web_search` 2、`shell_exec` 2、`list_dir` 2 |
| chat | 3 | 16 | `shell_exec` 6、`web_search` 2、`grep` 2、`read_file` 1、`web_fetch` 1、`str_replace_editor` 1、`write_file` 1、`list_dir` 1、`_marguerite_discover_tools` 1 |
| office | 2 | 54 | `shell_exec` 27、`write_file` 6、`web_search` 4、`browser` 4、`computer_use` 3、`code_exec` 3、`list_dir` 2、`office_automation` 2、`read_file` 1、`_marguerite_discover_tools` 1、`str_replace_editor` 1 |
| media | 1 | 25 | `shell_exec` 18、`str_replace_editor` 7 |
| writing | 1 | 13 | `shell_exec` 9、`write_file` 3、`list_dir` 1 |
| data | 8 | **0** | 无工具调用 |

关键事实：
- `shell_exec` 在 7 个有调用的类型里全部出现，是唯一跨类型主力；
- `browser` 34 次里 30 次集中在 research（4 个会话），是**阶段型工具**，不该常驻；
- `office_automation` 只有 2 次、`computer_use` 3 次，且 desktop 类实际靠 `shell_exec`，说明“桌面/Office 全家桶常驻”没有数据支撑；
- data 类 8 个会话零工具调用，说明“数据类=必须给一堆数据分析工具”是伪需求。

## 2. 现状判定：全量还是已有 top-k？

**生产路径：已有 top-k。测试路径：仍是全量固定面。**

| 位置 | 真实行为 |
|---|---|
| `core/src/agent/tool_schema.rs:39` | `MAX_INITIAL_TOOLS = 20`；声明上限 20 |
| `core/src/agent/tool_schema.rs:46` | `FIXED_FACE` 当前 20 个固定高频工具 |
| `core/src/agent/tool_schema.rs:99` | `bootstrap()` = legacy 固定面全量（按模式过滤），仍保留给关开关/测试/兼容调用 |
| `core/src/agent/tool_schema.rs:131` | `bootstrap_scoped()` = 核心 + `TOP_K_TOOLS` 路由；调用 `CapabilityRouter::route`（`:163`） |
| `core/src/agent/tool_schema.rs:191` | `extend_scoped()` = 阶段边界只增不减扩展 |
| `core/src/agent/runtime.rs:537` | `session_tool_face()` 会话槽位：首次 turn 建面，同会话复用 |
| `core/src/agent/runtime.rs:569` | 生产分支调用 `SessionToolFace::bootstrap_scoped(...)`；**但 `cfg!(test)` 分支走 `bootstrap()` legacy 全量** |
| `core/src/agent/runtime.rs:586` | 复用分支调用 `extend_scoped()`；同一阶段路由冻结 → 不新增 |
| `core/src/agent/sparse_activation.rs:62/64` | `TOP_K_SKILLS=10`、`TOP_K_TOOLS=6` |
| `core/src/agent/sparse_activation.rs:96` | `CORE_TOOL_NAMES` 当前 12 个 |
| `core/src/agent/sparse_activation.rs:136` | `enabled()` 默认 `true`，仅 `0/false/off/no` 才关闭 |
| `core/src/agent/tool_catalog.rs:360` | `catalog_text_scoped()` 技能索引走 top-k；关闭时回退 legacy 全量 |
| `core/src/agent/runtime.rs:253` | 生产 `compose_guide()` 调用 scoped 技能目录 |
| `gateway/methods.rs:2392/2393` + `protocol.rs:136/137` | `capability.router.report` / `usage` 已接线 |

**结论**：不是“只有结构体没启用”。生产二进制默认走 `bootstrap_scoped` + `catalog_text_scoped`，是 top-k；但有两个必须说明的口径：

1. 单元测试里 `cfg!(test)` 走 legacy 全量，所以测试看到的首轮面可能是 17/20 个固定工具，不能拿测试结果推断生产；
2. 当前 top-k 的选择质量不合格：探针任务“帮我修复这个 Rust 项目的编译错误，并补上回归测试”被 `TaskClass::classify` 判成 `data`（因为命中“回归”关键词），实际选出 `count_lines/diff/json_query/office_automation/read_env/structured_output`，而 `git/codebase_search/find_files` 未入选。这说明**已接线 ≠ 已正确**，设计必须先修分类/相关性，再扩大使用。

另外，`bootstrap_scoped` 的文档注释写“预算守卫也不会剔除核心工具”，但 `fit_budget()`（`tool_schema.rs:351`）实际仍可能为硬预算剔除任意工具；设计口径应为“核心不受 top-k 挤占，但受硬预算安全阀约束”。

## 3. 设计

### 3.1 一个路由器、一个决策（不增加路由数量）

现状是两个消费点各自用 `session` 与 `session#tools` 两个键调 `route()`，等于两次决策。设计收敛为：

```text
每个会话/阶段：
  route(session, task_text, candidates{skills+tools}) -> RouteDecision
    selected_skills: Vec<CapabilityId>
    selected_tools:  Vec<CapabilityId>
    always_on:       Vec<CapabilityId>   (含安全/审批/可靠性/身份约束引用)
    excluded:        Vec<{id, reason, score}>
```

- 技能与工具共用同一次候选打分，不再各自重算；
- 只保留一个 `CapabilityRouter`（已有 `agent/sparse_activation.rs`），不新增路由模块/路由层；
- 决策冻结键：`session + phase + candidate_fingerprint + top_k`；同一阶段内 `served_count++`，不重算。

### 3.2 阶段边界（不是每轮）

允许重选的三处：

1. **开场**（会话首次路由）；
2. **任务类型切换**（粗粒度类别变化）；
3. **失败后重规划**（熔断/显式 `request_replan`，只标记一次）。

同阶段内：
- 工具面**只增不减**（`extend_scoped`），不撤回已暴露工具；
- 技能索引按名称排序渲染，不因探索分改变顺序；
- 每轮只更新 `served_count/last_served_frozen`，不改变 `revision`。

这样同一会话的前缀在工具回路内逐字节稳定；只有真正换任务/重规划才付一次前缀失效成本。代价是跨会话的公共前缀复用会变差（不同会话 top-k 不同），这是用“会话内稳定”换“跨会话共享”的明确取舍。

### 3.3 常驻核心（按真实调用 + 失败代价）

| 工具 | 真实调用/会话 | 失败代价 | 结论 |
|---|---:|---|---|
| `shell_exec` | 126 / 21 | 无替代的执行入口 | **核心** |
| `read_file` | 2 / 2 | 无安全替代的读取入口 | **核心** |
| `write_file` | 19 / 7 | 无替代的落盘入口 | **核心** |
| `str_replace_editor` | 11 / 4 | 精确编辑主路径 | **核心** |
| `list_dir` | 9 / 6 | 目录感知入口 | **核心** |
| `list_skills` | 1 / 1（失败） | 258 技能的唯一枚举入口；缺失=能力不可达 | **核心** |
| `search_skills` | 0 / 0 | 技能多到记不住时的唯一检索入口 | **核心** |
| `use_skill` | 0 / 0 | 技能正文唯一加载入口；缺失=技能全死 | **核心** |

核心 = **8 个**（比当前 12 个收敛 4 个）。

移出核心、进 top-k / 发现器：

| 工具 | 依据 |
|---|---|
| `apply_patch` | 0 次真实调用；`str_replace_editor` 已覆盖编辑主路径；补丁工作流按 code 阶段 top-k |
| `grep` | 2 次；`shell_exec` 可替代 |
| `code_exec` | 3 次；`shell_exec` 可替代 |
| `reuse_search` | 新增/0 次数据；不能凭“名字重要”常驻 |
| `browser` | 34 次但 30 次集中在 4 个 research 会话 → research/office 阶段 top-k |
| `web_search`/`web_fetch` | 8/1 次 → research 阶段 top-k |
| `computer_use`/desktop 三件套 | 3 次/1 会话 → desktop 阶段 top-k |
| `office_automation` | 2 次/1 会话 → office 阶段 top-k |
| `memory_search`/`kb_search` | 1/0 次 → 记忆/知识阶段 top-k |
| 其余零调用工具 | 默认发现器，不常驻 |

核心之外的 top-k 保留 **6** 个，不增加数量；首轮可见 = 8 核心 + 6 top-k + 1 发现器 = **15**（探针实测正是 15 个 / 1,706 token，巧合但可作为量级核对）。

### 3.4 反坍缩打分（只影响“选谁”）

现有公式（`sparse_activation.rs` 内）：

```text
score = 3.0 * relevance
      + 0.5 * (1 - e^(-calls/10))
      + 0.8 * hit_rate
      + 0.6 * sqrt(ln(total_selections + 2) / (selections + 1))
```

- `relevance`：任务文本与候选名称/描述/标签的 token 覆盖率 + 名称命中 + 任务类别弱加成；低于 `MIN_RELEVANCE=0.12` 的候选**没有资格**被 top-k 选中，探索分不能把完全无关的工具塞进来。
- `usage`：真实调用次数，`calls` 越多分越高（上限 1）。
- `hit_rate`：`successes/calls`；零调用用 0.5 中性先验，不奖励也不惩罚。
- `exploration`：UCB；`selections` 越少探索分越高。只在选择阶段生效；**不进入提示文本、不改变被选中项的顺序/权重**。
- 记录：每个能力持久化 `calls/successes/selections/last_used_ms/last_selected_ms/day_calls/day_successes`；30 天窗口按 UTC 日桶汇总。
- 报告：`capability.router.usage` 返回每个能力的 `calls30d/successes30d/hitRate30d/selectionsTotal` 与 `zeroCall30d` 清单；历史工具调用优先读真实 `sessions.db`，取不到才退回路由账本，并显式标注来源。

### 3.5 可解释

`RouteDecision` 已包含：

- `selected[]`：`id/kind/score/relevance/usage/hit_rate/exploration/reason`；
- `excluded[]`：`id/kind/score/relevance/reason`（`low_relevance` / `top_k_cut`）；
- `candidate_count/selected_tokens/available_tokens/omitted_tokens`；
- `phase/revision/frozen/decided_at_ms`；
- `servedCount/lastServedFrozen`（按会话查询时能回答“这一轮是复用还是重算”）。

查询面：`capability.router.report`（按 session）与 `capability.router.usage`（30 天分布/零调用）已在 `gateway/methods.rs:2392` 接线。

### 3.6 前缀稳定 hash 口径

- 集合：当前会话冻结决策的**可见工具名**（含 `_marguerite_discover_tools`），按字典序排序，换行拼接，SHA-256。
- 探针真实冻结集合（15 个）：
  `_marguerite_discover_tools, apply_patch, code_exec, count_lines, diff, grep, json_query, list_dir, office_automation, read_env, read_file, shell_exec, str_replace_editor, structured_output, write_file`
- hash：`8b13768b0cfb101a1c0356d74b84650b9493886f433956efa3106f2246122c6d`
- 同一决策的下一轮 `frozen=true`，工具集不重算，hash 与上一轮相同；测试 `same_session_three_rounds_keep_the_same_selection`（`sparse_activation.rs:1401`）断言 3 轮 `selected` 逐项一致、`servedCount=3`、`lastServedFrozen=true`。
- 注意：这个 hash 来自**当前**选择质量（含误选 data/office 工具），设计修正分类后 hash 会变；但“同一阶段 hash 前后相同”的契约不变。

### 3.7 改前 / 改后

| 指标 | 改前（legacy 固定面 / 全目录） | 改后（当前 scoped 探针） | 设计目标 |
|---|---:|---:|---:|
| 首轮可见工具 | 17（声明 20） | **15** | **15**（8 核心 + 6 top-k + 1 发现器） |
| 首轮 tool schema token | **4,029** | **1,706** | 量级持平/略降（核心 8 个） |
| 全目录工具 | 76 | 76（按需发现） | 76（按需发现） |
| 技能索引 | 60 条 / **1,895** | **11 条 / 445** | 10 top-k + 核心技能 |
| 技能 + 工具 schema 合计 | **5,924** | **2,151** | ≤2,151 |
| 相对典型 19,513 token 会话 | 30.4% | **11.0%** | ≤11% |
| 相对 22,259 token 单轮 | 26.6% | **9.7%** | ≤9.7% |

改后合计下降 **3,773 token/轮（−63.7%）**。这是探针口径；生产全 registry 补上技能工具后需重新量一次（本轮未做）。

## 4. 本轮没做

- **没有改产品代码**；只新增本设计文档。
- 没有修当前 top-k 的两个真实缺陷：任务分类把“回归”判成 data、核心清单仍保留 4 个低调用工具（`apply_patch/grep/code_exec/reuse_search`）。
- 没有把 `session` 与 `session#tools` 两个决策合并成单决策；这是下一步实现项。
- 没有跑生产全 registry（含 skill 工具/MCP）的改后 token 复测；探针只用了 `register_builtin_tools` 的 76 工具。
- 没有跑新的运行期两轮 hash（编译被其它线占用：`media_edit.rs` 等）；hash 来自冻结决策集合 + 既有单测证据。
- 没有跑 `scripts/verify.sh` 全门禁；本轮不争编译。
- 没有触碰 `media_edit.rs`、`persistence/session.rs`、`guard/gateway.rs`、`stream_loop.rs`。

## 5. 下一步（实现顺序）

1. 先修 `TaskClass::classify` 的“回归→data”误判，并给 code/research/office/desktop 建立可解释规则；
2. 把核心清单从 12 收敛到 8（按上表），`apply_patch/grep/code_exec/reuse_search` 进 top-k；
3. 合并 skills/tools 两个 route 键为一次 `RouteDecision`，保持 `served_count/revision/frozen` 语义；
4. 生产全 registry 复测 8+6+1 的真实 token 与两轮 hash；
5. 修 `bootstrap_scoped` 文档中“预算守卫不剔除核心”的错误表述（硬预算安全阀优先）；
6. 跑单测 + clippy + RPC 契约 + 设置读取点门禁。
