# Computer Use × CLI-Anything 接入说明

> 日期：2026-11-24（2026-11-25 补：空 argv 强制 `--help`、拒绝 argv 内 `--project` 绕过）
> 上游：HKUDS `CLI-Anything`（Apache-2.0），commit `34f519533bc175d2fe287ab8316b0dd99bb9cc43`（2026-09-22）
> 本地：`third_party/external/CLI-Anything`
> 获取：`git clone --depth 1 https://github.com/HKUDS/CLI-Anything third_party/external/CLI-Anything`（目录被 `/third_party/` 忽略，换机需重取；复现本轮读数时切到上列 commit）
> 代码入口：`core/src/tools/cli_anything.rs`，经 `computer_use(action="app_cli")` 执行、`computer_use(action="app_cli_list")` 只读发现
> 性质：**已落地的第一版适配层**。本文同时列出已验证范围与未验证范围，不把路线写成完成。

---

## 1. 为什么接

Marguerite 原有 computer use 是三层结构：

- `ScreenPerception`：截图；
- `InputControl`：键鼠；
- `GuiGrounding`：视觉模型给坐标。

它适合画布类、自绘 UI、没有 API 的应用，但对**有项目模型的应用**（Blender/GIMP/LibreOffice/OBS…）
代价很高：每一步都要截图、推理坐标、再点击；分辨率/DPI/焦点/遮挡都会让结果漂移，失败后也很难判断
「是没点到，还是点到了没生效」。

CLI-Anything 的价值不是「又一个 GUI 自动化框架」，而是把 GUI 应用映射成：

- **有状态**：项目 JSON / 场景文件 / 文档对象持久化；
- **可发现**：命令组 + `--help`，agent 不必猜按钮；
- **机器可读**：`--json` 输出；
- **可校验**：真实文件落盘、退出码、会话历史。

因此接入策略是「**结构化优先，像素兜底**」，不是替换原有 computer use。

## 2. 发现结果

`third_party/external/CLI-Anything` 含 **68 个** `agent-harness/cli_anything/<package>/<package>_cli.py`
模块（按顶层应用目录去重后 68 个）。高价值示例：

| app id | 能力 | 典型命令组 |
|---|---|---|
| `blender` | 3D 场景、材质、相机、渲染脚本 | `scene` / `object` / `material` / `camera` / `render` |
| `gimp` | 图像项目、图层、滤镜、导出 | `project` / `layer` / `filter` / `export` |
| `libreoffice` | Writer/Calc/Impress、ODF/Office/PDF | `document` / `writer` / `calc` / `impress` / `export` |
| `inkscape` | SVG/矢量编辑 | `document` / `object` / `export` |
| `obs-studio` | 场景集合、来源、滤镜、推流配置 | `project` / `scene` / `source` / `filter` / `output` |
| `krita` / `kdenlive` / `shotcut` / `audacity` | 绘画、剪辑、音频 | 各自项目/导出命令组 |
| `freecad` | CAD/参数化模型 | `document` / `part` / `export` |

上游技能正文在 `third_party/external/CLI-Anything/skills/cli-anything-<app>/SKILL.md`，
本仓库另有一份面向 Marguerite 工具面的技能：`skills/cli-anything-computer-use/SKILL.md`。

### 2.1 发现链与环境变量

发现顺序固定，先命中先用：

- `MARGUERITE_CLI_ANYTHING_ROOT`：显式指定 vendored 根目录；
- 工作区 `third_party/external/CLI-Anything`：默认的本地开发布局；
- 编译期仓库根：从 `CARGO_MANIFEST_DIR` 回退，适用于从仓库内启动的二进制。

Python 解释器默认取 `python`，可用 `MARGUERITE_PYTHON` 指向具体解释器（例如 `C:\Python314\python.exe`）。
找不到仓库或解释器时分别返回 `CLI_ANYTHING_NOT_FOUND` / `CLI_ANYTHING_PYTHON_NOT_FOUND`，不会退回 shell。

## 3. 接入方式

### 3.1 工具面

不新增工具名，复用 `computer_use` 的动作枚举，新增两个动作：

- `app_cli_list`：只读发现，进入 `OBSERVE_ACTIONS`，不触发人工审批；
- `app_cli`：有状态执行，进入 `MUTATE_ACTIONS`，默认走人工批准。

```json
{"action":"app_cli_list"}
```

只读列出已发现 harness。旧的 `{"action":"app_cli"}` 或 `app="list"` 仍保留为兼容写法，但会按可写动作走审批；新调用应优先用 `app_cli_list`。

```json
{
  "action":"app_cli",
  "app":"libreoffice",
  "project":"report.json",
  "argv":["writer","add-heading","-t","本周进展","-l","1"]
}
```

执行一条命令。适配层会：

- 解析 `app`（支持 `obs`→`obs-studio`、`lo`/`office`→`libreoffice`）；
- 从 vendored 根目录发现 `<app>/agent-harness/cli_anything/<package>/<package>_cli.py`；
- 构造 `python -m cli_anything.<package>.<stem> --json [--project <path>] <argv>`；
- `argv` 为空时补 `--help`，**绝不落进 REPL**（REPL 等 stdin 会挂到超时）；
- 以 `argv` 直连 spawn，**不经过 shell**；
- 超时/输出截断/退出码如实转成 `ToolResult`。

### 3.2 为什么放在 `computer_use` 里

- 它本来就是「操作本机应用」的入口，模型不需要再记一个新工具名；
- 审批/权限矩阵已对 `computer_use` 做动作级分档：`app_cli` 进入 `MUTATE_ACTIONS`，默认走人工批准；`app_cli_list` 进入 `OBSERVE_ACTIONS`，只读放行；
- 两者都不需要「先看屏幕」：它们不按坐标动作，因此不触发 `OBSERVE_FIRST`；
- 不改变 `desktop_action` 与像素动作的既有语义。

### 3.3 超时

`ToolCall` 对 `computer_use` 的默认外层超时是 30s；`app_cli` 在
`core/src/agent/tool_cycle.rs::declared_or_inferred_timeout` 中被识别为长任务，外层给 300s；
内部 `timeout_ms` 默认 120s，最大 300s。模型也可显式传 `timeout_sec`。

### 3.4 安全边界

- `app` 只从发现列表匹配，不能传任意可执行文件路径；
- `argv` 必须是 JSON 字符串数组；拒绝 `repl`（等 stdin 会挂死）；
- `app` 为空或为 `list` 时只用于发现，携带 `argv` 会明确报 `CLI_ANYTHING_BAD_ARGV`，不静默忽略；
- `argv` 里不接受 `--project` / `--project=...`，统一走 `project` 参数，避免绕过工作区校验；
- `project` 必须位于工作区内，拒绝 `..`；
- 输出上限 256 KiB/流，超出截断并标注；
- 非零退出 → `CLI_ANYTHING_EXIT`，不伪装成功；
- 找不到 Python → `CLI_ANYTHING_PYTHON_NOT_FOUND`；找不到仓库 → `CLI_ANYTHING_NOT_FOUND`。

## 4. 已执行的验证

### 4.1 编译与单元测试

```text
cargo check -p marguerite-core
EXIT=0
```

```text
cargo test -p marguerite-core --lib cli_anything -- --include-ignored --nocapture
running 12 tests
... 12 passed; 0 failed; 6545 filtered out
```

其中 9 条是纯函数/发现链单测，3 条是 ignored 真机用例；默认跑 9 passed / 3 ignored。

```text
cargo test -p marguerite-core --lib action_tables_cover_schema_enum
cargo test -p marguerite-core --lib computer_use_actions_are_graded
cargo test -p marguerite-core --lib computer_use_action_grading_matrix
cargo test -p marguerite-core --lib tool_catalog_names_all_resolvable
四条均 exit 0
```

### 4.2 真实 CLI 调用

在 `third_party/external/CLI-Anything` 下直接跑过：

```powershell
python -m cli_anything.gimp.gimp_cli --json project new --width 320 --height 180 -o g.json
python -m cli_anything.gimp.gimp_cli --json --project g.json export render g.png --overwrite
# -> g.png 627 bytes，320x180，method=pillow

python -m cli_anything.libreoffice.libreoffice_cli --json document new --type writer --name Probe -o lo.json
python -m cli_anything.libreoffice.libreoffice_cli --project lo.json writer add-heading -t Probe -l 1
python -m cli_anything.libreoffice.libreoffice_cli --json --project lo.json export render lo.html --preset html --overwrite
# -> lo.html 220 bytes
```

经 Marguerite 适配层的真机测试：

```text
cargo test -p marguerite-core --lib live_libreoffice_project_creation_is_verified -- --ignored --nocapture
test ... ok
```

该测试走完整的 `execute` 路径（Python 子进程 + `--json` + `--project`），并核对项目 JSON 真实落盘。

```text
cargo test -p marguerite-core --lib live_empty_argv_returns_help_not_repl -- --ignored --nocapture
test ... ok
```

该测试确认省略 `argv` 时拿到的是 `Usage`/`--project` help，而不是进入等 stdin 的 REPL。

```text
cargo test -p marguerite-core --lib live_dispatch_app_cli_lists_harnesses -- --ignored --nocapture
test ... ok
```

该测试确认 `computer_use(action="app_cli_list")` 的 action 分派真的进入本模块，
并返回 `libreoffice` 与 `blender`。

### 4.3 未验证 / 不能声称的

- **没有跑全量** `bash scripts/verify.sh --clean --all`；本文不构成「全量门禁通过」。
- Blender/GIMP/OBS/Inkscape 等**目标软件本身未全部安装**；harness 的项目编辑可以跑，
  但真实渲染/导出需要对应软件可执行文件，失败会如实返回。
- 68 个 harness 没有逐个做 E2E；当前只做了 LibreOffice 与 GIMP 的代表性路径。
- `webui` 手动入口只做了 `vue-tsc` + 纯函数单测 + 产物构建，尚未做真实浏览器点击 e2e。
- app 已是发现结果下拉，但下拉数据来自一次真实 `app_cli_list` RPC；本次没有接网关，不能声称发现结果已在线填充。
- 未自动安装 Python 依赖（如 `click` / `Pillow` / `numpy`）；缺依赖时 CLI 会报错，工具不会替你装。

### 4.4 Web UI 手动入口（2026-11-25）

`webui/src/views/ComputerUseView.vue` 的动作网格新增「应用 CLI」，并复用同一套参数契约：

- `app`：下拉框，选项来自只读 `app_cli_list` 的 `apps[]`（显示 `display · app`）；首次进入需先点「列出可用应用」，发现后自动选中第一项；
- `argv`：JSON 数组文本框，前端先校验类型，非法时禁用执行并给出错误；
- `project`：工作区内既有项目 JSON，可选；
- 「列出可用应用」按钮以 `computer_use.action="app_cli_list"` 走同一条 RPC，只读放行，不再先污染 `app` 字段。

验证：`npx vitest run src/utils/computerUse.test.ts` 11/11；`npm run typecheck` exit 0；
`npm run build:artifact` exit 0，产物 338 files；Vite dev + Playwright 1440×960 实际渲染确认
`cu-action-app_cli` 与 `cu-appcli` 各 1 个，表单可见。该次渲染没有接网关，页面显示 Disconnected，
不能当作 RPC 往返或真实执行验证。未新增页面、路由或导航。

## 5. 使用建议

- 先 `computer_use(action="app_cli_list")` 发现；不要猜 app id。
- **新建项目**用 `argv` 里的 `-o`；**读取/修改既有项目**才传 `project`。
- 每次修改后读回 `--json` 输出；导出后用 `file_info`/`list_dir` 核对文件。
- CLI 失败时先看 `[stderr]` 的 traceback，再决定换参数、换 app 或退回 UIA。
- 只有 CLI 不覆盖该操作（画布自由绘制、专有控件、无项目模型）时才用像素动作。

## 6. 后续路线

- 把 `app_cli_list` 的结果缓存到本地，减少每次进入页面都重新发现；
- 生成「应用 → 技能 → 常用命令」索引，减少模型读长 `--help`；
- 对 68 个 harness 做分级：`self-contained`（GIMP/LibreOffice 文档编辑）与 `requires-app`（Blender 渲染/OBS 输出）；
- 把 `app_cli` 的产物自动登记到产物中心（当前只落盘，不自动 `artifact` 登记）；
- 在 CI 中加一个只跑 `discover` 与 `--help` 的轻量 smoke，避免依赖 GUI 软件。

## 7. 证据位置

- 适配层：`core/src/tools/cli_anything.rs`
- 动作分派：`core/src/tools/computer_use.rs`
- 超时：`core/src/agent/tool_cycle.rs`
- 技能：`skills/cli-anything-computer-use/SKILL.md`
- 上游：`third_party/external/CLI-Anything`（commit `34f5195`）
- 本机测试日志：`artifacts/cli-anything-*.log`（本机会话产物，不随仓库发布；`artifacts/` 的 `.log` 虽被 `.gitignore` 放行可跟踪，但这批日志当前未入库，clone 后不可得）
