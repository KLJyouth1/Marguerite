#!/usr/bin/env python3
"""本地 SQLite 记忆库：仅使用标准库，不联网、不读取环境变量。"""

from __future__ import annotations

import argparse
import json
import os
import re
import sqlite3
import sys
import uuid
from contextlib import closing
from datetime import datetime, timezone
from pathlib import Path

_SCHEMA = """
CREATE TABLE IF NOT EXISTS memories (
    id TEXT PRIMARY KEY,
    text TEXT NOT NULL,
    tags TEXT NOT NULL DEFAULT '[]',
    source TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
)
"""
_CREDENTIAL_PATTERN = re.compile(
    r"PRIVATE KEY-----|\b(?:api[_-]?key|password|token)\s*[:=]\s*[^\s]+",
    re.IGNORECASE,
)


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()


def _validate_text(text: str) -> str:
    if not text.strip():
        raise ValueError("memory text must not be empty")
    if _CREDENTIAL_PATTERN.search(text):
        raise ValueError("credential-shaped content is not accepted")
    return text


def _parse_tags(raw: str) -> list[str]:
    value = json.loads(raw)
    if not isinstance(value, list) or not all(
        isinstance(item, str) and item.strip() for item in value
    ):
        raise ValueError("tags must be a JSON array of non-empty strings")
    return list(dict.fromkeys(item.strip() for item in value))


def _connect(database: str) -> sqlite3.Connection:
    path = Path(database).expanduser().resolve()
    if path.exists() and path.is_dir():
        raise ValueError("database path points to a directory")
    path.parent.mkdir(parents=True, exist_ok=True)
    connection = sqlite3.connect(path)
    connection.row_factory = sqlite3.Row
    connection.execute(_SCHEMA)
    connection.commit()
    if os.name == "posix":
        path.chmod(0o600)
    return connection


def _row_dict(row: sqlite3.Row) -> dict[str, object]:
    return {
        "id": row["id"],
        "text": row["text"],
        "tags": json.loads(row["tags"]),
        "source": row["source"],
        "created_at": row["created_at"],
        "updated_at": row["updated_at"],
    }


def _get(connection: sqlite3.Connection, memory_id: str) -> dict[str, object] | None:
    row = connection.execute(
        "SELECT id, text, tags, source, created_at, updated_at "
        "FROM memories WHERE id = ?",
        (memory_id,),
    ).fetchone()
    return _row_dict(row) if row is not None else None


def _add(args: argparse.Namespace) -> dict[str, object]:
    text = _validate_text(args.text)
    tags = _parse_tags(args.tags)
    timestamp = _now()
    memory_id = uuid.uuid4().hex
    with closing(_connect(args.db)) as connection, connection:
        connection.execute(
            "INSERT INTO memories "
            "(id, text, tags, source, created_at, updated_at) "
            "VALUES (?, ?, ?, ?, ?, ?)",
            (memory_id, text, json.dumps(tags, ensure_ascii=False), args.source, timestamp, timestamp),
        )
        result = _get(connection, memory_id)
    assert result is not None
    return result


def _search(args: argparse.Namespace) -> list[dict[str, object]]:
    escaped = args.query.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")
    limit = max(1, min(args.limit, 100))
    with closing(_connect(args.db)) as connection:
        rows = connection.execute(
            "SELECT id, text, tags, source, created_at, updated_at FROM memories "
            "WHERE text LIKE ? ESCAPE '\\' ORDER BY updated_at DESC, id ASC LIMIT ?",
            (f"%{escaped}%", limit),
        ).fetchall()
    return [_row_dict(row) for row in rows]


def _update(args: argparse.Namespace) -> dict[str, object]:
    if args.text is None and args.tags is None and args.source is None:
        raise ValueError("update requires at least one of --text, --tags, or --source")
    with closing(_connect(args.db)) as connection, connection:
        current = _get(connection, args.id)
        if current is None:
            raise KeyError(args.id)
        text = _validate_text(args.text) if args.text is not None else str(current["text"])
        tags = _parse_tags(args.tags) if args.tags is not None else current["tags"]
        source = args.source if args.source is not None else str(current["source"])
        connection.execute(
            "UPDATE memories SET text = ?, tags = ?, source = ?, updated_at = ? "
            "WHERE id = ?",
            (
                text,
                json.dumps(tags, ensure_ascii=False),
                source,
                _now(),
                args.id,
            ),
        )
        result = _get(connection, args.id)
    assert result is not None
    return result


def _export(args: argparse.Namespace) -> dict[str, object]:
    output = Path(args.out).expanduser().resolve()
    if output.exists() and output.is_dir():
        raise ValueError("export path points to a directory")
    output.parent.mkdir(parents=True, exist_ok=True)
    with closing(_connect(args.db)) as connection:
        rows = connection.execute(
            "SELECT id, text, tags, source, created_at, updated_at "
            "FROM memories ORDER BY created_at, id"
        ).fetchall()
    payload = [_row_dict(row) for row in rows]
    output.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    if os.name == "posix":
        output.chmod(0o600)
    return {"out": str(output), "count": len(payload)}


def _delete(args: argparse.Namespace) -> dict[str, str]:
    with closing(_connect(args.db)) as connection, connection:
        cursor = connection.execute("DELETE FROM memories WHERE id = ?", (args.id,))
        if cursor.rowcount == 0:
            raise KeyError(args.id)
    return {"deleted": args.id}


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subcommands = parser.add_subparsers(dest="command", required=True)

    def command(name: str) -> argparse.ArgumentParser:
        subcommand = subcommands.add_parser(name)
        subcommand.add_argument("--db", required=True)
        return subcommand

    add = command("add")
    add.add_argument("--text", required=True)
    add.add_argument("--source", default="")
    add.add_argument("--tags", default="[]")

    get = command("get")
    get.add_argument("--id", required=True)

    search = command("search")
    search.add_argument("--query", required=True)
    search.add_argument("--limit", type=int, default=20)

    update = command("update")
    update.add_argument("--id", required=True)
    update.add_argument("--text")
    update.add_argument("--source")
    update.add_argument("--tags")

    export = command("export")
    export.add_argument("--out", required=True)

    delete = command("delete")
    delete.add_argument("--id", required=True)
    return parser


def main(argv: list[str] | None = None) -> int:
    args = _parser().parse_args(argv)
    try:
        if args.command == "add":
            result: object = _add(args)
        elif args.command == "get":
            result = None
            with closing(_connect(args.db)) as connection:
                result = _get(connection, args.id)
            if result is None:
                print(json.dumps({"error": "memory not found"}), file=sys.stderr)
                return 1
        elif args.command == "search":
            result = _search(args)
        elif args.command == "update":
            result = _update(args)
        elif args.command == "export":
            result = _export(args)
        else:
            result = _delete(args)
    except KeyError:
        print(json.dumps({"error": "memory not found"}), file=sys.stderr)
        return 1
    except (ValueError, OSError, sqlite3.Error, json.JSONDecodeError) as exc:
        print(json.dumps({"error": str(exc)}, ensure_ascii=False), file=sys.stderr)
        return 2
    print(json.dumps(result, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
