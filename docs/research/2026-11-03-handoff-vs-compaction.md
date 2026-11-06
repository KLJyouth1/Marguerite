# 交接包 vs 压缩：实现与真实对照（2026-11-03）

> 缘起：抖音公开内容里两条可落地结论——
> 1）**能中断就 handoff，不能中断才压缩**；2）**过程落文件，结论进对话**。
> 本文回答：交接包字段与判定依据、compaction 接线位置、真实 provider 三组数字、两条守卫结果。
> 配套实验脚本：[`scripts/bench/cache/bench_handoff_vs_compact.py`](../../scripts/bench/cache/bench_handoff_vs_compact.py)

---

## 0. 结论（先看）

1. **交接在我们的会话模型里做得了**：新会话首轮会把「同项目最近一份交接包」注入稳定前缀；
   项目绑定走 `resolve_session_project`，文件上下文由包里的 `files` + `workspace`（分支/提交/未提交）
   指回原工作区。限制：**项目必须一致**；包只在首轮注入；WebUI 尚未放按钮（已有 `context.handoff` RPC）。
2. **compaction_policy 已真接线**：`context::session::turn_boundary` 是唯一决策点，
   三个 chat 分支（计划 / Bloom / 单轮）都改走它；阈值是**窗口比例**（默认 0.80），
   软交接 0.60，硬上界 0.92 且再被「窗口 − 输出预留 − 1K」压住；无固定 250K 硬数。
3. **压缩不碰稳定前缀**：`PrefixPin` 不可变 + 压缩前后 SHA 一致；真实前缀装配→压缩→重装的
   SHA 守卫 **1/1 通过**。
4. **真实 provider 对照**（DeepSeek V4 Flash，30 轮同一任务）：

| 策略 | 关键状态接上 | 3 轮输入 token | 缓存命中 token | 命中请求 |
|---|---:|---:|---:|---:|
| 交接包 + 新会话 | **3/3** | **23,273** | 13,440 | 3/3 |
| 确定性压缩 + 原会话 | **3/3** | 32,058 | **23,040** | 4/4 |

- 交接包**总输入 token 少 27.4%**（23,273 vs 32,058）；
- 压缩的**缓存命中 token 多 71.4%**（23,040 vs 13,440），因为同一会话前缀是热的；
- 两边的「未命中输入」（input − cache_read）：交接 9,833 vs 压缩 9,018 —— **压缩略低**。
  所以「交接更便宜」不能只看总输入；要按 provider 缓存单价折算，本文不编造价。

---

## 1. 交接包字段与「必须带走 / 可丢弃」判定

实现在 [`core/src/context/handoff.rs`](../../core/src/context/handoff.rs)。

### 1.1 字段（JSON 契约）

| 字段 | 含义 | 携带等级 |
|---|---|---|
| `goal` | 本段任务目标 | **必须** |
| `next_step` | 下一段第一句该做什么 | **必须**（空则拒绝产包） |
| `completed[]` | 已完成项（计划步骤优先，文本线索补漏） | 可选 |
| `todo[]` | 待办项（计划 pending/in_progress 优先） | **必须** |
| `decisions[]` | 关键决策（决定/采用/选型/最终选…） | **必须** |
| `files[]` | 涉及文件（open_files + dirty_files，去重） | **必须** |
| `failed_attempts[]` | 失败尝试（attempt / why / evidence） | **必须**（字段必须存在，允许空数组） |
| `workspace` | 分支/提交/未提交/测试状态快照 | 可选 |
| `must_carry[]` / `discardable[]` | 判定表（机器可读） | — |
| `source_gaps[]` | 每个空字段为什么空 | — |
| `source_stats` | 扫描条目数 / 输入字符 / 输出字符 / 丢弃条目数 | — |

### 1.2 判定依据（唯一一条）

**能不能从工作区/台账重新推导**：

- **必须带走**：目标、下一步、关键决策、失败尝试、待办、涉及文件。
  这些只在对话里，或重新推导要再读一遍全部历史（等于没省 token）。
- **可选**：分支/提交/未提交/测试结果。能从 git 现场探测；探测失败用快照兜底。
- **可丢弃**：逐字对话、工具输出全文、思考过程、寒暄/确认、完整 diff/日志。
  原文留在原会话台账/工具产物/git，不搬进下一段。

代码里 `carry_class(field)` 是唯一判定表；新增字段必须显式归类，否则默认 `Optional`。

### 1.3 两条硬守卫

1. **缺 `next_step` 判红**：`build` 抽不出下一步就返回 `MissingNextStep`，不产包、回落压缩；
   绝不编一个「继续」。
2. **缺 `failed_attempts` 字段判红**：字段必须存在（空数组合法，但要在 `source_gaps` 说明原因）；
   `validate_json` 在落盘前检查 JSON 键，删字段直接 `MissingFailedAttempts`。

测试证据：

- `cargo test -p marguerite-core --lib context::handoff::tests` → **13 passed / 0 failed**
  （含 `missing_next_step_is_an_error_not_a_fake_continue`、
  `failed_attempts_field_must_exist_even_when_empty`、`missing_next_step_field_is_red_at_json_level`）；
- `context::prefix_guard::tests` → **4 passed / 0 failed**。

---

## 2. Compaction 接线位置（真读取点）

### 2.1 决策点

[`core/src/context/session.rs`](../../core/src/context/session.rs)：

- `effective_compaction_with(ctx, compaction, handoff)`：纯计算；
  - 触发点 = `CompactionPolicy::resolve(window, output_reserve)`；
  - 默认 `threshold_ratio=0.80`、`headroom=8192`、`output_reserve=8192`、`retain_ratio=0.16`；
  - 窗口未知/策略解析失败 → 回落 legacy（预算 × 0.85）。
- `EffectiveCompaction`：暴露 `trigger / retain / warn / handoff / hard / pressure`。
- `turn_boundary(session, bus, prefix)`：**先交接、后压缩**：
  1. 压力 ≥ `window × handoff.ratio`（默认 0.60）→ 产/刷新交接包（不压缩）；
  2. 压力 ≥ trigger 且已有有效包、未到硬上界 → **跳过压缩**（交接优先）；
  3. 压力 ≥ 硬上界，或没有有效包 → `context_compact`。
- 硬上界 = `min(window × 0.92, window − output_reserve − 1024)`，小窗口不会硬撑到 provider 400。

### 2.2 三个调用点

[`core/src/gateway/chat.rs`](../../core/src/gateway/chat.rs) 的三条回合路径全部改为：

```rust
let boundary = crate::context::session::turn_boundary(&session, Some(&bus), prefix_pin.as_ref());
```

- 计划驱动长执行路径（`run_autonomous` 之前）；
- Bloom 并行路径；
- 单轮路径。

稳定前缀在压缩前冻结为 `PrefixPin`，压缩后 SHA 必须一致。

### 2.3 配置与登记

[`core/src/persistence/config.rs`](../../core/src/persistence/config.rs)：

```yaml
context:
  compaction:
    enabled: true       # 窗口比例策略
    auto: true          # false = 只提示，不自动压缩
    threshold_ratio: 0.80
    headroom_tokens: 8192
    output_reserve_tokens: 8192
    retain_ratio: 0.16
  handoff:
    enabled: true
    new_session_inject: true
    ratio: 0.60
```

`gateway/config.rs` 支持 `config.patch` 的嵌套与 dot-path 两种写法；
[`scripts/setting-readpoints.json`](../../scripts/setting-readpoints.json) 已登记：

- `context.compaction.enabled` → `core/src/context/session.rs` 的 `compaction.enabled`；
- `context.compaction.auto` → `compaction.auto`；
- `context.handoff.enabled` → `core/src/context/handoff.rs` 的 `handoff.enabled`；
- `context.handoff.new_session_inject` → `handoff.new_session_inject`。

门禁：`python scripts/check-setting-readpoints.py` → **exit 0**（18 switches / 34 registered）。

### 2.4 新会话接续

`memory_stable_prefix_with_layers` 在**新会话首轮**（台账条目 ≤ 1）且项目一致时，
把 `handoff::latest_block_for_project` 渲染块放进稳定前缀；已有历史的会话不注入。
包里带「接续纪律：从下一步继续，不要自行另起下一步」。

### 2.5 RPC

新增同步只读/产包 RPC `context.handoff`（`{sessionKey}`）：
返回 `{ok, path, goal, next_step, failed_attempts, pack}`；失败返回 `{ok:false,error}`。
不新增事件类型；状态事件用既有 `EventType::Status` + `kind=handoff_ready/handoff_required`。

---

## 3. 真实对照实验

### 3.1 方法

- provider：**deepseek / deepseek-v4-flash @ api.deepseek.com**（真实上游，非 mock）；
- 隔离：临时 `MARGUERITE_CONFIG_DIR` / `MARGUERITE_DATA_DIR`，cwd 为临时空目录，不碰真实用户数据；
- 同一 30 轮任务（seed 会话）：
  - 第 1 轮：目标 + 决定采用方案 A；
  - 第 2 轮：端口 18790 探测失败，错误码 E42，不再试；
  - 第 29 轮：下一步是补齐回滚检查；
  - 其余轮：只回复 OK（避免每轮工具调用把实验拖长）。
- 交接：`context.handoff` 产包 → **新会话**问 3 个问题；
- 压缩：`context.compact(mode=deterministic)`（确定性摘要，527→282 token，ratio 0.465）→
  **原会话**问同样 3 个问题；
- 每个问题读 `cache.status` 的 `server_total_input_tokens` / `server_cache_read_tokens` 增量。

### 3.2 数字（2026-11-03 07:48 UTC+8）

| 策略 | Q1 E42 | Q2 回滚检查 | Q3 方案 A | 3 轮输入 | 缓存命中 | 命中请求 |
|---|---:|---:|---:|---:|---:|---:|
| 交接包 + 新会话 | ✓ | ✓ | ✓ | **23,273** | 13,440 | 3/3 |
| 确定性压缩 + 原会话 | ✓ | ✓ | ✓ | 32,058 | **23,040** | 4/4 |

逐轮输入 token：

| 轮 | 交接 | 压缩 |
|---|---:|---:|
| Q1 | 7,707 | 7,647 |
| Q2 | 7,782 | **16,332** |
| Q3 | 7,784 | 8,079 |

- 压缩 Q2 的输入是交接的 2.1 倍：原会话携带「摘要 + 最近 8 轮原文」，交接只带结构化包。
- 两边 Q1/Q3 接近：问题短，前缀/包的大小差异没有拉开。

### 3.3 诚实归因（不能只看表）

- **两边都 3/3**：关键状态都没丢。压缩 Q2 的回答引用了 `memory/behavior.jsonl` 与
  `progress.md`（模型在 seed 期间通过工具留下的文件），所以「压缩记住了下一步」部分是
  **二级记忆/文件**的功劳，不全是摘要本身。
- 交接 Q2 的回答直接是「补齐回滚检查」，与包里的 `next_step` 逐字一致；这是**包本身**的证据。
- **缓存**：交接是新会话，首轮冷启动 + 前缀不同，命中 token 少；压缩是同会话，前缀热，
  命中 token 多。若 provider 的缓存单价显著低于未命中单价，压缩的**费用**可能更低，
  尽管总输入 token 更高。本文不给出金额结论，因为未采集计费单价。
- 因此本轮可下的结论是：**交接包在「跨会话、少 token、结构化」维度胜；压缩在「同会话缓存复用」
  维度胜**。两者不是替代关系，而是 `turn_boundary` 里的软/硬两级策略。

---

## 4. 守卫结果

### 4.1 稳定前缀 SHA 守卫

测试：`gateway::chat::tests::compaction_does_not_change_stable_prefix_sha`

- 装配真实稳定前缀（含 `[分层记忆]` 命中），冻结 `PrefixPin`；
- 对同一会话执行 `context_compact`；
- 用同一 query/开关重新装配，比较 SHA。

结果：**1 passed / 0 failed**。
第一次运行曾红：前缀 1020→1040 字符，差 20 字符；根因是**自动捕获**把第一次的 query 写进
tiered，第二次装配多一条 `[分层记忆]`——不是压缩改写。测试改为关闭自动捕获后通过；
生产路径的前缀守卫由 `turn_boundary` 的 `prefix_sha_before/after` 输出。

### 4.2 交接包字段守卫

- `missing_next_step_is_an_error_not_a_fake_continue`：**ok**
- `failed_attempts_field_must_exist_even_when_empty`：**ok**
- `missing_next_step_field_is_red_at_json_level`：**ok**

`context::handoff::tests` 13/13 通过；`validate` / `validate_json` 在 `store` 前执行，
缺字段不会落盘。

---

## 5. 限制（不假装）

1. **项目必须一致**：新会话的 `resolve_session_project` 与包里的 `project_path` 必须相等
   （含都为 `None`）；跨项目不会注入，避免串味。
2. **只在首轮注入**：台账条目 ≤ 1 才注入；已有历史会话不会自动加载包。
3. **WebUI 无入口**：已有 `context.handoff` RPC，但没有「交接并新开会话」按钮；
   本轮是后端能力，不是完整产品闭环。
4. **只覆盖网关 chat 路径**：`agent/runtime`、CLI/TUI 的回合边界未接（属并行禁改区/后续）。
5. **包刷新有节流**：新增 ≥4 条或距上次 ≥5 分钟才刷新；不是实时快照。
6. **失败尝试的归因是规则**：只认失败/报错/错误码等线索；模型自己长篇输出也可能被收进
   `failed_attempts`（本轮实验就收了 1 条用户原话，干净）。
7. **压缩摘要仍可能从二级记忆拿到状态**：实验证明「压缩后答对」不等于「摘要保住了」；
   要看 `context.status.summary` 与文件/行为台账的来源。

---

## 6. 改动清单

- 新增：`core/src/context/handoff.rs`、`core/src/context/prefix_guard.rs`、
  `scripts/bench/cache/bench_handoff_vs_compact.py`
- 修改：`core/src/context/session.rs`（`turn_boundary` / `EffectiveCompaction`）、
  `core/src/context/mod.rs`、`core/src/persistence/config.rs`（`CompactionConfig` / `HandoffConfig`）、
  `core/src/gateway/chat.rs`（三路径接线 + 新会话注入 + 前缀守卫测试）、
  `core/src/gateway/config.rs`（patch 读取）、`core/src/gateway/methods.rs`（`context.handoff`）、
  `core/src/gateway/protocol.rs`（方法登记）、`core/src/plan/mod.rs`（`PlanHandoff`）、
  `scripts/setting-readpoints.json`（读取点登记）
- 未改：`core/src/agent/*`、`core/src/team/*`、`core/src/orchestration/mod.rs`、webui 禁改文件
- 未 commit / 未 stash / 未切分支
