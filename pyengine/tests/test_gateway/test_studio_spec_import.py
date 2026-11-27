"""spec 导入：`marguerite.production.spec/v1` → 制片台项目字段。

用**合成的小规格**做断言（不复制真实用例文件，避免两份数漂移）。
真实用例（`muse_ferry_10s.spec.json`）由工作台按原路径导入。
"""

from __future__ import annotations

import json
from pathlib import Path

from opensquilla.gateway.spec_import import project_fields_from_spec
from opensquilla.gateway.studio import validate_project


def _write_spec(tmp_path: Path) -> Path:
    spec = {
        "spec_version": "marguerite.production.spec/v1",
        "spec_id": "spec_synthetic_v1",
        "created_at": "2026-11-15",
        "status": "design_ready_not_generated",
        "title": "Synthetic ferry beat",
        "logline": "a quiet goodbye",
        "source": {"language": "en"},
        "bible": {"bible_hash": "bh_test"},
        "runtime_envelope": {
            "capability_vocabulary": {"UNSUPPORTED": "做不到", "TEXT_ONLY": "只能靠提示词"},
            "quota": {"weekly_used_pct_at_spec_time": 12, "weekly_reset": "11月22日"},
        },
        "capability_matrix": [
            {
                "requirement": "4K",
                "capability": "UNSUPPORTED",
                "why": "原生 720p",
                "generation_handling": "只是文字",
                "post_fix": "超分",
            },
            {
                "requirement": "浅景深",
                "capability": "TEXT_ONLY",
                "why": "无光圈参数",
                "generation_handling": "写进提示词",
                "post_fix": "接受模型自带",
            },
            {
                "requirement": "16:9 横屏",
                "capability": "SUPPORTED_FIXED",
                "why": "上游原生",
                "generation_handling": "无需处理",
                "post_fix": "无",
            },
        ],
        "negative_constraints": ["no dialogue, no lip movement", "no on-screen text"],
        "shots": [
            {
                "shot_id": "sh01",
                "segment": "A",
                "timecode": {"in_s": 0.0, "out_s": 5.0, "duration_s": 5.0},
                "label": "medium wide, slow push-in",
                "directing": {
                    "camera": {
                        "height_m": 1.5,
                        "distance_m": 3.2,
                        "lens_mm_ff": 40,
                        "aperture_f": 2.8,
                        "dof": "shallow-medium",
                        "movement": "push in about 0.6 m across 5 s",
                        "movement_motivation": "draw the viewer in",
                    },
                    "lighting": {
                        "key": {"azimuth_deg": -55, "elevation_deg": 22, "color_k": 4200},
                        "rim": {"azimuth_deg": 155, "elevation_deg": 18},
                    },
                },
                "prompt_clauses": [
                    {"id": "c1", "text": "cinematic photoreal", "capability": "TEXT_ONLY"},
                ],
                "prompt_en": "SEGMENT 1 — medium wide, slow push-in, no dialogue.",
                "shot_plan": {
                    "shot_id": "sh01",
                    "scene_id": "sc01",
                    "shot_index": 1,
                    "characters": ["char_01"],
                    "locks": {
                        "S": {
                            "shot_size": "MLS",
                            "angle": "eye",
                            "subject_placement": {"x": 0.7, "y": 0.55},
                            "camera_move": {"kind": "dolly", "amplitude": 0.6, "speed": 0.12},
                            "lens": {"lens_mm": 40, "dof": "shallow"},
                            "duration_s": 5.0,
                            "aspect": "16:9",
                            "fps": 24,
                        },
                        "P": {
                            "gaze": [
                                {
                                    "char_id": "char_01",
                                    "target": {"kind": "offscreen"},
                                    "t_start": 0.0,
                                    "t_end": 5.0,
                                }
                            ],
                            "subtext": "waiting for a letter",
                        },
                    },
                    "negative_constraints": ["no dialogue, no lip movement", "no text or watermark"],
                    "derived": {"lock_id": "lock_test_01"},
                },
            }
        ],
        "storyboard_projection": [
            {
                "index": 1,
                "shot_id": "sh01",
                "duration_s": 5.0,
                "shot_size": "MLS",
                "lens_mm_ff": 40,
                "prompt_short": "Medium wide, back profile, slow push-in.",
            }
        ],
        "floor_projection": {
            "scene_id": "sc01",
            "location": "ferry deck",
            "time_of_day": "late afternoon",
            "weather": "pale cloudy sky",
            "lighting": {"key": "golden side sun 4200K", "negative": "no overexposure"},
            "audio_post": ["engine rumble", "waves"],
        },
        "delivery_prompt": {"mode": "single_text_to_video", "text": "full prompt"},
        "acceptance_plan": {"tool": "review-kit/review_kit.py", "command": "python review-kit/review_kit.py run"},
    }
    path = tmp_path / "synthetic.spec.json"
    path.write_text(json.dumps(spec, ensure_ascii=False), encoding="utf-8")
    return path


def test_import_keeps_plan_and_projects_stage(tmp_path):
    fields, warnings = project_fields_from_spec(_write_spec(tmp_path))
    validate_project(fields)
    shot = fields["shots"][0]

    # 锁契约原样保留（不另建字段）
    assert shot["plan"]["locks"]["S"]["lens"]["lens_mm"] == 40
    assert shot["specRef"]["lockId"] == "lock_test_01"
    assert shot["specRef"]["bibleHash"] == "bh_test"

    # 场务是投影，并标出来源
    assert shot["stage"]["focalLengthMm"] == 40
    assert shot["stage"]["cameraMove"] == "push_in"
    assert shot["stage"]["blocking"][0]["position"] == "right_third"
    assert shot["stage"]["blocking"][0]["facing"] == "away"
    assert shot["stageSources"]["focalLengthMm"] == "spec"
    assert shot["stageSources"]["focalLengthMm"] != "default"

    # 能力等级一个都不吞
    assert len(fields["spec"]["capabilityMatrix"]) == 3
    assert "4K" in shot["postOnly"]
    assert "16:9 横屏" in shot["modelCanDo"]
    assert shot["capabilityClauses"][0]["capability"] == "TEXT_ONLY"

    # 规格自带提示词作为 v1 入库，来源写明
    assert shot["promptVersions"][0]["text"].startswith("SEGMENT 1")
    assert "prompt_en" in shot["promptVersions"][0]["note"]

    # 量具缺失与「一条成片 vs 逐镜生成」都要如实提示
    assert any("审片量具未找到" in item for item in warnings)
    assert any("按镜头生成" in item for item in warnings)
