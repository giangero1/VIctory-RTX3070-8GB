@echo off
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\rtx3070-8gb.ps1" -SeriesX %*
if errorlevel 1 (
    echo.
    pause
    exit /b %ERRORLEVEL%
)
