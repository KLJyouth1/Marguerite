"""命令行入口：`python -m opensquilla.artifact_acceptance <path>`。

退出码是门禁的契约：
- 0 = 全部通过（且没有任何未覆盖项被当成通过）
- 1 = 有阻断性 findings（含回炉 3 轮仍未修好的）
- 2 = 用法/环境错误（文件不存在、类型不支持）
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from .checkers import SUFFIX_TO_KIND, detect_kind
from .rework import MAX_ROUNDS, run_acceptance

EXIT_PASS = 0
EXIT_FAIL = 1
EXIT_ERROR = 2


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="opensquilla.artifact_acceptance",
        description="产物验收与回炉：HTML / PPTX / Markdown 的可执行检查",
    )
    parser.add_argument("path", help="待验收产物路径")
    parser.add_argument(
        "--kind",
        choices=sorted(set(SUFFIX_TO_KIND.values())),
        default=None,
        help="覆盖自动识别的类型",
    )
    parser.add_argument("--json", dest="json_path", default=None, help="把完整报告写到该 JSON 文件")
    parser.add_argument(
        "--rounds", type=int, default=MAX_ROUNDS, help=f"最多回炉轮次（默认 {MAX_ROUNDS}）"
    )
    parser.add_argument(
        "--rework",
        default=None,
        help="返工命令模板，支持 {path} {report} {round} 占位符；不传则只检查一次",
    )
    parser.add_argument("--evidence-dir", default=None, help="截图等证据落盘目录")
    parser.add_argument(
        "--allow-network", action="store_true", help="允许 HTML 加载外部资源（默认离线）"
    )
    parser.add_argument("--single-review", action="store_true", help="关闭对抗式双评审（不推荐）")
    parser.add_argument("--quiet", action="store_true", help="只输出结论行")
    return parser


def _make_rework(template: str):
    def _rework(path: Path, report, round_no: int) -> str:
        with tempfile.TemporaryDirectory(prefix="artifact-rework-") as tmp:
            report_path = Path(tmp) / "report.json"
            report_path.write_text(
                json.dumps(report.to_dict(), ensure_ascii=False, indent=2),
                encoding="utf-8",
            )
            command = template.format(path=str(path), report=str(report_path), round=round_no)
            completed = subprocess.run(command, shell=True, capture_output=True, text=True)
            tail = (completed.stdout or completed.stderr or "").strip().splitlines()
            detail = tail[-1] if tail else ""
            return f"执行返工命令（exit={completed.returncode}）{detail}".strip()

    return _rework


def main(argv: list[str] | None = None) -> int:
    args = _build_parser().parse_args(argv)
    target = Path(args.path)
    if not target.is_file():
        print(f"[ERROR] 产物不存在：{target}")
        return EXIT_ERROR
    try:
        kind = args.kind or detect_kind(target)
    except ValueError as exc:
        print(f"[ERROR] {exc}")
        return EXIT_ERROR

    try:
        report = run_acceptance(
            target,
            kind=kind,
            rework=_make_rework(args.rework) if args.rework else None,
            max_rounds=args.rounds,
            evidence_dir=args.evidence_dir,
            allow_network=args.allow_network,
            review=not args.single_review,
        )
    except Exception as exc:  # noqa: BLE001 - CLI 必须给出非 0 退出码而不是栈
        print(f"[ERROR] 验收执行失败：{exc}")
        return EXIT_ERROR

    payload = report.to_dict()
    if args.json_path:
        json_path = Path(args.json_path)
        json_path.parent.mkdir(parents=True, exist_ok=True)
        json_path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")

    status = "PASS" if report.passed else "FAIL"
    print(f"[{status}] {report.kind} {target}")
    print(f"  {report.summary_line()}")
    if report.rounds:
        print(f"  {report.round_line()}")
    if report.refuted and not args.quiet:
        print(f"  对抗式双评审驳回 {len(report.refuted)} 条误报（反证据已留档）")

    if not report.passed and not args.quiet:
        for finding in report.findings:
            evidence = ", ".join(f"{k}={v}" for k, v in list(finding.evidence.items())[:3])
            tag = "" if finding.is_blocking() else "（启发式，不阻断）"
            print(
                f"  - [{finding.severity}]{tag} {finding.code} @ {finding.location}: "
                f"{finding.message}"
            )
            if evidence:
                print(f"      证据：{evidence}")
            if finding.remedy:
                print(f"      返工建议：{finding.remedy}")

    # 通过 ≠ 没有问题：启发式告警必须原样露出来，否则「PASS 但有 3 个问题」会被读成矛盾。
    advisory = report.advisory_findings()
    if report.passed and advisory and not args.quiet:
        print(f"  启发式告警 {len(advisory)} 条（只告警，不阻断）：")
        for finding in advisory:
            print(f"    · {finding.code} @ {finding.location}: {finding.message}")
            if finding.remedy:
                print(f"      建议：{finding.remedy}")

    uncovered = {item.check_id for item in report.not_checked}
    if uncovered and not args.quiet:
        print(f"  未覆盖检查项（不计入通过）：{', '.join(sorted(uncovered))}")

    return EXIT_PASS if report.passed else EXIT_FAIL


if __name__ == "__main__":  # pragma: no cover
    sys.exit(main())
