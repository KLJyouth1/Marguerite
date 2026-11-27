# Marguerite 多租户工作台 · 质量守恒 Harness 架构设计

> 设计台账：2026-11-06 · Marguerite v0.2.22 · 轨道=**新建**（含局部重构收口） · 关键决策 **10** 项 · 未知区 **10** 项 · 独立评审 **通过 6 / 存疑 3 项已回修（一轮）/ 证据不足 1 项（ρ 待标定）**

> **交付状态（诚实线）**：U2 的「省 token 且产出质量提高」**在线闭环需一次实测标定方可启用**。本轮交付的是不可绕过的守卫骨架、可执行数据契约、离线基线规格，以及 `CalibrationState::Uncalibrated` 使**自动复用默认关闭**的保守默认；**不声称已经做到省钱 + 提质**。见 §1.3、§15、§19。
>
> **修订权威**：§19 是独立评审后的一轮回修裁决，与前文冲突处以 §19 为准；§20 为用户追加的未来规划登记。

> 参考架构图、参考架构图文字流程图与全部接口签名均放在下方代码块内；正文不含模板占位符。

> **证据更正（2026-11-06 23:05，本轮续做）**：本文 §2 曾写「仓库确无任何多租户代码」，该结论**只在 Rust `core/` 层成立** —— 侦察漏扫了 `server/`：那里已有 FastAPI（`server/app/main.py`）、`server/db/schema.sql`、`server/app/auth.py`、`server/scripts/migrate.py` 与 `server/tests/multitenant/`。因此登录 / 支付 / 配额应**复用既有 FastAPI 扩展**，而非「从零建」。本文的 I1–I4 质量守恒约束、经济性三视角与决策台账仍然有效；部署拓扑的「从零建」措辞与租户表结构以 `docs/audit/2026-11-06-multitenant-design-convergence.md` 为准（该文登记了配套 `multitenant-v1.sql` 与并行会话 `docs/design/multitenant/00–08` 的双实现冲突及归属建议，待主控裁决，本轮不合并）。
>
> **本轮续做增量**：离线基线三元组已四侧同步落盘、`prompt_cache_audit` 接线声明漂移已修复并加对账守卫、测量缺口统一登记。见 `docs/design/2026-11-06-wiring-and-calibration-increment.md` 与 `docs/audit/2026-11-06-measurement-gap-register.md`。

---

## 0. 权威基线变更（用户拍板，高于设计稿）

### 0.1 被 supersede 的原文

`docs/design/session-asset-architecture.md` 第 13 行：

> 官网只消费公开投影；不据此新增公开页面，也不把静态 JSON 当成有登录、支付或订单能力的后端。

同文第 166 行：

> 状态：规划中 / 未落地；当前无支付通道。

**2026-11-06 用户明确拍板**：把 Marguerite 从「单机桌面 + 静态官网」扩展成**带登录 / 支付 / 配额的多租户后端**。这两句是**内部设计稿的边界约束，不是产品定律**；用户决策优先级更高，故登记为 supersede。

处理方式（不抹历史）：原文件保留全部原文，仅在头部追加一段 supersede 指针；本文件 §0 是新的权威入口。上一轮 `docs/design/2026-11-06-decision-reuse-refactor.md` 中把该红线当作「架构冲突、本轮不实施」的结论，随本次拍板一并失效，已在 §18 决策台账 D1 标注。

### 0.2 用户已确认的决策（不可推翻）

| 编号 | 决策 | 来源 |
|---|---|---|
| U1 | 扩展为带登录 / 支付 / 配额的多租户后端 | 本轮用户明确拍板 |
| U2 | HarnessMM 硬条件：**省 token，但不能省必要的任务部署、不能省任务执行效果，产出质量相反还要提高** | 本轮用户明确拍板 |
| U3 | 守正创新：在正确基础上创造前所未有方案，不盲从既有范式，严格遵循第一性原理；融入 5 Why 等创新创业方法论 | 历史会话，用户确认 |

### 0.3 默认假设（skill 建议，可推翻）

| 编号 | 假设 | 若推翻的代价 |
|---|---|---|
| A1 | 部署拓扑 = **本地优先 + 云端控制面混合**，不是纯 SaaS、不是纯单机 | 改 §2 与 §8.1 全部接口 |
| A2 | 支付只做**抽象契约 + 幂等账本 + 回调状态机**，不绑定具体 PSP 与渠道 | 需补渠道适配层，不改核心账本 |
| A3 | 隔离粒度 = tenant → workspace → user 三层，`tenant_id` 全链路必传、缺失即拒 | 改 §9.1 与 DDL 主键 |
| A4 | 身份 = OIDC 兼容 + 桌面端 Device Code；本地 `gateway/auth.rs` 复用为鉴权原语 | 改 §8.1 路由契约 |
| A5 | 计费单位 = **Actor token 预算**与**验证预算**双账本，缓存命中不计费但必须留质量凭证 | 改 §10 配置与 DDL 视图 |
| A6 | 验证预算系数 ρ 默认 30%（basis point 计），待实测标定 | 只改配置，不改代码 |

### 0.4 并行会话声明

本轮工作期间，另一会话正在写同主题的 `docs/design/2026-11-06-harnessmm-integration-plan.md` 与 `docs/design/harnessmm/`。本设计**不覆盖、不合并、不引用**其半成品路径；所有本轮产物使用独立命名。交集在 §15 未知区第 6 项登记，待收口时由主控裁决。

---

## 1. 需求规格

### 1.1 目标与非目标

**目标**：在不牺牲本地桌面可用性的前提下，引入可仲裁的身份 / 权益 / 配额 / 质量凭证；把 U2 的硬条件从口号变成**数据库 CHECK 约束 + Rust 判定 + 静态守卫 + 合成基准**四重可执行不变量。

**非目标（本轮不做，明确划线）**：

1. 不接真实 PSP、不产生真实订单结算（只给契约与账本）。
2. 不新增生产官网页面、不改导航计数（只交付独立原型页 `prototypes/console.prototype.html`）。理由：并行会话正在改官网且门禁断言已漂移，改生产页会造成互相踩踏。
3. 不接线 `core/src/model/prompt_cache_audit.rs` 运行时。上一轮独立评审已裁定「下一轮 P0 第一件事必须是它」，本轮不抢跑、也不再延后，见 §18 D10。
4. 不实现公共 EDG 社区库与 SSR 赛马流水线（依赖 P2 验证能力）。

### 1.2 5 Why：为什么「省 token」和「质量提高」看似矛盾

| 层 | 问 | 答（带证据） |
|---|---|---|
| Why 1 | 为什么要省 token？ | 长任务成本与首字节延迟；Marguerite 已有 `BloomDecisionCache::saved_prompt_tokens` 在记账 |
| Why 2 | 为什么不能直接复用已推理的决策？ | 状态漂移。TVCache（arXiv:2602.10986）证明前置轨迹不对齐时同参数工具结果会完全不同；上轮核查已指出它是 RL 后训练场景，机制可迁、场景不可照搬 |
| Why 3 | 复用为什么会伤质量？ | HarnessMM（arXiv:2610.28123）自报 MBPP × Codex 成功率 **91.83% → 90.66%（下降）**，且 certificate 明确「不证明语义正确」。省下的正是「针对当前证据重新适配」的那段推理 |
| Why 4 | 为什么现有方案会接受这个代价？ | 因为它把 **Actor Token 下降**设成目标函数。87.93% 只在 DeepSeek Harness × HumanEval 一格成立，Codex 同基准 29.54%，不可当通用宣称 |
| Why 5 | 根因是什么？ | **优化目标设错了**：token 是预算，不是目的。目的是任务成功 × 产出质量 × 部署完整度 |

### 1.3 第一性原理重述与三条不变量

令 `U = 任务成功率 × 产出质量 × 部署完整度`，`B = token 预算`。用户的硬条件等价于：

```
最大化 B 的节省量
约束一：U 不下降（且要上升）
约束二：部署类副作用动作必须真实执行
```

这是**带硬约束的优化**，不是多目标加权求和。魔鬼代言人反例：若用加权和，「省 90% token 换产出质量降 1%」仍会被判为更优 —— 直接违背 U2。故必须写成不可交易的硬约束。

唯一可行路径：**把省下的预算再投资到验证**。VeriCache（arXiv:2605.17613，Chicago / Tensormesh / MSR，2026-05-17）是一个**类比，不是同一范式**：它用有损 KV 压缩做 draft、以全量 KV 作**确定性 golden reference** 做绝对 verifier，从而在推理服务层拿到输出逐 bit 一致与最高 4 倍吞吐。原文 *"Speed is useless if the output is wrong"*、*"the draft is allowed to be lossy, provided the verifier is absolute"*。

**迁移边界（独立评审问题 1，必须显式写出）**：VeriCache 的「绝对」成立，前提是**存在确定性的全量 KV 作 golden**；Marguerite 复用决策**没有 golden**，独立模型裁判只能给概率性结论加回归集，**不能保证与原生推理逐 bit 或语义等价**。因此「逐 bit 一致」不得用于本设计背书。可迁移的只有结构：**决策复用 = draft，验收 = 权威，验收不过即回退原生推理**。

| 不变量 | 表述 | 落地位置 |
|---|---|---|
| **I1 部署不可跳过** | `SideEffectClass::Provisioning` 永不复用；每次真实执行 + 冒烟通过 | `tool_cache.rs` 既有「写/发/删/建不入缓存」升格；DDL `deployment_actions` CHECK；Rust `is_skippable` |
| **I2 质量守恒（可判定形式）** | `Q(reuse) ≥ quality_floor_bp` 且回归集通过、冒烟通过、部署真实执行、verifier 置信达标，才允许 bypass | `quality_receipts` CHECK；Rust `evaluate_reuse`；`quality_floor_bp` 由离线基线显式下发 |
| **I3 节省再投资** | `verification_budget = saved_tokens × ρ` 是**上限而非运行常量**；在线常规验收必须由**结构性便宜于**被跳过 Actor 推理的确定性验证（schema / 回归断言 / 冒烟 / 哈希）承担，独立模型裁判只做离线标定与低频抽样仲裁、成本走离线预算 | `quota_ledger` 双账本；Rust `verification_budget` / `evaluate_with_calibration` |

**ρ 未标定的诚实处理**：`ρ = 30%` 在四份依据材料中**无任何对照条目**，判为「证据不足（知识库无对照物）」。更关键的是量级反例：VeriCache 的省来自 verifier 结构性便宜（KV 批量校验），而**独立模型 verifier 是另一次完整 LLM 推理，并不比被跳过的 Actor 调用便宜**。若把 30% 当运行值，要么验收被预算卡死、复用退回 Actor（机制空转），要么 ρ 被迫抬向 100% 令净节省趋零 —— 两者都违背 U2。故**标定前自动复用默认关闭**：`CalibrationState::Uncalibrated` 一律 `RecommendOnly`（`quality_gate.rs::evaluate_with_calibration`，并由 `check_quality_gate.py` 守卫）。上线前须实测确定性 verifier 的 token / 延迟量级、离线建立 `quality_floor_bp` 与回归集、给出 ρ 与 `saved_tokens` 的实测量级对照，并附标定报告后才可切 `Calibrated`。

**「质量提高」的可度量定义（评审问题 2 回修）**：`ΔQ = Q(reuse) − Q(actor)` 是**离线双轨对照的统计量**，不是在线逐次证明 —— 复用当次已 bypass Actor，`Q(actor)` 是反事实、不可直接观测。

- `actor_q_bp` 的**产生者**：由独立 verifier 对**离线真实 LLM 双轨对照轨迹**中的真实 Actor 产出打分，绑定 `baseline_receipt_id`；**严禁由执行者或 Actor 自评产生**（production-checklist V 层「生成者不得兼任评估者」、E 层「模型自评禁止」）。**离线合成轨迹仅作判据演示**：其产出一律是 E1，必须标 `provenance=synthetic`，不得标 `measured`、不得进入 `Calibrated`（2026-11-06 独立评审回修，见 `docs/audit/2026-11-06-measurement-gap-register.md` §2 E2 硬规则）。
- `ΔQ ≥ 0` 标注为**离线统计保证**；`ΔQ > 0` 来源是确定性验证拦下的缺陷与回归集覆盖，不是「又跑了一次模型」。禁止把「token 下降」单独当成功指标。

### 1.4 竞品更新日志截图逐条对照（守正创新，不抄范式）

来源：用户 2026-11-06 附图（某 AI IDE 工作台更新日志：新增功能 / 体验优化 / 问题修复三组）。下表只做**底座缺口反推**，不臆断产品名、不复制页面。

| 截图条目（含限定词） | 背后必需的底座能力 | Marguerite 本轮给什么 | 差异化（不盲从） |
|---|---|---|---|
| 首次启动完成登录、迁移 IDE 配置与快捷键、示例灵感快速开始 | 身份 + 配置同步 | Device Code 登录 + 租户级配置投影 | 迁移**不上传原始凭据**；凭据绝不进执行环境 |
| 模型选择器独立开关切换 Auto 模式，暂无可用手动模型时说明原因 | 路由可解释性 | 分档路由 + 降级理由回执 | 理由写进质量回执，不是一次性 toast |
| 排队消息作为并行子任务发送（灰度中） | 编排并发 + 功能开关 | `entitlements.rollout_pct` + 有界并行池 | 并发预算与验证预算联动，超额先砍并发不砍 verifier |
| 独立面板查看子任务状态 / 详情 / 执行进度（灰度中） | 可观测性 | 质量回执面板（verifier 结论 + 冒烟 + ΔQ） | 展示「**为什么允许复用**」，不只是进度条 |
| 首次安装插件后在个人助理会话中查看能力与使用指引（灰度中） | 能力注册表投影 | 能力与 `guard_schema` 一起下发 | 声明即守卫元数据，不是营销文案 |
| 【仅企业版】「我的空间」访问飞书内容标签页（灰度中） | 租户隔离 + 企业版权益 | RLS tenant 隔离 + entitlements | 隔离写进 **SQL 策略**，不是 UI 隐藏 |
| 命令执行卡片折叠突出目的 / 展开集中展示停止、后台、复制、终端 | 交互密度 | 复用既有组件，不重做 | 折叠态强制显示「该动作是否**真实执行**」（I1 可视化） |
| 流式 Markdown 的 LaTeX 与代码块解析、长回复渲染效率 | 产出保真 | 纳入 Q 的「产出校验器评分」分量 | 渲染缺陷算质量缺陷，算进 ΔQ |
| 远程 SSH / HTTP MCP 连接恢复、失效安全取消并重建 | 会话恢复 ≠ 外部行动恢复 | 幂等键 + 状态查询 + 重连后**重跑 verifier** | 恢复后旧质量凭证一律失效（版本绑定） |
| Hooks 配置入口、创建失败给明确提示 | L 层钩子 | 复用 `harness/hooks.rs` | 失败作为观察回喂，禁止吞异常 |
| 问题修复 6 条：Windows 图片路径信息丢失、已移交会话仍出现在列表、恢复历史会话环境识别不准、IM 回传错会话、Linux 浮动输入窗空白、远程 Agent 头像路径 / 缓存写入失败 | **身份、路径、状态归属** | `tenant_id` 全链路必传、缺失即拒 | 六条全是「归属丢失」类缺陷；多租户会把这类缺陷放大成**串户**，故本轮把归属设为刚性字段 |

**结论**：截图里值得学的是它暴露的底座缺口，不是它的页面。Marguerite 的差异化命题是「**每一次省钱都要出示质量凭证**」——竞品把灰度、企业版、子任务当成功能开关，本设计把它们变成可审计的隔离与验收契约。

---

## 2. 架构范式 P

P 是开放多维决策集，本轮六个正交子维度：

| 子维度 | 决策 | 依据 |
|---|---|---|
| 扩展方式 | 插件化 + 契约层可替换（不绑定具体框架，铁律 3） | 上轮 `harness/mod.rs` 开篇「复用既有模块，不另起一套平行体系」 |
| 配置方式 | 声明式 JSON Schema + 数据库 entitlements | §10 配置格式；灰度要可审计 |
| **部署拓扑** | **本地优先 + 云端控制面（hybrid control plane）** | 见下方第一性推演 |
| 编排模式 | 单循环 + 独立模型裁判；仅 SSR 赛马用扇出-扇入 | h-framework 决策卡第 1 步「能替代即单 Agent」 |
| 隔离粒度 | tenant → workspace → user；`tenant_id` 全链路必传 | 截图问题修复 6 条反推 |
| 信任边界 | 凭证绝不进执行环境；付费权益只控制云端资源，不锁本地核心执行 | production-checklist T 层 |

**部署拓扑的第一性推演**：桌面端必须离线可用（体感硬约束），但登录 / 支付 / 配额 / 公共资产必须可仲裁（不可伪造）。把「可仲裁」的部分上云、「执行」的部分留本地，是**在「结算不可伪造」意义上成立**的切分；额度执行与离线冲突仲裁另见 §15 第 5、8 项，**不宣称「唯一」**。

- **断网**：本地照常跑完整 Agent 能力；质量闸门降级为**确定性规则 verifier**（验证强度阶梯第一档），此时判定为 `RecommendOnly`（仅案例推荐，**不自动 bypass**，原生推理照常执行）；配额本地 append-only 记账、联网后幂等对账。**断网不放宽 I1 / I2 / I3**，也不会为了继续省钱而放宽验收。
- **不把本地能力上锁**：付费权益只控制云端资源（公共库、并发上限、模型档位、活动配额）。否则离线即残废，且本地会被逆向绕过，既伤体感又制造假安全。
- **配额不可离线伪造**：本地账本只记事实，结算以云端幂等回调为准；冲突走 §15 未知区第 5 项的显式策略，不静默吞。

**商业可行性反例（独立评审问题 3；U1 不推翻，只正面回应）**：本地核心执行必然免费且无法设限，而最省 token 的资产（前缀字节稳定、append-only、决策复用守卫、尚未接线的 `prompt_cache_audit`）**全在本地**。若付费只覆盖公共库 / 并发上限 / 模型档位，免费用户装桌面端即得完整本地 Agent 能力，付费转化缺不可替代锚点。

正面回应：**本地全功能是获客漏斗，不是付费墙**；付费价值锚点必须是**不可本地逆向**的能力 —— 云端模型档位与算力、有界并发与队列优先级、团队协作 / 租户级审计与合规凭证、公共资产与赛马验证、活动配额与结算可信度。另需显式定义两件事：断网时「照常跑完整 Agent 能力」的推理算力来源、过期 entitlement 的吊销窗口；在定义完成前，§15 第 5、8 项保持未知区，不静默沿用旧权益。

---

## 3. 技术栈选型

| 层 | 选型（具体、真实） | 理由 / 可替换点 |
|---|---|---|
| 云端控制面 | Rust + `axum` 0.7 + `sqlx` 0.7 + PostgreSQL 16 + `jsonwebtoken` 9 | 均为真实存在的 crate / 版本；本文件只定义**本项目自有接口签名**，不虚构框架 API |
| 租户隔离 | PostgreSQL `ROW LEVEL SECURITY` + 每请求 `SET LOCAL app.tenant_id`（来自已验签 JWT claim） | DDL 文件尾注释给出完整等价策略；SQLite 版用应用层强制 |
| 本地持久层 | 现有 `core/` Rust + SQLite（`rusqlite`）；复用 `gateway/auth.rs` 鉴权原语 | 离线记账、恢复、对账 |
| 质量闸门 | `core/src/harness/quality_gate.rs`，**零外部依赖**，`rustc --test` 可单文件直编 | 绕开并发 cargo target 锁；跨语言可对照 |
| 数据契约 | `docs/design/multitenant-v1.sql` + `docs/design/quality-receipt-v1.schema.json` | 本轮真在内存 SQLite 建表并写入验证 |
| 前端 | `webui/` Vue 3 既有；本轮只加独立原型页，不接生产路由 | 避免与并行会话冲突 |

**选型对照（含被否决项）**：

| 方案 | 身份 / RLS / 配额 | 可移植性 | 裁决 |
|---|---|---|---|
| 自建 Rust + Postgres | 完全可控，RLS 原生 | 高（契约层可换实现） | **默认采纳**（A1） |
| 托管 BaaS（对标 Supabase 类：Auth + DB + RLS + Storage） | 开箱即用 | 中（契约层可移植，但绑定平台运维） | 列为**可替换实现**，用户问选型时推荐评估；不写死进代码 |
| 纯静态 JSON 投影 | 无身份、无支付、不可仲裁 | — | **被 U1 明确否决**（原红线） |

---

## 4. 六层设计

### 4.1 E 执行循环 — draft / verifier 双轨

单循环内两轨对照：候选复用动作只是 **draft**，独立 verifier 出 **权威结论**。终止条件取验证强度阶梯最高可行级：确定性规则 > 独立模型裁判（独立上下文、不看执行者推理、显式标准、迭代预算）> 模型自评（**禁止**，等于循环论证）。

防跑飞三道保险：轮数上限 + token 预算 + 每节点超时；墙钟预算与并行度上限单列（与防跑飞是两件事）。错误必须作为观察结果回喂，禁止吞异常；分类为瞬时 / 模型 / 永久 / 资源四路。**打转检测**：连续 N 次相同工具名 + 参数指纹打断，不靠轮次跑完才发现。

### 4.2 T 工具注册 — 副作用分级

固定管线与动态 function-calling 不混用；组件可插拔 = 依赖注入。**注册 ≠ 披露 ≠ 授权**。新增 `SideEffectClass` 三档：

| 档 | 例子 | 可否复用 |
|---|---|---|
| `Provisioning` | 部署、创建资源、写文件、发消息、删除、建会话 | **永不**（I1），且必须真实执行 + 冒烟通过 |
| `Execution` | 有副作用但幂等的执行动作 | 仅在幂等键 + 状态查询齐备时按 I2 判定 |
| `ReadOnly` | 查询、渲染、模板、只读分析 | 可走 I2 / I3 |

`tool_cache.rs` 既有白名单方向是安全的：漏判只是「少缓存、变慢」，绝不会把写操作缓存成假结果。凭证走受控入口注入，**绝不进执行环境**。

### 4.3 C 上下文管理 — 前缀稳定与失效预算

复用 `core/src/agent/prefix_scope.rs::stable_prefix_key`：仅 System 段、逐字节稳定、序列化与工具披露顺序确定。易变内容（质量回执、配额计数、当前观测）**一律下沉到可变尾部**，绝不进稳定前缀，否则每次复用都会打穿前缀缓存、把省下的 token 又吐回去。

重写动作有失效预算：一轮最多一次全量重写，粒度按段；昂贵且确定的中间结果可复用但绑定失效条件。上轮核查的 ContextRender（arXiv:2609.37743）关键点是**保留被省略结果供后续取回而非永久丢弃**，与已有 `context/spool.rs` 一致，本轮不新造压缩器。

### 4.4 S 状态存储 — 多租户账本与恢复

`docs/design/multitenant-v1.sql` 定义 tenants / identities / auth_sessions / subscriptions / entitlements / quota_ledger / deployment_actions / quality_receipts / reuse_audit 九表。写操作全部经过治理，Agent 不能直接改账本；`quota_ledger` 与 `quality_receipts` 由触发器强制 append-only。并发写走单写 + WAL。

**会话恢复 ≠ 外部行动恢复**：重新加载进度不能证明一个超时请求没成功。外部副作用必须带幂等键 + 状态查询 + 恢复策略；恢复后**旧质量凭证一律失效**，重跑 verifier（截图 SSH / MCP 恢复条目反推）。

**证据版本绑定**：一条 `VerifiedReuse` 只对被验证的那组 `guard_version` + `tool_versions_hash` + `model_version` 成立，任一变更即失效。

### 4.5 L 生命周期钩子 — 真实挂点

`core/src/harness/hooks.rs` 已有 `PreToolCall` / `register_fn` / `HookDecision::Abort`，这就是 CCS 回调替换的**真实挂点**，不需要虚构 API。本轮新增规格：`PostVerify` 挂点在 verifier 出结论后写质量回执；`PreToolCall` 对 `Provisioning` 强制 `executed = 1`，任何试图把部署标记为复用的分支直接 Abort。

### 4.6 V 评估接口 — 评估者分离

verifier **分两层**，两层都禁止执行者自评：

- **在线常规层**：确定性规则验证（schema / 回归断言 / 冒烟 / 格式 / 哈希），结构性便宜、可逐次执行，是 `verification_budget` 主要覆盖的开销。
- **离线标定与低频仲裁层**：独立上下文的独立模型裁判，看不到执行者推理过程，只拿产出 + 显式评分标准 + 回归集，迭代预算最多一轮复验（超限回退 Actor）；其成本**由离线预算承担**，不进入每次复用的 `verification_budget`。

`Q` 四分量：验收通过率、部署冒烟通过率、回归集通过率、产出校验器评分；各分量以 basis point 计，合成**离线统计量** `ΔQ`。`actor_q_bp` 由该独立裁判对离线对照轨迹中的真实 Actor 产出打分产生，绑定 `baseline_receipt_id`；在线复用当次无 Actor 产出，故在线判定改用 `quality_floor_bp` 下界（§1.3）。badcase 回流进回归门禁；主观类任务无 ground truth 时，只覆盖客观分量，其余进 §15 未知区，不假装能自动评分。

---

## 5. 模型组合与任务分派

| 任务 | 档位 | 用途 | 升级 / 回退条件 |
|---|---|---|---|
| 守卫哈希、配额结算、幂等校验、DDL 约束 | **确定性规则（不调模型）** | 零成本、零语义风险 | 不适用 |
| 复用准入验收 | 独立中档模型（第二档裁判） | 产出质量评分 + 回归集 | 置信度低于阈值 → `RejectToActor`；连续 N 次回退 → 淘汰该节点 |
| 常规执行 | 现有主力档，复用 `core/src/model/router.rs` | 原生 Actor 推理 | 分档失败 → 升级强推理档 |
| 新证据 / 守卫不通过 / 版本漂移 | 原生 Actor 推理 | 兜底，禁止强行复用 | — |
| SSR 赛马（P2，本轮不实现） | 有界并行池 | 多版 Harness 配置对跑 | 固定算力预算，超预算淘汰劣化版 |

**成本核算**：级联升级率监控是分档失败信号；升级率过高就回查本表，而不是加预算。**前缀稳定**与命中率观测按 §4.3，只看「花了多少」会漏掉「本可不重算的那部分」。

**模型组合**的成本账与 I3 联动：verifier 的成本从 `verification_budget = saved_tokens × ρ` 支出，不挤占 Actor 预算；`verification_spent` 超预算由 DDL CHECK 拒绝，防止「为了质量无限加验证」把节省吃光。

---

## 6. 多 Agent 编排（若适用）

按 h-framework 决策卡逐步：

1. **真的需要吗？** 任务是否可拆、子任务是否独立、并行收益是否大于协调成本？verifier 需要的是**独立上下文**，不是独立子 Agent；用「单循环 + 独立模型裁判」即可满足，故**本轮不引入多 Agent 编排**。
2. **拓扑**：仅 P2 的 SSR 赛马用扇出-扇入，其余串行。
3. **委派契约**：交付物 = 质量回执；允许读 = 产出 + 回归集 + 显式标准；依据版本 = `guard_version` / `tool_versions_hash` / `model_version`；失败如实报告，不得自评「没问题」。
4. **隔离边界**：隔离上下文 ≠ 隔离权限；租户隔离由 RLS 保证，不由编排层保证。
5. **模型档位**：见 §5。
6. **熔断**：超时、重试上限、无界扇出限制；单点失败降级为 `RejectToActor`。
7. **反模式自查**：共享可变状态、无界扇出、过度分解、子 Agent 结论未经核验直接采信 —— 逐条禁止。

委派结论的采信规则：verifier 返回「通过」只是一项待采用的结论，必须结合它实际检查的对象、范围与证据判断。

---

## 7. 模块 / 目录结构（代码骨架）

```
core/src/harness/
├── mod.rs                     # 追加 pub mod quality_gate;
├── decision_guard.rs          # 上轮既有：GuardSpec / verify_guard / 命中口径
├── quality_gate.rs            # 本轮新增：I1/I2/I3 判定 + 反例单测（零外部依赖）
└── hooks.rs                   # 既有：PreToolCall / register_fn / HookDecision::Abort

docs/design/
├── 2026-11-06-multitenant-quality-harness.md   # 本文件
├── multitenant-v1.sql                          # SQLite 可执行 DDL + PG RLS 注释
├── quality-receipt-v1.schema.json              # 回执 / 预算 JSON Schema
└── session-asset-architecture.md              # 追加 supersede 指针

scripts/
├── check_quality_gate.py                       # 静态守卫：禁止摘 verifier
└── bench/quality_reuse_bench.py                # 合成轨迹基准

prototypes/console.prototype.html                  # 独立原型页，不进主站导航
```

---

## 8. 关键接口签名

### 8.1 数据源接口

控制面 HTTP 契约（本项自有接口，非虚构框架 API）。所有请求必须携带已验签 JWT 的 `tenant_id` claim；缺失或与被访问资源不一致即 403，不静默回落默认租户。

```
POST /v1/auth/device/code     -> DeviceCodeChallenge
POST /v1/auth/device/verify   -> AuthSession
GET  /v1/entitlements         -> EntitlementSet
POST /v1/quota/settle         -> QuotaSettlement        // 幂等键 entry_id
POST /v1/quality/receipts     -> QualityReceiptAck      // append-only
POST /v1/pay/callback         -> PaymentCallbackAck     // 幂等，状态机 created/settled/...
GET  /v1/reuse/audit          -> ReuseAuditPage
```

Rust 侧数据源签名：

```rust
pub trait TenantStore {
    fn tenant_of(&self, subject: &str) -> Option<TenantId>;
    fn entitlement(&self, tenant: &TenantId, feature: &str) -> Entitlement;
    fn append_quota(&self, entry: &QuotaLedgerEntry) -> Result<(), StoreError>;
    fn append_receipt(&self, receipt: &QualityReceipt) -> Result<(), StoreError>;
}
```

### 8.2 工具接口

```rust
pub enum SideEffectClass { Provisioning, Execution, ReadOnly }

pub fn is_skippable(class: SideEffectClass) -> bool;   // Provisioning 恒 false

pub fn evaluate_reuse(
    guard: &GuardSpec,
    receipt: &QualityReceipt,
    budget: &VerificationBudget,
) -> ReuseVerdict;

pub fn verification_budget(saved_tokens: u64, rho_bp: u16) -> u64;

pub fn quality_delta(actor_bp: i32, reuse_bp: i32) -> i32;
```

### 8.3 钩子接口

```rust
pub fn install_quality_hooks(runner: &mut HookRunner) -> Result<(), HookError>;

// PreToolCall: Provisioning -> 强制 executed=1，标记 reused 即 Abort
// PostVerify : 写 QualityReceipt（append-only），失败作为观察回喂
```

---

## 9. 核心数据结构

### 9.1 状态结构

| 结构 | 字段 | 类型 | 含义 |
|---|---|---|---|
| `TenantState` | `tenant_id` | `String` | 租户标识，全链路必传 |
| | `plan_code` | `enum` | free / pro / enterprise |
| | `status` | `enum` | active / suspended / closed |
| `QuotaLedgerEntry` | `entry_id` | `String` | 幂等键，主键 |
| | `period_key` | `String` | 结算周期，如 2026-11 |
| | `actor_tokens_budget` / `actor_tokens_used` | `u64` | Actor 预算与实耗 |
| | `saved_tokens` | `u64` | 复用省下的 token |
| | `verification_budget` / `verification_spent` | `u64` | I3 再投资预算与实耗 |
| `QualityReceipt` | `receipt_id` | `String` | 主键 |
| | `guard_version` / `tool_versions_hash` / `model_version` | `String` | 证据版本绑定三元组 |
| | `actor_q_bp` / `reuse_q_bp` / `delta_q_bp` | `i32` | 质量基线、观测、差值（basis point） |
| | `verifier_kind` / `verifier_conf_bp` | `enum` / `i32` | 评估者分离证据 |
| | `deployment_executed` / `deployment_smoke_passed` | `bool` | I1 证据 |
| | `verdict` | `enum` | VerifiedReuse / RejectToActor / RecommendOnly |

### 9.2 消息 / 任务结构

| 结构 | 字段 | 类型 | 含义 |
|---|---|---|---|
| `ReuseRequest` | `node_id` / `receipt` / `guard` | `String` / `Receipt` / `GuardSpec` | 复用候选 |
| `VerifierVerdict` | `score_bp` / `conf_bp` / `regression_passed` | `i32` / `i32` / `bool` | 独立裁判结论 |
| `DeploymentSmoke` | `action_id` / `executed` / `smoke_passed` | `String` / `bool` / `bool` | 部署真实执行证据 |
| `ReuseVerdict` | `VerifiedReuse` / `RejectToActor` / `RecommendOnly` | 三态枚举 | 见 §8.2 |

### 9.3 配置结构

`quality-gate.json`，完整示例见 §10。字段：`rho_bp`、`min_conf_bp`、`max_verifier_rounds`、`require_smoke` 、`hazard_allowlist`、`offline_verifier`。

---

## 10. 配置文件格式（声明式 schema）

完整可解析示例（数值均为整数 basis point，避免浮点在跨语言对照时漂移）：

```json
{
  "schema_version": 1,
  "rho_bp": 3000,
  "min_conf_bp": 9000,
  "max_verifier_rounds": 1,
  "require_smoke": true,
  "hazard_allowlist": ["ReadOnly"],
  "offline_verifier": "DeterministicRule",
  "tenant_id_required": true,
  "quality_floor_bp": 0
}
```

| 字段 | 类型 | 含义 / 约束 |
|---|---|---|
| `schema_version` | `u32` | 必须为 1；变更即触发证据版本失效 |
| `rho_bp` | `u16` | I3 再投资系数，3000 = 30%，范围 0 至 10000 |
| `min_conf_bp` | `u16` | verifier 置信度下限，低于则 `RejectToActor` |
| `max_verifier_rounds` | `u8` | 迭代预算，默认 1；超限回退 Actor |
| `require_smoke` | `bool` | `Provisioning` 冒烟是否必过；U2 下**必须为 true，不可配置为 false** |
| `hazard_allowlist` | 字符串数组 | 只允许 `ReadOnly`；加 `Provisioning` 视为配置投毒 |
| `offline_verifier` | `enum` | 断网降级档，只允许 `DeterministicRule` |
| `tenant_id_required` | `bool` | 缺失即拒，不可配置为 false |
| `quality_floor_bp` | `i32` | `ΔQ` 下限，U2 下必须 ≥ 0 |

配套 JSON Schema：`docs/design/quality-receipt-v1.schema.json`（draft 2020-12，`required` 12 项，`additionalProperties: false`）。

---

## 11. 层间交叉检查

| 交叉 | 风险 | 裁决 |
|---|---|---|
| E × V | verifier 回退后循环把旧 draft 当结论 | 回退即丢弃 draft，以新 Actor 推理重新入队；错误作为观察回喂 |
| T × S | 部署动作被账本记为「已复用」从而跳过 | `deployment_actions` CHECK 禁 `Provisioning` 且 `reused = 1`；钩子层 Abort |
| C × V | 质量回执进稳定前缀 → 每次打穿缓存 | 回执一律下沉可变尾部，见 §4.3 |
| S × P | 离线账本与云端结算冲突 | 本地只记事实、云端幂等结算；冲突策略见 §15 第 5 项 |
| L × T | `PreToolCall` 漏挂导致 I1 形同虚设 | 静态守卫 `check_quality_gate.py` 检查挂点存在且 Abort 分支在 |
| V × 成本 | 为提质量无限加验证，节省被吃光 | `verification_spent ≤ verification_budget` 由 DDL CHECK 强制 |
| S × V | 版本变更后旧凭证仍被采信 | 版本三元组绑定，任一变更即失效，见 §4.4 |

---

## 12. 六层决策表

| 层 | 决策 | 依据 | 状态 |
|---|---|---|---|
| E | draft / verifier 双轨，禁止模型自评，回退即弃 draft | production-checklist E 层验证强度阶梯；VeriCache | 已确认（U2 派生） |
| T | 副作用三档，`Provisioning` 永不复用，凭证不进执行环境 | `tool_cache.rs` 既有白名单；I1 | 已确认（U2 派生） |
| C | 稳定前缀仅 System 段，质量回执下沉尾部 | `prefix_scope.rs`；ContextRender 核查结论 | 默认假设（A1 派生） |
| S | 九表 + RLS + append-only 账本 + 幂等键 | §4.4；截图问题修复反推 | 已确认（U1 派生） |
| L | 复用 `hooks.rs` 真实挂点，新增 `PostVerify` 规格 | 上轮侦察 `HookDecision::Abort` | 默认假设 |
| V | 独立模型裁判 + 四分量 Q + 回归门禁 | 评估者分离；I2 | 已确认（U2 派生） |
| P | 本地优先 + 云端控制面，tenant 三层隔离 | §2 第一性推演 | 默认假设（A1） |

---

## 13. 生产级必答项（逐项回答；不适用写 N/A + 理由）

| # | 必答项 | 结论 |
|---|---|---|
| 1 | **执行环境**：工具在哪跑、凭证是否进执行环境 | 本地桌面执行 Agent 循环；云端只跑控制面（身份 / 配额 / 回执 / 公共资产）。凭证走受控入口注入，**绝不进执行环境**；截图「凭据迁移」不等于上传明文 |
| 2 | **错误回喂**：失败如何作为观察回到上下文 | verifier 拒绝、冒烟失败、结算冲突、断网对账失败全部作为结构化观察回喂；按瞬时 / 模型 / 永久 / 资源四路分类恢复，禁止吞异常 |
| 3 | **打转检测**与熔断 | 连续 N 次相同工具名 + 参数指纹打断；轮数 / token / 节点超时三保险；墙钟预算与并行上限单列 |
| 4 | **记忆治理**：可信度、归属、失效条件 | 质量回执带 `tenant_id` + 版本三元组 + verifier 置信度；只对被验证版本有效；未验证推测不得升级为事实；append-only 不可篡改 |
| 5 | 外部副作用**幂等** | `entry_id` / `action_id` 幂等键 + 状态查询 + 恢复策略；会话恢复 ≠ 外部行动恢复；恢复后旧凭证失效 |
| 6 | **证据版本绑定** | `guard_version` / `tool_versions_hash` / `model_version` 三元组；任一变更即失效，由查询层与 DDL 共同强制 |
| 7 | **评估者分离** | verifier 独立上下文、不看执行者推理、显式评分标准、迭代预算 1 轮；模型自评禁止 |
| 8 | **前缀稳定**与缓存命中 | 稳定区仅 System 段、逐字节稳定；易变内容下沉尾部；重写每轮最多一次；命中率 / 命中 token 占比 / 重写触发次数与重算 token 量全部埋点 |
| 9 | **模型组合** | §5 四档分派表；级联升级率监控；verifier 成本走 I3 预算，不挤占 Actor 预算 |
| 10 | **独立评审** | §19：独立上下文子智能体按 §2 / §5 / §12 抽查，三态判定，存疑回修最多一轮 |

---

## 14. 参考架构图

参考架构图见下方文本流程图（代码块内，避免与模板占位符混淆）：

```
[桌面 Tauri + webui]  ---- 离线可用，执行留本地 ----
   |  Agent 循环 E  <---- 复用决策 draft (BloomDecisionCache / decision_guard)
   |      |
   |      +--> PreToolCall (hooks.rs) -- Provisioning -> 强制真实执行 + 冒烟
   |      |
   |      +--> [quality_gate.rs]  I1/I2/I3 判定
   |                 |  pass  -> VerifiedReuse + 质量回执
   |                 |  fail  -> RejectToActor -> 原生推理（draft 丢弃）
   |                 +--> PostVerify 写回执（append-only）
   |
   |  本地 append-only 账本（断网照常记事实）
   |
   +-- 联网 --> [云端控制面 axum + Postgres RLS]
                 |  /v1/auth   /v1/entitlements
                 |  /v1/quota/settle（幂等对账）
                 |  /v1/quality/receipts（验收凭证）
                 |  /v1/pay/callback（状态机）
                 +-- 公共资产 / 并发上限 / 模型档位 / 活动配额
```

---

## 15. 遗留问题与未知区（诚实标注）

1. **支付渠道与 PSP**：U1 已拍板「要有支付」，但未指定渠道、币种、结算主体与合规主体。本轮只给抽象与状态机。占位方案：先用 `payment_ref` 空跑 + 人工对账，接渠道时补适配层。
2. **ρ 的真实标定**：30% 是默认假设（A6），不是实测。HarnessMM 的 87.93% 是条件性数字，不能拿来标定。需真机双轨迹对照后收敛。
3. **主观任务的 ground truth**：产出质量的主观部分无法自动评分，只能覆盖客观分量；按 production-checklist「诚实边界」标注为未知区，不假装能评。
4. **SSR 公共库流水线**：公共 EDG 准入前的赛马验证、失败自动下架，本轮只有规格（P2），无实现。
5. **离线对账冲突**：本地事实与云端结算不一致时的仲裁规则（谁优先、是否允许负余额、活动配额回滚）未定；需产品拍板，本轮不静默吞。
6. **并行会话同主题合并**：`harnessmm-integration-plan.md` 与 `harnessmm/` 与本设计有交集，收口时由主控裁决归属，避免双实现漂移。
7. **`prompt_cache_audit` 接线**：上轮评审已定「下一轮 P0 第一件事」，本轮未做，见 D10。
8. **ρ 与 verifier 成本量级实测（证据不足项）**：`ρ = 30%` 在核查报告、production-checklist、efficiency-and-caching 三份依据中**均无对照条目**，按知识库 5.3 未收录通则处理，不写成已确认常量。上线前须实测「确定性 verifier 真实 token / 延迟」与「独立模型 verifier 相对被跳过 Actor 的成本量级」，否则 I3 不可同时满足「验收付得起」与「净节省为正」。标定前 `CalibrationState::Uncalibrated` 使自动复用整体关闭。
9. **离线基线三元组持久化**：`quality_floor_bp` / `baseline_receipt_id` / `calibration_state` 本轮只在判定层与配置层（`quality_gate.rs::CalibrationState`），**DDL 与 JSON Schema 尚未建列**；下一轮迁移需同步 DDL、Schema、守卫与 DDL 验收脚本，不得只改一侧。
10. **离线额度执行与权益时效**：断网时推理算力来源、过期 entitlement 的吊销窗口、离线对账冲突仲裁规则（谁优先 / 是否允许负余额 / 活动配额回滚）未定；在定义前不得静默沿用旧权益，见 §2 与第 5 项。

---

## 16. 经济性三视角（每份设计必答，不可只做成本一档）

### 16.1 成本（模型分档与预算分配）

- 主导成本项：Actor 推理 > 独立 verifier > 守卫哈希／配额结算（后者不调模型，零边际成本）。
- 预算分配：`verification_budget = saved_tokens × ρ`；`verification_spent` 不得超预算（DDL CHECK）。净节省 = `saved_tokens − verification_spent`，必须为正，否则本轮复用判定不成立。
- 分档失败信号：级联升级率、verifier 回退率；回退率升高先淘汰 EDG 节点，而不是加预算。
- **不能把 87.93% 写进任何对外宣称**：它是 DeepSeek Harness × HumanEval 单格结果，本设计未实测。

### 16.2 缓存（前缀字节稳定、重写失效预算、结果复用）

- 稳定前缀仅 System 段（`stable_prefix_key` 既有），逐字节稳定；易变的回执与配额下沉尾部，避免每次复用打穿前缀。
- 重写失效预算：一轮最多一次全量重写、按段失效；`ContextRender` 的「保留省略结果供取回」由既有 `spool.rs` 承接。
- 结果复用口径三分且**禁止相加**（上轮已定）：`ExactHit` / `SemanticHit` / `CallbackBypass`。本轮新增质量维度 `VerifiedReuse`，它是**判定结果**，不是第四种命中口径，不得与前三者求和。
- 缓存本身有成本（检索、校验、存储）；低命中率节点由 RSI 淘汰，避免缓存拖慢性能。

### 16.3 体感（墙钟预算、并行上限、首字节延迟、可中断）

- 离线优先：断网不阻断本地执行，只把 verifier 降级为确定性规则；不为「联网校验」增加首字节阻塞。
- 并行上限：有界池，超额先砍并发、不砍 verifier（I2 优先于吞吐）。
- 可中断：取消后必须列出副作用清单；`Provisioning` 已真实执行的动作不因取消回滚为「未执行」。
- 墙钟：verifier 一轮为上限（迭代预算 1），避免「为了更准」把响应时间拖长；断网对账异步，不占交互路径。

### 16.4 收入 / 商业可行性（独立评审补入，不替代上述三视角）

- **本地全功能免费是设计选择，不是漏洞**：它是获客漏斗，且本地能力无法可靠设限（逆向绕过只会制造假安全）。
- **付费锚点必须不可本地逆向**：云端模型档位与算力、有界并发与队列优先级、团队协作 / 租户级审计与合规凭证、公共资产与赛马验证、活动配额与结算可信度。若把付费只压在「公共库 + 并发上限」，转化缺不可替代锚点 —— 这是 U1 落地时**必须先回答**的商业问题，不是工程细节。
- **配额的可仲裁性即商业可信度**：结算以云端幂等回调为准、账本 append-only、质量回执不可篡改，这些既是安全约束，也是「用户敢为配额付钱」的前提。
- 本视角无实测数据支撑，属**方向性判断**，不进入任何对外宣称；需真机与真实定价验证，见 §15 第 10 项。

---

## 17. 可编码三门槛自查

| 门槛 | 证据 |
|---|---|
| **类型完整** | §8 接口引用的 `GuardSpec` / `Receipt` / `QualityReceipt` / `ReuseVerdict` / `VerificationBudget` / `QuotaLedgerEntry` / `TenantId` / `Entitlement` / `EntitlementSet` / `StoreError` / `HookError` / `HookRunner` 全部在 §9 或既有 `decision_guard.rs` / `hooks.rs` 有字段定义；控制面返回体在 §9.1–9.2 列字段 |
| **API 真实** | 本设计只调用两类真实 API：本项目自有 `harness/hooks.rs`（`PreToolCall` / `register_fn` / `HookDecision::Abort`）、`agent/tool_cache.rs`、`agent/prefix_scope.rs`；以及标准库。外部 crate 只列名称与版本作选型，**不虚构任何框架方法签名**。DDL 用 SQLite 真实语法并已执行验证 |
| **标准可达** | `ΔQ ≥ 0` 由 `quality_receipts` CHECK 与 Rust 单测双重验证；`saved_tokens > 0` 由 CHECK 验证；`1.083 µs 每校验` 量级沿用上轮合成基准，本轮基准给出决策点 / 回退 / 拒绝三计数；延迟目标拆成守卫哈希（无 I/O）+ verifier 一轮（有上界）+ 异步对账（不占交互路径） |

---

## 18. 决策台账

| 编号 | 决策 | 依据 | 标注 |
|---|---|---|---|
| D1 | 登记 U1 supersede 静态官网红线；上轮「架构冲突不实施」结论失效 | 用户 2026-11-06 拍板；`session-asset-architecture.md:13/:166` | **用户已确认** |
| D2 | 目标函数写成**带硬约束**的 `max saved_tokens s.t. ΔQ ≥ 0 且部署真实执行`，拒绝加权求和 | §1.3 反例：加权和会允许「省 90% 换降 1%」 | 专业判断 |
| D3 | 引入 draft / verifier 双轨，复用只算 draft | VeriCache arXiv:2605.17613；production-checklist 验证强度阶梯 | 专业判断 |
| D4 | I1 不新造轮子，把 `tool_cache.rs` 既有「写/发/删/建不入缓存」升格为架构不变量 | 仓库侦察；该实现自述「漏判只是少缓存」 | 专业判断 |
| D5 | 部署拓扑 = 本地优先 + 云端控制面；付费权益只控制云端资源 | §2 第一性推演：离线可用 × 可仲裁不可伪造 | **默认假设 A1** |
| D6 | `tenant_id` 全链路必传、缺失即拒；隔离由 RLS 而非 UI 保证 | 截图问题修复 6 条全属「归属丢失」；多租户放大成串户 | 专业判断 |
| D7 | 把 I1/I2/I3 同时落到 DDL CHECK、Rust 判定、静态守卫、合成基准四层 | 「口号守卫化」需求；单点约束可被绕开 | 专业判断 |
| D8 | 本轮不新增生产官网页面、不改导航计数，只交付独立原型页 | 并行会话正在改官网，`_verify.cjs` 断言已漂移至 17/17/9 | 专业判断 |
| D9 | 命中口径三分不相加；`VerifiedReuse` 是判定结果不是第四种命中 | 上轮设计台账；防指标虚增 | 专业判断 |
| D10 | `prompt_cache_audit` 接线仍列为下一轮 P0 第一件事，本轮不抢跑、不再延后 | 上轮独立评审裁定；避免一次性动 `context/*` 共享文件 | 专业判断 |

---

## 19. 独立评审结果（已执行 · 一轮回修 · 最终裁决）

按 `references/production-checklist.md`「独立评审」唯一定义，由**独立上下文子智能体**（看不到本会话过程推理）按新建轨范围抽查 §2 / §5 / §12 与 D1–D10，三态判定，只读、不写。评审包 = 本文件 + `artifacts/research/harnessmm-frontier-scan-2026-11-06.md` + `references/production-checklist.md` + `references/knowledge/patterns/efficiency-and-caching.md` + 本轮新增已登记来源 VeriCache（arXiv:2605.17613）。

**判定：通过 6（D1 / D2 / D4 / D6 / D8 / D9 / D10 中的 6 项） / 存疑 3（D3 / D5 / D7） / 证据不足 1（ρ=30%，知识库无对照物，未编入 D 编号）。** 评审对「用户已确认」的 U1 / U2 / U3 只标注、未建议修改，本设计也未修改。§20 的三条红线经评审检验**成立、不计缺陷**。

### 19.1 三项存疑与一轮回修（已落地）

| 存疑 | 评审抓到的问题 | 回修落点 |
|---|---|---|
| **D3 / I3** | 把 VeriCache 称为「同一范式」并借「逐 bit 一致 / 绝对 verifier」背书，属引用为真、结论越界；且独立模型 verifier 是另一次完整 LLM 推理，**不比被跳过的 Actor 便宜**，ρ=30% 付不起验收 → 机制空转或 ρ 抬到 100% 令净节省趋零 | §1.3 降级为「有迁移边界的类比」，写出「无 golden」；I3 改为「上限而非运行常量」+ 在线确定性验证 / 离线独立裁判分层；新增 §1.3 ρ 未标定段；`quality_gate.rs` 新增 `CalibrationState` / `evaluate_with_calibration` / `RejectReason::CalibrationPending` 与 2 项单测；`check_quality_gate.py` 新增守卫；§4.6 改为 verifier 两层；§5 与 §17 措辞以本节为准（在线常规验收由确定性规则承担，独立中档模型只在离线标定 / 低频仲裁触发） |
| **D7 / I2** | `actor_q_bp` 未定义产生者：复用当次已 bypass Actor，`Q(actor)` 是反事实；执行者自评则违背评估者分离，真跑 Actor 对照则不省钱，取历史均值则非同回合对照 → I2 不可判定 | §1.3「质量提高」定义整段重写：基线与产生者（离线双轨对照 + 独立裁判 + `baseline_receipt_id`）、在线判定改为 `Q(reuse) ≥ quality_floor_bp` 的可判定形式、`ΔQ ≥ 0` 标为离线统计保证；§4.6、§9.1（新增 `quality_floor_bp` / `baseline_receipt_id` / `calibration_state` 判定层字段说明，并注明 DDL 尚未持久化）、§13 第 7 行以本节为准；§15 第 9 项登记迁移待办 |
| **D5 / §2** | 「付费权益只控云端资源」未构造商业可行性反例；「唯一同时满足两者的切分」与 §15.5 未知区自相张力 | §2 改为「在结算不可伪造意义上成立」并正面回应商业反例（本地免费 = 获客漏斗，付费锚点 = 不可本地逆向能力）；新增 §16.4 收入视角；§15 第 10 项登记离线算力来源与权益吊销窗口 |

**证据不足项处理**：ρ=30% 按知识库 5.3 未收录通则标注为「待实测标定」，**标定前自动复用默认关闭**（`Uncalibrated` → `RecommendOnly`），不写成已确认常量，也不硬凑可运行数字。§15 第 8 项登记标定内容，§10 配置表的 `rho_bp` 与 `quality_floor_bp` 字段以本节为准。

### 19.2 次要精确修订（与前文冲突处以本节为准）

1. **§12 六层决策表 C 行**：状态由「默认假设（A1 派生）」改为「**已确认（既有 `prefix_scope.rs` 派生）**」—— 前缀稳定与部署拓扑 A1 无派生关系，原标注属内部编号错配。
2. **§12 E 行依据列**：追加「VeriCache 为类比，无 golden，不得背书逐 bit 等价」。
3. **§12 V 行**：追加「`actor_q_bp` 由离线独立裁判产生，禁止执行者自评」。
4. **§13 第 7 行**：追加「基线侧同样禁止自评；在线判定用 `quality_floor_bp` 下界」。
5. **§17「标准可达」行**：改为「本轮验证的是守卫骨架与不变量的可达性；**不声称在线省钱+提质闭环已达成**，闭环启用条件 = ρ 与 verifier 成本量级实测标定完成」。
6. **§18 D3 / D5 / D7 依据列**：追加「独立评审存疑已回修，见 §19.1」。
7. **§20 B1 底座依赖行**：限定「关闭权限系统只改 `entitlements.feature_key` / `rollout_pct` 交互开关，**不得**改 `hazard_allowlist` / `PreToolCall·Abort` / `require_smoke` / `tenant_id_required`」；并补充说明审批层（人在回路）整体撤销对高危 `Provisioning` 动作的风险，须在实现时逐动作落某一档（production-checklist L 层）。

### 19.3 迭代预算与诚实边界

按工作流「存疑回修最多复审 1 轮」：**本轮已回修一轮，未发起第二轮复审**。仍存疑或需实测的部分（ρ 标定、离线基线持久化、商业转化锚点、离线额度执行）全部进 §15 未知区并标注。独立评审是**关键决策抽样**，不等于全文正确性证明；未抽到的项由三门槛与六层自查兜底。评审判定是待采用的结论，设计者结合其检查范围与证据整合采信，未盲从。

---

## 20. 未来 New Beta 并入登记（用户 2026-11-06 追加）

**性质**：用户要求「并入未来 New Beta」的三条功能描述，属于**未来规划候选**，**本轮不实现、不接运行时、不改生产页面**。本节把它们反推成底座依赖与红线，避免将来有人直接照抄交互开关而把本设计的硬条件一起关掉。本节编号 B1–B3 独立于 D1–D10 关键决策，头部台账的「关键决策 10 项」不含本节。

来源：用户 2026-11-06 追加的 New Beta 功能说明（权限体系 / 可视化编辑器 / 运行时新消息处理方式）。仓库内此前无 New Beta 既有落点（全仓检索零命中），故本节即为权威登记点，不另建平行文档。

### B1 新权限体系（细粒度审批 + 模式开关 + 关闭后回退旧版自动运行）

| 项 | 内容 |
|---|---|
| 底座依赖 | `SideEffectClass` 三档、`hazard_allowlist`、`harness/hooks.rs` 的 `PreToolCall` / `HookDecision::Abort`、`entitlements.feature_key` + `rollout_pct`、`reuse_audit` 审计、审批策略矩阵。**关闭权限系统只允许改 `entitlements` 的交互开关，不得改 `hazard_allowlist` / `PreToolCall·Abort` / `require_smoke` / `tenant_id_required`**（§19.2 第 7 条） |
| 多租户维度 | 权限模式是 tenant / user 级配置，必须落 `entitlements` 且可审计；企业版应能**强制锁定**高危档为「始终审批」，不被个人覆盖 |
| **红线（最高）** | 权限开关是**交互层开关**，I1 / I2 / I3 是**安全层硬约束**，二者不在同一层。若「旧版自动运行」被实现成「跳过部署真实执行」或「跳过独立 verifier」，则它与 U2 正面冲突，**不得上线**。正确做法是把「旧版」重新定义为「旧版交互 + 新安全底座」，而不是回退安全语义 |
| 魔鬼代言人反例 | 用户关闭权限系统 → 系统为了「更省」把 `require_smoke` 也置为 false → 省下 token 但部署未冒烟 → 违背「不省必要部署」。故 `require_smoke` 与 `tenant_id_required` 在配置层即不可配置为 false（§10 已写死） |
| 优先级 | P1，依赖 D7 四层守卫与审批策略矩阵落地 |

### B2 可视化编辑器（网页预览中可视化检查并编辑元素样式）

| 项 | 内容 |
|---|---|
| 底座依赖 | 产出质量 Q 的「产出校验器评分」分量；`deployment_actions` 动作登记；网页预览渲染管线 |
| 动作分级 | **检查元素**（只读）归 `ReadOnly`，可走 I2/I3 复用；**编辑样式**是写操作，归 `Provisioning`，**每次真实执行 + 渲染冒烟通过**，永不复用 |
| **红线** | 两类动作必须分别登记。若把「点一下改样式」缓存成假结果，用户会看到**根本没发生的视觉变化** —— 这是 I1 最容易被绕过的真实场景，也是「不省任务执行效果」的具象化 |
| 质量提高的接口 | 编辑后由独立 verifier 对渲染结果做一次校验（截图对比 / DOM 断言），其成本从 I3 验证预算出，正好把 Q 抬上去，而不是拿 Q 换钱 |
| 优先级 | P2，依赖网页预览与产出校验器 |

### B3 运行时新消息：排队 / 引导

| 项 | 内容 |
|---|---|
| 排队 | 等当前回复结束再发送。底座 = 有界并行池 + `entitlements.rollout_pct` 灰度；对应 §1.4 截图「排队消息作为并行子任务（灰度中）」。按 §6 决策卡第 1 步：若只是消息排队而非真子任务，用单循环队列即可，**不上多 Agent** |
| 引导 | 在当前任务中追加指令、由 AI 尽快处理，且**处理前可能继续输出**。这是本节最危险的一条 |
| **红线一：守卫失效** | 追加指令会改变当前观测 → GDR 守卫条件不再成立 → 该回合**所有已缓存决策立即失效**，必须回退原生推理。不得为了「尽快处理」沿用旧 draft。对应 I2 与 §4.4 证据版本绑定 |
| **红线二：中间态不得验收** | 「处理前可能继续输出」意味着存在半截产出。verifier **不得**拿中间态打分，必须等回合收口后再触发；否则质量凭证会建立在未完成产出上，ΔQ 失真 |
| **红线三：前缀稳定** | 追加指令下沉可变尾部（§4.3），不进稳定前缀；但它会使本回合的复用候选整体作废，这是「体感」与「正确性」的显式取舍，不偷偷放宽 |
| 优先级 | 排队 P1；引导 P2（需回合状态机 + 中间态标记） |

### 并入裁定（守正创新）

1. 三条全部登记为**未来 New Beta 候选**，本轮不实现、不计入交付物、不影响本轮门禁。
2. 共同依赖：D7「DDL CHECK / Rust 判定 / 静态守卫 / 合成基准」四层守卫、`entitlements` 灰度、`reuse_audit` 审计。
3. **共同红线**：任何 Beta 开关都不得关闭 I1 / I2 / I3；开关本身及其关闭时段必须可审计，防止「灰度期间把质量守恒也灰掉了」。
4. 默认假设（A1/A3 派生）：New Beta 通过 `entitlements.feature_key` + `rollout_pct` 做租户级灰度，企业版可锁定；若将来产品要求「Beta 全量放开且允许跳过验收」，须重新回到用户拍板，不在工程层自行决定。
5. 方法结论：不抄它的开关 UI，抄它暴露的**状态与授权语义**，并把这些语义接进质量守恒底座。竞品把这三条当成功能项，本设计把它们当成「会改动观测 / 会写入外部状态 / 会改变授权面」的**契约事件**，逐条绑定守卫失效条件。
