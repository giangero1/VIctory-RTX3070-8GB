@echo off
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\play-rtx3070-8gb.ps1" -SeriesS %*
if errorlevel 1 (
    echo.
    pause
    exit /b %ERRORLEVEL%
)
