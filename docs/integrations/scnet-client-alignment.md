# 与 SCNet 客户端（`C:\Program Files\scnet-client`）能力对齐

> 取证日期：2026-11-15。来源均为**实读文件**，不是推测：
> `resources/agent-plugins/plugins.json`、`resources/agent-plugins/*/.scnet-plugin/plugin.json`、
> `resources/agent-plugins/*/skills/*/SKILL.md`、`resources/` 目录清单。

## 1. 客户端是什么（实测结构）

Electron 桌面应用（`计算服务.exe`），`resources/` 下五个可复用面：

| 目录 | 作用 | 对本仓的价值 |
|---|---|---|
| `agent-plugins/` | 可安装插件包（`.scnet-plugin/plugin.json` + `skills/`） | 插件打包契约，可直接对齐 |
| `agent-skills/` | 内置技能（`<name>/SKILL.md`） | 技能文档规范（frontmatter + 参考真实工具名） |
| `cli/` | 客户端 CLI | 诊断/自动化入口 |
| `cua/` | 原生 GUI 驱动 | 桌面端自动化复用，不必自造第二套 |
| `agent-browser/` | 浏览器驱动 | 网页操控复用 |

## 2. 插件包契约（照抄字段，不臆造）

注册表 `plugins.json`：`schemaVersion` / `updatedAt` / `plugins[]`，每个插件含
`id`、`current`、`releases[]`（`version`、`publishedAt`、`protocolVersion`、`platforms`、
`path`、`sha256`、`size`、`manifest`、`skills[]`）。

单插件 `.scnet-plugin/plugin.json`：

```json
{
  "name": "image-generation",
  "version": "1.0.0",
  "description": "根据文字描述生成图片并保存到当前工作区。",
  "keywords": ["image", "illustration", "poster", "visual"],
  "paths": { "skills": ["./skills/image-generation"] },
  "interface": {
    "displayName": "图片生成",
    "shortDescription": "根据描述生成图片",
    "category": "media",
    "capabilities": ["media:image"],
    "developer": "SCNet",
    "starterPrompts": ["生成一张适合作为文章封面的图片"]
  }
}
```

要点：`interface.capabilities` 是**能力标识**（如 `media:image`），`starterPrompts` 是首启引导；
`skills[].path` 指向 `SKILL.md`，并附 `tools[]` 说明该技能会调用哪些工具。

## 3. 技能文档规范（客户端 SKILL.md 实读）

- frontmatter 只保留 `name` + `description`；
- 正文**点名真实工具**与参数：`video_gen`、`media`（角色 `first_frame` / `last_frame`）、
  `ratio`、`resolution`、`parameters`、`extract_last_frame`；
- 明确“文件路径不能只写进提示词”；
- 明确失败语义：服务拒绝的参数/角色要原样返回，不静默改写；
- 明确边界：视频任务**不支持跨客户端重启恢复**，不得承诺。

## 4. 本仓（Marguerite）应对齐的四件事

1. **插件包化**：为本仓已具备的六类能力（图片生成/视频生成/文档/表格/PDF/语音）补
   `.scnet-plugin/plugin.json`，字段与上表一致；这样同一包既能被客户端安装，也能被本仓技能目录加载。
2. **单一真源防漂移**：本仓现有 `skills/*.yaml`（引擎技能目录，`use_skill` 读取）与
   `skills/<name>/SKILL.md`（客户端形态）是两份载体。约定：YAML 是引擎真源，SKILL.md 由同一内容生成，
   并加校验脚本比对 `name` / `description` / 触发词，禁止两侧各写一套。
3. **媒体参数语义统一**：`media-gen-pipeline` / `video-edit-pipeline` 等技能必须使用客户端的角色名
   （`first_frame` / `last_frame`）与参数名（`ratio` / `resolution` / `parameters`），不自造别名。
4. **复用而非重造**：桌面自动化优先走客户端的 `cua/` 与 `agent-browser/`，本仓只保留桥接层，
   不再维护第三套点击/截图驱动。

## 5. 已知缺口（如实记录）

- `app.asar` 未解包，客户端 UI 内部实现（渲染层/状态机）未取证，本文不涉及；
- 插件协议版本 `protocolVersion: 1`，本仓若实现安装器需按该版本解析，不假设向前兼容；
- 客户端插件目录未见“分层图像（PSD）”能力包；本仓 `psd-layer-edit` 属新增能力，
  若要对客户端分发需按 §2 自建插件包（当前仅本仓可用）。
