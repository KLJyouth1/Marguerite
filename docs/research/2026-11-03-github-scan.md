# GitHub 同类开源扫描：值得借鉴，还是值得超越（2026-11-03）

> 目的：找出与 Marguerite（Rust core + Python 侧车 + 多智能体 + 工具账本 + 计划自愈 + Tauri 桌面壳）同类的开源作品，判断「抄什么、抄到哪、怎么比它更好」，而不是列 star 榜。
>
> 方法：`gh` CLI 2.102.0（已登录 `KLJyouth1`，token 具备 `repo`/`search` 权限）逐仓库抓取元数据；`WebSearch` 做交叉核验；本地 Marguerite 侧全部以当前工作区源码为证据。
>
> 证据分级：**R** = 只读 README / 仓库元数据；**D** = 官方文档 / 仓库描述；**S** = 源码实读。本轮**没有 S 级证据**（未 clone 任何仓库，原因见 §7），所以下文所有「它怎么实现」的判断都按 R/D 标注，不冒充源码结论。
>
> 元数据时点：2026-11-03。star、`pushed_at`、`license` 均为该时点 GitHub API 返回值；未做刷星审计，README 自述有营销数字的仓库会单独标注。
>
> 约束遵守：只新增本文；未修改源码；未 commit / stash / 切分支；未 clone / fork / 提 PR；未安装任何依赖；D 盘未新增大文件。

---

## 0. 先给结论

### 0.1 `vbcoding` 核查：不存在成规模的开源作者/组织

`gh api search/users?q=vbcoding` 命中 4 个用户，逐个查仓库后：

| 账号 | 类型 | 公开仓库 | 结论 |
|---|---|---:|---|
| `vbcoding` | User（id 62483658，2020-03 注册） | **0** | 空账号，无可借鉴内容 |
| `vbcoding72` | User | 1（`vbcoding72.github.io`，0 star，最后提交 2018-09-03，无许可证） | 个人主页仓库，与 AI 无关 |
| `vbCodingNewbie` | User | 0 | 空账号 |
| `vbcodingRS` | User | 0 | 空账号 |

`gh api orgs/vbcoding` 返回 404；组织搜索 `vbcoding type:org` 命中 0。

仓库搜索 `vbcoding` 共 **57** 条，但头部结果 star 全为 0，内容分两类：

- **“vibe coding” 的拼写变体**：如 `mayi0815/best_practice_vbcoding_reactnative_typescript`（1 star，描述里写的是 “vide coding tool”，原文如此）、`kangjunhuihui/jingpet`（“全程 80% vbcoding”）；
- **Visual Basic 教学/作业**：如 `donotall/vbcoding`（“一些 vb 的测试”）、`BaofengZan/VBCoding`。

**判断**：`vbcoding` 不是值得对标的 AI 开源作者或组织；它更像 “vibe coding” 的误拼，以及一批 VB 课程作业仓库。本轮不再为它分配记录位。

### 0.2 扫描规模

- 20 组 GitHub Search 查询，返回 **227 行**结果，去重后 **211 个仓库**；
- 逐仓库抓取元数据 40 个，精读 README 26 个；
- 最终记录 **31 个**（覆盖编排 / 工具可靠性 / 缓存 / 技能 / 记忆蒸馏 / 桌宠与桌面壳 / 安装更新 7 类）；
- 选出 **Top 5**，每条都给出「设计意图 → 失效条件 → 我们的强化方案 → 分档 → 第一步改哪个文件 → 量化对照」。

### 0.3 总的判断：我们不缺机制，缺「接线」和「证明」

本次最反直觉的发现不是「别人有什么」，而是「我们仓库里已经躺着同一套机制的半成品」：

| 机制 | 我们已有的位置 | 现状 |
|---|---|---|
| 稳定前缀 + 前缀缓存审计 | `core/src/model/prompt_layout.rs`、`prompt_cache_audit.rs`、`context/optimize.rs`、`agent/prefix_scope.rs` | 纯函数齐全；`prompt_cache_audit.rs` 模块头自述**尚未接线** |
| 压缩阈值策略 | `core/src/context/compaction_policy.rs` | 模块头自述**尚未接线**，无开关 |
| 工具重试 / 幂等账本 | `core/src/tools/reliability.rs` | 已接线，但两个开关**默认关闭** |
| DAG 任务状态机 | `core/src/orchestration/task_state.rs` | **零生产调用点**（2026-11-02 调研结论） |
| 双时态事实台账 | `core/src/memory/temporal.rs` | **默认关闭** |
| 语义缓存（精确/规范化/语义三层） | `core/src/cache/semantic.rs` | 已有实现，阈值保守 |
| 会话压缩 + 回滚 | `core/src/context/session.rs:812`（`compact`） | 有结构化交接，但**不是无损 DAG** |

所以本轮的正确姿势不是「把别人的代码搬进来」，而是：**把已休眠的机制接线成闭环，再用别人的失败条件反过来加固，最后用可量化指标证明比它更好。** 下文 Top 5 全部按这个口径写。

### 0.4 Top 5 一句话版

| # | 仓库 | 该抄什么 | 抄到哪个模块 | 分档 |
|---|---|---|---|---|
| 1 | `Martian-Engineering/lossless-claw` | 无损 DAG 摘要 + `search/describe/expand` 回查工具 | 记忆 / 会话蒸馏 → `context/` | 改造后借鉴 |
| 2 | `IBM/mcp-context-forge` | 工具联邦 + 虚拟工具集 + 集中治理 | 工具可靠性 → `mcp/` + `gateway/` | 改造后借鉴 |
| 3 | `cft0808/edict` | 强制评审门（封驳）+ 合法状态迁移 + 审计 | 编排 → `agent/team.rs` + `orchestration/` | 改造后借鉴 |
| 4 | `ranxianglei/billion-context` + `claude-code-cache-fix` | 压缩不破坏前缀 + 缓存命中归因与回归守护 | 缓存 → `model/prompt_cache_audit.rs` + `gateway/cache.rs` | 直接借鉴 + 改造 |
| 5 | `rullerzhou-afk/clawd-on-desk` | 智能体状态机 + 审批气泡 + 迷你模式 | 桌宠 / 桌面壳 → `webui/components/pet/` | 改造后借鉴（AGPL，只抄思想） |

---

## 1. 对比总表（31 个）

> 列说明：**成本** = 移植/重写成本（低 / 中 / 高）；**我们已有 → 缺** 只写关键判断；**档位** = 直接借鉴 / 改造后借鉴 / 反例 / 参考。
> 所有 star 与提交时间均为 2026-11-03 抓取值。许可证以 GitHub API 为准；`未声明` 表示 API 返回 null/空。

| 方向 | 仓库 | ★ | 最近提交 | 许可 | 核心机制（一两句） | 可借鉴的具体点 | 成本 | 我们已有 → 缺 | 档位 |
|---|---|---|---:|---|---|---|---|---|---|
| 编排 | [`langchain-ai/deepagents`](https://github.com/langchain-ai/deepagents) | 30912 | 2026-11-02 | MIT | “batteries-included” harness：规划、文件系统、隔离子上下文、长线程摘要、工具输出落盘、按需加载 skills、HITL | 工具输出落盘 + 子代理上下文隔离的**默认策略** | 中 | 有 subagent/文件工具/skills/审批 → 缺统一 harness 默认值与输出卸载策略 | 改造后借鉴 |
| 编排 | [`cft0808/edict`](https://github.com/cft0808/edict) | 17046 | 2026-09-28 | MIT | 三省六部：太子分拣 → 中书规划 → **门下审核封驳** → 尚书派发 → 六部并行；状态机拒绝非法迁移，全程审计，看板可叫停/恢复 | 强制评审门 + 合法迁移 + 可干预看板 | 低（只抄制度） | 有 team 单波扇出、task_state（休眠）→ 缺评审门与合法迁移 | 改造后借鉴 |
| 编排 | [`Kocoro-lab/Shannon`](https://github.com/Kocoro-lab/Shannon) | 2308 | 2026-09-05 | MIT | Go orchestrator + Temporal workflow + Rust agent core + Python LLM service；按复杂度路由 simple/swarm；硬 token 预算、模型 fallback、WASI 沙箱、时间旅行回放 | 每任务硬预算 + 事件重放 | 高（Temporal/PG/Redis 重） | 有 multi_strategy/turn_budget/harness replay_digest → 缺跨进程 durable workflow 与步骤级 replay | 参考 |
| 编排 | [`microsoft/agent-framework`](https://github.com/microsoft/agent-framework) | 14501 | 2026-11-02 | MIT | Python/.NET 的 agent + workflow 框架，支持多智能体编排与部署 | typed workflow / 图式编排的 API 形状 | 中 | 有 chain/plan/orchestration → 缺统一 typed workflow 契约 | 参考 |
| 编排 | [`Yeachan-Heo/oh-my-claudecode`](https://github.com/Yeachan-Heo/oh-my-claudecode) | 40518 | 2026-11-02 | MIT | 以 Claude Code 插件形式提供 teams-first 多智能体编排，复用宿主的 hooks/skills，零学习曲线 | 编排层做成宿主插件、不重造宿主 | 低 | 我们自带宿主 → 该经验主要用于「对外接入」而非内核 | 参考 |
| 编排 | [`ruvnet/ruflo`](https://github.com/ruvnet/ruflo) | 80643 | 2026-11-02 | MIT | Claude Code/Codex 的 meta-harness：swarm、console、mods、federation、memory，经 MCP 暴露工具 | console/mods 分层；federation 概念 | 高 | 有 gateway/harness → 缺 console 分层与 federation 治理 | 反例（营销数字） |
| 工具 | [`IBM/mcp-context-forge`](https://github.com/IBM/mcp-context-forge) | 4741 | 2026-11-02 | Apache-2.0 | 联邦 MCP/A2A/REST/gRPC 的注册表 + 代理：统一 endpoint、集中发现/鉴权/限流/重试/审计、40+ 插件、TOON 压缩、OTel | 虚拟工具集、集中治理、schema 压缩 | 中 | 有 mcp_router 抽象、registry、账本 → 缺真实联邦与按会话工具集 | 改造后借鉴 |
| 工具 | [`maximhq/bifrost`](https://github.com/maximhq/bifrost) | 9299 | 2026-11-02 | Apache-2.0 | Go AI gateway：统一 OpenAI API、failover、负载均衡、语义缓存、虚拟密钥、预算、MCP Code Mode，5k RPS 下 <200µs 开销 | 预算/虚拟密钥/故障转移的组合治理 | 高 | 有 router/bloom_failover/语义缓存 → 缺网关级预算与虚拟密钥 | 参考 |
| 工具 | [`metatool-ai/metamcp`](https://github.com/metatool-ai/metamcp) | 2744 | 2026-06-22 | MIT | MCP 聚合器/编排器/中间件/网关：把多个 server 聚成一个入口 | namespace 隔离与聚合入口 | 中 | 有 mcp_router 抽象 → 缺真实聚合与命名空间 | 改造后借鉴 |
| 工具 | [`supercorp-ai/supergateway`](https://github.com/supercorp-ai/supergateway) | 2942 | 2026-10-26 | MIT | 把 MCP stdio server 暴露为 HTTP streamable/SSE，或反向桥接 | transport 桥接层 | 低 | 无真实 transport → 可直接补一层 | 直接借鉴 |
| 工具 | [`aaif-goose/goose`](https://github.com/aaif-goose/goose) | 56146 | 2026-11-02 | Apache-2.0 | Rust 智能体 + 扩展（MCP）+ recipes + 桌面端 | Rust 侧扩展打包与权限模型 | 中 | Rust core 已有 → 缺扩展分发/权限清单 | 参考 |
| 工具 | [`modelcontextprotocol/servers`](https://github.com/modelcontextprotocol/servers) | 91748 | 2026-10-29 | 未声明 | MCP 官方参考 server 集合，定义工具 schema 与错误惯例 | 作为契约测试夹具 | 低 | 有 MCP client → 缺参考 server 回归夹具 | 直接借鉴 |
| 缓存 | [`ranxianglei/billion-context`](https://github.com/ranxianglei/billion-context) | 3704 | 2026-11-02 | NOASSERTION | 代理式增量分层压缩：小段压缩、可回查、稳定前缀不动；健康会话前缀命中 95–97%，压缩本身 ≤2%；`/acp-cache` 做 miss 归因 | 压缩与缓存协同 + 归因报表 | 中 | 有稳定前缀/压缩策略（未接线）→ 缺压缩后的缓存协同与归因 | 改造后借鉴 |
| 缓存 | [`cnighswonger/claude-code-cache-fix`](https://github.com/cnighswonger/claude-code-cache-fix) | 449 | 2026-09-05 | NOASSERTION（README 自称 MIT） | 本地代理规范化请求前缀（块序、指纹、TTL），监控 cache-read ratio，发现回归即告警 | 请求规范化 + 回归守护 | 低 | 有 `prompt_cache_audit` 纯函数（未接线）→ 缺运行时守卫 | 直接借鉴 |
| 缓存 | [`messkan/prompt-cache`](https://github.com/messkan/prompt-cache) | 426 | 2026-08-18 | MIT | 语义缓存双阈值：高相似直接命中、低相似 miss、灰区用小模型做意图复核；明确声明语义相似不能当授权边界 | 灰区复核 + 授权边界警告 | 低 | 有 `cache/semantic.rs` 三层缓存 → 缺灰区复核 | 直接借鉴 |
| 缓存 | [`microsoft/LLMLingua`](https://github.com/microsoft/LLMLingua) | 6796 | 2026-09-10 | MIT | 用小模型困惑度预算压缩 prompt 与 KV-cache，最高 20×，尽量少掉性能 | 预算化 token 剪枝 | 中 | 有 middle_truncate/tool_compress → 缺模型驱动压缩 | 参考 |
| 缓存 | [`vllm-project/vllm`](https://github.com/vllm-project/vllm) | 96161 | 2026-11-02 | Apache-2.0 | PagedAttention + block 级自动前缀缓存，相同前缀块跨请求复用 | block 哈希复用的设计 | 高（推理层） | 有进程内精确 PrefixCache → 缺跨进程/块级共享 | 参考 |
| 技能 | [`anthropics/skills`](https://github.com/anthropics/skills) | 186746 | 2026-10-28 | 未声明 | Agent Skills 规范：`SKILL.md` + frontmatter + 渐进披露 + scripts/references/assets | 格式规范与渐进披露 | 低 | 有 `skills/loader.rs` 扫 SKILL.md → 缺规范版本化与许可证约束 | 直接借鉴 |
| 技能 | [`obra/superpowers`](https://github.com/obra/superpowers) | 311182 | 2026-11-02 | MIT | 一套「技能 + 启动指令 + 方法论」的开发流程，强调 TDD、验证前完成、可组合技能，适配多宿主 | 把方法论变成可加载技能 + 门禁 | 低 | 有 skills engine + `scripts/verify.sh` → 缺「技能即门禁」的执行化 | 直接借鉴 |
| 技能 | [`xingkongliang/skills-manager`](https://github.com/xingkongliang/skills-manager) | 7184 | 2026-11-01 | MIT | 中央技能库 + marketplace + preset + global/project/agent 三档工作区 + 备份/多设备同步 + 让 agent 自己管理技能 | preset、来源/版本、跨工具分发 | 中 | 有 registry/market → 缺 preset、版本锁与多端同步 | 改造后借鉴 |
| 记忆 | [`Martian-Engineering/lossless-claw`](https://github.com/Martian-Engineering/lossless-claw) | 4919 | 2026-11-02 | MIT | SQLite 持久化全部消息 → 分块摘要 → 摘要再摘要成 DAG → 每轮「摘要 + 新鲜尾部」；`lcm_grep/describe/expand` 可回查原文 | 无损、可回查、有界的上下文 | 中 | 有压缩+回滚+结构化交接 → 缺 DAG 与回查工具 | 改造后借鉴 |
| 记忆 | [`mem0ai/mem0`](https://github.com/mem0ai/mem0) | 68288 | 2026-10-30 | Apache-2.0 | ADD-only 抽取（一次 LLM 调用、不 UPDATE/DELETE）+ 实体链接 + 单跳检索；README 自述托管版有闭源优化 | 只追加不覆盖、实体链接 | 中 | 有 writeback/promote/多层记忆 → 缺实体链接与单跳预算 | 改造后借鉴 |
| 记忆 | [`getzep/graphiti`](https://github.com/getzep/graphiti) | 32452 | 2026-11-01 | Apache-2.0 | 双时态上下文图：事实带有效期与来源，混合检索（语义 + 关键词 + 图遍历），增量更新不必全图重算 | 事实有效期 + 溯源 | 高 | 有 `memory/temporal.rs`（默认关闭）→ 缺图遍历与来源链 | 改造后借鉴 |
| 记忆 | [`thedotmack/claude-mem`](https://github.com/thedotmack/claude-mem) | 110634 | 2026-11-02 | Apache-2.0 | 捕获会话全过程 → AI 压缩 → 把相关上下文注入后续会话；适配多种 agent | 会话结束蒸馏 + 注入 | 中 | 有 experience/writeback → 缺自动蒸馏管线 | 改造后借鉴 |
| UI | [`ayangweb/BongoCat`](https://github.com/ayangweb/BongoCat) | 24449 | 2026-10-28 | Apache-2.0 | Tauri + Live2D 桌宠：键盘/鼠标/手柄事件驱动动作，可换模型、离线、窗口可拖 | 模型打包 + 输入事件驱动 | 低 | 有 pet3d/SVG/overlay → 缺 Live2D 与输入钩子 | 直接借鉴 |
| UI | [`rullerzhou-afk/clawd-on-desk`](https://github.com/rullerzhou-afk/clawd-on-desk) | 6638 | 2026-11-02 | AGPL-3.0 | 像素桌宠：12 种动画状态由 agent hooks/logs 驱动，含审批气泡、会话 HUD、多会话看板、mini 模式、Telegram/飞书远程审批 | 状态机 + 审批气泡 + 迷你模式 | 低（只抄交互） | 有 overlay/审批/进度事件 → 缺统一状态机与多会话 HUD | 改造后借鉴（AGPL 禁抄代码） |
| UI | [`OpenPetsHQ/openpets`](https://github.com/OpenPetsHQ/openpets) | 1373 | 2026-10-30 | MIT | 桌宠平台 + 沙箱化插件 SDK v3：权限、配额、存储、定时、命令、面板、事件、音频、通知 | 插件权限清单 + 配额 | 中 | 有 plugins/manifest → 缺桌宠插件沙箱契约 | 改造后借鉴 |
| UI | [`agmmnn/tauri-ui`](https://github.com/agmmnn/tauri-ui) | 2323 | 2026-10-31 | MIT | Tauri + shadcn/ui 脚手架，带桌面默认项（窗口、更新、单实例等） | 桌面壳默认项清单 | 低 | 有 Tauri 壳 → 可当 checklist 对照 | 直接借鉴 |
| 安装 | [`velopack/velopack`](https://github.com/velopack/velopack) | 2436 | 2026-11-02 | MIT | 跨平台安装器 + 自更新：delta 包、无 UAC 提示、安装即启动、回滚、Rust 实现 | delta + 更新通道 + 回滚 | 中 | 有 Tauri updater 产物 → 缺 delta 与回滚 | 改造后借鉴 |
| 安装 | [`tauri-apps/plugins-workspace`](https://github.com/tauri-apps/plugins-workspace) | 1839 | 2026-11-01 | Apache-2.0 | Tauri 官方插件集合：updater、single-instance、window-state、store、log 等 | 用官方插件替代自研壳能力 | 低 | 有壳 → 缺单实例/窗口状态等标准件 | 直接借鉴 |
| 安装 | [`gronxb/hot-updater`](https://github.com/gronxb/hot-updater) | 1808 | 2026-11-02 | NOASSERTION | 自托管 OTA（RN）：bundle diff、插件存储、版本控制、Web 控制台、回滚 | bundle diff + 回滚 | 高（RN 专用） | 有 Tauri updater → 可借「diff + 回滚」思想 | 参考 |

---

## 2. Top 5 深挖：每条都往下走两步

> 每条固定结构：**它为什么这么做 → 什么条件下会失效 → 我们怎么做得更好 → 分档 → 第一步改哪个文件 → 量化对照**。
> 目标值都是「待基线测量后校准」的目标，不是当前实测值。

### T1 `Martian-Engineering/lossless-claw` — 记忆 / 会话蒸馏

**一句话**：把「滑动窗口截断」换成「SQLite 全量留存 + 分层摘要 DAG + 可回查原文」，做到有界上下文、无界记忆。

**设计意图**：长会话真正需要的不是「更短的摘要」，而是「需要细节时能回到原文」。滑窗压缩丢掉的是**溯源能力**：模型记得「我们改过鉴权」，但说不出「哪次提交、为什么改」。LCM 用 DAG 把「便宜的高层摘要」和「昂贵的原始消息」同时保留，再给模型 `search/describe/expand` 三个工具按需下钻。它是**确定性架构**，不是让模型自由发挥摘要。

**它的假设与失效条件**：

- 假设单进程、单写者、追加式会话；多智能体并发写同一会话会把 DAG 写乱（我们 `team.rs` 恰好是多成员并行）。
- 假设摘要质量稳定；底层摘要错了会沿 DAG 向上放大，且很难发现（垃圾进、垃圾摘要）。
- 假设模型会主动调用 `expand`；如果模型不调，就等于只有摘要，无损是名义上的。
- 假设 SQLite 本地磁盘无限增长；没有保留策略时会变成「永不删除的隐私库」。
- 只有 `grep` 级检索，没有语义召回；专有名词改写后可能搜不到。

**我们已有 vs 我们没有**：有 `ContextLedger::compact()`（`core/src/context/session.rs:812`）、压缩前快照与 `rollback`、`compact_state.rs` 的结构化交接与 `source_gaps` 诚实标注；**没有**「节点化摘要 + 原文链接 + 回查工具」，也**没有**把 `compaction_policy.rs` 接进运行时。

**强化方案（比它多走三步）**：

1. **新模块 `core/src/context/lcm.rs`**：节点类型 `Leaf | Summary`，字段含 `node_id`、`parent_ids`、`source_msg_ids`、`depth`、`token_count`、`content_hash`、`model`、`prompt_version`、`valid_from_seq`。存储用现成的 `rusqlite`（`core/Cargo.toml:28` 已 `bundled`），一个会话一个库，WAL，**单写者**由 `session_id` 锁保证。
2. **接线压缩链路**：把 `compaction_policy.rs` 的阈值计算接进 `session.rs` 的 `compact()`；每次压缩只**新增**摘要节点，绝不改写旧节点；保留「新鲜尾部」逐字区。这样压缩天然不破坏前缀缓存（与 T4 联动）。
3. **回查工具**：新增 `lcm_search / lcm_open / lcm_expand`（只读、可缓存、默认低危），注册进 `agent/tool_catalog.rs`；`expand` 必须带 token 上限，防止一次拉回全文把窗口打爆。
4. **避开它的坑**：多智能体场景下，子代理各自一个 `lcm` 库，父会话只存「子代理摘要节点 + 子库路径」，不共享写锁；摘要前先过 `vault`/密钥扫描做脱敏；保留策略默认按项目可配（例如 90 天），删除只删摘要不删原文，或按用户显式确认删原文。
5. **比它更好的一点**：把 `plan`/`goal` 的 id 写进节点元数据，使「某次失败尝试为什么失败」可按计划节点回查；LCM 本身不感知计划。再用 `harness/ledger.rs` 的 `replay_digest` 做「摘要可复现」校验：同一输入序列必须得到同一 `content_hash`。

**分档**：改造后借鉴（MIT，可读实现；但必须按我们的多会话/多代理模型重写）。

**第一步改哪个文件**：`core/src/context/mod.rs` 注册 `pub mod lcm;`，实现落新文件 `core/src/context/lcm.rs`；接线点是 `core/src/context/session.rs:812` 的 `compact()`。

**量化对照**：

| 指标 | 测法 | 目标 |
|---|---|---|
| 窗口违规次数 | 长会话回放，统计超过模型窗口的请求 | 0 |
| 细节召回率 | 100 条内部 QA（“某决定在哪个节点/原文”） | 比现有 compact 高 ≥10pp |
| 每轮 token | 同一 200 轮会话的输入 token 均值 | 降 ≥30% |
| 摘要可溯源率 | 随机抽 100 个摘要，检查 `source_msg_ids` 可解析 | 100% |
| 压缩额外开销 | 压缩调用 token / 总 token | ≤2% |
| 多代理写冲突 | 4 成员并行写同一会话的故障注入 | 0 次 DAG 损坏 |

---

### T2 `IBM/mcp-context-forge` — 工具可靠性 / 工具网关

**一句话**：把「每个 agent 自己连 N 个 MCP server」改成「一个网关统一发现、鉴权、限流、重试、审计，并按会话下发裁剪过的虚拟工具集」。

**设计意图**：工具调用的可靠性问题，大半不在模型，而在**治理点分散**：N 个 server 有 N 套鉴权、N 套 schema、N 套超时；模型每轮还要为 200 个工具付 schema token。ContextForge 把治理收成一个 endpoint，并用「虚拟 server / 工具集」把工具按租户/团队裁剪后再给模型。它还做 TOON 压缩，降低 schema 占用。

**它的假设与失效条件**：

- 假设所有工具都能走 HTTP/SSE 或 stdio 代理，且允许一个额外网络跳；本地优先场景不一定成立。
- 假设中心化网关可信且能持有凭据；这会把密钥集中成一个高价值目标。
- **重试不等于幂等**：它做 API 级重试，但没有「副作用账本」判断写操作是否已经发生；重试写工具仍可能重复下单/重复发消息。
- 假设多租户/Redis/Postgres 可接受；我们是单机桌面 + 回环网关，引进这套是重量级。
- 虚拟工具集可能掩盖 schema 冲突（两个 server 同名工具），需要命名空间与优先级规则。
- TOON 压缩若丢字段语义，模型会调用错参数；必须有「无损必填字段」的底线。

**我们已有 vs 我们没有**：有 `gateway/mcp_router.rs` 的抽象边界（模块头明确写「本 crate 不真连任何外部 MCP server」）、`mcp/registry.rs` 的真实执行段、`tools/reliability.rs` 的重试/幂等账本/稳定错误码/`fail-closed`（但两个 feature flag 默认关闭）；**没有**真实联邦、虚拟工具集、schema 预算、按会话工具裁剪。

**强化方案（比它多走两步）**：

1. **先让账本默认生效**：在 `mcp/registry.rs` 的执行段，把 `MARGUERITE_FEATURE_FAILURE_POLICY` 从默认关改为「默认开 + 可灰度关闭」。这一步不需要新架构，直接消灭「重试写工具」的最大风险；保留只读/幂等才重试的红线。
2. **新增 `core/src/mcp/federation.rs`**：真实 stdio/HTTP transport、健康检查、能力发现缓存（带 TTL 与 schema hash）、每 endpoint 熔断。`mcp_router.rs` 只保留抽象边界，不把传输细节塞进去。
3. **虚拟工具集**：`VirtualToolset { id, include/exclude, hazard 覆盖, token_budget }`；模型只看到裁剪后的工具；下发时记 `mcp.toolset.materialized`（含 schema token 数）。同名工具强制 `server.tool` 命名空间，冲突直接拒绝而不是静默覆盖。
4. **避开它的坑**：不做额外网络跳（全部进程内）；凭据仍走我们的 `vault`，网关不新建密钥库；不用 Redis/Postgres，发现缓存落 SQLite 或内存；schema 压缩只压缩描述性字段，必填/类型/enum 原样保留，并保留 `describe_tool` 逃生口。
5. **比它更好的一点**：把「重试」升级成「结果对账」——`tools/reliability.rs` 已有 `resolve`（`verified_completed / verified_not_started / abandoned`）。网关层再补一个 `tool.slo` 视图（p50/p99、错误率、最近 N 次结果）和自动隔离（连续失败自动降级为「需人工确认」）。ContextForge 有 OTel 观测，但没有「副作用是否发生」的裁决。

**分档**：改造后借鉴（Apache-2.0，可实现参考；但架构按单机回环重写）。

**第一步改哪个文件**：`core/src/mcp/registry.rs`（把 `tools/reliability.rs` 的包装从默认关改为默认开，并补 `idempotency_key = hash(session|tool|normalized_args)` 的调度前查账）。

**量化对照**：

| 指标 | 测法 | 目标 |
|---|---|---|
| 重复副作用率 | 1000 次「超时后重放」注入测试 | 0 |
| `TOOL_OUTCOME_UNKNOWN` 率 | 生产/回放统计 | ≤0.5% |
| 工具调用成功率 | 同一任务集前后对照 | +10pp |
| 每轮 schema token | 50 工具集，裁剪前后 | 降 ≥30% |
| 发现延迟 p95 | 100 次 `tools/list` | ≤50ms（本地缓存命中） |
| 故障隔离时间 | 注入连续失败到自动隔离 | ≤3 次调用内 |

---

### T3 `cft0808/edict` — 多智能体编排

**一句话**：在「规划 → 执行」之间插一道**有否决权的评审门**，并用状态机 + 审计日志保证流程不可绕过。

**设计意图**：多数多智能体框架让同一个模型既提案又执行，错误方案会被直接执行。edict 用「门下省封驳」把**提案者**和**批准者**分开：中书省产出计划，门下省按清单审查，不合格直接打回重做，直到达标才交给尚书省派发。它还规定谁能给谁发消息（权限矩阵）、状态迁移合法性（`_VALID_TRANSITIONS`）和全程审计。核心赌注是：**质量来自制度约束，不来自更好的提示词**。

**它的假设与失效条件**：

- 评审者还是 LLM，和提案者共享同样的盲区；容易出现「互相背书」或无限封驳。
- 12 个固定角色（README 写 12，仓库描述写 9，本身就有文档漂移）带来固定 token/延迟开销；简单任务也被迫走全套。
- 假设任务能按「六部」职能切开；开放式创作/研究任务未必适用。
- 依赖 OpenClaw + Python stdlib + 单机；没有跨进程持久化，进程崩溃后状态可能只剩日志。
- 审计是日志，不是可重放的因果图；「叫停/恢复」不等于步骤级 checkpoint。
- 没有成本预算：封驳循环可能烧掉大量 token。

**我们已有 vs 我们没有**：有 `agent/team.rs` 的真实 spawn + 聚合（但模块注释写明「单波并行扇出，无依赖图调度」，`team.rs:282`）、`harness/dispatch.rs`、`orchestration/task_state.rs` 的正确状态机（零生产调用点）、`agent/team.rs` 的 Mailbox、`plan/runner.rs` 的自动拆解与 `replan` RPC、审批闸门。**没有**强制评审门、合法迁移校验、评审否决的机器可读理由、封驳轮数上限。

**强化方案（比它多走三步）**：

1. **在 `team.rs` 加 `ReviewGate`**：`PlanProposal` → `ReviewVerdict { approve | reject(checklist_failures, required_changes) }` → 派发。评审输出必须是**机器可校验的清单项**（例如「每个子任务有验收条件」「写操作有回滚方案」「依赖图无环」），不是一段散文。
2. **接 `task_state.rs` 做 DAG 调度**：节点级 `WriteLease`（同一路径单写者）、失败只阻塞下游、可恢复；把 `plan/runner.rs` 的「产物缺失就 cancel 全 run」改成「标记节点失败 + 触发 replan」。
3. **审计与回放**：复用 `harness/ledger.rs` 的追加写 + `replay_digest`，新增 `stage`/`verdict`/`reason_code` 字段；封驳、批准、派发、回滚都进同一条链。
4. **避开它的坑**：评审者用**不同模型/不同证据集**（只看计划 + 验收条件，不看提案者的自辩），并做校准：用 50 条人工标注的坏计划测评审精确率/召回率；封驳最多 N 轮（例如 2 轮），超限降级为「人工审批或单 agent 执行」，绝不无限循环；按 `hazard` 分级跳过低风险任务的评审，控制开销。
5. **比它更好的一点**：edict 只有「叫停/取消/恢复」，我们有 `task_checkpoint` 与 `ContextLedger::rollback` 的基础——把「回滚到上一个通过评审的检查点」做成自动动作，而不是人工操作。

**分档**：改造后借鉴（MIT；只借制度设计，不搬 12 个角色和看板）。

**第一步改哪个文件**：`core/src/agent/team.rs`（在 `run` 的单波扇出前插入 `ReviewGate`；`team.rs:282` 是现成的插入点）。

**量化对照**：

| 指标 | 测法 | 目标 |
|---|---|---|
| 坏计划逃逸率 | 50 条人工标注坏计划 | 比无评审基线降 ≥50% |
| 返工率 | 同一任务集的 reject→重做次数 | 降 ≥30% |
| 每任务 token 开销 | 评审前后总 token | 增幅 ≤15%（超过就按 hazard 跳过评审） |
| 审计完整率 | 抽 100 个 run，检查 stage/verdict 链 | 100% |
| 回滚成功率 | 注入节点失败后恢复 | 100%，且不重跑已完成节点 |
| 封驳死循环 | 故障注入：评审永远 reject | 0（N 轮后必然降级） |

---

### T4 `ranxianglei/billion-context` + `cnighswonger/claude-code-cache-fix` — 前缀缓存

**一句话**：长会话的成本大头不是「上下文太长」，而是「前缀被改坏导致缓存失效」；压缩必须**不碰稳定前缀**，并且要有命中归因和回归守护。

**设计意图**：

- billion-context 把压缩做成「模型驱动、增量、可回查、前缀友好」：只压缩小段、摘要可展开、稳定前缀逐字节不动；它把「健康会话前缀命中 95–97%、压缩本身 ≤2%」写成可观测指标，并用 `/acp-cache` 做 miss 归因（TTL 过期、模型切换、key 切换、自身 bug）。
- claude-code-cache-fix 补另一半：**请求规范化**。块顺序、指纹、TTL 只要有一处抖动，提供方就会把整段前缀重新计费；它用本地代理把请求改回稳定形状，并持续监控 cache-read ratio，发现回归就告警。

**它们的假设与失效条件**：

- billion-context 假设自己能作为 HTTP 代理插在客户端和模型之间；它要适配 20+ 客户端 lane，靠 MITM CA、baseURL 改写、环境变量，版本漂移就会断（README 自己列了 Claude Desktop 绕过、Codex 无法自足等限制）。它假设会话是单线性分支；多智能体并行会打乱 lane key。它假设模型/key 不变；切换就整段前缀失效。
- claude-code-cache-fix 的 forward 模式要本地 CA 终止 TLS，这是**安全风险**；它假设 Anthropic 的消息形状，换 provider 就不适用。
- 两者都假设「压缩」和「缓存」是两个可独立优化的层；实际上压缩若改写历史块，缓存立刻失效。

**我们已有 vs 我们没有**：有 `context/optimize.rs` 的稳定前缀切分（`leading_stable_prefix` 是唯一权威）、`agent/prefix_scope.rs` 的团队共享前缀缓存、`model/prompt_layout.rs` 的五段装配与指纹、`model/prompt_cache_audit.rs` 的逐段 diff（**模块头自述尚未接线**）、`model/llm.rs:1023` 起的 Anthropic `cache_control` 断点、`gateway/cache.rs` 的客户端/服务端命中率分开上报、`cache/semantic.rs` 的三层语义缓存。**没有**：运行时缓存回归守卫、miss 归因枚举、压缩与缓存的协同约束、跨轮 `prefix_fingerprint` 漂移测试。

**强化方案（比它多走两步）**：

1. **接线而不是新造**：把 `prompt_cache_audit::compare` 接进 `model/llm.rs` 的请求装配路径，每轮记录 `prefix_fingerprint` 与 `CacheVerdict`（Identical / AppendOnly / StablePrefixLost）。`prompt_layout.rs` 负责装配，`prompt_cache_audit.rs` 负责诊断，两者已有明确分工，不要合并。
2. **归因**：扩展 `gateway/cache.rs` 的 `cache.status`，新增 `miss_reasons: { prefix_changed, ttl_expired, model_switch, key_switch, provider_unsupported, unknown }`，并写 `cache.attribution` 事件。这样前端不再只显示一个命中率数字，而是能回答「这次为什么没命中」。
3. **压缩协同**：压缩只允许「尾部追加摘要节点」或「在 cache breakpoint 之后替换」，**禁止改写稳定前缀内的块**；`compaction_policy.rs` 的阈值计算接进 `session.rs:812`，压缩前后都跑一次 `prompt_cache_audit`，若判定 `StablePrefixLost` 就拒绝本次压缩。
4. **回归守护**：加一条 golden conversation 测试：固定 system/tools/前 3 轮，连续装配 10 次，`prefix_fingerprint` 必须逐字节相同；CI 门禁失败即阻断。这比 claude-code-cache-fix 的「代理监控」更根本——我们在请求源头就保证稳定。
5. **避开它们的坑**：我们**不需要代理**（请求回路是我们自己的），所以不引入 MITM CA、不 monkey-patch 客户端、不维护 20 条 lane；也**不**照抄 95–97% 的数字，先测我们自己的基线再定目标。

**分档**：直接借鉴（请求规范化 + 归因报表 + golden 测试）+ 改造后借鉴（压缩与缓存协同）。

**第一步改哪个文件**：`core/src/model/prompt_cache_audit.rs`（把它从纯函数接进 `model/llm.rs` 的装配路径；模块头已写明「尚未接线」，这是最小改动）。

**量化对照**：

| 指标 | 测法 | 目标 |
|---|---|---|
| 稳定前缀命中率 | `gateway/cache.rs` 的 `server_cache_hit_rate` | 先测基线，目标 ≥90%（长会话稳态） |
| 指纹漂移 | golden conversation 连续 10 次装配 | 0 次 |
| miss 归因覆盖率 | 抽样 100 次 miss | ≥90% 有明确 reason |
| 每会话 token 成本 | 同任务前后对照 | 降 ≥30% |
| 压缩导致的缓存失效 | 压缩前后 `CacheVerdict` | 0 次 `StablePrefixLost` |
| 压缩自身开销 | 压缩调用 token / 总 token | ≤2% |

---

### T5 `rullerzhou-afk/clawd-on-desk` — 桌宠 / 桌面壳 UI

**一句话**：桌宠不是装饰，是长任务的**环境状态显示器 + 审批遥控器**；关键是「一眼看懂 + 不打断」。

**设计意图**：用户启动长任务后会离开窗口；他需要在不切换应用的情况下知道「在跑 / 卡住 / 等审批 / 完成」。clawd-on-desk 用 12 种动画状态把 agent 生命周期外化，并在宠物旁弹出审批气泡、会话 HUD 和多会话看板；离开桌面时还能经 Telegram/飞书远程批准。它把「可爱」当载体，把「状态可读性」当产品。

**它的假设与失效条件**：

- 假设能解析 20+ agent 的 hooks/logs；日志格式一变就错，且读日志有隐私风险。
- 假设 Electron 的体积/内存可接受；我们是 Tauri，不能照搬。
- 假设单机单用户；多用户/远程桌面下 HUD 和通知会互相干扰。
- 通知疲劳：状态抖动会频繁弹气泡；没有节流就会变成骚扰。
- **AGPL-3.0**：代码不能抄进我们的仓库，只能重写交互与视觉思路。
- 遮挡：小屏 + 多面板时宠物会挡住正文；它自己也要处理 mini 模式与边缘停靠。

**我们已有 vs 我们没有**：有 Tauri overlay（`gui/src-tauri/src/lib.rs:686` `pet_overlay_show`，含 WebGL 回退与 QA 脚本）、`webui/src/components/pet/`（`petBrain.ts` 已有 mood/arousal 状态机、`petOcclusion.ts`、`PetCapabilityCard.vue`、`pet3d/`）、真实 `session.event.progress` 接线、审批 REST（`gateway/approvals.rs`）。**没有**：把「会话生命周期」统一成 typed 状态机、多会话并排 HUD、mini/edge 模式、远程审批聚合、状态变化的读屏播报。

**强化方案（比它多走两步）**：

1. **事件源换成 typed 契约，不解析日志**：扩展 `session.event.progress` 字段（`stage`、`active_tools`、`pending_approvals`、`subagent_count`、`last_error_code`、`token_budget_pct`），壳侧只透传；`petBrain.ts` 增加 `agentState` 维度（`idle | listening | thinking | tool_running | waiting_approval | blocked | juggling | done | sleeping | offline`），mood 仍由 `petBrain` 管，两者解耦。
2. **审批气泡**：复用 `gateway/approvals.rs` 的 `GET /api/approvals` + `POST /api/approvals/resolve`；批准/拒绝必须带 `clientRequestId` 幂等，避免重复裁决；气泡只显示「工具名 + 风险等级 + 一句人话」，不显示 prompt 原文（隐私）。
3. **窗口模式**：`full | mini | edge` 三态；mini 只保留状态色环 + 待审批数；edge 贴边半隐藏。复用 `petOcclusion.ts` 做遮挡检测，1024×550 下不得压住 composer/底栏（我们已有窄屏预算规则）。
4. **避开它的坑**：不读日志、不解析终端输出、不引入 Electron；通知做节流（同一状态 10s 内不重复）+ 免打扰时段；AGPL 代码零复制，只重写交互；远程审批作为可选能力（走已有 Lark 插件），默认关闭。
5. **比它更好的一点**：事件溯源。每次状态变化写 `pet.state.changed`（含 `from/to/event_id/reason`），可回放、可单测；再用脚本化事件序列做 100% 状态准确率门禁。clawd-on-desk 的状态来自 hooks/logs，不可回放。

**分档**：改造后借鉴（AGPL-3.0，**禁止抄代码**；只借鉴状态机、审批气泡、mini 模式的产品思路）。

**第一步改哪个文件**：`webui/src/components/pet/petBrain.ts`（在现有 mood 状态机上叠加 `agentState` reducer，输入仍是 typed 事件）。

**量化对照**：

| 指标 | 测法 | 目标 |
|---|---|---|
| 状态准确率 | 50 条脚本化事件序列 | 100% |
| 事件→视觉延迟 p95 | 埋点 | <150ms |
| 漏审批数 | 长任务回放 | 0 |
| 遮挡违规 | 1024×550 / 1366×768 截图对比 | 0 |
| 通知重复率 | 10 分钟长任务 | ≤1 次/状态 |
| 空闲 CPU | 60s 无事件 | <1% |

---

## 3. 直接可抄的三件小事（技能 / 安装 / 壳）

这三件不需要 Top 5 级别的改造，做完就能拿到收益；仍然给出「第一步改哪个文件」。

### 3.1 技能格式对齐 `anthropics/skills`

- **抄什么**：`SKILL.md` + frontmatter（`name`/`description`/`allowed-tools`/`version`）+ 渐进披露（正文按需加载，脚本/引用/资产分层）。
- **我们已有**：`core/src/skills/loader.rs` 已经扫 `SKILL.md`，有 512KB 上限、4000 字符注入上限、`SkillInstallScanner` 安全扫描；`registry.rs` 有来源与注册表。
- **缺什么**：规范版本化、`allowed-tools` 的最小权限声明、许可证/来源审计（`anthropics/skills` 本轮 API 返回 **license=null**，不能假定可复制代码）。
- **第一步**：`core/src/skills/loader.rs` 增加 frontmatter 字段解析与校验；`registry.rs` 增加 `version`/`license`/`source_url` 字段。
- **验证**：加载 100 个真实技能，字段解析成功率 100%；无许可证技能在安装时给出阻断/告警而不是静默通过。

### 3.2 技能分发与预设 `xingkongliang/skills-manager`

- **抄什么**：中央库（默认 `~/.skills-manager`）、marketplace、preset（一键启停一组技能）、global/project/agent 三档工作区、备份/多设备同步、让 agent 自己管理技能。
- **我们已有**：`skills/registry.rs`、`gateway/market.rs`（本地清单 + 技能市场 + 安装/升级/审计/导入导出/源管理，离线静态表）。
- **缺什么**：preset 与版本锁；「同一技能部署到多个 agent scope」的冲突检测；同步的冲突解决。
- **第一步**：`core/src/skills/registry.rs` 加 `preset_id` 与 `scope`；`gateway/market.rs` 的安装路径写 `source_url + version + license`。
- **验证**：同一技能装到 3 个 scope，启停互不影响；preset 应用/回滚可重放；冲突时给出明确错误码。

### 3.3 安装与自更新 `velopack` + `tauri-apps/plugins-workspace`

- **抄什么**：delta 包（只下变化部分）、安装器/更新器分离、无 UAC 提示、失败回滚；官方 Tauri 插件优先（updater / single-instance / window-state / store / log），别自研。
- **我们已有**：`gui/src-tauri/tauri.conf.json:33` 已开 `createUpdaterArtifacts`，`:73` 有 updater endpoints；`scripts/package_app.cmd` 负责打包。
- **缺什么**：delta 更新、回滚通道、灰度/分渠道、更新失败自愈、安装后体检（sidecar 启动冒烟已有 `check-sidecar-boot.py`）。
- **第一步**：`gui/src-tauri/tauri.conf.json` 增加 updater 渠道与公钥配置校验；`scripts/package_app.cmd` 产出 delta 元数据（若 Tauri 不支持，先在打包层做文件级 diff 清单，客户端按清单增量下载）。
- **验证**：更新包体积降 ≥60%；更新成功率 ≥99%；失败回滚 ≤30s；sidecar 冒烟 3/3 通过。

---

## 4. 反例清单：这些坑我们不要踩

| 反例 | 它踩的坑 | 我们的做法 |
|---|---|---|
| `ruvnet/ruflo` | README 徽章 alt 文本自述「Illustrative download counter starts at 98,000,000 and adds varied amounts each second」——营销数字可以动画化；star 高不代表机制强 | 不看 star 做决策；以机制、许可证、可验证指标为准 |
| `ranxianglei/billion-context` 的代理架构 | 为适配 20+ 客户端维护 lane、MITM CA、baseURL 改写；桌面端会绕过，版本漂移就断 | 我们拥有请求回路，**在源头做规范化**，不做代理、不 MITM |
| `cnighswonger/claude-code-cache-fix` forward 模式 | 本地 CA 终止 TLS，安全风险高 | 只借「规范化 + 监控」思想，不引入 CA |
| `cft0808/edict` | 12 个固定角色（描述写 9 个，README 写 12 个，自身文档漂移）；简单任务也被全套流程拖慢；封驳可无限循环 | 角色按任务推导；评审按 hazard 分级；封驳 N 轮上限 + 降级 |
| `Kocoro-lab/Shannon` | Temporal + PostgreSQL + Redis + 4 服务，部署重量级；桌面端不适合 | 借「硬预算 + 可重放」，用我们的 `harness.db`/事件日志做轻量版 |
| `mem0ai/mem0` 的榜单 | README 明说托管版含闭源优化，开源 SDK 只能「方向相似」，不能拿它的分数当我们的基线 | 只用自己的内部评测集；不引用厂商分数 |
| `anthropics/skills` | GitHub API `license=null`；没有许可证就不能复制代码 | 只对齐格式与字段，代码全部自写；安装时做许可证审计 |
| `rullerzhou-afk/clawd-on-desk` | AGPL-3.0 + Electron + 解析 20+ agent 日志 | 不抄代码、不解析日志、不引入 Electron；改为 typed 事件 |
| `OpenPetsHQ/openpets` | 桌宠平台化（插件、游戏、提醒）容易 scope creep，偏离「工作台状态显示」 | 只做状态/审批/会话三件事，插件沙箱后置 |

---

## 5. 落地顺序（按「先接线、后新建」排）

> 不给时间估算，只给依赖顺序与完成判据。每一阶段都必须带门禁与指标，否则不进下一阶段。

### 阶段 A：把休眠机制接活（改动最小、收益最大）

1. `prompt_cache_audit` 接进 `model/llm.rs` 装配路径；`gateway/cache.rs` 加 miss 归因。
2. `compaction_policy` 接进 `session.rs:812` 的 `compact()`；压缩前后跑 `prompt_cache_audit`。
3. `tools/reliability.rs` 的 failure policy 默认开（保留只读才重试红线）。
4. `orchestration/task_state.rs` 接进 `plan/runner.rs`，替换「产物缺失即 cancel 全 run」。
5. `memory/temporal.rs` 从默认关改为按项目可选开。

**完成判据**：golden 前缀指纹 0 漂移；重复副作用 0/1000；窗口违规 0；`cargo test` 全绿；clippy 零警告。

### 阶段 B：新建三个能力（按 T1/T2/T3）

1. `context/lcm.rs`（无损 DAG + 回查工具）→ 接 `session.rs`。
2. `mcp/federation.rs` + 虚拟工具集 → 接 `mcp/registry.rs`。
3. `team.rs` 的 `ReviewGate` + `task_state` DAG 调度 → 接 `plan/runner.rs`。

**完成判据**：T1/T2/T3 的量化表各拿到基线对照；新增能力都有开关与关闭态等价测试。

### 阶段 C：UI 与安装（按 T5 / §3.3）

1. `petBrain.ts` 加 `agentState` reducer + mini/edge 模式；审批气泡幂等。
2. Tauri updater 加渠道/回滚/增量清单；官方插件补齐 single-instance/window-state。

**完成判据**：状态准确率 100%；漏审批 0；更新成功率 ≥99%；遮挡 0。

### 全阶段门禁

- 每条改动必须有「关闭态与旧行为逐字节等价」的测试（本仓库已有此纪律）。
- 每条新机制必须有可量化指标，不能只写「已实现」。
- 涉及许可证的代码零复制；只借鉴思想/格式/架构。
- 完成后按 `AGENTS.md` §8 跑 `bash scripts/verify.sh --clean --all`，`[SKIP]` 不算通过。

---

## 6. 量化基线：现在就能测的三个数

| 指标 | 现有数据源 | 用途 |
|---|---|---|
| 客户端/服务端前缀命中率 | `core/src/gateway/cache.rs` 的 `client_hit_rate` / `server_cache_hit_rate`；`model/llm.rs:2846` 的 `prompt_cache_hit_tokens` | T4 的基线；先测两周再定目标 |
| 工具账本状态 | `core/src/tools/reliability.rs` 写的 `tool-ledger.db`；doctor 的 `tool_ledger` 项 | T2 的重复副作用/Unknown 率 |
| 运行回放摘要 | `core/src/harness/ledger.rs` 的 `replay_digest`（只串业务字段，不含时间戳） | T3 的审计完整率与可重放性 |

建议再加两个内部评测夹具（不进生产路径）：

- **坏计划集**：50 条人工标注的坏计划（缺验收条件、依赖成环、写操作无回滚），用于测评审门的精确率/召回率。
- **长会话回放集**：200 轮真实会话（含工具失败、模型切换、压缩），用于测窗口违规、召回率、缓存命中与 token 成本。

---

## 7. 方法与卡点（诚实标注）

1. **本轮没有 S 级证据**。用户要求「不 clone 大仓库到 D 盘；确需读代码用 E 盘浅克隆」。本轮只做「值不值得」判断，README + 元数据已足够；因此所有机制结论按 R/D 标注。若进入实施，需要按下面清单在 E 盘 `--depth 1` 浅克隆、读完即删：
   - `Martian-Engineering/lossless-claw`（LCM DAG 与工具实现）
   - `IBM/mcp-context-forge`（虚拟 server / TOOL 压缩 / 重试边界）
   - `cft0808/edict`（`_VALID_TRANSITIONS` 与 `audit.py`）
   - `ranxianglei/billion-context`（acp-kernel 压缩与 cache report）
   - `rullerzhou-afk/clawd-on-desk`（仅读状态机与审批气泡，AGPL 不抄）
2. **许可证风险**：`anthropics/skills` 与 `modelcontextprotocol/servers` API 返回 `license=null`；`billion-context`、`claude-code-cache-fix`、`hot-updater` 为 `NOASSERTION`。这些仓库只能借思想/格式，不能复制代码。
3. **star 不能当质量**：`ruflo` README 自述下载计数是动画示意；本轮未做刷星审计。表里 star 只用于「热度参考」，判断依据是机制、许可证、可验证指标。
4. **搜索配额**：本轮 20 组 Search 查询，结束时 `search` 剩余 30（未触发限流）；`core` 剩余 4915。若后续要扩量，注意 Search API 30 次/分钟的限制。
5. **未做**：未 clone、未 fork、未提 PR、未安装依赖、未修改任何源码；未对任何仓库做安全审计。

---

## 8. 附：本轮检索式（可复现）

```
multi-agent orchestration in:name,description stars:>500 pushed:>2026-01-01
agent harness in:name,description stars:>200 pushed:>2026-01-01
ai agent framework in:name,description stars:>3000 pushed:>2026-01-01
mcp gateway in:name,description stars:>200 pushed:>2026-01-01
tool call retry in:name,description stars:>50 pushed:>2026-01-01
prompt caching in:name,description stars:>50 pushed:>2026-01-01
prefix cache llm in:name,description stars:>20 pushed:>2026-01-01
agent skills in:name,description stars:>300 pushed:>2026-01-01
claude skills in:name,description stars:>100 pushed:>2026-01-01
agent memory in:name,description stars:>1000 pushed:>2026-01-01
context compression in:name,description stars:>200 pushed:>2026-01-01
context engineering in:name,description stars:>500 pushed:>2026-01-01
conversation distillation in:name,description pushed:>2026-01-01
desktop pet in:name,description pushed:>2026-01-01
agent desktop app in:name,description stars:>500 pushed:>2026-01-01
tauri app in:name,description stars:>2000 pushed:>2026-01-01
ai chat ui in:name,description stars:>3000 pushed:>2026-01-01
coding agent in:name,description stars:>2000 pushed:>2026-01-01
self update in:name,description stars:>1000 pushed:>2026-01-01
llm gateway in:name,description stars:>1000 pushed:>2026-01-01
```

> 说明：`conversation distillation` 的独立仓库几乎都是 0–17 star 的实验品，没有可用机制；该能力主要内嵌在 harness 里（本轮的 `lossless-claw`、`claude-mem`、`billion-context` 三件套已覆盖）。
