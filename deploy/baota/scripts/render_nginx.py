#!/usr/bin/env python3
from __future__ import annotations

import argparse
from pathlib import Path
import sys
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
PLACEHOLDER = "__MARGUERITE_SERVER_NAME__"


def render_nginx(template: Path, output: Path, base_url: str) -> str:
    value = base_url.strip()
    parsed = urlsplit(value if "://" in value else f"http://{value}") if value and not any(c.isspace() for c in value) else None
    hostname = parsed.hostname if parsed and parsed.hostname and not parsed.username and not parsed.password else "_"
    if hostname and ":" in hostname and not hostname.startswith("["):
        hostname = f"[{hostname}]"
    source = template.read_text(encoding="utf-8")
    if source.count(PLACEHOLDER) != 1:
        raise ValueError(f"nginx 模板必须且只能包含一个 {PLACEHOLDER}")
    output.write_text(source.replace(PLACEHOLDER, hostname), encoding="utf-8", newline="\n")
    return hostname


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="从 SITE_BASE_URL 生成 nginx 配置，域名只有一个修改入口")
    parser.add_argument("--site-base-url", default="")
    parser.add_argument("--output", type=Path, default=ROOT / "nginx-site.conf")
    args = parser.parse_args()
    base_url = args.site_base_url
    if not base_url:
        sys.path.insert(0, str(ROOT))
        from app.config import Settings
        base_url = Settings().site_base_url
    server_name = render_nginx(ROOT / "nginx-site.conf.example", args.output, base_url)
    print(f"nginx_rendered={args.output} server_name={server_name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
