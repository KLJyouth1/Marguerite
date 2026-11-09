# 09 · 计量四态与本机 PostgreSQL 验证方案

> 本文内容已与主应用挂载审计、两套模型对照合并到 [10-decision-gate.md](10-decision-gate.md)。权威口径以该合并入口为准，本文仅保留过程记录，避免两处分头维护。

## 一、计量四态进入账本与结算

### 1. 两类账本，禁止混义

`mt_quota_ledger` 只保存 `METERED` 的可结算授予、消费、退款和调额；`mt_metering_ledger` 保存四态观测。用量字段 `usage_amount` 与节省字段 `saved_amount` 分列，均由真实事件提供，禁止用“原始 token 差值”另算一个对外节省值。

| state | 含义 | usage/saved | 扣配额 | 报表 |
|---|---|---|---:|---|
| `METERED` | 正常计量且来源已知 | 实际值，可分别为 NULL（确实未观测的那一项） | 是 | 生产流量可进入用量/节省统计 |
| `NOT_EVALUATED` | 路径未接线，未执行评估 | 均为 NULL | 否 | 显示未评估，不伪造 lookup/hit/miss |
| `NATIVE_NO_DECISION` | 直调 RPC、入站 MCP、设备调用，没有 LLM 决策可复用 | 均为 NULL；不是“节省了 0” | 否 | 显示无决策，不进入命中率 |
| `UNMETERED` | 插件内部不可见调用 | 均为 NULL，语义是**未知** | 否 | 显示未知；不能画成 0，不能收费 |

只有 `traffic_class=production` 且明确记录的 `host_known_model_tool_rounds` 能作为覆盖率分母。插件内部调用既不进分母也不进分子，任何“全路径覆盖率”文案都禁止。`asset_download` 与 `public_race` 使用独立 traffic_class，即使有可结算用量，也不混入生产命中/节省。

checkpoint 的 `checkpoint_id` 与 usage 幂等键绑定，同一事务写计量与扣费；恢复重放返回 duplicate，不重复记录命中。资产下载、公共赛马流量禁止携带生产 saved 或 host 分母。未接线路径没有 lookup 字段可填，不能伪造 hit/miss。

### 2. 界面与域名/基址的关系

后台既有视图不新增页面。计量卡若存在任一 `UNMETERED`，节省区域显示“未知（存在未计量路径）”，接口返回 `savings_display=UNKNOWN_PARTIAL_COVERAGE`，不是数字 0；`NOT_EVALUATED` 显示“未接线”，`NATIVE_NO_DECISION` 显示“无 LLM 决策”。这些状态与站点域名无关：空基址、IP、域名或路径前缀下都使用同一 API 语义，不能因域名未配置而退回 0。报表 URL 使用相对路径，不在浏览器拼接硬编码域。

## 二、本机 PostgreSQL 的可执行路径与取舍

已接受 HarnessMM 的现场结论：本机无 `psql/postgres/pg_ctl`、无 5432/5433/15432 监听、无 Docker/Podman、无可用 WSL 发行版。本任务没有把这些检查冒充自己的新证据；本机实际验证目前只有 SQLite。

### 路径 A：E 盘便携版 PostgreSQL（推荐，免 Windows 服务）

1. 从 PostgreSQL 官方 Windows 二进制分发渠道取得与系统架构匹配的 15+ 便携包，放到 `E:\agent-work\pgsql`；不得放 D 盘。记录下载 URL、版本与 SHA-256。
2. 初始化一次性实例并只监听回环：

```powershell
E:\agent-work\pgsql\bin\initdb.exe -D E:\agent-work\mt-pg-data -U postgres --auth=trust --encoding=UTF8
E:\agent-work\pgsql\bin\pg_ctl.exe -D E:\agent-work\mt-pg-data -o "-p 55432 -h 127.0.0.1" -l E:\agent-work\mt-pg.log start
$env:MT_POSTGRES_DSN="postgresql://postgres@127.0.0.1:55432/postgres"
```

3. 在独立 schema 执行共同迁移两次和完整验收，停止实例并删除一次性数据目录。代价是数百 MB 二进制、可能的 VC++ 运行库和一次下载；收益是能真实验证 PG 权限、三值逻辑、锁与查询计划，不必修改系统服务。

仓库提供显式失败而非 SKIP 的迁移冒烟入口（`PYTHONPATH=server`）：

```powershell
python -m app.multitenant.postgres_verify
```

它创建随机 schema、跑两次迁移、验证表集合、沙箱权益/账本、代表性索引计划和 append-only，最后核对 `pg_namespace=0`。它只输出 `POSTGRES_MIGRATION_SMOKE PASS`，不替代下方 RLS、全并发与角色清单。当前本机因没有 DSN/psycopg/实例只能验证“缺失即失败”，尚未运行 PG 本体。

### 路径 B：EDB Windows 安装器 + 本地服务

适合长期开发，需要管理员权限、系统服务、开机项与卸载清理。对一次性验收副作用过大，不作为首选。

### 路径 C：Docker / WSL

当前机器没有可用运行时。先安装 Docker/WSL 会扩大系统改动与下载量，不能把这条写成现在可执行的验证结果。

### 当前 SQLite 顶替的明确边界

SQLite 通过不代表下列 PG 能力有任何本地证据：RLS/角色权限、PL/pgSQL append-only 触发器、PG CHECK 的三值逻辑、`ON CONFLICT` 与可空唯一约束、事务隔离/行锁/并发吞吐、psycopg 参数绑定、索引与 `EXPLAIN` 查询计划、真实迁移幂等和清理。

### 隔离 PG 验收清单（对齐 HarnessMM §8.2）

引用 `docs/design/harnessmm/03-dual-store-ddl.md:806-819` 的通过条件与清理标准，并映射到本包：

1. 创建 `mt_verify_<uuid>` schema，连接只允许该 `search_path`；核对 `current_schema()`。
2. `001_init.sql` 执行两次均 exit 0；核对全部表、索引、字段与 SQLite 清单，登记的方言差异之外不得漂移。
3. 验证合法/非法 CHECK 正反例，尤其 NULL 不得绕过配额、支付状态、计量四态与共享 scope 约束；非法行必须零落库。
4. 建两个组织与最小权限角色，跨组织读写均失败；启用 RLS 后另验运行角色非 owner/非 BYPASSRLS。对代表性 tenant 查询 `EXPLAIN`，确认命中 org 前缀索引。
5. 并发执行同键下单、重复回调、配额扣减、周期重置，核对唯一约束、锁等待与账本/快照一致；不能用单线程结果替代。
6. 跑 append-only 触发器、退款冲正、checkpoint 重放、公共流量排除；记录 PG 版本、schema、DDL SHA-256、命令退出码与原始日志。
7. `DROP SCHEMA ... CASCADE` 后查 `pg_namespace=0`，无测试角色、连接、实例进程或临时文件残留；任一步失败即停止，`SKIP` 不算通过。

在上述清单全绿前，不得对外宣称“支持 PostgreSQL”“PG 行级隔离已验证”“PG 并发/性能可用”或“生产双数据库就绪”。只能宣称：默认 SQLite 已通过列明的本地测试，PG 共同迁移已实现但实机未验证。
