---
name: "gate-credibility-audit"
description: "门禁可信度审计：在信任任何一道检查之前，先证明它会红。适用于——新增或改动了 scripts/check-*.py、check-*.mjs、verify.sh 的某一项、CI job、pre-commit hook；某道门禁连续多次全绿但对应代码一直在动；输出里出现 [SKIP]、NOT_RUN、baseline、allowlist、棘轮、--fast、--core；有人说「门禁过了所以没问题」；扫描器报告 0 问题却说不清扫描了多少文件多少行；门禁用墙钟耗时、随机值、本机时区或网络做判定线；PASS/FAIL/UNKNOWN 三态被混用；怀疑脚本只打印不退出非零；怀疑脚本被 && 链前置短路、或根本没接进调度。触发词：门禁可信吗、守卫能红吗、怎么证明它真的会失败、假绿、全绿但不信、SKIP 不算通过、--fast 冒充全量、baseline 压着多少、允许清单、扫描覆盖率、沉默通过、门禁没生效、把门禁放宽一点。"
---

# 门禁可信度审计（Gate Credibility Audit）

> 一句话判据：**没亲眼见过它红，它就不算有载体。**
> 「脚本存在」「本地跑绿」「CI 有这一步」都不是证据；只有「注入违规 → 它非零退出 → 原因指向注入点」才是。

## 触发条件

命中任意一条即执行本技能：

- 新增 / 修改 `scripts/check-*`、`scripts/verify.sh` 调度项、`.github/workflows/*`、`.git/hooks/*`；
- 某道门禁连续 ≥3 次全绿，而它负责的代码一直在改；
- 输出里出现 `[SKIP]` / `NOT_RUN` / `baseline` / `allowlist` / `棘轮` / `--fast` / `--core`；
- 有人说「门禁过了，所以没问题」；
- 扫描器报「0 个问题」但说不出扫了多少文件；
- 三态（PASS / FAIL / UNKNOWN）被当两种用，或 UNKNOWN 被计入 PASS。

## 执行步骤

**S1 定位调度行（先证明它被调用）**

```powershell
Select-String -Path scripts/verify.sh -Pattern "<脚本名>"      # 无命中 = 未接线，不是「通过」
Get-ChildItem scripts -File | Where-Object { $_.Name -match '^check-.*\.(py|mjs)$' } |
  ForEach-Object { if ((Get-Content scripts/verify.sh -Raw) -notmatch [regex]::Escape($_.Name)) { $_.Name } }
```

记录：`verify.sh:<行>` + 所属模式（`--fast`/`--core`/`--all`/`--release`）。落在 `--fast` 的项**不得**当作完成证据。

**S2 红测（唯一可信的「会拦」证明）**

1. 造一处**本门禁负责的那一类**违规（临时文件或临时改动，记下绝对路径）；
2. 单独跑该门禁：`node scripts/x.mjs; echo "EXIT=$?"` / `python scripts/x.py; echo "EXIT=$?"`；
3. 必须同时满足：`EXIT≠0` 且失败信息指向注入点（能打出文件:行或规则名）；
4. 还原注入，再跑一次确认回绿（防「恒红」被误判为会拦）。

**禁止**用管道取退出码（`... | tail` 报的是 tail 的状态）。

**S3 覆盖量自报（扫描器必须交三个数）**

`scanned_files` / `checked_rules` / `skipped_paths`。与 `git ls-files` 的同类文件数对比，差异 >10% 必须解释；`skipped_paths` 非空必须列出路径。

**S4 查短路与吞异常**

- 脚本内：`|| true`、`2>/dev/null`、`catch {}`、`catch { return }`、提前 `process.exit(0)`、`sys.exit(0)`；
- 调度内：`a && b`（a 红则 b 从未执行）、`continue-on-error`、`set +e`；
- 参数内：`--allow-failure`、`--soft`、`--warn-only` 之类默认放行的开关。

**S5 三态可分 + 判定线可信**

- PASS / FAIL / UNKNOWN 必须各有独立退出码或独立计数，且在汇总里单列；
- 判定线**不得**是墙钟耗时、随机端口、本机时区、网络可达性（这些只能做 INFO）；
- 阈值型门禁必须写明阈值来源，并与 baseline 的计数一起打印。

**S6 出结论（四选一，禁止模糊表述）**

`真拦` / `只打印` / `未接线` / `会误红`，并附：调度行号、红测命令与退出码、覆盖量三数。

## 反例（看起来像，其实是另一类）

| 看起来像 | 实际是 |
|---|---|
| 脚本存在且可执行 | 可能从未进调度（`check-disk-budget.py` 类） |
| 本地跑绿 | CI 独立 step 可能更严；本地 `&&` 链可能把后项短路 |
| 棘轮绿了 | baseline 冻结的存量**等于不在门禁里**（405 条冻结 = 405 条无载体） |
| 曾经红过 | 红的是别的规则；必须注入**本次新增的那一类** |
| allowlist 为空 | 豁免可能藏在 baseline 计数里，不在 allowlist |
| 扫描器 0 命中 | 可能是路径 glob 没匹配；先看它自报的文件数 |
| 有退出码 | 可能被 `|| true` 或 `&&` 链吞掉 |

## 检查清单

- [ ] 调度行号已记录，且不在 `--fast`
- [ ] 红测：注入 → `EXIT≠0` → 原因指向注入点 → 还原回绿
- [ ] 覆盖量三数已拿到，跳过路径已列出
- [ ] 短路 / 吞异常 / 软失败开关已排查
- [ ] 三态可分，UNKNOWN 未计入 PASS
- [ ] 判定线非墙钟、非随机、非网络
- [ ] 结论已四选一，并附证据

## 结论模板（可直接贴进报告）

```
<门禁名> = 真拦 | 只打印 | 未接线 | 会误红
证据：调度 verify.sh:<行>（模式 <mode>）；注入后 EXIT=<n>，失败行 <file:line>；
      覆盖 <scanned> 文件 / 共 <total>；skip=<n>（路径：…）
```

## 验证（怎么证明本技能被选中）

原样粘贴下列探针之一开新会话，观察技能列表是否出现 `gate-credibility-audit`：

- P1「这个守卫能红吗？给我注入一次证明它会失败」
- P2「verify 全绿但我不信，看看有没有被 SKIP 或 --fast 冒充」
- P3「这个扫描器覆盖了多少文件，baseline 里还压着多少」

未出现 → 说明 description 缺词：把探针里的名词补进 `description`，复测。**只补词，不补空话。**
