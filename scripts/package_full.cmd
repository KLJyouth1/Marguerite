@echo off
REM [2026-11-11] This file is UTF-8. Under a cp936 console our Chinese REM lines get split
REM mid-line and executed as commands (measured 2026-11-11: 20+ "is not recognized" lines
REM under cp936). Pinning the code page here fixes the output and protects the child
REM scripts called below; it CANNOT repair this file's own decoding, because cmd.exe fixes
REM the batch file's code page when it opens it. So keep every line above this point ASCII.
REM ;; NOTE 2026-11-13: every non-ASCII byte was converted to ASCII because chcp cannot fix this file's own decoding.
chcp 65001 >nul 2>&1
REM ============================================================
REM  Marguerite full packaging (Release v0.1.4) - latest installer
REM  Contents: webui / all skills / all tools / all config / gateway / pyengine / btpanel-mcp / mode YAML / scripts
REM ============================================================
setlocal EnableExtensions EnableDelayedExpansion

if not defined MARGUERITE_CHANNEL set "MARGUERITE_CHANNEL=%~1"
if not defined MARGUERITE_CHANNEL set "MARGUERITE_CHANNEL=public"
if /I not "%MARGUERITE_CHANNEL%"=="public" (
    echo [ERROR] unified official package only: MARGUERITE_CHANNEL must be public
    exit /b 1
)
if not defined MARGUERITE_SITE_BASE_URL set "MARGUERITE_SITE_BASE_URL=http://127.0.0.1:8790"

set "REPO_ROOT=%~dp0.."
pushd "%REPO_ROOT%"
set "REPO_ROOT=%CD%"
popd

set "TAURI_DIR=%REPO_ROOT%\gui\src-tauri"
set "WEBUI_SRC=%REPO_ROOT%\webui\dist"
set "WEBUI_DST=%TAURI_DIR%\webui\dist"
if defined MARGUERITE_FULL_TARGET if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=%MARGUERITE_FULL_TARGET%-%MARGUERITE_CHANNEL%"
call "%~dp0build-target.cmd" "marguerite-full-package-%MARGUERITE_CHANNEL%"
if errorlevel 1 exit /b 1
REM [2026-11-11] Env var redirection: a path landing on a drive that check_drive_policy forbids is
REM moved to a fixed subdir on an allowed drive, and it prints "which var / original / actual / reason" -- never silent, never asking a human to override by hand.
call "%~dp0build-env-guard.cmd" "%MARGUERITE_CHANNEL%"
if errorlevel 1 exit /b 1
if not defined CARGO_TARGET_DIR exit /b 1
set "TARGET_DIR=%CARGO_TARGET_DIR%"
if not defined MARGUERITE_PACKAGE_LOCK_HELD (
    python "%~dp0package_build_lock.py" --repo "%REPO_ROOT%" --target "%TARGET_DIR%" -- "%~f0" "%MARGUERITE_CHANNEL%"
    exit /b !ERRORLEVEL!
)

echo ============================================================
echo  Marguerite full packaging (Release v0.1.4)
echo  Repo  : %REPO_ROOT%
echo  Tauri: %TAURI_DIR%
echo  Build : %TARGET_DIR%
echo ============================================================

REM ---- Step 0b. target-dir safety gate (fail-closed, added 2026-11-10) ----
REM Why: CARGO_TARGET_DIR can be inherited from the environment (build-target.cmd
REM only fills it when undefined). If it points at a shared top-level cache
REM directory, Step 1 would rmdir /s /q the cache of every concurrent session.
REM Rule: only a dedicated directory (name carries warmup/package/internal/public)
REM may be wiped; anything else aborts before deleting.
for %%I in ("%TARGET_DIR%") do set "TARGET_LEAF=%%~nxI"
echo !TARGET_LEAF! | findstr /I /C:"warmup" /C:"package" /C:"internal" /C:"public" >nul
if errorlevel 1 (
    echo [ERROR] refusing to clean non-dedicated target dir: %TARGET_DIR%
    echo [ERROR] leaf name must contain warmup/package/internal/public
    exit /b 1
)

REM --------- Step 0c. batch file line-ending self-check (fail-closed, added 2026-11-11) ---------
REM What it catches: the gate itself being commented out at the format layer. cmd.exe splits on CRLF;
REM a bare LF is not a line break, so a whole REM block runs as commands and the exit /b 1 right after it
REM never runs. This file's Step 5b-3 (MCP readiness honesty gate) went fail-open exactly like that once
REM (measured 2026-11-10: the log showed 'red'/'list'/'stead'/'sty' is not recognized, the gate never ran, packaging still exit 0).
REM So a badly formatted batch file must not enter the build: verify here first, stop immediately when red.
python "%~dp0check-cmd-line-endings.py"
if errorlevel 1 (
    echo [ERROR] batch file line endings invalid ^(bare LF / bare CR / UTF-8 BOM^); see file:line above.
    echo [ERROR] fix: python scripts\check-cmd-line-endings.py --fix ^(normalizes line endings only, body untouched^)
    exit /b 1
)

REM --------- Step 0d. worktree debt ratchet (fail-closed, moved before the build on 2026-11-11) ----------
REM Why moved: it used to hang off Step 5b-4, i.e. spend ten-plus minutes building and only then report
REM debt over the limit; the check must come before [1/7] cleaning the build dir -- stop before step one, cost zero.
REM The bar is "no additions beyond the baseline", **not "zero debt"**: the ledger pins known debt,
REM and requiring 0 would make today's package impossible. Only two things go red: a new item beyond
REM the baseline, or an already-fixed entry still in the ledger (reduced debt must delete the entry, not just edit the pinned number).
REM exit 3 = not applicable on this machine (ledger belongs to another host / no linked worktree) -> explicit SKIP,
REM which is not a pass. This block must stay at top level, never inside an if (...) block, or goto breaks.
echo [0d] worktree debt ratchet (scripts\check-worktree-debt.py)...
python "scripts\check-worktree-debt.py"
set "WTDEBT_RC=%ERRORLEVEL%"
if "%WTDEBT_RC%"=="0" goto :wtdebt_ok
if "%WTDEBT_RC%"=="3" goto :wtdebt_skip
echo [ERROR] worktree debt ratchet failed (rc=%WTDEBT_RC%) - packaging aborted.
echo [ERROR] new debt: fix it, or pin it in scripts\worktree-debt-ledger.json
echo [ERROR] with a reason + changedAt; a fixed item must be deleted from the ledger.
exit /b 1
:wtdebt_skip
echo [0d][SKIP] not applicable on this machine (skip is not a pass).
:wtdebt_ok

REM --------- Step 1. isolate build directory ---------
if exist "%TARGET_DIR%" (
    echo [1/7] cleaning build directory: %TARGET_DIR%
    rmdir /s /q "%TARGET_DIR%" 2>nul
    if exist "%TARGET_DIR%" (
        echo [ERROR] cannot empty build directory: %TARGET_DIR%
        exit /b 1
    )
)
mkdir "%TARGET_DIR%" 2>nul
if not exist "%TARGET_DIR%" (
    echo [ERROR] cannot create build directory: %TARGET_DIR%
    exit /b 1
)

REM --------- Step 2. clean stale build leftovers ---------
echo [2/7] cleaning old webui/dist.old* dirs ...
for /d %%D in ("%REPO_ROOT%\webui\dist.old*") do (
    if exist "%%D" rmdir /s /q "%%D" 2>nul && echo   removed %%~nxD
)

REM --------- Step 3. copy webui/dist (overwrite) ---------
echo [2/7] embed Web UI (webui/dist -^> gui/src-tauri/webui/dist)
if not exist "%WEBUI_SRC%" (
    echo [ERROR] webui/dist not found! run this first under webui: npm run build
    exit /b 1
)
REM [2026-10-23] The former "desktop pet image skin integrity check" was removed:
REM   pet skins are now purely local vector / parametric 3D rendering (data-driven, webui/src/components/pet/petSpec.ts),
REM   `webui/public/pets/*.jpg` carried third-party watermarks and are no longer referenced, so they were dropped per the "no sensitive, no watermarked assets" requirement.
REM   Only the artifact entry check remains here -- a missing index.html is what really means no usable console can ship.
if not exist "%WEBUI_SRC%\index.html" (
    echo [ERROR] webui/dist is missing index.html ^(frontend artifacts incomplete^).
    echo         confirm npm run build succeeded under webui.
    exit /b 1
)
echo       frontend artifact entry check passed (index.html present).
if exist "%WEBUI_DST%" rmdir /s /q "%WEBUI_DST%" 2>nul
if exist "%WEBUI_DST%" (
    echo [ERROR] cannot clear old frontend staging dir: %WEBUI_DST%
    exit /b 1
)
xcopy /E /I /Y /Q "%WEBUI_SRC%" "%WEBUI_DST%" >nul
if errorlevel 1 (
    echo [ERROR] frontend staging copy failed: %WEBUI_SRC% -^> %WEBUI_DST%
    exit /b 1
)
if not exist "%WEBUI_DST%\index.html" (
    echo [ERROR] frontend staging dir is missing index.html: %WEBUI_DST%
    exit /b 1
)
echo       done.

REM --------- Step 3. Skills (full sync) ---------
echo [3/7] syncing all skills to gui/src-tauri/skills
set "SKILL_SRC=%REPO_ROOT%\skills"
set "SKILL_DST=%TAURI_DIR%\skills"
if exist "%SKILL_SRC%" (
    xcopy /E /I /Y /Q "%SKILL_SRC%\*" "%SKILL_DST%\" >nul
    if errorlevel 1 (
        echo [ERROR] skills staging copy failed.
        exit /b 1
    )
    if not exist "%SKILL_DST%" (
        echo [ERROR] skills staging dir was not created: %SKILL_DST%
        exit /b 1
    )
)
echo       done.

REM --------- Step 4. full resources (config / pyengine / btpanel-mcp / mode / scripts) ---------
echo [4/7] collecting all resources into gui/src-tauri/resources/
set "RES=%TAURI_DIR%\resources"
REM [2026-10-28] This used to be `if exist "%RES%" rmdir /s /q "%RES%"` -- wipe the whole directory.
REM But resources\python is a 315 MB portable CPython, **not in git**, materialized only by
REM scripts\fetch_python_runtime.ps1. So every packaging run deleted it: the next installer
REM had no embedded interpreter, which the sidecar prefers (core/src/pyengine/sidecar.rs:
REM <install>\resources\python\python.exe); deleting it raised no error -- every machine installing that build just
REM silently degraded to the pure-Rust capability subset. That is how this round lost the embedded interpreter; it came back only by re-running the fetch script.
REM So now only subtrees actually rebuilt this round are cleaned; resources\python and the
REM resources\plugins handled by build.rs are left alone here (plugins are recopied unconditionally by build.rs).
for %%D in (modes pyengine btpanel-mcp docs scripts) do (
    if exist "%RES%\%%D" rmdir /s /q "%RES%\%%D" 2>nul
    if exist "%RES%\%%D" (
        echo [ERROR] cannot clear old resource dir: %RES%\%%D
        exit /b 1
    )
)
if exist "%RES%" (
    del /q "%RES%\*.md" 2>nul
    del /q "%RES%\config.yaml" 2>nul
    del /q "%RES%\Cargo.lock" 2>nul
    del /q "%RES%\rust-toolchain.toml" 2>nul
)
mkdir "%RES%" 2>nul

REM 4a-pre. embedded Python runtime (materialize in place when missing, instead of finding out after the build)
REM     This section is what makes "one command produces a dual-engine installer" true: the fetch script is idempotent and
REM     prints "already ready" and exits 0 when the runtime is in place.
if not exist "%RES%\python\python.exe" (
    echo       embedded runtime not found, running scripts\fetch_python_runtime.ps1 ...
    powershell -NoProfile -ExecutionPolicy Bypass -File "scripts\fetch_python_runtime.ps1"
    if errorlevel 1 (
        echo [ERROR] failed to materialize the embedded runtime; packaging aborted.
        exit /b 1
    )
)
if not exist "%RES%\python\python.exe" (
    echo [ERROR] still no %RES%\python\python.exe -- the sidecar would silently degrade to pure Rust; no installer produced.
    exit /b 1
)

REM 4a. root docs visible to the user.
REM     [WARN] This used to also copy config.yaml / AGENTS.md / rust-toolchain.toml, and all of them measurably landed in
REM     the 0.2.17 installer: AGENTS.md, 134 KB of agent instructions (containing referenced leaked key prefixes and
REM     internal gate details), shipped to every user machine. config.yaml is a dev-only config template;
REM     what users actually read/write is %LOCALAPPDATA%\Marguerite\config.yaml -- one in the program dir only misleads.
if exist "%REPO_ROOT%\CHANGELOG.md" copy /Y "%REPO_ROOT%\CHANGELOG.md" "%RES%\" >nul
if exist "%REPO_ROOT%\README.md"    copy /Y "%REPO_ROOT%\README.md" "%RES%\" >nul

REM 4b. mode/*.yaml (anchoring / bloom config)
if exist "%REPO_ROOT%\core\src\mode\modes" (
    xcopy /E /I /Y /Q "%REPO_ROOT%\core\src\mode\modes" "%RES%\modes\" >nul
)

REM 4c. pyengine (lightweight: only src + migrations + pyproject + version declaration)
REM     [WARN] `migrations/` **must** be packaged too: the repo candidate in `resolve_migrations_dir()` is
REM     `Path(__file__).parents[3]/"migrations"` -- after install that is
REM     `<install>/resources/pyengine/migrations`. Without it the engine startup immediately throws
REM     `RuntimeError: opensquilla migrations directory not found` (measured),
REM     and the desktop app keeps only the pure-Rust capability subset.
if exist "%REPO_ROOT%\pyengine" (
REM /XD __pycache__ /XF *.pyc -- a plain xcopy would package bytecode left by local test runs
REM (measured: 599 __pycache__ dirs in the staging tree). That is machine state, not release content.
    robocopy "%REPO_ROOT%\pyengine\src" "%RES%\pyengine\src" /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 /XD __pycache__ .pytest_cache /XF *.pyc *.pyo >nul
    if errorlevel 8 (
        echo [ERROR] pyengine\src copy failed ^(robocopy^)
        exit /b 1
    )
    if exist "%REPO_ROOT%\pyengine\migrations" (
        robocopy "%REPO_ROOT%\pyengine\migrations" "%RES%\pyengine\migrations" /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 /XD __pycache__ /XF *.pyc *.pyo >nul
        if errorlevel 8 (
            echo [ERROR] pyengine\migrations copy failed ^(robocopy^)
            exit /b 1
        )
    ) else (
        echo [ERROR] pyengine\migrations not found -- the packaged engine cannot start ^(migrations missing^).
        exit /b 1
    )
    if exist "%REPO_ROOT%\pyengine\pyproject.toml" copy /Y "%REPO_ROOT%\pyengine\pyproject.toml" "%RES%\pyengine\" >nul
    if exist "%REPO_ROOT%\pyengine\.python-version" copy /Y "%REPO_ROOT%\pyengine\.python-version" "%RES%\pyengine\" >nul
)

REM 4c-bis. Control UI must also land in pyengine's static/dist
REM     The Control UI is served by the embedded gateway, which only looks in
REM     resources/pyengine/src/opensquilla/gateway/static/dist for the built Vue console
REM     (Tauri installs another copy at <install>/webui/dist; control_ui._resolve_dist_dir falls back to it).
REM     When missing, the desktop app only shows a "resource unavailable" warning -- measured defect on 2026-10-12, hence this hard check.
echo [4c-bis] copy webui/dist -^> resources/pyengine/src/opensquilla/gateway/static/dist
set "GW_STATIC_DIST=%RES%\pyengine\src\opensquilla\gateway\static\dist"
if exist "%GW_STATIC_DIST%" rmdir /s /q "%GW_STATIC_DIST%" 2>nul
if exist "%GW_STATIC_DIST%" (
    echo [ERROR] cannot clear old gateway console dir: %GW_STATIC_DIST%
    exit /b 1
)
xcopy /E /I /Y /Q "%WEBUI_SRC%\*" "%GW_STATIC_DIST%\" >nul
if errorlevel 1 (
    echo [ERROR] gateway console copy failed.
    exit /b 1
)
if not exist "%GW_STATIC_DIST%\index.html" (
    echo [ERROR] console did not land in resources/pyengine/.../gateway/static/dist -- Control UI will be unavailable
    exit /b 1
)
echo       desktop console in place (index.html + assets + pets/).

REM 4d. btpanel-mcp (BT panel MCP server)
if exist "%REPO_ROOT%\btpanel-mcp" (
    robocopy "%REPO_ROOT%\btpanel-mcp\btpanel_mcp" "%RES%\btpanel-mcp\btpanel_mcp" /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 /XD __pycache__ .pytest_cache /XF *.pyc *.pyo >nul
    if errorlevel 8 (
        echo [ERROR] btpanel-mcp copy failed ^(robocopy^)
        exit /b 1
    )
    if exist "%REPO_ROOT%\btpanel-mcp\pyproject.toml" copy /Y "%REPO_ROOT%\btpanel-mcp\pyproject.toml" "%RES%\btpanel-mcp\" >nul
)

REM 4e. docs -- package only the "user manual" whitelist, no longer the whole tree.
REM     Measured: 0.2.17 bundled the entire docs/ tree (24 MB / 313 files): phase progress,
REM     M2~M4 acceptance reports, Security_Audit_L3, competitor research, 20 MB of qa-shots screenshots.
REM     [WARN] The directory itself **must exist**: the "embedded resource integrity" check in core/src/doctor/appliance.rs
REM     needs docs to be locatable; without it doctor reports "missing resource: docs" and blocks readiness (measured 2026-10-21).
REM     The 9 whitelisted manuals do not reference each other (grep measured 0 relative .md links), so no
REM     dead links land in the installer; docs/README.md in fact links ../AGENTS.md and other unpublished files, so it is deliberately not packaged.
set "USER_DOCS=overview.md cli-reference.md commands-and-modes-reference.md mcp.md skills.md memory.md goal.md heavy-runtime-guide.md ollama-local-models-e2e.md"
mkdir "%RES%\docs" 2>nul
for %%f in (%USER_DOCS%) do (
    if exist "%REPO_ROOT%\docs\%%f" copy /Y "%REPO_ROOT%\docs\%%f" "%RES%\docs\" >nul
)
if not exist "%RES%\docs\cli-reference.md" (
    echo [ERROR] docs\cli-reference.md is missing -- the installer would have no user manual and doctor would report "missing resource: docs"
    exit /b 1
)

REM 4f. scripts (smoke / check subset)
if exist "%REPO_ROOT%\scripts" (
    mkdir "%RES%\scripts" 2>nul
    for %%f in (check-doc-cli-drift.py ws_full_health.py package_app.cmd) do (
        if exist "%REPO_ROOT%\scripts\%%f" copy /Y "%REPO_ROOT%\scripts\%%f" "%RES%\scripts\" >nul
    )
)

REM 4g. Cargo.lock is no longer packaged -- it is a complete internal dependency list (including unreleased crate names and sources),
REM     useless to users, yet a full map of the internal tech stack. Dependency auditing happens on the repo side.

echo       done.

REM --------- Step 5. declare bundle config (overlay, no longer writes back tauri.conf.json) ---------
echo [5/7] verifying bundle overlay (resources = webui/dist + skills + resources/*, targets = [msi,nsis])
REM History: this used to write targets/resources back into gui/src-tauri/tauri.conf.json, which is under a version gate.
REM Since 2026-11-09 it uses --config overlay (generated by scripts\package_channel.cmd); the repo file stays read-only;
REM when this script runs alone with MARGUERITE_TAURI_CONFIG unset, it uses the committed config (same content as the old write-back).
REM Stage third-party notices into resources/licenses
python "%REPO_ROOT%\scripts\stage-third-party-notices.py"
if errorlevel 1 (
    echo [ERROR] third-party notices staging failed
    exit /b 1
)

if defined MARGUERITE_TAURI_CONFIG (
    if not exist "%MARGUERITE_TAURI_CONFIG%" (
        echo [ERROR] MARGUERITE_TAURI_CONFIG points to a missing overlay:
        echo         %MARGUERITE_TAURI_CONFIG%
        exit /b 1
    )
    powershell -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; Get-Content -LiteralPath '%MARGUERITE_TAURI_CONFIG%' -Raw | ConvertFrom-Json | Out-Null"
    if errorlevel 1 (
        echo [ERROR] overlay config is not valid JSON, packaging aborted.
        exit /b 1
    )
    echo       overlay: %MARGUERITE_TAURI_CONFIG%
) else (
    echo       overlay: none ^(using committed gui\src-tauri\tauri.conf.json^)
)
echo       done.

REM --------- Step 5b. Git LFS pointer guard (fail-closed) ----------
REM Measured defect 2026-10-12: squilla_router's .onnx/.pkl files are ~133-byte LFS pointers in the repo
REM (no `git lfs pull`); once packaged, the V4 router **silently degrades** to fallback and local ML routing stops working
REM -- the installer looks normal while a capability quietly goes missing. Fail-closed here: a detected pointer aborts.
echo [5b] Git LFS pointer guard (model resources must be real binaries)...
where python >nul 2>nul
if errorlevel 1 (
    echo [ERROR] python not found, cannot run the scripts\check-lfs-models.py guard
    exit /b 1
)
python "scripts\check-lfs-models.py"
if errorlevel 1 (
    echo [ERROR] Git LFS pointer guard failed, packaging aborted ^(details above^)
    exit /b 1
)

REM --------- Step 5b-2. Wallclock assertion gate (fail-closed) ----------
REM Why: verify.sh dispatches scripts\check-wallclock-assertions.py, but the
REM packaging path did not reference it, so a red gate could still be packaged.
REM Blocks: tests asserting on wall-clock elapsed time (flaky by construction).
echo [5b-2] Wallclock assertion gate (scripts\check-wallclock-assertions.py)...
python "scripts\check-wallclock-assertions.py"
if errorlevel 1 (
    echo [ERROR] Wallclock assertion gate failed - packaging aborted.
    echo [ERROR] Re-run: python scripts\check-wallclock-assertions.py
    exit /b 1
)

REM --------- Step 5b-3. MCP readiness honesty gate (fail-closed) ----------
REM Why: verify.sh dispatches scripts\check-mcp-honesty.py, but the packaging path
REM did not reference it, so a red gate could still be packaged. A "verified" MCP
REM server must pin a version, list tools and survive a real tools/call; a
REM target-unreachable failure must be reported as needs_target, not failed.
REM Self-proof: with no evidence dir it still runs the fixture cases and prints
REM "0 servers, 0 evidence" instead of turning green silently.
echo [5b-3] MCP readiness honesty gate (scripts\check-mcp-honesty.py)...
python "scripts\check-mcp-honesty.py"
if errorlevel 1 (
    echo [ERROR] MCP readiness honesty gate failed - packaging aborted.
    echo [ERROR] Re-run: python scripts\check-mcp-honesty.py --self-test
    exit /b 1
)
REM --------- Step 5c. compile the Python sidecar to native code (anti-decompile, fail-closed)----------
REM The released 0.2.17 MSI carried 1017 .py files / 17.1 MB of plaintext engine source: decompiling cost nothing.
REM This step compiles the sidecar on the **staging tree** into .pyd (Cython -> MSVC -> embedded 3.12 ABI) and writes
REM resources/pyengine/NATIVE.json, a per-module manifest; the Step 5d guard reconciles every file against it,
REM and Step 6 sets MARGUERITE_NATIVE_BUILD=1 so build.rs stops unconditionally recopying plaintext (otherwise the hardening is wasted
REM and its verify_pyengine_sync panics outright on "source has it, target does not").
REM rc=2 = missing prerequisite (embedded interpreter / include / libs / MSVC), rc=1 = a compiled module fails to import back.
REM Both must abort the build: better no installer than one that ships source, or installs but cannot start the engine.
echo [5c] compiling the Python sidecar to native code (scripts\compile_pyengine_native.py)...
where python >nul 2>nul
if errorlevel 1 (
    echo [ERROR] python not found, cannot run scripts\compile_pyengine_native.py -- build aborted
    exit /b 1
)
REM --reuse-if-unchanged: a re-run after a later step failed must not pay for 942 Cython
REM modules again. The flag reuses staged .pyd only when NATIVE.json records the same
REM source fingerprint and is not a half-finished claim; otherwise it compiles fully.
python "scripts\compile_pyengine_native.py" --reuse-if-unchanged
if errorlevel 1 (
    echo [ERROR] sidecar native compile failed ^(rc=2 = missing prerequisite, rc=1 = native module import regression^) -- build aborted
    exit /b 1
)

REM --------- Step 5d. staging resource hygiene guard (fail-closed) ----------
REM bundle.resources is three xcopy'd trees, and webui's own verify-dist cannot see the other two
REM (the `resources/` and `gui/src-tauri/webui/dist` staging copies). Measured on 0.2.17: each had
REM 103 .map files, 304 internal docs, AGENTS.md/Cargo.lock/config.yaml, 2 __pycache__ dirs.
REM A failure here blocks the build -- better a failed package than an installer full of source.
echo [5d] staging resource hygiene guard (source maps / internal docs / machine state)...
python "scripts\check-shipped-resources.py"
if errorlevel 1 (
    echo [ERROR] staging resource hygiene guard failed, packaging aborted ^(details above^)
    exit /b 1
)

REM --------- Step 5e. pyengine build-edition stamp (fail-closed, added 2026-11-15) ---------
REM opensquilla/edition.py imports _build_edition at runtime, so the channel is whatever bytes ship.
REM Step 4 robocopied pyengine\src in from the repo (EDITION = "public"), so the rewrite belongs HERE:
REM after that copy, after Step 5c rewrote the tree into .pyd, and before the bundler reads it.
REM The script re-reads the staged file through scripts\check-build-edition.py -- a write that returned
REM is not evidence; only the bytes read back off disk are. No skip switch exists on either half.
echo [5e] stamping the pyengine build-edition marker (%MARGUERITE_CHANNEL%)...
python "%~dp0stamp-build-edition.py" --channel %MARGUERITE_CHANNEL%
if errorlevel 1 (
    echo [ERROR] build-edition stamp/read-back failed for channel %MARGUERITE_CHANNEL% -- packaging aborted
    exit /b 1
)

REM --------- Step 6. cargo tauri build ---------
where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERROR] cargo not found! install Rust first ^(rustup.rs^) and add it to PATH.
    exit /b 1
)

echo [6/7] running cargo tauri build (MSI + NSIS, WebView2 offlineInstaller embedded silently)
cd /d "%TAURI_DIR%" || exit /b 1
set "CARGO_TARGET_DIR=%TARGET_DIR%"
set "RUST_BACKTRACE=1"
REM Step 5c already replaced resources\pyengine with a .pyd tree. By default build.rs does remove_dir_all and then
REM recopies everything, bringing the repo's plaintext .py straight back (the hardening is wasted), and verify_pyengine_sync
REM panics outright on "source has it, target does not". This switch makes it step aside; Step 5c now owns resource placement.
set "MARGUERITE_NATIVE_BUILD=1"
if defined MARGUERITE_TAURI_CONFIG (
    cargo tauri build --verbose --config "%MARGUERITE_TAURI_CONFIG%" -- --no-default-features --features %MARGUERITE_CHANNEL%
) else (
    cargo tauri build --verbose -- --no-default-features --features %MARGUERITE_CHANNEL%
)
if errorlevel 1 (
    echo.
    echo [ERROR] Tauri packaging failed! see the log above.
    exit /b 1
)

REM --------- Step 6b. rescan materialized resources (check again after the build) ---------
REM gui\src-tauri\build.rs unconditionally recopies resources\pyengine and
REM the embedded gateway's static/dist **during** the build -- i.e. the tree Step 5d checked gets overwritten and redone afterwards.
REM Checking only the staging tree can therefore be "guard green, installer red". Measured in the snapshot left by the previous build
REM at %TARGET_DIR%\release\resources: 425 .map files, 4900 recoverable source files,
REM 134 KB of AGENTS.md, 22.3 MB / 313 internal docs. So this step is not optional.
cd /d "%REPO_ROOT%"
echo [6b] rescanning the resource tree the build actually carries ...
if not exist "%TARGET_DIR%\release\resources" (
    echo [ERROR] %TARGET_DIR%\release\resources not found -- cannot verify what the installer really carries
    exit /b 1
)
python "scripts\check-shipped-resources.py" --root "%TARGET_DIR%\release\resources"
if errorlevel 1 (
    echo [ERROR] built-output resource hygiene guard failed; this installer is not releasable ^(details above^)
    exit /b 1
)
REM The installer carries %TARGET_DIR%\release\resources, not the staging copy, and build.rs re-stages
REM pyengine during the build when NATIVE.json is absent (plaintext mode) -- which restores the source
REM EDITION = "public". So the edition is read back out of the tree that actually ships, per channel.
python "%~dp0check-build-edition.py" --channel %MARGUERITE_CHANNEL% --path "%TARGET_DIR%\release\resources\pyengine\src\opensquilla\_build_edition.py"
if errorlevel 1 (
    echo [ERROR] build-edition gate failed on the built resource tree ^(expected %MARGUERITE_CHANNEL%^); this installer is not releasable
    exit /b 1
)

REM --------- Step 7. artifact output ---------
echo.
if not exist "%TARGET_DIR%\release\bundle" (
    echo [ERROR] cargo returned success but the bundle dir does not exist: %TARGET_DIR%\release\bundle
    exit /b 1
)
set "FOUND_MSI="
set "FOUND_NSIS="
for /r "%TARGET_DIR%\release\bundle" %%F in (*.msi) do if %%~zF GTR 0 set "FOUND_MSI=%%F"
for /r "%TARGET_DIR%\release\bundle" %%F in (*.exe) do if %%~zF GTR 0 set "FOUND_NSIS=%%F"
if not defined FOUND_MSI (
    if defined MARGUERITE_NO_MSI (
        echo [WARN] no MSI produced this run ^(WiX toolchain unavailable, NSIS only^); the manifest records installers.msi=false honestly.
    ) else (
        echo [ERROR] cargo returned success but there is no non-empty MSI installer.
        exit /b 1
    )
)
if not defined FOUND_NSIS (
    echo [ERROR] cargo returned success but there is no non-empty NSIS installer.
    exit /b 1
)
echo ============================================================
echo  [7/7] packaging complete!
echo  Artifact dir: %TARGET_DIR%\release\bundle\
echo ============================================================
dir /s /b "%TARGET_DIR%\release\bundle\*.msi" "%TARGET_DIR%\release\bundle\*.exe" 2>nul
endlocal
