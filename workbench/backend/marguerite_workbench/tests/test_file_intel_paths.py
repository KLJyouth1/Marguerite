"""Regression tests for persisted FileIntel card paths and symlink swaps.

Every display/modify operation must re-canonicalize the stable relative
``file_id``; an attacker-controlled absolute ``card.path`` is never a capability.
"""

from __future__ import annotations

import asyncio
import os
from pathlib import Path

import pytest

from marguerite_workbench.engine import Workbench
from marguerite_workbench.file_intel import FileIntel
from marguerite_workbench.security import safe_resolve


@pytest.fixture
def files(_isolated_env):
    wb = Workbench(
        Path(os.environ["MARGERITE_WORKSPACE"]),
        Path(os.environ["MARGERITE_DATA_DIR"]),
    )
    try:
        yield wb.files
    finally:
        # The local memory bridge may own a SQLite connection.
        try:
            asyncio.run(wb.memory.close())
        except Exception:
            pass


def _seed_and_load(files: FileIntel, name: str = "note.txt") -> str:
    path = files.workspace / name
    path.write_text("replace alpha with beta\n", encoding="utf-8")
    card = files.load(name)
    return card.file_id


def test_tampered_absolute_card_path_cannot_redirect_display_or_modify(
    files: FileIntel, tmp_path
):
    outside = tmp_path / "outside"
    outside.mkdir()
    secret = outside / "secret.txt"
    secret.write_text("OUTSIDE-UNCHANGED\n", encoding="utf-8")

    file_id = _seed_and_load(files)
    card = files._get_card(file_id)
    card.path = str(secret)

    display = files.display(file_id)
    assert "replace alpha" in display.html
    assert "OUTSIDE-UNCHANGED" not in display.html

    result = files.modify(file_id, 'replace "alpha" with "changed"')
    assert result.applied is True
    assert "changed" in (files.workspace / file_id).read_text(encoding="utf-8")
    assert secret.read_text(encoding="utf-8") == "OUTSIDE-UNCHANGED\n"


def test_card_file_id_pointing_outside_is_rejected(files: FileIntel, tmp_path):
    outside_file = tmp_path / "outside" / "escape.txt"
    outside_file.parent.mkdir()
    outside_file.write_text("OUTSIDE\n", encoding="utf-8")

    file_id = _seed_and_load(files)
    card = files._get_card(file_id)
    for forged_id in (str(outside_file), "../outside/escape.txt"):
        card.file_id = forged_id
        with pytest.raises(ValueError, match="escapes workspace"):
            files.display(file_id)
        with pytest.raises(ValueError, match="escapes workspace"):
            files.modify(file_id, 'replace "OUTSIDE" with "PWNED"')
        assert outside_file.read_text(encoding="utf-8") == "OUTSIDE\n"


def test_persisted_tampered_card_is_rejected_after_restart(files: FileIntel):
    file_id = _seed_and_load(files)
    # Simulate an old/tampered files.json: relative id stays valid while the
    # absolute display path points elsewhere.  Re-saving proves the stale
    # absolute value is not trusted after a fresh engine load.
    cards_path = files.cards_path
    import json

    raw = json.loads(cards_path.read_text(encoding="utf-8"))
    raw[0]["path"] = str(files.workspace.parent / "outside.txt")
    cards_path.write_text(json.dumps(raw), encoding="utf-8")

    restarted = Workbench(files.workspace, files.data_dir)
    try:
        result = restarted.files.display(file_id)
        assert "replace alpha" in result.html
    finally:
        asyncio.run(restarted.memory.close())


def test_other_card_operations_revalidate_escape(files: FileIntel, tmp_path):
    outside = tmp_path / "outside" / "escape.txt"
    outside.parent.mkdir()
    outside.write_text("OUTSIDE\n", encoding="utf-8")
    file_id = _seed_and_load(files)
    card = files._get_card(file_id)
    card.file_id = str(outside)

    for operation in (
        lambda: files.collapse(file_id, None),
        lambda: files.ask(file_id, "question"),
        lambda: files.interact(file_id, "message", "session"),
    ):
        with pytest.raises(ValueError, match="escapes workspace"):
            operation()


def test_symlink_file_swap_is_caught_before_display_and_modify(
    files: FileIntel, tmp_path
):
    outside_file = tmp_path / "outside-symlink-target.txt"
    outside_file.write_text("SYMLINK-OUTSIDE\n", encoding="utf-8")
    file_id = _seed_and_load(files, "linked.txt")
    target = files.workspace / file_id
    target.unlink()
    try:
        os.symlink(outside_file, target)
    except (OSError, NotImplementedError, AttributeError):
        pytest.skip("host cannot create file symlinks")

    with pytest.raises(ValueError, match="escapes workspace"):
        files.display(file_id)
    with pytest.raises(ValueError, match="escapes workspace"):
        files.modify(file_id, 'replace "SYMLINK-OUTSIDE" with "PWNED"')
    assert outside_file.read_text(encoding="utf-8") == "SYMLINK-OUTSIDE\n"


def test_symlink_directory_swap_is_caught(files: FileIntel, tmp_path):
    outside_dir = tmp_path / "outside-dir"
    outside_dir.mkdir()
    outside_file = outside_dir / "doc.txt"
    outside_file.write_text("DIRECTORY-ESCAPE\n", encoding="utf-8")

    (files.workspace / "docs").mkdir()
    (files.workspace / "docs" / "doc.txt").write_text("inside\n", encoding="utf-8")
    card = files.load("docs/doc.txt")
    (files.workspace / "docs" / "doc.txt").unlink()
    (files.workspace / "docs").rmdir()
    try:
        os.symlink(outside_dir, files.workspace / "docs")
    except (OSError, NotImplementedError, AttributeError):
        pytest.skip("host cannot create directory symlinks")

    with pytest.raises(ValueError, match="escapes workspace"):
        files.display(card.file_id)
    with pytest.raises(ValueError, match="escapes workspace"):
        files.modify(card.file_id, 'replace "DIRECTORY-ESCAPE" with "PWNED"')
    assert outside_file.read_text(encoding="utf-8") == "DIRECTORY-ESCAPE\n"


def test_safe_resolve_rejects_sibling_prefix_lookalike(tmp_path):
    # The autouse isolation fixture already creates tmp_path/workspace.
    root = Path(os.environ["MARGERITE_WORKSPACE"])
    sibling = tmp_path / "workspace-secret"
    sibling.mkdir()
    with pytest.raises(ValueError):
        safe_resolve(root, sibling / "secret.txt")
