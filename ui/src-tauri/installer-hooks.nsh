; NetRoute steps in the Tauri NSIS installer. It runs as administrator.

!macro NETROUTE_STOP
  ; A running engine keeps netroute.exe and sing-box.exe open.
  ${If} ${FileExists} "$INSTDIR\netroute.exe"
    nsExec::ExecToLog '"$INSTDIR\netroute.exe" stop'
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro NETROUTE_STOP
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; After an update, start the service again if it starts with Windows.
  nsExec::ExecToLog '"$INSTDIR\netroute.exe" service resume'
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro NETROUTE_STOP
  ${If} $UpdateMode <> 1
    nsExec::ExecToLog '"$INSTDIR\netroute.exe" service uninstall'
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext all
    RMDir /r "$APPDATA\NetRoute" ; %ProgramData%\NetRoute
  ${EndIf}
!macroend
