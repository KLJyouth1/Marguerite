# 管控闭环规则引擎 —— P5 落地实施（2026-11-30）

- 状态：已实现并验证（服务端引擎 + 路由挂载 + 后台/个人中心接线），待部署
- 依据：`docs/design/governance-closed-loop-2026-11-30.md`（闭环设计）、
  `docs/design/governance-research-2026-11-30.md`（7 项裁决）、
  `docs/design/admin-personal-center-2026-11-30.md`（后台/个人中心清单）、
  盘点表 `docs/design/implementation-inventory-2026-11-30.md` §5（P5）
- 总前提：公司不是大厂，没有模型、资源、冗余算力；本地优先 + BYOK；
  人工环节冷启动期每周 0–3 件，由 Noah + 1 名核心用户兼任，不设专职审核团队

---

## §0 开工前核实（桥上原文，不凭记忆）

- 桥头：推送前重核对，`muse-bridge` 头为 `09b870dc`（盘点表提交）。
- 三份设计稿的桥上 blob SHA 与本机副本逐字节一致：
  `governance-closed-loop-2026-11-30.md` = `20ac1f89…`、
  `governance-research-2026-11-30.md` = `753a16e9…`、
  `admin-personal-center-2026-11-30.md` = `eda87a96…`、
  盘点表 = `04b3166f…`。
- 后台页面以桥上原文为准：本机 staging 里的 `audit.html` 与桥上 SHA
  不一致（`bcbd8787…` vs 桥上 `d2193122…`），原因是大管家提交
  `5910c87` 改过各后台页侧边栏；本次改的 4 个后台页全部从桥上重拉
  后再改，不以旧 staging 为准。
- `server/app/main.py`（841 行）桥上 SHA `03192f2f…`，与本机副本一致；
  本次只加 2 行 import + 2 行挂载 + 注释，其余一字未动（diff 见 §7）。

### 个人中心“10 页”核实结论：漏建一页，不是合并

- 设计稿 §5.2 列 9 行，但第 7 行含两个文件（`works.html`、`skills.html`）、
  第 9 行含两个文件（`security.html`、`notifications.html`），另 `usage.html`
  在 website 根目录——“10 页”指 `website/account/` 下的 10 个 html。
- 桥上实测：`website/account/skills.html` 404 不存在；
  `website/account/` 实数 9 个 html（achievements、credits、index、
  notifications、profile、security、settings、subscription、works）。
- 结论：**漏建 `skills.html`**。`works.html` 里虽有 `#skills` 段，但那是
  页内一节，不是独立文件。本次新建 `website/account/skills.html`（§4），
  并在 `works.html` 与 `account/index.html` 加了互链。

---

## §1 交付了什么（18 个文件，分 3 批推）

### 第 1 批：规则引擎服务端模块（7 个文件，新建）

| 文件 | 内容 |
|---|---|
| `server/app/governance/__init__.py` | 包说明与诚实边界 |
| `server/app/governance/rules.py` | 规则常量：G0–G4 梯度、五条线信号定档表、举报四类、信任分、审核状态机、L1 四项、三振制、F1–F6、熔断 70%/85%/100%（基点整数）、重定价 7 天、宽限 −50 / 欠账上限 500（建议值）、舆情 N1/N2/N3 |
| `server/app/governance/store.py` | SQLite 表（`gv_*`，与财务 `mt_*` 互不混记）+ 只追加哈希链审计日志（五元组：时间 / 操作人 / 动作 / 对象 / 结果，另加改前改后值与规则 id）+ 结构化过滤查询 |
| `server/app/governance/engine.py` | 执行层：检测 → 分流 → 处置 → 复核 → 改进；审核队列、L1（附证据）、举报、信任分、梯度处置、strike、申诉、公开处置日志、计费/财务接口纯函数 |
| `server/app/governance/router.py` | FastAPI 路由：后台 `/api/v1/admin/*`（与已上桥页面引用的接口名逐字一致）+ 个人中心 `/api/v1/account/governance/*`（只返回本人数据） |
| `server/app/governance/selfcheck.py` | 纯标准库自检（`python3 selfcheck.py` 可跑），48 项 |
| `server/app/governance/tests/test_governance.py` | pytest harness，27 个测试 |

### 第 2 批：挂载（1 个文件，改）+ 本文档

| 文件 | 内容 |
|---|---|
| `server/app/main.py` | 只加 governance 两个 router 的 import 与 `include_router`（与 `billing_admin_router` 同一写法）；不改任何旧路由、不改 API 契约、不改版本号 |
| `docs/design/governance-rule-engine-2026-11-30.md` | 本文档 |

### 第 3 批：前端接线（9 个文件，7 改 2 新）

| 文件 | 内容 |
|---|---|
| `website/admin/governance.js`（新） | 队列拉取与渲染、处置按钮、审计查询与导出；只在接口返回 200 后启用按钮，401/404/不可达时保留“未接通”占位 |
| `website/admin/review-skills.html`（改） | 队列 tbody、状态筛选、5 个处置按钮、处置原因输入 |
| `website/admin/review-demos.html`（改） | 同上（本页原先无筛选区，补了一个状态筛选） |
| `website/admin/audit.html`（改） | 审计列表、结构化过滤输入、导出 CSV 按钮 |
| `website/account/settings.html`（改） | 新增“我的处罚记录”卡片（条目、级别、原因、有效期、是否过期 / 已撤销）+ 信任分 |
| `website/account/account-center.js`（改） | §4 处罚记录只读拉取、§5 “我发布的 Skill”只读视图 |
| `website/account/skills.html`（新） | 漏建的第 10 页：我发布的 Skill（P5 已接通）/ 我安装的 / 我收藏的（未接通） |
| `website/account/works.html`（改） | “我发布的 Skill”卡片改为 P5 已接通 + 链到 skills.html |
| `website/account/index.html`（改） | 列表加 skills.html 入口 |

---

## §2 规则实现对照（设计稿 → 代码）

| 设计要求 | 落点 |
|---|---|
| 梯度 G0 观察 → G1 警告 → G2 限流 → G3 冻结 → G4 封禁（§1.5） | `rules.GRADE_ORDER` / `engine.apply_gradient`；G0 只记录不处置；G1+ 记 strike；G3+ 必须人工 |
| 严重违规跳级（§1.5 规则①） | `rules.SEVERE_SKIP`（涉未成年人 / 恶意代码确认 / 可信暴力威胁 / 确认盗刷 → G4；DMCA 有效通知 / 凭证疑似被盗 / 退款套利 → G3） |
| strike 90 天过期（§1.5 规则②） | `gv_strikes.expires_at_ms` = 创建 + 90 天；`active_strikes` 按过期过滤；处罚记录显式标“已过期” |
| 申诉换人复核、14 天内出结论、成功记录清零（§1.5 规则③） | `engine.file_appeal`（due = +14 天）/ `decide_appeal`（复核人 = 首次处置人时抛 `APPEAL_SAME_REVIEWER`）；成功则撤销 action + 同批撤销其 strike |
| 举报分类 + 准确率进信任分（§3.3、裁决 3） | 四类（冒充官方 / 恶意代码 / 抄袭 / 引流）；`reporter_accuracy` 取最近 20 次，不足 20 按实际算，少于 5 次不计权重只记录；查实恶意举报扣 10 分并公示 |
| 审核队列状态机（§9） | `rules.REVIEW_TRANSITIONS`（草稿 → 已提交 → 已扫描 → 待人工 / 自动拒绝 → 已发布 / 已拒绝 → 被举报 → 恢复 / 移除 → 申诉）；每次流转写事件（谁、原因码、是否自动） |
| 自动禁区（裁决 1） | 自动 actor（`"system"`）只能走 `AUTO_TRANSITIONS`（L1 拒 / 过）；`decide` 与 G3+ 处置遇自动直接抛 `HUMAN_REQUIRED`；上架、下架、封禁、扣钱一律要人 |
| L1 四项关卡（§2.5 模式 2） | `evaluate_l1`：manifest / 测试必过 / 权限清单 / 密钥扫描，任一失败直接拒，不进人工队列；通过进人工队列，不是直接上架 |
| 举报 1 个工作日响应、复核 14 天（裁决 2） | `respond_report`（响应并冻结，不是出结论）；`resolve_report` 复核结论；时限写进接口与文档 |
| 三态发布（§2.3） | `rules.PUBLISH_STATES`（草稿 / 链接可见 / 公开）；审核只卡公开一步 |
| 版权三振制（§2.4） | `rules.REPEAT_INFRINGEMENT`（第 1 次删除 + 警告 / 第 2 次冻结发布 30 天 / 第 3 次终止账号）；对外只承诺“14 天内出复核结论”，不写 DMCA 的 10–14 天；规则页标注待法务复核 |
| 处罚记录对用户可见（§1.5 规则④） | `GET /api/v1/account/governance/records` + settings.html 卡片；只读，不写状态 |
| 公开处置日志（调研综合 §3 增量 2） | `list_public_dispositions`：G3/G4 处置记一条（时间、对象、原因、处理人代号——代号是角色 + 哈希前 6 位，不是真名；不含邮箱与举报人身份） |
| 舆情联动（§7） | `triage_sentiment`：N1 只回复不复核；N2 触发内部复核；N3 直升复核 + 危机预案，1 小时内确认是唯一不放宽的底线；舆情本身不是证据，触发的是复核不是处置 |
| 审计五元组（§6.5、§9） | `store.insert_audit`（时间 / 操作人 / 动作 / 对象 / 结果 + 改前改后值 + 规则 id）+ 哈希链 + `verify_audit_chain`（篡改即断链）；导出 CSV 时导出本身记一条 `audit.export` |
| 人工量级（§2.5/§3.4/§4.4/§5.4） | 引擎不设任何需要专职团队的流程：L2 每周 1–3 件、举报每周 0–3 件、支付异常每月 1–4 件、模型输出举报每月 0–2 件，全部可由 Noah + 1 名核心用户兼任；周审核 > 20 件再设专职评审（设计稿原话，引擎不预设） |

---

## §3 按钮矩阵（只启用有真实规则支撑的）

启用方式：静态 HTML 里按钮**保持 `disabled`**；`governance.js` 只在
队列/审计接口返回 HTTP 200 后才启用——没部署、没登录、没数据时页面
保持“未接通”，不是假启用。每次处置必须先填原因（写入审计日志），
原因空着不发请求。

| 页面 | 按钮 | 状态 | 规则与测试依据 |
|---|---|---|---|
| review-skills.html | 通过 / 拒绝 / 冻结 / 恢复 / 移除（5 个） | 条件启用（队列 200 + 选中一行 + 填原因） | `POST /api/v1/admin/review/skill/{id}/{action}`；`engine.decide` 状态机校验；pytest `test_router_queue_empty_then_submit_flow` 全链路 |
| review-skills.html | 状态筛选 | 条件启用（队列 200 后） | `GET /api/v1/admin/review/skills?state=` |
| review-skills.html | 申诉复核 | **仍禁用** | 要一个申诉 id，队列行不带申诉 id（申诉队列页待建）；复核接口 `POST /api/v1/admin/review/appeals/{id}/decide` 已实现，引擎 `decide_appeal` 有换人复核测试 |
| review-demos.html | 通过 / 拒绝 / 冻结 / 恢复 / 移除（5 个）+ 状态筛选 | 同上（kind=demo） | 同上 |
| review-demos.html | 申诉复核 | **仍禁用** | 同上 |
| audit.html | 导出 CSV | 条件启用（审计接口 200 后） | `GET /api/v1/admin/audit/export`；导出本身记 `audit.export` 日志；pytest `test_router_audit_export_writes_log` |
| audit.html | 动作 / 操作人 / 时间范围过滤输入 | 条件启用（审计接口 200 后） | `GET /api/v1/admin/audit?action=&actor=&since_ms=&until_ms=` |
| users.html / user-detail.html | 警告 / 禁言 / 停用、删除用户 | **仍禁用** | 警告/禁言/停用接口已实现（`POST /api/v1/admin/users/{id}/warn|mute|suspend`，G1/G2/G3，pytest 覆盖），但两页没有真实用户列表可供操作——没有可操作对象就不启用；**删除用户（DELETE）不在本引擎里**：删号不可逆，需 Noah 单独确认 |
| 其他 22 个业务按钮（订单、财务、开关、公告、设置、总览、大管家） | — | **仍禁用** | 各自的后端接口不存在或属 P3/P4/P6 的线；本次一字未动，继续诚实标未接通 |

写操作 CSRF：后台写接口经 `admin_ui` 会话调用时服务端要求
`X-Admin-CSRF`（`server/app/auth.py` 的 `require_admin`）。
`governance.js` 按管理台登录流的既有做法取令牌：先读
`sessionStorage['mg.admin.pending.csrf']`（`/admin/login` 登录时存下，
见 `server/app/admin_static/auth.js`），没有再读
`GET /api/admin/login/status` 返回的 `csrf_token`；都没有时照常发请求，
服务端回 403 就原样显示失败原因，不谎称成功。GET 不需要 CSRF。

---

## §4 计费 / 财务接口对表（设计稿 §6.5，逐项写清）

财务稿已上桥（`financial-system` / `financial-data-model`，提交 `56b586f`；
计费模型提交 `1498d4a`）。**逐项对表尚未全部完成**，状态如下——
对表未完成前，本节的接口表是设计输入 + 已实现的纯函数口径，
不是已验证的契约；对表结果须在花圃上线前由管控 + 财务两路逐项核对，
写进规则库变更日志。

| # | 接口项 | 对表状态 |
|---|---|---|
| 1 | 退款扣回积分：已消费不退、未消费按比例退、退款后积分同步扣回 | **口径一致**：财务稿 `mt_refunds.points_returned` 字段与管控稿 §6.1 同义；40 元包算例复算一致（买 2000、已耗 500 → 退 1500 积分 / 3000 分）；`engine.refund_clawback` 只算数不写账，真正的退款与扣回由财务侧按 `mt_refunds` 执行；G3 冻结必须在退款前完成（管控侧），退款前冻结的时序由财务落地时接线 |
| 2 | 缓冲池熔断 70% / 85% / 100% | **阈值是建议值，未定稿**：财务稿 §4.4 与待确认第 14 项均写“建议值，待 Noah 确认”；`engine.circuit_breaker` 按这组建议值算档位，返回里带 `thresholds_suggested: true`，不把建议值写成已定稿；熔断后降级为 BYOK 不是停服务（已在跑的任务不受影响，由调用方保证） | <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->
| 3 | 重定价提前 7 天公告、已购积分换算率锁定 | **口径一致**：计费模型稿明确“换算率调整须提前 7 天公告，绝不静默改”；`engine.repricing_notice_ok` 只做合规检查，未公告即改换算率按 G3 处置（冻结相关结算，Noah 复核）；公告本身的发布动作属公告页，接口未实现 |
| 4 | 分成欺诈防控 F1–F6 | **规则已实现，未验证**：`engine.settlement_holds` 实现 F1（7 天内无使用 → 暂缓）、F2（买卖双方支付账号/设备重合 → 不结算/暂缓）、F3（24 小时成交爆发 → 冻结结算）、F4（收款人锁定、免费转付费一律拒绝）、F5（逾期未出汇总单 → G2 告警）、F6（税目待确认 → 恒为待确认 blocker）；无公开判例支撑（调研综合 U11），结算上线前须补专项评估；分成比例 10–15% / 创作者 85–90% 与财务稿 `platform_share_bp + creator_share_bp = 10000` 一致；**Pro 订阅收入不分给创作者**（财务稿口径，引擎不碰订阅分成） | <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->
| 5 | 拒付证据留存字段 | **未对完**：管控稿 §6.5 要求对表的“拒付证据留存字段”在财务稿里没有对应的专用字段集——财务稿只有 `mt_risk_events.detail_json`（风控事件）与 `mt_audit_log`（复用）；证据包（登录记录、积分消费明细、relay 调用记录）的存放位置与字段名待两路核对后定 |
| 6 | 分成结算冻结字段 | **未对完**：财务稿 `mt_settlements` 表只有“月结、创作者、应付、已付、状态”一级描述，未给出结算冻结/暂缓的专用状态值；管控侧 F1–F3 的 hold 语义（暂缓 / 不结算 / 冻结）与 `mt_settlements.status` 的取值对应关系待核对 |
| 7 | 对账差异阈值 | **未对完**：财务稿的勾稽差额阈值是“当月积分收入的 1%（建议值，待 Noah/会计确认）”，与管控稿 §6.5 的“差异超过阈值（由财务稿定）直升 G2”是同一口径，但阈值本身未定稿；每日 09:00 三方勾稽的执行方是对账任务（P4），管控侧只收 D8 告警 |
| 8 | 负余额保护 | **口径一致**：宽限 −50 积分是管控红线，欠账上限 500 积分是建议值（财务稿 §2.5、待确认第 2 项）；`engine.debt_guard` 实现四档（正常 / 宽限内 / 超宽限下次充值优先抵扣 / 超 500 冻结新任务预扣 G2）；欠账不是授信额度，不宣传 |

---

## §5 与治理门禁接线的对表（`2026-11-07-governance-gate-wiring.md`）

盘点表把这份文档归入 P5，**待与 governance-closed-loop 对表后实现**。
对表结论：两份文档的“治理”是两个意思——

- 11-07 文档管的是 **verify.sh 里的代码质量门禁**（四守卫的执行入口与
  覆盖审计），与生态管控闭环不是同一套规则；它的 verify.sh 接线、
  清单与审计改动**不在本次范围**，本次一字未动 verify.sh 与 scripts/。
- 能借用的教训只有一个，且本次已落实：**门禁没有执行入口 + 没有审计
  可见度 = 假安全感**（该文档 §2 L2 诊断）。对应到本引擎：规则模块
  不能只以文档或死代码存在——本次把它**真实挂进 `main.py`**（执行入口）
  并配了 **`selfcheck.py` + pytest**（每次运行先自证可达性：48 项自检
  含“自动终审必拒、申诉换人必拒、哈希链篡改必断”三条反例）。
- 残余（与该文档 U1/U8 同构，诚实写清）：引擎进了 `muse-bridge`
  的 HEAD 才算进了仓库；服务器未部署前，后台按钮在真实浏览器里仍是
  “未接通”——这是部署缺口，不是引擎缺口。

---

## §6 RBAC 缺口（设计稿四层 vs 服务端现状）

- 设计稿要四层：所有者（Noah，唯一）→ 管理员 → 单职能窄角色
  （财务 / 审核 / 安全）→ 只读；窄角色优于宽角色。
- 服务端现状（亲读 `server/app/auth.py` 与 `main.py`）：已实现的角色
  只有 **owner / operator / reviewer**（资产审核用 owner+reviewer，
  活动用 owner+operator）；“财务 / 只读”角色在服务端代码里不存在。
- 本次做法：**不发明角色名**。审核动作用 owner/operator/reviewer，
  用户梯度动作用 owner/operator，审计读用 owner/operator/reviewer，
  导出用 owner/operator（只读角色可查不可导出是设计稿口径，角色
  存在后再放开）。角色扩展（财务 / 只读 / 单职能审核）是待办，
  须与后台设置页的 RBAC 落地一起做，不在本批假装已实现。

---

## §7 验证结果（全部本次实跑，未采信任何汇报） <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->

| # | 检查 | 结果 |
|---|---|---|
| 1 | pytest `server/app/governance/tests/test_governance.py` | **27/27 通过**（梯度流转、strike 90 天过期、申诉换人、举报准确率最近 20 次/少于 5 次不计权重、审核状态机、L1 无证据拒绝、审计五元组与哈希链含篡改检测、退款扣回 40 元包算例、熔断三档、重定价 7 天、F1–F6、负余额四档、舆情 N1/N2/N3、HTTP 全链路含真实 ADMIN_TOKEN 鉴权 401/409/422） |
| 2 | `python3 server/app/governance/selfcheck.py` | **48/48 通过** |
| 3 | `py_compile`（rules/store/engine/router/selfcheck/__init__/main.py） | 通过 |
| 4 | `node --check`（governance.js、account-center.js） | 通过 |
| 5 | 7 个改动 HTML 的标签平衡检查 | 通过，无未闭合标签 |
| 6 | `main.py` diff | 仅 2 处：import +2 行、挂载 +2 行 + 注释，其余一字未动 |
| 7 | 全 staging UTF-8 检查 | 通过；无二进制、无密钥、无账号密码 |

测试说明：pytest 的路由部分不用 `create_app`（它跑迁移 + `ensure_owner`），
而是只挂 governance 两个 router 的最小 FastAPI 应用 + 真实 `auth.py`
（ADMIN_TOKEN bearer → owner 身份）；`current_identity` 用 FastAPI
依赖覆盖注入（与生产同一依赖对象）。测试重建树（桥上真实模块 +
`multitenant.api` 桩）只在 `/tmp`，不进 staging、不推送。

---

## §8 未实现 / 待办清单（诚实边界）

| # | 做不了什么 | 现状 | 在此之前怎么办 |
|---|---|---|---|
| H01 | 服务器未部署，后台按钮在真实浏览器里仍是“未接通” | 服务器购买已搁置（Noah 以后再买）；main.py 挂载已做，接口已实现，但无运行中的服务器可供页面调用 | 页面保持诚实“未接通”；部署后按 §7 的链路逐条验收（队列 → 选中 → 填原因 → 处置 → 审计） |
| H02 | 未在真机浏览器看过 | governance.js 与三页改动只做了语法与标签检查，未渲染 | Windows 本机 / 部署后目视验收（队列渲染、选中态、原因必填、401/404 文案、CSRF 403 文案、CSV 下载） |
| H03 | L1 自动扫描代码未实现 | 设计稿 §10 H03 原样：无扫描代码；引擎只记录附证据的四项核对结果（`evidence` 必填，无证据拒绝记录），不伪造“自动扫描通过” | 花圃上线时实现 L1 四项（manifest 校验 + 测试必过 + 权限清单 + 密钥扫描），扫描器直接调同一入口 |
| H04 | 申诉复核按钮未启用 | 队列行不带申诉 id；申诉队列页待建 | 复核接口已实现并有测试；申诉队列页另立任务 |
| H05 | 用户警告/禁言/停用按钮未启用 | 接口已实现并有测试，但 users.html / user-detail.html 没有真实用户列表可供操作；删除用户（DELETE）未实现，需 Noah 单独确认 | 用户目录接口（`GET /api/v1/admin/users`）落地后再启用 |
| H06 | 财务对表 3 项未完成（§4 第 5/6/7 项） | 拒付证据留存字段、分成结算冻结字段、对账差异阈值 | 花圃上线前管控 + 财务两路逐项核对，写进规则库变更日志 |
| H07 | RBAC 四层未满（§6） | 财务 / 只读角色不存在 | 角色扩展与后台设置页 RBAC 落地一起做 |
| H08 | 财务账本表未实现 | `mt_*` 17 张表只有设计稿；引擎不写账本，只实现 §6 接口口径 | P4 财务账本一阶段按顺序落地（1 账本与充值/消耗记账 → 2 分成与提现 → 3 对账与报表 → 4 支付与合规跑通） |
| H09 | 舆情监测无数据源 | 无付费监测工具、无历史基线；引擎只实现 N1/N2/N3 分级联动判定 | 固定关键词 + 固定时间人工扫读 + Google Alerts 免费兜底；阈值每月校准 |
| H10 | 规则库更新机制未落地 | 规则库是带版本号的活文档（§8）；本次只定了 `RULEBOOK_VERSION = 2026-11-30.1` | 修订走五步（发现缺口 → 起草 → Noah 拍板 → 公示 → 生效），每次修订留痕；重定价类修订提前 7 天公告 |
| H11 | 版权流程待法务复核 | DMCA 四步骨架已定，中国《信息网络传播权保护条例》逐条差异未核对 | 规则页标注“待法务复核后定稿”；合规未完成前不以收费产品名义对外宣传、不向用户收取任何费用 |
| H12 | 审核时限是承诺 | L2 承诺 3–5 工作日、举报 1 个工作日响应、申诉 14 天内出结果——写进去就要做到 | 冷启动期量小（每周 0–3 件），Noah + 1 名核心用户兼任；量起来（周审核 > 20 件）再设专职评审 |

---

## §9 推送记录

- 推送方式：`github push-files`，分 3 批（引擎 → 挂载+文档 → 前端），
  每批推前重核对 head（头移动就重核对再推，不强推）。
- 第 1 批：`server/app/governance/` 7 个文件。
- 第 2 批：`server/app/main.py` + 本文档。
- 第 3 批：`website/admin/` 4 个文件 + `website/account/` 5 个文件。
- 推后 `get_file_contents` 回读验证；同步记录追加进
  `marguerite-implementation/p5-governance.muse-github-snapshot-sync.json`。
- 速率限制说明：P7 线推送时 GitHub 返回 HTTP 429；本线按总协调员
  追加通知执行——推送时遇 429 立即停止、不重试，改交 manifest 备推，
  由父代理在限流解除后推送（见汇报）。
