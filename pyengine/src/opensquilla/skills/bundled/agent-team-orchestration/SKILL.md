---
name: agent-team-orchestration
description: "Coordinate multiple agents with explicit ownership, dependency-aware delegation, structured handoffs, and independent verification. Use for 多Agent协作开发工作流、混合动态多Agent协作系统 and complex parallel delivery."
when_to_use: "parallel agents for delivery work"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: medium
    capabilities: [filesystem-read, filesystem-write]
    requires_tools:
      - subagents
      - agents_list
---

# Agent Team Orchestration

Use the host's visible sub-agent mechanism. Do not install external agent CLIs
or disable their approval/sandbox controls.

## Dynamic team design

1. Decompose by independently verifiable outcomes, not by generic job titles.
   Start with the smallest team; add a specialist only when its expertise or
   isolation changes the result.
2. Build the dependency graph. Run tasks concurrently only when they share no
   mutable state and neither consumes the other's unfinished output.
3. Give every member a self-contained brief: goal, known evidence, exact file
   ownership, protected paths, required artifact, verification command, and
   stop conditions.
4. Keep routing, conflicts, and final decisions with the orchestrator. Members
   do not rewrite another member's files or declare the overall task complete.

## Handoff contract

Every handoff states what was actually changed, exact paths, evidence and exit
codes, unresolved failures, assumptions, and the next dependency. A member's
success message is a claim, not proof.

The orchestrator must **independently verify** returned work by inspecting the
real diff/artifact and running the relevant check through a separate path.
Failed or blocked delegation does not lower the delivery standard; the
orchestrator either completes the bounded work directly or reports the blocker.

## Safety

Share only the minimum context required. Do not forward credentials, unrelated
memory, private files, or secrets. Keep generated artifacts inside the agreed
workspace. External writes, paid services, destructive operations, and public
release actions remain subject to the user's authorization.

For a single-agent task, do not add a team. For coding work, reuse the bundled
`code-task` and review skills where their verified execution path fits.
