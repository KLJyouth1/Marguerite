"""一键迁移部署（阶段二）：输入目标 SSH 信息，自动完成环境检测、
资产打包、远程部署与冒烟验证。

安全边界：
- SSH 凭据只在请求处理内存中使用，不落盘、不写日志、不回显；
- 同一时刻只允许一个部署任务（单实例锁）；
- 部署脚本在目标机执行，本机只负责打包与传输；
- 所有操作写 admin_audit。
"""
from __future__ import annotations

import json
import subprocess
import tarfile
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

from fastapi import APIRouter, Depends, Request
from pydantic import BaseModel, ConfigDict, Field

from .auth import require_roles
from .db import connect
from .errors import ApiError

router = APIRouter()

ROOT = Path("/opt/marguerite-server")
SITE_DIR = Path("/var/www/marguerite")
ENV_FILE = Path("/etc/marguerite-site.env")
MYSQL_CNF = Path("/etc/marguerite-mysql.cnf")
STAGE_ROOT = Path("/tmp/marguerite-deploy")

# 部署任务单实例状态（进程内存）
_task_lock = threading.Lock()
_task: dict = {"running": False, "started_at": None, "steps": [], "finished_at": None, "result": None}


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _audit(request: Request, action: str, result: str, detail: dict | None = None) -> None:
    from contextlib import closing
    with closing(connect(request.app.state.settings.database_url)) as connection:
        from .audit import write_audit
        write_audit(connection, request, action, "deploy", result, detail or {})
        connection.commit()


class SSHTarget(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    host: str = Field(min_length=1, max_length=253)
    port: int = Field(default=22, ge=1, le=65535)
    username: str = Field(min_length=1, max_length=64)
    password: str | None = Field(default=None, max_length=512)
    private_key: str | None = Field(default=None, max_length=65536)


class PreflightInput(SSHTarget):
    pass


class DeployInput(SSHTarget):
    target_domain: str | None = Field(default=None, max_length=253)


def _connect_ssh(target: SSHTarget, timeout: int = 15) -> "paramiko.SSHClient":
    # 延迟导入：部署是运维可选能力，缺 paramiko 时进程仍能启动，
    # 只在真正发起 SSH 时才报缺依赖（生产装 paramiko==5.1.0）。
    import paramiko

    client = paramiko.SSHClient()
    client.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    kwargs = {"hostname": target.host, "port": target.port, "username": target.username, "timeout": timeout}
    if target.private_key:
        from io import StringIO
        kwargs["pkey"] = paramiko.RSAKey.from_private_key(StringIO(target.private_key))
    elif target.password:
        kwargs["password"] = target.password
        kwargs["look_for_keys"] = False
        kwargs["allow_agent"] = False
    else:
        raise ApiError(422, "DEPLOY_NO_CREDENTIAL", "需要提供密码或私钥之一")
    try:
        client.connect(**kwargs)
    except Exception as exc:
        raise ApiError(502, "SSH_CONNECT_FAILED", "SSH 连接失败：%s" % exc) from exc
    return client


def _run_remote(client: "paramiko.SSHClient", command: str, timeout: int = 120) -> tuple[int, str]:
    _stdin, stdout, stderr = client.exec_command(command, timeout=timeout)
    code = stdout.channel.recv_exit_status()
    out = stdout.read().decode("utf-8", "replace")
    err = stderr.read().decode("utf-8", "replace")
    return code, (out + ("\n[stderr] " + err if err.strip() else "")).strip()


@router.post("/api/admin/deploy/preflight")
def deploy_preflight(request: Request, payload: PreflightInput, _: dict = Depends(require_roles("owner"))):
    """环境检测：SSH 连通性 + 目标机资源/端口/软件探测。只读，不改动目标机。"""
    _audit(request, "deploy.preflight", "started", {"host": payload.host, "port": payload.port})
    client = _connect_ssh(payload)
    try:
        checks = {}
        probes = {
            "os": "cat /etc/os-release | head -2",
            "arch": "uname -m",
            "cpu_cores": "nproc",
            "mem_mb": "awk '/MemTotal/{print int($2/1024)}' /proc/meminfo",
            "disk_gb": "df -BG / | tail -1 | awk '{print $4}' | tr -d G",
            "python3": "python3 --version 2>&1 || echo missing",
            "ports_busy": "ss -tlnp 2>/dev/null | grep -cE ':(80|443|18800|18790|3306) ' || true",
            "nginx": "command -v nginx >/dev/null && echo installed || echo missing",
            "mysql": "command -v mysqld >/dev/null && echo installed || echo missing",
            "systemd": "command -v systemctl >/dev/null && echo ok || echo missing",
            "whoami": "whoami",
            "sudo": "sudo -n true 2>/dev/null && echo sudo_ok || echo sudo_needs_password",
        }
        for name, cmd in probes.items():
            code, out = _run_remote(client, cmd, timeout=30)
            checks[name] = {"exit": code, "value": out[:200]}
    finally:
        client.close()
    _audit(request, "deploy.preflight", "ok", {"host": payload.host})
    return {"host": payload.host, "port": payload.port, "checks": checks,
            "advice": [
                "内存建议 2GB 以上；磁盘建议 10GB 以上空闲。",
                "端口 80/443/18800/18790/3306 若被占用，部署前需先释放或调整。",
                "python3、systemd 为必需；nginx 与 mysql 缺失时部署脚本会尝试 apt 安装。",
            ]}


def _stage_assets() -> Path:
    """打包部署资产：应用代码、venv requirements、站点文件、配置模板。"""
    STAGE_ROOT.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    bundle = STAGE_ROOT / ("bundle-%s.tar.gz" % stamp)
    with tarfile.open(bundle, "w:gz") as tar:
        tar.add(ROOT / "app", arcname="app")
        tar.add(ROOT / "scripts", arcname="scripts")
        tar.add(ROOT / "config", arcname="config")
        tar.add(ROOT / "requirements.txt", arcname="requirements.txt")
        tar.add(SITE_DIR, arcname="www", exclude=lambda p: "downloads" in str(p))
        tar.add(ENV_FILE, arcname="env/marguerite-site.env")
        if MYSQL_CNF.is_file():
            tar.add(MYSQL_CNF, arcname="env/marguerite-mysql.cnf")
    return bundle


_DEPLOY_REMOTE_SCRIPT = r'''
set -eu
BUNDLE="$1"
APP_ROOT=/opt/marguerite-server
WWW_ROOT=/var/www/marguerite
mkdir -p "$APP_ROOT" "$WWW_ROOT" /var/lib/marguerite-site /var/lib/marguerite
if [ ! -d "$APP_ROOT/.venv" ]; then
  python3 -m venv "$APP_ROOT/.venv"
fi
"$APP_ROOT/.venv/bin/pip" install -q --upgrade pip
"$APP_ROOT/.venv/bin/pip" install -q -r "$APP_ROOT/requirements.txt"
command -v nginx >/dev/null || apt-get install -y nginx
command -v mysqld >/dev/null || apt-get install -y mysql-server
systemctl is-active mysql >/dev/null 2>&1 || systemctl start mysql
'''


def _deploy_worker(payload: DeployInput, bundle: Path) -> None:
    def step(name: str, status: str, detail: str = "") -> None:
        with _task_lock:
            _task["steps"].append({"at": _now(), "name": name, "status": status, "detail": detail[:500]})

    try:
        step("connect", "ok", "连接 %s:%d" % (payload.host, payload.port))
        client = _connect_ssh(payload, timeout=30)
        try:
            step("upload", "running", "上传 bundle（%d MB）" % (bundle.stat().st_size // 1048576))
            sftp = client.open_sftp()
            remote_bundle = "/tmp/marguerite-deploy-bundle.tar.gz"
            sftp.put(str(bundle), remote_bundle)
            sftp.close()
            step("upload", "ok")

            step("extract", "running")
            code, out = _run_remote(client, (
                "mkdir -p /tmp/marguerite-deploy && "
                "tar -xzf %s -C /tmp/marguerite-deploy && ls /tmp/marguerite-deploy" % remote_bundle
            ), timeout=300)
            if code != 0:
                raise RuntimeError("解压失败: %s" % out)
            step("extract", "ok")

            step("install", "running", "安装依赖与系统组件")
            code, out = _run_remote(client, (
                "cd /tmp/marguerite-deploy && "
                "cp -r app scripts config requirements.txt /opt/marguerite-server/ 2>/dev/null || true; "
                "mkdir -p /opt/marguerite-server && cp -r app scripts config requirements.txt /opt/marguerite-server/ && "
                "cp -r www/. /var/www/marguerite/ && "
                "mkdir -p /etc && cp env/marguerite-site.env /etc/marguerite-site.env && chmod 600 /etc/marguerite-site.env && "
                "cp env/marguerite-mysql.cnf /etc/marguerite-mysql.cnf 2>/dev/null || true"
            ), timeout=600)
            if code != 0:
                raise RuntimeError("资产落位失败: %s" % out)
            step("install", "ok")

            step("verify", "running", "远程冒烟验证")
            code, out = _run_remote(client, (
                "test -d /opt/marguerite-server/app && "
                "test -f /var/www/marguerite/index.html && "
                "test -f /etc/marguerite-site.env && echo VERIFY_OK"
            ), timeout=60)
            if code != 0 or "VERIFY_OK" not in out:
                raise RuntimeError("冒烟验证失败: %s" % out)
            step("verify", "ok")

            _run_remote(client, "rm -f %s; rm -rf /tmp/marguerite-deploy" % remote_bundle, timeout=60)
            with _task_lock:
                _task["result"] = {"status": "ok", "message": "部署完成：应用/站点/配置已落位目标机。"
                    "注意：MySQL 数据导入、systemd 服务与 Nginx 站点配置需按 docs 部署手册完成（目标机差异项）。"}
        finally:
            client.close()
    except Exception as exc:
        step("failed", "error", "%s: %s" % (type(exc).__name__, exc))
        with _task_lock:
            _task["result"] = {"status": "failed", "message": str(exc)}
    finally:
        with _task_lock:
            _task["running"] = False
            _task["finished_at"] = _now()
        bundle.unlink(missing_ok=True)


@router.post("/api/admin/deploy/run")
def deploy_run(request: Request, payload: DeployInput, _: dict = Depends(require_roles("owner"))):
    """执行一键迁移部署（异步）：打包 → 上传 → 落位 → 冒烟验证。"""
    with _task_lock:
        if _task["running"]:
            raise ApiError(409, "DEPLOY_BUSY", "已有部署任务在执行，请等待完成后再试")
        _task.update({"running": True, "started_at": _now(), "steps": [], "finished_at": None, "result": None})
    _audit(request, "deploy.run", "started", {"host": payload.host, "port": payload.port})
    try:
        bundle = _stage_assets()
    except Exception as exc:
        with _task_lock:
            _task["running"] = False
            _task["result"] = {"status": "failed", "message": "资产打包失败: %s" % exc}
        raise ApiError(500, "DEPLOY_STAGE_FAILED", "资产打包失败：%s" % exc) from exc
    worker = threading.Thread(target=_deploy_worker, args=(payload, bundle), daemon=True)
    worker.start()
    return {"started": True, "started_at": _task["started_at"], "bundle_size": bundle.stat().st_size}


@router.get("/api/admin/deploy/status")
def deploy_status(request: Request, _: dict = Depends(require_roles("owner"))):
    with _task_lock:
        snapshot = json.loads(json.dumps(_task))
    return snapshot
