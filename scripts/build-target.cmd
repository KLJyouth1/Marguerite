@echo off
if "%~1"=="" exit /b 2
if not defined MARGUERITE_CARGO_TARGET_ROOT set "MARGUERITE_CARGO_TARGET_ROOT=D:\cargo-target"
if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=%MARGUERITE_CARGO_TARGET_ROOT%\%~1"
REM [2026-11-12] Build disk gate (fail-closed). Rule: refuse a full build when the target
REM drive has less than MARGUERITE_BUILD_MIN_FREE_GB free (default 30 GB), or when the
REM target lands on C:. Why: on 2026-11-12 05:10 D:\cargo-target hit 75.87 GB, D: ran out
REM of free space, writes failed with os error 112, and core/src/gateway/chat.rs was
REM truncated to 0 bytes. Raise the threshold (e.g. 200) to reproduce the refusal.
REM Details: docs/agents/02-build-and-test.md -> build disk gate.
if not defined MARGUERITE_BUILD_MIN_FREE_GB set "MARGUERITE_BUILD_MIN_FREE_GB=30"
set "BUILD_DISK_PY="
where python >nul 2>&1 && set "BUILD_DISK_PY=python"
if not defined BUILD_DISK_PY (
  where py >nul 2>&1 && set "BUILD_DISK_PY=py -3"
)
if not defined BUILD_DISK_PY (
  echo [build-disk] REFUSE: python not found, cannot read free space ^(fail-closed^).
  exit /b 1
)
%BUILD_DISK_PY% "%~dp0check-build-disk.py" --path "%CARGO_TARGET_DIR%" --threshold-gb %MARGUERITE_BUILD_MIN_FREE_GB%
if errorlevel 1 (
  echo [build-disk] REFUSE: target drive too full or on C: - see output above.
  exit /b 1
)
if /I "%~2"=="/print" echo %CARGO_TARGET_DIR%
