"""专家中心 / 引擎健康页：pyengine 侧的真实数据 RPC。

这两页（``/expert-center``、``/engine``）在 pyengine 网关上首屏会调用一批
只在 Rust 网关实现过的方法。本模块按「有真实数据就用真实的，没有就给出
明确错误码」的规矩补齐，数据全部来自磁盘真源，不新建第二份业务真相：

- ``mode.swarm.get/set``      ← ``<data_dir>/swarm_config.json``（与 Rust
  ``mode::swarm`` 同一文件、同一字段；0 表示未配置）。
- ``team.compositions.list/save/remove`` ← ``<data_dir>/team_compositions.json``
  （与 Rust ``gateway::team`` 同一文件，保存用临时文件 + 原子替换）。
- ``models.profiles.list/set_active/set_copilot/add/remove`` ←
  ``~/.marguerite/models.json``（Rust ``ModelSelector::load()`` 的同一份台账）。
- ``mcp.servers.list/add/remove`` ← ``~/.marguerite/config.yaml`` 的 ``mcp.servers``
  （pyyaml 读写；写回前先解析，解析失败绝不覆盖原文件）。
- ``memory.behavior.summary`` ← ``~/.marguerite/sessions.db`` 的
  ``sessions`` / ``session_messages`` 只读副本（真实消息与工具名，不造 0 假象）。
- ``agent.profile.auto``      ← 同上；角色/语气/专长规则逐条移植自
  ``core/src/agent/profile.rs``（确定性、不烧 token）。
- ``capability.router.report`` ← ``<data_dir>/router_decision_log.jsonl``
  （Rust 路由每次决策都会落的真实台账；按 session 过滤取最新 + 历史）。

对**确实没有**的能力（团队编排执行器、澄清卡队列、会话级预算 cap、注册表
登记、DeepSeek recipe、提示词契约回执、能耗台账）注册可读的领域错误：
前端拿到的是一句解释「哪个引擎提供它 / 这里缺什么」，而不是裸的
``Method not found``。
"""

from __future__ import annotations

import json
import os
import sqlite3
import sys
from datetime import datetime
from pathlib import Path
from typing import Any

from starlette.concurrency import run_in_threadpool

from opensquilla.gateway.content_index import marguerite_home
from opensquilla.gateway.rpc import RpcContext, RpcHandlerError, get_dispatcher
from opensquilla.gateway.rpc_plugins_models import _ensure_object, config_dir

_d = get_dispatcher()

_READ_LIMIT = 4_000
_TAIL_BYTES = 2 * 1024 * 1024


# --------------------------------------------------------------------------- #
# 路径与读写工具
# --------------------------------------------------------------------------- #


def data_dir() -> Path:
    """Rust ``Config::data_dir()`` 的同口径：``%LOCALAPPDATA%/Marguerite``。

    不直接用 ``content_index.marguerite_data_dir()``：后者只读 ``LOCALAPPDATA``
    环境变量，某些启动方式（服务、精简 shell）没有该变量时会静默落到
    ``~/.marguerite``，于是读不到 Rust 写下的 ``swarm_config.json``。这里显式
    按 Windows 的 Known Folder 规则回退，绝不把「读不到」伪装成「未配置」。
    """
    override = os.environ.get("MARGUERITE_DATA_DIR", "").strip()
    if override:
        return Path(override).expanduser()
    base = os.environ.get("LOCALAPPDATA", "").strip()
    if not base and os.name == "nt":
        base = str(Path.home() / "AppData" / "Local")
    return Path(base) / "Marguerite" if base else marguerite_home()


def _read_json(path: Path, *, code: str) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return None
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise RpcHandlerError(
            code,
            f"读取 {path} 失败：{exc}",
            retryable=True,
            details={"path": str(path)},
        ) from exc


def _write_json_atomic(path: Path, payload: Any, *, code: str) -> None:
    tmp = path.with_suffix(path.suffix + ".tmp")
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
        os.replace(tmp, path)
    except OSError as exc:
        raise RpcHandlerError(
            code,
            f"写入 {path} 失败：{exc}",
            retryable=True,
            details={"path": str(path)},
        ) from exc


def _positive_int(value: Any) -> int | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    number = int(value)
    return number if number >= 0 else None


# --------------------------------------------------------------------------- #
# 蜂群配置
# --------------------------------------------------------------------------- #


def _swarm_config() -> dict[str, int]:
    payload = _read_json(data_dir() / "swarm_config.json", code="SWARM_CONFIG_UNREADABLE")
    if not isinstance(payload, dict):
        return {"max_swarm_shards": 0, "max_sub_experts": 0}
    return {
        "max_swarm_shards": _positive_int(payload.get("max_swarm_shards")) or 0,
        "max_sub_experts": _positive_int(payload.get("max_sub_experts")) or 0,
    }


def _swarm_payload() -> dict[str, Any]:
    cfg = _swarm_config()
    return {
        "configuredShards": cfg["max_swarm_shards"] or None,
        "configuredSubExperts": cfg["max_sub_experts"] or None,
        "effectiveShards": cfg["max_swarm_shards"] or 11,
        "effectiveSubExperts": cfg["max_sub_experts"] or 5,
        # 与 Rust 一致：当前没有硬上限，前端不再把输入框钉在旧上限。
        "maxShardsCap": None,
        "maxSubExpertsCap": None,
    }


@_d.method("mode.swarm.get", scope="operator.read")
async def _handle_mode_swarm_get(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    return await run_in_threadpool(_swarm_payload)


@_d.method("mode.swarm.set", scope="operator.write")
async def _handle_mode_swarm_set(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    cfg = await run_in_threadpool(_swarm_config)
    shards = _positive_int(data.get("maxSwarmShards", data.get("max_swarm_shards")))
    sub_experts = _positive_int(data.get("maxSubExperts", data.get("max_sub_experts")))
    if shards is not None:
        cfg["max_swarm_shards"] = shards
    if sub_experts is not None:
        cfg["max_sub_experts"] = sub_experts
    await run_in_threadpool(
        _write_json_atomic,
        data_dir() / "swarm_config.json",
        cfg,
        code="SWARM_CONFIG_SAVE_FAILED",
    )
    return await run_in_threadpool(_swarm_payload)


# --------------------------------------------------------------------------- #
# 团队组合
# --------------------------------------------------------------------------- #


def _compositions_path() -> Path:
    return data_dir() / "team_compositions.json"


def _load_compositions() -> list[dict[str, Any]]:
    payload = _read_json(_compositions_path(), code="TEAM_COMPOSITIONS_LOAD_FAILED")
    if payload is None:
        return []
    if not isinstance(payload, list):
        raise RpcHandlerError(
            "TEAM_COMPOSITIONS_LOAD_FAILED",
            f"团队组合文件结构非法（应为数组）：{_compositions_path()}",
            details={"path": str(_compositions_path())},
        )
    items: list[dict[str, Any]] = []
    for raw in payload:
        if not isinstance(raw, dict):
            continue
        members = raw.get("members") if isinstance(raw.get("members"), list) else []
        items.append(
            {
                "id": str(raw.get("id") or ""),
                "name": str(raw.get("name") or ""),
                "goal": str(raw.get("goal") or ""),
                "members": [
                    {
                        "role": str(m.get("role") or ""),
                        "brief": str(m.get("brief") or ""),
                    }
                    for m in members
                    if isinstance(m, dict) and str(m.get("role") or "").strip()
                ],
            }
        )
    return items


def _compositions_envelope(items: list[dict[str, Any]]) -> dict[str, Any]:
    return {"ok": True, "items": items, "total": len(items)}


@_d.method("team.compositions.list", scope="operator.read")
async def _handle_team_compositions_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    items = await run_in_threadpool(_load_compositions)
    return _compositions_envelope(items)


@_d.method("team.compositions.save", scope="operator.write")
async def _handle_team_compositions_save(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    name = str(data.get("name") or "").strip()
    if not name:
        raise RpcHandlerError("INVALID_REQUEST", "team.compositions.save 需要 name")
    goal = str(data.get("goal") or "").strip()
    members: list[dict[str, str]] = []
    for raw in data.get("members") or []:
        if not isinstance(raw, dict):
            continue
        role = str(raw.get("role") or "").strip()
        if not role:
            continue
        members.append({"role": role, "brief": str(raw.get("brief") or "").strip()})

    def _update() -> dict[str, Any]:
        items = _load_compositions()
        items = [item for item in items if item["name"] != name]
        items.append(
            {
                "id": f"team-{name.replace(' ', '-')}",
                "name": name,
                "goal": goal,
                "members": members,
            }
        )
        _write_json_atomic(
            _compositions_path(), items, code="TEAM_COMPOSITIONS_SAVE_FAILED"
        )
        return _compositions_envelope(items)

    return await run_in_threadpool(_update)


@_d.method("team.compositions.remove", scope="operator.write")
async def _handle_team_compositions_remove(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    name = str(data.get("name") or "").strip()
    if not name:
        raise RpcHandlerError("INVALID_REQUEST", "team.compositions.remove 需要 name")

    def _update() -> dict[str, Any]:
        items = [item for item in _load_compositions() if item["name"] != name]
        _write_json_atomic(
            _compositions_path(), items, code="TEAM_COMPOSITIONS_SAVE_FAILED"
        )
        return _compositions_envelope(items)

    return await run_in_threadpool(_update)


# --------------------------------------------------------------------------- #
# 模型档案（与 Rust 共用 ~/.marguerite/models.json）
# --------------------------------------------------------------------------- #


def _models_path() -> Path:
    return config_dir() / "models.json"


def _load_models() -> dict[str, Any]:
    payload = _read_json(_models_path(), code="MODELS_REGISTRY_UNREADABLE")
    if payload is None:
        return {"profiles": {}, "active": None, "copilot": None}
    if not isinstance(payload, dict) or not isinstance(payload.get("profiles", {}), dict):
        raise RpcHandlerError(
            "MODELS_REGISTRY_UNREADABLE",
            f"模型档案结构非法：{_models_path()}",
            details={"path": str(_models_path())},
        )
    payload.setdefault("profiles", {})
    payload.setdefault("active", None)
    payload.setdefault("copilot", None)
    return payload


def _models_payload(store: dict[str, Any]) -> dict[str, Any]:
    active = store.get("active")
    copilot = store.get("copilot")
    profiles: list[dict[str, Any]] = []
    for pid, raw in (store.get("profiles") or {}).items():
        if not isinstance(raw, dict):
            continue
        profiles.append(
            {
                "id": str(raw.get("id") or pid),
                "label": str(raw.get("label") or raw.get("id") or pid),
                "provider": str(raw.get("provider") or ""),
                "model": str(raw.get("model") or ""),
                "kind": str(raw.get("kind") or "cloud"),
                "source": "local" if raw.get("kind") == "local" else "cloud",
                "builtin": bool(raw.get("builtin")),
                "active": active == pid,
                "copilot": copilot == pid,
                "capabilities": raw.get("capabilities"),
                "capability": raw.get("capability"),
                "deprecated": bool(raw.get("deprecated")),
            }
        )
    profiles.sort(key=lambda item: (not item["active"], not item["builtin"], item["id"]))
    return {"ok": True, "active": active, "copilot": copilot, "profiles": profiles}


@_d.method("models.profiles.list", scope="operator.read")
async def _handle_models_profiles_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    return await run_in_threadpool(lambda: _models_payload(_load_models()))


@_d.method("models.profiles.set_active", scope="operator.write")
async def _handle_models_profiles_set_active(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    pid = str(data.get("id") or "").strip()
    if not pid:
        raise RpcHandlerError("INVALID_REQUEST", "models.profiles.set_active 需要 id")

    def _update() -> dict[str, Any]:
        store = _load_models()
        if pid not in (store.get("profiles") or {}):
            raise RpcHandlerError(
                "MODEL_PROFILE_NOT_FOUND",
                f"模型档案不存在：{pid}",
                details={"id": pid},
            )
        store["active"] = pid
        _write_json_atomic(_models_path(), store, code="MODELS_REGISTRY_SAVE_FAILED")
        return _models_payload(store)

    return await run_in_threadpool(_update)


@_d.method("models.profiles.set_copilot", scope="operator.write")
async def _handle_models_profiles_set_copilot(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    raw_id = data.get("id")
    pid = str(raw_id).strip() if raw_id else ""

    def _update() -> dict[str, Any]:
        store = _load_models()
        if pid and pid not in (store.get("profiles") or {}):
            raise RpcHandlerError(
                "MODEL_PROFILE_NOT_FOUND",
                f"模型档案不存在：{pid}",
                details={"id": pid},
            )
        store["copilot"] = pid or None
        _write_json_atomic(_models_path(), store, code="MODELS_REGISTRY_SAVE_FAILED")
        return _models_payload(store)

    return await run_in_threadpool(_update)


@_d.method("models.profiles.add", scope="operator.write")
async def _handle_models_profiles_add(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    pid = str(data.get("id") or "").strip()
    model = str(data.get("model") or "").strip()
    if not pid or not model:
        raise RpcHandlerError(
            "INVALID_REQUEST", "models.profiles.add 需要 id 与 model"
        )

    def _update() -> dict[str, Any]:
        store = _load_models()
        profiles = store["profiles"]
        if pid in profiles:
            raise RpcHandlerError(
                "MODEL_PROFILE_EXISTS",
                f"模型档案已存在：{pid}",
                details={"id": pid},
            )
        profiles[pid] = {
            "id": pid,
            "label": str(data.get("label") or pid),
            "provider": str(data.get("provider") or "custom"),
            "base_url": str(data.get("baseUrl") or data.get("base_url") or ""),
            "model": model,
            "kind": str(data.get("kind") or "cloud"),
            "builtin": False,
            "temperature": 0.7,
            "max_tokens": 4096,
        }
        if not store.get("active"):
            store["active"] = pid
        _write_json_atomic(_models_path(), store, code="MODELS_REGISTRY_SAVE_FAILED")
        return _models_payload(store)

    return await run_in_threadpool(_update)


@_d.method("models.profiles.remove", scope="operator.write")
async def _handle_models_profiles_remove(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    pid = str(data.get("id") or "").strip()
    if not pid:
        raise RpcHandlerError("INVALID_REQUEST", "models.profiles.remove 需要 id")

    def _update() -> dict[str, Any]:
        store = _load_models()
        profiles = store["profiles"]
        if pid not in profiles:
            raise RpcHandlerError(
                "MODEL_PROFILE_NOT_FOUND", f"模型档案不存在：{pid}", details={"id": pid}
            )
        if store.get("active") == pid:
            raise RpcHandlerError(
                "MODEL_PROFILE_ACTIVE",
                f"{pid} 是当前主模型，不能删除；先把别的档案设为主力",
                details={"id": pid},
            )
        profiles.pop(pid)
        if store.get("copilot") == pid:
            store["copilot"] = None
        _write_json_atomic(_models_path(), store, code="MODELS_REGISTRY_SAVE_FAILED")
        return _models_payload(store)

    return await run_in_threadpool(_update)


@_d.method("models.config_path", scope="operator.read")
async def _handle_models_config_path(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    path = _models_path()
    return {"ok": True, "path": str(path), "exists": path.is_file()}


# --------------------------------------------------------------------------- #
# MCP 服务器（~/.marguerite/config.yaml）
# --------------------------------------------------------------------------- #


def _config_path() -> Path:
    return config_dir() / "config.yaml"


def _load_yaml_config() -> dict[str, Any]:
    path = _config_path()
    try:
        import yaml
    except ImportError as exc:  # pragma: no cover - 依赖缺失时的可读降级
        raise RpcHandlerError(
            "MCP_CONFIG_UNAVAILABLE",
            "pyengine 缺少 PyYAML，无法读取 config.yaml 的 mcp 段",
            retryable=False,
        ) from exc
    if not path.is_file():
        return {}
    try:
        data = yaml.safe_load(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, yaml.YAMLError) as exc:
        raise RpcHandlerError(
            "MCP_CONFIG_UNREADABLE",
            f"读取 {path} 失败：{exc}",
            retryable=True,
            details={"path": str(path)},
        ) from exc
    return data if isinstance(data, dict) else {}


def _mcp_rows(config: dict[str, Any]) -> list[dict[str, Any]]:
    section = config.get("mcp") if isinstance(config.get("mcp"), dict) else {}
    servers = section.get("servers") if isinstance(section.get("servers"), list) else []
    rows: list[dict[str, Any]] = []
    for raw in servers:
        if not isinstance(raw, dict):
            continue
        args = raw.get("args") if isinstance(raw.get("args"), list) else []
        rows.append(
            {
                "name": str(raw.get("name") or ""),
                "command": str(raw.get("command") or ""),
                "args": [str(a) for a in args],
                "env": sorted(raw.get("env").keys()) if isinstance(raw.get("env"), dict) else [],
                "url": str(raw.get("url") or ""),
                "enabled": bool(raw.get("enabled", True)),
                "dsnRequired": False,
                "dsnConfigured": bool(str(raw.get("dsn") or "").strip()),
                "secretEnv": bool(raw.get("secret_env")),
            }
        )
    return rows


@_d.method("mcp.servers.list", scope="operator.read")
async def _handle_mcp_servers_list(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    config = await run_in_threadpool(_load_yaml_config)
    return {"ok": True, "servers": _mcp_rows(config), "catalog": []}


@_d.method("mcp.servers.add", scope="operator.write")
async def _handle_mcp_servers_add(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    name = str(data.get("name") or "").strip()
    url = str(data.get("url") or "").strip()
    command = str(data.get("command") or "").strip()
    if not name or not (url or command):
        raise RpcHandlerError(
            "INVALID_REQUEST", "mcp.servers.add 需要 name，以及 url 或 command"
        )

    def _update() -> dict[str, Any]:
        import yaml

        config = _load_yaml_config()
        section = config.setdefault("mcp", {})
        if not isinstance(section, dict):
            raise RpcHandlerError("MCP_CONFIG_UNREADABLE", "config.yaml 的 mcp 段不是映射")
        servers = section.setdefault("servers", [])
        if not isinstance(servers, list):
            raise RpcHandlerError("MCP_CONFIG_UNREADABLE", "config.yaml 的 mcp.servers 不是数组")
        for raw in servers:
            if isinstance(raw, dict) and str(raw.get("name") or "") == name:
                raise RpcHandlerError(
                    "MCP_SERVER_EXISTS", f"MCP 服务器已存在：{name}", details={"name": name}
                )
        row: dict[str, Any] = {"name": name, "enabled": True, "args": []}
        if url:
            row["url"] = url
        if command:
            row["command"] = command
        servers.append(row)
        _write_yaml_config(config, yaml)
        return {"ok": True, "servers": _mcp_rows(config), "catalog": []}

    return await run_in_threadpool(_update)


@_d.method("mcp.servers.remove", scope="operator.write")
async def _handle_mcp_servers_remove(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    name = str(data.get("name") or "").strip()
    if not name:
        raise RpcHandlerError("INVALID_REQUEST", "mcp.servers.remove 需要 name")

    def _update() -> dict[str, Any]:
        import yaml

        config = _load_yaml_config()
        section = config.get("mcp") if isinstance(config.get("mcp"), dict) else {}
        servers = section.get("servers") if isinstance(section.get("servers"), list) else []
        remaining = [
            raw
            for raw in servers
            if not (isinstance(raw, dict) and str(raw.get("name") or "") == name)
        ]
        if len(remaining) == len(servers):
            raise RpcHandlerError(
                "MCP_SERVER_NOT_FOUND", f"MCP 服务器不存在：{name}", details={"name": name}
            )
        section["servers"] = remaining
        config["mcp"] = section
        _write_yaml_config(config, yaml)
        return {"ok": True, "servers": _mcp_rows(config), "catalog": []}

    return await run_in_threadpool(_update)


def _write_yaml_config(config: dict[str, Any], yaml: Any) -> None:
    path = _config_path()
    tmp = path.with_suffix(path.suffix + ".tmp")
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp.write_text(
            yaml.safe_dump(config, allow_unicode=True, sort_keys=False),
            encoding="utf-8",
        )
        os.replace(tmp, path)
    except OSError as exc:
        raise RpcHandlerError(
            "MCP_CONFIG_WRITE_FAILED",
            f"写入 {path} 失败：{exc}",
            retryable=True,
            details={"path": str(path)},
        ) from exc


# --------------------------------------------------------------------------- #
# 会话行为 / 用户画像（读 Rust 的 sessions.db，只读打开）
# --------------------------------------------------------------------------- #


def _sessions_db() -> Path:
    return marguerite_home() / "sessions.db"


def _connect_sessions() -> sqlite3.Connection | None:
    path = _sessions_db()
    if not path.is_file():
        return None
    try:
        return sqlite3.connect(f"file:{path.as_posix()}?mode=ro", uri=True, timeout=3)
    except sqlite3.Error as exc:
        raise RpcHandlerError(
            "SESSIONS_DB_UNREADABLE",
            f"会话库不可读：{path}: {exc}",
            retryable=True,
            details={"path": str(path)},
        ) from exc


def _iso_to_ms(raw: Any) -> int | None:
    if not isinstance(raw, str) or not raw.strip():
        return None
    text = raw.strip().replace("Z", "+00:00")
    # SQLite 里存的是纳秒精度；Python 只吃到微秒，截断而不是失败。
    if "." in text:
        head, tail = text.split(".", 1)
        digits = "".join(ch for ch in tail if ch.isdigit())
        rest = tail[len(digits) :]
        text = f"{head}.{digits[:6]}{rest}"
    try:
        return int(datetime.fromisoformat(text).timestamp() * 1000)
    except ValueError:
        return None


def _behavior_summary(session_key: str | None) -> dict[str, Any]:
    conn = _connect_sessions()
    if conn is None:
        return {
            "session": session_key,
            "events": 0,
            "turns": 0,
            "user_messages": 0,
            "assistant_replies": 0,
            "tool_uses": [],
            "last_kind": None,
            "last_at_ms": None,
            "source": "sessions.db 不存在：本机还没有会话记录",
        }
    try:
        target = session_key
        if not target:
            row = conn.execute(
                "SELECT session_id FROM sessions ORDER BY updated_at DESC LIMIT 1"
            ).fetchone()
            target = row[0] if row else None
        if not target:
            return {
                "session": None,
                "events": 0,
                "turns": 0,
                "user_messages": 0,
                "assistant_replies": 0,
                "tool_uses": [],
                "last_kind": None,
                "last_at_ms": None,
            }
        rows = conn.execute(
            "SELECT role, tool_name, timestamp FROM session_messages "
            "WHERE session_id = ? ORDER BY rowid ASC",
            (target,),
        ).fetchall()
    finally:
        conn.close()

    user = sum(1 for role, _, _ in rows if role == "user")
    assistant = sum(1 for role, _, _ in rows if role == "assistant")
    counts: dict[str, int] = {}
    for role, tool, _ in rows:
        if role == "tool" and isinstance(tool, str) and tool.strip():
            counts[tool.strip()] = counts.get(tool.strip(), 0) + 1
    top = sorted(counts.items(), key=lambda item: (-item[1], item[0]))[:5]
    last = rows[-1] if rows else None
    return {
        "session": target,
        "events": len(rows),
        "turns": min(user, assistant),
        "user_messages": user,
        "assistant_replies": assistant,
        "tool_uses": [{"tool": tool, "count": count} for tool, count in top],
        "last_kind": (last[0] if last else None),
        "last_at_ms": (_iso_to_ms(last[2]) if last else None),
    }


@_d.method("memory.behavior.summary", scope="operator.read")
async def _handle_behavior_summary(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    raw = data.get("sessionKey") or data.get("session")
    session = str(raw).strip() if raw else None
    return await run_in_threadpool(_behavior_summary, session or None)


# 角色/专长信号逐条移植自 ``core/src/agent/profile.rs``：同一份词典、同一套
# 「计数最多者胜、同分按词典序」的确定性规则，避免两侧对同一个用户给出不同画像。
_ROLE_SIGNALS: tuple[tuple[str, tuple[str, ...]], ...] = (
    (
        "工程师",
        (
            "代码", "函数", "编译", "terminal", "命令行", "file", "重构", "bug",
            "部署", "rust", "python", "java", "typescript", "后端", "前端",
        ),
    ),
    (
        "数据分析师",
        ("数据", "sql", "图表", "统计", "分析", "可视化", "pandas", "excel", "指标"),
    ),
    ("研究员", ("搜索", "调研", "资料", "web", "文献", "对比", "综述")),
    ("写作助手", ("文章", "文案", "文档", "报告", "写作", "润色", "总结")),
)
_EXPERTISE_SIGNALS = (
    "Rust", "Python", "Java", "TypeScript", "JavaScript", "C++", "前端", "后端",
    "数据库", "SQL", "DevOps", "Kubernetes", "Docker", "机器学习", "数据分析",
    "NLP", "安全", "密码学", "区块链",
)


def _count_substrings(text: str, needles: tuple[str, ...]) -> int:
    lower = text.lower()
    return sum(lower.count(needle.lower()) for needle in needles)


def _detect_role(text: str) -> str:
    best: tuple[str, int] | None = None
    for role, signals in _ROLE_SIGNALS:
        count = _count_substrings(text, signals)
        if count > 0 and (best is None or count > best[1]):
            best = (role, count)
    return best[0] if best else "通用助手"


def _detect_tone(messages: list[tuple[str, str]]) -> str:
    assistant = "\n".join(text for role, text in messages if role == "assistant")
    if not assistant.strip():
        return "简洁专业"
    polite = _count_substrings(assistant, ("请", "您", "谢谢", "感谢"))
    excited = assistant.count("！") + assistant.count("!")
    sentences = [s for s in assistant.replace("\n", "。").split("。") if s.strip()]
    avg = sum(len(s) for s in sentences) / len(sentences) if sentences else 0.0
    style = "热情" if excited >= 2 else "礼貌" if polite >= 2 else "直接"
    verbosity = "简洁" if avg < 25 else "详尽" if avg > 80 else "稳健"
    return f"{style}{verbosity}"


def _detect_expertise(text: str) -> list[str]:
    lower = text.lower()
    scored = [(lower.count(k.lower()), k) for k in _EXPERTISE_SIGNALS]
    scored = [row for row in scored if row[0] > 0]
    scored.sort(key=lambda row: (-row[0], row[1]))
    return [keyword for _, keyword in scored[:5]]


def _auto_profile() -> dict[str, Any]:
    conn = _connect_sessions()
    if conn is None:
        return {
            "role": "通用用户",
            "tone": "自然",
            "expertise": "暂无足够数据生成画像，多对话后自动更新",
            "auto": True,
            "source_count": 0,
        }
    try:
        sessions = [
            row[0]
            for row in conn.execute(
                "SELECT session_id FROM sessions ORDER BY updated_at DESC LIMIT 20"
            ).fetchall()
        ]
        messages: list[tuple[str, str]] = []
        for session in sessions:
            for role, content in conn.execute(
                "SELECT role, content FROM session_messages "
                "WHERE session_id = ? ORDER BY rowid DESC LIMIT 20",
                (session,),
            ).fetchall():
                if isinstance(content, str) and content.strip():
                    messages.append((str(role), content))
    finally:
        conn.close()
    if not messages:
        return {
            "role": "通用用户",
            "tone": "自然",
            "expertise": "暂无足够数据生成画像，多对话后自动更新",
            "auto": True,
            "source_count": 0,
        }
    blob = "\n".join(text for _, text in messages)
    # 页面只渲染一行文本；数组会被 Vue 序列化成 JSON，故按中文顿号拼接。
    expertise = "、".join(_detect_expertise(blob)) or "通用"
    return {
        "role": _detect_role(blob),
        "tone": _detect_tone(messages),
        "expertise": expertise,
        "auto": True,
        "source_count": len(messages),
    }


@_d.method("agent.profile.auto", scope="operator.read")
async def _handle_agent_profile_auto(params: Any, ctx: RpcContext) -> dict[str, Any]:
    _ensure_object(params)
    return await run_in_threadpool(_auto_profile)


# --------------------------------------------------------------------------- #
# 能力路由报告（读 Rust 的 router_decision_log.jsonl）
# --------------------------------------------------------------------------- #


def _router_report(session: str, limit: int) -> dict[str, Any]:
    path = data_dir() / "router_decision_log.jsonl"
    if not path.is_file():
        return {
            "ok": True,
            "session": session,
            "decision": None,
            "history": [],
            "summary": {"total": 0, "note": "本机还没有路由决策台账"},
        }
    try:
        with path.open("rb") as handle:
            handle.seek(0, os.SEEK_END)
            size = handle.tell()
            start = max(0, size - _TAIL_BYTES)
            handle.seek(start)
            chunk = handle.read()
    except OSError as exc:
        raise RpcHandlerError(
            "ROUTER_LEDGER_UNREADABLE",
            f"读取 {path} 失败：{exc}",
            retryable=True,
            details={"path": str(path)},
        ) from exc
    lines = chunk.decode("utf-8", errors="replace").splitlines()
    if start > 0 and lines:
        lines = lines[1:]  # 第一行大概率被截断
    history: list[dict[str, Any]] = []
    tiers: dict[str, int] = {}
    for line in reversed(lines):
        if len(history) >= limit and not tiers:
            break
        try:
            row = json.loads(line)
        except json.JSONDecodeError:
            continue
        if not isinstance(row, dict):
            continue
        tier = str(row.get("tier") or "unknown")
        tiers[tier] = tiers.get(tier, 0) + 1
        if str(row.get("session") or "") != session:
            continue
        if len(history) < limit:
            history.append(row)
    return {
        "ok": True,
        "session": session,
        "decision": history[0] if history else None,
        "history": history,
        "summary": {"total": len(history), "tiers_in_tail": tiers},
    }


@_d.method("capability.router.report", scope="operator.read")
async def _handle_capability_router_report(params: Any, ctx: RpcContext) -> dict[str, Any]:
    data = _ensure_object(params)
    session = str(data.get("session") or data.get("sessionKey") or "").strip()
    if not session:
        raise RpcHandlerError("INVALID_REQUEST", "capability.router.report 需要 session")
    limit = _positive_int(data.get("limit")) or 10
    return await run_in_threadpool(_router_report, session, min(limit, 200))


# --------------------------------------------------------------------------- #
# 明确不可用的能力：可读领域错误（绝不回裸 METHOD_NOT_FOUND）
# --------------------------------------------------------------------------- #


def _unavailable(method: str, message: str, *, missing: str) -> None:
    raise RpcHandlerError(
        "CAPABILITY_UNAVAILABLE",
        message,
        retryable=False,
        details={"method": method, "missing": missing, "engine": "pyengine"},
    )


_TEAM_MISSING = "Rust gateway::orchestrate（团队编排执行器）"


@_d.method("team.run", scope="operator.write")
async def _handle_team_run(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "team.run",
        "团队编排执行器只在 Rust 引擎提供；当前 Python 引擎可执行单智能体与会话，"
        "没有多角色团队运行时，因此这次没有启动任何团队。",
        missing=_TEAM_MISSING,
    )


@_d.method("team.run.background", scope="operator.write")
async def _handle_team_run_background(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "team.run.background",
        "后台团队任务依赖 Rust 的长时任务台账与编排执行器；当前 Python 引擎没有该台账，"
        "不会创建后台任务。",
        missing=f"{_TEAM_MISSING} + automation::long_running",
    )


@_d.method("chat.clarify", scope="operator.write")
async def _handle_chat_clarify(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "chat.clarify",
        "开工问卷（澄清卡）由 Rust 网关的会话澄清队列生成；当前 Python 引擎只提供"
        "chat.clarify_submit（提交答案），没有开卡入口。",
        missing="gateway::clarify 的会话问卷队列",
    )


@_d.method("prompt.contract.report", scope="operator.read")
async def _handle_prompt_contract_report(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "prompt.contract.report",
        "提示词契约回执（最近 N 次组装与安全阀回退原因）只在 Rust 引擎记录；"
        "当前 Python 引擎没有该遥测，无法给出报告。",
        missing="gateway 提示词组装契约遥测",
    )


@_d.method("budget.energy.report", scope="operator.read")
async def _handle_budget_energy_report(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "budget.energy.report",
        "能量预算台账（固定 / 边际 / 后台开销）由 Rust 引擎核算；当前 Python 引擎"
        "没有该台账，不返回 0 值冒充「没有开销」。",
        missing="agent::energy_budget 台账",
    )


@_d.method("session.budget.get", scope="operator.read")
async def _handle_session_budget_get(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "session.budget.get",
        "会话级预算 cap 是 Rust 进程级 SessionState 的能力；当前 Python 引擎按轮次"
        "计算预算，没有会话级 cap 可读。",
        missing="gateway SessionState 的会话预算",
    )


@_d.method("session.budget.set", scope="operator.write")
async def _handle_session_budget_set(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "session.budget.set",
        "会话级预算 cap 是 Rust 进程级 SessionState 的能力；当前 Python 引擎没有"
        "该开关，写入不会生效，因此拒绝而不是假装保存。",
        missing="gateway SessionState 的会话预算",
    )


def _registry_unavailable(method: str) -> None:
    _unavailable(
        method,
        "Windows 注册表登记（HKCU 应用项）由 Rust 引擎负责；当前 Python 引擎不改"
        "注册表，避免两个引擎对同一键各写一份。",
        missing="gateway::registry（HKCU 登记）",
    )


@_d.method("registry.register", scope="operator.write")
async def _handle_registry_register(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _registry_unavailable("registry.register")


@_d.method("registry.unregister", scope="operator.write")
async def _handle_registry_unregister(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _registry_unavailable("registry.unregister")


@_d.method("registry.status", scope="operator.read")
async def _handle_registry_status(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _registry_unavailable("registry.status")


_DEEPSEEK_MISSING = "Rust provider::deepseek recipe 渲染/解析器"


@_d.method("model.deepseek.render", scope="operator.read")
async def _handle_deepseek_render(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "model.deepseek.render",
        "DeepSeek recipe 的 prompt 渲染器只在 Rust 引擎提供；当前 Python 引擎不会"
        "生成一份「看起来像」的渲染结果。",
        missing=_DEEPSEEK_MISSING,
    )


@_d.method("model.deepseek.parse", scope="operator.read")
async def _handle_deepseek_parse(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "model.deepseek.parse",
        "DeepSeek recipe 的原始输出解析器只在 Rust 引擎提供；当前 Python 引擎没有"
        "该解析器。",
        missing=_DEEPSEEK_MISSING,
    )


@_d.method("mcp.servers.probe", scope="operator.write")
async def _handle_mcp_probe(params: Any, ctx: RpcContext) -> None:
    _ensure_object(params)
    _unavailable(
        "mcp.servers.probe",
        "MCP 探测需要宿主进程管理器的握手与 tools/list；当前 Python 引擎不托管"
        "MCP 子进程，无法给出真实工具清单。",
        missing="mcp::host::HostManager",
    )


@_d.method("artifacts.open_in_system", scope="operator.write")
async def _handle_open_in_system(params: Any, ctx: RpcContext) -> dict[str, Any]:
    """用系统默认程序打开一个已存在的文件（路径必须真实存在）。"""
    data = _ensure_object(params)
    raw = str(data.get("path") or "").strip()
    if not raw:
        raise RpcHandlerError("INVALID_REQUEST", "artifacts.open_in_system 需要 path")
    path = Path(raw).expanduser()
    if not path.is_file():
        raise RpcHandlerError(
            "FILE_NOT_FOUND", f"文件不存在：{path}", details={"path": str(path)}
        )
    try:
        if sys.platform == "win32":
            os.startfile(str(path))  # type: ignore[attr-defined]
        elif sys.platform == "darwin":
            import subprocess

            subprocess.Popen(["open", str(path)])
        else:
            import subprocess

            subprocess.Popen(["xdg-open", str(path)])
    except OSError as exc:
        raise RpcHandlerError(
            "OPEN_FAILED", f"打开 {path} 失败：{exc}", details={"path": str(path)}
        ) from exc
    return {"code": 0, "path": str(path)}
