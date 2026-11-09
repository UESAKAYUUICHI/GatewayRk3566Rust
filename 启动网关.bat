@echo off
setlocal
cd /d "%~dp0"
title Energy Gateway
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0..\scripts\Start-LocalProject.ps1" -Project Gateway %*
set "result=%errorlevel%"
echo.
pause
exit /b %result%
