"""市场领域服务：作者登记、协议签署、提审、审核、交易、分账、许可、同步、中继。

所有写操作在调用方打开的 sqlite 连接上执行，并使用 ``BEGIN IMMEDIATE`` 保证
「检查状态 → 写入 → 追加事件」在同一事务内完成。
"""
from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import json
from pathlib import Path
import re
import secrets
import sqlite3
import uuid

from ..config import production_mode
from .. import buyer_identity
from .. import model_anonymity as anonymity
from ..errors import ApiError
from ..multitenant.wechat_pay import WechatNativeProvider, env_config
from .licensing import (
    MarketLicenseError,
    device_hash,
    sign_market_license,
    verify_market_license,
    version_less,
    watermark_code,
    watermark_manifest,
)

TZ_UTC_8 = timezone(timedelta(hours=8))
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
VERSION_RE = re.compile(r"^[0-9A-Za-z][0-9A-Za-z._-]{0,39}$")
REQUIRED_AGREEMENTS = ("security", "ip", "original", "repost", "interpretation")
MATERIAL_KINDS = (
    "ip_proof", "test_report", "authorization_letter",
    "source_ownership", "privacy_policy", "other",
)
MATERIAL_LABELS = {
    "ip_proof": "权属证明",
    "test_report": "自测报告",
    "authorization_letter": "官方授权书",
    "source_ownership": "源码权属与全解授权证明",
    "privacy_policy": "隐私政策",
    "other": "其他材料",
}
SLOT_MATERIALS = {
    "desktop_build": ("authorization_letter", "test_report"),
    "desktop_source": ("source_ownership", "authorization_letter"),
}
DEFAULT_MATERIALS = ("ip_proof", "test_report")
REJECT_REASONS = (
    "CONTENT_POLICY", "IP_RISK", "MATERIAL_MISSING", "SECURITY_RISK",
    "TECH_UNUSABLE", "MISLEADING_CLAIM",
)
REJECT_REASON_LABELS = {
    "CONTENT_POLICY": "内容不符合市场规范",
    "IP_RISK": "权属或授权存在风险",
    "MATERIAL_MISSING": "备案材料缺失或无效",
    "SECURITY_RISK": "安全风险未消除",
    "TECH_UNUSABLE": "无法安装或无法运行",
    "MISLEADING_CLAIM": "夸大宣传或能力描述不实",
}
OFFICIAL_AUTHOR_ID = "mkt_author_official"
PAYMENT_PROVIDER_SANDBOX = "sandbox"
PAYMENT_PROVIDER_WECHAT = "wechat"
PAYMENT_MIGRATION_PATH = Path(__file__).with_name("migrations") / "002_buyer_identity_payment.sql"
# 002 迁移的落库项：`migrate_marketplace` 只执行 `001_marketplace.sql`（`db.py` 不在
# 本次改动范围内），所以这里用「先查列再补、建表用 IF NOT EXISTS」的同样语义幂等落地；
# `002_buyer_identity_payment.sql` 是同一份 DDL 的声明式副本，改一处必须同步另一处。
PAYMENT_ORDER_COLUMNS = (
    ("market_orders", "buyer_identity_id", "TEXT"),
    ("market_orders", "provider_order_id", "TEXT"),
)
BUYER_TOKEN_COLUMNS = (
    ("market_buyer_tokens", "order_id", "VARCHAR(191) NOT NULL DEFAULT ''"),
)
PAYMENT_SCHEMA = """
CREATE TABLE IF NOT EXISTS market_payment_events (
    provider TEXT NOT NULL,
    event_id TEXT NOT NULL,
    order_id VARCHAR(191) NOT NULL DEFAULT '',
    payload_hash VARCHAR(191) NOT NULL DEFAULT '',
    received_at TEXT NOT NULL,
    PRIMARY KEY (provider, event_id)
);
CREATE TABLE IF NOT EXISTS market_settings_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    setting TEXT NOT NULL,
    old_value VARCHAR(191) NOT NULL DEFAULT '',
    new_value VARCHAR(191) NOT NULL DEFAULT '',
    at TEXT NOT NULL,
    actor VARCHAR(191) NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_market_payment_events_order
    ON market_payment_events (order_id, received_at DESC);
"""


def ensure_payment_schema(connection: sqlite3.Connection) -> None:
    """幂等补齐 002：订单归属/渠道单号列、回调幂等表、设置变更审计表。

    必须在 `BEGIN IMMEDIATE` 之前调用 —— `executescript` 会先提交挂起事务。
    """
    columns = {
        row[1] for row in connection.execute("PRAGMA table_info(market_orders)").fetchall()
    }
    for table, column, ddl in PAYMENT_ORDER_COLUMNS:
        if column in columns:
            continue
        connection.execute(f"ALTER TABLE {table} ADD COLUMN {column} {ddl}")
    token_columns = {
        row[1] for row in connection.execute("PRAGMA table_info(market_buyer_tokens)").fetchall()
    }
    for table, column, ddl in BUYER_TOKEN_COLUMNS:
        if column not in token_columns:
            connection.execute(f"ALTER TABLE {table} ADD COLUMN {column} {ddl}")
            # 与 db._ensure_columns 相同：无法区分旧匿名令牌和账号级令牌，
            # 首次补列时全部吊销，避免继续持有邮箱级权限。
            connection.execute(
                "UPDATE market_buyer_tokens "
                "SET revoked_at=COALESCE(revoked_at, CURRENT_TIMESTAMP) WHERE order_id=''"
            )
    connection.executescript(PAYMENT_SCHEMA)


def now_shanghai() -> str:
    return datetime.now(TZ_UTC_8).isoformat(timespec="seconds")


def new_id(prefix: str) -> str:
    return f"{prefix}_{uuid.uuid4().hex[:20]}"


def loads(value: str | None, default):
    try:
        return json.loads(value) if value else default
    except (TypeError, ValueError):
        return default


def normalize_email(value: str) -> str:
    value = (value or "").strip().lower()
    if not EMAIL_RE.fullmatch(value):
        raise ApiError(422, "EMAIL_INVALID", "邮箱格式无效")
    return value


def token_digest(raw: str) -> str:
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def privacy_digest(settings, value: str) -> str:
    return hashlib.sha256((settings.privacy_salt + (value or "")).encode("utf-8")).hexdigest()


def issue_buyer_token(
    connection: sqlite3.Connection, buyer_email: str, at: str | None = None,
    order_id: str | None = None,
) -> str:
    """签发买家令牌；匿名新订单必须绑定 order_id，登录且邮箱匹配的流程可使用账号级令牌。"""
    raw = secrets.token_urlsafe(32)
    connection.execute(
        "INSERT INTO market_buyer_tokens (id, buyer_email, token_hash, created_at, order_id) "
        "VALUES (?, ?, ?, ?, ?)",
        (new_id("mkt_btok"), buyer_email, token_digest(raw), at or now_shanghai(), order_id or ""),
    )
    return raw


def buyer_by_token(connection: sqlite3.Connection, raw_token: str) -> sqlite3.Row:
    if not raw_token:
        raise ApiError(401, "BUYER_TOKEN_REQUIRED", "需要买家令牌")
    row = connection.execute(
        "SELECT * FROM market_buyer_tokens WHERE token_hash=? AND revoked_at IS NULL",
        (token_digest(raw_token),),
    ).fetchone()
    if row is None:
        raise ApiError(401, "BUYER_TOKEN_INVALID", "买家令牌无效或已吊销")
    return row


def download_entitlement(
    connection: sqlite3.Connection, buyer_email: str, product_id: str,
    order_id: str | None = None,
):
    """买家对某商品的有效下载权益；退款中/已吊销不返回。

    ``order_id`` 非空时表示匿名订单级令牌，只能检查该订单的许可。
    """
    order_clause = " AND l.order_id=?" if order_id else ""
    params = (buyer_email, product_id, order_id) if order_id else (buyer_email, product_id)
    row = connection.execute(
        """SELECT l.*, o.status AS order_status, o.refund_requested_at
        FROM market_licenses l JOIN market_orders o ON o.id=l.order_id
        WHERE l.buyer_email=? AND l.product_id=? AND l.status='active'"""
        + order_clause
        + " ORDER BY l.issued_at DESC LIMIT 1",
        params,
    ).fetchone()
    if row is None or row["refund_requested_at"]:
        return None
    return row


def author_view(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"], "kind": row["kind"], "display_name": row["display_name"],
        "legal_name": row["legal_name"], "contact_email": row["contact_email"],
        "phone": row["phone"], "country": row["country"], "id_type": row["id_type"],
        "id_last4": row["id_last4"], "payout_ref": row["payout_ref"],
        "status": row["status"], "created_at": row["created_at"], "verified_at": row["verified_at"],
    }


def agreement_view(row: sqlite3.Row) -> dict:
    return {
        "code": row["code"], "version": row["version"], "title": row["title"],
        "body": row["body"], "body_sha256": row["body_sha256"],
        "effective_at": row["effective_at"], "retired_at": row["retired_at"],
    }


def signature_view(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"], "code": row["code"], "version": row["version"],
        "signer_name": row["signer_name"], "body_sha256": row["body_sha256"],
        "evidence_sha256": row["evidence_sha256"], "signed_at": row["signed_at"],
    }


def latest_version_row(connection: sqlite3.Connection, product_id: str):
    return connection.execute(
        "SELECT * FROM market_product_versions WHERE product_id=? ORDER BY created_at DESC, version DESC LIMIT 1",
        (product_id,),
    ).fetchone()


def version_view(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"], "version": row["version"], "filename": row["original_filename"],
        "size": row["size"], "sha256": row["sha256"], "changelog": row["changelog"],
        "min_client": row["min_client"], "scan_status": row["scan_status"], "created_at": row["created_at"],
    }


def public_version_view(row: sqlite3.Row) -> dict:
    """公开版本投影：不返回 filename / sha256 / scan_status 等下载凭据字段。"""
    return {
        "version": row["version"], "changelog": row["changelog"],
        "min_client": row["min_client"], "size": row["size"], "created_at": row["created_at"],
    }


def product_view(
    row: sqlite3.Row,
    author: sqlite3.Row | None = None,
    version: sqlite3.Row | None = None,
    *,
    public_version: bool = False,
) -> dict:
    return {
        "id": row["id"], "author_id": row["author_id"],
        "author_name": author["display_name"] if author is not None else "",
        "author_kind": author["kind"] if author is not None else "",
        "slot": row["slot"], "title": row["title"], "summary": row["summary"],
        "license_mode": row["license_mode"], "status": row["status"],
        "current_version": row["current_version"],
        "reject_reason_code": row["reject_reason_code"],
        "reject_reason": REJECT_REASON_LABELS.get(row["reject_reason_code"], ""),
        "reject_note": row["reject_note"], "rejected_at": row["rejected_at"],
        "submitted_at": row["submitted_at"], "approved_at": row["approved_at"],
        "published_at": row["published_at"], "first_published_at": row["first_published_at"],
        "delisted_at": row["delisted_at"], "delist_reason": row["delist_reason"],
        "version": (
            (public_version_view(version) if public_version else version_view(version))
            if version is not None else None
        ),
        "created_at": row["created_at"], "updated_at": row["updated_at"],
    }


def tier_view(
    row: sqlite3.Row,
    perks: list[sqlite3.Row],
    models: dict[str, dict] | None = None,
    *,
    public: bool = True,
) -> dict:
    raw_grants = loads(row["model_grants_json"], [])
    lookup = models or {}
    # 市场授权与商品页同源：授权里出现的 ID 必须和商品页展示的一致，
    # 否则买家会看到「买了 2 个模型、授权里 0 个」。
    grants = list(raw_grants)
    return {
        "id": row["id"], "code": row["code"], "name": row["name"],
        "price_cents": row["price_cents"], "price": row["price_cents"] / 100,
        "currency": row["currency"], "license_scope": row["license_scope"],
        "seats": row["seats"], "max_devices": row["max_devices"],
        "transferable": bool(row["transferable"]), "resale_allowed": bool(row["resale_allowed"]),
        "share_bps": row["share_bps"], "features": loads(row["features_json"], []),
        "model_grants": grants,
        "model_grants_detail": [
            lookup.get(model_id) or {
                "id": model_id, "display_name": model_id, "vendor": "",
                "region": "", "status": "unknown", "source": "missing",
            }
            for model_id in grants
        ],
        "model_grants_hidden": 0,
        "offline_grace_seconds": row["offline_grace_seconds"],
        "watermark_level": row["watermark_level"],
        "perks": [
            {
                "id": perk["id"], "kind": perk["kind"], "code": perk["code"], "name": perk["name"],
                "quantity": perk["quantity"], "validity_days": perk["validity_days"], "note": perk["note"],
            }
            for perk in perks
        ],
    }


def gateway_models(connection: sqlite3.Connection) -> dict[str, dict]:
    """从网关已启用渠道读取模型清单；只保留对外身份，不上送 provider / upstream。"""
    try:
        rows = connection.execute(
            "SELECT provider, models_json FROM gw_channels WHERE enabled=1 ORDER BY priority DESC, id"
        ).fetchall()
    except sqlite3.OperationalError:
        return {}
    result: dict[str, dict] = {}
    for row in rows:
        for item in loads(row["models_json"], []):
            public_id = str(item.get("public_id") or "").strip()
            if not public_id or public_id in result:
                continue
            if anonymity.contains_upstream_identity(public_id):
                continue
            result[public_id] = {
                "id": public_id,
                "display_name": anonymity.public_display_name(public_id, item.get("display_name")),
                "vendor": anonymity.PUBLIC_VENDOR,
            }
    return result


def model_index(connection: sqlite3.Connection) -> dict[str, dict]:
    """网关真实清单优先，market_models 补充展示名与地区。"""
    try:
        catalog_rows = connection.execute("SELECT * FROM market_models").fetchall()
    except sqlite3.OperationalError:
        catalog_rows = []
    items: dict[str, dict] = {}
    for row in catalog_rows:
        # 市场是第三方商品目录：商品页展示的就是卖家声明的真实模型与厂商，
        # 这里再套云端目录的匿名化会让同一个 ID 在商品页可见、在授权里消失。
        items[row["id"]] = {
            "id": row["id"], "display_name": row["display_name"], "vendor": row["vendor"],
            "region": row["region"], "status": row["status"], "source": "catalog",
        }
    for public_id, gateway in gateway_models(connection).items():
        base = items.get(public_id, {})
        items[public_id] = {
            "id": public_id,
            "display_name": gateway["display_name"] or base.get("display_name") or public_id,
            "vendor": anonymity.PUBLIC_VENDOR,
            "region": base.get("region", ""),
            "status": base.get("status", "active"),
            "source": "gateway",
        }
    return items


def model_catalog(connection: sqlite3.Connection) -> list[dict]:
    return sorted(
        model_index(connection).values(),
        key=lambda item: (item.get("region") or "", item.get("vendor") or "", item["id"]),
    )


# ---------------------------------------------------------------------------
# 作者 / 协议
# ---------------------------------------------------------------------------
def register_author(connection: sqlite3.Connection, settings, payload: dict) -> dict:
    email = normalize_email(payload["contact_email"])
    display_name = payload["display_name"].strip()
    legal_name = payload["legal_name"].strip()
    if not display_name or not legal_name:
        raise ApiError(422, "AUTHOR_PROFILE_INCOMPLETE", "主体名称与法定名称不能为空")
    id_last4 = (payload.get("id_last4") or "").strip()
    if id_last4 and len(id_last4) < 4:
        raise ApiError(422, "AUTHOR_ID_INVALID", "证件尾号至少 4 位，且不要上传完整证件号")
    if not (payload.get("payout_ref") or "").strip():
        raise ApiError(422, "AUTHOR_PAYOUT_REQUIRED", "必须登记结算账户引用")
    if connection.execute("SELECT 1 FROM market_authors WHERE contact_email=?", (email,)).fetchone():
        raise ApiError(409, "AUTHOR_EXISTS", "该邮箱已登记为上传者")
    author_id = new_id("mkt_author")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        """INSERT INTO market_authors
        (id, kind, display_name, legal_name, contact_email, phone, country, id_type, id_last4,
         payout_ref, status, created_at, verified_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', ?, NULL)""",
        (
            author_id, payload["kind"], display_name, legal_name, email,
            (payload.get("phone") or "").strip(), (payload.get("country") or "CN").strip(),
            (payload.get("id_type") or "").strip(), id_last4,
            payload["payout_ref"].strip(), at,
        ),
    )
    raw_token = secrets.token_urlsafe(32)
    connection.execute(
        "INSERT INTO market_author_tokens (id, author_id, token_hash, created_at) VALUES (?, ?, ?, ?)",
        (new_id("mkt_atok"), author_id, token_digest(raw_token), at),
    )
    row = connection.execute("SELECT * FROM market_authors WHERE id=?", (author_id,)).fetchone()
    connection.commit()
    result = author_view(row)
    result["author_token"] = raw_token
    result["agreements_required"] = list(REQUIRED_AGREEMENTS)
    result["token_note"] = "author_token 只返回一次，请立即保存"
    return result


def author_by_token(connection: sqlite3.Connection, raw_token: str) -> sqlite3.Row:
    if not raw_token:
        raise ApiError(401, "AUTHOR_TOKEN_REQUIRED", "需要上传者令牌")
    row = connection.execute(
        "SELECT a.* FROM market_author_tokens t JOIN market_authors a ON a.id=t.author_id "
        "WHERE t.token_hash=? AND t.revoked_at IS NULL AND a.status='active'",
        (token_digest(raw_token),),
    ).fetchone()
    if row is None:
        raise ApiError(401, "AUTHOR_TOKEN_INVALID", "上传者令牌无效或已吊销")
    return row


def current_agreements(connection: sqlite3.Connection) -> list[sqlite3.Row]:
    return connection.execute(
        "SELECT * FROM market_agreement_versions WHERE retired_at IS NULL ORDER BY code"
    ).fetchall()


def sign_agreement(connection: sqlite3.Connection, settings, author: sqlite3.Row, payload: dict, request) -> dict:
    code = payload["code"]
    version = payload["version"]
    row = connection.execute(
        "SELECT * FROM market_agreement_versions WHERE code=? AND version=? AND retired_at IS NULL",
        (code, version),
    ).fetchone()
    if row is None:
        raise ApiError(409, "AGREEMENT_VERSION_STALE", "协议版本不存在或已失效，请刷新后重新签署")
    signer_name = payload["signer_name"].strip()
    if not signer_name:
        raise ApiError(422, "AGREEMENT_SIGNER_REQUIRED", "必须填写签署人姓名")
    if payload.get("confirmed") is not True:
        raise ApiError(422, "AGREEMENT_CONFIRM_REQUIRED", "必须显式确认已阅读并同意协议")
    signed_at = now_shanghai()
    evidence = hashlib.sha256(
        f"{author['id']}|{code}|{version}|{row['body_sha256']}|{signer_name}|{signed_at}".encode("utf-8")
    ).hexdigest()
    signature_id = new_id("mkt_sig")
    connection.execute("BEGIN IMMEDIATE")
    try:
        connection.execute(
            """INSERT INTO market_agreement_signatures
            (id, author_id, code, version, signer_name, body_sha256, evidence_sha256, signed_at, ip_hash, ua_hash)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                signature_id, author["id"], code, version, signer_name, row["body_sha256"], evidence,
                signed_at, privacy_digest(settings, request.client.host if request.client else ""),
                privacy_digest(settings, request.headers.get("user-agent", "")),
            ),
        )
    except sqlite3.IntegrityError as exc:
        connection.rollback()
        raise ApiError(409, "AGREEMENT_ALREADY_SIGNED", "该协议版本已签署，无需重复签署") from exc
    connection.commit()
    return {
        "id": signature_id, "code": code, "version": version, "signer_name": signer_name,
        "body_sha256": row["body_sha256"], "evidence_sha256": evidence, "signed_at": signed_at,
    }


def signature_status(connection: sqlite3.Connection, author_id: str) -> list[dict]:
    result = []
    for row in current_agreements(connection):
        signature = connection.execute(
            "SELECT * FROM market_agreement_signatures WHERE author_id=? AND code=? AND version=?",
            (author_id, row["code"], row["version"]),
        ).fetchone()
        result.append({
            "code": row["code"], "version": row["version"], "title": row["title"],
            "signed": signature is not None,
            "signature": signature_view(signature) if signature is not None else None,
        })
    return result


def missing_agreements(connection: sqlite3.Connection, author_id: str) -> list[str]:
    return [item["code"] for item in signature_status(connection, author_id) if not item["signed"]]


# ---------------------------------------------------------------------------
# 商品 / 材料 / 审核
# ---------------------------------------------------------------------------
def get_product(connection: sqlite3.Connection, product_id: str) -> sqlite3.Row:
    row = connection.execute("SELECT * FROM market_products WHERE id=?", (product_id,)).fetchone()
    if row is None:
        raise ApiError(404, "PRODUCT_NOT_FOUND", "商品不存在")
    return row


def assert_product_owner(product: sqlite3.Row, actor: dict) -> None:
    if actor["kind"] == "admin":
        return
    if product["author_id"] != actor["author_id"]:
        raise ApiError(404, "PRODUCT_NOT_FOUND", "商品不存在")


def required_materials(slot: str) -> tuple[str, ...]:
    return SLOT_MATERIALS.get(slot, DEFAULT_MATERIALS)


def create_product(connection: sqlite3.Connection, actor: dict, payload: dict) -> dict:
    license_mode = payload.get("license_mode", "third_party")
    if license_mode == "official" and actor["kind"] != "admin":
        raise ApiError(403, "OFFICIAL_PRODUCT_FORBIDDEN", "官方商品只能由平台管理员创建")
    author_id = OFFICIAL_AUTHOR_ID if license_mode == "official" else actor["author_id"]
    if author_id is None:
        raise ApiError(403, "AUTHOR_REQUIRED", "需要上传者身份")
    author = connection.execute("SELECT * FROM market_authors WHERE id=?", (author_id,)).fetchone()
    if author is None:
        raise ApiError(409, "AUTHOR_NOT_FOUND", "上传者主体不存在")
    product_id = new_id("mkt_prd")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        """INSERT INTO market_products
        (id, author_id, slot, title, summary, license_mode, status, current_version,
         created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, 'draft', NULL, ?, ?)""",
        (
            product_id, author_id, payload["slot"], payload["title"].strip(),
            (payload.get("summary") or "").strip(), license_mode, at, at,
        ),
    )
    connection.commit()
    row = get_product(connection, product_id)
    return product_view(row, author)


def record_version(connection: sqlite3.Connection, product: sqlite3.Row, payload: dict) -> dict:
    version = payload["version"].strip()
    if not VERSION_RE.fullmatch(version) or ".." in version:
        raise ApiError(422, "VERSION_INVALID", "版本号非法")
    existing = connection.execute(
        "SELECT 1 FROM market_product_versions WHERE product_id=? AND version=?",
        (product["id"], version),
    ).fetchone()
    if existing:
        raise ApiError(409, "VERSION_EXISTS", "该版本已上传")
    version_id = new_id("mkt_ver")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        """INSERT INTO market_product_versions
        (id, product_id, version, original_filename, stored_filename, size, sha256, changelog,
         min_client, scan_status, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'passed', ?)""",
        (
            version_id, product["id"], version, payload["original_filename"], payload["stored_filename"],
            payload["size"], payload["sha256"], (payload.get("changelog") or "").strip(),
            payload.get("min_client") or "0.0.0", at,
        ),
    )
    current = product["current_version"]
    if not current or version_less(current, version):
        connection.execute(
            "UPDATE market_products SET current_version=?, updated_at=? WHERE id=?",
            (version, at, product["id"]),
        )
    connection.commit()
    row = connection.execute("SELECT * FROM market_product_versions WHERE id=?", (version_id,)).fetchone()
    return version_view(row)


def record_material(connection: sqlite3.Connection, product: sqlite3.Row, payload: dict) -> dict:
    kind = payload["kind"]
    if kind not in MATERIAL_KINDS:
        raise ApiError(422, "MATERIAL_KIND_INVALID", "材料类型非法")
    existing = connection.execute(
        "SELECT * FROM market_product_materials WHERE product_id=? AND kind=?",
        (product["id"], kind),
    ).fetchone()
    if existing:
        raise ApiError(
            409, "MATERIAL_ALREADY_FILED",
            f"{MATERIAL_LABELS[kind]}已一次性备案，不能重复提交；如需更正请联系平台人工处理",
        )
    material_id = new_id("mkt_mat")
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        """INSERT INTO market_product_materials
        (id, product_id, kind, original_filename, stored_filename, size, sha256, note, filed_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
        (
            material_id, product["id"], kind, payload["original_filename"], payload["stored_filename"],
            payload["size"], payload["sha256"], (payload.get("note") or "").strip(), now_shanghai(),
        ),
    )
    connection.commit()
    return {
        "id": material_id, "kind": kind, "label": MATERIAL_LABELS[kind],
        "note": payload.get("note", ""), "sha256": payload["sha256"],
        "filed_at": now_shanghai(), "once_only": True,
    }


def submit_product(connection: sqlite3.Connection, product: sqlite3.Row, actor: dict) -> dict:
    if product["status"] not in {"draft", "rejected"}:
        raise ApiError(409, "PRODUCT_STATUS_INVALID", "只有草稿或已驳回的商品可以提审")
    author = connection.execute("SELECT * FROM market_authors WHERE id=?", (product["author_id"],)).fetchone()
    if author is None:
        raise ApiError(409, "AUTHOR_NOT_FOUND", "上传者主体不存在")
    if not author["legal_name"] or not author["id_last4"] or not author["payout_ref"]:
        raise ApiError(409, "AUTHOR_PROFILE_INCOMPLETE", "上传者信息登记不完整，无法提审")
    missing = missing_agreements(connection, author["id"])
    if missing:
        raise ApiError(409, "AGREEMENTS_MISSING", f"以下协议未签署：{', '.join(missing)}")
    version = latest_version_row(connection, product["id"])
    if version is None:
        raise ApiError(409, "VERSION_REQUIRED", "至少上传一个可分发版本后才能提审")
    filed = {
        row["kind"] for row in connection.execute(
            "SELECT kind FROM market_product_materials WHERE product_id=?", (product["id"],)
        ).fetchall()
    }
    need = required_materials(product["slot"])
    absent = [MATERIAL_LABELS[item] for item in need if item not in filed]
    if absent:
        raise ApiError(409, "MATERIALS_MISSING", f"缺少必备备案材料：{'、'.join(absent)}")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        """UPDATE market_products SET status='pending_review', submitted_at=?, updated_at=?,
        reject_reason_code='', reject_note='', rejected_at=NULL WHERE id=?""",
        (at, at, product["id"]),
    )
    connection.execute(
        """INSERT INTO market_review_events
        (product_id, at, actor, action, from_status, to_status, reason_code, note)
        VALUES (?, ?, ?, 'submit', ?, 'pending_review', '', ?)""",
        (product["id"], at, actor["actor_id"], product["status"], "上传者提交审核"),
    )
    connection.commit()
    row = get_product(connection, product["id"])
    return product_view(row, author, version)


def review_product(connection: sqlite3.Connection, product: sqlite3.Row, actor: dict, decision: str, reason_code: str, note: str) -> dict:
    if product["status"] != "pending_review":
        raise ApiError(409, "PRODUCT_NOT_PENDING", "只有待审商品可以审核")
    at = now_shanghai()
    if decision == "reject":
        if reason_code not in REJECT_REASONS:
            raise ApiError(422, "REJECT_REASON_REQUIRED", "驳回必须选择原因码")
        if len((note or "").strip()) < 5:
            raise ApiError(422, "REJECT_NOTE_REQUIRED", "驳回必须填写至少 5 字的说明，供上传者查看")
        connection.execute("BEGIN IMMEDIATE")
        connection.execute(
            "UPDATE market_products SET status='rejected', rejected_at=?, reject_reason_code=?, "
            "reject_note=?, updated_at=? WHERE id=?",
            (at, reason_code, note.strip(), at, product["id"]),
        )
        connection.execute(
            """INSERT INTO market_review_events
            (product_id, at, actor, action, from_status, to_status, reason_code, note)
            VALUES (?, ?, ?, 'reject', 'pending_review', 'rejected', ?, ?)""",
            (product["id"], at, actor["actor_id"], reason_code, note.strip()),
        )
        connection.commit()
    else:
        connection.execute("BEGIN IMMEDIATE")
        connection.execute(
            "UPDATE market_products SET status='approved', approved_at=?, updated_at=?, "
            "reject_reason_code='', reject_note='', rejected_at=NULL WHERE id=?",
            (at, at, product["id"]),
        )
        connection.execute(
            """INSERT INTO market_review_events
            (product_id, at, actor, action, from_status, to_status, reason_code, note)
            VALUES (?, ?, ?, 'approve', 'pending_review', 'approved', '', ?)""",
            (product["id"], at, actor["actor_id"], note.strip()),
        )
        connection.commit()
    row = get_product(connection, product["id"])
    author = connection.execute("SELECT * FROM market_authors WHERE id=?", (row["author_id"],)).fetchone()
    return product_view(row, author, latest_version_row(connection, row["id"]))


def publish_product(connection: sqlite3.Connection, product: sqlite3.Row, actor: dict, note: str = "") -> dict:
    if product["status"] != "approved":
        raise ApiError(409, "PRODUCT_NOT_APPROVED", "只有审核通过的商品可以上架")
    version = latest_version_row(connection, product["id"])
    if version is None:
        raise ApiError(409, "VERSION_REQUIRED", "商品没有可分发版本")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        "UPDATE market_products SET status='published', published_at=?, "
        "first_published_at=COALESCE(first_published_at, ?), updated_at=?, current_version=? WHERE id=?",
        (at, at, at, version["version"], product["id"]),
    )
    connection.execute(
        """INSERT INTO market_review_events
        (product_id, at, actor, action, from_status, to_status, reason_code, note)
        VALUES (?, ?, ?, 'publish', 'approved', 'published', '', ?)""",
        (product["id"], at, actor["actor_id"], note or "审核通过后上架"),
    )
    connection.commit()
    row = get_product(connection, product["id"])
    author = connection.execute("SELECT * FROM market_authors WHERE id=?", (row["author_id"],)).fetchone()
    return product_view(row, author, version)


def delist_product(connection: sqlite3.Connection, product: sqlite3.Row, actor: dict, reason: str) -> dict:
    if product["status"] not in {"published", "approved"}:
        raise ApiError(409, "PRODUCT_STATUS_INVALID", "只有已上架或已通过的商品可以下架")
    if len(reason.strip()) < 5:
        raise ApiError(422, "DELIST_REASON_REQUIRED", "下架必须填写原因")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        "UPDATE market_products SET status='delisted', delisted_at=?, delist_reason=?, updated_at=? WHERE id=?",
        (at, reason.strip(), at, product["id"]),
    )
    connection.execute(
        """INSERT INTO market_review_events
        (product_id, at, actor, action, from_status, to_status, reason_code, note)
        VALUES (?, ?, ?, 'delist', ?, 'delisted', '', ?)""",
        (product["id"], at, actor["actor_id"], product["status"], reason.strip()),
    )
    connection.commit()
    row = get_product(connection, product["id"])
    author = connection.execute("SELECT * FROM market_authors WHERE id=?", (row["author_id"],)).fetchone()
    return product_view(row, author, latest_version_row(connection, row["id"]))


def create_tier(connection: sqlite3.Connection, product: sqlite3.Row, payload: dict) -> dict:
    if product["status"] in {"published"}:
        raise ApiError(409, "PRODUCT_LOCKED", "已上架商品不能新增档位，请先下架或提交新版本")
    model_grants = payload.get("model_grants") or []
    if not isinstance(model_grants, list) or any(not isinstance(item, str) for item in model_grants):
        raise ApiError(422, "MODEL_GRANTS_INVALID", "model_grants 必须是模型 id 数组")
    for model_id in model_grants:
        row = connection.execute(
            "SELECT 1 FROM market_models WHERE id=? AND status IN ('active','preview')", (model_id,)
        ).fetchone()
        if row is None:
            raise ApiError(422, "MODEL_UNKNOWN", f"模型目录中不存在可用模型：{model_id}")
    perks = payload.get("perks") or []
    for perk in perks:
        if perk.get("kind") not in {"consumable", "entitlement"}:
            raise ApiError(422, "PERK_KIND_INVALID", "赠品必须区分 consumable 或 entitlement")
    tier_id = new_id("mkt_tier")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    try:
        connection.execute(
            """INSERT INTO market_tiers
            (id, product_id, code, name, price_cents, currency, license_scope, seats, max_devices,
             transferable, resale_allowed, share_bps, features_json, model_grants_json,
             offline_grace_seconds, watermark_level, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                tier_id, product["id"], payload["code"].strip(), payload["name"].strip(),
                payload["price_cents"], payload.get("currency", "CNY"), payload.get("license_scope", "personal"),
                payload.get("seats", 1), payload.get("max_devices", 1),
                1 if payload.get("transferable") else 0, 1 if payload.get("resale_allowed") else 0,
                payload["share_bps"], json.dumps(payload.get("features") or [], ensure_ascii=False),
                json.dumps(model_grants, ensure_ascii=False), payload.get("offline_grace_seconds", 604800),
                payload.get("watermark_level", "standard"), at,
            ),
        )
        for perk in perks:
            connection.execute(
                """INSERT INTO market_perks (id, tier_id, kind, code, name, quantity, validity_days, note)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
                (
                    new_id("mkt_perk"), tier_id, perk["kind"], perk["code"].strip(), perk["name"].strip(),
                    perk.get("quantity", 1), perk.get("validity_days", 0), (perk.get("note") or "").strip(),
                ),
            )
    except sqlite3.IntegrityError as exc:
        connection.rollback()
        raise ApiError(409, "TIER_EXISTS", "档位编码重复") from exc
    connection.commit()
    row = connection.execute("SELECT * FROM market_tiers WHERE id=?", (tier_id,)).fetchone()
    return tier_view(
        row,
        connection.execute("SELECT * FROM market_perks WHERE tier_id=?", (tier_id,)).fetchall(),
        model_index(connection),
        public=False,
    )


def list_tiers(connection: sqlite3.Connection, product_id: str, *, public: bool = True) -> list[dict]:
    rows = connection.execute("SELECT * FROM market_tiers WHERE product_id=? ORDER BY price_cents", (product_id,)).fetchall()
    models = model_index(connection)
    return [
        tier_view(
            row,
            connection.execute("SELECT * FROM market_perks WHERE tier_id=? ORDER BY kind, code", (row["id"],)).fetchall(),
            models,
            public=public,
        )
        for row in rows
    ]


def available_payment_methods() -> list[dict]:
    """当前服务端真正可用的支付渠道；顺序即前端选择顺序（微信优先、沙箱仅开发兜底）。

    判据与 `pay_order()` 完全一致，避免出现「列表里点得动、发起来 503」的假渠道：
    - 微信：`wechat_pay.env_config()` 六项配置齐全才列出（生产同样依赖它）；
    - 余额：尚未接入任何实现，不列（列出来只会在支付时 501）；
    - 沙箱：仅非生产环境列出；生产环境 `pay_order` 会 fail-closed 503，这里同样不返回。
    """
    methods: list[dict] = []
    if env_config() is not None:
        methods.append({
            "provider": PAYMENT_PROVIDER_WECHAT,
            "label": "微信支付（Native 扫码）",
        })
    if not production_mode():
        methods.append({
            "provider": PAYMENT_PROVIDER_SANDBOX,
            "label": "沙箱模拟（开发环境，不产生扣款）",
        })
    return methods


def product_detail(
    connection: sqlite3.Connection,
    product_id: str,
    include_private: bool,
    include_download: bool = False,
) -> dict:
    row = get_product(connection, product_id)
    if not include_private and row["status"] != "published":
        raise ApiError(404, "PRODUCT_NOT_FOUND", "商品不存在或未上架")
    author = connection.execute("SELECT * FROM market_authors WHERE id=?", (row["author_id"],)).fetchone()
    versions = connection.execute(
        "SELECT * FROM market_product_versions WHERE product_id=? ORDER BY created_at DESC", (product_id,)
    ).fetchall()
    full_versions = include_private or include_download
    detail = product_view(
        row, author, versions[0] if versions else None, public_version=not full_versions
    )
    detail["versions"] = [
        version_view(item) if full_versions else public_version_view(item) for item in versions
    ]
    detail["tiers"] = list_tiers(connection, product_id, public=not include_private)
    detail["download"] = {
        "available": bool(include_download),
        "reason": "" if include_download else "需要购买且许可有效",
    }
    # 只读的可用渠道：前端据此选择支付方式，不写死 provider（否则生产必 503）。
    detail["payments"] = {"methods": available_payment_methods()}
    if include_private:
        detail["signature_status"] = signature_status(connection, row["author_id"])
        detail["materials"] = [
            {
                "kind": item["kind"], "label": MATERIAL_LABELS.get(item["kind"], item["kind"]),
                "note": item["note"], "sha256": item["sha256"], "filed_at": item["filed_at"],
            }
            for item in connection.execute(
                "SELECT * FROM market_product_materials WHERE product_id=? ORDER BY filed_at", (product_id,)
            ).fetchall()
        ]
        detail["review_events"] = [
            {
                "id": event["id"], "at": event["at"], "actor": event["actor"], "action": event["action"],
                "from_status": event["from_status"], "to_status": event["to_status"],
                "reason_code": event["reason_code"],
                "reason": REJECT_REASON_LABELS.get(event["reason_code"], ""),
                "note": event["note"],
            }
            for event in connection.execute(
                "SELECT * FROM market_review_events WHERE product_id=? ORDER BY at DESC, id DESC", (product_id,)
            ).fetchall()
        ]
        detail["appeals"] = [
            {
                "id": item["id"], "status": item["status"], "statement": item["statement"],
                "created_at": item["created_at"], "decided_at": item["decided_at"],
                "decision_note": item["decision_note"],
            }
            for item in connection.execute(
                "SELECT * FROM market_appeals WHERE product_id=? ORDER BY created_at DESC", (product_id,)
            ).fetchall()
        ]
    return detail


# ---------------------------------------------------------------------------
# 申诉
# ---------------------------------------------------------------------------
def file_appeal(connection: sqlite3.Connection, product: sqlite3.Row, actor: dict, statement: str) -> dict:
    if actor["kind"] != "author" or product["author_id"] != actor["author_id"]:
        raise ApiError(403, "APPEAL_FORBIDDEN", "只有商品上传者可以申诉")
    if product["status"] not in {"rejected", "delisted"}:
        raise ApiError(409, "APPEAL_STATUS_INVALID", "只有被驳回或下架的商品可以申诉")
    if len(statement.strip()) < 20:
        raise ApiError(422, "APPEAL_STATEMENT_TOO_SHORT", "申诉说明至少 20 字")
    open_appeal = connection.execute(
        "SELECT 1 FROM market_appeals WHERE product_id=? AND status='open'", (product["id"],)
    ).fetchone()
    if open_appeal:
        raise ApiError(409, "APPEAL_ALREADY_OPEN", "已有待处理申诉")
    event = connection.execute(
        "SELECT * FROM market_review_events WHERE product_id=? AND action IN ('reject','delist') "
        "ORDER BY at DESC, id DESC LIMIT 1",
        (product["id"],),
    ).fetchone()
    if event is None:
        raise ApiError(409, "APPEAL_EVENT_MISSING", "找不到可申诉的审核记录")
    appeal_id = new_id("mkt_appeal")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        """INSERT INTO market_appeals
        (id, product_id, author_id, review_event_id, statement, status, created_at)
        VALUES (?, ?, ?, ?, ?, 'open', ?)""",
        (appeal_id, product["id"], actor["author_id"], event["id"], statement.strip(), at),
    )
    connection.commit()
    return {"id": appeal_id, "status": "open", "created_at": at}


def decide_appeal(connection: sqlite3.Connection, appeal_id: str, actor: dict, decision: str, note: str) -> dict:
    appeal = connection.execute("SELECT * FROM market_appeals WHERE id=?", (appeal_id,)).fetchone()
    if appeal is None:
        raise ApiError(404, "APPEAL_NOT_FOUND", "申诉不存在")
    if appeal["status"] != "open":
        raise ApiError(409, "APPEAL_CLOSED", "申诉已处理")
    product = get_product(connection, appeal["product_id"])
    at = now_shanghai()
    accepted = decision == "accept"
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        "UPDATE market_appeals SET status=?, decided_at=?, decided_by=?, decision_note=? WHERE id=?",
        ("accepted" if accepted else "denied", at, actor["actor_id"], note.strip(), appeal_id),
    )
    if accepted:
        connection.execute(
            "UPDATE market_products SET status='pending_review', submitted_at=?, updated_at=? WHERE id=?",
            (at, at, product["id"]),
        )
    connection.execute(
        """INSERT INTO market_review_events
        (product_id, at, actor, action, from_status, to_status, reason_code, note)
        VALUES (?, ?, ?, ?, ?, ?, '', ?)""",
        (
            product["id"], at, actor["actor_id"], "appeal_accept" if accepted else "appeal_deny",
            product["status"], "pending_review" if accepted else product["status"], note.strip(),
        ),
    )
    connection.commit()
    return {
        "id": appeal_id, "status": "accepted" if accepted else "denied",
        "product_status": "pending_review" if accepted else product["status"], "decided_at": at,
    }


# ---------------------------------------------------------------------------
# 订单 / 分账 / 许可
# ---------------------------------------------------------------------------
def order_view(row: sqlite3.Row, connection: sqlite3.Connection | None = None) -> dict:
    result = {
        "id": row["id"], "order_no": row["order_no"], "author_id": row["author_id"],
        "product_id": row["product_id"], "tier_id": row["tier_id"],
        "buyer_email": row["buyer_email"], "amount_cents": row["amount_cents"],
        "amount": row["amount_cents"] / 100, "currency": row["currency"],
        "status": row["status"], "provider": row["provider"],
        "created_at": row["created_at"], "paid_at": row["paid_at"],
        "refunded_at": row["refunded_at"], "refund_reason": row["refund_reason"],
    }
    if connection is not None:
        license_row = connection.execute("SELECT * FROM market_licenses WHERE order_id=?", (row["id"],)).fetchone()
        result["license_id"] = license_row["id"] if license_row is not None else None
        result["license_status"] = license_row["status"] if license_row is not None else None
    return result


def create_order(
    connection: sqlite3.Connection, payload: dict, identity_email: str | None = None
) -> tuple[dict, bool]:
    """下单。`identity_email` 是调用方从可信会话解析出的当前登录邮箱（可为空）。

    传了 `identity_email` 时，请求体 `buyer_email` 必须与它同一口径，否则
    403 BUYER_IDENTITY_MISMATCH —— 否则任何人都能拿别人的邮箱下单、再凭订单
    ID 抢先支付（归属校验在 pay_order 里）。
    """
    product = get_product(connection, payload["product_id"])
    if product["status"] != "published":
        raise ApiError(409, "PRODUCT_NOT_PUBLISHED", "商品未上架，不能购买")
    tier = connection.execute(
        "SELECT * FROM market_tiers WHERE id=? AND product_id=?", (payload["tier_id"], product["id"])
    ).fetchone()
    if tier is None:
        raise ApiError(404, "TIER_NOT_FOUND", "档位不存在")
    buyer = normalize_email(payload["buyer_email"])
    if identity_email and buyer_identity.normalize_email(identity_email) != buyer:
        raise ApiError(403, "BUYER_IDENTITY_MISMATCH", "下单邮箱与当前登录身份不一致")
    ensure_payment_schema(connection)
    buyer_identity_id = buyer_identity.identity_id(connection, buyer)
    # 身份行与订单不是同一事务边界：`identity_id` 的 INSERT 已隐式开启事务，
    # 不先提交会让下面的 BEGIN IMMEDIATE 撞上「transaction within a transaction」。
    connection.commit()
    key = (payload.get("idempotency_key") or "").strip() or secrets.token_urlsafe(12)
    existing = connection.execute(
        "SELECT * FROM market_orders WHERE buyer_email=? AND idempotency_key=?", (buyer, key)
    ).fetchone()
    if existing is not None:
        return order_view(existing, connection), True
    order_id = new_id("mkt_ord")
    order_no = f"MKT{datetime.now(TZ_UTC_8).strftime('%Y%m%d%H%M%S')}{uuid.uuid4().hex[:6].upper()}"
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    try:
        connection.execute(
            """INSERT INTO market_orders
            (id, order_no, author_id, product_id, tier_id, buyer_email, buyer_identity_id,
             amount_cents, currency, status, provider, idempotency_key, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'created', 'sandbox', ?, ?)""",
            (
                order_id, order_no, product["author_id"], product["id"], tier["id"], buyer,
                buyer_identity_id, tier["price_cents"], tier["currency"], key, at,
            ),
        )
    except sqlite3.IntegrityError:
        connection.rollback()
        row = connection.execute(
            "SELECT * FROM market_orders WHERE buyer_email=? AND idempotency_key=?", (buyer, key)
        ).fetchone()
        if row is None:
            raise
        return order_view(row, connection), True
    connection.execute(
        "INSERT INTO market_order_events (order_id, at, action, actor, detail_json) VALUES (?, ?, 'create', ?, ?)",
        (order_id, at, buyer, json.dumps({"tier_id": tier["id"]}, ensure_ascii=False)),
    )
    # 只有已登录且邮箱匹配的会话才能拿账号级令牌。匿名下单的邮箱尚未验证，
    # 令牌仅限本次订单，不能凭填写的邮箱读取该买家的其他订单与许可。
    token_order_id = None if identity_email else order_id
    buyer_token = issue_buyer_token(connection, buyer, at, order_id=token_order_id)
    connection.commit()
    row = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
    result = order_view(row, connection)
    result["buyer_token"] = buyer_token
    result["buyer_token_scope"] = "account" if token_order_id is None else "order"
    result["buyer_token_note"] = (
        "buyer_token 只返回一次，请立即保存；购买态接口需要它"
        if token_order_id is None else
        "buyer_token 仅适用于本次订单；邮箱所有权验证后可通过登录会话管理全部购买"
    )
    result["payment_provider"] = "sandbox"
    result["payment_note"] = "沙箱订单：真实支付未接入"
    return result, False


def pay_order(
    connection: sqlite3.Connection, settings, order_id: str, provider: str, actor_email: str
) -> dict:
    """发起支付。`actor_email` 是调用方解析出的可信身份（买家令牌或站点会话）。

    归属判定：非订单买家本人一律 403 NOT_ORDER_OWNER —— 只凭订单 ID 就能替别人
    支付并拿走许可，是「知道订单号就能越权」那一类缺陷。
    """
    ensure_payment_schema(connection)
    order = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
    if order is None:
        raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
    if not buyer_identity.same_owner(connection, actor_email, order["buyer_email"]):
        raise ApiError(403, "NOT_ORDER_OWNER", "只有下单买家本人可以支付该订单")
    if provider == PAYMENT_PROVIDER_SANDBOX:
        # 沙箱支付没有任何扣款动作；生产环境必须拒绝，否则等于免费发许可证与权益。
        if production_mode():
            raise ApiError(
                503, "PAYMENT_NOT_CONFIGURED",
                "生产环境未接入真实支付通道，已拒绝市场沙箱支付（会免费发放许可证）",
            )
        return _pay_sandbox(connection, settings, order)
    if provider == PAYMENT_PROVIDER_WECHAT:
        return _pay_wechat(connection, settings, order)
    raise ApiError(501, "PAYMENT_PROVIDER_NOT_AVAILABLE", "该支付通道未接入")


def _wechat_provider() -> WechatNativeProvider:
    """按真实构造方式装配微信渠道；未配置/证书不可读一律 fail-closed 503。"""
    config = env_config()
    if config is None:
        raise ApiError(
            503, "PAYMENT_NOT_CONFIGURED",
            "微信支付未配置（缺 WECHAT_MCHID/WECHAT_APPID/WECHAT_APIV3_KEY/WECHAT_CERT_PATH/"
            "WECHAT_CERT_SERIAL/WECHAT_NOTIFY_URL），已拒绝创建支付",
        )
    try:
        return WechatNativeProvider(**config)
    except (OSError, ValueError) as exc:
        raise ApiError(503, "PAYMENT_NOT_CONFIGURED", "微信支付商户证书不可用") from exc


def _pay_sandbox(connection: sqlite3.Connection, settings, order: sqlite3.Row) -> dict:
    if order["status"] == "paid":
        payload = _paid_payload(connection, order, replayed=True)
        payload["payment_provider"] = PAYMENT_PROVIDER_SANDBOX
        return payload
    if order["status"] != "created":
        raise ApiError(409, "ORDER_STATUS_INVALID", "订单当前状态不能支付")
    payload = finalize_paid(connection, order, now_shanghai(), settings)
    payload["payment_provider"] = PAYMENT_PROVIDER_SANDBOX
    return payload


def _pay_wechat(connection: sqlite3.Connection, settings, order: sqlite3.Row) -> dict:
    """创建微信 Native 支付并把渠道单号写回订单；权益在回调里发放。"""
    if order["status"] == "paid":
        payload = _paid_payload(connection, order, replayed=True)
        payment = {"code_url": "", "provider_order_id": order["provider_order_id"] or ""}
    elif order["status"] != "created":
        raise ApiError(409, "ORDER_STATUS_INVALID", "订单当前状态不能支付")
    else:
        provider = _wechat_provider()
        product = connection.execute(
            "SELECT title FROM market_products WHERE id=?", (order["product_id"],)
        ).fetchone()
        description = order["order_no"] if product is None else f"{product['title']} {order['order_no']}"
        payment = provider.create_payment(
            {
                "id": order["id"],
                "payable_minor": order["amount_cents"],
                "currency": order["currency"],
                "org_id": order["author_id"],
            },
            description,
        )
        at = now_shanghai()
        connection.execute("BEGIN IMMEDIATE")
        try:
            connection.execute(
                "UPDATE market_orders SET provider=?, provider_order_id=? WHERE id=? AND status='created'",
                (PAYMENT_PROVIDER_WECHAT, payment.get("provider_order_id") or "", order["id"]),
            )
            connection.execute(
                "INSERT INTO market_order_events (order_id, at, action, actor, detail_json) "
                "VALUES (?, ?, 'pay_request', ?, ?)",
                (order["id"], at, PAYMENT_PROVIDER_WECHAT,
                 json.dumps({"code_url": payment.get("code_url", "")}, ensure_ascii=False)),
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
        order = connection.execute("SELECT * FROM market_orders WHERE id=?", (order["id"],)).fetchone()
        payload = {
            "order": order_view(order, connection),
            "license": {"id": None, "status": None, "activation_required": True},
            "unlocked_models": [],
            "grants": [],
            "replayed": False,
            "sandbox": False,
        }
    payload["payment_provider"] = PAYMENT_PROVIDER_WECHAT
    payload["payment"] = {
        "provider": PAYMENT_PROVIDER_WECHAT,
        "code_url": payment.get("code_url", ""),
        "provider_order_id": payment.get("provider_order_id") or (order["provider_order_id"] or ""),
    }
    payload["channel"] = {"mode": PAYMENT_PROVIDER_WECHAT}
    payload["note"] = "扫码支付成功后由微信回调发许可；回调到达前不会发放权益"
    return payload


def finalize_paid(connection: sqlite3.Connection, order: sqlite3.Row, at: str, settings) -> dict:
    """标记已支付并一次性发放许可/赠品/模型解锁/分账台账（沙箱与微信回调共用）。

    幂等：订单已是 paid 时回放现有权益（replayed=True），不重复发放。
    """
    order_id = order["id"]
    connection.execute("BEGIN IMMEDIATE")
    fresh = connection.execute("SELECT status FROM market_orders WHERE id=?", (order_id,)).fetchone()
    if fresh is None:
        connection.rollback()
        raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
    if fresh["status"] == "paid":
        connection.rollback()
        current = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
        return _paid_payload(connection, current, replayed=True)
    if fresh["status"] != "created":
        connection.rollback()
        raise ApiError(409, "ORDER_STATUS_INVALID", "订单当前状态不能支付")
    tier = connection.execute("SELECT * FROM market_tiers WHERE id=?", (order["tier_id"],)).fetchone()
    if tier is None:
        connection.rollback()
        raise ApiError(409, "TIER_NOT_FOUND", "档位已不存在")
    share_bps = tier["share_bps"]
    author_share = order["amount_cents"] * share_bps // 10000
    platform_fee = order["amount_cents"] - author_share
    product_row = connection.execute(
        "SELECT current_version FROM market_products WHERE id=?", (order["product_id"],)
    ).fetchone()
    purchased_version = product_row["current_version"] if product_row is not None else ""
    license_id = new_id("mkt_lic")
    actor = order["provider"] or PAYMENT_PROVIDER_SANDBOX
    try:
        connection.execute(
            "UPDATE market_orders SET status='paid', paid_at=? WHERE id=? AND status='created'",
            (at, order_id),
        )
        connection.execute(
            """INSERT INTO market_ledger_entries
            (id, order_id, product_id, author_id, entry_type, gross_cents, platform_fee_cents,
             author_share_cents, currency, at, note)
            VALUES (?, ?, ?, ?, 'sale', ?, ?, ?, ?, ?, ?)""",
            (
                new_id("mkt_led"), order_id, order["product_id"], order["author_id"], order["amount_cents"],
                platform_fee, author_share, order["currency"], at, f"share_bps={share_bps}",
            ),
        )
        connection.execute(
            """INSERT INTO market_licenses
            (id, order_id, product_id, tier_id, author_id, buyer_email, status, license_key_id,
             version, max_devices, issued_at)
            VALUES (?, ?, ?, ?, ?, ?, 'active', ?, ?, ?, ?)""",
            (
                license_id, order_id, order["product_id"], tier["id"], order["author_id"],
                order["buyer_email"], settings.license_key_id, purchased_version, tier["max_devices"], at,
            ),
        )
        grants = []
        for perk in connection.execute("SELECT * FROM market_perks WHERE tier_id=?", (tier["id"],)).fetchall():
            grant_id = new_id("mkt_grant")
            expires_at = None
            if perk["validity_days"] > 0:
                expires_at = (datetime.now(TZ_UTC_8) + timedelta(days=perk["validity_days"])).isoformat(timespec="seconds")
            connection.execute(
                """INSERT INTO market_grant_ledger
                (id, order_id, product_id, tier_id, buyer_email, perk_code, kind, name, quantity,
                 remaining, validity_days, granted_at, expires_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                (
                    grant_id, order_id, order["product_id"], tier["id"], order["buyer_email"],
                    perk["code"], perk["kind"], perk["name"], perk["quantity"],
                    perk["quantity"] if perk["kind"] == "consumable" else 1,
                    perk["validity_days"], at, expires_at,
                ),
            )
            grants.append({"id": grant_id, "kind": perk["kind"], "code": perk["code"], "quantity": perk["quantity"]})
        models = []
        for model_id in loads(tier["model_grants_json"], []):
            model = connection.execute("SELECT * FROM market_models WHERE id=?", (model_id,)).fetchone()
            if model is None or model["status"] not in {"active", "preview"}:
                continue
            connection.execute(
                """INSERT INTO market_model_unlocks
                (id, order_id, license_id, product_id, tier_id, model_id, unlocked_at)
                VALUES (?, ?, ?, ?, ?, ?, ?)""",
                (new_id("mkt_unlock"), order_id, license_id, order["product_id"], tier["id"], model_id, at),
            )
            models.append(model_id)
        connection.execute(
            "INSERT INTO market_order_events (order_id, at, action, actor, detail_json) VALUES (?, ?, 'pay', ?, ?)",
            (order_id, at, actor, json.dumps({
                "license_id": license_id, "platform_fee_cents": platform_fee,
                "author_share_cents": author_share, "models": models,
            }, ensure_ascii=False)),
        )
        connection.commit()
    except Exception:
        connection.rollback()
        raise
    order = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
    return _paid_payload(connection, order, replayed=False)


def _paid_payload(connection: sqlite3.Connection, order: sqlite3.Row, replayed: bool) -> dict:
    license_row = connection.execute("SELECT * FROM market_licenses WHERE order_id=?", (order["id"],)).fetchone()
    # 市场目录本身已公开这些模型条目（/api/market/products 展示的就是同一批 id），
    # 再在「已解锁」列表里按上游词过滤只会让买家看到空数组：同一个 id 在目录可见、
    # 在许可里消失。匿名化只约束云端目录/网关回包，不在这里二次裁剪。
    models = [
        row["model_id"] for row in connection.execute(
            "SELECT model_id FROM market_model_unlocks WHERE license_id=? AND revoked_at IS NULL",
            (license_row["id"],),
        ).fetchall()
    ] if license_row is not None else []
    grants = [
        {
            "id": row["id"], "kind": row["kind"], "code": row["perk_code"], "name": row["name"],
            "quantity": row["quantity"], "remaining": row["remaining"], "expires_at": row["expires_at"],
        }
        for row in connection.execute(
            "SELECT * FROM market_grant_ledger WHERE order_id=? AND revoked_at IS NULL ORDER BY kind, perk_code",
            (order["id"],),
        ).fetchall()
    ]
    return {
        "order": order_view(order, connection),
        "license": {
            "id": license_row["id"] if license_row is not None else None,
            "status": license_row["status"] if license_row is not None else None,
            "version": license_row["version"] if license_row is not None else None,
            "max_devices": license_row["max_devices"] if license_row is not None else None,
            "activation_required": True,
        },
        "unlocked_models": models,
        "grants": grants,
        "replayed": replayed,
        "sandbox": (order["provider"] or PAYMENT_PROVIDER_SANDBOX) == PAYMENT_PROVIDER_SANDBOX,
    }


def _wechat_ack() -> dict:
    return {"code": "SUCCESS", "message": "成功"}


def _record_payment_event(
    connection: sqlite3.Connection, event_id: str, order_id: str, payload_hash: str, at: str
) -> bool:
    """记录回调事件；已存在同 event_id 同 hash 返回 False（重放），hash 不同 409。"""
    connection.execute("BEGIN IMMEDIATE")
    try:
        connection.execute(
            "INSERT INTO market_payment_events (provider, event_id, order_id, payload_hash, received_at) "
            "VALUES (?, ?, ?, ?, ?)",
            (PAYMENT_PROVIDER_WECHAT, event_id, order_id, payload_hash, at),
        )
        connection.commit()
        return True
    except sqlite3.IntegrityError:
        connection.rollback()
        existing = connection.execute(
            "SELECT payload_hash FROM market_payment_events WHERE provider=? AND event_id=?",
            (PAYMENT_PROVIDER_WECHAT, event_id),
        ).fetchone()
        if existing is not None and existing["payload_hash"] == payload_hash:
            return False
        raise ApiError(409, "PAYMENT_EVENT_CONFLICT", "同一支付事件 ID 的回调内容不一致")


def _drop_payment_event(connection: sqlite3.Connection, event_id: str) -> None:
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        "DELETE FROM market_payment_events WHERE provider=? AND event_id=?",
        (PAYMENT_PROVIDER_WECHAT, event_id),
    )
    connection.commit()


def apply_wechat_notification(
    connection: sqlite3.Connection, settings, headers: dict[str, str], raw_body: bytes
) -> dict:
    """微信支付回调：验签解密 → 事件幂等 → 金额/币种/订单号对账 → 发权益。

    `raw_body` 必须是原始字节：先按 JSON 反序列化再序列化会改变字节，
    RSA 验签与 payload_hash 都会对不上。
    """
    ensure_payment_schema(connection)
    verified = _wechat_provider().verify_callback(headers, raw_body)
    event_id = verified["event_id"]
    payload_hash = verified["payload_hash"]
    payment = verified["payload"]
    at = now_shanghai()

    if payment["event_type"] != "paid":
        _record_payment_event(connection, event_id, payment["order_id"], payload_hash, at)
        return _wechat_ack()

    order = connection.execute(
        "SELECT * FROM market_orders WHERE id=?", (payment["order_id"],)
    ).fetchone()
    if order is None:
        raise ApiError(409, "PAYMENT_ORDER_MISMATCH", "回调订单号在本平台不存在")
    if payment["amount_minor"] != order["amount_cents"] or payment["currency"] != order["currency"]:
        raise ApiError(409, "PAYMENT_AMOUNT_MISMATCH", "回调金额或币种与订单不一致")
    if not _record_payment_event(connection, event_id, order["id"], payload_hash, at):
        return _wechat_ack()
    try:
        connection.execute(
            "UPDATE market_orders SET provider=?, provider_order_id=? WHERE id=?",
            (
                PAYMENT_PROVIDER_WECHAT,
                payment.get("provider_order_id") or (order["provider_order_id"] or ""),
                order["id"],
            ),
        )
        connection.commit()
        finalize_paid(connection, order, at, settings)
    except Exception:
        # 事件记录与发权益必须同生共死：否则重试会被幂等判定吞掉，订单永远不发货。
        _drop_payment_event(connection, event_id)
        raise
    return _wechat_ack()


def refund_order(connection: sqlite3.Connection, order_id: str, actor: dict, reason: str) -> dict:
    order = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
    if order is None:
        raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
    if order["status"] != "paid":
        raise ApiError(409, "ORDER_NOT_REFUNDABLE", "只有已支付订单可以退款")
    at = now_shanghai()
    tier = connection.execute("SELECT * FROM market_tiers WHERE id=?", (order["tier_id"],)).fetchone()
    if tier is None:
        raise ApiError(409, "TIER_NOT_FOUND", "档位已不存在")
    share_bps = tier["share_bps"]
    author_share = order["amount_cents"] * share_bps // 10000
    platform_fee = order["amount_cents"] - author_share
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        "UPDATE market_orders SET status='refunded', refunded_at=?, refund_reason=? WHERE id=?",
        (at, (reason or "").strip(), order_id),
    )
    connection.execute(
        """INSERT INTO market_ledger_entries
        (id, order_id, product_id, author_id, entry_type, gross_cents, platform_fee_cents,
         author_share_cents, currency, at, note)
        VALUES (?, ?, ?, ?, 'refund', ?, ?, ?, ?, ?, ?)""",
        (
            new_id("mkt_led"), order_id, order["product_id"], order["author_id"], -order["amount_cents"],
            -platform_fee, -author_share, order["currency"], at, (reason or "").strip()[:200],
        ),
    )
    license_row = connection.execute("SELECT * FROM market_licenses WHERE order_id=?", (order_id,)).fetchone()
    if license_row is not None:
        connection.execute(
            "UPDATE market_licenses SET status='revoked', revoked_at=?, revoke_reason=? WHERE id=?",
            (at, "订单退款", license_row["id"]),
        )
        connection.execute(
            "UPDATE market_license_activations SET revoked_at=? WHERE license_id=? AND revoked_at IS NULL",
            (at, license_row["id"]),
        )
        connection.execute(
            "UPDATE market_model_unlocks SET revoked_at=? WHERE license_id=? AND revoked_at IS NULL",
            (at, license_row["id"]),
        )
        connection.execute(
            "UPDATE market_device_tokens SET revoked_at=? WHERE device_id IN "
            "(SELECT d.id FROM market_devices d JOIN market_license_activations a ON a.device_hash=d.device_hash "
            "WHERE a.license_id=?) AND revoked_at IS NULL",
            (at, license_row["id"]),
        )
        connection.execute(
            "INSERT INTO market_license_events (license_id, at, action, result, detail_json) "
            "VALUES (?, ?, 'revoke', 'revoked', ?) ",
            (license_row["id"], at, json.dumps({"reason": "order_refund"}, ensure_ascii=False)),
        )
    connection.execute(
        "UPDATE market_grant_ledger SET revoked_at=? WHERE order_id=? AND revoked_at IS NULL",
        (at, order_id),
    )
    connection.execute(
        "INSERT INTO market_order_events (order_id, at, action, actor, detail_json) VALUES (?, ?, 'refund', ?, ?)",
        (order_id, at, actor["actor_id"], json.dumps({"reason": reason}, ensure_ascii=False)),
    )
    connection.commit()
    row = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
    return order_view(row, connection)


# ---------------------------------------------------------------------------
# 买家购买态（六态）
# ---------------------------------------------------------------------------
PURCHASE_STATE_LABELS = {
    "not_purchased": "未购",
    "purchased_inactive": "已购未激活",
    "active": "已激活",
    "update_available": "有新版本可用",
    "refund_pending": "退款中",
    "revoked": "已吊销",
    "suspended": "已暂停",
}
PURCHASE_STATE_DESCRIPTIONS = {
    "not_purchased": "还没有购买记录",
    "purchased_inactive": "已支付，尚未在设备上激活许可",
    "active": "许可已激活，可正常使用",
    "update_available": "许可有效，商品已有新版本",
    "refund_pending": "退款申请已提交，等待平台处理",
    "revoked": "许可已吊销，不能继续使用或下载",
    "suspended": "许可被暂停，请联系平台",
}
PURCHASE_STATE_PRIORITY = {
    "active": 0, "update_available": 0, "purchased_inactive": 1,
    "refund_pending": 2, "suspended": 3, "revoked": 4, "not_purchased": 5,
}


def _license_for_order(connection: sqlite3.Connection, order_id: str):
    return connection.execute("SELECT * FROM market_licenses WHERE order_id=?", (order_id,)).fetchone()


def _active_device_count(connection: sqlite3.Connection, license_id: str | None) -> int:
    if not license_id:
        return 0
    return int(connection.execute(
        "SELECT COUNT(*) FROM market_license_activations WHERE license_id=? AND revoked_at IS NULL",
        (license_id,),
    ).fetchone()[0])


def _product_brief(product: sqlite3.Row) -> dict:
    return {
        "id": product["id"], "title": product["title"], "slot": product["slot"],
        "current_version": product["current_version"],
        "first_published_at": product["first_published_at"],
        "published_at": product["published_at"], "status": product["status"],
    }


def _not_purchased_view(product: sqlite3.Row) -> dict:
    return {
        "product_id": product["id"], "state": "not_purchased",
        "state_label": PURCHASE_STATE_LABELS["not_purchased"],
        "state_description": PURCHASE_STATE_DESCRIPTIONS["not_purchased"],
        "order": None, "product": _product_brief(product), "tier": None, "license": None,
        "version": {"purchased": None, "latest": product["current_version"], "update_available": False},
        "refund": {"status": "none", "requested_at": None, "note": "", "refunded_at": None, "reason": ""},
        "download": {"available": False, "requires": "", "reason": "尚未购买", "version": None},
        "files": None,
    }


def purchase_state_view(connection: sqlite3.Connection, order: sqlite3.Row, product: sqlite3.Row) -> dict:
    license_row = _license_for_order(connection, order["id"])
    tier = connection.execute("SELECT * FROM market_tiers WHERE id=?", (order["tier_id"],)).fetchone()
    latest = latest_version_row(connection, product["id"])
    active_devices = _active_device_count(
        connection, license_row["id"] if license_row is not None else None
    )
    refund_requested_at = order["refund_requested_at"]

    if order["status"] == "refunded" or (license_row is not None and license_row["status"] == "revoked"):
        state = "revoked"
    elif order["status"] == "paid" and refund_requested_at:
        state = "refund_pending"
    elif order["status"] != "paid" or license_row is None:
        state = "not_purchased"
    elif license_row["status"] == "suspended":
        state = "suspended"
    elif active_devices == 0:
        state = "purchased_inactive"
    elif (
        license_row["version"] and product["current_version"]
        and version_less(license_row["version"], product["current_version"])
    ):
        state = "update_available"
    else:
        state = "active"

    license_active = license_row is not None and license_row["status"] == "active"
    downloadable = (
        license_active and not refund_requested_at
        and state in {"purchased_inactive", "active", "update_available"}
    )
    if downloadable and latest is not None:
        download_reason = ""
    elif state == "refund_pending":
        download_reason = "退款处理中，暂停下载"
    elif state == "revoked":
        download_reason = "许可已吊销"
    elif state == "suspended":
        download_reason = "许可已暂停"
    else:
        download_reason = "尚未购买或支付未完成"

    return {
        "product_id": product["id"],
        "state": state,
        "state_label": PURCHASE_STATE_LABELS[state],
        "state_description": PURCHASE_STATE_DESCRIPTIONS[state],
        "order": order_view(order, connection),
        "product": _product_brief(product),
        "tier": None if tier is None else {
            "id": tier["id"], "code": tier["code"], "name": tier["name"],
            "price_cents": tier["price_cents"], "currency": tier["currency"],
            "license_scope": tier["license_scope"], "max_devices": tier["max_devices"],
        },
        "license": None if license_row is None else {
            "id": license_row["id"], "status": license_row["status"],
            "version": license_row["version"], "max_devices": license_row["max_devices"],
            "activated_devices": active_devices, "bound_device": bool(license_row["bound_device_hash"]),
            "issued_at": license_row["issued_at"], "revoked_at": license_row["revoked_at"],
            "revoke_reason": license_row["revoke_reason"],
        },
        "version": {
            "purchased": license_row["version"] if license_row is not None else None,
            "latest": product["current_version"],
            "update_available": state == "update_available",
        },
        "refund": {
            "status": (
                "completed" if order["status"] == "refunded"
                else ("pending" if refund_requested_at else "none")
            ),
            "requested_at": refund_requested_at,
            "note": order["refund_request_note"],
            "refunded_at": order["refunded_at"],
            "reason": order["refund_reason"],
        },
        "download": {
            "available": bool(downloadable and latest is not None),
            "requires": (
                "activation" if state == "purchased_inactive"
                else ("license_token+device_fingerprint" if downloadable else "")
            ),
            "reason": download_reason,
            "version": latest["version"] if downloadable and latest is not None else None,
        },
        "files": (
            {
                "version": latest["version"], "filename": latest["original_filename"],
                "size": latest["size"], "sha256": latest["sha256"], "scan_status": latest["scan_status"],
            }
            if downloadable and latest is not None else None
        ),
    }


def purchase_status(
    connection: sqlite3.Connection, buyer_email: str, product_id: str,
    order_id: str | None = None,
) -> dict:
    product = get_product(connection, product_id)
    order_clause = " AND id=?" if order_id else ""
    params = (buyer_email, product_id, order_id) if order_id else (buyer_email, product_id)
    orders = connection.execute(
        "SELECT * FROM market_orders WHERE buyer_email=? AND product_id=?"
        + order_clause + " ORDER BY created_at DESC, id DESC",
        params,
    ).fetchall()
    if not orders:
        return _not_purchased_view(product)
    views = [purchase_state_view(connection, order, product) for order in orders]
    return min(views, key=lambda item: PURCHASE_STATE_PRIORITY.get(item["state"], 9))


def list_purchases(
    connection: sqlite3.Connection, buyer_email: str, order_id: str | None = None,
) -> list[dict]:
    order_clause = " AND id=?" if order_id else ""
    params = (buyer_email, order_id) if order_id else (buyer_email,)
    orders = connection.execute(
        "SELECT * FROM market_orders WHERE buyer_email=? AND status IN ('paid', 'refunded')"
        + order_clause + " ORDER BY created_at DESC, id DESC",
        params,
    ).fetchall()
    items: list[dict] = []
    for order in orders:
        product = connection.execute(
            "SELECT * FROM market_products WHERE id=?", (order["product_id"],)
        ).fetchone()
        if product is not None:
            items.append(purchase_state_view(connection, order, product))
    return items


def request_refund(connection: sqlite3.Connection, buyer_email: str, order_id: str, reason: str) -> dict:
    order = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
    if order is None or order["buyer_email"] != buyer_email:
        raise ApiError(404, "PURCHASE_NOT_FOUND", "购买记录不存在")
    if order["status"] == "refunded":
        raise ApiError(409, "ORDER_ALREADY_REFUNDED", "订单已退款")
    if order["status"] != "paid":
        raise ApiError(409, "ORDER_NOT_REFUNDABLE", "只有已支付订单可以申请退款")
    if order["refund_requested_at"]:
        raise ApiError(409, "REFUND_ALREADY_REQUESTED", "退款申请已提交，等待平台处理")
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    cursor = connection.execute(
        "UPDATE market_orders SET refund_requested_at=?, refund_request_note=? "
        "WHERE id=? AND status='paid' AND refund_requested_at IS NULL",
        (at, (reason or "").strip(), order_id),
    )
    if cursor.rowcount != 1:
        connection.rollback()
        raise ApiError(409, "REFUND_ALREADY_REQUESTED", "退款申请已提交，等待平台处理")
    connection.execute(
        "INSERT INTO market_order_events (order_id, at, action, actor, detail_json) "
        "VALUES (?, ?, 'refund_request', ?, ?)",
        (order_id, at, buyer_email, json.dumps({"reason": (reason or "").strip()}, ensure_ascii=False)),
    )
    connection.commit()
    refreshed = connection.execute("SELECT * FROM market_orders WHERE id=?", (order_id,)).fetchone()
    product = connection.execute(
        "SELECT * FROM market_products WHERE id=?", (refreshed["product_id"],)
    ).fetchone()
    return purchase_state_view(connection, refreshed, product)


def update_policy(connection: sqlite3.Connection) -> dict:
    row = connection.execute("SELECT * FROM market_update_channels WHERE id='desktop'").fetchone()
    if row is None:
        return {"channel": "desktop", "min_client": "0.0.0", "hard_floor": "0.0.0", "deadline": None, "policy_note": ""}
    return {
        "channel": "desktop", "min_client": row["min_client"], "hard_floor": row["hard_floor"],
        "deadline": row["deadline"], "policy_note": row["policy_note"], "updated_at": row["updated_at"],
    }


def update_verdict(policy: dict, client_version: str) -> dict:
    client_version = client_version or "0.0.0"
    hard = version_less(client_version, policy["hard_floor"])
    expired = False
    if policy["deadline"] and not hard:
        try:
            deadline = datetime.fromisoformat(policy["deadline"])
            if deadline.tzinfo is None:
                deadline = deadline.replace(tzinfo=TZ_UTC_8)
            expired = deadline <= datetime.now(TZ_UTC_8)
        except (ValueError, TypeError):
            expired = False
    blocking = hard or (expired and version_less(client_version, policy["min_client"]))
    return {
        "required": version_less(client_version, policy["min_client"]),
        "blocking": blocking,
        "reason": "HARD_FLOOR" if hard else ("DEADLINE" if blocking else ""),
        "min_client": policy["min_client"],
        "hard_floor": policy["hard_floor"],
        "deadline": policy["deadline"],
    }


def _issue_device_token(connection: sqlite3.Connection, settings, device_row: sqlite3.Row, at: str) -> tuple[str, str]:
    raw = secrets.token_urlsafe(32)
    connection.execute(
        "UPDATE market_device_tokens SET revoked_at=? WHERE device_id=? AND revoked_at IS NULL",
        (at, device_row["id"]),
    )
    connection.execute(
        "INSERT INTO market_device_tokens (id, device_id, token_hash, created_at) VALUES (?, ?, ?, ?)",
        (new_id("mkt_dtok"), device_row["id"], token_digest(raw), at),
    )
    return raw, device_row["id"]


def _device_for_fingerprint(connection: sqlite3.Connection, settings, fingerprint: str, device_name: str, client_version: str) -> sqlite3.Row:
    dh = device_hash(settings.privacy_salt, fingerprint)
    row = connection.execute("SELECT * FROM market_devices WHERE device_hash=?", (dh,)).fetchone()
    at = now_shanghai()
    if row is None:
        device_id = new_id("mkt_dev")
        connection.execute(
            "INSERT INTO market_devices (id, device_hash, device_name, client_version, first_seen_at, last_seen_at) "
            "VALUES (?, ?, ?, ?, ?, ?)",
            (device_id, dh, device_name or "", client_version or "", at, at),
        )
        row = connection.execute("SELECT * FROM market_devices WHERE id=?", (device_id,)).fetchone()
    else:
        connection.execute(
            "UPDATE market_devices SET last_seen_at=?, client_version=?, device_name=? WHERE id=?",
            (at, client_version or row["client_version"], device_name or row["device_name"], row["id"]),
        )
        row = connection.execute("SELECT * FROM market_devices WHERE id=?", (row["id"],)).fetchone()
    return row


def activate_license(
    connection: sqlite3.Connection, settings, license_id: str, payload: dict, request,
    actor_email: str,
) -> dict:
    if not settings.license_private_key or not settings.license_public_key:
        raise ApiError(503, "LICENSE_SIGNING_NOT_CONFIGURED", "服务端授权签名密钥未配置")
    license_row = connection.execute("SELECT * FROM market_licenses WHERE id=?", (license_id,)).fetchone()
    if license_row is None:
        raise ApiError(404, "LICENSE_NOT_FOUND", "许可不存在")
    # 归属校验：激活者必须是许可买家本人（换邮箱不能激活别人的许可）。
    if not buyer_identity.same_owner(connection, actor_email, license_row["buyer_email"]):
        raise ApiError(403, "NOT_LICENSE_OWNER", "只有许可买家本人可以激活该许可")
    if normalize_email(payload["buyer_email"]) != license_row["buyer_email"]:
        raise ApiError(403, "LICENSE_BUYER_MISMATCH", "购买邮箱与许可不匹配")
    if license_row["status"] != "active":
        raise ApiError(409, "LICENSE_NOT_ACTIVE", "许可已吊销或暂停")
    policy = update_policy(connection)
    # 版本门禁只在客户端**声明了**版本时生效：update_verdict 会把空版本当作
    # "0.0.0"，一旦运营设了 hard_floor，所有没带 client_version 的合法客户端
    # （新装 CLI、curl、首激活）都会被判成过期而无法激活已购买的许可。
    # 运行期校验（verify/sync）仍按原样拦截，避免旧客户端长期绕过下限。
    declared_version = (payload.get("client_version") or "").strip()
    verdict = update_verdict(policy, declared_version)
    if declared_version and verdict["blocking"]:
        raise ApiError(426, "MARKET_UPDATE_REQUIRED", "客户端版本低于强制更新下限，请先更新桌面端")
    try:
        dh = device_hash(settings.privacy_salt, payload["device_fingerprint"])
    except MarketLicenseError as exc:
        raise ApiError(422, exc.code, "必须提供设备指纹") from exc
    connection.execute("BEGIN IMMEDIATE")
    bound = license_row["bound_device_hash"]
    if bound and not hmac.compare_digest(bound, dh):
        active_devices = connection.execute(
            "SELECT COUNT(*) FROM market_license_activations WHERE license_id=? AND revoked_at IS NULL",
            (license_id,),
        ).fetchone()[0]
        if active_devices >= license_row["max_devices"]:
            connection.rollback()
            raise ApiError(409, "LICENSE_DEVICE_LIMIT", "该许可已绑定其他设备且达到设备上限")
    if not bound:
        connection.execute("UPDATE market_licenses SET bound_device_hash=? WHERE id=?", (dh, license_id))
    device = _device_for_fingerprint(
        connection, settings, payload["device_fingerprint"],
        payload.get("device_name", ""), payload.get("client_version", ""),
    )
    at = now_shanghai()
    connection.execute(
        """INSERT INTO market_license_activations
        (id, license_id, device_hash, device_name, client_version, activated_at, last_seen_at, revoked_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, NULL)
        ON CONFLICT(license_id, device_hash) DO UPDATE SET
            device_name=excluded.device_name, client_version=excluded.client_version,
            last_seen_at=excluded.last_seen_at, revoked_at=NULL""",
        (
            new_id("mkt_act"), license_id, dh, payload.get("device_name", ""),
            payload.get("client_version", ""), at, at,
        ),
    )
    sync_token, device_id = _issue_device_token(connection, settings, device, at)
    watermark = _ensure_watermark(connection, settings, license_row)
    claims = _license_claims(connection, settings, license_row, dh, watermark, policy)
    token, payload_out = sign_market_license(settings.license_private_key, settings.license_key_id, claims)
    connection.execute("UPDATE market_licenses SET last_token_at=? WHERE id=?", (at, license_id))
    connection.execute(
        """INSERT INTO market_license_events
        (license_id, at, action, device_hash, client_version, result, reason_code, detail_json)
        VALUES (?, ?, 'activate', ?, ?, 'ok', '', ?)""",
        (license_id, at, dh, payload.get("client_version", ""), json.dumps({"watermark": watermark["code"]})),
    )
    connection.commit()
    return {
        "ok": True,
        "license_token": token,
        "license": payload_out,
        "public_key": settings.license_public_key,
        "key_id": settings.license_key_id,
        "watermark": watermark,
        "update": verdict,
        "update_policy": policy,
        "desktop_sync_token": sync_token,
        "device_id": device_id,
        "offline_grace_seconds": (
            connection.execute("SELECT offline_grace_seconds FROM market_tiers WHERE id=?", (license_row["tier_id"],)).fetchone()[0]
        ),
        "sandbox": True,
    }


def _ensure_watermark(connection: sqlite3.Connection, settings, license_row: sqlite3.Row) -> dict:
    tier = connection.execute("SELECT * FROM market_tiers WHERE id=?", (license_row["tier_id"],)).fetchone()
    level = tier["watermark_level"] if tier is not None else "standard"
    existing = connection.execute("SELECT * FROM market_watermarks WHERE license_id=?", (license_row["id"],)).fetchone()
    if existing is not None:
        return loads(existing["manifest_json"], {}) | {"code": existing["watermark_code"]}
    secret = settings.session_secret or settings.privacy_salt
    code = watermark_code(
        secret, license_row["id"], license_row["order_id"], license_row["buyer_email"], license_row["product_id"]
    )
    manifest = watermark_manifest(code, license_row["buyer_email"], level)
    connection.execute(
        """INSERT INTO market_watermarks
        (id, license_id, order_id, product_id, watermark_code, buyer_fingerprint, manifest_json, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
        (
            new_id("mkt_wm"), license_row["id"], license_row["order_id"], license_row["product_id"],
            code, manifest["buyer_fingerprint"], json.dumps(manifest, ensure_ascii=False), now_shanghai(),
        ),
    )
    return manifest


def _license_claims(connection, settings, license_row, dh: str, watermark: dict, policy: dict) -> dict:
    tier = connection.execute("SELECT * FROM market_tiers WHERE id=?", (license_row["tier_id"],)).fetchone()
    settings_row = connection.execute("SELECT * FROM market_settings WHERE id='default'").fetchone()
    ttl_days = int(settings_row["license_ttl_days"]) if settings_row is not None else 14
    issued = datetime.now(timezone.utc)
    exp = issued + timedelta(days=ttl_days)
    grace = int(tier["offline_grace_seconds"]) if tier is not None else 604800
    offline_until = min(issued + timedelta(seconds=grace), exp)
    models = [
        row["model_id"] for row in connection.execute(
            "SELECT model_id FROM market_model_unlocks WHERE license_id=? AND revoked_at IS NULL",
            (license_row["id"],),
        ).fetchall()
    ]
    return {
        "typ": "market-license",
        "lid": license_row["id"],
        "oid": license_row["order_id"],
        "pid": license_row["product_id"],
        "tier": license_row["tier_id"],
        "sub": license_row["buyer_email"],
        "dvh": dh,
        "features": loads(tier["features_json"], []) if tier is not None else [],
        "models": models,
        "wm": watermark["code"],
        "iat": int(issued.timestamp()),
        "exp": int(exp.timestamp()),
        "offline_until": int(offline_until.timestamp()),
        "hb": 86400,
        "offline_grace_seconds": grace,
        "kid": settings.license_key_id,
        "uch": {
            "channel": "desktop", "min_client": policy["min_client"],
            "hard_floor": policy["hard_floor"], "deadline": policy["deadline"],
        },
    }


def verify_license(connection: sqlite3.Connection, settings, payload: dict, request) -> dict:
    if not settings.license_public_key:
        raise ApiError(503, "LICENSE_SIGNING_NOT_CONFIGURED", "服务端授权验签公钥未配置")
    token = payload["license_token"]
    try:
        claims = verify_market_license(token, {settings.license_key_id: settings.license_public_key})
    except MarketLicenseError as exc:
        raise ApiError(401, exc.code, "许可令牌无效或已过期") from exc
    try:
        dh = device_hash(settings.privacy_salt, payload["device_fingerprint"])
    except MarketLicenseError as exc:
        raise ApiError(422, exc.code, "必须提供设备指纹") from exc
    if not hmac.compare_digest(claims["dvh"], dh):
        _license_event(connection, claims["lid"], "verify", dh, payload.get("client_version", ""), "denied", "DEVICE_MISMATCH")
        connection.commit()
        raise ApiError(403, "LICENSE_DEVICE_MISMATCH", "许可与当前设备不匹配")
    if payload.get("product_id") and claims["pid"] != payload["product_id"]:
        raise ApiError(403, "LICENSE_PRODUCT_MISMATCH", "许可不属于该商品")
    license_row = connection.execute("SELECT * FROM market_licenses WHERE id=?", (claims["lid"],)).fetchone()
    if license_row is None:
        raise ApiError(404, "LICENSE_NOT_FOUND", "许可不存在")
    if license_row["status"] != "active":
        _license_event(connection, claims["lid"], "verify", dh, payload.get("client_version", ""), "denied", "LICENSE_REVOKED")
        connection.commit()
        raise ApiError(409, "LICENSE_NOT_ACTIVE", "许可已吊销或暂停")
    activation = connection.execute(
        "SELECT * FROM market_license_activations WHERE license_id=? AND device_hash=? AND revoked_at IS NULL",
        (claims["lid"], dh),
    ).fetchone()
    if activation is None:
        raise ApiError(403, "LICENSE_DEVICE_NOT_ACTIVATED", "该设备未完成激活")
    policy = update_policy(connection)
    verdict = update_verdict(policy, payload.get("client_version", ""))
    if verdict["blocking"]:
        _license_event(
            connection, claims["lid"], "verify", dh, payload.get("client_version", ""),
            "denied", "MARKET_UPDATE_REQUIRED",
        )
        connection.commit()
        raise ApiError(426, "MARKET_UPDATE_REQUIRED", "客户端版本低于强制更新下限，请先更新桌面端")
    integrity = payload.get("integrity") or {}
    tamper_flags = integrity.get("tamper_flags") or []
    integrity_status = "clean"
    if integrity.get("signature_ok") is False or tamper_flags:
        integrity_status = "flagged"
        connection.execute(
            "INSERT INTO market_integrity_events "
            "(license_id, at, device_hash, signature_ok, tamper_flags_json, client_version, note) "
            "VALUES (?, ?, ?, ?, ?, ?, ?)",
            (
                claims["lid"], now_shanghai(), dh, 1 if integrity.get("signature_ok", True) else 0,
                json.dumps(tamper_flags, ensure_ascii=False), payload.get("client_version", ""),
                "客户端自报完整性信号，仅用于提高破解成本，无法证明未被篡改",
            ),
        )
        connection.execute(
            "UPDATE market_licenses SET suspicion_count=suspicion_count+1 WHERE id=?", (claims["lid"],)
        )
    connection.execute(
        "UPDATE market_license_activations SET last_seen_at=?, client_version=? "
        "WHERE license_id=? AND device_hash=?",
        (now_shanghai(), payload.get("client_version", ""), claims["lid"], dh),
    )
    _license_event(
        connection, claims["lid"], "verify", dh, payload.get("client_version", ""),
        "ok", "", json.dumps({"integrity": integrity_status}, ensure_ascii=False),
    )
    connection.commit()
    watermark = connection.execute("SELECT * FROM market_watermarks WHERE license_id=?", (claims["lid"],)).fetchone()
    return {
        "ok": True,
        "license_id": claims["lid"],
        "product_id": claims["pid"],
        "tier": claims["tier"],
        "features": claims["features"],
        "models": claims["models"],
        "offline_until": claims["offline_until"],
        "update": verdict,
        "update_policy": policy,
        "watermark_code": watermark["watermark_code"] if watermark is not None else claims["wm"],
        "integrity_status": integrity_status,
        "sandbox": True,
    }


def _license_event(connection, license_id, action, dh, client_version, result, reason_code, detail=None):
    connection.execute(
        """INSERT INTO market_license_events
        (license_id, at, action, device_hash, client_version, result, reason_code, detail_json)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
        (
            license_id, now_shanghai(), action, dh, client_version, result, reason_code,
            json.dumps(detail or {}, ensure_ascii=False),
        ),
    )


def device_by_sync_token(connection: sqlite3.Connection, raw_token: str) -> sqlite3.Row:
    if not raw_token:
        raise ApiError(401, "DEVICE_TOKEN_REQUIRED", "需要桌面端同步令牌")
    row = connection.execute(
        "SELECT d.* FROM market_device_tokens t JOIN market_devices d ON d.id=t.device_id "
        "WHERE t.token_hash=? AND t.revoked_at IS NULL",
        (token_digest(raw_token),),
    ).fetchone()
    if row is None:
        raise ApiError(401, "DEVICE_TOKEN_INVALID", "同步令牌无效或已吊销")
    return row


def sync_desktop(connection: sqlite3.Connection, device: sqlite3.Row, client_version: str) -> dict:
    at = now_shanghai()
    connection.execute(
        "UPDATE market_devices SET last_seen_at=?, client_version=? WHERE id=?",
        (at, client_version or device["client_version"], device["id"]),
    )
    policy = update_policy(connection)
    verdict = update_verdict(policy, client_version)
    rows = connection.execute(
        """SELECT a.license_id, l.product_id, l.tier_id, l.buyer_email, l.status AS license_status,
        p.title, p.slot, p.current_version, t.name AS tier_name, t.features_json, t.model_grants_json
        FROM market_license_activations a
        JOIN market_licenses l ON l.id=a.license_id
        JOIN market_products p ON p.id=l.product_id
        JOIN market_tiers t ON t.id=l.tier_id
        WHERE a.device_hash=? AND a.revoked_at IS NULL AND l.status='active'
        ORDER BY l.issued_at DESC""",
        (device["device_hash"],),
    ).fetchall()
    products = []
    license_ids = []
    models: dict[str, dict] = {}
    order_ids = []
    for row in rows:
        license_ids.append(row["license_id"])
        order = connection.execute(
            "SELECT id FROM market_orders WHERE id=(SELECT order_id FROM market_licenses WHERE id=?)",
            (row["license_id"],),
        ).fetchone()
        if order is not None:
            order_ids.append(order["id"])
        products.append({
            "product_id": row["product_id"], "title": row["title"], "slot": row["slot"],
            "license_id": row["license_id"], "license_status": row["license_status"],
            "tier": row["tier_id"], "tier_name": row["tier_name"],
            "installed_version": None, "latest_version": row["current_version"],
            "update_required": bool(row["current_version"] and version_less(row["current_version"], policy["min_client"])),
            "features": loads(row["features_json"], []),
        })
        for model in connection.execute(
            "SELECT m.id, m.display_name, m.vendor, m.region, u.product_id, u.license_id, u.unlocked_at "
            "FROM market_model_unlocks u JOIN market_models m ON m.id=u.model_id "
            "WHERE u.license_id=? AND u.revoked_at IS NULL AND m.status IN ('active','preview')",
            (row["license_id"],),
        ).fetchall():
            models[model["id"]] = {
                "id": model["id"],
                "display_name": model["display_name"],
                "vendor": model["vendor"],
                "region": model["region"], "source": f"purchase:{model['license_id']}",
                "unlocked_at": model["unlocked_at"],
            }
    gifts = []
    if order_ids:
        placeholders = ",".join("?" for _ in order_ids)
        for row in connection.execute(
            f"SELECT * FROM market_grant_ledger WHERE order_id IN ({placeholders}) AND revoked_at IS NULL "
            "ORDER BY kind, perk_code",
            order_ids,
        ).fetchall():
            gifts.append({
                "id": row["id"], "order_id": row["order_id"], "kind": row["kind"],
                "code": row["perk_code"], "name": row["name"], "quantity": row["quantity"],
                "remaining": row["remaining"], "expires_at": row["expires_at"],
            })
    connection.commit()
    return {
        "device_id": device["id"],
        "products": products,
        "models": sorted(models.values(), key=lambda item: item["id"]),
        "gifts": gifts,
        "update": verdict,
        "update_policy": policy,
        "generated_at": at,
        "source": "server-derived",
        "note": "模型可见性来自购买产生的解锁记录，不是人工清单",
    }


def consume_gift(connection: sqlite3.Connection, settings, device: sqlite3.Row, grant_id: str, quantity: int, note: str) -> dict:
    grant = connection.execute("SELECT * FROM market_grant_ledger WHERE id=?", (grant_id,)).fetchone()
    if grant is None:
        raise ApiError(404, "GIFT_NOT_FOUND", "赠品不存在")
    if grant["revoked_at"]:
        raise ApiError(409, "GIFT_REVOKED", "赠品已随退款撤销")
    if grant["kind"] != "consumable":
        raise ApiError(409, "GIFT_NOT_CONSUMABLE", "权益型赠品不可消耗")
    if grant["expires_at"] and datetime.fromisoformat(grant["expires_at"]) <= datetime.now(TZ_UTC_8):
        raise ApiError(410, "GIFT_EXPIRED", "赠品已过期")
    license_row = connection.execute("SELECT * FROM market_licenses WHERE order_id=?", (grant["order_id"],)).fetchone()
    if license_row is None:
        raise ApiError(409, "GIFT_LICENSE_MISSING", "赠品对应许可不存在")
    activation = connection.execute(
        "SELECT 1 FROM market_license_activations WHERE license_id=? AND device_hash=? AND revoked_at IS NULL",
        (license_row["id"], device["device_hash"]),
    ).fetchone()
    if activation is None:
        raise ApiError(403, "GIFT_DEVICE_NOT_ACTIVATED", "该设备未激活包含此赠品的许可")
    if quantity <= 0:
        raise ApiError(422, "GIFT_QUANTITY_INVALID", "消耗数量必须为正整数")
    connection.execute("BEGIN IMMEDIATE")
    cursor = connection.execute(
        "UPDATE market_grant_ledger SET remaining=remaining-? WHERE id=? AND remaining>=?",
        (quantity, grant_id, quantity),
    )
    if cursor.rowcount == 0:
        connection.rollback()
        raise ApiError(409, "GIFT_INSUFFICIENT", "赠品余额不足")
    connection.execute(
        "INSERT INTO market_grant_consumptions (grant_id, at, quantity, device_hash, note) VALUES (?, ?, ?, ?, ?)",
        (grant_id, now_shanghai(), quantity, device["device_hash"], (note or "").strip()),
    )
    remaining = connection.execute("SELECT remaining FROM market_grant_ledger WHERE id=?", (grant_id,)).fetchone()[0]
    connection.commit()
    return {"grant_id": grant_id, "remaining": remaining, "consumed": quantity}


# ---------------------------------------------------------------------------
# 结算 / 中继
# ---------------------------------------------------------------------------
def settlement(connection: sqlite3.Connection, product_id: str, author_id: str, start: str, end: str) -> dict:
    clauses = ["o.status IN ('paid','refunded')"]
    params: list[object] = []
    if product_id:
        clauses.append("o.product_id=?")
        params.append(product_id)
    if author_id:
        clauses.append("o.author_id=?")
        params.append(author_id)
    if start:
        clauses.append("o.created_at>=?")
        params.append(start)
    if end:
        clauses.append("o.created_at<=?")
        params.append(end)
    sql = (
        "SELECT o.id, o.order_no, o.created_at, o.paid_at, o.status, o.product_id, p.title, "
        "o.author_id, a.display_name AS author_name, o.tier_id, t.name AS tier_name, "
        "o.buyer_email, o.amount_cents, o.currency, "
        "COALESCE(SUM(l.gross_cents),0) AS gross, COALESCE(SUM(l.platform_fee_cents),0) AS platform_fee, "
        "COALESCE(SUM(l.author_share_cents),0) AS author_share "
        "FROM market_orders o JOIN market_products p ON p.id=o.product_id "
        "JOIN market_authors a ON a.id=o.author_id JOIN market_tiers t ON t.id=o.tier_id "
        "LEFT JOIN market_ledger_entries l ON l.order_id=o.id "
        "WHERE " + " AND ".join(clauses) + " GROUP BY o.id ORDER BY o.created_at DESC, o.id"
    )
    rows = connection.execute(sql, params).fetchall()
    orders = [
        {
            "order_id": row["id"], "order_no": row["order_no"], "created_at": row["created_at"],
            "paid_at": row["paid_at"], "status": row["status"],
            "product_id": row["product_id"], "product_title": row["title"],
            "author_id": row["author_id"], "author_name": row["author_name"],
            "tier_id": row["tier_id"], "tier_name": row["tier_name"],
            "buyer_email": row["buyer_email"], "amount_cents": row["amount_cents"],
            "gross_cents": row["gross"], "platform_fee_cents": row["platform_fee"],
            "author_share_cents": row["author_share"], "currency": row["currency"],
        }
        for row in rows
    ]
    totals = {
        "orders": len(orders),
        "gross_cents": sum(item["gross_cents"] for item in orders),
        "platform_fee_cents": sum(item["platform_fee_cents"] for item in orders),
        "author_share_cents": sum(item["author_share_cents"] for item in orders),
    }
    return {"orders": orders, "totals": totals, "filters": {
        "product_id": product_id or None, "author_id": author_id or None,
        "from": start or None, "to": end or None,
    }}


def relay_settings(connection: sqlite3.Connection) -> dict:
    row = connection.execute("SELECT * FROM market_relay_settings WHERE id='default'").fetchone()
    return {
        "relay_enabled": bool(row["relay_enabled"]), "require_license": bool(row["require_license"]),
        "block_reverse_proxy": bool(row["block_reverse_proxy"]), "audit_only": bool(row["audit_only"]),
        "updated_at": row["updated_at"], "updated_by": row["updated_by"],
        "ownership_note": "上游渠道来源由平台所有者提供，平台只做接口与开关，不承担上游合规责任",
    }


def update_relay_settings(connection: sqlite3.Connection, actor: dict, payload: dict) -> dict:
    current = connection.execute("SELECT * FROM market_relay_settings WHERE id='default'").fetchone()
    values = {
        "relay_enabled": int(bool(payload.get("relay_enabled", current["relay_enabled"]))),
        "require_license": int(bool(payload.get("require_license", current["require_license"]))),
        "block_reverse_proxy": int(bool(payload.get("block_reverse_proxy", current["block_reverse_proxy"]))),
        "audit_only": int(bool(payload.get("audit_only", current["audit_only"]))),
    }
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        "UPDATE market_relay_settings SET relay_enabled=?, require_license=?, block_reverse_proxy=?, "
        "audit_only=?, updated_at=?, updated_by=? WHERE id='default'",
        (
            values["relay_enabled"], values["require_license"], values["block_reverse_proxy"],
            values["audit_only"], now_shanghai(), actor["actor_id"],
        ),
    )
    connection.commit()
    return relay_settings(connection)


def relay_channels(connection: sqlite3.Connection) -> list[dict]:
    rows = connection.execute("SELECT * FROM market_relay_channels ORDER BY created_at, id").fetchall()
    return [
        {
            "id": row["id"], "label": row["label"], "region": row["region"],
            "upstream_ref": row["upstream_ref"], "credential_ref": row["credential_ref"],
            "owner_provided": bool(row["owner_provided"]), "enabled": bool(row["enabled"]),
            "note": row["note"], "created_at": row["created_at"], "updated_at": row["updated_at"],
        }
        for row in rows
    ]


def save_relay_channel(connection: sqlite3.Connection, actor: dict, payload: dict, channel_id: str | None = None) -> dict:
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    if channel_id:
        cursor = connection.execute(
            "UPDATE market_relay_channels SET label=?, region=?, upstream_ref=?, credential_ref=?, "
            "enabled=?, note=?, updated_at=? WHERE id=?",
            (
                payload["label"].strip(), payload.get("region", "cn"), payload.get("upstream_ref", "").strip(),
                payload.get("credential_ref", "").strip(), int(bool(payload.get("enabled", True))),
                payload.get("note", "").strip(), at, channel_id,
            ),
        )
        if cursor.rowcount == 0:
            connection.rollback()
            raise ApiError(404, "RELAY_CHANNEL_NOT_FOUND", "中继渠道不存在")
    else:
        channel_id = new_id("mkt_relay")
        connection.execute(
            "INSERT INTO market_relay_channels "
            "(id, label, region, upstream_ref, credential_ref, owner_provided, enabled, note, created_at, updated_at) "
            "VALUES (?, ?, ?, ?, ?, 1, ?, ?, ?, ?)",
            (
                channel_id, payload["label"].strip(), payload.get("region", "cn"),
                payload.get("upstream_ref", "").strip(), payload.get("credential_ref", "").strip(),
                int(bool(payload.get("enabled", True))), payload.get("note", "").strip(), at, at,
            ),
        )
    connection.commit()
    row = connection.execute("SELECT * FROM market_relay_channels WHERE id=?", (channel_id,)).fetchone()
    return {
        "id": row["id"], "label": row["label"], "region": row["region"],
        "upstream_ref": row["upstream_ref"], "credential_ref": row["credential_ref"],
        "owner_provided": True, "enabled": bool(row["enabled"]), "note": row["note"],
        "created_at": row["created_at"], "updated_at": row["updated_at"],
    }


def update_policy_save(connection: sqlite3.Connection, actor: dict, payload: dict) -> dict:
    min_client = (payload.get("min_client") or "0.0.0").strip()
    hard_floor = (payload.get("hard_floor") or "0.0.0").strip()
    if not VERSION_RE.fullmatch(min_client) or not VERSION_RE.fullmatch(hard_floor):
        raise ApiError(422, "VERSION_INVALID", "版本号格式非法")
    deadline = payload.get("deadline")
    if deadline:
        try:
            parsed = datetime.fromisoformat(deadline)
        except ValueError as exc:
            raise ApiError(422, "DEADLINE_INVALID", "截止时间必须是 ISO8601") from exc
        if parsed.tzinfo is None:
            parsed = parsed.replace(tzinfo=TZ_UTC_8)
        deadline = parsed.isoformat(timespec="seconds")
    connection.execute("BEGIN IMMEDIATE")
    connection.execute(
        "UPDATE market_update_channels SET min_client=?, hard_floor=?, deadline=?, policy_note=?, "
        "updated_at=?, updated_by=? WHERE id='desktop'",
        (min_client, hard_floor, deadline, (payload.get("policy_note") or "").strip(), now_shanghai(), actor["actor_id"]),
    )
    connection.commit()
    return update_policy(connection)


def admin_summary(connection: sqlite3.Connection) -> dict:
    counts = {
        row["status"]: row["count"] for row in connection.execute(
            "SELECT status, COUNT(*) AS count FROM market_products GROUP BY status"
        ).fetchall()
    }
    gross = connection.execute(
        "SELECT COALESCE(SUM(gross_cents),0) AS total FROM market_ledger_entries"
    ).fetchone()["total"]
    return {
        "products": counts,
        "pending_review": counts.get("pending_review", 0),
        "published": counts.get("published", 0),
        "orders": connection.execute("SELECT COUNT(*) FROM market_orders").fetchone()[0],
        "paid_orders": connection.execute("SELECT COUNT(*) FROM market_orders WHERE status='paid'").fetchone()[0],
        "refunded_orders": connection.execute("SELECT COUNT(*) FROM market_orders WHERE status='refunded'").fetchone()[0],
        "active_licenses": connection.execute("SELECT COUNT(*) FROM market_licenses WHERE status='active'").fetchone()[0],
        "net_gross_cents": gross,
        "open_appeals": connection.execute("SELECT COUNT(*) FROM market_appeals WHERE status='open'").fetchone()[0],
        "distribution_enabled": bool(
            connection.execute("SELECT distribution_enabled FROM market_settings WHERE id='default'").fetchone()[0]
        ),
        "relay": relay_settings(connection),
    }


def distribution_status(connection: sqlite3.Connection) -> dict:
    row = connection.execute(
        "SELECT distribution_enabled, updated_at, updated_by FROM market_settings WHERE id='default'"
    ).fetchone()
    return {
        "distribution_enabled": bool(row["distribution_enabled"]),
        "updated_at": row["updated_at"],
        "updated_by": row["updated_by"],
    }


def update_distribution(connection: sqlite3.Connection, actor: dict, enabled: bool) -> dict:
    """写分发开关（B4）。回读真实落库值，不信任入参；并写一条设置变更审计。"""
    ensure_payment_schema(connection)
    at = now_shanghai()
    connection.execute("BEGIN IMMEDIATE")
    previous = connection.execute(
        "SELECT distribution_enabled FROM market_settings WHERE id='default'"
    ).fetchone()[0]
    try:
        connection.execute(
            "UPDATE market_settings SET distribution_enabled=?, updated_at=?, updated_by=? "
            "WHERE id='default'",
            (int(bool(enabled)), at, actor["actor_id"]),
        )
        connection.execute(
            "INSERT INTO market_settings_events (setting, old_value, new_value, at, actor) "
            "VALUES ('distribution_enabled', ?, ?, ?, ?)",
            (str(int(previous)), str(int(bool(enabled))), at, actor["actor_id"]),
        )
        connection.commit()
    except Exception:
        connection.rollback()
        raise
    stored = distribution_status(connection)
    stored["previous"] = bool(previous)
    stored["requested"] = bool(enabled)
    stored["readback"] = True
    return stored
