# MD 修复报告 · md-design scope

- 任务：`audit/md-remediation-2026-12-05/BRIEF-MD.md`
- scope：`audit/md-remediation-2026-12-05/scopes/md-design.txt`（172 份 `.md`，均在 `docs/design/` 下，不含 `docs/design/harnessmm/`）
- 扫描器：`audit/md-remediation-2026-12-05/scan-md.mjs`（只读，未改）
- 执行日期：2026-12-05
- 改动边界：只有 **10 个 `.md`** 被编辑；未动任何代码 / 配置 / 脚本 / 测试；未执行 `git checkout/restore/stash/clean`；未运行构建。
- 事实保护：所有改动只动物理路径写法（链接目标 / 表示法），**未改任何数字、结论、退出码、判定、marker**；`markers` 前后同为 359。

---

## 1. scope 文件数与本报告的分类口径

**scope 文件数：172**（`scopes/md-design.txt` 逐行列出，全部存在，无缺失）。

BRIEF §2 定义的「历史记录」目录是 `docs/audit`、`docs/archive`、`docs/design/harnessmm`、`.trae/.workbuddy` 的会话记忆与 plans。
本 scope **一份都不含**（`harnessmm` 被 scope 文件显式排除 —— scope 只指 `docs/design` 根目录与 `app-shell/ app-ui/ ark-skills/ multitenant/ pixel-prompts/` 子目录）。

因此分类结果是：**current 172 份 / historical 0 份**。
BRIEF §3 点名的「当前读者文档」包含 `docs/design` 根目录，本 scope 整体落在该口径内，故 172 份全部按「当前文档」处置（broken 归零 / fileUrls 归零 / 仓库根绝对路径改相对）。

带 issue 的文件：**before 14 个 → after 6 个**（其余 166 份 broken / fileUrls / absPaths 均为 0，只剩 markers 统计）：

| # | 文件 | after 剩余 | 处置 |
|---|---|---|---|
| 1 | `docs/design/2026-11-11-sandbox-runtime-zero-download.md` | 0 | 已修（14 条 file:///） |
| 2 | `docs/design/2026-11-12-rust-exec-restricted-token-plan.md` | absPaths=2 | 已修（69 条 file:/// + 仓库根路径 2 处）；剩 2 条是 `%USERPROFILE%` 实测值，见 §4.3 |
| 3 | `docs/design/2026-11-09-experience-to-product.md` | 0 | 已修（2 条失效链接） |
| 4 | `docs/design/2026-11-25-cognitive-control-plane.md` | 0 | 已修（4 条失效链接） |
| 5 | `docs/design/session-asset-architecture.md` | 0 | 已修（4 条失效链接） |
| 6 | `docs/design/2026-11-10-reference-pattern-adoption.md` | 0 | 已修（仓库根路径 1 处） |
| 7 | `docs/design/marguerite-modes-2026-11-29.md` | absPaths=1 | 已修仓库根 1 处；剩 1 条 `C:\Users\Administrator\...` 见 §4.3 |
| 8 | `docs/design/mobile-packaging-2026-11-30.md` | 0 | 已修（仓库根 1 处） |
| 9 | `docs/design/multitenant/10-decision-gate.md` | 0 | 已修（仓库根 1 处） |
| 10 | `docs/design/pixel-prompts/00-foundations.md` | 0 | 已修（仓库根 1 处） |
| 11 | `docs/design/2026-11-10-mcp-current-state-gap-and-landing.md` | absPaths=1 | 保留（外部工具安装路径，非仓库路径），见 §4.3 |
| 12 | `docs/design/2026-11-16-workbench-workspace-ia.md` | absPaths=1 | 保留（`[run]` 实测读数原文），见 §4.3 |
| 13 | `docs/design/visual-research-and-requirements-audit-2026-12-02.md` | absPaths=2 | 保留（外部会话归档 `.html`），见 §4.3 |
| 14 | `docs/design/website-authority.md` | broken=7 | **保留**（gitignored 证据日志，仓库门禁按设计判为 SKIPPED），见 §4.2 |

---

## 2. before / after 扫描数字

复跑同一条命令、同一个 scope 文件：

```bash
node audit/md-remediation-2026-12-05/scan-md.mjs \
     audit/md-remediation-2026-12-05/scopes/md-design.txt --json <out>.json
```

| 指标 | before | after | 变化 | 说明 |
|---|---|---|---|---|
| files | 172 | 172 | 0 | scope 未变 |
| **broken** | **17** | **7** | **−10** | 10 条失效相对链接已按 BRIEF「保留文字、去掉链接」处置；剩 7 条 = `website-authority.md` 的 gitignored 证据日志（§4.2），仓库官方门禁判定为 SKIPPED_GITIGNORED |
| **fileUrls** | **83** | **0** | **−83** | `file:///d:/Downloads/Marguerite/...` 全部改为仓库相对路径，且 83 个目标逐一验证存在 |
| **absPaths** | **14** | **7** | **−7** | 7 处**仓库根**绝对路径（`D:\Downloads\Marguerite...`）改为相对路径/占位；剩 7 条是外部机器路径（非仓库定位），§4.3 逐条解释 |
| markers | 359 | 359 | 0 | BRIEF 规定 markers 只统计、不强制清零；本次未动任何「未实现 / 待补 / TODO」表述 |

原始输出行：

```text
before: files=172 broken=17 fileUrls=83 absPaths=14 markers=359
after : files=172 broken=7  fileUrls=0  absPaths=7  markers=359
```

---

## 3. 修复清单（文件:行 → 改了什么）

### 3.1 失效相对链接 10 条（4 个文件）→ 保留文字、去掉链接

目标文件在**工作树、git 索引、git 历史**里都不再存在（逐个验证：`git ls-files` 无命中，`git log --all -- <path>` 只有删除前的旧提交），也没有找到同仓继任文件，故按 BRIEF「找不到就保留文字去掉链接」处置。原锚文本一字未改。

| 文件 | 行 | 原目标 | 处置 |
|---|---|---|---|
| `docs/design/2026-11-09-experience-to-product.md` | 15 | `./2026-11-01-hover-affordance-and-evidence.md` | 去掉链接，保留 `悬停提示层与工作证据条` |
| 同上 | 57 | `../design/2026-11-01-hover-affordance-and-evidence.md` | 去掉链接，保留 `证据条` |
| `docs/design/2026-11-25-cognitive-control-plane.md` | 7 | `./harness-evolution-architecture.md` | 去掉链接，保留 `Harness 演进架构` |
| 同上 | 7 | `../turn-budget.md` | 去掉链接，保留 `回合预算` |
| 同上 | 41 | `../turn-budget.md` | 去掉链接，保留 `turn-budget.md` |
| 同上 | 142 | `./harness-evolution-architecture.md` | 去掉链接，保留 `Harness 演进架构` |
| `docs/design/session-asset-architecture.md` | 7 | `market-and-share-ui-spec.md` | 去掉链接，保留 `市场与分享 UI` |
| 同上 | 7 | `publish-and-fork-sequence.md` | 去掉链接，保留 `发布与 fork 时序` |
| 同上 | 80 | `../../scripts/case_pack.py#L29-L83` | 去掉链接，保留 `case_pack.py:29-83` |
| 同上 | 224 | `publish-and-fork-sequence.md` | 去掉链接，保留 `publish-and-fork-sequence.md` |

> 备注：这 4 个文件里有 15 行原本把`[文字](目标)`整段包在反引号里（`` `[x](y)` ``），渲染出来是字面 markdown、从来不是可点链接；本次只剥掉 `](目标)`，反引号保留，行的语义不变。

### 3.2 `file:///` 本机链接 83 条 → 仓库相对路径（2 个文件）

两个文件都在 `docs/design/` 下，故仓库根相对前缀统一为 `../../`（与同目录既有写法一致，例如 `2026-11-25-cognitive-control-plane.md:38` 的 `../../core/src/harness/working_ledger.rs`）。

- `docs/design/2026-11-11-sandbox-runtime-zero-download.md`：**14 条 / 14 行**（L210、L317–L323、L328、L332、L405、L407、L409、L413）。
  例：L210 `[runtime.rs:684-725](file:///d:/Downloads/Marguerite/core/src/sandbox/runtime.rs#L684-L725)`
  → `[runtime.rs:684-725](../../core/src/sandbox/runtime.rs#L684-L725)`
- `docs/design/2026-11-12-rust-exec-restricted-token-plan.md`：**69 条 / 42 行**（L12、L13、L31–L40、L93、L95、L96、L102、L105、L106、L128–L133、L139、L145–L155、L165、L178、L179、L205、L219、L771；其中 L31/L36/L39/L139/L145/L146/L148/L149/L150/L151/L152/L153/L154/L155 一行含 2–4 条链接）。
  例：L31 `[exec.rs:313-315](file:///d:/Downloads/Marguerite/core/src/security/exec.rs#L313-L315)`
  → `[exec.rs:313-315](../../core/src/security/exec.rs#L313-L315)`

一致性校验：83 条的 `#L…-L…` 行号锚**原样保留**（那是证据坐标，删了就丢信息）；83 个去前缀后的目标路径**逐一 `Test-Path` 通过**（`core/src/**`、`pyengine/src/opensquilla/**`、`scripts/sandbox/**` 均存在）。改后 `broken` 未因这些新链接增加任何一条（见 §2、§6）。

### 3.3 仓库根绝对路径 7 处 → 相对路径 / 占位（7 个文件）

| 文件:行 | 原文 | 改为 | 理由 |
|---|---|---|---|
| `2026-11-10-reference-pattern-adoption.md`:686–687 | `--directory "d:\Downloads\Marguerite\prototypes\reference-patterns-2026-11-10"` | `--directory "prototypes\reference-patterns-2026-11-10"`，注释补「在仓库根目录执行」 | 目录真实存在（`prototypes/reference-patterns-2026-11-10/index.html`），改后命令在仓库根直接可跑 |
| `2026-11-12-rust-exec-restricted-token-plan.md`:440 | `D:\Downloads\Marguerite\Cargo.toml` | `<仓库根>\Cargo.toml` | 该行标签本就是「工作区（仓库根）」，判定列 `ok/被拒(code=1)` 一字未动 |
| 同上:587 | `type D:\Downloads\Marguerite\Cargo.toml` | `type <仓库根>\Cargo.toml` | 同上；读数 `0 / 1（Access is denied.）` 未动 |
| `marguerite-modes-2026-11-29.md`:6 | `(D:\Downloads\Marguerite)` | `(the repo root on that machine)` | 句子在说「未提交改动只在那台机器上」，指代的是仓库，不是某盘符 |
| `mobile-packaging-2026-11-30.md`:208 | `` `D:\Downloads\Marguerite` 上切 `muse-bridge` `` | 在仓库根目录切 `muse-bridge` | 构建最短路径的说明，读者在任意 clone 都适用 |
| `multitenant/10-decision-gate.md`:125 | `$env:PYTHONPATH="d:\Downloads\Marguerite\server"` | `$env:PYTHONPATH="<仓库根>\server"` | 复跑命令，其余行（`E:\agent-work\pgsql\...`、`-p 55432`）原样未动 |
| `pixel-prompts/00-foundations.md`:3 | 适用仓：`d:\Downloads\Marguerite`（Marguerite 工作台） | 适用仓：`<仓库根>`（Marguerite 工作台） | 文档头声明适用仓库（原文为引用行），不应绑死作者盘符 |

**总计改动量**（`git diff --numstat`，10 个文件）：`72 insertions / 72 deletions` —— 行级替换、无净增删，无附带改动。

---

## 4. 历史豁免 / 保留项清单

### 4.1 历史文档豁免：**0 份**

本 scope 不含 BRIEF §2 点名的任何历史目录（`docs/audit` / `docs/archive` / `docs/design/harnessmm` / `.trae/.workbuddy`），所以没有「历史豁免」这一类。scope 里的 `docs/design/harnessmm` 基准数据由 scope 文件本身排除，本报告未触碰。

### 4.2 政策型豁免：`docs/design/website-authority.md` 7 条（broken=7 的唯一来源）

代表例（全部 7 条同性质）：

- L17 `[original-verify-before-detach.log](assets/website/original-verify-before-detach.log)`
- L216 `[verify-negative-playsinline.log](assets/website/verify-negative-playsinline.log)` / `[verify-restored-playsinline.log](...)`
- L223 `[doc-links-scan.log](assets/website/doc-links-scan.log)`
- （另有 L18、L217 ×2，合计 7 条）

**保留理由（三重证据）**：

1. **目标不可能存在于仓库**：`.gitignore:11:*.log` 命中全部 7 条 —— `git check-ignore -v` 对每条都返回 `.gitignore:11:*.log`；`git ls-files` 对 7 条全部无命中（从未被跟踪）。按 BRIEF，这些不是「同仓真实文件」，而是本机跑门禁产生的日志。
2. **仓库自己的门禁就是按「跳过」设计的**：`scripts/check-doc-links.py` 段注释原文 —— “A second worktree reported **49 reds**, every one of them pointing at `artifacts/` or `assets/website/*.log` — paths `.gitignore` deliberately excludes. Those links were not broken; they pointed at files that are not supposed to be in the tree at all.” 判定顺序是 `tracked_but_missing`（红）→ `ignored + 有 `<!-- gitignored-ok -->` 标注`（`SKIPPED_GITIGNORED`）→ 其余（红）。
3. **实测**：这 7 条所在行（L17、L18、L216、L217、L223）都带 `<!-- gitignored-ok -->` 标注；跑官方门禁得到 `SCANNED=583 / SKIPPED_GITIGNORED=7 / [PASS] / exit 0`，跳过清单里逐条点名的正是这 7 条（见 §6）。

**结论**：这 7 条是「已解释项」，不是「未修完」。为了让 `scan-md.mjs` 的数字归零而删掉链接/标注，等于**删掉别人的证据指针**，并会让官方门禁从「跳过并打印」退化成「无从判断」，故不动。

### 4.3 外部机器路径保留：7 条 absPaths（全部非仓库定位）

| 文件:行 | 原文 | 为什么不改 |
|---|---|---|
| `2026-11-12-rust-exec-restricted-token-plan.md`:441 | `C:\Users\Administrator` | 该行标签是 `%USERPROFILE%`，值是**实测机器值**；同表其余行（`C:\windows\System32\...`、`C:\Program Files`、`D:\temp`）同为字面探针目标，改一处就破坏表内一致性 |
| 同上:588 | `dir C:\Users\Administrator\Desktop` | 这是**实际跑过的命令原文**（`0 → 1（Access is denied.）`）；改写命令即篡改 `[run]` 证据 |
| `2026-11-16-workbench-workspace-ia.md`:157 | `C:\Users\Administrator\.marguerite\studio\projects` | 冻结代码块里的**运行时读数**（8 个工程计数那一行），属于实测快照 |
| `marguerite-modes-2026-11-29.md`:45 | `C:\Users\Administrator\...` / `D:\...` | 句子在说「这个 Linux VM 访问不到 Noah 的 Windows 路径」，路径本身就是陈述对象 |
| `2026-11-10-mcp-current-state-gap-and-landing.md`:361 | `c:\Users\Administrator\.trae-cn\plugins\trae-remote-official\*\` | 表格里「Trae 插件声明格式」的**第三方工具安装路径**，不是本仓路径，改了就指不到被观察的对象 |
| `visual-research-and-requirements-audit-2026-12-02.md`:4 | `D:\Downloads\Marguerite 会话全量归档.html` | 注意这不是仓库根：是 `D:\Downloads\` 下、与仓库目录**同级**的会话归档 `.html`（本机实测存在，文件名以 `Marguerite ` 开头才被正则截断）。属于外部信息源 |
| 同上:5 | `D:\Downloads\Marguerite 进度看板.html` | 同上（进度看板导出） |

BRIEF 只要求把**仓库根路径**改成相对路径（本节不含仓库根），并期望外部证据路径保留；以上 7 条为「外部 / 实测 / 第三方」路径，故按原样保留并在此逐条登记。

---

## 5. 未修完项与风险

**未修完（本 scope）：0 条。** 没有遇到「目标可能在哪、但拿不准」的条目；10 条失效链接全部有确定的「目标已不存在」证据，7 条自留项各有确定的保留依据，因此没有需要人工判定的悬置项。

**跨 scope 待人工（不属于我，未改）**：

- `docs/development.md`:208 与 :213 两处写「见 `docs/turn-budget.md`」，该文件**已不在仓库**（`git ls-files` 无命中；`git log --all` 只有删除前提交）。因为写在行内反引号里，`scan-md.mjs` 与 `check-doc-links.py` 都不会把它们算成链接，但读者点不开。`docs/development.md` 属 `md-docs` scope，本报告只登记不改。

**风险与说明**：

1. `website-authority.md` 的 7 条日志链接对**clone 读者**不可点开（本机当前也不存在这些日志，需重跑 `verify.sh --website` 才再生）。这是作者留的「可复跑证据指针」，属既定口径（§4.2）；若主线要求「对读者零死链」，需要产品级决定（例如把这些日志改成 `artifacts/` 下的引用并在正文写明复跑命令），不宜由本任务单方面改写。
2. 我把 `rust-exec-restricted-token-plan.md` 两张 `[run]` 表里的工作区探针路径写成 `<仓库根>`：**判定列、退出码、`Access is denied.` 文本一字未改**，但严格说表内从此多了一个占位符，若复跑者直接复制需替换。这是「去本机路径」与「保留可复跑性」之间我选的最小改动；如需保留字面路径，回退只需改回 2 行。
3. `check-design-authority.py` 当前 exit 1（`rust_non_test_let_discard: 488（baseline 483）regressed`）。这是 **Rust 计数**回归，与本次 .md 改动无因果关系（本 scope 未碰任何 `.rs`），也不属于 BRIEF 的 broken/fileUrls/absPaths 口径；本报告未处理、也不该由本任务处理。`check-doc-size.py` exit 0。
4. `markers=359` 保持原值：BRIEF 明确「markers 只做统计，不强制清零（很多『未实现』是诚实状态说明）」，本次逐条核对未把任何 `未实现/待验证` 改写成 `已完成`。

---

## 6. 复查命令与输出摘要

### 6.1 指定扫描器（before / after 同一命令、同一 scope）

```bash
# before
node audit/md-remediation-2026-12-05/scan-md.mjs \
     audit/md-remediation-2026-12-05/scopes/md-design.txt --json %TEMP%\md-before-md-design.json
# after
node audit/md-remediation-2026-12-05/scan-md.mjs \
     audit/md-remediation-2026-12-05/scopes/md-design.txt --json %TEMP%\md-after-md-design.json
```

```text
before: files=172 broken=17 fileUrls=83 absPaths=14 markers=359
after : files=172 broken=7  fileUrls=0  absPaths=7  markers=359
```

after 的 7 条 broken / 7 条 absPaths 已在上文逐条落位：broken 7 条 100% 命中 `website-authority.md`（§4.2 政策豁免），absPaths 7 条 100% 是外部机器路径（§4.3）。

### 6.2 仓库官方相对链接门禁（补证：证明我的改动没有把全仓链接改坏）

```bash
python scripts/check-doc-links.py
```

```text
SCANNED=583
SKIPPED_GITIGNORED=7
       skip docs/design/website-authority.md:17  ->  docs/design/assets/website/original-verify-before-detach.log
       skip docs/design/website-authority.md:18  ->  docs/design/assets/website/original-verify-after-detach.log
       skip docs/design/website-authority.md:216  ->  docs/design/assets/website/verify-negative-playsinline.log
       skip docs/design/website-authority.md:216  ->  docs/design/assets/website/verify-restored-playsinline.log
[PASS] 1505 relative links across 583 first-party docs all resolve
EXIT=0
```

→ 全仓 1505 条相对链接（含我新写的 83 条 `../../…` 目标）**全部可解析**；唯一未被判红的不存在目标就是 §4.2 那 7 条 gitignored 日志。这条证据同时说明 3.1 的「去掉链接」没有留下新的悬空目标。

> 复跑记录：首次取证为 `SCANNED=583 / EXIT=0`；写完本报告后同命令复跑为 `SCANNED=584 / SKIPPED_GITIGNORED=7 / EXIT=0`（`SCANNED` 变动来自并发其它 agent 新增文档，跳过清单与 [PASS] 不变）。

### 6.3 其他取证

```bash
git diff --numstat -- <10 个被改文件>     # 72 insertions / 72 deletions，10 files
git check-ignore -v -- docs/design/assets/website/*.log   # 7/7 命中 .gitignore:11:*.log
git ls-files -- docs/design/assets/website/*.log          # 0 hit（从未被跟踪）
python scripts/check-doc-size.py                          # EXIT=0
python scripts/check-design-authority.py                  # EXIT=1，rust_non_test_let_discard 回归（与 .md 无关，见 §5）
```

**结论**：当前文档口径下 broken 从 17 → 7（10 条已修 + 7 条已解释的政策豁免），fileUrls 从 83 → 0，仓库根绝对路径从 7 → 0；改动限于 `.md`，只改路径表示法，未改任何数字与结论。
