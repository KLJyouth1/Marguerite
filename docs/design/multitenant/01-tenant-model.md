# 01 · 租户模型与资源归属

## 1. 实体

| 表 | 关键字段与约束 | 语义 |
|---|---|---|
| `mt_users` | `id` PK；`email` 规范化后唯一；`password_hash`；`email_verified_at`；`status` | 自然人登录主体，不直接等于租户 |
| `mt_orgs` | `id` PK；`name`；`status`；时间戳 | 计费与隔离租户；个人工作区也是一个 org |
| `mt_memberships` | `(org_id,user_id)` 复合 PK；双外键；`role IN(owner,admin,member)` | 用户可加入多个 org；所有请求角色由该表实时裁决 |
| `mt_resources` | `id` PK；`owner_org_id` 外键；`kind`；`scope`；内容载荷 | 服务端资产的归属记录，不对应客户端本地文件锁 |
| `mt_resource_shares` | `(resource_id,org_id)` 复合 PK；双外键 | 社区 EDG 的跨租户只读白名单 |
| `mt_entitlements` | org、计划、来源订单、有效期、状态 | 云端权益，不表示 MIT 内核许可 |

所有 ID 使用服务端生成的 UUID 文本，避免 SQLite `AUTOINCREMENT` 与 PostgreSQL `SERIAL/IDENTITY` 分叉。组织删除采用受限策略：有成员、订单、资源或账本时不能物理删除，停用使用 `status=suspended`。

## 2. 角色权限

| 动作 | owner | admin | member |
|---|---:|---:|---:|
| 查看本组织资源/订单/余额 | 是 | 是 | 是 |
| 创建本组织资源 | 是 | 是 | 是 |
| 修改资源、共享范围与白名单 | 是 | 是 | 否 |
| 管理成员 | 是 | 是（不得授予/移除 owner） | 否 |
| 下单、退款申请、查看支付详情 | 是 | 是 | 否 |
| 修改全局价格/活动、手工调额 | 仅平台后台 owner，不由组织角色授权 | 同左 | 同左 |

组织 owner 的转移必须在单事务内把旧 owner 降为 admin、把目标成员升为 owner；平台后台操作另行留痕。member 的写入不代表可改账：账本只能由支付、周期重置、真实用量或平台调额服务写入。

## 3. 资源归属规则

1. 写请求中的 `org_id` 只用于声明目标命名空间；服务必须先证明当前用户在该 org 的成员身份与角色，不能接受请求体里的 `role`、`owner_org_id` 作为授权事实。
2. 新建资源的 `owner_org_id` 永远取路径中已授权的 org；创建者 user 写入审计，不信任客户端提交归属。
3. 订单、权益、配额、共享记录均带 `org_id` 外键；会话只带 user，访问组织时通过 membership 解析，防止“换 org ID 即串户”。
4. 公共资产与社区 EDG 不是默认公共：只有 `scope=public_asset` 或 `scope=community_edg` 且符合 02 文档白名单的记录才可跨租户读取。
5. 退款、停用组织、吊销会话不删除账本与审计；外键保留财务真相源。
