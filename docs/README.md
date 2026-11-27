# Marguerite documentation

> Index of the user-facing documentation. For the project pitch and quickstart, start
> at the [root README](../README.md). · [中文](../README.zh-Hans.md)

## Start here

| Document | What it covers |
|---|---|
| [Product positioning](PRODUCT.md) | Who this is for, the core journeys, the three differentiators, and the explicit **NOSO list** of things this project refuses to do. |
| [Project story](https://kljyouth1.github.io/Marguerite/#story) | Three years, one person, four chapters — what it cost in money, tokens and hours, and the pain points that shaped the design. Also inline in [README.zh-Hans](../README.zh-Hans.md#-一个人的工作台开发史) and [README](../README.md#-how-this-got-built). |
| [Architecture](architecture.md) | Module layering, data flow, configuration, and the quality gates that guard the design. |
| [CLI reference](cli-reference.md) | The authoritative CLI contract — every subcommand, flag, exit code, and the `--json` envelope. |
| [Commands and modes](commands-and-modes-reference.md) | Quick reference for the runtime modes (`plan` / `agent` / `ensemble` / `bloom` / `omni`). |

## Subsystems

| Document | What it covers |
|---|---|
| [MCP integration](mcp.md) | Model Context Protocol on both sides — Marguerite as client *and* as server, plus the tool registry. |
| [Memory](memory.md) | The three-layer memory model: sensory → short-term → long-term, and how retrieval degrades. |
| [KB scale evaluation](kb-scale-evaluation.md) | 11k-shard retrieval latency in release/debug, and why sqlite-vec / LanceDB / RAGFlow are not adopted yet. |
| [Skills](skills.md) | YAML skills, the loader, and just-in-time triggering by intent. |
| [Computer Use × CLI-Anything](computer-use-cli-anything.md) | How `computer_use(action="app_cli")` maps GUI apps to stateful CLIs, what is verified, and the remaining limits. |
| [Goals](goal.md) | The goal loop: persistent objectives, autonomous continuation rounds, and blocked gating. |
| [Heavy runtime guide](heavy-runtime-guide.md) | Optional ASR / local quantized models. Nothing heavy is pre-downloaded or vendored — this explains how to opt in. |

## Working on the project

| Document | What it covers |
|---|---|
| [Development guide](development.md) | Environment setup, commands, code conventions, and the testing strategy. |
| [Contributing](../CONTRIBUTING.md) | How to propose a change, and the gates a change must pass. |
| [Security policy](../SECURITY.md) | How to report a vulnerability privately, and the security model (loopback-only, four guardrail layers, secrets handling). |
| [Agent guide](../AGENTS.md) | The architectural invariants that reviews check against — the fastest way to understand *why* the code is shaped this way. |
| [Agent handbooks](agents/) | The long-form half of the agent guide: build/test commands, invariants, gotchas, drift gate, third-party layer. Split out of `AGENTS.md` on 2026-10-29 because a single 159 KB file gets truncated on injection — the verification rules used to sit past the cut. |
| [Changelog](../CHANGELOG.md) | Released changes, newest first. |

## Verifying a change

This repository's rule is blunt: **no completion claim without fresh verification
evidence.**

```bash
unset NO_COLOR                      # NO_COLOR=1 flips two theme tests to a false failure
bash scripts/verify.sh --clean --all
```

See [Contributing](../CONTRIBUTING.md) for the individual gates and what each one proves.

---

## About this directory

`docs/` contains the documents above, plus:

- `decisions/` — decision records and open questions.
- `design/`, `plans/`, `product/`, `qa/` — dated point-in-time working documents:
  the liquid-glass and provenance specs, remediation roadmaps, the PRD, and a test
  plan. They describe a moment, not the running contract.
- `persona/` — the distilled user charter (`master-charter.yaml`), the dated
  user-mind-model research record (`2026-11-02-user-mind-model.md`), and the
  persona-charter loader interface draft (`loader-interface.md`). Personalization
  working notes, not the running contract.
- `internal/` — phase progress logs, the dated L3 sandbox security audit, and the
  local-model workbench design. Internal engineering records, not documentation.
- `planning/`, `reports/`, `research/`, `uiux/`, `archive/` — historical working
  notes from the project's development. They are kept for traceability and are
  **not** part of the user-facing contract; where they disagree with the code, the
  code wins.

`internal/`, `planning/`, `reports/`, `research/`, `uiux/`, `archive/`,
`decisions/`, `legacy/`, `prd/`, `plans/`, `product/`, `qa/`, `design/`,
`persona/`, `architecture/` and `knowledge/` are excluded from the CLI-drift scan
(`scripts/check-doc-cli-drift.py`) — they are history, working notes, dated
architecture audits or external-knowledge digests, not contract. The last two
were verified per file on 2026-11-09: zero `marguerite <verb>` invocations
between them, and a probe that did scan them (SCANNED 27 -> 33) found no drift.
Exclusion is a classification, never a silencing: a `docs/<sub>/` directory that
is neither scanned nor listed here fails the gate instead of being skipped, and
any new directory of this kind must be verified the same way before it is added
to the excluded list.

The scan covers `docs/*.md` **plus** `docs/agents/*.md`: the split-out AGENTS.md
volumes restate the route table, so they are held to it (they previously carried
a count that disagreed with `docs/architecture.md` and nothing noticed). Every
route count or `### 权威子命令表` table asserted in a scanned file must match the
code, and any new `docs/<sub>/` directory that is neither classified as scanned
nor as excluded fails the gate instead of being skipped silently.
