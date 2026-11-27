---
name: summarize
description: Summarize, condense, or digest content
when_to_use: "summarize or condense content"
description_zh: "对内容进行总结、浓缩或摘要。"
always: false
triggers:
  - summarize
  - condense
  - digest
  - tldr
  - summary
provenance:
  origin: openclaw-derived
  license: MIT
  upstream_url: https://github.com/openclaw/openclaw
  maintained_by: OpenSquilla
---

# Summarize Skill

Host-tool workflow for condensing content without losing the parts the user will
act on.

## Procedure

1. **Get the bytes.** Local file → `read_file` (`offset`/`limit` for long files).
   PDF → `pdf` (`action: extract_text`). Spreadsheet → `read_spreadsheet`.
   Web page → `web_fetch`. Pasted text → use it directly.
2. **Measure before cutting.** If the source is longer than ~2,000 lines or has
   many sections, run `execute_code` to count sections/rows and print the
   outline only — do not paste the corpus back into the conversation.
3. **Compress to the reader's decision.** Keep: decisions, numbers with units,
   dates, owners, blocking issues. Drop: greetings, restated questions,
   duplicate bullets, hedging.
4. **Deliver in this shape.**
   - **一句话结论** — one sentence.
   - **关键点** — 3–5 bullets, each with the figure or date that makes it checkable.
   - **风险/待办** — only if non-empty, each with an owner or next action.
5. **Write to a file when it is long.** `write_file` for a summary over ~15 lines,
   then show the first lines and the path. Do not paste 100 lines into chat.

## Rules

- Never invent a number that is not in the source; when the source omits it, say
  "未给出".
- Keep the source language; do not translate unless asked.
- If the content is shorter than the requested summary, say so instead of padding.

