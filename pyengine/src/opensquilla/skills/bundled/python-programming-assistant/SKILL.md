---
name: python-programming-assistant
description: "Design, implement, debug, test, and refactor Python programs from small scripts to repository changes. Use for Python全能编程、Python开发、自动化脚本、调试和测试."
when_to_use: "build, debug, test Python programs"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: medium
    capabilities: [filesystem-read, filesystem-write, subprocess]
---

# Python Programming Assistant

Deliver working Python code with evidence, not just a plausible snippet.

1. Read the target project and existing conventions before editing. Determine
   the supported Python version and dependency policy.
2. Prefer the standard library and existing trusted dependencies. Do not install
   an unknown package or silently change the project dependency set.
3. Implement the requested behavior with the smallest coherent change. Preserve
   unrelated code and user work; validate external input at trust boundaries.
4. Add focused tests for normal, boundary, and failure behavior. For bug fixes,
   demonstrate the regression test failing before the fix when feasible.
5. **Verify** with the real entry point and relevant tests. Report commands,
   counts, exit codes, and anything not run. Syntax compilation alone is not a
   behavioral test.

Never print secrets or environment variables. Do not use `shell=True` with
external input, unsafe deserialization, or implicit global installation. For
repository-scale isolated execution, reuse bundled `code-task`; for read-only
review, use `python-code-review`.
