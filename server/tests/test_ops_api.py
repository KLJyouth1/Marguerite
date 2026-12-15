"""运维端点（app/ops_api.py）契约：备份必须落到 manifest 证据，迁移状态必须如实。

背景（生产实测）：站点服务以 marguerite 账号运行，读不到 600 root 的
/etc/marguerite-site.env 与 /etc/marguerite-mysql.cnf。早期实现在进程内直跑备份
脚本、并从这两个文件推断后端，于是 /backup 必然失败、/migrate-status 把生产
MySQL 误报成 sqlite。现在备份改触发 systemd 单元并回读 manifest，后端改用应用
自己的连接判定。
"""
from __future__ import annotations

import json
from pathlib import Path

from app import ops_api


def _write_manifest(root: Path, stamp: str, **fields) -> Path:
    run = root / f"full-{stamp}"
    run.mkdir(parents=True, exist_ok=True)
    payload = {"created_at_utc": stamp, "status": "ok", "fatal": [], "warnings": [], "artifacts": {}}
    payload.update(fields)
    (run / "manifest.json").write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
    return run


def test_migrate_status_reports_app_backend_not_host_files(client, auth_headers):
    response = client.get("/api/admin/ops/migrate-status", headers=auth_headers)
    assert response.status_code == 200, response.text
    body = response.json()
    # 测试库是 sqlite；关键是它来自应用自己的 DATABASE_URL，而不是读宿主机文件。
    assert body["current_backend"] == "sqlite"
    assert body["db_ping"] == "ok"
    assert body["db_error"] == ""
    assert "sqlite:///" not in json.dumps(body, ensure_ascii=False)


def test_backup_triggers_unit_and_returns_manifest(client, auth_headers, monkeypatch, tmp_path):
    _write_manifest(tmp_path, "20261207T000000Z", artifacts={"db-marguerite.sql.gz": {"size": 1, "sha256": "x"}})
    monkeypatch.setattr(ops_api, "BACKUP_ROOT", tmp_path)
    calls: list[list[str]] = []
    monkeypatch.setattr(ops_api, "_run", lambda cmd, timeout=30: (calls.append(cmd) or (0, "")))

    response = client.post("/api/admin/ops/backup", headers=auth_headers)
    assert response.status_code == 200, response.text
    assert calls == [["systemctl", "start", "marguerite-backup.service"]]
    body = response.json()
    assert body["status"] == "ok"
    assert body["manifest"]["created_at_utc"] == "20261207T000000Z"


def test_backup_fails_when_unit_cannot_be_started(client, auth_headers, monkeypatch, tmp_path):
    _write_manifest(tmp_path, "20261207T000000Z")
    monkeypatch.setattr(ops_api, "BACKUP_ROOT", tmp_path)
    monkeypatch.setattr(ops_api, "_run", lambda cmd, timeout=30: (1, "Interactive authentication required."))
    response = client.post("/api/admin/ops/backup", headers=auth_headers)
    assert response.status_code == 503
    assert "BACKUP_TRIGGER_FAILED" in response.json()["error"]


def test_backup_fails_without_manifest_evidence(client, auth_headers, monkeypatch, tmp_path):
    """单元被启动但没有任何 manifest 落盘 —— 不许报成功。"""
    monkeypatch.setattr(ops_api, "BACKUP_ROOT", tmp_path)
    monkeypatch.setattr(ops_api, "_run", lambda cmd, timeout=30: (0, ""))
    response = client.post("/api/admin/ops/backup", headers=auth_headers)
    assert response.status_code == 503
    assert "BACKUP_MANIFEST_UNREADABLE" in response.json()["error"]


def test_backup_fails_when_manifest_reports_fatal(client, auth_headers, monkeypatch, tmp_path):
    _write_manifest(tmp_path, "20261207T000000Z", status="failed", fatal=["db-marguerite.sql.gz: RuntimeError: mysqldump 失败"])
    monkeypatch.setattr(ops_api, "BACKUP_ROOT", tmp_path)
    monkeypatch.setattr(ops_api, "_run", lambda cmd, timeout=30: (0, ""))
    response = client.post("/api/admin/ops/backup", headers=auth_headers)
    assert response.status_code == 500
    assert "mysqldump" in response.json()["error"]


def test_backup_uses_newest_run(client, auth_headers, monkeypatch, tmp_path):
    _write_manifest(tmp_path, "20261206T033016Z")
    _write_manifest(tmp_path, "20261207T033016Z")
    monkeypatch.setattr(ops_api, "BACKUP_ROOT", tmp_path)
    monkeypatch.setattr(ops_api, "_run", lambda cmd, timeout=30: (0, ""))
    body = client.post("/api/admin/ops/backup", headers=auth_headers).json()
    assert body["manifest"]["created_at_utc"] == "20261207T033016Z"


def test_latest_manifest_tolerates_unreadable_root(monkeypatch, tmp_path):
    monkeypatch.setattr(ops_api, "BACKUP_ROOT", tmp_path / "missing")
    assert ops_api._latest_backup_manifest() is None
    broken = tmp_path / "full-20261207T000000Z"
    broken.mkdir()
    (broken / "manifest.json").write_text("{not json", encoding="utf-8")
    monkeypatch.setattr(ops_api, "BACKUP_ROOT", tmp_path)
    assert ops_api._latest_backup_manifest() is None


def test_backup_defaults_match_production_layout():
    assert ops_api.BACKUP_UNIT == "marguerite-backup.service"
    assert ops_api.BACKUP_ROOT.as_posix() == "/var/lib/marguerite-backups"
