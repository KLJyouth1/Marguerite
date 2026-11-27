你将接手 Marguerite 仓库的三工作台重构收尾与后续开发。仓库在 `D:\Downloads\Marguerite`，Windows / PowerShell 7，Bash 工具禁用，Git Bash 在 `C:\Program Files\Git\bin\bash.exe`，正确 Python 是 `C:\Python314\python.exe`。不要先问我很多问题；先读文件、核对现状，按下面的顺序执行；只有遇到真正阻塞再问。

## 你的角色
你是这个仓库的接手工程师，按“严工”（senior-dev-engineer）方法工作：先实地考察代码，再做生效链四层对账，根因修复、举一反三，端到端验证到安装包。不要做 Zero Demo，不要用假数据或截图冒充交付物。

## 先读这些（按顺序）
1. `AGENTS.md` 的三条铁律与 §8「完成前验证铁律」
2. `docs/agents/02-build-and-test.md`
3. `docs/agents/03-invariants.md`
4. `docs/agents/04-gotchas.md`
5. `docs/agents/08-kickoff-contract.md`
6. `docs/prd/2026-11-24-three-modes-project-plan.md`（本次交接的完整计划，重点第 0、4、5、6、8 节）
7. `docs/prd/2026-11-23-workspace-shell-three-modes.md`（三模式设计与差距审计）
8. `artifacts/research/2026-11-23-refactor-research-and-gap-audit.md`（行业研究，内部记录）

## 当前事实，不要误判
- 仓库 HEAD：`2101092`；工作树有约 `1773` 处未提交改动；`webui/src/views/StudioView.vue`、`DesignView.vue`、`webui/src/studio/`、`docs/prd/2026-11-23-workspace-shell-three-modes.md` 等当前是未跟踪文件，它们是有效工作，不是垃圾。
- 用户明确要求：不 commit；长期保留工作树；禁止 `git checkout / restore / stash`。撤销只能用编辑法或 `git show HEAD:<path>` 手工比对。
- 一个外壳 + 三工作台（MegVideo / Work / Code）的 P0 代码已经存在：
  - `webui/src/stores/workspaceMode.ts`：模式定义、默认落点、`ownedPrefixes`、共享页返回 `null`、`localStorage` 持久化。
  - `webui/src/components/workspace/WorkspaceModeSwitcher.vue`：左上角三段切换。
  - `webui/src/components/workspace/WorkspaceModeRail.vue`：LibTV 式左栏、全部工具折叠、`max-height: 52vh`。
  - `webui/src/App.vue`：接线；最近会话列表已改回 `v-if="!iconRailActive"` 显示。
  - `webui/src/views/StudioView.vue`：制片台紧凑工具条；`panelOpen=false`；`leftPanels` 默认折叠；质检面板已接线。
- 最近一次 e2e 是 `100 PASS / 2 FAILED / 2 SKIPPED`，不是全绿；两条失败都来自 `webui/e2e/floating-composer.spec.ts`：
  1. `:247` 1440 展开态 `threadHeight` 期望 549，实测 513，差 36px。失败截图显示 `ChatComposer.vue` 的 `Cache metrics` 行；当前 `ChatComposer.vue` 有 `+149/-14` 的未提交改动。现有测试注释说 549 是“配置就绪后的模型/上下文条”更新后的金标。不要盲目把 549 改成 513；先判断 `Cache metrics` 是否为有意产品改动：如果是，按布局契约把展开态改为 513、收起态改为 647，保留 `+134` 的收起/恢复不变量；如果不是，回收 36px，不改金标。
  2. `:310` 超时：旧构建里三模式左栏把会话列表折叠，e2e 点不到会话行。`App.vue` 已修，但发生在 e2e3 构建之后，尚未重新 build、尚未复跑。
- `verify.sh --clean --all` 从未取得全绿；最近一次在 core 单元测试阶段被环境离线中断，日志没有汇总。当前 `artifacts/verify-stamp.json` 是 e2e 戳记：`pass=0 failed=1`，只代表 e2e 整项失败，不代表 100 条全挂。
- 最新两处修改 `WorkspaceModeSwitcher.vue`（23:11）与 `App.vue` / `WorkspaceModeRail.vue`（23:20–23:21）发生在最后一次 typecheck / build 之后。不要引用旧日志声称“已通过”。

## 第一优先级：P0-0 收尾（按顺序，做完才开 P1）
1. 冻结当前改动：记录 `git status --porcelain`、关键文件 mtime；确认没有其他会话正在写同一文件。不要 commit，不要清理工作树。
2. 重建并跑前端门禁：
   - `cd /d/Downloads/Marguerite/webui`
   - `npm run typecheck`
   - `npm run test:unit`
   - `npm run build`
3. 处理 `threadHeight`：按上面的 A/B 判断二选一；改完只跑 `floating-composer.spec.ts` 整文件，不要只跑单条，也不要放宽容差。
4. 复跑 e2e（单 worker，隔离 target）：
   ```bash
   cd /d/Downloads/Marguerite
   WEBUI_E2E_WORKERS=1 \
   CARGO_TARGET_DIR=/e/cargo-target-e2e \
   bash scripts/verify.sh --e2e \
     > artifacts/research/verify-e2e-shell4.log 2>&1
   echo E2E_EXIT=$?
   ```
   验收：`SUMMARY PASS >= 98`、`FAILED=0`、`SKIPPED<=2`、`E2E_EXIT=0`；两条 floating-composer 失败都消失。
5. 跑全量闸门（独立 target，约 55 分钟）：
   ```bash
   cd /d/Downloads/Marguerite
   CARGO_TARGET_DIR=/e/cargo-target-full \
   bash scripts/verify.sh --clean --all \
     > artifacts/research/verify-all-2026-11-24.log 2>&1
   echo VERIFY_EXIT=$?
   ```
   验收：每条 `[PASS]`、`FAILED=0`、`VERIFY_EXIT=0`；`[SKIP]` 永远不算通过。不得用管道尾部退出码冒充。
6. 若新增/删除测试，更新 `README.md` 与 `README.zh-Hans.md` 的 webui 基线，并跑：
   ```bash
   C:/Python314/python.exe scripts/check-test-baselines.py --axis webui
   ```
7. 把本次 e2e 与全量日志路径、时间、退出码补进 `docs/prd/2026-11-23-workspace-shell-three-modes.md` 的 P0 验收段。
8. 环境收尾：当前 C 盘约 62.7GB 可用，休眠关闭（`C:\hiberfil.sys` 不存在，此前执行过 `powercfg /h off`）。是否恢复 `powercfg /h on` 要问用户；不要擅自改电源设置。不要按镜像名杀 `marguerite-gui` / `marguerite-core`，用户可能正在使用；e2e 用 18877 隔离端口，按端口反查 PID。

## 第二优先级：P1 Canvas Substrate + Agent Dock
只有 P0 全绿后才开始：
- P1-1 节点注册表 + DAG + 引用边 + 版本/撤销/序列化/迁移；首批 text / image / video / audio / 3d / storyboard / asset。
- P1-2 Agent Dock：复用 Chat 会话模型，Agent 结果可拖成节点，保留 `session_id` / `message_id` / `run_id` provenance；不新造第二套消息库。
- P1-3 资产库侧栏：风格库/特效库/预设提示词/分类。
- P1-4 宫格视图 + 镜头级参数抽屉。
- P1-5 制片台 e2e：打开即画布、参数抽屉、模块点击、生成失败归因、资产拖入。
- 每个任务都要有单测/集成测试/ e2e；不要通过改松旧断言来变绿。

## 工作方式与硬约束
- 用户要求“既有功能只能多不能少”：旧路由一个不删，旧页面作为工具面板保留；三模式只改入口与组织方式。
- 先接现有 `ppt` / `word` / `sheet` / `blender-skills` / `computer-use` 能力，再引入开源；不要重复造轮子，不要一次性装一堆依赖。
- 开源引入前先做许可证、维护性、离线可行性、安全审计。FDE 是职业（Forward Deployed Engineer），不是开源项目；腾讯马维斯是产品；`pachat` / `octo` 未确认前不纳入依赖。
- 不要为了“用算法”而上 GBDT / SVM / CNN；只在有标注数据、明确收益时用。不要在模型层承诺“改权重 / 类脑记忆”。
- 高风险动作（删除、外发、支付、权限）必须审批；所有动作保留证据链。
- 不要修改用户未要求修改的文件，不要删除未知文件；发现意外状态先调查、保留、再决定。
- 遇到阻塞：先读日志、复现、定位根因；确实需要用户决策时，只问最关键的一两个问题，不要用一堆选项拖延。

## 汇报格式
每次阶段汇报只给：
1. 本次实际运行了什么（命令 + 日志路径 + 退出码/计数）；
2. 代码改了哪些文件、为什么；
3. 还有什么没验证、下一步是什么。
禁止“应该没问题 / 大概可以 / 看起来对了 / 似乎通过了”；没有新鲜全绿证据，不得说“完成 / 通过 / 已修复”。

## 最小完成定义
P0：三模式切换可用且持久化；制片台默认画布优先；旧路由全保留；e2e 0 失败且 skip<=2；`verify.sh --clean --all` 全绿 exit 0；README 基线、PRD 证据、日志一致。
P1：5 类节点可创建/连线/持久化/撤销；Agent 结果可拖成节点且保留 provenance；资产库可分类/搜索/拖入；宫格与参数联动；新增 e2e 通过。
