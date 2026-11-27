---
name: defensive-security
description: "Perform authorized defensive security review, hardening, secret exposure checks, dependency review, and incident evidence triage. Use for 网安技能、安全加固、漏洞排查和防御性审计."
when_to_use: "security hardening and secret checks"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: high
    capabilities: [filesystem-read, network-read]
---

# Defensive Security

Work only on systems and data the user is **authorized** to assess. Default to
read-only evidence collection and defensive remediation.

- Define owner, scope, allowed sources, and prohibited actions. Do not scan or
  attack third-party infrastructure, bypass authentication, harvest credentials,
  establish persistence, or create public exposure.
- Review configuration, reachable code paths, dependencies, logs, and secret
  handling. Redact secrets and personal data in all outputs.
- Network access is limited to explicitly approved endpoints and read-only
  evidence retrieval. No exploit delivery, password spraying, tunnel, or
  unapproved vulnerability scanner.
- Rate findings by reproducible impact and cite file/line or sanitized runtime
  evidence. Distinguish a vulnerable version string from a reachable exploit.
- Recommend least-privilege hardening and verification. Disruptive changes,
  credential rotation, firewall updates, and incident containment require the
  user's explicit action or approval.

This skill does not replace professional incident response or legal authority.
For skill-package supply-chain checks use `skill-security-audit`; for source
vulnerabilities use `vulnerability-bug-analysis`.
