# 产品研发 · 全栈落地交付团队（delivery_squad）

> FDE（Forward Deployed Engineer）/ ADP 交付模式：人到现场、贴着客户真实环境把东西跑起来并交付。
> 这不是一组提示词人设，而是**可被对话页召唤、按席位分派、产物过完成门禁**的执行实体。

## 1. 单一事实源

| 层 | 位置 | 作用 |
| --- | --- | --- |
| 机器可读契约 | [`core/src/agent/contracts/delivery_squad.json`](../../core/src/agent/contracts/delivery_squad.json) | 团队/席位/门禁/升级路径的唯一定义 |
| 契约加载与渲染 | [`core/src/agent/team_contract.rs`](../../core/src/agent/team_contract.rs) | `include_str!` 编入二进制；渲染席位 brief；`teams.contracts.list` 序列化 |
| 席位人设 | [`core/src/agent/expertise.rs`](../../core/src/agent/expertise.rs) | `DELIVERY_SPECIALISTS`：需求分析 / 数据集成 / 交付上线；其余席位复用既有专家档案 |
| 名册解析 | [`core/src/gateway/team.rs`](../../core/src/gateway/team.rs) | `expert_roster` 未命中静态名册时回落契约；`selected_rosters_checked` 合并去重 |
| 成员规格 | [`core/src/orchestration/mod.rs`](../../core/src/orchestration/mod.rs) | `plan_roster` / `roster_specs` 把契约 brief 拼进每个成员的**任务提示** |
| 对话入口 | [`webui/src/composables/chat/orchestration.ts`](../../webui/src/composables/chat/orchestration.ts) | `EXPERT_TEAMS` 注册 `delivery_squad`，出现在团队选择面板 |

契约 JSON 同时是 RPC 返回值：不存在「文档一份、执行一份」的第二套定义。

## 2. 席位与职责边界

| 席位 | 负责 | 明确不做 | 必须产出 | 门禁判定人 |
| --- | --- | --- | --- | --- |
| 需求分析 | 目标用户/场景/范围/验收标准/优先级 | 不写实现、不替架构与测试下技术结论 | 需求简报、范围与非目标、逐条验收标准、里程碑 | 架构设计 + 用户 |
| 架构设计 | 模块边界、接口契约、数据流、选型、拆分 | 不代替前后端写最终实现、不跳过验收标准 | 技术方案、选型权衡、失败/回滚策略、席位任务拆分 | 前端架构 + 后端架构 |
| 前端架构 | 组件边界、状态归属、路由与加载策略 | 不改后端契约、不隐藏未实现状态 | 可运行界面/可合并改动、状态矩阵、接口清单、启动命令 | 测试 |
| 后端架构 | 接口契约、服务分层、数据模型、失败路径 | 不擅自改前端、不做无迁移的表变更、不返回假成功 | 接口实现、错误码契约、迁移脚本、失败与日志说明 | 测试 + 架构设计 |
| 数据集成 | 真实数据源接入、字段映射、口径、幂等 | 不编造数据、不扩散未脱敏数据 | 数据源清单、字段映射、管道/适配器、幂等与校验结果 | 测试 |
| 测试 | 按验收标准设计与执行测试 | 不改需求迁就实现、不把未执行写成通过 | 用例表、可复现命令、执行证据、缺陷清单 | 交付上线 + 用户 |
| 交付上线 | FDE/ADP 现场部署、联调、交接、回滚 | 不未验证就宣称上线、不跳过回滚 | 部署步骤、真实环境联调记录、回滚步骤、已知限制 | 用户 + 测试 |
| 合规审查 | 安全基线与合规条款审查、分级整改 | 不出法律意见、不以最佳实践替代条款 | 资产/边界清单、风险分级、条款出处、整改与复验 | 架构设计 + 用户 |

每席位的完整字段（`not_doing` / `tools` / `acceptance.criteria` / `escalation.triggers` / `escalation.to_human`）见契约 JSON。

## 3. 召唤与执行链路（真实读取路径）

```
对话页选择「产品研发·全栈交付团（FDE/ADP）」
  → orchestrate.run { form: "expert"|"team", teams: ["delivery_squad"], message, sessionKey, confirmed }
  → gateway/orchestrate.rs 同步分支 → team_run_with
  → gateway/team.rs::selected_rosters_checked  （契约 → 8 个 (role, brief)）
  → orchestration::plan_roster → roster_specs   （brief + 专家人设 → 成员任务提示）
  → Team::run_p2p 并行 spawn 子智能体
  → lead 综合 → CompletionGate::evaluate + 产物指纹复核 → 返回 ok / COMPLETION_GATE_BLOCKED
```

也可以直接调 RPC：

```json
// 只读契约（前端/审计核对用）
{ "method": "teams.contracts.list", "params": {} }

// 直接启动团队（同步）
{ "method": "team.run", "params": { "goal": "...", "teams": ["delivery_squad"], "sessionKey": "...", "form": "expert" } }
```

`form=swarm` 走 `team.run.background`，名册同样生效（`teams` 一并移动进后台任务）。

## 4. 验收门禁：谁能判、判据是什么

两级门禁，均对应真实代码：

1. **席位级**（契约声明）：判定人是团队内角色或用户；判据写在各席位 `acceptance.criteria`，随任务提示下发给成员，要求其交付前自检并带证据。
2. **团队级**（真实执行）：[`Orchestrator::finish_dispatch`](../../core/src/orchestration/mod.rs) 调用 `CompletionGate::evaluate`（反幻觉核验 / 非空 / 时间压力 / 敷衍），再经 `reverify_run_products` 复算产物指纹。判据：
   - 声明的交付文件真实存在且可读；
   - 验收记录中的产物在整单收尾前未再变更；
   - 结论带证据（文件路径/行号/命令输出/数值/截图路径）；
   - 未决问题指明接手角色或上报人。

未通过时返回 `ok=false`、`code=COMPLETION_GATE_BLOCKED`，正文追加「完成核验未通过」提示，不会伪装成成功。

## 5. 失败与升级

- 席位内失败：按 `escalation.owner` 交给团队内接手角色（如前端 → 架构设计，测试阻断 → 交付上线）。
- 必须上报给人的：`escalation.to_human` 中的决策点（生产变更授权、停机窗口、客户数据授权、合规红线接受、是否接受带缺陷交付）。
- 环境/凭据类阻塞不由智能体自行绕过：如实报告缺什么、为什么做不了。

## 6. 与既有体系的关系（不另造平行概念）

- 复用 `EXPERT_ROSTERS` 的静态名册、`TRAE_SPECIALISTS` 的专项人设、`team.compositions.*` 的自定义组合；
- 新增的只是**契约层**：席位边界/产出/门禁/升级，以及 3 个交付域专家档案；
- `teams.contracts.list` 是新的只读 RPC，不改变 `team.run` / `orchestrate.run` 的参数形状。

## 7. 当前缺口（如实）

- 对话页团队面板只展示团队名，不展示席位与门禁明细；明细需经 `teams.contracts.list` 或本文档查看。最小接线方案：在 `ChatTeamPicker` 选中项展开时读该 RPC 渲染席位列表（尚未实现）。
- `tools` 是声明面：写入提示并要求成员只用这些工具；真正的工具权限仍由工具注册表与信任档位执行，契约本身不做拦截。
- 团队级门禁是离线核验（文件真实性/产物指纹/证据），不是「客户业务验收」；业务验收仍由用户按席位 `acceptance.criteria` 判定。
- FDE/ADP 的「真实客户环境」取决于外部凭据与网络；缺授权时团队只能交付可复现步骤与已知限制，不能声称已上线。

## 8. 验证记录

单元/接线测试（Rust，离线可复现）：

```
cargo test -p marguerite-core --lib team_contract      # 5 passed：契约加载、字段完整性、席位→专家档案、brief 渲染
cargo test -p marguerite-core --lib delivery_squad      # 4 passed：契约→执行名册→成员任务提示 + RPC 同源 + 席位顺序
cargo test -p marguerite-core --lib agent::expertise    # 9 passed：新增交付域专家可解析且不撞名
cargo test -p marguerite-core --lib gateway::team::roster_tests  # 7 passed：名册合并/未知 id 拒绝等既有行为未回归
```

真实闭环（隔离网关 `127.0.0.1:18797`，独立 `MARGUERITE_DATA_DIR` / `MARGUERITE_CONFIG_DIR` / `OPENSQUILLA_STATE_DIR`）：
`teams.contracts.list` → `team.run { teams: ["delivery_squad"] }`，读数与门禁判定见任务交付说明与
`D:\temp\marguerite-delivery-e2e\team-run-result.json`。
