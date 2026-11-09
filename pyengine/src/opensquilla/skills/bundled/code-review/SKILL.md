---
name: code-review
description: "Review code, commits, branches, pull requests, and diffs for correctness, regressions, security, tests, and maintainability. Use for 代码评审、code review、PR/MR审查和提交前检查."
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: low
    capabilities: [filesystem-read, subprocess]
---

# Code Review

Review the requested change, not unrelated legacy code. Default to read-only.

1. Establish the exact base/head or diff and read surrounding code and tests.
2. Check behavior, failure paths, concurrency, compatibility, security,
   performance where relevant, and whether tests exercise the changed contract.
3. Report only actionable findings with a concrete trigger and impact. Every
   finding needs **file and line** evidence; if the line moved, cite the symbol
   and current revision too.
4. Order by severity: blocker, high, medium, low. Separate confirmed defects
   from questions and unverified concerns. Do not manufacture style findings.
5. Run focused checks when the repository is trusted and the user requested
   review allows execution. Otherwise mark tests `NOT_RUN`.

Do not edit code during a review unless the user separately asks for fixes.
For a three-perspective current-diff review, the experimental
`meta-codereview-current-diff` is a narrower alternative, not a bundled stable
replacement for this general review workflow.
