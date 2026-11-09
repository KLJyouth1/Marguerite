from __future__ import annotations

import hashlib
import hmac
import json

from app.errors import ApiError

from .audit import write_audit
from .quota import QuotaService
from .resources import require_membership
from .util import json_text, new_id, now_ms


class SandboxProvider:
    name = "sandbox"

    def __init__(self, secret: str) -> None:
        if not secret:
            raise ValueError("沙箱签名密钥不能为空")
        self.secret = secret.encode("utf-8")

    def create_order(self, order_id: str) -> str:
        return f"sandbox_{order_id}"

    def callback(self, order: dict, event_id: str, event_type: str) -> tuple[dict[str, str], bytes]:
        body = json_text({
            "order_id": order["id"], "provider_order_id": order["provider_order_id"],
            "amount_minor": order["amount_minor"], "currency": order["currency"], "event_type": event_type,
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
    def __init__(self, db, *, sandbox_secret: str) -> None:
        self.db = db
        self.sandbox = SandboxProvider(sandbox_secret)

    @staticmethod
    def _order(row) -> dict:
        return dict(row)

    def create_order(self, *, user_id: str, org_id: str, plan_code: str, provider: str,
                     idempotency_key: str, base_url: str, now_ms: int | None = None) -> dict:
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
            if provider != "sandbox":
                raise ApiError(501, "PAYMENT_PROVIDER_NOT_CONFIGURED", "真实支付 provider 未配置，未创建订单")
            plan = connection.execute("SELECT * FROM mt_plans WHERE code=? AND active=1", (plan_code,)).fetchone()
            if plan is None:
                raise ApiError(404, "PLAN_NOT_FOUND", "计划不存在或已停用")
            campaign = connection.execute(
                """SELECT * FROM mt_campaigns WHERE active=1 AND starts_at_ms<=? AND ends_at_ms>?
                ORDER BY priority DESC,id LIMIT 1""", (at, at),
            ).fetchone()
            percent_off = campaign["percent_off"] if campaign else 0
            amount = (plan["price_minor"] * (100 - percent_off) + 50) // 100
            order_id = new_id()
            provider_order_id = self.sandbox.create_order(order_id)
            snapshot = base_url.rstrip("/")
            notify_url = f"{snapshot}/api/v1/payments/{provider}/callback"
            connection.execute(
                """INSERT INTO mt_orders
                (id,org_id,user_id,idempotency_key,plan_code,plan_version,plan_snapshot_json,
                 campaign_snapshot_json,amount_minor,currency,provider,provider_order_id,status,
                 callback_base_url,notify_url,created_at_ms,updated_at_ms,paid_at_ms,refunded_at_ms)
                VALUES(?,?,?,?,?,?,?,?,?,?,?,?, 'created',?,?,?,?,NULL,NULL)""",
                (order_id, org_id, user_id, idempotency_key, plan_code, plan["version"], json_text(dict(plan)),
                 json_text(dict(campaign) if campaign else {}), amount, plan["currency"], provider,
                 provider_order_id, snapshot, notify_url, at, at),
            )
            cursor = connection.execute(
                "UPDATE mt_orders SET status='pending',updated_at_ms=? WHERE id=? AND status='created'",
                (at, order_id),
            )
            if cursor.rowcount != 1:
                raise ApiError(409, "ORDER_STATE_CONFLICT", "订单无法进入 pending")
            write_audit(
                connection, org_id=org_id, actor_type="user", actor_id=user_id, action="order.create",
                object_type="order", object_id=order_id,
                after={"provider": provider, "amount_minor": amount, "currency": plan["currency"], "mode": "sandbox"},
                at_ms=at,
            )
            return self._order(connection.execute("SELECT * FROM mt_orders WHERE id=?", (order_id,)).fetchone())

    def get_order(self, user_id: str, org_id: str, order_id: str) -> dict:
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id, ("owner", "admin"))
            row = connection.execute("SELECT * FROM mt_orders WHERE id=? AND org_id=?", (order_id, org_id)).fetchone()
            if row is None:
                raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
            return self._order(row)

    def process_callback(self, provider: str, headers: dict[str, str], raw_body: bytes, now_ms: int | None = None) -> dict:
        if provider != "sandbox":
            raise ApiError(501, "PAYMENT_PROVIDER_NOT_CONFIGURED", "真实支付 provider 未配置")
        verified = self.sandbox.verify_callback(headers, raw_body)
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
                return {"order": self._order(order), "duplicate": True, "mode": "sandbox"}
            order = connection.execute("SELECT * FROM mt_orders WHERE id=? AND provider=?", (payload.get("order_id"), provider)).fetchone()
            if order is None:
                raise ApiError(404, "ORDER_NOT_FOUND", "回调对应订单不存在")
            if (payload.get("provider_order_id") != order["provider_order_id"]
                    or payload.get("amount_minor") != order["amount_minor"]
                    or payload.get("currency") != order["currency"]):
                raise ApiError(409, "PAYMENT_AMOUNT_MISMATCH", "回调单号、金额或币种不匹配")
            event_type = payload["event_type"]
            connection.execute(
                """INSERT INTO mt_payment_events
                (provider,event_id,order_id,event_type,payload_hash,received_at_ms) VALUES(?,?,?,?,?,?)""",
                (provider, event_id, order["id"], event_type, verified["payload_hash"], at),
            )
            if event_type == "paid" and order["status"] == "paid":
                return {"order": self._order(order), "duplicate": True, "mode": "sandbox"}
            if event_type == "refunded" and order["status"] == "refunded":
                return {"order": self._order(order), "duplicate": True, "mode": "sandbox"}
            if event_type == "paid":
                result = self._mark_paid(connection, order, event_id, at)
            elif event_type == "refunded":
                result = self._mark_refunded(connection, order, event_id, at)
            elif event_type == "failed":
                cursor = connection.execute(
                    "UPDATE mt_orders SET status='failed',updated_at_ms=? WHERE id=? AND status IN ('created','pending')",
                    (at, order["id"]),
                )
                if cursor.rowcount != 1:
                    raise ApiError(409, "ORDER_STATE_CONFLICT", "当前订单状态不能 failed")
                write_audit(connection, org_id=order["org_id"], actor_type="system", actor_id=provider,
                            action="payment.failed", object_type="order", object_id=order["id"],
                            before={"status": order["status"]}, after={"status": "failed", "event_id": event_id}, at_ms=at)
                result = connection.execute("SELECT * FROM mt_orders WHERE id=?", (order["id"],)).fetchone()
            else:
                result = order
            return {"order": self._order(result), "duplicate": False, "mode": "sandbox"}

    def _mark_paid(self, connection, order, event_id: str, at: int):
        cursor = connection.execute(
            "UPDATE mt_orders SET status='paid',paid_at_ms=?,updated_at_ms=? WHERE id=? AND status IN ('created','pending')",
            (at, at, order["id"]),
        )
        if cursor.rowcount != 1:
            raise ApiError(409, "ORDER_STATE_CONFLICT", "当前订单状态不能 paid")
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
        QuotaService.ensure_period(connection, order["org_id"], "token", at)
        QuotaService.ensure_period(connection, order["org_id"], "edg_cache", at)
        write_audit(connection, org_id=order["org_id"], actor_type="system", actor_id="sandbox",
                    action="payment.paid", object_type="order", object_id=order["id"],
                    before={"status": order["status"]}, after={"status": "paid", "event_id": event_id, "mode": "sandbox"}, at_ms=at)
        write_audit(connection, org_id=order["org_id"], actor_type="system", actor_id="sandbox",
                    action="entitlement.grant", object_type="entitlement", object_id=entitlement["id"],
                    after={"source_order_id": order["id"], "plan_version": order["plan_version"]}, at_ms=at)
        return connection.execute("SELECT * FROM mt_orders WHERE id=?", (order["id"],)).fetchone()

    def _mark_refunded(self, connection, order, event_id: str, at: int):
        cursor = connection.execute(
            "UPDATE mt_orders SET status='refunded',refunded_at_ms=?,updated_at_ms=? WHERE id=? AND status='paid'",
            (at, at, order["id"]),
        )
        if cursor.rowcount != 1:
            raise ApiError(409, "ORDER_STATE_CONFLICT", "只有 paid 订单可全额退款")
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
        write_audit(connection, org_id=order["org_id"], actor_type="system", actor_id="sandbox",
                    action="payment.refunded", object_type="order", object_id=order["id"],
                    before={"status": "paid"}, after={"status": "refunded", "event_id": event_id, "mode": "sandbox"}, at_ms=at)
        write_audit(connection, org_id=order["org_id"], actor_type="system", actor_id="sandbox",
                    action="entitlement.revoke", object_type="entitlement", object_id=entitlement["id"],
                    after={"source_order_id": order["id"], "reason": "refund"}, at_ms=at)
        return connection.execute("SELECT * FROM mt_orders WHERE id=?", (order["id"],)).fetchone()
