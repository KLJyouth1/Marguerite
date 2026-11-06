from __future__ import annotations

import hashlib
from pathlib import Path, PurePosixPath
import re
import zipfile

MAX_UPLOAD_BYTES = 200 * 1024 * 1024
MAX_UNCOMPRESSED_BYTES = 2 * 1024 * 1024 * 1024
CHUNK_BYTES = 1024 * 1024
SCRIPT_PATTERN = re.compile(rb"<\s*/?\s*script\b", re.IGNORECASE)
ABSOLUTE_PATH_PATTERN = re.compile(rb"(?:\b[A-Za-z]:[\\/]|(?<![\w])/(?:home|Users|root)/)", re.IGNORECASE)


class BundleError(ValueError):
    pass


def sha256_file(path: Path) -> tuple[int, str]:
    digest = hashlib.sha256()
    size = 0
    with path.open("rb") as stream:
        while chunk := stream.read(CHUNK_BYTES):
            size += len(chunk)
            digest.update(chunk)
    return size, digest.hexdigest()


def validate_original_filename(filename: str) -> str:
    if not filename or filename in {".", ".."} or "/" in filename or "\\" in filename or "\x00" in filename:
        raise BundleError("文件名含路径穿越")
    if filename.endswith(".marguerite-bundle"):
        return ".marguerite-bundle"
    if filename.endswith(".zip"):
        return ".zip"
    raise BundleError("仅允许 .marguerite-bundle 或 .zip")


def _validate_archive_path(name: str) -> None:
    if not name or "\x00" in name or "\\" in name or name.startswith("/") or re.match(r"^[A-Za-z]:", name):
        raise BundleError("bundle 内含绝对路径或路径穿越")
    parts = PurePosixPath(name).parts
    if any(part in {"", ".", ".."} for part in parts):
        raise BundleError("bundle 内含路径穿越")


def scan_bundle(path: Path) -> None:
    try:
        with zipfile.ZipFile(path) as archive:
            declared_total = 0
            actual_total = 0
            for info in archive.infolist():
                _validate_archive_path(info.filename)
                if info.is_dir():
                    continue
                declared_total += info.file_size
                if info.file_size > MAX_UPLOAD_BYTES or declared_total > MAX_UNCOMPRESSED_BYTES:
                    raise BundleError("bundle 解压体积超过上限")
                carry = b""
                with archive.open(info) as stream:
                    while chunk := stream.read(CHUNK_BYTES):
                        actual_total += len(chunk)
                        if actual_total > MAX_UNCOMPRESSED_BYTES:
                            raise BundleError("bundle 解压体积超过上限")
                        data = carry + chunk
                        if SCRIPT_PATTERN.search(data):
                            raise BundleError("bundle 命中 <script> 扫描规则")
                        if ABSOLUTE_PATH_PATTERN.search(data):
                            raise BundleError("bundle 命中绝对路径扫描规则")
                        carry = data[-128:]
    except BundleError:
        raise
    except (OSError, zipfile.BadZipFile, RuntimeError, NotImplementedError) as exc:
        raise BundleError("bundle 不是可读取的 ZIP") from exc
