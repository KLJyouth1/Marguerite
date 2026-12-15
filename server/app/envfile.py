from __future__ import annotations

import os
from pathlib import Path
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def env_path() -> Path:
    return Path(os.environ.get("SITE_ENV_FILE", str(ROOT / ".env")))


def read_env(path: str | Path | None = None) -> dict[str, str]:
    """读取 env 文件为字典；不存在一律返回空。

    省略 `path` 时读 [`env_path`]；显式给定时读该文件
    （运维端点要读 systemd 的 `/etc/marguerite-site.env`，不能落到默认位置）。
    """
    result: dict[str, str] = {}
    if path is None:
        path = env_path()
    path = Path(path)
    if not path.is_file():
        return result
    for raw_line in path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        result[key.strip()] = value.strip()
    return result


def update_env(updates: dict[str, str]) -> None:
    path = env_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = path.read_text(encoding="utf-8").splitlines() if path.is_file() else []
    remaining = dict(updates)
    output = []
    for line in lines:
        if "=" in line and not line.lstrip().startswith("#"):
            key = line.split("=", 1)[0].strip()
            if key in remaining:
                output.append(f"{key}={remaining.pop(key)}")
                continue
        output.append(line)
    output.extend(f"{key}={value}" for key, value in remaining.items())
    fd, temporary_name = tempfile.mkstemp(prefix=".env.", dir=path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as stream:
            stream.write("\n".join(output) + "\n")
        os.replace(temporary_name, path)
        try:
            path.chmod(0o600)
        except OSError:
            pass
    finally:
        if os.path.exists(temporary_name):
            os.unlink(temporary_name)
    os.environ.update(updates)
