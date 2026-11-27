#!/usr/bin/env python3
"""Static channel/consumer contract checks with mutation-based negative tests."""

from __future__ import annotations

import argparse
import base64
import json
import re
import shutil
import sys
import tempfile
import tomllib
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
    # stderr 也要配：失败原因走 stderr，只配 stdout 时 Windows 按 cp936 落盘，
    # 父进程用 utf-8 读回来是乱码，靠消息子串断言的自测会永久失配（判据坏死）。
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parent.parent
GUI = Path("gui/src-tauri")
WEBUI = Path("webui/src")

READ_FILES: set[str] = set()


def read(root: Path, relative: str) -> str:
    path = root / relative
    if not path.is_file():
        raise FileNotFoundError(relative)
    READ_FILES.add(str(path))
    return path.read_text(encoding="utf-8", errors="replace")


def require(errors: list[str], condition: bool, message: str) -> None:
    if not condition:
        errors.append(message)


def audit(root: Path) -> list[str]:
    errors: list[str] = []
    try:
        cargo_path = root / GUI / "Cargo.toml"
        cargo = tomllib.loads(cargo_path.read_text(encoding="utf-8"))
        features = cargo.get("features", {})
        dependencies = cargo.get("dependencies", {})
        require(errors, features.get("default") == ["public"], "default feature must be public only")
        internal_features = set(features.get("internal", []))
        require(errors, not (internal_features & {"dep:ring", "dep:ureq", "public"}),
                "internal must not enable public dependencies")
        require(errors, set(features.get("public", [])) == {"dep:ring", "dep:ureq"}, "public dependency fingerprint drift")
        for name in ("ring", "ureq"):
            require(errors, dependencies.get(name, {}).get("optional") is True, f"{name} must be optional")

        licensing = read(root, str(GUI / "src/licensing.rs"))
        require(errors, 'compile_error!("features `public` and `internal` are mutually exclusive")' in licensing,
                "public+internal compile_error is missing")
        # 2026-11-16：通道指纹从 licensing.rs 的两个 cfg 常量收敛到 edition::EDITION
        # （单一真源）。旧断言因此误报“fingerprint missing”。新形态仍必须是编译期：
        # `cfg!` 选边，不读环境/不读配置、无 setter。
        edition = read(root, str(GUI / "src/edition.rs"))
        require(
            errors,
            re.search(
                r'pub const EDITION: Edition = if cfg!\(feature = "public"\) \{\s*'
                r'Edition::Public\s*\} else \{\s*Edition::Internal\s*\};',
                edition,
            )
            is not None,
            "edition fingerprint must be compile-time cfg!(feature = \"public\")",
        )
        require(
            errors,
            'pub const BUILD_CHANNEL: &str = crate::edition::EDITION.channel();' in licensing,
            "buildChannel must forward edition::EDITION.channel()",
        )
        require(
            errors,
            "std::env::var" not in edition and "env::var" not in edition,
            "edition must not read process environment (runtime switch = bypass)",
        )
        require(errors, 'format!("{header_segment}.{payload_segment}")' in licensing,
                "JWS must sign the original header.payload segments")
        require(errors, ".verify(signing_input.as_bytes(), &signature_bytes)" in licensing,
                "Ed25519 verification must consume signing_input")
        require(errors, re.search(r'#\[cfg\(feature = "public"\)\]\s*fn verify_entitlement', licensing) is not None,
                "public verifier must be compiled only for public")
        require(errors, "pub const OFFLINE_GRACE_SECONDS: i64 = 14 * 24 * 3600;" in licensing,
                "offline grace must be 14 days")
        require(errors, "system_now.max(snapshot.max_seen_unix)" in licensing,
                "effective clock must use the persisted high-water mark")
        require(errors, licensing.count("Err(LicenseError::not_applicable())") >= 5,
                "internal license commands must return NOT_APPLICABLE")
        require(errors, '"state": "internal_unrestricted"' in licensing,
                "internal status must be explicit")
        for error_code in (
            "TOKEN_KEY_UNKNOWN", "TOKEN_ALG_INVALID", "TOKEN_TYP_INVALID",
            "TOKEN_SIGNATURE_INVALID", "TOKEN_ISSUED_AT_FUTURE", "TOKEN_FEATURES_MISSING",
            "NETWORK_UNAVAILABLE", "AUTH_REVOKED",
        ):
            require(errors, f'"{error_code}"' in licensing, f"missing error code {error_code}")

        keys = json.loads(read(root, str(GUI / "entitlement-public-keys.json")))
        require(errors, isinstance(keys, list) and bool(keys), "entitlement public key set must not be empty")
        for record in keys if isinstance(keys, list) else []:
            require(errors, set(record) == {"kid", "public_key"}, "key records must contain only kid/public_key")
            try:
                decoded = base64.urlsafe_b64decode(record["public_key"] + "==")
                require(errors, len(decoded) == 32, "Ed25519 public key must decode to 32 bytes")
            except Exception:
                errors.append("public key is not valid base64url")

        lib = read(root, str(GUI / "src/lib.rs"))
        capabilities = json.loads(read(root, str(GUI / "capabilities/default.json")))
        permissions = capabilities.get("permissions", [])
        for command in ("status", "activate", "refresh", "logout", "assets-list", "asset-download"):
            rust_name = command.replace("-", "_")
            require(errors, f"licensing::license_{rust_name}" in lib, f"license_{rust_name} is not registered")
            require(errors, f"allow-license-{command}" in permissions, f"ACL for license_{rust_name} is missing")
        require(errors, '"buildChannel": licensing::BUILD_CHANNEL' in lib,
                "app version info must expose buildChannel")

        panel = read(root, str(WEBUI / "components/settings/LicensePanel.vue"))
        runtime = read(root, str(WEBUI / "components/settings/DesktopRuntimePanel.vue"))
        require(errors, "<LicensePanel />" in runtime, "LicensePanel must be embedded in Runtime settings")
        require(errors, 'data-testid="license-internal"' in panel and "isInternal" in panel,
                "internal presentation branch is missing")
        require(errors, "showActivation" in panel and "!isInternal.value" in panel,
                "activation controls must be hidden for internal")
        require(errors, "RouterLink" not in panel and "<router-view" not in panel,
                "LicensePanel must not become a route/page")
        router_root = root / WEBUI / "router"
        if router_root.is_dir():
            for route_file in router_root.rglob("*.ts"):
                require(errors, "LicensePanel" not in route_file.read_text(encoding="utf-8", errors="replace"),
                        f"LicensePanel has a forbidden route entry: {route_file.name}")

        market = read(root, str(WEBUI / "services/licenseMarket.ts"))
        market_test = read(root, str(WEBUI / "services/licenseMarket.test.ts"))
        plugins = read(root, str(WEBUI / "views/PluginsView.vue"))
        require(errors, "requireFeature(status, 'market.private.read')" in market,
                "private read must check the exact feature")
        require(errors, "requireFeature(status, 'market.private.download')" in market,
                "private download must check the exact feature")
        require(errors, "ENTITLEMENT_REQUIRED" in market and "NETWORK_UNAVAILABLE" in market,
                "authorization and network failures must remain distinguishable")
        require(errors, "visibility: 'private'" in market_test and "not.toHaveBeenCalled()" in market_test,
                "test must construct private data and prove transport is not called")
        require(errors, "readPrivateAssets" in plugins and "downloadPrivateAsset" in plugins,
                "PluginsView must consume the real private asset service")

        for script in ("scripts/package_app.cmd", "scripts/package_full.cmd"):
            packaging = read(root, script)
            require(errors, "--no-default-features --features %MARGUERITE_CHANNEL%" in packaging,
                    f"{script} must select the channel explicitly")
            require(errors, "-%MARGUERITE_CHANNEL%" in packaging,
                    f"{script} must isolate targets by channel")
    except (OSError, ValueError, KeyError, tomllib.TOMLDecodeError) as exc:
        errors.append(f"unable to audit: {exc}")
    return errors


def copy_fixture(root: Path, destination: Path) -> None:
    for relative in (
        str(GUI / "Cargo.toml"),
        str(GUI / "src/edition.rs"),
        str(GUI / "src/licensing.rs"),
        str(GUI / "src/lib.rs"),
        str(GUI / "entitlement-public-keys.json"),
        str(GUI / "capabilities/default.json"),
        str(WEBUI / "components/settings/LicensePanel.vue"),
        str(WEBUI / "components/settings/DesktopRuntimePanel.vue"),
        str(WEBUI / "services/licenseMarket.ts"),
        str(WEBUI / "services/licenseMarket.test.ts"),
        str(WEBUI / "views/PluginsView.vue"),
        "scripts/package_app.cmd",
        "scripts/package_full.cmd",
    ):
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / relative, target)


def self_test(root: Path) -> int:
    failures = 0
    with tempfile.TemporaryDirectory(prefix="marguerite-license-channel-") as raw:
        fixture = Path(raw)
        copy_fixture(root, fixture)
        licensing_path = fixture / GUI / "src/licensing.rs"
        edition_path = fixture / GUI / "src/edition.rs"
        original = licensing_path.read_text(encoding="utf-8")
        edition_original = edition_path.read_text(encoding="utf-8")
        # 通道指纹现在住在 edition.rs：负控必须打在那份真源上，
        # 否则夹具缺文件会让它因“unable to audit”而假绿。
        mutations = {
            "internal fingerprint spoof": (
                edition_path,
                edition_original.replace(
                    'if cfg!(feature = "public") {',
                    'if std::env::var("MARGUERITE_CHANNEL").is_ok() {',
                    1,
                ),
            ),
            "raw-segment verifier removal": (
                licensing_path,
                original.replace(
                    ".verify(signing_input.as_bytes(), &signature_bytes)",
                    ".verify(b\"forged\", &signature_bytes)",
                    1,
                ),
            ),
            "internal command bypass": (
                licensing_path,
                original.replace(
                    "Err(LicenseError::not_applicable())",
                    "Ok(serde_json::json!({}))",
                ),
            ),
        }
        for name, (target, mutated) in mutations.items():
            licensing_path.write_text(original, encoding="utf-8")
            edition_path.write_text(edition_original, encoding="utf-8")
            target.write_text(mutated, encoding="utf-8")
            errors = audit(fixture)
            if errors:
                print(f"[PASS] negative rejected: {name}: {errors[0]}")
            else:
                print(f"[FAIL] negative accepted: {name}")
                failures += 1
    return 1 if failures else 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=REPO_ROOT)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    root = args.root.resolve()
    errors = audit(root)
    scanned = len(READ_FILES)
    print(f"SCANNED={scanned}")
    for error in errors:
        print(f"[FAIL] {error}")
    if errors:
        return 1
    if scanned == 0:
        print("[FAIL] 扫描面为 0：审计没有读到任何契约文件", file=sys.stderr)
        return 1
    print("[PASS] license public/internal channel and private consumer fingerprints")
    if args.self_test:
        return self_test(root)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
