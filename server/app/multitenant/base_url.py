from __future__ import annotations

from urllib.parse import urlsplit


def request_scheme(request) -> str:
    forwarded = request.headers.get("x-forwarded-proto", "").split(",", 1)[0].strip().lower()
    return forwarded if forwarded in {"http", "https"} else request.url.scheme


LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "::1"}


def public_base_url(request, settings) -> str:
    configured = settings.site_base_url.strip().rstrip("/")
    scheme = request_scheme(request)
    host = request.headers.get("host") or request.url.netloc
    request_root = f"{scheme}://{host}"
    # Local dev/test must stay self-contained: if the caller reached this
    # process on a loopback host, device-code links and redirects belong to the
    # same local origin even when .env still carries the future official domain.
    request_host = urlsplit(request_root).hostname or ""
    if request_host in LOOPBACK_HOSTS:
        return request_root
    if not configured:
        return request_root
    if configured.startswith(("http://", "https://")):
        return configured
    if configured.startswith("/"):
        return f"{request_root}{configured}"
    return f"{scheme}://{configured}"


def cookie_secure_for_request(request, settings) -> bool:
    configured = str(settings.cookie_secure).lower()
    if configured == "true":
        return True
    if configured == "false":
        return False
    return request_scheme(request) == "https"


def base_url_warning(value: str) -> str | None:
    value = value.strip()
    if not value:
        return "SITE_BASE_URL_NOT_CONFIGURED：将以当前访问地址为准"
    if any(character.isspace() for character in value):
        return "SITE_BASE_URL_INVALID：值包含空白字符；不会阻止启动，但请修正"
    if value.startswith(("http://", "https://")):
        parsed = urlsplit(value)
        if not parsed.hostname or parsed.username or parsed.password or parsed.query or parsed.fragment:
            return "SITE_BASE_URL_INVALID：基址不完整；不会阻止启动，但请修正"
    return None
