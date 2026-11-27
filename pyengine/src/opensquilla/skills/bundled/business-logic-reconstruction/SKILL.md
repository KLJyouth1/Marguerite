---
name: business-logic-reconstruction
description: "Reconstruct business logic from authorized source code and UI evidence into actors, flows, rules, states, data lineage, and verified documentation. Use for 从代码和UI逆向提取业务逻辑、业务规则梳理和 legacy 分析."
when_to_use: "recover business logic from code"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: medium
    capabilities: [filesystem-read, filesystem-write]
---

# Business Logic Reconstruction

Use only code, UI, API, and documentation the user is authorized to inspect.
Do not bypass access controls or infer hidden rules as facts.

## Evidence workflow

1. Inventory entry points: routes, commands, UI views/actions, events, data
   models, and external integrations. Link each to exact files/lines or UI
   captures.
2. Trace representative scenarios end to end: actor → trigger → validation →
   decision → state change → output/side effect.
3. Extract entities, permissions, preconditions, calculations, state machines,
   failure/compensation paths, and data ownership. Distinguish UI labels from
   actual enforced backend rules.
4. Mark every reconstructed rule as confirmed, inferred, or unknown and assign
   **confidence** with its supporting evidence. Contradictions stay visible.
5. Produce a business-readable document with a domain glossary, flow/state
   diagrams, rule table, data lineage, exception matrix, and open questions.
6. Verify a sample of rules against another independent path (test, runtime
   observation, API trace, or second implementation) and record the result.

Do not include secrets, personal data, or proprietary material in external
services. Write documentation only to the requested local destination. This
skill reconstructs existing behavior; it does not silently redesign it.
