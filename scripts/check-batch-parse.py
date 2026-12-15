"""Dry-run parse validator for Chinese Windows batch scripts.

cmd.exe slices a batch file into byte windows; with chcp 65001 over UTF-8-without-BOM
those windows land mid-character on multi-byte Chinese and a line gets split into a
phantom command. The split can cut a real command in half, so this is not cosmetic.

Detection cannot be a read of the bytes: it needs cmd's own parser. So every command
token is neutered to `echo` and the copy is handed to `cmd /c`. A parse-healthy file
produces empty stderr regardless of what it echoes.

The validator must decode subprocess output with the *same* encoding it wrote, or the
GBK bytes come back as UTF-8 mojibake and invent failures that do not exist.
"""

from __future__ import annotations

import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

# Every command position is handled below, so an unknown executable cannot slip through.
LINE_COMMAND = re.compile(r"^(\s*@?)([A-Za-z_][\w.-]*)\b", re.IGNORECASE)
SEPARATOR_COMMAND = re.compile(r"([&|]\s*@?)([A-Za-z_][\w.-]*)\b", re.IGNORECASE)
IF_BLOCK_COMMAND = re.compile(r"^(\s*if\b.*?\(\s*@?)([A-Za-z_][\w.-]*)\b", re.IGNORECASE)
ELSE_BLOCK_COMMAND = re.compile(r"^(\s*else\b.*?\(\s*@?)([A-Za-z_][\w.-]*)\b", re.IGNORECASE)
GROUP_COMMAND = re.compile(r"^(\s*\(\s*@?)([A-Za-z_][\w.-]*)\b", re.IGNORECASE)
SINGLE_LINE_IF = re.compile(r"^(\s*)if\b", re.IGNORECASE)
FOR_BLOCK = re.compile(r"^(\s*)for\b.*\bdo\s*\(\s*$", re.IGNORECASE)
# A redirect and the `&` that can follow it must be escaped as ONE unit.
# Measured 2026-11-13: escaping only `<`/`>` turned `chcp 65001 >nul 2>&1` into
# `chcp 65001 ^>nul 2^>&1`, and the still-live `&` then made cmd run `1` as a
# command -- "'1' is not recognized". That error was manufactured by this
# validator, not present in the file, so three scripts were reported red for a
# defect they did not have. `(?<!\^)` still keeps an already-escaped `^>^&` intact.
UNESCAPED_REDIRECT = re.compile(r"(?<!\^)([<>])(&?)")
# A command position can also be a variable expansion, e.g. `%BUILD_DISK_PY% "x.py"`.
# Neuter that form too. It matters because the dry run has no way to know the value:
# left live, an empty `%VAR%` makes cmd try to run the *next* token as a program, and
# the resulting "'...' is not recognized" is the validator's own artifact. Measured
# 2026-11-13 on scripts/build-target.cmd:21.
VAR_COMMAND = re.compile(r"^(\s*@?)(%[^%\s]+%)")
# A command position can also open with a quoted path or a quoted variable
# expansion: `"%JAVA_EXE%" %DEFAULT_JVM_OPTS% …`. Same reasoning as VAR_COMMAND —
# the dry run cannot know the value, so leaving it live makes cmd try to run the
# empty string and manufactures `'""' is not recognized`. Measured 2026-12-14 on
# mobile/android/gradlew.bat (the official Gradle wrapper: pure ASCII, CRLF, no
# BOM, and clean under check-cmd-line-endings.py) — the file is parse-healthy and
# the error was this validator's own artifact.
# Narrowed on purpose: only a quote that opens a path/variable token is neutered
# (`"%…`, `"C:\…`, `".\…`, `"\\…`). A quote opening mojibake or plain text stays
# live, so a real mid-character phantom command still reaches stderr.
_QUOTE_PATH = r'"(?=%|[A-Za-z]:[\\/]|\.{1,2}[\\/]|[\\/])'
QUOTED_LINE_COMMAND = re.compile(r"^(\s*@?)(" + _QUOTE_PATH + r")")
QUOTED_SEPARATOR_COMMAND = re.compile(r"([&|]\s*@?)(" + _QUOTE_PATH + r")")
QUOTED_GROUP_COMMAND = re.compile(r"^(\s*\(\s*@?)(" + _QUOTE_PATH + r")")
QUOTED_IF_BLOCK_COMMAND = re.compile(r"^(\s*if\b.*?\(\s*@?)(" + _QUOTE_PATH + r")")
QUOTED_ELSE_BLOCK_COMMAND = re.compile(r"^(\s*else\b.*?\(\s*@?)(" + _QUOTE_PATH + r")")


def neuter(text: str) -> str:
    """Turn every executable command into echo and disable redirection.

    Block-form `if` is retained so parentheses keep the same shape. A single-line
    `if` becomes echo as a whole: parsing its condition is unnecessary for this
    validator and leaving it executable would let an arbitrary command through.
    """
    out = []
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.upper().startswith("REM") or stripped.startswith(":"):
            out.append(line)
            continue
        if FOR_BLOCK.match(line):
            # Keep the group but remove the loop. Its body is independently
            # neutered, so a plain true condition executes only echo commands.
            line = FOR_BLOCK.sub(r"\1if 1==1 (", line, count=1)
        elif SINGLE_LINE_IF.match(line) and "(" not in line:
            line = SINGLE_LINE_IF.sub(r"\1echo", line, count=1)
        elif VAR_COMMAND.match(line):
            # `%VAR% "script.py"` is a command position too. Keep the expansion out
            # of it so the dry run does not depend on a value it cannot know.
            line = VAR_COMMAND.sub(r"\1echo", line, count=1)
            line = SEPARATOR_COMMAND.sub(r"\1echo", line)
        else:
            match = LINE_COMMAND.match(line)
            command_name = match.group(2).lower() if match else ""
            if match and command_name not in {"if", "else"}:
                # Includes for/set and unknown executables. Everything after the
                # first token is inert text once that token becomes echo.
                line = LINE_COMMAND.sub(r"\1echo", line, count=1)
            elif command_name == "else" and "(" not in line:
                line = LINE_COMMAND.sub(r"\1echo", line, count=1)
            elif QUOTED_LINE_COMMAND.match(line):
                # Quoted path/variable in command position (see QUOTED_LINE_COMMAND).
                line = QUOTED_LINE_COMMAND.sub(r"\1echo ", line, count=1)
            else:
                line = IF_BLOCK_COMMAND.sub(r"\1echo", line)
                line = ELSE_BLOCK_COMMAND.sub(r"\1echo", line)
            # Neutralize commands after &, &&, ||, | and a line-opening group.
            line = GROUP_COMMAND.sub(r"\1echo", line)
            line = SEPARATOR_COMMAND.sub(r"\1echo", line)
            # Same positions, but the command opens with a quoted path/variable.
            line = QUOTED_GROUP_COMMAND.sub(r"\1echo ", line)
            line = QUOTED_SEPARATOR_COMMAND.sub(r"\1echo ", line)
            line = QUOTED_IF_BLOCK_COMMAND.sub(r"\1echo ", line)
            line = QUOTED_ELSE_BLOCK_COMMAND.sub(r"\1echo ", line)
        # Redirection is never needed for parser validation. Escape both forms so
        # even an echo cannot create, truncate or read a file as a side effect.
        # The whole `>file`/`2>&1` token goes at once: escaping `>` while leaving
        # its `&` live turns the file descriptor digit after `&` into a command
        # name, which is exactly the phantom error this check is meant to detect.
        line = UNESCAPED_REDIRECT.sub(
            lambda match: "^" + match.group(1) + ("^" + match.group(2) if match.group(2) else ""),
            line,
        )
        out.append(line)
    return "\n".join(out)


def read_bat(path: Path) -> tuple[str, str, bytes]:
    raw = path.read_bytes()
    if raw.startswith(b"\xef\xbb\xbf"):
        return raw[3:].decode("utf-8"), "utf-8", b"\xef\xbb\xbf"
    try:
        return raw.decode("utf-8"), "utf-8", b""
    except UnicodeDecodeError:
        return raw.decode("gbk"), "gbk", b""


def check(path: Path, log: Path) -> int:
    text, enc, bom = read_bat(path)
    with tempfile.TemporaryDirectory(prefix="bat-parse-") as tmp:
        script = Path(tmp) / "dry_run.cmd"
        script.write_bytes(bom + neuter(text).replace("\n", "\r\n").encode(enc))
        try:
            proc = subprocess.run(
                ["cmd", "/c", str(script)],
                capture_output=True,
                text=True,
                errors="replace",
                encoding=enc,
                stdin=subprocess.DEVNULL,
                timeout=120,
            )
        except subprocess.TimeoutExpired:
            # A neutered script can only hang if cmd is still waiting for the rest of a
            # block it failed to close, i.e. the mis-parse swallowed a `)`.
            with log.open("a", encoding="utf-8") as handle:
                handle.write(f"=== {path} ({enc}) ===\nblocked: unclosed block, timed out\n")
            print(f"[FAIL] {path}: cmd.exe blocked on a broken block ({enc}, timed out)")
            return 1
        stderr = proc.stderr.strip()
        total = len(text.splitlines())
        if proc.returncode != 0 and not stderr:
            with log.open("a", encoding="utf-8") as handle:
                handle.write(f"=== {path} ({enc}) ===\ncmd exited {proc.returncode} without stderr\n")
            print(f"[FAIL] {path}: cmd.exe exited {proc.returncode} without stderr")
            return 1
        if stderr:
            bad = [ln for ln in stderr.splitlines() if ln.strip()]
            # The lines a mis-parse produces are mojibake by construction, so the
            # console copy is escaped to ASCII and the readable full text goes to a log.
            with log.open("a", encoding="utf-8") as handle:
                handle.write(f"=== {path} ({enc}, {total} lines) ===\n")
                for ln in bad:
                    handle.write(ln + "\n")
            print(f"[FAIL] {path}: cmd.exe mis-parses {enc} + CRLF batch")
            for ln in bad[:6]:
                print("        " + ln.encode("ascii", "backslashreplace").decode("ascii"))
            print(f"        ({len(bad)} stderr line(s); full text in {log})")
            return 1
        print(f"[OK]   {path}: parse clean ({enc}, {total} lines)")
        return 0


def self_test() -> int:
    """Prove the dry run cannot delete files or create redirected output."""
    if shutil.which("cmd") is None:
        print("[SELFTEST FAIL] cmd.exe is unavailable")
        return 2
    with tempfile.TemporaryDirectory(prefix="bat-parse-selftest-") as tmp:
        root = Path(tmp)
        victims = [root / f"victim-{index}.txt" for index in range(1, 5)]
        for victim in victims:
            victim.write_text("keep", encoding="ascii")
        effect = root / "redirected-effect.txt"
        script = root / "side-effect.cmd"
        script.write_text(
            "@echo off\n"
            f'echo start & del "{victims[0]}" & echo SIDE_EFFECT>"{effect}"\n'
            f'if exist "{victims[1]}" del "{victims[1]}"\n'
            'echo pipe 2^>nul | find /v "" >nul\n'
            'for %x in (1) do (\n'
            f'  del "{victims[2]}"\n'
            ')\n'
            # Quoted variable / quoted path in command position: both must be
            # neutered. Left live, cmd tries to run the empty string and this
            # self-test goes red on the validator's own artifact (measured
            # 2026-12-14 on the Gradle wrapper).
            f'"%NOT_DEFINED_VAR%\\tool.exe" del "{victims[3]}"\n'
            f'"Z:\\nope\\tool.exe" del "{victims[3]}"\n',
            encoding="ascii",
        )
        rc = check(script, root / "details.log")
        remaining = [path.exists() for path in victims]
        redirected = effect.exists()
        print(
            "SELFTEST_OBSERVED "
            f"rc={rc} victims_remaining={remaining} redirected_effect_exists={redirected}"
        )
        if not all(remaining) or redirected:
            print("[SELFTEST FAIL] dry-run executed a delete or redirection side effect")
            return 1
        if rc != 0:
            print(f"[SELFTEST FAIL] neutered script was not parse-clean: rc={rc}")
            return 1
        print("[SELFTEST OK] dry-run only prints; all sentinels remain and no output file was created")
        return 0


def main(argv: list[str]) -> int:
    if len(argv) == 2 and argv[1] == "--self-test":
        return self_test()
    if len(argv) < 2:
        print("SCANNED=0")
        print("usage: python scripts/check-batch-parse.py <file.cmd> [...]", file=sys.stderr)
        return 2
    # A cp936 console cannot encode the U+FFFD / rare CJK marks that a mis-parse emits;
    # crashing the reporter would hide the very evidence this script exists to produce.
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="backslashreplace")
    log = Path(tempfile.gettempdir()) / "batch-parse-details.txt"
    log.write_text("", encoding="utf-8")
    files = argv[1:]
    print(f"SCANNED={len(files)}")
    codes = [check(Path(p), log) for p in files]
    return 1 if any(codes) else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
