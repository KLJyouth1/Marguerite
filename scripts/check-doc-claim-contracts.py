#!/usr/bin/env python3
"""把现行文档里的硬宣称绑定到可执行事实，不接受“提到过”冒充“已接线”。

合同在 scripts/doc-claim-contracts.json。当前支持四类：
  * cli_route_count：文档中的 N 路由必须等于真实 CLI 注册数；路由解析复用
    check-doc-cli-drift.py，避免第二套真值源。
  * verify_wiring：脚本位于指定 check_* 函数体，且该函数确实由指定模式调度。
  * ci_wiring：脚本位于指定 CI job 的非注释执行行，注释里的名字不算。
  * npm_script_wiring：package.json 声明该 npm script，verify.sh 的指定函数
    调用它，并由指定模式调度。

每条合同都带 document + quote（或路由 pattern）。原文删掉时应同时删掉合同；
合同找不到原文会失败，防止旧合同悄悄失去观察对象。

用法：
  python scripts/check-doc-claim-contracts.py
  python scripts/check-doc-claim-contracts.py --self-check

退出码：0 全部合同成立；1 至少一条宣称失真；2 合同或测量面不可读。
"""
from __future__ import annotations

import argparse
import contextlib
import importlib.util
import io
import json
import re
import sys
import tempfile
from pathlib import Path

for stream in (sys.stdout, sys.stderr):
    stream.reconfigure(encoding="utf-8", errors="replace")

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
DEFAULT_CONTRACTS = HERE / "doc-claim-contracts.json"
CLI_DRIFT = HERE / "check-doc-cli-drift.py"
FUNCTION_HEAD = re.compile(r"(?m)^([a-z_][a-z0-9_]*)\(\)[ \t]*\{[ \t]*$")
CALL = re.compile(r"(?m)^[ \t]+(check_[a-z0-9_]+)[ \t]*$")


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def load_cli_parser():
    spec = importlib.util.spec_from_file_location("doc_cli_drift_for_claims", CLI_DRIFT)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"无法加载 {CLI_DRIFT}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def function_bodies(text: str) -> dict[str, str]:
    heads = list(FUNCTION_HEAD.finditer(text))
    return {
        match.group(1): text[match.end():heads[index + 1].start() if index + 1 < len(heads) else len(text)]
        for index, match in enumerate(heads)
    }


def mode_calls(text: str, mode: str) -> set[str]:
    pattern = re.compile(
        rf'(?ms)^if \[ "\$MODE_{re.escape(mode.upper())}" -eq 1 \]; then[ \t]*$\n(.*?)^fi[ \t]*$'
    )
    match = pattern.search(text)
    return set(CALL.findall(match.group(1))) if match else set()


def ci_job(text: str, job: str) -> str | None:
    match = re.search(rf"(?m)^  {re.escape(job)}:[ \t]*$", text)
    if not match:
        return None
    following = re.search(r"(?m)^  [A-Za-z_][A-Za-z0-9_-]*:[ \t]*$", text[match.end():])
    end = match.end() + following.start() if following else len(text)
    return text[match.end():end]


def source_line(text: str, needle: str) -> tuple[int, str]:
    for number, line in enumerate(text.splitlines(), 1):
        if needle in line:
            return number, line.strip()
    return 1, text.splitlines()[0].strip() if text.splitlines() else ""


def fail(claim: dict, location: str, reason: str, original: str = "") -> None:
    suffix = f"；原文: {original}" if original else ""
    print(f"[FAIL] {claim['id']} {location}: {reason}{suffix}")


def check_claim(root: Path, claim: dict, cli_module) -> list[str]:
    """返回已格式化的失败行；不在此打印，便于自检查看首行。"""
    document = claim["document"]
    doc_path = root / document
    if not doc_path.is_file():
        return [f"[FAIL] {claim['id']} {document}: 文档不存在"]
    text = read(doc_path)
    kind = claim["kind"]
    quote = claim.get("quote", "")
    if quote and quote not in text:
        return [f"[FAIL] {claim['id']} {document}: 合同原文已消失；删除宣称时须同步删除合同"]
    line_no, original = source_line(text, quote) if quote else (1, "")
    location = f"{document}:{line_no}"
    errors: list[str] = []

    if kind == "cli_route_count":
        argv = read(root / "core/src/cli/argv.rs")
        program = read(root / "core/src/cli/program.rs")
        declared = cli_module.parse_subcommands(argv)
        registered = cli_module.registered_routes(program)
        if not registered or declared != registered:
            return [f"[FAIL] {claim['id']} {document}: CLI 真值源自身不一致，拒绝测量文档"]
        matches = list(re.finditer(claim["pattern"], text))
        if not matches:
            return [f"[FAIL] {claim['id']} {document}: 路由计数原文已消失；删除宣称时须同步删除合同"]
        for match in matches:
            claimed = int(match.group(1))
            line = text.count("\n", 0, match.start()) + 1
            original = text.splitlines()[line - 1].strip()
            if claimed != len(registered):
                errors.append(
                    f"[FAIL] {claim['id']} {document}:{line}: 宣称 {claimed} 路由，实际 {len(registered)}；原文: {original}"
                )
        return errors

    if kind == "ci_wiring":
        workflow_path = root / ".github/workflows/ci.yml"
        if not workflow_path.is_file():
            return [f"[FAIL] {claim['id']} {location}: CI workflow 不存在"]
        block = ci_job(read(workflow_path), claim["job"])
        if block is None:
            return [f"[FAIL] {claim['id']} {location}: CI job {claim['job']} 不存在；原文: {original}"]
        executable = [
            line for line in block.splitlines()
            if line.strip() and not line.lstrip().startswith("#") and not line.lstrip().startswith("name:")
        ]
        if not any(claim["script"] in line for line in executable):
            errors.append(
                f"[FAIL] {claim['id']} {location}: CI job {claim['job']} 没有执行 {claim['script']}；原文: {original}"
            )
        return errors

    verify_path = root / "scripts/verify.sh"
    if not verify_path.is_file():
        return [f"[FAIL] {claim['id']} {location}: scripts/verify.sh 不存在"]
    verify = read(verify_path)
    bodies = function_bodies(verify)
    function = claim["function"]
    if function not in bodies:
        return [f"[FAIL] {claim['id']} {location}: verify.sh 缺少函数 {function}；原文: {original}"]
    needle = claim.get("script", claim.get("npm_script", ""))
    if needle not in bodies[function]:
        errors.append(
            f"[FAIL] {claim['id']} {location}: {function} 函数体不调用 {needle}；原文: {original}"
        )
    for mode in claim["modes"]:
        if function not in mode_calls(verify, mode):
            errors.append(
                f"[FAIL] {claim['id']} {location}: {function} 未接入 --{mode}；原文: {original}"
            )

    if kind == "npm_script_wiring":
        package_path = root / claim["package"] / "package.json"
        try:
            package = json.loads(read(package_path))
            npm_command = package["scripts"][claim["npm_script"]]
            if not isinstance(npm_command, str) or not npm_command.strip():
                raise ValueError("空命令")
        except (OSError, KeyError, TypeError, ValueError, json.JSONDecodeError) as exc:
            errors.append(
                f"[FAIL] {claim['id']} {location}: {claim['package']} 未声明 npm script {claim['npm_script']} ({exc})；原文: {original}"
            )
    elif kind != "verify_wiring":
        errors.append(f"[FAIL] {claim['id']} {location}: 未知合同类型 {kind}")
    return errors


def run_check(root: Path, contracts_path: Path) -> int:
    try:
        payload = json.loads(read(contracts_path))
        claims = payload["claims"]
        if not isinstance(claims, list) or not claims:
            raise ValueError("claims 必须是非空数组")
        ids = [claim["id"] for claim in claims]
        if len(ids) != len(set(ids)):
            raise ValueError("合同 id 重复")
        cli_module = load_cli_parser()
    except (OSError, KeyError, TypeError, ValueError, RuntimeError, json.JSONDecodeError) as exc:
        print(f"[FAIL] CONTRACTS {contracts_path}: 无法读取合同或测量器: {exc}")
        print("SCANNED=0")
        return 2

    errors: list[str] = []
    for claim in claims:
        try:
            errors.extend(check_claim(root, claim, cli_module))
        except (OSError, KeyError, TypeError, ValueError, re.error) as exc:
            errors.append(f"[FAIL] {claim.get('id', '?')} {claim.get('document', '?')}: 无法测量: {exc}")
    for line in errors:
        print(line)
    print(f"SCANNED={len(claims)}")
    if errors:
        print(f"[FAIL] DOC_CLAIMS {len(errors)} 条失真（共 {len(claims)} 条合同）")
        return 1
    print(f"[PASS] DOC_CLAIMS {len(claims)} 条文档宣称均与可执行事实一致")
    return 0


def write_json(path: Path, value) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def self_check() -> int:
    """用完整 run_check 做四组真实 exit 0 → 1 → 0 变异，不模拟退出码。"""
    with tempfile.TemporaryDirectory(prefix="marguerite-doc-claims-") as tmp:
        root = Path(tmp)
        (root / "core/src/cli").mkdir(parents=True)
        (root / "docs").mkdir()
        (root / "scripts").mkdir()
        (root / ".github/workflows").mkdir(parents=True)
        (root / "webui").mkdir()
        (root / "core/src/cli/argv.rs").write_text(
            'pub const SUBCOMMANDS: &[&str] = &["alpha", "beta"];\n', encoding="utf-8"
        )
        (root / "core/src/cli/program.rs").write_text(
            'route_table.register("alpha", alpha_handler, "");\n'
            'route_table.register("beta", beta_handler, "");\n', encoding="utf-8"
        )
        doc = root / "docs/claims.md"
        doc.write_text(
            "Subcommand（2 路由分发）。\n"
            "版本检查已接入 verify.sh。\n"
            "能力检查已接入 CI docs job。\n"
            "安全审计已接入 verify.sh。\n", encoding="utf-8"
        )
        verify = root / "scripts/verify.sh"
        verify.write_text(
            "check_version_sync() {\n  run_py_doc_check scripts/check-version-sync.py\n}\n"
            "check_dependency_audit() {\n  bash -c \"cd webui && npm run --silent security:audit\"\n}\n"
            "if [ \"$MODE_CORE\" -eq 1 ]; then\n  check_version_sync\nfi\n"
            "if [ \"$MODE_ALL\" -eq 1 ]; then\n  check_version_sync\n  check_dependency_audit\nfi\n"
            "if [ \"$MODE_WEBUI\" -eq 1 ]; then\n  check_dependency_audit\nfi\n", encoding="utf-8"
        )
        workflow = root / ".github/workflows/ci.yml"
        workflow.write_text(
            "jobs:\n  docs:\n    steps:\n      - run: python3 scripts/check-capability-claims.py\n  rust:\n    steps: []\n",
            encoding="utf-8",
        )
        package = root / "webui/package.json"
        write_json(package, {"scripts": {"security:audit": "npm audit --audit-level=moderate"}})
        contracts = root / "contracts.json"
        write_json(contracts, {"claims": [
            {"id": "ROUTE_COUNT", "kind": "cli_route_count", "document": "docs/claims.md",
             "pattern": r"(\d+)\s*路由"},
            {"id": "VERIFY_WIRING", "kind": "verify_wiring", "document": "docs/claims.md",
             "quote": "版本检查已接入", "script": "scripts/check-version-sync.py",
             "function": "check_version_sync", "modes": ["core", "all"]},
            {"id": "CI_WIRING", "kind": "ci_wiring", "document": "docs/claims.md",
             "quote": "能力检查已接入", "script": "scripts/check-capability-claims.py", "job": "docs"},
            {"id": "NPM_WIRING", "kind": "npm_script_wiring", "document": "docs/claims.md",
             "quote": "安全审计已接入", "package": "webui", "npm_script": "security:audit",
             "function": "check_dependency_audit", "modes": ["webui", "all"]},
        ]})

        def invoke() -> tuple[int, list[str]]:
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                code = run_check(root, contracts)
            return code, output.getvalue().splitlines()

        green_code, green_lines = invoke()
        if green_code != 0:
            print("[FAIL] SELF_CHECK 初始合规样例未通过")
            for line in green_lines:
                print(line)
            return 1
        print(f"[SELF-CHECK] PASS 初始合规样例: exit={green_code}; {green_lines[-1]}")

        def restore_all() -> None:
            doc.write_text(
                "Subcommand（2 路由分发）。\n版本检查已接入 verify.sh。\n"
                "能力检查已接入 CI docs job。\n安全审计已接入 verify.sh。\n", encoding="utf-8"
            )
            verify.write_text(
                "check_version_sync() {\n  run_py_doc_check scripts/check-version-sync.py\n}\n"
                "check_dependency_audit() {\n  bash -c \"cd webui && npm run --silent security:audit\"\n}\n"
                "if [ \"$MODE_CORE\" -eq 1 ]; then\n  check_version_sync\nfi\n"
                "if [ \"$MODE_ALL\" -eq 1 ]; then\n  check_version_sync\n  check_dependency_audit\nfi\n"
                "if [ \"$MODE_WEBUI\" -eq 1 ]; then\n  check_dependency_audit\nfi\n", encoding="utf-8"
            )
            workflow.write_text(
                "jobs:\n  docs:\n    steps:\n      - run: python3 scripts/check-capability-claims.py\n  rust:\n    steps: []\n",
                encoding="utf-8",
            )
            write_json(package, {"scripts": {"security:audit": "npm audit --audit-level=moderate"}})

        def mutate_route() -> None:
            doc.write_text(doc.read_text(encoding="utf-8").replace("2 路由", "3 路由"), encoding="utf-8")

        def mutate_verify() -> None:
            text = verify.read_text(encoding="utf-8")
            core = 'if [ "$MODE_CORE" -eq 1 ]; then\n  check_version_sync\nfi'
            verify.write_text(text.replace(core, 'if [ "$MODE_CORE" -eq 1 ]; then\n  : \nfi'), encoding="utf-8")

        def mutate_ci() -> None:
            text = workflow.read_text(encoding="utf-8")
            workflow.write_text(text.replace("      - run: python3 scripts/check-capability-claims.py",
                                             "      # - run: python3 scripts/check-capability-claims.py"), encoding="utf-8")

        def mutate_npm() -> None:
            write_json(package, {"scripts": {}})

        cases = [
            ("route-count", mutate_route, "ROUTE_COUNT"),
            ("verify-mode-removal", mutate_verify, "VERIFY_WIRING"),
            ("ci-comment-is-not-wiring", mutate_ci, "CI_WIRING"),
            ("npm-script-removal", mutate_npm, "NPM_WIRING"),
        ]
        failures = 0
        for name, mutate, rule_id in cases:
            mutate()
            red_code, red_lines = invoke()
            first_failure = next((line for line in red_lines if line.startswith("[FAIL]")), "缺少 FAIL 首行")
            red_ok = red_code == 1 and rule_id in first_failure and "原文:" in first_failure
            print(f"[SELF-CHECK] {'PASS' if red_ok else 'FAIL'} {name} 注入反例: exit={red_code}; {first_failure}")
            restore_all()
            restored_code, restored_lines = invoke()
            restored_ok = restored_code == 0
            print(f"[SELF-CHECK] {'PASS' if restored_ok else 'FAIL'} {name} 删除反例: exit={restored_code}; {restored_lines[-1]}")
            failures += 0 if red_ok and restored_ok else 1
        print(f"[{'PASS' if failures == 0 else 'FAIL'}] DOC_CLAIMS 自检 {4 - failures}/4 组反例均完成 exit 1 → 0")
        return 1 if failures else 0


def main() -> int:
    parser = argparse.ArgumentParser(description="现行文档硬宣称 ↔ 可执行事实")
    parser.add_argument("--self-check", action="store_true", help="运行四组真实红/绿变异")
    parser.add_argument("--root", type=Path, default=ROOT, help=argparse.SUPPRESS)
    parser.add_argument("--contracts", type=Path, default=DEFAULT_CONTRACTS, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.self_check:
        return self_check()
    return run_check(args.root.resolve(), args.contracts.resolve())


if __name__ == "__main__":
    raise SystemExit(main())
