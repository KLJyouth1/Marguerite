"""模型请求转发（L0/L1 + 默认关闭的 L2/L3）：同源 FastAPI 代发上游聊天接口。

裁决依据：``docs/design/model-forwarding-design-2026-11-30.md``（2026-11-30 修订版）
与 ``model-forwarding/DECISION.md``。本模块只实现低风险转发部分：

- L0 不做任何指纹混淆：不改 TLS、不轮换出口 IP、不碰设备指纹。
- L1 只做最小请求头规范化：上游只收到固定 4 个头
  （``Authorization`` / ``Content-Type`` / ``Accept`` / ``User-Agent:
  Marguerite-Relay/1.0``），客户端原始头一律不转发，也不伪装成浏览器
  或其他客户端。
- L2/L3（2026-11-29 Noah 明确下令实现，推翻 2026-11-30“不做”裁决；
  详见 ``model-forwarding/DECISION.md`` §6、§11）：默认关闭，须显式开启，
  非法配置值回退到 L1（关闭混淆），不以 503 拒绝请求——见
  ``effective_obfuscation``。L2 = 传输层混淆：TLS 档案轮换（TLS 版本与
  密码套件档位，改 ClientHello；不是完整 JA3/JA4 随机化——标准库 ssl
  做不到扩展重排与 GREASE，见 DECISION.md 适用边界）、HTTP/1.1 与
  HTTP/2 切换（需装 ``h2``，否则回退）、出口代理轮换、固定头集的顺序
  轮换、发送时序抖动。L3 = L2 + 转发前 scrub 请求体顶层的设备标识字段
  （默认 ``device_id`` 等 5 个），设备身份不离境。设计稿原文的 L3 是
  “在客户端改浏览器/设备指纹”——那需要桌面客户端代码，且与
  ``activate.html`` 许可绑定设备指纹直接冲突，因此**本模块不实现原文
  L3**，只实现服务端可做的等价收敛：不把设备标识发给上游（见
  DECISION.md §6 适用边界）。L2/L3 开启后仍受同一预算门禁与白名单
  约束；法务复核待做，未部署实测。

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
  消耗的强制执行依赖计量账本接线（见 ``record_usage_hook``），未接线前
  本值只是“预算已批”门禁，不是实时限流——见 DECISION.md 遗留风险。
- ``MARGUERITE_RELAY_TIMEOUT_SECONDS``：上游超时，默认 30。
- ``MARGUERITE_RELAY_MAX_BODY_BYTES``：请求体上限，默认 1_000_000。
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
  ``RELAY_STREAM_UNSUPPORTED``。流式、重试、熔断均不在本批范围。
"""

from __future__ import annotations

import importlib.util
import itertools
import json
import logging
import os
import random
import ssl
import time
import types
from dataclasses import dataclass, field, replace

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
# DECISION.md §6 写清了这一点，不得对外宣称“已实现 JA3 随机化”。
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


def _error(status_code: int, code: str, message: str) -> JSONResponse:
    return JSONResponse(
        status_code=status_code,
        content={"ok": False, "code": code, "error": message},
    )


def require_relay_identity(request: Request) -> dict:
    """读操作鉴权：与 account_api 相同的 current_identity（cookie 或 Bearer）。"""
    try:
        from app.multitenant.api import current_identity
    except Exception as exc:  # 独立测试环境没有仓库包：按未登录处理。
        raise _unauthorized() from exc
    return current_identity(request)


def require_relay_writer(request: Request) -> dict:
    """写操作鉴权：与仓库惯例一致的 writable_identity。

    cookie 会话必须带有效 X-CSRF-Token（multitenant/api.py:219）；
    Bearer 会话不受 CSRF 约束。
    """
    try:
        from app.multitenant.api import writable_identity
    except Exception as exc:  # 独立测试环境没有仓库包：按未登录处理。
        raise _unauthorized() from exc
    return writable_identity(request)


def _unauthorized() -> Exception:
    from fastapi import HTTPException

    return HTTPException(status_code=401, detail="UNAUTHORIZED")


def _audit_log(*, user_id: str, model: str, status_code: int, elapsed_ms: int,
               usage: dict | None = None, obf: str = "off", tls_profile: str = "-",
               egress_index: int = -1, jitter_ms: float = 0.0, scrubbed: int = 0) -> None:
    """只记元数据：绝不记提示词、模型输出、密钥、上游 URL 全文以外的任何内容。

    usage 只取上游响应自带的 usage 字段中的三个整数；上游没给就记
    ``usage_not_reported``，不估算、不补 0。混淆元数据只记档位名与下标：
    ``obf``（off/L2/L3）、``tls``（档案名）、``egress``（代理下标，-1=直连）、
    ``jitter_ms``、``scrubbed``（L3 删掉的字段个数）——代理 URL、密钥、
    请求体一律不出现在这里。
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
    # 注意：本行只含元数据；settings.api_key / 请求体永远不出现在这里。
    logger.info(
        "relay model=%s status=%s elapsed_ms=%s user_id=%s %s %s",
        model, status_code, elapsed_ms, user_id, usage_part, obf_part,
    )


def record_usage_hook(*, user_id: str, model: str, usage: dict | None) -> dict:
    """用量记账钩子（本批：元数据记录，未接计量账本）。

    返回的记录只用于审计日志；**不写** ``mt_quota_balances``、不调
    ``QuotaService.consume``。原因：计量账本按组织 + 周期记账，需要
    调用方组织 id 与周期切分（``multitenant.quota.period_bounds``），
    转发层现在拿不到可信的组织归属；硬写会造假账。接线是明确的后续
    工作（见 DECISION.md 遗留风险 R3），接线前 ``recorded`` 恒为 False，
    不得对外宣称“已扣费/已计入用量”。
    """
    record = {
        "user_id": user_id,
        "model": model,
        "prompt_tokens": (usage or {}).get("prompt_tokens"),
        "completion_tokens": (usage or {}).get("completion_tokens"),
        "total_tokens": (usage or {}).get("total_tokens"),
        "recorded": False,
        "reason": "metering-not-wired",
    }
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
# 适用边界（见 DECISION.md §6，如实写明，不得夸大）：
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
    """
    settings = RelaySettings.from_env()
    effective_level, config_error = settings.effective_obfuscation()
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
        _audit_log(user_id=user_id, model=model, status_code=502, elapsed_ms=_elapsed_ms(), **_obf_meta())
        return _error(502, "RELAY_UPSTREAM_UNAVAILABLE", "上游服务超时")
    except httpx.TransportError:
        _audit_log(user_id=user_id, model=model, status_code=502, elapsed_ms=_elapsed_ms(), **_obf_meta())
        return _error(502, "RELAY_UPSTREAM_UNAVAILABLE", "上游服务不可达")

    usage = None
    try:
        upstream_json = upstream.json()
        if isinstance(upstream_json, dict) and isinstance(upstream_json.get("usage"), dict):
            usage = upstream_json["usage"]
    except ValueError:
        usage = None
    record_usage_hook(user_id=user_id, model=model, usage=usage)
    _audit_log(
        user_id=user_id, model=model,
        status_code=upstream.status_code, elapsed_ms=_elapsed_ms(), usage=usage,
        **_obf_meta(),
    )
    # 原样透传：状态码与错误体/响应体都不改写；只透传 content-type，不透传
    # 上游其他响应头（避免泄露上游基础设施细节）。
    media_type = upstream.headers.get("content-type", "application/json")
    return Response(
        content=upstream.content,
        status_code=upstream.status_code,
        media_type=media_type,
    )
