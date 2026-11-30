@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\rtx3070.ps1" -Mode Prewarm %*
set "result=%ERRORLEVEL%"
if not "%result%"=="0" pause
exit /b %result%
