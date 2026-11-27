from __future__ import annotations

import os
from pathlib import Path

from .envfile import env_path, read_env

ROOT = Path(__file__).resolve().parents[1]


def load_env_file() -> None:
    for key, value in read_env().items():
        if key and key not in os.environ:
            os.environ[key] = value.strip()


def _absolute(value: str) -> Path:
    path = Path(value)
    return path if path.is_absolute() else ROOT / path


class Settings:
    def __init__(self) -> None:
        self.database_url = os.environ.get("DATABASE_URL", f"sqlite:///{(ROOT / 'data' / 'site.db').as_posix()}")
        self.upload_dir = _absolute(os.environ.get("UPLOAD_DIR", "uploads"))
        self.market_upload_dir = _absolute(os.environ.get("MARKET_UPLOAD_DIR", "uploads/market"))
        self.page_whitelist_file = _absolute(os.environ.get("PAGE_WHITELIST_FILE", "config/pages.json"))
        self.campaigns_json_file = _absolute(os.environ.get("CAMPAIGNS_JSON_FILE", "data/campaigns.json"))
        self.license_tiers_json_file = _absolute(os.environ.get("LICENSE_TIERS_JSON_FILE", "data/license-tiers.json"))
        self.admin_token = os.environ.get("ADMIN_TOKEN", "")
        self.admin_username = (os.environ.get("ADMIN_USERNAME", "owner").strip() or "owner")
        # 管理员入口的前台身份绑定：只有该邮箱的已登录账户才能打开
        # /admin/login 并调用口令登录 API。留空则只要求任意有效前台会话。
        self.admin_email = os.environ.get("ADMIN_EMAIL", "").strip().lower()
        self.admin_password_hash = os.environ.get("ADMIN_PASSWORD_HASH", "")
        self.session_secret = os.environ.get("SESSION_SECRET", "")
        self.cookie_secure = os.environ.get("COOKIE_SECURE", "auto").lower()
        self.privacy_salt = os.environ.get("PRIVACY_SALT", "")
        self.site_base_url = os.environ.get("SITE_BASE_URL", "").strip().rstrip("/")
        # 权威边界（2026-11-26）：
        # - /api/v1/*（mt_users / mt_orgs / 余额 / 充值 / 签到）是新账号与计费体系，默认开启；
        # - /api/admin/users、/api/license/*（license_users / licenses）是 2026-11-09 的单租户
        #   官网授权面，继续并行保留，不迁移、不覆盖、不删除。
        # 两套用户表经 buyer_identity（以规范化邮箱为唯一键）显式关联，不合并表、只关联身份：
        # 注册/激活会双向回填 mt_user_id 与 license_user_id，归属校验与买家自助查询共用同一身份行。
        self.multitenant_enabled = os.environ.get("MARGUERITE_MULTITENANT_ENABLED", "true").lower() == "true"
        self.license_private_key = os.environ.get("LICENSE_PRIVATE_KEY", "")
        self.license_public_key = os.environ.get("LICENSE_PUBLIC_KEY", "")
        self.license_key_id = os.environ.get("LICENSE_KEY_ID") or "marguerite-2026-11"
        self.site_env_file = env_path()
        # 单官网（2026-11-14）：官网不再区分「静态版 / 带后台版」，
        # 由本站直接托管 website/；页面与 /api 同源，登录态与个人中心不再依赖探测。
        self.website_dir = _absolute(
            os.environ.get("WEBSITE_DIR", str(ROOT.parent / "website"))
        )
        self.host = os.environ.get("HOST", "127.0.0.1")
        self.port = int(os.environ.get("PORT", "18800"))
        self.version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()


def production_mode() -> bool:
    """生产判定：只有显式设置 MARGUERITE_ENV=production/prod 才算生产。

    用于拦截沙箱支付、沙箱充值等「不接真实渠道也能白拿权益」的路径；
    未设置时保持开发默认，不影响现有本地与测试流程。
    """
    return os.environ.get("MARGUERITE_ENV", "").strip().lower() in {"production", "prod"}


def buyer_registration_mode() -> str:
    """买家自助注册口径的唯一开关：``open``（默认）/ ``invite``。

    - ``open``：/api/v1/auth/register 保持自助注册；
    - ``invite``：自助注册返回 403 REGISTRATION_INVITE_ONLY，买家只能凭邀请码或
      管理员建号获得 license_users 授权（/api/license/activate 不受影响）。

    生产环境默认仍是 open，运维需要收紧时显式设置
    ``MARGUERITE_BUYER_REGISTRATION=invite``；未识别的取值按 open 处理，
    避免拼写错误把注册入口整体关死。
    """
    value = os.environ.get("MARGUERITE_BUYER_REGISTRATION", "open").strip().lower()
    return "invite" if value == "invite" else "open"


def mail_settings() -> dict:
    """邮件配置的唯一读取口：auth_service、健康检查、启动自检共用。"""
    return {
        "mode": os.environ.get("MT_MAIL_MODE", "sandbox").strip().lower(),
        "smtp": {
            "host": os.environ.get("SMTP_HOST", "").strip(),
            "port": os.environ.get("SMTP_PORT", "587").strip(),
            "tls": os.environ.get("SMTP_TLS", "true").lower() == "true",
            "username": os.environ.get("SMTP_USERNAME", "").strip(),
            "password": os.environ.get("SMTP_PASSWORD", ""),
            "from_address": os.environ.get("SMTP_FROM", "").strip(),
        },
    }


def mail_status() -> dict:
    """启动自检与 /api/health 使用的脱敏状态（绝不返回密码）。"""
    settings = mail_settings()
    mode = settings["mode"]
    smtp = settings["smtp"]
    labels = {"host": "SMTP_HOST", "port": "SMTP_PORT", "from_address": "SMTP_FROM"}
    missing = [label for key, label in labels.items() if not smtp.get(key)]
    mode_valid = mode in ("sandbox", "smtp")
    ready = mode_valid and (mode == "sandbox" or not missing)
    if not mode_valid:
        detail = f"MT_MAIL_MODE={mode!r} 无效；只支持 sandbox 或 smtp"
    elif mode == "sandbox":
        detail = "沙箱邮件模式：验证链接只在响应中返回，不会真实投递；生产请设 MT_MAIL_MODE=smtp"
    elif missing:
        detail = f"SMTP 未配置：缺少 {', '.join(missing)}"
    else:
        detail = "SMTP 已配置"
    return {
        "mode": mode,
        "mode_valid": mode_valid,
        "ready": ready,
        "delivers_mail": mode == "smtp" and ready,
        "missing": missing,
        "detail": detail,
    }


load_env_file()
