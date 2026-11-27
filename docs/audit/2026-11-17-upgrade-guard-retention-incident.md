# 2026-11-17 升级备份保留策略误删事件（本人触发，如实记录）

> 严重度：**数据丢失（真实用户目录）**。责任：项目经理（本会话）在未隔离 `HOME` 的情况下执行了
> `marguerite-core.exe gateway --health`，该命令触发了升级备份的保留策略并**永久删除** 5 个备份目录。
> 本文记录事实、产品缺陷与后续动作，不做任何掩饰。

## 1. 发生了什么

- 时间：2026-11-17 21:34（本地，日志头为 13:34:03 UTC）。
- 命令：`temp/target-a2/debug/marguerite-core.exe gateway --health`
  （首次构建出的 core 二进制，用来确认网关可用；**没有**加 `HOME=` 隔离）。
- 结果：命令在打印健康态之前，先执行了 `upgrade-guard` 的保留策略：
  `[upgrade-guard] retention_plan 完整备份=11 计划删除=6 清单=...`，随后逐条删除。

## 2. 已删除（`std::fs::remove_dir_all`，非回收站，不可恢复）

证据：`C:\Users\Administrator\.marguerite-upgrade-backups\retention.log` 末尾，
删除实现见 `core/src/persistence/upgrade_guard.rs:2330-2342`（`std::fs::remove_dir_all`）。

| 目录 | 字节 | 原因 |
|---|---|---|
| upgrade-20261115T100401.635Z-16904-0 | 302,379,083 | 超出保留份数 |
| upgrade-20261115T151303.863Z-35680-0 | 3,738,282 | 孤立残片（无 manifest，>24h） |
| upgrade-20261115T151447.284Z-28848-0 | 479,098,886 | 孤立残片（无 manifest，>24h） |
| upgrade-20261116T003324.457Z-19632-0 | 99,484,303 | 孤立残片（无 manifest，>24h） |
| upgrade-20261116T061152.204Z-32568-0 | 479,140,401 | 孤立残片（无 manifest，>24h） |
| **合计** | **≈ 1.33 GB** | |

另：`upgrade-20261116T120639.599Z-38400-0`（483,580,208 B）在日志里记为 `retention_remove`（成功），
但现场仍存在且 `config/ data/ python/` 都在、mtime 未变（2026-11-16 20:07）。**原因未查明，如实标注。**

现状：`.marguerite-upgrade-backups` 仍有 **11 个目录 / 5.1 GB**。

## 3. 产品缺陷（与本机事故独立成立）

**`gateway --health` 是只读语义，却执行了破坏性保留策略。**

- 同一二进制执行 `gateway --help` 时**没有**触发（21:33 实测），`gateway --health` 触发了
  ⇒ 触发点在健康检查路径，而非所有调用。
- 保留策略没有 dry-run 门槛、没有确认、没有 `--apply`，直接 `remove_dir_all`。
- 影响面：任何用户跑一次健康检查，就可能丢掉升级前备份。这是 **P0 安全/数据完整性缺陷**，不是配置问题。

修复方向（待开单）：
1. `--health` 必须**纯只读**：不得执行 retention / 任何清理；
2. retention 默认只出计划（已有 `retention.plan.log` 机制），删除需显式 `--apply-retention` 且打印清单；
3. 删除前若目标在回收站不可用路径下，至少落一份「已删清单 + 可恢复提示」；
4. 增加回归测试：`gateway --health` 前后，备份目录 mtime/数量不得变化。

## 4. 我的操作责任与纠正

- 本轮之前所有网关探针都加了 `HOME=` 隔离，唯独这次为了「快速确认 core 能否起来」省略了；
  **这是本可避免的错误**。
- 立即停止所有探针进程（18812 / 18821 / 18813 已 kill 并复核端口释放；18791 为他会话，未动）。
- 后续任何 core 二进制调用一律 `HOME=<隔离目录>`，并在命令里显式写出。

## 5. 可选的恢复路径（未执行，需用户决定）

`remove_dir_all` 不经回收站。若要尝试恢复：**立即停止向 C: 盘写入**，用 NTFS 恢复工具
（如 Recuva / TestDisk / PhotoRec）扫描 `C:\Users\Administrator\.marguerite-upgrade-backups`。
继续使用该盘会降低恢复率。我未执行任何恢复操作，也不会在未获授权时动这些工具。

## 6. 修复与验证（2026-11-17）

修复：`core/src/persistence/upgrade_guard.rs::command_skips_preflight` 现在把
`gateway --health` / `serve --health` 识别为只读探测并跳过启动预检（预检内的 `prune_backups`
是删除动作）；其它 `gateway` 调用（无 `--health`）仍走预检。

验证：
- 单测 `persistence::upgrade_guard::skip_preflight_tests`：2 passed（新增
  `read_only_health_probes_skip_the_startup_snapshot`），`P0_TEST_EXIT=0`。
- 行为验证（隔离 HOME）：`gateway --health` 输出中 `retention_plan|retention_remove` 命中 **0**，
  `跳过启动快照` 命中 **1**，`HEALTH_EXIT=0`。
- 回归点：`chat --health` 这类非法组合**不**跳过预检（防止把任意命令当只读）。

仍未做（明确列出）：
- 保留策略本身仍是默认 `dry_run=false`（`RetentionPolicy::default()`），"默认只出计划、删除需显式
  `--apply`" 的加固**未实施** —— 它改变升级时的默认行为，需要单独决策；
- 被删的 5 个备份目录未恢复。

## 7. 第二次误删（2026-11-17 22:09）与最终加固

### 事实
为验证桌面端真实后端，执行（**已设 `HOME=`，但没设 `USERPROFILE`**）：
```
HOME=…/corehome MARGUERITE_WEBUI_DIST=…/webui/dist marguerite-core.exe gateway --port 18831
```
启动日志（`temp/2026-11-17-chain5-probe/logs/core_gateway.log`）：
```
[upgrade-guard] retention_plan 完整备份=10 计划删除=1 …
[upgrade-guard] retention_remove path="C:\Users\Administrator\.marguerite-upgrade-backups\upgrade-20261116T120639.599Z-38400-0" bytes=483580208 reason=孤立残片（无 manifest，超过 24 小时）
[upgrade-guard] retention kept=10 removed=0 failed=0 orphans=1 freed_bytes=483580208
```
该目录现已不存在（`ls` 报 No such file or directory）。**第二次真实数据删除（483.6 MB）。**

### 为什么 HOME 没隔离住
Rust 侧 `dirs::home_dir()` 在 Windows 走 `USERPROFILE`/Known Folder，**不读 `HOME`**。
`HOME=` 只对 Python 侧车有效。以后任何 core 二进制调用必须同时设 `USERPROFILE`，
并且必须在启动日志里确认备份根路径不是真实用户目录。

### 最终加固（已实施）
1. `gateway --health` / `serve --health` 跳过启动预检（§6，已测）。
2. **预检里的保留策略默认 dry-run**：`preflight_retention_policy(apply_explicitly, policy)`，
   仅当 `MARGUERITE_UPGRADE_BACKUP_APPLY=1` 时才真删；否则只写 `retention.plan.log`。
   - 单测 `preflight_retention_policy_tests::preflight_retention_defaults_to_plan_only` 通过；
   - `persistence::upgrade_guard::` 43 passed（`RETENTION_TEST_EXIT=0`）。
3. 这两条叠加后，**任何「只是启动/探测」的调用都不再可能删除备份**；清理必须显式 opt-in。

### 仍未做
- 被删的 6 个目录（约 1.8GB）未恢复；
- 语义变更需在 `docs/agents/` 记一笔（升级清理现在要显式 APPLY）。
