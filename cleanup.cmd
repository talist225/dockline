@echo off
chcp 65001 >nul
cd /d "%~dp0"
set BUNDLE=src-tauri\target\release\bundle

if not exist "%BUNDLE%\msi\*.msi" if not exist "%BUNDLE%\nsis\*.exe" (
  echo אצמנ אל הנקתהה ץבוק
  echo הזה ץבוקה תא ךכ רחאו ,update.cmd תא םיצירמ םדוק
  pause
  exit /b 1
)

rem Keep a copy of the installer before deleting the build folder.
if not exist installer mkdir installer
copy /y "%BUNDLE%\msi\*.msi" installer\ >nul 2>&1
copy /y "%BUNDLE%\nsis\*.exe" installer\ >nul 2>&1
echo installer הייקיתל קתעוה הנקתהה ץבוק
echo.
echo src-tauri\target, node_modules, dist :היינב יצבק וקחמיי וישכע
echo אבה ןוכדעב דבל םירזוח םה
choice /c YN /m "אל N ,ןכ Y ?ךישמהל"
if errorlevel 2 exit /b 0

rmdir /s /q src-tauri\target
rmdir /s /q node_modules
rmdir /s /q dist
del /q env-report.txt check-env.cmd 2>nul
rem Old files from phases 1-2 that are no longer used.
del /q src\App.tsx 2>nul
rmdir /s /q src\components 2>nul
rmdir /s /q src\topbar 2>nul
rmdir /s /q src\widgets\clock 2>nul

echo.
echo םויס
pause
