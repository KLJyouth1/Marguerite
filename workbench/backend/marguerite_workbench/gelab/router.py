"""GELab-Zero FastAPI 路由（Workbench 后端，/api/gelab/*）。

挂载方式（api.py 只需加两行，见 staging 附带的 ``api-patch.md``）：
    from marguerite_workbench.gelab.router import router as gelab_router
    app.include_router(gelab_router)

workbench 的 api.py 在 head 2050b2c 上是单 FastAPI ``app``、路由直接挂
``@app.get/post("/api/...")`` 的写法；本模块用 APIRouter 只是为了让新增
路由集中在一处、少改 api.py 原文，行为与直接挂 ``@app`` 等价。

端点（全部诚实状态，不触发推理、不触发 ADB）：
- GET  /api/gelab/status —— 三档状态探测。
- POST /api/gelab/tasks —— 任务提交骨架（未就绪 → not_connected）。
- GET  /api/gelab/tasks —— 内存队列占位列表（进程重启即丢）。
- GET  /api/gelab/mcp —— GUI-MCP 客户端配置状态。
- GET  /api/gelab/model —— 模型卡片（已核实事实）。
"""

from __future__ import annotations

from fastapi import APIRouter
from pydantic import BaseModel, Field

from . import config as config_mod
from . import mcp as mcp_mod
from . import service as service_mod
from . import tasks as tasks_mod

router = APIRouter(prefix="/api/gelab", tags=["gelab"])

_QUEUE = tasks_mod.TaskQueue()


class TaskSubmitBody(BaseModel):
    instruction: str = Field(..., description="任务描述（纯文本，≤2000 字符）")
    device_id: str | None = Field(
        default=None, description="目标 ADB 设备序列号；不填则用第一台已发现设备")


@router.get("/status")
def gelab_status() -> dict:
    """三档状态探测：not_configured / unreachable / ready。只读，无副作用。"""
    config = config_mod.load_config()
    status = service_mod.probe(config)
    return {
        "overall": status.overall.value,
        "ollama_reachable": status.ollama_reachable,
        "model_present": status.model_present,
        "devices": status.devices,
        "adb_status": status.adb_status,
        "detail": status.detail,
        "checked_at": status.checked_at,
        "config_version": status.config_version,
        "model": config_mod.MODEL_ID,
        "provider": config.provider,
        "endpoint": config.endpoint,
    }


@router.post("/tasks")
def gelab_submit_task(body: TaskSubmitBody) -> dict:
    """任务提交骨架：未就绪返回 not_connected；就绪返回 queued 占位（未执行）。"""
    config = config_mod.load_config()
    status = service_mod.probe(config)
    submission = _QUEUE.submit(
        instruction=body.instruction, config=config, status=status,
        device_id=body.device_id)
    return {
        "id": submission.id,
        "status": submission.status,
        "state": submission.state.value,
        "instruction": submission.instruction,
        "device_id": submission.device_id,
        "detail": submission.detail,
        "created_at": submission.created_at,
    }


@router.get("/tasks")
def gelab_list_tasks() -> dict:
    """内存队列占位列表（不持久化，进程重启即丢；queued ≠ 已执行）。"""
    return {"tasks": [
        {"id": t.id, "instruction": t.instruction, "device_id": t.device_id,
         "state": t.state.value, "created_at": t.created_at}
        for t in _QUEUE.list()
    ]}


@router.get("/mcp")
def gelab_mcp() -> dict:
    """GUI-MCP 客户端配置状态（不发任何 MCP 请求）。"""
    config = config_mod.load_config()
    result = mcp_mod.mcp_status(config)
    result["privacy_notice"] = mcp_mod.privacy_notice()
    return result


@router.get("/model")
def gelab_model() -> dict:
    """模型卡片（已核实事实；数字不许改）。"""
    return config_mod.describe_model()
