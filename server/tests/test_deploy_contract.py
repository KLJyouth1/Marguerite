from __future__ import annotations

import importlib.util
from pathlib import Path
import zipfile

REPO = Path(__file__).resolve().parents[2]
DOMAIN = "mg." + "gxggm.com"


def test_domain_has_only_frontend_and_server_authorities():
    hits = []
    for folder, suffixes in (("website", {".js", ".html", ".json", ".md"}), ("server", {".py", ".sql", ".txt", ".example"}), ("deploy", {".py", ".sh", ".md", ".example", ".conf", ".txt", ".js", ".html", ".json"})):
        for path in (REPO / folder).rglob("*"):
            if not path.is_file() or "__pycache__" in path.parts or path.suffix not in suffixes:
                continue
            for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if DOMAIN in line:
                    hits.append(f"{path.relative_to(REPO).as_posix()}:{line_number}")
    assert hits == []


def test_nginx_is_rendered_from_single_site_base_url(tmp_path):
    script = REPO / "deploy" / "baota" / "scripts" / "render_nginx.py"
    spec = importlib.util.spec_from_file_location("render_nginx", script)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    output = tmp_path / "nginx-site.conf"
    server_name = module.render_nginx(
        REPO / "deploy" / "baota" / "nginx-site.conf.example",
        output,
        "https://example.invalid",
    )
    assert server_name == "example.invalid"
    rendered = output.read_text(encoding="utf-8")
    assert "server_name example.invalid;" in rendered
    assert "__MARGUERITE_SERVER_NAME__" not in rendered
    assert DOMAIN not in (REPO / "deploy" / "baota" / "nginx-site.conf.example").read_text(encoding="utf-8")
    assert "SITE_BASE_URL=\n" in (REPO / "deploy" / "baota" / ".env.example").read_text(encoding="utf-8")
    assert module.render_nginx(REPO / "deploy" / "baota" / "nginx-site.conf.example", output, "") == "_"
    assert "server_name _;" in output.read_text(encoding="utf-8")
    assert module.render_nginx(REPO / "deploy" / "baota" / "nginx-site.conf.example", output, "http://127.0.0.1:18800/prefix") == "127.0.0.1"
    assert "server_name 127.0.0.1;" in output.read_text(encoding="utf-8")
    assert module.render_nginx(REPO / "deploy" / "baota" / "nginx-site.conf.example", output, "not a valid url") == "_"


def test_offline_bundle_contains_required_pages_and_signing_dependencies():
    bundles = list((REPO / "deploy" / "baota").glob("marguerite-site-*.zip"))
    assert len(bundles) == 1
    required_pages = {
        "changelog.html", "docs.html", "download.html", "field-notes.html", "index.html",
        "index.en.html", "license.html", "market.html", "omnipilot.html",
    }
    with zipfile.ZipFile(bundles[0]) as package:
        names = package.namelist()
        bundled_html = {Path(name).name for name in names if name.startswith("static/") and name.endswith(".html")}
        assert required_pages <= bundled_html
        # *.prototype.html 是独立原型，不在生产或后台导航；额外页面不使契约失败。
        for page in required_pages:
            source = REPO / "website" / page
            assert source.is_file(), f"缺少必需页面 {page}"
            source_payload = source.read_bytes()
            assert b"<html" in source_payload.lower() and b"</html>" in source_payload.lower(), f"源页面 HTML 不完整 {page}"
            with package.open(f"static/{page}") as stream:
                payload = stream.read()
            assert b"<html" in payload.lower() and b"</html>" in payload.lower(), f"打包页面 HTML 不完整 {page}"
        requirements = package.read("requirements.txt").decode("utf-8")
        assert "cryptography==50.0.2" in requirements
        assert "cffi==2.0.0" in requirements
        assert "SHA256SUMS" in names
        assert "scripts/render_nginx.py" in names
        assert "scripts/smoke_license.py" in names
        assert ".env" not in names
        assert not any("__pycache__" in name for name in names)
        assert package.testzip() is None
