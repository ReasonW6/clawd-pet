; Before uninstalling, the pet takes its hooks, status line and git settings out of Claude
; Code's and git's configuration (main.rs, clean_up). An update keeps them, and so does an
; installer that removes the old version first: it runs the uninstaller in place, while one
; the user starts copies itself to a temp folder and runs from there.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} $EXEDIR != $INSTDIR
    ; Asks to close the pet, which the uninstaller only does after this: it may be called off.
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ClawdPet"
  ${EndIf}
!macroend
