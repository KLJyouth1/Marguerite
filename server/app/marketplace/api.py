"""市场 HTTP 面：作者登记 / 协议 / 提审 / 审核 / 上架 / 购买 / 许可 / 同步 / 中继。"""
from __future__ import annotations

from contextlib import closing
import hashlib
import hmac
import json
from pathlib import Path, PurePosixPath
import zipfile

from fastapi import APIRouter, Depends, File, Form, Query, Request, Response, UploadFile
from fastapi.responses import FileResponse, PlainTextResponse
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer
from pydantic import BaseModel, ConfigDict, Field, field_validator
from typing import Literal

from ..admin_lists import APPEAL_STATUSES, PRODUCT_STATUSES, Paging, check_status
from ..auth import require_roles
from ..db import connect
from ..errors import ApiError
from ..security import MAX_UPLOAD_BYTES, CHUNK_BYTES, sha256_file
from . import service
from .licensing import verify_market_license, MarketLicenseError, device_hash
from .service import (
    DEFAULT_MATERIALS, MATERIAL_KINDS, REJECT_REASONS, REJECT_REASON_LABELS,
    REQUIRED_AGREEMENTS, SLOT_MATERIALS,
)

router = APIRouter()
bearer = HTTPBearer(auto_error=False)

SLOT_VALUES = (
    "skill", "tool", "mcp", "agent", "agent_team", "connector",
    "theme", "desktop_build", "desktop_source",
)
MATERIAL_SUFFIXES = {".zip", ".pdf", ".png", ".jpg", ".jpeg", ".txt", ".md"}
MAX_MATERIAL_BYTES = 50 * 1024 * 1024


# ---------------------------------------------------------------------------
# 输入模型
# ---------------------------------------------------------------------------

# HARDCODED-CONSTANTS
# 目录页分页边界；页码从 1 开始，偏移量 = (页码 - 1) * 每页条数。
FIRST_PAGE = 1
DEFAULT_PAGE_SIZE = 20
MAX_PAGE_SIZE = 100


class AuthorRegisterInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    kind: Literal["individual", "team", "organization"]
    display_name: str = Field(min_length=1, max_length=120)
    legal_name: str = Field(min_length=1, max_length=200)
    contact_email: str = Field(min_length=3, max_length=200)
    phone: str = Field(default="", max_length=60)
    country: str = Field(default="CN", max_length=10)
    id_type: str = Field(default="", max_length=40)
    id_last4: str = Field(default="", max_length=8)
    payout_ref: str = Field(min_length=1, max_length=200)


class AgreementSignInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    code: str = Field(min_length=1, max_length=40)
    version: str = Field(min_length=1, max_length=20)
    signer_name: str = Field(min_length=1, max_length=80)
    confirmed: bool = False


class ProductCreateInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    slot: Literal[
        "skill", "tool", "mcp", "agent", "agent_team", "connector",
        "theme", "desktop_build", "desktop_source",
    ]
    title: str = Field(min_length=1, max_length=160)
    summary: str = Field(default="", max_length=2000)
    license_mode: Literal["official", "third_party"] = "third_party"


class PerkInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    kind: Literal["consumable", "entitlement"]
    code: str = Field(min_length=1, max_length=40)
    name: str = Field(min_length=1, max_length=80)
    quantity: int = Field(default=1, ge=1, le=1_000_000)
    validity_days: int = Field(default=0, ge=0, le=3650)
    note: str = Field(default="", max_length=300)


class TierInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    code: str = Field(min_length=1, max_length=40)
    name: str = Field(min_length=1, max_length=80)
    price_cents: int = Field(ge=0, le=100_000_000)
    currency: str = Field(default="CNY", min_length=3, max_length=8)
    license_scope: Literal["personal", "team", "enterprise"] = "personal"
    seats: int = Field(default=1, ge=1, le=10000)
    max_devices: int = Field(default=1, ge=1, le=100)
    transferable: bool = False
    resale_allowed: bool = False
    share_bps: int = Field(default=7000, ge=0, le=10000)
    features: list[str] = Field(default_factory=list)
    model_grants: list[str] = Field(default_factory=list)
    offline_grace_seconds: int = Field(default=604800, ge=0, le=31_536_000)
    watermark_level: Literal["none", "standard", "aggressive"] = "standard"
    perks: list[PerkInput] = Field(default_factory=list)


class AppealInput(BaseModel):
    statement: str = Field(min_length=20, max_length=4000)


class ReviewInput(BaseModel):
    decision: Literal["approve", "reject"]
    reason_code: str = Field(default="", max_length=40)
    note: str = Field(default="", max_length=1000)


class DelistInput(BaseModel):
    reason: str = Field(min_length=5, max_length=1000)


class AppealDecisionInput(BaseModel):
    decision: Literal["accept", "deny"]
    note: str = Field(default="", max_length=1000)


class RefundRequestInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    reason: str = Field(min_length=2, max_length=500)


class OrderInput(BaseModel):
    product_id: str = Field(min_length=1, max_length=80)
    tier_id: str = Field(min_length=1, max_length=80)
    buyer_email: str = Field(min_length=3, max_length=200)
    idempotency_key: str = Field(default="", max_length=120)


class PayInput(BaseModel):
    provider: str = Field(default="sandbox", max_length=40)


class DistributionInput(BaseModel):
    enabled: bool


class ActivationInput(BaseModel):
    buyer_email: str = Field(min_length=3, max_length=200)
    device_fingerprint: str = Field(min_length=8, max_length=500)
    device_name: str = Field(default="", max_length=120)
    # 空串 = 客户端未声明版本。不能用 "0.0.0" 兜底：那会把「没上报」伪造成
    # 「上报了一个很旧的版本」，激活时被 hard_floor 误拦（见 service.activate_license）。
    client_version: str = Field(default="", max_length=40)
    integrity: dict | None = None


class VerifyInput(BaseModel):
    license_token: str = Field(min_length=20)
    device_fingerprint: str = Field(min_length=8, max_length=500)
    product_id: str = Field(default="", max_length=80)
    client_version: str = Field(default="0.0.0", max_length=40)
    integrity: dict | None = None


class GiftConsumeInput(BaseModel):
    quantity: int = Field(default=1, ge=1, le=1_000_000)
    note: str = Field(default="", max_length=300)


class RelaySettingsInput(BaseModel):
    relay_enabled: bool | None = None
    require_license: bool | None = None
    block_reverse_proxy: bool | None = None
    audit_only: bool | None = None


class RelayChannelInput(BaseModel):
    label: str = Field(min_length=1, max_length=80)
    region: str = Field(default="cn", max_length=20)
    upstream_ref: str = Field(default="", max_length=200)
    credential_ref: str = Field(default="", max_length=200)
    enabled: bool = True
    note: str = Field(default="", max_length=300)


class UpdatePolicyInput(BaseModel):
    min_client: str = Field(default="0.0.0", max_length=40)
    hard_floor: str = Field(default="0.0.0", max_length=40)
    deadline: str | None = None
    policy_note: str = Field(default="", max_length=500)


class RefundInput(BaseModel):
    reason: str = Field(default="", max_length=300)


# ---------------------------------------------------------------------------
# 身份
# ---------------------------------------------------------------------------
def _bearer_value(credentials: HTTPAuthorizationCredentials | None) -> str:
    return credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""


def _admin_actor(request: Request, credentials: HTTPAuthorizationCredentials | None) -> dict | None:
    settings = request.app.state.settings
    supplied = _bearer_value(credentials)
    if supplied and settings.admin_token and hmac.compare_digest(supplied, settings.admin_token):
        return {"kind": "admin", "author_id": None, "actor_id": "admin-token"}
    return None


def market_actor(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)) -> dict:
    admin = _admin_actor(request, credentials)
    if admin is not None:
        return admin
    supplied = _bearer_value(credentials)
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        author = service.author_by_token(connection, supplied)
    return {"kind": "author", "author_id": author["id"], "actor_id": f"author:{author['id']}"}


def optional_market_actor(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)) -> dict | None:
    admin = _admin_actor(request, credentials)
    if admin is not None:
        return admin
    supplied = _bearer_value(credentials)
    if not supplied:
        return None
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        try:
            author = service.author_by_token(connection, supplied)
        except ApiError:
            author = None
        if author is not None:
            return {"kind": "author", "author_id": author["id"], "actor_id": f"author:{author['id']}"}
        try:
            buyer = service.buyer_by_token(connection, supplied)
        except ApiError:
            return None
    return _buyer_identity(buyer)


def _buyer_identity(buyer) -> dict:
    # order_id 非空表示匿名下单后签发的订单级令牌；空值来自登录且邮箱匹配的下单流程。
    order_id = buyer["order_id"] if "order_id" in buyer.keys() else ""
    return {
        "kind": "buyer", "buyer_email": buyer["buyer_email"], "order_id": order_id or None,
        "account_wide": not order_id,
        "author_id": None, "actor_id": f"buyer:{buyer['buyer_email']}",
    }


def buyer_identity_from_session(request: Request, *, require_writable: bool = False) -> dict | None:
    """已验证站点会话的购买身份；Cookie 写操作复用现有 CSRF/邮箱门禁。"""
    from ..multitenant.api import writable_identity

    try:
        if require_writable:
            identity = writable_identity(request)
        else:
            from ..multitenant.api import current_identity
            identity = current_identity(request)
    except ApiError as exc:
        # 写会话的 CSRF/邮箱验证 403 必须原样抛出；只有无效/缺失会话才回退为匿名。
        if exc.status_code == 401:
            return None
        raise
    except Exception:  # noqa: BLE001 - 会话库暂时不可用时由令牌路径继续尝试
        return None
    user = identity.get("user") or {}
    if user.get("email_verified_at_ms") is None:
        return None
    email = str(user.get("email") or "").strip().lower()
    if not email:
        return None
    return {
        "kind": "buyer", "buyer_email": email, "order_id": None,
        "account_wide": True, "author_id": None, "actor_id": f"buyer:{email}",
        "auth_source": "site_session", "session_identity": identity,
    }


def buyer_actor(
    request: Request,
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
) -> dict:
    supplied = _bearer_value(credentials)
    if supplied:
        with closing(connect(request.app.state.settings.database_url)) as connection:
            try:
                buyer = service.buyer_by_token(connection, supplied)
            except ApiError:
                buyer = None
        if buyer is not None:
            identity = _buyer_identity(buyer)
            identity["auth_source"] = "buyer_token"
            return identity
    session = buyer_identity_from_session(request)
    if session is not None:
        return session
    if supplied:
        raise ApiError(401, "BUYER_TOKEN_INVALID", "买家令牌无效或已吊销，或站点会话未验证邮箱")
    raise ApiError(401, "BUYER_IDENTITY_REQUIRED", "需要买家令牌或已验证邮箱的站点登录会话")


def order_buyer_actor(
    request: Request, order_id: str,
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
) -> dict:
    supplied = _bearer_value(credentials)
    token_identity = None
    if supplied:
        with closing(connect(request.app.state.settings.database_url)) as connection:
            try:
                buyer = service.buyer_by_token(connection, supplied)
            except ApiError:
                buyer = None
        if buyer is not None:
            token_identity = _buyer_identity(buyer)
    if token_identity is not None:
        identity = token_identity
    else:
        # 无有效买家令牌时，Cookie 写会话必须通过 CSRF/邮箱验证；失败不降级为匿名。
        identity = buyer_identity_from_session(request, require_writable=True)
        if identity is None:
            raise ApiError(401, "BUYER_IDENTITY_REQUIRED", "需要买家令牌或已验证邮箱的站点登录会话")
    if not identity["account_wide"] and identity["order_id"] != order_id:
        # 与跨邮箱访问保持同一响应，避免泄露其他订单是否存在。
        raise ApiError(404, "PURCHASE_NOT_FOUND", "购买记录不存在")
    return identity


def _admin_actor_from(identity: dict) -> dict:
    return {"kind": "admin", "author_id": None, "actor_id": identity["admin_user_id"]}


def optional_buyer_session(request: Request) -> str | None:
    """从站点会话 Cookie 解析当前登录邮箱；无会话或解析失败一律返回 None。

    只复用 `multitenant.auth` 的公开入口，不复制会话解析细节；任何异常（会话过期、
    库不可用）都按「无身份」处理，不能让下单接口 500。
    """
    from ..multitenant.api import ACCESS_COOKIE, auth_service, client_ip

    access = request.cookies.get(ACCESS_COOKIE, "")
    if not access:
        return None
    try:
        identity = auth_service(request).authenticate(access, client_ip(request))
    except Exception:  # noqa: BLE001 - 会话无效/依赖异常都视为匿名
        return None
    user = identity.get("user") or {}
    if user.get("email_verified_at_ms") is None:
        return None
    email = str(user.get("email") or "").strip().lower()
    return email or None


def trusted_buyer_identity(request: Request, credentials: HTTPAuthorizationCredentials | None) -> dict:
    """支付/激活用的可信身份：优先买家令牌，其次已验证站点会话，都没有 → 401。"""
    supplied = _bearer_value(credentials)
    if supplied:
        with closing(connect(request.app.state.settings.database_url)) as connection:
            try:
                buyer = service.buyer_by_token(connection, supplied)
            except ApiError:
                buyer = None
        if buyer is not None:
            return _buyer_identity(buyer)
    session = buyer_identity_from_session(request, require_writable=True)
    if session is not None:
        return session
    raise ApiError(
        401, "BUYER_IDENTITY_REQUIRED",
        "支付与激活需要买家令牌（下单返回的 buyer_token）或已验证邮箱的站点登录会话",
    )


def _device_token(credentials: HTTPAuthorizationCredentials | None) -> str:
    raw = _bearer_value(credentials)
    if not raw:
        raise ApiError(401, "DEVICE_TOKEN_REQUIRED", "需要桌面端同步令牌")
    return raw


# ---------------------------------------------------------------------------
# 文件落盘
# ---------------------------------------------------------------------------
def _validate_bundle(path: Path) -> None:
    try:
        with zipfile.ZipFile(path) as archive:
            total = 0
            for info in archive.infolist():
                name = info.filename
                if not name or "\x00" in name or "\\" in name or name.startswith("/") or ".." in PurePosixPath(name).parts:
                    raise ApiError(422, "BUNDLE_PATH_INVALID", "包内含绝对路径或路径穿越")
                if info.is_dir():
                    continue
                total += info.file_size
                if total > 2 * 1024 * 1024 * 1024:
                    raise ApiError(413, "BUNDLE_TOO_LARGE", "解压体积超过 2 GiB")
    except ApiError:
        raise
    except (OSError, zipfile.BadZipFile) as exc:
        raise ApiError(422, "BUNDLE_NOT_ZIP", "包不是可读取的 ZIP") from exc


async def _store_upload(upload: UploadFile, target: Path, limit: int) -> tuple[int, str]:
    target.parent.mkdir(parents=True, exist_ok=True)
    digest = hashlib.sha256()
    size = 0
    try:
        with target.open("xb") as stream:
            while chunk := await upload.read(CHUNK_BYTES):
                size += len(chunk)
                if size > limit:
                    raise ApiError(413, "UPLOAD_TOO_LARGE", "上传文件超过大小上限")
                digest.update(chunk)
                stream.write(chunk)
    except Exception:
        target.unlink(missing_ok=True)
        raise
    finally:
        await upload.close()
    return size, digest.hexdigest()


# ---------------------------------------------------------------------------
# 协议与作者
# ---------------------------------------------------------------------------
@router.get("/api/market/agreements")
def list_agreements(request: Request):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = service.current_agreements(connection)
    return {
        "required_for_upload": list(REQUIRED_AGREEMENTS),
        "items": [service.agreement_view(row) for row in rows],
    }


@router.post("/api/market/authors", status_code=201)
def register_author(payload: AuthorRegisterInput, request: Request):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.register_author(connection, request.app.state.settings, payload.model_dump())


@router.get("/api/market/authors/me")
def author_me(request: Request, actor: dict = Depends(market_actor)):
    if actor["kind"] != "author":
        raise ApiError(403, "AUTHOR_REQUIRED", "该接口只接受上传者令牌")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        row = connection.execute("SELECT * FROM market_authors WHERE id=?", (actor["author_id"],)).fetchone()
        return {
            "author": service.author_view(row),
            "agreements": service.signature_status(connection, actor["author_id"]),
        }


@router.post("/api/market/authors/agreements/sign")
def sign_agreement(payload: AgreementSignInput, request: Request, actor: dict = Depends(market_actor)):
    if actor["kind"] != "author":
        raise ApiError(403, "AUTHOR_REQUIRED", "该接口只接受上传者令牌")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        author = connection.execute("SELECT * FROM market_authors WHERE id=?", (actor["author_id"],)).fetchone()
        return service.sign_agreement(connection, request.app.state.settings, author, payload.model_dump(), request)


# ---------------------------------------------------------------------------
# 商品（作者侧）
# ---------------------------------------------------------------------------
@router.post("/api/market/products", status_code=201)
def create_product(payload: ProductCreateInput, request: Request, actor: dict = Depends(market_actor)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.create_product(connection, actor, payload.model_dump())


@router.get("/api/market/products/mine")
def my_products(request: Request, actor: dict = Depends(market_actor)):
    if actor["kind"] != "author":
        raise ApiError(403, "AUTHOR_REQUIRED", "该接口只接受上传者令牌")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT * FROM market_products WHERE author_id=? ORDER BY created_at DESC, id", (actor["author_id"],)
        ).fetchall()
        author = connection.execute("SELECT * FROM market_authors WHERE id=?", (actor["author_id"],)).fetchone()
        items = []
        for row in rows:
            version = service.latest_version_row(connection, row["id"])
            items.append(service.product_view(row, author, version))
        return {"items": items}


@router.get("/api/market/catalog")
def catalog(
    request: Request,
    slot: str | None = None,
    q: str | None = None,
    page: int = Query(default=FIRST_PAGE, ge=FIRST_PAGE),
    page_size: int = Query(default=DEFAULT_PAGE_SIZE, ge=FIRST_PAGE, le=MAX_PAGE_SIZE),
):
    clauses = ["p.status='published'"]
    params: list[object] = []
    if slot:
        if slot not in SLOT_VALUES:
            raise ApiError(422, "SLOT_INVALID", "品类非法")
        clauses.append("p.slot=?")
        params.append(slot)
    if q:
        clauses.append("(p.title LIKE ? OR p.summary LIKE ?)")
        params.extend((f"%{q}%", f"%{q}%"))
    sql = (
        "SELECT p.*, a.display_name AS author_name, a.kind AS author_kind, "
        "(SELECT MIN(t.price_cents) FROM market_tiers t WHERE t.product_id=p.id) AS min_price, "
        "(SELECT COUNT(*) FROM market_tiers t WHERE t.product_id=p.id) AS tier_count "
        "FROM market_products p JOIN market_authors a ON a.id=p.author_id "
        "WHERE " + " AND ".join(clauses) + " ORDER BY p.published_at DESC, p.id LIMIT ? OFFSET ?"
    )
    params.extend((page_size, (page - FIRST_PAGE) * page_size))
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(sql, params).fetchall()
        return {
            "items": [
                {
                    **service.product_view(
                        row, None, service.latest_version_row(connection, row["id"]), public_version=True
                    ),
                    "author_name": row["author_name"],
                    "author_kind": row["author_kind"],
                    "min_price_cents": row["min_price"], "tier_count": row["tier_count"],
                }
                for row in rows
            ],
            "page": page, "page_size": page_size,
        }


@router.get("/api/market/models")
def market_models(request: Request):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return {"items": service.model_catalog(connection), "source": "gateway+catalog"}


@router.get("/api/market/products/{product_id}")
def product_detail(product_id: str, request: Request, actor: dict | None = Depends(optional_market_actor)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        include_private = False
        include_download = False
        if actor is not None:
            if actor["kind"] == "admin" or actor["author_id"] == product["author_id"]:
                include_private = True
            elif actor["kind"] == "buyer":
                include_download = service.download_entitlement(
                    connection, actor["buyer_email"], product_id,
                    order_id=actor.get("order_id"),
                ) is not None
        return service.product_detail(
            connection, product_id, include_private, include_download=include_download
        )


@router.post("/api/market/products/{product_id}/tiers", status_code=201)
def create_tier(product_id: str, payload: TierInput, request: Request, actor: dict = Depends(market_actor)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        service.assert_product_owner(product, actor)
        return service.create_tier(connection, product, payload.model_dump())


@router.post("/api/market/products/{product_id}/versions", status_code=201)
async def upload_version(
    product_id: str,
    request: Request,
    metadata: str = Form(...),
    file: UploadFile = File(...),
    actor: dict = Depends(market_actor),
):
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        service.assert_product_owner(product, actor)
    try:
        meta = json.loads(metadata)
    except json.JSONDecodeError as exc:
        raise ApiError(422, "VALIDATION_ERROR", "metadata 必须是 JSON") from exc
    if not isinstance(meta, dict):
        raise ApiError(422, "VALIDATION_ERROR", "metadata 必须是对象")
    filename = file.filename or ""
    if not filename.lower().endswith(".zip") or "/" in filename or "\\" in filename:
        raise ApiError(422, "BUNDLE_FILENAME_INVALID", "版本包必须是 .zip 且不含路径")
    version = str(meta.get("version", "")).strip()
    target = settings.market_upload_dir / product_id / "versions" / f"{version}.zip"
    if target.exists():
        raise ApiError(409, "VERSION_EXISTS", "该版本文件已存在")
    size, digest = await _store_upload(file, target, MAX_UPLOAD_BYTES)
    try:
        _validate_bundle(target)
        payload = {
            "version": version, "original_filename": filename, "stored_filename": str(target.relative_to(settings.market_upload_dir).as_posix()),
            "size": size, "sha256": digest, "changelog": meta.get("changelog", ""), "min_client": meta.get("min_client", "0.0.0"),
        }
        with closing(connect(settings.database_url)) as connection:
            product = service.get_product(connection, product_id)
            service.assert_product_owner(product, actor)
            return service.record_version(connection, product, payload)
    except Exception:
        target.unlink(missing_ok=True)
        raise


@router.post("/api/market/products/{product_id}/materials", status_code=201)
async def upload_material(
    product_id: str,
    request: Request,
    kind: str = Form(...),
    note: str = Form(default=""),
    file: UploadFile = File(...),
    actor: dict = Depends(market_actor),
):
    settings = request.app.state.settings
    if kind not in MATERIAL_KINDS:
        raise ApiError(422, "MATERIAL_KIND_INVALID", "材料类型非法")
    with closing(connect(settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        service.assert_product_owner(product, actor)
        existing = connection.execute(
            "SELECT 1 FROM market_product_materials WHERE product_id=? AND kind=?", (product_id, kind)
        ).fetchone()
    if existing:
        raise ApiError(409, "MATERIAL_ALREADY_FILED", "该材料已一次性备案，不能重复提交")
    filename = file.filename or ""
    suffix = Path(filename).suffix.lower()
    if suffix not in MATERIAL_SUFFIXES or "/" in filename or "\\" in filename:
        raise ApiError(422, "MATERIAL_FILENAME_INVALID", "材料仅允许 zip/pdf/png/jpg/txt/md")
    target = settings.market_upload_dir / product_id / "materials" / f"{kind}{suffix}"
    size, digest = await _store_upload(file, target, MAX_MATERIAL_BYTES)
    try:
        with closing(connect(settings.database_url)) as connection:
            product = service.get_product(connection, product_id)
            service.assert_product_owner(product, actor)
            return service.record_material(connection, product, {
                "kind": kind, "note": note, "original_filename": filename,
                "stored_filename": target.relative_to(settings.market_upload_dir).as_posix(),
                "size": size, "sha256": digest,
            })
    except Exception:
        target.unlink(missing_ok=True)
        raise


@router.post("/api/market/products/{product_id}/submit")
def submit_product(product_id: str, request: Request, actor: dict = Depends(market_actor)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        service.assert_product_owner(product, actor)
        return service.submit_product(connection, product, actor)


@router.post("/api/market/products/{product_id}/appeals", status_code=201)
def file_appeal(product_id: str, payload: AppealInput, request: Request, actor: dict = Depends(market_actor)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        return service.file_appeal(connection, product, actor, payload.statement)


# ---------------------------------------------------------------------------
# 管理台
# ---------------------------------------------------------------------------
@router.get("/api/market/admin/summary")
def admin_summary(request: Request, _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.admin_summary(connection)


@router.get("/api/market/admin/queue")
def review_queue(request: Request, response: Response, status: str = "pending_review",
                 paging: Paging = Depends(), _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    status = check_status(status, PRODUCT_STATUSES)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        total = int(connection.execute(
            "SELECT COUNT(*) AS n FROM market_products WHERE status=?", (status,)
        ).fetchone()[0])
        paging.headers(response, total)
        rows = connection.execute(
            "SELECT * FROM market_products WHERE status=? ORDER BY submitted_at, updated_at, id LIMIT ? OFFSET ?",
            (status, paging.limit, paging.offset),
        ).fetchall()
        items = []
        for row in rows:
            author = connection.execute("SELECT * FROM market_authors WHERE id=?", (row["author_id"],)).fetchone()
            detail = service.product_detail(connection, row["id"], True)
            items.append({
                "product": service.product_view(row, author, service.latest_version_row(connection, row["id"])),
                "author": service.author_view(author),
                "materials": detail["materials"],
                "required_materials": list(SLOT_MATERIALS.get(row["slot"], DEFAULT_MATERIALS)),
                "review_events": detail["review_events"][:5],
                "appeals": detail["appeals"],
            })
        return {"items": items, "reason_codes": [
            {"code": code, "label": REJECT_REASON_LABELS[code]} for code in REJECT_REASONS
        ]}


@router.get("/api/market/admin/products")
def admin_products(request: Request, response: Response, status: str | None = None,
                   paging: Paging = Depends(),
                   _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    status = check_status(status, PRODUCT_STATUSES)
    where, args = (" WHERE status=?", (status,)) if status else ("", ())
    with closing(connect(request.app.state.settings.database_url)) as connection:
        total = int(connection.execute(
            f"SELECT COUNT(*) AS n FROM market_products{where}", args
        ).fetchone()[0])
        paging.headers(response, total)
        rows = connection.execute(
            f"SELECT * FROM market_products{where} ORDER BY updated_at DESC, id LIMIT ? OFFSET ?",
            (*args, paging.limit, paging.offset),
        ).fetchall()
        items = []
        for row in rows:
            author = connection.execute("SELECT * FROM market_authors WHERE id=?", (row["author_id"],)).fetchone()
            items.append({
                "product": service.product_view(row, author, service.latest_version_row(connection, row["id"])),
                "author": service.author_view(author),
            })
        return {"items": items}


@router.get("/api/market/admin/products/{product_id}")
def admin_product_detail(product_id: str, request: Request, _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.product_detail(connection, product_id, True)


@router.post("/api/market/admin/products/{product_id}/review")
def review_product(
    product_id: str, payload: ReviewInput, request: Request,
    identity: dict = Depends(require_roles("owner", "reviewer")),
):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        return service.review_product(
            connection, product, _admin_actor_from(identity), payload.decision, payload.reason_code, payload.note
        )


@router.post("/api/market/admin/products/{product_id}/publish")
def publish_product(product_id: str, request: Request, identity: dict = Depends(require_roles("owner", "operator"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        return service.publish_product(connection, product, _admin_actor_from(identity))


@router.post("/api/market/admin/products/{product_id}/delist")
def delist_product(product_id: str, payload: DelistInput, request: Request, identity: dict = Depends(require_roles("owner", "operator"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        product = service.get_product(connection, product_id)
        return service.delist_product(connection, product, _admin_actor_from(identity), payload.reason)


@router.get("/api/market/admin/appeals")
def admin_appeals(request: Request, response: Response, status: str = "open",
                  paging: Paging = Depends(), _: dict = Depends(require_roles("owner", "reviewer"))):
    status = check_status(status, APPEAL_STATUSES)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        total = int(connection.execute(
            "SELECT COUNT(*) AS n FROM market_appeals WHERE status=?", (status,)
        ).fetchone()[0])
        paging.headers(response, total)
        rows = connection.execute(
            "SELECT ap.*, p.title FROM market_appeals ap JOIN market_products p ON p.id=ap.product_id "
            "WHERE ap.status=? ORDER BY ap.created_at LIMIT ? OFFSET ?",
            (status, paging.limit, paging.offset),
        ).fetchall()
        return {"items": [
            {
                "id": row["id"], "product_id": row["product_id"], "product_title": row["title"],
                "statement": row["statement"], "status": row["status"], "created_at": row["created_at"],
            }
            for row in rows
        ]}


@router.post("/api/market/admin/appeals/{appeal_id}/decide")
def decide_appeal(appeal_id: str, payload: AppealDecisionInput, request: Request, identity: dict = Depends(require_roles("owner", "reviewer"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.decide_appeal(connection, appeal_id, _admin_actor_from(identity), payload.decision, payload.note)


@router.get("/api/market/admin/orders")
def admin_orders(
    request: Request,
    response: Response,
    product_id: str = "", author_id: str = "", buyer_email: str = "", status: str = "",
    paging: Paging = Depends(),
    _: dict = Depends(require_roles("owner", "operator", "reviewer")),
):
    status = check_status(status, ("created", "paid", "refunded", "canceled"))
    clauses = ["1=1"]
    params: list[object] = []
    for column, value in (("o.product_id", product_id), ("o.author_id", author_id), ("o.buyer_email", buyer_email), ("o.status", status)):
        if value:
            clauses.append(f"{column}=?")
            params.append(value)
    where = " AND ".join(clauses)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        total = int(connection.execute(
            "SELECT COUNT(*) AS n FROM market_orders o WHERE " + where, params
        ).fetchone()[0])
        paging.headers(response, total)
        rows = connection.execute(
            "SELECT o.*, p.title FROM market_orders o JOIN market_products p ON p.id=o.product_id "
            "WHERE " + where + " ORDER BY o.created_at DESC, o.id LIMIT ? OFFSET ?",
            (*params, paging.limit, paging.offset),
        ).fetchall()
        return {"items": [{**service.order_view(row, connection), "product_title": row["title"]} for row in rows]}


@router.post("/api/market/admin/orders/{order_id}/refund")
def refund_order(order_id: str, payload: RefundInput, request: Request, identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.refund_order(connection, order_id, _admin_actor_from(identity), payload.reason)


@router.get("/api/market/admin/settlement")
def admin_settlement(
    request: Request,
    product_id: str = "", author_id: str = "",
    start: str = Query(default="", alias="from"), end: str = Query(default="", alias="to"),
    format: str = Query(default="json", alias="format"),
    _: dict = Depends(require_roles("owner", "operator")),
):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        data = service.settlement(connection, product_id, author_id, start, end)
    if format == "csv":
        lines = ["order_no,created_at,status,product_id,product_title,author_id,author_name,tier,buyer_email,amount_cents,gross_cents,platform_fee_cents,author_share_cents,currency"]
        for row in data["orders"]:
            fields = [
                row["order_no"], row["created_at"], row["status"], row["product_id"],
                row["product_title"], row["author_id"], row["author_name"], row["tier_name"],
                row["buyer_email"], row["amount_cents"], row["gross_cents"],
                row["platform_fee_cents"], row["author_share_cents"], row["currency"],
            ]
            lines.append(",".join('"' + str(field).replace('"', '""') + '"' for field in fields))
        lines.append(
            f'"TOTAL","","","","","","","","",{data["totals"]["gross_cents"]},'
            f'{data["totals"]["gross_cents"]},{data["totals"]["platform_fee_cents"]},'
            f'{data["totals"]["author_share_cents"]},""'
        )
        return PlainTextResponse("\n".join(lines) + "\n", media_type="text/csv; charset=utf-8")
    return data


@router.get("/api/market/admin/relay")
def admin_relay(request: Request, _: dict = Depends(require_roles("owner", "operator"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return {"settings": service.relay_settings(connection), "channels": service.relay_channels(connection)}


@router.put("/api/market/admin/relay/settings")
def admin_relay_settings(payload: RelaySettingsInput, request: Request, identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.update_relay_settings(connection, _admin_actor_from(identity), payload.model_dump())


@router.post("/api/market/admin/relay/channels", status_code=201)
def admin_relay_channel_create(payload: RelayChannelInput, request: Request, identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.save_relay_channel(connection, _admin_actor_from(identity), payload.model_dump())


@router.put("/api/market/admin/relay/channels/{channel_id}")
def admin_relay_channel_update(channel_id: str, payload: RelayChannelInput, request: Request, identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.save_relay_channel(connection, _admin_actor_from(identity), payload.model_dump(), channel_id)


@router.get("/api/market/admin/update-policy")
def admin_update_policy(request: Request, _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.update_policy(connection)


@router.put("/api/market/admin/update-policy")
def admin_update_policy_save(payload: UpdatePolicyInput, request: Request, identity: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.update_policy_save(connection, _admin_actor_from(identity), payload.model_dump())


@router.get("/api/market/admin/models")
def admin_models(request: Request, _: dict = Depends(require_roles("owner", "operator", "reviewer"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute("SELECT * FROM market_models ORDER BY region DESC, vendor, id").fetchall()
        return {"items": [
            {"id": row["id"], "display_name": row["display_name"], "vendor": row["vendor"],
             "region": row["region"], "status": row["status"], "note": row["note"]}
            for row in rows
        ]}


@router.put("/api/market/admin/distribution")
def admin_distribution_save(
    payload: DistributionInput, request: Request,
    identity: dict = Depends(require_roles("owner", "operator")),
):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.update_distribution(connection, _admin_actor_from(identity), payload.enabled)


# ---------------------------------------------------------------------------
# 购买 / 许可 / 设备 / 同步
# ---------------------------------------------------------------------------
@router.post("/api/market/orders", status_code=201)
def create_order(
    payload: OrderInput, request: Request,
    identity_email: str | None = Depends(optional_buyer_session),
):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        result, replayed = service.create_order(connection, payload.model_dump(), identity_email)
    result["replayed"] = replayed
    return result


@router.post("/api/market/orders/{order_id}/pay")
def pay_order(
    order_id: str, payload: PayInput, request: Request,
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
):
    actor = trusted_buyer_identity(request, credentials)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        order = connection.execute("SELECT buyer_email FROM market_orders WHERE id=?", (order_id,)).fetchone()
        if order is not None and not actor["account_wide"] and actor["order_id"] != order_id:
            # 邮箱不匹配仍由 service 返回原有的 403 NOT_ORDER_OWNER；这里只把
            # 同邮箱但超出本订单范围的令牌挡在支付之外。
            if order["buyer_email"] == actor["buyer_email"]:
                raise ApiError(403, "NOT_ORDER_OWNER", "订单级买家令牌不能支付其他订单")
        return service.pay_order(
            connection, request.app.state.settings, order_id, payload.provider, actor["buyer_email"]
        )


@router.post("/api/market/payments/wechat/notify")
async def wechat_payment_notify(request: Request):
    """微信支付回调：必须用原始 body（先解析再序列化会让验签/哈希对不上）。"""
    raw_body = await request.body()
    headers = {key: value for key, value in request.headers.items()}
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.apply_wechat_notification(
            connection, request.app.state.settings, headers, raw_body
        )


@router.post("/api/market/licenses/{license_id}/activate")
def activate_license(
    license_id: str, payload: ActivationInput, request: Request,
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
):
    actor = trusted_buyer_identity(request, credentials)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        license_row = connection.execute(
            "SELECT order_id,buyer_email FROM market_licenses WHERE id=?", (license_id,)
        ).fetchone()
        if license_row is None:
            raise ApiError(404, "LICENSE_NOT_FOUND", "许可不存在")
        if (not actor["account_wide"] and actor["order_id"] != license_row["order_id"]
                and license_row["buyer_email"] == actor["buyer_email"]):
            raise ApiError(403, "NOT_LICENSE_OWNER", "订单级买家令牌不能激活其他订单的许可")
        return service.activate_license(
            connection, request.app.state.settings, license_id, payload.model_dump(), request,
            actor["buyer_email"],
        )


@router.post("/api/market/licenses/verify")
def verify_license(payload: VerifyInput, request: Request):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.verify_license(connection, request.app.state.settings, payload.model_dump(), request)


# ---------------------------------------------------------------------------
# 买家购买态（六态）
# ---------------------------------------------------------------------------
@router.get("/api/market/purchases")
def my_purchases(request: Request, actor: dict = Depends(buyer_actor)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        order_id = None if actor["account_wide"] else actor["order_id"]
        return {"items": service.list_purchases(connection, actor["buyer_email"], order_id=order_id)}


@router.get("/api/market/purchases/status")
def purchase_status(
    request: Request,
    product_id: str = Query(min_length=1),
    actor: dict = Depends(buyer_actor),
):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        order_id = None if actor["account_wide"] else actor["order_id"]
        return service.purchase_status(
            connection, actor["buyer_email"], product_id, order_id=order_id
        )


@router.get("/api/market/purchases/{order_id}")
def purchase_detail(order_id: str, request: Request, actor: dict = Depends(order_buyer_actor)):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        order = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
        if order is None or order["buyer_email"] != actor["buyer_email"]:
            raise ApiError(404, "PURCHASE_NOT_FOUND", "购买记录不存在")
        product = service.get_product(connection, order["product_id"])
        return service.purchase_state_view(connection, order, product)


@router.post("/api/market/purchases/{order_id}/refund-request", status_code=202)
def purchase_refund_request(
    order_id: str,
    payload: RefundRequestInput,
    request: Request,
    actor: dict = Depends(order_buyer_actor),
):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        return service.request_refund(connection, actor["buyer_email"], order_id, payload.reason)


@router.get("/api/market/desktop/sync")
def desktop_sync(
    request: Request,
    client_version: str = "0.0.0",
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
):
    raw = _device_token(credentials)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        device = service.device_by_sync_token(connection, raw)
        return service.sync_desktop(connection, device, client_version)


@router.post("/api/market/gifts/{grant_id}/consume")
def consume_gift(
    grant_id: str, payload: GiftConsumeInput, request: Request,
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
):
    raw = _device_token(credentials)
    with closing(connect(request.app.state.settings.database_url)) as connection:
        device = service.device_by_sync_token(connection, raw)
        return service.consume_gift(
            connection, request.app.state.settings, device, grant_id, payload.quantity, payload.note
        )


@router.get("/api/market/products/{product_id}/download")
def download_product(
    product_id: str, request: Request,
    device_fingerprint: str = "",
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
):
    settings = request.app.state.settings
    raw = _bearer_value(credentials)
    if not raw:
        raise ApiError(401, "LICENSE_TOKEN_REQUIRED", "下载需要市场许可令牌")
    try:
        claims = verify_market_license(raw, {settings.license_key_id: settings.license_public_key})
    except MarketLicenseError as exc:
        raise ApiError(401, exc.code, "许可令牌无效或已过期") from exc
    if claims["pid"] != product_id:
        raise ApiError(403, "LICENSE_PRODUCT_MISMATCH", "许可不属于该商品")
    if not device_fingerprint:
        raise ApiError(422, "DEVICE_FINGERPRINT_REQUIRED", "下载必须携带设备指纹")
    try:
        dh = device_hash(settings.privacy_salt, device_fingerprint)
    except MarketLicenseError as exc:
        raise ApiError(422, exc.code, "设备指纹无效") from exc
    if not hmac.compare_digest(claims["dvh"], dh):
        raise ApiError(403, "LICENSE_DEVICE_MISMATCH", "许可与当前设备不匹配")
    with closing(connect(settings.database_url)) as connection:
        enabled = connection.execute("SELECT distribution_enabled FROM market_settings WHERE id='default'").fetchone()[0]
        if not enabled:
            raise ApiError(
                409, "MARKET_DISTRIBUTION_DISABLED",
                "真实分发开关未开启：本轮只验证授权链路，不提供真实二进制分发",
            )
        product = service.get_product(connection, product_id)
        version = service.latest_version_row(connection, product_id)
        if version is None:
            raise ApiError(404, "VERSION_NOT_FOUND", "商品没有可分发版本")
        license_row = connection.execute("SELECT * FROM market_licenses WHERE id=?", (claims["lid"],)).fetchone()
        if license_row is None or license_row["status"] != "active":
            raise ApiError(409, "LICENSE_NOT_ACTIVE", "许可已吊销")
        path = (settings.market_upload_dir / version["stored_filename"]).resolve()
        root = settings.market_upload_dir.resolve()
        if root != path and root not in path.parents:
            raise ApiError(409, "ASSET_PATH_INVALID", "版本存储路径异常")
        try:
            size, digest = sha256_file(path)
        except OSError as exc:
            raise ApiError(409, "VERSION_FILE_UNAVAILABLE", "版本文件不可读取") from exc
        if not hmac.compare_digest(digest, version["sha256"]):
            raise ApiError(409, "VERSION_HASH_MISMATCH", "磁盘文件与备案哈希不一致")
        watermark = connection.execute("SELECT watermark_code FROM market_watermarks WHERE license_id=?", (claims["lid"],)).fetchone()
    return FileResponse(
        path, media_type="application/zip", filename=version["original_filename"],
        content_disposition_type="attachment",
        headers={
            "X-Market-Watermark": watermark["watermark_code"] if watermark is not None else claims["wm"],
            "X-Content-SHA256": version["sha256"],
            "X-Content-Type-Options": "nosniff",
        },
    )


# ---------------------------------------------------------------------------
# 中转站：只做接口与开关，上游归属平台所有者
# ---------------------------------------------------------------------------
@router.get("/api/market/relay/status")
def relay_status(request: Request):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        settings_row = service.relay_settings(connection)
        channels = service.relay_channels(connection)
    return {
        "relay_enabled": settings_row["relay_enabled"],
        "require_license": settings_row["require_license"],
        "enabled_channels": len([item for item in channels if item["enabled"]]),
        "ownership_note": settings_row["ownership_note"],
        "wired": False,
        "note": "上游渠道来源由平台所有者提供，本轮只提供接口与开关，未接真实转发",
    }


@router.post("/api/market/relay/proxy")
def relay_proxy(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)):
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        relay = service.relay_settings(connection)
        channels = [item for item in service.relay_channels(connection) if item["enabled"]]
    if not relay["relay_enabled"]:
        raise ApiError(409, "RELAY_DISABLED", "中转站未开启")
    if not channels:
        raise ApiError(503, "RELAY_CHANNEL_UNAVAILABLE", "没有可用的上游渠道；上游由平台所有者提供")
    if relay["require_license"]:
        raw = _bearer_value(credentials)
        try:
            verify_market_license(raw, {settings.license_key_id: settings.license_public_key})
        except MarketLicenseError as exc:
            raise ApiError(401, exc.code, "中继需要有效的市场许可令牌") from exc
    raise ApiError(501, "RELAY_UPSTREAM_NOT_WIRED", "本轮未接真实转发；接口与开关已就绪，上游由平台所有者提供")
