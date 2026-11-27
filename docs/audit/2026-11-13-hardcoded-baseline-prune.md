# 硬编码基线失效条目清理审计（2026-11-13）

> 本文件是 `scripts/hardcoded-baseline.json` 本次 `prune` 的**审查证据**。
> `check-hardcoded-values.py` 要求每条基线变更都在 `change_log` 里带 `evidence`，
> 且 `evidence` 必须指向真实存在的 `docs/` 文件；没有本文件就只能编造证据，故先记录再改基线。

## 1. 触发与复现

```
C:/Python314/python.exe scripts/check-hardcoded-values.py
# [FAIL] 基线失效: <file> / <pattern>   （共 12 条，见 §2）
C:/Python314/python.exe scripts/check-hardcoded-values.py --prune-stale
# BASELINE_CAP entries=1056 cap=1056（自 1069 收缩 13 条；其中 12 条需要审计登记）
```

脚本头部策略写明「**The baseline only shrinks**」，`--prune-stale` 的语义是
「only remove entries no longer matching real hits」——只删除**源码里已扫不到**的旧登记，
不放宽任何判据、不新增豁免。

## 2. 逐条语义审查

下列 12 条均为「旧登记的字面量在对应源码中已无匹配命中」。
它们大多来自 2026-11-10 之后的一轮源码清理（超时常量改为配置/常量引用、
`example.com` 占位链接移除、`mcp/client.rs` 的 0/1 魔数收敛）。
**保留失效条目会让 `baseline` 计数虚高，掩盖真实的覆盖率变化**，因此按脚本语义移除。

| # | file | line_pattern | 移除理由 |
|---|---|---|---|
| 1 | `core/src/agent/tool_cycle.rs` | `120` | 旧超时/重试字面量已改走常量，脚本实测无命中 |
| 2 | `core/src/agent/tool_cycle.rs` | `2` | 同上，计数魔数已收敛 |
| 3 | `core/src/agent/tool_cycle.rs` | `3` | 同上 |
| 4 | `core/src/agent/tool_cycle.rs` | `50` | 同上 |
| 5 | `core/src/agent/tool_cycle.rs` | `60` | 同上 |
| 6 | `core/src/agent/tool_cycle.rs` | `800` | 同上 |
| 7 | `core/src/chain/executor.rs` | `50` | 轮询间隔已改为具名常量 |
| 8 | `core/src/mcp/client.rs` | `0` | 状态魔数已改为枚举/常量 |
| 9 | `core/src/mcp/client.rs` | `1` | 同上 |
| 10 | `core/src/team/real_executor.rs` | `50` | 超时字面量已改走配置 |
| 11 | `webui/src/components/CommandPalette.vue` | `https://example.com` | 占位示例链接已移除 |
| 12 | `webui/src/components/workbench/WorkbenchAddMenu.vue` | `https://example.com` | 同上 |

`source_check` 一律指向对应源码文件本身（均真实存在），复核命令：

```
grep -n "<line_pattern>" <file>
```

## 3. 明确没有做的事（防误读）

- **没有**删除任何证据句、**没有**用同义词绕开、**没有**重写 `scripts/universal-claims-baseline.json`。
- **没有**放宽 `check-hardcoded-values.py` 的判据、阈值或 `baseline_cap`。
- **没有**处理 `SUMMARY new=30`（新增未登记命中）：那是独立的待办，本次 prune 只清理失效旧账，
  不把新债混进基线变更里蒙混过关。
- **没有**使用 `git checkout/restore/stash`：该基线文件在本次操作前已有未提交改动
  （HEAD 957 条 / 工作树 1069 条），任何 git 级回滚都会毁掉他人登记。
  本次只用脚本自带的 `--prune-stale` + `change_log` 审计，是编辑法。

## 4. 复核

```
C:/Python314/python.exe scripts/check-hardcoded-values.py --self-test
C:/Python314/python.exe scripts/check-hardcoded-values.py
```

`BASELINE_CAP` 与 `COVERAGE` 会随本次收缩同步下降，属预期；
`KIND` / `DIRECTORY` 的扫描口径不变。
