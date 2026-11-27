from __future__ import annotations

from starlette.applications import Starlette
from starlette.responses import JSONResponse
from starlette.testclient import TestClient

from opensquilla.gateway.config import GatewayConfig
from opensquilla.gateway.middleware import RateLimitMiddleware


def test_studio_media_reads_do_not_consume_generic_api_rate_limit() -> None:
    app = Starlette()

    async def media(_request):
        return JSONResponse({"ok": True})

    async def sessions(_request):
        return JSONResponse({"ok": True})

    app.add_route("/api/studio/media/{project_id}/{asset_id}", media, methods=["GET"])
    app.add_route("/api/studio/reviews/{project_id}/{asset_id}/{run}/{file}", media, methods=["GET"])
    app.add_route("/api/sessions", sessions, methods=["GET"])
    config = GatewayConfig()
    config.rate_limit.enabled = True
    config.rate_limit.max_requests = 1
    config.rate_limit.window_seconds = 60
    app.add_middleware(RateLimitMiddleware, config=config)

    with TestClient(app) as client:
        assert client.get("/api/studio/media/st_1/as_1").status_code == 200
        assert client.get("/api/studio/media/st_1/as_1").status_code == 200
        assert client.get("/api/studio/reviews/st_1/as_1/run/sheet.png").status_code == 200
        assert client.get("/api/sessions").status_code == 200
        assert client.get("/api/sessions").status_code == 429