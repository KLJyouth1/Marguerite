"""统一媒体工作流契约的 **Python 侧镜像**（工单 #38 · T4 轨）。

真源是 `core/src/tools/media_workflow.rs`（PRD F1/F5/F8）。这里不重新定义规则，只做
两件 Rust 侧做不了的事：

1. 让制片台后端（`studio.py`）能在**不依赖 Rust 网关 RPC** 的前提下拿到同一套
   校验/拓扑/失败分支判定 —— 边从此参与调度，图不再只是可视化；
2. 把 `FailurePolicy.maxRetries` 变成真消费的停止条件（重试 → 降级 → 人工接管）。

两端对齐点（各自的单测钉住同一份九节点图与同一个拓扑序）：
`script → shot → prompt → continuity → sound → generate → asset → review → canvas`。

诚实边界：本模块是纯决策函数，不碰网络、不起进程、不写文件；副作用由调用方执行后
回报状态。证据门禁（动作类节点成功必须带外部副作用 token）与 Rust 侧同口径。
"""

from __future__ import annotations

import hashlib
import json
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import Any

# --------------------------------------------------------------------------- #
# 契约常量（与 media_workflow.rs / webui/src/studio/mediaWorkflow.ts 同口径）
# --------------------------------------------------------------------------- #

#: 动作语义 class_type 前缀（对齐 `scripts/check_action_evidence` 的动作类清单）。
ACTION_EVIDENCE_CLASS_TYPES = ("run", "start", "launch", "exec", "download", "stop")

#: 插值档诚实标注（PRD F5 规则 2）。
INTERPOLATION_LABEL = "插值放大，非超分"

#: 超分通道（PRD F5 规则 1）：与 Rust `UpscaleChannel` / TS `UpscaleChannel` 同名取值。
UPSCALE_CHANNELS = ("realesrgan", "comfy-upscale", "lanczos")

#: 节点状态（序列化取值，三端一致）。
NODE_PENDING = "pending"
NODE_SUCCEEDED = "succeeded"
NODE_FAILED = "failed"
NODE_DEGRADED = "degraded"
NODE_MANUAL = "manual-takeover"
NODE_STATUSES = (NODE_PENDING, NODE_SUCCEEDED, NODE_FAILED, NODE_DEGRADED, NODE_MANUAL)

#: 终态（不再由调度器推进的状态）。
TERMINAL_STATUSES = frozenset({NODE_SUCCEEDED, NODE_DEGRADED, NODE_MANUAL})

#: 九阶段顺序（与 `webui/src/studio/model.ts` 的 WORKFLOW_KINDS 完全一致）。
WORKFLOW_KINDS: tuple[str, ...] = (
    "script",
    "shot",
    "prompt",
    "continuity",
    "sound",
    "generate",
    "asset",
    "review",
    "canvas",
)

#: kind → class_type（既有工具面的一个入口；画布是编排层不是第五个执行引擎）。
WORKFLOW_CLASS_TYPES: dict[str, str] = {
    "script": "screenplay.export",
    "shot": "storyboard.breakdown",
    "prompt": "prompt.build",
    "continuity": "continuity.check",
    "sound": "audio.plan",
    "generate": "run.video_gen",
    "asset": "asset.index",
    "review": "exec.review",
    "canvas": "ffmpeg.render",
}

#: kind → 产出字段（连线覆盖校验的来源）。
WORKFLOW_OUTPUTS: dict[str, tuple[str, ...]] = {
    "script": ("script",),
    "shot": ("shots",),
    "prompt": ("prompt",),
    "continuity": ("continuity",),
    "sound": ("audio",),
    "generate": ("clip",),
    "asset": ("asset",),
    "review": ("review",),
    "canvas": ("timeline",),
}

#: kind → 必需输入字段（默认只要求直接前驱的产出；显式边可再收紧）。
WORKFLOW_REQUIRED_INPUTS: dict[str, tuple[str, ...]] = {
    "script": (),
    "shot": ("script",),
    "prompt": ("shots",),
    "continuity": ("prompt",),
    "sound": ("continuity",),
    "generate": ("audio",),
    "asset": ("clip",),
    "review": ("asset",),
    "canvas": ("review",),
}

#: 失败分支默认值（重试次数在这里被定义，而不是散落在调用方）。
#: generate 重试 2 次后转人工——一次抽卡是钱，盲抽第三次还是同一份 prompt 就是烧钱；
#: review 重试 1 次后降到规则评分通道 `review.rules`（量具不可用时不能假装审过）。
WORKFLOW_FAILURE_POLICIES: dict[str, tuple[int, str | None, bool]] = {
    "script": (0, None, True),
    "shot": (0, None, True),
    "prompt": (1, None, True),
    "continuity": (0, "continuity.rules", True),
    "sound": (0, None, True),
    "generate": (2, None, True),
    "asset": (1, None, True),
    "review": (1, "review.rules", True),
    "canvas": (1, None, True),
}

#: 执行器注册表（`known_class_types`）：未登记的 class_type 置不可用态而非静默执行。
STUDIO_CLASS_TYPES: frozenset[str] = frozenset(
    set(WORKFLOW_CLASS_TYPES.values())
    | {
        "continuity.rules",
        "review.rules",
        "video.upscale.realesrgan",
        "video.upscale.comfy",
        "video.upscale.lanczos",
    }
)


def requires_action_evidence(class_type: str) -> bool:
    """class_type 是否动作语义（成功路径必须带外部副作用证据 token）。"""
    value = str(class_type or "")
    return any(
        value == prefix or value.startswith(f"{prefix}.")
        for prefix in ACTION_EVIDENCE_CLASS_TYPES
    )


def workflow_node_id(shot_id: str, kind: str) -> str:
    """与前端 `workflowNodeId()` 同规则：`(shotId, kind)` 派生的确定 id。"""
    return f"wf_{shot_id}_{kind}"


# --------------------------------------------------------------------------- #
# 数据结构
# --------------------------------------------------------------------------- #
@dataclass(frozen=True)
class FailurePolicy:
    """失败分支（PRD F1 规则 4）：一级重试 → 二级降级 → 三级人工接管。"""

    max_retries: int = 0
    fallback_class_type: str | None = None
    manual_takeover: bool = True

    @property
    def has_escape(self) -> bool:
        """降级与人工接管至少要有一条出路。"""
        return bool(self.fallback_class_type) or bool(self.manual_takeover)

    def to_payload(self) -> dict[str, Any]:
        return {
            "maxRetries": int(self.max_retries),
            "fallbackClassType": self.fallback_class_type,
            "manualTakeover": bool(self.manual_takeover),
        }

    @classmethod
    def from_payload(cls, payload: Mapping[str, Any] | None) -> FailurePolicy:
        data = payload or {}
        return cls(
            max_retries=int(data.get("maxRetries") or data.get("max_retries") or 0),
            fallback_class_type=(
                str(data["fallbackClassType"])
                if data.get("fallbackClassType")
                else str(data["fallback_class_type"])
                if data.get("fallback_class_type")
                else None
            ),
            manual_takeover=bool(
                data.get("manualTakeover", data.get("manual_takeover", True))
            ),
        )


@dataclass(frozen=True)
class NodeContract:
    """节点契约：输入 schema → 动作 → 输出 schema → 失败分支。"""

    id: str
    class_type: str
    inputs: dict[str, bool] = field(default_factory=dict)
    outputs: tuple[str, ...] = ()
    failure: FailurePolicy = FailurePolicy()
    kind: str = ""
    shot_id: str | None = None

    def to_payload(self) -> dict[str, Any]:
        return {
            "id": self.id,
            "classType": self.class_type,
            "inputs": dict(self.inputs),
            "outputs": list(self.outputs),
            "failure": self.failure.to_payload(),
            "kind": self.kind,
            "shotId": self.shot_id,
        }


@dataclass(frozen=True)
class Edge:
    """有向边：from 的产出接 to 的输入。"""

    src: str
    dst: str

    def to_payload(self) -> dict[str, str]:
        return {"from": self.src, "to": self.dst}


@dataclass(frozen=True)
class GraphIssue:
    """图校验失败原因（AC-02：拒绝执行并精确定位到节点/连线/字段，0 静默失败）。"""

    kind: str
    node: str = ""
    src: str = ""
    dst: str = ""
    field_name: str = ""
    detail: str = ""

    def to_payload(self) -> dict[str, Any]:
        out: dict[str, Any] = {"kind": self.kind}
        if self.node:
            out["node"] = self.node
        if self.src:
            out["from"] = self.src
        if self.dst:
            out["to"] = self.dst
        if self.field_name:
            out["field"] = self.field_name
        if self.detail:
            out["detail"] = self.detail
        return out


def contract_for(kind: str, node_id: str, shot_id: str | None = None) -> NodeContract:
    """按阶段派生契约（九节点图的标准形状）。"""
    max_retries, fallback, manual = WORKFLOW_FAILURE_POLICIES.get(
        kind, WORKFLOW_FAILURE_POLICIES["canvas"]
    )
    return NodeContract(
        id=node_id,
        class_type=WORKFLOW_CLASS_TYPES.get(kind, f"custom.{kind}"),
        inputs={name: True for name in WORKFLOW_REQUIRED_INPUTS.get(kind, ())},
        outputs=tuple(WORKFLOW_OUTPUTS.get(kind, ())),
        failure=FailurePolicy(max_retries, fallback, manual),
        kind=kind,
        shot_id=shot_id,
    )


def studio_graph(
    kinds: Sequence[str] = WORKFLOW_KINDS,
    *,
    shot_id: str | None = None,
    node_id_of: Any = None,
) -> tuple[list[NodeContract], list[Edge]]:
    """构造标准工作流图（`shot_id` 给出时按镜头实例化，id 与前端派生规则一致）。"""
    resolve = node_id_of or (lambda kind: workflow_node_id(shot_id or "shot", kind))
    nodes = [contract_for(kind, resolve(kind), shot_id) for kind in kinds]
    edges = [Edge(nodes[i].id, nodes[i + 1].id) for i in range(len(nodes) - 1)]
    return nodes, edges


# --------------------------------------------------------------------------- #
# 校验与拓扑序（对齐 validate_graph / execution_order）
# --------------------------------------------------------------------------- #
def execution_order(
    nodes: Sequence[NodeContract], edges: Sequence[Edge]
) -> tuple[list[str], list[GraphIssue]]:
    """Kahn 拓扑序；有环时报出环内一个节点。

    与 Rust 实现同算法（**同一份声明顺序 + 同一条边表 → 同一个序**）：
    零入度按节点声明顺序入队，邻居按该节点出边在边表里的先后入队。
    重复边按一条计（否则入度会被同一条边扣两次）。
    """
    index = {node.id: position for position, node in enumerate(nodes)}
    indegree = [0] * len(nodes)
    adjacency: list[list[int]] = [[] for _ in nodes]
    seen_edges: set[tuple[str, str]] = set()
    issues: list[GraphIssue] = []
    for edge in edges:
        if edge.src not in index:
            issues.append(GraphIssue("unknown-node", node=edge.src))
            continue
        if edge.dst not in index:
            issues.append(GraphIssue("unknown-node", node=edge.dst))
            continue
        pair = (edge.src, edge.dst)
        if pair in seen_edges:
            continue
        seen_edges.add(pair)
        adjacency[index[edge.src]].append(index[edge.dst])
        indegree[index[edge.dst]] += 1
    ready = [position for position, count in enumerate(indegree) if count == 0]
    order: list[int] = []
    cursor = 0
    while cursor < len(ready):
        position = ready[cursor]
        cursor += 1
        order.append(position)
        for nxt in adjacency[position]:
            indegree[nxt] -= 1
            if indegree[nxt] == 0:
                ready.append(nxt)
    if len(order) != len(nodes):
        placed = set(order)
        stuck = next((nodes[p].id for p in range(len(nodes)) if p not in placed), "")
        issues.append(GraphIssue("cycle", node=stuck))
        return [], issues
    return [nodes[p].id for p in order], issues


def validate_graph(
    nodes: Sequence[NodeContract],
    edges: Sequence[Edge],
    known_class_types: Iterable[str] = STUDIO_CLASS_TYPES,
) -> tuple[list[str], list[GraphIssue]]:
    """图校验（AC-02）：重复 id / 未知节点 / 执行器注册 / 失败分支 / schema 覆盖 / 禁环。

    与 Rust 版唯一的差别是这里**收集全部问题**而不是首错即停 —— 前端反馈要一次看全，
    门禁仍由 Rust 侧裁定。
    """
    issues: list[GraphIssue] = []
    known = set(known_class_types)
    by_id: dict[str, NodeContract] = {}
    for node in nodes:
        if node.id in by_id:
            issues.append(GraphIssue("duplicate-node-id", node=node.id))
            continue
        by_id[node.id] = node
    for edge in edges:
        if edge.src not in by_id:
            issues.append(GraphIssue("unknown-node", node=edge.src))
        if edge.dst not in by_id:
            issues.append(GraphIssue("unknown-node", node=edge.dst))
    for node in by_id.values():
        if node.class_type not in known:
            issues.append(
                GraphIssue(
                    "unregistered-executor",
                    node=node.id,
                    detail=f"class_type {node.class_type} 无执行器，节点置不可用态",
                )
            )
        if not node.failure.has_escape:
            issues.append(
                GraphIssue(
                    "missing-failure-branch",
                    node=node.id,
                    detail="重试后既无降级也无人工接管",
                )
            )
    for edge in edges:
        src = by_id.get(edge.src)
        dst = by_id.get(edge.dst)
        if src is None or dst is None:
            continue
        produced = set(src.outputs)
        for name, required in dst.inputs.items():
            if required and name not in produced:
                issues.append(
                    GraphIssue(
                        "uncovered-input",
                        src=edge.src,
                        dst=edge.dst,
                        field_name=name,
                    )
                )
    order, order_issues = execution_order(list(by_id.values()), edges)
    issues.extend(order_issues)
    if issues:
        return [], issues
    return order, []


def graph_fingerprint(
    nodes: Sequence[NodeContract], edges: Sequence[Edge]
) -> str:
    """图的稳定指纹（节点声明序 + 边表序）；断点续跑据此判断「图变了没有」。"""
    payload = json.dumps(
        {
            "nodes": [
                {
                    "id": node.id,
                    "classType": node.class_type,
                    "inputs": {k: bool(v) for k, v in sorted(node.inputs.items())},
                    "outputs": sorted(node.outputs),
                    "failure": node.failure.to_payload(),
                }
                for node in nodes
            ],
            "edges": [{"from": edge.src, "to": edge.dst} for edge in edges],
        },
        ensure_ascii=False,
        sort_keys=True,
        separators=(",", ":"),
    )
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


# --------------------------------------------------------------------------- #
# 调度（边 → 执行）
# --------------------------------------------------------------------------- #
def is_terminal(status: str | None) -> bool:
    return status in TERMINAL_STATUSES


def node_satisfies(status: str | None) -> bool:
    """下游只看成功与降级（降级照常往下走，但报告里状态是 degraded）。"""
    return status in {NODE_SUCCEEDED, NODE_DEGRADED}


def next_runnable(
    states: Mapping[str, Mapping[str, Any]], edges: Sequence[Edge], order: Sequence[str]
) -> list[str]:
    """就绪节点（自身 pending/failed 且每条入边的来源都满足）。

    这里数的是**尚未满足的前驱**，不是静态边数——断点续跑时已成功的前驱不能把节点
    永久挡在门外（AC-04 幂等的前提）。
    """
    out: list[str] = []
    for node_id in order:
        status = str((states.get(node_id) or {}).get("status") or NODE_PENDING)
        if status not in {NODE_PENDING, NODE_FAILED}:
            continue
        blocked = any(
            edge.dst == node_id and not node_satisfies(
                str((states.get(edge.src) or {}).get("status") or NODE_PENDING)
            )
            for edge in edges
        )
        if not blocked:
            out.append(node_id)
    return out


def failure_action(
    contract: NodeContract,
    attempts: int,
    requeues: int,
    max_requeues: int,
) -> dict[str, Any]:
    """失败后怎么办 —— `FailurePolicy.maxRetries` 在这里被真消费。

    一级重试（attempts < max_retries 且运行级重排队预算未耗尽）→ 二级降级 →
    三级人工接管。纯函数：只给建议，写状态由调用方 `apply_failure_action` 做。
    """
    if attempts < contract.failure.max_retries:
        if requeues >= max_requeues:
            return {
                "action": "blocked",
                "reason": (
                    f"节点 {contract.id} 运行级重排队预算耗尽"
                    f"（{requeues}/{max_requeues}），转人工"
                ),
            }
        return {"action": "retry", "attempt": attempts + 1}
    if contract.failure.fallback_class_type:
        return {
            "action": "degrade",
            "viaClassType": contract.failure.fallback_class_type,
        }
    return {"action": "manual-takeover"}


def apply_failure_action(
    states: dict[str, dict[str, Any]],
    contract: NodeContract,
    action: Mapping[str, Any],
) -> dict[str, Any]:
    """把失败建议落成节点状态（retry 不改终态，其余落终态）。"""
    state = states.setdefault(contract.id, {"status": NODE_PENDING, "attempts": 0})
    kind = str(action.get("action") or "")
    if kind == "retry":
        state["status"] = NODE_FAILED
        state["attempts"] = int(action.get("attempt") or state.get("attempts") or 0)
        return state
    if kind == "degrade":
        state["status"] = NODE_DEGRADED
        state["viaClassType"] = str(action.get("viaClassType") or "")
        return state
    if kind == "manual-takeover":
        state["status"] = NODE_MANUAL
    return state


def next_plan(
    states: Mapping[str, Mapping[str, Any]],
    contracts: Mapping[str, NodeContract],
    edges: Sequence[Edge],
    order: Sequence[str],
    *,
    max_requeues: int = 4,
    requeues: Mapping[str, int] | None = None,
) -> dict[str, Any]:
    """取下一步（单步调度循环入口）：要么给节点+动作，要么给停止原因。"""
    requeues = requeues or {}
    for node_id in next_runnable(states, edges, order):
        contract = contracts[node_id]
        state = states.get(node_id) or {}
        status = str(state.get("status") or NODE_PENDING)
        if status == NODE_FAILED:
            action = failure_action(
                contract,
                int(state.get("attempts") or 0),
                int(requeues.get(node_id) or 0),
                max_requeues,
            )
            if action["action"] == "blocked":
                return {
                    "decision": "stop",
                    "reason": "budget-exhausted",
                    "nodeId": node_id,
                    "detail": action["reason"],
                }
            return {
                "decision": "run",
                "nodeId": node_id,
                "action": action["action"],
                "attempt": action.get("attempt"),
                "viaClassType": action.get("viaClassType"),
            }
        return {"decision": "run", "nodeId": node_id, "action": "submit"}
    pending = [
        node_id
        for node_id, contract in contracts.items()
        if not is_terminal(str((states.get(node_id) or {}).get("status") or NODE_PENDING))
    ]
    if not pending:
        return {"decision": "stop", "reason": "all-terminal"}
    return {"decision": "stop", "reason": "no-progress", "pending": sorted(pending)}


def resume_actions(
    states: Mapping[str, Mapping[str, Any]],
    external_tasks: Mapping[str, str],
    order: Sequence[str],
) -> list[dict[str, Any]]:
    """断点续跑计划：带上游任务 id 的节点先复查，不重新抽卡（AC-04 幂等）。"""
    out: list[dict[str, Any]] = []
    for node_id in order:
        status = str((states.get(node_id) or {}).get("status") or NODE_PENDING)
        if status == NODE_SUCCEEDED:
            continue
        task_id = str(external_tasks.get(node_id) or "")
        out.append(
            {
                "nodeId": node_id,
                "status": status,
                "action": "poll-external" if task_id else "resubmit",
                "taskId": task_id or None,
            }
        )
    return out


def evidence_gaps(rows: Sequence[Mapping[str, Any]]) -> list[dict[str, Any]]:
    """运行报告门禁：动作类节点成功路径缺外部副作用证据 token 的行。"""
    return [
        dict(row)
        for row in rows
        if str(row.get("status")) == NODE_SUCCEEDED
        and requires_action_evidence(str(row.get("classType") or ""))
        and not row.get("evidenceToken")
    ]


def run_report(
    run_id: str,
    contracts: Mapping[str, NodeContract],
    states: Mapping[str, Mapping[str, Any]],
    elapsed_ms: Mapping[str, int] | None = None,
) -> dict[str, Any]:
    """运行报告（PRD F8）：编号|动作|状态|证据 token|产物 SHA|耗时 + 证据缺口。"""
    elapsed_ms = elapsed_ms or {}
    rows: list[dict[str, Any]] = []
    for node_id, contract in contracts.items():
        state = states.get(node_id) or {}
        status = str(state.get("status") or NODE_PENDING)
        rows.append(
            {
                "nodeId": node_id,
                "classType": contract.class_type,
                "kind": contract.kind,
                "shotId": contract.shot_id,
                "status": status,
                "attempts": int(state.get("attempts") or 0),
                "evidenceToken": (
                    state.get("evidenceToken") if status == NODE_SUCCEEDED else None
                ),
                "artifactSha256": (
                    state.get("artifactSha256") if status == NODE_SUCCEEDED else None
                ),
                "viaClassType": state.get("viaClassType"),
                "error": state.get("error") or "",
                "elapsedMs": int(elapsed_ms.get(node_id) or 0),
            }
        )
    gaps = evidence_gaps(rows)
    return {
        "runId": run_id,
        "rows": rows,
        "evidenceGaps": [row["nodeId"] for row in gaps],
        "acceptable": not gaps,
        "counts": {
            status: sum(1 for row in rows if row["status"] == status)
            for status in NODE_STATUSES
        },
    }


def route_upscale_channel(
    vulkan_gpu: bool, realesrgan_available: bool, comfy_available: bool
) -> str:
    """通道路由（PRD F5 规则 1）：无 GPU **必须**落插值档（AC-09）。"""
    if vulkan_gpu and realesrgan_available:
        return "realesrgan"
    if vulkan_gpu and comfy_available:
        return "comfy-upscale"
    return "lanczos"


def upscale_label(channel: str) -> str:
    """通道自身的诚实标签（不许把插值包装成超分）。"""
    return {
        "realesrgan": "真超分：Real-ESRGAN（本机 Vulkan GPU）",
        "comfy-upscale": "AI 放大：ComfyUI Upscale（本机 GPU）",
        "lanczos": INTERPOLATION_LABEL,
    }.get(channel, INTERPOLATION_LABEL)


DURATION_DRIFT_TOLERANCE_SEC = 0.05


def upscale_verdict(acc: Mapping[str, Any]) -> list[dict[str, str]]:
    """超分验收（AC-08/AC-09）：逐项核对，返回全部不符项；空列表即通过。"""

    def num(key: str, default: float = 0.0) -> float:
        try:
            return float(acc.get(key, default) or 0)
        except (TypeError, ValueError):
            return default

    issues: list[dict[str, str]] = []
    expected_w = int(num("src_width") * num("scale"))
    expected_h = int(num("src_height") * num("scale"))
    if int(num("actual_width")) != expected_w or int(num("actual_height")) != expected_h:
        issues.append(
            {
                "kind": "resolution",
                "detail": (
                    f"期望 {expected_w}x{expected_h}，"
                    f"实测 {int(num('actual_width'))}x{int(num('actual_height'))}"
                ),
            }
        )
    fps_match = abs(num("src_fps") - num("actual_fps")) <= 1e-12
    duration_match = (
        abs(num("src_duration_sec") - num("actual_duration_sec"))
        <= DURATION_DRIFT_TOLERANCE_SEC
    )
    if not fps_match or not duration_match:
        issues.append(
            {
                "kind": "frames",
                "detail": f"丢帧或变时长（容差 {DURATION_DRIFT_TOLERANCE_SEC} 秒）",
            }
        )
    if num("laplacian_dst") <= num("laplacian_src"):
        issues.append(
            {
                "kind": "sharpness",
                "detail": (
                    f"同帧 Laplacian 方差未上升（源 {num('laplacian_src'):g} → "
                    f"产物 {num('laplacian_dst'):g}）"
                ),
            }
        )
    if acc.get("src_has_audio") and not acc.get("audio_kept"):
        issues.append({"kind": "audio", "detail": "音轨丢失（帧序列路线需显式 map）"})
    if str(acc.get("channel") or "") == "lanczos" and not acc.get("interpolation_labeled"):
        issues.append({"kind": "label", "detail": f"缺「{INTERPOLATION_LABEL}」标注"})
    return issues


def size_inflation(acc: Mapping[str, Any]) -> float:
    """体积膨胀倍数（如实报告，不评价好坏）。"""
    try:
        src = float(acc.get("src_size_bytes") or 0)
        actual = float(acc.get("actual_size_bytes") or 0)
    except (TypeError, ValueError):
        return 1.0
    return actual / src if src > 0 else 1.0


__all__ = [
    "ACTION_EVIDENCE_CLASS_TYPES",
    "DURATION_DRIFT_TOLERANCE_SEC",
    "INTERPOLATION_LABEL",
    "NODE_DEGRADED",
    "NODE_FAILED",
    "NODE_MANUAL",
    "NODE_PENDING",
    "NODE_STATUSES",
    "NODE_SUCCEEDED",
    "STUDIO_CLASS_TYPES",
    "TERMINAL_STATUSES",
    "UPSCALE_CHANNELS",
    "WORKFLOW_CLASS_TYPES",
    "WORKFLOW_FAILURE_POLICIES",
    "WORKFLOW_KINDS",
    "WORKFLOW_OUTPUTS",
    "WORKFLOW_REQUIRED_INPUTS",
    "Edge",
    "FailurePolicy",
    "GraphIssue",
    "NodeContract",
    "apply_failure_action",
    "contract_for",
    "evidence_gaps",
    "execution_order",
    "failure_action",
    "graph_fingerprint",
    "is_terminal",
    "next_plan",
    "next_runnable",
    "node_satisfies",
    "requires_action_evidence",
    "resume_actions",
    "route_upscale_channel",
    "run_report",
    "size_inflation",
    "studio_graph",
    "upscale_label",
    "upscale_verdict",
    "validate_graph",
    "workflow_node_id",
]
