<!-- 本分册由 docs/agents/04-gotchas.md 按主题拆出（拆分日 2026-11-01；原册 127636 B / 1044 行，超「分册 ≤ 32 KiB」约定 4 倍）。
     哨兵行以下的正文是从原文件**逐字节搬运**的条目，一字未改；每条上方 `<!-- source: ... -->` 记录其在原文件里的行区间。
     新增同主题的坑请写进本册，不要写回 04-gotchas.md —— 它现在只是索引。 -->

## 4.x 已知坑 · 分册：发布物卫生与交付（本机路径 / 真密钥 / 凭据落盘 / 构建产物入库 / 未跟踪文件 / lockfile 与依赖审计）

<!-- ==== BODY: 以下正文逐字节搬运自 docs/agents/04-gotchas.md（2026-11-01 快照）==== -->
<!-- source: 04-gotchas.md L5-16 -->
- **🔐 未绑定项目时，默认工作区就是凭据目录 —— 所以凭据拦截只能按「文件名」判**（2026-10-28 B 线安全轮实测 + 已修）。
  `Workspace::resolve` 的回落顺序是「显式项目 > `Config::data_dir()`（`~/.marguerite`）> 进程 cwd」，而
  `gateway-token` / `credentials.json` / `vault.json` / `model.key` / `.env` 全都躺在 `~/.marguerite` 里 ——
  **默认工作区与凭据目录是同一个目录**，于是任何「越界才拒绝」的路径前缀判据在这里恒等于放行。
  而 `Preflight` 此前**只管写入**（`check_write_multi`），`read_file` 没有任何凭据黑名单，
  `grep`/`codebase_search` 的 `walk_files` 只跳过 `.git|target|node_modules|.versions|build`、**不过滤点文件** →
  一次 `read_file .env` 就把密钥读进模型上下文，再随下一次请求发往服务商（真实数据流，不是理论风险）。
  ✅ 已修：`security::scanner_l3::is_credential_file`（按基名判 `.env` 与五个引擎凭据文件；`.env.example|sample|template|dist` 除外）
  在 `check()` 里对 `OpKind::Read` 直接拒；引擎凭据文件的写/删/移也拒（`.env` **写入刻意放行** —— 脚手架场景需要）；
  `read_file` 走新增的 `Preflight::check_read_multi`，`grep`/`codebase_search` 逐文件跳过同一批。
  守卫 `guard_denies_credential_file_reads_and_searches`（真夹具 + 断言任何输出都不含密钥原文）。
  ⚠️ 新增读取类工具时**必须**复用 `is_credential_file`，否则就是同一条越权面的新入口。
<!-- source: 04-gotchas.md L17-21 -->
- **🔏 落盘 0600 统一走 `persistence::harden_private_file`（非 Unix 是 no-op，别指望 Windows）**（同日）。
  实测 `.env` / `gateway-token` / `credentials.json` 此前都是 `fs::write` 的默认 umask（多用户机器上可能 0644）；
  `byok::chmod_0600` 改为复用同一实现。⚠️ **`vault.json` 的派生密钥与 salt 同文件** —— 它的静态保护实际来自
  **文件权限**，口令不提供 at-rest 保护；这条是已知边界，不要写成「已加密所以安全」。Win32 的 `os.chmod` 只能表达
  只读位（实测 `0o600` 永远回报 `0o666`），所以 Windows 上这条防线是空的 —— 要写「仅属主」得走 ACL，未做。
<!-- source: 04-gotchas.md L399-429 -->
- **🔴 真钥匙进过仓库 —— 工作区已干净，但历史就是发布面**（R27 核实；这条**需要你动手**）。实测三段：
  1. **工作区干净**：对**将随提交落地**的 8977 个文件扫 `sk-…` 形态，命中的 92 个**全部自我标注是夹具**
     （`sk-FAKE…`、`sk-fake--fixture-…`、`sk-SEN71NEL-do-not-leak-…`）或 CSS 类名（`sk-` 也是本仓类名前缀，
     所以朴素正则 `sk-[A-Za-z0-9_-]{10,}` 会刷出几千条假阳性，必须收紧成「无 `-`/`_` 分隔的长串」）。
     被报告的 `sk-bfd…` 真钥匙在**工作区 0 命中** → **`git add -A` 不会把它带回来**。
  2. **它在历史里，但已不在 HEAD**（2026-10-28 复测，本条此前写的是「HEAD 里还有」）：
     `git grep -l 'sk-bfd' HEAD` 现在只剩 **`HEAD:AGENTS.md` 自己那句引用**（`sk-bfd` 后面一个字符都没有，不是完整钥匙）；
     `smoke_orchestrate.sh` 第 21 行在 HEAD 里已经是 `# Credentials are NEVER hardcoded here.`。
     移除发生在 **`95f1d3f`（2026-10-16 21:38）**，最后一个仍带着它的提交是 **`109db3c`（21:28）**；
     58 个提交里**仍有 31 个的树带着那把钥匙**（此前记的「29 个」是当时 HEAD 的口径），最早出自**首个提交** `9362b1f`。
  3. ⚠️ **结论不变：这不是工作区能修的问题**。钥匙已经在 31 个提交里出现过，**按已泄露处理，必须吊销**；
     然后再决定**重写历史**（`git filter-repo`）还是**接受披露**。重写历史是不可逆的破坏性操作，
     **没有明确指示我不会替你执行**。
  ✅ 本轮补上的是**防再犯**：`scripts/check-secrets.py` 成为门禁的常驻检查（`--fast` / `--core` / `--all` 三层都跑）。
  ⚠️ 但接线时**只接进了 `--fast` 与 `--core`，漏了 `--all`** —— 于是 `--all` 实际只跑 **17** 项，而文档写着 18。
  这不是靠读代码发现的，是靠新加的 `scripts/check-readme-claims.py`（它会读 `verify.sh` 的 `--all` 块来数）
  当场报出来的：**「文档里的闸门总数」与「脚本真正调度的检查数」必须相等**。
  它只扫 `git add -A` 集合（被忽略的草稿里有密钥不是发布风险），**放行可识别的占位符、其余一律 FAIL**。
  夹具因此必须**自我标注** —— 该规则当场抓到一例：`skills/codebuddy/capability-evolver/test/sanitize.test.js`
  里一个 `sk-proj-…` 值长得像真 OpenAI 项目键（同文件其它夹具都自带 `EXAMPLE`/`abcdef`/`123456`），已改为 `sk-proj-FAKE…`。
  ⚠️ 同一轮还发现：**这个守卫此前只在本机跑**。`ci.yml` 的 `docs` job 只跑 `check-doc-cli-drift.py`，
  所以（a）新密钥扫描在 PR 路径上缺席，（b）`check-version-sync.py` **从来没在 CI 里跑过** ——
  而 `README.md` 明写它「in CI」强制对齐版本号：**一句没有实现的宣传**。已在 `docs` job 补上这两条
  （都只需 `python3`，无需 setup-python；实测 `bash -n` 零语法错、YAML 5 个 job 解析正常、docs job 由 2 步变 6 步 ——
  后来又把 `check-doc-links.py` 与 `check-readme-claims.py` 一并接了进去）。
  ⚠️ 诚实边界：`actions/checkout` 之后 `git ls-files -co` 只剩已跟踪文件，**只扫得到提交树、扫不到历史** ——
  所以它挡的是「新泄漏」，**不会**发现 `smoke_orchestrate.sh` 历史里那把钥匙；那把只能靠吊销。
  另一处必须说清（2026-10-28 复测后**作废了旧写法**）：曾经这里是「当前 HEAD 第 21 行仍是那把真钥匙，
  所以这个新 CI 步骤在提交工作区之前必然红」。**HEAD 现在已不含它**（见上面第 2 条），所以 `docs` job 的
  密钥扫描不会因为这把钥匙变红 —— 历史里那 31 个提交它依然扫不到，**吊销仍然是唯一真正的修复**。

<!-- source: 04-gotchas.md L502-516 -->
- **🧹 机器状态残留有两种形态：目录和文件 —— R18 只堵了目录那种**（R28 实测）。
  R18 加的规则是 **`*.tmpdir/`**（目录形态），于是 R28 用「按文件名逐条扫 `git ls-files -co` 集合」时
  仍然抓到 **1 个会随提交发布的机器状态**：
  `workbench/frontend/_tmp_32456_50033095d6122e050fba89244b7152f9`（**0 字节**）——
  命名是 `_tmp_<pid>_<32位hex>`，是原子写在目标目录留下的中间文件：写成功会被 rename 掉，
  中断就永久留在那里。**判据**：`git check-ignore` 对**不存在**的路径可能不匹配，
  所以要先证明规则命中（`git check-ignore -v <真实文件>` = exit 0）、再确认它掉出 `git ls-files -co`、
  再删；并且**造一个同形态的合成文件再验一次**，否则你只是删了一个实例、没修掉那一类。
  已加 **`**/_tmp_[0-9]*_[0-9a-f][0-9a-f]*`**。修后实测：`git ls-files -co` 里**机器状态残留 = 0**
  （只剩 4 个**正当**的 `package-lock.json`），commit set 8979 → **8978**。
  ⚠️ 复扫口径：把 commit set 按可疑文件名形态分组（`.pytest_cache/`、`pytest-cache-files-*/`、`__pycache__/`、
  `*.py[co]`、`*.orig/.rej/.bak/.swp`、`.DS_Store`、`*.log`、`*.db`、`.vite/`、`*.tsbuildinfo`），
  并且**只算磁盘上真实存在的文件** —— commit set 里含 504 条「已跟踪但工作区已删」，
  它们提交后是删除，不是被发布的内容。

<!-- source: 04-gotchas.md L534-549 -->
- **🧹 「作者本机路径」会随代码一起发布 —— 而且没人会告诉你**（R25 实测）。用一条正则扫全部**将随提交落地**的
  `.rs/.py/.ts/.vue/.js/.mjs/.json/.toml/.yml/.yaml/.cmd/.sh`，一开始扫出 **30+ 个文件**带着
  `D:\Downloads\Marguerite`。绝大多数是**正当的测试夹具**（`/home/u/proj`、`C:\Windows` 给安全扫描器用），
  但确实混着真缺陷，挑出来这几个都是**用户可见**或**完全跑不起来**的：
  | 文件 | 问题 | 处理 |
  |---|---|---|
  | `webui/src/views/GraphView.vue` | 输入框 `placeholder` 直接写着作者的项目路径（**每个用户都看得到**） | 换成平台中立的 `/path/to/your/project` |
  | `scripts/mcp_btpanel_smoke.py`（**已跟踪**） | 硬编码 `d:/…/marguerite/btpanel-mcp` —— **本仓库里并不存在的嵌套路径**，外加 Windows 专有的 `py -3.14` | 默认改用**仓库内** `btpanel-mcp/`，`BTPANEL_MCP_PATH` 可覆盖，命令用 `sys.executable` |
  | `btpanel-mcp/README.md` | 安装/自测步骤让人 `cd d:\Downloads\…`（对所有人都错） | 改成仓库相对路径 |
  | `pyengine/.../bundled/{audit,explore}-third-party/*.sh` | 默认目录写死作者绝对路径；而 `third_party/` **被 gitignore、clone 里根本没有** | 默认 `./third_party` + 目录不存在时**明确报错退出 2** |
  | `smoke_orchestrate.sh` | 钉在 `D:/tp_build_fresh1/...` 与作者检出 | 全部改为从 `$0` 推导，环境变量可覆盖 |
  | `core/src/gateway/refactor_methods.py` | **Rust 源码树里唯一的 .py**，零引用的一次性脚本 | 移到 `scripts/dev/` 并去掉写死路径 |
  | `scripts/{audit_rpc_surface2.py,dev/audit_rpc_surface.py}` | `ROOT` 写死本机 | 改为从 `__file__` 推导 |
  **判据（可复用）**：把 `git ls-files -co --exclude-standard` 的结果按扩展名过滤后逐文件正则扫；
  ⚠️ **只扫将要落地的文件**（`-co` 集合），且**接受测试夹具**——否则会把 30 个正当夹具当成缺陷。
  收尾后只剩 `scripts/dev/` 里 2 个（该目录被 `scripts/README.md` 明确标注为「历史一次性诊断，不维护、不进门禁」）。
<!-- source: 04-gotchas.md L550-555 -->
- **⚠️ `git grep` 只搜「已跟踪」文件 —— 本仓库有约 1900 个未跟踪文件，所以它会静默漏掉真相**（R23 一次踩中两回）。
  实测：查 `modeHintBar` / `gotoTopbarBadge` 的消费者时，`git grep` 只返回 6 个 locale 文件，于是得出
  「这个键没有任何源码引用」甚至「提示条根本不渲染」的结论；**两条都是错的** —— 真正的消费者
  `webui/src/components/ModeHintBar.vue` **未被跟踪**，裸 `git grep` 看不见它，而截图里该提示条明明在渲染。
  **判据**：在本仓库问「谁引用了 X」必须用**文件系统级**搜索（`grep`/`rg` 工具，或 `git grep --untracked`），
  **不要用裸 `git grep`**。同族陷阱：`git ls-files <dir>` = 0 **不代表目录不存在**（可能只是未跟踪）。
<!-- source: 04-gotchas.md L610-635 -->
- **🔴 已跟踪状态（index/HEAD）严重落后于工作区 —— 这是当前头号发布阻塞**（R17 实测）：
  用户自 Round 10 起要求「不提交」，于是历次冲刺的成果**全部只存在于工作区**，`git status` 有 **1683** 条脏记录。
  用「忠实导出索引」的方式模拟了一次真实 clone（`git checkout-index -a -f --prefix=…`，导出 9015 个文件），
  一个新人 clone 下来会**完全拿不到**这些已完成的修复：
  | 检查项（在 clone 导出里 grep） | 结果 |
  |---|---|
  | core 的 `Build` 意图（R16） | **不存在** |
  | 网关 501（R13） | **不存在** |
  | webui 侧栏 floor（R16） | **不存在** |
  | `webui/src/stores/activeMode.ts` | **文件缺失** |
  | `pyengine` 的 pytest `pythonpath`（R14） | **不存在** |
  | `pyengine/tests/__init__.py`（R14） | **文件缺失** |
  | `scripts/check-version-sync.py` | **文件缺失** |
  | `docs/internal/README.md`（R14） | **文件缺失** |
  | `design/tokens.json`（tokens 门禁要读它） | **文件缺失** |
  | **整个 `.github/`（`git ls-files .github` = 0）** | **全部缺失 → 公开仓库上 GitHub 根本没有 CI** |
  | **根目录全套社区健康文件**：`LICENSE` / `CONTRIBUTING.md` / `SECURITY.md` / `CODE_OF_CONDUCT.md` / `README.zh-Hans.md` / `.gitattributes` | **全部 untracked** |
  ⚠️ 也就是说 objective 第 2 项（LICENSE、CI/CD、Release 流程、社区健康文件）**只存在于工作区，不在仓库里**：
  一个 clone 下来既没有 LICENSE，也没有 workflow，`design/tokens.json` 缺失还会让 tokens 门禁直接红。
  另外 `.gitattributes` 未跟踪意味着它的行尾归一化**从未生效**；一旦真的提交，Git 会对约 60 个文件
  做 CRLF→LF 归一化（`git status` 的 warning 已列出清单）——这是预期行为，但要心里有数。
  后果：`verify.sh --all` 在真 clone 上必然红（连 `check-version-sync.py` 都没有；`gui/package.json` 的已跟踪版本是 **0.1.0** 且**没有** `typecheck`/`lint`/`test:unit` 脚本 → `--gui` 四步会以 `Missing script` 直接失败）。
  **解除方法只有一条**：`git add -A`（**暂存不是提交**；`git reset` 可完全回退）。暂存之后再用同样的
  `checkout-index` 导出跑一遍门禁，objective 里的「新人 clone→跑起来」才第一次**可验证**。
  ⚠️ **不要只暂存一部分**（例如只 `git add gui`）：这会让索引内部自相矛盾（暂存的新 `gui/package.json`
  配着过期的 `core/Cargo.toml` 版本号），比「整体落后」更糟。
<!-- source: 04-gotchas.md L636-644 -->
- **构建快照目录绝不能入库**（R17 修复）：索引里曾躺着**三份过期的整包构建产物**，共 **594 个文件 /
  24 MB**（2026-08-11 快照）：`gui/src-tauri/webui/dist_old_202608110032`、`dist_old_202608110146`、
  `dist_opensquilla_upstream_202608110033`（含多份重复的 KaTeX 字体等二进制）。
  它们在工作区里**早已被删除**，只在索引里残存。根因是 `.gitignore` 只写了 `gui/src-tauri/webui/dist`，
  匹配不到 `dist_old_*` / `dist_opensquilla_upstream_*`。已改为 **`gui/src-tauri/webui/dist*/`** 并用
  `git rm -r --cached` 移出索引（`--cached` **不删磁盘文件**；实测 `gui/src-tauri/webui` 前后都是
  285 文件 / 24.13 MB，那 285 个是当前构建产物 `dist/`）。
  ⚠️ 判据小坑：`git check-ignore -v <目录>` 对**磁盘上不存在**的目录可能不返回匹配（git 无法确认它是目录），
  要测就测目录**里面**的文件路径。
<!-- source: 04-gotchas.md L645-666 -->
- **`git add -A` 之前必须先把机器状态挡掉**（R18 审计 + 修复）。审计方法是
  `git status --porcelain -z -uall`（**必须 `-z`**：非 ASCII 路径经 PowerShell 管道会被 C-quote 成
  `"\345\274\225.md"` 之类，`Test-Path` 直接报 Illegal characters）。审计发现 **597 个未跟踪文件里有 41 个
  是机器状态，会被一并提交**，已补 4 处规则 + 1 处 untrack：
  1. **`*.tmpdir/`** —— 原有的 `**/.dsh-*.tmpdir` **匹配不到真实命名**：实测残留是
     `.<文件名>.<pid>.<uuid>.tmpdir/`（如 `core/src/kb/.project_graph.rs.30984.<uuid>.tmpdir/`），
     `git check-ignore` 返回 **exit 1**，于是 9 个残留长期是「未跟踪且未忽略」。
  2. **`*.db` / `*.sqlite` / `*.sqlite3`** —— 运行期桥接库（`workbench/**/core_bridge.db` 等）。
     索引里原本有 **0 个** `*.db`，所以整类忽略不会误伤已跟踪文件。
  3. **`/scripts/qa/`、`/scripts/launch/`** —— 一次性 QA 探针（25 个 + 截图 + 结果 JSON）与中文名个人启动器；
     `scripts/README.md` 早已声明它们不属于仓库，这里只是把该声明落实成规则。
  4. **被跟踪的运行期日志 `core/.marguerite/security-audit/skill_block.jsonl`**（51 KB）：
     `core/src/security/skill_scan.rs::log_skill_block` 是「尽力而为地追加一行 JSON」，
     **每跑一次测试就追加一行**，于是仓库每次测试后都变脏。代码里没有任何地方读取它 →
     `git rm --cached` 移出索引（文件保留在磁盘）。同时把 `/.marguerite/` 改成 **`**/.marguerite/`**：
     原规则锚定仓库根，**漏掉了 `core/.marguerite/` 这份嵌套的**。
  修后：未跟踪 597 → **556**，且**机器状态残留为 0**；所有正当源码（`LICENSE`、`.github/**`、
     `gui/src/**`、`pyengine/tests/__init__.py`、`design/tokens.json`、`workbench/**` 等）仍在 add 集合里。
  **对账口径**（`-z -uall`）：1942 条 = `??` 556 + ` M` 266 + ` D` 504 + `D ` 594（本轮暂存的产物删除）
    + `R ` 9（R14 的 `git mv`）；`git diff --name-only` 的 772 = 504 + 266 + 2，与 porcelain 完全一致。
  ⚠️ 解析 `-z` 输出时注意：**重命名条目会多带一个 NUL 字段（原路径）**，naive `split('\0')` 会把它当成
  新条目，表现为 `sc` / `PH` / `Se` 这类不存在的 XY 码（分别是 `scripts/`、`PHASE_`、`Security_Audit_` 的头两字符）。
<!-- source: 04-gotchas.md L721-740 -->
- **🔑 「全新 clone 能不能跑」要用「提交集快照」验证，而不是等用户提交**（R19 方法，可复用）：
  `git ls-files -co --exclude-standard -z` 就是 `git add -A` 会暂存的集合（已跟踪 + 未跟踪但未被忽略）。
  把它**拷到一个临时目录**（NUL 分隔读取，否则非 ASCII 路径会被 PowerShell 破坏），就得到「提交后的 clone 长什么样」，
  **完全不需要碰索引**。然后在那个目录里 `npm ci` + 跑 `verify.sh --webui --gui --pyengine`。
  本轮实测：`D:\commit-sim` = **8472 个文件 / 105.7 MB**，58 项门禁必需输入**全部存在**、17 个顶层目录计数**逐一相符**。
  这个方法一次就找出两个**本机门禁永远看不见**的真实缺陷（见下面两条）——因为本机 `node_modules` 早已装好，
  「能不能从干净状态装起来」从来没被验证过。
  ⚠️ 一个自检陷阱：`commit-set` 计数**包含**已跟踪但工作区已删除的文件（它们会作为删除提交），
  比对目录计数时必须只算磁盘上真实存在的文件，否则每个目录都会「少」掉自己的删除数（本轮差点误判成 4 处不一致）。
  **R25 复测 + 加强（这是 objective 第 4 项「clone→跑起来」的当前证据）**：
  | 量 | 实测值 |
  |---|---|
  | 索引（今天 clone 到的） | **8417** 个文件 |
  | `git add -A` 会写入的条目 | **8973**（其中 **504** 是「已跟踪但工作区已删」，提交后是**删除**） |
  | 提交后真正落地的文件 | **8469** |
  | 索引里的 `.rs` | **312** / 工作区 **443** —— 即今天的 clone **落后 131 个 Rust 源文件** |
  三条结论（都是本轮实测，不是推断）：
  1. **索引的模块图是闭合的**：把索引 `git checkout-index -a -f --prefix=…` 导出后逐文件解析 `mod X;`（含 `#[path]`、并**必须跟踪 inline `mod tests { … }` 的嵌套**），**0 个无法解析**。所以今天的 clone 是**陈旧**，不是**编译坏了**。
  2. **提交集与「能编译的工作区」源码完全一致**：`core` 438 / `tui` 1 / `gui/src-tauri` 3 个工作区 `.rs` 与提交集**逐一相等**；9 个 `include_str!`/`include_bytes!` 目标全部存在且在提交集内；17 项编译/发布必需件（含 `Cargo.lock`、`rust-toolchain.toml`、`build.rs`、两个 lockfile、`LICENSE`、`.gitattributes`、**两个 workflow**）**全部在提交集内**。→ 门禁那 2538 个通过的测试跑的就是这同一批源码，所以「提交后能编译」有据可依，无需再付一次 20 分钟的全新构建。
  3. ⚠️ **解析 `mod` 时不要相信「按文件目录解析」的朴素实现** —— 本轮我的第一版脚本就是这么写的，于是把 `core/src/lib.rs` 里 `#[cfg(test)] pub mod tests { pub mod mock_http; }` 判成「缺 `core/src/mock_http.rs`」，得出**「今天的 clone 编译不了」的错误结论**。真实文件在 `core/src/tests/mock_http.rs`（inline 模块改变了基准目录）。**是打开源码核对才发现的**；同理，统计大括号前必须先剥掉注释与字符串字面量（`format!("{}")` 之类会把深度算歪）。
<!-- source: 04-gotchas.md L741-749 -->
- **`gui/package-lock.json` 曾与 `package.json` 严重脱节**（R19 修复，且是**门禁盲区**）：
  实测 `npm ci` 在 `gui/` 直接失败 —— `lock file's @eslint/js@10.0.1 does not satisfy @eslint/js@9.39.5`、
  `Missing: eslint@9.39.5 from lock file`…… 共 **85 条 Missing**，整棵 eslint 依赖树都不在 lockfile 里。
  **为什么长期没人发现**：`verify.sh` 的 lockfile 自洽检查**只覆盖 webui**（`cd webui && npm run deps:lockfile-sync`），
  `--gui` 那一层根本没有对应检查；而本机 `gui/node_modules` 是早就装好的，四项 gui 检查因此**从不触发 `npm ci`** ——
  于是**本机全绿、全新 clone 上四项 gui 检查连启动都做不到**（`tsc is not recognized`）。
  修法：`npm install --package-lock-only` 重建 lockfile（221 → 306 个 packages），给 `gui/package.json` 补
  `deps:lockfile-sync` 脚本，并在 `verify.sh` 里把该检查**拆成 webui/gui 两个独立项**（`--all` 16 → **17 项**；R27 加入密钥扫描、文档链接校验、README 事实校验后为 **20 项**；R28 加入 workbench 两项后为 **22 项**）。
  已验证负向：往 `gui/package.json` 注入 `left-pad` → 新检查 **FAIL**、闸门 exit 1。
<!-- source: 04-gotchas.md L750-756 -->
- **`axe-core` 被 import 但从未声明**（R19 修复，同一类盲区）：`gui/src/__tests__/a11y.axe.test.tsx` 用了
  `axe-core`，而 `gui/package.json` 里没有它 —— 本机因为 `node_modules` 里残留着 4.13.0 所以 typecheck 过，
  全新 clone 上则 `error TS2307: Cannot find module 'axe-core'`。已补为 devDependency `^4.13.0`。
  **系统性排查手段**（值得固化成脚本）：扫 `src/**` 里所有裸模块说明符，与 `package.json` 的
  `dependencies/devDependencies/peer/optional` 求差集。实测结果：**gui 1 个（axe-core）、webui 0 个**。
  ⚠️ 扫描器必须把 `@/xxx` 这类 **tsconfig/vite 路径别名**排除，否则 webui 会报出 15 个假 "undeclared"
  （`@/components`、`@/stores`… 全是别名）。
<!-- source: 04-gotchas.md L800-813 -->
- **依赖安全审计 + lockfile 自洽（两条新增本地门禁）**：`webui/package.json` 新增两个脚本，
  已接入 `verify.sh` 的 `--webui` / `--gui` 与 `--all`（`--all` 现为 **22 项**检查）：
  - `security:audit`（`npm audit --audit-level=moderate`）—— console 会渲染模型输出，所以消毒器
    （`dompurify`）与 id 生成器（`nanoid`）的公告属**真实产品风险**。本仓库此前**没有任何审计步骤**，
    因此静态携带 4 条公告无人可见（3 moderate + 1 high：`dompurify` XSS、`nanoid` 死循环、
    `vitest`/`@vitest/mocker` 路径穿越）。已 `npm audit fix` 清零，并实测 `npm ci` 与全量套件
    在升级后的版本上仍全绿。
  - `deps:lockfile-sync`（`npm ci --dry-run`）—— `npm ci` 要求 `package.json` 与 lockfile 完全自洽，
    否则 **CI 第一步就报错**（`can only install packages when … in sync` / `Missing: <pkg>@<ver> from lock file`）。
    **`npm audit` 看不见这类漂移**（它审的是 lockfile 解析出的依赖树，不是「声明 vs lock 是否一致」），
    所以两者互补、都要跑。实测负向验证：声明 `left-pad` 但不进 lockfile 时，audit PASS 而 lockfile-sync FAIL，
    闸门整体 exit 1。
  ⚠️ **`gui/` 仍有 4 条公告未处理**：修它们需要 `npm audit fix --force`（会把 `vite` 升到 8.3.0，属破坏性变更），
  而 `gui/` 的 React 前端**在产品界面中不可达**（见 §1），故未强行升级 —— 这条待「接线或移除 `gui/src`」的决策一并处理。
<!-- source: 04-gotchas.md L814-816 -->
- **npm lockfile 的版本号一致性**：`npm ci` 会校验 lockfile 与 `package.json` 是否自洽。
  本仓库实测出现过「`node_modules` 与实际 lockfile 不一致」（安装的 `dompurify 3.4.12` vs lockfile 声明 `3.4.15`），
  所以**新增或升级依赖后请跑一次 `npm ci` 而不是只 `npm install`**，两者对 lockfile 的处理不同。
<!-- source: 04-gotchas.md L945-954 -->
- **🌐 `webui 依赖审计` 会在门禁中途因为网络不可用而假红，且报错只有一行 `undefined`**（2026-10-30 闸门实测）。
  `verify.sh` 的 `check_dependency_audit` 走 `npm run --silent security:audit` → `npm audit --audit-level=moderate`，
  而 `npm audit` **必须**访问 registry 的 audit 端点：离线时它不是"跳过"而是 rc=1，且 `--silent` 把真实错误吞掉，
  stdout 只剩一行 `undefined` —— 看起来像"有漏洞但没打印出来"，很容易被误读成漏洞回归。
  ⚠️ 它还有两个**故意**的 SKIP 分支（`npm` 不可用 / `node_modules` 不存在），所以 `[SKIP]` 与 `[FAIL]` 谁都不能当通过，
  但含义完全不同：SKIP 是"没装依赖"，FAIL+`undefined` 大概率是"装了的但打不到 registry"。
  ✅ 判别法（12 秒，不碰 cargo）：单独 `cd webui && npm audit --audit-level=moderate` 再跑一次；
  rc=0 且 `found 0 vulnerabilities` ⇒ 门禁那次是环境抖动，重跑门禁即可；仍 rc=1 ⇒ 真实公告，按 §8 铁律先修再声称通过。
  实测：`all-2026-10-30-r3.log` 汇总 25 通过 / 1 失败就是这一条，单独重跑 rc=0。
- **发布包包含哪些目录必须每次重新实测，不得沿用旧结论**（2026-11-09 记忆瘦身删掉的「发布包只含 `webui/dist` + `pyengine`、不含 `docs/`」即属这类快照）。
  当前已知的复制清单在 `scripts/package_app.cmd` 与 `gui/src-tauri/tauri.conf.json` 的 `bundle.resources`，但这两处会被改动；
  每次打包前重新核对这两处并实际解包确认目录树，实测结果才可写进交付说明。

