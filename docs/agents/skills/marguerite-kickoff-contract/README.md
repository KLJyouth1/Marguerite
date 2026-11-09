# marguerite-kickoff-contract 技能源（仓库受跟踪）

本目录是技能**源**，随仓库走；`.trae/` 已被 `.gitignore:150` 整目录忽略，那里的副本只是**本机安装副本**，不随仓库发布。
两处的 `SKILL.md` 必须逐字节一致：

```powershell
(Get-FileHash docs\agents\skills\marguerite-kickoff-contract\SKILL.md).Hash -eq `
(Get-FileHash .trae\skills\marguerite-kickoff-contract\SKILL.md).Hash
```

## 新机器 / 新同事：三步生效

```powershell
# 第 1、2 步：在仓库根目录执行
New-Item -ItemType Directory -Force .trae\skills\marguerite-kickoff-contract | Out-Null
Copy-Item docs\agents\skills\marguerite-kickoff-contract\SKILL.md .trae\skills\marguerite-kickoff-contract\SKILL.md -Force
```

第 3 步：重开会话（或刷新技能列表），确认 `marguerite-kickoff-contract` 出现在可用技能里。

- 出现了：开工时 description 里的触发词会把它命中，正文给 20 条一行版与完成前四道硬闸。
- 没出现：说明该环境不加载 `.trae/skills`，此时退化读 `docs/agents/08-kickoff-contract.md`（契约全文在仓库里，不依赖技能层）。

## 维护

- 改规则：先改 `docs/agents/08-kickoff-contract.md`，再同步本目录 `SKILL.md` 的一行版与触发词，最后复制覆盖 `.trae/skills/` 副本。
- 不要反向同步：`.trae/skills/` 是产物，任何手改都会在下次安装时被覆盖。
