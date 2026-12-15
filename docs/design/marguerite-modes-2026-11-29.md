# Marguerite — muse-bridge plan (drafted while the clone runs)

Source of truth for this plan: the three files Noah provided on 2026-11-29,
plus the GitHub repo `KLJyouth1/Marguerite`, branch `muse-bridge`.
Do NOT treat the provided files as code — they are reports. The actual
uncommitted work from Noah's Windows machine (the repo root on that machine)
is not in GitHub and cannot be recovered from here.

## What is already true (from the reports — verify against the clone)

- Desktop 0.2.25, Tauri + Rust core + Vue webui + pyengine + server + workbench + Android.
- 2026-11-29 run4 gate on Noah's machine: 70 PASS / 0 FAIL
  (`bash scripts/verify.sh --clean --release`, ~65 min on a 32 GB Windows box).
  That result belongs to his local worktree, not to `muse-bridge` on GitHub.
- Already landed locally (uncommitted, verify in clone — do not assume present):
  - `gui/src-tauri/src/lib.rs`: `approval_decide` registered; async `task_overlay_create`
    wrapper over sync impl (sync must stay internal — WebView2 deadlock on Windows).
  - WebUI packs: `image-design`, `database-design`, `backend-dev`, `frontend-dev`
    each got one offline action via `scripts/packs/run_pack.py` (SVG / SQLite DDL /
    OpenAPI / plain HTML). 29 directed tests passed.
  - pyengine: `local-skill-router` bundled skill (office / research / dev / media);
    opt-in `skills.extra_dirs` for WorkBuddy (`.workbuddy/skills`) and
    AutoClaw (`.sclaw/agent/skills`) — description-only, no third-party execution
    entry points, no snapshot writes. 32 directed tests passed.
  - Stock-agent: real stdio MCP, 8 tools (`get_kline`, `get_signal`,
    `scan_watchlist`, `get_latest_signals`, `trade_links`, `search_news`,
    `multi_factor_rank`, `stress_test`); `trade_links("600519.SH")` live-tested.
    `multi_factor_rank` / `stress_test` need 3 WorkBuddy modules not in the
    release manifest — do not claim them working until verified.
  - Website/server: official `local-skill-router.zip` download + SHA-256;
    free apps = repo URL only (SPDX + LICENSE link required at review);
    paid apps = admin-bound private ZIP, entitlement-checked download, refund revokes.
    17–18 ecosystem tests passed.
  - Phone: 5-minute one-time pairing code, read-only per-session progress,
    revoke invalidates token; verified on loopback only. Android APK
    (`app.marguerite.phone`) installed on an API 36 emulator; first-run
    name/assistant-name onboarding persisted across reopen.
  - Known remaining gaps at last report: no physical-phone pairing, no
    DiDi / McDonald's live credential test (guides only), no full `--clean --all`
    in this VM, TUI wiring fixed in a later pass (117 tests).

## Hard limits in this VM — be honest about them

- Linux VM, ~6 GB RAM, no Rust toolchain preinstalled, no Windows, no access
  to Noah's `C:\Users\Administrator\...` / `D:\...` paths, no WorkBuddy /
  AutoClaw local skills, no stock-agent source.
- Do NOT copy third-party skills into the repo as if they were ours.
  License evidence found so far: MIT (dev-expert-pro), GPLv3 (dev-expert),
  Apache-2.0 (skill-creator, seedance-video). AutoClaw docx/pdf/pptx/xlsx
  are personal/educational/non-commercial only — do NOT redistribute them.
  Everything else: link / guide only until a per-item license is checked.
- Do NOT run the full 65-minute `verify.sh --clean --release` here and do
  not claim it passed. Run targeted checks only: webui typecheck + unit
  tests for touched areas, `cargo check` if a toolchain can be installed
  within budget, otherwise say so plainly.
- Push needs GitHub auth — `gh` is not logged in here. Prepare the commit
  on `muse-bridge` and ask Noah for auth at push time. Never touch `master`.

## What to build on muse-bridge (the actual ask)

A new, self-contained desktop mode layer in the webui (Vue, no new backend
dependency), wired into the existing shell as a first-class view, with
per-mode design tokens so no two modes look alike. Keep it buildable with
`npm run typecheck` + `npm run test:unit` for the touched files.

### 0. Shared shell — Marguerite, the doll

- One original, cute doll companion (soft cream / blush, round, no copied
  character). Pure CSS/SVG, no image assets, no external fetch.
- States, driven by what the app is doing, not decoration:
  idle (slow blink, gentle bob) · listening (ears up, soft pulse) ·
  thinking (tilted head, drifting dots) · working (focused, small progress
  ring) · done (happy bounce, closed-eye smile) · error / stuck (soft droop,
  offers help — never alarming) · celebrating (tiny confetti-free hop).
- The doll lives in the same place in every mode (top-left companion rail)
  but its palette/accessories change per mode. It is the emotional anchor;
  it never blocks work and never speaks for the user.

### 1. Video mode — industrial post-production canvas

Model on LibTV / OiiOii, not on a prompt box:
LibTV = infinite node canvas, script → storyboard → multi-model generation
→ edit in one project, character turnarounds, AutoLink script→assets.
OiiOii = 7-agent pipeline (art director, scriptwriter, character designer,
scene creator, animator, editor, sound engineer), regenerate one shot
without redoing the rest, character/scene consistency.

Build:
- Node canvas: Script / Character / Scene / Shot / Audio / Edit nodes,
  draggable, linkable, each node keeps its own prompt + assets + status.
  A shot node can be regenerated alone; linked nodes keep their assets.
- Storyboard strip under the canvas: panels with shot, camera, duration,
  status; click a panel to focus its node.
- Timeline at the bottom: tracks for video / audio / subtitles, playhead,
  per-clip trim handles (visual only in this layer — generation itself
  stays behind the existing skill/MCP calls, e.g. LibTV skill interface
  and the stock-agent pattern; never fake a generation result).
- Character sheet panel: turnaround slots (front / side / back), locked
  reference, so the same character stays recognisable across shots.
- Export panel: honest states — queued / generating / ready / failed,
  with real file outputs only; no placeholder media presented as real.
- Visual language: dark studio, warm amber accent, dense professional
  grid, small caps labels, monospace timecodes. Distinct from the other modes.

### 2. Coding mode — complete dev environment surface

- Project switcher with per-project workspace (this was a P0 gap in the
  reports: switching projects must switch directory, file tree, editor
  and tool reads together — verify, don't just change the title).
- Targets as first-class cards, each with its own checklist and status:
  Android (Gradle, emulator AVD, APK build) · WeChat Mini Program
  (project config, preview QR flow, devtools) · iOS simulator
  (simulator list, build/run) · Web / desktop (existing Tauri).
  Each card shows: toolchain detected / missing, last build, last run.
  Missing toolchains are shown as missing — never faked as ready.
- Editor + terminal + file tree in one layout, with a run/test panel.
  Keep the existing `desktop.*` RPC surface (windows / a11y / action /
  launch) in mind; do not invent new Tauri commands in this layer.
- Visual language: cool slate + mint accent, monospaced, high-density,
  collapsible panels. Distinct from Video and Office.

### 3. Office mode — documents, decks, papers

- Three document types, three templates, one honest pipeline:
  - Enterprise document: structured doc with cover, TOC, headings,
    tables, sign-off block; export to .docx via the existing office
    skill path (`docx` pack) — do not claim Word export until the
    pack action exists.
  - Competition PPT: 16:9 slide canvas, title / content / chart /
    closing slide types, speaker notes, rehearsal timer.
  - Scientific paper: abstract / intro / methods / results / references,
    citation slots ([S1] style, matching the core's existing citation
    contract), figure/table numbering.
- Each type gets its own editor layout, typography and accent
  (paper-warm for docs, bold stage-red for decks, ink-blue for papers).
- Visual language: light paper, generous whitespace, serif display
  type for headings. Distinct from Video and Coding.

### 4. Skill / MCP guidance (no fake wiring)

- Keep the existing guides: Tencent SkillHub, Alibaba Agent Skills,
  DiDi MCP, McDonald's MCP — as guides with official links and
  setup steps, clearly labelled "guide — live test needs your credentials".
- Stock-agent stays as a catalogued MCP server entry (8 tools, read-only
  market tools; no order placement — there is no trading tool in it).
- `local-skill-router` stays the bundled aggregator skill; do not
  duplicate its content into the new UI.

## Verification plan (targeted, honest)

1. `git status` on `muse-bridge` — confirm clean base, branch correct.
2. WebUI: `npm run typecheck`, `npm run test:unit` for new/changed specs.
3. Add unit tests for: mode switching (tokens/layout per mode),
   doll state machine transitions, canvas node link/regenerate-one-shot,
   project-switch consistency hook.
4. No full `verify.sh` in this VM; record that explicitly in the commit
   message and in the final report, with what *was* run and its output.
5. Commit on `muse-bridge` only; push only after Noah provides GitHub auth.

## Files to touch (to confirm against the clone)

- `webui/src/views/` — new `ModesView.vue` (or per-mode views if the
  router already has a modes entry point; check first).
  > 勘误（2026-12-01，B-05(A)）：核查确认 `ModesView.vue` 实际落在
  > `webui/src/components/marguerite/ModesView.vue`（路由 `sharedRoutes.ts`
  > 懒加载导入，提交 `71878a1b`）；`webui/src/views/` 下无此文件。
  > 上文是写稿时的待确认计划，已过时。
- `webui/src/components/marguerite/` — new: `DollCompanion.vue`,
  `VideoCanvas.vue`, `CodingWorkspace.vue`, `OfficeStudio.vue`.
- `webui/src/design/` or existing tokens file — per-mode tokens.
- `webui/src/capabilities/packs/registry.ts` — only if a new pack action
  is genuinely implemented in `scripts/packs/run_pack.py`; otherwise leave.
- Docs: `docs/design/marguerite-modes-2026-11-29.md` — the design record.
- Do NOT touch: `master`, Rust core logic, secrets, signing keys,
  `release/` binaries, third-party skill content.
