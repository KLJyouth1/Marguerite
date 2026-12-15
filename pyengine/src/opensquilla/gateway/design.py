"""设计稿画布后端（`/api/design/*`）：CRDT 操作日志、版本、presence、智能体生命周期。

# 为什么在这里而不是 Rust

与制片台同一条既有通道：Rust 网关对未显式实现的 `/api/*` 原样转给侧车
（`core/src/gateway/sidecar_proxy.rs`）。设计稿画布是新面，放这里可以不碰
`core/**` 与 `gui/src-tauri/**`（多会话热区 + 整包编译），又能被工作台同源调用。

# 协作模型：只追加 op，不 PUT 整份文档

`ops.jsonl` 是唯一真源。任何写入都是一条 CRDT op 追加，服务端负责：

1. 分配 Lamport `clock`（同一 doc 单调 +1，串行化）；
2. 按 `op.id` 去重（重复提交是无害的，客户端会重发）；
3. 分配 `order` 分数索引（智能体新建图层时落在最上层）。

因此**没有「后写覆盖」**：两个客户端同时改同一节点的不同字段，两条 op 都留下；
改同一字段时按 `(clock, actor)` 全序决出唯一结果，所有副本收敛到同一份文档
（见 `webui/src/design/crdt.ts` 与 `tests/test_gateway/test_design.py`）。

# 诚实边界

- 服务端**不渲染**像素：PNG 由前端 Canvas2D 导出。后端只导设计令牌 JSON。
- presence 只在内存里：进程重启后光标消失，但 actor 的 `status`（paused / taken_over /
  terminated）持久化在 `docs/<id>.json`，重启后仍然生效——暂停不是界面装饰。
- 被暂停 / 接管 / 终止的智能体，其 op 会被 **409 / 410 拒绝**，不是"仍然写入但界面变灰"。

# 数据布局（`~/.marguerite/design/`）

    docs/<docId>.json                   元数据：标题、actor 台账、lamport、orderSeq
    docs/<docId>/ops.jsonl              追加写：一行一个 op
    docs/<docId>/versions/<rev>.json    版本检查点：{rev, opCount, label, author, createdAt}
"""

from __future__ import annotations

import asyncio
import json
import os
import re
import threading
import time
import uuid
from pathlib import Path
from typing import Any

from starlette.applications import Starlette
from starlette.concurrency import run_in_threadpool
from starlette.requests import Request
from starlette.responses import JSONResponse
from starlette.routing import Route

from opensquilla.gateway.config import GatewayConfig
from opensquilla.gateway.origin_guard import (
    forbidden_origin_response,
    request_origin_allowed,
)

DESIGN_SCHEMA_VERSION = 1
#: 分数索引字母表（与 `webui/src/design/orderKey.ts` 必须逐字一致）。
ORDER_DIGITS = "0123456789abcdefghijklmnopqrstuvwxyz"
#: presence 超过这个时长没有心跳就判 stale（前端淡出光标，保留颜色位）。
PRESENCE_STALE_MS = 15_000
#: 长轮询单次最长挂起时间（秒）。
LONGPOLL_MAX_WAIT = 20.0

#: 合法 op 类型。`ins/del/mv/set/tok/ab` 是字段级 LWW；`tins/tdel` 是文本的字符级 RGA。
#: 文本**不允许**走 `set path=text`：那是整段覆盖，会静默吃掉别人的字。
OP_KINDS = {"ins", "del", "mv", "set", "tok", "ab", "tins", "tdel"}
#: 智能体语义命令 → 需要的参数（校验用）。
AGENT_COMMANDS = {
    "addRect",
    "addText",
    "addEllipse",
    "addLine",
    "move",
    "resize",
    "setStyle",
    "setText",
    "insertText",
    "delete",
    "select",
    "cursor",
    "highlight",
}

#: 智能体/人类状态机。`active` 之外的三个状态都会拒绝后续 op。
ACTOR_STATUSES = {"active", "paused", "taken_over", "terminated"}
_DOC_ID_RE = re.compile(r"^ds_[0-9a-f]{6,32}$")
_ACTOR_ID_RE = re.compile(r"^[A-Za-z][A-Za-z0-9:_-]{0,63}$")

#: 新建文档时的种子内容：一块 1440x900 画板 + 标题/副标题/色块，开箱就能看出是设计稿。
_SEED_LAYERS = [
    {
        "kind": "text",
        "name": "标题",
        "x": 96,
        "y": 108,
        "width": 620,
        "height": 64,
        "text": "Marguerite",
        "font": {"size": 48, "weight": 700, "lineHeight": 1.15, "color": "text"},
        "fill": "transparent",
    },
    {
        "kind": "text",
        "name": "副标题",
        "x": 96,
        "y": 186,
        "width": 560,
        "height": 28,
        "text": "多智能体设计稿画布 · 人机同屏协作",
        "font": {"size": 18, "weight": 400, "lineHeight": 1.4, "color": "text-muted"},
        "fill": "transparent",
    },
    {
        "kind": "rect",
        "name": "强调色块",
        "x": 96,
        "y": 260,
        "width": 180,
        "height": 12,
        "radius": 999,
        "fill": "accent",
    },
    {
        "kind": "rect",
        "name": "卡片",
        "x": 96,
        "y": 316,
        "width": 380,
        "height": 220,
        "radius": 18,
        "fill": "bg-surface",
        "stroke": "border",
    },
    {
        "kind": "rect",
        "name": "卡片内色块",
        "x": 128,
        "y": 352,
        "width": 96,
        "height": 96,
        "radius": 14,
        "fill": "ok",
    },
    {
        "kind": "text",
        "name": "卡片正文",
        "x": 128,
        "y": 464,
        "width": 316,
        "height": 44,
        "text": "拖动我，或者让智能体改我。所有改动都走 CRDT。",
        "font": {"size": 15, "weight": 400, "lineHeight": 1.5, "color": "text"},
        "fill": "transparent",
    },
]


class DesignValidationError(Exception):
    """入参不合法；`errors` 会原样回给调用方，不吞。"""

    def __init__(self, errors: list[str]):
        super().__init__("; ".join(errors))
        self.errors = errors


class DesignRequestTooLarge(DesignValidationError):
    """请求体超过 `MAX_BODY_BYTES`：必须在读进内存前拒绝（413）。"""


def _now_ms() -> int:
    return int(time.time() * 1000)


def _now_iso() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%S%z")


def _new_id(prefix: str) -> str:
    return f"{prefix}_{uuid.uuid4().hex[:10]}"


def _read_text_retry(path: Path, attempts: int = 8) -> str:
    """读文本，遇到 Windows 共享冲突就短等重试（另一个进程正在替换该文件）。"""
    for attempt in range(attempts):
        try:
            return path.read_text(encoding="utf-8")
        except PermissionError:
            if attempt == attempts - 1:
                raise
            time.sleep(0.005 * (attempt + 1))
    raise AssertionError("unreachable")


def _atomic_write_json(path: Path, payload: dict[str, Any]) -> None:
    """原子替换 JSON。

    Windows 上 `os.replace` 会因**同名临时文件冲突**或**读者仍持有句柄**而报
    `PermissionError: [WinError 5]`（实测：两个智能体同时改同一张稿时 meta 写失败）。
    两条约束由此而来：
    1. 临时文件名必须唯一（每次 uuid），否则两个写者会互删对方的 `.tmp`；
    2. 替换失败要在短窗口内重试——读者只是瞬时持有句柄，重试即可成功。
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f"{path.name}.{uuid.uuid4().hex[:10]}.tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    for attempt in range(12):
        try:
            os.replace(tmp, path)
            return
        except PermissionError:
            if attempt == 11:
                tmp.unlink(missing_ok=True)
                raise
            time.sleep(0.004 * (attempt + 1))


# --------------------------------------------------------------------------- #
# 分数索引（与前端 orderKey.ts 同一套规则）
# --------------------------------------------------------------------------- #
def _mid(a: str | None, b: str | None) -> str:
    """返回严格介于 ``a`` 与 ``b`` 之间的键（``b`` 为 None 表示"之后"）。"""
    if a == "":
        a = None
    if b == "":
        b = None
    if a is not None and b is not None and a >= b:
        raise DesignValidationError([f"order 区间非法：{a!r} >= {b!r}"])
    if a is None and b is None:
        return ORDER_DIGITS[18]
    if a is None:
        assert b is not None
        ib = ORDER_DIGITS.index(b[0])
        if ib == 0:
            return ORDER_DIGITS[0] + _mid(None, b[1:] or None)
        return ORDER_DIGITS[ib // 2]
    if b is None:
        ia = ORDER_DIGITS.index(a[-1])
        if ia == len(ORDER_DIGITS) - 1:
            return a + ORDER_DIGITS[18]
        return a[:-1] + ORDER_DIGITS[ia + 1]
    n = 0
    while n < len(a) and n < len(b) and a[n] == b[n]:
        n += 1
    if n > 0:
        return b[:n] + _mid(a[n:] or None, b[n:] or None)
    da = ORDER_DIGITS.index(a[0])
    db = ORDER_DIGITS.index(b[0])
    if db - da > 1:
        return ORDER_DIGITS[round((da + db) / 2)]
    if len(b) > 1:
        return b[0]
    return ORDER_DIGITS[da] + _mid(a[1:] or None, None)


def order_after(key: str | None) -> str:
    """生成排在最上层（最大）的新 order。"""
    return _mid(key or None, None)


# --------------------------------------------------------------------------- #
# 存储
# --------------------------------------------------------------------------- #
class DesignStore:
    """文档目录读写。所有写都是「追加 + 原子替换元数据」，没有整份文档覆写。"""

    def __init__(self, root: Path | None = None):
        self.root = Path(root) if root is not None else design_root()
        self.docs = self.root / "docs"
        self.docs.mkdir(parents=True, exist_ok=True)
        self._lock = threading.RLock()
        #: 每个 doc 已见 op id（去重）与最大 order（智能体插入用），首次访问时回放建立。
        self._op_ids: dict[str, set[str]] = {}
        self._max_order: dict[str, str] = {}
        #: presence 只存内存。
        self._presence: dict[str, dict[str, dict[str, Any]]] = {}

    # -- 路径 ---------------------------------------------------------------
    def meta_path(self, doc_id: str) -> Path:
        if not _DOC_ID_RE.match(doc_id or ""):
            raise DesignValidationError([f"docId 非法：{doc_id!r}"])
        return self.docs / f"{doc_id}.json"

    def ops_path(self, doc_id: str) -> Path:
        return self.docs / doc_id / "ops.jsonl"

    def versions_dir(self, doc_id: str) -> Path:
        return self.docs / doc_id / "versions"

    # -- 列表 / 创建 --------------------------------------------------------
    def list_docs(self) -> list[dict[str, Any]]:
        out: list[dict[str, Any]] = []
        for path in sorted(self.docs.glob("ds_*.json")):
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
            except Exception:  # noqa: BLE001 — 坏文件不该拖垮列表
                continue
            out.append(
                {
                    "id": data.get("id"),
                    "title": data.get("title") or "",
                    "rev": data.get("rev") or 0,
                    "updatedAt": data.get("updatedAt") or "",
                    "actors": len(data.get("actors") or {}),
                }
            )
        out.sort(key=lambda d: d.get("updatedAt") or "", reverse=True)
        return out

    def create(self, title: str, *, seed: bool = True) -> dict[str, Any]:
        doc_id = _new_id("ds")
        ts = _now_iso()
        meta = {
            "schemaVersion": DESIGN_SCHEMA_VERSION,
            "id": doc_id,
            "title": (title or "未命名设计稿").strip()[:120],
            "createdAt": ts,
            "updatedAt": ts,
            "rev": 0,
            "lamport": 0,
            "orderSeq": 0,
            "actors": {},
        }
        self.meta_path(doc_id).parent.mkdir(parents=True, exist_ok=True)
        self.ops_path(doc_id).parent.mkdir(parents=True, exist_ok=True)
        self.ops_path(doc_id).write_text("", encoding="utf-8")
        self._op_ids[doc_id] = set()
        self._max_order[doc_id] = ""
        _atomic_write_json(self.meta_path(doc_id), meta)
        if seed:
            self._seed(doc_id, meta)
        return self.load_meta(doc_id)

    def _seed(self, doc_id: str, meta: dict[str, Any]) -> None:
        """种子内容也走 op 通道，保证"新建文档 = 回放 op"这一条路径唯一。"""
        artboard_id = "artboard:main"
        layers: list[dict[str, Any]] = []
        order = ""
        for index, spec in enumerate(_SEED_LAYERS):
            order = order_after(order)
            layer = {
                "id": f"L{index + 1:03d}",
                "parent": artboard_id,
                "order": order,
                "name": spec["name"],
                "kind": spec["kind"],
                "x": spec["x"],
                "y": spec["y"],
                "width": spec["width"],
                "height": spec["height"],
                "visible": True,
                "locked": False,
                "opacity": 1,
                "rotation": 0,
                "radius": spec.get("radius", 0),
                "fill": spec.get("fill", "transparent"),
                "stroke": spec.get("stroke", ""),
                "strokeWidth": 1 if spec.get("stroke") else 0,
            }
            # 文本正文不进 `ins`：正文由 tins/tdel 的字符级 RGA 定义（见上方 §3.1 注释）。
            if spec.get("font"):
                layer["font"] = spec["font"]
            layers.append(layer)
        ops = [
            {
                "k": "ab",
                "aid": artboard_id,
                "path": "name",
                "value": "画板 1",
                "actor": "system",
            },
            {"k": "ab", "aid": artboard_id, "path": "width", "value": 1440, "actor": "system"},
            {"k": "ab", "aid": artboard_id, "path": "height", "value": 900, "actor": "system"},
            {"k": "ab", "aid": artboard_id, "path": "x", "value": 0, "actor": "system"},
            {"k": "ab", "aid": artboard_id, "path": "y", "value": 0, "actor": "system"},
            {"k": "ab", "aid": artboard_id, "path": "background", "value": "bg", "actor": "system"},
            {"k": "tok", "path": "color.accent", "value": "accent", "actor": "system"},
            {"k": "tok", "path": "color.text", "value": "text", "actor": "system"},
            {"k": "tok", "path": "color.surface", "value": "bg-surface", "actor": "system"},
            {"k": "tok", "path": "color.border", "value": "border", "actor": "system"},
            {"k": "tok", "path": "space.md", "value": 16, "actor": "system"},
            {"k": "tok", "path": "radius.card", "value": 18, "actor": "system"},
        ]
        for index, layer in enumerate(layers):
            ops.append({"k": "ins", "layer": layer, "actor": "system"})
            text = _SEED_LAYERS[index].get("text")
            if text:
                # 种子文本也走字符级 RGA，保证"新建文档 = 回放 op"只有一条路径。
                chars = list(str(text))
                ops.append(
                    {
                        "k": "tins",
                        "lid": layer["id"],
                        "after": None,
                        "ids": [f"{layer['id']}:c{i}" for i in range(len(chars))],
                        "chars": chars,
                        "actor": "system",
                    }
                )
        self.append_ops(doc_id, ops, actor="system")

    # -- 读 -----------------------------------------------------------------
    def load_meta(self, doc_id: str) -> dict[str, Any]:
        """读元数据。

        进程内读也要拿锁：Windows 上"读者持有句柄"会让写者的 `os.replace` 失败，
        而元数据读取是最高频的（每个 agent 命令/presence 都要读一遍）。跨进程的
        瞬时句柄冲突由 `_atomic_write_json` / `_read_text_retry` 的重试兜住。
        """
        path = self.meta_path(doc_id)
        with self._lock:
            if not path.is_file():
                raise FileNotFoundError(doc_id)
            return json.loads(_read_text_retry(path))

    def save_meta(self, meta: dict[str, Any]) -> dict[str, Any]:
        meta = dict(meta)
        meta["updatedAt"] = _now_iso()
        _atomic_write_json(self.meta_path(meta["id"]), meta)
        return meta

    def read_ops(self, doc_id: str, since: int = 0) -> list[dict[str, Any]]:
        path = self.ops_path(doc_id)
        if not path.is_file():
            return []
        out: list[dict[str, Any]] = []
        with path.open("r", encoding="utf-8") as handle:
            for index, line in enumerate(handle):
                if index < since:
                    continue
                line = line.strip()
                if not line:
                    continue
                try:
                    out.append(json.loads(line))
                except json.JSONDecodeError:
                    # 半行（崩溃截断）只影响这一条，保留其余可读 op，不整份丢弃。
                    continue
        return out

    def _ensure_index(self, doc_id: str) -> None:
        if doc_id in self._op_ids:
            return
        ids: set[str] = set()
        max_order = ""
        for op in self.read_ops(doc_id):
            op_id = op.get("id")
            if isinstance(op_id, str):
                ids.add(op_id)
            order = op.get("layer", {}).get("order") if op.get("k") == "ins" else None
            if op.get("k") == "mv":
                order = op.get("order")
            if isinstance(order, str) and order > max_order:
                max_order = order
        self._op_ids[doc_id] = ids
        self._max_order[doc_id] = max_order

    def count_ops(self, doc_id: str) -> int:
        return len(self.read_ops(doc_id))

    def max_order(self, doc_id: str) -> str:
        self._ensure_index(doc_id)
        return self._max_order.get(doc_id, "")

    def next_order(self, doc_id: str) -> str:
        key = order_after(self.max_order(doc_id) or None)
        self._max_order[doc_id] = key
        return key

    def _unique_actor_label(self, meta: dict[str, Any], actor_id: str, requested: Any) -> str:
        """参与者显示名：默认「用户-短id」，同文档内不允许两个人同名。

        老客户端 join 时只传 `我`（历史默认值）或什么都不传，这里统一派生；
        自定义昵称重复时追加短 id 破重，保证画布上的光标/软锁能指名道姓。
        """
        text = str(requested or "").strip()[:64]
        if not text or text == "我":
            text = f"用户-{actor_id[-4:]}"
        used = {
            str(record.get("label") or "").strip()
            for other_id, record in (meta.get("actors") or {}).items()
            if other_id != actor_id
        }
        if text in used:
            text = f"{text}-{actor_id[-4:]}"
            if text in used:
                text = f"{text}-{actor_id[-8:]}"
        return text[:64]

    def register_actor(self, doc_id: str, actor: dict[str, Any]) -> dict[str, Any]:
        """登记/更新参与者。人类重连不重置状态；智能体的生命周期只能由人改。"""
        actor_id = str(actor.get("id") or "").strip()
        if not _ACTOR_ID_RE.match(actor_id):
            raise DesignValidationError([f"actor.id 非法：{actor_id!r}"])
        kind = actor.get("kind") if actor.get("kind") in {"human", "agent"} else "human"
        with self._lock:
            meta = self.load_meta(doc_id)
            actors = meta.setdefault("actors", {})
            existing = actors.get(actor_id) or {}
            status = existing.get("status")
            if kind == "agent" and status not in ACTOR_STATUSES:
                status = "active"
            if kind == "human" and status in {"paused", "taken_over", "terminated"}:
                status = "active"
            requested_label = actor.get("label") or existing.get("label")
            if not requested_label and kind != "human":
                # 智能体没给名字时沿用 actor id（agent:atlas）；人类一律派生「用户-短id」。
                requested_label = actor_id
            record = {
                "id": actor_id,
                "label": self._unique_actor_label(meta, actor_id, requested_label),
                "kind": kind,
                "level": int(actor.get("level") if actor.get("level") is not None else existing.get("level") or 1),
                "color": str(actor.get("color") or existing.get("color") or "")[:32],
                "status": status or "active",
                "taskId": actor.get("taskId") or existing.get("taskId") or "",
                "joinedAt": existing.get("joinedAt") or _now_ms(),
                "updatedAt": _now_ms(),
            }
            actors[actor_id] = record
            self.save_meta(meta)
            return record

    def actor_status(self, doc_id: str, actor_id: str) -> str:
        meta = self.load_meta(doc_id)
        record = (meta.get("actors") or {}).get(actor_id) or {}
        return str(record.get("status") or "active")

    def set_lifecycle(self, doc_id: str, actor_id: str, action: str, by: str) -> dict[str, Any]:
        mapping = {
            "pause": "paused",
            "resume": "active",
            "takeover": "taken_over",
            "terminate": "terminated",
        }
        if action not in mapping:
            raise DesignValidationError([f"action 必须是 {sorted(mapping)} 之一"])
        with self._lock:
            meta = self.load_meta(doc_id)
            actors = meta.setdefault("actors", {})
            record = actors.get(actor_id)
            if not record:
                raise FileNotFoundError(actor_id)
            if record.get("kind") != "agent":
                raise DesignValidationError(["只能对人类之外（kind=agent）的参与者暂停/接管/终止"])
            record["status"] = mapping[action]
            record["statusBy"] = by or "human"
            record["statusAt"] = _now_ms()
            record["updatedAt"] = _now_ms()
            actors[actor_id] = record
            self.save_meta(meta)
            if mapping[action] in {"paused", "taken_over", "terminated"}:
                live = self._presence.get(doc_id, {}).get(actor_id)
                if live is not None:
                    live["paused"] = True
                    live["status"] = mapping[action]
                    live["at"] = _now_ms()
            if mapping[action] == "terminated":
                self._presence.get(doc_id, {}).pop(actor_id, None)
            return record

    # -- 写 -----------------------------------------------------------------
    def append_ops(
        self,
        doc_id: str,
        ops: list[dict[str, Any]],
        *,
        actor: str,
        replay: bool = False,
    ) -> tuple[list[dict[str, Any]], int]:
        """追加 op。返回（被接受的 op, 当前 op 总数）。

        重复 `id` 直接跳过（客户端重发无害）；非法 op 抛 `DesignValidationError`，
        整批拒绝——不做"部分写入"。

        `replay=True` 保留 op 自带的 `clock`/`id`，用于把另一个副本的日志原样导入
        （收敛测试与灾后恢复）；HTTP 层不暴露这个开关，线上写路径永远是服务端分配 clock。
        """
        with self._lock:
            meta = self.load_meta(doc_id)
            self._ensure_index(doc_id)
            seen = self._op_ids.setdefault(doc_id, set())
            accepted: list[dict[str, Any]] = []
            errors: list[str] = []
            lamport = int(meta.get("lamport") or 0)
            max_order = self._max_order.get(doc_id, "")
            for raw in ops:
                if not isinstance(raw, dict):
                    errors.append("op 必须是对象")
                    continue
                kind = raw.get("k")
                if kind not in OP_KINDS:
                    errors.append(f"op.k 非法：{kind!r}")
                    continue
                op_actor = str(raw.get("actor") or actor or "").strip()
                if not _ACTOR_ID_RE.match(op_actor):
                    errors.append(f"op.actor 非法：{op_actor!r}")
                    continue
                status = (meta.get("actors") or {}).get(op_actor, {}).get("status")
                if status in {"paused", "taken_over", "terminated"}:
                    # 这一条是硬要求：暂停后 op 真的被拒，不是界面变灰。
                    errors.append(
                        f"{op_actor} 处于 {status}，拒绝写入（op k={kind} lid={raw.get('lid')}）"
                    )
                    continue
                if replay:
                    raw_clock = raw.get("clock")
                    if not isinstance(raw_clock, int) or raw_clock < 0:
                        errors.append("replay 的 op 必须带非负整数 clock")
                        continue
                    clock = raw_clock
                    lamport = max(lamport, clock)
                else:
                    lamport += 1
                    clock = lamport
                op_id = raw.get("id")
                if not isinstance(op_id, str) or not op_id:
                    op_id = f"{op_actor}:{clock}"
                if op_id in seen:
                    continue
                op: dict[str, Any] = {"id": op_id, "actor": op_actor, "clock": clock, "k": kind}
                if kind == "ins":
                    layer = raw.get("layer")
                    if not isinstance(layer, dict):
                        errors.append("ins 缺少 layer")
                        continue
                    lid = str(layer.get("id") or "").strip()
                    if not lid:
                        errors.append("ins.layer.id 缺失")
                        continue
                    order = layer.get("order")
                    if not isinstance(order, str) or not order:
                        order = order_after(max_order or None)
                    layer = dict(layer)
                    layer["order"] = order
                    layer.setdefault("parent", "artboard:main")
                    op["layer"] = layer
                    if order > max_order:
                        max_order = order
                elif kind in {"del", "mv"}:
                    lid = str(raw.get("lid") or "").strip()
                    if not lid:
                        errors.append(f"{kind} 缺少 lid")
                        continue
                    op["lid"] = lid
                    if kind == "mv":
                        order = raw.get("order")
                        if not isinstance(order, str) or not order:
                            order = order_after(max_order or None)
                        op["parent"] = str(raw.get("parent") or "artboard:main")[:80]
                        op["order"] = order
                        if order > max_order:
                            max_order = order
                elif kind == "set":
                    lid = str(raw.get("lid") or "").strip()
                    path = str(raw.get("path") or "").strip()
                    if path == "text":
                        errors.append(
                            "文本正文不能走 set path=text（那是整段 LWW 覆盖，会吃掉并发输入的字）；"
                            "用 tins/tdel 字符级 op"
                        )
                        continue
                    if not lid or not re.match(r"^[A-Za-z][A-Za-z0-9.]{0,39}$", path):
                        errors.append(f"set 需要 lid + path：lid={lid!r} path={path!r}")
                        continue
                    op["lid"] = lid
                    op["path"] = path
                    op["value"] = raw.get("value")
                elif kind == "tins":
                    lid = str(raw.get("lid") or "").strip()
                    ids = raw.get("ids")
                    chars = raw.get("chars")
                    after = raw.get("after")
                    if not lid:
                        errors.append("tins 缺少 lid")
                        continue
                    if not isinstance(ids, list) or not isinstance(chars, list):
                        errors.append("tins 需要 ids[] 与 chars[]")
                        continue
                    if not ids or len(ids) != len(chars):
                        errors.append(
                            f"tins 的 ids/chars 必须等长且非空：{len(ids)} vs {len(chars)}"
                            if isinstance(ids, list) and isinstance(chars, list)
                            else "tins 的 ids/chars 必须等长且非空"
                        )
                        continue
                    if after is not None and not isinstance(after, str):
                        errors.append("tins.after 必须是字符 id 或 null")
                        continue
                    op["lid"] = lid
                    op["after"] = after
                    op["ids"] = [str(item) for item in ids]
                    op["chars"] = [str(item) for item in chars]
                elif kind == "tdel":
                    lid = str(raw.get("lid") or "").strip()
                    ids = raw.get("ids")
                    if not lid or not isinstance(ids, list) or not ids:
                        errors.append("tdel 需要 lid 与非空 ids[]")
                        continue
                    op["lid"] = lid
                    op["ids"] = [str(item) for item in ids]
                    op["deleted"] = bool(raw.get("deleted", True))
                elif kind == "tok":
                    path = str(raw.get("path") or "").strip()
                    if not re.match(r"^(color|fontSize|space|radius|shadow)\.[A-Za-z0-9_-]{1,40}$", path):
                        errors.append(f"tok.path 非法：{path!r}")
                        continue
                    op["path"] = path
                    op["value"] = raw.get("value")
                elif kind == "ab":
                    aid = str(raw.get("aid") or "").strip()
                    path = str(raw.get("path") or "").strip()
                    if not aid or not re.match(r"^[A-Za-z][A-Za-z0-9._-]{0,39}$", path):
                        errors.append(f"ab 需要 aid + path：aid={aid!r} path={path!r}")
                        continue
                    op["aid"] = aid
                    op["path"] = path
                    op["value"] = raw.get("value")
                seen.add(op_id)
                accepted.append(op)
            if errors:
                raise DesignValidationError(errors)
            if accepted:
                self.ops_path(doc_id).parent.mkdir(parents=True, exist_ok=True)
                with self.ops_path(doc_id).open("a", encoding="utf-8") as handle:
                    for op in accepted:
                        handle.write(json.dumps(op, ensure_ascii=False) + "\n")
                meta["lamport"] = lamport
                meta["rev"] = int(meta.get("rev") or 0) + len(accepted)
                meta["updatedAt"] = _now_iso()
                _atomic_write_json(self.meta_path(doc_id), meta)
                self._max_order[doc_id] = max_order
            return accepted, int(meta.get("rev") or 0)

    # -- 版本 ---------------------------------------------------------------
    def list_versions(self, doc_id: str) -> list[dict[str, Any]]:
        out: list[dict[str, Any]] = []
        directory = self.versions_dir(doc_id)
        if not directory.is_dir():
            return out
        for path in sorted(directory.glob("v*.json")):
            try:
                out.append(json.loads(path.read_text(encoding="utf-8")))
            except Exception:  # noqa: BLE001
                continue
        out.sort(key=lambda v: int(v.get("rev") or 0), reverse=True)
        return out

    def create_version(self, doc_id: str, label: str, author: str) -> dict[str, Any]:
        with self._lock:
            ops = self.read_ops(doc_id)
            meta = self.load_meta(doc_id)
            rev = int(meta.get("rev") or 0)
            existing = self.list_versions(doc_id)
            version = {
                "rev": rev,
                "opCount": len(ops),
                "label": (label or "").strip()[:120] or f"版本 {rev}",
                "author": (author or "").strip()[:64] or "unknown",
                "createdAt": _now_iso(),
                "createdAtMs": _now_ms(),
                "previousRev": existing[0]["rev"] if existing else 0,
            }
            _atomic_write_json(self.versions_dir(doc_id) / f"v{rev:08d}.json", version)
            return version

    def version_ops(self, doc_id: str, rev: int) -> list[dict[str, Any]]:
        for version in self.list_versions(doc_id):
            if int(version.get("rev") or 0) == rev:
                return self.read_ops(doc_id, 0)[: int(version.get("opCount") or 0)]
        raise FileNotFoundError(f"版本不存在：rev={rev}")

    # -- presence -----------------------------------------------------------
    def update_presence(self, doc_id: str, payload: dict[str, Any]) -> dict[str, Any]:
        actor_id = str(payload.get("actor") or "").strip()
        if not _ACTOR_ID_RE.match(actor_id):
            raise DesignValidationError([f"actor 非法：{actor_id!r}"])
        self._ensure_actor(doc_id, actor_id, payload)
        status = self.actor_status(doc_id, actor_id)
        now = _now_ms()
        # 光标锚（相对图层左上角的偏移）只做透传与轻校验：合并逻辑在客户端。
        # 有了它，别人拖动画布/图层时光标跟随图层，而不是钉在旧的世界坐标上。
        anchor = payload.get("anchor")
        if isinstance(anchor, dict) and isinstance(anchor.get("lid"), str):
            anchor = {
                "lid": anchor["lid"][:128],
                "dx": float(anchor["dx"]) if isinstance(anchor.get("dx"), (int, float)) else 0.0,
                "dy": float(anchor["dy"]) if isinstance(anchor.get("dy"), (int, float)) else 0.0,
            }
        else:
            anchor = None
        record = {
            "actor": actor_id,
            "cursor": payload.get("cursor") if isinstance(payload.get("cursor"), dict) else None,
            "anchor": anchor,
            "selection": [str(item) for item in (payload.get("selection") or [])][:200],
            "editing": payload.get("editing") if isinstance(payload.get("editing"), dict) else None,
            "tool": str(payload.get("tool") or "select")[:32],
            "paused": status in {"paused", "taken_over", "terminated"},
            "status": status,
            "at": now,
            "clientSentAt": payload.get("sentAt") if isinstance(payload.get("sentAt"), (int, float)) else None,
            "serverTime": now,
        }
        with self._lock:
            self._presence.setdefault(doc_id, {})[actor_id] = record
        return record

    def _ensure_actor(self, doc_id: str, actor_id: str, payload: dict[str, Any]) -> None:
        meta = self.load_meta(doc_id)
        existing = (meta.get("actors") or {}).get(actor_id)
        if existing is not None:
            # presence 也可携带昵称：老客户端没有 join 改名入口，改变昵称后
            # 只要继续上报 presence，服务端的参与者名就会跟着更新。
            requested = str(payload.get("label") or "").strip()
            if requested and requested != str(existing.get("label") or ""):
                # 只改名字，别把 kind/level/color 重置掉（智能体可能靠 presence 改名）。
                self.register_actor(
                    doc_id,
                    {
                        "id": actor_id,
                        "label": requested,
                        "kind": existing.get("kind"),
                        "level": existing.get("level"),
                        "color": existing.get("color"),
                        "taskId": existing.get("taskId"),
                    },
                )
            return
        self.register_actor(
            doc_id,
            {
                "id": actor_id,
                "label": payload.get("label") or actor_id,
                "kind": payload.get("kind") or ("agent" if actor_id.startswith("agent:") else "human"),
                "level": payload.get("level"),
                "color": payload.get("color"),
            },
        )

    def presence_snapshot(self, doc_id: str) -> dict[str, Any]:
        meta = self.load_meta(doc_id)
        now = _now_ms()
        live = self._presence.get(doc_id, {})
        out: list[dict[str, Any]] = []
        for actor_id, record in live.items():
            item = dict(record)
            item["stale"] = (now - int(record.get("at") or 0)) > PRESENCE_STALE_MS
            item["ageMs"] = now - int(record.get("at") or 0)
            out.append(item)
        return {
            "ok": True,
            "serverTime": now,
            "presence": out,
            "actors": self._display_actors(meta),
            "rev": int(meta.get("rev") or 0),
        }

    def _display_actors(self, meta: dict[str, Any]) -> list[dict[str, Any]]:
        """参与者展示名：历史数据里的「我」/空名转成「用户-短id」，同文档内去重。

        这一步只影响读出的快照，不写回磁盘：老客户端即使带着旧的 `我` 标签，
        也会被显示成可区分的名字，不会两人都叫「我」。
        """
        out: list[dict[str, Any]] = []
        seen: set[str] = set()
        for raw in (meta.get("actors") or {}).values():
            item = dict(raw)
            label = str(item.get("label") or "").strip()
            if not label or label == "我":
                label = f"用户-{str(item.get('id') or '')[-4:]}"
            if label in seen:
                label = f"{label}-{str(item.get('id') or '')[-6:]}"
            item["label"] = label
            seen.add(label)
            out.append(item)
        return out

    def clear_presence(self, doc_id: str, actor_id: str) -> None:
        with self._lock:
            self._presence.get(doc_id, {}).pop(actor_id, None)


def design_root() -> Path:
    """设计稿数据根目录：`~/.marguerite/design`（与 studio 同级，用户可见数据）。"""
    override = os.environ.get("MARGUERITE_HOME", "").strip()
    home = Path(override).expanduser() if override else Path.home() / ".marguerite"
    return home / "design"


# --------------------------------------------------------------------------- #
# 语义命令 → CRDT op（智能体走这条路，人走画布 UI 但产出同样形状的 op）
# --------------------------------------------------------------------------- #
def _num(value: Any, field: str, errors: list[str]) -> float | None:
    if value is None:
        return None
    try:
        number = float(value)
    except (TypeError, ValueError):
        errors.append(f"{field} 必须是数字，收到 {value!r}")
        return None
    if number != number or number in (float("inf"), float("-inf")):  # NaN / inf
        errors.append(f"{field} 不是有限数字")
        return None
    return number


def _num_id(value: Any) -> str:
    number = float(value)
    return str(int(number)) if number == int(number) else repr(number)


def _layer_id(store: DesignStore, doc_id: str, raw: Any, errors: list[str]) -> str | None:
    lid = str(raw or "").strip()
    if not lid:
        errors.append("缺少 layerId")
        return None
    known = set()
    for op in store.read_ops(doc_id):
        if op.get("k") == "ins":
            known.add(str((op.get("layer") or {}).get("id")))
        elif op.get("k") == "del":
            known.discard(str(op.get("lid")))
    if lid not in known:
        errors.append(f"图层不存在：{lid}")
        return None
    return lid


def build_agent_ops(
    store: DesignStore,
    doc_id: str,
    actor: str,
    command: dict[str, Any],
    base_time: int | None = None,
) -> tuple[list[dict[str, Any]], dict[str, Any] | None]:
    """把一条语义命令翻译成 op 列表；同时返回要更新的 presence（若有）。"""
    if not isinstance(command, dict):
        raise DesignValidationError(["command 必须是对象"])
    name = str(command.get("op") or command.get("command") or "").strip()
    if name not in AGENT_COMMANDS:
        raise DesignValidationError([f"不支持的命令：{name!r}（可用：{sorted(AGENT_COMMANDS)}）"])
    errors: list[str] = []
    ops: list[dict[str, Any]] = []
    presence: dict[str, Any] | None = None
    seq = base_time or _now_ms()

    if name in {"addRect", "addText", "addEllipse", "addLine"}:
        kind = {
            "addRect": "rect",
            "addText": "text",
            "addEllipse": "ellipse",
            "addLine": "line",
        }[name]
        order = store.next_order(doc_id)
        lid = f"L{seq}{uuid.uuid4().hex[:4]}"
        layer = {
            "id": lid,
            "parent": str(command.get("parent") or "artboard:main"),
            "order": order,
            "name": str(command.get("name") or {"rect": "矩形", "text": "文字", "ellipse": "椭圆", "line": "直线"}[kind])[:60],
            "kind": kind,
            "x": _num(command.get("x"), "x", errors) or 0.0,
            "y": _num(command.get("y"), "y", errors) or 0.0,
            "width": _num(command.get("width"), "width", errors) or (240.0 if kind != "text" else 320.0),
            "height": _num(command.get("height"), "height", errors) or (160.0 if kind != "text" else 56.0),
            "visible": True,
            "locked": False,
            "opacity": _num(command.get("opacity"), "opacity", errors) or 1.0,
            "rotation": _num(command.get("rotation"), "rotation", errors) or 0.0,
            "radius": _num(command.get("radius"), "radius", errors) or 0.0,
            "fill": str(command.get("fill") or ("transparent" if kind == "text" else "accent")),
            "stroke": str(command.get("stroke") or ""),
            "strokeWidth": _num(command.get("strokeWidth"), "strokeWidth", errors) or 0.0,
        }
        if kind == "text":
            layer["font"] = {
                "size": _num(command.get("fontSize"), "fontSize", errors) or 18.0,
                "weight": _num(command.get("fontWeight"), "fontWeight", errors) or 400.0,
                "lineHeight": 1.4,
                "color": str(command.get("color") or "text"),
            }
        ops.append({"k": "ins", "layer": layer})
        if kind == "text":
            initial = list(str(command.get("text") or "文字"))
            ops.append(
                {
                    "k": "tins",
                    "lid": lid,
                    "after": None,
                    "ids": [f"{lid}:c{i}" for i in range(len(initial))],
                    "chars": initial,
                }
            )
        presence = {"cursor": {"x": layer["x"] + layer["width"] / 2, "y": layer["y"] + layer["height"] / 2},
                     "selection": [lid], "editing": {"lid": lid, "path": "ins"}}
    elif name == "move":
        lid = _layer_id(store, doc_id, command.get("layerId"), errors)
        if lid and not errors:
            x = _num(command.get("x"), "x", errors)
            y = _num(command.get("y"), "y", errors)
            dx = _num(command.get("dx"), "dx", errors)
            dy = _num(command.get("dy"), "dy", errors)
            current = _materialize_layer(store, doc_id, lid)
            if current is None:
                errors.append(f"图层不存在：{lid}")
            else:
                if x is not None:
                    ops.append({"k": "set", "lid": lid, "path": "x", "value": x})
                elif dx is not None:
                    ops.append({"k": "set", "lid": lid, "path": "x", "value": current["x"] + dx})
                if y is not None:
                    ops.append({"k": "set", "lid": lid, "path": "y", "value": y})
                elif dy is not None:
                    ops.append({"k": "set", "lid": lid, "path": "y", "value": current["y"] + dy})
                if not ops:
                    errors.append("move 需要 x/y 或 dx/dy")
                else:
                    presence = {
                        "cursor": {
                            "x": (x if x is not None else current["x"] + (dx or 0)) + current["width"] / 2,
                            "y": (y if y is not None else current["y"] + (dy or 0)) + current["height"] / 2,
                        },
                        "selection": [lid],
                        "editing": {"lid": lid, "path": "position"},
                    }
    elif name == "resize":
        lid = _layer_id(store, doc_id, command.get("layerId"), errors)
        if lid and not errors:
            width = _num(command.get("width"), "width", errors)
            height = _num(command.get("height"), "height", errors)
            if width is None and height is None:
                errors.append("resize 需要 width 或 height")
            if width is not None:
                ops.append({"k": "set", "lid": lid, "path": "width", "value": max(1.0, width)})
            if height is not None:
                ops.append({"k": "set", "lid": lid, "path": "height", "value": max(1.0, height)})
            existing = _materialize_layer(store, doc_id, lid)
            if existing is not None:
                presence = {
                    "cursor": {
                        "x": existing["x"] + (width if width is not None else existing["width"]),
                        "y": existing["y"] + (height if height is not None else existing["height"]),
                    },
                    "selection": [lid],
                    "editing": {"lid": lid, "path": "size"},
                }
    elif name == "setStyle":
        lid = _layer_id(store, doc_id, command.get("layerId"), errors)
        style = command.get("style") if isinstance(command.get("style"), dict) else command
        allowed = {
            "fill": "fill",
            "stroke": "stroke",
            "strokeWidth": "strokeWidth",
            "radius": "radius",
            "opacity": "opacity",
            "rotation": "rotation",
            "fontSize": "font.size",
            "fontWeight": "font.weight",
            "lineHeight": "font.lineHeight",
            "letterSpacing": "font.letterSpacing",
            "align": "font.align",
            "color": "font.color",
            "shadow": "shadow",
            "imageUrl": "imageUrl",
            "name": "name",
        }
        if lid and not errors:
            for key, path in allowed.items():
                if key not in style:
                    continue
                value = style[key]
                if key in {"rotation", "opacity", "fontSize", "fontWeight", "lineHeight", "radius", "strokeWidth", "letterSpacing"}:
                    parsed = _num(value, key, errors)
                    if parsed is None:
                        continue
                    value = parsed
                ops.append({"k": "set", "lid": lid, "path": path, "value": value})
            if not ops:
                errors.append(f"setStyle 没有可写字段（可用：{sorted(allowed)}）")
            else:
                presence = {"selection": [lid], "editing": {"lid": lid, "path": "style"}}
    elif name == "setText":
        lid = _layer_id(store, doc_id, command.get("layerId"), errors)
        text = command.get("text")
        if not isinstance(text, str):
            errors.append("setText 需要 text 字符串")
        if lid and not errors:
            current, ids = materialize_text(store, doc_id, lid)
            tail = f"{actor.replace(':', '_')}#{seq}"
            ops.extend(
                diff_text_ops(lid, current, ids, text[:4000], actor=actor, id_base=tail)
            )
            if not ops:
                # 文本没变：不产生空 op，也不假装写过。
                return [], {"selection": [lid], "editing": {"lid": lid, "path": "text"}}
            presence = {"selection": [lid], "editing": {"lid": lid, "path": "text"}}
    elif name == "insertText":
        # 字符级插入：`after` 指向前一个字符 id，所以两个智能体同时往同一处打字
        # 两段都会保留、顺序由 RGA 定序收敛。setText 是「整段替换」，语义上是命令级
        # 覆盖（后执行的命令按新文本做 diff），要验证"并发不丢字"必须用这条命令。
        lid = _layer_id(store, doc_id, command.get("layerId"), errors)
        text = command.get("text")
        if not isinstance(text, str) or not text:
            errors.append("insertText 需要非空 text 字符串")
        if lid and not errors:
            current, ids = materialize_text(store, doc_id, lid)
            raw_at = command.get("at")
            if raw_at is None:
                at = len(current)
            elif isinstance(raw_at, (int, float)) and not isinstance(raw_at, bool):
                at = max(0, min(len(current), int(raw_at)))
            else:
                errors.append("insertText 的 at 必须是数字")
                at = 0
            if not errors:
                after = ids[at - 1] if at > 0 else None
                tail = f"{actor.replace(':', '_')}#{seq}"
                chars = list(text[:4000])
                ops.append(
                    {
                        "k": "tins",
                        "lid": lid,
                        "after": after,
                        "ids": [f"{tail}:i{index}" for index in range(len(chars))],
                        "chars": chars,
                    }
                )
                presence = {"selection": [lid], "editing": {"lid": lid, "path": "text"}}
    elif name == "delete":
        lid = _layer_id(store, doc_id, command.get("layerId"), errors)
        if lid and not errors:
            ops.append({"k": "del", "lid": lid})
            presence = {"selection": [], "editing": None}
    elif name == "select":
        ids = [str(item) for item in (command.get("layerIds") or [])][:200]
        presence = {"selection": ids, "editing": None}
    elif name == "cursor":
        presence = {
            "cursor": {
                "x": _num(command.get("x"), "x", errors) or 0.0,
                "y": _num(command.get("y"), "y", errors) or 0.0,
            }
        }
    elif name == "highlight":
        lid = _layer_id(store, doc_id, command.get("layerId"), errors)
        if lid and not errors:
            presence = {"selection": [lid], "editing": {"lid": lid, "path": "inspect"}}

    if errors:
        raise DesignValidationError(errors)
    return ops, presence


def materialize_layers(
    store: DesignStore, doc_id: str, ops: list[dict[str, Any]] | None = None
) -> dict[str, dict[str, Any]]:
    """把整份图层表从 op 日志还原；**任意投递顺序**结果相同（CRDT 收敛判据）。

    `set` 比 `ins` 先到时先挂在 `pending` 上，`ins` 到达后立刻补放——这就是
    "op 乱序不丢字段"的实现，也是客户端 `crdt.ts` 的同一条规则。
    """
    layers: dict[str, dict[str, Any]] = {}
    stamps: dict[tuple[str, str], tuple[int, str]] = {}
    pending: dict[str, list[dict[str, Any]]] = {}
    for op in ops if ops is not None else store.read_ops(doc_id):
        kind = op.get("k")
        if kind == "ins":
            layer = dict(op["layer"])
            layer.setdefault("id", "")
            layers[layer["id"]] = layer
            for buffered in pending.pop(layer["id"], []):
                _apply_set(layers, stamps, buffered)
        elif kind == "del":
            layers.pop(str(op.get("lid")), None)
            stamps.pop((str(op.get("lid")), ""), None)
        elif kind == "set":
            lid = str(op.get("lid"))
            if lid in layers:
                _apply_set(layers, stamps, op)
            else:
                pending.setdefault(lid, []).append(op)
    for layer in layers.values():
        layer.pop("_stamps", None)
    return layers


def _apply_set(
    layers: dict[str, dict[str, Any]],
    stamps: dict[tuple[str, str], tuple[int, str]],
    op: dict[str, Any],
) -> None:
    lid = str(op.get("lid"))
    layer = layers.get(lid)
    if layer is None:
        return
    path = str(op.get("path"))
    stamp = (int(op.get("clock") or 0), str(op.get("actor") or ""))
    if stamp <= stamps.get((lid, path), (-1, "")):
        return
    stamps[(lid, path)] = stamp
    _apply_path(layer, path, op.get("value"))


def materialize_text(store: DesignStore, doc_id: str, lid: str) -> tuple[str, list[str]]:
    """把某文本图层还原成 `(正文, 与正文字符一一对应的 id 数组)`。

    字符级 RGA：每个字符有 `after` 前驱；同一前驱下的并发插入按 `(seq, actor)` **降序**，
    与前端 `webui/src/design/crdt.ts` 逐字一致。已删除的字符保留为结构锚点（墓碑），
    因此"删掉前面的字"不会让后面别人插的字丢失。
    """
    chars: dict[str, dict[str, Any]] = {}
    order: list[str] = []
    # 先到的 tdel 可能指向尚未到达的 tins（断线补发、乱序投递都会发生）：
    # 把它挂在 pending_del 上，等字符出现时补放。否则"删除"会被后到的插入抹掉，
    # 两个副本对同一份 op 集合给出不同正文——这是乱序收敛的真实 bug。
    pending_del: dict[str, tuple[tuple[int, str], bool]] = {}
    for op in store.read_ops(doc_id):
        kind = op.get("k")
        if kind == "tins" and str(op.get("lid")) == lid:
            after = op.get("after")
            ids = op.get("ids") or []
            texts = op.get("chars") or []
            for index, cid in enumerate(ids):
                cid = str(cid)
                if cid in chars:
                    continue
                clock = int(op.get("clock") or 0)
                actor = str(op.get("actor") or "")
                buffered = pending_del.get(cid)
                chars[cid] = {
                    "ch": texts[index] if index < len(texts) else "",
                    "after": after if index == 0 else str(ids[index - 1]),
                    "seq": clock,
                    "actor": actor,
                    "del": bool(buffered[1]) if buffered else False,
                    "delStamp": buffered[0] if buffered else (-1, ""),
                }
                order.append(cid)
        elif kind == "tdel" and str(op.get("lid")) == lid:
            stamp = (int(op.get("clock") or 0), str(op.get("actor") or ""))
            deleted = bool(op.get("deleted", True))
            for cid in op.get("ids") or []:
                cid = str(cid)
                seen = pending_del.get(cid)
                if seen is None or stamp > seen[0]:
                    pending_del[cid] = (stamp, deleted)
                entry = chars.get(cid)
                if entry is None:
                    continue
                if stamp > entry["delStamp"]:
                    entry["delStamp"] = stamp
                    entry["del"] = deleted
    children: dict[str | None, list[str]] = {}
    for cid in order:
        children.setdefault(chars[cid]["after"], []).append(cid)

    def sort_key(cid: str) -> tuple[int, str]:
        entry = chars[cid]
        return (int(entry["seq"]), str(entry["actor"]))

    # 降序：同一位置上的并发插入按 (clock, actor) 大者在前。
    for bucket in children.values():
        bucket.sort(key=sort_key, reverse=True)

    out_text: list[str] = []
    out_ids: list[str] = []

    def walk(parent: str | None) -> None:
        for cid in children.get(parent, []):
            entry = chars[cid]
            if not entry["del"]:
                out_text.append(str(entry["ch"]))
                out_ids.append(cid)
            walk(cid)

    walk(None)
    return "".join(out_text), out_ids


def diff_text_ops(
    lid: str,
    current_text: str,
    current_ids: list[str],
    target_text: str,
    *,
    actor: str,
    id_base: str,
) -> list[dict[str, Any]]:
    """把「整段替换」翻译成前后缀 diff 后的 tdel + tins（最小改动，尽量不碰别人的字）。"""
    if current_text == target_text:
        return []
    prefix = 0
    limit = min(len(current_text), len(target_text))
    while prefix < limit and current_text[prefix] == target_text[prefix]:
        prefix += 1
    suffix = 0
    while (
        suffix < limit - prefix
        and current_text[len(current_text) - 1 - suffix] == target_text[len(target_text) - 1 - suffix]
    ):
        suffix += 1
    remove = current_ids[prefix : len(current_ids) - suffix]
    insert_chars = list(target_text[prefix : len(target_text) - suffix])
    ops: list[dict[str, Any]] = []
    if remove:
        ops.append({"k": "tdel", "lid": lid, "ids": remove, "deleted": True, "actor": actor})
    if insert_chars:
        after = current_ids[prefix - 1] if prefix > 0 else None
        ops.append(
            {
                "k": "tins",
                "lid": lid,
                "after": after,
                "ids": [f"{id_base}#{i}" for i in range(len(insert_chars))],
                "chars": insert_chars,
                "actor": actor,
            }
        )
    return ops


def _materialize_layer(store: DesignStore, doc_id: str, lid: str) -> dict[str, Any] | None:
    """从 op 日志还原单个图层（只为了算相对位移与光标位置，不是完整渲染）。"""
    layer: dict[str, Any] | None = None
    for op in store.read_ops(doc_id):
        kind = op.get("k")
        if kind == "ins" and str((op.get("layer") or {}).get("id")) == lid:
            layer = dict(op["layer"])
        elif kind == "del" and str(op.get("lid")) == lid:
            layer = None
        elif kind == "set" and str(op.get("lid")) == lid and layer is not None:
            _apply_path(layer, str(op.get("path")), op.get("value"))
    if layer is not None and layer.get("kind") == "text":
        text, ids = materialize_text(store, doc_id, lid)
        layer["text"] = text
        layer["textIds"] = ids
    return layer


def _apply_path(target: dict[str, Any], path: str, value: Any) -> None:
    parts = path.split(".")
    node = target
    for part in parts[:-1]:
        child = node.get(part)
        if not isinstance(child, dict):
            child = {}
            node[part] = child
        node = child
    node[parts[-1]] = value


def materialize_tokens(store: DesignStore, doc_id: str) -> dict[str, Any]:
    """导出令牌：按 `(clock, actor)` 取每个路径的最新值，再合并默认值。"""
    best: dict[str, tuple[int, str, Any]] = {}
    for op in store.read_ops(doc_id):
        if op.get("k") != "tok":
            continue
        path = str(op.get("path"))
        clock = int(op.get("clock") or 0)
        actor = str(op.get("actor") or "")
        current = best.get(path)
        if current is None or (clock, actor) > (current[0], current[1]):
            best[path] = (clock, actor, op.get("value"))
    tokens: dict[str, dict[str, Any]] = {
        "color": {},
        "fontSize": {},
        "space": {},
        "radius": {},
        "shadow": {},
    }
    for path, (_, _, value) in best.items():
        group, _, name = path.partition(".")
        tokens.setdefault(group, {})[name] = value
    defaults = {
        "color": {"accent": "accent", "text": "text", "textMuted": "text-muted", "surface": "bg-surface", "border": "border", "ok": "ok", "warn": "warn", "danger": "danger"},
        "fontSize": {"xs": 12, "sm": 14, "md": 16, "lg": 20, "xl": 24, "2xl": 32, "display": 48},
        "space": {"xs": 4, "sm": 8, "md": 16, "lg": 24, "xl": 32, "2xl": 48},
        "radius": {"none": 0, "sm": 4, "md": 8, "card": 18, "pill": 999},
        "shadow": {"sm": "0 1px 3px rgba(0,0,0,.18)", "lg": "0 18px 48px rgba(0,0,0,.32)"},
    }
    for group, values in defaults.items():
        merged = dict(values)
        merged.update(tokens.get(group) or {})
        tokens[group] = merged
    return tokens


# --------------------------------------------------------------------------- #
# HTTP
# --------------------------------------------------------------------------- #
def _json(payload: Any, status: int = 200) -> JSONResponse:
    return JSONResponse(payload, status_code=status)


def _error(message: str, status: int = 400, **extra: Any) -> JSONResponse:
    return _json({"ok": False, "error": message, **extra}, status)


#: 单个请求体的硬上限：流式读入时超限即拒，不把整个 body 攒进内存。
MAX_BODY_BYTES = 16 * 1024 * 1024


async def _body(request: Request) -> dict[str, Any]:
    declared = request.headers.get("content-length")
    if declared:
        try:
            declared_bytes = int(declared)
        except ValueError:
            raise DesignValidationError(["Content-Length 非法"]) from None
        if declared_bytes > MAX_BODY_BYTES:
            raise DesignRequestTooLarge([f"请求体超过 {MAX_BODY_BYTES} 字节上限"])
    chunks: list[bytes] = []
    total = 0
    async for chunk in request.stream():
        total += len(chunk)
        if total > MAX_BODY_BYTES:
            raise DesignRequestTooLarge([f"请求体超过 {MAX_BODY_BYTES} 字节上限"])
        chunks.append(chunk)
    raw = b"".join(chunks)
    if not raw:
        return {}
    payload = json.loads(raw)
    if not isinstance(payload, dict):
        raise DesignValidationError(["请求体必须是 JSON 对象"])
    return payload


def register_design_routes(
    app: Starlette,
    *,
    config: GatewayConfig | None = None,
    store: DesignStore | None = None,
) -> None:
    design_store = store or DesignStore()
    #: 长轮询等待器：每次追加 op 时 set + 换新 Event。
    events: dict[str, asyncio.Event] = {}

    def notify(doc_id: str) -> None:
        event = events.get(doc_id)
        if event is not None:
            event.set()

    def guarded(request: Request) -> JSONResponse | None:
        if not request_origin_allowed(request, config):
            return forbidden_origin_response()
        return None

    # -- 文档 ---------------------------------------------------------------
    async def list_docs(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        return _json({"ok": True, "docs": await run_in_threadpool(design_store.list_docs)})

    async def create_doc(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            payload = await _body(request)
        except DesignRequestTooLarge as exc:
            return _error(str(exc), 413)
        except (json.JSONDecodeError, UnicodeDecodeError):
            return _error("请求体必须是 JSON 对象", 400)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        try:
            meta = await run_in_threadpool(
                design_store.create, str(payload.get("title") or ""), seed=bool(payload.get("seed", True))
            )
        except Exception as exc:  # noqa: BLE001
            return _error(f"新建文档失败：{type(exc).__name__}: {exc}", 500)
        return _json({"ok": True, "doc": meta})

    async def get_doc(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            meta = await run_in_threadpool(design_store.load_meta, doc_id)
            ops = await run_in_threadpool(design_store.read_ops, doc_id, 0)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        return _json({"ok": True, "doc": meta, "ops": ops})

    async def append_ops(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            payload = await _body(request)
        except DesignRequestTooLarge as exc:
            return _error(str(exc), 413)
        except (json.JSONDecodeError, UnicodeDecodeError):
            return _error("请求体必须是 JSON 对象", 400)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        ops = payload.get("ops")
        if not isinstance(ops, list):
            return _error("ops 必须是数组", 400)
        actor = str(payload.get("actor") or "").strip()
        try:
            accepted, rev = await run_in_threadpool(
                design_store.append_ops, doc_id, ops, actor=actor
            )
        except DesignValidationError as exc:
            # 暂停/接管/终止的写入走这里：409 让调用方知道"没写进去"。
            status = 409 if any("拒绝写入" in item for item in exc.errors) else 400
            return _error(str(exc), status, errors=exc.errors)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        if accepted:
            notify(doc_id)
        return _json({"ok": True, "accepted": accepted, "rev": rev})

    async def stream_ops(request: Request):  # type: ignore[no-untyped-def]
        """增量拉取。`wait` 秒内没有新 op 就返回空数组（长轮询）。

        不写任何东西：GET 只读，符合本项目"不在 GET 上做写操作"的口径。
        """
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            since = int(request.query_params.get("since") or 0)
            wait = min(LONGPOLL_MAX_WAIT, max(0.0, float(request.query_params.get("wait") or 0)))
        except ValueError:
            return _error("since/wait 必须是数字", 400)
        try:
            await run_in_threadpool(design_store.load_meta, doc_id)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        deadline = time.monotonic() + wait
        while True:
            ops = await run_in_threadpool(design_store.read_ops, doc_id, since)
            if ops or wait <= 0:
                break
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                break
            event = events.setdefault(doc_id, asyncio.Event())
            try:
                await asyncio.wait_for(event.wait(), timeout=remaining)
            except asyncio.TimeoutError:
                pass
            finally:
                if events.get(doc_id) is event:
                    events[doc_id] = asyncio.Event()
        meta = await run_in_threadpool(design_store.load_meta, doc_id)
        return _json(
            {
                "ok": True,
                "ops": ops,
                "since": since,
                "next": since + len(ops),
                "rev": int(meta.get("rev") or 0),
                "serverTime": _now_ms(),
            }
        )

    # -- 参与者 -------------------------------------------------------------
    async def join(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            payload = await _body(request)
            record = await run_in_threadpool(design_store.register_actor, doc_id, payload)
        except DesignRequestTooLarge as exc:
            return _error(str(exc), 413)
        except (json.JSONDecodeError, UnicodeDecodeError):
            return _error("请求体必须是 JSON 对象", 400)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        return _json({"ok": True, "actor": record})

    async def presence_write(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            payload = await _body(request)
            record = await run_in_threadpool(design_store.update_presence, doc_id, payload)
        except DesignRequestTooLarge as exc:
            return _error(str(exc), 413)
        except (json.JSONDecodeError, UnicodeDecodeError):
            return _error("请求体必须是 JSON 对象", 400)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        # 回包带 serverTime 与客户端 sentAt 的回显：这是 presence 延迟的**可测量口径**。
        return _json({"ok": True, "presence": record, "serverTime": _now_ms()})

    async def presence_read(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            snapshot = await run_in_threadpool(design_store.presence_snapshot, doc_id)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        return _json(snapshot)

    async def lifecycle(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        actor_id = request.path_params["actor_id"]
        try:
            payload = await _body(request)
            by = str(payload.get("by") or "human")
            record = await run_in_threadpool(
                design_store.set_lifecycle, doc_id, actor_id, str(payload.get("action") or ""), by
            )
        except DesignRequestTooLarge as exc:
            return _error(str(exc), 413)
        except (json.JSONDecodeError, UnicodeDecodeError):
            return _error("请求体必须是 JSON 对象", 400)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"参与者不存在：{actor_id}", 404)
        notify(doc_id)
        return _json({"ok": True, "actor": record})

    async def agent_command(request: Request):  # type: ignore[no-untyped-def]
        """智能体入口：语义命令 → CRDT op。暂停/接管/终止在这里被**硬拒绝**。"""
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            payload = await _body(request)
        except DesignRequestTooLarge as exc:
            return _error(str(exc), 413)
        except (json.JSONDecodeError, UnicodeDecodeError):
            return _error("请求体必须是 JSON 对象", 400)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        actor = str(payload.get("actor") or "").strip()
        if not _ACTOR_ID_RE.match(actor):
            return _error("actor 必须是合法参与者 id（如 agent:atlas）", 400)

        class _Paused(Exception):
            def __init__(self, actor_id: str, status: str):
                self.actor_id = actor_id
                self.status = status

        class _Terminated(Exception):
            def __init__(self, actor_id: str):
                self.actor_id = actor_id

        def run() -> tuple[list[dict[str, Any]], int, dict[str, Any]]:
            design_store.register_actor(
                doc_id,
                {
                    "id": actor,
                    "label": payload.get("label") or actor,
                    "kind": "agent",
                    "level": payload.get("level"),
                    "color": payload.get("color"),
                },
            )
            status = design_store.actor_status(doc_id, actor)
            if status == "terminated":
                raise _Terminated(actor)
            if status in {"paused", "taken_over"}:
                raise _Paused(actor, status)
            ops, presence = build_agent_ops(
                design_store, doc_id, actor, payload.get("command") or {}
            )
            for op in ops:
                op["actor"] = actor
            accepted, rev = design_store.append_ops(doc_id, ops, actor=actor)
            merged = {
                "actor": actor,
                "label": payload.get("label") or actor,
                "kind": "agent",
                "level": payload.get("level"),
                "color": payload.get("color"),
                "tool": "agent",
                "sentAt": _now_ms(),
            }
            if presence:
                merged.update({key: value for key, value in presence.items() if value is not None})
            record = design_store.update_presence(doc_id, merged)
            return accepted, rev, record

        try:
            accepted, rev, presence = await run_in_threadpool(run)
        except DesignValidationError as exc:
            return _error(str(exc), 400, errors=exc.errors)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        except _Paused as exc:  # type: ignore[misc]
            return _error(
                f"{exc.actor_id} 当前为 {exc.status}，命令未执行（人已暂停/接管该智能体）",
                409,
                actorStatus=exc.status,
            )
        except _Terminated as exc:  # type: ignore[misc]
            return _error(
                f"{exc.actor_id} 已被终止，命令未执行",
                410,
                actorStatus="terminated",
            )
        if accepted:
            notify(doc_id)
        return _json({"ok": True, "accepted": accepted, "rev": rev, "presence": presence})

    # -- 版本 / 导出 ---------------------------------------------------------
    async def versions(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        if request.method == "POST":
            try:
                payload = await _body(request)
                version = await run_in_threadpool(
                    design_store.create_version,
                    doc_id,
                    str(payload.get("label") or ""),
                    str(payload.get("author") or ""),
                )
            except DesignRequestTooLarge as exc:
                return _error(str(exc), 413)
            except (json.JSONDecodeError, UnicodeDecodeError):
                return _error("请求体必须是 JSON 对象", 400)
            except DesignValidationError as exc:
                return _error(str(exc), 400)
            except FileNotFoundError:
                return _error(f"文档不存在：{doc_id}", 404)
            return _json({"ok": True, "version": version})
        try:
            items = await run_in_threadpool(design_store.list_versions, doc_id)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        return _json({"ok": True, "versions": items})

    async def version_detail(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            rev = int(request.path_params["rev"])
            ops = await run_in_threadpool(design_store.version_ops, doc_id, rev)
        except ValueError:
            return _error("rev 必须是整数", 400)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError as exc:
            return _error(str(exc), 404)
        return _json({"ok": True, "rev": rev, "ops": ops, "opCount": len(ops)})

    async def export_tokens(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        doc_id = request.path_params["doc_id"]
        try:
            tokens = await run_in_threadpool(materialize_tokens, design_store, doc_id)
            meta = await run_in_threadpool(design_store.load_meta, doc_id)
        except DesignValidationError as exc:
            return _error(str(exc), 400)
        except FileNotFoundError:
            return _error(f"文档不存在：{doc_id}", 404)
        return _json(
            {
                "ok": True,
                "docId": doc_id,
                "rev": int(meta.get("rev") or 0),
                "generatedAt": _now_iso(),
                "tokens": tokens,
            }
        )

    app.router.routes.extend(
        [
            Route("/api/design/docs", list_docs, methods=["GET"]),
            Route("/api/design/docs", create_doc, methods=["POST"]),
            Route("/api/design/docs/{doc_id}", get_doc, methods=["GET"]),
            Route("/api/design/docs/{doc_id}/ops", append_ops, methods=["POST"]),
            Route("/api/design/docs/{doc_id}/ops", stream_ops, methods=["GET"]),
            Route("/api/design/docs/{doc_id}/join", join, methods=["POST"]),
            Route("/api/design/docs/{doc_id}/presence", presence_write, methods=["POST"]),
            Route("/api/design/docs/{doc_id}/presence", presence_read, methods=["GET"]),
            Route(
                "/api/design/docs/{doc_id}/agents/{actor_id}/lifecycle",
                lifecycle,
                methods=["POST"],
            ),
            Route("/api/design/docs/{doc_id}/agent", agent_command, methods=["POST"]),
            Route("/api/design/docs/{doc_id}/versions", versions, methods=["GET", "POST"]),
            Route("/api/design/docs/{doc_id}/versions/{rev}", version_detail, methods=["GET"]),
            Route("/api/design/docs/{doc_id}/export/tokens.json", export_tokens, methods=["GET"]),
        ]
    )


__all__ = [
    "DESIGN_SCHEMA_VERSION",
    "DesignStore",
    "DesignValidationError",
    "build_agent_ops",
    "design_root",
    "materialize_tokens",
    "order_after",
    "register_design_routes",
]
