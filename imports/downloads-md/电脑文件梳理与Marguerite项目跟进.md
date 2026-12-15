# 电脑文件梳理与 Marguerite 项目跟进报告

- 设备：PC-20251119NMQF（Windows 11 Pro x64，用户 Administrator）
- 采集时间：2026-11-27 14:58–15:10（Asia/Shanghai）
- 方式：全程**只读**（仅枚举、读取、git 查询），未删除、移动或修改任何文件
- 单位标注：卷容量为十进制 GB（磁盘 API 原值）；目录/文件体积由字节换算并四舍五入

---

## 一、磁盘与主要目录占用

### 1. 三个卷

| 卷 | 文件系统 | 总容量 | 已用 | 剩余 | 剩余占比 |
|---|---|---|---|---|---|
| C:\ （Win 11 Pro x64，系统盘） | NTFS | 486.5 GB | 460.0 GB | 26.5 GB | 5.5% |
| D:\ | NTFS | 512.1 GB | 456.4 GB | 55.7 GB | 10.9% |
| E:\ （西数 WD Green SATA SSD） | NTFS | 1000.2 GB | 853.8 GB | 146.4 GB | 14.6% |

C 盘已接近写满（剩余 5.5%），D 盘次之。

### 2. 用户目录（C:\Users\Administrator）

| 目录 | 体积 | 文件数 |
|---|---|---|
| Desktop | 0.21 GB | 868 |
| Documents | 1.34 GB | 97,374 |
| Downloads | 2.78 GB | 42,347 |

### 3. D 盘根目录（本轮实测到的目录，按体积降序）

| 目录 | 体积 | 文件数 | 说明 |
|---|---|---|---|
| Downloads | 108.4 GB | 632,825 | 最大占用；含 Marguerite 等多套项目 |
| cargo-target | 64.3 GB | 85,312 | Rust 编译产物 |
| Documents | 13.2 GB | 44,760 | |
| cargo-targets | 10.9 GB | 4,364 | Rust 编译产物 |
| caches | 3.7 GB | 103,903 | 缓存 |
| BaiduNetdisk | 2.03 GB | 1,062 | |
| d | 2.00 GB | 56,101 | |
| blender-4.5.14-windows-x64 / BlenderTool | 0.94 GB / 0.94 GB | 6,009 / 6,029 | |
| build-snap | 0.95 GB | 44,760 | |
| agent-work | 0.90 GB | 15,829 | |
| deliverables | 0.85 GB | 31 | |
| .pnpm-store | 0.24 GB | 21,641 | |
| Adobe / boardmix / c | 0.15 / 0.12 / 0.01 GB | — | |
| backup、BaiduNetdiskDownload、360Downloads、DingDing、data、.cache 等 | ≈0 | — | 空或近乎空 |

**D 盘根目录散落的小文件**：`gov-build*.log`、`gov-C-r*.log`、`gov-iso-e2e.*`、`tmp_build*.log`、`tmp_clippy*.log`、`tmp_test*.log`、`__cargo_final*.log`、`__webui_build.log`、`temp_err.txt`、`temp_out.txt`、`count_rpc.py`、`scan_session.py`、`Dnscache_Parameters.reg`、`DoH_before.csv`——多为 2026-03～11 的调试/构建日志，属可归档项。

**D 盘 Downloads 子目录（重点）**

| 子目录 | 体积 | 文件数 |
|---|---|---|
| Marguerite | 68.3 GB | 522,122 |
| _Marguerite-archive | 15.8 GB | 1,656 |
| Marguerite-Android | 12.5 GB | 30,976 |
| yolo-ultralytics | 3.81 GB | 34,993 |
| Muse-Canvas | 1.06 GB | 14,535 |
| bench-db-v2 | 0.60 GB | 1 |
| _evoflow-ref | 0.27 GB | 8,810 |
| Marguerite-ERP | 0.20 GB | 10,091 |
| trae2api-cn | 0.05 GB | 2,368 |
| LibTV 系列网页存档（5 个 _files 目录） | 各 0.015–0.025 GB | 共约 1,100 |
| 其余（html、dsh-session-*、meoo_zip_*、yolo-ultralytics_.zip 等） | 少量 | — |

**本轮未取到体积**：D 盘另有约 60 个顶层目录（SteamLibrary、olama-models、llama_cpp、venvs、WPS Office、WeGameApps、Pictures、Netease、Trae CN、marguerite-build-target、marguerite-upgrade-backups-20261123、_marguerite_backup_20261113_2130、marg_backups、marg_personal、mg-acc-stage、mgt-*、modeldrift-e2e、index-sim、e2e-run、Temp、tmp、workspace、wwwroot、var、PhotoRecovery、QQPCMgr、iSlide Tools、Kingsoft/WPS Software 等）在 19 秒时间盒内未扫完，本轮没有它们的体积数据。C 盘与 E 盘只取到卷级容量，未逐目录统计。

### 4. 文件类型分布

**D:\Downloads（108.4 GB、632,825 个文件）**——按数量：

.ts 112,038 ｜ .py 83,000 ｜ .js 48,312 ｜ .md 47,566 ｜ 无扩展名 45,655 ｜ .json 34,257 ｜ .yaml 22,045 ｜ .map 20,976 ｜ .jpg 17,038 ｜ .pyc 16,512 ｜ .png 16,327 ｜ .xml 15,940 ｜ .txt 15,439 ｜ .source 15,000 ｜ .db 13,822 ｜ .tsx 9,854

**用户目录（Desktop+Documents+Downloads，合计约 4.3 GB）**——按数量：

.js 56,537 ｜ .ts 26,689 ｜ 无扩展名 15,928 ｜ .map 15,881 ｜ .json 4,176 ｜ .md 3,688 ｜ .cjs 3,196 ｜ .mjs 2,873 ｜ .cts 2,862 ｜ .svg 1,719 ｜ .png 944 ｜ .py 471

两处都以源码/配置类文件为主（前端依赖、构建缓存、项目源码），不是媒体文件堆积。

### 5. 体积最大的单个文件（D:\Downloads 下）

| 大小 | 文件 |
|---|---|
| 3.58 GB | Marguerite-Android\android-sdk\system-images\android-35\google_apis\x86_64\system.img |
| 3.44 GB | _Marguerite-archive\model-weights\animatediff-models\emilianJR--epiCRealism\unet\diffusion_pytorch_model.safetensors |
| 3.07 GB ×2 | Marguerite\target\debug\marguerite_gui_lib.lib 与 target\debug\deps\marguerite_gui_lib.lib（同名同大小两份） |
| 2.69 GB | Marguerite-Android\.avd\mg35.avd\snapshots\default_boot\ram.img |
| 1.82 GB | AnimateDiff motion adapter v1-5-2 的 fp16 safetensors |
| 1.79 GB | Marguerite-Android\.avd\mg35.avd\userdata-qemu.img.qcow2 |
| 1.38 GB ×4 | Marguerite\target\debug 下 libmarguerite_core*.rlib（4 份编译产物） |
| 1.00 GB / 0.99 GB | 职规赛参考模板包.zip ／ yolo-ultralytics.zip |
| 0.91 GB | AnimateDiff-Lightning 4step diffusers safetensors |
| 0.72 / 0.70 GB | 另外两个压缩包 |

### 6. 重复与可清理候选（**仅候选，未做内容比对；确认后再动手**）

**同大小成组（>50 MB，按字节数聚合）**：至少 15 组。较大的有 2×3.07 GB（`marguerite_gui_lib.lib` 两份）、3×614 MB、3×522 MB、2×512 MB、2×486 MB、4×340 MB、2×114 MB（3 组）、2×95 MB、2×93 MB、2×69 MB、2×53 MB。大小相同不等于内容相同，删除前需逐一核对。

**可重建的构建产物（体积最大的一块）**
- `D:\Downloads\Marguerite\target` 41.9 GB / 41,141 文件（Rust 构建输出，`cargo clean` 可重建）
- `D:\cargo-target` 64.3 GB、`D:\cargo-targets` 10.9 GB、`D:\caches` 3.7 GB、`D:\cargo_home` 0.54 GB、`D:\marg_cargo_home`
- 合计约 120 GB，是这块盘上最大的一块可回收空间（删前确认不是项目正在使用的 `CARGO_TARGET_DIR`）

**旧存档／快照**
- `_Marguerite-archive` 15.8 GB（含 animatediff 模型权重，1,656 个文件）
- `Marguerite-Android` 12.5 GB（Android SDK system.img 3.58 GB + AVD 快照 ram.img/qcow2 共约 4.5 GB）
- `Marguerite` 仓库内 `artifacts` 4.78 GB / 74,495 文件、`deliverables` 0.64 GB、`dist` 0.23 GB
- Yolo 相关：`yolo-ultralytics.zip` 0.99 GB + 同名校验残留 `yolo-ultralytics_`（空）

---

## 二、Marguerite 项目（D:\Downloads\Marguerite）— 重点

### 1. 规模、技术栈、依赖与仓库形态

- **总体量**：68.3 GB / 522,122 个文件（仓库内 `target` 占 41.9 GB；受版本控制文件 11,847 个）
- **是不是 git 仓库**：是。远程 `origin = https://github.com/KLJyouth1/Marguerite.git`，当前分支 `master`，共 **80 次提交**，首次提交 2026-08-18
- **技术栈**（四端一引擎）：
  - Rust workspace（根 `Cargo.toml`：`members = ["core", "gui/src-tauri", "tui"]`），核心包 `marguerite-core` **v0.2.25**，edition 2021，`Cargo.lock` 202 KB
  - Web 前端 `webui`：Vue + TypeScript（.vue 357、.ts 1,235），独立 `package.json`
  - 桌面端 `gui`：Tauri（`gui/src-tauri`）
  - 终端：`tui` + CLI（`core/src/cli`）
  - Python 宿主层 `pyengine`（2,953 个 .py；受控测试文件 1,591 个）
  - 服务端 `server`（含 `app/admin_static` 管理端）、官网 `website`
  - 根 `package.json` 只有一条依赖：`playwright-core ^1.65.1`（e2e 用）
  - 技能生态 `skills`（`blender-skills` 已升到 `1.4.0-marguerite.1`，94 个子技能 / 175 个参考文件）
  - 无 `pyproject.toml` / `requirements.txt` / `Makefile`；构建走 `scripts/`（PowerShell/cmd/sh 混合）
- **依赖管理**：Rust 用 Cargo workspace + lockfile；前端用 npm（`webui/package.json`、`webui/.node-version` 要求 Node 22.12+，Rust 1.95+）；Python 侧未见集中清单文件（依赖声明分散在脚本中）
- **受控文件类型分布**：.py 2,953 ｜ .md 2,093 ｜ .json 1,312 ｜ .ts 1,235 ｜ .rs 721 ｜ .js 405 ｜ .mjs 381 ｜ .vue 357 ｜ .png 214 ｜ .txt 169 ｜ .ttf 162 ｜ .jsonl 144 ｜ .toml 82 ｜ .yaml 80 ｜ .sh 62
- **入口与结构**：`core/src/main.rs`、`lib.rs`、`workspace.rs`、`proc.rs`、`errors.rs`、`timeouts.rs`、`types.rs`、`poker.rs`、`aris_brain.rs`；`core/src` 下 70+ 模块目录：`agent`、`gateway`、`orchestration`、`memory`、`kb`、`pyengine`、`sandbox`、`tools`、`mcp`、`plugins`、`skills`、`workbench`、`governance`、`recovery`、`security`、`rbac`、`vault`、`schedule`、`research`、`vision`、`tui`、`genui`、`games`、`line`、`harness`、`harness_evo`、`harness_evo` 等
- **关键文档**：`README.md` / `README.zh-Hans.md` / `CHANGELOG.md`（150 KB）/ `AGENTS.md`（17 KB）/ `COORDINATION.md`（49 KB）/ `CONTRIBUTING.md` / `config.yaml`；`docs/` 根下 88 个条目 + 30 个子目录（`plans`、`prd`、`design`、`audit`、`qa`、`architecture`、`release`、`agents`、`knowledge`…）
- **CI/发布**：`.github/workflows/ci.yml`（21 KB）、`release.yml`（5.3 KB）

### 2. 最近在做什么（改动线）

- **最后一次提交**：2026-11-09 16:02，`fix: 修 check-test-baselines 参数被吞的门禁缺陷，扩展打包 manifest 的 gate/build 字段`。**最近 7 天 0 次提交、最近 30 天 18 次**——代码在动，但只落在工作树里，没进提交。
- **工作树有 1,937 项未提交**：已暂存 95、已修改 1,176、未跟踪 658、已删除 36；未暂存差异 **1,148 个文件、+100,674 / −14,903 行**。
- **改动最集中的目录**：`webui` 585、`core` 314、`pyengine` 264、`docs` 193、`scripts` 127、`server` 114、`website` 107、`deploy` 61、`gui` 50、`skills` 36。
- **新增行最多的文件**：`scripts/hardcoded-baseline.json`(+2159)、`core/src/orchestration/mod.rs`(+2045)、`webui/src/locales/{en,de,es,ja,fr,zh-Hans}.json`（各约 +1600，六语言同步）、`core/src/persistence/upgrade_guard.rs`(+1601)、`server/app/admin_static/admin.js`(+1600)、`core/src/gateway/chat.rs`(+1530)。
- **今天（11-27）仍在改的文件**：`core/src/gateway/methods.rs`(13:53)、`core/src/gateway/models.rs`(13:41)、`core/src/gateway/protocol.rs`(13:33)、`website/sitemap.xml`、`website/robots.txt`(13:37)、`docs/ecosystem-open-source-2026-11-21.md`(13:28)、`scripts/check-secrets.py`(10:44)、`scripts/check-doc-cli-drift.py`、`core/src/tools/builtin/system.rs` 等——**当前活跃点在 gateway 模块**。
- **近 14 天有改动的文件数**：`pyengine` 4,169、`server` 1,407、`webui/src` 513、`core/src` 244、`docs` 151、`scripts` 130、`website` 94。
- **与远程分叉**：本地 `master` **领先 13、落后 4**；远端多出的 4 条里有两条内容相同的 “0.2.20 发版换版” 提交（不同 hash），需要人工决定 rebase 还是 merge。
- **未跟踪的新增（还没进 git）**：`webui/src` 97、`core/src` 49、`docs/design` 41、`docs/audit` 40、`pyengine/tests` 36、`server/app` 32、`server/tests` 30、`webui/public` 28、`deploy/baota` 27、`pyengine/src` 27、`gui/src-tauri` 16。

### 3. 变更记录（CHANGELOG `[Unreleased]`，四个未发版批次）

1. **裂隙行动（Riftstrike）内置桌面端 + 美术/关卡统一 + Blender 技能包升级（2026-11-25）**：新增 `/riftstrike` 路由与内置 WebView 托管；`src/game/artStyle.ts` 统一美术尺度；Blender 5.2 批处理产出 `v3-opt` 与 `optimization-manifest.json`（12 个模型）；六语言文案；路由基线 61 → 62。验证：`rift-embed-check` 9/9、`rift-embed-e2e` 6/6、`rift-art-check` 7/7、`primaryRail.test` 10/10。**自述边界**：FPS/截图来自 SwiftShader 软件渲染，不代表真实 GPU 性能。
2. **Computer Use 接入 CLI-Anything（2026-11-25）**：新增 `core/src/tools/cli_anything.rs` 与 `app_cli` / `app_cli_list` 两个动作分支（复用既有 `computer_use.action`，不新增页面/路由）；`cli_anything` 测试 12/12（含 3 条 ignored 真机）。**自述边界**：68 个 harness 未全量 E2E、未自动安装依赖、Web UI 只做了类型检查与纯函数单测，未跑 `verify.sh --clean --all`。
3. **重规划收敛、角色记忆去重与 KB 查询缓存（2026-11-22）**：`ReplanGate`、`MemoryCandidate::merge_layers`、`HybridRetriever` 的 BM25 命中缓存；相关测试 46/22/10 通过。
4. **记忆候选跨层合并与安静壳层（2026-11-22）**。

### 4. 完成度判断

**已经成型的部分**：四端一引擎的骨架完整（CLI/TUI/Tauri/web console 共用同一引擎、会话与记忆），有 CI + 发布工作流 + 安装包产物（`dist` 0.23 GB）、有 30 个子目录的文档体系、有 skills 生态与 pyengine 宿主层；版本走到 0.2.25，最近一个月有 18 次提交和 4 个功能批次在推进。

**做了一半 / 明显未收口的部分**：
1. **提交线与工作树严重脱节**——1,148 个文件、+10 万行的改动只躺在工作树里（最后提交停在 11-09），658 个新文件（`webui/src`、`core/src`、`pyengine/tests`、`server/app`、`deploy/baota`）还是 untracked。这是当前最大的风险：一次误操作就会丢掉两周成果。
2. **分支分叉未处理**——领先 13 / 落后 4，远端还有重复的发版提交，继续在本地堆提交会越来越难合。
3. **占位代码**：受控源码里 TODO 32 处、FIXME 5 处、Rust `unimplemented` 15 处、Python `NotImplementedError` 51 处。
4. **已知红项（README 自述，2026-11-06）**：core 测试 5,594 通过 / **7 失败**；webui **10 失败**；pyengine 单测 1 失败、契约族 12 失败、收集 1 错；接线审计发现 **9 个新方法没有消费方 + 1 个孤儿模块**（典型的“接口写了、功能没接完”）。未验证项：完整 50 项门禁、clippy、web e2e、pyengine 网关契约、真实安装包构建。
5. **未发版积压**：`Unreleased` 已累积 4 个功能批次，最后发版提交是 0.2.23，版本号已到 0.2.25。
6. **测试资产不缺但结果不绿**：`core/src` 内 `#[test]` 5,566 条、测试文件 2,550 个（pyengine 1,591、webui 709、core 48），说明缺的不是测试数量，而是把红项清干净。

### 5. 建议的推进顺序（从最急到次急）

1. **立刻固化工作树**（最高优先）：按功能把 1,148 个改动拆批提交——建议分组：`webui/src/locales` 六语言 i18n、`core/src/orchestration`、`core/src/persistence/upgrade_guard.rs`、`core/src/gateway/*`（含今天的 methods/models/protocol）、`server/app/admin_static`、`scripts/*baseline*.json` 与门禁脚本。先 `git add` 分组 + 逐组 commit，把 658 个新文件纳入版本控制。
2. **处理与 origin 的分叉**：`git fetch` 后核对远端那两条重复的 0.2.20 提交，决定 rebase 或 merge，再推送这 13 个提交。
3. **收口 gateway 线**：`core/src/gateway/{protocol,models,methods,chat}.rs` 是今天 13:33–13:53 还在改的活跃点，改完先跑 `cargo check -p marguerite-core` + `scripts/verify.sh --core`，把红项降到 0 再开新功能线。
4. **清账已知红项**：core 7 失败、webui 10 失败、pyengine 契约 12 失败 + 收集 1 错，逐条修或明确标注为 known-red 并写进 `scripts/action-evidence-known-reds.json`。
5. **处理接线审计**：9 个无消费方的方法 + 1 个孤儿模块，要么接上前端/RPC，要么删除，避免“写了没通”。
6. **分类占位代码**：15 处 Rust `unimplemented`、51 处 Python `NotImplementedError`，区分“真未实现”和“故意抛错”，并补 TODO 说明。
7. **补齐证据并归档**：把 Unreleased 的 4 个批次写成可复跑的证据（`artifacts/verify-stamp.json`），更新 CHANGELOG，再考虑 0.2.26 发版。
8. **顺带回收空间**：`Marguerite\target` 41.9 GB、`D:\cargo-target` 64.3 GB、`D:\cargo-targets` 10.9 GB、`D:\caches` 3.7 GB（合计约 120 GB，可重建）；`_Marguerite-archive` 15.8 GB、`Marguerite-Android` 12.5 GB 属旧存档/模拟器快照。清理前请确认没有正在进行中的构建或调试依赖。

---

## 三、方法与限制（诚实边界）

1. **全程只读**：本轮只做枚举、读取与 git 查询，没有删除、移动、修改任何文件；也未运行 `cargo build/check`、`npm run` 等会写盘或改状态的操作。
2. **未覆盖部分**：D 盘还有约 60 个顶层目录（SteamLibrary、ollama-models、llama_cpp、venvs、WPS Office、WeGameApps、Pictures 等）因单次扫描 29 秒上限未完成，**没有它们的体积数据**；C 盘与 E 盘只统计了卷级容量和用户目录，未逐目录展开；D 盘根目录上一次遍历到的 `.appdata`、`backup` 等小目录数据已列出。
3. **重复判定口径**：只按文件字节大小聚合，**未做内容哈希比对**，因此“同大小”只是可清理候选，不能直接当重复文件删除。
4. **时间口径**：目录/文件时间来自文件系统枚举；git 相关结论来自 `git log/status/diff`。中文路径在部分命令输出里显示为乱码，本报告中的路径以文件系统实际名称为准。
5. **测试与门禁结论**：报告里引用的测试通过/失败数字来自项目 `README.md` 自述（2026-11-06）与 `CHANGELOG` 的自述边界，**本次没有实际运行任何测试或门禁**，因此这些数字是项目自述状态，不是本轮实测。
