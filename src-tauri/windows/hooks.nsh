; Helpers of an AeroEdits that is gone (an FFmpeg waiting to hand over its output) keep their
; files from being replaced. Ends the ones that run from this folder, no others.
!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Closing AeroEdits helpers left running (FFmpeg)"
  nsExec::Exec `powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-Process ffmpeg,ffprobe -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and (Split-Path $$_.Path) -eq '$INSTDIR' } | Stop-Process -Force"`
  Pop $0
!macroend

; The app is called Aero Studio (STU-8), but the installer keeps the product name AeroEdits: it
; names the install folder and the uninstall entry, so a new name would install a second app
; beside the first. What the user sees is renamed here: the shortcuts and the name in
; Settings > Apps. An update renames the old shortcuts, so a pinned one keeps working.
!define SHOWN_NAME "Aero Studio"

!macro AERO_RENAME_SHORTCUT FOLDER
  ${If} ${FileExists} "${FOLDER}\${PRODUCTNAME}.lnk"
    Delete "${FOLDER}\${SHOWN_NAME}.lnk"
    Rename "${FOLDER}\${PRODUCTNAME}.lnk" "${FOLDER}\${SHOWN_NAME}.lnk"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro AERO_RENAME_SHORTCUT "$SMPROGRAMS\$AppStartMenuFolder"
  !insertmacro AERO_RENAME_SHORTCUT "$SMPROGRAMS"
  !insertmacro AERO_RENAME_SHORTCUT "$DESKTOP"
  WriteRegStr SHCTX "${UNINSTKEY}" "DisplayName" "${SHOWN_NAME}"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    Delete "$SMPROGRAMS\$AppStartMenuFolder\${SHOWN_NAME}.lnk"
    Delete "$SMPROGRAMS\${SHOWN_NAME}.lnk"
    Delete "$DESKTOP\${SHOWN_NAME}.lnk"
  ${EndIf}
!macroend
