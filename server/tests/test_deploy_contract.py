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
    template = REPO / "deploy" / "baota" / "nginx-site.conf.example"
    server_name, upstream_port = module.render_nginx(
        template,
        output,
        "https://example.invalid",
        "18800",
    )
    assert server_name == "example.invalid"
    assert upstream_port == "18800"
    rendered = output.read_text(encoding="utf-8")
    assert "server_name example.invalid;" in rendered
    assert "proxy_pass http://127.0.0.1:18800;" in rendered
    # 服务端已挂载的控制台/网关前缀必须在 nginx 同源反代里逐一放通，
    # 否则页面在 /admin/ 能开、新前缀却直落静态 404。
    for prefix in ("/market-admin/", "/gateway/", "/v1/"):
        assert rendered.count(f"location ^~ {prefix}") == 1, f"nginx 模板缺少 {prefix} 反代"
        assert f"proxy_pass http://127.0.0.1:18800;" in rendered
    assert "__MARGUERITE_SERVER_NAME__" not in rendered
    assert "__MARGUERITE_UPSTREAM_PORT__" not in rendered
    assert DOMAIN not in template.read_text(encoding="utf-8")
    env_example = (REPO / "deploy" / "baota" / ".env.example").read_text(encoding="utf-8")
    assert "SITE_BASE_URL=\n" in env_example
    assert "MARGUERITE_ENV=production\n" in env_example
    assert "MARGUERITE_ENV=production" in (REPO / "deploy" / "baota" / "DEPLOY.md").read_text(encoding="utf-8")
    assert module.render_nginx(template, output, "", "18800")[0] == "_"
    assert "server_name _;" in output.read_text(encoding="utf-8")
    assert module.render_nginx(template, output, "http://127.0.0.1:18800/prefix", "18801")[0] == "127.0.0.1"
    assert "server_name 127.0.0.1;" in output.read_text(encoding="utf-8")
    assert "proxy_pass http://127.0.0.1:18801;" in output.read_text(encoding="utf-8")
    assert module.render_nginx(template, output, "not a valid url", "18800")[0] == "_"


def test_offline_bundle_contains_required_pages_and_signing_dependencies():
    bundles = list((REPO / "deploy" / "baota").glob("marguerite-site-*.zip"))
    assert len(bundles) == 1
    required_pages = {
        "changelog.html", "docs.html", "download.html", "field-notes.html", "index.html",
        "index.en.html", "license.html", "market.html", "omnipilot.html",
    }
    with zipfile.ZipFile(bundles[0]) as package:
        names = package.namelist()
        # 2026-11-14：新打包布局把官网页面直发到 website/，旧包仍是 static/。
        # 以包内实际布局为准，避免把 static/ 写死导致新包必红；新布局同时要求
        # 不再混入 static/*.html，保证只有一个官网来源。
        page_root = "website" if "website/index.html" in names else "static"
        if page_root == "website":
            assert not any(
                name.startswith("static/") and name.endswith(".html") for name in names
            ), "website/ 直发布局不应再包含 static/*.html"
        bundled_html = {
            Path(name).name for name in names
            if name.startswith(f"{page_root}/") and name.endswith(".html")
        }
        assert bundled_html >= required_pages
        # *.prototype.html 是独立原型，不在生产或后台导航；额外页面不使契约失败。
        for page in required_pages:
            source = REPO / "website" / page
            assert source.is_file(), f"缺少必需页面 {page}"
            source_payload = source.read_bytes()
            assert b"<html" in source_payload.lower() and b"</html>" in source_payload.lower(), f"源页面 HTML 不完整 {page}"
            with package.open(f"{page_root}/{page}") as stream:
                payload = stream.read()
            assert b"<html" in payload.lower() and b"</html>" in payload.lower(), f"打包页面 HTML 不完整 {page}"
        requirements = package.read("requirements.txt").decode("utf-8")
        assert "cryptography==50.0.2" in requirements
        assert "cffi==2.1.1" in requirements
        # 包内清单必须与仓库当前清单逐字节一致：否则装到的是旧 pin，
        # 而 install.sh 的 --no-index 会在缺 wheel 时整条失败（SRV-01/CA-03）。
        assert package.read("requirements.txt") == (
            REPO / "deploy" / "baota" / "requirements.txt"
        ).read_bytes(), "发布包内 requirements.txt 落后于仓库清单，需重新打包"
        assert "SHA256SUMS" in names
        assert "scripts/render_nginx.py" in names
        assert "scripts/smoke_license.py" in names
        assert ".env" not in names
        assert not any("__pycache__" in name for name in names)
        assert package.testzip() is None


def test_offline_requirements_match_wheelhouse():
    """deploy/baota/requirements.txt 的每条 pin 必须在 wheels/ 里有同名同版本 wheel。

    install.sh 用 `pip install --no-index --find-links wheels -r requirements.txt`，
    任何一条 pin 找不到 wheel 都会让整条离线安装失败（SRV-01/CA-03）。这条用例是
    纯静态对账，不依赖 pip，也不需要 CP311 解释器。
    """
    text = (REPO / "deploy" / "baota" / "requirements.txt").read_text(encoding="utf-8")
    pins: dict[str, str] = {}
    for raw in text.splitlines():
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        assert "==" in line, f"离线清单必须全量 == 精确钉版：{line}"
        name, version = line.split("==", 1)
        pins[name.strip().lower().replace("-", "_")] = version.strip()
    assert pins, "离线清单为空"
    wheels = sorted(path.name.lower() for path in (REPO / "deploy" / "baota" / "wheels").glob("*.whl"))
    assert wheels, "wheels/ 为空，不能宣称离线安装"
    missing = [
        f"{name}=={version}"
        for name, version in pins.items()
        if not any(wheel.startswith(f"{name}-{version}-") for wheel in wheels)
    ]
    assert missing == [], f"以下 pin 在 wheels/ 中没有对应 wheel：{missing}"
