; Dockline installer hooks (bundle > windows > nsis > installerHooks).
;
; While Dockline runs, the Windows taskbar is hidden. So before files are
; replaced or removed, Dockline is asked to quit the polite way: it puts the
; Windows taskbar back on its own as it exits. Killing it instead would leave
; the work to its watchdog.

!define DOCKLINE_EXE "Dockline.exe"
!define DOCKLINE_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
; Name of the "start with Windows" value (src-tauri/src/win/autostart.rs).
!define DOCKLINE_RUN_VALUE "TalTaskbar"

; Every Dockline build listens for the same quit signal, so any copy of the
; exe can deliver it, also to an older running version.
!macro DOCKLINE_ASK_TO_QUIT EXE
  ${If} ${FileExists} "${EXE}"
    nsExec::Exec '"${EXE}" --quit'
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Closing Dockline..."
  !insertmacro DOCKLINE_ASK_TO_QUIT "$INSTDIR\${DOCKLINE_EXE}"
  ; Builds from before the rename ("Taskbar", installed per machine).
  !insertmacro DOCKLINE_ASK_TO_QUIT "$PROGRAMFILES64\Taskbar\taskbar.exe"
  !insertmacro DOCKLINE_ASK_TO_QUIT "$PROGRAMFILES64\Taskbar\Taskbar.exe"
  ; Let Windows bring its taskbar back before files are replaced.
  Sleep 1500
!macroend

!macro NSIS_HOOK_POSTINSTALL
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Closing Dockline and restoring the Windows taskbar..."
  !insertmacro DOCKLINE_ASK_TO_QUIT "$INSTDIR\${DOCKLINE_EXE}"
  Sleep 1500
  ; Belt and braces: show the Windows taskbar even if Dockline wasn't running.
  ${If} ${FileExists} "$INSTDIR\${DOCKLINE_EXE}"
    nsExec::Exec '"$INSTDIR\${DOCKLINE_EXE}" --restore'
    Pop $0
  ${EndIf}
  ; Don't leave a "start with Windows" entry pointing at a removed exe.
  DeleteRegValue HKCU "${DOCKLINE_RUN_KEY}" "${DOCKLINE_RUN_VALUE}"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend
