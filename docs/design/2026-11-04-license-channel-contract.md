# Marguerite 客户端双构建通道契约与改动清单

> 日期：2026-11-04  
> 状态：**设计契约；本轮只写文档，未改代码、未运行构建或全量门禁。**  
> 取证口径：回读当前工作树的 `core/`、`webui/`、`gui/`、`tui/`、`pyengine/`、`server/`、`website/`、`installer/`、`deploy/` 与构建脚本。服务端授权线正在并发写入，`server/` 当前整体为未跟踪目录；本文记录的是本次回读时的现状，不把尚未完成的实现描述成已发布能力。

## 1. 最终语义（先锁死）

- **internal（内测版）**：在编译期选择 `internal`，授权检查、授权网络请求、公钥与凭证状态机均不进入该构建；功能授权判断恒为允许，**天生无限制，和官网是否在线无关**。
- **public（公开版）**：在编译期选择 `public`，只使用内置 Ed25519 公钥验证服务端签发的 entitlement JWS，并按其中的 `features` 与离线状态判断服务授权；**客户端不读取价格、不判断“是否付费”、不根据 `tier` 自行推导功能**。
- **离线规则**：public 只有在“此前在线验签成功并保存过有效凭证”时才可能离线使用；`exp` 前按正常有效，过期后也不是自动获得 14 天宽限。**未观察到真实传输失败或 HTTP 5xx 时，即使已有有效快照也永不进入宽限。**从未有有效凭证、凭证验签失败、凭证被 authoritative revoke，或超过宽限期，均保持/回到受限。**断网本身永远不是解锁条件。**
- **宽限触发与边界**：只有当前进程在授权请求中实际观察到真实传输失败或 HTTP 5xx，才按快照的 `effective_now` 判断能否进入最多 14 天的离线宽限；`exp` 后第 13 天仍在窗口内可放行，第 14 天起拒绝。无快照时断网直接拒绝。观察标记只保存在内存，不写入快照或凭证，重启后必须重新观察网络失败；持久化的 `max_seen_unix` 高水位保证时钟回拨不延长宽限。
- **MIT 边界**：受限的是 `market.private.*`、商业支持、组织资产可见性（`organization.workspace`）等增值服务，不是本地 Rust/Python 内核、BYOK、推理、记忆、团队、工具或本地模型。现有官网也明确写着“付费买的是商业咨询、技术支持、私有市场空间、授权证明，不是软件本体”（`website/site-config.js:31-34,42-45,55-58,68-71`）。
- **构建旗标不是网络状态**：不得用 `online/offline`、DNS 成败、环境变量或配置文件切换 internal/public；网络状态只参与 public 已编译凭证状态机。

### 1.1 方案取舍

| 方案 | 结论 | 原因 |
|---|---|---|
| Cargo feature 编译期互斥 | **采用** | internal 可真正不包含授权实现；public 默认进入 GitHub 发布；可由编译器拒绝双旗标 |
| 运行时环境变量/配置开关 | 否决 | 改配置即可绕过“编译掉”语义，也无法证明 internal 不含授权网络路径 |
| 按官网可达性自动解锁 | 否决 | 改 hosts/断网即白嫖，明确违反离线契约 |

## 2. 构建通道契约

### 2.1 feature 定义

建议只增加两个互斥 feature，名称保持 `internal` / `public`：

| crate | 默认 | `public` 转发 | `internal` 转发 |
|---|---|---|---|
| `core/Cargo.toml` | `default = ["public"]` | 编译验签、凭证存储、授权客户端 | 不编译上述实现，只保留恒允许的窄接口 |
| `gui/src-tauri/Cargo.toml` | `default = ["public"]` | `marguerite-core/public` | `marguerite-core/internal` |
| `tui/Cargo.toml` | `default = ["public"]` | `marguerite-core/public` | `marguerite-core/internal` |

约束：

1. `all(internal, public)` 必须 `compile_error!`，防止 workspace feature unification 把两条通道合进同一个二进制。
2. public 必须是所有现有构建的默认值。当前发布工作流未传 feature（`.github/workflows/release.yml:91-103`），桌面打包也未传 feature（`scripts/package_app.cmd:143-146`、`scripts/package_full.cmd:281-289`），默认若误判成 internal 会直接污染公开发布物。
3. internal 必须显式使用 `--no-default-features --features internal`；内测和公开构建使用独立 `CARGO_TARGET_DIR`，不得复用 dist、安装目录或更新通道产物。
4. 当前 `core/Cargo.toml:141-154` 没有这两个 feature；`gui/src-tauri/Cargo.toml`、`tui/Cargo.toml:6-8` 也没有通道转发。
5. internal 的“恒允许”只作用于商业 entitlement，**不绕过**审批、沙箱、RBAC、工具白名单、路径/网络安全门。
6. `system.status` 应增加只读 `buildChannel`，由既有 `core/src/gateway/system.rs:50-64` 输出，供设置/诊断核验；不新增页面。

### 2.2 构建验收指纹

- public 默认构建：`system.status.buildChannel == "public"`，授权 RPC 可达，验签代码存在。
- internal 显式构建：`system.status.buildChannel == "internal"`，授权 RPC 不注册或返回 `NOT_APPLICABLE`，授权网络调用计数严格为 0。
- 双 feature 构建：必须编译失败，不允许靠运行时优先级消解。
- GitHub release：继续走默认 public；发布前读取实际二进制的 `buildChannel`，不能只看命令行以为选对。

## 3. public entitlement token 契约

### 3.1 容器与算法

采用服务端当前已经实现的 **JWS Compact Serialization**：`base64url(header).base64url(payload).base64url(signature)`，Base64URL 无 padding（`server/app/licensing.py:21-30,52-55`）。

- Header：`{"alg":"EdDSA","typ":"JWT","kid":"marguerite-2026-11"}`；`alg` 与 `typ` 必须精确匹配（`server/app/licensing.py:52,73-79`）。
- 签名输入：原始 ASCII `header_segment + "." + payload_segment`；客户端不得先重序列化再验签。
- 签名：Ed25519，64 字节；公钥为 Raw 32 字节、Base64URL 无 padding（`server/tests/conftest.py:33-38`）。
- 信任根：public 客户端只内置公钥和 `kid`，**不内置私钥，不从网络动态下载信任根**。当前 Tauri updater 的 minisign 公钥（`gui/src-tauri/tauri.conf.json:73-78`）属于更新信任根，不能复用成 entitlement 信任根。
- 密钥轮换：`kid` 同时存在于 header 和 payload，二者必须一致并命中内置 key set。旧公钥至少保留到其已签凭证的 `exp + 14 天` 全部过去；不得因升级删旧 key 而让符合上述触发条件的离线宽限突然失效。

### 3.2 当前 V1 载荷

以下与服务端当前签发形状对齐（`server/app/licensing.py:33-56`）：

| 字段 | 类型 | 客户端规则 |
|---|---|---|
| `sub` | string | 必填、非空；当前为 `license_users.id`，不是邮箱、不是 `admin_users.id` |
| `tier` | string | 必填；当前服务端枚举为 `personal_noncommercial` / `personal_commercial` / `small_organization` / `enterprise`；仅作展示与审计，**不得本地映射功能** |
| `features` | string[] | 必填；去重后作为唯一服务授权集合；未知项不授权；public 禁止 `*` |
| `issued_at` | integer | Unix 秒；必须满足 `issued_at <= effective_now < exp`，且 `exp > issued_at` |
| `exp` | integer | Unix 秒；当前服务端为 `issued_at + 14 天`（`server/app/licensing.py:12,47-49`） |
| `nonce` | string | 必填、非空；刷新会变化（`server/tests/test_license.py:68-71`），用于审计，不作为本地付费依据 |
| `kid` | string | 必填，与 header 完全相同 |

补充边界：

- `admin_role` **不得进入 entitlement**。服务端管理员角色是独立的 `owner/reviewer/operator`（`server/db/schema.sql:63-70`），授权测试也明确断言载荷不含它（`server/tests/test_license.py:75-86`）。
- 当前 V1 没有 `iss` / `aud` / `nbf`；客户端不得单方面把它们变成必填，否则会拒绝当前服务端全部 token。若服务端后续增加，应在同一契约版本中定义并校验，不能靠客户端猜测。
- 官网档位 ID 是另一套命名：`individual-noncommercial` / `individual-commercial` / `small-org` / `enterprise`（`website/site-config.js:26,37,48,61`）。跨端只允许服务端做显式映射，客户端不得靠字符串猜测。
- 当前 `features_json` 种子值仍是中文展示文案（`server/db/seed.sql:4-7`），**在改成稳定机器 ID 之前，验签可以跑通，但不能据此上线功能门禁**。

### 3.3 建议的首批机器功能 ID

这些 ID 对应当前官网已经声明的服务边界，不给 MIT 本地能力加锁：

| feature ID | 含义 | 无凭证时 |
|---|---|---|
| `market.private.read` | 读取私有市场条目 | 拒绝；公开 `assets` 不受影响 |
| `market.private.download` | 下载私有市场资产 | 拒绝；公开下载不受影响 |
| `support.commercial` | 创建/读取商业支持服务 | 拒绝；GitHub issue 与本地诊断仍可用 |
| `organization.workspace` | 使用组织工作区服务 | 拒绝；本地个人工作区不受影响 |

`core.local`、`models.byok`、`updates.community` 不应作为付费 feature 发放；它们是无 token 也可用的基线能力。

### 3.4 验签步骤（顺序不得换）

1. 限制 token 总长度与段数，必须恰好三段；拒绝空段、非法 Base64URL、非法 UTF-8/JSON、非 object header/payload。
2. 校验 `alg=EdDSA`、`typ=JWT`，读取 `kid`；未知 key 直接失败，绝不回退到“不验签”。
3. 用内置公钥对**原始两段**验签；失败即失败，不能先信 payload 的 tier/features。
4. 校验必填字段、类型、`header.kid == payload.kid`、feature 为非空字符串数组；public 拒绝通配符与本地推导出的功能。
5. 校验 `issued_at <= effective_now < exp` 与 `exp > issued_at`。在线状态不使用宽限期。
6. 只有在全部通过后才生成不可变 entitlement 快照并允许持久化；任何中间失败均不得写入“有效凭证”。
7. 功能判断只读快照 `features.contains(required_feature)`；`tier`、价格、活动、支付状态均不参与判断。

### 3.5 在线、离线、失效状态机

常量：`OFFLINE_GRACE_SECONDS = 14 * 24 * 3600 = 1,209,600`。

`effective_now = max(系统 UTC 秒, persisted_max_seen_unix)`。每次有效在线响应或本地有效评估都推进 `persisted_max_seen_unix`；这样系统时钟回拨不能延长宽限。进程内可再用 monotonic clock，重启后依赖持久化高水位，**不承诺抵御已取得本地管理员权限的篡改**。

宽限还有独立的进程内触发条件：当前实现的外层状态记录是否已经在授权请求中观察到真实传输失败或 HTTP 5xx，并据此决定传给 `evaluate_snapshot()` 的 `online`。未观察到这类失败时按 `online=true` 评估，已有快照也不能进入宽限；只有观察到这类失败后才按 `online=false` 和上述 `effective_now` 判断剩余宽限时间。`evaluate_snapshot()` 本身不负责推断网络是否失败。

| 场景 | 结果 |
|---|---|
| 在线，签名/字段有效且 `issued_at <= effective_now < exp` | `active` |
| 在线，`effective_now >= exp` | `restricted`，刷新；不得在线套用 14 天宽限 |
| 已有验证快照，但未观察到真实传输失败或 5xx，`effective_now >= exp` | `restricted`；即使仍在 `exp + 1,209,600` 内也不得进入 `offline_grace` |
| DNS/TCP/TLS/timeout/HTTP 5xx，**从未有有效凭证或当前无有效快照** | `restricted`，不得解锁 |
| 已有验证快照且 `effective_now < exp` | `active`；不依赖宽限观察标记 |
| 本进程已观察到真实传输失败或 5xx，`exp <= effective_now < exp + 1,209,600` | `offline_grace`，仅使用快照中的 features |
| 本进程已观察到真实传输失败或 5xx，`effective_now >= exp + 1,209,600` | `restricted` |
| token 畸形、签名错误、未知 kid、未来 `issued_at` | `restricted`；隔离/删除坏快照，禁止宽限 |
| 固定服务端返回 401，或 409 `LICENSE_REVOKED` / `LICENSE_TIER_REVOKED` | 立即 `restricted` 并清除本地有效快照；不得当作“断网” |
| 凭证存储解密失败/内容被改动 | 按无有效凭证处理，保持受限 |

这里的网络失败只允许来自固定 `https://mg.gxggm.com` 的真实传输失败或 5xx。任意 HTTP 4xx 不得被包装成离线，尤其不能把 401/403/404/409 当作宽限理由。按整日举例，观察到合格失败后，`exp` 后第 13 天仍在窗口内可放行，第 14 天起拒绝。

观察标记只存在内存，**不写入 entitlement 快照或加密凭证，也不随 `max_seen_unix` 持久化**；成功验签或清除授权会重置它。进程重启后标记为零，即使此前处于宽限，也必须重新发起授权请求并再次观察到真实传输失败或 5xx，才可能重新进入宽限。观察标记与防回拨高水位是两套状态：前者不落盘，后者持久化，二者都不得被用来延长窗口。

### 3.6 两类 token 与落盘

- `/api/license/activate` 同时返回刷新用 `access_token` 与签名 `entitlement_token`（`server/app/license_api.py:121-124,136-201`）。
- `/api/license/entitlement` 只接受激活接口返回的 Bearer access token，并在服务端重查 license 状态后重新签发（`server/app/license_api.py:204-216`）。**entitlement JWS 不能冒充 refresh access token。**
- access token 属于秘密，必须复用现有 Vault/BYOK 加密缝（`core/src/vault/mod.rs:57-61,81-110`、`core/src/model/byok.rs:95-110`）；日志、RPC 状态、诊断包不得包含 access token、entitlement JWS 全文或私钥。
- entitlement 快照只存：`kid/sub/tier/features/issued_at/exp/nonce/last_verified_at/max_seen_unix`；存储采用原子写（`core/src/persistence/mod.rs:107-150`），并复用私有文件权限缝（同文件 `:153-174`）。
- 本地加密不是 DRM，也不能抵御同账户恶意进程；客户端验签是诚实授权与离线体验机制，不是防破解承诺。

## 4. 现有授权/档位/能力开关：真实消费点审计

### 4.1 计数口径与结论

- **商业四档在客户端真实消费点：0 项；零消费点：4 项**（`personal_noncommercial`、`personal_commercial`、`small_organization`、`enterprise`）。它们的消费位于官网渲染、服务端 CRUD/签发与测试，不在 `core/src`、`webui/src`、`gui/src-tauri` 或 `tui` 的功能执行链。
- 另有 **24 项易混淆能力/字段**（不含上述四档，也不含 server-only 的 `admin_role`）：`true = 7`、`partial = 6`、`false = 11`。即真实或部分真实消费 **13 项**，零消费 **11 项**。逐项证据见配套 JSON；下表解释最容易误判的几项。这里的“消费”专指**授权、档位或开关字段是否被生产执行链读取并改变行为**，不表示对应功能本身是否存在。
- `admin_role` 在服务端有真实 RBAC，但不是客户端商业授权消费点（`server/app/auth.py:63-100`）。
- `true/partial` 只表示“现有开关或档位确实改变行为”，**不表示已存在商业授权门**。商业授权门在客户端当前仍为 0。

### 4.2 三类清单摘要

| 类别 | 项目与证据 |
|---|---|
| 真实消费，但不是商业授权 | `memory.auto_capture_enabled` 在写入前真实跳过（`core/src/gateway/chat.rs:1489-1512`）；MCP `enabled` 在连接前过滤（`core/src/orchestration/mod.rs:347-359`）；`plan.require_approval` 在执行前抬审批（`core/src/plan/runner.rs:697-720`）；`bloom.parallel_enabled` 影响对话分派（`core/src/gateway/chat.rs:3555-3584`）；Agent `enabled` 决定人设是否注入（`core/src/agent/store.rs:506-511`）；本地模型 `shipped_gate` 校验许可证元数据（`core/src/gateway/shipped_gate.rs:125-140`）；provider entitlement 决定其私有模型目录是否可用（`pyengine/src/opensquilla/gateway/model_catalog_refresh.py:1398-1413`） |
| 只有部分路径/部分语义消费 | `reasoning_effort` 真正进入请求体（`core/src/model/llm.rs:1351-1371`），subagent 也跨 spawn 继承（`core/src/agent/subagent.rs:523-525,576-583`），但后台 team 新建 spawn 未恢复会话档位（`core/src/gateway/team.rs:756-777`），chain 没有档位承载；8 层记忆在主对话有硬开关（`core/src/gateway/chat.rs:2016-2063`），`RoleContext` 只覆盖 tiered/cross_project/experience/behavior，明确不含 sensory/short_term/long_term/recall（`core/src/agent/role_context.rs:119-130`） |
| 只有 UI/测试/定义，生产零消费 | `AgentRecord.model` 仅落盘/展示（`core/src/agent/store.rs:43,68`、`webui/src/views/AgentsView.vue:145-147`）；`resolve_role_model` 只有定义和测试调用（`core/src/agent/multi_strategy.rs:446-470,749-770`）；`RoleContext.build/scope` 只有模块自测，生产没有调用方（`core/src/agent/role_context.rs:90-99,202-224,391-475`）；四个商业档位只有官网渲染与 server 数据链（`website/pricing.js:181-215`、`server/app/storage.py:19-26`） |

### 4.3 特别纠偏

- **不要重复“档位只作用于主回合”的旧结论，也不要宣称已全部修复。** 当前 LLM 请求与 subagent 已有真实消费；后台 team、chain 与角色级 `RoleContext` 生产接线仍有缺口。
- **不要把“8 层记忆有 RPC 和开关”写成“8 层质量已重做”。** 当前能证明的是部分检索/注入被开关裁剪；召回相关性、排序、跨项目污染与输出质量不是这次静态审计能够证明的。
- **provider entitlement ≠ Marguerite entitlement。** 前者明确区分公开模型目录与 credential 可用目录（`pyengine/src/opensquilla/provider/tokenrhythm_catalog.py:3-8`），不能复用为商业许可，也不能把它的 `tokenrhythm.studio` 域改成 `mg.gxggm.com`。
- **`shipped_gate.license` ≠ 商业授权。** 它是模型许可证/部署就绪元数据检查（`core/src/gateway/shipped_gate.rs:125-140`）。

## 5. 能力档位映射表（功能 × 现有真实门 × 缺口）

`gate_exists` 采用与配套 JSON 相同的口径。它回答“**现有授权/开关字段有没有真实消费点，或现有门是否可复用**”，不回答“功能本身是否存在”；例如本地 chat 明明存在，但其商业授权门为 `false`。

- `true`：已有真实生产消费点；
- `partial`：只有部分执行路径、部分语义，或现有门只是安全/可用性门；
- `false`：只有 UI/测试/定义，或完全没有生产消费点。

| 功能 | gate_exists | 当前真实门/位置 | 商业授权缺口 |
|---|---|---|---|
| 本地 chat / BYOK / 本地模型 | false（商业门） | `chat.send` 直接执行（`core/src/gateway/methods.rs:918-927`）；模型档案可直接切换（同文件 `:2213-2240`） | **不应增加付费锁**；MIT 基线必须保持可用 |
| 推理 `off/normal/deep/max` | partial | 请求体消费 `core/src/model/llm.rs:1232-1248,1351-1371`；subagent 继承 `core/src/agent/subagent.rs:523-525,699-701` | 后台 team/chain/RoleContext 缺口是功能债，不应转成付费门 |
| 8 层记忆 | partial | 主对话楼层裁剪 `core/src/gateway/chat.rs:2016-2063`；RPC 写入 `core/src/memory/layers.rs:234-289` | 跨执行体覆盖与质量未证，不得拿楼层数当授权 features |
| subagent | partial | 真实 spawn 与 effort 继承 `core/src/agent/subagent.rs:528-585` | 角色记忆未接；无商业门，保持本地基线 |
| team / expert / swarm | partial | 同步与后台 RPC 均可直达（`core/src/gateway/methods.rs:1154-1175`） | 后台 spawn 档位继承缺口；无商业门 |
| chain | false（角色档位） | 执行器字段与经验提示见 `core/src/chain/executor.rs:153-175,280-283` | 无 per-role effort/model；无商业门 |
| MCP | true（配置门） | `mcp.servers.setEnabled` 写配置（`core/src/gateway/mcp.rs:232-259`），运行加载跳过 disabled（`core/src/orchestration/mod.rs:347-359`） | 是可用性开关，不是付费授权；未来付费 MCP 也须执行点复核 |
| 计划审批 | true（安全门） | `core/src/plan/runner.rs:697-720` | internal 也不得绕过；与 entitlement 无关 |
| 浏览器/桌面/设备自动化 | partial（安全门） | 工具经 `ToolCycle`（`core/src/agent/tool_cycle.rs:690-728`），设备 L2/L3 审批（`core/src/gateway/methods.rs:906-914`） | 有安全门不等于商业门；不应按四档锁本地自动化 |
| 本地模型 shipped gate | true（元数据门） | `core/src/gateway/shipped_gate.rs:125-140,197-208` | 只检查模型发布元数据，不是用户 entitlement |
| 公开插件市场 | false（私有门） | 公共搜索/安装入口 `core/src/gateway/methods.rs:941-956`；源由用户配置（`core/src/gateway/market_remote.rs:84-95`） | 公开源保持开放；私有源必须由服务端逐请求校验，不得只藏前端按钮 |
| 私有市场 | false | 当前 server 只筛选 `status='approved'`（`server/app/main.py:200-229`），没有 visibility/entitlement 条件 | 新增 `market.private.*` 与服务端强制校验；这是首要可授权服务 |
| 商业支持 | false | 当前只有 GitHub issue/本地诊断入口 | 新增 `support.commercial` 服务契约；不得把打开 GitHub issue 当付费功能 |
| 组织工作区/成员边界 | false | schema 只有 tier 的 `min_members/max_members`，没有组织/成员关系 | 需要组织、成员与实际成员数的服务端事实；客户端不得自行计数推断 |
| 更新/社区下载 | false | `core/src/gateway/update.rs:331-343,591-614` | 保持无 token 可用，不得变成授权服务 |
| Python 直连 `/api/chat` | false（商业门） | `pyengine/src/opensquilla/gateway/app.py:222-245,780-821` | 若未来新增受限侧车方法，只在 Rust `methods::dispatch` 加门会被直连绕过；须双引擎同策或服务端校验 |

## 6. `server/db/schema.sql` 支撑度

### 6.1 已具备

- 四档目录及 `scope/features_json/min_members/max_members`：`server/db/schema.sql:17-30`。
- 用户与 license 一对一、`tier_id/status/activated_at/revoked_at`：同文件 `:176-195`。
- 邀请码到档位的显式 grant：同文件 `:169-174`；激活时读取（`server/app/license_api.py:141-162`）。
- access token 只存 SHA-256 id、支持吊销：同文件 `:197-205` 与 `server/app/license_api.py:127-133,209-215`。
- tier 级吊销：同文件 `:163-167`；签发前同时检查 user license 与 tier revocation（`server/app/license_api.py:98-120`）。
- 管理员表与授权用户表完全分开：同文件 `:63-82,176-182`。

**结论：当前 schema 足以签发基础 `sub/tier/features/issued_at/exp/nonce/kid`，纯验签不要求先改库。**

### 6.2 缺口（按是否真的阻塞分层）

| 缺口 | 阻塞什么 | 最小补法 |
|---|---|---|
| `features_json` 是展示文案，没有稳定 feature key 集合 | **阻塞客户端真实功能门禁**，不阻塞验签 | 增加 `license_tiers.feature_keys_json`（保留 `features_json` 作展示），签发时改读机器键；或新增受校验的 feature registry 表 |
| 没有 `licenses.expires_at` / `valid_from` | 只能表示“当前 active + 每次签 14 天”，不能表示合同/授权实际有效期 | 需要有限期授权时给 `licenses` 增加两列并在 `issue_response` 检查；不要把 token 的 14 天误当合同期限 |
| 没有 organization / membership / 实际成员数 | 无法服务端证明 ≤20 / >20，客户端更不能可靠判断 | 需要组织档 enforcement 时新增 organizations、memberships 与成员计数来源；否则只把 min/max 当展示，不做强制 |
| `activation_tokens` 没有 `expires_at` | refresh bearer 可长期有效直至吊销，和 14 天 JWS 生命周期不一致 | 增加到期时间与索引；离线宽限不依赖 refresh token 可用 |
| `assets` 没有 `visibility` / required feature | 私有市场无法与公开 approved 资产区分 | 增加 `visibility`（默认 public）及必要授权映射；私有读取/下载均在服务端拒绝无凭证请求 |
| key 只在环境配置，缺少轮换元数据 | 多 key 灰度、撤销、审计无法持久追踪 | 私钥仍留服务端秘密配置；数据库/审计只记录 kid、启用/停用时间与公钥摘要，**绝不入库私钥** |

## 7. 域名单一来源与全部现行硬编码位置

### 7.1 单一来源决策

- 对端统一为 **`https://mg.gxggm.com`**。本次回读时，服务端线已把 `server/app/config.py:34` 默认值改为它，并增加 `LICENSE_PRIVATE_KEY` / `LICENSE_PUBLIC_KEY` / `LICENSE_KEY_ID`（同文件 `:35-37`）。
- `website/site-config.js:1` 明确是 **GENERATED / do not edit**，且由 `scripts/check-pricing-config.py:18-29,180-202` 从两份 JSON 生成；**不能直接把它当手改真源**，否则下一次生成即被覆盖。
- 新增唯一手写真源 `website/service-endpoints.json`：`siteOrigin/apiOrigin/entitlementActivatePath/entitlementRefreshPath/issuer`，以及需要统一的产品支持/发布端点。生成器把同一对象写入 `website/site-config.js`；Rust/C#/Python 只读取构建时生成物或由核心下发，不再各写域名。
- 统一范围是 **Marguerite 官方站、授权、支持、发布与遗留 OpenSquilla 品牌端点**。第三方模型/搜索/消息 provider、XML 命名空间、loopback、测试 `.invalid` 不属于官网迁移，不得批量替换。
- 审计期间服务端线删除了旧 `deploy/baota/app/` 副本；当前打包直接从 `server/app`、`server/db`、`server/config`、`server/scripts` 取源（`deploy/baota/build_package.py:27-33`），因此本文不再把已消失的 `deploy/baota/app/config.py` 算作现行硬编码位置。当前切换文档仍明确 GitHub Pages 是在线官网、目标域名尚未完成解析（`deploy/baota/CUTOVER.md:3-5`），不能把 `mg.gxggm.com` 写成已经上线。

### 7.2 运行时与构建配置：需要收敛的全部位置

| 文件：行号 | 当前硬编码与用途 |
|---|---|
| `server/app/config.py:34` | 已为 `https://mg.gxggm.com`；站点基地址（服务端线占用） |
| `deploy/baota/.env.example:8,14-16` | `SITE_BASE_URL` 与签名 key 均为空，运行时回落到 `server/app/config.py`；部署时只在这一处覆盖，不写第二份域名 |
| `deploy/baota/nginx-site.conf.example:3` | `server_name __MARGUERITE_SERVER_NAME__`；由 `deploy/baota/scripts/render_nginx.py` 从同一 `SITE_BASE_URL` 渲染 |
| `core/src/gateway/update.rs:31` | 默认内容仓库 `KLJyouth1/Marguerite` |
| `core/src/gateway/update.rs:40-41` | `https://api.github.com`、`https://raw.githubusercontent.com` |
| `gui/src-tauri/tauri.conf.json:76` | `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/latest.json` |
| `gui/src-tauri/src/lib.rs:4024,4037` | `https://github.com/KLJyouth1/Marguerite/issues` |
| `webui/src/components/UpdateDialog.vue:94` | GitHub issue 支持地址 |
| `webui/src/components/UpdateBanner.vue:24` | `https://github.com/KLJyouth1/Marguerite-Releases/releases/latest` |
| `webui/src/components/SupportDiagnosticsMenu.vue:117` | GitHub issue 支持地址 |
| `installer/Marguerite.Downloader/DownloaderOptions.cs:13-20` | Downloader、Setup、LatestReleaseApi 三个 GitHub 地址 |
| `pyengine/src/opensquilla/observability/update_check.py:51-60` | OpenSquilla OSS stable/preview channel、GitHub release tag/index |
| `pyengine/src/opensquilla/observability/install_telemetry.py:42` | `https://telemetry.opensquilla.ai/v1/install` |
| `pyengine/src/opensquilla/observability/usage_telemetry.py:28` | `https://telemetry.opensquilla.ai/v1/usage` |
| `pyengine/src/opensquilla/provider/app_attribution.py:7-8` | `https://opensquilla.ai` 与 `OpenSquilla` 品牌 attribution |
| `pyengine/src/opensquilla/onboarding/flow.py:2048-2061` | `github.com/opensquilla/opensquilla` wheel/latest release |
| `website/index.html:16,17,22,23,24,25,26` | `kljyouth1.github.io/Marguerite` 的 OG/canonical/hreflang |
| `website/index.html:162,231,257,330` | Marguerite-Releases 下载、发布页与 `api.github.com` latest |
| `website/index.en.html:15,16,20,21,24,25,26` | 同上英文页的 OG/canonical/hreflang |
| `website/index.en.html:74,227,231,248` | 英文页 Marguerite-Releases 下载与发布页 |
| `website/download.html:31,42,44` | 下载器 URL、可见 `github.com/KLJyouth1/Marguerite-Releases`、latest 页 |
| `website/changelog.html:41,47` | 下载器与发布仓地址 |
| `website/omnipilot.html:71,77,83,91,93` | 配套 `KLJyouth-office-Modle` 模型资产/校验和/发布仓地址；不是 entitlement，但属于产品自有发布端点 |

### 7.3 现行文档与测试引用（实现变更时同步，不当运行时配置）

| 文件：行号 | 内容 |
|---|---|
| `deploy/baota/CUTOVER.md:3-5,11` | 当前 GitHub Pages 官网与目标域名切换事实；`SITE_BASE_URL` 是唯一部署覆盖入口 |
| `README.md:17,108,256,601,602,603,606` | CI、GitHub Pages story、clone、源码/发布/模型仓与下载链接 |
| `README.zh-Hans.md:16,97,232,523,524,525,528` | 同上中文链接 |
| `docs/README.md:11` | GitHub Pages story 链接 |
| `core/src/gateway/update.rs:882,886` | 测试中的 `KLJyouth1/Marguerite` |
| `webui/src/components/UpdateDialog.test.ts:155` | issue URL 断言 |
| `webui/src/components/UpdateBanner.test.ts:336` | releases fallback 断言 |
| `webui/src/components/settings/UpdateSourcePanel.test.ts:15,78,83` | 默认 repo 与展示断言 |
| `server/tests/conftest.py:42` | 测试用 `SITE_BASE_URL=https://example.invalid`，应保留隔离值，不改生产域 |
| `installer/Marguerite.Downloader/SelfTest.cs:45-52` | 测试用 `example.com`，不纳入生产域迁移 |

历史转写 `docs/执行稳定后任务.md`、`docs/执行稳定后任务1.md` 也含同一批 GitHub/Pages URL（如 `:7107-7109,7726,7895`），它们是历史证据，不应批量改写成好像当时已使用新域；本清单不将历史记录伪装成现行配置。

### 7.4 不应纳入 `mg.gxggm.com` 替换的硬编码

- 第三方模型与搜索服务：如 `pyengine/src/opensquilla/provider/tokenrhythm_catalog.py:39-41`、`pyengine/src/opensquilla/engine/pricing.py:22,40`、`pyengine/src/opensquilla/search/providers/*.py` 的 Tavily/Exa/Brave 等端点。
- 第三方消息/文档服务：如 `pyengine/src/opensquilla/channels/feishu.py:74-75`、`pyengine/src/opensquilla/channels/telegram.py:100`、`pyengine/src/opensquilla/channels/slack.py:53`、`pyengine/src/opensquilla/channels/discord.py:104`。
- loopback 与本地运行时：如 `webui/vite.config.ts:46-54`、`pyengine/src/opensquilla/cli/main.py:1164`、Ollama 默认地址。
- XML/SVG 命名空间、`schema.tauri.app`、测试 `example.com/example.invalid`、lockfile registry URL。

这些地址可以有各自的 provider 配置真源，但**不能被“全仓只留一个官网域名”误改成 Marguerite 服务端**。

## 8. 只允许改 3 个文件时，public 验签的最小路径

### 8.1 三个手改源文件

1. **`core/Cargo.toml`**：增加互斥 `public/internal` feature，并把 `ring` 设为 public-only optional dependency；`base64`、`serde_json` 已存在（`core/Cargo.toml:8-10,60-64`）。
2. **`core/src/licensing.rs`（新增）**：实现通道常量、JWS 解析、内置公钥、`ring::signature::UnparsedPublicKey` 验签、载荷校验与测试；internal 分支不编译这些 public 符号。
3. **`core/src/lib.rs`**：只加 `pub mod licensing;`，让独立测试与后续 RPC 能调用。

选型依据：`Cargo.lock:4813-4824` 已有 `ring 0.17.14`，而锁文件没有 `ed25519-dalek/jsonwebtoken`；复用 ring 比新增一套 JWT 依赖小。

**严格口径 caveat：`Cargo.lock` 的 `marguerite-core.dependencies` 当前不含 ring（`Cargo.lock:3226-3281`），首次 Cargo 解析还必须自动更新 lockfile。** 因而：

- “3 个手改源文件 + 自动生成/更新 `Cargo.lock`”是最小可复现方案；
- 若“总共只允许改 3 个路径且包含 lockfile”，则没有干净、可发布的 3 文件方案；不能靠漏更新 lockfile 或手写密码学冒充完成。

这三文件只证明**本地 public 验签与编译通道**，不含激活/刷新 HTTP、凭证落盘、RPC、GUI/TUI feature 转发、真实门禁或服务端联调；不得把它宣称成上线完成。

## 9. 完整改动清单与依赖顺序

| 顺序 | 文件 | 性质 | 内容 | 冲突风险 |
|---|---|---|---|---|
| 1 | `website/service-endpoints.json` | 新增 | 唯一手写的官方域与服务端点真源 | 低；先与服务端线确认字段 |
| 1 | `scripts/check-pricing-config.py` | 最小改动 | 将 service 对象合入生成器并增加域漂移检查 | **高：当前未跟踪，且属既有 pricing 生成线** |
| 1 | `website/site-config.js` | 生成物 | 只由生成器更新，禁止手改 | **高：当前未跟踪、文件头明确 do not edit** |
| 1 | §7.2 所列 endpoint 消费者 | 最小改动 | 改读统一配置/核心下发；保留第三方 provider 地址 | 中；`website/index.html` 与多个 Web 更新组件已有改动 |
| 2 | `core/Cargo.toml` | 最小改动 | public/internal feature、public-only ring | **高：当前 M** |
| 2 | `core/src/licensing.rs` | 新增 | 验签、状态机、密钥与凭证快照窄实现 | 低；避免拆出过多新抽象 |
| 2 | `core/src/lib.rs` | 最小改动 | 模块登记 | **高：当前 MM，多条线写入** |
| 2 | `Cargo.lock` | 自动更新 | core 增加 ring 直接依赖 | **高：当前 M；不得手改依赖树** |
| 3 | `core/src/gateway/methods.rs` | 最小改动 | 注册 activate/refresh/status/logout；公共方法表同步；只在真实服务调用点校验 feature | **高：当前 MM；协议 N 同步必须同包** |
| 3 | `core/src/gateway/protocol.rs` | 最小改动 | RPC 方法/错误契约同步 | **高：当前 MM** |
| 3 | `core/src/gateway/system.rs` | 最小改动 | `buildChannel` 与脱敏授权状态 | **高：当前 MM** |
| 3 | `core/src/model/byok.rs`、`core/src/vault/mod.rs` | 复用，原则上不改 | access token 加密与读取 | 若必须改则先停并复核，不为授权另发明文存储 |
| 4 | `gui/src-tauri/Cargo.toml` | 最小改动 | 默认 public、转发 internal/public | **高：当前 M** |
| 4 | `tui/Cargo.toml` | 最小改动 | 同上 | **高：当前 M** |
| 4 | `scripts/package_app.cmd`、`scripts/package_full.cmd` | 最小改动 | 显式通道参数、独立 target/dist、产物指纹断言 | **高：均 MM** |
| 4 | `.github/workflows/release.yml` | 最小改动 | GitHub 始终 public；禁止 internal 进入发布物 | 当前未见状态改动，仍须与发布线对齐 |
| 4 | `scripts/verify.sh` + 新增 `scripts/check-license-channel.py` | 最小改动 + 新增 | feature 互斥、域漂移、token 向量、离线矩阵、公开构建通道 | **高：verify.sh 当前 MM；新 checker 必须接入门禁覆盖** |
| 5 | `server/db/schema.sql`、`server/app/license_api.py` | 服务端线依赖 | 稳定 feature keys；按需补有效期、组织成员、私有资产 visibility | **高：server 全线未跟踪且正在写，本客户端线不得插手** |
| 6 | 新私有服务 API 与其真实执行点 | 新增/最小改动 | 服务端强制 `market.private.*` / `support.commercial`；客户端只展示结果 | 不得只改前端隐藏按钮；公开资产与本地能力保持不变 |
| 另行排期 | `role_context.rs`、`team.rs`、`chain/executor.rs`、`multi_strategy.rs` | 既有功能债 | 角色档位/记忆生产接线与质量验证 | **不属于验签最短路径，禁止借授权线顺手重构** |

## 10. 哪些功能“即使上线也挡不住”

若“上线”仅指编译 public、完成验签或在 UI 加隐藏逻辑，以下仍然可以直接调用，**因为当前没有也不应有本地商业门**：

- `chat.send` / `chat.retry`：`core/src/gateway/methods.rs:918-927`。
- `team.run` / `team.run.background` / `orchestrate.run`：同文件 `:1154-1175`。
- `models.profiles.*` / `models.local.*`：同文件 `:2213-2240`。
- `memory.layers.switches.set`：`core/src/memory/layers.rs:234-289` 与 `core/src/gateway/methods.rs:2993-2996`。
- `browser.*` / `desktop.*`：`core/src/gateway/methods.rs:1017-1019,1049-1059`；安全审批仍生效，但不是付费限制。
- 公共 `market.remote.search` / `market.install*`：同文件 `:941-956`。
- Python 侧车 `/api/chat` 与 WS：`pyengine/src/opensquilla/gateway/app.py:222-245,780-821`。只在 Rust RPC 总线加门无法覆盖直连路径。
- 前端 `supportsMethod()` 只依据握手方法表和本地 unavailable 集合（`webui/src/stores/rpc.ts:254-260`）；**只藏按钮或标记 unavailable，直接 RPC 仍能调用，不能算后端门禁。**

私有资产若只在客户端挡也挡不住：当前 server 的列表/详情/下载只要求 `approved`（`server/app/main.py:200-229`），所以必须在 server 对私有读取和下载逐请求校验，而不是信任“public 客户端已验签”。

## 11. 实施时必须得到的验证证据（本轮未执行）

1. **跨语言向量**：服务端 `sign_entitlement` 生成的真实 JWS 被 Rust ring 验证通过；修改 `tier/features/exp` 任一字节、伪造签名、未知 kid、`alg=none` 全部失败。
2. **通道反例**：默认是 public；internal 授权网络计数为 0；`internal+public` 编译失败；两个构建的 `buildChannel` 与产物哈希均不同。
3. **离线时间矩阵**：无缓存离线拒绝；`exp-1` 可用；有快照但未观察网络失败时，`exp` 后即使仍在 14 天内也拒绝；观察到真实传输失败或 5xx 后，`exp` 才进入宽限，第 13 天放行、第 14 天拒绝；观察标记不落盘，重启后必须重新观察；时钟回拨不延长。
4. **权威失效**：401、`LICENSE_REVOKED`、`LICENSE_TIER_REVOKED` 立即受限并清快照；5xx/超时才允许已有凭证宽限。
5. **真实门禁**：私有读取/下载在“无 token / 有效 token / 已过期但未观察网络失败 / 已观察合格网络失败且仍在宽限 / 超宽限或 revoke”五种状态下分别得到预期结果；直接 RPC、直接 server HTTP 与侧车路径都不能绕开。
6. **MIT 反例**：无 token 的 public 仍能本地 chat、BYOK、团队、记忆、工具、公开更新；internal 不绕过审批/沙箱。
7. **域漂移**：生成器重跑后 `site-config.js` 无 diff；§7.2 不再出现独立官方域字面量；第三方 provider 地址保持不变。
8. **秘密卫生**：日志、诊断、RPC、`git diff` 不含私钥、access token、完整 entitlement JWS；只出现 kid、过期时间与脱敏状态。

## 12. 明确不做的事

- **客户端不内置付费锁、不读取价格推断权限、不给 MIT 本地内核/智能体能力加付费门。**
- **不新增页面**；激活、状态与诊断只复用对话和现有设置面。
- **不改内核许可证**，不把四档展示文案解释成对源码使用权的额外限制。
- 不做“断网即解锁”、不做未观察网络失败就进入的 14 天宽限、不做在线时也适用的 14 天宽限、不做无凭证默认全功能。
- 不把 updater 公钥当 entitlement 公钥，不下发私钥，不信任远程动态公钥，不自制密码学。
- 不把 provider entitlement、模型 SPDX license、推理/渲染/预算档位、管理员角色混成商业授权。
- 不用前端隐藏按钮冒充后端校验，不只改 Rust 总线而漏掉 Python/服务端直连。
- 不借本轮顺带重做记忆质量、角色模型路由或其他执行链；那些是独立功能债。

## 13. 服务端 `feature_keys` 与资产 `visibility` 落地（2026-11-04）

本节与 §3.3 的机器功能 ID 对齐：**不新增键、不使用 `*`、不把中文展示文案写进签名授权集合**。`license_tiers.features_json` 继续用于人读展示，`license_tiers.feature_keys_json` 是签发时写入 entitlement `features` 的唯一机器键来源。

### 13.1 四档到 `feature_keys` 的映射

| 服务端档位 | entitlement `features` |
|---|---|
| `personal_noncommercial` | 空数组；公开资产与 MIT 本地能力不受影响 |
| `personal_commercial` | `market.private.read`、`market.private.download`、`support.commercial` |
| `small_organization` | `market.private.read`、`market.private.download`、`support.commercial`、`organization.workspace` |
| `enterprise` | `market.private.read`、`market.private.download`、`support.commercial`、`organization.workspace` |

`support.commercial` 当前只完成键登记与签发，未新增商业支持 API，不能据此宣称支持工单服务已上线。四档与管理员 `owner/reviewer/operator` 无关，`admin_role` 不进入凭证。

### 13.2 资产可见性与逐请求规则

| `visibility` | 列表/详情所需键 | 下载所需键 | 无凭证行为 |
|---|---|---|---|
| `public`（默认） | 无 | 无 | 可列表、详情与下载 |
| `private` | `market.private.read` | `market.private.download` | 列表不含该项；详情/下载拒绝 |
| `organization` | `organization.workspace` + `market.private.read` | `organization.workspace` + `market.private.download` | 列表不含该项；详情/下载拒绝 |

- **默认私有资产：没有。** 既有资产迁移后与新上传资产都默认 `public`；只有管理员通过 `PUT /api/admin/assets/{id}/visibility` 显式设置为 `private` 或 `organization` 才受限。
- 列表、详情、下载三个入口分别判定；隐藏列表项不代替详情和下载校验。
- 私有请求使用 entitlement JWS；服务端验签、检查在线 `exp` 并回查 license/tier 吊销状态。过期和吊销均在线拒绝，不套用离线宽限。
- 与 §3.3 没有功能 ID 冲突；`organization` 的组合键要求是对 §3.3 两个服务键的显式叠加，不改变任何本地能力。`chat.send`、团队、模型、记忆、浏览器、桌面与 pyengine 直连均未增加付费门。
