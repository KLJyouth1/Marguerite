'''支付宝（开放平台）支付通道：电脑网站下单 + RSA2 异步通知验签。

与 wechat_pay.py 保持同一契约：
- env_config() 缺任一必需环境变量返回 None，由 PaymentService fail-closed；
- create_payment(order, description) 返回 {provider, code_url, provider_order_id}；
- verify_callback(headers, raw_body) 返回 {event_id, payload, payload_hash}；
- 外部 HTTP 调用经可注入 transport，单测不需要真实网络与商户凭证；
- 金额单位为分、币种 CNY，与 mt_orders.payable_minor 一一对应；
- 权益发放由 PaymentService 状态机负责，本模块只做渠道交互与验签。

下单采用官方 alipay.trade.page.pay（本地 RSA2 签名拼接收银台 URL），
退款走 alipay.trade.refund（经 transport 调网关并对响应验签），
异步通知用支付宝公钥做 RSA2 验签后按 trade_status 映射事件。
未配置商户凭证时 env_config 返回 None，PaymentService 不构造本通道，
可用通道不含 alipay，选择 alipay 会 503 fail-closed，不会伪造收款结果。
'''
from __future__ import annotations

import base64
import hashlib
import json
import os
import urllib.parse
from decimal import Decimal, InvalidOperation
from typing import Callable

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding

from app.errors import ApiError

API_BASE = 'https://openapi.alipay.com/gateway.do'
_HTTP_DEADLINE = 10.0

# (method, url, headers, body) -> (status, headers, body)
Transport = Callable[[str, str, dict[str, str], bytes], tuple[int, dict[str, str], bytes]]

_ENV_KEYS = {
    'appid': 'ALIPAY_APPID',
    'app_private_key_path': 'ALIPAY_APP_PRIVATE_KEY_PATH',
    'alipay_public_key_path': 'ALIPAY_PUBLIC_KEY_PATH',
    'notify_url': 'ALIPAY_NOTIFY_URL',
}


def env_config() -> dict[str, str] | None:
    config: dict[str, str] = {}
    for key, name in _ENV_KEYS.items():
        value = os.environ.get(name, '').strip()
        if not value:
            return None
        config[key] = value
    return config


def _load_private_key(path: str):
    with open(path, 'rb') as handle:
        return serialization.load_pem_private_key(handle.read(), password=None)


def _load_public_key(path: str):
    with open(path, 'rb') as handle:
        data = handle.read()
    try:
        return serialization.load_pem_public_key(data)
    except ValueError:
        from cryptography import x509
        return x509.load_pem_x509_certificate(data).public_key()


def _b64(data: bytes) -> str:
    return base64.b64encode(data).decode('ascii')


def _now_str() -> str:
    from datetime import datetime, timedelta, timezone
    tz = timezone(timedelta(hours=8))
    return datetime.now(tz).strftime('%Y-%m-%d %H:%M:%S')


def _minor_to_yuan(minor: int) -> str:
    return f'{Decimal(int(minor)) / Decimal(100):.2f}'


def _yuan_to_minor(value: str) -> int:
    try:
        return int((Decimal(str(value)) * 100).to_integral_value())
    except (InvalidOperation, ValueError):
        raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '回调金额格式无效')


def _request_sign_source(params: dict[str, str]) -> bytes:
    # 请求签名：剔除 sign 与空值，按 key 升序 k=v& 连接（保留 sign_type）
    items = sorted((k, v) for k, v in params.items() if k != 'sign' and v not in (None, ''))
    return '&'.join(f'{k}={v}' for k, v in items).encode('utf-8')


def _verify_sign_source(params: dict[str, str]) -> bytes:
    # 异步通知验签：剔除 sign 与 sign_type 与空值，按 key 升序 k=v& 连接
    items = sorted((k, v) for k, v in params.items()
                   if k not in ('sign', 'sign_type') and v not in (None, ''))
    return '&'.join(f'{k}={v}' for k, v in items).encode('utf-8')


def _parse_notify(raw_body: bytes) -> dict[str, str]:
    try:
        text = raw_body.decode('utf-8')
    except UnicodeDecodeError as exc:
        raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '回调内容无法解码') from exc
    if text.lstrip().startswith('{'):
        try:
            obj = json.loads(text)
        except ValueError as exc:
            raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '回调 JSON 无法解析') from exc
        return {str(k): str(v) for k, v in obj.items() if not isinstance(v, (dict, list))}
    try:
        parsed = urllib.parse.parse_qs(text, keep_blank_values=True)
    except ValueError as exc:
        raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '回调表单无法解析') from exc
    return {k: v[-1] for k, v in parsed.items()}


class AlipayProvider:
    name = 'alipay'

    def __init__(self, *, appid: str, app_private_key_path: str,
                 alipay_public_key_path: str, notify_url: str,
                 transport: Transport | None = None,
                 api_base: str = API_BASE) -> None:
        if not (appid and app_private_key_path and alipay_public_key_path and notify_url):
            raise ValueError('支付宝支付参数不完整')
        try:
            self.app_private_key = _load_private_key(app_private_key_path)
            self.alipay_public_key = _load_public_key(alipay_public_key_path)
        except (OSError, ValueError) as exc:
            raise ValueError(f'支付宝密钥加载失败: {exc}') from exc
        self.appid = appid
        self.notify_url = notify_url
        self.api_base = api_base
        self.transport = transport or _httpx_transport

    def _common_params(self, method: str) -> dict[str, str]:
        return {
            'app_id': self.appid,
            'method': method,
            'format': 'JSON',
            'charset': 'utf-8',
            'sign_type': 'RSA2',
            'timestamp': _now_str(),
            'version': '1.0',
            'notify_url': self.notify_url,
        }

    def _sign(self, params: dict[str, str]) -> str:
        signature = self.app_private_key.sign(
            _request_sign_source(params), padding.PKCS1v15(), hashes.SHA256())
        return _b64(signature)

    def _verify_response(self, raw: bytes, node: str) -> dict:
        try:
            text = raw.decode('utf-8')
            envelope = json.loads(text)
        except ValueError as exc:
            raise ApiError(502, 'PAYMENT_CHANNEL_ERROR', '支付宝响应无法解析') from exc
        if not isinstance(envelope, dict):
            raise ApiError(502, 'PAYMENT_CHANNEL_ERROR', '支付宝响应格式无效')
        sign = str(envelope.get('sign') or '')
        if not sign:
            raise ApiError(502, 'PAYMENT_CHANNEL_ERROR', '支付宝响应缺少签名')
        marker = chr(34) + node + chr(34)
        start = text.find(marker)
        brace = text.find('{', start) if start >= 0 else -1
        if brace < 0:
            raise ApiError(502, 'PAYMENT_CHANNEL_ERROR', '支付宝响应缺少业务节点')
        depth = 0
        end = -1
        for i in range(brace, len(text)):
            ch = text[i]
            if ch == '{':
                depth += 1
            elif ch == '}':
                depth -= 1
                if depth == 0:
                    end = i + 1
                    break
        if end < 0:
            raise ApiError(502, 'PAYMENT_CHANNEL_ERROR', '支付宝响应业务节点不完整')
        source = text[brace:end]
        try:
            self.alipay_public_key.verify(
                base64.b64decode(sign), source.encode('utf-8'),
                padding.PKCS1v15(), hashes.SHA256())
        except (InvalidSignature, ValueError) as exc:
            raise ApiError(401, 'PAYMENT_SIGNATURE_INVALID', '支付宝响应验签失败') from exc
        data = envelope.get(node, {})
        if not isinstance(data, dict):
            raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '支付宝响应格式无效')
        code = str(data.get('code') or '')
        if code and code != '10000':
            detail = str(data.get('sub_msg') or data.get('msg') or '')
            raise ApiError(502, 'PAYMENT_CHANNEL_ERROR', f'支付宝返回 {code} {detail}')
        return data

    def create_payment(self, order: dict, description: str) -> dict:
        subject = (description or 'Marguerite 订阅')[:256]
        params = self._common_params('alipay.trade.page.pay')
        params['biz_content'] = json.dumps({
            'out_trade_no': str(order['id']),
            'total_amount': _minor_to_yuan(int(order['payable_minor'])),
            'subject': subject,
            'product_code': 'FAST_INSTANT_TRADE_PAY',
        }, ensure_ascii=False, separators=(',', ':'))
        params['sign'] = self._sign(params)
        code_url = self.api_base + '?' + urllib.parse.urlencode(params)
        return {'provider': self.name, 'code_url': code_url, 'provider_order_id': ''}

    def refund(self, order: dict, amount_minor: int, reason: str = '') -> dict:
        params = self._common_params('alipay.trade.refund')
        params['biz_content'] = json.dumps({
            'out_trade_no': str(order['id']),
            'trade_no': str(order.get('provider_order_id') or ''),
            'refund_amount': _minor_to_yuan(int(amount_minor)),
            'refund_reason': (reason or '')[:256],
        }, ensure_ascii=False, separators=(',', ':'))
        params['sign'] = self._sign(params)
        body = urllib.parse.urlencode(params).encode('utf-8')
        status, _headers, raw = self.transport(
            'POST', self.api_base,
            {'Content-Type': 'application/x-www-form-urlencoded;charset=utf-8',
             'User-Agent': 'Marguerite/1.0'},
            body,
        )
        if status >= 400:
            raise ApiError(502, 'PAYMENT_CHANNEL_ERROR', f'支付宝网关 HTTP {status}')
        data = self._verify_response(raw, 'alipay_trade_refund_response')
        return {'refund_id': str(data.get('trade_no') or ''),
                'status': str(data.get('fund_change') or '')}

    def verify_callback(self, headers: dict[str, str], raw_body: bytes) -> dict:
        _ = headers  # 支付宝签名在表单体内，不依赖自定义头
        params = _parse_notify(raw_body)
        sign = params.get('sign') or ''
        sign_type = params.get('sign_type') or 'RSA2'
        event_id = params.get('notify_id') or ''
        if not sign or sign_type != 'RSA2':
            raise ApiError(401, 'PAYMENT_SIGNATURE_INVALID', '回调缺少 RSA2 签名')
        if not event_id:
            raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '回调缺少 notify_id')
        try:
            self.alipay_public_key.verify(
                base64.b64decode(sign), _verify_sign_source(params),
                padding.PKCS1v15(), hashes.SHA256())
        except (InvalidSignature, ValueError) as exc:
            raise ApiError(401, 'PAYMENT_SIGNATURE_INVALID', '回调验签失败') from exc
        order_id = str(params.get('out_trade_no') or '')
        if not order_id:
            raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '回调缺少 out_trade_no')
        status = str(params.get('trade_status') or '')
        if status in ('TRADE_SUCCESS', 'TRADE_FINISHED'):
            event_type = 'paid'
        elif status in ('TRADE_CLOSED',):
            event_type = 'failed'
        elif status in ('WAIT_BUYER_PAY',):
            event_type = 'pending'
        else:
            raise ApiError(422, 'PAYMENT_PAYLOAD_INVALID', '回调事件类型无效')
        payload = {
            'order_id': order_id,
            'provider_order_id': str(params.get('trade_no') or ''),
            'amount_minor': _yuan_to_minor(params.get('total_amount') or '0'),
            'currency': 'CNY',
            'event_type': event_type,
            'trade_state': status,
        }
        return {'event_id': event_id, 'payload': payload,
                'payload_hash': hashlib.sha256(raw_body).hexdigest()}


def _httpx_transport(method: str, url: str, headers: dict[str, str], body: bytes):
    import httpx
    with httpx.Client(timeout=_HTTP_DEADLINE) as client:
        response = client.request(method, url, headers=headers, content=body)
        return response.status_code, dict(response.headers), response.content
