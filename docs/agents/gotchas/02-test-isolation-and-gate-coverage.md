<!-- 本分册由 docs/agents/04-gotchas.md 按主题拆出（拆分日 2026-11-01；原册 127636 B / 1044 行，超「分册 ≤ 32 KiB」约定 4 倍）。
     哨兵行以下的正文是从原文件**逐字节搬运**的条目，一字未改；每条上方 `<!-- source: ... -->` 记录其在原文件里的行区间。
     新增同主题的坑请写进本册，不要写回 04-gotchas.md —— 它现在只是索引。 -->

## 4.x 已知坑 · 分册：测试隔离、偶发与门禁覆盖（假绿 / 夹具落盘 / 并行争用 / 死树没被跑）

<!-- ==== BODY: 以下正文逐字节搬运自 docs/agents/04-gotchas.md（2026-11-01 快照）==== -->
<!-- source: 04-gotchas.md L31-52 -->
- **🧪 「隔离网关」并没有隔离 —— 改 `HOME`/`USERPROFILE` 在 Windows 上无效**（R52 实测，同时解释了一类红用例）。
  `Config::config_dir()` 用 `dirs::home_dir()`，而它在 Windows 上走 **Known Folder API**，**不认 `USERPROFILE`/`HOME`**
  （`LOCALAPPDATA` 是认的，所以 `AppData/Local` 那半是真的隔离）。实测：以 `USERPROFILE=$tmp HOME=$tmp LOCALAPPDATA=$tmp/AppData/Local`
  起的「隔离网关」，跑完一轮后**真实 `~/.marguerite/config.yaml` 的 mtime 变了**（12:22:12 → 12:23:35），
  而 `$tmp` 下**根本没有 `.marguerite` 目录**。两个后果都是真缺陷：① e2e/冒烟/探针会**写用户的真实配置**
  （`settings-modal.spec` 正好在翻 privacy 开关）；② 隔离网关与常驻 daemon **争抢同一份 config.yaml** —— 就是
  「并发写丢更新」的真实现场：两条并行 `config.patch.safe` **都回 `ok: true`**，而**只落一条**。
  ✅ 已修：`Config::config_dir()` 新增 **`MARGUERITE_CONFIG_DIR`** 覆盖（空串按未设置，否则配置目录会被解析成 cwd，
  配置静默丢失），`verify.sh` 与 `smoke_orchestrate.sh` 的隔离启动都带上它；解析逻辑抽成纯函数
  `resolve_config_dir()` 以便单测（**不要在单测里改全局 env**：Rust 测试并行跑，会串扰其它用例）。
  写路径另加 Rust 侧 `CONFIG_WRITE_LOCK`（`gateway/config.rs`）把「load → 改 → save」整段串行化；
  pyengine 侧**没有锁**（它的读改写窗口内不存在 `await`，asyncio 无从交错 —— 实测 `gather` 双写都落盘），
  但该不变量写进了 `rpc_config.py::_handle_config_patch` 上方注释：**在持久化前插入 await 必须先补串行锁**。
  **判据**：隔离是否真的生效，看**真实配置 mtime 前后是否相等**（不能只看「测试通过」）；并发写则看
  `scripts` 外的一次性探针：两条并行 patch **两边的键都要在 `config.get` 里可见**。
  回归守卫：`test_resolve_config_dir_prefers_env_override`、`test_concurrent_config_patch_keeps_both_writes`
  （Rust；把锁去掉后它**第 0 轮**就报「两边都回 `ok:true` 但只落一条」—— 有牙）、
  `test_concurrent_safe_patches_keep_both_updates`（pyengine；钉住「并发双写都落盘」这个用户可见契约）。
  ⚠️ 诚实边界：写锁是**进程内**的（覆盖了实测到的现场：同一网关的并发请求、以及 e2e 与常驻 daemon 抢同一文件 ——
  后者已靠 `MARGUERITE_CONFIG_DIR` 从根上消除）。**跨进程**同写（例如 TUI 与网关同时改 `~/.marguerite/config.yaml`）
  仍可能互相整份覆盖，文件级锁尚未实现。

<!-- source: 04-gotchas.md L162-172 -->
- **🧪 那个「偶发」的 `settings-modal` 用例不是超时抖动，是断言过窄**（R57 定根因 + 已修）。
  失败时 Playwright 的 ARIA 快照显示 Model Routing 面板渲染的是**空状态**（`Add a model provider to start`
  → `data-testid="model-strategy-provider-first"`）；生效条件是 `panel.hasSavedProvider`
  （= `primaryProviderIsConfigured`，看 `effective.fields['llm.provider'].source` 与 `onboardingStatus.llmConfigured`）。
  **隔离网关用的是空配置**，所以「没有服务商」才是常态；旧断言无条件等策略卡 radiogroup → 时红时绿。
  修法（不弱化）：接受两种**都合法**的渲染，并加自证 —— 两者**恰好**出现其一
  （`count() + count() === 1`，面板没渲染时是 0/0 而先失败）。
  实测：修前两次全量门禁各红一次；修后连跑 **5 次全量 `--e2e`（3+2）全绿 95/95**。
  ⚠️ 教训：`serial` 模式把一例失败放大成 ~20 例 skip（表现为 `75 passed + 1 failed`），别被「通过数骤降」
  误导成「大面积回归」。

<!-- source: 04-gotchas.md L191-234 -->
- **🧾 `pyengine/tests/test_gateway` 曾是没人跑的死树 —— R58 已接入门禁**（R55 发现，R58 修复）。
  `verify.sh --pyengine` 只跑 `pyengine/tests/unit`（761 例），CI 也只跑同一层外加一个**只查收集**
  的检查（`check-pyengine-collection.py`）。于是 `tests/test_gateway` 2900+ 个通过用例**没有任何门禁在跑**，
  失败长期无人看见（R58 复测基线：**2901 passed / 29 failed / 162s**）。
  ⚠️ 这与 R24（pyengine 未进门禁）、R28（workbench 未进门禁）是**同一类缺陷的第三次**：一个目录改名
  就能让一整棵 2900+ 用例的测试树静默失效。R58 把 29 例逐条定性并修复后，接入
  `check_pyengine_gateway_tests`（`--pyengine` 与 `--all` 都调度，README 闸门总数 23 → **24**）：
  1. **13 处静态源断言指向从未迁移的上游控制台目录 `opensquilla-webui/`**（本仓控制台是 `webui/`）：
     `test_chat_view_static.py`、`test_chat_meta_{command,ribbon}_static.py`、`test_health_view_static.py`、
     `test_static_onboarding_views.py`、`test_webui_sources_row_static.py`。已抽到**单一模块**
     `tests/test_gateway/spa_source.py`（`SPA_ROOT` / `spa()`），不再逐文件写死路径。
     ✅ 断言字面量在 `webui/` 里**逐条命中**（70+ 条探针实测），即 `webui/` 就是那个 SPA 的迁移体 ——
     缺的只是路径，所以修复=换路径，不是换契约。
     ⚠️ 其中两条是**断言本身有缺陷**，与目录名无关：①`sharedRoutes.ts` 的
     `assert "HealthView.vue" not in routes` 被现役 `@/views/EngineHealthView.vue`（`/engine` 的仪表盘）
     **子串误伤** → 改为断言导入路径 `"/views/HealthView.vue" not in routes`；②`ChatView.vue` 断言
     `const pendingForkBeforeMessageId = ref(...)` 在视图里，而该 ref 已抽到
     `views/chat/useChatViewState.ts` → 断言改到新家，其余接线断言（传入两个 composable、会话切换时清零）
     原样保留。
  2. **14 例 auto-summarize 的根因是夹具 `budget=10` 低于「压缩后载荷」的估算地板** ——
     R55 记的「行为漂移、实现已变」**定性错了**，此处更正。`AUTO_SUMMARIZE` 只有「压缩后估算 ≤ budget」
     才走成功分支；估算器有**两档**：装了 `tiktoken`（`pyproject` 的 `memory`/`recommended` **可选** extra）
     时 ≈ chars/4，**未装**时回退保守的 utf8 bytes/2（约翻倍）。两档下「kept entry + 回放 summary +
     新消息」的地板是 **11 / ~7 tokens**，所以 `budget=10` 只在装了 tiktoken 的机器上能成功。
     **实测三连**：把估算器钉成 chars/4 跑该文件 → 41 passed；本机默认档 → 14 failed；
     改成两档都成立的 `_AUTO_BUDGET = 20` → **两档都 2929 passed / 0 failed**。
     ⚠️ 教训：夹具被校准到「某个可选依赖存在时的估算语义」，会让 CI 与开发机红绿不一 —— 而这正是
     门禁层最容易长期无人发现的那类缺陷。
  3. **1 例断言源码树没有 dist 元数据时的行为**：`test_status_version_provider.py` 断言
     `opensquilla.__version__ == importlib.metadata.version("opensquilla")`，而本仓**从不安装这个包**
     （`pythonpath = ["src"]`，见下条）→ 它在任何源码树上必红。改为：有 dist 元数据时比对元数据；
     没有时**仍咬住真契约**（`__init__.py` 的哨兵必须是 `0.0.0+unknown`，不得退化成硬编码 semver ——
     那正是该模块存在的理由）。
  4. **1 例断言从未迁移的上游文档章节**（`docs/troubleshooting.md` 的「Control UI Assets Are Unavailable」）
     → 显式 `pytest.mark.skip` 并写明原因（与 `_INHERITED_GROUPS` 同类：具名列出，不是假装通过）。
     ⚠️ 该层门禁因此带 `-rs`，让跳过原因出现在证据里（§8「跳过 ≠ 通过」）。
  与 `tests/unit` 拆成两条检查是刻意的：**162s** 与「纯单测 11s」不同量级，混进同一条 `[PASS]` 会掩盖慢测。
  现状：**2956 passed / 0 failed / 11 skipped / 169s**（2026-10-28 全量闸门实测；该目录**不含**任何 llm/live/browser marker，
  实测 0 处 —— 所以它不需要 marker 排除表，也就不存在第二份会漂移的清单）。
  ⚠️ 其余目录（`test_scripts` / `test_desktop` / `test_packaging` / `test_provider` /
  `test_skills` / `test_public_release_hygiene.py` …）**仍无门禁执行**；全树**执行**结果未测（不可测），
  不要声称它绿。⚠️ 另：`hatch_build.py`、`THIRD_PARTY_NOTICES.md`、`test_compose_yaml_shape.py` 里
  仍写着 `opensquilla-webui/`（各自有独立理由，本轮未动）。

<!-- source: 04-gotchas.md L235-302 -->
- **🧾 契约族六个目录曾是没人跑的死树 —— R60 已接入门禁**（R59 发现，R60 修复）。
  与 R58 的 `tests/test_gateway`、R24 的 pyengine、R28 的 workbench 是**同一类缺陷的第四次**：
  `verify.sh --pyengine` 只跑 `tests/unit` + `tests/test_gateway`，于是 `test_ci` / `test_migrations` /
  `test_sandbox` / `test_onboarding` / `test_tools` / `test_recovery` 里 **30 个失败长期无人可见**。
  R60 新增 `check_pyengine_contract_tests`（`--pyengine` 与 `--all` 都调度，**一次检查内逐目录登记证据**，
  闸门总数 24 → **25**）。R59 基线 → R60 现状：
  | 目录 | R59（未接门禁） | R60（已接门禁） |
  |---|---|---|
  | `test_ci` | 35p / 0f / 1s（48s） | 35p / 0f / 1s（35s） |
  | `test_migrations` | 59p / 0f（23s） | 59p / 0f（23s） |
  | `test_sandbox` | 1738p / **11f** / 346s（94s） | 1746p / **0f** / 349s（89s） |
  | `test_onboarding` | 955p / **3f** / 6s（44s） | 956p / **0f** / 8s（41s） |
  | `test_tools` | 1200p / **2f** / 23s（109s） | 1202p / **0f** / 23s（92s） |
  | `test_recovery` | 431p / **14f** / 8s（121s） | 444p / **0f** / 9s（100s） |
  ⚠️ **R63 给该检查补了「无结论行」的证据兜底**：它原先对每个目录只 grep `^(FAILED|ERROR)` 与汇总行，
  而实测出现过「目录红了、却既无 FAILED 行也无汇总行」（进程被打断 / 输出里没有 pytest 结论行），
  此时原写法**一行都不打印**，末尾只剩一句「1/6 个目录有失败」—— 违反「红必须带证据」。
  现改为：没有汇总行时退回**原始输出尾部 20 行**，至少留下现场。
  **30 个失败逐条定性：25 条真修，5 条具名 skip**（跳过 ≠ 通过）。真修的部分：
  1. **`recovery/atomic.py::_chmod_open_file` 的能力探测是过期的（7 例）** —— 它只探 `os.fchmod` 是否存在，
     而 CPython **3.13 起 Windows 也有了 `os.fchmod`**（本机 3.14 实测 `hasattr` = True），于是那句
     「POSIX 加固是额外能力、不是可移植前置」的注释**变成了硬失败**：`fchmod(fd, 0o600)` 对
     **只读打开的 fd** 抛 `PermissionError [WinError 5]`，而每个调用点都是先 `O_RDONLY` 打开比对身份再加固
     → `AtomicStateUnknownError: workspace config backup could not be restricted to its owner`。
     实测 `os.chmod(0o600)` 在 NTFS 上**永远回报 `0o666`**（stat 只有只读位），所以「仅属主」在 Windows
     本来就不该由 mode 表达。修法：新增 `can_harden_posix_mode()`（`os.name != "nt" and callable(fchmod)`），
     `settings_transaction._restrict_existing_credential_to_owner` 也改用它 —— 那个 `can_harden_posix_mode`
     变量此前还会在 Windows 上**对只读 fd 调 `os.fsync`**（实测 `OSError [Errno 9]`）并断言 `0o600`。
  2. **`gateway/rpc_sandbox._path_list_start` 的符号链接环在 Windows 上换了错误类型（2 例）** ——
     POSIX 的 `pathlib` 抛 `RuntimeError("Symlink loop from …")`，Windows 走 `ntpath.realpath`，
     实测抛 `OSError [WinError 1921]`（`ERROR_CANT_RESOLVE_FILENAME`；缺文件仍是 `FileNotFoundError`，故可区分）。
     于是「工作区不可解析 → 回落主目录」的 `except (FileNotFoundError, NotADirectoryError, RuntimeError)`
     **在 Windows 上不生效**，而「显式请求的坏路径必须保持严格」也变成了另一个异常类。修法：新增
     `_resolve_strict()` 把 1921 归一成与 POSIX 同文案的 `RuntimeError`，两处调用点共用。
     ⚠️ 同一常量 `1921` 在 `sandbox/directory_listing.py` 早已被当作「未解析的符号链接目标」处理 —— 本仓的既有惯例。
  3. **六处静态源断言指向从未迁移的上游控制台目录 `opensquilla-webui/`（这 30 条里的 6 例）** —— 与 R58 同一根因、
     同一结论：`webui/` 就是那个 SPA 的迁移体，缺的只是路径。涉及
     `test_sandbox/test_frontend_sandbox_assets.py`（4 例）与 `test_sandbox/test_release_contract.py`（2 例）。
     同一次排查在门禁之外还修了两处同源路径（`test_skills_community_copy_contract.py` 转为全绿；
     `test_skills_third_party_notices.py` 顺带暴露真正的合规缺口：Vue 控制台的直接依赖 **`three`**
     没有出现在 `THIRD_PARTY_NOTICES.md` —— 已补一行 MIT 署名）。
  4. **子进程类用例 import 不到 `opensquilla`（6 例）** —— `pyproject.toml` 的 `pythonpath = ["src"]`
     只补**本解释器**的 `sys.path`，而恢复事务的契约用例要 spawn 新解释器
     （`subprocess.run([sys.executable, "-m", "opensquilla.cli.main", …])`），侧车按设计**从不安装**
     → 子进程一律 `ModuleNotFoundError: No module named 'opensquilla'`。更坏的是 Windows 的次生效应：
     父进程往**已经死掉**的子进程 stdin 写/flush 时报裸 `OSError [Errno 22] Invalid argument`，
     把「import 失败」伪装成「管道坏了」。修法：`tests/conftest.py` 把 `pyengine/src` 前置进 `PYTHONPATH`
     （子进程继承），实现「PACKAGED」语义的用例本来就会自己 `pop("PYTHONPATH")`，语义不受影响。实测
     `tests/unit` 761p/6s、`tests/test_gateway` 2929p/11s **不变**（无外溢）。
  5. **两例硬编码 `python3`（2 例）** —— 全新 Windows 只有 `python`，实测 `python3 -c "print(1)"` 是
     **exit 1 且 stderr 为空**。改用运行中的 `sys.executable`（**不加引号**：Windows 侧工具会把
     「含分隔符的 python 路径」重写成 `Invoke-OpenSquillaPythonProcess -FilePath '…'`，手写引号反而
     触发 PowerShell `Unexpected token`）。同模块里其余 `"python3 …"` 字面量是**只被解析、不被执行**的
     分析器输入，**故意保留**。
  6. **`test_flow.py` 的飞书依赖提示断言写死了发布版的形态（1 例）** —— 它断言输出里有
     `releases/download/` 与 `v0.5.2`，而源码树的 `__version__` 是哨兵 `0.0.0+unknown`
     → 产品**故意**走「不猜 wheel 地址、指向 latest release 页」那一支（该分支的 docstring 明写）。
     改为按构建类型断言两条互斥契约：发布版必须报**运行中版本**的 wheel 名（比写死 `0.5.2` 更强），
     哨兵版必须报 `<wheel-url>` + `releases/latest`。
  7. **`test_windows_native_move_refuses_real_cross_volume_move` 的 CI 判定过宽（1 例）** ——
     它用通用 `CI` 变量判「是不是 CI」，而**本机工具 shell 就设了 `CI=true`**（实测）→ 把一次合法的
     「缺两个合成卷」skip 变成硬失败。改用 `GITHUB_ACTIONS`（本仓 pyengine job 是 ubuntu，该用例在那里本就 skip；
     Windows runner 上仍 fail-closed）。
  5 条具名 skip：`test_file_policy` 那条把 `platform="linux"` 与**原生 Windows home 路径**混用
  （POSIX 图案保留反斜杠、宿主解析器却给出带盘符路径 → 永不匹配，与同文件既有 skip 同类）；
  `test_release_contract` 两条断言上游 Electron 运行时清单与上游打包校验器；`test_onboarding` 两条
  断言从未迁移的上游产品文档与 Electron 桌面壳。

<!-- source: 04-gotchas.md L303-309 -->
- **⏱️ `settings-modal.spec.ts` 有偶发**（R55 实测：同一批改动下，连续两次全量 `--e2e` 一次红一次绿；
  更早的 R53 两次都绿，故是低频偶发而非稳定红）：`rail switches sections…` 在 5s 内等不到
  `radiogroup 'Choose how models are used'`。**放大效应**：该文件是 `mode: 'serial'`，一例失败会让
  **后续 ~20 例全部 skip**（表现为「75 passed + 1 failed」而不是「94 passed + 1 failed」），闸门直接红。
  已记录，未定位到根因；下次复现时应查该面板的 `radiogroup` 是否被某个异步 profile 加载门控，
  而不是简单加超时（加超时只会把概率往后推）。

<!-- source: 04-gotchas.md L517-533 -->
- **🕳️ 一个整子项目可以既随仓库发布、又不被任何门禁跑、也不出现在主 README 里**（R28 实测）。
  `workbench/` 是**第五个入口**：Python 后端（engine · api · cli · llmlab · ttc · agentloop）+
  FastAPI 在 `:8011` 同源托管的 React SPA + 独立打包流水线，`git ls-files -co` 里 **76 个文件**会随提交落地。
  三条实测把它钉死：① `python -m pytest marguerite_workbench/tests` → **71 passed, exit 0**（2.3s，离线无需 key）；
  ② `workbench/packaging/check_version_sync.py` → **PASS**（backend/frontend/VERSION 三处都是 1.1.0）；
  ③ **`grep -c workbench scripts/verify.sh` = `0`** —— 即上面两条**从来没有被任何门禁跑过**，
  而 `workbench/README.md` 却把它写成「CI 门禁」。与 R24 的 pyengine 是**同一类缺陷**：
  一个对部分代码库沉默的绿徽章（当年的原话是「文档宣传了一个不存在的门禁」）。
  ⚠️ **三个容易误判的点**：① 它**不是** Rust 引擎的第五个前端 —— `marguerite_workbench` 在
  core/tui/webui/gui 里 **0 引用**（`core/src` 里那 27 处 `workbench` 命中是 **TUI 的 workbench 模块**，
  同名不同物；**求证时必须用 `marguerite_workbench` 这个包名，不能用 `workbench` 这个目录名**）；
  ② 它有**自己的版本线**（`workbench/VERSION` = **1.1.0**，与引擎的 **0.2.17** 相互独立，
  `check-version-sync.py` 那 9 处**不含它**），所以「版本号单一事实源」这句话**只对引擎那条线成立**；
  ③ 它的 `frontend/` **没有测试脚本**（只有 `dev/build/preview/typecheck`），所以这一层目前只能守后端 + 版本。
  已修：`verify.sh --workbench`（门禁第 21/22 项）纳入 `--all`，`workbench/README.md` 的声明改成事实，
  主 README 的 Layout 与 Status 补上它。

<!-- source: 04-gotchas.md L599-600 -->
- **系统代理劫持 loopback（测试隐雷）**：本机常开 Windows 系统代理（Clash 127.0.0.1:7890），reqwest 会把部分 127.0.0.1 请求也走代理——「关闭端口必被拒」等网络假设会失效（被代答 502，而 502 是可重试错误）。测试一律用「本地 mock 监听器回明确状态码」（400 不可重试 / 404 非可达），禁止用连接拒绝作为确定性失败源；单次 accept 的 mock 必须循环应答（对话流程含经验抽取等第 2 次请求，单发 mock 会让流程挂死）。公共基建见 `core/src/tests/mock_http.rs`（完整读请求后再应答，防分段读半截）。
  PowerShell 探测回环请用 `curl.exe --noproxy "*"`；本机 `Invoke-WebRequest` **没有** `-SkipHttpErrorCheck`（是 Windows PowerShell 5.1）。
<!-- source: 04-gotchas.md L667-676 -->
- **⚠️ `gateway::methods` 的桌宠往返用例曾偶发假失败（R18 已修）**：现象是整套**并行**跑时
  `local_hub_contract_tests::pet_trigger_pet_roundtrip_increments_affection` 断言
  「pet.status 应读到同一持久化好感度」失败（2535 passed / 1 failed），而 `--exact` 单独跑**必过**（0.00s）。
  根因是**共享可变状态**：该模块的 `ctx()` 原先用 `OnceLock<Mutex<PathBuf>>` 让**同进程所有用例共用同一个
  临时目录**（按 pid 命名），而每次 `ctx()` 都会先删掉目录里的 `pet_state.json`。于是「+1 之后重新读」
  那一步可能刚好被兄弟用例的删除插进来 → `load_store()` 回落到默认值 0 → 断言失败。
  修法：`ctx()` 改为按调用递增的**唯一**目录（`AtomicUsize` + pid），用例之间不再共享持久化状态。
  验证：修后连跑 3 次整套，**2536 passed / 0 failed**（3/3）。
  教训（与 `events/product.rs` 同类）：**任何「写文件再读回来」的用例都必须有自己的路径**；
  `set_config_dir_override` 是**线程局部**的，所以覆盖必须在每个用例线程内设置。
<!-- source: 04-gotchas.md L677-688 -->
- **🧾 单元测试曾把夹具事件写进用户的 `~/.marguerite/usage.db`（R64 定位并修；前端因此显示假指标）**：
  `usage::init()` 是**进程级** `OnceLock`（`LEDGER`），被 chat / engine / gateway / TUI 多处入口调用 ——
  只要同进程里有一个用例走到那些入口，台账就被点亮，之后**所有** `record()` 都写进**真实**用户库，
  包括 `record_is_noop_without_init` 这个本意是「未初始化就该 no-op」的夹具。
  真机库实测（2026-09-28）：`never-initialized-model` **567 行**、`session=''` 的空归属事件 **6930 行 / 680677 token**。
  而前端在**没有会话键**时仍拿空串去问 `usage.status`，网关按「一次合法过滤」处理 → 返回那一桶，
  于是聊天页脚注把网关级垃圾渲染成「本会话 token 680677 · 轮次 6930」（全新会话不可能有 6930 轮）。
  ✅ 修法：`ledger_path()` 在 `cfg(test)` 下落到 `%TEMP%\marguerite-usage-test-<pid>.db`（用户目录永不打开）；
  前端在 `sessionKey` 为空时**不查**该 RPC，且脚注只在**本会话真有用量**（或本轮实测到首 token）时出现。
  证据：全量核心单测 2784 passed / 0 failed 之后，真实库 **rows=9915 / max_id=9915 与跑前完全一致**，
  同时 `%TEMP%` 出现 `marguerite-usage-test-<pid>.db`；守卫 `ledger_path_is_never_the_real_user_database_under_test`
  在变异（路径改回真实目录）后精确报红。
<!-- source: 04-gotchas.md L775-775 -->
- **tokio::test TCP 端到端**：客户端必须用 `tokio::net::TcpStream`（异步），**绝不**用同步 `std::net::TcpStream`——后者阻塞 runtime worker，单核环境致 accept 饿死、连接超时（错误码 10060）。
<!-- source: 04-gotchas.md L777-777 -->
- **`std::thread::JoinHandle` 无 `join_timeout`**：有界网络探测用 `tokio::time::timeout` + `tokio::net::TcpStream::connect`，不要用 `std::thread::spawn().join_timeout()`（std 没有此方法）。
<!-- source: 04-gotchas.md L991-1000 -->
- **🧪 只设 `MARGUERITE_DATA_DIR` 的"隔离"探针仍会写真实 `~/.marguerite`**（2026-10-31 实测）。
  隔离位是**两个**且互不覆盖：`config_dir()` 认 `MARGUERITE_CONFIG_DIR`、`data_dir()` 认 `MARGUERITE_DATA_DIR`
  （`persistence/config.rs:654,699`；分工见 `persistence/safe_mode.rs:13-15`，Safe Mode 启动时两个都设）。
  `usage/mod.rs:989` 的 `usage.db` 属于 **config_dir** 侧，所以只带 `MARGUERITE_DATA_DIR` 起的网关，
  产线记录老老实实落在临时目录（`<data>/line/line-*.json`），**用量台账却写进了真实主目录**——
  实测 `~/.marguerite/usage.db` mtime 与那次跑同步变成 10-31 10:53，而探针目录里没有 `usage.db`。
  ⚠️ 手工探针/冒烟起网关**两个 env 都要带**（或走 `safe_mode`），否则就是「用用户真实数据做实验」；
  这与本节开头那条「Windows 上改 `HOME`/`USERPROFILE` 无效」是同一族缺陷：**隔离必须由被调用的解析函数承认，
  不是由调用方设了某个变量就算成立**。
<!-- 新增条目（2026-11-24）· 非原段搬运 -->
- **🧪 隔离是三处，不是两处：漏了 `OPENSQUILLA_STATE_DIR`，引擎启动预检仍会冷备真实 `~/.opensquilla/state`**
  （2026-11-24 实测，接上一条）。升级预检（`core/src/persistence/upgrade_guard.rs` 的 `python_state_root`）给
  Python 状态源定位的顺序是 `OPENSQUILLA_STATE_DIR` 下的 `state/` → `OPENSQUILLA_HOME/<profile>/state` →
  真实主目录下的 `.opensquilla/state`，三种都落在状态目录上；只带两个 `MARGUERITE_*_DIR` 属于「半隔离」，`main.rs` 启动时会打
  `[upgrade-guard] 警告：检测到半隔离环境`——**看到这行就该停手**。
  实测：用现成二进制在半隔离环境跑 `skills register-batch <目录>`（写命令，不在 `command_skips_preflight`
  名单里；`skills list` / `ranks` 在），一次就冷备了真实状态的 11 个 Python 文件（两个 agent 的 `memory.db`、
  `sessions.db`、审批队列、沙箱授予库等），并刷新两个记忆库 `-wal` / `-shm` 的时间戳。
  那次 `repair_attempted=false`，11 个文件与清单 `source_sha256` 逐一一致、内容未变——但清单自带的 `reason`
  写明外部持续写入时预检会**失败关闭**，没出事只说明当时真实侧车没在写。
  ⚠️ ① 手工起引擎或跑一次性检查，三个目录一起给，或直接用 Safe Mode（`--safe`，它跳过启动预检）；
  ② `gateway --port` 同样不跳过预检，`verify.sh` 的 e2e 启动行已补上第三个变量，取值与侧车 profile 主目录
  逐字相同（`<data_dir>/pyengine-home/default`）；对照读数——半隔离下跑写命令：告警 1 条、备份 Python 文件
  11 个；补上后起网关：告警 0 条、0 个，侧车状态仍落在 `<data_dir>/pyengine-home/default/state/`；
  ③ `OPENSQUILLA_STATE_DIR` 是侧车的**主目录**（状态在其下的 `state/`），与 `OPENSQUILLA_HOME` 同义、
  优先级更高：Python（`opensquilla.paths`）、沙箱标记查找与预检的定位现在都按这个语义，半隔离告警两个变量都认。
  设值时不要指向 `state/` 本身，否则侧车会在它下面再套一层 `state/`。

- **🧪 `run.cjs --self-test` 的 `spawnSync` 没有超时——一个子夹具挂死 = 整场自证无限静默阻塞**（2026-12-15 实测）。
  现场：superbrain 第 7 个变异 `pending-card` 的子进程与其 `chrome-headless-shell` 双双停在 CPU 0.3s、
  日志 23 分钟零增长；机器同时被另一条 lane 的 `cargo` 全量编译压满。`spawnSync` 默认无 `timeout`，
  父进程只会一直等，**既不红也不出结论**——这正是「门禁静默失败」形态：看日志尾部会误以为还在正常推进。
  ✅ 已修：`extensions/tests/run.cjs` 的 `runChild` 加 `CHILD_TIMEOUT_MS = 15min` + `killSignal: SIGKILL`，
  超时经 `res.error.code === 'ETIMEDOUT'` 识别，stderr 写明「子进程超时被杀，记为仪器错误而非断言结果」，
  正常模式落退出码 2（仪器错误）、自证模式落 `[FAIL]`——挂死从「无声」变「可见判红」。
  ⚠️ 判据：自证日志超过几分钟不增长时，先看子夹具进程与 headless-shell 的 CPU 增量，
  双零即挂死。**当晚复现规律**：cargo 全量编译压满机器期间，连续一批变异里 4 个中挂 2 个
  （`pending-card`、`error-levels`，均在浏览器已起、CDP 停摆处僵死，内存/磁盘均健康）；
  处置按代价升序——单挂杀子进程续跑，再挂即整体终止、等机器空闲后用带护栏的 `run.cjs` 全量重跑。
  🔁 补记（2026-12-16 凌晨，同坑再现并完成定性）：新一轮 `run.cjs --self-test` 里 superbrain
  正例与 `due-source` 又各被 15 分钟护栏杀一次，两次都与我并发跑的 `verify --server`（pytest 全量）
  同时段；杀掉负载后 `receipt-disk` 2.5 分钟正常跑完，上轮的挂死惯犯 `pending-card` 在无负载
  重跑时也 2.5 分钟通过（红恰等于 expectRed 7 条，无一漏红/误红）。定性落定：**负载诱发的 CDP 停摆**
  （浏览器已起、CDP 消息循环不推进），不是夹具逻辑缺陷——护栏的作用正是把这类环境性挂死从无声变可见判红。
  ⚠️ 处置纪律：跑 `run.cjs --self-test` 期间**不要并发 cargo / pytest 这类重负载**；被护栏杀的子夹具
  一律先等机器安静单独重跑定性，重跑仍挂才当夹具问题查（截至本次补记，被杀的 `due-source` 与
  superbrain 正例的安静重跑结论以当次 report 为准，未跑绿前不得声称「已全覆盖」）。

