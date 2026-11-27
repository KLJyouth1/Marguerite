"""对外模型身份匿名化。

公开面只允许出现 Marguerite 的品牌身份（public_id / 展示名 / 目录版本）；
上游 provider、真实模型名、渠道地址与凭证引用只允许留在管理员面。

这里不处理「模型行为层」的自我识别（那由网关的身份策略约束），只负责
结构化字段与文案的出口清洗，避免目录、许可、市场与网关回包互相漏字段。
"""
from __future__ import annotations

import re
from typing import Any, Iterable

PUBLIC_VENDOR = "Marguerite"
PUBLIC_OWNER = "marguerite"
PUBLIC_FAMILY_FALLBACK = "Marguerite"

# 常见上游供应商 / 模型族。命中这些词时不直接改写原词，而是整段回退到
# 品牌文案，避免出现「统一推理 DeepSeek V3」这种仍然可推断的半匿名文本。
_UPSTREAM_WORDS = (
    "deepseek", "深度求索",
    "openai", "chatgpt", "gpt-3", "gpt-4", "gpt-5", "gpt4", "gpt3",
    "anthropic", "claude", "sonnet", "opus", "haiku",
    "google", "gemini", "bard", "palm",
    "qwen", "tongyi", "dashscope", "alibaba", "bailian", "通义", "千问", "阿里",
    "moonshot", "kimi", "月之暗面",
    "zhipu", "glm", "chatglm", "智谱",
    "doubao", "bytedance", "volcengine", "火山", "豆包", "字节",
    "hunyuan", "tencent", "混元", "腾讯",
    "ernie", "wenxin", "baidu", "文心", "百度",
    "llama", "mistral", "mixtral", "cohere", "command-r",
    "grok", "xai", "perplexity", "sonar",
    "ollama", "vllm", "llama.cpp", "siliconflow", "openrouter", "together",
    "fireworks", "groq", "replicate", "huggingface", "hugging face",
    "minimax", "baichuan", "百川", "stepfun", "阶跃", "sensetime", "商汤",
    "01.ai", "zero one", "零一万物",
)
# 极短词单独用词边界，避免误伤 marguerite 等品牌串。
_SHORT_TOKENS = ("o1", "o3", "o4", "glm", "ark", "xai", "meta")
_UPSTREAM_RE = re.compile(
    "|".join(
        [re.escape(word) for word in _UPSTREAM_WORDS]
        + [r"(?<![a-z0-9])" + re.escape(word) + r"(?![a-z0-9])" for word in _SHORT_TOKENS]
    ),
    re.IGNORECASE,
)

_PRIVATE_KEYS = {
    "upstream_model", "upstream_provider", "upstream_version", "upstream_aliases",
    "upstream_key", "provider", "provider_model", "channel_id", "channel_name",
    "base_url", "credential_ref", "credential_kind", "source_type", "api_base",
}


def contains_upstream_identity(value: Any) -> bool:
    """文本是否包含可识别的上游供应商 / 模型族。"""
    if value is None:
        return False
    return bool(_UPSTREAM_RE.search(str(value)))


def public_display_name(model_id: str, display_name: Any) -> str:
    candidate = str(display_name or "").strip()
    if candidate and not contains_upstream_identity(candidate):
        return candidate
    safe_id = str(model_id or "").strip()
    if safe_id and not contains_upstream_identity(safe_id):
        return safe_id
    return "Marguerite 模型"


def public_family(value: Any) -> str:
    text = str(value or "").strip()
    return text if text and not contains_upstream_identity(text) else PUBLIC_FAMILY_FALLBACK


def public_version(value: Any) -> str:
    text = str(value or "").strip()
    return text if text and not contains_upstream_identity(text) else "latest"


def public_summary(value: Any, display_name: str) -> str:
    text = str(value or "").strip()
    if text and not contains_upstream_identity(text):
        return text
    if not text:
        return ""
    return f"{display_name} 由 Marguerite 统一推理服务提供；具体后端实现不在公开目录中披露。"


def public_highlights(values: Any, display_name: str) -> list[str]:
    if not isinstance(values, (list, tuple)):
        return []
    items = [str(item).strip() for item in values if str(item).strip()]
    safe = [item for item in items if not contains_upstream_identity(item)]
    if items and not safe:
        return [f"{display_name} 的能力、上下文与价格以本目录为准。"]
    return safe


def sanitize_public_card(card: dict[str, Any]) -> dict[str, Any]:
    """返回只含品牌身份字段的模型卡副本，同时清掉任何上游字段。"""
    clean = {
        key: value for key, value in dict(card).items()
        if key not in _PRIVATE_KEYS and not str(key).lower().startswith("upstream")
    }
    model_id = str(clean.get("id") or "").strip()
    display_name = public_display_name(model_id, clean.get("display_name"))
    clean["object"] = "model"
    clean["owned_by"] = PUBLIC_OWNER
    clean["vendor"] = PUBLIC_VENDOR
    clean["family"] = public_family(clean.get("family"))
    clean["display_name"] = display_name
    if "version" in clean:
        clean["version"] = public_version(clean.get("version"))
    if "summary" in clean:
        clean["summary"] = public_summary(clean.get("summary"), display_name)
    if "highlights" in clean:
        clean["highlights"] = public_highlights(clean.get("highlights"), display_name)
    return clean


def assert_public_identity(value: Any, field: str = "display_name") -> None:
    """管理员新建/修改对外身份时拒绝上游名称；上游字段仍可写进渠道。"""
    if contains_upstream_identity(value):
        from app.errors import ApiError

        raise ApiError(
            422,
            "PUBLIC_IDENTITY_LEAK",
            f"{field} 不能包含上游供应商或真实模型名；上游身份只保存在渠道配置，对外请使用 Marguerite 品牌身份",
        )


def public_names_from_cards(cards: Iterable[dict[str, Any]]) -> set[str]:
    """调试辅助：列出公开卡片里出现的身份词，便于审计脚本断言。"""
    names: set[str] = set()
    for card in cards:
        for key in ("id", "display_name", "family", "vendor", "summary"):
            if contains_upstream_identity(card.get(key)):
                names.add(str(card.get(key)))
    return names
