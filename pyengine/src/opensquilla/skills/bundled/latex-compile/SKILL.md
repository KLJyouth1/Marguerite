---
name: latex-compile
description: "Compile a LaTeX project (xelatex × bibtex × xelatex × xelatex) and report the log tail. Demo-only."
when_to_use: "compile a LaTeX project to PDF"
description_zh: "编译LaTeX项目（xelatex × bibtex × xelatex × xelatex）并报告日志末尾。仅供演示。"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
metadata:
  {
    "platform": {
      "emoji": "📄",
      "requires": { "anyBins": ["xelatex"] }
    }
  }
entrypoint:
  command: python {baseDir}/scripts/compile.py
  args:
    - "paper/paper.tex"
  assemble:
    - into: "paper/paper.tex"
      from_template: |
        \documentclass[11pt]{article}
        % xelatex is Unicode-native — do NOT use inputenc (incompatible)
        \usepackage{amsmath}
        \usepackage{amssymb}
        \usepackage{amsfonts}
        \usepackage{graphicx}
        \usepackage{hyperref}
        \title{ {{ inputs.user_message | truncate(80) }} }
        \author{OpenSquilla meta-paper-write}
        \date{\today}
        \begin{document}
        \maketitle
        {{ outputs.draft_abstract }}
        {{ outputs.revised_body }}
        \bibliographystyle{plain}
        \bibliography{references}
        \end{document}
  parse: text
  timeout: 120
---

# latex-compile

Compile a LaTeX project to PDF and report the log tail. Inside a meta-skill DAG
the orchestrator renders `paper/paper.tex` from the `entrypoint.assemble` block
and runs this script; standalone, use the host flow below.

## Run it standalone

1. **Check the toolchain first** — run this through `execute_code`:

   ```python
   import shutil
   print({name: shutil.which(name) for name in ("xelatex", "bibtex", "latexmk")})
   ```

   `None` for `xelatex` means the compile cannot work here.

2. **Compile** (only when `xelatex` exists):

   ```bash
   python {baseDir}/scripts/compile.py paper/paper.tex
   ```

3. **Read the result**: the script prints the log tail. Show the first real
   LaTeX error (`! ...` line) rather than the whole log; fix, then re-run.

## When xelatex is missing

Do not fake a PDF. Pick one and say which you chose:

- **No LaTeX available** → report the missing binary and offer the HTML/PDF
  route: generate the document text, then use `create_pdf_report` to render it.
- **Only PDF needed, no math fidelity** → `create_pdf_report` from the Markdown
  source, and state that LaTeX typesetting was skipped.

## Contract

- The PDF must be produced from the `.tex` bytes; never hand-write a PDF.
- Always report the compile status (success + page count, or the first error).

