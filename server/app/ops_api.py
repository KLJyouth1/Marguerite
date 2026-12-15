"""超级智能体运维工具集（阶段三）：服务管理、日志诊断、备份触发、迁移状态。
安全边界：
- 只读诊断 + 白名单受控操作，不开放任意命令执行；
- 服务启停仅限白名单（marguerite-site / marguerite-gateway / nginx），需 confirm 参数；
- 日志读取仅限白名单服务，journalctl --no-pager，行数上限 500；
- 不读取、不回显任何密钥或环境变量值；
- 所有操作写 admin_audit。
"""
from __future__ import annotations
import json
import os
import subprocess
from contextlib import closing
from datetime import datetime, timezone
from pathlib import Path
from fastapi import APIRouter, Depends, HTTPException, Query, Request
from pydantic import BaseModel, Field
from .auth import require_roles
from .db import connect

router = APIRouter()

# 白名单：可管理的 systemd 服务
MANAGED_SERVICES = ("marguerite-site", "marguerite-gateway", "nginx")
# 白名单：可读日志的服务（unit 名）
LOG_UNITS = ("marguerite-site", "marguerite-gateway", "nginx")

# 全量备份由 systemd 单元执行（单元定义见 deploy/systemd/）：备份要读 600 root 的
# /etc/marguerite-mysql.cnf，必须以 root 跑，而本服务以 marguerite 账号运行，所以
# 这里只触发单元并回读 manifest，不在进程内直跑脚本。
BACKUP_UNIT = "marguerite-backup.service"
BACKUP_ROOT = Path(os.environ.get("MARGUERITE_BACKUP_ROOT", "/var/lib/marguerite-backups"))
VERIFY_LOG_FILE = Path(os.environ.get("MARGUERITE_VERIFY_LOG_FILE", "/var/log/marguerite/verify.log"))


def _latest_backup_manifest() -> dict | None:
    """回读最近一次 full-* 的 manifest.json —— 备份真正落盘的证据。"""
    try:
        runs = sorted(p for p in BACKUP_ROOT.iterdir() if p.is_dir() and p.name.startswith("full-"))
    except OSError:
        return None
    for run in reversed(runs):
        try:
            return json.loads((run / "manifest.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
    return None


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _audit(request: Request, action: str, result: str, detail: dict | None = None) -> None:
    with closing(connect(request.app.state.settings.database_url)) as connection:
        from .audit import write_audit
        write_audit(connection, request, action, "ops", result, detail or {})
        connection.commit()


def _run(cmd: list[str], timeout: int = 30) -> tuple[int, str]:
    """执行白名单命令（列表形式，无 shell），返回 (exit_code, stdout+stderr)。"""
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        out = (proc.stdout or "") + (proc.stderr or "")
        return proc.returncode, out[:20000]
    except subprocess.TimeoutExpired:
        return 124, "command timeout"
    except OSError as exc:
        return 1, str(exc)


def _service_status(name: str) -> dict:
    code, out = _run(["systemctl", "is-active", name])
    active = out.strip()
    sub_code, sub_out = _run(["systemctl", "show", name, "--property=ActiveEnterTimestamp,MainPID,MemoryCurrent,NRestarts", "--no-pager"])
    props = {}
    for line in sub_out.splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            props[k] = v
    return {
        "service": name,
        "active": active,
        "since": props.get("ActiveEnterTimestamp", ""),
        "main_pid": props.get("MainPID", ""),
        "memory_bytes": props.get("MemoryCurrent", ""),
        "restarts": props.get("NRestarts", ""),
    }


@router.get("/api/admin/ops/overview")
def ops_overview(request: Request, _: dict = Depends(require_roles("owner"))):
    """运维总览：服务状态、端口监听、磁盘/内存/负载。"""
    services = [_service_status(name) for name in MANAGED_SERVICES]
    _code, ports_out = _run(["ss", "-tlnp"])
    ports = [line for line in ports_out.splitlines() if any(p in line for p in (":80 ", ":443 ", ":18800 ", ":18790 ", ":3306 "))]
    _code, df_out = _run(["df", "-BG", "/", "/var", "/opt"])
    _code, mem_out = _run(["free", "-m"])
    _code, load_out = _run(["cat", "/proc/loadavg"])
    return {
        "at": _now(),
        "services": services,
        "ports": ports[:20],
        "disk": df_out.strip().splitlines(),
        "memory": mem_out.strip().splitlines(),
        "loadavg": load_out.strip(),
    }


@router.get("/api/admin/ops/logs")
def ops_logs(
    request: Request,
    service: str = Query(min_length=1, max_length=64),
    lines: int = Query(default=100, ge=10, le=500),
    _: dict = Depends(require_roles("owner")),
):
    """读取白名单服务日志尾部（journalctl --no-pager）。"""
    if service not in LOG_UNITS:
        raise HTTPException(status_code=404, detail="SERVICE_NOT_ALLOWED")
    code, out = _run(["journalctl", "-u", service, "-n", str(lines), "--no-pager", "-q"], timeout=60)
    return {"service": service, "lines": lines, "exit": code, "log": out}


class ServiceActionInput(BaseModel):
    service: str = Field(min_length=1, max_length=64)
    action: str = Field(pattern="^(restart|start|stop)$")
    confirm: bool = Field(default=False)


@router.post("/api/admin/ops/service")
def ops_service(request: Request, payload: ServiceActionInput, _: dict = Depends(require_roles("owner"))):
    """受控服务管理：白名单服务启停/重启，需 confirm=true。"""
    if payload.service not in MANAGED_SERVICES:
        raise HTTPException(status_code=404, detail="SERVICE_NOT_ALLOWED")
    if not payload.confirm:
        raise HTTPException(status_code=400, detail="CONFIRM_REQUIRED")
    _audit(request, "ops.service", "started", {"service": payload.service, "action": payload.action})
    code, out = _run(["systemctl", payload.action, payload.service], timeout=120)
    result = "ok" if code == 0 else "failed"
    _audit(request, "ops.service", result, {"service": payload.service, "action": payload.action, "exit": code})
    if code != 0:
        raise HTTPException(status_code=500, detail="SERVICE_ACTION_FAILED: " + out[:500])
    return {"service": payload.service, "action": payload.action, "status": "ok", "at": _now()}


@router.post("/api/admin/ops/backup")
def ops_backup(request: Request, _: dict = Depends(require_roles("owner"))):
    """触发一次全量备份（systemd 单元 marguerite-backup.service，含下载资产）。

    触发成功后必须回读到 manifest：只有单元被启动、而产物没落盘，一样算失败。
    """
    _audit(request, "ops.backup", "started", {"unit": BACKUP_UNIT})
    code, out = _run(["systemctl", "start", BACKUP_UNIT], timeout=900)
    if code != 0:
        _audit(request, "ops.backup", "failed", {"unit": BACKUP_UNIT, "exit": code})
        raise HTTPException(status_code=503, detail="BACKUP_TRIGGER_FAILED: " + out[:500])
    manifest = _latest_backup_manifest()
    if manifest is None:
        _audit(request, "ops.backup", "failed", {"unit": BACKUP_UNIT, "reason": "manifest_unreadable"})
        raise HTTPException(status_code=503, detail="BACKUP_MANIFEST_UNREADABLE: " + str(BACKUP_ROOT))
    if manifest.get("fatal"):
        _audit(request, "ops.backup", "failed", {"unit": BACKUP_UNIT, "fatal": manifest["fatal"]})
        raise HTTPException(status_code=500, detail="BACKUP_FAILED: " + json.dumps(manifest["fatal"], ensure_ascii=False)[:500])
    _audit(request, "ops.backup", "ok", {"unit": BACKUP_UNIT, "backup_dir": manifest.get("created_at_utc")})
    return {"status": manifest.get("status", "ok"), "unit": BACKUP_UNIT, "manifest": manifest, "at": _now()}


@router.get("/api/admin/ops/migrate-status")
def ops_migrate_status(request: Request, _: dict = Depends(require_roles("owner"))):
    """当前数据库后端与连通性（只回显方言名，不回显连接串与凭据）。

    用应用自己的连接判定：服务以 marguerite 账号运行，读不到 600 root 的
    /etc/marguerite-site.env 与 mysql cnf，早期版本因此把生产 MySQL 误报成
    sqlite、并把 mysqladmin ping 误报成 failed。
    """
    database_url = request.app.state.settings.database_url
    backend = database_url.split("://", 1)[0].split("+", 1)[0] if "://" in database_url else "unknown"
    ping, error = "ok", ""
    try:
        with closing(connect(database_url)) as connection:
            connection.execute("SELECT 1").fetchone()
    except Exception as exc:  # noqa: BLE001 - 诊断端点必须如实回报失败原因
        ping, error = "failed", "%s: %s" % (type(exc).__name__, exc)
    try:
        verify_tail = VERIFY_LOG_FILE.read_text(encoding="utf-8", errors="replace")[-1500:]
    except OSError:
        verify_tail = "(校验日志不可读：%s)" % VERIFY_LOG_FILE
    return {
        "at": _now(),
        "current_backend": backend,
        "db_ping": ping,
        "db_error": error,
        "verify_log_tail": verify_tail,
    }
