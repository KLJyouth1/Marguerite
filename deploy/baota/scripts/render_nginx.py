#!/usr/bin/env python3
from __future__ import annotations

import argparse
from pathlib import Path
import sys
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
PLACEHOLDER = "__MARGUERITE_SERVER_NAME__"


def render_nginx(template: Path, output: Path, base_url: str) -> str:
    parsed = urlsplit(base_url)
    if parsed.scheme not in {"http", "https"} or not parsed.hostname or parsed.username or parsed.password:
        raise ValueError("SITE_BASE_URL 必须是含 http/https 与有效域名的绝对地址")
    if parsed.path not in {"", "/"} or parsed.query or parsed.fragment:
        raise ValueError("SITE_BASE_URL 只能包含协议与域名，不能带路径、查询或片段")
    source = template.read_text(encoding="utf-8")
    if source.count(PLACEHOLDER) != 1:
        raise ValueError(f"nginx 模板必须且只能包含一个 {PLACEHOLDER}")
    output.write_text(source.replace(PLACEHOLDER, parsed.hostname), encoding="utf-8", newline="\n")
    return parsed.hostname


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
