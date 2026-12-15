# 06 · 三个 Python 栈

## 1. `pyengine/` —— Python 引擎侧车

### 1.1 定位与元数据

- 包名 `opensquilla`，版本 `0.5.2`，`requires-python = ">=3.12"`，Apache-2.0（`pyengine/pyproject.toml:2-16`）。
- 描述：microkernel Python agent runtime with MCP-native tools and multi-channel messaging。
- 入口脚本（`:103-105`）：`opensquilla = "opensquilla.cli.main:app"`、`gateway = "opensquilla.cli.main:gateway_app"`。
- 构建后端：hatchling + 自定义 hook（`:107-113`）。

### 1.2 源码结构（`pyengine/src/opensquilla/`，1104 个 `.py`，工作树；HEAD 跟踪 1091）

36 个顶层子包：`agents` `application` `artifact_acceptance` `channels` `chat` `cli` `compat` `contracts` `contrib` `dist` `engine` `eval` `gateway` `health` `identity` `mcp` `mcp_server` `memory` `migration` `observability` `office` `onboarding` `persistence` `plugins` `provider` `recovery` `safety` `sandbox` `scheduler` `search` `session` `skills` `squilla_router` `tools` `uninstall`。

### 1.3 网关 HTTP/WS 面（`src/opensquilla/gateway/app.py`）

| 路由 | 方法 | 处理函数 |
|---|---|---|
| `/` | GET | `root`（重定向到 `config.control_ui.base_path`） |
| `/health` `/healthz` `/api/health` `/api/healthz` | GET | `health`（`{"ok": true, "status": "live"}`，`:167`） |
| `/ready` `/readyz` | GET | `ready`（`:173`，含事件循环活性自证 `loop_last_tick` 与 `code_stale`） |
| `/api/config` | GET | `api_config`（`:204`，dispatch `config.get`） |
| `/api/sessions` | GET | `api_sessions`（`:212`，dispatch `sessions.list`） |
| `/api/chat` | POST | `api_chat`（`:236`，dispatch `chat.send`，同源校验） |
| `/api/chat/history` | GET | `api_chat_history` |
| `/api/agents` | GET | `api_agents` |
| `/api/cron` | GET | `api_cron` |
| `/api/system/status` | GET | `api_system_status`（`:261`，报配置中的 provider id 而非 wire 后端类） |
| `/api/system/update` | GET | `api_system_update` |
| `/api/system/shutdown` | POST | `api_system_shutdown`（同源） |
| `/api/desktop/identity` `/api/desktop/shutdown` | POST | 同源 |
| `/api/usage` | GET | `api_usage` |
| `/api/v2/sandbox/policy` | GET | `api_sandbox_policy_get` |
| `/api/channels/status` `/logout` `/pairings` | GET/POST | 渠道面 |
| `/api/approvals` `/api/approvals/settings` `/api/approvals/resolve` | GET/POST | 审批面 |
| `/api/elevated-mode` | POST | 提权（同源） |
| `/ws` | WS | `ws_endpoint` |

路由表在 `app.py:795-843`。跨源请求在 handler 前被 `request_origin_allowed` 拒绝（403 `FORBIDDEN_ORIGIN`，`:150-163`）；无 `Origin` 头（curl / 桌面客户端）与同源 Web UI 请求放行。

### 1.4 Rust 侧如何调用它（`core/src/pyengine/`）

| 文件 | 关键符号/职责 |
|---|---|
| `mod.rs` | 模块头声明：子进程生命周期（spawn / 健康探测 / 优雅停止 / 崩溃重启指数退避）、统一命令行、环境传递、客户端、事件桥；**侧车只监听 `127.0.0.1`**（`:10`） |
| `sidecar.rs` | `PyEngineStatus`（`:144`：`Stopped` `Starting` `Running` `Restarting` `Failed` `Degraded`）、`SidecarConfig`（`:156`）、`SidecarConfig::detect`（`:170`）、`bundled_python_candidates`（`:202`，安装包内置 `resources/python/python.exe` 优先于系统 Python）、`detect_python`（`:218`，要求 ≥3.12）、`detect_pyengine_src`（需含 `opensquilla/cli/main.py`，`:283-285`；可用 `MARGUERITE_PYENGINE_SRC` 指定，`:335`）、`free_loopback_port` |
| 实际 spawn 命令 | `sidecar.rs:1625-1651`：`python -m opensquilla.cli.main gateway run --bind 127.0.0.1 --port <port> [--debug]`，注入 `PYTHONPATH=<pyengine_src>`、`OPENSQUILLA_HOME`、`OPENSQUILLA_GATEWAY_TOKEN` |
| `client.rs` | `PyGatewayClient`：转发 §5.2 方法组到 Python 网关 WS |
| `event_bridge.rs` | 订阅侧车 WS event 帧并 emit 到 Rust `EventBus` |
| `auth.rs` | `load_or_create_token` / `write_python_home_token`：与 Rust 网关共享同一 SSOT token |
| `memfence.rs` | 侧车内存围栏（Windows JobObject `JobMemoryLimit`） |

⚠️ `core/src/pyengine/mod.rs:5` 的模块头示例写的是 `python -m Marguerite.cli.main gateway run`，而实际 spawn 用的是 `opensquilla.cli.main`（`sidecar.rs:1626`）——**以代码为准**。

单实例约束：Python 侧车对同一 profile 是单实例（`OPENSQUILLA_PROFILE_IN_USE`），第二次 `gateway run` 会立刻退出（`sidecar.rs:366-379`、`:989`、`:1072`）。

### 1.5 构建与测试

- **装不上、也构建不出 wheel/sdist**（`docs/agents/02-build-and-test.md:82-83`）：`hatch_build.py` 的 `initialize()` 要求 `src/opensquilla/gateway/static/dist` 存在且通过 `verify_dist()`，否则 `raise RuntimeError`；sdist 分支还会读上游 `opensquilla-webui/`。因此**不要写 `pip install -e pyengine`**。
- 测试不需要安装该包：`[tool.pytest.ini_options] pythonpath = ["src"]`（`pyproject.toml:168`）足够。
- `tests/__init__.py` 必须存在（多处跨文件 `from tests.unit...` import），删掉会让收集从 20588 掉到 20539 并产生 21 个错误（`docs/agents/02-build-and-test.md:65`）。
- pytest 配置（`:158-186`）：`testpaths = ["tests"]`、`asyncio_mode = "auto"`、`norecursedirs`、15 个 marker（`llm` `llm_smoke` `llm_costly` `llm_tools` `llm_embedding` `llm_reasoning` `llm_gateway` `llm_image` `llm_router_acc` `agent_context_boundary` `local_golden` `webui_browser` `tui_real_terminal` `live_channel` `live_search`）。
- 45 个用例模块被 `tests/conftest.py` 显式拒绝收集（`_SCAFFOLDING_GROUPS` 41 个 + `_INHERITED_GROUPS` 4 个），终端汇总标注 `SKIPPED (not verified)`（`docs/agents/02-build-and-test.md:67-81`）。
- 门禁三层：`tests/unit`（按 marker 排除网络/LLM/浏览器/真实终端）+ `tests/test_gateway` + 契约族 `tests/test_{ci,migrations,sandbox,onboarding,tools,recovery}`（`scripts/verify.sh:2302-2306`）。
- `pyengine/migrations/`（99 个文件）由 `yoyo-migrations` 管理（`pyproject.toml:50`）。

### 1.6 依赖（`pyproject.toml:21-65`）

运行时（节选）：`starlette>=1.9,<2` `uvicorn[standard]>=0.54,<1` `pydantic>=2.14,<3` `pydantic-settings` `sqlmodel` `sqlalchemy>=2.1,<3` `anyio` `httpx` `websockets` `aiosqlite` `apscheduler` `pyyaml` `sqlite-vec` `html2text` `readability-lxml` `beautifulsoup4` `cachetools` `pdfplumber` `pillow` `croniter` `yoyo-migrations` `questionary` `python-docx` `python-pptx` `openpyxl` `pypdf` `reportlab` `lark-oapi` `python-telegram-bot` `dingtalk-stream` `qq-botpy` `cryptography` `duckduckgo-search`。
可选组：`dev`（pytest / pytest-asyncio / mypy / ruff）、`mcp`、`msg`、`memory`（tiktoken / jieba）、`recommended`（含 numpy / lightgbm / scikit-learn / onnxruntime / tokenizers）、`matrix`、`matrix-e2e`、`document-extras`、`swebench`。

## 2. `workbench/` —— 独立子项目

### 2.1 定位

文件智能 + LLM 实验台 + 智能体循环。`workbench/README.md:1-5` 明确它是「融合根」，版本单一来源是 `VERSION`（实测 `1.1.0`）。

三条容易误判的事实（`AGENTS.md` §1）：

1. **不是** Rust 引擎的第五个前端 —— `marguerite_workbench` 在 core/tui/webui/gui 里 0 引用，它经 `core_bridge` 桥接核心 store。
2. 有**自己的版本线**（1.1.0），与引擎 0.2.25 独立；`packaging/check_version_sync.py` 只管本子项目三处（VERSION / backend api.py / frontend package.json）。
3. **会随提交发布**（`git ls-files workbench` = 117）。

### 2.2 后端（`backend/marguerite_workbench/`，23 个 `.py`）

| 文件 | 职责 |
|---|---|
| `engine.py` | `Workbench`（`:24`）：`workspace` + `data_dir` + `MemoryEngine`（`memory.jsonl`）+ `KnowledgeBase`（`kb.jsonl`）+ `FileIntel`；**刻意不 import web 框架**（`:9-11`） |
| `api.py` | FastAPI 应用（端口 8011，`:1`）：`lifespan`（`:54`）建 `Workbench` + `EventBus` 挂 `app.state`；`app = FastAPI(..., version="1.1.0")`（`:71`）；`include_router(gelab_router)`（`:73`）；CORS 默认 localhost-only（`:80-95`，`MARGERITE_CORS_ALLOW_ALL` 显式放开且同时去掉 credentials）；`wb` 依赖（`:98`）；文件接口 `/api/files/load`、`/api/files/{file_id:path}` 等 |
| `cli.py` | `python -m marguerite_workbench <command> <verb>`；输出契约镜像 core CLI（`--json` → `{ok,data,meta}`，`meta` 带 `cmd`/`duration_ms`；ASCII `[OK]/[WARN]/[FAIL]`；`NO_COLOR`）；退出码 `EXIT_OK=0` `EXIT_RUNTIME=1` `EXIT_USAGE=2` `EXIT_NOT_FOUND=3` `EXIT_REJECTED=4`（`:49-53`）；`DEFAULT_HOST=127.0.0.1` `DEFAULT_PORT=8011`（`:56-57`）；表驱动 `VERBS` |
| `core_bridge.py` | `Backend` 枚举（`:76`，含 `CORE_SQLITE = "CoreSqlite"`）、`SqliteMemoryBackend`（`:148`，CoreSqlite 与 Local 仅库路径不同、schema 一致）、`_tokenize` `embed` `cosine` |
| `agentloop.py` `llm.py` `llmlab`（`gelab/`）`ttc.py` | 智能体循环、LLM 客户端、实验台、TTC |
| `experts.py` `expert_teams.py` | 专家角色/模式/团队（`analyze` `get_role` `list_roles` `list_modes` `list_teams` `analyze_with_mode` `chat_with_experts`） |
| `file_intel.py` `kb.py` `memory.py` | 文件智能、知识库、记忆引擎 |
| `harness.py` | adapters + dispatch |
| `research.py` `security.py` `studio_index.py` `task_board.py` `events.py` `config.py` `models.py` `_compat.py` | 研究、安全、Studio 索引、任务看板、事件、配置、模型、fastapi↔starlette 兼容层 |

`_compat.install()`（`api.py:23-25`）必须在任何 FastAPI app 构造前运行：把 fastapi 0.115 仍发出的 `on_startup`/`on_shutdown` 翻译给 starlette ≥1.0（已移除该参数）。

### 2.3 前端（`frontend/`）

React 18 + zustand 4 + Vite 7 + TypeScript（`workbench/frontend/package.json`）：`dev` = `vite`、`build` = `tsc && vite build`、`typecheck` = `tsc --noEmit`。开发时 `http://localhost:5173` 代理 `/api` → `:8011`。

### 2.4 打包与门禁

- `packaging/package_workbench.py`（构建 → 暂存 → 真启动验证 → zip 到 `workbench/dist/`）、`packaging/check_version_sync.py`（三处版本漂移）、`packaging/consolidate_layout.py`（一次性迁移，留档）。
- 门禁：`bash scripts/verify.sh --workbench` = `check_workbench_tests` + `check_workbench_version` + `check_expert_parity`（`scripts/verify.sh:2312-2316`）。
- 后端依赖（`backend/marguerite_workbench/requirements.txt`）：`fastapi>=0.110` `uvicorn[standard]>=0.27` `pydantic>=2.7` `pygments>=2.17` `httpx>=0.27` `pytest>=8.0`。
- 测试：`backend/marguerite_workbench/tests/` 13 个 `.py` 文件（`workbench/README.md:14` 写「71 个离线测试」，本次未运行，数字未证实）。

## 3. `server/` —— 授权 + 多租户 + ERP

### 3.1 元数据与依赖

- `VERSION` = `1.0.0`。
- `requirements.txt` 全 `==` 钉版：`fastapi==0.159.1` `starlette==1.9.0` `pydantic==2.14.1` `httpx==0.28.1` `httpcore==1.0.9` `certifi==2026.10.23` `uvicorn==0.54.0` `pytest==9.1.1` `cryptography==50.0.2` `python-multipart==0.0.32` `segno==1.6.6` `PyMySQL==1.2.4` `sqlglot==30.35.0` `tzdata==2026.6`。
- **fastapi 与 starlette 必须成对升级**（`requirements.txt:16-34`）：旧 fastapi + 新 starlette 会在导入期炸 `TypeError: Router.__init__() got an unexpected keyword argument 'on_startup'`。

### 3.2 应用（`server/app/`）

`main.py`：

| 位置 | 内容 |
|---|---|
| `:259` | `create_app()`：`Settings` → `Database` → 启动迁移（`MARGUERITE_AUTO_MIGRATE`）→ `ensure_owner` → `FastAPI(title="Marguerite Site API", docs_url=None, redoc_url=None, openapi_url=None)` |
| `:291-307` | 三个异常处理器：`ApiError`（`/v1/` 面遵循 OpenAI 错误结构）、`RequestValidationError`、`HTTPException` |
| `:309` | `GET /api/site/links`（声明可用控制台入口） |
| `:323` | `GET /api/health`（含 db 探活，失败回 503） |
| `:336` | `GET /api/session`（官网顶栏公开会话探测，未登录返回匿名态） |
| `:353` / `:365` | `GET` / `POST /api/admin/payment-config`（密钥只写本机 `.env`，不回传明文） |
| `:673-715` | `include_router`：`extended` `license` `billing_admin` `governance` `governance_user` `guardian` `admin_ops` `admin_access` `gateway` `commerce` `market` `eco`；条件挂载 `multitenant` `account` `relay` `finance` `erp`（均 `prefix="/api/v1"`） |
| `:816-821` | 静态挂载：`/admin` `/account` `/gateway` `/market-admin` `/eco-admin` `/store-admin` |
| `:732-770` | 管理控制台访问控制（`/api/admin/`、`/admin/*`、`/admin/key` 的未授权 / MFA / cookie-bearer 处理） |

子包（`server/app/`）：`billing`（accounts / admin_api / coupons / features / migrate / quota_ledger / receipts / recharge_bonus / referrals / state / tier_gate / trials）、`commerce`、`ecosystem`、`erp`（api / inventory / master / orders / payments / permissions / reports / xlsx）、`gateway`（api / auth / channel / channels / db / identity / metering / pricing / secrets / store）、`governance`（engine / l1scan / router / rules / selfcheck / store）、`guardian`（adapters / agents / audit / contract / douyin / fallback / fara_7b_selfcheck / finance / memory / orchestrator / pricing_ingest / probe / registry / review / router / security_ops / selfcheck / selfcheck_opensource / subagents / tools / tools_skyvern / tools_strix / tools_trendradar）、`harness`（attribution / coverage / handover / phases）、`marketplace`、`multitenant`（admin / api / audit / auth / base_url / db / device / memberships / payments / postgres_verify / quality / quality_boundary / quota / resources / util / wechat_pay）、`pricing`（engine / fx / price_cards / selfcheck）、`repo_wiki`（cards / scan）、`script_batch`（runner）。

多租户 cookie 名：`marguerite_mt_access` / refresh cookie（`app/multitenant/api.py:35-40` 附近，本次未逐行核对）。

### 3.3 测试与门禁

- `server/tests/`：92 个 `.py` 文件。
- 门禁：`bash scripts/verify.sh --server` = `check_server_tests`（`scripts/verify.sh:2318-2320`）；依赖缺失或 fastapi↔starlette 组合不兼容时记 `[SKIP]` 并打印重装命令（`docs/agents/02-build-and-test.md:55-61`）。
- `requirements.txt:12` 记录「期望 76 passed」（2026-11-09 实测），本次未运行。

## 4. 三者关系

| | pyengine | workbench | server |
|---|---|---|---|
| 被 Rust 引擎引用 | 是（`core/src/pyengine/` 桥接 + 网关方法前缀代理） | 否（0 引用，经 `core_bridge` 桥接核心 SQLite） | 否（独立 HTTP 服务） |
| 端口 | 动态空闲回环端口（`free_loopback_port`） | 8011 | 由部署决定（`uvicorn`） |
| 版本线 | 0.5.2（`opensquilla`） | 1.1.0 | 1.0.0 |
| 随提交发布 | 是（3140 个已跟踪文件） | 是（117） | 是（334） |
| 进门禁 | `--pyengine`（三层）+ `--all` | `--workbench`（3 项）+ `--all` | `--server`（1 项）+ `--all` |

## 5. 未证实 / 边界

- 未运行任何 pytest；所有测试数字（71 / 76 / 834 / 4445 等）均来自 `docs/agents/02-build-and-test.md` 与 `requirements.txt` 的历史记录。
- `pyengine/src/opensquilla` 各子包的内部 API 未逐个展开（本次只读了 `gateway/app.py` 与 `pyproject.toml`）。
- `server/app` 各子包的路由清单未逐个枚举（只读了 `main.py` 的挂载点）。
