set -eu
cd "$(dirname "$0")"
sha256sum -c SHA256SUMS
test ! -e .venv
mkdir runtime
mkdir runtime/proxy
tar -xzf vendor/python.tar.gz -C runtime
tar -xzf vendor/caddy.tar.gz -C runtime/proxy
runtime/python/bin/python3.11 -m venv .venv
.venv/bin/python -m pip --isolated install --no-index --only-binary=:all: --require-hashes --find-links=wheels -r requirements.lock
