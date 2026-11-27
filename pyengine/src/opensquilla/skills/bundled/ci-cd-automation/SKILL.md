---
name: ci-cd-automation
description: "Design, audit, and troubleshoot CI/CD workflows with reproducible builds, least-privilege permissions, tested deployment gates, and traceable evidence. Use for CI/CD与自动化、GitHub Actions、流水线和发布自动化."
when_to_use: "CI/CD pipelines and release gates"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: high
    capabilities: [filesystem-read, filesystem-write, network-read, subprocess]
    requires_tools:
      - exec_command
---

# CI/CD Automation

Build deterministic automation with explicit trust boundaries.

1. Inspect the existing pipeline, runtime versions, lockfiles, deployment
   environments, and branch protections before editing.
2. Apply **least privilege** to tokens and jobs; default to read-only and elevate
   only the step that needs it. Never print secrets or expose them to untrusted
   pull-request code.
3. Pin third-party actions/dependencies to immutable revisions where the
   platform supports it. Keep install and build steps reproducible.
4. Separate fast validation, full tests, artifact integrity, approval, and
   deployment. A skipped or unrun check is not a passing check.
5. Preserve logs, test counts, artifact hashes, and environment identity. Run
   local static checks where possible; do not claim hosted CI passed without a
   real run.

Do not trigger deployment, package publication, self-hosted runner execution,
or external workflow dispatch without explicit user authorization. For GitHub
operations reuse bundled `github`; for source changes reuse `code-task`.
