#!/usr/bin/env python3
"""已装版本对账门禁 —— 用户机器上「装的那份」是否等于仓库当前源码的构建。

## 为什么需要它（P1-17）

2026-11 的会话记录里出现过多起「改完了、用户却看不见」的事故，根因都是同一条：
**安装目录里的 marguerite-gui.exe 与仓库当前源码不是同一次构建**。历史形态包括
8 月旧副本、手工热替换的 debug 构建、以及注册表仍写着上一版而 exe 已被换掉。
这些状态用肉眼看不出来：exe 的 FileVersion 可能正确，但内容（SHA256）与构建
产物不一致，或者卸载项版本与 exe 版本互相矛盾。

本脚本把这件事固化成机械对账，任何一项不一致即 `exit 1`：

    1. 已装 exe 的 FileVersion          vs core/Cargo.toml（单一事实源）
    2. 注册表卸载项的 DisplayVersion    vs core/Cargo.toml
    3. （可选）已装 exe 的 SHA256       vs --expected-exe / --expected-sha256

## 用法

    python scripts/check-installed-build.py
    python scripts/check-installed-build.py --install-dir "C:\\Users\\me\\AppData\\Local\\Marguerite"
    python scripts/check-installed-build.py --expected-exe C:\\build\\marguerite-gui.exe
    python scripts/check-installed-build.py --expected-sha256 <hex> --json

## 退出码

    0 = 全部一致
    1 = 存在不一致（红）
    2 = 无法取证（找不到安装目录 / 读不出版本），**不得当成通过**
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

if hasattr(sys.stdout, "reconfigure"):
    # Windows 控制台默认 cp936，重定向到文件时中文会按 GBK 落盘（见 AGENTS.md §8）。
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CANON = os.path.join(ROOT, "core", "Cargo.toml")
RE_TOML_VERSION = re.compile(r'(?m)^version\s*=\s*"([^"]+)"')


def repo_version() -> str | None:
    try:
        with open(CANON, encoding="utf-8") as handle:
            match = RE_TOML_VERSION.search(handle.read())
    except OSError:
        return None
    return match.group(1) if match else None


def file_version(path: str) -> str | None:
    """读 PE 文件版本（借 PowerShell 的 VersionInfo，不引第三方依赖）。"""
    if not os.path.isfile(path):
        return None
    literal = path.replace("'", "''")
    try:
        out = subprocess.run(
            [
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                f"(Get-Item -LiteralPath '{literal}').VersionInfo.FileVersion",
            ],
            capture_output=True,
            text=True,
            timeout=20,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    value = out.stdout.strip()
    return value or None


def sha256(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest().upper()


def registry_entries() -> list[dict]:
    """枚举卸载项里的 Marguerite 条目（HKCU + HKLM）。"""
    if sys.platform != "win32":
        return []
    import winreg

    roots = [
        ("HKCU", winreg.HKEY_CURRENT_USER),
        ("HKLM", winreg.HKEY_LOCAL_MACHINE),
    ]
    paths = [
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ]
    entries: list[dict] = []
    for root_name, root in roots:
        for sub in paths:
            try:
                key = winreg.OpenKey(root, sub)
            except OSError:
                continue
            with key:
                index = 0
                while True:
                    try:
                        child_name = winreg.EnumKey(key, index)
                    except OSError:
                        break
                    index += 1
                    try:
                        child = winreg.OpenKey(key, child_name)
                    except OSError:
                        continue
                    with child:
                        record: dict[str, str] = {}
                        for value_name in ("DisplayName", "DisplayVersion", "InstallLocation", "UninstallString"):
                            try:
                                record[value_name] = str(winreg.QueryValueEx(child, value_name)[0])
                            except OSError:
                                record[value_name] = ""
                        if "marguerite" in record.get("DisplayName", "").lower():
                            record["key"] = f"{root_name}\\{sub}\\{child_name}"
                            entries.append(record)
    return entries


def default_install_dir() -> str | None:
    for entry in registry_entries():
        location = entry.get("InstallLocation", "").strip().strip('"')
        if location and os.path.isdir(location):
            return location
    local = os.environ.get("LOCALAPPDATA")
    if local:
        candidate = os.path.join(local, "Marguerite")
        if os.path.isdir(candidate):
            return candidate
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description="已装 Marguerite 与仓库源码版本对账")
    parser.add_argument("--install-dir", help="安装目录（默认从卸载项/%%LOCALAPPDATA%% 推断）")
    parser.add_argument("--expected-exe", help="期望内容一致的构建产物路径（比对 SHA256）")
    parser.add_argument("--expected-sha256", help="期望的安装 exe SHA256")
    parser.add_argument("--json", action="store_true", help="只输出 JSON")
    args = parser.parse_args()

    expected_version = repo_version()
    if not expected_version:
        print(f"[FAIL] 无法从 {CANON} 读取版本号", file=sys.stderr)
        return 2

    install_dir = args.install_dir or default_install_dir()
    if not install_dir:
        print("[FAIL] 找不到安装目录（注册表无 InstallLocation，且 %LOCALAPPDATA%\\Marguerite 不存在）")
        return 2

    exe = os.path.join(install_dir, "marguerite-gui.exe")
    if not os.path.isfile(exe):
        print(f"[FAIL] 安装目录缺少 marguerite-gui.exe：{exe}")
        return 2

    entries = registry_entries()
    installed_version = file_version(exe)
    installed_sha = sha256(exe)
    stat = os.stat(exe)
    mtime = subprocess.run(
        [
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            f"(Get-Item -LiteralPath '{exe.replace(chr(39), chr(39) * 2)}').LastWriteTime.ToString('o')",
        ],
        capture_output=True,
        text=True,
        timeout=20,
    ).stdout.strip()

    checks: list[dict] = []

    def add(check_id: str, ok: bool, detail: str) -> None:
        checks.append({"id": check_id, "ok": ok, "detail": detail})

    add(
        "installed-version",
        installed_version == expected_version,
        f"{exe}: FileVersion={installed_version or '未知'}，仓库={expected_version}",
    )

    registry_versions = sorted({e.get("DisplayVersion", "").strip() for e in entries if e.get("DisplayVersion")})
    registry_text = "、".join(registry_versions) if registry_versions else "（未登记）"
    add(
        "registry-version",
        registry_versions == [expected_version],
        f"卸载项 DisplayVersion={registry_text}，仓库={expected_version}",
    )

    if args.expected_exe:
        expected_path = os.path.abspath(args.expected_exe)
        if not os.path.isfile(expected_path):
            add("content-hash", False, f"期望产物不存在：{expected_path}")
        else:
            expected_sha = sha256(expected_path)
            add(
                "content-hash",
                expected_sha == installed_sha,
                f"已装={installed_sha[:16]}… 期望={expected_sha[:16]}…（{expected_path}）",
            )

    if args.expected_sha256:
        wanted = args.expected_sha256.strip().upper()
        add("content-hash", wanted == installed_sha, f"已装={installed_sha[:16]}… 期望={wanted[:16]}…")

    failed = [c for c in checks if not c["ok"]]
    payload = {
        "ok": not failed,
        "installDir": install_dir,
        "exe": exe,
        "installedVersion": installed_version,
        "repoVersion": expected_version,
        "sha256": installed_sha,
        "bytes": stat.st_size,
        "lastWriteTime": mtime,
        "registry": [
            {
                "key": e.get("key", ""),
                "displayVersion": e.get("DisplayVersion", ""),
                "installLocation": e.get("InstallLocation", ""),
            }
            for e in entries
        ],
        "checks": checks,
    }

    if args.json:
        print(json.dumps(payload, ensure_ascii=False, indent=2))
    else:
        print(f"安装目录 : {install_dir}")
        print(f"已装 exe : {exe}")
        print(f"文件时间 : {mtime}  {stat.st_size} bytes")
        print(f"SHA256   : {installed_sha}")
        print()
        for check in checks:
            print(f"[{'PASS' if check['ok'] else 'FAIL'}] {check['id']}: {check['detail']}")
        print()
        print("结论:", "PASS — 已装版本与仓库源码一致" if not failed else "FAIL — 已装版本与仓库源码不一致")

    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
