from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "src" / "opensquilla" / "skills" / "bundled" / "office-automation" / "scripts"
sys.path.insert(0, str(SCRIPTS))

EXPECTED = {
    "academic_competition",
    "business_pitch",
    "government_enterprise",
    "teaching",
    "product_launch",
    "project_retro",
}
PAGE_TYPES = {"cover", "agenda", "section", "data", "comparison", "conclusion", "thanks"}


def test_all_six_scenarios_have_distinct_complete_design_rules() -> None:
    from ppt_quality.scenes import SCENES

    assert set(SCENES) == EXPECTED
    for scene in SCENES.values():
        assert set(scene["page_types"]) == PAGE_TYPES
        assert len(scene["palette"]) >= 4
        assert scene["title_font"]
        assert scene["body_font"]
        assert scene["narrative"]
        assert scene["layout_rules"]
        assert scene["optional_pages"]
    signatures = {
        (
            scene["palette"][0],
            scene["layout_rules"][0],
            scene["narrative"][0],
        )
        for scene in SCENES.values()
    }
    assert len(signatures) == len(EXPECTED)
