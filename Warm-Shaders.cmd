@echo off
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\warm-rtx3070.ps1" %*
if errorlevel 1 (
    echo.
    pause
    exit /b %ERRORLEVEL%
)
