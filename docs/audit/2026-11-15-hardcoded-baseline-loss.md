# 2026-11-15 硬编码基线：99 条未提交登记丢失（流程损失，非源码缺陷）

## 1. 结论

2026-11-15 的回滚把 `scripts/hardcoded-baseline.json` 从工作树的 **1056 条**退回到 HEAD 的
**957 条**，其中 **99 条是未提交的登记**。这 99 条**不恢复、不批量入账**，按不可恢复处理。

定性：**流程损失**。

- 源码没有损失：这 99 条对应的字面量仍在源码里，门禁今天仍然逐条报出来（见
  `docs/audit/2026-11-15-hardcoded-baseline-prune-and-classification.md` §3 的新键明细）。
- 丢失的是**登记元数据**：每条登记的 `reason` / `owner` / `since` / `expires` / `renew_count`，
  以及「为什么这条可以接受」的判断记录。
- 没有任何一个源文件因为这次回滚而失效；门禁的扫描面（`SCANNED=1734`、覆盖率 1540 万字符）
  在回滚前后一致。

## 2. 事实时间线

| 时点 | 基线状态 | 说明 |
|---|---|---|
| HEAD `2101092`（2026-11-09） | 957 条 / 27 条 `change_log` | 最后一次提交的基线 |
| 2026-11-10 ~ 11-15 | 1056 条 | 四条并行线在工作树里追加了 99 条登记，**从未提交** |
| 回滚后 | 957 条 | `git checkout -- scripts/hardcoded-baseline.json` |
| 2026-11-15 官网收尾 | 954 条 | 只做 3 条手工 `prune`（`docs/audit/2026-11-15-website-audit-prune.md`） |

1056 − 957 = **99**。回滚前 `--prune-stale` 的读数显示其中 46 条已经失效、将要被自动释放，
所以那 99 条里还混着「已失效但未清理」的旧账；无论如何，它们的登记记录都随文件一起被覆盖。

## 3. 已穷尽的检索范围

以下检索在丢失后执行，目标是找到任何一份 1056 条（或含这 99 条）的副本。

| # | 检索面 | 方法 | 结果 |
|---|---|---|---|
| 1 | 全部 git worktree（本轮复核：`git worktree list` 计 55 条） | 逐个读取各自的 `scripts/hardcoded-baseline.json` | 仅见 957 / 968 / 1075 / 1076 / 954 五种形态，**没有 1056** |
| 2 | `git stash` | `git stash list` | **0 条**，没有暂存副本 |
| 3 | git 对象库 | `git fsck --dangling` | **108 个 dangling blob**，逐个解包后没有 1056 条的基线 |
| 4 | 基线文件自身历史 | `git log -- scripts/hardcoded-baseline.json` | 只有 3 个提交（`2e61410` / `b6ab2b6` / `0716efd`），最后一次即 HEAD 的 957 条；99 条从未进入任何提交 |
| 5 | `%TEMP%`、`D:\temp`、`~/.trae-cn`、`~/.claude`、Trae 漫游目录 | 递归查找 `*hardcoded-baseline*`（上一轮扫了 75,803 个文件；本轮复核只命中 2 份） | 只命中 `D:\temp\mg-autogen-probe-20261110\scripts\hardcoded-baseline.json` 与 `D:\temp\mg-head-4c774649\src\scripts\hardcoded-baseline.json`，**两份都是 957 条 / 27 条 change_log** |
| 6 | harness 快照 | 检查 `20261114-130803`（`wt-harness`） | 957 条，快照时间晚于提交点，不含未提交登记 |
| 7 | 基线外部备份 | 仓库内 `docs/`、`scripts/` 下任何 `*.json` 副本 | 无 |

复核命令（可重跑）：

```bash
git worktree list | wc -l        # 55
git stash list | wc -l           # 0
git fsck --dangling | grep -c "dangling blob"   # 108
git log --oneline -- scripts/hardcoded-baseline.json   # 3 个提交，最新 2e61410
python - <<'PY'
import json
for p in [r"D:\temp\mg-autogen-probe-20261110\scripts\hardcoded-baseline.json",
          r"D:\temp\mg-head-4c774649\src\scripts\hardcoded-baseline.json"]:
    d = json.load(open(p, encoding="utf-8-sig"))
    print(p, len(d["entries"]), len(d.get("change_log", [])))
PY
# 两份均为 957 / 27
```

## 4. 为什么判定不可恢复

1. **唯一副本在 5 分钟前被覆盖。** 这 99 条只存在于本 checkout 的工作树文件里，
   `git checkout --` 直接覆盖，没有任何 hook/备份把它落到别处。
2. **从未提交，所以 git 里不存在。** 基线文件最后一次提交是 2026-11-09 的 957 条；
   11-10 ~ 11-15 全是未提交改动，`git blame` 也定不到日期——没有可回放的历史。
3. **文件系统与对象库都没有残留。** §3 的 7 个检索面覆盖了 worktree、stash、dangling blob、
   临时目录、编辑器漫游目录与 harness 快照，唯一的命中都是 957 条。
4. **不能「按源码重新算出来」。** 门禁脚本没有 `add` 模式，只有
   `--bootstrap-baseline`（基线已存在即拒绝）与 `--prune-stale`（删失效条目并重写 `baseline_cap`）。
   就算重跑 bootstrap，得到的也是当前全量（含 300 个未判定新键），而且每条 `reason` 都会变成
   「现存字面量」这种没有审查内容的文本——那不是恢复，是伪造 `change_log`。

**因此不再尝试恢复。** 继续「补回 99 条」只有两条路：编造 99 条 `reason`（伪造审计），
或用一次性的批量入账把 300 条一起写进去（放宽判据）。两条都禁止。

## 5. 与本轮实际做法的边界

本轮**没有**做以下任何一件事：

- 没有用 `--bootstrap-baseline` 重建基线；
- 没有用「一次入账 300 条」把门禁刷绿；
- 没有把 `baseline_cap` 写得比条目数大；
- 没有恢复任何一条无法给出逐条理由的登记。

本轮做的是：把 44 条已失效条目逐条归因后 `prune`，把 280 个新键**逐条**分类，
只把其中 47 条「无法用命名常量/设计令牌消除」的登记进基线，其余 233 条保持红灯。
详见 `docs/audit/2026-11-15-hardcoded-baseline-prune-and-classification.md`。

## 6. 结论与后续约束

- 这 99 条按「不可恢复」结账，不进入本轮的 `change_log`——它们不是本轮的 add/prune，
  硬塞进去会让 diff 与审计记录对不上（`audit_baseline_changes` 以 HEAD 为参照）。
- 真正的修复是**流程**层面的：基线文件属于「必须及时提交」的产物。任何一轮追加登记后，
  要么立刻提交该文件，要么在同一分支内不要对它执行 `git checkout/restore`。
- 源码侧不受影响：那 99 条对应的字面量仍在门禁的 new 列表与分类表里，按各自的
  「改常量」或「必须登记」结论继续处理。
