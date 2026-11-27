---
name: python-code-review
description: "Perform read-only Python code inspection for correctness, security, typing, error handling, and test gaps. Use for Python代码检查助手、Python静态审查和提交前检查."
when_to_use: "read-only Python code inspection"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: low
    capabilities: [filesystem-read]
---

# Python Code Review

**Do not modify** the reviewed files. Inspect the actual source and produce
findings tied to line-level evidence.

- Check data flow, boundary validation, resource lifetimes, exception behavior,
  async/blocking interactions, typing assumptions, and Python-version support.
- Flag dangerous deserialization, dynamic evaluation, command construction,
  credential access, path traversal, unsafe SQL, and outbound data flows only
  when reachable and relevant.
- Use AST/static inspection when execution is unnecessary. Run linters or tests
  only if already installed, explicitly permitted, and against trusted code;
  never install an unreviewed dependency to complete a review.
- Distinguish errors from optional improvements. Include a minimal fix sketch
  and a regression-test recommendation for each confirmed defect.

Finish with scope reviewed, findings, checks actually run, and `NOT_RUN` items.
For educational line-by-line feedback use `python-code-tutoring`; for fixes use
`python-programming-assistant`.
