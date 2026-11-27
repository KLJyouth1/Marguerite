---
name: code-review
description: "Review code, commits, branches, pull requests, and diffs for correctness, regressions, security, tests, and maintainability. Use for 代码评审、code review、PR/MR审查和提交前检查."
when_to_use: "review code, diffs, commits, PRs"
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

Perform a read-only, defect-first review of the requested change and return every
actionable finding. Review the requested change, not unrelated legacy code.

## Hard prohibitions

Do not modify files, create commits, push branches, post review comments, or
delegate the review to another agent. A review that edits, commits, or asks
another agent to decide has no accountable author, so it does not count as a review.

## Flag an issue only when all five are true

1. It affects correctness, security, performance, or maintainability in a
   **meaningful** way.
2. It is **discrete and actionable** — one defect with one fix, not "this area
   could be better".
3. It was **introduced by the reviewed change**.
4. The affected scenario or call path **can be demonstrated from the code** —
   name the path, function, or call chain that reaches it.
5. **The author would probably fix it if they knew about it.**

If any criterion fails, drop the finding. This gate is what keeps a review
readable; a review that reports everything reports nothing.

## Do not report

- **Speculative concerns** — "this might race if…" without a demonstrable path.
- **Pre-existing problems** — history is not this change's debt. Mention one at
  most as a separate note, never as a finding.
- **Intentional behavior changes** — read the commit message, PR description,
  and project instructions first; a deliberate change is not a defect.
- **Style nits** that do not obscure the code.

**`No findings.` is a valid and expected result.** If no issue passes the five
criteria, say exactly `No findings.` Do not invent a finding to fill the result,
and do not pad the report with praise, summaries of the diff, or restated code.

## Establishing scope

1. Pin the exact comparison: base/head for a diff, the commit id, or the merge
   target for a branch review. Read the surrounding code and the tests that
   touch the changed contract.
2. For a **base-branch review**, compare what would actually merge rather than
   diffing the branch tip. Resolve the comparison ref to the branch's upstream
   when that upstream exists and is ahead of the local branch; otherwise use the
   local branch. Then run:

   ```
   git merge-base HEAD <comparison-ref>
   git diff <merge-base-sha>
   ```

   Diffing straight against the branch head counts other people's new commits
   as "things you deleted".

3. For patch-shaped changes, also check the patch grammar/parse result before
   reviewing semantics: a patch that does not apply is an environment error, not
   a model error, and must be reported as such.

## What to check

Behavior, failure paths, concurrency, compatibility, security, and performance
where relevant; whether tests exercise the changed contract; whether the change
adds a silent catch, a swallowed error, or a fallback that turns a failure into
a success. Run focused checks only when the repository is trusted and the
requested review allows execution; otherwise mark tests `NOT_RUN`.

## Output format

One line per finding, ordered by severity:

```
[P1] Imperative finding title — path/to/file.rs:line
```

- `P0` release blocker / fatal · `P1` urgent · `P2` normal defect ·
  `P3` low impact but worth fixing.
- Every finding needs **file and line** evidence, cited as the **smallest range**
  that proves the defect in `path/to/file.rs:line` form, and keep it overlapping
  the reviewed diff. If the line moved, cite the symbol and the current revision.
- Put a one-paragraph trigger → impact explanation under the finding line only
  when the line alone is ambiguous.
- Report confirmed defects first; list questions and unverified concerns
  separately and label them as such.

For a three-perspective current-diff review, the experimental
`meta-codereview-current-diff` is a narrower alternative, not a bundled stable
replacement for this general review workflow.
