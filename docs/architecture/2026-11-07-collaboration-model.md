# Marguerite 多人、团队、远程与云端协作模型

日期：2026-11-07  
范围：架构审计与目标设计，不含产品代码改动。  
状态：**现状已核查；目标架构与路线为设计，不代表已经实现。**  
系统分层与代码实体审计：见 [2026-11-08-eleven-layer-architecture.md](./2026-11-08-eleven-layer-architecture.md)。本文负责人类协作模型，分层总纲负责生产接线、定级与缺口，二者不互相替代。

## 0. 结论先行

Marguerite 当前不是一套完整的团队协作用户产品，而是三层尚未打通的系统：

1. **本地执行面**：Rust core 与回环网关以本机 token 防误驱动，项目、会话和产物按本地路径或会话键组织，没有可靠的自然人身份与组织归属。
2. **协作原语面**：`core/src/collab/` 已有角色、CRDT、presence、事件回放和冲突检测等局部能力，但没有接成跨机器共享项目链路；生产 RPC 中真正可达的是 `collab.ssh.*`，语义是远程主机操作。
3. **云端控制面**：`server/` 已有用户、组织、成员、登录、资源、配额、支付和审计实现，默认关闭；其资源模型尚未承载 core 的项目、会话、任务、运行与产物，也没有被 core 或 WebUI 调用。

目标架构不再发明第三套组织或配额权威，采用以下边界：

- **组织、身份、成员、配额结算**：沿用 `server/app/multitenant/` 的 `mt_*` 体系。
- **代码与交付真相**：Git commit、保护引用、评审与合并；每个任务独立分支/worktree 或云端临时实例。
- **任务与协作状态**：服务端权威状态机、单调事件序号、版本条件写入。
- **共享文本草稿**：CRDT；草稿不是共享 Git 工作区，只有显式检查点才能进入变更提案。
- **不可合并资源**：不可变版本或短租约，禁止“最后写入者静默覆盖”。
- **本地与云端项目**：同一 `Project` 抽象，不同 `WorkspaceBinding / ExecutionTarget`；云端不为多人提供一棵长期共享的可变 VM 工作树。
- **团队第一阶段**：先共享任务、会话事件、产物版本、审计和“谁正在做什么”，再增加光标与实时共写，最后增加云端执行。

七项必答问题的直接结论：

| 问题 | 裁决 |
|---|---|
| 同项目多人修改谁说了算 | 共享引用由 Git 评审与保护规则裁决；任务状态由服务端裁决；共享草稿由 CRDT 收敛、由人确认检查点；外部副作用由幂等记录裁决。没有一种算法能统治所有状态。 |
| 实时协同做到什么程度 | 第一阶段就同步共享会话事件、任务、产物、基础 presence 与任务/文件意图；光标、选区和共享草稿在第二阶段按房间开启。不同步私人会话，不默认共享终端。 |
| 团队记忆怎么分 | 个人、项目、组织三种作用域分开；组织强制策略优先，项目事实优先于个人偏好，个人经验只能经提案、证据、审查、脱敏和试运行的程序晋升。撤回以 tombstone 和新作用域版本传播，并使命中它的派生缓存失效。 |
| 预算怎么分摊 | 组织池结算、项目池分配、任务硬上限、成员公平性与归因；软阈值告警，可配置降级，硬上限阻断新的付费调用并保存检查点。组织 owner 或独立预算管理员调总盘，项目管理员只能在上级余量内调下限。 |
| 本地与云端是否同一抽象 | 是同一逻辑项目，不是同一可变目录。离线改自己的 Git 分支并登记 outbox；重连后重新鉴权、事件续传、幂等去重、Git 三方集成和冲突显式化。 |
| 审计能否完整还原 | 当前只能部分还原。目标必须把人/设备/Agent、任务/运行、工具、审批、文件版本、产物和真实用量通过同一 `trace_id/run_id` 串起；缺成本、缺 diff、缺审批身份都不得声称完整。 |
| 三类最小权限能否表达 | 当前端到端不能。目标以“资源 × 动作 × 约束”的能力授予表达 observer、run-only collaborator、project admin；角色只是能力包，服务端默认拒绝。 |

## 1. 审计口径与术语

### 1.1 证据口径

- 行号证据来自 2026-11-07 当日工作树；工作树存在大量未提交改动，行号是本次快照，不冒充某个提交或发布包的永久位置。
- “已接线”指能沿生产 RPC、HTTP、UI 或执行路径到达；“局部原语”指结构、算法或库存在，但没有形成端到端共享链路；“设计”只指文档或目标契约。
- 本次对 `core/src` 与 `webui/src` 检索 `mt_users / mt_orgs / /api/v1/auth / /api/v1/orgs / multitenant`，均无命中，因此不把 server 的能力推定为 core 或 WebUI 已具备。
- 本次是只读架构审计，没有重跑既有测试。既有文档中的历史测试计数不作为本次运行证据；PostgreSQL、公网部署和真实云实例也不据此宣称可用。

### 1.2 统一术语

| 名词 | 目标语义 | 必须避免的旧混淆 |
|---|---|---|
| `Org / 团队组织` | 计费、安全与隔离租户，沿用 `mt_orgs` | 不等于 `agent/team.rs` 的多智能体编队 |
| `User / 成员` | 经认证的自然人，可属于多个组织 | 不等于本机 bearer token、bot `agent_id` 或调用方自报 `Actor` |
| `Project / 项目` | 组织拥有、可共享的逻辑项目，关联一个或多个代码仓库与环境定义 | 不等于某台机器上的绝对路径 |
| `WorkspaceBinding` | 项目在某设备、SSH 主机或云环境中的绑定 | 绑定不是项目本体，绝对路径不是跨端主键 |
| `Session / 会话` | 私有或项目共享的交流与运行观察上下文 | 不等于一个 OS 用户目录，也不等于多智能体编队 |
| `Task / Run` | 一次有边界的执行任务及其一次尝试 | 任务可并行；同一会话的可变控制仍需租约或排队 |
| `Artifact` | 任务产生的逻辑交付物；内容由不可变版本组成 | 不等于只存在于某会话内存台账中的文件路径 |
| `Shared Draft` | CRDT 承载的临时共享文本 | 不等于 Git index、共享 shell、构建状态或受保护引用 |

## 2. 现状与证据

### 2.1 端到端现状表

| 领域 | 当前事实 | 证据 | 判定 |
|---|---|---|---|
| 网关部署 | 网关绑定 `127.0.0.1`，明确不暴露公网 | [server.rs:422-430](../../core/src/gateway/server.rs#L422-L430) | 本地执行面，非远程协作服务 |
| 网关身份 | token 用于防止本机进程或网页误驱动；持有 token 即可驱动引擎 | [auth.rs:2-4](../../core/src/gateway/auth.rs#L2-L4)、[auth.rs:48-57](../../core/src/gateway/auth.rs#L48-L57) | 本机访问凭据，不是自然人登录 |
| core RBAC 身份 | `Actor` 明确是调用方声明，不是认证机制；外绑前必须替换 | [roles.rs:28-49](../../core/src/rbac/roles.rs#L28-L49) | 不能作为团队授权主体 |
| core RBAC 覆盖 | `Guest/Developer/Admin` 存在，但方法表有限、未知方法默认拒绝；`SecuritySeam` 尚未接入总 dispatch | [policy.rs:28-77](../../core/src/rbac/policy.rs#L28-L77)、[gateway.rs:360-373](../../core/src/kb/gateway.rs#L360-L373) | 局部 ACL，不是全工作台权限模型 |
| 人类协作角色 | `Owner/Maintainer/Observer` 与运行、文件、块、成员权限存在 | [auth.rs:10-45](../../core/src/collab/auth.rs#L10-L45) | 有角色枚举，无统一生产主体与接线 |
| 协作模块定位 | 模块自述为零依赖协作原语，中心服务与网关只是可选增强 | [mod.rs:1-14](../../core/src/collab/mod.rs#L1-L14) | 不能据此宣称已有 relay |
| CRDT | `yrs` 文本插入、全量更新和双向合并存在；模块注释明确网络/UI 留待后续 | [crdt.rs:1-16](../../core/src/collab/crdt.rs#L1-L16)、[crdt.rs:46-72](../../core/src/collab/crdt.rs#L46-L72) | 局部算法，非在线共写 |
| presence | `yrs::Awareness` 光标编解码存在；注释明确网络层与 UI 留待后续 | [presence.rs:1-18](../../core/src/collab/presence.rs#L1-L18) | 局部算法，非在线 presence |
| 协作会话 | `CollabSession` 支持成员、广播和最多 2000 条内存回放 | [session.rs:10-22](../../core/src/collab/session.rs#L10-L22)、[session.rs:66-82](../../core/src/collab/session.rs#L66-L82) | 本地内存共享，不是持久跨端日志 |
| 协作会话落库 | `collab_session` 只有 `session_id/doc_id/owner/created_at`，CRDT 内容不落库 | [collab_session.rs:1-5](../../core/src/collab/collab_session.rs#L1-L5)、[collab_session.rs:47-56](../../core/src/collab/collab_session.rs#L47-L56) | 无组织、项目、成员和文档版本所有权 |
| 文件冲突检测 | 只对基线已有文件比较哈希；新文件不判冲突，`resolve` 直接替换基线 | [conflict.rs:45-68](../../core/src/collab/conflict.rs#L45-L68) | 检测器，不是三方合并或写互斥 |
| 本地项目 | `WorkspaceEntry` 只有 `id/name/path/pinned/created_at/last_opened_at`，存 `workspaces.json` | [workspaces.rs:1-7](../../core/src/gateway/workspaces.rs#L1-L7)、[workspaces.rs:18-37](../../core/src/gateway/workspaces.rs#L18-L37) | 本机路径注册表，无组织与共享元数据 |
| core 会话所有权 | `SessionInfo` 有项目路径，没有用户或组织；表可补 `project_paths` | [session.rs:13-36](../../core/src/persistence/session.rs#L13-L36)、[session.rs:169-228](../../core/src/persistence/session.rs#L169-L228) | 项目关联存在，租户隔离不存在 |
| core 会话 owner | `bind_agent` 的冲突文本明确归属 bot；`agent_id_of` 不是人类成员查询 | [session.rs:1403-1458](../../core/src/persistence/session.rs#L1403-L1458) | bot 路由所有权，不是团队 ACL |
| Rust 产物 | 进程内 `ArtifactLedger` 以 `session_key` 分桶，条目无用户、组织、项目字段 | [file_change.rs:166-190](../../core/src/tools/file_change.rs#L166-L190) | 会话级归属 |
| Python 产物 | `ArtifactRef` 携带 `session_id/session_key`，`ArtifactStore` 自述 session-scoped | [artifacts.py:357-370](../../pyengine/src/opensquilla/artifacts.py#L357-L370)、[artifacts.py:1208-1264](../../pyengine/src/opensquilla/artifacts.py#L1208-L1264) | 会话级持久化，非项目共享 |
| 产物内联写 | 可用 `expectedSha256` 做乐观冲突检查，但只覆盖内联产物编辑入口 | [artifacts.rs:164-202](../../core/src/gateway/artifacts.rs#L164-L202) | 局部 CAS，不是全文件写保护 |
| 多智能体 worktree | 子代理独占工作树；回流使用三方合并，冲突不覆盖主树，删除不自动应用 | [worktree.rs:3-33](../../core/src/agent/worktree.rs#L3-L33)、[worktree.rs:495-668](../../core/src/agent/worktree.rs#L495-L668) | 可复用的任务隔离底座，不是多人共享工作区 |
| 多智能体团队 | `TeamMember` 是角色专精子 Agent，`Team` 复用 `SubAgentManager` | [team.rs:2-38](../../core/src/agent/team.rs#L2-L38)、[team.rs:174-190](../../core/src/agent/team.rs#L174-L190) | Agent 编队，不是人类组织 |
| Agent 共享记忆 | `MemoryScope::Shared/Task/None` 是编队角色配置，lead 与 worker 不同 | [formation.rs:15-37](../../core/src/team/formation.rs#L15-L37)、[formation.rs:428-432](../../core/src/team/formation.rs#L428-L432) | 不是个人/项目/组织的人类记忆治理 |
| 持久记忆 | 类别为 `User/Project/Feedback/Auto`，KV 文件没有用户、组织、版本、审批或撤回元数据 | [recall.rs:20-33](../../core/src/memory/recall.rs#L20-L33)、[recall.rs:81-100](../../core/src/memory/recall.rs#L81-L100) | 有个人/项目记忆基础，无团队治理闭环 |
| server 身份组织 | `mt_users/mt_orgs/mt_memberships/mt_sessions` 已建，角色为 `owner/admin/member` | [001_init.sql:1-40](../../server/app/multitenant/migrations/001_init.sql#L1-L40) | 可复用的控制面权威 |
| server 资源归属 | `mt_resources` 以 `owner_org_id` 归属，但 `kind` 只允许 `asset/community_edg` | [001_init.sql:71-89](../../server/app/multitenant/migrations/001_init.sql#L71-L89) | 组织资源共享存在，项目/会话/产物未纳入 |
| server 隔离与角色 | 读取要求组织成员，更新仅 owner/admin；跨组织资源使用谓词与白名单 | [resources.py:11-20](../../server/app/multitenant/resources.py#L11-L20)、[resources.py:57-89](../../server/app/multitenant/resources.py#L57-L89) | 有真实应用层 RBAC，不是全 core 隔离 |
| 邀请 | 添加成员要求被邀请邮箱已经注册；schema 无邀请 token、到期与接受状态表 | [memberships.py:15-40](../../server/app/multitenant/memberships.py#L15-L40) | 成员添加存在，完整邀请流程不存在 |
| server 配额 | 余额按 `org_id + unit + period`，超额支持 `reject/throttle/degrade` | [001_init.sql:168-200](../../server/app/multitenant/migrations/001_init.sql#L168-L200)、[quota.py:178-212](../../server/app/multitenant/quota.py#L178-L212) | 组织结算与降级原语存在，人/项目/任务归因未连通 |
| core 用量 | 本地用量有 `run_id/session/model/tokens`，`TraceAttribution` 另有 member/call/tool，但不是组织账本 | [mod.rs:53-99](../../core/src/usage/mod.rs#L53-L99) | 有归因素材，无统一团队结算 |
| 控制面开关 | 多租户路由只有 `MARGUERITE_MULTITENANT_ENABLED=true` 才挂载，默认 false | [config.py:32-36](../../server/app/config.py#L32-L36)、[main.py:438-443](../../server/app/main.py#L438-L443) | 已实现、默认关闭，非默认产品能力 |
| WebUI 远程页 | 页面调用 `collab.ssh.list/add/remove/probe/exec` | [SshCollabView.vue:80-150](../../webui/src/views/SshCollabView.vue#L80-L150) | SSH 主机操作，不是成员/共享项目 UI |
| 实时事件 | 本地 WS 帧带 `seq`，客户端发现断档会重连 | [events.rs:1-5](../../core/src/gateway/events.rs#L1-L5)、[rpc.ts:923-948](../../webui/src/lib/rpc.ts#L923-L948) | 单连接断档检测，不等于团队同步协议 |
| 写请求重放 | 连接回收只透明重放只读白名单，写请求不盲放 | [rpc.ts:786-837](../../webui/src/lib/rpc.ts#L786-L837) | 正确安全边界，应保留到目标 outbox |
| 实时轮次恢复 | Rust 明确没有可回放的实时轮次缓冲，快照由 Python 侧车提供 | [sessions.rs:1487-1507](../../core/src/gateway/sessions.rs#L1487-L1507) | 跨端恢复尚非统一权威 |
| 审计 | core 审计只有时间、actor、method、target、result 与哈希链 | [mod.rs:18-26](../../core/src/audit_store/mod.rs#L18-L26)、[mod.rs:87-105](../../core/src/audit_store/mod.rs#L87-L105) | 可校验局部操作史，字段不足以完整还原团队运行 |
| 文件变更 | `before/after/tool/session` 有落盘，但最多保留 2000 行且会裁剪 | [file_change.rs:20-40](../../core/src/tools/file_change.rs#L20-L40)、[activity_store.rs:19-24](../../core/src/persistence/activity_store.rs#L19-L24)、[activity_store.rs:47-50](../../core/src/persistence/activity_store.rs#L47-L50) | 有 diff 证据，不满足长期合规留存与全量覆盖 |
| 审批裁决 | REST 只检查本地 token 与审批 id，请求没有 approver 用户身份 | [approvals.rs:186-239](../../core/src/gateway/approvals.rs#L186-L239) | 单机二次确认存在，团队审批人归属不存在 |

### 2.2 所有权归纳

| 实体 | 当前权威结构与归属 | 当前共享粒度 | 缺失的团队字段 |
|---|---|---|---|
| 组织/租户 | server `mt_orgs.id` | 组织 | core 无直接对应 |
| 自然人 | server `mt_users.id` | 可跨组织 | core 无认证用户 |
| 成员关系 | server `mt_memberships(org_id,user_id,role)` | 组织级 | 无项目级能力授予 |
| 工作区 | core `WorkspaceEntry.id/path` | 本机目录 | `org_id/project_id/device_id` |
| 项目 | core 只有会话上的路径；server 只有通用资源 | 本机路径或组织通用资源 | 独立、稳定、可共享的 Project 实体 |
| 会话 | core `sessions.session_id`，可带 bot `agent_id`；协作表另有字符串 `owner` | 本机会话或本地协作房间 | `org_id/project_id/created_by/visibility/participants` |
| 任务/运行 | core 任务队列按任务 id，usage 可按 run/session 观察 | 本机任务 | `org/project/actor/task budget/idempotency` |
| 产物 | Rust `session_key`；Python `session_id + session_key` | 会话 | `org/project/task/created_by/visibility/version` |
| 记忆 | `User/Project/Feedback/Auto` 类别；编队另有 Shared/Task | 本地用户、项目或 Agent 编队 | `org/author/approver/provenance/revision/retraction` |
| 配额 | server 组织余额；core 本地 run/session 用量 | 组织或本地会话 | 跨层统一的人/项目/任务归因 |

### 2.3 本次核查中不存在的能力

以下“不存在”限定为**在本次核查的生产调用链与数据结构中没有找到**；不以命名相似或测试文件推定存在：

1. core 内经过认证、不可由调用方伪造的自然人 Principal。
2. 把 `mt_*` 用户/组织/成员身份映射到 core RPC、WS、工具、会话、产物的桥接。
3. 项目级邀请、接受、过期、撤销与角色变更的完整流程。
4. 可跨机器创建、加入和授权同一个逻辑项目的 RPC/REST/UI 闭环。
5. 将 `CollabDoc/CollabPresence` 接入真实网络、持久日志和 WebUI 的生产路径。
6. 人类团队记忆的晋升、评审、撤回、撤回传播与派生缓存失效程序。
7. 同时覆盖组织、项目、任务、成员与 Agent 的实际成本归因和预算执行。
8. 跨设备持久 outbox、带版本的离线回同步、云端结算去重与外部副作用恢复协议。
9. 云端项目环境编排、每任务临时实例、云端密钥代理和孤儿实例回收。
10. 能事后完整还原“谁、何时、哪个 Agent、为何获批、花了多少、改了哪些文件”的统一审计链。

## 3. 七项争议点的取舍

### 3.1 同一个项目多人同时改，谁说了算

#### 三种机制的适用边界

| 机制 | 成立的场景 | 必然出事的场景 | 裁决 |
|---|---|---|---|
| Git 分支/worktree + 合并 | 长任务、异步开发、离线工作、需要评审/回滚/责任边界的代码交付 | 多人同缓冲区毫秒级共写；未纳入 Git 的状态；把无文本冲突误认为语义正确 | **作为代码与交付权威，不作为实时协议** |
| 文件锁/租约 | 二进制不可合并文件、物理设备、独占终端、短时临界区 | 长任务持锁、离线持锁、锁拥有者失联；多人文本高频编辑；把锁当权限系统 | **只做有 TTL 的局部互斥，不做全局方案** |
| 操作合并（CRDT/OT） | 共享文本、评论、草稿、光标、选区；要求断网后副本收敛 | Git index、shell、构建、配额、权限、二进制、外部副作用；把字节收敛当语义正确 | **只用于共享草稿与 ephemeral 状态** |

纯 Git 方案会把实时共写变成频繁提交和冲突；纯锁方案会让离线与长任务互相等待；纯 CRDT 方案会让“内容收敛”掩盖测试失败、任务重复执行和共享引用被绕过。三者都不能单独回答“谁说了算”。

#### 分层裁决

1. **源代码共享引用**：任务从明确 `base_commit` 创建分支/worktree；完成后形成 change proposal，经测试、评审和保护规则后由 maintainer 合并。无 fast-forward 时不得强推覆盖。
2. **未提交共享草稿**：CRDT 只保证副本收敛；保存为草稿版本后，由人显式生成任务分支或变更提案。CRDT 不直接写 Git index。
3. **非 Git 文本产物**：以 `base_version + expected_revision` 做条件写，能三方合并则生成候选版本，否则保留两个版本并要求选择。
4. **二进制与大型媒体**：内容寻址、不可变版本；确需单写时使用有 TTL、可续租、可审计的租约。租约到期只释放写权，不删除他人版本。
5. **语义冲突**：即使 Git/CRDT 无文本冲突，也必须跑构建、测试与必要验证；语义冲突进入人工裁决，不自动选一边。
6. **外部世界**：部署、支付、发消息、删除、云实例操作不靠合并；以 `mutation_id` 查询真实结果后决定续跑、等待或人工介入。

现有 `worktree.merge_back()` 已具备“主树未改直接采用、双方修改三方合并、冲突保留副本、删除不自动应用”的正确保守方向，可复用为任务隔离底座；但它当前服务子代理，不应被误称为多人实时合并协议。

### 3.2 实时协同到什么程度算够

“只同步任务与产物”不足以避免浪费：两名成员可能在不知道彼此意图时启动重复 Agent、消费双倍额度、修改同一模块，最后把技术冲突转成更贵的会议、解释与返工。也不需要把每个人的每次光标移动和私人会话广播给全组织。

采用三级同步范围：

| 层级 | 第一阶段就必须同步 | 第二阶段按需开启 | 永不同步或默认不同步 |
|---|---|---|---|
| 工作与结果 | 共享任务状态、运行阶段、会话提交消息、审批、产物新版本、评审与决策 | 运行中的细粒度工具事件流，按观察者订阅降采样 | 私人会话、私人草稿、未授权的工具参数 |
| 意图与协调 | 在线成员、正在处理的任务/模块、任务 claim、共享会话控制者、冲突提醒 | 光标、选区、跟随、共同编辑中的局部 presence | 全组织永久在线轨迹；离线后的精确历史光标 |
| 高风险能力 | 只读终端输出或部署状态，按显式共享范围 | 临时、可撤销的终端协作或端口共享 | 默认共享交互终端、凭据、环境变量与未脱敏日志 |

具体规则：

- **共享会话可见，控制权唯一**：观察者能看到同一权威事件日志；协作者可评论或申请控制。一个共享会话同一时刻只有一个控制租约与 `lease_epoch`， steer 命令排队或按租约拒绝，不能多人同时暗中驱动同一 Agent。
- **不同任务可并行**：每个任务有独立分支、环境、预算和运行状态，不要求全项目串行。
- **presence 是短暂状态**：只表示当前在线与意图，TTL 过期即消失，不进入永久审计正文；审计只记录任务 claim、控制权和授权变化。
- **私人草稿不广播**：只有进入共享会话、共享草稿或变更提案的内容才继承相应 ACL。
- **光标不是团队可用的前置条件**：先用任务/模块意图避免昂贵重复劳动，再在实时阶段增加文本光标，避免一开始建设高成本、低收益的“全量直播”。

### 3.3 记忆在团队里怎么分

#### 边界与优先级

| 作用域 | 内容 | 默认可见性 | 冲突时的权威 |
|---|---|---|---|
| 个人记忆 | 偏好、个人工作方式、私人经验、个人设备事实 | 仅本人；绝不因“有用”自动共享 | 只支配个人体验，不覆盖项目事实与组织政策 |
| 项目记忆 | 仓库约定、环境事实、架构决策、已验证排障经验、项目术语 | 项目成员，按项目 ACL | 项目内事实优先于个人与一般组织经验；只能由授权流程修改 |
| 组织/团队记忆 | 安全政策、跨项目标准、合规约束、公共术语、经批准的组织实践 | 组织成员，敏感条目可再限权 | 强制政策不可被项目或个人降级；普通组织实践可被项目显式决策覆盖并留痕 |

不使用一个简单的全局分数决定所有冲突，而按以下顺序处理：

1. **先过滤**：无权限、已撤回、已过期、来源不明、与当前环境版本不兼容的条目不进入注入。
2. **强制约束**：组织安全/合规 > 项目强制约束 > 个人偏好；下级只能收紧，不能放宽上级。
3. **事实与决策**：当前任务中的明确新证据 > 项目有效决策 > 组织一般经验 > 个人历史经验。
4. **纯体验偏好**：在不改变事实与安全语义时尊重个人偏好。
5. **注入可解释**：每段记忆带 `scope/source/author/approved_by/revision/validity`，冲突并列时不得静默拼接成一句伪事实。

#### 个人经验晋升为项目或组织记忆的程序

1. 个人或 Agent 只能创建 `proposal`，不能直接写 `active` 团队记忆。
2. 提案必须附来源任务、可复核证据、适用环境、有效期和预期收益；推测与实测必须分开。
3. 自动进行凭据/隐私扫描与最小化脱敏；原始私人上下文不随提案复制。
4. 项目记忆由非提案作者的项目 maintainer 审核；组织记忆由组织 admin/owner 审核。高风险政策按组织规则双人批准。
5. 先在一个项目或有限范围内试运行；验证无反例后激活。版本、审批人、证据链接和取代关系全部保留。
6. Agent 可总结和推荐，不能兼任提案者与最终批准者，不能凭一次成功自动推广。

#### 错误记忆撤回与传播

- 不原地改写历史：追加 `retracted` revision/tombstone，记录 `memory_id/revision/scope/reason/actor/time`。
- 提升该作用域 `memory_epoch`，广播 `memory.revoked`；在线端立即移除召回，离线端按事件游标在下次同步时获取。
- 每个副本保存 `retracted_through`，服务端可发现尚未确认的设备；强制策略的撤回应阻断旧授权快照继续使用。
- 由该记忆生成的向量索引、摘要、压缩上下文、前缀缓存与团队推荐都记录 `derived_from`；撤回时标记 stale 并重建，不能只删原始 KV。
- 撤回约束未来运行，不伪造“过去没有发生”。历史任务保留审计，但显示“命中过已撤回记忆”；敏感内容按保留策略擦除正文，必要时同时轮换已泄露凭据。
- 已发送到外部模型或第三方系统的数据不能靠本地 tombstone 保证追回，审计必须如实记录外发范围。

### 3.4 预算与配额怎么分摊

采用四层，而不是按人、按项目或按任务三选一：

| 层 | 职责 | 超额动作 | 调整权限 |
|---|---|---|---|
| 组织池 | 云端实际结算与硬上限；唯一扣费权威 | 阻断全组织新的付费云端调用；保存检查点，允许只读和已配置的本地路径 | org owner 或独立 budget manager；提高总盘需 step-up 与审计 |
| 项目分配 | 在组织余量内预留或限制项目用量，防止单项目挤占 | 暂停该项目新任务，不影响其他项目只读 | org budget manager；project admin 只能调低或在上级授权额度内分配 |
| 任务上限 | 限制单次任务的模型、并发、墙钟和付费调用 | 暂停/取消该任务，保留产物与审计；可显式申请追加 | 创建者只能设置更低值；提高需项目授权角色 |
| 成员公平性与归因 | 速率、并发、软额度、个人自费边界；记录实际消费 | 限流或排队，不篡改组织账 | 成员可自我收紧；组织角色可设团队公平策略 |

执行规则：

1. 任务启动前创建幂等 `budget_reservation`，它表示允许消耗的上限，不冒充最终真实用量。
2. 实际 provider usage 以 `source_id/mutation_id` 只记一次；最终结算释放未用预留，未知成本保持 `NULL`，不得写成 0。
3. 软阈值只告警或排队；`degrade` 只能走预先声明的低成本模型、本地推理、降低并发或只读路径，不能降低必要验证、权限或审计。
4. 硬上限到达后不再发起新的付费调用；先落盘会话、任务状态与已产生文件，再进入 `budget_exhausted`，不得假报任务成功。
5. `mt_quota_ledger/mt_quota_balances` 继续是扣费与余额权威；新增的协作归因记录只关联 `source_id`，不保存第二套余额，不与本地 usage 相加重复扣费。
6. 管理席位与运行席位分开：只管理预算/成员的人不必拥有 Agent 运行权，也不必消耗运行配额。该取舍与 Cursor 将 Unpaid Admin 与付费使用席位分离的官方模型一致。[cite:3]

### 3.5 远程与云端：同一抽象、不同执行目标

#### 同一套抽象

`Project` 使用稳定 UUID 和组织归属；`WorkspaceBinding` 将项目映射到本地路径、SSH 主机或云环境；`ExecutionTarget` 声明该目标真实支持的工具、模型、文件系统和网络能力。会话、任务、记忆与产物引用 `project_id`，不再以绝对路径充当跨端身份。

本地项目与云端项目因此是同一逻辑模型，但不是“两端同时写同一个目录”：

- 本地执行继续离线可用；没有本地模型或所需工具时，相应云端能力明确显示不可用，不伪造降级成功。
- 云端执行从明确 commit 与环境定义启动**每任务独立、临时、可回收的实例**；共享的是项目、任务和结果，不是多人长期共用的可变 VM。
- SSH 是另一种执行目标，不把当前 `collab.ssh.exec` 当成完整远程项目模型。
- 本地 core 不改为公网监听；设备通过出站 TLS 连接协作 relay。relay 只转发已授权频道，不能把本地 bearer token 当团队 token。

#### 离线改动

1. 离线时在个人任务分支/worktree 正常修改，本地生成检查点 commit；共享草稿保留 CRDT 更新。
2. 评论、任务请求、记忆提案等写意图进入持久 outbox，携带 `mutation_id/device_id/device_seq/base_revision`。
3. 配额结算、权限提升、敏感审批和云端专属工具不在离线伪造成功；本地实际用量只记观察事实，联网后由服务端去重结算。
4. 本地私人文件不自动上传；只有项目同步范围、任务必要文件与用户显式产物进入上传队列。

#### 断线重连收敛

1. **重新认证与授权**：设备重新获取短期连接凭据，服务端重查成员、项目 ACL、会话可见性和租约，旧缓存不能继续放大权限。
2. **交换水位**：客户端上报每个流的 `last_stream_seq`、草稿 state vector、任务基线 commit、outbox 首条 `device_seq`。
3. **续传或快照**：事件仍在保留窗口内则按序号续传；超出窗口或序号无效则发送权威快照和新起点，明确 `resync_required`，不悄悄跳过。
4. **处理 outbox**：逐条重新授权与去重。以 `(org_id, 认证用户, mutation_id)` 查询回执；相同 `mutation_id + request_hash` 返回原结果，同一 `mutation_id` 携带不同 `request_hash` 必须返回 `IDEMPOTENCY_CONFLICT`，不得执行或覆盖首次回执。不同用户即使复用同一字符串也必须独立鉴权并视为新命令。`base_revision` 过期则走合并或冲突，不直接覆盖。沿用当前 WebUI“写请求不盲目重放”的安全方向。
5. **恢复外部副作用**：先按 `mutation_id` 查询状态；结果未知就保持 `unknown/reconciling`，不得直接重跑部署、支付、删除或发送。
6. **集成代码**：先 fetch，再推送个人任务分支；共享引用非 fast-forward 时创建新的集成候选并三方合并，禁止自动强推。
7. **恢复任务**：运行 lease 超时后状态转为 `disconnected/unknown`，不是成功。Agent 恢复后先验证工作区、环境和外部状态，再决定续跑或新 attempt。
8. **确认收敛**：客户端收到服务端确认的最新事件、任务版本、文档版本、outbox ack 与撤回水位，才算恢复完成。

### 3.6 审计与合规

#### 当前差距

当前 core 的哈希链审计可证明部分操作记录未被静默修改，文件变更台账可补充 before/after，server 也有组织审计与 append-only 表。但三者没有统一关联，且 core 文件变更会裁剪，审批 REST 没有团队 approver 身份，成本也未与运行链统一。因此**当前不能完整还原团队运行**。

#### 目标审计记录

每次运行至少形成以下可关联事实：

| 维度 | 必填字段 |
|---|---|
| 主体 | `org_id/project_id/user_id/device_id/agent_id/agent_parent`；系统动作明确 `actor_type=system` |
| 上下文 | `session_id/task_id/run_id/attempt/trace_id/parent_trace_id` |
| 动作 | 工具/方法、资源类型与 id、脱敏参数、参数规范哈希、`mutation_id/idempotency_key` |
| 时间 | 服务端接收时间、客户端时间（仅辅助）、开始/结束、时区与序号 |
| 授权 | 请求者、审批者、角色快照、动作摘要、审批原因、step-up 证据、过期时间 |
| 变更 | `base_commit/result_commit`、文件 before/after hash、diff 或内容地址、产物版本与 sha256 |
| 成本 | provider/model、实际 prompt/completion/cached tokens、价格版本、币种、成本；未知字段为 NULL |
| 结果 | 状态、结构化错误、验证结果、重试/恢复关系、后续撤回或冲正引用 |

完整还原路径固定为：

`run_id → task/session/actor → 有序工具与模型事件 → 审批及动作摘要 → 文件 diff/commit/artifact version → usage/settlement → 最终结果与验证`。

审计链哈希只能提供篡改证据，不能证明“所有动作都记录了”。因此高风险写路径必须 fail-closed：审计无法写入时不得返回成功；低价值 presence 不进永久审计。合规留存不得沿用当前 2000 行裁剪策略，应提供保留策略、只追加导出和访问审计。

#### 敏感操作二次确认

- 审批绑定 `org/project/session/task/actor/tool/redacted_args/resource/diff_or_action_digest/expiry/nonce`；任一字段变化，旧审批自动失效。
- 在服务端校验 `approve` 能力，不以 UI 弹窗代替授权。生产部署、批量删除、共享范围扩大、凭据使用、预算提升默认要求 step-up。
- 团队模式默认“请求者与审批者分离”；组织可显式配置哪些中低风险允许自批。单机私人模式可保留本人确认，但仍记录动作摘要。
- 批准只允许执行一次；重连、刷新或另一个设备不得复用已消费审批。
- 观察者能看到审批状态不等于能批准；审批结果与拒绝原因同样留痕。

### 3.7 权限的最小单元

最小单元不是角色名称，而是：

`Grant(subject, resource, action, constraints, effect, expires_at)`。

- `subject`：用户；设备与 Agent 是执行上下文，不独立扩大用户权限。
- `resource`：org/project/session/task/draft/artifact/memory/budget/audit/environment。
- `action`：`read/run/edit_draft/write_worktree/create_change_proposal/write_shared_ref/approve/manage_config/manage_members/manage_budget/share` 等。
- `constraints`：路径、工具域、模型、环境、金额、是否允许自批、有效期等。
- 默认拒绝；显式 deny 优先；下级范围不能扩大上级授权；客户端提交的角色声明永远不是授权事实。

目标三类人可准确表达：

| 类型 | 能做什么 | 不能做什么 |
|---|---|---|
| Observer | 读被共享的项目、会话、任务、产物和允许的审计 | 不能运行 Agent、改草稿、创建产物、审批、改配置 |
| Run-only Collaborator | 创建任务、运行 Agent、编辑分配的草稿、写自己的 worktree、创建变更提案 | 不能写共享保护引用、合并、管理成员/配置/预算；任务内自动检查点 commit 不等于获得共享提交权 |
| Project Admin | 协作者能力 + 项目配置、共享范围、项目成员与合并管理 | 默认不能调组织总预算、管理其他项目或越权读取私人会话 |

现有模型中，`Observer` 只在 `collab::Role` 枚举层可表达；`Maintainer` 同时含 `RunAgent/EditFiles/EditBlock`，过宽且没有共享引用语义；server 的 `member/admin/owner` 面向通用资源，不能表达 run-only；core 的 `Actor` 又可由调用方声明。因此三类人**目前都不能作为完整、可远程执行的真实角色验收**。

## 4. 目标架构

### 4.1 权威边界

| 状态 | 唯一权威 | 本地副本/缓存的职责 | 禁止事项 |
|---|---|---|---|
| 用户、组织、成员、登录 | server `mt_*` | 短期设备凭据与受限离线快照 | core 自建第二套人类用户表 |
| 项目与协作元数据 | 协作域 `col_*`，必须引用 `mt_orgs/mt_users` | 只读缓存与待同步 outbox | 用本地路径替代 `project_id` |
| 源代码 | Git commit 与保护引用 | worktree、个人任务分支、离线检查点 | CRDT 直接写共享引用、自动强推 |
| 任务/运行 | 服务端状态机与版本号 | 执行进度上报、心跳、离线观察 | 多客户端各自决定最终状态 |
| 共享草稿 | CRDT 文档与检查点版本 | 离线副本 | 把草稿当已评审代码 |
| 产物 | DB 元数据 + 内容寻址对象存储 | 按 ACL 缓存指定版本 | 以本机路径作为共享下载授权 |
| 配额与结算 | `mt_quota_ledger/mt_quota_balances` | 实际用量观察、幂等待结算记录 | 离线伪结算、双账本相加 |
| 审计 | 只追加事件与关联证据存储 | 受限导出 | 用有界 UI 台账充当合规留存 |
| presence | 当前连接的 ephemeral 状态 | TTL 内显示 | 永久保存每次光标移动 |

### 4.2 逻辑数据模型

以下是逻辑实体，不要求机械另建一套重复数据库。`mt_*` 已承载的权威继续复用；`col_*` 只补协作域，所有组织引用必须指向 `mt_orgs.id`，用户引用必须指向 `mt_users.id`。

| 实体 | 关键字段与约束 | 所有权与用途 |
|---|---|---|
| `mt_users / mt_orgs / mt_memberships` | 沿用现有主键与会话体系 | 自然人、租户和组织成员权威 |
| `col_invitations` | `id/org_id/project_id/email/role/token_hash/expires_at/status/invited_by/accepted_by` | 支持未注册邮箱、过期、撤销与接受审计 |
| `col_grants` | `subject_user_id/resource_type/resource_id/action/constraints/effect/expires_at` | 能力授予；角色是模板，不替代逐次校验 |
| `col_projects` | `id/org_id/name/repo_keys/default_branch/visibility/revision/created_by` | 组织拥有的逻辑项目 |
| `col_workspace_bindings` | `id/project_id/binding_type/device_id/environment_id/root_hint/created_by/last_seen_at` | 本地、SSH、云端的项目映射；不暴露不必要绝对路径 |
| `col_environments` | `id/project_id/kind/spec_digest/spec_uri/status/created_by` | 可复现环境定义，不是某次运行实例 |
| `col_execution_instances` | `id/environment_id/task_id/target/status/current_commit/lease/expires_at` | 每任务临时执行实例及回收状态 |
| `col_sessions` | `id/project_id/created_by/visibility/controller_user_id/lease_epoch/revision` | 私人或项目共享会话；控制权有版本 |
| `col_session_participants` | `session_id/user_id/access/invited_by` | 对私人或受限会话做例外授权 |
| `col_tasks` | `id/project_id/session_id/created_by/base_commit/branch_ref/status/budget_policy_id/idempotency_key/revision` | 隔离执行边界；状态条件写 |
| `col_runs` | `id/task_id/attempt/actor_user_id/agent_id/status/started_at/ended_at/heartbeat_at` | 每次任务执行尝试、发起人与恢复关系 |
| `col_agent_runs` | `id/run_id/parent_agent_run_id/agent_id/role_kind/assignment/worktree_ref/status/budget_share/started_at/ended_at` | 主 Agent、子代理、专家、蜂群的分层执行与预算份额 |
| `col_event_log` | `event_id/stream_id/stream_seq/org_id/project_id/session_id/run_id/actor/kind/payload/created_at/cause_mutation_id` | 持久有序事件；`event_id` 与 `(stream_id,stream_seq)` 唯一，一条命令可产生多个事件 |
| `col_mutation_receipts` | `org_id/mutation_id/actor_user_id/device_id/request_hash/result_ref/redaction_version/created_at` | 以 `(org_id,actor_user_id,mutation_id)` 唯一，`device_id` 只作审计属性；同一用户跨设备重放返回首次结果，不同用户必须独立鉴权并视为新命令 |
| `col_sync_cursors` | `device_id/stream_id/last_acked_seq/outbox_acked_through/retracted_through/updated_at` | 设备续传、outbox 确认和记忆撤回水位 |
| `col_drafts` | `id/project_id/session_id/current_checkpoint/crdt_snapshot_uri/revision` | 共享草稿元数据与持久快照 |
| `col_artifacts` | `id/project_id/session_id/task_id/logical_path/current_version/visibility/created_by` | 逻辑产物及共享 ACL |
| `col_artifact_versions` | `artifact_id/version/sha256/size/mime/storage_uri/base_version/created_run_id/created_at` | 不可变内容版本；支持回滚和审计 |
| `col_memory_entries` | `id/scope_type/scope_id/key/current_revision/status` | 个人、项目、组织记忆的稳定身份 |
| `col_memory_revisions` | `memory_id/revision/value_or_uri/state/provenance/evidence/author/approver/valid_from/expires_at/supersedes` | proposal/active/retracted 版本与审查证据 |
| `col_memory_derivations` | `derived_kind/derived_id/derived_from_revision/stale` | 撤回时定位摘要、向量、压缩上下文与缓存 |
| `col_budget_policies` | `scope_type/scope_id/unit/soft_limit/hard_limit/overage_policy/version/approved_by` | 组织、项目、任务、成员的分层限额 |
| `col_budget_reservations` | `id/org_id/project_id/task_id/run_id/policy_version/unit/reserved_amount/status/expires_at/settled_source_id` | 任务预留、释放与结算关联；不是实际用量或第二余额 |
| `col_usage_attribution` | `source_id/org_id/project_id/session_id/task_id/run_id/user_id/agent_id/unit/observed_usage/cost/price_version` | 关联实际计量与协作维度；不是第二余额账本 |
| `col_approvals` | `id/action_digest/requester/approver/status/expires_at/step_up_evidence/resolved_at` | 一次性、动作绑定的敏感授权 |
| `col_audit_events` | `id/org_id/project_id/trace_id/run_id/actor/domain/action/object/result/prev_hash/hash/created_at` | 协作域只追加审计；与 `mt_audit_log` 通过同一 trace 联合查询 |
| `col_outbox`（设备端） | `mutation_id/device_id/device_seq/base_revision/payload/status` | 离线写意图，不是云端已成功事实 |

### 4.3 权限矩阵

“允许”均指服务端在资源范围内校验后允许；`请求`表示只能发起审批，不能自行批准；`本人/本项目`表示不自动获得全组织权限。

| 动作 | Observer | Collaborator | Project Maintainer | Project Admin | Budget Manager | Org Owner/Admin |
|---|---|---|---|---|---|---|
| 读共享项目/会话/任务/产物 | 允许 | 允许 | 允许 | 允许 | 只读必要元数据 | 允许 |
| 运行 Agent / 创建任务 | 拒绝 | 允许 | 允许 | 允许 | 拒绝 | 允许 |
| 编辑共享草稿 | 拒绝 | 按分配允许 | 允许 | 允许 | 拒绝 | 允许 |
| 写个人 worktree / 创建变更提案 | 拒绝 | 允许 | 允许 | 允许 | 拒绝 | 允许 |
| 合并到保护引用 | 拒绝 | 拒绝 | 按分支保护允许 | 允许 | 拒绝 | 允许 |
| 高风险动作 | 拒绝 | 请求 | 请求或按策略审批 | 按策略审批 | 仅预算动作 | 按策略审批 |
| 管理项目配置与项目成员 | 拒绝 | 拒绝 | 部分配置，无成员管理 | 允许 | 拒绝 | 允许 |
| 管理组织总预算 | 拒绝 | 拒绝 | 拒绝 | 拒绝 | 允许并留 step-up | 允许 |
| 管理组织成员与安全策略 | 拒绝 | 拒绝 | 拒绝 | 拒绝 | 拒绝 | 允许；owner 转移仅 owner |
| 读组织审计 | 拒绝 | 本人/本项目 | 本项目 | 本项目 | 预算域 | 允许 |
| 扩大共享范围 | 拒绝 | 拒绝 | 请求 | 项目内允许 | 拒绝 | 允许 |

补充约束：

- Org Owner/Admin 的组织管理权不自动打开所有标记为私人的会话与记忆；私人内容需要显式共享或合规导出流程。
- Project Maintainer 与 Admin 的区别是成员管理和安全关键配置，避免把“能合并代码”扩大成“能授予权限”。
- Budget Manager 可不占运行席位，体现管理与使用分离。
- Agent 继承发起用户、任务与环境三者交集的最小权限；子代理、专家和蜂群不能突破这个交集。

### 4.4 人类团队与 Agent 编队

人类组织决定“谁有权做什么”，Agent 编队决定“这次任务如何分工”。两层不能互相冒充：主 Agent、子代理、专家和蜂群都不是组织成员，不能持有独立于发起人的权限。

| 角色 | 责任与共享输入 | 输出与禁止事项 |
|---|---|---|
| 人类成员 | 设置目标、共享范围、预算、环境与可接受风险 | Observer 观察；Collaborator 发起；Maintainer/Admin 验收与合并。任何 Agent 结果都不能自行扩大这些人的授权 |
| 主 Agent | 每个任务一个主控；接收用户授权、有效组织/项目记忆、当前任务证据与预算 | 拆解任务、分配独立工作区、核验子代理证据并形成变更提案；不能自批高风险动作、自提预算或直接合并共享引用 |
| 子代理 | 只接收完成子任务所需的最小上下文、工具域、路径、预算份额和 `base_revision` | 在独立 worktree/实例中产出 diff、日志和证据；不能读其他成员私人记忆，不能写共享引用，不能无界再派生 |
| 专家/验证者 | 默认只读，使用独立上下文查看产出、显式标准与必要回归证据 | 给出通过、拒绝或证据不足；不直接改主工作区，不以模型自评替代确定性验证 |
| 蜂群 | 有界、只读地枚举候选方案、检索点或风险假设 | 去重后交给主 Agent；不直接共享可变状态，不把候选数量当质量证据 |

标准执行链固定为：

`授权的人类命令 → 服务端创建 task/run 与预算预留 → 主 Agent 规划 → 子代理隔离执行 → 主 Agent 汇总并验证 → 专家/确定性门禁复核 → 人类批准与合并 → 用量结算和审计收口`。

记忆与上下文按以下顺序组装：先过滤无权限和已撤回条目，再注入组织强制策略、项目有效决策、当前任务契约与证据，最后按任务需要加入个人体验偏好。子代理只得到其任务切片，不继承完整人类会话。

Agent 编队的 mailbox/blackboard 是 `col_event_log` 在任务范围内的投影，生命周期止于任务及其审计；`MemoryScope::Shared` 也只能映射为这个**任务级共享黑板**，不能隐式写入个人、项目或组织长期记忆。需要沉淀的经验仍必须走 §3.3 的提案与审批程序。

### 4.5 状态与冲突策略总表

| 状态类型 | 写入协议 | 冲突处理 | 恢复与验证 |
|---|---|---|---|
| Git 源代码 | 任务分支 + change proposal + 保护引用 | 三方合并；冲突或语义验证失败由 maintainer 裁决 | commit/diff、构建、测试、评审记录 |
| 共享文本草稿 | CRDT update + 持久快照 + 检查点 | 自动收敛内容；检查点由人确认 | state vector、快照、检查点版本 |
| 任务/运行状态 | 服务端状态机 + `expected_revision` | 过期写返回冲突并重新读取 | 持久事件、心跳、终态校验 |
| 共享会话控制 | 控制租约 + `lease_epoch` | 旧 epoch 命令拒绝；强制接管需授权并审计 | 租约到期、命令回执 |
| 文件/产物 | 不可变版本 + 可选 CAS/租约 | 保留版本；不可合并则人工选择 | sha256、base_version、内容回读 |
| 权限/配置/预算 | 服务端事务 + 版本 + 审批 | 默认拒绝过期写，禁止 CRDT 合并权限 | 版本、审批、审计 |
| 记忆 | 版本化提案/激活/撤回 | 上级强制策略优先；错误条目 tombstone | 撤回水位、派生失效、重新注入检查 |
| 配额 | 数据库条件更新 + 幂等 source | 不用 CRDT；冲突返回 `IDEMPOTENCY_CONFLICT` | 余额与 ledger 对账 |
| 外部副作用 | `mutation_id` + 状态查询 + 一次性审批 | 未知就等待/对账，不盲重试 | 外部回执与本地审计一致 |
| presence | ephemeral update + TTL | 每客户端最新状态，过期删除 | 重连重建，不回放历史光标 |

### 4.6 同步协议

#### 频道与帧

每类状态使用独立频道：`project / session / task / draft / presence / approval`。每帧至少携带：

| 字段 | 用途 |
|---|---|
| `protocol_version` | 向后兼容与拒绝未知危险语义 |
| `org_id/project_id/stream_id` | 租户与资源路由 |
| `actor_user_id/device_id/agent_id` | 人、设备与 Agent 归因 |
| `stream_seq/mutation_id` | 有序续传与端到端幂等 |
| `base_revision/lease_epoch` | 乐观并发与旧控制权拒绝 |
| `kind/payload/redaction_version` | 事件语义与脱敏口径版本 |
| `trace_id/created_at` | 跨审计、用量和工具事件关联 |

`presence` 可以不要持久序号与正文留存；`quota/config/approval` 不得作为 CRDT 频道。

#### 命令流程

1. 客户端建立出站认证连接，发送 `hello(project, session, device, last_seq, state_vector, outbox_start)`。
2. 服务端校验身份和频道 ACL，返回 `welcome(current_revision, lease, snapshot_or_resume, revoked_memory_epoch)`。
3. 写命令必须带 `mutation_id`；服务端在事务内完成 ACL、版本、预算与审批校验，再写状态、事件和必要审计。
4. 服务端按 `(org_id, 认证用户, mutation_id)` 查询幂等回执，成功后向发送者返回原 `mutation_id + new_revision + stream_seq`，向其他授权成员广播；相同 `mutation_id + request_hash` 返回第一次结果，不再次执行；同 id 不同请求哈希返回 `IDEMPOTENCY_CONFLICT`。设备只用于审计，不改变同一用户的回执作用域。
5. 版本冲突返回 `CONFLICT(current_revision, authoritative_snapshot)`；权限不足返回 `FORBIDDEN`，跨租户资源统一不泄露存在性。
6. 审批型命令先返回 `APPROVAL_REQUIRED(action_digest)`；批准后必须再次核对当前资源版本，不能执行过期动作。
7. 断线重连按 §3.5 的八步恢复。全部 outbox 被确认且没有未解决冲突时，客户端才显示“已同步”；存在冲突时显示“需要处理”，不得把“已收到冲突回执”冒充状态收敛。

#### 事件保留与快照

- 任务、会话、权限、审批、记忆撤回使用持久事件；保留期由合规与存储策略决定。
- 高频工具 delta 可按运行分片与摘要，但终态、工具边界、错误和审计证据不可丢。
- 事件超出保留窗口时以快照恢复，并给出新序号；不承诺无限回放。
- CRDT 定期压缩为快照并保留必要更新；快照本身也要版本、ACL 和哈希。
- 快照与事件都是服务端授权后的投影，私人会话不进入组织公共快照。

### 4.7 安全、隐私与可用性不变量

1. 本地网关继续只监听回环；远程协作通过受控 relay 或 SSH 执行目标，绝不以 `0.0.0.0` 代替团队认证。
2. 每个 RPC、WS 订阅、REST 下载、事件回放、对象存储签名 URL 都独立校验同一项目 ACL，不能只保护列表页。
3. 跨租户缓存键必须包含 `org_id/project_id`；模型前缀缓存、向量索引、记忆与产物缓存同样如此。
4. 凭据只以 `credential_ref` 注入指定任务与环境，不进入事件、CRDT、Git、产物、记忆和审计正文。
5. 默认最小收集：presence 不永久化，工具参数脱敏，路径只给必要信息，未知成本保持未知。
6. 断网不放宽权限、不伪造云端成功、不把旧队列直接重放为有副作用动作。
7. 低硬件配置仍是本地路径的一等能力；团队功能不得强制要求云端模型或高性能云实例才能查看本地项目。
8. 新能力应嵌入现有会话、项目与设置面，不以新增大量页面掩盖底层身份和同步缺口。

## 5. 外部样本：只取有判断价值的部分

| 样本 | 官方事实 | 对本项目的取舍 |
|---|---|---|
| VS Code Live Share | 单 host、多 guest；内容留在 host；会话结束收回访问；支持光标、只读、访客批准和终端分权。官方现标注维护模式。[cite:1] | 借鉴有时效的主机会话、按能力授权与出站 relay；不把它变成新依赖，不默认开放终端。 |
| GitHub Codespaces | 云端 Docker/VM 环境，dev container 配置可入库复现，可从浏览器、VS Code、CLI 接入。[cite:2] | 将项目、环境定义、执行实例与协作会话解耦；云环境一致性不等于多人共写协议。 |
| Cursor Teams | Member 无账单和管理后台权限；Admin 管成员、SSO、追加用量上限和分析；Unpaid Admin 不占付费席位。[cite:3] | 组织管理、预算管理与运行席位分离；权限矩阵不能让所有项目 maintainer 自动管账。 |
| Replit | 官方工程文说明文件修改通过 OT，文件权威移至服务器，各客户端连接同一服务频道。[cite:4] | 实时文本需要操作频道和明确权威，不能用整文件覆盖或定时 Git 合并冒充在线共写。 |
| Figma | 同对象同属性采用服务器顺序的 last-writer-wins；服务端是中心权威，属性级冲突语义与文本不同。[cite:5] | 每类字段必须声明冲突粒度；LWW 可用于简单属性，不能直接套到代码文本、权限和任务终态。 |
| Git worktree / merge | worktree 在同一仓库提供独立工作树与 HEAD/index；merge 用于集成分叉，冲突需要解决。[cite:6][cite:7] | Git 是持久分叉与显式集成权威，适合人和 Agent 的任务隔离；实时草稿只是进入 Git 前的加速层。 |
| Copilot cloud agent | 每任务使用独立临时 Actions 环境，在分支修改、审查 diff 并创建 PR。[cite:8] | 云端 Agent 采用任务级隔离、最小仓库范围和 Git/评审交付，不让多个 Agent 共享同一长期工作区。 |

这些样本共同支持同一个判断：**共享控制面、隔离执行面、显式交付面**比“大家同时进入同一个目录”更可靠；实时协同是特定文档与在场状态的增强，不是所有状态的统一数据库。

## 6. 分阶段路线

### 阶段一：团队能用——异步共享、隔离执行、可审计交付

**目标**：两名以上真实用户能在同一组织下看到授权项目；observer 只看，collaborator 能跑独立任务并提交变更提案，maintainer 能评审合并；每个动作、文件和成本可关联。

**依赖**：

- 在内测环境显式开启 server 多租户开关，完成核心身份桥接；禁止调用方自报角色成为授权事实。
- 确定 `mt_*` 为组织/配额权威，建立 `project_id` 与存量本地路径的迁移映射。
- 受控 relay、项目 ACL、邀请流程、Git 保护引用、产物版本存储、统一 `run_id/trace_id`。
- 最小持久任务/运行事件与已提交会话消息日志；阶段二再扩展为高频、多频道的序号/快照同步，不在阶段一依赖实时光标基础设施。
- 最小持久 outbox、`col_mutation_receipts`、ack/冲突回执和外部副作用状态查询；阶段一只保证写意图不丢与重放安全，不承诺离线多写自动合并。
- PostgreSQL 若作为正式组织库，必须先完成真实实例的 RLS、并发、迁移和清理验证；SQLite 测试不能替代。

**交付范围**：

- 组织与项目成员、邀请、角色和能力授予。
- 共享项目列表、共享任务/会话只读观察、任务 claim、基础在线状态。
- 每任务分支/worktree、变更提案、评审合并、语义验证。
- 项目共享产物版本与按版本授权下载。
- 组织结算 + 项目/任务/成员归因，任务预算与超额暂停。
- 最小持久 outbox、幂等回执、同步 ack 与冲突可见状态。
- 人/设备/Agent/审批/diff/产物/用量关联的运行审计导出。

**明确不做**：

- 不做多人光标、CRDT 共写、共享交互终端。
- 不做跨设备透明离线多写合并；离线只保证个人分支与 outbox 不丢。
- 不做云端托管执行实例，不开放公网 core 网关。
- 不把所有存量私人文档、会话和产物默认迁移为组织共享。

**主要风险与抑制**：

| 风险 | 抑制与验收 |
|---|---|
| 三套身份模型并存导致串户 | core 只接受服务端映射的 Principal；跨组织读取、WS、下载、缓存反例全部拒绝 |
| 存量会话只有路径和 bot owner | 迁移只补 `project_id/created_by`，不把 bot owner 当人类作者；无法确定的历史归属标未知 |
| 多任务写同一工作树 | 两用户、两 Agent 同仓并行测试；不得互相覆盖，冲突必须产生独立候选 |
| server 配额与 core usage 双扣 | 以 `source_id` 对账；同一运行重放不得改变余额 |
| observer/run-only 只做了 UI 隐藏 | 直接调用 RPC/WS/REST 验证 observer 不能 run、collaborator 不能写保护引用或配置 |
| 审计看似存在但缺关键链 | 随机抽一个 run，按固定路径还原人、审批、工具、文件、成本与结果；缺一项即不通过 |

### 阶段二：实时协作——共享会话、presence、草稿与可靠重连

**目标**：成员能看到同一权威会话与任务进展，知道彼此正在做什么；在同一共享草稿中共同编辑并安全断线恢复。

**依赖**：

- 阶段一全部权限与审计不变量。
- 持久分频道事件日志、序号/快照协议、共享会话控制租约。
- CRDT 持久快照、更新日志、撤回与派生缓存失效。
- 在阶段一最小持久 outbox 与幂等回执之上，扩展多频道续传、权威快照、共享草稿冲突恢复和跨设备协调。

**交付范围**：

- 共享会话事件、评论、任务/模块 presence、控制租约与冲突提醒。
- 共享文本草稿的 CRDT、光标、选区、跟随与检查点。
- 断线续传、快照恢复、幂等 outbox、冲突可见化。
- 按需只读共享终端输出；交互终端作为独立高风险授权，不随房间默认开启。

**明确不做**：

- 不用 CRDT 管 Git index、任务状态、权限、配额、审批或二进制。
- 不广播私人会话、私人光标和全部组织成员的永久活动轨迹。
- 不因 CRDT 字节收敛而跳过构建、测试和人工检查点。
- 不在网络未知时盲重放部署、删除、支付、发送等动作。

**主要风险与抑制**：

| 风险 | 抑制与验收 |
|---|---|
| 高频事件挤爆存储与弱设备 | 分频道限流、快照、delta 分片；弱设备只订阅任务摘要仍可工作 |
| 多客户端状态各自为政 | 并发与乱序测试验证同一权威 revision；旧 lease/旧 seq 写必须拒绝 |
| CRDT 长期膨胀与隐私残留 | 快照压缩、保留策略、删除/撤回传播测试；不得只清 UI |
| 重连导致重复副作用 | 对每类写操作做断线故障注入；相同 mutation 只能有一次外部效果 |
| 团队记忆错误扩散 | 撤回后在线与离线副本均停止注入，所有 derived_from 缓存标 stale |

### 阶段三：云端同一个项目——统一项目、弹性执行、离线回同步

**目标**：同一项目可从本地、SSH 与云端访问；云端任务在可复现、可回收、受预算和审计约束的临时实例中运行；离线改动可安全回同步。

**依赖**：

- 阶段一、二全部能力。
- 环境定义与 digest、云端执行调度、对象存储、密钥代理、relay 高可用。
- 云端预算预留、实例租约和孤儿回收、正式数据库的真实并发与隔离验证。
- 数据驻留、保留、导出、删除与合规策略。

**交付范围**：

- 统一 `Project + WorkspaceBinding + ExecutionTarget`。
- 每任务云端临时实例、环境复现、最小仓库范围、工具与网络策略。
- 本地/SSH/云端任务与产物统一时间线，代码仍经 Git 交付。
- 离线个人分支、共享草稿和 outbox 的安全回同步。
- 云端成本、实例、工具、文件、审批和结果的统一审计。

**明确不做**：

- 不做多人共享一棵长期可变云 VM 工作树。
- 不做自动强推、自动解决所有离线冲突或无限离线云端额度。
- 不把整台设备文件、凭据和私人记忆默认上传云端。
- 不在 PG/云实例/真实外部副作用未验证时宣称生产可用。

**主要风险与抑制**：

| 风险 | 抑制与验收 |
|---|---|
| 孤儿实例与云成本失控 | 实例 lease、预算硬上限和回收故障测试；未知实例只能对账，不能假报已销毁 |
| 环境漂移导致结果不可复现 | 任务记录 `spec_digest/base_commit/tool_versions`；同配置重跑验证环境一致 |
| 密钥经日志、CRDT、记忆或产物泄露 | 密钥 broker、引用注入、全频道反例扫描；泄露即吊销与轮换 |
| 网络分区形成双权威 | 云端配额、任务终态和权限只认服务端；本地只保存观察与待同步意图 |
| 跨组织数据驻留与删除不完整 | 组织区域绑定、导出/删除清单、对象版本与派生数据核验 |

## 7. 跨阶段验收不变量

以下任一条失败，都不得宣称对应阶段完成：

1. 跨组织的项目、会话、事件、记忆、缓存、产物与审计读取全部失败，且不泄露资源是否存在。
2. 无认证 Principal、仅客户端声明角色、过期邀请、过期租约、过期审批均不能执行写动作。
3. observer 直接调用运行接口失败；run-only 直接写保护引用、配置、成员和预算失败。
4. 同一 `mutation_id` 的重连、刷新、多设备重放不会重复扣费或重复产生外部副作用。
5. 两任务并发改同一文件不会静默覆盖；文本无冲突后仍须通过语义验证才能合并。
6. 记忆撤回后，在线与离线恢复副本都不再注入旧条目，派生摘要和向量缓存同步失效。
7. 成本未知显示未知，不能写成 0；实际结算只发生一次，余额与归因可相互对账。
8. 任一共享运行都能按固定路径还原主体、Agent、工具、审批、文件、产物、用量和结果；缺项明确标缺口，不称完整。
9. 本地核心在断网时保持可用，但云端专属动作明确不可用；没有本地推理资源时不得伪造离线 Agent 成功。
10. 阶段验收必须提供真实多用户、跨设备、断线与越权反例，不接受只用单进程单用户测试替代团队协作证据。

## 8. 最终架构裁决

1. 以 `mt_*` 为组织与交易控制面权威，以 `col_*` 补协作域，不再建立第三套用户、组织或余额。
2. 以 `Project` 统一本地、SSH 与云端，以 `WorkspaceBinding/ExecutionTarget` 表达差异，取消“绝对路径就是项目”的跨端假设。
3. 以任务为最小执行隔离单元，以人/设备/Agent 为最小审计主体，以资源动作授予为最小权限单元。
4. 以 Git 管理代码交付，以服务端状态机管理任务和权限，以 CRDT 管理共享草稿，以不可变版本管理产物，以幂等和对账管理外部副作用。
5. 先做团队异步可用，再做实时共享草稿，最后做云端临时执行；每一步都不提前伪造下一阶段能力。
6. 当前最优先的工程缺口不是“再增加协作页面”，而是打通认证主体、项目所有权、能力授权、持久事件、用量归因和统一审计这条主干。

## 外部来源

- [cite:1] Microsoft Learn, [Live Share features and concepts](https://learn.microsoft.com/en-us/visualstudio/liveshare/overview/features)，检索日期 2026-11-07。
- [cite:2] GitHub Docs, [What are GitHub Codespaces?](https://docs.github.com/en/codespaces/overview)，检索日期 2026-11-07。
- [cite:3] Cursor Docs, [Members, Roles, and Seat Types](https://cursor.com/docs/account/teams/members)，检索日期 2026-11-07。
- [cite:4] Replit Blog, [Making Repl.it Collaborative at Heart](https://replit.com/blog/collab)，官方工程文章，发布于 2019、更新于 2023；只用于理解其协议设计，不冒充当前功能清单，检索日期 2026-11-07。
- [cite:5] Figma Blog, [How Figma’s multiplayer technology works](https://www.figma.com/blog/how-figmas-multiplayer-technology-works/)，检索日期 2026-11-07。
- [cite:6] Git Documentation, [git-worktree](https://git-scm.com/docs/git-worktree/)，检索日期 2026-11-07。
- [cite:7] Git Documentation, [git-merge](https://git-scm.com/docs/git-merge/)，检索日期 2026-11-07。
- [cite:8] GitHub Docs, [About GitHub Copilot cloud agent](https://docs.github.com/en/copilot/concepts/agents/coding-agent/about-coding-agent)，检索日期 2026-11-07。
