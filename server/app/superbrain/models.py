"""超脑（SuperBrain）专属自定义模型接口。

依据：``~/workspace/marguerite-superbrain/design.md`` §1.1（模型无关层）
与 §8 附 Noah 的决定第 6 条——后台留一个专属自定义模型接口，可保存
多个模型自由切换；另开发顾问模式（见同包 ``advisor.py``）。

组合方式（不改 Guardian）：
本模块**不改** ``guardian/contract.py``、``registry.py``、``adapters.py``
的任何一行，只在它们上面组合：

- 每个自定义模型配置可映射为 Guardian 注册表的
  ``ProviderRecord`` + ``ModelRecord``（见
  :meth:`CustomModelConfig.to_provider_record` /
  :meth:`CustomModelConfig.to_model_record`），能力矩阵沿用
  ``CapabilityFlags``，新模型默认“未知能力”（全部为 ``None``），
  与 ``registry.py`` 的口径一致；
- 四字段模型配置（模型 API / 接入地址 / 协议选择 / 模型名称）与
  ``probe.py`` 的探测口径一致；
- 凭据只存引用与密封串，绝不明文落地：明文密钥只在创建/轮换的那一次
  调用里出现，由调用方传入的 ``sealer``（生产上是
  ``app.gateway.secrets.seal``，即 GW_SECRET_KEY 信封加密）当场密封；
  本模块不读环境变量、不读 ``.env``、不打印密钥；
- 切换生效模型、预算拒绝等关键动作都记审计事件（经注入的
  ``audit_sink``，生产上接 ``guardian/audit.py`` 的 ``AuditLog``，
  事件正文先过 ``redact``，绝不含密钥与密封串）。

持久化：本模块的 :class:`CustomModelStore` 是内存态注册表，
``to_snapshot`` / ``from_snapshot`` 只做 JSON 形态的进出（密封串随
快照保存，供服务端落盘；快照绝不经 API 返回）。部署方负责把快照
存到与网关同机的 SQLite（与 ``registry.py`` 的“持久化形态由部署方
决定”口径一致），并在启动时恢复。

预算口径：月度调用预算 = 上限（调用次数）+ 已用计数；另有可选的
月度 token 上限。超限时拒绝新调用并记审计 ``denied`` 事件与一条
告警，不静默超支。周期为 UTC 自然月（``YYYY-MM``）。
"""

from __future__ import annotations

import re
import uuid
from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Any, Callable, Optional

from ..guardian.contract import CapabilityFlags, Protocol
from ..guardian.registry import (
    CapabilitySnapshot,
    ModelRecord,
    ProviderRecord,
    mask_credential_ref,
)

__all__ = [
    "BudgetExceededError",
    "CustomModelConfig",
    "CustomModelStore",
    "DuplicateModelError",
    "ModelNotFoundError",
    "ActiveModelInUseError",
    "PROVIDER_PRESETS",
    "SealerUnavailableError",
    "UsageReceipt",
    "ZHIPU_BASE_URL",
    "ZHIPU_NON_FREE_MODEL_IDS",
    "current_period",
    "resolve_provider_preset",
    "validate_model_id",
    "validate_provider_model",
]

# ---------------------------------------------------------------------------
# 常量与校验
# ---------------------------------------------------------------------------

#: 默认月度调用上限。0 = 无上限（Noah 2026-12-08 定）；内部归一化为 None。
DEFAULT_MONTHLY_CALL_LIMIT = 0

#: 预算用量达上限 80% 时记一条预警（仍放行）；到 100% 拒绝。
BUDGET_WARN_RATIO = 0.8

_MODEL_ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{1,63}$")
_HTTP_URL_RE = re.compile(r"^https?://[^/\s]+(?:/.*)?$", re.IGNORECASE)

#: 凭据形态，与 ``admin_ops.py`` 的 credential_kind 口径一致。
CREDENTIAL_KINDS = ("vault", "env", "none")

# ---------------------------------------------------------------------------
# 厂商预设（智谱 GLM-4-Flash 系免费模型；2026-12-10 免费模型调研计划 §1.3）
# ---------------------------------------------------------------------------
# 值来自智谱官方《模型概览》与 OpenAI 兼容端点（2026-12-10 核实）：
# https://docs.bigmodel.cn/cn/guide/start/model-overview
# 本表只作注册时的参考值与校验依据，本模块不据此发任何网络请求。
# 注意两点官方事实：① 官方只写“免费”未写“永久”，免费政策可调；
# ② 官方未公布 RPM/TPM，高峰期确会 429——顾问路径的重试与降级见
# ``advisor.py``（串行，绝不并发）。

#: 智谱开放平台 base_url（OpenAI 兼容 ``POST /chat/completions``，Bearer 认证）。
ZHIPU_BASE_URL = "https://open.bigmodel.cn/api/paas/v4"

#: 指向智谱的 provider 别名（小写比对用）；注册校验按此识别厂商。
ZHIPU_PROVIDER_ALIASES = frozenset({"zhipu", "zhipu-ai", "bigmodel", "chatglm"})

#: 已知“名字像 Flash 但不免费”的模型 id（如 ``glm-4-flashx``，调用返回余额
#: 不足）。provider 为智谱时注册校验拒绝，防误填。
ZHIPU_NON_FREE_MODEL_IDS = frozenset({"glm-4-flashx"})

#: 厂商预设：preset_id → 注册四字段（provider/protocol/base_url/model_name）
#: + ``free_tier`` + ``call_hints``（供部署方 caller 参考，本层不消费）。
PROVIDER_PRESETS: dict[str, dict[str, Any]] = {
    "zhipu-glm-4-flash": {
        "provider": "zhipu",
        "protocol": "openai-compatible",
        "base_url": ZHIPU_BASE_URL,
        "model_name": "glm-4-flash",
        "free_tier": True,
        "call_hints": {"timeout_s": 60},
        "notes": "经典快速版（实测约 0.9s），顾问高频兜底与主力首选",
    },
    "zhipu-glm-4-flash-250414": {
        "provider": "zhipu",
        "protocol": "openai-compatible",
        "base_url": ZHIPU_BASE_URL,
        "model_name": "glm-4-flash-250414",
        "free_tier": True,
        "call_hints": {"timeout_s": 60},
        "notes": "2025-04 升级版，官方标注免费",
    },
    "zhipu-glm-4.5-flash": {
        "provider": "zhipu",
        "protocol": "openai-compatible",
        "base_url": ZHIPU_BASE_URL,
        "model_name": "glm-4.5-flash",
        "free_tier": True,
        "call_hints": {"timeout_s": 120, "min_max_tokens": 2048,
                       "reasoning_content": True},
        "notes": "带深度思考（reasoning_content）；max_tokens 须 ≥2048，"
                 "否则思考吃光额度导致正文为空；超时放宽到 60–120s",
    },
    "zhipu-glm-4.7-flash": {
        "provider": "zhipu",
        "protocol": "openai-compatible",
        "base_url": ZHIPU_BASE_URL,
        "model_name": "glm-4.7-flash",
        "free_tier": True,
        "call_hints": {"timeout_s": 120, "min_max_tokens": 2048,
                       "peak_429_risk": True},
        "notes": "备选：高峰期 429 最多，不作主选",
    },
}


def resolve_provider_preset(preset_id: str) -> dict[str, Any]:
    """按 preset_id 取厂商预设（返回拷贝；未知 id 抛 ValueError）。"""
    preset = PROVIDER_PRESETS.get((preset_id or "").strip())
    if preset is None:
        raise ValueError(
            f"未知厂商预设: {preset_id!r}；可用预设：{sorted(PROVIDER_PRESETS)}"
        )
    return {**preset, "call_hints": dict(preset.get("call_hints") or {})}


def validate_provider_model(provider: str, model_name: str) -> None:
    """注册校验 provider/model_name 组合（2026-12-10 调研计划 §1.2 的坑）。

    目前只拦已知陷阱：provider 为智谱且 model_name 命中
    :data:`ZHIPU_NON_FREE_MODEL_IDS`（如 ``glm-4-flashx``——名字像 Flash
    但不免费，调用返回余额不足）时抛 ValueError。其余厂商模型不做白名单
    限制：免费清单会变，付费模型也不该被本层误杀。
    """
    if (provider or "").strip().lower() in ZHIPU_PROVIDER_ALIASES and \
            (model_name or "").strip().lower() in ZHIPU_NON_FREE_MODEL_IDS:
        raise ValueError(
            f"模型 {model_name!r} 不是智谱免费模型（调用返回余额不足），"
            "请改用 glm-4-flash / glm-4.5-flash（见 PROVIDER_PRESETS）"
        )


def validate_model_id(model_id: str) -> str:
    """校验模型 id（注册表内唯一 slug）；非法时抛 ValueError。"""
    if not _MODEL_ID_RE.match(model_id or ""):
        raise ValueError(
            "模型 id 非法：须为 2–64 位小写字母/数字/._-，且以字母或数字开头"
        )
    return model_id


def current_period(now: Optional[datetime] = None) -> str:
    """当前预算周期（UTC 自然月，``YYYY-MM``）。"""
    ref = now or datetime.now(timezone.utc)
    return f"{ref.year:04d}-{ref.month:02d}"


def _utcnow_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


# ---------------------------------------------------------------------------
# 异常
# ---------------------------------------------------------------------------


class DuplicateModelError(ValueError):
    """同 id 的模型配置已存在。"""


class ModelNotFoundError(KeyError):
    """模型 id 不存在。"""


class ActiveModelInUseError(ValueError):
    """试图删除当前生效模型：须先切换到其他模型。"""


class SealerUnavailableError(RuntimeError):
    """无可用的密封器（生产上对应 GW_SECRET_KEY 未配置）。

    调用方（API 层）应把它映射为 503 GW_SECRET_KEY_MISSING，且
    本次创建/轮换**不落库**——没有密封能力时绝不把明文写进任何地方。
    """


class BudgetExceededError(RuntimeError):
    """月度预算已用完，拒绝新调用。"""

    def __init__(self, model_id: str, *, kind: str, limit: int, used: int) -> None:
        self.model_id = model_id
        self.kind = kind  # "calls" | "tokens"
        self.limit = limit
        self.used = used
        super().__init__(
            f"模型 {model_id} 月度预算已超限（{kind}：已用 {used} / 上限 {limit}），"
            "拒绝新调用"
        )


# ---------------------------------------------------------------------------
# 审计事件汇（sink）
# ---------------------------------------------------------------------------
# sink 签名：sink(action, target, result, reason_code=None, actor=...,
# run_id=..., task_id=None)。生产实现把事件写进 guardian AuditLog；
# 测试与内存态用 store 自带的事件列表。sink 收到的字段绝不含密钥、
# 密封串与 base_url 以外的任何敏感值。


@dataclass
class AuditEventRecord:
    """内存态审计事件镜像（与 guardian AuditLog 同字段子集）。"""

    action: str
    target: str
    result: str  # success / denied / failure
    reason_code: Optional[str] = None
    actor: str = ""
    run_id: str = ""
    task_id: Optional[str] = None
    created_at: str = field(default_factory=_utcnow_iso)


# ---------------------------------------------------------------------------
# 自定义模型配置
# ---------------------------------------------------------------------------


@dataclass
class CustomModelConfig:
    """一个可保存、可切换的自定义模型配置。

    四字段（与 Guardian 探测口径一致）：提供方/接入方式
    （``provider`` + ``protocol``）、``base_url``、``model_name``，
    加上本层新增的用途标签与月度预算。

    凭据字段：

    - ``credential_kind``：``vault``（后台密封保存）/ ``env``（环境变量
      名引用）/ ``none``（本地模型，无需凭据）；
    - ``credential_ref``：``vault`` 时为
      ``vault://superbrain/models/<id>/api-key``；``env`` 时为环境变量名；
      ``none`` 时为空；
    - ``sealed_credential``：``seal()`` 产出的密封串（仅服务端落盘用，
      永不经 API 返回、永不进审计日志、永不进 ``__repr__``）。
    """

    id: str
    name: str  # 展示名，如“主力便宜模型”
    provider: str  # 提供方/接入方式，如 openai / deepseek / local-vllm
    protocol: Protocol = Protocol.OPENAI_COMPATIBLE
    base_url: str = ""
    model_name: str = ""  # 厂商侧模型标识
    purpose_tags: list[str] = field(default_factory=list)  # 用途标签
    credential_kind: str = "vault"
    credential_ref: str = ""
    sealed_credential: str = field(default="", repr=False)
    capabilities: CapabilitySnapshot = field(default_factory=CapabilitySnapshot)
    # 月度预算：上限 + 已用计数（周期见 budget_period）。
    monthly_call_limit: Optional[int] = DEFAULT_MONTHLY_CALL_LIMIT
    monthly_token_limit: Optional[int] = None
    used_calls: int = 0
    used_tokens: int = 0
    budget_period: str = field(default_factory=current_period)
    enabled: bool = True
    created_at: str = field(default_factory=_utcnow_iso)
    updated_at: str = field(default_factory=_utcnow_iso)

    def __post_init__(self) -> None:
        validate_model_id(self.id)
        if not self.name.strip():
            raise ValueError("模型名称（展示名）不能为空")
        if not self.provider.strip():
            raise ValueError("提供方/接入方式不能为空")
        if not self.model_name.strip():
            raise ValueError("模型名（厂商侧标识）不能为空")
        validate_provider_model(self.provider, self.model_name)
        if not _HTTP_URL_RE.match(self.base_url or ""):
            raise ValueError("base_url 必须是 http(s) 地址")
        self.base_url = self.base_url.rstrip("/")
        if self.credential_kind not in CREDENTIAL_KINDS:
            raise ValueError(f"credential_kind 只能是 {CREDENTIAL_KINDS}")
        if self.credential_kind == "vault" and not self.credential_ref.startswith("vault://"):
            raise ValueError("vault 形态的 credential_ref 须为 vault://… 引用")
        if self.credential_kind == "env" and not self.credential_ref.strip():
            raise ValueError("env 形态须填写环境变量名（credential_ref）")
        if self.credential_kind == "none" and (self.credential_ref or self.sealed_credential):
            raise ValueError("none 形态（本地模型）不应带凭据引用或密封串")
        if len(self.purpose_tags) > 10 or any(len(t) > 40 for t in self.purpose_tags):
            raise ValueError("用途标签最多 10 个，每个不超 40 字")
        for limit_name in ("monthly_call_limit", "monthly_token_limit"):
            limit = getattr(self, limit_name)
            if limit == 0:
                # 0 = 无上限（Noah 2026-12-08 定），内部归一化为 None。
                setattr(self, limit_name, None)
            elif limit is not None and limit < 1:
                raise ValueError(f"{limit_name} 须为正整数、0 或 null（0/null = 不限额）")
        if self.used_calls < 0 or self.used_tokens < 0:
            raise ValueError("已用计数不能为负")

    # -- 凭据展示 ------------------------------------------------------
    def display_credential_ref(self) -> str:
        """后台展示用的凭据引用（掩码后；绝不回显密钥与密封串）。

        vault 走 registry 的掩码逻辑；env 只展示变量名（名不是密钥值）；
        none 显示“无需凭据”。
        """
        if self.credential_kind == "vault":
            return mask_credential_ref(self.credential_ref)
        if self.credential_kind == "env":
            return f"环境变量 {self.credential_ref}"
        return "无需凭据"

    def public_dict(self) -> dict[str, Any]:
        """API / 管理台可返回的形态：不含密封串，不含任何密钥值。"""
        return {
            "id": self.id,
            "name": self.name,
            "provider": self.provider,
            "protocol": self.protocol.value,
            "base_url": self.base_url,
            "model_name": self.model_name,
            "purpose_tags": list(self.purpose_tags),
            "credential_kind": self.credential_kind,
            "credential_ref": self.display_credential_ref(),
            "has_sealed_credential": bool(self.sealed_credential),
            "capabilities_stale": self.capabilities.is_stale(),
            "monthly_call_limit": self.monthly_call_limit,
            "monthly_token_limit": self.monthly_token_limit,
            "used_calls": self.used_calls,
            "used_tokens": self.used_tokens,
            "budget_period": self.budget_period,
            "enabled": self.enabled,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        }

    # -- 快照（服务端落盘用，含密封串；绝不经 API 返回） ---------------
    def to_snapshot(self) -> dict[str, Any]:
        data = {
            "id": self.id,
            "name": self.name,
            "provider": self.provider,
            "protocol": self.protocol.value,
            "base_url": self.base_url,
            "model_name": self.model_name,
            "purpose_tags": list(self.purpose_tags),
            "credential_kind": self.credential_kind,
            "credential_ref": self.credential_ref,
            "sealed_credential": self.sealed_credential,
            "capabilities": {
                "flags": {
                    "vision": self.capabilities.flags.vision,
                    "tool_use": self.capabilities.flags.tool_use,
                    "json_mode": self.capabilities.flags.json_mode,
                    "streaming": self.capabilities.flags.streaming,
                    "thinking": self.capabilities.flags.thinking,
                    "computer_use": self.capabilities.flags.computer_use,
                    "context_window": self.capabilities.flags.context_window,
                    "max_output_tokens": self.capabilities.flags.max_output_tokens,
                },
                "snapshot_at": self.capabilities.snapshot_at,
                "source": self.capabilities.source,
            },
            "monthly_call_limit": self.monthly_call_limit,
            "monthly_token_limit": self.monthly_token_limit,
            "used_calls": self.used_calls,
            "used_tokens": self.used_tokens,
            "budget_period": self.budget_period,
            "enabled": self.enabled,
            "created_at": self.created_at,
            "updated_at": self.updated_at,
        }
        return data

    @classmethod
    def from_snapshot(cls, data: dict[str, Any]) -> "CustomModelConfig":
        caps = data.get("capabilities") or {}
        flags = caps.get("flags") or {}
        return cls(
            id=data["id"],
            name=data["name"],
            provider=data["provider"],
            protocol=Protocol(data.get("protocol") or "openai-compatible"),
            base_url=data["base_url"],
            model_name=data["model_name"],
            purpose_tags=list(data.get("purpose_tags") or []),
            credential_kind=data.get("credential_kind") or "vault",
            credential_ref=data.get("credential_ref") or "",
            sealed_credential=data.get("sealed_credential") or "",
            capabilities=CapabilitySnapshot(
                flags=CapabilityFlags(
                    vision=flags.get("vision"),
                    tool_use=flags.get("tool_use"),
                    json_mode=flags.get("json_mode"),
                    streaming=flags.get("streaming"),
                    thinking=flags.get("thinking"),
                    computer_use=flags.get("computer_use"),
                    context_window=int(flags.get("context_window") or 0),
                    max_output_tokens=int(flags.get("max_output_tokens") or 0),
                ),
                snapshot_at=caps.get("snapshot_at") or "",
                source=caps.get("source") or "",
            ),
            monthly_call_limit=data.get("monthly_call_limit"),
            monthly_token_limit=data.get("monthly_token_limit"),
            used_calls=int(data.get("used_calls") or 0),
            used_tokens=int(data.get("used_tokens") or 0),
            budget_period=data.get("budget_period") or current_period(),
            enabled=bool(data.get("enabled", True)),
            created_at=data.get("created_at") or _utcnow_iso(),
            updated_at=data.get("updated_at") or _utcnow_iso(),
        )

    # -- 映射到 Guardian 注册表（组合，不改 Guardian） ------------------
    def to_provider_record(self) -> ProviderRecord:
        """映射为 Guardian 的 Provider 层记录。"""
        return ProviderRecord(
            id=f"superbrain-{self.id}",
            display_name=f"{self.name}（{self.provider}）",
            protocol=self.protocol,
            base_url=self.base_url,
            credential_ref=self.credential_ref,
        )

    def to_model_record(self) -> ModelRecord:
        """映射为 Guardian 的 Model 层记录（能力默认未知）。"""
        return ModelRecord(
            id=self.id,
            provider_id=f"superbrain-{self.id}",
            model_name=self.model_name,
            display_name=self.name,
            capabilities=self.capabilities,
        )


# ---------------------------------------------------------------------------
# 用量回执
# ---------------------------------------------------------------------------


@dataclass
class UsageReceipt:
    """一次用量记账的回执：剩余额度与是否触发预警。"""

    model_id: str
    role: str  # primary | advisor
    calls_charged: int = 0
    tokens_charged: int = 0
    used_calls: int = 0
    used_tokens: int = 0
    monthly_call_limit: Optional[int] = None
    monthly_token_limit: Optional[int] = None
    budget_warning: bool = False  # 用量达上限 80%（仍放行，仅预警）
    budget_period: str = ""


# ---------------------------------------------------------------------------
# 注册表（内存态）+ 切换 + 预算
# ---------------------------------------------------------------------------


class CustomModelStore:
    """自定义模型注册表：保存多个配置、切换生效模型、执行月度预算。

    ``audit_sink`` 为可选的外部审计汇（生产接 ``guardian/audit.py`` 的
    ``AuditLog``）；无论外部汇是否存在，本 store 都在
    :attr:`audit_events` 里留一份内存态镜像，供管理台“最近模型事件”
    与测试断言使用。镜像字段绝不含密钥与密封串。
    """

    def __init__(
        self,
        audit_sink: Optional[Callable[..., Any]] = None,
    ) -> None:
        self.models: dict[str, CustomModelConfig] = {}
        self.active_model_id: Optional[str] = None
        self.version: int = 0
        self.changes: list[dict[str, Any]] = []  # 配置变更记录（版本化）
        self.alerts: list[dict[str, Any]] = []  # 预算告警（超限/预警）
        self.audit_events: list[AuditEventRecord] = []
        self._audit_sink = audit_sink

    # -- 审计 ------------------------------------------------------------
    def _audit(self, *, action: str, target: str, result: str,
               reason_code: Optional[str] = None, actor: str = "",
               run_id: str = "", task_id: Optional[str] = None) -> None:
        event = AuditEventRecord(
            action=action, target=target, result=result,
            reason_code=reason_code, actor=actor, run_id=run_id,
            task_id=task_id,
        )
        self.audit_events.append(event)
        if self._audit_sink is not None:
            self._audit_sink(
                action=action, target=target, result=result,
                reason_code=reason_code, actor=actor, run_id=run_id,
                task_id=task_id,
            )

    def _record_change(self, *, actor: str, summary: str) -> dict[str, Any]:
        self.version += 1
        change = {
            "version": self.version,
            "changed_at": _utcnow_iso(),
            "changed_by": actor,
            "summary": summary,
        }
        self.changes.append(change)
        return change

    def _alert(self, *, kind: str, model_id: str, message: str,
               run_id: str = "") -> dict[str, Any]:
        alert = {
            "kind": kind,  # budget_warning | budget_exceeded
            "model_id": model_id,
            "message": message,
            "run_id": run_id,
            "created_at": _utcnow_iso(),
        }
        self.alerts.append(alert)
        return alert

    # -- 注册 / 更新 / 删除 ----------------------------------------------
    def register(
        self,
        config: CustomModelConfig,
        *,
        credential_secret: Optional[str] = None,
        sealer: Optional[Callable[[str], str]] = None,
        actor: str = "",
        run_id: str = "",
    ) -> CustomModelConfig:
        """保存一个新模型配置。

        明文密钥（``credential_secret``）只在本次调用里出现：

        - ``vault`` 形态：须给密钥（或已在配置里带密封串的恢复场景——
          恢复走 ``from_snapshot``，不走本函数）；无可用 ``sealer`` 时
          抛 :class:`SealerUnavailableError`，本次注册不落库；
        - ``env`` / ``none`` 形态：传了密钥即报错（口径与 admin_ops 一致）。
        """
        validate_model_id(config.id)
        if config.id in self.models:
            raise DuplicateModelError(f"模型已存在: {config.id}")
        if config.credential_kind == "vault":
            if credential_secret:
                if sealer is None:
                    raise SealerUnavailableError(
                        "服务器尚未配置 GW_SECRET_KEY，无法加密保存 API Key；"
                        "请先配置后重启服务"
                    )
                config.sealed_credential = sealer(credential_secret)
            elif not config.sealed_credential:
                raise ValueError("vault 形态须提供 API Key（本次调用内密封保存）")
        elif credential_secret:
            raise ValueError(
                f"{config.credential_kind} 形态不接受页面输入的 API Key"
            )
        self.models[config.id] = config
        self._record_change(actor=actor, summary=f"新增自定义模型 {config.id}（{config.name}）")
        self._audit(action="superbrain.model.create", target=config.id,
                    result="success", actor=actor, run_id=run_id)
        return config

    def update(
        self,
        model_id: str,
        *,
        credential_secret: Optional[str] = None,
        sealer: Optional[Callable[[str], str]] = None,
        actor: str = "",
        run_id: str = "",
        **fields: Any,
    ) -> CustomModelConfig:
        """修改模型配置。传 ``credential_secret`` 即轮换密钥（重新密封，
        旧密封串直接替换，不留历史）；不传则保留原凭据。"""
        config = self.get(model_id)
        allowed = {
            "name", "provider", "protocol", "base_url", "model_name",
            "purpose_tags", "credential_kind", "credential_ref",
            "monthly_call_limit", "monthly_token_limit", "enabled",
        }
        unknown = sorted(set(fields) - allowed)
        if unknown:
            raise ValueError(f"不允许修改的字段：{', '.join(unknown)}")
        if credential_secret is not None:
            if config.credential_kind != "vault":
                raise ValueError("只有 vault 形态的模型可以轮换 API Key")
            if sealer is None:
                raise SealerUnavailableError(
                    "服务器尚未配置 GW_SECRET_KEY，无法加密保存 API Key；"
                    "请先配置后重启服务"
                )
            fields["sealed_credential"] = sealer(credential_secret)
        for key, value in fields.items():
            setattr(config, key, value)
        # 重新走一次校验（base_url、凭据组合、预算下限等）。
        config.__post_init__()
        config.updated_at = _utcnow_iso()
        self._record_change(actor=actor, summary=f"修改自定义模型 {model_id}")
        self._audit(action="superbrain.model.update", target=model_id,
                    result="success", actor=actor, run_id=run_id)
        return config

    def remove(self, model_id: str, *, actor: str = "", run_id: str = "") -> None:
        """删除模型配置。当前生效模型不许直接删，须先切换。"""
        self.get(model_id)
        if self.active_model_id == model_id:
            raise ActiveModelInUseError(
                f"模型 {model_id} 为当前生效模型，请先切换到其他模型再删除"
            )
        del self.models[model_id]
        self._record_change(actor=actor, summary=f"删除自定义模型 {model_id}")
        self._audit(action="superbrain.model.delete", target=model_id,
                    result="success", actor=actor, run_id=run_id)

    def get(self, model_id: str) -> CustomModelConfig:
        try:
            return self.models[model_id]
        except KeyError:
            raise ModelNotFoundError(f"未知模型: {model_id}") from None

    def list_models(self) -> list[CustomModelConfig]:
        return sorted(self.models.values(), key=lambda c: c.id)

    # -- 切换生效模型 ------------------------------------------------------
    def set_active(self, model_id: str, *, actor: str = "",
                   run_id: str = "") -> CustomModelConfig:
        """自由切换当前生效模型。每次切换都记一条审计事件（含切换前后）。"""
        config = self.get(model_id)
        if not config.enabled:
            raise ValueError(f"模型 {model_id} 已停用，不能设为生效模型")
        previous = self.active_model_id
        self.active_model_id = model_id
        self._record_change(
            actor=actor,
            summary=f"切换生效模型：{previous or '（无）'} → {model_id}",
        )
        self._audit(
            action="superbrain.model.switch", target=model_id,
            result="success",
            reason_code=f"previous={previous or 'none'}",
            actor=actor, run_id=run_id,
        )
        return config

    def get_active(self) -> Optional[CustomModelConfig]:
        if self.active_model_id is None:
            return None
        return self.models.get(self.active_model_id)

    # -- 预算 ---------------------------------------------------------------
    def _rollover_if_needed(self, config: CustomModelConfig) -> None:
        """跨月自动清零已用计数（周期按 UTC 自然月）。"""
        period = current_period()
        if config.budget_period != period:
            config.budget_period = period
            config.used_calls = 0
            config.used_tokens = 0
            config.updated_at = _utcnow_iso()

    def check_budget(self, model_id: str, *, calls: int = 1, tokens: int = 0,
                     run_id: str = "", actor: str = "") -> None:
        """调用前预检：超限即抛 :class:`BudgetExceededError`，并记
        ``denied`` 审计事件与一条告警；不静默超支。"""
        config = self.get(model_id)
        self._rollover_if_needed(config)
        if config.monthly_call_limit is not None and \
                config.used_calls + calls > config.monthly_call_limit:
            self._alert(
                kind="budget_exceeded", model_id=model_id, run_id=run_id,
                message=f"模型 {model_id} 月度调用预算已用完"
                        f"（已用 {config.used_calls} / 上限 {config.monthly_call_limit}），拒绝新调用",
            )
            self._audit(action="superbrain.model.budget_exceeded", target=model_id,
                        result="denied", reason_code="BUDGET_EXCEEDED",
                        actor=actor, run_id=run_id)
            raise BudgetExceededError(
                model_id, kind="calls",
                limit=config.monthly_call_limit, used=config.used_calls,
            )
        if config.monthly_token_limit is not None and \
                config.used_tokens + tokens > config.monthly_token_limit:
            self._alert(
                kind="budget_exceeded", model_id=model_id, run_id=run_id,
                message=f"模型 {model_id} 月度 token 预算已用完"
                        f"（已用 {config.used_tokens} / 上限 {config.monthly_token_limit}），拒绝新调用",
            )
            self._audit(action="superbrain.model.budget_exceeded", target=model_id,
                        result="denied", reason_code="BUDGET_EXCEEDED",
                        actor=actor, run_id=run_id)
            raise BudgetExceededError(
                model_id, kind="tokens",
                limit=config.monthly_token_limit, used=config.used_tokens,
            )

    def record_usage(self, model_id: str, *, calls: int = 1,
                     input_tokens: int = 0, output_tokens: int = 0,
                     role: str = "primary", run_id: str = "",
                     actor: str = "") -> UsageReceipt:
        """调用后记账：调用次数与 token 分开累加；用量达上限 80% 记预警
        告警（仍放行）。顾问调用与主力调用分开记（``role`` 区分），
        但共用同一模型的月度预算池——顾问烧的也是该模型的额度。"""
        config = self.get(model_id)
        self._rollover_if_needed(config)
        tokens = input_tokens + output_tokens
        config.used_calls += calls
        config.used_tokens += tokens
        config.updated_at = _utcnow_iso()
        warning = False
        if config.monthly_call_limit:
            ratio = config.used_calls / config.monthly_call_limit
            if ratio >= BUDGET_WARN_RATIO and ratio < 1.0:
                warning = True
                self._alert(
                    kind="budget_warning", model_id=model_id, run_id=run_id,
                    message=f"模型 {model_id} 月度调用预算已用 {ratio:.0%}"
                            f"（{config.used_calls}/{config.monthly_call_limit}）",
                )
        self._audit(action=f"superbrain.model.usage.{role}", target=model_id,
                    result="success",
                    reason_code=f"calls={calls},tokens={tokens}",
                    actor=actor, run_id=run_id)
        return UsageReceipt(
            model_id=model_id, role=role,
            calls_charged=calls, tokens_charged=tokens,
            used_calls=config.used_calls, used_tokens=config.used_tokens,
            monthly_call_limit=config.monthly_call_limit,
            monthly_token_limit=config.monthly_token_limit,
            budget_warning=warning,
            budget_period=config.budget_period,
        )

    def budget_status(self, model_id: str) -> dict[str, Any]:
        """预算状态查询（管理台用）：上限、已用、剩余、是否超限。"""
        config = self.get(model_id)
        self._rollover_if_needed(config)
        call_limit = config.monthly_call_limit
        token_limit = config.monthly_token_limit
        return {
            "model_id": model_id,
            "period": config.budget_period,
            "calls": {
                "limit": call_limit,
                "used": config.used_calls,
                "remaining": None if call_limit is None else max(0, call_limit - config.used_calls),
                "unlimited": call_limit is None,
                "exceeded": call_limit is not None and config.used_calls >= call_limit,
            },
            "tokens": {
                "limit": token_limit,
                "used": config.used_tokens,
                "remaining": None if token_limit is None else max(0, token_limit - config.used_tokens),
                "unlimited": token_limit is None,
                "exceeded": token_limit is not None and config.used_tokens >= token_limit,
            },
        }

    # -- 快照 ---------------------------------------------------------------
    def to_snapshot(self) -> dict[str, Any]:
        """全量快照（服务端落盘用；含密封串，绝不经 API 返回）。"""
        return {
            "version": self.version,
            "active_model_id": self.active_model_id,
            "models": [c.to_snapshot() for c in self.list_models()],
        }

    @classmethod
    def from_snapshot(cls, data: dict[str, Any],
                      audit_sink: Optional[Callable[..., Any]] = None) -> "CustomModelStore":
        """从快照恢复（启动时由部署方调用）。"""
        store = cls(audit_sink=audit_sink)
        for item in data.get("models") or []:
            config = CustomModelConfig.from_snapshot(item)
            store.models[config.id] = config
        store.active_model_id = data.get("active_model_id")
        store.version = int(data.get("version") or 0)
        return store

    def new_model_id(self) -> str:
        """生成一个未被占用的模型 id（管理台“新建”时的默认值建议）。"""
        return f"custom-{uuid.uuid4().hex[:8]}"
