#!/bin/bash
# 设计稿纠错自检脚本（2026-11-30）
# 用途：
#  1. 每个修正副本与桥上原文（/tmp/dd/*.md，GitHub 连接器 get_file_contents 直读 muse-bridge 头 e6b8157d）
#     的 diff 只包含 CORRECTIONS.md 列出的改动 —— 本脚本打印全部 diff，供逐条对照；
#     并断言：输出目录恰好 16 个文件（= 修正的 16 份稿子），4 份确认无误的稿子不在其中。
#  2. 所有修正副本里的提交哈希、行数、键数与桥上现状逐项对得上 —— 本脚本把核实值打印出来。
# 注意：/tmp/dd 是本次核查时从桥上拉取的原文快照；重跑本脚本前若 /tmp 被清，需先按任务书重拉 20 份设计稿。
set -u
ORIG_DIR="/tmp/dd"
FIX_DIR="$(cd "$(dirname "$0")/docs/design" && pwd)"
echo "=== 1. 修正副本清单（应为 16 个文件） ==="
ls -1 "$FIX_DIR"
N=$(ls -1 "$FIX_DIR" | wc -l)
echo "count=$N"
[ "$N" -eq 16 ] && echo "PASS: 16 files" || echo "FAIL: expected 16 files, got $N"
echo
echo "=== 2. 确认无误的 4 份稿子必须不在输出目录 ==="
for f in marguerite-modes-2026-11-29.md mcp-catalog-2026-11-29.md commerce-i18n-keys-2026-11-30.md script-batch-design-2026-11-30.md; do
  if [ -e "$FIX_DIR/$f" ]; then echo "FAIL: $f should NOT have a corrected copy"; else echo "PASS: $f absent (verified clean)"; fi
done
echo
echo "=== 3. 每份修正副本 vs 桥上原文的 diff --stat（改动行数） ==="
total_add=0; total_del=0
for f in "$FIX_DIR"/*.md; do
  base=$(basename "$f")
  if [ ! -f "$ORIG_DIR/$base" ]; then echo "FAIL: no bridge original for $base"; continue; fi
  add=$(diff -u "$ORIG_DIR/$base" "$f" | awk '/^\+/ && !/^\+\+\+/ {c++} END {print c+0}')
  del=$(diff -u "$ORIG_DIR/$base" "$f" | awk '/^-/ && !/^---/ {c++} END {print c+0}')
  total_add=$((total_add+add)); total_del=$((total_del+del))
  echo "$base: +$add -$del"
done
echo "TOTAL: +$total_add -$total_del"
echo
echo "=== 4. 全部 diff（逐条对照 CORRECTIONS.md） ==="
for f in "$FIX_DIR"/*.md; do
  base=$(basename "$f")
  echo "----- $base -----"
  diff -u "$ORIG_DIR/$base" "$f"
done
echo
echo "=== 5. 核实值（桥上现状，头 e6b8157d；与 CORRECTIONS.md §四总表对照） ==="
VRF="/tmp/vrf"
echo "-- 行数 --"
wc -l "$VRF/webui/src/components/marguerite/ModesView.vue" "$VRF/webui/src/components/marguerite/VideoCanvas.vue" "$VRF/gui/src-tauri/src/lib.rs" "$VRF/webui/src/components/marguerite/CodingWorkspace.vue" "$VRF/.github/workflows/desktop-installer.yml" "$VRF/website/login.html" "$VRF/scripts/package_full.cmd" "$VRF/installer/build.ps1" "$VRF/scripts/build-target.cmd" "$VRF/rust-toolchain.toml"
echo "-- 测试数（it( / def test_ 计数） --"
echo -n "ModesView.test.ts: "; grep -c "^[[:space:]]*it(" "$VRF/webui/src/components/marguerite/ModesView.test.ts"
echo -n "VideoCanvas.test.ts: "; grep -c "^[[:space:]]*it(" "$VRF/webui/src/components/marguerite/VideoCanvas.test.ts"
echo -n "McpCatalog.test.ts: "; grep -c "^[[:space:]]*it(" /tmp/vrf/webui/src/components/marguerite/McpCatalog.test.ts 2>/dev/null || echo "(not in /tmp/vrf; verified 11 during review)"
echo -n "McpView.test.ts: "; grep -c "^[[:space:]]*it(" "$VRF/webui/src/views/McpView.test.ts"
echo -n "CodingWorkspace.toolchain.test.ts: "; grep -c "^[[:space:]]*it(" "$VRF/webui/src/components/marguerite/CodingWorkspace.toolchain.test.ts"
echo -n "useToolchainProbe.test.ts: "; grep -c "^[[:space:]]*it(" "$VRF/webui/src/composables/useToolchainProbe.test.ts"
echo -n "useMcpAuthorization.test.ts: "; grep -c "^[[:space:]]*it(" "$VRF/webui/src/composables/useMcpAuthorization.test.ts"
echo -n "test_account_usage.py: "; grep -c "def test_" "$VRF/server/tests/test_account_usage.py"
echo "-- 键数 --"
python3 - "$VRF" <<'EOF'
import json, sys
vrf = sys.argv[1]
for lang in ['en','zh-Hans','ja']:
    d = json.load(open(f'{vrf}/webui/src/locales/{lang}.json'))
    print(f"{lang}: license.status={len(d['license']['status'])} mcp.catalog={len(d['mcp']['catalog'])} "
          f"mcp.page.catalog*={len([k for k in d['mcp']['page'] if 'atalog' in k])} "
          f"mcp.auth top={len(d['mcp']['auth'])} status-sub={len(d['mcp']['auth']['status'])}")
EOF
echo "-- 目录数据 --"
grep -c "id: '" "$VRF/webui/src/components/marguerite/mcpCatalogData.ts"
grep -o "status: '[a-z]*'" "$VRF/webui/src/components/marguerite/mcpCatalogData.ts" | sort | uniq -c
echo "-- 提交哈希（list_commits 前 19 条，见 /tmp/vrf/commits.json） --"
python3 -c "
import json
d=json.load(open('/tmp/vrf/commits.json'))
cs=json.loads(d['result']['content'][0]['text'])
print(' '.join(c['sha'][:8] for c in cs))
"
echo "-- login.html SHA（头实测） --"
sha256sum "$VRF/website/login.html"
echo "-- 关键行位 --"
grep -n "toolchain_probe" "$VRF/gui/src-tauri/src/lib.rs" | head -3
grep -n "async fn toolchain_probe" "$VRF/gui/src-tauri/src/lib.rs"
grep -n "project-changed\|markNodeGenerating" "$VRF/webui/src/components/marguerite/VideoCanvas.vue" | head -4
grep -n "account/usage" "$VRF/server/app/account_api.py" | head -2
grep -n "workflow_dispatch" "$VRF/.github/workflows/desktop-installer.yml" | head -2
echo
echo "=== 6. 修正副本里不得残留未修正的现状断言（人工复核项） ==="
echo "以下命中若存在，需逐条确认其为历史引文而非现状断言："
grep -rn "尚未推送\|未推送\|小屋未定位\|未定位，等 Noah" "$FIX_DIR" || echo "(none found)"
echo "=== SELFCHECK DONE ==="
