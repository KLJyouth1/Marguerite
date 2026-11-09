#!/usr/bin/env python3
from __future__ import annotations

import hashlib
from pathlib import Path
import sys
import zipfile

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[1]
SUPPORT_FILES = [
    ".env.example", "DEPLOY.md", "CUTOVER.md", "backup.sh", "install.sh", "nginx-site.conf.example",
    "requirements.txt", "smoke.sh", "start.sh", "stop.sh",
]


def add_tree(entries: dict[str, bytes], source: Path, prefix: str) -> None:
    for path in source.rglob("*"):
        if not path.is_file() or "__pycache__" in path.parts or path.suffix == ".pyc":
            continue
        entries[f"{prefix}/{path.relative_to(source).as_posix()}"] = path.read_bytes()


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    version = (REPO / "server" / "VERSION").read_text(encoding="utf-8").strip()
    entries: dict[str, bytes] = {}
    add_tree(entries, REPO / "server" / "app", "app")
    add_tree(entries, REPO / "server" / "db", "db")
    add_tree(entries, REPO / "server" / "config", "config")
    # 先入 baota 特有脚本（render_nginx / smoke_license），再入 server/scripts 权威版：
    # 同名文件以 server 为准，防止 baota 陈旧副本覆盖权威脚本（2026-11-07 审计 P1-3）。
    add_tree(entries, ROOT / "scripts", "scripts")
    add_tree(entries, REPO / "server" / "scripts", "scripts")
    add_tree(entries, ROOT / "wheels", "wheels")
    entries["VERSION"] = f"{version}\n".encode("utf-8")
    for name in SUPPORT_FILES:
        entries[name] = (ROOT / name).read_bytes()
    for path in (REPO / "website").iterdir():
        if path.is_file() and (path.suffix in {".html", ".js", ".css", ".json"} or path.name == ".nojekyll"):
            entries[f"static/{path.name}"] = path.read_bytes()
    add_tree(entries, REPO / "website" / "assets", "static/assets")
    assert ".env" not in entries
    assert not any("__pycache__" in name for name in entries)
    checksums = "".join(f"{hashlib.sha256(entries[name]).hexdigest()}  {name}\n" for name in sorted(entries))
    entries["SHA256SUMS"] = checksums.encode("utf-8")
    output = ROOT / f"marguerite-site-{version}.zip"
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as package:
        for name in sorted(entries):
            package.writestr(name, entries[name])
    with zipfile.ZipFile(output) as package:
        assert package.testzip() is None
        assert len(package.namelist()) == len(entries)
    digest = hashlib.sha256(output.read_bytes()).hexdigest()
    print(f"package={output}")
    print(f"files={len(entries)} bytes={output.stat().st_size} sha256={digest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
