@echo off
REM [2026-11-11] UTF-8 file. Pin the code page for our own output and for anything we call;
REM cmd.exe fixes THIS file's decoding at open time, so the WHOLE file must stay ASCII.
REM [2026-11-14] Root cause of "is not recognized as an internal or external command":
REM 23 Chinese REM lines were still present; cp936 split them mid-byte and executed the
REM remainder as commands (the fragment came from the "which variable" comment line).
REM chcp cannot fix this file's own decoding, so every non-ASCII byte was converted to
REM ASCII - same fix that package_full.cmd received on 2026-11-13.
chcp 65001 >nul 2>&1
REM ============================================================
REM  Build environment redirection guard (visible redirection, wired 2026-11-11)
REM
REM  Why it exists: this machine's User-level env vars point CARGO_TARGET_DIR and
REM  UV_CACHE_DIR at a drive that check_drive_policy forbids (USB drive, hardware-level
REM  reads hang). Previously you had to override them by hand on every build; forgetting
REM  once meant exiting within 1.3 seconds.
REM  Now the script detects it: if the target lands on a denied drive it redirects to a
REM  fixed subdirectory on an allowed drive, **and prints one line** with
REM  "which var / original value / value actually used / why". Silent redirection is
REM  forbidden - silent redirection is as bad as silent failure, it only pushes the
REM  problem somewhere harder to find.
REM
REM  Usage: call "%~dp0build-env-guard.cmd" <purpose>
REM         <purpose> becomes the landing directory name guard-<purpose>; Step 0b of
REM         package_full.cmd re-validates the leaf name, so it must contain one of
REM         package / internal / public / warmup.
REM  Env:   MARGUERITE_CARGO_TARGET_ROOT  root on the allowed drive (default D:\cargo-target)
REM         MARGUERITE_DENIED_DRIVES      denied drive letters (default E)
REM ============================================================
if "%~1"=="" exit /b 2
if not defined MARGUERITE_CARGO_TARGET_ROOT set "MARGUERITE_CARGO_TARGET_ROOT=D:\cargo-target"
if not defined MARGUERITE_DENIED_DRIVES set "MARGUERITE_DENIED_DRIVES=E"

REM ============================================================
REM  Pre-build disk gate (wired 2026-11-12, fail-closed)
REM
REM  Why it exists: 2026-11-12 05:10, D:\cargo-target grew to 75.87 GB, D: free space hit
REM  zero, writes failed with os error 112 (disk full) and core/src/gateway/chat.rs was
REM  truncated to 0 bytes. Build artifacts filling the disk will corrupt source, so we must
REM  block mechanically BEFORE starting - not rely on someone remembering to check free space.
REM
REM  Rule: free space on the target drive < MARGUERITE_BUILD_MIN_FREE_GB (default 30 GB),
REM  or target on drive C: -> refuse to start a full build and print the top 10 consumers.
REM  Missing python also refuses (cannot read free space -> do not start).
REM  Raise the threshold to reproduce the refusal: set MARGUERITE_BUILD_MIN_FREE_GB=200 then
REM  run this script.
REM ============================================================
if not defined MARGUERITE_BUILD_MIN_FREE_GB set "MARGUERITE_BUILD_MIN_FREE_GB=30"
set "BUILD_DISK_PY="
where python >nul 2>&1 && set "BUILD_DISK_PY=python"
if not defined BUILD_DISK_PY (
  where py >nul 2>&1 && set "BUILD_DISK_PY=py -3"
)
if not defined BUILD_DISK_PY (
  echo [build-disk] REFUSE: python not found, cannot read target drive free space ^(fail-closed, no guessing^).
  exit /b 1
)
%BUILD_DISK_PY% "%~dp0check-build-disk.py" --path "%MARGUERITE_CARGO_TARGET_ROOT%" --threshold-gb %MARGUERITE_BUILD_MIN_FREE_GB%
if errorlevel 1 (
  echo [build-disk] Refusing to start full build: free up the oldest build artifacts first, or point MARGUERITE_CARGO_TARGET_ROOT at a drive with enough space.
  exit /b 1
)

call :guard CARGO_TARGET_DIR "guard-%~1"
call :guard UV_CACHE_DIR "guard-uv-cache"
exit /b 0

:guard
set "VAR=%~1"
set "LEAF=%~2"
call set "CUR=%%%VAR%%%"
if not defined CUR exit /b 0
set "DRV=%CUR:~0,2%"
if not "%DRV:~1,1%"==":" exit /b 0
set "LETTER=%CUR:~0,1%"
echo %MARGUERITE_DENIED_DRIVES% | findstr /I /C:"%LETTER%" >nul
if errorlevel 1 exit /b 0
set "NEW=%MARGUERITE_CARGO_TARGET_ROOT%\%LEAF%"
call set "%VAR%=%NEW%"
echo [build-env] %VAR%: %CUR% -^> %NEW%
echo [build-env]   reason: drive %LETTER% is on the check_drive_policy denied list ^(%MARGUERITE_DENIED_DRIVES%^) --
echo [build-env]   that drive does not return at the hardware level, so building with the old value hangs on a lock; redirected to a fixed subdirectory on an allowed drive.
exit /b 0
