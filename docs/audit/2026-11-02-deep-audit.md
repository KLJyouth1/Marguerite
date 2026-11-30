# Marguerite 深度缺陷审计（2026-11-02）

> 只读审计：**未改任何源码**，未 commit/stash/切分支，未触碰并行会话正在改的文件，自起进程已登记待收尾。
> 结构化清单：`audit-findings.json`（历史标识 `b6ab2b6b:docs/audit/audit-findings.json`）（27 条，含 id / 类别 / 严重度 / 证据 / 模块 / 修复建议 / 工作量）。

## 0. 结论先说

**最该先修的三个（按"修完立刻少多少坑"排序）**

1. **AUD-01 `media` 工具会 panic**（P0）。`slideshow` / `concat` 被写进工具 schema 的 `enum`（模型看得到），白名单也放行，但分派 `match` 里只有 4 个动作，末尾 `_ => unreachable!()`。
   只要模型选了这两个动作之一，**工具调用整体崩掉**。同文件的 `slideshow_args` / `video_concat_args` / `concat_manifest` 都已写完 —— 这是"做了一半"，不是"没做"。
   [`core/src/tools/media.rs:653`](file:///d:/Downloads/Marguerite/core/src/tools/media.rs#L653) · [:918](file:///d:/Downloads/Marguerite/core/src/tools/media.rs#L918) · [:1100](file:///d:/Downloads/Marguerite/core/src/tools/media.rs#L1100)
2. **AUD-03 `codeintel` 在 Windows 上永远打不开索引库**（P1）。`canonicalize()` 产出 `\\?\D:\…`，文件名清洗只替换 `\ / :` 和空格，**`?` 留在文件名里**（Windows 非法字符）。运行时实测报 `unable to open database file: …\idx___?_D__Downloads_Marguerite.db` —— 符号骨架 / repo map / 代码检索整族恒失败，而错误只回一句字符串，界面上看不出根因。
   [`core/src/codeintel/mod.rs:27`](file:///d:/Downloads/Marguerite/core/src/codeintel/mod.rs#L27) · [`core/src/codeintel/index.rs:228-232`](file:///d:/Downloads/Marguerite/core/src/codeintel/index.rs#L228-L232)
3. **AUD-02 渠道页永远空，而且降级理由在撒谎**（P1）。侧车已经连上（网关日志："双引擎模式：Python 侧车 + WS 桥接入完成"），但 `channels.status` 实测回
   `{"channels":[],"degraded":true,"degradedReason":"sidecar_unavailable: Rust 无渠道适配器…"}`。
   `RUST_FIRST` 让 Rust 桩恒抢答，侧车更完整的实现永不执行；前端只读 `channelsData.channels`。这一条台账早就记了（W0），**本轮第一次拿到运行时证据**。
   [`core/src/gateway/methods.rs:376-378`](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs#L376-L378) · [:2457-2472](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs#L2457-L2472) · [截图](file:///c:/Users/Administrator/.trae-cn/assistant/2026-11-02/deep-audit/work/shots/channels.png)

**问题密度最高的三个模块**

| 排名 | 模块 | 条数 | 最重的一条 |
|---|---|---|---|
| 1 | `webui/src/views/*`（54 个页面） | **10** | 专家中心 / 任务记录三个主按钮静默吞错（AUD-09/10） |
| 2 | `core/src/gateway/*` | **4** | 渠道降级桩恒抢答（AUD-02） |
| 3 | `core/src/{context,memory,model,skills}` 的 feature-gated 模块 | **4**（覆盖 7 个模块） | 7 个 `feature_enabled()` 零行为门控（AUD-05） |

## 1. 方法（四路并行，全部留证）

| 路 | 做法 | 产出 |
|---|---|---|
| 静态信号 | 全仓 grep `TODO/FIXME/占位/未实现/degraded/#[ignore]`；`feature_enabled()` 定义↔调用点对账；配置字段反查读取点 | 11 处定义 vs 3 处调用；`#[ignore]` 全仓仅 2 条且都有理由（TUI/CLI 零静默跳过） |
| 结构检查 | 组件 props/emit 反查、空实现函数体、`docs/plans/**` 承诺逐条对照 | 计划侧：桌面套件/小程序/line 主力链路**真接通**；记忆增强 P1-1~P1-8 全未实现；N2 局域网未实现 |
| 运行时实测 | 隔离网关 `:18898`（`MARGUERITE_CONFIG_DIR` 指向临时目录）+ Vite `:5185`，Playwright 逐路由采样 | **59 条路由全量**，`routes.json` 记录每页 RPC 方法名/错误、console error、4xx/5xx、截图 |
| 交互深挖 | 23 次真实点击 + 设置 22 个分区遍历 + 移动端 390 六页 + 键盘 18 个 Tab 停点 + WS 直连打 22 个 RPC | `interactions.json` / `ui-extra.json` / `methods.log` |

**未抢端口**：18790 上是用户的 `marguerite-gui.exe`（PID 12744），全程没碰。自起网关 18898 + dev server 5185 仅本审计使用。

## 2. 分级清单（摘要，逐条证据见 JSON）

### P0（1 条）
- **AUD-01** `media` 工具的 `slideshow`/`concat` → `unreachable!()` panic。

### P1（11 条）

| id | 一句话 | 证据锚点 |
|---|---|---|
| AUD-02 | 渠道三方法恒被 Rust 桩抢答，`sidecar_unavailable` 与事实相反 | 运行时 WS 实测 + [methods.rs:2457](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs#L2457) |
| AUD-03 | codeintel 索引库文件名含 `?`，Windows 恒开不了 | 运行时 `codeintel.status` + [index.rs:228](file:///d:/Downloads/Marguerite/core/src/codeintel/index.rs#L228) |
| AUD-04 | 自动化 Report/Distill/Custom 恒 Success、"占位完成" | [automation/mod.rs:313](file:///d:/Downloads/Marguerite/core/src/automation/mod.rs#L313) |
| AUD-05 | 7 个 feature-gated 模块零行为门控（压缩策略/双时态/投影/能力矩阵/prompt 契约/缓存审计/技能调用策略） | 全仓 `feature_enabled()` 定义 11 / 调用 3 |
| AUD-06 | Bloom 三个配置项保存并发布快照，零读取 | [onboarding.rs:646](file:///d:/Downloads/Marguerite/core/src/gateway/onboarding.rs#L646) |
| AUD-07 | Guard 四道开关只写配置；生产构造用 `Default::default()` | [chain/executor.rs:189](file:///d:/Downloads/Marguerite/core/src/chain/executor.rs#L189) |
| AUD-08 | 设备孪生 props 永不传入 ⇒ 永久演示数据 | [DeviceTwinStage.vue:108](file:///d:/Downloads/Marguerite/webui/src/components/device-twin/DeviceTwinStage.vue#L108) |
| AUD-09 | 专家中心三个按钮 `catch {}` 静默 | [ExpertCenterView.vue:596](file:///d:/Downloads/Marguerite/webui/src/views/ExpertCenterView.vue#L596) |
| AUD-10 | 任务记录删除失败只 `console.warn` | [SessionsView.vue:632](file:///d:/Downloads/Marguerite/webui/src/views/SessionsView.vue#L632) |
| AUD-11 | 10 个页面零 i18n（含 Control Center / Fleet / App Control 等一级导航页） | 逐文件 `useI18n`=0、`t(`=0 |
| AUD-12 | 移动端 390 用量表右边界 742px，无横向滚动，列被裁 | 实测几何 + [截图](file:///c:/Users/Administrator/.trae-cn/assistant/2026-11-02/deep-audit/work/shots/m390-_usage.png) |

### P2（15 条）

| id | 一句话 |
|---|---|
| AUD-13 | `SandboxView.vue` 361 行，路由里零命中（死页） |
| AUD-14 | `/formation` 已上线但四面板全 mock、零 RPC |
| AUD-15 | Changelog 硬编码 v0.3/2026-07-06，实际 0.2.20 |
| AUD-16 | 控制中心"4 端心跳"是构造值（Web 恒亮、GUI/TUI 恒灰） |
| AUD-17 | `island-game` 每次加载发 `game.status`（后端不存在）⇒ 两条 METHOD_NOT_FOUND |
| AUD-18 | `/settings/:section` 未知分区静默回落到 Model Service |
| AUD-19 | `MARGUERITE_LEGACY_UI=0` 仍然进旧 UI（`is_ok()` 判存在不判值） |
| AUD-20 | `dream.cadence_ms` / `model_routing.fixed_model` / `cross_provider_tiers` 无运行时消费者 |
| AUD-21 | `docs/cli-reference.md` 只写 13/20 子命令；仍宣称 egui 桌面、无 Web 端 |
| AUD-22 | 契约钉版文档与代码冲突（`label` 名、`taskBall.notify`、`pending` 三处口径） |
| AUD-23 | 首 18 个 Tab 停点无侧栏导航、无 skip-link |
| AUD-24 | 同一操作两套名词：`aria-label` "Delete session" vs 弹窗 "Delete task" |
| AUD-25 | 小程序空输入点 Scaffold/Diagnose 无任何反馈 |
| AUD-26 | 无壳窗口路由在 web 平台回落 404（meta 却宣称 web+desktop） |
| AUD-27 | `goal.*` 未知子方法回私有码 `GOAL_UNKNOWN_METHOD`，与其它前缀不一致 |

## 3. 运行时实测：整体面上还不错，坑集中在"有壳无芯"

**59 条路由全部连上 WS 且无 4xx/5xx、无未捕获 pageerror。** 唯一 2 条 RPC 错误是 `game.status`（AUD-17）。

值得记录的好消息（避免下一轮重复怀疑）：
- 导出/刷新/新建弹窗这类主流程**都是真通的**：任务导出真的下载了 `marguerite-sessions-20261102-154045.json`，用量导出真的下载了 `Marguerite-usage-7d-cny7.25.csv`，定时"Add automation"真的开出 NEW SCHEDULE 表单，技能"Create skill"真的开出表单。
- 设置 22 个分区逐个点开**全部渲染**（Connection…Advanced + 扩展组 8 个 CTA 都带 URL 落地）。
- 前端 "调了但两侧都没有" 的字面量方法为 **0**，但存在一个绕过契约检查的探针（AUD-17）——`check-rpc-contract.mjs` 只认 `rpc.call('X')`，`safeCall('game.status')` 在它视野外。

反面清单（点了确实没反应 / 反应是假的）：
- 小程序空输入 Scaffold/Diagnose：无校验、无 toast（AUD-25）。
- 专家中心保存/删除：失败静默（AUD-09）。
- 任务删除：失败静默（AUD-10，确认框本身正常）。
- 控制中心心跳、Changelog 版本、"plans.capabilities 暂未实现 quadrants"（后者是**诚实披露**，不算缺陷）。

## 4. 热区表（按问题密度排序，决定先修哪里）

| 模块 | 密度 | 条数 | 修它的性价比 |
|---|---|---|---|
| `webui/src/views/*` | 10 / 54 页 ≈ 18.5% | 10 | 多为 S 级（补 toast、补 i18n、改 meta、接 props），一次 PR 能清掉一半 |
| `core/src/gateway/*` | 4 | 4 | 渠道那条要三步走（对齐形状→翻优先级→A/B），其余三条是 S |
| `core/src feature-gated` | 7 模块 / 11 定义 | 4 | 单个 S，但需要一次产品拍板"接还是删" |
| `core/src/{codeintel,automation,guard}` | 3 | 3 | codeintel 一条 S 即可救活整族 |
| `webui/src/{router,components}` | 4 | 4 | 全是 S |
| `docs/*` | 2 | 2 | 纯文案，S |

**建议修复顺序**：AUD-01（P0，5 行）→ AUD-03（S，救活 codeintel 全族）→ AUD-02（M，用户可见最高）→ AUD-09/10/25（S×3，把"点了没反应"一次清掉）→ AUD-05 的产品拍板。

## 5. 没覆盖到的范围（诚实边界）

1. **未跑 `scripts/verify.sh --clean --all`**：本次是只读审计，不改码，故不触发完成门禁。全量测试基线仍以仓库文档 2026-11-01 那次为准，未复测。
2. **TUI / CLI 的运行时没实测**：只做了静态核对（`#[ignore]` 全仓 2 条、F 轴台账已覆盖 16 项）。TUI 需要真实终端交互，本轮未起。
3. **pyengine 深挖只到"两个配置键零引用"层级**（`archive_after_minutes` / `stale_after_days`，未亲验，故未入 JSON）。渠道适配器出站行为未真发消息验证。
4. **桌面（Tauri）专属面未实测**：`/pet-overlay` / `/task-overlay` / `/conversation-float` 只在 web 平台打开过（因此 AUD-26 是 web 侧结论）；Tauri 悬浮窗的真实首帧问题属并发会话正在处理的既有缺陷。
5. **并发会话影响**：仓库起步时 **354 个 dirty 路径**，审计期间 `webui/src/views/TopbarStatusBand.vue` 仍在被改。首测出现的 `ReferenceError: withExtras is not defined` **两次 9 秒重测均未复现、全仓 grep 为 0**，判定为编辑中途的瞬时坏模块，已排除（见 JSON `excluded`）。
6. **未构造真实失败**：删除/保存的失败路径是用读码定的，没有把后端打成 500 去复现 toast 缺失（避免污染用户数据）。
7. **性能与内存未测**：移动端冷加载首测 3.8s 还在 boot splash（9s 正常），只作观察记录，未做性能归因。

## 6. 本轮收口（2026-11-02「开关与配置诚实性」修复）

| 原条目 | 处置 | 证据 |
|---|---|---|
| AUD-05 7 个 `feature_enabled()` 零行为门控 | **删除假开关**：移除 7 个 `FEATURE_ENV` / `feature_enabled()`，模块保留为纯库并在文档注明「尚未接线，不提供开关」 | `core/src/{context,memory,model,skills}` 对应模块头注释；`scripts/check-setting-readpoints.py` 不把它们列为设置开关 |
| AUD-06 Bloom 三个字段零读取 | **接线 + 双写**：`onboarding.ensemble.configure` 改列 `PY_FIRST`（在线由侧车写 `llm_ensemble.*`），成功后 Rust 镜像 `bloom.*`；离线 `config.get` 回读镜像 | `gateway/methods.rs`（PY_FIRST + `mirror_onboarding_configure`）、`gateway/onboarding.rs`、`gateway/config.rs` |
| AUD-07 Guard 四道开关只写配置 | **接线**：`ChainExecutor::new_with_guard` 接收 `config.guard`，CLI 生产构造点传入；纠错循环同源注入 | `core/src/chain/executor.rs`、`core/src/chain/cli.rs`，回归测试 `c6_guard_config_from_settings_is_injected` |
| AUD-08 设备孪生 props 永不传入 | **接线**：组件直接调 `devices.list` 取 `configured` / 实体数；未配置时如实显示「演示数据」，失败显示「设备读取失败」 | `webui/src/components/device-twin/DeviceTwinStage.vue` |
| AUD-20 `dream.cadence_ms` / `model_routing.fixed_model` | **删除死字段**（全仓零读取，且无 UI） | `core/src/persistence/config.rs`、`gateway/config.rs` |
| AUD-20 `model_routing.cross_provider_tiers` | **接线**：`onboarding.router.configure` 改列 `PY_FIRST`，由侧车消费 `squilla_router.cross_provider_tiers`；Rust 保留离线镜像 | `gateway/methods.rs`、`gateway/onboarding.rs`、`pyengine/.../selector_override.py` |

新增门禁：`scripts/check-setting-readpoints.py` + `scripts/setting-readpoints.json`，
对 `config.patch` 接受的每个布尔键强制登记读取点，未登记的新开关直接失败；
已接入 `verify.sh --core`。

**删除开关的同步清理（2026-11-02 补）**：7 个假开关删除后，`parse_flag` / `FEATURE_ENV`
在 4 个模块的过期测试里留下引用——`memory/temporal.rs`（原 L499-L511）、
`memory/projection.rs`（原 L583-L594）、`model/capability_matrix.rs`（原 L1362-L1370）、
`model/prompt_contract.rs`（原 L1455-L1463）。这些测试只验证已删除的开关解析，
已删除并记录理由；`compaction_policy.rs` / `prompt_cache_audit.rs` / `invocation_policy.rs`
复扫为 0 引用。`setting-readpoints.json` 新增 `deleted_symbols` 轴，源码（注释与文档除外）
出现任一被删开关名、`parse_flag`、`FEATURE_ENV`、`cadence_ms`、`fixed_model` 即失败，
`--self-test` 会故意放一个悬空引用证明能被拦下。
