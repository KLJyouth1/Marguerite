"""Allow ``python -m opensquilla.artifact_acceptance <path>``."""

from __future__ import annotations

import sys

from opensquilla.artifact_acceptance.cli import main

if __name__ == "__main__":
    sys.exit(main())
