---
name: git-security-collector
description: "Collect read-only Git evidence such as status, diffs, logs, revisions, and changed paths with secret redaction and provenance. Use for Git安全采集器、变更取证、提交历史审计和代码差异采集."
when_to_use: "collect read-only Git evidence"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: medium
    capabilities: [filesystem-read, subprocess]
---

# Git Security Collector

Collect the minimum evidence required for a review. All operations are
**read-only**: status, diff, log, show, rev-list, ls-files, and blame where
needed.

## Procedure

1. Confirm the repository root and requested revision range. Record commit SHA,
   branch/ref, collection time, and whether the worktree was dirty.
2. Use fixed argv forms for Git commands; never interpolate revision, path, or
   remote input into a shell string. Reject options that invoke external
   pagers, editors, hooks, filters, or upload/push behavior.
3. Capture only the approved paths/range. Reuse bundled `git-diff` for ordinary
   current-diff collection.
4. Scan collected text for credentials and sensitive paths before reporting.
   Redact secrets while preserving enough context to audit the change.
5. Deliver raw evidence only to an explicit local output path with its source
   SHA and collection command. Do not upload it or change Git configuration.

Never run clean, reset, restore, checkout, force-push, history rewriting, or
credential helpers. Missing history or inaccessible objects are reported as
unverified, not silently omitted.
