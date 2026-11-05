"""渠道 Markdown 渲染提示的真实接通路径（声明推导 + 名称→类型解析）。

回归背景有两层。第一层：提示表曾经用 whatsapp/signal/sms 三个本仓不存在的渠道类型
作键，而引擎元数据里的 `channel_kind` 装的是**用户起的渠道名**（它同时是工具策略按
渠道取配置用的键），两边词汇永不相交 ⇒ 「## Channel Rendering」块对任何真实渠道都不
会注入，用户天天在屏幕上看到字面量 `**加粗**` 与 `# 标题`。

第二层：即使把表写对，手工维护的"哪些渠道不渲染 Markdown"清单也会与适配器实际的出站
代码漂移。现在成员资格由适配器自己声明的 `OUTBOUND_TEXT_RENDERING` 推导（
`channels/contract.py` 校验取值合法），本文件钉住的是**推导结果与声明一致**、真渲染
渠道拿不到提示、以及改名后的渠道仍然能命中。
"""

from __future__ import annotations

import importlib
from types import SimpleNamespace

import pytest

from opensquilla.channels.contract import (
    ALLOWED_OUTBOUND_TEXT_RENDERINGS,
    PUBLIC_VENDOR_ADAPTERS,
)
from opensquilla.channels.registry import (
    _HINT_BY_RENDERING,
    _MARKDOWN_RENDER_HINTS,
    channel_type_for_name,
    discover_channel_names,
    markdown_render_hint_for,
)
from opensquilla.engine.pipeline import TurnContext
from opensquilla.engine.steps.inject_platform_hint import inject_platform_hint


class _Entry:
    """Pydantic 形状的渠道条目：只暴露 model_dump，与 gateway/config 一致。"""

    def __init__(self, data: dict) -> None:
        self._data = data

    def model_dump(self, **_kwargs: object) -> dict:
        return dict(self._data)


def _turn_config(entries: list[object]) -> SimpleNamespace:
    return SimpleNamespace(
        prompt=SimpleNamespace(platform_hint_enabled=True),
        channels=SimpleNamespace(channels=entries),
    )


def _ctx(config: object, channel_kind: str) -> TurnContext:
    return TurnContext(
        message="hi",
        session_key=f"agent:main:{channel_kind}:direct:u1",
        config=config,
        provider=None,
        model="gpt-5.5",
        tool_defs=[],
        system_prompt=("base", ""),
        metadata={"channel_kind": channel_kind},
    )


def _declared(adapter: str) -> str | None:
    module = importlib.import_module(f"opensquilla.channels.{adapter}")
    return getattr(module, "OUTBOUND_TEXT_RENDERING", None)


def test_every_public_vendor_adapter_declares_a_valid_text_rendering() -> None:
    declared = {name: _declared(name) for name in PUBLIC_VENDOR_ADAPTERS}

    assert set(declared.values()) <= ALLOWED_OUTBOUND_TEXT_RENDERINGS, declared


def test_hint_membership_is_derived_from_adapter_declarations() -> None:
    expected = {
        name
        for name in PUBLIC_VENDOR_ADAPTERS
        if _declared(name) in {"verbatim", "rewritten", "mixed"}
    }

    assert {n for n in PUBLIC_VENDOR_ADAPTERS if markdown_render_hint_for(n)} == expected


def test_rendering_markdown_channels_get_no_hint() -> None:
    for adapter in PUBLIC_VENDOR_ADAPTERS:
        if _declared(adapter) == "markdown":
            assert markdown_render_hint_for(adapter) is None, adapter


def test_slack_hint_names_the_mrkdwn_dialect_instead_of_generic_plain_text() -> None:
    assert "mrkdwn" in markdown_render_hint_for("slack")
    assert markdown_render_hint_for("qq") == markdown_render_hint_for("telegram")
    assert "Reply in plain text" in markdown_render_hint_for("telegram")


def test_feishu_hint_describes_rewriting_not_literal_markers() -> None:
    # feishu 不发字面量：标记被 _normalize_outbound_text 吃掉（标题/加粗/行内码删壳、
    # 代码围栏整行去掉、链接改写），所以提示必须说"格式不会被渲染"而不是"会显示成字符"。
    hint = markdown_render_hint_for("feishu")
    assert hint is not None
    assert "rewrites Markdown" in hint
    assert "literal characters" in hint  # 单星斜体与竖线表格不在转换名单里，仍是字面量
    assert hint != _HINT_BY_RENDERING["rewritten"]
    assert hint != markdown_render_hint_for("qq")


def test_mixed_path_channels_are_told_the_paths_disagree() -> None:
    # dingtalk: send()=reply_text 字面量，send_streaming()=MarkdownCard 真渲染；
    # wecom: websocket 分支 msgtype=markdown，_build_send_payload 走 msgtype=text。
    for adapter in ("dingtalk", "wecom"):
        assert _declared(adapter) == "mixed", adapter
        assert "disagree" in markdown_render_hint_for(adapter), adapter


def test_override_table_keys_are_declared_adapters() -> None:
    # 措辞覆盖表只改文案，不决定成员资格：覆盖键必须自己声明过出站行为，
    # 否则"有人写了条文案"就被读成"这个渠道需要提示"——又是第二个真相源。
    for slug in _MARKDOWN_RENDER_HINTS:
        assert _declared(slug) in {"verbatim", "rewritten", "mixed"}, slug


def test_hint_table_keys_are_registered_channel_types() -> None:
    assert set(_MARKDOWN_RENDER_HINTS) <= set(discover_channel_names())


def test_channel_type_for_name_matches_dict_and_model_entries() -> None:
    dict_config = _turn_config([{"name": "我的QQ助理", "type": "qq"}])
    assert channel_type_for_name(dict_config, "我的QQ助理") == "qq"

    model_config = _turn_config([_Entry({"name": "notify", "type": "telegram"})])
    assert channel_type_for_name(model_config, "notify") == "telegram"

    assert channel_type_for_name(dict_config, "unknown") is None
    assert channel_type_for_name(None, "notify") is None


@pytest.mark.asyncio
async def test_hint_fires_for_a_channel_addressed_by_its_user_chosen_name() -> None:
    ctx = await inject_platform_hint(
        _ctx(_turn_config([{"name": "我的QQ助理", "type": "qq"}]), "我的QQ助理")
    )

    assert isinstance(ctx.system_prompt, tuple)
    assert "## Channel Rendering" in ctx.system_prompt[1]
    assert "Reply in plain text" in ctx.system_prompt[1]
    assert ctx.metadata["platform_markdown_hint"] == "qq"
    assert ctx.metadata["inject_platform_hint__applied"] is True


@pytest.mark.asyncio
async def test_markdown_capable_channel_gets_no_hint() -> None:
    ctx = await inject_platform_hint(
        _ctx(_turn_config([{"name": "客服机器人", "type": "discord"}]), "客服机器人")
    )

    assert ctx.system_prompt == ("base", "")
    assert ctx.metadata["inject_platform_hint__applied"] is False
    assert "platform_markdown_hint" not in ctx.metadata


@pytest.mark.asyncio
async def test_non_channel_surfaces_are_unchanged() -> None:
    for kind in ("cli", "web", "subagent", "cron"):
        ctx = await inject_platform_hint(_ctx(_turn_config([]), kind))
        assert ctx.metadata["inject_platform_hint__applied"] is False, kind
