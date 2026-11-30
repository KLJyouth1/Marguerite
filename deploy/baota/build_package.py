#!/usr/bin/env python3
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import sys
import time
import zipfile

ROOT = Path(__file__).resolve().parent
import sys
sys.path.insert(0, str(ROOT.parent))
from public_payload import include_payload
REPO = ROOT.parents[1]
SITE = REPO / "website"
SETTLE_SECONDS = float(os.environ.get("MARGUERITE_BUILD_SETTLE_SECONDS", "5"))
MIN_QUIET_SECONDS = float(os.environ.get("MARGUERITE_BUILD_MIN_QUIET_SECONDS", "30"))
QUIET_TIMEOUT_SECONDS = float(os.environ.get("MARGUERITE_BUILD_QUIET_TIMEOUT_SECONDS", "180"))
PYENGINE_SRC = REPO / "pyengine" / "src"
PYENGINE_PKG = PYENGINE_SRC / "opensquilla"
NATIVE_TREE = REPO / "gui" / "src-tauri" / "resources" / "pyengine"
NATIVE_MANIFEST = NATIVE_TREE / "NATIVE.json"
NATIVE_REQUIRED_FIELDS = ("sourceFingerprint", "compiled")
GUARDED_SOURCE_DIRS = [PYENGINE_SRC, REPO / "core" / "src"]
SOURCE_MIN_QUIET_SECONDS = float(os.environ.get("MARGUERITE_PACKAGE_MIN_QUIET_SECONDS", "300"))
SOURCE_QUIET_TIMEOUT_SECONDS = float(os.environ.get("MARGUERITE_PACKAGE_QUIET_TIMEOUT_SECONDS", "600"))

SUPPORT_FILES = [
    ".env.example", "DEPLOY.md", "CUTOVER.md", "backup.sh", "install.sh", "nginx-site.conf.example",
    "requirements.txt", "smoke.sh", "start.sh", "stop.sh",
]

# 本脚本打的是网站部署包（server/app、server/db、server/config、scripts、wheels、website），
# 载荷里没有 pyengine（没有 .pyd、没有 opensquilla 源码、没有 NATIVE.json）。
# NATIVE.json 指纹校验的判据是「桌面安装包里 Python 侧车 .pyd 是否落后于源码」，
# 那个包由 scripts/package_full.cmd 的 Step 5c 负责。对不含 pyengine 的包跑 native 门禁
# 属于作用域错误：会让一个与 pyengine 无关的网站包被来源自桌面侧的陈旧指纹打回。
PAYLOAD_INCLUDES_PYENGINE = False


def add_tree(entries: dict[str, bytes], source: Path, prefix: str) -> None:
    for path in source.rglob("*"):
        if not path.is_file() or "__pycache__" in path.parts or path.suffix == ".pyc":
            continue
        name = f"{prefix}/{path.relative_to(source).as_posix()}"
        data = path.read_bytes()
        if include_payload(name, data):
            entries[name] = data


def website_snapshot() -> dict[str, tuple[int, int]]:
    """记录 website/ 下每个文件的 (mtime_ns, size)。"""
    snapshot: dict[str, tuple[int, int]] = {}
    for path in SITE.rglob("*"):
        if not path.is_file():
            continue
        stat = path.stat()
        snapshot[path.relative_to(SITE).as_posix()] = (stat.st_mtime_ns, stat.st_size)
    return snapshot


def ensure_website_quiet() -> list[str]:
    """官网线仍在改 website/：开包前要求静置窗口内零写入，且最近一次写入已过去 N 秒。

    两个条件都满足才允许打包，避免把另一条线的半成品封进包。
    """
    deadline = time.time() + QUIET_TIMEOUT_SECONDS
    while True:
        first = website_snapshot()
        time.sleep(SETTLE_SECONDS)
        second = website_snapshot()
        added = sorted(set(second) - set(first))
        removed = sorted(set(first) - set(second))
        changed = sorted(k for k in set(first) & set(second) if first[k] != second[k])
        newest = max((mtime for mtime, _ in second.values()), default=0)
        age = (time.time() - newest / 1e9) if newest else MIN_QUIET_SECONDS
        if not (added or removed or changed) and age >= MIN_QUIET_SECONDS:
            print(
                f"website_quiet=true files={len(second)} newest_age_s={age:.0f} "
                f"settle_window_s={SETTLE_SECONDS:.1f} min_quiet_s={MIN_QUIET_SECONDS:.0f}"
            )
            return []
        if time.time() >= deadline:
            print(
                f"[FAIL] website/ 未静置（最近写入 {age:.0f}s 前，要求 ≥{MIN_QUIET_SECONDS:.0f}s；"
                f"已等待 {QUIET_TIMEOUT_SECONDS:.0f}s），本次不打包。等官网线停手后重试：",
                file=sys.stderr,
            )
            for label, items in (("new", added), ("removed", removed), ("changed", changed)):
                for item in items:
                    print(f"  {label}: {item}", file=sys.stderr)
            return added + removed + changed or [f"newest_write_age_s={age:.0f}"]
        print(
            f"website_settle=not_quiet newest_age_s={age:.0f} new={len(added)} "
            f"changed={len(changed)} removed={len(removed)}；继续等待 ..."
        )


def engine_fingerprint() -> str:
    """与 scripts/compile_pyengine_native.py 的 source_fingerprint 保持同一算法。

    .pyd 与 .py 字节不可直接比较，SHA-256 判据落在「本次编译记录的源码指纹」上：
    NATIVE.json 里的指纹与当前源码不一致，就说明至少有一个模块的运行态来自旧源码。
    """
    digest = hashlib.sha256()
    for path in sorted(PYENGINE_PKG.rglob("*.py")):
        if "__pycache__" in path.parts:
            continue
        digest.update(path.relative_to(PYENGINE_PKG).as_posix().encode("utf-8"))
        digest.update(b"\0")
        digest.update(path.read_bytes())
        digest.update(b"\0")
    return digest.hexdigest()[:16]


def native_pyd_for(relative: Path) -> Path | None:
    base = NATIVE_TREE / "src" / "opensquilla" / relative.with_suffix("")
    candidates = [base.with_suffix(".pyd"), *sorted(base.parent.glob(f"{base.name}.*.pyd"))]
    return next((path for path in candidates if path.is_file()), None)


def native_manifest_problem() -> tuple[str, str] | None:
    """返回 (现象, 细节)；None 表示清单可读且字段齐全。

    读不出来不等于「没有原生运行态」：明文树打出来的包会把未加固源码和未编译的
    运行态一起发出去，所以缺失、坏格式、字段缺、指纹为空全部按红处理（fail-closed）。
    """
    shown = NATIVE_MANIFEST.relative_to(REPO).as_posix()
    if not NATIVE_MANIFEST.is_file():
        return "缺失", f"缺少原生清单 {shown}"
    try:
        manifest = json.loads(NATIVE_MANIFEST.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError) as exc:
        return "读不出", f"原生清单 {shown} 无法读取：{exc}"
    except ValueError as exc:
        return "格式坏", f"原生清单 {shown} 不是合法 JSON：{exc}"
    if not isinstance(manifest, dict):
        return "格式坏", f"原生清单 {shown} 顶层应为对象，实际是 {type(manifest).__name__}"
    missing = [name for name in NATIVE_REQUIRED_FIELDS if name not in manifest]
    if missing:
        return "字段缺", f"原生清单 {shown} 缺少字段：{', '.join(missing)}"
    compiled = manifest.get("compiled")
    if not isinstance(compiled, list) or not compiled:
        return "字段坏", f"原生清单 {shown} 的 compiled 不是非空列表（没有任何已编译模块）"
    fingerprint = manifest.get("sourceFingerprint")
    if not isinstance(fingerprint, str) or not fingerprint.strip():
        return "指纹为空", f"原生清单 {shown} 的 sourceFingerprint 为空，无法证明产物对应哪版源码"
    return None


def print_native_manifest_remedy() -> None:
    """清单红时的统一处置说明：只给「重编并校验」，不给任何绕行方式。"""
    shown = NATIVE_MANIFEST.relative_to(REPO).as_posix()
    print(
        "  生成方式：先冻结源码（pyengine/src、core/src 连续 5 分钟零写入），"
        "再在仓库根执行 `python scripts/compile_pyengine_native.py`；"
        f"它会全量重编 .pyd 并写出 {shown}。",
        file=sys.stderr,
    )
    print(
        "  生成后校验：sourceFingerprint 与当前源码指纹一致（SHA-256 判据）、逐文件 mtime 无落后、"
        "compileFailures 无新增；然后重跑本脚本，直到输出 pyd_stale=0。",
        file=sys.stderr,
    )
    print("  不要手写或修补 NATIVE.json，也不要绕过本门禁。", file=sys.stderr)


def check_native_freshness() -> bool:
    """拒绝打「包里运行态比源码旧」的包（mtime 逐文件 + 源码指纹双判据）。

    当前工作树的预期是红：源码线在原生重编后继续改了 .py，.pyd 没跟上。
    """
    problem = native_manifest_problem()
    if problem is not None:
        kind, detail = problem
        print(f"[FAIL] 原生清单{kind}：{detail}。本次拒绝打包（fail-closed）。", file=sys.stderr)
        print_native_manifest_remedy()
        return False
    manifest = json.loads(NATIVE_MANIFEST.read_text(encoding="utf-8"))
    stored = str(manifest["sourceFingerprint"])
    current = engine_fingerprint()
    stale: list[tuple[Path, Path, Path, float]] = []
    binary_modules = 0
    plaintext_modules = 0
    for path in sorted(PYENGINE_PKG.rglob("*.py")):
        if "__pycache__" in path.parts:
            continue
        relative = path.relative_to(PYENGINE_PKG)
        pyd = native_pyd_for(relative)
        if pyd is None:
            plaintext_modules += 1
            continue
        binary_modules += 1
        source_mtime = path.stat().st_mtime_ns
        artifact_mtime = pyd.stat().st_mtime_ns
        if artifact_mtime < source_mtime:
            stale.append((relative, path, pyd, (source_mtime - artifact_mtime) / 1e9))
    fingerprint_ok = stored == current
    if fingerprint_ok:
        print(f"native_fingerprint={current} match=true modules={binary_modules}+{plaintext_modules}plaintext")
    else:
        print(
            f"[FAIL] 源码指纹不一致（SHA-256 判据）：NATIVE.json={stored or '<empty>'} "
            f"当前源码={current}",
            file=sys.stderr,
        )
    if stale:
        print(
            f"[FAIL] 原生产物落后于源码：{len(stale)} 个 .pyd（mtime 判据），本次拒绝打包。"
            f"先冻结源码，再跑 scripts/compile_pyengine_native.py，校验指纹通过后重试：",
            file=sys.stderr,
        )
        for relative, source, artifact, lag in stale:
            print(
                f"  source=opensquilla/{relative.as_posix()} "
                f"src_mtime={time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(source.stat().st_mtime))} "
                f"pyd={artifact.relative_to(NATIVE_TREE).as_posix()} "
                f"pyd_mtime={time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(artifact.stat().st_mtime))} "
                f"lag={lag:.0f}s",
                file=sys.stderr,
            )
    return fingerprint_ok and not stale


def source_snapshot() -> dict[str, tuple[int, int]]:
    """pyengine/src 与 core/src 的 (mtime_ns, size)；__pycache__ 是导入副作用，不计入。"""
    snapshot: dict[str, tuple[int, int]] = {}
    for base in GUARDED_SOURCE_DIRS:
        if not base.is_dir():
            continue
        for path in base.rglob("*"):
            if not path.is_file() or "__pycache__" in path.parts:
                continue
            stat = path.stat()
            snapshot[path.relative_to(REPO).as_posix()] = (stat.st_mtime_ns, stat.st_size)
    return snapshot


def ensure_sources_quiet() -> list[str]:
    """源码冻结门禁：打包前 5 分钟内 pyengine/src、core/src 必须零写入。

    与 ensure_website_quiet() 同口径：两次快照对比 + 最近写入年龄，复查到超时为止。
    """
    deadline = time.time() + SOURCE_QUIET_TIMEOUT_SECONDS
    while True:
        first = source_snapshot()
        time.sleep(SETTLE_SECONDS)
        second = source_snapshot()
        added = sorted(set(second) - set(first))
        removed = sorted(set(first) - set(second))
        changed = sorted(key for key in set(first) & set(second) if first[key] != second[key])
        newest = max((mtime for mtime, _ in second.values()), default=0)
        age = (time.time() - newest / 1e9) if newest else SOURCE_MIN_QUIET_SECONDS
        if not (added or removed or changed) and age >= SOURCE_MIN_QUIET_SECONDS:
            print(
                f"source_quiet=true files={len(second)} newest_age_s={age:.0f} "
                f"min_quiet_s={SOURCE_MIN_QUIET_SECONDS:.0f}"
            )
            return []
        if time.time() >= deadline:
            print(
                f"[FAIL] 源码未冻结（最近写入 {age:.0f}s 前，要求 ≥{SOURCE_MIN_QUIET_SECONDS:.0f}s；"
                f"已等待 {SOURCE_QUIET_TIMEOUT_SECONDS:.0f}s），本次不打包：",
                file=sys.stderr,
            )
            for label, items in (("new", added), ("removed", removed), ("changed", changed)):
                for item in items:
                    print(f"  {label}: {item}", file=sys.stderr)
            return added + removed + changed or [f"newest_write_age_s={age:.0f}"]
        print(
            f"source_settle=not_quiet newest_age_s={age:.0f} new={len(added)} "
            f"changed={len(changed)} removed={len(removed)}；继续等待 ..."
        )


def package_freshness_readout() -> str:
    if not PAYLOAD_INCLUDES_PYENGINE:
        return (
            "pyengine_in_payload=false / native_freshness=not_applicable"
            "（pyengine 不在本包内，native 门禁不适用；桌面侧由 scripts/package_full.cmd Step 5c 负责）"
        )
    assets = sum(
        1
        for path in PYENGINE_SRC.rglob("*")
        if path.is_file() and "__pycache__" not in path.parts and path.suffix not in {".py", ".pyc", ".pyo", ".pyd"}
    )
    source_skills = sum(
        1 for path in (PYENGINE_PKG / "skills" / "bundled").iterdir() if path.is_dir() and (path / "SKILL.md").is_file()
    )
    native_skills = sum(
        1
        for path in (NATIVE_TREE / "src" / "opensquilla" / "skills" / "bundled").iterdir()
        if path.is_dir() and (path / "SKILL.md").is_file()
    )
    return (
        f"pyd_stale=0 / pyengine_assets={assets} / skills={source_skills}/{native_skills}/{native_skills} "
        f"/ fingerprint={engine_fingerprint()}"
    )


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    version = (REPO / "server" / "VERSION").read_text(encoding="utf-8").strip()
    if ensure_website_quiet():
        return 2
    # 顺序不可反转：源码冻结 → 全量原生重编 → 技能与指纹校验 → 才允许打包。
    # 冻结判定必须排在指纹判定之前：源码还在写时比较指纹只是在测一个移动靶。
    if ensure_sources_quiet():
        return 2
    # native 校验只针对「载荷里真的含 pyengine」的包；本网站包不含 pyengine，
    # 因此这里显式跳过并打印原因，而不是让桌面侧的陈旧指纹误伤本包（也不是无条件放行）。
    if PAYLOAD_INCLUDES_PYENGINE:
        if not check_native_freshness():
            return 4
    else:
        print(
            "pyengine_in_payload=false：pyengine 不在本包内，native 门禁不适用"
            "（桌面侧由 scripts/package_full.cmd 的 Step 5c 校验 NATIVE.json）"
        )
    entries: dict[str, bytes] = {}
    add_tree(entries, REPO / "server" / "app", "app")
    add_tree(entries, REPO / "server" / "db", "db")
    add_tree(entries, REPO / "server" / "config", "config")
    # 先入 baota 特有脚本（render_nginx / smoke_license），再入 server/scripts 权威版：
    # 同名文件以 server 为准，防止 baota 陈旧副本覆盖权威脚本（2026-11-07 审计 P1-3）。
    add_tree(entries, ROOT / "scripts", "scripts")
    add_tree(entries, REPO / "server" / "scripts", "scripts")
    # 例外：仅服务于本部署脚本的启动包装与端口探测归 deploy/baota 所有，
    # 必须最后覆盖（server/scripts 里的同名文件是给其他用途的旧副本）。
    for name in ("spawn_server.py", "port_probe.py"):
        path = ROOT / "scripts" / name
        if path.is_file():
            entries[f"scripts/{name}"] = path.read_bytes()
    add_tree(entries, ROOT / "wheels", "wheels")
    entries["VERSION"] = f"{version}\n".encode("utf-8")
    for name in SUPPORT_FILES:
        entries[name] = (ROOT / name).read_bytes()
    # 单官网（2026-11-14）：包内只有一份 website/，nginx 直接托管它；
    # 不再生成 static/ 副本，也不再导出活动 JSON（页面运行时只读同源 /api）。
    for path in SITE.iterdir():
        if not path.is_file() or "prototype" in path.name.lower():
            continue
        if path.suffix in {".html", ".js", ".css", ".json"}:
            entries[f"website/{path.name}"] = path.read_bytes()
    add_tree(entries, SITE / "assets", "website/assets")
    assert ".env" not in entries
    assert not any(name.rsplit("/", 1)[-1].startswith(".env") and name != ".env.example" for name in entries)
    assert not any("prototype" in name.lower() for name in entries), "原型页不得进包"
    assert not any("__pycache__" in name for name in entries)
    env_example = entries[".env.example"].decode("utf-8")
    for secret in ("ADMIN_TOKEN", "PRIVACY_SALT", "LICENSE_PRIVATE_KEY", "SMTP_PASSWORD"):
        assert f"{secret}=\n" in env_example, f".env.example 中 {secret} 必须为空"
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
    print(package_freshness_readout())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
