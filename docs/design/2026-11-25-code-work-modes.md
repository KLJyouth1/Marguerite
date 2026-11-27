# Code / Work 双工作台设计（能力映射 / 执行模型 / 分期 / 差距）

> 日期：2026-11-25
> 状态：**设计稿，未实现。** 文中「目标」段落均为规划；现有实现只按代码原文描述，并逐条附路径。
> 范围：只定义桌面工作台的 **Code 模式** 与 **Work 模式**。不修改源文件、不新增 RPC、不动 `pyengine/`、`core/`、`webui/`。
> 关联：[三模式外壳 PRD](../prd/2026-11-23-workspace-shell-three-modes.md)（P0 已落地）；同批设计 [MegVideo 视频工作流](2026-11-25-megvideo-workflow.md)；模式定义 [workspaceMode.ts](../../webui/src/stores/workspaceMode.ts)。

## 0. 口径（先读）

- 【事实】= 本次静态读到代码正文，附仓库路径（相对仓库根）或 URL。
- 【推断】= 基于事实的判断，未运行验证。
- 【未核实】= 查不到、被登录墙挡住、或读数自相矛盾（星数、二手评测一律归此类）。
- 本文不写 benchmark 数字。所有「快 / 省 / 稳」都只给**判据怎么测**，不给结论。
- 星数取自 `api.github.com` 与 `img.shields.io`（2026-11-25 抓取）；`k` 结尾的是 shields 取整值，已标注。

## 1. 结论先行（三条设计决策）

1. **两个模式共用一套「交付物 + 证据」内核，不各造一套。** Work 的 PPT/Word/3D/桌面动作、Code 的编辑/构建/测试，最终都收敛到同一组既有台账：`task.receipt`（改了什么/产出了什么/验证了什么）、`completion_gate`（四项反伪完成检查 + 失败归因）、`artifacts.*`（产物登记与回读）、`ooxml::validate_office_container`（容器真伪）。**聊天正文不是交付物。**
2. **Code 模式不造 IDE。** 编辑器、终端、Repo Map、代码审查、worktree 隔离在仓库里**都已存在**（见 §3），Phase 1 只做接线与证据链；现有编辑器是 `textarea`，定位应是「审阅器 / 小改动面板」，不是与 VS Code 对标的 IDE。
3. **「鼠标集群」必须说清它现在是什么。** 已有：多逻辑指针轨迹生成（`mouse_cluster`）+ 原生气泡覆盖层（`overlay`，但只被 `examples/` 调用）+ 串行真动作（`computer_use` 的 `sequence`）。**不存在**：N 个桌面代理真并发、共享调度器、冲突守卫。本设计给的是最小可行版，不是宣称已有多光标 OS 代理。

## 2. 模式 → 能力矩阵

单元格格式：`{已有工具 | 缺什么}`。路由归属见 [workspaceMode.ts](../../webui/src/stores/workspaceMode.ts)：Code = `/editor` `/terminal` `/browser-cockpit` `/computer-use` `/mcp` `/tools` `/plugins` `/harness`；Work = `/task` `/sessions` `/skills` `/cron` `/knowledge`。

| 能力 | Code 模式 | Work 模式 |
|---|---|---|
| **代码（工程级）** | 已有：`read/write/edit_file`、`apply_patch`、`grep`、`codebase_search`、`code_intel`、`shell_exec`、PTY `terminal`、`git`、`review.diff`、`worktree`（[builtin.rs](../../core/src/tools/builtin.rs)、[review/mod.rs](../../core/src/review/mod.rs)、[agent/worktree.rs](../../core/src/agent/worktree.rs)）。缺：编辑器无高亮/LSP/诊断；Repo Map 未进侧栏；测试结果未结构化；审查未接「提交前门」 | 弱：只有 `code-task` / `code-review` 技能与 `/task`。**不建议**在 Work 承接工程级改造（会把两种心智混在一起） |
| **泛代码（脚本/自动化）** | 已有：`code_exec`（隔离解释器，python/node，临时目录，15s）、`cli_anything` 的 `app_cli`、`macros` 录放、`structured_output`（[code.rs](../../core/src/tools/code.rs)、[cli_anything.rs](../../core/src/tools/cli_anything.rs)）。缺：三段能力不共享一份「脚本产物 + 退出码」证据 | 已有：`code_exec` 可当「一次性计算器」。缺：Work 没有「把一句话变成可重跑脚本」的入口与产物登记 |
| **3D** | 已有：`blender` 工具 `probe/run_script/render`、二进制发现链、900s 超时、产物真实性校验（[blender.rs](../../core/src/tools/blender.rs)）；`skills/blender-skills/.claude/skills/**` 有大量建模/灯光/动画 SKILL。缺：无 3D 视口、无场景图持久化、无 GLB 回读校验、Blender 未装时工具被整体跳过 | 已有：同 Code。缺：Work 需要的是「出资产」而不是「写 bpy」，缺资产库分类与预览 |
| **PPT** | 可用（辅助）：`office_automation create_ppt`（COM/PowerPoint；非 Windows 走 python-pptx） | 已有：同左 + bundled `pptx` 技能（python-pptx / PptxGenJS / 模板解包改 XML）。缺：模板、品牌、图表、引用链未产品化；导出 PDF 依赖本机 Office/WPS |
| **Word / Excel** | 可用（辅助）：`create_word` / `create_excel`（[win_auto.rs](../../core/src/tools/builtin/win_auto.rs)） | 已有：同左 + `docx` / `xlsx` 技能。缺：Excel 只写二维数组（无公式/样式/透视）；无批量模板替换 UI |
| **电脑操控** | 已有：`computer_use` 三层（截图/键鼠/定位）+ `desktop_launch/attach/action`（UIA）+ `sequence` 批动作 + 拟人化视觉闭环（[computer_use.rs](../../core/src/tools/computer_use.rs)、[computer_use_loop.rs](../../core/src/tools/computer_use_loop.rs)）。缺：多会话并发无调度；动作证据未强制进 receipt | 已有：同左 + `cua-driver` / `browser-use` 技能。缺：安装期权限声明（屏幕捕获/辅助功能/UAC）缺失 |
| **设计** | 已有：`image_generate`（文生图，落盘登记产物）；`/design` 的 CRDT 设计稿（图层/资产搜索/导出 PNG 与 tokens，[DesignView.vue](../../webui/src/views/DesignView.vue)）。缺：设计稿→代码未接 | 已有：同左。缺：设计流程的「评审 → 交付」证据链（哪个版本被采用、为什么） |
| **多智能体并行** | 已有：`SubAgentManager`（并发闸门 Semaphore、独立预算、sidechain 转录，[harness/subagent.rs](../../core/src/harness/subagent.rs)）、`Team` + Mailbox（[agent/team.rs](../../core/src/agent/team.rs)）、编排器自动选形态（[orchestration/mod.rs](../../core/src/orchestration/mod.rs)）。缺：前端无编排可视化；无跨代理同文件冲突检测 | 已有：同左（以「专家团队」形态出现）。缺：Work 的任务台账（`/task`）只显示步骤，不显示「谁在做、做到哪」 |
| **蜂群协作** | 已有：`mode/swarm.rs` 数量配置 + `bloom/ensemble/omni_transcend` YAML（分片 11/11/13）+ `Cluster` 分支 + `DEFAULT_FANOUT=6`（[mode/swarm.rs](../../core/src/mode/swarm.rs)、[orchestration/mod.rs](../../core/src/orchestration/mod.rs)）。缺：无「蜂群在干什么」的可解释视图；无统一成本账本 | 弱：蜂群更适合取证/并行实现，不建议在 Work 呈现 |
| **鼠标集群** | 已有：`mouse_cluster`（逻辑指针轨迹、owner 归属、默认 dry-run）、网关 `mouse.cluster` RPC（强制 `live=false`、≤8 指针、≤3s，[mouse_cluster_rpc.rs](../../core/src/gateway/mouse_cluster_rpc.rs)）、原生气泡覆盖层（[overlay.rs](../../core/src/desktop_automation/overlay.rs)，**仅** [overlay_demo.rs](../../core/examples/overlay_demo.rs) 调用）。缺：N 会话共享调度器、冲突守卫、前端接线（详见 §5） | 同左 |

**矩阵读出（【推断】）**：10 项能力里 8 项「引擎已有、缺接线/证据/UI」，1 项（蜂群视图）「引擎有、完全无呈现」，1 项（鼠标集群）「可视化组件有、执行体只有串行」。所以本期工程量的大头不在后端。

## 3. Code 模式

### 3.1 工作面（全部已注册路由）

| 路由 | 组件 | 真实数据通道（【事实】） |
|---|---|---|
| `/editor` | [WorkspaceEditorView.vue](../../webui/src/views/WorkspaceEditorView.vue) | `sandbox.path.list`、`workspace.file.read/write`、`code.reuse.stats/search/rebuild`；正文是 `<textarea>` |
| `/terminal` | [TerminalView.vue](../../webui/src/views/TerminalView.vue) | `sandbox.terminal.spawn/read/input/key/kill/status`；文件头记录过 `Method not found: sandbox.terminal.spawn` 的教训 |
| `/browser-cockpit` | [BrowserCockpitView.vue](../../webui/src/views/BrowserCockpitView.vue) | `browser_tool` 会话（Page/Runtime 域，relay 复用真实 Chrome 登录态，[builtin/browser.rs](../../core/src/tools/builtin/browser.rs)） |
| `/computer-use` | [ComputerUseView.vue](../../webui/src/views/ComputerUseView.vue) | `computer_use` 三层 + `desktop_*` |
| `/harness` | [HarnessView.vue](../../webui/src/views/HarnessView.vue) | 台账/路由/质量门 |

### 3.2 编辑 → 验证闭环（目标形态）

```text
Repo Map（codeintel.repo_map，1024 token 默认预算，PageRank 排序）
  → 选文件（code.reuse.search 命中复用清单）
  → 结构化编辑（edit_file / apply_patch，带版本快照）
  → 验证（shell_exec 或 terminal；必须拿到退出码）
  → 审查（review.diff 规则命中，error/warn/info）
  → 回执（task.receipt：改动 + 产物 + 验证 + 花费）
  → 隔离合并（agent/worktree.rs：alloc → 分支 → merge-file）
```

- `repo_map` 有明确诚实边界：边是 `inferred_identifier`（标识符文本推断），**不是 AST 调用图**；输出必须带 `provenance`（见 [repo_map.rs](../../core/src/codeintel/repo_map.rs) 的 `R0_OWNER/R1_OWNER/EDGE_INFERRED_IDENTIFIER`）。Code 模式的 UI **不得**把它画成「调用关系图」。
- `review.diff` 只出**确定性规则**命中，只有能机械改写的规则才产 `fix_patch`，且补丁先过 `git apply --check`（[review/mod.rs](../../core/src/review/mod.rs) 文件头）。语义类意见本轮不出。
- 验证判定已固化：`VERIFY_TOOLS` 仅 `shell_exec/shell/code_exec/run_command/terminal`，且入参要命中 `VERIFY_HINTS`（cargo test / npm run build / pytest…）；否则不算「已验证」（[task_receipt.rs](../../core/src/gateway/task_receipt.rs)）。
- 失败归因已固化：`OwnedFailure` / `ToolInvocationFailure` / `NoTestInfra` / `Timeout`，且**归因不改变阻断结论**（[completion_gate.rs](../../core/src/governance/completion_gate.rs)）。

### 3.3 真正缺的四件事（不是缺工具）

1. **编辑器能力**：无语法高亮、无 LSP、无内联诊断。最小改动是「只读高亮 + 跳转到 review 命中行」，不引入 Monaco/CodeMirror 之外的运行时（【推断】引入成本低于自研）。
2. **Repo Map 可见性**：`repo_map` 目前只经 `code_intel` 工具与 `codeintel.repo_map` RPC 到达模型，侧栏没有「当前上下文里放了哪些文件/符号」。缺一个只读面板。
3. **测试结果结构化**：现在验证只是「命令 + 退出码」。要成表格（用例名/耗时/失败原因）需要解析器，且**不许**在解析失败时把结果当通过。
4. **审查门**：`review.diff` 有接口、`ReviewReportView.vue` 有页面，但没有「review 有 error 时禁止标记完成」的强约束。已有 `completion_gate` 可挂。

### 3.4 竞品可抄点（带 URL）

| 来源 | 该抄的 | 不该抄的 |
|---|---|---|
| Claude Code <https://github.com/anthropics/claude-code> | ① 权限分层（只读/编辑/执行/网络）+ 危险动作显式批准；② hooks 作为外部可插桩点；③ `CLAUDE.md` 式项目约定文件 | 不抄它的专有模型绑定与闭源调度细节（未核实） |
| OpenAI Codex CLI <https://github.com/openai/codex> | ① 每条命令在沙箱内执行、失败可归因；② 非交互 `exec` 模式便于进 CI；③ `AGENTS.md` 约定 | 不抄「先把整个仓库塞上下文」，我们已有 repo map |
| Cline <https://github.com/cline/cline> | ① 计划/执行两段式 + 每步 diff 可见；② 工具调用必须回传结构化结果；③ 「先读后写」的复用检索纪律 | 不抄它在 VS Code 内的强耦合 UI |
| Aider <https://github.com/Aider-AI/aider>（repo map 文档 <https://aider.chat/docs/repomap.html>） | ① token 预算内的仓库地图；② 确定性排序（同输入同输出） | 不抄「纯文本协议 + 强依赖模型格式」 |
| SWE-agent <https://github.com/SWE-agent/SWE-agent>（ACI 论文 <https://arxiv.org/abs/2405.15793>） | ① 工具面即接口（ACI）：命令要少而稳、输出要截断；② 失败必须可复现 | 不抄「只跑 benchmark 的单轮形态」 |
| OpenHands <https://github.com/All-Hands-AI/OpenHands> | ① 运行时沙箱 + 动作审计；② 浏览器/终端/编辑器同一会话 | 不抄 Docker-only 的部署假设（桌面端要能离线裸跑） |

## 4. Work 模式

### 4.1 「交付物 + 证据」模型（本模式的核心，不是聊天）

一条 Work 任务的成功判据是四件东西同时成立（全部有既有实现）：

| 证据 | 载体（【事实】） | 机器判据 |
|---|---|---|
| 产物存在且非空 | `artifacts.list/register/get`（[gateway/artifacts.rs](../../core/src/gateway/artifacts.rs)）；`scripts/assert-deliverables.sh` | 文件存在 + 大小 > 0 |
| 产物是真容器 | `ooxml::validate_office_container`：`.pptx/.docx/.xlsx` 必须是 ZIP 且有必需条目，PDF 必须有 `%PDF-` 头（[ooxml.rs](../../core/src/tools/ooxml.rs)） | 纯文本改名成 `.pptx` 必须被拒 |
| 验证真跑过 | `task.receipt` 的 `delivery.status`：产物台账 + 非空合法文件 + 登记/当前 SHA256 + `exitCode=0` **全部对齐**才 `delivered`（[task_receipt.rs](../../core/src/gateway/task_receipt.rs)） | 任一缺失即 `not_delivered` + reasons | 边界：只覆盖经登记路径写入的产物；跨主机复制、外部绕开台账的写入不在本判断内 |
| 完成不是自述 | `completion_gate` 四查（反幻觉验证/产物非空/时间压力/敷衍话术）+ 失败归因（[completion_gate.rs](../../core/src/governance/completion_gate.rs)） | 无验证记录 → `unverified`，不得变 `passed` |

`/task` 已经按这个思路建了一半：步骤列表 + 交付物门卡 + 人工审查台账（[TaskWorkspaceView.vue](../../webui/src/views/TaskWorkspaceView.vue)），并如实写明「chat 编排链后端无步间暂停点，审查台账不阻断流水线」。**Phase 1 要做的是把回执面板接上去，而不是重做 /task。**

### 4.2 Office 生成链（三条，按可用性排序）

1. **COM 直驱**：`office_automation` 用 PowerShell 构造 `Word.Application` / `Excel.Application` / PowerPoint COM 对象，动作 `create_word|create_excel|create_ppt|open|save|export_pdf`；产物自动登记进产物台账（[win_auto.rs](../../core/src/tools/builtin/win_auto.rs) 中 `office_action_outputs` 与 `record_artifact`）。**代价**：必须本机装 Office 或 WPS；`export_pdf` 也依赖它。
2. **纯 Python 回退**：非 Windows 或 COM 不可用时，探测 `python-pptx` / `openpyxl` / `python-docx` 生成（同文件 `office_non_windows` 分支）；缺模块时报明确安装命令，不静默失败。
3. **技能层编排**：bundled 技能 `pptx`（三条路径：抽文本 / 模板解包改 XML / python-pptx 或 PptxGenJS 从零建）、`docx`、`xlsx`、`office-automation`（脚本入口 `scripts/office_cli.py`，JSON in/out）（[skills/bundled](../../pyengine/src/opensquilla/skills/bundled)）。

**缺什么**：模板与品牌约束（配色/字体/页脚）没有登记处；图表与引用没有数据模型；PPT 页级质检（文字溢出/占位符残留）只有技能提示词，没有机器判定。`.trae/skills/marguerite-ppt-craft` 已描述「编译成 pptx → 渲染回读 → 机器判定」的流程，可作为 Work 模式 PPT 的验收模板【推断，未逐行核对】。

### 4.3 3D（Work 视角：出资产，不出脚本）

- 已有 `blender probe/run_script/render`；`render` 会用「exit 0 但没产物 = 失败」的判据；CWD 强制为工作区（否则 `//` 相对路径会把 GLB 写到 cargo 运行目录，这是已修的真实缺陷，见 [blender.rs](../../core/src/tools/blender.rs) 文件头）。
- 已有 `skills/blender-skills/.claude/skills/**`（建模、灯位、镜头、导出管线、各种风格/品类），这是「让模型知道怎么用 Blender」的知识层。
- 缺：GLB/USD 回读校验（不只看文件存在，要看网格数/材质数/包围盒）；资产库分类；缩略图渲染队列。图生 3D（Hunyuan3D / TRELLIS / TripoSR）**一个都没接**，属于 Phase 3 的可选 provider。

### 4.4 电脑操控（Work 的主战场）

- 强度顺序写在工具描述里且必须遵守：`app_cli`（CLI-Anything 有状态应用 CLI）→ `desktop_action`（UIA 控件 ref_id/name）→ `computer_use` 像素坐标（[computer_use.rs](../../core/src/tools/computer_use.rs)）。
- 拟人化闭环：动作前思考停顿、动作后重新截图校验、指数退避重试（[computer_use_loop.rs](../../core/src/tools/computer_use_loop.rs)）。
- 敏感动作有闸：`Policy::require_confirmation` + 危险词扫描，需显式 `approved=true`；`sequence` 有 `risk` / `confirm` / `dry_run` 三件套。
- **缺**：安装包未声明「屏幕捕获 / 辅助功能 / UAC」权限（【推断】Tauri 侧需要 manifest 与首次运行引导）；动作级证据（截图 before/after + 控件 diff）没有强制进 receipt。

### 4.5 设计产物

`/design` 是 CRDT 文档（字段级 LWW + 字符级 RGA，[design/crdt.ts](../../webui/src/design/crdt.ts)），支持图层树、资产搜索/放置、导出 PNG（1x/2x/3x）与 `marguerite.design.tokens/v1` 令牌 JSON（[DesignView.vue](../../webui/src/views/DesignView.vue)）。Work 模式的用法是「产出可交付的设计令牌与截图」，而不是「设计稿直接变页面」——后者属 Phase 2（见 §6）。

### 4.6 浏览器研究

`browser_tool` 支持打开会话、动作分发、`relay` 连真实 Chrome 复用登录态；`run_web_search` / `web_research` 提供检索与综合。Work 的「研究」交付物应按 `DeliverableKind::Research` 记账（[orchestration/deliverable.rs](../../core/src/orchestration/deliverable.rs) 的 `Research/HtmlPage/Presentation/Document/Spreadsheet` 六类），并在 receipt 里附引用来源清单——**没有来源的「研究结论」不算交付物**。

## 5. 多智能体 / 蜂群 / 鼠标集群（诚实说明）

### 5.1 已有的三层并行原语

| 原语 | 位置 | 真实能力 | 真实边界 |
|---|---|---|---|
| 子代理 | [agent/subagent.rs](../../core/src/agent/subagent.rs) + [harness/subagent.rs](../../core/src/harness/subagent.rs) | 并发闸门（`Semaphore`）、独立 token 预算、独立 sidechain 转录（`.jsonl` 一代理一文件一锁） | 并发上限默认值来自 `budget_policy`；**并发 ≠ 有冲突检测** |
| 团队 | [agent/team.rs](../../core/src/agent/team.rs) | `TeamMember.deps` 依赖唤醒 + `Mailbox` 定向/广播消息 | 依赖是「全部完成才唤醒」，无抢占、无回滚 |
| 编排/蜂群 | [orchestration/mod.rs](../../core/src/orchestration/mod.rs) + [mode/swarm.rs](../../core/src/mode/swarm.rs) | 规则自动选 Solo / MAX / 专家团队 / 集群，**零编排 UI**；分片数可配（YAML 11/11/13） | 形态选择是规则不是学习；分片多不等于质量高 |

### 5.2 鼠标集群：现在是什么，不是什么

**是**：一个「多逻辑指针」编排器。每个 worker 有 id/颜色/owner（`Main / Expert(name) / Team(name) / Subagent(id) / Swarm(k)`），按 smoothstep 轨迹从底部散开飞向环形锚点或显式 `targets`，逐帧产出 `Frame` 与 `ClusterEvent`（[mouse_cluster.rs](../../core/src/desktop_automation/mouse_cluster.rs)）。默认 dry-run；`live=true` 才注入硬件指针，点击还要额外 `clicks=true`。

**不是**：① 多个代理同时操作桌面。Windows 只有一个硬件光标，`live` 注入是**串行**的。② 有并行调度。网关 `mouse.cluster` 强制 `live=false`、≤8 指针、≤3 秒（[mouse_cluster_rpc.rs](../../core/src/gateway/mouse_cluster_rpc.rs)）。③ 有前端呈现。覆盖层 `overlay.rs`（气泡 + 屏幕边框闪烁 + 热键停止）**实现存在**，但唯一调用方是 `core/examples/overlay_demo.rs`，没有任何 RPC / 前端使用；`mouse_cluster.rs` 文件头仍写「覆盖层（设计已定，本轮未实现）」——**注释已过期，实现已存在但未接线**（本文如实记录，不据此宣称「已可用」）。

### 5.3 最小可行版：N 个 computer_use 会话 + 单写调度器 + 冲突守卫

```text
任务队列（每项：owner + 目标窗口 + 动作序列 + 期望观测）
   │
   ├─ 调度器（同一时刻只放行 1 个「写会话」；读会话可并行：screenshot/OCR/perceive）
   │     ├─ 资源锁：前台窗口 / 键盘焦点 / 剪贴板 / 鼠标（四把互斥锁，按 owner 排队）
   │     └─ 前置条件：窗口标题匹配 + DPI/坐标契约一致（capture/delivered/scale）
   ├─ 执行：computer_use(sequence, dry_run=true) 先出计划 → 人工/规则批准 → dry_run=false
   ├─ 观测：动作后截图 + 控件树，产出 (before, after, verified, effect) 回执
   └─ 可视化：Frame 流 → overlay 气泡（每个 owner 一色）+ 审计事件
```

- **判据（可测）**：① 两个 owner 同时请求写锁时，第二个必须排队且日志有 `waited_ms`；② 任一动作无 `before/after` 截图对，本次「已执行」不予采信；③ 关掉 `live` 时全链路零指针注入（用 `pointer` 移动计数器证明）。
- **必须承认**：这是「逻辑并发、物理串行」。产品文案不得写成「多个鼠标同时操作」。

## 6. 开源横评（只列对决策有影响的）

星数 2026-11-25 抓取。`archived=true` 的已标注——归档不等于不能用，但**不能作为长期依赖**。

### 6.1 Office 生成

| 项目 | 值得抄 | 不该抄 | 星数 / 许可 |
|---|---|---|---|
| python-pptx <https://github.com/scanny/python-pptx> | 三路径里最稳的一条；页/形状/占位符 API 直白 | 只做「能生成」，不做版式约束 | 3,596 / MIT（`pushed_at` 2024-08，节奏已放缓） |
| PptxGenJS <https://github.com/gitbrent/PptxGenJS> | 前端/Node 侧出图，图表与表格 API 完整 | 不把 node 变成桌面端必需依赖 | 6,412 / MIT |
| docx（dolanmiu） <https://github.com/dolanmiu/docx> | 声明式文档树，适合「模板 + 变量」 | 生态弱于 python-docx，别做唯一路径 | 6,013 / MIT |
| python-docx <https://github.com/python-openxml/python-docx> | Word 的事实标准；样式与节处理成熟 | 不支持复杂域代码（需回退 XML） | 5,779 / MIT |
| docxtemplater <https://github.com/open-xml-templating/docxtemplater> | 「模板 + 数据 → 文档」的产品形态，正是 Work 需要的批量件 | 商业许可分级，注意条款（NOASSERTION） | 3,655 / 见仓库 |
| openpyxl <https://pypi.org/project/openpyxl/> | 读写 xlsx、公式字符串、样式 | **GitHub 镜像地址未核实**（`openpyxl/openpyxl` 返回不可解析页），只引 PyPI | 星数**未核实** |
| PPTAgent <https://github.com/icip-cas/PPTAgent> | 「先生成大纲→再逐页生成→再评审」的两段式；与我们 ppt-craft 的机器判定同路 | 论文式实现，工程接入成本高 | 5,274 / MIT（2026-11 仍活跃） |
| LibreOffice/core <https://github.com/LibreOffice/core>（镜像） | `soffice --headless --convert-to pdf` 是跨平台导 PDF 的兜底 | GPL-3.0 + 体积巨大，不能塞进安装包 | 4,695 / GPL-3.0 |
| ONLYOFFICE DocumentServer <https://github.com/ONLYOFFICE/DocumentServer> | 文档服务的权限/协作模型可参照 | AGPL + 服务端形态，与「本地优先单机」冲突 | 7,167 / AGPL-3.0 |
| unoconv <https://github.com/unoconv/unoconv> | —— | **archived**，仅作历史参考 | 2,737 / GPL-2.0 |

### 6.2 3D / Blender 自动化

| 项目 | 值得抄 | 不该抄 | 星数 / 许可 |
|---|---|---|---|
| blender-mcp <https://github.com/ahujasid/blender-mcp> | 「MCP ↔ Blender 插件」双向通道；场景内执行而非只跑脚本 | 依赖用户在 Blender 里手动开插件，不适合无人值守 | 35,759 / MIT |
| Blender（镜像） <https://github.com/blender/blender> | bpy 是我们的执行底座；`--background` 无头渲染 | 不把整个 Blender 打进安装包（体积/许可证） | 22,531 / GPL |
| BlenderProc <https://github.com/DLR-RM/BlenderProc> | 程序化场景 + 渲染 + 标注的流水线组织 | GPL-3.0，且面向合成数据集不是交付物 | 3,813 / GPL-3.0 |
| Hunyuan3D-2 <https://github.com/Tencent/Hunyuan3D-2> | 图生 3D 的候选 provider（形状 + 贴图两段） | 重模型，不能默认装 | 15,565 / 见仓库 |
| TRELLIS <https://github.com/microsoft/TRELLIS> | 结构化 3D 表示，导出 GLB 友好 | 显存门槛高 | 14,399 / MIT |
| TripoSR <https://github.com/VAST-AI-Research/TripoSR> | 单图秒级重建，适合「草图→占位资产」 | 拓扑不可编辑，只能当素材 | 7,471 / MIT |
| InstantMesh <https://github.com/TencentARC/InstantMesh> | 稀疏视图重建 | `pushed_at` 2025-01，已放缓 | 4,630 / Apache-2.0 |
| nerfstudio <https://github.com/nerfstudio-project/nerfstudio> | 相机/场景数据组织（transforms.json）可参照 | 训练型管线，不是「出资产」 | 12,258 / Apache-2.0 |
| gsplat <https://github.com/nerfstudio-project/gsplat> | 3DGS 渲染后端，未来做「资产预览」 | 与 mesh 管线不同源（【推断】） | 5,951 / Apache-2.0 |
| Brush <https://github.com/ArthurBrussee/brush> | Rust + wgpu 的 3DGS 训练/查看器，跨平台 | 生态早期，先观察 | 5,383 / Apache-2.0 |

### 6.3 电脑操控 / 浏览器代理

| 项目 | 值得抄 | 不该抄 | 星数 / 许可 |
|---|---|---|---|
| browser-use <https://github.com/browser-use/browser-use> | DOM 索引 + 元素引用（我们的 `browser_tool` 同路）；动作前的可见性检查 | 纯浏览器，不覆盖桌面 | 122,029 / MIT |
| OpenHands <https://github.com/All-Hands-AI/OpenHands> | 动作空间小 + 事件流审计 | Docker 依赖 | 94,315 / MIT |
| Stagehand <https://github.com/browserbase/stagehand> | `act/extract/observe` 三分法：观察与执行分开，正好对应我们的 `perceive` / `locate` | 云端浏览器绑定 | 26,140 / MIT |
| OmniParser <https://github.com/microsoft/OmniParser> | 屏幕解析成可点元素（图标/文本）——补我们 `locate` 的盲区 | 许可是 CC-BY-4.0（权重条款需另核），且要 GPU | 25,637 / CC-BY-4.0 |
| Skyvern <https://github.com/Skyvern-AI/skyvern> | 表单填写的重试与验证编排 | AGPL + 服务端形态 | 23,534 / AGPL-3.0 |
| Agent-S <https://github.com/simular-ai/Agent-S> | 「观察→计划→执行→反思」的 GUI 循环实现细节 | 与我们的 `computer_use_loop` 重复，别双实现 | 13,047 / Apache-2.0 |
| Magentic-UI <https://github.com/microsoft/magentic-ui> | 人机协同（计划可见、可接管）的 UI 语言 | 依赖 AutoGen 生态 | 10,123 / MIT |
| OSWorld <https://github.com/xlang-ai/OSWorld> | 桌面任务的评测环境设计（可借鉴成我们的回归集） | 虚拟机镜像重，不进日常门禁 | 3,278 / Apache-2.0 |
| WebArena <https://github.com/web-arena-x/webarena> | 网站级评测基线 | 同上 | 1,647 / Apache-2.0 |
| UI-TARS / UI-TARS-desktop <https://github.com/bytedance/UI-TARS>、<https://github.com/bytedance/UI-TARS-desktop> | 端到端 GUI 模型的输入输出契约（截图→归一化坐标） | **两仓均 archived**，只作规格参照 | 11,698 / 39,590（Apache-2.0） |

### 6.4 多智能体编排

| 项目 | 值得抄 | 不该抄 | 星数 / 许可 |
|---|---|---|---|
| LangGraph <https://github.com/langchain-ai/langgraph> | 状态图 + checkpoint + 人工中断点（我们 `orchestration/dag.rs`、`task_state.rs` 同思路） | 不引入 Python 图运行时到 Rust 主链 | 45,408 / MIT |
| CrewAI <https://github.com/crewAIInc/crewAI> | 角色/任务/流程三件套的产品表达 | 「角色即 prompt」容易退化成聊天 | 61,254 / MIT |
| MetaGPT <https://github.com/FoundationAgents/MetaGPT> | SOP 化的角色分工（PM/架构/开发/测试） | 重流程，桌面端过重 | 71,475 / MIT |
| AutoGen <https://github.com/microsoft/autogen> | 多代理对话协议 + 代码执行器隔离 | **仓库已 archived**，勿作长期依赖 | 61,968 / CC-BY-4.0 |
| OpenAI Swarm <https://github.com/openai/swarm> | 「handoff」语义极简清晰（就一个函数） | 教学库，无持久化 | 22,166 / MIT |
| A2A <https://github.com/a2aproject/A2A> | 代理间任务/消息的线协议（跨进程/跨厂商） | 早期规范，先做兼容不做依赖 | 26,683 / Apache-2.0 |
| MCP 规范 <https://github.com/modelcontextprotocol/modelcontextprotocol> | 工具面协议——我们工具已按 MCP 形状注册 | 规范变动快，需钉版本 | 9,763 / 见仓库 |
| Temporal <https://github.com/temporalio/temporal> | 长任务的确定性重放与补偿 | Go 服务端，桌面端不引 | 24,597 / MIT |
| Ray <https://github.com/ray-project/ray> | 任务图调度与资源抽象的术语 | 分布式运行时过重 | 44,379 / Apache-2.0 |
| claude-flow <https://github.com/ruvnet/claude-flow> | 「蜂群」的产品化表达（拓扑/记忆/指标） | 星数增长与工程质量是否匹配**未核实** | 82,403 / MIT |
| Dify <https://github.com/langgenius/dify> | 工作流可视化编辑器的交互范式 | 平台级产品，非库 | 161,889 / 见仓库 |
| agent-squad <https://github.com/awslabs/agent-squad> | 意图路由到专职代理的分派器 | 与我们 `orchestration::analyze` 重复 | 7,804 / Apache-2.0 |

### 6.5 设计 → 代码

| 项目 | 值得抄 | 不该抄 | 星数 / 许可 |
|---|---|---|---|
| Excalidraw <https://github.com/excalidraw/excalidraw> | 场景 JSON 即真源、协作冲突处理、导出 SVG | 手绘语义，不是设计系统 | 136,288 / MIT |
| screenshot-to-code <https://github.com/abi/screenshot-to-code> | 「截图 → 可运行代码」的最小闭环（正是 Code 模式想要的） | 输出是一次性 HTML，无令牌/无设计系统 | 81,433 / MIT |
| Penpot <https://github.com/penpot/penpot> | 设计文件与代码令牌的双向映射（开放格式） | Clojure 栈，不引入 | 62,734 / MPL-2.0 |
| tldraw <https://github.com/tldraw/tldraw> | canvas 引擎 + `make real` 的「草图→代码」产品动作 | 许可非标准（NOASSERTION），商用需核 | 51,586 / 见仓库 |
| Onlook <https://github.com/onlook-dev/onlook> | 「在真实 DOM 上直接改样式」的视觉编辑模型 | Electron 重栈 | 27,930 / Apache-2.0 |
| OpenUI <https://github.com/wandb/openui> | 自然语言 → UI 组件树 → 渲染 | 生成质量不稳（【推断】），只作参照 | 22,772 / Apache-2.0 |
| Builder.io <https://github.com/BuilderIO/builder> | 可视化编辑 + 代码导出的双模 | 商业产品开源部分有限 | 8,892 / MIT |
| Design2Code <https://github.com/SALT-NLP/Design2Code> | 论文配套仓库（评测口径），**非产品** | 星数 2，勿当工具依赖 | 未核实 |

## 7. 三期路线（每期带可验收判据）

### Phase 1 — 接线与证据（**不新增任何后端引擎**）

**Code**
- 编辑器侧栏加「Repo Map（只读）+ 复用检索命中」；编辑器只加高亮，不加 LSP。
- 「验证面板」：跑 `shell_exec` / `terminal`，把命令、退出码、输出摘要写进 `task.receipt`，面板只读回执。
- 「审阅卡片」：`review.diff` 结果按 severity 分组，点击跳到编辑器行；有 `error` 时「标记完成」按钮禁用（复用 completion_gate 判据）。
- worktree：`alloc → 状态 → merge-file` 三个动作接按钮，落点固定在 `.marguerite/worktrees`（[agent/worktree.rs](../../core/src/agent/worktree.rs)）。

**Work**
- `/task` 加「回执」右栏：只读渲染 `task.receipt` 的 `delivery / checks / artifacts / cost`，`unverified` 用显式红标。
- Office 一键链：一句话 → `pptx`/`docx`/`xlsx` 技能 → `office_automation` → `ooxml` 容器校验 → `artifacts.register`。
- 3D：`blender probe` 先探可用性；不可用时按钮置灰并给出安装路径，**不伪装成功**。
- 多智能体：把 `orchestration::analyze` 的形态判定与子代理事件只读投到 `TeamBoardView`。

**验收判据（本机可复现）**
1. 纯文本改名 `.pptx` 走完 Office 链后，`ooxml` 判红且回执 `not_delivered`（负例必须红）。
2. 一次「改 1 文件 + 跑 1 条测试」回合，回执能列出改动文件、命令、退出码；把命令删掉后回执变 `unverified`（判据切换可观测）。
3. `review.diff` 命中 `error` 时，「完成」按钮 `disabled=true`（用 DOM 属性断言）。
4. `git diff` 证明未新增 `.rs` 路由/处理函数（本期只做前端接线）。

### Phase 2 — 真并行与冲突守卫

- 调度器 + 四把资源锁（前台窗口/键盘焦点/剪贴板/鼠标），读会话可并行、写会话串行。
- 覆盖层接线：`Frame` → `overlay` 气泡；`mouse.cluster` 允许前端请求但仍强制 dry-run（网关安全边界不变）。
- 设计 → 代码最小闭环：`marguerite.design.tokens/v1` → CSS 变量 + 组件骨架（**只做令牌级，不做像素级还原**）。
- Blender 资产管线：GLB 导出 → 回读（网格数/材质数/包围盒）→ 缩略图队列。

**验收判据**
1. 两个 owner 争写锁：第二次进入必须记录 `waited_ms > 0`，且动作实际串行（时间线不重叠）。
2. 覆盖层：3 个 owner 的气泡颜色与 `OwnerKind::color()` 逐一相等；点击气泡能让该 worker 停（事件计数为 0）。
3. 令牌导出 → 在 Code 模式生成的项目里出现同名 CSS 变量，数量与 tokens JSON 相等。
4. GLB 回读：故意导出空场景，必须判失败（不许只看文件大小）。

### Phase 3 — 蜂群可解释与互操作

- 蜂群/集群视图：分片 id、负责子任务、token 花费、产出文件，全部来自既有事件与台账。
- 图生 3D 作为**可选 provider**（Hunyuan3D / TRELLIS / TripoSR 三选一），未安装时明确「不具备该能力」。
- Code 模式的远端执行：`ssh` 工具（仅登记主机）跑构建/测试，输出进回执。
- 评测集：把 OSWorld / WebArena 的任务形态裁剪成桌面回归用例（不引虚拟机镜像）。

**验收判据**
1. 一次 13 分片的集群任务，视图里「分片数 × 花费」之和等于台账总花费（±0）。
2. 图生 3D 未安装时，请求返回 `CAPABILITY_MISSING` 类错误码，且不产生空 GLB。
3. 远端构建失败时，回执的 `attribution=ToolInvocationFailure` 而非 `OwnedFailure`（归因可判别）。

## 8. 发布阻塞项（「今天能不能发」的诚实清单）

| # | 阻塞 | 证据 | 影响 |
|---|---|---|---|
| 1 | Blender 不在安装包内 | `with_discovered_binary` 找不到就跳过整个 blender 域（[builtin.rs](../../core/src/tools/builtin.rs) 注释记录了「一个工具都没注册」的历史事故） | Work 的 3D 在干净机器上**一定不可用**，UI 必须显式置灰 |
| 2 | Office COM 依赖本机 Office/WPS | `office_automation` 的 PowerShell COM 分支；`export_pdf` 也依赖 | PPT/Word「导出 PDF」在无 Office 机器上不可用，只能走 python 回退且无 PDF |
| 3 | python 办公库需独立 venv | `office_non_windows` 分支探测 `python-pptx/openpyxl/python-docx`，缺则报安装命令 | 打包需预置或给出离线 wheels |
| 4 | 桌面权限未声明 | 屏幕捕获 / 辅助功能 / UAC 无安装期引导（代码里 `Policy` 只管动作级确认） | 干净机器首次 `computer_use` 会静默截到黑屏 |
| 5 | 终端通道曾不可用 | [TerminalView.vue](../../webui/src/views/TerminalView.vue) 文件头记录 `Method not found: sandbox.terminal.spawn` | Code 模式必须先做一次真实 spawn 冒烟，不能只看页面渲染 |
| 6 | 覆盖层未接线 | 仅 [overlay_demo.rs](../../core/examples/overlay_demo.rs) 调用；`mouse_cluster.rs` 注释仍写「未实现」 | 「鼠标集群」当前只有 CLI 轨迹，桌面端看不到 |
| 7 | 网关鼠标集群只读 | `live` 强制 false、≤8 指针、≤3s（[mouse_cluster_rpc.rs](../../core/src/gateway/mouse_cluster_rpc.rs)） | 前端不能据此宣称「已能多指针操作」 |
| 8 | 编排无步间暂停 | [TaskWorkspaceView.vue](../../webui/src/views/TaskWorkspaceView.vue) 明写「审查台账不阻断流水线」 | 「人工审批门」目前是记录不是闸门 |
| 9 | 未做 `--clean --all` 级验证 | 本文所有判断均来自静态阅读 | 任何「已可用」结论都必须先过 §8 铁律；边界：本文未列出的能力与未跑过的检查项不在本判断内 |

## 9. 不做什么

- **不做第二个 IDE**：不引入 LSP/语言服务器/调试器 UI；编辑器定位为审阅与小改。
- **不做在线协作文档平台**：不接 Office 365 / Google Docs；本地文件 + 台账是唯一真源。
- **不自研 3D 引擎或渲染器**：Blender 是执行底座，视口只做轻量预览（GLB → 网页渲染器）。
- **不做「多鼠标同时点」**：Windows 单硬件光标，物理上做不到；只做「逻辑并发 + 物理串行」。
- **不做云端蜂群/渲染农场**：单机队列 + 并发上限。
- **不把聊天当交付物**：没有 `artifacts` + `receipt` 的回合不算 Work 完成。
- **不为并行而并行**：`orchestration::analyze` 判 `Solo` 时不拆（现有规则已防过度分解，见 [deliverable.rs](../../core/src/orchestration/deliverable.rs)）。
- **不抄 archived 仓库做长期依赖**：AutoGen / UI-TARS / unoconv 只作规格参照。

## 10. 证据与未核实项

**已核实为「存在且已接线」**：`office_automation`、`blender`、`computer_use` 三层、`desktop_action` UIA、`computer_use_loop`、`cli_anything`、`media`、`image_generate`、`video_generate`、`code_exec`、`terminal`、`ssh`、`git`、`codeintel`（索引 + `repo_map` + `reuse`）、`review.diff/applyFix`、`worktree`、`subagent`/`team`/`orchestration`、`task.receipt`、`completion_gate`、`artifacts.*`、`ooxml`、`mouse.cluster` RPC。

**已核实为「存在但未接线」**：`desktop_automation/overlay.rs`（唯一调用方 `core/examples/overlay_demo.rs`）；`mouse_cluster` 的 `live` 注入（仅 CLI，网关强制关闭）。

**推断（未运行验证）**：`repo_map` 的 PageRank 排序在超大仓库（>10 万文件）是否仍在 1024 token 内给出可用结果；代理高亮方案的成本；「读会话并行/写会话串行」是否足以避免真实桌面竞态（剪贴板与焦点冲突最可能漏）。

**未核实**：
- `openpyxl` 的 GitHub 仓库地址（`openpyxl/openpyxl` 页面无法解析，星数取不到）——只引 PyPI。
- shields 给出的 `k` 取整星数（Claude Code 约 157k、Codex 约 136k、Gemini CLI 约 109k、Continue 约 37k、Crush 约 29k、Roo Code 约 24k、SWE-agent 约 21k）与 GitHub API 精确值可能有偏差。
- `claude-flow`、`tldraw`、`MCP` 规范的许可证字段在 API 中为 `NOASSERTION`，商用条款需逐份核对。
- `marguerite-ppt-craft` 技能的「渲染回读判据」细节：只读了技能描述，未逐行核对实现。
- `ui-tars` 归档后是否有承接仓库（官方新仓**未核实**）。

## Sources

- 三模式外壳 PRD：`docs/prd/2026-11-23-workspace-shell-three-modes.md`
- 模式定义：`webui/src/stores/workspaceMode.ts`；路由：`webui/src/router/sharedRoutes.ts`
- 工具注册：`core/src/tools/builtin.rs`；Office COM：`core/src/tools/builtin/win_auto.rs`；OOXML 校验：`core/src/tools/ooxml.rs`
- Blender：`core/src/tools/blender.rs`；Computer Use：`core/src/tools/computer_use.rs`、`core/src/tools/computer_use_loop.rs`
- 代码智能：`core/src/codeintel/{mod,index,repo_map,reuse,search}.rs`；审查：`core/src/review/mod.rs`
- 并行：`core/src/agent/{subagent,team,worktree}.rs`、`core/src/harness/subagent.rs`、`core/src/orchestration/mod.rs`、`core/src/mode/swarm.rs`
- 证据：`core/src/gateway/task_receipt.rs`、`core/src/governance/completion_gate.rs`、`core/src/gateway/artifacts.rs`
- 鼠标集群：`core/src/desktop_automation/mouse_cluster.rs`、`core/src/desktop_automation/overlay.rs`、`core/src/gateway/mouse_cluster_rpc.rs`、`core/examples/overlay_demo.rs`
- 前端：`webui/src/views/{WorkspaceEditorView,TerminalView,ComputerUseView,BrowserCockpitView,TaskWorkspaceView,DesignView,HarnessView}.vue`、`webui/src/design/{crdt,export}.ts`
- 技能：`pyengine/src/opensquilla/skills/bundled/{pptx,docx,xlsx,office-automation,code-review,code-task,cua-driver,browser-use}/SKILL.md`；`skills/blender-skills/.claude/skills/**`
- GitHub 仓库读数（2026-11-25）：<https://api.github.com/repos/scanny/python-pptx>、<https://api.github.com/repos/icip-cas/PPTAgent>、<https://api.github.com/repos/ahujasid/blender-mcp>、<https://api.github.com/repos/browser-use/browser-use>、<https://api.github.com/repos/All-Hands-AI/OpenHands>、<https://api.github.com/repos/langchain-ai/langgraph>、<https://api.github.com/repos/crewAIInc/crewAI>、<https://api.github.com/repos/microsoft/autogen>、<https://api.github.com/repos/a2aproject/A2A>、<https://api.github.com/repos/excalidraw/excalidraw>、<https://api.github.com/repos/abi/screenshot-to-code>、<https://api.github.com/repos/penpot/penpot>
- Aider Repo Map：<https://aider.chat/docs/repomap.html>；SWE-agent ACI：<https://arxiv.org/abs/2405.15793>
- Claude Code：<https://github.com/anthropics/claude-code>；Codex CLI：<https://github.com/openai/codex>；Cline：<https://github.com/cline/cline>
- openpyxl：<https://pypi.org/project/openpyxl/>
