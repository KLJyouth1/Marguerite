from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import json
import logging
import os
import re
import sqlite3
import threading
import time
from pathlib import Path
from typing import Literal

from fastapi import Depends, FastAPI, File, Form, HTTPException, Query, Request, UploadFile
from fastapi.exceptions import RequestValidationError
from fastapi.responses import FileResponse, HTMLResponse, JSONResponse, RedirectResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, ConfigDict, Field, ValidationError, field_validator, model_validator

from . import buyer_identity
from .asset_auth import READ, asset_allowed, authorize_asset, credential_features
from .auth import (
    ensure_owner, front_account_allows_admin, log_admin_surface_denied,
    lookup_admin_identity, require_admin, require_roles,
)
from .envfile import read_env, update_env
from .audit import write_asset_access_audit, write_audit
from .billing.admin_api import router as billing_admin_router
from .config import ROOT, Settings, mail_status
from .db import connect
from .errors import ApiError
from .deploy_api import router as deploy_router
from .github_app_api import router as github_router
from .ops_api import router as ops_router
from .security_console_api import router as security_console_router
from .extended import router as extended_router
from .extended import PaymentInput, _validate_payment_save
from .multitenant.wechat_pay import config_status as wechat_config_status
from .governance.router import router as governance_router
from .governance.router import user_router as governance_user_router
from .guardian.router import router as guardian_router
from .superbrain.router import router as superbrain_router
from .superbrain.router import version_router as superbrain_version_router
from .superbrain.models_api import router as superbrain_models_router
from .superbrain.alerts_api import router as superbrain_alerts_router
from .superbrain.defense_api import router as superbrain_defense_router, set_engine as set_superbrain_defense_engine
from .superbrain.defense import DefenseConfig, DefenseEngine
from .superbrain.evidence_api import create_evidence_router
from .superbrain.tracing import RequestTracingMiddleware
from .guardian.audit import AuditLog
from .license_api import router as license_router
from .site_info import router as site_info_router
from .superbrain.router import router as superbrain_router
from .superbrain.router import version_router as superbrain_version_router
from .superbrain.capabilities_api import router as superbrain_console_router
from .superbrain.models_api import router as superbrain_models_router
from .superbrain.alerts_api import router as superbrain_alerts_router
from .superbrain.defense_api import router as superbrain_defense_router, set_engine as set_superbrain_defense_engine
from .superbrain.defense import DefenseConfig, DefenseEngine
from .superbrain.evidence_api import create_evidence_router
from .superbrain.tracing import RequestTracingMiddleware
from .guardian.audit import AuditLog
from .superbrain.watchdog import HealthTimeline, Watchdog, default_probes
from .superbrain.maintenance import backup_policy_summary
from .multitenant.db import Database
from .multitenant.wechat_pay import config_status as wechat_config_status
from .security import BundleError, MAX_UPLOAD_BYTES, CHUNK_BYTES, scan_bundle, sha256_file, validate_original_filename
from .site_migrate import REQUIRED_TABLES as SITE_REQUIRED_TABLES, assert_site_schema, migrate_site_schema
from .sqlcompat import table_names
from .storage import campaign_dict, export_campaigns, export_license_tiers, tier_dict
from .tier_public import public_tiers

TZ_UTC_8 = timezone(timedelta(hours=8))
SHANGHAI_TIME = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?\+08:00$")
ID_PATTERN = r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$"

# HARDCODED-CONSTANTS
# 网关库连接忙等上限（毫秒）。
GATEWAY_BUSY_TIMEOUT_MS = 30_000
# 超脑探针后台轮的间隔（秒）；只在 SUPERBRAIN_WATCHDOG_ENABLED=1 的部署里生效。
SUPERBRAIN_WATCHDOG_INTERVAL_SECONDS = 60


def _env_flag(name: str, *, default: bool = False) -> bool:
    """读布尔环境变量：未设置/空值取默认；0/false/no/off 为假，其余为真。"""
    raw = os.environ.get(name)
    if raw is None or not raw.strip():
        return default
    return raw.strip().lower() not in {"0", "false", "no", "off"}


def _start_superbrain_watchdog(watchdog) -> None:
    """启动超脑探针后台轮（daemon）：每 60s 跑一次，单轮异常只记日志、绝不退出。

    只在 ``SUPERBRAIN_WATCHDOG_ENABLED=1`` 时调用；测试/开发默认不起线程。
    """

    def _loop() -> None:
        while True:
            try:
                watchdog.run_once()
            except Exception as exc:  # noqa: BLE001 - 探针循环必须活到进程退出
                logging.error("超脑探针轮次失败：%s", exc, exc_info=True)
            time.sleep(SUPERBRAIN_WATCHDOG_INTERVAL_SECONDS)

    threading.Thread(target=_loop, daemon=True, name="superbrain-watchdog").start()


def now_shanghai() -> str:
    return datetime.now(TZ_UTC_8).isoformat(timespec="seconds")


def parse_shanghai_time(value: str) -> datetime:
    if not isinstance(value, str) or not SHANGHAI_TIME.fullmatch(value):
        raise ValueError("时间必须为 ISO8601、精确到秒并显式使用 +08:00")
    try:
        return datetime.fromisoformat(value)
    except ValueError as exc:
        raise ValueError("不是真实存在的日历时间") from exc


class PaymentConfigInput(BaseModel):
    """支付渠道预留配置：密钥写入本机 .env，只在保存时接受、读取时脱敏。"""
    model_config = ConfigDict(str_strip_whitespace=True)
    updates: dict[str, str] = Field(default_factory=dict)


class CampaignInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    id: str = Field(pattern=ID_PATTERN)
    title: str = Field(min_length=1, max_length=200)
    start: str
    end: str
    page: str | None = Field(default=None, max_length=300)
    visible_pages: list[str] | None = None
    scope: Literal["individual", "organization", "all"]
    note: str = Field(default="", max_length=1000)
    # 官网活动位（2026-11-14）：描述、CTA、折扣全部由后台写入 campaigns 表。
    description: str = Field(default="", max_length=1000)
    cta_label: str = Field(default="", max_length=40)
    cta_url: str = Field(default="", max_length=500)
    discount_percent: int = Field(default=0, ge=0, le=100)
    discount_code: str = Field(default="", max_length=40)
    discount_note: str = Field(default="", max_length=200)

    @field_validator("cta_url")
    @classmethod
    def validate_cta_url(cls, value: str) -> str:
        if not value or value.startswith("/") or value.startswith(("https://", "http://")):
            return value
        raise ValueError("CTA 链接必须是站内路径（/ 开头）或 http(s) 链接")

    @field_validator("start", "end")
    @classmethod
    def validate_time(cls, value: str) -> str:
        parse_shanghai_time(value)
        return value

    @model_validator(mode="after")
    def validate_campaign(self):
        if parse_shanghai_time(self.end) <= parse_shanghai_time(self.start):
            raise ValueError("必须满足 end > start")
        pages = self.visible_pages if self.visible_pages is not None else ([self.page] if self.page else [])
        if not pages:
            raise ValueError("visible_pages 至少包含一个页面")
        for page in pages:
            if not isinstance(page, str) or not page.startswith("/") or ".." in page or "\x00" in page:
                raise ValueError("页面必须为站内绝对路径")
        self.visible_pages = list(dict.fromkeys(pages))
        self.page = self.visible_pages[0]
        return self


class AssetMetadata(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    id: str = Field(pattern=ID_PATTERN)
    kind: str = Field(min_length=1, max_length=80)
    license: str = Field(min_length=1, max_length=80)
    min_kernel: str = Field(min_length=1, max_length=40)
    name: str = Field(min_length=1, max_length=200)
    version: str = Field(min_length=1, max_length=40)
    description: str = Field(default="", max_length=4000)
    visibility: Literal["public", "private", "organization"] = "public"

    @field_validator("id")
    @classmethod
    def validate_id(cls, value: str) -> str:
        if ".." in value or "/" in value or "\\" in value:
            raise ValueError("资产 id 不能含路径")
        return value


class ReviewInput(BaseModel):
    status: Literal["approved", "rejected"]
    note: str = Field(default="", max_length=1000)


class AssetVisibilityInput(BaseModel):
    visibility: Literal["public", "private", "organization"]


def asset_dict(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"], "kind": row["kind"], "license": row["license"],
        "min_kernel": row["min_kernel"], "name": row["name"], "version": row["version"],
        "description": row["description"], "filename": row["original_filename"], "visibility": row["visibility"],
        "size": row["size"], "sha256": row["sha256"], "status": row["status"],
        "review_note": row["review_note"], "reviewed_at": row["reviewed_at"],
        "created_at": row["created_at"], "download_url": f"/api/assets/{row['id']}/download",
    }


def _allowed_pages(settings: Settings) -> set[str]:
    try:
        value = json.loads(settings.page_whitelist_file.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise ApiError(500, "PAGE_WHITELIST_UNAVAILABLE", "页面白名单不可读取") from exc
    if not isinstance(value, list) or any(not isinstance(item, str) for item in value):
        raise ApiError(500, "PAGE_WHITELIST_INVALID", "页面白名单必须是字符串数组")
    return set(value)


def _audit(connection: sqlite3.Connection, request: Request, action: str, target: str, result: str, detail: dict) -> None:
    write_audit(connection, request, action, target, result, detail)


def _save_campaign(connection: sqlite3.Connection, payload: CampaignInput, settings: Settings, request: Request, update: bool = False):
    values = (
        payload.title, payload.start, payload.end,
        json.dumps(payload.visible_pages, ensure_ascii=False), payload.scope, payload.note,
        payload.description, payload.cta_label, payload.cta_url,
        payload.discount_percent, payload.discount_code, payload.discount_note,
    )
    columns = ("title=?, start=?, end=?, visible_pages_json=?, scope=?, note=?, "
               "description=?, cta_label=?, cta_url=?, discount_percent=?, discount_code=?, discount_note=?")
    if update:
        cursor = connection.execute(
            f"UPDATE campaigns SET {columns} WHERE id=?",
            (*values, payload.id),
        )
        if cursor.rowcount == 0:
            raise ApiError(404, "CAMPAIGN_NOT_FOUND", "活动不存在")
    else:
        connection.execute(
            "INSERT INTO campaigns (id, title, start, end, visible_pages_json, scope, note, "
            "description, cta_label, cta_url, discount_percent, discount_code, discount_note, created_at) "
            "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (payload.id, *values, now_shanghai()),
        )
    _audit(connection, request, "campaign.update" if update else "campaign.create", payload.id, "updated" if update else "created", {"visible_pages": payload.visible_pages, "scope": payload.scope, "discount_percent": payload.discount_percent, "has_cta": bool(payload.cta_label and payload.cta_url)})
    connection.commit()
    export_campaigns(connection, settings.campaigns_json_file)


def _run_startup_migrations(settings: Settings, gateway_database: Database) -> None:
    """一次启动内完成站点表 + ``mt_*`` + ``gw_*`` + ``market_*`` 的幂等迁移。

    站点表（21 张）过去只能靠 ``server/scripts/migrate.py`` 手动建立，新库首启
    必然撞上 ``no such table``。现在并入启动路径；``MARGUERITE_AUTO_MIGRATE=false``
    可显式关闭（保留「健康检查不建库」的旧语义，供运维自行管理库结构）。

    站点层与市场层支持 SQLite 与 MySQL（MySQL 上每条语句经
    ``app.multitenant.db.Connection`` 翻译，见 ``app/sqlcompat.py``）。
    只有 PostgreSQL 仍只迁移多租户层与网关层，并用 warning 明确告知缺口 ——
    静默跳过会让「站点 API 全 500」长期无人发现。
    """
    if settings.database_url.startswith(("postgresql://", "postgres://")):
        logging.warning(
            "站点层/市场层未迁移：DATABASE_URL 是 PostgreSQL（站点层只支持 "
            "SQLite 与 MySQL）。多租户层与网关层继续迁移。"
        )
        gateway_database.migrate()
        from .commerce import migrate_storefront
        from .gateway import migrate_gateway

        migrate_gateway(gateway_database)
        migrate_storefront(gateway_database)
        return
    with closing(connect(settings.database_url)) as connection:
        # MySQL 上 "BEGIN IMMEDIATE" 由 Connection.execute 翻译成
        # START TRANSACTION；SQLite 上仍是原语义。
        connection.execute("BEGIN IMMEDIATE")
        try:
            migrate_site_schema(connection)
            assert_site_schema(connection)
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    gateway_database.migrate()
    from .commerce import migrate_storefront
    from .gateway import migrate_gateway
    from .official_mcp import migrate as migrate_official_mcp
    from .stock_research import migrate as migrate_stock_research

    migrate_gateway(gateway_database)
    migrate_storefront(gateway_database)
    migrate_official_mcp(gateway_database)
    migrate_stock_research(gateway_database)
    from .marketplace import migrate_marketplace
    from .ecosystem import migrate_ecosystem

    with closing(connect(settings.database_url)) as connection:
        migrate_marketplace(connection)
        migrate_ecosystem(connection)
        # 买家身份映射表（P0-1）：站点账号 / 桌面授权 / 市场订单以规范化邮箱关联，
        # 只建表不迁移数据；历史行在首次被引用时 lazy 回填。
        buyer_identity.ensure_schema(connection)
        connection.commit()


def _mcp_claim_cipher():
    """延迟读取 MCP_CLAIM_SECRET：未配置时申请页仍可当场显示一次 Key。"""
    from .official_mcp.claims import cipher_from_env

    return cipher_from_env()


def _mcp_email_sender():
    """复用站点 SMTP；sandbox 不伪装成已真实投递。"""
    from .config import mail_settings
    from .multitenant.auth import _open_smtp
    from email.message import EmailMessage

    settings = mail_settings()
    if settings.get("mode") != "smtp":
        raise RuntimeError("MCP_EMAIL_SMTP_NOT_CONFIGURED")
    smtp_settings = settings.get("smtp") or settings

    class _Sender:
        def send(self, *, to_email: str, subject: str, text: str, html: str | None = None):
            message = EmailMessage()
            message["Subject"] = subject
            message["From"] = smtp_settings["from_address"]
            message["To"] = to_email
            message.set_content(text)
            if html:
                message.add_alternative(html, subtype="html")
            with _open_smtp(smtp_settings) as smtp:
                if smtp_settings.get("starttls"):
                    smtp.starttls()
                if smtp_settings.get("username"):
                    smtp.login(smtp_settings["username"], smtp_settings.get("password", ""))
                smtp.send_message(message)
            return {"accepted": True}

    return _Sender()


def create_app() -> FastAPI:
    settings = Settings()
    auto_migrate = os.environ.get("MARGUERITE_AUTO_MIGRATE", "true").strip().lower() != "false"
    gateway_database = Database(settings.database_url, busy_timeout_ms=GATEWAY_BUSY_TIMEOUT_MS)
    if auto_migrate:
        _run_startup_migrations(settings, gateway_database)
    # ensure_owner 直接写 admin_users，必须在建表之后执行，否则新库首启必炸。
    # 库不可用时不能连带启动失败：健康检查应如实返回 503，而不是整个进程起不来。
    try:
        ensure_owner(settings)
    except sqlite3.OperationalError as exc:
        logging.error(
            "管理员账号初始化跳过：数据库不可用（%s）；/api/health 将返回 503，恢复后请重启服务",
            exc,
        )
    app = FastAPI(title="Marguerite Site API", version=settings.version, docs_url=None, redoc_url=None, openapi_url=None)

    # 超脑 Phase 1（A1/A2/A3/A7）：运行时状态挂在 app.state.superbrain 上；
    # 各接口读不到它时如实返回“未接通”，不编造状态。
    # 配置来自环境变量（只读名、不读值；无密钥值）：
    #   SUPERBRAIN_BASE_URL（默认 http://127.0.0.1:18800）
    #   SUPERBRAIN_SMTP_HOST / SUPERBRAIN_SMTP_PORT（空 = SMTP 未配置）
    #   SUPERBRAIN_CERT_PATH（Let's Encrypt 证书 PEM 路径，空 = 未配置）
    #   SUPERBRAIN_SYSTEMD_UNIT（默认 marguerite）
    #   SUPERBRAIN_MANIFEST_PATH（构建清单路径，空 = 完整性检查未接线）
    #   SUPERBRAIN_TEMP_DIRS（逗号分隔的临时目录白名单，覆盖 maintenance.DEFAULT_TEMP_DIRS）
    _superbrain_timeline = HealthTimeline()
    _superbrain_watchdog = Watchdog(
        default_probes(
            base_url=os.environ.get("SUPERBRAIN_BASE_URL", "http://127.0.0.1:18800"),
            smtp_host=os.environ.get("SUPERBRAIN_SMTP_HOST", ""),
            smtp_port=int(os.environ.get("SUPERBRAIN_SMTP_PORT", "25") or 25),
            cert_path=os.environ.get("SUPERBRAIN_CERT_PATH", ""),
            unit=os.environ.get("SUPERBRAIN_SYSTEMD_UNIT", "marguerite"),
        ),
        timeline=_superbrain_timeline,
    )
    app.state.superbrain = {
        "timeline": _superbrain_timeline,
        "watchdog": _superbrain_watchdog,
        "maintenance": {"backup_policy": backup_policy_summary()},
        "manifest_path": os.environ.get("SUPERBRAIN_MANIFEST_PATH", ""),
        "root": ROOT,  # 仓库根（config.py 的 ROOT），供完整性比对与 /api/version 读 VERSION
    }

    # 超脑 A5 追踪：请求 ID 贯穿（Nginx $request_id 透传，缺失时生成）；
    # 错误 ≥400 全采样，成功默认 5% 采样；不记请求头/请求体。
    app.add_middleware(RequestTracingMiddleware, success_rate=0.05)
    if _env_flag("SUPERBRAIN_WATCHDOG_ENABLED", default=False):
        # 探针定时轮（60s）只在显式开启时启动：测试与本地开发会反复 create_app()，
        # 无条件起线程会把每个测试进程都变成探针风暴。生产在 /etc/marguerite-site.env
        # 设 SUPERBRAIN_WATCHDOG_ENABLED=1 才有后台告警；只读接口仍可按请求 run_once。
        _start_superbrain_watchdog(_superbrain_watchdog)
    app.state.settings = settings
    app.state.gateway_db = gateway_database if auto_migrate else None
    # 启动自检（2026-11-14）：邮件配置错误必须在启动日志里可见，
    # 不能让「注册成功但验证邮件永远不到」成为静默故障。
    app.state.mail_status = mail_status()
    _mail = app.state.mail_status
    if not _mail["mode_valid"] or (_mail["mode"] == "smtp" and not _mail["ready"]):
        logging.error("邮件配置不可用：%s", _mail["detail"])
    elif not _mail["delivers_mail"]:
        logging.warning("邮件未真实投递：%s", _mail["detail"])
    # 启动自检（2026-12-08，P0-4）：网关密钥库未配置时，vault 渠道密钥与
    # GitHub App 凭据在 seal() 里抛 500；必须在启动日志里可见，不能等到
    # 第一次保存才暴露。口径与 app/gateway/secrets.py 的 vault_ready()
    # 一致（至少 16 字符）；只记日志、不阻止启动（健康检查仍可报状态）。
    if len(os.environ.get("GW_SECRET_KEY", "").strip()) < 16:
        logging.error(
            "网关密钥库未启用：GW_SECRET_KEY 未配置或短于 16 字符；"
            "vault 渠道密钥与 GitHub App 凭据无法加密保存，相关保存会失败，"
            "请在 server/.env 配置 GW_SECRET_KEY 后重启服务"
        )
    if settings.admin_token:
        logging.warning(
            "ADMIN_TOKEN 已启用：它只作为服务端/CLI 管理 API 的兼容令牌，"
            "不能打开 /admin、/eco-admin 等控制台页面；生产环境建议留空并只用管理员两因子登录。"
        )

    # 超脑 Phase 1（A1/A2/A3/A7）：运行时状态挂在 app.state.superbrain 上；
    # 各接口读不到它时如实返回“未接通”，不编造状态。
    # 配置来自环境变量（只读名、不读值；无密钥值）：
    #   SUPERBRAIN_BASE_URL（默认 http://127.0.0.1:18800）
    #   SUPERBRAIN_SMTP_HOST / SUPERBRAIN_SMTP_PORT（空 = SMTP 未配置）
    #   SUPERBRAIN_CERT_PATH（Let's Encrypt 证书 PEM 路径，空 = 未配置）
    #   SUPERBRAIN_SYSTEMD_UNIT（默认 marguerite）
    #   SUPERBRAIN_MANIFEST_PATH（构建清单路径，空 = 完整性检查未接线）
    #   SUPERBRAIN_TEMP_DIRS（逗号分隔的临时目录白名单，覆盖 maintenance.DEFAULT_TEMP_DIRS）
    from .superbrain.watchdog import HealthTimeline, Watchdog, default_probes
    from .superbrain.maintenance import backup_policy_summary

    _superbrain_timeline = HealthTimeline()
    _superbrain_watchdog = Watchdog(
        default_probes(
            base_url=os.environ.get("SUPERBRAIN_BASE_URL", "http://127.0.0.1:18800"),
            smtp_host=os.environ.get("SUPERBRAIN_SMTP_HOST", ""),
            smtp_port=int(os.environ.get("SUPERBRAIN_SMTP_PORT", "25") or 25),
            cert_path=os.environ.get("SUPERBRAIN_CERT_PATH", ""),
            unit=os.environ.get("SUPERBRAIN_SYSTEMD_UNIT", "marguerite"),
        ),
        timeline=_superbrain_timeline,
    )
    app.state.superbrain = {
        "timeline": _superbrain_timeline,
        "watchdog": _superbrain_watchdog,
        "maintenance": {"backup_policy": backup_policy_summary()},
        "manifest_path": os.environ.get("SUPERBRAIN_MANIFEST_PATH", ""),
        "root": ROOT,  # 仓库根（config.py 的 ROOT），供完整性比对与 /api/version 读 VERSION
    }

    # 超脑 A5 追踪：请求 ID 贯穿（Nginx $request_id 透传，缺失时生成）；
    # 错误 ≥400 全采样，成功默认 5% 采样；不记请求头/请求体。
    app.add_middleware(RequestTracingMiddleware, success_rate=0.05)

    @app.exception_handler(ApiError)
    async def api_error_handler(request: Request, exc: ApiError):
        # /v1 面遵循 OpenAI 错误结构，便于兼容客户端读取原因码；其余接口保持后台统一结构。
        if request.url.path.startswith("/v1/"):
            return JSONResponse(
                status_code=exc.status_code,
                content={"error": {"message": exc.message, "type": "invalid_request_error", "code": exc.code}},
            )
        return JSONResponse(status_code=exc.status_code, content={"ok": False, "code": exc.code, "error": exc.message})

    @app.exception_handler(RequestValidationError)
    async def validation_error_handler(_: Request, __: RequestValidationError):
        return JSONResponse(status_code=422, content={"ok": False, "code": "VALIDATION_ERROR", "error": "请求字段或语义校验失败"})

    @app.exception_handler(HTTPException)
    async def http_error_handler(_: Request, exc: HTTPException):
        return JSONResponse(status_code=exc.status_code, content={"ok": False, "code": "HTTP_ERROR", "error": str(exc.detail)})

    @app.get("/api/site/links")
    def site_links():
        """官网与服务端同源部署时，由后端声明可用的控制台入口。

        静态站（GitHub Pages）访问本接口会得到 404，前端据此保持入口隐藏，
        不在没有后端的站点上渲染一个必然 404 的链接。
        """
        return {
            "account_console": "/account/",
            "admin_console": "/admin/",
            "health": "/api/health",
            "version": settings.version,
        }

    @app.get("/api/health")
    def health():
        body = {"status": "ok", "version": settings.version, "db": "ok", "time": now_shanghai(),
                "mail": mail_status()}
        try:
            with closing(connect(settings.database_url)) as connection:
                connection.execute("SELECT 1").fetchone()
                # SELECT 1 只能证明能连上库，不能证明站点/会话 API 可用。
                # auto_migrate=false 或手工迁移残缺时，缺关键表必须 503。
                is_postgres = settings.database_url.startswith(("postgresql://", "postgres://"))
                # PG 启动路径明确不迁移站点/市场表，不能把 SQLite/MySQL 的
                # 站点必需表套到 PG 上，否则标准 PG 部署会永久 503。
                required = set() if is_postgres else set(SITE_REQUIRED_TABLES)
                if settings.multitenant_enabled or is_postgres:
                    # PG 的多租户层在启动时实际迁移；其它方言仅在功能启用时要求。
                    required.update({
                        "mt_users", "mt_orgs", "mt_memberships", "mt_sessions",
                        "mt_orders", "mt_entitlements",
                    })
                present = table_names(connection)
                if not present:
                    raise sqlite3.OperationalError("无法读取数据库表清单")
                missing = sorted(required - present)
                if missing:
                    body["status"] = "error"
                    body["db"] = "schema_incomplete"
                    body["missing_tables"] = missing
                    return JSONResponse(status_code=503, content=body)
        except (OSError, sqlite3.Error, ValueError):
            body["status"] = "error"
            body["db"] = "unavailable"
            return JSONResponse(status_code=503, content=body)
        return body

    @app.get("/api/session")
    def public_session(request: Request):
        """官网顶栏用的公开会话探测：未登录返回匿名态，不返回 401。"""
        if not settings.multitenant_enabled:
            return {"authenticated": False, "auth": "anonymous", "auth_source": "",
                    "user": None, "memberships": [], "reason": "multitenant_disabled"}
        from .multitenant.api import session_snapshot

        return session_snapshot(request)

    # ---------------- 支付渠道配置（预留接口填写框） ----------------
    PAYMENT_CHANNELS = {
        "wechat": ("WECHAT_MCHID", "WECHAT_APPID", "WECHAT_APIV3_KEY",
                   "WECHAT_CERT_PATH", "WECHAT_CERT_SERIAL", "WECHAT_NOTIFY_URL",
                   "WECHAT_PLATFORM_CERT_PATH"),  # 补齐证书路径（平台证书可选，不计入 ready）
        "alipay": ("ALIPAY_APPID", "ALIPAY_PRIVATE_KEY_PATH", "ALIPAY_NOTIFY_URL"),
        "hyperswitch": ("HYPERSWITCH_BASE_URL", "HYPERSWITCH_KEY"),
    }

    # /api/admin/payment-config 的 env 键 → extended.py PaymentInput 字段
    #（POST 保存前复用 extended.py 的校验规则时用）。
    _PAYMENT_ENV_TO_INPUT = {
        "WECHAT_MCHID": "mchid", "WECHAT_APPID": "appid", "WECHAT_APIV3_KEY": "api_v3_key",
        "WECHAT_CERT_PATH": "cert_path", "WECHAT_PLATFORM_CERT_PATH": "platform_cert_path",
        "WECHAT_CERT_SERIAL": "cert_serial", "WECHAT_NOTIFY_URL": "notify_url",
    }

    @app.get("/api/admin/payment-config")
    def payment_config_status(_: dict = Depends(require_admin)):
        current = read_env()
        channels = {}
        for channel, keys in PAYMENT_CHANNELS.items():
            entries = {}
            for key in keys:
                value = current.get(key, "")
                entries[key] = {"configured": bool(value), "masked": (value[:4] + "…" + value[-2:]) if len(value) > 8 else ("已填写" if value else "")}
            if channel == "wechat":
                # ready 口径与 extended.py 的 GET /api/admin/payment 一致：
                # 用 wechat_pay.config_status() 判定（6 项齐全且校验通过才算配好），
                # 并回显 missing/issues（只含字段名与原因，不含密钥值）。
                _wechat = wechat_config_status()
                channels[channel] = {"ready": bool(_wechat["configured"]), "fields": entries,
                                     "missing": _wechat["missing"], "issues": _wechat["issues"]}
            else:
                channels[channel] = {"ready": all(bool(current.get(key)) for key in keys), "fields": entries}
        return {"channels": channels, "note": "密钥只写入本机 .env，绝不回传明文；保存后须重启服务生效。"}

    @app.post("/api/admin/payment-config")
    def payment_config_save(
        payload: PaymentConfigInput,
        request: Request,
        _: dict = Depends(require_roles("owner")),
    ):
        allowed = {key for keys in PAYMENT_CHANNELS.values() for key in keys}
        updates = {key: value for key, value in payload.updates.items() if key in allowed and value}
        # 保存前复用 extended.py 的校验规则（AppID wx 格式、商户号纯数字、
        # APIv3 密钥 32 字节、notify_url https、证书路径文件存在）；
        # 空字段在上面已被丢弃（不覆盖旧值），只校验本次提交的非空字段。
        _payment_mapped = {}
        for _key, _value in updates.items():
            _field = _PAYMENT_ENV_TO_INPUT.get(_key)
            if _field:
                _payment_mapped[_field] = _value
        _validate_payment_save(PaymentInput(**_payment_mapped))
        if not updates:
            raise ApiError(422, "PAYMENT_CONFIG_EMPTY", "没有可写入的支付配置字段")
        update_env(updates)
        logging.info("支付渠道配置已更新：keys=%s", sorted(updates.keys()))
        with closing(connect(settings.database_url)) as connection:
            write_audit(
                connection, request, "payment_config.update", "payment-config",
                "success", {"updated_keys": sorted(updates.keys())},
                object_type="payment_config",
            )
            connection.commit()
        return {"updated_keys": sorted(updates.keys()), "restart_required": True}

    @app.get("/api/campaigns")
    def campaigns(at: str | None = None, page: str = "/index.html", scope: Literal["individual", "organization", "all"] = "all"):
        moment = at or now_shanghai()
        try:
            parse_shanghai_time(moment)
        except ValueError as exc:
            raise ApiError(422, "VALIDATION_ERROR", str(exc)) from exc
        sql = "SELECT * FROM campaigns WHERE start <= ? AND end >= ?"
        params: list[object] = [moment, moment]
        if scope != "all":
            sql += " AND scope IN (?, 'all')"
            params.append(scope)
        sql += " ORDER BY start DESC, id"
        with closing(connect(settings.database_url)) as connection:
            rows = connection.execute(sql, params).fetchall()
        return [campaign_dict(row) for row in rows if page in json.loads(row["visible_pages_json"])]

    @app.get("/api/license-tiers")
    def license_tiers():
        with closing(connect(settings.database_url)) as connection:
            return public_tiers(connection)

    @app.get("/api/assets")
    def assets(
        request: Request,
        kind: str | None = None, license: str | None = None, min_kernel: str | None = None,
        visibility: Literal["public", "private", "organization"] | None = None,
        page: int = Query(default=1, ge=1), page_size: int = Query(default=20, ge=1, le=100),
    ):
        clauses = ["status = 'approved'"]
        params: list[object] = []
        for column, value in (("kind", kind), ("license", license), ("min_kernel", min_kernel)):
            if value is not None:
                clauses.append(f"{column} = ?")
                params.append(value)
        try:
            if visibility is None:
                features = credential_features(request, settings, optional=True)
                tier_visibility = getattr(request.state, "asset_visibility", ["public"])
                allowed = [
                    item for item in ("public", "private", "organization")
                    if item in tier_visibility and asset_allowed(features, item, "read")
                ]
                clauses.append("visibility IN (" + ",".join("?" for _ in allowed) + ")")
                params.extend(allowed)
            else:
                authorize_asset(request, settings, visibility, "read")
                clauses.append("visibility = ?")
                params.append(visibility)
        except ApiError as exc:
            if visibility in {"private", "organization"}:
                write_asset_access_audit(settings, request, visibility, "list", exc.code)
            raise
        sql = (
            "SELECT * FROM assets WHERE " + " AND ".join(clauses)
            + " ORDER BY created_at DESC, id LIMIT ? OFFSET ?"
        )
        params.extend((page_size, (page - 1) * page_size))
        with closing(connect(settings.database_url)) as connection:
            rows = connection.execute(sql, params).fetchall()
        if visibility in {"private", "organization"} or (visibility is None and READ in features):
            write_asset_access_audit(settings, request, visibility or "all", "list", "allowed")
        return [asset_dict(row) for row in rows]

    @app.get("/api/assets/{asset_id}")
    def asset_detail(asset_id: str, request: Request):
        with closing(connect(settings.database_url)) as connection:
            row = connection.execute("SELECT * FROM assets WHERE id=? AND status='approved'", (asset_id,)).fetchone()
        if row is None:
            raise ApiError(404, "ASSET_NOT_FOUND", "资产不存在或未通过审核")
        if row["visibility"] == "public":
            return asset_dict(row)
        try:
            authorize_asset(request, settings, row["visibility"], "read")
        except ApiError as exc:
            write_asset_access_audit(settings, request, asset_id, "read", exc.code)
            raise
        write_asset_access_audit(settings, request, asset_id, "read", "allowed")
        return asset_dict(row)

    @app.get("/api/assets/{asset_id}/download")
    def asset_download(asset_id: str, request: Request):
        with closing(connect(settings.database_url)) as connection:
            row = connection.execute("SELECT * FROM assets WHERE id=? AND status='approved'", (asset_id,)).fetchone()
        if row is None:
            raise ApiError(404, "ASSET_NOT_FOUND", "资产不存在或未通过审核")
        private = row["visibility"] != "public"
        try:
            authorize_asset(request, settings, row["visibility"], "download")
            path = (settings.upload_dir / row["stored_filename"]).resolve()
            upload_root = settings.upload_dir.resolve()
            if upload_root != path and upload_root not in path.parents:
                raise ApiError(409, "ASSET_PATH_INVALID", "资产存储路径异常")
            try:
                _, digest = sha256_file(path)
            except OSError as exc:
                raise ApiError(409, "ASSET_FILE_UNAVAILABLE", "资产文件不可读取") from exc
            if not hmac.compare_digest(digest, row["sha256"]):
                raise ApiError(409, "ASSET_HASH_MISMATCH", "磁盘文件 SHA256 与数据库记录不一致")
        except ApiError as exc:
            if private:
                write_asset_access_audit(settings, request, asset_id, "download", exc.code)
            raise
        client_host = request.client.host if request.client else ""
        user_agent = request.headers.get("user-agent", "")
        ip_hash = hashlib.sha256((settings.privacy_salt + client_host).encode("utf-8")).hexdigest()
        ua_hash = hashlib.sha256((settings.privacy_salt + user_agent).encode("utf-8")).hexdigest()
        with closing(connect(settings.database_url)) as connection:
            connection.execute(
                "INSERT INTO downloads (asset_id, at, ip_hash, ua_hash) VALUES (?, ?, ?, ?)",
                (asset_id, now_shanghai(), ip_hash, ua_hash),
            )
            connection.commit()
        if private:
            write_asset_access_audit(settings, request, asset_id, "download", "allowed")
        return FileResponse(
            path, media_type="application/zip", filename=row["original_filename"],
            content_disposition_type="attachment",
            headers={"X-Content-SHA256": digest, "X-Content-Type-Options": "nosniff"},
        )

    @app.post("/api/admin/assets", status_code=201)
    async def upload_asset(request: Request, metadata: str = Form(...), file: UploadFile = File(...), _: dict = Depends(require_roles("owner", "operator"))):
        try:
            meta = AssetMetadata.model_validate(json.loads(metadata))
            suffix = validate_original_filename(file.filename or "")
        except (ValueError, ValidationError, BundleError, json.JSONDecodeError) as exc:
            raise ApiError(422, "VALIDATION_ERROR", str(exc)) from exc
        settings.upload_dir.mkdir(parents=True, exist_ok=True)
        stored_filename = meta.id + suffix
        path = settings.upload_dir / stored_filename
        with closing(connect(settings.database_url)) as connection:
            duplicate = connection.execute("SELECT 1 FROM assets WHERE id = ?", (meta.id,)).fetchone()
        if duplicate:
            raise ApiError(409, "ASSET_EXISTS", "资产 id 已存在")
        digest = hashlib.sha256()
        size = 0
        created = False
        try:
            with path.open("xb") as stream:
                created = True
                while chunk := await file.read(CHUNK_BYTES):
                    size += len(chunk)
                    if size > MAX_UPLOAD_BYTES:
                        raise ApiError(413, "ASSET_TOO_LARGE", "bundle 超过 200 MiB 上限")
                    digest.update(chunk)
                    stream.write(chunk)
            try:
                scan_bundle(path)
            except BundleError as exc:
                raise ApiError(422, "BUNDLE_SCAN_REJECTED", str(exc)) from exc
            hex_digest = digest.hexdigest()
            with closing(connect(settings.database_url)) as connection:
                try:
                    connection.execute(
                        """INSERT INTO assets
                        (id, kind, license, min_kernel, name, version, description, original_filename,
                         stored_filename, size, sha256, visibility, created_at)
                        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                        (meta.id, meta.kind, meta.license, meta.min_kernel, meta.name, meta.version,
                         meta.description, file.filename, stored_filename, size, hex_digest, meta.visibility, now_shanghai()),
                    )
                    _audit(connection, request, "asset.upload", meta.id, "pending", {"size": size, "sha256": hex_digest})
                    connection.commit()
                except sqlite3.IntegrityError as exc:
                    connection.rollback()
                    raise ApiError(409, "ASSET_EXISTS", "资产 id 已存在") from exc
        except Exception:
            if created:
                path.unlink(missing_ok=True)
            raise
        finally:
            await file.close()
        with closing(connect(settings.database_url)) as connection:
            row = connection.execute("SELECT * FROM assets WHERE id = ?", (meta.id,)).fetchone()
        return asset_dict(row)

    @app.get("/api/admin/assets")
    def admin_assets(request: Request, _: None = Depends(require_admin)):
        with closing(connect(settings.database_url)) as connection:
            rows = connection.execute("SELECT * FROM assets ORDER BY created_at DESC, id").fetchall()
        return [asset_dict(row) for row in rows]

    @app.post("/api/admin/assets/{asset_id}/review")
    def review_asset(asset_id: str, payload: ReviewInput, request: Request, _: dict = Depends(require_roles("owner", "reviewer"))):
        with closing(connect(settings.database_url)) as connection:
            cursor = connection.execute(
                "UPDATE assets SET status=?, review_note=?, reviewed_at=? WHERE id=?",
                (payload.status, payload.note, now_shanghai(), asset_id),
            )
            if cursor.rowcount == 0:
                raise ApiError(404, "ASSET_NOT_FOUND", "资产不存在")
            _audit(connection, request, "asset.review", asset_id, payload.status, {"note": payload.note})
            connection.commit()
            row = connection.execute("SELECT * FROM assets WHERE id=?", (asset_id,)).fetchone()
        return asset_dict(row)

    @app.put("/api/admin/assets/{asset_id}/visibility")
    def set_asset_visibility(asset_id: str, payload: AssetVisibilityInput, request: Request, _: dict = Depends(require_roles("owner", "operator"))):
        with closing(connect(settings.database_url)) as connection:
            cursor = connection.execute("UPDATE assets SET visibility=? WHERE id=?", (payload.visibility, asset_id))
            if cursor.rowcount == 0:
                raise ApiError(404, "ASSET_NOT_FOUND", "资产不存在")
            _audit(connection, request, "asset.visibility", asset_id, payload.visibility, {})
            connection.commit()
            row = connection.execute("SELECT * FROM assets WHERE id=?", (asset_id,)).fetchone()
        return asset_dict(row)

    @app.post("/api/admin/campaigns", status_code=201)
    def create_campaign(payload: CampaignInput, request: Request, _: dict = Depends(require_roles("owner", "operator"))):
        if not set(payload.visible_pages).issubset(_allowed_pages(settings)):
            raise ApiError(422, "VALIDATION_ERROR", "visible_pages 含白名单外页面")
        with closing(connect(settings.database_url)) as connection:
            try:
                _save_campaign(connection, payload, settings, request)
            except sqlite3.IntegrityError as exc:
                connection.rollback()
                raise ApiError(409, "CAMPAIGN_EXISTS", "活动 id 已存在") from exc
            row = connection.execute("SELECT * FROM campaigns WHERE id=?", (payload.id,)).fetchone()
        return campaign_dict(row)

    @app.put("/api/admin/campaigns/{campaign_id}")
    def update_campaign(campaign_id: str, payload: CampaignInput, request: Request, _: dict = Depends(require_roles("owner", "operator"))):
        if campaign_id != payload.id:
            raise ApiError(422, "VALIDATION_ERROR", "路径 id 与内容 id 不一致")
        if not set(payload.visible_pages).issubset(_allowed_pages(settings)):
            raise ApiError(422, "VALIDATION_ERROR", "visible_pages 含白名单外页面")
        with closing(connect(settings.database_url)) as connection:
            _save_campaign(connection, payload, settings, request, update=True)
            row = connection.execute("SELECT * FROM campaigns WHERE id=?", (campaign_id,)).fetchone()
        return campaign_dict(row)

    @app.delete("/api/admin/campaigns/{campaign_id}")
    def delete_campaign(campaign_id: str, request: Request, _: dict = Depends(require_roles("owner"))):
        with closing(connect(settings.database_url)) as connection:
            cursor = connection.execute("DELETE FROM campaigns WHERE id=?", (campaign_id,))
            if cursor.rowcount == 0:
                raise ApiError(404, "CAMPAIGN_NOT_FOUND", "活动不存在")
            _audit(connection, request, "campaign.delete", campaign_id, "deleted", {})
            connection.commit()
            export_campaigns(connection, settings.campaigns_json_file)
        return {"deleted": campaign_id}

    @app.get("/api/admin/campaigns")
    def admin_campaigns(_: None = Depends(require_admin)):
        with closing(connect(settings.database_url)) as connection:
            rows = connection.execute("SELECT * FROM campaigns ORDER BY start DESC, id").fetchall()
        return [campaign_dict(row) for row in rows]

    @app.get("/api/stats/summary")
    def stats_summary(_: None = Depends(require_admin)):
        moment = now_shanghai()
        with closing(connect(settings.database_url)) as connection:
            assets_total = connection.execute("SELECT COUNT(*) FROM assets").fetchone()[0]
            downloads_total = connection.execute("SELECT COUNT(*) FROM downloads").fetchone()[0]
            campaigns_active = connection.execute("SELECT COUNT(*) FROM campaigns WHERE start<=? AND end>=?", (moment, moment)).fetchone()[0]
        return {"assets_total": assets_total, "downloads_total": downloads_total, "campaigns_active": campaigns_active, "source": settings.database_url.split(":", 1)[0]}

    @app.get("/api/plans")
    def public_plans():
        """公开档位目录：价格 + 周期赠送 + 设备上限（官网定价页与个人中心共用）。"""
        with closing(connect(settings.database_url)) as connection:
            rows = connection.execute(
                """SELECT p.code,p.name,p.price_minor,p.currency,p.token_quota,
                          p.quota_period,p.monthly_stars,p.monthly_reset_cards,p.max_devices,
                          p.device_limit_policy,p.reset_card_period,p.reset_card_interval,
                          t.name AS tier_name,t.id AS tier_id
                FROM mt_plans p LEFT JOIN license_tiers t ON t.id=p.tier_id
                WHERE p.active=1 ORDER BY p.price_minor ASC, p.code"""
            ).fetchall()
        return [dict(row) for row in rows]

    @app.get("/api/recharge-bonuses")
    def public_recharge_bonuses():
        """当前生效的「充值送」规则；官网定价页与收银台据此解释到账权益。"""
        moment = int(datetime.now(TZ_UTC_8).timestamp() * 1000)
        with closing(connect(settings.database_url)) as connection:
            rows = connection.execute(
                """SELECT id,name,min_amount_minor,bonus_stars,bonus_cards,
                          stackable,per_user_limit,starts_at_ms,ends_at_ms
                FROM mt_recharge_bonuses
                WHERE active=1 AND starts_at_ms<=? AND ends_at_ms>?
                ORDER BY min_amount_minor ASC, priority DESC""",
                (moment, moment),
            ).fetchall()
        return [dict(row) for row in rows]

    app.include_router(extended_router)
    app.include_router(deploy_router)
    app.include_router(site_info_router)
    app.include_router(superbrain_router)
    app.include_router(superbrain_version_router)
    # 超脑控制台只读契约（能力契约 / 时序 / 三张只读快照）：必须挂在
    # superbrain_models_router **之前**——models_api 的 GET /{model_id} 会把
    # /models/snapshot 当成模型 id 截走，扩展 token 只会拿到 401。
    app.include_router(superbrain_console_router)
    # 超脑 · 自定义模型（多模型保存/切换/预算 + 顾问模式）：/api/superbrain/models。
    app.include_router(superbrain_models_router)
    # 超脑 · 告警/扩展 token/kill-switch：/api/superbrain（管理端 owner-only，
    # 扩展只读端点用短期 token）。
    app.include_router(superbrain_alerts_router)
    # 超脑值班面板（对话 / 状态 / 24 小时巡检）：/api/superbrain/agent/*。
    from .superbrain.agent_api import router as superbrain_agent_router, start_agent_loop
    app.include_router(superbrain_agent_router)
    start_agent_loop()
    # 超脑 · 用户版助手（客户端普通账号）：/api/superbrain/user/*。
    # 只认买家会话，不读管理数据；与管理员版 agent_api 分库。
    from .superbrain.user_api import router as superbrain_user_router
    app.include_router(superbrain_user_router)
    # 超脑 A6 证据库：/api/superbrain/evidence；审计日志按请求新建 AuditLog
    #（Guardian AuditLog 的 SQLite 连接是单线程的，不能跨请求共用实例）。
    # 路径由 env 覆盖，默认落在仓库根：不把部署机绝对路径写死（硬编码门禁基线已满载，
    # 且本地 Windows 上 /opt 不存在）。
    # 同一个工厂也挂到 app.state：控制台只读快照（/evidence/snapshot）与证据路由读的是
    # 同一份审计库，不各写各的默认路径。
    _superbrain_audit_log_factory = lambda: AuditLog(
        os.environ.get("SUPERBRAIN_AUDIT_DB", str(ROOT / "audit.db"))
    )
    app.state.superbrain_audit_log_factory = _superbrain_audit_log_factory
    app.include_router(create_evidence_router(
        audit_log_factory=_superbrain_audit_log_factory,
        export_root=os.environ.get(
            "SUPERBRAIN_EVIDENCE_EXPORT_ROOT", str(ROOT / "evidence-exports")
        ),
    ))
    # 超脑 A4 防御器：引擎由挂载方创建并注入；allowlist 默认空（Noah 之后自己开开关）。
    # audit_sink 未接 Guardian 审计链（须 AuditLog.append 签名对齐后接线）；登录接口
    # 的 record_login_failure 接线亦待后续——此前防御写操作仍记入引擎内存事件。
    _superbrain_defense_engine = DefenseEngine(DefenseConfig())
    set_superbrain_defense_engine(_superbrain_defense_engine)
    app.include_router(superbrain_defense_router)
    app.include_router(ops_router)
    app.include_router(security_console_router)
    app.include_router(github_router)
    app.include_router(license_router)
    app.include_router(billing_admin_router)
    # 管控闭环规则引擎（P5，2026-11-30）：只加挂载，不改旧路由；
    # 路由前缀在 governance/router.py 里（后台 /api/v1/admin、
    # 个人中心 /api/v1/account/governance），与已上桥后台页面引用的
    # 接口名一致。
    app.include_router(governance_router)
    app.include_router(governance_user_router)
    # 大管家指挥台只读状态端点（闭环审计 D-01，2026-11-30）：9 个 GET 端点，
    # 只暴露本地已有真实状态（名册定义、注册表快照、审计日志尾部），其余诚实
    # 标“未接通”；无执行能力。路由前缀在 guardian/router.py 里。
    app.include_router(guardian_router)
    # 超脑 Phase 1 路由：只挂本路（/api/superbrain/* + /api/version），
    # 不挂其他路的路由（其他路在并行写，各自接线）。
    app.include_router(superbrain_router)
    app.include_router(superbrain_version_router)
    # 超脑 · 自定义模型（多模型保存/切换/预算 + 顾问模式）：/api/superbrain/models。
    app.include_router(superbrain_models_router)
    # 超脑 · 告警/扩展 token/kill-switch：/api/superbrain（管理端 owner-only，
    # 扩展只读端点用短期 token）。
    app.include_router(superbrain_alerts_router)
    # 超脑 A6 证据库：/api/superbrain/evidence；审计日志按请求新建 AuditLog
    #（Guardian AuditLog 的 SQLite 连接是单线程的，不能跨请求共用实例）。
    # 路径为部署服务器实测路径（证据路挂载说明原样），部署时确认。
    app.include_router(create_evidence_router(
        audit_log_factory=lambda: AuditLog("/opt/marguerite-server/audit.db"),
        export_root="/opt/marguerite-server/evidence-exports",
    ))
    # 超脑 A4 防御器：引擎由挂载方创建并注入；allowlist 默认空（Noah 之后自己开开关）。
    # audit_sink 未接 Guardian 审计链（须 AuditLog.append 签名对齐后接线）；登录接口
    # 的 record_login_failure 接线亦待后续——此前防御写操作仍记入引擎内存事件。
    _superbrain_defense_engine = DefenseEngine(DefenseConfig())
    set_superbrain_defense_engine(_superbrain_defense_engine)
    app.include_router(superbrain_defense_router)
    from .admin_ops import router as admin_ops_router
    app.include_router(admin_ops_router)
    from .admin_access_api import router as admin_access_router
    app.include_router(admin_access_router)
    from .commerce import router as commerce_router
    from .gateway import router as gateway_router
    from .marketplace import router as market_router
    from .ecosystem import router as eco_router

    app.include_router(gateway_router)
    app.include_router(commerce_router)
    app.include_router(market_router)
    app.include_router(eco_router)
    if settings.multitenant_enabled:
        from .multitenant.api import router as multitenant_router
        app.include_router(multitenant_router, prefix="/api/v1")
        # 买家自助（W2）：与 mt 路由同一 /api/v1 前缀与同一会话解析。
        from .account_api import router as account_router
        app.include_router(account_router, prefix="/api/v1")
        # 模型转发（L0/L1 + L2/L3，默认全关）：与 account_api 同一前缀与鉴权。
        from .relay import router as relay_router
        app.include_router(relay_router, prefix="/api/v1")
        # 财务接口（A3，2026-12-02）：只读积分账本查询 + 阶段 2–4 外部件的
        # 诚实占位骨架；与 account_api 同一前缀、同一会话鉴权，不开真实计费。
        from .finance_api import router as finance_router
        app.include_router(finance_router, prefix="/api/v1")
        # ERP MVP（F1–F8）：与 multitenant 同一 /api/v1 前缀与同一鉴权面；
        # 租户过滤与六角色矩阵在服务层 require_erp_role 内强制（app/erp/api.py）。
        from .erp.api import router as erp_router
        app.include_router(erp_router, prefix="/api/v1")
        # 裂隙行动官方管控面（RIFT STRIKE）：与 multitenant 同一 /api/v1 前缀、
        # 同一身份解析（current_identity/writable_identity）与同一多租户开关门。
        from .rift_control.api import router as rift_control_router
        app.include_router(rift_control_router, prefix="/api/v1/rift")
        # 裂隙行动箱体/开箱经济 API：/api/v1/rift/economy/crates、/crates/open、/inventory。
        from .rift_economy import router as rift_economy_router
        app.include_router(rift_economy_router, prefix="/api/v1/rift/economy")

        # 官方 MCP：数据面用 mgmcp_ Key；申请/领取/Key 管理复用站点会话与 CSRF。
        from .official_mcp.http_api import create_router as create_mcp_router
        from .official_mcp.claims import cipher_from_env
        from .config import mail_settings
        from .multitenant.api import current_identity, writable_identity, database as mt_database

        app.state.mcp_db_provider = lambda _request: mt_database(_request)
        app.state.mcp_identity_resolver = current_identity
        app.state.mcp_csrf_validator = lambda request, identity: writable_identity(request)
        app.state.mcp_email_verified = lambda identity: bool(
            (identity.get("user") or {}).get("email_verified_at_ms") is not None
        )
        app.state.mcp_claim_cipher = lambda: _mcp_claim_cipher()
        app.state.mcp_email_sender = lambda: _mcp_email_sender()
        app.state.mcp_auto_email = os.environ.get("MARGUERITE_MCP_AUTO_EMAIL", "true").lower() not in {"0", "false", "no", "off"}
        # 公开官方 MCP 入口跟随部署站点基址，避免测试/预发环境把申请邮件
        # 与文档链接固定发到生产域名；SITE_BASE_URL 为空时由请求推导的既有
        # 邮件逻辑仍可使用相对/空值，不在这里另造域名。
        mcp_public_base = settings.site_base_url
        app.state.mcp_endpoint = os.environ.get(
            "MARGUERITE_MCP_ENDPOINT",
            (mcp_public_base + "/api/mcp/v1") if mcp_public_base else "",
        )
        app.state.mcp_claim_base_url = os.environ.get(
            "MARGUERITE_MCP_CLAIM_BASE_URL",
            (mcp_public_base + "/mcp-claim.html") if mcp_public_base else "",
        )
        app.state.mcp_docs_url = os.environ.get(
            "MARGUERITE_MCP_DOCS_URL",
            (mcp_public_base + "/mcp.html#start") if mcp_public_base else "",
        )
        from .official_mcp.protocol import ToolRegistry, builtin_tools
        from .official_mcp.stock_tools import register_stock_tools

        mcp_registry = register_stock_tools(builtin_tools())
        app.include_router(create_mcp_router(registry=mcp_registry))
    # 统一管理员入口：/admin/login 是公开的第一因子页面；/admin/key 只接受
    # 已通过口令的待验证会话；/admin、/eco-admin、/market-admin、/store-admin、
    # /gateway 以及它们的静态文件在未完成两因子时一律返回普通 404。
    admin_static_root = ROOT / "app" / "admin_static"
    # 登录页不是公开页：必须先在前台 /account/?mode=login 建立账户会话。
    admin_login_paths = {"/admin/login", "/admin/login/", "/admin/login.html"}
    admin_public_assets = {
        "/admin/auth.css", "/admin/auth.js",
        # 个人中心共用同一套目录导航；这两个资源只含样式与公开链接，
        # 不含后台数据。允许公开加载，运营分组本身由前端在管理员
        # 两因子完成前隐藏（mgc-ops-locked）。
        "/admin/console-nav.css", "/admin/console-atlas.css", "/admin/console-nav.js",
        # 个人中心的设计系统样式表（纯 CSS 变量与排版，不含后台数据）。
        # 不放行的话，公开的 /account 页面会拿到 404 并退回旧样式。
        "/admin/ds.css",
    }
    admin_key_paths = {"/admin/key", "/admin/key/", "/admin/key.html"}
    admin_console_prefixes = ("/admin", "/eco-admin", "/market-admin", "/store-admin", "/gateway")

    _ADMIN_404_HTML = """<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>找不到页面</title>
<style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0b0f16;
color:#e6edf7;font-family:-apple-system,"PingFang SC","Microsoft YaHei",sans-serif;padding:24px}
.box{max-width:520px}.t{font-size:22px;font-weight:800;margin:0 0 10px}
.p{font-size:14px;line-height:1.8;color:#93a3ba;margin:0 0 18px}
.a{display:inline-block;padding:11px 18px;border-radius:10px;background:#1b2537;color:#cfe0ff;
text-decoration:none;border:1px solid #2b3a55;font-size:14px;margin-right:10px}
.a.pri{background:#2f6df6;border-color:#2f6df6;color:#fff}.n{font-size:12px;color:#64748b;margin-top:14px}</style>
<div class=box><p class=t>这里进不去，先登录</p>
<p class=p>管理台只对已完成登录与二次验证的账号开放。未登录、会话过期或还没完成密钥验证时，
这里一律按「页面不存在」处理。</p>
<a class="a pri" href="/account/?mode=login">去登录个人中心</a>
<a class=a href="/">回官网</a>
<p class=n>登录后从个人中心进入管理台，再按提示完成第二步密钥验证。</p></div></html>"""

    def _admin_not_found(request: Request):
        """控制台 HTML 导航：给一页能看懂的 404；接口探测仍返回 JSON，状态码不变。"""
        accept = request.headers.get("accept", "")
        if request.method in {"GET", "HEAD"} and "text/html" in accept:
            return HTMLResponse(_ADMIN_404_HTML, status_code=404)
        return JSONResponse({"detail": "Not Found"}, status_code=404)

    @app.middleware("http")
    async def admin_surface_gate(request: Request, call_next):
        path = request.url.path
        # API 层不返回 404（保留 401/403 语义），但未授权/未完成二次验证的
        # 管理 API 探测同样落审计，便于发现暴力尝试与 AI agent 越权。
        if path.startswith("/api/admin/") and not path.startswith("/api/admin/login"):
            try:
                api_identity = lookup_admin_identity(request)
            except Exception:
                api_identity = None
            if api_identity is None:
                log_admin_surface_denied(settings, request, "admin_api_without_session")
            elif not api_identity["mfa_verified"]:
                log_admin_surface_denied(settings, request, "admin_api_pending_mfa")
            return await call_next(request)
        if not any(path == prefix or path.startswith(prefix + "/") for prefix in admin_console_prefixes):
            return await call_next(request)
        if path in admin_login_paths:
            if not front_account_allows_admin(request):
                log_admin_surface_denied(settings, request, "admin_login_without_front_account")
                return _admin_not_found(request)
            return await call_next(request)
        if path in admin_public_assets:
            return await call_next(request)
        # 控制台 HTML/静态资源只认浏览器 cookie 会话；ADMIN_TOKEN 只留给
        # 服务端/CLI 管理 API，不能作为绕过二次验证直接打开 /admin 的通道。
        if request.headers.get("authorization", "").lower().startswith("bearer "):
            log_admin_surface_denied(settings, request, "bearer_not_allowed_on_console")
            return _admin_not_found(request)
        try:
            identity = lookup_admin_identity(request)
        except Exception:
            identity = None
        if path in admin_key_paths:
            if identity is not None:
                return await call_next(request)
            log_admin_surface_denied(settings, request, "key_page_without_password_session")
            return _admin_not_found(request)
        if identity is None:
            log_admin_surface_denied(settings, request, "console_without_session")
            # 控制台 HTML 导航直接送去登录：404 空响应在浏览器里就是一张白纸
            # （Chrome 还会因为 304 + gzip 报 ERR_CONTENT_DECODING_FAILED）。
            # 接口探测、静态资源仍按 404 处理，不暴露后台结构。
            if (request.method in {"GET", "HEAD"}
                    and "text/html" in request.headers.get("accept", "")
                    and path in {"/admin", "/admin/", "/admin/index.html"}):
                from starlette.responses import RedirectResponse as _RR
                return _RR(url="/account/?mode=login&next=%2Fadmin%2Flogin", status_code=303)
            return _admin_not_found(request)
        if not identity["mfa_verified"]:
            # 第一因子已完成：只允许去密钥页，不暴露后台 HTML/静态资源。
            if path in {"/admin", "/admin/", "/admin/index.html"}:
                from starlette.responses import RedirectResponse
                return RedirectResponse(url="/admin/key", status_code=303)
            log_admin_surface_denied(settings, request, "console_pending_mfa")
            return _admin_not_found(request)
        return await call_next(request)

    @app.get("/admin/login", include_in_schema=False)
    def admin_login_page():
        return FileResponse(admin_static_root / "login.html")

    @app.get("/admin/key", include_in_schema=False)
    def admin_key_page():
        return FileResponse(admin_static_root / "key.html")

    # 旧独立控制台只保留地址兼容：完成两因子后统一跳到 /admin 的原生视图，
    # 不再维护第二套导航与布局。未完成两因子时仍由上面的中间件返回 404。
    legacy_consoles = {
        "/gateway": "/admin/?view=models",
        "/market-admin": "/admin/?view=eco",
        "/store-admin": "/admin/?view=plans",
        "/eco-admin": "/admin/?view=eco",
    }
    def _legacy_redirect(target: str):
        def _redirect() -> RedirectResponse:
            return RedirectResponse(target, status_code=303)
        return _redirect

    def _legacy_nested(target: str):
        def _redirect(_legacy_rest: str) -> RedirectResponse:
            return RedirectResponse(target, status_code=303)
        return _redirect

    for legacy_path, target in legacy_consoles.items():
        handler = _legacy_redirect(target)
        nested = _legacy_nested(target)
        app.add_api_route(legacy_path, handler, methods=["GET"], include_in_schema=False)
        app.add_api_route(f"{legacy_path}/", handler, methods=["GET"], include_in_schema=False)
        # 旧控制台的 index.html 与静态资源也回落到统一后台，避免绕过导航直开第二套页面。
        app.add_api_route(f"{legacy_path}/{{_legacy_rest:path}}", nested, methods=["GET"], include_in_schema=False)

    app.mount("/admin", StaticFiles(directory=admin_static_root, html=True), name="admin-console")
    app.mount("/account", StaticFiles(directory=ROOT / "app" / "account_static", html=True), name="account-center")
    app.mount("/gateway", StaticFiles(directory=ROOT / "app" / "gateway" / "console", html=True), name="gateway-console")
    app.mount("/market-admin", StaticFiles(directory=ROOT / "app" / "marketplace" / "console", html=True), name="market-console")
    app.mount("/eco-admin", StaticFiles(directory=ROOT / "app" / "ecosystem" / "console", html=True), name="eco-console")
    app.mount("/store-admin", StaticFiles(directory=ROOT / "app" / "commerce" / "console", html=True), name="store-console")
    # 单官网（2026-11-14）：站点由本站同源托管。
    #
    # 不用 app.mount("/", StaticFiles(...))：Starlette 的根挂载会截获「目录缺尾斜杠」
    # 的 307 与「方法不匹配」的 405（实测 /admin 变 404、禁用多租户后的
    # POST /api/v1/auth/register 从 404 变 405）。这里用一条显式兜底路由：
    # 先补目录尾斜杠，再按白名单扩展名发文件，其余一律 404，保持既有路由语义。
    console_roots = ("admin", "account", "gateway", "market-admin", "store-admin", "eco-admin")
    site_extensions = {
        ".html", ".js", ".css", ".json", ".png", ".jpg", ".jpeg", ".webp", ".svg",
        ".ico", ".mp4", ".mp3", ".wav", ".ogg", ".woff", ".woff2", ".ttf", ".otf", ".txt",
        # 3D 游戏与可视化资源：静态官网同时托管 /play/ 下的 WebGL 构建。
        ".glb", ".gltf", ".bin", ".hdr", ".exr", ".ktx2", ".wasm", ".data", ".map",
        # 官方桌面端/游戏/手机安装包下载（website/downloads/ 下由运维上传并核对 SHA256）
        ".zip", ".exe", ".msi", ".apk",
    }

    @app.api_route(
        "/{site_path:path}",
        methods=["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"],
        include_in_schema=False,
    )
    def official_site(site_path: str, request: Request):
        first = site_path.split("/", 1)[0]
        if first in console_roots and not site_path.endswith("/"):
            from starlette.responses import RedirectResponse

            return RedirectResponse(url=f"/{site_path}/", status_code=307)
        if request.method not in {"GET", "HEAD"}:
            raise HTTPException(status_code=404, detail="Not Found")
        root = settings.website_dir.resolve()
        relative = site_path or "index.html"
        target = (root / relative).resolve()
        if target != root and root not in target.parents:
            raise HTTPException(status_code=404, detail="Not Found")
        if target.is_dir():
            target = target / "index.html"
        if target.suffix.lower() not in site_extensions or not target.is_file():
            raise HTTPException(status_code=404, detail="Not Found")
        return FileResponse(target)
    # 每分钟一轮探针；单轮抛错只记日志，不拖垮进程、不阻止启动。
    import threading

    def _superbrain_watchdog_loop() -> None:
        import time as _time
        while True:
            try:
                _superbrain_watchdog.run_once()
            except Exception as _exc:  # noqa: BLE001 - 探针循环绝不能死
                logging.error("超脑探针轮次失败：%s", _exc)
            _time.sleep(60)

    threading.Thread(target=_superbrain_watchdog_loop, daemon=True,
                     name="superbrain-watchdog").start()

    return app


app = create_app()
