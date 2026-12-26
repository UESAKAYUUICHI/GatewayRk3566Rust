@echo off
setlocal
cd /d "%~dp0"
title Energy Gateway

rem Self-contained launcher for GatewayRk3566Rust (no longer depends on ..\scripts\Start-LocalProject.ps1).
rem Builds the Rust backend and starts it on 127.0.0.1:18080, starts the Vue dev server on 127.0.0.1:5173,
rem and keeps every generated file (cargo target, sqlite db, logs) under ..\ForAI\GatewayRk3566Rust.
set "PS=powershell.exe"
where pwsh.exe >nul 2>nul && set "PS=pwsh.exe"
"%PS%" -NoProfile -ExecutionPolicy Bypass -File "%~dp0start-local.ps1" %*
set "result=%errorlevel%"
if not "%result%"=="0" (
    echo.
    echo Gateway launcher exited with code %result%.
    pause
)
exit /b %result%