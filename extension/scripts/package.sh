#!/usr/bin/env bash
# Marguerite 超脑扩展：构建 + 打包 + 生成 SHA-256 清单（自托管 zip 分发）。
# 用法：在 extension/ 目录下运行 `npm run package` 或 `bash scripts/package.sh`。
# 产物：.output/marguerite-superbrain-extension-<版本>-chrome.zip 与 dist/SHA256SUMS.txt。
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(node -p "require('./package.json').version")"
NAME="marguerite-superbrain-extension"

echo "== 构建 ${NAME} v${VERSION} =="
npx wxt build
npx wxt zip

ZIP=".output/${NAME}-${VERSION}-chrome.zip"
if [ ! -f "$ZIP" ]; then
  echo "打包失败：找不到 ${ZIP}" >&2
  exit 1
fi

mkdir -p dist
cp "$ZIP" "dist/"
( cd dist && sha256sum "${NAME}-${VERSION}-chrome.zip" > SHA256SUMS.txt )

echo "== 完成 =="
echo "zip: dist/${NAME}-${VERSION}-chrome.zip"
cat dist/SHA256SUMS.txt
echo "请把版本号、文件名与上方 SHA-256 登记到发布哈希清单（见 DISTRIBUTION.md）。"
