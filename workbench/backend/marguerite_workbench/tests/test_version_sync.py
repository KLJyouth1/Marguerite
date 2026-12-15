"""The version guard must include the package export that used to drift."""

from __future__ import annotations

import importlib.util
from pathlib import Path

from marguerite_workbench import __version__


def _load_checker():
    path = Path(__file__).resolve().parents[3] / "packaging" / "check_version_sync.py"
    spec = importlib.util.spec_from_file_location("workbench_version_sync_test", path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_package_version_matches_release_version():
    checker = _load_checker()
    declared = checker.VERSION_FILE.read_text(encoding="utf-8").strip()
    assert __version__ == declared


def test_version_sources_include_package_and_lockfile():
    checker = _load_checker()
    assert "backend __init__.py" in checker._SOURCES
    assert "frontend package-lock.json" in checker._SOURCES


def test_version_guard_main_reports_no_drift(capsys):
    checker = _load_checker()
    assert checker.main() == 0
    output = capsys.readouterr().out
    assert "[OK] backend __init__.py" in output
    assert "[OK] frontend package-lock.json" in output


def test_version_guard_would_red_on_package_drift(tmp_path, monkeypatch, capsys):
    """Prove the new source is a real gate, not a permanently-green entry."""
    checker = _load_checker()
    fake_init = tmp_path / "__init__.py"
    fake_init.write_text('__version__ = "0.0.1"\n', encoding="utf-8")
    monkeypatch.setitem(
        checker._SOURCES,
        "backend __init__.py",
        (fake_init, checker._SOURCES["backend __init__.py"][1]),
    )
    assert checker.main() == 1
    assert "backend __init__.py" in capsys.readouterr().out
