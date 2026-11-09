@echo off
REM Single entry point for channel builds. See scripts\package_channel.ps1.
REM Usage: scripts\package_channel.cmd <public|internal> [build-number] [options]
setlocal
if "%~1"=="" (
    echo usage: package_channel.cmd ^<public^|internal^> [build-number]
    echo   internal requires a build number, e.g. package_channel.cmd internal 3
    exit /b 2
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0package_channel.ps1" %*
exit /b %ERRORLEVEL%
