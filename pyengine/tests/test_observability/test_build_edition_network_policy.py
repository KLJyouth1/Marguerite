"""An internal build must not perform passive observability network calls."""

from __future__ import annotations

import pytest

from opensquilla import _build_edition
from opensquilla.edition import build_edition, is_internal_edition
from opensquilla.observability.network_policy import (
    network_observability_disabled,
    provider_install_id_disabled,
)
from opensquilla.observability import update_check


@pytest.fixture()
def edition(monkeypatch):
    def _set(value: str) -> None:
        monkeypatch.setattr(_build_edition, "EDITION", value)

    return _set


def test_default_artifact_is_public(edition) -> None:
    assert build_edition() == "public"
    assert is_internal_edition() is False


@pytest.mark.parametrize("value", ["internal", "INTERNAL", " internal "])
def test_internal_edition_is_normalised(edition, value) -> None:
    edition(value)
    assert is_internal_edition() is True


def test_internal_build_disables_observability_without_any_env(edition) -> None:
    edition("internal")

    assert network_observability_disabled(env={}, config=None) is True
    assert provider_install_id_disabled(env={}, config=None) is True


def test_public_build_keeps_observability_enabled(edition) -> None:
    edition("public")

    assert network_observability_disabled(env={}, config=None) is False
    assert provider_install_id_disabled(env={}, config=None) is False


def test_internal_build_cannot_be_overridden_by_env(edition) -> None:
    edition("internal")

    assert (
        network_observability_disabled(
            env={
                "OPENSQUILLA_PRIVACY_DISABLE_NETWORK_OBSERVABILITY": "0",
                "OPENSQUILLA_TELEMETRY_DISABLED": "0",
                "OPENSQUILLA_UPDATE_CHECK_DISABLED": "0",
            }
        )
        is True
    )


def test_env_switch_still_works_on_public_builds(edition) -> None:
    edition("public")

    assert (
        network_observability_disabled(
            env={"OPENSQUILLA_PRIVACY_DISABLE_NETWORK_OBSERVABILITY": "1"}
        )
        is True
    )


def test_edition_is_not_read_from_the_environment(edition) -> None:
    edition("public")

    assert (
        network_observability_disabled(env={"OPENSQUILLA_EDITION": "internal"}) is False
    )


def test_update_check_reports_disabled_for_internal_build(edition) -> None:
    edition("internal")

    assert update_check._disabled(config=None) is True
    assert update_check._skip_reason(config=None) == "disabled"


def test_update_check_is_not_disabled_for_public_build(edition, monkeypatch) -> None:
    edition("public")
    for name in ("OPENSQUILLA_PRIVACY_DISABLE_NETWORK_OBSERVABILITY",
                 "OPENSQUILLA_TELEMETRY_DISABLED",
                 "OPENSQUILLA_UPDATE_CHECK_DISABLED"):
        monkeypatch.delenv(name, raising=False)

    assert update_check._disabled(config=None) is False
