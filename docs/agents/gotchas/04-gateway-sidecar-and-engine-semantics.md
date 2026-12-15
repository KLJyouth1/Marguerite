<!-- 本分册由 docs/agents/04-gotchas.md 按主题拆出（拆分日 2026-11-01；原册 127636 B / 1044 行，超「分册 ≤ 32 KiB」约定 4 倍）。
     哨兵行以下的正文是从原文件**逐字节搬运**的条目，一字未改；每条上方 `<!-- source: ... -->` 记录其在原文件里的行区间。
     新增同主题的坑请写进本册，不要写回 04-gotchas.md —— 它现在只是索引。 -->

## 4.x 已知坑 · 分册：网关、侧车与引擎内部语义（REST 兜底 / 健康检查限流 / 产物下载 / 打包侧车 / 工具指纹·缓存·索引）

<!-- ==== BODY: 以下正文逐字节搬运自 docs/agents/04-gotchas.md（2026-11-01 快照）==== -->
<!-- source: 04-gotchas.md L22-30 -->
- **🧬 参数指纹必须自己排序，别信 `serde_json` 的键序**（同日，B3 踩中）。
  本仓依赖图里对象**保留插入序**（`preserve_order` 生效），而 `args_fingerprint` 的两个入口形状不同 ——
  审批链给的是**构造出的** `Value`，工具调用给的是**解析出的** `Value` —— 直接 `to_vec` 会算出不同指纹，
  参数级信任于是**静默失效**（用户点了「记住这次」仍被反复追问）。已改为递归 `canonicalize`（对象键排序、
  数组保序）后再哈希。守卫 `args_fingerprint_is_stable_different_and_never_plaintext` **专门断言「键序不影响指纹」**——
  这条断言不是形式主义，它就是那个跨入口不一致的回归闸。
  ⚠️ 同轮语义：工具级查询（`is_trusted`）**只匹配未绑定参数的条目**，否则一条「记住这次」会被能力签发误读成「整个工具已授权」；
  过期条目在 `restore()` 时既不进内存也从库里删掉，避免设置界面永久显示一条早已失效的「永久信任」。

<!-- source: 04-gotchas.md L310-328 -->
- **📦 产物下载在真机控制台上必然 501 —— 取字节只有 REST 一条路**（R56 实测定位 + 已修）。
  `webui/src/utils/chat/artifacts.ts::artifactDownloadUrl` 对「有 `id`、没有 `download_url`」的产物**直接拼**
  `/api/v1/artifacts/{id}`，而 Rust 台账里的产物正是这个形状（`id = artifact:<session>:<path>`）→ 点下载
  必然拿到 501，前端弹「下载失败（HTTP 501）」。同一条 URL 还承担**内联文本编辑的读取**
  （`useArtifactActions::loadTextContent`）。对照：`open_in_system` / `edit_inline` 是「RPC 优先、REST 兜底」，
  所以只有取字节这条在纯 Rust 托管下是死的（**这是 R54 同族的第三个实例**：pyengine 有、Rust 没有、
  而控制台只用 REST）。
  ✅ 已修：`gateway/artifacts.rs` 新增 `artifact_download`（`GET /api/v1/artifacts/{id}`）——**流式**回文件本体，
  如实给 `Content-Type`/`Content-Length`/`Content-Disposition`（文件名过 ASCII 白名单，防响应头注入）+ `no-store`。
  **安全要点**：只接受 **id** 且必须命中 Rust 台账（`file_change::get_artifact`）——绝不接受路径，
  否则就是任意文件读取；未登记 / 已删除 / 目录类一律 404。
  **证据**：真机 18801 —— 经 `artifacts.register` 登记真实文件后 `GET /api/v1/artifacts/<id>` → **200**、
  `content-type: text/plain`、`content-length: 22`、`content-disposition: attachment; filename="probe-report.txt"`、
  本体逐字节正确（修复前同一请求 501）；未知 id → 404 `{"code":"NOT_FOUND","error":"Artifact not found"}`。
  守卫 `test_artifact_download_serves_registered_file_only`（**变异实测**：摘掉路由 → `已登记产物应 200: HTTP/1.1 501 Not Implemented`），
  其中含关键否定面：**同目录下未登记的文件不能靠猜 id 读到**。
  ⚠️ 已知差距：Rust 无缩略图存储，`?variant=thumb` 被忽略并回原图（缩略图网格会拉整图）；
  `/api/v1/artifacts/{id}/open|content` 仍是 501，但前端只在这两条 RPC 缺席时才走它们，故不影响。

<!-- source: 04-gotchas.md L329-348 -->
- **🌉 侧车 REST 面在 Rust 托管下整体不可达 —— 改成「按面兜底」的通用代理（R61 实测定位 + 已修）**。
  与 R54（审批）/ R56（产物取字节）同族，但这次不再是第四个实例：**UI 只有 REST 一条路的功能有一整片**，
  而 Rust 网关对它们一律回 501 —— 最典型的是**附件上传**（`useChatAttachments.ts` → `POST /api/v1/files/upload`，
  拖文件进输入框必然失败、`chat.send` 拿不到 `file_uuid`），另有支持诊断包（`/api/v1/diagnostics/bundle`）、
  Workbench 预览租约（`/api/v1/artifact-preview-leases/*`）、附件下载（`/api/v1/attachments/*`）、
  语音转写（`/api/audio/transcribe`）。**逐端点补必然继续漏**（每新增一个侧车端点就再坏一次），
  所以改成按面兜底：`core/src/gateway/sidecar_proxy.rs` 接管通配 `/api/{*path}` —— 侧车在线则原样转发，
  离线则沿用原来的 **501 JSON**（既有的「本部署不支持」契约不变）；更具体的路由（`/api/health`、
  `/api/approvals*`、`/api/v1/artifacts/{id}`）在 axum 里优先匹配，仍由 Rust 直接服务。
  实现要点：**双向流式**（大附件不整块进内存）、逐跳头两个方向都不转发、业务头（`x-Marguerite-session-key`
  等）原样透传、**客户端 `authorization` 不转发**（改带网关共享 token）、同源校验直接复用
  `approvals::origin_allowed`（口径不许漂移）、失败如实回 `502 sidecar_unreachable`（绝不假装成功）。
  `artifact_download` 在 Rust 台账未命中时**转问侧车**（Python 引擎产出的产物此前点下载必 404）。
  **证据（真机 18801 双引擎）**：`POST /api/v1/files/upload` → **200** + `{"file_uuid":"u-…"}`（修复前 501）、
  `/api/config|/api/sessions|/api/usage` → 200（侧车载荷）、未知路径 → 404、`/api/health` → 200（未被通配遮蔽）；
  路由层真实 HTTP 用例钉住**离线时仍是 501 + `not_implemented`**，跨源仍 403 `FORBIDDEN_ORIGIN`。
  ⚠️ **`no_proxy()` 是必需项，不是优化**：本机 WinINET 代理（`ProxyServer=127.0.0.1:7890`）会**替回环目标回 502**，
  于是「侧车离线」与「代理拒绝转发」在响应上无法区分 —— 摘掉 `.no_proxy()` 后
  `forward_reports_unreachable_sidecar_as_502` 立刻判红（实测：响应体变成空串而不是本模块的 JSON）。

<!-- source: 04-gotchas.md L349-365 -->
- **⏱️ 侧车的 `/health` 被自己的限流回 429 → 看门狗把「活着」读成「死了」**（R61 实测定位 + 已修；
  这是「e2e 偶发变红」的真根因）。侧车 `RateLimitMiddleware` 当时只豁免了 Control UI、`GET /api/approvals`
  与预览 capability 路径，**没豁免存活探测**；而 Rust 侧车守护任务用 `status.is_success()` 判定健康 →
  负载下（全量 e2e、4 worker）探针实测 **21/90 次拿到 429** → 看门狗判定
  `alive=true http_ok=false` 并**杀掉健康引擎**（实测重启耗时 21s，期间控制台所有 RPC 失败、
  `settings-modal` 的 Discard 无法完成重载 → 该用例红 + serial 连带 15 例 skip）。
  ✅ 两处都修：①pyengine `middleware.py` 新增 `_LIVENESS_PATHS`（`/health`/`/healthz`/`/ready`/`/readyz`、
  `/api/health`）永久豁免限流；②Rust `health_status_is_alive(status) = status < 500`（**有回答即存活证据**，
  只有 5xx 与传输失败才算不健康），并把「单次失手就杀」改成「连续 3 次失手 + 一次 10s 长超时复核」
  （`classify_health` 纯函数；`HEALTH_MISS_LIMIT`/`HEALTH_PROBE_TIMEOUT`/`HEALTH_REPROBE_TIMEOUT`）。
  守卫：Rust `rate_limited_probe_still_proves_liveness`、`alive_but_slow_probe_is_not_dead`、
  `exited_process_is_dead_immediately`、`reprobe_success_counts_as_healthy`；
  pyengine `tests/unit/gateway/test_rate_limit_liveness_exemption.py`（真实 app + 真实中间件，桶限 1：
  `/health` 5 次全 200、`/api/config` 第 2 次 429 —— 反向自证豁免没把限流整体关掉）。
  **变异实测**：把 pyengine 侧豁免条件改成 `if False:` → pyengine 2 例红（429）；摘掉 `.no_proxy()` →
  上述 502 用例红。**e2e 连跑 3 次 95 passed ≥ 基线 95 全绿**（修复前每次都在 Discard 那一步红）。

<!-- source: 04-gotchas.md L366-390 -->
- **📦 安装版里打包进来的 Python 引擎永远用不上（探测不看 `resources/`）**（R61 实测定位 + 已修）。
  `package_full.cmd` 会把引擎源码放进 `gui/src-tauri/resources/pyengine/src` （安装后 =
  `<install>/resources/pyengine/src`），但 `detect_pyengine_src()` 只找 `pyengine/src` / `../pyengine/src` /
  `marguerite/pyengine/src` 与 **exe 上溯** —— 安装目录里这三条都不存在 → `SidecarConfig::detect` 失败 →
  桌面端**静默降级成纯 Rust 模式**（那一片 REST 能力直接变 501，见上一条）。
  ✅ 已修：候选列表抽成纯函数 `pyengine_src_candidates(cwd, exe)`，**打包资源布局排在最前**
  （`<exe dir>/resources/pyengine/src`，每层上溯也都看一次），`detect_pyengine_src` 只做「取第一个合法候选」
  （合法 = 含 `opensquilla/cli/main.py`）。守卫：`packaged_resource_layout_is_searched_and_ranks_first`、
  `first_valid_src_picks_the_packaged_tree_and_skips_invalid_candidates`（真实目录夹具 + 干扰项）。
  **变异实测**：把该候选改成不存在的路径 → 两条同时判红。
  ⚠️ 打包纪律：`scripts/package_full.cmd` 会先同步 webui/dist、skills、resources/*（含 pyengine src）再构建；
  **直接 `cargo tauri build` 会用上一次的 resources 快照**（本次实测：装出来的 pyengine 是 9/24 的副本）——
  发版必须走 `package_full.cmd`，或自行执行它的步骤 3–4 后再构建。
  ⚠️ **同一个坑的第二段（本轮实测）**：修好探测后，安装版引擎**能启动**却立刻退出 ——
  `RuntimeError: opensquilla migrations directory not found`。因为 `resolve_migrations_dir()`
  （`pyengine/src/opensquilla/persistence/migrator.py`）的仓库候选是 `Path(__file__).parents[3]/"migrations"`
  = 安装后的 `<install>/resources/pyengine/migrations`，而 `package_full.cmd` 当时**只复制了 `pyengine/src`**。
  ✅ 已修：脚本新增 `pyengine\migrations` 的复制（缺失时**直接 exit 1**，不再产出「装得上但引擎起不来」的包）。
  守卫：`pyengine/tests/unit/gateway/test_desktop_bundle_migrations.py` 四条 —— 仓库 migrations 存在且含 `V*.py`、
  `migrator.py` 的候选路径**等于**打包位置（证明两者不会各走各的）、打包脚本含 `pyengine\migrations`（含 `src` 的反向自证）、
  轻量脚本 `package_app.cmd` 必须指明资源来自全量脚本。
  **判据（安装版是否真的双引擎）**：管理员解包 MSI（`msiexec /a <msi> /qn TARGETDIR=<tmp>`）→ 以解包目录为
  `WorkingDirectory` 启动 `marguerite-gui.exe`（`MARGUERITE_CONFIG_DIR` + `LOCALAPPDATA` 都指向临时目录 = 干净机器等价）
  → 探 `http://127.0.0.1:18790/api/config`：**200 = 引擎在线**，501 = 纯 Rust 降级（本轮修复前实测就是 501）。

<!-- source: 04-gotchas.md L601-602 -->
- **网关闭环探测的实测基线（R15 亲测，可直接复用）**：`GET /api/health` → **200 `{"engine":"rust","status":"ok",...}`**；`GET /control/` → **200 `text/html`**（Vue 控制台）；`GET /api/<未实现>` → **501 JSON**（`{"error":"not_implemented",...,"transport":"/ws"}`，**不是** SPA HTML）；`GET /ws` → **400 `Connection header did not include 'upgrade'`**（正确，它不是普通 GET 端点）。
  ⚠️ **强杀网关会遗留 python 侧车**（`opensquilla.cli.main gateway run --bind 127.0.0.1 --port <随机>`，脱离进程树）。`Stop-Process` 网关后必须再查一次并清理 `python`，否则它会一直占着端口与文件。
<!-- source: 04-gotchas.md L854-870 -->
- **🔓 产物下载只认 id、不认会话 —— 知道 id 就能跨会话读走别人的文件**（2026-10-28 实测定位 + 已修）。
  `GET /api/v1/artifacts/{id}` 在 pyengine 侧走 `_session_id_for_download`：解析不到会话键、或键与产物归属不符，一律 **404**；
  而 Rust 的 `artifact_download`（R56 实现）只做 `get_artifact(&id)` 命中即回文件本体 —— 于是**任何持网关 token 的调用方
  只要知道 id 就能读别的会话的产物**（id 形如 `artifact:<session>:<path>`，而控制台把它写进 URL 与下载属性）。
  契约分歧 + 越权面，与 R55（会话键头名）同族。
  ✅ 已修：`requested_session_key` 复刻 pyengine 的解析优先级（**品牌头 `x-Marguerite-session-key` → 旧头
  `x-opensquilla-session-key` → 查询参数 `sessionKey`/`session_key`**，带百分号解码），与台账的 `entry.session_key`
  不等即回 **404 而不是 403** —— 403 会泄露「这个 id 存在」。
  前端一侧随之必须补头：`useArtifactActions.sameOriginHeaders` 此前只发 `Authorization`，现补同一个会话头；
  `<img :src>` 之类的裸 URL 消费者实测为 0（产物缩略图绑的是 controller 生成的 objectUrl），e2e 也 mock 了该路由，所以无回归。
  守卫：Rust `requested_session_key_prefers_brand_header_then_legacy_then_query`、`percent_decode_handles_escapes_and_plus`，
  路由级 `test_artifact_download_serves_registered_file_only`（无键 404 / 错键 404 且响应体**不含**产物原文 / 正确头 200 / `?sessionKey=` 200），
  前端 `useArtifactActions.test.ts`。**变异实测**：摘掉归属判断 → HTTP 用例打印出 `artifact payload` 判红；
  摘掉前端那次加头 → `expected undefined to be 'agent:main:webchat:ok'`。
  ⚠️ 新增任何按会话读取的 REST 路由时，**必须复用同一解析**（Rust `requested_session_key` / pyengine `request_session_key`），
  否则就是 R55 那条越权面的新入口。

<!-- source: 04-gotchas.md L881-895 -->
- **🎫 限流键采信了调用方随手写的 `X-Forwarded-For` —— 每次换个值就是一个新桶**（2026-10-28 实测定位 + 已修）。
  `RateLimitMiddleware._get_client_ip` 原先无条件 `forwarded.split(",")[0]`，于是**任何本机调用方**（桌面客户端 / 脚本 /
  同机进程；浏览器发不了这个头，它属于 forbidden header）只要每次改一下 XFF，就永远碰不到 429。
  实测变异（把实现换回旧版）：同一进程连发 3 次、每次不同 XFF → `[200, 200, 200]`，`max_requests=1` 的桶形同虚设。
  ✅ 已修：**只有 `auth.mode == "trusted-proxy"` 才读这个头**，其余模式一律用 `request.client.host`。
  这与本仓既有的 origin guard 同一条口径 —— 代理元数据不能替一个客户端可控的标识背书
  （`test_origin_guard.py` 里那句注释「Proxy metadata must not turn a browser-controlled authority into one
  that the implicitly trusts」说的就是同一件事）。
  守卫 `tests/unit/gateway/test_rate_limit_client_ip.py`：token 模式伪造 3 个不同 XFF 仍全落到同一桶（第 2 次起 429）；
  trusted-proxy 模式反向自证（A/B 两个 IP 各自有桶，A 的第二次 429）—— 证明修复没有把真实代理分桶一起关掉。
  ⚠️ 同理，**新增任何「按客户端」的机制（限流 / 配额 / 审计归属）时先问：这个键是谁给的？**
  唯一可用的键是传输层的 peer 地址；只有显式声明信任代理时才允许向上游头部要答案。
  ⚠️ 另注：`trusted-proxy` 模式的 auth 分支用的是 `proxy not in forwarded_for`（**子串**包含判定，且头可伪造），
  只有「代理确实会覆写该头」的部署才成立 —— 属已知边界，本轮未改。

<!-- source: 04-gotchas.md L896-909 -->
- **🧩 外部内容 FTS5 表的 ghost 条目，三种「看起来在检查」的计数全都照不到 —— 只有原始 MATCH 往返能照出来**（2026-10-29 P1-D4 实测定位 + 已修）。
  `short_term_sessions_fts` 是 `content='short_term_sessions', content_rowid='rowid'` 的**外部内容表**：它的词项索引和内容表是两份东西，
  **删内容行不会自动删索引**。把 `enforce_max_sessions`（`core/src/memory/short_term.rs:543`）里的逐行 `'delete'` 命令摘掉做变异，
  三条当时在用的判据**全部照常绿**：`COUNT(*) FROM …_fts` 回 `3 / 3`、无 MATCH 的 rowid 扫描回 `[4,5,6]`、
  「索引行 JOIN 不到内容行」的孤儿计数回 `0`。而 **`search()` 自己也是瞎的**（`short_term.rs:429` 那条查询把索引 JOIN 回内容表，
  ghost 天然 JOIN 不上 → 被静默丢弃），所以「搜不到了 = 删干净了」是一个**假绿灯**。
  ✅ 已修：`evicted_sessions_stop_matching_survivors_keep_matching`（`short_term.rs:1139`）绕开所有 JOIN，直接对词项索引做原始 MATCH，
  断言「索引命中集合 == 内容集合」两侧都非空；`max_sessions_is_configurable_and_eviction_stays_consistent`（`:1082`）
  的计数断言原地加注，写明它和 `fts_rows` 那条**看不见 ghost**，免得后人把它当覆盖。
  ⚠️ 同族的第二个坑：`session_id` 曾经**参与索引**。D4 把连接符从 AND 换成 OR 之后，会话 id 就成了可被内容词命中的表面
  （真实 id 形如 `agent:main:webchat:…`，一旦进索引，`agent`/`main` 就成了一个「谁都命中」的**内容面**，
  摘要写的是什么根本不重要，一条 `MATCH 'main'` 就能跨会话捞）；改为 `session_id UNINDEXED` +
  `init()` 里的**第 ④ 条迁移**（读 `sqlite_master.sql` 判 schema 漂移，命中就 `DROP` 重建，因为外部内容表**不能 ALTER**）。
  变异实测：把 `UNINDEXED` 摘掉 → 两条行为用例同时判红。**判据**：schema 是否漂移，看**磁盘上的 DDL 文本**，不要看列存在性。
<!-- source: 04-gotchas.md L910-927 -->
- **🧮 「淘汰时顺手 rebuild 整张索引」的代价是 O(可配上限)，不是 O(淘汰数)**（同日实测）。
  D4 把默认留存上限从 **50** 提到 **2000**（`memory.short_term_max_sessions`，可配）。原实现淘汰后跑一次全表 `'rebuild'`，
  于是每轮沉淀都要重建整份索引。实测三点曲线（debug 档，同机）：**50 行 3.54 ms / 500 行 6.78 ms / 2000 行 11.97 ms 每次**；
  逐行 `'delete'` + 删内容行则是**恒定 ~7.2 ms/行**、每轮只淘汰一两行，与上限无关
  （参照：不触发淘汰的一次沉淀 7.85 ms、触发淘汰 16.19 ms）。**绝对值随机型变，要看的是形状**：
  rebuild 那一列随上限涨，逐行那一列不涨 —— 把可配项调大不该偷偷让每轮对话变慢。
  ⚠️ 这里曾经写过「43.0 ms → 16.7 ms」：那是一次性读到的、**换口径后复现不出来**，已按三点曲线取代。
  「记了一个复现不出的数」本身就是缺陷，比记错数更难查 —— 见 `docs/prd/2026-10-29-memory-substrate-retrieval-fix.md` 的 D4 更正块。
  守卫 `eviction_never_rebuilds_the_whole_index`（`short_term.rs:1221`）是静态的：只检查 `fn enforce_max_sessions` 的**函数体**（区间在第一个 `\n}` 处收尾），
  要求含 `'delete'`、不含 `'rebuild'`，再对全文件断言 `'rebuild'` **恰好出现 1 次**（`init()` 的第一次回填）。
  ⚠️ 这条守卫**第一版是自拆台的**：直接把 `VALUES('rebuild')` 写成字面量当 needle，于是守卫**自己的源码**里含它两次 → 全文件计数 3、当场假红；
  而 `&src[eviction..]` 不设上界会一路吃进测试模块（测试模块里有真 SQL 字符串）→ `contains('delete')` 恒真、变成恒绿守卫。
  修法：needle 用 `format!` 拼接（源码里不出现完整字面量）+ 函数体区间必须**有界**。
  **通用判据：写静态源码守卫时先问「needle 会不会出现在这条守卫自己的源码里」「被检查的区间有没有右边界」。**
  另注：内存口径的相对线由 `core/src/memory/recall_probe.rs` 常驻网钉住（`:1119` 起，棘轮只许升）——
  `D4_MIN_HIT=0.72`（实测 0.756）、`D4_ZH_LEXICAL_MIN_HIT=0.80`（中文 FTS5 从 0% 到 100%）、
  `D4_PREC_MARGIN_OVER_ALL_TOKENS=0.10`（实词过滤相对全词元 OR 的精度差，实测 0.663 vs 0.409）。

<!-- source: 04-gotchas.md L928-944 -->
- **🧱 Cython 编译后的函数不是 `types.FunctionType` —— Starlette 把它当 ASGI 类调用，每个路由 500**（2026-10-29 防反编译轮实测 + 已修）。
  侧车**能正常启动、能监听**，但所有 HTTP 路由一律 `500 {"error":"health() takes exactly 1 positional argument (3 given)"}`；
  traceback 里处理器帧正下方就是 `starlette/routing.py:289 await self.app(scope, receive, send)` —— 即 `Route.app` 就是裸端点。
  根因：`Route.__init__` 用 `inspect.isfunction(endpoint_handler) or inspect.ismethod(endpoint_handler)` 区分「函数端点」与「ASGI 类」，
  编译后的闭包是 `cython_function_or_method`，**两个判定都为假** → 走 `self.app = endpoint`（ASGI 分支）→ 以三个位置参数调用。
  `WebSocketRoute.__init__`（同文件 ~323 行）是同一处判据；本仓 `Route(` 的构造分布在 `gateway/app.py`（40+ 条）、`gateway/artifacts.py`、
  `gateway/artifact_preview.py`、`channels/{slack,feishu,wecom,telegram,msteams}.py`，所以这是**系统性**问题，不是个别端点。
  ⚠️ **导入级验证照不到它**：模块导入、Route 对象构造、应用装配全部成功，只有「发一个请求」时才会炸 —— 构建脚本的
  `stabilize_native`（整树 import + 自动降级）因此对它完全无感，这也是它躲过 2026-10-28 全部构建轮的原因。
  ✅ 已修：`_native_compat.install_starlette_route_compat()` 用 `_RoutingInspect` 代理 `starlette.routing.inspect`，
  只给 `isfunction`/`ismethod` 补上「也是 cyfunction」这一条，其余 `inspect.*` 原样转发；在 `opensquilla/__init__.py` 里
  **无条件**安装（纯 Python 运行时是空操作）。`is_async_callable` **不需要**垫：实测编译后的 `async def` 仍被
  `asyncio.iscoroutinefunction` 认作协程函数，所以补上身份判定后其余全走 Starlette 原路径。
  ⚠️ 判定用**类型名**（`type(obj).__name__ == "cython_function_or_method"`）而不是 `isinstance`：垫片是无条件安装的，
  安装时进程里可能还没有任何编译模块可供取类型。万一 Cython 改名，症状会退回「端点收到三个位置参数」，由侧车启动冒烟兜住。
  **通用判据：让编译产物直接跑一遍真实请求，别只 import。** 任何依赖 `inspect.isfunction/ismethod/isclass` 做分发的地方
  （框架路由、序列化器、插件注册）在 Cython 下都要按这条核一遍。
<!-- source: 04-gotchas.md L1013-1034 -->
- **📖 `read_file` 第二次读同一份未改动的文件，回来的是存根不是正文**（P0#1 引入；未编译验证）。
  `tools/builtin/fs.rs::read_file_tool` 现在带会话级去重：**同会话 + 同解析后绝对路径 + 同 `limit` +
  `(mtime 纳秒, 文件长度)` 都没变** → 第二次回一行 `[FILE_UNCHANGED] …`，不再重发全文；
  `force=true` 强制重发。动机是「一个任务里同一份文件被读 3–5 次」的重复 token。
  ⚠️ 三个必须知道的边界：
  ① **存根是 `Success` 不是 `Error`**（"内容没变"≠"读失败"，回 Err 会让模型去重试并放大 token）；
  ② **任何消费 `read_file` 返回值的内部代码都不能假设拿到的是全文** —— 要么传 `force=true`，要么自己
  `std::fs::read_to_string`（`editor.rs::editor_view` 就是后者，所以 `str_replace_editor` 不受影响）。
  新增这类内部调用前先问一句「它会不会是同一 session 里的第二次读」；
  ③ `current_session()` 是 **tokio task-local**，CLI 单次运行/无 SESSION 上下文时它是**空串** —— 此时
  同一进程内所有读共享 `""` 这个会话键（路径仍分行，不会串内容，但别指望它区分"两次不同的 CLI 调用"）。
  ⚠️ `MARGUERITE_READ_DEDUPE=0|false|off` 可整体关闭去重。**这个开关是为 `harness/ledger.rs` 的确定性重放留的**：
  去重把「第二次读」的 payload 从全文改成存根，历史 ledger 若是在旧语义下录的，重放就会对不上。
  正确做法是让 ledger 记录「本次是否去重」，在修好之前，回放对不上就用这个 env 退回旧语义，
  不要靠改测试基线把它"修绿"。
  ⚠️ **为什么不能只靠 `agent/tool_cache.rs` 的 `ToolCache` 兜**（P0#1 落点的一次自我更正）：
  `ToolCache` 的键是 `(tool, args)`，**不含 `(mtime, len)`**，命中条件是「参数一样」而不是「文件没变」。
  于是同一路径被 `write_file`/`shell_exec` 改过之后再读，会拿到**改动前**的正文 —— 没有任何信号能让
  旧条目失效，属于查不出来的脏读；而且它命中时回吐的是**全文**，重复读一个 token 也省不下。
  因此 2026-11 起 `read_file` / `read` **已移出 `default_is_idempotent` 白名单**，复用只由工具体内那层
  按 `(mtime, len)` 判定的去重负责（文件一改指纹就变，天然失效）。判断口径：
  **「重跑很便宜 + 结果会变」的工具不该进结果缓存；要缓存就得先把新鲜度放进键里。**
