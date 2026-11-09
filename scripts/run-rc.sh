#!/usr/bin/env bash
# run-rc.sh — 管道安全的退出码包装（AGENTS.md §8「退出码不得经管道取」的载体）
#
# 为什么需要：`cargo clippy --all-targets | tail -30` 报的是 `tail` 的退出码。本仓库真实踩过：
# 同一会话里 clippy 在 core/src/tools/computer_use.rs:1533 失败，管道尾部却显示 exit code 0。
#
# 用法：
#   bash scripts/run-rc.sh cargo test -p marguerite-core --lib | tail -30
#   bash scripts/run-rc.sh python scripts/check-secrets.py > log 2>&1
#
# EXIT= 行写到 stderr，所以 `... | tail -30` 截掉 stdout 时它仍然可见（别用 `|&`）。
# 本脚本的退出码 = 被包装命令的退出码，$? / set -e 照常可消费。
if [ "$#" -eq 0 ]; then
  echo "用法: bash scripts/run-rc.sh <命令> [参数...]" >&2
  echo "EXIT=2" >&2
  exit 2
fi

set -o pipefail
LABEL="$1"
"$@"
RC=$?
printf 'EXIT=%s  # %s\n' "$RC" "$LABEL" >&2
exit "$RC"
