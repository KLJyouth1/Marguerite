from __future__ import annotations

import hashlib
import hmac
import json
import os

from app.billing import accounts, coupons, features, quota_ledger, receipts, referrals
from app.billing import state as order_state
from app.config import production_mode
from app.errors import ApiError
from app import rewards

from .audit import write_audit
from .quota import QuotaService, period_bounds
from .resources import require_membership
from .util import json_text, new_id, now_ms
from .wechat_pay import WechatNativeProvider, env_config as wechat_env_config
from .alipay_pay import AlipayProvider, env_config as alipay_env_config


def _verify_quota_grant(connection, order, plan, at: int) -> dict[str, int]:
    """付费成功后回读配额发放；缺一行就报错，避免“付了钱但 0 额度”。"""
    granted: dict[str, int] = {}
    for unit, prefix in (("token", "token"), ("edg_cache", "edg")):
        expected = int(plan[f"{prefix}_quota"])
        start, _ = period_bounds(plan["quota_period"], at)
        source_id = f"{order['id']}:{start}"
        if expected > 0:
            ledger = connection.execute(
                """SELECT granted_delta FROM mt_quota_ledger
                WHERE org_id=? AND unit=? AND period_start_ms=? AND source_type='period' AND source_id=?""",
                (order["org_id"], unit, start, source_id),
            ).fetchone()
            balance = connection.execute(
                "SELECT granted FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
                (order["org_id"], unit, start),
            ).fetchone()
            if ledger is None or int(ledger["granted_delta"]) != expected or balance is None or int(balance["granted"]) < expected:
                raise ApiError(
                    500, "QUOTA_GRANT_MISSING",
                    f"付费成功但配额未足额到账：{unit} 期望 {expected}，"
                    f"账本 {None if ledger is None else ledger['granted_delta']}，"
                    f"余额 {None if balance is None else balance['granted']}",
                )
        granted[unit] = expected
    return granted


class SandboxProvider:
    name = "sandbox"

    def __init__(self, secret: str) -> None:
        if not secret:
            raise ValueError("沙箱签名密钥不能为空")
        self.secret = secret.encode("utf-8")

    def create_order(self, order_id: str) -> str:
        return f"sandbox_{order_id}"

    def callback(self, order: dict, event_id: str, event_type: str) -> tuple[dict[str, str], bytes]:
        amount = order["payable_minor"] if "payable_minor" in order else order["amount_minor"]
        body = json_text({
            "order_id": order["id"], "provider_order_id": order["provider_order_id"],
            "amount_minor": amount, "currency": order["currency"], "event_type": event_type,
        }).encode("utf-8")
        timestamp = str(now_ms())
        signature = hmac.new(self.secret, f"{event_id}.{timestamp}.".encode("ascii") + body, hashlib.sha256).hexdigest()
        return {
            "X-Sandbox-Event-Id": event_id, "X-Sandbox-Timestamp": timestamp,
            "X-Sandbox-Signature": signature, "Content-Type": "application/json",
        }, body

    def verify_callback(self, headers: dict[str, str], raw_body: bytes) -> dict:
        normalized = {key.lower(): value for key, value in headers.items()}
        event_id = normalized.get("x-sandbox-event-id", "")
        timestamp = normalized.get("x-sandbox-timestamp", "")
        supplied = normalized.get("x-sandbox-signature", "")
        if not event_id or not timestamp.isdigit() or abs(now_ms() - int(timestamp)) > 5 * 60 * 1000:
            raise ApiError(401, "PAYMENT_SIGNATURE_INVALID", "沙箱回调事件或时间戳无效")
        expected = hmac.new(self.secret, f"{event_id}.{timestamp}.".encode("ascii") + raw_body, hashlib.sha256).hexdigest()
        if not supplied or not hmac.compare_digest(supplied, expected):
            raise ApiError(401, "PAYMENT_SIGNATURE_INVALID", "沙箱回调验签失败")
        try:
            payload = json.loads(raw_body)
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            raise ApiError(422, "PAYMENT_PAYLOAD_INVALID", "回调不是有效 JSON") from exc
        if payload.get("event_type") not in {"pending", "paid", "failed", "refunded"}:
            raise ApiError(422, "PAYMENT_PAYLOAD_INVALID", "回调事件类型无效")
        return {"event_id": event_id, "payload": payload, "payload_hash": hashlib.sha256(raw_body).hexdigest()}


class PaymentService:
    def __init__(self, db, *, sandbox_secret: str = "", wechat=None) -> None:
        self.db = db
        # 未配置密钥时不构造 provider：读接口仍可用，创建订单/回调会 fail-closed。
        self.sandbox = SandboxProvider(sandbox_secret) if sandbox_secret else None
        self._alipay_error = ""
        try:
            alipay_config = alipay_env_config()
            self.alipay = AlipayProvider(**alipay_config) if alipay_config else None
        except ValueError as exc:
            self.alipay = None
            self._alipay_error = str(exc)
        self._wechat_error = ""
        if wechat is not None:
            self.wechat = wechat
        else:
            # 配置存在但无效（例如 API v3 key 长度不对）时，不应阻断余额/沙箱订单。
            # 这里 fail-closed 记录原因，只在真正选择微信支付时返回 503。
            config = wechat_env_config()
            if config:
                try:
                    self.wechat = WechatNativeProvider(**config)
                except (ValueError, OSError) as exc:
                    # 证书路径指向不存在/不可读的文件时 _load_private_key 抛 OSError，
                    # 只捕 ValueError 会让每次构造 PaymentService 都崩溃，连沙箱/余额
                    # 订单也跟着不可用；此处与 marketplace/service.py 的做法一致，
                    # 记下原因 fail-closed，只在真正选微信支付时返回 503。
                    self.wechat = None
                    self._wechat_error = str(exc)
            else:
                self.wechat = None

    def _alipay(self) -> AlipayProvider:
        if self.alipay is None:
            detail = self._alipay_error or (
                "支付宝未配置：请设置 ALIPAY_APPID / ALIPAY_APP_PRIVATE_KEY_PATH / "
                "ALIPAY_PUBLIC_KEY_PATH / ALIPAY_NOTIFY_URL"
            )
            raise ApiError(503, "PAYMENT_NOT_CONFIGURED", detail)
        return self.alipay

    def _sandbox(self) -> SandboxProvider:
        if self.sandbox is None:
            raise ApiError(
                503, "PAYMENT_NOT_CONFIGURED",
                "沙箱支付未配置：请设置 SANDBOX_PAYMENT_SECRET 后再创建订单或接收回调",
            )
        return self.sandbox

    def _wechat(self) -> WechatNativeProvider:
        if self.wechat is None:
            detail = self._wechat_error or (
                "微信支付未配置：请设置 WECHAT_MCHID / WECHAT_APPID / WECHAT_APIV3_KEY / "
                "WECHAT_CERT_PATH / WECHAT_CERT_SERIAL / WECHAT_NOTIFY_URL"
            )
            raise ApiError(503, "PAYMENT_NOT_CONFIGURED", detail)
        return self.wechat

    def available_providers(self) -> list[str]:
        providers = ["sandbox"] if self.sandbox and not production_mode() else []
        if self.wechat is not None:
            providers.append("wechat")
        if self.alipay is not None:
            providers.append("alipay")
        return providers

    @staticmethod
    def _order(row) -> dict:
        return dict(row)

    def _order_row(self, connection, order_id: str):
        row = connection.execute("SELECT * FROM mt_orders WHERE id=?", (order_id,)).fetchone()
        if row is None:
            raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
        return row

    def create_order(self, *, user_id: str, org_id: str, plan_code: str, provider: str,
                     idempotency_key: str, base_url: str, now_ms: int | None = None,
                     coupon_codes: list[str] | None = None, use_balance: bool = False,
                     self_serve: bool = True) -> dict:
        if not idempotency_key.strip():
            raise ApiError(422, "IDEMPOTENCY_KEY_REQUIRED", "Idempotency-Key 不能为空")
        at = now_ms if now_ms is not None else globals()["now_ms"]()
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id, ("owner", "admin"))
            existing = connection.execute(
                "SELECT * FROM mt_orders WHERE org_id=? AND user_id=? AND idempotency_key=?",
                (org_id, user_id, idempotency_key),
            ).fetchone()
            if existing is not None:
                if existing["plan_code"] != plan_code or existing["provider"] != provider:
                    raise ApiError(409, "IDEMPOTENCY_CONFLICT", "幂等键已用于另一订单")
                return self._order(existing)
            if provider == "balance":
                # 纯余额结算不需要第三方通道；余额不足时在算价后直接拒绝，不生成待支付死单。
                if not use_balance:
                    raise ApiError(422, "BALANCE_PAYMENT_REQUIRES_BALANCE", "余额支付必须启用 use_balance")
            elif provider == "wechat":
                self._wechat()
            elif provider == "alipay":
                self._alipay()
            elif provider == "sandbox":
                if production_mode():
                    raise ApiError(
                        503, "PAYMENT_NOT_CONFIGURED",
                        "生产环境未接入真实支付通道，已拒绝沙箱下单（会白送套餐与额度）",
                    )
                self._sandbox()
            else:
                raise ApiError(501, "PAYMENT_PROVIDER_NOT_CONFIGURED", f"支付渠道 {provider} 未接入")
            plan = connection.execute("SELECT * FROM mt_plans WHERE code=? AND active=1", (plan_code,)).fetchone()
            if plan is None:
                raise ApiError(404, "PLAN_NOT_FOUND", "计划不存在或已停用")
            if self_serve:
                # 档位 scope 与价格是自助购买的唯一门禁：团队/企业档（price_cents=null）
                # 只能候补或人工开通，不能被 0 元或前端绕过下单。
                tier = None
                if "tier_id" in plan.keys() and plan["tier_id"]:
                    try:
                        tier = connection.execute(
                            "SELECT scope,price_cents FROM license_tiers WHERE id=?",
                            (plan["tier_id"],),
                        ).fetchone()
                    except Exception as exc:  # noqa: BLE001
                        # 纯 mt_* 单测库没有站点 license_tiers；生产站点库一定有。
                        if "no such table" not in str(exc).lower():
                            raise
                if tier is not None and (
                    tier["scope"] != "individual" or tier["price_cents"] is None
                    or int(tier["price_cents"]) <= 0
                ):
                    raise ApiError(
                        409, "PLAN_NOT_SELF_SERVE",
                        "该档位为团队/企业或免费档，不开放自助下单；请联系运营开通",
                    )
            campaign = connection.execute(
                """SELECT * FROM mt_campaigns WHERE active=1 AND starts_at_ms<=? AND ends_at_ms>?
                ORDER BY priority DESC,id LIMIT 1""", (at, at),
            ).fetchone()
            percent_off = campaign["percent_off"] if campaign else 0
            amount = (plan["price_minor"] * (100 - percent_off) + 50) // 100

            quoted = coupons.quote(connection, coupon_codes or [], org_id, amount, at_ms=at)
            after_coupon = amount - quoted["discount_minor"]
            balance_available = 0
            balance_applied = 0
            if use_balance and after_coupon > 0:
                accounts.ensure_org_account(connection, org_id, at_ms=at)
                balance_available = accounts.balance_of(connection, org_id)["available_minor"]
                balance_applied = min(after_coupon, max(balance_available, 0))
            payable = after_coupon - balance_applied
            if provider == "balance" and payable > 0:
                raise ApiError(402, "BALANCE_INSUFFICIENT", "账户余额不足，请选择第三方支付或先充值")

            order_id = new_id()
            # 微信的 prepay_id / code_url 在「去支付」时才申请，下单阶段先留空。
            provider_order_id = (
                self._sandbox().create_order(order_id) if payable > 0 and provider == "sandbox" else None
            )
            snapshot = base_url.rstrip("/")
            notify_url = f"{snapshot}/api/v1/payments/{provider}/callback"
            if provider == "wechat":
                # 实际发给微信的 notify_url 取自 WECHAT_NOTIFY_URL（见 WechatNativeProvider），
                # 订单行里存的回调地址必须与之一致，否则事后按订单查回调地址会查到
                # 一个微信根本不会调用的地址。配置缺失时 create_order 前面已由
                # _wechat() 拒绝，不会走到这里；这里只做一致性兜底。
                wechat_cfg = wechat_env_config()
                if wechat_cfg:
                    notify_url = wechat_cfg["notify_url"]
            connection.execute(
                """INSERT INTO mt_orders
                (id,org_id,user_id,idempotency_key,plan_code,plan_version,plan_snapshot_json,
                 campaign_snapshot_json,coupon_code,coupon_snapshot_json,discount_minor,balance_applied_minor,
                 amount_minor,payable_minor,currency,provider,provider_order_id,status,
                 callback_base_url,notify_url,payment_split_json,created_at_ms,updated_at_ms,paid_at_ms,refunded_at_ms)
                VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,'created',?,?,?,?,?,NULL,NULL)""",
                (order_id, org_id, user_id, idempotency_key, plan_code, plan["version"], json_text(dict(plan)),
                 json_text(dict(campaign) if campaign else {}),
                 quoted["codes"][0] if quoted["codes"] else None, quoted.get("snapshot", "[]"),
                 quoted["discount_minor"], balance_applied, amount, payable, plan["currency"], provider,
                 provider_order_id, snapshot, notify_url,
                 json_text({"balance_minor": balance_applied, "provider_minor": payable}), at, at),
            )
            order = order_state.transition(
                connection, self._order_row(connection, order_id), "pending",
                actor_type="user", actor_id=user_id, reason="提交订单", at_ms=at,
            )
            if quoted["items"]:
                coupons.reserve(connection, quoted, org_id=org_id, user_id=user_id, order_id=order_id, at_ms=at)
            if balance_applied > 0:
                accounts.charge(
                    connection, org_id=org_id, amount_minor=balance_applied,
                    idempotency_key=f"order:{order_id}:balance", source_type="order", source_id=order_id,
                    actor_type="user", actor_id=user_id, memo="订单余额抵扣", at_ms=at,
                )
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=user_id, action="order.create",
                object_type="order", object_id=order_id,
                after={"provider": provider, "amount_minor": amount, "discount_minor": quoted["discount_minor"],
                       "balance_applied_minor": balance_applied, "payable_minor": payable,
                       "coupon_codes": quoted["codes"], "currency": plan["currency"], "mode": provider},
                at_ms=at,
            )
            if payable == 0:
                settled = self._mark_paid(connection, order, f"balance-{order_id}", at,
                                          actor_type="system", actor_id="balance")
                return self._order(settled)
            return self._order(self._order_row(connection, order_id))

    def get_order(self, user_id: str, org_id: str, order_id: str) -> dict:
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id, ("owner", "admin"))
            row = connection.execute("SELECT * FROM mt_orders WHERE id=? AND org_id=?", (order_id, org_id)).fetchone()
            if row is None:
                raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
            return self._order(row)

    def list_orders(self, connection, *, org_id: str | None = None, status: str | None = None,
                    limit: int = 200, offset: int = 0) -> list[dict]:
        where, params = self._orders_filter(org_id=org_id, status=status)
        rows = connection.execute(
            f"SELECT * FROM mt_orders{where} ORDER BY created_at_ms DESC,id LIMIT ? OFFSET ?",
            tuple(params + [limit, offset]),
        ).fetchall()
        return [dict(row) for row in rows]

    def count_orders(self, connection, *, org_id: str | None = None, status: str | None = None) -> int:
        where, params = self._orders_filter(org_id=org_id, status=status)
        return int(connection.execute(f"SELECT COUNT(*) AS n FROM mt_orders{where}", tuple(params)).fetchone()["n"])

    @staticmethod
    def _orders_filter(*, org_id: str | None = None, status: str | None = None) -> tuple[str, list[object]]:
        clauses = []
        params: list[object] = []
        if org_id:
            clauses.append("org_id=?")
            params.append(org_id)
        if status:
            clauses.append("status=?")
            params.append(status)
        return ((" WHERE " + " AND ".join(clauses)) if clauses else ""), params

    def cancel_order(self, order_id: str, *, actor_type: str, actor_id: str, reason: str,
                     org_id: str | None = None, now_ms: int | None = None) -> dict:
        at = now_ms if now_ms is not None else globals()["now_ms"]()
        with self.db.transaction() as connection:
            order = self._order_row(connection, order_id)
            if org_id and order["org_id"] != org_id:
                raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
            if order["status"] not in {"created", "pending", "anomaly"}:
                raise ApiError(409, "ORDER_STATE_CONFLICT", "当前状态不能取消，已支付订单请走退款")
            updated = order_state.transition(connection, order, "cancelled", actor_type=actor_type,
                                             actor_id=actor_id, reason=reason, at_ms=at)
            released = coupons.release(connection, order_id, at)
            if order["balance_applied_minor"] > 0:
                accounts.refund_to_balance(
                    connection, org_id=order["org_id"], amount_minor=order["balance_applied_minor"],
                    idempotency_key=f"order:{order_id}:cancel-balance", source_type="order_cancel",
                    source_id=order_id, actor_type=actor_type, actor_id=actor_id,
                    memo="取消订单退回余额", at_ms=at,
                )
            write_audit(connection, org_id=order["org_id"], actor_type=actor_type, actor_id=actor_id,
                        action="order.cancel", object_type="order", object_id=order_id,
                        before={"status": order["status"]},
                        after={"status": "cancelled", "released_coupons": released, "reason": reason}, at_ms=at)
            return self._order(self._order_row(connection, order_id))

    def create_payment(self, user_id: str, org_id: str, order_id: str) -> dict:
        """去支付：按订单渠道申请支付参数（微信返回 code_url，供前端出二维码）。"""
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id, ("owner", "admin"))
            row = connection.execute(
                "SELECT * FROM mt_orders WHERE id=? AND org_id=?", (order_id, org_id)
            ).fetchone()
            if row is None:
                raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
            order = dict(row)
            if order["status"] not in {"created", "pending"}:
                raise ApiError(409, "ORDER_STATE_CONFLICT", "当前状态不能支付")
            if int(order["payable_minor"]) <= 0:
                raise ApiError(409, "ORDER_NOT_PAYABLE", "该订单无需外部支付")
            provider = order["provider"]
            plan_snapshot = json.loads(order["plan_snapshot_json"] or "{}")
            channel = self._wechat() if provider == "wechat" else (self._alipay() if provider == "alipay" else self._sandbox())
        description = f"Marguerite {plan_snapshot.get('name') or order['plan_code']}"
        result = channel.create_payment(order, description) if provider in ("wechat", "alipay") else {
            "provider": "sandbox", "code_url": "", "provider_order_id": order["provider_order_id"] or "",
        }
        return {"order": order, "payment": result, "channel": {"mode": provider}}

    def process_callback(self, provider: str, headers: dict[str, str], raw_body: bytes,
                         now_ms: int | None = None) -> dict:
        if provider == "sandbox":
            verified = self._sandbox().verify_callback(headers, raw_body)
        elif provider == "wechat":
            verified = self._wechat().verify_callback(headers, raw_body)
        elif provider == "alipay":
            verified = self._alipay().verify_callback(headers, raw_body)
        else:
            raise ApiError(501, "PAYMENT_PROVIDER_NOT_CONFIGURED", f"支付渠道 {provider} 未接入")
        event_id = verified["event_id"]
        payload = verified["payload"]
        at = now_ms if now_ms is not None else globals()["now_ms"]()
        with self.db.transaction() as connection:
            previous = connection.execute(
                "SELECT * FROM mt_payment_events WHERE provider=? AND event_id=?", (provider, event_id),
            ).fetchone()
            if previous is not None:
                if previous["payload_hash"] != verified["payload_hash"]:
                    raise ApiError(409, "PAYMENT_EVENT_CONFLICT", "相同事件 ID 对应不同载荷")
                order = connection.execute("SELECT * FROM mt_orders WHERE id=?", (previous["order_id"],)).fetchone()
                return {"order": self._order(order), "duplicate": True, "mode": provider}
            order = connection.execute(
                "SELECT * FROM mt_orders WHERE id=? AND provider=?", (payload.get("order_id"), provider),
            ).fetchone()
            if order is None:
                raise ApiError(404, "ORDER_NOT_FOUND", "回调对应订单不存在")
            event_type = payload["event_type"]
            provider_ref = str(payload.get("provider_order_id") or "")
            if provider_ref and order["provider_order_id"] and provider_ref != order["provider_order_id"]:
                raise ApiError(409, "PAYMENT_AMOUNT_MISMATCH", "回调单号与订单不一致")
            # 退款回调携带的是退款金额，不能拿它比对原单应付；只有支付成功才核对金额与币种。
            if event_type == "paid" and (
                int(payload.get("amount_minor") or 0) != int(order["payable_minor"])
                or payload.get("currency") != order["currency"]
            ):
                raise ApiError(409, "PAYMENT_AMOUNT_MISMATCH", "回调金额或币种不匹配")
            if event_type == "paid" and provider_ref and not order["provider_order_id"]:
                connection.execute(
                    "UPDATE mt_orders SET provider_order_id=?,updated_at_ms=? WHERE id=?",
                    (provider_ref, at, order["id"]),
                )
                order = connection.execute("SELECT * FROM mt_orders WHERE id=?", (order["id"],)).fetchone()
            connection.execute(
                """INSERT INTO mt_payment_events
                (provider,event_id,order_id,event_type,payload_hash,received_at_ms) VALUES(?,?,?,?,?,?)""",
                (provider, event_id, order["id"], event_type, verified["payload_hash"], at),
            )
            if event_type == "paid" and order["status"] == "paid":
                return {"order": self._order(order), "duplicate": True, "mode": provider}
            if event_type == "refunded" and order["status"] == "refunded":
                return {"order": self._order(order), "duplicate": True, "mode": provider}
            if event_type == "failed" and order["status"] == "failed":
                return {"order": self._order(order), "duplicate": True, "mode": provider}
            if event_type == "paid":
                result = self._mark_paid(connection, order, event_id, at,
                                         actor_type="system", actor_id=provider)
            elif event_type == "refunded":
                result = self._mark_refunded(connection, order, event_id, at,
                                             actor_type="system", actor_id=provider, reason="支付渠道退款回调")
            elif event_type == "failed":
                result = order_state.transition(
                    connection, order, "failed", actor_type="system", actor_id=provider,
                    reason="支付失败回调", at_ms=at,
                )
                # 失败订单是终态（cancel 不接受 failed），必须在回调里释放预占：
                # 否则余额抵扣被永久扣走、优惠券额度被永久占用。
                released = coupons.release(connection, order["id"], at)
                if order["balance_applied_minor"] > 0:
                    accounts.refund_to_balance(
                        connection, org_id=order["org_id"], amount_minor=order["balance_applied_minor"],
                        idempotency_key=f"order:{order['id']}:fail-balance", source_type="order_fail",
                        source_id=order["id"], actor_type="system", actor_id=provider,
                        memo="支付失败退回余额", at_ms=at,
                    )
                write_audit(connection, org_id=order["org_id"], actor_type="system", actor_id=provider,
                            action="payment.failed", object_type="order", object_id=order["id"],
                            before={"status": order["status"]},
                            after={"status": "failed", "event_id": event_id,
                                   "released_coupons": released,
                                   "balance_refunded_minor": int(order["balance_applied_minor"])},
                            at_ms=at)
            else:
                result = order
            return {"order": self._order(result), "duplicate": False, "mode": provider}

    def _mark_paid(self, connection, order, event_id: str, at: int, *, actor_type: str, actor_id: str):
        updated = order_state.transition(connection, order, "paid", actor_type=actor_type,
                                         actor_id=actor_id, reason="支付成功", at_ms=at)
        connection.execute("UPDATE mt_orders SET paid_at_ms=? WHERE id=?", (at, order["id"]))
        plan = connection.execute(
            "SELECT * FROM mt_plans WHERE code=? AND version=?", (order["plan_code"], order["plan_version"]),
        ).fetchone()
        if plan is None or json.loads(order["plan_snapshot_json"])["token_quota"] != plan["token_quota"]:
            raise ApiError(409, "PLAN_VERSION_CONFLICT", "订单计划版本不可核验")
        connection.execute(
            """INSERT INTO mt_entitlements
            (id,org_id,plan_code,plan_version,source_order_id,status,starts_at_ms,ends_at_ms,revoked_at_ms,created_at_ms)
            VALUES(?,?,?,?,?,'active',?,NULL,NULL,?) ON CONFLICT(source_order_id) DO NOTHING""",
            (new_id(), order["org_id"], order["plan_code"], order["plan_version"], order["id"], at, at),
        )
        entitlement = connection.execute("SELECT * FROM mt_entitlements WHERE source_order_id=?", (order["id"],)).fetchone()
        if entitlement["plan_version"] != order["plan_version"] or entitlement["org_id"] != order["org_id"]:
            raise ApiError(409, "ENTITLEMENT_CONFLICT", "订单来源权益不一致")
        if order["payable_minor"] > 0:
            accounts.external_payment(
                connection, org_id=order["org_id"], amount_minor=order["payable_minor"],
                idempotency_key=f"order:{order['id']}:external", source_id=order["id"],
                actor_type=actor_type, actor_id=actor_id, memo="支付渠道实收", at_ms=at,
            )
        # 与试用共用同一条 grant 路径：quota_ledger.grant_plan。
        grant_start, _ = period_bounds(plan["quota_period"], at)
        quota_ledger.grant_plan(
            connection, org_id=order["org_id"], plan=plan, source_type="period",
            source_id=f"{order['id']}:{grant_start}", at_ms=at,
        )
        granted = _verify_quota_grant(connection, order, plan, at)
        feature_keys = features.grant_plan_features(
            connection, org_id=order["org_id"], plan=plan, source_type="order", source_id=order["id"],
            granted_by=actor_id, at_ms=at,
        )
        reward_grant = rewards.grant_plan_rewards(
            connection, org_id=order["org_id"], plan=plan, order_id=order["id"], at_ms=at,
        )
        coupons.commit(connection, order["id"], at)
        receipts.record(
            connection, order=order, entitlement_id=entitlement["id"], action="grant", plan=plan,
            feature_keys=feature_keys, status="delivered",
            detail={"event_id": event_id, "actor_type": actor_type, "actor_id": actor_id,
                    "plan_code": order["plan_code"], "plan_version": order["plan_version"],
                    "balance_applied_minor": order["balance_applied_minor"],
                    "payable_minor": order["payable_minor"], "quota_grants": granted,
                    "monthly_stars": reward_grant.get("stars", 0),
                    "reset_cards": len(reward_grant.get("cards") or [])}, at_ms=at,
        )
        referrals.reward_on_first_paid(connection, org_id=order["org_id"], actor_id=actor_id, at_ms=at)
        write_audit(connection, org_id=order["org_id"], actor_type=actor_type, actor_id=actor_id,
                    action="payment.paid", object_type="order", object_id=order["id"],
                    before={"status": order["status"]},
                    after={"status": "paid", "event_id": event_id, "mode": order["provider"],
                           "features": feature_keys}, at_ms=at)
        write_audit(connection, org_id=order["org_id"], actor_type=actor_type, actor_id=actor_id,
                    action="entitlement.grant", object_type="entitlement", object_id=entitlement["id"],
                    after={"source_order_id": order["id"], "plan_version": order["plan_version"]}, at_ms=at)
        return updated

    def refund_via_channel(self, order_id: str, *, actor_type: str, actor_id: str,
                           reason: str = "", now_ms: int | None = None) -> dict:
        """向真实渠道发起全额退款，成功后走本地退款收口（撤销权益、回收额度）。"""
        at = now_ms if now_ms is not None else globals()["now_ms"]()
        with self.db.connection() as connection:
            order = dict(self._order_row(connection, order_id))
        if order["status"] != "paid":
            raise ApiError(409, "ORDER_STATE_CONFLICT", "只有已支付订单可以退款")
        if order["provider"] != "wechat":
            raise ApiError(409, "PAYMENT_PROVIDER_MISMATCH", "该订单不是微信渠道，请走沙箱退款")
        self._wechat().refund(order, int(order["payable_minor"]), reason)
        with self.db.transaction() as connection:
            row = self._mark_refunded(
                connection, self._order_row(connection, order_id), f"wechat-refund-{order_id}", at,
                actor_type=actor_type, actor_id=actor_id, reason=reason or "渠道退款",
            )
            return self._order(row)

    def _mark_refunded(self, connection, order, event_id: str, at: int, *, actor_type: str, actor_id: str,
                       reason: str = ""):
        updated = order_state.transition(connection, order, "refunded", actor_type=actor_type,
                                         actor_id=actor_id, reason=reason or "退款", at_ms=at)
        connection.execute("UPDATE mt_orders SET refunded_at_ms=? WHERE id=?", (at, order["id"]))
        entitlement = connection.execute(
            "SELECT * FROM mt_entitlements WHERE source_order_id=? AND status='active'", (order["id"],),
        ).fetchone()
        if entitlement is None:
            raise ApiError(409, "ENTITLEMENT_CONFLICT", "退款订单缺少 active 权益")
        connection.execute("UPDATE mt_entitlements SET status='revoked',revoked_at_ms=? WHERE id=?", (at, entitlement["id"]))
        plan = connection.execute(
            "SELECT * FROM mt_plans WHERE code=? AND version=?", (order["plan_code"], order["plan_version"]),
        ).fetchone()
        QuotaService.recover_grant(connection, order, plan, at)
        features.revoke_source(connection, source_type="order", source_id=order["id"],
                               actor_id=actor_id, reason="refund", at_ms=at)
        refunded = 0
        if order["balance_applied_minor"] > 0:
            accounts.refund_to_balance(
                connection, org_id=order["org_id"], amount_minor=order["balance_applied_minor"],
                idempotency_key=f"order:{order['id']}:refund-balance", source_type="order_refund",
                source_id=order["id"], actor_type=actor_type, actor_id=actor_id,
                memo="退款退回余额", at_ms=at,
            )
            receipts.record_refund(
                connection, order=order, entitlement_id=entitlement["id"], channel="balance",
                amount_minor=order["balance_applied_minor"], plan=plan, at_ms=at,
                actor_type=actor_type, actor_id=actor_id, reason=reason or "全额退款",
            )
            refunded += order["balance_applied_minor"]
        if order["payable_minor"] > 0:
            accounts.external_refund(
                connection, org_id=order["org_id"], amount_minor=order["payable_minor"],
                idempotency_key=f"order:{order['id']}:refund-external", source_id=order["id"],
                actor_type=actor_type, actor_id=actor_id, memo=reason or "支付渠道退款", at_ms=at,
            )
            receipts.record_refund(
                connection, order=order, entitlement_id=entitlement["id"], channel="provider",
                amount_minor=order["payable_minor"], plan=plan, at_ms=at,
                actor_type=actor_type, actor_id=actor_id, reason=reason or "全额退款",
                provider_ref=f"{order['provider']}-refund-{event_id}",
            )
            refunded += order["payable_minor"]
        connection.execute("UPDATE mt_orders SET refunded_amount_minor=? WHERE id=?", (refunded, order["id"]))
        receipts.record(
            connection, order=order, entitlement_id=entitlement["id"], action="revoke", plan=plan,
            feature_keys=features.plan_feature_keys(connection, plan) if plan else [],
            status="revoked", detail={"event_id": event_id, "refunded_minor": refunded}, at_ms=at,
        )
        write_audit(connection, org_id=order["org_id"], actor_type=actor_type, actor_id=actor_id,
                    action="payment.refunded", object_type="order", object_id=order["id"],
                    before={"status": order["status"]},
                    after={"status": "refunded", "event_id": event_id, "refunded_minor": refunded}, at_ms=at)
        write_audit(connection, org_id=order["org_id"], actor_type=actor_type, actor_id=actor_id,
                    action="entitlement.revoke", object_type="entitlement", object_id=entitlement["id"],
                    after={"source_order_id": order["id"], "reason": "refund"}, at_ms=at)
        return updated
