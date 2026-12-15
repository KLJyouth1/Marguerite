# DSH 4568 实例只读追溯报告（安装 · 设计 · 错误 · 能力矩阵 · 对 Marguerite 的落地建议）

- 追溯对象：本机灰度实例 `http://127.0.0.1:4568`（`E:\DeepSeek\dsh-canary` + 独立 `DSH_HOME`）
- 追溯方式：**只读**。入口脚本、安装目录、profile、插件包源码、CSS/TSX、日志、运行时 HTTP `GET`、截图；
  未修改 `E:\DeepSeek` 与 `D:\Downloads\Marguerite` 任何文件，唯一写入是本报告。
- 采样时间：2026-12-05（本机时间；下文所有读数的采集窗口为同日 08:55–09:10）
- 证据等级标记：
  - **[实测]** 本次运行命令的原始输出（命令见 §6）
  - **[源码]** 安装目录内的配置/源码/样式文件
  - **[前序]** `E:\DeepSeek` 下既有报告或交接文档的结论（**本次未复跑**，仅作参照）
  - **[未验证]** 无法在只读约束下证明

---

## 0. 结论摘要

1. **同一个 npm 版本线内的小版本灰度为 0.2.2-rc.5**：`@deepseek-ai/dsh@0.2.2-rc.5` + 42 个 bundle 层（12 官方 + 30 第三方），
   `dump-config` 实测 **255 条顶层条目、253 个唯一 id**（`worktree` / `tool-worktree` 各重复一次）。
2. **启动链路是"脚本即编排"**：`启动-DSH-灰度版-4568.bat`（GBK/CRLF，4870 B）先做 `node`/版本/profile/端口/孤儿锁五项预检，
   再 `CD /D E:\DeepSeek` 并执行 `node <bin> web --port 4568 --host 127.0.0.1`；token 只在控制台打印一次，**不落盘**。
3. **运行时比配置看起来更重**：PID 2584 之外还有 ArtCraft preview（`:4177`）、REA MCP 6.9.0（PID 15052，独立 Node 22.23.4）、
   多个 PTC runtime 子进程；并且**工具目录膨胀到 463 条**，其中 REA 独占 255 条（55%）、ArtCraft 14 包 122 条。
4. **设计体系是这次追溯里最值得抄的部分**：静态色板 → alias → 语义 token 三层，`--dsw-*` 前缀，
   0.5 px 发丝线、双层柔光 elevation、`superellipse(1.5)` 平滑圆角、三档可调字号字体、`blur(40px) saturate(150%)` 菜单材质、
   17 个 keyframes 的动效语汇——**但全站 0 处 `prefers-reduced-motion`**（可访问性缺口，也是我们不要照抄的地方）。
5. **错误面集中在四处**：YAML `!!js` 标签告警 2928 行噪声、REA 桥的 npx/ENOENT 与重复启动、
   Web 端 `/api/remote.mux` WebSocket 握手失败导致 UI 长期显示"重新连接中…"、以及"整段覆盖官方预设"这种装配方式带来的升级脆性。
6. **对 Marguerite 的最高 ROI 不是"再抄一个控制台"，而是三件低成本、可验证的事**：
   ① 设计 token 三层 + 字号三档；② 连接态/断线重连胶囊 + 状态点动效；③ 空态品牌主视觉与 composer 结构。
   插件清单模型与会话投影迁移是第二梯队（需后端配合）；**不建议**照抄 463 条工具平铺、`!!js` 内联装配与 `danger-full-access` 默认档。

---

## 1. 安装事实

### 1.1 入口脚本逐项事实

文件：`E:\DeepSeek\启动-DSH-灰度版-4568.bat`（4870 B，mtime 2026-12-05 05:19:33）**[实测]**。
读取时触发一个真实细节：`read` 工具直接报 `invalid UTF-8 text`——**该 .bat 是 GBK(cp936)+CRLF**，
必须用 `[System.Text.Encoding]::GetEncoding(936)` 读；这与 `E:\DeepSeek\灰度版迁移交接说明.md` 记录的编码约定一致 **[前序]**。

| 脚本项 | 实际值 | 说明 |
|---|---|---|
| `CANARY_ROOT` | `E:\DeepSeek\dsh-canary` | 独立安装根 |
| `DSH_HOME` | `%CANARY_ROOT%\dsh-home` | 与 4567 主环境隔离 |
| `CANARY_BIN` | `...\node_modules\@deepseek-ai\dsh\lib\bin.js` | 直接调 CLI 的 bin，不经 `dsh` shim |
| `PROFILE_DIR` | `%DSH_HOME%\profiles\web` | 只做 `package.json` 与三个插件目录存在性预检 |
| `WORKDIR` | `E:\DeepSeek` | 启动前 `CD /D`，失败则中止 |
| `PORT` / `HOST` | `4568` / `127.0.0.1` | 回环绑定 |
| 启动命令 | `node "<bin>" web --port 4568 --host 127.0.0.1` | **无** `--no-open`（会自动拉起浏览器）、**无** token 参数 |
| 退出处理 | `SET EXIT_CODE=%ERRORLEVEL%` → `PAUSE` | 窗口不会一闪而过 |
| 纪律 | 端口占用**只报告 PID，绝不 kill** | 与"不杀用户进程"的约定一致 |

预检 5 步：`WHERE node` → `node --version`（读 `dsh --version` 得 `0.2.2-rc.5`）→ profile `package.json` 存在 →
`dsh-rea` / `dsh-artcraft-plugin-gridcraft` / `dsh-workbuddy-connect` / `crafts\bin\*-cli.exe` 存在性 → 端口 `netstat` 检查 →
`node E:\DeepSeek\dsh-locks.js clean "%DSH_HOME%"`（**孤儿写锁自愈在脚本侧，DSH 自身不自愈**）。

> ⚠️ 脚本头注释与实际不符 **[实测]**：注释写 `bundles: base + web-app + agent-team + workbuddy + rea + artcraft`，
> 而 `profiles/web/package.json` 实际是 **42 个 bundle**，且**没有** `agent-team` bundle（agent-team 能力来自官方 base 内的
> `dsh-agent-team` / `dsh-tool-agent-team` 条目）。这是"注释当文档"的典型漂移。

### 1.2 环境变量与凭据

- 脚本内 `SET` 的 7 个变量即全部启动环境；**没有** `NODE_OPTIONS`、没有代理变量。
- `dsh-home\.env`（836 B）**[实测]** 只有一个键：`WORKBUDDY_ELECTRON_BIN`；文件注释声明由 `dsh-app-boot` 在挂载插件前
  materialize 到 `process.env`，优先级 **进程环境 > 项目 .env > 本文件**。
- `dsh-home\.credentials.yaml`（441 B）**[实测]**：`records.client-connection/browser-session` 存 `secret`；
  `refs` 只有 4 个**键名**（`SLO_API_KEY` / `VENT_API_KEY` / `MILIONSEEK_API_KEY` / `AGNES_API_KEY`），本报告不记录任何值。
- 结论：**凭据分散在三处**（`.env`、`.credentials.yaml`、`cordis.patch.yml` 的 `apiKeyEnv` 引用），无单一密钥清单可审计。

### 1.3 版本与构建溯源

| 事实 | 值 | 证据 |
|---|---|---|
| 内核版本 | `0.2.2-rc.5` | `node bin.js --version` → `0.2.2-rc.5` **[实测]** |
| 安装声明 | `"@deepseek-ai/dsh": "0.2.2-rc.5"`（精确） | `dsh-canary/package.json`（65 B）**[实测]** |
| 依赖解析 | `https://registry.npmmirror.com/@deepseek-ai/dsh/-/dsh-0.2.2-rc.5.tgz` | `package-lock.json:529-532` **[实测]** |
| 完整性 | `sha512-cNbp12tLYLUTXaVli7zwwMjzmmEVCD1PRldg4oKtXM4+lFYckcaliMS2PU/FoThB4iAN/fKOSID0nrtRZU4Gjw==` | 同上 **[实测]** |
| commit / 构建时间 | **无字段可用** | npm 发布包不带 git 元数据；`lib/*.js` mtime（12-05 05:05:15–05:06:14）是**安装时间**，不是构建时间；**标 [未验证]** |
| 升级前版本 | `0.2.1-rc.5` | `dsh-upgrade-backup-20261205/package.json` + `package.json.bak-20261111` **[实测]** |
| 上一次升级 | 2026-12-05 05:10 前后（`node_modules` 全量 mtime 12-05 05:05–05:06） | **[实测]** mtime；过程细节 **[前序]** |
| 运行时 | Node `v24.11.1`（engines `>=24.9.0` ✅）、npm `11.7.0`、Windows `10.0.22631` | **[实测]** |
| 磁盘占用 | `dsh-canary` 120,599 文件 / **2.61 GB**；`dsh-home\crafts\bin` 14 个 exe / **1,166 MB** | **[实测]** |

> 追溯口径说明：**"版本"能证到"哪个 npm tarball"，证不到"哪个 commit"。** 要 commit 只能回到
> `github.com/deepseek-ai/deepseek-harness` 按版本 tag 对账，本机无该仓库副本 **[未验证]**。

### 1.4 运行时进程与端口

`Get-NetTCPConnection -LocalPort 4568`：`127.0.0.1:4568 LISTENING, PID 2584` **[实测]**；
PID 2584 命令行 `node "E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh\lib\bin.js" web --port 4568 --host 127.0.0.1`，
创建时间 2026-12-05 08:11:25 **[实测]**。

进程树（同实例）**[实测]**：

| 子进程 | 作用 | 端口 |
|---|---|---|
| `dsh-artcraft-preview-panel\server\server.mjs --port 4177 --dir ...\artcraft\preview` | ArtCraft 预览面板静态服务 | 4177 |
| `~/.rea/dsh/node/node.exe ~/.rea/dsh/agents/6.9.0/.../rea.mjs mcp`（PID 15052） | REA MCP 桥（独立 Node 22.23.4） | stdio |
| `dsh-ptc-runtime-node\lib\process.js 134217728` ×N | PTC（程序化工具调用）沙箱运行时，`--max-old-space-size=512` | — |
| `dsh-subprocess-local\lib\runner.js -- pwsh ...` | 每次 pwsh/run_code 的工具子进程 | — |

> **易误判点**：Win32_Process 里还有 `chrome-devtools-mcp`、`@playwright/mcp`、`@cnbcool/mcp-server`、`jianying-mcp`、
> `@negokaz/excel-mcp-server`——它们的父路径是 `...\Doubao\User Data\sandbox_runtime`，**属于豆包沙箱，不属于 DSH**。
> DSH 侧 MCP **只有 `rea` 一个**（`rea-linux` 为 `disabled: true`）。

### 1.5 Profile 组成

路径 `E:\DeepSeek\dsh-canary\dsh-home\profiles\web\` **[实测]**：

| 文件 | 大小 | 作用 |
|---|---|---|
| `package.json` | 3,096 B | `dsh-profile-web`；30 个直接依赖；`dsh.profile.bundles` **42** 条；`patchReload: "live"` |
| `cordis.yml` | 223 B | **空数组**（`[]`）——组合树由 bundles + patch 生成，不是手写树 |
| `cordis.patch.yml` | 35,426 B | 用户补丁层：模型提供方、权限预设、persona 契约、MCP、插件配置 |
| `compatibility.json` | 78 B | 精确版本豁免：`dsh-workbuddy-connect@0.7.9` → `["0.2.1-rc.5","0.2.2-rc.5"]` |
| `pnpm-lock.yaml` | 58,958 B | 第三方依赖锁定（含 `dsh-rea` 到 commit `f0af7f9b…`） |
| `node_modules` / `.plugin-manager/logs` / `stardustlc-plugin-update-cache.json` | — | 依赖、插件管理日志、更新检查缓存 |

组合树实测：**255 条顶层 `- id:`，唯一 253**（`worktree`、`tool-worktree` 各 2 次：来自
`dsh-experimental-tool-worktree` 与 `dsh-experimental-forge-bundle` 两层）**[实测]**。
> 与既有文档的 `249 entries` **[前序]** 差 6 条——口径不同（对方在 preset 重建前后各测一次）。**报告数字必须带采集时间与命令**，这正是本次教训之一。

关键运行时配置 **[源码 `cordis.patch.yml`]**：
- **权限**：`defaultPreset: danger-full-access`（`sandbox: danger-full-access` + `approval: never`）。
  这直接解释本会话"审批提示被自动拒绝"的行为——不是缺陷，是预设。
- **模型提供方**（`llm-pi-ai`）：`slo`(Trae, `http://127.0.0.1:8092/v1`)、`vent`(`api.scnet.cn`)、
  `milionseek`(`openai-completions`, 198k ctx / 32768)、`agnes`(64k ctx)；key 走 `apiKeyEnv` 引用。
- **MCP**：`rea-mcp` 用内联 `node -e` 启动器（≈6 KB 脚本内嵌在 YAML 里），`toolCallTimeoutMs: 1200000`，
  `reconnect: {maxAttempts: 60, maxDelayMs: 60000}`，`failOnStartupError: false`。
- **官方预设**：`preset-standard` 是**整段 `plugins` 覆盖**（只保留 208 行 persona 契约 + 与官方逐行对齐的其余条目）。
- **插件市场**：`plugin-market.indexes: ["https://github.com/"]`——一个站点根，不是索引仓库地址（见 E7）。

### 1.6 插件清单（名称 / 版本 / 来源 / 启用）

**Bundle 层（42 = 12 官方 + 30 第三方）**，版本以"已安装 package.json 的 version"为准 **[实测]**：

| 名称 | 版本 | 来源 | 启用 | 提供什么 |
|---|---|---|---|---|
| `@deepseek-ai/dsh-base` / `dsh-web-app` | 0.2.2-rc.5 | 官方 | ✅ | 内核、会话、工具、Web 外壳、API |
| `@deepseek-ai/dsh-experimental-inspector-profile` | 0.2.2-rc.5 | 官方 | ✅ | Inspector + 会话检查器 + 客户端统计面板 |
| `@deepseek-ai/dsh-experimental-terminal-bundle` | 0.2.2-rc.5 | 官方 | ✅ | 持久终端注册表/面板/工具 |
| `@deepseek-ai/dsh-experimental-tool-worktree` | 0.2.2-rc.5 | 官方 | ✅ | git worktree 工具 |
| `@deepseek-ai/dsh-experimental-session-search` | 0.2.2-rc.5 | 官方 | ✅ | SQLite 会话检索（`:memory:`，首次搜索时打开） |
| `@deepseek-ai/dsh-experimental-session-titles-bundle` | 0.2.2-rc.5 | 官方 | ✅ | 全提示词生成标题（5 词 / 10 汉字） |
| `@deepseek-ai/dsh-experimental-badge-skill-bundle` | 0.2.2-rc.5 | 官方 | ✅ | `dsh-badge` 技能 |
| `@deepseek-ai/dsh-experimental-ralph-bundle` | 0.2.2-rc.5 | 官方 | ✅ | `ralph` 循环工具（`maxRounds: 64`） |
| `@deepseek-ai/dsh-experimental-auto-review` | 0.2.2-rc.5 | 官方 | ✅ | 回答自动审查层 |
| `@deepseek-ai/dsh-experimental-plugin-market-bundle` | 0.2.2-rc.5 | 官方 | ✅ | 插件市场（index 配置异常，见 E7） |
| `@deepseek-ai/dsh-experimental-forge-bundle` | 0.2.2-rc.5 | 官方 | ✅ | forge / forge-github / forge-session / 面板 |
| `@jojonadam/dsh-opc-ops` | 0.1.1 | 第三方 | ✅ | 一人公司运营 SOP（5 技能） |
| `dsh-artcraft-plugin-{cad,deck,design,effect,fig,film,grid,light,pdf,photo,sound,texture,vector,word}craft` | 0.2.15 ×14 | 第三方 | ✅ | 14 个 ArtCraft 应用（各带 CLI + 工具 + 文档读写） |
| `dsh-artcraft-preview-panel` | 0.1.6 | 第三方 | ✅ | 预览面板（`:4177`） |
| `dsh-better-debug` | 0.3.8 | 第三方 | ✅ | 行为防打转（`stuck-gate` 技能 + 面板 + 日志测量） |
| `dsh-code-security` | 0.10.5 | 第三方 | ✅ | 10 个 `secure_*` 工具 + 面板（`failOn: medium`） |
| `dsh-command-code-review` | 0.6.0 | 第三方 | ✅ | `/code-review` 命令 |
| `dsh-context` | 0.90.1 | 第三方 | ✅ | 上下文构成面板 + `/context` |
| `dsh-dialog-fence` | 0.15.2 | 第三方 | ✅ | 规则围栏 + `/api/dialog-fence` |
| `dsh-oracle-gate` | 0.2.0 | 第三方 | ✅ | 13 个 `oracle_gate_*` 工具（判据冻结/执行/裁决） |
| `dsh-plugin-codegraph` | 0.6.5 | 第三方 | ✅ | 代码图谱（service/sqlite/tree-sitter/tool 四件套） |
| `dsh-plugin-health` | 3.3.0 | 第三方 | ✅ | 插件体检（本次实测 `0 error / 1 warn / 1 info`） |
| `dsh-rea` | **1.6.1**（github `f0af7f9b…`） | 第三方（**github: 未锁 tag**） | ✅ | REA MCP 桥（255 工具） |
| `dsh-read-url` | 1.9.4 | 第三方 | ✅ | 4 个 `read_url*` 工具（SPA 渲染、分页、缓存 300 s） |
| `dsh-test-autofix` | 0.1.3 | 第三方 | ✅ | `run_tests`（结构化失败上下文） |
| `dsh-ui-ux-pro-max` | 1.5.0 | 第三方 | ✅ | `design_recommend/review/search` + 技能 |
| `dsh-web-clone` | 1.7.0 | 第三方 | ✅ | 复刻方法论技能 + 脚本 |
| `dsh-workbuddy-connect` | 0.7.9 | 第三方（**peer 锁 0.2.1-rc.2，靠豁免**） | ✅ | WorkBuddy LLM 提供方（`llm-workbuddy`） |

启用状态说明：dump 中 `disabled: true` 多出现在 **base 层**（随后被 web-app / preset 层按同 id 重新启用），
例如 `tool-pwsh`、`tool-fs`、`tool-web`、`skill-filesystem` 在 base 里是 `true`、在 preset 里按平台条件启用。
**按"条目出现次数"读启用状态会读错，必须以最后一次同 id 覆盖为准**——本次已按此口径核对。

### 1.7 技能清单

会话语料目录列出 **22 项**；其中 **19 项**在磁盘上直接命中 `SKILL.md`，另 1 项（`dsh-badge`）只确认到包存在 **[实测]**：

| 来源 | 数量 | 技能 |
|---|---|---|
| `dsh-home\skills\`（用户级，rank 400） | 6 | `backend-audit`、`security-audit`、`frontend-maintenance`、`design-taste`、`growth-marketing`、`site-replication` |
| `@jojonadam/dsh-opc-ops/skills` | 5 | `opc-ops`、`opc-daycycle`、`opc-ledger`、`opc-doc-shapes`、`opc-redlines` |
| `dsh-better-debug/assets` | 1 | `stuck-gate` |
| `dsh-ui-ux-pro-max/skills` | 1 | `ui-ux-pro-max` |
| `dsh-web-clone` | 1 | `web-clone` |
| `@deepseek-ai/dsh-skill-office/assets` | 4 | `office`、`office-docx`、`office-pptx`、`office-xlsx` |
| `@deepseek-ai/dsh-sandbox-windows-acl/assets` | 1 | `diagnose-windows-sandbox-acl` |
| `@deepseek-ai/dsh-skill-badge/assets` | 1 | `dsh-badge`（包在，`SKILL.md` 未在 depth 3 命中） |

**两项未定位**：`autoglm-browser-agent`、`hindsight-coding-agent`——全盘 `glob **/<name>/SKILL.md` 在
`D:\Downloads\Marguerite` 与 `E:\DeepSeek` 下均 0 命中，但会话目录里存在。判定为"技能根在别处或运行时注入" **[未验证]**。

> 顺带一条**静默空来源**：`skill-filesystem` 的 `customSkillDirs` 用 `!!js` 解析到
> `@deepseek-ai/dsh-agent-preset/skills`，但 **profile 内的 `dsh-agent-preset` 没有 `skills` 目录**
> （`Test-Path` → False；root `node_modules` 里那份才有 `skills/dsh-doc`）。该来源因此**静默为空**，
> 且目录里本应存在的 `dsh-doc` 也没进目录——与 E18 同源。

### 1.8 工具清单

**本会话可调用工具实测 463 个**（`Object.keys(tools).length`）**[实测]**：

| 组 | 数量 | 说明 |
|---|---|---|
| `mcp__rea__*` | **255** | REA 6.9.0 原生判定/逆向工具（与 12-05 夜握手 `tools/list` 的 255 完全一致） |
| ArtCraft（14 包） | **122** | 每包 7–9 条：`<craft>_run` / `_commands` / `_describe` / `_inspect` / `_convert` / `_job` / `_mcp_call` / `_mcp_tools` / `_mcp_status` |
| `oracle_gate_*` | 13 | 判据冻结 / 执行 / 裁决 / 状态 / 领域包 / 账本 / 数字比对 / 设计工作流 |
| `secure_*` | 10 | 规则扫描、diff、依赖、基线、报告、导出、修复复查 |
| `design_*` | 3 | `design_recommend` / `design_review` / `design_search` |
| `read_url*` | 4 | 单页 / 批量 / 链接图 / 整站 |
| DSH 核心与其余 | 56 | `read/write/edit/glob/grep/pwsh`、`jobs`、`web_search/fetch`、`skill`、`todo_write`、`ask_user_question`、`present`、`get_goal/create_goal/update_goal`、`schedule_*`、`subagent/subagent_fork/send_message/list_agents/wait_agent`、`ralph`、`team_task_*`、`session_*`、`terminal_*`、`codegraph`、`plugin_health`、`run_tests`、`create_worktree`、`read_mcp_resource(s)` |

**结论**：463 条工具里 **81%（377 条）来自两个外部扩展（REA + ArtCraft）**。这是 DSH 的能力密度来源，也是它最大的上下文成本（见 E16）。

---

## 2. 设计与体验

### 2.1 界面结构（截图证据）

证据：`E:\DeepSeek\dsh-ui-1-home.png`、`dsh-ui-2-after-new-session.png`（均 1600×900，同端口同实例，拍摄于 12-05 05:35）
以及 `dsh-ui-check.json` 的页面文本抓取 **[实测]**。**当前进程（08:11:25 启动）的 token 未落盘，只读约束下无法开新认证会话截图** **[未验证]**。

![DSH 首页空态（1600×900）](E:\DeepSeek\dsh-ui-1-home.png)

结构（截图左侧实测分界 ≈ x=272 px；源码默认 `layoutInfo.sidebar || 280` + 8 px 拖拽条 **[源码]**）：

```
┌──────────────┬──────────────────────────────────────────────┐
│ 品牌标 + 折叠 ▏                                                │
│ [＋ 新会话]  ▏         ◐  探索未至之境  [预览版]               │
│ 插件         ▏                                                │
│ 自动化任务   ▏      ▣ 选择工作区 ⌄   ▣ 标准模式 ⌄              │
│ 上下文洞察   ▏   ┌────────────────────────────────┐          │
│ ArtCraft prev│   │  选择一个工作区开始              │  ✈        │
│ 代码安全     ▏   │  ＋                              │          │
│ 更多         ▏   └────────────────────────────────┘          │
│ 工作区  ⌕⇅📁 ▏                                                │
│              ▏                                                │
│  (暂无会话)  ▏                                                │
│              ▏                                                │
│ ❗ … 更多     ▏                                                │
│ ○ 重新连接中… ▏                                                │
└──────────────┴──────────────────────────────────────────────┘
```

要点（每条都能在源码/截图里对上）：

1. **三段式但默认只显示两段**：左栏常驻，主区居中；右侧 dock（`ui-sidebar-right`）按需出现。
2. **空态即品牌页**：`探索未至之境` + `预览版` 徽标 + 单行工作区/模式选择器 + 虚线上边框 composer。第二张截图在点过"新会话"后只多了
   `标准模式` 选择器与快捷键角标 `Ctrl + Alt + N`——**空态是"可执行"的，不是插画页**。
3. **状态永远可见**：左下角 `重新连接中…` 胶囊是常驻状态位（对应 `client-connection` 插件），
   同一位置平时显示 `… 更多` 菜单；`!` 徽标是告警入口。
4. **导航即插件清单**：`插件 / 自动化任务 / 上下文洞察 / ArtCraft preview / 代码安全` 全部是第三方或实验插件注册的侧栏项——
   **菜单是装配结果，不是硬编码**。

### 2.2 视觉体系：三层 token

证据 **[源码]** `@deepseek-ai/dsh-client-ui-theme/src/styles/{base,design-platform,corner-shape,focus,onboarding,scrollbar,gradient-shadow-text,shiki}.css`（8 张表）+ `README.zh.md`。

| 层 | 前缀/示例 | 作用 |
|---|---|---|
| 静态色板 | `--dsw-static-deepseek-400: rgb(122,170,255)`（注释说明"为深色 toast 可读性从 103,158,254 提亮"） | 12 个色相族 × 若干阶，浅/深两套 `body[data-ds-dark-theme]` 各声明一遍 |
| 别名层 | `--dsw-alias-bg-layer-2`、`--dsw-alias-border-l1/l2/l4`、`--dsw-alias-label-shimmer` | 材质/状态语义，组件只读这一层 |
| 组件/特定层 | `--dsw-specific-menu`、`--dsw-elevation-stroke-color` | 允许逐元素重绑（elevation 描边色可被重声明） |

可量化的设计事实（全部来自 CSS 实测）：

| 维度 | 值 |
|---|---|
| 圆角阶 | `4 / 8 / 12 / 16 / 20 / 28 px`（`xs→panel`）；另有 `999px` 胶囊、`50%` 圆形 |
| 圆角形状 | `@supports (corner-shape: superellipse(1.5))` 通配应用到所有元素与伪元素；正圆/胶囊显式 `corner-shape: round` |
| 发丝线 | `--dsh-hairline-width` = 0.5 CSS px 下取整到整物理像素（DPR 监听器），最小 1 物理像素 |
| 阴影 | `lv1: 0 2px 4px rgba(0,0,0,.05)`；`lv2: 0 4px 12px .02 + 0 2px 8px .04`；`lv3: 0 0 1px .2 + 0 0 4px .02 + 0 12px 32px` |
| 菜单材质 | `backdrop-filter: blur(40px) saturate(150%)`；浅色填充 70%、深色 64% 不透明 |
| 焦点环 | 2 px，浅色 `#4176E6` / 深色 `#7AAAFF`；指针模态下 `:focus-visible` 透明，可编辑控件保留自身反馈 |
| 品牌字 | 仅品牌处用 Montserrat Light/Regular/Medium（300/400/500，本地 woff2 + OFL 许可） |
| 正文/代码/终端字号 | 正文 14（10–22）、代码 11（10–16，行内 +1）、终端 13（10–20），可分别设置并持久化 |

> 这套体系最"贵"的一条不是配色，而是 **elevation = 0.5 px 描边 + 两层极淡柔光**：
> 高层级表面 `border: 0` 也不糊，视觉上是"浮起"而不是"画框"。这是我们可以低成本复用的判据。

### 2.3 字体与排版策略

- 正文字体栈以系统字体优先（`-apple-system … PingFang SC / Microsoft YaHei`），**代码栈刻意不带裸 `monospace` 尾巴**
  （源码注释：Windows 中文环境下会回退到宋体）——这是踩过坑的细节。
- 字号不是"一套 rem"，而是**从 `--dsh-content-font-size` 派生**：`gradient-shadow-text.css` 计算
  `--dsh-content-font-delta`，标题与正文按 delta 同阶梯移动；次级字号 = 设置值 −1（≤14 时）或 −2（>14 时）。
  好处：用户调 14→18，标题/表格/行内代码不会错位。
- 快捷键 `Ctrl/Cmd + +/−` 同时调整三种字号（各守区间），写入走 Host settings API 并按 revision 串行。

### 2.4 动效

实测：**17 个 `@keyframes`、22 条 `transition`、22 条 `animation`** **[源码]**。

| 类别 | 证据 | 时长/曲线 |
|---|---|---|
| 状态点（运行中） | `_dsh-state-dot-spin`（`rotate(360deg)`）、`_dsh-state-dot-dash`（`stroke-dasharray 12→24→12`） | 循环，SVG 描边动画 |
| 行扫光（行进态） | `_dsh-row-shimmer-sweep`（`translate(-100%)→100%`，66.67% 处到位） | 快进慢停 |
| 浮层 | `_tooltip-in`、`_dsh-context-menu-in/out`、`_modalEnter`、`_dsh-toast-in/fade` | `.12s–.2s ease-out` |
| 位移类 | `opacity .14s ease-out, transform .18s cubic-bezier(.22,1,.36,1)` | 弹性曲线（快出慢停） |
| 骨架/提示 | `_dsh-plugin-detail-skeleton`、`_dockHintIn`、`_dockScrimIn` | 低对比循环 |

**缺口（重要）**：全站样式表 **`prefers-reduced-motion` 出现 0 次**——扫描 8 张表 + 组件 CSS 均为 0 **[实测]**。
动效语汇做得很细，却没有给"减少动态"用户任何降级路径。我们照搬时**必须补这一条**。

### 2.5 交互模型（"插件即 UI"）

- 客户端 UI 由 **50+ 个 `dsh-client-ui-*` 插件**组成（dump 中 57 处引用，含 `inject` 声明）**[实测]**。
  侧栏、设置、会话、composer、审批、计划、目标、任务、排程、轨迹、子智能体、交付物、文件动作、右键菜单、密钥掩码……
  都是独立插件，按 slot 注入；`patchReload: "live"` + `dsh-client-hmr` 支持**在线替换**。
- 设置面按域拆成 **10 个分区插件**（general / models / plugins / plugin-inventory / session-log / shell / agent-loop / subagent / web-search / account），
  宿主侧有 `api-settings-controller` + `dsh-settings` 命名空间，值可持久化到 `cordis.patch.yml`。
- 会话面有 `session-turn-outline`（轮次大纲）、`session-stats`、`ui-trajectory`（轨迹）、`ui-plan`、`ui-approval`、
  `ui-goal`、`ui-jobs`、`ui-schedule`、`ui-deliverables`、`ui-context-menu`、`ui-file-drag` —— 都是"卡片化的一等对象"。
- 命令入口：`/code-review`、`/context`、`/compact`、`/plan` 等由 `dsh-commands` 统一承载；快捷键由 `client-shortcuts` + `ui-shortcuts` 双层。

### 2.6 可被 Marguerite 原生化的 10 个设计/交互点

> 判定口径：**能落到 `webui/` 或 `core/` 现有模块、不引入新引擎** 才算"可原生化"；每行给 DSH 证据、Marguerite 落点、成本。

| # | 设计点 | DSH 证据 | Marguerite 落点 | 成本 |
|---|---|---|---|---|
| 1 | **三层 token + 材质/elevation 判据** | `ui-theme/src/styles/design-platform.css`（29 KB）、`gradient-shadow-text.css`（阴影阶） | `webui/src/styles/`（+ 既有令牌登记门禁） | 低 |
| 2 | **三档字号/字体可调 + 键盘步进** | `theme-settings.ts`（10–22 / 10–16 / 10–20，默认 14/11/13） | `SettingsView.vue` | 低 |
| 3 | **连接态胶囊 + 状态点动效** | `client-connection` + `_dsh-state-dot-spin/dash`；截图中"重新连接中…" | `EngineHealthView.vue` / `OverviewView.vue` + 网关健康接口 | 低 |
| 4 | **空态即品牌页**（主视觉 + 预览徽标 + 可执行选择器） | `dsh-ui-1-home.png`；`探索未至之境` + `预览版` | `webui/src/views/ChatView.vue` 空态 + `brand/`、`LOGO.md` | 低 |
| 5 | **Composer 结构**（虚线上框 + 附件 + 工作区/模式选择 + steer） | 截图；`ui-conversation.config.busyEnter: steer` | `ChatView.vue` + `components/` | 中 |
| 6 | **交付物卡与文件动作菜单** | `ui-deliverables`、`deliverable-file-references`、`ui-file-actions`、`ui-context-menu` | `ArtifactsView.vue`、`ReviewReportView.vue` | 中 |
| 7 | **上下文构成面板** | `dsh-context`（`/context` + token 构成图）、`token-meter`、`--dsw-alias-chart-*` | `BrainView.vue` / `OverviewHubView.vue` + `core/src/context` | 中 |
| 8 | **插件清单/体检 UI** | `ui-settings-plugins`、`ui-settings-plugin-inventory`、`plugin-health`、`ui-plugin-market` | `PluginsView.vue` + `core/src/plugins` | 中 |
| 9 | **轮次轨迹/大纲** | `ui-trajectory`、`session-turn-outline`、`session-stats` | `SessionsView.vue`、`GraphView.vue` | 中 |
| 10 | **计划/审批卡（plan→approve 闭环）** | `ui-plan`、`ui-approval`、`dsh-plan-mode`（`exit_plan_mode`） | `core/src/plan` + `webui` 卡片 + 网关 RPC | 高（需后端钩子） |

> 反面清单（**不要原生化**）：把"整段覆盖官方预设"当扩展点；把 `!!js` 内联脚本当配置语言；把 400+ 工具平铺注入。

---

## 3. 错误与坑（带证据）

> 每条给：现象 → 证据 → 根因 → 处置/现状 → 复发条件。**未复跑的前序结论单独标注。**

| # | 现象 | 证据 | 根因 | 现状 | 复发条件 |
|---|---|---|---|---|---|
| **E1** | 启动器注释写的 bundles 与实际不符 | `.bat` 注释 "base + web-app + agent-team + workbuddy + rea + artcraft" vs `package.json` 42 bundles、无 agent-team **[实测]** | 注释手写、无门禁 | 未修 | 任何 bundle 增删 |
| **E2** | 启动 stderr 被 YAML 告警淹没 | `boot-4568-20261205.err.log`：8,927 行，其中 `TAG_RESOLVE_FAILED` **2,928 行**；单条重复 612 次；`!!js` 行号 311–435 **[实测]** | 某个**非加载器**的 YAML 消费方不支持 `!!js` 自定义标签，逐次重解析都刷一遍 | 噪声，不影响平台开关 **[前序]** | 每次启动、每次读 patch |
| **E3** | REA 每 1–2 分钟刷 `npm error ENOENT` | `~/.rea/dsh/launcher.log`：`launch npx … server exit code=4294963238`（-4058）连续 2 次（16:34:44 / 16:34:48）**[实测]** | 启动器三级解析落到 `npx`，而 `npx` 缓存残缺（缺 `package.json`） | 已用 `local-install` 预置修复（16:35:51 起命中 `agents/6.9.0` + `provisioned(22.23.4)`）**[实测]** | 删 `~/.rea/dsh/agents/6.9.0` 或 `~/.rea/dsh/node` 即复发 |
| **E4** | REA 桥重复启动 / 工具 schema 被清洗 | 同日志：16:35:51 与 16:35:52 **各一次** launch；16:59:41 再一次；`tools/list sanitized 15 surrogate pattern(s)` **[实测]** | `reconnect.maxAttempts: 60` + `failOnStartupError: false` 下客户端会重连重拉；工具 schema 里含 UTF-16 代理对，DSH 校验拒绝后由启动器剔除 | 可用（255 工具已注入） | 每次断线重连；REA 升级改 schema |
| **E5** | Web UI 长期显示"重新连接中…" | `dsh-ui-check.json`：6 条 `WebSocket connection to 'ws://127.0.0.1:4568/api/remote.mux' failed: Connection closed before receiving a handshake response`；两张截图左下角均为该胶囊 **[实测]** | `/api` 面有 **cookie / Host / Origin 三方信任栅栏**（`dsh-web-app/lib/index.js`）；自动化/无令牌上下文的页面能拿到外壳但握手被拒 | **未修复**（当前仍可能） | 任何没有有效浏览器会话的访问（脚本、无痕、CDP 自动化） |
| **E6** | `GET /` 恒 401 | `Invoke-WebRequest` → `401`（无 body）；boot 日志里 token 只打印一行 `dsh web: http://127.0.0.1:4568/?token=…` **[实测]** | 令牌只在启动控制台出现，**不落盘**；当前进程 stdout 未重定向到文件 | 设计如此；前序文档用"本地签名 cookie"换到 200 **[前序]** | 只读审计/CI 无法自助取页面 |
| **E7** | 插件市场索引配置无意义 | `cordis.patch.yml`：`plugin-market.indexes: ["https://github.com/"]` **[源码]** | 把"站点根"当索引仓库；官方索引是 format-1 的仓库/清单 | 未修，市场大概率空 | 任何"从市场装插件"的体验 |
| **E8** | WorkBuddy 每次内核升级都要重新豁免 | `compatibility.json` 仅 `0.7.9 → [0.2.1-rc.5, 0.2.2-rc.5]`；包 peer 锁 `0.2.1-rc.2` **[实测]** | 第三方包 peer 版本写死，DSH 用"精确版本豁免"机制放行 | 已豁免；**0.2.3 起需重跑 `allow-version`** | 每次内核升级 |
| **E9** | 官方预设被"整段覆盖"导致升级即坏 | 前序记录：0.2.2 删掉 `tool-subagent-control/list-agents` 子路径后，新会话报 `never started`、标准模式"加载失败" **[前序]**；本次 dump 中 `preset-standard` 仍是完整 `plugins` 列表 **[实测]** | patch 语义是**整段替换**，不是增量；上游改结构即失配 | 已用 `sync-dsh-preset.js` 重建 + `--check` 兜底 **[前序]** | 每次内核升级；**这是结构性风险，不是一次性 bug** |
| **E10** | 组合树有重复 id | `dump-config`：255 条 / 253 唯一；`worktree`、`tool-worktree` 各 2 次 **[实测]** | `experimental-tool-worktree` 与 `experimental-forge-bundle` 都声明同一批条目 | 无功能影响（后者覆盖前者） | 再叠含重叠条目的 bundle |
| **E11** | 强杀后启动被写锁永久阻塞 | 启动器专门执行 `dsh-locks.js clean`；交接文档亦强调"DSH 自身不会自愈" **[源码/前序]** | 锁文件无 TTL/无 PID 校验 | 脚本侧兜底 | 任何 `taskkill /F` |
| **E12** | 端口检测的**设计**是只报告不清理 | `.bat` 用 `netstat -ano` 三重管道（`findstr ":4568 "` → `findstr LISTENING`）取 PID 后 `GOTO :HALT` **[源码]** | 明确纪律：绝不杀用户进程 | 正确设计，但**用户需自己收尾** | 上一次实例未退出 |
| **E13** | ArtCraft 根包安装陷阱 | 交接文档：只装 monorepo 根包会出现 `14 entries did not activate` **[前序]**；本次 14 个 `*-cli.exe` + 14 个 plugin 包均在位 **[实测]** | 根包的 patch 只"插入条目"，pnpm 不装被插入的子包 | 已按 15 个 bundle 正确安装 | 新机器/新 profile |
| **E14** | Node 24 的 fetch 不走系统代理 | 交接文档：ArtCraft 下载需 `NODE_USE_ENV_PROXY=1` + `HTTP(S)_PROXY` **[前序]** | Node 内置 fetch 不读 `HTTP_PROXY`（与 undici 行为一致） | 安装脚本内置 | 任何"CLI 自己下载"的插件 |
| **E15** | 中文 `.bat` 必须 GBK+CRLF，子程序只输出 ASCII | 本次 `read` 工具直接拒读该文件（`invalid UTF-8 text`）**[实测]**；交接文档同结论 **[前序]** | Windows 控制台代码页 + Node 输出走 UTF-8 | 已约定 | 新写任何 .bat/Node 子程序 |
| **E16** | 工具目录膨胀到 463 条 | `Object.keys(tools).length = 463`；REA 255 + ArtCraft 122 = 81% **[实测]** | 每个 MCP server / craft 包都全量注册 | 未治理 | 每装一个扩展 |
| **E17** | 插件体检报 1 warn / 1 info | `plugin_health(profile=web)`：`residue`（`package.json.bak-20261111`）、`profile-drift`（web vs headless 插件集不同）**[实测]**；`incompatiblePlugins: []`、扫描 58 个插件（37 第三方） | 升级残留 + 两 profile 故意隔离 | 未处理（可自动隔离） | 每次升级 |
| **E18** | 技能来源静默为空 | `customSkillDirs` → profile 内 `dsh-agent-preset/skills` **不存在**；root 包里有 `skills/dsh-doc` **[实测]** | `!!js` 表达式解析到 profile 的包副本，而该副本未发布 `skills/` | 未修 | 任何依赖该来源的技能 |
| **E19** | 会话目录里有 2 个技能磁盘上找不到 | `autoglm-browser-agent`、`hindsight-coding-agent`：两个根下 `glob` 均 0 命中 **[实测]** | 技能根在别处/运行期注入 | **[未验证]** | — |
| **E20** | `plugin-market` / `experimental-inspector` 常开 | `experimental-inspector` `disabled: false`（`captureFetch: true`）；boot 日志打印 `devtools://…` 与 CDP 端口 9230 **[实测]** | 灰度阶段刻意开启 | 生产前应收敛 | 上线前审计 |

**失败模式归纳（可直接写进我们的检查表）**：
1. **"装配型"配置的漂移**：注释/文档/preset 副本三处各写一遍，上游一改就断（E1/E8/E9/E18）。
2. **"外部进程桥"的不稳定**：MCP 走 npx、缺本地预置就进入 ENOENT 循环（E3/E4）。
3. **"鉴权栅栏"与自动化的冲突**：能 HTTP 取到外壳 ≠ 能建 WS 会话（E5/E6）。
4. **"噪声淹没信号"**：2,928 行可忽略告警会把真正的错误埋掉（E2）。
5. **"能力膨胀"**：463 条工具没有分组/延迟注册，模型选择成本与人肉审计成本同时上升（E16）。

---

## 4. 能力矩阵

### 4.1 DSH 有、Marguerite 没有（或没有对等物）

| # | 能力 | DSH 证据 | Marguerite 现状 |
|---|---|---|---|
| 1 | **可审计的 bundle/patch 分层装配**：`dsh --dump-config` 一次打印 255 条组合树 | `dsh --help`、`--dump-config` 实测 2,106 行 | 无对等命令（`core/src/plugins` 存在，但无"组合树 dump"） |
| 2 | **客户端 UI 微插件化 + 在线 HMR**：50+ `dsh-client-ui-*` 按 slot 注入、`patchReload: live` | dump + `client-hmr` 插件 | `webui` 是单 Vue 应用（60 视图/325 组件），无 slot 注册表 |
| 3 | **三层设计 token + 首帧主题注入**（防白闪） | `ui-theme` 8 张表 + boot-theme | 有品牌与样式，但无"首帧主题脚本"这一层 |
| 4 | **会话格式版本迁移**（v0→v4 四级 migration + projection cache + SQLite 查询） | `dsh-session-format-v{0..3}-to-v*`、`session-query-sqlite` | `core/src/session` + persistence，未见同级迁移链 |
| 5 | **上下文治理组合拳**：token-meter + `/context` + 三种 compaction + spill + output-retention + image-offload | 6 个独立插件 | `core/src/context` 存在，但缺"构成面板 + 自动压缩三策略"证据 |
| 6 | **权限预设三档 + 审批通道**（read-only / workspace-write / danger-full-access） | `permission-presets` + `user-approval` | 有 `sandbox`、`guard`、`rbac`，未见"预设三档 + UI 审批卡" |
| 7 | **计划模式闭环**（`exit_plan_mode` 审批后才执行） | `dsh-plan-mode` 长系统提示 + `ui-plan` | `core/src/plan` 存在；未见"计划必须先过审"的硬闸 |
| 8 | **结构化子智能体/团队/工作流/ralph 四形态** + 模型与推理档选择 | `tool-subagent`(spawn/fork)、`agent-team`、`workflow-ptc`、`tool-ralph` | 有 `orchestration`、`team`、`harness_evo`，缺 ralph 式"每轮新上下文"执行器 |
| 9 | **MCP 管理器**（资源、提示、schema 清洗、重连策略、`:memory:` 检索） | `mcp-manager`、`mcp-resources`、`rea` 桥 | 有 `core/src/mcp` + `McpView`，未见 schema 清洗/重连预算 |
| 10 | **官方诊断面**：devtools inspector、会话检查器、客户端统计、会话日志导出、OTel 遥测 | `experimental-inspector(-profile)`、`client-ui-stats`、`session-log-export`、`otel` | 有 `observability`、`EngineHealthView`、`LogsView`，但无 devtools 级会话检查器 |
| 11 | **14 个 ArtCraft 应用族**（各自 CLI + 9 工具 + 预览面板） | 14 包 × 122 工具 + `:4177` 预览 | 有 `core/src/tools/*`（blender/manim/code2video/…）但无"统一 craft 工具面无状态文档" |

### 4.2 Marguerite 有、DSH 没有

| # | 能力 | Marguerite 证据 | DSH 现状 |
|---|---|---|---|
| 1 | **四入口**：Rust bin + ratatui TUI + Tauri 桌面壳 + Web | `Cargo.toml` members = `core` / `gui/src-tauri` / `tui`；`gui/` 为纯壳（`AGENTS.md` §1） | 只有 `web` + `headless` + ACP；无 TUI、无桌面壳 |
| 2 | **双引擎统一网关**（Rust + Python 侧车，同一网关方法组） | `core/src/gateway`、`pyengine/` | 单一 Node 运行时；扩展靠插件（同进程） |
| 3 | **Web 面广度**：60 视图 / 325 组件（浏览器驾驶舱、岛屿 3D、游戏、移动端、小程序、市场、知识页…） | `webui/src/views` 实测 60、`components` 325 | 客户端约 50 个 UI 插件，但视图数远少 |
| 4 | **RBAC / 多租户 server / 审计存储 / 自愈** | `core/src/rbac`、`audit_store`、`recovery`、`doctor`、`server/` | 无多租户与 RBAC（单用户本机实例） |
| 5 | **品牌体系与对外官网** | `brand/`、`LOGO.md`、`website/`、`design/` | 有 `ui-brand-official` 与 Montserrat 字，但无品牌资产工程 |
| 6 | **独立子项目 workbench**（文件智能 + LLM 实验台 + agent loop，自有版本线） | `workbench/` 含 `VERSION` 与 `frontend/`（按 `AGENTS.md` §1，本次未读实现） | 无对等物 |
| 7 | **任务/知识/记忆域**：kb、memory、brief、research、intent、persona、tactics | `core/src/{kb,memory,brief,research,intent,persona,tactics}` | 有 `dsh-session-query`、context 面板，无知识库域 |
| 8 | **自研工具矩阵 46 模块**：blender、manim、code2video、detectorscope、frame_diff、computer_use_*、ocr、ssh、baota… | `core/src/tools` 实测 46 个 `.rs` | 工具靠 ArtCraft/REA 外部扩展，自身工具面较薄 |
| 9 | **验证门禁文化**（`scripts/verify.sh` 63 项 + 治理守卫） | `AGENTS.md` §8 | 无同级门禁；有 `oracle-gate` 插件（理念相近） |

### 4.3 可直接适配 / 需二开 / 不建议照搬

**A. 可直接适配（低风险，纯前端或纯文档）**
1. 三层 token 命名与 elevation 判据（`--dsw-static-*` → alias → 组件层）。
2. 三档字号/字体设置（含区间与默认值）。
3. 连接态胶囊 + `state-dot` spin/dash 动效。
4. 空态品牌主视觉与"预览版"徽标位置。
5. `Ctrl+Alt+N` 式快捷键注册与角标显示。
6. 交付物卡 + 文件动作菜单的信息结构。
7. 输出截断/spill 的 UI 提示（"完整输出已落盘"）。
8. 状态语义色（done=violet、error=red、business=blue）与对比度策略。

**B. 需二开（要后端配合）**
1. **插件清单模型**：Marguerite 需要 Rust 侧 manifest + `dump` 子命令 + 健康扫描（对应 `core/src/plugins`）。
2. **UI slot 注册表**：Vue 动态组件注册 + 权限/依赖声明（对应 `webui/src/components`）。
3. **会话投影与迁移**：DSH 的 v0→v4 迁移链需要 Marguerite 自己的 `session` 格式版本化。
4. **MCP 管理器增强**：schema 清洗、重连预算、资源/提示浏览（`core/src/mcp`）。
5. **计划模式硬闸**：`exit_plan_mode` 式"未过审不得写"（`core/src/plan` + 网关 + UI）。
6. **上下文治理面板**：token 构成 + 压缩策略可见（`core/src/context` + `BrainView`）。

**C. 不建议照搬**
1. **整段覆盖官方预设**的扩展方式（E9：结构性脆性）。
2. **`!!js` 内联脚本装配**（不可审计、告警噪声；E2/E18）。
3. **`github:` 未锁 tag 依赖**（`dsh-rea`：本次从 1.4.0 漂到 1.6.1）。
4. **`danger-full-access` 作默认档**（E-权限：审批形同不存在）。
5. **463 条工具平铺注册**（E16）。
6. **HMR live + inspector 常开**用于生产（E20）。
7. **把 token/凭据散在三处**（`.env` / `.credentials.yaml` / patch 内联）。

---

## 5. 对 Marguerite 的落地建议（按 ROI 排序）

> 排序口径：`ROI = 用户可感知收益 ÷ (实现成本 × 回归风险)`。"涉及模块"只写**目录级落点**，
> 具体文件需实现前按 `AGENTS.md` §2/§4 再核（本报告不代替实现前的代码阅读）。

| 序 | 建议 | 为什么值得 | 成本 | 风险 | 涉及模块 | ROI |
|---|---|---|---|---|---|---|
| **R1** | **设计 token 三层 + 材质判据**：把 `static → alias → semantic`、0.5 px 发丝线、双层柔光 elevation、`superellipse` 圆角写进 `webui` 令牌层 | 一次改动，全站视觉一致；可被既有令牌登记门禁校验 | 低（CSS + 令牌表） | 低（改样式） | `webui/src/styles`、`webui/src/components`（+ `scripts/` 令牌登记） | ★★★★★ |
| **R2** | **连接态胶囊 + 状态点动效**：把"重新连接中…"做成常驻状态位，含 spin/dash 两态与降级文字 | 我们多入口（CLI/TUI/GUI/Web）最缺"链路是否活着"的可见证据 | 低 | 低 | `webui/src/views/EngineHealthView.vue`、`OverviewView.vue`、网关健康接口 | ★★★★★ |
| **R3** | **空态即品牌页**：主视觉 + 徽标 + 可执行的工作区/模式选择器 | 首屏是用户唯一必然看到的页面；无需后端 | 低 | 低（须遵 `LOGO.md`） | `webui/src/views/ChatView.vue`、`brand/`、`LOGO.md` | ★★★★★ |
| **R4** | **字号/字体三档设置**（正文/代码/终端，含区间与键盘步进） | 可访问性与长时段阅读体验；实现路径与现有 `SettingsView` 一致 | 低 | 低 | `webui/src/views/SettingsView.vue`、`core/src/gateway`（设置持久化） | ★★★★☆ |
| **R5** | **Composer 升级**：虚线上框 + 附件 + 工作区/模式选择 + `busyEnter: steer` 行为 | 输入区是使用频率最高的控件 | 中 | 中（交互回归多） | `webui/src/views/ChatView.vue`、`components/` | ★★★★☆ |
| **R6** | **交付物卡 + 文件动作菜单** | 让"产物"成为一等对象，而不是聊天气泡里的链接 | 中 | 中 | `webui/src/views/ArtifactsView.vue`、`ReviewReportView.vue`、网关文件接口 | ★★★★☆ |
| **R7** | **上下文治理面板**（token 构成 + 压缩策略 + 截断落盘） | 长任务成本可见；与 `core/src/context` 现成能力对齐 | 中 | 中 | `core/src/context`、`core/src/observability`、`webui/src/views/BrainView.vue` | ★★★★☆ |
| **R8** | **插件清单模型 + `dump` + 体检**：给 `core/src/plugins` 加"组合树导出 + 兼容检查" | 我们插件/工具面在扩张（46 工具模块 + MCP），缺一次可审计的清单 | 中 | 中（要定 manifest schema） | `core/src/plugins`、`core/src/mcp`、`PluginsView.vue`、`scripts/` 新增门禁 | ★★★☆☆ |
| **R9** | **计划模式硬闸**（plan → 批准 → 才允许写） | 与我们"无新鲜验证不得声称完成"的纪律同源 | 高 | 高（改执行流） | `core/src/plan`、`core/src/session`、网关 RPC、`webui` 卡片 | ★★★☆☆ |
| **R10** | **会话格式版本化迁移** | 长期数据兼容的底座；越晚做越贵 | 高 | 高（数据迁移） | `core/src/session`、`core/src/persistence` | ★★★☆☆ |
| **R11** | **MCP 管理器增强**（schema 清洗、重连预算、资源浏览） | 直接对应 E4/E5 类故障 | 中 | 低 | `core/src/mcp`、`webui/src/views/McpView.vue` | ★★★☆☆ |
| **R12** | **TUI 侧栏 dock 复用 token** | TUI 已有面板，统一视觉成本低 | 低 | 低 | `tui/`、`webui/src/styles` 共享令牌文档 | ★★☆☆☆ |

**明确不建议**（避免把 DSH 的债搬到自己身上）：
把"整段覆盖 preset"当扩展点、用 `!!js` 内联脚本做配置、默认 `danger-full-access`、工具全量平铺注册、
HMR/inspector 常开。以上 5 条在 DSH 里已经各自制造过可观测故障（E2/E9/E16/E20），我们没有理由重演。

---

## 6. 复现命令与证据清单

全部只读；在本机 PowerShell 执行即可复现本报告的主要数字。

```powershell
# 1) 启动器（GBK 读取；read 工具会因编码拒绝）
$p='E:\DeepSeek\启动-DSH-灰度版-4568.bat'
[System.IO.File]::ReadAllText($p,[System.Text.Encoding]::GetEncoding(936))

# 2) 版本 / 组合树 / 条目计数
node E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh\lib\bin.js --version
$o = node E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh\lib\bin.js --profile web --dump-config
"TOP=" + ($o | Select-String '^- id:').Count
$ids = $o | Select-String '^- id:\s*(\S+)' | % { $_.Matches[0].Groups[1].Value }
"UNIQUE=" + ($ids | Select-Object -Unique).Count

# 3) 运行时
Get-NetTCPConnection -LocalPort 4568 -State Listen
Get-CimInstance Win32_Process -Filter "Name='node.exe'" | ? { $_.CommandLine -like '*dsh*' } | select ProcessId,CommandLine

# 4) 认证面
try { Invoke-WebRequest 'http://127.0.0.1:4568/' -UseBasicParsing -TimeoutSec 8 } catch { [int]$_.Exception.Response.StatusCode }   # → 401

# 5) 错误面
$e='E:\DeepSeek\dsh-canary\boot-4568-20261205.err.log'
(Get-Content $e | Measure-Object -Line).Lines                       # 8927
(Select-String -Path $e -Pattern 'TAG_RESOLVE_FAILED' -SimpleMatch).Count  # 2928
Get-Content 'C:\Users\Administrator\.rea\dsh\launcher.log' -Tail 12

# 6) 设计 token / 动效
$t = Get-Content -Raw 'E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh-client-ui-theme\src\styles\design-platform.css'
[regex]::Matches($t,'--dsw-static-[a-z0-9-]+:\s*[^;]{1,40}').Count
$c = Get-ChildItem -Recurse -File -Filter *.css 'E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh-client-ui-theme\src\styles'
(($c | % { Get-Content -Raw $_.FullName }) -join "`n") -match 'prefers-reduced-motion'   # → False
```

**本次实际读过的关键证据文件**
- `E:\DeepSeek\启动-DSH-灰度版-4568.bat`（4,870 B）
- `E:\DeepSeek\dsh-canary\package.json` / `package-lock.json:529-532`
- `dsh-home\profiles\web\{package.json,cordis.yml,cordis.patch.yml,compatibility.json,pnpm-lock.yaml}`
- `dsh-home\.env`、`dsh-home\.credentials.yaml`（只读键名）
- `boot-4568-20261205.log`、`boot-4568-20261205.err.log`、`dsh-home\logs\better-debug.log`
- `C:\Users\Administrator\.rea\dsh\launcher.log`
- `node_modules\@deepseek-ai\dsh-client-ui-theme\src\styles\*` 与 `README.zh.md`
- `node_modules\@deepseek-ai\dsh-web-frontend\dist\assets\index-CSAdOBx6.css`
- `E:\DeepSeek\dsh-ui-1-home.png`、`dsh-ui-2-after-new-session.png`、`dsh-ui-check.json`

---

## 7. 未验证与限制清单（诚实边界）

1. **构建 commit 未知**：npm 包无 git 元数据；只能给到版本 + tarball integrity。**[未验证]**
2. **当前进程的 UI 未重新截图**：token 不落盘、无审批权限，只能引用同日 05:35 的同端口截图。**[未验证]**
3. **401 之后的真实页面行为**：前序文档称"本地签名 cookie → 200, 45,716 B" **[前序]**，本次未复现。
4. **22 项技能中的 2 项（autoglm / hindsight）来源未定位**：两个根下 glob 0 命中。**[未验证]**
5. **`plugin_health` 只覆盖"安装/兼容/加载"**，不证明运行时行为；`incompatiblePlugins: []` 不等于"没有缺陷"。
6. **Marguerite 侧仅做目录级勘察**（`core/src` 模块名、`webui` 计数、`core/src/tools` 46 文件），
   **未读实现**，故 §4/§5 的能力判断只到"有无对等物"粒度；具体接口与落点需实现前按 §4 再核。
7. **本报告不构成"完成/可交付"声明**：按 `AGENTS.md` §8，任何代码级结论必须另有 `bash scripts/verify.sh --clean --all` 的新鲜全绿证据；本次只做只读追溯与文档产出。
