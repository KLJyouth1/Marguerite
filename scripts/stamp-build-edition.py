#!/usr/bin/env python3
"""Write this channel's edition into the staged pyengine tree, then read it back.

`opensquilla/_build_edition.py` is a plain module constant on purpose, and
`pyengine/src/opensquilla/edition.py` imports it at runtime, so the edition of a
build is whatever bytes ship. Step 4 of `scripts/package_full.cmd` robocopies
`pyengine/src` into `gui/src-tauri/resources/pyengine/src` -- overwriting whatever
was there with the repository's `EDITION = "public"` -- so this rewrite has to run
**after that copy and before the bundler reads the tree**.

The write is not the evidence. The staged bytes are re-read through
`scripts/check-build-edition.py` (the same gate Step 6b runs against the built
resource tree), so a write that "returned" cannot be mistaken for a stamped
artifact. There is deliberately no flag to skip either half.

Exit codes follow the repository convention: 0 stamped and verified, 1 the file
on disk does not carry this channel's edition, 2 cannot verify (marker missing in
both trees, unreadable, or not exactly one `EDITION` assignment).
"""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import subprocess
import sys

REPO = Path(__file__).resolve().parent.parent
DEFAULT_RESOURCES = REPO / "gui" / "src-tauri" / "resources"
PKG = Path("pyengine") / "src" / "opensquilla"
MARKER = "_build_edition.py"
SOURCE_MARKER = REPO / "pyengine" / "src" / "opensquilla" / MARKER
GATE = Path(__file__).resolve().parent / "check-build-edition.py"
ASSIGN = re.compile(r'(?m)^EDITION\s*=\s*"([^"]*)"\s*$')
CHANNELS = ("public", "internal")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--channel", required=True, choices=CHANNELS)
    # Default is the staging tree; Step 6b passes the built tree explicitly when
    # it only needs to *read* it (through check-build-edition.py, not this script).
    parser.add_argument("--resources", default=str(DEFAULT_RESOURCES))
    parser.add_argument("--source", default=str(SOURCE_MARKER))
    args = parser.parse_args()

    marker = Path(args.resources).joinpath(PKG, MARKER)

    # The staged native tree may predate this module (a `.pyd` tree compiled before
    # it existed has no plaintext marker at all). Stage it from the source so the
    # channel still lands in the payload, and say so -- silence here would look
    # like a rewrite that never happened.
    if not marker.is_file():
        source = Path(args.source)
        if not source.is_file():
            print(
                f"[FAIL] 构建期标识在暂存树与 pyengine 源中都不存在：{marker} / {source}",
                file=sys.stderr,
            )
            return 2
        marker.parent.mkdir(parents=True, exist_ok=True)
        marker.write_bytes(source.read_bytes())
        print(f"[stamp] 暂存树缺该模块，已从源补齐：{source} -> {marker}")

    try:
        text = marker.read_bytes().decode("utf-8")
    except (OSError, UnicodeDecodeError) as error:
        print(f"[FAIL] 无法读取构建期标识 {marker}：{error}", file=sys.stderr)
        return 2

    values = ASSIGN.findall(text)
    if len(values) != 1:
        print(
            f"[FAIL] {marker} 中 EDITION 赋值应恰好 1 处，实际 {len(values)} 处；"
            "改写哪一处都无法证明产物属于哪个 channel",
            file=sys.stderr,
        )
        return 2

    if values[0] == args.channel:
        # `public` reaches this branch on a fresh copy (the source default). Keep it
        # explicit: "already correct" is a different fact from "rewritten".
        print(f"[stamp] EDITION 已是 {args.channel}，无需改写：{marker}")
    else:
        rewritten = ASSIGN.sub(f'EDITION = "{args.channel}"', text, count=1)
        marker.write_bytes(rewritten.encode("utf-8"))
        print(f"[stamp] EDITION {values[0]} -> {args.channel}：{marker}")

    # Read the bytes back off disk through the gate, never from what we just wrote.
    return subprocess.call([sys.executable, str(GATE), "--channel", args.channel, "--path", str(marker)])


if __name__ == "__main__":
    raise SystemExit(main())
