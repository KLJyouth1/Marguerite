"""定价截图摄入流程测试（pytest，不调真实模型）。

用假适配器 / 假 registry 注入 extract_pricing；审计日志用
guardian-butler/staging 的真实 AuditLog（哈希链可校验），
若该路径不在本机则退化为同接口的内存假日志（仅记录调用）。
"""

from __future__ import annotations

import importlib
import json
import os
import sys
import tempfile
import types
from types import SimpleNamespace

import pytest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "app"))

from guardian import pricing_ingest as pi  # noqa: E402

# 引擎 PriceCard（若引擎文件已就位，用于互通测试；不在则只测本模块校验）。
try:
    from pricing.price_cards import PriceCard as _PriceCard
except Exception:  # noqa: BLE001
    _PriceCard = None

# -- 真实 AuditLog（staging） ----------------------------------------------
_STAGING_GUARDIAN = os.path.expanduser(
    "~/workspace/guardian-butler/staging/server/app/guardian")


def _load_real_audit_log():
    """把 staging 的 guardian 包以 guardian_staging 之名加载，只取 audit。"""
    init = os.path.join(_STAGING_GUARDIAN, "__init__.py")
    if not os.path.exists(init):
        return None
    pkg = types.ModuleType("guardian_staging")
    pkg.__path__ = [_STAGING_GUARDIAN]
    sys.modules.setdefault("guardian_staging", pkg)
    audit_mod = importlib.import_module("guardian_staging.audit")
    return audit_mod.AuditLog


_REAL_AUDIT_LOG = _load_real_audit_log()


class _FakeAuditLog:
    """同接口内存假日志（staging 不在时才用；只记调用，不做哈希链）。"""

    def __init__(self):
        self.events = []

    def append(self, *, run_id, actor, action, target, result,
               reason_code=None, approver=None, task_id=None):
        event = SimpleNamespace(
            run_id=run_id, actor=actor, action=action, target=target,
            result=result, reason_code=reason_code, approver=approver,
            task_id=task_id)
        self.events.append(event)
        return event

    def list(self, **kwargs):
        return list(self.events)

    def verify(self):
        return True, None

    def close(self):
        pass


@pytest.fixture()
def audit_log(tmp_path):
    if _REAL_AUDIT_LOG is not None:
        log = _REAL_AUDIT_LOG(str(tmp_path / "audit.sqlite"))
        yield log
        log.close()
    else:
        yield _FakeAuditLog()


@pytest.fixture()
def store():
    return pi.PricingCardStore()


@pytest.fixture()
def shot(store):
    return pi.store_screenshot(
        {"screenshot_id": "shot-001",
         "file_ref": "screenshots/deepseek-pricing-2026-11-30.png",
         "source": "noah"},
        store=store)


FLASH_CARD = {
    "provider": "deepseek",
    "model": "deepseek-flash",
    "currency": "USD",
    "input_miss": {"peak": 0.30, "offpeak": 0.15},
    "input_hit": {"peak": 0.006, "offpeak": 0.003},
    "output": {"peak": 1.20, "offpeak": 0.60},
    "source": "DeepSeek 官方定价页",
}


def make_model(capable=True):
    model = SimpleNamespace(
        id="deepseek-flash", provider_id="deepseek",
        model_name="deepseek-chat")
    model.check_needs = (lambda needs: []) if capable \
        else (lambda needs: ["vision", "json_mode"])
    return model


def make_registry(model=None):
    provider = SimpleNamespace(id="deepseek", display_name="DeepSeek")
    registry = SimpleNamespace(providers={"deepseek": provider})
    registry.model_for_role = lambda role: model
    return registry


class FakeAdapter:
    """假适配器：call() 只返回预设文本，不发网络请求。"""

    def __init__(self, text="", refusal=None, exc=None):
        self.text = text
        self.refusal = refusal
        self.exc = exc
        self.calls = []

    def call(self, request):
        self.calls.append(request)
        if self.exc is not None:
            raise self.exc
        return SimpleNamespace(text=self.text, refusal=self.refusal,
                               is_empty_completion=not self.text.strip())


def fake_factory(adapter):
    return lambda provider, model: adapter


# -- 1. 截图登记 -------------------------------------------------------------
def test_store_screenshot_ok(store):
    record = pi.store_screenshot(
        {"screenshot_id": "s1", "file_ref": "/tmp/price.png"}, store=store)
    assert record["screenshot_id"] == "s1"
    assert record["source"] == "noah"
    assert record["received_at"]
    assert store.get_screenshot("s1")["file_ref"] == "/tmp/price.png"


def test_store_screenshot_rejects_embedded_image(store):
    with pytest.raises(ValueError, match="data:"):
        pi.store_screenshot(
            {"screenshot_id": "s2", "file_ref": "data:image/png;base64,xxxx"},
            store=store)


def test_store_screenshot_rejects_secret_keys(store):
    with pytest.raises(ValueError, match="api_key"):
        pi.store_screenshot(
            {"screenshot_id": "s3", "file_ref": "/tmp/p.png",
             "api_key": "sk-xxx"},
            store=store)


def test_store_screenshot_missing_fields(store):
    with pytest.raises(ValueError):
        pi.store_screenshot({"file_ref": "/tmp/p.png"}, store=store)
    with pytest.raises(ValueError):
        pi.store_screenshot({"screenshot_id": "s4"}, store=store)


def test_store_screenshot_duplicate_refused(store):
    pi.store_screenshot({"screenshot_id": "s5", "file_ref": "/tmp/a.png"},
                        store=store)
    with pytest.raises(ValueError, match="已登记"):
        pi.store_screenshot({"screenshot_id": "s5", "file_ref": "/tmp/b.png"},
                            store=store)


# -- 2. 视觉提取 -------------------------------------------------------------
def test_extract_no_model_configured_returns_pending(store, shot):
    result = pi.extract_pricing(make_registry(model=None),
                                screenshot_id="shot-001", store=store)
    assert result["status"] == "pending_model_config"
    assert "待模型配置" in result["reason"]


def test_extract_model_without_vision_returns_pending(store, shot):
    result = pi.extract_pricing(make_registry(make_model(capable=False)),
                                screenshot_id="shot-001", store=store)
    assert result["status"] == "pending_model_config"
    assert "vision" in result["reason"]


def test_extract_unknown_screenshot(store):
    result = pi.extract_pricing(make_registry(make_model()),
                                screenshot_id="no-such-shot", store=store)
    assert result["status"] == "extract_failed"


def test_extract_success_with_fake_adapter(store, shot):
    adapter = FakeAdapter(text=json.dumps(FLASH_CARD))
    result = pi.extract_pricing(
        make_registry(make_model()), screenshot_id="shot-001", store=store,
        adapter_factory=fake_factory(adapter))
    assert result["status"] == "ok"
    assert result["candidate"]["provider"] == "deepseek"
    assert result["candidate"]["output"] == {"peak": 1.20, "offpeak": 0.60}
    assert result["screenshot_id"] == "shot-001"


def test_extract_fills_missing_input_hit(store, shot):
    card = {k: v for k, v in FLASH_CARD.items() if k != "input_hit"}
    adapter = FakeAdapter(text=json.dumps(card))
    result = pi.extract_pricing(
        make_registry(make_model()), screenshot_id="shot-001", store=store,
        adapter_factory=fake_factory(adapter))
    assert result["status"] == "ok"
    assert result["candidate"]["input_hit"] == result["candidate"]["input_miss"]


def test_extract_non_json_not_fabricated(store, shot):
    adapter = FakeAdapter(text="这张图里大概是三毛钱吧，我猜的")
    result = pi.extract_pricing(
        make_registry(make_model()), screenshot_id="shot-001", store=store,
        adapter_factory=fake_factory(adapter))
    assert result["status"] == "extract_failed"
    assert "非 JSON" in result["reason"]


def test_extract_missing_field_not_fabricated(store, shot):
    card = {"provider": "deepseek", "model": "deepseek-flash",
            "input_miss": 0.30}  # 缺 output
    adapter = FakeAdapter(text=json.dumps(card))
    result = pi.extract_pricing(
        make_registry(make_model()), screenshot_id="shot-001", store=store,
        adapter_factory=fake_factory(adapter))
    assert result["status"] == "extract_failed"
    assert "output" in result["reason"]


def test_extract_refusal_not_fabricated(store, shot):
    adapter = FakeAdapter(text="",
                          refusal=SimpleNamespace(message="上游内容策略拒答"))
    result = pi.extract_pricing(
        make_registry(make_model()), screenshot_id="shot-001", store=store,
        adapter_factory=fake_factory(adapter))
    assert result["status"] == "extract_failed"
    assert "拒答" in result["reason"]


def test_extract_unconfigured_adapter_returns_pending(store, shot):
    adapter = FakeAdapter(exc=ValueError("未配置凭证引用：模型待配置"))
    result = pi.extract_pricing(
        make_registry(make_model()), screenshot_id="shot-001", store=store,
        adapter_factory=fake_factory(adapter))
    assert result["status"] == "pending_model_config"


def test_extract_markdown_fence_json_ok(store, shot):
    adapter = FakeAdapter(text="```json\n" + json.dumps(FLASH_CARD) + "\n```")
    result = pi.extract_pricing(
        make_registry(make_model()), screenshot_id="shot-001", store=store,
        adapter_factory=fake_factory(adapter))
    assert result["status"] == "ok"


# -- 3. 校验 ------------------------------------------------------------------
def test_validate_ok_flat_and_peak():
    assert pi.validate_card({"provider": "deepseek", "model": "m",
                             "input_miss": 0.30, "output": 1.20})[0] is True
    assert pi.validate_card(FLASH_CARD)[0] is True


@pytest.mark.parametrize("candidate,needle", [
    ({"model": "m", "input_miss": 0.3, "output": 1.2}, "provider"),
    ({"provider": "p", "model": "m", "input_miss": 0.3}, "output"),
    ({"provider": "p", "model": "m", "input_miss": 0, "output": 1.2},
     "须 > 0"),
    ({"provider": "p", "model": "m", "input_miss": -1, "output": 1.2},
     "须 > 0"),
    ({"provider": "p", "model": "m", "input_miss": {"peak": 0.3},
      "output": 1.2}, "offpeak"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "currency": "USDD"}, "currency"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "currency": "CNY"}, "fx"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "currency": "CNY", "fx": 0}, "fx"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "peak_windows": [{"weekdays": [0, 1, 2, 3, 4], "start": "25:00",
                        "end": "04:00"}]}, "HH:MM"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "peak_windows": [{"weekdays": [0, 1, 2, 3, 4], "start": "04:00",
                        "end": "01:00"}]}, "跨午夜"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "peak_windows": [{"start": "01:00", "end": "04:00"}]}, "weekdays"),
    ({"provider": "p", "model": "m", "input_miss": {"peak": 0.3, "offpeak": 0.15},
      "output": 1.2}, "同为 flat 或同为峰谷"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "version": "x"}, "version"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "holidays": ["2026-02-30"]}, "holidays"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "effective_from": "2026-05-01", "effective_to": "2026-04-01"},
     "effective_from"),
    ({"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
      "unit": "per_token"}, "unit"),
])
def test_validate_rejects_illegal_candidates(candidate, needle):
    ok, errors = pi.validate_card(candidate)
    assert ok is False
    assert any(needle in err for err in errors), errors


def test_validate_non_usd_with_fx_ok():
    ok, errors = pi.validate_card(
        {"provider": "p", "model": "m", "input_miss": 2.1, "output": 8.4,
         "currency": "CNY", "fx": 7.0})
    assert ok is True, errors


def test_validate_accepts_lowercase_currency_and_version_forms():
    ok, _ = pi.validate_card(
        {"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
         "currency": "usd"})
    assert ok is True
    card = pi.normalize_card(
        {"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
         "currency": "usd", "version": 2})
    assert card["currency"] == "USD"
    assert card["version"] == "v2"
    assert pi.normalize_card(dict(FLASH_CARD, version="V3"))["version"] == "v3"


def test_normalize_days_strings_to_weekday_ints():
    card = pi.normalize_card(
        {"provider": "p", "model": "m", "input_miss": 0.3, "output": 1.2,
         "peak_windows": [{"days": ["Mon", "Tue", "Wed", "Thu", "Fri"],
                           "start": "01:00", "end": "04:00",
                           "timezone": "UTC"}]})
    assert card["peak_windows"] == [
        {"weekdays": [0, 1, 2, 3, 4], "start": "01:00", "end": "04:00"}]
    assert card["peak_timezone"] == "UTC"


def test_engine_flash_card_validates_and_roundtrips():
    """引擎自己的 deepseek-flash-v1.json 须能通过本模块校验；规范化后
    须能直接交给引擎 PriceCard.from_dict（互通）。"""
    path = os.path.join(os.path.dirname(__file__), "..", "app", "pricing",
                        "cards", "deepseek-flash-v1.json")
    with open(path, encoding="utf-8") as fh:
        engine_card = json.load(fh)
    ok, errors = pi.validate_card(engine_card)
    assert ok is True, errors
    normalized = pi.normalize_card(engine_card)
    assert normalized["version"] == "v1"
    assert pi.diff_cards(engine_card, engine_card) == []
    if _PriceCard is not None:
        loaded = _PriceCard.from_dict(normalized)
        assert loaded.provider == "deepseek"
        assert loaded.model == "deepseek-flash"
        assert loaded.version == "v1"
        assert loaded.reference_price("in_miss") == 0.30
        assert loaded.has_peak_offpeak is True


# -- 4. diff ------------------------------------------------------------------
def test_diff_new_model():
    diff = pi.diff_cards(None, FLASH_CARD)
    assert len(diff) == 1 and diff[0]["kind"] == "new_model"


def test_diff_no_change():
    assert pi.diff_cards(FLASH_CARD, dict(FLASH_CARD)) == []


def test_diff_price_change():
    new = dict(FLASH_CARD)
    new["output"] = {"peak": 1.50, "offpeak": 0.75}
    diff = pi.diff_cards(FLASH_CARD, new)
    assert [d for d in diff if d["kind"] == "price_changed"
            and d["field"] == "output"]
    assert "1.20" in diff[0]["message"] or "1.5" in diff[0]["message"]


def test_diff_peak_rule_and_effective_change():
    new = dict(FLASH_CARD)
    new["peak_windows"] = [{"weekdays": [0, 1, 2, 3, 4],
                            "start": "01:00", "end": "04:00"}]
    new["effective_from"] = "2026-12-01"
    diff = pi.diff_cards(FLASH_CARD, new)
    kinds = {d["kind"] for d in diff}
    assert "peak_rule_changed" in kinds
    assert "effective_changed" in kinds


# -- 5. 提案与影响预估 ---------------------------------------------------------
def test_build_proposal_flash_impact_matches_calculator():
    """与 pricing-calculator.py 的数对上：最坏 6.16 / 混合峰时 13.85 / 期望 19.03。"""
    proposal = pi.build_proposal(FLASH_CARD, pi.diff_cards(None, FLASH_CARD))
    assert proposal["status"] == "pending_approval"
    impact = proposal["impact"]
    assert impact["worst_profit_cny"] == pytest.approx(6.16, abs=0.02)
    assert impact["blended_peak_profit_cny"] == pytest.approx(13.85, abs=0.05)
    assert impact["expected_profit_cny"] == pytest.approx(19.03, abs=0.05)
    assert impact["warning"] is False
    assert impact["anchor_usd_per_credit"] == 0.0024


def test_build_proposal_warns_when_worst_profit_below_floor():
    card = dict(FLASH_CARD)
    card["currency"] = "EUR"
    card["fx"] = 7.50  # 汇率 7.50 时锚最坏利润 40-(0.0024*7.5*2000+0.24)=3.76
    proposal = pi.build_proposal(card, pi.diff_cards(None, card))
    assert proposal["warning"] is True
    assert proposal["warning_message"] is not None
    assert "5.00" in proposal["warning_message"]
    assert proposal["impact"]["worst_profit_cny"] == pytest.approx(3.76, abs=0.02)


def test_build_proposal_invalid_candidate():
    proposal = pi.build_proposal({"provider": "p"}, [])
    assert proposal["status"] == "invalid"
    assert proposal["errors"]


# -- 6. 批准与激活 -------------------------------------------------------------
def test_approve_non_noah_denied(store, audit_log):
    proposal = pi.build_proposal(FLASH_CARD, pi.diff_cards(None, FLASH_CARD),
                                 store=store)
    result = pi.approve_and_activate(proposal, approver="admin",
                                     audit_log=audit_log, store=store)
    assert result["status"] == "denied"
    assert store.active_card("deepseek", "deepseek-flash") is None
    assert proposal["status"] == "pending_approval"
    events = audit_log.list()
    assert any(e.action == "pricing.proposal_approved"
               and e.result == "denied" for e in events)


def test_approve_noah_activates_versioned_and_keeps_old(store, audit_log):
    proposal = pi.build_proposal(FLASH_CARD, pi.diff_cards(None, FLASH_CARD),
                                 store=store, audit_log=audit_log)
    result = pi.approve_and_activate(proposal, approver="noah",
                                     audit_log=audit_log, store=store)
    assert result["status"] == "activated"
    assert result["version"] == "v1"
    assert result["previous_version"] is None
    assert store.active_card("deepseek", "deepseek-flash")["version"] == "v1"

    # 第二版：旧版保留，版本号 +1
    card2 = dict(FLASH_CARD)
    card2["output"] = {"peak": 1.50, "offpeak": 0.75}
    proposal2 = pi.ingest_manual_json(json.dumps(card2), store=store,
                                      audit_log=audit_log)
    assert proposal2["status"] == "pending_approval"
    result2 = pi.approve_and_activate(proposal2, approver="noah",
                                      audit_log=audit_log, store=store)
    assert result2["status"] == "activated"
    assert result2["version"] == "v2"
    assert result2["previous_version"] == "v1"
    history = store.history("deepseek", "deepseek-flash")
    assert len(history) == 2
    assert history[0]["version"] == "v1"
    assert history[0]["output"] == {"peak": 1.20, "offpeak": 0.60}
    assert history[1]["version"] == "v2"
    assert store.active_card("deepseek", "deepseek-flash")["version"] == "v2"


def test_approve_twice_is_idempotent(store, audit_log):
    proposal = pi.build_proposal(FLASH_CARD, pi.diff_cards(None, FLASH_CARD),
                                 store=store)
    first = pi.approve_and_activate(proposal, approver="noah",
                                    audit_log=audit_log, store=store)
    assert first["status"] == "activated"
    second = pi.approve_and_activate(proposal, approver="noah",
                                     audit_log=audit_log, store=store)
    assert second["status"] == "already_active"
    assert len(store.history("deepseek", "deepseek-flash")) == 1


# -- 7. 手动 JSON 全流程 ---------------------------------------------------------
def test_manual_json_full_flow(store, audit_log):
    proposal = pi.ingest_manual_json(json.dumps(FLASH_CARD), store=store,
                                     audit_log=audit_log)
    assert proposal["status"] == "pending_approval"
    assert proposal["diff"][0]["kind"] == "new_model"
    assert proposal["candidate"]["input_hit"] == {"peak": 0.006,
                                                  "offpeak": 0.003}
    result = pi.approve_and_activate(proposal, approver="noah",
                                     audit_log=audit_log, store=store)
    assert result["status"] == "activated"
    assert result["card"]["version"] == "v1"
    assert result["card"]["effective_from"]
    actions = [e.action for e in audit_log.list()]
    assert "pricing.proposal_generated" in actions
    assert "pricing.proposal_approved" in actions
    assert "pricing.card_activated" in actions
    if hasattr(audit_log, "verify"):
        ok, broken = audit_log.verify()
        assert ok is True, f"审计哈希链断裂于 {broken}"


def test_manual_json_invalid_rejected(store):
    result = pi.ingest_manual_json('{"provider": "p"}', store=store)
    assert result["status"] == "invalid"
    assert result["errors"]
    result2 = pi.ingest_manual_json('{not json', store=store)
    assert result2["status"] == "invalid"


def test_manual_json_accepts_dict_too(store):
    proposal = pi.ingest_manual_json(dict(FLASH_CARD), store=store)
    assert proposal["status"] == "pending_approval"


# -- 8. 技能定义 ---------------------------------------------------------------
def test_skill_json_valid():
    skill_path = os.path.join(os.path.dirname(__file__), "..", "app",
                              "guardian", "pricing_skill.json")
    with open(skill_path, encoding="utf-8") as fh:
        skill = json.load(fh)
    assert skill["name"] == "guardian-pricing-ingest"
    assert skill["description"]
    assert skill["path"]
    assert skill["permissions"]["auto_activate"] is False
    assert skill["permissions"]["requires_approver"] == "noah"
    assert skill["permissions"]["risk_tier"] == "external"
    schema = skill["price_card_schema"]
    for field in ("provider", "model", "input_miss", "output"):
        assert field in schema["required"]
    anchors = skill["pricing_anchors_readonly"]
    assert anchors["anchor_usd_per_credit"] == 0.0024
    assert anchors["pack_price_cny"] == 40.0
    assert anchors["profit_floor_per_pack_cny"] == 5.0
