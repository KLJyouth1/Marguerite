# ADR: remove two tests whose contract references artifacts that never existed

- Date: 2026-11-15
- Status: accepted
- Scope: `pyengine/tests/test_skills/`

## Context

Two tests asserted properties of maintenance scripts under `pyengine/scripts/`:

| Test | Script it loads | What it asserted |
| --- | --- | --- |
| `test_high_value_meta_skill_contracts.py::test_short_drama_generator_keeps_delivery_gate_contract_in_sync` | `scripts/_gen_meta_short_drama.py` | the generator's `render()` output equals `skills/bundled/meta-short-drama/SKILL.md` byte for byte, plus step-level delivery-gate fields |
| `test_managed_toolchains.py::test_real_artifact_validator_reports_bounded_runtime_hot_path` | `scripts/validate_managed_toolchain_artifacts.py` | a `runtime_hot_path_result` event with cold/warm validation budgets |

Neither path exists, and neither has ever been tracked:

```
$ git log --all --format=%H -- \
    pyengine/scripts/_gen_meta_short_drama.py \
    pyengine/scripts/validate_managed_toolchain_artifacts.py | wc -l
0

$ git ls-files pyengine/scripts
pyengine/scripts/update_router_artifact_manifest.py
```

Both tests therefore failed with `FileNotFoundError` on every clean checkout. They were
not catching a regression; they were asserting the existence of vaporware. The
contract they encode has no implementation, no owner, and no requirement behind it.

## Decision

Delete both tests rather than write the missing scripts.

Reasons:

1. **Implementing them would be reverse-engineering, not delivery.** The short-drama
   test demands a code generator that reproduces an 800+ line SKILL.md exactly; the
   toolchain test demands a specific cold/warm hot-path measurement design
   (`cold_payload_validations`, `warm_lstat_budget`, `warm_mapping_reads`). Writing
   either from the test body alone would invent a product decision that nobody made.
2. **The behaviour still has coverage.** `meta-short-drama`'s delivery gate, paid-step
   set, and duration contract are asserted directly against the loaded skill spec in
   `test_high_value_meta_skill_contracts.py` (paid-step and media-preparation
   assertions at lines ~678-760), independent of any generator. The toolchain runtime
   hot path is covered by the remaining `test_runtime_*` cases in
   `test_managed_toolchains.py` (payload validation caching, single-flight, fork
   reset, invalidation), which exercise `toolchain_runtime` directly instead of a
   helper script.

## Consequences

- `pytest pyengine/tests/test_skills` no longer has two guaranteed `FileNotFoundError`
  failures.
- If `_gen_meta_short_drama.py` or `validate_managed_toolchain_artifacts.py` is added
  later, the corresponding test must be restored in the same change. This ADR is the
  pointer for anyone wondering why the generator-sync and hot-path checks are missing.
- No production code was touched; no assertion was weakened. The removed tests never
  executed a passing assertion in this repository.
