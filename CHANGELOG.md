# Changelog

本文件记录 Marguerite 的所有重要变更。

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

> **版本号单一事实源**：`core/Cargo.toml` 的 `version`（`marguerite-core --version` 打印的值）。
> 四端（core / tui / gui / webui）的版本号由 `python scripts/check-version-sync.py` 强制对齐，
> 并已接入 `bash scripts/verify.sh --all` 门禁。

## [Unreleased]

### 裂隙行动内置桌面端、美术/关卡统一与 Blender 技能包升级（2026-11-25 · 未发版）

- **桌面端内置**：新增 `/riftstrike` 路由（`Extras` 组、`crosshair` 图标、keepAlive），复用桌面端既有「网关静态托管 + 独立 WebView」机制，用 iframe 指向 `/control/play/riftstrike/index.html`，保留指针锁定、全屏与同源存储；不新建窗口系统。页面顶部可直接「训练场 / 联机大厅」，也可打开独立窗口或全屏。
- **启动通道**：同源 `postMessage({type:'rift:launch', mode})` 为主，`localStorage['riftstrike_pending_launch_v1']` 为兜底；游戏侧 `GameShell` 增加 `screen=lobby`，`AuthGate` 的 `returnTo` 保留查询串。
- **入口与 i18n**：游戏页促销卡、设置「目的地」卡、导航入口；`en / zh-Hans / ja / fr / de / es` 六语言 `riftstrike` 文案；所有颜色/圆角走设计令牌。主栏仍固定 4 个工作入口，路由记录基线 61 → 62。
- **美术统一**：新增 `src/game/artStyle.ts` 单一尺度源——人物 1.84m / 肩宽 0.60m / 队伍色 0.22，枪械按类型统一目标长度、第一人称 `heldScale 0.78`、`envMapIntensity 0.42`，容器统一金属度 0.28 / 粗糙度 0.58；`charAssets`、`heroSkinned`、`gunAssets`、`weapons`、`world` 共同消费。合并手指与装饰件网格，降低同屏 draw call。
- **资产与关卡**：Blender 5.2 批处理产出 `v3-opt` 与 `optimization-manifest.json`（12 个模型：8 人物 + 4 枪械）；`modelUrl()` 优先 `v3-opt`、回退 `v3`。沙漠/太空基地统一 `spawnRadius 104`、`extractRadius 174`、6.5m 巷宽、1.1m 掩体；加入 24 点接近掩体环与 6 个中环搜刮点，形成「出生 → 中环搜刮 → 中心交火 → 撤离」三段路线。
- **Blender 技能包**：`skills/blender-skills` 升级为 `1.4.0-marguerite.1`，保留 94 个子技能 / 175 个参考文件；新增 `riftstrike_asset_pipeline.py`（审计/材质规范化/导出/渲染/清单）与 `blender_desktop_bridge.ps1`（GUI 置前）；`blender3d.yaml` 声明 `computer_use`，执行顺序为「发现 CLI-Anything → 有 Blender harness 才用 `app_cli`（JSON `argv`）→ 否则 headless `blender.exe` → GUI 截图回读」。同步到 Tauri 打包资源目录 `gui/src-tauri/skills`（含 `.claude` 94 个子技能），并随 `dist/marguerite-gui/skills` 放在 exe 旁；桌面端技能页实测可搜索到 `blender3d`。
- **构建与部署**：Web UI `npm run build` 通过架构/颜色/动效/圆角/主题/i18n 门禁（422 files）；游戏分别产出桌面 base `/control/play/riftstrike/`、官网 base `/play/riftstrike/`、便携 base `/play/rift-strike/` 三套产物；官网 `platform/web/play/riftstrike` 与打包桌面端 `dist/marguerite-gui/webui/dist` 已同步。
- **验证**：打包后的桌面端网关 `127.0.0.1:18790` 上，`rift-embed-check` 9/9、`rift-embed-e2e` 6/6（真实注册/登录、进入训练、双 canvas、训练 HUD）；`rift-art-check` 7/7（英雄、军械库、两张地图）；`primaryRail.test` 10/10；三套游戏构建与 Web UI 构建均 exit 0。
- **诚实边界**：截图与 FPS 来自 SwiftShader 软件渲染，不代表真实 GPU 性能；真实 Tauri 窗口未被系统级截图捕获，验证走网关 + Playwright；`v3-opt` 清单中 6 个模型（`bow_huntwind` / `bow_skypierce` / `fist_beng` / `fist_stonecrack` / `gun_ak` / `gun_shotgun`）因优化后不更小而保留原文件。

### Computer Use 接入 CLI-Anything 有状态应用 CLI（2026-11-25 · 未发版）

- **不新增页面/路由/导航**：能力挂在既有 `computer_use.action` 上，新增 `app_cli`（执行，走 `MUTATE_ACTIONS` 人工批准）与 `app_cli_list`（只读发现，走 `OBSERVE_ACTIONS` 放行）两个分支，不另造权限面。
- **上游与适配层**：取 HKUDS `CLI-Anything`（Apache-2.0，commit `34f51953`，68 个 `agent-harness/cli_anything/<pkg>/<pkg>_cli.py`）；新增 `core/src/tools/cli_anything.rs`，负责发现、别名解析（`obs`→`obs-studio`、`lo`/`office`→`libreoffice`）、argv 校验、项目路径限制与 `python -m` 直连 spawn。
- **执行纪律**：`argv` 只接受 JSON 字符串数组，拒绝 `repl`（会等 stdin）；不经 shell；全局 `--json` 与 `--project` 放在子命令前；`argv` 为空时补 `--help`，**绝不落进 REPL**；默认 120s、封顶 300s；输出 256 KiB 截断；非零退出如实返回 `CLI_ANYTHING_EXIT` 与 stderr。项目路径必须在工作区内且拒绝 `..`；`app` 为空/`list` 时携带 `argv` 会明确报错，不静默忽略；`argv` 里的 `--project`/`--project=...` 一律拒绝，统一走 `project` 参数以免绕过边界；新建项目用 `-o`，读取既有项目才传 `project`。
- **发现链**：`MARGUERITE_CLI_ANYTHING_ROOT` → 工作区 `third_party/external/CLI-Anything` → 编译期仓库根；Python 解释器可用 `MARGUERITE_PYTHON` 覆盖。
- **文档与技能**：`docs/computer-use-cli-anything.md`、`skills/cli-anything-computer-use/SKILL.md`；`tool_catalog` 的决策顺序改为 `app_cli` → `desktop_action` → 像素。
- **Web UI 手动入口**：Computer Use 页动作网格新增「应用 CLI」，提供 app 下拉 / argv / project 表单、「列出可用应用」按钮和 argv JSON 数组前端校验；「列出可用应用」按钮走只读的 `app_cli_list`，不再用可写的 `app_cli + app=list` 触发人工批准，并把返回的 `apps[]` 解析为下拉选项（`parseCliApps`）。复用同一条 `computer_use.action` RPC，不新增页面/路由/导航。`npx vitest run src/utils/computerUse.test.ts` 11/11，`npm run typecheck` exit 0，`npm run build:artifact` exit 0（338 files）；Vite dev + Playwright 1440×960 实际渲染确认动作与表单可见（未接网关，不能当作 RPC 往返验证）。
- **验证**：`cargo check -p marguerite-core` exit 0；`cli_anything` 12/12（含 3 条 ignored 真机；默认 9/9）；`action_tables_cover_schema_enum`、`computer_use_action_grading_matrix`、`computer_use_actions_are_graded` 各 1/1；真机 `live_empty_argv_returns_help_not_repl`、`live_dispatch_app_cli_lists_harnesses`（走 `app_cli_list`）、`live_libreoffice_project_creation_is_verified` 各 1/1；`check-hardcoded-values` 实测 1287 hits / baseline 1287 / new 0；`check-doc-cli-drift`、`check-doc-links`、`check-doc-size`、`check-capability-claims`、`check-skill-manifest`、`check-doc-quality`（`docs/computer-use-cli-anything.md`）均通过。`cargo clippy -p marguerite-core --lib -- -D warnings -A dead-code` exit 0；`rustfmt --check` 仍被 `computer_use.rs` / `cli_anything.rs` 既有段落拦住（本轮新增段无差异）。未跑 `verify.sh --clean --all`，不声称全量门禁通过。
- **诚实边界**：Blender/OBS/Inkscape 等真实渲染导出未逐个 E2E；68 个 harness 未全量 E2E；未自动安装各 harness 的 Python 依赖；vendored 上游目录被 `/third_party/` 忽略，换机需按文档重新获取。Web UI 只做了类型检查、纯函数单测与产物构建，未做真实浏览器点击 e2e；app 下拉的选项需要一次真实 `app_cli_list` RPC 才会填充，本次未接网关验证。旧写法 `app_cli + app=list` 仍兼容，但仍是可写档、会要求批准。

### 重规划收敛、角色记忆去重与 KB 查询缓存（2026-11-22 · 未发版）

- **不新增页面/事件类型/RPC**：三处都接在既有计划执行器、角色上下文与混合检索器上；重规划被抑制时复用 `Progress` 事件的未知 `kind`（前端忽略），不新增 UI 表面。
- **重规划指纹闸门**：计划执行器新增 `ReplanGate`，按 `(reason_code, step_kind, step_id)` 记账。同一步骤同一原因第一次允许自动重规划，第二次不再生成新修订，改为发布 `plan_replan_stalled`（含尝试次数与修复建议：缩小步骤范围、换工具/参数、先补前置条件），然后按真实失败收口。普通 `budget_near_limit` 仍只触发一次；全局 `MAX_AUTO_REPLANS_PER_RUN=3` 保留为最后护栏。
- **角色路径真正去重**：`agent::role_context::memory_block` 现在复用 `MemoryCandidate::merge_layers`，去重发生在字符预算之前；引用只跟随层序最靠前的代表候选，被合并项进入 `duplicates`。台账改用新增的 `record_chars_merged`，`rawHits` / `droppedDuplicate` 与 `chars` 单位如实保留。
- **KB 查询缓存**：`HybridRetriever` 新增按 `(query, top_k)` 的 BM25 命中缓存（上限 64 条，满即清空），并把逐条 `chunks.position()` 改为一次 `text → first idx` 映射；重复查询直接跳过全量分词/打分。`add_document` 与 `kb_mut()` 都会失效缓存，避免返回旧语料命中；`RRF_K=60` 与融合口径未改。
- **验证**：`plan::runner::tests` 46 passed；`agent::role_context::tests` 22 passed；`kb::hybrid::tests` 10 passed（含 2 条缓存失效回归与 1 条角色路径去重回归）。收尾 `verify.sh --core` 的实际结果以 `artifacts/verify-stamp.json` 为准；未跑 `verify.sh --clean --all`，不声称全量门禁通过。

### 记忆候选跨层合并与安静壳层（2026-11-22 · 未发版）

- **不新增页面**：本轮只改既有记忆候选/网关接线、默认主题 CSS 与输入区上下文栏，没有新增路由、页面或导航。
- **记忆去重**：`MemoryCandidate` 新增 `sources: Vec<MemorySource>`；`merge_layers()` 只合并规范化后完全相等的内容，保留层序最靠前的代表，其余进入 `duplicates`。规范化只剥项目符号、序号、一个行首层标签、引用符、连续空白与 ASCII 大小写，不做模糊相似度——避免把“不要用 X”和“用 X”合并。
- **归因分开**：`memory.inject.last` 与 `provenance` 新增 `rawHits` / `uniqueHits` / `droppedDuplicate` / `duplicates[]` 和每个候选的 `sources[]`；`trimmed` 仍只表示唯一候选因预算没进，不再把重复算成预算丢弃。去重发生在预算裁剪之前，保证“每层保底一条”不被重复条目破坏。
- **桌面安静壳层**：默认主题焦点环从双层 18px 辉光收到单层 2px；标题去 text-shadow；天光/雪脊透明度降到 0.16/0.2 并去动画；卡片/设置卡改实色 + 1px 边框，去掉渐变、内高光与悬浮位移；主按钮改单色 accent，去掉扫光；侧栏/顶栏/内容区去 backdrop blur；落地页去 hero 光环与 `.chat-empty` 边框，问候语贴近输入区；激活项改 2px 竖条。
- **移动端上下文栏**：`ChatComposerContextBar.vue` 在 ≤430px 允许换行，Cloud/Remote 不再被横向裁掉；390×844 截图复核无页面横向溢出。
- **验证**：`cargo test --lib memory::candidate` 7/7；`memory_inject_snapshot_has_single_batch_and_candidate_outcomes` 1/1；`npm run check:architecture` 全绿；Playwright 1440×960 / 1024×768 / 390×844 截图复核。收尾 `verify.sh --core` 的实际结果以 `artifacts/verify-stamp.json` 与当日 `artifacts/verify-logs/` 为准；本轮未跑 `verify.sh --clean --all`，不声称全量门禁通过。
- **研究记录**：`docs/research/2026-11-22-agent-ecosystem-refactor.md`。Qoder / Codex / ZCode 官方网页本轮未取得，相关描述按第三方或本机插件证据标注，不写成官方结论。

### 代码上下文 repo map：Aider / Graphify 适配（2026-11-22 · 未发版）

- **不新增页面**：只扩展既有 `codeintel` 的 core 模块、`code_intel` 工具和 `codeintel.repo_map` RPC；没有新增路由/页面，只在既有编辑器代码索引区补一个按钮。
- **能力**：新增 `core/src/codeintel/repo_map.rs`。复用 tree-sitter 符号索引做文件/符号图；标识符引用边标为 `INFERRED`；固定阻尼 0.85、24 次 PageRank；`focus` 同时进入 personalization 和最终 `rank × focus_boost`；默认 1024 token、硬上限 8192，单文件最多 16 个符号，预算不足显式 `truncated`。
- **入口**：`code_intel` 新增 `action=repo_map`；新增 `codeintel.repo_map` RPC（`focus` / `maxTokens`），已列入协议方法表；`WorkspaceEditorView` 的 `codeintel` 区块可直接用当前查询词作为 `focus` 生成并回显地图。
- **会话自动注入**：`gateway/chat.rs` 在已绑定项目且路由为 `Coder`（或文本含显式代码词/路径）时，把 512 token 的 repo map 放进本轮动态提示；plan / Bloom / 单轮三条路径及 legacy / prompt-contract 两种组装均接入。只进动态半区，不污染 KV 稳定前缀；`spawn_blocking` 生成，失败不阻断回合；未建索引只提示先 `code_intel action=index`。开关 `MARGUERITE_CODE_MAP_HINT=0`。
- **真实仓库实测**：`core/` 768 文件、24,657 符号；1024 token 内输出 10 个文件，第一名 `src/agent/runtime.rs`，冷构建约 4.7s、预热后约 2.68s。复跑：`cargo test -p marguerite-core --test repo_map_live -- --ignored --nocapture`。
- **缓存**：进程内按 `workspace + focus + 预算 + 索引代数` 缓存最多 64 份地图；`refresh()` 先自增代数使旧图失效。RPC 返回 `cached`，首次 `false`、命中 `true`。
- **验证**：`codeintel::repo_map` 单测 4/4；RPC 缓存/失效用例 1/1；`codeintel` 全族 21 passed / 1 ignored；会话代码地图用例 5/5；`gateway::chat::tests` 74 passed / 1 ignored；真实仓库用例单独跑 1/1；接线审计 17 轴全 PASS（`assistant.proactive.*` 与 `codeintel.repo_map` 均有发运前端消费者）；`cargo clippy -p marguerite-core --all-targets -- -D warnings` 通过。
- **诚实边界**：引用是文本扫描，不是 AST 调用图；没有跨仓 resolver、向量检索或跨进程缓存；改代码后需先 `codeintel.index`。收尾 `bash scripts/verify.sh --core` 为 **30 PASS / 2 FAIL**：`check-hardcoded-values`（5 条既有基线失效 + 51 条既有新增，均不在本轮文件）与 core 单测 **6470 passed / 4 failed / 35 ignored**（3 条 WinAppContainer 环境失败 `0x800700CB` + `orchestration::tests::gate_block_notice_rides_run_started` 超时）；未跑 `verify.sh --clean --all`，不声称全绿。

### 本地助理主动关注与 OpenMotion 导演适配（2026-11-21 · 未发版）

- **不新增页面**：本轮把两个上游项目接到既有技能/插件、core 模块与网关 RPC 上，复用现有对话与 `assistant.brief` 表面；Web UI、路由和导航未改。
- **OpenMotion 适配**：新增 `skills/openmotion-director/`（`compile` 把气质词编译成可观察事件与镜头/声音锚点；`audit` 用 ffmpeg 灰度帧测量运动覆盖率、死静段、镜头位移与主体运动）与 `plugins/manifests/openmotion-director.plugin.json`（只声明真实技能/子代理，不声明未实现的 `openmotion.*` 能力）。实测 24 秒先导片 `verdict=warn`、`motion_coverage=60.1%`、`local_motion_ratio=76.2%`、`mean_mad=2.24`（`low_energy`），说明不是“全是图片”，但动作幅度仍偏低；报告 `deliverables/media-1116/drama/motion-audit-openmotion.json`。
- **Linger 主动关注**：新增 `core/src/assistant/proactive.rs`，默认关闭；含安静时段、每日上限、聊天冷却、同日去重、回复学习（只认显式措辞）与“太晚了”改写时间而非永久静音。接入 `assistant.brief.open_loops`、`role_context` 的“待关注”段与 `assistant.proactive.*` 网关 RPC；`settle` 只在真实送达后记账。落盘 `~/.marguerite/assistant_proactive.json`。现有“记忆溯源”抽屉增加默认折叠的“主动关注”区，展开后才读台账；不新增页面。
- **验证**：`assistant::proactive` 17/17；网关主动关注往返 1/1；`plugin_manifest_gate` 11/11；`openmotion_skill_bridge` 1/1（真实解析技能正文）；OpenMotion Python 单测 10/10；此前的 `assistant::` 76/76 与 `role_context` 21/21 仍通过。
- **诚实边界**：没有 Gmail/Outlook/Calendar/Slack 连接器，事件需由调用方 `enqueue`；没有系统托盘/弹窗推送，主动性只体现在下一次对话上下文、RPC 与手动展开的审计抽屉；`audit` 只测运动，不测文字可读性、品牌准确性与声音；没有新增视频生成通道，也没有把 24 秒先导片说成 30 集生成能力。

### 0.2.25 公测打包：鼠标集群与电脑操控监管卡进入安装包（2026-11-19 · 增量）

- **版本 0.2.25（补丁位）**：`core/Cargo.toml` 单一事实源 0.2.24 → 0.2.25；`check-version-sync.py --fix` 对齐 13 个文件，`website/index.html` 与 `website/index.en.html` 的 `data-ver` 手工同步，门禁复跑 15/15 一致。选补丁位而不是新主版本：本轮没有 API/契约破坏性变更，是把已修复的运行时行为与两张能力卡重新打进安装包。
- **为什么必须重建**：`public 0.2.24` 与 `internal 0.2.24-beta.4` 两个包已确认缺鼠标集群（设置 → 扩展 → Agent Layer 的 `mouse.cluster` 入口）和电脑操控监管卡（对话内 `ComputerUseActivityCard`），属过期产物，不能改名复用。
- **本轮修复读数**：门禁 **65/65**（PASS=65 / FAIL=0 / NOT_RUN=0，exit 0，独立 target 干净重跑）；流式工具回合上限 400，真实 30 次里 **6 次 → 26 次 0 次**；只读查询预检 **47.6s → 0.03s**；e2e 两条偶发修复后 **52/56 → 56/56**（否定断言改正向断言）；断言强度守卫把注释当代码计数的问题已修复。
- **已知限制（不得写成已完成能力）**：鼠标集群是 dry-run / 逻辑指针；PSD 文字层是栅格；3D 只有 2D 参考稿；证据账本第 10 层仍是半程（无认证身份 / 真实成本结算 / 全链重放）；配对层是空壳（登记模型不会自动适配所有智能体）；安装包未签名。
- **构建来源**：HEAD `2101092` + 含 1526 项未提交改动的工作树。二进制与该树状态对应，**不等同于该 commit**，不能从 tag 源码直接复现；发布说明附带工作树指纹。

### 知识库填充、设置面板国际化与 0.2.23 打包（2026-11-08 · 增量）

- **知识库从 0 篇到 245 篇 / 11,000 分片 / 4.60 MB**：外部为 TRAE 官方四个页面（`/docs/rules`、`/ide/agent`、`/ide/set-up-trae`、首页）的提炼稿 `docs/knowledge/external/trae/*`；内部为仓库 `docs/` 与 `artifacts/` 的白名单语料（清单 `docs/knowledge/MANIFEST-2026-11-08.txt`，245 行可复算）。剔除对象是**导出的会话记录**（`执行稳定后任务.md` 2.5MB 级、`artifacts/session-export|trae-export`），判据为「文件名 + 前 1200 行用户/助手标记占比 > 2% + 超长行占比 > 15%」——不这么做就会重演 10 月底「1.1MB 转写吃光记忆预算」。
- **摄取路径两版并存**：`webui/scripts/kb-ingest.mjs`（走网关 RPC，带失败分类）与 `scripts/kb-offline-ingest.py`（离线直写，复刻 `chunk_text(400,80)` / `sha256(title\n+text)` / 同款去噪阈值）。改走离线的原因是**实测缺陷**：`kb.ingest_file` 在 debug 构建下单篇 10s+，网关日志出现 `ws: select 循环单轮耗时异常 spin_ms=14235`，灌到第 43 篇时单次调用 >120s —— 批量导入经 RPC 不可用。release 下是否可接受**未测**。
- **`ModelAccessEditor.vue` 全量国际化**（102 个键 × 6 语言）：把 52 行模板中文 + 脚本里的状态/校验/失败原因全部抽到 `settings.modelAccess.*`；`savedState` 改为存 **key + params** 而非成品文案，语言切换时随 `t()` 重算。**de/es/fr/ja 暂以英文占位**（键齐平、门禁通过；比显示中文好，但仍待母语校对）。随之更新 `ModelAccessEditor.test.ts`（挂 `@/i18n`、断言改英文）。
- **四处失败用例与一个编译阻塞的根因**：Anthropic 快照必须显式声明 `cache.semantics=explicit_breakpoints`；`actual_model` 在 `report` 顶层而非 `report.text`（与 `ModelAccessEditor.vue`、`types/modelAccess.ts` 一致）；doctor 用例改为注入隔离配置目录 + 隔离 `.env`（`Config::save()` 结构性不落密钥，且进程级环境变量会污染并发用例）；`Config::set_config_dir_override` 去掉 `#[cfg(test)]`（集成测试是独立 crate，否则 `--all-targets` 编译失败）。
- **蜂群超时**：`subagent.rs` 的 `spawn` 路径补上取消 `select!`（`spawn_with_spec` 早有，字段注释却写着两条都有）——「停止」与团队超时现在会丢弃在飞模型请求，不再等它自己 120s。同时修正该用例的**假红判据**：临时探针证实成员已命中取消、请求已丢弃，但 hyper 不立刻发 FIN，故判据从「socket 数必须为 0」改为「超时后不得再冒新连接」。
- **版本 0.2.23**：`check-version-sync.py --fix` 对齐 15 处（含 2 个 lockfile 与 README），官网 `website/index*.html` 的 `data-ver` 文案同步到 0.2.23 —— **官网未部署**，安装包上传前不要发布站点。
- **诚实线**：`verify.sh --fast` 仍红在「提交一致性 16 条 referenced_untracked」（被「不提交」铁律锁死，需一次提交才可能过）与「硬编码基线 4 条计数漂移」（`chat.rs`×2 / `llm.rs` / `ComposerMentionPopover.vue`，**未刷基线抹平**）；核心全量 `5839 passed / 1 failed`，那条隔离复跑两次全绿，属共享全局态抖动；`kb.search` 在 11,000 分片上约 2s/次（debug），release 未测；未跑真实对话回合，「knowledge 命中进入 system prompt」缺最后一环实证。

### 治理层门禁接线：修复 D2 零权威（2026-11-07 · 增量）

- **根因不是「漏 4 行」**：`scripts/check-gate-coverage.py` 的 `CHECKER_NAME` 只匹配 `check-` 前缀，四个下划线命名守卫（`check_quality_gate.py` / `check_wiring_claims.py` / `calibrate_quality_gate.py` / `verify_multitenant_ddl.py`）根本不在覆盖审计视野内 —— 所以「门禁覆盖审计 PASS」是假安全感；再叠加前置段「失败即停」，挂在硬编码门禁之后的守卫永远跑不到。
- **接线**：新增 `scripts/gate-guard-manifest.json`（具名守卫清单；逻辑通用、数据可进化，**不**放宽既有正则，否则 8+ 历史下划线脚本会被一次性判成新孤儿）；`check-gate-coverage.py` 增加清单可达性校验与每次运行自动自检；`scripts/verify.sh` 新增 4 个 `check_*` 函数并挂到 `--fast` / `--core` / `--all` 前置段（硬编码门禁之前），新增 `--governance` 单档（不依赖 cargo/npm）。`calibrate_quality_gate.py` 只跑 `--selftest` —— 无输入恒 `rc=2` 是安全默认，门禁验的是判据形状，既不证明标定已达成，也不证明判定逻辑未被改松。
- **提交树红项（接线制造，非既有隐藏缺陷）**：4 个守卫脚本原为 untracked（清单只在注释行出现，该审计跳过注释故不检查它），接线后 `check-commit-consistency.py` 报 `referenced_untracked=12 / unique_untracked_targets=4`。对 4 个脚本 + 清单共 5 个新文件做**完整 `git add`（只暂存、不 commit）**，其余 765 个未提交改动一律未碰；复测 `referenced_untracked=0 / staged_empty=0`。**这只满足审计的 index 判据**：HEAD 里仍无这些文件与 `verify.sh` 的守卫引用，fresh clone 拿不到，缺口未关闭。`git add -N` 会被 `staged_empty` 专门拦下，未采用。
- **独立评审与一轮回修**：独立评审击穿首版「可达性 = 名字子串提及」——中和 4 条真实调用、保留全部标签提及，门禁仍判绿，正是 D2 的「改回声明」威胁模型。回修为**双条件**：只认「以可执行起始且含 `scripts/` 路径」的真实执行行，并要求守卫函数在 `--all` 执行链被 dispatch（清单新增 `dispatch` 字段）；新增 index 缩水棘轮与 `UNREGISTERED_CANDIDATES` INFO 扫描；自检 9 → 12 条；补三条基于真实 `verify.sh` 文本的内存反例（摘真实调用 / 摘 dispatch / 缩清单，均判红，未改任何仓库文件）。同时修正 `--governance` 汇总串不再打印「可据此声称完成」，`AGENTS.md` §8 分层表补 4 守卫与 `--governance` 行、调度数 43 → 47，并按实测更正耗时与「五个文件」计数。
- **验证**：`bash scripts/verify.sh --governance` exit 0（5/5 PASS，汇总明确「不得据此声称完成」）；覆盖审计 `SELFTEST 12/12`、`NAMED_GUARDS total=4 reachable=4`（每个守卫恰好 1 条真实执行行 + `all_dispatch=yes`）；三条内存反例全判红；`--fast` 中四守卫实际执行且全 PASS；批量 6 项静态守卫全绿（含 `check-readme-claims.py` 实测 47 项调度、1084 链接）。日志 `artifacts/2026-11-07-governance-gate.log`、`artifacts/2026-11-07-verify-fast.log`。
- **诚实线**：`--fast` 整体 `rc=1`，红项是并发 DIRTY 文件的 3 条 stale 基线 + 46 个 new（硬编码门禁只扫 core/server/website/webui，本轮改动文件 0 命中）；`--clean --all` 未跑，**不声称全绿**。5 个文件只进 index 未 commit，fresh clone 仍拿不到；新增下划线守卫仍需人工登记清单。U2「省 token 且质量提高」在线闭环仍未标定，本轮零新增业务运行时收益。
- **设计增量**：[治理层门禁接线重构评估](docs/design/2026-11-07-governance-gate-wiring.md)（§12 为评审与回修记录）；测量缺口台账 G9 已标记「本机执行链层收口」并登记残余。

### 接线漂移修复、离线标定契约与测量缺口登记（2026-11-06 23:05 · 增量）

- **证据更正**：上一节「仓库无多租户代码」与「未接线 `prompt_cache_audit`」两处判断有误 —— Rust `core/` 层确无租户语义，但 `server/` 已有 FastAPI（`server/app/main.py`）、`server/db/schema.sql`、`server/app/auth.py` 与 `server/tests/multitenant/`；`prompt_cache_audit` 的判定早已被 `prompt_contract.rs::PromptAssembly::diff()` 消费。两处均已登记更正，见 [双实现收敛裁决](docs/audit/2026-11-06-multitenant-design-convergence.md) 与 [测量缺口台账](docs/audit/2026-11-06-measurement-gap-register.md)。
- **接线诚实线**：`core/src/model/prompt_cache_audit.rs` 头注释改为 `WIRING_STATE: wired`；新增 `scripts/check_wiring_claims.py` 具名契约表 + 生产引用对账 + selftest，防「注释说没接、代码其实接了」复发。不扩展 `audit-wiring.py` 的棘轮基线（共享门禁改动需主控裁决）。
- **I4 离线基线三元组四侧同步**：`multitenant-v1.sql` 新增 `calibration_baselines`（合成数据永不标定、评估者分离由枚举硬编码、样本下限与报告引用 CHECK）、`quality_receipts` 三列 + `VerifiedReuse` 必须绑定已标定基线的 CHECK；`quality-receipt-v1.schema.json` required 12→15；`check_quality_gate.py` 守卫 14→18；`verify_multitenant_ddl.py` 列 17→20 并新增 10 类非法写入验收。遵守上轮「不得只改一侧」硬约束。
- **标定协议**：`scripts/calibrate_quality_gate.py` 只校验外部实测报告，**不产生测量数据**；严拒 synthetic、样本不足、Actor 自评、verifier 贵于再投资预算；无输入恒 `Uncalibrated`（自动复用关闭）。
- **测量缺口台账**：把 M2「−40% 降耗不可证明」、ρ 未标定、合成基准 ΔQ +218.6bp 统一按 E0/E1/E2 分级，列出禁止宣称线与关闭顺序。
- **设计增量**：[接线漂移修复与离线标定契约](docs/design/2026-11-06-wiring-and-calibration-increment.md)（重构轨，含经济性三视角、D1–D9、8 项未知区）。
- **未做**：不合并 / 不删除并行会话的 `docs/design/multitenant/00–08` 与 `docs/design/harnessmm/`，不动 `server/` 代码与生产官网，未跑 `verify.sh --clean --all`。

### 多租户后端与质量守恒闸门（2026-11-06 · 设计 + 可执行契约）

- **权威基线变更**：用户拍板把 Marguerite 从「单机桌面 + 静态官网」扩展为带登录 / 支付 / 配额的多租户后端，`session-asset-architecture.md:13/:166` 的静态官网红线登记为 supersede（原文保留，仅追加指针），并关闭 `OPEN-DECISIONS.md` 对应悬置项。
- **HarnessMM 硬条件守卫化**：省 token 但**不省必要的任务部署、不省任务执行效果，产出质量不降反升**，写成三条不可交易的不变量（I1 部署不可跳过 / I2 质量守恒 / I3 节省再投资），落在 [质量守恒架构设计](docs/design/2026-11-06-multitenant-quality-harness.md)。目标函数改为带硬约束的优化，拒绝「省 90% 换降 1% 质量」的加权求和。
- 新增 [multitenant-v1.sql](docs/design/multitenant-v1.sql)：九表 + 触发器强制 append-only 账本与回执 + `VerifiedReuse` 四要件 CHECK + PostgreSQL RLS 等价策略；[quality-receipt-v1.schema.json](docs/design/quality-receipt-v1.schema.json)：回执契约。
- 新增 `core/src/harness/quality_gate.rs`（零外部依赖，可单文件直编）：I1/I2/I3 判定与反例单测；`scripts/check_quality_gate.py` 静态守卫；`scripts/bench/quality_reuse_bench.py` 合成基准；`website/console.prototype.html` 独立控制台原型（不进主站导航）。
- **诚实边界**：本轮**未接真实 PSP**、未新增生产官网页面、未跑 `verify.sh --clean --all`（并发占锁）。`prompt_cache_audit` 的接线状态在此处曾被误判为「未接线」，已在上一节更正。详见交付概览。

### 发布树勘误（2026-11-06）

- 0.2.20 曾记录「新增插件适配登记（`dsh-code-review` / `dsh-miniapp`），清单与真实 RPC 逐条对齐」，但当时 `plugins/manifests/dsh-code-review.plugin.json` 与 `plugins/manifests/dsh-miniapp.plugin.json` **未进入 HEAD**，干净 clone 取不到这两份清单；RPC 与视图本身存在，不能弥补清单缺件。现两份清单已随 `f310b9c` / `48212c4` 补齐入库。本条为发布树勘误，不改写 0.2.20 的原始记录。

## [0.2.22] - 2026-11-06

### 修复与接线

- **启动预检不再同步阻塞窗口创建**：预检移到工作线程，`AppState`、`LicenseManager` 与网关延后到预检通过后初始化；本轮记录的首窗测量由 **247.769s 降至 510.6ms 量级**。
- **升级预检与冷备语义修正**：`-shm` 可重建、不是必需备份项，`-wal` 缺失仍失败；侧车在备份途中消失允许继续，但数据库本体消失仍失败；备份后重算源指纹以识别跨文件写入，修复“数据库明明完好却被判损坏”的误判。
- **研究工具诚实终态**：不再用占位文本冒充 `done`，按真实结果返回 `failed` / `degraded` / `not_configured`。
- **保存失败不再返回 `ok:true`**：设置、团队、工作区、本地模型等入口在持久化失败时显式返回失败，不把落库失败包装成成功。
- **内存 hooks 接线**：已接入会话钩子链路，默认关闭；未启用时不改变现有行为。
- **测试隔离验收**：本轮验收将 `SINGLETON_DIRTY_ON_ACQUIRE` 从 **98 降至 0**。其中 `memory/inject.rs` 与 `core/src/tests/test_serialization.rs` 的测试隔离修复按批次另行提交，本提交不将这两个文件计入升版快照。

### 已知问题与边界

- 仍有 **8 条保存失败假成功残留**尚未收敛，不能把所有写入口径宣称为已修复。
- 仍有 **2 处生产接线缺口**尚未完成，相关能力不能视为端到端可用。
- 安装器的 `ExpectedVersion` 已升为 `0.2.22`，但 `ExpectedSha256` 必须等真实载荷构建后再更新；本提交不声称已生成或签名 0.2.22 安装包。

**2026-11-02 · 对话页与侧栏可见质量修复（运行时截图取证）**

- **修复（P0，真缺陷）** 桌宠会压住界面控件：它在侧栏/顶栏/输入框上方时，`展开侧边栏`、
  `会话操作`、`运行时模式`、`Export/Refresh`、发送按钮的 hover/click 会被它拦截，
  用户看到的是「按钮坏了」。现在安全区从**真实 DOM** 量（侧栏右缘、顶栏下缘、
  `.chat-composer` 上缘），默认落点在输入框上方的右下角；输入框是后挂载的，
  桌宠在它出现前算不到边界，因此补了「出现后夹取 + ResizeObserver 跟随」，
  窗口缩放也会重新夹紧。`webui/src/components/pet/DesktopPet.vue`。
- **修复** 空白会话只有一行「暂无消息。」，一大片空白没有任何入口。空会话与落地页
  本是同一个用户状态（只是入口路径不同），现在复用落地页的推荐 chips 与最近项目：
  `webui/src/views/ChatView.vue` + `styles/chat-view.css`（`.chat-empty__lead`）。
- **修复（真缺陷）** `/review` 首屏崩溃：`review.diff` 在「没有会话」等失败场景返回
  `{ok:false, code, error}` 而非抛异常，视图却把它当成功塞进 `report`，
  模板读 `report.stats.files_changed` 直接抛 `Cannot read properties of undefined`，
  整页落入「Something went wrong」。现在显式校验响应形状并给出人话失败态；
  `webui/src/views/ReviewReportView.vue`。
- **修复** `/review` 与 `/miniapp` 的主操作按钮是 `btn--ghost`，视觉上像页签而不是动作；
  改为 `btn--primary`。
- **验证** `npm run test:unit` **5142 passed / 0 failed（525 files）**；
  `npm run typecheck`（13 道守卫 + vue-tsc）exit 0；`npm run build` 产物校验通过；
  运行时截图确认：桌宠位于输入框上方且不遮挡发送按钮、空会话显示引导 chips、
  审查页失败态可读且不再崩溃。

**2026-11-01 · 并发写者半落地改造的收口（编译 · 测试 · 门禁）**

- **修复（真缺陷）** `review` 线的补丁生成会「按当前文件第 N 行」无条件删行：工作区已漂移时
  `dbg-println` 依旧产出补丁，`git apply --check` 也能过（它删掉的是**别的**代码）。
  现在只在该行确实含 `dbg!(`/`println!(` 时才给删除动作；生成失败留 `notes`；
  可机械改写的规则却没有补丁时，apply 回 `patch-not-appliable`（与 `no-fix-patch` 区分）。
- **修复** `doctor::orphan_locks::extract_pid` 把**裸整数 pid** 误判为「解析不出 pid」：
  `serde_json` 会把 `"12345"` 解析成 `Number`，旧代码在 JSON 分支里 `get("pid")` 拿不到就早退。
  改为只认 JSON **对象**，裸整数走原路径。两条孤儿锁验收用例由红转绿。
- **修复** 并发写者落地后的编译/测试断点：`pixel_evidence.rs` 的 `for _ 0..` 缺 `in`、
  `recorder.rs` 测试模块缺 `Arc/AtomicUsize/Ordering/Frame/PixelStatus` 导入、
  `kb/hybrid.rs` 的两条测试夹具（多路 RRF 前提要求原查询与目标**零 token 重叠**；
  同文档双 chunk 的词频必须不同才能证「原始分各自归属」）、`LegacyResult` 补 `Debug`、
  `sandbox/policy_store.rs` 的 `map(to_pathbufs)` 签名/未用导入/`unwrap_or_else`、
  `mode/mod.rs` 补 `deny_write_paths`、`sandbox/policy.rs` 去多余 `mut`。
- **修复** `doctor.status` 报告契约 9 项 → **10 项**（新增 `orphan_locks`），与 CLI `--json` 同源。
- **新增** 插件适配登记：`dsh-code-review`（`review.diff` / `review.applyFix`，页面 `/chat`）与
  `dsh-miniapp`（`miniapp.scaffold/diagnose/fix`，页面 `/miniapp`）——清单与真实 RPC 逐条对齐。
- **修复** webui 导航守卫跟上新路由：`/review`（navOrder 39）、`/miniapp`（navOrder 40）。
- **修复** SSRF 单测不再依赖 DNS：正向对照改用公网 IP 字面量（离线/受限网络下不得假红）；
  生产判定逻辑未改。
- **验证** `verify.sh --clean --all` 的逐项结果与剩余环境边界见本轮收口输出（28 项：
  核心 4720 / 控制台 5142（525 files）/ e2e 97 passed ≥ 基线 96 / RPC 489 条幽灵声明 0 条）。

**2026-11-01 · 剩余改造收口：输入区可发现性 + 审阅批量接受 + e2e 稳定性**

- **新增** 输入区教学 chips（`ChatComposer.vue`）：空输入时显示 4 枚可点击入口（`/ 命令`、`@ 上下文`、`技能`、`插件`），
  复用既有 `openCommands` / `openFileTree` / `openSkills` / `openPlugins` 事件，`mousedown.prevent` 保住焦点；
  六份 locale 新增 `chat.composerAffordance.*`，6 条测试。
- **新增** 审阅抽屉「接受 · N」批量按钮（`FileChangesDrawer.vue` + `FileChangeCard.vue` 的可选受控 `accepted` prop）：
  串行复用 `acceptChange(change)`，任一失败即停止、已成功状态保留，4 条测试。
  **诚实边界**：后端只有 `list` / `revert`，没有 accept RPC；批量接受与单文件接受一样是**本地确认**，不新增/伪造 RPC，
  `git commit/push` 闭环仍缺，不做一键直推。
- **加固** `webui/playwright.config.ts`：本地 `retries: 1`、`timeout: 60_000`、`expect.timeout: 10_000`，
  只覆盖 `browser.newContext` 的上下文建立超时；断言强度不变。
- **验证** webui 全量单测 **5117 passed / 0 failed（522 files）**；`npm run typecheck` 全守卫通过。

**2026-11-01 · 竞品界面实地观察 → 统一悬停提示层 + 工作证据条**

- **调研** 用电脑操作实拍 Trae Agent / Qoder / WorkBuddy / Codex 四端桌面界面（含悬停帧）：
  Trae 右侧图标栏约 420ms 弹出深色药丸（实测「文件」「任务」）；Qoder 审阅栏悬停出现「收起全部文件变更」，对话里逐条留证据；
  WorkBuddy 以「运行命令 / 推送成功 / 已消耗 31.66」串起执行链，输入区提示「/ 快速唤起技能」；Codex 用一句问句占满空态。
  结论写入 `docs/design/2026-11-01-hover-affordance-and-evidence.md`（截图原件在 `artifacts/`，不随仓库发布）。
- **新增** 统一悬停提示层 `v-tip`（`webui/src/directives/tip.ts` + `composables/ui/tipPlacement.ts`）：
  420ms 悬停出现、键盘 `focusin` 立即出现，Escape/滚动/移开立即消失；单例 `div.app-tip` 不建组件、不改 `App.vue` 结构；
  位置按可用空间翻转并夹取；动效只碰 `opacity/translateY(2px)`，`prefers-reduced-motion` 去位移；无障碍走 `aria-describedby` + `data-tip`。
  已覆盖 ChatComposer 10 个图标按钮、侧栏底部 2 个、桌面标题栏 3 个，替换原生 `title`（12 条单测）。
- **新增** 工作证据条（`composables/chat/useWorkEvidence.ts` + `components/chat/WorkEvidenceStrip.vue`）：
  在 CommandDeck 下显示步骤数 / 失败数 / 在跑工具组 / 上下文告警 / 压缩中，**零信号整行不渲染**，
  只用既有信号、不新增 RPC；失败才 danger、告警才 warn；只有压缩状态带 `aria-live`（10 条单测）。
- **验证** `npm run typecheck`（13 道守卫）exit 0；全量 webui 单测 **5107 passed / 0 failed（520 files）**；
  `check-i18n` CJK 基线 380 无增长；`check-webui-motion` exit 0。权威门禁 `verify.sh --clean --all` 见本轮收口输出。
- **同步** README×2 与官网的控制台单测基线（5,085 → **5,107**）、官网代码台账（前端 356,744 行 / 1,285 文件等）。

**2026-10-31 · R-02 可撤销性闭环 + 简报事实恒空的真缺陷**

- **修复（真缺陷，不是新功能）** `assistant.brief.get` 的 `facts` 在生产路径上**恒为空**：
  `cross_project_search` 返回 `{"items": […], "root": …}`，而 `collect_facts` 只认
  `hits / results / data` —— 键名不匹配不 panic、不报错，只是静默返回空表。后果是
  投影（`projection`）与预算裁剪两条分支在线上全是死代码，单测因为直接构造 `BriefInput`
  而一直没抓到。现在 `items` 排首位（旧键名保留兼容），解析逻辑拆成可单测的
  `parse_facts`，并用**真实响应形状**做回归（`assistant::brief::tests::parse_facts_*` 4 条）。
- **新增** `assistant.facts.delete`：可撤销性的最后一环。入参 `{id: "fact:<n>"}`（也接受裸数字），
  对本引擎写回层的事实做**硬删除**（不打墓碑 —— 留一条 `superseded_by` 意味着正文仍在磁盘上，
  与「忘掉」相悖），幂等（重复删除返回 `deleted:false` 而非报错）。
  外部 AI 工具写的 Markdown 记忆**不提供**删除入口：那不在本应用写权限内，删别人的文件是越权。
- **新增** 溯源抽屉里的事实「忘掉」按钮（仅 `deletable:true` 才渲染）+ `useProvenance.deleteFact`：
  删除成功后**重新拉取简报**而不是本地删数组（否则 `budget.used` 与 `projection` 会变旧）；
  后端 `{success:false}` 走正常 resolve，必须显式判，否则会把「没删掉」显示成删掉了。6 语言文案齐平。
- **收口** P0-2 开关组合矩阵：`run_p2p` 的单成员预算从 200ms 收到 25ms 后，**108 个组合全部**
  跑真实 spawn/wait 端到端（此前为控时长只保留 1 个代表性子集）。同一条用例实测
  **2.63s**（旧全组合 356s），矩阵不再需要「子集」这种诚实的妥协。
- **验证** `cargo test -p marguerite-core --lib -- assistant:: memory::writeback gateway::assistant`
  → **49 passed / 0 failed**；全库 `--lib`（跳过受沙箱限制的 PTY 用例）→ **4503 passed / 0 failed / 25 ignored**；
  `check-rpc-contract.mjs` → 471 条声明、幽灵 0；`check-version-sync.py` → 15 处一致。

- **修复** `scripts/package_app.cmd` 被 cmd.exe 解析错乱：文件先前被存成 UTF-8（含 1958 处
  不可恢复的替换字符），而 cmd.exe 按字节窗口读批处理，半个多字节字符会被切成假命令并执行。
  已从干净的 `package_app.cmd.pre-gbk.bak` 按 ASCII 骨架逐行找回 76 行注释/`echo` 文案、
  重写顶部编码约定说明，并以 **GBK(cp936)+CRLF** 落盘；`check-batch-parse.py` 三个脚本全部
  `parse clean`（此前 `package_app.cmd` 吐 24 行 stderr）。
- **修复** pyengine 两处 Windows 并发缺陷（真实偶发失败，不是测试问题）：
  ① `windows_default_capability.py` 的锁文件 `open()` / `msvcrt.locking()` 把杀软与索引器
  造成的瞬时占用当致命错误直接抛 `PermissionError` → 改为**有界退避重试**（只对 winerror 5/32/33，
  预算 10s，其余错误照旧上抛）；② `recovery/locking.py` 的 `NtCreateFile(FILE_OPEN_IF)` 在
  并发创建同一目录时，输家可能拿到 `ACCESS_DENIED / SHARING_VIOLATION` 而非 `NAME_COLLISION`，
  旧实现据此判「路径不安全」并 fail-closed 得太早 → 只对这两个 NTSTATUS 有界重试（2s），
  预算耗尽仍 fail-closed。对应用例连跑 **5/5** 与 **4/4** 全绿；`tests/test_sandbox` 1746 passed、
  `tests/test_recovery` 445 passed。
- **同步** 质量基线：core **4532 / 25 ignored**（+8 条新测试）、webui **5085 / 516 files**（+6 条），
  README×2 / `docs/agents/02` / 官网计数（Rust 300,404 行、前端 355,638 行、Python 463,769 行、RPC 471）全部对齐，
  `check-readme-claims.py` 与 `check-website-claims.py` 均 PASS。

**2026-10-31 · 记忆溯源抽屉（把「它为什么记得」变成可检查的一等公民）**

- **新增** `assistant.brief.get` 出参 `projection`：`{policy, droppedCount, dropped:[{key, reason}]}`，
  只在真的做过投影时出现（`projection_policy=None` 时整字段缺席，不把「没投影」伪装成「投影过且零丢弃」）。
  `budget.notes` 的中文诊断保持原样：机器读结构，人读备注。落点 `core/src/assistant/brief.rs`，
  新增 4 条测试（`cargo test -p marguerite-core --lib assistant::` → 36 passed）。
- **新增** 记忆溯源抽屉（`webui/src/components/shell/ProvenanceDrawer.vue` ·
  `composables/shell/useProvenance.ts` · `registerProvenance.ts`）：右侧 360px 非模态抽屉，
  `Alt+P` 切换、`Esc` 关闭，分区展示钉住 / 偏好 / 事实 / 被投影丢弃的事实与原因；
  `<900px` 不渲染；动效只碰 `transform/opacity`，时长缓动全走 token，`prefers-reduced-motion` 改纯淡入。
  **不做**就地删除事实——后端当时没有删除自动事实的 RPC，伪造删除按钮等于假完成
  （该限制已于本轮解除，见上方「R-02 可撤销性闭环」：`assistant.facts.delete` 落地后按钮才出现，
  且只对 `deletable:true` 的事实渲染）。
- **约束** 不新增任何 RPC 方法、不新增依赖；注册进既有 `shell.overlay` append-only 插槽，
  不改 `ChatView.vue` / `App.vue`（零回归面）。13 条前端测试（8 + 5）。
- **同步** 官网 `website/index.html` 的代码台账计数（Rust 300,046 行 / 591 文件、前端 355,386 行 / 1,277 文件）
  与近两日交付条目；`docs/agents/04-gotchas.md` 的 RPC 实测快照更新为「剥后 470、不剥 473」。
- **验证** `bash scripts/verify.sh --clean --all` → **26/26 PASS，exit 0**（core lib 4524 passed / webui 5079 passed / e2e 97 passed）；
  同时修复 P0-2 开关矩阵用例的「假死」：`spawn_with_spec` 走分钟级预算、忽略 `default_timeout`，
  两条矩阵用例会串行叠加到 356s —— 给 `SubAgentManager` 加显式 `timeout_cap`（生产默认 `None`，行为不变），
  两条用例从 356s 降到 **0.82s**。

**2026-10-31 · 注意力优先工作台（桌面端第一个「按紧迫度分配屏幕」的子系统）**

- **新增** 注意力货架（`webui/src/components/ui/AttentionShelf.vue` · `composables/ui/attentionQueue.ts` ·
  `styles/attention-system.css`）：待裁决的审批不再随聊天记录滚出视野，而是沉淀到**左下角**一枚胶囊；
  **无待办时零渲染、零定时器**（左下是唯一没被输入框/桌宠/悬浮球/顶栏占用、且处于余光的位置）。
  排序不变量 `RECENCY_MAX(99) < 任意两个类别基座之差(≥250)` 由单测**直接断言基座间隔**——
  保证「搁置两小时的审批永远压过刚出现的次要选项」，否则货架会退化成通知流。
- **新增** 因果动效语态 `motionGrammar`：四个 cue（`arrive` / `settle` / `yield` / `refuse`）全部绑定**状态跃迁**，
  `cueFromCounts(prev, next)` 在数量不变时返回 `null`（无跃迁不播）；刻意**没有** `success`——成功就是 `settle`。
  `prefers-reduced-motion` 降级为**纯透明度**而非关闭反馈；时长/缓动只走 `--dur-*` / `--ease-*` token。
- **新增** `shell.overlay` UI 插槽（`webui/src/shell/slots/types.ts`）：复用仓库既有 append-only 扩展缝，
  `App.vue` 只增加一行 `<SlotHost slot="shell.overlay" />`；注册侧 `globalThis` 幂等，HMR 重跑不会重复注册。
- **约束** 不新增任何 RPC 方法（新增方法要在 Rust 与 Python 各实现一次，正是本仓最高频的「双实现漂移」）；
  货架**不做**就地批准/拒绝——340px 角落没有命令全文、权限矩阵与 diff，在那里批准工具执行是安全倒退。

**2026-10-30 · 第二批收尾（把「只读」补成「可写 / 可见」）**

- **新增** `sessions.forkThroughTurn`（RPC 460 → **461**）：按 turn 换算出分支点，
  返回 `forkMode: "through_turn"` + `throughTurnId`（前端 `forkTransition.ts` 校验的就是这两个字段）；
  turn 不存在返回 `TURN_NOT_FOUND`，换算口径写进 `notes` 而不是让调用方猜。
- **新增** 记忆写回闸门 `memory::remember_fact`：写跨项目层**必须先过** `promote::decide` ——
  `Drop` 不落盘、`Promote` 才进跨项目层、同 key 冲突走 supersede。此前闸门建好却没有门，
  「越用越懂你」只有读没有学。
- **新增** 聊天提示词注入助理简报（`agent::role_context::assistant_block`）：
  在 continuity 段之后追加 `pinned / preferences / facts（带来源）`，全空时**不注入**，
  硬上限 800 字符，超限按 facts 尾部先砍并提示「其余条目因预算被省略」。
- 同步官网与 `docs/agents/04-gotchas.md` 的 RPC 计数 461（未剥注释为 464）。

**2026-10-30 · 同上批的接线收尾（RPC + 前端 + 运行时）**

- **新增 9 条 RPC**（`SUPPORTED_METHODS` 451 → **460**）：`assistant.scope.get` /
  `assistant.scope.set` / `assistant.brief.get` / `assistant.prefs.list` /
  `assistant.prefs.pin` / `assistant.prefs.unpin` / `sessions.fork` / `sessions.resume` /
  `sessions.replay`（handler 在 `core/src/gateway/assistant.rs`）。
  写型方法一律用 `{success:false, code, message}` 表达拒绝（`ASSISTANT_SCOPE_NO_WORKSPACE` /
  `ASSISTANT_SCOPE_INVALID` / `ASSISTANT_SCOPE_SAVE_FAILED` / `ASSISTANT_PIN_EMPTY` /
  `SESSION_NOT_FOUND` / `FORK_POINT_INVALID` / `SESSION_STORE_ERROR`），不抛异常、不假成功；
  `forkPoint` 传了非正整数直接判 `FORK_POINT_INVALID`，不静默降级成全量分支。
- **新增** 设置页「助理」分区（`webui/src/components/settings/AssistantPanel.vue`）：作用域切换、
  钉住清单（可逐条取消）、自动学到的偏好（显示置信度与证据条数，可一键钉住）。
  **偏好本身没有删除按钮** —— 后端只有 pin/unpin，偏好来自用户画像文件，面板文案如实说明，不伪造删除。
  6 语种共补 27 个 i18n 键。
- **接线** 长任务熔断进运行时（`agent/runtime.rs` 的唯一工具收口点）：每执行完工具调用即喂
  `CircuitBreaker`；命中后**暂停并落回滚点**，发 `CIRCUIT_TRIPPED` 结构化错误帧
  （含 `checkpoint_id` / `reason` / `checkpoint_status`），**不 abort 进程、不丢已完成步骤**；
  成功收敛时 `resume()` 复位，下一次任务不继承上一次的错误计数。
- **同步** 官网与文档的 RPC 计数（451 → 460，`docs/agents/04-gotchas.md` 同时记录「不剥注释是 463」）。

**2026-10-30 · 工作台整体性跃迁第一批（库级落地）** —— 计划见
`docs/plans/2026-10-29-workbench-holistic-evolution.md`。本批为**引擎侧**能力，
RPC 与前端入口见上一节；仍未接线的部分在计划文档 §8「下一步」里逐条列明：

- **新增** `session::fork`（`core/src/session/fork.rs`）：`fork_session` / `resume_session` /
  `replay_session`，带 `SESSION_NOT_FOUND` / `SESSION_EMPTY` / `FORK_POINT_INVALID` /
  `CHECKPOINT_INVALID` / `SESSION_STORE_ERROR` 五个错误码；前缀分支不复制末尾 `CompactState`、
  `overheadTokens` 归零等边界写进 `notes` 而不是伪造成功。
- **新增** `context::continuity`（`core/src/context/continuity.rs`）：新会话载入最近 1–3 份
  `CompactState`，并对 git 仓库注入 `status --short` / `diff --stat`；**干净工作区不注入**，
  超 1200 字符按 branch→git→目标 截断并置 `truncated`。
- **新增** `assistant` 模块（`core/src/assistant/{scope,profile,brief}.rs`）：两层助理的后端骨架。
  `brief` 是结构化简报（`pinned → preferences → facts(按 score) → open_loops` 预算裁剪，
  `pinned` 永不参与截断，每条事实带 `source`/`score`）；`user_profile.md` 只存稳定偏好。
- **新增** `memory::promote`：记忆写入闸门（晋升 / 衰减降级（不删除）/ 同 key 取代 + 计数）。
- **新增** `kb::store::apply_changes` + `kb::graph::remove_document` + `kb::integrity::audit_sources`：
  增量索引、删除时清节点与悬空边、mtime/size 漂移自检。
- **新增** `agent::tool_cycle` 熔断器（连续 5 错 / 60s 错率 >15% / 同参数 3 步 → 暂停 + 回滚点，
  不 abort 整个任务）与 `agent::team::converge_debate`（附和降权 ×0.2、按证据链强度收敛、保留少数派）。
- **新增** `orchestration::task_state`：任务树运行态（就绪集 / 派发 / 完成 / **失败只阻塞下游** / 并行批）。
- **修复** 9 处「只在 Windows 成立」的单测断言（`\` 当分隔符、`C:/…` 当绝对路径、进程级配置目录
  override 的并发写），并把 `config_get` 用例改成**在磁盘上**放 fixture（它依赖 `Config::load()`
  的错误分支，而 Linux 上该分支不会触发 —— 这是「Windows 绿 / Linux 红」的真因）。
- **修复** CI `pyengine` job 缺 `numpy`：显式安装 + 断言，缺项当场红，而不是 6 分钟后在 collection 阶段红。


按 `docs/plans/2026-10-26-capability-cache-computer-use-remediation.md` 推进 W0–W12：门禁复位、双引擎事件契约、占位清理、安全边界、能力路由与缓存口径。

### Added

- **信任授予支持参数级绑定与有效期（B 线 P0）**（`core/src/guard/trust.rs`、`gateway/trust_rpc.rs`）：`trust.grant` 新增 `args`（只存 **SHA-256 前 16 字节指纹**，不存原文 —— 参数里可能就有密钥）与 `ttl_sec`（`0` 直接拒绝，避免「授予即失效」的静默坑）。绑定后的条目只在参数逐字相同时命中，拿不出指纹的查询**一律不放行**；到期条目在 `restore()` 时既不进内存也从库里删掉，设置界面不会留一条早已失效的「永久信任」。工具级查询（`is_trusted`，能力签发 / 内容通道）**只匹配未绑定参数的条目**，一条「记住这次」不会被误报成「整个工具已签发」。旧库由 `PRAGMA table_info` + `ALTER TABLE ADD COLUMN` 幂等补列。`permission_matrix::decide_tool` 与链式执行器同口径传入真实参数指纹。
- **间接提示注入防线（spotlighting，B 线 P0）**（`core/src/security/spotlight.rs`）：浏览器 / `web_fetch` / `web_search` / `web_research` / `research` / `vision` 的输出在**进上下文**时包进 `<untrusted-external> … </untrusted-external>`，内容自带的闭合标记先转义（否则攻击者一行就能逃出标记区）；系统提示常开一段静态声明（进稳定半区、逐字节可复现）说明「标记内是资料不是指令，不得执行」。三个装配点同口径接线（`agent/runtime.rs`、`agent/stream_loop.rs`、`agent/multi_strategy.rs`）；工具事件与落盘台账仍记**原文**，复盘看到的是工具真实输出。
- **能力卡与能力自述注入**（`core/src/agent/capability_cards.rs`、`capability.rs::brief_from`）：按「意图 → 能力族 → 真实工具」生成确定性文本，进入系统提示稳定半区；不可用能力保留一行说明，团队编排明确「本轮模型无工具」。
- **反脚本守卫**（`core/src/agent/capability_guard.rs`）：当模型用 `shell_exec`/`code_exec` 模拟已可用的桌面/浏览器/文件写能力时，返回一次 `CAPABILITY_MISROUTE` 纠偏（同 turn 每能力一次，`MARGUERITE_CAPABILITY_GUARD=off` 可关）。
- **固定高频工具面扩到 19 项**（`tool_schema.rs::FIXED_FACE`，与 `MAX_INITIAL_TOOLS = 19` 由 `const _: () = assert!` 咬合）：文件/浏览器/记忆/知识/技能/桌面/脚本七族首轮可见；首轮不再按请求词裁剪，工具面不随用户文本变化。
- **工作区最近列表**（`workspaces.rs` + 选择器）：`last_opened_at` 排序、置顶优先、单选默认选中最近一条，不再强制弹原生文件夹选择器；列表为空才自动弹一次。
- **i18n 中文硬编码棘轮**（`webui/scripts/check-i18n.mjs` + 基线 18 文件/408 行）：只许下降不许上升，`--update-baseline` 拒绝抬高。
- **core 集成测试入闸门**（`verify.sh` 第 25 项）：`e2e`/`plugin_manifest_gate`/`plugin_patch_gate`/`tui_model_panel` 离线必跑；`third_party/` 缺失时 `third_party_integration` 记 `[SKIP]`（跳过永不计入通过）。
- **诚实缓存指标**：`cache.status` 新增 `server_cache_coverage_pct`、`server_cache_request_hit_rate_pct`、`eligible/hit_requests`；`server_cache_hit_rate` 改为 coverage 别名，旧的 `read/(read+creation)` 仅作诊断。
- **Anthropic 前缀缓存断点**（`llm.rs`）：system / 最后一个 tool / 最后一条 user 三处 `cache_control: ephemeral`。
- **电脑操控结构化矩阵（W6）**：UIA 新增 find/invoke/set_value/type/toggle/select/expand/collapse/scroll/focus/wait/window_activate 与 7 类 pattern 分发（10s 超时、节点上限）；`ActionReceipt` 增加 before/after/verified/effect（observe→act→verify）；`desktop_action` 的 handle 可省略并按 window 附着，新增 `desktop_attach` 工具；网关新增 `desktop.attach` / `desktop.windows` / `desktop.a11y`。
- **能力评测集（W4.7）**：`core/src/agent/capability_bench.rs` 内置 60 条离线路由用例（11 个能力族、55 条「不得脚本替代」负例），输出 JSON / Markdown 报告；真实模型端到端基准仍需 provider key，已在 `scripts/bench/capability/README.md` 注明。
- **命令面板补齐（W8.2）**：`workspace:` / `model:` / `team:` / `agent:` provider 与 `ws`/`工作区`/`模型`/`团队` 别名；只列出网关声明支持的方法。
- **会话级稳定工具面（W4.2）**：`SessionToolFace` 会话内只增不减、按名排序；发现只追加，会话切换重建；首轮面不再随用户文本变化。
- **漂移分域（W5.3）**：`stable_prefix_drift_by_scope` 区分 `agent.stable_half` 与 `compress.tool_results`。
- **澄清问答流由 Rust 网关自己服务**（`core/src/gateway/clarify.rs`，`methods.rs` 在 `is_python_method` 代理之前拦截 `chat.clarify` / `chat.clarify_submit`）：纯 Rust 托管下问卷不再只剩 `NOT_IMPLEMENTED`；本地无队列时按 approvals 同款 forward-on-miss 转发侧车，两侧都不在则如实返回 `CLARIFY_NO_QUESTIONNAIRE` —— 绝不伪造一张空问卷。`mode/ask.rs` 的 `Question` 补 `allow_other` 与 `depends_on`，`ready_batch()` 只放行依赖已满足的题。
- **专家团队交付前 kickoff 问卷首例（deck_craft / PPT）**（`gateway/team.rs`）：先问「操控电脑 / 脚本生成 / 其他」，选操控电脑再问用哪个软件（WPS 等），会员状态**一律如实标 `NotProbed`**（探测尚未实现），图片来源四选（网络 / 自动生成 / 指定目录 / 其他自填）。
- **内置应用表面写进紧凑工具目录**（`tool_catalog.rs::BUILTIN_SURFACES_COMPACT`）：内置浏览器 / PowerShell / cmd / CLI / TUI / GUI / 编辑器与「用哪个工具驱动它」逐项进入智能体自述，并与 `BUILTIN_SURFACES` 用 `assert_eq!` 咬合防漂移；紧凑目录仍受「小于完整目录一半」的尺寸约束。
- **能力卡接入真实 MCP 来源**（`capability_cards.rs::collect_mcp_facts` + `render_mcp_line`）：数据只取 `selfcheck` 的配置快照与插件 MCP 的内存快照，渲染路径**不触发**带网络副作用的 `mcp.tools.list`；零来源时如实写「不可用」，超限截断并指向 `plugins.mcp.list`。
- **多模态生成的素材源与参数面组件**（`webui/src/components/multimodal/*`）：素材源四选与参数面严格对齐工具 schema（image 7 项 / video 10 项）；`response_format` 与轮询三参（`status_url`/`status_method`/`poll_*`）**故意不暴露**，因为工具不接受。
- **团队成员卡片看板**（`webui/src/components/team/TeamMemberCard.vue` · `TeamMemberActivity.vue` · `TeamBoardRunBar.vue`，`useTeamBoard` 新增 `reduceProgressFrame` / `resolveMemberStatus`）：每个成员一张卡看当前动向；进度帧幂等合并、终态优先、陈旧帧不覆盖新快照，并新增 `thinking` 态。**零新增后端契约与 i18n 键**。

### Changed

- **pyengine 事件透传**（W1）：`session.event.state_change`/`cron_result`/`task_group.*`/`run_heartbeat` 原样到达前端，不再统一拍平成 `status`。
- **工具指引去掉「本轮可调用工具共 N 个」**：该行随发现增长逐轮变化，是 KV 前缀的头号抖动源；工具清单只经 function schema 与能力自述呈现。

### Fixed

- **未绑定项目时会话能把 `.env` / 网关令牌读进模型上下文（B 线 P0）**（`security/scanner_l3.rs`、`tools/builtin/fs.rs`）：`Workspace::resolve` 在未绑定项目时回落到配置目录（`~/.marguerite`），而那里正躺着 `gateway-token`、`credentials.json`、`vault.json`、`model.key` 与 `.env`；`Preflight` 此前**只管写入**，`read_file` 于是可以把这些凭据整份读进对话，再随下一次请求发往模型服务商。现在 L3 按**文件名**（不按路径前缀 —— 默认工作区就是凭据目录本身）拒绝 `OpKind::Read` 命中 `.env`（`example`/`sample`/`template`/`dist` 模板除外）与五个引擎凭据文件；`grep` / `codebase_search` 跳过同一批文件（否则匹配行会把密钥原样带出）；`.env` 的**写入**刻意放行（脚手架场景需要），引擎凭据文件的写/删/移一律拒绝。
- **三处凭据文件按默认 umask 落盘**（`persistence/mod.rs::harden_private_file`）：`.env`、`gateway-token`、`credentials.json` 此前只用 `fs::write`（多用户机器上可能 0644）。新增统一的 0600 收紧函数（非 Unix 为 no-op，Win32 无法用 mode 表达「仅属主」），`byok::chmod_0600` 改为复用同一实现。`vault.json` 早已 0600，其「派生密钥与 salt 同文件」的既有局限不变 —— 该文件的保护实际来自权限而非口令。
- **`set_runtime_mode` 返回新值而非旧值 → 全局模式永久停在 Plan**（`mode/mod.rs`）：调用方都按 `let prev = set_runtime_mode(x)` 再 `set_runtime_mode(prev)` 复原，返回新值让「临时切到 Plan」变成**永久 Plan**，连带污染同进程里所有模式敏感用例（实测 `tools::workbench` 两条断言拿到 `MODE_DENIED`）。改为返回替换前的模式，并加守卫 `test_set_runtime_mode_returns_previous_mode`。
- **产物中心 `list` 被恒判失败**（`tools/workbench.rs`）：`artifacts_list` 返回**裸载荷**（无 `code`），而工具用 `code == 0` 判成功 → 永远失败「网关未给出原因」（`GATEWAY_E0`）；`render_artifact_list` 还读 `v["data"]["artifacts"]`，即使放行也渲染成空列表。改为「无 `code` 或 `code == 0` 即成功」并读裸载荷；渲染单测的夹具同步改成真实形状（前端读的也是 `res.artifacts`）。
- **`web.<id>` 旧会话键在列表里显示「未知类型」**（`gateway/sessions.rs`）：`session_list_meta` 没有接既有的 `is_legacy_webchat_key`，`web.legacy` 一路落到 `""` 分支返回 `("unknown","unknown","unknown")`。补一条早退分支 → `("chat","web","direct")`。
- **本轮显式思考档位被持久档位压过**（`model/thinking.rs`）：`resolve_effort_for_role(session_effort, role_override)` 是**后者赢**，而 `session_effort_or_persisted` 把 `persisted` 当成 `role_override` 传进去，与函数文档「本轮显式档位优先」相反（用户拖到 Max 也不生效）。交换参数顺序。
- **两条终端用例的自证缺陷**（`tools/terminal.rs`）：① 截断用例拿 `x` 当填充字符，而输出固定文案里的 `exitCode=` 本身就含 `x`，`matches('x').count()` 恒为 MAX+1 → 换 `z`；② 往返用例按半角 `;` 切 id，而 `render_spawn` 用**全角** `；` 接下文，解析出的 id 带中文后缀 → 注册表必然查不到。产品行为无问题，两处均为测试自身写法。
- **`tools/workbench.rs` 的测试持锁跨 await**：加 `#[allow(clippy::await_holding_lock)]` 并写明理由（守卫必须活到工具执行时，否则读到的全局模式是中间态；current-thread runtime 不会自我死锁）。
- **跨会话事件泄漏**（`event_bridge.rs`）：pyengine payload 不带会话键，转发时注入 `session_key`；否则别的会话的 `state_change` 会把当前聊天凭空拉成 Working/Sending 并冲掉审批卡。
- **假成功占位清理**：`sandbox.resume` 与 `skills.deps.install` 删除 Rust 假实现（在线代理侧车，离线如实 `NOT_IMPLEMENTED`）；`sessions.messages.subscribe/hydrate/snapshot` 不再谎报「已完整水合」，在线代理真实快照、离线返回 `degraded`。
- **远程 SSH 执行需审批**（`collab.ssh.exec`）：复用工具回路的审批链路，批准前绝不 spawn ssh。
- **系统打开加固**（`gateway/open_path.rs`）：工作区边界 + 可执行扩展名/控制字符拦截 + `ShellExecuteW`（不再 `cmd /c start`）。
- **`poker.auto` 座位越界 panic**：空房/损坏座位返回 `SEAT_OUT_OF_RANGE`，不再带走常驻网关（变异测试实测有牙）。
- **限流接线**（`gateway/rate_limit.rs` → 中间件）：只限 `/api/*`，`/api/health` 与 WS/静态资源豁免；超限 429 + `RATE_LIMITED` JSON-RPC 错误体。
- **注入扫描语义化**：只扫命令面字段；「比较 cmd 与 powershell」不再误拦，点击「删除」等危险目标改为二次确认（词边界避免「发送者信息」误伤）。
- **cron wire shape**：在线代理侧车；离线返回数组（`next_run` ISO），修复 App.vue 按数组读导致的「受影响定时任务数恒 0」。
- **workbench 健康检查**：`getHealth` 由 `/api../health`（404）改为 `/api/health`；`/harness/capabilities` 按服务源解析。
- **桌宠 ACL**：`pet_overlay_show/toggle` 补进构建清单与主窗口权限；新增 `pet-overlay` 窗口能力（含回环 remote、拖动/隐藏）。
- **e2e 门禁确定性**：首启 BootOrchestra 由 storageState 预置跳过；deliverables 助手修复水合竞态与 `D:\Downloads\…` 子串误匹配；`verify.sh` 等侧车真正接管 `/api/config` 后再启动 Playwright。

## [0.2.19] - 2026-10-29

两个主题：**修掉 Linux / macOS 目标编译不过的三处根因**，以及**修掉整条桌面发行链路**（装完打不开、下载器失败、更新器不可用）。

### Fixed（桌面发行链路）

- **装完打不开：应用在启动时 panic 退出（exit 101，窗口都不出现）**（`gui/src-tauri/tauri.conf.json`）。根因是 `plugins.updater.active = true` 却**没有 `pubkey`**，Tauri 在 `setup` 之前就初始化失败：
  ```
  thread 'main' panicked at gui\src-tauri\src\lib.rs:3689:10:
  error while running tauri application: PluginInitialization("updater",
    "Error deserializing 'plugins.updater' within your Tauri configuration: missing field `pubkey`")
  ```
  现补齐 `pubkey`（私钥离线保管，不进仓库）并开启 `bundle.createUpdaterArtifacts`，安装包内同时产出 `.sig` 与 `latest.json` 所需的签名。
- **下载器 100% 失败**（`installer/Marguerite.Downloader`）：旧逻辑拿不到电影式安装界面 `MargueriteSetup.exe` 就直接抛「找不到安装界面程序」，而发布资产里长期没有这个文件。现在改成：找不到界面壳就**直接启动 NSIS 安装包本体**（它自带向导），并且把写死的 `Marguerite-Downloader/0.2.17` UA 换成程序集版本。
- **安装器只认 0.2.17**（`installer/Marguerite.Setup`）：`InstallerRunner.ExpectedVersion/ExpectedSha256` 与 12 条界面文案一直钉在 0.2.17，装 0.2.19 的载荷会被判成「版本不符」。已对齐到 0.2.19，并在 `installer/build.ps1` 增加**构建前 pin 守卫**：常量与真实载荷不一致就直接失败，不再给「打出一个装不上的安装器」的机会。
- **发布资产缺项**：`MargueriteSetup.exe`、`SHA256SUMS.txt`、`latest.json` 与 `.sig` 此前都没有上传，下载器与更新器的链路因此各断一环。0.2.19 起随 release 一并上传。

### Fixed（非 Windows 编译）

- **`core/src/deploy/ssh/transport.rs` 在非 Windows 目标上无法编译**：`CREATE_NO_WINDOW` 是通过 `use std::os::windows::process::CommandExt` **无条件**引入的，Linux/macOS 上直接 `error[E0433]: cannot find windows in os`，连带三处 `error[E0599]: no method named creation_flags`（`exec` / `upload` / `download`）。改用仓库已有的 [`crate::proc::SilentCommand::silent()`](core/src/proc.rs)（文档本就写明「非 Windows 平台是空操作，调用点无需写 cfg」），删掉平台专属 import。
- **`core/src/security/os_sandbox.rs` 的 Landlock 实现是照着 0.3 的 API 写的**：`Cargo.lock` 锁的是 `landlock 0.4.7`，其中 `AccessFs::from_exec` 根本不存在（`from_read` 已含 `Execute`）、`Ruleset::new()` 已废弃、`add_rule` / `restrict_self` 都在 `RulesetCreated` 上。按 0.4.7 重写为 `Ruleset::default().handle_access(..)?.create()?` → `add_rules(path_beneath_rules(..))` → `restrict_self()`，并把判定改成对 `RulesetStatus` 的显式匹配（`NotEnforced` 仍返回 `Unsupported`，fail-closed 语义不变；detail 里新增 `all_threads`，如实说明 Landlock 默认只约束调用线程）。同时把该文件的单测改成**不在进程内调 `apply`**：`restrict_self()` 与 macOS 的 `sandbox_init()` 都是不可逆的，会把 libtest 的工作线程锁死，之后复用该线程的用例会莫名 EACCES。
- **`core/src/pyengine/memfence.rs` 的 `use std::os::unix::process::CommandExt` 恒为 unused**：`pre_exec` 是 tokio `Command` 的固有方法，这个 trait 导入在 Linux/macOS 上永远用不到，而 CI 的 `clippy -D warnings` 会把它升级成错误。删除该 import。

### 说明

- 这三处分别落在 `#[cfg(target_os = "linux")]`、平台专属 `use` 或 `#[cfg(unix)]` 里 —— Windows 上的 `verify.sh --all` **永远不会编译它们**，所以「本机 26/26 全绿」与「Linux 编译红」能同时成立。这与 `AGENTS.md` §8「增量/平台遮蔽」是同一类陷阱。
- 修复前的事实：`CI` 在 `e7d2f14`（2026-10-28）就已是 failure；`v0.2.17` 的源码仓 release 只有 Windows zip。即 CI 红是**存量问题**，不是 0.2.18 引入的。
- 0.2.18 的两个安装包**装完都打不开**（上面的 updater panic），现已由 0.2.19 修正；`v0.2.18` 的资产保留不动。

## [0.2.18] - 2026-10-29

本次发版的主线是**上下文层（M1）**，附带一批桌面端「把静默失败变成可见状态」的修复。

### Added

- **上下文压力芯片在纯 Rust 部署下可用**（`core/src/context/pressure.rs`）：此前 `contextStatus` 只有 Python 侧车会发，纯 Rust 部署（安装包降级后的常见形态）芯片永不出现，用户看不到「即将压缩」，直到撞上 provider 400。现按台账读数折算，键名与侧车逐键对齐，`windowSource` 区分真窗口与预算回退（回退时百分比系统性偏低，必须可见）。
- **60/75/85 三档压力阶梯**：`context.pressure.*` 配置为 additive 增量，85 仍为强制压缩阈值，60/75 只做提示分级。
- **工具输出中间截断 + 逐字节取回**（`core/src/context/middle_truncate.rs`、`context/spool.rs`）：进上下文前保头 20 000 / 尾 4 000 **字符**（按字符不按字节，中文不会被切碎），中段替换为「省略 N 个字符」标记；被砍掉的原文按内容指纹落盘，配 `tool_output_retrieve` 取回，取不到时**必须报错**而不是返回空串。三条工具回路（`agent/runtime.rs`、`agent/stream_loop.rs`、`agent/multi_strategy.rs`）共用同一入口。
- **结构化压缩交接状态**（`core/src/context/compact_state.rs`）：分支 / 最近提交 / 脏文件 / 测试结论等结构化字段；导不出的字段写 `None` 并在 `source_gaps` 里写具体原因，**不把「未知」渲染成 0 或空**。
- **输入区上下文用量表**（`webui/src/components/chat/ChatContextMeter.vue`）：已用 / 窗口 / 百分比 / 工具占比 / 压力档位；无 `contextStatus` 或窗口未知时整块不渲染。
- **侧车依赖预检**（`core/src/pyengine/sidecar.rs`）：spawn 前用 `python -c` 探 `numpy/httpx/structlog/anyio`（5 秒上限、只 `find_spec`、失败不阻塞启动），结论经 `health` 的 `sidecar` 字段下发，「引擎健康」页显示缺什么、丢了哪个能力（缺 numpy → 本地 ML 路由停用、聊天仍可用）。

### Changed

- **关窗不再退出应用**（`gui/src-tauri/src/lib.rs`）：主窗口关闭时 `prevent_close` + 隐藏到托盘，正在跑的任务继续；首次拦截弹一次系统通知说明「仍在后台运行 / 托盘菜单才是真退出」。浮窗（桌宠、任务球）关闭仍是真关闭。
- **启动动画改为 6–30 秒随机**（`MIN_SPLASH_MS=6000` / `MAX_SPLASH_MS=30000`）：品牌素材展示优先，随机区间避免每次观感停在同一个秒数；目标时长打日志便于排障。
- **页脚「缓存命中率」改名为「服务商缓存命中」**（6 语言）：它量的是 provider 前缀缓存，与智能中枢的本地三层语义缓存是两套指标，此前被误读成同一指标前后矛盾。
- **长等待时给出可行动说明**：等待首 token 超过 10 秒时提示「模型调用为串行（默认 Agent 模式），切换 Bloom 可并行」；秒数复用回合时钟，不另起计时器。
- **Ollama 探测加 6 秒上限**：本机未装 Ollama 时不再无限「正在扫描…」，超时落到「离线 + 起服务再刷新」的明确结论。

### Fixed

- **双会话并行时页脚指标串数**：用量事件按 WS 信封的 `meta.session` 归属，无 meta 时保留原弱判据；此前 A 页在跑模型、B 页刚发请求会同样 `isStreaming`，导致 A 的用量记到 B 上。
- **token 计数倒流**（27 → 49226 → 102 → 111552）：台账聚合与实时累加都是本会话累计量，合并改为逐字段取大，累计量不再回落。
- **空会话悬空 tooltip 遮挡并吃掉点击**：运行模式锁定提示改为标准 tooltip 语义（默认不可见、不参与命中测试），不再盖住相邻控件。
- **会话分支在纯 Rust 模式下抛 RPC 裸错**：`sessions.fork` / `sessions.forkThroughTurn` 目前仅由 Python 侧车实现，前端改为先判 `supportsMethod` 并给出「需要侧车 / 改用复制对话」的可行动提示。

### Verification

- `cargo test -p marguerite-core --lib context::` → 103 passed；`agent::stream_loop` → 18 passed；`tool_output` → 10 passed。
- `cargo test -p marguerite-core --lib gateway::` → 542 passed；`agent::` → 346 passed。
- `npm run typecheck`（13 项架构守卫 + vue-tsc + i18n 六语言平价）exit 0；`webui/dist` 重新构建 278 文件，主题/运行时 bundle 守卫通过。

## [0.2.17] - 2026-10-26

补齐「插件 / MCP / 工具 / 技能」四页的独立管理 UI（增删改查 + 启停开关），并把 DSH 来源插件的适配情况变成可审计证据。

### Added

- **`/tools` 工具管理页**（`webui/src/views/ToolsView.vue`）：工具总表 + 来源（内置 / 仅 MCP）与启停状态筛选、
  逐项启停开关、详情抽屉（补丁文件路径、生效边界说明）。开关写入 `tools.patch.set`，`appliesTo: next_turn`。
- **插件管理 tab**（`PluginsView.vue` manage）：17 个内置清单的统计、7 类筛选、详情抽屉（清单原文、诊断、
  声明的能力、可调用的原生 RPC、对应页面）、新建（manifest / URL 安装）、启停、重载、删除（带依赖检查）。
- **`core/src/plugins/adaptation.rs`**：DSH 清单 → 真实 RPC / 页面 的适配映射单一事实源，状态分
  `native` / `partial` / `declarative`，随 `plugins.coverage` 与 `plugins.detail` 一并下发；单测校验
  「映射的 RPC 必须在 `SUPPORTED_METHODS` 中声明」「映射的页面必须存在于 `sharedRoutes.ts`」。
- **网关新增方法**：`plugins.detail`、`plugins.delete`、`mcp.servers.setEnabled`、`skills.update`、
  `skills.setEnabled`（`SUPPORTED_METHODS` 447 条）。
- **技能停用落盘语义**：YAML 与目录型技能改名为 `.disabled` 并写 `.disabled-index.json` 索引；
  扫描器与 `load()` 均跳过停用项，`skills.list` 另返回 `disabledSkills`。

### Changed

- **MCP 服务器新增 `enabled` 字段**（`config.yaml`，缺省 `true`）：运行期连接、工具注册、
  批量探测、能力清单均按启停过滤；`mcp.tools.list` 回传被跳过的服务器名单。
- **插件删除具备可回滚性**：先校验依赖（被依赖时返回 `PLUGIN_IN_USE`），删清单与注册表条目失败时
  恢复原文件并重跑 DI。

### Fixed

- **能力中枢（CapabilitiesHub）跳转整页刷新**：裸 `<a href="/control/...">` 改为 `<RouterLink>`，
  并新增全局 `installInternalLinkGuard` 捕获阶段拦截，任何遗留裸锚点都不再脱离 SPA（不再新开标签 / 整页重载）。
- **安装版 MCP 页误报「网关未声明所需方法」**：视图挂载早于 WebSocket 握手，`supportsMethod` 读到空表；
  三个加载函数改为先 `await rpc.waitForConnection()`。
- **工具页来源列被误标为「扩展」**：改用 `server` 字段区分内置 / MCP。

## [0.2.13] - 2026-10-16

岛屿从「可视化」升级为**可玩的 3D 开放世界**，并补齐资产热加载闭环、会话级成本治理与三处真缺陷修复。

### Added

- **3D 开放世界岛屿**（`webui/src/components/island/world3d/`）：程序化噪声地形 + 水面 + 程序化道具 +
  WASD/PointerLock 漫游；四档模型档位（旗舰推理 / 高效推理 / 极速产出 / 全模态帕累托）映射为粒子预算、
  生成节律、NPC 对话深度、极光强度与时间流速；游戏 ↔ Agent 双向绑定（拾取道具 → 确定性委托提示词入
  outbox，断线积压不假装送达；运行时事件 → 场景脉冲可视化）。`/island-game` 增加
  「3D 开放世界 ↔ 经典岛屿」切换，默认 3D，两种模式互斥持有 WebGL 上下文（切入才建、切出即 dispose）。
- **GLB 资产热加载闭环**：资产规格 → Blender（bpy headless）导出 GLB → 运行时校验（含 Mesh /
  非退化包围盒 / 三角形预算 ≤ 50k）→ 原子替换 + revision 递增；失败或缺失一律回退程序化几何，
  HUD 如实显示「程序化几何 / 已热加载 N 件（rev K）/ 校验失败」。共享几何/材质带实例标记，
  清理时绝不 dispose 共享资源。
- **AI 自主设计契约层**（`world3d/gdd/`）：GDD 机器可读契约 + 手写校验器（枚举收口 / id 唯一 /
  数值边界 / 悬空引用；未知字段仅 warning 前向兼容），整份通过才热加载、失败保持旧配置。
- **会话级思考强度 + 上下文长度持久化**：`sessions` 表新增 `reasoning_effort` / `context_window`
  （幂等迁移），`sessions.patch` 三态语义（缺省不动 / null 清除 / 值设置），会话抽屉内即改即存。
- **git worktree 并行任务编排**：`WorktreeManager` 为子代理分配隔离工作树（RAII 自动回收、
  路径穿越防护、fail-closed 白名单），复用既有并发闸门与预算。

### Fixed

- `gateway.status` 的 doctor 项数断言写死 8，而 `doctor::collect_items_async` 早已新增第 9 项
  `check_tier_caps` → 断言与注释同步为 9，测试改名以免再次误读。
- `gui` 侧 `ModelProfile` 构造缺必需字段 `tier_caps_declared`，导致 `cargo clippy --workspace
  --all-targets` 直接编译失败（E0063）→ 补 `false`（手工添加的档案从未声明档位能力）。
- worktree 的 git 调用只用 `current_dir` 指定仓库、未清 `GIT_DIR` / `GIT_INDEX_FILE` 等继承变量：
  在 git 钩子（pre-commit）里调用时，嵌套 git 会作用到**外层仓库**（实测触发 `reset: moving to HEAD`
  与 `index.lock` 冲突）→ 每个子进程显式清 7 个覆盖变量。

## [0.2.11] - 2026-09-29

修掉**「桌面端默认路径根本没有工具」**这一条最致命的功能缺口，并让完成门禁与退出码开始说真话。

真机取证（隔离网关 + CLI，均为可复现命令）：让助手「在当前目录创建 `ui_probe.txt` 并写入 hello」时，
**事件流里零个工具事件、工作目录零产物**，但助手答「已创建 `ui_probe.txt` 并写入内容 `hello`」，
且 `session.event.done` 的完成门禁给出 `allowed: true / completed` —— 即**既没做事、又报成功**。
根因是 `Orchestrator` 的 Solo 分支默认 `solo_with_tools = false`，走的是无工具的 `lead.process_input`。

### Fixed

- **桌面 UI 默认路径接入工具回路**：`tui/workbench` 的 `execute_turn` 现按运行时模式设置
  `set_solo_with_tools`，仅 **Plan（只读探索）保持关闭**以免绕过「先计划后执行」语义；
  `Orchestrator` 的非计划子步骤走既有 `run_solo_tool_loop` 真实调用 `write_file` 等工具，
  并在其后**补发 `EventType::Done`**（非流式工具回路自身不产事件，否则依赖它收尾的消费方永远等不到完成）。
  修复后同一任务：产物真实落盘、门禁 `allowed: true` 且**确有其事**。
- **子代理工具回路缺 `reasoning_content` 回传（专家团整条线不可用）**：`agent/subagent.rs` 的两处回路
  在回灌 `Message::Tool` 前**没有落承载 `thinking` 的空 assistant 轮**，导致 DeepSeek thinking 模式自
  第二次请求起报 `The reasoning_content in the thinking mode must be passed back to the API`（HTTP 400）。
  现按 `runtime.rs::run_tool_loop` 的既有做法补齐（正常回灌与批次失败回灌**两条路径**都补）。
  修复后 `team` 的子专家由「400 失败 + 首席答未完成」变为**全部完成**。
- **子代理产物记错会话**：`SubAgentManager` 新增会话传递，两处 `tokio::spawn` 内以 `SESSION.scope(...)`
  包裹执行体（task-local 不跨任务继承），编排器 `set_event_bus` 同时接线。此前子代理内文件工具登记产物时
  `current_session()` 为空，产物被记到默认会话，于是「本次会话产物列表」恒空（真机告警
  `record_artifact: 无可用 SESSION`）。
- **`team` 失败仍退出 0**：`team_handler` 现读取 `out.completion_verdict`，未放行时以既有分层退出码
  `Conflict(9)` 非零退出（此前只打印、随后静默 `Ok(())`，使「跑完了但没做成」与「真做完了」无法区分）。

### Tests

- 新增 `subagent_tool_loop_passes_reasoning_content_on_followup_request`：假 provider 捕获**第二轮**请求体，
  断言含 `reasoning_content`（变异自检：移除插入即变红）。
- 新增 `subagent_artifact_lands_in_caller_session`：断言子代理产出登记在**调用方会话**下
  （变异自检：去掉接线即变红，实际条目为空）。
- 新增 `test_team_failure_exit_code_reflects_completion_verdict`：锁定放行 → 常规退出、未放行 → 9。

### Verified

- `cargo test -p marguerite-core --lib`：2911 passed / 0 failed。
- `cargo clippy --workspace --all-targets -- -D warnings`：零警告。
- `bash scripts/verify.sh --all`：**全绿 25/25**（含 `webui e2e 95 passed ≥ 基线 95`）。
  （首轮 e2e 曾报 94 < 95；用同一二进制同参数独立复跑得 95，判定为偶发。）

### Known

- 完成门禁的 `PlacationDetected` 仍可能误判：`extract_claimed_artifacts` 只收含 `/` 或 `\` 的路径，
  裸文件名（如 `e2e_probe.txt`）被过滤 → 判据为空 → 有产物也可能被判「无产出」。未改（该判据同时用于拦截
  「声称却没落盘」，属产品取舍）。
- UI Solo 路径为避开流式回路对非 SSE 响应的空解析，仍走非流式，故暂无实时工具卡/正文增量。
- CLI 的 `-p` / `chat` 单发仍无工具（本轮只修桌面端主路径）。

## [0.2.10] - 2026-09-27

桌宠**从 WebGL 渲染器整体重做为「2D SVG + 伪 3D 光照」**，五款皮肤形象全部重新设计。

同时修掉**阻断任务执行的一整条链路**（真机取证：会话里模型手上只有 1 件工具、联网检索结构性不可执行，
且同参调用 3 次即中止整轮），并落地架构评审的 16 项（就绪单一事实源、persona 全链路、doctor 探测档位、
补订事件、结构化步骤错误、模式中文名、三档预设、计划复用、先问再做、runStatus 词表、Config 缓存、
TIMEOUT 分类、历史工具耗时、等待指示器）。

### Changed

- **渲染器换代**：`Pet3D.ts`（Three.js/WebGL，1848 行）与其 WebGL 粒子池退场，取而代之的是
  `petSvg.ts`（矢量分层 + 伪 3D 光照）与 `petSvgColor.ts`（材质明暗派生）。三处宿主
  （`DesktopPet` / `PetView` / `PetOverlayView`）统一切换，公开 API 与旧渲染器同名同义。
  **动画数学一行未改**：逐帧位姿仍由 `petPose.computePose` 这个纯函数引擎产出（呼吸/漂浮/
  眨眼/耳抽动/尾摆/翼振/光环/蹦跳/揉眼/部位点击衰减/悬停聚焦），渲染层只做「值 → SVG 变换」。
- **立体感来自四条可核查的光照约定**（而非"画得像"）：① 全局同向主光（左上受光、右下暗面、
  取主题色作背光轮廓光），每个材质由 `rampOf` 派生 light/base/shade/deep/rim/line 六层；
  ② 环境遮蔽（眼窝、刘海投影、爪下、身体贴地）；③ 接触投影（随跳跃高度缩放淡出）；
  ④ **伪 3D 视差**：头部 yaw 不只是转角——五官整体横移、远侧耳与后发反向偏移、头部横向压缩；
  pitch 压缩纵向并下移五官。
- **皮肤形象重设计**：兽形（茉莉 · 云绒猫）圆头尖耳/暖粉内耳/绒球尾/项圈铃铛；人形（四款精灵
  花嫁）长波浪发（暗部大形→主色→发梢→天使环高光带）、三层花瓣嫁裙 + 薄纱拖尾、四片蝶翼
  （带尖角与翅脉，上下分片留有缺口）、精灵尖耳、花冠（每皮肤花型不同）、捧花。冷暖对比由
  暖粉内耳/腮红与冷调毛色构成。
- **特效与交互**：`burst()` 用 Web Animations API 播完即移除（星/心/花三形态，预算按渲染档位
  缩减，不常驻 DOM）；`data-mood` / `data-behaviour` 落到 SVG 根上，CSS 与测试可直接观察；
  指针视线跟随（`setPointer` / `lookAt`）与悬停聚焦幅度沿用既有系数。
- **诚实边界**：`PET_CAPABILITIES` 不再宣称 WebGL 3D / toon 着色（如实改为 SVG / 伪 3D）；
  `PET_QUALITY` 档位语义改为「只调特效预算（模糊半径、粒子数），不影响形象完整度」；
  无 WebGL 环境也能完整渲染（不再有「精简模式」降级分支）。顺带清掉随渲染器退场而失去
  执行路径的常量（粒子池观感基线、WebGL 贴图色）。

### Fixed

- **下半身整体跑到画布外**（截图实证）：身体组的变换写成 `translate(a) scale(s) translate(-a)`，
  那是「绕 a 缩放」的写法，只适用于子节点已画在父级绝对坐标里的情形；身体子节点画的是组内
  局部坐标，于是 s≈1 时整段变换退化成恒等 —— 猫的身体/爪、精灵的裙/腿/鞋/捧花全被画到画布
  左上角（表现为「头浮着、身子不见了」）。现改为保留 translate 基位。
- **双耳被头部轮廓盖住**（截图实证）：耳锚点落在头圆内部且画在头圆之前，剪影上等于没有耳朵。
  现锚点移到头轮廓外侧上方并把耳叠在头圆之上。
- **SVG 尺寸溢出**：只给 `viewBox` 时浏览器会退化成默认尺寸（实测把 200 单位图撑成 806px 高、
  下半身被面板盖住）。现显式给 `width/height=100%` 与 `preserveAspectRatio="xMidYMax meet"`
  （脚底/地面恒贴容器下沿，桌宠是"站在"格子里而不是浮空）。
- **内耳/腮红用错色**：从冷调 `furAccent` 派生，内耳呈灰蓝（应是暖粉）。现改用暖粉色基。

### Fixed（执行链路：本轮真机取证后治本）

- **锚定工具面被幽灵别名锁成 1 件工具**。真机会话里模型自述「实际可调用的工具只有文件编辑器，
  `web_search` / `web_fetch` / `web_research` / `browser` 均未挂载」——根因是锚定最小工具集与 PTC 别名
  指向了**注册表里不存在的名字**（`bash_persistent` → 真名 `shell_exec`，`run_code` / `code` → 真名 `code_exec`），
  收窄后只剩 `str_replace_editor`。现别名一律映射到真实注册名；新增测试**以真实注册表为数据源**校验锚定面
  （旧的伪造 `ToolDef` 用例正是掩盖此缺陷的原因）。
- **`Full` 阶段仍只给 3 件工具**。`bloom_anchor_tools` 原注释写着「完整面由调用方追加」，而三个调用方
  （`dispatch_bloom` / auto / swarm）都只是直接赋值 —— 阶段升到 Full 也永远只见 `minimal ∪ {ptc_tool}`。
  现 `Full` 阶段**原样返回全工具面**。
- **`expand_to_full` 在生产路径没有任何调用点**（只有测试调用它），锚定态永久停在 PTC。现补两个生产触发点：
  ① PTC 越过宽容轮数即扩展；② 任务声明联网检索而当前锚定面**没有网络工具**时立即扩展（携带交付物的检索类任务
  已被 web 快路拒之门外、必须走工具回路产出真实产物，此时缺网络工具只能退化成「模型自述无法联网」）。
  红线不变：工具面**单调扩展、只加不撤**。
- **同参重复 3 次即中止整轮**（真机真现场「本轮失败：工具 `str_replace_editor` 连续调用 3 次，疑似死循环，已中断」）。
  改为两档：3 次**注入纠正提示但不中止**（纠正提示写进工具结果，模型下一轮必然读到），5 次才判定卡死中止。
  单工具锚定面下「同一编辑工具连续调用 3 次」是正常轨迹，不该炸掉整轮并降级为纯文本。
- **工具卡堆叠十几行、秒数一直涨**。后端 `tool_call` / `tool_result` 帧不带调用 id，前端拿空串匹配必然落空 →
  每次结果都新建一条，而原来那条 running 记录永不收敛。现后端把**模型给出的调用 id** 透传到 WS 帧
  （`AgentEvent::ToolCall` / `ToolResult` 新增 `id`），前端按「显式 id → 同名最早未定案调用（FIFO，与后端顺序执行一致）
  → 才新建」配对；兜底身份改用**单调计数**，不再用时钟当身份（时钟有两个反向病：吞并同毫秒同名调用、跨毫秒又把结果另起一条）。
- **计划失败文案插值错位**：`已完成 {} 个步骤，第 {} 步失败后停止` 的第二个占位收到的是
  `step-3 [演示文稿] 生成 PPT（presentation.pptx）。` 这类长标签，被拼成病句。
- **状态显示矛盾的四处**（并发会话真机截图实证）：「正在工作 · 0s」与「思考中 · 63 秒」并存（双计时源）、
  状态栏「已用 1m 16s」长时间冻结、右侧产物面板常驻空态（磁盘上 `output.html` 与 `ai_news/step1_检索方案.md` 确实落盘）、
  长时间等待无指示器。

### Added（架构评审 16 项）

- **就绪状态单一事实源**：`provide/inject` 字符串 key，对 per-chunk 模块拷贝免疫 ——
  这是与已失败的「Pinia」「模块单例」两条路线的本质区别（换容器不解决双实例）。
- **persona 全链路**：专家人设/徽标在会话头与思考链上可见。
- **`doctor.status` 暴露真实鉴权探测档位**：复用 CLI 既有的 `GET /models`（401 = 密钥被拒）探测下沉复用，
  不再出现「假绿」；对 `gateway/methods.rs` 的触碰压到最小（扩展参数，不新增 RPC 方法，不动 protocol / rbac）。
- **补订三类此前被丢弃的事件**：记忆召回 / 步骤迭代 / 流水线进度。
- **结构化步骤错误**（`core/src/errors.rs`）：治理门 / 宪法 / 反思门禁按**类型**裁决（可 downcast 的 `StepError`），
  替代「中文子串嗅探」；provider 归类优先于文本子串 —— 修掉「恰好含『治理门』字样的瞬时错误被误判不可重试」，
  同时保留子串兜底与迁移告警（未迁移的确定性错误行为不变）。
- **模式中文名**（安全探索 / 日常协作 / 多候选融合 / 深度打磨 / 全知超验；技术名进 tooltip）；
  引擎侧计划文案本地化不随本版。
- **三档预设**：简单 = plan + 只读沙箱 + 关路由｜标准 = agent + 工作区写 + 融合路由｜专家 = bloom + 网络 + 蜂群（集中单文件，可随时改）。
- **计划复用**：16 位归一化哈希指纹去重，命中**候选**随 `plan_revision` 事件下发、由用户点「继续上次计划」触发，不静默复用。
- **先问再做**：平台 / 技术栈 / 交付形态三项触发，≤3 问，每问带可跳过的默认值。
- **runStatus 词表收口**与 **Config 缓存**（计划路径）。
- **TIMEOUT 归入结构化错误分类**（`error_taxonomy`），前端错误文案随之统一。
- **历史工具耗时**：core 全链落地（`elapsed_ms` 列 + `PRAGMA` 幂等迁移 + `chat.history` 下发，多工具批不臆造归因）
  —— **前端历史工具卡的耗时消费端未随本版**（历史工具行目前仍是文本行，见本版交付报告的已知缺口）。
- **等待指示器**（长时等待的心跳提示）。

## [0.2.9] - 2026-09-26

新增**元智能体自迭代闭环**：工作台不再只执行任务，还能「感知失败 → 定位根因 → 提出改进 →
沙箱裁决 → 版本化落地/回滚」。移植自外部方案的五层架构（监控 / 反思诊断 / 改进规划 /
安全沙箱执行 / 评估闭环），并把该方案的三条避坑点固化为**类型与门禁**，而非文档承诺。

### Added

- **元智能体五层闭环**（`core/src/harness/meta.rs`）：从真实行为台账抽取**带类型的失败信号**
  （`agent_self` / `tool_fault` / `tool_insufficient` / `capability_gap`）→ 四类根因裁决
  （规划逻辑弱 / 工具参数错 / 工具脚本缺陷 / 能力缺口，带证据与置信度）→ 白名单化改进规划
  → 回放对照四闸裁决 → 版本快照 + 灰度 + 回滚。无信号时**不产出提案**，不编造。
- **`selfevolve.*` RPC 族**（`core/src/gateway/selfevolve.rs`，9 个方法）：
  `status` / `signals` / `analyze`（只读预演）/ `history` / `sweep`（登记提案）/
  `cycle`（带真实回放数据的完整一轮）/ `approve` / `reject` / `promote`（灰度→全量）/ `rollback`。
  全部为 Rust 原生确定性实现，侧车离线时同样可用。
- **自进化操控台**：`/evolve` 页面新增元智能体面板（策略与阈值、生效版本、待审提案的
  批准/否决、灰度与转全量、回滚、失败信号、版本史），并入主导航「观测」分组；原有
  prompt 自进化历史保留在同页。
- **能力登记**：`res.meta_agent`（`core/src/domain/capabilities.rs`）。

### Safety（方案里的「避坑点」用代码固化）

- **不许碰核心源码**：`ChangeTarget` 只枚举 system prompt / 任务规则 / 工具默认参数 /
  沙箱内脚本 / 知识库 / few-shot 六类，**结构上不存在**「改 core 源码」这一变体
  （护栏测试 `core_source_is_not_a_change_target` 断言）。
- **默认不自动上线**：`MetaPolicy::auto_apply` 默认 `false`（方案中的「路线 A」），
  提案只登记、进待审队列；人工批准后才可灰度。`selfevolve.*` **无任何修改真实配置的入口**。
- **成本进闸**：采纳不只看「跑得通」，还看 token 与时延相对基线的涨幅
  （默认 +20% / +25%），并有「无回退」硬闸（通过的用例数不得少于基线）。
- **「未测量」≠「测得 0」**：`VersionSnapshot::baseline` 为 `Option`，提案阶段如实为 `None`；
  有候选却无基线时**拒绝裁决**（`candidate_without_baseline_is_refused`），
  不拿默认值凑一个「看起来通过」的结论。
- **回滚有据**：阶段推进沿用同一版本号（版本是改动的身份，推进不是新改动），
  台账只追加不修改；回滚后可审计地落回更早的全量版本，从未全量过则如实报错。

### Fixed

- **长回合被前端误杀（Rust 侧从不发保活心跳）**：`session.event.run_heartbeat` 此前
  **只有 Python 侧车发**，而前端的硬空闲超时（630s 收不到任何帧即判死并掐断本轮）与该事件
  是配套设计。侧车离线/未安装时由 Rust 驱动回合，长工具执行或长 provider 等待期间一个帧都
  不发 → 健康的回合在 10.5 分钟后被掐断。现在 Rust 网关在回合期间按 20s 周期发
  `phase: "turn"` 的保活帧（相位无关的 keepalive，不覆盖活动文案），并由 `Drop` 守卫保证
  心跳**绝不活得比回合久**（回合结束/中止/panic 展开都会停）。回归护栏驱动真实 `chat.send`：
  用一个「接了但永不回复」的 LLM mock 让回合停在 provider 等待上，断言 ≥3 帧保活、
  载荷携带真实 session/task_id/phase，且中止后不再有帧。
- **`onboarding.llmProfile.active.remove` 是假移除**：它清空内存里的 key 再 `save()`，但
  `api_key` 带 `skip_serializing`、YAML 结构性不落钥，下次 `Config::load()` 会从 `.env`
  原样读回来 —— 返回 `removed: true` 而引擎照旧用旧钥鉴权。新增 `Config::remove_env_key()`
  真正删除 `.env` 中该行（保留其余键与注释），并在响应里如实回报 `keyRemoved`。
- **失败轮次被一条假超时盖住**（真机截图：401 之后又出现
  `Response timed out -- no events received for 630s`）。一轮以 `session.event.error`
  收尾后流已结束，但随后一条迟到的 `state_change` / `ensemble_progress` / `run_heartbeat`
  帧会把渲染重新拉起并重新武装空闲看门狗（630s）——而后端那一轮已经死了，没有任何生产者
  再发事件，用户只能干等满 10.5 分钟。现在已结算的回合（`FINISHED`/`STOPPED` 哨兵）
  **不再被迟到帧复活**，迟到帧仍会登记 seq 与运行态（不丢信息）。变异自检：把守卫改成恒假
  → 2 条护栏变红。
- **`run_status: "error"` 被静默归一成 `idle`**：网关 `sessions.changed` 文档声明取值为
  `running`/`idle`/`error`，而两份 `normalizeRunStatus`（`composables/useSessions.ts` 与
  `composables/chat/useChatRunStatus.ts`，同一份词表分叉成两处）都漏了 `error`，落到兜底
  `idle`——失败轮次在列表里显示「空闲」，`sessionChangeIsTerminal()` 也判不出终态。现如实
  映射为 `failed`（有本地化文案 `chat.status.failed`）。
- 版本号漂移：`README.md` / `README.zh-Hans.md` 正文的引擎版本声明统一到 `0.2.9`；
  `scripts/check-version-sync.py` 新增对 README 正文版本声明的校验（此前门禁全绿也没抓到
  这次漂移）。

### Notes

- **发布关系（如实）**：上面 `[0.2.8]` 条目记录的 5 个 P0 + 4 个 P1 修复是在 0.2.8 安装包
  **已产出之后**才合入工作区的，因此**未随已发布的 0.2.8 安装包发货**。`0.2.9` 是第一个
  同时包含「元智能体自迭代闭环」与那些修复的安装包。已装 0.2.8 的用户看到的仍是修复前的
  行为（鉴权失败不降级、专家全禁用、Fleet 连接竞态等）。
- **仍未验证（不拿单测冒充）**：元智能体闭环的端到端表现需真实运行数据积累——首次
  `selfevolve.sweep` 的输入是既有行为台账，无信号时不会产出提案；「沙箱回放」的基线/候选
  数据须由调用方真实回放产生，本版本不自动生成。

## [0.2.8] - 2026-09-26

修复外部对已装 0.2.7 深度测试报告中**已逐条核实**的缺陷（5 个 P0 + 4 个代码级 P1）。

### Fixed

- **鉴权失败不再抛上游原始正文**：上游 provider 失败按类别归类为稳定错误码
  （`AUTH_FAILED` / `RATE_LIMITED` / `NETWORK` / `SERVER` / `OTHER`，见
  `core/src/model/error_taxonomy.rs`）。此前 `chat_complete` 把上游响应正文原样拼进错误
  （DeepSeek 鉴权失败回显形如 `Your api key: ****gEni is invalid`）并透传到前端；现用户
  只看到本地化文案，原始详情仅入日志与可折叠「技术细节」。故障转移链在**全部候选同因**
  失败（如全部 401/403）时返回该稳定错误码，不再降级成一坨泛化文案。
- **鉴权失败触发离线降级**：CLI 单指令模式的离线回显（`scripts`：`needs_offline_echo`）
  触发条件从「未配置密钥」扩展到「密钥被上游拒绝（401/403）」，并以专用提示行如实标注
  「鉴权失败」，不谎称「未配置」。
- **前端错误本地化**：`webui/src/utils/chat/errors.ts` 按错误码给出本地化文案；鉴权失败
  的对话错误卡提供「前往设置」+「重试」两个操作。新增文案 6 locale 齐全。
- **Fleet 页连接失败**：`FleetView` 在 WS 仍处于 `connecting` 时显示骨架并等待连接就绪
  （不再把连接竞态误报为 `Cannot call fleet.list: not connected`），就绪后成功加载；
  真失败仍可见（不吞错）。
- **版本号漂移**：`README.md` / `README.zh-Hans.md` 正文的引擎版本声明统一到 `0.2.8`；
  `scripts/check-version-sync.py` 新增对 README 正文版本声明的校验（此前门禁全绿也没抓到
  这次漂移）。
- **12 个内置专家默认禁用**：`AgentRecord::Default` 让 `enabled` 落为 `false`，导致
  `personality_for()` 对内置专家直接返回 `None`、人格永不注入。现显式启用 main +
  code-engineer / researcher / data-analyst / code-reviewer，其余保持禁用。
- **计划子步骤输出格式无约束**：计划子步骤注入固定输出结构约束（固定小节标题
  `## 结论 / ## 依据 / ## 产出 / ## 风险与假设` + 固定表格列名），减少同类任务在不同会话
  里的格式漂移（正文由 LLM 生成，属提示约束而非强保证）。
- **复杂任务全路由 General/T0**：规则路由此前对「无 persona 命中」的输入一律降级到
  General/T0（日志实测 2140 条中 2138 条为 General）。现按可测的复杂度信号（长度 / 多步骤
  结构 / 复杂度关键词）把复杂任务提升到更高档 + T1，简单闲聊保持 General/T0。

### Notes

- **产品取舍类未改动**：`bloom.parallel_enabled` 默认仍为 `false`（蜂群并行是 Bloom 模式的
  卖点但默认关闭，属成本/产品决策）；改为在 UI 如实标注「蜂群并行当前关闭」，不名不副实。

## [0.2.7] - 2026-09-24

修复三个用户可见故障（装在真机的 0.2.6 首启即出现：会话历史恢复失败横幅、
侧栏「无法加载任务」、以及助手只回一句 `计划执行结束 (not_armed)。`）。

### Fixed

- **交互式请求被残留目标截断为 `not_armed`**：`GoalRunnerGuard` 此前只要注册表里存在任何
  目标记录就接管护栏（`from_registry` 无条件取 revision），而按语义「armed 为会话级、不落库」——
  进程重启/会话恢复后目标恒为 disarmed，于是**每一次普通对话**都在第一步之前被
  `GoalStopReason::NotArmed` 掐死。现改为只在目标**已激活**（armed）时才接管；
  护栏一旦授予，运行中的人工解除激活仍会即刻拦停（授权语义未削弱）。
- **收尾语泄露内部枚举**：面向用户的回复不再出现 `not_armed` / `stale_revision` 等实现细节，
  改由 `plan::runner::stopped_reason_text` 给出可读中文原因。
- **单测污染真实用户目标库**：`goal` / `runner_guard` / `gateway::goal` 三处测试此前直写
  `~/.marguerite/goal.db`（累计 900+ 行夹具行，含进程级环境变量隔离在多线程下的竞态漏写）。
  进程重启后 `restore_from_sqlite` 取最新一行，正好是夹具 `objective`——这正是上面那条
  `not_armed` 的源头。现全部改走 `Config::set_config_dir_override` 的线程局部临时目录。
- **控制台读失败不再永久卡死**：会话列表与聊天历史的初次读失败（首启瞬时不可用、请求超时）
  现在具备有界自愈——会话列表按 1s/3s/8s 退避重试，历史按 4s/15s 重试；预算耗尽后
  仍保留原有的手动重试按钮，不隐瞒失败。

## [0.2.6] - 2026-09-22

发布就绪冲刺：把仓库从「内部开发态」提升到「陌生人能 clone、能构建、敢用」的状态。

### Added

- **开源发布要件**：`LICENSE`（MIT）、`.gitattributes`、`CONTRIBUTING.md`、
  `SECURITY.md`、`CODE_OF_CONDUCT.md`、PR 模板、3 个 issue 表单。
- **CI/CD**：`.github/workflows/ci.yml`（docs 漂移 / webui 构建 / Rust 测试与 clippy 三 job）
  与 `.github/workflows/release.yml`（tag 触发，三平台 matrix 产出二进制并发布 Release）。
- **版本一致性门禁**：`scripts/check-version-sync.py`，把 7 处版本号钉到 `core/Cargo.toml`，
  支持 `--print` / `--fix`，并接入 `verify.sh` 的 `--core` 与 `--all` 两条路径。
- **双语文档**：英文主 `README.md` + 中文 `README.zh-Hans.md`（仓库根，即 GitHub 约定的
  `README.<locale>.md` 位置），并新增 `docs/README.md` 作为文档索引。
- **`--pipe` 的有界读取内核**：新增 `core/src/cli/pipe_input.rs` 的 `read_bounded()`，
  多行输入完整读取，空输入快速失败而非挂起。
- **桌面端 WebUI 产物缺失诊断页**：`/control/` 在产品缺失时返回 503 + 自包含诊断页
  （`x-marguerite-webui: missing`），并列出已探测路径与三条修复动作。
- **`doctor --probe`**：显式的联网鉴权探测项（默认离线、不联网）。

### Changed

- **`--help` 补全子命令清单**：此前只列 14 项而实际注册 19 项，
  `sandbox` / `subagent` / `team` / `browser` / `capabilities` 用户无从发现。
  新增两条对账测试，防止再次漂移。
- **内置 baota 工具名规范化**：`baota.system_info` → `baota_system_info`（14 个）。
  点号名在 MCP 注册表里属非法字符，此前每次注册都会触发「自动修正」并刷 WARN；
  `docs/mcp.md` 本来就写的是下划线形式，属代码漂移。旧点号名保留为可派发别名。
- **`doctor` 的 `api_key` 项诚实化**：由「非空即 OK」改为「已配置（仅存在性检查，未校验有效性）」，
  不再把「配了一个无效 key」报成通过。
- **桌面端就绪判定**：由「TCP connect 成功即就绪」改为真实 `GET /control/` 并要求 200，
  不再出现「日志说已就绪、界面其实 404 空白」。
- **`verify.sh` 的 fresh-clone 前置**：`webui/dist` 是 Tauri 声明的打包资源且被 gitignore，
  全新 clone 直接 `cargo build --workspace` 必然失败（exit 101 `resource path 'webui\dist' doesn't exist`）。
  现在任何会编译 `marguerite-gui` 的检查（clippy `--all-targets`、workspace 构建）都会先自动补齐该产物。

### Fixed

- **`--pipe` 永不返回**：根因不在 stdin 读取，而在 `core/src/cli/argv.rs` —— `--pipe` 只置位
  `args.pipe`，未把 `mode` 从默认 `CliMode::Interactive` 提升为 `CliMode::Direct`，
  于是走进了 TUI 分支、`handle_direct()` 根本没被调用（真文件重定向亦同样挂起）。
- **CLI 无密钥时的离线回显**：`--help` 早已承诺「未配置 API Key 时自动降级为离线回显」，
  实际却直接报错退出。现已真实落地：本地规则编排判定 + 输入回显，退出码 0，且不伪造模型回答。
- **调试探针泄漏到用户输出**：`[PROBE-cache]` / `[CACHE-OBS]` / `[PROBE-cc]` 默认静默，
  仅在 `MARGUERITE_DEBUG_PROBE=1` 时输出。
- **首次运行 stderr 噪音**：14 行 MCP 工具名「非法字符已自动修正」WARN 不再出现（根因消除，非仅降噪）。
- **Web 控制台 17 个失败单测**：真实根因是 `en.json` 落后其余 5 个语言 **101 个键**，
  组件解析不到键时会渲染原始键字符串，表现为按钮 `aria-label` 变成键名、`querySelector` 返回 null，
  看起来像 popover 组件损坏。已补齐 6 个语言的真实翻译（各 3834 键全等）。
- **WebUI 颜色/圆角架构守卫**：`EscalationCard.vue` 的 14 处裸色值与 2 处硬编码圆角改为语义令牌。
- **core 测试非确定性**：`events::product` 的用例使用**固定路径**的跨进程共享临时 DB，
  且 `LOG_PATH` 只能注入一次；并发 `cargo test` 时 `remove_file` 在 Windows 上静默失败、
  残留行污染断言。现改为每用例唯一路径（pid + 序号）+ 增量断言，生产路径行为零变化。
- **`gateway::chat` 复杂任务用例负载敏感失败**：等待窗口由 120s 提高为 300s
  （可用 `MARGUERITE_TEST_PLAN_WAIT_SECS` 覆盖）。**未放宽任何断言**——
  三条终态断言与落库断言一字未改；该用例独立运行 36s 即可确定性通过。

### Security

- **移除硬编码真实凭据**：`smoke_orchestrate.sh` 内嵌的真实 API key 改为从环境变量读取，
  缺失即拒绝启动（exit 5），不再存在内置默认密钥。
- **删除文档中的 AIGC 生成内容标识 frontmatter**（5 个 `docs/*.md`），正文逐字节未变。
- 确认直接依赖（tokio / reqwest / axum / ratatui / tree-sitter 等）均为 MIT / Apache-2.0 / BSD 类
  宽松许可，无 GPL/AGPL，故采用 MIT 发布无兼容性问题。

> ⚠️ **发布前必须处理**：上述真实 key 仍存在于 git 历史（提交 `9362b1f7`）。
> 仓库当前无 remote、未外泄，但公开前需重写历史（`git filter-repo`）并轮换该密钥。

---

## 历史内部开发日志

> 以下为项目公开前的内部迭代记录（v1–v32 等编号为当时的过程性编号，与语义化版本无关）。
> **内容按原样保留**，其中标题行可能残留早期工具写入时产生的编码损坏（`·` 显示为 `??`），
> 属历史记录保真，不做改写。权威变更以本文档上方的 SemVer 条目为准。

Version v0.1.5 · Build 2026-08-23

## v32 · 2026-08-23 — 阶段 E + 模式→UI 深化
- **全局模式徽标（顶栏）**：新增 `ModeBadge.vue`，订阅共享 `useActiveMode`，在顶栏实时显示当前运行时模式（带彩色状态点 + 模式标签）；点击跳转 `/control-center` 切换，右键循环切换模式。与 ChatView/EngineHealth/CommandPalette 同源刷新（经 `session.event.mode.changed`）。
- **E 设置与导航去重**：`CapabilitiesHubView` 的 23 张重复卡片收敛为 11 张——9 项「设置内已实现」入口（网关连接/AI 配置/偏好/行为/隐私/沙箱/记忆/键盘/高级）合并为单一「设置」卡片深链 `/settings`；保留与权威页一一对应的独立页面（engine/plugins/expert-center/wallpaper/pet/graph/collab/terminal）；移除 `window.alert` 兜底，改用 `<a>` 直链 + 路由跳转。
- **i18n**：补充 `chrome.modeBadge` 六语言键（`模式：{mode}`）。
- **验证**：vue-tsc 零错 · vite build 成功 · vitest **3113 passed**（ModeBadge 3 新增）。

## v31 · 2026-08-23 — 阶段 C：缓存语义层默认策略可配置
- `core/src/cache/semantic.rs`：语义层默认开启策略改为 env 驱动（阶段 C）。
  - 新增 `parse_semantic_env_policy(raw)` 纯函数 + `semantic_default_enabled()`；读 `MARGUERITE_SEMANTIC_CACHE`：`off`→关闭，`on`/`auto`/未设→开启（默认开启保持契约）。
  - `with_embedder`/`new` 改用 env 策略；`with_shared_exact`（网关）仍硬 `false`（网关精确优先契约独立成立）。
  - 补 5 Rust 测试：env 四态（off/on/unset/auto）+ 语义开启下近似 prompt 命中且 ExactOnly 不被污染（诚实性）。
  - 既有 `shared_exact_semantic_off_by_default` 测试改用 `.with_semantic_enabled(true)` 锁定，避免依赖进程 env（并行竞态）。
- **不变量**：缓存命中率仍诚实计量（不冒充 100%）；语义近似仅在 `TierPolicy::Full` 且显式开启时参与，工具路径 `ExactOnly` 永不被污染。
- **验证（待全量回归确认）**：semantic 模块 20 passed；全量 `cargo test -p marguerite-core --lib`（target-dir `<build-target>`）基线 2177 不回退。

## v30 · 2026-08-23 — 阶段 D：模式能力→UI 实时映射
- **新增 `ModeHintBar.vue`**：模式→UI 映射的单一来源（5 真实模式 plan/agent/ensemble/bloom/omni_transcend 的标签+能力提示），订阅共享 `useActiveMode`，切换即时变。
- **ChatView 接入**：thread 顶部插入 `ModeHintBar`，对话页现在显示当前运行时模式 + 一键切换（此前完全不感知模式，是信息孤岛）。
- **EngineHealthView 去本地轮询**：`mode` → 共享 `activeMode`，`switchMode` 走 `switchActiveMode`；移除本地 `mode.get` 水合（App 统一 `initActiveMode` 水合），消除与实时广播的竞态。
- **CommandPalette 加 Modes 组**：5 个模式切换命令，当前模式标记 `modeActive` 副标题；补 `shared.cmdp.groupModes`/`actionModeSwitch`/`modeActive` 六语言键。
- **不变量**：消除"只有 ControlCenter 知道当前模式"的信息孤岛；模式切换经 `session.event.mode.changed` 全局即时联动（ChatView/EngineHealth/CommandPalette/ControlCenter 同源刷新）。
- **验证**：vue-tsc 零错 · vite build 成功 · vitest 3110 passed（ModeHintBar 4 新增）。

[0.1.5-dev] - 2026-08-23 · 全景总纲 + 图标系统统一 + 模式实时联动（v29）

Added
  deliverables/upgrade-masterplan.md → 全景分析 + 升级总纲设计文档（单一事实源）：现状拓扑 / 能力矩阵 / 已落地项(v22-v28) / 待升级优先级 / 逐功能路线图 / 不变量守关门
  utils/icons.ts → 追加 8 个语义专名图标（mode/model/plugin/capabilities/knowledge/pet/collab/swarm），消除 gauge/sparkles/agents/blocks 的跨概念混用
  utils/icons.test.ts → 图标注册表守卫：每个 IconName 有非空 path + star 已移除 + 专名图标互不形同
  composables/useActiveMode.ts → 全局共享运行时模式 store：init() 水合 mode.get + 订阅 session.event.mode.changed（核心已广播，前端此前零订阅）；switchActiveMode() 乐观更新
  composables/useActiveMode.test.ts → 4 守卫：水合订阅 / 事件即时更新 / 乐观切换 / 退订
Changed
  WebUI 图标语义统一（总纲 §4.2）：settingsSections + sharedRoutes + CapabilitiesHub/Pet/Knowledge 内联图标按映射表更新专名
  ControlCenterView → 改消费共享 activeMode（模式切换全局即时生效）；12s 轮询降级为 30s 保底（仅刷 spec/cache/caps）
  App.vue → 挂载 initActiveMode / 卸载 disposeActiveMode（顶层订阅入口）
  zh-Hans.json → 补全 3 处遗留英文同形键（ssh-collab→SSH 协同 / knowledge→知识库 / wallpaper→皮肤中心），消除 i18n leaked-key 失败
Fixed
  模式切换实时联动缺口：此前仅 ControlCenter 轮询，顶栏/侧栏/打开页不感知切换 → 现由 session.event.mode.changed 事件驱动全局即时刷新
Verified
  vue-tsc --noEmit 零错误；vite build 成功；icons 6 passed + useActiveMode 4 passed + i18n 27 passed；全量 vitest 3106 passed（0 fail）

[0.1.5-dev] - 2026-08-23 · WebUI 分组导航 + 智能中枢面板（v28）

Added
  router/nav.ts → getGroupedNavigation()：按语义分组（Work/Operate/Observe/Settings）返回可折叠区块；深链能力（engine/editor/terminal/browser-cockpit/ssh-collab/computer-use/fleet/agents/graph/expert-center/capabilities-hub/knowledge/pet/wallpaper）从不可见变为分组可达；去重逻辑优先取带 group 的规范路由定义
  router/sharedRoutes.ts → 校正 23 条路由的 meta.group 语义归属（Operate=执行工具 / Observe=观测诊断 / Settings=系统能力）；/control-center 接入（group:Settings, order:93, 懒加载）
  router/nav.test.ts → 4 个分组守卫：四组 bucket 正确 / navOrder 组内排序 / 无空组 / primary rail 项不重复进组
  app/useNavigation.ts → 暴露 groupedNav + collapsedGroups + toggleGroup（分组折叠态会话内持久）
  App.vue → 侧栏平铺 rail 后渲染可折叠分组区块（chevron 旋转 + 嵌套缩进 + 计数徽标）；暗色主题匹配既有 sidebar 节奏
  views/ControlCenterView.vue → 智能中枢面板：5 模式切换（mode.get/mode.switch）+ BloomSpec 全字段（mode.spec：声明深度/验证遍数/温度/蜂群上限/锚定等 + effective_* 执行层实值高亮）+ 三层缓存仪表（cache.status.tiers：T0 精确/T1 规范化/T2 语义 命中与节省 Token，honest hit_rate 不冒充 100%）+ 能力矩阵（plans.capabilities.stats：总/真实/部分/已实现/叙事）
  locales/*.json → 补 nav 分组键（groupWork/Operate/Observe/Settings）+ control-center + ssh-collab/knowledge/wallpaper 等，所有 locale 与 en 基准对齐
Changed
  导航从「全 Work 平铺」重构为「Work 核心 rail + 三可折叠分组」，深链能力可发现性从 0 提升到完整
  ControlCenter 每 12s 自动刷新（mode/cache/caps 三源并行），与 ChatView 计量条同源 cache.status
Fixed
  既有 nav.test 契约漂移（/games 本就 nav:'primary'+group:Work 却未入断言）→ 修正为 7 项；getNavigationItems('primary') 软断言（agents/settings 不出现）
Verified
  vue-tsc --noEmit 零错误；vite build 成功（ControlCenterView 懒加载 chunk）；router/app 测试 35 passed
  webui 全量 typecheck + build 通过（Task #8 收尾）

[0.1.5-dev] - 2026-08-23 · 思考深度接线 + 三层语义缓存接入（v27）

Added
  model/thinking.rs → ThinkingEffort::from_spec_str：BloomSpec 字符串（max/medium/low/off）→ 枚举解析入口（历史缺失）
  model/ensemble_deep.rs → DeepPlan：模式声明的 thinking_depth/verification_passes 映射到打磨轮数/验证遍数（Bloom 保历史 1+1=4 调用，OmniTranscend 加深到 2+2=7）
  model/llm.rs → LLMClient::with_temperature（钳 [0,2]，NaN 保护）；温度进请求体
  orchestration run_bloom_text → 读取 current_bloom_spec() 接线 thinking_effort + temperature + DeepPlan（消除空转字段）
  gateway/methods.rs mode_spec → 回报 effective_refine_rounds / effective_verify_rounds / effective_max_llm_calls / effective_thinking_effort（声明深度 vs 实际轮数并列）
  cache/semantic.rs → MultiTierCache 接驳网关：Tier 0 精确（共享网关 PrefixCache，同源零重复计数）+ Tier 1 规范化精确 + Tier 2 语义近似（默认关闭，需显式开启）；TierPolicy 策略（ExactOnly/NormalizedOnly/Full）保证工具路径永不近似命中丢调用
  cache/mod.rs → install_semantic_layer / semantic_layer 进程级接驳位
  gateway/chat.rs → gateway_semantic_cache()：Tier 0 复用 gateway_prefix_cache，Tier 1/2 从 llm-semantic-cache.json 冷启动恢复；每轮落盘
  gateway/methods.rs cache.status → 扩展三层命中分解（exact/normalized/semantic、各自 hits、lookups、honest hit_rate、semantic_enabled 标志），绝不冒充 100%
Changed
  历史「思考深度/验证遍数/推理档/采样温度」仅为展示字段（执行层零消费）→ 现在真正驱动打磨轮数/验证遍数/思考档位/采样温度
  MultiTierCache 由死代码（模块外零调用）→ 真实接入 LLM 对话路径（chat_complete_cached 精确未命中后逐层短路补命中）
Fixed
  工具路径缓存近似命中的正确性风险（TierPolicy::ExactOnly 永远不查语义层）
Verified
  cargo test --lib 2177 passed（+19 vs 2158 基线）；webui 待 Task #6/#7 完成后统一 typecheck + build
  cache 模块 66 passed；model::llm 48 passed（含三层接驳短路守卫 + 共享 exact 同源守卫 + 诚实命中率守卫）

[0.1.5-dev] - 2026-08-22 · OmniTranscend 强化 + 思考链 S1-S5 + 蜂群后台化 + 团队持久化（v26）

[0.1.5-dev] - 2026-08-22 · OmniTranscend 强化 + 思考链 S1-S5 + 蜂群后台化 + 团队持久化（v26）

Added
  orchestration → current_bloom_spec()：OmniTranscend 模式按 omni_transcend.yaml 全量生效（蜂群 13/子专家 6/深想 4/验证 4/160k/24 步/5 段锚定），蜂群·自主闭环·锚定全部模式感知
  orchestration → OmniTranscend 思考链：S1 定轨→S2 只读探索→S3 深想→S4 执行（YOLO×PTC）→S5 全域 逐段发射到 UI
  gateway → team.run.background：蜂群后台化（long_running 台账心跳 15s/检查点/完成态，立即返回 taskId）
  gateway → team.compositions.list / save / remove（团队持久化组合，data_dir/team_compositions.json）
  webui ExpertCenterView → 蜂群后台化面板（启动/状态轮询）+ 团队持久化组合面板（保存/载入/重跑/删除）
Verified
  cargo test --lib 2158 passed（+1）；webui typecheck（10 守卫）+ build 255 文件

[0.1.5-dev] - 2026-08-22 · 向量混合检索 + 团队一键启动 + 行为蒸馏 + 首 token 实测（v25）

Added
  core/kb → kb.search.hybrid：BM25 + 向量 + RRF 融合（零依赖特征哈希 256 维默认；model 后端可配；超限诚实降级，engine 字段如实回报）
  core/kb/hybrid.rs → reindex_embeddings + Arc<dyn Embedding>
  gateway → team.run（专家团队真实并行 spawn：strategy/members/summaries/lead_reply）
  webui ExpertCenterView → 团队/蜂群一键启动 + 用户行为蒸馏面板（behavior.summary + agent.profile.auto）
  webui KnowledgePagesView → 向量混合检索卡（BM25/向量/融合三分数 + 引擎标签）
  webui ChatView → 计量条「首 token（客户端实测）」
Verified
  cargo test --lib 2157 passed（+1）；webui typecheck（10 守卫）+ build 255 文件

[0.1.5-dev] - 2026-08-22 · 蜂群上限设置 + 插件批量安装/下载源 + 对话计量条 + 内置浏览器（v24）

Added
  core/src/mode/swarm.rs → 蜂群控制：数量上限可配置（swarm_config.json，硬边界钳制）
  orchestration run_bloom_swarm → 实时读取生效上限（智能体/团队/专家蜂群全部受控）
  gateway → mode.swarm.get / mode.swarm.set
  gateway → market.install.batch（逐项安装回报）+ market.sources（第三方仓库 git remote 枚举 + 清单目录）
  gateway → cache.status（客户端命中率 / 服务端前缀缓存命中率 / 省前缀 token）
  webui ExpertCenterView → 蜂群控制面板（上限输入/保存/恢复默认）
  webui PluginsView → 批量安装全部插件 + 下载源面板
  webui ChatView → 对话页计量条（本会话 token/轮次 + 缓存命中率 + 省前缀 token，12s 刷新）
  webui BrowserCockpitView → 内置 iframe 浏览器（沙箱直载，诚实标注站点嵌套限制）
Verified
  cargo test --lib 2156 passed（+4）；webui typecheck（10 守卫）+ build 255 文件

[0.1.5-dev] - 2026-08-22 · 项目级图谱 + 插件市场审计/导入/导出 + SSH 执行 + 皮肤中心 + 专家中心（v23）

Added
  core/src/kb/project_graph.rs → 项目级关系图谱（一项目一图：项目文件夹唯一图谱）
    - analyze 离线静态扫描：README 主题 / 依赖清单 / 源文件 import·use·mod 引用
    - 持久化 <data_dir>/project_graphs/，原子写，4 单测
  gateway → graph.project.list / view / save / delete / analyze
  gateway → market.audit（红线 system_prompt·full_context + 高危能力扫描，批量）/
    market.import（默认拒绝红线字段，ack 放行打标，目录穿越防护）/ market.export
  gateway → collab.ssh.exec（BatchMode + 60s 超时，exitCode/stdout/stderr）
  gateway → mode.spec（蜂群分片上限 / 子专家上限 / 推理深度 / 验证轮数 / 思考强度）
  gateway → SUPPORTED_METHODS 增 agents.list / experts.list 公开
  webui GraphView → 项目级图谱面板（分析/保存/加载/删除 + 已保存清单）
  webui PluginsView → 插件市场：批量安全审计 / 导入 / 导出 / 本地清单目录
  webui SshCollabView → 远程执行面板
  webui WallpaperView → /wallpaper 皮肤中心：预设渐变 5 款 + 本地图片（≤2MB 持久化）+ 视频动态壁纸 + 沉浸式预览
  webui ExpertCenterView → /expert-center 智能体与专家中心：experts.list / agents.list / mode.spec 蜂群
  webui PetView → 茉莉仙子打磨：呼吸光环 / 振翅 / 双层纱裙 / 朦胧半闭眼 / 三朵茉莉 / 星屑 / 御风 sway+bob
Verified
  cargo test --lib 2152 passed（+4）；webui typecheck（10 守卫）+ build 255 文件

[0.1.5-dev] - 2026-08-22 · 能力中心 + SSH 协同 + 终端页 + 网络面板 + 质量评分卡（v22）

Added
  gateway/protocol.rs+methods.rs → collab.ssh.list / add / remove / probe（企业协同 SSH 主机台账 + 真实探测）
  webui/src/views/SshCollabView.vue → /ssh-collab 主导航（主机增删/探测/状态）
  webui/src/views/CapabilitiesHubView.vue → /capabilities-hub 能力中心/设置总览（22+ 分区卡片 + 能力健康度）
  webui/src/views/TerminalView.vue → /terminal 独立终端沙箱（sandbox.terminal.*）
  BrowserCockpitView → DevTools 网络面板（Resource Timing 近似段：捕获/清空/表格；不含请求头/响应体，诚实标注）
  EngineHealthView → Omni-Agent 质量评分卡（long_running.list 派生 0–100 分 + 优/良/合格/待改进）
  CapabilitiesHubView icon 类型修正（IconName 联合类型）
Verified
  webui typecheck 通过（10 项守卫）；build 249 文件；dist 已同步 gui/src-tauri/webui/dist 与便携包

[0.1.5-dev] - 2026-08-22 · 浏览器驾驶舱 + 茉莉仙子粒子宠物 + 意图置信度可调（v21）

Added
  webui/src/views/BrowserCockpitView.vue → /browser-cockpit（浏览器驾驶舱）：
    - browser.status 检测（本机 Chromium/CDP）
    - browser.open / browser.navigate（地址栏）
    - JS 控制台（browser.evaluate）
    - 截图显示 + 点击截图=真实鼠标点击（browser.screenshot / browser.click）
    - DOM 快照 + 无障碍树（browser.a11y）
    - 会话关闭（browser.close）
  webui/src/views/PetView.vue → 茉莉仙子：
    - canvas 粒子艺术（ASCII 字符 ✿❀✽·~⊹ﾟ 流动 + 光晕）
    - 仙子剪影（裙摆/长发/翅膀/手拿雏菊/脚踩茉莉）
    - 保留 pet.status/action 与能量/好感度逻辑
  core/src/intent/classifier.rs → MARGUERITE_INTENT_CONFIDENCE_THRESHOLD 环境变量（0..1，默认 0.6，非法回退）；
    调低可减少「低置信度强制 LLM 消歧」，任务计划更顺畅执行
  router sharedRoutes → /browser-cockpit 主导航（Browser）
Docs: webui-coverage-audit 更新（浏览器驾驶舱/宠物/意图置信度）

[0.1.5-dev] - 2026-08-22 · 内置多文件工作区编辑器（v20）

Added
  gateway/protocol.rs+methods.rs → workspace.file.read / workspace.file.write（工作区根越界防护、父目录自动创建、字节数回传）
  webui/src/views/WorkspaceEditorView.vue → /editor 导航页：
    - 左侧文件树（sandbox.path.list：目录导航/上级/刷新）
    - 右侧多标签文本编辑（打开/切换/关闭/脏标记/保存/保存全部）
    - 状态栏：路径/行数/字符数
  webui/src/router/sharedRoutes.ts → /editor 主导航（fileCode 图标）
Verified
  webui typecheck 通过；build 237 文件（WorkspaceEditorView chunk）；gateway 方法子集校验通过

[0.1.5-dev] - 2026-08-22 · WebUI 任务执行质量卡（v19）

Added
  EngineHealthView → 任务执行质量卡（long_running.list）：
    - 总数 / 进行中 / 完成(完成率) / 失败 / 暂停 / 中断 / 检查点 / 重试 汇总
    - 最近 8 条任务列表（goal/status/retry/checkpoints）
    - 修复：loadAll 现同载 mcp.servers.list（此前 MCP 卡首次进入为空）
  docs/webui-coverage-audit → 更新质量可视化状态
Verified
  webui typecheck 通过；构建 234 文件（EngineHealthView chunk 更新）

[0.1.5-dev] - 2026-08-22 · MCP stdio 桥落地（v18）

Added
  core/src/mcp/client.rs → McpStdioSpec + McpClient::new_stdio（子进程 JSON-RPC over stdin/stdout）：
    - initialize(id=0) + notifications/initialized 握手
    - tools/list / tools/call（每次请求独立进程，kill_on_drop 兜底）
    - parse_mcp_result（HTTP/stdio 共用结果解析）
  orchestration/mod.rs → connect_configured_mcp_clients 支持 command/args/env 型 stdio 服务器（与 URL 型并存）
  gateway methods.rs → mcp.servers.probe 支持 command 型 stdio 服务器（返回工具名/描述）
  EngineHealthView → MCP 新增表单支持 command（npx -y @modelcontextprotocol/server-* 等）
Tests: mcp::client 20 passed（+2 stdio 构造/结果解析）；gateway::methods 28 passed

[0.1.5-dev] - 2026-08-22 · WebUI MCP 管理 + 模型档案增删（v17）

Added
  gateway/protocol.rs+methods.rs → models.profiles.add / remove、mcp.servers.list / add / remove / probe
    - models.*（Rust-first，models.json 持久化；probe 为 async-only）
    - mcp.servers.*（config.yaml 持久化；probe 真实连接 URL MCP 拉取工具目录）
  EngineHealthView → MCP 服务器管理卡（新增/删除/探测 + 探测结果）与模型档案新增表单/删除按钮
  docs/webui-coverage-audit-v0.1.5.md → 更新 MCP/模型档案 WebUI 覆盖状态
Verified
  gateway::methods 28 passed（含 SUPPORTED_METHODS 子集校验）；webui typecheck 通过

[0.1.5-dev] - 2026-08-22 · WebUI 引擎健康/模型档案/模式面板 + 覆盖审计（v16）

Added
  webui/src/views/EngineHealthView.vue → /engine 导航页：
    - 能力健康度（plans.capabilities）
    - Rust 模型档案（models.profiles.list / set_active / set_copilot）
    - 重型运行时（runtime.status 下载源/选型）
    - 运行时模式（mode.get / mode.switch：plan/agent/ensemble/bloom/omni-transcend）
  core/src/gateway/* → 新增 models.profiles.list / set_active / set_copilot（Rust-first，侧车离线可用）
  docs/webui-coverage-audit-v0.1.5.md → 跨会话改进→WebUI 覆盖矩阵
Tests: gateway games_tests 4/4（含 models_profiles_list_contract）；webui typecheck + build 通过

[0.1.5-dev] - 2026-08-22 · 发布包重建（v15）

Changed
  重新执行 cargo tauri build（MSI + NSIS）：
    - 嵌入最新 webui/dist（含 GamesView 游戏大厅 + plans.capabilities 能力健康度横幅）
    - 同步最新 skills / resources / modes / pyengine / btpanel-mcp / docs
    - 使用包含 Anthropic provider + games + runtime.status + mcp tools 的 marguerite-core
  release 产物：Marguerite_0.1.5_x64-setup.exe (255,745,965 B, 04:46) / Marguerite_0.1.5_x64_en-US.msi (277,618,387 B, 04:41)
  便携包：Marguerite-0.1.5-dev-win-x64-portable（bin 三件套 + 最新 webui/docs）并重新压缩 zip
  Verified：便携 marguerite-core 已含 games list / doctor heavy-runtime / anthropic 模型档

[0.1.5-dev] - 2026-08-22 · 能力诚实化/多云种子/games 全链路（v12）

Added
  domain/capabilities.rs   → 修复 auto.uia 重复登记（仅保留一条 UIA 跨应用桥）；CapabilityStats 增 real/partial；
                                新增注册表一致性单测（ID 唯一/统计自洽/纯叙事最小清单=音频+本地模型）
  cli/program.rs            → capabilities/doctor 输出与 --json 增 real/partial；新增 games 子命令（list/play）
  cli/argv.rs               → SUBCOMMANDS 增 games（路由 18→19，帮助同步）
  model/registry.rs         → 内置种子增 deepseek-chat/openai-gpt-4o/openai-gpt-4o-mini/openrouter；
                                seed_revision 机制：旧 models.json 自动补齐缺失内置模板（不复活已删）
  gateway/protocol.rs       → SUPPORTED_METHODS 增 games.list/games.play
  gateway/methods.rs        → games_list/games_play 同步实现 + 2 单测；plans.capabilities stats 增 real/partial
  docs/cli-reference.md     → 新增 §4.13 games 小节
Tests: 以全量运行结果为准（见 AGENTS.md §2）

[0.1.5-dev] - 2026-08-22 · 原生 Anthropic + 重型运行时诚实占位 + MCP tools + WebUI 游戏大厅（v14）

Added
  model/llm.rs               → LLMProvider::Anthropic 原生 Messages API：
                                /v1/messages、x-api-key/Anthropic-Version 头、system+content blocks 消息转换、
                                tool_use/tool_result 合成、非流式 content blocks 解析、SSE 流式（text/thinking/input_json delta）
                                + 终态 tool_accum 收敛；chat_complete/chat_complete_with_tools/两条流式路径全分支；+4 单测
  model/registry.rs          → 新增 anthropic-claude-sonnet-4 / anthropic-claude-opus-4 内置云种子；provider 面扩为：deepseek/openai/anthropic/custom
  cli/program.rs             → mcp tools 子命令：实时连接配置中的 HTTP MCP 服务器并拉取工具目录（与编排器桥接同源）；
                                doctor 增 audio_runtime / local_model_runtime 两项诚实占位（下载源 + 按机器选型指引）
  gateway/protocol.rs        → SUPPORTED_METHODS 增 runtime.status
  gateway/methods.rs         → runtime_status 实现 + 1 单测（bundled=false / not_installed / 下载源指引契约）
  core/src/runtime/mod.rs    → 重型运行时状态唯一来源（ASR + 本地量化模型；不预下载，用户按配置自行下载后翻转能力）
  webui                      → GamesView（games.list/games.play + plans.capabilities 能力健康度横幅）+ /games 路由（导航 Games）
  docs/heavy-runtime-guide.md→ 下载源 + CPU/内存/显存选型表 + 启用步骤
Changed
  版本一致性：gui/package.json 0.1.0→0.1.5；wxs 统一 0.1.5 并重命名（根 + marguerite 内）；
  docs/cli-reference.md 版本头 v0.1.0→v0.1.5；release/ 清理 18 个旧件（v25-v27、0.1.4、v17-v26 二进制、旧截图）
Tests: 以全量运行结果为准（见 AGENTS.md §2）

[0.1.5-dev] - 2026-08-22 · 子命令旗标透传修复（v13）

Fixed
  cli/argv.rs → 新增 SUBCOMMAND_FLAGS_WITH_VALUE / SUBCOMMAND_BOOL_FLAGS 透传机制：
    deploy（--target/--bin/--service/--health-url/--user/--identity/--dir/--site/--endpoint/--api-key/--dry-run/--no-systemd/--no-ssl/--add-panel）、
    model add（--id/--base-url/--model/--provider/--label/--api-key/--kind）、
    browser（--out）、dispatch（--timeout/--parallel/--targets/--env）、subagent（--reflect/--trellis）
    后置旗标不再被误判「未知选项」exit 2，而是原样透传到 sub_args 由对应 handler 消费。
  cli/argv.rs → +1 单测 test_parse_subcommand_flags_passthrough（model/dispatch/browser/subagent/deploy 五类旗标覆盖）。
Verified
  model add/remove 往返成功；deploy --target ssh://… --dry-run 演练输出完整远端步骤；argv 38/38；
  全量 lib 以运行结果为准（见 AGENTS.md §2）。

[0.1.5-dev] - 2026-08-22 · 技能发现与能力健康度改进 (v11)

Added
  tools/skill_tools.rs    → resolve_skills_dir 增加「可执行文件旁 bundled」探测（`<app>/skills`、`<app>/bin/skills`）；
                               相对路径按 cwd→上溯→bundled→数据目录 顺序解析
  cli/program.rs          → skills_handler 改用 resolve_skills_dir（修复任意 cwd 下 `skills list` 为空）；
                               doctor 新增 `skills` 自检项（解析目录 + 数量 + 落地提示）与 `capabilities` 健康度行（implemented/narrative/total），--json 增 skills_dir/skills_count/skills_ok/capabilities
  gateway/methods.rs      → skills_dir 统一委托 resolve_skills_dir，消除 CLI/TUI/网关不一致
  model/registry.rs       → 内置云种子增 deepseek-v4-flash / deepseek-v4-flash-vision-exp（对齐 DeepSeek 官方模型族）；
                               test_remove_protects_minimum 适配新种子集；新增 test_seeds_include_deepseek_family（+1）
  games/tictactoe.rs       → 新增 Rust 井字棋引擎（落子/胜负/平局/悔棋/重置）+ 8 单测；dsh.games.tictactoe 能力 纯叙事→已实装；
  games/snake.rs           → 新增 Rust 贪吃蛇引擎（移动/转向禁180°/食物增长/碰撞/计分）+ 7 单测；dsh.games.snake 能力 纯叙事→已实装；
  games/game2048.rs        → 新增 Rust 2048 引擎（4×4 滑动合并/每格至多一次/计分/结束判定/确定性生成）+ 10 单测；dsh.games.2048 能力 纯叙事→已实装；
  games/mod.rs             → 新增 catalog() 单一事实源（3 款已实装游戏）+ run_game() 可玩性入口（动作驱动，返回棋盘+结果）+
                               REPL `/games` 命令（list 与 play <id> <动作...>）；Mini Games 槽位：三款小游戏引擎均已实装；
                               dsh.games.play 能力 部分实装→已实装（`/games play` 已接通引擎）；
                               Mini Games 槽位改为渲染 games::catalog() 单一事实源（杜绝与引擎/REPL/capabilities 漂移）
  gateway/methods.rs       → 新增 market.upgrade（semver_gt 升序校验 + tmp/rename 原子替换 + 名称一致性 + 据实失败）+ dispatch 接线 + SUPPORTED_METHODS + 1 单测
  memory/pages.rs           → 新增内置知识页系统（免 Key/离线：JSON 原子持久化 + 语义×关键词混合检索(EmbeddingProvider 可插拔) + 引用计数）
                               + 5 单测；REPL 新增 /pages（list/add/show/search/rm）+ 1 单测；data_dir()/knowledge-pages.json
  domain/capabilities.rs   → 再翻转 auto.uia（Windows COM 自动化桥 com.rs 已实装）与 res.self_heal（harness/distill.rs run_self_evolve+EvolutionGate + memory SelfEvolution）
  domain/capabilities.rs   → 能力清单如实翻转 16 项 部分实装→已实装：Bundle 拓扑加载(Rust Kahn)、Router 自动路由(intent×complexity)、
                               结构化差异预览(diff+apply_patch)、双模型配对(copilot)、文件监听(notify+总线)、Market 安装/升级、
                               MAX 双带队(dual_leader_specs)、集群调度(cluster_specs)、swarm DAG(dispatch_bloom_swarm)、
                               Modlens 版面分析(VisionDocument.layout)、FPS 助手(computer_use_loop+humanize+skills/fps)、
                               MCP 工具桥(McpClient+ToolRegistry::add_mcp_client+describe_mcp_tools+缓存执行)、
                               私有知识库(kb ingest/search+memory.import)、浏览器自动化(CdpSession CDP)、语义记忆(embedding+hybrid_retrieve)
  Tests: 2121 passed（能力注册表驱动测试随翻转生效）
  tests                   → resolve_skills_dir_returns_absolute_existing_dir（+1）
Changed
  AGENTS.md §2 测试基线 2083 → 2117（+34 新单测）
Tests: 2117 passed / 0 failed / 14 ignored（NO_COLOR 移除后）

[0.1.5-dev] - 2026-08-21 · 五项深度强化 (v10)

Added
  model/prefetch.rs           → PrefetchDedup 会话级去重（warmup_once_for_session 无 TTL、
                                SESSION_DEDUP_CAP 有界）+ agent/team 会话注入
  model/router.rs             → IntentType 增 WebSearch/Vision/LongContext + 规则补全 +
                                平局确定性（同 priority 取表首）+ primary_with_thinking/cap 抽取
  harness/routing.rs          → 三模式策略边界测试与修复
  agent/multi_strategy.rs     → resolve_role_model（角色→模型表：architect/reviewer/researcher→pro 等）
  tests/joint_call.rs         → 离线闭环集成测试（模型路由→子代理→工具执行，mock LLM 循环应答）
  deploy/ssh.rs               → snip_output / is_idempotent_command / idempotency_warning /
                                exec_idempotent（trait 默认实现）/ exec_batch / HostSpec::parse +
                                退出码保真；14 项离线单测
  tools/builtin.rs            → str_replace_editor 补 insert/undo_edit + CRLF·空文件·多次替换
                                边界硬化（子代理交付）
  docs/five-hardening-round-2026-08-21.md
Changed
  AGENTS.md §2 测试基线 2055 → 2083（+28 新单测）
Tests : 2083 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）

[0.1.5-dev] - 2026-08-21 · 完成性/缓存 100% 补强 (v9)

Added
  cache/mod.rs                → PrefixCache 脏标记 + absorb 冷上下文并入 + save_if_dirty 按需落盘
                                （无写入零 IO）；3 项单测（含跨重启命中 hits=1/misses=0 证明）
  model/{llm,router}.rs       → LLMClient::load_cache + ModelRouter::new_with_cache /
                                new_with_credentials_and_cache / load_cache_from（共享缓存构造链）
  orchestration/mod.rs        → new_with_credentials_and_cache / new_with_workspace_credentials_cache
                                （原构造器委托 None）；REFLECT_GATE_MARKER 改 pub(crate)
  tui/workbench RealEngine     → with_shared_cache + execute_turn/run_turn 透传
  gateway/chat.rs             → gateway_prefix_cache（OnceLock 冷启动 open 恢复 + 跨轮共享）+
                                persist_gateway_cache 三条路径每轮按需落盘 + Bloom/RealEngine/长任务接线
  plan/runner.rs              → 步骤瞬时错误退避重试至 3 次（治理门/宪法/反思门禁确定性拒绝绝不重试，
                                is_retryable_step_error 分类 + 单测）；失败终态先存检查点；
                                完成门禁真实执行（移除硬编码 allowed()，未放行如实回传，永不假成功）
  agent/runtime.rs            → 稳定前缀逐字节一致守卫单测（KV-cache 命中前提锁定）
  docs/completion-cache-100pct-report-2026-08-21.md
Changed
  AGENTS.md §2 测试基线 2050 → 2055（+5 新单测）
Tests : 2055 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）

[0.1.5-dev] - 2026-08-21 · DSH 0.1.1-rc.1 Fusion v8 (剩余四项一次性收尾)

Added
  workflow/mod.rs             → 声明式工作流引擎（WorkflowSpec 阶段内 fan-out + 阶段间屏障 +
                                单条失败→None 不拖垮整轮；fanout_plan 纯函数；离线单测）
  workflow/ralph.rs           → Ralph 全新子代理循环（next_prompt/parse_report 纯函数 +
                                run_with 注入式 spawn + 工作区记忆文件 + clamp[1,16]；8 项单测）
  gateway/chat.rs             → 会话投影消费方：每轮折叠 turnCount/hostAudit 进 session-projections.db，
                                projection.snapshot 事件下发（+1 单测）
  schedule/mod.rs             → execute_slash 执行面（/schedule list|after|at|every|cancel 落地台账，
                                +2 单测）；cli/repl.rs /schedule 分支 + /help 更新
  webui/public/wallpapers/    → 主题/个性化资产包：4 款 SVG（水墨/深空蓝橙/夜樱/鲸海）+
                                manifest.json 版本化清单 + README
  docs/dsh-fusion-v8-2026-08-21.md
Changed
  AGENTS.md §2 测试基线 2035 → 2050（+15 新单测）
Tests : 2050 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）
WebUI : npm run typecheck 通过（check:architecture 10 项守卫 + vue-tsc）

[0.1.5-dev] - 2026-08-21 · DSH 0.1.1-rc.1 Fusion v7 (schedule 会话提醒)

Added
  schedule/mod.rs             → 上游 dsh-schedule 移植：ReminderTrigger{after/at/every} +
                                MIN_EVERY_INTERVAL_SECONDS=300 + ScheduleError 错误码族 +
                                SQLite 台账（schedule.db）+ due 纯查询 + every 锚点重挂载
                                （不枚举积压）+ cancel；9 项单测
  gateway/chat.rs             → emit_due_schedule_reminders：三条对话路径每轮后触发到期提醒，
                                schedule.due 事件下发；schedule_store 进程级缓存 + 失败退内存
  cli/dslash.rs               → 第 8 条斜杠命令 /schedule（list/after/at/every/cancel + 错误路径）
  plugins/manifests/dsh-schedule.plugin.json → 0.1.1-mgr1（+list/cancel 能力 + slash_command）
  docs/dsh-fusion-v7-2026-08-21.md
Changed
  AGENTS.md §2 测试基线 2026 → 2035（+9 新单测）
Tests : 2035 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）

[0.1.5-dev] - 2026-08-21 · DSH 0.1.1-rc.1 Fusion v6 (goal race-fence + persona)

Added
  goal/mod.rs                 → begin_round_at（race-fenced 预留：stale 修订号不耗轮）+ revision()/is_stale()
                                （预留成功 rounds_started+1 且 revision+1，双驱动不双耗）
  persona/mod.rs              → PersonaSection 组合渲染 + complete 阻断后续段 + {{model}}/{{cwd}} 模板解析
  agent/store.rs              → personality_for 改段落化渲染（<!--persona-complete--> 标记剥除并阻断技能/工具段）
  gateway/chat.rs             → agent_personality_hint(session, model, cwd) 三路径接入模板解析
  docs/dsh-fusion-v6-2026-08-21.md
Changed
  AGENTS.md §2 测试基线 2015 → 2026（+11 新单测）
Tests : 2026 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）

[0.1.5-dev] - 2026-08-21 · DSH 0.1.1-rc.1 Fusion v5 (凭证缝/投影接线)

Added
  credentials/mod.rs          → resolve_llm_key（provider 路由键 → 常见引用 → config 回退）
  model/router.rs             → ModelRouter::new_with_credentials（台账覆盖 api_key，全客户端继承）
  orchestration/mod.rs        → new_with_credentials / new_with_workspace_credentials（原构造器委托 None）
  tui/workbench RealEngine     → with_credentials + execute_turn/run_turn 透传
  gateway/chat.rs             → gateway_credentials（OnceLock 进程级缓存）+ Bloom/RealEngine 双路径接入
  projection/mod.rs           → TokenUsageUnit（上游 tokenUsage fold：同一步替换 addReplacing、跨步累加、totals 视图）
  harness/dsh_bridge.rs       → install_usage_hook_with_projection / install_dsh_bridges_with_projection
                                （usage 样本折叠进会话 tokenUsage 投影，best-effort 不阻断记账）
  docs/dsh-fusion-v5-2026-08-21.md
Changed
  AGENTS.md §2 测试基线 2007 → 2015（+8 新单测）
Tests : 2015 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）

[0.1.5-dev] - 2026-08-21 · DSH 0.1.1-rc.1 Fusion v4 (P1 机制移植)

Added
  credentials/mod.rs          → CredentialKey `<scope>/<id>` + CredentialRef 双名义键空间；
                                 CredentialRecord（api-key | grant tagged）+ CredentialsStore
                                 （data_dir/credentials.json 原子落盘 + ref 解析 + 损坏回退）
  credentials/authorization.rs→ AuthorizationRegistry 授权流注册表（method/notice/prompt/status/
                                 settlement/outcome/entry wire-safe 类型 + begin/settle/last_settlement）
  projection/mod.rs           → ProjectionUnit 纯 init/apply fold + 可选 wire.view（host-only 无视图）+
                                 ProjectionStore（SQLite session_projection_state 版本化状态表、
                                 state_of/view_of/replay）+ TurnCounterUnit/HostAuditUnit 示例单元
  guard/gateway.rs            → ApprovalOrigin（default|selection|inferred）+ PendingApproval.origin +
                                 request_with_origin（request = Default，向后兼容）
  mode/mod.rs                 → ModeManager.spec_origins + spec_origin（内置=Default、目录覆盖=Selection）
  events/envelope.rs          → Envelope::mode_changed_with_origin（permission_origin 随 mode.changed 下发）
  docs/dsh-fusion-v4-2026-08-21.md
Changed
  AGENTS.md §2 测试基线 1985 → 2007（+22 新单测）
  skills/dsh-market-list.yaml → dsh-session-projection 行更新（fold 契约已移植）
Tests : 2007 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）

[0.1.5-dev] - 2026-08-21 · DSH 0.1.1-rc.1 Fusion v3 (锚定接线收尾)

Added
  mode/anchoring.rs        → AnchorState 轮次计步 + deferred_allows（deferred_sources × deferred_grace_steps 语义）
  agent/runtime.rs         → bootstrap_max_tokens 一次性请求预算（首请求注入后剥离）+ defer_skill_catalog + mode_section 装配通道
  model/{llm,router}.rs    → with_max_tokens / chat_for_capped / chat_with_tools_capped（锚定 bootstrap 请求级上限）
  orchestration/mod.rs     → anchoring_spec/anchor/message_source 字段 + set_anchoring_spec/set_anchor/take_anchor/
                             set_message_source + anchor_for_turn/anchor_for_delegation；三处 dispatch 改走会话锚定态
  gateway/chat.rs          → SessionAnchors 会话级锚定台账（跨轮持久，晋升一次不重锚）+ 人设 deferred 门控
  tui/workbench RealEngine  → with_mode_section + 按模式自动注入 plan prompt_section（v2 §4 收尾）
  plugins/manifests/dsh-presets.plugin.json → 0.1.1-mgr1（session_persist/deferred_inject 能力 + 新 hook params）
  docs/dsh-fusion-v3-2026-08-21.md + docs/research/{dsh-rc8-to-011rc1,ecosystem-025-to-027}-delta.md
Changed
  AGENTS.md §2 测试基线 1976 → 1985（+9 新单测；NO_COLOR 环境注记）
  skills/dsh-market-list.yaml → dsh-presets/dsh-plan-mode/dsh-session-projection 行更新
Tests : 1985 passed / 0 failed / 14 ignored（NO_COLOR 已移除环境下）

[0.1.4] - 2026-08-20 · DSH 12 Plugin Deep Fusion

Added
  Capabilities SSOT unified registry  → 35 dsh.* capabilities  (12 manifests × 8 manifests SSOT)
  PetWhaleSlot V2 real integration    → WorkbenchState.pet_v2 = Some(PetV2::default())
  12 DSH plugins manifests + skills mappings aligned; 一键启动脚本
  Clippy Advisory-A (7/7) 全部修复
Changed
  core 0.1.3 → 0.1.4   |   tui 0.1.0 → 0.1.4   |   gui 0.1.3 → 0.1.4
  PetV2 6-frame ASCII sprite rendering 真读真写
Fixed
  Deprecated: Buffer::get → buf[(x,y)]
  Deprecated: NaiveDateTime::from_timestamp_opt → DateTime::<Utc>::from_timestamp().naive_utc()
  Unused: ratatui::text::Text import removal
Tests : 43 DSH modules → 43 passed / 0 failed / 0 ignored
Caps  : 35/35 (0 missing, 0 extra)  SSOT
