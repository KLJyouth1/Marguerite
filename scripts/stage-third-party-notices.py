# SPDX-License-Identifier: MIT
# 将第三方声明与机械依赖清单放入 Tauri resources；--verify 核对暂存与打包接线。
import argparse
import hashlib
import json
import shutil
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

ROOT = Path(__file__).resolve().parent.parent
FILES = {
    "LICENSE": "LICENSE",
    "THIRD_PARTY_NOTICES.md": "THIRD_PARTY_NOTICES.md",
    "pyengine/THIRD_PARTY_NOTICES.md": "pyengine/THIRD_PARTY_NOTICES.md",
    "licenses/rust.json": "licenses/rust.json",
    "licenses/webui.json": "licenses/webui.json",
    "licenses/pyengine.json": "licenses/pyengine.json",
}


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_sources() -> None:
    for source in FILES:
        path = ROOT / source
        if not path.is_file() or path.stat().st_size == 0:
            raise RuntimeError(f"声明来源缺失或为空：{source}")
        if source.endswith(".json"):
            data = json.loads(path.read_text(encoding="utf-8"))
            if data.get("package_count") != len(data.get("packages", [])):
                raise RuntimeError(f"依赖清单计数不一致：{source}")


def stage(destination: Path) -> None:
    validate_sources()
    destination.mkdir(parents=True, exist_ok=True)
    for source, target in FILES.items():
        src = ROOT / source
        dst = destination / target
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
        if not dst.is_file() or digest(src) != digest(dst):
            raise RuntimeError(f"暂存后哈希不一致：{source} -> {dst}")
        print(f"[PASS] 暂存 {source} -> {dst}")


def verify(destination: Path) -> None:
    validate_sources()
    for source, target in FILES.items():
        src = ROOT / source
        dst = destination / target
        if not dst.is_file() or digest(src) != digest(dst):
            raise RuntimeError(f"暂存文件缺失或不是最新副本：{dst}")
        print(f"[PASS] 暂存哈希一致 {dst}")

    config = json.loads((ROOT / "gui/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
    resources = config.get("bundle", {}).get("resources", [])
    if "resources" not in resources and "resources/licenses" not in resources:
        raise RuntimeError("tauri.conf.json 的 bundle.resources 未覆盖 resources/licenses")
    print("[PASS] tauri.conf.json 的 resources 父目录覆盖 licenses/")

    for script in ("package_app.cmd", "package_full.cmd"):
        body = (ROOT / "scripts" / script).read_bytes()
        if b"stage-third-party-notices.py" not in body:
            raise RuntimeError(f"{script} 未调用 stage-third-party-notices.py")
        print(f"[PASS] {script} 已接线，下次打包会自动刷新暂存清单")


def main() -> int:
    parser = argparse.ArgumentParser(description="暂存并验证 Tauri 第三方许可资源")
    parser.add_argument("--staging-root", type=Path, default=ROOT / "gui/src-tauri/resources")
    parser.add_argument("--verify", action="store_true", help="只核验哈希、Tauri resources 与两条打包脚本接线")
    args = parser.parse_args()
    try:
        if args.verify:
            verify(args.staging_root)
        else:
            stage(args.staging_root)
        return 0
    except (OSError, ValueError, RuntimeError, json.JSONDecodeError) as exc:
        print(f"[FAIL] {exc}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
