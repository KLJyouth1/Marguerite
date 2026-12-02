"""财务只读接口与诚实占位骨架（财务数据模型第 1 步，A3）。

依据：docs/design/financial-data-model-2026-11-30.md §4（API 草图，最小集合）。
风格沿用 ``app/account_api.py``：归属判据只有会话里的 ``mt_users.id``，
按 ``mt_memberships`` 读所属组织的数据；只返回本人 / 本组织数据，不接受
「查谁」的参数；未登录 → 401；无数据 → 空列表 / 不返回汇总字段，不补 0、
不编造、不放假按钮。

骨架边界（先骨架后接通，诚实口径）：
- ``credit-balance`` / ``credit-ledger``：真查 ``mt_credit_accounts`` /
  ``mt_credit_ledger``（011 迁移已建），只读、不写账、不触发额度授予。
- ``share-details`` / ``settlements`` / ``reconciliations`` / ``dashboard``：
  支撑表属阶段 2–3（数据模型 §5.1 三步演进），尚未建——接口给出契约形状，
  状态如实标「未接通」并写明缺哪张表 / 哪个阶段，绝不返回 0 冒充汇总值，
  绝不假装功能已上线。
- ``credit-orders`` / ``payments/callback`` / ``payouts``：外部件（支付 /
  实名 / 提现）未接通——入口校验请求形状后诚实拒绝：充值下单与回调返回
  501（无商户号、无验签密钥，不创建订单、不收款、不入账）；提现按设计稿
  §4 第 7 条返回 422「实名信息待补」（实名认证未接通）。三个入口都不
  触碰账本：本批绝不开启真实计费。

敏感字段规则（数据模型 §4）：银行卡只收、只存后四位（``bank_account_last4``），
完整卡号 / 身份证号 / 支付密码永不进入请求体与数据库；实名只存掩码。
金额一律 ``*_minor``（整数分），积分一律整数，时间一律毫秒时间戳。

命名纪律：本模块的「付费积分」一律 ``credits`` / ``mt_credit_*``；生态
eco 积分（``eco_wallet_ledger``，100 积分/元的单向经济）与 rewards 星辰是
另外两套体系，本模块不读不写，重叠处见合并待裁决清单（报告）。
"""
from __future__ import annotations

import json

from fastapi import APIRouter, Body, Depends, Query, Request
from starlette import status

from app.errors import ApiError
from app.multitenant.api import current_identity, database, writable_identity

router = APIRouter()

# HARDCODED-CONSTANTS
# 分页边界与 account/orders 同一口径（游标 created_at_ms:id，多取一条判 has_more）。
DEFAULT_FINANCE_LEDGER_LIMIT = 50
FINANCE_LEDGER_LIMIT_MAX = 200
CURSOR_MAX_LENGTH = 200
PAGE_PROBE_EXTRA = 1
_CURSOR_SEPARATOR = ":"
# 查询参数的长度上限：kind 枚举名 / 分成 scope id（组织或销售 id）。
KIND_MAX_LENGTH = 32
SCOPE_ID_MAX_LENGTH = 128

# 未接通标记（与 guardian/router.py 的诚实口径同一措辞习惯）。
NOT_CONNECTED = "未接通"

# 阶段边界（数据模型 §5.1）：本批只落第 1 步的积分账本；下述外部件的
# 支撑表 / 渠道都未接通，接口只给形状与诚实原因。
STAGE2_MISSING_TABLES = ("mt_credit_orders", "mt_payments", "mt_refunds")
STAGE3_MISSING_TABLES = (
    "mt_revenue_share_rules", "mt_revenue_share_details", "mt_settlements",
    "mt_payouts", "mt_reconciliations",
)

# 计费快照固定字段（数据模型 §2.1.2）：kind='consume' 的流水才带。
_BILLING_SNAPSHOT_FIELDS = (
    "model", "input_tokens", "output_tokens", "period_factor_bp",
    "points_charged", "pricing_version",
)


def _encode_cursor(created_at_ms: int, row_id: str) -> str:
    return f"{int(created_at_ms)}{_CURSOR_SEPARATOR}{row_id}"


def _decode_cursor(cursor: str | None) -> tuple[int, str] | None:
    if not cursor:
        return None
    timestamp, _, row_id = cursor.partition(_CURSOR_SEPARATOR)
    if not row_id or not timestamp.isdigit():
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "CURSOR_INVALID", "分页游标无效")
    return int(timestamp), row_id


def _org_ids(connection, user_id: str) -> list[str]:
    """当前用户所属组织（与 account_api 同一写法；只读 mt_memberships）。"""
    return [
        str(row["org_id"])
        for row in connection.execute(
            "SELECT org_id FROM mt_memberships WHERE user_id=? ORDER BY org_id",
            (user_id,),
        ).fetchall()
    ]


def _not_connected(check_name: str, missing_tables: tuple[str, ...], stage: str) -> dict:
    """诚实「未接通」载荷：不补 0、不放假数据。"""
    return {
        "items": [],
        "status": NOT_CONNECTED,
        "reason": (
            f"{check_name}未接通：支撑表 {', '.join(missing_tables)} 属"
            f"{stage}（数据模型 §5.1 三步演进），本批只落第 1 步的积分账本；"
            "无真实数据源，不返回 0 冒充，也不编造记录"
        ),
    }


# ---------------------------------------------------------------------------
# 3. GET /api/v1/finance/credit-balance —— 积分余额（只读）
# ---------------------------------------------------------------------------


@router.get("/finance/credit-balance")
def finance_credit_balance(request: Request, identity: dict = Depends(current_identity)):
    """当前用户所属组织的付费积分账户（mt_credit_accounts，只读）。

    诚实口径（数据模型 §4 第 3 条）：无账户时不返回任何汇总字段
    （不用 0 冒充「没有消费」）；多组织用户逐组织返回行。积分是整数，
    ``currency`` 是充值所用结算币种（阶段 1 恒为 CNY，预留多币种）。
    """
    user_id = identity["user"]["id"]
    with database(request).connection() as connection:
        org_ids = _org_ids(connection, user_id)
        rows = []
        for org_id in org_ids:
            row = connection.execute(
                """SELECT org_id,balance,frozen,total_recharged,total_consumed,
                          total_refunded,total_granted,currency,updated_at_ms
                   FROM mt_credit_accounts WHERE org_id=?""",
                (org_id,),
            ).fetchone()
            if row is not None:
                rows.append(row)
    if not rows:
        # 没有账户：items 为空，不返回 balance 等字段（不补 0）。
        return {"items": []}
    return {
        "items": [
            {
                "org_id": row["org_id"],
                "balance": int(row["balance"]),
                "frozen": int(row["frozen"]),
                "total_recharged": int(row["total_recharged"]),
                "total_consumed": int(row["total_consumed"]),
                "currency": row["currency"],
            }
            for row in rows
        ]
    }


# ---------------------------------------------------------------------------
# 4. GET /api/v1/finance/credit-ledger —— 积分流水（只读，只追加账本的查询）
# ---------------------------------------------------------------------------


@router.get("/finance/credit-ledger")
def finance_credit_ledger(
    request: Request,
    limit: int = Query(default=DEFAULT_FINANCE_LEDGER_LIMIT, ge=1, le=FINANCE_LEDGER_LIMIT_MAX),
    cursor: str | None = Query(default=None, max_length=CURSOR_MAX_LENGTH),
    kind: str | None = Query(default=None, max_length=KIND_MAX_LENGTH),
    identity: dict = Depends(current_identity),
):
    """当前用户所属组织的积分流水（mt_credit_ledger，只读，游标翻页）。

    消耗类（kind='consume'）流水带 ``billing_snapshot``
    （model / input_tokens / output_tokens / period_factor_bp /
    points_charged / pricing_version，计费快照原样返回）；快照里没有的
    字段按「接口未返回该字段」处理，不补 0。流水只追加：本接口绝不写账。
    """
    if kind is not None and kind not in ("recharge", "consume", "refund", "reversal", "grant"):
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "LEDGER_KIND_INVALID", "流水类型过滤值无效")
    user_id = identity["user"]["id"]
    decoded = _decode_cursor(cursor)
    params: list[object] = [user_id]
    kind_clause = ""
    if kind is not None:
        kind_clause = " AND l.kind=?"
        params.append(kind)
    after = ""
    if decoded is not None:
        after = " AND (l.created_at_ms < ? OR (l.created_at_ms = ? AND l.id < ?))"
        params.extend([decoded[0], decoded[0], decoded[1]])
    params.append(limit + PAGE_PROBE_EXTRA)
    with database(request).connection() as connection:
        rows = connection.execute(
            f"""SELECT l.id,l.org_id,l.kind,l.delta,l.balance_after,l.order_id,l.task_id,
                       l.billing_snapshot_json,l.reason,l.created_at_ms
                FROM mt_credit_ledger l
                JOIN mt_memberships m ON m.org_id=l.org_id AND m.user_id=?
                WHERE 1=1{kind_clause}{after}
                ORDER BY l.created_at_ms DESC, l.id DESC
                LIMIT ?""",
            tuple(params),
        ).fetchall()
    page = rows[:limit]
    next_cursor = None
    if len(rows) > limit and page:
        last = page[len(page) - PAGE_PROBE_EXTRA]
        next_cursor = _encode_cursor(int(last["created_at_ms"]), str(last["id"]))
    items = []
    for row in page:
        item = {
            "id": row["id"],
            "org_id": row["org_id"],
            "kind": row["kind"],
            "delta": int(row["delta"]),
            "balance_after": int(row["balance_after"]),
            "reason": row["reason"],
            "created_at_ms": int(row["created_at_ms"]),
        }
        # 关联单号可空（充值流水才有 order_id，消耗流水才有 task_id）：
        # 空值如实省略，不补空串、不补 0。
        if row["order_id"]:
            item["order_id"] = row["order_id"]
        if row["task_id"]:
            item["task_id"] = row["task_id"]
        if row["kind"] == "consume" and row["billing_snapshot_json"]:
            try:
                snapshot = json.loads(str(row["billing_snapshot_json"]))
            except ValueError:
                snapshot = None
            if isinstance(snapshot, dict):
                # 只回快照里真实存在的固定字段（缺失就省略，前端按
                # 「接口未返回该字段」显示，不编造）。
                item["billing_snapshot"] = {
                    key: snapshot[key] for key in _BILLING_SNAPSHOT_FIELDS if key in snapshot
                }
        items.append(item)
    return {"items": items, "next_cursor": next_cursor}


# ---------------------------------------------------------------------------
# 5. GET /api/v1/finance/share-details —— 分成明细（阶段 3，未接通）
# ---------------------------------------------------------------------------


@router.get("/finance/share-details")
def finance_share_details(
    limit: int = Query(default=DEFAULT_FINANCE_LEDGER_LIMIT, ge=1, le=FINANCE_LEDGER_LIMIT_MAX),
    cursor: str | None = Query(default=None, max_length=CURSOR_MAX_LENGTH),
    scope_id: str | None = Query(default=None, max_length=SCOPE_ID_MAX_LENGTH),
    identity: dict = Depends(current_identity),
):
    """创作者查自己的分成明细（数据模型 §4 第 5 条形状）。

    阶段 3 的表（mt_revenue_share_details / mt_settlements）未建：诚实标
    未接通并给原因，不返回 0、不放假记录；平台侧查全部走管理端接口（另定）。
    """
    _ = scope_id  # 形状占位：表落地后按 scope_id 过滤；未接通时不消费。
    return _not_connected("分成明细", STAGE3_MISSING_TABLES, "阶段 3")


# ---------------------------------------------------------------------------
# 6. GET /api/v1/finance/settlements —— 结算单（阶段 3，未接通）
# ---------------------------------------------------------------------------


@router.get("/finance/settlements")
def finance_settlements(
    limit: int = Query(default=DEFAULT_FINANCE_LEDGER_LIMIT, ge=1, le=FINANCE_LEDGER_LIMIT_MAX),
    cursor: str | None = Query(default=None, max_length=CURSOR_MAX_LENGTH),
    period_start_ms: int | None = Query(default=None, ge=0),
    identity: dict = Depends(current_identity),
):
    """月结单列表（数据模型 §4 第 6 条形状：月结、T+15、paid_minor 如实）。

    阶段 3 的表（mt_settlements）未建：诚实标未接通；绝不把「没有结算
    单」伪装成「已结清 0 元」。
    """
    _ = period_start_ms  # 形状占位：表落地后按周期过滤。
    return _not_connected("结算单", STAGE3_MISSING_TABLES, "阶段 3")


# ---------------------------------------------------------------------------
# 8. GET /api/v1/finance/reconciliations —— 渠道对账查询（阶段 3，未接通）
# ---------------------------------------------------------------------------


@router.get("/finance/reconciliations")
def finance_reconciliations(
    provider: str | None = Query(default=None, max_length=32),
    recon_date: str | None = Query(default=None, max_length=10),
    identity: dict = Depends(current_identity),
):
    """日对账结果查询（数据模型 §4 第 8 条形状）。

    渠道未接通（无对账文件）、mt_reconciliations（阶段 3）未建：诚实标
    未接通；渠道总额等「现在没有真实来源」的字段一律不给，不补 0。
    """
    _ = provider, recon_date  # 形状占位：渠道接通后按渠道 + 日期过滤。
    return _not_connected("渠道对账", STAGE3_MISSING_TABLES, "阶段 3")


# ---------------------------------------------------------------------------
# 9. GET /api/v1/finance/dashboard —— 经营仪表盘（阶段 2–4 数据源，未接通）
# ---------------------------------------------------------------------------

_DASHBOARD_FIELDS = (
    "recharge_minor", "subscription_minor", "share_platform_minor",
    "creator_payable_minor", "upstream_cost_minor", "pending_settlements",
)


@router.get("/finance/dashboard")
def finance_dashboard(
    period_start_ms: int | None = Query(default=None, ge=0),
    period_end_ms: int | None = Query(default=None, ge=0),
    identity: dict = Depends(current_identity),
):
    """经营仪表盘（数据模型 §4 第 9 条形状）。

    六个口径全部要求真实汇总（充值 / 订阅 / 抽成 / 应付创作者 / 上游
    成本 / 待结算数）；对应数据源（充值订单、订阅、分成、对账）都在
    阶段 2–4，未接线。诚实做法：逐字段列出「接口未返回该字段」的名单
    （前端按约定显示该文案），绝不补 0、不放假数字。已登录是数据主体
    门槛，但仪表盘本身是运营侧口径，上线前不含任何跨主体数据。
    """
    _ = period_start_ms, period_end_ms  # 形状占位：默认本月，数据源接线后生效。
    return {
        "status": NOT_CONNECTED,
        "fields_unavailable": list(_DASHBOARD_FIELDS),
        "reason": (
            "经营仪表盘未接通：六个口径的数据源（充值订单 / 订阅收入 / "
            "集市分成 / 创作者应付 / 上游成本 / 待结算数）属阶段 2–4，"
            "均未接线；逐字段列名如上，不补 0、不编造"
        ),
    }


# ---------------------------------------------------------------------------
# 1. POST /api/v1/finance/credit-orders —— 充值下单（骨架，诚实拒绝）
# ---------------------------------------------------------------------------


@router.post("/finance/credit-orders")
def finance_credit_orders(
    request: Request,
    payload: dict = Body(default=None),
    identity: dict = Depends(writable_identity),
):
    """积分充值下单入口的形状校验 + 诚实占位（不创建订单、不收款）。

    设计稿 §4 第 1 条：下单不扣费，只建单，支付成功后由回调入账。
    本批的外部件边界（主文档 §7 诚实边界 1：没有真实商户号就收不了钱）：
    校验请求形状（points 正整数、provider 枚举、idempotency_key 非空）
    后返回 501 —— 无商户号、无渠道，订单表（mt_credit_orders，阶段 2）
    也不建。绝不返回假订单号、绝不让前端出现一个永远付不了款的按钮。
    """
    _validate_recharge_payload(payload)
    raise ApiError(
        status.HTTP_501_NOT_IMPLEMENTED,
        "FINANCE_PAYMENT_NOT_CONNECTED",
        "支付通道未接通（无商户号）：充值下单未开通，未创建订单、未收款；"
        "渠道接通（阶段 4）后开通",
    )


def _validate_recharge_payload(payload: dict) -> None:
    """入口形状校验（只验形状，不建任何单、不写任何账）。"""
    if not isinstance(payload, dict):
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_BODY_INVALID", "请求体必须是 JSON 对象")
    points = payload.get("points")
    if not isinstance(points, int) or isinstance(points, bool) or points <= 0:
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_POINTS_INVALID", "购买积分必须是正整数")
    provider = payload.get("provider")
    if provider not in ("sandbox", "wechat", "alipay", "stripe"):
        raise ApiError(
            status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_PROVIDER_INVALID",
            "支付渠道只支持 sandbox / wechat / alipay / stripe",
        )
    idempotency_key = payload.get("idempotency_key")
    if not isinstance(idempotency_key, str) or not idempotency_key.strip():
        raise ApiError(
            status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_IDEMPOTENCY_KEY_REQUIRED",
            "充值下单必须携带 idempotency_key（重复提交只建一单）",
        )
    if ":" in idempotency_key:
        raise ApiError(
            status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_IDEMPOTENCY_KEY_INVALID",
            "idempotency_key 内不许包含 ':'（幂等键分隔符）",
        )


# ---------------------------------------------------------------------------
# 2. POST /api/v1/finance/payments/callback —— 支付回调（骨架，诚实拒绝）
# ---------------------------------------------------------------------------


@router.post("/finance/payments/callback")
def finance_payments_callback(payload: dict = Body(default=None)):
    """渠道回调入口的骨架（诚实拒绝：无验签密钥，绝不入账）。

    设计稿 §4 第 2 条：回调先写 mt_payment_events 去重再入账。本批没有
    任何接通的渠道与回调验签密钥（密钥只走安全存储 / 环境变量，绝不进
    代码），所以一律 501 拒绝受理：不写事件、不发积分、不更新订单。
    渠道侧调用方按 501 的 code 判断「平台尚未受理回调」。
    """
    _ = payload  # 形状占位：渠道接通后校验 provider/event_id/签名。
    raise ApiError(
        status.HTTP_501_NOT_IMPLEMENTED,
        "FINANCE_PAYMENT_NOT_CONNECTED",
        "支付回调未接通：无渠道验签密钥，回调一律不受理、不写事件、不入账；"
        "渠道接通（阶段 4）后开通",
    )


# ---------------------------------------------------------------------------
# 7. POST /api/v1/finance/payouts —— 提现申请（骨架，按设计稿 422）
# ---------------------------------------------------------------------------


@router.post("/finance/payouts")
def finance_payouts(
    request: Request,
    payload: dict = Body(default=None),
    identity: dict = Depends(writable_identity),
):
    """创作者提现申请入口的形状校验 + 设计稿规定的诚实占位。

    设计稿 §4 第 7 条：实名未认证时 422 + 「实名信息待补」。本批实名
    认证未接通（主文档 §7 诚实边界 3），所以一律按该条返回 422；提现
    单表（mt_payouts，阶段 3）也不建。银行卡只收后四位
    （bank_account_last4）：传完整卡号直接 422 拒绝，完整卡号、身份证号、
    支付密码永不进入请求体与数据库。
    """
    _validate_payout_payload(payload)
    raise ApiError(
        status.HTTP_422_UNPROCESSABLE_ENTITY,
        "FINANCE_IDENTITY_PENDING",
        "实名信息待补：实名认证未接通，提现申请暂不受理（阶段 2 起接入实名校验）",
    )


def _validate_payout_payload(payload: dict) -> None:
    if not isinstance(payload, dict):
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_BODY_INVALID", "请求体必须是 JSON 对象")
    amount_minor = payload.get("amount_minor")
    if not isinstance(amount_minor, int) or isinstance(amount_minor, bool) or amount_minor <= 0:
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_AMOUNT_INVALID", "提现金额必须是正整数分")
    bank_name = payload.get("bank_name")
    if not isinstance(bank_name, str) or not bank_name.strip():
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_BANK_NAME_REQUIRED", "必须提供银行名")
    last4 = payload.get("bank_account_last4")
    if not isinstance(last4, str) or not last4.isdigit() or len(last4) != 4:
        raise ApiError(
            status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_BANK_ACCOUNT_LAST4_INVALID",
            "银行卡号只接收后四位（bank_account_last4，4 位数字）；完整卡号永不入库",
        )
    # 只收后四位：任何更长的卡号字段都拒绝（PIPL / 数据模型 §4 敏感字段规则）。
    for banned in ("bank_account", "card_number", "id_number", "pay_password"):
        if payload.get(banned):
            raise ApiError(
                status.HTTP_422_UNPROCESSABLE_ENTITY, "FINANCE_SENSITIVE_FIELD_REJECTED",
                f"不接受敏感字段 {banned}：完整卡号 / 身份证号 / 支付密码永不入库",
            )


__all__ = ["router", "NOT_CONNECTED", "STAGE2_MISSING_TABLES", "STAGE3_MISSING_TABLES"]
