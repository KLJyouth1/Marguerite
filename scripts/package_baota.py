#!/usr/bin/env python3
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import stat
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SERVER = ROOT / "server"
BAOTA = ROOT / "deploy" / "baota"
WEBSITE = ROOT / "website"
DOCS = ROOT / "docs" / "deploy"
EXCLUDED_PARTS = {"__pycache__", ".pytest_cache"}
REQUIRED = [
    "app/main.py", "app/admin_static/index.html", "app/account_static/index.html", "db/schema.sql", "db/seed.sql",
    "config/pages.json", "scripts/migrate.py", "scripts/bootstrap_auth.py", "requirements.txt",
    ".env.example", "install.sh", "start.sh", "stop.sh", "backup.sh", "smoke.sh",
    "nginx-site.conf.example", "DEPLOY.md", "VERSION", "static/index.html",
]


def files_under(path: Path, prefix: str):
    if not path.is_dir():
        raise FileNotFoundError(path)
    for file in sorted(path.rglob("*")):
        if not file.is_file() or any(part in EXCLUDED_PARTS for part in file.parts) or file.suffix == ".pyc":
            continue
        yield file, str(PurePosixPath(prefix, file.relative_to(path).as_posix()))


def collect() -> list[tuple[Path, str]]:
    result = []
    for source, prefix in ((SERVER / "app", "app"), (SERVER / "db", "db"), (SERVER / "config", "config"), (SERVER / "scripts", "scripts"), (BAOTA / "wheels", "wheels"), (DOCS, "docs")):
        result.extend(files_under(source, prefix))
    result.append((SERVER / "VERSION", "VERSION"))
    for name in ("requirements.txt", ".env.example", "install.sh", "start.sh", "stop.sh", "backup.sh", "smoke.sh", "nginx-site.conf.example", "DEPLOY.md"):
        result.append((BAOTA / name, name))
    for file in sorted(WEBSITE.iterdir()):
        if file.is_file() and (file.suffix in {".html", ".js", ".css", ".json"} or file.name == ".nojekyll"):
            result.append((file, f"static/{file.name}"))
    result.extend(files_under(WEBSITE / "assets", "static/assets"))
    by_target = {}
    for source, target in result:
        if target in by_target:
            raise ValueError(f"重复打包路径: {target}")
        if not source.is_file():
            raise ValueError(f"打包输入缺失: {source}")
        if source.stat().st_size == 0 and source.name not in {"__init__.py", ".nojekyll"}:
            raise ValueError(f"打包输入为空: {source}")
        by_target[target] = source
    missing = [name for name in REQUIRED if name not in by_target]
    if missing:
        raise ValueError(f"发布包缺必需文件: {missing}")
    if not list((BAOTA / "wheels").glob("*.whl")):
        raise ValueError("wheels/ 为空，不能宣称离线安装")
    return sorted(by_target.items(), key=lambda item: item[0])


def digest(path: Path) -> tuple[int, str]:
    value = hashlib.sha256()
    size = 0
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            size += len(chunk)
            value.update(chunk)
    return size, value.hexdigest()


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="生成宝塔离线发布 ZIP、MANIFEST.json 与 SHA256SUMS")
    parser.add_argument("--version", default=(SERVER / "VERSION").read_text(encoding="utf-8").strip())
    parser.add_argument("--output-dir", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    files = collect()
    entries = []
    for target, source in files:
        size, sha256 = digest(source)
        entries.append({"path": target, "size": size, "sha256": sha256})
    manifest = {
        "schema_version": "marguerite-site-package/v1",
        "version": args.version,
        "notes": "files 覆盖全部载荷；MANIFEST.json 自身与 SHA256SUMS 不自引用。SHA256SUMS 额外覆盖 MANIFEST.json。",
        "files": entries,
    }
    manifest_bytes = (json.dumps(manifest, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    manifest_hash = hashlib.sha256(manifest_bytes).hexdigest()
    sums = "".join(f"{item['sha256']}  {item['path']}\n" for item in entries)
    sums += f"{manifest_hash}  MANIFEST.json\n"
    sums_bytes = sums.encode("utf-8")
    args.output_dir.mkdir(parents=True, exist_ok=True)
    archive_path = args.output_dir / f"marguerite-site-{args.version}.zip"
    with zipfile.ZipFile(archive_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
        for target, source in files:
            info = zipfile.ZipInfo(target, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3
            mode = 0o755 if target.endswith(".sh") else 0o644
            info.external_attr = (stat.S_IFREG | mode) << 16
            archive.writestr(info, source.read_bytes())
        for target, data in (("MANIFEST.json", manifest_bytes), ("SHA256SUMS", sums_bytes)):
            info = zipfile.ZipInfo(target, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | 0o644) << 16
            archive.writestr(info, data)
    (args.output_dir / "MANIFEST.json").write_bytes(manifest_bytes)
    (args.output_dir / "SHA256SUMS").write_bytes(sums_bytes)
    archive_hash = hashlib.sha256(archive_path.read_bytes()).hexdigest()
    print(f"package={archive_path}")
    print(f"payload_files={len(entries)} zip_bytes={archive_path.stat().st_size}")
    print(f"zip_sha256={archive_hash}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
