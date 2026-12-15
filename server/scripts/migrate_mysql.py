#!/usr/bin/env python3
"""SQLite -> MySQL 数据迁移工具（建库 / 迁移 / 校验 / 回滚）。

在 server/ 目录下运行，DATABASE_URL 指向目标 MySQL：

  # 1. 建库 + 在空 MySQL 库上跑与应用启动相同的全套迁移（幂等，可重跑）
  python scripts/migrate_mysql.py schema --mysql-url mysql://user:pass@127.0.0.1:3306/marguerite
  # 2. 复制数据（先给源 SQLite 做快照，再按外键拓扑序逐表复制，复制完立即校验）
  python scripts/migrate_mysql.py data --sqlite-url sqlite:///opt/marguerite/server/data/site.db \\
      --mysql-url mysql://user:pass@127.0.0.1:3306/marguerite
  # 3. 单独校验（行数 + 校验和，任一表不符即非零退出）
  python scripts/migrate_mysql.py verify --sqlite-url ... --mysql-url ...
  # 4. 回滚（只打印回滚步骤；--apply 也不动源库，--restart 才重启服务）
  python scripts/migrate_mysql.py rollback --snapshot /var/backups/marguerite/pre-mysql-<ts>.db --confirm

设计要点（详见 docs/design/mysql-migration-2026-11-30.md）：
- 迁移只读源 SQLite，**从不写它**：回滚 = 把 DATABASE_URL 指回 SQLite +
  重启服务；快照只是保险（万一切换后 SQLite 又被写过）。
- 复制按外键拓扑序（父表先行），外键约束全程开启；出现环时才退到
  foreign_key_checks=0 并大声警告，校验仍会逐表比对。
- 校验和是行级 sha256（行按 repr 排序后逐行拼接；单机小库假设，
  源库行数以万计，见设计文档）；校验和不符的表会逐项列出。
- 所有失败都大声退出（非零码 + 表名 + 原因），不静默通过。
- 本脚本不依赖 fastapi：只 import 轻量模块（app.db / app.site_migrate /
  app.marketplace.db / app.ecosystem.db / app.multitenant.db /
  app.gateway.db / app.commerce.db / app.buyer_identity）。
"""
from __future__ import annotations

import argparse
from contextlib import closing
import hashlib
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import sys
from datetime import datetime, timezone

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app import sqlcompat  # noqa: E402
from app.db import connect as app_connect  # noqa: E402

BATCH_SIZE = 500
DEFAULT_SNAPSHOT_DIR = Path("/var/backups/marguerite")


# ---------------------------------------------------------------------------
# 连接
# ---------------------------------------------------------------------------

def connect_mysql(mysql_url: str):
    """目标 MySQL 连接（经 sqlcompat 翻译的 Connection 包装）。"""
    return app_connect(mysql_url)


def connect_sqlite(sqlite_url: str):
    path = sqlite_url.removeprefix("sqlite:///")
    connection = sqlite3.connect(path)
    connection.row_factory = sqlite3.Row
    return connection


# ---------------------------------------------------------------------------
# schema：建库 + 全套迁移
# ---------------------------------------------------------------------------

def create_database_if_missing(mysql_url: str) -> None:
    """建库（不存在时）：utf8mb4 + unicode_ci，与翻译层 DDL 一致。"""
    params = sqlcompat.parse_database_url(mysql_url)
    database = params["database"]
    if not re.fullmatch(r"[A-Za-z0-9_]+", database):
        raise ValueError(f"MySQL 库名只能是字母/数字/下划线: {database!r}")
    try:
        import pymysql
    except ImportError as exc:
        raise RuntimeError("MySQL 方言需要 PyMySQL（pip install PyMySQL==1.2.4）") from exc
    try:
        raw = pymysql.connect(
            host=params["host"], port=params["port"], user=params["user"],
            password=params["password"], charset=params["charset"],
            autocommit=True, connect_timeout=10,
        )
    except Exception as exc:
        # 映射成 sqlite3.OperationalError（与 Database._connect 一致），
        # 错误文本只含主机/端口，不含口令。
        raise sqlcompat.translate_error(exc) from exc
    try:
        with raw.cursor() as cursor:
            cursor.execute(
                f"CREATE DATABASE IF NOT EXISTS `{database}` "
                "CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci"
            )
    finally:
        raw.close()
    print(f"database_created_or_exists={database}")


def run_schema(mysql_url: str) -> None:
    """在 MySQL 库上跑与应用启动相同的全套迁移（幂等，可重跑）。"""
    create_database_if_missing(mysql_url)
    from app.multitenant.db import Database, migrate_connection  # noqa: F401
    from app.site_migrate import assert_site_schema, migrate_site_schema

    database = Database(mysql_url)
    # 多租户层（含 001-010 + 账单结构升级 + 种子数据 + append-only 触发器）。
    database.migrate()
    # 站点层（与 main._run_startup_migrations 同顺序）。
    with closing(connect_mysql(mysql_url)) as connection:
        connection.execute("BEGIN IMMEDIATE")
        try:
            migrate_site_schema(connection)
            assert_site_schema(connection)
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    # 网关层与商城层（main 里也是这两个在站点层之后）。
    from app.commerce.db import migrate_storefront
    from app.gateway.db import migrate_gateway

    migrate_gateway(database)
    migrate_storefront(database)
    # 官方 MCP 与投研纸交易层（main 的启动序列在商城之后调用这两步；
    # 此前 run_schema 漏掉它们，mcp_api_keys 等 9 张表未建，data 复制报
    # MySQL 1146 no such table，2026-12-07 实测补齐）。
    from app.official_mcp import migrate as migrate_official_mcp
    from app.stock_research import migrate as migrate_stock_research
    migrate_official_mcp(database)
    migrate_stock_research(database)
    # 市场层、生态层、买家身份表。
    from app.buyer_identity import ensure_schema
    from app.ecosystem.db import migrate_ecosystem
    from app.marketplace.db import migrate_marketplace

    with closing(connect_mysql(mysql_url)) as connection:
        migrate_marketplace(connection)
        migrate_ecosystem(connection)
        ensure_schema(connection)
        connection.commit()
    print("schema_ready=mysql")


# ---------------------------------------------------------------------------
# 表清单 / 外键拓扑序 / 校验和
# ---------------------------------------------------------------------------

def list_tables(source) -> list[str]:
    rows = source.execute(
        "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
    ).fetchall()
    return [row[0] for row in rows]


def table_columns(source, table: str) -> list[dict]:
    """某表的列（PRAGMA table_info）：返回 [{name, pk}]。"""
    rows = source.execute(f"PRAGMA table_info({table})").fetchall()
    return [{"name": row[1], "pk": bool(row[5])} for row in rows]


def table_foreign_keys(source, table: str) -> list[str]:
    """某表引用的父表（PRAGMA foreign_key_list 去重后）。"""
    rows = source.execute(f"PRAGMA foreign_key_list({table})").fetchall()
    return sorted({row[2] for row in rows})


def topo_sort(tables: list[str], fk_map: dict[str, list[str]]) -> tuple[list[str], bool]:
    """外键拓扑序（Kahn 算法）；返回 (顺序, 是否出现环)。

    只对“本次复制的表之间”的引用排序；引用复制集之外的表不算依赖。
    出现环时返回原字母序 + had_cycle=True，调用方退到关闭外键检查加载。
    """
    table_set = set(tables)
    indegree = {t: 0 for t in tables}
    children: dict[str, list[str]] = {t: [] for t in tables}
    for table in tables:
        for parent in fk_map.get(table, []):
            if parent in table_set and parent != table:
                indegree[table] += 1
                children[parent].append(table)
    ready = sorted(t for t in tables if indegree[t] == 0)
    order: list[str] = []
    while ready:
        table = ready.pop(0)
        order.append(table)
        for child in sorted(children[table]):
            indegree[child] -= 1
            if indegree[child] == 0:
                ready.append(child)
        ready.sort()
    if len(order) != len(tables):
        return sorted(tables), True
    return order, False


def table_checksum(connection, table: str) -> tuple[int, str]:
    """(行数, 校验和)：全表读出后按行 repr 排序再逐行 sha256。

    两边用同一算法：SQLite 行（sqlite3.Row）与 MySQL 行（CompatRow）
    都先转 tuple 再 repr，因此类型一致时校验和一致。单机小库假设：
    源库行数以万计，全表读入内存可接受（见设计文档）。
    """
    # 不能 SELECT *：MySQL 侧列顺序被 ALTER TABLE ADD COLUMN 追加改变后
    # 与 SQLite 建表列序不一致，按列位置 repr 会让同一批数据算出不同
    # 校验和（2026-12-07 实测 eco_orders/mt_orders/mt_accounts 因此误报
    # FAIL，而按列名显式查询的数据完全一致）。两端统一按列名排序后的
    # 显式列序取数，消除列序依赖。
    # 排除翻译层为部分唯一索引生成的 __uq_ 内部列：它们只存在于
    # MySQL 侧（SQLite 源没有），纳入校验和会让同一批数据算出不同哈希
    # （2026-12-07 实测 eco_orders/mt_accounts 因此误报 FAIL）。
    columns = sorted(
        c["name"] for c in table_columns(connection, table)
        if not c["name"].startswith("__uq_")
    )
    column_list = ", ".join(columns)
    rows = connection.execute(f"SELECT {column_list} FROM {table}").fetchall()
    digest = hashlib.sha256()
    for row in sorted((repr(tuple(row)) for row in rows)):
        digest.update(row.encode("utf-8"))
        digest.update(b"\n")
    return len(rows), digest.hexdigest()


def copy_table(source, target, table: str, batch_size: int = BATCH_SIZE) -> int:
    """逐表复制：返回复制的行数（失败直接抛错，不静默跳过）。"""
    columns = [c["name"] for c in table_columns(source, table)]
    placeholders = ", ".join(["%s"] * len(columns))
    column_list = ", ".join(columns)
    # 目标侧必须显式按源列序查询：MySQL 侧列顺序被 ALTER TABLE ADD COLUMN
    # 追加改变（mt_orders/eco_orders/mt_accounts 等升级表），SELECT * 的列序
    # 与源 SQLite 建表列序不一致，按位置回填会错位到错列（2026-12-07 实测
    # eco_orders.idempotency_key 拿到 consent_json 值，verify 校验和因此不符）。
    target_columns = {c["name"] for c in table_columns(target, table)}
    if set(columns) - target_columns:
        missing = sorted(set(columns) - target_columns)
        raise RuntimeError(f"{table}: 目标表缺列 {missing}（schema 未对齐）")
    rows = source.execute(f"SELECT * FROM {table}").fetchall()
    count = 0
    for start in range(0, len(rows), batch_size):
        for row in rows[start:start + batch_size]:
            # 严格 INSERT：复制前调用方必须先清空目标库全部表（种子行也清掉），
            # 保证目标内容完全来自 SQLite 源；任何残留行冲突都必须大声报错，
            # 不能用 IGNORE 静默跳过（2026-12-07 实测：schema 种子行时间戳与
            # 源库不同，IGNORE 会让 verify 校验和永久不符）。
            target.execute(
                f"INSERT INTO {table} ({column_list}) VALUES ({placeholders})",
                tuple(row),
            )
            count += 1
    target.commit()
    return count


# ---------------------------------------------------------------------------
# data / verify
# ---------------------------------------------------------------------------

def snapshot_sqlite(sqlite_url: str, snapshot_path: Path) -> Path:
    """用 sqlite3.backup 给源库做快照（回滚锚点；cp 会拷到陈旧主文件）。"""
    source_path = sqlite_url.removeprefix("sqlite:///")
    snapshot_path.parent.mkdir(parents=True, exist_ok=True)
    source = sqlite3.connect(source_path)
    try:
        target = sqlite3.connect(snapshot_path)
        try:
            source.backup(target)
        finally:
            target.close()
    finally:
        source.close()
    return snapshot_path


def default_snapshot_path() -> Path:
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    return DEFAULT_SNAPSHOT_DIR / f"pre-mysql-{stamp}.db"


def cmd_data(sqlite_url: str, mysql_url: str, snapshot: Path | None) -> int:
    snapshot_path = snapshot or default_snapshot_path()
    snapshot_sqlite(sqlite_url, snapshot_path)
    print(f"snapshot={snapshot_path}")
    with closing(connect_sqlite(sqlite_url)) as source, closing(connect_mysql(mysql_url)) as target:
        tables = list_tables(source)
        fk_map = {table: table_foreign_keys(source, table) for table in tables}
        order, had_cycle = topo_sort(tables, fk_map)
        if had_cycle:
            print("WARNING: 外键存在环，加载时临时关闭 foreign_key_checks（校验仍会逐表比对）")
            target.execute("SET foreign_key_checks=0")
        try:
            total = 0
            for table in order:
                count = copy_table(source, target, table)
                print(f"copied table={table} rows={count}")
                total += count
        finally:
            if had_cycle:
                target.execute("SET foreign_key_checks=1")
        print(f"copied_total_rows={total} tables={len(tables)}")
        return cmd_verify(source, target, tables)


def cmd_verify(source, target, tables: list[str] | None = None) -> int:
    """逐表比对行数与校验和；任一表不符返回 1。"""
    if tables is None:
        tables = list_tables(source)
    failed = []
    for table in tables:
        source_count, source_hash = table_checksum(source, table)
        try:
            target_count, target_hash = table_checksum(target, table)
        except Exception as exc:
            print(f"FAIL table={table} 目标库读取失败: {exc}")
            failed.append(table)
            continue
        ok = source_count == target_count and source_hash == target_hash
        status = "OK" if ok else "FAIL"
        print(f"{status} table={table} source_rows={source_count} target_rows={target_count} "
              f"source_sha256={source_hash[:12]} target_sha256={target_hash[:12]}")
        if not ok:
            failed.append(table)
    if failed:
        print(f"verify_failed tables={','.join(failed)}")
        return 1
    print(f"verify_ok tables={len(tables)}")
    return 0


# ---------------------------------------------------------------------------
# rollback
# ---------------------------------------------------------------------------

def cmd_rollback(snapshot: Path, confirm: bool, restart: bool) -> int:
    """回滚：核对快照有效 → 打印回滚步骤（--restart 才真的重启服务）。

    迁移本身只读源 SQLite（从不写它），所以回滚不需要恢复数据文件：
    只要把 DATABASE_URL 指回 SQLite 并重启服务。快照是保险——万一
    切换后 SQLite 又被写过，可用快照覆盖回去（步骤里会写明）。
    """
    if not confirm:
        print("rollback 需要 --confirm（不加只打印将要做的事，不执行）")
        return 2
    if not snapshot.exists():
        print(f"rollback_failed: 快照不存在: {snapshot}")
        return 1
    probe = sqlite3.connect(snapshot)
    try:
        tables = [row[0] for row in probe.execute(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"
        ).fetchall()]
    except sqlite3.DatabaseError as exc:
        print(f"rollback_failed: 快照不是有效的 SQLite 库: {exc}")
        return 1
    finally:
        probe.close()
    print(f"snapshot_ok={snapshot} tables={len(tables)}")
    print("回滚步骤（请按顺序执行）：")
    print("  1. 把服务环境的 DATABASE_URL 改回 sqlite:///opt/marguerite/server/data/site.db")
    print("  2. systemctl restart marguerite   # 或按宝塔面板重启 Python 项目")
    print("  3. 确认服务恢复后，再决定是否清理 MySQL 库（不要先删库）")
    print("  （若切换后 SQLite 又被写过，先用快照覆盖回去：")
    print(f"     cp {snapshot} /opt/marguerite/server/data/site.db）")
    if restart:
        result = subprocess.run(["systemctl", "restart", "marguerite"], capture_output=True, text=True)
        if result.returncode != 0:
            print(f"restart_failed: {result.stderr.strip() or result.stdout.strip()}")
            return 1
        print("service_restarted=marguerite")
    else:
        print("（未加 --restart，本次没有重启服务）")
    return 0


# ---------------------------------------------------------------------------
# 入口
# ---------------------------------------------------------------------------

def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="SQLite -> MySQL 数据迁移工具（建库/迁移/校验/回滚）")
    sub = parser.add_subparsers(dest="command", required=True)
    schema = sub.add_parser("schema", help="建库 + 在空 MySQL 库上跑全套迁移")
    schema.add_argument("--mysql-url", required=True, help="目标 MySQL 地址（mysql://user:pass@host:port/db）")
    data = sub.add_parser("data", help="复制数据（先快照，再按外键拓扑序复制，复制完立即校验）")
    data.add_argument("--sqlite-url", required=True, help="源 SQLite 地址")
    data.add_argument("--mysql-url", required=True, help="目标 MySQL 地址")
    data.add_argument("--snapshot", type=Path, default=None, help="快照路径（默认 /var/backups/marguerite/pre-mysql-<UTC时间>.db）")
    verify = sub.add_parser("verify", help="逐表比对行数与校验和")
    verify.add_argument("--sqlite-url", required=True, help="源 SQLite 地址")
    verify.add_argument("--mysql-url", required=True, help="目标 MySQL 地址")
    rollback = sub.add_parser("rollback", help="核对快照并打印回滚步骤")
    rollback.add_argument("--snapshot", type=Path, required=True, help="data 步骤生成的快照文件")
    rollback.add_argument("--confirm", action="store_true", help="确认执行回滚检查")
    rollback.add_argument("--restart", action="store_true", help="检查通过后真的重启 marguerite 服务")
    return parser


def main(argv=None) -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    args = build_parser().parse_args(argv)
    try:
        if args.command == "schema":
            run_schema(args.mysql_url)
            return 0
        if args.command == "data":
            return cmd_data(args.sqlite_url, args.mysql_url, args.snapshot)
        if args.command == "verify":
            with closing(connect_sqlite(args.sqlite_url)) as source, closing(connect_mysql(args.mysql_url)) as target:
                return cmd_verify(source, target)
        if args.command == "rollback":
            return cmd_rollback(args.snapshot, args.confirm, args.restart)
    except Exception as exc:
        # 闭环要求：失败必须是一行可读的错误 + 非零退出码，而不是一屏
        # traceback（口令不会出现在这里，见 translate_error 的映射）。
        print(f"migrate_mysql: 失败: {type(exc).__name__}: {exc}", file=sys.stderr)
        return 1
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
