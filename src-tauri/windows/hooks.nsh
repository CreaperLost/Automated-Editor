; Helpers of an AeroEdits that is gone (an FFmpeg waiting to hand over its output) keep their
; files from being replaced. Ends the ones that run from this folder, no others.
!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Closing AeroEdits helpers left running (FFmpeg)"
  nsExec::Exec `powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-Process ffmpeg,ffprobe -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and (Split-Path $$_.Path) -eq '$INSTDIR' } | Stop-Process -Force"`
  Pop $0
!macroend
