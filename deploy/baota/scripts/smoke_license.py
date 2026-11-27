#!/usr/bin/env python3
from __future__ import annotations

import json
from pathlib import Path
import sys
import urllib.error
import urllib.request
import uuid

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app.envfile import read_env  # noqa: E402
from app.licensing import verify_entitlement  # noqa: E402

BASE_URL = f"http://127.0.0.1:{read_env().get('PORT', '18800')}"


def call(method: str, path: str, payload: dict | None = None, token: str = "") -> tuple[int, dict]:
    body = None if payload is None else json.dumps(payload).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(f"{BASE_URL}{path}", data=body, headers=headers, method=method)
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            return response.status, json.loads(response.read())
    except urllib.error.HTTPError as exc:
        try:
            detail = json.loads(exc.read())
        except (ValueError, json.JSONDecodeError):
            detail = {}
        return exc.code, detail


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    env = read_env()
    email = f"smoke-{uuid.uuid4().hex}@example.invalid"
    created, _ = call("POST", "/api/admin/users", {"email": email, "password": "smoke-only-password", "tier_id": "personal_commercial"}, env.get("ADMIN_TOKEN", ""))
    activated, activation = call("POST", "/api/license/activate", {"email": email, "password": "smoke-only-password"})
    refreshed, renewal = call("GET", "/api/license/entitlement", token=activation.get("access_token", ""))
    try:
        assert created == 201, f"create_http={created}"
        assert activated == 201, f"activate_http={activated}"
        assert refreshed == 200, f"refresh_http={refreshed}"
        payload = verify_entitlement(activation["entitlement_token"], {activation["entitlement"]["kid"]: env["LICENSE_PUBLIC_KEY"]})
        assert payload["exp"] - payload["issued_at"] == 14 * 24 * 3600
        assert renewal["entitlement"]["tier"] == "personal_commercial"
        assert {"market.private.read", "market.private.download"}.issubset(renewal["entitlement"]["features"])
    except (AssertionError, KeyError, ValueError) as exc:
        print(f"[FAIL] license-issue-verify {exc}")
        return 1
    print("[PASS] license-issue-verify create=201 activate=201 refresh=200 signature=valid feature_keys=market.private.* offline_days=14")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
