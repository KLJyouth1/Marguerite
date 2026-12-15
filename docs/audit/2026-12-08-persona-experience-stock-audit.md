# 2026-12-08 板块 7 / 8 / 9 · 审计结论（能力已存在，缺口为待决策项）

本文件覆盖板块 7（股票预测 MCP）、板块 8（人格 EQ/IQ/审美）、板块 9（经验反馈闭环）。
三个板块的共同点是：用户以为要新建的能力，仓库里**已经存在并接线**。
按计划 §0 的纪律，动手前先实测复核，再决定补什么；结论按「已存在 / 本轮补齐 / 未实施」三段写。

## 板块 8 · 人格 EQ/IQ/审美

### 已存在（核对结论）

| 计划要求 | 状态 | 证据 |
|---|---|---|
| EQ / IQ / 审美三维动态配权 | 已存在，且是**五维** | `core/src/persona/dynamic.rs` 的 `PersonaDimensions { empathy, rigor, aesthetics, agency, structure }`（0–100） |
| 按意图与场景切换 | 已存在 | `dynamic.rs` 的 `auto_select()`：四组关键词表（恋爱/投资/设计/编码）按命中数取最大，未命中回落 `general` |
| 工程排错 = 高逻辑低发散强验证 | 已存在 | `PROFILE_CODER`：`structure: 90`、`agency: 80`，directive 要求「先定位根因与影响面，再做最小修改；必须补回归验证，区分已验证事实与未验证推断」 |
| 情感沟通 / 礼物约会 = 高共情高审美 + 天气/预算/换位思考 | 已存在 | `PROFILE_EMOTIONAL_SUPPORT`（「乐观恋爱军师」）：directive 明确「礼物与约会建议结合预算、偏好、天气和价格核实，只给草稿不自动发送」，`tool_hints` 含 `weather` / `maps` / `price_lookup` / `calendar` |
| 恋爱军师人格 | 已存在 | 同上画像；与 `skills/relationship-coach/` 技能包配套 |
| 人格 RPC | 已存在 | `core/src/gateway/persona_rpc.rs`：`session.persona.get/set/clear`，支持锁定画像 + 部分维度覆盖，非法值写盘前拒绝 |
| webui 展示与调参 | 已存在 | `sessionSpace.persona` 六语文案齐备，含 `dimensionsTitle`（五维 0–100）、`toolHintsTitle`（诚实口径「不代表已安装」）、`profileAuto/General/Coder/Research/Designer/Emotional` |

### 本轮补齐

无代码改动。计划 §8 第 2 条要求的内容逐项核对后确认均已落地。

### 未实施（附原因）

| 事项 | 原因 |
|---|---|
| 恋爱军师二选一（删除 `skills/love-strategist/`） | 计划 §17 第 5 条明确「删除属写操作，需确认」。`skillScenes.ts` 同时登记两个技能为 `writing`；删一个必须同批改 `SKILL_SCENE_BY_NAME` 与 `skillScenes.test.ts`（后者从 `skills/*.yaml` 重算比对）。**未获确认前不删**。 |
| `docs/design/2026-12-08-persona-eq-iq-aesthetics.md` + `doc-claim-contracts.json` 登记 | 计划 §8 第 1 条要求把 K1/K2 定义写进设计稿并登记可执行判据。本轮未写：新设计稿会进 `check-doc-links` / `check-universal-claims` / `check-doc-size` 的扫描面，且 `doc-claim-contracts.json` 属台账官串行合并的共享文件。 |
| LumiMax「八项 benchmark 最高」作官网宣传 | 计划 §8 第 4 条明确禁止（厂商自测 / 媒体转述，无独立复现）。**不做，且不写进任何文件**。 |

## 板块 9 · 经验反馈闭环

### 已存在（核对结论）

| 计划要求 | 状态 | 证据 |
|---|---|---|
| 经验数据模型复用既有 `ExperienceKind` | 已存在 | `core/src/memory/experience.rs`：`Experience` / `ExperienceKind` / `ExperienceLedger` / `ExperienceMeta` / `ExperienceScope` / `SelfEvolution` |
| 经验层与用户记忆**分库** | 已存在 | 经验写 `marguerite_experience.db`（`gateway/memory.rs`、`gateway/chat.rs`），用户记忆走 `memory.db`（`core/src/memory/vector.rs` 是向量路唯一入口） |
| 可删除 | 已存在 | `ExperienceLedger::count_deleted()` —— tombstone 软删，不硬删 |
| 可审计 | 已存在 | `count_pending_validation()`、`list_by_kind()`、`list_recent()`；`memory.save` 记录 `source`（user/agent/tool/import）与 `actor` |
| 写入治理 | 已存在 | `gateway/memory.rs` 的 `rbac_denied("memory.save")` 校验；非法请求不落库 |
| 旧库迁移 | 已存在 | `migrate_legacy_experience_db()`，迁移失败保留原文件并如实 warn |
| 自迭代闭环骨架 | 已存在 | `selfevolve.{status,signals,analyze,history,sweep,cycle,approve,reject,promote,rollback}`（`gateway/selfevolve.rs`，内核在 `harness/meta.rs`） |

### 本轮补齐

无代码改动。计划 §9 第 1 条列的骨架逐项核对后确认均已落地。

### 未实施（附原因）

| 事项 | 原因 |
|---|---|
| 桌面胶囊化 | 与板块 3 共用同一份设计稿（`docs/design/2026-12-05-superbrain-feedback-and-capsule-ui.md`），计划 §9 第 3 条要求与 Track E 合并做。Track E 依赖 `E:\DeepSeek\` 只读侦察，本轮未启动。 |
| 「绝不上传清单」的运行时强制 | 设计稿 §C 是文档约定；本轮未新增运行时守卫（新增守卫需要产品定义「上传」的确切边界，属待决策）。 |

## 板块 7 · 股票预测 MCP

### 已存在（核对结论）

申请闭环五步的落点逐条核对：

| 步骤 | 状态 | 落点 |
|---|---|---|
| 登录 Marguerite | done | 复用站点会话：`app.state.mcp_identity_resolver = current_identity`；CSRF 走 `writable_identity` |
| 提交申请 | done | `server/app/official_mcp/http_api.py` 的 `create_router`；`app.state.mcp_db_provider` / `mcp_csrf_validator` |
| 邮箱验证 | done | `app.state.mcp_email_verified` 读 `user.email_verified_at_ms`；`http_api.py::_is_email_verified` 消费 |
| 成功 | done | claim 令牌由 `app.state.mcp_claim_cipher`（`cipher_from_env`）签发 |
| 自动发送接入方式与 key | done | `app.state.mcp_auto_email`（`MARGUERITE_MCP_AUTO_EMAIL`，默认 true）+ `mcp_email_sender`（复用站点 SMTP）+ `deliver_claim_email(endpoint=…, claim_base_url=…, docs_url=…, token=…)`；失败可 `retry_failed_delivery` |

七个注入点在 `server/app/main.py` 全部设置；`register_stock_tools(builtin_tools())` 与
`create_mcp_router(registry=…)` 已 include。合规红线 `RESEARCH_DISCLAIMER`
（「仅用于研究与模拟，不构成投资建议，不承诺收益；不提供真实券商下单或代客理财」）
在 `server/app/official_mcp/protocol.py` 随每个响应返回。

### 本轮补齐

无代码改动。

### 未实施（附原因）

| 事项 | 原因 |
|---|---|
| `生成项目Code Wiki文档.md` 里 `official-mcp-persona` Task 2–10 / 12–14 的逐条对账 | 该文件在 `d:\Downloads\`（仓库外，60500 行）。计划 §3 A1 明确「绝不整读、绝不搬入仓库」。对账需要分段读取并逐条比对代码，属独立的一轮工作。 |
| 官网 `mcp.html` / `mcp-apply.*` / `mcp-claim.*` 的宣传与门禁收口 | 与板块 6（官网整改）同批，计划 §10 第 6 条要求官网页与 Track J 同批收口；Track J 被 F4 阻塞。 |
| 官方 MCP 补 APP/桌面端短板 | 需走 `core/src/mcp/{registry,host,client}.rs` 并满足 `check-mcp-honesty.py` 的 `verified` 判据（钉版本 + `tools/list` 非空 + 一次真实 `tools/call`）。真实 `tools/call` 需要部署态端点，本环境不具备。 |

## 验证状态

本节三个板块**本轮未产生代码改动**，因此不存在编译 / 单测缺口。
本轮新增的代码集中在板块 5（见 `docs/audit/2026-12-08-kb-brain-upgrade.md`）与板块 2/4
（见 `docs/audit/2026-12-08-long-run-stability-sweep.md`），其验证状态在那两份文件里如实记录。

本轮复跑的共享门禁：

- `check-change-ownership.py`：EXIT=0，65 个文件全部标注（本路修复 45 / 他人改动未动 16 / 已读无问题 4）。
- `check-doc-links.py`：EXIT=0，1799 条相对链接 / 603 份文档全部可解析。
- `check-universal-claims.py`：EXIT=0，50 处已登记、无新增。
- `check-hardcoded-values.py`：EXIT=0，`hits=1477 baseline=1477 new=0`。
- `check-wallclock-assertions.py`：EXIT=0，26 处已登记、无新增。

## 诚实边界

- 「已存在」不等于「已验收」：本节只核对了**代码落点与接线**，没有做端到端运行时验收
  （例如没有真实走一遍申请闭环的五步，那需要部署态与真实邮箱）。
- 恋爱军师二选一未做，因为删除是写操作且计划要求先确认。
- LumiMax benchmark 未写进任何文件，因为没有独立复现证据。
