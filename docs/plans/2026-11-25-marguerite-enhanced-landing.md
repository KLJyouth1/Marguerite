# Marguerite 增强版落地方案（2026-11-25）

> 依据：豆包会话《Marguerite项目全面改进与落地》全文、`docs/design/2026-11-25-cognitive-control-plane.md`、`Marguerite项目改进方案执行_2026-11-25_13-20.md`（16 MB 执行记录）、两份 zcode 会话分享，以及当前工作树（HEAD `2101092`，约 1830 处未提交改动）。
> 性质：**执行方案，不是完成证明**。本文把「已落地」「还缺」「本轮做什么」分开写；没有新鲜证据的条目标为路线，不冒充已实现。
>
> **落地状态（2026-11-25 14:55）**：P0-1 跨模式 Agent Dock 已落地（`webui/src/components/shell/AgentDock.vue` + `App.vue` 挂载 + 六语言文案），定向单测 4/4 通过，`npm run typecheck` 退出码 0。P0-2 门禁收口、P1 认知控制面 P0、P2 注意力/压缩接线均未开始。

## 0. 一句话结论

上一轮已经把「画布优先 + 灵动岛 + 悬浮对话 + 拉片/资产内置」做进了制片台，也把「工作账本」接到了对话页；现在缺的不是再画一套 UI，而是三根收口：

1. **跨模式同屏对话**：Work / Code 工作台没有常驻智能体入口，只有 `/chat` 与 `/studio` 有。
2. **认知控制面 P0**：`Harness` 门面仍没有生产调用点，机制没有具名开关与台账打标，无法做「只差一个开关」的对照。
3. **验证收口**：最近一次全量门禁是 `61 PASS / 4 FAIL`，不是全绿；在拿到新证据前不能说「整个项目已落地」。

## 1. 证据与现状

| 能力 | 当前事实 | 证据 | 判定 |
|---|---|---|---|
| 制片台画布优先 | 画布铺满工作区，工具与对话浮在画布上，不再占栅格 | `webui/src/views/StudioView.vue` 的 `studio-stage` 模板与注释 | 已落地 |
| 灵动岛六工具 | 剧本 / 工作流 / 连续性 / 拉片 / 资产 / 参数收进一枚胶囊，互斥开合 | `StudioView.vue` 的 `islandTools`、`studio-island` | 已落地 |
| 悬浮 AI 对话 | 默认是底部胶囊，点开浮成对话卡片；草稿与消息不丢 | `StudioView.vue` 的 `studio-ask` / `studio-ai`、`StudioCopilotPanel.vue` | 已落地 |
| 拉片与资产内置 | 拉片、资产均为画布上的底表，不再单独占页 | `StudioBreakdownPanel.vue`、`StudioAssetLibrary.vue`、`studio-sheet` | 已落地 |
| 工作账本 P1 | 回合收口投影五槽账本，`harness.working_ledger` 只读暴露，对话页默认折叠显示 | 设计文档 §5.1；`core/src/harness/working_ledger.rs`；`WorkingLedgerStrip.vue` | 已落地（仅收口投影一次） |
| 跨模式对话 | `/chat` 有主输入框与 SideChat，`/studio` 有 Copilot；`/task`、`/editor` 没有任何常驻对话入口 | `TaskWorkspaceView.vue`、`WorkspaceEditorView.vue` 内无 SideChat/Copilot 引用 | **缺口** |
| 顶栏与状态口径 | 运行态、上下文用量、连接态仍有多处重复口径 | 旧方案文档第四部分与 13:20 执行记录 | 待收口 |
| Harness 可达性 | `Harness::new` 除自身单测外，只在 `harness_rpc.rs` 读默认配置用于展示 | 设计文档 §2 D1 | **缺口（P0）** |
| 上下文压缩接线 | `compaction.rs` 已有执行层与记录类型，但未作为主路径执行者 | zcode 记忆研究报告；`core/src/context/compaction.rs`、`middle_truncate.rs` | 待核实后接线 |
| 全量门禁 | 13:20 记录：61 PASS / 4 FAIL / 0 UNVERIFIED，exit 1 | 执行记录末尾与 `artifacts/research/libtv-verify-all-final-20261125-0820.log` | **未全绿** |

> 关键判断：UI 不是本轮从零开始的重点。再把 Studio 重写一遍，只会覆盖上一轮已经验证过的成果；本轮应补「入口」与「脊柱」。

## 2. 增强版目标：一个外壳、三种工作台、一条智能体脊柱

### 2.1 三条设计原则

1. **复用优先**：不新增第二套对话、第二套画布、第二套记忆。跨模式对话复用 `SideChatPanel` + `useSideChatSession`；制片台继续用 `StudioCopilotPanel`。
2. **一条脊柱**：所有工作台的对话最终都走同一个 `chat.send` 会话模型；工作台只决定「在哪里显示」，不复制后端逻辑。
3. **证据先于收益**：每个机制先有名字、开关、台账标记，再谈它有没有用；没有对照记录不写收益数字。

### 2.2 目标形态

```text
┌──────────────────────── 一个外壳（App.vue） ────────────────────────┐
│  模式切换：MegVideo / Work / Code（已有）                              │
│                                                                      │
│  MegVideo：画布 + 灵动岛 + 悬浮 Copilot（已有）                        │
│  Work    ：任务工作台 + 常驻 Agent Dock（本轮补）                      │
│  Code    ：编辑器工作台 + 常驻 Agent Dock（本轮补）                    │
│                                                                      │
│  共同底座：chat.send / 审批 / 工作账本 / 记忆前缀 / 门禁               │
└──────────────────────────────────────────────────────────────────────┘
```

## 3. 工作流与优先级

### P0-1 跨模式 Agent Dock（本轮落地）

**问题**：用户切到 Work 或 Code 后，想追问一句必须跳回 `/chat`，上下文与页面都断了。

**做法**：
- 新增 `webui/src/components/shell/AgentDock.vue`：右下角浮动胶囊，点开为 380px 对话卡片；内部直接复用 `SideChatPanel`。
- 在 `App.vue` 的 `.app-workspace` 层挂载；`/chat`（已有主输入框）与 `/studio`（已有 Copilot）不重复显示；`/task`、`/editor` 及其他非对话工作页显示。
- 展开状态写 `localStorage`，刷新后保持；移动端（≤768px）改为底部通栏，避免遮挡。
- 不新增后端 RPC，不改 `chat.send`，不复制审批逻辑。

**验收**：
- `npm run typecheck` 退出码 0。
- `AgentDock` 定向单测通过：默认收起、点开渲染、持久化、关闭。
- 1440 / 768 / 375 三档不溢出；`/chat` 与 `/studio` 不出现重复入口。

### P0-2 门禁收口（下一刀）

**问题**：上一轮末态 4 项红，且都来自并发会话的在途改动；不修掉就不能声称「整个项目落地」。

**做法**：
1. 先跑 `bash scripts/verify.sh --fast` 摸当前红绿，不引用旧日志。
2. 逐项定位：`cli_anything.rs` clippy、静默 catch、README 测试基线、computer-use/settings E2E 计数。
3. 每修一项只跑对应定向检查；全部收口后再跑 `--clean --all`。

**验收**：`--clean --all` 每条 `[PASS]` + exit 0；`[SKIP]` 不计入通过。

### P1 认知控制面 P0（可达性）

**问题**：设计文档写得很完整，但 `Harness` 没有生产构造点，机制无法对照。

**做法**：
1. 给 `Harness` 门面一个真实调用点，或在 `check_wiring_claims.py` 明确登记为「未接线」并让门禁可追踪。
2. 新增 `harness.profile`：账本 / 重锚 / 独立复核 / 工具预览各一项具名开关。
3. 运行台账每条记录打上「本次开了哪些机制」的标记。
4. 把「账本每批工具后重投影」列为第一个待测机制。

**验收**：生产路径能观察到一次带机制标记的 run；摘掉调用点时门禁判红。

### P2 注意力与上下文

- `AttentionBudget`：记忆、知识库、账本、交接、工具预览各给上限，记录上限 / 实际 / 截断原因。
- 工具结果落盘预览：超阈值输出存盘，上下文只留预览与路径。
- 压缩执行层接线：先核实 `compaction.rs` 的 `#[cfg(test)]` 边界与 `middle_truncate` 的真实调用链，再做最小接线；不得直接替换主路径。

**验收**：每轮能回答「注意力花在哪」；稳定前缀回合内哈希不变；压缩前后有可回放记录。

### P3 制片台纵深

- 工作流真实接线：节点执行、失败重试、产物回填，不只画边。
- 3D / Stage：当前只有 2D 俯视投影，3D-BOX 未实现；先定数据模型再接渲染。
- 资产与拉片的跨项目复用：先做只读索引，不做自动改写。

## 4. 本轮落地切片：Agent Dock

### 4.1 改动面

| 文件 | 改动 |
|---|---|
| `webui/src/components/shell/AgentDock.vue` | 新增浮动对话坞；复用 `SideChatPanel` |
| `webui/src/components/shell/AgentDock.test.ts` | 新增定向单测 |
| `webui/src/App.vue` | 挂载 Agent Dock，按路由排除 `/chat`、`/studio`、无壳路由 |
| `webui/src/locales/{zh-Hans,en,ja,fr,es,de}.json` | 新增 `shell.agentDock` 四项文案 |

### 4.2 落地记录

- 新增 `webui/src/components/shell/AgentDock.vue`：浮动胶囊 + 对话卡片，内部复用 `SideChatPanel`；展开状态写 `marguerite.agent-dock.open.v1`。
- `webui/src/App.vue`：`showAgentDock = !isChatRoute && !isStageRoute && !isShelllessRoute`，在 `.app-workspace` 内挂载。
- 六语言新增 `shell.agentDock` 四项文案；同时补齐 `StudioCanvas` 已引用但缺失的 12 个 `studio.canvas.wire*` / `studio.notice.firstFrameUnlinked` 文案，使 `check-i18n` 恢复全语言键对齐。
- 新增 `webui/src/components/shell/AgentDock.test.ts`：默认收起、点开渲染并传入主会话键、头部收起并持久化、localStorage 打开态恢复、Esc 收起、localStorage 不可用降级，共 4 例。

### 4.3 不做什么

- 不改 `ChatView.vue`（278 KB，且正被其他会话修改）。
- 不复制 `SideChatPanel` 的会话/审批逻辑。
- 不在 `/chat`、`/studio` 叠加第二个入口。
- 不把 Agent Dock 说成「认知控制面已落地」。

## 5. 验证协议

本轮必须取得：

```bash
cd webui
npm run typecheck
npx vitest run src/components/shell/AgentDock.test.ts
```

本轮实测：

- `npm run typecheck` → 退出码 **0**；`check-architecture` 全段通过，`vue-tsc --noEmit` 无报错。
- `npx vitest run src/components/shell/AgentDock.test.ts` → **4 passed / 0 failed**，退出码 0。

全量门禁 `bash scripts/verify.sh --clean --all` **本轮不跑**，原因是工作树有 1830 处未提交改动且上一轮已知 4 项红；在 P0-2 收口前，任何「全绿」声明都不成立。

## 6. 风险与边界

- **并发写**：工作树长期有大量未提交改动；本轮只新增文件与在 `App.vue` 做最小挂载，不触碰正在被改的 `ChatView.vue`、`RightSidebar.vue`。
- **入口重复**：Agent Dock 必须按路由排除 `/chat` 与 `/studio`，否则同一屏出现两个对话入口。
- **会话键为空**：Work / Code 路由没有 `?session=` 时，`SideChatPanel` 会落到默认 agent 的侧键；这是现有 composable 的既有行为，不在本轮改。
- **移动端遮挡**：小屏改为底部通栏，并抬到 `AppStatusBar` 之上；需要实机截图复核。

## 7. 下一刀建议

1. 先做 P0-2 门禁收口，拿到一次真正全绿的证据。
2. 再做 P1 `harness.profile` + 台账打标；这是「提高智能体能力」里唯一能产生对照数据的一步。
3. 最后做 P2 压缩接线与 `AttentionBudget`，不要在门禁未绿时动主循环。