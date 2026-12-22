; What the setup does beyond Tauri's own steps.
;
; - It waits for a run that is installing updates. Such a run takes minutes,
;   and replacing its program in the middle would leave half an update.
; - Uninstalling removes the scheduled tasks that start this installation.
;   Updating keeps them.
;
; The texts are here because an uninstaller has no other place for them yet;
; every other language gets the English one.

!include LogicLib.nsh

; Seconds. A person is asked after a minute, a silent setup gives up later.
!ifndef ODYSYNC_WAIT_ASKED
  !define ODYSYNC_WAIT_ASKED 60
!endif
!ifndef ODYSYNC_WAIT_SILENT
  !define ODYSYNC_WAIT_SILENT 600
!endif

; $R9 becomes 1 when FILE is there and cannot be opened. A program that runs
; cannot be opened for writing, and the lock of a run not at all.
!macro ODYSYNC_IN_USE FILE MODE
  ${If} ${FileExists} "${FILE}"
    ClearErrors
    FileOpen $R8 "${FILE}" ${MODE}
    ${If} ${Errors}
      StrCpy $R9 1
    ${Else}
      FileClose $R8
    ${EndIf}
  ${EndIf}
!macroend

!macro ODYSYNC_WAIT_FOR_RUN
  Push $R6
  Push $R7
  Push $R8
  Push $R9
  StrCpy $R6 0
  ReadEnvStr $R7 "ProgramData"
  ${Do}
    StrCpy $R9 0
    !insertmacro ODYSYNC_IN_USE "$INSTDIR\odysync.exe" a
    !insertmacro ODYSYNC_IN_USE "$INSTDIR\odysync-background.exe" a
    !insertmacro ODYSYNC_IN_USE "$R7\Odysync\apply.lock" r
    ${If} $R9 = 0
      ${ExitDo}
    ${EndIf}

    ${If} $R6 = 0
      ${If} $LANGUAGE = 1031
        DetailPrint "Odysync arbeitet gerade. Warte, bis es fertig ist ..."
      ${Else}
        DetailPrint "Odysync is working right now. Waiting for it to finish ..."
      ${EndIf}
    ${EndIf}

    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      ${If} $R6 >= ${ODYSYNC_WAIT_SILENT}
        ; What Windows Installer says when another installation is running.
        SetErrorLevel 1618
        Quit
      ${EndIf}
    ${ElseIf} $R6 >= ${ODYSYNC_WAIT_ASKED}
      ${If} $LANGUAGE = 1031
        StrCpy $R8 "Odysync installiert gerade Updates oder ist in einem Terminal geöffnet. Warte einen Moment und versuche es dann erneut."
      ${Else}
        StrCpy $R8 "Odysync is installing updates or is open in a terminal. Wait a moment, then try again."
      ${EndIf}
      ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$R8" IDCANCEL`
        SetErrorLevel 1618
        Quit
      ${EndIf}
      StrCpy $R6 0
    ${EndIf}

    Sleep 1000
    IntOp $R6 $R6 + 1
  ${Loop}
  Pop $R9
  Pop $R8
  Pop $R7
  Pop $R6
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro ODYSYNC_WAIT_FOR_RUN
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro ODYSYNC_WAIT_FOR_RUN
  ; A setup that removes the old version first runs this uninstaller where it
  ; lies, without telling it that this is an update. Somebody who uninstalls
  ; runs it from a copy in the temporary directory.
  ${If} $UpdateMode <> 1
  ${AndIf} $EXEDIR != $INSTDIR
  ${AndIf} ${FileExists} "$INSTDIR\odysync-background.exe"
    ExecWait '"$INSTDIR\odysync-background.exe" --remove-tasks'
  ${EndIf}
!macroend
