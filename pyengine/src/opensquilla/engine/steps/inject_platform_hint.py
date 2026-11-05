"""Inject channel-specific rendering hints into the dynamic prompt suffix."""

from __future__ import annotations

from opensquilla.engine.pipeline import TurnContext


async def inject_platform_hint(ctx: TurnContext) -> TurnContext:
    """Append a channel rendering hint to the uncached suffix when needed."""

    prompt_cfg = getattr(ctx.config, "prompt", None) if ctx.config else None
    if not getattr(prompt_cfg, "platform_hint_enabled", True):
        ctx.metadata["inject_platform_hint__applied"] = False
        return ctx

    from opensquilla.channels.registry import channel_type_for_name, markdown_render_hint_for

    kind = str(ctx.metadata.get("channel_kind") or "").strip().lower()
    # ``channel_kind`` holds the configured channel *name*, so resolve it to the
    # registry *type* before consulting the table; a value that is already a type
    # slug (cli / web / subagent / cron) falls through to the direct lookup.
    channel_type = channel_type_for_name(ctx.config, kind) or kind
    hint = markdown_render_hint_for(channel_type)
    if not hint:
        ctx.metadata["inject_platform_hint__applied"] = False
        return ctx

    if isinstance(ctx.system_prompt, str):
        base, suffix = ctx.system_prompt, ""
    else:
        base, suffix = ctx.system_prompt

    block = f"## Channel Rendering\n\n{hint}"
    ctx.system_prompt = (base, f"{suffix}\n\n{block}" if suffix else block)
    ctx.metadata["platform_markdown_hint"] = channel_type
    ctx.metadata["inject_platform_hint__applied"] = True
    return ctx
