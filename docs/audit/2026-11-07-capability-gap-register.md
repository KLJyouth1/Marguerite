# Marguerite 能力面完整度普查与缺口登记

日期：2026-11-07。范围：从当前工作树源码反推能力，不以官网、CHANGELOG 或设计文档单独充当实现证据。覆盖 `core/`、`pyengine/`、`workbench/`、`webui/`、`gui/`、`website/`、`scripts/` 与既有审计。

## 0. 口径与结论

- **已有**：实现与真实调用入口均存在；不等于本轮已做外部服务、真机或全量测试验收。
- **半成品**：只有局部模块、双实现未收敛、生产链未接、生命周期缺段，或结果可追溯性不足。
- **不存在**：本次对产品源码与技能入口检索后未见该能力；不是对第三方生态的否定。
- **未证实**：有代码或声明，但缺少足够静态/运行证据，不作完成判断。
- 成本：**小** = 单模块及测试；**中** = 2–4 个模块或前后端契约；**大** = 跨引擎协议、数据迁移、外部授权或操作系统能力。成本不是工期。
- 本轮只做静态普查时，不把历史测试计数冒充本轮结果；新增改动单独记录红绿证据。

结论：仓库不是“缺所有底座”。审批、审计链、文件/会话导出、局部版本回滚、持久任务与定时、用量台账、IM/浏览器/MCP、知识检索均已有真实实现。最影响其它能力成立的不是再堆工具，而是：**统一任务执行语义、统一产物身份与版本、知识引用/更新闭环、Bad Case 到回归的回路、跨引擎追踪**。

## 1. 知识与检索

| 子能力 | 现状 | 证据位置 | 缺口 | 补上之后谁受益 | 成本 |
|---|---|---|---|---|---|
| 文本摄取 | 已有 | `core/src/kb/gateway.rs:479-627`：参数校验、段落去噪、哈希去重、入库、图谱、审计、持久化；`:734-809`：工作区文件摄取 | 主 KB 文件入口只 `read_to_string`，不是通用文档解析器；拒绝信息统一成 `KB_INVALID_PARAMS`，格式边界不清晰 | 所有知识用户与 Agent | 中 |
| 格式覆盖 | **半成品** | `core/src/kb/gateway.rs:783-788`：主 KB 仅 UTF-8 文本；`pyengine/src/opensquilla/contracts/attachments.py:16-26,34-53`：PDF/Office/邮件附件抽取面；`workbench/backend/marguerite_workbench/file_intel.py:3-17,60-67`：代码/Markdown 分节 | 不是仓库没有 parser，而是主 KB 未复用附件抽取结果；PDF/DOCX/PPTX/XLSX 的页码、表格与标题结构未映射成 KB 来源和 chunk | 科研、办公、代码用户 | 中 |
| 切分 | 半成品 | `core/src/kb/store.rs:180-209,216-239`：段落优先、长段落按词滑窗，400/80 参数 | 无空白字符的长中文段落不能按预期滑窗；缺标题层级、页码与原始字符偏移 | 中文长文档、精确引用 | 小 |
| 索引与持久化 | 已有 | `core/src/kb/store.rs:388-465`：版本化 JSON、原子写回、加载与 ID 续接；`core/src/kb/gateway.rs:98-120`：进程级单例与持久化状态 | 单 JSON 全量写回，规模大时成本与并发语义有限；不是多库/多租户索引 | 离线、本地知识用户 | 中 |
| 检索 | 已有 | `core/src/kb/store.rs:468-540`：BM25；`core/src/kb/hybrid.rs:135-254`：向量与 RRF；`core/src/kb/gateway.rs:429-477`：混合 RPC | 混合检索每次克隆 KB 并重建向量；向量结果元信息仍依赖 BM25 路补全 | 模糊查询、多语言查询 | 中 |
| 引用注入 | 半成品 | `core/src/tools/skill_tools.rs:485-516`：`kb_search` 已注册并把结果返回工具循环；`:117-120` 与 `core/src/orchestration/mod.rs:656-662`：真实注册链 | 工具结果只有标题/分数/正文，没有稳定 source ID 和 chunk 定位；模型难以给出可点击、可复核引用 | 所有依赖知识回答的 Agent | 小 |
| 引用回链 | **不存在（主 KB 稳定回链）** | `core/src/kb/store.rs:22-36`：结果与 Chunk 仅 doc/title/text；`core/src/research/pipeline.rs:126-135`：KB 来源的 `source_url` 为空 | 没有 `kb://doc/chunk`、源文件 URI、chunk 序号或原文位置；Workbench 的 section 引用是另一套局部能力 | 审计、科研、企业知识问答 | 小 |
| 更新与失效 | 半成品 | `core/src/kb/store.rs:273-332`：已有 mtime/size 增量重建与删除；`core/src/kb/gateway.rs:122-214`：启动漂移标记 | 显式刷新未暴露到主 RPC；再次 `kb.ingest_file` 同路径不会先摘除旧文档（`:789-803`），旧正文仍可被检索；删除也未同步摘图谱 | 经常改文档的用户 | 小 |
| 删除 | 半成品 | `core/src/kb/gateway.rs:649-669`：删除文档与分块并持久化；`core/src/kb/graph.rs:255-265`：图谱支持按文档摘除 | 网关删除没有调用图谱 `remove_document`，留下图谱侧陈旧知识 | 隐私删除、知识维护 | 小 |
| 权限与隔离 | 半成品 | `core/src/kb/gateway.rs:672-732`：摄取路径限制；`:479-486,649-653`：写/删 RBAC；`:46-58,98-105`：全局数据目录单库 | 文件读取有根约束，但知识库不是按 workspace/project 分库；检索没有来源级 ACL 继承模型，跨项目知识可能同库混放 | 多项目、团队与企业用户 | 大 |

**知识链判定**：已有“文本摄取 → 去噪/切分 → 索引 → BM25/混合检索 → `kb_search` 工具结果注入”的实质链路，不是上传壳。未闭环的是**稳定引用、同路径更新失效、图谱同步删除、格式解析与来源权限继承**。本轮优先补前三项中不需要跨引擎改造的部分；PDF/Office 解析和来源 ACL 不在本轮宣称完成。

## 2. 工件与版本

| 子能力 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| 产物管理 | 半成品 | `core/src/gateway/artifacts.rs:26-69`：分页、详情与磁盘存在性；`core/src/tools/file_change.rs:193-196,413-463`：Rust 内存台账及读取；`pyengine/src/opensquilla/artifacts.py:1263-1273`：另一套磁盘产物库 | Rust 重启后内存台账不可作为持久资产库；双引擎身份与血缘未统一 | 全部产物用户 | 中 |
| 版本快照 | 半成品（局部已有） | `core/src/tools/versions.rs:52-95`：文件 `.versions`；`core/src/session/rollback.rs:131-220`：SideGit；`core/src/gateway/media_edit.rs:1-9`：媒体独立版本链 | 文件、回合、媒体各自版本模型，缺统一产物版本视图与保留策略 | 编码、剪辑、长任务 | 中 |
| 回滚 | 半成品（局部已有） | `core/src/tools/versions.rs:142-161`；`webui/src/features/turn-changeset/useTurnChangeSet.ts:149-213`；`workbench/backend/marguerite_workbench/file_intel.py:364-377` | VersionManager 生产回滚入口不完整；无 before 的产物不能统一回滚；Workbench 主要是备份 | 误改恢复、评审 | 中 |
| 差异对比 | 已有（文件/回合） | `core/src/gateway/session_changes.rs:35-132`；`workbench/backend/marguerite_workbench/file_intel.py:248-255` | 任意两个产物版本/快照的统一对比 **不存在**；当前主要是变更级 diff | 评审、审计 | 中 |
| 导出 | 已有（限定范围） | `core/src/gateway/sessions_portability.rs:183-197,380-402`；`core/src/sandbox/snapshot.rs:71-190` | 单件、会话与工作区导出已有；批量产物及全版本导出不存在 | 分享、迁移、备份 | 小 |

## 3. 任务与调度

| 子能力 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| 后台任务 | 半成品 | `pyengine/src/opensquilla/gateway/task_runtime.py:1700-1729`：生产并发；`core/src/gateway/queue_rpc.rs:99-116`：Rust 状态入口 | Rust `queue.start` 只改状态，通用 worker 主要在测试实例化；不能把状态机等同真实执行 | 长 Agent 任务 | 大 |
| 持久队列 | 半成品（多套均落盘） | `core/src/automation/task_queue.rs:353-484`；`pyengine/src/opensquilla/session/storage.py:800-824` | Backlog、long_running、py 任务台分裂；统一恢复入口与跨引擎任务身份不存在 | 重启续办、运维 | 大 |
| 定时 | 已有（双实现） | `core/src/schedule/runner.rs:219-293`；`pyengine/src/opensquilla/scheduler/engine.py:268-275`；`pyengine/src/opensquilla/gateway/rpc_cron.py` | Rust 提醒与 py cron/every/at 不共用执行队列、重试和任务视图 | 自动化用户 | 中 |
| 重试 | 半成品 | `pyengine/src/opensquilla/scheduler/jobs.py:123-140,320-383`：定时错误分类与退避；`core/src/persistence/task_queue.rs:213-233` | 通用 Rust 队列重试未接生产；外部付费任务不能套用普通自动重试 | 弱网、长任务 | 中 |
| 取消 | 已有（局部真实） | `pyengine/src/opensquilla/gateway/task_runtime.py:2085-2185`；`core/src/orchestration/cancel.rs:89-117` | `queue.cancel` 仅改状态； queued/running/remote 的取消语义未统一 | 停止控制、成本安全 | 中 |
| 断点续跑 | 半成品（局部已有） | `core/src/agent/stream_loop.rs:454-488`；`core/src/plan/checkpoint.rs:51-124`；`pyengine/src/opensquilla/engine/task_checkpoints.py:1-17` | 回合与计划有断点，但通用任务没有统一精确 checkpoint；部分恢复仍是整任务重发 | 崩溃恢复、长程任务 | 大 |

## 4. 评测与质量

| 子能力 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| 评测集 | 半成品 | `scripts/bench/capability/README.md:29-73`；`pyengine/src/opensquilla/cli/swebench_cmd.py:179-205` | 离线路由集与 SWE-bench 入口在；缺统一任务语义评分、持续报告和全能力面数据集 | 模型、质量团队 | 大 |
| 回归裁决 | 半成品 | `core/src/gateway/selfevolve.rs:182-205`；`core/src/harness/meta.rs:955-971` | 逐任务门函数已有，但 RPC/生产链未自动提供逐任务回放数据，不能等同于持续自动回归 | 发布、工具研发 | 大 |
| 工程门禁 | 已有 | `scripts/verify.sh:1014-1080,1519-1574` | 全栈门禁真实；部分 py 测试树未进门禁，门禁绿不等于能力全覆盖 | 研发、发布 | 中 |
| Bad Case 沉淀 | 半成品 | `core/src/harness/meta.rs:85-107,210-220`；`webui/src/views/EvolveView.vue:105-140` | 失败抽取与 Evolve 页在；**Bad Case 一键转回归集不存在**，基线/候选 JSON 仍靠人工 | QA、技能与模型维护者 | 中 |

## 5. 可观测

| 子能力 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| 日志 | 已有 | `pyengine/src/opensquilla/gateway/boot.py:1867-1924`；`pyengine/src/opensquilla/gateway/rpc_logs.py:185-262` | structlog、滚动与 tail/status 已有；Workbench 与双引擎检索/保留策略未统一 | 支持、运维 | 中 |
| 链路追踪 | 半成品 | `pyengine/src/opensquilla/observability/trace.py:30-42,83-107,122-157`；`core/src/events/envelope.rs:293-320` | Python 有 trace_id/parent_run_id 事件链，Rust 有 trace_id 信封；**span/OTLP/跨引擎父子链不存在**，全仓检索未见 OpenTelemetry/OTLP | 性能、故障定位 | 大 |
| 成本与用量 | 已有 | `core/src/usage/mod.rs:78-99,163-199`；`webui/src/views/UsageView.vue:38-109` | 真实 token 台账与面板已有；静态价格估算不等于真实账单，双引擎成本未完全对账 | 用户、FinOps | 中 |
| 异常告警 | 半成品 | `core/src/usage/mod.rs:712-773`；`pyengine/src/opensquilla/scheduler/delivery.py:374-410` | 预算事件和 Cron 失败投递已有；普通 turn/provider 异常统一阈值、去重、升级与外部通知不存在 | 值班、运维 | 中 |

## 6. 工具与技能

| 子能力 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| 安装 | 半成品 | `core/src/gateway/skills.rs:512-539`；`pyengine/src/opensquilla/skills/hub/installer.py:74-208` | Python 有扫描/锁文件安装链，Rust YAML 安装先抢答；社区安装双路径未收敛 | 技能用户 | 中 |
| 版本 | 半成品 | `core/src/gateway/skills.rs:52-69,393-455`；`pyengine/src/opensquilla/gateway/rpc_skills.py:635-665` | Rust 更新是正文编辑、Python 是重装；缺统一 semver、升降级与锁文件策略 | 技能维护者 | 中 |
| 权限 | 半成品 | `pyengine/src/opensquilla/tools/policy/checks.py:223-334`；`core/src/plugins/manifest.rs:117-162` | 工具/RPC 权限真实；技能 capabilities 主要是声明，插件权限登记不等于全运行强制 | 安全管理员 | 大 |
| 沙箱 | 已有（边界有限） | `pyengine/src/opensquilla/sandbox/backend/__init__.py:81-136`；`pyengine/src/opensquilla/sandbox/integration.py:18-27` | OS 后端与失败关闭存在；文件工具仍有进程内闸门路径，不是所有工具都处于内核沙箱 | 高风险工具用户 | 大 |
| 市场/注册中心 | 半成品 | `pyengine/src/opensquilla/skills/hub/defaults.py:19-35`；`core/src/gateway/market_remote.rs:134-158`；`website/market.html:15-31` | ClawHub/GitHub 源真实；**官网真实可下载 bundle 市场不存在**，当前明确是占位空态 | 技能生态 | 中 |
| 更新/卸载/依赖 | 半成品 | `core/src/gateway/skills.rs`；`pyengine/src/opensquilla/skills/hub/deps.py:252-299` | Rust 更新/卸载可能遮蔽 Python 社区链；node/go/apt 等依赖声明缺统一执行器 | 技能用户、运维 | 中 |

## 7. 集成面

| 连接器 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| IM | 已有 | `pyengine/src/opensquilla/channels/registry.py:179-248`；`pyengine/src/opensquilla/gateway/rpc_channels.py:327-418`；`webui/src/views/ChannelsView.vue:97-117` | Slack/Telegram/Discord/飞书等适配真实；部分通道仍实验或隐藏，不能一概算生产验收 | 分布式团队 | 中 |
| 邮件 | **不存在（内置连接器）** | `pyengine/src/opensquilla/engine/runtime.py:2650-2748`：只有 EML/MBOX/MSG 附件解析；产品源码未见 SMTP/IMAP 账户链 | 无 SMTP/IMAP/Gmail/Outlook 授权、收发与同步；可外挂 MCP，不等于内置 | 办公用户 | 大 |
| 日历 | **不存在（内置连接器）** | `pyengine/src/opensquilla/channels/manager.py:196-201`：厂商 docs/drive/calendar 交由平台 MCP；Cron 技能只是调度 | 无 CalDAV、Google/Outlook Calendar 读写与授权 | 办公、自动化 | 大 |
| 代码托管 | 半成品 | `pyengine/src/opensquilla/contrib/codetask/inputs.py:103-150`；`pyengine/src/opensquilla/skills/bundled/github/SKILL.md:38-113` | gh 读取 issue 真实，PR/CI 多为技能指引；通用 GitHub/GitLab/Gitee 管理连接不统一 | 开发者 | 中 |
| 云盘 | **不存在（内置连接器）** | 产品源码命中主要是卸载保护与 `channel:drive` 工具组，未见 Drive/OneDrive/Dropbox/WebDAV 授权同步 | 无账户授权、文件管理、增量同步；外挂 MCP 不能记为内置 | 办公、资产用户 | 大 |
| 浏览器 | 已有 | `core/src/browser/mod.rs:276-430`；`core/src/browser/gateway.rs:64-102`；`webui/src/components/workbench/BrowserCdpPanel.vue` | 面板与 Agent 会话未完全统一；依赖本机 Chromium，真实 Chrome 用例未作为本轮证据 | 浏览器智能体 | 中 |
| MCP | 已有 | `core/src/mcp/client.rs:212-255`；`pyengine/src/opensquilla/mcp/discovery.py:70-159`；`webui/src/views/McpView.vue:38-100` | Rust/Python 双栈配置与生命周期未统一；FastMCP 服务端有可选依赖 | 集成商、工具生态 | 中 |

## 8. 安全与合规

| 子能力 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| 敏感操作二次确认 | 已有 | `core/src/guard/approval_policy.rs:287-378,715-893`；`core/src/gateway/approvals.rs:186-239` | deny/ask/allow 与审批队列真实；普通写入与部分网络动作可直通，需持续核验提权旁路 | 用户、运维 | 中 |
| 密钥管理 | 半成品 | `core/src/credentials/mod.rs:216-229,320-339`；`core/src/vault/mod.rs:57-110` | 加密、原子写与私有权限已有；Grant 仍有明文面，主密钥与密文同盘，未统一 OS 钥匙串和轮换 | 用户、企业合规 | 大 |
| 审计留痕 | 已有 | `core/src/audit_store/mod.rs:59-106,122-197`：append-only、触发器与哈希链 | 多栈审计并存，Python best-effort；统一留存、查询导出与外部防篡改锚点不足 | 管理员、审计员 | 中 |
| 数据留存与删除 | 半成品 | `core/src/gateway/sessions.rs:773-823`；`core/src/gateway/memory.rs:371-375` | 会话删除与记忆软删分散；全量清除、物理删除、保留期限与删除证明未闭环 | 隐私用户、合规 | 大 |
| 隔离 | 半成品 | `core/src/security/os_sandbox.rs:10-15,212-240`；`core/src/sandbox/provider.rs:197-228` | 默认进程护栏不是内核边界；Windows AppContainer 与生产 RLS 未证实 | 用户、企业安全 | 大 |

## 9. 分发与商业

| 子能力 | 现状 | 证据位置 | 缺口 | 受益者 | 成本 |
|---|---|---|---|---|---|
| 官网 | 已有 | `.github/workflows/pages.yml:22-48`；`website/download.html:24-60` | 官网与 Releases 入口真实；线上资产可下载性、价格与支付状态需按发布日单独验收 | 潜在用户、运营 | 小 |
| 授权 | 已有（限定范围） | `gui/src-tauri/src/licensing.rs:765-889,910-995`；`server/app/license_api.py:136-216` | 授权实施主要约束私有资产，不是全产品席位控制；支付、发票、商业支持流未统一 | 商业运营、付费用户 | 中 |
| 更新 | 半成品 | `gui/src-tauri/tauri.conf.json:31-84`；`.github/workflows/release.yml:15-18,91-142` | Tauri updater 配置存在；发布 CI 的桌面构建、签名 latest.json 与真实增量更新链未证实 | 桌面用户、发布运维 | 中 |
| 遥测开关 | 已有 | `pyengine/src/opensquilla/observability/network_policy.py:9-59`；`webui/src/components/settings/SettingsPrivacyPanel.vue:48-60` | 默认 opt-out；Tauri 启动更新检查未纳入同一隐私总开关 | 隐私用户、合规 | 小 |
| 诊断 consent | 已有 | `webui/src/components/DiagnosticsBundleDialog.vue:36-84,111-124`；`pyengine/src/opensquilla/gateway/bundle_routes.py:56-108` | 固定脱敏包与用户确认已有；原文层级选择和逐项预览有限，外发仍需用户另行分享 | 用户、技术支持 | 小 |

## 10. 记忆、模型、多智能体与团队协作（只引用，不重复审计）

本报告不重复检查 `core/src/model/`、`core/src/agent/`、`core/src/memory/`，也不与并行会话修改这些路径。

- 记忆以 [2026-11-07-memory-layer-effectiveness.md](2026-11-07-memory-layer-effectiveness.md) 的最新根修口径为准：正式为 **7 层记忆 + 1 层经验**；八层均有真实路径，但 `tiered` 默认关闭，行为已按会话隔离，短期是末条消息快照而非自动摘要。知识库是独立 RAG 面，不能为了凑层并入记忆楼层。
- 模型/harness 以 [2026-11-07-harness-capability-matrix.md](../research/2026-11-07-harness-capability-matrix.md) 与 [2026-11-07-harness-mechanism-plan.md](../research/2026-11-07-harness-mechanism-plan.md) 为结论来源：工具结果压缩、checkpoint、真实用量字段是长板；生产并行、统一 Schema 校验、上下文预算和效果实测仍是缺口。没有同模型配对实验，不能声称已超越其它 harness。
- 多智能体与团队协作不在本表重新判级；本表中的“任务队列、产物身份、知识权限、跨引擎追踪”是它们共同依赖的底座缺口。

## 11. 缺口分级与实施优先级

| 优先级 | 缺口 | 为什么先/后 | 本轮处理 |
|---|---|---|---|
| P0 底座 | 知识稳定引用、同路径更新失效、工具注入真实性 | 缺它会让“基于知识回答”无法核验，旧知识还会污染后续所有 Agent；现有链可小步修复 | **本轮实施**：chunk/citation 元数据、`kb_search` 引用格式、同路径替换与图谱同步、去重/判噪真实反馈 |
| P0 底座 | Rust 通用队列只改状态、跨引擎任务身份分裂 | 会让定时、重试、取消、续跑和付费任务都建立在不同语义上 | 登记后续独立工作包；需跨 gateway/pyengine，且不能碰本次禁区 |
| P0 底座 | 产物持久身份、统一版本与血缘 | 回滚、差异、导出、评测证据都依赖它；当前 Rust 内存台账重启即失 | 登记后续；先定义统一 Artifact/Revision，不新造媒体专用旁路 |
| P1 高频 | 主 KB 文档解析、结构化分节与来源 ACL | 办公/科研每天碰到，但涉及解析依赖、安全与权限模型 | 本轮明确边界；后续复用已有附件解析与 Workbench 分节，不重写 parser 群 |
| P1 高频 | Bad Case → 回归集自动回路 | 直接决定工具/技能/模型改动是否可持续变好 | 后续中成本项；优先于新增评测平台外壳 |
| P1 高频 | 技能安装/更新/卸载双引擎收敛 | 用户会碰到“显示更新但实际编辑正文”等语义漂移 | 后续中成本项；须统一权威实现与契约测试 |
| P1 高频 | 邮件、日历、云盘原生连接器 | 办公高频且当前明确不存在 | 后续独立连接器包；先完成 OAuth/本地授权、写操作审批与测试账号，不能用技能文档冒充 |
| P1 运维 | 跨引擎 tracing、统一异常告警、真实成本对账 | 长任务与双引擎排障必需，但需要协议和存储改造 | 后续大成本项；先统一 trace/turn/task ID，再考虑 OTLP |
| P2 体验/商业 | 任意版本 diff、批量导出、真实 bundle 市场、更新发布链 | 重要但不构成其它能力的共同前置，且部分依赖发布/签名基础设施 | 分别排入版本、生态和发布工作包 |

## 12. 本轮实施设计与验证登记

选型：保留现有 Rust KB、`kb_search` 与 RPC，不新建第二套 RAG，也不在每轮对话中无条件注入全库。相比“另起 Python 向量服务”可减少双引擎漂移；相比“每轮自动塞库”可避免无关知识、token 膨胀与跨项目泄露。实施范围只含 `core/src/kb/` 与 `core/src/tools/skill_tools.rs` 的测试驱动小改动，不修改 `core/src/plan/runner.rs`、`core/src/gateway/methods.rs` 及并行会话确权目录。

### 12.1 红绿证据日志（进行中）

- RED：`cargo test -p marguerite-core --lib retrieval_exposes_stable_chunk_provenance`，exit **101**；`E:\agent-work\capability-gap-20261107\store-citation-red.log` 与 `store-citation-red-2.log` 明确报 `RetrievalResult` 缺少 `chunk_index / citation / source_path`，证明新用例不是写后假绿。
- GREEN（结构层，2026-11-08）：同一 `retrieval_exposes_stable_chunk_provenance` 复跑 exit **0**，**1 passed / 0 failed / 5833 filtered out**，编译 6m29s；证据 `E:\agent-work\capability-gap-20261107\resume-store-citation.log`。此前测试目标曾被并行工作线的 `model/capability_contract.rs`、`gateway/capability_refs_tests.rs`、`mcp/registry.rs`、`gateway/chat.rs` 在途错误阻断，本线未修改这些他人确权文件。
- RED（闭环组，2026-11-08）：`cargo test -p marguerite-core --lib kb -- --nocapture` exit **101**，共 **233** 个用例，**227 passed / 6 failed / 5602 filtered out**。六个失败与目标一一对应：`kb_search_injects_stable_citations_into_tool_context`、`chunking_splits_long_cjk_paragraph_without_whitespace`、`reingesting_a_changed_file_removes_stale_document_and_graph_entries`、`deleting_a_document_also_purges_its_graph_entries`、`duplicate_kb_ingest_does_not_claim_a_new_document_was_ingested`、`denoised_kb_ingest_does_not_claim_a_new_document_was_ingested`；证据 `E:\agent-work\capability-gap-20261107\kb-closed-loop-red.log`。首次 GREEN 编译被并行模型工作线的 `core/src/model/pairing.rs` 缺失类型（`ModelIdentity`、`ModelCandidate`、`ThinkingEffort` 等）阻断；日志未出现 KB/`skill_tools` 编译错误，本线不修改该目录，待树恢复后重跑。
- 生产库检查：`cargo check -p marguerite-core --lib` exit **0**，证据 `E:\agent-work\capability-gap-20261107\kb-production-check.log`。其它模块测试代码仍有缺失类型，因此另用仓库外独立驱动链接同一生产库执行真实 KB/RPC/工具断言；驱动使用独立 `MARGUERITE_DATA_DIR` 与 `MARGUERITE_CONFIG_DIR`，不读写用户知识库。
- 审计文件自身：`"C:\Program Files\Git\bin\bash.exe" scripts/assert-deliverables.sh docs/audit/2026-11-07-capability-gap-register.md`，exit **0**（2026-11-08 本机时区，跨午夜）。
- 独立静态检查：`check-doc-links.py`、`check-capability-claims.py`、`check-readme-claims.py`、`check-version-sync.py`、`check-gate-coverage.py`、`check-secrets.py` 均 exit **0**。`check-doc-cli-drift.py` exit **1**，报告 `docs/architecture/` 未分类；`check-commit-consistency.py` exit **1**，报告 9 个其它工作线的未跟踪引用目标；均不按本线权限修改。
- 前端独立证据：`KnowledgeBasePanel.test.ts` **8 passed / 0 failed**，exit **0**。`npm run typecheck` exit **2**，剩余错误是其它聊天工作线的 `effortNotice` 类型缺失与 `ChatComposer.vue` 未使用 `IconName`，不属于 KB 改动。

### 12.2 已落盘改动与当前验证状态

| 文件 | 已落盘改动 | 当前证据与边界 |
|---|---|---|
| `core/src/kb/store.rs` | `RetrievalResult`/`Chunk` 增加 chunk 序号、`kb://doc/chunk` 引用和可选源路径；新写入与重启加载都保留序号；无空白长段按字符滑窗 | 结构用例已 GREEN（1/1）；中文切分已有改前 RED，整组 GREEN 受其它模块测试代码阻塞 |
| `core/src/kb/gateway.rs` | `kb.search` 返回引用元数据；同路径成功重摄取才替换旧文档并清图谱；`kb.delete` 同步清图谱 | 更新/删除已有改前 RED；本线一处 `doc_id` 借用错误已修，完整行为结果仍待可运行测试目标 |
| `core/src/tools/skill_tools.rs` | `kb_search` 以 `[Sx]` + `kb://` + 源路径回灌工具上下文；`kb_ingest` 区分新增、重复、判噪，不再一律宣称已灌入 | 工具链已有改前 RED；独立生产驱动已写好，但当前生产构建被其它工作线的 `model/ensemble.rs`、`orchestration/mod.rs`、`agent/bloom_cache.rs` 在途错误挡住，尚未执行 |
| `docs/audit/2026-11-07-capability-gap-register.md` | 九面普查、明确不存在项、P0–P2 优先级、红绿与阻塞证据 | 文件存在/非空检查 exit 0；文档链接检查 exit 0 |

未修改 `core/src/plan/runner.rs`、`core/src/gateway/methods.rs`、`core/src/model/`、`core/src/agent/`、`core/src/memory/`。未执行 git commit（遵循本仓长期工作区约束）。**当前只能声明结构层已验证和生产改动已落盘，不能声明完整 KB 闭环或全仓门禁已通过。**

### 12.3 权威全量闸门结果（2026-11-08）

执行 `"C:\Program Files\Git\bin\bash.exe" scripts/verify.sh --clean --all`，使用隔离 `CARGO_TARGET_DIR=E:\cargo-target\capability-gap-20261107`，exit **1**。原始日志：`E:\agent-work\capability-gap-20261107\verify-clean-all.log`。

- 汇总：**PASS=26 / FAILED=8 / UNVERIFIED=0 / NOT_RUN=14**。26 个 PASS 不被当作全绿，14 个 NOT_RUN 不被当作通过。
- 失败 8 项：提交一致性、硬编码门禁、文档/代码 CLI 漂移、接线审计、门禁强度自审、设计权威棘轮、断言强度守卫、假数据守卫。
- NOT_RUN 14 项：core 单测/集成/构建、workspace clippy/build、pyengine 三层、workbench、webui typecheck/单测/基线/e2e、gui shell check；均因阶段 A 来源可信/调度完整性失败而阻断。
- 当前独立编译仍被其它工作线阻断：`harness/edg.rs` 的 `EdgController` 未引入、模型测试夹具缺 `ContextCapability.expanded`、`EnsembleOrchestrator` 的生产 `decision_cache/with_decision_cache` 未补齐。按任务约束不由本线修改。

后续恢复条件：先由对应工作线补齐未跟踪引用目标与上述编译错误，再重跑 `cargo test -p marguerite-core --lib kb` 和独立生产探针，最后重跑 `verify.sh --clean --all`。在这些证据出现前，本任务保持“部分落地、验证未完成”。
