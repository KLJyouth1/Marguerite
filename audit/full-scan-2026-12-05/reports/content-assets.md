# 内容资产 / 技能供应链 审计报告（content-assets）

审计时间：2026-12-05 06:1x–06:3x America/Los_Angeles（只读）
基线：分支 muse-bridge，HEAD `55c28b78`；工作树仍被其他会话写入（本报告不依赖其稳定性）
先读：`audit/full-scan-2026-12-05/BRIEF.md`、`findings-lead.md`；本报告对 L-04 / L-16 只做**补充取证**，不重复计数

## 1. 范围与方法

### 1.1 覆盖数字（如实分档）

| 档位 | 数量 | 口径 |
|---|---|---|
| scope 清单文件 | **4,618** | `scopes/content-assets.txt`（按行去重核对，与 `file-ledger.csv` 全部 4,618 行一一对上，无缺行） |
| deep | **62** | 全文或关键段逐行读过：30 个抽样 SKILL.md（逐个核对引用）、10 个具体失效技能文件、22 个官网/品牌/部署配置（含 `download.html`、`checkout.html` 全文、`pricing.js` 35–100 行、`license-tiers.json` 全文、`LOGO.md` 全文） |
| medium | **675** | 机器解析结构并抽查原文：511 个技能候选（52 顶层 YAML + 459 个 SKILL.md：frontmatter/name/重复名/引用图）、176 个 website 文件（57 个 HTML 抽全部 href/src 与锚点、JS/JSON 抽价格与接口）、19 个 `templates/miniapp` 与 9 个 `code-wiki` |
| scan-only | **3,881** | 仅目录级枚举 / 字节数 / 哈希：847 个二进制资产（png/ttf/mp4/zip）、bench/harnessmm 数据与结果、brand 全部 198 个文件（只做哈希去重与 LOGO.md 引用存在性）、skills/ 全部 3,839 个非 SKILL 资源（41.9 MB，含 blender-skills 的 422 个） |
| 未读 | **0** | 清单内每个文件至少完成分类（类型/字节/是否生成物/是否第三方） |

口径外但必须声明的三块（**不在** 4,618 内，本报告只做目录级判断）：

| 区域 | 磁盘实数 | 入库 | 处理 |
|---|---|---|---|
| `third_party/` | **176,794 文件 / 13.5 GB** | 0（`.gitignore:49` 整目录忽略） | 只列顶层与许可证清单；未审计内容 |
| `deliverables/` | **5,668 文件 / 678 MB** | 3（`.gitignore:163`） | 只做体积与顶层清单 |
| `skills/` 实际磁盘 | **4,298 文件** | 3,673 | 比 scope 清单多 **621 个**：`skills/blender-skills` 611 + `skills/codebuddy` 的 10 个 `obj/`（见 CA-01/CA-13） |

> 说明：`scopes/content-assets.txt` 的 skills 行只有 3,677 个，比磁盘少 `blender-skills` 全部 611 个文件 —— 这不是我漏读，而是**该目录对 git 不可见**（CA-01），连审计清单都没能收录它。

### 1.2 检索手法

- 只读：`read`/`grep`/`glob` + Node 内联脚本（不落盘、不写仓库）+ `git ls-files`/`git show`/`git cat-file`/`git check-ignore` 只读子命令。
- **未运行**任何 cargo / npm / pytest / verify.sh / python 校验脚本（含 `scripts/check-website-links.py` 本身），所有"加载器会加载几个技能"的结论都是**按 `core/src/skills/loader.rs` 源码静态重放**，非运行期证据。
- 未使用 `read_image` 做视觉判断：品牌资产只做哈希/尺寸/引用核对，外观是否合规不在本报告结论内。

## 2. 结论摘要（按严重度，≤10 条）

1. **`skills/blender-skills/` 611 个文件、189 个 SKILL.md 完全不在版本库里**：它是内嵌 git clone（`.git/config` 指向 `github.com/arjun988/blender-skills`），根仓 `git ls-files skills/blender-skills` = **0**，`git status` 也看不到它。由此：本机开发树可见技能 **518** 个，干净 clone 只有 **424** 个（-94），打包安装后的应用是 **425** 个（`build.rs:827-828` 又把 `.claude/.cursor` 整目录排除，blender-skills 只剩根 SKILL.md 一个，见 CA-01/§4）。
2. **`skills/codebuddy` 是 3,463 文件 / 36 MB 的第三方技能包，170 个技能目录里只有 6 个带 LICENSE、0 个 SOURCE/NOTICE**：根 `LICENSE` 是 MIT "Marguerite contributors"，一旦发布即等于把腾讯系技能（`tencentmap-*`、`wechatpay-*`、`tencent-docs` 等）挂在本仓 MIT 名下发布。全仓唯一有完整溯源的是 `skills/chinese-official-writing/SOURCE.md`。
3. **`deploy/baota/wheels` 与 `requirements.txt` 对不上**：20 条 pin 里 **13 条在 wheelhouse 里没有对应版本**（fastapi 0.115.0 vs 0.159.1、starlette 0.38.6 vs 1.9.0、pydantic 2.12.5 vs 2.14.1…），`sniffio` 整包缺失，另有 9 个未声明 wheel。离线安装必然失败或装成另一套版本。
4. **官网 4 个下载链接指向仓库里不存在的路径**（`website/downloads/latest/*.exe/.msi/.apk/SHA256SUMS.txt`），且没有任何脚本生成/发布该目录；站内链接门禁因为跳过绝对 https URL 而永远不会报红。
5. 技能侧 **12 个 SKILL.md 永远加载不到**（10 个 deep-research 用 Claude 插件键 `user-invocable/allowed-tools` 缺 `name`，2 个 ima-skills 无 frontmatter），另有 **96 个重名被去重丢弃**（94 个来自 blender-skills 的 `.claude`/`.cursor` 镜像双份）。
6. **同名技能双份且内容不同**：12 个名字同时存在于 `skills/`（codebuddy 精简版）与 pyengine 随包 `bundled/`（完整版），主根优先导致精简版把完整版屏蔽 —— `skill-creator` 1,810 字符 vs 18,434 字符。
7. **`bench/` 现在跑不起来**：`bench/tasks/01-refactor.json` 0 字节且已入库（HEAD blob 大小 0），`bench/run.py:602` 对 `tasks/*.json` 逐个 `json.loads` → 启动即 JSONDecodeError。
8. **官网价格/档位本身是一致的**（website / server/data / data / platform/web 四处 sha 一致），但 `deliverables/website-release-candidate/0.2.22/site/license-tiers.json` 是**另一套**：4 档、企业 999 元、缺"专业"档、id 命名也不同 —— 这份历史候选包一旦被当成发布物就会把 999 元挂上网。
9. **`impact/` 是孤立 crate**：`impact/Cargo.toml:7` 自己写了空 `[workspace]` 表，根 workspace `members = ["core","gui/src-tauri","tui"]` 不含它，verify.sh 与 CI 里 0 命中 → 一份带 tree-sitter 的 Rust 代码 + 测试从未进过门禁。
10. 供应链里**真正没出问题的部分**也要记：52 个顶层 YAML 技能的 4 个必填字段（name/description/version/prompt_template）全部齐备；`templates/miniapp` 19 个文件与 `core/src/miniapp/scaffold.rs` 逐条对得上；官网结账页明确拒绝伪造支付成功（见 §5 正面证据）。

## 3. 发现清单

> 严重度：P0 崩溃/数据损坏/安全事故（本轮 0 条）；P1 功能缺失或明显错误；P2 长期运行会累积成故障；P3 质量/维护性。
> 每条证据都可按 `路径:行号` 复核；凡"静态重放"得出的数字均在证据列注明推导方式。

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| CA-01 | P1 | 供应链/可复现 | `skills/blender-skills/.git/config:6`、`skills/blender-skills/version.json:2` | `ls-files skills/blender-skills` = 0；目录是真 clone（remote `https://github.com/arjun988/blender-skills.git`），版本被本地改成 `1.4.0-marguerite.1`（`version.json:2`，README 写 1.3.0/94 skills）。`git status` 不显示它。按 loader 静态重放：本机 518 个可见技能，干净 clone 424 个。 | 任何"从仓库构建"的产物都缺 189 个 SKILL.md（94 个技能）；CI/新同事/发布包三方看到的能力不同；本地 fork 的改动永远不会被提交。 | 删 `.git` 后把 611 个文件作为普通目录入库（或做 submodule 并在 CI 校验版本），在 `version.json` 写清上游 commit。 |
| CA-02 | P1 | 许可/合规 | `skills/codebuddy/`（170 目录）、根 `LICENSE:1-3` | 170 个技能目录中仅 6 个有 LICENSE（brand-guidelines/canvas-design/mcp-builder/skill-creator 为 Apache-2.0 LICENSE.txt，fbs-bookwriter/minimax-docx 为 MIT），16 个有 README，**0 个** SOURCE/NOTICE/来源说明；根许可证为 MIT "Copyright (c) 2026 Marguerite contributors"。对照 `skills/chinese-official-writing/SOURCE.md:1-8`（上游 URL + 许可 + 改造说明）。 | 发布即把第三方技能并入本仓 MIT，无归属、无许可链；下游再分发无法追溯。 | 给 codebuddy/trae 各补一份 `SOURCE.md`+`NOTICE`（逐目录许可证清单），无许可的目录移出主仓或按需下载。 |
| CA-03 | P1 | 供应链/依赖 | `deploy/baota/requirements.txt:1-20` 与 `deploy/baota/wheels/*.whl`（28 个，全部 tracked） | 20 条 pin 中 13 条无匹配 wheel：`fastapi==0.115.0`→仅有 0.159.1、`starlette==0.38.6`→1.9.0、`pydantic==2.12.5`→2.14.1、`pydantic-core`→2.50.1、`annotated-types`→0.8.0、`typing-extensions`→4.16.0、`typing-inspection`→0.4.5、`anyio`→4.16.0、`uvicorn`→0.54.0、`click`→8.5.1、`cffi`→2.1.1、`pycparser`→3.12，`sniffio` 无 wheel；另有 9 个未声明 wheel（pytest/pygments/segno/opentelemetry-api 等）。无 `--require-hashes` 或 wheel 级校验；`SHA256SUMS` 由 `scripts/package_baota.py:107` 打包时现算。 | 离线部署要么失败、要么运行一套与 pin 无关的版本；漏洞/回归无法按版本归因。 | 用 `pip download -r requirements.txt` 重建 wheelhouse + `--require-hashes`，并加门禁比对"pin ↔ wheel"集合。 |
| CA-04 | P1 | 官网/发布面 | `website/download.html:59,72,85,105` | 四个绝对链接指向 `https://marguerite.gxggm.com/downloads/latest/`（Setup-x64.exe / x64.msi / MargueritePhone.apk / SHA256SUMS.txt）；仓库内 `website/downloads/` 只有 `marguerite-curated-works-vol1.zip`，`downloads/latest` 与 `SHA256SUMS.txt` 均不存在，全仓无生成/上传该目录的脚本（`grep downloads/latest` 仅命中文档）。`CUTOVER.md:50` 明写 nginx 直接托管 `website/`。 | 官网主转化路径 100% 404（除非服务器上另有人工目录，仓库无法复现线上态）；下载 → 支付闭环断在第一步。 | 把下载产物纳入发布流水线（生成 `downloads/latest/` + SHA256SUMS + 版本清单），或改成指向 GitHub Releases 并保留校验和页。 |
| CA-05 | P2 | 技能可用性 | `skills/codebuddy/deep-research/**/SKILL.md`（10 个）、`skills/codebuddy/ima-skills/{knowledge-base,notes}/SKILL.md:1` | loader 要求 frontmatter 首行 `---`、闭合、且必须有 `name`（`core/src/skills/loader.rs:185,190,205`），缺则记 `invalid-frontmatter`/`missing-frontmatter`（`loader.rs:270-281`）。这 10 个用的是 Claude 插件键（`user-invocable`/`allowed-tools`/`description`，无 `name`），2 个完全无 frontmatter（首行 `# Knowledge Base`）。另有 2 个带 BOM（`andonq`、`tencentos-expert`）但 loader 会剥离（`loader.rs:175`），不算失效。 | 12 个技能在 UI/模型侧永久不可见，且只在日志里留 `info!`（`loader.rs:624`），没有任何面向用户的"技能被跳过"提示。 | 给 deep-research 补 `name:`；ima-skills 的两个子文件改名（非 SKILL.md）；把 skip 原因接到 `skills.coverage` 前端可见。 |
| CA-06 | P2 | 技能可用性/重复 | `skills/blender-skills/.claude/skills/*` 与 `.cursor/skills/*`、`skills/trae/{brand-guidelines,canvas-design}` vs `skills/codebuddy/...` | 511 个候选中 **96 个重名**被 `loader.rs:640` 先到先得丢弃：94 对来自 blender-skills 的两份镜像（同名同内容，`.claude` 字典序先胜）、2 对跨包重名。重名只在 `ScanReport.skipped` 里以 `duplicate-name` 记数。 | 约 19% 的候选文件白扫；镜像目录被后续编辑时无法判断哪份生效（先到先得依赖路径排序）。 | 入库时只保留一份（`.claude/skills`），`.cursor` 用符号链接或在构建期生成；跨包重名显式改名。 |
| CA-07 | P2 | 技能漂移/能力埋没 | `skills/codebuddy/skill-creator/SKILL.md`、`nano-pdf/SKILL.md` 等 12 个，对照 `pyengine/src/opensquilla/skills/bundled/*/SKILL.md` | 12 个技能名在两个根里都有，主根（repo `skills/`）先扫先胜（`loader.rs:537-541,640`），随包根同名被丢：正文长度 skill-creator 1,810 vs 18,434、nano-pdf 429 vs 2,467、deep-research 1,579 vs 4,129、github 938 vs 2,431、weather 572 vs 1,805（全部逐对 diff）。 | 产品里生效的是 codebuddy 的**精简改写版**，Python 侧车/随包维护的完整版永远调不到；两边继续各自演进 → 同名行为不可预测。 | 明确"唯一真源"：要么 repo 侧用完整版覆盖，要么把这 12 个从 codebuddy 包删除并在 SOURCE 里指向随包版本。 |
| CA-08 | P2 | 生成物漂移 | `deliverables/website-release-candidate/0.2.22/site/license-tiers.json` | 该 RC 里 4 档：`individual-noncommercial` 0、`individual-commercial` 39、`small-org` 199、`enterprise` **999**，无"专业"档；当前真值（`website/license-tiers.json`、`server/data/license-tiers.json`、`data/license-tiers.json`、`platform/web/license-tiers.json` 四份 sha1 完全一致）是 5 档 0/39/59/199/null。 | 任何"拿现成候选包发站"的动作都会把企业档报成 999 元并吞掉一个档位；id 体系不同还会让前端 price 解析找不到 tier。 | 删除或重建该 RC；把"RC 与真值一致性"纳入 `check-pricing-config.py`。 |
| CA-09 | P2 | 半成品/基准可信度 | `bench/tasks/01-refactor.json`（0 字节）、`bench/run.py:602` | `git cat-file -s HEAD:bench/tasks/01-refactor.json` = **0**（2026 提交 `406e4e4b` 起就是空的，不是工作树损坏）；`run.py:602` `tasks = [read_json(path) for path in sorted((BENCH/"tasks").glob("*.json"))]`，`read_json`=`json.loads`（`run.py:46-47`）→ 空文件直接 JSONDecodeError。**（L-04 的补充取证：给出崩点行号与"已入库"证据，不重复计数）** | bench 当前无法启动，任何引用 `bench/runs` 的历史结论都无法复现。 | 补任务内容或删除；`run.py` 在加载时显式拒绝空/非法任务并给出可诊断错误。 |
| CA-10 | P2 | 资源冗余/字体许可 | `skills/codebuddy/canvas-design/canvas-fonts/`（65）、`skills/codebuddy/frontend-dev/canvas-fonts/`（54）、`skills/trae/canvas-design/canvas-fonts/`（54） | 173 个字体文件共 **15.93 MB**，其中 **54 组内容完全相同**（sha1 相同），冗余 **10.32 MB**；三处是同名字体集的三份拷贝。字体目录内无 OFL/字体级许可文件（所在目录只有 Apache-2.0 `LICENSE.txt` 覆盖代码）。 | 仓库体积与安装包各多背 10 MB；字体再分发缺少各自许可声明，属于典型合规雷。 | 字体抽到单一共享目录并附 OFL 许可清单；或运行时按需下载。 |
| CA-11 | P2 | 品牌/生成物冗余 | `website/assets/brand/**`（40 组与 `brand/` 逐字节相同） | 40 组 sha1 相同（`brand/logo/svg/*` 全 12 个、`brand/web/*` 全 10 个、`brand/quantum/png/*` 4 个、`quantum-mark.js`、`marguerite-tokens.css`），冗余 **1.21 MB**，无同步脚本（全仓无 "website/assets/brand" 生成器）。 | 品牌改一次要手工同步 40 个文件；漏同步就出现"官网还是旧标"（LOGO.md 第 27 条正是禁止混用旧标）。 | 加 build 步骤从 `brand/` 单向生成 `website/assets/brand/`，并在门禁里比对 sha。 |
| CA-12 | P2 | 生成物入库 | `generated/blender/cube_scene.blend`(460 KB)、`generated/renders/cube_render.png`(868 KB)、`generated/images/night-cockpit-16x9.png`(424 KB) | `.gitignore:335` 写着 `/generated/` 整目录忽略，但这 4 个文件是 tracked（force-add）；同时 `core/src/tools/web_video.rs:408` 把默认输出定为 `generated/videos/web-<时间戳>.mp4` —— 用户每导一次视频就落在一个"已跟踪但被忽略"的目录。 | 1.75 MB 二进制进 git；用户产物与"样本资产"混在同一路径下，`git status` 永远看不见新增（排障时会误判"没生成"）。 | 样本资产移到 `docs/samples/` 或 LFS；工具默认输出改到 `~/.marguerite/exports`。 |
| CA-13 | P2 | 供应链/本地路径外泄 | `skills/codebuddy/minimax-docx/scripts/dotnet/*/obj/Debug/net8.0/*`（10 个） | 这 10 个 .NET 构建产物被 git 忽略（所以不在 4,618 清单里），但 `build.rs` 拷贝 skills/ 时只按**目录名**排除 `.git/.hg/.svn/.claude/.cursor/.vscode/.idea/.codebuddy-plugin`（`gui/src-tauri/build.rs:821-832`），不排除 `obj/` → 会进安装包。内容含 `build_property.ProjectDir = d:\Downloads\Marguerite\skills\...`（实测该文件首 20 行）。 | 安装包里带作者本机绝对路径与 MSBuild 中间态；与 AGENTS §4"作者本机路径随代码发布"同类。 | 在 `is_vcs_metadata_dir`/拷贝前置里加 `obj`、`bin`；或直接把 minimax-docx 的 dotnet 中间产物清出仓。 |
| CA-14 | P2 | 死项目/门禁缺口 | `impact/Cargo.toml:7`、根 `Cargo.toml` members | `impact/Cargo.toml` 里有空 `[workspace]` 表（自成 workspace 根），根 `members = ["core","gui/src-tauri","tui"]` 不含它；`verify.sh` 与 `.github/workflows/*.yml` 对 `impact` **0 命中**（grep 全空）。它依赖 tree-sitter-{python,rust,typescript} 与 8 个源文件 + `tests/impact.rs`。 | 一套可运行的度量工具从未被编译/测试，改动不受门禁约束；依赖漏洞也不会被 CI 发现。 | 要么加入 workspace + 一条 `--impact` 闸门，要么归档到 `docs/legacy/`。 |
| CA-15 | P3 | 死文档 | `code-wiki/`（9 文件，0 tracked） | `git ls-files code-wiki` = 0（未跟踪、也未 ignore）；全仓除自身 README 外无引用（`grep code-wiki` 命中仅 self + 审计清单）。内容与 `docs/` 重复且已过期：`02-repository-layout.md:25` 写"skills 3,673"，与磁盘 4,298 已不符。 | 第三份"仓库导览"与 AGENTS/docs 三方漂移，读者会拿到过期事实。 | 删除，或改成从 `docs/` 生成的只读快照并在 CI 校验数字。 |
| CA-16 | P3 | 技能引用断链 | `skills/codebuddy/lark-unified/SKILL.md:162,169`；`skills/codebuddy/cloudbase/references/miniprogram-development/SKILL.md:64,104,109`；`deck-generator/SKILL.md`、`autoresearch/SKILL.md`、`content-ops/SKILL.md` | 逐条 stat：`lark-unified/references/lark-vc.md`、`lark-contact.md` 不存在（该 `references/` 目录存在但没这两篇）；cloudbase 的 `references/devtools-debug-preview.md` 在技能根与相对路径两处都不存在；`deck-generator/references/styles.md`、`autoresearch/references/founder-voice.md`、`content-ops/telemetry/README.md` 均 MISS。全量统计：459 个 SKILL.md 共 415 条 markdown 链接，**42 条悬空**（其余多为 `{url}`/`url1` 模板占位，不计）。 | 技能正文指向不存在的同伴文件，模型会反复摸索路径后放弃，表现为"技能不好用"。 | 对 30 个高频技能做一次链接体检（脚本已在本次审计中验证可行），断链要么补文件要么删引用。 |
| CA-17 | P3 | 官网细节 | `website/works/quartz.html:74` | `<a href="#team">权限 <span>07</span></a>`，但该文件全部 id 为 `nav,clock,range,export,refresh,overview,mrr,mrrD,cvr,cvrD,act,actD,ref,refD,revenue,chart,axis,funnel,retention,cohort,growth,insight,products,table`，无 `team`，也无"权限"小节标题。 | 作品详情页第 7 个导航项点了没反应。 | 补 `id="team"` 小节或改锚点。 |
| CA-18 | P3 | 品牌/平台图标 | `brand/web/icon-maskable-512.png` vs `brand/web/icon-512.png` | 两文件 sha1 完全相同（17,095 B），而 LOGO.md:19 要求 PWA 主屏用 `icon-maskable-512.png` "不透明方形"。maskable 与普通图标同字节意味着没有额外安全区。 | Android 自适应图标裁剪时标志可能被切边（本轮未做视觉验证，属静态推断）。 | 用 `brand/tools/make_assets.py` 出真正带 safe-area 的 maskable 版，并加"两者 sha 不得相同"的校验。 |
| CA-19 | P3 | 半死项目 | `next-gen-plan/`(20)、`blender/`(16)、`omnipilot/`(24 tracked)、`prototypes/`(1) | `next-gen-plan` 只被 `scripts/gen-docs-inventory.mjs` 与 code-wiki 引用；`blender/` 除自身测试外无调用方；`omnipilot/` 在 core/webui 的命中全是**本地模型名** `omnipilot17:latest`（`core/src/model/router.rs:1463` 等，与目录无关），pyengine/tui 0 命中；`prototypes/` 只有 1 个 52 KB 的 md。 | 四处分不清"已弃用"还是"在用"，新人按名字误判能力存在（`omnipilot/` 与模型名撞车尤其危险）。 | 各加 `README` 首行"状态：归档/实验/在用"；`omnipilot/` 建议改目录名。 |
| CA-20 | P3 | 生成物/磁盘 | `deliverables/`（5,668 文件 / 678 MB）、`impact/measure/cache.json`（50.8 MB） | 全部被 `.gitignore`（`:163`、`:331`）排除，不入库；但本机常驻 678 MB（单文件 `media-1116/drama/第七夜的灯_样片_80s.mp4` 96 MB、`MargueritePhone-2.0.0-release.apk` 61 MB），`impact` 的 50.8 MB 缓存也在盘上。 | 不影响 clone，但会让"全仓搜索/杀毒/备份"每次扫 678 MB 死数据；也解释了为什么 `deliverables` 里有可用的 APK 而官网仍 404（无人把它推到发布面）。 | 建立 `deliverables/_archive` 外置或按季度清理；APK/安装包纳入发布流水线而非散落。 |
| CA-21 | P3 | 官网配置残留 | `website/campaigns.json:1-18`、`website/site-config.js:6-21` | 活动 `early_bird_202611` 的 `end` 为 `2026-12-01T23:59:59+08:00`（审计日 2026-12-05 已过期），且自注 `"note": "示例值，待所有者确认"`；已被生成进 tracked 的 `site-config.js`。`pricing.js:52-58` 会按 at∈[start,end] 过滤，所以线上不会误显示 —— 但"示例值"作为唯一活动配置入库了。 | 下一次有人改价/做活动时容易在示例值上改，或忘记替换导致活动静默失效。 | 过期活动删掉；`campaigns.json` 增加 `"status": "example"` 并在生成时跳过。 |
| CA-22 | P3 | 单一真源 | `website/license-tiers.json` 与 `website/site-config.js`（同内容两份 tracked） | 两者是同一份档位数据的两个副本（`site-config.js:1` 自述 GENERATED by `check-pricing-config.py --write-loader`），本次比对 5 档价格/配额完全一致（0/39/59/199/null，300 万/800 万/4000 万/2 亿 token）。 | 目前一致；一旦有人只改 `license-tiers.json` 不重跑生成器，官网价格与后台就会分叉，且这种分叉没有任何静态差异提示。 | 把 `site-config.js` 从"入库生成物"改为构建期产物（入 ignore + 流水线生成），或在门禁里比对两者派生关系。 |

## 4. 半成品 / 未接线清单

| 对象 | 状态证据 | 判断 |
|---|---|---|
| `skills/blender-skills/.claude/.cursor` 双镜像 | 94 对同内容 SKILL.md；`build.rs:827-828` 又把 `.claude/.cursor` 整个目录排除出安装包 | **三重不一致**：开发树里 94 个技能可加载、安装包里 0 个（只剩根 `SKILL.md`）、干净 clone 里 0 个文件。这是"开发时能用、发布了没有"的典型埋没能力。 |
| `bench/` 全链路 | `tasks/01-refactor.json` 空 → `run.py:602` 崩；`bench/runs/` 被 `.gitignore:333` 忽略 | 脚本齐备（prepare_fixtures/recollect/summarize/make_blind 都在）但入口数据损坏，整套不可运行。 |
| `impact/` | 独立 workspace、无 CI、无 verify 引用；`measure/cache.json` 50.8 MB 只在盘上 | 功能完整（src/graph.rs、syntax.rs、report.rs、server.rs）但从未被门禁编译。 |
| `code-wiki/` | 9 篇、0 tracked、无外部引用、数字过期 | 未完成的"第二套文档"。 |
| `skills/codebuddy/deep-research/` | 10 个 SKILL.md 用插件键、缺 `name`；目录名与 pyengine 的 `deep-research` 同名 | 从 Claude 插件仓直接搬运未适配，整组在 Marguerite 不可见。 |
| `generated/` | 4 个 tracked 二进制 + `.gitignore` 整目录忽略 + 工具默认输出写进同目录 | 既不是纯生成物也不是纯样本，语义混杂。 |
| `next-gen-plan/` | 1 个 HTML 报告 + 20 个 prompt/screenshot，仅 docs 清单脚本引用 | 一次性提案的留存物，非活文档。 |

## 5. 长期运行稳定性专项

| 维度 | 结论 | 证据 |
|---|---|---|
| 技能扫描规模（会不会撑爆启动） | **已缓解** | skills/ 只有 511 个候选（52 YAML + 459 SKILL.md），远低于 `MAX_SCAN_FILES=1200`（`loader.rs:18`）；最深层 5 级，未触 `MAX_SCAN_DEPTH=6`（`loader.rs:16`）；无 >512 KB 的候选（`loader.rs:20`）。**当前不会触发 scan-cap**。 |
| 扫描成本随技能包膨胀 | 有风险 | 3,839 个非 SKILL 资源虽不解析，但 `collect_entries` 会遍历整棵树（`loader.rs:294-342`）；codebuddy 单包 3,463 文件、36 MB，每加一个包都线性加重启动期 IO。 |
| 重名去重的确定性 | 已缓解 | 候选按路径字符串排序后顺序处理（`loader.rs:314,587`），"先到先得"可复现；但可复现≠正确（CA-06/CA-07 都是"稳定地选中错的那份"）。 |
| 缺失 frontmatter 的错误可见性 | 有风险 | 只 `info!` 一条并记 `ScanReport.skipped`（`loader.rs:624,270-281`）；用户侧无提示，12 个技能静默消失。 |
| 官网结账/支付诚实性 | **未见问题（正面）** | `checkout.html:411` 在 `payments.methods` 为空时显式"无法支付…不会发起支付，也不会显示支付成功"；`:600` 支付失败文案"没有伪造支付成功，也没有生成许可"；`:164` "回调到达前本页不会显示支付成功"；`:483` 缺 crypto 时不肯伪造幂等键。 |
| 官网价格一致性 | **未见问题（正面）** | website / server/data / data / platform/web 四份 `license-tiers.json` sha1 完全一致；HTML 内无价格字面量（价格全部来自 `license-tiers.json`/`site-config.js` 生成物）。 |
| 官网断链 | 基本健康 | 57 个 HTML 的本地 href/src 逐条解析：除 `works/quartz.html:74` 的 `#team` 外全部可解析；CSS `url()` 与 `assets/*` 字面量 0 处悬空。（`/control/`、`/account/` 属服务端路由，不是静态断链 —— 我第一版脚本误报，已用 `data-control-href` 复核排除。） |
| 移动端/断网 | 未验证 | 需要浏览器与网络，属 `--website` 外观门禁职责；本审计**未运行** `check-website-authority.py`，不声称通过。 |
| 生成物膨胀 | 有风险 | `deliverables` 678 MB / `third_party` 13.5 GB / `impact` 50.8 MB 仅在本机，不入库；但它们让"全仓 grep/备份/杀毒"成本失真，且掩盖了 APK 已存在却未发布的事实（CA-20）。 |
| 技能供应链可复现性 | **有风险（最高）** | 见 CA-01/CA-03：同一份源码在不同环境产出不同的技能集与不同的 Python 版本。 |

正面证据（避免只报坏消息）：
- 52 个顶层 YAML 技能全部具备 `name/description/version/prompt_template` 四个必填字段（`loader.rs:457-475` 的 `SkillData` 逐条比对），没有一个会因缺字段被拒。
- `templates/miniapp` 19 个文件与 `core/src/miniapp/scaffold.rs:23-157` 的 19 条内嵌路径**一一对应**，无缺失。
- `LOGO.md` 引用的 27 个 `brand/` 路径全部存在（0 缺失）；`gui/src-tauri/icons/` 与 `brand/desktop/` 的 Tauri 标准名齐备。
- `website/THIRD_PARTY_NOTICES.md` 对 three.js 给了版本、许可、许可证全文路径（唯一的正式 NOTICE）。
- `skills/chinese-official-writing/` 是全仓唯一做到"上游 URL + 许可 + 改写边界 + 保留原样声明"的技能包（`SOURCE.md:1-8`、`LICENSE.md:1-18`），可直接作为其他包的模板。

## 6. 测试与门禁缺口

1. **站内链接门禁对绝对同域 URL 失明**：`scripts/check-website-links.py:42` 对 `http(s)://` 直接 `continue`；而 `download.html:59,72,85,105` 用的正是绝对同域 URL → CA-04 的 4 个死链**永远不会**被 `--website` 档拦下。修法：把同域绝对 URL 归一成路径再检查。
2. **`SERVER_ROUTES` 白名单只有 account/admin**（`check-website-links.py:18`），没有 `/control/`；本次实测 `/control/` 只出现在 `data-control-href`，所以不是断链 —— 但白名单与真实路由（网关 `/control/`）不成体系，下一个人写 `href="/control/"` 就会被误判或漏判。
3. **技能 frontmatter 无门禁**：`check_skill_manifest`（verify `--all` 的 63 项之一）按 AGENTS/§8 描述校验 frontmatter/触发词/描述相似度/目录名/文档引用五条断言，但 12 个失效 SKILL.md + 96 个重名仍然存在于树里 → 该门禁的覆盖面（只扫哪些根/是否扫 vendored 子目录）需要核对；本轮**未运行**它，无法给出它的实际结论，只报"问题在树里存在"。
4. **bench 无门禁**：`bench/` 不在 `verify.sh` 任何档位里，所以 0 字节任务可以在库里躺一个月无人发现。
5. **`impact/` 无门禁**：独立 workspace + 无 CI job，见 CA-14。
6. **wheelhouse 无一致性门禁**：`deploy/baota` 的 requirements ↔ wheels 关系没有任何脚本校验（CA-03），`SHA256SUMS` 是打包时现算（`scripts/package_baota.py:107`），只能证明"打出来的包没坏"，不能证明"装的是 pin 的版本"。
7. **生成物与真值无漂移门禁**：`deliverables/website-release-candidate/**`（CA-08）与 `website/assets/brand/**`（CA-11）都靠人手工同步，没有任何比对。

## 7. 未覆盖边界

| 未深读对象 | 体量 | 为什么 | 风险 |
|---|---|---|---|
| `third_party/` | 176,794 文件 / 13.5 GB | 整目录被 git 忽略（`.gitignore:49`），含完整 `blender-4.5.9-windows-x64` 安装树与 `external/claude-code-source`；本轮只列顶层与许可证文件名，未做供应链审计。 | 中-高：它不进发布物，但它是"本机构建依赖"（blender/computer_use 等）。其中 `_garbage_1786680938/_1786681115/_1786681791/_1786681969/_garbage_extra_71575` 五个垃圾目录说明曾有失败清理。 |
| `bench/harnessmm/{data,results,fixtures}` | 368 文件 / 3.13 MB | 基准数据与历史结果，需理解口径才有意义；本轮只读了 `run.py`、`tasks`。 | 低（数据本身不影响运行），但 `bench` 不可运行使这些结果不可复现（CA-09）。 |
| `website/assets/` 二进制（mp4/png/mp3/three.min.js） | 76 文件 / 21.45 MB | 只做存在性与体积；three.min.js 是否与 `THIRD_PARTY_NOTICES.md` 声明版本一致需读压缩源码。 | 低-中：许可已声明，版本一致性未验证。 |
| `brand/` 全部位图外观 | 198 文件 / 13.88 MB | 只做哈希去重与引用存在性，未用 `read_image` 看渲染。 | 中：颜色/留白/安全区是否守 LOGO.md 的 6 条硬规则，本报告**不具备**结论资格（CA-18 只是 sha 相同的静态推断）。 |
| `skills/` 的 3,839 个非 SKILL 资源 | 41.9 MB | 只按扩展名统计（.md 2216、.js 358、.mjs 272、.py 200、.java 153、.go 148…）与二进制筛查（skills 内 `.exe/.dll/.pyd/.whl` = **0**，这点是正面结论）。 | 中：脚本内容是否含后门不在本报告；`SkillInstallScanner`（`loader.rs:13`）才是权威，未运行。 |
| `deliverables/` 5,668 文件 | 678 MB | 只列顶层与 Top-10 大文件；其中 `erp-commercial` 一个目录 5,122 文件。 | 低（不入库），但"哪份是可交付终稿"无法判断。 |
| `licenses/{rust,pyengine,webui}.json` | 199 KB | 未读（依赖许可证清单，属供应链口径的另一半）。 | 低-中：与 CA-02/CA-03 互补，建议由供应链专项读。 |
| 全部运行时行为 | — | 硬约束禁止构建/测试/启动；"加载器最终可见 518/424/425 个技能"是**静态重放**，不是运行期证据。 | 结论方向可靠（规则来自源码），精确数字需一次 `skills list` 实测才能定案。 |

## 8. 建议的下一步（按 ROI 排序）

1. **把 `skills/blender-skills` 从内嵌 git 转成普通目录入库**（删 `.git`），并在 CI 加一条"clone 后 `git ls-files skills | wc -l` 与磁盘一致"的断言 —— 一次改动同时修掉 CA-01 与 94 个技能的发布缺失。
2. **给 codebuddy / trae 各补 `SOURCE.md`+`NOTICE`**（直接抄 `chinese-official-writing` 的体例），把 6 个已有许可证的目录登记进去，其余目录标"来源待确认"或移出主仓 —— 发布前的合规底线（CA-02）。
3. **重建 wheelhouse 并加 pin↔wheel 一致性门禁**：`pip download -r requirements.txt` + `--require-hashes`，同时让 `package_baota.py` 在版本不匹配时直接失败（CA-03）。
4. **修 download 页**：把 4 个死链指向真实发布物（GitHub Releases 或生成 `downloads/latest/`），并把 `check-website-links.py` 的绝对同域 URL 归一化，让门禁能真正拦住（CA-04 + §6-1）。
5. **给 `bench/run.py` 加任务加载校验**（空/缺 `id` 直接报可诊断错误），恢复 `01-refactor.json` 或删除；随后把 bench 接进至少一条 `--fast` 级门禁（CA-09）。
6. **技能去重与漂移收敛**：`.cursor` 镜像改为构建期生成或删除；12 个与 pyengine 同名的技能定唯一真源（CA-06/CA-07）。做完后技能数从 511 候选收敛到 ~400，扫描成本同步下降。
7. **12 个失效 SKILL.md 一次性修掉**（10 个补 `name:`、2 个改名），并把 skip 原因接到前端可见的"技能覆盖率"面板（CA-05）。
8. **降重**：字体抽公共目录 + OFL 清单（-10.3 MB）、`website/assets/brand` 改为生成（-1.2 MB），并在门禁里比对 sha（CA-10/CA-11）。
9. **删除/重建 `deliverables/website-release-candidate/0.2.22`**，把"RC 价格与真值一致"纳入 `check-pricing-config.py`（CA-08）。
10. **三处归档决策**：`impact/`（入 workspace 或归档）、`code-wiki/`（删或生成）、`next-gen-plan//blender//omnipilot//prototypes/`（各加状态首行，`omnipilot/` 改名避免与本地模型名撞车）（CA-14/15/19）。
