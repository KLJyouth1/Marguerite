# `subagents` 默认可见（2026-11-15 语义变更）

## 结论

`subagents`（列出 / 终止 / 改指令子代理）由「仅显式授权才可见」改为**默认对交互态 owner 可见**。
旧口径「子代理管理工具必须显式授权」作废，以本记录为准。

## 原口径

- `pyengine/src/opensquilla/tools/builtin/agents.py` 的 `subagents` 声明 `exposed_by_default=False`；
- 全仓没有任何 `surfaced_tools.add("subagents")`，也没有 config 默认放行，因此它在**默认运行时永远不可见**；
- 对应契约用例名为 `test_owner_schema_keeps_canonical_tools_and_subagents_stays_explicit_only`。

## 变更后口径

- 交互态 owner（桌面 / WebUI / owner 会话）默认可见；
- cron、子代理、未验证的频道成员**仍然不可见**，且直接调用处理器会被拒；
- 已验证的频道管理员（`channel_admin_verified=True`）与 owner 同权，可见；
- 子代理侧永久不可用（`SUBAGENT_TOOL_DENY` 含 `subagents`、`agents_list`）。

## 变更理由

改前是「能 spawn 但不能管理」：`sessions_spawn` 默认可见，`subagents` 不可见，于是
`agent-team-orchestration` 技能（`requires_tools: [subagents, agents_list]`）长期被标成
`available="false"`，主代理派出的子代理既列不出、也停不掉、也改不了指令。
「能力↑ → 控制↑」的原则要求管理面与派发面同开，而不是只开派发。

## 证据（实测，2026-11-15）

同一进程内用 `effective_tool_context(...)` + `resolve_runtime_tool_surface(...)`（
`ToolSurfaceCapabilities` 全为 True）构造真实上下文后，用 `registry.to_tool_definitions(ctx)` 取可见工具：

| 状态 | 可见工具数 | `subagents` | 关键 deny |
|---|---|---|---|
| A 交互态 owner | 50 | 可见 | `denied_tools=[]` |
| B cron（UNATTENDED） | 14 | 不可见 | deny 含 `subagents`、`agents_list` |
| C 子代理（UNATTENDED） | 44 | 不可见 | `SUBAGENT_TOOL_DENY` |
| D 频道管理员（已验证） | 50 | 可见 | `denied_tools=[]` |
| E 频道普通成员 | 45 | 不可见 | deny 含 `subagents`、`agents_list` |

技能读数：`agent-team-orchestration` 由 `available="false" missing_tools=[subagents]`
变为可用；技能「不可用」计数 4 → 3。余下 3 个为 `browser-use`、`cua-driver`、`memory`，
其中 `memory` 只在「仅 import、未 boot」的探测面里缺 `memory_*` 工具——gateway boot 会通过
`create_memory_tools` 注册，真实会话可用；`browser-use` / `cua-driver` 是本仓库确实没有
`browser` / `computer_use` 宿主工具（缺口记录在案，不在此次变更范围）。

## 配套用例

- 面可见性：`tests/test_tools/test_registry_visibility.py::test_owner_schema_keeps_canonical_tools_and_subagent_management_visible`
- 负向拒绝：`tests/test_tools/test_subagents_ownership.py::test_subagents_is_hidden_for_cron_and_subagent_callers`
- 负向拒绝（处理器级，含可读理由）：`tests/test_tools/test_subagents_ownership.py::test_subagents_handler_rejects_unattended_callers_with_readable_reason`

处理器级拒绝在**任何 session 查询或变更之前**发生，理由文本：
`subagents is an operator-only tool and is unavailable to cron jobs, subagents, and unauthenticated channel callers. ...`

## 对账提示

后续对账看到「`subagents` 出现在默认工具面」时，**不要记为越权回归**；这是 2026-11-15 的口径变更。
若产品上要恢复「显式授权才可管理」，改回 `exposed_by_default=False` 并同时给
`agent-team-orchestration` 换一条真实的授权路径，不要只改测试断言。
