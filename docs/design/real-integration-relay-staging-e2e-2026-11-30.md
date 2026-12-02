# 模型转发 staging 端到端计划（relay-staging-e2e.md）

- 日期：2026-11-30
- 基准：`muse-bridge` 头 `e6b8157d` + `delegated/model-forwarding/` staged 实现（`server/app/relay.py` 708 行、`server/app/main.py.patch` 3 行接线、`server/tests/test_relay.py` 15 个 + `test_relay_obfuscation.py` 21 个，pytest 36/36 全部 mock 上游、零真实请求） <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
- 状态：**待办 —— 需 staging 上游地址与密钥，未提供则本项为待办，不得跑、不得谎称跑过。**
- 依据：`delegated/model-forwarding/DECISION.md`（§1–§6 裁决与实现、§9 验证、§10/§12.6 遗留风险）、`delegated/DECISIONS.md` §3
- 诚实红线：本文档只出现占位符（`<UPSTREAM_BASE_URL>`、`<RELAY_API_KEY>`、`<ALLOWED_MODEL>` 等），绝无真实密钥、token 或账号。**法务复核前不得对真实用户开放**（转发本身与 L2/L3 均未经过法务复核）。

## 0. 本项测的是什么（与不测什么）

- 测：staging 上真实上游的一次非流式聊天补全端到端 —— 客户端 → 同源 FastAPI staging（`relay.py`）→ 真实上游 → 原路返回；以及三件事的真实表现：默认关闭门禁、非法配置回退 L1、状态接口如实披露、审计只记元数据。
- 不测：流式（`stream: true` 直接 400，本批不支持）、重试/熔断/并发限流（本批未做）、计量账本实时限流（`record_usage_hook` 只记元数据，`recorded: false`，未接线）、原文 L3（客户端改设备指纹，未实现）、完整 JA3/JA4 随机化（标准库 ssl 做不到，只是档案级 ClientHello 变化）。
- 关键事实：relay 只在 mock 上游（`https://upstream.invalid`）下通过 36 个测试；TLS 档案是否真能改变上游看到的 ClientHello、出口代理是否真实生效、HTTP/2 切换是否可用，**在 mock 下只到方案级**（`TEST_TRANSPORT` 会顶替传输层），必须 staging 实测，不得声称已实测。

## 1. Staging 部署前置（按顺序做，不要跳过）

| # | 前置 | 核查方法 | 未满足时 |
|---|---|---|---|
| P1 | staged relay 文件已合入 staging 分支 | `server/app/relay.py` 与 `server/tests/test_relay*.py` 在位；`main.py.patch` 的 3 行接线已应用（`git apply --check` 通过，应用后 `ast.parse` 语法通过，接线行落在 `multitenant_enabled` 分支内） | 停。先合补丁 |
| P2 | 回归测试通过 | 完整检出上跑 `pytest server/tests/test_relay.py server/tests/test_relay_obfuscation.py`（36/36）与第 12 批 `pytest server/tests/test_account_usage.py`（本批未改 `account_api.py`，但接线动了 `main.py`，回归须跑过） | 停。先修回归 |
| P3 | staging 服务器可达 | `GET /api/health` 返回 200（`server/app/main.py:314` 既有接口）；确认 staging 与生产数据隔离（staging 不碰生产 `mt_quota_balances` 账本） | 停。先修部署 |
| P4 | 上游地址与密钥已提供（Noah） | 见 §2 配置表；缺一项即停 | **停。本项为待办，不得跑** |
| P5 | 试点模型与预算已批（Noah） | `MARGUERITE_RELAY_ALLOWED_MODELS` 填入已批模型；`MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT` 填入已批正整数；告警阈值数字一并定 | 停。预算未批时转发一律 503 `RELAY_BUDGET_NOT_APPROVED`，这是预期行为 |
| P6 | 协议文本待确认（Noah） | 转发经过服务端、不存提示词与输出全文、审计只记元数据留存 90 天 —— 写入隐私政策的文本须 Noah 确认 | 确认前不得对真实用户开放；staging 测试只用测试账号与测试提示词 |

> 部署方式（按仓库既有部署包写成）：后端 CPython 3.12，`uvicorn app.main:app`，`127.0.0.1:18800`，仅 SQLite（staging 沿用；生产是否切 MySQL 是另一路的工作，不在本项范围）。staging 部署细节（systemd / Nginx / Let's Encrypt）见 `~/workspace/marguerite-server-deploy/` 的部署包，本文档不重复。

## 2. 配置项（环境变量表，只写变量名与占位值）

> 密钥只来自环境变量（经 `config.load_env_file` 的 `.env` 亦可），绝不进仓库、前端、URL、日志、文档、响应。轮换流程待定 —— 在流程定下来之前，轮换操作只由 Noah 本人执行。

| 变量 | 值（占位符） | 说明 |
|---|---|---|
| `MARGUERITE_RELAY_ENABLED` | `true` | 非 `"true"` 即 503 `RELAY_DISABLED`；默认关闭 |
| `MARGUERITE_RELAY_UPSTREAM_BASE_URL` | `<UPSTREAM_BASE_URL>` | 上游根地址；默认要求 https；本地联调可用 `MARGUERITE_RELAY_ALLOW_HTTP_UPSTREAM=true` 放行 http，**生产不得开** |
| `MARGUERITE_RELAY_API_KEY` | `<RELAY_API_KEY>` | 服务端持有的上游密钥；状态接口只报 `key_configured: true/false`，永不返回密钥本身或上游 URL 全文 |
| `MARGUERITE_RELAY_ALLOWED_MODELS` | `<ALLOWED_MODEL>`（逗号分隔） | 试点模型白名单；默认空 = 一个模型也不放行 |
| `MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT` | `<TOKEN_LIMIT>`（正整数） | 默认 0 = 预算未批，转发一律 503；本值现阶段只是“预算已批”门禁，**不是**实时累计限流 | <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
| `MARGUERITE_RELAY_TIMEOUT_SECONDS` | `30`（默认） | 上游超时 |
| `MARGUERITE_RELAY_MAX_BODY_BYTES` | `1000000`（默认） | 请求体上限 |
| `MARGUERITE_RELAY_OBFUSCATION_ENABLED` | `false`（默认关闭；L2/L3 测试时才显式开） | 混淆总开关 |
| `MARGUERITE_RELAY_OBFUSCATION_LEVEL` | `L2`（默认；仅开启时有效） | 只支持 `L2` / `L3`，非法值回退 L1（见 §4 用例 E5） |
| `MARGUERITE_RELAY_TLS_PROFILES` | `standard`（默认；逗号分隔取 `standard`/`modern`/`compat`） | TLS 档案轮换 |
| `MARGUERITE_RELAY_TLS_ROTATION` | `fixed`（默认；`fixed` / `round-robin` / `random`） | 轮换策略 |
| `MARGUERITE_RELAY_HTTP2` | `false`（默认） | `true` 要求装有 `h2` 包，否则回退 L1 |
| `MARGUERITE_RELAY_EGRESS_PROXIES` | （空 = 直连；逗号分隔的代理 URL） | 代理本身不提供，须运维另行配置；代理 URL 只存配置，绝不进日志、不进响应 |
| `MARGUERITE_RELAY_JITTER_MAX_MS` | `0`（默认；上限 5000） | 发送前抖动上限 |
| `MARGUERITE_RELAY_HEADER_ORDER_ROTATION` | `false`（默认） | `true` 则轮换 4 个固定头的顺序（仍是那 4 个头，值不变） |
| `MARGUERITE_RELAY_OBFUSCATION_SEED` | （可选整数种子，测试定序用） | 仅测试用 |
| `MARGUERITE_RELAY_SCRUB_DEVICE_FIELDS` | 默认 `device_id,device_fingerprint,fingerprint,hardware_id,mac_address` | L3 专用：转发前删请求体顶层设备标识字段，只删键、不读值、不记值；只动顶层，`messages` 等嵌套内容不动 |

配置核查命令（staging 上，登录后）：

```powershell
curl.exe -s "https://<STAGING_HOST>/api/v1/relay/status" -H "Authorization: Bearer <STAGING_SESSION_TOKEN>"
```

- 预期（开启且配齐时）：`{"enabled":true,"configured":true,"upstream_configured":true,"key_configured":true,"budget_approved":true,"monthly_token_limit":<TOKEN_LIMIT>,"allowed_models":["<ALLOWED_MODEL>"],"audit_retention_days":90,"obfuscation_enabled":false,"obfuscation_level":"L1","obfuscation_requested_level":null,"obfuscation_config_error":null,"tls_profiles":[],"egress_proxies_configured":0}`。
- 预期（默认关闭时）：`enabled: false`，`obfuscation_level: "L1"`；响应里**不出现密钥与上游 URL 全文**。
- 失败排查：`configured: false` → 检查 `MARGUERITE_RELAY_UPSTREAM_BASE_URL` 是否 https；`budget_approved: false` → `MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT` 仍为 0，找 Noah 批预算；401 → 未登录（`current_identity`），先登录 staging 测试账号。

## 3. 测试用例（按顺序跑）

> 测试账号：staging 测试账号（非真实用户）；测试提示词：无隐私内容的固定短句（如 `"Say hello in one sentence."`），不得用真实用户对话内容。每次用例记录：请求时间、模型、HTTP 状态、响应体摘要（不含全文）、审计日志行。

### E1. 默认关闭门禁（不花钱，先跑）

- 前置：`MARGUERITE_RELAY_ENABLED` 不为 `true`（或未设）。
- 命令：

```powershell
curl.exe -s -X POST "https://<STAGING_HOST>/api/v1/relay/chat/completions" `
  -H "Content-Type: application/json" `
  -H "Authorization: Bearer <STAGING_SESSION_TOKEN>" `
  -d '{"model":"<ALLOWED_MODEL>","messages":[{"role":"user","content":"Say hello in one sentence."}]}'
```

- 预期：HTTP 503，`{"ok":false,"code":"RELAY_DISABLED","error":"模型转发未开启"}`；上游收到 0 次请求（上游侧无日志、无计费）。
- 失败排查：返回 200 → 开关未生效，检查环境变量是否被 `.env` 覆盖（`load_env_file` 已在环境变量中的键不覆盖）；返回 401 → 先登录（cookie 会话须 `X-CSRF-Token`，Bearer 会话不受 CSRF 约束，见 `multitenant/api.py:219`）。

### E2. 非流式聊天补全端到端（核心用例，真实上游、真实密钥）

- 前置：§2 全部配齐（`ENABLED=true`、上游 https、密钥已配、白名单含 `<ALLOWED_MODEL>`、预算已批）。
- 命令：同 E1（请求体相同；`stream` 字段缺省或显式 `false`）。
- 预期：
  1. HTTP 200，上游响应原样透传（状态码 + 响应体一致，含 `choices[0].message.content` 与 `usage` 字段 —— 若上游 `usage` 缺失，记 `usage_not_reported`，不估算、不补 0）；
  2. 上游恰好收到 1 次请求，且请求头**恰好是 4 个**：`Authorization: Bearer <服务端密钥>`、`Content-Type: application/json`、`Accept: application/json`、`User-Agent: Marguerite-Relay/1.0`（客户端原始头不得透传 —— 上游侧日志或抓包核对；staging 上无上游侧日志时，至少核对 relay 审计日志未记客户端头）；
  3. 响应体不含密钥原文与上游 URL 全文；
  4. 审计日志（`marguerite.relay` logger）记一行元数据：`model / status / elapsed_ms / user_id / usage(prompt/completion/total tokens)`，**不含提示词原文、模型输出原文、请求体全文、密钥**。
- 失败排查：
  - 503 `RELAY_NOT_CONFIGURED` → 上游地址未配；503 `RELAY_UPSTREAM_SCHEME_INVALID` → 上游不是 https（staging 例外：`MARGUERITE_RELAY_ALLOW_HTTP_UPSTREAM=true` 仅本地联调可用，staging 上不得开）；503 `RELAY_BUDGET_NOT_APPROVED` → 预算未批，找 Noah；403 `RELAY_MODEL_NOT_ALLOWED` → 模型不在白名单，核对 `MARGUERITE_RELAY_ALLOWED_MODELS`；
  - 502 `RELAY_UPSTREAM_UNAVAILABLE` → 上游不可达/超时，不泄露内部异常细节是预期行为；检查上游地址与网络（注意代理设置）后重试一次；
  - 上游 4xx/5xx → 同状态码、同错误体原样返回，记下状态码与错误码，不要改写；
  - 422 `RELAY_MODEL_REQUIRED` → 请求体缺 `model`；422 `RELAY_BODY_INVALID` → 请求体不是合法 JSON；413 `RELAY_BODY_TOO_LARGE` → 请求体超 1MB；
  - 400 `RELAY_STREAM_UNSUPPORTED` → 请求体含 `"stream": true`，本批不支持流式，改非流式重跑（见 E3）。

### E3. 流式拒绝（负向验证）

- 命令：同 E2，请求体加 `"stream": true`。
- 预期：HTTP 400，`{"ok":false,"code":"RELAY_STREAM_UNSUPPORTED"}`；上游收到 0 次请求。
- 失败排查：返回 200 → 流式守卫失效，停手并记录（这是透传边界被破坏，比失败更严重）。

### E4. 上游报错原样透传（负向验证，用错模型触发）

- 命令：同 E2，把 `model` 换成一个**不在白名单内**的模型名（预期 403），再把模型换成白名单内但上游不存在的模型（若 Noah 允许 —— 预期上游 4xx 原样透传；若不允许，跳过本步并注明）。
- 预期：白名单外 → HTTP 403 `RELAY_MODEL_NOT_ALLOWED`，上游 0 次请求；上游不存在的模型 → 上游 4xx 同状态码、同错误体返回。
- 失败排查：白名单外却透传到上游 → 白名单守卫失效，停手并记录。

### E5. 非法配置回退 L1（混淆开关开 + 非法配置，转发不停）

- 前置：`MARGUERITE_RELAY_OBFUSCATION_ENABLED=true`，并任选一种非法配置（如 `MARGUERITE_RELAY_OBFUSCATION_LEVEL=L9`，或 `MARGUERITE_RELAY_TLS_PROFILES=bogus`，或 `MARGUERITE_RELAY_JITTER_MAX_MS=99999`）。
- 命令：先调 `GET /relay/status`，再调 E2 的转发。
- 预期：
  1. 状态接口：`obfuscation_level: "L1"`（生效值），`obfuscation_requested_level: "L9"`（请求值），`obfuscation_config_error: "RELAY_OBFUSCATION_CONFIG_INVALID"`（回退原因原文）—— **绝不把回退后的 L1 伪装成请求的 L2/L3**；
  2. 转发仍成功（HTTP 200），审计日志记生效级别 `obf=L1`；
  3. 恢复合法配置后状态接口如实报 `L2`/`L3`。
- 失败排查：非法配置导致 503 拒绝转发 → 说明跑的是旧版 fail-closed 语义（已裁定作废），以回退 L1 语义为准，停手并记录版本偏差；状态接口报 `obfuscation_level: "L9"` → 披露失实，停手并记录。
- 注意：本用例只验证“回退语义 + 如实披露”，不验证混淆本身是否生效（见 E6）。

### E6. L2/L3 开启后的真实表现（staging 实测，不得用 mock 结论代替）

- 前置：`MARGUERITE_RELAY_OBFUSCATION_ENABLED=true`，`MARGUERITE_RELAY_OBFUSCATION_LEVEL=L2`，合法 TLS 档案（如 `standard,modern,compat` + `TLS_ROTATION=round-robin`），`MARGUERITE_RELAY_JITTER_MAX_MS` ≤ 5000，`MARGUERITE_RELAY_HEADER_ORDER_ROTATION=true`；L3 时另加 scrub 字段（默认 5 个）。
- 命令：连续调 E2 的转发 4 次（round-robin 轮换需多次才看得出），每次记录状态接口与审计日志。
- 预期：
  1. 状态接口报 `obfuscation_level: "L2"`（或 `"L3"`），`tls_profiles` 列出所配档案名，`egress_proxies_configured` 为所配代理个数（直连时为 0）；
  2. 审计日志每行含混淆元数据（`obf/tls/egress/jitter/scrubbed`），其中 `egress=<下标>`（`-1` = 直连）、`scrubbed=<个数>`，**代理 URL 全文与被删字段的值不进日志、不进响应**；
  3. 上游收到的 4 个头顺序在多次请求间轮换（头集不变，值不变，`User-Agent` 恒为 `Marguerite-Relay/1.0`，不冒充浏览器或其他客户端）；
  4. L3 时请求体顶层设备标识字段被删（只删键、不读值、不记值；`messages` 等嵌套内容不动）—— 用上游侧收到的请求体核对，或用 staging 日志的 `scrubbed` 计数核对；
  5. **诚实边界**：TLS 档案是否真能改变上游看到的 ClientHello、出口代理是否真实生效、HTTP/2 切换是否可用 —— 以**上游侧实测**为准；若上游侧无观测手段，记为“未验证”，不得写“已验证”。`modern` 档在本机 Python 3.12.3/OpenSSL 上选不了 TLS 1.3 套件、只收窄版本（staging 须复核该构建上的行为）。
- 失败排查：
  - 状态接口报 `obfuscation_config_error: "RELAY_OBFUSCATION_UNAVAILABLE"` → HTTP/2 混淆需要 `h2` 依赖而当前环境未安装：回退 L1 是预期行为，装 `h2` 或关 HTTP/2 后重跑；
  - 混淆开启后转发失败率明显上升 → 可能触发上游检测/限流：立即关混淆（`MARGUERITE_RELAY_OBFUSCATION_ENABLED=false` 即回 L1），记录后找 Noah 定夺，**不得以更强的混淆作为回应**；
  - 审计日志出现代理 URL 全文或被删字段的值 → G2/G3 护栏被破坏，停手并记录。

### E7. 审计只记元数据（贯穿 E2–E6 的检查）

- 方法：跑完 E2–E6 后，拉取 staging 的 `marguerite.relay` 审计日志全文检索：
  - 搜密钥原文特征（不得把完整密钥贴进命令历史；用密钥的不可逆特征核对，如长度/首尾掩码后的形式，或直接确认日志行只含 `model/status/elapsed_ms/user_id/usage` 字段）；
  - 搜测试提示词原文（如 `"Say hello in one sentence."`）与模型输出原文 —— **均不得出现在日志里**；
  - 确认每行含 `usage`（或 `usage_not_reported`）与 `obf` 生效级别。
- 预期：密钥、提示词原文、模型输出原文、请求体全文均不在日志里；审计留存 90 天（`AUDIT_RETENTION_DAYS = 90`），清理作业待运维接线 —— **未接线前不得宣称“已按 90 天清理”**。
- 失败排查：日志里出现提示词/输出全文 → 立即停用转发，记录为隐私口径事故，找 Noah 定夺。

## 4. 通过标准（什么算跑通）

全部满足才算跑通，缺一项即未通过：

1. E1 默认关闭时 503 `RELAY_DISABLED`，上游 0 次请求；
2. E2 非流式端到端 HTTP 200，上游原样透传，上游恰好收到 4 个头、1 次请求，审计只记元数据；
3. E3 流式 400，上游 0 次请求；
4. E4 白名单外 403，上游 0 次请求（上游 4xx 原样透传为可选加分项）；
5. E5 非法配置回退 L1 继续转发，状态接口如实披露生效级别 + 请求值 + 回退原因；
6. E6（仅当 Noah 批准开混淆测试时）状态接口报真实生效级别，审计含混淆元数据且不含代理 URL 全文与被删字段值；上游侧观测手段缺失时记“未验证”；
7. E7 审计日志全文检索：密钥、提示词原文、模型输出原文、请求体全文均不在日志里。

> E6 的 TLS/代理/HTTP/2 真实生效性若无上游侧观测手段，可记为“未验证”而不判整项失败 —— 但不得写成“已验证”。

## 5. 失败排查总表

| 现象 | 可能原因 | 处理 |
|---|---|---|
| 503 `RELAY_DISABLED` | 开关未开 | 检查 `MARGUERITE_RELAY_ENABLED=true` 是否生效（`.env` 不覆盖已在环境变量中的键） |
| 503 `RELAY_NOT_CONFIGURED` | 上游地址未配 | 配 `MARGUERITE_RELAY_UPSTREAM_BASE_URL` |
| 503 `RELAY_UPSTREAM_SCHEME_INVALID` | 上游不是 https | 改 https；staging 不得开 `ALLOW_HTTP_UPSTREAM` |
| 503 `RELAY_BUDGET_NOT_APPROVED` | 预算未批（limit 为 0） | 找 Noah 批预算 |
| 401 `UNAUTHORIZED` | 未登录 | 先登录 staging 测试账号；cookie 会话补 `X-CSRF-Token` |
| 403 `RELAY_MODEL_NOT_ALLOWED` | 模型不在白名单 | 核对 `MARGUERITE_RELAY_ALLOWED_MODELS` |
| 502 `RELAY_UPSTREAM_UNAVAILABLE` | 上游不可达/超时 | 检查上游地址与网络/代理，重试一次 |
| 上游 429 原样透传 | 上游限流 | 退避后重试；不要连续撞限流 |
| 混淆开启后失败率上升 | 触发上游检测/限流 | 立即关混淆回 L1，记录后找 Noah 定夺 |
| 审计日志出现提示词/密钥 | 隐私口径事故 | 立即停用转发，找 Noah 定夺 |

## 6. 清理（跑完必做）

- 关混淆：`MARGUERITE_RELAY_OBFUSCATION_ENABLED=false`（除非 Noah 明确要求 staging 保持开启观察）。
- 密钥处理：staging `.env` / 环境变量里的 `<RELAY_API_KEY>` 由 Noah 决定保留（staging 专用密钥）还是轮换；**不得把密钥值写进任何记录**。
- 测试数据：staging 测试账号的对话记录按 90 天审计留存处理；测试提示词本身无隐私内容，可保留在记录里。
- 预算对账：试点期间的真实消耗须人工对账（计量账本未接线，月度上限只是“已批”门禁，不是实时限流）—— 跑完后把上游侧用量与审计日志的 `usage` 逐项对一遍，差异记下来。

## 7. 待 Noah 提供的部分（未提供则本项为待办）

| 待提供项 | 用途 | 未提供时的状态 |
|---|---|---|
| staging 上游地址（`<UPSTREAM_BASE_URL>`） | §2、E2 真实转发 | **本项待办，不得跑** |
| 上游密钥（`<RELAY_API_KEY>`） | §2、E2 真实转发 | **本项待办，不得跑** |
| 试点模型清单（`<ALLOWED_MODEL>`） | §2 白名单、E2/E4 | 默认空 = 一个模型也不放行 |
| 月度 token 预算数字（`<TOKEN_LIMIT>`）+ 告警阈值 | §2 预算门禁、§6 对账 | 预算未批时转发一律 503 | <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
| 协议文本确认（隐私政策） | P6 | 确认前不得对真实用户开放 |
| 法务复核（转发本身 + L2/L3 的逐家 ToS 复核） | E6 开混淆测试 | 复核前不得对真实用户开放 L2/L3 |
| 出口代理 URL（仅 E6 需代理时） | §2 `MARGUERITE_RELAY_EGRESS_PROXIES` | 未提供时直连（`egress=-1`），不编造代理 |

## 8. 记录模板（跑完填写，附在总清单后）

- 执行日期 / 执行人 / staging 主机：
- 上游（只写服务商名与模型名，不写 URL 全文与密钥）：
- E1–E7 各用例结果（HTTP 状态 + 错误码 + 是否符合预期）：
- 上游侧观测（收到几次请求、几个头、头顺序是否轮换、ClientHello 是否变化 —— 无观测手段写“未验证”）：
- 审计日志检索结果（密钥/提示词/输出全文是否出现）：
- 预算消耗（上游侧用量 vs 审计 `usage` 对账结果）：
- 未通过项与下一步：
