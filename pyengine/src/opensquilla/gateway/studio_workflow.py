"""工作流执行引擎（工单 #38 · T4 轨缺口 3）：把九节点图变成能跑的 DAG。

审计结论（工单 #36 §9）：**图只是可视化，不是执行体** —— 节点状态靠各操作副作用推进，
边不参与调度；`resume_plan` / 失败降级契约两端都是孤儿。本模块接上三件事：

1. **边 → 执行**：`graph_from_project()` 把 `project.workflow.nodes/edges` 编成契约图
   （显式边优先；某镜头一条边都没画时，回退到声明好的九阶段流水线顺序，并在计划里
   如实标 `edgeSource: "implicit-stage-order"`，不假装是用户连的）；
2. **停止条件**：`execute_run()` 逐步问 `studio_contract.next_plan()`，其中
   `FailurePolicy.maxRetries` 与运行级 `max_requeues` 真被消费 —— 重试耗尽走降级，
   没降级走人工接管，预算耗尽直接判停（不再无限抽卡）；
3. **断点续跑**：节点提交成功就把上游任务 id 落盘，恢复时先复查任务而不是重提
   （`resume_actions()`，对齐 Rust `WorkflowRun::resume_actions`）。

副作用一律由调用方注入的 `dispatch(node, ctx)` 执行 —— 本模块不起进程、不碰网络、
不读项目文件，因此单测能离线跑完整条 DAG。
"""

from __future__ import annotations

import asyncio
import time
from collections.abc import Awaitable, Callable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import Any

from opensquilla.gateway.studio_contract import (
    NODE_DEGRADED,
    NODE_FAILED,
    NODE_MANUAL,
    NODE_PENDING,
    NODE_SUCCEEDED,
    TERMINAL_STATUSES,
    Edge,
    GraphIssue,
    NodeContract,
    WORKFLOW_KINDS,
    apply_failure_action,
    contract_for,
    execution_order,
    failure_action,
    graph_fingerprint,
    next_plan,
    run_report,
    validate_graph,
    workflow_node_id,
)

__all__ = [
    "DispatchResult",
    "ShotGraph",
    "MAX_ROUNDS",
    "DEFAULT_MAX_REQUEUES",
    "RUN_HISTORY",
    "graph_from_project",
    "plan_project",
    "execute_run",
    "node_status_to_workflow_status",
    "resume_payload",
]

#: 一次运行的最大调度轮数（兜底：契约写错也不能把侧车变成死循环）。
MAX_ROUNDS = 256
#: 运行级重排队预算（同一节点在一次运行里最多被重新入队几次）。
DEFAULT_MAX_REQUEUES = 4
#: 项目里保留的历史运行条数（ newest first ）。
RUN_HISTORY = 20


@dataclass(frozen=True)
class DispatchResult:
    """一次节点执行的结果（dispatch 回调的返回值）。

    `ok=False` 时 `code`/`message` 会原样进 trace 与节点 error；
    `external_task_id` 是断点续跑的凭据（studio 的 `job.upstreamTaskId`）。
    """

    ok: bool
    evidence_token: str | None = None
    artifact_sha256: str | None = None
    external_task_id: str | None = None
    code: str = ""
    message: str = ""
    detail: dict[str, Any] = field(default_factory=dict)

    @classmethod
    def success(
        cls,
        *,
        evidence_token: str | None = None,
        artifact_sha256: str | None = None,
        external_task_id: str | None = None,
        **detail: Any,
    ) -> DispatchResult:
        return cls(
            ok=True,
            evidence_token=evidence_token,
            artifact_sha256=artifact_sha256,
            external_task_id=external_task_id,
            detail=detail,
        )

    @classmethod
    def failure(cls, code: str, message: str, **detail: Any) -> DispatchResult:
        return cls(ok=False, code=code, message=message, detail=detail)


@dataclass(frozen=True)
class ShotGraph:
    """一个镜头的契约图（节点按九阶段声明序，边来自项目画布）。"""

    shot_id: str
    nodes: tuple[NodeContract, ...]
    edges: tuple[Edge, ...]
    order: tuple[str, ...]
    issues: tuple[GraphIssue, ...]
    edge_source: str  # "explicit" | "implicit-stage-order" | "mixed"

    def contracts(self) -> dict[str, NodeContract]:
        return {node.id: node for node in self.nodes}

    def to_payload(self) -> dict[str, Any]:
        return {
            "shotId": self.shot_id,
            "nodes": [node.to_payload() for node in self.nodes],
            "edges": [edge.to_payload() for edge in self.edges],
            "order": list(self.order),
            "edgeSource": self.edge_source,
            "fingerprint": graph_fingerprint(list(self.nodes), list(self.edges)),
            "issues": [issue.to_payload() for issue in self.issues],
            "ok": not self.issues,
        }


def _kind_of(node: Mapping[str, Any]) -> str:
    kind = str(node.get("kind") or "")
    return kind if kind in WORKFLOW_KINDS else ""


def _node_id_of(node: Mapping[str, Any], shot_id: str) -> str:
    node_id = str(node.get("id") or "")
    if node_id:
        return node_id
    kind = _kind_of(node)
    return workflow_node_id(shot_id, kind) if kind else ""


def graph_from_project(project: Mapping[str, Any], shot_id: str) -> ShotGraph:
    """把项目里的图编成契约图。

    节点来源：`project.workflow.nodes` 里属于该镜头的条目（缺条目时按九阶段补齐，
    id 与前端 `workflowNodeId()` 同规则，保证同一镜头两次解析得到同一张图）。
    边来源：`project.workflow.edges`（引用节点 id）；一条都没有时回退九阶段顺序。
    """
    workflow = project.get("workflow") or {}
    raw_nodes = [
        node
        for node in (workflow.get("nodes") or [])
        if isinstance(node, Mapping) and node.get("shotId") == shot_id and _kind_of(node)
    ]
    by_kind: dict[str, dict[str, Any]] = {}
    for node in raw_nodes:
        kind = _kind_of(node)
        if kind and kind not in by_kind:
            by_kind[kind] = dict(node)
    kinds = list(WORKFLOW_KINDS)
    nodes: list[NodeContract] = []
    for kind in kinds:
        persisted = by_kind.get(kind)
        node_id = _node_id_of(persisted, shot_id) if persisted else workflow_node_id(shot_id, kind)
        contract = contract_for(kind, node_id or workflow_node_id(shot_id, kind), shot_id)
        # 画布上改了 class_type（自定义执行器）时以画布为准；否则用阶段默认。
        override = str((persisted or {}).get("classType") or "")
        if override:
            contract = NodeContract(
                id=contract.id,
                class_type=override,
                inputs=contract.inputs,
                outputs=contract.outputs,
                failure=contract.failure,
                kind=kind,
                shot_id=shot_id,
            )
        nodes.append(contract)

    id_by_node = {node.id: node for node in nodes}
    explicit: list[Edge] = []
    for edge in workflow.get("edges") or []:
        if not isinstance(edge, Mapping):
            continue
        src = _node_id_of({"id": edge.get("from")}, shot_id) if edge.get("id") else str(edge.get("from") or "")
        dst = str(edge.get("to") or "")
        if src in id_by_node and dst in id_by_node:
            explicit.append(Edge(src, dst))
    if explicit:
        edges = tuple(explicit)
        edge_source = "explicit"
    else:
        edges = tuple(
            Edge(nodes[i].id, nodes[i + 1].id) for i in range(len(nodes) - 1)
        )
        edge_source = "implicit-stage-order"
    order, issues = execution_order(nodes, edges)
    if issues:
        order = []
    return ShotGraph(
        shot_id=shot_id,
        nodes=tuple(nodes),
        edges=edges,
        order=tuple(order),
        issues=tuple(issues),
        edge_source=edge_source,
    )


def plan_project(
    project: Mapping[str, Any],
    shot_ids: Sequence[str] | None = None,
    *,
    known_class_types: Sequence[str] | None = None,
) -> dict[str, Any]:
    """只读计划：每个镜头的执行序 / 校验问题 / 断点恢复动作（不写任何东西）。"""
    shots = [str(s.get("id")) for s in (project.get("shots") or []) if s.get("id")]
    targets = [str(s) for s in shot_ids] if shot_ids else shots
    runs: list[dict[str, Any]] = []
    known = set(known_class_types) if known_class_types else None
    for shot_id in targets:
        graph = graph_from_project(project, shot_id)
        issues = list(graph.issues)
        if known is not None:
            _, extra = validate_graph(list(graph.nodes), list(graph.edges), known)
            issues.extend(extra)
        states = _states_from_project(project, graph)
        external = _external_tasks_from_project(project, graph)
        runs.append(
            {
                **graph.to_payload(),
                "resume": resume_payload(states, external, graph.order),
                "states": states,
            }
        )
    return {
        "ok": all(run["ok"] for run in runs),
        "shots": runs,
        "kinds": list(WORKFLOW_KINDS),
        "note": (
            "边参与调度：显式连线优先，未连线时按九阶段流水线顺序执行；"
            "重试与降级由契约决定，不靠人工盯"
        ),
    }


def resume_payload(
    states: Mapping[str, Mapping[str, Any]],
    external_tasks: Mapping[str, str],
    order: Sequence[str],
) -> list[dict[str, Any]]:
    """断点续跑动作（已成功节点不重跑，带上游任务 id 的先复查）。"""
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


def _asset_sha_of_job(project: Mapping[str, Any], job: Mapping[str, Any]) -> str | None:
    """任务产物哈希：`job.artifactId` → `asset.sha256`（读不到返回 None，不编）。"""
    asset_id = str(job.get("artifactId") or "")
    if not asset_id:
        return None
    for asset in project.get("assets") or []:
        if isinstance(asset, Mapping) and asset.get("id") == asset_id:
            return str(asset.get("sha256") or "") or None
    return None


def _states_from_project(
    project: Mapping[str, Any], graph: ShotGraph
) -> dict[str, dict[str, Any]]:
    """从项目派生节点运行态：done→成功，failed→失败（含 attempts），其余待执行。"""
    workflow = project.get("workflow") or {}
    by_id = {
        _node_id_of(node, str(node.get("shotId") or "")): node
        for node in (workflow.get("nodes") or [])
        if isinstance(node, Mapping)
    }
    jobs = [job for job in (project.get("jobs") or []) if isinstance(job, Mapping)]
    states: dict[str, dict[str, Any]] = {}
    for node in graph.nodes:
        persisted = by_id.get(node.id) or {}
        status = str(persisted.get("status") or NODE_PENDING)
        mapped = {
            "done": NODE_SUCCEEDED,
            "ready": NODE_PENDING,
            "idle": NODE_PENDING,
            "running": NODE_PENDING,
            "failed": NODE_FAILED,
        }.get(status, NODE_PENDING)
        state: dict[str, Any] = {"status": mapped, "attempts": 0}
        if node.kind == "generate":
            job = next(
                (
                    item
                    for item in jobs
                    if item.get("shotId") == graph.shot_id
                    and str(item.get("status")) in {"succeeded", "completed", "success"}
                ),
                None,
            )
            failed = next(
                (
                    item
                    for item in jobs
                    if item.get("shotId") == graph.shot_id
                    and str(item.get("status")) in {"failed", "interrupted", "cancelled"}
                ),
                None,
            )
            state["attempts"] = int(
                (job or failed or {}).get("attempts") or 0
            )
            if job is not None:
                state["status"] = NODE_SUCCEEDED
                state["evidenceToken"] = (
                    str(job.get("upstreamTaskId") or job.get("id") or "") or None
                )
                state["artifactSha256"] = _asset_sha_of_job(project, job)
            elif failed is not None:
                state["status"] = NODE_FAILED
        elif mapped == NODE_SUCCEEDED:
            state["evidenceToken"] = None
        states[node.id] = state
    return states


def _external_tasks_from_project(
    project: Mapping[str, Any], graph: ShotGraph
) -> dict[str, str]:
    """节点 → 上游任务 id（generate 节点取该镜头最近一条带 `upstreamTaskId` 的任务）。"""
    targets = [node for node in graph.nodes if node.kind == "generate"]
    if not targets:
        return {}
    jobs = [
        job
        for job in (project.get("jobs") or [])
        if isinstance(job, Mapping) and job.get("shotId") == graph.shot_id
    ]
    out: dict[str, str] = {}
    for node in targets:
        for job in reversed(jobs):
            task_id = str(job.get("upstreamTaskId") or "")
            if task_id:
                out[node.id] = task_id
                break
    return out


def node_status_to_workflow_status(status: str) -> str:
    """契约状态 → 画布节点状态（前端 `WorkflowStatus` 只有五种取值）。"""
    return {
        NODE_PENDING: "ready",
        NODE_SUCCEEDED: "done",
        NODE_FAILED: "failed",
        NODE_DEGRADED: "done",
        NODE_MANUAL: "failed",
    }.get(str(status), "idle")


def _now_iso_factory() -> Callable[[], str]:
    from datetime import datetime, timezone

    return lambda: datetime.now(timezone.utc).isoformat(timespec="seconds")


async def execute_run(
    *,
    run_id: str,
    graphs: Sequence[ShotGraph],
    dispatch: Callable[[NodeContract, dict[str, Any]], Awaitable[DispatchResult]],
    states: Mapping[str, Mapping[str, Mapping[str, Any]]] | None = None,
    requeues: Mapping[str, Mapping[str, int]] | None = None,
    max_requeues: int = DEFAULT_MAX_REQUEUES,
    max_rounds: int = MAX_ROUNDS,
    now_iso: Callable[[], str] | None = None,
    sleep: Callable[[float], Awaitable[None]] | None = None,
    on_progress: Callable[[dict[str, Any]], Awaitable[None]] | None = None,
) -> dict[str, Any]:
    """按边调度执行多个镜头的契约图（每轮一个节点，跨镜头轮转）。

    返回一次运行的完整台账：状态、trace（每步做了什么动作）、运行报告与证据缺口。
    `rounds` 是**真做了动作的轮数**（收尾那轮只是发现无可做之事，另记 `schedulingRounds`），
    界面拿它当「这次跑了多少步」的口径，别把发现轮算成成本。
    停止条件三选一：全部终态（all-terminal）/ 前驱断了（no-progress）/ 预算耗尽
    （budget-exhausted）—— 没有「跑到天荒地老」这条路。
    """
    stamp = now_iso or _now_iso_factory()
    idle = sleep or (lambda _s: asyncio.sleep(0))
    graphs = list(graphs)
    live: dict[str, dict[str, dict[str, Any]]] = {}
    counters: dict[str, dict[str, int]] = {}
    elapsed: dict[str, dict[str, int]] = {}
    traces: dict[str, list[dict[str, Any]]] = {}
    for graph in graphs:
        shot_states: dict[str, dict[str, Any]] = {}
        given = (states or {}).get(graph.shot_id) or {}
        for node in graph.nodes:
            seed = dict(given.get(node.id) or {"status": NODE_PENDING, "attempts": 0})
            seed.setdefault("status", NODE_PENDING)
            seed.setdefault("attempts", 0)
            shot_states[node.id] = seed
        live[graph.shot_id] = shot_states
        counters[graph.shot_id] = dict((requeues or {}).get(graph.shot_id) or {})
        elapsed[graph.shot_id] = {}
        traces[graph.shot_id] = []

    by_shot = {graph.shot_id: graph for graph in graphs}
    rounds = 0
    #: 真正做了动作的轮数（收尾那轮只是「发现无可做之事」，不该算进成本口径）。
    performed = 0
    stop: dict[str, Any] = {"decision": "stop", "reason": "all-terminal"}
    while rounds < max_rounds:
        rounds += 1
        progressed = False
        for graph in graphs:
            shot_states = live[graph.shot_id]
            plan = next_plan(
                shot_states,
                graph.contracts(),
                list(graph.edges),
                list(graph.order),
                max_requeues=max_requeues,
                requeues=counters[graph.shot_id],
            )
            if plan["decision"] == "stop":
                continue
            node = graph.contracts()[plan["nodeId"]]
            state = shot_states[node.id]
            action = str(plan["action"])
            if action == "manual-takeover":
                # 三级出路：没有降级通道可用，节点进人工接管队列（不假装跑过、也不重跑）。
                apply_failure_action(shot_states, node, {"action": action})
                state["updatedAt"] = stamp()
                traces[graph.shot_id].append(
                    {
                        "round": rounds,
                        "nodeId": node.id,
                        "kind": node.kind,
                        "action": action,
                        "at": state["updatedAt"],
                        "detail": "重试耗尽且无降级通道：等人工",
                    }
                )
                progressed = True
                continue
            attempt = int(state.get("attempts") or 0) + 1
            if action == "retry":
                attempt = int(plan.get("attempt") or attempt)
                counters[graph.shot_id][node.id] = (
                    counters[graph.shot_id].get(node.id, 0) + 1
                )
            elif action == "degrade":
                # 二级出路不是「标个状态就完事」：降级通道要真跑一遍，
                # 跑成功记 degraded（不是 succeeded），跑失败照样留在报告里。
                attempt = int(state.get("attempts") or 0)
            state["status"] = "running"
            state["attempts"] = attempt
            state["updatedAt"] = stamp()
            started = time.monotonic()
            ctx: dict[str, Any] = {
                "runId": run_id,
                "shotId": graph.shot_id,
                "attempt": attempt,
                "action": action,
                "classType": plan.get("viaClassType") or node.class_type,
                "viaClassType": plan.get("viaClassType"),
                "edgeSource": graph.edge_source,
                "resumedFrom": state.get("resumeFrom"),
            }
            try:
                result = await dispatch(node, ctx)
            except asyncio.CancelledError:
                state["status"] = NODE_FAILED
                state["error"] = "CANCELLED：运行被取消"
                state["updatedAt"] = stamp()
                raise
            except Exception as exc:  # noqa: BLE001 - 派发异常必须变成节点失败，不是整个运行崩
                result = DispatchResult.failure(
                    "DISPATCH_EXCEPTION", f"{type(exc).__name__}: {exc}"
                )
            ms = int((time.monotonic() - started) * 1000)
            elapsed[graph.shot_id][node.id] = elapsed[graph.shot_id].get(node.id, 0) + ms
            entry = {
                "round": rounds,
                "nodeId": node.id,
                "kind": node.kind,
                "classType": node.class_type,
                "action": action,
                "attempt": attempt,
                "ok": bool(result.ok),
                "at": stamp(),
            }
            if result.ok:
                if action == "degrade":
                    state["status"] = NODE_DEGRADED
                    state["viaClassType"] = str(plan.get("viaClassType") or "")
                else:
                    state["status"] = NODE_SUCCEEDED
                state["evidenceToken"] = result.evidence_token
                state["artifactSha256"] = result.artifact_sha256
                state["error"] = ""
                if result.external_task_id:
                    state["externalTaskId"] = result.external_task_id
                state["detail"] = result.detail
            else:
                state["status"] = NODE_FAILED
                state["error"] = f"{result.code}: {result.message}".strip(": ")
                if result.external_task_id:
                    state["externalTaskId"] = result.external_task_id
                state["attempts"] = attempt
                entry["errorCode"] = result.code
                # 这里只**预告**下一步（重试 / 降级 / 人工接管），不提前落终态：
                # 真正执行由下一轮的 next_plan 给出，maxRetries 因此是被消费的而非摆设。
                # 整份建议原样进 trace（含 attempt / viaClassType / reason），只留一个
                # action 字符串的话，台账里就看不出「下次是重试还是转人工」的依据。
                entry["plannedNext"] = failure_action(
                    node, attempt, counters[graph.shot_id].get(node.id, 0), max_requeues
                )
                if action == "degrade":
                    # 降级通道自己也失败了：不再回退，直接转人工接管。
                    apply_failure_action(shot_states, node, {"action": "manual-takeover"})
                    state["error"] = f"降级通道失败：{state['error']}"
            state["updatedAt"] = stamp()
            traces[graph.shot_id].append(entry)
            progressed = True
            if on_progress is not None:
                await on_progress(
                    {
                        "runId": run_id,
                        "shotId": graph.shot_id,
                        "nodeId": node.id,
                        "state": dict(state),
                        "trace": entry,
                    }
                )
            await idle(0)
        if progressed:
            performed = rounds
        else:
            pending = [
                graph.shot_id
                for graph in graphs
                if any(
                    str((live[graph.shot_id][node.id]).get("status")) not in TERMINAL_STATUSES
                    for node in graph.nodes
                )
            ]
            if pending:
                stop = {
                    "decision": "stop",
                    "reason": "no-progress",
                    "detail": "前驱节点全部处于失败/人工接管，下游无法继续",
                    "shots": pending,
                }
            else:
                stop = {"decision": "stop", "reason": "all-terminal"}
            break
    else:
        stop = {
            "decision": "stop",
            "reason": "budget-exhausted",
            "detail": f"调度轮数达到上限 {max_rounds}",
        }

    reports: dict[str, Any] = {}
    evidence_gaps: list[str] = []
    for graph in graphs:
        report = run_report(
            run_id, graph.contracts(), live[graph.shot_id], elapsed[graph.shot_id]
        )
        evidence_gaps.extend(f"{graph.shot_id}:{node}" for node in report["evidenceGaps"])
        reports[graph.shot_id] = report
    return {
        "runId": run_id,
        "status": "succeeded"
        if stop["reason"] == "all-terminal" and not evidence_gaps
        else "stopped",
        "stop": stop,
        "rounds": performed,
        "schedulingRounds": rounds,
        "shots": {
            graph.shot_id: {
                "states": live[graph.shot_id],
                "requeues": counters[graph.shot_id],
                "trace": traces[graph.shot_id],
                "report": reports[graph.shot_id],
                "graph": graph.to_payload(),
            }
            for graph in graphs
        },
        "evidenceGaps": evidence_gaps,
        "finishedAt": stamp(),
    }
