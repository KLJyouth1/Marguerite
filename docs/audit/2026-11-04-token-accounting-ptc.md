# Marguerite 自己的 token 账与 PTC 取舍（2026-11-04）

## 结论先行

1. **先不抄 PTC 的倍率，先去掉已坐实的重复序列化。** 完整团队会话共有 **183 次真实 provider 调用、11,097,285 tokens**；可关联工具的 trace 子样本为 **96 次调用、1,999,194 tokens**。子样本中 **1,765,030 prompt tokens（92.35%）**是历史前缀重读的结构携带量，但这不等于同等金额，因为其中大量命中了 provider 缓存。
2. 子样本最贵的一段不是 48 次同参重写，而是成员 `3983e56d-…` 第 **42–47 轮连续写操作**：**6 步、285,993 tokens，占子样本 14.31%**。其直接机制是完整写文件参数在 Chat Completions 历史里被序列化两次：一次在 `assistant.tool_calls.arguments`，一次在 `tool.content` 的 `Input: …`。
3. **最小第一刀：同一工具调用的 `Input` 在请求历史中只保留一份，Responses API 已经是这种形状，只修 Chat 与 Anthropic。** 预计模型步数变化为 **0**；按本样本反事实重放，后续请求累计 prompt 节省的**估算上界为 37,428.5 tokens（1.96%）**，仅下一请求为 **9,404 tokens（0.49%）**。这不是实测节省，也不外推到完整 183 步。
4. 仓里已有 **PTC 名称与晋升阶段**，但现有 `code_exec` 只是在临时目录中运行 Python/JS，未注入 workspace 或工具注册表，**不是“一个程序连续调用多个工具”的 PTC 实现**。完整 PTC 应复用 `ToolCycle` 的逐工具审批与 scoped workspace，而不是把权限交给一段任意脚本。
5. Windows 的 `ping → C:\Python314\Scripts\ping.py` 事故**算“结构上允许错误发生”**：默认 shell 继承环境，PATH 只补缺项、不核验解析后的可执行文件身份，错误 traceback 又能作为普通工具输出进入模型历史。仅把路线改名为 Bash 不能消除这个结构问题。

---

## 一、量我们自己的账

### 1.1 数据源、口径与可复跑方式

| 数据 | 覆盖范围 | 实测 token | 用途与限制 |
|---|---:|---:|---|
| `E:\agent-work\engine-exploded\config\usage.db`（SQLite 只读） | 团队会话 `engine-exploded-20261103` **全部 183 次调用** | prompt **10,829,333**；completion **267,952**；合计 **11,097,285** | 完整 token 账；`run_id=NULL`，没有成员/工具关联字段 |
| `E:\agent-work\engine-exploded\team-v1.trace.jsonl` | 同会话 WebSocket 捕获的 **96 次调用** | prompt **1,911,310**；completion **87,884**；合计 **1,999,194** | 工具关联子样本；只占完整调用的 96/183，**不能把子样本百分比称为全任务百分比** |
| 同目录 15 份 `*.trace.jsonl` | 多任务语料；按 `meta.trace_id` 去重后 **123 次调用** | 合计 **2,276,579** | 仅用于盘点日志能力，**不可相加冒充一个任务** |

团队 trace 的 SHA-256：

```text
efae4f9f90415f824877e05ec82d97e3bf7f5fb38c760cc64138c4a8c5ac3bee
```

分析脚本：`analyze_token_traces.py`（历史标识 `b6ab2b6b:docs/audit/analyze_token_traces.py`）。它只用 Python 标准库，源 trace 与 DB 均只读；token 直接读取 provider 的 `session.event.usage` / `usage_events`，**不是字符估算**。

```powershell
$env:PYTHONUTF8 = "1"
& C:\Python314\python.exe -B d:\Downloads\Marguerite\docs\audit\analyze_token_traces.py `
  --trace-dir E:\agent-work\engine-exploded `
  --detail E:\agent-work\engine-exploded\team-v1.trace.jsonl `
  --usage-db E:\agent-work\engine-exploded\config\usage.db `
  --output E:\agent-work\token-accounting-ptc\baseline-final.json
```

`baseline-final.json` 的 `detail.curve` 含子样本每一步的上下文长度、累计 token、成员轮次、前后工具；`usage_db_read_only.curve` 含完整 183 步曲线。

### 1.2 完整 183 步：上下文与累计 token 曲线

下表是完整曲线的抽点；每一步明细在上述 JSON 中。`prompt` 是该次 provider 请求的实际上下文 token（包含系统提示、工具 schema 和历史），`累计 total = 累计 prompt + 累计 completion`。

| 调用序号 | 当步 prompt | 当步 completion | 当步 total | 累计 total |
|---:|---:|---:|---:|---:|
| 1 | 9,165 | 218 | 9,383 | 9,383 |
| 45 | 18,124 | 100 | 18,224 | 611,465 |
| 90 | 44,671 | 659 | 45,330 | 1,704,500 |
| 135 | 100,198 | 509 | 100,707 | 5,344,461 |
| 183 | 141,444 | 1,731 | 143,175 | 11,097,285 |

缓存字段也是 provider 实报：完整会话 `cache_read=10,546,560`，未命中部分 `prompt-cache_read=282,773`，cache_read 占 prompt **97.39%**。所以 **1,109 万是 token 工作量口径，不是“1,109 万都按无缓存价格计费”**。

### 1.3 可关联工具的 96 步子样本曲线

| 子样本步 | 当步 prompt | 当步 total | 累计 prompt | 累计 total |
|---:|---:|---:|---:|---:|
| 1 | 9,165 | 9,383 | 9,165 | 9,383 |
| 24 | 13,372 | 13,888 | 271,094 | 278,708 |
| 48 | 18,308 | 18,505 | 647,050 | 666,867 |
| 72 | 25,401 | 25,673 | 1,154,922 | 1,181,194 |
| 96 | 52,871 | 53,019 | 1,911,310 | 1,999,194 |

子样本 `cache_read=1,813,888`，未命中部分 **97,422**，cache_read 占 prompt **94.90%**。

按每个成员“下一次请求仍带着上一次完整 prompt”的追加历史结构计算，历史前缀重读携带量为 **1,765,030 prompt tokens（92.35%）**；四个成员最终请求的 prompt 合计仅 **146,280**。这一指标回答“重复传输/重读有多大”，**不回答其中多少产生新增费用**。

### 1.4 最贵循环：连续写段 6 步、285,993 tokens（子样本 14.31%）

定义先于选段：在同一成员内，将“上一次响应的工具类别相同”的连续请求划段，按段内真实 `total_tokens` 最大值选取。最大段如下；它不是同参盲重证据。

| 成员轮次 | prompt | completion | total | 当轮工具 |
|---:|---:|---:|---:|---|
| 42 | 36,997 | 1,702 | 38,699 | `write_file` |
| 43 | 40,556 | 1,202 | 41,758 | `write_file` |
| 44 | 42,504 | 5,128 | 47,632 | `write_file` |
| 45 | 51,889 | 338 | 52,227 | `apply_patch` |
| 46 | 52,439 | 219 | 52,658 | `apply_patch` |
| 47 | 52,871 | 148 | 53,019 | `str_replace_editor` |
| **合计** | **277,256** | **8,737** | **285,993** | **占子样本 14.31%；占子样本 prompt 14.51%** |

`argsPreview` 只有 500 字符，脚本未发现同 `member + tool + argsPreview` 的重复组；因此**不能称它为“同参数重复写同一文件”**，也不能用完整参数未记录来反证绝对没有重复。可确认的是连续写链和上下文逐轮增长。

### 1.5 按工具类型分解：哪一类是重读税主要来源

下表有两种严格分开的口径：

- **后续请求总账（实测）**：上一次响应属于某工具类别时，下一次请求的完整 prompt/completion/total。它量的是“这类工具之后要支付的历史上下文总账”，不是工具结果本身的 token。
- **新增残差（估算）**：`本次 prompt − 上次 prompt − 上次 completion` 的非负部分。多工具批归 `mixed`；它不是 provider 的工具分项账单。

成员关联采用“usage FIFO → 后续首个成员响应锚点”的启发式，96 条 usage 均有锚点、无未分配项，但原事件没有 `memberId/call_id`，所以关联仍标为估算。

| 上一工具类别 | 工具调用次数（实测） | 后续请求数 | 后续请求 total（实测） | 占子样本 total | 新增残差（估算） |
|---|---:|---:|---:|---:|---:|
| shell | 70 | 64 | 1,225,123 | **61.28%** | 20,391 |
| write | 17 | 15 | 497,679 | **24.89%** | 18,808 |
| network | 6 | 6 | 129,024 | 6.45% | 1,418 |
| read | 5 | 2 | 29,717 | 1.49% | 146 |
| search | 1 | 1 | 27,124 | 1.36% | 496 |
| other | 1 | 1 | 20,392 | 1.02% | 1,392 |
| mixed | — | 3 | 31,763 | 1.59% | 2,146 |
| base（成员首轮） | — | 4 | 38,372 | 1.92% | 0 |

**判断：shell 是最大的重读暴露面（61.28%），write 是最大单段（14.31%）。** 所有工具新增残差合计只有 **44,797 prompt tokens（2.34%）**，说明主要问题不是“每条工具结果都特别长”，而是历史在每轮被整体重读。

### 1.6 当前日志不能还原什么，必须补什么

**不可精确还原：**完整 183 步的逐步成员/工具归属、每种工具的 provider 精确 token 分项、500 字预览之外的原始工具参数与输出、完整任务最贵写段的精确百分比。该团队任务最后还以 HTTP 402 中断，不是成功交付基准。

后续埋点至少增加：

```text
request_id, session_key, run_id, member_id, member_round, call_id,
messages_count, messages_bytes, tool_schema_bytes, history_bytes,
tool_input_bytes, tool_output_bytes, compaction_id,
prompt_tokens, completion_tokens, cache_read_tokens, cache_creation_tokens
```

其中 `run_id/member_id/call_id` 必须同时出现在 usage 与 progress/ledger；正文不必落盘，保留字节数和内容 hash 即可。只有 `prompt_tokens` 没有 `messages_bytes` 与关联 ID，无法做精确工具账。

---

## 二、我们已经有什么（本次工作树行号）

### 2.1 压缩：阶段定义很全，但不能把定义当成运行时执行

- `core/src/context/compaction.rs:35-42`：估算口径与 `MIN_KEEP_TOKENS=512`。
- `core/src/context/compaction.rs:129-165`：实际有 **5 个阶段**，顺序是 `PruneToolResults → OffloadImages → CollapseTurns → Summarize → HardTruncate`，并非只有前两级，也确实有 `Summarize`。
- `core/src/context/compaction.rs:216-253`：按投影节省依次纳入阶段；`394-428` 执行并记录。
- **生产接线反证：**全仓 `compress_if_needed / OfflineBackend / Stage::Summarize` 检索只命中该文件的定义与测试；`core/src/context/compaction_policy.rs:14-15` 更明确写着“尚未接线，运行时没有调用点”。因此不能说这五阶段已在生产压缩链执行。
- 真正运行的另一套上下文压缩在 `core/src/context/session.rs:816-895`：四层为折叠、LLM 优先/确定性回退摘要、保留最近条目、预压缩快照；公开入口在 `2148-2195`。
- 本次子代理路径 `core/src/agent/subagent.rs:1275-1378` 是 `messages.push(...)` 的追加回路，没有调用上述压缩器；样本中成员 prompt 单调增长也与该路径一致。

### 2.2 工具结果在模型侧看到什么：不是 UI 的 500 字预览

1. `ToolCycle::new` 默认注入 `ToolCompressor`：`core/src/agent/tool_cycle.rs:627-650`；实际压缩接缝在 `896-904`、`969-995`。
2. 默认预算是 **2,000 字节**（`data.len()`，不是 token）：`core/src/agent/tool_compress.rs:112-117`。成功结果超预算才处理，错误/超时不压缩：`141-150`。文本保留 **头 40 行 + 尾 20 行**：`293-308`；JSON 数组默认 20 项、字符串 512 字符：`97-105`、`248-289`。
3. 子代理把**经过 dispatch/压缩后的 output** 写入 `Message::Tool`：`core/src/agent/subagent.rs:1343-1378`。UI 的 `outputPreview` 只是在 `1353-1362` 再截 500 字符，**UI 折叠不等于模型只看到 500 字**。
4. 主运行时还有第二层 20,000 字头 + 4,000 字尾截断：`core/src/context/middle_truncate.rs:29-32`、`128-148`；主路径接线见 `core/src/agent/runtime.rs:1607-1654` 与 `core/src/agent/stream_loop.rs:1544-1599`。**子代理路径没有这层调用**，但仍有第 2 点的 2KB 压缩器。
5. **工具参数会双写进 Chat 历史：**`core/src/model/llm.rs:969-976` 把完整参数放进 `assistant.tool_calls.arguments`，`1004-1009` 又把同一参数拼进 `tool.content = "Input: …\nOutput: …"`。Anthropic 同样在 `1117-1129` 双写；Responses API 在 `1421-1431` 已经是 arguments 与 output 分开，没有第二份 Input。

### 2.3 spool / retrieve：真留底存在，另有一条 CCR 取回断链

- spool 目录：`core/src/context/spool.rs:36-51`；上限为单文件 **4 MiB**、**256 份**、总 **64 MiB**：`25-30`。
- 20K+4K 截断时写 spool 并给出指纹：`core/src/context/middle_truncate.rs:123-148`。
- 真注册的 `tool_output_retrieve`：`core/src/tools/builtin/fs.rs:550-580`；注册点是 `core/src/tools/builtin.rs:140-145`。
- **CCR 断链：**`ToolCompressor` 后缀让模型调用 `tool_compress.retrieve`（`core/src/agent/tool_compress.rs:161-177`），但全仓生产代码只有这两处字符串；`retrieve_full` 在 `197-209` 只是 Rust 方法与单测，没有注册成工具/RPC。不能用“CCR 可逆”冒充模型实际可取回；可实际取回的是上面的 spool 工具。

### 2.4 reliability 幂等键：拦重复写，不拦重复读/重复验证

- 键是 `(session, turn, tool, 排序后的 args)`：`core/src/tools/reliability.rs:376-395`。
- 只读工具不需要副作用账本：`127-130`；只读白名单在 `153-180`，幂等写白名单在 `182-183`。
- 执行时 `uses_ledger = enabled && semantics.uses_ledger()`：`2414-2436`，所以账本拦截面向写类；非幂等写遇 Started/Unknown 会要求先核验，见 `2487-2522`。
- `read_file` 的重复读由另一条专门去重处理：未变时回 `[FILE_UNCHANGED]`，`core/src/tools/builtin/fs.rs:15-18`、`121-129`。通用 `ToolCache` 刻意排除 `read_file`，因为键不含 mtime/len，`core/src/agent/tool_cache.rs:78-91`。
- 因此它**不能统一拦重复读，也不能拦重复 shell 验证**。同参工具回路有提醒/熔断，但不是可靠的去重账本：`core/src/agent/runtime.rs:1575-1581`。

### 2.5 PTC：有名字、有阶段，没有程序化多工具 broker

检索式与结果（Grep/ripgrep 语义）：

```text
PTC|programmatic|程序化工具|programmatic_tool|tool_program|tool.batch|batch.tools|tool_batch
→ core/src 75 行 / 12 文件；命中的是模式规格、锚定阶段、注释和测试。

code_exec|run_code|ptc_tool
→ core/src 117 行；继续追到真实执行体 tools/code.rs。

ToolRegistry|execute_local_tool|ToolCycle|workspace（tools/code.rs）
→ 仅测试区域 397 行以后引用注册表；生产实现没有工具注册表或工作区 broker。
```

实际链路：

- 默认规格确有 `ptc_tool="run_code"`：`core/src/mode/spec.rs:12-18`、`71-87`。
- 晋升时把逻辑名 `run_code` 映射成注册名 `code_exec`：`core/src/orchestration/mod.rs:7240-7290`。
- `code_exec` 在系统临时目录写 `main.py/js` 并以该目录为 cwd：`core/src/tools/code.rs:63-83`；生产代码没有传入 workspace root 或 `ToolRegistry`。注释虽称“不访问工作区文件”（`6-12`），实现只固定 cwd，**不能据此宣称文件系统隔离**。
- 它仅直接启动解释器：`75-120`，不会调用 `ToolRegistry`；高危 `os.system/subprocess/网络/child_process` 默认拒绝：`159-185`。
- 所以“仓库完全没有任何 PTC 字样”是错的；**“现有 run_code 已能驱动多个注册工具并只回汇总”也是错的**。
- 可复用的程序 schema 已有：`ChainPlan/ChainStep` 在 `core/src/chain/schema.rs:43-85`，插值在 `159-197`。但 `ChainExecutor` 审批输入硬编码 `unattended:false, workspace:None`（`core/src/chain/executor.rs:684-711`），工具分发也绕开 `ToolCycle` 压缩器（`809-818`），**不能原样当作安全的 PTC 执行器**。

---

## 三、PTC 等价接口设计（不实现）

### 3.1 最小形态：声明式 `tool_program`，不执行任意 Python/JS

建议新增一个逻辑工具 `tool_program`，模型只提交有界 JSON DSL：

```json
{
  "version": 1,
  "program_id": "write-six-files-001",
  "steps": [
    {"id": "data", "tool": "write_file", "args": {"path": "src/data.js", "content": "…"}},
    {"id": "store", "tool": "write_file", "args": {"path": "src/store.js", "content": "…"}},
    {"id": "verify", "tool": "shell_exec", "args": {"command": "node verify.cjs", "cwd": "."}}
  ],
  "stop_on_error": true
}
```

执行位置与边界：

- **在 Rust 宿主内、当前 `ToolRegistry` 的 scoped workspace 中顺序执行**，复用 `ToolCycle::execute_sequential` 的语义（现有入口 `core/src/agent/tool_cycle.rs:695-728`）；不是 `code_exec` 的临时目录，也不是另起不受控 shell。
- schema 可借鉴 `ChainPlan`，但执行仍过 `dispatch_cached`，使每一步都经过 scope preflight、审批、超时、可靠性、压缩。现有审批接缝在 `core/src/agent/tool_cycle.rs:931-958`、`1074-1080`。
- 第一版只允许 `ChainStepType::Tool` 等价步骤；禁止 `tool_program` 嵌套，`depth=1`、最多 16 步、程序 JSON 最大 256 KiB、总 deadline 有界。非幂等程序不自动整体重试，避免把已完成写步骤重放。
- 需要任意控制流时才另评沙箱脚本后端；第一版没有循环、动态 import、网络、`eval`，因此不需要伪造一个“安全 Python 沙箱”。

### 3.2 审批不能被打包绕过

当前真实规则比“所有写都审批”更细：

- 普通写与常规命令默认 `allow`：`core/src/guard/approval_policy.rs:644-706`。
- overwrite、跨领地、破坏性命令升级 `ask`：`777-870`；`args.cross-territory-write` 在 `791-809`。
- 无人值守写仍 `ask`：`331-377`、`899-906`；deny 不降级。
- scoped registry 的工作区根与策略在 `core/src/mcp/registry.rs:422-449`。

设计约束：

1. **每个内部步骤独立走同一审批表**，命中 ask 就暂停该步骤；拒绝、超时、非交互 fail-closed 都按现有语义终止程序，不自动换工具重试。
2. `tool_program` 自身第一版按未命中默认 ask，展示程序摘要；不能为了少弹卡直接加一条全程 allow。即使以后优化外层体验，也不能跳过内层裁决。
3. 跨领地写必须用工具实际执行的同一个 workspace root 判定；无人值守标志必须从父运行上下文继承，不能复制 `ChainExecutor` 目前的 `false/None` 硬编码。
4. 每一步记录 `approval_id/rule/decision`，但模型回执只带计数与审计 ref，不把整段参数再回灌。

### 3.3 失败与中止

- 默认首个失败即停止后续步骤；已完成步骤如实记为 `completed`，未执行记为 `not_started`，不能回滚都没做却写 `rolled_back=true`。
- `APPROVAL_DENIED*`、`SANDBOX_DENIED`、`TOOL_OUTCOME_UNKNOWN`、非幂等写失败：不重试。`TOOL_OUTCOME_UNKNOWN` 必须先核验外部状态。
- 读步骤可在后续版本中显式标 `continue_on_error=true`；写步骤第一版不提供该逃生口。
- 完整逐步 JSON 报告落 spool；UI/审计看完整报告，模型只收到下面的回执。

### 3.4 回执形状

```json
{
  "ok": true,
  "program_id": "write-six-files-001",
  "steps_total": 3,
  "steps_completed": 3,
  "steps_failed": 0,
  "steps_not_started": 0,
  "stopped_early": false,
  "files_changed": 2,
  "lines_total": 4,
  "bytes": 18342,
  "sample": [
    "data: wrote 8717 bytes to src/data.js",
    "store: wrote 5556 bytes to src/store.js",
    "verify: exit 0"
  ],
  "retrievable": {"ref": "32位spool指纹", "bytes": 20116},
  "verified": true,
  "verification": {"step_id": "verify", "exit_code": 0},
  "approvals": {"required": 0, "approved": 0, "denied": 0}
}
```

`verified` 只能来自独立验证步骤的真实成功，不能由“写调用成功”推导。`lines_total/bytes` 是完整逐步报告的统计；`files_changed` 来自真实文件变更/产物事件；`sample` 最多 3 行。完整报告超过 spool 的 4 MiB 单文件上限时，`retrievable.ref=null`，不能伪造取回能力。

### 3.5 什么时候回全文，什么时候只回数量

| 场景 | 模型侧返回 |
|---|---|
| 写文件、建目录、补丁、成功构建/测试等状态型结果 | 状态、计数、最多 3 行 sample、spool ref |
| 长 shell 输出 | exit/status + 现有头尾摘要 + ref；失败保留完整错误语义，不能只剩“失败 1 次” |
| `read_file`、代码定位、补丁上下文、搜索/浏览正文 | **不能只回数量**；正文就是后续工作的输入，给结构化预览/chunk + ref |
| 明确 `detail=full` 或调用 `tool_output_retrieve` | 允许全文，但仍受 4 MiB spool 上限与上下文硬截断保护，不能让 full 绕过安全预算 |
| 错误、审批拒绝、结果未知 | 返回错误码、规则/原因、已执行到哪一步及核验建议；长原文走 ref |
| 小程序汇总 | 一条总回执；逐步详情只进 UI/审计，不进入下一轮模型历史 |

### 3.6 不能照搬的前提

- dsh-ops 的 27.7 倍来自其工具链和单场景；本样本是四成员并行、183 次调用、以 402 中断的另一任务，工具面和审批面都不同。
- 本样本 cache_read 已达 94.90%，完整会话达 97.39%；**减少 gross token 不等于同比例减少无缓存 token 或费用**。
- 当前 usage 缺 `run_id/member_id/call_id`，trace 只有 500 字预览，无法直接复制对方的精确工具归因方法。
- Windows 默认是 `cmd /C`，PowerShell/cmd 引号与 PATH 解析会进入结果；对方“改走 Bash”的前提在本机并不天然存在。
- 现有审批允许普通写、要求危险参数/无人值守写审批，不能用一个程序级“已批准”覆盖所有内部动作。
- 任意脚本路线还缺工作区内工具 broker、逐步审批上下文与可检索回执；现有 `code_exec` 不具备这些前提。

---

## 四、最小可证伪的第一刀 + 预期收益

### 4.1 改什么：只去掉请求序列化中的第二份 Input

范围：

- `core/src/model/llm.rs`：Chat 的 `tool.content` 由 `Input: {args}\nOutput: {output}` 改为只含 `output`；Anthropic 做同样处理。`assistant.tool_calls.arguments` / `tool_use.input` 保留，call id 配对不变；Responses API 不改。
- `core/src/model/wire_api_tests.rs`：加同一 `Message::Tool` 的 Chat 与 Anthropic 序列化回归，断言参数标记只出现一次、output 保留、call id 成对。
- **牵连文件数：2（1 个生产文件 + 1 个测试文件）**。不改持久化消息、UI、工具执行、审批、spool，也不实现 PTC。

这不是“回执化”大改，而是先消除已证实且无语义收益的机械双写。

### 4.2 改前怎样测出“有双写”（RED）

先只添加上述回归测试，不改生产代码：

```powershell
$env:CARGO_TARGET_DIR = "E:\cargo-target\token-input-dedupe"
cargo test -p marguerite-core --lib tool_input_is_serialized_once_per_call -- --nocapture
```

期望 RED：序列化后的同一唯一标记出现 **2 次**而测试要求 **1 次**，Chat 与 Anthropic 各自失败；同时现有 call id 配对测试仍通过，证明失败不是测试构造非法。

机械验收：同一输入历史下，改前 `messages` JSON 中 `TOOL_INPUT_SENTINEL` 出现 2 次，改后恰好 1 次；`TOOL_OUTPUT_SENTINEL` 始终恰好 1 次。这个断言必须先红后绿，不能用源码搜索代替。

### 4.3 改后怎样证明收益（GREEN + 真实 A/B）

**第一层：确定性请求体验收**

同一测试命令应 exit 0，并输出/断言：

```text
chat_input_occurrences=1
anthropic_input_occurrences=1
output_preserved=true
tool_call_pairs_valid=true
```

对完全相同的历史，请求 `messages_bytes` 必须严格下降；若只做到这里，只能宣称“机械去重成立”，还不能宣称真实任务 token 降低。

**第二层：同任务、同模型、真实 provider A/B**

复用现有 `E:\agent-work\engine-exploded\orchestrate.cjs`，在 18917 的隔离网关顺序跑 before/after。网关必须固定 `deepseek-v4-flash`、`temperature=0` 与同一工具面，并设置隔离的 `MARGUERITE_CONFIG_DIR` 与 `MARGUERITE_DATA_DIR`；workspace 限在 `E:\agent-work\token-accounting-ptc\workspace`，自动审批不得触及真实工作区。

```powershell
$env:RUN_METHOD = "chat.send"
$env:PROJECT_PATH = "E:/agent-work/token-accounting-ptc/workspace"
$env:PROMPT_FILE = "E:\agent-work\token-accounting-ptc\write-six.txt"
$env:RUN_LABEL = "dedupe-before-1"
$env:RUN_SESSION = "dedupe-before-1"
node E:\agent-work\engine-exploded\orchestrate.cjs
```

改后仅把 label/session 改为 `dedupe-after-1`；同一任务写 6 个带唯一 sentinel 的独立文件并执行 readback/hash 验证。固定同一 provider、模型档案与温度，使用新会话，before/after 各跑 3 次，比较每对会话的：

```text
模型请求步数、prompt、completion、cache_read、未命中 prompt、总 token、
六个文件 hash、验证 exit code、请求 messages_bytes
```

判定：

- 文件内容/必要 sentinel 与验证必须一致，否则该对样本作废，不拿失败任务算节省。
- 步数预期 **0 变化**，因为只改序列化；实际若变化必须如实报告，不能删掉离群值。
- 以 3 对样本的 prompt/total 中位数报告绝对差与百分比。若中位数不降，**不宣称 token 收益，不合并这项优化**。
- 同时报告 cache_read 与未命中 prompt，禁止只挑 gross token 好看的口径。

### 4.4 用自己的基线写预期，不引用 27.7 倍

脚本对本 96 步子样本做反事实重放：每个单一写工具后的新增残差近似包含两份 Input，去掉一份后，该 Input 还会在后续请求中出现。

| 指标 | 本样本估算上界 | 性质 |
|---|---:|---|
| 仅下一次请求的 prompt 节省 | **9,404（0.49%）** | 估算，不是实测 |
| 后续所有请求的累计 prompt 节省 | **37,428.5（1.96%）** | 估算上界，不是完整 183 步结果 |
| 模型步数变化 | **0** | 设计预期，A/B 必须核实 |
| completion 变化 | **0** | 设计预期，A/B 必须核实 |

残差公式与逐行明细在 `write_input_duplicate_counterfactual` 中。它受成员归因、token 可加性和 output/消息框架影响，所以写成上界而非承诺。**预期收益只来自我们自己的 1,911,310 prompt 子样本，不引用 27.7 倍，也不向完整 11,097,285 总量外推。**

### 4.5 停止条件

出现任一情况就停止实现、只保留方案：

- 需要修改超过上述 **2 个文件**；
- 需要改变持久化历史、UI、审批、spool 或工具语义才能保持兼容；
- 测试证明 provider 仍要求第二份 Input，或 call id 配对无法保持；
- 真实 A/B 文件验证不一致，或无法取得同模型可配对样本。

完成这一刀并补齐 `request_id/member_id/call_id/messages_bytes` 后，再用新账决定 `tool_program` 是否值得进入生产实现。

---

## 附：Windows 判断题证据

**结论：是，属于“环境不确定性未在执行边界被消解，直接变成工具结果”的结构性问题。**

- `ExecRequest.env_allowlist=None` 默认继承父进程环境：`core/src/security/exec.rs:80-102`、`189-198`。
- Windows 默认走 `cmd /C`：`42-51`、`341-355`；`ensure_cmd_environment` 只在缺 System32 时补路径，已有 PATH 顺序不动：`418-445`。没有核验 `ping` 最终解析到哪个文件、是否为预期 PE 可执行文件。
- 真实旧日志是 `C:\Python314\Scripts\ping.py` 调用 impacket，最终 `OSError: illegal IP address string passed to inet_aton`：`docs/audit/2026-11-04-egress-phase1.md:256-262`。
- 该 stderr 会成为工具结果，子代理再把 output 写入下一轮历史：`core/src/agent/subagent.rs:1343-1378`。于是模型可能在错误的环境事实之上继续重试。

所以它和“每一步都重读历史”一样，都是结构把成本/错误放大的例子：**不是模型先犯错，而是执行层允许错误环境被当成有效观测输入。** PTC 若引入，应在回执中增加 `resolved_executable` 与 `environment_fingerprint`；固定绝对路径/解释器身份应优先于“换 Bash”口号。

---

## 第一刀最终判定

1. **两条判定同时成立，但不合并：**
   - **按事先阈值（中位降幅 ≥15%）：实测中位降幅 14.27%，未达标，判为一次性收益。**
   - **按曲线斜率：端点平均斜率为每步增量 1,445 → 969，每步省约 476 token，随步数线性累加，渐近约 33%，不是收敛。**

2. **为什么两轮结论不一致且都成立：**3–4 步时固定开销（系统提示 + 初始历史 12,430）占比大，相对降幅被放大；11 步的真实曲线才反映斜率。**27.06% 是小任务的放大值，不能拿去做宣传数字。**

3. **保留这一刀的依据（仅以下三条可复核证据）：**
   - 步数中位变化为 **0**；
   - 产物 **30/30** 逐字节一致；
   - 从第 2 步起，每一步 after 的 prompt 都低于 before。

4. **它不是什么：**不是 PTC 的替代；不解决整段历史重读，**92.35% 的税仍在**。

5. **预算台账：**两轮共 **104/120 次请求、0.2303 USD**，按 7.5 CNY/USD **预算折算约 1.73 元**；剩余 **16 次请求冻结待用**。

6. **实测 vs 估算：**此前估算这一刀省 **0.49%–1.96%**，实测中位 **14.27%**、末步 **17.74%**。**本项目的估算误差达一个数量级，结论只认 usage 字段。**
