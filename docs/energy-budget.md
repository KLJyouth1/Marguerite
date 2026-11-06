# 能量预算（Energy Budget）

> 状态：已接线到 `chat.send` 真实回合路径（`core/src/agent/energy_budget.rs`）。
> 目标：用**一个**预算对象替代原先分散的 token / 步数 / 时长三套限制，并把
> 「固定开销 / 边际开销 / 后台开销」分开记账。

## 1. 统一预算对象

| 字段 | 含义 | 默认来源 |
|---|---|---|
| `token_cap` | 回合 token 硬顶 | `TurnBudgetLimits.max_tokens`（上下文窗口 × 60%） |
| `tool_call_cap` | 工具调用次数硬顶 | 基线步数 × 2 |
| `step_cap` | 模型步数硬顶 | Chat 20 / Coding 80 / LongRun 200 |
| `wall_secs_cap` | 墙钟硬顶 | 显式配置，否则 Chat 0.5h / Coding 2h / LongRun 4h |
| `eu_cap` | 总能量硬顶 | 四个维度按换算公式求和 |
| `eu_ceiling` | 扩容绝对上限 | 基线 × 3（两次扩容） |
| `soft_ratio` | 软上限 | 0.80 |
| `max_expansions` | 最多扩容次数 | 2 |
| `no_progress_secs` | 无进展时间止损 | 300s |
| `conversions` | 维度换算表 | 见下 |

### 换算公式（代码唯一权威）

```text
EU = (prompt_tokens - cached_tokens) * 1.0
   + cached_tokens                   * 0.1
   + completion_tokens               * 1.0
   + tool_calls                      * 800
   + steps                           * 3000
   + wall_seconds                    * 40
```

- `cached_tokens`：provider 返回的 `cache_read_input_tokens`。缓存前缀约按 1/10 计费。
- `800`：一次工具调用的平均上下文代价（参数 + 结果 + schema 重发）。
- `3000`：一次模型步的平均边际代价（含推理与工具决策）。
- `40`：墙钟时间占用并发槽位与 provider 连接的等效代价。

四个维度仍有**各自硬顶**，`eu_cap` 是**总额硬顶**；任一维度到顶即停。
有进展时按「一个基线」扩容（每次 +100%，最多 2 次 → 3 倍），且绝不突破
`eu_ceiling`。无进展时：能量增量超过 `eu_cap` 的 20%，或连续
`no_progress_secs` 秒无进展，立即止损。

### 边界（必须说清）

旧的 `AdaptiveBudget` 仍留在两条工具回路里作为**逐维度执行器**（它的阈值也来自
同一个 `TurnBudgetLimits`）。本次没有删除它，原因是它被 5,000+ 既有测试与
CLI/TUI 路径直接引用，一次性替换会把回归面放大到不可控。新增的 `EnergyBudget`
负责：统一阈值来源、EU 总额硬顶、进展扩容、无进展止损、固定/边际/后台分类、
可逆降级与 RPC 报告。两者在网关回合内同时生效，任一先触发即停止。

## 2. 四类 token 记账

| 类别 | 来源 | 是否计入用户回合 |
|---|---|---|
| `fixed` | 模式段、思考档位、工作区、用户规则、能力自述、不可信声明、工具指南 | 是（每轮请求都重发，是主要成本） |
| `history` | 上一轮遗留、本轮被重发的历史消息 | 是（provider prompt 的一部分） |
| `marginal` | 本轮用户输入、模型 completion、本轮新增工具结果 | 是 |
| `background` | 记忆沉淀、经验蒸馏、上下文压缩等后台活动 | **否**（独立预算、独立配额） |

`fixed` 每轮请求都会重发，因此回合级的 `fixed` 是「单轮固定段 × 请求数」。
这正是命题 1 的观测点：复杂任务的能量大头来自固定开销，而不是模型思考长度。

## 3. 可逆降级

| 档位 | 触发（剩余比例） | 上下文切片预算 | 后台预算 |
|---|---|---|---|
| `Full` | > 50% | 100% | 15% |
| `Lean` | 20%..50% | 70% | 10% |
| `Minimal` | <= 20% | 45% | 5% |

- 剩余比例 = 各维度剩余比例的**最小值**（token / 工具 / 步数 / 墙钟 / EU）。
- 档位每回合按当前剩余比例重新计算；预算恢复后自动回到 `Full`，不会 latch。
- 每次档位变化写入 `degradations`：`from` / `to` / `at_request` /
  `remaining_ratio` / `quality_before` / `quality_after`。其中 `quality_after`
  是本回合**结束**时的质量分；若同回合内又恢复，它等于恢复后的分数，不冒充
  「降级瞬间质量」。精确的降级/恢复质量对照见 §5 的可复现实验。
- **真实接线点**：上下文切片预算接在 `gateway/chat.rs::render_prompt_assembly`
  （直接改变 `PromptContract::token_budget`）；后台预算接在
  `record_background`（超配额时推迟）。
- **未接线、因此不列入表**：独立的「评审轮次」开关（本仓库不存在）；工具发现
  （会话面只增不减，硬关会留下不可逆的跨轮副作用）。

## 4. 可查询接口

RPC：`budget.energy.report`

```json
{ "sessionKey": "agent:main:webchat:..." }
```

返回（节选；下例数字仅为字段形状示意，**不是实测值**）：

```json
{
  "ok": true,
  "session": "...",
  "tier": "full",
  "tokens": {
    "fixed": 130000,
    "history": 12000,
    "marginal": 15000,
    "dynamic_prefix": 0,
    "user_input": 780,
    "provider_prompt": 157000,
    "completion": 5460,
    "cache_read": 0
  },
  "shares": { "fixed_of_fixed_plus_marginal": 0.896, "fixed_of_prompt": 0.828 },
  "energy": { "used": 178000, "cap": 250000, "ceiling": 750000, "remaining_ratio": 0.29 },
  "caps": { "token_cap": 76800, "tool_call_cap": 160, "step_cap": 80, "wall_secs_cap": 7200 },
  "conversions": { "tokens_per_tool_call": 800, "tokens_per_step": 3000, "tokens_per_sec": 40 },
  "degradations": [],
  "quality": 75,
  "background": { "used": 0, "cap": 11520, "entries": [], "deferred": 0 },
  "concurrency": { "active": 0, "peak": 5, "queued_total": 9, "queue_wait_max_ms": 120 }
}
```

同时每个回合结束会发 `session.event.status`，`kind = "budget.energy"`，
payload 里带同一份 `report`，前端无需轮询即可实时展示。

## 5. 五项命题的实测

实测命令（Windows PowerShell；独立 target 目录避开并发构建锁）：

```powershell
cargo test -p marguerite-core --target-dir target-energy-budget energy_budget -- --nocapture
cargo test -p marguerite-core --target-dir target-energy-budget energy_prompt_fixed_vs_marginal_measurement -- --nocapture
cargo test -p marguerite-core --target-dir target-energy-budget concurrency_gate_queues_extra_members -- --nocapture
```

### 命题 1：固定开销远大于边际开销 —— 成立

生产同源装配（真实内置工具面 + 真实系统段）的单次固定段 = **5,954 token**。

| 场景 | 请求数 | fixed | history | marginal | fixed / (fixed+marginal) |
|---|---|---|---|---|---|
| 简单问答 | 1 | 5,954 | 21 | 281 | **95.5%** |
| 13 轮工具任务 | 13 | 77,402 | 150,423 | 28,557 | **73.0%** |

13 轮任务的固定开销是边际开销的 **2.71 倍**。真实用量台账交叉验证：67 个
≥8 次调用的会话共 5,323 次请求、70,646,672 prompt token；按 5,954/请求估算
固定段合计 31,693,142 token（**44.9%** 的 prompt），按会话统计的固定占比中位数
**56.6%**；cache_read / prompt = **1.474**，说明前缀缓存已经在起作用。
结论：该压缩的是固定开销（缓存复用、前缀稳定、缩短工具指南），而不是限制模型思考长度。

### 命题 2：同一时刻只开一小部分 —— 部分成立（已修）

历史缺陷：`team.rs` 在派成员前调用 `ensure_concurrency(members)`，会把信号量
直接抬到成员数（12 人 → 12 并发），等于全员同时跑。现已改为「成员数不设上限，
执行并发不超过 `MARGUERITE_TEAM_MAX_CONCURRENT`（默认 5）」。

真实受控测量（12 个成员、闸门 3，真实 `SubAgentManager` + 真实工具执行回路）：

```text
peak=3, queued_total=12, queue_wait_avg_ms=606, queue_wait_max_ms=1445, wall_secs=2
12/12 完成（排队不是丢弃）
```

生产历史没有逐成员并发事件可查（`audit.db` 只有 `ws.connect` 等管理事件），
这是观测缺口；上面的数字来自真实信号量与真实子代理执行，而不是线上流量。

### 命题 3：降级可逆、代价可测 —— 成立

同一任务、同一 `PromptContract` 装配器，6 条可核对证据：

| 档位 | 准入证据 | 质量覆盖 | 装配 token |
|---|---|---|---|
| 充足预算 | 6/6 | 100.0% | 3,554 |
| 收紧预算 | 1/6 | **16.7%** | 624 |
| 恢复预算 | 6/6 | **100.0%** | 3,554 |

质量从 100% 降到 16.7%，恢复后回到 100%（逐字节同额度、同切片）。
真实回合装配里也观测到档位迁移：Full → Lean（第 3 次请求，剩余 36.4%）→
Minimal（第 4 次请求，剩余 5.4%），事件带 `quality_before/quality_after`。

注意：外部 provider 当前返回 HTTP 402（余额不足），因此这里的「质量」是
**证据覆盖率**的确定性度量，不是 LLM 裁判分数；实验可复现、不依赖网络。

### 命题 4：硬顶 + 弹性扩容 + 无进展止损 —— 成立

单测实测：基线 EU = 14,400（token 1,000 + 工具 5×800 + 步数 3×3000 + 墙钟 10×40），
有进展时扩容到 **28,800**，绝对上限 43,200（3 倍基线）；无进展时到硬顶立即
返回 `budget.energy.stop`，不再扩容。换算公式见 §1。

### 命题 5：后台活动单独记账 —— 成立（范围有限）

已接线：记忆沉淀（`consolidate_runtime_memory`）与经验蒸馏
（`extract_experiences`）。后台配额 = 当前档位 × 回合 token 上限
（Full 15% / Lean 10% / Minimal 5%），超配额时**推迟**，不计入回合能量。

真实会话库测量（359 个有消息的会话）：记忆沉淀载荷中位数 106 token，
p90 4,014，最大 **80,112**；以 5,898 为后台配额时有 **33/359** 个会话会被推迟，
以 11,520 为配额时有 **21/359** 个会被推迟。单元测试同时证明：后台 1,000 token
前后，回合 `energy.used` 完全不变；超配额的 2,500 token 记为 `deferred` 而不是塞回回合。

范围说明：本仓库没有独立的后台「索引刷新」任务（`codeintel::index` 是调用方
按需触发的同步入口），因此不把它列为已接线项；没有的能力不写进表。

## 6. 已知限制（不隐藏）

1. **大载荷后台任务会被反复推迟**：当前只做「超配额 → 推迟」，没有做分片处理。
   实测最大记忆沉淀载荷 80,112 token，远超 5,898/11,520 的后台配额；这类会话
   会持续停在 `deferred`，直到引入分片（下一阶段）。
2. **旧 `AdaptiveBudget` 未删除**：它仍是逐维度执行器，与 `EnergyBudget` 在
   网关回合内同时生效；一次性替换的回归面过大。
3. **网关优先**：`chat.send` 已接线；CLI / TUI 路径没有开始能量台账，
   后台记账在这些入口是 no-op（不会伪造数据，但也不计账）。
4. **真实 provider 质量对照不可用**：provider 当前 HTTP 402（余额不足），
   命题 3 的质量指标是证据覆盖率，不是真实 LLM 产出质量。
5. **工具发现 / 评审轮次未降级**：前者是只增不减的会话面，后者在本仓库没有
   独立开关；硬接会制造不可逆副作用或假开关。
