"""Targeted regressions for defects found in the manual CLI source audit."""

from __future__ import annotations

import asyncio
import json
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest
import typer
from rich.console import Console

from opensquilla.cli import (
    agent_cmd,
    gateway_client,
    gateway_lifecycle,
    init_cmd,
    sessions_cmd,
    skills_cmd,
    skills_meta_cmd,
)
from opensquilla.cli.chat.session_state import ChatSessionState
from opensquilla.cli.tui.adapters import slash_standalone


@pytest.mark.parametrize("json_output", [False, True])
def test_agent_errors_exit_nonzero_in_both_output_modes(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    json_output: bool,
) -> None:
    async def failed_run(**_kwargs):
        return agent_cmd.AgentRunResult(
            status="error",
            agent_id="main",
            session_key="agent:main:main",
            text="",
            usage={},
            errors=[{"message": "provider failed", "code": "provider_error"}],
        )

    monkeypatch.setattr(agent_cmd, "run_agent_once", failed_run)

    with pytest.raises(typer.Exit) as caught:
        agent_cmd.run_agent_command(message="hello", json_output=json_output)

    assert caught.value.exit_code == 1
    if json_output:
        payload = json.loads(capsys.readouterr().out)
        assert payload["status"] == "error"
        assert payload["errors"][0]["message"] == "provider failed"


def test_sessions_connection_failure_is_not_a_successful_noop(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    closed = []

    class UnavailableClient:
        async def connect(self, *_args, **_kwargs):
            raise SystemExit("gateway unavailable")

        async def close(self):
            closed.append(True)

    monkeypatch.setattr(gateway_client, "GatewayClient", UnavailableClient)

    with pytest.raises(typer.Exit) as caught:
        asyncio.run(sessions_cmd._with_client(lambda _client: pytest.fail("action must not run")))

    assert caught.value.exit_code == 1
    assert closed == [True]


def test_sessions_rpc_failure_is_not_a_successful_noop(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    closed = []

    class RpcClient:
        async def connect(self, *_args, **_kwargs):
            return None

        async def close(self):
            closed.append(True)

    async def fail_action(_client):
        raise gateway_client.GatewayRPCError(
            "sessions.delete",
            code="NOT_FOUND",
            message="session missing",
        )

    monkeypatch.setattr(gateway_client, "GatewayClient", RpcClient)

    with pytest.raises(typer.Exit) as caught:
        asyncio.run(sessions_cmd._with_client(fail_action))

    assert caught.value.exit_code == 1
    assert closed == [True]


def test_sessions_list_reads_rust_gateway_field_aliases(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    rows: list[dict[str, Any]] = [
        {
            "key": "rust-session",
            "effectiveAgentId": "main",
            "surface": "cli",
            "status": "running",
            "model": "test-model",
            "messageCount": 7,
        },
        {
            "key": "other-session",
            "effectiveAgentId": "other",
            "surface": "web",
            "status": "idle",
            "messageCount": 3,
        },
    ]
    assert sessions_cmd._filter_sessions(
        rows, agent="main", status="running", channel="cli", since=None
    ) == [rows[0]]

    monkeypatch.setattr(
        sessions_cmd,
        "run_gateway_sync",
        lambda _action, _json_output: {"sessions": rows},
    )
    output_console = Console(record=True, width=160)
    monkeypatch.setattr(sessions_cmd, "console", output_console)
    sessions_cmd.sessions_list(agent="main", channel="cli")

    output = output_console.export_text()
    assert "other-session" not in output
    row = next(line for line in output.splitlines() if "rust-session" in line)
    assert "main" in row
    assert row.rstrip().endswith("7"), row


def test_sessions_export_empty_result_exits_nonzero(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    async def empty_result(_action):
        return None

    monkeypatch.setattr(sessions_cmd, "_with_client", empty_result)

    with pytest.raises(typer.Exit) as caught:
        sessions_cmd.sessions_export("missing-session", format="md")

    assert caught.value.exit_code == 1


def test_gateway_start_reports_child_exit_instead_of_running(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    monkeypatch.setenv("OPENSQUILLA_STATE_DIR", str(tmp_path / "home"))
    manager = gateway_lifecycle.GatewayLifecycleManager(health_timeout=60.0)
    process = SimpleNamespace(pid=4321, poll=lambda: 7)
    terminated = []
    monkeypatch.setattr(manager, "_spawn_gateway", lambda _argv: process)
    monkeypatch.setattr(manager, "_probe_health", lambda: False)
    monkeypatch.setattr(manager, "_probe_ready", lambda: pytest.fail("exited child was probed"))
    monkeypatch.setattr(manager, "_terminate_pid", lambda pid: terminated.append(pid) or True)

    result = manager.start()

    assert result.ok is False
    assert result.state == "start_failed"
    assert result.code == "GATEWAY_PROCESS_EXITED"
    assert result.exit_code == 1
    assert result.details == {"returncode": 7}
    assert terminated == [4321]


def test_init_preserves_existing_env_and_config_before_overwrite(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    old_env = "OPENAI_API_KEY=old-fixture-key\nOTHER_SETTING=keep\n"
    old_config = 'workspace_dir = "/old/workspace"\n'
    (tmp_path / ".env").write_text(old_env, encoding="utf-8")
    (tmp_path / "config.toml").write_text(old_config, encoding="utf-8")
    monkeypatch.setattr(init_cmd, "default_opensquilla_home", lambda: tmp_path)

    class Answer:
        def __init__(self, value: str) -> None:
            self.value = value

        def ask(self) -> str:
            return self.value

    monkeypatch.setattr(init_cmd.questionary, "select", lambda *_args, **_kwargs: Answer("openai"))
    monkeypatch.setattr(init_cmd.questionary, "password", lambda *_args: Answer("new-fixture-key"))
    monkeypatch.setattr(
        init_cmd.questionary,
        "text",
        lambda *_args, **_kwargs: Answer("openai/test-model"),
    )

    init_cmd.run_init()

    env_backups = list(tmp_path.glob(".env.bak-*"))
    config_backups = list(tmp_path.glob("config.toml.bak-*"))
    assert len(env_backups) == 1
    assert len(config_backups) == 1
    assert env_backups[0].read_text(encoding="utf-8") == old_env
    assert config_backups[0].read_text(encoding="utf-8") == old_config
    new_env = (tmp_path / ".env").read_text(encoding="utf-8")
    assert "OTHER_SETTING=keep" in new_env
    assert "OPENAI_API_KEY=new-fixture-key" in new_env
    assert "old-fixture-key" not in new_env


def test_tap_add_validation_failure_exits_nonzero(monkeypatch: pytest.MonkeyPatch) -> None:
    class InvalidTapManager:
        def add(self, _owner_repo: str):
            raise ValueError("invalid tap")

    monkeypatch.setattr("opensquilla.skills.hub.taps.TapsManager", InvalidTapManager)

    with pytest.raises(typer.Exit) as caught:
        skills_cmd.tap_add("not-a-repo")

    assert caught.value.exit_code == 2


def test_skill_publish_failure_exits_nonzero(monkeypatch: pytest.MonkeyPatch) -> None:
    async def failed_publish(*_args, **_kwargs):
        return SimpleNamespace(success=False, message="publication failed")

    monkeypatch.setattr("opensquilla.skills.hub.publisher.publish_skill", failed_publish)

    with pytest.raises(typer.Exit) as caught:
        skills_cmd.skills_publish("unused-skill-dir")

    assert caught.value.exit_code == 1


def test_unknown_proposals_action_cannot_fall_through_to_accept(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    def fail_if_touched():
        pytest.fail("unknown action reached proposal filesystem operations")

    monkeypatch.setattr(skills_meta_cmd, "_proposals_dir", fail_if_touched)

    with pytest.raises(typer.Exit) as caught:
        skills_meta_cmd.proposals_cmd(action="delte", proposal_id="deadbeef")

    assert caught.value.exit_code == 2


def test_standalone_save_warns_when_only_memory_transcript_can_be_exported(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    state = ChatSessionState(session_key="agent:main:standalone:test")
    state.transcript.add("user", "local-only turn")

    async def fail_read(_session_key: str):
        raise RuntimeError("database unreadable")

    writes = []
    notices = []
    monkeypatch.setattr(
        slash_standalone,
        "save_transcript_markdown",
        lambda *args, **kwargs: writes.append((args, kwargs)),
    )
    monkeypatch.setattr(slash_standalone, "error_panel", lambda message: message)
    monkeypatch.setattr(
        slash_standalone.console,
        "print",
        lambda message: notices.append(str(message)),
    )

    asyncio.run(slash_standalone._save_transcript_command("/save", state, fail_read))

    assert len(writes) == 1
    assert "local-only turn" in writes[0][0][1]
    assert notices == [
        "Durable session history is unreadable; exporting the in-memory transcript only."
    ]
