"""compile_pyengine_native 的环境合并回归测试。"""

from __future__ import annotations

import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

import compile_pyengine_native as native  # noqa: E402


def make_windows_sdk(root: Path) -> None:
    include = root / "Include" / "10.0.26100.0"
    for name in ("ucrt", "um", "shared"):
        (include / name).mkdir(parents=True, exist_ok=True)
    (include / "ucrt" / "io.h").write_bytes(b"")
    (include / "um" / "Windows.h").write_bytes(b"")
    (include / "shared" / "windef.h").write_bytes(b"")
    ucrt_lib = root / "Lib" / "10.0.26100.0" / "ucrt" / "x64"
    um_lib = root / "Lib" / "10.0.26100.0" / "um" / "x64"
    ucrt_lib.mkdir(parents=True, exist_ok=True)
    um_lib.mkdir(parents=True, exist_ok=True)
    (ucrt_lib / "ucrt.lib").write_bytes(b"")
    (um_lib / "kernel32.lib").write_bytes(b"")


class MsvcEnvironmentTests(unittest.TestCase):
    def test_vcvars_path_replaces_process_path_case_insensitively(self) -> None:
        with tempfile.TemporaryDirectory(prefix="marguerite-msvc-env-") as directory:
            root = Path(directory)
            tools_dir = root / "msvc"
            tools_dir.mkdir()
            sdk_dir = root / "sdk"
            make_windows_sdk(sdk_dir)
            for tool in ("cl.exe", "link.exe"):
                (tools_dir / tool).write_bytes(b"")
            output = f"Path={tools_dir}{os.pathsep}\r\nINCLUDE={tools_dir}\r\nLIB={tools_dir}\r\n"
            with mock.patch.dict(os.environ, {"PATH": r"C:\stale"}, clear=True):
                with mock.patch.object(native, "run", return_value=(0, output)):
                    with mock.patch.object(native, "WINDOWS_KITS_ROOT", sdk_dir, create=True):
                        try:
                            env, tools = native.msvc_env(Path("vcvars64.bat"))
                        except RuntimeError as exc:
                            self.fail(f"vcvars 的新 Path 未替换旧 PATH: {exc}")
            self.assertEqual(native.env_lookup(env, "PATH"), f"{tools_dir}{os.pathsep}")
            self.assertEqual(tools["cl"], str(tools_dir / "cl.exe"))
            self.assertEqual(tools["link"], str(tools_dir / "link.exe"))

    def test_missing_sdk_registration_uses_installed_windows_kits(self) -> None:
        with tempfile.TemporaryDirectory(prefix="marguerite-msvc-sdk-") as directory:
            root = Path(directory)
            tools_dir = root / "msvc"
            tools_dir.mkdir()
            sdk_dir = root / "sdk"
            make_windows_sdk(sdk_dir)
            for tool in ("cl.exe", "link.exe"):
                (tools_dir / tool).write_bytes(b"")
            output = f"Path={tools_dir}\r\nINCLUDE={tools_dir}\r\nLIB={tools_dir}\r\n"
            with mock.patch.dict(os.environ, {"PATH": str(tools_dir)}, clear=True):
                with mock.patch.object(native, "run", return_value=(0, output)):
                    with mock.patch.object(native, "WINDOWS_KITS_ROOT", sdk_dir, create=True):
                        env, _ = native.msvc_env(Path("vcvars64.bat"))
            include = native.env_lookup(env, "INCLUDE")
            lib = native.env_lookup(env, "LIB")
            self.assertTrue(any((Path(item) / "io.h").is_file() for item in include.split(os.pathsep)))
            self.assertTrue(any((Path(item) / "ucrt.lib").is_file() for item in lib.split(os.pathsep)))
            self.assertTrue(any((Path(item) / "kernel32.lib").is_file() for item in lib.split(os.pathsep)))


if __name__ == "__main__":
    unittest.main()
