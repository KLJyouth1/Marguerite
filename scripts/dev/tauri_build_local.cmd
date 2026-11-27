@echo off
REM [2026-11-11] UTF-8 file: pin the console code page before any non-ASCII line is read (ASCII on purpose).
chcp 65001 >nul 2>&1
cd /d "%~dp0..\..\gui\src-tauri"
call "%~dp0..\build-target.cmd" "tauri-build-local"
if errorlevel 1 exit /b 1
REM [2026-11-11] 与打包同一条改道规则：禁用盘 -> 允许盘固定子目录，打印一行说明（不静默改）。
call "%~dp0..\build-env-guard.cmd" "dev"
if errorlevel 1 exit /b 1
if not defined CARGO_TARGET_DIR exit /b 1
set "RUST_BACKTRACE=1"
cargo tauri build --verbose
