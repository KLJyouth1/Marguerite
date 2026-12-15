#!/usr/bin/env python3
"""迁移三向对账：磁盘 SQL ↔ 注册表 MIGRATIONS ↔ 活库 mt_schema_migrations。

## 为什么需要它

`app/multitenant/db.py::MIGRATIONS` 的版本键是**手写字符串**，执行顺序也按
这个元组；磁盘上的 `.sql` 只是素材。两者没有任何机械约束，于是历史上有两种
漂移，且都只能靠人眼发现：

1. **改名即换身份**：文件从 `013_deferred_debts.sql` 改成 `012_deferred_debts.sql`
   后版本键跟着变，旧库记的旧键不被认，同一份 DDL 被当成「未应用」重放
   （实测 `server/data/site.db`：2026-12-01 21:01 旧键、2026-12-02 10:00 新键，
   成对相差 13 小时）。`db.py::LEGACY_VERSION_ALIASES` 是修法，本脚本负责对账。
2. **目录里的死 DDL**：`014_payouts.sql` 存在但从未注册（阶段 3 未接通，预置待用），
   看起来像已生效的 schema，实际任何库都没有 `mt_payouts`。这类文件必须显式登记
   在 `PRESEEDED_SQL` 里并写明理由，否则本脚本判红。

## 判据（退出码）

    0 = 三向一致（允许 PRESEEDED 与 PENDING，逐条打印）
    1 = 存在未解释的漂移（未注册 SQL / 版本键重复 / 活库有未知版本 / 注册路径缺失）
    2 = 无法校验（导入失败、DB 打不开）——按未通过处理，不退化成假绿

## 幂等

只读：DB 以 `mode=ro` 打开，不写任何文件。同一输入重复运行，JSON 输出逐字节相同
（键排序 + 无时间戳）。可安全放进门禁。

用法：
    python scripts/check-migration-drift.py
    python scripts/check-migration-drift.py --db server/data/site.db --json
    python scripts/check-migration-drift.py --strict          # PENDING 也算错
"""
from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SERVER = REPO / "server"
if str(SERVER) not in sys.path:
    sys.path.insert(0, str(SERVER))

# 预置 SQL：文件在仓库里，但**故意**不注册（阶段未接通 / 待接线）。
# 登记在这里 = 明确「知道它不跑」，不是遗忘；新增条目必须写理由。
PRESEEDED_SQL = {
    "014_payouts.sql": "阶段 3 提现未接通（finance_api 仍返回 422），DDL 先落库待接线",
}

RUNNER_DIRS = (
    "app/multitenant/migrations",
    "app/billing/migrations",
    "app/erp/migrations",
)


def _load_registry():
    from app.multitenant.db import LEGACY_VERSION_ALIASES, MIGRATIONS

    return MIGRATIONS, LEGACY_VERSION_ALIASES


def _rel(path: Path) -> str:
    """仓库内路径用相对形式；仓库外（配置写错）也要给出可读位置，不能抛 ValueError。"""
    resolved = path.resolve()
    try:
        return resolved.relative_to(SERVER.resolve()).as_posix()
    except ValueError:
        return resolved.as_posix()


def check_registry(migrations) -> tuple[list[dict], list[dict]]:
    errors: list[dict] = []
    infos: list[dict] = []
    seen: dict[str, str] = {}
    basenames: dict[str, str] = {}
    for version, path in migrations:
        if version in seen:
            errors.append({"code": "VERSION_DUPLICATE", "version": version,
                           "detail": f"版本键重复：{seen[version]} 与 {_rel(path) if path else 'Python-only'}"})
        seen[version] = _rel(path) if path else "Python-only"
        if path is None:
            infos.append({"code": "PYTHON_ONLY", "version": version})
            continue
        if not path.exists():
            errors.append({"code": "MIGRATION_FILE_MISSING", "version": version, "path": _rel(path)})
            continue
        if path.stat().st_size == 0:
            errors.append({"code": "MIGRATION_FILE_EMPTY", "version": version, "path": _rel(path)})
        if path.name in basenames:
            errors.append({"code": "BASENAME_DUPLICATE", "path": _rel(path),
                           "detail": f"同一文件名被两个注册项使用：{basenames[path.name]} / {version}"})
        basenames[path.name] = version
    return errors, infos


def check_disk(migrations) -> tuple[list[dict], list[dict], list[dict]]:
    registered = {_rel(path) for _version, path in migrations if path is not None}
    errors: list[dict] = []
    infos: list[dict] = []
    warnings: list[dict] = []

    for rel_dir in RUNNER_DIRS:
        folder = SERVER / rel_dir
        if not folder.is_dir():
            errors.append({"code": "MIGRATION_DIR_MISSING", "path": rel_dir})
            continue
        for sql in sorted(folder.glob("*.sql")):
            rel = _rel(sql)
            if rel in registered:
                continue
            if sql.name in PRESEEDED_SQL:
                infos.append({"code": "PRESEEDED", "path": rel, "reason": PRESEEDED_SQL[sql.name]})
                continue
            errors.append({"code": "SQL_NOT_REGISTERED", "path": rel,
                           "detail": "文件在迁移目录里但不在 MIGRATIONS；要么注册，要么写进 PRESEEDED_SQL"})

    # 同号不同键：014_ 这类并行批次不容易看出谁先谁后，只提示不判红。
    by_prefix: dict[str, list[str]] = {}
    for sql in sorted((SERVER / RUNNER_DIRS[0]).glob("*.sql")):
        by_prefix.setdefault(sql.name.split("_", 1)[0], []).append(sql.name)
    for prefix, names in sorted(by_prefix.items()):
        if len(names) > 1:
            warnings.append({"code": "SEQUENCE_PREFIX_SHARED", "prefix": prefix, "files": names,
                             "detail": "同号批次按注册表元组顺序执行，与文件名排序无关"})
    return errors, infos, warnings


def check_db(db_path: Path, migrations, aliases) -> tuple[list[dict], list[dict], list[dict]]:
    errors: list[dict] = []
    infos: list[dict] = []
    warnings: list[dict] = []
    if not db_path.exists():
        infos.append({"code": "DB_ABSENT", "path": db_path.as_posix(),
                      "detail": "没有活库可对账；只做磁盘/注册表两向检查"})
        return errors, infos, warnings
    try:
        con = sqlite3.connect(f"file:{db_path.as_posix()}?mode=ro", uri=True)
        con.row_factory = sqlite3.Row
    except sqlite3.Error as exc:  # pragma: no cover - unreadable DB is a hard stop
        errors.append({"code": "DB_UNREADABLE", "path": db_path.as_posix(), "detail": str(exc)})
        return errors, infos, warnings

    registry = {version for version, _path in migrations}
    alias_of = {alias: version for version, items in aliases.items() for alias in items}
    try:
        rows = {str(r["version"]): int(r["applied_at_ms"]) for r in con.execute(
            "SELECT version, applied_at_ms FROM mt_schema_migrations")}
    except sqlite3.Error as exc:
        errors.append({"code": "LEDGER_UNREADABLE", "detail": f"mt_schema_migrations 读不到：{exc}"})
        return errors, infos, warnings
    finally:
        con.close()

    for version in sorted(set(rows) - registry - set(alias_of)):
        errors.append({"code": "APPLIED_UNKNOWN", "version": version,
                       "detail": "活库记录了注册表和历史别名都没有的版本键"})
    for alias, canonical in sorted(alias_of.items()):
        if alias in rows and canonical in rows:
            warnings.append({"code": "RENAME_BACKFILLED", "alias": alias, "version": canonical,
                             "alias_ms": rows[alias], "version_ms": rows[canonical],
                             "detail": "改名后已收敛；两行时间戳相同即证明未重放，不同则可能是重放"})
        elif alias in rows:
            infos.append({"code": "LEGACY_KEY_ONLY", "alias": alias, "version": canonical,
                          "detail": "旧键已应用、新键未登记；下次迁移会补登记新键（不重放）"})
    for version in sorted(registry - set(rows)):
        infos.append({"code": "PENDING", "version": version})
    infos.append({"code": "APPLIED_TOTAL", "count": len(rows), "registry_total": len(registry)})
    return errors, infos, warnings


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--db", default=str(REPO / "server" / "data" / "site.db"))
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--strict", action="store_true", help="PENDING 也算漂移")
    args = parser.parse_args()

    try:
        migrations, aliases = _load_registry()
    except Exception as exc:  # noqa: BLE001 - 无法校验就是不能通过
        print(f"[check-migration-drift] 无法导入注册表：{exc}")
        return 2

    errors, infos = check_registry(migrations)
    disk_errors, disk_infos, disk_warnings = check_disk(migrations)
    db_errors, db_infos, db_warnings = check_db(Path(args.db), migrations, aliases)
    errors += disk_errors + db_errors
    infos += disk_infos + db_infos
    warnings = disk_warnings + db_warnings

    if args.strict:
        errors += [item for item in infos if item["code"] == "PENDING"]

    report = {
        "db": Path(args.db).as_posix(),
        "registry_total": len(migrations),
        "errors": sorted(errors, key=lambda item: json.dumps(item, sort_keys=True)),
        "infos": sorted(infos, key=lambda item: json.dumps(item, sort_keys=True)),
        "warnings": sorted(warnings, key=lambda item: json.dumps(item, sort_keys=True)),
        "verdict": "FAIL" if errors else "PASS",
    }
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True))
    else:
        for item in report["errors"]:
            print(f"[ERROR] {item['code']} {json.dumps({k: v for k, v in item.items() if k != 'code'}, ensure_ascii=False)}")
        for item in report["warnings"]:
            print(f"[WARN ] {item['code']} {json.dumps({k: v for k, v in item.items() if k != 'code'}, ensure_ascii=False)}")
        for item in report["infos"]:
            print(f"[INFO ] {item['code']} {json.dumps({k: v for k, v in item.items() if k != 'code'}, ensure_ascii=False)}")
        print(f"VERDICT {report['verdict']} registry={report['registry_total']} db={report['db']}")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
