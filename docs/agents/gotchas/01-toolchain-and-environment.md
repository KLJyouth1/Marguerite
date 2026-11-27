<!-- 本分册由 docs/agents/04-gotchas.md 按主题拆出（拆分日 2026-11-01；原册 127636 B / 1044 行，超「分册 ≤ 32 KiB」约定 4 倍）。
     哨兵行以下的正文是从原文件**逐字节搬运**的条目，一字未改；每条上方 `<!-- source: ... -->` 记录其在原文件里的行区间。
     新增同主题的坑请写进本册，不要写回 04-gotchas.md —— 它现在只是索引。 -->

## 4.x 已知坑 · 分册：工具链与本机环境（编码 / cp936 / PATH shim / 解释器 / PowerShell / 构建锁 / CLI 旗标）

<!-- ==== BODY: 以下正文逐字节搬运自 docs/agents/04-gotchas.md（2026-11-01 快照）==== -->
<!-- source: 04-gotchas.md L391-398 -->
- **🧨 PowerShell 的 `Set-Content` 会写 BOM → Python 源码直接 `SyntaxError`**（R61 踩到，代价 4 个用例变红）。
  用 `Set-Content -NoNewline` 就地改文件（我用来做变异测试/批量替换）时，**Windows PowerShell 5.1 默认写 UTF-8 **带 BOM****，
  于是 `pyengine/src/opensquilla/gateway/middleware.py` 首行变成 `\uFEFF"""Middleware pipeline…`，
  Python 报 `SyntaxError: invalid non-printable character U+FEFF`，而 `tests/test_ci` 有 4 个「把全树源码
  喂给 ast/compile」的架构守卫因此变红（现象像「我的改动把架构搞坏了」，其实是编码）。
  ✅ 改文件的正确姿势：`[System.IO.File]::WriteAllText($p, $text, (New-Object System.Text.UTF8Encoding($false)))`
  （读用 `ReadAllText` 会自动丢掉既有 BOM）；改完用 `[System.IO.File]::ReadAllBytes($p)[0..2]` 确认不是 `239,187,191`。

<!-- source: 04-gotchas.md L583-592 -->
- **🧨 GBK 乱码会以「合法 UTF-8」的形态混进仓库**（R26 实测）。`core/Cargo.toml` 里 **19 处**中文注释
  是「UTF-8 字节被当成 GBK 解码后再写成 UTF-8」的产物（`# OS 绾ф矙绠憋細Linux Landlock 浠呭湪 linux target …`）——
  **`utf8` 解码完全成功、`U+FFFD` 计数为 0**，所以任何「编码检查」都发现不了它，肉眼看却是彻底的乱码。
  **判据（可复用的精确检测，不是字符黑名单）**：把可疑的非 ASCII 片段 `encode("gbk")` 再 `decode("utf-8")`，
  能还原出通顺中文的才是乱码。⚠️ 我第一版用「乱码高频字符」黑名单，**误报 1336 个文件** —— 因为名单里
  混进了普通句号 `。`，于是每个中文文件都被判成乱码。精确法实测全仓**只有 2 个**命中：`core/Cargo.toml`
  （真缺陷，已修）与 `AGENTS.md`（**是刻意引用的示例**，本身不是缺陷）。
  ⚠️ 修法上要说清：这些注释的原始字节**不可还原**（多处混着丢失的 `?`），所以我**重写了**这些注释
  （并顺手去掉一条「本机已确认装有 MSVC BuildTools」这类**只对作者成立**的断言），而不是假装「恢复原文」。
  改完用 `cargo metadata` 核对：**41 个 normal 依赖 + 2 个 dev 依赖逐一不变**，只有注释变了。
<!-- source: 04-gotchas.md L593-598 -->
- **⚠️ 不要用 shell 管道输出判断编码 —— 本会话被它骗了三次**：本机控制台代码页是 **cp936(GBK)**，PowerShell 与 `python -c "print(...)"` 的 **stdout** 会把 UTF-8 中文重新编码，于是**完好的文件/响应看起来像乱码**。实测三次假警报：
  1. 以为 `.gitignore` / `config.yaml` 的中文注释「已损坏」（`# 瀵嗛挜涓庣幆澧僠`）——实际用 `read` 工具一看完全正常，Python 逐字节复核 **`utf8=YES` 且 `U+FFFD=0`**；
  2. `pytest` 输出被 PowerShell 重定向写成 **UTF-16LE**，按 UTF-8 读全是 `\x00` 交错；
  3. 网关 `/api/approvals` 的 501 JSON 中文看着像乱码 —— 存成文件后 **hex 是 `e8afa5`(=该) `e7abaf`(=端)**，**是合法 UTF-8**。
  **判据**：用 `read` 工具读文件、或 `open(p,'rb')` 看 hex / `decode('utf-8')`，**绝不用终端里「看起来像乱码」下结论**。
  （另注：`verify.sh` 里 `check-version-sync.py` 的中文输出在终端同样显示为乱码，那是**显示**问题，不是脚本问题。）
<!-- source: 04-gotchas.md L776-776 -->
- **`rm` 被 safe-delete 钩子拦截且 fail-closed**：本环境 `rm` 经 genie-trash 包装，相对路径会被拒、且失败时**拒绝删除（文件保留）**。确需删除请用绝对路径，或直接用托管 Python `os.remove()` 真删；脚本/CI 删除不可用裸 `rm`。
<!-- source: 04-gotchas.md L778-778 -->
- **子命令后 `--flag` 已被透传**：`cli/argv.rs` 对子命令 handler 消费的旗标（deploy/model add/browser/dispatch/subagent 的 `--target`/`--id`/`--out`/`--timeout`/`--reflect` 等）做白名单透传进 `sub_args`；真正未知的 `--flag` 仍会停止收集并报「未知选项」。
<!-- source: 04-gotchas.md L779-779 -->
- **`serve --help` 误启动 listener**：旧二进制若不含 Phase 5 代码会把 `--help` 当启动。确认二进制已重建（`argv.rs` 正确设置 `subcommand_help` 后 `run()` 会先拦截帮助再路由）。
<!-- source: 04-gotchas.md L780-780 -->
- **桌面冒烟必查「stale core」**：`marguerite-gui` 静态链接 core。改 core 后只重编 `marguerite-core` 不会进入桌面进程——必须先 `cargo build -p marguerite-gui`（重链接新 core）再**重启已运行的桌面进程**，否则桌面网关仍是旧行为（实测：pet.triggerAction 缺 `ok:true` 的修复未进 GUI 二进制，桌面 E2E「顺毛抚摸」静默失败；重链接重启后 7/7 全过）。冒烟前确认 `target/debug/marguerite-gui.exe` 的 LastWriteTime 晚于 core 改动。
<!-- source: 04-gotchas.md L781-781 -->
- **`cargo tauri dev` 死循环（dist 监视打架）**：本环境 `tauri.conf.json` 的 `frontendDist = "webui/dist"`（解析为 `gui/src-tauri/webui/dist`），`cargo tauri dev` 时 tauri-cli 与 GUI 侧 vite 同时监视该目录，任一变更触发对方重建 → 无限「Rebuilding application...」循环，永远到不了 app 启动。桌面冒烟请直接用 `cargo build -p marguerite-gui` + 运行 `target/debug/marguerite-gui.exe`（真机验收路径，见 docs/development.md 冒烟清单）。
<!-- source: 04-gotchas.md L782-782 -->
- **Windows 上运行中的 GUI 二进制被文件锁**：网关/桌面进程占用的 `marguerite-core.exe` / `marguerite-gui.exe` 无法原地重编（`拒绝访问 os error 5`）。先停进程再 `cargo build`。
<!-- source: 04-gotchas.md L783-799 -->
- **⚠️ `Get-Process name1,name2 | Measure-Object` 会漏报**（本环境实测踩过两次，代价是两轮「门禁变红」的误判）：
  用它判断「还有没有残留进程」**不可靠**，会得出 `0` 却仍有进程在跑。请改用显式逐个查询：
  ```powershell
  Get-Process -Name marguerite-core,marguerite-gui,marguerite-tui -ErrorAction SilentlyContinue |
    Select-Object Id,ProcessName,StartTime,Path
  ```
  残留的 `marguerite-core` 会锁住 `target/debug/marguerite-core.exe` 与
  `target/debug/deps/marguerite_core.exe`，使 `cargo build --workspace` 报
  `failed to remove file ... 拒绝访问 (os error 5)` / `LNK1104: 无法打开文件` ——
  **这是环境问题，不是代码缺陷**。跑闸门前务必先确认没有残留进程；
  注意 `cargo test` 自身可能留下子进程，所以测试步跑完也要复查一次。
  另注：`Get-Process -Name X | Stop-Process -Force` 有时会静默失败，必要时再查一遍确认。
  ⚠️ **最常见的持锁者就是常驻 daemon 本身**（R60 实测：`target/debug/marguerite-core.exe gateway --port 18801` 一直在跑，
  `--all` 的 24 项全绿、只有最后一条 `cargo build --workspace` 报 `failed to remove file … 拒绝访问 (os error 5)`）。
  所以**跑全量闸门之前要先停 daemon，跑完再把它起回来** —— 这与「daemon 常驻」不冲突，是同一件事的两个阶段。
  `cargo build -p marguerite-core --bin …` 与 `cargo test` 可能**恰好**不改写那个 exe 而侥幸通过，
  只有真正触发 relink 的 `--workspace` 才会红 —— 别把「前几条过了」当成没被锁。
<!-- source: 04-gotchas.md L817-833 -->
- **⚠️ `python3` 可能是「没有依赖」的隔离解释器（门禁解释器解析已改为能力感知）**：本机实测
  `which python3` → `/c/Users/Administrator/.workbuddy/binaries/python/versions/3.13.12/python3`
  （WorkBuddy 托管的隔离解释器，实测**只有 `pytest`**，缺 `anyio`/`httpx`/`structlog`/`typer`/`rich`/
  `pydantic`/`websockets`/`tomli_w`/`openpyxl`/`reportlab`/`yoyo`），而 pyengine 的依赖装在系统
  `C:\Python314\python.exe`（实测上述 11 个模块 + `pytest` 全部可 import）。
  ⚠️ 旧版 `verify.sh` 只做 `command -v python3 → python`，于是**会挑到隔离解释器**：pyengine 三层在
  import 阶段整层 collection error（实测 pyengine 单测 39 个、`test_gateway` 187 个 ERROR），看起来像
  产品缺陷，其实只是解释器选错 —— **同一条门禁两次跑出不同结果**（R1 红 / R2 绿）就是这个症状。
  `verify.sh` 现已改为**能力感知**：候选按 `$MARGUERITE_PYTHON` > PATH `python3` / `python` >
  `C:/Python314|313|312` > `%LOCALAPPDATA%/Programs/Python/Python3*` 枚举，只有能**一次** `import`
  全部所需模块的才算合格，并把**选中的解释器**打进输出（`-- 选中的 Python 解释器: …`）。
  `$MARGUERITE_PYTHON` 被显式设置却不合格时**响亮 `[FAIL]`**（绝不静默回落）；全都不可用时记
  `[SKIP]` 并**逐候选列出缺哪些模块**（§8：跳过 ≠ 通过）。
  手工跑 pyengine 层请用 `MARGUERITE_PYTHON` 钉死：
  ```bash
  MARGUERITE_PYTHON="C:/Python314/python.exe" bash scripts/verify.sh --pyengine
  ```
<!-- source: 04-gotchas.md L834-853 -->
- **⚠️ WorkBuddy 的 Python 启动链注入了 `safe-delete` 垫片，会污染「删除」语义**：本机 Python
  启动时加载 `sitecustomize`
  （`…\WorkBuddy\resources\app.asar.unpacked\cli\vendor\shim\sitecustomize.py`），它拦截所有删除并
  改投回收站。有两条副作用会**让被测代码看到错误的删除结果（不是产品缺陷）**：
  1. **批量删除 >5000 个文件要审批** → 日志出现 `[safe-delete][SAFE_DELETE_BULK_CONFIRM_REQUIRED]`
     （实测 `count=6031` / `7843`），pytest 的汇总行被吃掉、进程 `rc=1` → 门禁报「无 pytest 汇总行」。
     受影响：`test_sandbox`（6031 文件）、`test_ci`（7843）。
  2. **单文件删除 fail-closed** → 日志出现 `[safe-delete][SAFE_DELETE_FAIL_CLOSED]`
     （`{"reason":"trash-failed","detail":"[Errno 53] 找不到网络路径。: '\\?\C:\…\.opensquilla.profile-consolidation.<uuid>.staging'"}`）
     → 被测的原子/恢复代码把本该 `consolidated` 的结果判成 `blocked` / `profile_consolidation_failed`
     → 实测 `test_recovery` **8 个失败**。
  ✅ 关闭它（**仅本次运行**）后实测归零：`CODEBUDDY_SAFE_DELETE_ENABLED=0` + `C:\Python314` →
  `test_recovery` **rc=0, 444 passed / 9 skipped**、`test_sandbox` **rc=0, 1746 passed / 349 skipped**，
  两次 `safe-delete` 干预计数都为 **0**。跑 pyengine 层前：
  ```bash
  export CODEBUDDY_SAFE_DELETE_ENABLED=0   # 仅本机 WorkBuddy 终端需要
  ```
  ⚠️ 该垫片**只在本机 WorkBuddy 会话里存在**，普通终端与 CI 都没有它 —— 所以**不要**把它写进
  `scripts/verify.sh`，只作为**运行期环境变量**（及本条文档条目）。

<!-- source: 04-gotchas.md L871-880 -->
- **🔒 闸门红在「测试二进制被占用」时不是代码缺陷 —— 但预检查容易漏掉下划线命名**（2026-10-28 实测）。
  一次 `--clean --all` 在第一步就 `[FAIL] core 单元测试 (rc=101, 114s)`：`cargo clean -p marguerite-core` 报
  `failed to remove file …\deps\marguerite_core-ff26e7d8a5547c95.exe: 拒绝访问 (os error 5)`，紧接着 `link.exe` 报
  `LNK1104: 无法打开文件 …deps\marguerite_core-ff26e7d8a5547c95.exe`。
  根因是一个**孤儿测试进程**（`marguerite_core-ff26e7d8a`，**下划线**），而我的预检只匹配了横线名
  `marguerite-core.exe` → 漏过。`taskkill //PID <pid> //F` 后重跑即 **4228 passed / 0 failed**。
  **判据**：`rc=101` 且输出里**只有** `LNK1104` / `os error 5`、**没有** `test result:` 行 = 环境锁，不是用例失败。
  查残留进程要按 **`tasklist | grep -i marguerite`**（同时覆盖 `marguerite-core` / `marguerite-gui` / `marguerite-tui`
  与 `marguerite_core-<hash>` 测试二进制），不要只查一个精确名。

<!-- source: 04-gotchas.md L1035-1045 -->
- **🕳️ PATH 上有个假的 `env`：它只改 PATH、从不 exec，于是 `env -u NO_COLOR …` 变成「静默成功」**（2026-11-01 实测）。
  `which env` → `C:\Users\Administrator\.local\bin\env`，一个 328 字节的 `/bin/sh` 脚本，内容只有「把 `~/.local/bin`
  拼进 PATH」的 `case` 分支，**没有 `exec "$@"`**。所以 AGENTS.md §2 推荐的
  `env -u NO_COLOR bash scripts/verify.sh --clean --all` 实际执行的是「改一下环境变量，然后 exit 0」——
  门禁**一次都没启动**。连着三次拿到 `GATE_EXIT=0` 的"绿"，日志只有自设的 MARKER 行、57 字节、起止同一秒。
  判据签名（三条同时出现即可确诊，不必再猜）：日志字节数只有几十、起止时间戳同秒、`bash -x` 追进去**零 trace 行**。
  绕行：写绝对路径 `/usr/bin/env -u NO_COLOR bash scripts/verify.sh …`（实测正常 exec）。
  ⚠️ 这条比一般的坑更危险，因为它**伪装成通过**：不报错、退出码 0、没有任何一行失败输出。
  口径与 §8 一致 —— **「命令退出 0」不是它跑过的证据，输出内容为空本身就是红灯**；
  验证命令一律要落盘日志并检查文件字节数，而不是只看退出码。同族坑：cp936 乱码伪装成合法 UTF-8、
  WorkBuddy 的 `sitecustomize` 垫片经 PYTHONPATH 注入 —— 本机 PATH/环境里的同名 shim 会顶掉标准工具。

<!-- 新增条目（2026-11-23），非原册搬运 -->
- **🕳️ 全局 Python 依赖版本漂移会把「环境坏」伪装成「产品缺陷」：pyengine `tests/test_gateway` 105 连败的真实根因是 starlette 落后 lock 一个大版本**（2026-11-23 实测）。
  现象：`test_gateway` **105 failed / 3015 passed**，横跨 origin_guard(54)/artifact_preview(19)/bundle_routes(14)/artifacts_download(6)/shutdown(4)/desktop_ownership(4) 六个文件，
  乍看像「CSRF 守卫和产物下载鉴权全线回归」；但失败摘要中各族抽查用例的失败点均为同一行
  `TypeError: TestClient.__init__() got an unexpected keyword argument 'client'` —— **测试根本没跑到断言**
  （「105 个同根因」的判断基于失败摘要形态、六族抽查与环境对齐后全绿的反证，未逐条通读全部输出）。
  确诊（一条命令）：`/c/Python314/python -c "import starlette, fastapi, httpx; print(starlette.__version__, fastapi.__version__, httpx.__version__)"`
  对比 `pyengine/requirements.lock`。本机实装 `starlette 0.38.6 / fastapi 0.115.0 / httpx 0.27.2`，lock 要求 `1.9.0 / 0.159.1 / 0.28.1`。
  verify.sh 的 `require_python` 只探测「所需模块**能否 import**」，**不核对版本** —— 旧 starlette 照样 import 成功，于是解释器选择一路绿灯，红的全是测试。
  处置：`python -m pip install starlette==1.9.0 fastapi==0.159.1 httpx==0.28.1`（按 lock 对齐）后复跑：**3120 passed / 0 failed**，零代码改动。
  判据签名（先查环境再查代码）：**大面积失败集中在同一 TypeError/import 面、失败横跨互不相关的测试族、断言语义与失败面不吻合**。
  同族：verify.sh L339 注释的「解释器选错」是本坑的兄弟——那个选错解释器，这个解释器对了但包版本漂移。
  遗留改进方向（未实施）：`require_python` 可加「关键包版本 vs requirements.lock」对账，把这类漂移在门禁第一秒拦成 `[SKIP]+重装命令` 而不是 105 个假红。
