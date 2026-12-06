@echo off
chcp 65001 >nul
cd /d "%~dp0"
echo הנתשמ אל רבד םוש .הדובעה ןחלוש ילמס לע עדימ ףסוא
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0desktop-check.ps1"
echo.
echo םייס :Claudeל בותכל רשפא .וזה הייקיתב רמשנ חודה .םויס
pause
