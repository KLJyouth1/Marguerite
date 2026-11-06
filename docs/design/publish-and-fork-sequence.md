# 案例发布与 fork 全链路时序

> 日期：2026-11-03  
> 状态：**设计稿，未验证；本文全部 `case.*` 方法均为规划中，未实现，当前不存在。**  
> 范围：只写目标 RPC 与 API 时序，不改代码、不接网关、不修改 `website/`。  
> 数据边界见 [session-asset-architecture.md](session-asset-architecture.md)，UI 状态见 [market-and-share-ui-spec.md](market-and-share-ui-spec.md)。

## 1. 标记与总规则

- **[已有 RPC]**：本次静态核对能在 `SUPPORTED_METHODS` 和 dispatch 找到入口；不表示本轮跑过调用验证。
- **[待建 RPC]**：规划中，未实现；未注册前前端必须按能力缺失处理。
- 每个案例 RPC 失败统一返回 `ok:false + code + error`；错误不得包含密钥、私有正文或完整本机路径。
- 导出、上传、导入、fork 都要有幂等语义；预览/确认后内容变化必须使旧摘要失效。
- fork 不自动执行包内 `rerun/checks`，不自动联网，不自动安装插件，不自动写长期记忆。

## 2. 早期六个案例 RPC 契约对照

下表用于追溯早期六方法设计，**全部是“规划中，未实现”，当前不存在，且不与已有 RPC 混排**。其中单方法 `case.export` 与 `case.inspect` 在本稿后续时序中分别细化为异步导出四方法和检查/解包两方法；实施时不得同时注册两套重叠写路径。

| RPC 名 | 请求字段 | 返回 | 主要错误码 | 当前状态 |
|---|---|---|---|---|
| `case.draft` | `sessionKey`；`since?/until?`；`selection{messages,artifacts,trace,skills,plugins}` | `draft_id / snapshot_id / warnings / redaction_report / selection_sha256` | `INVALID_REQUEST / SESSION_NOT_FOUND / CASE_SELECTION_EMPTY / CASE_DRAFT_WRITE_FAILED` | **规划中，未实现；当前不存在** |
| `case.validate` | `draft_id` 或 `packagePath`；`profile=local/public`；`selection_sha256?` | `checks[] / normalized_manifest / manifest_sha256 / content_sha256 / coverage` | `CASE_MANIFEST_INVALID / CASE_UNSAFE_CONTENT / CASE_PRIVATE_DATA / CASE_LICENSE_MISSING / CASE_TOOL_CONTRACT_UNKNOWN` | **规划中，未实现；当前不存在** |
| `case.export` | `draft_id`；`manifest_sha256`；`outputPath` | `package_path / package_sha256 / bytes` | `CASE_CONFIRMATION_REQUIRED / CASE_HASH_MISMATCH / CASE_OUTPUT_DENIED / CASE_PACKAGE_WRITE_FAILED` | **规划中，未实现；当前不存在；本稿拆为 `case.export.create/status/cancel/download`** |
| `case.publish` | `export_id` 或 `packagePath`；`package_sha256`；`idempotencyKey`；`confirmation` | `submission_id / case_id / case_version / status=review/published / url?` | `CASE_CONFIRMATION_REQUIRED / CASE_PUBLISH_UNAUTHENTICATED / CASE_PUBLISH_REJECTED / CASE_DUPLICATE / UPSTREAM_UNAVAILABLE` | **规划中，未实现；当前不存在** |
| `case.inspect` | `source`；`expected_manifest_sha256`；`limits_profile` | `staging_ref / manifest / checks[] / compatibility / preview` | `CASE_HASH_MISMATCH / CASE_PACKAGE_TOO_LARGE / CASE_PATH_ESCAPE / CASE_TOOL_INCOMPATIBLE` | **规划中，未实现；当前不存在；本稿拆为 `case.import.inspect/unpack`** |
| `case.fork` | `staging_ref`；`approved_manifest_sha256`；`accepted_permissions`；`title?` | `session_key / case_id / snapshot_id / run_id / provenance / restore` | `CASE_CONFIRMATION_REQUIRED / CASE_HASH_MISMATCH / CASE_MEMORY_ISOLATION / CASE_TOOL_NOT_ALLOWED / CASE_FORK_ROLLED_BACK` | **规划中，未实现；当前不存在** |

## 3. 本稿时序使用的目标 RPC

本节进一步固定原任务要求的七个细分方法，并列出完整调用面。**以下方法同样全部为规划中，未实现，当前不存在。**

| RPC 名 | 请求字段 | 成功返回 | 失败/边界 |
|---|---|---|---|
| `case.draft` | 见第 2 节 | 私有草稿与快照 | 不公开、不执行 |
| `case.validate` | 见第 2 节 | 校验报告与内容摘要 | 必需检查失败不得导出公开包 |
| `case.export.create` | `draft_id / manifest_sha256 / outputPath / idempotencyKey` | `export_id / status=queued/running` | 固定草稿与输出目录；重复同键返回同一任务；`CASE_HASH_MISMATCH / CASE_OUTPUT_DENIED` |
| `case.export.status` | `export_id` | `status=queued/running/succeeded/failed/cancelled`；`checks[]`；`package_sha256? / bytes? / error?` | 只报真实阶段；无伪百分比；未知任务 `CASE_EXPORT_NOT_FOUND` |
| `case.export.cancel` | `export_id` | `status=cancelled` 或当前终态 | 幂等；未完成任务清理临时文件；已成功任务不删除用户已取得的包 |
| `case.export.download` | `export_id / expected_package_sha256` | 本地包下载句柄或 `package_path / package_sha256 / bytes` | 仅成功任务可读；摘要变化拒绝；不得借此读取任意本机路径 |
| `case.publish` | 见第 2 节 | 真实提交/审核状态 | v1 全部免费；无支付、订单或 DRM 动作 |
| `case.import.inspect` | `source / expected_package_sha256 / limits_profile` | `source_ref / manifest / checks[] / compatibility / preview / coverage` | 只做完整性和内容检查，不解包到工作区、不建会话；`CASE_UNSAFE_CONTENT / CASE_PACKAGE_TOO_LARGE` |
| `case.import.unpack` | `source_ref / approved_manifest_sha256 / approved_package_sha256` | `staging_ref / unpacked_manifest_sha256 / files[]` | 再次校验后解到隔离暂存；输出已存在 `CASE_OUTPUT_EXISTS`；失败清理暂存 |
| `case.fork` | 见第 2 节 | 全新本地身份、来源关系与恢复结果 | 重放第 7 节检查；不复制原审批、凭据、运行状态；不自动运行 |

统一任务规则：`export_id`、`source_ref`、`staging_ref` 都是本机不透明引用，不是发布者会话 ID；引用过期或摘要变化必须重新检查，不能凭旧确认继续。

## 4. 发布时序（文本版）

作者先选择范围并确认公开字段。下面每一条箭头都显式标注 RPC 状态；网关内部如何调用适配器或 `case_pack.py` 不画成 RPC 箭头。

```text
WebUI ──[已有 RPC: task.receipt(sessionKey,since,until)]──────────────> Gateway
WebUI <─[已有 RPC: task.receipt 返回回执/产物/验证/未证实项]────────── Gateway

WebUI ──[待建 RPC: case.draft(selection)]─────────────────────────────> Gateway
WebUI <─[待建 RPC: case.draft 返回私有 draft/snapshot/redaction]────── Gateway

WebUI ──[待建 RPC: case.validate(draft_id,profile=public)]────────────> Gateway
WebUI <─[待建 RPC: case.validate 返回 checks/manifest/content 摘要]─── Gateway

WebUI ──[待建 RPC: case.export.create(draft_id,摘要,outputPath)]──────> Gateway
WebUI <─[待建 RPC: case.export.create 返回 export_id]───────────────── Gateway
WebUI ──[待建 RPC: case.export.status(export_id)]─────────────────────> Gateway
WebUI <─[待建 RPC: case.export.status 返回 succeeded 或 failed]─────── Gateway
WebUI ──[待建 RPC: case.export.download(export_id,包摘要)]────────────> Gateway
WebUI <─[待建 RPC: case.export.download 返回本地包/bytes/包摘要]────── Gateway

WebUI ──[待建 RPC: case.publish(export_id,包摘要,幂等键,确认)]────────> Gateway
WebUI <─[待建 RPC: case.publish 返回 review/published/submission_id]── Gateway
```

取消分支：

```text
WebUI ──[待建 RPC: case.export.cancel(export_id)]─────────────────────> Gateway
WebUI <─[待建 RPC: case.export.cancel 返回 cancelled 或当前终态]────── Gateway
WebUI ──[待建 RPC: case.export.status(export_id)]─────────────────────> Gateway
WebUI <─[待建 RPC: case.export.status 返回取消后真实状态]───────────── Gateway
```

失败处理：

- `case.validate` 或导出失败：保留私有草稿，不创建公开条目，不调用 `case.publish`。
- `case.export.status=failed`：返回稳定错误码；内容未变且属于临时 I/O 失败才可按实现约定重试，内容变化必须新建草稿摘要。
- `case.export.cancel` 与 `status` 竞态：以任务真实终态为准；任务已成功时不能声称已撤销。
- `case.publish` 丢响应：用同一幂等键查询/重试同一提交；同名不同内容是新版本。

### 4.1 当前无市场后端时的提交与审核

以下来源门槛已经确定为 **被接受贡献 + 受信复现 + 维护者复核 + 许可确认**，不依赖虚构自动服务：

1. **被接受贡献**：提交通道生成 `submission_id`，登记作者/组织关系、包摘要、许可和幂等键；人工确认它属于允许接收的贡献。机器可复算包摘要和去重键，作者/组织关系依赖人审。
2. **受信复现**：受信复现者在干净环境显式运行包内声明的检查，记录环境、命令、退出码、产物摘要与失败项。机器可复算哈希、退出码和产物；复现者身份与结果采信依赖人。
3. **维护者复核**：维护者检查扫描覆盖、许可、权限、复现证据和公开字段，决定是否合并公开条目。机器能重跑结构与扫描；是否上架由维护者判断，作者自测不能替代此步。
4. **许可确认**：许可文本、上游 notices 与内容/代码授权范围须齐全。机器可校验字段和许可文本摘要；授权是否充分依赖人审。

只有四项都有记录时才能把 `cases.status` 写为 `published`。任何一项失败都保留原因，不进入公开列表。

v1 **全部免费**：当前无支付通道，先收费会把最脆弱的支付/结算环节变成使用门槛；应先证明“复跑”和“隔离 fork”成立再讨论收费。**付费也无法阻止已下载副本被复制，不承诺 DRM。**作者分成机制待有真实成交与结算能力后再定，v1 不写比例数字。

## 5. fork 时序（文本版）

官网通过普通 HTTPS 下载提供 `.mgtcase`，该 HTTP 下载不是 RPC，因此不画入下面的 RPC 时序。深链不可用时由用户在工作台选择本地包；两种方式都必须从 inspect 开始。

```text
WebUI ──[待建 RPC: case.import.inspect(source,expected_package_sha256)]> Gateway
WebUI <─[待建 RPC: case.import.inspect 返回 manifest/checks/preview]──── Gateway

WebUI ──[待建 RPC: case.import.unpack(source_ref,批准摘要)]────────────> Gateway
WebUI <─[待建 RPC: case.import.unpack 返回 staging_ref/files]────────── Gateway

WebUI ──[待建 RPC: case.fork(staging_ref,批准摘要,收窄权限)]───────────> Gateway
WebUI <─[待建 RPC: case.fork 返回新 session/case/snapshot/run/provenance] Gateway
WebUI ──[已有 RPC: sessions.resume(key=new_session_key)]───────────────> Gateway
WebUI <─[已有 RPC: sessions.resume 返回 frames/checkpoints/notes]────── Gateway
```

失败分支仍在同一 RPC 契约内，不另造“半导入成功”：

```text
WebUI ──[待建 RPC: case.import.unpack(source_ref,批准摘要)]────────────> Gateway
WebUI <─[待建 RPC: case.import.unpack 返回失败并清理 staging]────────── Gateway

WebUI ──[待建 RPC: case.fork(staging_ref,批准摘要,收窄权限)]───────────> Gateway
WebUI <─[待建 RPC: case.fork 返回 CASE_FORK_ROLLED_BACK]─────────────── Gateway
```

`case.fork` 成功只表示“隔离的新案例会话已准备就绪”。`sessions.resume` 是读取验证，不是执行授权；接收者之后必须再次明确启动并审批具体 `rerun/checks`。

## 6. `case.fork` 身份、来源与隔离契约

### 6.1 必须生成的新身份

| 字段 | 规则 |
|---|---|
| `session_key` | 接收者本机全新键，绝不复用发布者 session ID/key |
| `case_id` | 新案例 ID；父案例只进入 `provenance.parent_case_id` |
| `snapshot_id` | 新本地快照；`parent_id` 只指向接收者本机可表达的派生关系 |
| `run_id` | 新运行 ID；fork 时尚未运行则只分配准备态身份，不继承原运行状态 |
| `fence/turn/task_id` | 后续本地运行时重新分配；包内原值不导入 |

### 6.2 必须记录的父案例来源

`provenance` 至少包含：`origin=fork`、`parent_case_id`、`parent_case_version`、`source_asset_id?`、`parent_content_sha256`、`package_sha256`、`source_url?`、`forked_at`。公开父快照 ID 只有包内真实提供时才记录，不能用发布者本地私有 ID 补空。

### 6.3 明确不复用

- **审批**：原审批记录、审批 ID、免审批决定、已批准命令和权限授予均不复制；接收者重新审批。
- **凭据**：API key、token、cookie、环境变量、登录态、凭据引用、签名私钥均不复制；接收者自行配置。
- **运行状态**：原 run/task 状态、turn checkpoint、fence、pending batch、effects、tool cache、tool ledger、CompactState、预压缩快照均不复制。
- **私有上下文**：长期/短期记忆库、感知队列、thinking、原始工具敏感参数、绝对项目路径不复制。
- **工作区权限**：作者声明只是上限；实际权限取“案例声明 ∩ 本地策略 ∩ 接收者批准”，只能收窄。

现有本机 `sessions.fork` 会复制部分上下文与 `CompactState`，见 [`session/fork.rs:210-375`](../../core/src/session/fork.rs#L210-L375)；`case.fork` 只能借鉴其失败回滚模式，不能直接调用它复制发布者现场。

## 7. fork 必须重放的检查

“重放检查”指导入前重新验证，不等于自动执行业务验收命令。

| 检查 | 检查内容与失败结果 | 事实/设计来源 |
|---|---|---|
| 来源与摘要 | 重新计算包 SHA256，比对官网/用户批准值；比对 manifest/content 摘要 | 目标契约；失败 `CASE_HASH_MISMATCH` |
| 归档与 manifest | schema、`manifest.json`、必需对象、文件清单、重复/大小写冲突、缺失/额外文件 | 复用 `case_pack.py` 规则；失败映射稳定码 |
| 路径与解包安全 | 相对路径、无 `..`/符号链接/保留名；隔离暂存；输出不存在 | 复用脚本；失败 `CASE_PATH_ESCAPE / CASE_OUTPUT_EXISTS` |
| 大小与文件哈希 | 单文件 200 MiB、总量 2 GiB，均为 `>` 拒绝；逐项复算 size/SHA256 | 数值来自 [`case_pack.py:30-31`](../../scripts/case_pack.py#L30-L31)；失败 `CASE_PACKAGE_TOO_LARGE / CASE_HASH_MISMATCH` |
| 密钥、本机路径、提示词注入、活动内容 | 重跑脚本同组文本规则；只回报规则 ID 与脱敏位置 | 规则见 [`case_pack.py:40-81`](../../scripts/case_pack.py#L40-L81)；失败 `CASE_UNSAFE_CONTENT` |
| 扫描覆盖 | 标出 NUL/非 UTF-8 导致的文本覆盖缺口；不得把 `verify` 当内容安全扫描 | 脚本覆盖边界；目标 UI/报告契约 |
| 许可与来源 | 许可字段、文本摘要、上游 notices、父案例关系；授权不清则拒绝公开 fork | 目标契约；失败 `CASE_LICENSE_DENIED` |
| 内核、工具与 schema | 内核最低版本、工具存在性、schema 版本/摘要、副作用分类 | 目标契约；失败 `CASE_KERNEL_TOO_OLD / CASE_TOOL_INCOMPATIBLE` |
| 权限与预算 | 声明、网络、文件、可执行程序、预算与本地策略求交；未知权限默认拒绝 | 目标契约；失败 `CASE_TOOL_NOT_ALLOWED / CASE_PERMISSION_INCOMPLETE` |
| A2UI/声明式 UI | 未知控件、脚本、伪协议、事件属性拒绝整份文档，不创建 DOM/动作 | 目标契约；失败 `A2UI_UNSAFE_CONTENT` |
| 写入后恢复 | 新会话可读、来源关系完整、暂存可清理；失败回滚新会话 | 目标契约 + 已有 `sessions.resume` 读取验证 |

包内业务 `checks` 只有在接收者之后明确启动并审批时才执行；跳过不计通过，失败不得改写为成功。

## 8. 回滚与终态

| 失败点 | 必须保留 | 必须清理/禁止 |
|---|---|---|
| inspect 失败 | 原始下载包（若用户选择保留）、脱敏失败报告 | 不建 staging 会话、不写记忆、不执行工具 |
| unpack 失败 | 原包与检查报告 | 清理临时目录；不创建工作区副本 |
| fork 写库失败 | 原包、接收者已有会话 | 回滚新 session/case/snapshot/run 记录与暂存；返回 `CASE_FORK_ROLLED_BACK` |
| resume 读取失败 | 失败证据；如不能可靠回滚则明确标“导入结果未知” | 不得显示“可继续对话”；不得自动重跑 |
| 用户后续 checks 失败 | 新会话、真实失败回执 | 不回写父案例、不伪装通过、不自动执行补救命令 |

## 9. 已有 RPC 与脚本证据（单独列出）

| 名称 | 静态证据 | 与目标链的关系 |
|---|---|---|
| `task.receipt` | [`protocol.rs:73`](../../core/src/gateway/protocol.rs#L73) 声明；[`methods.rs:2303`](../../core/src/gateway/methods.rs#L2303) 分派 | 发布前读取真实回执 |
| `sessions.resume` | [`protocol.rs:714`](../../core/src/gateway/protocol.rs#L714) 声明；[`methods.rs:2640`](../../core/src/gateway/methods.rs#L2640) 分派；参数/返回说明见 [`assistant.rs:257-279`](../../core/src/gateway/assistant.rs#L257-L279) | fork 后验证新会话可读 |
| `case_pack.py` | 打包/验证/扫描/解包入口见 [`case_pack.py:328-488`](../../scripts/case_pack.py#L328-L488) | 可复用的 CLI/规则来源，不是 RPC |
| 七个细分 `case.*` | 本次在 `core/src/gateway/*.rs` 搜索无匹配 | 全部待建；不得由文档宣称变为可调用 |

## 10. 验证状态

- 本轮只静态读取代码与脚本并写设计；未调用任何上述 RPC，未运行发布/fork 端到端流程，未执行 `case_pack.py` 测试。
- 时序、错误码、任务存储、幂等、回滚、权限交集和来源链均为**设计稿，未验证**。
- 收费、分成、私有源门槛按第 4.1 节裁定；`market_orders` 继续保持预留字段、无人写入，不在本时序出现支付或分成调用。
