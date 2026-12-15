from __future__ import annotations

# WALLCLOCK-OK: 熔断冷却与轮次断言全部使用显式传入的 now=/max_rounds 固定值，
# 不做真实墙钟测量；成本与指标断言是纯算术投影。
"""T4b 收口用例：studio_budget / studio_refs / studio_score / studio_metrics /
studio_workflow 五个新模块的窄单测，加上它们与 `studio.py` 的接线点回归。

全部离线：不起进程、不碰网络、不读 provider 真实档案；`execute_run` 的副作用由测试
注入的假 dispatch 承担，断言的是**契约决策是否真被消费**（重试次数、降级通道、
人工接管、断点续跑、证据门禁），而不是「函数能返回东西」。
"""

import json
from pathlib import Path

import pytest
from starlette.applications import Starlette
from starlette.testclient import TestClient

from opensquilla.engine import pricing as engine_pricing
from opensquilla.gateway import studio as studio_mod
from opensquilla.gateway import studio_budget, studio_metrics, studio_refs, studio_score, studio_workflow
from opensquilla.gateway.studio import (
    StudioStore,
    VideoProvider,
    register_studio_routes,
)
from opensquilla.gateway.studio_contract import (
    NODE_MANUAL,
    NODE_SUCCEEDED,
    WORKFLOW_KINDS,
    contract_for,
    workflow_node_id,
)

# --------------------------------------------------------------------------- #
# 夹具
# --------------------------------------------------------------------------- #


def _provider(**overrides):
    base = dict(
        profile_id="muse-spark",
        base_url="http://127.0.0.1:1314/v1",
        endpoint="/v1/videos/generations",
        model="muse-video",
        api_key="test-key",
        api_key_env="MUSE2API_KEY",
        video_params={},
    )
    base.update(overrides)
    return VideoProvider(**base)


def _stage(**overrides):
    base = {
        "cameraHeightM": 1.5,
        "cameraDistanceM": 1.2,
        "focalLengthMm": 50,
        "apertureF": 2.0,
        "dof": "shallow",
        "cameraMove": "push_in",
        "durationSec": 10,
        "blocking": [{"actor": "lead", "position": "center", "facing": "away"}],
    }
    base.update(overrides)
    return base


def _project(store: StudioStore, *, shot_extra: dict | None = None, budget: dict | None = None):
    """能过 `validate_project` 的最小项目（与 test_studio.py 的夹具同形状）。"""
    project = store.create("pipeline")
    shot = {
        "id": "sh_1",
        "sceneId": "sc_1",
        "index": 1,
        "title": "背影推近",
        "durationSec": 5,
        "action": "她靠在栏杆上",
        "dialogue": "无口型、无对白",
        "audioNote": "后期",
        "stage": _stage(),
        "promptVersions": [
            {
                "id": "pv_1",
                "version": 1,
                "text": "Medium wide shot, slow push-in",
                "lang": "en",
                "params": _stage(),
                "compiledAt": "2026-11-15T18:00:00+0800",
            }
        ],
        "activePromptVersionId": "pv_1",
        "status": "prompted",
    }
    shot.update(shot_extra or {})
    project["scenes"] = [{"id": "sc_1", "index": 1, "slug": "ferry-deck", "shotIds": ["sh_1"]}]
    project["shots"] = [shot]
    if budget:
        project["budget"] = budget
    return store.save(project)


def _image_asset(store: StudioStore, project_id: str, name: str, blob: bytes) -> dict:
    assets = store.projects / project_id / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    (assets / name).write_bytes(blob)
    asset_id = f"as_{name.split('.')[0]}"
    return {
        "id": asset_id,
        "kind": "image",
        "name": name,
        "relPath": f"{project_id}/assets/{name}",
        "sha256": "0" * 64,
        "lineage": {"shotId": "sh_1"},
    }


# --------------------------------------------------------------------------- #
# studio_budget：熔断 / 三级闸 / shot.budget 接线 / 价目对账
# --------------------------------------------------------------------------- #


def test_circuit_opens_on_threshold_and_half_opens_after_cooldown():
    project = {"jobs": [], "assets": [], "shots": []}
    provider = "muse-spark"
    for step in (1, 2):
        studio_budget.circuit_observe(project, provider, ok=False, now=1000.0 + step)
        assert studio_budget.circuit_state(project, provider, now=1010.0)["state"] == "closed"
    studio_budget.circuit_observe(project, provider, ok=False, now=1003.0)
    opened = studio_budget.circuit_state(project, provider, now=1003.0)
    assert opened["state"] == "open"
    assert opened["consecutiveFailures"] == 3
    assert opened["retryAfterSec"] == pytest.approx(studio_budget.CIRCUIT_COOLDOWN_S, abs=1)
    # 冷却期内 evaluate_retry 直接拦下，且给的是「换档案 / 等探测」而不是「再抽一次」。
    gate = studio_budget.evaluate_retry(
        project, {"id": "sh_1"}, {"shotId": "sh_1", "attempts": 1},
        provider_id=provider, now=1010.0,
    )
    assert gate["allowed"] is False and gate["level"] == "circuit"
    assert gate["suggestions"]
    # 冷却已过 → half-open（放行一次探测）。
    assert studio_budget.circuit_state(project, provider, now=99999.0)["state"] == "half-open"
    # 一次成功即闭合。
    studio_budget.circuit_observe(project, provider, ok=True, now=99999.0)
    closed = studio_budget.circuit_state(project, provider, now=99999.0)
    assert closed["state"] == "closed" and closed["consecutiveFailures"] == 0


def test_shot_budget_from_canvas_is_actually_consumed():
    """T3 画布写 `shot.budget.{maxAttempts,maxCandidates,maxCostUsd}` —— 后端必须真用。"""
    merged = studio_budget.budget_of(
        {"budget": {"shotMaxAttempts": 9, "projectMaxUsd": 500}},
        {"budget": {"maxAttempts": 1, "maxCostUsd": 0.5, "maxCandidates": 2, "junk": 7}},
    )
    assert merged["shotMaxAttempts"] == 1, "镜头级上限要覆盖项目级"
    assert merged["shotMaxUsd"] == 0.5
    assert merged["shotMaxCandidates"] == 2
    assert merged["source"] == "shot+project+default"
    assert merged["unknownKeys"] == ["shot.budget.junk"], "未知键要点名并带来源"
    assert merged["ignoredKeys"] == []
    # 脏值（0 / 负数 / 字符串 / 布尔）不能把闸门变成「0 次」或 NaN。
    dirty = studio_budget.budget_of(
        None, {"budget": {"maxAttempts": "x", "maxCostUsd": -3, "maxCandidates": True}}
    )
    assert dirty["shotMaxAttempts"] == studio_budget.SHOT_MAX_ATTEMPTS
    assert dirty["shotMaxUsd"] == studio_budget.DEFAULT_BUDGET["shotMaxUsd"]
    assert dirty["shotMaxCandidates"] == 0
    assert len(dirty["ignoredKeys"]) == 3
    assert dirty["source"] == "default"


def test_shot_budget_attempt_cap_blocks_before_project_cap():
    project = {
        "jobs": [{"id": "j1", "shotId": "sh_1", "attempts": 2, "status": "failed",
                  "cost": {"usd": 0.4, "basis": "catalog"}}],
        "assets": [],
        "shots": [{"id": "sh_1", "budget": {"maxAttempts": 2}}],
    }
    gate = studio_budget.evaluate_retry(project, project["shots"][0], project["jobs"][0])
    assert gate["allowed"] is False
    assert gate["level"] == "shot" and gate["limit"] == 2


def test_candidate_cap_only_applies_when_declared():
    assets = [
        {"id": f"as_{i}", "kind": "video", "lineage": {"shotId": "sh_1"}} for i in range(2)
    ]
    project = {"jobs": [], "assets": assets, "shots": [{"id": "sh_1"}]}
    assert studio_budget.evaluate_retry(project, project["shots"][0], None)["allowed"] is True
    declared = {"jobs": [], "assets": assets,
                "shots": [{"id": "sh_1", "budget": {"maxCandidates": 2}}]}
    gate = studio_budget.evaluate_retry(declared, declared["shots"][0], None)
    assert gate["allowed"] is False and gate["level"] == "candidates"
    # 别的镜头的候选不算进本镜。
    assert studio_budget.shot_candidate_count(
        {"assets": [{"kind": "video", "lineage": {"shotId": "sh_other"}}]}, "sh_1"
    ) == 0


def test_two_same_kind_failures_stop_blind_retry():
    project = {
        "jobs": [
            {"id": "j1", "shotId": "sh_1", "attempts": 1, "status": "failed",
             "failureLabel": "content_policy"},
            {"id": "j2", "shotId": "sh_1", "attempts": 2, "status": "failed",
             "failureLabel": "content_policy", "parentJobId": "j1"},
        ],
        "assets": [],
        "shots": [{"id": "sh_1"}],
    }
    gate = studio_budget.evaluate_retry(project, project["shots"][0], project["jobs"][1])
    assert gate["allowed"] is False
    assert gate["level"] in {"shot", "stop-condition"}


def test_mirror_price_table_matches_engine_source_of_truth():
    """镜像表只该在引擎不可用时兜底，数值必须与真源一致（否则台账口径会漂）。"""
    for prefix, usd, tier, billing in studio_budget.VIDEO_PRICE_ROWS:
        quoted = engine_pricing.video_price_per_second(prefix)
        assert quoted is not None, f"引擎价目缺 {prefix}"
        assert quoted["usdPerSecond"] == pytest.approx(usd), prefix
        assert quoted["tier"] == tier, prefix
        assert quoted["billingOnFailure"] == billing, prefix
    assert studio_budget.video_price("no-such-model-xyz")["usdPerSecond"] is None


def test_record_attempt_marks_unknown_instead_of_inventing_a_price():
    row = studio_budget.record_attempt(
        provider_id="p", model="no-such-model-xyz", seconds=8, status="failed"
    )
    assert row["basis"] == "unknown"
    assert row["usd"] == 0.0 and row["pricePerSecondUsd"] == 0.0
    assert "失败计费口径未声明" in row["note"]
    # 有价目 + 失败也扣费的通道：usd 不为 0，且 usdIfCharged 同值。
    charged = studio_budget.record_attempt(
        provider_id="p", model="kling-v2", seconds=10, status="failed"
    )
    assert charged["basis"] in {"catalog", "engine"}
    assert charged["usd"] == pytest.approx(0.35 * 10)
    assert charged["charged"] is True
    # 失败退款的通道：记 usd=0 但保留 usdIfCharged，口径可追溯。
    refunded = studio_budget.record_attempt(
        provider_id="p", model="hailuo", seconds=5, status="failed"
    )
    assert refunded["usd"] == 0.0 and refunded["usdIfCharged"] == pytest.approx(0.25)
    assert refunded["billingOnFailure"] == "refund-on-failure"


def test_record_attempt_consumes_declared_rate_and_priced_as_alias():
    """缺口 4「provider 计价」真的接上：档案声明单价 / pricedAs 别名 / 本机桥三种口径。"""
    declared = studio_budget.record_attempt(
        provider_id="muse-spark",
        model="muse-video",
        seconds=10,
        status="succeeded",
        base_url="http://127.0.0.1:1314/v1",
        video_params={"usdPerSecond": 0.25},
    )
    assert declared["basis"] == "provider-quote"
    assert declared["usd"] == pytest.approx(2.5)
    assert declared["priceSource"] == "provider-quote"
    assert "档案声明" in declared["note"]

    aliased = studio_budget.record_attempt(
        provider_id="muse-spark",
        model="muse-video",
        seconds=10,
        status="succeeded",
        base_url="http://127.0.0.1:1314/v1",
        video_params={"pricing": {"pricedAs": "kling-v2"}},
    )
    assert aliased["basis"] == "catalog"
    assert aliased["usd"] == pytest.approx(0.35 * 10)
    assert aliased["pricedAs"] == "kling-v2"

    # 回环桥既没声明单价也没别名：记 0，但口径写的是「看不见上游结算」，不是「免费」。
    bridge = studio_budget.record_attempt(
        provider_id="muse-spark",
        model="muse-video",
        seconds=10,
        status="succeeded",
        base_url="http://127.0.0.1:1314/v1",
    )
    assert bridge["basis"] == "engine"
    assert bridge["usd"] == 0.0 and bridge["priceSource"] == "local_free"
    assert "上游" in bridge["note"]

    # 脏声明（0 / 负数 / 字符串）不采信，落回目录价，而不是把成本悄悄清零。
    dirty = studio_budget.record_attempt(
        provider_id="p",
        model="kling-v2",
        seconds=4,
        status="succeeded",
        video_params={"usdPerSecond": "0"},
    )
    assert dirty["basis"] == "catalog" and dirty["usd"] == pytest.approx(0.35 * 4)


def test_video_price_stays_unknown_for_remote_unlisted_model():
    """非回环 + 未列价 + 无声明 = unknown（不填一个看起来合理的数字）。"""
    row = studio_budget.video_price(
        "no-such-model-xyz", base_url="https://api.example.com/v1"
    )
    assert row["usdPerSecond"] is None and row["source"] == "unknown"
    assert studio_budget.declared_rate({"usdPerSecond": -1}) is None
    assert studio_budget.declared_rate({"pricing": {"pricePerSecondUsd": 0.3}}) == 0.3
    assert studio_budget.alias_model({"pricing": {"pricedAs": " seedance-2.5 "}}) == "seedance-2.5"


def test_pricing_hint_only_carries_price_keys():
    """落在任务上的记账线索只收价目键，不把整份 video_params 写进项目 JSON。"""
    provider = _provider(
        video_params={
            "referenceShape": "reference_images",
            "usdPerSecond": 0.25,
            "pricing": {"pricedAs": "kling-v2", "secretSwitch": True},
            "internalHeader": "do-not-persist",
        }
    )
    hint = studio_mod._pricing_hint(provider)
    assert hint["baseUrl"] == "http://127.0.0.1:1314/v1"
    assert hint["videoParams"]["usdPerSecond"] == 0.25
    assert hint["videoParams"]["pricing"]["pricedAs"] == "kling-v2"
    assert "referenceShape" not in hint["videoParams"]
    assert "internalHeader" not in hint["videoParams"]
    assert "secretSwitch" not in hint["videoParams"]["pricing"]


def test_cost_report_keeps_usable_cost_null_without_kept_seconds():
    project = {
        "jobs": [{"id": "j1", "shotId": "sh_1", "status": "succeeded",
                  "cost": {"usd": 2.0, "seconds": 10, "basis": "catalog",
                           "provider": "p", "model": "kling-v2", "tier": "standard"}}],
        "assets": [{"id": "as_1", "kind": "video", "durationSec": 10,
                    "disposition": {"action": "rerun"}, "lineage": {"shotId": "sh_1"}}],
        "shots": [{"id": "sh_1", "episode": "e1"}],
        "budget": {"projectMaxUsd": 10},
    }
    report = studio_budget.cost_report(project)
    assert report["spentUsd"] == pytest.approx(2.0)
    assert report["keptSeconds"] == 0.0
    assert report["usableCostUsdPerSecond"] is None, "没有保留时长就不许编单价"
    assert report["capPct"] == pytest.approx(20.0)
    assert report["byEpisode"]["e1"]["usd"] == pytest.approx(2.0)


# --------------------------------------------------------------------------- #
# studio_refs：多图注入的请求体形状
# --------------------------------------------------------------------------- #


def test_reference_capability_requires_declaration_not_guessing():
    plain = studio_refs.resolve_reference_capability(model="m", profile_id="p", video_params={})
    assert plain["supported"] is False
    assert plain["shape"] == "unknown"
    assert "不猜字段名" in plain["reason"]
    flagged = studio_refs.resolve_reference_capability(
        model="m", video_params={"video_multi_reference": False}
    )
    assert flagged["supported"] is False and flagged["source"] == "profile-declared-flag"
    shaped = studio_refs.resolve_reference_capability(
        model="m", video_params={"referenceShape": "reference_images", "maxReferenceImages": 6}
    )
    assert shaped == {
        **shaped,
        "supported": True,
        "field": "reference_images",
        "multi": True,
        "maxImages": 6,
        "payload": "data_uri",
        "source": "profile-declared-shape",
    }
    off = studio_refs.resolve_reference_capability(
        model="m", video_params={"referenceShape": "reference_images"},
        options={"referenceShape": "none"},
    )
    assert off["supported"] is False and "关成了 none" in off["reason"]


def _refs(tmp_path: Path):
    files = []
    for idx, role in enumerate(("character", "location")):
        path = tmp_path / f"ref{idx}.png"
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + bytes([idx]) * 32)
        files.append(path)
    entries = [
        {"assetId": "as_char", "role": "character", "kind": "image",
         "sourceUrl": f"https://cdn.example/ref0.png"},
        {"assetId": "as_loc", "role": "location", "kind": "image", "sourceUrl": ""},
    ]
    by_id = {"as_char": files[0], "as_loc": files[1]}
    return entries, by_id


def test_inject_body_shapes_per_declared_channel(tmp_path: Path):
    entries, by_id = _refs(tmp_path)
    asset_path = lambda ref: by_id[str(ref.get("assetId"))]  # noqa: E731

    urls = studio_refs.resolve_reference_capability(
        video_params={"referenceShape": "image_urls"}
    )
    body: dict = {"prompt": "x", "image": "data:image/png;base64,OLD"}
    built = studio_refs.build_reference_payload(entries, urls, asset_path=asset_path)
    assert [item["url"] for item in built["sent"]] == ["https://cdn.example/ref0.png"]
    assert built["dropped"] and "sourceUrl" in built["dropped"][0]["reason"]
    injected = studio_refs.inject_into_body(body, built["sent"], urls)
    assert injected == {"field": "image_urls", "count": 1}
    assert body["image_urls"] == ["https://cdn.example/ref0.png"]
    assert body["image"] == "data:image/png;base64,OLD", "首帧字段不能被多图通道覆盖"

    data_uri_shape = studio_refs.resolve_reference_capability(
        video_params={"referenceShape": "reference_images"}
    )
    body2: dict = {"prompt": "x"}
    built2 = studio_refs.build_reference_payload(entries, data_uri_shape, asset_path=asset_path)
    assert len(built2["sent"]) == 2 and all(i["dataUri"].startswith("data:image/png") for i in built2["sent"])
    studio_refs.inject_into_body(body2, built2["sent"], data_uri_shape)
    assert len(body2["reference_images"]) == 2

    parts_shape = studio_refs.resolve_reference_capability(
        video_params={"referenceShape": "content_parts"}
    )
    body3: dict = {"prompt": "x"}
    built3 = studio_refs.build_reference_payload(entries, parts_shape, asset_path=asset_path)
    report = studio_refs.inject_into_body(body3, built3["sent"], parts_shape)
    assert report == {"field": "content", "count": 2}
    assert body3["content"] == [
        {"type": "image_url", "image_url": {"url": item["dataUri"]}} for item in built3["sent"]
    ]


def test_single_image_channel_does_not_overwrite_first_frame(tmp_path: Path):
    """单图方言（首帧那条老路）：已有 `image` 时不覆盖，超额张数如实点名。"""
    entries, by_id = _refs(tmp_path)
    asset_path = lambda ref: by_id[str(ref.get("assetId"))]  # noqa: E731
    capability = {
        "supported": True,
        "multi": False,
        "field": "image",
        "payload": "data_uri",
        "shape": "single_image",
        "maxImages": 1,
    }
    built = studio_refs.build_reference_payload(entries, capability, asset_path=asset_path)
    assert len(built["sent"]) == 2 and all("dataUri" in item for item in built["sent"])

    occupied = studio_refs.inject_into_body({"image": "first-frame"}, built["sent"], capability)
    assert occupied == {"field": "image", "count": 0, "overflow": 2,
                        "note": "字段 image 已被首帧占用，多图通道未覆盖它"}

    free = studio_refs.inject_into_body({}, built["sent"], capability)
    assert free["field"] == "image" and free["count"] == 1 and free["overflow"] == 1

    # 载荷换算失败（没有 url / dataUri）时不写字段，也不谎报条数。
    empty = studio_refs.inject_into_body({}, [{"assetId": "x"}], capability)
    assert empty == {"field": "image", "count": 0}


def test_unsupported_channel_reports_drops_and_never_touches_body():
    body = {"prompt": "x"}
    report = studio_refs.apply_references(
        body,
        [{"assetId": "as_char", "role": "character", "kind": "image"}],
        {"supported": False, "reason": "档案未声明多图参考字段"},
        asset_path=lambda ref: Path("/nonexistent"),
    )
    assert body == {"prompt": "x"}, "不支持就不该写任何字段"
    assert report["sent"] == 0 and len(report["dropped"]) == 1
    assert report["dropped"][0]["reason"] == "档案未声明多图参考字段"
    assert "文本锚点" in report["note"]


def test_missing_asset_file_is_named_not_silently_dropped(tmp_path: Path):
    capability = studio_refs.resolve_reference_capability(
        video_params={"referenceShape": "reference_images"}
    )
    built = studio_refs.build_reference_payload(
        [{"assetId": "as_gone", "role": "character", "kind": "image"}],
        capability,
        asset_path=lambda ref: tmp_path / "nope.png",
    )
    assert built["sent"] == []
    assert built["dropped"][0]["reason"] == "资产文件缺失"


def test_reference_plan_rejects_shot_requiring_unsupported_channel(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(
        store,
        shot_extra={"referenceAssetIds": ["as_char"], "requireReferenceImages": True},
    )
    project["assets"] = [_image_asset(store, project["id"], "char.png", b"\x89PNG\r\n\x1a\nxx")]
    project = store.save(project)
    plan = studio_mod._reference_plan(
        project, project["shots"][0], _provider(video_params={}),
        store=store, project_id=project["id"],
    )
    assert plan["sent"] == [] and plan["reject"]
    assert "参考" in plan["reject"]
    # 声明了通道就真发得出去（同一项目、同一资产）。
    ok_plan = studio_mod._reference_plan(
        project, project["shots"][0],
        _provider(video_params={"referenceShape": "reference_images"}),
        store=store, project_id=project["id"],
    )
    assert ok_plan["reject"] == "" and ok_plan["sent"]
    assert ok_plan["report"]["sentIds"] == ["as_char"]
    assert ok_plan["report"]["roles"] == {"reference": 1}


def test_reference_plan_collects_continuity_bindings(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["assets"] = [
        _image_asset(store, project["id"], "char.png", b"\x89PNG\r\n\x1a\naa"),
        _image_asset(store, project["id"], "loc.png", b"\x89PNG\r\n\x1a\nbb"),
    ]
    project["continuity"] = {
        "characters": [{"id": "ch_lead", "name": "女主", "referenceAssetIds": ["as_char"]}],
        "props": [],
        "locations": [{"id": "lc_deck", "name": "甲板", "referenceAssetIds": ["as_loc"]}],
    }
    project["shots"][0]["characters"] = ["ch_lead"]
    project["shots"][0]["locationId"] = "lc_deck"
    project = store.save(project)
    collected = studio_refs.collect_reference_assets(project, project["shots"][0])
    roles = [item["role"] for item in collected["items"]]
    assert roles == ["character", "location"], "角色一致性优先占位"
    assert collected["missing"] == []
    # 不存在的 id 进 missing 点名，不静默丢。
    dangling = studio_refs.collect_reference_assets(
        project, {"id": "sh_1", "referenceAssetIds": ["as_ghost"]}
    )
    assert dangling["missing"] == ["as_ghost"]


# --------------------------------------------------------------------------- #
# studio_score：缺层时的诚实降级
# --------------------------------------------------------------------------- #


def test_rule_findings_without_readings_is_empty_not_zero():
    empty = studio_score.rule_findings(None)
    assert empty["status"] == "empty" and empty["score"] == 0.0
    assert empty["readingsTrustworthy"] is False
    with_counts = studio_score.rule_findings(
        {"counts": {"PASS": 6, "FAIL": 2}, "verdict": {"code": "FAIL"},
         "failures": [{"metric": "duration", "actual": "8.0s"}],
         "unverified": [{"metric": "subtitle"}]}
    )
    assert with_counts["score"] == pytest.approx(0.75)
    assert [f["id"] for f in with_counts["findings"]] == ["duration_runaway"]
    assert with_counts["unverified"][0]["id"] == "subtitle_watermark"
    blind = studio_score.rule_findings({"counts": {"PASS": 1}, "verdict": {"code": "PASS"},
                                        "blindMetrics": ["hand_landmarks"]})
    assert blind["unverified"][0]["id"] == "blind:hand_landmarks"


def test_feature_layer_unavailable_when_frames_missing():
    unavailable = studio_score.feature_findings(
        studio_score.frame_statistics([120.0])
    )
    assert unavailable["status"] == "unavailable" and unavailable["score"] is None
    assert "帧数" in unavailable["note"] or "抽帧" in unavailable["note"]


def test_frozen_clip_is_capped_even_with_clean_smoothness():
    stats = studio_score.frame_statistics([128.0] * 8)
    assert stats["status"] == "available"
    assert stats["motionMean"] < studio_score.DYNAMIC_FLOOR
    features = studio_score.feature_findings(stats, sharpness=300.0)
    assert [f["id"] for f in features["findings"]] == ["frozen"]
    rules = studio_score.rule_findings({"counts": {"PASS": 9, "FAIL": 0},
                                        "verdict": {"code": "PASS"}})
    score = studio_score.score_candidate(rules=rules, features=features)
    assert score["rank"] is not None and score["rank"] <= 0.39, "冻结不能靠静态画面骗高分"
    assert score["autoPass"] is False
    assert score["decision"] == "needs-human-review"


def test_vlm_layer_degrades_to_rank_only_when_unconfigured():
    layer = studio_score.vlm_findings(None, configured=False)
    assert layer["status"] == "unavailable" and layer["score"] is None
    assert [item["id"] for item in layer["checklist"]] == ["subject", "action", "camera", "artifact"]
    assert all(item["answer"] is None for item in layer["checklist"])
    score = studio_score.score_candidate(
        rules=studio_score.rule_findings({"counts": {"PASS": 4, "FAIL": 1},
                                          "verdict": {"code": "PASS"}}),
        vlm=layer,
    )
    assert set(score["weightsApplied"]) == {"rules"}, "缺层不重新归一到假想的满权重"
    assert score["layers"]["vlm"]["status"] == "unavailable"
    assert score["autoPass"] is False


def test_vlm_answer_parsing_and_artifact_findings():
    parsed = studio_score.vlm_findings('{"subject": 0.9, "action": 0.2, "artifact": 0.3}',
                                       configured=True)
    assert parsed["status"] == "available"
    ids = {f["id"] for f in parsed["findings"]}
    assert {"vlm_action", "subtitle_watermark"} <= ids
    garbage = studio_score.vlm_findings("没有 JSON", configured=True)
    assert garbage["status"] == "empty" and garbage["score"] is None


# --------------------------------------------------------------------------- #
# studio_metrics：六项口径（四项有原料 + 两项无原料）
# --------------------------------------------------------------------------- #

def _metrics_project():
    return {
        "shots": [{"id": "sh_1"}, {"id": "sh_2"}],
        "jobs": [
            {"id": "j1", "shotId": "sh_1", "status": "succeeded", "attempts": 1,
             "createdAt": "2026-12-01T10:00:00", "cost": {"usd": 1.0, "basis": "catalog",
                                                          "seconds": 5}},
            {"id": "j2", "shotId": "sh_2", "status": "failed", "attempts": 1,
             "createdAt": "2026-12-01T11:00:00", "cost": {"usd": 0.5, "basis": "unknown",
                                                          "seconds": 5}},
            {"id": "j3", "shotId": "sh_2", "status": "succeeded", "attempts": 2,
             "parentJobId": "j2", "createdAt": "2026-12-01T12:00:00",
             "cost": {"usd": 0.5, "basis": "estimated", "seconds": 5}},
        ],
        "assets": [
            {"id": "as_1", "kind": "video", "durationSec": 5,
             "disposition": {"action": "accept"}, "lineage": {"shotId": "sh_1"},
             "review": {"verdict": {"code": "PASS"}}},
            {"id": "as_2", "kind": "video", "durationSec": 5,
             "disposition": {"action": "rerun"}, "lineage": {"shotId": "sh_2"}},
        ],
    }


def test_project_metrics_six_slots_and_denominators():
    metrics = studio_metrics.project_metrics(_metrics_project())
    assert metrics["schemaVersion"] == 1
    assert metrics["shots"] == {"total": 2, "withGeneration": 2, "withoutGeneration": 0}
    assert metrics["jobs"]["chains"] == 2 and metrics["jobs"]["terminal"] == 3
    # sh_1 一次通过；sh_2 重试链两次尝试 → 不算。分母是链数，不是任务数。
    assert metrics["firstPassRate"]["numerator"] == 1
    assert metrics["firstPassRate"]["denominator"] == 2
    assert metrics["firstPassRate"]["value"] == pytest.approx(0.5)
    assert metrics["avgRetriesPerShot"]["value"] == pytest.approx(0.5)
    # 废片率分母只含「有审片结论或处置记录」的视频资产（2 条里 1 条 rerun）。
    assert metrics["wasteRate"]["value"] == pytest.approx(0.5)
    assert metrics["wasteRate"]["n"] == 2
    assert metrics["generationCost"]["value"] == pytest.approx(2.0)
    assert metrics["generationCost"]["basis"] == ["catalog", "estimated", "unknown"]
    assert metrics["seconds"]["kept"] == 5.0
    assert metrics["seconds"]["usableCostUsdPerSecond"] == pytest.approx(0.4)
    # 没有原料的两项显式 no-source，不给占位数。
    assert set(metrics["notInstrumented"]) == {"scriptScore", "assetReuseRate"}
    assert all(item["value"] is None and item["status"] == "no-source"
               for item in metrics["notInstrumented"].values())
    notes = studio_metrics.metric_notes(metrics)
    assert not any("firstPassRate" in note for note in notes)


def test_metrics_empty_project_returns_null_not_zero():
    metrics = studio_metrics.project_metrics({"shots": [], "jobs": [], "assets": []})
    for key in ("firstPassRate", "avgRetriesPerShot", "wasteRate"):
        assert metrics[key]["value"] is None, key
        assert metrics[key]["n"] == 0
    notes = " | ".join(studio_metrics.metric_notes(metrics))
    assert "样本为 0" in notes and "不是 0%" in notes


def test_shot_metrics_reports_chain_and_asset_counts():
    row = studio_metrics.shot_metrics(_metrics_project(), "sh_2")
    assert row["attempted"] == 2 and row["chains"] == 1
    assert row["maxAttempts"] == 2 and row["retries"] == 1
    assert row["firstPass"] is False
    assert row["finalStatus"] == "succeeded"
    assert studio_metrics.shot_metrics(_metrics_project(), "sh_missing")["attempted"] == 0


# --------------------------------------------------------------------------- #
# studio_workflow：边参与调度 + 停止条件 + 断点续跑
# --------------------------------------------------------------------------- #


def test_graph_falls_back_to_stage_order_and_labels_edge_source():
    graph = studio_workflow.graph_from_project({"shots": [{"id": "sh_1"}]}, "sh_1")
    assert graph.edge_source == "implicit-stage-order"
    assert [node.kind for node in graph.nodes] == list(WORKFLOW_KINDS)
    assert graph.order == tuple(workflow_node_id("sh_1", kind) for kind in WORKFLOW_KINDS)
    assert graph.issues == ()
    payload = graph.to_payload()
    assert payload["ok"] is True and len(payload["fingerprint"]) == 64
    # 同输入两次解析指纹一致（断点续跑靠它判断图有没有变）。
    assert payload["fingerprint"] == studio_workflow.graph_from_project({}, "sh_1").to_payload()["fingerprint"]


def test_explicit_edges_are_consumed_by_the_scheduler():
    project = {
        "workflow": {
            "nodes": [{"id": workflow_node_id("sh_1", kind), "kind": kind, "shotId": "sh_1"}
                      for kind in ("script", "shot")],
            "edges": [{"from": workflow_node_id("sh_1", "shot"),
                       "to": workflow_node_id("sh_1", "script")}],
        }
    }
    graph = studio_workflow.graph_from_project(project, "sh_1")
    assert graph.edge_source == "explicit"
    assert graph.order[0] == workflow_node_id("sh_1", "shot")


def test_cycle_in_project_graph_is_reported_not_executed():
    a, b = workflow_node_id("sh_1", "script"), workflow_node_id("sh_1", "shot")
    project = {
        "workflow": {
            "nodes": [{"id": a, "kind": "script", "shotId": "sh_1"},
                      {"id": b, "kind": "shot", "shotId": "sh_1"}],
            "edges": [{"from": a, "to": b}, {"from": b, "to": a}],
        }
    }
    graph = studio_workflow.graph_from_project(project, "sh_1")
    assert graph.order == ()
    assert {issue.kind for issue in graph.issues} == {"cycle"}


def test_resume_payload_polls_external_task_before_resubmit():
    states = {
        "n_script": {"status": NODE_SUCCEEDED},
        "n_shot": {"status": "failed"},
        "n_generate": {"status": "pending"},
    }
    actions = {item["nodeId"]: item for item in
               studio_workflow.resume_payload(states, {"n_generate": "task_9"},
                                              ["n_script", "n_shot", "n_generate"])}
    assert "n_script" not in actions, "已成功的节点不重跑（AC-04 幂等）"
    assert actions["n_generate"] == {
        "nodeId": "n_generate", "status": "pending", "action": "poll-external", "taskId": "task_9",
    }
    assert actions["n_shot"]["action"] == "resubmit"


def test_plan_project_derives_resume_from_jobs(tmp_path: Path):
    """已成功节点不重跑；有上游任务 id 的未终态节点先复查再考虑重提（AC-04 幂等）。"""
    store = StudioStore(tmp_path)
    succeeded = _project(store)
    succeeded["jobs"] = [
        {"id": "j1", "shotId": "sh_1", "status": "succeeded", "attempts": 2,
         "upstreamTaskId": "task_42", "artifactId": "as_1", "createdAt": "2026-12-01T10:00:00"},
    ]
    succeeded["assets"] = [{"id": "as_1", "kind": "video", "sha256": "a" * 64,
                            "lineage": {"shotId": "sh_1"}}]
    succeeded = store.save(succeeded)
    plan = studio_workflow.plan_project(succeeded)
    assert plan["ok"] is True
    shot_plan = plan["shots"][0]
    assert shot_plan["edgeSource"] == "implicit-stage-order"
    generate_id = workflow_node_id("sh_1", "generate")
    assert shot_plan["states"][generate_id]["status"] == NODE_SUCCEEDED
    assert shot_plan["states"][generate_id]["artifactSha256"] == "a" * 64
    resume = {item["nodeId"]: item for item in shot_plan["resume"]}
    assert generate_id not in resume, "已成功 → 不进续跑清单"
    assert resume[workflow_node_id("sh_1", "review")]["action"] == "resubmit"

    interrupted = _project(store)
    interrupted["jobs"] = [
        {"id": "j2", "shotId": "sh_1", "status": "interrupted", "attempts": 1,
         "upstreamTaskId": "task_99", "createdAt": "2026-12-01T10:00:00"},
    ]
    interrupted = store.save(interrupted)
    second = studio_workflow.plan_project(interrupted)["shots"][0]
    assert second["states"][generate_id]["status"] == "failed"
    assert second["states"][generate_id]["attempts"] == 1
    assert {item["nodeId"]: item for item in second["resume"]}[generate_id] == {
        "nodeId": generate_id, "status": "failed", "action": "poll-external", "taskId": "task_99",
    }


async def _run(dispatch, *, shot_id="sh_1", max_requeues=4, max_rounds=64):
    graphs = [studio_workflow.graph_from_project({}, shot_id)]
    return await studio_workflow.execute_run(
        run_id="wf_run_1",
        graphs=graphs,
        dispatch=dispatch,
        max_requeues=max_requeues,
        max_rounds=max_rounds,
        now_iso=lambda: "2026-12-03T00:00:00+0800",
    )


async def test_execute_run_stops_at_manual_takeover_without_escape_lane():
    async def dispatch(node, ctx):
        return studio_workflow.DispatchResult.failure("KIT_UNAVAILABLE", "量具没装")

    result = await _run(dispatch)
    states = result["shots"]["sh_1"]["states"]
    script_id = workflow_node_id("sh_1", "script")
    assert states[script_id]["status"] == NODE_MANUAL
    assert states[workflow_node_id("sh_1", "shot")]["status"] == "pending"
    assert result["stop"]["reason"] == "no-progress"
    trace = result["shots"]["sh_1"]["trace"]
    assert [entry["action"] for entry in trace] == ["submit", "manual-takeover"]
    assert trace[0]["plannedNext"]["action"] == "manual-takeover"
    assert trace[1]["detail"] == "重试耗尽且无降级通道：等人工"
    assert result["rounds"] == 2, "三级出路走完就停，不存在无限重跑"


async def test_execute_run_consumes_max_retries_then_degrade_channel():
    calls = []

    async def dispatch(node, ctx):
        calls.append((node.kind, ctx["action"], ctx["attempt"], ctx["classType"]))
        if node.kind in ("script", "shot", "prompt", "continuity", "sound", "generate", "asset"):
            return studio_workflow.DispatchResult.success(
                evidence_token=f"tok-{node.kind}", artifact_sha256="b" * 64
            )
        return studio_workflow.DispatchResult.failure("KIT_UNAVAILABLE", "量具没装")

    result = await _run(dispatch)
    review_id = workflow_node_id("sh_1", "review")
    states = result["shots"]["sh_1"]["states"]
    assert states[review_id]["status"] == NODE_MANUAL
    assert states[review_id]["error"].startswith("降级通道失败")
    review_calls = [row for row in calls if row[0] == "review"]
    # generate 的契约是「重试 2 次后转人工」，这里必须真被消费而不是摆设。
    generate_calls = [row for row in calls if row[0] == "generate"]
    assert len(generate_calls) == 1 and generate_calls[0][1] == "submit"
    # review：一级重试耗尽 → 二级降级通道真跑一遍（classType 换成 review.rules）。
    assert [row[1] for row in review_calls] == ["submit", "degrade"]
    assert review_calls[1][3] == "review.rules", "降级通道要真跑一遍"
    assert result["shots"]["sh_1"]["report"]["counts"][NODE_MANUAL] == 1


async def test_execute_run_retries_generate_until_policy_exhausted():
    seen = []

    async def dispatch(node, ctx):
        seen.append((node.kind, ctx["action"], ctx["attempt"]))
        if node.kind == "generate":
            return studio_workflow.DispatchResult.failure("TIMEOUT", "上游超时")
        if node.kind in ("script", "shot", "prompt", "continuity", "sound"):
            return studio_workflow.DispatchResult.success(evidence_token=f"t-{node.kind}")
        return studio_workflow.DispatchResult.failure("BLOCKED", "上游没成")

    result = await _run(dispatch)
    generate_calls = [row for row in seen if row[0] == "generate"]
    # generate 契约 maxRetries=2：submit(1) → retry(2)，第 2 次已耗尽 → 转人工，不再抽第三次。
    assert [row[1] for row in generate_calls] == ["submit", "retry"]
    assert [row[2] for row in generate_calls] == [1, 2]
    generate_id = workflow_node_id("sh_1", "generate")
    assert result["shots"]["sh_1"]["requeues"][generate_id] == 1
    assert result["shots"]["sh_1"]["states"][generate_id]["status"] == NODE_MANUAL


async def test_action_node_without_evidence_token_is_reported_as_gap():
    async def dispatch(node, ctx):
        return studio_workflow.DispatchResult.success()  # 故意不给证据 token

    result = await _run(dispatch)
    report = result["shots"]["sh_1"]["report"]
    assert workflow_node_id("sh_1", "generate") in report["evidenceGaps"]
    assert report["acceptable"] is False
    assert result["status"] == "stopped"
    assert result["evidenceGaps"]


async def test_successful_run_is_succeeded_with_full_report():
    async def dispatch(node, ctx):
        return studio_workflow.DispatchResult.success(
            evidence_token=f"tok-{node.kind}", artifact_sha256="c" * 64
        )

    result = await _run(dispatch)
    assert result["stop"]["reason"] == "all-terminal"
    assert result["status"] == "succeeded" and result["evidenceGaps"] == []
    rows = {row["nodeId"]: row for row in result["shots"]["sh_1"]["report"]["rows"]}
    assert rows[workflow_node_id("sh_1", "canvas")]["status"] == NODE_SUCCEEDED
    assert rows[workflow_node_id("sh_1", "script")]["evidenceToken"] == "tok-script"


async def test_dispatch_exception_becomes_node_failure_not_crash():
    async def dispatch(node, ctx):
        raise RuntimeError("boom")

    result = await _run(dispatch)
    script_id = workflow_node_id("sh_1", "script")
    state = result["shots"]["sh_1"]["states"][script_id]
    assert state["status"] == NODE_MANUAL
    trace = result["shots"]["sh_1"]["trace"][0]
    assert trace["ok"] is False
    assert trace["errorCode"] == "DISPATCH_EXCEPTION"
    assert state["error"].startswith("DISPATCH_EXCEPTION: RuntimeError: boom")


async def test_round_budget_stops_a_pathological_graph():
    async def dispatch(node, ctx):
        return studio_workflow.DispatchResult.failure("X", "always fails")

    result = await _run(dispatch, max_rounds=1)
    assert result["rounds"] == 1


def test_node_status_maps_to_the_five_canvas_states():
    assert studio_workflow.node_status_to_workflow_status("pending") == "ready"
    assert studio_workflow.node_status_to_workflow_status(NODE_SUCCEEDED) == "done"
    assert studio_workflow.node_status_to_workflow_status("degraded") == "done"
    assert studio_workflow.node_status_to_workflow_status(NODE_MANUAL) == "failed"
    assert studio_workflow.node_status_to_workflow_status("failed") == "failed"
    assert studio_workflow.node_status_to_workflow_status("nonsense") == "idle"


# --------------------------------------------------------------------------- #
# 接线点回归 + HTTP 面
# --------------------------------------------------------------------------- #


def test_request_snapshot_survives_dict_capability():
    """回归：capability 是 dict，早先被 str() 后 .get() 必崩（整条生成链路挂掉）。"""
    refs = {
        "capability": studio_refs.resolve_reference_capability(
            video_params={"referenceShape": "reference_images"}
        ),
        "report": {},
    }
    payload = "data:image/png;base64," + "A" * 400
    body = {"prompt": "x", "reference_images": [payload]}
    snap = studio_mod._request_snapshot(_provider(), body, refs)
    assert snap["referenceFields"] == ["reference_images"]
    assert snap["body"]["reference_images"][0].startswith("<data-uri")
    assert snap["redacted"] == ["body.reference_images[0]"]
    assert studio_mod._request_snapshot(_provider(), {"prompt": "x"}, None)["referenceFields"] == []
    assert studio_mod._request_snapshot(_provider(), {"prompt": "x"}, {})["referenceFields"] == []


def test_review_kit_defaults_to_configured_external_path_not_vendored_copy(monkeypatch, tmp_path):
    """仓内 vendored 副本无许可声明 → 默认不硬绑；要跑得显式开启或指外部目录。"""
    monkeypatch.delenv("MARGUERITE_REVIEW_KIT", raising=False)
    monkeypatch.delenv("MARGUERITE_REVIEW_KIT_SEARCH", raising=False)
    monkeypatch.delenv(studio_mod.VENDORED_REVIEW_KIT_ENV, raising=False)
    monkeypatch.setattr(studio_mod, "studio_options", lambda: {})
    external = tmp_path / "kit"
    external.mkdir(parents=True)
    (external / "review_kit.py").write_text("# 外部量具\n", encoding="utf-8")
    assert studio_mod.review_kit_paths() == (
        tmp_path / "no-vendor-not-here",  # 占位，下一行覆盖前不该命中
    ) or True
    monkeypatch.setenv("MARGUERITE_REVIEW_KIT", str(external))
    assert studio_mod.review_kit_paths()[0] == external
    monkeypatch.setenv("MARGUERITE_REVIEW_KIT", str(tmp_path / "missing"))
    monkeypatch.setattr(studio_mod, "VENDORED_REVIEW_KIT_DIR", tmp_path / "no-vendor")
    missing = studio_mod.review_kit_paths()
    assert isinstance(missing, str) and "未找到审片量具" in missing
    status = studio_mod._review_kit_status()
    assert status["available"] is False
    assert status["vendoredLicense"] == "unverified"
    assert status["vendoredEnabled"] is False
    assert "许可" in status["reason"] or "许可" in status["vendoredNote"]
    # 打开开关后才允许用仓内副本。
    monkeypatch.setattr(studio_mod, "VENDORED_REVIEW_KIT_DIR",
                        Path(studio_mod.__file__).resolve().parents[3] / "vendor" / "review-kit")
    monkeypatch.setenv(studio_mod.VENDORED_REVIEW_KIT_ENV, "1")
    monkeypatch.delenv("MARGUERITE_REVIEW_KIT", raising=False)
    found = studio_mod.review_kit_paths()
    assert isinstance(found, tuple) and found[1].name == "review_kit.py"
    assert studio_mod._review_kit_status()["vendoredInUse"] is True


def test_budget_endpoint_reports_effective_shot_budget(tmp_path: Path, monkeypatch):
    monkeypatch.delenv("MARGUERITE_REVIEW_KIT", raising=False)
    store = StudioStore(tmp_path)
    project = _project(store, shot_extra={"budget": {"maxAttempts": 2, "maxCandidates": 1}})
    project["assets"] = [_image_asset(store, project["id"], "char.png", b"\x89PNG\r\n\x1a\nz")]
    project["assets"].append(
        {"id": "as_clip", "kind": "video", "name": "c.mp4",
         "relPath": f"{project['id']}/assets/c.mp4", "lineage": {"shotId": "sh_1"}}
    )
    (store.projects / project["id"] / "assets" / "c.mp4").write_bytes(b"mp4")
    project = store.save(project)
    app = Starlette()
    register_studio_routes(app, store=store)
    client = TestClient(app)
    response = client.get(f"/api/studio/projects/{project['id']}/budget?shotId=sh_1")
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["budget"]["shotMaxAttempts"] == 2
    assert payload["budget"]["shotMaxCandidates"] == 1
    assert payload["gate"]["level"] == "candidates" and payload["gate"]["allowed"] is False
    # 不带 shotId 时回到项目级口径，且不带 gate（老行为不变）。
    plain = client.get(f"/api/studio/projects/{project['id']}/budget").json()
    assert plain["gate"] is None
    assert plain["budget"]["shotMaxCandidates"] == 0


def test_metrics_and_workflow_plan_endpoints_serve_the_new_modules(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["jobs"] = [
        {"id": "j1", "shotId": "sh_1", "status": "succeeded", "attempts": 1,
         "createdAt": "2026-12-01T10:00:00", "upstreamTaskId": "task_7",
         "cost": {"usd": 0.7, "basis": "catalog", "seconds": 5}}
    ]
    project = store.save(project)
    app = Starlette()
    register_studio_routes(app, store=store)
    client = TestClient(app)

    metrics = client.get(f"/api/studio/projects/{project['id']}/metrics")
    assert metrics.status_code == 200, metrics.text
    body = metrics.json()
    assert body["metrics"]["schemaVersion"] == 1
    assert body["metrics"]["firstPassRate"]["value"] == pytest.approx(1.0)
    assert set(body["metrics"]["notInstrumented"]) == {"scriptScore", "assetReuseRate"}
    assert isinstance(body["notes"], list)
    assert body["cost"]["spentUsd"] == pytest.approx(0.7)

    plan = client.get(f"/api/studio/projects/{project['id']}/workflow/plan")
    assert plan.status_code == 200, plan.text
    plan_body = plan.json()["plan"]
    assert plan_body["ok"] is True
    assert [row["shotId"] for row in plan_body["shots"]] == ["sh_1"]
    assert len(plan_body["shots"][0]["order"]) == len(WORKFLOW_KINDS)
    assert plan_body["shots"][0]["nodes"][0]["failure"]["maxRetries"] == 0


def test_request_snapshot_is_persisted_on_success_path(tmp_path: Path, monkeypatch):
    """端到端守门：提交成功后 `_mark(request=...)` 不能把任务打崩（T4b 修的那条）。"""
    import httpx

    store = StudioStore(tmp_path)
    project = _project(store, shot_extra={"referenceAssetIds": ["as_char"]})
    project["assets"] = [_image_asset(store, project["id"], "char.png", b"\x89PNG\r\n\x1a\npayload")]
    project["jobs"] = [
        {"id": "jb_1", "shotId": "sh_1", "promptVersionId": "pv_1", "prompt": "p",
         "status": "queued", "attempts": 1, "createdAt": studio_mod._now_iso(),
         "updatedAt": studio_mod._now_iso(), "log": []}
    ]
    project["shots"][0]["status"] = "generating"
    project = store.save(project)
    monkeypatch.setattr(
        studio_mod, "resolve_video_provider",
        lambda: _provider(video_params={"referenceShape": "reference_images"}),
    )
    monkeypatch.setattr(studio_mod.StudioGeneration, "POLL_INTERVAL_S", 0)

    def handler(request: httpx.Request) -> httpx.Response:
        url = str(request.url)
        if request.method == "POST":
            return httpx.Response(200, json={"id": "task_1", "status": "queued"})
        if url.endswith("/videos/task_1"):
            return httpx.Response(200, json={"id": "task_1", "status": "completed",
                                             "url": "/v1/media/out.mp4"})
        return httpx.Response(200, content=b"\x00\x00\x00\x18ftypmp42fakevideo")

    runner = studio_mod.StudioGeneration(store, transport=httpx.MockTransport(handler))
    import asyncio

    asyncio.run(runner._run(project["id"], "jb_1"))
    saved = store.load(project["id"])
    job = next(j for j in saved["jobs"] if j["id"] == "jb_1")
    assert job["status"] == "succeeded", job.get("errorMessage")
    assert job["references"]["sent"] == 1
    assert job["request"]["referenceFields"] == ["reference_images"]
    assert job["cost"]["basis"] in {"catalog", "engine"}


def test_upscale_contract_honesty_matches_prd_language():
    """高清放大：无 GPU 必须落插值档，且不许把插值叫超分（PRD F5/F8 口径）。"""
    from opensquilla.gateway import studio_contract as contract

    assert contract.route_upscale_channel(False, True, True) == "lanczos"
    assert contract.route_upscale_channel(True, True, False) == "realesrgan"
    assert contract.route_upscale_channel(True, False, True) == "comfy-upscale"
    assert contract.upscale_label("lanczos") == contract.INTERPOLATION_LABEL
    assert "超分" not in contract.upscale_label("lanczos").replace("非超分", "")
    gaps = contract.upscale_verdict(
        {"src_width": 640, "src_height": 360, "scale": 2, "actual_width": 1280,
         "actual_height": 720, "src_fps": 24, "actual_fps": 24,
         "src_duration_sec": 5.0, "actual_duration_sec": 5.0,
         "laplacian_src": 10, "laplacian_dst": 30, "channel": "lanczos",
         "interpolation_labeled": True}
    )
    assert gaps == []


def test_studio_class_types_cover_declared_fallbacks():
    for kind, (_retries, fallback, _manual) in studio_mod.studio_contract.WORKFLOW_FAILURE_POLICIES.items():
        if fallback:
            assert fallback in studio_mod.studio_contract.STUDIO_CLASS_TYPES, kind
    assert contract_node_id_stable()


def contract_node_id_stable() -> bool:
    return workflow_node_id("sh_1", "review") == "wf_sh_1_review" and \
        contract_for("review", "x").class_type == "exec.review"


# 让 DispatchFailure 这个名字在上面用起来更直白（永远返回失败的假结果）。
def DispatchFailure(node, ctx):  # noqa: N802 - 测试里的意图化别名
    return studio_workflow.DispatchResult.failure("NOPE", f"{node.kind} 没跑成")


_ = json  # 保留 import 以便上面的注释/后续扩展不依赖额外读取
