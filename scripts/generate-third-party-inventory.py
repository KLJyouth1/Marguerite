# SPDX-License-Identifier: MIT
# 生成可重复对账的第三方依赖清单；只使用 Cargo/npm/Python 已有元数据。
import argparse
import hashlib
import json
import re
import subprocess
import sys
from email.parser import Parser
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

ROOT = Path(__file__).resolve().parent.parent
UNKNOWN = "UNKNOWN"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def license_or_unknown(value) -> str:
    if value is None:
        return UNKNOWN
    text = str(value).strip()
    return text if text and text.upper() not in {"UNKNOWN", "NONE", "NULL"} else UNKNOWN


def document(stack: str, source_inputs: list[str], packages: list[dict], note: str, lockfile: dict) -> dict:
    packages.sort(key=lambda p: (p["name"].casefold(), p["version"], p["source"]))
    unknown = []
    for package in packages:
        if package["license"] == UNKNOWN:
            unknown.append({**package, "reason": "权威元数据未提供可确定的许可证"})
    return {
        "schema_version": 1,
        "stack": stack,
        "source_inputs": source_inputs,
        "resolution_note": note,
        "lockfile": lockfile,
        "package_count": len(packages),
        "unknown_license_count": len(unknown),
        "packages": packages,
        "unknown_licenses": unknown,
    }


def generate_rust() -> dict:
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--offline"]
    proc = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if proc.returncode != 0:
        raise RuntimeError(f"cargo metadata 失败（exit {proc.returncode}）：{proc.stderr.strip()}")
    metadata = json.loads(proc.stdout)
    workspace_ids = set(metadata.get("workspace_members", []))
    packages = []
    for package in metadata.get("packages", []):
        if package.get("id") in workspace_ids:
            continue
        source = package.get("source")
        if not source:
            source = f"path:{package.get('manifest_path', UNKNOWN)}"
        packages.append({
            "name": package.get("name", UNKNOWN),
            "version": package.get("version", UNKNOWN),
            "license": license_or_unknown(package.get("license")),
            "source": source,
        })
    lock = ROOT / "Cargo.lock"
    return document(
        "rust",
        ["Cargo.lock", " ".join(command)],
        packages,
        "排除 workspace 自有成员；保留注册表、git 与路径依赖。",
        {"path": rel(lock), "sha256": sha256(lock)},
    )


def generate_webui() -> dict:
    lock = ROOT / "webui" / "package-lock.json"
    data = json.loads(lock.read_text(encoding="utf-8"))
    packages = []
    for lock_path, entry in data.get("packages", {}).items():
        if not lock_path:
            continue
        name = entry.get("name") or re.split(r"node_modules/", lock_path)[-1]
        source = entry.get("resolved") or f"package-lock:{lock_path}"
        package = {
            "name": name,
            "version": entry.get("version") or UNKNOWN,
            "license": license_or_unknown(entry.get("license")),
            "source": source,
            "lockfile_path": lock_path,
        }
        if entry.get("dev") is True:
            package["dev"] = True
        if entry.get("optional") is True:
            package["optional"] = True
        packages.append(package)
    return document(
        "webui",
        ["webui/package-lock.json"],
        packages,
        "包含直接与传递依赖；dev/optional 标记原样保留，不靠 node_modules 补猜许可证。",
        {"path": rel(lock), "sha256": sha256(lock)},
    )


def python_license(message, dist: Path) -> str:
    expression = license_or_unknown(message.get("License-Expression"))
    if expression != UNKNOWN:
        return expression
    short = message.get("License")
    if short and len(short.strip()) <= 240 and "\n" not in short.strip():
        value = license_or_unknown(short)
        if value != UNKNOWN:
            return value
    classifiers = [
        item.rsplit(" :: ", 1)[-1]
        for item in (message.get_all("Classifier") or [])
        if item.startswith("License ::") and not item.endswith("License :: OSI Approved")
    ]
    if classifiers:
        return "; ".join(f"classifier:{item}" for item in classifiers)
    return UNKNOWN


def generate_pyengine() -> dict:
    requirements = ROOT / "scripts" / "pyengine-runtime-requirements.txt"
    site = ROOT / "gui" / "src-tauri" / "resources" / "python" / "Lib" / "site-packages"
    if not site.is_dir():
        raise RuntimeError(f"安装包专用 Python 运行时不存在：{site}；禁止回退到全局 pip freeze")
    packages = []
    for dist in sorted(site.glob("*.dist-info"), key=lambda p: p.name.casefold()):
        metadata_path = dist / "METADATA"
        if not metadata_path.is_file():
            packages.append({
                "name": dist.name.removesuffix(".dist-info"),
                "version": UNKNOWN,
                "license": UNKNOWN,
                "source": rel(dist),
            })
            continue
        message = Parser().parsestr(metadata_path.read_text(encoding="utf-8", errors="replace"))
        packages.append({
            "name": message.get("Name") or dist.name.removesuffix(".dist-info"),
            "version": message.get("Version") or UNKNOWN,
            "license": python_license(message, dist),
            "source": rel(metadata_path),
        })
    return document(
        "pyengine",
        ["scripts/pyengine-runtime-requirements.txt", rel(site) + "/*.dist-info/METADATA"],
        packages,
        "仓库没有 uv.lock；版本与许可证只读安装包专用 CPython 的 dist-info，不读取全局 Python 环境。",
        {"path": rel(requirements), "sha256": sha256(requirements)},
    )


GENERATORS = {"rust": generate_rust, "webui": generate_webui, "pyengine": generate_pyengine}


def main() -> int:
    parser = argparse.ArgumentParser(description="生成/对账第三方依赖 JSON 清单")
    parser.add_argument("--stack", choices=[*GENERATORS, "all"], default="all")
    parser.add_argument("--check", action="store_true", help="只重新计算并与已提交 JSON 对账，不写文件")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "licenses")
    args = parser.parse_args()
    stacks = list(GENERATORS) if args.stack == "all" else [args.stack]
    try:
        for stack in stacks:
            generated = GENERATORS[stack]()
            output = args.output_dir / f"{stack}.json"
            if args.check:
                if not output.is_file():
                    print(f"[FAIL] {stack}: 清单不存在 {output}")
                    return 1
                current = json.loads(output.read_text(encoding="utf-8"))
                if current != generated:
                    print(f"[FAIL] {stack}: 清单与权威元数据不一致，请重新生成 {output}")
                    return 1
                action = "对账一致"
            else:
                output.parent.mkdir(parents=True, exist_ok=True)
                output.write_text(json.dumps(generated, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
                action = "已生成"
            print(
                f"[PASS] {stack}: {action} {output}；"
                f"总条目={generated['package_count']}；未知许可={generated['unknown_license_count']}"
            )
        return 0
    except (OSError, ValueError, RuntimeError, json.JSONDecodeError) as exc:
        print(f"[FAIL] {exc}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
