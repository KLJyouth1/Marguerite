# 企业协同：本地 SSH 与团队网关

> 状态：**手工接入已实现；官网权益/发券接口为下一阶段契约，尚未实现。**
> 适用范围：桌面端与 Web 控制台的「企业协同」页、远程网关连接、团队部署。
> 本文不把设计草案当成已交付能力；每条能力都标注了当前状态。

## 1. 两条路径

| 路径 | 工作负载在哪 | 当前状态 | 适用场景 |
|---|---|---|---|
| 本地 SSH | 本机引擎发起 SSH，目标主机执行 | 已实现（主机台账、探测、确认后执行） | 运维、部署、单机/内网 |
| 团队网关 | 团队主机上的 Marguerite 网关执行 | 已实现**手动接入**（地址 + 令牌 + 真实握手） | 多人共用一台团队主机 |
| 官网购买 → 自动开通 | 官网权益服务下发网关与令牌 | **未实现**，仅有下文契约草案 | 下一阶段 |

两条路径互不替代：切到团队网关不会删除、上传或改写本机 SSH 台账；切回本地后继续使用原台账与密钥。连接期间，SSH 命令由团队主机的 SSH 客户端执行，本机私钥不参与。

## 2. 已实现的客户端行为

入口：`企业协同` 页面 → `团队网关` 标签。

1. 输入 `https://team.example.com`、带子路径的 `https://team.example.com/gw`，或直接粘贴 `wss://team.example.com/ws`。
2. 点击「测试连接」，客户端依次执行：
   - `GET {base}/api/health`，只接受 2xx；
   - 建立 `{wsBase}/ws`，等待 `connect.challenge`；
   - 发送 `connect`（`minProtocol=3`、`maxProtocol=3`、`client.name="Marguerite-web"`、`auth.token`）；
   - 仅在收到 HelloOk（带 `protocol` 字段）后判定成功。
3. 测试成功后「保存并切换」才可用：
   - 网关地址写入 `localStorage["marguerite.wsUrl"]`；
   - 访问令牌只写入 `sessionStorage["marguerite.wsToken"]`，不落盘、不写项目文件；
   - 清除 `sessionStorage["marguerite.cachedAuth"]`，避免沿用旧身份；
   - 跳转 `/control/chat`，整个控制台的 RPC（对话、文件、终端、SSH 台账）指向团队网关。
4. 「回到本地」删除上述连接键并重载；团队主机上的文件与任务不受影响。

失败会按层报告：健康检查 HTTP 状态、网络/证书/CORS、WS 未转发、令牌被拒、Origin 白名单、8 秒超时。不会把「网页能打开」当成「RPC 可用」。

## 3. 团队网关的部署要求

- 与桌面端同版本的 Marguerite 网关，监听回环或内网地址；
- 反向代理必须同时转发 `/api/*` 与 `/ws`（WebSocket Upgrade），并保持长连接；
- 生产必须使用 HTTPS/WSS；证书需被客户端信任；
- 网关启用令牌校验，并把控制台来源加入 Origin 白名单；
- 团队主机负责模型密钥、文件、终端与 SSH 私钥；客户端只持有短期访问令牌；
- 建议为每位成员签发独立令牌，支持吊销与轮换，不使用共享长期令牌。

## 4. 官网购买 → 权益 API 契约（草案，未实现）

> 以下为建议接口，当前代码**没有**这些端点，也没有自动发券流程。
> 实现前不得在 UI 或营销材料中宣称「购买后自动接入」。

### 4.1 购买与权益

`POST /api/entitlements`（官网服务端调用，需服务间签名）

```json
{
  "orderId": "ord_...",
  "plan": "team",
  "seats": 20,
  "teamDomain": "team.example.com",
  "contact": "admin@example.com"
}
```

返回：

```json
{
  "entitlementId": "ent_...",
  "status": "active",
  "seats": 20,
  "expiresAt": "2027-11-21T00:00:00Z"
}
```

### 4.2 创建网关与一次性令牌

`POST /api/entitlements/{entitlementId}/gateways`

```json
{ "region": "cn-east", "label": "prod-team" }
```

返回：

```json
{
  "gatewayId": "gw_...",
  "url": "https://team.example.com/gw",
  "token": "one-time-token",
  "expiresAt": "2026-11-21T18:00:00Z"
}
```

- `token` 只在创建响应中出现一次，服务端只存哈希；
- 客户端把令牌放入 `sessionStorage`，刷新页面后需要重新获取或由管理员重新下发；
- 轮换：`POST /api/entitlements/{id}/gateways/{gatewayId}/rotate-token`；
- 吊销：`DELETE /api/entitlements/{id}/gateways/{gatewayId}`，网关应立即拒绝旧令牌的新握手；
- 查询：`GET /api/entitlements/{id}`，返回席位、到期时间、网关列表与在线成员数。

### 4.3 错误语义

| HTTP | 语义 | 客户端处理 |
|---|---|---|
| 401 | 令牌无效/过期 | 提示重新获取，不自动重试 |
| 403 | 权益过期或 Origin 不允许 | 展示到期时间/域名，不降级为本地成功 |
| 409 | 网关已存在 | 返回现有网关，不重复发券 |
| 429 | 限流 | 按 `Retry-After` 退避 |

## 5. 协作能力边界

- 当前已实现：远程网关连接、真实握手校验、本地 SSH 台账保留、连接/断开。
- 当前未实现：官网权益自动开通、成员管理 UI、在线状态/多人光标、CRDT 文档协作的 Web 界面。
- 后端存在 `core/src/collab/{crdt,presence}.rs`，但它们当前只服务 TUI/本地协同，**没有**接入本页；不要把本页当作多人实时编辑已完成。

## 6. 验收清单

- [ ] 输入非法协议 → 显示「请输入有效的 http(s):// 或 ws(s):// 地址」，不发请求。
- [ ] 健康检查 404/500 → 显示 HTTP 状态，不进入 WS 测试。
- [ ] 令牌错误 → WS 握手被拒并显示拒绝原因。
- [ ] 令牌正确 → 显示「连接成功」与耗时。
- [ ] 本机地址 → 可测试，但「保存并切换」禁用。
- [ ] 切换后 `/control/chat` 的对话、文件、终端均走团队网关。
- [ ] 「回到本地」后本机 SSH 台账恢复，团队主机文件未被删除。
- [ ] `sessionStorage` 中只在连接期间存在令牌；项目目录无令牌副本。
