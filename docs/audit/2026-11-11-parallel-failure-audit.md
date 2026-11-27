# 并行成败账（2026-11-11）

只读取证 + 一次受控复现。范围：`.marguerite/*.db`、`AppData\Local\Marguerite\*`、仓库 `pyengine` 日志、
以及本机真实网关的 HTTP/WS 实测。

---

## 0. 先说口径（这条必须先讲清）

**产品没有持久化「并行批次」这张表。** 我逐项核实过：

| 怀疑的数据源 | 实际情况 |
|---|---|
| `plans.json` 的 `parallel_batch` 字段 | 33 个 run，**没有一个**填了 `parallel_batch`（29 个还卡在 `running`） |
| `agents.json`（13 个 agent） | 全文 0 次 `team` / `swarm` / `parallel` / `concurrency` / `maxConcurrent` |
| `session-projections.db`（1998 条） | 只有 turn 级状态，无成员维度 |
| `long_running.db`（13,359 条） | 1,411 个「同目标 10 秒窗口」批次，但 goal 全是占位符 `'x'`，是心跳压测数据，不是智能体 |
| `harness.db` | 整个库只有 1 次 run、7 个 item |

所以下面是三个**可核对**口径 + 一次受控复现。凡是估算我都会标明。

---

## 1. 真实运行数据里的并行批次

### 1.1 唯一一条真实用户并行批次：4 路全灭

`agent:main:webchat:a5ief6rg`，2026-11-01 15:15:30 → 15:53:53。

- 用户目标：做一个无人机 3D 可拆解网页。
- 一批 **4 个并行子任务**。
- 终态：**成功 0 / 失败 4**。其中 **2 路完全无正文**，2 路只留下半句（「写控制器和资源文件」「红态已复现」）。
- 失败原因（助手自己复核后写的原文）：

> 这一轮**没有可交付的产出**：四个并行子任务全部耗尽 48 轮工具调用预算而中断，其中两个完全无正文，两个只留下半句话……

这是全库唯一一次能确认「N 个成员 + 各自终态」的真实批次，结论比用户描述的更糟：**一个都没活下来**。

### 1.2 同一秒创建会话的批次（16 批，全部 N=2）

口径：`sessions.created_at` 精确到同一秒 = 一次并行派出；用「最后一次助手回复是否有实质内容」判活。

| 每批人数 | 全灭 | 只活 1 个 | 全活 | 批次数 |
|---|---|---|---|---|
| 2 | 9 | 3 | 4 | 16 |

- 全灭 9/16（56%）
- 只活 1 个 3/16（19%）
- 两个都活 4/16（25%）

**这一口径下「只活一个」占 19%，不是主要形态**；N≥3 的批次在真实会话里一个都没有（除 1.1 那次 4 路）。

### 1.3 受控复现：N=4，真网关，4 路全部挂死或报错 <!-- 边界：N=4 为受控复现样本，不代表其他并发规模 -->

用仓库 `pyengine` venv 起真网关（`gateway.exe run --port 47821`，临时数据目录，配置指向可用线路），
4 个独立 WS 连接、4 个独立 session、**同一毫秒级并发**发 `chat.send`。

| 成员 | 提交 | 服务端真正开始 | 结果 |
|---|---|---|---|
| #1 | 23:11:40.10 | 23:11:40.33 | 41.0 载入历史 → 46.8 路由改写 → **之后 0 日志，挂死** |
| #2 | 23:11:40.10 | 23:11:40.34 | 41.0 → 47.76 路由改写 → **之后 0 日志，挂死** |
| #3 | 23:11:40.11 | 23:11:40.35 | 41.1 → 47.74 路由改写 → **之后 0 日志，挂死** |
| #4 | 23:11:40.11 | **23:12:05.05（排队 24.7 s 后才跑）** | 05.8 发请求 → 07.66 上游 400 → `stream_error` 失败 |

客户端侧 4 个成员**收到的完全相同**：`accepted` → 每 30 s 一个 `tick` → 120 s 被 `1011` 断开，**没有任何错误帧或终态帧**。

另外：**23:11:47 → 23:12:05 之间（18 秒）整个网关日志零行**，连心跳和定价查询都没有。这段时间不是某个成员在等，
是整个进程没有产出任何日志。

---

## 2. 失败死在第几秒

**先否掉一个假设：不是「几百毫秒就死」的资源争抢。**

- 真实会话里，失败成员的结束时刻与发起时刻相差 **几十秒到 120 秒**（客户端 keepalive 超时），
  没有一条是「启动后 <1 s 就失败」。
- `turn_attempts` 全库只有 7 条，3 条 `partial`，`error_code` 全为空。
- 40 条失败的工具消息 `role='tool' AND tool_ok=0`，落库内容**只有 `[shell_exec]` / `[browser]` 这类工具名**，
  没有错误原文、没有耗时。这本身就是问题：失败被记成"发生过"，但无法归因。

受控复现里的死亡时刻：3 路 **>120 s 无终态**，1 路 **1.8 s 报错**。也就是说同一批里，
**报错的那个反而是唯一"正常"的**，其余的既不成功也不失败，只是消失。

---

## 3. 错误原文 Top（不做概括，按原文计）

日志仅覆盖本机现存文件（`debug.log` + 6 个本次复现的 gateway 日志）：

| 次数 | 错误原文 |
|---|---|
| 92 | `402`（含 `HTTP 402`、`code='402'`） |
| 291 | `No module named 'joblib'`（路由器依赖缺失，每次启动刷屏） |
| 20 | `Insufficient Balance`（`HTTP 402 ... Insufficient Balance`） |
| 15 | `Unknown provider 'trae'`（`ProviderBuildError`） |
| 8 | `stream_error` |
| 5 | `OpenAI stream error: SOLO business code 4001: We're sorry, the param is invalid. Please try with a valid param.` |
| 5 | `squilla_router.tier_provider_mismatch tier='c0' tier_provider='openrouter' active_provider='custom' model='deepseek/deepseek-v4-flash'` |
| 4 | `provider_request_too_large`（`context_window_tokens=8192`） |
| 2 | `turn_runner.error_persisted code='402'` |

关键一条：**`tier_provider_mismatch` 之后紧跟 `squilla_router.routed routed_model='deepseek/deepseek-v4-flash'`**——
本地路由器把用户配置的模型**改写成了一个上游不存在的 id**，然后才发请求，于是拿到 `4001 param is invalid`。

真实的 4 路复现里，改写发生在 #1/#2/#3 身上，它们的请求就在这一步之后消失了；
#4 晚 25 s 启动、确实把请求发了出去（30,829 字符 / 9,623 tokens），拿回 `4001`，2 秒内失败收尾。

---

## 4. 有没有「第一个起来之后其余才失败」的时间序证据

**有，而且比"失败"更强：其余的根本没起来。**

```
23:11:40.101  #1 sessions.send
23:11:40.103  #2 sessions.send
23:11:40.105  #3 sessions.send
23:11:40.106  #4 sessions.send
23:11:40.330  #1 in_flight_turns_total=1
23:11:40.339  #2 in_flight_turns_total=1
23:11:40.348  #3 in_flight_turns_total=1
              （#4 没有 in_flight 行）
23:11:41.002  #1 history_loaded
23:11:41.030  #2 history_loaded
23:11:41.059  #3 history_loaded
23:11:46.822  #1 tier_provider_mismatch
23:11:47.736  #3 tier_provider_mismatch → routed=deepseek/deepseek-v4-flash
23:11:47.760  #2 tier_provider_mismatch → routed=deepseek/deepseek-v4-flash
23:11:47–12:05  ← 18 秒全进程零日志
23:12:05.046  #4 in_flight_turns_total=1   ← 排队 24.7 s 才开始
23:12:05.834  #4 routed=deepseek/deepseek-v4-flash
23:12:07.666  #4 upstream 400 `SOLO business code 4001`
```

`#4` 的 `in_flight` 直到 `#1/#2/#3` 全部进入挂死之后才出现，这是明确的**串行化**证据：
先到的 3 个占住了通道，第 4 个在队列里等了 24.7 秒。

---

## 5. 机制判断（候选 + 各自证据强度）

**候选 A：请求被路由器改写成不存在的模型 id → 上游 400 / 静默挂死**（证据强度：强）
- 5 次 `tier_provider_mismatch` + `routed_model='deepseek/deepseek-v4-flash'` 原文；
- 上游返回 `SOLO business code 4001: the param is invalid`；
- 而用户配置的 `glm-5.3-flash` 在 47.012 行的 `provider.request_tool_surface` 里出现过——说明**原始配置是对的，是路由把它改坏的**。

**候选 B：全局串行 / 单飞阻塞，导致后到成员排队甚至饿死**（证据强度：中强）
- 18 秒全进程零日志 + `#4` 排队 24.7 s；
- 3 个成员在路由之后**永远停在 `history_appended` 之前**，没有 `provider.request_proof`；
- 代码侧确有并发闸门：`core/src/agent/budget_policy.rs:88` 默认 5、可 env 覆盖，
  `core/src/agent/tool_cycle.rs:643` 另有 `max_concurrent: 5` 的工具闸门——但这些是**工具级**，不能解释 18 秒全进程静默。
  更像是某处同步阻塞/全局锁把事件循环卡住。**这一条我只到"有强现象、未定位到具体代码行"的程度。**

**候选 C：子代理轮次预算被整批共享**（证据强度：中）
- `a5ief6rg` 原文「四个并行子任务全部耗尽 48 轮工具调用预算而中断」——四路同时见底，指向共享配额而非各自独立；
- 代码默认值在 `core/src/agent/subagent.rs:59-75`，上限 64，可通过 `MARGUERITE_SUBAGENT_TOOL_ROUNDS` 调整。
- 但全库只有这 1 个样本，无法做统计验证。

**候选 D：失败不外发，导致"其他都失败"看起来像随机死亡**（证据强度：强）
- 4 路复现里 3 路 120 秒零事件；
- `turn_runner.error_persisted` 只在 `#4` 出现，`#1/#2/#3` 连这条都没有；
- 前端只能按 keepalive 超时收场，用户看到的自然是"其他直接失败/没反应"。

---

## 6. 结论

1. **真实数据里能确认的并行批次只有 1 个（4 路 → 0 成功）**，加上 16 个 N=2 的同秒批次（9 全灭 / 3 只活一个 / 4 全活）。
   「只活一个」在 N=2 时占 19%，在 N=4 时是 0%。样本太少，**不足以支撑"必然只有一个能跑"的强断言**——
   能支撑的是"**N≥3 的并行批次在我查到的数据里从未成功过一次**"。
2. **失败不是死在第几百毫秒**，而是**静默挂到 120 秒被掐断**，或者被路由器改写模型后 2 秒内 400。
   所以不是"资源争抢导致初始化失败"，而是"**请求发出前就被改坏，发出后失败也不告诉你**"。
3. 最可能的机制排序：**A（路由改写模型 id，强）→ D（失败不外发，强）→ B（全局串行/阻塞，中强）→ C（轮次预算共享，中）**。
4. 直接可验证的下一步：把配置的模型 id 改成上游真实存在的（或关掉 `squilla_router` 的 tier 改写），
   再跑一次同样的 N=4——如果 4 路都能拿到 200，就证明 A 是主因、B 只是 A 的次生现象。
