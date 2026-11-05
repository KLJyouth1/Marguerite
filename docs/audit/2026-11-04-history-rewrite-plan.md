# 历史改写方案（未执行，需用户点头）

> **状态：仅方案，未执行。不得把本文当作授权。改写历史是破坏性操作，不可逆（除 bundle 恢复）。**
>
> 当前禁止直接执行的原因：远程可见性实测为 **PUBLIC**，不满足“远程尚未公开”的前置条件；工作区还有大量未提交改动，也不能在 Dirty Worktree 上直接改写。

## 1. 当前事实与先行结论

- `sk-bfd59…29f4` 在 `9362b1f7:smoke_orchestrate.sh` 中有 1 处；在 `95f1d3f8` 与当前 HEAD 中均为 0。`--follow` 显示同一路径先 `A` 后 `M`，不是两份独立副本。即：**可从历史提交还原，HEAD 树不在。**
- `git log --all --oneline --follow -- smoke_orchestrate.sh` 只显示上述两次提交；`95f1d3f8` 是修改，`9362b1f7` 是新增。
- 全历史 blob 扫描进一步确认：**31 个可达提交**都在 `smoke_orchestrate.sh` 中含有同一 key。`log -S` 的 2 次只表示“该字符串出现次数发生变化的提交”，并不表示只有 2 个提交保存着它；未修改该文件的后续提交仍携带同一 blob。完整掩码明细见 `docs/audit/2026-11-04-secret-history-scan.md`。
- 远程实测命令与输出：

```powershell
git remote -v
# origin  https://github.com/KLJyouth1/Marguerite.git (fetch)
# origin  https://github.com/KLJyouth1/Marguerite.git (push)

gh repo view --json nameWithOwner,visibility,url,defaultBranchRef
# {"defaultBranchRef":{"name":"master"},"nameWithOwner":"KLJyouth1/Marguerite","url":"https://github.com/KLJyouth1/Marguerite","visibility":"PUBLIC"}
```

- **先立即轮换 key，不等历史改写。** 历史清理不能撤销 key 已被公开访问过的可能，也不能代替平台轮换。
- 预处理规模基线：`git count-objects -v` 当前为 `count: 1102`、`in-pack: 14355`、`packs: 3`、`size-pack: 158960`；`git status --porcelain` 为 1051 行。

## 2. 前置条件（全部满足才可进入执行审批）

### 2.1 全量 bundle 备份

只拟执行，当前未执行：

```powershell
New-Item -ItemType Directory -Force 'E:\agent-work\repo-backup' | Out-Null
git bundle create 'E:\agent-work\repo-backup\Marguerite-20261104-pre-rewrite.bundle' --all
git bundle verify 'E:\agent-work\repo-backup\Marguerite-20261104-pre-rewrite.bundle'
Get-FileHash 'E:\agent-work\repo-backup\Marguerite-20261104-pre-rewrite.bundle' -Algorithm SHA256
```

必须保存 bundle、SHA256 和 `git bundle verify` 输出。备份目录不是公开共享目录，访问权限需先核对。

### 2.2 确认没有第二个 clone 在推

本地无法单方面证明世界上没有其他 clone，必须由仓库所有者与所有协作者共同确认：

1. 暂停所有本地、CI、 Release 与其他会话的 push，保留当时的进程/任务清单。
2. 核对 `git ls-remote origin` 与 GitHub 分支页面，确认没有新提交进入：

```powershell
git ls-remote origin
gh api 'repos/KLJyouth1/Marguerite/branches' --paginate
```

3. 向全部协作者取得“已停止推送、已知将发生强制更新”的明确确认。没有确认就不执行。

### 2.3 远程必须非公开

**当前结论：不满足。** 必须二选一：

- 将现有仓库改为私有并复核；或
- 新建一个私有仓库作为改写后的目标，旧公开仓库保留只读封存，直到确认 key 已轮换且历史处理完毕。

若选择改私有，以下只是拟执行命令，当前未执行：

```powershell
gh repo edit KLJyouth1/Marguerite --visibility private
gh repo view KLJyouth1/Marguerite --json visibility
# 必须为 PRIVATE，才满足前置条件。
```

即使变成 PRIVATE，也必须视为 key 已经暴露过，**轮换仍是第一动作**。

### 2.4 其他硬门槛

- 用户明确批准本次历史改写及后续强制更新；不能用本方案代替批准。
- 在独立 mirror 中操作，不在当前 Dirty Worktree 中操作。
- 审阅 `docs/audit/2026-11-04-secret-history-scan.md`；替换规则只覆盖确认 `real` 的值，不批量处理 `unknown` 或 `fixture`。
- 保存改写前后的 refs、对象计数与扫描报告，确保可比较。

## 3. 拟执行的命令序列（当前未执行）

### 3.1 替换规则文件内容

拟写入 `E:\agent-work\secret-rewrite-rules.txt` 的内容如下。这里只有前缀与长度规则，没有完整 key：

```text
regex:sk-bfd59[A-Za-z0-9_-]{29}==>sk-REDACTED-20261104
```

该规则针对已确认的 35 位 key：`sk-` 3 字符 + `bfd59` 5 字符 + 后续 29 字符。若扫描复核发现实际字符集/长度不一致，必须先修正规则，不能盲目运行。

### 3.2 在独立 mirror 中改写

```powershell
# 前置：bundle verify 已通过、所有推送已暂停、远程为 PRIVATE、用户已明确批准。
New-Item -ItemType Directory -Force 'E:\agent-work\rewrite-mirror' | Out-Null
git clone --mirror 'E:\agent-work\repo-backup\Marguerite-20261104-pre-rewrite.bundle' 'E:\agent-work\rewrite-mirror\Marguerite.git'
Set-Location 'E:\agent-work\rewrite-mirror\Marguerite.git'

# 保存改写前 refs 与对象规模。
git show-ref --head | Out-File 'E:\agent-work\repo-backup\refs-before.txt' -Encoding utf8
git count-objects -v | Out-File 'E:\agent-work\repo-backup\objects-before.txt' -Encoding utf8
git tag -l | Out-File 'E:\agent-work\repo-backup\tags-before.txt' -Encoding utf8
git branch -a | Out-File 'E:\agent-work\repo-backup\branches-before.txt' -Encoding utf8

# 破坏性步骤：本文尚未执行。
git filter-repo --replace-text 'E:\agent-work\secret-rewrite-rules.txt' --force
```

注意：`filter-repo` 可能移除 mirror 中的 `origin` 配置；后续如需推送，必须重新登记私有目标，不能沿用公开目标而不复核。

## 4. 改写后的强制验证

```powershell
Set-Location 'E:\agent-work\rewrite-mirror\Marguerite.git'

# 1) 可达历史中该前缀必须为 0；空输出才算通过。
git log -S sk-bfd59 --all --oneline

# 2) 对象完整性。
git fsck --full

# 3) 清理旧引用与不可达对象，再做第二次全 blob 掩码扫描。
git reflog expire --expire=now --all
git gc --prune=now

# 4) 保存改写后规模。
git count-objects -v | Out-File 'E:\agent-work\repo-backup\objects-after.txt' -Encoding utf8
git show-ref --head | Out-File 'E:\agent-work\repo-backup\refs-after.txt' -Encoding utf8
git tag -l | Out-File 'E:\agent-work\repo-backup\tags-after.txt' -Encoding utf8
git branch -a | Out-File 'E:\agent-work\repo-backup\branches-after.txt' -Encoding utf8
```

必须逐项对比：

- `git log -S sk-bfd59 --all --oneline` 为空；随后按扫描报告的同一 ref/blob 口径重扫，不能只依赖 `log -S`。
- `git fsck --full` 无对象损坏。
- `size-pack`、唯一 blob 数和字节数前后对比；仓库变小只是结果之一，不能代替密钥为 0 的证据。
- 所有原有分支与 tag 均保留。对比 `refs-before/after`、`tags-before/after`、`branches-before/after`；只允许 commit OID 改变，不允许 ref 名称丢失。
- 工作树 HEAD 内容应与预期一致，除 key 替换外不得夹带其他文本变化。

**本方案不包含 push。** 推送改写后的所有分支与 tag 属于另一次破坏性审批，不能在未重新确认的情况下执行。

## 5. 从 bundle 回滚的完整命令

最安全的方式是恢复到一个新目录，不覆盖当前 Dirty Worktree：

```powershell
New-Item -ItemType Directory -Force 'E:\agent-work\repo-recovery' | Out-Null
git clone 'E:\agent-work\repo-backup\Marguerite-20261104-pre-rewrite.bundle' 'E:\agent-work\repo-recovery\Marguerite'
Set-Location 'E:\agent-work\repo-recovery\Marguerite'
git fsck --full
git show-ref --head
git remote -v
```

恢复后先核对 refs、tag 和关键文件，再决定如何替换工作副本或远程；不要直接在仍有未提交工作的目录里 reset。若必须恢复远程，也应把 bundle 中的 refs 先推到一个新的私有恢复仓库，复核后再替换目标远程。

## 6. 建议时机

1. **现在：立即轮换 key。** 这是不可等待的动作。
2. **暂不执行改写：远程仍为 PUBLIC，且未确认所有 clone 已停止推送。**
3. 只有在 key 已轮换、bundle 已验证、远程已确认 PRIVATE、协作者全部暂停、独立 mirror 已建立、替换规则已复核后，才提交一次单独的历史改写审批。
4. 改写后先验收，再单独决定是否强制更新远程；回滚包在验收完成前不得删除或公开。

**再次明确：本方案未执行，需用户点头。改写历史是破坏性操作，不可逆（除 bundle 恢复）。**
