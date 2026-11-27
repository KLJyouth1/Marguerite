# Marguerite 三工作台收尾与增量改进设计

> 日期：2026-11-24
> 状态：设计已确认，进入实施
> 依据：用户提供的 10 份交接/改进文档，以及当前工作树的源码核对
> 实施约束：不 commit；不清理工作树；禁止 `git checkout / restore / stash`；旧路由与旧能力不删除

## 1. 目标

把现有“一个外壳、三工作台”从“代码已存在但验收未闭环”推进到“契约一致、缺陷可复现、证据可复核”的可交付状态。本轮先完成 P0 收尾；P1 Canvas Substrate、Agent Dock、资产库等只在 P0 全绿后启动，不并行抢跑。

## 2. 已核对的代码事实

### 2.1 已存在，不应重复建设

- `webui/src/stores/workspaceMode.ts`：MegVideo / Work / Code 三模式、默认落点、持久化、启动路由校正。
- `webui/src/components/workspace/WorkspaceModeSwitcher.vue`：左上角三段切换。
- `webui/src/components/workspace/WorkspaceModeRail.vue`：LibTV 式模式左栏、“全部工具”折叠、限高滚动。
- `webui/src/App.vue`：切换器与模式左栏已接线；最近会话在非图标栏模式显示。
- `webui/src/views/StudioView.vue`：紧凑工具条、默认关闭参数抽屉、质检面板接线。
- `webui/src/stores/activeMode.ts`、`core/src/mode/mod.rs`、`core/src/domain/mod.rs`：3×3 Agent 强度与运行时模式派生。
- `pyengine/src/opensquilla/identity/`：系统提示模板、persona、补丁证据协议与 finalize evidence gate。
- `bench/`：隔离配置/数据/目录、真实 RPC、工具/子 Agent/产物证据、基线与复跑汇总框架。
- `ChatView.vue`：流内 composer dock、用量脚注、证据条、plan-run/escalation/pending queue 等已存在。
- `ExpertCenterView.vue`：专家网格与 `mode.spec` 失败隔离已存在。

### 2.2 确定存在的契约缺陷

`workspaceModeForPath()` 已把 `/chat`、`/artifacts`、`/market`、`/capabilities-hub`、`/settings`、`/account` 定义为共享页并返回 `null`，但 Work 与 Code 的 `ownedPrefixes` 仍包含 `/chat` 或 `/capabilities-hub`。`ownsPath()` 又直接使用 `ownedPrefixes`，导致从共享页切换到另一模式时可能不导航。

这不是“文档说法不一”，而是同一 store 内两条规则互相矛盾，必须有回归测试锁定。

### 2.3 尚需实测判定的布局问题

`webui/e2e/floating-composer.spec.ts` 的 1440×900 金标为展开 549、收起 683。2026-11-24 隔离网关先读到展开 513；单变量隐藏新增 `.chat-delivery-squad` 后，composer 从 266 降至 230、thread 从 513 回到 549，三档视口一致。根因是带文字快捷键在 704px 内容列中挤出第二排工具簇。修复保留该能力但固定为 30px 图标控件，继续由 `aria-label`/`title` 表达完整含义；隐藏规则只作用于 `.chat-delivery-squad__label`，不得匹配 `Icon` 的根节点。回归测试同时断言图标可见、文字隐藏和按钮宽 30px；因此保留 549/683 金标、134px 让位差及全部几何不变量，不通过刷新数字掩盖回归。

## 3. 核心契约

### 3.1 两条模式轴互不派生

| 轴 | 取值 | 职责 | 禁止 |
|---|---|---|---|
| 产品工作台 | `megvideo / work / code` | 导航外壳、默认工作面、模式左栏 | 改写 Agent 强度或系统提示 |
| Agent 强度/工作方式 | `minimal / standard / extreme` × `ask / plan / doit` | 运行时推导、预算与协作形态 | 被工作台切换隐式覆盖 |

工作台模式暂时保持纯导航状态。把 `megvideo/work/code` 注入系统提示需要独立 spec、稳定前缀设计、缓存影响评估与端到端证据，本轮不做。

### 3.2 共享页规则

- 共享页可出现在任意模式左栏，但 `workspaceModeForPath(sharedPath) === null`。
- 共享页不属于任何 `ownedPrefixes`；`ownsPath(sharedPath, anyMode) === false`。
- 从共享页切换到另一模式时，必须导航到目标模式 `defaultRoute`。
- 点击当前已激活模式仍为 no-op，不把用户从共享页弹回默认页。
- 深链接保留；`/control/` 基路径下的现有 e2e 契约不变。

### 3.3 路由与能力保留

三模式只改变入口与组织方式：

- 不删除旧路由。
- 不把旧页面降级为不可达占位。
- 共享页通过“全部工具”或模式项继续可达。
- 不改变回环监听、网关端口策略、主题令牌或品牌资产。

## 4. 本轮范围

### P0-0：收尾（本轮实施）

1. 冻结并记录当前工作树与关键文件指纹。
2. 新鲜执行 `npm run typecheck`、`npm run test:unit`、`npm run build`。
3. 为共享页归属矛盾补失败测试，再修 `workspaceMode.ts`。
4. 用 `verify.sh --e2e` 的真实隔离网关复跑确定性子集。
5. 根据新构建的 `threadHeight` 读数完成 A/B 修复，整文件复跑 `floating-composer.spec.ts`。
6. 单 worker、隔离 target 复跑完整 e2e。
7. 独立 target 执行 `bash scripts/verify.sh --clean --all`。
8. 若测试数量变化，同步 README 中英文 webui 基线，并将本次单测日志传给 `scripts/check-test-baselines.py --axis webui --webui-log <本次单测日志>`。
9. 把复验时间、退出码、通过/失败/跳过计数写入三模式 PRD 的 P0 验收段；原始日志只存本机忽略目录，不在随仓库发布的文档中引用其路径。

### P1+：后续独立切片（本轮不实施）

- Canvas Substrate：节点注册表、DAG、引用边、版本/撤销/序列化/迁移。
- Agent Dock：复用 Chat 会话模型，结果拖成节点并保留 provenance。
- 资产库侧栏、宫格视图、镜头级参数抽屉。
- 编译式知识层、知识卡、混合检索与 Lint。
- Work 办公生产线、Code 工程闭环、3D/视频高级能力。
- Chat 最近项目条、Expert Center 错误恢复与功能分段等 UI 减噪项，作为 P0 全绿后的独立 bounded slice 评审。

## 5. 非目标

- 不重建三模式外壳。
- 不新建第二套消息库或会话模型。
- 不把工作台模式与 Agent 强度合并。
- 不引入未经许可证、维护性、离线可行性与安全审计的开源依赖。
- 不把真实模型 bench 依赖外部凭据的检查硬塞进离线 `--all` 门禁。
- 不通过修改金标、放宽断言、跳过检查来制造绿色。
- 不 commit、不 reset、不 stash、不 clean、不杀用户可能正在使用的进程。

## 6. 风险与对策

| 风险 | 判据 | 对策 |
|---|---|---|
| 工作树包含大量他人/历史未提交改动 | `git status --porcelain` 约 1776 项 | 只编辑明确目标文件；记录修改前后 diff；不清理、不提交 |
| 并发 Cargo/verify 互相锁 target 或杀 e2e 网关 | 构建锁、端口被占、门禁异常终止 | e2e 使用 `/e/cargo-target-e2e`；全量使用 `/e/cargo-target-full`；串行运行 verify |
| 旧构建造成假红/假绿 | dist、二进制时间早于源码 | `verify.sh --e2e` 自带重建；全量使用 `--clean` |
| 把环境失败当产品回归 | 网关未启动、端口拒绝连接 | 先确认启动链与日志；只有真实页面读数才进入 A/B |
| 测试金标被实现反向绑架 | 只改期望值 | A/B 必须有产品意图与几何不变量证据 |
| `[SKIP]` 被计成通过 | 汇总含 SKIPPED | 完成声明只接受全 `[PASS]` 且 exit 0 |

## 7. 验收标准

### P0 功能验收

- 三模式切换可用并持久化。
- `/chat`、`/artifacts`、`/market`、`/capabilities-hub` 等共享页保持中性。
- 从共享页切换模式会落到目标默认页；点击当前模式不跳转。
- 旧路由与旧能力保留。
- 制片台默认画布优先，参数抽屉默认关闭。
- composer 在文档流内，`dock.top == thread.bottom`，列宽/列左不因收起改变，thread 增量等于 composer 让出的高度。
- 交付团快捷键宽 30px，图标可见、换行文字隐藏，`aria-label`/`title` 与点击能力保留。

### P0 证据验收

- WebUI typecheck、unit、build 均有本次日志与 exit 0。
- e2e：`PASS >= 98`、`FAILED = 0`、`SKIPPED <= 2`、`E2E_EXIT = 0`。
- `floating-composer.spec.ts` 整文件通过，不允许只跑单条。
- `verify.sh --clean --all`：每条 `[PASS]`、`FAILED = 0`、`VERIFY_EXIT = 0`；任何 `[SKIP]` 都不算通过。
- PRD、README 基线、日志与代码一致。

## 8. 验证策略

1. **先红后绿**：共享页归属测试必须在修复前失败。
2. **整文件验证**：布局修复后跑 `floating-composer.spec.ts` 当前的 6 条，不挑单例；该文件后续新增用例也必须纳入，其他 e2e 文件由确定性子集与未纳管清单单独说明。
3. **真实启动链**：e2e 必须由 `verify.sh --e2e` 启动隔离网关与端口 18877。
4. **全量清洁验证**：独立 target 运行 `--clean --all`，退出码直接采集，不经管道。
5. **证据落盘**：原始日志写入本机忽略目录；随仓库发布的文档只记录命令、时间、退出码与三态计数，交付说明区分“已实测 / 只做静态核验 / 未验证”。
