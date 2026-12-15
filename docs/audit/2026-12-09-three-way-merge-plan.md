# 三方合并计划：本地工作树 / GitHub `origin/muse-bridge` / 生产服务器

> 本文是「同步到服务器前先验证服务器与 GitHub 的改动，再结合成完整一套再推送」的验证交付物。
> **本文只做验证与计划，不执行合并**；合并执行前不得改代码（当前权威门禁正在运行，改动会使读数不一致）。
> 关联：[`2026-12-08-stock-agent-merge-boundary.md`](2026-12-08-stock-agent-merge-boundary.md)。

## 0. 口径

| 标记 | 含义 |
|---|---|
| 【事实】 | 本轮经 `git` / `ssh` / 文件系统实读核到 |
| 【计划】 | 建议的合并动作，尚未执行 |
| 【红线】 | Spec 明令禁改，合并时必须逐段人工确认 |

**不含任何「已完成 / 已通过」声明。**

## 1. 三方当前状态【事实】

| 方 | 状态 |
|---|---|
| 本地 HEAD | `55c28b78`（分支 `muse-bridge`） |
| GitHub `origin/muse-bridge` | `63f94810` —— **本地落后 1 个提交** |
| GitHub `origin/master` | 本地领先 166 个提交、落后 0 |
| 本地工作树 | **1070 个未提交改动** |
| 生产服务器 | `marguerite-site` active；站点后端有并行改动（`app/multitenant/api.py`） |

`63f94810` 的提交标题为「合并推送：官网改进（邮箱/数据口径/前端外壳/管理后台/三表单）+ 超脑 Phase 1/2（核心/防呆/证据/控制台/扩展/模型）+ 用户版扩展计划」。

## 2. 差异规模【事实】

| 项 | 数量 |
|---|---|
| GitHub 相对本地 HEAD 改动的文件 | **89** |
| 本地未提交改动文件 | **1070** |
| **两者重叠（冲突面）** | **21** |
| GitHub 改动且本地干净（可安全应用） | **68** |

## 3. 冲突面清单（21 个）【事实】

### 3.1 `server/` 侧（8 个）

| 文件 | 本地未提交改动的来源 | GitHub 侧改动 |
|---|---|---|
| `server/app/main.py` | 服务器回灌（注册 `security_console_router`、删 SQLite 建目录分支、统计 `source` 改动态） | +127 行，无 `security_console`，仍保留 `sqlite:///` 分支 |
| `server/app/multitenant/payments.py` | 服务器回灌（支付宝 provider） | +20 行，无 alipay |
| `server/app/admin_static/admin.js` | 服务器回灌（安防指挥台 `security` view） | +71 行，无 `security-console` |
| `server/app/multitenant/api.py` | 服务器并行 Agent 改动 | +17 行 |
| `server/app/multitenant/auth.py` | 本地既有未提交改动 | +134 行 |
| `server/app/multitenant/wechat_pay.py` | 本地既有未提交改动 | +59 行 |
| `server/app/extended.py` | 本地既有未提交改动 | +122 行 |
| `server/app/admin_static/admin.css` | 本地既有未提交改动 | +21 行 |

### 3.2 `website/` 侧（13 个）

`website/index.html`、`website/login.html`、`website/styles.css`、`website/docs.html`、
`website/ecosystem.html`、`website/pro.html`、`website/account.html`、
`website/admin/finance.html`、`website/admin/guardian.html`、`website/admin/settings.html`、
`website/assets/ecosystem/ecosystem.css`、`website/assets/nav/nav.css`、`website/assets/nav/nav.js`

### 3.3 红线警示【红线】

Spec 明令禁改的资产中，下列落在冲突面内：

- `website/index.html` 的 `foot__cabin` 区块（页面底部雏菊与雏菊主题山间小屋）
- `website/assets/three/wall.js`（**本轮未出现在冲突面**，但合并前后都需确认未被波及）
- `docs/design/cabin-footer.patch`、`brand/`、官网三支宣传视频与开屏素材（不在冲突面）

`website/` 另有三棵门禁当前为红（`EVIDENCE_FRESH`、`check_website_platform_sync`、
`check_website_publish_surface` P1），合并官网文件会同时改动这三棵门禁的输入，必须同批收口。

## 4. 合并策略【计划】

### 4.1 为什么不能 `git merge`

1. 工作树有 1070 个未提交改动，冲突面 21 个文件里本地都有未提交改动，`git merge` 会拒绝或产生冲突；
2. 铁律禁止 `git checkout` / `restore` / `stash` / `reset`，无法先清空工作树再合并；
3. 冲突面含红线文件（`website/index.html` 的 `foot__cabin`），自动合并无法保证不误伤。

**结论：走编辑法三方合并** —— 取 GitHub 版内容（`git show 63f94810:<path>`，只读导出），
与本地版、服务器版逐文件比对后手工合并。

### 4.2 分批顺序

| 批次 | 范围 | 前置条件 |
|---|---|---|
| 1 | 68 个「GitHub 改且本地干净」文件 | 无冲突，可直接导出应用；应用后需重跑受影响门禁 |
| 2 | `server/` 侧 8 个冲突文件 | 逐个三方比对；`main.py` / `payments.py` / `admin.js` 需同时保留「服务器回灌能力」与「GitHub 新增能力」 |
| 3 | `website/` 侧 13 个冲突文件 | **必须**先确认 `foot__cabin` 未被改动；与三棵官网门禁同批收口 |
| 4 | 推送到服务器 | 批次 1（68 个文件）、批次 2（8 个文件）、批次 3（13 个文件）各自合并完成，且对应定向门禁绿；服务器仍有并行 Agent 改动时**不得推送** |

### 4.3 每个冲突文件的合并要求

- **能力不丢**：服务器回灌的 `security_console_router`、支付宝 provider、安防指挥台 view 必须保留。
- **能力不重**：GitHub 的 `superbrain/`、`extension/`、`site_info.py` 等新增能力必须完整接入。
- **不造双真相源**：同一语义（数据库后端判定、支付 provider 注册、路由注册）只保留一处。
- **红线不动**：`foot__cabin`、三支视频、`brand/`、`gui/src` 不得因合并被改写。

## 5. 服务器推送的硬前置【计划】

1. 批次 1–3 合并完成；
2. 定向门禁绿（`--server`、`--website`、`--core`、`--webui`）；
3. **服务器并行 Agent 已停手** —— 本轮实测服务器 `app/multitenant/api.py` 正在被改，
   在其未完成前推送会覆盖对方工作（部署技能 §2 明令「同步只做覆盖写，不做 `rsync --delete`」，
   但覆盖写同样会抹掉对方刚改的文件）；
4. 按部署技能 §3 先做差异核对、§4 先备份、§7 验收三连（`/api/health` 的 `status` 与 `db` 均 `ok`）。

## 6. 未核实项

| 项 | 状态 |
|---|---|
| GitHub `63f94810` 的 89 个文件是否已包含本地某些未提交改动的等价实现 | 【未核实】可能存在「两边各自实现了同一功能」，需逐文件确认 |
| 服务器并行 Agent 的改动范围是否超出 `app/multitenant/api.py` | 【未核实】本轮对账时该文件为 `CHANGED`，其余为一致 |
| `website/` 冲突文件里 `foot__cabin` 是否被 GitHub 侧改动 | 【未核实】**合并前必须逐段确认** |
| `63f94810` 是否已在其他机器上被验证过门禁 | 【未核实】 |
| 桌面端 / APP 是否需要随 `extension/` 一起重新打包 | 【未核实】用户要求全量重编，但依赖关系未核 |

## 7. 合并纪律

- 合并期间不 commit、不 push；撤销只用编辑法或 `git show HEAD:<path>` 手工比对。
- 禁用 `git add -A`（`.stepcode/`、`.code-security/`、`website/site-ds.css` 均未忽略）。

## 8. 执行进展（2026-12-09）

### 8.1 批次 1 已完成【事实】

用 `git show origin/muse-bridge:<path>` 只读导出落地 **64 个文件**（`APPLIED=64 SKIPPED_WEBSITE=4 FAILED=0`）：

- `extension/` 24 个文件（浏览器扩展，含 `package-lock.json` 213 KB）
- `server/app/superbrain/` 29 个文件（含 3 个 tests）
- `server/app/site_info.py`
- `server/` 侧 8 个 M 文件（`admin_ops` / `commerce/api` / `errors` / `gateway/secrets` / `gateway/store` / `guardian/agents` / `guardian/security_ops` / `guardian/selfcheck`）+ `server/.env.example`
- `scripts/check-website-claims.py`（**孤儿守卫，未接入 `--all`**，verify.sh 注释明写「官网宣称 21 / 实测 22，内容漂移，待改站」）
- 根级 `EXTENSION-USER-PLAN.md`、`EXTENSION-USER-SOLUTION.md`

定向验证：`server tests 1169 passed / SRV_EXIT=0`；`check-change-ownership.py` EXIT=0（登记 140 个文件：本路修复 120 / 他人改动未动 16 / 已读无问题 4）。

`website/` 下 4 个文件按计划跳过。

### 8.2 批次 2（server 侧 8 个冲突文件）的精确方案【计划】

`server/app/main.py` 是关键，实测两侧差异如下。

**必须保留的本地能力（GitHub `63f94810` 版已删除）**：

| 本地内容 | GitHub 版状态 | 丢失后果 |
|---|---|---|
| `_mcp_claim_cipher()` / `_mcp_email_sender()` | 已删除 | 官方 MCP 申请链路的密钥与发信断裂（Track H 五步闭环的「邮箱验证」与「自动发送 key」失效） |
| `migrate_official_mcp` / `migrate_stock_research` | 已删除 | 股票 MCP 与官方 MCP 的表不迁移 |
| `/api/health` 的 `SITE_REQUIRED_TABLES` 缺表检测（`schema_incomplete` 503） | 已删除 | 缺表时误报健康，Spec R 族的「不造假在线」被破坏 |
| `deploy_router` / `ops_router` / `security_console_router` / `github_router` / `admin_ops_router` / `admin_access_router` | 已删除 | 部署、运维、安防指挥台、GitHub App、管理后台路由消失 |

**必须叠加的 GitHub 新增**：imports（`site_info_router`、`superbrain_router`、`superbrain_version_router`、`superbrain_models_router`、`superbrain_alerts_router`、`superbrain_defense_router` + `set_superbrain_defense_engine`、`create_evidence_router`、`RequestTracingMiddleware`、`wechat_config_status`、`DefenseConfig` / `DefenseEngine`、`AuditLog`）、`app.state.superbrain` 初始化、`RequestTracingMiddleware` 注册、6 个 `include_router`。

**叠加时必须改造的硬编码**【红线】：

GitHub 版写死部署服务器路径：

```
audit_log_factory=lambda: AuditLog("/opt/marguerite-server/audit.db")
export_root="/opt/marguerite-server/evidence-exports"
```

这会同时撞两件事：① 硬编码门禁（基线 1121/1121 已满载）；② 本地 Windows 上路径不存在，server 启动即失败。
合并时必须改为 env 可覆盖（默认用 `ROOT` 相对路径），且新增魔数需先 prune 再 add。

### 8.3 结论【评估】

`63f94810` 是**基于较早 main.py 的改动**，它删除的本地能力属于 Track H 与生产健康检查的核心。
因此批次 2 只能以本地版为基底做**增量叠加**，**不得整体采用 GitHub 版**。
`payments.py`（本地有支付宝）与 `admin.js`（本地有安防指挥台）同理。

## 9. 收口纪律

- 每一批合并后在 `scripts/change-ownership.json` 逐条登记来源与证据。
- 完成声明唯一凭据：`bash scripts/verify.sh --clean --all` 全绿 + exit 0；`[SKIP]` 不计通过。
- 退出码不得经管道取：`> <log> 2>&1; echo NAME_EXIT=$?`。
