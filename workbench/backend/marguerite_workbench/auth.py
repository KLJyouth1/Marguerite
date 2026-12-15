"""Bind-aware Bearer authentication for the Workbench HTTP surface.

The default loopback deployment remains zero-config.  Binding to any
non-loopback address requires a strong token supplied through the environment;
there is deliberately no generated-on-disk fallback because that could make an
exposed service silently authenticate a token stored next to the data.

Policy is evaluated per request (like :mod:`config`) so tests and embedded
uvicorn launchers can change the environment without reconstructing ``app``.
Tokens are never logged or included in error responses.
"""

from __future__ import annotations

import ipaddress
import os
import secrets
from typing import Iterable, Mapping
from urllib.parse import unquote

DEFAULT_LOOPBACK_HOST = "127.0.0.1"
ENV_BIND_HOST = "MARGERITE_BIND_HOST"
ENV_HOST = "MARGERITE_HOST"
ENV_GENERIC_HOST = "HOST"
ENV_API_TOKEN = "MARGERITE_API_TOKEN"
# Older/local launchers may use this more explicit name; keep one alias so an
# operator's existing secret source is not silently ignored.
ENV_WORKBENCH_TOKEN = "MARGERITE_WORKBENCH_TOKEN"

MIN_EXTERNAL_TOKEN_CHARS = 32
BEARER_PREFIX = "bearer "
HEALTH_PATHS = frozenset({"/api/health", "/api/health/"})

# These legacy/root endpoints are business operations even though they are
# not under /api.  SPA files, docs and OpenAPI metadata stay public so the
# operator can load the client and discover the health probe.
PROTECTED_ROOT_PATHS = frozenset({"/memory/sync", "/harness/capabilities"})

MISSING_TOKEN_DETAIL = (
    "Workbench is bound beyond loopback but no API token is configured. "
    f"Set {ENV_API_TOKEN} to a strong random value (for example, "
    "python -c \"import secrets; print(secrets.token_urlsafe(32))\") and restart."
)
WEAK_TOKEN_DETAIL = (
    f"{ENV_API_TOKEN} must contain at least {MIN_EXTERNAL_TOKEN_CHARS} characters "
    "when Workbench is bound beyond loopback; use secrets.token_urlsafe(32)."
)
INVALID_TOKEN_DETAIL = "Missing or invalid Bearer token for this Workbench API."


class BindSecurityError(ValueError):
    """Raised before an external server starts when token policy is invalid."""


def _clean_host(value: str | None) -> str:
    if value is None:
        return ""
    host = value.strip()
    if host.startswith("[") and "]" in host:
        host = host[1:host.index("]")]
    elif host.count(":") == 1 and host.rsplit(":", 1)[1].isdigit():
        # Accept HOST=0.0.0.0:8011 as a convenience without parsing IPv6.
        host = host.rsplit(":", 1)[0]
    return host.rstrip(".").casefold()


def configured_bind_host(environ: Mapping[str, str] | None = None) -> str:
    """Return the explicit bind host, preserving the loopback default."""
    env = os.environ if environ is None else environ
    for name in (ENV_BIND_HOST, ENV_HOST, ENV_GENERIC_HOST):
        host = _clean_host(env.get(name))
        if host:
            return host
    return DEFAULT_LOOPBACK_HOST


def is_loopback_host(host: str | None) -> bool:
    """Recognize loopback IPs, localhost and *.localhost as local bindings."""
    normalized = _clean_host(host)
    if not normalized:
        return False
    if normalized == "localhost" or normalized.endswith(".localhost"):
        return True
    # IPv6 zone identifiers (e.g. ::1%lo) are accepted by ipaddress after the
    # zone suffix is removed for the loopback classification.
    address = normalized.split("%", 1)[0]
    try:
        return ipaddress.ip_address(address).is_loopback
    except ValueError:
        # An operator-supplied DNS name or a non-listenable host is not proven
        # loopback; fail closed and require a token.
        return False


def configured_api_token(environ: Mapping[str, str] | None = None) -> str:
    env = os.environ if environ is None else environ
    return (env.get(ENV_API_TOKEN) or env.get(ENV_WORKBENCH_TOKEN) or "").strip()


def validate_bind_security(
    host: str | None = None,
    token: str | None = None,
    environ: Mapping[str, str] | None = None,
) -> None:
    """Fail fast before binding a non-loopback socket without a strong token."""
    env = os.environ if environ is None else environ
    bind_host = configured_bind_host(env) if host is None else _clean_host(host)
    if is_loopback_host(bind_host):
        return
    secret = configured_api_token(env) if token is None else token.strip()
    if not secret:
        raise BindSecurityError(MISSING_TOKEN_DETAIL)
    if len(secret) < MIN_EXTERNAL_TOKEN_CHARS:
        raise BindSecurityError(WEAK_TOKEN_DETAIL)


def is_cors_preflight(method: str | None, headers: Iterable[tuple[bytes, bytes]]) -> bool:
    """Recognize a real CORS preflight, not every unauthenticated OPTIONS."""
    if not method or method.upper() != "OPTIONS":
        return False
    names = {raw_name.lower() for raw_name, _value in headers}
    return b"origin" in names and b"access-control-request-method" in names


def requires_authentication(path: str, preflight: bool = False) -> bool:
    """Whether ``path`` reaches business data/operations rather than UI/health."""
    if preflight:
        # CORS preflight carries no Authorization header and performs no
        # business action; CORSMiddleware still validates allowed origins.
        return False
    if path in HEALTH_PATHS:
        return False
    return path.startswith("/api/") or path in PROTECTED_ROOT_PATHS


def requires_websocket_authentication(path: str) -> bool:
    """Every WebSocket is a business channel unless it is an exact health probe.

    Unlike static HTTP pages, a non-/api WebSocket has no reason to be public;
    default-deny prevents a future event/agent socket from bypassing auth.
    """
    return path not in HEALTH_PATHS


def _bearer_token(headers: Iterable[tuple[bytes, bytes]]) -> str:
    for raw_name, raw_value in headers:
        if raw_name.lower() != b"authorization":
            continue
        try:
            value = raw_value.decode("latin-1").strip()
        except UnicodeDecodeError:  # pragma: no cover — latin-1 never fails
            return ""
        if value[: len(BEARER_PREFIX)].lower() == BEARER_PREFIX:
            return value[len(BEARER_PREFIX):].strip()
        return ""
    return ""


def _tokens_equal(provided: str, expected: str) -> bool:
    # Compare bytes so a non-ASCII header cannot make compare_digest raise.
    return secrets.compare_digest(provided.encode("utf-8"), expected.encode("utf-8"))


def observed_non_loopback_host(server: object) -> bool:
    """Classify a numeric ASGI destination address as externally reachable.

    TestClient uses the synthetic hostname ``testserver``; hostnames therefore
    do not trigger this fallback.  Uvicorn supplies the real local socket
    address (an IP literal), which catches direct ``uvicorn --host <LAN-IP>``
    launches even when the operator did not set MARGERITE_BIND_HOST.
    """
    if not isinstance(server, (tuple, list)) or not server:
        return False
    host = server[0]
    if not isinstance(host, str):
        return False
    try:
        ipaddress.ip_address(host.split("%", 1)[0])
    except ValueError:
        return False
    return not is_loopback_host(host)


def authorize_request(
    path: str,
    headers: Iterable[tuple[bytes, bytes]],
    environ: Mapping[str, str] | None = None,
    scope_server: object = None,
    method: str | None = None,
    websocket: bool = False,
) -> tuple[bool, str | None, int | None]:
    """Return ``(allowed, detail, http_status)`` for an HTTP request.

    ``http_status`` is ``None`` for allowed requests and for WebSocket denial
    (the ASGI layer closes with policy code 1008 instead).
    """
    needs_auth = (
        requires_websocket_authentication(path)
        if websocket else requires_authentication(path, is_cors_preflight(method, headers))
    )
    if not needs_auth:
        return True, None, None

    env = os.environ if environ is None else environ
    host = configured_bind_host(env)
    expected = configured_api_token(env)
    external_bind = not is_loopback_host(host) or observed_non_loopback_host(scope_server)

    # No token on a loopback-only, zero-config deployment: preserve existing
    # CLI, TestClient and packaged-launcher behaviour.
    if not external_bind and not expected:
        return True, None, None

    if external_bind and len(expected) < MIN_EXTERNAL_TOKEN_CHARS:
        detail = MISSING_TOKEN_DETAIL if not expected else WEAK_TOKEN_DETAIL
        return False, detail, 503

    provided = _bearer_token(headers)
    if provided and expected and _tokens_equal(provided, expected):
        return True, None, None
    return False, INVALID_TOKEN_DETAIL, 401


class BearerAuthMiddleware:
    """Small ASGI middleware covering HTTP and WebSocket routes uniformly.

    FastAPI's HTTP dependencies do not cover router-independent WebSockets or
    non-/api legacy endpoints.  ASGI middleware also ensures a future WebSocket
    route cannot accidentally bypass the bind policy.
    """

    def __init__(self, app) -> None:
        self.app = app

    async def __call__(self, scope, receive, send) -> None:
        scope_type = scope.get("type")
        if scope_type not in ("http", "websocket"):
            await self.app(scope, receive, send)
            return

        path = unquote(scope.get("path", ""))
        headers = scope.get("headers", [])
        allowed, detail, status = authorize_request(
            path, headers, scope_server=scope.get("server"),
            method=scope.get("method"), websocket=scope_type == "websocket",
        )
        if allowed:
            await self.app(scope, receive, send)
            return

        if scope_type == "websocket":
            # 1008 = policy violation; do not accept the socket first.
            await send({"type": "websocket.close", "code": 1008})
            return

        body = (
            '{"detail":'
            + _json_string(detail or INVALID_TOKEN_DETAIL)
            + "}"
        ).encode("utf-8")
        response_headers = [
            (b"content-type", b"application/json; charset=utf-8"),
            (b"content-length", str(len(body)).encode("ascii")),
            (b"cache-control", b"no-store"),
        ]
        if status == 401:
            response_headers.append(
                (b"www-authenticate", b'Bearer realm="marguerite-workbench"')
            )
        await send({
            "type": "http.response.start",
            "status": status or 401,
            "headers": response_headers,
        })
        await send({"type": "http.response.body", "body": body})


def _json_string(value: str) -> str:
    import json

    return json.dumps(value, ensure_ascii=False)
