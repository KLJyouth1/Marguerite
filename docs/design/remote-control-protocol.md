# Marguerite 客户端远程控制：协议契约（设计定稿）

- 日期：2026-11-03
- 状态：接口设计定稿（D1–D9 已由主控确认），未实现、未注册、未修改 `core/src`
- 安全前提与“能用/不能用/风险”结论：见 `docs/design/remote-control-threat-model.md` §0；本文方法名均不代表当前运行实例支持。
- 机器可读契约：`docs/design/remote-control-protocol.schema.json`（只覆盖五条业务请求，不是实现声明）。

## 1. 协议定位与编号

### 1.1 与现有 RPC 的关系

沿用当前网关的 WebSocket `req/res/event` 帧、字符串 `id`、字符串 `method`、`params`、成功 `payload`、结构化 `error`、连接级递增 `seq`，以及 `retryable/retry_after_ms` 错误语义。**不新增数字 opcode**；可读、可对账的方法名就是方法编号。

| 编号层 | 定稿值 | 说明 |
|---|---|---|
| 现有 WebSocket RPC | `protocol = 3` | 沿用握手与帧形状；本协议不要求修改现有版本号 |
| 远程安全协议 | `remote.version = 1` | 独立版本，覆盖签名、设备、会话、权限与业务方法；不兼容时 fail-closed |
| 方法 ID | `remote.task.submit` 等 | 与当前 `chat.send`、`task.receipt` 风格一致；不占用 `devices.*`，后者已是 Home Assistant 设备总线 |
| 请求 ID | UUIDv7 字符串，同时作为外层 `id` | 每次新请求唯一；重试必须换新 request ID |
| 幂等键 | UUID 字符串，16–128 字符 | 同一逻辑操作的重试/断线对账保持不变 |
| 防重放序号 | `uint64`，每会话从 1 递增 | 与现有 WebSocket 出站事件 `seq` 是不同序号域 |

### 1.2 两个入口，两个权限域

1. **本地管理面**：继续走 `127.0.0.1` 网关，仅本地 owner 可调用 `remote.pair.begin`、`remote.devices.list`、`remote.device.revoke`、`remote.status`。
2. **远程业务面**：独立 LAN TLS WebSocket 监听器，仅暴露本文五条业务方法和会话握手；不暴露本地管理面，不托管 Web UI，不做任意 RPC 转发。

远程监听器 `connect` 可复用现有帧形状，但 `auth.token` 只接受远程 session token，不接受本地 `gateway-token`。HelloOk 必须返回 `principal:{kind:"remote",isOwner:false,deviceId}`，`features.methods/events` 只含远程白名单。

## 2. 会话建立与通用信封

### 2.1 配对后会话握手

| 步骤 | 消息与关键字段 | 结果 |
|---|---|---|
| 1. 打开会话 | `remote.session.open`：`hostId/deviceId/keyId/deviceEpoch/clientNonce/requestedScopes/issuedAt/expiresAt/signature` | 验证设备状态、Ed25519 签名、时间和 scopes；不接受远程自增权限 |
| 2. 会话响应 | `sessionId/sessionToken/grantedScopes/serverTime/expiresAt/idleExpiresAt/seqStart=1` | token 为 256 bit opaque random，仅本次响应返回；宿主存哈希与设备/epoch 绑定 |
| 3. WebSocket connect | 现有 `connect` 帧，`auth.token=<sessionToken>`，`client.deviceId` | token 查找 + 设备状态 + epoch 校验，失败统一 `UNAUTHORIZED`/`DEVICE_REVOKED` |
| 4. 业务请求 | 下述签名信封 | 每请求重新校验会话、设备、epoch、scope、nonce、seq、时间与签名 |

`remote.session.open` 的 `clientNonce` 在 60 秒内充当会话创建幂等键：相同设备与 nonce 返回同一会话，不重复建会话；不同参数返回 `IDEMPOTENCY_CONFLICT`。session token 不是长期凭据，最长 8 小时、空闲 30 分钟、宿主重启或设备吊销即失效。

### 2.2 五条业务请求的公共形状

```json
{
  "type": "req",
  "id": "019a4e3c-6f7d-7b5e-9a5f-0d45d9e0a001",
  "method": "remote.task.status",
  "params": {
    "remote": {
      "version": 1,
      "hostId": "host_01J...",
      "sessionId": "019a4e3c-0000-7000-8000-000000000001",
      "deviceId": "device_01J...",
      "keyId": "ed25519:01J...",
      "deviceEpoch": 1,
      "seq": 42,
      "nonce": "base64url-128-bit",
      "issuedAt": "2026-11-03T08:00:00Z",
      "expiresAt": "2026-11-03T08:00:30Z",
      "idempotencyKey": "019a4e3c-0000-7000-8000-000000000002",
      "signature": "base64url-ed25519-signature"
    },
    "input": {}
  }
}
```

### 2.3 公共字段

| 字段 | 类型/约束 | 语义 |
|---|---|---|
| 外层 `id` | UUIDv7 | 请求关联 ID；每次传输尝试均不同，包含在签名内 |
| `remote.version` | 常量 `1` | 远程安全协议版本 |
| `hostId/sessionId/deviceId/keyId` | 字符串 | 防跨宿主、跨会话、跨设备与跨密钥重放 |
| `deviceEpoch` | `uint64 >= 1` | 必须等于宿主当前设备 epoch；吊销递增后旧请求/旧 worker 失败 |
| `seq` | `uint64 >= 1` | 会话内单调分配；宿主以 128 位滑动窗口去重 |
| `nonce` | base64url，解码 16 字节 | 每请求随机；会话内至少缓存 10 分钟 |
| `issuedAt/expiresAt` | RFC 3339 UTC，秒精度可带毫秒 | 时钟偏差 ±120 秒；TTL 1–30 秒；过期拒绝 |
| `idempotencyKey` | 16–128 字符，推荐 UUID | 同一逻辑操作跨重试保持稳定；所有方法必填，读方法另有自然幂等语义 |
| `signature` | base64url Ed25519 | 对下述规范化签名原文签名 |
| `input` | 方法特定对象 | 未知字段拒绝，禁止把任意本地 RPC 的 `method/params` 塞入其中 |

签名原文为 UTF-8 的：

`"MARGUERITE/REMOTE/v1/REQUEST\0" || JCS(signing_input)`

`signing_input = {version,hostId,sessionId,deviceId,keyId,deviceEpoch,requestId,method,seq,nonce,issuedAt,expiresAt,idempotencyKey,inputSha256}`，其中 `inputSha256 = lowercase_hex(SHA-256(JCS(input)))`。JCS 指 RFC 8785；签名前拒绝重复键、未知字段、非有限数字和超限帧。

### 2.4 响应形状

成功沿用当前 RPC：

```json
{"type":"res","id":"<request-id>","ok":true,"payload":{}}
```

失败沿用当前 `RpcError`：

```json
{
  "type":"res",
  "id":"<request-id>",
  "ok":false,
  "error":{
    "code":"RATE_LIMITED",
    "message":"remote request rate exceeded",
    "retryable":true,
    "retry_after_ms":1000,
    "details":{"scope":"device"}
  }
}
```

错误信息不得包含签名原文、token、私钥、完整任务正文或本机敏感路径。下表“客户端超时”指等待 RPC 接收/查询响应的时间，不是任务最大运行时间；超时后用相同幂等键、全新 request ID/nonce/seq/time 重试，并先对账原操作状态。

## 3. 业务指令表

| 方法 | 用途 | 默认 scope | 幂等键 | 客户端超时 |
|---|---|---|---|---:|
| `remote.task.submit` | 下发异步任务 | `task.submit.readonly`；写任务另需 `task.submit.workspace` + 本地确认 | 必填；跨重试/断线重发保持不变；宿主持久化 24h | 15s，仅等待接收 |
| `remote.task.status` | 查询本人任务状态 | `status.read` | 公共键必填用于防重放；自然幂等键为 `taskId` | 5s |
| `remote.task.cancel` | 取消本人任务 | `task.cancel.own` | 必填；同一 `taskId` 的取消重试保持不变；宿主持久化 24h | 10s，仅等待取消请求登记 |
| `remote.task.result` | 分页拉取本人任务结果 | `result.read.own` | 公共键必填；自然幂等键为 `taskId + cursor + maxBytes` | 10s/页 |
| `remote.notifications.subscribe` | 订阅/恢复本人通知 | `notify.subscribe.own` | 公共键 + 相同 topics/afterCursor 标识同一逻辑订阅 | 5s；之后由连接保活 |

### 3.1 `remote.task.submit`：下发任务

**请求 `input`**

| 字段 | 必填 | 类型/约束 | 说明 |
|---|---|---|---|
| `task` | 是 | 1–32,000 字符，且 UTF-8 编码后不超过 32 KiB | 用户任务正文；按不可信输入处理，不能改变安全策略 |
| `workspaceId` | 是 | 已注册工作区 ID | 禁止传任意本机路径、`..`、UNC 或 URL；宿主重新解析并校验 |
| `executionClass` | 是 | `read_only` / `workspace_write` | 默认配对仅允许前者；后者必须本地二次确认 |
| `clientIntentId` | 是 | UUID | 用于离线队列和 UI 对账；不代替幂等键 |
| `sessionKey` | 否 | 既有会话 key | 省略则创建远程来源的新会话；不得借此读取他人历史 |

**成功 `payload`**

| 字段 | 类型 | 说明 |
|---|---|---|
| `taskId` | 字符串 | 宿主生成；后续查询/取消/结果的唯一句柄 |
| `status` | `pending_local_confirmation` / `queued` / `running` | 返回 queued 不代表任务已完成 |
| `acceptedAt` | RFC 3339 | 宿主接收时间 |
| `deduplicated` | boolean | 命中既有幂等记录时为 true，返回原 `taskId` 和当前状态 |
| `confirmation` | object/null | `{required,confirmationId,expiresAt}`；默认确认窗口 120 秒，远程无 approve 方法 |
| `ownerDeviceId` | 字符串 | 必须等于签名设备；用于后续所有权约束 |

**专门错误**

| 错误码 | 条件 | 可重试 |
|---|---|---|
| `FORBIDDEN` | 无相应 scope、请求写任务但未获授权、跨工作区 | 否 |
| `WORKSPACE_NOT_FOUND` | 工作区 ID 未注册或不允许远程使用 | 否 |
| `CONFIRMATION_TIMEOUT` | 120 秒内未本地确认 | 否，需用户重新提交 |
| `IDEMPOTENCY_CONFLICT` | 同幂等键但 `inputSha256` 不同 | 否 |
| `QUEUE_FULL` / `RATE_LIMITED` | 队列或设备限额已满 | 是，按 `retry_after_ms` |
| `PAYLOAD_TOO_LARGE` / `INVALID_REQUEST` | 正文、字段或帧超限/非法 | 否 |

相同幂等键的重复提交不新建任务。断线后若结果未知，用原幂等键重发 submit 进行对账；不得假设未执行。首次尝试 24 小时后仍无法对账的意图过期，禁止继续重用该键。`workspace_write` 的 pending 仅是“已登记意图”，本地批准前不得产生任何写副作用。

### 3.2 `remote.task.status`：查询状态

**请求 `input`**：`{ "taskId": string }`，无其他字段。

**成功 `payload`**

| 字段 | 类型 | 说明 |
|---|---|---|
| `taskId/status` | string / enum | 状态见 §5；未知任务与他人任务统一 `NOT_FOUND`，避免枚举 |
| `ownerDeviceId` | string | 供客户端核对归属，不泄漏其他设备任务 |
| `createdAt/updatedAt/startedAt/endedAt` | RFC 3339/null | 真实时间戳，未发生为 null |
| `progress` | number/null | 0–1；没有可靠进度时为 null，禁止伪造百分比 |
| `resultAvailable` | boolean | 是否可调用 result |
| `confirmation` | object/null | 待确认 ID 与过期时间，不含本地审批秘密 |
| `error` | object/null | 仅脱敏 `{code,message,retryable}` |

**专门错误**：`NOT_FOUND`（不存在或不属于本设备）、`FORBIDDEN`（无 scope）、`SESSION_EXPIRED`（重新开会话）。只读查询可安全重试，不制造任务副作用。

### 3.3 `remote.task.cancel`：取消任务

**请求 `input`**

| 字段 | 必填 | 约束 |
|---|---|---|
| `taskId` | 是 | 只能是本设备拥有的任务 |
| `reason` | 否 | 0–500 字符；只作审计/展示，不解释为 shell 或新指令 |

**成功 `payload`**：`{taskId,status,cancellationRequestedAt,deduplicated,alreadyTerminal}`。

- 非终态返回 `cancelling`，传播到实际执行 worker；完成后另发状态通知。
- 已终态返回真实终态、`alreadyTerminal=true`，不伪造 `cancelled`。
- 幂等重放返回原取消请求对应的任务和当前状态，不重复注入取消原因。

**专门错误**：`NOT_FOUND`（他人任务也用它）、`TASK_NOT_CANCELLABLE`（已处于不可中断阶段，details 给真实状态）、`IDEMPOTENCY_CONFLICT`、`FORBIDDEN`。取消超时不代表未取消，必须调用 status 对账。

### 3.4 `remote.task.result`：拉取结果

**请求 `input`**

| 字段 | 必填 | 约束 |
|---|---|---|
| `taskId` | 是 | 本设备任务 |
| `cursor` | 否 | 上一页返回的 opaque cursor；首页省略；宿主验证完整性与任务绑定 |
| `maxBytes` | 否 | 默认 262,144，最大 1,048,576；超过即 `PAYLOAD_TOO_LARGE` |

**成功 `payload`**

| 字段 | 类型 | 说明 |
|---|---|---|
| `taskId/status` | string / enum | 结果对应的任务快照状态 |
| `summary` | string | 脱敏结果摘要；不得包含凭据或任意本机路径 |
| `chunks` | array | `[{kind:"text"|"json",text:string}]`；按 maxBytes 截断在 UTF-8/结构边界 |
| `artifacts` | array | 仅登记产物 `[{artifactId,name,mediaType,sizeBytes,sha256}]`，name 为清理后的显示名，不是可读取路径 |
| `nextCursor` | string/null | 有更多内容为 opaque cursor，否则 null |
| `snapshotHash` | string | 结果 manifest 的 SHA-256，供分页一致性校验 |
| `redacted` | boolean | 发生过秘密/路径脱敏时必须为 true |

**专门错误**：`NOT_FOUND`、`RESULT_NOT_READY`（可重试）、`RESULT_EXPIRED`（不可重试）、`INVALID_CURSOR`、`PAYLOAD_TOO_LARGE`。本方法不提供任意文件读取；大二进制下载、跨设备产物共享不在第一阶段。

### 3.5 `remote.notifications.subscribe`：订阅通知

**请求 `input`**

| 字段 | 必填 | 约束 |
|---|---|---|
| `topics` | 是 | 非空子集：`task.status`、`task.result`、`confirmation.required` |
| `taskIds` | 否 | 最多 100 个本设备任务；省略表示本设备全部任务 |
| `afterCursor` | 否 | 上次最后处理的通知 cursor；用于补发，不是 WebSocket 外层 seq |

**成功 `payload`**：`{subscriptionId,topics,resumeCursor,replayGap,expiresAt}`。`replayGap=true` 表示补发缓冲区已缺段，客户端必须重新调用 status/result，不能把通知流当完整账本。

**事件帧**沿用 `{type:"event",event,payload,seq}`；`seq` 仍是连接级连续性检查，业务补发使用 `payload.cursor`：

| event | payload 关键字段 | 内容限制 |
|---|---|---|
| `remote.task.status` | `subscriptionId,cursor,eventId,taskId,status,occurredAt` | 不含任务正文 |
| `remote.task.result` | `subscriptionId,cursor,eventId,taskId,resultAvailable,snapshotHash` | 不含结果全文，客户端显式拉取 |
| `remote.confirmation.required` | `subscriptionId,cursor,eventId,taskId,confirmationId,expiresAt` | 只通知等待本地确认，远程不能批准 |
| `remote.session.revoked` | `eventId,deviceId,revokedAt` | 随后关闭连接；下线的权威依据仍是 token/epoch 拒绝 |

每设备补发缓冲最多 1,000 条或 24 小时（先到者为准）。`replayGap`、慢消费者断连和通知丢失都必须触发快照重同步，不能假造连续状态。

**专门错误**：`INVALID_REQUEST`（未知 topic）、`NOT_FOUND`（taskIds 含他人任务时统一拒绝且不泄漏归属）、`SUBSCRIPTION_LIMIT`、`RESYNC_REQUIRED`。订阅过期只结束订阅，不吊销设备。

## 4. 公共错误码

| 错误码 | 含义与客户端动作 | retryable |
|---|---|---|
| `UNAUTHORIZED` | token/签名/设备认证失败；重新认证，不自动反复尝试 | false |
| `DEVICE_REVOKED` | 设备已解绑；清除本地会话，保留审计，不自动复用旧配对 | false |
| `SESSION_EXPIRED` | 会话过期/宿主重启；重新 `session.open`，再对账原幂等键 | false（先重建会话） |
| `EPOCH_CONFLICT` | 请求 deviceEpoch 落后；停止在途请求并重新认证 | false |
| `FORBIDDEN` | 方法、scope、执行类别或工具权限不足；不得自行提权 | false |
| `REPLAY_DETECTED` / `SEQUENCE_REUSED` | nonce/seq 重放；丢弃并检查客户端状态 | false |
| `CLOCK_SKEW` | 超过 ±120 秒；先校时，不扩大窗口 | false |
| `STALE_REQUEST` | 已过 expiresAt；重新确认后生成新帧 | false |
| `IDEMPOTENCY_CONFLICT` | 同键不同输入；停止自动重试并显示冲突 | false |
| `INVALID_REQUEST` | schema、字段或方法错误 | false |
| `NOT_FOUND` | 资源不存在或不可见，合并响应避免枚举 | false |
| `RATE_LIMITED` / `QUEUE_FULL` / `SUBSCRIPTION_LIMIT` | 按 `retry_after_ms` 退避，有上限 | true |
| `PAYLOAD_TOO_LARGE` | 减小正文/分页；禁止自动拆成旁路通道 | false |
| `TIMEOUT` | 结果未知；先按幂等键/status 对账 | true |
| `ABORTED` / `CANCELLED` | 用户或上游取消；不得自动重放副作用 | false |
| `AUDIT_UNAVAILABLE` | 审计无法追加；远程写指令 fail-closed | true（仅基础设施恢复后） |
| `INTERNAL_ERROR` | 脱敏内部失败；关联本地 auditId | false，除非服务端显式标记 |

## 5. 任务与设备状态机

### 5.1 设备/会话状态

```text
未配对
  │ 本地 remote.pair.begin（120 秒、一次性）
  ▼
配对中 ── 失败/超时/取消/锁定 ──► 未配对（无可用授权记录）
  │ 高熵秘密 + 签名 transcript + 双端 SAS + 宿主确认
  ▼
已授权（持久化设备公钥、scopes、deviceEpoch=1）
  │ remote.session.open 成功
  ▼
会话中（短期 token + 每请求签名 + seq/nonce）
  │ token 过期/空闲/宿主重启                 │ 本地一键解绑
  ▼                                         ▼
已授权（可重新开会话）                     已吊销
  │                                         ├─ 先持久化 revokedAt + epoch+1
  │                                         ├─ 删除会话/token 缓存并断连
  │                                         ├─ 取消订阅、排队与运行任务
  │                                         └─ 旧签名/旧 token/旧 worker 全拒绝
  ▼
本地修改 scopes/轮换密钥（使旧会话失效，可回到“会话中”）

已吊销 ── 只有重新完整配对才能回到已授权；没有远程恢复边。
```

配对中不是授权状态；已授权不等于有活动会话；断线只回到已授权，不等于吊销。任何状态都可被本地 owner 直接吊销，吊销优先级高于其他转换。

### 5.2 任务状态

```text
（提交）──► pending_local_confirmation ──批准──► queued ──► running ──► succeeded
                    │ 拒绝/超时                  │           │  └─────► failed
                    ▼                            ▼           ▼
              rejected / expired             cancelling ──► cancelled

read_only 且无需确认：submit ──► queued。
```

所有终态为 `succeeded/failed/cancelled/rejected/expired`。`cancelling` 不是终态；取消失败必须返回真实后续状态，不得为了提高“取消成功率”改写状态。

## 6. 本地管理与配对方法（非远程白名单）

这些方法只用于说明状态机与管理边界，**不得在远程监听器暴露**：

| 方法 | 调用者 | 最小输入/输出 | 幂等与超时 |
|---|---|---|---|
| `remote.pair.begin` | 本地 owner | `{deviceLabelHint?}` → `{pairingId,qrPayload,manualCode,sas,expiresAt}` | 每次生成新 attempt；120 秒自动过期；重复调用作废旧 attempt |
| `remote.pair.confirm` | 本地 owner | `{pairingId,sasConfirmed:true}` → `{deviceId,publicKeyFingerprint,grantedScopes}` | 同 pairingId 重复确认返回同设备；5 秒 |
| `remote.session.open` | 已配对设备，仅远程会话入口 | 见 §2.1 | `clientNonce` 60 秒幂等；10 秒 |
| `remote.devices.list` | 本地 owner | `{}` → 设备指纹、scopes、时间、会话数、状态 | 只读自然幂等；5 秒 |
| `remote.device.revoke` | 本地 owner | `{deviceId,expectedDeviceEpoch}` → `{revokedAt,deviceEpoch,sessionsClosed}` | 以 deviceId 幂等；先持久化再返回；10 秒 |
| `remote.status` | 本地 owner | `{}` → `{enabled,bindAddress,pairedDevices,activeSessions}` | 只读；5 秒；不返回 token/私钥 |

未来本地 UI 的设备列表和一键解绑走这里；远程端没有 `remote.device.revoke`、`remote.pair.confirm` 或 audit/config 方法。

## 7. 未来代码落点（只记录接缝，不改代码）

现有 `core/src/gateway/devices.rs` 已承担 Home Assistant `devices.*`，因此远程控制不复用该模块或命名空间。建议未来按以下边界落地：

| 未来文件/位置 | 职责 | 本轮状态 |
|---|---|---|
| `core/src/remote_control/mod.rs` | 领域入口、受限 principal 与 capability 定义 | 未创建 |
| `core/src/remote_control/protocol.rs` | v1 信封、JCS 签名输入、schema 验证、防重放 | 未创建 |
| `core/src/remote_control/pairing.rs` | 一次性配对、SAS、设备台账、epoch | 未创建 |
| `core/src/remote_control/session.rs` | opaque token 哈希、会话生命周期、立即吊销 | 未创建 |
| `core/src/remote_control/transport.rs` | 独立 LAN TLS WebSocket 监听器；未来盲中继适配 | 未创建 |
| `core/src/remote_control/tasks.rs` | 五条业务方法的受限任务适配，所有权与幂等 | 未创建 |
| `core/src/remote_control/audit.rs` | 追加审计、哈希链、限额与 fail-closed | 未创建 |
| `core/src/gateway/remote_control.rs` | 仅本地 owner 管理 RPC 薄适配器 | 未创建 |
| `core/src/gateway/methods.rs` | 未来注册本地管理 dispatch；远程业务由独立受限 dispatch，不开任意转发 | 未修改 |
| `core/src/gateway/protocol.rs` | 未来登记实际实现的本地管理方法/事件和契约守卫 | 未修改 |
| `core/src/gateway/events.rs` | 未来登记本地设备变化事件；远程通知由远程监听器过滤后发送 | 未修改 |
| `webui` 设备管理设置 | 本地配对、设备列表、吊销、远程开关 | 未设计页面、未修改 |

真正实现时必须同步实现、dispatch、能力清单、代理白名单、前后端类型、事件清单和契约测试；不得先把本文方法名加入 `SUPPORTED_METHODS` 造成“目录宣称已支持”。当前文档不是运行时 capability catalog。

## 8. 已定结论（D1–D9）

D1–D9 已由主控拍板，以下内容是实现必须遵守的设计约束，不再作为待选项。

| 已定结论 | 理由 | 代价 |
|---|---|---|
| **D1：一期仅 LAN，中继另立阶段。** | 远控是唯一能把外部指令送进本机的通道，先用物理可达范围作为第一道栅栏。 | 不支持跨网。 |
| **D2：默认只读，写任务逐次本地确认。** | 配对不等于本机 owner；限制被盗合法设备可造成的副作用。 | 写任务不能无人值守。 |
| **D3：QR 为主 + 26 字符手工码 + 双端 SAS 回退。** | QR 的目的是让密钥不可猜，SAS 的目的是让本人用眼睛确认一次。 | 配对比单一短码多一步，双端确认不可跳过。 |
| **D4：会话 8h / 空闲 30min / 宿主重启重认证；配对记录长期有效直到吊销。** | 把“设备信任”与“会话授权”分成两个生命周期。 | 重启或长时间空闲后需用设备密钥重新建立会话。 |
| **D5：macOS 锁屏后暂停新会话，不因此降级密钥保护强度。** | 保持 `WhenUnlockedThisDeviceOnly`，不用可用性换更低密钥保护。 | 锁屏后不能新建远程会话。 |
| **D6：离线队列不自动补执行。** | 晚到指令等同来历不明指令。 | 离线意图必须重连对账并由用户重新确认。 |
| **D7：吊销同时取消该设备在跑任务，但只承诺 best-effort。** | 尽快缩小吊销后的副作用窗口，并如实暴露取消进度。 | 不可中断的工具可能晚停，吊销不等于瞬间止血。 |
| **D8：审计本地保留 180 天或 256 MiB，远程永无权清理。** | 兼顾追责与磁盘，保留策略只属于本地控制面。 | 达到任一上限后会在本地轮换旧记录。 |
| **D9：通知只推状态与 cursor，结果显式拉取；锁屏弹窗不得出现任务内容。** | 避免通知中转和锁屏界面泄漏任务内容。 | 查看结果需要多一次显式请求。 |

## 9. 固定边界与面向用户文案

### 9.1 固定边界（不得软化）

**设计只能限损与追责，不能抵御已控制宿主 OS 的攻击者。** 明确挡不住以下四类：

1. 被盗已解锁设备；
2. 用户被社工后亲自确认恶意任务；
3. 同用户恶意进程；
4. 流量元数据与 DoS。

### 9.2 面向用户的固定文案

> 吊销同时取消该设备在跑任务，但只承诺 best-effort——吊销不等于瞬间止血。

通知的产品文案和锁屏展示只能呈现状态与 cursor；**锁屏弹窗不得出现任务内容**。

## 10. 落地前必须先拿到的 3 个外部条件

本节是外部条件清单，不代表这些条件已经在本轮取得。

### C1. 证书生成与指纹固定工具链

**怎么验证它成立：**在目标 Windows、macOS 和实际客户端 TLS 库上生成测试自签证书，对 DER 证书计算 SHA-256 指纹并完成 TLS 1.3 握手。必须取得三类证据：匹配指纹握手成功；指纹变更一个 bit 后握手失败；失败路径没有自动 TOFU 或跳过校验回退。记录 TLS/证书库版本、测试证书指纹和握手日志。任何目标平台缺少其中一项，都不得在该平台开启远控。

### C2. Windows CNG/TPM 与 DPAPI 回退在目标机器上的真实可用性

**怎么验证它成立：**在每种目标 Windows 版本和硬件上采集 `Get-Tpm`、CNG provider 与算法支持清单；创建非导出测试键，验证签名/验签、重启后继续使用以及导出被拒绝。若平台不支持非导出 Ed25519，不得静默换算法，必须验证既定的 DPAPI CurrentUser 加密 blob 回退：同用户重启后可解、其他 OS 用户不可解、日志无明文。逐台记录“CNG/TPM 可用”或“DPAPI 回退可用”；两者都未通过的目标机不得启用远控。

### C3. 未来中继域名、备案与部署合规结论（只阻断中继阶段）

**怎么验证它成立：**由实际部署地区的运维/合规负责人给出书面结论，列明中继部署区域、云厂商和域名是否要求 ICP 备案或其他登记；需要备案时，在相应官方查询入口核对主体与域名状态，并验证 DNS、TLS 证书、隐私数据流向和滥用联系人均已就绪。一期仅 LAN 时本项记录为“不适用”，不阻断 LAN；没有取得书面结论前不得上线公网中继。

## 11. 验证状态

本小节只记录文档与 Schema 验证，不是实现验证，也不代表上述外部条件已经满足。

- JSON 解析与 JSON Schema 2020-12 元校验通过；16 个本地 `$defs` 引用可解析；五条业务请求正样例全部通过；带未知字段的反样例被拒绝；校验命令退出码为 0。
- 三份交付物的 Python 存在性与非空检查通过，退出码为 0。
- `scripts/assert-deliverables.sh` **因本机无 bash 未运行**；替代手段仅为上述 **Python 存在性与非空检查**，不得把该脚本记为已通过。
- 本轮未修改 `core/src`，未做编译、产品测试或运行时验证；三个外部条件的实证也未在本轮采集。
