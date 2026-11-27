"""Marguerite 插件中心 / 本地模型中心：pyengine 侧只读 RPC 对等实现。

Web UI 的 ``/plugins`` 与 ``/local-models`` 首屏分别调用 6 个方法，Rust 网关
（``core/src/gateway/{plugins_rpc,plugin_status,market,fleet,local_models}.rs``）
全部已实现，Python 引擎此前没有注册，导致整页 ``Method not found``。本模块按
Rust 的返回结构逐字段补齐（字段名、类型、缺省表现保持一致）。

数据来源（全部复用磁盘真源，不新建第二份业务真相）
------------------------------------------------
- ``plugins.list``            ← 内置能力表快照（``data/capabilities.json``，与 Rust
  ``domain::capabilities::registry()`` 同源，已按 maturity 过滤）。
- ``plugins.status``          ← ``<data_dir>/plugins/registry.json`` + ``plugins/manifests``
  清单目录的真实扫描结果。
- ``plugins.coverage``        ← 同上（registry ∪ manifests），外加
  ``data/plugin_adaptation.json``（Rust ``plugins::adaptation`` 静态映射快照）。
- ``market.list``             ← 清单目录 + ``ctx.skill_loader`` 真实技能 + harness 快照。
- ``market.harness``          ← ``data/harness_catalog.json``（Rust 27 条蒸馏表快照）。
- ``market.sources``          ← ``third_party/external`` 的已检出仓库 + 清单目录。
- ``models.local.catalog``    ← ``data/local_model_catalog.json``（Rust 目录快照）。
- ``models.local.recommend``  ← 上述目录 + 宿主真实规格，复刻 Rust 打分算法。
- ``models.local.status``     ← ``~/.marguerite/local_models.json`` + ``models.json``。
- ``models.local.system``     ← 宿主真实探测（内存/核心/GPU），不猜值。
- ``models.local.finetune.list`` ← ``~/.marguerite/local_finetunes.json``。
- ``models.local.ollama``     ← 本机 Ollama ``GET /api/tags``（3s 超时）。

失败一律走 RPC 错误通道（:class:`RpcHandlerError`），不把 ``error`` 塞进 result。
唯一例外是 ``models.local.ollama`` 的「服务不在线」：那是领域状态（未安装/未启动
是常态），Rust 与前端都按 ``{ok:true, online:false, error}`` 降级渲染，改成
``res.error`` 会让 ``/local-models`` 每次首屏弹错误横幅。
"""

from __future__ import annotations

import asyncio
import ctypes
import json
import os
import platform
import re
import subprocess
import sys
from functools import lru_cache
from pathlib import Path
from typing import Any

import httpx
from starlette.concurrency import run_in_threadpool

from opensquilla.gateway.content_index import marguerite_data_dir, marguerite_home, repo_root
from opensquilla.gateway.rpc import RpcContext, RpcHandlerError, get_dispatcher

_d = get_dispatcher()

_DATA_DIR = Path(__file__).resolve().parent / "data"

#: Rust ``resolve_plugins_dir`` 的上溯层数上限（``MAX_PLUGIN_DIR_WALK_UP``）。
_PLUGIN_DIR_WALK_UP = 4

#: 清单条目里可缺省的布尔/字符串字段默认值（对齐 Rust ``PluginManifest``）。
_DEFAULT_ACTIVATION = "restart"


# --------------------------------------------------------------------------- #
# 通用读取工具
# --------------------------------------------------------------------------- #


def _ensure_object(params: Any) -> dict[str, Any]:
    if params is None:
        return {}
    if not isinstance(params, dict):
        raise ValueError("params must be an object")
    return params


def config_dir() -> Path:
    """Rust ``Config::config_dir()`` 的同口径：``MARGUERITE_CONFIG_DIR`` 或 ``~/.marguerite``。"""
    override = os.environ.get("MARGUERITE_CONFIG_DIR", "").strip()
    return Path(override).expanduser() if override else marguerite_home()


@lru_cache(maxsize=12)
def _load_snapshot(name: str, code: str = "MARKET_CATALOG_UNAVAILABLE") -> dict[str, Any] | list:
    """读取随包发布的静态表快照（不存在即部署缺失，属真实错误）。"""
    path = _DATA_DIR / name
    try:
        with path.open("r", encoding="utf-8") as fh:
            payload = json.load(fh)
    except FileNotFoundError as exc:
        raise RpcHandlerError(
            code,
            f"内置数据表缺失：{path}",
            details={"path": str(path)},
        ) from exc
    except (OSError, json.JSONDecodeError) as exc:
        raise RpcHandlerError(
            code,
            f"内置数据表不可读：{path}: {exc}",
            details={"path": str(path)},
        ) from exc
    if not isinstance(payload, (dict, list)):
        raise RpcHandlerError(
            code,
            f"内置数据表结构非法：{path}",
            details={"path": str(path)},
        )
    return payload


def _read_json_file(path: Path, *, code: str) -> Any:
    """读 JSON；文件不存在 → ``None``（真实「没有」），损坏 → 明确错误码。"""
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return None
    except OSError as exc:
        raise RpcHandlerError(
            code, f"读取失败：{path}: {exc}", details={"path": str(path)}
        ) from exc
    try:
        return json.loads(text.lstrip("\ufeff"))
    except json.JSONDecodeError as exc:
        raise RpcHandlerError(
            code,
            f"JSON 解析失败：{path}: {exc}",
            details={"path": str(path), "line": exc.lineno},
        ) from exc


def _os_name() -> str:
    """与 Rust ``std::env::consts::OS`` 对齐：``windows`` / ``linux`` / ``macos``。"""
    system = platform.system().lower()
    if system.startswith("win"):
        return "windows"
    if system == "darwin":
        return "macos"
    return "linux"


# --------------------------------------------------------------------------- #
# 宿主规格探测（models.local.system / recommend）
# --------------------------------------------------------------------------- #


class _MemoryStatusEx(ctypes.Structure):
    _fields_ = [
        ("dwLength", ctypes.c_ulong),
        ("dwMemoryLoad", ctypes.c_ulong),
        ("ullTotalPhys", ctypes.c_ulonglong),
        ("ullAvailPhys", ctypes.c_ulonglong),
        ("ullTotalPageFile", ctypes.c_ulonglong),
        ("ullAvailPageFile", ctypes.c_ulonglong),
        ("ullTotalVirtual", ctypes.c_ulonglong),
        ("ullAvailVirtual", ctypes.c_ulonglong),
        ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
    ]


def _ram_bytes() -> int:
    """跨平台真实物理内存（字节）。探测不到 → 抛错，不返回 16GB 假值。"""
    if sys.platform == "win32":
        try:
            status = _MemoryStatusEx()
            status.dwLength = ctypes.sizeof(_MemoryStatusEx)
            if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
                return int(status.ullTotalPhys)
        except (AttributeError, OSError):
            pass
    elif sys.platform == "darwin":
        try:
            out = subprocess.run(
                ["sysctl", "-n", "hw.memsize"],
                capture_output=True,
                text=True,
                timeout=3,
                check=False,
            )
            if out.returncode == 0 and out.stdout.strip().isdigit():
                return int(out.stdout.strip())
        except (OSError, subprocess.SubprocessError):
            pass
    else:
        try:
            for line in Path("/proc/meminfo").read_text(encoding="utf-8").splitlines():
                if line.startswith("MemTotal:"):
                    kb = int(line.split()[1])
                    return kb * 1024
        except (OSError, ValueError, IndexError):
            pass
    raise RpcHandlerError(
        "LOCAL_MODELS_PROBE_FAILED",
        "无法读取宿主物理内存；本地模型推荐需要真实内存值，不回退到猜测值",
        details={"os": _os_name(), "probe": "ram"},
    )


def _run_probe(args: list[str], timeout: float = 3.0) -> str | None:
    try:
        out = subprocess.run(
            args,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)
            if sys.platform == "win32"
            else 0,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if out.returncode != 0:
        return None
    text = (out.stdout or "").strip()
    return text or None


def _first_line(text: str | None) -> str:
    if not text:
        return ""
    for line in text.splitlines():
        line = line.strip().strip(",").strip()
        if line:
            return line
    return ""


def _probe_gpu() -> tuple[bool, str, str]:
    """返回 ``(accelerator, name, kind)``。

    语义与 Rust 一致：只有 nvidia-smi / rocm-smi 命中才算 ``accelerator=True``；
    系统枚举到的显卡名只用于展示，不会让 ``gpu`` 变 true。
    """
    name = _first_line(_run_probe(["nvidia-smi", "--query-gpu=name", "--format=csv,noheader"]))
    if name:
        return True, name, "discrete"
    rocm = _first_line(_run_probe(["rocm-smi", "--showproductname"]))
    if rocm:
        match = re.search(r"Card series:\s*(.+)", rocm)
        return True, (match.group(1).strip() if match else rocm), "discrete"
    if sys.platform == "win32":
        raw = _run_probe(
            [
                "powershell",
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name)",
            ]
        )
        display = _first_line(raw)
        if display:
            lowered = display.lower()
            integrated = any(
                token in lowered
                for token in ("intel", "uhd", "iris", "radeon graphics", "vega", "integrated")
            )
            return False, display, "integrated" if integrated else "none"
    return False, "", "none"


def _host_spec() -> dict[str, Any]:
    ram_gb = max(1, _ram_bytes() // (1024**3))
    cores = max(1, os.cpu_count() or 1)
    accelerator, gpu_name, gpu_kind = _probe_gpu()
    return {
        "source": "host",
        "os": _os_name(),
        "ram_gb": ram_gb,
        "cores": cores,
        "gpu": accelerator,
        "gpu_name": gpu_name,
        "gpu_kind": gpu_kind,
    }


# --------------------------------------------------------------------------- #
# 本地模型目录 / 推荐（models.local.catalog / recommend）
# --------------------------------------------------------------------------- #


def _catalog_payload() -> dict[str, Any]:
    return _load_snapshot("local_model_catalog.json")


def _tier_for(ram_gb: int, has_gpu: bool) -> str:
    if has_gpu or ram_gb >= 32:
        return "server"
    if ram_gb >= 16:
        return "workstation"
    if ram_gb >= 8:
        return "laptop"
    return "edge"


def _max_billions_for(tier: str) -> int:
    return {"edge": 4, "laptop": 14, "workstation": 32, "server": 106}.get(tier, 14)


_BILLIONS_RE = re.compile(r"(\d+)([tT])?")


def _billions(entry: dict[str, Any]) -> int:
    """从 id+label 取最大整数段；数字后紧跟 t/T 按千亿折算（复刻 Rust 启发式）。"""
    joined = f"{entry.get('id', '')} {entry.get('label', '')}"
    best = 0
    for raw, tera in _BILLIONS_RE.findall(joined):
        value = int(raw) * (1000 if tera else 1)
        best = max(best, value)
    return best or 2**32 - 1


def _recommend_models(intent: str, ram_gb: int, has_gpu: bool, os_name: str) -> dict[str, Any]:
    tier = _tier_for(ram_gb, has_gpu)
    max_b = _max_billions_for(tier)
    scored: list[tuple[int, dict[str, Any]]] = []
    for entry in _catalog_payload()["items"]:
        if _billions(entry) > max_b:
            continue
        score = 0
        if entry.get("intent") == intent:
            score += 20
        if entry.get("intent") == "general":
            score += 6
        score += 10
        min_ram = int(entry.get("min_ram_gb") or 0)
        score -= max(0, min_ram - ram_gb) * 2
        scored.append((score, entry))
    scored.sort(key=lambda item: item[0], reverse=True)
    picks = []
    for score, entry in scored[:4]:
        pick = dict(entry)
        pick["match_score"] = max(0, score)
        picks.append(pick)
    reason = {
        "edge": "内存 <8G：适合 1.5B~4B 量化模型，优先对话/轻量编码",
        "laptop": "内存 8-15G：适合 7B~14B Q4 量化，兼顾质量与速度",
        "workstation": "内存 16-31G：适合 14B~32B，可跑推理/编码/多模态",
        "server": "≥32G 或带 GPU：可跑 32B+ MoE 与旗舰开源模型",
    }[tier]
    return {
        "tier": tier,
        "max_billions": max_b,
        "os": os_name,
        "ram_gb": ram_gb,
        "gpu": has_gpu,
        "reason": reason,
        "picks": picks,
    }


def _ollama_present() -> bool:
    """纯文件探测（不 spawn 进程）：遍历 PATH 找 ``ollama(.exe)``。"""
    exe = "ollama.exe" if os.name == "nt" else "ollama"
    for directory in os.environ.get("PATH", "").split(os.pathsep):
        if not directory:
            continue
        try:
            if (Path(directory) / exe).is_file():
                return True
        except OSError:
            continue
    return False


def _local_profiles() -> list[dict[str, Any]]:
    payload = _read_json_file(config_dir() / "models.json", code="MODELS_REGISTRY_UNREADABLE")
    if not isinstance(payload, dict):
        return []
    profiles = payload.get("profiles")
    if not isinstance(profiles, dict):
        return []
    active = payload.get("active")
    out: list[dict[str, Any]] = []
    for profile_id in sorted(profiles):
        profile = profiles[profile_id]
        if not isinstance(profile, dict):
            continue
        if str(profile.get("kind") or "").lower() != "local":
            continue
        out.append(
            {
                "id": profile.get("id") or profile_id,
                "label": profile.get("label") or "",
                "model": profile.get("model") or "",
                "provider": profile.get("provider") or "",
                "base_url": profile.get("base_url") or "",
                "active": profile_id == active,
            }
        )
    return out


def _managed_models() -> list[dict[str, Any]]:
    payload = _read_json_file(
        config_dir() / "local_models.json", code="LOCAL_MODELS_STORE_UNREADABLE"
    )
    if not isinstance(payload, dict):
        return []
    managed = payload.get("managed")
    if not isinstance(managed, dict):
        return []
    out: list[dict[str, Any]] = []
    for key in sorted(managed):
        item = managed[key]
        if not isinstance(item, dict):
            continue
        started = bool(item.get("started"))
        out.append(
            {
                "id": item.get("id") or key,
                "label": item.get("label") or "",
                "ollama_tag": item.get("ollama_tag") or "",
                "status": item.get("status") or "not_installed",
                "deployed": bool(item.get("deployed")),
                "profile_id": item.get("profile_id") or "",
                "started": started,
                "running_marked": started,
                "managed": False,
                "added_ms": int(item.get("added_ms") or 0),
            }
        )
    return out


def _finetune_jobs() -> list[dict[str, Any]]:
    payload = _read_json_file(
        config_dir() / "local_finetunes.json", code="FINETUNE_STORE_UNREADABLE"
    )
    if not isinstance(payload, dict):
        return []
    jobs = payload.get("jobs")
    if not isinstance(jobs, dict):
        return []
    fields = (
        "base_id",
        "base_label",
        "method",
        "dataset_path",
        "output_dir",
        "epochs",
        "learning_rate",
        "status",
        "backend",
        "needs_backend",
        "error",
        "created_ms",
        "finished_ms",
    )
    out: list[dict[str, Any]] = []
    for key in sorted(jobs):
        job = jobs[key]
        if not isinstance(job, dict):
            continue
        record: dict[str, Any] = {"id": job.get("id") or key}
        for field in fields:
            if field in ("epochs", "created_ms", "finished_ms"):
                record[field] = int(job.get(field) or 0)
            elif field == "learning_rate":
                record[field] = float(job.get(field) or 0.0)
            elif field == "needs_backend":
                record[field] = bool(job.get(field))
            else:
                record[field] = job.get(field) or ""
        out.append(record)
    return out


# --------------------------------------------------------------------------- #
# Ollama 实时枚举（models.local.ollama）
# --------------------------------------------------------------------------- #


def _normalize_ollama_root(url: str) -> str:
    trimmed = url.strip().rstrip("/")
    if trimmed.endswith("/v1"):
        trimmed = trimmed[: -len("/v1")]
    return trimmed


def _resolve_ollama_root(params: dict[str, Any]) -> str:
    for key in ("baseUrl", "base_url"):
        value = params.get(key)
        if isinstance(value, str) and value.strip():
            return _normalize_ollama_root(value)
    env = os.environ.get("MARGUERITE_OLLAMA_URL", "").strip()
    if env:
        return _normalize_ollama_root(env)
    return "http://localhost:11434"


def _parse_ollama_tags(body: Any) -> list[dict[str, Any]]:
    if not isinstance(body, dict):
        return []
    raw_models = body.get("models")
    if not isinstance(raw_models, list):
        return []
    out: list[dict[str, Any]] = []
    for model in raw_models:
        if not isinstance(model, dict):
            continue
        details = model.get("details") if isinstance(model.get("details"), dict) else {}
        size_bytes = int(model.get("size") or 0)
        out.append(
            {
                "name": model.get("name") or "",
                "model": model.get("model") or "",
                "digest": model.get("digest") or "",
                "size_bytes": size_bytes,
                "size_gb": round(size_bytes / 1_073_741_824.0, 2),
                "family": details.get("family") or "",
                "families": [f for f in (details.get("families") or []) if isinstance(f, str)],
                "parameter_size": details.get("parameter_size") or "",
                "quantization": details.get("quantization_level") or "",
                "modified_at": model.get("modified_at") or "",
            }
        )
    return out


class _OllamaProbeError(RuntimeError):
    """Ollama 探测失败，按领域状态分三类（不合并成一句「离线」）。"""

    def __init__(self, kind: str, message: str) -> None:
        super().__init__(message)
        self.kind = kind


async def _fetch_ollama_tags(root: str) -> list[dict[str, Any]]:
    url = f"{root}/api/tags"
    try:
        async with httpx.AsyncClient(timeout=3.0) as client:
            response = await client.get(url)
    except httpx.HTTPError as exc:
        # 连不上：区分「没装」（PATH 无 ollama）与「装了没启动」。
        if not _ollama_present():
            raise _OllamaProbeError(
                "not_installed",
                f"未安装：PATH 中找不到 ollama，且 {url} 无法连接（{type(exc).__name__}）",
            ) from exc
        raise _OllamaProbeError(
            "not_running",
            f"未启动：检测到 ollama 可执行文件，但 {url} 无法连接（{type(exc).__name__}）",
        ) from exc
    if response.status_code >= 400:
        raise _OllamaProbeError("probe_failed", f"探测失败：{url} 返回 HTTP {response.status_code}")
    try:
        body = response.json()
    except ValueError as exc:
        raise _OllamaProbeError("probe_failed", f"探测失败：响应不是合法 JSON（{exc}）") from exc
    return _parse_ollama_tags(body)


# --------------------------------------------------------------------------- #
# 插件清单 / 注册表 / 市场（plugins.* / market.*）
# --------------------------------------------------------------------------- #


def _resolve_plugins_dir() -> Path | None:
    """``MARGUERITE_PLUGINS_DIR`` → cwd 上溯 → 仓库根上溯 → 数据目录。"""
    override = os.environ.get("MARGUERITE_PLUGINS_DIR", "").strip()
    if override:
        candidate = Path(override).expanduser()
        if candidate.is_dir():
            return candidate
    bases = [Path.cwd(), repo_root(), marguerite_data_dir()]
    for base in bases:
        for ancestor in [base, *list(base.parents)[: _PLUGIN_DIR_WALK_UP - 1]]:
            candidate = ancestor / "plugins" / "manifests"
            if candidate.is_dir():
                return candidate
    return None


def _registry_path() -> Path:
    return marguerite_data_dir() / "plugins" / "registry.json"


def _load_registry() -> tuple[dict[str, Any], str | None]:
    """返回 ``(entries, error)``；注册表缺失 = 真实空表，不算错误。"""
    path = _registry_path()
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return {}, None
    except OSError as exc:
        return {}, f"{path}: {exc}"
    try:
        payload = json.loads(text.lstrip("\ufeff"))
    except json.JSONDecodeError as exc:
        return {}, f"{path}: {exc}"
    entries = payload.get("entries") if isinstance(payload, dict) else None
    if not isinstance(entries, dict):
        return {}, f"{path}: entries 不是对象"
    return {str(k): v for k, v in entries.items() if isinstance(v, dict)}, None


def _coerce_author(value: Any) -> str:
    if isinstance(value, str):
        return value
    if isinstance(value, dict):
        name = value.get("name")
        return name if isinstance(name, str) else ""
    return ""


def _parse_manifest(path: Path) -> dict[str, Any]:
    """严格解析单份清单；失败抛 ``ValueError``（带可读原因）。"""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        raise ValueError(f"读取文件失败: {exc}") from exc
    try:
        payload = json.loads(text.lstrip("\ufeff"))
    except json.JSONDecodeError as exc:
        raise ValueError(f"JSON 解析失败: {exc}") from exc
    if not isinstance(payload, dict):
        raise ValueError("清单根节点不是对象")
    for field in ("name", "version", "description"):
        if not isinstance(payload.get(field), str) or not payload[field].strip():
            raise ValueError(f"项 {field} 缺失或类型错误")
    entry = payload.get("entry")
    entry = entry.strip() if isinstance(entry, str) and entry.strip() else ""
    activation = payload.get("activation")
    activation = activation if activation in ("restart", "hot") else _DEFAULT_ACTIVATION
    skills: list[str] = []
    raw_skills = payload.get("skills")
    if isinstance(raw_skills, list):
        for item in raw_skills:
            if isinstance(item, dict) and isinstance(item.get("name"), str):
                skills.append(item["name"])
            elif isinstance(item, str):
                skills.append(item)
    capabilities = [c for c in (payload.get("capabilities") or []) if isinstance(c, str)]
    dependencies = [d for d in (payload.get("dependencies") or []) if isinstance(d, str)]
    return {
        "name": payload["name"].strip(),
        "version": payload["version"].strip(),
        "description": payload["description"],
        "author": _coerce_author(payload.get("author")),
        "entry": entry,
        "activation": activation,
        "mode": "native" if entry else "declarative-only",
        "capabilities": capabilities,
        "skills": skills,
        "dependencies": dependencies,
        "mcp": payload.get("mcp") if isinstance(payload.get("mcp"), dict) else None,
    }


def _scan_manifests() -> tuple[list[dict[str, Any]], list[dict[str, Any]], Path | None]:
    """返回 ``(manifests, issues, dir)``；目录未解析到 → 一条 skipped 记录。"""
    directory = _resolve_plugins_dir()
    if directory is None:
        return [], [], None
    manifests: list[dict[str, Any]] = []
    issues: list[dict[str, Any]] = []
    try:
        entries = sorted(directory.iterdir(), key=lambda p: p.name)
    except OSError as exc:
        return (
            [],
            [
                {
                    "file": str(directory),
                    "item": "",
                    "code": "manifest.dir_unreadable",
                    "message": str(exc),
                }
            ],
            directory,
        )
    for path in entries:
        if path.suffix.lower() != ".json" or not path.is_file():
            continue
        try:
            manifests.append(_parse_manifest(path))
        except ValueError as exc:
            issues.append(
                {
                    "file": str(path),
                    "item": "",
                    "code": "manifest.parse_failed",
                    "message": str(exc),
                }
            )
    return manifests, issues, directory


def _manifest_market_item(manifest: dict[str, Any]) -> dict[str, Any]:
    return {
        "name": manifest["name"],
        "version": manifest["version"],
        "description": manifest["description"],
        "kind": "plugin",
        "author": manifest["author"],
        "mode": manifest["mode"],
        "entry": manifest["entry"],
        "activation": manifest["activation"],
    }


async def _skill_items(ctx: RpcContext) -> list[dict[str, Any]]:
    """技能市场条目：先探一次变更再取快照（与 ``skills.status`` 同口径）。

    未 refresh 的 loader 快照可能为空；这里按 RPC 边界刷新一次，保证市场页
    不会把「尚未装载」显示成「没有技能」。
    """
    loader = getattr(ctx, "skill_loader", None)
    if loader is None:
        return []
    try:
        await asyncio.to_thread(loader.refresh_if_changed, reason="rpc.market.list")
        snapshot = loader.snapshot()
    except Exception:  # noqa: BLE001 - 技能装载失败不阻断市场视图（与 Rust 同语义）
        return []
    skills = getattr(snapshot, "skills", None) or ()
    out: list[dict[str, Any]] = []
    for skill in skills:
        name = getattr(skill, "name", "")
        if not name:
            continue
        out.append(
            {
                "name": name,
                "version": str(getattr(skill, "version", "") or ""),
                "description": str(getattr(skill, "description", "") or ""),
                "kind": "skill",
                "author": "",
            }
        )
    return out


def _parse_git_remote(config_text: str) -> str | None:
    in_origin = False
    for line in config_text.splitlines():
        stripped = line.strip()
        if stripped.startswith("[remote") and "origin" in stripped:
            in_origin = True
            continue
        if in_origin and stripped.startswith("["):
            break
        if in_origin and stripped.startswith("url = "):
            return stripped[len("url = ") :].strip() or None
    return None


def _third_party_roots() -> list[Path]:
    roots: list[Path] = []
    override = os.environ.get("MARGUERITE_THIRD_PARTY_DIR", "").strip()
    if override:
        roots.append(Path(override).expanduser())
    roots.append(Path.cwd() / "third_party" / "external")
    root = repo_root()
    roots.append(root / "third_party" / "external")
    roots.append(root.parent / "third_party" / "external")
    unique: list[Path] = []
    seen: set[str] = set()
    for item in roots:
        key = str(item).lower()
        if key not in seen:
            seen.add(key)
            unique.append(item)
    return unique


def _scan_managed(root: Path) -> dict[str, Any]:
    """``<plugins>/managed`` 目录统计（不存在 = 真实空目录）。"""
    errors: list[str] = []
    total = symlinks = local = 0
    broken: list[str] = []
    directory = root / "managed"
    if not directory.is_dir():
        return {"total": 0, "symlinks": 0, "localFallback": 0, "brokenLinks": [], "errors": errors}
    try:
        entries = list(directory.iterdir())
    except OSError as exc:
        errors.append(str(exc))
        return {"total": 0, "symlinks": 0, "localFallback": 0, "brokenLinks": [], "errors": errors}
    for entry in entries:
        total += 1
        try:
            if entry.is_symlink():
                symlinks += 1
                if not entry.exists():
                    broken.append(entry.name)
            elif entry.is_dir():
                local += 1
        except OSError as exc:
            errors.append(f"{entry.name}: {exc}")
    return {
        "total": total,
        "symlinks": symlinks,
        "localFallback": local,
        "brokenLinks": broken,
        "errors": errors,
    }


# --------------------------------------------------------------------------- #
# RPC: models.local.*
# --------------------------------------------------------------------------- #


@_d.method("models.local.system", scope="operator.read")
async def _handle_local_system(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    spec = await run_in_threadpool(_host_spec)
    return {"ok": True, **spec}


@_d.method("models.local.catalog", scope="operator.read")
async def _handle_local_catalog(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    payload = _catalog_payload()
    return {
        "ok": True,
        "sources": payload.get("sources") or [],
        "items": payload.get("items") or [],
    }


@_d.method("models.local.recommend", scope="operator.read")
async def _handle_local_recommend(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    intent = data.get("intent") if isinstance(data.get("intent"), str) else "general"

    def _int_param(*keys: str) -> int | None:
        for key in keys:
            value = data.get(key)
            if isinstance(value, bool):
                continue
            if isinstance(value, (int, float)):
                return int(value)
        return None

    ram = _int_param("ramGB", "ram_gb")
    gpu = data.get("gpu") if isinstance(data.get("gpu"), bool) else None
    os_name = data.get("os") if isinstance(data.get("os"), str) and data.get("os") else None
    if ram is None or gpu is None or os_name is None:
        spec = await run_in_threadpool(_host_spec)
        ram = spec["ram_gb"] if ram is None else ram
        gpu = spec["gpu"] if gpu is None else gpu
        os_name = spec["os"] if os_name is None else os_name
    result = _recommend_models(intent, max(1, ram), gpu, os_name)
    return {"ok": True, **result}


@_d.method("models.local.status", scope="operator.read")
async def _handle_local_status(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    managed = await run_in_threadpool(_managed_models)
    profiles = await run_in_threadpool(_local_profiles)
    return {
        "ok": True,
        "ollama_present": await run_in_threadpool(_ollama_present),
        "os": _os_name(),
        "managed": managed,
        "local_profiles": profiles,
    }


@_d.method("models.local.finetune.list", scope="operator.read")
async def _handle_finetune_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    return {"ok": True, "jobs": await run_in_threadpool(_finetune_jobs)}


@_d.method("models.local.ollama", scope="operator.read")
async def _handle_local_ollama(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    root = _resolve_ollama_root(data)
    try:
        models = await _fetch_ollama_tags(root)
    except _OllamaProbeError as exc:
        # 领域状态而非 RPC 故障：前端据此渲染「未安装 / 未启动 / 探测失败」。
        return {
            "ok": True,
            "online": False,
            "base_url": root,
            "models": [],
            "error": str(exc),
            "error_kind": exc.kind,
        }
    return {"ok": True, "online": True, "base_url": root, "models": models}


# --------------------------------------------------------------------------- #
# RPC: plugins.*
# --------------------------------------------------------------------------- #


@_d.method("plugins.list", scope="operator.read")
async def _handle_plugins_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    items = _load_snapshot("capabilities.json").get("plugins") or []
    return {"plugins": items, "total": len(items)}


@_d.method("plugins.status", scope="operator.read")
async def _handle_plugins_status(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    entries, registry_error = await run_in_threadpool(_load_registry)
    manifests, issues, _directory = await run_in_threadpool(_scan_manifests)

    manifest_rows: list[dict[str, Any]] = []
    for manifest in manifests:
        entry = entries.get(manifest["name"])
        enabled = None if registry_error else bool((entry or {}).get("enabled", True))
        manifest_rows.append(
            {
                "name": manifest["name"],
                "version": manifest["version"],
                "mode": manifest["mode"],
                "entry": manifest["entry"],
                "activation": manifest["activation"],
                "assembled": False,
                "enabled": enabled,
                "slots": [],
            }
        )

    assembly_error = {
        "code": "plugin_assembly_unavailable",
        "message": (
            "pyengine 未提供插件装配运行时：本响应只含清单与注册表事实，"
            "assembled=false、slots=[] 是如实标注而非装配失败"
        ),
    }
    disabled = [name for name, entry in entries.items() if not entry.get("enabled", True)]

    return {
        "ok": registry_error is None,
        "registry": {"ok": registry_error is None, "error": registry_error},
        "manifests": manifest_rows,
        "manifest_issues": issues,
        "slots": [],
        "report": {"applied": [], "skipped": [], "errors": [assembly_error]},
        "summary": {
            "manifests_total": len(manifest_rows),
            "manifest_issues_total": len(issues),
            "assembled_count": 0,
            "patches_total": 0,
            "applied": 0,
            "skipped": 0,
            "errors": 1,
            "disabled_plugins": None if registry_error else len(disabled),
        },
        "execution": {
            "enabled": False,
            "status": "not_enabled",
            "reason": "当前仅提供装配状态展示，未提供生产槽位调用入口",
        },
    }


@_d.method("plugins.coverage", scope="operator.read")
async def _handle_plugins_coverage(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    root = marguerite_data_dir() / "plugins"
    entries, registry_error = await run_in_threadpool(_load_registry)
    manifests, issues, directory = await run_in_threadpool(_scan_manifests)
    managed = await run_in_threadpool(_scan_managed, root)
    adaptation = _load_snapshot("plugin_adaptation.json")

    records: dict[str, dict[str, Any]] = {}

    def _record(name: str) -> dict[str, Any]:
        return records.setdefault(
            name,
            {
                "version": "",
                "description": None,
                "author": None,
                "capabilities": set(),
                "sources": set(),
                "enabled": None,
                "entry": None,
                "dependsOn": set(),
                "skills": set(),
                "declarative": False,
            },
        )

    for name, entry in entries.items():
        record = _record(name)
        record["sources"].add("registry")
        record["enabled"] = bool(entry.get("enabled", True))
        record["version"] = record["version"] or str(entry.get("version") or "")
        if record["entry"] is None and entry.get("entry"):
            record["entry"] = str(entry["entry"])
        for dep in entry.get("depends_on") or []:
            if isinstance(dep, str):
                record["dependsOn"].add(dep)
        if entry.get("declarative"):
            record["declarative"] = True

    for manifest in manifests:
        record = _record(manifest["name"])
        record["sources"].add("manifest")
        record["version"] = record["version"] or manifest["version"]
        if record["description"] is None:
            record["description"] = manifest["description"]
        if record["author"] is None:
            record["author"] = manifest["author"] or None
        record["capabilities"].update(manifest["capabilities"])
        if record["entry"] is None and manifest["entry"]:
            record["entry"] = manifest["entry"]
        record["skills"].update(manifest["skills"])
        record["dependsOn"].update(manifest["dependencies"])

    plugins: list[dict[str, Any]] = []
    for name in sorted(records):
        record = records[name]
        enabled = record["enabled"] if record["enabled"] is not None else True
        plugins.append(
            {
                "id": name,
                "version": record["version"],
                "description": record["description"],
                "author": record["author"],
                "capabilities": sorted(record["capabilities"]),
                "sources": sorted(record["sources"]),
                "enabled": enabled,
                "effectiveEnabled": enabled,
                "declarative": record["declarative"],
                "entry": record["entry"],
                "dependsOn": sorted(record["dependsOn"]),
                "skills": sorted(record["skills"]),
                "mcp": None,
                "redline": False,
                "adaptation": adaptation.get(name),
            }
        )

    enabled_count = sum(1 for entry in entries.values() if entry.get("enabled", True))
    skipped: list[dict[str, Any]] = [
        {"file": issue["file"], "reason": f"{issue['code']}: {issue['message']}"}
        for issue in issues
    ]
    skipped.append(
        {
            "file": "<context_leak_scan>",
            "reason": "context_leak_scan_unavailable: pyengine 无插件 DI 运行时，红线未扫描",
        }
    )
    if registry_error:
        skipped.append(
            {"file": str(_registry_path()), "reason": f"registry_unreadable: {registry_error}"}
        )

    return {
        "ok": True,
        "root": str(root),
        "registryPath": str(_registry_path()),
        "managed": managed,
        "registry": {
            "entries": len(entries),
            "enabled": enabled_count,
            "disabled": len(entries) - enabled_count,
            "declarative": sum(1 for entry in entries.values() if entry.get("declarative")),
            "persisted": _registry_path().exists(),
        },
        "manifests": {
            "total": len(manifests),
            "dir": str(directory) if directory is not None else None,
        },
        "patches": {"total": None, "dir": None, "error": "pyengine 无 patch 层"},
        "redlines": {"contextLeakSuspects": []},
        "plugins": plugins,
        "gaps": {
            "manifestOnly": sorted(
                name
                for name, rec in records.items()
                if "manifest" in rec["sources"] and "registry" not in rec["sources"]
            ),
            "registryOnly": sorted(
                name
                for name, rec in records.items()
                if "registry" in rec["sources"] and "manifest" not in rec["sources"]
            ),
        },
        "skipped": skipped,
        "skippedTotal": len(skipped),
        "lastError": None,
    }


# --------------------------------------------------------------------------- #
# RPC: market.*
# --------------------------------------------------------------------------- #


@_d.method("market.list", scope="operator.read")
async def _handle_market_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    manifests, issues, directory = await run_in_threadpool(_scan_manifests)
    items = [_manifest_market_item(m) for m in manifests]
    skipped: list[dict[str, Any]] = [
        {"file": issue["file"], "reason": f"{issue['code']}: {issue['message']}"}
        for issue in issues
    ]
    if directory is None:
        skipped.append(
            {
                "file": "plugins/manifests",
                "reason": "插件清单目录未解析到（可用 MARGUERITE_PLUGINS_DIR 显式指定）",
            }
        )
    items.extend(await _skill_items(ctx))
    items.extend(_load_snapshot("harness_catalog.json").get("items") or [])
    items.sort(key=lambda item: str(item.get("name") or ""))
    return {"items": items, "total": len(items), "skipped": skipped}


@_d.method("market.harness", scope="operator.read")
async def _handle_market_harness(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    payload = _load_snapshot("harness_catalog.json")
    items = payload.get("items") or []
    return {"items": items, "total": len(items), "hint": payload.get("hint") or ""}


@_d.method("market.sources", scope="operator.read")
async def _handle_market_sources(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)

    def _collect() -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
        items: list[dict[str, Any]] = []
        skipped: list[dict[str, Any]] = []
        for root in _third_party_roots():
            try:
                entries = sorted(root.iterdir(), key=lambda p: p.name)
            except FileNotFoundError:
                continue
            except OSError as exc:
                skipped.append({"file": str(root), "reason": f"读取目录失败: {exc}"})
                continue
            for entry in entries:
                try:
                    if not entry.is_dir():
                        continue
                except OSError as exc:
                    skipped.append({"file": str(entry), "reason": f"读取目录项失败: {exc}"})
                    continue
                url: str | None = None
                git_config = entry / ".git" / "config"
                try:
                    url = _parse_git_remote(
                        git_config.read_text(encoding="utf-8", errors="replace")
                    )
                except FileNotFoundError:
                    url = None
                except OSError as exc:
                    skipped.append(
                        {"file": str(git_config), "reason": f"读取 git config 失败: {exc}"}
                    )
                items.append(
                    {"name": entry.name, "path": str(entry), "url": url, "kind": "external_repo"}
                )
        directory = _resolve_plugins_dir()
        if directory is not None:
            items.append(
                {
                    "name": "本地插件清单目录",
                    "path": str(directory),
                    "url": None,
                    "kind": "manifest_dir",
                }
            )
        items.sort(key=lambda item: item["name"])
        return items, skipped

    items, skipped = await run_in_threadpool(_collect)
    return {
        "ok": True,
        "items": items,
        "total": len(items),
        "skipped": skipped,
        "hint": (
            "下载源 = 本地检出仓库（git remote 枚举）+ 本地清单目录；"
            "导入清单用 market.import，收录安装用 market.install（可批量）"
        ),
    }
