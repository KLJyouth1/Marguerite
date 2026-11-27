# -*- coding: utf-8 -*-
"""openmotion.py 的离线单测：不依赖 ffmpeg 的部分必须可独立验证。"""

from __future__ import annotations

import importlib.util
import json
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("openmotion", HERE / "openmotion.py")
assert SPEC and SPEC.loader
om = importlib.util.module_from_spec(SPEC)
sys.modules["openmotion"] = om
SPEC.loader.exec_module(om)


GOOD = {
    "title": "测试片",
    "duration_s": 12,
    "audience": "测试",
    "promise": "观众从一盏暗灯经历到整条街亮起",
    "beats": [
        {
            "at_s": 0,
            "subject": "灯",
            "change": "灯芯从暗红变成金色",
            "viewer_gain": "看见希望",
        },
        {
            "at_s": 4,
            "subject": "街灯",
            "change": "街灯从近到远依次亮起",
            "viewer_gain": "理解空间关系",
        },
        {
            "at_s": 8,
            "subject": "女孩",
            "change": "她抬头并眨眼",
            "viewer_gain": "把变化收回人物",
        },
    ],
}


class CompileTests(unittest.TestCase):
    def test_good_brief_passes_and_prompt_contains_events(self) -> None:
        result = om.compile_brief(GOOD)
        self.assertEqual(result["verdict"], "pass", result["issues"])
        self.assertIn("灯芯从暗红变成金色", result["prompt"])
        self.assertIn("不要用静态排版", result["prompt"])
        self.assertEqual(len(result["plan"]["beats"]), 3)

    def test_adjective_only_promise_fails(self) -> None:
        brief = dict(GOOD)
        brief["promise"] = "高级、丝滑、震撼"
        result = om.compile_brief(brief)
        self.assertEqual(result["verdict"], "fail")
        self.assertIn("promise_adjective_only", [i["code"] for i in result["issues"]])

    def test_adjective_only_change_fails(self) -> None:
        brief = json.loads(json.dumps(GOOD))
        brief["beats"][1]["change"] = "高级感"
        result = om.compile_brief(brief)
        self.assertEqual(result["verdict"], "fail")
        self.assertIn("change_not_observable", [i["code"] for i in result["issues"]])

    def test_no_late_event_fails(self) -> None:
        brief = json.loads(json.dumps(GOOD))
        brief["duration_s"] = 20
        brief["beats"] = brief["beats"][:2]
        result = om.compile_brief(brief)
        self.assertEqual(result["verdict"], "fail")
        codes = [i["code"] for i in result["issues"]]
        self.assertTrue("no_late_event" in codes or "too_few_beats" in codes, codes)

    def test_duplicate_change_warns(self) -> None:
        brief = json.loads(json.dumps(GOOD))
        brief["beats"][2]["change"] = brief["beats"][1]["change"]
        result = om.compile_brief(brief)
        self.assertIn("duplicate_change", [i["code"] for i in result["issues"]])

    def test_observable_change_rejects_adjectives(self) -> None:
        self.assertFalse(om.has_observable_change("高级"))
        self.assertFalse(om.has_observable_change("丝滑"))
        self.assertTrue(om.has_observable_change("从暗到亮"))
        self.assertTrue(om.has_observable_change("灯芯亮起"))


class MotionSummaryTests(unittest.TestCase):
    def test_static_series_fails(self) -> None:
        n = 20
        result = om.summarize_motion(
            mads=[0.0] * n,
            changed_blocks=[0.0] * n,
            residuals=[0.0] * n,
            shifts=[(0, 0)] * n,
            cuts=[False] * n,
            fps=6.0,
            duration_s=4.5,
        )
        self.assertEqual(result["verdict"], "fail")
        codes = [i["code"] for i in result["issues"]]
        self.assertIn("mostly_static", codes)
        self.assertIn("dead_air", codes)

    def test_moving_series_passes(self) -> None:
        n = 20
        result = om.summarize_motion(
            mads=[6.0] * n,
            changed_blocks=[0.4] * n,
            residuals=[4.0] * n,
            shifts=[(0, 0)] * n,
            cuts=[False] * n,
            fps=6.0,
            duration_s=3.5,
        )
        self.assertEqual(result["verdict"], "pass", result["issues"])
        self.assertGreater(result["metrics"]["motion_coverage"], 0.9)
        self.assertEqual(result["metrics"]["longest_static_s"], 0.0)

    def test_camera_only_warns(self) -> None:
        n = 30
        result = om.summarize_motion(
            mads=[5.0] * n,
            changed_blocks=[0.9] * n,
            residuals=[0.5] * n,
            shifts=[(2, 0)] * n,
            cuts=[False] * n,
            fps=6.0,
            duration_s=5.0,
        )
        self.assertEqual(result["verdict"], "warn")
        self.assertIn("camera_only", [i["code"] for i in result["issues"]])

    def test_empty_series_fails_explicitly(self) -> None:
        result = om.summarize_motion([], [], [], [], [], 6.0, 0.0)
        self.assertEqual(result["verdict"], "fail")
        self.assertIn("no_frames", [i["code"] for i in result["issues"]])


if __name__ == "__main__":
    unittest.main(verbosity=2)
