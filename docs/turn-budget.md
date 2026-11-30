# 单回合自适应预算（Turn Budget）

> 代码：`core/src/agent/turn_budget.rs`、`core/src/agent/{stream_loop,runtime}.rs`
> 前端：`webui/src/views/ChatView.vue`（本轮预算条）、`SystemMessage.vue`（继续执行）

## 1. 为什么不再用固定阈值

旧实现用「20 轮 / 40 万 token」这类死阈值。它有两个问题：

1. 一句话提问也可能挂满 20 步工具链（真机：214 秒、20 步、约 20 万 token、审批超时后继续重试）；
2. 长程任务跑到一半就被「步数到了」切断，而模型其实一直在推进。

现在的原则是：**基线分层 + 有进展就扩容 + 只对病态循环止损**。

## 2. 基线分层（步数 / 工具调用 / token）

| 档位 | 触发场景 | 基线步数 | 工具调用 | token 上限 |
|---|---|---|---|---|
| `Chat` | 问答 / 闲聊 / 未挂载工具 | 20 | 40 | 上下文窗口 × 60% |
| `Coding` | 常规编码 / 绑定工作区 / 拿不准 | 80 | 160 | 上下文窗口 × 60% |
| `LongRun` | 长程 / 复杂 / Bloom / 全谱 | 200 | 400 | 上下文窗口 × 60% |

判定输入：

- 运行时模式（`plan` / `agent` / `bloom` / `omni-transcend`）；
- 首轮意图（复用 `budget_policy::resolve` 的 Simple / Standard / Complex / Deep）；
- 是否挂载工具（无工具 → `Chat`）；
- 是否绑定真实项目工作区（绑定 → 至少 `Coding`）。

**拿不准时取中间档 `Coding`，不取最低档。**

工具调用默认按步数 × 2 推导；token 默认按「模型上下文窗口 × 60%」推导。窗口解析顺序（越具体越优先）：
`MARGUERITE_CONTEXT_WINDOW_TOKENS` 显式覆盖 → **当前会话台账里的 `contextWindow`**
（控制台会话级覆盖，1M 窗口走这里）→ `models.json` 里 active 档案的生效窗口 → 引擎默认 64K。
因此换成长上下文模型或在控制台调大窗口时预算自动跟着放大，不会被「60% × 64K」提前掐断。

## 3. 弹性扩容

- 用量达到当前额度的 **80%**（软上限）时评估「本轮有没有实际进展」：
  - 进展信号：成功的工具结果、命令成功、产生新文件、状态/计划推进、非空输出；
  - 有进展 → 自动扩容，每次 +1 个基线，最多到基线 **3 倍**；
  - 无进展 → 不扩容，只给模型一次「该收口」的系统提示。
- 到 3 倍仍不够且**有进展** → 终止并标记 `can_continue=true`；前端错误卡提供「继续执行」（重发本轮，上下文保留）。
- 病态循环（见 §4）直接终止，**不给**「继续执行」。

## 4. 只对病态循环止损

| 病态形态 | 判据 | 终止原因 |
|---|---|---|
| 同一工具 + 完全相同参数连续 3 次 | `detect_repeated_call(limit=3)` | `pathological_repeat` |
| 连续 3 轮工具调用零进展 | `max_idle_rounds`（默认 3） | `idle_rounds` |
| 连续 5 分钟无任何状态变化 | `no_progress_secs`（默认 300） | `no_progress` |
| 审批被拒/超时后重试同一命令 | `approval_blocked` 签名集合 | `approval_retry` |

绝对时长预算默认**关闭**（`MARGUERITE_TURN_MAX_SECS=0`）；慢模型不会被「总时长」误杀，只会被「长时间无状态变化」判定为停滞。

## 5. 配置项（全部可用 env 覆盖）

| env | 默认 | 说明 |
|---|---|---|
| `MARGUERITE_BUDGET_CHAT_STEPS` | 20 | Chat 档基线步数 |
| `MARGUERITE_BUDGET_CODING_STEPS` | 80 | Coding 档基线步数 |
| `MARGUERITE_BUDGET_LONG_STEPS` | 200 | LongRun 档基线步数 |
| `MARGUERITE_BUDGET_TOOL_CALL_FACTOR` | 2.0 | 工具调用 = 步数 × 该倍数 |
| `MARGUERITE_BUDGET_TOKEN_RATIO` | 0.60 | token 上限 = 上下文窗口 × 该比例 |
| `MARGUERITE_CONTEXT_WINDOW_TOKENS` | 跟随会话/档案 | 模型上下文窗口；未设时依次取会话台账 `contextWindow` → `models.json` active 档案生效窗口 → 65536 |
| `MARGUERITE_BUDGET_SOFT_RATIO` | 0.80 | 软上限（达到后评估扩容） |
| `MARGUERITE_BUDGET_MAX_EXPANSIONS` | 2 | 最多扩容次数（2 → 3 倍） |
| `MARGUERITE_TURN_NO_PROGRESS_SECS` | 300 | 无进展停滞检测秒数（0 关闭） |
| `MARGUERITE_TURN_MAX_IDLE_ROUNDS` | 3 | 连续空转轮数（0 关闭） |
| `MARGUERITE_TURN_MAX_STEPS` | 未设 | 绝对覆盖步数；设了即关闭扩容 |
| `MARGUERITE_TURN_MAX_TOOL_CALLS` | 未设 | 绝对覆盖工具调用；设了即关闭扩容 |
| `MARGUERITE_TURN_MAX_TOKENS` | 未设 | 绝对覆盖 token；设了即关闭扩容 |
| `MARGUERITE_TURN_MAX_SECS` | 0 | 绝对时长；0 = 关闭 |
| `MARGUERITE_SELF_EVOLUTION` | 开 | `off/0/false/no` 关闭回合外经验抽取 |

> 绝对覆盖（`MARGUERITE_TURN_MAX_*`）与弹性扩容互斥：显式设值意味着「就要卡死在这个数」，运维/测试用；日常不要设。

## 6. 前端可见性

- 后端每轮 / 每次扩容下发 `session.event.status`（`kind=budget.update`），字段包含
  `steps_used/steps_limit/remaining_steps`、`tool_calls_used/limit`、`tokens_used/limit`、
  `expansions/max_expansions`。
- ChatView 顶部显示「本轮预算：已用 / 剩余 / token / 扩容次数」，接近软上限切 warn 色。
- 终止时错误帧带 `code=budget_exhausted`、`budget.kind`、可读 `reason`、`budget.can_continue`；
  可继续的额度类终止把错误卡按钮显示为「继续执行」，病态循环仍显示普通「重试」。

## 7. 回合外自进化成本

`RealEngine` 每轮结束会异步跑一次「经验抽取」LLM 调用（`tui/workbench/mod.rs::extract_experiences`）。
它是**回合外**成本：用户看不到，也不计入本回合 token。三道护栏：

1. `memory.auto_capture_enabled`（配置，默认开）；
2. `MARGUERITE_SELF_EVOLUTION=off`（env 总开关）；
3. 自省型直答 / 短回合直接跳过；输入截断到首尾各 1500 字符（`MAX_EXTRACT_INPUT_CHARS=3000`）。

## 8. 桌面端重建与替换（Windows）

> 只在发布/本机验证时执行；替换前必须备份。

```powershell
# 1) 重建前端（含自适应预算条 / 继续执行按钮）
cd webui
npm run build            # 内含 typecheck + vite build + dist 校验
cd ..

# 2) 重建桌面壳（debug 或 release 均可；debug 更快）
cargo build -p marguerite-gui            # 产物 target\debug\marguerite-gui.exe
# 或：cargo build -p marguerite-gui --release

# 3) 备份安装目录（时间戳后缀，便于回滚）
$root = "$env:LOCALAPPDATA\Marguerite"
$ts = Get-Date -Format 'yyyyMMdd-HHmmss'
Copy-Item "$root\marguerite-gui.exe" "$root\marguerite-gui.exe.bak-$ts"
Copy-Item "$root\webui\dist" "$root\webui\dist.bak-$ts" -Recurse

# 4) 替换二进制与前端产物
Copy-Item "target\debug\marguerite-gui.exe" "$root\marguerite-gui.exe" -Force
Copy-Item "webui\dist\*" "$root\webui\dist\" -Recurse -Force

# 5) 启动并验证（自省直答应 0 步 / 0 token）
Start-Process "$root\marguerite-gui.exe"
# 浏览器打开 http://127.0.0.1:18790/control/chat
```

验证点：

- 问「请用一句话介绍你自己，并说明你当前使用的模型名称」→ 直答，正文含当前配置模型名；
- 任务回合顶部出现「本轮预算」条；
- 长任务在接近软上限时有进展会自动扩容（事件流里出现 `budget.update`，`expansions` 递增）。
