"""模型请求转发（L0/L1 + 默认关闭的 L2/L3）：同源 FastAPI 代发上游聊天接口。

裁决依据：``docs/design/model-forwarding-design-2026-11-30.md``（2026-11-30 修订版，
含 §7 裁决摘要与各处 [2026-11-30 修订]）。注意：本文件此前引用的
``model-forwarding/DECISION.md`` 从未推送到 ``muse-bridge``（2026-11-30 核实
不存在），全部引用已改指设计稿原文；裁决内容以设计稿为准，不得另造
一份“裁决原文”。本模块只实现低风险转发部分：

- L0 不做任何指纹混淆：不改 TLS、不轮换出口 IP、不碰设备指纹。
- L1 只做最小请求头规范化：上游只收到固定 4 个头
  （``Authorization`` / ``Content-Type`` / ``Accept`` / ``User-Agent:
  Marguerite-Relay/1.0``），客户端原始头一律不转发，也不伪装成浏览器
  或其他客户端。
- L2/L3（2026-11-29 Noah 明确下令实现，推翻 2026-11-30“不做”裁决；
  详见设计稿 §3 [2026-11-30 修订] 与 §7 裁决 2）：默认关闭，须显式开启，
  非法配置值回退到 L1（关闭混淆），不以 503 拒绝请求——见
  ``effective_obfuscation``。L2 = 传输层混淆：TLS 档案轮换（TLS 版本与
  密码套件档位，改 ClientHello；不是完整 JA3/JA4 随机化——标准库 ssl
  做不到扩展重排与 GREASE，见设计稿 §3 适用边界）、HTTP/1.1 与
  HTTP/2 切换（需装 ``h2``，否则回退）、出口代理轮换、固定头集的顺序
  轮换、发送时序抖动。L3 = L2 + 转发前 scrub 请求体顶层的设备标识字段
  （默认 ``device_id`` 等 5 个），设备身份不离境。设计稿原文的 L3 是
  “在客户端改浏览器/设备指纹”——那需要桌面客户端代码，且与
  ``activate.html`` 许可绑定设备指纹直接冲突，因此**本模块不实现原文
  L3**，只实现服务端可做的等价收敛：不把设备标识发给上游（见
  设计稿 §3 适用边界）。L2/L3 开启后仍受同一预算门禁与白名单
  约束；法务复核待做，未部署实测。

积分计费接线（P3，2026-11-30；口径见
``docs/design/relay-credits-pricing-2026-11-30.md`` 与
``server/app/relay_credits.py``）：
- 底层账本仍是 token：``record_usage_hook`` 调 ``QuotaService.consume``
  扣实际 token 数（``usage_id = relay:<request-id>``，每请求唯一，幂等）；
  积分只活在兑换层（换算表在 ``relay_credits``，锚 1 积分 = 0.0024 美元）。
- 扣费时点：白名单校验后、发请求前做余额预检（读账面，不写账），
  响应后按上游 usage 实际结算；失败请求（无 usage）0 扣。
- 余额不足：预检宽限 −50 积分放行本次任务，结算超支部分记递延，
  下次请求才拦截；熔断（上游连续失败）后降级走 BYOK，不停服务，
  已在跑的任务不受影响。
- 未定价的模型即使在白名单里也拒绝（``RELAY_MODEL_NOT_PRICED``）；
  绝不为省成本中途偷换模型，绝不截断输出。

与仓库现有风格的对应关系（头 e6b8157d 实测）：
- 路由挂载方式与 ``server/app/account_api.py`` 一致：本模块只暴露一个
  ``APIRouter``，由 ``create_app()`` 在 ``multitenant_enabled`` 分支内以
  ``prefix="/api/v1"`` 挂载（接线见 ``server/app/main.py.patch``）。
- 鉴权与 ``account_api`` 同源：GET 用 ``current_identity``，POST 写操作
  用 ``writable_identity``（cookie 会话须带有效 ``X-CSRF-Token``），
  均取自 ``app.multitenant.api``（``server/app/multitenant/api.py:209/219``）。
  未登录一律 401 ``UNAUTHORIZED``，不返回 200 + 空数据。
- 错误信封与 ``main.py`` 的 ``ApiError`` 处理器形状一致：
  ``{"ok": false, "code": ..., "error": ...}``。本模块不 import 仓库内
  部模块（只依赖 fastapi / httpx / 标准库），因此直接返回该信封而不
  经过 ``ApiError``；挂载进 ``create_app()`` 后行为与现有接口一致。
  鉴权依赖是唯一在函数体内惰性 import 的仓库符号，以便本模块可独立测试。

配置（全部来自环境变量，经 ``config.load_env_file`` 的 ``.env`` 亦可；
绝不硬编码上游地址与密钥，密钥绝不进日志、不进响应、不进 URL）：

- ``MARGUERITE_RELAY_ENABLED``：``"true"`` 才开启，默认关闭。
- ``MARGUERITE_RELAY_UPSTREAM_BASE_URL``：上游根地址，如
  ``https://api.example.invalid/v1``；默认要求 https（本地联调可用
  ``MARGUERITE_RELAY_ALLOW_HTTP_UPSTREAM=true`` 放行 http）。
- ``MARGUERITE_RELAY_API_KEY``：服务端持有的上游密钥。
- ``MARGUERITE_RELAY_ALLOWED_MODELS``：逗号分隔的试点模型白名单，
  默认空（空 = 一个模型也不放行）。
- ``MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT``：试点月度 token 预算上限，
  默认 0 = 预算未批，转发一律拒绝；批预算后填正整数才放行。累计
  消耗的强制执行由计量账本接线负责（``record_usage_hook`` 调
  ``QuotaService.consume``，超支按账面 ``overage_policy`` 三档处理）；
  本值仍是“预算已批”门禁，实时余额以账面为准。
- ``MARGUERITE_RELAY_TIMEOUT_SECONDS``：上游超时，默认 30。
- ``MARGUERITE_RELAY_MAX_BODY_BYTES``：请求体上限，默认 1_000_000。
- 熔断（P3）：``MARGUERITE_RELAY_BREAKER_FAILURES``（上游连续失败
  多少次后打开熔断，默认 5）、``MARGUERITE_RELAY_BREAKER_COOLDOWN_SECONDS``
  （熔断冷却秒数，默认 60）。熔断打开时新请求直接走 BYOK 回退并提示，
  不阻塞用户的自带 key 路径；熔断状态是进程内记忆，重启后复位。
- 重定价公告（P3）：``MARGUERITE_RELAY_REPRICING_NOTICE``（JSON：
  ``{"announced_at": "YYYY-MM-DD", "effective_from": "YYYY-MM-DD",
  "summary": "..."}``）。换算率调整须提前 7 天公告，不足 7 天的公告
  无效、不生效；公告只在状态接口公示，不改任何扣费逻辑。
- L2/L3（默认全关；须 ``MARGUERITE_RELAY_OBFUSCATION_ENABLED=true`` 才生效，
  且只在 relay 本身开启时才可能生效）：
  ``MARGUERITE_RELAY_OBFUSCATION_LEVEL``（``L2``/``L3``，默认 ``L2``）；
  ``MARGUERITE_RELAY_TLS_PROFILES``（逗号分隔，取 ``standard``/``modern``/
  ``compat``，默认 ``standard``）；``MARGUERITE_RELAY_TLS_ROTATION``
  （``fixed``/``round-robin``/``random``，默认 ``fixed``）；
  ``MARGUERITE_RELAY_HTTP2``（``true`` 要求装有 ``h2`` 包，否则回退到 L1）；
  ``MARGUERITE_RELAY_EGRESS_PROXIES``（逗号分隔的代理 URL，空 = 直连；
  代理 URL 只存配置，绝不进日志、不进响应）；``MARGUERITE_RELAY_JITTER_MAX_MS``
  （发送前抖动上限毫秒，默认 0 = 不抖动，上限 5000）；
  ``MARGUERITE_RELAY_HEADER_ORDER_ROTATION``（``true`` 则轮换 4 个固定头的顺序）；
  ``MARGUERITE_RELAY_OBFUSCATION_SEED``（可选整数种子，测试定序用）；
  L3 专用 ``MARGUERITE_RELAY_SCRUB_DEVICE_FIELDS``（逗号分隔，默认
  ``device_id,device_fingerprint,fingerprint,hardware_id,mac_address``）。

数据处理（设计稿 §4 的落地）：
- 不存储提示词与模型输出全文；不记全文日志。审计日志只记元数据
  （时间、模型、状态码、耗时、上游返回的 usage token 数、调用方 user id）。
- 上游不可达 / 超时 → 502 ``RELAY_UPSTREAM_UNAVAILABLE``；上游报错
  （4xx/5xx）→ 原样透传状态码与错误体，不编造、不改写。
- 本批只做非流式 ``/chat/completions``；``"stream": true`` → 400
  ``RELAY_STREAM_UNSUPPORTED``。流式、重试均不在本批范围；熔断已由 P3 接线
  实现（上游连续失败 → 暂停 relay，新请求走 BYOK 回退）。
"""

from __future__ import annotations

import hashlib
import hmac
import importlib.util
import itertools
import json
import logging
import os
import random
import ssl
import sys
import time
import types
import uuid
from dataclasses import dataclass, field, replace
from pathlib import Path

import httpx
from fastapi import APIRouter, Depends, Request
from fastapi.responses import JSONResponse, Response

logger = logging.getLogger("marguerite.relay")

router = APIRouter()

# HARDCODED-CONSTANTS
RELAY_USER_AGENT = "Marguerite-Relay/1.0"
UPSTREAM_CHAT_COMPLETIONS_PATH = "/chat/completions"
DEFAULT_TIMEOUT_SECONDS = 30.0
DEFAULT_MAX_BODY_BYTES = 1_000_000
# 审计日志留存期限（天）：只记元数据，留存 90 天后清理（清理作业待运维接线）。
AUDIT_RETENTION_DAYS = 90
# L2/L3 抖动上限（毫秒）：超过即配置错误，不静默截断。
MAX_JITTER_MS = 5000

# L2 TLS 档案注册表：名字 → (TLS 最低版本, TLS 最高版本, 密码套件串)。
# 每个档案产生不同的 ClientHello（密码套件列表与 TLS 版本不同 → JA3
# 哈希不同）。注意适用边界：标准库 ssl 只能控制版本与密码套件，不能
# 重排 TLS 扩展、不能加 GREASE，因此这不是完整 JA3/JA4 随机化——
# 设计稿 §3 适用边界写清了这一点，不得对外宣称“已实现 JA3 随机化”。
TLS_PROFILES: dict[str, tuple[ssl.TLSVersion, ssl.TLSVersion, str | None]] = {
    # 默认：与现网大多数客户端一致的 TLS 1.2+、系统默认套件。
    "standard": (ssl.TLSVersion.TLSv1_2, ssl.TLSVersion.TLSv1_3, None),
    # 现代：只谈 TLS 1.3。注意：TLS 1.3 套件不能用 set_ciphers() 选
    # （本机 Python 3.12.3/OpenSSL 实测报 "No cipher can be selected."，
    # 且该构建无 set_ciphersuites），因此 modern 只收窄版本、套件留默认。
    # 它与 standard 的 ClientHello 仍不同（只报 TLS 1.3）。
    "modern": (
        ssl.TLSVersion.TLSv1_3,
        ssl.TLSVersion.TLSv1_3,
        None,
    ),
    # 兼容：TLS 1.2 起，显式宽套件列表（老旧中间件/代理场景）。
    "compat": (
        ssl.TLSVersion.TLSv1_2,
        ssl.TLSVersion.TLSv1_3,
        "ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:"
        "ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384:"
        "ECDHE-ECDSA-CHACHA20-POLY1305:ECDHE-RSA-CHACHA20-POLY1305",
    ),
}
# L1 固定头集的基准顺序（混淆关闭时永远是这个顺序）。
L1_HEADER_ORDER: tuple[str, ...] = ("Authorization", "Content-Type", "Accept", "User-Agent")


@dataclass
class RelaySettings:
    """转发配置：每次请求现读环境变量，不缓存、不落盘。"""

    enabled: bool = False
    upstream_base_url: str = ""
    api_key: str = ""
    allowed_models: list[str] = field(default_factory=list)
    monthly_token_limit: int = 0
    timeout_seconds: float = DEFAULT_TIMEOUT_SECONDS
    max_body_bytes: int = DEFAULT_MAX_BODY_BYTES
    allow_http_upstream: bool = False
    # ── 熔断（P3 计费接线）──
    breaker_failure_threshold: int = 5
    breaker_cooldown_seconds: int = 60
    # ── L2/L3 指纹混淆（默认全关）──
    obfuscation_enabled: bool = False
    obfuscation_level: str = "L2"
    tls_profiles: list[str] = field(default_factory=lambda: ["standard"])
    tls_rotation: str = "fixed"
    http2: bool = False
    egress_proxies: list[str] = field(default_factory=list)
    jitter_max_ms: int = 0
    header_order_rotation: bool = False
    obfuscation_seed: int | None = None
    scrub_device_fields: list[str] = field(
        default_factory=lambda: [
            "device_id",
            "device_fingerprint",
            "fingerprint",
            "hardware_id",
            "mac_address",
        ]
    )

    @classmethod
    def from_env(cls, environ: dict | None = None) -> "RelaySettings":
        env = os.environ if environ is None else environ

        def _truthy(name: str) -> bool:
            return str(env.get(name, "")).strip().lower() == "true"

        def _int(name: str, default: int) -> int:
            try:
                return int(str(env.get(name, "")).strip() or default)
            except ValueError:
                return default

        def _float(name: str, default: float) -> float:
            try:
                return float(str(env.get(name, "")).strip() or default)
            except ValueError:
                return default

        models = [
            item.strip()
            for item in str(env.get("MARGUERITE_RELAY_ALLOWED_MODELS", "")).split(",")
            if item.strip()
        ]
        tls_profiles = [
            item.strip()
            for item in str(env.get("MARGUERITE_RELAY_TLS_PROFILES", "standard")).split(",")
            if item.strip()
        ] or ["standard"]
        egress_proxies = [
            item.strip()
            for item in str(env.get("MARGUERITE_RELAY_EGRESS_PROXIES", "")).split(",")
            if item.strip()
        ]
        scrub_fields = [
            item.strip()
            for item in str(
                env.get(
                    "MARGUERITE_RELAY_SCRUB_DEVICE_FIELDS",
                    "device_id,device_fingerprint,fingerprint,hardware_id,mac_address",
                )
            ).split(",")
            if item.strip()
        ]
        seed_raw = str(env.get("MARGUERITE_RELAY_OBFUSCATION_SEED", "")).strip()
        try:
            seed = int(seed_raw) if seed_raw else None
        except ValueError:
            seed = None
        return cls(
            enabled=_truthy("MARGUERITE_RELAY_ENABLED"),
            upstream_base_url=str(env.get("MARGUERITE_RELAY_UPSTREAM_BASE_URL", "")).strip().rstrip("/"),
            api_key=str(env.get("MARGUERITE_RELAY_API_KEY", "")),
            allowed_models=models,
            monthly_token_limit=_int("MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT", 0),
            timeout_seconds=_float("MARGUERITE_RELAY_TIMEOUT_SECONDS", DEFAULT_TIMEOUT_SECONDS),
            max_body_bytes=_int("MARGUERITE_RELAY_MAX_BODY_BYTES", DEFAULT_MAX_BODY_BYTES),
            allow_http_upstream=_truthy("MARGUERITE_RELAY_ALLOW_HTTP_UPSTREAM"),
            breaker_failure_threshold=max(1, _int("MARGUERITE_RELAY_BREAKER_FAILURES", 5)),
            breaker_cooldown_seconds=max(0, _int("MARGUERITE_RELAY_BREAKER_COOLDOWN_SECONDS", 60)),
            obfuscation_enabled=_truthy("MARGUERITE_RELAY_OBFUSCATION_ENABLED"),
            obfuscation_level=str(env.get("MARGUERITE_RELAY_OBFUSCATION_LEVEL", "L2")).strip().upper() or "L2",
            tls_profiles=tls_profiles,
            tls_rotation=str(env.get("MARGUERITE_RELAY_TLS_ROTATION", "fixed")).strip().lower() or "fixed",
            http2=_truthy("MARGUERITE_RELAY_HTTP2"),
            egress_proxies=egress_proxies,
            jitter_max_ms=_int("MARGUERITE_RELAY_JITTER_MAX_MS", 0),
            header_order_rotation=_truthy("MARGUERITE_RELAY_HEADER_ORDER_ROTATION"),
            obfuscation_seed=seed,
            scrub_device_fields=scrub_fields,
        )

    def obfuscation_config_error(self) -> tuple[str, str] | None:
        """校验 L2/L3 配置；关闭时返回 None（不校验、不生效）。

        返回 None = 配置合法；返回 (错误码, 原因) = 调用方据此回退到 L1
        （见 ``effective_obfuscation``），不发混淆请求、不以 503 拒绝转发。
        原因不含任何密钥、代理 URL、内部路径。
        """
        if not self.obfuscation_enabled:
            return None
        if self.obfuscation_level not in ("L2", "L3"):
            return ("RELAY_OBFUSCATION_CONFIG_INVALID", "混淆级别只支持 L2 或 L3")
        unknown = [p for p in self.tls_profiles if p not in TLS_PROFILES]
        if unknown:
            return ("RELAY_OBFUSCATION_CONFIG_INVALID", f"未知的 TLS 档案：{', '.join(unknown)}")
        if self.tls_rotation not in ("fixed", "round-robin", "random"):
            return ("RELAY_OBFUSCATION_CONFIG_INVALID", "TLS 轮换策略只支持 fixed / round-robin / random")
        if self.jitter_max_ms < 0 or self.jitter_max_ms > MAX_JITTER_MS:
            return ("RELAY_OBFUSCATION_CONFIG_INVALID", f"抖动上限须在 0–{MAX_JITTER_MS} 毫秒之间")
        if self.http2 and importlib.util.find_spec("h2") is None:
            return ("RELAY_OBFUSCATION_UNAVAILABLE", "HTTP/2 混淆需要 h2 依赖，当前环境未安装")
        return None

    def effective_obfuscation(self) -> tuple[str, str | None]:
        """生效的混淆级别与配置错误（非法配置回退关闭，不抛错、不 503）。

        返回 ``(level, error)``：``level`` 为 ``"L1"``（混淆关闭，只做 L1
        最小头集）、``"L2"`` 或 ``"L3"``；``error`` 为 None 时配置合法，
        非 None 时说明请求值非法、本次请求已回退到 L1。回退是故意的：
        混淆是可选增强，配错了不该连累一次合法的转发请求；但回退必须
        如实披露——``GET /relay/status`` 返回 ``error`` 原文（不含任何
        密钥、代理 URL），审计日志也记生效级别，见 ``_audit_log``。
        关闭时（``obfuscation_enabled`` 为 False）不校验、不生效，
        返回 ``("L1", None)``。
        """
        if not self.obfuscation_enabled:
            return "L1", None
        error = self.obfuscation_config_error()
        if error is not None:
            # obfuscation_config_error 返回 (code, message)；对外只披露 message
            #（不含密钥、代理 URL、内部路径），code 只用于日志/排障，不进状态接口。
            return "L1", error[1]
        return self.obfuscation_level, None

    @property
    def upstream_configured(self) -> bool:
        return bool(self.upstream_base_url and self.api_key)

    @property
    def budget_approved(self) -> bool:
        return self.monthly_token_limit > 0

    def upstream_url(self) -> str:
        return self.upstream_base_url + UPSTREAM_CHAT_COMPLETIONS_PATH

    def upstream_scheme_ok(self) -> bool:
        if self.upstream_base_url.startswith("https://"):
            return True
        return self.allow_http_upstream and self.upstream_base_url.startswith("http://")


# 测试专用注入点：pytest 用 httpx.MockTransport 冒充上游，绝不发真实请求。
# 生产路径永远为 None（走真实网络）。不要在部署配置里设置它。
TEST_TRANSPORT: httpx.BaseTransport | None = None


# ── 积分计费接线（P3）─────────────────────────────────────────────
# 计费分两层：纯计算层在 ``relay_credits.py``（标准库 only，可独立加载）；
# 计量账本层在这里，以“计量器（metering）”协议与 QuotaService 对接。
# relay.py 本身不 import 仓库内部模块（独立测试可直接按文件路径加载），
# 因此 relay_credits 与计量器全部是惰性加载；加载失败 = 计量不可用，
# 转发照常进行，但结算如实记 metering-not-wired，绝不谎称已扣费。

_CREDITS_MODULE = None
# 测试专用注入点：pytest 注入假计量器（实现文末 _Metering 协议），
# 断言扣费/幂等/预检/宽限/熔断；生产路径永远为 None。
TEST_METERING = None
# 熔断器是进程内单例：连续失败计数跨请求累计，重启后复位。
_BREAKER = None


def _credits_module():
    """取 relay_credits 计算模块：仓库内优先 ``app.relay_credits``，
    独立加载时回落到与本文件同目录的 relay_credits.py。"""
    global _CREDITS_MODULE
    if _CREDITS_MODULE is not None:
        return _CREDITS_MODULE
    try:
        from app import relay_credits as module
    except Exception:
        spec = importlib.util.spec_from_file_location(
            "relay_credits", Path(__file__).resolve().parent / "relay_credits.py"
        )
        module = importlib.util.module_from_spec(spec)
        # dataclasses 在装饰 @dataclass 类时查 sys.modules[cls.__module__]
        # 解析字符串注解：必须先注册再执行，否则报 AttributeError。
        sys.modules["relay_credits"] = module
        spec.loader.exec_module(module)
    _CREDITS_MODULE = module
    return module


def _circuit_breaker(settings: RelaySettings):
    """取进程内熔断器（配置变了就按新阈值重建；测试用 reset 复位）。"""
    global _BREAKER
    if (
        _BREAKER is None
        or _BREAKER.failure_threshold != settings.breaker_failure_threshold
        or _BREAKER.cooldown_seconds != settings.breaker_cooldown_seconds
    ):
        _BREAKER = _credits_module().RelayCircuitBreaker(
            failure_threshold=settings.breaker_failure_threshold,
            cooldown_seconds=settings.breaker_cooldown_seconds,
        )
    return _BREAKER


def reset_circuit_breaker() -> None:
    """复位熔断器（测试用；运维重启进程等效）。"""
    global _BREAKER
    _BREAKER = None


def _repricing_notice() -> tuple[dict | None, str | None]:
    """读重定价公告（环境变量 JSON）：返回 (公告, 校验错误)。
    公告无效时不使接口崩溃，错误写进状态接口公示。"""
    raw = os.environ.get("MARGUERITE_RELAY_REPRICING_NOTICE", "").strip()
    if not raw:
        return None, None
    try:
        return _credits_module().validate_repricing_notice(raw), None
    except ValueError as exc:
        return None, str(exc)


def _now_ms() -> int:
    """毫秒时间戳：仓库 util 有则用，没有（独立测试）则用 time 回退。"""
    try:
        from app.multitenant.util import now_ms as _repo_now_ms
        return int(_repo_now_ms())
    except Exception:
        return int(time.time() * 1000)


def _new_id() -> str:
    """新行 id：仓库 util 有则用，没有（独立测试）则用 uuid 回退。"""
    try:
        from app.multitenant.util import new_id as _repo_new_id
        return str(_repo_new_id())
    except Exception:
        return uuid.uuid4().hex


class _LiveMetering:
    """生产计量器：用仓库的 Database + QuotaService 实现计量协议。

    - 组织归属：``mt_memberships`` 查用户所属组织（与 account_api 同款
      写法，第一组织按 org_id 排序）；用户无组织 → 计量不可用。
    - 余额：只读当期 ``mt_quota_balances`` 的 token 行，不调
      ``ensure_period``（预检是读操作，不以读触发额度授予）。
      跨月误报修复：当期无行时只读确认有无有效 entitlement
      （``has_active_entitlement``，与 ``ensure_period`` 同一条
      权益判定、只读不授额），有权益的不拦截。
    - 扣费：``QuotaService.consume``，unit 恒为 ``"token"``（底层账本
      仍是 token，积分只活在兑换层）；``usage_id`` 每请求唯一。
    - 宽限标记：零金额 adjustment 行记入 ``mt_quota_ledger``
      （``source_id = relay:grace:<org_id>:<period_start_ms>``），
      不改变 granted / consumed，仅作为“本周期已用宽限 / 有递延欠账”
      的持久化标记；新周期 period_start 不同，标记自然失效。
      欠账金额本身不进 token 账本（只记审计日志与响应 billing 块）；
      持久化欠账记 ``mt_deferred_debts``（决定 3，迁移 012），见
      ``record_deferred_debt`` / ``settle_deferred_debts_on_recharge``。
    """

    def __init__(self, db, org_id: str, user_id: str) -> None:
        self._db = db
        self._org_id = org_id
        self._user_id = user_id
        self.available = True
        self.reason: str | None = None

    def org_id_for(self, user_id: str) -> str | None:  # noqa: ARG002 - 协议方法
        return self._org_id

    def read_balance(self, org_id: str) -> dict | None:
        from app.multitenant.util import now_ms as _now_ms

        at = _now_ms()
        with self._db.connection() as connection:
            row = connection.execute(
                """SELECT granted,consumed,soft_limit,hard_limit,overage_policy,
                          period_start_ms,period_end_ms
                   FROM mt_quota_balances
                   WHERE org_id=? AND unit='token'
                     AND period_start_ms<=? AND period_end_ms>?
                   ORDER BY period_start_ms DESC LIMIT 1""",
                (org_id, at, at),
            ).fetchone()
        if row is None:
            return None
        return {
            "granted": int(row["granted"]),
            "consumed": int(row["consumed"]),
            "soft_limit": int(row["soft_limit"]),
            "hard_limit": int(row["hard_limit"]),
            "overage_policy": str(row["overage_policy"]),
            "period_start_ms": int(row["period_start_ms"]),
            "period_end_ms": int(row["period_end_ms"]),
        }

    def has_active_entitlement(self, org_id: str) -> bool:
        """该组织当前是否有有效配额权益（只读，不授额）。

        判定与 ``QuotaService.ensure_period`` 的第一步一字相同：
        ``mt_entitlements``（status='active'，当前时刻落在
        [starts_at_ms, ends_at_ms) 内）JOIN ``mt_plans``。区别是
        本方法绝不 INSERT/UPDATE：预检是读操作，不能以读触发额度
        授予——新周期的余额行与 grant 流水只由结算时的
        ``consume`` → ``ensure_period`` 产生。

        用途：跨月误报修复。``read_balance`` 为 None 只说明当期
        无 token 行；新周期未 consume 前，有有效权益的组织也是
        这个样子，必须与“真正没有任何权益”区分开。
        """
        at = _now_ms()
        with self._db.connection() as connection:
            row = connection.execute(
                """SELECT 1 AS present FROM mt_entitlements e
                   JOIN mt_plans p ON p.code=e.plan_code AND p.version=e.plan_version
                   WHERE e.org_id=? AND e.status='active' AND e.starts_at_ms<=?
                     AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)
                   LIMIT 1""",
                (org_id, at, at),
            ).fetchone()
        return row is not None

    def consume(self, org_id: str, amount_tokens: int, usage_id: str,
                event: dict | None = None) -> dict:
        from app.multitenant.quota import QuotaService

        service = QuotaService(self._db)
        return service.consume(
            self._user_id,
            org_id, "token", int(amount_tokens), usage_id,
            metering_state="METERED", traffic_class="production",
            event=event,
        )

    def grace_used(self, org_id: str, period_start_ms: int) -> bool:
        with self._db.connection() as connection:
            row = connection.execute(
                """SELECT 1 AS present FROM mt_quota_ledger
                   WHERE org_id=? AND unit='token' AND period_start_ms=?
                     AND reason='adjustment' AND source_type='admin' AND source_id=?""",
                (org_id, period_start_ms, f"relay:grace:{org_id}:{period_start_ms}"),
            ).fetchone()
        return row is not None

    def mark_grace(self, org_id: str, period_start_ms: int) -> None:
        try:
            from app.multitenant.util import new_id as _new_id
        except Exception:
            _new_id = lambda: uuid.uuid4().hex  # noqa: E731
        from app.multitenant.util import now_ms as _now_ms

        with self._db.transaction() as connection:
            connection.execute(
                """INSERT INTO mt_quota_ledger
                   (id,org_id,unit,period_start_ms,reason,source_type,source_id,
                    granted_delta,consumed_delta,delta,created_at_ms)
                   VALUES(?,?,?,?, 'adjustment','admin',?,0,0,0,?)
                   ON CONFLICT DO NOTHING""",
                (_new_id(), org_id, "token", period_start_ms,
                 f"relay:grace:{org_id}:{period_start_ms}", _now_ms()),
            )

    def record_deferred_debt(self, user_id: str, org_id: str | None,
                             credits: int, source_task_id: str) -> bool:
        """记一笔递延欠账进 mt_deferred_debts（决定 3）。

        ``credits`` 必须是正整数；同一 (user_id, source_task_id) 只记
        一次（UNIQUE 约束 + ON CONFLICT DO NOTHING，重复记账返回
        False）。欠账是负债表，不是余额表：只追加行，不改任何账本流水。
        """
        credits = int(credits)
        if credits <= 0 or not user_id or not source_task_id:
            return False
        with self._db.transaction() as connection:
            # 同毫秒连续记账会让「按创建时间顺序抵扣」退化成随机 uuid
            # 排序（实测两次相邻插入常落在同一毫秒，settle 顺序随机、
            # 结果不可复现）。同一用户的 created_at_ms 在此保证严格递增
            # ——充值抵扣的 FIFO 顺序才与记账先后一致。读写都在本事务内。
            row = connection.execute(
                "SELECT COALESCE(MAX(created_at_ms),0) AS max_ms "
                "FROM mt_deferred_debts WHERE user_id=?",
                (user_id,),
            ).fetchone()
            created_at_ms = max(_now_ms(), int(row["max_ms"]) + 1)
            cursor = connection.execute(
                """INSERT INTO mt_deferred_debts
                   (id,user_id,org_id,credits,source_task_id,created_at_ms,
                    settled_at_ms,status)
                   VALUES(?,?,?,?,?,?,NULL,'open') ON CONFLICT DO NOTHING""",
                (_new_id(), user_id, org_id, credits, source_task_id, created_at_ms),
            )
            return cursor.rowcount == 1

    def open_deferred_total(self, user_id: str) -> int:
        """该用户未结欠账合计（积分，status='open' 的 credits 之和）。"""
        with self._db.connection() as connection:
            row = connection.execute(
                "SELECT COALESCE(SUM(credits),0) AS total FROM mt_deferred_debts "
                "WHERE user_id=? AND status='open'",
                (user_id,),
            ).fetchone()
        return int(row["total"]) if row is not None else 0

    def settle_deferred_debts_on_recharge(self, user_id: str,
                                          recharge_credits: int) -> dict:
        """充值抵扣：按创建时间顺序结清未结欠账（决定 3）。

        抵扣完余额才增加——返回的 ``remaining_credits`` 才是可入账的
        充值余额，调用方（充值流程）只把这部分记入积分余额。
        分配口径复用 ``relay_credits.allocate_recharge_to_debts``，
        不另造一套；只整笔结清，不够结清下一笔时剩余部分记入余额。
        """
        credits_module = _credits_module()
        remaining = max(0, int(recharge_credits))
        if not user_id or remaining <= 0:
            return {"settled": [], "settled_credits": 0,
                    "remaining_credits": remaining}
        with self._db.connection() as connection:
            rows = connection.execute(
                """SELECT id,credits,created_at_ms FROM mt_deferred_debts
                   WHERE user_id=? AND status='open'
                   ORDER BY created_at_ms ASC, id ASC""",
                (user_id,),
            ).fetchall()
        debts = [{"id": str(row["id"]), "credits": int(row["credits"]),
                  "created_at_ms": int(row["created_at_ms"])} for row in rows]
        plan = credits_module.allocate_recharge_to_debts(debts, remaining)
        if not plan["settled"]:
            return plan
        now = _now_ms()
        with self._db.transaction() as connection:
            for item in plan["settled"]:
                connection.execute(
                    """UPDATE mt_deferred_debts
                       SET status='settled', settled_at_ms=?
                       WHERE id=? AND status='open'""",
                    (now, item["id"]),
                )
        return plan


def _resolve_metering(request: Request, user_id: str):
    """解析本次请求的计量器：测试注入优先；生产按组织归属解析。

    返回计量器对象，或 None（计量不可用：独立测试环境、无组织、
    无数据库配置——转发照常进行，结算如实记原因）。
    """
    if TEST_METERING is not None:
        return TEST_METERING
    try:
        from app.multitenant.api import database
    except Exception:
        return None
    try:
        db = database(request)
        with db.connection() as connection:
            rows = connection.execute(
                "SELECT org_id FROM mt_memberships WHERE user_id=? ORDER BY org_id",
                (user_id,),
            ).fetchall()
        if not rows:
            return None
        return _LiveMetering(db, str(rows[0]["org_id"]), user_id)
    except Exception:
        return None


def _estimate_prompt_chars(payload: dict) -> int:
    """预检用的提示词字符数：messages 各 content 字符串长度之和；
    取不到时按请求体 JSON 长度估（保守偏大，只影响预检，不影响结算）。"""
    messages = payload.get("messages")
    if isinstance(messages, list):
        total = 0
        for message in messages:
            if isinstance(message, dict):
                content = message.get("content")
                if isinstance(content, str):
                    total += len(content)
                elif isinstance(content, list):
                    for part in content:
                        if isinstance(part, dict) and isinstance(part.get("text"), str):
                            total += len(part["text"])
        return total
    return len(json.dumps(payload, ensure_ascii=False))


def _billing_header_value(billing: dict) -> str:
    """结算信息响应头（只含积分与余额数字，不含提示词、输出、密钥）。"""
    return json.dumps(billing, ensure_ascii=True, separators=(",", ":"))


def _error(status_code: int, code: str, message: str) -> JSONResponse:
    return JSONResponse(
        status_code=status_code,
        content={"ok": False, "code": code, "error": message},
    )


def _standalone_fallback(request: Request, exc: Exception) -> Exception | None:
    """仓库 ApiError 在当前应用没有处理器时，转换成等价 HTTPException。

    完整应用（create_app）注册了 ApiError 处理器 → 返回 None，调用方原样
    重抛，保持 ``{"ok": false, "code", "error"}`` 信封不变；独立应用（本模块
    契约：可独立测试，只依赖 fastapi / httpx / 标准库）没有该处理器，ApiError
    穿透会变成未处理异常而不是 401/403 → 按原状态码与原 code 转成
    HTTPException，由 FastAPI 默认处理器给出正确状态码。
    """
    if type(exc) in getattr(request.app, "exception_handlers", {}):
        return None
    from fastapi import HTTPException

    return HTTPException(status_code=exc.status_code, detail=exc.code)


def require_relay_identity(request: Request) -> dict:
    """读操作鉴权：与 account_api 相同的 current_identity（cookie 或 Bearer）。"""
    try:
        from app.multitenant.api import current_identity
        from app.errors import ApiError
    except Exception as exc:  # 独立测试环境没有仓库包：按未登录处理。
        raise _unauthorized() from exc
    try:
        return current_identity(request)
    except ApiError as exc:
        fallback = _standalone_fallback(request, exc)
        if fallback is None:
            raise
        raise fallback from exc


def require_relay_writer(request: Request) -> dict:
    """写操作鉴权：与仓库惯例一致的 writable_identity。

    cookie 会话必须带有效 X-CSRF-Token（multitenant/api.py:219）；
    Bearer 会话不受 CSRF 约束。
    """
    try:
        from app.multitenant.api import writable_identity
        from app.errors import ApiError
    except Exception as exc:  # 独立测试环境没有仓库包：按未登录处理。
        raise _unauthorized() from exc
    try:
        return writable_identity(request)
    except ApiError as exc:
        fallback = _standalone_fallback(request, exc)
        if fallback is None:
            raise
        raise fallback from exc


def _unauthorized() -> Exception:
    from fastapi import HTTPException

    return HTTPException(status_code=401, detail="UNAUTHORIZED")


def _audit_log(*, user_id: str, model: str, status_code: int, elapsed_ms: int,
               usage: dict | None = None, obf: str = "off", tls_profile: str = "-",
               egress_index: int = -1, jitter_ms: float = 0.0, scrubbed: int = 0,
               credits: int | None = None, billed: str | None = None,
               deferred_credits: int | None = None) -> None:
    """只记元数据：绝不记提示词、模型输出、密钥、上游 URL 全文以外的任何内容。

    usage 只取上游响应自带的 usage 字段中的三个整数；上游没给就记
    ``usage_not_reported``，不估算、不补 0。混淆元数据只记档位名与下标：
    ``obf``（off/L2/L3）、``tls``（档案名）、``egress``（代理下标，-1=直连）、
    ``jitter_ms``、``scrubbed``（L3 删掉的字段个数）——代理 URL、密钥、
    请求体一律不出现在这里。结算元数据只记积分数字与 billed 状态
    （``billed``：true/false/partial/deferred），不记金额与价格。
    """
    if usage is None:
        usage_part = "usage_not_reported"
    else:
        usage_part = (
            f"prompt_tokens={usage.get('prompt_tokens')} "
            f"completion_tokens={usage.get('completion_tokens')} "
            f"total_tokens={usage.get('total_tokens')}"
        )
    obf_part = (
        f"obf={obf} tls={tls_profile} egress={egress_index} "
        f"jitter_ms={jitter_ms:.1f} scrubbed={scrubbed}"
    )
    billing_part = ""
    if credits is not None or billed is not None or deferred_credits is not None:
        billing_part = (
            f" credits={credits} billed={billed} "
            f"deferred_credits={deferred_credits}"
        )
    # 注意：本行只含元数据；settings.api_key / 请求体永远不出现在这里。
    logger.info(
        "relay model=%s status=%s elapsed_ms=%s user_id=%s %s %s%s",
        model, status_code, elapsed_ms, user_id, usage_part, obf_part, billing_part,
    )


USAGE_CONTEXT_HEADER = "X-Marguerite-Usage-Context"
USAGE_CONTEXT_VERSION = 1
_USAGE_CONTEXT_MAX_CHARS = 8192
_USAGE_CONTEXT_REQUEST_ID_MAX = 128
_USAGE_CONTEXT_ID_MAX = 191
_USAGE_CONTEXT_FIELDS = frozenset({
    "request_id", "session_id", "conversation_id", "task_id", "run_id",
    "tool_name", "mcp_server", "context_source", "category", "provider",
})
_USAGE_CONTEXT_CATEGORIES = frozenset({
    "conversation", "task", "mcp", "other", "unclassified",
})


class UsageContextError(ValueError):
    """受信用量上下文缺失、被篡改或证据不足。"""

    def __init__(self, code: str, message: str) -> None:
        super().__init__(message)
        self.code = code


def _usage_context_secret() -> str:
    # 专用密钥优先；回退 SESSION_SECRET 只是复用部署已有的服务端秘密，
    # 签名消息仍有独立的 v1 格式，不能把会话 token 当成上下文签名。
    return (
        os.environ.get("MARGUERITE_RELAY_USAGE_CONTEXT_SECRET", "").strip()
        or os.environ.get("SESSION_SECRET", "").strip()
    )


# base64url 以 4 字符为一组补齐；命名常量避免出现裸魔法数。
B64URL_GROUP = 4


def _b64url_decode(segment: str) -> bytes:
    import base64

    padding = "=" * (-len(segment) % B64URL_GROUP)
    return base64.urlsafe_b64decode(segment + padding)


def _clean_context_field(name: str, value) -> str | None:
    if value is None:
        return None
    if not isinstance(value, str):
        raise UsageContextError(
            "RELAY_USAGE_CONTEXT_INVALID", f"用量上下文 {name} 必须是字符串"
        )
    text = value.strip()
    if not text:
        return None
    limit = _USAGE_CONTEXT_REQUEST_ID_MAX if name == "request_id" else _USAGE_CONTEXT_ID_MAX
    if len(text) > limit:
        raise UsageContextError(
            "RELAY_USAGE_CONTEXT_INVALID", f"用量上下文 {name} 过长"
        )
    return text


def verify_usage_context(
    token: str,
    *,
    user_id: str,
    raw_body: bytes,
    secret: str | None = None,
) -> dict:
    """验证 Rust/pyengine 等受信执行端生成的用量上下文。

    线上格式是一个紧凑 token：``v1.<payload_b64url>.<signature_b64url>``。
    payload 为 UTF-8 JSON::

        {"v":1,"user_id":"...","body_sha256":"<64 hex>","context":{...}}

    signature = HMAC-SHA256(secret, ASCII("v1." + payload_b64url)) 的
    base64url（无填充）。签名同时绑定用户和原始请求体，因此不能把一个
    task/MCP 标记复制到另一段对话请求上。token 不是登录凭据，也不授予
    任何模型或配额权限；它只决定已经发生的真实 usage 如何归类。

    这里不接受 model、provider、prompt/completion/total、credits、amount
    或 currency：这些只能由服务端根据请求模型、上游 usage 与实际定价
    来源写入。请求体重哈希必须在 L3 scrub 之前计算/验证。
    """
    secret = secret if secret is not None else _usage_context_secret()
    if not secret:
        raise UsageContextError(
            "RELAY_USAGE_CONTEXT_TRUST_NOT_CONFIGURED",
            "服务端未配置用量上下文信任密钥",
        )
    if not token or len(token) > _USAGE_CONTEXT_MAX_CHARS:
        raise UsageContextError("RELAY_USAGE_CONTEXT_INVALID", "用量上下文无效")
    version, payload_segment, signature_segment = token.split(".", 2) if token.count(".") == 2 else ("", "", "")
    if version != "v1" or not payload_segment or not signature_segment:
        raise UsageContextError("RELAY_USAGE_CONTEXT_INVALID", "用量上下文格式无效")
    try:
        signing_input = f"v1.{payload_segment}".encode("ascii")
    except UnicodeEncodeError as exc:
        raise UsageContextError("RELAY_USAGE_CONTEXT_INVALID", "用量上下文编码无效") from exc
    expected = hmac.new(
        secret.encode("utf-8"), signing_input, hashlib.sha256
    ).digest()
    try:
        supplied = _b64url_decode(signature_segment)
    except Exception as exc:
        raise UsageContextError("RELAY_USAGE_CONTEXT_INVALID", "用量上下文签名无效") from exc
    if not hmac.compare_digest(expected, supplied):
        raise UsageContextError("RELAY_USAGE_CONTEXT_SIGNATURE_INVALID", "用量上下文签名无效")
    try:
        payload = json.loads(_b64url_decode(payload_segment).decode("utf-8"))
    except Exception as exc:
        raise UsageContextError("RELAY_USAGE_CONTEXT_INVALID", "用量上下文 JSON 无效") from exc
    if not isinstance(payload, dict) or payload.get("v") != USAGE_CONTEXT_VERSION:
        raise UsageContextError("RELAY_USAGE_CONTEXT_INVALID", "用量上下文版本无效")
    if not user_id or not hmac.compare_digest(
        str(payload.get("user_id") or ""), str(user_id)
    ):
        raise UsageContextError("RELAY_USAGE_CONTEXT_USER_MISMATCH", "用量上下文不属于当前用户")
    body_hash = hashlib.sha256(raw_body).hexdigest()
    if not hmac.compare_digest(str(payload.get("body_sha256") or ""), body_hash):
        raise UsageContextError("RELAY_USAGE_CONTEXT_BODY_MISMATCH", "用量上下文与请求体不匹配")
    context = payload.get("context")
    if not isinstance(context, dict):
        raise UsageContextError("RELAY_USAGE_CONTEXT_INVALID", "用量上下文必须是对象")
    unknown = set(context) - _USAGE_CONTEXT_FIELDS
    if unknown:
        raise UsageContextError("RELAY_USAGE_CONTEXT_FIELD_FORBIDDEN", "用量上下文包含不接受的字段")
    cleaned = {
        name: _clean_context_field(name, value)
        for name, value in context.items()
    }
    category = cleaned.get("category")
    if category is not None and category not in _USAGE_CONTEXT_CATEGORIES:
        raise UsageContextError("RELAY_USAGE_CATEGORY_INVALID", "未知用量分类")
    task_evidence = bool(
        cleaned.get("task_id") or cleaned.get("run_id")
        or category == "task" or cleaned.get("context_source") == "task"
    )
    mcp_evidence = bool(
        cleaned.get("mcp_server")
        or (cleaned.get("tool_name") and category == "mcp")
        or category == "mcp" or cleaned.get("context_source") == "mcp"
    )
    if task_evidence and not (cleaned.get("task_id") or cleaned.get("run_id")):
        raise UsageContextError(
            "RELAY_USAGE_CONTEXT_EVIDENCE_REQUIRED", "task 分类必须带 task_id 或 run_id"
        )
    if mcp_evidence and not (cleaned.get("mcp_server") or cleaned.get("tool_name")):
        raise UsageContextError(
            "RELAY_USAGE_CONTEXT_EVIDENCE_REQUIRED", "mcp 分类必须带 mcp_server 或 tool_name"
        )
    if (task_evidence or mcp_evidence) and not cleaned.get("request_id"):
        raise UsageContextError(
            "RELAY_USAGE_CONTEXT_REQUEST_ID_REQUIRED", "task/mcp 上下文必须带稳定 request_id"
        )
    return {key: value for key, value in cleaned.items() if value is not None}


def _request_usage_context(request: Request, *, user_id: str, raw_body: bytes) -> dict | None:
    """None 表示普通 relay 请求；dict（可为空）表示已验证的执行端上下文。"""
    token = request.headers.get(USAGE_CONTEXT_HEADER)
    if not token:
        return None
    return verify_usage_context(token, user_id=user_id, raw_body=raw_body)


def _reported_token(usage: dict | None, field: str) -> int | None:
    if not isinstance(usage, dict) or field not in usage or usage[field] is None:
        return None
    value = usage[field]
    if isinstance(value, bool) or (isinstance(value, float) and not value.is_integer()):
        raise ValueError(f"{field} must be an integer")
    number = int(value)
    if number < 0:
        raise ValueError(f"{field} must be non-negative")
    return number


def _reported_cached_tokens(usage: dict | None) -> int | None:
    if not isinstance(usage, dict):
        return None
    value = usage.get("prompt_cache_hit_tokens")
    if value is None:
        details = usage.get("prompt_tokens_details")
        if isinstance(details, dict):
            value = details.get("cached_tokens")
    if value is not None:
        # 保留上游实际报数，不因缓存数与 prompt 的异常关系而改写审计值；
        # 计费换算仍沿用 split_usage 的截断保护。
        return _reported_token({"cached_tokens": value}, "cached_tokens")
    miss = usage.get("prompt_cache_miss_tokens")
    if miss is None:
        return None
    prompt = _reported_token(usage, "prompt_tokens")
    miss_tokens = _reported_token(usage, "prompt_cache_miss_tokens")
    if prompt is None or miss_tokens is None:
        return None
    return max(0, prompt - miss_tokens)


def _consume_with_event(metering, org_id: str, total_tokens: int,
                        usage_id: str, event: dict | None = None) -> dict:
    """调用支持 Task4 明细的计量器。

    生产 ``_LiveMetering``、QuotaService 与测试替身均接受 ``event``。
    不做“不支持就丢弃明细”的静默降级：旧适配器会明确进入
    ``consume-failed``，而不是扣账后让用量事件消失。
    """
    return metering.consume(org_id, total_tokens, usage_id, event=event)


def record_usage_hook(*, user_id: str, model: str, usage: dict | None,
                      request_id: str | None = None, metering=None,
                      estimated_credits: int | None = None,
                      grace_authorized: bool = False,
                      event: dict | None = None) -> dict:
    """用量记账钩子（P3：真接线，调 QuotaService.consume）。

    结算规则（定价文档 §3.3 / §8）：
    - 底层账本记 token：按上游 usage 的实际 token 数扣
      ``QuotaService.consume``（unit 恒为 ``"token"``）；积分只用于
      展示与预检口径，换算见 ``relay_credits.credits_for_usage``
      （``max(1, ceil(...))``，每请求最少 1 积分）。
    - ``usage_id = relay:<request_id>``，每请求唯一；重复同一
      ``usage_id`` 且金额相同只扣一次（consume 的幂等校验），
      金额不同报 409 ``IDEMPOTENCY_CONFLICT``，不重复扣。
    - 失败请求 0 扣：``usage`` 为空或 total 为 0 时不调 consume。
    - 余额不足：任务已经跑完，绝不掐断、不失败响应；结算时
      ``consume`` 报 ``QUOTA_EXCEEDED``，则按账面剩余 token 封顶扣
      一次（余额扣到 0），缺口记 ``deferred_credits``（递延，下次
      充值优先抵扣），并写宽限标记；下次请求预检即拦截。
    - 计量不可用（``metering`` 为 None：独立测试、无组织、无数据库）
      时不写账，返回 ``recorded: False``，原因如实写
      ``metering-not-wired``，不得谎称已扣费。
    - 本函数绝不因计费失败而抛错：计费异常只记入返回的 ``reason``，
      调用方仍把上游响应原样返回用户。
    """
    credits_module = _credits_module()
    try:
        in_miss, in_hit, out_tokens = credits_module.split_usage(usage)
        total_tokens = in_miss + in_hit + out_tokens
        prompt_tokens = _reported_token(usage, "prompt_tokens")
        completion_tokens = _reported_token(usage, "completion_tokens")
        reported_total = _reported_token(usage, "total_tokens")
        cached_tokens = _reported_cached_tokens(usage)
    except (TypeError, ValueError, OverflowError):
        correlation_id = str((event or {}).get("request_id") or request_id or uuid.uuid4().hex)
        record = {
            "user_id": user_id, "model": model, "recorded": False,
            "reason": "usage-invalid", "billed": False, "credits": None,
            "charged_tokens": 0, "charged_credits": 0, "deferred_credits": 0,
            "duplicate": False, "usage_id": f"relay:{correlation_id}",
            "org_id": None, "effect": None,
        }
        return record
    correlation_id = str((event or {}).get("request_id") or request_id or uuid.uuid4().hex)
    event_payload = dict(event or {})
    # 这些字段只可能来自服务端已验证上下文与真实上游 usage；即使内部
    # 调用方误传，也以实际 model/usage 覆盖，不接受客户端报数。
    event_payload.update({
        "request_id": correlation_id,
        "provider": event_payload.get("provider"),
        "model": model,
        "prompt_tokens": prompt_tokens,
        "cached_tokens": cached_tokens,
        "completion_tokens": completion_tokens,
        "total_tokens": reported_total,
    })
    record = {
        "user_id": user_id,
        "model": model,
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
        "total_tokens": reported_total,
        "recorded": False,
        "reason": None,
        "billed": False,
        "credits": None,
        "charged_tokens": 0,
        "charged_credits": 0,
        "deferred_credits": 0,
        "debt_recorded": False,
        "duplicate": False,
        "usage_id": f"relay:{correlation_id}",
        "org_id": None,
        "effect": None,
    }
    if usage is None or total_tokens <= 0:
        # 无 usage 可结算：上游未报告用量，或上游报错无 usage——0 扣。
        # 同时不写 METERED 事件，绝不把缺失用量折算成 0 或估算 token。
        record["reason"] = "usage-not-reported"
        return record
    if metering is None or not getattr(metering, "available", True):
        record["reason"] = "metering-not-wired"
        return record
    try:
        org_id = metering.org_id_for(user_id)
    except Exception:
        record["reason"] = "org-unresolved"
        return record
    if not org_id:
        record["reason"] = "no-org"
        return record
    record["org_id"] = org_id
    try:
        credits = credits_module.credits_for_usage(
            model, prompt_tokens=in_miss + in_hit,
            completion_tokens=out_tokens, cached_tokens=in_hit,
        )
    except Exception:
        # 未定价的模型：预检本应拦住；走到这里说明预检被跳过
        #（计量当时不可用），仍不扣费、不伪造费率。
        record["reason"] = "model-not-priced"
        return record
    # 积分是本站实际定价换算出的结算单位，不是上游金额；只有通过定价
    # 表成功算出后才写入。上游未以独立字段上报法币金额时 amount_minor
    # 保持 None，绝不把积分/估算成本伪装成实际上游金额。
    record["credits"] = credits
    event_payload["credits"] = credits
    usage_id = record["usage_id"]
    try:
        result = _consume_with_event(
            metering, org_id=org_id, total_tokens=total_tokens,
            usage_id=usage_id, event=event_payload,
        )
    except Exception as exc:  # noqa: BLE001 - 计费失败绝不能掐断用户响应
        code = getattr(exc, "code", None) or getattr(exc, "args", [None])[0]
        if code == "QUOTA_NOT_CONFIGURED":
            record["reason"] = "quota-not-configured"
            return record
        if code in {"IDEMPOTENCY_CONFLICT", "REQUEST_ID_REPLAY_CONFLICT"}:
            record["reason"] = "idempotency-conflict"
            return record
        if code != "QUOTA_EXCEEDED":
            logger.exception("relay billing consume failed user_id=%s", user_id)
            record["reason"] = f"consume-failed:{code}" if code else "consume-failed"
            return record
        # QUOTA_EXCEEDED：任务已跑完，封顶扣余额、缺口记递延。
        return _settle_overdraft(
            record, metering=metering, org_id=org_id, usage_id=usage_id,
            total_tokens=total_tokens, credits=credits,
            grace_authorized=grace_authorized, event=event_payload,
        )
    record["recorded"] = True
    record["billed"] = bool(result.get("billed", True))
    record["duplicate"] = bool(result.get("duplicate", False))
    record["effect"] = result.get("effect")
    record["charged_tokens"] = total_tokens if record["billed"] else 0
    record["charged_credits"] = credits if record["billed"] else 0
    if result.get("effect") == "throttle":
        record["billed"] = False
        record["charged_credits"] = 0
        record["reason"] = "throttle"
    elif result.get("effect") == "degrade":
        record["billed"] = False
        record["charged_credits"] = 0
        record["reason"] = "degrade"
    return record


def _settle_overdraft(record: dict, *, metering, org_id: str, usage_id: str,
                      total_tokens: int, credits: int,
                      grace_authorized: bool, event: dict | None = None) -> dict:
    """结算超支：按账面剩余封顶扣一次，缺口记递延，并写宽限标记。

    余额内部分的积分按输出口径折算（``ceil(剩余 token / 2000)``，
    输出是最贵方向，余额内 token 至多值这么多积分——保守口径，
    见 relay_credits）；超出部分的积分全部递延。余额扣到 0 后，
    下次请求预检即拦截（宽限标记 + 余额 0 双重兜底）。
    """
    credits_module = _credits_module()
    try:
        balance = metering.read_balance(org_id) or {}
        # 可扣余额受 hard_limit 约束：min(granted, hard_limit) − consumed。
        cap = min(int(balance.get("granted", 0)), int(balance.get("hard_limit", 0)))
        remaining_tokens = max(0, cap - int(balance.get("consumed", 0)))
        period_start_ms = balance.get("period_start_ms")
    except Exception:
        remaining_tokens, period_start_ms = 0, None
    charged_tokens = 0
    if remaining_tokens > 0:
        try:
            capped = _consume_with_event(
                metering, org_id=org_id, total_tokens=remaining_tokens,
                usage_id=usage_id, event=event,
            )
            if capped.get("billed"):
                charged_tokens = remaining_tokens
        except Exception:
            charged_tokens = 0
    charged_credits = min(
        credits, credits_module.credits_for_tokens_used(charged_tokens)
    )
    record["recorded"] = charged_tokens > 0
    record["billed"] = "partial" if charged_tokens > 0 else False
    record["charged_tokens"] = charged_tokens
    record["charged_credits"] = charged_credits
    record["deferred_credits"] = max(0, credits - charged_credits)
    record["effect"] = "overdraft"
    record["reason"] = (
        "quota-exceeded-grace" if grace_authorized else "quota-exceeded-race"
    )
    # 决定 3：超支的积分记入 mt_deferred_debts（负债表，只追加行）。
    # 计量器未实现该方法时跳过；记账失败绝不能掐断用户响应。
    if record["deferred_credits"] > 0:
        _recorder = getattr(metering, "record_deferred_debt", None)
        if callable(_recorder):
            try:
                record["debt_recorded"] = bool(_recorder(
                    str(record.get("user_id") or ""), org_id,
                    record["deferred_credits"], usage_id,
                ))
            except Exception:
                logger.exception(
                    "relay billing record_deferred_debt failed org_id=%s", org_id)
    try:
        if period_start_ms is not None:
            metering.mark_grace(org_id, int(period_start_ms))
    except Exception:
        logger.exception("relay billing mark_grace failed org_id=%s", org_id)
    return record


def _upstream_headers(settings: RelaySettings, order: tuple[str, ...] | None = None) -> dict[str, str]:
    """L1 最小头集：固定 4 个头，不转发客户端原始头，不伪装其他客户端。

    ``order`` 只在 L2 头顺序轮换开启时传入（仍是这 4 个头、值不变，
    只改顺序）；关闭时永远是 ``L1_HEADER_ORDER``。
    """
    values = {
        "Authorization": f"Bearer {settings.api_key}",
        "Content-Type": "application/json",
        "Accept": "application/json",
        "User-Agent": RELAY_USER_AGENT,
    }
    header_order = order or L1_HEADER_ORDER
    return {key: values[key] for key in header_order}


# ── L2/L3 指纹混淆（默认关闭；Noah 2026-11-29 明确下令实现）────────────
#
# 适用边界（见设计稿 §3，如实写明，不得夸大）：
# - TLS 档案轮换改的是 ClientHello 的版本与密码套件（JA3 哈希随之改变），
#   但标准库 ssl 不能重排 TLS 扩展、不能加 GREASE——不是完整 JA3/JA4 随机化。
# - 出口代理轮换只换“走哪个代理”，不提供代理本身；代理须由运维另行配置。
# - L3 只做转发前 scrub（设备标识字段不出境）；客户端侧改浏览器/设备指纹
#   不在本模块（需桌面客户端代码，且与许可绑定设备指纹冲突）。
# - 开启后仍受同一预算门禁、白名单、鉴权约束；法务复核待做，未部署实测。

# 测试专用注入点：SLEEPER 与 TEST_TRANSPORT 同 pattern——pytest 注入记录型
# 睡眠函数以断言抖动，生产路径永远是 time.sleep。不要在部署配置里设置它。
SLEEPER = time.sleep

_ROTATION_COUNTERS: dict[str, itertools.count] = {
    "tls": itertools.count(),
    "headers": itertools.count(),
    "egress": itertools.count(),
}
_SEEDED_RNG: random.Random | None = None


def reset_obfuscation_state() -> None:
    """重置轮换计数器与种子 RNG（测试定序用；运维重启进程等效）。"""
    global _SEEDED_RNG
    _ROTATION_COUNTERS.update(
        {
            "tls": itertools.count(),
            "headers": itertools.count(),
            "egress": itertools.count(),
        }
    )
    _SEEDED_RNG = None


def _rng_for(settings: RelaySettings) -> random.Random | types.ModuleType:
    """取随机源：配了种子则用进程内单例 Random（测试定序），否则系统熵。"""
    global _SEEDED_RNG
    if settings.obfuscation_seed is None:
        return random
    if _SEEDED_RNG is None:
        _SEEDED_RNG = random.Random(settings.obfuscation_seed)
    return _SEEDED_RNG


def _pick_index(count: int, rotation: str, counter_name: str, settings: RelaySettings) -> int:
    """按轮换策略取下标：fixed 恒 0；round-robin 递增取模；random 随机取。"""
    if count <= 0:
        return 0
    if rotation == "round-robin":
        return next(_ROTATION_COUNTERS[counter_name]) % count
    if rotation == "random":
        rng = _rng_for(settings)
        return rng.randrange(count)
    return 0


@dataclass
class ObfuscationPlan:
    """一次请求的混淆方案（纯数据；不含密钥、不含代理 URL 全文以外的敏感信息）。

    ``egress_proxy`` 是完整代理 URL（只传给 httpx，不进日志、不进响应）；
    日志里只记 ``egress_index``（-1 = 直连）。
    """

    enabled: bool
    level: str  # "off" / "L2" / "L3"
    tls_profile: str
    header_order: tuple[str, ...]
    egress_proxy: str | None
    egress_index: int
    jitter_ms: float
    http2: bool


def build_tls_context(profile_name: str) -> ssl.SSLContext:
    """按档案名建 TLS 上下文：版本上下限 + 密码套件（见 TLS_PROFILES）。

    未知档案名 → ValueError（调用方转 503，不发请求）。
    """
    if profile_name not in TLS_PROFILES:
        raise ValueError(f"未知的 TLS 档案：{profile_name}")
    minimum, maximum, ciphers = TLS_PROFILES[profile_name]
    context = ssl.create_default_context()
    context.minimum_version = minimum
    context.maximum_version = maximum
    if ciphers is None:
        return context
    # TLS 1.3 套件不能用 set_ciphers() 选（本机实测报 "No cipher can be
    # selected."），且该构建无 set_ciphersuites；因此只在能选时收窄套件，
    # 选不了就只留版本约束、不让建上下文本身失败。
    try:
        context.set_ciphers(ciphers)
    except ssl.SSLError:
        pass
    return context


def plan_obfuscation(settings: RelaySettings) -> ObfuscationPlan:
    """为一次请求定混淆方案（关闭时返回全默认的 off 方案）。

    纯函数（除轮换计数器与种子 RNG 的推进外无副作用）；配置错误已由
    ``obfuscation_config_error`` 在调用前拦住，这里不再重复校验。
    """
    if not settings.obfuscation_enabled:
        return ObfuscationPlan(
            enabled=False,
            level="off",
            tls_profile="standard",
            header_order=L1_HEADER_ORDER,
            egress_proxy=None,
            egress_index=-1,
            jitter_ms=0.0,
            http2=False,
        )
    tls_index = _pick_index(len(settings.tls_profiles), settings.tls_rotation, "tls", settings)
    if settings.header_order_rotation:
        shift = _pick_index(len(L1_HEADER_ORDER), settings.tls_rotation, "headers", settings)
        header_order = tuple(L1_HEADER_ORDER[(i + shift) % len(L1_HEADER_ORDER)] for i in range(len(L1_HEADER_ORDER)))
    else:
        header_order = L1_HEADER_ORDER
    if settings.egress_proxies:
        egress_index = _pick_index(len(settings.egress_proxies), settings.tls_rotation, "egress", settings)
        egress_proxy: str | None = settings.egress_proxies[egress_index]
    else:
        egress_index = -1
        egress_proxy = None
    if settings.jitter_max_ms > 0:
        jitter_ms = _rng_for(settings).uniform(0, settings.jitter_max_ms)
    else:
        jitter_ms = 0.0
    return ObfuscationPlan(
        enabled=True,
        level=settings.obfuscation_level,
        tls_profile=settings.tls_profiles[tls_index],
        header_order=header_order,
        egress_proxy=egress_proxy,
        egress_index=egress_index,
        jitter_ms=jitter_ms,
        http2=settings.http2,
    )


def scrub_device_fields(payload: dict, fields: list[str]) -> tuple[dict, int]:
    """L3：删请求体顶层的设备标识字段（只删列出的名字；model/messages 不动）。

    返回（处理后的副本，删除个数）。只记个数，不记删掉的值。
    """
    scrubbed = dict(payload)
    removed = 0
    for name in fields:
        if name in scrubbed:
            del scrubbed[name]
            removed += 1
    return scrubbed, removed


def build_upstream_transport(settings: RelaySettings, plan: ObfuscationPlan):
    """建上游传输层：测试注入优先；关闭时返回 None（httpx 默认传输）；
    开启时返回带 TLS 上下文 + HTTP/2 开关 + 出口代理的 HTTPTransport。"""
    if TEST_TRANSPORT is not None:
        return TEST_TRANSPORT
    if not plan.enabled:
        return None
    context = build_tls_context(plan.tls_profile)
    return httpx.HTTPTransport(verify=context, http2=plan.http2, proxy=plan.egress_proxy)


@router.get("/relay/status")
def relay_status(identity: dict = Depends(require_relay_identity)):
    """转发开关与配置就绪状态（只返回布尔值与白名单，绝不返回密钥与 URL 全文）。

    混淆状态只报开关、级别、TLS 档案名与代理个数——代理 URL、密钥一律不报。
    积分计费状态只报公开口径（换算表版本、锚、宽限、熔断状态、重定价公告），
    不报任何余额数字（余额只在用量接口返回）、不报价格与上游名。
    """
    settings = RelaySettings.from_env()
    effective_level, config_error = settings.effective_obfuscation()
    credits_module = _credits_module()
    breaker = _circuit_breaker(settings)
    notice, notice_error = _repricing_notice()
    return {
        "enabled": settings.enabled,
        "configured": settings.upstream_configured and settings.upstream_scheme_ok(),
        "upstream_configured": bool(settings.upstream_base_url),
        "key_configured": bool(settings.api_key),
        "budget_approved": settings.budget_approved,
        "monthly_token_limit": settings.monthly_token_limit,
        "allowed_models": list(settings.allowed_models),
        "audit_retention_days": AUDIT_RETENTION_DAYS,
        "obfuscation_enabled": settings.obfuscation_enabled,
        # 如实披露生效级别：关闭或非法配置回退时为 "L1"（只做 L1 最小头集），
        # 绝不把回退后的 L1 伪装成请求的 L2/L3；请求值与回退原因另列两字段。
        "obfuscation_level": effective_level,
        "obfuscation_requested_level": settings.obfuscation_level if settings.obfuscation_enabled else None,
        "obfuscation_config_error": config_error,
        "tls_profiles": list(settings.tls_profiles) if settings.obfuscation_enabled else [],
        "egress_proxies_configured": len(settings.egress_proxies) if settings.obfuscation_enabled else 0,
        # 积分计费（P3）：公开口径，不含余额、价格、上游名。
        "credits": {
            "table_version": credits_module.TABLE_VERSION,
            "anchor_usd_per_credit": credits_module.ANCHOR_USD_PER_CREDIT,
            "face_cny_per_credit": credits_module.CREDIT_FACE_CNY,
            "grace_credits": credits_module.CREDIT_OVERDRAFT_LIMIT,
            "low_balance_reminder_credits": credits_module.CREDIT_LOW_BALANCE_REMINDER,
            "priced_models": sorted(credits_module.CREDIT_RATES),
            "circuit_breaker": breaker.state(time.monotonic()),
            "repricing_notice": notice,
            "repricing_notice_error": notice_error,
        },
    }


@router.post("/relay/chat/completions")
async def relay_chat_completions(
    request: Request,
    identity: dict = Depends(require_relay_writer),
):
    """非流式聊天补全转发：请求体原样透传上游，上游响应原样透传回客户端。"""
    settings = RelaySettings.from_env()
    user_id = str((identity or {}).get("user", {}).get("id", ""))
    started = time.monotonic()

    if not settings.enabled:
        return _error(503, "RELAY_DISABLED", "模型转发未开启")
    if not settings.upstream_configured:
        return _error(503, "RELAY_NOT_CONFIGURED", "模型转发上游未配置")
    if not settings.upstream_scheme_ok():
        return _error(503, "RELAY_UPSTREAM_SCHEME_INVALID", "上游地址必须使用 https")
    if not settings.budget_approved:
        return _error(503, "RELAY_BUDGET_NOT_APPROVED", "试点预算未批，转发暂不放行")

    raw_body = await request.body()
    if len(raw_body) > settings.max_body_bytes:
        return _error(413, "RELAY_BODY_TOO_LARGE", "请求体超过转发上限")
    try:
        payload = json.loads(raw_body.decode("utf-8")) if raw_body else None
    except (ValueError, UnicodeDecodeError):
        return _error(422, "RELAY_BODY_INVALID", "请求体不是合法 JSON")
    if not isinstance(payload, dict):
        return _error(422, "RELAY_BODY_INVALID", "请求体必须是 JSON 对象")
    model = payload.get("model")
    if not isinstance(model, str) or not model:
        return _error(422, "RELAY_MODEL_REQUIRED", "请求体缺少 model 字段")
    if model not in settings.allowed_models:
        return _error(403, "RELAY_MODEL_NOT_ALLOWED", "该模型不在试点白名单内")
    if payload.get("stream") is True:
        return _error(400, "RELAY_STREAM_UNSUPPORTED", "本批转发只支持非流式调用")

    # 业务归因：无签名上下文的普通 /relay/chat/completions 默认是对话；
    # 任何客户端自报的 category/task/run/mcp 字段都不读取。受信执行端
    # （Rust/pyengine/MCP runner）必须签名并绑定用户与原始请求体。
    try:
        usage_context = _request_usage_context(
            request, user_id=user_id, raw_body=raw_body
        )
    except UsageContextError as exc:
        status_code = 403 if exc.code.endswith(("_INVALID", "_MISMATCH")) else 422
        if exc.code == "RELAY_USAGE_CONTEXT_TRUST_NOT_CONFIGURED":
            status_code = 503
        return _error(status_code, exc.code, str(exc))
    if usage_context is None:
        usage_event: dict = {
            "category": "conversation",
            "context_source": "relay_conversation",
        }
    else:
        # 已验证的内部执行上下文即使缺 category，也保持 unclassified；
        # 不把“来自某个 runner”臆测成 task 或 mcp。
        usage_event = usage_context
    # 受信执行端可提供跨重试稳定的内部 request_id；普通客户端不能指定。
    request_id = uuid.uuid4().hex
    correlation_request_id = usage_event.get("request_id") or request_id

    # ── P3 积分计费：定价校验 → 熔断 → 余额预检 ──
    # 顺序（定价文档 §10）：白名单校验之后、发请求之前。预检只读账面，
    # 不写账、不预扣 token；真正的扣费在响应后按上游 usage 结算。
    # 计量不可用（独立测试、无组织、无数据库）时跳过本段，转发照常，
    # 结算时如实记 metering-not-wired。
    # 决定 2：未配置配额的组织默认拦截（ORG_QUOTA_NOT_CONFIGURED）；
    # 决定 3：单用户未结欠账达 500 积分上限时拦截新任务并提示充值。
    credits_module = _credits_module()
    metering = _resolve_metering(request, user_id)
    estimated_credits: int | None = None
    grace_authorized = False
    precheck_remaining_credits: int | None = None
    if metering is not None:
        # 未定价的模型不得放行：白名单只放行定价过的模型，换模型须
        # 改配置 + 公告；绝不为省成本中途偷换更便宜的模型。
        if model not in credits_module.CREDIT_RATES:
            return _error(503, "RELAY_MODEL_NOT_PRICED", "该模型尚未定价，转发暂不放行")
        breaker = _circuit_breaker(settings)
        now = time.monotonic()
        if not breaker.allow(now):
            return JSONResponse(
                status_code=503,
                content={
                    "ok": False,
                    "code": "RELAY_CIRCUIT_OPEN",
                    "error": "中转暂不可用，请使用你自己的 API 密钥（BYOK）完成本次请求",
                    "fallback": "byok",
                    "retry_after_ms": breaker.retry_after_ms(now),
                },
            )
        max_tokens = payload.get("max_tokens")
        try:
            estimated_credits = credits_module.estimate_credits_for_request(
                model,
                prompt_chars=_estimate_prompt_chars(payload),
                max_tokens=max_tokens if isinstance(max_tokens, int) else None,
            )
        except Exception:
            estimated_credits = None
        org_id = None
        try:
            org_id = metering.org_id_for(user_id)
        except Exception:
            org_id = None
        if org_id and estimated_credits is not None:
            balance_error = False
            try:
                balance = metering.read_balance(org_id)
            except Exception:
                balance = None
                balance_error = True
            if balance is None and not balance_error:
                # 缺口 2（跨月误报）：balance 为 None 只说明当期无 token 行，
                # 不等于没有有效权益——新周期未 consume 前，有有效权益的
                # 组织（试用组织跨月时同样）也是这个样子。先用只读方式
                # 确认有无有效 entitlement（与 QuotaService.ensure_period
                # 同一条权益判定，只读、不授额）：有 → 不拦截，放行走正常
                # 流程（结算时 consume 会调 ensure_period 授当期额度）；
                # 真正无权益 → 仍按决定 2 拦截。计量器未实现该方法
                # （旧假计量器）时保持决定 2 旧行为；权益查询本身异常时
                # 不把故障误报成未配置，走旧放行路径。
                _has_entitlement = False
                _entitlement_error = False
                _has_entitlement_fn = getattr(metering, "has_active_entitlement", None)
                if callable(_has_entitlement_fn):
                    try:
                        _has_entitlement = bool(_has_entitlement_fn(org_id))
                    except Exception:
                        _entitlement_error = True
                        logger.exception(
                            "relay precheck has_active_entitlement failed org_id=%s",
                            org_id,
                        )
                if not _has_entitlement and not _entitlement_error:
                    # 决定 2：未配置配额的组织默认拦截（此前静默放行）。
                    # balance 为 None 且无有效权益 = 该组织没有任何有效
                    # 配额权益（QuotaService.ensure_period 无 entitlement
                    # 时报 QUOTA_NOT_CONFIGURED）。读账异常
                    # （balance_error）仍走旧的放行路径，不把故障误报成未配置。
                    return _error(
                        409,
                        credits_module.ORG_QUOTA_NOT_CONFIGURED,
                        credits_module.ORG_QUOTA_NOT_CONFIGURED_MESSAGE,
                    )
            if balance is not None:
                remaining_tokens = max(
                    0, int(balance.get("granted", 0)) - int(balance.get("consumed", 0))
                )
                precheck_remaining_credits = (
                    credits_module.credits_for_tokens_remaining(remaining_tokens)
                )
                try:
                    grace_used = metering.grace_used(
                        org_id, int(balance.get("period_start_ms") or 0)
                    )
                except Exception:
                    grace_used = False
                retry_after_ms = max(
                    0,
                    int(balance.get("period_end_ms") or 0) - int(time.time() * 1000),
                )
                # 决定 3：单用户未结欠账达 500 积分上限时不再宽限，
                # 直接拦截新任务并提示充值。计量器未实现该方法时
                # （旧假计量器 / 未升级部署）跳过本检查，不误拦。
                _open_total_fn = getattr(metering, "open_deferred_total", None)
                if callable(_open_total_fn):
                    try:
                        open_debts = _open_total_fn(user_id)
                    except Exception:
                        open_debts = None
                    if (open_debts is not None
                            and credits_module.deferred_debt_blocked(open_debts)):
                        return _error(
                            409,
                            credits_module.DEFERRED_DEBT_LIMIT_CODE,
                            credits_module.DEFERRED_DEBT_LIMIT_MESSAGE,
                        )
                decision = credits_module.decide_precheck(
                    estimated_credits=estimated_credits,
                    remaining_credits=precheck_remaining_credits,
                    overage_policy=str(balance.get("overage_policy") or "reject"),
                    grace_used=grace_used,
                    retry_after_ms=retry_after_ms,
                )
                if decision.decision == "grace":
                    grace_authorized = True
                elif decision.decision == "reject":
                    return _error(409, "QUOTA_EXCEEDED", "积分余额不足，请先充值再发起新请求")
                elif decision.decision == "throttle":
                    return JSONResponse(
                        status_code=429,
                        content={
                            "ok": False,
                            "code": "RELAY_QUOTA_THROTTLED",
                            "error": "用量受限，请稍后重试",
                            "retry_after_ms": decision.retry_after_ms,
                        },
                    )
                elif decision.decision == "degrade":
                    return JSONResponse(
                        status_code=503,
                        content={
                            "ok": False,
                            "code": "RELAY_DEGRADED_USE_BYOK",
                            "error": "中转额度不足，请使用你自己的 API 密钥（BYOK）完成本次请求",
                            "fallback": "byok",
                        },
                    )

    # ── L2/L3：非法配置回退到 L1（关闭混淆），不以 503 拒绝请求 ──
    # 混淆是可选增强，配错了不该连累一次合法的转发请求；但回退必须如实
    # 披露：GET /relay/status 的 obfuscation_level 报 "L1"，
    # obfuscation_config_error 报原因原文（见 effective_obfuscation）。
    effective_level, config_error = settings.effective_obfuscation()
    plan_settings = settings if config_error is None else replace(settings, obfuscation_enabled=False)
    plan = plan_obfuscation(plan_settings)
    forward_body = raw_body
    scrubbed = 0
    if plan.level == "L3":
        payload, scrubbed = scrub_device_fields(payload, settings.scrub_device_fields)
        forward_body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
    if plan.jitter_ms > 0:
        SLEEPER(plan.jitter_ms / 1000.0)

    def _elapsed_ms() -> int:
        return int((time.monotonic() - started) * 1000)

    def _obf_meta() -> dict:
        return {
            "obf": plan.level,
            "tls_profile": plan.tls_profile if plan.enabled else "-",
            "egress_index": plan.egress_index,
            "jitter_ms": plan.jitter_ms,
            "scrubbed": scrubbed,
        }

    try:
        transport = build_upstream_transport(settings, plan)
        with httpx.Client(
            timeout=settings.timeout_seconds,
            transport=transport,
        ) as client:
            upstream = client.post(
                settings.upstream_url(),
                content=forward_body,
                headers=_upstream_headers(settings, plan.header_order),
            )
    except httpx.TimeoutException:
        _circuit_breaker(settings).record_failure(time.monotonic())
        _audit_log(user_id=user_id, model=model, status_code=502, elapsed_ms=_elapsed_ms(), **_obf_meta())
        return _error(502, "RELAY_UPSTREAM_UNAVAILABLE", "上游服务超时")
    except httpx.TransportError:
        _circuit_breaker(settings).record_failure(time.monotonic())
        _audit_log(user_id=user_id, model=model, status_code=502, elapsed_ms=_elapsed_ms(), **_obf_meta())
        return _error(502, "RELAY_UPSTREAM_UNAVAILABLE", "上游服务不可达")

    # 熔断记账：上游 5xx 计失败，2xx 计成功并清零；4xx 是请求问题，
    # 不计入熔断（不把一次写错的请求算成上游故障）。
    if 200 <= upstream.status_code < 300:
        _circuit_breaker(settings).record_success()
    elif upstream.status_code >= 500:
        _circuit_breaker(settings).record_failure(time.monotonic())

    usage = None
    upstream_request_id = None
    for header_name in ("x-request-id", "x-marguerite-request-id"):
        candidate_id = (upstream.headers.get(header_name) or "").strip()
        if 0 < len(candidate_id) <= _USAGE_CONTEXT_REQUEST_ID_MAX:
            upstream_request_id = candidate_id
            break
    try:
        upstream_json = upstream.json()
        if isinstance(upstream_json, dict):
            if upstream_request_id is None and isinstance(upstream_json.get("id"), str):
                candidate_id = upstream_json["id"].strip()
                if 0 < len(candidate_id) <= _USAGE_CONTEXT_REQUEST_ID_MAX:
                    upstream_request_id = candidate_id
            if isinstance(upstream_json.get("usage"), dict):
                usage = upstream_json["usage"]
    except ValueError:
        usage = None
    # ── P3 结算：响应后按上游 usage 实际结算 ──
    # 失败请求 0 扣：上游报错且无 usage 时不调 consume；上游已计费但
    # 我方失败（报错体里带 usage）时按 usage 结算一次，不重复扣。
    # 结算绝不让用户响应失败：record_usage_hook 内部已兜底，返回的
    # record 只用于审计与 billing 响应头。
    billing: dict | None = None
    record = None
    if metering is not None:
        if not usage_event.get("request_id") and upstream_request_id:
            # 没有受信内部关联时，上游响应 id 也可作为重放键；但上游重试
            # 可能换 id，跨重试稳定的 request/run 关联仍须由执行端签名提供。
            usage_event["request_id"] = upstream_request_id
            correlation_request_id = upstream_request_id
        record = record_usage_hook(
            user_id=user_id, model=model, usage=usage,
            request_id=correlation_request_id,
            metering=metering, estimated_credits=estimated_credits,
            grace_authorized=grace_authorized, event=usage_event,
        )
        billing = {
            "billed": record["billed"],
            "credits": record["credits"],
            "charged_credits": record["charged_credits"],
            "deferred_credits": record["deferred_credits"],
            "reason": record["reason"],
        }
        # 结算后重读余额：给客户端一个最新的积分余额与提醒；读不到就省略。
        try:
            org_id = metering.org_id_for(user_id)
            balance = metering.read_balance(org_id) if org_id else None
        except Exception:
            balance = None
        if balance is not None:
            remaining_credits = credits_module.credits_for_tokens_remaining(
                max(0, int(balance.get("granted", 0)) - int(balance.get("consumed", 0)))
            )
            billing["balance_credits"] = remaining_credits
            if remaining_credits <= 0:
                billing["reminder"] = "exhausted"
            elif remaining_credits <= credits_module.CREDIT_LOW_BALANCE_REMINDER:
                billing["reminder"] = "low-balance"
        elif precheck_remaining_credits is not None:
            billing["balance_credits"] = precheck_remaining_credits
    _audit_log(
        user_id=user_id, model=model,
        status_code=upstream.status_code, elapsed_ms=_elapsed_ms(), usage=usage,
        credits=(record or {}).get("credits"),
        billed=(str((record or {}).get("billed")) if record else None),
        deferred_credits=(record or {}).get("deferred_credits"),
        **_obf_meta(),
    )
    # 原样透传：状态码与错误体/响应体都不改写；只透传 content-type，不透传
    # 上游其他响应头（避免泄露上游基础设施细节）。结算信息只走响应头
    # X-Marguerite-Billing（积分数字与余额，不含提示词、输出、密钥）。
    media_type = upstream.headers.get("content-type", "application/json")
    headers = (
        {"X-Marguerite-Billing": _billing_header_value(billing)}
        if billing is not None else None
    )
    return Response(
        content=upstream.content,
        status_code=upstream.status_code,
        media_type=media_type,
        headers=headers,
    )
