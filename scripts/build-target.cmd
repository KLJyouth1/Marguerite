@echo off
if "%~1"=="" exit /b 2
if not defined MARGUERITE_CARGO_TARGET_ROOT set "MARGUERITE_CARGO_TARGET_ROOT=D:\cargo-target"
if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=%MARGUERITE_CARGO_TARGET_ROOT%\%~1"
if /I "%~2"=="/print" echo %CARGO_TARGET_DIR%
