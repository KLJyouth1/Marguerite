@echo off
REM Single official desktop package. See scripts\package_channel.ps1.
REM Usage: scripts\package_channel.cmd [public] [-SiteBaseUrl http://127.0.0.1:8790]
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0package_channel.ps1" %*
exit /b %ERRORLEVEL%
