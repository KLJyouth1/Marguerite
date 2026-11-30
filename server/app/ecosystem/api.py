"""生态市场 HTTP 面。

鉴权复用官网已有的多租户会话（Cookie / Bearer），不新建第二套密码体系；
后台接口复用 `require_roles` 的 owner/operator/reviewer 角色。
"""
from __future__ import annotations

from contextlib import closing
from typing import Literal

from fastapi import APIRouter, Depends, Query, Request
from pydantic import BaseModel, ConfigDict, Field

from fastapi.responses import FileResponse
from ..security import sha256_file
from ..auth import require_roles, write_admin_audit
from ..db import connect
from ..errors import ApiError
from ..multitenant.api import current_identity, writable_identity
from . import service

# 生态列表单页返回上限（管理端一次只展示一页，翻页由 has_more 驱动）
ECOSYSTEM_PAGE_SIZE = 50

router = APIRouter()


def _identity(request: Request) -> dict:
    try:
        return current_identity(request)
    except ApiError as exc:
        if exc.status_code in {401, 403}:
            raise ApiError(401, "ECO_AUTH_REQUIRED", "请先登录后再继续") from exc
        raise


def _write_identity(request: Request) -> dict:
    """写操作身份：Cookie 会话必须带 X-CSRF-Token，Bearer 客户端不适用 CSRF。

    CSRF 失败（403 CSRF_REQUIRED）必须原样抛给前端，不能伪装成 401，
    否则前端会误以为会话过期而清空本地登录态。
    """
    try:
        return writable_identity(request)
    except ApiError as exc:
        if exc.status_code == 401:
            raise ApiError(401, "ECO_AUTH_REQUIRED", "请先登录后再继续") from exc
        raise


def _evidence(request: Request) -> dict:
    return {
        "ip": request.client.host if request.client else "",
        "user_agent": request.headers.get("user-agent", ""),
        "request_id": request.headers.get("x-request-id", ""),
        "surface": request.headers.get("x-eco-surface", "web")[:40],
    }


def _conn(request: Request):
    return connect(request.app.state.settings.database_url)


class AgreementItem(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    code: str = Field(min_length=1, max_length=40)
    version: str = Field(default="", max_length=40)


class AcceptInput(BaseModel):
    context: Literal["register", "purchase", "publish", "game"]
    agreements: list[AgreementItem] = Field(default_factory=list)


class CreatorApplyInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    display_name: str = Field(default="", max_length=80)
    kind: Literal["individual", "studio", "company"] = "individual"
    country: str = Field(default="CN", max_length=8)
    payout_method: str = Field(default="", max_length=40)
    payout_account_masked: str = Field(default="", max_length=60)
    tax_id_masked: str = Field(default="", max_length=60)


class ListingInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    kind: Literal[
        "skill", "tool", "plugin", "prompt", "theme", "agent",
        "workflow", "design", "game", "work", "app",
    ]
    title: str = Field(min_length=1, max_length=160)
    slug: str = Field(default="", max_length=80)
    summary: str = Field(default="", max_length=2000)
    description: str = Field(default="", max_length=20000)
    cover_style: str = Field(default="aurora", max_length=24)
    tags: list[str] = Field(default_factory=list, max_length=12)
    external_url: str = Field(default="", max_length=500)
    preview_url: str = Field(default="", max_length=500)
    license_terms: Literal["personal", "team", "commercial", "extended"] = "personal"
    pricing_model: Literal["free", "one_time", "subscription", "iap"] = "one_time"
    price_cents: int = Field(default=0, ge=0, le=100_000_000)
    currency: str = Field(default="CNY", min_length=3, max_length=8)
    iap: dict = Field(default_factory=dict)
    game: dict = Field(default_factory=dict)
    work: dict = Field(default_factory=dict)
    version: str = Field(default="1.0.0", max_length=40)
    min_client: str = Field(default="0.0.0", max_length=40)
    sha256: str = Field(default="", max_length=64)
    size_bytes: int = Field(default=0, ge=0, le=20_000_000_000)
    changelog: str = Field(default="", max_length=4000)
    agreements: list[AgreementItem] = Field(default_factory=list)


class OrderInput(BaseModel):
    listing_id: str = Field(min_length=1, max_length=80)
    quantity: int = Field(default=1, ge=1, le=10)
    idempotency_key: str = Field(default="", max_length=120)
    agreements: list[AgreementItem] = Field(default_factory=list)


class PayInput(BaseModel):
    # 只保留真实资金渠道与显式沙箱；「free」曾被用来给付费订单零元交付，
    # 零元订单在下单时已自动 finalize，API 层不再需要该渠道。
    provider: Literal["wallet", "sandbox"] = "sandbox"


class RefundInput(BaseModel):
    reason: str = Field(min_length=2, max_length=300)


class ExchangeInput(BaseModel):
    # 单向经济：请求模型层面就不接受积分→余额，避免非法方向进入业务层。
    direction: Literal["credits_to_points"]
    amount: int = Field(ge=1, le=100_000_000)
    idempotency_key: str = Field(default="", max_length=120)


class GameEnterInput(BaseModel):
    map: str = Field(min_length=1, max_length=40)
    tier: str = Field(min_length=1, max_length=40)
    listing_id: str = Field(default="", max_length=80)
    agreements: list[AgreementItem] = Field(default_factory=list)


class GameSettleInput(BaseModel):
    run_id: str = Field(min_length=1, max_length=80)
    proof: str = Field(min_length=1, max_length=128)
    kills: int = Field(default=0, ge=0, le=60)
    headshots: int = Field(default=0, ge=0, le=60)
    loot_value: int = Field(default=0, ge=0, le=10_000_000)
    duration_seconds: int = Field(default=0, ge=0, le=7200)
    extracted: bool = False
    integrity_score: int = Field(default=100, ge=0, le=100)
    client_hash: str = Field(default="", max_length=128)
    expected_client_hash: str = Field(default="", max_length=128)


class ReviewInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    listing_id: str = Field(min_length=1, max_length=80)
    order_id: str = Field(default="", max_length=80)
    rating: int = Field(ge=1, le=5)
    body: str = Field(default="", max_length=2000)


class AdminReviewInput(BaseModel):
    license_id: str = Field(default="", max_length=40)
    license_url: str = Field(default="", max_length=350)
    decision: Literal["approve", "reject", "delist", "withdraw"]
    reason: str = Field(default="", max_length=500)


# ---------------------------------------------------------------------------
# 公共读取
# ---------------------------------------------------------------------------

@router.get("/api/eco/bootstrap")
def bootstrap(request: Request):
    with closing(_conn(request)) as connection:
        data = service.bootstrap(connection, request.app.state.settings)
        connection.commit()
        return data


@router.get("/api/eco/catalog")
def catalog(
    request: Request,
    kind: str = Query(default="", max_length=40),
    q: str = Query(default="", max_length=80),
    pricing: str = Query(default="", max_length=40),
    featured: bool = False,
    sort: str = Query(default="featured", max_length=20),
    page: int = Query(default=1, ge=1, le=1000),
    page_size: int = Query(default=24, ge=1, le=60),
):
    with closing(_conn(request)) as connection:
        return service.catalog(
            connection, request.app.state.settings, kind=kind, q=q, pricing=pricing,
            featured=featured, sort=sort, page=page, page_size=page_size,
        )


@router.get("/api/eco/listings/{listing_id}")
def listing_detail(listing_id: str, request: Request):
    with closing(_conn(request)) as connection:
        return service.listing_detail(connection, request.app.state.settings, listing_id)


@router.get("/api/eco/agreements")
def agreements(request: Request, context: str = Query(default="purchase", max_length=20)):
    with closing(_conn(request)) as connection:
        return {
            "context": context,
            "items": service.current_agreements(connection, context),
        }


# ---------------------------------------------------------------------------
# 登录后操作
# ---------------------------------------------------------------------------

@router.get("/api/eco/agreements/status")
def agreements_status(request: Request, context: str = Query(default="purchase", max_length=20)):
    identity = _identity(request)
    with closing(_conn(request)) as connection:
        data = service.agreement_status(connection, identity, context)
        connection.commit()
        return data


@router.post("/api/eco/agreements/accept")
def agreements_accept(payload: AcceptInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        records = service.accept_agreements(
            connection, request.app.state.settings, identity, payload.context,
            [item.model_dump() for item in payload.agreements], evidence=_evidence(request),
        )
        connection.commit()
        return {"accepted": records, "context": payload.context}


@router.post("/api/eco/creators/apply", status_code=201)
def creators_apply(payload: CreatorApplyInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.creator_apply(connection, identity, payload.model_dump())
        connection.commit()
        return data


@router.get("/api/eco/creators/me")
def creators_me(request: Request):
    identity = _identity(request)
    with closing(_conn(request)) as connection:
        data = service.creator_me(connection, identity)
        connection.commit()
        return data


@router.post("/api/eco/listings", status_code=201)
def create_listing(payload: ListingInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.create_listing(
            connection, request.app.state.settings, identity,
            {**payload.model_dump(), "agreements": [item.model_dump() for item in payload.agreements]},
            evidence=_evidence(request),
        )
        connection.commit()
        return data


@router.post("/api/eco/listings/{listing_id}/submit")
def submit_listing(listing_id: str, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.submit_listing(connection, identity, listing_id)
        connection.commit()
        return data


@router.post("/api/eco/orders", status_code=201)
def create_order(payload: OrderInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.create_order(
            connection, request.app.state.settings, identity,
            {**payload.model_dump(), "agreements": [item.model_dump() for item in payload.agreements]},
            evidence=_evidence(request),
        )
        connection.commit()
        return data


@router.post("/api/eco/orders/{order_id}/pay")
def pay_order(order_id: str, payload: PayInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.pay_order(
            connection, request.app.state.settings, identity, order_id, payload.provider
        )
        connection.commit()
        return data


@router.post("/api/eco/orders/{order_id}/refund")
def refund_order(order_id: str, payload: RefundInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.refund_order(
            connection, request.app.state.settings, identity, order_id, payload.reason
        )
        connection.commit()
        return data


@router.get("/api/eco/purchases")
def purchases(request: Request):
    identity = _identity(request)
    with closing(_conn(request)) as connection:
        data = service.my_entitlements(connection, request.app.state.settings, identity)
        connection.commit()
        return data


@router.get("/api/eco/desktop/sync")
def desktop_sync(request: Request):
    identity = _identity(request)
    with closing(_conn(request)) as connection:
        data = service.desktop_sync(connection, request.app.state.settings, identity)
        connection.commit()
        return data


@router.get("/api/eco/wallet")
def wallet(request: Request):
    identity = _identity(request)
    with closing(_conn(request)) as connection:
        data = service.wallet_view(connection, identity)
        connection.commit()
        return data


@router.post("/api/eco/wallet/exchange")
def wallet_exchange(payload: ExchangeInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.exchange_wallet(
            connection, identity, payload.direction, payload.amount,
            payload.idempotency_key,
        )
        data["wallet"] = service.wallet_view(connection, identity)
        connection.commit()
        return data


@router.get("/api/eco/games/maps")
def game_maps(request: Request):
    with closing(_conn(request)) as connection:
        return service.game_maps(connection)


@router.post("/api/eco/games/enter", status_code=201)
def game_enter(payload: GameEnterInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.game_enter(
            connection, request.app.state.settings, identity,
            {**payload.model_dump(), "agreements": [item.model_dump() for item in payload.agreements]},
            evidence=_evidence(request),
        )
        data["wallet"] = service.wallet_view(connection, identity)
        connection.commit()
        return data


@router.post("/api/eco/games/settle")
def game_settle(payload: GameSettleInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.game_settle(
            connection, request.app.state.settings, identity, payload.model_dump()
        )
        data["wallet"] = service.wallet_view(connection, identity)
        connection.commit()
        return data


@router.get("/api/eco/games/history")
def game_history(request: Request):
    identity = _identity(request)
    with closing(_conn(request)) as connection:
        return service.game_history(connection, identity)


@router.post("/api/eco/reviews", status_code=201)
def create_review(payload: ReviewInput, request: Request):
    identity = _write_identity(request)
    with closing(_conn(request)) as connection:
        data = service.create_review(connection, identity, payload.model_dump())
        connection.commit()
        return data


@router.get("/api/eco/reviews")
def published_reviews(listing_id: str, request: Request):
    with closing(_conn(request)) as connection:
        rows = connection.execute(
            """SELECT r.display_name, r.rating, r.body, r.created_at FROM eco_reviews r
            JOIN eco_listings l ON l.id=r.listing_id WHERE l.id=? AND l.status='active'
            AND r.status='published' ORDER BY r.created_at DESC, r.id DESC LIMIT 20""", (listing_id,)
        )
        return {"reviews": [dict(row) for row in rows]}


class ReviewDecisionInput(BaseModel):
    decision: Literal["approve", "reject", "withdraw"]
    reason: str = Field(default="", max_length=500)


@router.get("/api/eco/admin/reviews")
def review_queue(request: Request, status: Literal["pending", "published", "rejected", "withdrawn"] = "pending",
                 offset: int = Query(default=0, ge=0),
                 _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    with closing(_conn(request)) as connection:
        rows = connection.execute(
            """SELECT r.id, r.display_name, r.body, r.rating, r.status, l.title FROM eco_reviews r
            JOIN eco_listings l ON l.id=r.listing_id WHERE r.status=?
            ORDER BY r.created_at DESC, r.id DESC LIMIT 51 OFFSET ?""", (status, offset)
        ).fetchall()
        return {"items": [dict(row) for row in rows[:ECOSYSTEM_PAGE_SIZE]], "has_more": len(rows) > ECOSYSTEM_PAGE_SIZE}


@router.post("/api/eco/admin/reviews/{review_id}/moderate")
def moderate_review(review_id: str, payload: ReviewDecisionInput, request: Request,
                    identity: dict = Depends(require_roles("owner", "operator"))):
    with closing(_conn(request)) as connection:
        data = service.moderate_review(connection, review_id, payload.decision)
        write_admin_audit(connection, request, identity["admin_user_id"], "eco.review." + payload.decision,
                          "eco_review", review_id, "success", {**data, "reason": payload.reason})
        connection.commit()
        return data


# ---------------------------------------------------------------------------
# 后台
# ---------------------------------------------------------------------------

class PackageConfig(BaseModel):
    # 只保留本机私有存储直发；internal_cdn 需要反代配置（/_eco_private/），
    # 仓库内从未接入过该链路，选项已停用，传入其它值直接 422。
    delivery_mode: str = Field(default='local', max_length=20)
    filename: str = Field(pattern=r"^[A-Za-z0-9_-][A-Za-z0-9_.-]{0,100}\.zip$")


def _private_package(request, filename):
    return service.private_package_path(request.app.state.settings, filename)


@router.put("/api/eco/admin/listings/{listing_id}/package")
def configure_package(listing_id: str, payload: PackageConfig, request: Request,
                      _: dict = Depends(require_roles("owner", "operator"))):
    if payload.delivery_mode != 'local':
        raise ApiError(422, "ECO_DELIVERY_MODE_UNSUPPORTED",
                       "仅支持 local 交付：internal_cdn 未接入反向代理，已停用")
    path = _private_package(request, payload.filename)
    size, digest = sha256_file(path)
    with closing(_conn(request)) as connection, connection:
        changed = connection.execute(
            "UPDATE eco_listings SET package_name=?, sha256=?, size_bytes=?, delivery_mode=? "
            "WHERE id=? AND kind IN ('app','design','work') AND pricing_model!='free'",
            (payload.filename, digest, size, payload.delivery_mode, listing_id),
        ).rowcount
        if not changed:
            raise ApiError(404, "ECO_PACKAGE_LISTING_MISSING", "没有对应的收费应用、设计稿或作品")
    return {"sha256": digest, "filename": payload.filename}


@router.get("/api/eco/listings/{listing_id}/download")
def download_app(listing_id: str, request: Request, identity: dict = Depends(_identity)):
    with closing(_conn(request)) as connection:
        row = connection.execute(
            "SELECT l.package_name, l.sha256 FROM eco_listings l JOIN eco_entitlements e ON e.listing_id=l.id "
            "WHERE l.id=? AND l.kind IN ('app','design','work') AND l.pricing_model!='free' AND l.status!='withdrawn' "
            "AND l.delivery_mode='local' "
            "AND e.buyer_user_id=? AND e.status='active'",
            (listing_id, identity['user']['id']),
        ).fetchone()
    if not row:
        raise ApiError(403, "ECO_ENTITLEMENT_REQUIRED", "下载需要有效的应用权益")
    path = _private_package(request, row['package_name'])
    if sha256_file(path)[1] != row['sha256']:
        raise ApiError(409, 'ECO_PACKAGE_CHANGED', '包内容有变更，请管理员重新配置')
    headers = {'Cache-Control': 'private, no-store'}
    return FileResponse(path, filename=path.name, media_type='application/zip', headers=headers)


@router.get("/api/eco/admin/summary")
def admin_summary(request: Request, _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    with closing(_conn(request)) as connection:
        return service.admin_summary(connection)


@router.get("/api/eco/admin/queue")
def admin_queue(
    request: Request,
    status: str = Query(default="pending_review", max_length=30),
    _: dict = Depends(require_roles("owner", "operator", "reviewer")),
):
    with closing(_conn(request)) as connection:
        return service.admin_queue(connection, status)


@router.post("/api/eco/admin/listings/{listing_id}/review")
def admin_review(
    listing_id: str,
    payload: AdminReviewInput,
    request: Request,
    identity: dict = Depends(require_roles("owner", "operator")),
):
    actor = (identity.get("user") or {}).get("email") or "admin"
    with closing(_conn(request)) as connection:
        data = service.admin_review(connection, actor, listing_id, payload.decision, payload.reason,
                                    settings=request.app.state.settings,
                                    license_id=payload.license_id, license_url=payload.license_url)
        connection.commit()
        return data


@router.get("/api/eco/admin/runs")
def admin_runs(
    request: Request,
    status: str = Query(default="flagged", max_length=20),
    _: dict = Depends(require_roles("owner", "operator", "reviewer")),
):
    with closing(_conn(request)) as connection:
        return service.admin_runs(connection, status)


@router.get("/api/eco/admin/payouts")
def admin_payouts(request: Request, _: dict = Depends(require_roles("owner", "operator"))):
    with closing(_conn(request)) as connection:
        return service.admin_payouts(connection)
