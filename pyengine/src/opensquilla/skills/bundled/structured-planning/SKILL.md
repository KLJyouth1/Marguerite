---
name: structured-planning
description: "Turn a scoped goal into an executable, dependency-aware plan with artifacts, acceptance criteria, verification, and stop conditions. Use for structured planning methodology、实施计划、复杂任务拆解和里程碑设计."
when_to_use: "turn a goal into an executable plan"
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

# Structured Planning

Build a plan that can fail a review, not a list of aspirations.

## Required structure

1. **Outcome:** one observable result and the non-goals that bound scope.
2. **Current evidence:** repository/system facts already checked, unknowns,
   and assumptions. Do not present guesses as discoveries.
3. **Constraints:** protected paths, compatibility requirements, user decisions,
   security/privacy limits, and ownership of concurrent work.
4. **Work breakdown:** small tasks with exact target artifacts, dependencies,
   and a responsible owner. Parallelize only independent tasks.
5. **Acceptance and verification:** for each task, define an action that could
   fail, the expected evidence, and the relevant regression scope. A file's
   existence alone is not verification.
6. **Delivery and stop conditions:** define the final artifact, reporting
   format, unresolved-blocker handling, and when not to proceed.

## Execution rules

Keep one authoritative task state. Mark blocked work blocked rather than
silently skipping it. Complete and verify a dependency before starting work
that consumes it. Replan only from new evidence and record the reason.

Do not create implementation files merely to make the plan look executed.
When planning is the requested deliverable, stop at the plan and its review.
