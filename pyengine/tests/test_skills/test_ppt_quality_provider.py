from __future__ import annotations

import sys
import zipfile
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))


def test_quality_provider_builds_native_scene_without_wps(tmp_path: Path) -> None:
    from ppt_quality.quality_provider import build_quality_deck

    output = tmp_path / "retro.pptx"
    result = build_quality_deck("project_retro", output, render=False, refine=False)
    assert result["rendered"] is False
    assert result["output"]["path"] == str(output.resolve())
    assert output.is_file()
    with zipfile.ZipFile(output) as archive:
        names = archive.namelist()
        assert any(name.startswith("ppt/charts/chart") for name in names)
        assert any(name == "ppt/slides/slide5.xml" for name in names)


def test_quality_provider_refuses_overwrite_by_default(tmp_path: Path) -> None:
    from errors import OfficeError
    from ppt_quality.quality_provider import build_quality_deck

    output = tmp_path / "retro.pptx"
    build_quality_deck("project_retro", output, render=False, refine=False)
    with pytest.raises(OfficeError) as caught:
        build_quality_deck("project_retro", output, render=False, refine=False)
    assert caught.value.code == "OUTPUT_EXISTS"


def test_quality_operation_is_registered_in_schema_and_worker() -> None:
    from office_worker import HANDLERS
    from schemas import validate_request

    assert "ppt_quality_create" in HANDLERS
    request = validate_request(
        {
            "operation": "ppt_quality_create",
            "scene": "project_retro",
            "output_path": "out.pptx",
            "render": False,
            "refine": False,
        }
    )
    assert request["scene"] == "project_retro"
    assert request["render"] is False
