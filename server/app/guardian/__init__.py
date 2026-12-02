"""超级智能监管守护大管家 —— 模型无关运行时。

落点：``server/app/guardian/``（Python，只用标准库）。
依据：``guardian-butler-design-2026-11-30.md`` §4（模型无关层）、
§5（记忆系统）、§6（工具与技能）、§7（思考推理）、§8（指挥关系与审批）、
§9（抖音集成）；落地稿阶段 1（骨架）+ 阶段 2（指挥台）。

状态：骨架与框架。不接真实服务、不发真实模型调用、不存任何密钥明文。
计费口径只引用、不改动：1 积分 = 0.0024 美元上游成本（计费模型，提交 1498d4a）。
本包绝不 import relay / account_api / 财务账本模块，不改任何 API 契约。
"""

from .contract import (
    CapabilityNeed,
    ModelRequest,
    ModelResponse,
    ModelUsage,
    Refusal,
    ToolCallSpec,
)
from .registry import (
    CapabilitySnapshot,
    ModelGroup,
    ModelRecord,
    ModelRegistry,
    ProviderRecord,
    mask_credential_ref,
)
from .adapters import (
    AnthropicAdapter,
    GeminiAdapter,
    OpenAICompatibleAdapter,
    ProtocolAdapter,
)
from .fallback import FallbackChain, FallbackDecision, FallbackOutcome, decide_next
from .probe import ProbeItem, ProbeReport, probe_configuration
from .memory import MemoryStore, compact_daily, retrieve
from .tools import (
    ArkSkillBridge,
    SkillRecord,
    SkillRegistry,
    ToolRecord,
    ToolRegistry,
    check_promotion_thresholds,
)
from .audit import AuditLog, append_event, verify_chain
from .review import ReviewReport, generate_review_report
from .orchestrator import (
    ArtifactLock,
    HardBudget,
    Receipt,
    Supervisor,
    TaskSheet,
    validate_task_sheet,
)
from .agents import AGENTS, AgentDefinition, get_agent
from .douyin import (
    DouyinOAuthStateMachine,
    DouyinPublishStateMachine,
    validate_publish_spec,
)

__all__ = [
    "CapabilityNeed",
    "ModelRequest",
    "ModelResponse",
    "ModelUsage",
    "Refusal",
    "ToolCallSpec",
    "CapabilitySnapshot",
    "ModelGroup",
    "ModelRecord",
    "ModelRegistry",
    "ProviderRecord",
    "mask_credential_ref",
    "AnthropicAdapter",
    "GeminiAdapter",
    "OpenAICompatibleAdapter",
    "ProtocolAdapter",
    "FallbackChain",
    "FallbackDecision",
    "FallbackOutcome",
    "decide_next",
    "ProbeItem",
    "ProbeReport",
    "probe_configuration",
    "MemoryStore",
    "compact_daily",
    "retrieve",
    "ArkSkillBridge",
    "SkillRecord",
    "SkillRegistry",
    "ToolRecord",
    "ToolRegistry",
    "check_promotion_thresholds",
    "AuditLog",
    "append_event",
    "verify_chain",
    "ReviewReport",
    "generate_review_report",
    "ArtifactLock",
    "HardBudget",
    "Receipt",
    "Supervisor",
    "TaskSheet",
    "validate_task_sheet",
    "AGENTS",
    "AgentDefinition",
    "get_agent",
    "DouyinOAuthStateMachine",
    "DouyinPublishStateMachine",
    "validate_publish_spec",
]
