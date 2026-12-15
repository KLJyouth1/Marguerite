# 扩展升版、确定性重打包与硬编码基线同步（2026-12-13）

## 1. 本轮改了什么

两版浏览器扩展已升版（manifest 版本号）：assistant `0.1.0 → 0.1.1`、superbrain `0.2.2 → 0.2.3`。
本轮补掉扩展源码里三处写死的旧版本号（选项页静态文本与样式注释）：

| 文件 | 行 | 改动 |
|---|---|---|
| `extensions/assistant/options.html` | 27 | `扩展 0.1.0` → `扩展 0.1.1` |
| `extensions/superbrain/options.html` | 25 | `扩展 0.2.0` → `扩展 0.2.3` |
| `extensions/superbrain/sidepanel-plus.css` | 1 | 注释 `超脑 0.2.2` → `超脑 0.2.3` |

这三处在运行时都会被 `chrome.runtime.getManifest().version` 立即重绘（夹具断言 `optionsVersionLine`
读的是重绘后的值），改静态文本只影响 JS 重绘前的瞬间显示，不改变断言口径。

## 2. 确定性重打包

`node extensions/tests/verify-distribution.cjs --pack` 按当前源码**确定性重算** zip
（固定时间戳 1980-01-01、按路径字节序排序、stored 不压缩），写出新产物到 `extension-dist/`
（旧 zip 保留，未删除任何文件）。本次读数：

| 扩展 | 版本 | zip 文件名 | SHA-256 | 字节 | 文件数 |
|---|---|---|---|---|---|
| assistant | 0.1.1 | `marguerite-assistant-extension-0.1.1-chrome.zip` | `f2ffee04ca6bf564a025b37da0ff8918461ac45cc8ba0971c8065c3b2108b0c7` | 651375 | 18 |
| superbrain | 0.2.3 | `marguerite-superbrain-extension-0.2.3-chrome.zip` | `a5059243deef02f1dd93f56ccad5e63776345308352627f7a2cd2acd4a2ce1ad` | 801552 | 28 |

## 3. 登记同步

| 位置 | 行 | 同步内容 |
|---|---|---|
| `extensions/README.md` | 65-66（`DIST:BEGIN … DIST:END` 登记块） | 两行 SHA-256 换成重打包实测值 |
| `website/download.html` | 127（助手卡片）、181-182（「扩展包校验值」卡片） | SHA-256 换成重打包实测值（文件名与字节数未变） |
| `extensions/tests/README.md` | 247-248（上次实测读数表） | 两行 SHA-256 换成重打包实测值 |

`website/download.html:130` 的下载链接 href 文件名版本未变（仍是 `0.1.1`），无需改动。

## 4. 管理后台安装包链接

`server/app/admin_static/guardian.html:136`：两个安装包链接的 href 文件名与链接文字
从 `0.2.2` / `0.1.0` 同步为 `0.2.3` / `0.1.1`；该行其余内容未动。

## 5. 硬编码基线：语义审查

### 5.1 命中与失效

`C:\Python314\python.exe scripts/check-hardcoded-values.py` 实测：

- 新命中：`website/download.html:130 / url / https://marguerite.gxggm.com/downloads/marguerite-assistant-extension-0.1.1-chrome.zip`
- 基线失效：`website/download.html / https://marguerite.gxggm.com/downloads/marguerite-assistant-extension-0.1.0-chrome.zip`
  （`scripts/hardcoded-baseline.json` entries 第 7055-7063 行，源码里已无该字面量）
- 读数：`hits=1587 baseline=1586 new=1 fixture=189`、`BASELINE_CAP entries=1187 cap=1187`

### 5.2 为什么这个绝对 URL 不能令牌化

它是下载页 `<a href>` 的目标，用户在浏览器里直接点开下载；文件名里带版本号，
与仓库产物一一对应。`extensions/tests/verify-distribution.cjs` 按 manifest 版本推导 zip 文件名，
并要求下载页在同一张卡片里登记同名文件与 SHA-256。改成相对路径或模板令牌会让
「下载地址」与「登记的 zip 文件名 + SHA-256」脱钩，校验就失去对象。
因此该字面量只能作为**受审计的基线条目**存在，不能消除。

### 5.3 为什么旧条目必须释放（prune）而不是续期（renew）

基线条目按 `(file, line_pattern)` 匹配字面量。旧 URL 在源码里已不存在，门禁报「基线失效」。
续期（`renew`）只延长 `expires` 并把 `renew_count` +1，不改变 `line_pattern`，
对已消失的字面量续期只会让失效条目继续留在基线里，条目数也不降。
基线是只减不增的棘轮，所以旧键必须释放、新键按 `add` 登记，条目总数保持 **1187**（= `baseline_cap`，
未净增，`baseline_cap` 未上调）。

### 5.4 change_log 的实际处置（按门禁自身规则，实测后确定）

`scripts/check-hardcoded-values.py` 的 `audit_baseline_changes()` 以
`git show HEAD:scripts/hardcoded-baseline.json` 为 previous，expected 集合 =
「当前 entries 相对 HEAD entries 的 diff」（新增键 → `add`、消失键 → `prune`、同键改值 → `update`）；
每条不在 HEAD change_log 里的记录，其 `(action, file, line_pattern)` 必须恰好落在 expected 内，
既不能多登记也不能重复登记。实测 HEAD 侧读数：

- HEAD `entries` = **1107**、`baseline_cap` = **1107**；工作树 `entries` = **1187**、cap = **1187**
- HEAD **没有** `website/download.html` + `0.1.0-chrome.zip` 这条 entries
- HEAD change_log 共 **399** 条，其中**没有任何**提到扩展包 URL 的记录
- 工作树 change_log 共 **1410** 条，其中提到扩展包 URL 的只有 1 条：
  `add / website/download.html / …0.1.0-chrome.zip / date 2026-12-11`（未提交，且不在 HEAD 里）

因此对 HEAD 而言，本轮基线变更**只有一条 `add`**（新 URL）。若保留旧 URL 的那条 `add` 记录，
或额外追加一条旧 URL 的 `prune` 记录，二者的 `(action, file, line_pattern)` 都不在 expected 内，
门禁会判 `change_log 与实际基线 diff 不匹配`。所以实际处置是：

1. `entries`：第 7055-7063 行的旧条目**原地替换**为新 URL 条目（`file` / `owner` 不变，
   `line_pattern` 换成 0.1.1 的 URL，`since` = `2026-12-13`，`expires` 顺延 90 天 = `2027-03-13`，
   `renew_count` = `0`，不带 `renewed_reason`）；条目总数仍为 1187。
2. `change_log`：随旧条目释放，把那条仅存在于工作树、已无对应 diff 的旧 `add` 记录一并移除，
   并在数组末尾**追加**新 URL 的 `add` 记录（`reason` 含「语义审查」，
   `source_check` = `website/download.html:130`，`evidence` 指向本文件，
   `reviewer` = `marguerite-main-session`，`date` = `2026-12-13`）。
3. HEAD 的 399 条历史 change_log 记录一条未动（脚本的「历史 change_log 被删除或篡改」
   校验只保护 HEAD 里的记录；本轮改动后该校验仍应全绿）。

未做的事：没有改 `baseline_cap`、没有改 `raised_by` / `raised_reason`、没有改任何扫描规则。

## 6. 门禁取证（本次实跑）

| 命令 | 退出码 | 关键读数 |
|---|---|---|
| `node extensions/tests/verify-distribution.cjs --pack` | 1（预期：登记值尚未同步时必然转红） | 写出两份 zip：assistant `sha256=f2ffee04…` `bytes=651375` `files=18`；superbrain `sha256=a5059243…` `bytes=801552` `files=28` |
| `node extensions/tests/verify-distribution.cjs` | 0 | `distribution errors=0 exit=0` |
| `node extensions/tests/run.cjs` | 0 | `syntax files=19 failed=0`；superbrain `assertions=159/159 pageErrors=0`；assistant `assertions=141/141 pageErrors=0` |
| `C:\Python314\python.exe scripts/check-hardcoded-values.py` | 0 | `SCANNED=2248`；`BASELINE_CAP entries=1187 cap=1187`；`SUMMARY hits=1587 baseline=1587 new=0 fixture=189`；无 `[FAIL]` |
| `C:\Python314\python.exe scripts/check-website-links.py` | 0 | `LINK_CHECK PASS files=29 internal_links=715 broken=0` |

`scripts/verify.sh --clean --all` 本轮**未跑**（不在本次改动范围内，另有代理正在改 `verify.sh`），
因此本文件只记录上表这五条命令的实测结果，不构成仓库级的完成声明。

## 7. 后续两次重打包与最终读数（追加记录，不改动以上内容）

以上 §2 / §6 记录的 assistant `651375` 字节、superbrain `801552` 字节，是**第一次**升版打包的读数。
此后本规格又发生两次重打包，那两行读数已过期，本节记录最终状态。

### 7.1 两次重打包的原因

| 次序 | 触发改动 | 实测落点 |
|---|---|---|
| 第 16 项任务 | 管理员版 manifest 的 `web_accessible_resources.matches` 由 `/admin/*` 改为站点根 `https://marguerite.gxggm.com/*`，并加 `use_dynamic_url: true`、`minimum_chrome_version` 提到 `117`：真实 Chromium 把带子路径的 match pattern 判非法并**整包拒载**（CDP `Extensions.loadUnpacked` 报错原文 `Invalid value for 'web_accessible_resources[0]'. Invalid match pattern.`），改动目的是让扩展真的装得上 | `extensions/superbrain/manifest.json` 现值：`matches: ["https://marguerite.gxggm.com/*"]`、`use_dynamic_url: true`、`minimum_chrome_version: "117"`（同一份 manifest 的 `content_scripts[0].matches` 仍是 `https://marguerite.gxggm.com/admin/*`） |
| 第 18 项任务 | 用户版动作链接白名单收紧：`javascript:` / `data:` / `vbscript:`（大小写不敏感、去首尾空白后再判）与 `//host/path` 协议相对链接一律拒绝，被拒动作**不渲染可点按钮**，只留一条说明文案 | `extensions/assistant/assistant.js` 第 166-205 行：`BLOCKED_SCHEMES` + `safeActionUrl()` + `renderActions()` 里的 `act-ignored` 分支 |

### 7.2 最终登记（本次实跑 `node extensions/tests/verify-distribution.cjs`，只读校验模式，未带 `--pack`）

| 扩展 | 版本 | zip 文件名 | SHA-256 | 字节 | 文件数 |
|---|---|---|---|---|---|
| assistant | 0.1.1 | `marguerite-assistant-extension-0.1.1-chrome.zip` | `ac3cb561faf9fe46426a70dd2d772cacc74b71e290e07936610c231eaf86c141` | 653056 | 18 |
| superbrain | 0.2.3 | `marguerite-superbrain-extension-0.2.3-chrome.zip` | `c2af0c0d403e03680f11ecde7a9610d9e3e5f8d7ad9b3eb16bbd477e4831b76b` | 801569 | 28 |

本次实跑输出与真实退出码（退出码取自命令本身，未经管道）：

```
[READ] assistant version=0.1.1 zip=marguerite-assistant-extension-0.1.1-chrome.zip sha256=ac3cb561faf9fe46426a70dd2d772cacc74b71e290e07936610c231eaf86c141 bytes=653056 files=18
[READ] superbrain version=0.2.3 zip=marguerite-superbrain-extension-0.2.3-chrome.zip sha256=c2af0c0d403e03680f11ecde7a9610d9e3e5f8d7ad9b3eb16bbd477e4831b76b bytes=801569 files=28
[PASS] distribution errors=0 exit=0
VERIFY_EXIT=0
```

`errors=0` 意味着该脚本核对的四处全部对齐：两版 manifest 版本号、`extensions/README.md` 的 `DIST:BEGIN … DIST:END` 登记块、
`website/download.html` 的登记值、以及 `extension-dist/` 里磁盘产物的 SHA-256 与按当前源码确定性重算值。

### 7.3 产物与线上状态

- 两次重打包都写向同名路径（脚本按 manifest 版本推导文件名 `extension-dist/marguerite-<目录>-extension-<版本>-chrome.zip`），
  所以第一次打包写出的 0.1.1 / 0.2.3 产物被后一次**原地覆盖**。
- 升版前的旧 zip **保留未删**：`extension-dist/` 当前共 4 份 —— `marguerite-assistant-extension-0.1.0-chrome.zip`（651375 字节）、
  `marguerite-superbrain-extension-0.2.2-chrome.zip`（801552 字节），以及当前生效的 0.1.1（653056 字节）、
  0.2.3（801569 字节，两份时间戳均为 2026/12/14 0:25:14）；本次未删除任何文件。
- **线上 `/downloads/` 的覆盖上传仍未执行**；`verify-distribution.cjs` 只核对本仓库字节，不下载线上副本，
  因此**未上传前不得声称线上与仓库一致**。

本节只记录 `node extensions/tests/verify-distribution.cjs` 这一条命令的实测读数，
`scripts/verify.sh --clean --all` 本次未跑，不构成仓库级的完成声明。
