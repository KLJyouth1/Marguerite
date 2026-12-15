# 项目技能源（仓库受跟踪）

`.trae/skills/` 是**本机安装副本**（被 `.gitignore:150` 忽略，不随仓库发布）；本目录才是源，两处 `SKILL.md` 必须逐字节一致。带 `README.md` / `checklist.md` 等兄弟 Markdown 的技能，安装时必须连同这些文件一起复制，否则源目录里的相对链接会在安装副本中断开。

> ## ⚠️ 「12/12」是词法覆盖，不是已生效
>
> 2026-11-09 的覆盖率口径是：3 个场景 × 3 条用户原话探针，`description` 里**逐字出现 ≥ 2 个关键词**记为命中。改前 3/12（其中只有 1 条是真命中，另 2 条是跨语境误命中），改后 12/12。**这只证明触发词写得够全，不证明技能会被选中，更不证明它真的拦住。**
>
> 下列三类说法绕开了词面，至今命中不了：
>
> 1. 只说「还是不行 / 怎么又坏了」，不给现象、不复述报错、没有对照组；
> 2. 没有全称量词的报告请求（「帮我看看这份报告」）—— 命中不了 `universal-claim-boundary`；
> 3. 纯英文口语（"it broke again, can you check"）—— 触发词表以中文场景词为主。
>
> **边界**：不覆盖语义近义改写、跨语言提问、只命中 1 个关键词的极短问句。要确认某个技能真的生效，只能按它「验证」段的探针句**新开一次会话实测**，别拿这张表当生效证据。
>
> 这张表本身现在有机械载体：`scripts/check-skill-manifest.py`（`verify.sh --core` / `--all` 调度）核对每份 `SKILL.md` 的 `name` / `description` 非空、`description` 命中触发词表、两份描述不相似（字符二元组 Jaccard，默认阈值 0.50）、目录名与 `name` 一致、文档里引用的技能路径真实存在；脚本每次运行先跑 `--self-check`，用缺 description / 空 description / 无触发词 / 近重复描述 / 目录名不符 / 幽灵引用六类坏样本证明它会红。

| 技能 | 什么时候会被命中 | 判据（一句话） |
|---|---|---|
| [gate-credibility-audit](gate-credibility-audit/SKILL.md) | 新增/修改门禁、长期全绿、出现 SKIP/baseline/--fast | 没见过它红，就不算有载体 |
| [failure-attribution](failure-attribution/SKILL.md) | 测试红、构建红、复现不了、两次结果不同 | 没有对照组，就没有定性 |
| [fixture-authenticity](fixture-authenticity/SKILL.md) | 测试过了但产物不对、mock/seed/往返丢字段 | 先把产品改坏，看测试会不会红 |
| [universal-claim-boundary](universal-claim-boundary/SKILL.md) | 要写「已受控/已覆盖/已隔离/全部/零风险」 | 写不出不覆盖什么，就写不出已覆盖 |
| [marguerite-kickoff-contract](marguerite-kickoff-contract/SKILL.md) | 本仓库开工、改代码、跑门禁、声明完成 | 30 条可判定规则（R1–R4 优先） |
| [hidden-bug-hunt](hidden-bug-hunt/SKILL.md) | 大仓里找跨文件/递归/并发/时序的隐形缺陷，怀疑测试没覆盖到真路径 | 先最小复现与对照组定性，再最小修复 |
| [legacy-sdk-adaptation](legacy-sdk-adaptation/SKILL.md) | 接国内服务 SDK 或老框架，文档与实测不符、要最小侵入改造 | 先建版本矩阵，只包差异点，差异写成会红的用例 |
| [marguerite-ppt-craft](marguerite-ppt-craft/SKILL.md) | 做 PPT / 演示文稿 / 汇报材料，或要检查既有 pptx | 大纲 JSON → 编译 pptx → 渲染回读，不通过不返回成功 |
| [review-agent](review-agent/SKILL.md) | 改完代码要审、问「这版能不能合」、要看 diff 有没有真缺陷 | 五条判据全过才报，否则 No findings |
| [marguerite-server-deploy](marguerite-server-deploy/SKILL.md) | 把最新代码同步/发布到官网服务器、重启与健康检查、线上故障回滚 | 先备份、只覆盖代码、不碰 `.env`/DB/`downloads/`，健康三连全绿才算成功 |

## 安装（新机器 / 新同事）

```powershell
Get-ChildItem docs\agents\skills -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'SKILL.md') } | ForEach-Object {
  $dst = ".trae\skills\$($_.Name)"; New-Item -ItemType Directory -Force $dst | Out-Null
  Copy-Item (Join-Path $_.FullName '*.md') $dst -Force
}
```

重开会话后确认技能出现在可用列表里。逐字节一致性校验：

```powershell
Get-ChildItem docs\agents\skills -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'SKILL.md') } |
  ForEach-Object { "$($_.Name) $((Get-FileHash (Join-Path $_.FullName 'SKILL.md')).Hash -eq (Get-FileHash ".trae\skills\$($_.Name)\SKILL.md").Hash)" }
```

## 维护

改 `docs/agents/skills/<name>/SKILL.md` → 复制覆盖 `.trae/skills/`。不要反向同步（`.trae/` 是产物）。
每个技能的「验证」段是探针句：描述改过之后必须用探针句开一次新会话实测，确认它确实被选中。
