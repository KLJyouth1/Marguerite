# 会话资产分层架构与表设计

> 日期：2026-11-03  
> **权威基线变更（2026-11-06 · 用户拍板 · supersede）**：本文第 13 行「官网只消费公开投影；不据此新增公开页面，也不把静态 JSON 当成有登录、支付或订单能力的后端」与第 166 行「当前无支付通道」这两条**内部设计稿边界**，已被用户决策「把 Marguerite 从单机桌面 + 静态官网扩展为带登录 / 支付 / 配额的多租户后端」推翻。原文保留仅为历史可审计，**不再作为架构约束**。新权威入口见 [多租户工作台 · 质量守恒 Harness 架构设计](2026-11-06-multitenant-quality-harness.md) 第 0 节，可执行数据契约见 [multitenant-v1.sql](multitenant-v1.sql)。本文其余表设计未随本次拍板自动生效，仍按其原有状态标注。
> 状态：**设计稿，未验证；全部目标表均为规划中 / 未落地。**  
> 范围：只定义会话资产化、市场公开投影与接收者 fork 的边界。本文不创建表、不接 RPC、不修改 `website/`。  
> 关联文档：市场与分享 UI（历史标识 `b6ab2b6b:docs/design/market-and-share-ui-spec.md`）、发布与 fork 时序（历史标识 `b6ab2b6b:docs/design/publish-and-fork-sequence.md`）。

## 1. 口径与硬边界

- “已有 RPC / 现有承载点”只表示本次静态阅读能找到代码入口，不表示本次运行过端到端验证。
- “规划中 / 未落地”表示没有同名生产表、目标服务或目标 RPC；不得把本文当成上线说明。
- 公开案例是用户选择后的白名单投影，不是原始会话备份。原始 `sessions.export` 会包含 `thinking`、工具输入/输出与项目路径，见 [`sessions_portability.rs:95-124`](../../core/src/gateway/sessions_portability.rs#L95-L124)，不能直接作为公开发布格式。
- 官网只消费公开投影；不据此新增公开页面，也不把静态 JSON 当成有登录、支付或订单能力的后端。
- fork 产生新的本地身份与运行上下文，不恢复发布者的审批、凭据、记忆库、断点或工具副作用现场。

## 2. 分层架构图（文本版）

图例：`产出`＝谁写数据；`存储`＝数据放在哪里；`读取`＝谁消费。带“规划”的节点均未落地。

```text
┌─ L0 工作台本地会话与执行证据（现有数据源）
│  产出：用户输入；Core 会话/工具执行；Python 侧车经网关提供能力；产物由工具写盘
│  存储：sessions.db（会话、消息、turn attempts）；工作区产物；上下文台账；
│        turn-checkpoints.db；长/短期记忆库；tool-ledger.db
│  读取：本地会话所有者；Core/Gateway；task.receipt；模型上下文装配
│  公开边界：原始消息、thinking、记忆库、断点、缓存、台账、凭据默认不公开
│
│  仅提取用户勾选的消息、产物、公开轨迹、验收与许可
▼
┌─ L1 私有资产快照与案例草稿（规划）
│  产出：case.draft / 快照适配器（待建 RPC）
│  存储：本地 snapshots、cases（均为规划中 / 未落地表）；私有草稿目录
│  读取：本地预览、扫描器、导出任务；其他会话与市场不可读
│  关系：snapshot 固定来源；case 固定标题、许可、兼容要求、checks 与发布状态
│
│  扫描 → 预览 → 明确确认；内容变化则重新扫描
▼
┌─ L2 可核验案例包与导出任务（规划；底层打包脚本已存在）
│  产出：case.export.create（待建 RPC）调用案例适配器；
│        scripts/case_pack.py 提供确定性 ZIP、哈希、扫描与安全解包规则
│  存储：用户选择的 .mgtcase；manifest.json；导出任务状态（任务存储待设计）
│  读取：case.export.status/cancel/download（均待建 RPC）；本地提交者；审核者
│  安全：路径、文件哈希、密钥、本机路径、提示词注入、脚本模式与大小限制
│
│  提交的是包、摘要、许可和证据，不是整份本地数据库
▼
┌─ L3 发布审核与官网市场公开投影（规划）
│  产出：发布适配器 / 人工审核 / 静态条目生成器；未来商业服务才可能写订单
│  存储：发布侧 cases 公开投影；market_assets（规划中 / 未落地）；
│        官网静态 JSON；market_orders（规划中 / 未落地，当前无支付通道）
│  读取：审核者；官网市场视图；兼容性筛选；下载者
│  不公开：私有草稿、买家信息、订单备注、审核内部备注、凭据、原始会话键
│
│  下载 .mgtcase；是否提供深链不影响离线包语义
▼
┌─ L4 接收者检查、解包与 fork（规划）
│  产出：case.import.inspect/unpack、case.fork（均待建 RPC）
│  存储：隔离暂存区；接收者本机全新的 session / snapshot / case / run ID
│  读取：接收者确认界面；本地权限策略；新会话恢复路径
│  隔离：不继承原审批、凭据、运行状态、fence、effects、缓存或私有路径
│
│  用户再次批准后，才可执行 rerun/checks；fork 本身不自动运行
▼
┌─ L5 接收者的新运行与新证据（规划接线，复用现有本地执行源）
   产出：接收者显式启动的本地执行与验收
   存储：接收者自己的 sessions.db、产物、回执、审批与工具台账
   读取：接收者；新的 task.receipt；若再次分享则重新走 L1—L4
   原则：新结果不回写发布者资产；派生关系只记录不可变来源与摘要
```

## 3. 现有承载点与目标缺口

| 层 | 静态核对到的承载点 | 本设计缺口 |
|---|---|---|
| 本地会话 | `sessions / session_messages / turn_attempts` 见 [`persistence/session.rs:170-208`](../../core/src/persistence/session.rs#L170-L208)。 | 没有公开选择、资产版本、许可与派生关系。 |
| 回执 | `task.receipt` 在 [`protocol.rs:73`](../../core/src/gateway/protocol.rs#L73) 声明，在 [`methods.rs:2303`](../../core/src/gateway/methods.rs#L2303) 分派。 | 没有案例草稿、导出任务与发布契约。 |
| 本机分支 | `sessions.fork / forkThroughTurn / resume` 见 [`protocol.rs:712-714`](../../core/src/gateway/protocol.rs#L712-L714)；本机分支可能复制上下文与 `CompactState`，见 [`session/fork.rs:210-375`](../../core/src/session/fork.rs#L210-L375)。 | `case.fork` 不能直接复用“复制父会话现场”的语义，只能借鉴失败回滚。 |
| 回合断点 | `turn_checkpoints` 保存 messages/batch/effects，见 [`turn_checkpoint.rs:187-200`](../../core/src/agent/turn_checkpoint.rs#L187-L200)。 | 不是资产快照；fence 与副作用记录不得跨机搬运。 |
| 包工具 | `case_pack.py:29-83`（历史标识 `b6ab2b6b:scripts/case_pack.py#L29-L83`） 定义 schema、大小上限、扫描规则与密钥规则来源。 | 脚本是 CLI，不是七个目标 RPC，也不创建市场条目或 fork 会话。 |
| 市场 | 本设计只有静态公开投影与审核流程。 | 无市场后端鉴权、无实时下载统计、无支付通道、无订单写入方。 |

## 4. 数据分类与复制规则

| 数据 | 本地原始层 | 公开案例包 | fork 后的新会话 |
|---|---|---|---|
| 用户勾选的消息/公开轨迹 | 原始行保留 | 脱敏副本 + 摘要 | 作为不可信案例资料或新消息副本 |
| 产物 | 工作区原文件 | 勾选项 + bytes + SHA256 | 解包到隔离目录，用户选择后映射到新工作区 |
| 长/短期记忆、感知缓冲 | 原库保留 | 默认不读取；仅可人工改写最小 `initial_memory` | 不直接写记忆库；后续新对话按本地规则沉淀 |
| thinking、原始工具参数/输出 | 原库保留 | 禁止 | 不复制 |
| 审批、凭据、cookie、token、环境变量 | 本地安全边界内 | 禁止 | 不复制；重新审批、重新配置 |
| turn checkpoint、fence、batch、effects、tool cache/ledger | 本机运行时 | 禁止 | 新会话从新状态开始 |
| 来源关系 | 可含私有内部键 | 只含公开父案例 ID/版本/摘要 | 写入新的 `provenance`，不复用父身份 |

## 5. 表设计共同约定

以下是**逻辑 SQL 表设计，不是迁移文件**。`snapshots`、`cases` 目标是本地 SQLite；`market_assets`、`market_orders` 属于未来发布/商业服务，本稿不选定其物理数据库；`plugin_schema` 是规划索引。跨服务的 `case_id` / `asset_id` 只做逻辑引用，不能假装存在跨库物理外键。

- 五张表全部为 **规划中 / 未落地**；当前无写入方、无迁移、无查询 RPC，除非某一行明确描述未来角色。
- `TEXT` ID 都是不透明 ID；UTC 时间用 RFC3339 `TEXT`；哈希用小写 SHA256 hex；JSON 用规范化 JSON `TEXT`。
- 金额只用最小货币单位 `INTEGER`，禁止浮点数；订单不存完整卡号、支付 token 或密钥。
- 状态值用 `CHECK` 限制；同一物理库内的外键启用 `ON DELETE RESTRICT`。撤回保留历史，不做级联物理删除。
- 下列索引均是目标索引，未创建，未做性能测试。JSON 检索、分页和规模均**未测**。

### 5.1 `snapshots` — 资产来源快照

**状态：规划中 / 未落地。**从所选会话与回执生成不可变来源，不等同于 `turn_checkpoints`。

| 字段 | 类型 | 可空 / 默认 | 约束与含义 |
|---|---|---|---|
| `id` | TEXT | 否 / 无 | 快照 ID，`PRIMARY KEY`。 |
| `session_id` | TEXT | 否 / 无 | 本地来源会话键；公开投影不得暴露原值。 |
| `turn_no` | INTEGER | 否 / 无 | `CHECK(turn_no >= 0)`，来源回合序号。 |
| `fence` | INTEGER | 否 / 无 | 仅作本地来源证据；不得导出为跨机并发锁。 |
| `created_at` | TEXT | 否 / 无 | 快照创建时间。 |
| `parent_id` | TEXT | 是 / NULL | 自引用 `snapshots(id)`；fork 来源快照，公开包用公开父案例引用替代。 |
| `bundle_hash` | TEXT | 是 / NULL | 导出后的 `content_sha256`；未导出为 NULL。 |
| `visibility` | TEXT | 否 / `'private'` | `CHECK(visibility IN ('private','public'))`；公开前必须重走扫描与确认。 |

**约束**：`UNIQUE(session_id, turn_no, fence)`；`parent_id` 自引用外键；`bundle_hash` 不做全局唯一，允许相同内容有不同来源。  
**索引**：`idx_snapshots_session_turn(session_id, turn_no)`；`idx_snapshots_parent(parent_id)`；`idx_snapshots_bundle(bundle_hash)`；`idx_snapshots_visibility(visibility)`。  
**目标读写方**：由待建 `case.draft` 写私有快照，导出任务回填摘要；待建校验、导出、fork 读取。当前无人写入。

### 5.2 `cases` — 可发布案例

**状态：规划中 / 未落地。**

| 字段 | 类型 | 可空 / 默认 | 约束与含义 |
|---|---|---|---|
| `id` | TEXT | 否 / 无 | 案例 ID，`PRIMARY KEY`；fork 必须生成新 ID。 |
| `snapshot_id` | TEXT | 否 / 无 | 引用同库 `snapshots(id)`。 |
| `title` | TEXT | 否 / 无 | `CHECK(length(trim(title)) > 0)`。 |
| `summary` | TEXT | 否 / `''` | 任务摘要，不存营销评分。 |
| `author_id` | TEXT | 否 / 无 | 作者假名/组织内引用，不是鉴权凭证。 |
| `license` | TEXT | 否 / 无 | 许可标识与文本引用；不得默认继承仓库许可证。 |
| `min_kernel_version` | TEXT | 否 / 无 | 最低兼容版本；解析失败按未知处理。 |
| `checks` | TEXT | 否 / `'[]'` | 验收规则 JSON 数组；fork 不自动执行。 |
| `budget_template` | TEXT | 否 / `'{}'` | 预算上限模板；缺省不表示无限。 |
| `status` | TEXT | 否 / `'draft'` | `draft/review/published/withdrawn` 四值约束。 |
| `published_at` | TEXT | 是 / NULL | 仅真实上架后填写；待审时保持 NULL。 |

**约束**：`UNIQUE(snapshot_id, author_id)`；`snapshot_id` 物理外键仅在同一本地库成立；fork 用新快照和 `parent_id` 表达派生。  
**索引**：`idx_cases_snapshot(snapshot_id)`；`idx_cases_author_status(author_id, status)`；`idx_cases_status_published(status, published_at)`；`idx_cases_min_kernel(min_kernel_version)`。  
**目标读写方**：本地草稿、发布适配器、审核流程与市场投影生成器；当前无人写入。

### 5.3 `market_assets` — 市场资产公开索引

**状态：规划中 / 未落地。**官网静态 JSON 只是只读投影，不是本表。

| 字段 | 类型 | 可空 / 默认 | 约束与含义 |
|---|---|---|---|
| `id` | TEXT | 否 / 无 | 市场资产 ID，`PRIMARY KEY`。 |
| `case_id` | TEXT | 否 / 无 | 已发布案例的逻辑引用；跨服务时不声明伪物理外键。 |
| `kind` | TEXT | 否 / 无 | `snapshot/skill/plugin/bundle` 等真实类型。 |
| `version` | TEXT | 否 / 无 | 资产版本，与内核版本分开。 |
| `price_ref` | TEXT | 是 / NULL | 未来价格引用；当前无支付通道，保持 NULL。 |
| `license_tier` | TEXT | 否 / 无 | `free/commercial/private` 等授权层，不是证据等级。 |
| `downloads_count` | INTEGER | 否 / `0` | `CHECK(downloads_count >= 0)`；没有真实完成事件时不得估值。 |
| `bundle_sha256` | TEXT | 否 / 无 | 包字节 SHA256；市场条目必须与包对账。 |

**约束**：`UNIQUE(case_id, kind, version)`；`UNIQUE(kind, bundle_sha256)`；缺少许可或真实包摘要不得进入公开投影。  
**索引**：`idx_market_assets_case(case_id)`；`idx_market_assets_kind_version(kind, version)`；`idx_market_assets_hash(bundle_sha256)`；`idx_market_assets_tier(license_tier)`。没有真实统计前不建“下载热度”排序索引。  
**目标读写方**：发布流程/静态条目生成器写；市场视图与兼容筛选读。当前无人写入，下载量 UI 应显示“未统计”。

### 5.4 `market_orders` — 商业订单预留

**状态：规划中 / 未落地；当前无支付通道。**本地工作台、官网静态站和案例脚本均不能创建真实订单，当前没有支付回调、结算、退款或订单 RPC。

| 字段 | 类型 | 可空 / 默认 | 约束与含义 |
|---|---|---|---|
| `id` | TEXT | 否 / 无 | 内部订单 ID，`PRIMARY KEY`。 |
| `asset_id` | TEXT | 否 / 无 | 未来对 `market_assets.id` 的逻辑引用。 |
| `buyer_ref` | TEXT | 否 / 无 | 买家假名引用，不存支付凭据。 |
| `amount` | INTEGER | 否 / 无 | `CHECK(amount >= 0)`，最小货币单位。 |
| `currency` | TEXT | 否 / 无 | 未来货币代码，与 `amount` 同义解释。 |
| `status` | TEXT | 否 / `'created'` | 未来 `created/settled/cancelled/refunded` 状态约束。 |
| `created_at` | TEXT | 否 / 无 | 未来订单创建时间。 |
| `settled_at` | TEXT | 是 / NULL | 只有真实结算凭据才可填写。 |
| `note` | TEXT | 否 / `''` | 运营备注，不存敏感支付原文。 |
| `merchant_id` | TEXT | 是 / NULL | **预留：商户号；当前无人写入。** |
| `order_no` | TEXT | 是 / NULL | **预留：平台订单号；当前无人写入。** |
| `channel` | TEXT | 是 / NULL | **预留：支付渠道；当前无人写入。** |
| `channel_order_no` | TEXT | 是 / NULL | **预留：渠道订单号；当前无人写入。** |
| `callback_status` | TEXT | 是 / NULL | **预留：回调状态；当前无人写入，未来约束为 `pending/verified/failed`。** |
| `refund_status` | TEXT | 是 / NULL | **预留：退款状态；当前无人写入，未来约束为 `none/requested/partial/refunded/failed`。** |

**约束**：接支付前必须补渠道订单幂等约束与回调验签设计；规划唯一键为 `(merchant_id, channel, channel_order_no)`，但当前未创建、未验证，NULL 语义也未测。不得凭本地字段把订单标成已支付或已退款。  
**索引**：`idx_market_orders_asset(asset_id)`；`idx_market_orders_buyer(buyer_ref, status)`；`idx_market_orders_created(created_at)`；预留 `idx_market_orders_channel_order(merchant_id, channel, channel_order_no)`；预留 `idx_market_orders_callback(callback_status)`；预留 `idx_market_orders_refund(refund_status)`。  
**当前读写方**：**无人写入，无生产读取方。**未来只能由真实商业订单/支付服务写入；本地离线 bundle 不读取订单表，分享弹窗不显示价格或购买按钮。

### 5.5 `plugin_schema` — 插件清单索引

**状态：规划中 / 未落地。**当前插件清单/注册表不是这张 SQL 表；可参考 [`plugins/manifest.rs:188-249`](../../core/src/plugins/manifest.rs#L188-L249)。

| 字段 | 类型 | 可空 / 默认 | 约束与含义 |
|---|---|---|---|
| `plugin_id` | TEXT | 否 / 无 | 插件稳定 ID，复合主键之一。 |
| `version` | TEXT | 否 / 无 | 清单版本，复合主键之一。 |
| `kind` | TEXT | 否 / 无 | 插件/技能声明类型，复合主键之一。 |
| `capabilities_json` | TEXT | 否 / `'[]'` | 能力声明 JSON，不代表能力已接通或可执行。 |
| `min_kernel_version` | TEXT | 否 / 无 | 最低兼容内核版本。 |
| `signature` | TEXT | 是 / NULL | 真实签名才填写；未签名保持 NULL。 |
| `status` | TEXT | 否 / `'draft'` | `draft/review/published/withdrawn` 四值约束。 |

**约束**：`PRIMARY KEY(plugin_id, version, kind)`；公开前必须通过清单、许可与能力声明检查。  
**索引**：`idx_plugin_schema_kernel(min_kernel_version)`；`idx_plugin_schema_status(status)`。不为整段 `capabilities_json` 建伪检索索引；JSON 查询方案与规模**未测**。  
**目标读写方**：未来插件包校验与发布流程写；市场兼容筛选与审核读。当前无人写入。

## 6. 公开投影与身份边界

| 数据 | 公开投影可含 | 永不因公开投影而暴露 |
|---|---|---|
| 快照/案例 | 假名 ID、标题、摘要、许可、版本、checks、公开摘要 | 原 session key、fence、私有消息、原项目路径 |
| 市场资产 | 类型、版本、授权层、包摘要、真实证据状态 | 内部结算信息、虚构下载量/评分 |
| 订单 | 不进入静态 JSON | 买家、金额、商户/渠道订单、回调与退款细节 |
| 插件索引 | 已发布版本的声明、兼容信息与真实签名状态 | 私钥、未审核能力、内部 hook/私有 API |

作者/组织身份必须在提交通道与审核记录中核验，不能由 JSON 自报。离线下载不联网鉴权；撤回只能阻止后续下载和 fork，不能回收已下载副本。

## 7. 已确定的产品规则与验证状态

- **v1 全部免费。**当前无支付通道，先付费会把最脆弱的支付/结算环节变成门槛；先证明“复跑”与“隔离 fork”成立再谈收费。付费也无法阻止已下载副本被复制，**不承诺 DRM**。
- **v1 不写作者分成比例。**分成机制待有真实成交与结算能力后再定；`market_orders` 继续保持预留字段、无人写入。
- **私有源门槛固定为：被接受贡献 + 受信复现 + 维护者复核 + 许可确认。**贡献接收与包摘要可机器登记/复算，作者或组织关系依赖人审；受信复现可复跑 checks、复算退出码和产物摘要，复现者身份与结果采信依赖人；维护者复核决定上架；许可字段与文本摘要可机器校验，授权充分性依赖人审。完整顺序见 publish-and-fork-sequence.md（历史标识 `b6ab2b6b:docs/design/publish-and-fork-sequence.md`）。
- **本次仅做静态代码/脚本核对与文档回读；未建表、未运行迁移、未做 RPC 调用、未做端到端验证。**
- 表容量、索引选择性、JSON 查询、订单唯一键的 NULL 行为：**未测**。发布/商业服务物理数据库不在本稿选型范围内，不影响上述免费与隔离规则。
