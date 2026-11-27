"""Build-channel edition marker.

This module is the build-time source of truth for which channel a pyengine
artifact belongs to. Packaging for the internal channel replaces ``EDITION``
with ``"internal"``; public artifacts ship with ``"public"``.

It is deliberately a plain module constant and not an environment variable:
the value must be fixed by whoever built the artifact, so a launched sidecar
cannot claim to be a different edition than the bytes it runs from. Do not add
an environment override here.
"""

from __future__ import annotations

# ``public`` | ``internal`` — rewritten by the packaging step, never at runtime.
EDITION = "public"
