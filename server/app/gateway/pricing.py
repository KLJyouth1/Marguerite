"""计价：整数微单位，不出现浮点。

1 元 = 1_000_000 micros；钱包账本用「分」（1 分 = 10_000 micros）。
单价按「micros / 百万 token」存储，计算时向上取整，避免少收。
"""
from __future__ import annotations

import json
from typing import Any

MICROS_PER_MINOR = 10_000
MICROS_PER_UNIT = 1_000_000


def estimate_tokens(text: str) -> int:
    """保守估算：中文约 1 字 1 token，英文约 4 字符 1 token，这里按 2 字符 1 token 折中。"""
    return max(1, len(text or "") // 2)


def estimate_prompt_tokens(messages: Any) -> int:
    try:
        text = json.dumps(messages, ensure_ascii=False, separators=(",", ":"))
    except (TypeError, ValueError):
        text = str(messages)
    return estimate_tokens(text)


def amount_micros(*, prompt_tokens: int, cached_tokens: int, completion_tokens: int,
                  price: dict[str, Any]) -> int:
    prompt_tokens = max(0, int(prompt_tokens))
    cached_tokens = min(max(0, int(cached_tokens)), prompt_tokens)
    completion_tokens = max(0, int(completion_tokens))
    input_rate = max(0, int(price.get("input_micros_per_mtok") or 0))
    output_rate = max(0, int(price.get("output_micros_per_mtok") or 0))
    cached_rate = max(0, int(price.get("cached_input_micros_per_mtok") or 0)) or input_rate

    def ceil_div(tokens: int, rate: int) -> int:
        if tokens <= 0 or rate <= 0:
            return 0
        return (tokens * rate + MICROS_PER_UNIT - 1) // MICROS_PER_UNIT

    return (
        ceil_div(prompt_tokens - cached_tokens, input_rate)
        + ceil_div(cached_tokens, cached_rate)
        + ceil_div(completion_tokens, output_rate)
    )


def to_minor(micros: int) -> int:
    if micros <= 0:
        return 0
    return (micros + MICROS_PER_MINOR - 1) // MICROS_PER_MINOR


def wallet_micros(micros: int, uncovered_tokens: int, total_tokens: int) -> int:
    """按未覆盖 token 占比计算钱包应承担的微单位，向上取整。"""
    if micros <= 0 or uncovered_tokens <= 0:
        return 0
    if total_tokens <= 0:
        return micros
    return (micros * uncovered_tokens + total_tokens - 1) // total_tokens


def usage_from_body(body: dict[str, Any]) -> dict[str, Any] | None:
    usage = body.get("usage")
    if not isinstance(usage, dict):
        return None
    prompt = int(usage.get("prompt_tokens") or 0)
    completion = int(usage.get("completion_tokens") or 0)
    total = int(usage.get("total_tokens") or (prompt + completion))
    prompt_details = usage.get("prompt_tokens_details") or {}
    completion_details = usage.get("completion_tokens_details") or {}
    return {
        "prompt_tokens": max(0, prompt),
        "cached_tokens": max(0, int(prompt_details.get("cached_tokens") or 0)),
        "completion_tokens": max(0, completion),
        "reasoning_tokens": max(0, int(completion_details.get("reasoning_tokens") or 0)),
        "total_tokens": max(0, total),
        "usage_source": "upstream",
    }


def estimated_usage(*, prompt_tokens: int, completion_chars: int) -> dict[str, Any]:
    completion = max(1, completion_chars // 2) if completion_chars > 0 else 0
    return {
        "prompt_tokens": max(0, prompt_tokens),
        "cached_tokens": 0,
        "completion_tokens": completion,
        "reasoning_tokens": 0,
        "total_tokens": max(0, prompt_tokens) + completion,
        "usage_source": "estimated",
    }
