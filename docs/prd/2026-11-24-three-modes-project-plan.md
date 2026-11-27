# Marguerite 三工作台重构：项目计划与交接基线

> 本文是 2026-11-24 的内部交接文档，当前**不提交**；`artifacts/` 路径仅在本机有效。若后续要提交，先把内部日志路径替换成可复现命令或提交后的正式证据。
>
> 日期：2026-11-24
> 状态：P0 外壳代码已落地；验证收尾未完成；P1–P3 待实施。
> 适用仓库：`D:\Downloads\Marguerite`
> 关联文档：
> - `docs/prd/2026-11-23-workspace-shell-three-modes.md`（三模式设计与差距审计）
> - `artifacts/research/2026-11-23-refactor-research-and-gap-audit.md`（行业研究，内部工作记录）
> - `AGENTS.md` §8（完成前验证铁律）
> - 交接提示词：`docs/prd/2026-11-24-three-modes-agent-prompt.md`

---

## 0. 给接手者的五句话

1. **这不是从零开始的新项目。** “一个外壳 + 三工作台（MegVideo / Work / Code）”的 P0 代码已经写进工作树：模式 store、左上角切换器、LibTV 式左栏、制片台紧凑工具条、参数抽屉默认折叠、旧导航收进“全部工具”都已存在。
2. **当前真正的阻塞不是架构，而是验证。** 最近一次 e2e 是 `100 PASS / 2 FAILED / 2 SKIPPED`；`verify.sh --clean --all` 从未取得全绿。最新两处 `App.vue` / `WorkspaceModeRail.vue` 修改发生在最后一次构建之后，尚未重新 typecheck、构建和复跑 e2e。
3. **第一件事是 P0-0 收尾，不是直接开 P1。** 先重建、复跑、处理 `threadHeight 549 → 513` 的金标分歧，再跑 `verify.sh --clean --all`。在拿到“每条 PASS + exit 0”的新鲜证据前，不得声称完成。
4. **既有功能一个都不能删。** 三模式只是导航与工作面，旧路由全部保留，收进“全部工具”。这个仓库长期有大量未提交改动（当前 `1773` 处），禁止 `git checkout / restore / stash`，只能编辑法或 `git show HEAD:<path>` 手工比对。
5. **完成定义是证据，不是代码看起来对。** 任何“完成 / 通过 / 已修复”声明，必须附本次运行的日志、戳记、退出码；`[SKIP]` 永远不算通过。

---

## 1. 背景：这次会话到底要做什么

### 1.1 起点

用户提供了 6 张 LibTV 截图，要求：

- 先想清楚“我到底要做什么”，再查桌面端与 LibTV、Qoder Wiki、LLM Wiki、GBrain、OpenClaw 等竞品/开源项目的差距；
- 把 Marguerite 从“多路由后台”改造成“一个像 LibTV 一样的外壳 + 多个专业工作台”；
- 左上角直接切换工作台，不要再去设置里找制片台；
- 保留并增强既有能力，不能为了换壳删功能；
- 最终要能承接 MegVideo 创作、Work 办公、Code 工程/3D/游戏、记忆与知识库等完整场景。

### 1.2 已拍板的决策

| 决策点 | 拍板结果 | 含义 |
|---|---|---|
| 产品定位 | C 双模：本地优先的 Agent 原生创作 + 知识工作台 | 不做“第二个 LibTV”云端平台；LibTV 是参照，不是复制对象 |
| 改造尺度 | 全部 | 不只是换皮，导航、工作面、信息密度、模式轴一起改 |
| 边界 | 全仓库，含门禁基线 | 不以“前端改动”为由绕过 Rust/Python/website 门禁 |
| 实施顺序 | 按顺序来 | 先把 P0 外壳与门禁收尾，再 P1 画布，再 P2 知识与生产 |
| 质量要求 | 一并修到全绿 | 不允许“先红着，后面再说” |
| 旧功能 | 只能多不能少 | 所有旧路由保留；三模式只改入口与组织方式 |
| 制片台 | 画布优先 | 删除 H1、副标题、顶部能力条；参数进右侧抽屉且默认关闭；低频场务面板默认折叠 |
| 工作台切换 | 左上角三段切换 | MegVideo / Work / Code；默认落点分别为 `/studio`、`/task`、`/editor` |
| 提交 | 不 commit | 工作树是用户正在进行的工作，不得清理或重置 |

### 1.3 非目标（诚实边界）

- 不做“LibTV 全能力已对齐”的宣称；P0 只解决外壳与信息密度，P1 起才补画布 substrate。
- 不承诺“改模型权重”式记忆；记忆必须可审计、可删除、可回滚。
- 不为了堆概念而上模型：GBDT / SVM / CNN 只在有标注数据和明确收益时引入。
- 不把 `pachat` / `octo` 写进依赖清单，直到用户确认指代。
- 不在没有新鲜全绿证据时，把“代码存在”说成“任务完成”。

---

## 2. 本次会话产出总览

| 产出 | 位置 | 状态 |
|---|---|---|
| 行业研究与差距审计 | `artifacts/research/2026-11-23-refactor-research-and-gap-audit.md`（37,874 B） | 已交付，作为研究依据 |
| 三模式 PRD | `docs/prd/2026-11-23-workspace-shell-three-modes.md`（18,567 B） | 已写入，设计源 |
| 三模式 store | `webui/src/stores/workspaceMode.ts` + 6 例测试 | 已写入，单测曾通过 |
| 左上角切换器 | `webui/src/components/workspace/WorkspaceModeSwitcher.vue` | 已写入；并发会话改过文案 |
| LibTV 式左栏 | `webui/src/components/workspace/WorkspaceModeRail.vue` | 已写入；最新 `max-height: 52vh` 未重建验证 |
| 外壳接线 | `webui/src/App.vue` | 已修改；会话列表恢复显示的最后修改未重建验证 |
| 制片台紧凑化 | `webui/src/views/StudioView.vue` | 已修改；H1/副标题/能力条移除，抽屉默认关闭 |
| 设计页门禁修复 | `webui/src/views/DesignView.vue` | 已修改；`BOOT_TICK_MS`、`LAST_INDEX_OFFSET`、`attempt++`、`--dur-slow` |
| 制片 AI/参数面板令牌化 | `webui/src/studio/components/StudioCopilotPanel.vue` 等 | 已修改；`isLocal`、hex fallback、圆角、字号收口 |
| 六语言 | `webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json` | 已补齐 `workspace.*` 与 `studio.view.*` |
| README 测试基线 | `README.md` / `README.zh-Hans.md` | 已更新为 `6288 passed / 0 failed (673 files)` |
| 制片台错误归因 | `webui/src/studio/api.ts` / `store.ts`；研究记录 §13.1 | 已完成：501/401/502/504/fetch/业务错误分因，六语言 `studio.errors.*`；后续质检沿用 |
| 当前工作树 | HEAD `2101092`，`1773` 处未提交改动 | 不得清理 |

---

## 3. P0 已实现的功能事实

### 3.1 一个外壳：模式轴与导航

**`workspaceMode.ts`**

- 三种模式：`megvideo`、`work`、`code`。
- 默认落点：
  - MegVideo → `/studio`
  - Work → `/task`
  - Code → `/editor`
- 归属前缀：
  - MegVideo：`/studio`、`/design`
  - Work：`/task`、`/chat`、`/sessions`、`/skills`、`/cron`、`/knowledge`
  - Code：`/editor`、`/terminal`、`/browser-cockpit`、`/computer-use`、`/mcp`、`/tools`、`/plugins`、`/capabilities-hub`、`/harness`
- 共享页面：`/chat`、`/artifacts`、`/market`、`/capabilities-hub`、`/settings`、`/account` 返回 `null`，不强行把用户拉到 Work。
- `localStorage` key：`marguerite.workspaceMode.v1`；存储不可用时降级为默认 `megvideo`，并输出 `[F10]` 警告。
- 关键设计：它与 `stores/activeMode` 的 3×3 agent 强度网格是两回事。前者回答“我在哪个工作台”，后者回答“agent 要思考多深”；不要合并。

**`WorkspaceModeSwitcher.vue`**

- 固定在左栏左上角，三段切换：MegVideo / Work / Code。
- 当前模式点击为 no-op，不重复写 store。
- 切换后去该模式默认落点；不打开设置弹窗。
- 文案采用固定产品名；中文短标签为“影创 / 办公 / 工程”，完整标签仍是“MegVideo 创作 / Work 办公 / Code 工程”。

**`WorkspaceModeRail.vue`**

- 模式名、当前模式徽标、新建 CTA、Home / Projects / Assets / Plugins、高频入口。
- 顶部高频区 `flex: 0 1 auto; max-height: 52vh; overflow-y: auto`，避免把最近会话区挤没。
- “全部工具” disclosure 展开旧导航分组；旧路由一条不删。
- 最近会话列表重新显示：`App.vue` 中 `SidebarConversations v-if="!iconRailActive"`；这是为 e2e 能点到会话而修的回退。

**`App.vue`**

- `WorkspaceModeSwitcher` 与 `WorkspaceModeRail` 只在非图标栏模式显示。
- 旧 `.sidebar-nav` 收进 `showAllWorkspaceTools` 的展开区。
- 切换模式时按 `defaultRoute` 导航；路由变化时 `syncFromPath` 校正。
- 组件测试 `App.sidebar-icon-rail.test.ts` 已同步最新会话列表条件，曾通过。

### 3.2 制片台：画布优先

`StudioView.vue` 的当前行为：

- 删除 H1、副标题、顶部能力条；顶部改为约 34px 的紧凑工具条，只留项目名、保存态、生成状态、搜索、项目切换、新建、导入、参数按钮。
- 右侧抽屉 `panelOpen = false` 默认关闭；`rightTab = 'ai'`。
- 点画布模块（prompt / review / spec / stage）或 AI/参数按钮时才打开抽屉。
- 左侧低频“工作流 / 连续性（场务）”面板 `leftPanels = { workflow: false, continuity: false }` 默认折叠。
- `StudioQualityPanel` 已接线（`StudioView.vue` 顶部 import，底部 `v-show="tab === 'quality'"`）。
- 旧路由与旧面板不删除；只是默认不占主视线。

### 3.3 并发会话带来的门禁修复

已修：

- `SidebarAccountButton.vue`：`--surface` → `--bg-surface`。
- 制片台 / 设计页 `0.9s` → `var(--dur-slow)`。
- `DesignView.vue`：抽出 `BOOT_TICK_MS`、`LAST_INDEX_OFFSET`；`attempt += 1` → `attempt++`。
- `StudioCopilotPanel.vue`：`local` → `isLocal`；hex fallback、硬编码圆角、9.5/10.5/11.5/12.5px 字号统一到设计令牌。
- `StudioCanvas.vue`：9px → 11px；`seek` 的静默 catch 改为 `console.warn`。
- 六语言 `check-i18n` 曾通过；RPC 契约 66 个门控方法、537 条声明全通过。

### 3.4 测试与文档

- `workspaceMode.test.ts` 6 例，覆盖模式定义、默认落点、共享页 null、持久化与路由校正。
- 最近一次全量 webui 单测：`Test Files 671 passed | 2 skipped (673)`，`Tests 6288 passed | 2 skipped (6290)`。
- README 中英文基线已同步为 `6288 / 0 / 673`，`check-test-baselines.py --axis webui` 曾 PASS。
- 设计棘轮：`13 PASS / 0 regression / 2 target unmet`。
- 静默失败：`SCANNED=940`，`537 existing / 0 new / 0 already-fixed`。
- 硬编码：`hits=1284 baseline=1284 new=0 fixture=173`。

---

## 4. 当前验证状态：不要把“曾通过”当成“现在通过”

### 4.1 证据表

| 检查 | 最近证据 | 时间 | 对最新代码是否有效 | 结论 |
|---|---|---|---|---|
| `npm run typecheck` | `artifacts/research/typecheck-shell11.log` | 2026-11-23 22:53 | 否：之后有 23:11 切换器、23:20 App 修改 | 需要重跑 |
| webui 全量单测 | `artifacts/research/vitest-shell3.log` | 2026-11-23 22:45 | 部分：6288 基线有效，但早于 23:11 切换器改文案 | 需要重跑 |
| `npm run build` | `artifacts/research/build-shell3.log` | 2026-11-23 23:00 | 否：早于 23:11/23:20 修改 | 需要重跑 |
| 设计棘轮 | `artifacts/research/design-shell4.log` | 2026-11-23 22:57 | 需按最新代码复核 | 曾 PASS |
| 静默失败 | `artifacts/research/silent-shell3.log` | 2026-11-23 22:58 | 需按最新代码复核 | 曾 PASS |
| 硬编码值 | `artifacts/research/hardcoded-shell6.log` | 2026-11-23 22:57 | 需按最新代码复核 | 曾 PASS |
| e2e 第一次 | `verify-e2e-shell2.log` | 2026-11-23 23:13 | 旧构建 | `93 PASS / 3 FAILED / 8 SKIPPED` |
| e2e 第二次 | `verify-e2e-shell3.log` | 2026-11-23 23:21 | 构建早于 23:20 App 会话列表修复 | `100 PASS / 2 FAILED / 2 SKIPPED` |
| `verify.sh --clean --all` | `verify-final-clean-all*.log` | 2026-11-23 20:30–20:53 | 否：在 core 测试阶段被中断，无汇总 | 从未全绿 |
| 验证戳记 | `artifacts/verify-stamp.json` | 23:21:42 | 仅对应 e2e | `pass=0 failed=1` |
| 验证锁 | `.git/marguerite-verify.lock` | 当前不存在 | 是 | 无锁 |

**关于戳记的 `pass=0 failed=1`：** `verify.sh --e2e` 把整块 Playwright 子集当成一个检查项；内部是 `100 PASS / 2 FAILED`，但整项因存在失败而记 `fail`。不要把它误读为“100 条全挂”。

### 4.2 e2e 两条失败

**失败 1：`floating-composer.spec.ts:247` — 1440 展开态 thread 高度**

- 期望：`549`
- 实测：`513`
- 差值：`36px`
- 断言上下文：`expanded.threadHeight` 的金标；同文件还有收起态 `683` 与“thread 增量必须精确等于输入区让出的高度”的不变量。
- 证据：失败截图 `webui/test-results/floating-composer-in-flow--ecdfc-s-to-a-single-row-on-scroll-chromium/test-failed-1.png` 显示聊天输入区里有 `Cache metrics` 切换按钮，`ChatComposer.vue` 当前 diff 为 `+149 / -14`；该行由并发会话引入，不是三模式外壳直接造成。
- 现有测试注释说 549 是“配置就绪后的模型/上下文条”更新后的金标；现在实测 513，说明输入区又长高或 thread 被压缩了 36px。
- **建议决策（尚未执行）：** 先确认 `Cache metrics` 是并发会话的有意产品改动。如果是，按布局契约把展开态金标改为 `513`、收起态改为 `647`（保持 `+134` 的收起/恢复不变量），并补一条注释说明“36px 来自 Cache metrics 行”；如果不是，回收该行高度，不改金标。
- **禁止：** 为了让测试变绿，直接把 549 改成 513 而不解释；也禁止放宽精度或加容差。

**失败 2：`floating-composer.spec.ts:310` — 用户滚动行为 / 跨会话重置超时**

- 第一次失败根因：三模式左栏把 `SidebarConversations` 一并折叠，e2e 点不到会话行，测试超时。
- 已修：`App.vue` 改为 `v-if="!iconRailActive"`，默认重新显示最近会话。
- 但这次修改发生在 e2e3 构建之后，尚未重新 build、尚未复跑，所以不能判定已修复。

**settings-modal live save**

- e2e2 中因 `.status-band__chip--conn` 超时失败；e2e3 改为单 worker 后已不再出现在失败列表（e2e3 为 100/2/2）。这属于并发/时序敏感，不是当前第一优先级，但复跑时要确认它不回潮。

### 4.3 全量闸门的真实状态

- 最近一次 `verify.sh --clean --all` 在 core 单元测试阶段被中断，日志没有 `SUMMARY PASS=`，也没有最终退出码。
- 早期全量曾出现设计棘轮、字号、静默 catch 等红点；这些红点在后续单测/设计/静默/硬编码的局部运行中已逐项修过，但**没有一次完整的 `--clean --all` 把它们一起证明**。
- 因此当前只能说“局部门禁曾绿”，不能说“全量通过”。

---

## 5. P0-0 收尾计划（必须按顺序做完）

> 目标：把 P0 外壳从“代码存在”推进到“有新鲜全绿证据”。这一阶段不做 P1 新功能。

### P0-0.1 冻结改动并重建

- 先记录当前 `git status --porcelain`、关键文件 mtime；确认没有其他会话正在写同一文件。
- 重新 `npm run typecheck`、`npm run test:unit`、`npm run build`。
- 重点确认：
  - `WorkspaceModeSwitcher.vue` 的固定文案与 locale 键一致；
  - `WorkspaceModeRail.vue` 的 `max-height: 52vh` 没把会话列表挤没；
  - `App.vue` 的 `SidebarConversations v-if="!iconRailActive"` 在默认外壳下显示；
  - `StudioView.vue` 的 `panelOpen=false` 与 `leftPanels` 默认折叠没有被并发改回。

### P0-0.2 处理 threadHeight 金标

按 4.2 的建议做 A/B 判断，二选一：

- **接受 Cache metrics 行**：更新 `549 → 513`、`683 → 647`，保留不变量；在测试注释中写清 36px 来源。
- **不接受**：把 Cache metrics 收进已有行/浮层，或仅在展开时显示，回收 36px；不改金标。

无论选哪条，必须复跑 `floating-composer.spec.ts` 整文件，不能只跑单条。

### P0-0.3 复跑 e2e

建议先单 worker，减少时序噪声：

```bash
cd /d/Downloads/Marguerite
WEBUI_E2E_WORKERS=1 \
CARGO_TARGET_DIR=/e/cargo-target-e2e \
bash scripts/verify.sh --e2e \
  > artifacts/research/verify-e2e-shell4.log 2>&1
echo E2E_EXIT=$?
```

验收：

- `SUMMARY PASS >= 98`
- `FAILED=0`
- `SKIPPED <= 2`
- `E2E_EXIT=0`
- 特别确认 `floating-composer.spec.ts:247` 与 `:310` 两条都 PASS。

### P0-0.4 全量闸门

在独立 target 目录跑，避免和用户正在用的 `E:\cargo-target` 抢锁：

```bash
cd /d/Downloads/Marguerite
CARGO_TARGET_DIR=/e/cargo-target-full \
bash scripts/verify.sh --clean --all \
  > artifacts/research/verify-all-2026-11-24.log 2>&1
echo VERIFY_EXIT=$?
```

验收：

- 日志末尾有完整 `SUMMARY PASS=... FAILED=0`（或等价汇总）
- 每条检查为 `[PASS]`；`[SKIP]` 不计入通过
- `VERIFY_EXIT=0`
- 预计 61 项检查；以脚本实际输出为准，不硬编码数字。

注意：

- 不要用 `... | tail -30` 之后读 `$?`；那取的是 `tail` 的退出码。必须把输出重定向到日志，再读 `$?` / `$LASTEXITCODE`。
- `--clean --all` 约 55 分钟；不要在 e2e 或前端检查还没稳定时启动。
- 如果中途被环境离线打断，日志会停在某个检查；不要引用半截日志声称通过。

### P0-0.5 更新文档与基线

- 如果新增/删除测试，更新 `README.md` 第 428 行附近、`README.zh-Hans.md` 第 377 行附近的 webui 基线，并跑：

```bash
C:/Python314/python.exe scripts/check-test-baselines.py --axis webui
```

- 在 `docs/prd/2026-11-23-workspace-shell-three-modes.md` 的 P0 验收段补入本次 e2e 与全量闸门的日志路径、时间、退出码。
- 如果改了模式文案、默认落点或 ownedPrefixes，同步更新 PRD 与本计划，不要只改代码。

### P0-0.6 环境收尾

- 当前 C 盘可用约 `62.7 GB`；`C:\hiberfil.sys` 不存在，休眠处于关闭状态（此前为释放空间执行过 `powercfg /h off`）。
- 是否恢复 `powercfg /h on` 需要用户确认；恢复会重新占用约 12 GB。不要在未确认时改系统电源设置。
- 不要用镜像名全量杀 `marguerite-gui` / `marguerite-core`；用户可能正在使用。e2e 自己起隔离网关（默认 18877），按监听端口反查 PID 后 `taskkill /T`。

### P0-0.7 收尾判定

只有同时满足以下条件，P0 才算完成：

- `typecheck`、`test:unit`、`build` 全绿；
- e2e `FAILED=0`，`SKIPPED<=2`；
- `verify.sh --clean --all` 全绿、exit 0；
- README 基线、PRD 证据、日志路径一致；
- 没有新增 `[SKIP]` 被当作通过；
- 没有删除任何旧路由或旧功能。

---

## 6. 产品架构：一个外壳，三种工作台

### 6.1 模式表

| 模式 | 默认落点 | 归属路由 | 当前定位 |
|---|---|---|---|
| MegVideo | `/studio` | `/studio`、`/design` | 视频/图像创作，画布优先，Agent 可协作 |
| Work | `/task` | `/task`、`/chat`、`/sessions`、`/skills`、`/cron`、`/knowledge` | 电脑操控、办公生产、知识工作 |
| Code | `/editor` | `/editor`、`/terminal`、`/browser-cockpit`、`/computer-use`、`/mcp`、`/tools`、`/plugins`、`/capabilities-hub`、`/harness` | 工程闭环、自动化、3D/游戏、商业系统 |

共享页：`/chat`、`/artifacts`、`/market`、`/capabilities-hub`、`/settings`、`/account`。共享页不改变当前模式。

### 6.2 MegVideo 目标

1. **Canvas Substrate**：节点注册表（text / image / video / audio / 3d / storyboard / asset），统一 DAG、引用边、版本、撤销。
2. **Agent Dock**：与 Chat 同一会话模型；Agent 生成结果可拖成节点；人和 Agent 操作同一份画布状态。
3. **制片流水线**：剧本 → 分镜 → 镜头 → 生成 → 质检 → 成片；每步有可验收产物与失败归因。
4. **资产与技能**：风格库、特效库、预设提示词、角色/场景/道具卡；制片技能包版本化。
5. **3D/元素替换**：Blender MCP 节点、3D-BOX 预览、元素替换后的一致性检查（identity / makeup / hands / props / physics / continuity）。
6. **质量门**：`QUALITY_CHECKS` 接线到生成结果；未通过不得标记“完成”。

### 6.3 Work 目标

- 电脑操控：浏览器驾驶舱、桌面操作、文件批处理、截图/OCR、审批闸门。
- 办公生产：PPT / Word / Excel 专业生成（接现有 `ppt` / `word` / `sheet` 技能），模板、品牌、图表、引用、导出。
- 知识工作：资料入库 → 编译页 → 任务引用 → 交付物引用链。
- 任务台账：目标、步骤、证据、产物、失败归因、可重跑。
- FDE 模板：现场盘点、数据接入、权限矩阵、验收脚本、交接文档。注意 FDE 是职业（Forward Deployed Engineer），不是开源项目。

### 6.4 Code 目标

- 工程闭环：Repo Map、符号索引、编辑、终端、测试、构建、门禁、diff 审阅。
- 自动化：浏览器/桌面操控、批处理、CI 触发、日志取证。
- 3D/游戏：Blender MCP、资产管线、场景/材质/骨骼、导出到引擎；用开源工具补足建模、重拓扑、UV、烘焙。
- 商业系统：多租户、权限、审计、部署、回滚、离线包。
- Harness：沙箱、工具白名单、成本/步数预算、无进展检测、人工升级、评测集。

### 6.5 记忆/知识：四层模型

| 层 | 内容 | 存储 | 写入 | 读取 |
|---|---|---|---|---|
| L0 证据 | 原始对话、文件、网页、截图、任务日志 | 本地文件/对象存储 | 追加，不改写 | 按引用取回 |
| L1 编译页 | 人物/项目/决策/概念/坑，Markdown | 仓库内 `knowledge/` 或用户目录 | Agent 编译、显式 supersede | 先读“当前理解” |
| L2 图谱 | 实体、关系、时间、来源 | SQLite 表 | 抽取 + 人工校正 | 邻域扩展 |
| L3 索引 | FTS5/BM25 + 向量 + 元数据 | SQLite（FTS5 + sqlite-vec） | 增量 | 三层检索 |
| L4 技能 | 可复用流程、检查表、脚本 | `SKILL.md` + 工具 | 评测后晋级 | 任务匹配 |

读写路径：

- **写**：ingest → 解析/去重 → 编译成页（当前理解 + 时间线）→ 抽实体关系 → 建索引 → 标记 supersession。
- **读**：query 归一化 → FTS/BM25（便宜）→ 向量（语义）→ 图谱邻域（关系）→ LLM 重排/综合（贵）。命中足够证据就停止，避免“每次都全量 RAG”。

知识卡字段：`id`、`title`、`scope`、`claims[]`、`evidence[]`、`supersedes`、`updated_at`、`confidence`。
Lint：断链、重复实体、无证据断言、过期页、矛盾 claims、孤立页、未引用产物。
双飞轮：任务产生证据 → 编译页更新 → 下次任务更快；评测发现错误 → 回写 Lint → 修正页/技能。

### 6.6 Agent 运行时

- **图而不是链**：`plan → retrieve → act → observe → verify → reflect → (loop | done | escalate)`；节点可并行，状态可 checkpoint。
- **人工闸门**：删除、外发、支付、权限等高风险动作必须审批；审批记录进证据链。
- **autoloop 停止条件**：最大步数、成本预算、连续无进展、重复动作、验证失败次数、用户取消。
- **harness**：工具白名单、沙箱、超时、输出 schema、遥测、回放、评测集；失败可归因到模型/工具/数据/权限/网络。
- **多 Agent**：只在并行取证/并行实现收益明确时启用；主 Agent 保留最终裁决，子 Agent 不直接对用户。

### 6.7 概念校准

| 名词 | 判断 | 在本项目中的用法 |
|---|---|---|
| FDE | 职业（Forward Deployed Engineer） | Work/Code 的岗位模板与验收视角 |
| 腾讯马维斯 Marvis | 产品（OS 级 AI 助手） | 竞品参照，不是开源依赖 |
| OpenClaw | 开源 Agent 运行时 + `SKILL.md` 规范 | 借鉴技能协议与运行时组织 |
| Hermes Agent | 开源 Agent 形态 | 借鉴“越用越聪明”的记忆/技能闭环 |
| GBrain | 开源知识脑（MIT） | 借鉴编译页 + 时间线 + 混合检索 |
| LLM Wiki | Karpathy 的概念/Gist | 借鉴“Agent 维护 wiki”的纪律 |
| Qoder Repo Wiki | 产品能力 | 借鉴 Knowledge Cards + 自动更新 |
| `pachat` | 未定位 | 等用户确认，不纳入依赖 |
| `octo` | 多义 | 需确认是 Dreamina 分镜、机器人策略还是人机协作工作台 |
| JEPA | 研究方向（LeCun） | 中期用于视频/3D 表示，不作为近期承诺 |
| LangGraph | 开源图运行时 | 借鉴状态图/checkpoint/人工中断 |
| KV cache / 多头注意力 | 推理运行时 | 产品层只做 prompt cache 友好、上下文分块、前缀稳定；不改模型 |
| 稀疏 / 类脑 / 权重 | 模型层概念 | 检索层用稀疏 BM25 + 向量；不做“改权重”式记忆 |
| CLIP / 嵌入 | 多模态表示 | 图片/视频素材语义索引；本地轻量模型，失败降级标签 |
| GBDT / SVM / 感知机 / 梯度下降 / CNN | 算法基线 | 只在有标注数据、明确收益时用于路由/质量打分；不为用而用 |

---

## 7. 差距矩阵：LibTV / Qoder / 开源参照 vs 当前桌面端

| 能力 | 参照 | 当前 Marguerite | 差距 | 阶段 |
|---|---|---|---|---|
| 首屏 | LibTV：画布 + 左栏项目/资产 + 右栏 Agent | 路由式后台；制片台要进菜单找 | 高 | P0 已加三模式左栏与直达 |
| 制片台头部 | LibTV：极简，画布占主位 | 原 H1 + 副标题 + 能力条 + 常驻右栏 | 高 | P0 已改紧凑工具条，参数进抽屉 |
| 画布节点 | LibTV：文本/图片/视频/3D/音频 5 类 | 分镜/镜头/资产为主，节点类型少 | 高 | P1 Canvas Substrate |
| 资产库 | LibTV：风格库/特效库/预设提示词/资产分类 | 有资产与素材，入口分散 | 中 | P1 资产侧栏 |
| Agent 在画布 | LibTV：人/Agent 双入口，可代操作 | 制片台与 Chat 分离 | 高 | P1 Agent Dock |
| 分镜宫格 | LibTV：有 | 有镜头列表/画布，宫格视图弱 | 中 | P1 |
| 元素替换 | LibTV：有 | 部分生成/重绘，替换链路不完整 | 中 | P2 |
| 3D | LibTV：3D-BOX | Blender MCP 已有，未进画布 | 中 | P2/P3 |
| 技能包 | LibTV：剧本/分镜/角色/场景/道具/视角/风格 | Skill 体系有，制片技能未产品化 | 中 | P2 |
| 知识/记忆 | Qoder/LLM Wiki/GBrain：编译式知识 | 有 memory/知识库雏形，检索层未统一 | 高 | P1–P2 |
| 工作台模式 | LibTV：单一创作工作台 | 多路由，无模式轴 | 高 | P0 已加三模式 |
| 办公生产 | 无直接对照 | PPT/Word/Excel 有技能，未形成生产线 | 高 | P2 Work |
| 3D/游戏工程 | 无直接对照 | Blender MCP 有，资产/引擎/骨骼管线未成 | 高 | P2–P3 Code |
| 电脑操控 | Marvis/OpenHands 等 | 浏览器驾驶舱、computer-use 已有 | 中 | P1–P2 |
| Harness/评测 | LangGraph/harness 工程 | 有检查与门禁，缺统一回放/成本/质量仪表盘 | 高 | P2–P3 |

---

## 8. 分阶段路线图

> 阶段完成以门禁和验收为准，不以日期为准。相对规模：S / M / L / XL。

### P0（本次已完成代码，待收尾）

- 三模式切换器 + LibTV 式左栏 + “全部工具”折叠。
- 制片台紧凑工具条；H1/副标题/能力条移出主视线；参数抽屉默认关闭。
- 旧路由零删除；六语言补齐；局部门禁曾通过。
- 制片台错误归因四分法已完成（`StudioApiError` 的 `code/endpoint` 归因 + 六语言 `studio.errors.*`），后续质检沿用。
- 待办：P0-0.1 至 P0-0.7（见第 5 节）。

### P1（下一增量，规模 L）

**P1-1 Canvas Substrate DAG 运行时**

- 节点注册表：`{ type, schema, renderer, validator, defaultSize }`，首批 text / image / video / audio / 3d / storyboard / asset。
- 图模型：节点、边、引用边、端口、版本、撤销/重做、序列化、迁移。
- 与现有 `StudioCanvas` / `studio/store` 接线：不复制旧数据，不破坏现有项目。
- 验收：
  - 新建 5 类节点并连线；
  - 刷新后图仍在；
  - undo/redo 逐步可逆；
  - 引用边不会把资产内容复制成两份；
  - 旧项目能打开，数据库迁移可回滚；
  - 单测 + e2e 覆盖。

**P1-2 Agent Dock**

- 复用 Chat 的会话模型，不新造第二套消息库。
- Agent 生成结果可拖成节点；节点保留 `session_id` / `message_id` / `run_id` 作为 provenance。
- 人和 Agent 对同一画布状态操作；Agent 动作走审批与证据链。
- 验收：同一会话在 Chat 与制片台可见；拖拽生成节点；失败可归因；不产生孤儿会话。

**P1-3 资产库侧栏**

- 风格库、特效库、预设提示词、资产分类。
- 复用现有资产接口；不新造重复索引。
- 验收：分类可建、可上传、可搜索；素材能拖进画布；空态与 LibTV 截图一致但不复制其品牌。

**P1-4 宫格视图 + 镜头级参数**

- 分镜宫格、镜头选中、右侧参数抽屉同步。
- 验收：1440/1920 不溢出；键盘可达；参数改动可撤销。

**P1-5 制片台 e2e**

- 打开即画布、参数抽屉、模块点击、生成失败归因、资产拖入。
- 验收：新增 e2e 通过；不把旧断言改松。

### P2（知识与生产能力，规模 XL）

**P2-1 编译式 Wiki + Knowledge Cards + Lint + 三层检索**

- L0 证据 → L1 编译页 → L2 图谱 → L3 索引；L4 技能。
- 本地 SQLite FTS5 + 向量 + 图谱；CLIP/Chinese-CLIP 做素材索引。
- Knowledge Card 字段与 Lint 规则见 6.5。
- 验收：一条资料入库后能生成编译页；引用可回溯到证据；Lint 能抓断链/无证据断言；删除可回滚；离线可用。

**P2-2 元素替换 + 一致性质检**

- 替换角色/道具/场景元素；identity / makeup / hands / props / physics / continuity 检查。
- 未通过不得标记完成。
- 验收：替换后可对比；质检报告落盘；失败可重跑。

**P2-3 制片技能包**

- 剧本、分镜、角色、场景、道具、视角、风格；版本化、可评测。
- 验收：每个技能包有输入/输出 schema、示例、失败案例；不把 prompt 堆成黑箱。

**P2-4 Work 的 PPT / Word / Excel 生产线**

- 先接现有 `ppt` / `word` / `sheet` 技能，不重复造轮子。
- 模板、品牌、图表、引用、导出；生成真实文件并打开验证。
- FDE 模板：现场盘点、数据接入、权限矩阵、验收脚本、交接文档。
- 验收：从任务描述到可打开的文件；内容、图表、引用、页码可核；不是截图或假数据。

**P2-5 Code 的 Repo Map / 测试门禁 / 3D 资产管线**

- Repo Map、符号索引、测试/构建/门禁、diff 审阅。
- Blender MCP + 资产库 + 材质/灯光/相机模板；glTF/引擎导出。
- 验收：能在大仓库定位符号；能跑单测/构建；能生成 `.blend` 并导出预览；失败有日志。

### P3（系统级，规模 XL）

1. 多 Agent 编排与可视化（只在并行收益明确时启用）。
2. 视频自动剪辑时间线 + 导出（工程文件为真源，MP4 为产物）。
3. 3D-BOX / 图生 3D / 引擎导出。
4. 评测集、回放、成本与质量仪表盘。
5. 安装包级验收：侧车启动冒烟、离线包、回滚。

---

## 9. Work / Code 专业能力的补足路线

> 原则：先接已有技能与本地能力，再引入开源；每个开源项目先过许可证、维护性、离线可行性与安全审计，不一次性全装。

| 能力 | 已有底座 | 开源/产品参照 | 第一个可验收产物 |
|---|---|---|---|
| PPT 专业制作 | `ppt` 技能、现有 deck 能力 | 现有技能链；必要时 WPS COM | 从任务生成可编辑 PPT，含模板/图表/引用/页码 |
| Word 专业文书 | `word` 技能、`cli-anything-wps` | 现有技能链 | DOCX 可打开、样式/页眉页脚/目录正确 |
| Excel / 表格 | `sheet` 技能 | 现有技能链 | 真实工作簿、公式/图表/透视可核 |
| 电脑操控 | `/browser-cockpit`、`/computer-use` | OpenHands、UI-TARS（参照） | 观察→执行→验证闭环；高风险动作审批 |
| 视频生成/剪辑 | 现有 studio、模型网关 | ComfyUI、FFmpeg | 镜头级生成→质检→时间线→MP4 |
| 3D 建模 | Blender MCP、`blender-skills` | Hunyuan3D、TRELLIS、TripoSR、SAM2 | `.blend` 工程 + glTF/预览 + 资产落盘 |
| 记忆/知识 | 现有 memory/knowledge 雏形 | GBrain、GraphRAG、Mem0、Letta、Cognee | 本地知识卡 + Lint + 混合检索 |
| Agent 运行时 | 现有 agent loop | LangGraph（参照） | DAG + checkpoint + 人工中断 + 回放 |
| 工程闭环 | 编辑器/终端/工具 | 现有 Rust 引擎 + webui | Repo Map + 测试/构建/门禁 + diff |
| Harness/评测 | 现有 verify 体系 | LangGraph/harness 工程 | 工具白名单、预算、失败归因、评测集 |

**明确的边界：**

- FDE 是职业，不是仓库；不要去找“fde”开源项目。
- 腾讯马维斯是产品，不是开源依赖。
- `pachat` / `octo` 未确认前不写进依赖清单。
- CLIP / JEPA / CNN / GBDT / SVM 是可选组件，不是“必须上”的架构标签。
- 不在产品层承诺“改模型权重”“类脑权重记忆”。

---

## 10. 工程落点地图

| 区域 | 文件/目录 | 备注 |
|---|---|---|
| 模式 store | `webui/src/stores/workspaceMode.ts` | 新文件；`WorkspaceModeId`、`WORKSPACE_MODES`、`workspaceModeForPath`、`useWorkspaceModeStore` |
| 模式 store 测试 | `webui/src/stores/workspaceMode.test.ts` | 6 例 |
| 切换器 | `webui/src/components/workspace/WorkspaceModeSwitcher.vue` | 左上角三段；当前模式 no-op |
| 左栏 | `webui/src/components/workspace/WorkspaceModeRail.vue` | 高频入口、全部工具、`max-height: 52vh` |
| 外壳接线 | `webui/src/App.vue` | switcher/rail/旧导航折叠/会话列表显示 |
| 制片台 | `webui/src/views/StudioView.vue` | 紧凑工具条、抽屉、低频面板折叠 |
| 设计页 | `webui/src/views/DesignView.vue` | 门禁修复 |
| 制片组件 | `webui/src/studio/components/StudioCopilotPanel.vue`、`StudioCanvas.vue`、`StudioQualityPanel.vue` | 令牌化、质检接线 |
| 制片 store | `webui/src/studio/store.ts` | `BOOT_TICK_MS` |
| 聊天输入 | `webui/src/components/chat/ChatComposer.vue` | `Cache metrics` 行；threadHeight 36px 来源候选 |
| e2e 金标 | `webui/e2e/floating-composer.spec.ts` | 549/683/不变量 |
| 语言包 | `webui/src/locales/*.json` | `workspace.*`、`studio.view.*` |
| 基线 | `README.md`、`README.zh-Hans.md` | 6288/0/673 |
| 设计源 | `docs/prd/2026-11-23-workspace-shell-three-modes.md` | P0–P3 设计 |
| 研究 | `artifacts/research/2026-11-23-refactor-research-and-gap-audit.md` | 内部；不随仓库发布 |
| 验证日志 | `artifacts/research/*.log`、`artifacts/verify-stamp.json` | 只引用新鲜文件 |

**重要警告：**

- `webui/src/views/StudioView.vue`、`DesignView.vue`、`webui/src/studio/`、`docs/prd/2026-11-23...` 在当前 `git status` 中显示为未跟踪（`??`）。它们是本会话的有效工作，不是临时垃圾；不要删除或“清理”。
- 工作树有 `1773` 处未提交改动，且可能被其他会话继续改。禁止 `git checkout / restore / stash`。
- 用户常驻 `marguerite-gui` 与 `E:\cargo-target\debug\marguerite-core.exe`；不要用镜像名全量杀进程。

---

## 11. 验证协议与命令

### 11.1 铁律

- 统一闸门：`bash scripts/verify.sh --clean --all`，每条 `[PASS]` + 最终 exit `0`。
- `[SKIP]` 永远不算通过。
- 不得用“之前跑过”替代本次全测；`--clean` 必须带。
- 有文件产出时，先 `bash scripts/assert-deliverables.sh <路径...>`，再 `present_files`。
- 禁止用语：“应该没问题 / 大概可以 / 看起来对了 / 似乎通过了”；验证输出前不要说“完成了”。
- 退出码不得经管道取；用重定向后 `$?` / `$LASTEXITCODE`。

### 11.2 前端

```bash
cd /d/Downloads/Marguerite/webui
npm run typecheck
npm run test:unit
npm run build
```

### 11.3 e2e

```bash
cd /d/Downloads/Marguerite
WEBUI_E2E_WORKERS=1 \
CARGO_TARGET_DIR=/e/cargo-target-e2e \
bash scripts/verify.sh --e2e \
  > artifacts/research/verify-e2e-shell4.log 2>&1
echo E2E_EXIT=$?
```

- e2e 阈值：`WEBUI_E2E_BASELINE=98`，`WEBUI_E2E_MAX_SKIP=2`。
- 100 PASS / 2 FAIL 仍判失败，因为失败项必须为 0。
- 自起隔离网关默认端口 `18877`；不要杀用户自己的 `marguerite-core`。

### 11.4 全量

```bash
cd /d/Downloads/Marguerite
CARGO_TARGET_DIR=/e/cargo-target-full \
bash scripts/verify.sh --clean --all \
  > artifacts/research/verify-all-2026-11-24.log 2>&1
echo VERIFY_EXIT=$?
```

### 11.5 专项

```bash
C:/Python314/python.exe scripts/check-test-baselines.py --axis webui
C:/Python314/python.exe scripts/check-design-authority.py
node scripts/check-silent-failures.mjs
C:/Python314/python.exe scripts/check-hardcoded-values.py
```

### 11.6 Windows 环境

- 仓库：`D:\Downloads\Marguerite`
- PowerShell 7；Bash 工具禁用，Git Bash 在 `C:\Program Files\Git\bin\bash.exe`。
- 正确 Python：`C:\Python314\python.exe`（已验证 3.14.0，fastapi/starlette/httpx 可导入）。
- 默认 `CARGO_TARGET_DIR=E:\cargo-target`；隔离构建用 `E:\cargo-target-e2e` / `E:\cargo-target-full`。
- 当前 C 盘可用约 `62.7 GB`；休眠关闭，`C:\hiberfil.sys` 不存在；页文件约 20 GB 分配。不要未经确认改电源设置。

---

## 12. 风险与未决问题

| 风险/未决 | 说明 | 处理 |
|---|---|---|
| threadHeight 549→513 | 36px 可能来自 `Cache metrics` 行；未拍板更新金标还是回收布局 | 先 A/B，再改金标或回收；禁止放宽容差 |
| 最新 App/rail 修改未构建 | 会话列表恢复与 52vh 修改发生在 e2e3 构建后 | 先 build，再 e2e |
| 全量从未绿 | 最近一次在 core 测试阶段被离线中断 | 独立 target 重跑 `--clean --all` |
| 工作树 1773 处脏 | 其他会话可能继续改；`Studio*`/`DesignView` 还是未跟踪 | 不 commit、不 checkout；编辑前比对 mtime/diff |
| 并发会话 | `WorkspaceModeSwitcher` 曾被 23:11 改写 | 以当前文件为准，不凭记忆 |
| e2e 端口/进程 | 可能和用户常驻应用冲突 | 用 18877 隔离；按端口反查 PID |
| C 盘/休眠 | 此前 `powercfg /h off` 释放 12.68GB；未恢复 | 让用户决定是否 `powercfg /h on` |
| `pachat`/`octo` | 指代未确认 | 不纳入依赖；需要用户确认 |
| Work/Code 范围大 | PPT/Word、3D/游戏、商业系统都可能膨胀 | 按 P2/P3 小步走，每步有可验收产物 |
| 开源引入风险 | 许可证、维护性、离线、安全 | 先审计再引入；不一次性全装 |

---

## 13. 完成定义（Definition of Done）

### P0

- 三模式切换可用，刷新后保持；默认落点正确；共享页不抢模式。
- 制片台默认画布优先，无 H1/副标题/能力条；参数抽屉默认关闭；低频面板默认折叠。
- 所有旧路由仍可访问；“全部工具”可展开。
- 六语言键一致；无英文泄漏。
- e2e `FAILED=0`，`SKIPPED<=2`；`verify.sh --clean --all` 全绿 exit 0。
- README 基线、PRD 证据、日志路径一致。

### P1

- 5 类节点可创建/连线/持久化/撤销；引用边不复制资产。
- Agent 结果可拖成节点，保留 provenance；Chat 与制片台同一会话。
- 资产库可分类/上传/搜索/拖入。
- 宫格与参数抽屉联动；1440/1920 不溢出。
- 新增 e2e 覆盖，不放松旧断言。

### P2

- 知识卡可编译、可 Lint、可追溯、可删除；离线可用。
- 元素替换有一致性质检，未通过不得完成。
- 制片技能包有 schema/示例/失败案例。
- Work 能生成真实可打开的 PPT/Word/Excel。
- Code 能跑 Repo Map/测试/构建，能生成 `.blend` 并导出预览。

### P3

- 多 Agent 编排可视化只在并行收益明确时启用。
- 自动剪辑有工程文件与 MP4 产物。
- 3D-BOX/图生 3D/引擎导出可用。
- 评测集、回放、成本/质量仪表盘可查。
- 安装包侧车冒烟、离线包、回滚通过。

---

## 14. 交接顺序

1. 读 `AGENTS.md` 的三条铁律与 §8；再读 `docs/agents/02-build-and-test.md`、`03-invariants.md`、`04-gotchas.md`、`08-kickoff-contract.md`。
2. 读本计划第 0、4、5 节，先做 P0-0；不要先开 P1。
3. 读 `docs/prd/2026-11-23-workspace-shell-three-modes.md` 的 §4–§9，理解三模式与 P1–P3。
4. 用 `git status --porcelain`、`git diff --stat`、`Get-Item` 核对当前文件；不要相信任何“上次已经改好”的记忆。
5. 按第 5 节顺序执行；每步把日志写进 `artifacts/research/`，汇报时引用日志路径与退出码。
6. 只有 P0 全绿后，才进入 P1-1 Canvas Substrate。
7. 可直接复制 `docs/prd/2026-11-24-three-modes-agent-prompt.md` 作为下一个智能体的首条消息。

---

## 附录 A：证据索引

| 证据 | 路径 | 读数 |
|---|---|---|
| 行业研究 | `artifacts/research/2026-11-23-refactor-research-and-gap-audit.md` | 37,874 B |
| 三模式 PRD | `docs/prd/2026-11-23-workspace-shell-three-modes.md` | 18,567 B |
| typecheck | `artifacts/research/typecheck-shell11.log` | 22:53，局部通过；早于最新修改 |
| 单测 | `artifacts/research/vitest-shell3.log` | 6288 passed / 2 skipped / 673 files |
| 构建 | `artifacts/research/build-shell3.log` | 23:00，dist 337 files |
| 设计棘轮 | `artifacts/research/design-shell4.log` | 13 PASS / 0 regression / 2 target unmet |
| 静默失败 | `artifacts/research/silent-shell3.log` | 537 existing / 0 new |
| 硬编码 | `artifacts/research/hardcoded-shell6.log` | 1284 hits = baseline / new 0 |
| e2e2 | `artifacts/research/verify-e2e-shell2.log` | 93 / 3 / 8 |
| e2e3 | `artifacts/research/verify-e2e-shell3.log` | 100 / 2 / 2 |
| 全量（中断） | `artifacts/research/verify-final-clean-all3.log` | 停在 core 测试，无汇总 |
| 戳记 | `artifacts/verify-stamp.json` | e2e，pass=0 failed=1，HEAD 2101092，dirty 1773 |
| 失败截图 | `webui/test-results/floating-composer-in-flow--ecdfc-s-to-a-single-row-on-scroll-chromium/test-failed-1.png` | 1440×900，threadHeight 513 |

## 附录 B：仍需用户确认的问题

1. `Cache metrics` 行是否为有意产品改动？若是，接受 threadHeight 513；若否，回收 36px。
2. `pachat` 指哪个项目？
3. `octo` 指 Dreamina 分镜、开源机器人策略，还是人机协作工作台？
4. 是否恢复休眠（`powercfg /h on`）？恢复会重新占用约 12GB。
5. Work 的 PPT/Word/Excel 与 Code 的 3D/游戏，先做哪条生产线？本计划默认按 P2-4 → P2-5 顺序。
6. 是否允许为了 P1/P2 引入新的本地依赖（SQLite 向量扩展、CLIP、Blender 插件等）？默认先做可行性审计，不直接装。

---

## 附录 C：参考来源

- LibTV 产品介绍（机器之心）：https://www.jiqizhixin.com/articles/2026-07-08-5
- Qoder Repo Wiki：https://qoder.com/blog/repo-wiki
- Karpathy LLM Wiki Gist：https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f
- GBrain：https://github.com/garrytan/gbrain
- OpenClaw：https://github.com/openclaw/openclaw
- LangGraph：https://github.com/langchain-ai/langgraph
- Mem0：https://github.com/mem0ai/mem0
- Letta：https://github.com/letta-ai/letta
- Zep / Graphiti：https://github.com/getzep/graphiti
- Cognee：https://github.com/topoteretes/cognee
- ComfyUI：https://github.com/comfyanonymous/ComfyUI
- Hunyuan3D：https://github.com/Tencent/Hunyuan3D-2
- TRELLIS：https://github.com/microsoft/TRELLIS
- SAM 2：https://github.com/facebookresearch/sam2
- OpenHands：https://github.com/All-Hands-AI/OpenHands
