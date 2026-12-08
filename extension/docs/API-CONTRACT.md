# 超脑扩展 ↔ 后端接口约定（对接说明）

> 扩展只调 `https://marguerite.gxggm.com/api/superbrain/*`（见 `lib/api.ts` 的 `API_BASE`）。
> 下表是扩展侧期望的接口形状，依据 design.md §4 B2 / §5.2 / §6。
> **最终形状以 Phase 1 服务端一路的落点为准**；扩展侧已做容错：
> 任一接口 404 / 非 2xx / 响应无法解析时，对应区域显示“未接通”，不编造状态，
> 仅 `/status` 失败时整体标记未接通（其余接口失败时保留上次缓存）。

## 认证

- 优先复用管理台已登录的 owner/管理员会话：`fetch(..., { credentials: 'include' })`，扩展不申请 `cookies` 权限、不读 cookie。
- 若后端要求短期 API token：token 由管理台发放，扩展只放 `chrome.storage.session`（随浏览器会话失效），
  请求头 `Authorization: Bearer <token>`。token 发放接口由后端一路定义（扩展侧只消费，不定义）。
- 扩展的 token 只能调超脑接口，不能调用户/财务/支付接口（design.md §5.1 RBAC）。
- 管理台可一键吊销扩展 token；扩展卸载即失效。

## 扩展期望的接口

| 方法与路径 | 用途 | 成功响应（期望形状） |
|---|---|---|
| `GET /api/superbrain/status` | 心跳：整体健康 + 探针结果 + kill-switch 状态 | `{ overall: "ok"\|"degraded"\|"down", probes: [{ name, status, detail?, checkedAt? }], killSwitchOn: boolean, updatedAt: string, version?: string }` |
| `GET /api/superbrain/alerts?unreadOnly=1` | 未读告警列表 | `{ alerts: [{ id, severity: "critical"\|"warning"\|"info", title, summary, createdAt, rootCause?, dedupKey? }] }` |
| `GET /api/superbrain/approvals` | 审批队列（含修复草稿，`kind="fix"`） | `{ items: [{ id, kind: "maintenance"\|"config"\|"waf-rule"\|"key-rotation"\|"fix"\|"other", title, summary, proposedAt, risk?, diff?, expectedEffect? }] }` |
| `GET /api/superbrain/timeline?limit=50` | 健康时间线 | `{ events: [{ id, at, kind, title, detail? }] }` |
| `GET /api/superbrain/audit?limit=100` | 服务端审计事件（只读展示） | `{ events: [...] }`（扩展侧目前只展示本地审计记录；服务端审计页由管理台展示） |
| `POST /api/superbrain/approvals/{id}/approve` | 批准审批项 | `{ ok: true }` |
| `POST /api/superbrain/approvals/{id}/reject` | 驳回审批项 | `{ ok: true }`，body `{ reason?: string }` |
| `POST /api/superbrain/actions/{id}/trigger` | 触发已批准的维护动作（日志轮转/重启等） | `{ ok: true }` |
| `POST /api/superbrain/fixes/{id}/approve` | 批准修复草稿（仅批准，后端执行） | `{ ok: true }` |
| `POST /api/superbrain/kill-switch` | 开/关 kill-switch | `{ ok: true }`，body `{ enabled: boolean }` |
| `POST /api/superbrain/audit` | 扩展动作记服务端审计事件 | `{ ok: true }`，body `{ actor: "extension", deviceId, action, target, detail? }` |

说明：

- 修复草稿的 `diff` 为统一 diff 文本；`expectedEffect` 说明预期效果；扩展只展示、不执行。
- 审批门（design.md §6）：观察/诊断/起草修复自动；封禁 ≤1 小时自动+留痕；日志轮转/清理/重启需 owner 审批或预批准维护窗口；
  配置变更/WAF 规则/密钥轮换审批+影子验证；删数据/退款/对外发布禁止自动——扩展不提供这些入口。
- 401/403 时扩展提示“未登录或无权访问（请先在管理台登录 owner/管理员账号）”；404 时提示“超脑接口未部署，后端 Phase 1 尚未接通”。

## 管理台供管理员下载 zip 的后端端点（对接说明，后端是另一路在做）

> 本节只写对接说明，不编造后端接口。扩展侧不实现、不调用该端点。

- 需求（Noah 已定）：所有管理员可从管理台后台获取扩展 zip；分发为自托管 zip，开发者模式加载，不上 Chrome Web Store。
- 期望后端一路提供（建议，具体路径由后端定）：
  1. 一个管理员可见的下载入口，例如管理台“超脑”分区内的“下载扩展”按钮，指向一个受限下载端点
     （仅 owner/管理员可访问，返回最新发布的 zip + `SHA-256` 校验值 + 版本号）。
  2. 发布流程：扩展发布者（见 `DISTRIBUTION.md`）把 `marguerite-superbrain-extension-<版本>.zip` 与
     `SHA256SUMS.txt` 交给后端一路或直接放到服务器指定目录；后端只做托管与鉴权，不改 zip 内容。
  3. 版本号来源：以扩展 `package.json` / `wxt.config.ts` 的 `version` 为准；每次发布递增，
     并在管理台展示当前版本与哈希清单，管理员下载后可自行核对。
- 在后端端点就绪前，管理员通过本仓库的 `DISTRIBUTION.md` 手动分发 zip（见发布哈希清单一节）。
