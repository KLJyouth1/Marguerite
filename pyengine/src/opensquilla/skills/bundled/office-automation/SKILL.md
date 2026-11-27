---
name: office-automation
description: "Read and safely edit Word, Excel and PowerPoint OOXML files, fill document templates, write formulas, create or replace presentation content, detect WPS/Microsoft Office COM backends, and export PDF without executing macros. Use for WPS Writer/Spreadsheets/Presentation and .docx/.xlsx/.pptx automation."
when_to_use: "edit Word, Excel, PowerPoint files"
description_zh: "读取并安全编辑 Word、Excel、PowerPoint OOXML 文件，填充文档模板、写入公式、生成或替换演示内容、探测 WPS/微软 Office COM 后端并导出 PDF；全程不执行宏。适用于 WPS 文字/表格/演示及 .docx/.xlsx/.pptx 自动化。"
triggers:
  - WPS
  - Word
  - Excel
  - PowerPoint
  - docx
  - xlsx
  - pptx
  - 办公自动化
  - 文档模板
  - 批量替换
provenance:
  origin: marguerite-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: Marguerite
metadata:
  platform:
    requires:
      anyBins: [python, python3]
    capabilities: [fs_read, fs_write, com_automation]
entrypoint:
  command: python {baseDir}/scripts/office_cli.py
  stdin: "{{ with | tojson }}"
  parse: json
  timeout: 150
---

# Office Automation

Inside a meta-skill DAG this skill runs as a `skill_exec` step (a DAG step kind,
not a host tool) with the request fields in `with_args`. Standalone, run
`python {baseDir}/scripts/office_cli.py` and pass one UTF-8 JSON object on stdin.
Every response has `ok`, `operation`, `result`, and `error`; domain failures return
`ok:false` with a stable error code instead of an ambiguous success message.

## Operations

| Operation | Required fields beyond `operation` | Result highlights |
|---|---|---|
| `capabilities` | none | OOXML modules, registered COM ProgIDs, LibreOffice path |
| `word_read` | `input_path` | paragraphs, styles, tables, counts, truncation |
| `word_fill` | `input_path`, `output_path`, `values` | replacements, source/output hashes, copy mode |
| `word_replace` | `input_path`, `output_path`, `replacements`, `allow_batch_replace:true` | per-expression counts |
| `excel_read` | `input_path`; optional `sheet`, `cell_range`, `data_only` | typed cells and formula count |
| `excel_write` | `output_path`, `changes`; optional `input_path` | changed cells, sheets, output hash |
| `ppt_read` | `input_path` | slide titles, layouts, shapes and text |
| `ppt_create` | `output_path`, `slides`; optional `template_path` | basic compatibility generation, not the high-quality path |
| `ppt_quality_create` | `scene`, `output_path`; optional `render`, `refine`, `defective` | scene-specific OOXML deck, rendered slides, audit JSON and correction log |
| `ppt_replace` | `input_path`, `output_path`, `replacements`, `allow_batch_replace:true` | per-expression counts |
| `ppt_build` | `outline` or `outline_path`, `output_path`; optional `allow_overwrite`, `render`, `check`, `strict` | deck built from an outline, plus render and check report |
| `ppt_check` | `input_path`; optional `output_dir`, `render` | layout/overflow audit report for an existing deck |
| `word_export_pdf` / `excel_export_pdf` / `ppt_export_pdf` | `input_path`, `output_path` | selected backend, verified PDF hash |

`timeout_seconds` is supported on every operation (default 30, maximum 120). The
skill manifest adds an outer 150-second process limit. COM is only needed for PDF
export; all other operations use OOXML and work without Office installed.

`ppt_quality_create` is the preferred presentation path for `academic_competition`,
`product_launch`, and `project_retro`. It uses integer-EMU DrawingML, native charts
and tables, deterministic font resolution, text fitting, image DPI checks, and a
rendered audit. WPS COM is used only for PDF rendering and verification, never as
the primary layout writer. `defective=true` additionally produces a real before/after
QA pair; `refine=false` disables render-residual compensation.

## Safety contract

- Only `.docx`, `.xlsx`, and `.pptx` are accepted. Macro-enabled files, VBA parts,
  macro sheets, and ActiveX are rejected with `MACRO_CONTENT_BLOCKED`.
- Writes target a different output file by default. Existing outputs and in-place
  writes require `allow_overwrite:true`; writes use a temporary sibling and atomic replace.
- Batch replacement requires `allow_batch_replace:true`. Each replacement may set
  `expected_count`; mismatches abort without installing the output.
- Formula cells require both `kind:"formula"` and `allow_formulas:true`. Plain text
  beginning with `=` remains text. External links, DDE, web-service formulas, and
  command-shaped formulas are rejected.
- COM export disables macros and link updates, opens read-only, restores application
  security settings, closes only the document it opened, and never kills Office processes.
- There is no macro execution, arbitrary Python, shell command, document deletion,
  or generic COM dispatch operation.

Example:

```json
{
  "operation": "word_fill",
  "input_path": "D:/work/template.docx",
  "output_path": "D:/work/filled.docx",
  "values": {"{{NAME}}": "张三"},
  "timeout_seconds": 30
}
```

Pure OOXML does not calculate formulas or render PDFs. After `excel_write`, formula
recalculation is reported as `pending_application_open`; use an installed Office
backend to open/save when calculated caches are required. Complex OLE, animation,
and layout fidelity is not claimed solely from ZIP validation.
