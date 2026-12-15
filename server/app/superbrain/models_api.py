"""超脑自定义模型接口 + 顾问模式的 HTTP 路由（本路专属）。

只挂本路的路由：一个 ``APIRouter``，前缀
``/api/superbrain/models``，不 import 其他路的模块、不改
``website/admin/guardian.html``（管理台 UI 规格见本路 REPORT.md，
供合并时对接）。

挂载方式（合并时由部署方在 ``server/app/main.py`` 加一行，
不改旧路由）::

    from .superbrain.models_api import router as superbrain_models_router
    app.include_router(superbrain_models_router)

鉴权：全部端点要求管理员（``app.auth.require_admin``，与
``admin_ops.py`` 同款）。

凭据：创建/轮换时页面传入的 ``credential_secret`` 只写不读——
本层当场经 ``sealer``（生产为 ``app.gateway.secrets.seal``，
GW_SECRET_KEY 信封加密）密封后落库，响应与审计里永不出现；
GW_SECRET_KEY 未配时密封失败，返回 503 GW_SECRET_KEY_MISSING，
本次写入不落库。

顾问审阅的真实模型调用由部署方注入
``app.state.superbrain_model_caller``（签名
``fn(model_id, messages) -> {"text": str, "usage": {...}}``，
生产上把 Guardian ``adapters`` 的 ``call`` 包成该签名后注入）；
未注入时审阅端点诚实返回 501 ADVISOR_CALL_NOT_WIRED，不伪造审阅。
"""

from __future__ import annotations

from typing import Any, Callable, Optional

from fastapi import APIRouter, Depends, HTTPException, Request
from pydantic import BaseModel, ConfigDict, Field, field_validator

from ..auth import require_admin
from ..guardian.contract import Protocol
from .advisor import (
    AdvisorConfig,
    AdvisorFlow,
    FinalDecision,
)
from .models import (
    ActiveModelInUseError,
    BudgetExceededError,
    CustomModelConfig,
    CustomModelStore,
    DuplicateModelError,
    ModelNotFoundError,
    SealerUnavailableError,
)

try:  # 生产：GW_SECRET_KEY 信封加密；缺失时由调用处报 503，不在导入时炸。
    from ..gateway.secrets import seal as _gateway_seal
except Exception:  # pragma: no cover - 部署缺 gateway.secrets 时的兜底
    _gateway_seal = None

router = APIRouter(prefix="/api/superbrain/models", tags=["superbrain-models"])

# ---------------------------------------------------------------------------
# 共享依赖：store / sealer / advisor flow / model caller（均可由 app.state 注入）
# ---------------------------------------------------------------------------

_DEFAULT_STORE = CustomModelStore()


def _admin_id(identity: dict) -> str:
    return str(identity.get("admin_user_id") or identity.get("sub") or "admin")


def _store(request: Request) -> CustomModelStore:
    store = getattr(request.app.state, "superbrain_model_store", None)
    return store if isinstance(store, CustomModelStore) else _DEFAULT_STORE


def _sealer(request: Request) -> Optional[Callable[[str], str]]:
    override = getattr(request.app.state, "superbrain_sealer", None)
    if callable(override):
        return override
    return _gateway_seal


def _flow(request: Request, store: CustomModelStore) -> Optional[AdvisorFlow]:
    flow = getattr(request.app.state, "superbrain_advisor_flow", None)
    if isinstance(flow, AdvisorFlow):
        return flow
    return None


def _caller(request: Request) -> Optional[Callable[..., dict[str, Any]]]:
    caller = getattr(request.app.state, "superbrain_model_caller", None)
    return caller if callable(caller) else None


def _err(status: int, code: str, message: str) -> HTTPException:
    return HTTPException(status_code=status, detail={"code": code, "message": message})


# ---------------------------------------------------------------------------
# Schema
# ---------------------------------------------------------------------------


class ModelCreate(BaseModel):
    """新建自定义模型。``credential_secret`` 只写不读，永不返回。"""

    model_config = ConfigDict(str_strip_whitespace=True, extra="forbid")

    id: Optional[str] = Field(default=None, max_length=64)
    name: str = Field(min_length=1, max_length=80)
    provider: str = Field(min_length=1, max_length=80)
    protocol: str = Field(default="openai-compatible", max_length=40)
    base_url: str = Field(min_length=8, max_length=500)
    model_name: str = Field(min_length=1, max_length=120)
    purpose_tags: list[str] = Field(default_factory=list, max_length=10)
    credential_kind: str = Field(default="vault", max_length=20)
    credential_ref: str = Field(default="", max_length=200)
    credential_secret: Optional[str] = Field(default=None, max_length=500)
    monthly_call_limit: Optional[int] = Field(default=0, ge=0)  # 0 = 无上限（Noah 2026-12-08 定）
    monthly_token_limit: Optional[int] = Field(default=None, ge=0)  # 0/null = 不限额

    @field_validator("base_url")
    @classmethod
    def _base_url(cls, value: str) -> str:
        if not value.startswith(("http://", "https://")):
            raise ValueError("base_url 必须是 http(s) 地址")
        return value.rstrip("/")

    @field_validator("protocol")
    @classmethod
    def _protocol(cls, value: str) -> str:
        try:
            Protocol(value)
        except ValueError:
            raise ValueError(
                "protocol 只能是 openai-compatible / anthropic / gemini / responses"
            ) from None
        return value


class ModelUpdate(BaseModel):
    """修改自定义模型。传 ``credential_secret`` 即轮换密钥（重新密封）。"""

    model_config = ConfigDict(str_strip_whitespace=True, extra="forbid")

    name: Optional[str] = Field(default=None, min_length=1, max_length=80)
    provider: Optional[str] = Field(default=None, min_length=1, max_length=80)
    protocol: Optional[str] = Field(default=None, max_length=40)
    base_url: Optional[str] = Field(default=None, min_length=8, max_length=500)
    model_name: Optional[str] = Field(default=None, min_length=1, max_length=120)
    purpose_tags: Optional[list[str]] = Field(default=None, max_length=10)
    credential_kind: Optional[str] = Field(default=None, max_length=20)
    credential_ref: Optional[str] = Field(default=None, max_length=200)
    credential_secret: Optional[str] = Field(default=None, max_length=500)
    monthly_call_limit: Optional[int] = Field(default=None, ge=0)  # 0 = 改为无上限
    monthly_token_limit: Optional[int] = Field(default=None, ge=0)
    enabled: Optional[bool] = None


class ModelOut(BaseModel):
    """模型配置的公开形态：不含密封串，不含任何密钥值。"""

    id: str
    name: str
    provider: str
    protocol: str
    base_url: str
    model_name: str
    purpose_tags: list[str]
    credential_kind: str
    credential_ref: str  # 已掩码（vault）或变量名（env）或“无需凭据”
    has_sealed_credential: bool
    capabilities_stale: bool
    monthly_call_limit: Optional[int]
    monthly_token_limit: Optional[int]
    used_calls: int
    used_tokens: int
    budget_period: str
    enabled: bool
    created_at: str
    updated_at: str


class BudgetOut(BaseModel):
    model_id: str
    period: str
    calls: dict[str, Any]
    tokens: dict[str, Any]


class AdvisorConfigIn(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True, extra="forbid")

    primary_model_id: str = Field(min_length=1, max_length=64)
    advisor_model_id: str = Field(min_length=1, max_length=64)
    enabled: bool = True
    task_types: list[str] = Field(default_factory=lambda: ["high_risk", "high_cost"])


class AdvisorConfigOut(BaseModel):
    primary_model_id: str
    advisor_model_id: str
    enabled: bool
    task_types: list[str]
    updated_at: str


class AdvisorReviewIn(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True, extra="forbid")

    task_type: str = Field(min_length=1, max_length=40)
    draft: Optional[str] = Field(default=None, max_length=20000)
    prompt: Optional[str] = Field(default=None, max_length=20000)
    run_id: Optional[str] = Field(default=None, max_length=64)


class AdvisorDecideIn(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True, extra="forbid")

    decision: str = Field(min_length=1, max_length=40)
    note: str = Field(default="", max_length=1000)


# ---------------------------------------------------------------------------
# 模型配置 CRUD + 切换 + 预算
# ---------------------------------------------------------------------------


@router.get("", response_model=list[ModelOut])
async def list_models(request: Request, _: dict = Depends(require_admin)):
    store = _store(request)
    return [ModelOut(**c.public_dict()) for c in store.list_models()]


@router.post("", response_model=ModelOut, status_code=201)
async def create_model(payload: ModelCreate, request: Request,
                       identity: dict = Depends(require_admin)):
    store = _store(request)
    actor = _admin_id(identity)
    model_id = payload.id or store.new_model_id()
    if payload.credential_kind == "vault" and not payload.credential_ref:
        credential_ref = f"vault://superbrain/models/{model_id}/api-key"
    else:
        credential_ref = payload.credential_ref
    try:
        config = CustomModelConfig(
            id=model_id,
            name=payload.name,
            provider=payload.provider,
            protocol=Protocol(payload.protocol),
            base_url=payload.base_url,
            model_name=payload.model_name,
            purpose_tags=list(payload.purpose_tags),
            credential_kind=payload.credential_kind,
            credential_ref=credential_ref,
            monthly_call_limit=payload.monthly_call_limit,
            monthly_token_limit=payload.monthly_token_limit,
        )
        store.register(
            config,
            credential_secret=payload.credential_secret,
            sealer=_sealer(request),
            actor=actor,
        )
    except DuplicateModelError as exc:
        raise _err(409, "MODEL_EXISTS", str(exc)) from exc
    except SealerUnavailableError as exc:
        raise _err(503, "GW_SECRET_KEY_MISSING", str(exc)) from exc
    except ValueError as exc:
        raise _err(422, "MODEL_INVALID", str(exc)) from exc
    return ModelOut(**config.public_dict())


@router.get("/active", response_model=ModelOut)
async def get_active_model(request: Request, _: dict = Depends(require_admin)):
    store = _store(request)
    active = store.get_active()
    if active is None:
        raise _err(404, "MODEL_NOT_ACTIVE", "当前没有生效模型：请先在后台选择一个模型并切换生效")
    return ModelOut(**active.public_dict())


@router.get("/{model_id}", response_model=ModelOut)
async def get_model(model_id: str, request: Request,
                    _: dict = Depends(require_admin)):
    store = _store(request)
    try:
        return ModelOut(**store.get(model_id).public_dict())
    except ModelNotFoundError as exc:
        raise _err(404, "MODEL_NOT_FOUND", str(exc)) from exc


@router.patch("/{model_id}", response_model=ModelOut)
async def update_model(model_id: str, payload: ModelUpdate, request: Request,
                       identity: dict = Depends(require_admin)):
    store = _store(request)
    actor = _admin_id(identity)
    fields = {k: v for k, v in payload.model_dump(exclude_unset=True).items()
              if k != "credential_secret" and v is not None}
    if "protocol" in fields:
        try:
            fields["protocol"] = Protocol(fields["protocol"])
        except ValueError:
            raise _err(422, "MODEL_INVALID", "protocol 取值非法") from None
    try:
        config = store.update(
            model_id,
            credential_secret=payload.credential_secret,
            sealer=_sealer(request),
            actor=actor,
            **fields,
        )
    except ModelNotFoundError as exc:
        raise _err(404, "MODEL_NOT_FOUND", str(exc)) from exc
    except SealerUnavailableError as exc:
        raise _err(503, "GW_SECRET_KEY_MISSING", str(exc)) from exc
    except ValueError as exc:
        raise _err(422, "MODEL_INVALID", str(exc)) from exc
    return ModelOut(**config.public_dict())


@router.delete("/{model_id}")
async def delete_model(model_id: str, request: Request,
                       identity: dict = Depends(require_admin)):
    store = _store(request)
    try:
        store.remove(model_id, actor=_admin_id(identity))
    except ModelNotFoundError as exc:
        raise _err(404, "MODEL_NOT_FOUND", str(exc)) from exc
    except ActiveModelInUseError as exc:
        raise _err(409, "MODEL_ACTIVE", str(exc)) from exc
    return {"ok": True, "deleted": model_id}


@router.post("/{model_id}/activate", response_model=ModelOut)
async def activate_model(model_id: str, request: Request,
                         identity: dict = Depends(require_admin)):
    """切换当前生效模型（记审计事件；见 models.CustomModelStore.set_active）。"""
    store = _store(request)
    try:
        config = store.set_active(model_id, actor=_admin_id(identity))
    except ModelNotFoundError as exc:
        raise _err(404, "MODEL_NOT_FOUND", str(exc)) from exc
    except ValueError as exc:
        raise _err(422, "MODEL_INVALID", str(exc)) from exc
    return ModelOut(**config.public_dict())


@router.get("/{model_id}/budget", response_model=BudgetOut)
async def get_budget(model_id: str, request: Request,
                     _: dict = Depends(require_admin)):
    store = _store(request)
    try:
        return BudgetOut(**store.budget_status(model_id))
    except ModelNotFoundError as exc:
        raise _err(404, "MODEL_NOT_FOUND", str(exc)) from exc


# ---------------------------------------------------------------------------
# 顾问模式
# ---------------------------------------------------------------------------


@router.get("/advisor/config", response_model=AdvisorConfigOut)
async def get_advisor_config(request: Request,
                             _: dict = Depends(require_admin)):
    flow = _flow(request, _store(request))
    if flow is None:
        raise _err(404, "ADVISOR_NOT_CONFIGURED", "顾问模式尚未配置：请先指定主力模型与顾问模型")
    return AdvisorConfigOut(**flow.config.to_dict())


@router.put("/advisor/config", response_model=AdvisorConfigOut)
async def set_advisor_config(payload: AdvisorConfigIn, request: Request,
                             identity: dict = Depends(require_admin)):
    """配置顾问模式的一对模型。两模型须已在自定义模型接口里注册，
    且不能是同一个；配置变更记一条审计事件。"""
    store = _store(request)
    actor = _admin_id(identity)
    for mid in (payload.primary_model_id, payload.advisor_model_id):
        try:
            store.get(mid)
        except ModelNotFoundError as exc:
            raise _err(404, "MODEL_NOT_FOUND", str(exc)) from exc
    try:
        config = AdvisorConfig(
            primary_model_id=payload.primary_model_id,
            advisor_model_id=payload.advisor_model_id,
            enabled=payload.enabled,
            task_types=tuple(payload.task_types),
        )
    except ValueError as exc:
        raise _err(422, "ADVISOR_INVALID", str(exc)) from exc
    flow = AdvisorFlow(store, config)
    request.app.state.superbrain_advisor_flow = flow
    store._audit(action="superbrain.advisor.config", target="advisor",
                 result="success",
                 reason_code=f"primary={config.primary_model_id},"
                             f"advisor={config.advisor_model_id}",
                 actor=actor)
    return AdvisorConfigOut(**config.to_dict())


@router.post("/advisor/review", status_code=201)
async def advisor_review(payload: AdvisorReviewIn, request: Request,
                         identity: dict = Depends(require_admin)):
    """跑一次顾问审阅：主力出草稿（或直接审传入的草稿）→ 顾问给第二意见。
    最终决策不在这里定，须另调 decide 端点（由调用方或 Noah 定）。"""
    store = _store(request)
    flow = _flow(request, store)
    if flow is None:
        raise _err(404, "ADVISOR_NOT_CONFIGURED", "顾问模式尚未配置：请先指定主力模型与顾问模型")
    caller = _caller(request)
    try:
        review = flow.review(
            task_type=payload.task_type,
            draft=payload.draft,
            prompt=payload.prompt,
            primary_call=caller,
            advisor_call=caller,
            run_id=payload.run_id or "",
            actor=_admin_id(identity),
        )
    except BudgetExceededError as exc:
        raise _err(409, "BUDGET_EXCEEDED", str(exc)) from exc
    except RuntimeError as exc:
        # 未注入真实模型调用：诚实 501，不伪造审阅。
        raise _err(501, "ADVISOR_CALL_NOT_WIRED", str(exc)) from exc
    except ValueError as exc:
        raise _err(422, "ADVISOR_INVALID", str(exc)) from exc
    return review.to_dict()


@router.get("/advisor/review/{review_id}")
async def get_advisor_review(review_id: str, request: Request,
                             _: dict = Depends(require_admin)):
    flow = _flow(request, _store(request))
    if flow is None:
        raise _err(404, "ADVISOR_NOT_CONFIGURED", "顾问模式尚未配置")
    try:
        return flow.get_review(review_id).to_dict()
    except KeyError as exc:
        raise _err(404, "REVIEW_NOT_FOUND", str(exc)) from exc


@router.post("/advisor/review/{review_id}/decide")
async def advisor_decide(review_id: str, payload: AdvisorDecideIn,
                         request: Request,
                         identity: dict = Depends(require_admin)):
    """最终决策：只能由调用方或 Noah 定（accept_draft / accept_advisor /
    reject_both / custom）。顾问的意见只是参考，无权代定。"""
    flow = _flow(request, _store(request))
    if flow is None:
        raise _err(404, "ADVISOR_NOT_CONFIGURED", "顾问模式尚未配置")
    if payload.decision not in tuple(d.value for d in FinalDecision):
        raise _err(422, "ADVISOR_INVALID",
                   f"最终决策只能是 {[d.value for d in FinalDecision]}")
    try:
        review = flow.decide(
            review_id, decision=payload.decision,
            decided_by=_admin_id(identity), note=payload.note,
        )
    except KeyError as exc:
        raise _err(404, "REVIEW_NOT_FOUND", str(exc)) from exc
    except ValueError as exc:
        raise _err(422, "ADVISOR_INVALID", str(exc)) from exc
    return review.to_dict()
