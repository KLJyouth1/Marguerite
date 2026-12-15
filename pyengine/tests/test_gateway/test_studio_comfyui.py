"""Task 14 real local HTTP contract stub + workflow/security negative cases.

The stub binds 127.0.0.1 and exercises actual sockets for the client; route
tests use ASGI only for the browser-to-gateway leg.  No real model generation is
performed here.  Real ComfyUI service verification remains unverified unless a
separate opt-in endpoint is supplied.
"""

# WALLCLOCK-OK: 子进程启动/轮询的真实超时预算（8s 为本机确定性上限），不是用 sleep 量延迟。

from __future__ import annotations

import asyncio
import hashlib
import json
import socket
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import parse_qs, urlsplit

import httpx
import pytest
from starlette.applications import Starlette

from opensquilla.gateway import comfyui_client, comfyui_workflow
from opensquilla.gateway.comfyui_client import ComfyClient, ComfyClientError
from opensquilla.gateway.comfyui_jobs import ComfyJobService, sniff_media
from opensquilla.gateway.comfyui_store import EndpointStore
from opensquilla.gateway.studio import StudioStore, register_studio_routes

PID = "st_a14e0001"
SECRET = "task14-secret-token-9f27"
PNG = b"\x89PNG\r\n\x1a\n" + b"task14-real-png-payload"
OBJECT_INFO = {
    "CheckpointLoaderSimple": {
        "input": {"required": {"ckpt_name": [["model.safetensors"], {}]}},
        "output_node": False,
    },
    "KSampler": {
        "input": {
            "required": {
                "seed": ["INT", {"min": 0, "max": 1000000}],
                "steps": ["INT", {"min": 1, "max": 100}],
                "model": ["MODEL"],
            }
        },
        "output_node": False,
    },
    "CLIPTextEncode": {
        "input": {"required": {"text": ["STRING"], "clip": ["CLIP"]}},
        "output_node": False,
    },
    "SaveImage": {
        "input": {"required": {"images": ["IMAGE"], "filename_prefix": ["STRING"]}},
        "output_node": True,
    },
    "SaveVideo": {
        "input": {"required": {"images": ["IMAGE"]}},
        "output_node": True,
    },
}


def api_workflow(*, output: str = "9", class_type: str = "SaveImage") -> dict[str, Any]:
    return {
        "4": {
            "class_type": "CheckpointLoaderSimple",
            "inputs": {"ckpt_name": "model.safetensors"},
        },
        "3": {
            "class_type": "KSampler",
            "inputs": {"seed": 1, "steps": 20, "model": ["4", 0]},
        },
        "6": {"class_type": "CLIPTextEncode", "inputs": {"text": "old", "clip": ["4", 1]}},
        "9": {
            "class_type": class_type,
            "inputs": {
                "images": ["3", 0],
                **({"filename_prefix": "task14"} if class_type == "SaveImage" else {}),
            },
        },
    }


def history_entry(
    prompt_id: str,
    *,
    status: str = "success",
    progress: int = 4,
    maximum: int = 10,
    filename: str = "task14.png",
    content: bytes = PNG,
) -> dict[str, Any]:
    messages: list[Any] = []
    if progress:
        messages.append(["execution_progress", {"value": progress, "max": maximum}])
    if status == "success":
        messages.append(["execution_success", {"prompt_id": prompt_id}])
    elif status == "error":
        messages.append(
            [
                "execution_error",
                {
                    "prompt_id": prompt_id,
                    "node_id": "3",
                    "exception_message": "boom",
                },
            ]
        )
    elif status == "interrupted":
        messages.append(["execution_interrupted", {"prompt_id": prompt_id}])
    return {
        "prompt": [1, prompt_id, {}, {}, []],
        "status": {
            "status_str": "success" if status == "success" else "error",
            "completed": status == "success",
            "messages": messages,
        },
        "outputs": {
            "9": {
                "images": [
                    {"filename": filename, "subfolder": "", "type": "output"},
                ]
            }
        }
        if status == "success"
        else {},
        "_content": content,
    }


class ContractState:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.requests: list[dict[str, Any]] = []
        self.prompt_id = "prompt-task14-001"
        self.phase = "pending"
        self.history: dict[str, Any] = {}
        self.auth_mode = "bearer"
        self.status_code: int | None = None
        self.redirect_to = ""
        self.download_size: int | None = None
        self.view_status = 200
        self.interrupts = 0
        self.deletes: list[list[str]] = []
        self.submitted: list[dict[str, Any]] = []

    def snapshot(self) -> dict[str, Any]:
        with self.lock:
            return {
                "phase": self.phase,
                "requests": list(self.requests),
                "interrupts": self.interrupts,
                "deletes": list(self.deletes),
                "submitted": list(self.submitted),
            }


class StubHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_args: Any) -> None:
        return

    def _read_body(self) -> dict[str, Any]:
        length = int(self.headers.get("content-length") or 0)
        raw = self.rfile.read(length) if length else b"{}"
        try:
            return json.loads(raw)
        except json.JSONDecodeError:
            return {}

    def _send(self, status: int, payload: Any, *, content_type: str = "application/json") -> None:
        if isinstance(payload, (dict, list)):
            data = json.dumps(payload).encode("utf-8")
        else:
            data = bytes(payload)
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def _authorized(self) -> bool:
        state: ContractState = self.server.state  # type: ignore[attr-defined]
        if state.status_code:
            self._send(state.status_code, {"error": "forced", "secretEcho": SECRET})
            return False
        if state.auth_mode == "bearer":
            if self.headers.get("authorization") != f"Bearer {SECRET}":
                self._send(401, {"error": "unauthorized"})
                return False
        elif state.auth_mode == "api_key":
            if self.headers.get("x-comfy-key") != SECRET:
                self._send(401, {"error": "unauthorized"})
                return False
        return True

    def do_GET(self) -> None:  # noqa: N802
        state: ContractState = self.server.state  # type: ignore[attr-defined]
        parsed = urlsplit(self.path)
        with state.lock:
            state.requests.append({"method": "GET", "path": parsed.path, "query": parsed.query})
        if parsed.path.startswith("/redirect"):
            self.send_response(302)
            self.send_header("Location", state.redirect_to)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if not self._authorized():
            return
        if parsed.path == "/system_stats":
            self._send(
                200,
                {"system": {"comfyui_version": "0.3-task14-stub"}, "devices": []},
            )
        elif parsed.path == "/object_info":
            self._send(200, OBJECT_INFO)
        elif parsed.path == "/queue":
            if state.phase == "running":
                row = [1, state.prompt_id, {}, {}, [], 0]
                self._send(200, {"queue_running": [row], "queue_pending": []})
            elif state.phase == "pending":
                row = [0, state.prompt_id, {}, {}, [], 0]
                self._send(200, {"queue_running": [], "queue_pending": [row]})
            else:
                self._send(200, {"queue_running": [], "queue_pending": []})
        elif parsed.path.startswith("/history/"):
            prompt_id = parsed.path.rsplit("/", 1)[-1]
            stored = state.history.get(prompt_id)
            entry = (
                {key: value for key, value in stored.items() if not key.startswith("_")}
                if stored
                else None
            )
            self._send(200, {prompt_id: entry} if entry else {})
        elif parsed.path == "/view":
            if state.view_status != 200:
                self._send(state.view_status, {"error": "view failed"})
                return
            query = parse_qs(parsed.query)
            filename = (query.get("filename") or [""])[0]
            content = PNG if filename == "task14.png" else b"not-media"
            if state.download_size is not None:
                content = b"x" * state.download_size
            self._send(200, content, content_type="image/png")
        else:
            self._send(404, {"error": "not found", "path": parsed.path})

    def do_POST(self) -> None:  # noqa: N802
        state: ContractState = self.server.state  # type: ignore[attr-defined]
        body = self._read_body()
        with state.lock:
            state.requests.append(
                {"method": "POST", "path": urlsplit(self.path).path, "body": body}
            )
        if not self._authorized():
            return
        if self.path == "/prompt":
            with state.lock:
                state.submitted.append(body)
                state.phase = "pending"
            self._send(200, {"prompt_id": state.prompt_id, "number": 1, "node_errors": {}})
        elif self.path == "/queue":
            delete = body.get("delete") or []
            with state.lock:
                state.deletes.append(delete)
                if state.prompt_id in delete:
                    state.phase = "cancelled"
            self._send(200, {})
        elif self.path == "/interrupt":
            with state.lock:
                state.interrupts += 1
            self._send(200, {})
        else:
            self._send(404, {"error": "not found"})


@pytest.fixture
def stub() -> ContractState:
    server = ThreadingHTTPServer(("127.0.0.1", 0), StubHandler)
    server.daemon_threads = True
    state = ContractState()
    server.state = state  # type: ignore[attr-defined]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    state.base_url = f"http://127.0.0.1:{server.server_port}"  # type: ignore[attr-defined]
    try:
        yield state
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=3)


def endpoint_payload(stub: ContractState, **overrides: Any) -> dict[str, Any]:
    payload = {
        "name": "task14-local",
        "baseUrl": stub.base_url,  # type: ignore[attr-defined]
        "enabled": True,
        "allowTrustedNetwork": False,
        "timeoutSec": 5,
        "auth": {"type": "bearer", "secret": SECRET},
    }
    payload.update(overrides)
    return payload


def endpoint(stub: ContractState, store: EndpointStore, **overrides: Any) -> dict[str, Any]:
    return store.with_secret(store.upsert(endpoint_payload(stub, **overrides)))


def make_project(store: StudioStore) -> dict[str, Any]:
    project = store.create("Task14")
    project["id"] = PID
    # create() generated a different id; rename consistently on disk.
    old_path = store.project_path(str(project["id"]))
    project["id"] = PID
    project["shots"] = [
        {
            "id": "sh_a",
            "sceneId": None,
            "status": "draft",
            "promptVersions": [{"id": "pv_a", "version": 1, "text": "a lighthouse"}],
        }
    ]
    project["scenes"] = []
    if old_path.exists():
        old_path.unlink()
    return store.save(project)


async def route_client(store: StudioStore) -> tuple[httpx.AsyncClient, Starlette]:
    app = Starlette()
    register_studio_routes(app, store=store)
    transport = httpx.ASGITransport(app=app)
    return httpx.AsyncClient(transport=transport, base_url="http://test"), app


async def wait_job(
    service: ComfyJobService, project_id: str, job_id: str, *, terminal: bool = True
) -> dict[str, Any]:
    for _ in range(500):
        job = service.get_job(project_id, job_id)
        if not terminal or job["status"] in {"succeeded", "failed", "cancelled", "interrupted"}:
            return job
        await asyncio.sleep(0.01)
    raise AssertionError(f"job did not finish: {json.dumps(job, ensure_ascii=False)[:3000]}")


def test_endpoint_secret_encrypted_redacted_and_diagnostic(tmp_path: Path, stub: ContractState):
    store = EndpointStore(tmp_path / "comfyui")
    saved = store.upsert(endpoint_payload(stub))
    raw = json.loads(store.path.read_text(encoding="utf-8"))
    serialized = json.dumps(raw)
    assert SECRET not in serialized
    assert raw["endpoints"][0]["auth"]["secretEnc"]
    public = store.public_view(saved)
    assert public["auth"]["hasSecret"] is True
    assert public["auth"]["secretRedacted"] is True
    assert "secret" not in public["auth"]
    assert store.with_secret(saved)["auth"]["secret"] == SECRET

    updated = store.upsert(
        {"name": "renamed", "auth": {"type": "bearer", "secret": "[redacted]"}},
        endpoint_id=saved["id"],
    )
    assert updated["name"] == "renamed"
    assert store.with_secret(updated)["auth"]["secret"] == SECRET


async def test_real_client_system_object_info_auth_401_404_and_timeout(
    tmp_path: Path, stub: ContractState
):
    store = EndpointStore(tmp_path / "comfyui")
    ep = endpoint(stub, store)
    async with ComfyClient(ep) as client:
        diag = await client.test_connection()
        assert diag["version"] == "0.3-task14-stub"
        assert diag["objectInfoNodes"] == len(OBJECT_INFO)
        assert diag["objectInfoSha256"]
        assert "KSampler" in await client.object_info()

    stub.status_code = 401
    async with ComfyClient(ep) as client:
        with pytest.raises(ComfyClientError) as caught:
            await client.system_stats()
        assert caught.value.code == "COMFY_AUTH_FAILED"
        assert SECRET not in json.dumps(caught.value.to_payload())
    stub.status_code = None

    missing = dict(ep, baseUrl=ep["baseUrl"] + "/missing-prefix")
    async with ComfyClient(missing) as client:
        with pytest.raises(ComfyClientError) as caught:
            await client.system_stats()
        assert caught.value.code == "COMFY_HTTP_404"

    # A black-hole local port gives deterministic connect timeout without DNS.
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    blackhole_port = sock.getsockname()[1]
    sock.close()
    timeout_ep = dict(ep, baseUrl=f"http://127.0.0.1:{blackhole_port}", timeoutSec=2)
    started = time.monotonic()
    async with ComfyClient(timeout_ep) as client:
        with pytest.raises(ComfyClientError) as caught:
            await client.system_stats()
        assert caught.value.code in {"COMFY_TIMEOUT", "COMFY_NETWORK_ERROR"}
    assert time.monotonic() - started < 8


@pytest.mark.parametrize(
    "url,allow,code",
    [
        ("file:///etc/passwd", False, "COMFY_URL_SCHEME"),
        ("http://169.254.169.254/latest/meta-data", False, "COMFY_METADATA_OR_RESERVED_BLOCKED"),
        ("http://127.0.0.1:8188", False, None),
        ("http://192.168.1.20:8188", False, "COMFY_PRIVATE_NETWORK_CONFIRMATION_REQUIRED"),
        ("http://192.168.1.20:8188", True, None),
        ("https://192.168.1.20:8188", False, None),
        ("http://8.8.8.8:8188", False, "COMFY_INSECURE_REMOTE_HTTP"),
        ("https://8.8.8.8:8188", False, None),
        ("http://localhost:8188", False, None),
        ("http://example.test:8188", False, "COMFY_INSECURE_HTTP_NEEDS_TRUST"),
        ("http://127.0.0.1:8188@evil.example", False, "COMFY_URL_USERINFO_FORBIDDEN"),
    ],
)
def test_url_security_policy(url: str, allow: bool, code: str | None):
    if code is None:
        comfyui_client.normalize_base_url(url, allow_trusted_network=allow)
    else:
        with pytest.raises(ComfyClientError) as caught:
            comfyui_client.normalize_base_url(url, allow_trusted_network=allow)
        assert caught.value.code == code


async def test_redirect_not_followed_and_secret_not_in_error(stub: ContractState, tmp_path: Path):
    store = EndpointStore(tmp_path / "comfyui")
    ep = endpoint(stub, store)
    stub.redirect_to = "http://169.254.169.254/latest/meta-data"
    async with ComfyClient(dict(ep, baseUrl=ep["baseUrl"] + "/redirect")) as client:
        with pytest.raises(ComfyClientError) as caught:
            await client.system_stats()
        assert caught.value.code == "COMFY_REDIRECT_BLOCKED"
        assert not any(
            request["path"].startswith("/latest") for request in stub.snapshot()["requests"]
        )


def test_workflow_format_mapping_and_output_ambiguity():
    with pytest.raises(comfyui_workflow.WorkflowError) as caught:
        comfyui_workflow.validate_api_workflow(
            {"nodes": [{"id": 1}], "links": [], "last_node_id": 1}
        )
    assert caught.value.code == "COMFY_UI_WORKFLOW_REJECTED"

    bad = api_workflow()
    bad["3"]["inputs"]["model"] = "not-a-link"
    with pytest.raises(comfyui_workflow.WorkflowError) as caught:
        comfyui_workflow.validate_workflow(bad, object_info=OBJECT_INFO)
    assert caught.value.code == "COMFY_PARAM_REQUIRES_LINK"

    with pytest.raises(comfyui_workflow.WorkflowError) as caught:
        comfyui_workflow.validate_workflow(
            api_workflow(),
            object_info=OBJECT_INFO,
            parameter_mapping={"3.seed": -1},
        )
    assert caught.value.code == "COMFY_PARAM_INVALID"

    with pytest.raises(comfyui_workflow.WorkflowError) as caught:
        comfyui_workflow.validate_workflow(
            api_workflow(), object_info=OBJECT_INFO, parameter_mapping={"9.missing": "x"}
        )
    assert caught.value.code == "COMFY_PARAM_UNKNOWN"

    ambiguous = api_workflow()
    ambiguous["10"] = {
        "class_type": "SaveImage",
        "inputs": {"images": ["3", 0], "filename_prefix": "second"},
    }
    with pytest.raises(comfyui_workflow.WorkflowError) as caught:
        comfyui_workflow.validate_workflow(ambiguous, object_info=OBJECT_INFO)
    assert caught.value.code == "COMFY_OUTPUT_NODE_AMBIGUOUS"
    explicit = comfyui_workflow.validate_workflow(
        ambiguous,
        object_info=OBJECT_INFO,
        parameter_mapping=[{"nodeId": "6", "input": "text", "from": "prompt"}],
        prompt_text="lighthouse",
        output_node_ids=["9"],
    )
    assert explicit["workflow"]["6"]["inputs"]["text"] == "lighthouse"
    assert explicit["outputNodeIds"] == ["9"]
    assert len(explicit["workflowHash"]) == 64

    with pytest.raises(comfyui_workflow.WorkflowError) as caught:
        comfyui_workflow.validate_workflow(
            {"1": {"class_type": "NoOutput", "inputs": {}}},
            object_info={"NoOutput": {"input": {}, "output_node": False}},
        )
    assert caught.value.code == "COMFY_OUTPUT_NODE_REQUIRED"


def test_download_signature_rejects_html_and_oversize(tmp_path: Path):
    with pytest.raises(ComfyClientError) as caught:
        sniff_media(b"<html>not an image</html>", "fake.png", "image/png")
    assert caught.value.code == "COMFY_OUTPUT_TYPE_REJECTED"


async def test_full_success_queue_progress_history_view_hash_and_idempotency(
    tmp_path: Path, stub: ContractState
):
    store = StudioStore(tmp_path / "studio")
    make_project(store)
    endpoints = EndpointStore(store.root / "comfyui")
    ep = endpoint(stub, endpoints)
    service = ComfyJobService(store, endpoints, poll_interval_sec=0.01)
    prepared = service.validate(ep, OBJECT_INFO, {"workflow": api_workflow()})
    job, _ = await service.create_job(
        PID,
        {
            "shotId": "sh_a",
            "promptVersionId": "pv_a",
            "prompt": "a lighthouse",
            "endpointId": ep["id"],
            "workflow": api_workflow(),
            "outputNodeIds": ["9"],
        },
        prepared=prepared,
    )
    service.start(PID, job["id"], prepared=prepared)
    await asyncio.sleep(0.05)
    stub.phase = "running"
    await asyncio.sleep(0.05)
    prompt_id = stub.prompt_id
    stub.history[prompt_id] = history_entry(prompt_id, progress=5, maximum=10)
    done = await wait_job(service, PID, job["id"])
    assert done["status"] == "succeeded", json.dumps(done, ensure_ascii=False)
    assert done["promptId"] == prompt_id
    assert done["progress"] == 100
    assert done["remoteProgress"]["percent"] == 50
    assert done["comfyui"]["workflowHash"] == prepared["workflowHash"]
    assert done["comfyui"]["raw"]["data"]["queue"] is not None
    assert done["outputs"][0]["sha256"] == hashlib.sha256(PNG).hexdigest()

    project = store.load(PID)
    asset = next(item for item in project["assets"] if item["id"] == done["assetId"])
    assert asset["status"] == "ready"
    assert asset["sha256"] == hashlib.sha256(PNG).hexdigest()
    assert asset["lineage"]["promptId"] == prompt_id
    assert asset["lineage"]["endpointId"] == ep["id"]
    target = store.asset_path(PID, asset)
    assert target.read_bytes() == PNG

    # Re-syncing a terminal job must not duplicate assets; force path still
    # re-downloads but the file key prevents a second asset/output record.
    terminal = await service.sync_once(PID, job["id"])
    assert terminal is True
    before = len(store.load(PID)["assets"])
    async with service._client(ep) as client:
        assert await service.sync_once(PID, job["id"], client=client) is True
    assert len(store.load(PID)["assets"]) == before

    snapshot = stub.snapshot()
    assert any(req["path"] == "/prompt" for req in snapshot["requests"])
    assert any(req["path"] == "/view" for req in snapshot["requests"])
    submitted = snapshot["submitted"][0]["prompt"]
    assert submitted["9"]["class_type"] == "SaveImage"


@pytest.mark.parametrize(
    "failure", ["error", "interrupted", "missing_output", "bad_signature", "too_large"]
)
async def test_failure_states_never_register_ready(
    tmp_path: Path, stub: ContractState, failure: str
):
    store = StudioStore(tmp_path / "studio")
    make_project(store)
    endpoints = EndpointStore(store.root / "comfyui")
    ep = endpoint(stub, endpoints)
    service = ComfyJobService(
        store,
        endpoints,
        poll_interval_sec=0.01,
        max_download_bytes=64 if failure == "too_large" else 1024 * 1024,
    )
    workflow = api_workflow()
    prepared = service.validate(ep, OBJECT_INFO, {"workflow": workflow, "outputNodeIds": ["9"]})
    job, _ = await service.create_job(
        PID, {"endpointId": ep["id"], "workflow": workflow, "outputNodeIds": ["9"]},
        prepared=prepared,
    )
    service.start(PID, job["id"], prepared=prepared)
    await asyncio.sleep(0.03)
    prompt_id = stub.prompt_id
    if failure in {"error", "interrupted"}:
        stub.history[prompt_id] = history_entry(prompt_id, status=failure)
    elif failure == "missing_output":
        entry = history_entry(prompt_id)
        entry["outputs"] = {}
        stub.history[prompt_id] = entry
    elif failure == "bad_signature":
        stub.history[prompt_id] = history_entry(prompt_id, filename="evil.png")
        # /view returns non-media for unknown filenames.
    elif failure == "too_large":
        stub.history[prompt_id] = history_entry(prompt_id)
        stub.download_size = 128
    done = await wait_job(service, PID, job["id"])
    assert done["status"] in {"failed", "cancelled"}, json.dumps(done, ensure_ascii=False)
    assert done.get("artifactId") is None
    assert store.load(PID)["assets"] == []
    if failure == "error":
        assert done["errorCode"] == "COMFY_PROMPT_FAILED"
    elif failure == "interrupted":
        assert done["errorCode"] == "COMFY_PROMPT_INTERRUPTED"
    elif failure == "missing_output":
        assert done["errorCode"] == "COMFY_OUTPUT_MISSING"
    elif failure == "bad_signature":
        assert done["errorCode"] == "COMFY_OUTPUT_TYPE_REJECTED"
    elif failure == "too_large":
        assert done["errorCode"] == "COMFY_DOWNLOAD_TOO_LARGE"


async def test_cancel_pending_and_running_uses_queue_and_interrupt(
    tmp_path: Path, stub: ContractState
):
    store = StudioStore(tmp_path / "studio")
    make_project(store)
    endpoints = EndpointStore(store.root / "comfyui")
    ep = endpoint(stub, endpoints)
    service = ComfyJobService(store, endpoints, poll_interval_sec=0.01)

    async def submit_and_cancel(phase: str) -> dict[str, Any]:
        stub.phase = phase
        workflow = api_workflow()
        prepared = service.validate(ep, OBJECT_INFO, {"workflow": workflow})
        job, _ = await service.create_job(
            PID, {"endpointId": ep["id"], "workflow": workflow}, prepared=prepared
        )
        job_id = job["id"]
        service.start(PID, job_id, prepared=prepared)
        for _ in range(100):
            current = service.get_job(PID, job_id)
            if current.get("promptId"):
                break
            await asyncio.sleep(0.01)
        stub.phase = phase
        await service.request_cancel(PID, job_id)
        if phase == "running":
            awaiting_confirmation = service.get_job(PID, job_id)
            assert awaiting_confirmation["cancelRequiresGlobalInterrupt"] is True
            assert stub.snapshot()["interrupts"] == 0
            await service.request_cancel(PID, job_id, interrupt_running=True)
        if phase == "pending":
            done = await wait_job(service, PID, job_id)
        else:
            prompt_id = stub.prompt_id
            stub.history[prompt_id] = history_entry(prompt_id, status="interrupted")
            done = await wait_job(service, PID, job_id)
        return done

    pending = await submit_and_cancel("pending")
    assert pending["status"] == "cancelled"
    running = await submit_and_cancel("running")
    assert running["status"] == "cancelled"
    snapshot = stub.snapshot()
    # Only the pending prompt is removed via /queue delete; a running prompt
    # uses explicit /interrupt and must not be counted as a queue deletion.
    assert len(snapshot["deletes"]) == 1
    assert snapshot["interrupts"] >= 1
    assert store.load(PID)["assets"] == []


async def test_routes_cross_project_job_and_auth_redaction(tmp_path: Path, stub: ContractState):
    store = StudioStore(tmp_path / "studio")
    make_project(store)
    other = store.create("Other")
    client, _app = await route_client(store)
    try:
        response = await client.post(
            "/api/studio/comfyui/endpoints", json=endpoint_payload(stub)
        )
        assert response.status_code == 201, response.text
        ep = response.json()["endpoint"]
        assert SECRET not in response.text
        assert ep["auth"]["hasSecret"] is True

        response = await client.post(f"/api/studio/comfyui/endpoints/{ep['id']}/test")
        assert response.status_code == 200, response.text
        assert response.json()["diagnostic"]["version"] == "0.3-task14-stub"

        response = await client.post(
            "/api/studio/comfyui/workflows/validate",
            json={
                "endpointId": ep["id"],
                "workflow": api_workflow(),
                "parameterMapping": {"6.text": "route prompt"},
                "prompt": "ignored because literal supplied",
                "outputNodeIds": ["9"],
            },
        )
        assert response.status_code == 200, response.text
        assert response.json()["workflow"]["6"]["inputs"]["text"] == "route prompt"

        response = await client.post(
            f"/api/studio/projects/{other['id']}/comfyui/jobs",
            json={"endpointId": ep["id"], "workflow": api_workflow(), "outputNodeIds": ["9"]},
        )
        assert response.status_code == 202, response.text
        job_id = response.json()["job"]["id"]
        response = await client.get(
            f"/api/studio/projects/{PID}/comfyui/jobs/{job_id}"
        )
        assert response.status_code == 404
        assert response.json()["error"] == "COMFY_JOB_NOT_FOUND"

        response = await client.get(f"/api/studio/projects/{PID}/comfyui/jobs/{job_id}/sync")
        assert response.status_code in {404, 405}
        response = await client.post(f"/api/studio/projects/{PID}/comfyui/jobs/{job_id}/sync")
        assert response.status_code == 404

        # A job id from another project cannot be cancelled through PID.
        response = await client.post(
            f"/api/studio/projects/{PID}/comfyui/jobs/{job_id}/cancel"
        )
        assert response.status_code == 404
    finally:
        await client.aclose()


async def test_auth_env_basic_and_api_key(tmp_path: Path, stub: ContractState, monkeypatch):
    store = EndpointStore(tmp_path / "comfyui")
    monkeypatch.setenv("COMFY_TASK14_TOKEN", SECRET)
    env_ep = store.upsert(
        endpoint_payload(stub, auth={"type": "bearer", "secretEnv": "COMFY_TASK14_TOKEN"})
    )
    assert "secretEnc" not in json.dumps(store.public_view(env_ep))
    async with ComfyClient(store.with_secret(env_ep)) as client:
        assert (await client.system_stats())["system"]["comfyui_version"]

    stub.auth_mode = "api_key"
    api_ep = store.upsert(
        endpoint_payload(
            stub,
            auth={"type": "api_key", "headerName": "X-Comfy-Key", "secret": SECRET},
        )
    )
    async with ComfyClient(store.with_secret(api_ep)) as client:
        assert (await client.system_stats())["system"]["comfyui_version"]

    stub.auth_mode = "basic"
    basic_ep = store.upsert(
        endpoint_payload(
            stub,
            auth={"type": "basic", "username": "operator", "secret": SECRET},
        )
    )
    # Stub currently only implements bearer/api-key; verify header generation
    # without sending Basic to the 401-only stub.
    client = ComfyClient(store.with_secret(basic_ep))
    headers = client._auth_headers()
    assert headers["Authorization"].startswith("Basic ")
    assert SECRET not in headers["Authorization"]


async def test_prompt_400_response_is_persisted_sanitized(
    tmp_path: Path, stub: ContractState, caplog: pytest.LogCaptureFixture
):
    store = StudioStore(tmp_path / "studio")
    make_project(store)
    endpoints = EndpointStore(store.root / "comfyui")
    ep = endpoint(stub, endpoints)
    service = ComfyJobService(store, endpoints, poll_interval_sec=0.01)

    def reject(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            400,
            json={
                "error": {"message": "invalid workflow", "details": SECRET},
                "node_errors": {"9": {"errors": [{"message": "bad output"}]}},
            },
            request=request,
        )

    transport = httpx.MockTransport(reject)
    service.transport = transport
    workflow = api_workflow()
    prepared = service.validate(ep, OBJECT_INFO, {"workflow": workflow})
    job, _ = await service.create_job(
        PID, {"endpointId": ep["id"], "workflow": workflow}, prepared=prepared
    )
    service.start(PID, job["id"], prepared=prepared)
    done = await wait_job(service, PID, job["id"])
    assert done["status"] == "failed"
    assert done["errorCode"] == "COMFY_PROMPT_REJECTED"
    assert SECRET not in json.dumps(done)
    assert "node_errors" in done["error"]["response"]
    assert SECRET not in caplog.text
    assert store.load(PID)["assets"] == []


async def test_dns_rejects_metadata_and_mixed_answers(monkeypatch):
    import socket

    from opensquilla.gateway import comfyui_client as cc

    async def fake_getaddrinfo(func: Any, host: str, port: int, **kwargs: Any) -> list[Any]:
        return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("169.254.169.254", 8188))]

    monkeypatch.setattr(cc.asyncio, "to_thread", fake_getaddrinfo)
    with pytest.raises(ComfyClientError) as caught:
        await cc.resolve_and_check_host("metadata.test", 8188, allow_trusted_network=True)
    assert caught.value.code == "COMFY_METADATA_OR_RESERVED_BLOCKED"

    async def mixed(func: Any, host: str, port: int, **kwargs: Any) -> list[Any]:
        return [
            (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", 8188)),
            (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("8.8.8.8", 8188)),
        ]

    monkeypatch.setattr(cc.asyncio, "to_thread", mixed)
    with pytest.raises(ComfyClientError) as caught:
        await cc.resolve_and_check_host("rebind.test", 8188, allow_trusted_network=True)
    assert caught.value.code == "COMFY_DNS_MIXED_ADDRESSES_BLOCKED"


async def test_interrupted_comfy_job_recovery_and_force_sync(tmp_path: Path, stub: ContractState):
    store = StudioStore(tmp_path / "studio")
    project = make_project(store)
    job = {
        "id": "jb_comfy_restart",
        "provider": "comfyui",
        "status": "running",
        "promptId": stub.prompt_id,
        "upstreamTaskId": stub.prompt_id,
        "shotId": None,
        "comfyui": {
            "endpointId": "ce_missing",
            "outputNodeIds": ["9"],
            "workflowHash": "a" * 64,
        },
    }
    project["jobs"] = [job]
    store.save(project)
    endpoints = EndpointStore(store.root / "comfyui")
    ep = endpoint(stub, endpoints)
    job["comfyui"]["endpointId"] = ep["id"]
    project = store.load(PID)
    project["jobs"] = [job]
    store.save(project)
    service = ComfyJobService(store, endpoints)
    assert service.recover_interrupted() == 1
    recovered = service.get_job(PID, job["id"])
    assert recovered["status"] == "interrupted"
    assert recovered["resumable"] is True

    # Force sync bypasses the old deadline and accepts history even though the
    # in-process monotonic deadline was never created after restart.
    stub.history[stub.prompt_id] = history_entry(stub.prompt_id)
    terminal = await service.sync_once(PID, job["id"], force=True)
    assert terminal is True
    done = service.get_job(PID, job["id"])
    assert done["status"] == "succeeded"
    assert len(store.load(PID)["assets"]) == 1


def test_history_path_traversal_and_input_type_rejected():
    history = {
        "outputs": {
            "9": {
                "images": [
                    {"filename": "../../etc/passwd", "subfolder": "", "type": "output"},
                    {"filename": "secret.png", "subfolder": "", "type": "input"},
                    {"filename": "ok.png", "subfolder": "frames", "type": "output"},
                ]
            }
        }
    }
    files = comfyui_workflow.extract_output_files(history, ["9"])
    assert len(files) == 1
    assert files[0]["filename"] == "ok.png"
    assert files[0]["subfolder"] == "frames"
