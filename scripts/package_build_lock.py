import argparse
import hashlib
import json
import msvcrt
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def normalized(path):
    return os.path.normcase(os.path.realpath(path)).rstrip("\\/")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("missing command")

    repo = normalized(args.repo)
    target = normalized(args.target)
    key = hashlib.sha256(repo.encode("utf-8")).hexdigest()[:24]
    lock_dir = Path(tempfile.gettempdir()) / "marguerite-package-locks"
    lock_dir.mkdir(parents=True, exist_ok=True)
    lock_path = lock_dir / f"{key}.lock"
    lock_path.touch(exist_ok=True)

    with lock_path.open("r+b") as handle:
        if lock_path.stat().st_size == 0:
            handle.write(b"\0")
            handle.flush()
        handle.seek(0)
        try:
            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError:
            handle.seek(1)
            owner = handle.read().decode("utf-8", errors="replace").strip()
            print(f"[ERROR] another package build owns the workspace lock: {lock_path}")
            if owner:
                print(f"[ERROR] lock owner: {owner}")
            return 73

        metadata = json.dumps(
            {"pid": os.getpid(), "repo": repo, "target": target},
            ensure_ascii=True,
            separators=(",", ":"),
        ).encode("utf-8")
        handle.seek(1)
        handle.write(metadata)
        handle.truncate()
        handle.flush()
        env = os.environ.copy()
        env["MARGUERITE_PACKAGE_LOCK_HELD"] = key
        print(f"[package-lock] acquired workspace lock for target: {target}")
        result = subprocess.run(subprocess.list2cmdline(command), env=env, shell=True)
        return result.returncode


if __name__ == "__main__":
    sys.exit(main())
