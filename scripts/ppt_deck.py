#!/usr/bin/env python3
"""Build a .pptx from a JSON outline, then check it. Fails loudly when the gate fails."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "pyengine/src/opensquilla/skills/bundled/office-automation/scripts"
sys.path.insert(0, str(SCRIPTS))

from errors import OfficeError  # noqa: E402
from ppt_quality.outline_deck import PAGE_TYPES, THEMES  # noqa: E402
from ppt_quality.outline_provider import build_deck_from_outline, check_deck  # noqa: E402


def _print(payload: dict) -> None:
    sys.stdout.write(json.dumps(payload, ensure_ascii=False, indent=2, default=str) + "\n")


def _build(args: argparse.Namespace) -> int:
    outline_path = Path(args.outline).expanduser().resolve()
    result = build_deck_from_outline(
        None,
        args.out,
        outline_path=str(outline_path),
        allow_overwrite=args.force,
        render=not args.no_render,
        check=not args.no_check,
        strict=not args.lenient,
    )
    _print(result)
    summary = result.get("summary")
    if summary is not None:
        return 0 if summary["passed"] else 2
    return 0


def _check(args: argparse.Namespace) -> int:
    reports = []
    failed = 0
    for index, item in enumerate(args.pptx):
        out_dir = None
        if args.out_dir:
            out_dir = Path(args.out_dir) if len(args.pptx) == 1 else Path(args.out_dir) / f"deck-{index + 1:02d}"
        result = check_deck(item, output_dir=out_dir, render=not args.no_render)
        reports.append(result)
        failed += 0 if result["summary"]["passed"] else 1
    _print(reports[0] if len(reports) == 1 else {"reports": reports, "failed": failed})
    return 0 if failed == 0 else 2


def _schema(_args: argparse.Namespace) -> int:
    _print(
        {
            "themes": sorted(THEMES),
            "page_types": PAGE_TYPES,
            "outline": {
                "title": "required, <=120 chars",
                "theme": sorted(THEMES),
                "subtitle": "optional",
                "meta": "optional",
                "footer": "optional, defaults to title",
                "slides": "3..24 pages; first=cover, last=closing|quote",
            },
        }
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    build = sub.add_parser("build", help="outline JSON -> pptx -> check")
    build.add_argument("--outline", required=True)
    build.add_argument("--out", required=True)
    build.add_argument("--force", action="store_true", help="overwrite existing output")
    build.add_argument("--no-render", action="store_true", help="static checks only")
    build.add_argument("--no-check", action="store_true", help="skip the deck gate entirely")
    build.add_argument("--lenient", action="store_true", help="return success even if the gate fails")
    build.set_defaults(handler=_build)

    check = sub.add_parser("check", help="check one or more .pptx files")
    check.add_argument("--pptx", nargs="+", required=True)
    check.add_argument("--out-dir", default=None)
    check.add_argument("--no-render", action="store_true")
    check.set_defaults(handler=_check)

    schema = sub.add_parser("schema", help="print supported themes and page types")
    schema.set_defaults(handler=_schema)

    args = parser.parse_args(argv)
    try:
        return args.handler(args)
    except OfficeError as exc:
        _print({"ok": False, "code": getattr(exc, "code", "ERROR"), "error": str(exc), "details": getattr(exc, "details", None)})
        return 2 if getattr(exc, "code", "") == "DECK_CHECK_FAILED" else 1


if __name__ == "__main__":
    raise SystemExit(main())
