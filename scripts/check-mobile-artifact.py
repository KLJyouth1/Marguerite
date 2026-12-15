#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""check-mobile-artifact.py — 手机端 release APK 产物核验（体积 / 签名 / SHA256 回读）。

为什么存在
----------
`mobile/android` 有令牌门禁（check-mobile-tokens.py），但**产物本身此前没有任何机械核验**：
release APK 被打出来之后，体积是否被截断、是否真的签了名、摘要能不能回读，都只存在于
`mobile/android/ACCEPTANCE.md` 的手工记录里。手工记录不会随产物变化 —— 换一次构建就过期。

判据（三条，全部机械可判，不设豁免）
------------------------------------
1. 体积：`> 50 MB` 且 `< 80 MB`（本脚本 1 MB = 1024×1024 B）。
   越界一律判红 —— 过小说明包被截断或打的是 acceptance 变体，过大说明资源被打进了重复份。
   **本文件不写「当前产物实测 N MiB」这类会过期的数字**：产物每重打一次它就过期一次
   （2026-12-14 核验时此处仍写着 12-13 的 61.90 MiB，而当次门禁实跑是 62.04 MiB）。
   当前产物的体积 / 签名者摘要 / APK SHA256 一律以 `python scripts/check-mobile-artifact.py`
   **当次输出**为唯一真源（该脚本 exit 0 即三条判据全绿）；文档与本 docstring 都不得复制这些数字。
2. 签名：`apksigner verify --print-certs` 必须 exit 0，且能读出签名者证书 SHA-256 摘要
   （64 位十六进制）。只「exit 0」而读不到摘要不算签名身份可回读。
3. SHA256 可回读：对产物做两次独立完整读取，两次摘要必须逐字一致且是合法 64 位小写十六进制。
   单次读取只能证明「此刻算得出」，回读一致才证明产物在核验期间没有在被改写。

退出码（verify.sh 按此分账，不得混用）
--------------------------------------
0  三条判据全绿
1  判红（体积越界 / 签名失败 / 摘要回读不一致）—— 有产物但不合格，必须是 FAIL
2  **无产物**：release APK 不存在（`mobile/android/build/` 被 gitignore，全新 clone 没有 APK）
   —— 未验证，不计入通过
3  **仪器不可用**：找不到 apksigner 或 JDK 17+（PATH 上的 java 是 Oracle 1.8，跑不动 build-tools 36）
   —— 未验证，不计入通过
2/3 都由 verify.sh 记成 `[SKIP]`（本仓铁律：`[SKIP]` 永远不算通过）。

用法
----
  python scripts/check-mobile-artifact.py                 # 核验仓库 release 产物
  python scripts/check-mobile-artifact.py --apk <路径>    # 核验指定 APK（取证用）
  python scripts/check-mobile-artifact.py --self-test     # 夹具自证：合格绿 / 越界红 / 签名失败红
"""
from __future__ import annotations

import argparse
import glob
import hashlib
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
ANDROID_DIR = ROOT / "mobile" / "android"
APK_REL = Path("mobile/android/build/outputs/apk/release/MargueritePhone-release.apk")

MIB = 1024 * 1024
MIN_BYTES = 50 * MIB
MAX_BYTES = 80 * MIB

EXIT_OK = 0
EXIT_RED = 1
EXIT_NO_ARTIFACT = 2
EXIT_NO_INSTRUMENT = 3

SIGNER_SHA256_RE = re.compile(r"Signer #\d+ certificate SHA-256 digest:\s*([0-9A-Fa-f]{64})")
SHA256_RE = re.compile(r"[0-9a-f]{64}")
JAVA_VERSION_RE = re.compile(r'version "(\d+)(?:\.(\d+))?')
MIN_JAVA_MAJOR = 17


def _reconfigure() -> None:
    """Windows 控制台是 cp936：不重配置，中文重定向到文件会按 GBK 落盘变乱码。"""
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


# --------------------------------------------------------------------------- 仪器探测

def java_major(java_bin: Path) -> int | None:
    try:
        proc = subprocess.run(
            [str(java_bin), "-version"],
            capture_output=True,
            text=True,
            errors="replace",
            timeout=120,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    text = (proc.stdout or "") + (proc.stderr or "")
    match = JAVA_VERSION_RE.search(text)
    if match is None:
        return None
    return int(match.group(1))


def jdk_candidates() -> list[Path]:
    found: list[Path] = []
    for env in ("MARGUERITE_JDK17", "JAVA_HOME"):
        value = os.environ.get(env)
        if value:
            found.append(Path(value))
    for pattern in (
        "C:/Program Files/Eclipse Adoptium/jdk-*",
        "C:/Program Files/Android/Android Studio/jbr",
        "/usr/lib/jvm/temurin-17*",
    ):
        found.extend(sorted(Path(item) for item in glob.glob(pattern)))
    return found


def resolve_java_home() -> Path | None:
    """只认 17+：PATH 上的 java 是 Oracle 1.8，Gradle 8.9 与 build-tools 36 的 apksigner 都用不了。"""
    for candidate in jdk_candidates():
        for exe in ("java.exe", "java"):
            java_bin = candidate / "bin" / exe
            if java_bin.is_file() and (java_major(java_bin) or 0) >= MIN_JAVA_MAJOR:
                return candidate
    return None


def resolve_sdk() -> Path | None:
    props = ANDROID_DIR / "local.properties"
    if props.is_file():
        for line in props.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.startswith("sdk.dir="):
                raw = line.split("=", 1)[1].strip()
                value = raw.replace("\\\\", "\\").replace("\\:", ":")
                if value and Path(value).is_dir():
                    return Path(value)
    for env in ("ANDROID_SDK_ROOT", "ANDROID_HOME"):
        value = os.environ.get(env)
        if value and Path(value).is_dir():
            return Path(value)
    return None


def _version_key(name: str) -> tuple[int, ...]:
    parts = re.findall(r"\d+", name)
    return tuple(int(part) for part in parts) or (0,)


def resolve_apksigner(sdk: Path | None) -> tuple[Path | None, str]:
    """返回 (可执行入口, 形态)；形态为 jar / bat / bin。"""
    override = os.environ.get("MARGUERITE_APKSIGNER")
    if override and Path(override).is_file():
        path = Path(override)
        return path, ("jar" if path.suffix.lower() == ".jar" else "bin")
    if sdk is None:
        return None, ""
    build_tools = sdk / "build-tools"
    if not build_tools.is_dir():
        return None, ""
    best: tuple[tuple[int, ...], Path, str] | None = None
    for entry in sorted(build_tools.iterdir(), key=lambda p: _version_key(p.name)):
        if not entry.is_dir():
            continue
        jar = entry / "lib" / "apksigner.jar"
        if jar.is_file():
            candidate = (_version_key(entry.name), jar, "jar")
        else:
            launcher = entry / ("apksigner.bat" if os.name == "nt" else "apksigner")
            if not launcher.is_file():
                continue
            candidate = (_version_key(entry.name), launcher, "bin")
        if best is None or candidate[0] >= best[0]:
            best = candidate
    if best is None:
        return None, ""
    return best[1], best[2]


def make_verifier(apksigner: Path, kind: str, java_home: Path):
    """返回 verify(apk) -> (exit_code, 合并输出)。"""
    env = dict(os.environ)
    env["JAVA_HOME"] = str(java_home)
    env["PATH"] = str(java_home / "bin") + os.pathsep + env.get("PATH", "")
    java_bin = java_home / "bin" / ("java.exe" if os.name == "nt" else "java")
    if kind == "jar":
        prefix = [str(java_bin), "-Xmx1024M", "-Xss1m", "-jar", str(apksigner)]
    elif os.name == "nt":
        # `cmd /c call "<bat>"` —— 用 call 形式，首个 token 不是引号，cmd 不会做「剥首尾引号」改写。
        prefix = ["cmd", "/c", "call", str(apksigner)]
    else:
        prefix = [str(apksigner)]

    def verify(apk: Path) -> tuple[int, str]:
        try:
            proc = subprocess.run(
                prefix + ["verify", "--print-certs", str(apk)],
                capture_output=True,
                text=True,
                errors="replace",
                env=env,
                timeout=600,
            )
        except (OSError, subprocess.SubprocessError) as exc:
            return 127, f"无法执行 apksigner：{exc}"
        return proc.returncode, (proc.stdout or "") + (proc.stderr or "")

    return verify


# --------------------------------------------------------------------------- 判据

def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def evaluate(apk: Path, *, verify_signature, digest_fn=sha256_of) -> tuple[list[str], dict]:
    """三条判据 → (问题列表, 取证事实)。空列表 = 绿。"""
    problems: list[str] = []
    facts: dict[str, object] = {}

    try:
        size = apk.stat().st_size
    except OSError as exc:
        return [f"读不到产物大小：{exc}"], facts
    facts["size"] = size
    if size <= MIN_BYTES:
        problems.append(
            f"体积 {size} B（{size / MIB:.2f} MiB）不大于下界 {MIN_BYTES // MIB} MiB —— "
            "产物被截断，或打出来的不是 release 包"
        )
    if size >= MAX_BYTES:
        problems.append(
            f"体积 {size} B（{size / MIB:.2f} MiB）不小于上界 {MAX_BYTES // MIB} MiB —— "
            "资源被重复打进包里"
        )

    rc, output = verify_signature(apk)
    facts["verify_rc"] = rc
    facts["verify_output"] = output.strip()
    if rc != 0:
        problems.append(f"apksigner verify 失败（exit {rc}）—— 签名不可验")
    else:
        digests = SIGNER_SHA256_RE.findall(output)
        if not digests:
            problems.append("apksigner verify 通过但读不到签名者证书 SHA-256 摘要 —— 签名身份无法回读")
        else:
            facts["signer_sha256"] = digests[0].lower()

    first = digest_fn(apk)
    second = digest_fn(apk)
    facts["sha256"] = first
    if not SHA256_RE.fullmatch(first):
        problems.append(f"产物 SHA256 不是合法的 64 位小写十六进制：{first!r}")
    if first != second:
        problems.append(f"产物 SHA256 回读不一致：首次 {first} / 再次 {second} —— 核验期间产物在被改写")
    return problems, facts


# --------------------------------------------------------------------------- 自检

def _make_sparse(path: Path, size: int) -> None:
    with path.open("wb") as handle:
        handle.truncate(size)


def self_test() -> int:
    """夹具自证：合格产物绿；体积越界、签名失败、摘要读不到、验签非 0 退出但摘要可读、
    回读不一致五种都必须红 —— 其中「非 0 退出但摘要可读」必须与前两条负例不同源（见下方判据独立性自证）。"""
    good_output = "Signer #1 certificate SHA-256 digest: " + "ab" * 32
    stable = "a" * 64
    calls = {"n": 0}

    def flaky(_apk: Path) -> str:
        calls["n"] += 1
        return stable if calls["n"] % 2 == 1 else "b" * 64

    cases: list[tuple[str, bool, list[str]]] = []
    with tempfile.TemporaryDirectory(prefix="mobile-artifact-selftest-") as tmp:
        tmpdir = Path(tmp)
        good = tmpdir / "good.apk"
        small = tmpdir / "small.apk"
        big = tmpdir / "big.apk"
        _make_sparse(good, 60 * MIB)
        _make_sparse(small, 10 * MIB)
        _make_sparse(big, 90 * MIB)

        ok_verify = lambda _apk: (0, good_output)  # noqa: E731 - 夹具只需要一个稳定读数
        bad_verify = lambda _apk: (1, "DOES NOT VERIFY")  # noqa: E731
        mute_verify = lambda _apk: (0, "Verified using v2 scheme")  # noqa: E731
        # 与上面两条负例**不同源**：验签进程非 0 退出，但签名者摘要照样打全。
        # 摘掉 `rc != 0` 判红（验签恒通过）后，`bad_verify` 会改由「读不到摘要」判红而逃过自测，
        # 这一条却会直接变绿 —— 所以任何让验签恒通过的改坏都必然在这里被判红。
        loud_fail_verify = lambda _apk: (1, good_output)  # noqa: E731
        stable_digest = lambda _apk: stable  # noqa: E731

        def record(name: str, expect_green: bool, problems: list[str]) -> None:
            cases.append((name, (not problems) == expect_green, problems))

        record("合格产物（60 MiB + 签名可验 + 回读一致）→ 应绿", True,
               evaluate(good, verify_signature=ok_verify, digest_fn=stable_digest)[0])
        record("体积低于下界（10 MiB）→ 应红", False,
               evaluate(small, verify_signature=ok_verify, digest_fn=stable_digest)[0])
        record("体积高于上界（90 MiB）→ 应红", False,
               evaluate(big, verify_signature=ok_verify, digest_fn=stable_digest)[0])
        record("签名失败（apksigner exit 1）→ 应红", False,
               evaluate(good, verify_signature=bad_verify, digest_fn=stable_digest)[0])
        record("签名通过但读不到签名者摘要 → 应红", False,
               evaluate(good, verify_signature=mute_verify, digest_fn=stable_digest)[0])
        record("验签进程非 0 退出但签名者摘要可读（唯一失败模式 = rc）→ 应红", False,
               evaluate(good, verify_signature=loud_fail_verify, digest_fn=stable_digest)[0])
        record("SHA256 回读不一致 → 应红", False,
               evaluate(good, verify_signature=ok_verify, digest_fn=flaky)[0])

        # 判据独立性自证：上面那条新负例必须**只**由 rc 判红，不得同时落到「读不到签名者摘要」上。
        # 它一旦与既有两条负例同源（摘要也读不到），「把 rc != 0 判红摘掉」这类改坏就会重新逃过自测。
        rc_only = evaluate(good, verify_signature=loud_fail_verify, digest_fn=stable_digest)[0]
        rc_only_ok = (
            len(rc_only) == 1
            and "apksigner verify 失败" in rc_only[0]
            and not any("读不到签名者证书 SHA-256 摘要" in problem for problem in rc_only)
        )
        cases.append((
            "非 0 退出负例只由 rc 判红（与摘要判据不同源）",
            rc_only_ok,
            [] if rc_only_ok else [f"该负例的失败模式不唯一：{rc_only}"],
        ))

        # 仪器自证：真实读取器必须与 hashlib 的独立计算逐字一致。
        payload = b"marguerite-mobile-artifact-selftest"
        sample = tmpdir / "sample.bin"
        sample.write_bytes(payload)
        reader_ok = sha256_of(sample) == hashlib.sha256(payload).hexdigest()
        cases.append((
            "真实 sha256_of 与 hashlib 独立计算一致（仪器自证）",
            reader_ok,
            [] if reader_ok else ["sha256_of 与 hashlib 不一致 —— 读取器已坏"],
        ))

    bad = 0
    for name, ok, problems in cases:
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
        for problem in problems:
            print(f"        └ {problem}")
        if not ok:
            bad += 1
    print(
        f"SELFTEST {'PASS' if bad == 0 else 'FAIL'} cases={len(cases)} mismatched={bad}"
    )
    return 0 if bad == 0 else 1


# --------------------------------------------------------------------------- 主流程

def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="手机端 release APK 产物核验")
    parser.add_argument("--apk", default=None, help="核验指定 APK（默认仓库 release 产物路径）")
    parser.add_argument("--self-test", action="store_true", help="夹具自证判据会咬人")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    apk = Path(args.apk).resolve() if args.apk else ROOT / APK_REL
    if not apk.is_file():
        print(
            f"[SKIP] 无 release 产物：{apk}（mobile/android/build/ 被 gitignore，全新 clone 没有 APK）"
            " —— 未验证，不计入通过"
        )
        return EXIT_NO_ARTIFACT

    sdk = resolve_sdk()
    apksigner, kind = resolve_apksigner(sdk)
    java_home = resolve_java_home()
    if apksigner is None or java_home is None:
        missing = []
        if apksigner is None:
            missing.append(f"apksigner（sdk={sdk if sdk else '未定位'}）")
        if java_home is None:
            missing.append(f"JDK {MIN_JAVA_MAJOR}+（PATH 上的 java 是 Oracle 1.8，不可用）")
        print(f"[SKIP] 仪器不可用：{'、'.join(missing)} —— 未验证，不计入通过")
        return EXIT_NO_INSTRUMENT

    problems, facts = evaluate(apk, verify_signature=make_verifier(apksigner, kind, java_home))
    print(f"SCANNED=1 apk={apk}")
    print(f"  size={facts.get('size')} B（{facts.get('size', 0) / MIB:.2f} MiB），"
          f"bounds=({MIN_BYTES // MIB} MiB, {MAX_BYTES // MIB} MiB) 开区间")
    print(f"  apksigner={apksigner}（{kind}） java_home={java_home} verify_rc={facts.get('verify_rc')}")
    if facts.get("signer_sha256"):
        print(f"  signer_sha256={facts['signer_sha256']}")
    print(f"  apk_sha256={facts.get('sha256')}")

    if problems:
        print(f"[FAIL] 产物核验判红 problems={len(problems)}")
        for problem in problems:
            print(f"  ! {problem}")
        tail = str(facts.get("verify_output", "")).splitlines()[-5:]
        for line in tail:
            print(f"  | {line}")
        return EXIT_RED

    print("[PASS] release APK 体积在界内、签名可验、SHA256 可回读")
    return EXIT_OK


if __name__ == "__main__":
    _reconfigure()
    sys.exit(main())
