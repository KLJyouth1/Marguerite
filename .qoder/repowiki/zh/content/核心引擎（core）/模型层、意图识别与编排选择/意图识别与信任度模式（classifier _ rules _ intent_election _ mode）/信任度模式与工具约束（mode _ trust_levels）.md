# 信任度模式与工具约束（mode / trust_levels）

<cite>
**本文引用的文件**
- [core/src/mode/mod.rs](file://core/src/mode/mod.rs)
- [core/src/gateway/mode.rs](file://core/src/gateway/mode.rs)
- [core/src/mode/spec.rs](file://core/src/mode/spec.rs)
- [core/src/mode/capability_profile.rs](file://core/src/mode/capability_profile.rs)
- [core/src/mode/persist.rs](file://core/src/mode/persist.rs)
- [core/src/mode/modes/plan.yaml](file://core/src/mode/modes/plan.yaml)
- [core/src/mode/modes/agent.yaml](file://core/src/mode/modes/agent.yaml)
- [core/src/mode/modes/ensemble.yaml](file://core/src/mode/modes/ensemble.yaml)
- [core/src/mode/modes/bloom.yaml](file://core/src/mode/modes/bloom.yaml)
- [core/src/mode/modes/omni_transcend.yaml](file://core/src/mode/modes/omni_transcend.yaml)
- [core/src/agent/runtime.rs](file://core/src/agent/runtime.rs)
- [core/src/agent/multi_strategy.rs](file://core/src/agent/multi_strategy.rs)
- [core/src/guard/trust.rs](file://core/src/guard/trust.rs)
- [core/src/governance/mod.rs](file://core/src/governance/mod.rs)
- [core/src/governance/completion_gate.rs](file://core/src/governance/completion_gate.rs)
- [config.yaml](file://config.yaml)
</cite>

## 目录

1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [关键组件详解](#关键组件详解)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障诊断指南](#故障诊断指南)
9. [结论](#结论)

## 引言

Marguerite 的“信任度旋钮”是一套把“用户想放多宽的权限”变成机器可执行门控的子系统。它由三层组成：

1. **模式层（mode）**：定义 `Plan / Agent / Ensemble / Bloom / OmniTranscend` 五种运行时执行档位，决定哪些工具可被调用、哪些需人工确认、哪些被拒绝。
2. **信任层（guard/trust + mode/spec）**：按“工具 × 模式 × 会话”记录授权记忆，并在计划门禁和产出核验环节提供数值化门槛。
3. **治理层（governance）**：执行前的 `PlanGate`（宪法裁决）与执行后的 `CompletionGate`（反幻觉 + 产物核验）共同构成闭环。

需要特别指出：**仓库内不存在名为 `trust_levels.rs` 的独立文件**。关于不同模式的信任级别映射，实际集中在以下三个位置：

- `core/src/guard/trust.rs`：`TrustLevel::Low / Medium / High` 三级，用于“工具 × 模式 × 会话”的信任记忆与免确认；
- `core/src/mode/spec.rs` + `modes/*.yaml`：每种模式的 `risk_level`、`approval_policy`、`allowed_tools/denied_tools`、`bloom.privileges.auto_approve/skip_permissions`，即“该模式下默认信任程度如何”；
- `core/src/mode/mod.rs` 与 `mode_denies_tool`：真正生效的硬门控口径，尤其是 `Plan` 对写类工具的无条件拒绝。

此外，文档目标中提到的 `plan_allowed` / `artifact_verify` 在源码中的准确对应物是：

- 计划侧：`core/src/governance/mod.rs` 中的 `PlanGate`（职责为“用宪法 + 已注册工具集合裁决计划”，返回 `GateDecision`，其判断入口为 `evaluate`），以及 `ModeManager::gate` 对 Plan 分支的 Deny/Confirm/Allow 决策；
- 完成侧：`core/src/governance/completion_gate.rs` 中的 `CompletionGate::evaluate`（综合评估并输出 `CompletionVerdict`，其中包含 `allowed` 字段，可被上层作为“是否放行完成”的依据）。

由于这两个符号在不同路径中以方法或结构体字段形式出现，后文会以实现位置为准引用，不引入不存在的全局函数名。

## 项目结构

信任度旋钮相关文件分布在 core crate 的 mode、agent、guard、governance 四个命名空间下：

```mermaid
graph TB
    A["配置与启动<br/>config.yaml<br/>persistence/config"] --> B["持久化与恢复<br/>core/src/mode/persist.rs"]
    B --> C["运行时模式槽位<br/>core/src/mode/mod.rs<br/>RUNTIME_MODE / runtime_mode()"]
    C --> D["规格声明<br/>core/src/mode/spec.rs<br/>ModeSpec / ApprovalPolicy"]
    D --> E["内置 YAML 规格<br/>modes/plan.yaml<br/>agent.yaml<br/>ensemble.yaml<br/>bloom.yaml<br/>omni_transcend.yaml"]
    C --> F["工具准入<br/>mode_denies_tool / gate"]
    D --> G["能力画像<br/>capability_profile.rs"]
    H["Agent 运行时<br/>runtime.rs"] --> I["工具发现与过滤<br/>tool_schema.rs"]
    I --> F
    H --> J["审批与信任<br/>guard/trust.rs"]
    C --> K["网关 RPC<br/>gateway/mode.rs"]
    C --> L["多策略并行<br/>agent/multi_strategy.rs"]
    M["治理双闭环<br/>governance/mod.rs"] --> N["完成门禁<br/>completion_gate.rs"]
    O["AgentRuntime / SessionContext<br/>会话上下文"] --> H
```

**图示来源**
- [core/src/mode/mod.rs:300-620](file://core/src/mode/mod.rs#L300-L620)
- [core/src/mode/persist.rs:1-120](file://core/src/mode/persist.rs#L1-L120)
- [core/src/gateway/mode.rs:1-90](file://core/src/gateway/mode.rs#L1-L90)
- [core/src/mode/spec.rs:1-120](file://core/src/mode/spec.rs#L1-L120)
- [core/src/agent/runtime.rs:1-80](file://core/src/agent/runtime.rs#L1-L80)

**章节来源**
- [core/src/mode/mod.rs:1-100](file://core/src/mode/mod.rs#L1-L100)
- [core/src/gateway/mode.rs:1-90](file://core/src/gateway/mode.rs#L1-L90)
- [config.yaml:1-36](file://config.yaml#L1-L36)

## 核心组件

### ModeKind 枚举与语义

`ModeKind` 是进程级“运行时执行档位”，也是所有工具准入判断的第一张事实表。它包含五个值：

| 枚举成员 | YAML 文件名 | 用户定位 | 追加工具能力语义 | 是否允许撤回 |
|---|---|---|---|---|
| `Plan` | `plan.yaml` | “只读探索” | 只允许查阅、搜索、静态分析；`is_write_class` 命中 `Write / ExecWrite / Desktop` 或 `plan.yaml` 的 `denied_tools` 一律拒绝 | 不允许，Plan 是纯静态规划档 |
| `Agent` | `agent.yaml` | “交互审批（默认）” | 白名单为空 → 允许全部候选；但写/执行/网络/桌面走 `ApprovalAction::Confirm` | 可按用户在确认卡上授予的 `TrustLevel` 跳过确认 |
| `Ensemble` | `ensemble.yaml` | “受控强编排” | MAX+YOLO 融合：`auto_approve=true` 驱动免确认，仅桌面控制经 `skip_permissions` 判定 | 锚定未启用（`anchoring.enabled=false`），无三阶段晋升/撤回语义 |
| `Bloom` | `bloom.yaml` | “统一强编排” | 锚定冷启动 → PTC → 单调扩展至全工具面；`auto_approve=true`，桌面控制默认 Confirm | 锚定期可追加工具，不可撤回（`anti_patterns` 明确禁止中途替换） |
| `OmniTranscend` | `omni_transcend.yaml` | “全谱超模” | S1→S5 五段渐进，工具面单调扩展；`thinking_depth=4, verification_passes=4, auto_revert_max=3` | 同样遵循“只加不撤”的红线 |

关键点：

- `mode_denies_tool(kind, tool)` 当前**只有 `Plan` 分支生效**，其余模式默认不放过白名单拦截前都进入 Allow/Confirm 分支；
- `enforced` 含义不是“黑名单式拒绝”，而是“Plan 是唯一强制只读”的模式；其他模式的限制主要来自 `allowed_tools`/`denied_tools` 清单、`approval_policy` 以及 `bloom.privileges`。

**章节来源**
- [core/src/mode/mod.rs:300-440](file://core/src/mode/mod.rs#L300-L440)
- [core/src/mode/mod.rs:444-750](file://core/src/mode/mod.rs#L444-L750)
- [core/src/mode/modes/plan.yaml:1-53](file://core/src/mode/modes/plan.yaml#L1-L53)
- [core/src/mode/modes/ensemble.yaml:1-51](file://core/src/mode/modes/ensemble.yaml#L1-L51)
- [core/src/mode/modes/bloom.yaml:1-85](file://core/src/mode/modes/bloom.yaml#L1-L85)
- [core/src/mode/modes/omni_transcend.yaml:1-81](file://core/src/mode/modes/omni_transcend.yaml#L1-L81)

### 锚定阶段的追加工具约束

锚定阶段来自 Bloom 规格中的 `anchoring`：

| 锚定参数 | 作用 | 是否在 bloom.yaml / omni_transcend.yaml 中存在 |
|---|---|---|
| `enabled` | 是否启用锚定冷启动 | 二者均为 `true` |
| `prefix_gate` | 首块文本前缀门控家族（`deepseek`） | 二者均为 `deepseek` |
| `minimal_tools` | 锚定期最小工具集：`bash_persistent` + `str_replace_editor` | 二者一致 |
| `ptc_tool` | 晋升后 PTC 单一工具 | `run_code` |
| `fallback_steps` | 兜底晋升步数 | `4` |
| `message_sources` | 直通模型的消息源白名单 | `[user, goal]` |
| `bootstrap_max_tokens` | 首轮输出预算压住触发窗 | `bloom` 为空、Omni 为 `1024` |
| `promote_after_first_response` | 无工具首轮自动晋升 | 二者均为 `true` |

锚定期的行为可以概括为：

1. 若 `enabled=false`（如 `Ensemble`），直接走扁平强编排，不进入锚定；
2. 若启用，则首轮仅暴露 `minimal_tools`；
3. 首块文本经 `prefix_gate` 判定是否立即晋升；
4. 通过晋升进入 PTC 后激活 `ptc_tool`，之后再按需单调扩展；
5. **中途不允许回退到更小工具集**——`plan.yaml`、`bloom.yaml`、`omni_transcend.yaml` 的 `anti_patterns` 都明文禁止中途替换工具面；
6. 锚定期的“只允许追加工具、不允许撤回”由 `spec.rs` 的 `BloomAnchoringSpec` 声明 + `mode_spec()` 暴露给前端 + `anti_patterns` 提示约束三方共同保证，而不是一个单独的 boolean。

**章节来源**
- [core/src/mode/spec.rs:1-120](file://core/src/mode/spec.rs#L1-L120)
- [core/src/gateway/mode.rs:40-120](file://core/src/gateway/mode.rs#L40-L120)
- [core/src/mode/modes/ensemble.yaml:1-51](file://core/src/mode/modes/ensemble.yaml#L1-L51)
- [core/src/mode/modes/bloom.yaml:1-85](file://core/src/mode/modes/bloom.yaml#L1-L85)
- [core/src/mode/modes/omni_transcend.yaml:1-81](file://core/src/mode/modes/omni_transcend.yaml#L1-L81)

### trust level 的数值映射

仓库里没有 `trust_levels.rs`，对应的“信任级别数值映射”拆成两类：

**第一类：工具调用层面的 `TrustLevel`（`core/src/guard/trust.rs`）**

| 枚举值 | wire 值 | 中文标签 | 落盘 | 跨会话有效 | 匹配范围 |
|---|---|---|---|---|---|
| `Low` | `low` | 记忆授权 | 是 | 是 | 任意参数或参数指纹 |
| `Medium` | `medium` | 会话信任 | 否 | 否（仅授予时的 `session`） | 同会话 + 同工具 + 可选同模式 |
| `High` | `high` | 永久信任 | 是 | 是 | 同工具 + 可选同模式 |

匹配条件由 `TrustEntry::matches` 给出：工具名等于 `*` 或被授与的工具、模式限定匹配（`None` = 全局）、`Medium` 必须同会话、过期时间未到、参数指纹一致（`None` 表示不绑定参数）。

**第二类：模式本身的信任/风险等级（`core/src/mode/spec.rs` + `modes/*.yaml`）**

| 模式 | `risk_level` | `approval_policy.mutating/exec_write/network/desktop` | `bloom.privileges.auto_approve` | `bloom.privileges.skip_permissions` |
|---|---|---|---|---|
| `Plan` | `low` | 全部 `confirm` | 未启用（Plan 不走 bloom 分支） | — |
| `Agent` | `medium` | 全部 `confirm` | 未显式配置 | 未显式配置 |
| `Ensemble` | `high` | 全部 `allow` | `true` | `false` |
| `Bloom` | `high` | 全部 `allow` | `true` | `false` |
| `OmniTranscend` | `high` | 全部 `allow` | `true` | `false` |

这里体现了两个容易混淆的点：

1. `Ensemble/Bloom/OmniTranscend` 的 `approval_policy` 虽然全是 `allow`，但 `ModeManager::gate` 中对 `ToolClass::Desktop` 单独处理——即使 `auto_approve` 为真，桌面控制仍会回到 `approval_policy.desktop` 分支；
2. `Ensemble` 的 `bloom` 段里 `anchoring.enabled=false`，因此它的“强编排”没有锚定冷启动；`Bloom` 与 `OmniTranscend` 都有完整 `anchoring`，且 Omni 的 `thinking_depth=4, verification_passes=4, auto_revert_max=3, max_swarm_shards=13, budget_tokens=160000, max_iterations=24` 数值更高。

**章节来源**
- [core/src/guard/trust.rs:1-160](file://core/src/guard/trust.rs#L1-L160)
- [core/src/mode/spec.rs:1-220](file://core/src/mode/spec.rs#L1-L220)
- [core/src/mode/mod.rs:604-760](file://core/src/mode/mod.rs#L604-L760)
- [core/src/mode/modes/ensemble.yaml:1-51](file://core/src/mode/modes/ensemble.yaml#L1-L51)
- [core/src/mode/modes/bloom.yaml:1-85](file://core/src/mode/modes/bloom.yaml#L1-L85)
- [core/src/mode/modes/omni_transcend.yaml:1-81](file://core/src/mode/modes/omni_transcend.yaml#L1-L81)

### PlanGate 与 CompletionGate 的行为差异

`PlanGate` 的职责是“用宪法 + 已注册工具集合裁决计划”。它接收 `ProposedPlan`（含 `id / summary / actor / actions`），由内部 `Constitution` 做规则评估，再依据是否存在严重违规设置 `requires_human_gate`，返回值 `GateDecision` 携带 `approved`、`violations`、`requires_human_gate`。它本身不提供 `plan_allowed` 这个自由函数名，但 `evaluate` 就是该逻辑的入口。

`CompletionGate` 的 `evaluate` 是一个同步函数，签名要点为：

- 输入：任务描述、执行结果、调用方显式声明的必需产物数组、工作区路径、`ShellRunner`、可选耗时；
- 第一步：从回复中提取自报产物，生成判据集合；
- 第二步：`verify_criteria` 运行四类判据：文件存在、文件包含次数、命令成功、自定义验证器；
- 第三步：`check_completion` 做四道检查——反幻觉、产物非空、时间压力检测、敷衍话术检测；
- 第四步：若 `required_artifacts` 非空，调用 `verify_required_artifacts`，任一缺失/为空/格式非法就把 `allowed` 置为 `false`，并加入 `BlockReason::MissingArtifact`。

最终返回 `CompletionVerdict`，其关键字段包括 `all_passed`、`is_hallucination`、`summary`、`results`、`allowed`、`blocked_by`、`warnings`、`evidence`。上游可通过 `allowed=false` 阻止“标记完成”。

值得注意的是，仓库内的审计与需求文档明确指出：生产链路中 `PlanGate` 目前主要承担审计与决策账本记录，而 `CompletionGate` 在部分路径只返回 verdict 而不阻断——这是实际运行事实，不能以设计意图代替现状。

**章节来源**
- [core/src/governance/mod.rs:1-200](file://core/src/governance/mod.rs#L1-L200)
- [core/src/governance/completion_gate.rs:1-220](file://core/src/governance/completion_gate.rs#L1-L220)
- [core/src/governance/completion_gate.rs:950-1120](file://core/src/governance/completion_gate.rs#L950-L1120)
- [core/src/governance/completion_gate.rs:1600-1712](file://core/src/governance/completion_gate.rs#L1600-L1712)

### multi_strategy.rs 与 ensemble 信任度的衔接

`multi_strategy.rs` 的核心是 `Strategy<B>` + `run_multi_strategy(prompt, strategies, selector)`。它把多个策略凭据（系统提示 + 后端）并行送入 `join_all`，去重聚合，再用可选 `selector` 择优。

关于“当意图选择倾向 ensemble 时多策略各自的 trust level 运行”：

- 源码中 **没有** 按 `ModeKind` 或 `TrustLevel` 为每个策略注入不同信任级别的代码；
- `Strategy` 只携带 `name / system / backend / model`；信任度来自调用方的 `ToolRegistry`、`ModeManager::gate` 与 `guard/trust.rs` 的 `TrustStore`；
- 因此在 ensemble 倾向下，多策略是“同信任度、多后端并行求解”的关系，差异体现在提示词与后端路由，而不是各自持有不同的 trust level。

这意味着：如果业务希望“某个子策略以更低信任运行”，需要在外部组合 `run_multi_strategy` 之前为其构造受限的 `ToolRegistry` / 专用 `ModeSpec`，而不能假设库内已有按策略分配 trust level 的逻辑。

**章节来源**
- [core/src/agent/multi_strategy.rs:1-200](file://core/src/agent/multi_strategy.rs#L1-L200)
- [core/src/mode/modes/ensemble.yaml:1-51](file://core/src/mode/modes/ensemble.yaml#L1-L51)

### 配置项传递路径：memory / skills / log

`config.yaml` 中暴露的可观察键是 `model`、`mcp`、`memory`、`skills`、`log`。模式与信任度相关的额外键落在 `persistence::config::Config` 中，由 `persist.rs` 读写：

| 配置文件键 | 类型 | 读取位置 | 写入位置 | 说明 |
|---|---|---|---|---|
| `model.provider` | string | LLM 配置层 | — | 与模式无关 |
| `model.model_name` | string | 模型路由 | — | 同上 |
| `model.api_key` | string | 认证 | — | 同上 |
| `model.base_url` | string | 模型路由 | — | 同上 |
| `mcp.servers[*].name/command/args/url/env` | object[] | gateway MCP 路由 | — | 与模式无关 |
| `memory.sensory_path` | string | 记忆存储 | — | 与模式无关 |
| `memory.short_term_path` | string | 短期记忆 | — | 与模式无关 |
| `memory.short_term_max_sessions` | int | 短期记忆 TTL | — | 与模式无关 |
| `skills.skills_dir` | string | 技能加载 | — | 与模式无关 |
| `log.level` | string | 日志级别 | — | 与模式无关 |
| `log.file` | string | 日志路径 | — | 与模式无关 |
| `mode.current` | string | `restore_runtime_mode_from_disk` | `apply_mode_to_config` | **权威模式名** |
| `bloom.parallel_enabled` | bool | `gateway::mode::mode_get` 中 fallback | `apply_mode_to_config` | 向后兼容镜像 |
| `~/.marguerite/modes/*.yaml` | file | `ModeManager::from_dir` | — | 覆盖内置规格 |

流转顺序是：

1. 进程启动 → `ModeManager::new()` 默认 `current = Agent`，并从磁盘 `restore_runtime_mode_from_disk()` 恢复；
2. 首次访问 `runtime_mode_slot()` 时才真正读盘，失败回落到 `Agent`；
3. 前端/CLI 调 `mode.switch` → `ModeManager::switch` → `apply_mode_to_config` 写入整份 mode 状态；
4. 模式切换同时作废挂起审批并发布事件。

**章节来源**
- [config.yaml:1-36](file://config.yaml#L1-L36)
- [core/src/mode/persist.rs:1-120](file://core/src/mode/persist.rs#L1-L120)
- [core/src/gateway/mode.rs:1-90](file://core/src/gateway/mode.rs#L1-L90)
- [core/src/mode/mod.rs:444-750](file://core/src/mode/mod.rs#L444-L750)

## 架构总览

```mermaid
sequenceDiagram
    participant U as "用户"
    participant W as "工作区 / CLI / TUI / WebUI"
    participant G as "Gateway mode RPC"
    participant MM as "ModeManager"
    participant CFG as "Config / modes/*.yaml"
    participant TG as "Guard TrustStore"
    participant PG as "PlanGate"
    participant CG as "CompletionGate"

    U->>W: 切换模式 / 提交计划
    W->>G: mode.switch / plans.submit
    G->>MM: switch(Spec)
    MM->>CFG: 加载 ModeSpec / apply_mode_to_config
    Note over MM,CFG: 写出 mode.current 与 bloom.parallel_enabled
    G->>MM: gate(tool)
    MM->>TG: 查找 (tool, mode, session, args_fp)
    TG-->>MM: Low/Medium/High 或未命中
    alt 写入类 / 执行类 / 桌面类
        MM-->>W: Confirm / Deny
        W->>TG: grant(level, tool, mode, session, expires_at_ms)
    else 只读
        MM-->>W: Allow
    end
    W->>PG: evaluate(ProposedPlan, registered_tools)
    PG-->>W: GateDecision
    W->>CG: evaluate(task_description, execution_result, required_artifacts, workspace, shell, duration)
    CG-->>W: CompletionVerdict(allowed / blocked_by)
```

**图示来源**
- [core/src/gateway/mode.rs:1-90](file://core/src/gateway/mode.rs#L1-L90)
- [core/src/mode/mod.rs:604-760](file://core/src/mode/mod.rs#L604-L760)
- [core/src/mode/persist.rs:1-120](file://core/src/mode/persist.rs#L1-L120)
- [core/src/guard/trust.rs:1-200](file://core/src/guard/trust.rs#L1-L200)
- [core/src/governance/mod.rs:1-200](file://core/src/governance/mod.rs#L1-L200)
- [core/src/governance/completion_gate.rs:950-1120](file://core/src/governance/completion_gate.rs#L950-L1120)

## 关键组件详解

### 工具边界判断的主入口

`core/src/mode/mod.rs` 中的判定口径有三条：

1. `runtime_denies_tool(tool)`：拿当前运行时模式调 `mode_denies_tool`，是“热路径”上的统一入口；
2. `mode_denies_tool(kind, tool)`：仅当 `kind == Plan` 且 `is_write_class(tool)` 成立，或在 `plan.yaml` 的 `denied_tools` 中时返回 `true`；
3. `classify_tool(tool)`：真实注册名与历史别名一起维护的类别表，返回 `Read / Write / ExecWrite / ExecRead / Network / Desktop / Guard` 之一。

Plan 的拒绝范围在测试中被显式钉住：`shell_exec`、`code_exec`、`str_replace_editor`、`write_file`、`make_dir`、`todo_write`、`memory_save`、`apply_patch`、`system_control`、`office_automation`、`process_manage`、`automation` 都应被拒绝；而 `read_file`、`list_dir`、`grep`、`find_files`、`codebase_search`、`count_lines`、`file_info`、`web_fetch` 不应被拒绝。

注意 `computer_use` 被特殊豁免——它是“动作级混合工具”，不能整体划进 Desktop 写类；实际拒否交由动作级裁决与 `approval_policy` 兜底。

```mermaid
flowchart TD
    Start(["请求调用工具"]) --> Classify["classify_tool(tool)"]
    Classify --> IsPlan{"是 Plan 模式?"}
    IsPlan -->|"是"| WriteCheck{"is_write_class<br/>或 plan.yaml denied?"}
    WriteCheck -->|"是"| DenyPlan["Deny：plan 模式禁止修改"]
    WriteCheck -->|"否"| AllowPlan["Allow"]
    IsPlan -->|"否"| SpecList{"denied_tools 命中?"}
    SpecList -->|"是"| DenyExplicit["Deny：模式禁止"]
    SpecList -->|"否"| WhiteList{"allowed_tools 非空且不在白名单?"}
    WhiteList -->|"是"| DenyWhite["Deny：不在白名单"]
    WhiteList -->|"否"| KindBranch{"当前模式类别"}
    KindBranch -->|"Ensemble/Bloom/Omni"| Privs["按 bloom.privileges 判定<br/>auto_approve / skip_permissions"]
    KindBranch -->|"Agent"| Policy["按 approval_policy 判 Confirm/Allow"]
    KindBranch -->|"Plan"| PlanAllow["非写类 Allow"]
    Privs --> Final(["Allow / Confirm / Deny"])
    Policy --> Final
    PlanAllow --> Final
    DenyPlan --> End(["退出"])
    DenyExplicit --> End
    DenyWhite --> End
    Final --> End
```

**图示来源**
- [core/src/mode/mod.rs:300-440](file://core/src/mode/mod.rs#L300-L440)
- [core/src/mode/mod.rs:444-760](file://core/src/mode/mod.rs#L444-L760)

**章节来源**
- [core/src/mode/mod.rs:300-440](file://core/src/mode/mod.rs#L300-L440)
- [core/src/mode/mod.rs:604-760](file://core/src/mode/mod.rs#L604-L760)
- [core/src/mode/mod.rs:800-900](file://core/src/mode/mod.rs#L800-L900)

### 能力画像与“组粒度 vs 逐工具粒度”的差异

`capability_profile.rs` 明确说明自己只是**投影**：真正的硬门控仍在 `mode_denies_tool`。它的职责是把既有的门控翻译成面向人的“工具组”矩阵，并把无法用组粒度表达的真实差异记入 `mismatch`。

| 能力组 | Plan 可用 | Agent 确认 | Ensemble / Bloom / OmniTranscend 确认 |
|---|---|---|---|
| files | 可用 | 需确认 | 仅需 `skip_permissions=false` 时确认 |
| shell | 由 `mode_denies_tool` 按工具级拒绝 | 需确认 | 仅需 `skip_permissions=false` 时确认 |
| office | 由 `mode_denies_tool` 按工具级拒绝 | 需确认 | 仅需 `skip_permissions=false` 时确认 |
| media | 可用 | 需确认 | 仅需 `skip_permissions=false` 时确认 |
| blender3d | 可用 | 需确认 | 仅需 `skip_permissions=false` 时确认 |
| browser | 可用 | 需确认 | 仅需 `skip_permissions=false` 时确认 |
| computer_use | 由动作级裁决兜底 | 需确认 | 仅需 `skip_permissions=false` 时确认 |
| multi_agent | 可用 | 需确认 | 仅需 `skip_permissions=false` 时确认 |

重要细节：

- `Plan` 的 `notes` 写明：写类 / 执行 / 桌面由 `mode_denies_tool` 硬拒，“此处只列仍可达的工具组”；
- `Agent` 的 `mismatch` 写明：运行时 deny 层恒 false，实际限制是 `ApprovalGate` 的 `Confirm`；
- `Ensemble/Bloom/OmniTranscend` 的 `mismatch` 都写明：锚定期的“工具收窄”是会话内动态，不在静态 deny 层。

这说明：**不要只看能力画像断定能用什么工具**，应以 `mode_denies_tool` 与 `ModeManager::gate` 为准。

**章节来源**
- [core/src/mode/capability_profile.rs:1-160](file://core/src/mode/capability_profile.rs#L1-L160)
- [core/src/mode/capability_profile.rs:320-420](file://core/src/mode/capability_profile.rs#L320-L420)

### SessionContext 与信任度随会话传递

`core/src/agent/runtime.rs` 定义了 `SessionContext`，其中包含 `session_id / messages / state / created_at / updated_at / metadata`。当前版本的 `SessionContext` **不含 `trust_level` 字段**——“信任度不放在 session 上下文上”，而是通过 `guard/trust.rs` 的 `TrustStore` 以条目形式存在，并按 `level / tool / mode / session / args_fingerprint / expires_at_ms` 匹配。

这种设计的后果是：

- “本次会话免确认”由 `TrustLevel::Medium` + 传入的 `session` 字符串匹配实现，而不是通过 `SessionContext.trust_level` 传参；
- “落盘信任”由 `Low`/`High` + `TrustStore.grant` 持久化实现；
- 任何新形态的“随 session 传播的权限标量”都需要先在 `SessionContext` 与调用点同步添加，否则不会生效。

**章节来源**
- [core/src/agent/runtime.rs:1-80](file://core/src/agent/runtime.rs#L1-L80)
- [core/src/guard/trust.rs:1-200](file://core/src/guard/trust.rs#L1-L200)

### 各模式下 PlanGate 与 CompletionGate 的对照

| 维度 | Plan | Agent | Ensemble | Bloom | OmniTranscend |
|---|---|---|---|---|---|
| `risk_level` | `low` | `medium` | `high` | `high` | `high` |
| `approval_policy.mutating` | `confirm` | `confirm` | `allow` | `allow` | `allow` |
| `approval_policy.exec_write` | `confirm` | `confirm` | `allow` | `allow` | `allow` |
| `approval_policy.network` | `confirm` | `confirm` | `allow` | `allow` | `allow` |
| `approval_policy.desktop` | `confirm` | `confirm` | `allow` | `allow` | `allow` |
| `PlanGate` 期望 | 只读探索，写类应被 Deny | 先计划再执行，写类需确认 | 扁平强编排，`anchoring.enabled=false` | 锚定+PTC+MAX+YOLO，`anchoring.enabled=true` | 五段渐进，`thinking_depth=4, verification_passes=4` |
| `CompletionGate.allowed` | 不适用（无执行） | 正常产出时可通过 | 通过时需至少非空且有证据 | 通过时需满足四检查 + 必需产物 | 同 Bloom，但阈值更高（4 验 / 更宽自治） |
| 锚定 | 无 | 无 | 关闭 | 开启（`minimal_tools=2`, `fallback_steps=4`） | 开启（`bootstrap_max_tokens=1024`） |
| 快照回滚 | 无 | 默认沙箱 WorkspaceWrite | `sandbox.type=workspace-write` | 同 Ensemble | 同 Bloom |

**章节来源**
- [core/src/mode/modes/plan.yaml:1-53](file://core/src/mode/modes/plan.yaml#L1-L53)
- [core/src/mode/modes/agent.yaml:1-29](file://core/src/mode/modes/agent.yaml#L1-L29)
- [core/src/mode/modes/ensemble.yaml:1-51](file://core/src/mode/modes/ensemble.yaml#L1-L51)
- [core/src/mode/modes/bloom.yaml:1-85](file://core/src/mode/modes/bloom.yaml#L1-L85)
- [core/src/mode/modes/omni_transcend.yaml:1-81](file://core/src/mode/modes/omni_transcend.yaml#L1-L81)
- [core/src/governance/completion_gate.rs:950-1120](file://core/src/governance/completion_gate.rs#L950-L1120)

## 依赖关系分析

```mermaid
classDiagram
    class ModeKind {
        +as_str() string
        +from_name(s) ModeKind
        +all_names() vector
        +label() string
    }
    class ModeManager {
        +current() ModeKind
        +switch(to) Result
        +switch_user(mode) Result
        +spec(mode) ModeSpec
        +bloom_spec() BloomSpec
        +sandbox_policy() SandboxPolicy
        +gate(tool) GateDecision
        +approval_gate() Arc
    }
    class ModeSpec {
        +name string
        +allowed_tools vector
        +denied_tools vector
        +model_params ModelParams
        +anti_patterns vector
        +risk_level RiskLevel
        +approval_policy ApprovalPolicy
        +prompt_section Option
        +bloom Option
    }
    class ApprovalPolicy {
        +mutating ApprovalAction
        +exec_write ApprovalAction
        +network ApprovalAction
        +desktop ApprovalAction
        +fallback_timeout_sec u64
    }
    class TrustStore {
        +grant(level, tool, mode, session, ...) String
        +entry_for(level, tool, mode, session, now) matches
    }
    class TrustLevel {
        +as_str() string
        +persists() bool
        +label() string
        +from_key(s) TrustLevel
    }
    class TrustEntry {
        +id string
        +level TrustLevel
        +tool string
        +mode Option
        +session string
        +granted_at_ms i64
        +args_fingerprint Option
        +expires_at_ms Option
    }
    class PlanGate {
        +evaluate(plan) GateDecision
    }
    class CompletionGate {
        +evaluate(...) CompletionVerdict
        +verify_required_artifacts(required, workspace) Report
        +check_completion(claim) CompletionVerdict
        +verify_criteria(criteria, workspace, shell) VerificationSummary
    }
    class ToolGroup {
        +ALL static
        +as_str() string
        +representative_tools() vector
    }
    ModeManager --> ModeSpec : "管理多个规格"
    ModeManager --> ApprovalPolicy : "消费"
    ModeManager --> TrustStore : "授权查询"
    TrustEntry --> TrustLevel : "持有"
    ModeSpec --> ApprovalPolicy : "声明"
    CompletionGate --> ModeKind : "由调用模式决定 required_artifacts 强度"
    PlanGate --> ModeKind : "由调用模式决定 registered_tools"
    ToolGroup --> ModeKind : "画像属于某模式"
```

**图示来源**
- [core/src/mode/mod.rs:300-760](file://core/src/mode/mod.rs#L300-L760)
- [core/src/mode/spec.rs:1-220](file://core/src/mode/spec.rs#L1-L220)
- [core/src/mode/capability_profile.rs:1-160](file://core/src/mode/capability_profile.rs#L1-L160)
- [core/src/guard/trust.rs:1-200](file://core/src/guard/trust.rs#L1-L200)
- [core/src/governance/mod.rs:1-200](file://core/src/governance/mod.rs#L1-L200)
- [core/src/governance/completion_gate.rs:950-1120](file://core/src/governance/completion_gate.rs#L950-L1120)

**章节来源**
- [core/src/mode/mod.rs:300-760](file://core/src/mode/mod.rs#L300-L760)
- [core/src/mode/spec.rs:1-220](file://core/src/mode/spec.rs#L1-L220)
- [core/src/guard/trust.rs:1-200](file://core/src/guard/trust.rs#L1-L200)
- [core/src/governance/mod.rs:1-200](file://core/src/governance/mod.rs#L1-L200)
- [core/src/governance/completion_gate.rs:950-1120](file://core/src/governance/completion_gate.rs#L950-L1120)

## 性能考量

- `plan_denied_tools()` 使用 `OnceLock<std::collections::HashSet<String>>` 惰性缓存一次解析结果，避免对热路径重复解析 YAML；
- `mode_switch` 幂等：重复切到同一模式直接返回 `Ok(())`；
- `approve` 超时由进程级 `APPROVAL_TIMEOUT` 集中管理，避免每轮重新初始化；
- `multi_strategy.rs` 的 `run_multi_strategy` 使用 `tokio::join_all` 并行，且对单个策略失败采用“丢失败、保留成功”策略，避免一次抖动让本轮全废；
- `CapabilityProfile` 的“组级 vs 逐工具”一致性由用例守护，变更时需要同步两处常量，否则测试变红。

[本节为通用性能建议，不直接分析具体实现片段]

## 故障诊断指南

### 问题一：信任度旋钮不生效

**可能原因与排查顺序：**

1. **持久化未写入**  
   检查 `~/.marguerite/config.yaml` 中的 `mode.current` 是否为预期模式名。若没有 `mode` 段，恢复逻辑会退化为“`bloom.parallel_enabled=true → Bloom，否则 → Agent`”。

2. **CLI 解析顺序**  
   `mode.from_name` 会对名称做大小写不敏感归一化，并把 `_` 与 `-` 等价处理。`omni-transcend` 还会接受别名 `omni / omnix / ostar`；`swarm / yolo / max / auto / deep / ptc` 全部映射到 `Bloom`。如果前端发送的是旧形式（如上划线 `omni_transcend`），应能解析成功，但若写成其它名字会静默失败。

3. **配置覆盖规则**  
   `ModeManager::from_dir` 会从 `~/.marguerite/modes/*.yaml` 覆盖内置规格；覆盖成功的模式其来源会被记为 `Selection`。若自定义 YAML 里只写了 `allowed_tools: []` 与 `denied_tools: []`，则白名单为空、黑名单为空，相当于“放开所有工具 + 交给审批策略”。

4. **Bloom 开关优先于用户切换**  
   `gateway::mode::mode_get` 中的有效模式会先看 `bloom.parallel_enabled`，为 true 时固定以 `Bloom` 上报。如果前端根据 `mode.get` 的结果渲染，就会看到“明明切了，但 effective kind 仍是 Bloom”。

5. **`TrustLevel::Medium` 的会话边界**  
   会话信任不落盘。如果跨会话后仍被问确认，是正常的——应改用 `Low` 或 `High`，并留意 `expires_at_ms` 是否已过期。

**章节来源**
- [core/src/mode/persist.rs:1-120](file://core/src/mode/persist.rs#L1-L120)
- [core/src/mode/mod.rs:120-200](file://core/src/mode/mod.rs#L120-L200)
- [core/src/gateway/mode.rs:1-90](file://core/src/gateway/mode.rs#L1-L90)
- [core/src/guard/trust.rs:1-160](file://core/src/guard/trust.rs#L1-L160)
- [core/src/mode/mod.rs:524-580](file://core/src/mode/mod.rs#L524-L580)

### 问题二：工具被误拒

**可能原因：**

1. **`plan.yaml` 的 `denied_tools` 显式拒绝**  
   检查 YAML 里 `denied_tools` 是否包含目标工具的真实注册名。`plan_denied_tools()` 会用 `spec::builtin::plan().denied_tools` 构造集合，新增工具名时必须同步编辑该文件。

2. **`allowed_tools` 非空导致白名单拦截**  
   `ModeManager::gate` 在白名单非空时会拒绝不在其中的工具。`agent.yaml`、`ensemble.yaml`、`bloom.yaml`、`omni_transcend.yaml` 都是空白名单，而 `plan.yaml` 只列出只读工具。

3. **`classify_tool` 未覆盖真实注册名**  
   如果新增工具没有进 `classify_tool` 的匹配列表，会落到 `Read` 分支，从而在 Plan 外也不被当作写类。反之，如果只改了别名而没有补真实名，Plan 会通过——这正是测试 `test_m1b_plan_blocks_real_tool_names` 要钉住的回归场景。

4. **能力画像误导**  
   `capability_profile` 只反映“组级可读视图”，`Plan` 的 media/blender 也出现在 `enabled_tool_groups`，注释明确说明这是如实标注而非运行时报错来源。排查时应以 `mode_denies_tool` 为准。

**章节来源**
- [core/src/mode/modes/plan.yaml:1-53](file://core/src/mode/modes/plan.yaml#L1-L53)
- [core/src/mode/mod.rs:604-760](file://core/src/mode/mod.rs#L604-L760)
- [core/src/mode/mod.rs:800-900](file://core/src/mode/mod.rs#L800-L900)
- [core/src/mode/capability_profile.rs:1-160](file://core/src/mode/capability_profile.rs#L1-L160)

### 问题三：审批被阻断

**排查清单：**

| 现象 | 应检查的位置 |
|---|---|
| 写操作总是 Confirm | `Agent` 模式的 `approval_policy.* = confirm`，属正常；要跳过需在确认卡授予 `Low`/`High` 信任，或切到 `Bloom`/`OmniTranscend` |
| 桌面控制被 Confirm | `ModeManager::gate` 对 `ToolClass::Desktop` 的分支：`auto_approve` 打开但仍走桌面分支，除非 `skip_permissions && tool_allowed(tool)` |
| 计划被拒绝 | `PlanGate::evaluate` 的 `requires_human_gate` 为 `true`，或 `ProposedPlan.actions` 中包含计划外的破坏性动作 |
| 完成未被放行 | `CompletionGate::evaluate` 返回 `allowed=false`，检查 `blocked_by` 中是否有 `MissingArtifact`、`VerificationStatus::Failed`，或必填产物不在工作区 |
| `allowed=false` 但不影响终态 | 生产链路中 `PlanGate` 与 `CompletionGate` 的部分调用点是 advisory，需核对实际接线位置 |

**章节来源**
- [core/src/mode/mod.rs:604-760](file://core/src/mode/mod.rs#L604-L760)
- [core/src/governance/mod.rs:1-200](file://core/src/governance/mod.rs#L1-L200)
- [core/src/governance/completion_gate.rs:950-1120](file://core/src/governance/completion_gate.rs#L950-L1120)

### 最小可验证配置示例

```yaml
model:
  provider: "deepseek"
  model_name: "deepseek-chat"
  api_key: ""
  base_url: "https://api.deepseek.com"

mode:
  current: "agent"

bloom:
  parallel_enabled: false

memory:
  sensory_path: "memory/sensory"
  short_term_path: "memory/short_term"
  short_term_max_sessions: 2000

skills:
  skills_dir: "skills"

log:
  level: "info"
  file: "logs/marguerite.log"
```

验证步骤建议：

1. 把 `mode.current` 改为 `plan` 并重启，确认 `restore_runtime_mode_from_disk` 仍恢复为 `plan`；
2. 调 `mode.get`，确认 `effectiveKind`、`runtimeKind`、`userMode.agentMode` 三者关系正确；
3. 在 Plan 下尝试 `write_file`，应得到 `Deny`；
4. 在 Agent 下尝试 `edit_file`，应得到 `Confirm`；
5. 切到 `bloom`，再次尝试 `edit_file`，应返回 `Allow`；
6. 在 agent 下对 `write_file` 授予 `High`，跨会话后仍应免确认。

[本节为通用验证流程，不引用具体源码行]

## 结论

Marguerite 的信任度旋钮并不是一组分散的 if/else，而是由“枚举枚举 → 声明式规格 → 硬门控 → 信任记忆 → 治理双闭环”构成的分层体系：

- `ModeKind` 给出唯一的五档语义，Plan 是唯一以“写类工具一律拒绝”为特征的档；
- `ModeSpec` + `modes/*.yaml` 给出每组模式的 `risk_level`、`approval_policy`、白/黑名单、`bloom.privileges` 与锚定参数；
- `mode_denies_tool` / `classify_tool` / `ModeManager::gate` 是真正生效的工具准入口径，`capability_profile` 是其只读投影；
- `TrustLevel::Low/Medium/High` 负责“工具 × 模式 × 会话 × 参数指纹”的记忆授权，不落盘的 `Medium` 天然限制在单会话；
- 治理层面，`PlanGate::evaluate` 承担执行前置裁决，`CompletionGate::evaluate` 承担产出核验；生产链路的实际接线深度需要以集成测试与审计结论为准，不能把设计接口等同于已启用的门禁。

最后，文档目标中指向的 `trust_levels.rs`、`plan_allowed`、`artifact_verify` 在当前仓库里的精确落点是：`core/src/guard/trust.rs`（TrustLevel 与 TrustStore）、`core/src/mode/spec.rs` 及 `modes/*.yaml`（模式信任级别）、`core/src/governance/mod.rs::PlanGate::evaluate` 与 `core/src/governance/completion_gate.rs::CompletionGate::evaluate`。编写后续扩展时，请尽量在这几个位置补充能力，而不是另建同名文件。

[本节为总结性内容，不直接分析具体源码]