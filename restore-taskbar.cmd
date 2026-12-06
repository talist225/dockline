@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0restore-taskbar.ps1"
timeout /t 3 >nul
