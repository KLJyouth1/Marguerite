"""站点公开信息（ICP 备案号、页脚联系方式）与代码签名安排。

存取约定与支付 / SMTP 配置一致：全部字段存 server/.env（update_env），
读 os.environ；保存后须重启后端生效（与 WECHAT_* / SMTP_* 相同）。
本模块不引入新存储。

路由（挂载见 server/app/main.py 补丁，REPORT.md）：
  GET  /api/site-info           公开，前台页脚与下载页读取；无鉴权。
                                只含备案号、联系方式与签名状态摘要，
                                不含证书路径 / 指纹 / 备注。
  GET  /api/admin/site-info     管理员查看（ICP + 联系方式，全值）。
  PUT  /api/admin/site-info     仅 owner 保存；只写请求里出现的字段，
                                空串 = 清空该项，缺席 = 保持原值。
                                （避免支付通道旧版“只填一项就清空其余项”的事故。）
  GET  /api/admin/code-signing  管理员查看（签名安排，全值 + 派生状态）。
  PUT  /api/admin/code-signing  仅 owner 保存；合并语义同上。

诚实状态：
  未填的项前台不显示、不编造；证书只登记“安排”，不代表当前已发布
  的安装包已签名——下载页的“安装包未做代码签名”提示，在真正签发
  的安装包上架前保持不变。
"""

from __future__ import annotations

from contextlib import closing
from datetime import date, datetime
import os
import re

from fastapi import APIRouter, Depends, Request
from pydantic import BaseModel, ConfigDict, Field

from .audit import write_audit
from .auth import require_admin, require_roles
from .db import connect
from .envfile import update_env
from .errors import ApiError

router = APIRouter()

# ── 校验 ───────────────────────────────────────────────────────────────────
# ICP 备案号：京ICP备12345678号 / 京ICP备12345678号-1（省份简称 1–2 字，
# 6–12 位数字；“桂”为广西）。只校验格式，不校验真实性——真实性由
# 工信部备案系统核定，接口不伪造“已备案”结论。
ICP_RE = re.compile(r"^[\u4e00-\u9fa5]{1,2}ICP备\d{6,12}号(-\d+)?$")
# 联系邮箱：与 extended.py 的 EMAIL_RE 同款。
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
QQ_RE = re.compile(r"^\d{5,12}$")
PHONE_RE = re.compile(r"^[+\d][\d\s\-()]{5,29}$")
# 微信号：字母开头，6–20 位，字母 / 数字 / 下划线 / 连字符。
WECHAT_RE = re.compile(r"^[a-zA-Z][a-zA-Z0-9_-]{5,19}$")
DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")

MAX_LEN = {
    "icp_number": 40,
    "contact_email": 120,
    "contact_qq": 30,
    "contact_wechat": 64,
    "contact_phone": 30,
    "contact_address": 200,
    "provider": 80,
    "cert_path": 500,
    "thumbprint": 128,
    "expiry": 10,
    "note": 500,
}

SITE_INFO_ENV = {
    "icp_number": "SITE_ICP_NUMBER",
    "contact_email": "SITE_CONTACT_EMAIL",
    "contact_qq": "SITE_CONTACT_QQ",
    "contact_wechat": "SITE_CONTACT_WECHAT",
    "contact_phone": "SITE_CONTACT_PHONE",
    "contact_address": "SITE_CONTACT_ADDRESS",
}

CODE_SIGNING_ENV = {
    "provider": "CODE_SIGN_PROVIDER",
    "cert_path": "CODE_SIGN_CERT_PATH",
    "thumbprint": "CODE_SIGN_THUMBPRINT",
    "expiry": "CODE_SIGN_CERT_EXPIRY",
    "note": "CODE_SIGN_NOTE",
}

SITE_INFO_LABELS = {
    "icp_number": "ICP 备案号",
    "contact_email": "联系邮箱",
    "contact_qq": "QQ",
    "contact_wechat": "微信",
    "contact_phone": "联系电话",
    "contact_address": "联系地址",
}

CODE_SIGNING_LABELS = {
    "provider": "证书提供方 / 颁发机构",
    "cert_path": "证书文件路径",
    "thumbprint": "证书指纹",
    "expiry": "证书到期日",
    "note": "备注",
}


def _reject_newline(value: str, label: str) -> None:
    if "\n" in value or "\r" in value:
        raise ApiError(422, "INVALID_VALUE", f"{label}不能包含换行")


def _check_length(value: str, field: str) -> None:
    if len(value) > MAX_LEN[field]:
        raise ApiError(
            422, "INVALID_VALUE",
            f"{SITE_INFO_LABELS.get(field) or CODE_SIGNING_LABELS.get(field)}过长（最多 {MAX_LEN[field]} 字）",
        )


def _validate_site_info(values: dict[str, str]) -> None:
    for field, value in values.items():
        _check_length(value, field)
        _reject_newline(value, SITE_INFO_LABELS[field])
        if not value:
            continue
        if field == "icp_number" and not ICP_RE.match(value):
            raise ApiError(
                422, "INVALID_ICP_NUMBER",
                "ICP 备案号格式不对，应为“京ICP备12345678号”或“京ICP备12345678号-1”",
            )
        if field == "contact_email" and not EMAIL_RE.match(value):
            raise ApiError(422, "INVALID_EMAIL", "联系邮箱格式不对")
        if field == "contact_qq" and not QQ_RE.match(value):
            raise ApiError(422, "INVALID_VALUE", "QQ 号应为 5–12 位数字")
        if field == "contact_wechat" and not WECHAT_RE.match(value):
            raise ApiError(422, "INVALID_VALUE", "微信号应为字母开头、6–20 位（字母/数字/下划线/连字符）")
        if field == "contact_phone" and not PHONE_RE.match(value):
            raise ApiError(422, "INVALID_VALUE", "联系电话格式不对")


def _validate_code_signing(values: dict[str, str]) -> None:
    for field, value in values.items():
        _check_length(value, field)
        _reject_newline(value, CODE_SIGNING_LABELS[field])
        if not value:
            continue
        if field == "cert_path" and not value.startswith("/"):
            raise ApiError(422, "INVALID_VALUE", "证书文件路径请填写服务器上的绝对路径（以 / 开头）")
        if field == "expiry":
            if not DATE_RE.match(value):
                raise ApiError(422, "INVALID_VALUE", "证书到期日应为 YYYY-MM-DD，例如 2027-06-30")
            try:
                datetime.strptime(value, "%Y-%m-%d").date()
            except ValueError:
                raise ApiError(422, "INVALID_VALUE", "证书到期日不是有效日期") from None


def _audit(connection, request: Request, action: str, target: str, fields: list[str]) -> None:
    # 只记改了哪些字段，不记字段值（证书路径等虽非密钥，也不进审计正文）。
    write_audit(connection, request, action, target, "updated", {"fields": fields})


def _env_values(mapping: dict[str, str]) -> dict[str, str]:
    return {field: os.environ.get(key, "") for field, key in mapping.items()}


def _missing(values: dict[str, str]) -> list[str]:
    return [field for field, value in values.items() if not value]


# ── ICP + 联系方式 ─────────────────────────────────────────────────────────

def site_info_payload() -> dict:
    values = _env_values(SITE_INFO_ENV)
    configured = any(values.values())
    return {
        **values,
        "configured": configured,
        "missing": _missing(values),
        "unconfigured_code": None if configured else "SITE_INFO_NOT_CONFIGURED",
    }


class SiteInfoInput(BaseModel):
    """全部字段可选：缺席 = 保持原值，空串 = 清空该项。"""

    model_config = ConfigDict(str_strip_whitespace=True)
    icp_number: str | None = Field(default=None, max_length=MAX_LEN["icp_number"])
    contact_email: str | None = Field(default=None, max_length=MAX_LEN["contact_email"])
    contact_qq: str | None = Field(default=None, max_length=MAX_LEN["contact_qq"])
    contact_wechat: str | None = Field(default=None, max_length=MAX_LEN["contact_wechat"])
    contact_phone: str | None = Field(default=None, max_length=MAX_LEN["contact_phone"])
    contact_address: str | None = Field(default=None, max_length=MAX_LEN["contact_address"])


@router.get("/api/admin/site-info")
def get_site_info(_: None = Depends(require_admin)):
    return site_info_payload()


@router.put("/api/admin/site-info")
def put_site_info(payload: SiteInfoInput, request: Request, _: dict = Depends(require_roles("owner"))):
    present = {field: value for field, value in payload.model_dump().items() if value is not None}
    _validate_site_info(present)
    if present:
        update_env({SITE_INFO_ENV[field]: value for field, value in present.items()})
        with closing(connect(request.app.state.settings.database_url)) as connection:
            _audit(connection, request, "site_info.update", "site-info", sorted(present))
            connection.commit()
    return site_info_payload()


# ── 代码签名安排 ───────────────────────────────────────────────────────────

def signing_state() -> dict:
    """派生状态：只登记“安排”，不代表当前已发布安装包已签名。"""
    values = _env_values(CODE_SIGNING_ENV)
    configured = bool(values["provider"] or values["cert_path"] or values["thumbprint"] or values["expiry"])
    if not configured:
        return {"configured": False, "status": "未配置", "cert_file_exists": None, "days_to_expiry": None}
    cert_file_exists: bool | None = None
    if values["cert_path"]:
        try:
            cert_file_exists = os.path.isfile(values["cert_path"])
        except (OSError, ValueError):
            cert_file_exists = False
    days_to_expiry: int | None = None
    if values["expiry"]:
        try:
            days_to_expiry = (
                datetime.strptime(values["expiry"], "%Y-%m-%d").date() - date.today()
            ).days
        except ValueError:
            days_to_expiry = None
    if days_to_expiry is not None and days_to_expiry < 0:
        status = "证书已过期"
    elif values["cert_path"] and cert_file_exists is False:
        status = "证书文件不存在"
    elif days_to_expiry is not None and days_to_expiry <= 30:
        status = "证书即将过期"
    else:
        status = "已配置"
    return {
        "configured": True,
        "status": status,
        "cert_file_exists": cert_file_exists,
        "days_to_expiry": days_to_expiry,
    }


def code_signing_payload() -> dict:
    values = _env_values(CODE_SIGNING_ENV)
    state = signing_state()
    return {
        **values,
        **state,
        "missing": _missing(values),
        "unconfigured_code": None if state["configured"] else "CODE_SIGNING_NOT_CONFIGURED",
    }


class CodeSigningInput(BaseModel):
    """全部字段可选：缺席 = 保持原值，空串 = 清空该项。"""

    model_config = ConfigDict(str_strip_whitespace=True)
    provider: str | None = Field(default=None, max_length=MAX_LEN["provider"])
    cert_path: str | None = Field(default=None, max_length=MAX_LEN["cert_path"])
    thumbprint: str | None = Field(default=None, max_length=MAX_LEN["thumbprint"])
    expiry: str | None = Field(default=None, max_length=MAX_LEN["expiry"])
    note: str | None = Field(default=None, max_length=MAX_LEN["note"])


@router.get("/api/admin/code-signing")
def get_code_signing(_: None = Depends(require_admin)):
    return code_signing_payload()


@router.put("/api/admin/code-signing")
def put_code_signing(payload: CodeSigningInput, request: Request, _: dict = Depends(require_roles("owner"))):
    present = {field: value for field, value in payload.model_dump().items() if value is not None}
    _validate_code_signing(present)
    if present:
        update_env({CODE_SIGNING_ENV[field]: value for field, value in present.items()})
        with closing(connect(request.app.state.settings.database_url)) as connection:
            _audit(connection, request, "code_signing.update", "code-signing", sorted(present))
            connection.commit()
    return code_signing_payload()


# ── 公开读取（前台页脚 / 下载页） ──────────────────────────────────────────

@router.get("/api/site-info")
def get_public_site_info():
    """公开端点：无鉴权。只返回前台需要展示的内容，不含证书路径 / 指纹 / 备注。"""
    values = _env_values(SITE_INFO_ENV)
    state = signing_state()
    contact = {
        field: values[field]
        for field in ("contact_email", "contact_qq", "contact_wechat", "contact_phone", "contact_address")
        if values[field]
    }
    return {
        "icp_number": values["icp_number"],
        "contact": contact,
        "signing": {
            "configured": state["configured"],
            "status": state["status"],
            "provider": os.environ.get("CODE_SIGN_PROVIDER", ""),
            "expiry": os.environ.get("CODE_SIGN_CERT_EXPIRY", ""),
            "days_to_expiry": state["days_to_expiry"],
        },
    }
