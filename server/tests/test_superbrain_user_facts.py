"""超脑用户版「产品事实块」边界测试（REQ-EXT-01）。

只钉三条最容易出错的规则：
1. 系统提示里必须有结构化事实块，且数值与官网真源文件逐项一致（不硬编码副本）；
2. 定价真源变更后，事实块与 /state 暴露的事实块版本号随之变化（不靠人工改提示词）；
3. 真源读不到时如实标注缺失、系统提示带「以官网为准」与可点入口，不编造数值。
"""
from __future__ import annotations

import json
import re
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from app.superbrain import user_api
from tests.test_admin_ops import _register

WEBSITE = Path(__file__).resolve().parents[2] / "website"
SOURCE_FILES = ("license-tiers.json", "campaigns.json", "download.html", "mcp.html")


@pytest.fixture
def user_dir(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """把用户版对话库指到 tmp，别写部署机目录。"""
    data = tmp_path / "superbrain-user"
    monkeypatch.setattr(user_api, "USER_DATA_DIR", data)
    monkeypatch.setattr(user_api, "USER_DB_PATH", data / "superbrain-user.db")
    return data


@pytest.fixture
def captured(monkeypatch: pytest.MonkeyPatch) -> dict:
    """接管模型调用：记录请求体，返回一句固定回复（不联网）。"""
    box: dict = {}

    class _Resp:
        status_code = 200

        def json(self):
            return {"choices": [{"message": {"content": "好的。\nACTIONS: []"}}]}

    def _fake_post(url, **kwargs):
        box["payload"] = kwargs.get("json")
        return _Resp()

    monkeypatch.setenv("DEEPSEEK_API_KEY", "test-key")
    monkeypatch.setattr(user_api.httpx, "post", _fake_post)
    return box


def _facts_of(box: dict) -> dict:
    """从系统提示里取出事实块：标题行之后、下一个空行之前的那一行 JSON。"""
    system = box["payload"]["messages"][0]["content"]
    marker = user_api.FACTS_BLOCK_TITLE + "：\n"
    start = system.index(marker) + len(marker)
    end = system.index("\n\n", start)
    return json.loads(system[start:end])


def test_chat_system_prompt_carries_facts_from_sources(
    client: TestClient, user_dir: Path, captured: dict
):
    _register(client, "facts-block@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "专业档多少钱？"})
    assert response.status_code == 200, response.text
    # 纯增量：既有三个字段形状不变，sources 是本次新增的第四个字段。
    assert set(response.json()) == {"reply", "actions", "sources", "at"}
    system = captured["payload"]["messages"][0]["content"]
    assert user_api.FACTS_BLOCK_TITLE in system
    facts = _facts_of(captured)

    # 定价：逐档与官网真源一致。
    source_tiers = json.loads((WEBSITE / "license-tiers.json").read_text(encoding="utf-8"))
    tiers = {item["id"]: item for item in facts["pricing"]["tiers"]}
    assert set(tiers) == {item["id"] for item in source_tiers}
    for item in source_tiers:
        assert tiers[item["id"]]["price"] == item["price"]
        assert tiers[item["id"]]["name"] == item["name"]
        assert tiers[item["id"]]["currency"] == item["currency"]
    source_campaigns = json.loads((WEBSITE / "campaigns.json").read_text(encoding="utf-8"))
    assert [item["id"] for item in facts["pricing"]["campaigns"]] == [
        item["id"] for item in source_campaigns
    ]

    # 下载页：版本、下载入口与校验清单地址都来自 download.html。
    download_html = (WEBSITE / "download.html").read_text(encoding="utf-8")
    assert facts["download"]["version"] in download_html
    assert facts["download"]["checksum_manifest"] in download_html
    assert facts["download"]["files"]
    for entry in facts["download"]["files"]:
        assert entry["href"] in download_html

    # MCP 接入：四步与 endpoint 都来自 mcp.html。
    mcp_html = (WEBSITE / "mcp.html").read_text(encoding="utf-8")
    assert [step["no"] for step in facts["mcp"]["steps"]] == ["01", "02", "03", "04"]
    assert facts["mcp"]["endpoint"] in mcp_html

    # 事实块版本号在 /state 暴露，且与本轮对话用的是同一份。
    state = client.get("/api/superbrain/user/state")
    assert state.status_code == 200, state.text
    assert state.json()["facts"]["version"] == facts["version"]
    assert state.json()["facts"]["version"].startswith(user_api.FACTS_VERSION_PREFIX)


def test_facts_follow_pricing_source_change(
    client: TestClient, user_dir: Path, captured: dict,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch,
):
    site = tmp_path / "site"
    site.mkdir()
    for name in SOURCE_FILES:
        (site / name).write_bytes((WEBSITE / name).read_bytes())
    monkeypatch.setattr(user_api, "_facts_root", lambda request: site)
    _register(client, "facts-change@example.invalid")

    client.post("/api/superbrain/user/chat", json={"message": "专业档多少钱？"})
    before = _facts_of(captured)
    price_before = next(
        item["price"] for item in before["pricing"]["tiers"] if item["id"] == "professional"
    )

    tiers = json.loads((site / "license-tiers.json").read_text(encoding="utf-8"))
    original = next(item["price"] for item in tiers if item["id"] == "professional")
    for item in tiers:
        if item["id"] == "professional":
            item["price"] = 88
    (site / "license-tiers.json").write_text(
        json.dumps(tiers, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    client.post("/api/superbrain/user/chat", json={"message": "专业档现在多少钱？"})
    after = _facts_of(captured)
    price_after = next(
        item["price"] for item in after["pricing"]["tiers"] if item["id"] == "professional"
    )
    assert price_before == original
    assert price_after == 88
    assert before["version"] != after["version"]
    state = client.get("/api/superbrain/user/state")
    assert state.status_code == 200, state.text
    assert state.json()["facts"]["version"] == after["version"]


def test_missing_sources_are_reported_not_invented(
    client: TestClient, user_dir: Path, captured: dict,
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch,
):
    empty = tmp_path / "empty-site"
    empty.mkdir()
    monkeypatch.setattr(user_api, "_facts_root", lambda request: empty)
    _register(client, "facts-missing@example.invalid")

    response = client.post("/api/superbrain/user/chat", json={"message": "专业档多少钱？"})
    assert response.status_code == 200, response.text
    system = captured["payload"]["messages"][0]["content"]
    facts = _facts_of(captured)
    assert facts["pricing"] is None
    assert facts["download"] is None
    assert facts["mcp"] is None
    assert {"pricing", "download", "mcp"} <= set(facts["missing"])

    # 不编造：真源读不到时，提示里不得出现任何价格字段或官网档位名。
    assert "price" not in json.dumps(facts, ensure_ascii=False)
    for tier in json.loads((WEBSITE / "license-tiers.json").read_text(encoding="utf-8")):
        assert tier["name"] not in system

    # 如实说明 + 可点入口。
    assert user_api.FACTS_FALLBACK_PHRASE in system
    for href in user_api.FACTS_OFFICIAL_ENTRIES.values():
        assert href in system

    state = client.get("/api/superbrain/user/state")
    assert state.status_code == 200, state.text
    assert {"pricing", "download", "mcp"} <= set(state.json()["facts"]["missing"])


# -- 负控：事实块来自构建器，不是硬编码副本 ----------------------------------------


def test_negative_control_facts_builder_break_flips_facts_assertions(
    client: TestClient, user_dir: Path, captured: dict, monkeypatch: pytest.MonkeyPatch
):
    """负控：把事实块构建器打成返回空块 → 「系统提示带真实事实」这条断言必须翻转。

    破坏点：``user_api._product_facts`` 换成只回空块（三个分段全 None）。
    期望翻转：正常路径里事实块逐项等于官网真源；破坏后一个数值都没有（价格、档位名
    一个都进不了系统提示），但提示仍如实要求「以官网为准」并给可点入口——
    证明事实来自构建器现读现算，而不是提示词里的硬编码副本。
    """
    _register(client, "facts-negative@example.invalid")
    empty = {
        "pricing": None, "download": None, "mcp": None,
        "missing": ["pricing", "download", "mcp"],
        "official_entries": dict(user_api.FACTS_OFFICIAL_ENTRIES),
        "source_files": [],
        "version": user_api.FACTS_VERSION_PREFIX + "0" * user_api.FACTS_VERSION_DIGEST_CHARS,
    }
    monkeypatch.setattr(user_api, "_product_facts", lambda root: empty)

    response = client.post("/api/superbrain/user/chat", json={"message": "专业档多少钱？"})
    assert response.status_code == 200, response.text
    system = captured["payload"]["messages"][0]["content"]
    facts = _facts_of(captured)

    # 翻转点一：不再有任何可引用的数值。
    assert facts["pricing"] is None
    assert facts["download"] is None
    assert facts["mcp"] is None
    assert "price" not in json.dumps(facts, ensure_ascii=False)
    for tier in json.loads((WEBSITE / "license-tiers.json").read_text(encoding="utf-8")):
        assert tier["name"] not in system

    # 翻转点二：助手无从引用事实时，提示仍要求如实回答「以官网为准」并给出官网页面入口。
    assert user_api.FACTS_FALLBACK_PHRASE in system
    for href in user_api.FACTS_OFFICIAL_ENTRIES.values():
        assert href in system

    # /state 读的是同一个构建器：版本号与缺失项跟着变。
    state = client.get("/api/superbrain/user/state")
    assert state.status_code == 200, state.text
    assert state.json()["facts"]["version"] == empty["version"]
    assert {"pricing", "download", "mcp"} <= set(state.json()["facts"]["missing"])


# -- 来源：按「这轮回答实际引用了哪些注入值」给出 --------------------------------


def _install_reply(monkeypatch: pytest.MonkeyPatch, content: str) -> None:
    """接管模型调用：不联网，返回指定回复。"""

    class _Resp:
        status_code = 200

        def json(self):
            return {"choices": [{"message": {"content": content}}]}

    monkeypatch.setenv("DEEPSEEK_API_KEY", "test-key")
    monkeypatch.setattr(user_api.httpx, "post", lambda url, **kwargs: _Resp())


def _real_price_and_version() -> tuple[str, str]:
    """从官网真源里直接读真实价格与版本号（不经过事实块构建器，避免自证）。"""
    tiers = json.loads((WEBSITE / "license-tiers.json").read_text(encoding="utf-8"))
    price = next(item["price"] for item in tiers if item["id"] == "professional")
    html = (WEBSITE / "download.html").read_text(encoding="utf-8")
    badge = re.search(r'<span>发布</span><span class="v2-badge">([^<]+)</span>', html)
    assert badge, "下载页里必须能读到发布版本号"
    return str(price), badge.group(1).strip()


def test_sources_follow_values_actually_cited(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """引用了事实块里的真实价格与真实版本 → sources 必须带 pricing 与 download。"""
    price, version = _real_price_and_version()
    _install_reply(monkeypatch, f"专业档 {price} 元/月；桌面端当前版本 {version}。")
    _register(client, "sources-cited@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "专业档多少钱？"})
    assert response.status_code == 200, response.text
    by_kind = {item["kind"]: item for item in response.json()["sources"]}
    assert {"pricing", "download"} <= set(by_kind), response.json()["sources"]
    assert by_kind["pricing"]["href"] == user_api.FACTS_OFFICIAL_ENTRIES["pricing"]
    assert price in by_kind["pricing"]["matched"]
    assert by_kind["download"]["href"] == user_api.FACTS_OFFICIAL_ENTRIES["download"]
    assert version in by_kind["download"]["matched"]
    # 这一轮没有引用任何账户值 → 不得声称账户来源。
    assert "account" not in by_kind


def test_sources_empty_when_price_is_fabricated(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """模型编造一个事实块里没有的价格 → sources 必须为空（不许挂来源）。"""
    tiers = json.loads((WEBSITE / "license-tiers.json").read_text(encoding="utf-8"))
    real_prices = {str(item["price"]) for item in tiers if item.get("price") is not None}
    fabricated = "88"
    assert fabricated not in real_prices, "夹具价格必须不在官网真源里"
    _install_reply(monkeypatch, f"专业版现在是 {fabricated} 元/月，价格很划算。")
    _register(client, "sources-fabricated@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "专业档现在多少钱？"})
    assert response.status_code == 200, response.text
    assert response.json()["sources"] == [], response.json()["sources"]


def test_sources_absent_when_facts_block_missing(
    client: TestClient, user_dir: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
):
    """事实块缺失 → 即使回复里出现真实价格与真实版本，也不得声称对应来源。"""
    empty = tmp_path / "empty-site-sources"
    empty.mkdir()
    monkeypatch.setattr(user_api, "_facts_root", lambda request: empty)
    price, version = _real_price_and_version()
    _install_reply(monkeypatch, f"专业档 {price} 元/月；桌面端当前版本 {version}。")
    _register(client, "sources-missing@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "专业档多少钱？"})
    assert response.status_code == 200, response.text
    assert response.json()["sources"] == [], response.json()["sources"]


def test_negative_control_always_match_flips_fabricated_price_assertion(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """反证：把匹配器打成「永远命中」→ 「编造价格不许挂来源」这条断言必须翻转。

    破坏点：``user_api._match_probes`` 换成不看回复文本、把每种来源的判定值全数交回。
    期望翻转：正常路径里编造价格这一轮 sources 为空；破坏后同一请求带出来源——
    证明「编造价格不挂来源」真来自匹配器，而不是实现里被写死的空数组。
    """
    _install_reply(monkeypatch, "专业版现在是 88 元/月，价格很划算。")

    def _always(reply: str, probes: list) -> dict[str, list[str]]:
        return {kind: [value for item_kind, value, _ in probes if item_kind == kind]
                for kind in user_api.SOURCE_KINDS}

    monkeypatch.setattr(user_api, "_match_probes", _always)
    _register(client, "sources-negative-always@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "专业档现在多少钱？"})
    assert response.status_code == 200, response.text
    assert response.json()["sources"], "匹配器恒命中时，编造价格这一轮必须不再为空"


def test_negative_control_never_match_flips_cited_price_assertion(
    client: TestClient, user_dir: Path, monkeypatch: pytest.MonkeyPatch
):
    """反证：把匹配器打成「永远不命中」→ 「引用真实价格必须带 pricing」这条断言必须翻转。

    破坏点：``user_api._match_probes`` 换成恒返回空命中。
    期望翻转：正常路径里引用真实价格这一轮带 pricing；破坏后同一请求 sources 为空——
    证明「引用了才给来源」真来自匹配器，而不是端点里写死的来源表。
    """
    price, version = _real_price_and_version()
    _install_reply(monkeypatch, f"专业档 {price} 元/月；桌面端当前版本 {version}。")
    monkeypatch.setattr(user_api, "_match_probes", lambda reply, probes: {})
    _register(client, "sources-negative-never@example.invalid")
    response = client.post("/api/superbrain/user/chat", json={"message": "专业档多少钱？"})
    assert response.status_code == 200, response.text
    assert response.json()["sources"] == [], "匹配器恒不命中时，引用真实价格这一轮必须为空"
