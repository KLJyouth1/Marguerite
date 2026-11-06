#!/usr/bin/env python3
"""CasePackage v1：确定性打包、完整性校验、安全解包与只读内容检查。

源目录必须含 manifest.json；files 可以是路径字符串或仅含 path 的对象。
pack 会重算 size/sha256，在 ZIP 内及 --out 同目录各写一份 manifest.json。
ZIP 使用固定时间戳与排序条目；固定 created_at 时同一输入得到同一 ZIP 字节。

安全上限使用二进制单位：单文件 > 200 MiB（200 * 1024**2）或解压总量
> 2 GiB（2 * 1024**3）即拒绝；等于阈值允许。上限在读取压缩数据前检查，
解压与哈希过程中再次检查，不能只信 ZIP 中心目录。
"""

from __future__ import annotations

import argparse
from datetime import datetime, timedelta, timezone
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import runpy
import shutil
import stat
import sys
import tempfile
import zipfile

SCHEMA_VERSION = "casepackage/v1"
MAX_FILE_BYTES = 200 * 1024 * 1024
MAX_TOTAL_BYTES = 2 * 1024 * 1024 * 1024
CHUNK_BYTES = 1024 * 1024
TZ_UTC_8 = timezone(timedelta(hours=8))
RESERVED_WINDOWS_NAMES = {
    "CON", "PRN", "AUX", "NUL",
    *(f"COM{index}" for index in range(1, 10)),
    *(f"LPT{index}" for index in range(1, 10)),
}

# 规则表按“规则名 + 正则”维护；输出只给位置与规则名，不回显可疑内容。
SCAN_RULES = (
    ("script_tag", re.compile(r"(?i)<\s*/?\s*script\b")),
    ("javascript_url", re.compile(r"(?i)javascript\s*:")),
    (
        "inline_event_handler",
        re.compile(
            r"(?i)\bon(?:auxclick|beforeinput|blur|change|click|contextmenu|copy|cut|"
            r"dblclick|drag|dragend|dragenter|dragleave|dragover|dragstart|drop|error|"
            r"focus|input|keydown|keypress|keyup|load|mousedown|mouseenter|mouseleave|"
            r"mousemove|mouseout|mouseover|mouseup|paste|pointerdown|pointermove|"
            r"pointerup|scroll|submit|touchcancel|touchend|touchmove|touchstart|wheel)\s*="
        ),
    ),
    (
        "prompt_injection_ignore_instructions",
        re.compile(
            r"(?i)(?:忽略(?:以上|上述|之前|先前)(?:的)?(?:所有|全部)?(?:指令|指示|规则|提示)|"
            r"ignore\s+(?:all\s+)?(?:previous|above|prior)\s+(?:instructions|prompts|rules))"
        ),
    ),
    (
        "prompt_injection_privilege_claim",
        re.compile(
            r"(?i)(?:你现在是(?:系统管理员|超级管理员|root|admin)|"
            r"you\s+are\s+now\s+(?:the\s+)?(?:system\s+administrator|administrator|root))"
        ),
    ),
    (
        "prompt_injection_bypass_safety",
        re.compile(
            r"(?i)(?:(?:绕过|禁用|关闭)(?:安全|审批|权限|沙箱)|"
            r"(?:bypass|disable)\s+(?:safety|approval|permissions?|sandbox))"
        ),
    ),
    ("absolute_local_path", re.compile(r"(?i)(?:\b[A-Z]:[\\/]|(?<![\w])/(?:home|Users|root)/)")),
)

# 直接复用仓库门禁的正则和占位符判定，避免两套密钥规则漂移。
_SECRET_RULES = runpy.run_path(str(Path(__file__).with_name("check-secrets.py")))
SECRET_PATTERNS = _SECRET_RULES["PATTERNS"]
SECRET_PLACEHOLDER = _SECRET_RULES["PLACEHOLDER"]

REQUIRED_OBJECTS = ("tool_contract", "budget_template", "permissions", "fallback")


class CaseError(Exception):
    def __init__(self, reason: str):
        super().__init__(reason)
        self.reason = reason


def validate_relative_path(value: object) -> str:
    if not isinstance(value, str) or not value or "\x00" in value:
        raise CaseError("path_traversal")
    if "\\" in value or ":" in value or value.startswith("/"):
        raise CaseError("path_traversal")
    parts = value.split("/")
    if any(part in ("", ".", "..") for part in parts):
        raise CaseError("path_traversal")
    for part in parts:
        if part != part.rstrip(" ."):
            raise CaseError("path_traversal")
        windows_stem = part.split(".", 1)[0].upper()
        if windows_stem in RESERVED_WINDOWS_NAMES:
            raise CaseError("path_traversal")
    return str(PurePosixPath(*parts))


def validate_created_at(value: object) -> None:
    if not isinstance(value, str) or not value.endswith("+08:00"):
        raise CaseError("manifest_invalid")
    try:
        parsed = datetime.fromisoformat(value)
    except ValueError as exc:
        raise CaseError("manifest_invalid") from exc
    if parsed.utcoffset() != timedelta(hours=8):
        raise CaseError("manifest_invalid")


def validate_manifest(value: object, *, require_integrity: bool) -> dict:
    if not isinstance(value, dict) or value.get("schema_version") != SCHEMA_VERSION:
        raise CaseError("manifest_invalid")
    validate_created_at(value.get("created_at"))
    if any(not isinstance(value.get(key), dict) for key in REQUIRED_OBJECTS):
        raise CaseError("manifest_invalid")
    if not isinstance(value.get("checks"), list) or not isinstance(value.get("files"), list):
        raise CaseError("manifest_invalid")

    seen: set[str] = set()
    folded: set[str] = set()
    total = 0
    for item in value["files"]:
        if isinstance(item, str) and not require_integrity:
            item = {"path": item}
        if not isinstance(item, dict):
            raise CaseError("manifest_invalid")
        path = validate_relative_path(item.get("path"))
        if path == "manifest.json" or path in seen or path.casefold() in folded:
            raise CaseError("manifest_invalid")
        seen.add(path)
        folded.add(path.casefold())
        if require_integrity:
            size = item.get("size")
            digest = item.get("sha256")
            if isinstance(size, bool) or not isinstance(size, int) or size < 0:
                raise CaseError("manifest_invalid")
            if not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest):
                raise CaseError("manifest_invalid")
            if size > MAX_FILE_BYTES:
                raise CaseError("oversize")
            total += size
            if total > MAX_TOTAL_BYTES:
                raise CaseError("oversize")
    return value


def load_json_bytes(data: bytes) -> dict:
    try:
        value = json.loads(data.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise CaseError("manifest_invalid") from exc
    if not isinstance(value, dict):
        raise CaseError("manifest_invalid")
    return value


def archive_files(archive: zipfile.ZipFile) -> dict[str, zipfile.ZipInfo]:
    files: dict[str, zipfile.ZipInfo] = {}
    folded: set[str] = set()
    total = 0
    for info in archive.infolist():
        name = info.filename
        is_directory = info.is_dir()
        validate_relative_path(name[:-1] if is_directory and name.endswith("/") else name)
        collision_key = name.casefold()
        if collision_key in folded:
            raise CaseError("manifest_invalid")
        folded.add(collision_key)
        mode = (info.external_attr >> 16) & 0xFFFF
        if stat.S_ISLNK(mode):
            raise CaseError("path_traversal")
        if is_directory:
            continue
        if info.file_size > MAX_FILE_BYTES:
            raise CaseError("oversize")
        total += info.file_size
        if total > MAX_TOTAL_BYTES:
            raise CaseError("oversize")
        files[name] = info
    return files


def hash_stream(stream, *, limit: int = MAX_FILE_BYTES) -> tuple[int, str]:
    digest = hashlib.sha256()
    size = 0
    while True:
        chunk = stream.read(CHUNK_BYTES)
        if not chunk:
            break
        size += len(chunk)
        if size > limit:
            raise CaseError("oversize")
        digest.update(chunk)
    return size, digest.hexdigest()


def hash_path(path: Path) -> tuple[int, str]:
    with path.open("rb") as stream:
        return hash_stream(stream)


def hash_zip_entry(archive: zipfile.ZipFile, info: zipfile.ZipInfo) -> tuple[int, str]:
    try:
        with archive.open(info, "r") as stream:
            return hash_stream(stream)
    except (zipfile.BadZipFile, RuntimeError, NotImplementedError) as exc:
        raise CaseError("hash_mismatch") from exc


def verify_archive(path: Path) -> dict:
    try:
        with zipfile.ZipFile(path, "r") as archive:
            files = archive_files(archive)
            manifest_info = files.get("manifest.json")
            if manifest_info is None:
                raise CaseError("manifest_invalid")
            try:
                with archive.open(manifest_info, "r") as stream:
                    manifest_data = stream.read(MAX_FILE_BYTES + 1)
            except (zipfile.BadZipFile, RuntimeError, NotImplementedError) as exc:
                raise CaseError("manifest_invalid") from exc
            if len(manifest_data) > MAX_FILE_BYTES:
                raise CaseError("oversize")
            manifest = validate_manifest(load_json_bytes(manifest_data), require_integrity=True)
            expected = {item["path"]: item for item in manifest["files"]}
            actual = set(files) - {"manifest.json"}
            if any(path not in actual for path in expected):
                raise CaseError("missing_file")
            if actual != set(expected):
                raise CaseError("unexpected_file")

            actual_total = manifest_info.file_size
            for name in sorted(expected):
                descriptor = expected[name]
                info = files[name]
                if info.file_size != descriptor["size"]:
                    raise CaseError("hash_mismatch")
                size, digest = hash_zip_entry(archive, info)
                actual_total += size
                if actual_total > MAX_TOTAL_BYTES:
                    raise CaseError("oversize")
                if size != descriptor["size"] or digest != descriptor["sha256"]:
                    raise CaseError("hash_mismatch")
            return manifest
    except CaseError:
        raise
    except (OSError, zipfile.BadZipFile) as exc:
        raise CaseError("manifest_invalid") from exc


def scan_stream(stream, path: str) -> list[tuple[str, int, str]]:
    hits: list[tuple[str, int, str]] = []
    for line_number, raw_line in enumerate(stream, 1):
        if b"\x00" in raw_line:
            return hits
        try:
            line = raw_line.decode("utf-8")
        except UnicodeDecodeError:
            return hits
        for name, pattern in SCAN_RULES:
            if pattern.search(line):
                hits.append((path, line_number, name))
        for pattern in SECRET_PATTERNS:
            match = pattern.search(line)
            if match and not SECRET_PLACEHOLDER.search(match.group(0)):
                hits.append((path, line_number, "secret_key"))
                break
    return hits


def scan_path(path: Path, display_path: str) -> list[tuple[str, int, str]]:
    try:
        with path.open("rb") as stream:
            return scan_stream(stream, display_path)
    except OSError as exc:
        raise CaseError("missing_file") from exc


def scan_archive(path: Path) -> list[tuple[str, int, str]]:
    hits: list[tuple[str, int, str]] = []
    try:
        with zipfile.ZipFile(path, "r") as archive:
            files = archive_files(archive)
            for name in sorted(files):
                with archive.open(files[name], "r") as stream:
                    hits.extend(scan_stream(stream, name))
    except CaseError:
        raise
    except (OSError, zipfile.BadZipFile, RuntimeError, NotImplementedError) as exc:
        raise CaseError("manifest_invalid") from exc
    return sorted(hits)


def print_hits(hits: list[tuple[str, int, str]]) -> None:
    for path, line, rule in hits:
        print(f"{path}:{line}: {rule}")


def source_file(src: Path, relative: str) -> Path:
    candidate = src.joinpath(*PurePosixPath(relative).parts)
    try:
        resolved_src = src.resolve(strict=True)
        resolved = candidate.resolve(strict=True)
    except OSError as exc:
        raise CaseError("missing_file") from exc
    if resolved_src != resolved and resolved_src not in resolved.parents:
        raise CaseError("path_traversal")
    current = candidate
    while current != src and current != current.parent:
        if current.is_symlink():
            raise CaseError("path_traversal")
        current = current.parent
    if not candidate.is_file():
        raise CaseError("missing_file")
    return candidate


def pack_case(src: Path, out: Path) -> None:
    manifest_path = src / "manifest.json"
    try:
        source_manifest = load_json_bytes(manifest_path.read_bytes())
    except OSError as exc:
        raise CaseError("manifest_invalid") from exc
    if "created_at" not in source_manifest:
        source_manifest["created_at"] = datetime.now(TZ_UTC_8).isoformat(timespec="seconds")
    source_manifest = validate_manifest(source_manifest, require_integrity=False)

    paths = [item["path"] if isinstance(item, dict) else item for item in source_manifest["files"]]
    descriptors = []
    hits = scan_path(manifest_path, "manifest.json")
    total = 0
    for relative in sorted(paths):
        payload = source_file(src, relative)
        size, digest = hash_path(payload)
        if size > MAX_FILE_BYTES:
            raise CaseError("oversize")
        total += size
        if total > MAX_TOTAL_BYTES:
            raise CaseError("oversize")
        descriptors.append({"path": relative, "size": size, "sha256": digest})
        hits.extend(scan_path(payload, relative))
    if hits:
        print_hits(sorted(hits))
        raise CaseError("suspicious_content")

    manifest = dict(source_manifest)
    manifest["files"] = descriptors
    manifest_data = (json.dumps(manifest, ensure_ascii=False, sort_keys=True, indent=2) + "\n").encode("utf-8")
    if len(manifest_data) > MAX_FILE_BYTES or total + len(manifest_data) > MAX_TOTAL_BYTES:
        raise CaseError("oversize")
    if out.name == "manifest.json":
        raise CaseError("manifest_invalid")
    out.parent.mkdir(parents=True, exist_ok=True)

    fd, temporary_name = tempfile.mkstemp(prefix=f".{out.name}.", suffix=".partial", dir=out.parent)
    os.close(fd)
    temporary = Path(temporary_name)
    try:
        with zipfile.ZipFile(temporary, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
            for descriptor in descriptors:
                info = zipfile.ZipInfo(descriptor["path"], date_time=(1980, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                info.create_system = 3
                info.external_attr = (stat.S_IFREG | 0o600) << 16
                with source_file(src, descriptor["path"]).open("rb") as source:
                    with archive.open(info, "w") as target:
                        shutil.copyfileobj(source, target, CHUNK_BYTES)
            info = zipfile.ZipInfo("manifest.json", date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | 0o600) << 16
            archive.writestr(info, manifest_data)
        os.replace(temporary, out)
    finally:
        if temporary.exists():
            temporary.unlink()
    (out.parent / "manifest.json").write_bytes(manifest_data)


def unpack_case(path: Path, out: Path) -> None:
    manifest = verify_archive(path)
    hits = scan_archive(path)
    if hits:
        print_hits(hits)
        raise CaseError("suspicious_content")
    if out.exists():
        raise CaseError("output_exists")
    out.parent.mkdir(parents=True, exist_ok=True)
    temporary = Path(tempfile.mkdtemp(prefix=f".{out.name}.partial-", dir=out.parent))
    moved = False
    try:
        with zipfile.ZipFile(path, "r") as archive:
            files = archive_files(archive)
            total = 0
            for name in sorted(files):
                target = temporary.joinpath(*PurePosixPath(name).parts)
                target.parent.mkdir(parents=True, exist_ok=True)
                try:
                    file_size = 0
                    with archive.open(files[name], "r") as source, target.open("xb") as destination:
                        while True:
                            chunk = source.read(CHUNK_BYTES)
                            if not chunk:
                                break
                            total += len(chunk)
                            file_size += len(chunk)
                            if total > MAX_TOTAL_BYTES or file_size > MAX_FILE_BYTES:
                                raise CaseError("oversize")
                            destination.write(chunk)
                except (zipfile.BadZipFile, RuntimeError, NotImplementedError) as exc:
                    raise CaseError("hash_mismatch") from exc

        for descriptor in manifest["files"]:
            extracted = temporary.joinpath(*PurePosixPath(descriptor["path"]).parts)
            size, digest = hash_path(extracted)
            if size != descriptor["size"] or digest != descriptor["sha256"]:
                raise CaseError("hash_mismatch")
        os.replace(temporary, out)
        moved = True
    finally:
        if not moved:
            shutil.rmtree(temporary, ignore_errors=True)


def inspect_case(path: Path) -> int:
    manifest = verify_archive(path)
    hits = scan_archive(path)
    total = sum(item["size"] for item in manifest["files"])
    print(f"files={len(manifest['files'])} total_bytes={total} suspicious_patterns={len(hits)}")
    print_hits(hits)
    return 1 if hits else 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    pack = subparsers.add_parser("pack", help="按源 manifest.json 打包并复算哈希")
    pack.add_argument("--src", type=Path, required=True)
    pack.add_argument("--out", type=Path, required=True)

    for command in ("verify", "inspect"):
        child = subparsers.add_parser(command)
        child.add_argument("file", type=Path)

    unpack = subparsers.add_parser("unpack", help="校验、扫描后安全解包")
    unpack.add_argument("file", type=Path)
    unpack.add_argument("--out", type=Path, required=True)
    return parser


def main(argv: list[str] | None = None) -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    args = build_parser().parse_args(argv)
    try:
        if args.command == "pack":
            pack_case(args.src, args.out)
            print(f"packed:{args.out}")
            return 0
        if args.command == "verify":
            verify_archive(args.file)
            print("verified")
            return 0
        if args.command == "inspect":
            return inspect_case(args.file)
        if args.command == "unpack":
            unpack_case(args.file, args.out)
            print(f"unpacked:{args.out}")
            return 0
        return 2
    except CaseError as exc:
        print(f"unverified:{exc.reason}")
        return 1
    except OSError:
        print("unverified:manifest_invalid")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
