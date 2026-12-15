"""A7 完整性检查（超脑 Phase 1，设计稿 §4 A7）。

构建时生成 SHA-256 清单（website/ + server/app/，排除 .env、日志、
数据库）；部署后定期比对，文件被改即告警；发布时核对部署版本与
仓库提交一致（/api/version：commit SHA + 构建时间）。

诚实边界：
- 比对失败只告警、不自动回滚（回滚要审批）。
- commit SHA 没有就写 "unknown"，绝不编造一个 SHA；构建时间没有
  就写 None。01328b2 教训：部署代码必须能追溯到仓库提交，否则
  审不到、测不到。
- 清单排除 .env（可能含密钥）、日志、数据库、__pycache__、.git；
  排除项本身也写进清单文件备查。
"""

from __future__ import annotations

import hashlib
import json
import os
from datetime import datetime, timezone
from pathlib import Path
from typing import Optional

# 清单覆盖的顶层目录（相对仓库根）。
COVERED_DIRS = ("website", "server/app")
# 排除：密钥文件、日志、数据库、缓存、版本控制目录。
EXCLUDE_NAMES = {".env", ".env.local", ".env.production"}
EXCLUDE_SUFFIXES = (".log", ".db", ".sqlite", ".sqlite3", ".sqlite-journal",
                    ".pyc")
EXCLUDE_DIRS = {"__pycache__", ".git", "node_modules", ".venv", "venv"}
MANIFEST_VERSION = 1


def _is_excluded(path: Path, root: Path) -> bool:
    rel_parts = path.relative_to(root).parts
    if any(part in EXCLUDE_DIRS for part in rel_parts):
        return True
    if path.name in EXCLUDE_NAMES:
        return True
    if path.suffix.lower() in EXCLUDE_SUFFIXES:
        return True
    return False


def sha256_file(path: str | Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def build_manifest(root: str | Path, *,
                   covered: tuple[str, ...] = COVERED_DIRS,
                   commit_sha: Optional[str] = None,
                   build_time: Optional[str] = None) -> dict:
    """生成 SHA-256 清单：{相对路径: sha256}。只读，不写磁盘；
    写盘由 write_manifest 做。空目录/缺目录 → 该目录零条目，
    不报错、不编条目。"""
    root_path = Path(root)
    files: dict[str, str] = {}
    for dirname in covered:
        base = root_path / dirname
        if not base.is_dir():
            continue
        for path in sorted(base.rglob("*")):
            if not path.is_file() or path.is_symlink():
                continue
            if _is_excluded(path, root_path):
                continue
            rel = path.relative_to(root_path).as_posix()
            files[rel] = sha256_file(path)
    return {
        "manifest_version": MANIFEST_VERSION,
        "generated_at": build_time or datetime.now(timezone.utc).isoformat(),
        "commit_sha": commit_sha or os.environ.get("MARGUERITE_COMMIT_SHA", "") or None,
        "covered_dirs": list(covered),
        "excluded": {"names": sorted(EXCLUDE_NAMES),
                     "suffixes": sorted(EXCLUDE_SUFFIXES),
                     "dirs": sorted(EXCLUDE_DIRS)},
        "files": files,
    }


def write_manifest(manifest: dict, path: str | Path) -> str:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(manifest, ensure_ascii=False, indent=2,
                                 sort_keys=True), encoding="utf-8")
    return str(target)


def read_manifest(path: str | Path) -> dict:
    with open(path, encoding="utf-8") as fh:
        data = json.load(fh)
    if not isinstance(data, dict) or "files" not in data:
        raise ValueError(f"清单格式无效：{path}")
    return data


def compare_manifest(root: str | Path, manifest: dict) -> dict:
    """部署后比对：重算当前清单，与基线比对。返回 added / removed /
    modified / unchanged 四组相对路径；modified 非空即告警（调用方
    负责告警与审批，本函数只比对、不回滚、不修复）。"""
    current = build_manifest(root, covered=tuple(manifest.get("covered_dirs") or COVERED_DIRS))
    baseline: dict[str, str] = manifest.get("files", {})
    now: dict[str, str] = current["files"]
    added = sorted(set(now) - set(baseline))
    removed = sorted(set(baseline) - set(now))
    modified = sorted(p for p in set(now) & set(baseline) if now[p] != baseline[p])
    unchanged = sorted(p for p in set(now) & set(baseline) if now[p] == baseline[p])
    return {
        "checked_at": datetime.now(timezone.utc).isoformat(),
        "baseline_generated_at": manifest.get("generated_at"),
        "baseline_commit_sha": manifest.get("commit_sha"),
        "added": added, "removed": removed, "modified": modified,
        "unchanged_count": len(unchanged),
        "total_baseline": len(baseline), "total_current": len(now),
        "clean": not (added or removed or modified),
    }


def verify_deployment(root: str | Path, manifest_path: str | Path) -> dict:
    """部署比对一键入口：清单文件不存在 → status "未接通"（不是 clean，
    也不是告警：没清单就没法比对，须先在构建时生成清单）。"""
    if not Path(manifest_path).is_file():
        return {"status": "未接通", "clean": None,
                "reason": "未找到构建清单：请先在构建时生成 SHA-256 清单",
                "manifest_path": str(manifest_path)}
    manifest = read_manifest(manifest_path)
    result = compare_manifest(root, manifest)
    result["status"] = "已接通"
    return result


def version_info(*, root: Optional[str | Path] = None,
                 commit_sha: Optional[str] = None,
                 build_time: Optional[str] = None) -> dict:
    """供 /api/version 返回：commit SHA + 构建时间 + 版本号。

    来源优先级：显式参数 > 环境变量 > 仓库根的 VERSION 文件 > "unknown"。
    没有的字段写 unknown/None，绝不编造。VERSION 文件是 config.py
    Settings.version 的同一来源（server/VERSION）。"""
    sha = (commit_sha or os.environ.get("MARGUERITE_COMMIT_SHA", "")
           or os.environ.get("GIT_COMMIT_SHA", "") or None)
    built = build_time or os.environ.get("MARGUERITE_BUILD_TIME", "") or None
    version = os.environ.get("MARGUERITE_VERSION", "") or None
    if root is not None:
        version_file = Path(root) / "server" / "VERSION"
        if version is None and version_file.is_file():
            try:
                version = version_file.read_text(encoding="utf-8").strip() or None
            except OSError:
                version = None
    return {
        "commit_sha": sha or "unknown",
        "build_time": built,
        "version": version or "unknown",
        "source": ("explicit" if commit_sha else
                   "env" if sha else
                   "version_file" if version not in (None, "unknown") else "unknown"),
    }
