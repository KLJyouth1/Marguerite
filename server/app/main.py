from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import json
import re
import sqlite3
from typing import Literal

from fastapi import Depends, FastAPI, File, Form, HTTPException, Query, Request, UploadFile
from fastapi.exceptions import RequestValidationError
from fastapi.responses import FileResponse, JSONResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, ConfigDict, Field, ValidationError, field_validator, model_validator

from .asset_auth import READ, asset_allowed, authorize_asset, credential_features
from .auth import ensure_owner, require_admin, require_roles
from .audit import write_asset_access_audit, write_audit
from .config import ROOT, Settings
from .db import connect
from .errors import ApiError
from .extended import router as extended_router
from .license_api import router as license_router
from .security import BundleError, MAX_UPLOAD_BYTES, CHUNK_BYTES, scan_bundle, sha256_file, validate_original_filename
from .storage import campaign_dict, export_campaigns, export_license_tiers, tier_dict

TZ_UTC_8 = timezone(timedelta(hours=8))
SHANGHAI_TIME = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?\+08:00$")
ID_PATTERN = r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$"


def now_shanghai() -> str:
    return datetime.now(TZ_UTC_8).isoformat(timespec="seconds")


def parse_shanghai_time(value: str) -> datetime:
    if not isinstance(value, str) or not SHANGHAI_TIME.fullmatch(value):
        raise ValueError("时间必须为 ISO8601、精确到秒并显式使用 +08:00")
    try:
        return datetime.fromisoformat(value)
    except ValueError as exc:
        raise ValueError("不是真实存在的日历时间") from exc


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
    values = (payload.title, payload.start, payload.end, json.dumps(payload.visible_pages, ensure_ascii=False), payload.scope, payload.note)
    if update:
        cursor = connection.execute(
            "UPDATE campaigns SET title=?, start=?, end=?, visible_pages_json=?, scope=?, note=? WHERE id=?",
            (*values, payload.id),
        )
        if cursor.rowcount == 0:
            raise ApiError(404, "CAMPAIGN_NOT_FOUND", "活动不存在")
    else:
        connection.execute(
            "INSERT INTO campaigns (id, title, start, end, visible_pages_json, scope, note, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            (payload.id, *values, now_shanghai()),
        )
    _audit(connection, request, "campaign.update" if update else "campaign.create", payload.id, "updated" if update else "created", {"visible_pages": payload.visible_pages, "scope": payload.scope})
    connection.commit()
    export_campaigns(connection, settings.campaigns_json_file)


def create_app() -> FastAPI:
    settings = Settings()
    ensure_owner(settings)
    app = FastAPI(title="Marguerite Site API", version=settings.version, docs_url=None, redoc_url=None, openapi_url=None)
    app.state.settings = settings

    @app.exception_handler(ApiError)
    async def api_error_handler(_: Request, exc: ApiError):
        return JSONResponse(status_code=exc.status_code, content={"ok": False, "code": exc.code, "error": exc.message})

    @app.exception_handler(RequestValidationError)
    async def validation_error_handler(_: Request, __: RequestValidationError):
        return JSONResponse(status_code=422, content={"ok": False, "code": "VALIDATION_ERROR", "error": "请求字段或语义校验失败"})

    @app.exception_handler(HTTPException)
    async def http_error_handler(_: Request, exc: HTTPException):
        return JSONResponse(status_code=exc.status_code, content={"ok": False, "code": "HTTP_ERROR", "error": str(exc.detail)})

    @app.get("/api/health")
    def health():
        body = {"status": "ok", "version": settings.version, "db": "ok", "time": now_shanghai()}
        try:
            with closing(connect(settings.database_url)) as connection:
                connection.execute("SELECT 1").fetchone()
        except (OSError, sqlite3.Error, ValueError):
            body["status"] = "error"
            body["db"] = "unavailable"
            return JSONResponse(status_code=503, content=body)
        return body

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
            rows = connection.execute("SELECT * FROM license_tiers ORDER BY sort_order").fetchall()
        return [tier_dict(row) for row in rows]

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
                allowed = [item for item in ("public", "private", "organization") if asset_allowed(features, item, "read")]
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
        return {"assets_total": assets_total, "downloads_total": downloads_total, "campaigns_active": campaigns_active, "source": "sqlite"}

    app.include_router(extended_router)
    app.include_router(license_router)
    if settings.multitenant_enabled:
        from .multitenant.api import router as multitenant_router
        app.include_router(multitenant_router, prefix="/api/v1")
    app.mount("/admin", StaticFiles(directory=ROOT / "app" / "admin_static", html=True), name="admin-console")
    return app


app = create_app()
