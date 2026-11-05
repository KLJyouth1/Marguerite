# C 盘空间清理、迁移与防复发审计（2026-11-03）

> 状态：已按实测收口。C 可用 **1.377 → 31.818 GiB**，doctor 验收 exit 0；增长预算仍为 exit 1，不能把“垃圾已不再增长”宣称为完成。
> 口径：表中 GB/GiB 均按 `bytes / 1073741824`；目录占用是逻辑文件字节，实际释放以 `Get-PSDrive C` 的可用字节差为准。扫描不跟随 junction/reparse point。

## 1. 基线与扫描方法

- 初始：C 总容量 484,992,393,216 字节，可用 **1,478,709,248 字节 = 1.377 GiB**；D 可用 121.718 GiB；E 可用 236.476 GiB。
- 串行执行 `E:\agent-work\c-drive-hygiene\scan_c.py`：扫描 **4,315,288 个文件 / 34,015 个目录**，耗时 294.895 秒，exit 0；10 个系统拒绝访问点已记录在原始 JSON，未伪造其大小。
- 第二轮仅深扫 AppData、`.workbuddy`、`.trae-cn`：1,857,433 个文件，50.674 秒，exit 0。
- 原始证据：`E:\agent-work\c-drive-hygiene\c-scan.json`、`deep-scan.json`、`scan.log`。
- 扫描时存在多个 cargo/rustc，工作目录在 E/D；未停止这些进程，未清理其构建目录。

## 2. 清理前 C 盘前 40 个目录（深度 3–4）

| # | 路径 | 字节 | 最近写入 |
|---:|---|---:|---|
| 1 | `C:\Users` | 349151784511 | 2026-11-03T18:43:50+08:00 |
| 2 | `C:\Users\Administrator` | 349051848198 | 2026-11-03T18:43:50+08:00 |
| 3 | `C:\Users\Administrator\AppData` | 264227679429 | 2026-11-03T18:41:54+08:00 |
| 4 | `C:\Users\Administrator\AppData\Local` | 181594707155 | 2026-11-03T18:41:54+08:00 |
| 5 | `C:\Users\Administrator\AppData\Roaming` | 82556664421 | 2026-11-03T18:41:41+08:00 |
| 6 | `C:\Program Files` | 42070410979 | 2026-11-03T18:43:54+08:00 |
| 7 | `C:\Windows` | 35045607800 | 2026-11-03T18:41:05+08:00 |
| 8 | `C:\Program Files (x86)` | 26189296092 | 2026-11-03T18:38:00+08:00 |
| 9 | `C:\ProgramData` | 18190443952 | 2026-11-03T18:45:45+08:00 |
| 10 | `C:\ProgramData\Microsoft` | 12647603751 | 2026-11-03T18:44:46+08:00 |
| 11 | `C:\Users\Administrator\anaconda3` | 11623036821 | 2026-09-20T14:59:35+08:00 |
| 12 | `C:\Windows\System32` | 11002430823 | 2026-11-03T18:37:04+08:00 |
| 13 | `C:\Python314` | 10923779780 | 2026-10-31T23:18:39+08:00 |
| 14 | `C:\ProgramData\Microsoft\VisualStudio` | 10794224994 | 2026-03-19T23:02:30+08:00 |
| 15 | `C:\ProgramData\Microsoft\VisualStudio\Packages` | 10787840449 | 2026-03-19T23:02:30+08:00 |
| 16 | `C:\Python314\Lib` | 10751113330 | 2026-10-31T23:18:39+08:00 |
| 17 | `C:\Python314\Lib\site-packages` | 10689907827 | 2026-10-31T23:18:39+08:00 |
| 18 | `C:\Users\Administrator\AppData\Local\Programs` | 10012473492 | 2026-11-03T13:19:57+08:00 |
| 19 | `C:\Users\Administrator\.rustup` | 9384495069 | 2026-10-29T22:04:04+08:00 |
| 20 | `C:\Users\Administrator\.rustup\toolchains` | 9354250256 | 2026-10-29T22:04:04+08:00 |
| 21 | `C:\Windows\WinSxS` | 8874970769 | 2026-08-16T02:09:19+08:00 |
| 22 | `C:\Users\Administrator\Doubao` | 8231939415 | 2026-11-03T15:47:15+08:00 |
| 23 | `C:\Users\Administrator\Doubao\chats` | 8202992469 | 2026-11-03T15:47:15+08:00 |
| 24 | `C:\Users\Administrator\.workbuddy` | 8172360007 | 2026-11-03T18:19:33+08:00 |
| 25 | `C:\Program Files\JetBrains` | 7737898719 | 2026-09-08T14:59:44+08:00 |
| 26 | `C:\Users\Administrator\AppData\Local\Marguerite` | 7461225170 | 2026-11-03T18:41:44+08:00 |
| 27 | `C:\Users\Administrator\WorkBuddy` | 7387181452 | 2026-09-29T18:14:31+08:00 |
| 28 | `C:\Users\Administrator\.codebuddy` | 6919388457 | 2026-11-03T18:18:38+08:00 |
| 29 | `C:\Users\Administrator\WorkBuddy\20260328023312` | 6783621991 | 2026-03-29T16:48:41+08:00 |
| 30 | `C:\Users\Administrator\.codebuddy\plugins` | 6528643102 | 2026-10-09T17:32:43+08:00 |
| 31 | `C:\Users\Administrator\anaconda3\pkgs` | 5719582351 | 2026-09-20T14:48:46+08:00 |
| 32 | `C:\Windows\System32\DriverStore` | 5680928146 | 2026-11-03T05:21:48+08:00 |
| 33 | `C:\Windows\System32\DriverStore\FileRepository` | 5679371780 | 2026-11-03T05:21:48+08:00 |
| 34 | `C:\Program Files (x86)\Microsoft SDKs` | 5676956136 | 2026-02-06T10:20:00+08:00 |
| 35 | `C:\Program Files\dotnet` | 5515222322 | 2026-09-07T09:04:49+08:00 |
| 36 | `C:\Users\Administrator\AppData\Local\ms-playwright` | 5177226696 | 2026-11-03T14:00:11+08:00 |
| 37 | `C:\Windows\Installer` | 5171441734 | 2026-11-01T23:11:10+08:00 |
| 38 | `C:\Users\Administrator\.workbuddy\workspace` | 5037361550 | 2026-11-03T17:24:57+08:00 |
| 39 | `C:\marg_audit_build_wip2` | 4626685868 | 2026-11-02T23:37:34+08:00 |
| 40 | `C:\marg_audit_build_wip2\release` | 4626684571 | 2026-11-02T23:37:34+08:00 |

### 指定重点目录补充（清理前）

| 路径 | 字节 | 文件数 | 处置 |
|---|---:|---:|---|
| `C:\Users\Administrator\.trae-cn` | 1875542024 | 31107 | 仅审计；memory/attachments 保留 |
| `.trae-cn\assistant` | 64875903 | 1594 | 无可验证完成且过期的安全清理项 |
| `.trae-cn\memory` | 868025 | 273 | 白名单，未动 |
| `.trae-cn\plugins` | 100883319 | 2152 | 未动 |
| `.trae-cn\attachments` | 391847128 | 182 | 用户上传件，未动 |
| `AppData\Local\Temp` | 1208205524 | 581 | >7 天候选为 0；数据库不删 |
| `AppData\Local\Marguerite` | 7461225170 | 103884 | 仅旧安装备份/安装器与旧文本日志 |
| `AppData\Local\Programs` | 10012473492 | 13404 | 应用本体，未动 |
| `AppData\Local\ms-playwright` | 5177226696 | 4111 | 迁至 E，junction 保留原路径 |
| `AppData\Local\pip` | 97037944 | 102 | 可重建缓存，已清 |
| `AppData\Local\npm-cache` | 420507638 | 6916 | 可重建缓存，已清 |
| `AppData\Local\uv` | 2383163608 | 80871 | 可重建缓存，已清 |
| `AppData\Local\Packages` | 381856859 | 7095 | 应用数据，未动 |
| `.cargo\registry` | 2332605564 | 73559 | 活动 rustc 正在引用，未迁 |
| `.rustup` | 9384495069 | 255839 | 当前工具链，未动 |
| `Windows\WinSxS` | 8874970769 | 71477 | 只报数，未动 |
| `ProgramData\Package Cache` | 1104174627 | 298 | 安装修复缓存，未动 |

`C:\Windows\Temp` 与 `C:\Windows\SoftwareDistribution\Download` 本轮没有进入有效目录统计；过期文件 dry-run 为 0。回收站由 Shell COM 实测为 **0 项 / 0 字节**。仓库 `node_modules` 未清理；缓存路径中的 `node_modules` 也被保护过滤器跳过。`C:\marg_audit` 含审计脚本、截图与证据，未删。

## 3. 谁在长

时段口径：`今天 = 2026-11-03 00:00 起`；`近 3 天 = 2026-10-31 00:00 至今天 00:00`；其余为更早。按文件 mtime 统计，不把 mtime 当作每日精确新增量。

| 目录 | 今天 | 近 3 天（不含今天） | 更早 | 增长主力 |
|---|---:|---:|---:|---|
| `.trae-cn\assistant` | 3,029,886 B / 5 文件 | 54,832,505 B / 453 文件 | 7,013,432 B / 1136 文件 | `work/` 58,225,757 B，占该目录约 89.75%，主要是截图与日志 |
| `AppData\Local\Temp` | 59,471,019 B / 207 文件 | 1,148,734,505 B / 374 文件 | 0 | 安装器/压缩包 991,914,178 B；日志 150,379,663 B |

具体例子：

1. `Temp\rel_0220\Marguerite_0.2.20_x64_en-US.msi` — 522,194,461 B。
2. `Temp\rel_0220\Marguerite_0.2.20_x64-setup.exe` — 432,473,253 B。
3. `Temp\persona_mine\normalized.jsonl` — 135,123,440 B。
4. `.trae-cn\assistant\2026-11-02\ai-news-verify\work\shots\01b-artificial-analysis-index.png` — 1,807,865 B。
5. `.trae-cn\assistant\2026-11-02\marguerite-closeout\work\gateway.log` — 1,224,450 B。

另一个必须止血的运行数据点是 `AppData\Roaming\Trae CN\ModularData\ai-agent\database.db`，扫描时 **9,912,324,096 B**；它属于数据库证据/会话状态，按红线未删、未迁。

## 4. 清理：先 dry-run，再执行

完整 dry-run 与执行日志：`cleanup-dry-run.log`、`cleanup-apply.log`、`cleanup-apply-2.log`、`cleanup-apply.json`。首次执行在非必要的空目录清理阶段遇到 PowerShell 空引用；当时文件删除循环已结束，去掉该空目录步骤后复跑，后续类别 exit 0。下表的“删除字节”来自文件逐项计数；“实测释放”来自各类别执行前后的 C 可用空间差，二者因硬链接、分配粒度及并发写入而不同。

| 类别 | dry-run 文件/字节 | 实际删除 | 为什么可删 | 实测释放字节 |
|---|---:|---:|---|---:|
| Marguerite 旧 GUI 备份与下载安装器 | 42 / 3,738,221,553 | 42 / 3,738,221,553 | 当前 exe 保留，旧备份与安装器可重建/重下 | 3,694,407,680 |
| CodeBuddy >7 天日志 | 24 / 5,068,844,601 | 24 / 5,068,844,601 | 纯文本旧日志，不是会话数据库 | 5,068,906,496 |
| C 盘遗留 Cargo target | 46,360 / 6,806,733,000 | 46,360 / 6,806,733,000 | 均有 `CACHEDIR.TAG`，活动构建命令行无引用 | 6,328,516,608 |
| npm/pip/uv/pnpm/bun/Cypress/Codex 缓存 | 276,085 / 11,326,787,907 | 276,085 / 11,326,787,907 | 可重建下载缓存；仓库依赖排除 | 10,279,415,808 |
| Marguerite >7 天启动/GUI 日志 | 9 / 1,746 | 9 / 1,746 | 旧文本日志 | 0（低于分配粒度/被并发变化抵消） |
| WorkBuddy >7 天日志、过期 Temp | 0 / 0 | 0 / 0 | 无可清项 | 0 |

整目录删除仅限两个 Cargo target：`C:\marg_audit_build_wip2` = **4,626,685,868 B**，`C:\Users\Administrator\mgt_1` = **2,180,047,132 B**。其余类别均按文件掩码/缓存规则删除，没有把用户目录整棵删掉。

日常防复发脚本首跑另有 dry-run 证据 `hygiene-real-report-2.log`：1 个过期 Temp + 27 个旧日志；`-Apply` 实际删除 **28 文件 / 327,877,710 B**，失败 0，exit 0，C 实测增加 **327,921,664 B**。`_audit2` 等审计目录在 dry-run 复核后加入保护，未删除其中的证据日志。

- 清理合计：删除逻辑字节 **26,940,588,807 = 25.090 GiB**。
- 清理前后 C 可用：1,478,709,248 → 26,849,054,720 字节；实测增加 **25,370,345,472 = 23.628 GiB**，清理后为 **25.006 GiB**。
- 没有删除 `.db/.db-wal/.db-shm`、git、用户上传件、memory、`.qa-tmp`、仓库、仓库 `node_modules` 或 E/D 构建目录。`.qa-tmp` 单独实测为 2 个文件 / 10,526 B，其中 `.db/.db-wal/.db-shm` 为 0 个；目录仍整体保护。

## 5. 迁移

| 项 | 原路径 → 新路径 | 迁移前字节 | 方式与验证 | C 实测释放 |
|---|---|---:|---|---:|
| Playwright | `AppData\Local\ms-playwright` → `E:\caches\ms-playwright` | 5,177,232,636 | robocopy 后 4,111 文件/字节数一致；原路径 junction；`PLAYWRIGHT_BROWSERS_PATH` 持久化；原路径 chrome.exe 可达 | 5,151,907,840 |
| Gradle | `C:\Users\Administrator\.gradle` → `E:\caches\gradle-home` | 2,509,114,315 | 单线程复制过慢后安全停止（源未删），16 线程续传；20,156 文件/字节数一致；原路径 junction | 2,532,687,872 |
| Cargo target | 用户级 `CARGO_TARGET_DIR=E:\cargo-target` | 新建 | 持久用户变量；真实 doctor 构建产生 3,920 文件 / 5,185,716,781 B，测试 exe 位于 E | 不重复计清理量 |
| TEMP/TMP | 用户级 `D:\temp` | 新建 | 新进程实测写 `D:\temp\marguerite-temp-verification.txt` | 不涉及 |
| npm | `D:\caches\npm` | 新建 + 残余 205,784,605 | `npm config set cache`；`npm cache add semver@7.7.3` exit 0；合并复制已核对，但源目录剩一个被占用的 13,883,392 B exe，**junction 未建** | 旧缓存主要部分已计清理 |
| pip | `AppData\Local\pip` → `E:\caches\pip` | 空目录 | 持久 `PIP_CACHE_DIR`；junction 已建并 `dir` 验证；six 下载写入 `http-v2` | 旧缓存已计清理 |
| uv | `AppData\Local\uv` → `E:\caches\uv` | 2 个 0 B `.git` 标记 | 标记逐个复制核对后迁移；junction 已建并 `dir` 验证 | 旧缓存已计清理 |
| Cargo registry | `C:\Users\Administrator\.cargo\registry` | 2,332,605,564 | **未迁**：活动 rustc 命令行仍引用该目录，避免破坏并发构建 | 0 |

`dir` + `Get-Item` 的 junction 确认摘录：

```text
C:\Users\Administrator\AppData\Local\ms-playwright  Junction  {E:\caches\ms-playwright}
C:\Users\Administrator\.gradle                      Junction  {E:\caches\gradle-home}
C:\Users\Administrator\AppData\Local\pip            Junction  {E:\caches\pip}
C:\Users\Administrator\AppData\Local\uv             Junction  {E:\caches\uv}
```

四处 `dir` 均能读到目标目录内容；npm/target/TEMP 未建 junction 的原因见第 8 节。迁移命令与逐项 JSON 保存在 `E:\agent-work\c-drive-hygiene\migrate_dir.ps1` 与 `migration-*.json`。当前会话为管理员；未伪造权限或迁移结果。

## 6. 防复发机制

**agent 任务产物与增长原因**：`.trae-cn\assistant\*\work\` 的截图/日志、Temp 的 `rel_*` 安装器与探针文件、`.workbuddy\logs\sandbox\` 沙箱日志、Trae `ai-agent` 的命令输出与数据库都是任务/agent 运行产物。它们持续增长是因为默认路径落在 C、每个任务新建目录、历史日志无统一保留期、安装包/构建 target 可反复生成且数据库只追加。下次收敛链路是：新任务只写 `E:\agent-work\<task-slug>`，构建/缓存离开 C；每天先按白名单和 3 天保留期清理，再写快照，最后由预算门禁点名超限目录；数据库与证据不靠删除解决。

- `scripts/disk-hygiene.ps1`：默认 dry-run，`-Apply` 才删除；C 可用 <30 GiB 或 <15% 告警；保护 memory、attachments、数据库、git、仓库 node_modules、outputs、证据扩展名与 E/D target；按 3 天规则处理 Temp、旧日志和带完成标记/outputs 的任务 work 中间产物。
- `scripts/check-disk-budget.py`：读取 `-Report` JSON，独立按最近 3 天快照重算 C 消耗与目录增长；C <30 GiB 或任一增长率 >2 GiB/天 exit 1；历史不足 exit 2，不冒充通过。
- `docs/agents/02-build-and-test.md` 已加入硬条文：任务产物只写 `E:\agent-work\<task-slug>\`；构建 target 默认 E；日志单文件 64 MiB 滚动、最多 5 份、按 3 天清理；证据永不自动删除。
- `package_app.cmd` 默认 target 改为 `E:\cargo-target\marguerite-package`（覆盖变量 `MARGUERITE_PACKAGE_TARGET`）；`package_full.cmd` 改为 `E:\cargo-target\marguerite-full-package`（覆盖变量 `MARGUERITE_FULL_TARGET`）。两文件保持 GBK+CRLF，`check-batch-parse.py` 对两者均 exit 0。
- `verify.sh` 的 `mktemp` 继承已迁到 D 的 `TMP`；未引入新的 C 盘大文件默认路径。

## 7. 验收证据

- 最终 C 可用空间：`Get-PSDrive C` 实测 **34,164,113,408 B = 31.818 GiB**；相对初始 1,478,709,248 B 净增加 **32,685,404,160 B = 30.441 GiB**（已包含并发写入影响，不是把删除量与迁移量简单相加）。
- `cargo test -p marguerite-core --lib doctor::tests::disk_free_over_threshold_ok -- --exact`：**exit 0**；`running 1 test`，`test doctor::tests::disk_free_over_threshold_ok ... ok`，`test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5424 filtered out; finished in 0.02s`。完整日志 `E:\agent-work\c-drive-hygiene\doctor-test.log`。
- `disk-hygiene.ps1` 隔离 fixture：`-Report` exit 0，识别 4 个候选且 dry-run 未删文件；`-Apply` exit 0，仅删除这 4 个文件（80 B），outputs、截图、`.qa-tmp` 数据库、memory、attachments 五类保护项全部保留。
- 真实 `disk-hygiene.ps1 -Report`：exit 0，JSON 为 `E:\agent-work\disk-hygiene\latest.json`。真实 `check-disk-budget.py`：**exit 1**，20:39:43 起 0.020112847 天内 C 可用从 34,350,977,024 降到 34,207,055,872 B，消耗速率 **6.664 GiB/天 > 2**。Temp / Marguerite / Trae ai-agent 分别为 1.508 / 1.253 / 1.519 GiB/天，均未单独超阈值；监视目录合计净减少 235,440,808 B，但 C 总消耗 143,921,152 B，故约 **379,361,960 B** 增长在监视范围外，未伪造归因。
- 预算脚本自证：正常 fixture exit 0；把 64 GiB fixture 的阈值调为 65 GiB 后 exit 1；把 `E:\fixture\stable` 写成 3 GiB/天增长后 exit 1，并准确点名该目录。
- Cargo 新构建落 E：`E:\cargo-target` 实测 3,920 文件 / **5,185,716,781 B = 4.830 GiB**；`E:\cargo-target\debug\deps\marguerite_core-0ae49d33f69d8d89.exe` 为 124,130,304 B，mtime `2026-11-03 21:34:41`。
- 每日计划任务：`MargueriteDiskHygiene` 已登记并回读为 `Ready / Enabled=True`，每天 03:30 顺序执行 `-Apply`、`-Report`、预算门禁；使用 S4U、最高权限、错过时间后补跑、1 小时超时与忽略新实例。

## 8. 未完成项/边界（最终）

- **增长预算尚未转绿**：真实门禁 exit 1（6.664 GiB/天）；379,361,960 B 的窗口增长在现有监视范围外，需后续增加归因快照，不得宣称“垃圾已不再增长”。
- Cargo registry 因活动构建未迁；不得在活动 cargo/rustc 仍存在时强行操作。构建全部结束后可执行：`powershell -NoProfile -ExecutionPolicy Bypass -File E:\agent-work\c-drive-hygiene\migrate_dir.ps1 -Source C:\Users\Administrator\.cargo\registry -Destination E:\caches\cargo-registry`。
- **target / TEMP 没有用 junction 冒充迁移**：target 由持久 `CARGO_TARGET_DIR` 与打包脚本默认路径改到 E；TEMP/TMP 由用户环境变量改到 D。旧 Temp 仍有近期文件与运行中占用，未强行替换目录。npm 源目录也剩一个被占用 exe，故未建 junction；新写入已走 D 缓存。
- Google Play Games 的 80 GiB 用户镜像、Trae 数据库、应用本体、用户文档、审计证据均未删未迁；它们不是“垃圾”。
- 现有长驻进程的环境块不会因设置用户变量而立即重载；需要重启相应应用/终端才能继承新 TEMP/TMP 与缓存路径。
