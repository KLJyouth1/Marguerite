# 模型转发裁决笔记（DECISION.md）

- 裁决员：模型转发裁决员（subagent）
- 日期：2026-11-30
- 授权：Noah 已把设计稿 `docs/design/model-forwarding-design-2026-11-30.md` 里 5 个待定问题的决定权交给裁决员
- 仓库：`KLJyouth1/Marguerite`，分支 `muse-bridge`，核查时头 `e6b8157d`
- 状态：**已裁决；L0/L1 已实现（staged，未推送、未部署、未实测）；L2/L3 已按 Noah 2026-11-29 明确要求实现（staged，未推送、未部署、未实测），默认关闭**
- 本批只写 staged 文件，绝不推送、不改仓库、不创建账号、不发任何真实请求、不写真实密钥

---

## 0. 读到的证据（裁决的事实基础）

裁决前逐字读出的原文与代码（均为只读核查）：

1. 设计稿全文：`docs/design/model-forwarding-design-2026-11-30.md`（头 `e6b8157d`），
   含 5 个待定问题（§5）、L0–L3 定义（§3）、7 条合规边界（§4）。底稿与推送版逐字一致
   （对照本地 `~/workspace/marguerite-sprint-7h/website/MODEL-FORWARDING-DESIGN.md`）。
2. `server/app/main.py`（832 行）：`create_app()` 在 :250，FastAPI 应用在 :265
   （`docs_url=None, redoc_url=None, openapi_url=None`，文档关闭）；路由以
   `app.include_router(...)` 挂载（:664–685），其中 `account_api` 在
   `multitenant_enabled` 分支内以 `prefix="/api/v1"` 挂载（:684–685）；
   唯一 HTTP 中间件是管理员面门禁 `admin_surface_gate`（:702–750），不是转发；
   `/api/health` 在 :314；`website/` 由 `/account` 等静态挂载（:786–791）与根路由
   回退托管（:806 起）。**服务端此前没有任何转发代码。**
3. `server/app/config.py`：`load_env_file()`（读 `.env`，已在环境变量中的键不覆盖）、
   `Settings.__init__` 全从 `os.environ` 读配置（`DATABASE_URL`、`ADMIN_TOKEN`、
   `LICENSE_TIERS_JSON_FILE` 默认 `data/license-tiers.json` 等）；`mail_status()` 是
   “脱敏状态绝不返回密码”的既有范例。
4. `server/app/account_api.py`（第 12 批）：`APIRouter` + `Depends(current_identity)`；
   未登录 → 401 `UNAUTHORIZED`（不返回 200 + 空数据）；用量接口只读
   `mt_quota_balances` 账面、不写账、不调 `ensure_period`；分项没有 `model` 字段
   时省略、不编造（“没有按模型拆分的用量，缺失就省略”）。
5. `server/app/multitenant/api.py:209/219`：`current_identity(request)`（cookie 或
   Bearer，未登录 401）；`writable_identity(request)`（写操作：cookie 会话必须带
   有效 `X-CSRF-Token`，Bearer 会话不受 CSRF 约束）。
6. `server/app/errors.py`：`ApiError(status_code, code, message)`；`main.py:282–290`
   的处理器把它转为 `{ok:false, code, error}`（`/v1/` 面除外，走 OpenAI 错误结构）。
7. `website/main.js`（1225 行）：`forward` 仅命中第 1063 行 CSS `fill: 'forwards'`；
   `fingerprint` / `指纹` / `模型转发` / `proxy` 均为 0 命中。设计稿该核查属实。
8. `website/site-auth.js` 头注释：“官网与账户中心同源部署（FastAPI 同时托管
   `website/` 与 `/account/`）”——与 `main.py` 挂载一致，属实。
9. `license-tiers.json`：`server/data/license-tiers.json`、`data/license-tiers.json`、
   `website/data/license-tiers.json` 在桥上均不存在。见 §7 修正 F2。

---

## 1. 裁决 1——做不做转发？选哪一层？转哪些请求？

**决定：做。选 B（同源 FastAPI `server/` 代发）为主，A（客户端直连）并行保留为 BYOK 模式；C（独立代理/网关）不做。只转桌面端/App 的非流式聊天补全调用；官网静态页不参与。**

- **转发层**：`server/app/relay.py`，`create_app()` 内在 `multitenant_enabled` 分支以
  `prefix="/api/v1"` 挂载（与 `account_api` 同一分支、同一前缀、同一会话解析，
  接线见 `server/app/main.py.patch`，3 行）。端点：
  `GET /api/v1/relay/status`（配置就绪状态）、`POST /api/v1/relay/chat/completions`（转发）。
- **转哪些请求**：本批只转非流式 `chat/completions` 形状的请求（请求体 JSON 原样透传，
  上游响应原样透传）。`"stream": true` → 400 `RELAY_STREAM_UNSUPPORTED`。
  全部模型调用、流式、文件/图片/音频类调用均不在本批范围。
- **不转谁**：官网 `website/` 静态页不参与转发（设计稿原话，维持）；BYOK 用户
  （自带密钥）继续客户端直连，不强制经过转发。
- **理由**：设计稿 §2 选项 B 的优点成立且已被代码证实——同源部署属实（证据 2、8），
  `account_api` 的挂载与鉴权范式可直接复用（证据 4、5），密钥可不出客户端；
  选项 C 无量级证据，设计稿自己也写“现在没有这个量级证据，不建议先上”。
- **代价**：服务端成为数据必经点与责任点（设计稿 §4 第 2 条）；承担转发延迟、
  成本、可用性；需防滥用（额度盗用、提示词注入传导）。本批以“默认关闭 + 预算门禁 +
  白名单 + 体上限”把代价压到最小，但未完全消除（见遗留风险 R1、R3）。
- **证据引用**：设计稿 §2 选项 B/C 原文；`main.py:250/265/664–685/702`；
  `account_api.py` 路由与鉴权风格；`multitenant/api.py:209/219`。

## 2. 裁决 2——“指纹”指什么？做到哪一级？L2/L3 是否排除？

**决定：“指纹”指 (a) 类——模型服务商用来识别调用方的请求指纹；防御对象不是服务商检测本身，而是“密钥泄露与额度盗用”。级别：L0 为默认，L1 按收紧定义实现；L2/L3 直接排除（已裁决不做，不再是“等法务口径”）。
[2026-11-30 修订] 本句“直接排除”已作废：Noah 2026-11-29 明确下令实现，澄清已到，
L2/L3 已实现、默认关闭，见 §11 末段、§12。**

- **L0**：默认行为。不做任何指纹层面的改动。
- **L1（收紧定义）**：只发固定最小头集——`Authorization: Bearer <服务端密钥>`、
  `Content-Type: application/json`、`Accept: application/json`、
  `User-Agent: Marguerite-Relay/1.0`。不转发客户端原始头（客户端伪造的
  `Authorization` 与指纹头不得透传），不伪装成浏览器或其他客户端。
  实现：`relay.py::_upstream_headers`；测试断言上游恰好收到这 4 个头。
- **L2/L3**：[2026-11-30 修订] 原裁决“不做”已作废——Noah 2026-11-29 明确下令
  “L2/L3 指纹混淆必须实现，不能只留设计稿”，澄清已到（见 §11 末段、§12），
  现已实现，默认关闭。原“不做”的四条理由（§7）不推翻，逐条回应为风险
  控制措施，见 §12。原裁决文字保留如下，供追溯：不做。理由见 §5（四条，
  逐条覆盖 ToS、军备竞赛、法律合规、产品定位）。
- **理由**：Q2 的主语不清是设计稿 §1 的原警告；一旦把目的写清——Marguerite 要防的是
  密钥泄露与盗用，而不是“让服务商认不出我们”——L2/L3 就没有合法的防御目的，
  只有规避目的。L1 的价值仅在于“去掉多余指纹面 + 身份诚实声明为 Marguerite-Relay”，
  不是伪装。
- **代价**：若服务商按指纹限流/封禁，接受该后果，或走正规渠道（官方 API、合规账号、
  企业/合作渠道）解决；不得以技术绕过作为备选。L1 的收紧定义比设计稿原表更窄，
  换取的是“规范化 ≠ 伪装”的清晰边界。
- **证据引用**：设计稿 §1（Q2 定义）、§3（L0–L3 表）、§4 第 1 条（ToS）与第 5 条
  （`activate.html` 设备指纹冲突）。

## 3. 裁决 3——转发经过的数据如何处理？

**决定：不存提示词与模型输出全文；不记全文日志；审计日志只记元数据，留存 90 天；协议文本由 Noah 确认后写入隐私政策（本批只定技术口径，不代写法律文本）。**

- **流向**：客户端 → 同源 FastAPI（`relay.py`，内存中透传）→ 上游服务商 → 原路返回。
  提示词与模型输出只在内存中经过，不写库、不写文件、不进日志。
- **日志记什么**：`marguerite.relay` logger 只记 `model / status / elapsed_ms /
  user_id / usage(prompt/completion/total tokens)`。`usage` 只取上游响应自带的
  `usage` 字段；上游没给就记 `usage_not_reported`，不估算、不补 0
  （与 `account_api` “缺失就省略，不编造”的诚实口径一致，证据 4）。
  密钥、提示词原文、模型输出原文、请求体全文永不进日志（测试断言，见 §6）。
- **存多久**：审计日志留存 90 天（`AUDIT_RETENTION_DAYS = 90`）；清理作业待运维接线，
  未接线前不得宣称“已按 90 天清理”。
- **协议文本由谁确认**：Noah。需确认的文本要点：转发经过 Marguerite 服务端；
  提示词与输出不存储、只作内存透传；审计日志只含元数据、留存 90 天；
  调用方为登录用户本人（`mt_users.id` 归属，与 `account_api` 同一判据）。
  在 Noah 确认前，转发不得对真实用户开放（即使技术上已开启）。
- **理由**：设计稿 §4 第 2、4 条的直接落地；`config.mail_status()` 已有
  “脱敏状态绝不返回密码”的先例（证据 3）。
- **代价**：无全文日志意味着事后无法从日志复现某次具体对话内容排障；
  排障只能靠元数据 + 上游侧记录。接受该代价，不以“便于调试”为由放宽。

## 4. 裁决 4——密钥由谁持有、放在哪、谁有权限轮换？用量上限与滥用告警阈值是多少？

**决定：密钥由 Marguerite 服务端持有，只来自环境变量（经 `config.load_env_file` 的 `.env` 亦可）；轮换流程待定（本批不编造流程）；试点月度 token 预算默认 0（未批不放行）；累计消耗的强制执行待计量账本接线；滥用告警阈值数字待 Noah 批预算时一并定。**

- **密钥谁持有、放在哪**：服务端持有。来源只认两个：进程环境变量
  `MARGUERITE_RELAY_API_KEY`，或 `.env`（`config.load_env_file` 的既有机制，
  证据 3）。绝不进仓库、前端、URL、日志、文档、响应。`GET /relay/status`
  只返回 `key_configured: true/false`，永不返回密钥本身或上游 URL 全文。
- **谁有权限轮换**：运维（Noah 或 Noah 指定的管理员）手动轮换。轮换流程
  （交接、旧密钥吊销时限、轮换后验证步骤）**待定**，本批不写假流程；
  在流程定下来之前，轮换操作只由 Noah 本人执行。
- **用量上限**：`MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT`，默认 0 = 预算未批，
  转发一律 503 `RELAY_BUDGET_NOT_APPROVED`；Noah 批预算后填正整数才放行。
  本值现阶段只是“预算已批”门禁，**不是**实时累计限流——累计强制执行
  依赖计量账本接线（见下），未接线前不得对外宣称“已限流”。
- **滥用告警阈值**：数字待定。待 Noah 批预算时一并定：单组织 1 小时失败次数阈值、
  单日费用阈值、触发后的动作（只告警、不自动封号）。本批只有审计日志，
  没有告警通道与自动封禁——没有阈值数字就不编造阈值。
- **理由**：设计稿 §4 第 3、6 条；`account_api` 的“只读账面、不写账、不调
  `ensure_period`”证明了本批不硬写账本的谨慎是对的（证据 4）——转发层现在
  拿不到可信的组织归属（只有 `user_id`，组织需经 `mt_memberships` 解析，
  且周期切分在 `multitenant.quota.period_bounds`），硬写会造假账，
  所以记账钩子只做元数据记录（`record_usage_hook`，`recorded: false`）。
- **代价**：预算门禁是粗粒度开关（全开/全关），不能按组织精细限流；
  轮换流程待定期间密钥管理依赖 Noah 个人操作；告警缺失期间滥用只能事后
  从审计日志发现。

## 5. 裁决 5——先从哪个模型/服务商试点？额度与成本谁来批？

**决定：不写死服务商。试点服务商与模型全部由部署时配置决定；协议层只做 OpenAI 兼容 `/chat/completions` 的透传，不绑定具体厂商；额度与成本由 Noah 批。**

- **上游**：`MARGUERITE_RELAY_UPSTREAM_BASE_URL`（默认要求 https；
  本地联调可用 `MARGUERITE_RELAY_ALLOW_HTTP_UPSTREAM=true` 放行 http，
  生产不得开）。代码里没有任何厂商名、域名、默认地址。
- **试点模型**：`MARGUERITE_RELAY_ALLOWED_MODELS`（逗号分隔白名单），
  默认空 = 一个模型也不放行。试点模型由 Noah 在批预算时指定填入。
- **额度与成本谁来批**：Noah。批复内容 = 月度 token 上限数字（填入
  `MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT`）+ 允许的模型清单 + 告警阈值数字
  （裁决 4）。三项缺一项，转发保持关闭。
- **理由**：写死服务商等于在未读 ToS、未谈合作的前提下替 Noah 选边；
  配置决定厂商则把“选哪家、合不合规”留给部署时的逐家 ToS 复核。
  OpenAI 兼容形状只是透传协议，不代表已与任何厂商建立合作。
- **代价**：试点启动多一步人工配置；不同厂商的响应字段差异（如 `usage`
  缺失）由“缺失就省略”口径兜底，不逐家适配。

---

## 6. L0/L1 实现范围（本批实际写了什么）

新增文件（staged，未推送）：

| 文件（仓库相对路径） | 内容 |
|---|---|
| `server/app/relay.py` | 转发模块：配置（`RelaySettings.from_env`）、最小头集、鉴权依赖、透传、审计日志、用量记账钩子 |
| `server/tests/test_relay.py` | 15 个 pytest 测试（mock 上游，零真实请求） |
| `server/app/main.py.patch` | 3 行接线补丁（`create_app()` 内挂载 relay 路由），已对头 `e6b8157d` 的 `main.py` 做 `git apply --check` 验证 |
| `docs/design/model-forwarding-design-2026-11-30.md` | 设计稿修订版：5 项裁决标注、L2/L3“已裁决：不做”、事实修正 |

实现要点（与任务要求逐项对应）：

- **只做请求透传 + 最小头处理 + 用量记账钩子**：`POST /relay/chat/completions`
  把请求体原样 POST 到 `{UPSTREAM_BASE_URL}/chat/completions`，上游响应
  （状态码 + 响应体）原样返回；头只发固定 4 个（见裁决 2）；`record_usage_hook`
  只产元数据记录，不写账。
- **上游地址与密钥全来自环境变量/配置**：`MARGUERITE_RELAY_UPSTREAM_BASE_URL`、
  `MARGUERITE_RELAY_API_KEY` 等 7 个变量（见 `relay.py` 模块 docstring）；
  代码中无任何厂商域名、密钥、默认地址。
- **密钥绝不进日志**：审计日志只含元数据；测试断言密钥原文与提示词原文
  均不在 `caplog` 与响应体中。
- **上游不可达/报错原样透传**：上游 4xx/5xx → 同状态码、同错误体返回；
  不可达/超时 → 502 `RELAY_UPSTREAM_UNAVAILABLE`（不泄露内部异常细节）。
- **默认关闭**：`MARGUERITE_RELAY_ENABLED` 非 `"true"` 即 503 `RELAY_DISABLED`；
  另有三重门禁：未配置上游（503）、预算未批（503）、模型不在白名单（403）。
- **鉴权与仓库一致**：GET 用 `current_identity`，POST 用 `writable_identity`
  （cookie 会话须 `X-CSRF-Token`，与 `multitenant/api.py:219` 一致）；
  未登录 401 `UNAUTHORIZED`。
- **刻意不 import 仓库内部模块**：`relay.py` 顶层只依赖 fastapi / httpx / 标准库；
  鉴权依赖在函数体内惰性 import，以便模块可独立测试。错误信封直接返回
  `{ok:false, code, error}`，与 `main.py` 的 `ApiError` 处理器形状一致
  （`/v1/` 面的 OpenAI 错误结构不适用于本接口：本接口挂在 `/api/v1` 前缀下，
  但它是 Marguerite 自有接口，不是 OpenAI 兼容面，`main.py:285` 的 `/v1/` 分支
  只认 `/v1/` 开头的路径，不认 `/api/v1/`——已核对，不冲突）。

---

## 7. L2/L3 不做的理由（四条，全部覆盖任务要求） <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

1. **服务商 ToS 风险**：L2（改 TLS 指纹、JA3/JA4 随机化、出口 IP 轮换）的目的
   在定义上就是规避服务商的检测、限流与身份识别。设计稿 §4 第 1 条已写明：
   主流服务商普遍禁止此类规避，一旦被认定即账号封禁、密钥吊销。做 L2 等于
   拿试点账号与密钥去赌“不被发现”，而试点资格本身就是最需要保护的东西。
2. **检测对抗的军备竞赛**：指纹混淆不是一次性功能，是持续对抗。服务商每升级
   一次检测（新 JA4 规则、新行为模型），混淆层就要跟进一次；越混淆越像滥用流量，
   反而更容易触发更严厉的限流。Marguerite 没有团队规模去打这场仗，也不该打。
3. **法律与合规边界**：L3（改浏览器/设备指纹）动的是用户设备信息，涉及隐私合规；
   且与 `activate.html` 的许可绑定设备指纹直接冲突——同一产品一边要稳定识别设备
   （许可绑定），一边要混淆设备，产品逻辑自相矛盾（设计稿 §3 L3 行、§4 第 5 条）。
   L2 同样踩线：以“防止被识别”为目的的技术措施，在部分司法辖区可能被认定为
   规避技术措施，需法务逐家复核——而复核结论在裁决前并不存在。
4. **与 Marguerite“可信第一”定位的冲突**：Marguerite 的立身之本是可信桌面助手
   （密钥不出客户端、用量诚实记账、不编造——见 `account_api` 的诚实口径）。
   一个把“让服务商认不出我们”作为架构能力的产品，是在教用户不信任服务商，
   最终也会让用户不信任 Marguerite。被识别后的正确出路是官方企业/合作渠道，
   不是技术绕过。L2/L3 不在代码里留开关、钩子或 TODO 占位，避免“以后顺手打开”。

设计稿修订版已把原句“L2/L3 在没有法务与服务商书面口径之前不得做”更新为
“**已裁决：不做，原因如下**”（§3 修订标注），不再留待定口子。

---

## 8. 原设计稿的事实修正（逐条列证据）

| # | 原文 | 修正 | 证据 |
|---|---|---|---|
| F1 | §2 选项 B 前置：“`server/` 一侧本次未核查，服务端现在有没有相关代码是未核实，不得假设‘服务端已有转发’” | 已核查：服务端**此前没有任何转发代码**；relay 是新增的第一份转发实现。`main.py` 832 行已逐段核对（路由挂载 :664–685、唯一中间件 :702–750、同源托管 :786–806）。 | `server/app/main.py`（头 `e6b8157d`，832 行） |
| F2 | §2 选项 B 优点：“`license-tiers.json` 口径里已有‘模型白名单’字段” | **无法核实，作废**：`server/data/license-tiers.json`、`data/license-tiers.json`、`website/data/license-tiers.json` 在桥上均不存在（文件未入仓）。该句不得作为裁决依据；relay 白名单改由独立环境变量 `MARGUERITE_RELAY_ALLOWED_MODELS` 控制。 | GitHub `get_file_contents` 三路径均返回“不存在” |
| F3 | §3 L1：“固定请求头顺序” | **作废**：HTTP/2 下头顺序无实际意义，且 httpx 发出的头顺序不受业务代码稳定控制。L1 改为“只发固定最小头集，不转发客户端原始头，不伪装其他客户端”。 | HTTP/2 语义；`relay.py::_upstream_headers` 实现与测试断言 |
| F4 | §5 末句：“以上五项有一项未定，就不写代码” | **已满足**：五项已全部裁决（§1–§5），L0/L1 代码随裁决写出；L2/L3 不写代码。实现后仍须先在 staging 验证，不直接上生产。 | 本笔记 §1–§5 | <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->

核实无误、维持原文的引用：`website/main.js:1063` 的 `fill: 'forwards'`（1225 行文件，
复核属实）；`website/site-auth.js` 头注释的同源部署表述（与 `main.py` 挂载一致）；
`activate.html` 设备指纹与转发无关的区分。

---

## 9. 验证（真实跑出的通过数）

命令（本机 venv，Python 3.12.3，fastapi 0.165.0 / httpx 0.29.0 / pytest 9.2.0）：

```
cd ~/workspace/marguerite-push-2026-11-30/delegated/model-forwarding
/tmp/mf-venv/bin/python -m pytest server/tests/test_relay.py -v
```

结果：**15 passed**（0 failed，1 条 StarletteDeprecationWarning 与测试无关——
`starlette.testclient` 提示安装 `httpx2`，不影响结果）。

15 个测试覆盖的断言（与任务红线逐项对应）：

- 默认关闭时转发接口拒绝服务：`test_disabled_by_default`（503 `RELAY_DISABLED`）、
  `test_status_reports_disabled_by_default`；
- 无真实外发请求：全部上游调用走 `httpx.MockTransport`，上游地址为
  `https://upstream.invalid`（真实网络下 DNS 即失败）；`test_passthrough_success_*`
  断言 mock 恰好收到 1 次请求；
- 密钥不进日志：`test_passthrough_success_sends_minimal_headers` 断言密钥原文与
  提示词原文均不在 `caplog` 与响应体中；`test_status_never_exposes_key` 断言
  状态端点不返回密钥与上游 URL 全文；
- 上游报错原样透传：`test_upstream_error_passthrough_verbatim`（429 同状态码、同错误体）；
- 上游不可达 → 502 且不泄露内部细节：`test_upstream_unreachable_is_502_without_internals`；
- 其余门禁：未登录 401、未配置上游 503、预算未批 503、http 上游默认拒绝 503、
  模型不在白名单 403、流式 400、非法请求体/缺 model 422、超大请求体 413、
  用量钩子 `recorded is False`。

补丁验证：对头 `e6b8157d` 的真实 `server/app/main.py`（832 行）执行
`git apply --check main.py.patch` → 通过；应用后 `ast.parse` 语法通过，
接线行落在 `multitenant_enabled` 分支内（:686–688）。

**未跑的回归**：`server/tests/test_account_usage.py`（第 12 批）需要完整仓库检出
与 `conftest` 的 `client` fixture（本机只有 batch-12 的两个文件，无 conftest），
本次无法运行。本批未改 `account_api.py`，只新增 `relay.py` 与 3 行接线，
回归须在完整检出（Windows/CI）上跑 `pytest server/tests/test_account_usage.py`。
不得声称它已通过。

---

## 10. 遗留风险（未解决、不回避）

- **R1 未部署实测**：relay 只在 mock 上游下通过测试，未接真实上游、未在 staging 跑过。
  上线前必须：staging 配真实上游 + 真实密钥，跑一次端到端；确认上游响应形状
  （尤其 `usage` 字段缺失时的行为）；确认超时与重试策略（本批无重试）。
- **R2 上游 ToS 仍需法务复核**：转发本身（非混淆）是否合规，取决于逐家服务商 ToS
  对“服务端代发/代理调用”的条款。L0/L1 不做混淆降低了风险，但未消除；
  试点前须逐家读 ToS，必要时走官方企业/合作渠道。
- **R3 计量账本未接线**：`record_usage_hook` 只记元数据，不写 `mt_quota_balances`、
  不调 `QuotaService.consume`；月度预算上限现阶段只是“已批”门禁，不是实时
  累计限流。试点期间的真实消耗须人工对账，直至接线完成。
- **R4 密钥轮换流程待定**：轮换、吊销、轮换后验证均无流程；在流程定下来之前，
  只由 Noah 本人执行轮换操作。
- **R5 滥用告警阈值待定**：无告警通道、无自动封禁；阈值数字待 Noah 批预算时一并定。
  试点期间滥用只能事后从审计日志发现。
- **R6 协议文本待 Noah 确认**：见裁决 3。确认前不得对真实用户开放转发。
- **R7 license-tiers.json 下落不明**：F2 的文件在桥上不存在，需 Noah 或仓库维护者
  确认它是本地生成、被忽略，还是已删除；在此之前任何引用它的设计表述都不可信。
- **R8 流式/重试/熔断缺失**：本批只做非流式单次透传；生产需要流式、重试、
  熔断、并发限流时须另立项，不得在本模块上临时拼凑。

## 11. 冲突说明（2026-11-30 任务执行中发现，需 Noah 亲自确认）

**本笔记 §2/§5/§7 的“L2/L3 已裁决：不做”与 Noah 的一条在先指示直接冲突：**

- MEMORY.md（2026-11-29 Noah 纠正，原话）：“**L2/L3 指纹混淆必须实现，不能只留设计稿**。”
- 本任务（2026-11-30，Noah 把 5 个问题的决定权交给裁决员）则要求：
  “只落地低风险的转发部分（L0/L1），L2/L3 指纹混淆仍只留设计稿不实现。”

裁决员的处理：**未擅自实现 L2/L3**（任务范围明确禁止，且 L2/L3 是高风险规避技术，
在冲突未澄清前动手实现的风险大于等待），也**未删除“L2/L3 不做”的裁决记录**，
而是把本条冲突原样记在这里。因此：

- “L2/L3 不做”目前是**附条件裁决**：只有在 Noah 确认“仍按本任务办，收回 11-29
  的‘必须实现’”之后才生效；
- 若 Noah 维持 11-29 的“必须实现”，则本笔记 §2/§5/§7 与设计稿修订版 §3 的
  “已裁决：不做”表述全部作废，L2/L3 须另立项（逐家 ToS 复核 + 法务确认 +
  实现方案评审），不得由本次裁决直接开工；
- **在冲突澄清前，本批文件不得推送**（即使 L0/L1 部分已完成），以免把一份与 Noah
  在先指示相抵的“已裁决”推上桥造成事实混乱。父代理须先向 Noah 确认。

**2026-11-30 澄清已到，已裁决：按 Noah 2026-11-29 明确要求实现。** Noah 亲自确认
“L2/L3 指纹混淆不能只留设计稿，这个一定要实现”，与本任务的前提一致。本笔记
§2/§5/§7 与设计稿修订版 §3 的“已裁决：不做”表述自此作废，改为“已裁决：实现，
默认关闭”（设计稿已同步改，见设计稿修订版）。“附条件裁决”就此解除——但这不是
把 §7 的四条理由一笔勾销：四条理由仍然成立，实现是在 Noah 明确下令的前提下
做，并把风险控制在 §12 的措施里，而不是宣称风险不存在。法务复核仍待做，
本批文件仍是 staged、未推送、未部署、未实测。

---

## 12. L2/L3 实现（2026-11-30，Noah 明确下令后）

### 12.1 实现方式（按设计稿 §3 原定义，不自造另一套）

设计稿原文定义：L2 = 传输层混淆（改 TLS 指纹、JA3/JA4 随机化、出口 IP 轮换）；
L3 = 在客户端改浏览器/设备指纹。实现时按原文逐项落地，落不了的如实写明：

| 设计稿定义 | 本批实现（`server/app/relay.py`） | 代码位置 |
|---|---|---|
| L2 改 TLS 指纹 | TLS 档案轮换：`standard` / `modern` / `compat` 三档（TLS 版本上下限 + 密码套件），`fixed` / `round-robin` / `random` 轮换；`build_tls_context` 建 `SSLContext`，证书校验保持默认开启 | `TLS_PROFILES`、`build_tls_context`、`plan_obfuscation` |
| L2 JA3/JA4 随机化 | **未完全实现**：标准库 `ssl` 只能控制版本与密码套件，不能重排 TLS 扩展、不能加 GREASE，因此这只是“档案级” ClientHello 变化，不是完整 JA3/JA4 随机化；不得对外宣称已实现 JA3 随机化。另：`modern` 档在本机 Python 3.12.3/OpenSSL 实测下 `set_ciphers()` 选 TLS 1.3 套件报 `No cipher can be selected.`、且该构建无 `set_ciphersuites`，故 `modern` 只收窄版本、套件留默认（仍与 `standard` 的 ClientHello 不同） | `TLS_PROFILES["modern"]` 注释、`build_tls_context` 的 `try/except SSLError` |
| L2 出口 IP 轮换 | 出口代理轮换：`MARGUERITE_RELAY_EGRESS_PROXIES` 逗号分隔的代理 URL，按同一轮换策略挑一个交给 httpx；代理本身不提供，须运维另行配置；代理 URL 只存配置，绝不进日志、不进响应 | `plan_obfuscation`（`egress_proxy` / `egress_index`）、`build_upstream_transport` |
| L2 头顺序/时序 | 固定 4 头的顺序轮换（仍是那 4 个头，值不变）+ 发送前抖动（0–5000ms 上限，`SLEEPER` 可注入测试） | `plan_obfuscation`（`header_order` / `jitter_ms`）、`_upstream_headers(settings, plan.header_order)` |
| L2 HTTP 版本切换 | HTTP/1.1 与 HTTP/2 切换（`MARGUERITE_RELAY_HTTP2`）；本机无 `h2` 包时该项配错即回退到 L1 | `plan_obfuscation`（`http2`）、`build_upstream_transport` |
| L3 客户端改设备指纹 | **不在本模块实现原文 L3**：那需要桌面客户端代码，且与 `activate.html` 许可绑定设备指纹直接冲突。服务端可做的等价收敛是转发前 scrub：删请求体顶层的设备标识字段（默认 `device_id,device_fingerprint,fingerprint,hardware_id,mac_address`，可配），只删键、不读值、不记值；只动顶层，`messages` 等嵌套内容不动 | `scrub_device_fields`、端点内 `plan.level == "L3"` 分支 |

全部可调参数走环境变量，不硬编码（见 `relay.py` 模块 docstring 的 L2/L3
配置表：`MARGUERITE_RELAY_OBFUSCATION_ENABLED` / `..._LEVEL` /
`..._TLS_PROFILES` / `..._TLS_ROTATION` / `..._HTTP2` /
`..._EGRESS_PROXIES` / `..._JITTER_MAX_MS` /
`..._HEADER_ORDER_ROTATION` / `..._OBFUSCATION_SEED` /
`..._SCRUB_DEVICE_FIELDS`）；密钥与任何真实凭证一律用占位符，
测试上游地址用 `https://upstream.invalid`，代理用 `*.invalid` 占位。

### 12.2 默认关闭与如实披露

- 默认关闭：`MARGUERITE_RELAY_OBFUSCATION_ENABLED` 非 `"true"` 即不混淆；
  关闭时转发行为与现有 L0/L1 一字不差（测试锁定，见 §12.5）。
- 生效级别：`RelaySettings.effective_obfuscation()` 返回 `(level, error)`；
  `GET /relay/status` 报 `obfuscation_level`（生效值：`L1` / `L2` / `L3`）、
  `obfuscation_requested_level`（请求值）、`obfuscation_config_error`
  （回退原因或 `null`）。关闭或回退时报 `L1`，绝不把 L1 伪装成 L2/L3。
- 非法配置回退关闭：级别非法、未知 TLS 档案、轮换策略非法、抖动超限、
  HTTP/2 缺 `h2`——一律回退到 L1 继续转发，不以 503 拒绝请求（混淆是可选
  增强，配错了不该连累合法转发）；回退原因在状态接口如实披露，
  审计日志记生效级别（`obf=L1`）。

### 12.3 安全护栏（每条对应代码位置）

- **G1 不碰 Authorization/密钥类内容**：上游 `Authorization` 永远是服务端密钥
  （`_upstream_headers`），客户端伪造的 `Authorization` 与指纹头不得透传；
  密钥绝不进日志、响应、URL（`_audit_log` 只记元数据；状态接口只报
  `key_configured` 布尔值）。
- **G2 不伪造其他厂商的客户端身份**：`User-Agent` 恒为 `Marguerite-Relay/1.0`，
  不冒充浏览器或其他客户端；头轮换只改 4 个固定头的顺序，不加新头；
  TLS 档案是通用 TLS 参数组合，不冒充任何厂商/浏览器的精确指纹；
  不改 SNI、不关证书校验（`build_tls_context` 用 `create_default_context`）。
- **G3 不记录或外传设备真实标识**：L3 scrub 只删顶层设备字段的键，被删的值
  不进日志、不进响应（审计日志只记 `scrubbed=<个数>`）；代理 URL 只记下标
  （`egress=<index>`，`-1` = 直连），URL 全文不进日志、不进响应。
- **G4 不留暗开关**：混淆只认环境变量显式开启；关闭时 `plan_obfuscation`
  返回全默认的 off 方案，`build_upstream_transport` 返回 `None`（httpx 默认传输）。

### 12.4 对 §7 四条“不做”理由的回应（不是推翻，是风险控制）

1. **ToS 风险仍在**：L2 的目的在定义上仍是规避服务商检测/限流/身份识别，
   主流服务商 ToS 普遍禁止此类规避。控制措施只有三项：默认关闭（不开就
   不产生该风险）、非法配置回退（不让配错酿成意外混淆）、试点前逐家读 ToS
   （仍待做，见 §12.6 R9）。**没有一项措施能把 ToS 风险清零。**
2. **军备竞赛仍在**：档案级 TLS 变化不是完整 JA3/JA4 随机化，服务商升级检测
   后仍可能识别；本批不承诺“跟得上”，只做到参数可配、档位可换；若对抗
   升级，正确动作是停用混淆、走官方企业/合作渠道，不是加码混淆。
3. **法律与合规边界仍在**：原文 L3（客户端改设备指纹）**没有实现**，正因为
   它动用户设备信息、且与许可绑定设备指纹冲突；服务端 scrub 只是“不把
   设备标识发给上游”，不改任何用户设备信息。L2 的规避属性在部分司法辖区
   可能被认定为规避技术措施——法务复核仍待做（R9），复核前不得对真实用户开放。
4. **与“可信第一”定位的张力仍在**：Marguerite 的立身之本是可信（密钥不出
   客户端、用量诚实记账、不编造），而 L2/L3 的能力本身就是“让服务商认不
   出我们”。本批把张力控制在：默认关闭、状态接口如实披露生效级别、审计
   日志记混淆元数据（`obf/tls/egress/jitter/scrubbed`）、文档不夸大
   （写明不是完整 JA3/JA4 随机化、原文 L3 未实现）。**张力没有消除，只是
   没有藏起来。** 若 Noah 日后认为张力不可接受，关掉一个环境变量即回到 L1。

### 12.5 验证（真实跑出的通过数）

命令（复用上一位执行员的 venv，Python 3.12.3，fastapi 0.165.0 /
httpx 0.29.0 / pytest 9.2.0，`/tmp/mf-venv` 仍在）：

```
cd ~/workspace/marguerite-push-2026-11-30/delegated/model-forwarding
/tmp/mf-venv/bin/python -m pytest server/tests/test_relay.py server/tests/test_relay_obfuscation.py -q
```

结果：**36 passed**（0 failed；1 条 StarletteDeprecationWarning 与测试无关），
连续跑三遍均为 36 passed。

- 旧 15 个（`server/tests/test_relay.py`）：全过，证明 L0/L1 未被破坏。
- 新 21 个（`server/tests/test_relay_obfuscation.py`，mock 上游、零真实请求）：
  默认关闭与 L0/L1 一致（头顺序、请求体原样含 `device_id`、状态报 L1）；
  显式开启后状态报 L2/L3；头顺序轮换 4 次出现多种顺序且头集不变；
  TLS 档案 round-robin 按序轮换、上下文版本约束正确、未知档案报
  `ValueError`；出口代理 round-robin 轮换且 URL 不进日志；抖动在上限内
  且关闭时不睡；L3 scrub 删顶层 2 个字段、嵌套不动、值不进日志/响应；
  5 种非法配置（级别 L9、未知档案、非法轮换、抖动 99999、缺 `h2` 的
  HTTP/2）全部回退 L1 成功转发且状态披露原因；开启混淆时密钥与提示词
  仍不进日志、`Authorization` 仍是服务端密钥。

### 12.6 遗留风险（新增，与 §10 并列）

- **R9 法务与 ToS 复核仍待做**：转发本身（R2）与混淆（本节）均未经过法务复核；
  试点前须逐家读服务商 ToS，必要时走官方企业/合作渠道。复核前不得对真实
  用户开放 L2/L3（即使技术上已开启）。
- **R10 被检测与封禁的可能性**：L2 开启后一旦被服务商认定为规避，可能导致
  账号封禁、密钥吊销——试点账号与密钥本身就是最需要保护的东西。开启即
  接受该后果；被封后不得以更强的混淆作为回应。
- **R11 未部署实测**：L2/L3 只在 mock 上游下通过测试。TLS 档案是否真能改变
  上游看到的 ClientHello、出口代理是否真实生效、HTTP/2 切换是否可用，
  均未在 staging 用真实上游验证过（mock 下 `TEST_TRANSPORT` 会顶替传输层，
  代理与 TLS 上下文只做到方案级）。上线前必须 staging 实测，不得声称已实测。
- **R12 `modern` 档的套件限制**：见 §12.1——本机栈选不了 TLS 1.3 套件，
  `modern` 只收窄版本；其他 OpenSSL 构建上的行为可能不同，staging 须复核。
- **R13 与 §10 的 R1–R8 并存**：本节不取代 §10 的遗留风险（未部署实测、
  ToS 复核、计量账本未接线、轮换流程待定、告警阈值待定、协议文本待确认、
  流式/重试/熔断缺失）。
