# MySQL 迁移实现（2026-11-30）

> 状态：**已实现，staged，未推送**（`~/workspace/marguerite-push-2026-11-30/batch-14/`）。
> 基线：muse-bridge 头 `e6b8157d`。SQLite 仍是默认；MySQL 是生产多节点目标。
> 决策背景与“为什么改方向”见 `~/workspace/marguerite-server-deploy/SQLITE-VS-MYSQL.md` §五。

## 0. 目标与非目标

- 目标：`DATABASE_URL` 能在 `sqlite:///` 与 `mysql://` 之间切换；同一份
  迁移文件、同一套业务代码在两种库上跑；有建库/数据迁移/校验/回滚的
  完整工具链；宝塔一键装 MySQL + 部署的路线打通。
- 非目标：PostgreSQL 不动（已有分支，原样保留）；不引入 ORM（见 §1）；
  不改任何业务语义（计量、计费、授权的 SQL 逻辑一行不改）；不在本机
  跑真实 MySQL（VM 里没有，见 §7 未验证清单）。

## 1. 总设计：翻译层，而不是逐处改 SQL

所有数据库访问都经过 `app.multitenant.db.Connection.execute`。翻译只在
`app/sqlcompat.py` 里发生，业务代码（license_api、quota、metering、
rewards、billing 等）**一行都不改**。SQLite 路径字节级不变（它是当前
唯一跑在生产上的路径）；MySQL 路径在 `Connection.execute` 里翻译。

为什么选翻译层（备选方案与否决原因）：

| 方案 | 结论 | 原因 |
|---|---|---|
| 翻译层（本实现） | 采用 | 改动集中在 8 个基础设施文件；SQLite 路径零风险；翻译是闭集、可测试（每个形态都有真语句测试）；与代码库已有的 PostgreSQL `?`→`%s` 做法一脉相承 |
| 逐处改 SQL（每处加方言分支） | 否决 | 12+ 处、8 个文件要改，改完 SQLite 路径也要重测；以后每加一条 SQL 都要写两份 |
| 引入 SQLAlchemy / 换 ORM | 否决 | 重写全部手写 SQL 与迁移文件是数月工作量；当前无 ORM，迁移成本远大于收益；且 ORM 解决不了 DDL 方言与触发器问题 |
| 另写一套 `.mysql.sql` 迁移文件 | 否决 | 双份 DDL 必然漂移；代码库 `scripts/migrate.py` 自己的注释就是“避免双实现漂移” |

翻译是**闭集**：只处理审计中枚举的形态（见 §3、§4），遇到未枚举的
形态抛 `ValueError`，绝不静默放过。`server/tests/test_mysql_dialect.py`
（72 个测试）是这份闭集的机器可读版。

## 2. 改动清单（每个文件为什么动）

| 文件 | 改动 | 为什么这样改 | 备选 | 风险 |
|---|---|---|---|---|
| `server/app/sqlcompat.py`（新） | URL 解析、DML/DDL 翻译、CompatRow、CursorWrapper、异常映射、内省 SQL | 翻译必须只有一个真源；放这里让测试能直接测纯函数，不用起数据库 | 翻译逻辑散在各模块 | 无（新文件，不影响旧路径） |
| `server/app/multitenant/db.py` | 识别 `mysql://`；PyMySQL 懒加载连接；`Connection.execute` 翻译 + rowcount 归一 + DDL 幂等容忍；`executescript`；append-only 触发器分支改成 sqlite/mysql 共用 | 这里已是三种方言的 choke point；`Connection` 是唯一需要“会两种连接”的类 | 另写一个 `MysqlDatabase` 类 | 中：`execute` 是全库 choke point，改错会影响 SQLite——用“sqlite 原样透传”对冲，测试证明 SQLite 建库行为未变 |
| `server/app/db.py` | `connect()` 按 URL 分发；SQLite 路径加 WAL + busy_timeout；`sqlite_path()` 的报错文案去掉“未验证部署文档” | 入口统一，调用方不用关心方言；WAL/busy_timeout 与 `Database` 的 SQLite 路径对齐（备忘录 §三.2 的硬化） | 保持两个入口 | 低：SQLite 路径只多了两条 PRAGMA，WAL 是文件属性、重复设置无副作用 |
| `server/app/main.py` | `_run_startup_migrations`：MySQL 走与 SQLite 相同的全套迁移；只有 PostgreSQL 仍跳过站点层；“18 张”改成“21 张”（实测 schema.sql 有 21 张表） | 启动路径是唯一能保证“新库首启不炸”的地方；MySQL 与 SQLite 共用同一套迁移函数，改动最小 | 让 MySQL 也跳过站点层、只靠手动脚本 | 低：`connect()` 返回的包装与原生连接接口一致（execute/commit/rollback/close） |
| `server/app/billing/migrate.py` | `prepare_billing` 加 mysql 分支（查列再 ALTER；按子句内容删旧 CHECK 再加新 CHECK）；`_table_columns` 加 mysql 分支；`prepare_feature_source` 的表名查询改用 `sqlcompat.table_names()` | postgres 分支不能照抄：MySQL 没有 `ADD COLUMN IF NOT EXISTS` / `DROP CONSTRAINT IF EXISTS`，且 001 的旧 CHECK 在 MySQL 上自动命名为 `mt_orders_chk_1`（不是 postgres 那样的 `mt_orders_status_check`），按名删会漏删、旧 CHECK 会继续拦截 `cancelled`/`anomaly` | 照抄 postgres 分支 | 中：按子句 `LIKE '%status%'` 删 CHECK，若未来有别的列的 CHECK 提到 status 会被一并删掉——目前 mt_orders 上只有 status 一处，代码里写明了这个假设 |
| `server/app/ecosystem/db.py` | `_ensure_indexes` 的去重 DELETE 加 mysql 分支（用 `MIN(id)` 派生表，不用 `rowid`） | MySQL 没有 rowid；派生表包一层是绕开“DELETE 不能在 FROM 里直接引用目标表”的限制 | 在应用层读出来去重 | 低：留下的具体行不同（SQLite 留最早插入，MySQL 留字典序最小 id），重复行是缺约束时攒下的脏数据、内容等价，注释里写明了 |
| `server/scripts/migrate.py` | 用统一的 `connect()`；MySQL 上跳过 PRAGMA；`database_ready` 打印时 MySQL 密码打码；失败时一行错误 + 非零退出 | 手动建库脚本必须与启动路径同构，否则“手动建的库”与“启动建的库”会漂移 | 另写一个 mysql 专用建库脚本 | 低：SQLite 路径只换了连接来源，测试证明建库结果一致 |
| `server/scripts/migrate_mysql.py`（新） | schema / data / verify / rollback 四个子命令 | 数据迁移是独立工具（不是应用启动逻辑），单独成脚本；四个子命令对应迁移的四个阶段，每步都有可验证的输出 | 把迁移写进应用启动流程 | 低（新文件）；data 步骤的校验和是全表读入内存，只适用于单机小库，文档里写明了假设 |
| `server/requirements.txt` | 加 `PyMySQL==1.2.4` | 纯 Python 驱动，无编译依赖（宝塔/Windows 装机友好）；懒加载，SQLite 路径不需要它 | mysql-connector-python（有编译依赖，面板装机更麻烦） | 低：钉死版本；1.2.4 是 2026-11-30 当天 PyPI 最新 |
| `server/tests/test_mysql_dialect.py`（新） | 72 个测试 | 翻译层没有测试就是不可信的；测试用真语句、真迁移文件、真 SQLite 建库 | 只测几个例子 | 无（新文件） |

**零改动的文件（刻意）**：`site_migrate.py`、`gateway/db.py`、
`marketplace/db.py`、`commerce/db.py`、`multitenant/quota.py`、
`license_api.py`、`extended.py`、`auth.py`、`admin_ops.py`、
`buyer_identity.py`、`rewards.py` 等——它们的 SQL 全在翻译层的覆盖
表里，改它们只会增加风险。`site_migrate.py` 的文档字符串称站点表
“18 张”，实测是 21 张，是处陈旧文案，未随本次改动（文件本身未动，
不顺手改无关行）。

## 3. DML 翻译表

| SQLite 写法 | MySQL 翻译 | 说明 |
|---|---|---|
| `?` 占位符 | `%s` | 字面量感知（字符串里的 `?` 不动）；postgres 路径沿用同一函数，输出与原来一致 |
| `BEGIN IMMEDIATE` / `BEGIN` | `START TRANSACTION` | 调用点保证是新连接第一条语句，无“隐式提交已有写入”风险 |
| `PRAGMA table_info(t)` | `SELECT ... FROM INFORMATION_SCHEMA.COLUMNS ...`（6 列，顺序与 PRAGMA 一致，`row[1]`/row["name"] 都是列名） | 调用方取列名的方式不变 |
| `PRAGMA foreign_keys` | `SELECT @@foreign_key_checks` | 返回 0/1，`row[0]` 可用 |
| `PRAGMA foreign_keys = ON/OFF` | `SET foreign_key_checks = 1/0` | schema.sql 首行就是它；不翻译则全新 MySQL 建库第一句就失败 |
| `PRAGMA foreign_key_check` | 抛错 | 只在 SQLite 路径用，走到 MySQL 说明调用方分支错了 |
| `SELECT name FROM sqlite_master WHERE type='table' [AND name LIKE '...']` | `INFORMATION_SCHEMA.TABLES` 查询 | LIKE 里的 `_` 按字面转义 |
| `SELECT sql FROM sqlite_master ...` | `SHOW CREATE TABLE t` | 只有 `_rebuild_orders` 用它，该函数在 MySQL 上不调用；翻译备着 |
| `INSERT OR IGNORE` | `INSERT IGNORE` | |
| `INSERT OR REPLACE` | `REPLACE INTO` | |
| `ON CONFLICT(...) DO NOTHING`（有目标） | `... AS new ON DUPLICATE KEY UPDATE <首列>=<首列>` | 空操作更新：只在唯一键冲突时触发；rowcount 仍是插入 1 / 冲突 0 |
| `ON CONFLICT DO NOTHING`（无目标） | `INSERT IGNORE` | 风险：IGNORE 会同时吞掉非唯一键错误——这些语句都是单行全字段插入，唯一可能失败的就是唯一键冲突，见备忘录 |
| `ON CONFLICT(...) DO UPDATE SET ...` | `... AS new ON DUPLICATE KEY UPDATE ...`，`excluded.x` → `new.x`，`<表>.x` → `x` | MySQL 8.0.19+ 别名写法；不用已废弃的 `VALUES()` 函数；`new.` 用否定前瞻保护，不会被限定词剥离误伤 |
| `COLLATE NOCASE` | 去掉 | 依赖列默认用 `utf8mb4_unicode_ci`（不区分大小写），与 NOCASE 口径对齐 |
| 保留字列名 `key`（mt_feature_catalog.key、eco_settings.key） | 加反引号（`` `key` ``） | MySQL 里 `key` 是保留字，裸写连 INSERT 的列名表都解析不过（sqlglot 与 MySQL 行为一致）；关键字位置（`ON DUPLICATE KEY`、`PRIMARY KEY`、`FOREIGN KEY`）不加 |
| 未枚举形态（`RETURNING`、`WHERE` 子句的 DO UPDATE、`WITHOUT ROWID` 等） | 抛 `ValueError` | fail-closed |

## 4. DDL 翻译表

| SQLite 写法 | MySQL 翻译 | 说明 |
|---|---|---|
| `TEXT PRIMARY KEY` / `TEXT ... UNIQUE`（行内） | `VARCHAR(n)`（n 见下） | MySQL 的 TEXT 列不能做主键/唯一键 |
| 表级 `PRIMARY KEY(a,b)` / `UNIQUE(a,b)` 引用的 TEXT 列 | 同样转 `VARCHAR(n)` | 否则建表报 1170；审计出 10 处表级键 |
| 带 `REFERENCES` 的 TEXT 列 | 转 `VARCHAR(n)` | 外键两端类型与长度必须一致，否则报 3780；被引主键侧用同一长度函数，天然一致 |
| `INTEGER PRIMARY KEY AUTOINCREMENT`（含不带 AUTOINCREMENT 的） | `BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY` | BIGINT 防审计类表自增溢出 |
| `VARCHAR` 长度 | 默认 128；`email` 320；`source_id` / `idempotency_key` / `provider_order_id` 191 | 复合键总长逐表断言 ≤ 3072 字节；最坏是 mt_quota_ledger 复合唯一键 2820 字节 |
| `CREATE TABLE` | 末尾加 `ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci` | InnoDB 才有行锁与外键；排序规则让不写 COLLATE 的比较默认不区分大小写 |
| `CREATE INDEX IF NOT EXISTS` | 去掉 `IF NOT EXISTS` | 重跑由版本门 + DDL 幂等容忍（1050/1060/1061/1068）兜底 |
| `CREATE VIEW IF NOT EXISTS` | `CREATE OR REPLACE VIEW` | |
| `CREATE TRIGGER ... RAISE(ABORT, ...)` | `DROP TRIGGER IF EXISTS` + `CREATE TRIGGER ... SIGNAL SQLSTATE '45000'` | append-only 触发器；`_install_append_only_triggers` 的 sqlite 分支在 MySQL 上直接复用（翻译层转） |
| 部分唯一索引 `WHERE <列> IS NOT NULL` | 普通唯一索引（去掉 WHERE） | MySQL 唯一键本来就允许多个 NULL，语义一致 |
| 部分唯一索引 `WHERE <列> <> ''` | 生成列 `NULLIF(<列>, '')` + 唯一索引 | |
| 部分唯一索引 `WHERE <列> = '<字面量>'` | 生成列 `IF(<列>='<字面量>', <键表达式>, NULL)` + 唯一索引（多列时 `CONCAT(... CHAR(31) ...)` 拼） | 生成列名 `__uq_<索引名>`；重跑时 1060/1061 容忍 |
| `ALTER TABLE ... ADD COLUMN IF NOT EXISTS` | 去掉 `IF NOT EXISTS` | 调用方先查列是否存在；重复列由 DDL 幂等容忍兜底 |
| `CHECK (...)`、`REFERENCES ... ON DELETE CASCADE/RESTRICT` | 原样保留 | MySQL 8.0.16+ 支持命名 CHECK |
| `--` 行注释 | 去掉 | 迁移文件里的注释会粘在下一条语句前，不去掉正则匹配不到语句头 |
| `substr(` / `instr(` | 不翻译 | MySQL 原生有 `SUBSTR`（`SUBSTRING` 的别名）与 `INSTR`，可直接用 |

## 5. 语义对齐（容易踩的坑，都已处理）

- **事务**：SQLite 侧用 `isolation_level=None`（每条语句自动提交），
  事务由显式 `BEGIN` 界定。MySQL 连接刻意用 `autocommit=True` 复刻
  同一语义，否则 `connection()` 上下文里的写入会在 close 时被悄悄回滚。
- **rowcount**：`ON DUPLICATE KEY UPDATE` 的 MySQL 计数是 1（插入）/
  2（更新且值变了）/ 0（更新但值没变），SQLite 永远记 1；翻译层归一
  成 1。`INSERT OR REPLACE` 的 MySQL 计数 2 也归一成 1。`DO NOTHING` /
  `INSERT IGNORE` 两边本来就一致（1/0）。
- **行访问**：`row[0]` 与 `row["列名"]` 两种用法都存在，因此 MySQL 行
  是 `CompatRow`（tuple 子类 + 列名索引 + `keys()`，`dict(row)` 可用）。
- **异常**：PyMySQL 异常在翻译层映射成 `sqlite3` 异常（1062 → IntegrityError；
  1146 → OperationalError 且文本保留 "no such table"，让
  `buyer_identity._safe_fetchone` 的字符串判断继续工作；1205/1213 →
  "database is locked"；其余 → OperationalError）。逐处改 except 子句
  的备选被否决（几十处，风险大）。
- **DDL 幂等**：迁移重跑时“对象已存在”不报错（1050 表、1060 列、
  1061 索引、1068 主键），其它错误一律抛出。
- **`CLIENT_FOUND_ROWS` 必须保持关闭**：开它会把 `DO NOTHING` 的
  rowcount 从 0 变成 1，冲掉去重判断（PyMySQL 默认关闭，不要动它）。
- **严格模式**：MySQL 8.0 默认 `STRICT_TRANS_TABLES`，超长字符串、
  类型不匹配会直接报错而不是静默截断——这是好事（fail-closed），
  但可能把 SQLite 下潜伏的脏数据问题暴露出来，首次迁移时留意报错。

## 6. 迁移工具

```
# 1. 建库 + 全套迁移（幂等，可重跑；与应用启动同顺序）
python scripts/migrate_mysql.py schema --mysql-url mysql://user:pass@127.0.0.1:3306/marguerite
# 2. 复制数据（先快照源库，再按外键拓扑序逐表复制，复制完立即校验）
python scripts/migrate_mysql.py data --sqlite-url sqlite:////opt/marguerite/server/data/site.db \
    --mysql-url mysql://user:pass@127.0.0.1:3306/marguerite
# 3. 单独校验（行数 + 校验和，任一表不符即非零退出）
python scripts/migrate_mysql.py verify --sqlite-url ... --mysql-url ...
# 4. 回滚（核对快照有效 → 打印回滚步骤；--restart 才真的重启服务）
python scripts/migrate_mysql.py rollback --snapshot /var/backups/marguerite/pre-mysql-<ts>.db --confirm
```

- `data` 先用 `sqlite3.backup` 给源库做快照（`cp` 会拷到陈旧主文件，
  备忘录 §三已验证 WAL 下的这个坑），再复制；复制按外键拓扑序
  （父表先行），出现环时退到 `foreign_key_checks=0` 并大声警告。
- `verify` 逐表比对行数与校验和（行按 repr 排序后逐行 sha256；
  单机小库假设：源库行数以万计，全表读入内存可接受）。
- `rollback` 不动源库文件（迁移本身只读源 SQLite，从不写它）：
  回滚 = 把 `DATABASE_URL` 指回 SQLite + 重启服务；快照只是保险。
- 三个脚本的失败都是一行可读错误 + 非零退出码，不输出口令。

## 7. 验证结果（2026-11-30，harness 实测）

- `server/tests/test_mysql_dialect.py`：**72 passed**（轻量 harness，
  `pytest --noconftest`，只装 pytest + PyMySQL + sqlglot）。
  覆盖：URL 解析、占位符、21 条真实 upsert 语句逐条断言、
  006 的 INSERT...SELECT 形态、全部 14 个 SQL 文件的 DDL 翻译
  （无 SQLite 残留、sqlglot 按 MySQL 全部解析通过、键长 ≤ 3072、
  外键类型一致）、触发器、4 种部分唯一索引、PRAGMA/sqlite_master、
  CompatRow、异常映射、Connection 包装（rowcount 归一、DDL 容忍）、
  真实 SQLite 建库 + 假 MySQL 复制 + 校验 + 篡改检出 + 快照 + 回滚。
- `scripts/migrate.py` 在全新临时库上实跑：`database_ready=...`，
  退出 0；不含多租户层 66 张表，含多租户层 114 张表、48 张 mt 表、
  10 个 mt 版本、4 条 license_tiers 种子行、WAL 模式。
- `migrate_mysql.py` CLI 自检：`--help` 正常；缺快照的 rollback
  退出 1；连不上 MySQL 时一行干净错误、退出 1、不泄漏口令；
  三个斜杠的 SQLite 地址被明确拒绝并说明四个斜杠的写法。
- 迭代中抓到的真问题（都是测试先发现的）：`key` 是保留字列名
  （须加反引号）、`REPLACE INTO INTO` 的替换残留、DO UPDATE 里
  `new.` 被限定词剥离误伤（更新会悄悄丢失）、DO UPDATE 带 WHERE
  不报错、schema.sql 首行 `PRAGMA foreign_keys = ON` 未翻译、
  迁移文件尾部纯注释被当成不完整语句、普通列的 `COLLATE NOCASE`
  在 fallthrough 里丢失、表级唯一键引用的 TEXT 列未转 VARCHAR、
  001 的旧 CHECK 在 MySQL 上不是 `mt_orders_status_check` 这个名字。
  以上全部已修并补测试。

## 8. 未验证清单（须在宝塔机 / Windows 上做，不许声称已验证）

- 真实 MySQL 8.0 上跑 `schema` + `data` + `verify`（harness 里
  只有假 MySQL；`run_schema` 的网关/商城分支在 SQLite 上跑通过，
  MySQL 上只经过语句翻译 + 解析，未经过真实执行）。
- `DATABASE_URL=mysql://...` 启动真实应用并调一次用量接口
  （`GET /api/v1/account/usage`）与一次计量写入，确认行数与余额正确。
- 宝塔面板装 MySQL 8.0 的实际版本（面板装的是 8.0.x 还是 8.4.x；
  `AS new` 别名写法要求 8.0.19+，`VALUES()` 已废弃——若面板给的是
  5.7，必须升级，5.7 不支持生成列上的部分索引替代写法与 CHECK 约束）。
- 高并发写下的表现（行锁等待、死锁重试）：本实现不做重试，
  死锁会以 OperationalError 抛给调用方；是否需要在计量路径加
  重试是上线前要定的事。
- 备份：MySQL 的备份是 `mysqldump`（不是 sqlite3.backup），
  宝塔指南里已写进每日备份步骤；恢复演练未做。
- 性能基线：首次迁移后跑一次全量门禁与用量接口压测（单机小库
  预期无压力，但没测过就是没测过）。

## 9. 回滚与切换窗口

- 切换前：`data` 步骤的快照 + `verify` 全绿是切换的前提；
  切换本身是改 `DATABASE_URL` + 重启服务（秒级）。
- 切换后发现异常：`rollback --confirm` 核对快照 → 按打印的步骤
  把 `DATABASE_URL` 指回 SQLite + 重启；切换后 SQLite 又被写过
  的，才需要用快照覆盖回去（步骤里会写明）。
- 回滚窗口：verify 通过后、且没有在 MySQL 上产生“SQLite 里没有”
  的新数据之前；一旦 MySQL 上有了新数据，回滚会丢那部分数据，
  须先评估（工具会在回滚步骤里提醒“不要先删库”）。
