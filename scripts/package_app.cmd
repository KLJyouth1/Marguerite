@echo off
chcp 936 >nul
REM GBK/cp936 + CRLF UTF-8 chcp 65001
REM cmd.exe echo phantom command
REM python scripts/check-batch-parse.py scripts/package_app.cmd
REM 2026-11-03 1947 U+FFFD 79fe795
REM ============================================================================
REM Marguerite Windows / MSI + NSIS
REM
REM os error 5 / Permission denied background
REM cargo
REM 1) CARGO_TARGET_DIR D:\cargo-target\marguerite-package target
REM
REM 2)
REM 3)
REM
REM Tauri dialog / single-instance
REM WebView2 offlineInstaller cargo
REM   set OFFLINE=--offline
REM
REM ============================================================================

setlocal

if not defined MARGUERITE_CHANNEL set "MARGUERITE_CHANNEL=%~1"
if not defined MARGUERITE_CHANNEL set "MARGUERITE_CHANNEL=public"
if /I not "%MARGUERITE_CHANNEL%"=="public" if /I not "%MARGUERITE_CHANNEL%"=="internal" (
    echo [pkg][ERROR] MARGUERITE_CHANNEL must be public or internal
    exit /b 1
)

REM ---- 0. ----
set "REPO_ROOT=%~dp0.."
set "TAURI_DIR=%REPO_ROOT%\gui\src-tauri"
REM = webui/ Vue Web UI
set "WEBUI_SRC=%REPO_ROOT%\webui\dist"
set "WEBUI_DST=%TAURI_DIR%\webui\dist"
if defined MARGUERITE_PACKAGE_TARGET if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=%MARGUERITE_PACKAGE_TARGET%-%MARGUERITE_CHANNEL%"
call "%~dp0build-target.cmd" "marguerite-package-%MARGUERITE_CHANNEL%"
if errorlevel 1 exit /b 1
if not defined CARGO_TARGET_DIR exit /b 1
set "TARGET_DIR=%CARGO_TARGET_DIR%"

REM ---- 1. ----
REM 2026-10-22 `rmdir /s /q "%TARGET_DIR%" 2>nul` ** **
REM
REM tauri bundling bundle.resources
REM chunk 92 / 19.8 MB
REM HEVC
REM ** **
if exist "%TARGET_DIR%" (
 echo [pkg] %TARGET_DIR% ...
    rmdir /s /q "%TARGET_DIR%" 2>nul
    if exist "%TARGET_DIR%" (
 echo [pkg][ ] %TARGET_DIR%
 echo [pkg] marguerite-gui.exe / / /
 echo [pkg]
        exit /b 1
    )
)
mkdir "%TARGET_DIR%" 2>nul
if not exist "%TARGET_DIR%" (
 echo [pkg][ ] %TARGET_DIR%
    exit /b 1
)

REM ---- 2. ----
echo [pkg] webui/dist.old* ...
for /d %%D in ("%REPO_ROOT%\webui\dist.old*") do (
    if exist "%%D" rmdir /s /q "%%D" 2>nul && echo   removed %%D
)

for /d %%D in ("%TAURI_DIR%\webui\dist.*") do (
    if exist "%%D" rmdir /s /q "%%D" 2>nul && echo   removed %%D
)

REM ---- 3. webui/dist ----
REM tauri.conf.json bundle.resources "webui/dist"
REM src-tauri gui/src-tauri/webui/dist
REM resolve_webui_dir resource_dir/webui/dist
if not exist "%WEBUI_SRC%" (
 echo [pkg][ ] webui/dist %WEBUI_SRC%
 echo [pkg] webui npm run build
    exit /b 1
)
REM 2026-10-23
REM 4 JPG pets/skin-*.jpg
REM canvas/3D
REM webui/src/components/pet/skins.ts kind=canvas|model image
REM JPG
REM pets/ " "
REM index.html
set "PETS_SRC=%WEBUI_SRC%\pets"
if exist "%PETS_SRC%" (
 echo [pkg] pets/ ...
 REM errorlevel %VAR% if for
 REM find /v "" 1
    dir /b /a-d "%PETS_SRC%" 2^>nul | find /v "" >nul
 if errorlevel 1 echo [pkg][ ] pets/ 404
) else (
 echo [pkg] pets/ canvas/3D
)
if not exist "%WEBUI_SRC%\index.html" (
 echo [pkg][ ] webui/dist index.html
 echo [pkg] npm run build
    exit /b 1
)
echo [pkg] webui/dist -^> %WEBUI_DST%
if exist "%WEBUI_DST%" rmdir /s /q "%WEBUI_DST%" 2>nul
if exist "%WEBUI_DST%" (
    echo [pkg][ERROR] cannot clear old WEBUI_DST
    exit /b 1
)
xcopy /E /I /Y "%WEBUI_SRC%" "%WEBUI_DST%" >nul
if errorlevel 1 (
    echo [pkg][ERROR] WEBUI copy failed
    exit /b 1
)
if not exist "%WEBUI_DST%\index.html" (
    echo [pkg][ERROR] staged WEBUI index.html missing
    exit /b 1
)
REM static/dist Control UI
REM 2026-10-12
REM 2026-10-13 `gui/src-tauri/build.rs` ** ** pyengine
REM webui/dist build.rs pyengine
REM pyengine/src/opensquilla/gateway/static/ dist/
REM ** **
set "GW_STATIC_DIST=%TAURI_DIR%\resources\pyengine\src\opensquilla\gateway\static\dist"
if exist "%GW_STATIC_DIST%" rmdir /s /q "%GW_STATIC_DIST%" 2>nul
if exist "%GW_STATIC_DIST%" (
    echo [pkg][ERROR] cannot clear old GW_STATIC_DIST
    exit /b 1
)
xcopy /E /I /Y "%WEBUI_SRC%" "%GW_STATIC_DIST%" >nul
if errorlevel 1 (
    echo [pkg][ERROR] gateway WEBUI copy failed
    exit /b 1
)
if not exist "%GW_STATIC_DIST%\index.html" (
 echo [pkg][ ] resources\pyengine\...\gateway\static\dist Control UI
    exit /b 1
)
echo [pkg] static/dist index.html + pets/ .

REM ---- 3. cargo ----
REM Stage third-party notices into resources/licenses
python "%REPO_ROOT%\scripts\stage-third-party-notices.py"
if errorlevel 1 (
    echo [pkg][ERROR] third-party notices staging failed
    exit /b 1
)

where cargo >nul 2>nul
if errorlevel 1 (
 echo [pkg][ ] cargo Rust PATH https://rustup.rs
    exit /b 1
)

REM ---- 4. cargo --offline ----
set "OFFLINE="

REM ---- 5. MSI + NSIS WebView2 offlineInstaller ----
REM tauri bundling
REM build.rs gui/src-tauri/webui/dist ** **
set "PKG_WEBUI=%TARGET_DIR%\release\webui\dist"
if exist "%PKG_WEBUI%" (
 echo [pkg][ ] 1 target %PKG_WEBUI%
 echo [pkg]
    exit /b 1
)

echo [pkg] cargo tauri build target=%TARGET_DIR% offline=%OFFLINE%
cd /d "%TAURI_DIR%" || exit /b 1
set "CARGO_TARGET_DIR=%TARGET_DIR%"
if defined MARGUERITE_TAURI_CONFIG (
    if not exist "%MARGUERITE_TAURI_CONFIG%" (
        echo [pkg][ERROR] overlay config not found: %MARGUERITE_TAURI_CONFIG%
        exit /b 1
    )
    echo [pkg] overlay=%MARGUERITE_TAURI_CONFIG%
    cargo tauri build %OFFLINE% --config "%MARGUERITE_TAURI_CONFIG%" -- --no-default-features --features %MARGUERITE_CHANNEL%
) else (
    cargo tauri build %OFFLINE% -- --no-default-features --features %MARGUERITE_CHANNEL%
)
if errorlevel 1 (
 echo [pkg][ ]
    exit /b 1
)

REM ---- 6. ** ** ----
REM 92
if not exist "%PKG_WEBUI%" (
 echo [pkg][ ] %PKG_WEBUI%
    exit /b 1
)
set "SRC_COUNT=0"
set "PKG_COUNT=0"
for /r "%WEBUI_SRC%" %%F in (*) do @set /a "SRC_COUNT+=1" >nul
for /r "%PKG_WEBUI%" %%F in (*) do @set /a "PKG_COUNT+=1" >nul
echo [pkg] =%SRC_COUNT% =%PKG_COUNT%
if not "%SRC_COUNT%"=="%PKG_COUNT%" (
 echo [pkg][ ]
 echo [pkg] tauri bundling bundle.resources
 echo [pkg] "%PKG_WEBUI%" %TARGET_DIR%
    exit /b 1
)
echo [pkg] %SRC_COUNT%

if not exist "%TARGET_DIR%\release\bundle" (
    echo [pkg][ERROR] cargo returned success but bundle directory is missing
    exit /b 1
)
set "FOUND_MSI="
set "FOUND_NSIS="
for /r "%TARGET_DIR%\release\bundle" %%F in (*.msi) do if %%~zF GTR 0 set "FOUND_MSI=%%F"
for /r "%TARGET_DIR%\release\bundle" %%F in (*.exe) do if %%~zF GTR 0 set "FOUND_NSIS=%%F"
if not defined FOUND_MSI (
    echo [pkg][ERROR] no non-empty MSI installer was produced
    exit /b 1
)
if not defined FOUND_NSIS (
    echo [pkg][ERROR] no non-empty NSIS installer was produced
    exit /b 1
)
echo [pkg] package complete; MSI and NSIS artifacts verified non-empty.
endlocal
