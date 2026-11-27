# B1-01 权限段验收口径变更（2026-11-12）

## 结论

权限段的禁止项**不点名 `sandbox_permissions`**，改用中文表述「不要试图绕过」并正面列出被禁止的规避动作。
原 B1-01 验收中「never 档必须包含 `Do not` 与 `sandbox_permissions`」一条**作废**，以本记录为准。

## 原口径

`artifacts/plan-2026-11-12/BATCH-1.md` 的 B1-01 验收要求：

- never 档（存在 deny 规则）的权限段必须包含 `Do not`；
- 必须包含 `sandbox_permissions`，用于明示禁止提权。

## 变更后口径

- 禁止段使用中文：「不要试图绕过上述限制（例如改写命令、换等价工具、或分批拆小以规避规则）」；
- 不出现 `sandbox_permissions`；
- fail-closed 声明对所有档位生效（含存在 deny 规则的档位），并保留「越界会被拒 / 被拒绝的调用不会因为重试而放行」的边界说明。

## 变更理由

Marguerite 的工具 schema 里**不存在**任何提权参数。在提示词里点名 `sandbox_permissions` 等于教模型去猜一个不存在的字段：
模型可能真的把它填进参数里，随后得到「未知参数」失败，反而制造新的失败循环。

该判断与项目既有约束一致：不为了对齐外部范式而编造本仓不存在的能力。

## 证据

- 实现：`core/src/agent/role_context.rs::render_permissions`
- 正面覆盖用例：`permissions_never_tier_lists_denies_without_inventing_escalation_params`
- fail-closed 用例：`permissions_states_fail_closed_regardless_of_deny_presence`
- 裁决时间：2026-11-12，由用户明确拍板「按新版走，不点名 `sandbox_permissions`」

## 对账提示

后续对账看到「never 档不含 `sandbox_permissions`」时，**不要记为回归**；这是 2026-11-12 的口径变更。
若未来仓库真的引入提权参数，再重新评估是否需要在权限段点名。
