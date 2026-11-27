"""微信支付 API v3 —— Native（扫码）渠道。

设计边界：
* 只做「下单 → 回调验签/解密 → 退款」三件事，权益发放仍由 PaymentService 状态机负责；
* 金额单位是分，币种固定 CNY，和 mt_orders 的 payable_minor 一一对应；
* 所有外部调用可注入 transport，单元测试不需要真实网络与商户号；
* 回调内容用 APIv3 密钥做 AEAD 解密（AEAD tag 本身就是完整性证明）；
  若配置了平台证书，再叠加一层 RSA 验签，缺证书时降级为解密校验并记录告警。

环境变量（缺任一即视为未配置，调用方 fail-closed）：
  WECHAT_MCHID / WECHAT_APPID / WECHAT_APIV3_KEY / WECHAT_CERT_PATH /
  WECHAT_CERT_SERIAL / WECHAT_NOTIFY_URL
可选：WECHAT_PLATFORM_CERT_PATH（回调验签公钥证书）
"""
from __future__ import annotations

import base64
import json
import logging
import os
import secrets
import time
from typing import Callable

from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

from app.errors import ApiError

log = logging.getLogger(__name__)

API_BASE = "https://api.mch.weixin.qq.com"
_HTTP_DEADLINE = 10.0
NATIVE_PATH = "/v3/pay/transactions/native"
REFUND_PATH = "/v3/refund/domestic/refunds"

Transport = Callable[[str, str, dict[str, str], bytes], tuple[int, dict[str, str], bytes]]


def _b64(data: bytes) -> str:
    return base64.b64encode(data).decode("ascii")


def _load_private_key(path: str):
    with open(path, "rb") as handle:
        return serialization.load_pem_private_key(handle.read(), password=None)


def _load_public_key(path: str):
    """平台证书既可能是 PEM 证书，也可能是 PEM 公钥。"""
    with open(path, "rb") as handle:
        raw = handle.read()
    try:
        return serialization.load_pem_public_key(raw)
    except ValueError:
        from cryptography import x509

        return x509.load_pem_x509_certificate(raw).public_key()


def _httpx_transport(method: str, url: str, headers: dict[str, str], body: bytes):
    import httpx

    response = httpx.request(method, url, headers=headers, content=body, timeout=_HTTP_DEADLINE)
    return response.status_code, dict(response.headers), response.content


def env_config() -> dict[str, str] | None:
    keys = {
        "mchid": "WECHAT_MCHID",
        "appid": "WECHAT_APPID",
        "api_v3_key": "WECHAT_APIV3_KEY",
        "merchant_key_path": "WECHAT_CERT_PATH",
        "serial_no": "WECHAT_CERT_SERIAL",
        "notify_url": "WECHAT_NOTIFY_URL",
    }
    values = {field: os.environ.get(env, "").strip() for field, env in keys.items()}
    if not all(values.values()):
        return None
    values["platform_cert_path"] = os.environ.get("WECHAT_PLATFORM_CERT_PATH", "").strip()
    return values


class WechatNativeProvider:
    name = "wechat"

    def __init__(
        self,
        *,
        mchid: str,
        appid: str,
        api_v3_key: str,
        merchant_key_path: str,
        serial_no: str,
        notify_url: str,
        platform_cert_path: str = "",
        transport: Transport | None = None,
        api_base: str = API_BASE,
    ) -> None:
        if not all([mchid, appid, api_v3_key, merchant_key_path, serial_no, notify_url]):
            raise ValueError("微信支付参数不完整")
        if len(api_v3_key.encode("utf-8")) != 32:
            raise ValueError("WECHAT_APIV3_KEY 必须是 32 字节")
        self.mchid = mchid
        self.appid = appid
        self.api_v3_key = api_v3_key.encode("utf-8")
        self.serial_no = serial_no
        self.notify_url = notify_url
        self.private_key = _load_private_key(merchant_key_path)
        self.platform_key = _load_public_key(platform_cert_path) if platform_cert_path else None
        self.api_base = api_base.rstrip("/")
        self.transport: Transport = transport or _httpx_transport

    # -- 签名与请求 ---------------------------------------------------------
    def _authorization(self, method: str, path: str, body: bytes) -> str:
        timestamp = str(int(time.time()))
        nonce = secrets.token_hex(16)
        message = f"{method}\n{path}\n{timestamp}\n{nonce}\n{body.decode('utf-8')}\n".encode("utf-8")
        signature = self.private_key.sign(message, padding.PKCS1v15(), hashes.SHA256())
        return (
            'WECHATPAY2-SHA256-RSA2048 '
            f'mchid="{self.mchid}",nonce_str="{nonce}",signature="{_b64(signature)}",'
            f'timestamp="{timestamp}",serial_no="{self.serial_no}"'
        )

    def _request(self, method: str, path: str, payload: dict | None) -> dict:
        body = b"" if payload is None else json.dumps(payload, ensure_ascii=False).encode("utf-8")
        headers = {
            "Authorization": self._authorization(method, path, body),
            "Accept": "application/json",
            "Content-Type": "application/json",
            "User-Agent": "Marguerite/1.0",
        }
        status, _, raw = self.transport(method, f"{self.api_base}{path}", headers, body)
        try:
            data = json.loads(raw or b"{}")
        except json.JSONDecodeError:
            data = {}
        if status >= 400:
            code = str(data.get("code") or "WECHAT_API_ERROR")
            message = str(data.get("message") or raw[:200])
            raise ApiError(502, "PAYMENT_CHANNEL_ERROR", f"微信支付返回 {status}：{code} {message}")
        return data

    # -- 下单 ---------------------------------------------------------------
    def create_payment(self, order: dict, description: str) -> dict:
        payload = {
            "appid": self.appid,
            "mchid": self.mchid,
            "description": (description or "Marguerite 订阅")[:127],
            "out_trade_no": order["id"],
            "notify_url": self.notify_url,
            "amount": {"total": int(order["payable_minor"]), "currency": order["currency"] or "CNY"},
            "attach": order["org_id"],
        }
        data = self._request("POST", NATIVE_PATH, payload)
        code_url = str(data.get("code_url") or "")
        if not code_url:
            raise ApiError(502, "PAYMENT_CHANNEL_ERROR", "微信支付未返回 code_url")
        # provider_order_id 在支付成功回调里才拿得到 transaction_id，此处留空。
        return {"provider": self.name, "code_url": code_url, "provider_order_id": ""}

    def refund(self, order: dict, amount_minor: int, reason: str = "") -> dict:
        payload = {
            "out_trade_no": order["id"],
            "amount": {
                "refund": int(amount_minor),
                "total": int(order["payable_minor"]),
                "currency": order["currency"] or "CNY",
            },
        }
        if reason:
            payload["reason"] = reason[:80]
        data = self._request("POST", REFUND_PATH, payload)
        return {"refund_id": str(data.get("refund_id") or ""), "status": str(data.get("status") or "")}

    # -- 回调 ---------------------------------------------------------------
    def _verify_signature(self, headers: dict[str, str], raw_body: bytes) -> None:
        if self.platform_key is None:
            log.warning("wechat callback: WECHAT_PLATFORM_CERT_PATH 未配置，跳过 RSA 验签，仅做 AEAD 解密校验")
            return
        normalized = {key.lower(): value for key, value in headers.items()}
        timestamp = normalized.get("wechatpay-timestamp", "")
        nonce = normalized.get("wechatpay-nonce", "")
        signature = normalized.get("wechatpay-signature", "")
        if not timestamp.isdigit() or abs(int(time.time()) - int(timestamp)) > 5 * 60:
            raise ApiError(401, "PAYMENT_SIGNATURE_INVALID", "微信回调时间戳无效")
        if not nonce or not signature:
            raise ApiError(401, "PAYMENT_SIGNATURE_INVALID", "微信回调缺少签名头")
        message = f"{timestamp}\n{nonce}\n".encode("utf-8") + raw_body + b"\n"
        try:
            self.platform_key.verify(
                base64.b64decode(signature), message, padding.PKCS1v15(), hashes.SHA256()
            )
        except Exception as exc:  # noqa: BLE001 - 任何验签失败都必须拒绝
            raise ApiError(401, "PAYMENT_SIGNATURE_INVALID", "微信回调验签失败") from exc

    def _decrypt_resource(self, resource: dict) -> dict:
        algorithm = str(resource.get("algorithm") or "")
        if algorithm != "AEAD_AES_256_GCM":
            raise ApiError(422, "PAYMENT_PAYLOAD_INVALID", f"不支持的微信回调算法 {algorithm}")
        try:
            plaintext = AESGCM(self.api_v3_key).decrypt(
                str(resource.get("nonce") or "").encode("utf-8"),
                base64.b64decode(str(resource.get("ciphertext") or "")),
                str(resource.get("associated_data") or "").encode("utf-8") or None,
            )
        except Exception as exc:  # noqa: BLE001
            raise ApiError(401, "PAYMENT_SIGNATURE_INVALID", "微信回调解密失败") from exc
        try:
            return json.loads(plaintext)
        except json.JSONDecodeError as exc:
            raise ApiError(422, "PAYMENT_PAYLOAD_INVALID", "微信回调明文不是 JSON") from exc

    def verify_callback(self, headers: dict[str, str], raw_body: bytes) -> dict:
        self._verify_signature(headers, raw_body)
        try:
            envelope = json.loads(raw_body or b"{}")
        except json.JSONDecodeError as exc:
            raise ApiError(422, "PAYMENT_PAYLOAD_INVALID", "微信回调不是有效 JSON") from exc
        event_id = str(envelope.get("id") or "")
        event_kind = str(envelope.get("event_type") or "")
        resource = envelope.get("resource") or {}
        if not event_id or not isinstance(resource, dict):
            raise ApiError(422, "PAYMENT_PAYLOAD_INVALID", "微信回调缺少事件 ID 或 resource")
        body = self._decrypt_resource(resource)

        amount = body.get("amount") or {}
        out_trade_no = str(body.get("out_trade_no") or "")
        if event_kind.startswith("REFUND"):
            event_type = "refunded" if event_kind == "REFUND.SUCCESS" else "refund_failed"
        else:
            trade_state = str(body.get("trade_state") or "")
            if event_kind == "TRANSACTION.SUCCESS" or trade_state == "SUCCESS":
                event_type = "paid"
            elif trade_state in {"CLOSED", "PAYERROR", "REVOKED"}:
                event_type = "failed"
            else:
                event_type = "pending"
        payload = {
            "order_id": out_trade_no,
            "provider_order_id": str(body.get("transaction_id") or body.get("out_refund_no") or ""),
            "amount_minor": int(amount.get("total") or amount.get("refund") or 0),
            "currency": str(amount.get("currency") or "CNY"),
            "event_type": event_type,
            "trade_state": str(body.get("trade_state") or ""),
        }
        return {
            "event_id": event_id,
            "payload": payload,
            "payload_hash": __import__("hashlib").sha256(raw_body).hexdigest(),
        }
