# WPS / Office 自动化调研与 Marguerite 内置化验证记录

日期：2026-11-07  
范围：源码级竞品调研、独立 bundled skill、纯 OOXML 与 WPS COM 实机验证。  
状态：本任务定向测试与真实 WPS 操作通过；**未运行全仓 `--clean --all`，本文不是全仓全绿声明**。

## 1. 调研方法与判断口径

- 通过 `gh` 实时读取仓库元数据、LICENSE、默认分支 HEAD、文件树和实际实现；主会话再次核对仓库许可证与 HEAD，并抽查 `taskkill` / `exec` 风险源码。
- 「能做事」仅指能在源码中定位实现，不等于本会话执行了上游项目。上游项目均未安装或运行。
- 只有 README 宣称、源码未接线的项目单独标出；网络或反爬阻挡不作猜测。
- 许可证层面允许商用不代替 WPS / Microsoft Office 本体授权，也不等于免除许可声明、copyleft 或再链接义务。

## 2. 候选清单

| 项目 | 许可证 / 商用判断 | 默认分支最新提交（本次核查） | 源码确认的能力与路径 | 依赖、边界与风险 |
|---|---|---|---|---|
| [yb2460/harness-anything](https://github.com/yb2460/harness-anything)（原 `cli-anything-wps` 地址重定向） [cite:1] | MIT，可商用并保留声明 | 2026-10-09 `e1924f8` | WPS COM；Writer/Calc/Impress 生成、替换、公式、DOCX/XLSX/PPTX/PDF 等导出 | Windows+WPS+pywin32；硬编码 `KWPS/KET/KWPP`；PPT 固定执行 `taskkill /F /IM wps.exe`；不是通用现有文件编辑器 |
| [jp10b/office-mcp](https://github.com/jp10b/office-mcp) [cite:2] | **无 LICENSE，不采用其代码** | 2026-10-21 `d86b545` | Word/Excel/PPT COM；模板、区域、公式、图表、PDF | Windows+MS Office；未见 WPS ProgID；写文件和 Office 生命周期需约束 |
| [ykarapazar/word-mcp-live](https://github.com/ykarapazar/word-mcp-live) [cite:3] | MIT | 2026-10-06 `12bbff9` | Word COM + python-docx；实时插入/替换/表格/保存/PDF | 主要面向 MS Word；未复用其实时编辑模型 |
| [sbroenne/mcp-server-excel](https://github.com/sbroenne/mcp-server-excel) [cite:4] | MIT | 2026-11-03 `32174cb` | C# COM；区域、公式、图表、透视表、PDF、Power Query、VBA | `Application.Run` 可执行宏；即使有审批也不把宏入口带入本实现 |
| [sbroenne/mcp-server-powerpoint](https://github.com/sbroenne/mcp-server-powerpoint) [cite:5] | MIT | 2026-10-24 `ef33cb8` | C# COM；模板、页/形状/文本/表格/图表、PDF/图片导出 | Windows+PowerPoint+.NET；源码注明 `.pptm` 宏安全加固未补齐 |
| [OfficeMCP/OfficeMCP](https://github.com/OfficeMCP/OfficeMCP) [cite:6] | **无 LICENSE，不采用** | 2025-05-28 `188140d` | 识别 MS Office 与 WPS ProgID；专用文档动作主要由调用者写 COM Python | `RunPython` 将开放 builtins 的代码交给 `exec`，属于任意代码执行面；明确排除 |
| [python-docx](https://github.com/python-openxml/python-docx) [cite:7] | MIT | 2025-06-16 `e454546` | 纯 OOXML：段落、表格、样式、图片、页眉页脚等 | 不渲染、不更新域；复杂部件保真需样本验证；复用现有依赖而非引入 CLI |
| [openpyxl](https://pypi.org/project/openpyxl/) [cite:8] | MIT | 官方 Heptapod 被 Anubis 阻挡，HEAD 未核实；PyPI 3.1.5 上传于 2024-06-28 | 纯 OOXML：区域、写入、公式、批量处理 | 不计算公式；不支持 `.xls`；写入使用 `keep_links=False`，字符串不自动升级为公式 |
| [python-pptx](https://github.com/scanny/python-pptx) [cite:9] | MIT | 2024-08-07 `278b47b` | 纯 OOXML：页结构、文本、形状、表格、图片、图表 | 不渲染；动画、OLE、复杂模板保真需实测 |
| [docxtpl](https://github.com/elapouya/python-docx-template) [cite:10] | LGPL-2.1（GitHub API） | 2026-07-07 `1f143fb` | Jinja 模板填充、循环/条件、富文本与图片 | 默认 Jinja 非沙箱；本轮只用字面值替换，不引入模板代码执行面或新依赖 |
| [libre-office-mcp](https://github.com/harshithb3304/libre-office-mcp) [cite:11] | MIT | 2026-10-23 `d0d5e10` | UNO headless Writer/Calc/Impress、公式重算、PDF；源码含禁宏/禁更新与副本写回 | 当前 Windows 路径依赖 Docker Desktop + Linux LibreOffice；本机未安装，未实机验证 |
| [Nelson MCP](https://github.com/quazardous/nelson-mcp) [cite:12] | MPL-2.0 | 2026-11-03 `06b3b48` | UNO 操作当前 Writer/Calc/Draw/Impress 文档 | `doc_open` 未见禁宏/禁更新参数；不原样接入 |

补充排除项：`yb2460/harness-anything-mac` 无 LICENSE；导出模块引用不存在的 `cli_anything.office.utils.wps_backend`，LibreOffice 转换函数无调用方，按「宣称未完整接线」排除。

## 3. 选型与内置化设计

### 3.1 方案比较

1. 直接修改现有 `docx/xlsx/pptx` 技能：文件少，但错误语义和安全开关会继续分裂，且 `docx` 脚本正被其他会话修改。
2. **采用：新增独立 `office-automation` bundled skill**。统一 schema、worker、错误、副本写入、OOXML 与 COM provider；旧技能不动。
3. 新增 Rust RPC / 修改 Rust 核心工具：会触碰用户禁止的热文件，且当前树不适合作为本任务的编译基线，因此不采用。

实现不包装第三方 CLI，不复制无许可证项目代码；复用仓库已有的 `python-docx/openpyxl/python-pptx/lxml/pydantic/pywin32` 依赖。

### 3.2 文件与职责

- `pyengine/src/opensquilla/skills/bundled/office-automation/SKILL.md`：触发词、依赖、入口、操作与安全契约。
- `scripts/schemas.py`：12 个操作的 Pydantic 模型、JSON Schema、额外字段拒绝、公式与审批开关校验。
- `scripts/office_cli.py`：唯一 JSON stdin/stdout 入口，2 MiB 请求上限、限时 worker、超时与协议错误结构。
- `scripts/office_worker.py`：操作分发和统一 `{ok, operation, result, error}` 返回。
- `scripts/ooxml_common.py`：OOXML 容器/宏检查、原子输出、哈希、跨 run 文本替换。
- `scripts/word_provider.py`：Word 正文/表格读取、模板填充、批量替换。
- `scripts/excel_provider.py`：Excel 区域读取、批量写入、公式、创建新工作簿。
- `scripts/ppt_provider.py`：PPT 页结构读取、从空白/模板生成、批量替换。
- `scripts/com_provider.py`：注册表探测、WPS/MS Office COM PDF 导出、禁宏与设置恢复。
- `pyengine/tests/test_skills/test_office_automation.py`：OOXML、schema、安全、COM 替身和真实 skill_exec 链路测试。

### 3.3 生产接入点

- `skills/paths.py::default_bundled_skills_dir` 指向当前包的 `skills/bundled`。
- `gateway/boot.py`  boot order 19 使用 `resolve_skill_layer_dirs()` 构造同一个 `SkillLoader`。
- `SKILL.md.entrypoint` 由 `skills/meta/executors/skill_exec.py` 渲染并执行；入口为 `python {baseDir}/scripts/office_cli.py`，stdin 为 `{{ with | tojson }}`，`parse=json`，外层超时 150 秒。
- 生产路径解析实测：`found=True`，`base_dir=D:\Downloads\Marguerite\pyengine\src\opensquilla\skills\bundled\office-automation`，`PRODUCTION_LOADER_EXIT=0`。
- 未修改 `core/src/plan/`、`core/src/guard/`、`core/src/gateway/methods.rs`、`core/src/gateway/chat.rs`，未 commit。

### 3.4 操作 schema 摘要

完整 JSON Schema 由 `capabilities` 的 `result.input_schemas` 返回；所有操作模型 `additionalProperties=false`，`timeout_seconds` 默认 30、最大 120。

| 操作 | 关键入参 | 主要返回 |
|---|---|---|
| `capabilities` | 无 | 依赖、COM 注册、LibreOffice、全部 JSON Schema |
| `word_read` | `input_path`; 可选表格/段落/字符上限 | 段落、样式、表格、计数、`truncated` |
| `word_fill` | `input_path`, `output_path`, `values`; 可选 `require_all` | 每项替换次数、模式、源/输出 SHA256 |
| `word_replace` | `input_path`, `output_path`, `replacements`, `allow_batch_replace:true` | 总/分项次数、期望次数校验 |
| `excel_read` | `input_path`; 可选 `sheet`, `cell_range`, `data_only`, `max_cells` | 带坐标/类型的单元格、公式数、是否重算 |
| `excel_write` | `output_path`, `changes`; 可选 `input_path`, `allow_formulas` | 写入数、公式数、工作表、重算状态、输出哈希 |
| `ppt_read` | `input_path`; 可选 `max_slides` | 页标题、版式、形状、表格、文本 |
| `ppt_create` | `output_path`, `slides`; 可选 `template_path` | 页数、模式、源/输出哈希 |
| `ppt_replace` | `input_path`, `output_path`, `replacements`, `allow_batch_replace:true` | 总/分项次数 |
| `word_export_pdf` | `input_path`, `output_path`; 可选 `application` | 后端、ProgID、PDF 哈希与验证标记 |
| `excel_export_pdf` | 同上 | 同上 |
| `ppt_export_pdf` | 同上 | 同上 |

`replacements[]` 为 `{find, replace, expected_count?}`。`changes[]` 为 `{sheet, cell, value, kind}`，`kind` 支持 `auto/text/number/boolean/formula`。`auto` 不把 `=` 开头字符串自动变成公式；公式必须同时指定 `kind:"formula"` 与 `allow_formulas:true`。

### 3.5 错误、超时与审批边界

- 写副本：`mode=copy`；新建：`mode=new`；同路径写：`mode=in_place`。
- 输出存在或同路径写入必须 `allow_overwrite:true`，分别返回 `OUTPUT_EXISTS` / `OVERWRITE_REQUIRED`。实际写入采用同目录临时文件 + `os.replace`。
- 批量替换必须 `allow_batch_replace:true`，否则 `APPROVAL_REQUIRED`；`expected_count` 不符则不安装输出。
- 公式需显式开关；外链、DDE、WebService、命令形公式返回 `UNSAFE_FORMULA`。
- `.docm/.xlsm/.pptm` 及 VBA、宏表、ActiveX 返回 `MACRO_CONTENT_BLOCKED`。没有宏执行、任意 Python、通用 shell 或通用 COM dispatch 操作。
- 每次 CLI 调用启动独立 worker；默认 30 秒、最大 120 秒，skill_exec 外层 150 秒。超时返回 `TIMEOUT(retryable=true)` 并终止 worker；`com_process_may_remain=true` 明确提示 COM 进程可能残留，不强杀 Office。
- COM 打开前设置 `AutomationSecurity=3`、关闭告警，Excel 另关事件；Word/Excel/PPT 分别禁链接更新、只读打开。只关闭本次打开的文档，恢复应用安全属性，应用进程保持运行并如实返回 `application_shutdown=left_running`。
- 其他稳定错误包括 `INVALID_PARAMS`、`UNKNOWN_OPERATION`、`INPUT_NOT_FOUND`、`INVALID_OOXML`、`UNSUPPORTED_FORMAT`、`SHEET_NOT_FOUND`、`INVALID_RANGE`、`PLACEHOLDER_NOT_FOUND`、`REPLACEMENT_NOT_FOUND`、`REPLACEMENT_COUNT_MISMATCH`、`BACKEND_UNAVAILABLE`、`COM_SECURITY_UNAVAILABLE`、`COM_OPEN_FAILED`、`COM_EXPORT_FAILED`、`EXPORT_INVALID`、`WORKER_*`。

## 4. 真实运行证据

### 4.1 环境与产物

本机实测：WPS Office `12.1.0.29690`；`KWPS.Application`、`KET.Application`、`KWPP.Application` 已注册；Python `3.14.0`；所需 Python 库均存在；LibreOffice 未安装。

| 操作 | 真实结果 | 产物与 SHA256 |
|---|---|---|
| Word 模板填充并回读 | 替换 2 处；回读「尊敬的张三：」「本次金额为 42.50 元。」 | `artifacts/office-automation-20261107/filled.docx`；35351 B；`736d8cdae393d1bdee83a8c7b7ded7b1c4e2aaf2c0babf751df272d959348f9e` |
| Excel 新建、批量写入并回读 | 6 个单元格，1 个公式；`B4 = SUM(B2:B3)`，类型 `f` | `report.xlsx`；4943 B；`5d37a06b8fba4de843648db576c83d7eb4e1308c9b2c53b063c199b2884b4709` |
| PPT 生成并回读 | 2 页；标题、版式、形状和正文一致 | `deck.pptx`；29283 B；`be5211ef8127315a44e435306f5d7c5ea89cc424a661af6908d48a9899b849b0` |
| WPS Writer PDF | `KWPS.Application`；1 页；可提取上述两段正文 | `filled.pdf`；52641 B；`4fbfcc4a19a401e79f07939417b21acc2f9dd00f4a3c515369a41d361ef0b37f` |
| WPS 表格 PDF | `KET.Application`；1 页 | `report.pdf`；28395 B；`1e70448aa0345ea8bf2d56cb5f56b375251050a370ab629351059f0a4eeac8cd` |
| WPS 演示 PDF | `KWPP.Application`；2 页；可提取两页标题与正文 | `deck.pdf`；47023 B；`0a777009981554ad58c727991dd2410ff3557d16628ff6b878b38106370725d1` |

`assert-deliverables.sh` 对六个 DOCX/XLSX/PPTX/PDF 主产物返回 `ASSERT_DELIVERABLES_EXIT=0`。另用 `pypdf` 独立回读页数与文本，非仅检查文件非空。

原位写入实测：未带开关返回 `OVERWRITE_REQUIRED`；带 `allow_overwrite:true` 后 `mode=in_place` 成功。真实写入还暴露了源哈希在替换后计算的问题，Word/Excel/PPT 三类已一起修复并加回归；修复后原位 Word 的源哈希为 `7f02b984…5ce7`，输出哈希为 `a30d434a…bc48`。

### 4.2 测试与静态检查

最新一次定向回归：

```text
python -m pytest tests/test_skills/test_office_automation.py tests/test_skill_docx.py tests/test_skill_xlsx.py tests/test_skills_provenance_contract.py -q
............................................. [100%]
45 passed in 13.40s
FINAL_PYTEST_EXIT=0

python -m ruff check src/opensquilla/skills/bundled/office-automation tests/test_skills/test_office_automation.py
All checks passed!
RUFF_EXIT=0
```

覆盖：纯 OOXML 读写回环、跨 run PPT 占位符、空占位符、输出覆盖、原位源哈希、宏拒绝、公式开关与危险公式、COM 禁宏/设置恢复、PPT `SaveAs(...,32)` 兼容、worker 错误、超时映射、JSON 错误、12 个 schema、生产 `SkillLoader → skill_exec → CLI → worker` 入口。

PPT 首次真机导出失败为 `COM_EXPORT_FAILED: The Python instance can not be converted to a COM object`。对照两个工作实现后确认应使用 `SaveAs(path,32)`，先添加失败测试再修改，最终真机导出 2 页 PDF 成功。

## 5. 已完成、未做与后续接线

### 已完成

- 自有 bundled skill 与生产 loader / skill_exec 接入，不依赖第三方 CLI。
- Word 正文/表格读取、字面值模板填充、批量替换、副本/原位写、WPS PDF。
- Excel 区域读取、创建/写入/批量处理、显式公式、副本/原位写、WPS PDF。
- PPT 页结构/文本读取、空白或模板生成、批量替换、WPS PDF。
- 统一 schema、校验、错误码、worker 超时、覆盖/批量/公式开关、宏与 ActiveX 拒绝、源/输出哈希。
- 真实 WPS 三类打开与 PDF 导出、PDF 独立回读、45 条定向测试、Ruff、产物断言。

### 未做 / 受限

- **LibreOffice UNO 未实现也未验证**：本机未安装；当前只探测 `soffice/libreoffice`。
- **MS Office COM 未做真机验证**：本次真实导出全部明确指定并验证 WPS，注册表里的 MS ProgID 不当作 MS Office 实测成功。
- 不支持旧二进制 `.doc/.xls/.ppt`，不支持宏启用文档；没有纯 OOXML PDF 渲染器。
- OOXML 不计算公式；`excel_write` 明确返回 `recalculation=pending_application_open`，不宣称回写了公式缓存值。
- 模板填充是字面值替换，不含 Jinja 循环/条件；未实现高级排版、图表编辑、OLE/动画保真。ZIP/文本回读不等于复杂版式完全保真。
- 本次接入的是 **pyengine bundled skill / skill_exec**。未新增 Rust `skills/*.yaml` 同名 prompt 条目，也未新增 gateway RPC；Rust `list_skills` 不会因此自动显示该技能。
- COM 应用进程保持运行；只关闭本次打开的文档。超时 worker 会终止，但 COM 进程可能残留，返回中已显式标记。
- 未运行全仓 `bash scripts/verify.sh --clean --all`：当前工作区有大量其他会话改动，遵守本任务热文件和并发约束，不能用本次定向结果冒充全仓全绿。

### 如需 Rust 技能目录也展示

新增一个独立 `skills/office-automation.yaml` 作为路由提示，指向 pyengine 的 `office-automation` 技能，不复制实现、不硬编码本机仓库路径；在打包环境验证 `{baseDir}` / sidecar 路径后再启用。若要求 Rust 直接 RPC 调用，则先单独设计新 adapter 的注册与审批桥，列出需改函数，仍不直接改本任务禁止的四个热文件。

## Sources

- [cite:1] https://github.com/yb2460/harness-anything/commit/e1924f8499ad6aaa11c579d5492205cfaa89c5d6 ；COM/PPT 实现：`WPS/ppt-engine/pptengine/wps.py`。
- [cite:2] https://github.com/jp10b/office-mcp/commit/d86b545506af70145d6ebddccf6f2b48dc5fc001 ；`bridge/controllers`。
- [cite:3] https://github.com/ykarapazar/word-mcp-live/commit/12bbff97873bbce38be2dde52af4a6209a92a381 ；`word_document_server/core/word_com.py`。
- [cite:4] https://github.com/sbroenne/mcp-server-excel/commit/32174cbf6fd6c83af6a39e10722da5eb3dcbff7c ；`RangeCommands.Values.cs`、`VbaCommands.Operations.cs`。
- [cite:5] https://github.com/sbroenne/mcp-server-powerpoint/commit/ef33cb810a967cb7fc2272f51ec0f579e684d6d4 ；`PresentationCommands.cs`、`ExportCommands.cs`。
- [cite:6] https://github.com/OfficeMCP/OfficeMCP/commit/188140dc784f53d66da566696072f47d29fa795a ；`src/officemcp/OfficeMCP.py` 的 `RunPython/exec`。
- [cite:7] https://github.com/python-openxml/python-docx/commit/e45454602b53e8e572b179ccf1c91093ec9f4ed7 ；`src/docx/api.py` 与测试。
- [cite:8] https://pypi.org/project/openpyxl/ ；https://foss.heptapod.net/openpyxl/openpyxl （本次被反爬阻挡，HEAD 未核实）。
- [cite:9] https://github.com/scanny/python-pptx/commit/278b47b1dedd5b46ee84c286e77cdfb0bf4594be ；`src/pptx/api.py` 与测试。
- [cite:10] https://github.com/elapouya/python-docx-template/commit/1f143fbe86c19ecb28c3205d5f4b1547c7e2d7ad ；`docxtpl/template.py`。
- [cite:11] https://github.com/harshithb3304/libre-office-mcp/commit/d0d5e10161bd1462f85318f5221adebf7e8e6754 ；`worker/session.py` 与 Calc 测试。
- [cite:12] https://github.com/quazardous/nelson-mcp/commit/06b3b48b3501afba804b98798c543965798da537 ；`plugin/modules/doc/tools/file_ops.py`。
