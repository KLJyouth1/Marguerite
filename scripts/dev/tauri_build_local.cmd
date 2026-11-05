@echo off
cd /d "D:\Downloads\Marguerite\marguerite\gui\src-tauri"
call "%~dp0..\build-target.cmd" "tauri-build-local"
if errorlevel 1 exit /b 1
if not defined CARGO_TARGET_DIR exit /b 1
set "RUST_BACKTRACE=1"
cargo tauri build --verbose
