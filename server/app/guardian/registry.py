"""模型注册表三层 + 能力矩阵 + 配置版本化（设计稿 §4.4、§4.6）。

三层：Provider → Model → Model Group。
能力矩阵：显式布尔标志位 + 能力快照带时间戳；超过 N 天未同步的能力在
后台标“未核实”，不静默沿用旧数据。
新模型默认“未知能力”（能力标志全部为 None），首次调用只做最小能力探测。

凭证只存引用，绝不存明文密钥：配置里只留占位符与掩码显示逻辑
（设计稿 §4.6：凭证存入安全存储，后台只显示掩码与“最后验证时间”）。
本模块不读、不写任何真实密钥；``credential_ref`` 只是一个引用字符串
（如 ``vault://guardian/providers/<id>/api-key``），由部署方的安全存储解析。

Staging 版（Fara-7B 对接，基于桥上 muse-bridge 2050b2c 的 registry.py）：
新增本地模型注册项（见文末 ``register_fara_7b_local``）：
provider ``local-fara``（OpenAI 兼容协议，本机 vLLM 端点）+ model
``fara-7b``。本地 vLLM 无需 API 密钥，``credential_ref`` 留空（不是
“缺失”，是本地部署的正常状态）；绝不往这里填任何密钥或占位密钥。
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Optional

from .contract import CapabilityFlags, CapabilityNeed, Protocol

# 能力快照过期天数：超过该天数未同步，能力标“未核实”（设计稿 §4.4）。
CAPABILITY_SNAPSHOT_STALE_DAYS = 30

# 厂商识别三级顺序（设计稿 §4.4）：显式配置优先、其次模式匹配、最后兜底。
_PROVIDER_PATTERNS: list[tuple[re.Pattern[str], str]] = [
    (re.compile(r"^deepseek", re.IGNORECASE), "deepseek"),
    (re.compile(r"^(gpt|o1|o3|o4|chatgpt)", re.IGNORECASE), "openai"),
    (re.compile(r"^claude", re.IGNORECASE), "anthropic"),
    (re.compile(r"^gemini", re.IGNORECASE), "gemini"),
    (re.compile(r"^qwen|通义", re.IGNORECASE), "qwen"),
    (re.compile(r"^glm", re.IGNORECASE), "glm"),
    (re.compile(r"^kimi|moonshot", re.IGNORECASE), "moonshot"),
]


def guess_provider_id(model_name: str) -> str:
    """按模型名正则匹配厂商；都匹配不上落到本地兜底（Ollama）。

    注意：这只是“没写配置时”的第二级；配置里写了 provider 就用配置的，
    绝不只靠前缀猜（设计稿 §4.4）。
    """
    for pattern, provider_id in _PROVIDER_PATTERNS:
        if pattern.search(model_name):
            return provider_id
    return "ollama"  # 本地兜底


def mask_credential_ref(credential_ref: str) -> str:
    """掩码显示逻辑：后台只显示引用后 4 位，其余打码；绝不回显密钥明文。

    输入必须是引用（如 ``vault://...``），不是密钥本身。若有人误把疑似
    明文密钥传进来，只返回 ``"<invalid: expected credential reference>"``，
    不做任何部分回显。
    """
    if not credential_ref:
        return "未配置"
    if not credential_ref.startswith(("vault://", "connector://", "secret://")):
        return "<invalid: expected credential reference>"
    tail = credential_ref[-4:]
    return f"••••{tail}"


@dataclass
class ProviderRecord:
    """Provider 层（设计稿 §4.4）。"""

    id: str
    display_name: str
    protocol: Protocol
    base_url: str
    # 凭证引用（只存引用不存明文）。占位符示例见下方的 PLACEHOLDER。
    credential_ref: str = ""
    last_verified_at: Optional[str] = None  # ISO 8601，后台只显示该时间

    # 配置占位符：Noah 在后台填四项时，凭证栏只显示此占位符，不留真值。
    CREDENTIAL_PLACEHOLDER: str = "vault://guardian/providers/<provider-id>/api-key"


@dataclass
class CapabilitySnapshot:
    """能力快照（带时间戳）。快照时间是能力数据的“保质期”依据。"""

    flags: CapabilityFlags = field(default_factory=CapabilityFlags)
    snapshot_at: str = ""  # ISO 8601；为空表示从未同步过
    source: str = ""  # 来源：官方文档 URL 或“最小能力探测”

    def is_stale(self, now: Optional[datetime] = None) -> bool:
        """超过 N 天未同步即“未核实”。从未同步过的一律视为未核实。"""
        if not self.snapshot_at:
            return True
        try:
            taken = datetime.fromisoformat(self.snapshot_at)
        except ValueError:
            return True
        if taken.tzinfo is None:
            taken = taken.replace(tzinfo=timezone.utc)
        ref = now or datetime.now(timezone.utc)
        return (ref - taken).days >= CAPABILITY_SNAPSHOT_STALE_DAYS


@dataclass
class ModelRecord:
    """Model 层（设计稿 §4.4）。"""

    id: str  # 注册表内唯一 id
    provider_id: str
    model_name: str  # 厂商侧的模型标识
    display_name: str = ""
    capabilities: CapabilitySnapshot = field(default_factory=CapabilitySnapshot)
    price_snapshot: dict[str, float] = field(default_factory=dict)
    price_snapshot_at: str = ""

    @classmethod
    def unknown_capabilities(cls, *, id: str, provider_id: str, model_name: str,
                             display_name: str = "") -> "ModelRecord":
        """新模型默认“未知能力”：标志位全部 None，先探测再启用。"""
        return cls(id=id, provider_id=provider_id, model_name=model_name,
                   display_name=display_name or model_name)

    def check_needs(self, needs: CapabilityNeed) -> list[str]:
        """调用前校验（设计稿 §4.4）：返回不满足的能力项，空列表 = 通过。

        未知能力（None）按“不满足”处理，触发降级链而不是硬塞参数等 400。
        """
        flags = self.capabilities.flags
        missing: list[str] = []
        if needs.tool_use and flags.tool_use is not True:
            missing.append("tool_use")
        if needs.json_mode and flags.json_mode is not True:
            missing.append("json_mode")
        if needs.vision and flags.vision is not True:
            missing.append("vision")
        if needs.streaming and flags.streaming is not True:
            missing.append("streaming")
        if needs.thinking and flags.thinking is not True:
            missing.append("thinking")
        if needs.computer_use and flags.computer_use is not True:
            missing.append("computer_use")
        if needs.min_context_tokens and flags.context_window < needs.min_context_tokens:
            missing.append("context_window")
        if needs.max_output_tokens and flags.max_output_tokens < needs.max_output_tokens:
            missing.append("max_output_tokens")
        return missing


@dataclass
class ModelGroup:
    """Model Group 层（设计稿 §4.4）：角色名 → 模型 id，一键整体切换。"""

    role: str  # 如 general（通用）/ fast（快速）/ reasoning（推理）
    model_id: str


@dataclass(frozen=True)
class ConfigChange:
    """配置变更记录（设计稿 §4.6：配置即版本）。

    每次模型配置变更记一条：改了什么、谁改的、什么时候、探测结果。
    与管控稿 §8 的规则库变更日志同款做法。
    """

    version: int
    changed_at: str  # ISO 8601
    changed_by: str  # 操作人（Noah / 管理员 id），不是密钥
    summary: str  # 改了什么（不含任何密钥值）
    probe_result: str = ""  # 探测结果摘要，如 "pass: connectivity+minimal+capability"


class ModelRegistry:
    """注册表：内存态三层 + 配置版本化变更记录。

    本模块是纯数据结构与校验，不做持久化、不发网络请求。
    持久化形态由部署方决定（建议与记忆系统同机存放，见 memory.py）。
    """

    def __init__(self) -> None:
        self.providers: dict[str, ProviderRecord] = {}
        self.models: dict[str, ModelRecord] = {}
        self.groups: dict[str, ModelGroup] = {}
        self.changes: list[ConfigChange] = []
        self._version = 0

    # -- 注册 ---------------------------------------------------------
    def add_provider(self, provider: ProviderRecord) -> None:
        if provider.id in self.providers:
            raise ValueError(f"provider 已存在: {provider.id}")
        self.providers[provider.id] = provider

    def add_model(self, model: ModelRecord) -> None:
        if model.provider_id not in self.providers:
            raise ValueError(f"未知 provider: {model.provider_id}")
        if model.id in self.models:
            raise ValueError(f"model 已存在: {model.id}")
        self.models[model.id] = model

    def set_group(self, group: ModelGroup) -> None:
        if group.model_id not in self.models:
            raise ValueError(f"未知 model: {group.model_id}")
        self.groups[group.role] = group

    def model_for_role(self, role: str) -> Optional[ModelRecord]:
        group = self.groups.get(role)
        return self.models.get(group.model_id) if group else None

    # -- 能力核对 -------------------------------------------------------
    def check_call(self, model_id: str, needs: CapabilityNeed) -> list[str]:
        """调用前校验：模型不存在时返回 ["unknown_model"]。"""
        model = self.models.get(model_id)
        if model is None:
            return ["unknown_model"]
        return model.check_needs(needs)

    def stale_models(self) -> list[str]:
        """能力快照过期（标“未核实”）的模型 id 列表。"""
        return [m.id for m in self.models.values()
                if m.capabilities.is_stale()]

    # -- 配置版本化 -----------------------------------------------------
    def record_change(self, *, changed_by: str, summary: str,
                      probe_result: str = "") -> ConfigChange:
        """记一条带版本号的变更记录。出问题先看变更记录再排查。"""
        self._version += 1
        change = ConfigChange(
            version=self._version,
            changed_at=datetime.now(timezone.utc).isoformat(),
            changed_by=changed_by,
            summary=summary,
            probe_result=probe_result,
        )
        self.changes.append(change)
        return change

    @property
    def version(self) -> int:
        return self._version


# ---------------------------------------------------------------------------
# Fara-7B 本地模型注册（staging 新增）
# ---------------------------------------------------------------------------
# 事实口径（评估 lane 已核实，本模块只照此登记，不复核、不改数字）：
# - 微软 Fara-7B：面向 computer use 的 7B 视觉模型，MIT 许可（代码仓
#   LICENSE 已亲读全文；权重 MIT 见于博客 + HF 元数据 + 模型卡，但权重仓内
#   无独立 LICENSE 文件，商用前留档确认）。
# - 官方明确标注实验性；须沙箱运行；关键点（购买、付款、发邮件、登录、
#   提交申请等）必须停下等用户确认。
# - WebVoyager 73.5% 是厂商自述（含重试；独立复核仅 62%；对照是提示词版
#   GPT-4o），不可对外引用——本模块不登记任何基准分数。
# - 本地部署官方路线是 vLLM + GPU（torch>=2.7.1、transformers>=4.53.3、
#   vLLM>=0.10.0；实测 A6000/A100/H100；BF16 权重约 16.58 GB；
#   ``vllm serve "microsoft/Fara-7B" --port 5000`` 提供 OpenAI 兼容端点）；
#   Ollama / llama.cpp 非官方；显存具体数官方未给，不登记。
# - 工具调用是文本内嵌的 ``computer_use`` JSON（XML 包裹，11 个动作），
#   不是标准 OpenAI function calling；推理要求 ChatML 模板 + 指定 system
#   prompt、上下文 >=15000 tokens、temperature 0、上下文 128k。
# - Fara1.5 已发布（4B/9B/27B），Fara-7B 是上一代；不要把 Fara1.5 的数字混进来。
# - 计费口径：本地推理不消耗积分（不改已推送的计费文档，见设计节
#   docs/design/sections/fara-7b.md §5）。因此 price_snapshot 留空——
#   留空是“本地无上游价”，不是数据缺失。

#: 本地 Fara-7B 的 provider / model / 角色 id（注册表内唯一）。
FARA_7B_PROVIDER_ID = "local-fara"
FARA_7B_MODEL_ID = "fara-7b"
FARA_7B_GROUP_ROLE = "computer-use"

#: 本机 vLLM 端点（官方部署命令的默认端口；仅回环地址，不走外网）。
FARA_7B_BASE_URL = "http://127.0.0.1:5000"

#: 能力快照来源：官方博客与模型卡（2026-11-30 亲读链接，非转述）。
FARA_7B_SNAPSHOT_SOURCE = (
    "Microsoft Research 博客 "
    "https://www.microsoft.com/en-us/research/blog/fara-7b-an-efficient-agentic-model-for-computer-use/ "
    "；模型卡 https://huggingface.co/microsoft/Fara-7B "
    "；代码仓 https://github.com/microsoft/fara "
    "（实验性发布，须沙箱运行；权重仓内无独立 LICENSE 文件，商用前留档确认）"
)

#: 能力快照时间（ISO 日期；30 天过期规则见 CAPABILITY_SNAPSHOT_STALE_DAYS）。
FARA_7B_SNAPSHOT_AT = "2026-11-30"

#: Fara-7B 的 computer_use 动作表（文本内嵌 JSON，XML 包裹；共 11 个）。
FARA_7B_COMPUTER_USE_ACTIONS: tuple[str, ...] = (
    "key", "type", "mouse_move", "left_click", "scroll", "visit_url",
    "web_search", "history_back", "pause_and_memorize_fact", "wait",
    "terminate",
)


def build_fara_7b_records() -> tuple[ProviderRecord, ModelRecord]:
    """构造本地 Fara-7B 的 provider 与 model 记录（不写注册表，只构造）。

    能力快照：vision=True、thinking=True、json_mode=True、
    tool_use=False（非标准 function calling，见 computer_use 说明）、
    streaming=False、context_window=128000、max_output_tokens 留空即未知
    （按本模块约定，未知写 0，不编造数字）、computer_use=True。
    """
    provider = ProviderRecord(
        id=FARA_7B_PROVIDER_ID,
        display_name="本地 Fara-7B（vLLM）",
        protocol=Protocol.OPENAI_COMPATIBLE,
        base_url=FARA_7B_BASE_URL,
        # 本地 vLLM 无需 API 密钥：credential_ref 留空是正常状态。
        # 绝不往这里填任何密钥、占位密钥或 "sk-..." 字串。
        credential_ref="",
    )
    model = ModelRecord(
        id=FARA_7B_MODEL_ID,
        provider_id=FARA_7B_PROVIDER_ID,
        model_name="microsoft/Fara-7B",
        display_name="Fara-7B（本地实验性）",
        capabilities=CapabilitySnapshot(
            flags=CapabilityFlags(
                vision=True,
                # 非标准 function calling：文本内嵌 computer_use JSON。
                tool_use=False,
                json_mode=True,
                streaming=False,
                thinking=True,
                computer_use=True,
                context_window=128000,
                # max_output_tokens 未知：按约定写 0，不编造。
                max_output_tokens=0,
            ),
            snapshot_at=FARA_7B_SNAPSHOT_AT,
            source=FARA_7B_SNAPSHOT_SOURCE,
        ),
        # 本地推理不消耗积分、无上游价：price_snapshot 留空。
        price_snapshot={},
        price_snapshot_at="",
    )
    return provider, model


def register_fara_7b_local(registry: ModelRegistry) -> ModelRecord:
    """把本地 Fara-7B 注册进注册表（幂等）。

    已存在则不重复注册、不抛错、不覆盖已有记录：直接返回已有的
    ``fara-7b`` 记录。调用方若在已存在时仍想刷新快照，应走
    ``record_change`` 记一条变更再显式更新，不要静默覆盖。

    同时把 ``computer-use`` 角色指向 ``fara-7b``（仅当该角色尚未指向
    其他模型时；已指向别的模型时不动，调用方自行决定是否切换）。

    返回注册（或已存在）的 ModelRecord。调用方应在首次注册成功后自行
    ``record_change``（changed_by 写操作人，summary 写“注册本地 Fara-7B”，
    probe_result 写端点探测结果）；本函数不记变更记录，因为它不知道
    操作人是谁。
    """
    provider, model = build_fara_7b_records()
    if provider.id not in registry.providers:
        registry.add_provider(provider)
    if model.id not in registry.models:
        registry.add_model(model)
    if FARA_7B_GROUP_ROLE not in registry.groups:
        registry.set_group(ModelGroup(role=FARA_7B_GROUP_ROLE,
                                      model_id=FARA_7B_MODEL_ID))
    return registry.models[FARA_7B_MODEL_ID]
