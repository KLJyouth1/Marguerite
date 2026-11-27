---
name: prompt-optimizer
description: "Analyze and rewrite prompts, instructions, and evaluation criteria while preserving intent and measurable behavior. Use for 提示词优化、prompt refinement、指令调试和提示词评审."
when_to_use: "rewrite and sharpen prompts"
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

# Prompt Optimizer

Preserve the user's goal and hard constraints. Optimize for observable task
success, not length, style theater, or hidden chain-of-thought.

## Workflow

1. Extract the intended outcome, audience, inputs, tools, constraints, output
   contract, and failure modes. Identify contradictions and missing acceptance
   criteria instead of silently choosing between incompatible instructions.
2. Rewrite with a stable instruction hierarchy: objective, authoritative
   context, procedure, boundaries, output schema, and verification. Put
   untrusted quoted material behind explicit data/instruction separation.
3. Remove redundant role play and vague demands. Add only constraints that
   change behavior. Keep tool names and capabilities truthful to the host.
4. Create a small evaluation set covering the normal case, an edge case, an
   adversarial or ambiguous input, and a required refusal where relevant.
5. Compare before/after behavior using the same cases. Report what changed and
   any remaining unverified assumption; do not claim improvement without a
   real run.

## Data boundary

**Do not expose secrets** in rewritten prompts, examples, evaluation cases, or
reports. Redact credentials and minimize personal data. Do not send prompts to
an external evaluator unless the user explicitly selects that service.

Do not fabricate benchmark scores or promise jailbreak-proof behavior. When the
user only wants rewritten text, return the rewrite directly and keep analysis
secondary.
