#!/usr/bin/env python3
"""Gate the pyengine build-edition marker in the staged resource tree.

`opensquilla/_build_edition.py` is a plain module constant on purpose: the
edition has to be fixed by the bytes that ship, not by an environment variable a
launched sidecar could flip. Packaging rewrites `EDITION` per channel, so
something has to read the staged bytes back afterwards -- this is that gate.

The rewrite itself happens in `scripts/stamp-build-edition.py`, called by
`scripts/package_full.cmd` Step 5e -- after `pyengine/src` is robocopied into
`gui/src-tauri/resources` and before `cargo tauri build` reads it. Step 5e runs
this gate as its read-back, and Step 6b runs it again against
`<target>/release/resources`, the tree the installer actually carries: `build.rs`
re-stages pyengine in plaintext mode and can silently restore the source value.

Exit codes follow the repository convention: 0 match, 1 wrong edition, 2 cannot
verify (missing, unreadable, or not exactly one `EDITION` assignment).
"""

from __future__ import annotations

import argparse
import hashlib
from pathlib import Path
import re
import sys

REPO = Path(__file__).resolve().parent.parent
DEFAULT_MARKER = (
    REPO / "gui" / "src-tauri" / "resources" / "pyengine" / "src" / "opensquilla" / "_build_edition.py"
)
ASSIGN = re.compile(r'(?m)^EDITION\s*=\s*"([^"]*)"\s*$')
CHANNELS = ("public", "internal")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--channel", required=True, choices=CHANNELS)
    parser.add_argument("--path", default=str(DEFAULT_MARKER))
    args = parser.parse_args()

    path = Path(args.path)
    try:
        body = path.read_bytes()
        text = body.decode("utf-8")
    except (OSError, UnicodeDecodeError) as error:
        print(f"[FAIL] 无法读取构建期标识 {path}：{error}", file=sys.stderr)
        return 2

    found = ASSIGN.findall(text)
    if len(found) != 1:
        print(
            f"[FAIL] {path} 中 EDITION 赋值应恰好 1 处，实际 {len(found)} 处；"
            "多写或少写都无法证明产物属于哪个 channel",
            file=sys.stderr,
        )
        return 2

    value = found[0]
    digest = hashlib.sha256(body).hexdigest()
    if value != args.channel:
        print(
            f"[FAIL] {path}：EDITION=\"{value}\"，本 channel 要求 \"{args.channel}\"",
            file=sys.stderr,
        )
        return 1

    print(f"build_edition={value} channel={args.channel} match=true sha256={digest} path={path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
