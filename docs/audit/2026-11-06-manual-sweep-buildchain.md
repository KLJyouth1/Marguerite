# Marguerite 打包链与脚本层人工逐文件审计（2026-11-06）

> 状态：本次构建链与脚本层**静态复核已收口，运行时验证未执行**。最终覆盖表与结论见第五节以后。第一至第四节保留上一路草稿，除本次明确复核外，不直接作为当前已验收事实。
>
> 本次范围：`scripts/**`、`installer/**`、`.github/**`、`gui/src-tauri/tauri.conf.json` 及直接打包配置、`verify.sh` 调用链。排除 `__pycache__`、`.venv`、构建产物、二进制 wheel、`target/`、`node_modules/`、`dist/`；`scripts/dev/**` 按其 README 作为历史一次性探针单独登记，不冒充活动门禁。
>
> 纪律：不改产品源码、版本号、`ExpectedSha256` 或基线；不 commit、不回滚他人改动；不执行 `cargo`、`npm run build`、`tauri build`、完整打包或全量门禁。需要运行时证据的一律标“未验证”，不用静态回读冒充构建/测试通过。开始审计时 D/E 盘余量分别为 54.82/133.39 GiB。

## 一、上一路草稿：目录覆盖表（未验收）

下表的“文件数”采用排除上述产物后的候选口径；“已读”包括源码/文本逐份阅读，以及二进制资源的元数据、魔数、清单和引用对账。二进制未逐字节展示不等于未核验，具体跳过原因单列。

| 目录/范围 | 文件数 | 已读 | 跳过及原因 | 当前状态 |
|---|---:|---:|---|---|
| `pyengine/**` | 2987（2389 Python + 598 非 Python） | 上一路未收口（本次不采用） | 排除缓存、虚拟环境、构建产物与二进制 wheel | 历史草稿数字；本次范围不含 pyengine 全量审计，不作覆盖结论 |
| `pyengine/src/opensquilla/sandbox/**` | 85 | 85 | 0 | 已读 |
| `pyengine/src/opensquilla/tools/**` | 58 | 58 | 0 | 已读 |
| `pyengine/src/opensquilla/skills/bundled/**` | 64 | 64 | 0；共 17497 行 | 已读 |
| `pyengine/src/opensquilla/cli/**` | 148（含新增回归文件） | 148 | 0 | 已读 |
| `scripts/**` | 119 个脚本 + 1 个专项 mjs | 120 | 生成证据、缓存与产物不纳入脚本正文 | 已读 |
| `installer/**` | 113 | 25 个源文本 + 8 个二进制登记 | 80 个 `bin/`、`obj/` 生成物不读；8 个二进制不展示正文，只登记元数据 | 已读 |
| `.github/**` | 7 | 7 | 0 | 已读 |
| 根目录构建配置 | 4 | 4 | 0 | 已读 |

### 已读、未发现需改缺陷的范围

- 根目录构建配置、`.github/` 与 `installer/` 的未列入缺陷清单文件：已读，无本轮证据支持的缺陷。
- `sandbox/` 除本报告列出的 6 个修复文件外的 79 个生产文件，以及 `tools/` 除 2 个修复文件外的 56 个生产文件：已读，无新增缺陷；这不是对各平台实机行为的形式化证明。
- `scripts/dev/` 中仅存在作者本机绝对路径问题的诊断脚本，在路径改为仓库根解析后，未发现另一项需要修改的缺陷。
- 小型测试资源 `_fixtures/` 1 份、golden 1 份、`test_tools` 的 ambr 1 份、`test_migration` 12 份、`test_recovery` 12 份：已读，无问题。
- 模型包 36 份资源中 27 份文本已读，9 份二进制已登记并纳入大小/SHA256 清单；无二进制正文展示需求。

## 二、上一路草稿：候选与历史处置（未验收）

### 2.1 指定门禁缺陷（四段式，与逐文件扫描分开）

| 项目 | 现象 | 根因 | 改了什么 | 怎么验证 |
|---|---|---|---|---|
| `check-website-claims` 只解析首页 | 其他官网页面的数字、版本和声明不受校验 | 校验器只读取 `website/index.html`，单页文本被当成全站事实源 | 扩展为读取 `index.html`、`field-notes.html`、`docs.html`、`index.en.html`、`changelog.html`；按实际落点核对代码量、技术卡、英文页、版本与失败数；未改 `website/` 文案 | 定向运行返回 1，列出 21 处真实官网/README 漂移。退出 1 是修复后开始发现真实问题，不是校验器崩溃；页面文案归另一线处理 |
| 6 个新门禁零接线 | 脚本存在且可单跑，但统一闸门不会执行 | `verify.sh` 没有调用点，门禁覆盖基线仍把它们登记为孤儿 | 将 `check-gate-coverage.py`、`check-commit-consistency.py`、`check-setting-readpoints.py`、`check-doc-claim-contracts.py`、`audit-gate-strength.py`、`check-doc-size.py` 接入 `verify.sh`；提交一致性与覆盖审计位于前置 fail-stop，文档/读取点/强度/规模进入相应 core/all 分支；从孤儿台账移除的是已真实接线的 4 项，没有新增豁免 | 六项定向执行均为 exit 0；`verify.sh:1293-1338,1340-1502` 可见真实调用及失败传播。`check-design-authority` 与 `check-hardcoded-values` 也已接线，但当前分别因范围外的 606>600 与 core 新增 3 项而红，未通过改基线掩盖 |
| `check-commit-consistency.py` 自测通过却零接线、未跟踪 | 自测不能影响 fresh-checkout 提交树，引用缺失仍会漏到 CI | 没有 `verify.sh` 调用，且文件当时不在索引中 | 接入 fast/core/all 的第一项，失败立即停止后续构建；脚本扩展为检查 Rust/WebUI 引用及 `verify.sh` 的字面 `scripts/...` 依赖，拒绝危险前缀回退 | 自测 13 项通过，定向审计 exit 0；最新 `git ls-files --stage` 已显示 mode 100644、stage 0，旧“自身未跟踪”事实已消除 |
| `ci.yml` silent-failure 步骤引用两个未提交文件 | 旧状态下 webui job 在 fresh checkout 必红 | 步骤需要 `scripts/check-silent-failures.mjs` 与 `scripts/silent-failures-baseline.json`，当时仅本机存在 | 本轮只核实和保留真实接线，不用删除 CI 步骤规避；最新两份文件均已在 Git 索引，基线无未提交状态，脚本为已跟踪后修改 | 最新 `git ls-files --stage` 对两份文件均返回 100644/stage 0；扫描 840 个文件、0 个新增静默失败，自测 10 项通过。旧“两个文件未提交”结论已不再成立 |
| `check-doc-cli-drift` 分类与扫描边界错误 | 新增 5 个 docs 子目录使 Tier0 恒红；根目录会话导出贡献重复 Tier0 和 `is/status/terminal/top` 假阳 | 扫描把所有根 md 与未分类子目录混在一起，缺少明确白名单/分类 | 根目录仅扫描权威手册；其他根 md 跳过；新增 `agent/creative/demo/deploy/strategy` 分类，保留未分类即失败；读取改严格 UTF-8 | 扫描文档 66→24；Tier0 14→0；Tier1 4→0；Tier2 保持 0；定向 exit 0。没有删除真实路由检查或放宽比较 |

### 2.2 逐文件扫描发现的缺陷

#### installer 与构建入口

| 文件:行 | 问题与为什么是缺陷 | 怎么修 | 怎么验证 |
|---|---|---|---|
| `installer/Marguerite.Downloader/DownloaderWindow.xaml.cs:298-308` | 重试复用上次 `_directPayload/_installerPath`，安装壳已删除或决策变化时会走错误交接路径 | 每轮 RunAsync 先重置交接决策与壳路径，再重新探测 | 两个 C# 项目构建及 Downloader SelfTest 的既有终态证据 |
| `DownloaderWindow.xaml.cs:335-374`、`Services/DownloadEngine.cs:136-169` | 无安装壳时失去其版本+内置 hash 双校验，发布记录缺 SHA 也会启动载荷；非 SHA 算法/畸形摘要未明确拒绝 | direct payload 无 SHA 立即停；只接受 64 位 SHA256，算法不符/格式错误均 fail-closed | SelfTest 覆盖 raw、`sha256:`、缺 SHA、非 SHA、大小写归一；真实下载入口在计算期望摘要后才继续 |
| `DownloaderWindow.xaml.cs:353-374` | 摘要不匹配时删除失败被空 catch 吞掉，用户误以为损坏文件已清理 | 删除失败纳入可操作错误文本，成功/失败不再混淆 | 构建与 SelfTest；代码回读无空 catch |
| `DownloaderWindow.xaml.cs:547-557` | 下载完成延迟期间关闭窗口，仍可能继续启动安装程序 | 延迟后再次检查 `_closing`，关闭时清理 launching 并返回 | 构建通过；关闭路径静态回读 |
| `Services/DownloadEngine.cs:270-279` | 网络流和文件流同步读写，取消令牌不能及时终止阻塞 IO | 改为带 cancellationToken 的异步 ReadAsync/WriteAsync | 两项目构建通过；保留收到空 body 与进度校验 |
| `installer/build.ps1:1` | 文件带多个 BOM，PowerShell 解析入口存在编码风险 | 规范为单个 UTF-8 BOM | build.ps1 从真实入口执行到载荷检查，fail-closed |
| `installer/build.ps1:86-96` | setup/downloader 复制后不校验目标，打印成功不能证明产物与源一致 | 两个复制目标分别做 SHA256 对账，不一致即 throw | 构建入口及复制哈希检查回读 |
| `installer/build.ps1:99-124` | 已有硬链接/同名载荷可能被复制到自身，且旧目标内容未先对账 | 已存在时先比哈希，同内容不复制；缺失时先尝试硬链接，失败回退复制；最终再校验 | 载荷检查 fail-closed，源/目标哈希不一致即 throw |
| `installer/build.ps1:127-132` | Extras 空路径或不存在被静默忽略，形成缺资源的“成功包” | 空值和非文件均 throw | 真实入口检查；未跑完整打包 |

#### sandbox 与 tools

| 文件:行 | 问题与为什么是缺陷 | 怎么修 | 怎么验证 |
|---|---|---|---|
| `pyengine/src/opensquilla/sandbox/backend/linux_exec_wrapper.py:97-104` | `getrlimit/setrlimit` 失败后继续 `exec`，目标进程会在没有声明资源限制的情况下运行 | 删除吞错分支，让限制读取/设置失败中止包装进程 | 注入 `getrlimit` 的 `OSError`，断言异常传播；scoped sandbox 日志 1752 passed / 350 skipped |
| `pyengine/src/opensquilla/sandbox/backend/linux_limits.py:57-63` | preexec 资源限制失败静默返回，声明的沙箱限制实际未生效 | 异常向外传播，由 subprocess 启动失败阻止执行 | 失败路径及原有无地址空间上限路径均有定向用例；同上 scoped 证据 |
| `pyengine/src/opensquilla/sandbox/backend/linux_readiness.py:133-196` | namespace/proc 探测的未知非零退出被当成可用或 `supports_proc=True`，会把未知故障误判成沙箱能力 | 未知故障分别返回 `namespace_probe_failed`、`proc_probe_failed`；仅明确的 proc 不支持允许降级 | 两个未知故障负例 + 既有明确 proc 降级用例 |
| `pyengine/src/opensquilla/sandbox/backend/windows_default_roots.py:135-142` | 只识别 C 盘 Windows/Program Files，系统装在其他盘时敏感目录失去保护 | 使用 `SystemRoot`、`ProgramFiles`、`ProgramFiles(x86)` 环境根并保留大小写不敏感包含判断 | 用 D 盘系统根和程序目录验证三类路径 |
| `pyengine/src/opensquilla/sandbox/destructive_intents.py:60-96` | 只提取首个 `rm`，后续删除命令的敏感目标未进入审计 | `finditer` 逐个提取，保留分隔符截断、去重与 Windows 路径兼容 | 单命令两个 `rm` 均断言目标；既有分隔符用例防误提取 |
| `pyengine/src/opensquilla/sandbox/runtime_manifest.py:53-61` | `C:/escape` 经斜杠归一后不是 POSIX 绝对路径，可绕过安全相对路径约束 | 同时用 `PureWindowsPath` 拒绝驱动器绝对及驱动器相对路径 | `installDir/binDirs/executables` 三类字段负例 |
| `pyengine/src/opensquilla/tools/candidate_patch_checkpoint.py:119-132` | `git status` 失败返回空集合，把“不知道哪些文件脏”伪造成“工作区干净”，检查点不完整 | 执行失败和非零退出均抛出 `RuntimeError`，拒绝创建/恢复不完整检查点 | 注入 exit 128，断言失败关闭 |
| `pyengine/src/opensquilla/tools/write_tracking.py:374-402` | staged-new 文件取消暂存失败仍继续 unlink，且可能把恢复记成功 | 只有 `git rm --cached` 返回 0 才允许删除；失败立即返回 False | 模拟取消暂存失败，断言文件内容不变且恢复失败 |

#### bundled 技能与 CLI

| 文件:行 | 问题与为什么是缺陷 | 怎么修 | 怎么验证 |
|---|---|---|---|
| `pyengine/src/opensquilla/skills/bundled/AwesomeWebpageMetaSkill/scripts/media_bind_validate.py:15-20,349-353` | 修复页面时直接覆盖作者 HTML/CSS，无回滚副本 | 写入前保留首个 `.bak`，已存在备份不覆盖 | 子进程真实执行后逐字节比较两份原文件与 `.bak` |
| `pyengine/src/opensquilla/skills/bundled/AwesomeWebpageMetaSkill/scripts/webpage_write.py:15-21,53-56` | 新页面写入覆盖既有 HTML/CSS/JS，无备份 | 同样先备份再写 | 三种源文件均验证原内容进入 `.bak` |
| `pyengine/src/opensquilla/skills/bundled/awesome-webpage-image-download/scripts/image_download.py:127-153` | 仅凭 Content-Type 就把 HTML 当图片；网络读取截断后仍保存，且上限重复散写易漂移 | 只信魔数；多读 1 字节并对超限 fail-closed；上限提为 `MAX_IMAGE_BYTES` | HTML 伪装 JPEG 负例；超限不得落盘并断言读取上限；常量复用 |
| `pyengine/src/opensquilla/skills/bundled/docx/scripts/edit_docx.py:24-29,50-54` | 越界 run 没有修改仍计入 applied，向上层虚报成功操作数 | `_replace_run` 返回是否实际修改，只有成功才计数 | run=99 时 applied=0 且原文不变 |
| `pyengine/src/opensquilla/skills/bundled/http-fetch/scripts/http_fetch.py:19-101` | 响应整体读取，超限只在事后截断；省略号使结果超过 max-bytes，极小上限还会切错边界 | 网络/HTTPError 均最多读 cap+1；拒绝非正 cap；按字节容纳标记 | cap=5 得 `12…` 且只读 6；cap=2 得 `12`；cap=0 返回 2 且不发网络请求 |
| `pyengine/src/opensquilla/skills/bundled/latex-compile/scripts/compile.py:177-224,313-319` | 中间 xelatex/bibtex 失败仍继续并可能发布陈旧 PDF；重写 tex 无备份 | 所有 xelatex 非零立即失败，合同启用时 bibtex 也失败即停；重写前备份 | 首步失败只调用 1 次、bibtex 失败只调用 2 次；原稿与 `.bak` 一致 |
| `pyengine/src/opensquilla/skills/bundled/nano-banana-pro-openrouter/scripts/openrouter_image.py:347-357` | 缺失或仅标点的 `slot_id` 经清洗变成默认 `image`，被误认已完成槽位 | 仅接受含字母/数字的非空原始 ID，再清洗 | 缺失、`@@`、非对象 IMAGE_READY 三种负例均返回空集合 |
| `pyengine/src/opensquilla/skills/bundled/paper-latex-sanitizer/scripts/sanitize.py:294-306` | 原子替换原稿前没有备份，清洗错误不可回滚 | 临时文件替换前保留首个 `.bak` | 原子写入后新文正确、备份保留原稿 |
| `pyengine/src/opensquilla/skills/bundled/skill-creator/scripts/quick_validate.py:124-153` | 空 name/description 通过必填校验，产生不可用技能 | strip 后为空直接拒绝 | 两个空值参数化负例均 `valid=False` |
| `pyengine/src/opensquilla/skills/bundled/pdf-toolkit/scripts/form_fill.py:34-46` | 页面字段更新失败只警告，仍写出不完整 PDF | 异常带页码抛出，输出打开前中止 | 模拟更新失败，断言 RuntimeError 且输出不存在 |
| `pyengine/src/opensquilla/skills/bundled/pdf-toolkit/scripts/merge.py:45-58` | 缺输入仍合并其余文件；零页选择也发布空成功产物 | 缺输入抛 FileNotFoundError；count=0 抛 ValueError | 缺输入和空范围均不得生成输出 |
| `pyengine/src/opensquilla/skills/bundled/pdf-toolkit/scripts/split.py:49-55` | 页面范围没有命中时返回空列表并表现为成功 | 无写出文件时抛 ValueError | 空范围负例 |
| `pyengine/src/opensquilla/skills/bundled/video-merger/src/video_merger.py:315-320` | ffmpeg 返回 0 但输出缺失/空文件仍返回 True | 成功返回前检查输出存在且非空 | 模拟 returncode=0 无输出，断言失败 |
| `pyengine/src/opensquilla/skills/bundled/video-still-animator/scripts/animate.py:128-136` | ffmpeg 零退出但无 MP4 时仍打印输出路径并返回 0 | 检查非空产物，否则 stderr + 返回 1 | 模拟零退出无产物，断言返回 1 |
| `pyengine/src/opensquilla/skills/bundled/weather/scripts/weather_fetch.py:17,55-63` | 天气响应无限读取，异常大响应可耗尽内存 | 命名 2 MiB 上限，多读 1 字节并拒绝超限 | 断言只读 cap+1，超限抛 ValueError |
| `pyengine/src/opensquilla/skills/bundled/web-search/scripts/search.py:45-188,563-582` | provider 异常被转成空结果且 CLI 成功退出，空结果与失败不可区分 | 记录各搜索路径错误，主入口有错误返回 1、成功显式返回 0 | provider 构造失败负例返回 1 |
| `pyengine/src/opensquilla/skills/bundled/clone-third-party/SKILL.md:40-43` | 发布资源引用作者桌面报告绝对路径，其他用户无法解析且泄露本机目录结构 | 删除本机链接，改为引用本文“验证落盘” | 定向检索作者 Desktop/仓库绝对路径均为 0 命中 |
| `pyengine/src/opensquilla/cli/agent_cmd.py:1010-1015` | Agent 返回 errors 后仅打印，进程仍可能以 0 退出 | errors 非空统一 `typer.Exit(1)` | 普通/JSON 两种输出模式均断言退出 1 |
| `pyengine/src/opensquilla/cli/gateway_lifecycle.py:296-333,675-686` | 子进程已退出仍等待健康超时，且可能误报 running | 健康轮询同时检查 poll，区分 `GATEWAY_PROCESS_EXITED` 与超时并返回真实 returncode | 子进程 exit 7 时不得探活，结果失败且 details.returncode=7 |
| `pyengine/src/opensquilla/cli/init_cmd.py:26-33,60-87` | 初始化直接覆盖既有 `.env` 和 `config.toml` | 写入前生成 UTC 时间戳备份并打印位置 | 两份备份逐字节等于原文件，其他 env 行保留 |
| `pyengine/src/opensquilla/cli/sessions_cmd.py:111-120,217-290` | 网关不可用、RPC 失败、export 空结果都作为成功 noop 返回 | 统一非零退出，空导出也退出 1 | 连接/RPC/空结果三类负例均断言退出 1，client 仍关闭 |
| `pyengine/src/opensquilla/cli/skills_cmd.py:572-578,619-626` | tap 参数错误、发布失败只打印，不传播失败 | 分别退出 2、1 | 两个负例断言退出码 |
| `pyengine/src/opensquilla/cli/skills_meta_cmd.py:632-644` | 未知 proposals action 可穿透到后续 accept 路径 | action 白名单，未知值退出 2 | 拼写错误不得触碰 proposal 文件系统 |
| `pyengine/src/opensquilla/cli/tui/adapters/slash_standalone.py:440-469` | 持久记录读取失败被当成空记录，静默导出仅内存中的部分内容 | 保留既有内存回退能力，但明确警告“仅导出内存转录”，不再静默 | 新增警告与内存内容断言；既有 `test_standalone_save_falls_back_to_memory_when_durable_read_fails` 契约保留 |

#### skills 核心、安装与发布

| 文件:行 | 问题与为什么是缺陷 | 怎么修 | 怎么验证 |
|---|---|---|---|
| `pyengine/src/opensquilla/skills/creator/auto_propose.py:322-341,596-609` | auto-enable 决策写不进 gates.json 仍继续 accept，运行状态与持久状态可相反 | 持久化函数返回布尔，写失败直接 error 且不得 accept | 模拟写失败，`accept_proposal` 不得调用 |
| `pyengine/src/opensquilla/skills/creator/proposer.py:203-214` | 配置解析异常无声回退环境变量，配置损坏不可诊断 | 保留回退但记录异常类型 warning | 模拟无效 TOML，断言回退与 warning 同时发生 |
| `pyengine/src/opensquilla/skills/creator/runtime_e2e.py:163-213,508-520` | meta 执行失败仍送 judge；非 JSON judge 文本含 meta 就判 meta 获胜，质量门禁可假绿 | meta error/ok=false 标 invalid 并停止比较；非法 judge JSON 固定 baseline + regression | 失败 meta 不得调用 judge；非 JSON 结果 passed=False |
| `pyengine/src/opensquilla/skills/hub/installer.py:137-205` | 重装先删旧版本再写锁文件，锁保存失败会同时丢旧版和可用新版 | 旧版移到随机备份，安装/锁定失败回滚；新装失败移回隔离区；备份清理失败显式 warning | 锁保存失败时旧版逐字恢复；新装回隔离区且无未登记安装 |
| `pyengine/src/opensquilla/skills/hub/installer.py:212-229` | 卸载可沿符号链接删除 managed dir 外目录，并继续移除锁记录 | 同时检查 resolved 路径和 symlink 本体，逃逸时拒绝且保留锁记录 | 模拟路径逃逸，文件和锁记录均保留 |
| `pyengine/src/opensquilla/skills/hub/publisher.py:113-126` | `gh repo fork` 非零退出仍返回发布成功 | 检查 wait 返回码并返回失败及 exit code | 模拟 exit 1，PublishResult.success=False |
| `pyengine/src/opensquilla/skills/meta/orchestrator.py:2197-2204` | 子 Agent 使用过期 workspace_dir，写操作落到错误工作区 | 使用实时工具上下文解析出的 `effective_workspace_dir` | stale/live 两目录负例，捕获 config 必须为 live |
| `pyengine/src/opensquilla/skills/meta/sop_compiler.py:630-641` | 声明 parallel for_each 却没有对应 YAML items，编译产物无法按声明执行 | 无 fenced for_each block 时抛 SOPCompileError | 缺 block 负例匹配明确错误 |
| `pyengine/src/opensquilla/skills/proposals_lib.py:127-170` | 非数字 QUALITY_SCORE 被转为 None 并按“无分数”放行 | 区分缺分数与非法分数，非法即 quality_passed=False 并诊断 | `not-a-number` 不得 auto-enable，诊断含 not numeric |

#### gateway、engine、MCP、模型清单与 tokenjuice

| 文件:行 | 问题与为什么是缺陷 | 怎么修 | 怎么验证 |
|---|---|---|---|
| `pyengine/src/opensquilla/engine/agent.py:18750-18757,19129-19136` | meta launch/resume 异常被转换为空 DoneEvent，调用方会把失败当完成 | 记录日志后重新抛出 | launch/resume 两个异常负例均不得出现空 Done |
| `pyengine/src/opensquilla/engine/runtime_events.py:18-28` | JSON 序列化在文件打开后执行，非序列化 payload 可留下已创建/部分写入文件 | 先序列化再打开文件，保持观察事件 best-effort | 非 JSON payload 不得创建文件 |
| `pyengine/src/opensquilla/engine/tokenjuice_adapter.py:60-68` | 投影后端异常完全无声，原始结果虽保留但无法诊断规则损坏 | warning 记录失败并保留 raw result | caplog 同时包含失败原因与保留原文说明 |
| `pyengine/src/opensquilla/engine/tool_result_store.py:370-435` | 超大新记录先驱逐旧记录；删除失败被吞并仍扣减预算，可能丢数据或突破磁盘预算 | incoming>budget 先失败；删除失败保留记录/抛预算错误；rmdir 失败也计入失败 | 超大写入旧记录仍在；删除失败拒绝写入；rmdir 负例返回 False |
| `pyengine/src/opensquilla/engine/turn_runner/harness.py:224-254` | skills/MCP 发现异常被伪造成空能力清单 | 任一发现失败丢弃整个 capability block，保留上次状态 | 三个发现点参数化故障均返回 None 且不覆盖旧状态 |
| `pyengine/src/opensquilla/gateway/app.py:715-725` | cron RPC 失败返回 HTTP 200 + 空 jobs，伪装成功 | 返回真实错误消息及 `_rpc_status_code` | store unavailable 返回 503 与错误文本 |
| `pyengine/src/opensquilla/gateway/audio_transcription.py:78-86` | 上传整体读入后才判大小，内存上限无效 | 最多读 max+1，再拒绝超限 | UploadFile.read 收到确切 max+1 |
| `pyengine/src/opensquilla/gateway/control_ui.py:317-324`、`gateway/templates/index.html:71-78` | 缺前端产物时指导用户进入不存在的 `opensquilla-webui` | 统一改为 `webui` | 模板和运行时提示都含新路径，旧路径 0 命中 |
| `pyengine/src/opensquilla/gateway/rpc_meta_runs.py:246-252` | 技能 loader 失败被转成空列表，造成空成功/冲突漏检 | 移除吞错，让失败进入 RPC 错误路径 | loader 异常向外传播 |
| `pyengine/src/opensquilla/gateway/rpc_models.py:241-255` | models.list 意外异常被 `pass`，空模型列表与失败不可区分 | 返回脱敏 `list_failed` 错误及当前 provider | 负例包含结构化错误且不含模拟凭据 |
| `pyengine/src/opensquilla/gateway/rpc_ops.py:81-110`、`rpc_ops_util.py:96-104` | SSH 启动/超时异常逃逸为未分类错误；user/host 可用 `-` 开头形成选项注入 | 转换为 OPS_CONNECTION_FAILED；拒绝选项形 user/host | OSError/Timeout 均软失败且不泄密；多个选项注入地址在 SSH 前拒绝 |
| `pyengine/src/opensquilla/gateway/subagent_announce.py:712-726` | 分页读取失败返回部分 group，可能基于不完整成员集合唤醒父任务 | 不再吞分页异常；仅保留不支持新参数时的兼容回退 | 第二页失败时异常传播且不得发送 wake |
| `pyengine/src/opensquilla/gateway/uploads.py:425-446` | 上传先整体读取再检查 store 限制，大文件可耗尽内存 | 按 file/total 较小上限读 cap+1，超限 413 | 小文件读取参数精确为 cap+1，既有超限测试保留 |
| `pyengine/src/opensquilla/mcp/discovery.py:40-67` | close 失败原先静默移除注册；首次修复若整体回写列表又会覆盖 await 期间新注册客户端 | 失败记录 warning，并只追加失败项，不整体替换活动列表 | 失败后可重试；重入注册的新客户端与失败旧客户端都保留，随后可正常关闭 |
| `pyengine/src/opensquilla/uninstall/actions.py:97-103,216-245` | 服务注销命令/删除单元文件失败仍 ActionResult.ok=True，聚合成卸载成功 | 汇总命令和删除真实结果，任一失败则 action/aggregate 均失败 | systemctl=1 时 action 与总结果都 False |
| `pyengine/src/opensquilla/squilla_router/bundle_inspect.py:58-132` | 只比大小无法发现同尺寸内容替换；非法/空 sha256 字段又会静默跳过哈希校验 | 分块 SHA256；字段存在时强制合法 64 位十六进制，缺失字段保留旧清单兼容 | 同尺寸替换负例；空、null、数字、非哈希四种参数化负例均不得计入 checked |
| `pyengine/src/opensquilla/plugins/tokenjuice/reducer.py:32-57,72-113`、`rules/install/*.json:5-11` | 非法正则被忽略；失败命令可用 `onEmpty/outputMatches` 伪造成 clean/up-to-date；规则 flags 与 outputMatches 未生效 | 非法 regex 显式 ValueError；空成功与输出成功摘要仅 exit=0 可用；应用 flags；五份安装规则从 `matchOutput` 对齐到真实加载键 `outputMatches` | 非法 regex 负例；失败 git status/npm install 均保留错误；大写安装输出正常命中 flags |
| `pyengine/src/opensquilla/plugins/tokenjuice/rules.py:16-63` | 损坏、非对象、缺 id 的规则资源被静默忽略，实际规则集与打包清单不一致 | 解析/结构错误带资源名抛 ValueError，load_rules 不再跳过 | 非 JSON、数组、空对象负例均报资源名 |

## 三、上一路草稿：跨界记录（未验收）

| 位置 | 缺陷/当前事实 | 本线处置 | 验证与归属 |
|---|---|---|---|
| `core/src/cli/program.rs:169` | `MARGUERITE_LEGACY_UI=0` 仍因“变量存在”进入旧 UI；`core/src/main.rs` 与 `tui/src/main.rs` 已按值 `1` 判断，三入口不一致 | 不改 core，已在 `scripts/setting-readpoints.json` 登记真实读取点与差异 | 归 core/TUI 线；当前 Grep 证据仍显示 `is_ok()` |
| `website/` 与两份 README | 扩展后的官网对账器报告 21 处数字/声明漂移 | 本线只修校验器，不改页面文案或 README | 归文档与官网宣称对账线；21 项是待处理真实漂移，不计为校验器失败 |
| `check-design-authority` | 当前 `patch_history_comments=606 > 600` | 不提高阈值、不改基线 | 归设计文档线；当前 exit 1 |
| `check-hardcoded-values` | 当前 core 新增 3 项命中 | 不把 core 文件加入豁免，也不改数值基线 | 归 core 线；当前 exit 1 |
| `pyengine/tests/test_gateway`、`test_engine` 及其他测试目录 | 上一路承认未全部收口 | 历史遗留记录；本次不沿用其覆盖结论 | 本次范围不含 pyengine 全量审计，不声称 pyengine 全量覆盖 |

## 四、上一路草稿：归属统计（未验收）

| 归属 | 已确认修复数 | 验证状态 | 备注 |
|---|---:|---|---|
| 指定门禁/CI | 5 组结论 | 三组当前 exit 0；website claims 为 exit 1 的真实漂移；CI 两个引用文件已跟踪 | 与逐文件缺陷分开计数 |
| installer | 9 | 两个 C# 项目构建、SelfTest、build.ps1 入口到载荷检查有既有证据 | 未运行完整打包 |
| `sandbox/` + `tools/` | 8 | scoped 日志：sandbox 1752 passed / 350 skipped；tools 1207 passed / 23 skipped | tools 的 23 个跳过项不计为通过；无全量测试声明 |
| bundled 技能 | 17 | 上一路回归文件含对应负例；其主线新增修改未由本次复验 | 含 clone 资源死路径 |
| CLI | 7 | 原定向 52 项及新增回归有既有证据；完整 53 项曾出现一次工具轮询超时，不声称 53 全绿 | 内存回退旧契约已保留 |
| skills 核心/安装/发布 | 9 | 相关定向测试已有证据；新增测试未使用屏蔽注释 | 含回滚、路径逃逸、质量门禁与运行时工作区 |
| gateway/engine/MCP/模型/tokenjuice | 18 | 上一路记录的原相关定向证据；MCP 并发、非法 SHA、失败安装摘要未由本次复验 | 不以代理报告替代最终退出码 |
| 跨界 | 5 类登记 | 未越权修改 | core、website/docs、设计线各自处理 |

### 当前验证边界

- 本线没有运行全量测试、完整打包或 `verify.sh --clean --all`，也没有创建 target/CARGO_TARGET_DIR；因此本报告不是“全量闸门全绿”声明。
- 上一路在检测到其他 `cargo`/`rustc` 进程期间只做静态回读与 `git diff --check`；其新增定向用例未由本次复验，不作为通过证据。
- 读取覆盖与测试通过是两个不同维度：跳过项、平台实机、未读完测试目录均不计为通过。

---

## 五、本次接手复核：旧线索逐条对账

以下以当前工作树为准；当前工作树同时有大量其他会话改动，行号只代表本次回读时点。

| 旧线索 | 本次结论 | 当前证据 |
|---|---|---|
| `check-website-claims` 只解析首页 | **旧事实已消除。** 当前会读取 `index.html`、`field-notes.html`、`docs.html`、`index.en.html`，并另读 `changelog.html` 核版本；不是只读首页。它没有覆盖所有页面中的所有类型声明，本次不把它夸大成全站校验 | `scripts/check-website-claims.py:273-276,281-305,359-418` |
| 六个新门禁未接 `verify.sh` | **旧事实已消除。** 提交一致性、覆盖审计、设置读取点、文档宣称、门禁强度、文档规模均有函数和实际调度；硬编码与设计权威也已接线 | `scripts/verify.sh:486-507,1293-1338,1340-1502` |
| `check-commit-consistency.py` 零接线且未跟踪 | **旧事实已消除，但有新确认的 intent-to-add 盲区。** 当前索引为 100644/stage 0，`verify.sh` 的 fast/core/all 均调用；缺陷见 A1 | `scripts/verify.sh:1293-1302,1340-1382,1436-1456`；`git ls-files --stage` 实测 |
| CI silent-failure 引用两个未提交文件 | **当前两份均在索引中。** `check-silent-failures.mjs` 与 `silent-failures-baseline.json` 均为 100644/stage 0；脚本有未提交修改，本次没有运行，不能把索引存在等同于当前版本通过 | `.github/workflows/ci.yml:240-246`；`git ls-files --stage` 实测 |
| `latest.json` 无生成者/门禁 | **需要精确表述：Tauri 能生成，但当前活动发布链没有机械校验与上传闭环。** 详见 A5；历史文档中的手工上传命令不能替代可重复门禁 | `gui/src-tauri/tauri.conf.json:31-33,73-83`；`.github/workflows/release.yml:15-18,91-142`；`scripts/package_app.cmd:173-218`；`scripts/package_full.cmd:334-397` |

## 六、本次接手复核：真实缺陷清单

### A. 统一门禁、CI 与更新链

| ID | 证据 | 缺陷与实际后果 | 修法方向 |
|---|---|---|---|
| A1 | `scripts/check-commit-consistency.py:283-305`；HEAD 同名函数；`core/src/harness/mod.rs:18,27` | **旧版把 intent-to-add 当成已跟踪。** `git ls-files` 会列出 `git add -N` 路径，旧 `classify_reference` 因而跳过 `referenced_untracked`；但文件不在 HEAD、也没有真实 staged blob，提交后 fresh checkout 仍缺模块。交接现场的两个 Harness 文件正被 tracked `mod.rs` 引用，所以这不是“无关未跟踪文件”。**当前现场已变化：**本次实测两文件为 porcelain v2 `A.`，staged numstat 分别 427/527 行，HEAD 查询退出 128、index 对象查询退出 0，不能再称为当前 intent-to-add。当前工作树另有一份别人未提交的 `staged_empty` 修补（`:297,308-326,350-399`），本次未执行；它把**所有**空 blob 都当 intent-to-add，会误伤真正暂存的空模块，且合成 set 自测没有覆盖真实 Git 状态 | 用 `git status --porcelain=v1/v2 -z` 的 ` A`/`.A` 状态识别 intent-to-add，不要只凭空 blob；对 referenced path 返回独立 `intent_to_add` 并非零退出。回归用临时仓库做真实 `git add -N`，另加“真实空文件已 `git add` 应放行”的对照例 |
| A2 | `scripts/verify.sh:147-157,1520-1552`；`.github/workflows/ci.yml:391-401,437-447` | **有跳过项甚至 0 项通过时仍 `exit 0`。** 只有外部设置 `VERIFY_STRICT=1` 才把 UNVERIFIED 变成非零；默认分支打印“无有效结论”或“有限通过”后仍 `exit 0`，与文件头“0=全绿”冲突。CI 两个直接调用点均未开启 strict；例如契约目录缺失时，pyengine 另两层通过后，第三层 SKIP 仍可让 job 变绿 | 默认对任何必需层 SKIP 返回非零；如确需宽松模式，必须显式 opt-in 且不能用于 CI/完成声明。CI 至少统一 `VERIFY_STRICT=1`，并加 0-pass、部分 skip 两个负例 |
| A3 | `scripts/verify.sh:162-174,1329-1338,1367-1383,1436-1459,1511-1552` | **硬编码前置门禁失败会 fail-stop，但后续状态没有汇总。** `--all` 在 `check_hardcoded_values` 非零时直接 `exit 1`；`--fast`/`--core` 同构。`cargo clean` 在后面的 `check_core_tests` 内，因此交接所述最近一次 `--clean --all` 停在这里时，**clean、构建和测试都没执行**。后续项没有被标成 `[SKIP]`，只是未执行；直接退出也绕过了最终 PASS/FAILED/UNVERIFIED 汇总。退出码在这条静态路径上确实是非零，不是假绿，但日志容易被误读为“后续跳过” | 保留非零 fail-stop；用 trap/finalizer 统一输出 `NOT_RUN` 清单和汇总，明确“未执行”而非 `[SKIP]`。报告或 CI 不得拿这次运行证明 clean/build/test |
| A4 | `scripts/check-sidecar-boot.py:37-48,171-194`；`scripts/verify.sh:1146-1155` | **侧车冒烟接受关键 REST 路由的 401/403/404。** 除 `/health` 必须 200 外，其它 HTTP 探针只在网络失败或状态 ≥500 时记失败；即使 `/api/config`、`/api/sessions`、`/api/approvals`、`/control/` 全部 404，仍可能打印“HTTP 路由与 /ws 握手均正常”并让 release 项通过 | 为每个端点声明可接受状态集合；控制台入口至少要求 200，REST 路由不得把 401/403/404 当健康。加“只有 health+ws 可用、其余全 404”的反例 |
| A5 | `gui/src-tauri/tauri.conf.json:31-33,73-83`；`.github/workflows/release.yml:15-18,91-142`；`scripts/package_app.cmd:173-218`；`scripts/package_full.cmd:334-397`；`scripts/verify.sh:1089-1092,1504-1509` | **updater 的生产者与消费者没有发布闭环。** 配置让 Tauri 生成 updater artifacts，客户端固定读外部 Releases 仓库的 `latest.json`；但 tag workflow 明确只做 CLI/TUI，桌面打包脚本只检查 MSI/NSIS，release 门禁也不检查 `latest.json`、签名、版本或上传。历史文档虽记录过手工生成/上传，当前活动脚本没有可重复保障。结果是 tag release 可以成功而桌面客户端仍读旧清单或 404。外部仓库当前实际状态未访问、未验证 | 增加桌面发布 job：签名构建后校验 `latest.json` 的版本、平台 URL 与 `.sig`，将清单和签名同安装包原子发布；发布后对固定 endpoint 做版本对账。把外部仓库现状单独取证，不用历史命令冒充当前状态 |
| A6 | `.github/workflows/ci.yml:31-34`；`.github/workflows/release.yml:28-31,91-142` | **tag 发布没有测试前置。** CI 只监听分支 push 和 PR，不监听 tag；release 在 tag 上只做两次 `cargo build` 后上传，没有 `cargo test`、clippy 或 `verify.sh`，也没依赖一个已成功的 CI run。指向未测提交的 tag 可以直接发布 | 在 release job 内执行目标测试/发布门禁，或通过 `workflow_run`/环境规则强制同一 SHA 的 CI 已成功；门禁结果必须绑定 tag 对应 SHA |
| A7 | `scripts/verify.sh:1089-1092,1195-1208,1504-1509`；`gui/src-tauri/Cargo.toml:40-43`；`scripts/package_app.cmd:25-29,173-179` | **统一 release 门禁只走默认 public，未覆盖 internal。** `check_release_build` 是裸 `cargo tauri build`，不读 `MARGUERITE_CHANNEL`，也不传互斥 feature；与两个桌面打包入口的双通道参数不一致。用统一门禁验证 internal 发布时，实际构建的仍是默认 public | 从显式 channel 推导 `--no-default-features --features public|internal`，缺省行为写清；分别保留双通道构建证据，拒绝同时开启 |
| A8 | `scripts/assert-deliverables.sh:21-49` | **空目录也算交付成功。** `-d` 分支直接 `[OK-DIR]` 且不检查其中是否有非空文件，最后仍打印“所有交付物已落盘且非空”并退出 0，与文件头定义的文件存在且非空不符 | 若交付物必须是文件则拒绝目录；若支持目录，则递归要求至少一个非空常规文件，并加空目录负例 |
| A9 | `scripts/fetch_python_runtime.ps1:11-31,54-59` | **已有运行时的“已就绪”依赖与版本检查不完整。** `Test-Ready` 只 import 4 个包，完整自检却要求 8 个；旧目录缺 `sqlalchemy/httpx/reportlab/lark_oapi` 时会直接 exit 0。请求特定 `PythonVersion` 时也没有核对既有解释器版本 | 就绪检查使用与安装后相同的完整依赖集，并核对 `sys.version_info` 与请求版本；不完整则继续物化而不是报就绪 |
| A10 | `scripts/compile_pyengine_native.py:551-593,779-823,848-856` | **原生 import 回归后仍删源并写完成态清单。** `stabilize_native` 可把未解决项放进 `regression`；随后仍删除这些 compiled 键对应的 `.py`，写出的 `NATIVE.json` 不含 `building:true`，`compileFailures` 也不包含这些 regression，最后才 return 1。结果是非零进程留下不可逆半转换树，资源卫生还可能把完成态清单当有效 | 先处理 regression，保留 `building:true` 和源文件；只有全部验证通过才删源并原子写最终清单。失败回归应进入清单并阻止打包 |
| A11 | `scripts/check-effective-chain.py:115-128,149-172,271-295,328-337` | **运行进程路径取证失败会回退成安装目录自身。** 进程查询异常/非零都变成空字符串，`pid_exe_path(...) or inst_exe` 随后拿安装目录与自身比 hash，却不增加 `unknown`，可让“四层一致”假绿 | 查询失败必须记 `unknown` 并返回 2；禁止用被比较对象替代无法取得的运行进程事实，非零退出与 stderr 也要保留 |
| A12 | `scripts/check-readme-claims.py:156-175,270-334,374-378`；`scripts/README.md:21` | **README 的 N/N 没有与实际调度数比对。** `dispatched_checks()` 的结果只用于打印 `len(calls)`；`gate_claim_violations` 只核对 README 与证据记录。README 和证据同写错误 N/N 时，即使 `--all` 实际不是 N 项也能通过，与脚本 README 的承诺直接矛盾 | 把实际 `len(calls)` 传入宣称校验，逐项要求分子/分母相同且等于实际调度数；加“README 与证据同为 99/99、实际 43”的反例 |
| A13 | `scripts/check-gate-coverage.py:26-57,111-144` | **“reachable”仅表示非注释行出现文件名。** `echo check-x.py`、变量说明、永不执行分支里的字符串都会被记为已接线，不能证明真实调度 | 至少要求出现在实际命令调用/`run_check` 参数或函数调度位置；增加“只 echo 文件名”和“位于永假分支”的反例 |
| A14 | `scripts/check-batch-parse.py:24-47,60-74`；`scripts/verify.sh:515-549` | **dry-run 没有中和完整命令行，门禁自身可产生真实副作用。** 每行最多替换一个起始命令；例如 `echo x & del victim` 中 `&` 后的 `del` 会原样交给 `cmd /c`，括号块和重定向也同样未覆盖。该检查由统一门禁真实执行，不只是静态读取 | 在保持字节布局的前提下中和所有命令分隔符两侧、括号内命令与重定向；用临时目录和副作用哨兵做反例，不能假定输入脚本永远善意 |
| A15 | `scripts/check-doc-cli-drift.py:363-404` | **嵌套 verb 若恰好也是顶层路由就跳过 handler 校验。** 例如文档写 `mcp <verb>`，只要 `<verb>` 在顶层 routes 中，即使 `mcp` handler 根本没有该分支也不会报 Tier2 | 删除 `if verb in routes: continue` 旁路；嵌套命令必须由自己的 dispatcher handler 接受。补“顶层存在、嵌套不存在”的反例 |
| A16 | `scripts/check_visual_redlines.py:96-115,232-237` | **源文件不可读只 WARN，最终仍可“全部通过”。** 读取异常被跳过后没有 violations，也没进入无法验证计数，缺失/损坏文件越多反而越容易绿 | 将不可读列入独立 `unverified` 并非零退出；加 unreadable 文件反例，不得把未扫描文件计入 PASS |
| A17 | `scripts/gen-docs-inventory.mjs:204,227-235,269-273,382-392` | **`oversized` 被收集却不进入 `--check` 失败判据。** 代码注释称对 authority/internal 做门禁级检查，最终只检查断链和 AGENT_DOCS；其它超限权威文档仍 `CHECK OK` | 将发布权威文档的 oversized 纳入 `fails`，内部记录若只提示要分开命名；加非 AGENTS 权威文档超 32KiB 的反例 |

**A1 最小复现（只在临时 clone/隔离 worktree 设计，本次未在当前索引执行）：**

```bash
printf 'pub fn probe() {}\n' > core/src/harness/ita_probe.rs
# 在已跟踪的 core/src/harness/mod.rs 加入：pub mod ita_probe;
git add -N core/src/harness/ita_probe.rs
git diff --cached --name-only -- core/src/harness/ita_probe.rs   # 旧假绿时为空
python scripts/check-commit-consistency.py                         # HEAD 旧逻辑返回 0
```

修复后的回归断言应是：脚本非零并具名 `ita_probe.rs`；随后真实 `git add` 一个**有意为空的** Rust 模块，不能因为空 blob 被误报。

### B. 桌面打包入口与资源同步

| ID | 证据 | 缺陷与实际后果 | 修法方向 |
|---|---|---|---|
| B1 | `scripts/package_tauri.sh:61-66,88-95` | **“与仓库逐项一致”实际只比文件总数和入口文件名。** 同数量但内容陈旧、缺一个文件同时多一个死文件，都会通过并打印 `[OK]` | 对源/目标建立相对路径清单并逐文件 SHA256 对账；不一致即失败，输出首个差异路径 |
| B2 | `scripts/package_tauri.sh:73-86,97-117` | **产物新鲜度与 target 位置都未钉住。** 安装包只排除 0.2.12/13/16，其它旧版本（例如 0.2.21）仍可满足成功计数；脚本还硬编码检查 `target/`，而 Cargo 会尊重外部 `CARGO_TARGET_DIR`，可在实际输出到别处后检查默认目录里的旧包 | 从 `cargo metadata` 取真实 target directory，从 `tauri.conf.json` 取当前版本，只接受当前版本且本次构建新生的预期文件；清理/隔离旧 bundle |
| B3 | `scripts/package_full.cmd:89-104`；`gui/src-tauri/build.rs:39-49,117-118`；`scripts/check-shipped-resources.py:35-39,449-462,759-767` | **“全量 skills 同步”在源目录缺失时仍 echo 完成。** build.rs 对缺失/空源直接保留旧目标；资源卫生只要求目标是目录，不要求它与当前源一致，也不要求非空。于是旧技能或空技能树可沿整条打包链被接受 | 发布模式要求 skills 源存在、非空并做源/目标清单+hash 对账；开发期的保护性保留不得复用为 release 判据。缺源应 fail-closed |
| B4 | `scripts/package_full.cmd:252-283,286-397` | **打包直接改写工作树 `tauri.conf.json`，没有临时副本或失败回滚。** 后续 LFS、原生编译、资源卫生或 Cargo 任一步失败，都会留下已重写/可能部分写入的配置；也会把并发会话的配置改动一起格式化 | 在暂存副本修改配置并原子替换；失败恢复调用前字节。更理想的是构建时生成独立配置，不改源文件 |
| B5 | `scripts/package_full.cmd:148-159,185-186,219,229-245` | **多处 `copy /Y` 不检查 `errorlevel`。** README、pyproject、用户手册和随包脚本复制失败后仍继续；现有后置只钉住 `cli-reference.md` 等少数路径，其它缺文件可进入“完成”路径 | 每个必需复制步骤检查退出码并对账目标；用统一的 fail-closed 复制函数替代散写命令 |
| B6 | `installer/build.ps1:82-139` | **安装器输出目录不是事务。** 脚本在既有输出目录逐个覆盖 setup/downloader/payload，最后才重写 SHA256SUMS；中途 throw 会留下新旧混合文件和上一版校验清单。虽然脚本非零，目录本身仍可能被后续流程误取 | 入目录先隔离旧 sums；在同级临时目录完成所有复制与校验后原子改名，失败清理临时目录，不污染上一份可交付产物 |

### C. 安装器与下载器（本次独立回读确认）

| ID | 证据 | 缺陷与实际后果 | 修法方向 |
|---|---|---|---|
| C1 | `installer/Marguerite.Downloader/Services/DownloadEngine.cs:14-24,110-126`；`DownloaderWindow.xaml.cs:395-447,568-589`；`Marguerite.Setup/Services/InstallerRunner.cs:287-294` | **安装壳缓存跨版本复用，且壳本身不做 hash 校验。** 发布资产已经有 digest/size，`EnsureSetupShellAsync` 却优先复用无版本名的本地 `MargueriteSetup.exe`；只有重新下载载荷，未校验壳就执行。旧壳随后会按 pin 拒绝新载荷，升级被阻断；被替换的本地壳也会直接运行 | 按 tag+digest 分版本缓存；复用、下载后、执行前都强制 SHA256，尺寸只作辅助。显式用户 override 与自动缓存分开处理 |
| C2 | `DownloaderWindow.xaml.cs:106-127,135-153,281-292,385-392,610-632`；`FilmGate.cs:19-37` | **片头失败后点重试可永久等待。** 首次失败通过 `SkipFilm` 放行旧 gate；Retry 新建 `FilmGate`，但 `_videoFailed` 保持 true，既不重新播放也不再 `SkipFilm`。下载完成后 `MarkDownload()` 永远得不到 `ShouldLaunch` | 重试只重置下载侧状态；保留片头完成/失败终态，`_videoFailed` 时对新 gate 立即 `SkipFilm`。补“首次片头失败→下载失败→重试成功”回归 |
| C3 | `Services/DownloadEngine.cs:176-205,230-277,391-402` | **下载直接 `FileMode.Create` 正式目标，取消不清理，其它清理失败也被吞。** 已有 `--out`/缓存载荷会先被截断；取消重抛留下残片，下一次使用可能读到损坏文件。非取消失败虽尝试删除，但删除失败不可见 | 同目录临时文件写入，hash 校验后原子替换；取消/异常统一清理临时文件并报告清理失败，正式文件在成功前不变 |
| C4 | `Marguerite.Setup/Services/InstallerRunner.cs:377-434,690-696,822-878`；`MainWindow.xaml.cs:1441-1465` | **取消不保证 NSIS 子进程停止。** JobObject 创建、SetInformation、Assign、Terminate 的 Win32 返回值均被忽略，`TerminateChild` 没有直接终止进程的兜底；关闭确认又立即 `Cancel()+Close()`。Job 失败时 NSIS 可在窗口退出后继续写盘，留下部分安装 | 检查所有 Win32 结果；Job 不可用时直接终止并等待进程树退出，再允许关窗。取消后的磁盘恢复边界要显式记录/测试 |
| C5 | `InstallerRunner.cs:287-294`；`MainWindow.xaml.cs:827-846`；`Localization.cs:139-164,251-254` | **允许非 pin 载荷，却在完成页固定宣称 0.2.22。** 代码明确允许“其它版本+sidecar hash”，完成文案仍写死当前 pin，用户会看到自己实际选择的版本被误报 | 完成页、结果和日志统一使用 `_payload.Version`；若产品不允许非 pin，则删除这条兼容路径并 fail-closed |
| C6 | `InstallerRunner.cs:437-461` | **升级成功可被旧主程序满足。** 载荷退出码 0 后只检查 `marguerite-gui.exe` 存在；目录里旧 exe 会让“本次未正确写入但返回 0”被报成成功 | 安装前后核对文件版本/hash和安装记录，至少验证本次版本与预期一致，不能只查存在性 |
| C7 | `DownloaderWindow.xaml.cs:198-223` | **片头缓存仍固定 `promo-0.2.17.mp4`，且只按长度复用。** 当前项目为 0.2.22；同尺寸新片会误用旧缓存，嵌入资源更新不可见 | 文件名使用程序集版本并附内容 SHA256；缓存不一致时原子替换 |

上一路列出的九项 installer 修复，本次均能在当前源码找到对应实现（状态重置、载荷 SHA fail-closed、删除失败可见、关闭复查、异步 IO、单 BOM、复制 hash、自复制保护、Extras 校验）；**这只证明修复代码存在，草稿中的构建/SelfTest 通过结论未由本次复验。**

### D. Benchmark、演示与随包 runner

| ID | 证据 | 缺陷与实际后果 | 修法方向 |
|---|---|---|---|
| D1 | `scripts/bench/cache/bench_prefix_cache.py:101-128,354-377` | **已消费 done 事件不移除。** 第二轮起 `wait_for()` 会先命中第一轮旧终态，提前读取缓存指标，下一轮真实请求仍运行时还可能得到 `SESSION_BUSY`，整份缓存对比失真 | 每轮清理旧事件，或取出并删除本轮匹配终态；优先绑定 turn/task ID，而不只按 session |
| D2 | `scripts/bench/cache/bench_handoff_vs_compact.py:8-12,104-116,311-329,354-367` | **缺失 provider 指标被默认成 0。** 文件头要求缺失写 null，实现 `delta()` 却用 `after.get(key,0)`，汇总和 Markdown 把“没有证据”显示成确定的零命中。此文件在每轮 `rpc.events.clear()`（`:210-218`），因此不套用最邻近另一脚本的旧事件缺陷 | 指标三态化，任一必需值缺失一路传播 `None/null`；汇总与 Markdown 显示 N/A，并禁止计算命中百分比 |
| D3 | `scripts/bench/edg/bench_decision_reuse.py:6-9,17-45,194-223,268-310` | **有候选守卫字段但缺当前 action 的轮次被排除分母。** 文档把分母定义为“有候选节点”，候选由 spec 字段表达；实现却只看 action，缺 action 就记 `no_candidate`，可静默抬高命中率。若 spec 也缺失，当前同样不拒绝畸形轨迹 | 以候选节点字段判定分母；有候选无动作记 `no_concrete_action` miss，轨迹结构非法则退出 2。补含 spec、无 action 的反例 |
| D4 | `scripts/bench/edg/bench_decision_reuse.py:71-85`；`git ls-files --stage` 与 `git status --short` 实测 | **活动 benchmark 的 import 闭包未跟踪。** `bench_decision_reuse.py` 与 `guard_contract_reference.py` 当前均未跟踪；`bench_handoff_vs_compact.py`、`quality_reuse_bench.py`、`guard_contract_bench.py` 也未跟踪。只交付当前提交时，脚本或依赖会直接缺失 | 将 benchmark、参考实现和对应契约测试作为同一提交闭包；提交一致性门禁增加 Python import/脚本依赖覆盖 |
| D5 | `scripts/demo/capture_console.py:86-98,173-210` | **正文长度稳定四秒就接受“完整对话”。** 模型在部分输出后停顿四秒即可满足 `conversation_ok`，随后关闭浏览器并返回 0，留下半截对话截图；有新 assistant 文本并不能证明回合已完成 | 等待明确完成态/终态事件，稳定检测只能作为超时兜底；超时或仍在生成必须非零 |
| D6 | `scripts/packs/run_pack.py:133-135,159-161,183-200,264-276,490-540`；嵌入副本 `gui/src-tauri/scripts/packs/run_pack.py` | **执行失败留下中间产物，且会阻断直接重试。** ffmpeg/SAPI/转码失败只返回错误，不清理目标；`ensure_new()` 在同一 outputDir 重试时又会因残片存在而拒绝。源与嵌入副本本次 SHA256 均为 `861605BED12536A50755BB4DAE44AFBB15765B4DD4149BF9B35A04E839569D58`，所以两份都受影响 | 全部写临时文件，成功校验后原子改名；失败清理中间产物并保留原始输入。补失败后重试可成功的真实执行用例 |
| D7 | `scripts/check_plan_revision.py:11-33`；`scripts/audit_lr_probe.cjs:11-31`；`scripts/smoke_llm.cjs:8-23`；`scripts/verify_single_steer.cjs:31-40`；`scripts/verify_two_part.cjs:31-42` | **多个验证脚本只打印观察值便成功退出。** 数据库异常仍结束 0；long-running 探针按发送次数而非响应完成，约 550ms 就能打印“全部完成，无挂起”并 exit 0；LLM 冒烟收到 error 后收到 done 仍 exit 0；两个 steer 验证打印目标文本是否存在，却不据此判定。它们若被当验证证据，会把异常、未响应和错误回答全部变绿 | 明确断言目标值、错误集合和未决请求；所有异常/超时/目标不满足统一非零。若仅定位为观察探针，改名并移入 dev，避免以 check/verify 名义充当质量信号 |

### E. 其它打包配置与文案漂移

| ID | 证据 | 缺陷与实际后果 | 修法方向 |
|---|---|---|---|
| E1 | `gui/src-tauri/wix/fragments/shortcuts.wxs:80-113` | **卸载自定义动作用 `Return="ignore"` 吞掉所有失败。** 注释只需容忍“值不存在”，实际也会忽略 `reg.exe` 不可用、权限拒绝等真失败，卸载可留下指向已删除 exe 的自启动项 | 只对“值不存在”的明确返回放行，其它失败进入卸载错误/日志；用可检查结果的自定义动作替代全量 ignore |
| E2 | `gui/src-tauri/wix/fragments/shortcuts.wxs:58-74`；`scripts/package_full.cmd:1-4,29-34`；`scripts/check-website-claims.py:19-22`；`.github/workflows/ci.yml:1-11,411-447`；`gui/src-tauri/tauri.conf.json:3-5` | **多处用户/维护者可见数字已与当前实现漂移。** MSI 注册表 Version 仍为 0.2.0，全量打包标题仍打印 Release v0.1.4，官网校验器注释仍写门禁总数 25，CI 头部写 Five jobs 但实际有 docs/rust/webui/gui/pyengine/workbench 六个。当前产品版本是 0.2.22。注册表和打包输出会给出错误版本信息，注释会误导维护判断 | 版本从产品配置插值，不为历史文案机械替换；job/门禁计数由真实清单生成或删除易过期的硬数字。PR 模板中 `gui/` 的 React 描述也应随纯壳现状更新（`.github/pull_request_template.md:29-35`） |
| E3 | `scripts/README.md:16-21,32`；`scripts/package_app.cmd:86-107`；`scripts/check-doc-cli-drift.py:265,331` | **脚本目录说明仍描述旧契约。** 它称 CLI 文档只扫顶层 `docs/*.md`、token 在三前端同步、README 门禁总数等于实际调度数、`package_app.cmd` 缺 pets 会 fail-closed；当前实现分别是递归分类扫描、WebUI+TUI 端点、门禁总数未参与判定（A12）、缺 pets 只打印信息继续，空 pets 甚至打印错误后也不退出。文档会误导维护者相信不存在的保护 | 逐项同步 README 与实现；pets 若已不再必需就删除旧 fail-closed 承诺并把错误级日志改成准确说明，若仍必需则让脚本非零退出 |

## 七、本次覆盖表（文件 / 是否读过 / 结论 / 证据）

口径：`git ls-files -co --exclude-standard` 加 Glob 对账，当前共有 **194 个纳入口径的脚本文件**（107 个活动/工具脚本 + 87 个历史探针；不含 `scripts/qa`、`scripts/launch`、缓存与备份）：`scripts/` 根 97、bench 6、demo 3、dev 87、packs 1。根目录另有 13 份配置/README，installer 有 25 份源文本+8 份二进制资源，`.github` 有 7 份文本，桌面打包配置有 10 份文本。缺陷证据精确到行；“已读，无问题”以整文件阅读为证据，不虚构某一行能够证明负结论。子代理逐文件阅读的结果，主会话已对全部缺陷候选做独立回读；未采纳的候选不进入第六节。

| 文件/范围 | 是否读过 | 结论 | 证据行号/对账 |
|---|---|---|---|
| `scripts/verify.sh` | 是，分段读完整文件 | A2、A3、A7；A14 的真实调用点 | `1-1552` |
| `scripts/package_app.cmd` | 是 | A5、E3；未采纳旧版本残留候选，因为入口会先清 target | `1-218`，尤其 `51-65,173-218` |
| `scripts/package_full.cmd` | 是 | A5、B3-B5、E2 | `1-397` |
| `scripts/package_tauri.sh` | 是 | B1-B2 | `1-117` |
| `scripts/build-target.cmd` | 是 | 已读，无问题 | `1-5` |
| `scripts/check-website-claims.py` | 是 | 旧“只读首页”已消除；E2 的注释数字漂移 | `1-509`，尤其 `273-276,359-418` |
| `scripts/check_gui_shell_config.py` | 是 | 已读，无问题 | `1-313` |
| `scripts/check-shipped-resources.py` | 是 | B3；资源树存在不等于与源一致 | `1-810`，尤其 `35-39,449-462,747-801` |
| `scripts/check-sidecar-boot.py` | 是 | A4 | `1-212` |
| `scripts/assert-deliverables.sh` | 是 | A8 | `1-49` |
| 根目录其余有发现脚本 | 是 | `check-commit-consistency.py`→A1；`fetch_python_runtime.ps1`→A9；`compile_pyengine_native.py`→A10；`check-effective-chain.py`→A11；`check-readme-claims.py`→A12；`check-gate-coverage.py`→A13；`check-batch-parse.py`→A14；`check-doc-cli-drift.py`→A15；`check_visual_redlines.py`→A16；`gen-docs-inventory.mjs`→A17；`check_plan_revision.py`、`audit_lr_probe.cjs`、`smoke_llm.cjs`、`verify_single_steer.cjs`、`verify_two_part.cjs`→D7；`README.md`→E3 | 第六节对应行号；另 `check_package_redlines.py`、`check_badge.cjs` 已读，未得到足够证据列缺陷 |
| 根目录其余活动脚本与 13 份配置/README | 是，逐文件 | 已读，无高置信同类缺陷；文件名见第九节 | 整文件阅读；配置与引用存在性另经 `git ls-files` 对账 |
| `scripts/bench/cache/bench_prefix_cache.py` | 是 | D1 | `101-128,354-377` |
| `scripts/bench/cache/bench_handoff_vs_compact.py` | 是 | D2、D4；已排除旧 done 帧候选 | `8-12,90-116,210-218,311-367` |
| `scripts/bench/edg/bench_decision_reuse.py` | 是 | D3、D4 | `6-85,194-223,268-310` |
| `scripts/bench/quality_reuse_bench.py` | 是 | 已读，无问题；当前未跟踪见 D4 | 整文件；`git status --short` |
| `scripts/bench/guard_contract_bench.py` | 是 | 已读，无问题；当前未跟踪见 D4 | 整文件；`git status --short` |
| `scripts/bench/capability/validate_tasks.py`、`README.md` | 是 | 已读，无问题；tasks.jsonl 仅登记数据口径，未逐条审 60 条数据 | 整文件；数据文件不作代码结论 |
| `scripts/demo/capture_console.py` | 是 | D5 | `86-98,173-210` |
| `scripts/demo/mock_llm.py`、`render_tui.py` | 是 | 已读，无问题 | 整文件 |
| `scripts/packs/run_pack.py` | 是 | D6；与嵌入副本 SHA256 一致 | `133-135,159-161,183-200,264-276,490-540`；`Get-FileHash` 实测 |
| `gui/src-tauri/scripts/packs/run_pack.py` | 是 | 同 D6 | 与源文件逐字内容同 SHA256 `861605…D58` |
| `scripts/dev/**`（87 个历史一次性脚本） | **扫读，非活动链深审** | 按其 README 明确为未维护、未接门禁、可忽略的历史探针；不把扫读写成 87 个活动门禁均无问题 | `scripts/dev/README.md:1-29`；数量由 `git ls-files -co` 现算 |
| `scripts/qa/**`、`scripts/launch/**` | 不纳入 | 整目录忽略的本机 scratch，不属于 fresh checkout | `.gitignore:122-128` |
| installer 25 份源文本 | 是，逐文件 | `build.ps1`→B6；`DownloaderWindow.xaml.cs`→C1/C2/C7；`Services/DownloadEngine.cs`→C1/C3；`Services/InstallerRunner.cs`→C1/C4-C6；`MainWindow.xaml.cs`→C4/C5；`Localization.cs`→C5；其余 19 份已读无问题 | 第六节；25 文件清单来自 `git ls-files -co` |
| installer `Assets/` 8 份二进制 | 存在性登记，未展示正文 | 8 份均存在且被 Git 跟踪；不把二进制登记写成逐字源码审计 | `app.ico`、`brand-mark.png`、`promo.mp4`、5 份 poster 图片 |
| `.github/workflows/ci.yml` | 是 | A2、A6、E2；silent-failure 两个引用当前已跟踪 | `1-447`；`git ls-files --stage` |
| `.github/workflows/release.yml` | 是 | A5、A6 | `1-142` |
| `.github/workflows/pages.yml` | 是 | 已读，无问题 | `1-48` |
| `.github/ISSUE_TEMPLATE/{config,bug_report,feature_request}.yml` | 是 | 已读，无问题 | 三份全文件 |
| `.github/pull_request_template.md` | 是 | E2 的 React 旧描述 | `1-48`，尤其 `29-35` |
| `gui/src-tauri/tauri.conf.json` | 是 | A5、E2 | `1-85` |
| `gui/src-tauri/Cargo.toml` | 是 | A7 | `1-43` |
| `gui/src-tauri/build.rs` | 是 | B3；已排除 splash 端口候选，因为 `control_url()` 实际复用 `DEFAULT_PORT` | `1-1022`；`src/lib.rs:5115-5116` |
| `gui/src-tauri/capabilities/{default,pet-overlay,task-overlay,conversation-float}.json` | 是 | 已读，无问题；运行时 ACL 未验证 | 四份全文件；`build.rs:349-391` |
| `gui/src-tauri/wix/fragments/shortcuts.wxs` | 是 | E1、E2 | `1-123` |
| `gui/src-tauri/wix/locale/en-US.wxl` | 是 | 已读，无问题 | `1-20` |
| `gui/package.json` | 是 | 已读，无问题 | `1-39` |

## 八、跨界缺陷与未验证边界

| 项目 | 当前结论与归属 |
|---|---|
| Harness 两文件与 `core/src/harness/mod.rs` | A1 的根因属于提交一致性脚本；两个 Harness 文件及 mod 引用归 core 线，本次未修改。当前它们已真实 staged，不再是 intent-to-add；工作树中的 `staged_empty` 补丁也归其他会话，未执行、未声称已修复 |
| 侧车真实 REST 可用性 | A4 证明的是**发布冒烟会放过不可达路由**。本次没有启动侧车或发请求，因此不据此宣称当前安装版 REST 一定不可达；运行态归侧车/网关线复验 |
| 外部 `Marguerite-Releases/latest.json` | A5 证明仓库内没有机械发布闭环；外部 endpoint 当前是否存在、版本是否正确未联网验证。历史文档记录过手工上传，不等于当前状态 |
| `ExpectedSha256`、411 MB 体积与真实载荷 | 本次未找到对应载荷且禁止构建，未对实物核验；不沿用旧报告的“已验证”措辞。归发布产物线 |
| 旧官网/README 21 项漂移 | 第一至第四节保留的是上一路结果；本次只回读校验器，没有重跑，因此 21 项不是本次新鲜计数，不写成当前缺陷数 |
| C#、Rust、Node、Python 运行时结果 | 均未执行构建、SelfTest、单测、完整打包或 `verify.sh`。所有“可编译/测试通过/安装后可运行”均为未验证；本报告只交付静态审计结论 |
| `scripts/dev/**` | 历史探针只扫读并登记排除口径；若其中任何脚本重新被门禁或发布链引用，必须提升为活动脚本重新逐行深审 |

## 九、已读，无问题（静态同类判据）

以下是逐文件阅读后未得到高置信缺陷的活动文件；不代表运行时全平台证明，也不包括第六节已经列缺陷的文件。

### `scripts/` 根目录

- `build-target.cmd`、`check_gui_shell_config.py`、`check_package_redlines.py`、`check_badge.cjs`。
- Python：`calibrate_quality_gate.py`、`check_quality_gate.py`、`check_wiring_claims.py`、`verify_multitenant_ddl.py`、`audit-gate-strength.py`、`audit-wiring.py`、`audit_rpc_surface2.py`、`case_pack.py`、`disk_report.py`、`generate-third-party-inventory.py`、`kb_v14_smoke.py`、`mcp_btpanel_smoke.py`、`package_baota.py`、`probe_live_plans.py`、`probe_precise.py`、`prune_update_residue.py`、`purge_stale_targets.py`、`smoke_wps_desktop.py`、`stage-third-party-notices.py`、`test_case_pack.py`、`test_compile_pyengine_native.py`、`test_main_agent_capability_upgrade.py`、`test_webui_e2e_summary.py`、`validate_plugin_manifest.py`、`webui_e2e_summary.py`、`ws_fps_capability_smoke.py`、`ws_full_health.py`。
- `check-*.py`：`capability-claims`、`design-authority`、`disk-budget`、`doc-claim-contracts`、`doc-links`、`doc-quality`、`doc-size`、`expert-parity`、`hardcoded-values`、`installed-build`、`lfs-models`、`license-channel`、`license-headers`、`page-budget`、`placeholder-data`、`pricing-config`、`pyengine-collection`、`secrets`、`setting-readpoints`、`test-baselines`、`version-sync`、`website-authority`、`website-links`、`website-prices`。
- JS/shell：`check-{assertion-strength,silent-failures,simple-task-latency,tokens-sync}.mjs`、`check_version_sync.mjs`、`check-website-runtime.cjs`、`audit_{data_shapes,frontend_calls}.cjs`、`diag_progress_events.cjs`、`locate_aliyun.cjs`、`dsh-to-manifest.mjs`、`gen-market-index.mjs`、`split-agents-md.mjs`、`stamp-skill-requires.mjs`、`pricing-test.cjs`、`verify_v33_final.cjs`、`disk-hygiene.ps1`、`verify_first_run.ps1`。
- 配置：`assertion-weakening-{allowlist,baseline}.json`、`design-authority-baseline.json`、`doc-claim-contracts.json`、`gate-coverage-baseline.json`、`hardcoded-baseline.json`、`license-baseline.json`、`page-budget.json`、`setting-readpoints.json`、`silent-failures-baseline.json`、`wiring-baseline.json`、`pyengine-runtime-requirements.txt`。
- `guard_contract_reference.py` 的实现未见另一项逻辑缺陷，但它与 EDG benchmark 当前未跟踪，发布闭包缺陷已列 D4，不能据此说 fresh checkout 可用。

### 子目录、installer 与打包配置

- `scripts/bench/quality_reuse_bench.py`、`guard_contract_bench.py`、`capability/validate_tasks.py`：逻辑已读无问题，其中前两个的未跟踪状态另列 D4。
- `scripts/bench/capability/README.md`、`scripts/demo/mock_llm.py`、`scripts/demo/render_tui.py`。
- installer 25 份源文本中，除 `build.ps1`、`DownloaderWindow.xaml.cs`、`Services/DownloadEngine.cs`、`Services/InstallerRunner.cs`、`MainWindow.xaml.cs`、`Localization.cs` 六份外的其余 19 份：已读，无问题。
- `.github/workflows/pages.yml`、三份 ISSUE_TEMPLATE、`gui/package.json`、`gui/src-tauri/wix/locale/en-US.wxl`、四份 `gui/src-tauri/capabilities/*.json`：已读，无问题。

## 十、本次最终验证边界

- 本轮只修改四个门禁脚本及其配套自测、并修改本报告；没有修改产品源码、安装器或 `hardcoded-baseline.json`，没有 commit、stash、restore 或回滚他人改动。
- 没有运行 `cargo`、`npm run build`、`tauri build`、安装器 SelfTest、完整打包或 `verify.sh --clean --all`。需要这些证据的项目一律保留“未验证”。
- 静态事实使用 Read/Grep 逐行回读，辅以 `git status --porcelain=v2`、`git ls-files --stage`、`git diff --cached --numstat`、`git cat-file -e` 和 SHA256 对账；没有把子代理摘要直接当缺陷证据。
- 报告已逐节回读；缺陷 ID 检索为 40 行，连续覆盖 A1-A17、B1-B6、C1-C7、D1-D7、E1-E3。
- 产物非空断言第一次因 PowerShell 找不到 `bash` 而未执行；改用实际存在的 `C:\Program Files\Git\bin\bash.exe` 后，`ASSERT_DELIVERABLES_EXIT=0`。最终文件哈希在交付摘要给出。上述验证只证明报告产物完整，不证明第六节其它缺陷已修复。

---

## 十一、四项“门禁说谎”修复与本轮红绿证据（2026-11-07）

### 11.1 盘上状态与修复结论

1. **SKIP**：默认语义仍为“有跳过就非零”。选择默认严格而不是只改汇总文案，因为 CI、pre-commit 和人工自动化都以退出码为准；零 FAILED 且零 SKIPPED 才允许 exit 0。
2. **侧车 404**：仍在盘上。所有声明的 GET 探针都必须返回 200，401/403/404/5xx 或传输失败都会列出状态并返回 1。
3. **提交一致性**：`tracked` 现在来自 `git ls-tree HEAD`，另取真实 index 与 staged empty blob。HEAD 已有的空模块放行；HEAD 不存在且 staged 为空的 i-t-a/空文件报 `staged_empty`；真实非空暂存放行；索引缺失不会被 HEAD 掩盖。
4. **dry-run**：仅处理未转义的 `<`/`>`，已有 `2^>nul` 不再二次转义；`(` 只在中和 `if` 块或行首块时处理，不碰 `for` 集合；单行 `for` 转 echo，`for ... do (` 转为 `if 1==1 (` 以保留块结构。另移除了会误改 `cli-reference.md` 的 if 行内替换。

### 11.2 同一命令的本轮新证据

改前目录为 `D:\temp\gate-four-red\<场景>`，改后目录为仓库根。改前副本只恢复对应旧实现，自测代码保持相同；下表每行在改前/改后执行的是**完全相同的命令**。没有使用上轮输出冒充本轮证据。

| 场景与同一命令 | 改前红色（本轮） | 改后绿色（本轮） |
|---|---|---|
| `python scripts/test_main_agent_capability_upgrade.py` | `test_default_rejects_unverified... FAIL`、`test_default_rejects_zero... FAIL`，两个场景实际 returncode=0；`FAILED (failures=2)`，`FRESH_RED_SKIP_EXIT=1` | 3 tests 全 `ok`，`Ran 3 tests ... OK`，`FRESH_GREEN_SKIP_EXIT=0` |
| `python scripts/check-sidecar-boot.py --self-test` | 回环 `/health: 200`、`/api/config: 404` 后仍打印 `[PASS]`；`SELFTEST_OBSERVED rc=0 expected=1`，`FRESH_RED_SIDECAR_EXIT=1` | `[FAIL] ... /api/config -> 404`，`SELFTEST_OBSERVED rc=1 expected=1`，随后 `[SELFTEST OK]`，`FRESH_GREEN_SIDECAR_EXIT=0` |
| `python scripts/check-batch-parse.py --self-test` | `victims_remaining=[False, True, True]`、`redirected_effect_exists=True`，证明删除与重定向副作用真实发生；`FRESH_RED_BATCH_EXIT=1` | `victims_remaining=[True, True, True]`、`redirected_effect_exists=False`，`FRESH_GREEN_BATCH_EXIT=0` |
| `python scripts/check-commit-consistency.py --self-test` | HEAD 旧实现：`SELFTEST_GIT_INTENT_TO_ADD findings={}`，i-t-a 被当成已纳入；`FRESH_RED_CONSISTENCY_EXIT=1` | `ita/empty => staged_empty`；非空暂存后只剩 `empty => staged_empty`；HEAD 空文件不再误报；`FRESH_GREEN_CONSISTENCY_EXIT=0` |

**dry-run 必须同时满足的另一项检查：**

```text
python scripts/check-batch-parse.py scripts/package_app.cmd scripts/package_full.cmd
[OK] scripts\package_app.cmd: parse clean (utf-8, 218 lines)
[OK] scripts\package_full.cmd: parse clean (utf-8, 397 lines)
FINAL_BATCH_REAL_EXIT=0
```

**真实工作区对账：**

```text
SUMMARY references=4787 referenced_untracked=0 tracked_reference_missing=0 staged_empty=0 unique_untracked_targets=0
[PASS] tracked source references are present and tracked
CURRENT_CONSISTENCY_AUDIT_EXIT=0
```

两个 Harness 文件未执行 `git add`/`git restore`；复核时仍分别为 `A `，staged numstat 仍为 427/527 行。真实 Git 自测只在临时仓库初始化和提交基线，不触碰主仓库索引。

## 十二、剩余 36 条：影响面 × 修复成本排期

口径：成本包含实现与所需证据，不把“改一行”直接等同于低成本。“顺手修”指一个人可借现有测试/轻量夹具闭环；“等前置”写明所需窗口、权限或实测。“删候选”只在没有活动调用或脚本本来只是观察探针时成立，不把删除当作掩盖缺陷。

| 排名 | ID | 影响面 | 修复成本 | 处置与前置 |
|---:|---|---|---|---|
| 1 | A10 原生编译半转换 | 高：可删源且污染发布树 | 中 | **等原生编译验证窗口**；先保留 building 与源文件，失败不得写完成清单 |
| 2 | B4 打包改写配置无回滚 | 高：破坏工作树与并发配置 | 小 | **能顺手修**：临时副本+原子替换+故障注入即可取证 |
| 3 | C1 安装壳跨版本且未验 hash | 高：可阻断升级或执行错误壳 | 中 | **等安装器构建/自测前置**；覆盖缓存命中、替换与 digest 不符 |
| 4 | C4 取消不保证进程树退出 | 高：关窗后仍写盘 | 大 | **等 Win32/NSIS 进程树实测**；JobObject 与直接终止兜底都需验证 |
| 5 | A5 updater 无发布闭环 | 高：客户端长期不更新 | 大 | **等发布权限、签名密钥与外部 Releases 协调**，不能仅靠本地脚本宣告完成 |
| 6 | A6 tag 发布无测试前置 | 高：可发布未测二进制 | 中 | **等 CI/发布策略与同 SHA 证据**；在 release 内跑门禁或强制成功 CI |
| 7 | B3 skills 缺源仍接受旧树 | 高：安装包缺能力或带旧能力 | 中 | **等打包资源对账窗口**；release 缺源 fail-closed，源/目标 hash 一致 |
| 8 | C3 下载破坏正式目标 | 高：取消/失败破坏已有载荷 | 中 | **等安装器下载取消与失败测试**；临时文件+原子替换 |
| 9 | B6 安装器输出非事务 | 高：混合新旧包与旧校验单 | 中 | **等安装器故障注入/构建窗口**；临时目录完成后原子改名 |
| 10 | C6 旧 exe 可满足升级成功 | 高：实际未升级却报成功 | 中 | **等真实升级实测**；核本次版本/hash与安装记录 |
| 11 | D6 runner 失败残片阻断重试 | 高：产物不完整且无法重试 | 中 | **等 ffmpeg/真实产物执行窗口**；失败清理+成功后原子改名 |
| 12 | D4 benchmark import 闭包未跟踪 | 高：fresh checkout 直接缺依赖 | 小 | **等提交闭包归并**；脚本、参考实现和契约测试必须同批，不是单点代码修复 |
| 13 | A7 release 不覆盖 internal | 高：可能把 public 当 internal 验证 | 小 | **等双通道构建窗口**；显式 feature 并分别留证 |
| 14 | A9 运行时“已就绪”少测依赖 | 中高：缺包侧车被打成可用包 | 小 | **已完成（§13.4）**：8 个 imports+版本检查，缺失/错误版本/阳性对照通过 |
| 15 | A11 进程路径失败回退安装目录 | 中高：四层一致假绿 | 小 | **已完成（§13.5）**：查询失败进入 unknown，真实路径仍对账 |
| 16 | A12 README N/N 未对实际调度数 | 中：宣传与真实门禁不一致 | 小 | **已完成（§13.6）**：真实调度数对账，主检查实测 47 项通过 |
| 17 | B1 前端只比数量和入口 | 中高：陈旧资源可过检 | 小（删）/中（修） | **暂缓（§13.1）**：文件含他人未提交加固，本批未删；待所有者决定迁移还是删除 |
| 18 | B2 target/版本新鲜度不足 | 高：旧安装包冒充本次产物 | 中（删）/中大（修） | **暂缓（§13.1）**：与 B1 同一未提交改动阻塞，未删除、未宣称修复 |
| 19 | B5 多个 copy 不查返回码 | 中：缺文件仍继续打包 | 小 | **能顺手修**：统一 fail-closed 复制并核目标 |
| 20 | C2 片头失败后重试永久等待 | 中高：下载器无法完成 | 小 | **等安装器 UI SelfTest**；覆盖片头失败→下载失败→重试成功 |
| 21 | C5 非 pin 载荷完成页版本虚报 | 中：用户看到错误版本 | 小 | **等安装器自测**；用实际 payload.Version 或取消非 pin 路径 |
| 22 | E1 WiX 卸载全量 ignore | 中高：残留失效自启动 | 中 | **等 MSI 卸载实测**；仅容忍明确的不存在，其它失败可见 |
| 23 | D2 缺 provider 指标写成 0 | 中高：无证据伪成零命中 | 小 | **能顺手修**：缺失一路传播 null/N/A，禁止算命中率 |
| 24 | D1 旧 done 事件重复消费 | 中：缓存基准失真/SESSION_BUSY | 小 | **能顺手修**：每轮清理或消费本轮终态并绑定 turn ID |
| 25 | D3 有 spec 无 action 被排除分母 | 中：命中率可被人为抬高 | 小 | **能顺手修**：按候选 spec 定分母，缺 action 记 miss，畸形轨迹 exit 2 |
| 26 | A3 fail-stop 无最终汇总 | 中：未执行被误读为跳过 | 小 | **能顺手修**：finalizer 输出 NOT_RUN，保留非零退出 |
| 27 | A13 文件名出现即算 reachable | 中：装饰性门禁被判已接线 | 中 | **能顺手修**：识别真实 run_check/调度位置并加永假分支反例 |
| 28 | A15 嵌套 verb 顶层存在即旁路 | 中：虚构嵌套 CLI 可漏检 | 小 | **能顺手修**：删除旁路，必须命中自身 handler |
| 29 | A16 源文件不可读仍 PASS | 中：未扫描被计成通过 | 小 | **能顺手修**：独立 unverified 并非零，补 unreadable 反例 |
| 30 | A17 超限文档未进 CHECK | 中：预算检查形同虚设 | 小 | **能顺手修**：发布权威 oversized 进 fails；内部记录分开列 |
| 31 | A8 空目录算交付成功 | 中：空产物可交付 | 小 | **已完成（§13.3）**：目录统一拒绝，空文件/正常文件对照通过 |
| 32 | D5 稳定四秒即接受完整对话 | 中：半截回复成为验收图 | 小 | **等真实终态选择器/浏览器复验**；稳定检测只能做超时兜底 |
| 33 | E2 多处版本/计数漂移 | 低：错误元数据与维护误导 | 小 | **能顺手修**：从产品配置插值，删除易过期硬数字 |
| 34 | E3 scripts README 旧契约 | 低：维护者相信不存在的保护 | 小 | **能顺手修文档**；pets 是否必需先按当前产品口径统一，不两边同时保留矛盾 |
| 35 | C7 片头缓存固定旧版本 | 低：可能播放旧片 | 小 | **等安装器自测**；按程序集版本+内容 hash 缓存 |
| 36 | D7 多个打印即成功的探针 | 观察工具，不应进门禁 | 小 | **已完成（§13.2）**：5 个无活动调用探针已删除，README 入口同步移除，三项现有检查通过 |

**建议执行顺序：**先做第 2、14–17、19、23–31、33–34 的轻量闭环；第 17–18 先决定 `package_tauri.sh` 是删除还是保留，避免为将被删除的入口付修复成本。安装器、真实打包、双通道、发布权限相关项按各自前置成批处理，D7 与重复入口的删除决策先于后续排期。

---

## 十三、下一批 5 项执行记录（2026-11-07）

本批完成 **D7、A8、A9、A11、A12**。B1/B2 没有计入完成数；原因见 13.1。每项均保留同一命令改前红、改后绿的新输出，没有运行全量测试、构建或打包。

### 13.1 删除决策与阻塞

**D7 观察探针：已删除。** 删除前全仓检索只发现 `scripts/README.md:47` 的活动入口，以及历史文档记录；`verify.sh`、CI、`gui/package.json` 均无调用。删除文件为：

- `scripts/check_plan_revision.py`
- `scripts/audit_lr_probe.cjs`
- `scripts/smoke_llm.cjs`
- `scripts/verify_single_steer.cjs`
- `scripts/verify_two_part.cjs`

同时删除 `scripts/README.md` 的 `check_plan_revision.py` 行。历史审计/未跟踪清单中的文字保留为历史记录，不是活动入口。

**B1/B2 `package_tauri.sh`：被未提交改动挡住，本批未删除。** 文件在工作树中已包含他人加固：`NSIS_DIR` 改为 `$HOME`、陈旧前端改为唯一 `target/stale` 路径、新增安装包非空与 NSIS/MSI 计数。删除会一并丢弃这些未提交修改，所以不按“无调用”机械删除。后续由所有者确认这些加固是保留、迁移到 `package_app.cmd/package_full.cmd`，还是随重复入口一起删除。

### 13.2 D7 同命令红绿与删除后检查

同一命令：`python D:\temp\check_deleted_probes.py`

```text
# 改前
OBSOLETE_SCRIPTS_PRESENT=['check_plan_revision.py', 'audit_lr_probe.cjs', 'smoke_llm.cjs', 'verify_single_steer.cjs', 'verify_two_part.cjs']
ACTIVE_REFERENCES=['scripts/README.md:check_plan_revision.py']
RED_DELETE_PROBES_EXIT=1

# 改后
OBSOLETE_SCRIPTS_PRESENT=[]
ACTIVE_REFERENCES=[]
[PASS] observation probes are absent and no active entry point references them
GREEN_DELETE_PROBES_EXIT=0
```

删除后现有检查：

- `python scripts/check-doc-links.py`：`[PASS] 1083 relative links across 322 first-party docs all resolve`，exit 0。
- `python scripts/check-gate-coverage.py`：`SELFTEST: PASS (12/12)`，`NAMED_GUARDS total=4 reachable=4`，exit 0。
- `python scripts/check-commit-consistency.py`：`references=4787`，三类缺口均为 0，exit 0。

### 13.3 A8 空目录交付

同一命令：经 Python 包装器执行 `C:\Program Files\Git\bin\bash.exe scripts/assert-deliverables.sh --self-test` 并原样打印 stdout/stderr。

```text
# 改前
[OK-DIR] .../empty-dir (目录)
DELIVERABLES PRESENT — 所有交付物已落盘且非空，可声称已交付。
[SELFTEST FAIL] empty directory was accepted as a deliverable
ASSERT_SELFTEST_EXIT=1

# 改后
[NOT-A-FILE] .../empty-dir (目录不是具名文件交付物)
[SELFTEST OK] empty directory rejected
[SELFTEST OK] empty file rejected
[SELFTEST OK] nonempty file accepted
ASSERT_SELFTEST_EXIT=0
```

处理：该闸只验收具名文件，目录统一 `[NOT-A-FILE]` 并 exit 1；空文件与正常文件的既有语义不变。

### 13.4 A9 运行时“已就绪”

同一命令：`powershell.exe -NoProfile -NonInteractive -File scripts/fetch_python_runtime.ps1 -SelfTest`

```text
# 改前
SELFTEST_MISSING_DEPENDENCY_READY=True expected=False
SELFTEST_WRONG_VERSION_READY=True expected=False
SELFTEST_POSITIVE_READY=True expected=True
[SELFTEST FAIL] runtime readiness accepted missing dependencies or a wrong version
RED_RUNTIME_READY_EXIT=1

# 改后
SELFTEST_MISSING_DEPENDENCY_READY=False expected=False
SELFTEST_WRONG_VERSION_READY=False expected=False
SELFTEST_POSITIVE_READY=True expected=True
[SELFTEST OK] readiness requires all imports and the requested Python version
GREEN_RUNTIME_READY_V2_EXIT=0
```

处理：`Test-Ready` 现在检查 8 个真实 imports，并比较解释器实际 `major.minor` 与请求版本。自测用临时 `reportlab.py` 制造缺失、用 `0.0` 制造版本不符，本机 Python 3.14 作阳性对照；不调用 uv、不下载。实现过程中还复现并处理了 PowerShell 5 在 `ErrorActionPreference=Stop` 下把预期 native stderr 转为 `NativeCommandError` 的问题，最终按真实进程退出码判定。

### 13.5 A11 运行进程路径 unknown

同一命令：`python scripts/check-effective-chain.py --self-test`

```text
# 改前
SELFTEST_UNKNOWN_PATH path=C:\install\marguerite-gui.exe error=None
[SELFTEST FAIL] process path failure fell back to the installed executable
RED_EFFECTIVE_CHAIN_EXIT=1

# 改后
SELFTEST_UNKNOWN_PATH path=None error=无法取得运行进程 PID 4321 的实际路径，禁止用安装目录代替进程事实
[SELFTEST OK] process path failure is unknown; a real path is preserved
GREEN_EFFECTIVE_CHAIN_EXIT=0
```

处理：查询失败不再回退到安装目录自证一致；主流程写入 `unknown`，最终 exit 2。真实路径仍用于 hash/时间戳对账，路径不是有效文件也进入 unknown。

### 13.6 A12 README 门禁总数

同一命令：`python scripts/check-readme-claims.py --self-test`

```text
# 改前
[FAIL] dispatch count mismatch is rejected
RED_README_COUNT_EXIT=1

# 改后
[PASS] dispatch count mismatch is rejected
[PASS] matching dispatch count is accepted
[PASS] README gate-claim self-test: 13 checks
GREEN_README_COUNT_EXIT=0
```

处理：`gate_claim_violations` 新增实际调度数判据，主流程传入 `len(dispatched_checks())`。即使 README 与证据记录同写一个错误 N/N，也会被真实调度数拒绝。真实仓库主检查随后通过：`verify.sh --all dispatches 47 checks`，双语 README 与能力注册表一致，`README_MAIN_EXIT=0`。

### 13.7 核心热文件的后续方案与冲突点（本批未实施）

本批五项均不需要修改 `core/src/plan/`、`core/src/guard/`、`core/src/gateway/methods.rs` 或 `core/src/gateway/chat.rs`，这些路径保持未触碰。若后续条目需要进入产品层，按下列方案单独排队，不与当前热文件所有者并行修改：

| 路径 | 仅在后续确有需要时的方案 | 当前冲突点/前置 |
|---|---|---|
| `core/src/plan/` | 若重建 plan-revision 契约，直接以真实计划状态机构造“修订落盘/失败可见”用例，不恢复本批删除的打印型探针 | plan 属热文件；先确认所有者与契约测试入口，再独立先红后绿 |
| `core/src/guard/` | D3 本批范围仍只修 benchmark；若产品 controller 也需候选判定，抽取共享纯函数，让 benchmark 与生产共用同一候选分母 | guard 编译虽恢复，仍按用户指定热文件冻结；先核对 `guard_contract_reference.py` 与生产契约，禁止直接并行改 |
| `core/src/gateway/methods.rs` | 若真实 REST 缺路由，补齐方法注册、dispatch、能力清单和契约测试；本批只修启动探针，没有声称生产路由已修 | 网关方法注册可能正被其它链路修改，需先冻结方法表并做可达性对账 |
| `core/src/gateway/chat.rs` | D1/D2 若扩展到真实回合终态或 usage 字段，先加协议级契约测试，再修改事件/usage 产生点 | chat 属既有高并发占用文件；必须等所有者窗口，不在 benchmark 修复中骑带 |

### 13.8 本批边界

没有 commit、打包、构建或全量测试；没有修改产品源码和 `hardcoded-baseline.json`。所有“通过”均只指上述定向自测与静态检查，不能外推为全仓测试或安装包验收通过。

---

## 十四、硬编码门禁 29+5 分类与全盲治理（2026-11-07）

证据：`artifacts/2026-11-07-ppt-quality-verify-clean-all.log` 只展开了 21 条 baseline 和 5 条失效，没有展开 29 条 new。为逐项分类，本次单独运行 `python scripts/check-hardcoded-values.py`，完整输出到 `D:\temp\hardcoded-current.log`，实测 `HARDCODED_CURRENT_EXIT=1`、`hits=1343 baseline=1314 new=29`，并逐条回读当前源码。**没有运行后续 clean/build/test，也没有修改检查器或基线。**

### 14.1 29 条新命中逐项分类

类别含义：**真实缺陷**应修产品常量/配置，不能进基线；**合理新增**有明确协议、调用方或沙箱语义，可带审计记录进基线；**检查过严**是扫描器误解语义，应修扫描器，不能进基线。

| # | 命中 | 类别 | 判断依据与处理 |
|---:|---|---|---|
| 1 | `core/src/cli/program.rs:1424 / 3` | **真实缺陷** | `tokio::time::timeout(Duration::from_secs(3))` 是生产 TCP 探测超时，直接埋在调用点；应提取命名常量/配置，不能登记成“合理新增” |
| 2 | `core/src/cli/program.rs:1505 / 8` | **真实缺陷** | `probe_auth(...Duration::from_secs(8))` 是真实鉴权网络超时，影响等待与失败语义；应与 TCP 超时统一命名管理 |
| 3 | `core/src/cli/program.rs:1752 / 100` | **合理新增** | `ledger --limit` 可由调用方显式覆盖，100 只是输出条数默认值，不涉及隐藏网络/安全策略；可登记“CLI 可覆盖默认值” |
| 4 | `core/src/cli/program.rs:2088 / 20` | **合理新增** | usage ledger 同样暴露 `--limit`，且随后 `clamp(1,200)` 有界；20 是用户可覆盖的展示默认值，不是不可控行为 |
| 5 | `core/src/devices/adapter.rs:149 / 15` | **真实缺陷** | `reqwest::Client::builder().timeout(Duration::from_secs(15))` 是所有真实 HA 请求共享的生产网络超时，当前没有命名配置入口 |
| 6 | `server/app/multitenant/db.py:97 / 5000` | **合理新增** | `Database(url, busy_timeout_ms=5_000)` 已是带单位、可由调用方覆盖的构造参数，不是埋在执行体内的不可调值；可登记该默认值及来源 |
| 7 | `server/app/multitenant/db.py:112 / 1000` | **检查过严** | `self.busy_timeout_ms / 1000` 是毫秒到秒的单位换算，不是配额/超时阈值；扫描器应按 AST 识别换算除数 |
| 8 | `server/app/multitenant/device.py:29 / 200` | **真实缺陷** | `client_name[:200]` 是生产输入边界上限，裸写会让 API 与 DDL/校验规则难以同步；应使用命名人机可读上限并加边界测试 |
| 9 | `server/app/multitenant/device.py:29 / 5` | **合理新增** | 5 写入 `interval_seconds`，是设备授权轮询协议默认值，单位与语义明确；可登记为协议默认值 |
| 10 | `server/app/multitenant/device.py:35 / 1000` | **检查过严** | `TTL_MS // 1000` 是把毫秒 TTL 转为响应的秒数，纯单位换算，不应按 magic 处理 |
| 11 | `server/app/multitenant/device.py:35 / 5` | **合理新增** | 与 #9 是同一协议值在响应 `"interval"` 中的投影；命中两次但基线键同为 `device.py + 5`，只需一个带理由条目 |
| 12 | `server/app/multitenant/payments.py:191 / 409` | **检查过严** | `raise ApiError(409, "PLAN_VERSION_CONFLICT", ...)` 是 HTTP 409 业务冲突，不是 magic；`ApiError` 构造器应纳入状态码识别 |
| 13 | `server/app/multitenant/postgres_verify.py:52 / 30000` | **合理新增** | 该文件是显式隔离 PostgreSQL 验证，30s 是 smoke 验证预算，不是生产服务超时；可登记“隔离验证专用” |
| 14 | `server/app/multitenant/postgres_verify.py:69 / 127.0.0.1` | **合理新增** | 隔离验证中的虚拟身份 `client_ip`，配合 `pg@example.invalid` 与随机 schema，不是生产连接地址 |
| 15 | `server/app/multitenant/postgres_verify.py:69 / http://127.0.0.1` | **合理新增** | 隔离注册的 `base_url` 快照，DSN 仍必须来自 `MT_POSTGRES_DSN`，没有隐藏真实外部端点 |
| 16 | `server/app/multitenant/postgres_verify.py:74 / 127.0.0.1` | **合理新增** | 沙箱订单元数据，文件会在 finally 清理随机 schema；语义与 #14 同类 |
| 17 | `server/app/multitenant/postgres_verify.py:74 / http://127.0.0.1` | **合理新增** | 沙箱订单 `base_url`，不是生产 callback 地址；与 #15 同类 |
| 18 | `server/app/multitenant/quality.py:16 / 8000` | **合理新增** | `quality_floor_bp/actor_q_bp` 的 8000bp 默认下限，单位和保守质量语义明确；不是任意 port，尽管 `PORT_CONTEXT` 误标成 port |
| 19 | `server/app/multitenant/quality.py:19 / 30` | **合理新增** | 标定至少 30 个实测样本是协议下限，与独立评估者条件共同出现；应登记协议依据，而非改成放松门槛 |
| 20 | `server/app/multitenant/quota.py:57 / 409` | **检查过严** | `ApiError(409, "QUOTA_NOT_CONFIGURED")`，HTTP 状态码误报 |
| 21 | `server/app/multitenant/quota.py:58 / 0` | **检查过严** | `entitlements[0]` 是取首条权益，0 是索引，不是配额数值；AST 应排除普通下标索引 |
| 22 | `server/app/multitenant/quota.py:65 / 0` | **检查过严** | 同为 `entitlements[0]` 的普通索引 |
| 23 | `server/app/multitenant/quota.py:66 / 0` | **检查过严** | 同为 `entitlements[0]` 的普通索引 |
| 24 | `server/app/multitenant/quota.py:117 / 422` | **检查过严** | `ApiError(422, "QUOTA_USAGE_INVALID")`，HTTP 状态码误报 |
| 25 | `server/app/multitenant/quota.py:119 / 422` | **检查过严** | `ApiError(422, "METERING_STATE_INVALID")`，HTTP 状态码误报 |
| 26 | `server/app/multitenant/quota.py:156 / 422` | **检查过严** | `ApiError(422, "QUOTA_USAGE_INVALID")`，HTTP 状态码误报 |
| 27 | `server/app/multitenant/quota.py:182 / 409` | **检查过严** | `ApiError(409, "QUOTA_EXCEEDED")`，HTTP 状态码误报 |
| 28 | `server/app/multitenant/quota.py:193 / 409` | **检查过严** | `ApiError(409, "QUOTA_EXCEEDED")`，HTTP 状态码误报 |
| 29 | `server/app/multitenant/quota.py:254 / 409` | **检查过严** | `ApiError(409, "QUOTA_REFUND_CONFLICT")`，HTTP 状态码误报 |

**计数复核：真实缺陷 4（#1/#2/#5/#8）；合理新增 12（#3/#4/#6/#9/#11/#13-#19）；检查过严 13（其余）。**

合理新增的 12 个命中按现有 `file + line_pattern` 键去重后只有 **9 个基线条目**：`device.py/5` 两条合一、`postgres_verify.py/127.0.0.1` 两条合一、`postgres_verify.py/http://127.0.0.1` 两条合一。若后续按本节证据应用新增并 prune 下节 5 条，条目数与 cap 应为 **966 + 9 - 5 = 970**。这只是对账结果，本次未执行该更新。

### 14.2 5 条失效基线逐项判断

这 5 条均属于**合理基线变更（prune）**，没有证据要求继续保留旧账，也不是通过改扫描器掩盖。

| 基线键 | 当前源码证据 | 结论 |
|---|---|---|
| `core/src/agent/trellis.rs / 1` | 生产路径已由“最近 1ms”改为 `bus.history_all()` 有界全量历史（当前 `:109-117`）；剩余 1ms 只在注释/测试，扫描器会屏蔽 | **合理 prune**：旧生产字面量已消除 |
| `core/src/cli/program.rs / models.local` | 当前 `models.local.deploy` 只在 `:2150` 注释中，实际调用是直接 `gateway::local_models::local_deploy`（`:2152-2163`） | **合理 prune**：域名字符串已不在生产代码字面量中 |
| `core/src/devices/mqtt.rs / 127.0.0.0` | 当前只在 `:72` 注释 `127.0.0.0/8` 中出现，生产判定复用 `audit_store::airgap::is_loopback`（`:76-80`） | **合理 prune**：网络段逻辑已集中到既有 helper |
| `core/src/gateway/collab.rs / 22` | 已提取 `const DEFAULT_SSH_PORT: u16 = 22`（`:23`），解析与测试均复用该常量 | **合理 prune**：已按门禁目标迁移到常量 |
| `core/src/gateway/ops_dispatch.rs / 1` | 旧 `object.len()+1` 已改为 `object.len()+RESERVED_REQUEST_FIELDS`，常量为 2（当前 `:205` 及常量定义） | **合理 prune**：旧数值和裸写形式都已失效 |

### 14.3 为什么停在第 7 项，以及 fail-stop 是否设计正确

当前 `--all` 在 `verify.sh:1537-1540` 调用 `check_hardcoded_values` 后立即判断 `$?`，非零就打印“停止后续构建与测试”并 `exit 1`。`check_core_tests` 到 `:1542` 才调用，而 `cargo clean` 位于该函数内部，所以日志中的 7 项顶层 PASS 后，**没有执行 clean、构建或测试，也没有最终汇总**。`run_check` 虽已记录失败，但直接 exit 绕过了汇总段。

**对硬编码门禁采用这种 fail-stop 不合理。** 它是独立静态检查，其结果不影响 Rust/Python 测试是否可执行。让它阻断后续 40 项会造成三个后果：

1. 一次只能看到一个失败面，修复反馈被迫串行化；
2. 为尽快看到构建结果，维护者更容易把未审项塞进基线，形成放水激励；
3. 前置失败没有统一的 `NOT_RUN` 记录，读者无法区分“未执行”“跳过”“通过”。

**建议按依赖分阶段，而不是简单删除所有退出码约束：**

| 阶段 | 内容 | 失败后的行为 |
|---|---|---|
| A. 来源可信与调度完整性 | 提交一致性、许可指纹、门禁覆盖 | 同阶段全部跑完并汇总；若失败，构建依赖项标 `NOT_RUN(reason)`，独立静态检查仍可继续 |
| B. 独立静态检查 | 硬编码、文档、治理层、密钥、链接、声明 | 全部执行并记录，任何单项失败都不阻断其它独立检查 |
| C. 构建与测试 | core/webui/gui/pyengine/workbench | 仅被 A 的真实前置失败阻断；B 的硬编码失败不得阻断。某构建失败后，只把依赖该构建的测试标 `NOT_RUN`，其它栈继续 |
| D. 最终汇总 | 所有阶段 | 必须经统一 finalizer/trap 输出 PASS/FAILED/UNVERIFIED/**NOT_RUN**；任一失败或非许可跳过均非零，绝不因“跑完”而变绿 |

`--fast` 可以保留更积极的 fail-fast；`--clean --all` 的目标是完整取证，应优先保证所有独立结论可见。最小止血可先把硬编码检查移到构建测试之后，但长期应使用阶段依赖与统一汇总，而不是继续调整调用顺序掩盖下一处前置失败。

### 14.4 基线变更怎样做到可审计

现有机制已经有 `reason/owner/since/expires/renew_count/renewed_reason` 和 cap 的 `raised_by/raised_reason`，但仍有四个缺口：

- 多数理由只是“现存字面量；初始全量基线”，没有语义判断和源代码证据；
- `head_baseline()` 对相对 HEAD 的新键一律报“只允许减少”，使合法新增即使填写 cap 理由也无法通过；
- `--prune-stale` 可以自动删除而没有逐条 prune 理由；
- `write_baseline()` 重建顶层对象，不能可靠保留完整的变更账与扩容元数据。

**建议在同一 `hardcoded-baseline.json` 增加 append-only `change_log`，并让门禁校验“当前 diff 必须有新账”：**

```json
{
  "action": "add | prune | update | renew",
  "file": "server/app/multitenant/quality.py",
  "line_pattern": "30",
  "reason": "标定协议要求至少30个独立实测样本，非任意超时/配额",
  "source_check": "server/app/multitenant/quality.py:14-22 的参数与拒绝分支",
  "evidence": "docs/audit/2026-11-06-manual-sweep-buildchain.md#14.1-19",
  "reviewer": "buildchain-audit",
  "date": "2026-11-07"
}
```

必须落实的机械规则：

1. **每个相对 HEAD 的 add/prune/update/renew 都必须有对应的新 change_log 记录**；有账无实际 diff、或有 diff 无账都失败。cap 变更继续使用 `raised_by/raised_reason`，不能只靠 cap 理由替代逐条账。
2. **新增条目必须写语义理由和源代码位置**；禁止新账继续使用“现存/初始全量基线”这类无判断文本。真实缺陷和检查误报不得通过补账洗白。
3. **prune 必须附源码消除证据**，例如常量名、helper 或生产路径删除点；不允许仅凭 `--prune-stale` 自动写盘。该命令应先输出候选，只有审阅清单匹配时才应用。
4. **证据必须随仓库可复现**。`artifacts/` 被 gitignore，不能成为基线的唯一证据；至少记录当前源码路径与语义，正式报告应进入可跟踪的 `docs/` 后再引用。
5. **续期沿用最多一次约束，并补 update/renew 账**；说明为什么仍未到迁移期限、下一次到期日和复核人，不能无限滚动。
6. **写盘保留完整账与元数据**，`write_baseline` 不得重建时丢掉 `change_log/raised_by/raised_reason`。自测至少覆盖：无账新增、无证据新增、通用理由、无账 prune、有效 add/prune、伪造多余 change_log。

按这个方案，本次若后续应用变更，账上应明确写出：**9 条 add（覆盖 12 个合理命中）、5 条 prune、0 条误报进基线、4 条真实缺陷保持红色；最终 cap=970**。即使基线更新完成，只要这 4 个真实缺陷未修，硬编码门禁仍应保持非零，不能宣称全绿。

### 14.5 本次实际变更边界

本节只新增分析与方案，没有修改 `check-hardcoded-values.py`、`verify.sh` 或 `hardcoded-baseline.json`，因此不声称门禁已转绿。扫描器的 13 条误报、4 条真实生产硬编码、9+5 条基线变更以及 fail-stop 改造均仍需各自按上述方案实施并验证。

## 十五、按批准顺序实施硬编码与门禁编排修复（2026-11-07）

本节记录 §14 方案的实际落地，顺序严格为：真实缺陷 → 扫描器 → prune → 带账 add → `verify.sh` 阶段化。局部检查通过只证明对应改动，不代表全仓门禁通过；完整 `--clean --all` 结果另列于 §16。

### 15.1 第一步：四条真实生产硬编码

| 原命中 | 当前实现 | 语义变化 |
|---|---|---|
| `core/src/cli/program.rs` TCP 3 秒 | `DOCTOR_TCP_CONNECT_TIMEOUT = Duration::from_secs(3)`，TCP 探测复用该常量 | 仅命名提取，超时值不变 |
| 同文件鉴权 8 秒 | `DOCTOR_AUTH_PROBE_TIMEOUT = Duration::from_secs(8)`，`probe_auth` 复用该常量 | 仅命名提取，超时值不变 |
| `core/src/devices/adapter.rs` HA 15 秒 | `HA_REQUEST_TIMEOUT = Duration::from_secs(15)`，`reqwest::Client::builder` 复用该常量 | 原调用点已有 15 秒超时，本次没有新增或改变超时行为 |
| `server/app/multitenant/device.py` 设备名 `[:200]` | `CLIENT_NAME_MAX_LENGTH = 200`，切片复用该常量 | 仅命名提取，输入上限不变 |

同一 `python scripts/check-hardcoded-values.py` 的阶段复扫从 `new=29` 降为 `new=25`，上述四个生产调用点不再出现在命中中；没有用基线吸收它们。

### 15.2 第二步：扫描器语义修复与反向证据

`scripts/check-hardcoded-values.py` 新增 `python_semantic_exemptions`，只豁免三类可判定语义：`ApiError` 第一参数的 100–599 HTTP 状态码、普通常量下标、具有明确时间单位上下文的 `/1000` 或 `//1000` 换算。`token_limit = budget / 1000` 这类非单位除法仍必须报红，避免把扫描器改瞎。

`python scripts/check-hardcoded-values.py --self-test` 的实测输出为：

```text
SELFTEST api_conflict observed=[] expected=[]
SELFTEST api_validation observed=[] expected=[]
SELFTEST ordinary_index observed=[] expected=[]
SELFTEST seconds_conversion observed=[] expected=[]
SELFTEST floor_seconds_conversion observed=['magic:5'] expected=['magic:5']
SELFTEST real_timeout_remains_red observed=['magic:15'] expected=['magic:15']
SELFTEST non_unit_divisor_remains_red observed=['magic:1000'] expected=['magic:1000']
[SELFTEST OK] semantic exemptions preserve real hardcoded detection
```

因此既有改前 `new=29` 中的 13 条误报被语义修复释放，又保留了两个故意违规反例。该自测已作为独立检查接入 `verify.sh --all`，不是只在本机手工运行的一次性证明。

### 15.3 第三步：带账 prune 失效项

`hardcoded-baseline.json` 的 `change_log` 逐条记录 §14.2 原五项 prune：全量历史回放、直接函数调用、共享 `is_loopback` helper、`DEFAULT_SSH_PORT`、`RESERVED_REQUEST_FIELDS`。扫描器修复还使 `server/app/extended.py` 的 `ApiError` 429、503 两条旧基线失去对应命中，故一并以 HTTP 语义证据 prune；实际合计 **7 条 prune**，不是把原五项静默扩成无说明的七项。

每条记录均含 `action/file/line_pattern/reason/source_check/evidence/reviewer/date`，`evidence` 指向本报告的 §14.2，`source_check` 指向当前源码位置。`artifacts/` 日志不是这些变更的唯一证据。

### 15.4 第四步：九条带账新增与 cap 对账

12 个合理命中按 `file + line_pattern` 去重后为 9 个条目：CLI 两个可覆盖的展示默认值、`busy_timeout_ms`、设备轮询协议默认值、隔离 PostgreSQL 验证的 30 秒预算与两组回环快照、质量下限 8000bp、标定样本下限 30。9 条均在扫描器修复和 prune 之后才添加，并逐条写入同样的八字段 `change_log`；没有整体刷新基线。

最终对账为 `966 - 7 + 9 = 968`，所以 §14 早先按 5 条 prune 估算的 970 被实测修正为 **968**。主检查实测：

```text
BASELINE_CAP entries=968 cap=968
SUMMARY hits=1322 baseline=1322 new=0
[PASS] 硬编码门禁 (check-hardcoded-values.py) (30s)
```

基线审计自测同时覆盖有效/无账 add、有效/无账 prune、多余账、update、历史保留和删除历史，八组均通过；历史 `change_log` 不得删除或篡改。

### 15.5 第五步：阶段化调度、NOT_RUN 与统一汇总

`verify.sh --all` 仍调度 **47 个命名 `check_*` 项**，分为 A 来源可信与调度完整性、B 独立静态检查、C 构建与测试、D 统一汇总。硬编码函数内的自检是额外一条 `run_check` 结果行，因此最终通过/失败数量必须以本次 `SUMMARY` 实数为准，不能把 47 个调度函数误当成结果行总数。A 失败才通过 `run_dependent` 阻断 C，并显式登记 `NOT_RUN(reason)`；B 的硬编码、文档或其它独立静态失败不会阻断 C。`NOT_RUN` 与工具缺失导致的 `SKIP` 分开记账，二者都不会被计入通过或让闸门变绿。

调度计数器 `check-readme-claims.py` 与 `check-test-baselines.py` 均已识别 `run_precheck` / `run_dependent` 包装，实测仍为 47 项。core 集成测试末尾的 Python 反例实测：

```text
Ran 5 tests in 0.300s
OK
```

覆盖默认 `UNVERIFIED` 非零、零 PASS 非零、零 FAILED 且零 SKIP 才可 exit 0、`NOT_RUN` 可见且非零，以及 `--all` 阶段包装和硬编码失败后不得直接退出。另以调度包装反例确认：A 阻断时构建项记 `NOT_RUN`；仅 B 静态失败时构建仍实际执行。
