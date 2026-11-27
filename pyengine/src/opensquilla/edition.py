"""Which build channel this pyengine artifact came from.

The value is baked in at packaging time (see ``_build_edition.py``); there is
intentionally no environment variable, config file, or CLI flag that changes it.
That is the point: an internal build must not be able to acquire outbound
observability by being launched with different environment variables.
"""

from __future__ import annotations

from opensquilla import _build_edition

INTERNAL_EDITION = "internal"
PUBLIC_EDITION = "public"


def build_edition() -> str:
    """Return the edition recorded at build time (normalised, never empty)."""

    value = getattr(_build_edition, "EDITION", PUBLIC_EDITION)
    edition = str(value or "").strip().lower()
    return edition or PUBLIC_EDITION


def is_internal_edition() -> bool:
    """Whether this artifact was built for the internal channel."""

    return build_edition() == INTERNAL_EDITION


def network_observability_allowed_by_edition() -> bool:
    """Internal builds never perform passive observability network calls."""

    return not is_internal_edition()
