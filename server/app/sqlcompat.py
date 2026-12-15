"""SQLite / MySQL / PostgreSQL 方言兼容层。

背景：Marguerite 后端历史上只用 SQLite（标准库 ``sqlite3`` 直连 + 手写 SQL），
2026-11-29 决定为未来多节点、高并发写准备 MySQL 生产目标，SQLite 保留为
开发/单机默认。本模块是**唯一的方言翻译点**：所有数据库访问都经过
``app.multitenant.db.Connection.execute``，翻译只在这里发生，业务代码
（license_api、quota、metering 等）**一行都不用改**。

设计（为什么是翻译层，而不是逐处改 SQL）：
- SQLite 路径必须字节级不变：它是当前唯一跑在生产上的路径，任何改动都
  不能让它行为漂移。翻译只在 ``dialect == "mysql"`` 时激活。
- 代码库已有先例：``Connection.execute`` 对 PostgreSQL 早就做
  ``?`` → ``%s`` 的字符串替换；本模块把这种做法收敛成有测试、有白名单、
  遇到未知形态就大声失败（``ValueError``）的显式翻译，而不是悄悄猜。
- 备选方案（逐处改 SQL / 引入 SQLAlchemy）被否决的原因见
  ``docs/design/mysql-migration-2026-11-30.md``。

翻译是**闭集**：只处理审计中枚举过的形态（见本文件末尾的覆盖表与
``server/tests/test_mysql_dialect.py``，每个形态都有测试用真语句覆盖）。
遇到未枚举的形态一律 ``ValueError``，绝不静默放过。
"""
from __future__ import annotations

import re
import sqlite3
from urllib.parse import unquote, urlparse

DIALECTS = ("sqlite", "mysql", "postgres")

#: MySQL DDL 幂等容忍的错误码（只表示“对象已存在”，与迁移的版本门配合，
#: 重跑部分失败的迁移时跳过已建好的对象；其它错误一律抛出）。
#: 1050 表已存在；1060 列已存在；1061 索引/键名已存在；1068 主键已定义多个。
MYSQL_DDL_IDEMPOTENT_CODES = frozenset({1050, 1060, 1061, 1068})

#: TEXT 主键/唯一列转 VARCHAR 的默认长度（utf8mb4 下 128 字符 = 512 字节，
#: 复合唯一键总长见 ``assert_key_lengths`` 守卫；长度不够的列见下表）。
TEXT_KEY_LEN = 128
#: 内容可能较长的键列：idempotency_key / source_id / provider_order_id
#: 是调用方传入的幂等键，最长按 191 字符计；email 按 RFC 5321 取 320。
TEXT_KEY_LEN_OVERRIDES = {
    "source_id": 191,
    "idempotency_key": 191,
    "provider_order_id": 191,
    "email": 320,
    "buyer_email": 320,
    "recipient": 320,
}
#: 被普通二级索引引用、建表时必须转 VARCHAR 的 TEXT 列白名单。
#: 背景：MySQL 不允许 TEXT 列无键长进索引（报 1170，2026-12-07 实测
#: idx_mt_email_tokens_user(purpose) 触发）；翻译层原先把「会进键的列」
#: 限定在主键/唯一键/外键，普通二级索引列漏网。本清单是 2026-12-07
#: 对全部迁移 SQL 与代码内嵌 DDL 静态审计得到的闭集（新增索引列时
#: 需同步补充，测试里有全量索引长度断言兜底）。
INDEXED_TEXT_COLUMNS = frozenset({
    "accepted_at", "account_id", "action", "actor", "admin_user_id",
    "agreement_code", "application_id", "asset_id", "at", "author_id",
    "bonus_id", "buyer_email", "buyer_user_id", "code", "coupon_code",
    "created_at", "creator_id", "currency", "delivery_status", "device_hash",
    "device_id", "email", "end", "entry_group", "expires_at", "feature_key",
    "grant_id", "id", "idempotency_key", "ip_hash", "issued_at", "item_id",
    "key_id", "kind", "license", "license_id", "license_user_id", "listing_id",
    "min_kernel", "mt_user_id", "object_id", "object_type", "order_id",
    "org_id", "owner_org_id", "product_id", "provider",
    "provider_order_id", "published_at", "purpose", "received_at",
    "recipient", "reporter_id", "request_id", "resource_id", "revoked_at", "scope",
    "source_task_id", "start", "state", "status", "subject",
    "subject_id", "subject_type", "target_id", "target_type", "task_id",
    "tier_id", "traffic_class", "type", "unit", "updated_at",
    "user_id", "version", "watermark_code",
})
#: MySQL 8.0 复合键上限（字节，utf8mb4 每字符 4 字节）。翻译后的每张表、
#: 每个唯一键/主键都必须小于它，测试里逐项断言。
MYSQL_MAX_KEY_BYTES = 3072


# ---------------------------------------------------------------------------
# URL 解析
# ---------------------------------------------------------------------------

def parse_database_url(url: str) -> dict:
    """解析 DATABASE_URL，返回方言与连接参数。

    支持三种形态（与 ``app.multitenant.db.Database`` 的判定一致）：
    - ``sqlite:///绝对路径`` → ``{"dialect": "sqlite", "path": ...}``
    - ``mysql://user:pass@host:port/db?charset=utf8mb4`` → MySQL 参数
      （默认端口 3306，默认字符集 utf8mb4；密码做 URL 解码）
    - ``postgresql://...`` / ``postgres://...`` → 原样返回（本模块不解析）
    其它一律 ``ValueError``（fail-closed：未知形态不在启动时蒙混过去）。
    """
    if not url or not isinstance(url, str):
        raise ValueError("DATABASE_URL 为空；请设置 sqlite:/// 或 mysql:// 地址")
    if url.startswith("sqlite:///"):
        path = url[len("sqlite:///"):]
        windows_absolute = re.match(r"^[A-Za-z]:[\\/]", path) is not None
        if not path.startswith("/") and not windows_absolute:
            # 注意：POSIX 绝对路径本身以 / 开头，因此 URL 里是四个斜杠，
            # 如 sqlite:////opt/marguerite/server/data/site.db；
            # 三个斜杠（sqlite:///tmp/x.db）按本仓库约定是相对路径 tmp/x.db，
            # 在这里拒绝，避免悄悄把库建到错误目录。
            # Windows 盘符绝对路径（sqlite:///D:/x.db）同样视为绝对路径放行：
            # 2026-11-30 实测，tmp_path 类夹具在 Windows 上是盘符路径，
            # 原一刀切拒绝会让全部 server SQLite 用例无法在本机验证。
            raise ValueError(
                "SQLite 地址必须是 sqlite:///绝对路径（POSIX 绝对路径以 / 开头，"
                "URL 里是四个斜杠，如 sqlite:////opt/marguerite/server/data/site.db；"
                "Windows 盘符绝对路径如 sqlite:///D:/x.db 亦可）"
            )
        return {"dialect": "sqlite", "path": path}
    if url.startswith("mysql://"):
        parsed = urlparse(url)
        if not parsed.hostname or not parsed.path or len(parsed.path) < 2:
            raise ValueError("MySQL 地址必须是 mysql://user:pass@host:port/db 形态")
        query = dict(part.split("=", 1) for part in parsed.query.split("&") if "=" in part) if parsed.query else {}
        return {
            "dialect": "mysql",
            "host": parsed.hostname,
            "port": parsed.port or 3306,
            "user": unquote(parsed.username or ""),
            "password": unquote(parsed.password or ""),
            "database": parsed.path.lstrip("/"),
            "charset": query.get("charset", "utf8mb4"),
        }
    if url.startswith(("postgresql://", "postgres://")):
        return {"dialect": "postgres", "url": url}
    raise ValueError("仅支持 sqlite:///、postgresql:// 或 mysql:// 数据库地址")


# ---------------------------------------------------------------------------
# 行：同时支持 row["列名"] 与 row[0]（sqlite3.Row 的两种用法）
# ---------------------------------------------------------------------------

class CompatRow(tuple):
    """MySQL 行：tuple 子类，同时支持下标与列名访问。

    SQLite 侧用 ``sqlite3.Row``（两种访问都支持）；PyMySQL 默认游标返回
    tuple（只有下标），DictCursor 返回 dict（只有列名）。本类让 MySQL 行
    与 SQLite 行的行为一致：``row[0]``、``row["id"]``、``dict(row)``、
    ``row.keys()``、``"id" in row`` 都能用。``dict(row)`` 能工作是因为
    本类定义了 ``keys()``（``dict()`` 会按映射协议处理）。
    """

    def __new__(cls, values, columns):
        obj = super().__new__(cls, tuple(values))
        obj._columns = list(columns)
        obj._index = {name: i for i, name in enumerate(obj._columns)}
        return obj

    def __getitem__(self, key):
        if isinstance(key, str):
            return super().__getitem__(self._index[key])
        return super().__getitem__(key)

    def keys(self):
        return list(self._columns)

    def __contains__(self, key):
        if isinstance(key, str):
            return key in self._index
        return super().__contains__(key)

    def get(self, key, default=None):
        try:
            return self[key]
        except (KeyError, IndexError):
            return default


class CursorWrapper:
    """DB-API 游标包装：行转 CompatRow、rowcount 按翻译语义归一。

    只用于 MySQL 连接；SQLite 侧直接返回原生游标（行为零改动）。
    ``rowcount_override`` 由 ``Connection.execute`` 按翻译种类设置
    （见 ``normalize_rowcount`` 的说明）。
    """

    def __init__(self, cursor, rowcount_override=None):
        self._cursor = cursor
        self._rowcount_override = rowcount_override

    @property
    def rowcount(self):
        if self._rowcount_override is not None:
            return self._rowcount_override
        return self._cursor.rowcount

    @property
    def lastrowid(self):
        return self._cursor.lastrowid

    @property
    def description(self):
        return self._cursor.description

    def _wrap(self, row):
        if row is None:
            return None
        columns = [d[0] for d in (self._cursor.description or ())]
        return CompatRow(row, columns)

    def fetchone(self):
        return self._wrap(self._cursor.fetchone())

    def fetchall(self):
        return [self._wrap(row) for row in self._cursor.fetchall()]

    def fetchmany(self, size=None):
        if size is None:
            return [self._wrap(row) for row in self._cursor.fetchmany()]
        return [self._wrap(row) for row in self._cursor.fetchmany(size)]

    def close(self):
        return self._cursor.close()

    def __getattr__(self, name):
        return getattr(self._cursor, name)


def normalize_rowcount(kind: str, raw: int) -> int:
    """把 MySQL 的 rowcount 翻译成 SQLite 口径。

    两种方言的计数规则不同，业务代码直接拿 rowcount 做判断
    （如 ``if cursor.rowcount != 1: raise QUOTA_EXCEEDED``），必须对齐：
    - ``upsert-do-update``：SQLite 的 INSERT ... ON CONFLICT DO UPDATE
      无论插入还是更新都记 1；MySQL 的 ON DUPLICATE KEY UPDATE 记 1（插入）、
      2（更新且值变了）、0（更新但值没变）。归一：1/2 → 1，0 → 1。
    - ``upsert-do-nothing`` / ``insert-ignore`` / 普通语句：MySQL 的计数
      已与 SQLite 一致（插入 1，冲突忽略 0），原样返回。
    - ``replace``：MySQL 的 REPLACE 记 1（插入）或 2（删旧插新）；
      SQLite 的 INSERT OR REPLACE 记 1。归一：2 → 1。
    """
    if kind == "upsert-do-update":
        return 1 if raw in (0, 1, 2) else raw
    if kind == "replace":
        return 1 if raw == 2 else raw
    return raw


# ---------------------------------------------------------------------------
# 占位符：? → %s（跳过字符串字面量里的 ?，比原来的朴素替换更严）
# ---------------------------------------------------------------------------

def replace_placeholders(sql: str) -> str:
    """把 ``?`` 占位符换成 ``%s``，字符串字面量里的 ``?`` 不动。

    PostgreSQL 路径原来是朴素 ``str.replace``；换成字面量感知的版本后，
    对现有全部 SQL 的输出完全一致（审计确认没有字面量里带 ``?`` 的语句），
    只是多了一层保险。单引号转义（``''``）按 SQL 规则处理。
    """
    out = []
    in_string = False
    i = 0
    while i < len(sql):
        ch = sql[i]
        if in_string:
            out.append(ch)
            if ch == "'":
                if i + 1 < len(sql) and sql[i + 1] == "'":
                    out.append("'")
                    i += 2
                    continue
                in_string = False
            i += 1
            continue
        if ch == "'":
            in_string = True
            out.append(ch)
            i += 1
            continue
        if ch == "?":
            out.append("%s")
            i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


# ---------------------------------------------------------------------------
# 语句切分（迁移文件用；触发器 BEGIN...END 内的分号不能切）
# ---------------------------------------------------------------------------

def split_statements(text: str) -> list[str]:
    """按 ``sqlite3.complete_statement`` 切分 SQL（沿用 site_migrate 的做法）。

    只对 SQLite 源文件做切分（翻译在切分之后对每条语句做），因此
    MySQL 特有的分号规则不影响切分；触发器体内的分号不会误切。
    尾部不完整的语句抛错，不静默丢弃。
    """
    buffer = ""
    statements: list[str] = []
    for line in text.splitlines(keepends=True):
        buffer += line
        if sqlite3.complete_statement(buffer):
            if buffer.strip():
                statements.append(buffer.strip())
            buffer = ""
    if buffer.strip():
        # 尾部只剩注释/空白（如 001_ecosystem.sql 末尾的说明块）不算
        # “不完整语句”，忽略；真有 SQL 残句才抛错。
        if _strip_sql_comments(buffer):
            raise sqlite3.Error("SQL 语句不完整（缺少结尾分号）")
    return statements


# ---------------------------------------------------------------------------
# 异常翻译：让现有 except sqlite3.* 子句在 MySQL 上继续生效
# ---------------------------------------------------------------------------

def translate_error(exc: BaseException) -> BaseException:
    """把 PyMySQL 异常映射成对应的 ``sqlite3`` 异常类型。

    业务代码里有大量 ``except sqlite3.OperationalError`` /
    ``except sqlite3.IntegrityError``，还有按错误文本判断的逻辑
    （如 ``"no such table" in str(exc)``）。逐处改 except 子句风险大，
    因此在翻译层做映射（备选方案见设计文档）：
    - 1062 重复键 → ``sqlite3.IntegrityError("UNIQUE constraint failed: ...")``
    - 1146 表不存在 → ``sqlite3.OperationalError("no such table: ...")``
      （文本里保留 "no such table"，让现有字符串判断继续工作）
    - 1205/1213 锁等待超时/死锁 → ``OperationalError("database is locked ...")``
    - 其它 PyMySQL 错误 → ``OperationalError``（原文附后）
    - 非 PyMySQL 异常原样返回。
    """
    code = getattr(exc, "args", (None,))[0] if getattr(exc, "args", None) else None
    message = str(exc)
    if isinstance(code, int):
        if code == 1062:
            return sqlite3.IntegrityError(f"UNIQUE constraint failed: {message}")
        if code == 1146:
            table = _table_from_mysql_message(message) or "?"
            return sqlite3.OperationalError(f"no such table: {table} (MySQL 1146)")
        if code in (1205, 1213):
            return sqlite3.OperationalError(f"database is locked (MySQL {code})")
        return sqlite3.OperationalError(f"MySQL {code}: {message}")
    return exc


def _table_from_mysql_message(message: str):
    match = re.search(r"Table '([^']+)' doesn't exist", message)
    if not match:
        return None
    dotted = match.group(1)
    return dotted.split(".")[-1]


# ---------------------------------------------------------------------------
# SQL 翻译（MySQL）：translate_sql(sql, "mysql") -> list[str]
# ---------------------------------------------------------------------------

#: 保留字列名：代码库里以保留字做列名的只有 `key`（mt_feature_catalog.key、
#: eco_settings.key）。MySQL 里它必须加反引号，否则连 INSERT 的列名表都
#: 解析不过（sqlglot 与 MySQL 行为一致，见测试）。其它保留字列名若将来
#: 出现，在这里加，并补测试。
RESERVED_IDENTIFIERS = frozenset({"key"})
#: `key` 作关键字时的前词（不加反引号）：ON DUPLICATE KEY、PRIMARY KEY、
#: FOREIGN KEY、UNIQUE KEY。其余位置的 `key` 都是列名引用。
_RESERVED_KEYWORD_PREV_WORDS = frozenset({"duplicate", "primary", "foreign", "unique"})


def _strip_sql_comments(sql: str) -> str:
    """去掉 `--` 行注释（只处理注释，不动字符串字面量里的 `--`）。

    迁移文件里的注释会随 split_statements 粘在下一条语句前面；
    不去掉的话 `CREATE TABLE` 等正则匹配不到语句头，整条语句会
    原样放过翻译。注释只起说明作用，执行时不需要。
    """
    out = []
    in_string = False
    i = 0
    while i < len(sql):
        ch = sql[i]
        if in_string:
            out.append(ch)
            if ch == "'":
                if i + 1 < len(sql) and sql[i + 1] == "'":
                    out.append("'")
                    i += 2
                    continue
                in_string = False
            i += 1
            continue
        if ch == "'":
            in_string = True
            out.append(ch)
            i += 1
            continue
        if ch == "-" and i + 1 < len(sql) and sql[i + 1] == "-":
            while i < len(sql) and sql[i] != "\n":
                i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out).strip()


def _quote_reserved_identifiers(sql: str) -> str:
    """给保留字列名加反引号（只动标识符位置，不动关键字与字符串）。

    做法：按词切分，遇到保留字时看它的前一个有效词——是
    DUPLICATE / PRIMARY / FOREIGN / UNIQUE 时它是关键字（如
    `ON DUPLICATE KEY UPDATE`、`PRIMARY KEY`），否则是列名引用，
    加反引号（``key`` → `` `key` ``）。字符串字面量与已加反引号的
    标识符原样保留；`monkey` 这类包含 key 子串的词不受影响。
    """
    out = []
    i = 0
    n = len(sql)
    prev_word = ""
    while i < n:
        ch = sql[i]
        if ch == "'":
            j = i + 1
            while j < n:
                if sql[j] == "'":
                    if j + 1 < n and sql[j + 1] == "'":
                        j += 2
                        continue
                    j += 1
                    break
                j += 1
            out.append(sql[i:j])
            i = j
            continue
        if ch == "`":
            j = sql.find("`", i + 1)
            j = n if j == -1 else j + 1
            out.append(sql[i:j])
            i = j
            continue
        if ch.isalnum() or ch in ("_", "$"):
            j = i
            while j < n and (sql[j].isalnum() or sql[j] in ("_", "$")):
                j += 1
            word = sql[i:j]
            if word.lower() in RESERVED_IDENTIFIERS and prev_word.lower() not in _RESERVED_KEYWORD_PREV_WORDS:
                out.append(f"`{word}`")
            else:
                out.append(word)
            prev_word = word
            i = j
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def translate_sql(sql: str, dialect: str) -> list[str]:
    """翻译一条 SQL。

    - ``sqlite`` / ``postgres``：原样返回（本模块不碰这两条路径；
      PostgreSQL 的 ``?`` → ``%s`` 仍由调用方按原有方式处理）。
    - ``mysql``：返回翻译后的语句列表（0 条 = 跳过该语句，如 PRAGMA；
      1 条 = 常规；2 条 = 触发器 DROP + CREATE 等）。
    未枚举的形态抛 ``ValueError``（fail-closed，不猜）。
    """
    if dialect in ("sqlite", "postgres"):
        return [sql]
    if dialect != "mysql":
        raise ValueError(f"未知方言: {dialect!r}")
    text = _strip_sql_comments(sql.strip())
    if not text:
        return []
    return [_quote_reserved_identifiers(s) for s in _translate_mysql(text)]


def _translate_mysql(text: str) -> list[str]:
    """MySQL 翻译本体（不含注释剥离与保留字加引号，见 translate_sql）。"""
    upper = text.upper()

    # -- 事务 ---------------------------------------------------------------
    if re.fullmatch(r"BEGIN(\s+IMMEDIATE)?\s*;?", text, re.IGNORECASE):
        # SQLite 的 BEGIN IMMEDIATE 是“立即拿写锁”；MySQL 没有等价物，
        # 语义最接近的是 START TRANSACTION（InnoDB 按语句取行锁）。
        # 调用点保证这是新连接上的第一条语句，因此不存在“隐式提交掉
        # 已有写入”的风险（见设计文档）。
        return ["START TRANSACTION"]
    if re.fullmatch(r"(COMMIT|ROLLBACK)\s*;?", text, re.IGNORECASE):
        return [text.rstrip(";")]

    # -- PRAGMA（只翻译审计中出现的形态；其它一律报错）----------------------
    if upper.startswith("PRAGMA"):
        match = re.fullmatch(r"PRAGMA\s+table_info\(\s*([A-Za-z_][\w]*)\s*\)\s*;?", text, re.IGNORECASE)
        if match:
            table = match.group(1)
            # 返回 6 列，与 PRAGMA table_info 的列顺序对齐（cid, name, type,
            # notnull, dflt_value, pk），调用方取 row[1]（列名）/ row["name"]。
            return [
                "SELECT 0 AS cid, COLUMN_NAME AS name, COLUMN_TYPE AS type,"
                " IF(IS_NULLABLE='NO', 1, 0) AS notnull, COLUMN_DEFAULT AS dflt_value,"
                " IF(COLUMN_KEY='PRI', 1, 0) AS pk"
                " FROM INFORMATION_SCHEMA.COLUMNS"
                f" WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '{table}'"
                " ORDER BY ORDINAL_POSITION"
            ]
        if re.fullmatch(r"PRAGMA\s+foreign_keys\s*;?", text, re.IGNORECASE):
            return ["SELECT @@foreign_key_checks AS foreign_keys"]
        # 开关型 PRAGMA：schema.sql 首行就是 PRAGMA foreign_keys = ON；
        # MySQL 的等价物是 SET foreign_key_checks（会话级开关）。
        match = re.fullmatch(r"PRAGMA\s+foreign_keys\s*=\s*(ON|OFF)\s*;?", text, re.IGNORECASE)
        if match:
            return [f"SET foreign_key_checks = {'1' if match.group(1).upper() == 'ON' else '0'}"]
        raise ValueError(f"MySQL 不支持该 PRAGMA（未枚举形态）: {text!r}")

    # -- sqlite_master（只翻译审计中出现的三种形态）--------------------------
    if "sqlite_master" in text.lower():
        if re.search(r"SELECT\s+sql\s+FROM\s+sqlite_master", text, re.IGNORECASE):
            match = re.search(r"name\s*=\s*'([^']+)'", text, re.IGNORECASE)
            if not match:
                raise ValueError(f"无法解析的 sqlite_master 查询: {text!r}")
            return [f"SHOW CREATE TABLE {match.group(1)}"]
        match = re.fullmatch(
            r"SELECT\s+name\s+FROM\s+sqlite_master\s+WHERE\s+type\s*=\s*'table'"
            r"(?:\s+AND\s+name\s+LIKE\s*'([^']+)')?\s*;?",
            text, re.IGNORECASE,
        )
        if match:
            like = ""
            if match.group(1):
                # LIKE 里的 _ 也是通配符；按字面转义，只保留末尾的 %。
                pattern = match.group(1).replace("_", "\\_")
                like = f" AND TABLE_NAME LIKE '{pattern}'"
            return [
                "SELECT TABLE_NAME AS name FROM INFORMATION_SCHEMA.TABLES"
                " WHERE TABLE_SCHEMA = DATABASE() AND TABLE_TYPE = 'BASE TABLE'"
                + like
            ]
        raise ValueError(f"MySQL 不支持该 sqlite_master 查询（未枚举形态）: {text!r}")

    # -- 显式禁用的 SQLite 专属写法（审计确认代码库里没有，放哨兵）--------
    for banned in ("RETURNING", "WITHOUT ROWID", "VACUUM", "ATTACH", "GLOB",
                   "json_extract", "last_insert_rowid"):
        if re.search(rf"\b{banned}\b", text, re.IGNORECASE):
            raise ValueError(f"MySQL 不支持该写法（未枚举形态）: {banned} in {text!r}")

    # -- DDL -----------------------------------------------------------------
    if re.match(r"CREATE\s+TABLE\b", text, re.IGNORECASE):
        return [_translate_create_table(text)]
    if re.match(r"CREATE\s+(UNIQUE\s+)?INDEX\b", text, re.IGNORECASE):
        return _translate_create_index(text)
    if re.match(r"CREATE\s+(OR\s+REPLACE\s+)?VIEW\b", text, re.IGNORECASE):
        # MySQL 没有 CREATE VIEW IF NOT EXISTS；OR REPLACE 是等价写法
        # （视图不存在时创建，存在时替换；迁移有版本门，不会误删）。
        translated = re.sub(r"CREATE\s+VIEW\s+IF\s+NOT\s+EXISTS",
                            "CREATE OR REPLACE VIEW", text, flags=re.IGNORECASE)
        translated = re.sub(r"CREATE\s+OR\s+REPLACE\s+VIEW",
                            "CREATE OR REPLACE VIEW", translated, flags=re.IGNORECASE)
        return [translated.rstrip(";")]
    if re.match(r"CREATE\s+TRIGGER\b", text, re.IGNORECASE):
        return _translate_create_trigger(text)
    if re.match(r"ALTER\s+TABLE\b", text, re.IGNORECASE):
        # MySQL 没有 ADD COLUMN IF NOT EXISTS；调用方先查列是否存在，
        # 这里只去掉语法糖，重复列由 DDL 幂等容忍（1060）兜底。
        translated = re.sub(r"\s+ADD\s+COLUMN\s+IF\s+NOT\s+EXISTS",
                            " ADD COLUMN", text, flags=re.IGNORECASE)
        # TEXT 列默认值加括号（MySQL 1101：BLOB/TEXT 不允许普通默认值）。
        translated = _wrap_text_default(translated)
        return [translated.rstrip(";")]
    if re.match(r"(DROP\s+TABLE|DROP\s+INDEX|DROP\s+TRIGGER)\b", text, re.IGNORECASE):
        return [text.rstrip(";")]

    # -- DML -----------------------------------------------------------------
    translated = text
    # COLLATE NOCASE：MySQL 侧列的排序规则是 utf8mb4_unicode_ci（不区分
    # 大小写），比较天然不区分大小写，去掉即可。注意：这依赖 DDL 翻译
    # 给 email 类列用 CI 排序规则（默认即是），测试里有断言。
    translated = re.sub(r"\s+COLLATE\s+NOCASE\b", "", translated, flags=re.IGNORECASE)
    # SQLite 的 MAX/MIN 是双态函数（多参数=标量取最值）；MySQL 只有聚合
    # 形态，多参数标量写法要翻成 GREATEST/LEAST（否则报 1064）。
    translated = _translate_scalar_min_max(translated)
    if re.match(r"INSERT\s+OR\s+IGNORE\b", translated, re.IGNORECASE):
        translated = re.sub(r"^INSERT\s+OR\s+IGNORE\b", "INSERT IGNORE",
                            translated, count=1, flags=re.IGNORECASE)
        return [translated.rstrip(";")]
    if re.match(r"INSERT\s+OR\s+REPLACE\b", translated, re.IGNORECASE):
        # MySQL 原生就有 REPLACE INTO，语义与 INSERT OR REPLACE 一致
        # （冲突行先删后插）。
        translated = re.sub(r"^INSERT\s+OR\s+REPLACE\b", "REPLACE",
                            translated, count=1, flags=re.IGNORECASE)
        return [translated.rstrip(";")]
    if re.search(r"\bON\s+CONFLICT\b", translated, re.IGNORECASE):
        return [_translate_upsert(translated)]
    return [translated.rstrip(";")]


def _translate_scalar_min_max(sql: str) -> str:
    """多参数标量 ``MAX(a,b,...)`` / ``MIN(a,b,...)`` → ``GREATEST`` / ``LEAST``。

    SQLite 的 MAX/MIN 是双态函数：单参数是聚合，多参数是标量取最值；
    MySQL 的 MAX/MIN 只有聚合格式（多参数报 1064，2026-12-07 实测
    013_balance_floor_zero.sql 的 ``MAX(balance,0)`` 触发），标量形态
    的等价物是 ``GREATEST``/``LEAST``。只改写多参数调用（单参数聚合
    原样保留），字符串字面量里的内容不动。
    """
    func = re.compile(r"(MAX|MIN)\s*\(", re.IGNORECASE)
    out: list[str] = []
    i = 0
    in_string = False
    while i < len(sql):
        ch = sql[i]
        if in_string:
            out.append(ch)
            if ch == "'":
                if i + 1 < len(sql) and sql[i + 1] == "'":
                    out.append("'")
                    i += 2
                    continue
                in_string = False
            i += 1
            continue
        if ch == "'":
            in_string = True
            out.append(ch)
            i += 1
            continue
        prev_ok = i == 0 or not (sql[i - 1].isalnum() or sql[i - 1] == "_")
        match = func.match(sql, i) if prev_ok else None
        if not match:
            out.append(ch)
            i += 1
            continue
        # 找匹配右括号（含嵌套括号与字符串字面量）。
        j = match.end()
        depth = 1
        inner_in_string = False
        k = j
        while k < len(sql) and depth > 0:
            c2 = sql[k]
            if inner_in_string:
                if c2 == "'":
                    if k + 1 < len(sql) and sql[k + 1] == "'":
                        k += 2
                        continue
                    inner_in_string = False
                k += 1
                continue
            if c2 == "'":
                inner_in_string = True
            elif c2 == "(":
                depth += 1
            elif c2 == ")":
                depth -= 1
            k += 1
        if depth != 0:
            # 括号不配对：原样输出函数名部分，交由 MySQL 大声报错。
            out.append(sql[i:match.end()])
            i = match.end()
            continue
        args = _split_top_level_commas(sql[j:k - 1])
        if len(args) > 1:
            out.append(
                "GREATEST(" if match.group(1).upper() == "MAX" else "LEAST("
            )
            out.append(sql[j:k - 1])
            out.append(")")
        else:
            out.append(sql[i:k])
        i = k
    return "".join(out)


def _translate_upsert(sql: str) -> str:
    """INSERT ... ON CONFLICT → MySQL 的 ON DUPLICATE KEY UPDATE。

    两种形态（审计已枚举全部出现点）：
    - ``ON CONFLICT(...) DO NOTHING``：
      有冲突目标时用等价的空操作更新（``ON DUPLICATE KEY UPDATE <首列>=<首列>``，
      只在唯一键冲突时触发，语义与 DO NOTHING 一致；rowcount 仍是
      插入 1 / 冲突 0，与 SQLite 对齐）；
      无冲突目标时用 ``INSERT IGNORE``（冲突键未知，无法定向空操作；
      风险是 IGNORE 会同时吞掉非唯一键错误——这些语句都是单行全字段
      插入，唯一可能失败的就是唯一键冲突，见设计文档）。
    - ``ON CONFLICT(...) DO UPDATE SET ...``：
      用 MySQL 8.0.19+ 的别名写法 ``INSERT ... AS new ON DUPLICATE KEY
      UPDATE ...``，``excluded.<列>`` → ``new.<列>``，``<表>.<列>`` → ``<列>``
      （ON DUPLICATE KEY UPDATE 子句里无限定列名即指目标表）。
      不用 ``VALUES()`` 函数：它在 MySQL 8.0.20 起已废弃。
    其它形态（RETURNING、WHERE 子句等）一律抛错。
    """
    # 迁移文件里的语句带结尾分号（split_statements 保留它），先去掉再匹配。
    sql = sql.strip().rstrip(";").strip()
    match = re.search(
        r"^(?P<head>INSERT\s+INTO\s+.+?)\s+ON\s+CONFLICT\s*"
        r"(?:\((?P<target>[^)]*)\))?\s+DO\s+"
        r"(?P<action>NOTHING|UPDATE\s+SET\s+(?P<assignments>.+))$",
        sql, re.IGNORECASE | re.DOTALL,
    )
    if not match:
        raise ValueError(f"无法翻译的 ON CONFLICT 形态: {sql!r}")
    head = match.group("head").strip()
    target = (match.group("target") or "").strip()
    action = match.group("action").strip()
    if action.upper() == "NOTHING":
        if target:
            first_col = target.split(",")[0].strip()
            # 自赋值右侧必须限定目标表名：MySQL 8.0.19+ 在带 AS new 别名时，
            # ON DUPLICATE KEY UPDATE 里的裸列名会在主表与别名 new 之间
            # 歧义（报 1052，2026-12-07 实测 mt_legacy_rights_map.legacy_key
            # 触发）；``<表>.<列>`` 明确表示取已存在行的值，与 DO NOTHING
            # 语义一致（冲突行不被修改）。
            table_match = re.match(r"INSERT\s+INTO\s+([A-Za-z_][\w]*)", head,
                                   re.IGNORECASE)
            table = table_match.group(1) if table_match else None
            qualified = f"{table}.{first_col}" if table else first_col
            return f"{head} AS new ON DUPLICATE KEY UPDATE {first_col}={qualified}"
        return re.sub(r"^INSERT\s+INTO\b", "INSERT IGNORE INTO", head,
                      count=1, flags=re.IGNORECASE)
    assignments = match.group("assignments").strip()
    if not assignments:
        raise ValueError(f"DO UPDATE 缺少 SET 子句: {sql!r}")
    if _has_top_level_keyword(assignments, "WHERE"):
        raise ValueError(f"DO UPDATE 不支持 WHERE 子句（未枚举形态）: {sql!r}")
    new_assignments = []
    for part in _split_top_level_commas(assignments):
        part = part.strip()
        # excluded.<列> → new.<列>；<表>.<列> → <列>（只处理非字符串部分，
        # 避免改动 '...' 字面量里的点号）。
        new_assignments.append(_rewrite_upsert_assignment(part))
    return f"{head} AS new ON DUPLICATE KEY UPDATE " + ", ".join(new_assignments)


def _rewrite_upsert_assignment(part: str) -> str:
    """重写 DO UPDATE 的一条赋值：只改非字符串字面量部分。

    把赋值按“代码段 / 字符串字面量段”切开，只对代码段做
    ``excluded.<列>`` → ``new.<列>`` 与 ``<表>.<列>`` → ``<列>`` 的替换，
    字面量（例如 ``'owner'``、``'a.b'``）原样保留。
    """
    segments: list[tuple[bool, str]] = []  # (is_code, text)
    buf: list[str] = []
    in_string = False
    i = 0
    while i < len(part):
        ch = part[i]
        if in_string:
            buf.append(ch)
            if ch == "'":
                if i + 1 < len(part) and part[i + 1] == "'":
                    buf.append("'")
                    i += 2
                    continue
                segments.append((False, "".join(buf)))
                buf = []
                in_string = False
            i += 1
            continue
        if ch == "'":
            if buf:
                segments.append((True, "".join(buf)))
                buf = []
            in_string = True
            buf.append(ch)
            i += 1
            continue
        buf.append(ch)
        i += 1
    if buf:
        segments.append((not in_string, "".join(buf)))
    return "".join(_rewrite_upsert_code(text) if is_code else text
                   for is_code, text in segments)


def _rewrite_upsert_code(code: str) -> str:
    # 先把 excluded.<列> 换成 new.<列>，再剥其它表限定词；剥的时候用
    # 否定前瞻保住 new.（否则 new.revoked_at 会被剥成 revoked_at，
    # ON DUPLICATE KEY UPDATE 就变成“把列设成它自己”，更新悄悄丢失）。
    code = re.sub(r"\bexcluded\.([A-Za-z_][\w]*)", r"new.\1", code)
    code = re.sub(r"\b(?!new\b)[A-Za-z_][\w]*\.([A-Za-z_][\w]*)", r"\1", code)
    return code


def _has_top_level_keyword(text: str, keyword: str) -> bool:
    """文本里是否在顶层（括号深度 0 且不在字符串里）出现某关键字。"""
    depth = 0
    in_string = False
    i = 0
    upper = text.upper()
    target = keyword.upper()
    while i < len(text):
        ch = text[i]
        if in_string:
            if ch == "'":
                if i + 1 < len(text) and text[i + 1] == "'":
                    i += 2
                    continue
                in_string = False
            i += 1
            continue
        if ch == "'":
            in_string = True
            i += 1
            continue
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if depth == 0 and upper.startswith(target, i):
            before = text[i - 1] if i > 0 else " "
            after = text[i + len(target)] if i + len(target) < len(text) else " "
            if not (before.isalnum() or before == "_") and not (after.isalnum() or after == "_"):
                return True
        i += 1
    return False


def _split_top_level_commas(text: str) -> list[str]:
    """按顶层逗号切分（括号深度为 0 且不在字符串里才切）。"""
    parts: list[str] = []
    depth = 0
    in_string = False
    buf = []
    i = 0
    while i < len(text):
        ch = text[i]
        if in_string:
            buf.append(ch)
            if ch == "'":
                if i + 1 < len(text) and text[i + 1] == "'":
                    buf.append("'")
                    i += 2
                    continue
                in_string = False
            i += 1
            continue
        if ch == "'":
            in_string = True
            buf.append(ch)
            i += 1
            continue
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(buf))
            buf = []
            i += 1
            continue
        buf.append(ch)
        i += 1
    if buf:
        parts.append("".join(buf))
    return parts


# ---------------------------------------------------------------------------
# DDL 翻译
# ---------------------------------------------------------------------------

def _varchar_len(column: str) -> int:
    return TEXT_KEY_LEN_OVERRIDES.get(column, TEXT_KEY_LEN)


def _extract_column_checks(rest: str) -> tuple[str, list[str]]:
    """把列定义尾部的 CHECK(...) 摘出来（列级 → 表级提升）。

    MySQL 8.0.16+ 规定**列级** CHECK 只能引用本列，引用其它列报
    3813（2026-12-07 实测 mt_plans.token_hard_limit >= token_soft_limit
    触发）；SQLite 无此限制。提升为表级 CHECK 后两端语义一致
    （MySQL 表级 CHECK 允许跨列引用，SQLite 本就两者都支持）。
    """
    checks: list[str] = []
    out: list[str] = []
    i = 0
    while i < len(rest):
        if rest.startswith("CHECK", i) and (i == 0 or rest[i - 1] in " \t\n"):
            j = i + len("CHECK")
            while j < len(rest) and rest[j] in " \t":
                j += 1
            if j < len(rest) and rest[j] == "(":
                depth = 0
                k = j
                while k < len(rest):
                    if rest[k] == "(":
                        depth += 1
                    elif rest[k] == ")":
                        depth -= 1
                        if depth == 0:
                            break
                    k += 1
                checks.append(rest[j : k + 1])
                i = k + 1
                continue
        out.append(rest[i])
        i += 1
    cleaned = re.sub(r"\s+", " ", "".join(out)).strip()
    return cleaned, checks


def _wrap_text_default(sql: str) -> str:
    """TEXT 列默认值加括号（列级/建表/加列统一处理）。

    MySQL 8.0 不允许 BLOB/TEXT/JSON 列声明普通默认值（报 1101，
    2026-12-07 实测 mt_quota_ledger.metering_state 触发）；官方等价
    写法是表达式默认值 ``DEFAULT ('...')``（8.0.13+ 支持）。SQLite
    不接受括号表达式默认值，因此只在 MySQL 方言路径调用。
    """
    return re.sub(
        r"\b(TEXT(?:\s+NOT\s+NULL)?\s+DEFAULT\s+)"
        r"('(?:[^']|'')*'|-?\d+(?:\.\d+)?)",
        lambda m: f"{m.group(1)}({m.group(2)})",
        sql,
        flags=re.IGNORECASE,
    )


def _translate_create_table(sql: str) -> str:
    """CREATE TABLE 的 SQLite → MySQL 翻译。

    规则（审计已覆盖全部建表语句）：
    - ``TEXT PRIMARY KEY`` / ``TEXT ... UNIQUE``（行内）→ ``VARCHAR(n)``
      （n 见 ``_varchar_len``；MySQL 的 TEXT 列不能做主键/唯一键）。
    - 表级 ``PRIMARY KEY(a,b)`` / ``UNIQUE(a,b)`` 引用的 TEXT 列同样转
      ``VARCHAR(n)``（否则建表报 1170）；复合键总长由测试逐表断言。
    - 带 ``REFERENCES`` 的 TEXT 列转 ``VARCHAR(n)``（外键两端类型与长度
      必须一致，否则报 3780；被引主键侧用同一长度函数，天然一致）。
    - ``INTEGER PRIMARY KEY AUTOINCREMENT``（含不带 AUTOINCREMENT 的
      ``INTEGER PRIMARY KEY``）→ ``BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY``
      （BIGINT 防审计类表自增溢出；值是服务端生成的序号，类型放宽安全）。
    - ``INDEXED_TEXT_COLUMNS`` 白名单内的 TEXT 列转 ``VARCHAR(n)``
      （普通二级索引引用的 TEXT 列；MySQL 无键长 TEXT 进索引报 1170）。
    - ``COLLATE NOCASE`` 去掉（列默认用表级 utf8mb4_unicode_ci）。
    - 其它列（TEXT / INTEGER / BIGINT / REAL / BLOB）原样保留；
      表级约束（PRIMARY KEY(a,b) / UNIQUE / CHECK / FOREIGN KEY）原样保留。
    - 末尾加 ``ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
      COLLATE=utf8mb4_unicode_ci``（InnoDB 才有行锁与外键；排序规则
      让不写 COLLATE 的比较默认不区分大小写，与 SQLite NOCASE 口径对齐）。
    """
    match = re.match(
        r"CREATE\s+TABLE\s+(IF\s+NOT\s+EXISTS\s+)?"
        r"(?P<name>[A-Za-z_][\w]*)\s*\((?P<body>.*)\)\s*;?\s*$",
        sql, re.IGNORECASE | re.DOTALL,
    )
    if not match:
        raise ValueError(f"无法翻译的 CREATE TABLE 形态: {text!r}")
    name = match.group("name")
    body = match.group("body")
    raw_items = _split_top_level_commas(body)
    # 先扫表级约束，收集“必须变 VARCHAR 的列”：
    # ① 表级 PRIMARY KEY(a,b) / UNIQUE(a,b) 引用的 TEXT 列（MySQL 的 TEXT
    #    列不能进键，且无长度的 TEXT 在键里会报 1170）；
    # ② 带 REFERENCES 的 TEXT 列（外键列必须与被引主键同类型同长度，
    #    否则报 3780；被引主键是 TEXT PRIMARY KEY → VARCHAR(128)）。
    key_cols: set[str] = set()
    fk_cols: set[str] = set()
    for item in raw_items:
        stripped = item.strip()
        upper = stripped.upper()
        # 同上：startswith 缺词边界会误吞以 UNIQUE 开头的列名，改用正则。
        if re.match(r"(?:PRIMARY\s+KEY|UNIQUE)\b", upper):
            cols_match = re.search(r"\(([^)]*)\)", stripped)
            if cols_match:
                key_cols.update(c.strip() for c in cols_match.group(1).split(","))
            continue
        col_match = re.match(r"([A-Za-z_][\w]*)\s+", stripped)
        if col_match and re.search(r"\bREFERENCES\b", stripped, re.IGNORECASE):
            fk_cols.add(col_match.group(1))
    items = [
        _wrap_text_default(_translate_column_def(item, key_cols, fk_cols))
        for item in raw_items
    ]
    # 列级 CHECK 提升为表级（MySQL 8.0 列级 CHECK 引用其它列报 3813；
    # 表级 CHECK 无此限制，SQLite 两种形态语义一致）。
    promoted: list[str] = []
    final_items: list[str] = []
    for item in items:
        first = item.lstrip().upper()
        # 同上：带词边界的正则，避免 checkin_date 类列名被误判。
        if re.match(r"(?:PRIMARY\s+KEY|UNIQUE|CHECK|FOREIGN\s+KEY|CONSTRAINT)\b", first):
            final_items.append(item)
            continue
        m2 = re.match(r"(?P<name>[A-Za-z_][\w]*)\s+(?P<rest>.*)$", item, re.DOTALL)
        if not m2:
            final_items.append(item)
            continue
        cleaned_rest, col_checks = _extract_column_checks(m2.group("rest"))
        if not col_checks:
            final_items.append(item)
            continue
        final_items.append(f"{m2.group('name')} {cleaned_rest}")
        promoted.extend(f"CHECK {c}" for c in col_checks)
    final_items.extend(promoted)
    joined = ",\n    ".join(final_items)
    return (
        f"CREATE TABLE IF NOT EXISTS {name} (\n    {joined}\n)"
        " ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci"
    )


def _translate_column_def(item: str, key_cols: set[str] | None = None, fk_cols: set[str] | None = None) -> str:
    stripped = item.strip()
    upper = stripped.upper()
    # 判定表级约束必须用带词边界的正则：startswith("CHECK") 会把
    # checkin_date 这类以 check 开头的列名误判为 CHECK 约束，直接跳过
    # 类型转换（2026-12-07 实测 mt_checkins.checkin_date 因此未被转成
    # VARCHAR，建表报 1170）。
    if re.match(r"(?:PRIMARY\s+KEY|UNIQUE|CHECK|FOREIGN\s+KEY|CONSTRAINT)\b", upper):
        return re.sub(r"\s+COLLATE\s+NOCASE\b", "", stripped, flags=re.IGNORECASE)
    match = re.match(r"(?P<name>[A-Za-z_][\w]*)\s+(?P<rest>.*)$", stripped, re.DOTALL)
    if not match:
        return stripped
    col = match.group("name")
    rest = match.group("rest").strip()
    original_rest = rest
    rest = re.sub(r"\s+COLLATE\s+NOCASE\b", "", rest, flags=re.IGNORECASE)
    tokens = rest.split(None, 1)
    type_token = tokens[0].upper() if tokens else ""
    tail = tokens[1] if len(tokens) > 1 else ""
    key_cols = key_cols or set()
    fk_cols = fk_cols or set()
    if type_token == "TEXT" and (
        col in key_cols or col in fk_cols
        or col in INDEXED_TEXT_COLUMNS
        or re.search(r"\b(PRIMARY\s+KEY|UNIQUE)\b", tail, re.IGNORECASE)
    ):
        # VARCHAR 长度按列名取（见 _varchar_len），与被引主键侧用同一函数，
        # 因此外键两端长度天然一致；复合键总长由测试逐表断言 ≤ 3072 字节。
        return f"{col} VARCHAR({_varchar_len(col)}) {tail}".strip()
    if type_token == "INTEGER" and col.endswith("_ms"):
        # 毫秒时间戳是 13 位整数（约 1.8e12），超出 MySQL INT 上限
        # （约 2.1e9）报 1264（2026-12-07 实测 buyer_identity.created_at_ms
        # 触发）；SQLite 的 INTEGER 是 8 字节无此问题，仅 MySQL 侧放宽。
        return f"{col} BIGINT {tail}".strip()
    if type_token == "INTEGER" and re.search(r"\bPRIMARY\s+KEY\b", tail, re.IGNORECASE):
        tail = re.sub(r"\bAUTOINCREMENT\b", "", tail, flags=re.IGNORECASE).strip()
        tail = re.sub(r"\s+", " ", tail)
        return f"{col} BIGINT NOT NULL AUTO_INCREMENT {tail}".strip()
    if rest != original_rest:
        # 仅 COLLATE NOCASE 被去掉的普通列：返回清理后的定义，而不是
        # 原文（否则 COLLATE NOCASE 会残留到 MySQL 里）。
        return f"{col} {rest}".strip()
    return stripped


def _translate_create_index(sql: str) -> list[str]:
    """CREATE [UNIQUE] INDEX 的翻译。

    - 普通索引：去掉 ``IF NOT EXISTS``（MySQL 不支持；重跑由版本门 +
      DDL 幂等容忍兜底）。
    - 部分唯一索引（``WHERE ...``）：MySQL 不支持 WHERE 索引，按谓词形态
      翻译（见 ``_translate_partial_unique_index``）：
      ``IS NOT NULL`` → 普通唯一索引（MySQL 的唯一键本来就允许多个 NULL）；
      ``<> ''`` / ``= '字面量'`` → 生成列 + 唯一索引。
    """
    match = re.match(
        r"CREATE\s+(?P<unique>UNIQUE\s+)?INDEX\s+(IF\s+NOT\s+EXISTS\s+)?"
        r"(?P<name>[A-Za-z_][\w]*)\s+ON\s+(?P<table>[A-Za-z_][\w]*)\s*"
        r"\((?P<cols>[^)]*)\)\s*(?:WHERE\s+(?P<where>.+?))?\s*;?\s*$",
        sql, re.IGNORECASE | re.DOTALL,
    )
    if not match:
        raise ValueError(f"无法翻译的 CREATE INDEX 形态: {text!r}")
    unique = bool(match.group("unique"))
    name = match.group("name")
    table = match.group("table")
    cols = match.group("cols").strip()
    where = (match.group("where") or "").strip()
    if not where:
        prefix = "CREATE UNIQUE INDEX" if unique else "CREATE INDEX"
        return [f"{prefix} {name} ON {table}({cols})"]
    if not unique:
        raise ValueError(f"MySQL 不支持带 WHERE 的非唯一索引: {text!r}")
    return _translate_partial_unique_index(name, table, cols, where)


def _translate_partial_unique_index(name: str, table: str, cols: str, where: str) -> list[str]:
    """部分唯一索引 → 生成列 + 唯一索引（MySQL 没有 WHERE 索引）。

    三种谓词（审计已枚举全部出现点）：
    - ``<列> IS NOT NULL``：直接退化成普通唯一索引（MySQL 唯一键允许多个
      NULL，语义与 SQLite 的部分索引一致）。
    - ``<列> <> ''``：生成列 ``NULLIF(<列>, '')``，谓词不成立时为 NULL，
      唯一键不约束 NULL 行；成立时按原列值约束。
    - ``<列> = '<字面量>'``：生成列 ``IF(<列>='<字面量>', <键表达式>, NULL)``，
      单列时键表达式就是该列，多列时用 ``CONCAT(... CHAR(31) ...)`` 拼
      （0x1f 不会出现在 UUID/枚举值里）。
    生成列名 ``__uq_<索引名>``（MySQL 标识符上限 64 字符，审计中最长的
    索引名 33 字符，安全）。
    """
    col_list = [c.strip() for c in cols.split(",")]
    is_not_null = re.fullmatch(r"([A-Za-z_][\w]*)\s+IS\s+NOT\s+NULL", where, re.IGNORECASE)
    if is_not_null:
        return [f"CREATE UNIQUE INDEX {name} ON {table}({cols})"]
    not_empty = re.fullmatch(r"([A-Za-z_][\w]*)\s*(?:<>|!=)\s*''", where, re.IGNORECASE)
    if not_empty:
        col = not_empty.group(1)
        gen_col = f"__uq_{name}"
        new_cols = ", ".join(gen_col if c == col else c for c in col_list)
        return [
            f"ALTER TABLE {table} ADD COLUMN {gen_col} VARCHAR(191)"
            f" GENERATED ALWAYS AS (NULLIF({col}, '')) STORED",
            f"CREATE UNIQUE INDEX {name} ON {table}({new_cols})",
        ]
    equals = re.fullmatch(r"([A-Za-z_][\w]*)\s*=\s*'([^']*)'", where, re.IGNORECASE)
    if equals:
        col, literal = equals.group(1), equals.group(2)
        gen_col = f"__uq_{name}"
        if len(col_list) == 1:
            key_expr = col_list[0]
            gen_type = "VARCHAR(191)"
        else:
            key_expr = "CONCAT(" + ", CHAR(31), ".join(col_list) + ")"
            gen_type = "VARCHAR(512)"
        new_cols = gen_col
        return [
            f"ALTER TABLE {table} ADD COLUMN {gen_col} {gen_type}"
            f" GENERATED ALWAYS AS (IF({col}='{literal}', {key_expr}, NULL)) STORED",
            f"CREATE UNIQUE INDEX {name} ON {table}({new_cols})",
        ]
    raise ValueError(f"无法翻译的部分唯一索引谓词: WHERE {where!r}")


def _translate_create_trigger(sql: str) -> list[str]:
    """CREATE TRIGGER（append-only 防篡改触发器）的翻译。

    SQLite 形态（审计中全部是这一形态）：
    ``CREATE TRIGGER IF NOT EXISTS <名> BEFORE <UPDATE|DELETE> ON <表>
    BEGIN SELECT RAISE(ABORT, '<表> is append-only'); END;``
    MySQL 没有 ``IF NOT EXISTS`` 和 ``RAISE``，等价写法是先
    ``DROP TRIGGER IF EXISTS`` 再建 ``SIGNAL SQLSTATE '45000'`` 触发器。
    其它触发器形态一律抛错。
    """
    match = re.match(
        r"CREATE\s+TRIGGER\s+(IF\s+NOT\s+EXISTS\s+)?"
        r"(?P<name>[A-Za-z_][\w]*)\s+BEFORE\s+(?P<event>UPDATE|DELETE)\s+ON\s+"
        r"(?P<table>[A-Za-z_][\w]*)\s+BEGIN\s+SELECT\s+RAISE\(ABORT,\s*'(?P<msg>[^']*)'\)\s*;\s*END\s*;?\s*$",
        sql, re.IGNORECASE | re.DOTALL,
    )
    if not match:
        raise ValueError(f"无法翻译的 CREATE TRIGGER 形态: {sql!r}")
    name = match.group("name")
    event = match.group("event").upper()
    table = match.group("table")
    msg = match.group("msg")
    return [
        f"DROP TRIGGER IF EXISTS {name}",
        f"CREATE TRIGGER {name} BEFORE {event} ON {table} FOR EACH ROW"
        f" BEGIN SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = '{msg}'; END",
    ]


# ---------------------------------------------------------------------------
# 内省 SQL（供迁移代码的方言分支使用）
# ---------------------------------------------------------------------------

def table_columns_query(dialect: str, table: str) -> str:
    """返回“某表全部列名”的查询（调用方取 row[1] 或 row["name"]）。"""
    if dialect == "mysql":
        return (
            "SELECT COLUMN_NAME AS name FROM INFORMATION_SCHEMA.COLUMNS"
            f" WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '{table}'"
            " ORDER BY ORDINAL_POSITION"
        )
    if dialect == "postgres":
        return (
            "SELECT column_name AS name FROM information_schema.columns"
            f" WHERE table_name = '{table}'"
            " AND table_schema = ANY(current_schemas(false))"
        )
    return f"PRAGMA table_info({table})"


def table_names_query(dialect: str) -> str:
    """返回“全部表名”的查询（调用方取 row[0] 或 row["name"]）。"""
    if dialect == "mysql":
        return (
            "SELECT TABLE_NAME AS name FROM INFORMATION_SCHEMA.TABLES"
            " WHERE TABLE_SCHEMA = DATABASE() AND TABLE_TYPE = 'BASE TABLE'"
        )
    if dialect == "postgres":
        return (
            "SELECT table_name AS name FROM information_schema.tables"
            " WHERE table_schema = ANY(current_schemas(false))"
        )
    return "SELECT name FROM sqlite_master WHERE type='table'"


def table_columns(connection, table: str) -> set:
    """某表的列名集合（方言自适应；查不到返回空集，不抛错）。"""
    dialect = getattr(connection, "dialect", "sqlite")
    try:
        rows = connection.execute(table_columns_query(dialect, table)).fetchall()
    except Exception:
        return set()
    names = set()
    for row in rows:
        try:
            names.add(row["name"])
        except (TypeError, IndexError, KeyError):
            names.add(row[1])
    return names


def table_names(connection) -> set:
    """全部表名集合（方言自适应；查不到返回空集）。"""
    dialect = getattr(connection, "dialect", "sqlite")
    try:
        rows = connection.execute(table_names_query(dialect)).fetchall()
    except Exception:
        return set()
    names = set()
    for row in rows:
        try:
            names.add(row["name"])
        except (TypeError, IndexError, KeyError):
            names.add(row[0])
    return names
