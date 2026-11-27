---
name: self-reflection
description: "Audit an agent's completed or attempted work against evidence, user constraints, and verification results, then identify concrete corrections. Use for 自我反思技能、复盘、质量自评和失败原因分析."
when_to_use: "audit finished work against evidence"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: low
    capabilities: []
---

# Evidence-based Self Reflection

Review observable actions and outputs, not hidden chain-of-thought. Return a
concise outcome assessment and corrective actions.

1. Restate the requested outcome and hard constraints in one compact checklist.
2. Compare each claim with **evidence**: real diffs, delivered files, command
   output, test counts, user-visible state, or cited sources.
3. Classify each item as verified, incorrect, incomplete, blocked, or not
   verified. Do not convert a tool call or intention into a success claim.
4. Identify the earliest incorrect assumption or missing verification that
   caused downstream trouble. Prefer one causal lesson over generic apologies.
5. Define the smallest corrective action and its falsifiable check. If nothing
   is wrong, say so without inventing residual risks.

Do not disclose private reasoning, credentials, or unrelated memory. Persist a
lesson only when the user asks or the established memory policy explicitly
allows it; reflection itself is not permission to write durable memory.
