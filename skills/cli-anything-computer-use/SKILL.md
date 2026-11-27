---
name: cli-anything-computer-use
description: 用 CLI-Anything 的有状态应用 CLI 替代盲点像素：先发现 harness，再用 app_cli 执行 Blender/GIMP/LibreOffice/Inkscape/OBS/Krita/Kdenlive/Shotcut/Audacity/FreeCAD 等软件的项目编辑与导出，校验真实产物；CLI 不覆盖时才退回 UIA 或键鼠（触发：电脑操控、桌面软件自动化、批量改图、文档转换、视频剪辑、3D 场景）
version: 1.0.0
author: marguerite
allowed-tools: [computer_use, read_file, list_dir, file_info]
intent:
  - 电脑操控
  - 桌面软件自动化
  - CLI-Anything
  - 批量改图
  - 文档转换
  - 视频剪辑
  - 3D 场景
---

# CLI-Anything 电脑操控

这一页只解决一件事：**能用应用自己的命令完成的操作，不要用鼠标去点。**

上游是香港大学 HKUDS 的 [`CLI-Anything`](https://github.com/HKUDS/CLI-Anything)（Apache-2.0），
本仓库 vendored 在 `third_party/external/CLI-Anything`。它把 GUI 软件的项目模型映射成
「有状态 CLI + JSON 输出 + 可校验产物」，与像素点击相比更稳、更可审计，也不受分辨率和焦点影响。

## 选择顺序（从强到弱）

1. **`app_cli`**：CLI-Anything 覆盖的应用优先。
2. **`desktop_action`**：Windows UIA 能读到控件的应用。
3. **`computer_use` 的像素动作**：画布类、自绘 UI、前两者都不可用时才用。

不要因为「以前用坐标点过」就继续点；先用 `app_cli_list` 查是否有 harness。

## 第一步：发现

```json
{"action":"app_cli_list"}
```

旧写法仍兼容，但会按可写动作走人工审批；新调用优先用 `app_cli_list`。

```json
{"action":"app_cli","app":"list"}
```

返回 `apps[]`，每项含 `app`/`display`/`module`/`path`。省略 `app` 与 `list` 等价。

## 第二步：执行

参数：

| 参数 | 必填 | 说明 |
|---|---|---|
| `action` | 是 | 执行用 `app_cli`；只读发现用 `app_cli_list` |
| `app` | 否 | harness id，如 `libreoffice`/`gimp`/`blender`/`obs-studio`；省略即列出 |
| `argv` | 否 | JSON 字符串数组，如 `["writer","add-heading","-t","标题","-l","1"]`；省略时执行 `--help` |
| `project` | 否 | **既有**项目 JSON，自动作为 `--project`；必须位于工作区内；不要把它再写进 `argv` |
| `timeout_ms` | 否 | 内部超时，默认 120000，范围 1000..300000 |
| `timeout_sec` | 否 | 外层工具超时；长导出可显式给 300 |

适配层会自动在子命令前加 `--json`，并用 `python -m <module>` 直连，不经 shell。
`argv` 必须是 JSON 数组，不接受 `"writer add-heading"` 这种 shell 字符串。

### LibreOffice：新建 Writer 并导出 HTML

```json
{
  "action":"app_cli",
  "app":"libreoffice",
  "argv":["document","new","--type","writer","--name","周报","-o","report.json"]
}
```

```json
{
  "action":"app_cli",
  "app":"libreoffice",
  "project":"report.json",
  "argv":["writer","add-heading","-t","本周进展","-l","1"]
}
```

```json
{
  "action":"app_cli",
  "app":"libreoffice",
  "project":"report.json",
  "argv":["export","render","report.html","--preset","html","--overwrite"]
}
```

新建项目用 `-o`，**不要**同时传 `project`：`--project` 会在子命令前打开文件，
文件不存在时 CLI 会如实报 `FileNotFoundError`。

### GIMP：建画布并渲染 PNG

```json
{"action":"app_cli","app":"gimp","argv":["project","new","--width","1280","--height","720","-o","cover.json"]}
```

```json
{"action":"app_cli","app":"gimp","project":"cover.json","argv":["export","render","cover.png","--overwrite"]}
```

### Blender：场景 + 生成 bpy 脚本

```json
{"action":"app_cli","app":"blender","argv":["scene","new","--name","Shot01","-o","shot.json"]}
```

```json
{"action":"app_cli","app":"blender","project":"shot.json","argv":["render","execute","shot.png","--overwrite"]}
```

Blender 未安装时，`scene/object/material` 等编辑仍可生成项目 JSON 与 bpy 脚本；
`render execute` 需要真实 Blender 可执行文件，失败就如实报告，不要假装渲染成功。

## 第三步：验证

命令返回 `Success` 只代表进程退出码为 0。必须再核对产物：

- 文件真实存在且非空：`file_info` / `list_dir`；
- 内容是目标格式：PNG 看尺寸，DOCX/XLSX/PPTX 看 ZIP/OOXML，HTML 看文本；
- 需要视觉确认时，再截图或用 `computer_use(action="screenshot")` 看最终画面。

工具回执里的 `metadata` 会带 `cli.app_id`、`cli.command`、`cli.exit_code`、`cli.duration_ms`、
`cli.stdout_truncated`、`cli.stderr_truncated`；这些是审计证据，不要丢。

## 失败处理

| 返回码 | 含义 | 下一步 |
|---|---|---|
| `CLI_ANYTHING_NOT_FOUND` | 没找到 vendored 仓库 | 设置 `MARGUERITE_CLI_ANYTHING_ROOT`，或把仓库放到工作区 `third_party/external/CLI-Anything` |
| `CLI_ANYTHING_APP_UNKNOWN` | app id 不在发现列表 | 先 `app_cli_list` 列出可用应用，不要猜 |
| `CLI_ANYTHING_BAD_ARGV` | argv 不是 JSON 数组 / 含 `repl` / 参数过长 | 改成 JSON 字符串数组；REPL 会等 stdin，禁止 |
| `CLI_ANYTHING_BAD_PROJECT` | project 越界或含 `..` | 把项目放到工作区内 |
| `CLI_ANYTHING_BAD_ARGV`（`--project`） | `argv` 里写了 `--project` | 删掉它，改用 `project` 参数 |
| `CLI_ANYTHING_EXIT` | CLI 非零退出 | 读 stderr 的 traceback；不要把它当成功 |
| `CLI_ANYTHING_PYTHON_NOT_FOUND` | 找不到 Python | 安装 Python 3.10+，或用 `MARGUERITE_PYTHON` 指定 |
| `Timeout` | 超时 | 缩小任务/提高 `timeout_ms`，或换更小的批处理 |

## 纪律

1. **不猜 app 名**：先发现，再执行。
2. **不拼 shell**：`argv` 是数组，适配层不经过 shell；不要把 `;`、`&&`、管道塞进参数期待被执行。
3. **不把退出码 0 当产物合格**：还要检查文件存在、格式与内容。
4. **不碰 REPL**：`repl` 会等待 stdin，工具调用必然挂死；用一次性子命令。
5. **不伪造失败为成功**：CLI 不支持、应用未安装、依赖缺失，都要如实报告并给出下一步。
6. **路径收敛**：`project` 限定工作区；导出路径尽量也放在工作区，便于验收与登记产物。

## 参考

- 上游规范：`third_party/external/CLI-Anything/cli-anything-plugin/HARNESS.md`
- 各应用技能：`third_party/external/CLI-Anything/skills/cli-anything-<app>/SKILL.md`
- 本文对应的代码：`core/src/tools/cli_anything.rs`、`core/src/tools/computer_use.rs`
