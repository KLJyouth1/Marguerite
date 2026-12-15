"""Real ComfyUI HTTP protocol client with explicit egress safeguards.

Only the configured ComfyUI origin is contacted.  Redirects are never followed,
proxies and environment HTTP settings are ignored, DNS answers are checked on
every new connection, and private/trusted-network HTTP destinations require an
explicit operator confirmation.  Authentication values are kept out of URLs,
reprs, logs and exception text.
"""

from __future__ import annotations

import asyncio
import base64
import hashlib
import ipaddress
import json
import os
import re
import socket
import ssl
import typing
from collections.abc import Mapping, Sequence
from urllib.parse import quote, unquote, urlencode, urlsplit

import httpx

try:  # httpcore is an httpx runtime dependency; the explicit backend pins DNS checks.
    import httpcore
except ImportError:  # pragma: no cover - dependency invariant, surfaced at runtime
    httpcore = None  # type: ignore[assignment]

from opensquilla.observability.redact import scrub_text

DEFAULT_TIMEOUT_SEC = 20.0
MIN_TIMEOUT_SEC = 2.0
MAX_TIMEOUT_SEC = 120.0
DEFAULT_MAX_DOWNLOAD_BYTES = 256 * 1024 * 1024
MAX_JSON_BYTES = 16 * 1024 * 1024
MAX_ERROR_BODY_CHARS = 2000
_PROMPT_ID_RE = re.compile(r"^[A-Za-z0-9_-]{1,128}$")
_SECRET_ENV_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]{0,127}$")
_HEADER_NAME_RE = re.compile(r"^[A-Za-z0-9-]{1,64}$")
_METADATA_HOSTS = {
    "metadata",
    "metadata.google.internal",
    "metadata.azure.com",
    "169.254.169.254",
    "100.100.100.200",
    "fd00:ec2::254",
}
_ALWAYS_BLOCKED_NETWORKS = tuple(
    ipaddress.ip_network(value)
    for value in (
        "0.0.0.0/8",
        "169.254.0.0/16",
        "100.100.100.200/32",
        "192.0.0.0/24",
        "192.0.2.0/24",
        "198.18.0.0/15",
        "198.51.100.0/24",
        "203.0.113.0/24",
        "224.0.0.0/4",
        "240.0.0.0/4",
        "::/128",
        "fe80::/10",
        "ff00::/8",
        "2001:db8::/32",
        "fd00:ec2::254/128",
    )
)
_TRUSTED_PRIVATE_NETWORKS = tuple(
    ipaddress.ip_network(value)
    for value in (
        "10.0.0.0/8",
        "172.16.0.0/12",
        "192.168.0.0/16",
        "100.64.0.0/10",
        "fc00::/7",
    )
)


class ComfyClientError(RuntimeError):
    """Sanitized, machine-classifiable ComfyUI failure."""

    def __init__(
        self,
        code: str,
        message: str,
        *,
        status_code: int | None = None,
        details: dict[str, typing.Any] | None = None,
    ) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.status_code = status_code
        self.details = details or {}

    def to_payload(self) -> dict[str, typing.Any]:
        return {
            "code": self.code,
            "message": self.message,
            "statusCode": self.status_code,
            "details": self.details,
        }


def valid_secret_env_name(name: str) -> bool:
    return bool(_SECRET_ENV_RE.fullmatch(name or ""))


def _ip(value: str) -> ipaddress._BaseAddress | None:
    try:
        return ipaddress.ip_address(value.split("%", 1)[0])
    except ValueError:
        return None


def address_policy(address: str, *, allow_trusted_network: bool, scheme: str = "https") -> str:
    """Return ``loopback``/``private``/``public`` or raise for forbidden targets."""

    ip = _ip(address)
    if ip is None:
        raise ComfyClientError("COMFY_URL_INVALID", f"非法 IP 地址：{address!r}")
    mapped = getattr(ip, "ipv4_mapped", None)
    if mapped is not None:
        ip = mapped
    if any(ip in network for network in _ALWAYS_BLOCKED_NETWORKS):
        raise ComfyClientError(
            "COMFY_METADATA_OR_RESERVED_BLOCKED",
            "目标属于元数据、链路本地、保留或文档地址，已拒绝连接",
        )
    if ip.is_loopback:
        return "loopback"
    if any(ip in network for network in _TRUSTED_PRIVATE_NETWORKS):
        if scheme == "http" and not allow_trusted_network:
            raise ComfyClientError(
                "COMFY_PRIVATE_NETWORK_CONFIRMATION_REQUIRED",
                "该地址属于内网/可信网络且使用明文 HTTP；如确为你明确配置的 "
                "ComfyUI，请设置 allowTrustedNetwork=true 并确认风险",
            )
        return "private"
    if ip.is_private or ip.is_unspecified or ip.is_multicast or not ip.is_global:
        raise ComfyClientError(
            "COMFY_ADDRESS_NOT_PUBLIC_UNICAST",
            "目标不是可安全访问的公网单播地址；未识别的内网/保留地址已拒绝",
        )
    return "public"


def normalize_base_url(raw: str, *, allow_trusted_network: bool = False) -> str:
    value = str(raw or "").strip()
    if not value:
        raise ComfyClientError("COMFY_URL_REQUIRED", "baseUrl 不能为空")
    if len(value) > 2048:
        raise ComfyClientError("COMFY_URL_INVALID", "baseUrl 过长")
    if "\\" in value or any(ord(char) < 32 for char in value):
        raise ComfyClientError(
            "COMFY_URL_INVALID", "baseUrl 不允许反斜杠或控制字符"
        )
    try:
        parsed = urlsplit(value)
        _ = parsed.port  # force validation of malformed/out-of-range port
    except ValueError as exc:
        raise ComfyClientError("COMFY_URL_INVALID", "baseUrl 端口或格式非法") from exc
    if parsed.scheme not in {"http", "https"}:
        raise ComfyClientError("COMFY_URL_SCHEME", "baseUrl 只允许 http 或 https")
    if not parsed.hostname:
        raise ComfyClientError("COMFY_URL_INVALID", "baseUrl 缺少主机名")
    if parsed.username is not None or parsed.password is not None:
        raise ComfyClientError(
            "COMFY_URL_USERINFO_FORBIDDEN", "凭据必须放在鉴权配置中，不允许写进 URL"
        )
    if parsed.query or parsed.fragment:
        raise ComfyClientError("COMFY_URL_INVALID", "baseUrl 不允许 query 或 fragment")
    host = parsed.hostname.rstrip(".").casefold()
    if host in _METADATA_HOSTS:
        raise ComfyClientError(
            "COMFY_METADATA_OR_RESERVED_BLOCKED", "云元数据主机已拒绝"
        )
    for part in parsed.path.split("/"):
        if unquote(part) in {"", "."}:
            continue
        if unquote(part) == "..":
            raise ComfyClientError("COMFY_URL_INVALID", "baseUrl 路径不允许 ..")
    literal = _ip(host)
    if literal is not None:
        kind = address_policy(
            str(literal),
            allow_trusted_network=allow_trusted_network,
            scheme=parsed.scheme,
        )
        if parsed.scheme == "http" and kind == "public":
            raise ComfyClientError(
                "COMFY_INSECURE_REMOTE_HTTP", "远程公网 ComfyUI 必须使用 HTTPS"
            )
    elif parsed.scheme == "http" and host != "localhost" and not host.endswith(".localhost"):
        # A hostname may resolve to public or private addresses.  Without an
        # explicit trusted-network flag, fail closed rather than permitting
        # plaintext HTTP to an arbitrary DNS name.
        if not allow_trusted_network:
            raise ComfyClientError(
                "COMFY_INSECURE_HTTP_NEEDS_TRUST",
                "非本机主机使用 HTTP 时必须显式确认属于可信网络；公网请使用 HTTPS",
            )
    path = parsed.path.rstrip("/")
    return f"{parsed.scheme}://{parsed.netloc}{path}"


async def resolve_and_check_host(
    host: str,
    port: int,
    *,
    allow_trusted_network: bool,
    scheme: str = "https",
) -> list[str]:
    """Resolve all answers and reject if any answer violates the egress policy."""

    try:
        infos = await asyncio.to_thread(socket.getaddrinfo, host, port, type=socket.SOCK_STREAM)
    except socket.gaierror as exc:
        raise ComfyClientError("COMFY_DNS_ERROR", f"DNS 解析失败：{type(exc).__name__}") from exc
    addresses = sorted({str(info[4][0]).split("%", 1)[0] for info in infos})
    if not addresses:
        raise ComfyClientError("COMFY_DNS_EMPTY", "DNS 未返回可用地址")
    kinds = {
        address_policy(
            address, allow_trusted_network=allow_trusted_network, scheme=scheme
        )
        for address in addresses
    }
    if "public" in kinds and len(kinds) > 1:
        raise ComfyClientError(
            "COMFY_DNS_MIXED_ADDRESSES_BLOCKED",
            "同一主机同时解析到公网与内网地址，为防 DNS rebinding 已拒绝",
        )
    if scheme == "http" and "public" in kinds:
        raise ComfyClientError(
            "COMFY_INSECURE_REMOTE_HTTP", "DNS 解析到公网地址，明文 HTTP 已拒绝"
        )
    return addresses


class ValidatedNetworkBackend:
    """httpcore network backend that validates the actual DNS answer pre-connect."""

    def __init__(self, *, allow_trusted_network: bool, scheme: str) -> None:
        self.allow_trusted_network = allow_trusted_network
        self.scheme = scheme
        self._inner = httpcore.AnyIOBackend() if httpcore is not None else None

    async def connect_tcp(
        self,
        host: str,
        port: int,
        timeout: float | None = None,
        local_address: str | None = None,
        socket_options: typing.Iterable[typing.Any] | None = None,
    ) -> typing.Any:
        addresses = await resolve_and_check_host(
            host,
            port,
            allow_trusted_network=self.allow_trusted_network,
            scheme=self.scheme,
        )
        if self._inner is None:
            raise ComfyClientError("COMFY_HTTPCORE_UNAVAILABLE", "httpcore 不可用")
        last_error: OSError | None = None
        for address in addresses:
            try:
                return await self._inner.connect_tcp(
                    address,
                    port,
                    timeout=timeout,
                    local_address=local_address,
                    socket_options=socket_options,
                )
            except OSError as exc:
                last_error = exc
        raise ComfyClientError(
            "COMFY_CONNECT_FAILED",
            f"无法连接已校验地址：{type(last_error).__name__ if last_error else 'unknown'}",
        ) from last_error


class _ValidatedAsyncTransport(httpx.AsyncHTTPTransport):
    def __init__(self, *, allow_trusted_network: bool, scheme: str) -> None:
        if httpcore is None:
            raise ComfyClientError("COMFY_HTTPCORE_UNAVAILABLE", "httpcore 不可用")
        super().__init__(verify=True, trust_env=False)
        # The constructor above creates an unused pool; replace it before any
        # request so every socket uses the validating resolver.  No socket has
        # been opened by the unused pool.
        self._pool = httpcore.AsyncConnectionPool(
            ssl_context=ssl.create_default_context(),
            network_backend=ValidatedNetworkBackend(
                allow_trusted_network=allow_trusted_network, scheme=scheme
            ),
            max_connections=10,
            max_keepalive_connections=5,
            http1=True,
            http2=False,
            retries=0,
        )


def redact_payload(value: typing.Any, secrets: Sequence[str] = ()) -> typing.Any:
    """Recursively mask auth-like keys and exact credential values."""

    secret_values = [item for item in secrets if isinstance(item, str) and len(item) >= 4]

    def scrub_string(text: str) -> str:
        result = scrub_text(text)
        for secret in secret_values:
            result = result.replace(secret, "[redacted]")
        return result

    def walk(item: typing.Any, key: str = "") -> typing.Any:
        if isinstance(item, Mapping):
            output: dict[str, typing.Any] = {}
            for raw_key, child in item.items():
                child_key = str(raw_key)
                normalized = child_key.casefold().replace("-", "_")
                if normalized in {
                    "authorization",
                    "cookie",
                    "api_key",
                    "apikey",
                    "secret",
                    "secret_env",
                    "secret_enc",
                    "password",
                    "access_token",
                    "refresh_token",
                    "credential",
                    "credentials",
                } or normalized.endswith(("_token", "_secret", "_password", "_api_key")):
                    output[child_key] = "[redacted]"
                else:
                    output[child_key] = walk(child, child_key)
            return output
        if isinstance(item, list):
            return [walk(child, key) for child in item]
        if isinstance(item, tuple):
            return [walk(child, key) for child in item]
        if isinstance(item, str):
            return scrub_string(item)
        if isinstance(item, (int, float, bool)) or item is None:
            return item
        return scrub_string(str(item))

    return walk(value)


def prompt_id_is_valid(prompt_id: str) -> bool:
    return bool(_PROMPT_ID_RE.fullmatch(prompt_id or ""))


class ComfyClient:
    """One endpoint; secrets are resolved per client and never stored in URLs."""

    def __init__(
        self,
        endpoint: Mapping[str, typing.Any],
        *,
        transport: httpx.AsyncBaseTransport | None = None,
        max_download_bytes: int = DEFAULT_MAX_DOWNLOAD_BYTES,
    ) -> None:
        self.endpoint = dict(endpoint)
        self.endpoint_id = str(self.endpoint.get("id") or "")
        self.base_url = normalize_base_url(
            str(self.endpoint.get("baseUrl") or ""),
            allow_trusted_network=bool(self.endpoint.get("allowTrustedNetwork")),
        )
        self.timeout_sec = float(self.endpoint.get("timeoutSec") or DEFAULT_TIMEOUT_SEC)
        self.max_download_bytes = max_download_bytes
        self._transport = transport
        self._client: httpx.AsyncClient | None = None
        self._secrets: list[str] = []

    @property
    def secrets(self) -> list[str]:
        """Live credential values for sanitizing persisted upstream errors."""

        return list(self._secrets)

    async def __aenter__(self) -> ComfyClient:
        timeout = httpx.Timeout(
            self.timeout_sec,
            connect=min(10.0, self.timeout_sec),
            read=self.timeout_sec,
            write=self.timeout_sec,
            pool=min(10.0, self.timeout_sec),
        )
        transport = self._transport or _ValidatedAsyncTransport(
            allow_trusted_network=bool(self.endpoint.get("allowTrustedNetwork")),
            scheme=urlsplit(self.base_url).scheme,
        )
        self._client = httpx.AsyncClient(
            timeout=timeout,
            transport=transport,
            trust_env=False,
            follow_redirects=False,
            headers=self._auth_headers(),
        )
        return self

    async def __aexit__(self, *_exc: typing.Any) -> None:
        if self._client is not None:
            await self._client.aclose()
            self._client = None

    def _auth_headers(self) -> dict[str, str]:
        auth = self.endpoint.get("auth")
        auth = auth if isinstance(auth, Mapping) else {}
        auth_type = str(auth.get("type") or "none")
        if auth_type == "none":
            return {}
        secret = str(auth.get("secret") or "")
        if not secret:
            env_name = str(auth.get("secretEnv") or "")
            if env_name:
                if not valid_secret_env_name(env_name):
                    raise ComfyClientError("COMFY_AUTH_ENV_INVALID", "鉴权环境变量名非法")
                secret = os.environ.get(env_name, "")
        if not secret:
            raise ComfyClientError(
                "COMFY_AUTH_SECRET_MISSING", "端点已启用鉴权，但未配置密钥或环境变量"
            )
        try:
            secret.encode("ascii")
        except UnicodeEncodeError as exc:
            raise ComfyClientError("COMFY_AUTH_SECRET_INVALID", "鉴权密钥必须是 ASCII") from exc
        self._secrets = [secret]
        if auth_type == "bearer":
            return {"Authorization": f"Bearer {secret}"}
        if auth_type == "basic":
            username = str(auth.get("username") or "")
            token = base64.b64encode(f"{username}:{secret}".encode()).decode("ascii")
            self._secrets.append(token)
            return {"Authorization": f"Basic {token}"}
        if auth_type == "api_key":
            header = str(auth.get("headerName") or "X-API-Key")
            if not _HEADER_NAME_RE.fullmatch(header):
                raise ComfyClientError("COMFY_AUTH_HEADER_INVALID", "鉴权头名称非法")
            return {header: secret}
        raise ComfyClientError("COMFY_AUTH_TYPE_INVALID", f"不支持的鉴权类型：{auth_type}")

    def _url(self, path: str, *, query: Mapping[str, str] | None = None) -> str:
        if not path.startswith("/") or path.startswith("//"):
            raise ComfyClientError("COMFY_REQUEST_PATH_INVALID", "请求路径必须是单斜杠绝对路径")
        url = self.base_url + path
        if query:
            url += "?" + urlencode(query)
        return url

    def _error_for_response(self, response: httpx.Response, path: str) -> ComfyClientError:
        status = response.status_code
        if 300 <= status < 400:
            return ComfyClientError(
                "COMFY_REDIRECT_BLOCKED",
                "ComfyUI 返回重定向；为防 SSRF 不自动跟随，请直接配置最终地址",
                status_code=status,
                details={"path": path},
            )
        if status in {401, 403}:
            return ComfyClientError(
                "COMFY_AUTH_FAILED",
                f"ComfyUI 鉴权失败（HTTP {status}）；请检查鉴权配置",
                status_code=status,
            )
        if status == 404:
            return ComfyClientError(
                "COMFY_HTTP_404", f"ComfyUI 路径或 prompt 不存在（HTTP 404）：{path}",
                status_code=status,
            )
        if status in {408, 504}:
            return ComfyClientError(
                "COMFY_TIMEOUT", f"ComfyUI 请求超时（HTTP {status}）", status_code=status
            )
        if status in {502, 503}:
            return ComfyClientError(
                "COMFY_UNAVAILABLE",
                f"ComfyUI 或其代理暂时不可用（HTTP {status}）：{path}",
                status_code=status,
            )
        if status == 429:
            return ComfyClientError(
                "COMFY_RATE_LIMITED", "ComfyUI 限流（HTTP 429）", status_code=status
            )
        return ComfyClientError(
            "COMFY_HTTP_ERROR", f"ComfyUI 返回 HTTP {status}：{path}", status_code=status
        )

    async def _read_limited(self, response: httpx.Response, limit: int) -> bytes:
        declared = response.headers.get("content-length")
        if declared:
            try:
                if int(declared) > limit:
                    raise ComfyClientError(
                        "COMFY_JSON_TOO_LARGE", f"ComfyUI 响应超过 {limit} 字节上限"
                    )
            except ValueError as exc:
                raise ComfyClientError("COMFY_RESPONSE_INVALID", "非法 Content-Length") from exc
        chunks: list[bytes] = []
        total = 0
        async for chunk in response.aiter_bytes():
            total += len(chunk)
            if total > limit:
                raise ComfyClientError(
                    "COMFY_JSON_TOO_LARGE", f"ComfyUI 响应超过 {limit} 字节上限"
                )
            chunks.append(chunk)
        return b"".join(chunks)

    async def _request(
        self,
        method: str,
        path: str,
        *,
        json_body: typing.Any = None,
        query: Mapping[str, str] | None = None,
    ) -> httpx.Response:
        if self._client is None:
            raise ComfyClientError("COMFY_CLIENT_NOT_OPEN", "HTTP 客户端尚未打开")
        url = self._url(path, query=query)
        request = self._client.build_request(method, url, json=json_body)
        try:
            response = await self._client.send(request, stream=True)
        except httpx.TimeoutException as exc:
            raise ComfyClientError(
                "COMFY_TIMEOUT", f"ComfyUI 请求超时：{type(exc).__name__}"
            ) from exc
        except ComfyClientError:
            raise
        except httpx.HTTPError as exc:
            text = redact_payload(f"{type(exc).__name__}: {exc}", self._secrets)
            raise ComfyClientError("COMFY_NETWORK_ERROR", str(text)[:500]) from exc
        try:
            body = await self._read_limited(response, MAX_JSON_BYTES)
            buffered = httpx.Response(
                response.status_code,
                headers=response.headers,
                content=body,
                request=request,
            )
            if response.status_code >= 300:
                error = self._error_for_response(buffered, path)
                if response.status_code == 400 and path == "/prompt":
                    try:
                        raw = buffered.json()
                    except ValueError:
                        raw = None
                    if isinstance(raw, Mapping):
                        error.code = "COMFY_PROMPT_REJECTED"
                        error.message = "ComfyUI 拒绝了工作流（/prompt 400）"
                        error.details = {
                            "response": redact_payload(raw, self._secrets),
                            "body": redact_payload(
                                buffered.text[:MAX_ERROR_BODY_CHARS], self._secrets
                            ),
                        }
                raise error
            return buffered
        except ComfyClientError:
            raise
        except httpx.TimeoutException as exc:
            raise ComfyClientError("COMFY_TIMEOUT", "读取 ComfyUI 响应超时") from exc
        except httpx.HTTPError as exc:
            raise ComfyClientError(
                "COMFY_NETWORK_ERROR", f"读取 ComfyUI 响应失败：{type(exc).__name__}"
            ) from exc
        finally:
            await response.aclose()

    async def _json(
        self, method: str, path: str, *, json_body: typing.Any = None
    ) -> dict[str, typing.Any]:
        response = await self._request(method, path, json_body=json_body)
        if len(response.content) > MAX_JSON_BYTES:
            raise ComfyClientError("COMFY_JSON_TOO_LARGE", "ComfyUI JSON 响应超过大小限制")
        try:
            data = response.json()
        except ValueError as exc:
            raise ComfyClientError("COMFY_BAD_JSON", "ComfyUI 返回了非 JSON 响应") from exc
        if not isinstance(data, dict):
            raise ComfyClientError("COMFY_BAD_JSON", "ComfyUI JSON 顶层必须是对象")
        return data

    async def system_stats(self) -> dict[str, typing.Any]:
        return await self._json("GET", "/system_stats")

    async def object_info(self) -> dict[str, typing.Any]:
        return await self._json("GET", "/object_info")

    async def test_connection(self) -> dict[str, typing.Any]:
        stats = await self.system_stats()
        info = await self.object_info()
        system = stats.get("system") if isinstance(stats.get("system"), Mapping) else {}
        return {
            "ok": True,
            "systemStats": redact_payload(stats, self._secrets),
            "version": system.get("comfyui_version") or system.get("app_version") or "",
            "objectInfoNodes": len(info),
            "objectInfoSha256": hashlib.sha256(
                json.dumps(info, sort_keys=True, default=str).encode("utf-8")
            ).hexdigest(),
        }

    async def submit_prompt(self, workflow: Mapping[str, typing.Any]) -> dict[str, typing.Any]:
        data = await self._json("POST", "/prompt", json_body={"prompt": workflow})
        prompt_id = str(data.get("prompt_id") or "")
        if not prompt_id_is_valid(prompt_id):
            raise ComfyClientError(
                "COMFY_PROMPT_ID_MISSING", "/prompt 成功响应缺少合法 prompt_id",
                details={"response": redact_payload(data, self._secrets)},
            )
        return data

    async def queue(self) -> dict[str, typing.Any]:
        return await self._json("GET", "/queue")

    async def history(self, prompt_id: str) -> dict[str, typing.Any] | None:
        if not prompt_id_is_valid(prompt_id):
            raise ComfyClientError("COMFY_PROMPT_ID_INVALID", "prompt_id 非法")
        data = await self._json("GET", f"/history/{quote(prompt_id, safe='')}")
        entry = data.get(prompt_id)
        return dict(entry) if isinstance(entry, Mapping) else None

    async def delete_from_queue(self, prompt_id: str) -> dict[str, typing.Any]:
        if not prompt_id_is_valid(prompt_id):
            raise ComfyClientError("COMFY_PROMPT_ID_INVALID", "prompt_id 非法")
        response = await self._request("POST", "/queue", json_body={"delete": [prompt_id]})
        try:
            data = response.json()
        except ValueError:
            data = {}
        return data if isinstance(data, dict) else {}

    async def interrupt(self) -> dict[str, typing.Any]:
        return await self._json("POST", "/interrupt", json_body={})

    async def view(self, query: Mapping[str, str]) -> tuple[bytes, str]:
        if self._client is None:
            raise ComfyClientError("COMFY_CLIENT_NOT_OPEN", "HTTP 客户端尚未打开")
        allowed = {"filename", "subfolder", "type"}
        params = {key: str(query[key]) for key in allowed if query.get(key) is not None}
        if "filename" not in params or "type" not in params:
            raise ComfyClientError("COMFY_VIEW_QUERY_INVALID", "/view 缺少 filename/type")
        url = self._url("/view", query=params)
        try:
            async with self._client.stream("GET", url) as response:
                if response.status_code >= 300:
                    await response.aread()
                    raise self._error_for_response(response, "/view")
                content_length = response.headers.get("content-length")
                if content_length:
                    try:
                        declared = int(content_length)
                    except ValueError as exc:
                        raise ComfyClientError(
                            "COMFY_DOWNLOAD_SIZE_INVALID", "非法 Content-Length"
                        ) from exc
                    if declared > self.max_download_bytes:
                        raise ComfyClientError(
                            "COMFY_DOWNLOAD_TOO_LARGE",
                            f"产物超过 {self.max_download_bytes} 字节上限（响应声明）",
                        )
                chunks: list[bytes] = []
                total = 0
                async for chunk in response.aiter_bytes():
                    total += len(chunk)
                    if total > self.max_download_bytes:
                        raise ComfyClientError(
                            "COMFY_DOWNLOAD_TOO_LARGE",
                            f"产物超过 {self.max_download_bytes} 字节上限",
                        )
                    chunks.append(chunk)
                content_type = response.headers.get("content-type", "")
                return b"".join(chunks), content_type.split(";", 1)[0].strip().lower()
        except ComfyClientError:
            raise
        except httpx.TimeoutException as exc:
            raise ComfyClientError("COMFY_TIMEOUT", "下载产物超时") from exc
        except httpx.HTTPError as exc:
            raise ComfyClientError(
                "COMFY_DOWNLOAD_FAILED", f"下载产物失败：{type(exc).__name__}"
            ) from exc
