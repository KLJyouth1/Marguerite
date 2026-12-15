# pyengine 审计报告

> 审计对象：`pyengine/`（Python 侧车 OpenSquilla 微内核），scope 清单 3155 条，见 `audit/full-scan-2026-12-05/scopes/pyengine.txt`。
> 审计方式：**只读**（read / rg / git status / git diff / Get-FileHash）。未运行任何 cargo/npm/pytest/verify.sh/构建，未修改仓库任何文件（本报告除外），未 kill 任何进程。
> 仓库事实：分支 `muse-bridge`，HEAD `55c28b78`；`pyengine/` 下未提交改动 **16 条**（4 改 + 12 未跟踪），详见 §4。

## 1. 范围与方法

### 1.1 规模与分类（全部 3155 个 scope 条目均已分类，0 未读）

| 维度 | 数字 | 来源 |
|---|---|---|
| scope 条目 | **3155**（本地全部存在，0 缺失） | 逐条 `stat` 校验 |
| 字节 | 115.2 MB（含 onnx/pkl/bin/pdf 等二进制） | 逐条统计 |
| `.py` | **2525 个 / 1,089,934 行** | 逐文件行数 |
| 非 `.py` | 630 个（`.json` 267、`.md` 186、`.mjs` 66、`.toml` 36、`.txt` 14、`.sse` 12、`.sh` 7、二进制 13） | 扩展名统计 |
| 其中 vendored skills | `skills/bundled/` 95 个 `.py` / 25,748 行；另有 82 个 `.md` 技能说明 | 目录统计 |
| 其中 vendored 路由模型 | `squilla_router/models/v4.2_phase3_inference/` 16 个 `.py` / 2353 行 + onnx/pkl 权重 | 目录统计 |
| 其中测试 | `pyengine/tests/` 1386 个 `.py` / 580,774 行（`test_*.py` 1348 个） | 目录统计 |
| 真正属于产品代码 | 约 **1028 个文件 / 481,059 行**（排除 tests、bundled、路由模型） | 派生 |

按子系统（行数，含测试）：

| 子系统 | 文件 | 行数 |
|---|---|---|
| `gateway/` | 127 | 89,987 |
| `skills/`（含 bundled） | 347 | 82,426 |
| `engine/` | 88 | 62,454 |
| `cli/` | 216 | 53,420 |
| `squilla_router/` | 55 | 50,375 |
| `provider/` | 60 | 44,922 |
| `tools/` | 60 | 35,403 |
| `sandbox/` | 85 | 34,404 |
| `session/` | 20 | 21,310 |
| `memory/` | 45 | 17,138 |
| `recovery/` | 14 | 16,936 |
| `channels/` | 28 | 16,021 |
| `migration/` | 8 | 11,598 |

### 1.2 阅读档位（如实）

| 档位 | 数量 | 说明 |
|---|---|---|
| **deep**（读完关键执行路径，结论可直接复现） | **15** | `gateway/asyncio_utils.py`(全文)、`gateway/rpc/registry.py`(核心 189–355)、`gateway/studio.py`(ffmpeg/路由关键段)、`gateway/uploads.py`(限额+路由 470–560)、`gateway/websocket.py`(写队列/断连/预认证)、`gateway/boot.py`(生命周期/任务/日志)、`gateway/design.py`(IO+重试)、`session/storage.py`(连接/迁移/压缩归档)、`sandbox/path_aliases.py`(全文)、`sandbox/path_validation.py`(约 300/385 行)、`sandbox/sensitive_paths.py`(kill switch)、`http_retry.py`(全文)、`persistence/migrator.py`(458–720)、`engine/pricing.py`(未提交 diff)、`webui/scripts/check-rpc-contract.mjs`(全文, 跨 scope 取证)、`core/src/gateway/methods.rs`(100–280/1640–1684/4100–4160, 跨 scope 取证) |
| **medium**（读过接口/结构/关键段） | **41** | `gateway/rpc/__init__.py`、`scopes.py`、`app.py`、`middleware.py`、`auth.py`、`task_runtime.py`(头 120)、`studio_render.py`、`studio_edl/workflow/budget`(符号+调用)、`rpc_memory_import.py`、`channels/command_registry.py`、`session/compaction*.py`(符号)、`session/material_cleanup.py`、`session/manager.py`(压缩/锁)、`engine/session_lock.py`、`engine/runtime.py`(锁/压缩接入)、`memory/store.py`(嵌入缓存)、`gateway_client.py`、`provider/openai.py`(超时/重试/流)、`migration/orchestrator.py`、`tests/conftest.py`、`scripts/verify.sh`(--pyengine 块)、`.github/workflows/ci.yml`(pyengine job) 等 |
| **scan-only**（仅机器扫描/目录级判断） | **3099** | 其余全部：模式扫描 + 行数/存在性统计 + 目录级判断（含 skills/bundled 82 个 `.md`、squilla_router 权重、大多数 `rpc_*.py`） |
| 未读 | **0** | 所有 3155 条都有分类 |

### 1.3 检索手法

- 统计：Node 内联脚本（不写仓库）统计每个文件存在性/字节/行数、扩展名、子系统聚合。
- 结构：`rg -n "^class |^def |^    (async )?def"` 生成模块符号表；`Get-Content` + 行号切片读关键段。
- 模式：`TODO|FIXME|HACK|XXX`、`raise NotImplementedError`、`asyncio.create_task`/`add_done_callback`、多行 PCRE2 `except …: pass`、`time.sleep`、`subprocess.run/Popen`、`await request.body()/form()`、`pytest.skip/skipif/importorskip`。
- 契约：静态解析 `scopes.py` 的 `METHOD_SCOPES` vs 各 `rpc_*.py` 的 `register()/method()` 字面量；再解析 Rust `PY_ENGINE_PREFIXES / RUST_OWNED_METHODS / RUST_FIRST_METHODS / PY_FIRST_METHODS` 与 `"method" =>` 分派臂，做**双向可达性**比对。
- 未提交：`git status --porcelain -- pyengine`、`git diff --numstat -- pyengine`、`git diff` 逐块读。
- 副本漂移：`Get-FileHash -Algorithm SHA256` 对同名 `SKILL.md` 做哈希比对（bundled vs 仓库根 `skills/`）。

## 2. 结论摘要（按严重度）

1. **未发现可确认的 P0**（无未捕获 panic 路径、无已证实的数据损坏、无越权可达的鉴权绕过）。最接近 P0 的是 P1-1（HTTP 处理器里同步跑 ffmpeg，最长阻塞事件循环 600s）。
2. **P1 × 6**：事件循环阻塞（studio ffmpeg）、59% Python 测试不在任何门禁、后台任务句柄丢弃、视频价目表零调用方、未跟踪第三方量具即将入库、无上限请求体 + 上传先落盘后判限。
3. **网关 RPC 面是完好接线的**：306 条 `METHOD_SCOPES` 全部有 handler（`ops.*` 走前缀兜底），0 条"声明但无实现"；注册表在 boot 后加锁，晚注册会抛 `ScopeDriftError`。这一点与"Python 侧容易漏注册"的常见预期相反，**不是缺陷**。
4. **长跑风险集中在"磁盘/内存单调增长"而非崩溃**：`sessions.db` 全仓 0 处 `VACUUM`、无 `auto_vacuum`；压缩把行搬进 `compacted_transcript_entries` 且该表无清理；2 GB transcript 预算打满后表现为"新附件被拒"而不是优雅降级。
5. **背压/超时/限流/上传限额普遍到位**（WS 512 帧上限+同类淘汰+溢出强关、上传 30MB/300MB/MIME/sha256、`Retry-After` RFC 9110 解析、provider 流超时→非流兜底、shutdown 有界 drain）。这些是本次审计的**正面证据**，不应被后续报告误报成缺陷。
6. **契约门禁只校验方法名，不校验参数形状**；且 Rust 侧有"未实现即全量代理 Python"兜底，使"参数漂移"成为唯一无门禁的跨语言面。
7. **未提交的 studio 制片台是一个功能完整的半成品**（8 个新模块全部被 `studio.py` 引用、路由已挂 `/api/studio/*`、3 个新测试），但质量短板集中在它：同步 ffmpeg、死代码、未跟踪的 review-kit。
8. **vendored 技能副本基本无漂移**：103 个 bundled 目录与仓库根 `skills/` 只有 1 个同名（`chinese-official-writing`），且该对**确实漂移**（2361 vs 4963 字节，96 行差异）。
9. **测试卫生良好但门禁覆盖错位**：1348 个测试文件里只有约 554 个（41%）被 `verify.sh --pyengine` / CI 执行；`test_engine`(171)、`test_session`(39)、`test_cli`(47)、`test_channels`(45) 与根级 153 个文件从不运行。
10. **文档声称与实现基本一致**（本次抽查的 provider 重试、压缩归档、迁移 downgrade 守卫、上传限额、WS 背压均在代码中真实存在）。唯一"说了但没接线"的是 `video_price_per_second()`。

## 3. 发现清单

> 严重度：P0=崩溃/数据损坏/安全事故；P1=功能缺失或明显错误；P2=长期运行累积成故障；P3=质量。证据列均为可复核的 `路径:行号`（相对仓库根）。
> 说明：本 scope 未确认 P0，故下表从 P1 起。

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| PY-RT-01 | P1 | asyncio/阻塞 | `pyengine/src/opensquilla/gateway/studio.py:4737` | 异步路由 `project_assemble` 直接调用同步 `_ffmpeg_concat`（`studio.py:2085`，内部 `subprocess.run(..., timeout=600)` 于 `:2108`）；同类还有 `:4517`(`asset_disposition`)、`:4643`(`asset_frame`)、`:4347`(`assets`)、`:1775`(`_persist_asset`)、`:3602`(`_node_canvas`)，全部是 `async def`。对照：唯一正确的写法在 `studio_render.py:695`（`await asyncio.to_thread(execute_render,...)`） | 一次拼接/抽帧/转码 = 整个网关事件循环停转（最长 600s）：所有会话的 WS 流、RPC、心跳、审批事件全部冻结；桌面端/CLI 的看门狗会把"忙"误判为"挂死" | 全部改为 `await asyncio.to_thread(...)`（与 `studio_render.py:695` 同款），或把 ffmpeg 移到独立 worker；同时给 `/api/studio/*` 的 CPU/IO 操作加并发闸 |
| PY-TEST-01 | P1 | 门禁覆盖 | `scripts/verify.sh:1422,1453,1494` | pyengine 只有 3 条 pytest 调用：`tests/unit`(74 文件)、`tests/test_gateway`(218)、6 个契约目录(262) ≈ **554/1348 文件（41%）**；`.github/workflows/ci.yml:339-351` 明确"跑与开发者同一层 verify.sh --pyengine"，故 CI 同样只跑这 41% | `test_engine`(171 文件，含 agent 循环/超时/重试/压缩)、`test_session`(39)、`test_cli`(47)、`test_channels`(45)、`test_skills`(102)、根级 153 个测试**从不执行**；即 agent 与 compaction 的核心回归无门禁，长期改动可静默破坏 | 在 `verify.sh` 增一条 `check_pyengine_engine_tests`（`tests/test_engine tests/test_session tests/test_provider`，带同一 marker 排除），并修正 README/AGENTS 里"1280 个测试文件零门禁覆盖已关闭"的表述（`verify.sh:1402` 注释） |
| PY-RT-02 | P1 | asyncio/泄漏 | `pyengine/src/opensquilla/gateway/boot.py:4047,5002,2912` | `:4047` `create_background_task(emit_coro)`、`:5002` `create_background_task(preload_squilla_router_runtime(config))` 均**丢弃返回值**；`:2912` `sandbox_setup_task = ...` 为局部变量、函数返回后即不可达。helper 本身也不保引用（`asyncio_utils.py:71-83` 只 `return task`） | asyncio 对 Task 只持弱引用：无强引用时任务可能在 await 点被 GC 静默取消（"task 消失"），且 shutdown 时无法 cancel（对比 `:4954/4962/4981/5022` 的句柄都存进 `svc.*`） | 把这三个句柄挂到 `svc` 上并在 `GatewayServer.close` 里 cancel+await；或让 `create_background_task` 维护一个模块级 `set` 并在 done 回调里移除 |
| PY-BILL-01 | P1 | 被埋没能力 | `pyengine/src/opensquilla/engine/pricing.py:570-620` | 未提交新增 `VideoPrice`/`VIDEO_PRICING`/`video_price_per_second()`（16 条价目、按秒计价、`billing_on_failure` 语义），全仓 `rg` 只有 3 处命中且**全部在该文件内**（定义处），零调用方 | 视频生成的成本核算接不上这张表：`studio_budget` 用自己的一套 declared rate keys，两套价目并存 → 账单口径可能与目录价不一致，且这张表会腐烂 | 要么接进 `studio_budget`/usage ledger（`cost.basis` 已有 `catalog/catalog-prefix/unknown` 约定），要么删掉；不要留第三套价源 |
| PY-SUPPLY-01 | P1 | 供应链/半成品 | `pyengine/vendor/review-kit/` | `git status --porcelain -- pyengine` 显示 `?? pyengine/vendor/`；`pyengine/vendor/README.md:6-14,34` 自述为"作者本地项目逐字副本""许可未确认""仅当显式启用"，其中 `review_kit.py` 58,592 B、`spec_tool.py` 15,285 B | 下一 次 `git add -A` 会把**许可未确认**的第三方代码提交进发布树；且 `studio.py` 的 `review_kit_paths()` 会解析该路径，缺文件时是"诚实降级"（README 语），即审片能力在本机之外永远不可用 | 入库前走 `audit-third-party` 流程确认许可；否则移到 `.gitignore` 并在代码里只保留"外部注入路径"一种解析方式 |
| PY-API-01 | P1 | 网关/资源上限 | `pyengine/src/opensquilla/gateway/design.py:1399`、`gateway/memory_routes.py:37`、`gateway/search_routes.py:108` | 三处 `raw = await request.body()` 无长度上限（同目录 `app.py:238+` 的 `request.json()` 亦无 Content-Length 预检）；上传路径 `uploads.py:504` 先 `await request.form()`（Starlette 会先把 file part 落盘/spool）再在 `:530-543` 用 `read_cap+1` 判 30MB | 本机任意进程（或 guest 会话）POST 一个超大 body 即可让网关内存/临时盘暴涨；上传限额要"先收完再判"，只防住"存下来的那一份"，防不住"传进来的那一份" | 加一个 `MaxBodySizeMiddleware`（按 `Content-Length` + 流式计数，超限 413 并早断），上传路由在 `form()` 前先校验 Content-Length |
| PY-RPC-01 | P2 | 跨语言契约 | `webui/scripts/check-rpc-contract.mjs:127-168`、`core/src/gateway/methods.rs:1667-1683` | 契约门禁只把"方法名"集合做三向对账（`SUPPORTED_METHODS` ↔ Rust 分派臂/常量 ↔ `scopes.py`），**没有参数名/类型/形状校验**（`:146-160` 只做 set 合并）；Rust 侧在 `methods.rs:1673-1682` 还有"Rust 未实现但侧车在线 → 自动全量代理"兜底 | 参数漂移（Rust 传 `sessionKey`、Python 读 `session_key`）不会有任何门禁拦住，只会表现为"运行期某字段恒空/恒 400"；兜底代理还会把拼错的方法名送进侧车（回 `METHOD_NOT_FOUND` 而非 `NOT_IMPLEMENTED`），掩盖真因 | 为高频方法（sessions/chat/config/approvals/studio）建参数金样（两仓共用一份 JSON Schema 或 fixture），在 CI 里对"Rust 组包函数"与"Python 处理函数"做形状对账 |
| PY-RT-03 | P2 | asyncio/事件循环 | `pyengine/src/opensquilla/gateway/design.py:181-213`、`:1429-1760` | `_read_text_retry`/`_atomic_write_json` 是同步实现（`path.read_text`/`os.replace` + `time.sleep(0.005*(n+1))` / `0.004*(n+1)`），却被 12 个 `async def` 路由（`:1429 create_doc` … `:1741 export_tokens`）直接调用 | Windows 上多方同时改稿正是该重试存在的场景：一次写冲突最坏阻塞事件循环 ~264 ms（12 次退避和），期间所有 WS/RPC 停顿；并发写者越多，停顿越频繁 | 路由里 `await asyncio.to_thread(_atomic_write_json, ...)`；或改成 `anyio.to_thread.run_sync` 并去掉 `time.sleep` 改用异步退避 |
| PY-SES-01 | P2 | 无界增长/磁盘 | `pyengine/src/opensquilla/session/storage.py:1520-1522`、`:9601-9639` | 连接初始化只设 3 条 PRAGMA（WAL/foreign_keys/busy_timeout），**全仓 0 处 `VACUUM`/`auto_vacuum`/`wal_checkpoint`**（`rg VACUUM` 无命中）；压缩是把行 `_archive_transcript_entries` 后从 `transcript_entries` 删除（`:9601-9639`），归档表 `compacted_transcript_entries` 无任何 DELETE/retention | `sessions.db` 单调增长且删除不回收页：长期运营时备份/迁移/打开变慢；耗尽 2 GB `transcript_disk_budget_bytes`（`gateway/config.py:146`）后，按 `session/material_cleanup.py:5-6` 自述"最终会让每个新附件硬失败"——表现为"附件功能突然不可用" | 加 `PRAGMA auto_vacuum=INCREMENTAL` + 周期性 `PRAGMA incremental_vacuum`；给 `compacted_transcript_entries` 设 retention（如保留最近 N 次压缩/90 天）；预算接近阈值时先告警并触发清理 |
| PY-CTX-01 | P2 | 鉴权/脚枪 | `pyengine/src/opensquilla/gateway/rpc/registry.py:70-77` | `RpcContext.principal` 默认值 = `role="operator", scopes={"operator.admin"}, is_owner=True, authenticated=False`；生产代码有 3 处不带 principal 构造：`gateway/rpc_memory_import.py:956-960`、`:994-998`、`:1011-1015`。请求路径都显式传了 principal（`app.py:496-498`、`websocket.py:1198-1200`、`channels/command_registry.py:294-306`） | 当前不构成越权（那 3 处是 boot 恢复/维护内部调用），但默认值把"最弱身份"写成了"最强身份"：未来任何新调用点忘记传 principal，就静默获得 admin 权限，且不会有任何报错 | 默认改成最小权限（`viewer`/空 scopes）并让测试显式具名 admin；那 3 处内部调用改成显式 `Principal(role="system", ...)` |
| PY-WS-01 | P2 | 兼容性/私有 API | `pyengine/src/opensquilla/gateway/websocket.py:684-696` | `_evict_oldest_of_kind` 直接读写 `self._outbox._queue`（`asyncio.Queue` 私有 deque）并自行 `deque.remove`，注释承认"Manipulates asyncio.Queue._queue directly" | CPython 若改 `Queue` 内部（或换实现），背压淘汰会**静默失效**（不报错、只是不再淘汰），高负载下内存增长而无人察觉 | 用自实现的 `collections.deque` + `asyncio.Event` 替换 `Queue`，或包一层有 `evict(kind)` 语义的显式环形缓冲 |
| PY-CLI-01 | P2 | 无界增长 | `pyengine/src/opensquilla/gateway_client.py:77` | `self._recv_queue: asyncio.Queue[...] = asyncio.Queue()`（无 maxsize）；生产者在 `_listen` 里 `put`（`:242`），消费者只有显式 `recv_event`（`:205`） | CLI/TUI 客户端在长时间同步操作期间不消费事件时，帧在内存里无界堆积；侧车事件风暴（如 compaction/usage 批量事件）可让客户端 RSS 涨到 OOM | 给队列设上限（如 4096）+ 溢出策略（丢最旧 event 帧、保留 control 帧），与网关侧 `_enqueue_frame` 的分类淘汰保持一致 |
| PY-SKILL-01 | P2 | 副本漂移 | `skills/chinese-official-writing/SKILL.md` vs `pyengine/src/opensquilla/skills/bundled/chinese-official-writing/SKILL.md` | SHA256 不同；字节 4963 vs 2361；`Compare-Object` 96 行差异，bundled 版含 `description/when_to_use/provenance/metadata.opensquilla` frontmatter，仓库根版有更长的正文 | 同一技能两份内容：模型实际加载的是 bundled 版（`skills/bundled` 由 loader 扫描），仓库根那份是**死副本**，改动它不会有任何效果——正是"改了没反应"的经典坑 | 二选一：要么删仓库根副本，要么在 `verify.sh` 加一条"同名 SKILL.md 哈希必须一致"的守卫 |
| PY-DUP-01 | P2 | 迁移可维护性 | `pyengine/migrations/V010__meta_skill_runs.py` 与 `pyengine/migrations/V010__transcript_turn_usage.py` | 两个迁移同号 V010；迁移 ID 取全文件名 stem（`tests/test_ci/test_migration_v010.py:44` 断言 `"V010__meta_skill_runs" in applied`），故**当前不冲突**、按文件名排序应用 | 同号会被后来者误当作重复/可覆盖；一旦有人按"版本号"重排或合并（如 `V010` 去重），会静默跳过其中一个 → 老库缺列 | 重编成 V010a/V010b 或在文件头注释"同号不冲突，勿合并"，并让 `test_migrations` 断言"版本号唯一"（当前只断言 ID 唯一） |
| PY-OBS-01 | P2 | 日志无界 | `pyengine/src/opensquilla/gateway/config.py:2331-2332`、`gateway/boot.py:1876-1879` | `log_file_max_bytes: int = Field(default=5_000_000, ge=0)`、`backup_count = 3`；`boot.py` 用 `RotatingFileHandler(maxBytes=config.log_file_max_bytes, backupCount=...)` | 用户/配置把 `log_file_max_bytes` 设为 0（`ge=0` 允许）时 `RotatingFileHandler` 视为不轮转 → debug 日志无界增长，长跑机器磁盘被单个日志吃满 | 约束改成 `ge=1_000_000`，或值为 0 时显式 `skip` 并告警；同时在 `/api/system/status` 暴露当前日志尺寸与备份数 |
| PY-STUDIO-02 | P2 | 死代码/半成品 | `pyengine/src/opensquilla/gateway/studio_render.py:316` | `def run_ffmpeg(...)` 全仓 0 调用（`rg 'run_ffmpeg\('` 仅命中定义行）；真正执行在 `:349` 的另一份 `subprocess.run` | 两条 ffmpeg 执行路径只有一条被走：改超时/参数时容易只改到死的那条，形成"改了没效果" | 删掉 `run_ffmpeg`，或让 `:349` 复用它 |
| PY-SQL-01 | P2 | 静默吞异常 | `pyengine/src/opensquilla/memory/store.py:729-741` | 嵌入缓存写库失败 → `rollback` 后只 `logger.warning`，函数返回；同类 `:871/:933/:954` 也是 `except Exception: pass` | 向量缓存长期写失败（磁盘满/表缺失/锁竞争）时，检索会退化为全量重算：**功能不坏但慢到不可用**，且只有一个 warning 可查 | 把连续失败计数暴露到 health/diagnostics；连续 N 次失败后升 `ERROR` 并标记"缓存已死" |
| PY-TEST-02 | P3 | 测试质量 | `pyengine/tests/`（344 个文件含 `read_text()`；10 个 `*_static*` 测试） | 例：`tests/test_gateway/test_chat_static_assets.py`、`test_chat_view_static.py`、`test_health_view_static.py`、`test_control_ui_dist_resolution.py` 断言的是"源码/静态文件里出现某字符串"；`tests/` 里 5694 处 `unittest.mock/MagicMock/AsyncMock/monkeypatch` | 静态字符串断言不随行为回归而红：重命名/重构后"字符串还在、行为已坏"的用例会给假绿；mock 密度高使 `test_gateway` 的 218 个文件对真实并发/IO 的覆盖不足 | 把 `*_static*` 明确标注为"契约快照"并挪到单独 marker；对 WS/并发/存储路径补 3–5 个"不用 mock 的真 IO"的用例 |
| PY-SEC-01 | P3 | 安全开关 | `pyengine/src/opensquilla/sandbox/sensitive_paths.py:20-26,171-173` | `_DISABLED = os.environ.get("OPENSQUILLA_SENSITIVE_PATHS_DISABLED", "")`，命中即让 `is_sensitive_path`/`sensitive_path_in_text` 等 4 个出口直接返回 None | 一个环境变量就能整体关掉敏感路径（`.ssh`/`.aws`/私钥）拦截；若被写进打包脚本或用户 shell profile，安全边界静默消失 | 仅在 `edition.is_dev()` 下生效；生产构建忽略该变量；启动时若检测到该变量置位就打 `WARNING` 到 status |
| PY-BOOT-01 | P3 | 异常日志噪声 | `pyengine/src/opensquilla/asyncio_utils.py:52-68` | monkey-patch `ProactorBasePipeTransport._call_connection_lost`，把 `ConnectionResetError` 吞成 `pass` | 这里吞的是**所有** Proactor 连接重置（不止注释说的 benign 两项），Windows 上真正的连接异常可能失去唯一线索 | patch 里加判别（比对 `_PROACTOR_CALLBACK_PATTERNS`，函数已写好却未使用），非白名单异常继续抛出 |
| PY-DOC-01 | P3 | 文档/事实 | `scripts/verify.sh:1402` | 注释称本层"关闭『1280 个 Python 测试文件零门禁覆盖』的盲区"，实测门禁只跑 554/1348；`ci.yml:350` 的 "all 758 gated tests pass" 是测试数而非文件数，两者都不等于"覆盖了 1280 个文件" | 后续维护者会以"已全量门禁"为前提做决策 | 注释改为"覆盖 tests/unit + test_gateway + 6 契约族（约 554 文件 / 758 用例），其余 794 文件无门禁"，并在 `gate-事实` 台账里登记 |
| PY-GW-01 | P3 | 信息泄露 | `pyengine/src/opensquilla/gateway/rpc/registry.py:348-355` | 兜底 `except Exception` → `make_error_res(req_id, "INTERNAL_ERROR", str(exc))`，把异常原文回给调用方（含路径、SQL 片段、内部类名） | 回环+guest 场景下把内部实现细节暴露给低权限调用方；也把"内部错误"固化成客户端可依赖的字符串 | 对外只回 `INTERNAL_ERROR` + `request_id`，原文进日志/decision log；debug 模式下再附带 |
| PY-LOCK-01 | P3 | 泄漏（极小） | `pyengine/src/opensquilla/engine/session_lock.py:12-24` | `self._locks[session_key] = asyncio.Lock()` 只增不删（`release` 只 release 不 pop） | 长跑网关每见过一个 session key 就留一个 Lock；百万级会话才成为问题，故只记 P3 | 在 `release` 里 `if not lock.locked(): self._locks.pop(key, None)`；或换 `WeakValueDictionary` |
| PY-CH-01 | P3 | 吞取消 | `pyengine/src/opensquilla/channels/qq.py:263-268` | `task.cancel(); try: await task; except (asyncio.CancelledError, Exception): pass` | 把 `CancelledError` 与普通异常一起吞掉，破坏 asyncio 取消传播语义；若 `stop()` 自身被取消，这里会吞掉外层取消 | 拆成两个 except：`CancelledError` 只捕获"被 cancel 的子任务"这一处，其余重新抛出 |

（共 24 条：P0=0、P1=6、P2=11、P3=7。）

## 4. 半成品 / 未接线清单

### 4.1 `pyengine/` 未提交改动全貌（`git status --porcelain -- pyengine`，16 条）

```
 M pyengine/src/opensquilla/artifacts.py            (+4/-4)
 M pyengine/src/opensquilla/attachment_refs.py      (+11/-6)
 M pyengine/src/opensquilla/engine/pricing.py       (+66/-0)   → PY-BILL-01（零调用方）
 M pyengine/src/opensquilla/gateway/studio.py        (+1877/-127)
?? pyengine/src/opensquilla/gateway/studio_budget.py      (10,349 B)
?? pyengine/src/opensquilla/gateway/studio_contract.py
?? pyengine/src/opensquilla/gateway/studio_edl.py
?? pyengine/src/opensquilla/gateway/studio_metrics.py
?? pyengine/src/opensquilla/gateway/studio_refs.py
?? pyengine/src/opensquilla/gateway/studio_render.py      (37,290 B)
?? pyengine/src/opensquilla/gateway/studio_score.py
?? pyengine/src/opensquilla/gateway/studio_workflow.py
?? pyengine/tests/test_gateway/test_studio_edl.py
?? pyengine/tests/test_gateway/test_studio_pipeline.py
?? pyengine/tests/test_gateway/test_studio_render.py
?? pyengine/vendor/                                 → PY-SUPPLY-01
```

判定：**studio 制片台不是"断线的半成品"**——8 个新模块全部被 `studio.py:54-61` 导入，路由在 `app.py:946-952` 注册（`/api/studio/capabilities|projects|render|workflow|metrics|budget|assets` 等 20+ 条），3 个新测试存在。真正的问题是它的**执行质量**（PY-RT-01 同步 ffmpeg、PY-STUDIO-02 死代码）与**依赖**（PY-SUPPLY-01 未跟踪 review-kit）。

### 4.2 明确的"有代码没接线"

| 对象 | 位置 | 判定依据 |
|---|---|---|
| `VIDEO_PRICING` / `video_price_per_second()` | `engine/pricing.py:570-620` | 全仓 `rg` 仅命中定义处，0 调用方（PY-BILL-01） |
| `studio_render.run_ffmpeg()` | `studio_render.py:316` | 0 调用方，真实路径在 `:349`（PY-STUDIO-02） |
| 仓库根 `skills/chinese-official-writing/` | `skills/`（13 个目录） | 与 bundled 同名副本内容不同；loader 只扫 bundled → 改它无效果（PY-SKILL-01） |
| `pyengine/src/opensquilla/engine/steps/clarify_reply_parser_stub.py` | 全文 17 行 | 文件名叫 stub，但内容只是 `from ...clarify_text import parse_clarify_reply` 的兼容 re-export（0 调用方）。**只是历史包袱，不是缺陷**，记录以免被误判 |

### 4.3 曾经"注册了但没人用"的检查（结论：无）

- RPC：`METHOD_SCOPES` 306 条，全部有 handler（`ops.*` 5 条由 `rpc_ops.py:182,200` 的循环 + 前缀兜底注册）；注册字面量 316 条，差集 11 条全部落在 `ADMIN_METHOD_PREFIXES`/`NODE_ROLE_METHODS` 覆盖内（`scopes.py:95,99-104`）。**0 条孤儿声明、0 条越界注册。**
- Tool registry / skills / channels 注册表本次只做目录级扫描，未见"注册后无消费方"的直接证据，列入 §7 未覆盖。

## 5. 长期运行稳定性专项

| 维度 | 结论 | 证据 |
|---|---|---|
| **崩溃（panic/unwrap 类）** | **未见问题** | 全 `src` 仅 6 处 `raise NotImplementedError`，全部是抽象基类/受保护分支（`channels/_reactions.py:50-51`、`sandbox/backend/base.py:63`、`scheduler/handlers.py:65`、`skills/creator/proposer.py:657`、`skills/meta/orchestrator.py:1475`，均有注释说明"不支持的 kind"）；`TODO/FIXME/HACK/XXX` 仅 13 处（排除 bundled/model） |
| **事件循环阻塞** | **有风险（P1）** | PY-RT-01 studio ffmpeg（最长 600s）、PY-RT-03 design 同步 IO+sleep（最坏 ~264ms/次）。其余 `time.sleep` 命中共 24 处，多数在 CLI/锁/子进程等待（非事件循环）或已注释说明 |
| **后台任务泄漏** | **有风险（P1）** | 129 处 `asyncio.create_task(`、55 处 `add_done_callback`、17 处 `create_background_task`；确认 3 处句柄丢弃（PY-RT-02）。`gateway/task_runtime.py` 本身有执行锁与 `shutdown()`，属**已缓解** |
| **shutdown 清理** | **已缓解** | `boot.py:164-194`：`gateway_graceful_timeout()` 可配且有硬上限（`_MAX_GRACEFUL_TIMEOUT_S`），`gateway_shutdown_deadline() = 2*graceful+15`；`close()` 逐项 cancel（`:710-945`：deferred_warmup / profile_import / usage_backfill / daily_usage / task_runtime.shutdown / channel stop / WS broadcast / 5s server join），失败只 `log.debug` 不阻断 |
| **磁盘/内存无界增长** | **有风险（P2）** | PY-SES-01（无 VACUUM、归档表无清理）；PY-OBS-01（日志可关轮转）；PY-CLI-01（客户端队列无界）。**已缓解的部分**：上传 30MB/文件 + 300MB/总量（`uploads.py:63-64`）、tool result 有 per-item/disk budget + retention + 内容寻址去重（`engine/tool_result_store.py:76-137,311-389`）、artifacts 512MB 预算（`artifacts.py:44,1224-1237`）、日志默认 5MB×3 |
| **超时/重试/退避** | **已缓解** | `http_retry.parse_retry_after` 严格按 RFC 9110（`http_retry.py:18-55`，文档明确"调用方必须 cap"）；provider 有 connect/write/read 分相超时（`provider/openai.py:1744-1752`）、`Retry-After` 解析（`:3734/3770`）、空流重试（`:4591/4881`）、流超时→非流兜底（`:4954-4984`）；RPC 有 `retryable/retry_after_ms` 协议位（`registry.py:276-284,326-343`） |
| **取消语义** | **基本正确，1 处例外** | provider/engine 大量 `except asyncio.CancelledError: raise`；`usage_accounting.py:247-265` 在取消竞态里**先把计费判决定稿再上抛**（fail-closed，注释完整）；例外：`channels/qq.py:263-268` 把 `CancelledError` 与 `Exception` 一起吞（PY-CH-01） |
| **并发写/竞态** | **已缓解** | 单连接 SQLite + `_operation_lock` + WAL + `busy_timeout` + 逐操作 deadline（`storage.py:1448-1449,1520-1522,1629-1736`）；压缩在**同一事务**内先归档再删除，且删除行数不符即 `raise RuntimeError("compaction source changed...")`（`:9631-9634`）；会话级写锁 `runtime.py:3617-3653` + `task_runtime` 执行锁（`task_runtime.py:1-17` 写明锁序不变量） |
| **数据损坏恢复** | **已缓解** | 迁移：`migrator.py:519-547` 拒绝"新库被旧版本打开"（`unknown applied ids` 列表 + 报错文案指路备份），`:698-717` 应用后回读 ledger 校验（缺失即 fail closed）；上传 blob 读回时**重算 sha256+size**（`uploads.py:190-204`）；SQLite 连接中毒检测 `_raise_if_poisoned/_retire_poisoned_connection`（`storage.py:1563-1576`） |
| **背压/流式断连** | **已缓解** | WS 写队列 512 上限、按 kind 淘汰、CONTROL 溢出强制 close(1011)（`websocket.py:616-682`）；发送超时 3 段（detached read / direct send / force close，`:217,238,268`）；预认证超时与连接上限（`:854-858`，`_MAX_DETACHED_READS_PER_CONNECTION=4`、`_MAX_DETACHED_REQUESTS_PER_CONNECTION=4`）；队列默认开启（`config.py:2738`） |
| **限流** | **已缓解** | `middleware.RateLimitMiddleware` 滑动窗口 + 健康探针豁免 + 控制台静态资源豁免（`:212-287`）；鉴权失败有独立 limiter（`:175-177`） |
| **路径逃逸（含 Windows）** | **未发现问题（此项审得较细）** | `resolve_workspace_alias` 只把"含 `workspace` 段的绝对路径"映射到 workspace 根，且返回**词法**路径（`sandbox/path_aliases.py:41-82`）；下游 `logical_absolute_path` 用 `os.path.abspath` 折叠 `..`（`permissions.py:412-417`），故映射后再校验不会被 `..` 绕过；`decide_path_access` 对 workspace 之外的路径一律 `status="request"`（需授权，`path_validation.py:282-287`）；`_is_blocked_path` 归一化 `\\`→`/` 后比对 `/proc /sys /dev /boot /root docker.sock`，并叠加 `sensitive_path_marker` + Windows `windows_sensitive_marker`（`:359-372,432-435`）。**注意**：`_is_system_write_path` 在 Windows 上**直接 return False**（`:375-377`），即 Windows 没有"系统目录写保护"这一层，只有 sensitive/outside-workspace 两层——列为待验证项（§7） |

## 6. 测试与门禁缺口

1. **门禁覆盖 41%（P1）**：见 PY-TEST-01。`verify.sh` 只有 3 条 pyengine pytest；`ci.yml` 复用同一层。未跑的大头：`test_engine`(171)、`test_skills`(102)、`test_cli`(47)、`test_channels`(45)、`test_session`(39)、`test_contrib`(30)、`test_scheduler`(22)、`test_provider`(22)、根级(153)。
2. **高风险且无同名测试的模块（34/120 个 gateway 模块，以下为举例）**：`scopes`（鉴权核心）、`token_store`、`rpc_secrets`、`rpc_ops`、`rpc_system`、`rpc_models`、`transcripts`、`session_events`、`session_view`、`pidlock`、`llm_runtime`、`project_workspace_runtime`、`config_migration`、`config_secrets`、`approval_events`、`search_routes`、`channels_bridge`，以及**新增的 6 个 studio 模块**（`studio_budget/contract/metrics/refs/score/workflow`——只有 edl/pipeline/render 有测试）。
3. **mock 密度**：`tests/` 5694 处 mock/patch。`test_gateway` 的 218 个文件里大量用 `AsyncMock` 顶替 provider/storage，真实 IO 与并发路径覆盖依赖少量 e2e（`functional/` 里 11 个文件还要环境变量才跑）。
4. **显式跳过是可接受的**：`@pytest.mark.skip` 只有 5 处（`test_onboarding/test_search_docs_frontend_contract.py:12,55`、`test_sandbox/test_release_contract.py:90,119`、`test_gateway/test_static_cache_header.py:259`），其余 528 处 skip 均为 `skipif`/环境变量门控（`live/*`、`functional/*`），属于**正确做法**，不是"用 skip 伪装通过"。
5. **跨语言门禁**：`check-rpc-contract.mjs` 只对名字，不对参数（PY-RPC-01）；`audit_rpc_surface2.py`（480 行）做 Rust 声明↔分派↔webui 调用三向对账，**同样不含 Python 侧参数形状**。
6. **本次审计无法验证的**：`verify.sh --pyengine` 当前是否全绿（禁止运行）；`sessions.db` 实际尺寸与增长率（无运行期数据）。

## 7. 未覆盖边界

| 未深读对象 | 规模 | 原因 | 风险 |
|---|---|---|---|
| `gateway/rpc_sessions.py` | 340,260 B（最大单文件） | 仅做符号/模式扫描（`limit` 钳制、`create_task`、锁） | **高**：会话 CRUD/流式/分叉/注入都在这，本次只抽查了 `limit` 钳制（`:1868,2026` 有上限） |
| `gateway/studio.py` 其余部分 | 223,773 B | 只读了 ffmpeg/路由/关键分支 | 中：新代码，测试薄 |
| `gateway/boot.py` | 214,798 B | 只读生命周期/任务/日志段 | 中：启动顺序与热加载逻辑未逐行核 |
| `gateway/task_runtime.py` | 210,085 B | 读头 120 行 + 锁序注释 | 中：队列/公平调度/取消语义未验 |
| `gateway/channel_dispatch.py` | 164,369 B | 仅 grep | 中：多渠道并发派发 |
| `engine/`（88 文件 / 62k 行） | agent 循环、turn_runner、compaction 实现 | 只读 compaction 的公开结构 + 压缩归档在 storage 侧的行为 | **高**：agent 主循环的超时/预算/取消是长期运行核心，本次**未逐文件核**；其 171 个测试也不在门禁内（PY-TEST-01） |
| `provider/`（60 文件 / 45k 行） | `openai.py` 单文件 5.3k+ 行 | 只核了超时/重试/流兜底 | 中：计费解析（usage 字段）未逐家核 |
| `sandbox/backend/windows_default_*`（13 文件） | Windows 沙箱后端 | 未读 | **中高**：本机就是 Windows；`_is_system_write_path` 在 NT 上恒 False 的分层后果**待验证**（验证法：构造 `C:\\Windows\\System32\\x` 走 `decide_path_access(write=True)` 与 `trusted_write_auto_grant_allowed`，看是否落到 `request`） |
| `squilla_router/`（含 self_learning 12 文件 + 50k 行） | 路由训练/晋升 | 仅目录级 | 中：自学习晋升的误判会影响路由选择 |
| `skills/bundled` 82 个 `.md` + 95 个 `.py` | 25,748 行 | 按 scope 要求"只做机器扫描" | 低-中：脚本质量与密钥硬编码未逐个核（`rg 'sk-'` 类扫描未纳入本次，属密钥门禁范畴） |
| `migration/`（8 文件 / 11.6k 行，`opensquilla_home.py` 269 KB） | 外部工具家目录导入 | 只读 `orchestrator.py` 接口 | 中：迁移失败时是否会留下半成品目录未验 |
| `tests/` 全部 | 580,774 行 | 只做门禁/跳过/mock 的统计与抽样 | 已如实计入 §6 |

**明确未读**：无（所有 scope 条目至少完成分类）。

## 8. 建议的下一步（按 ROI 排序）

1. **把 studio 的 ffmpeg 全部挪进 `asyncio.to_thread`**（PY-RT-01）——改动 1 个文件、5 处调用，消除"网关整体卡死 10 分钟"的唯一路径。改完用一个"并发 ping + 触发 assemble"的用例验证。
2. **给 `verify.sh` 补一条 `tests/test_engine + tests/test_session` 检查**（PY-TEST-01）——不必一次全量（会超时），先跑 `test_engine/test_runtime_*`、`test_engine/test_compaction_*`、`test_session/*` 约 60 个文件，把"agent 主循环无门禁"这个最大盲区堵上。
3. **修 `boot.py` 的 3 处句柄丢弃**（PY-RT-02）——把 `preload_squilla_router_runtime`、compaction emit、sandbox setup 三个任务登记到 `svc`，并在 `close()` 里 cancel。
4. **给 `sessions.db` 加 `auto_vacuum=INCREMENTAL` + 归档表 retention**（PY-SES-01）——这是"运营 6 个月后附件突然不可用"的唯一根因。
5. **决定 `VIDEO_PRICING` 的去向**（PY-BILL-01）：接进 `studio_budget` 或删。留着第三套价源比没有更危险。
6. **`pyengine/vendor/` 先别提交**（PY-SUPPLY-01）：走完第三方审计再入库，否则不进库（`.gitignore`）并保留"外部注入"这一种解析路径。
7. **加一条 `MaxBodySizeMiddleware`**（PY-API-01）——顺带覆盖 `/api/studio/*` 的 JSON body。
8. **给 `RpcContext` 默认身份降权**（PY-CTX-01）——默认 `viewer`、空 scopes，让"忘记传 principal"从"静默提权"变成"立刻 401"。
9. **参数形状对账**（PY-RPC-01）：先挑 10 个高频方法做 Rust↔Python 参数金样，跑通机制再扩。
10. **统一技能副本**（PY-SKILL-01）：删掉仓库根的 `chinese-official-writing` 死副本，或加哈希守卫；同时给 `migrations` 加"版本号唯一"断言（PY-DUP-01）。

---

### 附：本次审计的正面结论（供汇总时避免误报）

- RPC 注册表：306 条 scope 全命中 handler，boot 后加锁，晚注册抛 `ScopeDriftError`（`rpc/registry.py:196-212,501-536`）。
- 上传：30MB/文件、300MB/总量、MIME 白名单 + 嗅探、sha256+size 回读校验、过期回收（`uploads.py:63-64,190-204,293-306`）。
- WS：512 上限 + 同类淘汰 + CONTROL 强制关闭 + 三段超时 + 预认证超时 + 连接级 detached 上限（`websocket.py:65-74,616-682,854-858`）。
- shutdown：`2*graceful+15` 的 SIGKILL 窗口，逐项 cancel 且失败不阻断（`boot.py:164-194,710-945`）。
- 压缩：同事务内先归档后删、行数不符即中止（`storage.py:9601-9639`）。
- 迁移：拒绝降级打开、应用后回读 ledger 校验（`migrator.py:519-547,698-717`）。
- provider：分相超时、Retry-After、空流重试、流→非流兜底（`provider/openai.py:1744-1752,3734,4591,4954-4984`）。
- tool result / artifacts：per-item + disk budget + retention + 内容寻址（`engine/tool_result_store.py:76-137`、`artifacts.py:44,1224-1237`）。
- 路径：alias 映射 + `abspath` 折叠 + workspace 外一律 request + sensitive marker 三层（`sandbox/path_aliases.py:41-82`、`path_validation.py:282-287,359-372`）。
