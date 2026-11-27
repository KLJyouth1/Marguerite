---
name: paper-experiment-stub
description: "Demo-only stub experiment for meta-paper-write: generates a deterministic results.csv seeded by topic hash. Not real science."
when_to_use: "generate demo paper results.csv"
description_zh: "meta-paper-write的仅演示用桩实验：根据主题哈希生成确定性的results.csv。并非真实科研。"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
metadata:
  {
    "platform": {
      "emoji": "🧪",
      "requires": { "anyBins": ["python", "python3"] }
    }
  }
entrypoint:
  command: python {baseDir}/scripts/gen_results.py
  args:
    - --topic
    - "{{ inputs.user_message }}"
    - --out
    - "paper/results.csv"
  parse: text
  timeout: 15
---

# paper-experiment-stub

Deterministic demo experiment: same topic phrase → same 20-row CSV, so figures
and tables stay stable across re-runs.

## Run it

```bash
python {baseDir}/scripts/gen_results.py --topic "<topic phrase>" --out paper/results.csv
```

- Run it through `execute_code` or `exec_command`; pass the topic phrase verbatim
  (it is hashed into the seed).
- Verify the result with `read_spreadsheet` (expect the columns
  `x, y_baseline, y_ours` and 20 rows) before any downstream plotting step.
- Pair it with the `paper-plot-stub` skill to turn the CSV into `figure_1.pdf`.

## Contract

This produces **demo** numbers, not measurements. Any write-up that uses it must
say so; never present these values as experimental results.

