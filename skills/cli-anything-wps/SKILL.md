---
name: cli-anything-wps
description: "通过 COM 自动化在命令行操控 WPS Office（WPS 文字 / 表格 / 演示），支持文档建改、表格读写、幻灯片增删、样式与设计预设、数据驱动 PPT 生成，以及导出 DOCX/XLSX/PPTX/PDF/TXT/HTML/CSV。当用户要求用命令行、脚本或 CLI 批量处理 WPS 文档，或提到 WPS CLI、WPS 自动化、KWPS.Application、KET.Application、KWPP.Application、COM 操控 WPS、批量生成 WPS、数据驱动 PPT 时使用。"
description_zh: "命令行 / COM 自动化操控 WPS Office 的文档、表格与演示"
description_en: "Automate WPS Office Writer/Calc/Impress from the command line via COM"
version: "1.0.0"
author: yb2460
homepage: https://github.com/yb2460/cli-anything-wps
license: MIT
allowed-tools: shell_exec, read_file, write_file, edit_file
---

# cli-anything-wps（WPS Office 命令行操控）

上游项目：[yb2460/cli-anything-wps](https://github.com/yb2460/cli-anything-wps)（MIT）。
本工作台内置的是**改写版**：删掉了原稿里「本环境已 pip 安装、已验证可用」的环境假设，
改为安装前自检；命令结构与工作流保持上游语义。

## 使用前自检（必须真实执行，不得假设已就绪）

按顺序跑，任一步不满足就**停下来告诉用户缺什么**，不要凭空描述执行结果：

1. `cli-anything-wps --help` —— 命令不存在说明 Python 包未安装，提示用户在
   `pip install cli-anything-wps` 后重试；装不了就明确说「本机没有该 CLI」，转用别的路径。
2. 确认操作系统是 Windows 且装有 WPS Office：COM 通道只在 Windows + WPS 上成立；
   没有 WPS 时该技能整体不可用，不要用 Office COM（`Word.Application` 等）冒充。
3. 依赖：Python 3.10+、`pywin32`、`click`、`prompt-toolkit`（随包安装）。
4. COM ProgID：`KWPS.Application`（文字）、`KET.Application`（表格）、`KWPP.Application`（演示）。

## 命令结构

```
cli-anything-wps [全局选项] <命令> [参数]
全局选项：--json（JSON 输出，便于解析）、--project <.wps-cli.json>、--dry-run（不写盘）
命令：
  document  文档管理：new / open / save / info
  writer    文字：add-paragraph / heading / list / table / image
  calc      表格：set-cell / get-cell / set-range / merge-cells
  impress   演示：add-slide / remove-slide / set-content / add-element
  style     样式：create / modify / list / apply / remove
  preset    设计预设：list / info / apply（academic / consultant / business / tech）
  export    导出：render <文件> -p <docx|xlsx|pptx|pdf|...>
  session   会话：status / undo / redo / history
  repl      交互式 REPL
```

## 标准工作流

1. `document new --type <writer|calc|impress> --name <名称>` 建项目（加 `--json` 拿项目句柄）。
2. 用 `--project <项目文件>` 连续执行 writer/calc/impress 子命令写入内容。
3. 需要统一样式时 `preset apply <预设名>`：academic（深蓝学术）、consultant（咨询）、
   business（商务）、tech（近黑科技）。
4. `export render <输出文件> -p <格式>` 导出，支持 docx/xlsx/pptx/pdf/txt/html/csv。
5. 每步用 `--json` 解析返回，或用 `session status` 核对；不确定时先 `--dry-run` 预演。

## 关键约束

- 这是命令行自动化通道，与 GUI 手动编辑是两条路径。用户要成稿级视觉精修时，
  本技能只用于可脚本化的批量/数据驱动部分，不替代 GUI 精修，也不承诺做到像素级。
- 调用会经 COM 驱动 WPS。**用户可能正在前台使用 WPS**：禁止用 `taskkill /F /IM wps.exe`
  或 `app.Quit()` 强制结束，否则会关掉用户未保存的文档；优先复用现有实例，
  必要时才新建独立自动化实例。
- 画布与坐标：演示默认 960×540；元素不超出画布、`y+h ≤ 518`；标题与首个内容元素留间距。
- 中文文本内引用优先用「」；导出 PDF 后应回读核验：无文字溢出、无字体方块、PPTX 与 PDF 一致。
- 质量自检 5 维度：visual（视觉层级）、pedagogy（叙事）、proofreading（拼写/溢出）、
  parity（格式一致性）、substance（数据准确/引用）。

## 最小验证

```
cli-anything-wps --help
cli-anything-wps --json document new --type writer --name test
```

两条中任一条失败，就如实报告失败原因与退出码，不要继续后续生成步骤。
