@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"
title Dockline

rem For development: builds the installer from this folder and installs it.
rem Everyone else just runs Dockline_x.y.z_x64-setup.exe from GitHub Releases.

rem Where the installed app is (it writes this file every time it starts).
set "APP="
if exist "%APPDATA%\com.tal.taskbar\app-path.txt" set /p APP=<"%APPDATA%\com.tal.taskbar\app-path.txt"

echo Dockline תא רגוס :4 ךותמ 1 בלש
if defined APP if exist "%APP%" "%APP%" --quit
rem Give Windows a moment to bring its own taskbar back.
timeout /t 2 /nobreak >nul

echo תוליבח ןיקתמ :4 ךותמ 2 בלש
call npm install
if errorlevel 1 goto failed

echo תוקד המכ חקול הז .הנקתהה ץבוק תא הנוב :4 ךותמ 3 בלש
call npm run tauri build
if errorlevel 1 goto failed

echo ןיקתמ :4 ךותמ 4 בלש
rem The old "Taskbar" build was installed per machine (MSI). Remove it once,
rem so only Dockline starts with Windows.
for /f "usebackq delims=" %%c in (`powershell -NoProfile -Command "Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue ^| Where-Object { $_.DisplayName -eq 'Taskbar' -and $_.PSChildName -like '{*' } ^| ForEach-Object { $_.PSChildName }"`) do (
  echo (Taskbar) הנשיה הסרגה תא ריסמ
  msiexec /x %%c /passive /norestart
)

set "SETUP="
for /f "delims=" %%f in ('dir /b /o:d "src-tauri\target\release\bundle\nsis\*-setup.exe" 2^>nul') do set "SETUP=src-tauri\target\release\bundle\nsis\%%f"
if not defined SETUP goto failed
start "" /wait "%SETUP%" /S
if errorlevel 1 goto failed

set "APP=%LOCALAPPDATA%\Dockline\Dockline.exe"
if exist "%APP%" start "" "%APP%"
echo.
echo תלעופ השדחה הסרגה .םויס
timeout /t 4 >nul
exit /b 0

:failed
echo.
echo הרזח Windows לש תומישמה תרוש .םייתסה אל ןוכדעה
echo התוא וחלשו הנושארה האיגשה לא הלעמל וללג
pause
exit /b 1
