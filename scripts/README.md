# scripts/

> The gate is [`verify.sh`](verify.sh). Everything below exists either to be called by
> it, by CI, or by the packaging pipeline.

```bash
bash scripts/verify.sh --clean --all      # the completion gate (see AGENTS.md §8)
bash scripts/verify.sh --core             # Rust stack only
bash scripts/verify.sh --webui            # front-end stack only
```

## Called by `verify.sh`

| Script | What it proves |
|---|---|
| [`check-doc-cli-drift.py`](check-doc-cli-drift.py) | Every `marguerite <sub>` shown in `docs/*.md` has a real route in `cli/argv.rs` / `program.rs`. Glob is **top-level `docs/*.md` only** — that is why internal notes live in subdirectories. |
| [`check-version-sync.py`](check-version-sync.py) | The **authoritative** version guard: 9 locations (both Cargo crates, `tauri.conf.json`, both `package.json`, and both npm lockfiles' two version fields each) all equal `core/Cargo.toml`. Supports `--print` / `--fix`. |
| [`check-tokens-sync.mjs`](check-tokens-sync.mjs) | The blue/orange semantic theme tokens are identical across the three front ends. |
| [`check-secrets.py`](check-secrets.py) | No real-looking API key among the files `git add -A` would commit. A fixture must label itself (`sk-fake-…`) or it fails; `sk-` is also this repo's CSS class prefix, so the patterns are deliberately tight. A real key is already in the history and must be rotated by hand — see AGENTS.md §4. |
| [`check-doc-links.py`](check-doc-links.py) | Every relative link in **this project's own** docs resolves. Scope is a positive allowlist (root `*.md`, `docs/`, `.github/`, `scripts/`, `design/`) on purpose: 195 of the repo's broken links sit inside vendored third-party skill packs this project does not own. Links inside code spans and fenced blocks are ignored, because GitHub does not render them and docs legitimately quote a broken link when explaining it. |
| [`check-readme-claims.py`](check-readme-claims.py) | The English and Chinese READMEs agree on every **language-independent** fact (test baselines, ignored/skipped/files counts, locale key count, engine version, gated script list, heading shape) — and the gate total they print equals the number of checks `verify.sh --all` actually dispatches. That second half is not decoration: it caught this repo advertising "18/18" while `--all` dispatched 17. Exits `2`, never `0`, if a pattern stops matching and the comparison would go vacuous. |
| [`check-setting-readpoints.py`](check-setting-readpoints.py) | Every boolean key accepted by `config.patch` is registered in [`setting-readpoints.json`](setting-readpoints.json) and points at a real read point (engine, UI-only preference, offline mirror, explicitly labelled not-effective, or deleted). A new settings switch with no reader turns this red instead of shipping as a decorative toggle. The same registry's `deleted_symbols` list proves every removed switch name / `parse_flag` / `FEATURE_ENV` / dead config field has **0 references** in source, and `--self-test` plants a dangling reference to prove the scanner catches it. |
| [`check-assertion-strength.mjs`](check-assertion-strength.mjs) | Compares test assertion/case counts against the base branch. A drop fails unless the file is in [`assertion-weakening-allowlist.json`](assertion-weakening-allowlist.json) with a non-empty reason and approver; new `#[ignore]`/`skip`/weak matchers (`expect.anything()`, `.toBeDefined()`, `.toBeTruthy()`, `.toBeFalsy()`) also fail. Existing debt is frozen in [`assertion-weakening-baseline.json`](assertion-weakening-baseline.json) and may only shrink. `--self-check` proves a deleted assertion is caught. |
| [`check-page-budget.py`](check-page-budget.py) | Counts `webui/src/views/*.vue` and static route registrations, caps them at [`page-budget.json`](page-budget.json), and fails any new view/route not explicitly approved with a reason. Swapping an old page for a new one still fails because the baseline is a name list, not just a total. `--self-check` proves both cases. |
| [`check-placeholder-data.py`](check-placeholder-data.py) | Flags placeholder names (`张三`/`李四`), `Agent A/B/C`, `lorem`, `TODO 数据`, hard-coded member arrays and fixed fake usage numbers. Hits under `webui/src/views` or `webui/src/components` fail; test fixtures and docs are reported as info. `--self-check` proves product-path hits fail while fixtures pass. |
| [`check-license-headers.py`](check-license-headers.py) | Requires a root LICENSE and the real `THIRD_PARTY_NOTICES.md` inventories at the root and under `pyengine/`; new `third_party/` or `vendor/` directories must carry a LICENSE file and a root-inventory source entry. Existing directories are frozen debt (WARN only). It also reports SPDX/Copyright header coverage. **It does not judge license compatibility** — that stays a human review. `--self-check` proves missing inventories and unlicensed new directories fail. |
| [`check-website-links.py`](check-website-links.py) | Every internal `href`/`#anchor` in `website/` resolves. Wired into `--website` on 2026-11-09; it complements `check-website-publish-surface.py` (which only checks file existence and strips fragments). |
| [`check-website-prices.py`](check-website-prices.py) | No hard-coded price strings left in `website/` HTML — prices must come from the pricing config. Wired into `--website` on 2026-11-09. |
| [`check-pricing-config.py`](check-pricing-config.py) | The pricing JSON, its generator and `website/site-config.js` agree (12 parser cases included). Compare-only by default; `--write-loader` rewrites. Wired into `--website` on 2026-11-09. |
| [`check-tier-consistency.py`](check-tier-consistency.py) | 逐档逐字段比对档位三处来源：真值（`server/data/site.db` 或 `/api/license-tiers`）、服务端导出物 `server/data/license-tiers.json`、官网副本 `website/license-tiers.json`。比档位集合/顺序、价格（`null`≠0、float 类型算红）、成员边界、币种/适用对象/`features`/`feature_keys` 与 7 项权益字段的存在性和取值；每条差异单独一行，无容差。Wired into `--website` on 2026-11-14（无真值时记 SKIP，不算通过）。 |

## Packaging and release

| Script | What it does |
|---|---|
| [`package_app.cmd`](package_app.cmd) | Desktop installer (MSI + NSIS) from an already-built `webui/dist`. Uses an isolated `CARGO_TARGET_DIR` to dodge local file locks. Fails closed if `webui/dist` or the `pets/` sprite skins are missing. |
| [`package_full.cmd`](package_full.cmd) | Full release bundle: console, Python sidecar, skills, docs, and a smoke subset. |
| `[`generate-third-party-inventory.py`](generate-third-party-inventory.py)` | Generates or reconciles `licenses/{rust,webui,pyengine}.json` from Cargo metadata, the npm lockfile, and the installer-only Python `dist-info`; unknown licenses stay explicit. |
| [`stage-third-party-notices.py`](stage-third-party-notices.py) | Copies the root/sidecar notices and all three inventories into `gui/src-tauri/resources` while preserving relative links; `--verify` checks hashes, Tauri resource coverage, and both packaging entry points. |
| [`ws_full_health.py`](ws_full_health.py) | WebSocket surface health probe; shipped into the release bundle by `package_full.cmd`. |

## Standalone guards

Not wired into `verify.sh`, but real assertions you can run on demand.
The authoritative per-script disposition table lives in
[`docs/agents/02-build-and-test.md`](../docs/agents/02-build-and-test.md);
the rows below are the ones this file names directly.

| Script | What it proves |
|---|---|
| [`assert-deliverables.sh`](assert-deliverables.sh) | Named deliverable files exist and are non-empty (AGENTS.md §8 step 2). |
| [`gen-website-tiers.py`](gen-website-tiers.py) | 从真值生成官网只读档位文件 `website/license-tiers.json`：数据字段原样取后台，`summary`←后台 note、`included`←`features`、`limits`/`paid_addons`←`feature_keys` 差集。`--check` 校验输出与源一致（不一致 exit 1），`--write` 重写；禁止手改。 |
| [`check_package_redlines.py`](check_package_redlines.py) | Packaging red lines — no secrets or local paths baked into a bundle. |
| [`check_visual_redlines.py`](check_visual_redlines.py) | Visual/design red lines. |
| [`check-pyengine-collection.py`](check-pyengine-collection.py) | A bare `pytest` over `pyengine/` collects cleanly (**0 collection errors**), and the un-migrated-scaffolding skip list has not quietly become a place where broken tests hide. Exits `2` — never `0` — when it cannot verify. Deliberately **not** in `verify.sh`: a full `--collect-only` imports *every* test module, whereas the gate confines itself to `pyengine/tests/unit`. It runs as its own step in `.github/workflows/ci.yml`, and the local gate does not repeat it. See AGENTS.md §2. |
| [`check-disk-budget.py`](check-disk-budget.py) | C: free space ≥ 30 GiB and daily growth ≤ 2 GiB, read from consecutive snapshots. **Manual daily disk-hygiene tool**, not a `verify.sh` check: a clean clone and CI have no snapshot history, so wiring it in would be permanently "unverified" there. |
| [`check-doc-quality.py`](check-doc-quality.py) | Structural quality of explicitly named documents (`--docs` + type). Manual tool: it has no repo-wide default scope. |
| [`check-effective-chain.py`](check-effective-chain.py) | The installed build, its artifacts and the running process line up. Manual tool: needs this machine's install directory, so CI can only report `UNVERIFIED`. **Release hosts must run it before packaging** (`python scripts/check-effective-chain.py --strict-installer`); it is deliberately not wired into `verify.sh` because it is a registered orphan in `gate-coverage-baseline.json` (that file only allows removals, and a clean clone/CI can never produce a verdict). |
| [`check-installed-build.py`](check-installed-build.py) | The version this machine has installed matches the repository. Manual tool: reads the local registry/install state. |
| [`check-simple-task-latency.mjs`](check-simple-task-latency.mjs) | First-token latency of a simple task. Manual runtime probe: needs a live gateway on `ws://127.0.0.1:18790/ws` and a real model. |


## Website evidence capture

`node scripts/capture-website-evidence.cjs` — 复跑官网证据，覆盖写入 `docs/design/assets/website/`。它起一个同源 HTTP 静态服务（不是 `file://`），用 Playwright Chromium 真渲染 390/768/1024x550/1440/1920 五个视口，并做 390 触摸滚动、断网、键盘与 reduced-motion 探针。设 `EVIDENCE_API_BASE=http://127.0.0.1:18899` 时 `/api/*` 同源反代到真后台；不设则诚实返回 404 并记入证据。`check-website-authority.py --require-evidence` 只认文件新于被测量页面，所以改过 `website/` 页面后必须重跑本脚本。

## Subdirectories

| Directory | Contents |
|---|---|
| [`demo/`](demo/) | Reproducible screenshot pipeline. [`capture_console.py`](demo/capture_console.py) (Playwright) driven by [`mock_llm.py`](demo/mock_llm.py), a local OpenAI-compatible stub — **no API key required**; this produces the console images in `docs/assets/`. [`render_tui.py`](demo/render_tui.py) produces the **terminal** image: it runs [`core/examples/tui_frame.rs`](../core/examples/tui_frame.rs), which renders a real frame through ratatui's `TestBackend` (no pty needed, so it also works on Windows and in CI) and re-emits every cell as ANSI; the script converts that to PNG. It also cross-checks each row against the terminal width, which validates the Rust and Python width tables against each other. |
| [`dev/`](dev/) | Historical one-off diagnostics. See [`dev/README.md`](dev/README.md). **Not maintained, not run by any gate.** |
| `qa/`, `launch/` | Local, **untracked** scratch (ad-hoc QA probes, personal Windows launchers). Not part of the repository; absent from a fresh clone. |
