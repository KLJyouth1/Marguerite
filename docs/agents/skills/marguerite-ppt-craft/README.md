# marguerite-ppt-craft 技能源（仓库受跟踪）

本目录是技能**源**，随仓库走；`.trae/` 已被 `.gitignore:150` 整目录忽略，那里的副本只是**本机安装副本**，不随仓库发布。
两处的 `SKILL.md` 必须逐字节一致：

```powershell
(Get-FileHash docs\agents\skills\marguerite-ppt-craft\SKILL.md).Hash -eq `
(Get-FileHash .trae\skills\marguerite-ppt-craft\SKILL.md).Hash
```

## 新机器 / 新同事：三步生效

```powershell
New-Item -ItemType Directory -Force .trae\skills\marguerite-ppt-craft | Out-Null
Copy-Item docs\agents\skills\marguerite-ppt-craft\SKILL.md .trae\skills\marguerite-ppt-craft\SKILL.md -Force
```

第 3 步：重开会话（或刷新技能列表），确认 `marguerite-ppt-craft` 出现在可用技能里。

- 出现了：说「做一份 PPT」时会被描述里的触发词命中，正文给版式选择表与三条硬规则。
- 没出现：退化读 `docs/audit/2026-11-09-ppt-capability-grading.md` 与 `scripts/ppt_deck.py --help`，能力仍在仓库里，不依赖技能层。

- 反例（10 条）：见 [anti-patterns.md](anti-patterns.md)；交付清单见 [checklist.md](checklist.md)；接入既有产物验收回路见 [acceptance-loop.md](acceptance-loop.md)。

## 依赖

| 能力 | 依赖 | 缺失时 |
|---|---|---|
| 生成 | `python-pptx`、`Pillow` | 直接失败，不降级 |
| 静态检查 | `PyMuPDF`、`Pillow`、`python-pptx` | 直接失败 |
| 渲染级取证 | 本机 WPS 或 Office + `pywin32` | 用 `--no-render`，并如实说明未取证 |
| 字体度量 | `C:/Windows/Fonts` 下的微软雅黑等 5 个字体 | 未知字体静默回退雅黑（已知缺口，见定级文档第 6 项） |

## 维护

- 改流程：先改本目录 `SKILL.md`，再复制覆盖 `.trae/skills/` 副本。
- 改判定：改 `scripts/ppt_quality/deck_check.py` 的阈值，并**同时**改 `pyengine/tests/test_skills/test_ppt_deck_gate.py`（门禁只许收紧，不许为了让样例变绿而放宽）。
- 不要反向同步：`.trae/skills/` 是产物，手改会在下次安装时被覆盖。
