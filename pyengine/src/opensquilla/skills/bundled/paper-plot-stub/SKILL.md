---
name: paper-plot-stub
description: "Plot a results CSV (x, y_baseline, y_ours) as a two-line matplotlib chart and write a PDF. Demo-only."
when_to_use: "plot demo results to PDF"
description_zh: "将结果CSV（x, y_baseline, y_ours）绘制为matplotlib双线图并输出PDF。仅供演示。"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
metadata:
  {
    "platform": {
      "emoji": "📈",
      "requires": { "anyBins": ["python", "python3"] }
    }
  }
entrypoint:
  command: python {baseDir}/scripts/plot.py
  args:
    - "paper/results.csv"
    - --out
    - "paper/figure_1.pdf"
  parse: text
  timeout: 30
---

# paper-plot-stub

Turn a results CSV into a two-line figure (baseline vs ours) and a PDF.

## Run it

```bash
python {baseDir}/scripts/plot.py paper/results.csv --out paper/figure_1.pdf
```

- Use `execute_code` (or `exec_command` when the working directory must be the
  paper folder) to run the command above; do not re-implement the plotting by hand.
- Confirm the input first: `read_spreadsheet` on the CSV and check it has exactly
  the columns `x, y_baseline, y_ours`. If a column is missing, stop and report the
  columns you found instead of guessing.
- Check the output exists and is non-trivial (`list_dir` / `read_file` on the path,
  file size > 0) before telling the user it is ready.
- matplotlib must be importable. If `execute_code` reports `ModuleNotFoundError`,
  report that dependency instead of silently producing a placeholder figure.

## Contract

- Never invent data points: the figure must come from the CSV bytes.
- The PDF is the deliverable; the CSV is the source of truth.

