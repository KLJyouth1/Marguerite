from __future__ import annotations

from pathlib import Path


def test_env_manifest_reports_presence_without_values(client, auth_headers, tmp_path: Path):
    env_file = tmp_path / ".env"
    env_file.write_text("ADMIN_TOKEN=super-secret-value\nPRIVACY_SALT=pepper-value\n", encoding="utf-8")

    response = client.get("/api/admin/backup/env-manifest", headers=auth_headers)

    assert response.status_code == 200, response.text
    body = response.json()
    items = {item["key"]: item for item in body["items"]}
    assert items["ADMIN_TOKEN"]["in_file"] is True
    assert items["PRIVACY_SALT"]["in_file"] is True
    assert items["LICENSE_PRIVATE_KEY"]["in_file"] is False
    assert "LICENSE_PRIVATE_KEY" in body["missing_required"]
    assert body["exists"] is True
    assert len(body["key_names_sha256"]) == 64
    # 清单只描述存在性，任何值都不能回传。
    assert "super-secret-value" not in response.text
    assert "pepper-value" not in response.text
