# 模型路由 / 模型切换 / 推理思考 · 对标记录（2026-11-09）

> 目的：为 Marguerite 的三件事找可借鉴的**机制**，不是搬代码。许可证以 GitHub API 实测为准；
> 无 release tag 的项目 pin 到 commit。GPL/AGPL 项目只读设计，不引入代码（本表内无 GPL/AGPL）。

| 项目 | 地址 | 版本锚点 | 许可证 | 可借鉴 | 不照搬 |
|---|---|---|---|---|---|
| RouteLLM | https://github.com/lm-sys/RouteLLM | commit `0b64fdaf`（无 release tag） | Apache-2.0 | 按**难度**二选一（强/弱模型），校准一个成本阈值而非拍脑袋；路由决策要能和「省了多少钱」对账 | 它依赖偏好数据训练路由器；我们没有标注集，先做规则+任务分类，训练留到有数据后 |
| LiteLLM | https://github.com/BerriAI/litellm | tag `v1.108.3`，commit `d10de278` | MIT（`enterprise/` 目录另有商业许可） | 多 provider 归一为同一请求/响应；Router 的 `fallbacks`、`context_window_fallbacks`、retries、cooldown；**失败必须能说出用了哪个 deployment** | 不引入其 Python 代理层；只取「候选链 + 冷却 + 结果归属」语义 |
| claude-code-router | https://github.com/musistudio/claude-code-router | tag `v3.1.3`，commit `057abaa1` | MIT | 请求改写层（Anthropic↔OpenAI 字段映射）；按场景选模型（think/background/longContext）；「换模型但要保住工具与历史」的显式转换 | 不做全局代理劫持；我们的入口在网关内，转换放在 client 适配层 |
| OpenRouter | https://openrouter.ai/docs/features/provider-routing | 文档站（无 OSS 代码） | 服务/文档为专有许可（API 非开源） | `models` 备用数组 + `route: fallback`；按价格/延迟/吞吐排序；provider 级 order/allow/deny；对用户展示实际 provider | 不接第三方网关；只借「有序候选 + 可解释的落选原因」 |
| vLLM | https://github.com/vllm-project/vllm | tag `v0.33.0rc3`，commit `9ad00298` | Apache-2.0 | `--reasoning-parser`（`deepseek_r1`/`qwen3` 等）把不同家的思考字段统一成 `reasoning_content`；思考内容与正文分离 | 不在 Rust 侧跑推理；只借「统一思考字段 + 解析器按模型选择」 |
| SGLang | https://github.com/sgl-project/sglang | tag `v0.5.23`，commit `70468122` | Apache-2.0 | 同上：`--reasoning-parser`、流式思考增量、`reasoning_content` 与 `content` 分道 | 同上 |

## 对 Marguerite 的三条结论

1. **不同家参数不一样 → 用「声明 + 三态」而不是猜。**
   `capabilities_for_model_id` 已经是 `Supported/Unsupported/Unknown` 三态（`core/src/model/cap.rs:28`）。
   本次把「未声明 ≠ 不支持」写进工具面门禁：只有明确 `Unsupported` 才清空工具，
   `Unknown` 保持原样（`core/src/agent/runtime.rs` 的 `tools_allowed_for`）。
2. **失败怎么退 → 候选链必须留下「谁、为什么、降到谁」。**
   LiteLLM/OpenRouter 都把「实际使用的 deployment」作为一等结果；我们此前 `try_failover_chain`
   成功路径是裸 `return Ok`（`core/src/model/router.rs`），备用模型接住时日志和事件都看不见。
   本次加回合级 `FailoverSink` + `router_decision.failover[]` + `actual_model`，并打到 UI。
3. **思考字段统一 → 只认「显式档位 + 任务分层」，不把 `null` 当关闭。**
   vLLM/SGLang 的 parser 是「有思考内容就分离」；我们对应的是
   `ThinkingEffort` 五档 + `TaskKind` 分层。清除会话档位后是 `auto`（按任务重算），
   不是 `off`——避免「回退默认」被误解成「关掉思考」。

## 未借用（明确不做）

- RouteLLM 的偏好数据训练 / 成本阈值校准：无本地标注集，先不做假训练。
- OpenRouter 的第三方托管：产品约束是回环网关，不引入外部路由服务。
- 任何 GPL/AGPL 代码：本表无此类项目；后续若参考，仅记录设计，不复制实现。

## 附：mutation 反向验证里的一次「骗人的绿」（2026-11-10 补记）

第 3 项（思考档位一键回退）的 mutation 是删掉 `thinking_clear` 里的 `mirror_effort_to_db(&key, None)`
（`core/src/gateway/sessions.rs`）。**改坏之后用例第一次跑是绿的** —— 问题不在代码，在用例的锚点写错了：
没先建会话行，而 `set_reasoning_settings` 只 UPDATE 已存在的行，缺行时静默 bail，
于是断言落在空结果上「通过」。补成「先建行 → 断言库里是 `max` → clear → 断言库里是 `None`」才变红
（`left: Some("max") / right: None`）。

三点记在这里，供以后写 mutation 用例时对照：

1. **mutation 能证明「代码写错会被抓到」，不能证明「用例真的在测东西」。**
   空转的断言在 mutation 前后都绿，和「代码本来就对」在输出上完全同形 —— 红/绿区分不了「测到了」与「没测」。
2. **写下断言前先自问：这条断言如果不成立，失败信息里能不能读出它本来该看到的值。**
   本例第一次的失败信息是 `left: None / right: None`，「行不存在」与「真的清空了」在里面无法区分，
   等于零信息量；改成 `Some("max")` vs `None` 之后才具备判别力。
3. **凡涉及「库写入」的断言，先确认目标行存在。**
   UPDATE 型接口不建行、不报错、不返回受影响行数时，静默 bail 就是默认行为；
   `set_reasoning_settings` / `mirror_effort_to_db` 都属于这一类，断言前必须先造行。

本轮三个可对照的数字：

| 项 | 数值 |
|---|---|
| `cargo test -p marguerite-core --lib` | `5898 passed / 0 failed / 31 ignored`（191.94 s） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 warning |
| 修掉的崩溃 | `STATUS_STACK_OVERFLOW (0xC00000FD)`：2 MB libtest 线程栈 + `task_local` 嵌套 async 状态机；`failover::scope` 改为非 async 包装 + `Box::pin` 后消失 |

**限界**：`verify.sh --clean --all` 未跑，上面是 `--lib` + 定向前端的证据，不等于整体门禁；`2101092` 本身是红的。
