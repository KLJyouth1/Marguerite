# 02 · 服务端租户隔离

## 1. 强制作用域

每个组织资源查询都由服务端生成 `owner_org_id = :authorized_org` 条件；更新同时匹配 `id + owner_org_id`，受影响行数为零时按不存在处理。列表不会先全表读出再由 Python/前端过滤。跨租户测试覆盖读与写两组，且验证另一租户的数据在操作后逐字节未变。

SQLite 使用上述查询谓词与事务作为强制边界。PostgreSQL 使用同一 SQL 谓词，并可在部署时追加 RLS：每请求事务内 `SET LOCAL app.org_id`，运行角色必须非表 owner、非 `BYPASSRLS`；RLS 是第二道防线，不替代应用谓词。迁移角色与运行角色不得混用。

## 2. 为什么越权返回 404

对 `GET/PUT /orgs/{org}/resources/{id}`，当资源不存在、属于别的 org、或未进入共享白名单时，统一返回 `404 RESOURCE_NOT_FOUND`。这样不会通过一个可猜测 UUID 确认“资源存在但不属于你”。订单、成员外的设备会话也采用同样规则。

例外（允许 403/401/429）：

- 已确认是当前 org 的资源，但 member 试图执行 admin 写操作：`403 RBAC_FORBIDDEN`。
- 登录失效、CSRF 缺失：`401/403`，发生在资源查询之前，不泄露资源信息。
- 配额不足、登录限流：`409/429`，这些不是对象存在性探测通道。
- 平台后台接口只复用既有管理员鉴权，组织用户不能用它探测其他租户。

## 3. 跨租户共享白名单

| scope | 允许 kind | 读 | 写 |
|---|---|---|---|
| `tenant` | `asset` / `community_edg` | 仅 owner org 成员 | 仅 owner org 有角色成员 |
| `public_asset` | 仅 `asset` | 任意已登录组织的成员 | 仍仅 owner org 的 owner/admin；公共只读不等于公共可写 |
| `community_edg` | 仅 `community_edg` | owner org，或 `mt_resource_shares` 明确列出的 org | 仅 owner org 的 owner/admin；白名单只授读 |

DDL 用 CHECK 固定 scope/kind 组合；添加新共享类型必须同时改白名单与测试，不能把 `public` 做成通用逃逸值。公共资产读取仍需登录，避免把新控制面意外变成匿名数据面；既有官网公开资产接口保持原语义，不被重写。

## 4. 事务与错误

- SQLite：写事务 `BEGIN IMMEDIATE`，避免“先检查再写”竞态；连接启用外键、WAL 与 busy timeout。
- PostgreSQL：事务内行锁或原子条件 UPDATE；唯一冲突映射为 409，不回退成成功。
- 任一跨租户写返回 404 前必须回滚事务；审计只记录授权上下文与结果，不记录另一租户的敏感内容。
