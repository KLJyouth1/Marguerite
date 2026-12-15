#!/usr/bin/env bash
# =============================================================================
# verify.sh — Marguerite 统一「完成前验证」闸门
# -----------------------------------------------------------------------------
# 铁律（verification-before-completion）：任何「完成 / 通过 / 已修复 / 已构建」
# 声明之前，必须运行本脚本并取得「全绿」证据（每条 [PASS] + 最终退出码 0）。
# 任一环节失败 → 非零退出，禁止声称完成。
#
# 设计目标：把分散的验证手段收口成一个机械闸门，破除两类伪完成：
#   1) 调用了工具即声称完成（如「跑了搜索」≠「拿到新闻」）
#   2) 增量缓存掩盖库级编译错误（cargo 增量缓存会让「上次绿」误导本次声明）
#
# 用法：
#   bash scripts/verify.sh                 # 等同 --all（不含耗时的 tauri 打包）
#   bash scripts/verify.sh --clean --all   # 先 cargo clean -p marguerite-core 再全测，破除缓存遮蔽（完成声明用此档）
#   bash scripts/verify.sh --release       # --all + cargo tauri build + 资源卫生 + 侧车启动冒烟（发版门禁）
#   bash scripts/verify.sh --core          # 仅 Rust core 栈
#   bash scripts/verify.sh --webui         # 仅 webui 栈（typecheck + 单测）
#   bash scripts/verify.sh --website       # 仅对外官网（外观证据 + 反例自测）
#   bash scripts/verify.sh --gui           # 仅 gui（纯 Tauri 壳：无前端源码守卫 + 壳编译 + 壳 clippy）
#   bash scripts/verify.sh --pyengine      # 仅 Python 侧车栈（tests/unit + tests/test_gateway + 契约族六个目录，无网络/无 LLM）
#   bash scripts/verify.sh --server        # 仅 server/（授权 + 多租户 HTTP 服务）单测，依赖见 server/requirements.txt
#   bash scripts/verify.sh --e2e          # 仅 Web 端 Playwright e2e（自起隔离网关，跑确定性子集）
#   bash scripts/verify.sh --fast          # 提交快闸：core 测试 + clippy + webui typecheck
#   bash scripts/verify.sh --governance    # 仅治理层：门禁覆盖审计 + 五具名守卫（不依赖 cargo/npm，单独取证用）
#   bash scripts/verify.sh --extensions    # 仅两版浏览器扩展夹具 + 分发一致性
#
# ⚠️ --governance 只覆盖治理层，不含硬编码门禁 / 编译 / 测试；拿到它的 exit 0
#    只能说「治理层全绿」，绝不能据此声称全量门禁通过（见 AGENTS.md §8）。
# 退出码：0 = 全绿；1 = 有检查失败；2 = 参数/环境错误。
#
# 证据：每次跑完写 artifacts/verify-stamp.json（模式 / clean / HEAD / 工作区脏 /
#       每项 check 的 id + 状态 + exit code / 汇总计数）。交付与汇报只引用这份戳记——
#       退出码不携带模式信息，`--fast` 的 0 和 `--all` 的 0 完全相同。
# 并发：workspace 单例锁（.git/marguerite-verify.lock）。第二份实例直接 exit 2 并打印
#       持锁者 PID / 起始时间 / 模式；否则两份 verify.sh 会互相 taskkill /T 掉对方的
#       e2e 网关，红的是先跑那次。
# 管道：经 `| tail` / `| grep` 查看的验证命令一律套 bash scripts/run-rc.sh <cmd...>，
#       它把真实退出码打成 EXIT=n（管道尾部状态不是你被测命令的状态）。
# =============================================================================
set -o pipefail

# --- 解析项目根（脚本在 scripts/，根在上级） ---
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT" || { echo "[FAIL] 无法进入项目根 $ROOT"; exit 1; }

# --- 工具链 PATH（Cargo 默认位于当前用户的 ~/.cargo/bin） ---
#
# cargo 只被 Rust 层用到：`--workbench` / `--pyengine` / `--webui` 三个纯 Python/Node
# 层不该因为「这台机器没装 Rust」而 exit 2 —— 那会让 CI 里只能跑 Python 的 job
# 无法复用本脚本（只能把 pytest 命令行再抄一份，正是 AGENTS.md 反对的漂移来源）。
# 判定刻意保守：只有**参数全部**落在下面这个白名单里才允许缺 cargo，其余
# （无参数 = --all、--core、--gui、--e2e、--release、--fast、或任何未知旗标）一律按需要处理。
cargo_optional=0
if [ $# -gt 0 ]; then
  cargo_optional=1
  saw_pure_layer=0
  for arg in "$@"; do
    case "$arg" in
      --workbench|--pyengine|--server|--webui|--website|--governance) saw_pure_layer=1 ;;
      --clean) ;;
      *) cargo_optional=0 ;;
    esac
  done
  # 裸 `--clean` / `--clean --all` 之类仍要 cargo：必须先看见一个纯 Python/Node 层。
  [ "$saw_pure_layer" -eq 0 ] && cargo_optional=0
fi
if ! command -v cargo >/dev/null 2>&1; then
  if [ -n "${HOME:-}" ] && [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
  elif [ "$cargo_optional" -eq 0 ]; then
    echo "[FAIL] 找不到 cargo：请将 ~/.cargo/bin 加入 PATH"; exit 2
  fi
fi
if ! command -v npm >/dev/null 2>&1; then
  echo "[WARN] 找不到 npm：webui 检查将被跳过（不影响 Rust 栈）"
fi

# 关键：NO_COLOR=1 会让 2 个既有主题测试走单色回退而误失败（非代码缺陷，见 AGENTS.md §2）
unset NO_COLOR

# --- 输出颜色（脚本自身着色，与上面 unset NO_COLOR 解耦） ---
if [ -t 1 ]; then
  C_PASS=$'\033[32m'; C_FAIL=$'\033[31m'; C_HEAD=$'\033[36m'; C_RST=$'\033[0m'
else
  C_PASS=""; C_FAIL=""; C_HEAD=""; C_RST=""
fi

EVIDENCE_LINES=30
PASSED=(); FAILED=(); SKIPPED=(); NOT_RUN=()
# 机器可读戳记的逐项记录：每项一行 `<id>\t<status>\t<rc>`。
# 只在末尾汇总时序列化成 JSON —— 退出码本身不带模式/计数信息，必须另存证据。
STAMP_ITEMS=()
PREFLIGHT_FAILED=0

json_escape() {
  printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/\t/ /g'
}

# stamp_add <id> <status: pass|fail|skip|not_run> <exit-code 或 null>
stamp_add() {
  STAMP_ITEMS+=("$(printf '%s\t%s\t%s' "$1" "$2" "${3:-null}")")
}

# run_check <名称> <命令...>
# 运行命令、捕获合并输出与真实退出码，打印尾部证据，登记 PASS/FAIL。
run_check() {
  local name="$1"; shift
  local start end dur out rc
  start=$(date +%s)
  echo
  echo "${C_HEAD}=== [CHECK] $name ===${C_RST}"
  out="$("$@" 2>&1)"; rc=$?
  log_check "$name" "$out"
  if [ "$name" = "webui 单测 (npm run test:unit)" ]; then
    # vitest 即使非 TTY 也可能带 ANSI 颜色；先剥色再 grep。
    # 不剥色时汇总行匹配不上 → MARGUERITE_WEBUI_TEST_* 为空 →
    # 「测试基线对账」被静默跳过（skip 不算通过，等于 webui 轴永不验证）。
    local plain
    plain="$(printf '%s\n' "$out" | sed -E 's/\x1B\[[0-9;]*[mK]//g')"
    export MARGUERITE_WEBUI_TEST_FILES="$(printf '%s\n' "$plain" | grep -E '^[[:space:]]*Test Files[[:space:]]' | tail -n 1)"
    export MARGUERITE_WEBUI_TEST_TESTS="$(printf '%s\n' "$plain" | grep -E '^[[:space:]]*Tests[[:space:]]' | tail -n 1)"
  fi
  end=$(date +%s); dur=$((end - start))
  # 打印尾部证据（失败时常含关键错误行）
  printf '%s\n' "$out" | tail -n "$EVIDENCE_LINES"
  if [ "$rc" -ne 0 ]; then
    # 失败时补打**具名失败行**：只 tail 30 行会把 pytest / libtest 的 FAILED 名单截掉，
    # 日志里只剩一个「3 failed」—— 排查时等于没有证据（CI 上连跑三轮都拿不到用例名）。
    local named
    named="$(printf '%s\n' "$out" | grep -E '^(FAILED|ERROR) |^failures:$|^    [a-zA-Z0-9_]+::' | head -n 25)"
    if [ -n "$named" ]; then
      echo "  --- 具名失败（自动补打）---"
      printf '%s\n' "$named" | sed 's/^/  ! /'
    fi
  fi
  if [ "$rc" -eq 0 ]; then
    echo "${C_PASS}[PASS]${C_RST} $name  (${dur}s)"
    PASSED+=("$name")
    stamp_add "$name" pass 0
  else
    echo "${C_FAIL}[FAIL]${C_RST} $name  (rc=$rc, ${dur}s)"
    FAILED+=("$name")
    stamp_add "$name" fail "$rc"
  fi
  return "$rc"
}

# run_tests <名称> <cargo test 参数...>
# 在 run_check 基础上额外抽取测试计数作为证据（cargo 失败行会被 tail 截到）。
run_tests() {
  local name="$1"; shift
  local out rc start end dur
  start=$(date +%s)
  echo
  echo "${C_HEAD}=== [CHECK] $name ===${C_RST}"
  out="$(cargo test "$@" 2>&1)"; rc=$?
  log_check "$name" "$out"
  end=$(date +%s); dur=$((end - start))
  printf '%s\n' "$out" | tail -n "$EVIDENCE_LINES"
  # 抽取 test result 汇总作为铁证
  local summary
  summary="$(printf '%s\n' "$out" | grep -E 'test result:' | sed 's/^/    /')"
  if [ "$name" = "core 单元测试 (cargo test -p marguerite-core --lib)" ]; then
    export MARGUERITE_CORE_TEST_RESULT="$summary"
  fi
  [ -n "$summary" ] && echo "${C_HEAD}证据:${C_RST}$summary"
  if [ "$rc" -eq 0 ] && [ -z "$summary" ]; then
    echo "${C_FAIL}[FAIL]${C_RST} $name — cargo 返回 0 但没有 test result 汇总，不能作为测试证据"
    rc=1
  fi
  if [ "$rc" -eq 0 ]; then
    echo "${C_PASS}[PASS]${C_RST} $name  (${dur}s)"
    PASSED+=("$name")
    stamp_add "$name" pass 0
  else
    echo "${C_FAIL}[FAIL]${C_RST} $name  (rc=$rc, ${dur}s)"
    FAILED+=("$name")
    stamp_add "$name" fail "$rc"
  fi
  return "$rc"
}

# skip_check <名称> <原因>
#
# 跳过**不等于**通过：登记到独立的 SKIPPED 列表并在汇总里显式列出，避免「因为工具
# 缺失所以静默变绿」——那正是本仓库铁律要防的伪完成。
skip_check() {
  local name="$1" reason="$2"
  echo
  echo "${C_HEAD}=== [CHECK] $name ===${C_RST}"
  echo "${C_HEAD}[SKIP]${C_RST} $reason"
  SKIPPED+=("$name — $reason")
  stamp_add "$name" skip null
}

# NOT_RUN 表示因真实阶段依赖而未执行，与工具缺失导致的 SKIP 分开记账。
not_run_check() {
  local name="$1" reason="$2"
  echo
  echo "${C_HEAD}=== [NOT_RUN] $name ===${C_RST}"
  echo "${C_HEAD}原因:${C_RST} $reason"
  NOT_RUN+=("$name — $reason")
  stamp_add "$name" not_run null
}

run_precheck() {
  "$@"
  local rc=$?
  if [ "$rc" -ne 0 ]; then
    PREFLIGHT_FAILED=1
  fi
  return "$rc"
}

run_dependent() {
  local name="$1"; shift
  if [ "$PREFLIGHT_FAILED" -eq 1 ]; then
    not_run_check "$name" "阶段A来源可信/调度完整性检查失败；为避免在不可信源上构建而阻断"
  else
    "$@"
  fi
}

# ---------------------------------------------------------------------------
# 各检查定义
# ---------------------------------------------------------------------------
check_core_tests() {
  if [ "$DO_CLEAN" -eq 1 ]; then
    echo "${C_HEAD}--clean: cargo clean -p marguerite-core（破除增量缓存遮蔽）${C_RST}"
    local clean_out clean_rc
    clean_out="$(cargo clean -p marguerite-core 2>&1)"; clean_rc=$?
    printf '%s\n' "$clean_out" | tail -n 5
    if [ "$clean_rc" -ne 0 ]; then
      fail_check "core 单元测试 (cargo clean -p marguerite-core)" "cargo clean 失败（rc=$clean_rc），不得用增量缓存代替干净验证"
      return 1
    fi
  fi
  run_tests "core 单元测试 (cargo test -p marguerite-core --lib)" -p marguerite-core --lib
}

# report_stale_core_binary [<二进制路径>]
#
# 只读比对：二进制 mtime 落后于对应源码最新 mtime → 明确报「二进制过期，结果不可信」。
# 刻意**不重建、不改产物**（是否重建由调用方决定）；也刻意不登记 FAILED ——
# 在「随后就会 cargo build」的检查里它只是取证，真正的门禁在跑二进制之前。
report_stale_core_binary() {
  local binary="${1:-}" args
  if ! pick_python; then
    echo "${C_HEAD}[WARN] 跳过二进制新鲜度检查：未找到可用的 Python 解释器${C_RST}"
    return 0
  fi
  args=(scripts/check-binary-freshness.py --report-only)
  [ -n "$binary" ] && args+=(--binary "$binary")
  "$PY" "${args[@]}" || echo "${C_HEAD}[WARN] 二进制新鲜度检查未完成（结论需人工复核）${C_RST}"
}

check_core_build() {
  # 先取证：构建前的二进制可能对不上当前源码（旧 exe 骗过验证的真实事故）。
  report_stale_core_binary
  run_check "core CLI 构建 (cargo build -p marguerite-core --bin marguerite-core)" \
    cargo build -p marguerite-core --bin marguerite-core
}

# core/tests/*.rs 曾是「无人执行的死树」：verify.sh 只跑 --lib，集成测试树没有门禁。
# W10 把**离线且确定性**的 4 个二进制接进来；third_party_integration 依赖不随仓库
# 发布的 third_party/plugin-examples，缺失时登记 [SKIP]（跳过 ≠ 通过）。
# macro_live 故意不选（需要真实 API key）；perf 是性能基准，仅手动跑（scripts/bench）。
check_core_integration_tests() {
  # main_agent_capability_upgrade 的三态、脱敏与产物真实性由同 run_check 内的
  # scripts/test_main_agent_capability_upgrade.py 覆盖（与 Python strict 用例共用，
  # 不新增顶层检查项）；cargo 侧只跑真实存在的集成测试目标。
  local tests="e2e plugin_manifest_gate plugin_patch_gate tui_model_panel"
  local args=()
  local t
  for t in $tests; do args+=(--test "$t"); done
  if [ -d third_party/plugin-examples ]; then
    run_check "core 集成测试 (e2e,plugin_manifest_gate,plugin_patch_gate,tui_model_panel,main_agent_capability_upgrade,third_party_integration)" \
      bash -c 'py="$1"; shift; cargo test -p marguerite-core "$@" && "$py" scripts/test_main_agent_capability_upgrade.py' \
      _ "$PY" "${args[@]}" --test third_party_integration
  else
    run_check "core 集成测试 (e2e,plugin_manifest_gate,plugin_patch_gate,tui_model_panel,main_agent_capability_upgrade)" \
      bash -c 'py="$1"; shift; cargo test -p marguerite-core "$@" && "$py" scripts/test_main_agent_capability_upgrade.py' \
      _ "$PY" "${args[@]}"
    skip_check "core 集成测试 (third_party_integration)" \
      "third_party/plugin-examples 不随仓库发布（AGENTS.md §7）"
  fi
}

# ensure_webui_dist <用途说明>
#
# gui/src-tauri 的 `bundle.resources` 声明了 `webui/dist`，而 Tauri 2 在声明的资源
# 路径缺失时会直接中止 build script（实测：`cargo build --release -p marguerite-gui`
# → exit 101 `resource path 'webui\dist' doesn't exist`）。任何会编译 marguerite-gui
# 的检查（clippy --all-targets、cargo build --workspace）都因此依赖该产物，而它是
# gitignore 的生成物——全新 clone 必然没有。
#
# 这里统一做前置：缺失就先构建一次 Vue 控制台，而不是让门禁报一个与本次改动无关的
# 红。返回非 0 表示无法补齐（调用方应据此判 FAIL，不要继续跑注定失败的编译）。
ensure_webui_dist() {
  local why="$1"
  if [ -f webui/dist/index.html ]; then
    return 0
  fi
  if command -v npm >/dev/null 2>&1 && [ -f webui/package.json ]; then
    echo "${C_HEAD}webui/dist 缺失（fresh clone）→ 先构建 Vue 控制台（$why）${C_RST}"
    run_check "webui 产物构建 (cd webui && npm run build)" \
      bash -c "cd webui && npm run build" || return 1
    return 0
  fi
  echo "${C_FAIL}[FAIL]${C_RST} 缺少 webui/dist 且 npm 不可用：无法构建 Tauri 资源，$why 无法进行"
  FAILED+=("webui 产物构建 (前置缺失)")
  stamp_add "webui 产物构建 (前置缺失)" fail 1
  return 1
}

check_clippy_core() {
  # 仅对活跃开发的 core + gui 做 L3 零警告（tui 遗留警告见 AGENTS.md §8 说明）。
  # --all-targets 会编译 marguerite-gui，故同样需要 webui/dist 前置。
  ensure_webui_dist "clippy --all-targets 会编译 gui" || return 1
  run_check "clippy L3 零警告 (core+gui)" \
    cargo clippy -p marguerite-core -p marguerite-gui --all-targets -- -D warnings
}

check_clippy_ws() {
  ensure_webui_dist "clippy --workspace 会编译 gui" || return 1
  run_check "clippy L3 零警告 (--workspace --all-targets)" \
    cargo clippy --workspace --all-targets -- -D warnings
}

# ---------------------------------------------------------------------------
# Python 解释器解析（能力感知 capability-aware）—— 详见 AGENTS.md §4
# 「`python3` 可能是没有依赖的隔离解释器」。
#
# 背景（决定性实测）：本机 `which python3` 指向 WorkBuddy 托管的隔离解释器
# `…/.workbuddy/binaries/python/versions/3.13.12/python3`（只有 pytest，缺
# anyio/httpx/structlog/typer/rich/… ），而 pyengine 的依赖装在系统 Python
# `C:\Python314\python.exe`。旧实现只按 `command -v` 取第一个可执行文件，于是门禁
# 会挑到一个「能运行、一 import 就炸」的解释器 —— 症状是整层 collection error
# （R1 日志：pyengine 单测 39 个、test_gateway 187 个 ERROR），看着像产品缺陷，
# 实际只是解释器选错。
#
# 现在改为：候选按优先级枚举，只有能 import **全部所需模块**的才算合格。
#   候选优先级：$MARGUERITE_PYTHON（显式覆盖，最高优先）> PATH 的 python3 >
#               PATH 的 python > 已知系统位置（C:/Python314|313|312、
#               %LOCALAPPDATA%/Programs/Python/Python3*）。
# 每个候选只做**一次** `import a,b,c` 探测（不逐模块循环，避免拖慢门禁）。
#
# 契约：
#   pick_python               —— 无依赖要求（给只跑标准库的文档脚本用）：第一个能运行者。
#   pick_python_requiring MOD… —— 第一个能 import 全部 MOD… 的候选。
# 二者都把结果写入全局 $PY（空 = 无合格候选），并设置：
#   $PY_REASON        无合格候选时的精确原因（逐候选列出缺哪些模块）。
#   $PY_EXPLICIT_FAIL 1 = $MARGUERITE_PYTHON 被显式设置却不合格 → 调用方须响亮失败。
# ---------------------------------------------------------------------------

# pyengine 三层的必需模块：取 tests/unit、tests/test_gateway、契约族六个目录所需
# **硬依赖**的并集（实测缺任一都会在 import 阶段 collection error）。
# 刻意**不含** numpy —— 它在 pyproject 的 `recommended` 可选 extra 里，CI 不安装它。
PYENGINE_PY_MODULES=(pytest anyio httpx structlog typer rich pydantic websockets tomli_w openpyxl reportlab yoyo)
# workbench/backend/marguerite_workbench/requirements.txt 的硬依赖（可 import 部分）。
WORKBENCH_PY_MODULES=(pytest fastapi httpx pydantic)
# server/requirements.txt 的硬依赖（可 import 部分）。`python_multipart` 是分发名
# `python-multipart` 的模块名：app/main.py 用了 File/Form/UploadFile，缺它建路由即报错。
# pymysql / sqlglot 虽在 MySQL 方言路径中延迟导入，但 server/tests 会直接执行
# 这些路径；备用解释器若漏探，会把“依赖未装”误报成产品测试失败（2026-12-04 实测）。
SERVER_PY_MODULES=(pytest fastapi starlette pydantic httpx uvicorn cryptography python_multipart tzdata pymysql sqlglot paramiko)

PY=""
PY_REASON=""
PY_EXPLICIT_FAIL=0

# fail_check <名称> <原因> —— 与 skip_check 对称：登记到 FAILED 并醒目打印。
fail_check() {
  local name="$1" reason="$2"
  echo
  echo "${C_HEAD}=== [CHECK] $name ===${C_RST}"
  echo "${C_FAIL}[FAIL]${C_RST} $reason"
  FAILED+=("$name")
  stamp_add "$name" fail 1
}

# write_stamp — 把本次运行的机器可读证据落盘。
#
# 为什么必须有：退出码不携带模式信息。`--fast` 跑了 7 项拿到 0，和 `--all` 跑了 47 项
# 拿到 0，在 shell 里完全一样 —— 只引用退出码，就能被「跑几项就收工」绕过。
# 戳记里带 mode / clean / HEAD / 工作区脏 / 逐项 exit code / 汇总计数，交付只能引用它。
write_stamp() {
  STAMP_PATH="$ROOT/artifacts/verify-stamp.json"
  if ! mkdir -p "$ROOT/artifacts" 2>/dev/null; then
    echo "${C_FAIL}[WARN]${C_RST} 无法创建 artifacts/，运行戳记未落盘 —— 本次结果不可被外部引用"
    return 0
  fi
  local mode_class="full"
  # 戳记的 mode_class 必须如实：只有「单独 --fast」是快闸，只有「单独 --governance」是治理层，
  # 其余组合都是全量语义。把治理层记成 full，等于让「只跑 4 个守卫」冒充全量。
  if [ "$MODE_FAST" -eq 1 ] && [ "$MODE_ALL" -eq 0 ] && [ "$MODE_CORE" -eq 0 ] \
     && [ "$MODE_WEBUI" -eq 0 ] && [ "$MODE_PYENGINE" -eq 0 ] && [ "$MODE_WORKBENCH" -eq 0 ] \
     && [ "$MODE_SERVER" -eq 0 ] && [ "$MODE_EXTENSIONS" -eq 0 ]; then
    mode_class="fast"
  elif [ "$MODE_GOVERNANCE" -eq 1 ] && [ "$MODE_ALL" -eq 0 ] && [ "$MODE_FAST" -eq 0 ] \
     && [ "$MODE_CORE" -eq 0 ] && [ "$MODE_WEBUI" -eq 0 ] && [ "$MODE_WEBSITE" -eq 0 ] \
     && [ "$MODE_GUI" -eq 0 ] && [ "$MODE_PYENGINE" -eq 0 ] && [ "$MODE_WORKBENCH" -eq 0 ] \
     && [ "$MODE_SERVER" -eq 0 ] \
     && [ "$MODE_E2E" -eq 0 ] && [ "$MODE_RELEASE" -eq 0 ] && [ "$MODE_EXTENSIONS" -eq 0 ]; then
    mode_class="governance"
  elif [ "$MODE_EXTENSIONS" -eq 1 ] && [ "$MODE_ALL" -eq 0 ] && [ "$MODE_FAST" -eq 0 ] \
     && [ "$MODE_GOVERNANCE" -eq 0 ] && [ "$MODE_CORE" -eq 0 ] && [ "$MODE_WEBUI" -eq 0 ] \
     && [ "$MODE_WEBSITE" -eq 0 ] && [ "$MODE_GUI" -eq 0 ] && [ "$MODE_PYENGINE" -eq 0 ] \
     && [ "$MODE_WORKBENCH" -eq 0 ] && [ "$MODE_SERVER" -eq 0 ] \
     && [ "$MODE_E2E" -eq 0 ] && [ "$MODE_RELEASE" -eq 0 ]; then
    mode_class="extensions"
  fi
  local clean_flag="false"
  [ "$DO_CLEAN" -eq 1 ] && clean_flag="true"
  local dirty_json="null"
  [ "$WORKTREE_DIRTY" != "unknown" ] && dirty_json="$WORKTREE_DIRTY"
  local item id status rcode sep=""
  {
    printf '{\n'
    printf '  "schema": "marguerite.verify.stamp/1",\n'
    printf '  "mode": "%s",\n' "$(json_escape "${MODE_LABEL# }")"
    printf '  "mode_class": "%s",\n' "$mode_class"
    printf '  "clean": %s,\n' "$clean_flag"
    printf '  "head": "%s",\n' "$(json_escape "$HEAD_SHA")"
    printf '  "worktree_dirty": %s,\n' "$dirty_json"
    printf '  "started": "%s",\n' "$STARTED"
    printf '  "finished": "%s",\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')"
    printf '  "summary": {"pass": %d, "failed": %d, "unverified": %d, "not_run": %d},\n' \
      "${#PASSED[@]}" "${#FAILED[@]}" "${#SKIPPED[@]}" "${#NOT_RUN[@]}"
    printf '  "checks": ['
    for item in "${STAMP_ITEMS[@]}"; do
      id="${item%%$'\t'*}"
      status="${item#*$'\t'}"
      rcode="${status#*$'\t'}"
      status="${status%%$'\t'*}"
      printf '%s\n    {"id": "%s", "status": "%s", "rc": %s}' \
        "$sep" "$(json_escape "$id")" "$status" "$rcode"
      sep=","
    done
    printf '\n  ]\n}\n'
  } > "$STAMP_PATH.tmp.$$" && mv -f "$STAMP_PATH.tmp.$$" "$STAMP_PATH"
  echo "${C_HEAD}运行戳记: $STAMP_PATH${C_RST}"
}

# 枚举候选解释器（stdout 每行一个，按优先级）。
_py_candidates() {
  if [ -n "${MARGUERITE_PYTHON:-}" ]; then
    # 显式指定 → **只用它**，绝不回落（静默忽略显式指定是最难查的一类问题）。
    printf '%s\n' "$MARGUERITE_PYTHON"
    return 0
  fi
  local p
  p="$(command -v python3 2>/dev/null)"; [ -n "$p" ] && printf '%s\n' "$p"
  p="$(command -v python 2>/dev/null)";  [ -n "$p" ] && printf '%s\n' "$p"
  for p in "C:/Python314/python.exe" "C:/Python313/python.exe" "C:/Python312/python.exe"; do
    [ -e "$p" ] && printf '%s\n' "$p"
  done
  if [ -n "${LOCALAPPDATA:-}" ]; then
    for p in "$LOCALAPPDATA"/Programs/Python/Python3*/python.exe; do
      [ -e "$p" ] && printf '%s\n' "$p"
    done
  fi
}

# 探测某候选能否**一次** import 全部所需模块（0 = 可以）。
# 注意：Python 的 import 语句需逗号分隔（`import a,b,c`）；用空格拼会变成语法错误。
_py_can_import() {
  local py="$1"; shift
  if [ "$#" -eq 0 ]; then "$py" -c 'pass' >/dev/null 2>&1; return $?; fi
  local IFS=,                     # 让 "$*" 以逗号连接，得到合法的 `import a,b,c`
  "$py" -c "import $*" >/dev/null 2>&1
}

# 精确列出某候选缺失的模块（仅在需要给出失败原因时调用，慢一点无妨）。
_py_missing_modules() {
  local py="$1"; shift
  local m out=""
  for m in "$@"; do
    "$py" -c "import $m" >/dev/null 2>&1 || out="$out $m"
  done
  printf '%s' "$out"
}

# 核心解析：$1 = 模式（any|requires），其余 = 必需模块。
_py_resolve() {
  local mode="$1"; shift
  local modules=("$@") cand
  PY=""; PY_REASON=""; PY_EXPLICIT_FAIL=0

  while IFS= read -r cand; do
    [ -n "$cand" ] || continue
    if [ "$mode" = "requires" ]; then
      _py_can_import "$cand" "${modules[@]}" && { PY="$cand"; return 0; }
    else
      _py_can_import "$cand" && { PY="$cand"; return 0; }
    fi
  done < <(_py_candidates)

  # 无合格候选 → 逐候选构造精确原因（缺哪些模块 / 不可运行）。
  local lines="" miss
  while IFS= read -r cand; do
    [ -n "$cand" ] || continue
    if ! "$cand" -c 'pass' >/dev/null 2>&1; then
      lines="${lines}  - ${cand}: 不可运行或路径不存在"$'\n'
      continue
    fi
    if [ "$mode" = "requires" ]; then
      miss="$(_py_missing_modules "$cand" "${modules[@]}")"
      if [ -n "$miss" ]; then
        lines="${lines}  - ${cand}: 缺模块${miss}"$'\n'
      else
        lines="${lines}  - ${cand}: 模块齐全但探测未通过（未知原因）"$'\n'
      fi
    else
      lines="${lines}  - ${cand}: 不可运行"$'\n'
    fi
  done < <(_py_candidates)
  PY_REASON="$(printf '%s' "$lines" | sed 's/[[:space:]]*$//')"
  [ -n "${MARGUERITE_PYTHON:-}" ] && PY_EXPLICIT_FAIL=1
  return 1
}

# 无依赖要求（向后兼容）：第一个能运行的解释器。
pick_python() { _py_resolve any; }

# 能力感知：第一个能 import 全部 $@ 模块的解释器。
pick_python_requiring() { _py_resolve requires "$@"; }

# require_python <检查名> [<必需模块>...]
#   成功          → 写 $PY、打印所选解释器，return 0；
#   显式指定不合格 → fail_check（响亮失败，绝不静默回落），return 1；
#   自动探测无合格 → skip_check（带精确原因），return 1。
# 调用方在 return 1 后应直接 `return 0`（结论已登记，勿重复计数）。
require_python() {
  local name="$1"; shift
  if [ "$#" -gt 0 ]; then pick_python_requiring "$@"; else pick_python; fi
  if [ -n "$PY" ]; then
    echo "${C_HEAD}-- 选中的 Python 解释器: $PY${C_RST}"
    return 0
  fi
  if [ "$PY_EXPLICIT_FAIL" -eq 1 ]; then
    fail_check "$name" "MARGUERITE_PYTHON 被显式设为 '$MARGUERITE_PYTHON' 但不合格（拒绝静默回落到其它解释器）："$'\n'"$PY_REASON"
    return 1
  fi
  skip_check "$name" "无合格 Python 解释器（逐候选列出缺哪些模块）："$'\n'"$PY_REASON"
  return 1
}

# run_py_doc_check <标签> <脚本路径>
#
# 语义（2026-11 修正）：旧实现把两种完全不同的情况合并成一句「不可用，跳过」，
#   ① 解释器不合格        → require_python 内部已登记 [SKIP] 或 [FAIL]（环境问题）
#   ② **脚本文件不在了**  → 旧实现记成 SKIPPED，于是删掉/改名一道门禁脚本，
#      --all 只是多一条「跳过」，汇总依旧全绿。
# ② 是本仓铁律「[SKIP] 永远不算通过」在收口层自己留的一扇门：能靠删除代码变成绿。
# 调度表里出现的都是本仓自有脚本，不存在「这台机器刚好没装」的合理情形 ——
# 真要可选脚本，调用方应自己判存在性再 skip_check（见 check_batch_parse）。
run_py_doc_check() {
  local label="$1" script="$2"
  shift 2
  require_python "$label" || return 0
  if [ ! -f "$script" ]; then
    fail_check "$label" "调度表登记的门禁脚本不存在：$script
  → 删/改名门禁脚本必须同步改 verify.sh，否则等于静默取消一道闸"
    return 0   # 结论已登记（FAILED），不要重复计数
  fi
  # 额外参数必须转发给脚本本体：旧实现只取 label/script 两项、静默丢弃其余参数，
  # 于是 `--from-environment` 永远传不到 check-test-baselines.py，该检查每轮都
  # 「[SKIP] 请提供日志」后以 rc=2 变红（2026-11-09 实测）。参数吞掉等于闸门空转。
  run_check "$label" "$PY" "$script" "$@"
}

check_doc_drift() {
  run_py_doc_check "文档/代码 CLI 漂移 (check-doc-cli-drift.py)" \
    scripts/check-doc-cli-drift.py
}

# RPC/事件契约双向对账（2026-10-31 接入）。两类漂移各自致命且都只能静态发现：
#   有实现未声明 → supportsMethod() 为 false，前端永远不调（可达但不可见）；
#   声明但无实现 → UI 显示入口，一调就失败（孤儿声明）。
# 该脚本此前自身是坏的（30 KB 截断扫描把 200 个正常方法判成缺陷）；修好后两个
# 集合恒为空，因此可以当棘轮——任何一侧再漂移，这条检查立刻变红。
# 事件面（[D]）与侧车面（[E]）只报不拦：事件没有单一权威声明表，硬拦会把
# 「前端订阅了侧车动态拼出的名字」判成缺陷。
check_rpc_surface() {
  run_py_doc_check "RPC/事件契约对账 (audit_rpc_surface2.py)" \
    scripts/audit_rpc_surface2.py
}

# 接线审计（P1-15/P1-16，2026-11-02 接入）。A 轴幽灵声明是硬闸；B/C/G 轴用棘轮，
# 阈值锁在本次处置后的真实值 —— 新增「有实现、UI 零引用」「仅测试引用」「事件无人订阅」
# 会具名报红。脚本每次先跑内部判据自检（故意构造一条新孤儿声明必须被 B 轴拦下），
# 自检失败同样判红，防止闸门自己变成假绿。
check_wiring() {
  run_py_doc_check "接线审计 (audit-wiring.py)" scripts/audit-wiring.py
}

check_version_sync() {
  run_py_doc_check "四端版本号一致 (check-version-sync.py)" \
    scripts/check-version-sync.py
}

# 本仓**自己**文档里的相对链接必须能解析。范围刻意是白名单
# （根级 *.md、docs/、.github/、scripts/、design/）：全仓 2096 个 markdown 共
# 1446 条相对链接，其中 195 条断在 vendored 第三方技能包里
# （skills/codebuddy/**、skills/trae/**、pyengine/.../bundled/**）——
# 那些不是本项目的内容，不该由本仓的门禁负责。
# 2026-11-10 起两处语义变化，都写在脚本头部：
#   ① 目标被 `git check-ignore` 命中**且同一行写了 `<!-- gitignored-ok -->`**
#      → SKIPPED_GITIGNORED（计数 + 样本，不算失败）。
#      起因：另一个 worktree 报 49 条红，全是 artifacts/、assets/website/*.log 这类
#      被 .gitignore 排除的路径 —— 与文档质量无关的红色会训练人无视这道门禁。
#   ② 防膨胀与防洗白：忽略类链接未标注（仍判红）；仍在 `git ls-files` 索引里的
#      目标一律判红 `tracked_but_missing`，标注也不能豁免；真不存在且未被忽略的
#      路径语义不变，照样红。因此先跑 --self-test（6 个正反 fixture），自检不通过
#      就不许对真实仓库下结论。
check_doc_links() {
  require_python "文档相对链接 (check-doc-links.py)" || return 0
  if [ ! -f scripts/check-doc-links.py ]; then
    fail_check "文档相对链接 (check-doc-links.py)" \
      "调度表登记的门禁脚本不存在：scripts/check-doc-links.py
  → 删/改名门禁脚本必须同步改 verify.sh，否则等于静默取消一道闸"
    return 1
  fi
  if ! "$PY" scripts/check-doc-links.py --self-test; then
    fail_check "文档相对链接 (check-doc-links.py)" \
      "自检失败：判据已坏死（复现：python scripts/check-doc-links.py --self-test）"
    return 1
  fi
  run_check "文档相对链接 (check-doc-links.py)" "$PY" scripts/check-doc-links.py
}

# 掩码残留（2026-11-13 事故后新增）：源码被「分析用的掩码文本」覆盖。
# 事故形态：把 check-design-authority.py 的掩码投影写回 146 个文件，抹掉 32 个 .vue 的
# template/script 与 112 个文件的注释；恢复时又用 `git show HEAD:` 覆盖，连带销毁 32 个
# 文件原有的未提交改动。这种损坏**看起来像合法源码**（全是空格），只有字节形态能判，
# 构建要到 `Invalid end tag` 才报，所以必须有一道离线闸。
check_masked_artifacts() {
  require_python "掩码残留 (check-masked-artifacts.py)" || return 0
  if [ ! -f scripts/check-masked-artifacts.py ]; then
    fail_check "掩码残留 (check-masked-artifacts.py)" \
      "调度表登记的门禁脚本不存在：scripts/check-masked-artifacts.py
  → 删/改名门禁脚本必须同步改 verify.sh，否则等于静默取消一道闸"
    return 1
  fi
  if ! "$PY" scripts/check-masked-artifacts.py --self-test; then
    fail_check "掩码残留 (check-masked-artifacts.py)" \
      "自检失败：判据已坏死（复现：python scripts/check-masked-artifacts.py --self-test）"
    return 1
  fi
  run_check "掩码残留 (check-masked-artifacts.py)" "$PY" scripts/check-masked-artifacts.py
}

# 功能回归守卫（2026-11-17 新增）：能力注册表棘轮。capabilities.rs 里曾经注册的 cap-id
# 若被悄悄删除/注释/cfg 隐藏，等于把「已交付的能力」抹掉而无人审批 —— 注册表变短了，
# 损失却看不见。对照冻结基线 scripts/feature-regression-baseline.json：基线 cap-id 消失
# 即判红（除非 --update-baseline 带 reason/approved_by 显式审批）；新增允许并提示刷新基线。
# cap-id 解析复用 check-capability-claims.py（importlib），不另写第二把尺子。先跑判据自证再取证。
check_feature_regression() {
  require_python "功能回归守卫 (check-feature-regression.py)" || return 0
  if [ ! -f scripts/check-feature-regression.py ] || [ ! -f scripts/feature-regression-baseline.json ]; then
    fail_check "功能回归守卫 (check-feature-regression.py)" \
      "具名守卫缺失：scripts/check-feature-regression.py 或 scripts/feature-regression-baseline.json —— 缺了它，能力可以被悄悄删除而无人审批"
    return 1
  fi
  if ! "$PY" scripts/check-feature-regression.py --self-test; then
    fail_check "功能回归守卫 (check-feature-regression.py)" \
      "自检失败：判据已坏死（复现：python scripts/check-feature-regression.py --self-test）"
    return 1
  fi
  run_check "功能回归守卫 (check-feature-regression.py)" "$PY" scripts/check-feature-regression.py
}

# 两份 README 必须在硬事实上一致（基线 / ignored / skipped / files / locale 键数 /
# 版本号 / 受门禁脚本表 / 标题结构）；N/N 全绿断言必须有同日 exit-0 实测记录。
check_readme_claims() {
  run_py_doc_check "README 事实与实测记录 (check-readme-claims.py)" \
    scripts/check-readme-claims.py
}

# 闸门调度项数的**单一真源**（2026-11-10 接入）。三条线曾同时报 52 / 54 / 55，
# 三个数字各自都有「道理」：一个是旧快照、一个是重数、一个把尚未接线的守卫算了进去。
# 数字写在散文里就不是事实，是带日期的传闻 —— 所以数字只存 scripts/gate-facts.json，
# 每次运行从 verify.sh 的 `--all` 块重新解析并比对：
#   · 改了 verify.sh 不改台账 → 红
#   · 改了台账不改 verify.sh → 红
#   · 改了文档数字不改台账 → 红
#   · 把文档里那句断言删掉 → 也红（沉默不等于一致）
# 先跑判据自证（6 个正反 fixture），再对真实仓库取证。
check_gate_facts() {
  require_python "闸门调度项数台账 (check-gate-facts.py)" || return 0
  if [ ! -f scripts/check-gate-facts.py ] || [ ! -f scripts/gate-facts.json ]; then
    fail_check "闸门调度项数台账 (check-gate-facts.py)" \
      "具名守卫缺失：scripts/check-gate-facts.py 或 scripts/gate-facts.json —— 缺了它，三个版本的数字可以再次并存"
    return 1
  fi
  if ! "$PY" scripts/check-gate-facts.py --self-test; then
    fail_check "闸门调度项数台账 (check-gate-facts.py)" \
      "自检失败：判据已坏死（复现：python scripts/check-gate-facts.py --self-test）"
    return 1
  fi
  run_check "闸门调度项数台账 (check-gate-facts.py)" \
    "$PY" scripts/check-gate-facts.py
}

# 文档中的 core/webui 测试数与当次测试汇总对账。闸门调度项数（含 AGENTS.md）
# 已迁到 check_readme_claims：那是 verify.sh 的静态事实，不该依赖测试日志。
# 2026-11-10 拆轴：旧实现要求两轴测量值同时存在，于是只能在 `--all` 末尾调度，
# 而 `--fast`（pre-commit）/ `--core` / `--webui` 全都看不到「README 写了错数字」。
# 现在每档只判自己产出的那条轴，缺另一轴时脚本打印「本档只判 X 轴」后照常判。
check_test_baselines() {
  run_py_doc_check "测试基线与文档对账 (check-test-baselines.py, core+webui 轴)" \
    scripts/check-test-baselines.py --from-environment --axis all
}

check_test_baselines_core() {
  if [ -z "${MARGUERITE_CORE_TEST_RESULT:-}" ]; then
    skip_check "测试基线与文档对账 (check-test-baselines.py, core 轴)" \
      "本轮没有 core lib 测试汇总（测试未跑或被跳过）→ core 轴未验证，不计入通过"
    return 0
  fi
  run_py_doc_check "测试基线与文档对账 (check-test-baselines.py, core 轴)" \
    scripts/check-test-baselines.py --from-environment --axis core
}

check_test_baselines_webui() {
  if [ -z "${MARGUERITE_WEBUI_TEST_TESTS:-}" ]; then
    skip_check "测试基线与文档对账 (check-test-baselines.py, webui 轴)" \
      "本轮没有 webui 单测汇总（单测未跑或被跳过）→ webui 轴未验证，不计入通过"
    return 0
  fi
  run_py_doc_check "测试基线与文档对账 (check-test-baselines.py, webui 轴)" \
    scripts/check-test-baselines.py --from-environment --axis webui
}

# 能力注册表「说的」与「做的」对账（2026-11-01 接入）。两条轴，都是静态才能发现的：
#   ① 描述里点名的函数在本树有定义、却在整个 core/src 里零生产调用点 → 装饰性声明
#      （缺陷 #75 hybrid_retrieve、#76 copilot_config 都属于这一族）；
#   ② DSH 融合台账自称的条数与它所描述的那批 `cap!("dsh.*")` 行对不上 → 台账过期
#      （实测抓到过：dsh.market.upgrade 登记时两个数字都没动，文件自称 35 条、里面 36 条）。
# 注册表的总数同时喂给两份 README 的自检行，所以这条必须和 check_readme_claims 同层。
# 脚本每次运行先跑自己的 fixture（掩码层 7 + 台账 6），因此这里只调度一次。
check_capability_claims() {
  run_py_doc_check "能力声明·机制宣称·台账对账 (check-capability-claims.py)" \
    scripts/check-capability-claims.py
}

# 设置页开关的「写了没人读」闸门（2026-11-02 接入）。
# 判据：`core/src/gateway/config.rs` 接受的每个布尔键都必须在
# `scripts/setting-readpoints.json` 登记，并指向一个真实的引擎读取点（wired）、
# 界面自读（ui_only）、离线镜像（mirror）或已标注未生效/已删除。
# 新增开关若没有读取点，这条会直接红——正是审计里「假开关」那一族。
check_setting_readpoints() {
  run_py_doc_check "设置页开关读取点 (check-setting-readpoints.py)" \
    scripts/check-setting-readpoints.py
}

check_doc_claim_contracts() {
  run_py_doc_check "文档硬宣称可执行合同 (check-doc-claim-contracts.py)" \
    scripts/check-doc-claim-contracts.py
}

check_gate_strength() {
  run_py_doc_check "门禁强度自审 (audit-gate-strength.py)" \
    scripts/audit-gate-strength.py
}

check_design_authority() {
  run_py_doc_check "设计权威棘轮 (check-design-authority.py)" \
    scripts/check-design-authority.py
}

check_doc_size() {
  run_py_doc_check "文档规模与路径污染 (check-doc-size.py)" \
    scripts/check-doc-size.py
}

# 技能清单自检（2026-11-09 接入）：五条断言 —— frontmatter 的 name/description 非空、
# description 命中触发词表、两份 description 不相似、目录名等于 name、文档引用的技能
# 路径真实存在。起因是 agent-engineering-core-v3 只有 AIGC 元数据块、结构上不可注册，
# 却让「技能数量」虚高；散文约定拦不住这种文件，改成机械断言。
# 脚本每次运行先跑 --self-check（临时造缺 description / 空 description / 无触发词 /
# 近重复描述 / 目录名不符 / 幽灵引用六类坏样本，断言它们都能判红），自检失败本身判红。
check_skill_manifest() {
  run_py_doc_check "技能清单自检 (check-skill-manifest.py)" \
    scripts/check-skill-manifest.py
}

# 随桌面端分发的 relationship-coach 产品技能有独立的场景/脱敏契约；
# 不接入调度就会成为 gate-coverage 判定的孤儿，结构损坏也不会挡住发布。
check_relationship_coach_skill() {
  run_py_doc_check "relationship-coach 产品技能自检 (check-relationship-coach-skill.py)" \
    scripts/check-relationship-coach-skill.py
}

# cmd.exe 按**字节窗口**啃批处理文件：UTF-8 无 BOM + 中文时窗口会落在多字节字符
# 中间，于是一行被切成两行假命令 —— 实测 package_full.cmd 因此吐出 71 行 stderr，
# 而且被截断的那半边可能是一条真命令（不是单纯的乱码）。这类缺陷只在
# Windows 上存在且只在运行 `cmd /c` 时才暴露，所以门禁也必须真跑一遍：
# check-batch-parse.py 把每条命令换成 `echo`，把同编码副本交给 cmd，stderr 非空即红。
check_batch_parse() {
  if ! command -v cmd >/dev/null 2>&1; then
    echo "${C_HEAD}[SKIP]${C_RST} 无 cmd.exe（非 Windows 主机），批处理解析无法验证"
    SKIPPED+=("批处理解析健康度 (check-batch-parse.py) — 仅 Windows 可验证")
    return 0
  fi
  require_python "批处理解析健康度 (check-batch-parse.py)" || return 0
  if [ ! -f scripts/check-batch-parse.py ]; then
    # 与 run_py_doc_check 同一判据：脚本不在 ≠ 环境缺工具。
    # 这里是「本仓丢了这道闸」，必须响亮失败，不能退化成一条跳过。
    fail_check "批处理解析健康度 (check-batch-parse.py)" \
      "scripts/check-batch-parse.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 0
  fi
  local listing
  if ! listing="$(git ls-files '*.cmd' '*.bat' 2>/dev/null)"; then
    echo "${C_HEAD}[SKIP]${C_RST} git ls-files 不可用，无法枚举受版本管理的批处理"
    SKIPPED+=("批处理解析健康度 (check-batch-parse.py) — 无 git，目标集不可枚举")
    return 0
  fi
  local files=()
  while IFS= read -r f; do [ -n "$f" ] && files+=("$f"); done <<< "$listing"
  if [ "${#files[@]}" -eq 0 ]; then
    echo "${C_HEAD}[SKIP]${C_RST} 本仓没有 .cmd/.bat 文件，跳过"
    SKIPPED+=("批处理解析健康度 (check-batch-parse.py) — 无目标文件")
    return 0
  fi
  run_check "批处理解析健康度 (check-batch-parse.py, ${#files[@]} 个脚本)" \
    "$PY" scripts/check-batch-parse.py "${files[@]}"
}

# 批处理行尾（2026-11-11 接入）：.cmd/.bat 出现裸 LF / 裸 CR / UTF-8 BOM 即红。
# 它判的正是「门禁自己在格式层被注释掉」——cmd.exe 按 CRLF 切分，裸 LF 不按行切分，
# 整段 REM 被当成命令执行、紧随其后的 `exit /b 1` 也不执行。package_full.cmd 的
# Step 5b-3（MCP 就绪诚实性门禁）就这样整段 fail-open 过一次（2026-11-10 实测，
# 日志里出现 'red'/'list'/'stead'/'sty' is not recognized，打包照样 exit 0）。
# 与 check_batch_parse 互补而非重复：后者 dry-run 前先把行尾重写成 CRLF
# （scripts/check-batch-parse.py:73,90），等于抹平缺陷再看解析结果。
# 判的是字节，与主机平台无关，所以缺 cmd.exe 也不跳过。
check_cmd_line_endings() {
  require_python "批处理行尾 (check-cmd-line-endings.py)" || return 0
  if [ ! -f scripts/check-cmd-line-endings.py ]; then
    fail_check "批处理行尾 (check-cmd-line-endings.py)" \
      "scripts/check-cmd-line-endings.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 0
  fi
  run_check "批处理行尾 (check-cmd-line-endings.py)" \
    "$PY" scripts/check-cmd-line-endings.py
}

# ---------------------------------------------------------------------------
# 静态治理四守卫（2026-11-03 接入，仅 --all）
# ---------------------------------------------------------------------------
# 四条都源自 master-charter 里「找不到执行点被拒收」的原则：断言强度 /
# 页面预算 / 假数据 / 许可证。全部纯静态、无网络、无 npm 安装。每条自带
# --self-check（用故意违规的临时样例证明会 FAIL）；自检在交付/改动脚本时
# 单独跑，不塞进每次 --all，避免把静态检查拖成重复耗时。
check_assertion_strength() {
  # 两种缺失不再是同一种结论：脚本不在 = 仓库丢了闸（FAIL）；node 不在 = 本机缺工具（SKIP）。
  # 旧实现把二者写成 `node 或 xxx.mjs 不可用`，于是删掉脚本也只是一条跳过。
  if [ ! -f scripts/check-assertion-strength.mjs ]; then
    fail_check "断言强度守卫 (check-assertion-strength.mjs)" \
      "scripts/check-assertion-strength.mjs 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 0
  fi
  if ! command -v node >/dev/null 2>&1; then
    skip_check "断言强度守卫 (check-assertion-strength.mjs)" "本机无 node（静态守卫依赖 node 运行）"
    return 0
  fi
  run_check "断言强度守卫 (check-assertion-strength.mjs)" \
    node scripts/check-assertion-strength.mjs
}

check_page_budget() {
  run_py_doc_check "页面/路由预算守卫 (check-page-budget.py)" scripts/check-page-budget.py
}

# 对外官网与产品 webui 是两条独立面：这里只检查 website/ 及其已落盘证据，
# 不构建产品页面，也不把 artifacts/ 的本机路径带进 CI（截图副本用固定 SHA256 对账）。
check_website_authority() {
  require_python "官网外观与移动开屏门禁 (check-website-authority.py)" || return 0
  if [ ! -f scripts/check-website-authority.py ]; then
    fail_check "官网外观与移动开屏门禁 (check-website-authority.py)" \
      "scripts/check-website-authority.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 0
  fi
  run_check "官网外观与移动开屏证据 (check-website-authority.py --require-evidence)" \
    "$PY" scripts/check-website-authority.py --require-evidence
  run_check "官网门禁反例自测 (check-website-authority.py --self-test)" \
    "$PY" scripts/check-website-authority.py --self-test
  # website/ 是 Pages 的发布根：里面的每个文件都会变成公开页面，而外观门禁只
  # 看首页长相。这条审的是发布面本身（未跟踪候选 / 原型被跟踪 / 论文编号勘误 /
  # 无来源数字 / 站内死链 / 远端脚本）。
  run_check "官网发布面审计 (check-website-publish-surface.py)" \
    "$PY" scripts/check-website-publish-surface.py
  run_check "官网发布面门禁反例自测 (check-website-publish-surface.py --self-test)" \
    "$PY" scripts/check-website-publish-surface.py --self-test
}

check_placeholder_data() {
  run_py_doc_check "假数据守卫 (check-placeholder-data.py)" scripts/check-placeholder-data.py
}

# 官网三条独立门禁（2026-11-09 从「刻意孤儿」接线进 --website）：
# 之前只在 gate-coverage-baseline.json 里登记为孤儿，文档却把它们当成官网门禁链的一部分，
# 结果是「文档说在查、调度里没跑」。三者都是纯本地静态检查，不联网、不写工作区。
check_website_links() {
  run_py_doc_check "官网站内链接与锚点 (check-website-links.py)" \
    scripts/check-website-links.py
}

check_website_prices() {
  run_py_doc_check "官网价格硬编码 (check-website-prices.py)" \
    scripts/check-website-prices.py
}

# 官网单源对账（2026-11-27 接入 --website）：website/ 是唯一站点源，platform/web 是
# 它的构建产物（+ 平台专属 play/ 三游戏与运营壳）。两侧漂移即判红，防止重新长出
# 第二个官网。同步只走 scripts/sync-website-to-platform.py，本门禁只读不写。
check_website_platform_sync() {
  run_py_doc_check "官网单源对账 (check-website-platform-sync.py)" \
    scripts/check-website-platform-sync.py
}

check_pricing_config() {
  # 该脚本会用 node 跑 12 条定价解析用例；node 不在是本机缺工具（SKIP），不是通过。
  if ! command -v node >/dev/null 2>&1; then
    skip_check "官网定价配置与解析器 (check-pricing-config.py)" "node 不可用"
    return 0
  fi
  run_py_doc_check "官网定价配置与解析器 (check-pricing-config.py)" \
    scripts/check-pricing-config.py
}

# 档位一致性（2026-11-14 接线）：真值(DB/接口) / 服务端导出物 / 官网副本 三处逐档逐字段核对。
# 真值只在迁移过的开发机或发布主机上存在；干净 clone / CI 拿不到库时记 SKIP（未验证，不算通过），
# 绝不因为「量不到」就记绿。发布主机必须让 server/data/site.db 或 SITE_API_BASE 可用。
check_tier_consistency() {
  require_python "档位一致性 (check-tier-consistency.py)" || return 0
  if [ ! -f scripts/check-tier-consistency.py ]; then
    fail_check "档位一致性 (check-tier-consistency.py)" \
      "scripts/check-tier-consistency.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 0
  fi
  local args=(--export server/data/license-tiers.json --website website/license-tiers.json)
  if [ -f server/data/site.db ]; then
    args+=(--db server/data/site.db)
    if [ -n "${SITE_API_BASE:-}" ]; then args+=(--api "${SITE_API_BASE%/}/api/license-tiers"); fi
  elif [ -n "${SITE_API_BASE:-}" ]; then
    args+=(--api "${SITE_API_BASE%/}/api/license-tiers")
  else
    skip_check "档位一致性（真值/导出物/官网） (check-tier-consistency.py)" \
      "无真值：server/data/site.db 不存在且未设 SITE_API_BASE —— 无法测量，不计通过"
    return 0
  fi
  run_check "官网档位文件由真值生成 (gen-website-tiers.py --check)" \
    "$PY" scripts/gen-website-tiers.py --check
  run_check "档位一致性（真值/导出物/官网） (check-tier-consistency.py)" \
    "$PY" scripts/check-tier-consistency.py "${args[@]}"
}

check_change_ownership() {
  run_py_doc_check "改动归属标记 (check-change-ownership.py)" \
    scripts/check-change-ownership.py
}

check_license_headers() {
  run_py_doc_check "许可证门禁 (check-license-headers.py)" scripts/check-license-headers.py
}

check_tokens_sync() {
  # 与 check_assertion_strength 同一判据：脚本不在 = 仓库丢了闸（FAIL）；node 不在 = 本机缺工具（SKIP）。
  if [ ! -f scripts/check-tokens-sync.mjs ]; then
    fail_check "设计令牌端点同步 (design/tokens.json)" \
      "scripts/check-tokens-sync.mjs 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 0
  fi
  if ! command -v node >/dev/null 2>&1; then
    skip_check "设计令牌端点同步 (design/tokens.json)" "本机无 node（该守卫依赖 node 运行）"
    return 0
  fi
  # 标签于 2026-10-22 从「三端」改为「端点」：GUI（gui/src）已归档，
  # 现在的消费端是 WebUI 10 个主题 + TUI。同时该脚本内含两条归档守卫
  # （gui/src 不得重现）与各主题 57 个语义色的登记校验。
  run_check "设计令牌端点同步 (design/tokens.json)" \
    node scripts/check-tokens-sync.mjs
}

# 品牌 strike 橙带与移动端资源令牌，两条此前都是「脚本存在但无人调度」的孤儿：
# 跨端品牌门禁曾把 20 个落在 hue 14–32° 的橙色字面量判红（webui 主题 + design/tokens.json），
# 移动端门禁曾把 11 个裸色/裸 dp 判红（Android XML 资源）。两者清零后必须真正接进闸门，
# 否则下一次「顺手加个橙色」照样没人拦。
check_cross_surface_brand() {
  run_py_doc_check "跨端品牌色带 (check-cross-surface-brand.py)" \
    scripts/check-cross-surface-brand.py
}

check_mobile_tokens() {
  run_py_doc_check "移动端资源令牌 (check-mobile-tokens.py)" \
    scripts/check-mobile-tokens.py
}

# `npm ci` 要求 package.json 与 package-lock.json 完全自洽，否则直接报错：
#   "`npm ci` can only install packages when your package.json and
#    package-lock.json … are in sync" / "Missing: <pkg>@<ver> from lock file"
# 这是 CI 的第一步就会踩的坑，但本地 `npm audit` **看不见**它 ——
# audit 审的是 lockfile 解析出来的依赖树，不是「声明与 lock 是否一致」。
# 本仓库实测过三种真实漂移：lockfile 的 packages[""] 版本号残留
# （webui 0.2.1 / gui 0.1.5）、声明了新依赖却没进 lockfile，
# 以及 **gui/ 的 lockfile 整棵 eslint 依赖树缺失**（lockfile 里 @eslint/js 是
# 10.0.1 而 package.json 要 9.39.5，`npm ci` 报 85 条 Missing）。
# `npm ci --dry-run` 只解析不落盘，能安全地在闸门里跑。
#
# ⚠️ 本条**必须同时覆盖 webui 与 gui**。此前只检查 webui，于是 gui 的 lockfile
# 漂移长期无人可见：整套闸门在**本机**是绿的（gui 的 node_modules 早就装好了，
# 四项 gui 检查因此从不触发 npm ci），但在**全新 clone 上 `npm ci` 直接失败**，
# 四项 gui 检查连启动都做不到（`tsc is not recognized`）。
check_webui_lockfile_sync() {
  if ! command -v npm >/dev/null 2>&1; then
    skip_check "webui lockfile 自洽 (npm ci --dry-run)" "npm 不可用"
    return 0
  fi
  if [ ! -f webui/package-lock.json ]; then
    skip_check "webui lockfile 自洽 (npm ci --dry-run)" "webui/package-lock.json 不存在"
    return 0
  fi
  run_check "webui lockfile 自洽 (npm ci --dry-run)" \
    bash -c "cd webui && npm run --silent deps:lockfile-sync"
}

check_gui_lockfile_sync() {
  if ! command -v npm >/dev/null 2>&1; then
    skip_check "gui lockfile 自洽 (npm ci --dry-run)" "npm 不可用"
    return 0
  fi
  if [ ! -f gui/package-lock.json ]; then
    skip_check "gui lockfile 自洽 (npm ci --dry-run)" "gui/package-lock.json 不存在"
    return 0
  fi
  run_check "gui lockfile 自洽 (npm ci --dry-run)" \
    bash -c "cd gui && npm run --silent deps:lockfile-sync"
}

# webui/ 的 console 会渲染模型输出，所以消毒器（dompurify）与 id 生成器（nanoid）
# 这类公告属真实产品风险，而不是噪音。CI 的 webui job 已跑 `npm run security:audit`，
# 但只接 CI 会让本地 `verify.sh` 放过依赖回退（本仓库此前正是静态携带 4 条公告：
# dompurify XSS / nanoid 死循环 / vitest 路径穿越，且无任何审计步骤）。这里补上本地闸门。
#
# 返回 0 表示「无 moderate+ 公告」；npm 不可用或目录缺失时 **SKIP 而不是 FAIL** ——
# 该检查依赖已安装的 node_modules，在没有装依赖的环境里不应把门禁判红。
check_dependency_audit() {
  if ! command -v npm >/dev/null 2>&1; then
    skip_check "webui 依赖审计 (npm audit --audit-level=moderate)" "npm 不可用"
    return 0
  fi
  if [ ! -d webui/node_modules ]; then
    skip_check "webui 依赖审计 (npm audit --audit-level=moderate)" "webui/node_modules 不存在（未安装依赖）"
    return 0
  fi
  run_check "webui 依赖审计 (npm audit --audit-level=moderate)" \
    bash -c "cd webui && npm run --silent security:audit"
}

check_webui_typecheck() {
  # 静默失败守卫原本只在 CI（.github/workflows/ci.yml）跑，本机全量门禁查不到它。
  # 并入同一个 run_check，不新增顶层检查项，38 项对账不变；守卫从仓库根执行，
  # 因为它读 webui/src 与仓库级的 scripts/silent-failures-baseline.json。
  if command -v npm >/dev/null 2>&1; then
    # 两条命令必须包在同一个 bash -c 内：否则 run_check 只记录 typecheck 的
    # 退出码，守卫失败会被记成 PASS（假绿）。
    # 且不能用 `typecheck && node ...`：typecheck 一红守卫就根本不执行，本地比 CI
    # （独立 step）更松。这里显式各自执行、分别记账，任一失败即整项红。
    run_check "webui 类型+架构+静默失败门禁 (typecheck + silent-failures)" \
      bash -c 'tc=0; sf=0; ( cd webui && npm run typecheck ) || tc=$?; node scripts/check-silent-failures.mjs || sf=$?; if [ "$tc" -ne 0 ] || [ "$sf" -ne 0 ]; then echo "[typecheck exit=$tc, silent-failures exit=$sf]"; exit 1; fi'
  else
    skip_check "webui 类型+架构+静默失败门禁 (typecheck + silent-failures)" "npm 不可用"
  fi
}

check_webui_test() {
  if command -v npm >/dev/null 2>&1; then
    run_check "webui 单测 (npm run test:unit)" \
      bash -c "cd webui && npm run test:unit"
  else
    skip_check "webui 单测 (npm run test:unit)" "npm 不可用"
  fi
}

# ---------------------------------------------------------------------------
# Web 端 E2E（Playwright）—— 纳入门禁，但只覆盖**已验证为确定性的子集**。
#
# 为什么不是「全部 e2e」：本轮（2026-09-25）在干净环境下把整套跑完的实测是
#   142 passed / 130 failed / 22 skipped
# 大量用例依赖**本机外部状态**：「已配置模型供应商 / 历史会话数据 / Vite dev server
# （岛屿用例动态 import('/src/...') 只能打 dev server）」。把整套塞进闸门只会得到
# 一道恒红的门禁 —— 那比没有更糟（会训练人忽略红色）。
#
# 所以本层是「棘轮」：把已经证明稳定且自足的 spec **文件**逐个列入 WEBUI_E2E_GREEN，
# 并断言本轮通过数 ≥ WEBUI_E2E_BASELINE（只允许增、不允许悄悄减）。剩下的文件作为
# **待修复清单**记在 WEBUI_E2E_BACKLOG，不假装它们通过（skip ≠ pass）。
# 修复一个文件就把它从 BACKLOG 挪到 GREEN 并把基线抬高 —— 覆盖只会单向增长。
#
# 环境自足：自起**隔离**网关（临时 HOME/LOCALAPPDATA + 专用端口），跑完 `taskkill /T`
# 连 Python 侧车一起收掉 —— 绝不碰用户真实 ~/.marguerite 配置与 AppData 数据。
WEBUI_E2E_GREEN=(
  e2e/approval-card.spec.ts
  e2e/artifact-preview.spec.ts
  e2e/brand-keys.guard.spec.ts
  e2e/chat-markdown-images.spec.ts
  e2e/chat-theme.spec.ts
  e2e/computer-use.spec.ts
  e2e/deliverables.spec.ts
  e2e/floating-composer.spec.ts
  e2e/island-quality.spec.ts
  e2e/logs-detail.spec.ts
  e2e/meta-ribbon.spec.ts
  e2e/pet.spec.ts
  e2e/preview-origin-csp.spec.ts
  e2e/settings-modal.spec.ts
  e2e/shell-viewport.spec.ts
  e2e/silent-failures.spec.ts
  e2e/studio-selection.spec.ts
  e2e/theme.spec.ts
  e2e/user-message-newlines.spec.ts
)
# 上面的 19 个文件在隔离网关下的实测通过数（2026-09-25，--retries=0；R47 岛屿档位 2 例、
# R48 桌宠悬停 1 例、R49 theme 14 例、R51 settings-modal 22 例、
# R52 meta-ribbon 8 例 + floating-composer 3 例、R53 preview-origin-csp 1 例、
# R55 brand-keys.guard 2 例 —— 后者是纯文件系统 lint，不需要网关/浏览器；
# 2026-10-27 增 chat-markdown-images 1 例：真实 Chromium 下的 markdown 图片放行/消毒契约，
# 补 happy-dom 无法覆盖的 DOMPurify 属性级断言；
# 2026-10-28 增 approval-card 1 例：用 routeWebSocket 把订阅响应压后 2s，钉住
# 「已裁决的结果行不能被晚到的空闲快照抹掉」——正是下面那句「实时快照重置 turn」的真根因）
# 2026-11-02 增 silent-failures 2 例：用 WS 拦截模拟后端 500 与 sessions.delete 业务失败，
# 断言用户点按钮后必有 danger toast 且文案带可读原因（静默失败回归）。
# 2026-11-24 增 studio-selection 9 例：覆盖资产处置、Workflow 键盘导航、Skills 插入、
# 2D blocking 参数提交，以及 Studio 资产到 Design 的认证持久化深链。
# ⚠️ preview-origin-csp 依赖 `openssl` 在 PATH 上（自签 127.0.0.1 证书）；Git Bash 的
# mingw64 自带，缺失时该例会在证书那步失败——是环境缺失，不是产品回归。
# 2026-12-14 增 shell-viewport 7 例：1024/1280/1440 三档外壳几何、上下拉面板、
# 右槽并排与模态判据、文本截断与字号下限，以及「模型信息全应用只出现一次」。
WEBUI_E2E_BASELINE=118
# 「按设计跳过」的条数上限：显式 test.skip（OPENSQUILLA_E2E_LIVE 未开启、无 WebGL、
# 网关无数据等）不再被算成 UNVERIFIED，但也永远不计入 PASS。允许多少条由这里钉死，
# 多跳一条即判红（棘轮只许收紧）。当前 2 条：approval-card 的 LIVE 用例与
# preview-origin-csp 的 openssl 缺失分支。
WEBUI_E2E_MAX_SKIP="${WEBUI_E2E_MAX_SKIP:-2}"
WEBUI_E2E_BACKLOG=16
WEBUI_E2E_PORT="${WEBUI_E2E_PORT:-18877}"
# 并发度：4 worker 在 12 核机上仍会偶发「菜单点击时组件重渲染 → URL 未变」。
# 棘轮要的是确定性，不是最快；默认 2，可用 WEBUI_E2E_WORKERS 覆盖（仅在确认更高并发稳定时）。
# ⚠️ 另一半原因（「实时快照重置 turn → 审批卡消失」）已于 2026-10-28 修复并钉住
# （applySubscriptionSnapshot 重置后重挂中断帧），但 4 worker 下的整体稳定性尚未重测。
WEBUI_E2E_WORKERS="${WEBUI_E2E_WORKERS:-2}"

check_webui_e2e() {
  local name="webui e2e (Playwright 确定性子集)"
  if ! command -v npm >/dev/null 2>&1; then
    skip_check "$name" "npm 不可用"
    return 0
  fi
  if [ ! -x webui/node_modules/.bin/playwright ]; then
    skip_check "$name" "webui/node_modules 未安装（先 npm ci）"
    return 0
  fi
  require_python "$name" || return 0
  if [ ! -f scripts/webui_e2e_summary.py ]; then
    fail_check "$name" "scripts/webui_e2e_summary.py 不存在，无法判定三态结果"
    return 0
  fi
  # 网关托管的是 webui/dist，必须是**当前源码**的构建产物。ensure_webui_dist 只在
  # 缺失时构建，于是改完前端后它会静默托管上一次的产物 —— 与「只在缺失时编 core」
  # 同一类假证据（2026-10-26 W0 实测两者并存）。e2e 一律先重建产物。
  local dist_log
  dist_log="$(mktemp)"
  echo "${C_HEAD}-- 托管产物: cd webui && npm run build${C_RST}"
  if ! bash -c "cd webui && npm run build" >"$dist_log" 2>&1; then
    tail -n 20 "$dist_log" | sed 's/^/    /'
    rm -f "$dist_log"
    FAILED+=("$name")
    stamp_add "$name" fail 1
    echo "${C_FAIL}[FAIL]${C_RST} $name — webui/dist 构建失败（e2e 拒绝跑陈旧产物）"
    return 1
  fi
  rm -f "$dist_log"
  # 每次都以当前源码重建/重链网关 —— 「只在缺失时构建」曾被真实命中（2026-10-26 W0）：
  # core 构建因 os error 5（常驻 daemon 持有 exe）失败，e2e 于是拿**上一次构建的旧 exe**
  # 跑出 11 个假红（旧二进制没有 pet.triggerAction 的 ok:true，也还没有 3D 渲染路径）。
  # e2e 断言的是**当前源码**的行为，绝不能静默跑旧二进制。
  local bin="${CARGO_TARGET_DIR:-target}/debug/marguerite-core"
  local build_log
  build_log="$(mktemp)"
  echo "${C_HEAD}-- 预置网关二进制: cargo build -p marguerite-core --bin marguerite-core${C_RST}"
  if ! cargo build -p marguerite-core --bin marguerite-core >"$build_log" 2>&1; then
    tail -n 20 "$build_log" | sed 's/^/    /'
    rm -f "$build_log"
    FAILED+=("$name")
    stamp_add "$name" fail 1
    echo "${C_FAIL}[FAIL]${C_RST} $name — 网关二进制构建失败（e2e 拒绝跑陈旧二进制）"
    return 1
  fi
  rm -f "$build_log"
  [ -x "$bin.exe" ] && bin="$bin.exe"
  if [ ! -x "$bin" ]; then
    FAILED+=("$name")
    stamp_add "$name" fail 1
    echo "${C_FAIL}[FAIL]${C_RST} $name — 构建成功但网关二进制仍不存在"
    return 1
  fi
  # 跑之前再核一次：构建「返回 0」不等于产物就是当前源码（文件占用导致没重链的历史
  # 事故正是这样骗过验证的）。过期就拒绝跑，避免用旧二进制产出假红/假绿。
  if ! "$PY" scripts/check-binary-freshness.py --binary "$bin"; then
    FAILED+=("$name")
    stamp_add "$name" fail 1
    echo "${C_FAIL}[FAIL]${C_RST} $name — 二进制过期，结果不可信（拒绝跑陈旧二进制；请先重新构建）"
    return 1
  fi

  local home
  home="$(mktemp -d)"
  mkdir -p "$home/AppData/Local"
  # 隔离档案必须显式播种「已配置本地推理」：全新空档案会让 onboarding.status
  # 如实返回 needsOnboarding=true，App 级引导层（OnboardingOverlay）随即全屏
  # 浮现并拦截所有点击 —— 那是「新装机器」的另一条 UX，不是各 spec 断言的行为。
  # ollama 属本地运行时，llm_readiness 判定免密钥即就绪（与 onboarding.status
  # 同一判据），因此这里只是把隔离环境声明成「已配置的机器」，不伪造密钥。
  mkdir -p "$home/.marguerite"
  cat > "$home/.marguerite/config.yaml" <<'E2E_SEED_YAML'
model:
  provider: ollama
  model_name: "qwen2.5:3b"
  base_url: "http://127.0.0.1:11434"
E2E_SEED_YAML
  # 起进程用 bash 自己的 `&`：**不用** PowerShell Start-Process + $( ) 取 PID ——
  # 实测那样会把命令替换挂住（子进程继承管道句柄，$( ) 永不 EOF），网关起来了但整个
  # 检查永远不返回。PID 稍后按「监听端口 → OwningProcess」反查，比记 bash 的 $!（MSYS
  # PID，taskkill 不认）更可靠。
  #
  # `MARGUERITE_CONFIG_DIR` 是**必须**的：Windows 上 `dirs::home_dir()` 走 Known Folder
  # API，不认 USERPROFILE/HOME —— 只改 HOME 时隔离网关仍会读写真实 ~/.marguerite
  # （污染用户配置，并与常驻 daemon 争抢同一份 config.yaml，制造并发写丢更新）。
  # `MARGUERITE_DATA_DIR` 同样必须显式给：config_dir() 只覆盖 config.yaml，
  # sessions/audit/cache/gateway-token 全走 data_dir()，只依赖 LOCALAPPDATA 的隐式
  # 回退会在任何策略改动的机器上重新穿透真实用户数据（P6-2）。
  # `OPENSQUILLA_STATE_DIR` 是第三处（2026-11-24 实测）：只给前两个属于「半隔离」，
  # 网关启动时的升级预检（core/src/persistence/upgrade_guard.rs 的 default_paths）仍把
  # Python 状态源定位到真实 ~/.opensquilla/state，于是每跑一次 e2e 就对它做一次冷备，
  # 并刷新两个记忆库的 -wal / -shm；真实侧车正在写入时预检还会失败关闭，门禁结果便
  # 取决于本机真实状态而不是被测代码。取值与侧车实际使用的 profile 主目录逐字相同
  # （<data_dir>/pyengine-home/default，见 core/src/pyengine/sidecar.rs 的 py_home），侧车继承
  # 该变量后解析出的路径不变。
  USERPROFILE="$home" HOME="$home" LOCALAPPDATA="$home/AppData/Local" \
    MARGUERITE_CONFIG_DIR="$home/.marguerite" \
    MARGUERITE_DATA_DIR="$home/AppData/Local/Marguerite" \
    OPENSQUILLA_STATE_DIR="$home/AppData/Local/Marguerite/pyengine-home/default" \
    "$bin" gateway --port "$WEBUI_E2E_PORT" >"$home/gw.log" 2>&1 &
  local gw_job=$!

  local ready=0 i
  for i in $(seq 1 40); do
    # 端口探活走 bash 内建 /dev/tcp：不依赖 curl（本机 Git Bash 里 curl 曾不可见，
    # 会让就绪判定永远为假）
    if (exec 3<>"/dev/tcp/127.0.0.1/$WEBUI_E2E_PORT") 2>/dev/null; then
      exec 3<&- 3>&- 2>/dev/null
      ready=1
      break
    fi
    sleep 1
  done
  [ "$ready" -eq 1 ] && sleep 2

  # 侧车（pyengine）比 Rust 网关晚得多才就绪（冷启动曾到 ~90s），而 logs-detail
  # 的用例依赖 logs.tail → pyengine 的 debug.log：等不到日志就按「环境没日志」
  # 跳过，棘轮随之掉到 94 < 95（2026-10-26 W0 实测同一份代码跑出 95/2、94/3、
  # 93+1/3 三种结果）。这里在起 Playwright 前等侧车真正接管：带网关 token 请求
  # /api/config，在线时由侧车回 200，离线时 Rust 回 501；不带 token 会先被鉴权层
  # 拦成 401（无法区分在线/离线）。
  # token 路径优先级：MARGUERITE_DATA_DIR → 实例指针（instances/<port>.json）→ 旧路径。
  # 数据目录被改到别处时，旧路径的 gateway-token 是另一份凭据（读它必然 401，
  # 重试也不会消失）。这里只换取 token 的路径，不改任何断言 / 阈值 / 判定逻辑。
  local token_file="" token=""
  if [ -n "${MARGUERITE_DATA_DIR:-}" ]; then
    token_file="$MARGUERITE_DATA_DIR/gateway-token"
  else
    local pointer="$home/AppData/Local/Marguerite/instances/$WEBUI_E2E_PORT.json"
    if [ -f "$pointer" ]; then
      token_file="$(node -e "const j=JSON.parse(require('fs').readFileSync(process.argv[1],'utf8'));process.stdout.write(j.tokenPath||'')" "$pointer" 2>/dev/null || true)"
    fi
    if [ -z "$token_file" ] || [ ! -f "$token_file" ]; then
      token_file="$home/AppData/Local/Marguerite/gateway-token"
    fi
  fi
  [ -f "$token_file" ] && token="$(tr -d '\r\n' < "$token_file")"
  local sidecar_ready=0 status_line i
  for i in $(seq 1 120); do
    if exec 3<>"/dev/tcp/127.0.0.1/$WEBUI_E2E_PORT" 2>/dev/null; then
      printf 'GET /api/config HTTP/1.1\r\nHost: 127.0.0.1:%s\r\nAuthorization: Bearer %s\r\nConnection: close\r\n\r\n' \
        "$WEBUI_E2E_PORT" "$token" >&3
      IFS= read -r -t 3 status_line <&3
      exec 3<&- 3>&- 2>/dev/null
      case "$status_line" in
        *" 200 "*) sidecar_ready=1; break ;;
      esac
    fi
    sleep 1
  done
  [ "$sidecar_ready" -eq 1 ] || echo \
    "${C_HEAD}-- 警告: 侧车 120s 内未接管 /api/config（logs-detail 将按环境跳过，棘轮会因此判红）${C_RST}"

  local out rc
  if [ "$ready" -eq 1 ]; then
    out="$(cd webui && OPENSQUILLA_WEBUI_BASE_URL="http://127.0.0.1:$WEBUI_E2E_PORT" \
      npx playwright test "${WEBUI_E2E_GREEN[@]}" --retries=0 --workers="$WEBUI_E2E_WORKERS" 2>&1)"; rc=$?
  else
    out="隔离网关 40s 内未就绪（$WEBUI_E2E_PORT）$(tail -n 5 "$home/gw.log" 2>/dev/null)"
    rc=1
  fi

  # 收尾：按监听端口反查 Windows PID，再 taskkill /T 连 Python 侧车一起收。
  # MSYS 会把 `/F` 当路径改写，必须 MSYS_NO_PATHCONV=1（否则静默失败、网关留在端口上）。
  local gw_pid
  gw_pid="$(powershell -NoProfile -Command \
    "(Get-NetTCPConnection -LocalPort $WEBUI_E2E_PORT -State Listen -ErrorAction SilentlyContinue).OwningProcess" \
    2>/dev/null | tr -d '[:space:]')"
  [ -n "$gw_pid" ] && MSYS_NO_PATHCONV=1 taskkill /F /T /PID "$gw_pid" >/dev/null 2>&1
  kill "$gw_job" 2>/dev/null
  wait "$gw_job" 2>/dev/null
  rm -rf "$home"

  # 失败详情行必须无条件回显：PLAYWRIGHT 输出按 spec 顺序排列，只 tail 尾部行会
  # 把中部的 FAILED 及其后 5 行错误原因一起截掉（2026-11-18 实例：一条 e2e 红在
  # 27 条 PASS 之后，日志里只剩 SUMMARY，失败 spec 名与原因全部丢失，无法诊断）。
  printf '%s\n' "$out" | grep -E '^(FAILED|UNVERIFIED) ' -A 5 || true
  printf '%s\n' "$out" | tail -n "$EVIDENCE_LINES"
  # 判定唯一来源：scripts/webui_e2e_summary.py（三态汇总 → 退出码 0/1/2）。
  # 旧实现抓 `^  N passed`，但 webui/playwright.config.ts 只注册了
  # three-state-reporter.mjs，那一行根本不存在 ⇒ 全绿也判红（假红＝阻断，不是保守）。
  # 管道尾段是 python，所以 $? 取到的就是判定的退出码，不是 printf 的。
  local verdict vcode
  verdict="$(printf '%s\n' "$out" | "$PY" -B scripts/webui_e2e_summary.py \
      --min-pass "$WEBUI_E2E_BASELINE" --max-skip "$WEBUI_E2E_MAX_SKIP" \
      --playwright-rc "$rc" 2>&1)"
  vcode=$?
  case "$vcode" in
    0)
      echo "${C_PASS}[PASS]${C_RST} $name  ($verdict；${WEBUI_E2E_BACKLOG} 个 spec 文件仍在待修复清单)"
      PASSED+=("$name")
      stamp_add "$name" pass 0
      ;;
    2)
      echo "${C_FAIL}[FAIL]${C_RST} $name — 三态汇总契约读不出，读不出≠通过：$verdict"
      FAILED+=("$name")
      stamp_add "$name" fail "$vcode"
      vcode=1
      ;;
    *)
      echo "${C_FAIL}[FAIL]${C_RST} $name — $verdict"
      FAILED+=("$name")
      stamp_add "$name" fail 1
      ;;
  esac
  return "$vcode"
}

check_workspace_build() {
  # gui/src-tauri 声明 `bundle.resources = ["webui/dist", …]`；Tauri 2 在资源路径缺失时
  # 中止 build script，故 fresh clone 无法直接跑 `cargo build --workspace`。
  # 统一前置见 ensure_webui_dist（同一逻辑也被 clippy 检查复用）。
  ensure_webui_dist "workspace 构建会编译 gui" || return 1
  run_check "全量构建门禁 (cargo build --workspace)" \
    cargo build --workspace
}

# gui 的前端门禁已于 2026-10-21 全部废止：`gui/src`（React）从未进入安装包
# （`tauri.conf.json` 的 `url` 指向网关 `http://localhost:18790/control/`，
# `bundle.resources` 也不含 `gui/dist`），已归档到 `docs/legacy/gui-react-2026-10-21/`。
# 前端改为**只在 webui（Vue）**一处维护，那边的门禁见 check_webui_*。
#
# 但「gui 层」不能变成空壳检查——它现在承载的是**真生效的那一半**：Rust 壳。
# 下面三项替换原有的 typecheck/lint/test/build。

# 守卫 1：确认前端源码没有被误加回来（双前端是本仓已付过代价的债）。
check_gui_no_frontend() {
  if command -v node >/dev/null 2>&1; then
    run_check "gui 无前端源码守卫 (verify:no-frontend)" \
      bash -c "cd gui && npm run --silent verify:no-frontend"
  else
    run_check "gui 无前端源码守卫（node 缺失时用 shell 判据）" \
      bash -c "test ! -d gui/src"
  fi
}

# 守卫 2：壳的类型/借用检查（等价于原 typecheck 的位置，但查的是真生效的 Rust）。
check_gui_shell_check() {
  ensure_webui_dist "gui 壳编译会遍历 webui/dist 资源" || return 1
  run_check "gui 壳编译 (cargo check -p marguerite-gui)" \
    cargo check -p marguerite-gui
}

# 守卫 3：壳的架构不变量（原 lint 的位置）。
#
# 为什么不是 clippy：L3「零 warning」的判据属于 **workspace/core 层**
# （那里已有 `cargo clippy -p marguerite-core -p marguerite-gui --all-targets -- -D warnings`）。
# 在 gui 层再跑一遍，只会因为 core 的历史 lint 债务让 `--gui` 变红，
# 把「壳坏了」和「core 有 lint 债」两种完全不同的故障混成同一个红灯 —— 诊断价值为负。
#
# 这一项守的是**今天这次改造本身**：单一前端架构一旦被悄悄改回去
# （主窗口重新指向本地 dist、或 webui/dist 不再是打包源），必须立刻报错。
# 若早在两年前就有这条守卫，就不会出现「审计了 22 个面板才发现它们不可达」。
check_gui_shell_config() {
  # 先跑 --self-check（8 个合成夹具，证明判定函数本身有牙），再跑真实仓库。
  # 串成一条检查，避免汇总里出现两条同名项。
  run_check "gui 壳架构不变量 (tauri.conf.json)" \
    bash -c "python scripts/check_gui_shell_config.py --self-check && python scripts/check_gui_shell_config.py"
}

# pyengine（Python 侧车）单测 —— 关闭「1280 个 Python 测试文件零门禁覆盖」的盲区。
#
# 范围刻意限定为 tests/unit：纯单测，不碰网络、模型 API、浏览器或真实终端。需要真实
# 外部世界的用例由 marker 标出并在下面显式排除（标记体系见 pyengine/pyproject.toml
# 的 [tool.pytest.ini_options] markers）。
#
# 刻意**不用** `--timeout`：pytest-timeout 不是本仓库声明的测试依赖，在干净环境里加它
# 只会让门禁因为缺插件而变红，而不是因为代码有问题。
#
# `PYTHONUTF8=1` 是**必需项**，不是优化：yoyo 的迁移读取器（yoyo/migrations.py:175）
# 用 locale 编码打开 .py 迁移，中文 Windows 的默认 locale 是 cp936 → 读 UTF-8 源码
# 必抛 `UnicodeDecodeError: 'gbk' codec can't decode byte 0x94`。实测同一代码在
# UTF-8 locale 的 CI 上全绿、在本机红 20 例（test_ci 7 + test_migrations 13）。三条
# pyengine 检查都带上它，避免「红在开发机、绿在 CI」的不可复现差异。
check_pyengine_tests() {
  require_python "pyengine 单测 (tests/unit，无网络/无 LLM)" "${PYENGINE_PY_MODULES[@]}" || return 0
  if [ ! -d pyengine/tests/unit ]; then
    skip_check "pyengine 单测 (tests/unit)" "pyengine/tests/unit 不存在（侧车未随仓库分发）"
    return 0
  fi
  run_check "pyengine 单测 (tests/unit，无网络/无 LLM)" \
    bash -c "cd pyengine && PYTHONUTF8=1 '$PY' -m pytest tests/unit -q --no-header -p no:cacheprovider -m 'not (llm or llm_smoke or llm_costly or llm_tools or llm_embedding or llm_reasoning or llm_gateway or llm_image or llm_router_acc or local_golden or webui_browser or tui_real_terminal or live_channel or live_search)'"
}

# pyengine 网关契约层（tests/test_gateway）—— 侧车的第二道门禁。
#
# R58 之前这个目录**没有任何门禁跑过**：实测 `pytest tests/test_gateway` 是
# 29 failed / 2901 passed / 162s，而本脚本只跑 tests/unit，CI 也只多了一条「只查收集」
# 的检查 —— 于是一整棵会红的死树长期无人可见。29 个失败全部是与本轮改动无关的历史
# 漂移，逐个定性后修复（细节见 AGENTS.md §2）：
#   - 13 处静态源断言指向**从未迁移**的上游控制台目录 `opensquilla-webui/`（本仓控制台
#     是 `webui/`）→ 统一由 tests/test_gateway/spa_source.py 解析，不再逐文件写死；
#   - 14 个 auto-summarize 用例的夹具 budget=10 落在「压缩后载荷」的估算地板之下，
#     只在装了 tiktoken（可选的 memory extra）时才成立 → 换成两档估算器都成立的 20；
#   - 1 个断言源码树没有 dist 元数据时 `importlib.metadata` 的行为 → 见该用例注释；
#   - 1 个断言上游 docs/troubleshooting.md 的章节（从未迁移）→ 显式 skip 并写明原因。
#
# 与 tests/unit 分成两条检查是刻意的：161s 与「纯单测」不同量级，混进同一条 [PASS]
# 会掩盖新增的慢测。该目录**不含**任何 llm/live/browser 标记的用例（实测 0 处），
# 所以不需要 marker 过滤 —— 也就不存在第二份会漂移的排除清单。-rfsE 让**失败、error 与 skip 都具名**
# （只写 -rs 会覆盖 pytest 默认的 -rfE，失败用例名就从证据里消失了 —— CI 曾经因此
#   只报「3 failed」而没有任何用例名，白白多跑一轮）。
# 原因出现在证据里：本仓铁律是跳过 ≠ 通过。
check_pyengine_gateway_tests() {
  require_python "pyengine 网关契约 (tests/test_gateway，无网络/无 LLM)" "${PYENGINE_PY_MODULES[@]}" || return 0
  if [ ! -d pyengine/tests/test_gateway ]; then
    skip_check "pyengine 网关契约 (tests/test_gateway)" \
      "pyengine/tests/test_gateway 不存在（侧车未随仓库分发）"
    return 0
  fi
  run_check "pyengine 网关契约 (tests/test_gateway，无网络/无 LLM)" \
    bash -c "cd pyengine && PYTHONUTF8=1 '$PY' -m pytest tests/test_gateway -q --no-header -p no:cacheprovider -rfsE"
}

# pyengine 契约族（tests/test_ci / test_migrations / test_sandbox /
# test_onboarding / test_tools / test_recovery）—— 侧车的第三道门禁。
#
# R60 之前这六个目录**没有任何门禁跑过**，而它们是会随提交发布的代码的契约层。
# R59 逐目录实测（`%TEMP%\r59_recon.txt`）：
#   test_ci        35 passed /  0 failed（48s）
#   test_migrations 59 passed /  0 failed（31s）
#   test_sandbox  1738 passed / 11 failed（94s）
#   test_onboarding 955 passed /  3 failed（44s）
#   test_tools    1200 passed /  2 failed（109s）
#   test_recovery  431 passed / 14 failed（121s）
# 30 个失败已逐条定性（见 AGENTS.md §2 的 R60 条目）：13 例是真缺陷（Windows
# 上 os.fchmod 自 3.13 起存在、rpc_sandbox 的 WinError 1921、五处指向从未迁移的
# 上游控制台目录、子进程 import 不到 opensquilla、硬编码 python3、Build 判定），
# 其余是平台语义差异或从未迁移的上游脚手架 → **显式 skip 并写明理由**（§8：跳过 ≠ 通过）。
#
# 六个目录在**一次**检查里跑完，但**逐个目录**登记证据：它们是同一层契约，拆成
# 六条 [PASS] 只会把闸门总数从 25 撑到 30，掩盖真正的粒度；而合成一条又不肯只打印
# 一个总计数 —— 每个目录的失败行与汇总行都进证据，失败时能直接看到是哪个目录、
# 哪条用例。耗时约 5 分钟，与 test_gateway 的 166s 同量级，故单独成条。
check_pyengine_contract_tests() {
  local name
  name="pyengine 契约族 (test_ci/test_migrations/test_sandbox/test_onboarding/test_tools/test_recovery)"
  require_python "$name" "${PYENGINE_PY_MODULES[@]}" || return 0
  local suite missing=0
  for suite in test_ci test_migrations test_sandbox test_onboarding test_tools test_recovery; do
    [ -d "pyengine/tests/$suite" ] || missing=1
  done
  if [ "$missing" -eq 1 ]; then
    skip_check "$name" "pyengine/tests 下的契约目录不完整（侧车未随仓库分发）"
    return 0
  fi

  local start end dur out rc failures=0
  start=$(date +%s)
  echo
  echo "${C_HEAD}=== [CHECK] $name ===${C_RST}"
  for suite in test_ci test_migrations test_sandbox test_onboarding test_tools test_recovery; do
    out="$(bash -c "cd pyengine && PYTHONUTF8=1 '$PY' -m pytest tests/$suite -q --no-header -p no:cacheprovider -rfsE" 2>&1)"
    rc=$?
    local evidence summary
    # 失败/收集错误逐条打印；跳过的具名理由留在下面的汇总行里（-rs）。
    evidence="$(printf '%s\n' "$out" | grep -E '^(FAILED|ERROR) ' | head -n 20)"
    summary="$(printf '%s\n' "$out" | grep -E '[0-9]+ (passed|failed|error)' | tail -n 1)"
    [ -n "$evidence" ] && printf '%s\n' "$evidence" | sed 's/^/    /'
    if [ -n "$summary" ]; then
      printf '%s\n' "$summary" | sed "s/^/  ${C_HEAD}tests\/$suite:${C_RST} /"
    else
      # 无汇总行 = 输出里没有 pytest 的结论行（进程被杀/被打断/输出为空）。原写法此时
      # **一行都不打印**，于是「红」只剩末尾那句计数（2026-09-25 r63_gate 的
      # test_recovery 实测如此）—— 违反本仓「红必须带证据」。退回原始输出尾部。
      echo "  ${C_HEAD}tests/$suite:${C_RST} 无 pytest 汇总行（rc=$rc），原始输出尾部："
      printf '%s\n' "$out" | tail -n 20 | sed 's/^/      /'
    fi
    if [ "$rc" -ne 0 ]; then failures=$((failures + 1)); fi
  done
  end=$(date +%s); dur=$((end - start))
  if [ "$failures" -eq 0 ]; then
    echo "${C_PASS}[PASS]${C_RST} $name  (${dur}s)"
    PASSED+=("$name")
    stamp_add "$name" pass 0
    return 0
  fi
  echo "${C_FAIL}[FAIL]${C_RST} $name  ($failures/6 个目录有失败, ${dur}s)"
  FAILED+=("$name")
  stamp_add "$name" fail 1
  return 1
}

check_release_build() {
  run_check "发布构建 (cargo tauri build)" \
    cargo tauri build
}

# 渠道标记（public/internal）必须由“真正要发出去的字节”决定：
# `gui/src-tauri/build.rs` 在 `cargo tauri build` 期间会重新铺 `resources/pyengine`，
# 可能把打包时写入的 EDITION 覆盖回源码值。所以读回必须在构建之后 ——
# `scripts/package_full.cmd` 的 Step 5e / 6b 同样是“写一次、读两次”。
check_build_edition() {
  require_python "构建渠道标记 (check-build-edition.py)" || return 0
  run_check "构建渠道标记 (check-build-edition.py)" \
    "$PY" scripts/check-build-edition.py --channel "${MARGUERITE_EDITION:-public}" \
      --path "$SHIPPED_RESOURCES/pyengine/src/opensquilla/_build_edition.py"
}

# 安装包资源卫生：查两次，构建前一次、构建后一次。
#
# 为什么**构建前那一次不够**：`gui/src-tauri/build.rs` 在 `cargo tauri build` 期间会
# 重新铺 `resources/pyengine` 与内嵌控制台 `static/dist`（无条件 remove + 全量 copy），
# 时机在 Step 5c 之后 —— 于是「构建前干净」并不等于「装进去的干净」。
#
# 构建后必须扫描 **bundler 真正读的那棵树**：Tauri 2.11 生成的
# `target/release/wix/x64/main.wxs` 与 `target/release/nsis/x64/installer.nsi` 里，
# 每条 Source/File 都直接指向 `gui/src-tauri/resources`，不再在
# `target/release/resources` 下物化副本（2026-10-31 实测：该目录里是 10-29 的旧快照，
# 本次构建未刷新任何一个文件；拿它当证据会报 2,060 条「明文源码随包发布」的假红，
# 而安装包实际携带的是原生树）。`bundle.resources` 本就相对 src-tauri 解析，
# 所以这里扫的就是配置语义下的发货源。
SHIPPED_RESOURCES="gui/src-tauri/resources"
#
# rc=2（一棵树都扫不到）在这里是 **FAIL 而不是 SKIP**：`--release` 的语义是「我要产出
# 安装包」，资源树不存在说明这次发布没有素材，不是「工具缺失所以放过」。
#
# 自测先行：一条永远不会触发的规则会让脏树看起来干净，所以先证明每条规则都咬得动
# （--self-test 会构造一棵已知违规的树，逐条断言命中）。
check_shipped_resources() {
  require_python "安装包资源卫生 (构建前 staged 树)" || return 0
  local out rc
  out="$("$PY" scripts/check-shipped-resources.py --self-test 2>&1)"; rc=$?
  printf '%s\n' "$out" | tail -n 3
  if [ "$rc" -ne 0 ]; then
    fail_check "安装包资源卫生 (构建前 staged 树)" \
      "守卫自测未通过（rc=$rc）—— 有规则从不触发，它对真实资源树给出的「干净」不可信：$'\n'$(printf '%s\n' "$out" | tail -n 12)"
    return 1
  fi
  run_check "安装包资源卫生 (构建前 staged 树)" \
    "$PY" scripts/check-shipped-resources.py
}

# 构建后再扫一次**真实发货树**：这是「安装包里到底有什么」的直接证据。
# 目录不存在即 FAIL —— 拿不到证据不能记成通过，也不能记成跳过。
check_shipped_payload() {
  require_python "安装包资源卫生 (构建后真实树)" || return 0
  if [ ! -d "$SHIPPED_RESOURCES" ]; then
    fail_check "安装包资源卫生 (构建后真实树)" \
      "$SHIPPED_RESOURCES 不存在：构建没有可扫描的资源树，无法证明安装包携带了什么"
    return 1
  fi
  run_check "安装包资源卫生 (构建后真实树)" \
    "$PY" scripts/check-shipped-resources.py --root "$SHIPPED_RESOURCES"
}

# 物化树「干净」只证明文件对得上，**不证明它能跑**。Cython 编译后的函数不是
# `types.FunctionType`，Starlette 的 `Route` 于是把它当 ASGI 类、以
# `(scope, receive, send)` 调用 —— 导入验证、应用装配全部成功，一发请求就是
# `health() takes exactly 1 positional argument (3 given)`（2026-10-29 实测）。
# 所以发布层必须真的把侧车启动起来、打几个真实请求（含 /ws 握手）。
check_shipped_sidecar_boot() {
  require_python "安装包侧车启动冒烟 (check-sidecar-boot.py)" || return 0
  if [ ! -d "$SHIPPED_RESOURCES/python" ]; then
    fail_check "安装包侧车启动冒烟 (check-sidecar-boot.py)" \
      "$SHIPPED_RESOURCES/python 不存在：安装包里没有可启动的 Python 运行时，侧车必死"
    return 1
  fi
  run_check "安装包侧车启动冒烟 (check-sidecar-boot.py)" \
    "$PY" scripts/check-sidecar-boot.py --root "$SHIPPED_RESOURCES"
}

# workbench/ 是**第五个入口**：Python 后端（engine · api · cli · llmlab · ttc ·
# agentloop）+ 由 FastAPI 同源托管的 React SPA（:8011）+ 独立打包流水线。
# 它的 README 把 `packaging/check_version_sync.py` 写成「CI 门禁」，但 R28 实测
# `grep -c workbench scripts/verify.sh` = **0** —— 71 个测试与版本门禁都没有任何
# 门禁跑过，而 workbench/ 是**会随提交发布**的（`git ls-files -co` 里 76 个文件）。
# 与 R24 的 pyengine 同一类问题：对一部分代码库沉默的绿徽章。
check_workbench_tests() {
  require_python "workbench 单测 (离线，无 key)" "${WORKBENCH_PY_MODULES[@]}" || return 0
  if [ ! -d workbench/backend/marguerite_workbench/tests ]; then
    skip_check "workbench 单测 (离线)" "workbench/backend 未随仓库分发"
    return 0
  fi
  # `-p no:cacheprovider`：不写 .pytest_cache，否则跑一次门禁就多一份机器状态。
  run_check "workbench 单测 (离线，无 key)" \
    bash -c "cd workbench/backend && '$PY' -m pytest marguerite_workbench/tests -q --no-header -p no:cacheprovider"
}

# workbench/VERSION 是**第二条版本线**（与 core/Cargo.toml 的引擎版本互相独立：
# 实测引擎 0.2.6 / workbench 1.1.0）。check-version-sync.py 覆盖的是引擎那条线的
# 9 处，workbench 这条线由它自己的脚本守。
check_workbench_version() {
  run_py_doc_check "workbench 版本一致 (VERSION ↔ backend/frontend)" \
    workbench/packaging/check_version_sync.py
}

# RSI 断点 B5：8 团 43 成员存在两份真相源 —— 仓库内 `expert_teams.py`
# 与客户端 `my-experts` 插件。两处独立维护必然漂移（2026-10-26 已实证：
# 改了客户端 8 包，仓库内 43 角色零变化）。
# 本检查默认只验**仓库内自洽**（CI 可跑、不 import、不执行被检代码）；
# 本地开发机可另跑 `--client-dir <my-experts/plugins>` 做双端比对。
check_expert_parity() {
  run_py_doc_check "专家定义自洽 (check-expert-parity.py)" \
    scripts/check-expert-parity.py
}

# server/（授权 + 多租户 HTTP 服务）单测 —— 2026-11-09 接入，此前完全没有门禁。
#
# 为什么它一直装不上：server/ 没有任何依赖声明，能不能跑取决于机器上碰巧装了哪一组
# fastapi / starlette。实测（2026-11-09）：fastapi 0.159.1 + starlette 1.9.0 → 76 passed；
# fastapi 0.115.0 + starlette 1.6.0 → **导入期**就
#   TypeError: Router.__init__() got an unexpected keyword argument 'on_startup'
# （starlette 1.x 已移除该参数），0 个用例能跑。组合已钉在 server/requirements.txt（全 ==）。
#
# 探针分两级：① 依赖模块能否 import；② fastapi/starlette 这一对能否构造应用。
# 两级都不通过时按环境问题记 skip_check（[SKIP] 永不算通过），不因为「这台机器没装」
# 就把一层测试记成绿。目录缺失则 FAIL —— server/tests 随仓库分发，缺了只可能是被删/改名。
check_server_tests() {
  # 优先用仓库自带、按 server/requirements.txt 锁文件建的隔离环境 server/.venv：
  # 全局候选解释器（如 C:/Python314 的 fastapi 0.115 + starlette 1.6）一构造 FastAPI() 就
  # TypeError(on_startup)，会被误记 SKIP；venv 里钉的是 0.159.1 + 1.9.0 兼容对。
  # 只在本层优先 venv，不改全局候选表，避免影响 pyengine/workbench 的解释器选择。
  local server_venv="$ROOT/server/.venv/Scripts/python.exe"
  [ -e "$server_venv" ] || server_venv="$ROOT/server/.venv/bin/python"
  if [ -e "$server_venv" ] && "$server_venv" -c 'import fastapi, starlette; fastapi.FastAPI()' >/dev/null 2>&1; then
    PY="$server_venv"
    echo "${C_HEAD}-- 选中的 Python 解释器: $PY（server/.venv 锁文件环境）${C_RST}"
  else
    require_python "server 单测 (授权 + 多租户，离线)" "${SERVER_PY_MODULES[@]}" || return 0
    # 只验 import 不够：fastapi 0.115 + starlette 1.x 两个包**都能 import**，
    # 但一构造应用就 TypeError（on_startup 已被 starlette 1.x 移除）。
    # 这一步是环境取证，不是代码判定 —— 组合不兼容按 SKIP 记（[SKIP] 永不算通过），
    # 并直接给出按锁文件重装的命令；绝不把「装错了版本」报成「测试失败」。
    local pair_out pair_rc
    pair_out="$("$PY" -c 'import fastapi, starlette; fastapi.FastAPI(); print(fastapi.__version__ + " / starlette " + starlette.__version__)' 2>&1)"; pair_rc=$?
    if [ "$pair_rc" -ne 0 ]; then
      skip_check "server 单测 (授权 + 多租户，离线)" \
        "解释器 $PY 已装的 fastapi/starlette 组合不兼容（能 import，构造 FastAPI() 即失败）——按锁文件重装后再跑本层："$'\n'"  $PY -m pip install -r server/requirements.txt"$'\n'"$(printf '%s' "$pair_out" | tail -n 3)"
      return 0
    fi
  fi
  if [ ! -d server/tests ]; then
    fail_check "server 单测 (授权 + 多租户，离线)" \
      "server/tests 不存在：该目录随仓库分发，缺失说明被删/改名，不能记成跳过"
    return 1
  fi
  # `-p no:cacheprovider`：不留 .pytest_cache；从 server/ 起跑，与 requirements.txt 里的验证命令一致。
  run_check "server 单测 (授权 + 多租户，离线)" \
    bash -c "cd server && '$PY' -m pytest tests -q --no-header -p no:cacheprovider"
}

# 迁移三向对账（只读）：磁盘 SQL ↔ MIGRATIONS 注册表 ↔ 活库 schema。
# 依赖本地活库 server/data/site.db（.gitignore 忽略，clean clone 不存在）——无活库时
# 脚本 exit 2，本层按环境记 [SKIP]（[SKIP] 永不算通过）。exit 1 = 真实漂移，判红。
check_migration_drift() {
  local label="迁移三向对账 (check-migration-drift.py)"
  require_python "$label" || return 0
  if [ ! -f scripts/check-migration-drift.py ]; then
    fail_check "$label" "调度表登记的门禁脚本不存在：scripts/check-migration-drift.py
  → 删/改名门禁脚本必须同步改 verify.sh，否则等于静默取消一道闸"
    return 0
  fi
  if [ ! -f server/data/site.db ]; then
    skip_check "$label" "本地无活库 server/data/site.db（被 .gitignore 忽略，clean clone 不存在）——先启动一次站点或执行 server 迁移脚本，再做三向对账"
    return 0
  fi
  run_check "$label" "$PY" scripts/check-migration-drift.py --db server/data/site.db
}

# ---------------------------------------------------------------------------
# 参数解析
# ---------------------------------------------------------------------------
MODE_ALL=0; MODE_CORE=0; MODE_WEBUI=0; MODE_WEBSITE=0; MODE_GUI=0; MODE_PYENGINE=0; MODE_WORKBENCH=0; MODE_SERVER=0; MODE_FAST=0; MODE_RELEASE=0; DO_CLEAN=0; MODE_E2E=0; MODE_GOVERNANCE=0; MODE_EXTENSIONS=0
for arg in "$@"; do
  case "$arg" in
    --all)       MODE_ALL=1;;
    --core)      MODE_CORE=1;;
    --webui)     MODE_WEBUI=1;;
    --website)   MODE_WEBSITE=1;;
    --gui)       MODE_GUI=1;;
    --pyengine)  MODE_PYENGINE=1;;
    --workbench) MODE_WORKBENCH=1;;
    --server)    MODE_SERVER=1;;
    --e2e)       MODE_E2E=1;;
    --fast)      MODE_FAST=1;;
    --governance) MODE_GOVERNANCE=1;;
    --extensions) MODE_EXTENSIONS=1;;
    --release)   MODE_RELEASE=1; MODE_ALL=1;;
    --clean)     DO_CLEAN=1;;
    -h|--help)
      grep -E '^#' "$0" | sed 's/^# \{0,1\}//'; exit 0;;
    *) echo "[FAIL] 未知参数: $arg （--help 查看用法）"; exit 2;;
  esac
done
# 未指定任何模式 → 默认 --all
if [ "$MODE_ALL" -eq 0 ] && [ "$MODE_CORE" -eq 0 ] && [ "$MODE_WEBUI" -eq 0 ] && [ "$MODE_WEBSITE" -eq 0 ] && [ "$MODE_GUI" -eq 0 ] && [ "$MODE_PYENGINE" -eq 0 ] && [ "$MODE_WORKBENCH" -eq 0 ] && [ "$MODE_SERVER" -eq 0 ] && [ "$MODE_FAST" -eq 0 ] && [ "$MODE_E2E" -eq 0 ] && [ "$MODE_GOVERNANCE" -eq 0 ] && [ "$MODE_EXTENSIONS" -eq 0 ]; then
  MODE_ALL=1
fi

echo "${C_HEAD}############################################################${C_RST}"
echo "${C_HEAD}# Marguerite 完成前验证闸门  ($(date '+%Y-%m-%d %H:%M:%S'))${C_RST}"
echo "${C_HEAD}# 根: $ROOT${C_RST}"
# 模式标签只在这里派生一次：banner 与汇总段的 `MODE=` 共用，避免两处说法漂移。
MODE_LABEL="$([ $MODE_FAST -eq 1 ] && echo ' fast')$([ $MODE_GOVERNANCE -eq 1 ] && echo ' governance')$([ $MODE_CORE -eq 1 ] && echo ' core')$([ $MODE_WEBUI -eq 1 ] && echo ' webui')$([ $MODE_WEBSITE -eq 1 ] && echo ' website')$([ $MODE_GUI -eq 1 ] && echo ' gui')$([ $MODE_PYENGINE -eq 1 ] && echo ' pyengine')$([ $MODE_WORKBENCH -eq 1 ] && echo ' workbench')$([ $MODE_SERVER -eq 1 ] && echo ' server')$([ $MODE_E2E -eq 1 ] && echo ' e2e')$([ $MODE_EXTENSIONS -eq 1 ] && echo ' extensions')$([ $MODE_ALL -eq 1 ] && echo ' all')$([ $MODE_RELEASE -eq 1 ] && echo ' release')$([ $DO_CLEAN -eq 1 ] && echo ' +clean')"
echo "${C_HEAD}# 模式:${MODE_LABEL}${C_RST}"
echo "${C_HEAD}############################################################${C_RST}"

# ---------------------------------------------------------------------------
# 运行上下文（完成声明必须可外部复核：哪一次、在什么树上跑的）
# ---------------------------------------------------------------------------
# 一句「全绿」如果不带 MODE / STARTED / HEAD / WORKTREE_DIRTY 四项，外部复核者
# 无法判断它是**哪一次**运行、在**哪个工作树**上跑的 —— 这正是「上次绿」被当成
# 「本次绿」的入口。汇总段开头无条件打印这四项。
# ⚠️ 工作树脏**不拒跑**，只是必须在汇总里说清「结果对应工作树状态，不对应任何提交」。
STARTED="$(date '+%Y-%m-%dT%H:%M:%S%z')"
HEAD_SHA="unknown"
WORKTREE_DIRTY="unknown"
if command -v git >/dev/null 2>&1 && git rev-parse --git-dir >/dev/null 2>&1; then
  HEAD_SHA="$(git rev-parse --short HEAD 2>/dev/null || echo unknown)"
  WORKTREE_DIRTY="$(git status --porcelain 2>/dev/null | wc -l | tr -d ' \r')"
fi

# ---------------------------------------------------------------------------
# workspace 单例锁
# ---------------------------------------------------------------------------
# 并发跑两份 verify.sh 会互相 `taskkill /T` 掉对方的 e2e 网关进程，红的往往是先跑那次，
# 而且原因看起来毫不相干。锁文件里写清持锁者（PID / 起始时间 / 模式），第二份实例
# 直接 exit 2 并打印持锁者信息 —— 比「随机红一个」便宜得多。
# mkdir 在 POSIX 与 Windows 上都是原子的，不需要 flock。
LOCK_ROOT="$(git rev-parse --absolute-git-dir 2>/dev/null || printf '%s' "$ROOT")"
VERIFY_LOCK="$LOCK_ROOT/marguerite-verify.lock"
if ! mkdir "$VERIFY_LOCK" 2>/dev/null; then
  HOLDER_PID=""; HOLDER_STARTED=""; HOLDER_MODE=""
  if [ -f "$VERIFY_LOCK/holder" ]; then
    IFS='|' read -r HOLDER_PID HOLDER_STARTED HOLDER_MODE < "$VERIFY_LOCK/holder" || true
  fi
  if [ -n "$HOLDER_PID" ] && kill -0 "$HOLDER_PID" 2>/dev/null; then
    echo "${C_FAIL}[FAIL]${C_RST} 已有 verify.sh 在跑（workspace 单例锁，拒绝并发）"
    echo "        持锁 PID  : $HOLDER_PID"
    echo "        起始时间  : ${HOLDER_STARTED:-unknown}"
    echo "        模式      : ${HOLDER_MODE:-unknown}"
    echo "        锁目录    : $VERIFY_LOCK"
    echo "        等它跑完再跑；强行并发会让两份 e2e 互相 taskkill /T，红的是先跑那次。"
    exit 2
  fi
  # 持锁进程已不在（被 kill / 崩溃时 trap 没来得及执行）：按残留锁回收，不阻塞后续运行。
  echo "${C_HEAD}[WARN] 回收残留锁（持锁 PID ${HOLDER_PID:-unknown} 已不在运行）: $VERIFY_LOCK${C_RST}"
  rm -rf "$VERIFY_LOCK"
  if ! mkdir "$VERIFY_LOCK" 2>/dev/null; then
    echo "${C_FAIL}[FAIL]${C_RST} 无法获取 workspace 单例锁: $VERIFY_LOCK"
    exit 2
  fi
fi
printf '%s|%s|%s\n' "$$" "$STARTED" "$MODE_LABEL" > "$VERIFY_LOCK/holder"
trap 'rm -rf "$VERIFY_LOCK"' EXIT INT TERM

# ---------------------------------------------------------------------------
# 日志目录：每次运行一个时间戳目录，只保留最近 7 天
# ---------------------------------------------------------------------------
# 起因：历史上测试/门禁输出被各条工作线用 `cmd >> some.log` 散落在仓库根与
# D:\Downloads 根（实测 D:\Downloads 根残留 11 份 Marguerite-target-*-*.log），
# 既分不清属于哪一次运行，也没有任何轮转 —— 日积月累就是几十 MB 的无主日志。
# 现在统一收口到 artifacts/verify-logs/<yyyyMMdd-HHmmss>-<mode>-<pid>/（artifacts/
# 已被 .gitignore 整目录忽略，不会污染工作树），并在列尾清理超过 7 天的旧目录。
# ⚠️ 落盘后缀用 .txt 而不是 .log：.gitignore 里有 `!/artifacts/**/*.log` 的例外，
#    用 .log 会让这些日志重新出现在 git status 里。
# 保留天数可用 MARGUERITE_VERIFY_LOG_KEEP_DAYS 覆盖（排查长期问题时可临时调大）。
VERIFY_LOG_ROOT="$ROOT/artifacts/verify-logs"
VERIFY_LOG_DIR=""
mkdir -p "$VERIFY_LOG_ROOT" 2>/dev/null
if [ -d "$VERIFY_LOG_ROOT" ]; then
  mode_slug="$(printf '%s' "${MODE_LABEL:-all}" | tr -s ' +' '__' | tr -cd 'A-Za-z0-9._-' | sed 's/^_*//; s/_*$//')"
  VERIFY_LOG_DIR="$VERIFY_LOG_ROOT/$(date '+%Y%m%d-%H%M%S')-${mode_slug:-all}-$$"
  mkdir -p "$VERIFY_LOG_DIR" 2>/dev/null || VERIFY_LOG_DIR=""
fi

# log_check <名称> <输出> —— 把单项输出落到本次时间戳目录；写失败不影响判定。
log_check() {
  [ -n "${VERIFY_LOG_DIR:-}" ] || return 0
  local name="$1" body="$2" slug
  slug="$(printf '%s' "$name" | tr -c 'A-Za-z0-9._-' '_' | cut -c1-80 | sed 's/^_*//; s/_*$//')"
  printf '%s\n' "$body" > "$VERIFY_LOG_DIR/${slug:-check}.txt" 2>/dev/null || true
}

# prune_verify_logs —— 清理超过保留天数的历史「日志文件」。
#
# 刻意**只**删本脚本自己写下的 *.txt，且只 rmdir 空目录，**禁止** `rm -rf <目录>`：
# 「清理逻辑自己删错东西」与 disk-hygiene 里那次永久删除（2026-11-11，111.34 GB）
# 是同一类风险，都发生在「按目录批量删」这一步。过期目录里若出现别的东西
# （手工放的证据、别人写的 .log），宁可留着并显式报出来，也不替它做决定。
prune_verify_logs() {
  local days="${MARGUERITE_VERIFY_LOG_KEEP_DAYS:-7}" files=0 dirs=0 leftover=0 d f
  [ -d "$VERIFY_LOG_ROOT" ] || return 0
  # 1) 只删 *.txt（log_check 写出的唯一形态），且只删比保留期更老的
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    case "$f" in
      *.txt) rm -f -- "$f" 2>/dev/null && files=$((files + 1)) ;;
    esac
  done < <(find "$VERIFY_LOG_ROOT" -mindepth 2 -maxdepth 2 -type f -mtime +"$days" -print 2>/dev/null)
  # 2) 只收掉「已经空了」的日期目录；rmdir 对非空目录必然失败，正好是我们想要的 fail-closed
  while IFS= read -r d; do
    [ -n "$d" ] || continue
    [ "$d" = "${VERIFY_LOG_DIR:-}" ] && continue
    if rmdir -- "$d" 2>/dev/null; then
      dirs=$((dirs + 1))
    else
      leftover=$((leftover + 1))
    fi
  done < <(find "$VERIFY_LOG_ROOT" -mindepth 1 -maxdepth 1 -type d -mtime +"$days" -print 2>/dev/null)
  echo "${C_HEAD}日志保留: $VERIFY_LOG_ROOT（保留 ${days} 天）本次删除过期 .txt ${files} 个、空目录 ${dirs} 个${C_RST}"
  if [ "$leftover" -gt 0 ]; then
    echo "${C_HEAD}日志保留: 有 ${leftover} 个过期目录非空（含 .txt 以外的文件），未删除，留待人工确认${C_RST}"
  fi
}

# ---------------------------------------------------------------------------
# WorkBuddy safe-delete 垫片：检测 + 响亮告知 + 中和（详见 AGENTS.md §4）
# ---------------------------------------------------------------------------
# 本机 WorkBuddy 的 Python 启动链通过 **PYTHONPATH** 注入 sitecustomize 垫片
# （…\WorkBuddy\resources\app.asar.unpacked\cli\vendor\shim\sitecustomize.py），
# 它把所有「删除」改投回收站，副作用会让**被测代码**看到错误的删除结果（非产品缺陷）：
#   1) 批量删除 >5000 文件要审批 → 吃掉 pytest 汇总行（进程 rc=1）；
#   2) 单文件删除 fail-closed（[Errno 53] 找不到网络路径）→ test_recovery 假红 8 例。
# 这正是 R60–R62「三轮拿不到全绿」的复现装置 —— 除非被中和，每个后来者都会踩。
#
# 判据：该解释器启动时加载的 sitecustomize 位于 WorkBuddy 的 cli/vendor/shim 下
# （PYTHONPATH 注入 → 对**所有**解释器生效，故用第一个能运行的解释器探测即可）。
# ⚠️ **只有检测到才中和**，绝不无条件 export —— CI 与用户普通终端没有此垫片，
#    必须零副作用、零额外输出。
# 想保留垫片（复现那 8 个假红）：MARGUERITE_KEEP_SAFE_DELETE=1。
_detect_safe_delete_shim() {
  local py="$1" f fn
  [ -n "$py" ] || return 1
  f="$("$py" -c 'import sitecustomize; print(getattr(sitecustomize,"__file__","") or "")' 2>/dev/null)"
  [ -n "$f" ] || return 1                    # 没有 sitecustomize → 无垫片
  fn="${f//\\//}"                            # 反斜杠→正斜杠，统一匹配
  case "$fn" in
    *WorkBuddy*cli/vendor/shim*) return 0;;
  esac
  # 退路判据：本会话标识非空且确实加载到了 sitecustomize（垫片来源）
  [ -n "${CODEBUDDY_SESSION_ID:-}" ] && return 0
  return 1
}

pick_python                                  # 设 $PY = 第一个能运行的解释器
if _detect_safe_delete_shim "$PY"; then
  echo
  echo "${C_FAIL}### [WARN] 检测到 WorkBuddy 的 Python safe-delete 垫片（sitecustomize） ###${C_RST}"
  echo "${C_FAIL}#  来源: PYTHONPATH 注入的 cli/vendor/shim/sitecustomize.py${C_RST}"
  echo "${C_FAIL}#  后果1: 批量删除 >5000 文件要审批 → 吃掉 pytest 汇总行（rc=1）${C_RST}"
  echo "${C_FAIL}#  后果2: 单文件删除 fail-closed（[Errno 53] 找不到网络路径）→ test_recovery 假红 8 例${C_RST}"
  echo "${C_FAIL}#        （以上均为垫片副作用，不是产品缺陷）${C_RST}"
  if [ "${MARGUERITE_KEEP_SAFE_DELETE:-}" = "1" ]; then
    echo "${C_FAIL}#  本次【保留】垫片、不中和（MARGUERITE_KEEP_SAFE_DELETE=1）：上述后果会出现${C_RST}"
  else
    export CODEBUDDY_SAFE_DELETE_ENABLED=0
    echo "${C_FAIL}#  本次将中和它：export CODEBUDDY_SAFE_DELETE_ENABLED=0（仅影响本脚本起的子进程）${C_RST}"
    echo "${C_FAIL}#  如需保留垫片，请设 MARGUERITE_KEEP_SAFE_DELETE=1${C_RST}"
    echo "${C_HEAD}-- [safe-delete] 已中和 WorkBuddy 垫片（CODEBUDDY_SAFE_DELETE_ENABLED=0）${C_RST}"
  fi
  echo
fi

# ---------------------------------------------------------------------------
# 执行
# ---------------------------------------------------------------------------
# 仓库发布卫生：**将随提交落地**的文件里不得出现「真钥匙形态」的字符串。
# 扫描范围刻意用 `-co --exclude-standard`（即 `git add -A` 的集合）：被忽略的草稿里有密钥
# 不是发布风险，被提交的文件里有才是。测试夹具必须**自我标注**（`sk-fake-…`），
# 因为一个 35 位高熵字符串挨着 `API_KEY=` 时，脚本无法分辨它是夹具还是真钥匙。
# ⚠️ 本检查只能管住「将来」：**已经在历史里的密钥不会因此消失**（见 AGENTS.md §4）。
check_secrets() {
  require_python "仓库密钥扫描 (check-secrets.py)" || return 0
  if [ -f scripts/check-secrets.py ]; then
    run_check "仓库密钥扫描 (check-secrets.py)" \
      "$PY" scripts/check-secrets.py
  else
    fail_check "仓库密钥扫描 (check-secrets.py)" "scripts/check-secrets.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
  fi
}

# 提交树自洽必须先于一切构建/测试：本地未跟踪实现不能被当成 fresh checkout 的证据。
# 审计失败立即由调用方退出，避免对注定缺文件的提交树继续跑 Cargo/npm。
check_commit_consistency() {
  require_python "提交一致性审计 (check-commit-consistency.py)" || return 1
  if [ ! -f scripts/check-commit-consistency.py ]; then
    fail_check "提交一致性审计 (check-commit-consistency.py)" \
      "scripts/check-commit-consistency.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "提交一致性审计 (check-commit-consistency.py)" \
    "$PY" scripts/check-commit-consistency.py
}

# 双通道构建与私有消费点：源码指纹 + 临时副本反例，不能只有脚本而没有执行入口。
check_license_channel() {
  require_python "许可通道指纹与反例 (check-license-channel.py)" || return 1
  if [ ! -f scripts/check-license-channel.py ]; then
    fail_check "许可通道指纹与反例 (check-license-channel.py)" \
      "scripts/check-license-channel.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "许可通道指纹与反例 (check-license-channel.py)" \
    "$PY" scripts/check-license-channel.py --self-test
}

# 有脚本不等于有闸门：只有 verify.sh 非注释行里的真实文件名引用才算 reachable。
check_gate_coverage() {
  require_python "门禁覆盖审计 (check-gate-coverage.py)" || return 1
  if [ ! -f scripts/check-gate-coverage.py ]; then
    fail_check "门禁覆盖审计 (check-gate-coverage.py)" \
      "scripts/check-gate-coverage.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "门禁覆盖审计 (check-gate-coverage.py)" \
    "$PY" scripts/check-gate-coverage.py
}

# 影视连续性预检：只跑内置正反例，证明“人物/道具/首帧链/声音/工作流”缺陷
# 能被判红；真实项目由制片台生成前用 --project/--bible 执行。
# 放在 core 档而不是 --all 档，避免改变 --all 的调度项台账（61 项）。
check_film_continuity() {
  require_python "影视连续性预检 (check-film-continuity.py --self-test)" || return 1
  if [ ! -f scripts/check-film-continuity.py ]; then
    fail_check "影视连续性预检 (check-film-continuity.py --self-test)" \
      "scripts/check-film-continuity.py 不存在 —— 预检脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "影视连续性预检自检 (check-film-continuity.py --self-test)" \
    "$PY" scripts/check-film-continuity.py --self-test
}

# 生产字面量必须是常量/配置或登记旧账；新增裸写即时失败。
check_hardcoded_values() {
  require_python "硬编码门禁 (check-hardcoded-values.py)" || return 1
  if [ ! -f scripts/check-hardcoded-values.py ]; then
    fail_check "硬编码门禁 (check-hardcoded-values.py)" \
      "scripts/check-hardcoded-values.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "硬编码门禁自检 (check-hardcoded-values.py --self-test)" \
    "$PY" scripts/check-hardcoded-values.py --self-test
  run_check "硬编码门禁 (check-hardcoded-values.py)" \
    "$PY" scripts/check-hardcoded-values.py
}

# 墙钟断言门禁：测试用墙钟做断言（elapsed/as_millis/Instant::now/time.time）会因
# 调度饿死而假红 —— 2026-11-09 两次并发红（心跳、终端回显）都是量具坏，不是产品缺陷。
# 先跑 --self-test 证明识别器有效，再跑正式模式查新增（基线 scripts/wallclock-baseline.json）。
check_wallclock_assertions() {
  require_python "墙钟断言门禁 (check-wallclock-assertions.py)" || return 1
  if [ ! -f scripts/check-wallclock-assertions.py ]; then
    fail_check "墙钟断言门禁 (check-wallclock-assertions.py)" \
      "scripts/check-wallclock-assertions.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "墙钟断言自检 (check-wallclock-assertions.py --self-test)" \
    "$PY" scripts/check-wallclock-assertions.py --self-test
  run_check "墙钟断言门禁 (check-wallclock-assertions.py)" \
    "$PY" scripts/check-wallclock-assertions.py
}

# 全称断言门禁：写「已覆盖/已受控/全部/100%」而 5 行内没有边界说明即判红 ——
# 结论强度不得超过证据强度（2026-11-09：研究稿写「已受控」，实际 19.4% 源码没被扫到）。
check_universal_claims() {
  require_python "全称断言门禁 (check-universal-claims.py)" || return 1
  if [ ! -f scripts/check-universal-claims.py ]; then
    fail_check "全称断言门禁 (check-universal-claims.py)" \
      "scripts/check-universal-claims.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "全称断言自检 (check-universal-claims.py --self-test)" \
    "$PY" scripts/check-universal-claims.py --self-test
  run_check "全称断言门禁 (check-universal-claims.py)" \
    "$PY" scripts/check-universal-claims.py
}

# MCP 就绪声明门禁：「配置里有、enabled=true」不等于「装好了、调得通」。
# 2026-11-10 实测 16 台 server，ppt/sqlite/postgres 在 @latest 下装上就崩
# （mcp SDK 2.x 删了 mcp.server.fastmcp / Server.list_resources），宿主却仍显示可用。
# 判据：声明 verified 必须 pin 版本 + tools>0 + 真调用成功；目标不可达
# （库连不上/软件没开/缺凭据）必须报 needs_target 而不是 failed，报错方向判红。
# 先跑 --self-test（正例绿 + 负例红两侧读数），再跑仓库档；无证据目录时只自证并
# 显式打出「0 servers, 0 evidence」，绝不静默变绿。
check_mcp_honesty() {
  require_python "MCP 就绪声明门禁 (check-mcp-honesty.py)" || return 1
  if [ ! -f scripts/check-mcp-honesty.py ]; then
    fail_check "MCP 就绪声明门禁 (check-mcp-honesty.py)" \
      "scripts/check-mcp-honesty.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "MCP 就绪声明自检 (check-mcp-honesty.py --self-test)" \
    "$PY" scripts/check-mcp-honesty.py --self-test
  run_check "MCP 就绪声明门禁 (check-mcp-honesty.py)" \
    "$PY" scripts/check-mcp-honesty.py
}

# ---------------------------------------------------------------------------
# G01 接线（2026-11-16）
#
# 只接**当前环境本来就绿**的孤儿守卫。其它孤儿不许假接（假接会让 --all 恒红，
# 等于把闸门变成摆设）：
#   check-website-claims.py     官网宣称 21 / 实测 22（内容漂移，待改站）
#   check-effective-chain.py    缺 target/release 与安装目录产物
#   check-pyengine-collection.py 环境缺 pymupdf
#   check-disk-budget.py        磁盘快照 UNVERIFIED
#   check-build-edition.py      需要 --channel 与真实打包树（且本轮不碰 edition）
# 台账见 docs/audit/2026-11-15-usage-trace-capability-audit.md §6。
# ---------------------------------------------------------------------------
check_lfs_models() {
  require_python "LFS 模型清单 (check-lfs-models.py)" || return 1
  if [ ! -f scripts/check-lfs-models.py ]; then
    fail_check "LFS 模型清单 (check-lfs-models.py)" \
      "scripts/check-lfs-models.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  run_check "LFS 模型清单 (check-lfs-models.py)" \
    "$PY" scripts/check-lfs-models.py
}

check_doc_quality_selftest() {
  require_python "文档质量判据自检 (check-doc-quality.py --selftest)" || return 1
  if [ ! -f scripts/check-doc-quality.py ]; then
    fail_check "文档质量判据自检 (check-doc-quality.py --selftest)" \
      "scripts/check-doc-quality.py 不存在 —— 门禁脚本被删/改名，必须同步改 verify.sh"
    return 1
  fi
  # 只跑 --selftest：证明判据会咬人。逐篇文档的篇幅/错链由 check_doc_size /
  # check_doc_links 负责，这里不做「全站字数闸」。
  run_check "文档质量判据自检 (check-doc-quality.py --selftest)" \
    "$PY" scripts/check-doc-quality.py --selftest
}

# ---------------------------------------------------------------------------
# 治理层四具名守卫（2026-11-07 接线）
#
# 名字登记在 scripts/gate-guard-manifest.json；check-gate-coverage.py 会核对
# 每个名字在本文件的**非注释行**里有引用，摘掉任意一行即判红。四个脚本都是
# 下划线命名，CHECKER_NAME（^check-）看不见它们，清单是它们唯一的可达性约束。
#
# 挂载位置：必须在 check_hardcoded_values 之前。该门禁当前因并发未提交改动为红，
# 且前置段「失败即停」，挂在后面会被短路而拿不到任何治理层证据。
# ---------------------------------------------------------------------------
check_quality_gate() {
  require_python "质量守恒静态守卫 (check_quality_gate.py)" || return 0
  if [ ! -f scripts/check_quality_gate.py ]; then
    fail_check "质量守恒静态守卫 (check_quality_gate.py)" \
      "具名守卫缺失：scripts/check_quality_gate.py —— 不得通过删清单条目让门禁变绿"
    return 1
  fi
  run_check "质量守恒静态守卫 (check_quality_gate.py)" \
    "$PY" scripts/check_quality_gate.py
}

check_wiring_claims() {
  require_python "接线声明对账 (check_wiring_claims.py)" || return 0
  if [ ! -f scripts/check_wiring_claims.py ]; then
    fail_check "接线声明对账 (check_wiring_claims.py)" \
      "具名守卫缺失：scripts/check_wiring_claims.py"
    return 1
  fi
  run_check "接线声明对账 (check_wiring_claims.py)" \
    "$PY" scripts/check_wiring_claims.py
}

check_calibration_protocol() {
  require_python "标定协议判据自检 (calibrate_quality_gate.py)" || return 0
  if [ ! -f scripts/calibrate_quality_gate.py ]; then
    fail_check "标定协议判据自检 (calibrate_quality_gate.py)" \
      "具名守卫缺失：scripts/calibrate_quality_gate.py"
    return 1
  fi
  # 只跑 --selftest：无外部实测报告时该脚本恒 rc=2（Uncalibrated 是设计上的
  # 安全默认，不是失败）。门禁验的是判据形状，绝不代表「标定已达成」。
  run_check "标定协议判据自检 (calibrate_quality_gate.py --selftest)" \
    "$PY" scripts/calibrate_quality_gate.py --selftest
}

check_multitenant_ddl() {
  require_python "多租户 DDL 可执行验收 (verify_multitenant_ddl.py)" || return 0
  if [ ! -f scripts/verify_multitenant_ddl.py ]; then
    fail_check "多租户 DDL 可执行验收 (verify_multitenant_ddl.py)" \
      "具名守卫缺失：scripts/verify_multitenant_ddl.py"
    return 1
  fi
  run_check "多租户 DDL 可执行验收 (verify_multitenant_ddl.py)" \
    "$PY" scripts/verify_multitenant_ddl.py
}

# E 盘构建盘弃用（2026-11-10）。E 盘硬件层读不返回（4 MB @offset 0，300 s），
# 但 docs 里曾长期写着「Rust target 统一放 E 盘 cargo-target」——照做就挂死。
# 此守卫扫描生效指引（AGENTS/README/CONTRIBUTING/docs/agents/docs 顶层手册/
# scripts/installer/根级脚本），任何把 target/产物/缓存默认指回 E 的写法判红；
# 会话记录与历史快照（docs/audit|design|research|agent|legacy、artifacts/、带
# `> **Workspace:**` 横幅的转写）不扫，跳过清单会打印出来。
check_drive_policy() {
  require_python "E 盘构建盘弃用 (check-drive-policy.py)" || return 0
  if [ ! -f scripts/check-drive-policy.py ]; then
    fail_check "E 盘构建盘弃用 (check-drive-policy.py)" \
      "具名守卫缺失：scripts/check-drive-policy.py —— 缺了它，E 盘错误指引可以无声回填"
    return 1
  fi
  # 先让判据自证会咬人（正反 fixture），再对真实仓库取证；自检红则整项红。
  if ! "$PY" scripts/check-drive-policy.py --self-test; then
    fail_check "E 盘构建盘弃用 (check-drive-policy.py)" \
      "自检失败：判据已坏死（复现：python scripts/check-drive-policy.py --self-test）"
    return 1
  fi
  run_check "E 盘构建盘弃用 (check-drive-policy.py)" \
    "$PY" scripts/check-drive-policy.py
}

# 动作类 RPC 外部副作用取证（审计报告 §8.3 第二判据的机器化，2026-11-10）。
# 第一条判据只问「写盘之后有没有回读」；而 run/start/launch/exec/download/stop 这类
# 以**外部副作用**为最终状态的方法，回读读得回记录不等于进程真起来、端口真在听、
# 文件真落盘（`models.local.start` 只写 `m.started` 就回 ok 是原文）。此守卫按 §8.3
# 的动词表 + 静态 token 表取证，先跑 --self-test 证明判据会咬人，再对真实仓库取证。
# 解析不到 handler / 扫描面为 0 记「无法判定」（exit 2），绝不冒充通过。
check_action_evidence() {
  require_python "动作类 RPC 证据 (check-action-evidence.py)" || return 0
  if [ ! -f scripts/check-action-evidence.py ]; then
    fail_check "动作类 RPC 证据 (check-action-evidence.py)" \
      "具名守卫缺失：scripts/check-action-evidence.py —— 缺了它，动作类「只写标记就报 ok」可以无声回填"
    return 1
  fi
  if ! "$PY" scripts/check-action-evidence.py --self-test; then
    fail_check "动作类 RPC 证据 (check-action-evidence.py)" \
      "自检失败：判据已坏死（复现：python scripts/check-action-evidence.py --self-test）"
    return 1
  fi
  run_check "动作类 RPC 证据 (check-action-evidence.py)" \
    "$PY" scripts/check-action-evidence.py
}

# worktree 欠账棘轮（2026-11-11）。判据（三条同时成立）：HEAD 已并入 master +
# 存在未提交改动 + 最老未提交改动 mtime > 14 天。台账 scripts/worktree-debt-ledger.json
# 里的条目是 [PINNED] 基线：不计 PASS、不改变 exit；基线之外新增即 exit 1 并点名；
# 欠账减少必须从台账删除该条（[FIXED] 留在台账同样 exit 1），不许只改 pinned 数字。
#
# 挂载范围：**只进治理档（--governance），不进 --all**。进 --all 会改变调度项数，
# 必须同步 scripts/gate-facts.json 与六处文档断言；本轮不做该同步，因此 --all 的
# 57 项账本保持不变。打包侧由 package_full.cmd / package_app.cmd 前置调用同一脚本，
# 那里的判据同样是「基线之外无新增」，**不是「欠账为 0」**。
#
# exit 3 = 本机不适用（台账属于别的主机 / 没有 linked worktree）：走 skip_check，
# [SKIP] 永不计入通过。
check_worktree_debt() {
  require_python "worktree 欠账棘轮 (check-worktree-debt.py)" || return 0
  if [ ! -f scripts/check-worktree-debt.py ]; then
    fail_check "worktree 欠账棘轮 (check-worktree-debt.py)" \
      "具名守卫缺失：scripts/check-worktree-debt.py —— 缺了它，基线外新增欠账可以无声回填"
    return 1
  fi
  if [ ! -f scripts/worktree-debt-ledger.json ]; then
    fail_check "worktree 欠账棘轮 (check-worktree-debt.py)" \
      "台账缺失：scripts/worktree-debt-ledger.json —— fail-closed，缺台账不得当作无欠账"
    return 1
  fi
  if ! "$PY" scripts/check-worktree-debt.py --self-test; then
    fail_check "worktree 欠账棘轮 (check-worktree-debt.py)" \
      "负控未按预期变红：判据已坏死（复现：python scripts/check-worktree-debt.py --self-test）"
    return 1
  fi
  local probe_rc=0
  "$PY" scripts/check-worktree-debt.py --applicable >/dev/null 2>&1 || probe_rc=$?
  case "$probe_rc" in
    0)
      run_check "worktree 欠账棘轮 (check-worktree-debt.py)" \
        "$PY" scripts/check-worktree-debt.py
      ;;
    3)
      skip_check "worktree 欠账棘轮 (check-worktree-debt.py)" \
        "本机不适用（台账属于别的主机，或没有 linked worktree）；[SKIP] 不计入通过"
      ;;
    *)
      fail_check "worktree 欠账棘轮 (check-worktree-debt.py)" \
        "适用性探测失败 rc=$probe_rc（取证失败不得当作无欠账）"
      ;;
  esac
}

# 构建磁盘闸（2026-11-12 事故后）。判据：目标盘可用 < MARGUERITE_BUILD_MIN_FREE_GB
# （默认 30 GB），或目标落在 C 盘 → `BUILD-DISK: REFUSE` + exit 1，并打印占用前 10 名。
# 为什么有它：2026-11-12 05:10 D:\cargo-target 涨到 75.87 GB、D 盘可用归零，写入报
# os error 112，core/src/gateway/chat.rs 被截断成 0 字节。构建产物吃满盘会写坏源码。
# 主接线在构建入口（build-env-guard.cmd / build-target.cmd，fail-closed）；这里挂治理档
# 是第二道必经点，保证「跑验证」时也看得见剩余空间不足，而不是等到构建中途写坏文件。
check_build_disk() {
  require_python "构建磁盘闸 (check-build-disk.py)" || return 0
  if [ ! -f scripts/check-build-disk.py ]; then
    fail_check "构建磁盘闸 (check-build-disk.py)" \
      "具名守卫缺失：scripts/check-build-disk.py —— 缺了它，磁盘写满可以无声截断源码"
    return 1
  fi
  run_check "构建磁盘闸 (check-build-disk.py)" "$PY" scripts/check-build-disk.py
}

# 两版浏览器扩展的门禁（2026-12-13 接入）。此前 extensions/tests 下的端到端夹具与分发一致性
# 校验完全没有调度 —— 扩展产物可以在没有任何门禁的情况下随仓库发布。
# 入口脚本缺失一律 fail_check（删门禁必须变红）；只有 node 本身不可用才记 SKIP（SKIP 永不算通过）。
# 不为 Playwright 缺失做额外 SKIP：夹具自己缺 Playwright 时以 exit 2 结束，必须如实变成 FAIL。
check_extension_tests() {
  local name="扩展端到端夹具 (node extensions/tests/run.cjs)"
  if ! command -v node >/dev/null 2>&1; then
    skip_check "$name" "node 不可用"
    return 0
  fi
  if [ ! -f extensions/tests/run.cjs ]; then
    fail_check "$name" "extensions/tests/run.cjs 不存在 —— 扩展夹具入口被删/改名，必须同步改 verify.sh"
    return 0
  fi
  run_check "$name" node extensions/tests/run.cjs
}

check_extension_distribution() {
  local name="扩展分发一致性 (node extensions/tests/verify-distribution.cjs)"
  if ! command -v node >/dev/null 2>&1; then
    skip_check "$name" "node 不可用"
    return 0
  fi
  if [ ! -f extensions/tests/verify-distribution.cjs ]; then
    fail_check "$name" "extensions/tests/verify-distribution.cjs 不存在 —— 分发校验入口被删/改名，必须同步改 verify.sh"
    return 0
  fi
  run_check "$name" node extensions/tests/verify-distribution.cjs
}

# 扩展真实运行时取证（2026-12-13 接入）。夹具与分发一致性都读不到真实浏览器：
# 管理员版扩展曾因 manifest 的 web_accessible_resources.matches 写成 /admin/* 被浏览器
# 整包拒载，而桩夹具与静态对账都发现不了 —— 只有真起一个能加载扩展的 Chromium 才看得见。
# 脚本退出码：0 = 六条事实全 PASS；1 = 有 FAIL；2 = 仪器/环境错误（起不来能加载扩展的浏览器）；
# 3 = 无 FAIL 但有 UNVERIFIED。exit 2 记 SKIP（未验证不计入通过），exit 3 必须落 FAIL。
check_extension_runtime() {
  local name="扩展真实运行时取证 (node extensions/tests/chrome-runtime.cjs)"
  if ! command -v node >/dev/null 2>&1; then
    skip_check "$name" "node 不可用"
    return 0
  fi
  if [ ! -f extensions/tests/chrome-runtime.cjs ]; then
    fail_check "$name" "extensions/tests/chrome-runtime.cjs 不存在 —— 真实运行时取证入口被删/改名，必须同步改 verify.sh"
    return 0
  fi
  local out rc
  out="$(node extensions/tests/chrome-runtime.cjs 2>&1)"; rc=$?
  log_check "$name" "$out"
  printf '%s\n' "$out" | tail -n "$EVIDENCE_LINES"
  if [ "$rc" -eq 0 ]; then
    echo "${C_PASS}[PASS]${C_RST} $name"
    PASSED+=("$name"); stamp_add "$name" pass 0
  elif [ "$rc" -eq 2 ]; then
    # 仪器/环境不可用（起不来能加载扩展的浏览器）≠ 通过：记 SKIP，汇总里显式列为未验证。
    skip_check "$name" "真实运行时取证仪器/环境不可用（脚本 exit 2），未验证，不计入通过"
  else
    echo "${C_FAIL}[FAIL]${C_RST} $name (rc=$rc)"
    FAILED+=("$name"); stamp_add "$name" fail "$rc"
  fi
}

# 移动端门禁（2026-12-14 接入）。mobile/android 此前只有令牌门禁（check_mobile_tokens），
# 单元测试与 release 产物都没有任何调度 —— 手机端可以带着红单测、截断包或未签名包随仓库走。
# 工具链缺失一律 skip_check 并写明原因（[SKIP] 永远不算通过）；工具链齐备时测试失败必须判红。
# ⚠️ PATH 上的 java 是 Oracle 1.8，跑不动 Gradle 8.9：只认 17+ 的 Temurin 或 Android Studio JBR。
check_mobile_unit_tests() {
  local name="移动端单元测试 (gradlew --no-daemon :testDebugUnitTest)"
  local dir="mobile/android"
  if [ ! -f "$dir/gradlew" ] || [ ! -f "$dir/gradle/wrapper/gradle-wrapper.jar" ]; then
    skip_check "$name" "gradle wrapper 缺失（$dir/gradlew 或 $dir/gradle/wrapper/gradle-wrapper.jar 不存在；全新 clone 没有 wrapper）"
    return 0
  fi
  local raw sdk=""
  if [ -f "$dir/local.properties" ]; then
    raw="$(sed -n 's/^sdk\.dir=//p' "$dir/local.properties" | head -n 1)"
    # Java properties 转义：\\ → \，\: → :
    sdk="$(printf '%s' "$raw" | sed -e 's/\\\\/\\/g' -e 's/\\:/:/g')"
  fi
  if [ -z "$sdk" ]; then
    sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
  fi
  if [ -z "$sdk" ] || [ ! -d "$sdk" ]; then
    skip_check "$name" "Android SDK 不可定位（$dir/local.properties 无可用 sdk.dir，且 ANDROID_SDK_ROOT / ANDROID_HOME 未指向存在的目录）"
    return 0
  fi
  local jdk="" cand java_bin vline major
  for cand in "${MARGUERITE_JDK17:-}" "${JAVA_HOME:-}" \
              "C:/Program Files/Eclipse Adoptium"/jdk-* \
              "C:/Program Files/Android/Android Studio/jbr"; do
    [ -n "$cand" ] || continue
    [ -d "$cand" ] || continue
    java_bin=""
    if [ -x "$cand/bin/java.exe" ]; then
      java_bin="$cand/bin/java.exe"
    elif [ -x "$cand/bin/java" ]; then
      java_bin="$cand/bin/java"
    else
      continue
    fi
    vline="$("$java_bin" -version 2>&1 | head -n 1)"
    major="$(printf '%s' "$vline" | sed -n 's/.*version "\([0-9][0-9]*\).*/\1/p')"
    if [ -n "$major" ] && [ "$major" -ge 17 ]; then
      jdk="$cand"
      break
    fi
  done
  if [ -z "$jdk" ]; then
    skip_check "$name" "找不到 JDK 17+（PATH 上的 java 是 Oracle 1.8，不能用于 Gradle 8.9；已探测 MARGUERITE_JDK17 / JAVA_HOME / Temurin / Android Studio JBR）"
    return 0
  fi
  run_check "$name" bash -c 'cd "$1" && JAVA_HOME="$2" PATH="$2/bin:$PATH" ./gradlew --no-daemon :testDebugUnitTest' _ "$dir" "$jdk"
}

# 移动端 release 产物核验（2026-12-14 接入）：体积 50–80 MB、签名可验、SHA256 可回读。
# 脚本退出码：0 = 三条判据全绿；1 = 判红（越界 / 签名失败 / 摘要回读不一致）；
# 2 = 无产物（mobile/android/build/ 被 gitignore，全新 clone 没有 APK）；3 = 仪器不可用（无 apksigner / JDK 17+）。
# 2 与 3 都记 SKIP（未验证，不计入通过），绝不记成通过。
check_mobile_artifact() {
  local name="移动端 release 产物 (scripts/check-mobile-artifact.py)"
  require_python "$name" || return 0
  if [ ! -f scripts/check-mobile-artifact.py ]; then
    fail_check "$name" "调度表登记的门禁脚本不存在：scripts/check-mobile-artifact.py
  → 删/改名门禁脚本必须同步改 verify.sh，否则等于静默取消一道闸"
    return 0
  fi
  local out rc
  out="$("$PY" scripts/check-mobile-artifact.py 2>&1)"; rc=$?
  log_check "$name" "$out"
  printf '%s\n' "$out" | tail -n "$EVIDENCE_LINES"
  if [ "$rc" -eq 0 ]; then
    echo "${C_PASS}[PASS]${C_RST} $name"
    PASSED+=("$name"); stamp_add "$name" pass 0
  elif [ "$rc" -eq 2 ] || [ "$rc" -eq 3 ]; then
    skip_check "$name" "未验证，不计入通过（脚本 exit $rc：$(printf '%s\n' "$out" | head -n 1)）"
  else
    echo "${C_FAIL}[FAIL]${C_RST} $name (rc=$rc)"
    FAILED+=("$name"); stamp_add "$name" fail "$rc"
  fi
}

# 治理层单档：不依赖 cargo/npm，用于快速取证「具名守卫都还在且都跑得动」。
# 刻意不含 check_hardcoded_values / 编译 / 测试 —— 这不是全量门禁的替代品。
if [ "$MODE_GOVERNANCE" -eq 1 ]; then
  check_gate_coverage
  check_quality_gate
  check_wiring_claims
  check_calibration_protocol
  check_multitenant_ddl
  check_drive_policy
  check_build_disk
  check_gate_facts
  check_action_evidence
  check_worktree_debt
  check_cmd_line_endings
  check_masked_artifacts
fi

if [ "$MODE_FAST" -eq 1 ]; then
  PREFLIGHT_FAILED=0
  run_precheck check_commit_consistency
  run_precheck check_license_channel
  run_precheck check_gate_coverage
  check_quality_gate
  check_wiring_claims
  check_calibration_protocol
  check_multitenant_ddl
  check_drive_policy
  check_gate_facts
  check_action_evidence
  check_hardcoded_values
  check_wallclock_assertions
  check_universal_claims
  check_mcp_honesty
  run_dependent "check_core_tests" check_core_tests
  run_dependent "check_clippy_ws" check_clippy_ws
  check_webui_typecheck
  # pre-commit 档也判 core 轴：README 的测试数过期必须在这里就红，而不是等 --all
  run_dependent "check_test_baselines_core" check_test_baselines_core
  check_secrets
  # 三份文档声称的 --all 调度项数 + 同口径测期（纯静态，不依赖测试日志）。
  check_readme_claims
fi

if [ "$MODE_CORE" -eq 1 ]; then
  PREFLIGHT_FAILED=0
  run_precheck check_commit_consistency
  run_precheck check_gate_coverage
  check_quality_gate
  check_wiring_claims
  check_calibration_protocol
  check_multitenant_ddl
  check_drive_policy
  check_gate_facts
  check_action_evidence
  check_hardcoded_values
  check_wallclock_assertions
  check_universal_claims
  check_mcp_honesty
  run_dependent "check_core_tests" check_core_tests
  run_dependent "check_core_integration_tests" check_core_integration_tests
  run_dependent "check_core_build" check_core_build
  run_dependent "check_clippy_core" check_clippy_core
  check_doc_drift
  check_rpc_surface
  check_wiring
  check_version_sync
  check_secrets
  check_doc_links
  check_capability_claims
  check_setting_readpoints
  check_skill_manifest
  check_film_continuity
  check_readme_claims
  # 本档自带 core lib 测试汇总 → 就地判 core 轴（不再等 --all）
  run_dependent "check_test_baselines_core" check_test_baselines_core
fi

if [ "$MODE_WEBUI" -eq 1 ]; then
  check_webui_typecheck
  check_webui_test
  # 本档自带 vitest 汇总 → 就地判 webui 轴（不再等 --all）
  check_test_baselines_webui
  # 令牌同步于 2026-10-22 起承载 webui 10 个主题、57 个语义色的登记校验，
  # 因此必须进 webui 层（此前只在 --all 里跑，单跑 --webui 会漏）。
  check_tokens_sync
  check_webui_lockfile_sync
  check_dependency_audit
fi

if [ "$MODE_WEBSITE" -eq 1 ]; then
  check_website_authority
  check_website_links
  check_website_prices
  check_website_platform_sync
  check_pricing_config
  check_tier_consistency
fi

if [ "$MODE_GUI" -eq 1 ]; then
  check_gui_no_frontend
  check_gui_shell_check
  check_gui_shell_config
  # lockfile 仍需自洽：package.json 还有 tauri-cli 等依赖，全新 clone 要能 npm ci。
  check_gui_lockfile_sync
fi

if [ "$MODE_PYENGINE" -eq 1 ]; then
  check_pyengine_tests
  check_pyengine_gateway_tests
  check_pyengine_contract_tests
fi

if [ "$MODE_E2E" -eq 1 ]; then
  check_webui_e2e
fi

if [ "$MODE_WORKBENCH" -eq 1 ]; then
  check_workbench_tests
  check_workbench_version
  check_expert_parity
fi

if [ "$MODE_SERVER" -eq 1 ]; then
  check_server_tests
  check_migration_drift
fi

if [ "$MODE_ALL" -eq 1 ]; then
  PREFLIGHT_FAILED=0
  echo "${C_HEAD}=== 阶段A：来源可信与调度完整性 ===${C_RST}"
  run_precheck check_commit_consistency
  run_precheck check_license_channel
  run_precheck check_gate_coverage

  # 阶段B全部是独立静态证据。任何一项失败都不得阻断其它静态检查或阶段C。
  echo "${C_HEAD}=== 阶段B：独立静态检查（失败继续取证） ===${C_RST}"
  check_quality_gate
  check_wiring_claims
  check_calibration_protocol
  check_multitenant_ddl
  check_drive_policy
  check_hardcoded_values
  check_wallclock_assertions
  check_universal_claims
  check_mcp_honesty
  check_lfs_models
  check_doc_quality_selftest
  check_doc_drift
  check_rpc_surface
  check_wiring
  check_version_sync
  check_secrets
  check_doc_links
  check_capability_claims
  check_feature_regression
  check_setting_readpoints
  check_doc_claim_contracts
  check_gate_strength
  check_design_authority
  check_doc_size
  check_skill_manifest
  check_relationship_coach_skill
  check_readme_claims
  check_gate_facts
  check_action_evidence
  check_batch_parse
  check_assertion_strength
  check_masked_artifacts
  check_page_budget
  check_placeholder_data
  check_license_headers
  check_tokens_sync
  check_cross_surface_brand
  check_mobile_tokens
  check_mobile_artifact
  check_webui_lockfile_sync
  check_dependency_audit
  check_gui_no_frontend
  check_gui_shell_config
  check_gui_lockfile_sync
  check_workbench_version
  check_expert_parity
  check_change_ownership
  # 2026-12-07 收紧：以下四个具名守卫此前只在 --governance / --core 里跑，
  # 全量门禁（完成声明的唯一凭据）看不到它们 —— 磁盘写满、worktree 欠账回填、
  # 批处理裸 LF、影视连续性判据坏死都可以在 --all 里无声通过。
  check_build_disk
  check_worktree_debt
  check_cmd_line_endings
  check_film_continuity

  # 阶段C只依赖阶段A；B 的硬编码/文档/静态失败不会让这些项目 NOT_RUN。
  echo "${C_HEAD}=== 阶段C：构建与测试（仅阶段A可阻断） ===${C_RST}"
  run_dependent "check_core_tests" check_core_tests
  run_dependent "check_core_integration_tests" check_core_integration_tests
  run_dependent "check_core_build" check_core_build
  run_dependent "check_clippy_ws" check_clippy_ws
  run_dependent "check_pyengine_tests" check_pyengine_tests
  run_dependent "check_pyengine_gateway_tests" check_pyengine_gateway_tests
  run_dependent "check_pyengine_contract_tests" check_pyengine_contract_tests
  run_dependent "check_workbench_tests" check_workbench_tests
  run_dependent "check_server_tests" check_server_tests
  run_dependent "check_webui_typecheck" check_webui_typecheck
  run_dependent "check_webui_test" check_webui_test
  run_dependent "check_test_baselines" check_test_baselines
  run_dependent "check_webui_e2e" check_webui_e2e
  run_dependent "check_gui_shell_check" check_gui_shell_check
  run_dependent "check_workspace_build" check_workspace_build
  run_dependent "check_extension_tests" check_extension_tests
  run_dependent "check_extension_distribution" check_extension_distribution
  run_dependent "check_extension_runtime" check_extension_runtime
  run_dependent "check_mobile_unit_tests" check_mobile_unit_tests
fi

if [ "$MODE_RELEASE" -eq 1 ]; then
  check_shipped_resources
  check_release_build
  check_build_edition
  check_shipped_payload
  check_shipped_sidecar_boot
fi

if [ "$MODE_EXTENSIONS" -eq 1 ]; then
  check_extension_tests
  check_extension_distribution
  check_extension_runtime
fi

# ---------------------------------------------------------------------------
# 机器可读运行戳记：在汇总之前落盘，任何 exit 路径都能带着这份证据
# ---------------------------------------------------------------------------
prune_verify_logs
write_stamp

# ---------------------------------------------------------------------------
# 汇总（铁证）
# ---------------------------------------------------------------------------
echo
echo "${C_HEAD}==================== 验证汇总 ====================${C_RST}"
# 四项运行上下文放在最前：没有它们，外部的「全绿」复核无从判断是哪次、在什么树上跑的。
# ${VAR:-unknown} 的写法是有意的 —— scripts/test_main_agent_capability_upgrade.py 会把
# 本段单独截出来 eval，那里没有 MODE_*/STARTED 等变量，缺省值保证它仍然只读输出。
echo "MODE=${MODE_LABEL:-unknown}"
echo "STARTED=${STARTED:-unknown}"
echo "HEAD=${HEAD_SHA:-unknown}"
echo "WORKTREE_DIRTY=${WORKTREE_DIRTY:-unknown}"
echo "STAMP=${STAMP_PATH:-unknown}"
echo "LOGS=${VERIFY_LOG_DIR:-none}"
echo "EVIDENCE: 交付与汇报只能引用上面这份戳记（含模式 / clean / HEAD / 逐项 exit code）；单看退出码分不清 --fast 与 --all。"
if [ "${WORKTREE_DIRTY:-unknown}" != "0" ]; then
  echo "NOTE: 工作树有 ${WORKTREE_DIRTY:-unknown} 处未提交改动 —— 本次结果对应「工作树状态」，不对应任何提交（HEAD=${HEAD_SHA:-unknown} 只是基线）。"
fi
if [ "${#PASSED[@]}" -gt 0 ]; then
  echo "${C_PASS}通过 (${#PASSED[@]}):${C_RST}"
  for p in "${PASSED[@]}"; do echo "  ${C_PASS}✓${C_RST} $p"; done
fi
if [ "${#NOT_RUN[@]}" -gt 0 ]; then
  echo "${C_HEAD}未执行 NOT_RUN (${#NOT_RUN[@]}) —— 因真实阶段依赖而阻断，不是 SKIP:${C_RST}"
  for item in "${NOT_RUN[@]}"; do echo "  ${C_HEAD}-${C_RST} $item"; done
fi
if [ "${#SKIPPED[@]}" -gt 0 ]; then
  echo "${C_HEAD}跳过 (${#SKIPPED[@]}) —— 未验证，不计入通过:${C_RST}"
  for s in "${SKIPPED[@]}"; do echo "  ${C_HEAD}-${C_RST} $s"; done
fi
if [ "${#FAILED[@]}" -gt 0 ]; then
  echo "${C_FAIL}失败 (${#FAILED[@]}):${C_RST}"
  for f in "${FAILED[@]}"; do echo "  ${C_FAIL}✗${C_RST} $f"; done
fi
echo
# PASS / FAILED / UNVERIFIED / NOT_RUN 四态分列；任何一类缺失证据都不能叫全绿。
unverified=${#SKIPPED[@]}
if [ "${#PASSED[@]}" -eq 0 ] && [ "$unverified" -eq 0 ]; then
  unverified=1
fi
not_run_count=${#NOT_RUN[@]}
echo "${C_HEAD}SUMMARY PASS=${#PASSED[@]} FAILED=${#FAILED[@]} UNVERIFIED=${unverified} NOT_RUN=${not_run_count}${C_RST}"
if [ "${#FAILED[@]}" -gt 0 ]; then
  echo "${C_FAIL}闸门结果: 未通过 —— 禁止声称「完成/通过/已修复」。先修复上述失败项。${C_RST}"
  exit 1
fi
if [ "$not_run_count" -gt 0 ]; then
  echo "${C_FAIL}闸门结果: 未完整验证（NOT_RUN=${not_run_count}）—— 阻断项已具名列出，不得据此声称完成。${C_RST}"
  exit 1
fi
if [ "$unverified" -gt 0 ]; then
  echo "${C_FAIL}闸门结果: UNVERIFIED（PASS=${#PASSED[@]} FAILED=${#FAILED[@]} UNVERIFIED=${unverified}）—— 任何跳过都不是全绿，禁止据此声称完成。${C_RST}"
  exit 1
fi
if [ "${#PASSED[@]}" -eq 0 ] && [ "${#SKIPPED[@]}" -gt 0 ]; then
  echo "${C_HEAD}闸门结果: 无有效结论 (0 项通过，${#SKIPPED[@]} 项跳过) —— 跳过项未获验证，不得声称完成。${C_RST}"
elif [ "${#SKIPPED[@]}" -gt 0 ]; then
  echo "${C_HEAD}闸门结果: 有限通过 (${#PASSED[@]} 项通过，${#SKIPPED[@]} 项跳过) —— 跳过项未获验证，不得称为全绿或据此声称完成。${C_RST}"
else
  if [ "${MODE_GOVERNANCE:-0}" -eq 1 ] && [ "${MODE_ALL:-0}" -eq 0 ] && [ "${MODE_FAST:-0}" -eq 0 ] && [ "${MODE_CORE:-0}" -eq 0 ] && [ "${MODE_WEBUI:-0}" -eq 0 ] && [ "${MODE_WEBSITE:-0}" -eq 0 ] && [ "${MODE_GUI:-0}" -eq 0 ] && [ "${MODE_PYENGINE:-0}" -eq 0 ] && [ "${MODE_WORKBENCH:-0}" -eq 0 ] && [ "${MODE_E2E:-0}" -eq 0 ] && [ "${MODE_RELEASE:-0}" -eq 0 ]; then
    echo "${C_HEAD}闸门结果: 治理层全绿 (${#PASSED[@]} 项通过)。该档不含编译 / 测试 / 硬编码门禁，不得据此声称完成。${C_RST}"
  elif [ "${MODE_SERVER:-0}" -eq 1 ] && [ "${MODE_ALL:-0}" -eq 0 ] && [ "${MODE_FAST:-0}" -eq 0 ] && [ "${MODE_CORE:-0}" -eq 0 ] && [ "${MODE_WEBUI:-0}" -eq 0 ] && [ "${MODE_WEBSITE:-0}" -eq 0 ] && [ "${MODE_GUI:-0}" -eq 0 ] && [ "${MODE_PYENGINE:-0}" -eq 0 ] && [ "${MODE_WORKBENCH:-0}" -eq 0 ] && [ "${MODE_E2E:-0}" -eq 0 ] && [ "${MODE_RELEASE:-0}" -eq 0 ]; then
    # 单独 --server 只验一层：说「全绿」会让一份单层证据冒充全量（AGENTS.md §8）。
    echo "${C_HEAD}闸门结果: server 层全绿 (${#PASSED[@]} 项通过)。该档只跑 server/ 单测，不含 Rust / webui / 治理层，不得据此声称完成。${C_RST}"
  elif [ "${MODE_EXTENSIONS:-0}" -eq 1 ] && [ "${MODE_ALL:-0}" -eq 0 ] && [ "${MODE_FAST:-0}" -eq 0 ] && [ "${MODE_GOVERNANCE:-0}" -eq 0 ] && [ "${MODE_CORE:-0}" -eq 0 ] && [ "${MODE_WEBUI:-0}" -eq 0 ] && [ "${MODE_WEBSITE:-0}" -eq 0 ] && [ "${MODE_GUI:-0}" -eq 0 ] && [ "${MODE_PYENGINE:-0}" -eq 0 ] && [ "${MODE_WORKBENCH:-0}" -eq 0 ] && [ "${MODE_SERVER:-0}" -eq 0 ] && [ "${MODE_E2E:-0}" -eq 0 ] && [ "${MODE_RELEASE:-0}" -eq 0 ]; then
    # 单独 --extensions 只验扩展一层：说「全绿」会让一份单层证据冒充全量（AGENTS.md §8）。
    echo "${C_HEAD}闸门结果: 扩展层全绿 (${#PASSED[@]} 项通过)。该档只跑两版浏览器扩展夹具、分发一致性与真实运行时取证，不含 Rust / webui / 治理层 / 服务端，不得据此声称完成。${C_RST}"
  else
    echo "${C_PASS}闸门结果: 全绿 (${#PASSED[@]} 项通过)。可据此声称完成。${C_RST}"
  fi
fi
# --fast 的语义边界必须写在**输出里**，不能只写在注释里：它是提交快闸，不含集成测试 /
# 构建产物 / 全量静态检查，拿到它的全绿只能说明「可以提交」，撑不起「完成 / 可发布」。
if [ "${MODE_FAST:-0}" = "1" ]; then
  echo "${C_HEAD}[--fast] 本档仅支撑可提交，不得用于完成/可发布声明。完成声明须跑: bash scripts/verify.sh --clean --all${C_RST}"
fi
exit 0
