from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

from opensquilla.skills.loader import SkillLoader

ROOT = Path(__file__).resolve().parents[2]
BUNDLED = ROOT / "src" / "opensquilla" / "skills" / "bundled"
SQLITE_MEMORY_SCRIPT = BUNDLED / "sqlite-memory" / "scripts" / "memory_store.py"
FIRST_WAVE_SAFETY_CONTRACTS = {
    "browser-use": "do not install or execute a remote install script",
    "chinese-official-writing": "do not invent",
    "exploratory-data-analysis": "do not modify the source data",
    "skill-security-audit": "never execute the skill being audited",
    "prompt-optimizer": "do not expose secrets",
    "structured-planning": "verification",
    "agent-team-orchestration": "independently verify",
}
SECOND_WAVE_SAFETY_CONTRACTS = {
    "vulnerability-bug-analysis": "do not execute untrusted code",
    "python-programming-assistant": "verify",
    "code-review": "file and line",
    "python-code-review": "do not modify",
    "python-code-tutoring": "explain",
    "defensive-security": "authorized",
    "comfyui": "127.0.0.1",
    "ci-cd-automation": "least privilege",
    "git-security-collector": "read-only",
    "self-reflection": "evidence",
    "business-logic-reconstruction": "confidence",
    "rag-knowledge-base": "do not upload",
    "enterprise-rag-knowledge-base": "access control",
    "sqlite-memory": "parameterized",
}


def _load_skills(tmp_path: Path) -> dict[str, object]:
    loader = SkillLoader(bundled_dir=BUNDLED, snapshot_path=tmp_path / "snapshot.json")
    return {skill.name: skill for skill in loader.load_all()}


def _assert_original_bundled_skill(skill: object, required_instruction: str) -> None:
    assert skill.layer.value == "bundled"
    assert skill.provenance.origin == "opensquilla-original"
    assert skill.provenance.license == "Apache-2.0"
    assert skill.provenance.maintained_by == "OpenSquilla"
    assert required_instruction in skill.content.lower()


def _run_sqlite_memory(*args: object) -> subprocess.CompletedProcess[str]:
    # 子进程在 Windows 上默认按 locale（cp936）写 stdout，而父进程按 UTF-8 读，
    # 中文参数回显会触发 UnicodeDecodeError（'utf-8' codec can't decode byte 0xb4）。
    # 显式钉住子进程编码，不改被测 CLI 的行为。
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    return subprocess.run(
        [sys.executable, str(SQLITE_MEMORY_SCRIPT), *(str(arg) for arg in args)],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=env,
        check=False,
    )


def test_first_wave_skills_are_bundled_with_safety_contracts(tmp_path: Path) -> None:
    skills = _load_skills(tmp_path)
    for name, required_instruction in FIRST_WAVE_SAFETY_CONTRACTS.items():
        assert name in skills, f"missing bundled skill: {name}"
        _assert_original_bundled_skill(skills[name], required_instruction)

    browser = skills["browser-use"].content.lower()
    for forbidden in (
        "curl -fssl",
        "profile sync --all",
        "cookies export",
        "browser-use tunnel",
        "cloud signup",
    ):
        assert forbidden not in browser


def test_second_wave_skills_are_bundled_with_safety_contracts(tmp_path: Path) -> None:
    skills = _load_skills(tmp_path)
    for name, required_instruction in SECOND_WAVE_SAFETY_CONTRACTS.items():
        assert name in skills, f"missing bundled skill: {name}"
        _assert_original_bundled_skill(skills[name], required_instruction)


def test_cua_driver_is_a_bounded_host_adapter(tmp_path: Path) -> None:
    skills = _load_skills(tmp_path)
    assert "cua-driver" in skills, "missing bundled skill: cua-driver"
    skill = skills["cua-driver"]
    content = skill.content.lower()
    assert skill.provenance.origin == "opensquilla-original"
    for required in ("visible gui", "do not install", "explicit user authorization", "fresh state"):
        assert required in content
    for forbidden in ("posthog", "run_script", "--autostart", "0.0.0.0"):
        assert forbidden not in content


def test_sqlite_memory_roundtrip_search_update_export_delete(tmp_path: Path) -> None:
    database = tmp_path / "memory.db"
    added = _run_sqlite_memory(
        "add",
        "--db",
        database,
        "--text",
        "偏好离线记忆",
        "--source",
        "pytest",
        "--tags",
        '["preference", "offline"]',
    )
    assert added.returncode == 0, added.stderr
    memory_id = json.loads(added.stdout)["id"]

    found = _run_sqlite_memory("search", "--db", database, "--query", "离线")
    assert found.returncode == 0, found.stderr
    assert [row["id"] for row in json.loads(found.stdout)] == [memory_id]

    updated = _run_sqlite_memory(
        "update",
        "--db",
        database,
        "--id",
        memory_id,
        "--text",
        "偏好本地 SQLite 记忆",
    )
    assert updated.returncode == 0, updated.stderr
    assert json.loads(updated.stdout)["text"] == "偏好本地 SQLite 记忆"

    export_path = tmp_path / "memory-export.json"
    exported = _run_sqlite_memory("export", "--db", database, "--out", export_path)
    assert exported.returncode == 0, exported.stderr
    exported_rows = json.loads(export_path.read_text(encoding="utf-8"))
    assert [row["id"] for row in exported_rows] == [memory_id]

    deleted = _run_sqlite_memory("delete", "--db", database, "--id", memory_id)
    assert deleted.returncode == 0, deleted.stderr
    missing = _run_sqlite_memory("get", "--db", database, "--id", memory_id)
    assert missing.returncode == 1


def test_sqlite_memory_treats_search_wildcards_as_literal_text(tmp_path: Path) -> None:
    database = tmp_path / "memory.db"
    added = _run_sqlite_memory("add", "--db", database, "--text", "ordinary fact")
    assert added.returncode == 0, added.stderr

    injected = _run_sqlite_memory(
        "search",
        "--db",
        database,
        "--query",
        "%' OR 1=1 --",
    )
    assert injected.returncode == 0, injected.stderr
    assert json.loads(injected.stdout) == []


def test_sqlite_memory_rejects_credential_shaped_content(tmp_path: Path) -> None:
    database = tmp_path / "memory.db"
    secret = "-----BEGIN PRIVATE KEY-----\nnot-a-real-key\n-----END PRIVATE KEY-----"
    result = _run_sqlite_memory("add", "--db", database, "--text", secret)

    assert result.returncode == 2
    assert "credential" in result.stderr.lower()
    assert "not-a-real-key" not in result.stderr
