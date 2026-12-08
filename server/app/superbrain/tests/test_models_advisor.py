"""超脑自定义模型接口 + 顾问模式的隔离桩测试。

运行方式（仓库侧，无需真实模型、真实凭据、真实网络）::

    # 推荐：在完整树里跑（见 staging/run-tests.sh）。
    # 直接在 staging 半截树里跑会失败：pytest 收集阶段按包路径导入父包，
    # 而 staging 里只有 superbrain、没有 guardian——这是 staging 的局部
    # 性，不是代码问题。在仓库里（server/app/guardian 真实存在）从
    # server/ 目录跑即可：
    cd server && python -m pytest app/superbrain/tests/test_models_advisor.py

本文件自带测试替身搭建：``setup_module`` 先看当前进程是否已处在
完整树里（``app.guardian`` 与 ``app.superbrain`` 都能导入）；若不在，
就在 ``/tmp`` 下搭一个临时包树（``app/guardian/{contract,registry}.py``
取自 2026-11-30 审计快照的本地副本；``app/auth.py`` 与
``app/gateway/secrets.py`` 为测试替身——``seal`` 只做
``TEST-SEAL:<sha256>``，绝不是真实加密，生产代码路径不受影响），
再把本路三个模块拷进去导入。

测试替身说明：

- 模型调用全部是桩函数（返回固定文本 + 固定用量），不发任何网络请求；
- 凭据全部是假值（``TEST-KEY-…``），只用于断言“明文永不落地”；
- FastAPI 侧用 ``TestClient`` 跑真实路由，但 ``require_admin`` 与
  ``seal`` 均为上述替身。
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

import pytest

SNAPSHOT_GUARDIAN = Path.home() / (
    "workspace/marguerite-audit-2026-11-30/.fetch/server/app/guardian"
)
STAGING_SUPERBRAIN = Path(__file__).resolve().parents[1]  # .../superbrain/

FAKE_KEY = "TEST-KEY-0000-fake-only-for-tests"


def _test_seal(plaintext: str) -> str:
    """测试替身密封器：可逆性为零的假密封，仅用于测试。"""
    digest = hashlib.sha256(plaintext.encode("utf-8")).hexdigest()
    return f"TEST-SEAL:{digest[:32]}"


def setup_module() -> None:
    """若当前进程已在完整树里（仓库跑法），直接用；否则搭临时包树。

    只影响本次测试进程。临时树里的 guardian 文件取自审计快照副本，
    superbrain 文件取自 staging（与待推送内容同一份）。
    """
    try:
        import app.guardian.contract  # noqa: F401
        import app.superbrain.models  # noqa: F401
        return  # 已在完整树里，不再另搭
    except ImportError:
        pass
    tmp = Path(tempfile.mkdtemp(prefix="sb-test-"))
    app_dir = tmp / "app"
    (app_dir / "guardian").mkdir(parents=True)
    (app_dir / "superbrain").mkdir()
    (app_dir / "gateway").mkdir()
    for name in ("contract.py", "registry.py"):
        shutil.copy(SNAPSHOT_GUARDIAN / name, app_dir / "guardian" / name)
    for name in ("models.py", "advisor.py", "models_api.py"):
        shutil.copy(STAGING_SUPERBRAIN / name, app_dir / "superbrain" / name)
    (app_dir / "auth.py").write_text(
        "def require_admin():\n"
        '    """测试替身：恒返回一个管理员身份。"""\n'
        '    return {"admin_user_id": "test-admin"}\n',
        encoding="utf-8",
    )
    (app_dir / "gateway" / "secrets.py").write_text(
        "import hashlib\n\n"
        "def seal(plaintext: str) -> str:\n"
        '    """测试替身密封器：TEST-SEAL:<sha256 前 32 位>，非真实加密。"""\n'
        "    return 'TEST-SEAL:' + hashlib.sha256(plaintext.encode()).hexdigest()[:32]\n",
        encoding="utf-8",
    )
    sys.path.insert(0, str(tmp))
    # 让后续导入拿到临时树里的模块（避免命中其他同名包）。
    for mod in [m for m in list(sys.modules) if m == "app" or m.startswith("app.")]:
        del sys.modules[mod]


@pytest.fixture
def mods():
    from app.superbrain import advisor as advisor_mod
    from app.superbrain import models as models_mod
    from app.superbrain import models_api as api_mod
    return models_mod, advisor_mod, api_mod


@pytest.fixture
def store(mods):
    models_mod, _, _ = mods
    return models_mod.CustomModelStore()


def _config(models_mod, model_id="cheap-main", **overrides):
    kwargs = {
        "id": model_id,
        "name": "主力便宜模型",
        "provider": "deepseek",
        "base_url": "https://api.example.test/v1",
        "model_name": "deepseek-chat",
        "purpose_tags": ["general"],
        "credential_kind": "vault",
        "credential_ref": f"vault://superbrain/models/{model_id}/api-key",
    }
    kwargs.update(overrides)
    return models_mod.CustomModelConfig(**kwargs)


def _stub_call(text, *, input_tokens=10, output_tokens=20):
    def _call(model_id, messages):
        return {
            "text": text,
            "usage": {"input_tokens": input_tokens, "output_tokens": output_tokens},
        }
    return _call


# ---------------------------------------------------------------------------
# 模型注册与切换
# ---------------------------------------------------------------------------


def test_register_and_switch_records_audit(mods, store):
    models_mod, _, _ = mods
    store.register(_config(models_mod), credential_secret=FAKE_KEY,
                   sealer=_test_seal, actor="test-admin")
    store.register(
        _config(models_mod, model_id="advisor-pro", name="顾问高级模型",
                provider="anthropic", model_name="claude-opus-4-6",
                purpose_tags=["review"]),
        credential_secret=FAKE_KEY, sealer=_test_seal, actor="test-admin",
    )
    store.set_active("cheap-main", actor="test-admin")
    assert store.get_active().id == "cheap-main"
    store.set_active("advisor-pro", actor="test-admin")
    assert store.get_active().id == "advisor-pro"
    actions = [e.action for e in store.audit_events]
    assert actions.count("superbrain.model.switch") == 2
    assert "superbrain.model.create" in actions
    # 切换审计事件里只有模型 id，没有任何密钥值。
    assert FAKE_KEY not in json.dumps([e.__dict__ for e in store.audit_events])


def test_duplicate_register_rejected(mods, store):
    models_mod, _, _ = mods
    store.register(_config(models_mod), credential_secret=FAKE_KEY,
                   sealer=_test_seal)
    with pytest.raises(models_mod.DuplicateModelError):
        store.register(_config(models_mod), credential_secret=FAKE_KEY,
                       sealer=_test_seal)


def test_vault_credential_sealed_never_plaintext(mods, store):
    models_mod, _, _ = mods
    cfg = store.register(_config(models_mod), credential_secret=FAKE_KEY,
                         sealer=_test_seal)
    assert cfg.sealed_credential.startswith("TEST-SEAL:")
    assert cfg.sealed_credential != FAKE_KEY
    blob = json.dumps(cfg.public_dict(), ensure_ascii=False)
    assert FAKE_KEY not in blob
    assert cfg.sealed_credential not in blob
    assert "TEST-SEAL" not in blob  # 公开形态连密封串都不出
    snapshot = json.dumps(store.to_snapshot(), ensure_ascii=False)
    assert FAKE_KEY not in snapshot  # 快照含密封串，但绝不含明文
    assert "••••" in cfg.display_credential_ref()  # 掩码展示


def test_sealer_missing_raises_and_not_stored(mods, store):
    models_mod, _, _ = mods
    with pytest.raises(models_mod.SealerUnavailableError):
        store.register(_config(models_mod), credential_secret=FAKE_KEY,
                       sealer=None)
    assert "cheap-main" not in store.models  # 密封失败时不落库


def test_env_and_none_kinds_reject_secret(mods, store):
    models_mod, _, _ = mods
    env_cfg = _config(
        models_mod, model_id="env-model", credential_kind="env",
        credential_ref="DEEPSEEK_API_KEY",
    )
    with pytest.raises(ValueError):
        store.register(env_cfg, credential_secret=FAKE_KEY, sealer=_test_seal)
    store.register(env_cfg)  # 不传密钥即可
    assert store.get("env-model").display_credential_ref() == "环境变量 DEEPSEEK_API_KEY"

    local_cfg = _config(
        models_mod, model_id="local-fara", name="本地模型",
        provider="local-vllm", base_url="http://127.0.0.1:5000",
        model_name="microsoft/Fara-7B", credential_kind="none",
        credential_ref="",
    )
    store.register(local_cfg)
    assert store.get("local-fara").display_credential_ref() == "无需凭据"


def test_delete_active_model_refused(mods, store):
    models_mod, _, _ = mods
    store.register(_config(models_mod), credential_secret=FAKE_KEY,
                   sealer=_test_seal)
    store.set_active("cheap-main", actor="test-admin")
    with pytest.raises(models_mod.ActiveModelInUseError):
        store.remove("cheap-main", actor="test-admin")


def test_guardian_mapping_keeps_unknown_capabilities(mods, store):
    models_mod, _, _ = mods
    cfg = _config(models_mod)
    provider = cfg.to_provider_record()
    model = cfg.to_model_record()
    assert provider.base_url == "https://api.example.test/v1"
    assert provider.credential_ref.startswith("vault://")
    assert model.model_name == "deepseek-chat"
    # 新模型默认“未知能力”（与 registry.py 口径一致）。
    assert model.capabilities.flags.vision is None
    assert model.capabilities.flags.tool_use is None
    assert model.capabilities.is_stale() is True


# ---------------------------------------------------------------------------
# 月度预算
# ---------------------------------------------------------------------------


def test_budget_blocks_over_limit_and_alerts(mods, store):
    models_mod, _, _ = mods
    store.register(_config(models_mod, monthly_call_limit=2),
                   credential_secret=FAKE_KEY, sealer=_test_seal)
    store.record_usage("cheap-main", input_tokens=5, output_tokens=5)
    store.record_usage("cheap-main", input_tokens=5, output_tokens=5)
    with pytest.raises(models_mod.BudgetExceededError):
        store.check_budget("cheap-main")
    status = store.budget_status("cheap-main")
    assert status["calls"]["used"] == 2
    assert status["calls"]["remaining"] == 0
    assert status["calls"]["exceeded"] is True
    assert any(a["kind"] == "budget_exceeded" for a in store.alerts)
    assert any(e.action == "superbrain.model.budget_exceeded"
               and e.result == "denied" for e in store.audit_events)


def test_budget_warning_at_80_percent(mods, store):
    models_mod, _, _ = mods
    store.register(_config(models_mod, monthly_call_limit=10),
                   credential_secret=FAKE_KEY, sealer=_test_seal)
    for _ in range(8):
        receipt = store.record_usage("cheap-main")
    assert receipt.budget_warning is True  # 80% 预警，仍放行
    assert any(a["kind"] == "budget_warning" for a in store.alerts)


def test_monthly_rollover_resets_counters(mods, store):
    models_mod, _, _ = mods
    cfg = store.register(_config(models_mod, monthly_call_limit=2),
                         credential_secret=FAKE_KEY, sealer=_test_seal)
    store.record_usage("cheap-main")
    store.record_usage("cheap-main")
    cfg.budget_period = "2001-01"  # 拨到过去的月份
    store.check_budget("cheap-main")  # 跨月自动清零，不再拒绝
    assert store.budget_status("cheap-main")["calls"]["used"] == 0


# ---------------------------------------------------------------------------
# 顾问模式（桩模型）
# ---------------------------------------------------------------------------


def _advisor_setup(mods, store, *, advisor_limit=100):
    models_mod, advisor_mod, _ = mods
    store.register(_config(models_mod), credential_secret=FAKE_KEY,
                   sealer=_test_seal)
    store.register(
        _config(models_mod, model_id="advisor-pro", name="顾问高级模型",
                provider="anthropic", model_name="claude-opus-4-6",
                purpose_tags=["review"], monthly_call_limit=advisor_limit),
        credential_secret=FAKE_KEY, sealer=_test_seal,
    )
    config = advisor_mod.AdvisorConfig(
        primary_model_id="cheap-main", advisor_model_id="advisor-pro")
    return advisor_mod.AdvisorFlow(store, config)


def test_advisor_agree_amend_reject(mods, store):
    _, advisor_mod, _ = mods
    flow = _advisor_setup(mods, store)
    cases = [
        ('{"verdict": "agree", "reason": "方案可行"}', advisor_mod.AdvisorVerdict.AGREE),
        ('{"verdict": "amend", "reason": "第三步须加回滚"}', advisor_mod.AdvisorVerdict.AMEND),
        ('{"verdict": "reject", "reason": "成本估算错误"}', advisor_mod.AdvisorVerdict.REJECT),
    ]
    for text, expected in cases:
        review = flow.review(
            task_type="high_risk", draft="草稿：迁移数据库",
            advisor_call=_stub_call(text), actor="test-admin",
        )
        assert review.advisor_invoked is True
        assert review.verdict == expected
        assert review.usage_advisor is not None
        assert review.usage_advisor.role == "advisor"
        assert review.usage_advisor.model_id == "advisor-pro"


def test_advisor_unparsed_never_defaults_to_agree(mods, store):
    _, advisor_mod, _ = mods
    flow = _advisor_setup(mods, store)
    review = flow.review(
        task_type="high_cost", draft="草稿",
        advisor_call=_stub_call("嗯，我看看……这个嘛，再想想。"),
        actor="test-admin",
    )
    assert review.verdict == advisor_mod.AdvisorVerdict.UNPARSED
    assert review.final_decision is None  # 须人工终裁


def test_advisor_not_invoked_for_general_task(mods, store):
    _, advisor_mod, _ = mods
    flow = _advisor_setup(mods, store)
    calls = []
    def _counting_call(model_id, messages):
        calls.append(model_id)
        return {"text": '{"verdict": "agree", "reason": "ok"}',
                "usage": {"input_tokens": 1, "output_tokens": 1}}
    review = flow.review(
        task_type="general", draft="日常草稿",
        advisor_call=_counting_call, actor="test-admin",
    )
    assert review.advisor_invoked is False
    assert calls == []  # 一般任务不双跑，不烧顾问的钱
    assert review.usage_advisor is None


def test_advisor_budget_exceeded_skips_advisor(mods, store):
    _, advisor_mod, _ = mods
    flow = _advisor_setup(mods, store, advisor_limit=1)
    store.record_usage("advisor-pro", role="advisor")  # 先把顾问预算用完
    review = flow.review(
        task_type="high_risk", draft="草稿",
        advisor_call=_stub_call('{"verdict": "agree", "reason": "ok"}'),
        actor="test-admin",
    )
    assert review.advisor_invoked is False
    assert review.skip_reason == "budget_exceeded"
    assert "预算" in review.advisor_reason


def test_advisor_primary_draft_then_review_and_decide(mods, store):
    _, advisor_mod, _ = mods
    flow = _advisor_setup(mods, store)
    review = flow.review(
        task_type="high_risk", prompt="给一个迁移方案",
        primary_call=_stub_call("草稿：先备份再迁移"),
        advisor_call=_stub_call('{"verdict": "amend", "reason": "加回滚步骤"}'),
        actor="test-admin",
    )
    assert review.draft == "草稿：先备份再迁移"
    assert review.usage_primary is not None
    assert review.usage_primary.role == "primary"
    decided = flow.decide(review.review_id, decision="accept_advisor",
                          decided_by="test-admin", note="按顾问意见加回滚")
    assert decided.final_decision == "accept_advisor"
    assert decided.decided_by == "test-admin"
    with pytest.raises(ValueError):  # 不可重复终裁
        flow.decide(review.review_id, decision="accept_draft",
                    decided_by="test-admin")


def test_advisor_primary_empty_completion_skips_review(mods, store):
    _, advisor_mod, _ = mods
    flow = _advisor_setup(mods, store)
    review = flow.review(
        task_type="high_risk", prompt="给方案",
        primary_call=_stub_call("   "),
        advisor_call=_stub_call('{"verdict": "agree", "reason": "ok"}'),
        actor="test-admin",
    )
    assert review.advisor_invoked is False
    assert review.skip_reason == "primary_empty_completion"


# ---------------------------------------------------------------------------
# API（TestClient，真实路由 + 替身 auth/seal/caller）
# ---------------------------------------------------------------------------


@pytest.fixture
def client(mods):
    from fastapi import FastAPI
    from fastapi.testclient import TestClient
    models_mod, _, api_mod = mods
    app = FastAPI()
    app.state.superbrain_model_store = models_mod.CustomModelStore()
    app.state.superbrain_sealer = _test_seal
    app.include_router(api_mod.router)
    return TestClient(app, raise_server_exceptions=False)


def _create_via_api(client, model_id="cheap-main", **overrides):
    payload = {
        "id": model_id,
        "name": "主力便宜模型",
        "provider": "deepseek",
        "base_url": "https://api.example.test/v1",
        "model_name": "deepseek-chat",
        "credential_kind": "vault",
        "credential_secret": FAKE_KEY,
    }
    payload.update(overrides)
    return client.post("/api/superbrain/models", json=payload)


def test_api_crud_activate_budget_no_secrets_leak(client):
    resp = _create_via_api(client)
    assert resp.status_code == 201, resp.text
    body = resp.json()
    assert body["credential_ref"].startswith("••••")  # 掩码
    assert FAKE_KEY not in resp.text
    assert "TEST-SEAL" not in resp.text

    resp = client.get("/api/superbrain/models")
    assert resp.status_code == 200
    assert [m["id"] for m in resp.json()] == ["cheap-main"]

    resp = client.post("/api/superbrain/models/cheap-main/activate")
    assert resp.status_code == 200
    resp = client.get("/api/superbrain/models/active")
    assert resp.json()["id"] == "cheap-main"

    resp = client.get("/api/superbrain/models/cheap-main/budget")
    assert resp.status_code == 200
    assert resp.json()["calls"]["limit"] is None  # 默认 0 = 无上限
    assert resp.json()["calls"]["unlimited"] is True
    assert resp.json()["calls"]["used"] == 0

    resp = client.delete("/api/superbrain/models/cheap-main")
    assert resp.status_code == 409  # 生效模型不许直接删
    assert resp.json()["detail"]["code"] == "MODEL_ACTIVE"


def test_api_limit_zero_means_unlimited(client):
    # 默认 0 = 无上限（Noah 2026-12-08 定）：不传上限与显式传 0 都应为 unlimited。
    resp = _create_via_api(client, "no-limit-default")
    assert resp.status_code == 201, resp.text
    assert resp.json()["monthly_call_limit"] is None
    resp = _create_via_api(client, "no-limit-zero", monthly_call_limit=0)
    assert resp.status_code == 201, resp.text
    assert resp.json()["monthly_call_limit"] is None
    # PATCH 0 同样改为无上限：先给一个有限上限，再改回 0。
    resp = client.patch("/api/superbrain/models/no-limit-default",
                        json={"monthly_call_limit": 5})
    assert resp.status_code == 200, resp.text
    assert resp.json()["monthly_call_limit"] == 5
    resp = client.patch("/api/superbrain/models/no-limit-default",
                        json={"monthly_call_limit": 0})
    assert resp.status_code == 200, resp.text
    assert resp.json()["monthly_call_limit"] is None
    resp = client.get("/api/superbrain/models/no-limit-default/budget")
    assert resp.status_code == 200
    assert resp.json()["calls"]["limit"] is None
    assert resp.json()["calls"]["unlimited"] is True


def test_api_advisor_flow_with_stub_caller(client):
    _create_via_api(client, "cheap-main")
    _create_via_api(
        client, "advisor-pro", name="顾问高级模型", provider="anthropic",
        model_name="claude-opus-4-6",
    )
    # 未配顾问模式时审阅端点报 404，不伪造结果。
    resp = client.post("/api/superbrain/models/advisor/review",
                       json={"task_type": "high_risk", "draft": "草稿"})
    assert resp.status_code == 404

    # 未注入真实模型调用时报 501（诚实失败）。
    resp = client.put("/api/superbrain/models/advisor/config",
                      json={"primary_model_id": "cheap-main",
                            "advisor_model_id": "advisor-pro"})
    assert resp.status_code == 200, resp.text
    resp = client.post("/api/superbrain/models/advisor/review",
                       json={"task_type": "high_risk", "draft": "草稿"})
    assert resp.status_code == 501
    assert resp.json()["detail"]["code"] == "ADVISOR_CALL_NOT_WIRED"
    # 注入桩调用后走通的完整流程见 test_api_advisor_review_with_caller。


def test_api_advisor_review_with_caller(mods):
    from fastapi import FastAPI
    from fastapi.testclient import TestClient
    models_mod, _, api_mod = mods
    app = FastAPI()
    app.state.superbrain_model_store = models_mod.CustomModelStore()
    app.state.superbrain_sealer = _test_seal
    app.state.superbrain_model_caller = _stub_call(
        '{"verdict": "amend", "reason": "加回滚步骤"}')
    app.include_router(api_mod.router)
    client = TestClient(app, raise_server_exceptions=False)

    _create_via_api(client, "cheap-main")
    _create_via_api(client, "advisor-pro", name="顾问高级模型",
                    provider="anthropic", model_name="claude-opus-4-6")
    resp = client.put("/api/superbrain/models/advisor/config",
                      json={"primary_model_id": "cheap-main",
                            "advisor_model_id": "advisor-pro"})
    assert resp.status_code == 200, resp.text
    resp = client.post("/api/superbrain/models/advisor/review",
                       json={"task_type": "high_risk", "draft": "草稿：迁移数据库"})
    assert resp.status_code == 201, resp.text
    review = resp.json()
    assert review["verdict"] == "amend"
    assert review["advisor_invoked"] is True
    assert review["usage_advisor"]["model_id"] == "advisor-pro"
    assert review["final_decision"] is None

    resp = client.post(
        f"/api/superbrain/models/advisor/review/{review['review_id']}/decide",
        json={"decision": "accept_advisor", "note": "按顾问意见加回滚"})
    assert resp.status_code == 200, resp.text
    assert resp.json()["final_decision"] == "accept_advisor"
    assert FAKE_KEY not in resp.text
