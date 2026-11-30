"""内部统一契约（设计稿 §4.2）。

业务代码（监督者、9 个子智能体、relay、指挥台）只依赖这一套内部请求 /
响应模型。换模型 / 换 API / 换服务商只改配置，不改业务代码。

能力矩阵不是路由表，是调用前校验的依据（设计稿 §4.2）。
成本优先自动路由不采用（设计稿 §4.5）：本模块不含任何按价选模型的逻辑。

Staging 版（Fara-7B 对接，基于桥上 muse-bridge 2050b2c 的 contract.py）：
新增 ``computer_use`` 能力标志（见 CapabilityFlags 与 CapabilityNeed）：
Fara-7B 的工具调用是文本内嵌的 ``computer_use`` JSON（XML 包裹），不是
标准 OpenAI function calling——因此 ``tool_use`` 必须为 False，同时用
``computer_use=True`` 单独标明它能走文本内嵌动作。调用方绝不能因为
``tool_use=False`` 就把 Fara-7B 当成“不能操作电脑”的模型，也绝不能因为
``computer_use=True`` 就给它发标准 function calling 参数。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Any, Optional


class Protocol(str, Enum):
    """协议枚举。协议选择是独立配置项，不从模型名推断（设计稿 §4.3）。

    ``RESPONSES`` 为 OpenAI ``/v1/responses`` 预留枚举位，不纳入首期。
    """

    OPENAI_COMPATIBLE = "openai-compatible"
    ANTHROPIC = "anthropic"
    GEMINI = "gemini"
    RESPONSES = "responses"  # 预留位，首期不实现


class RefusalKind(str, Enum):
    """内容策略拒答的种类。拒答不换模型重试（设计稿 §4.5）。"""

    SAFETY = "safety"  # 安全类拒答：直接返回用户，按管控稿 §5 记录
    POLICY = "policy"
    OTHER = "other"


@dataclass(frozen=True)
class CapabilityNeed:
    """任务声明自己需要的能力（设计稿 §4.4 调用前校验的声明层）。"""

    tool_use: bool = False
    json_mode: bool = False
    vision: bool = False
    streaming: bool = False
    thinking: bool = False
    # Fara-7B 新增：需要文本内嵌 computer_use 动作（不是标准 function calling）。
    computer_use: bool = False
    min_context_tokens: int = 0
    max_output_tokens: int = 0

    def missing_against(self, caps: "CapabilityFlags") -> list[str]:
        """返回本任务需要但对方能力矩阵不满足的项（空列表 = 通过校验）。"""
        missing: list[str] = []
        if self.tool_use and not caps.tool_use:
            missing.append("tool_use")
        if self.json_mode and not caps.json_mode:
            missing.append("json_mode")
        if self.vision and not caps.vision:
            missing.append("vision")
        if self.streaming and not caps.streaming:
            missing.append("streaming")
        if self.thinking and not caps.thinking:
            missing.append("thinking")
        if self.computer_use and not caps.computer_use:
            missing.append("computer_use")
        if self.min_context_tokens and caps.context_window < self.min_context_tokens:
            missing.append("context_window")
        if self.max_output_tokens and caps.max_output_tokens < self.max_output_tokens:
            missing.append("max_output_tokens")
        return missing


@dataclass(frozen=True)
class CapabilityFlags:
    """能力矩阵的显式布尔标志位（设计稿 §4.4）。

    新模型默认“未知能力”：三个状态用 ``True`` / ``False`` / ``None`` 表示
    支持 / 不支持 / 未知；未知时首次调用只做最小能力探测，绝不默认支持。
    """

    vision: Optional[bool] = None
    tool_use: Optional[bool] = None
    json_mode: Optional[bool] = None
    streaming: Optional[bool] = None
    thinking: Optional[bool] = None
    # 文本内嵌 computer_use 动作（Fara-7B）：模型在回复文本里用 XML 包裹
    # 一个 computer_use JSON，下达 key / type / mouse_move / left_click /
    # scroll / visit_url / web_search / history_back / pause_and_memorize_fact /
    # wait / terminate 共 11 个动作。不是标准 OpenAI function calling——
    # ``tool_use`` 与 ``computer_use`` 是两个独立标志，不可互相推断。
    computer_use: Optional[bool] = None
    context_window: int = 0
    max_output_tokens: int = 0
    # 计费粒度（设计稿 §4.7）：usage 是否区分缓存 token / 推理 token。
    usage_splits_cached_tokens: Optional[bool] = None
    usage_splits_reasoning_tokens: Optional[bool] = None


@dataclass(frozen=True)
class ToolCallSpec:
    """内部契约里的工具调用声明（供任务声明“是否要工具调用”）。"""

    name: str
    arguments: dict[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class ModelRequest:
    """内部统一请求模型。只描述任务需要什么，不描述厂商细节。"""

    messages: list[dict[str, Any]]
    needs: CapabilityNeed = field(default_factory=CapabilityNeed)
    tools: list[ToolCallSpec] = field(default_factory=list)
    system_prompt: Optional[str] = None
    temperature: Optional[float] = None
    max_output_tokens: Optional[int] = None
    # 任务类型：决定走哪条显式降级链（设计稿 §4.5，链写进配置不写进代码）。
    task_type: str = "general"
    # 运行 ID：审计契约字段（设计稿 §8.5），每次模型调用都要记。
    run_id: str = ""


@dataclass
class ModelUsage:
    """用量回读。底层账本仍是 token，用量接口仍是 usage（tokens）
    （计费模型口径）；积分是兑换层单位，不在本模块换算。"""

    input_tokens: int = 0
    output_tokens: int = 0
    cached_input_tokens: int = 0
    reasoning_tokens: int = 0


@dataclass
class Refusal:
    """内容策略拒答。拒答不换模型重试，直接返回并记录。"""

    kind: RefusalKind
    message: str


@dataclass
class ModelResponse:
    """内部统一响应模型。空完成即失败（设计稿 §4.5）：
    HTTP 200 但内容为空 / 只有拒答标记，视为与 5xx 同级的失败信号。"""

    text: str = ""
    tool_calls: list[ToolCallSpec] = field(default_factory=list)
    usage: ModelUsage = field(default_factory=ModelUsage)
    model_id: str = ""
    provider_id: str = ""
    refusal: Optional[Refusal] = None
    finish_reason: str = ""

    @property
    def is_empty_completion(self) -> bool:
        """空完成判定：无文本、无工具调用、无拒答 = 空完成。"""
        return not self.text.strip() and not self.tool_calls and self.refusal is None

    @property
    def is_refusal(self) -> bool:
        return self.refusal is not None
