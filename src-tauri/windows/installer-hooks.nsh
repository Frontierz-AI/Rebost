; Tauri NSIS hooks (bundle.windows.nsis.installerHooks in tauri.windows.conf.json).

; Visual C++ runtime for this installer's architecture, staged by
; scripts/release-windows.ps1 (Copy-VcRuntime). rebost.exe (Tesseract) and
; llama.cpp's llama-server import MSVCP140.dll and VCRUNTIME140.dll, which a
; fresh Windows may not have. Microsoft allows this app-local copy.
; Defined here, outside the macros, so it names this file's folder.
!define REBOST_VCRT_DIR "${__FILEDIR__}\vcrt"

!macro NSIS_HOOK_PREINSTALL
  !if "${ARCH}" == "x64"
    ; The regular installer on an ARM PC runs Rebost under emulation. Point a
    ; person installing by hand to the ARM download. Updates, passive and
    ; silent installs carry on, so an older x64 copy can still update itself
    ; (the app then offers the ARM build through the updater).
    ${If} ${IsNativeARM64}
    ${AndIf} $UpdateMode <> 1
    ${AndIf} $PassiveMode <> 1
    ${AndIfNot} ${Silent}
      ${If} ${Cmd} `MessageBox MB_YESNO|MB_ICONINFORMATION "This is Rebost for regular Windows PCs, and this PC has an ARM processor.$\r$\n$\r$\nRebost for Windows (ARM) runs faster and more reliably here. Open the download page and stop this installation?" /SD IDNO IDYES`
        ExecShell "open" "https://github.com/Frontierz-AI/Rebost/releases/latest"
        Quit
      ${EndIf}
    ${EndIf}
  !endif
!macroend

!macro NSIS_HOOK_POSTINSTALL
  SetOutPath "$INSTDIR"
  File /nonfatal "${REBOST_VCRT_DIR}\*.dll"

  ; The installer defines MAINBINARYNAME after including the hook file.
  !define REBOST_OPEN_WITH "Software\Classes\Applications\${MAINBINARYNAME}.exe"
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}" "FriendlyAppName" "Rebost"
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".pdf" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".doc" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".docx" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".xls" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".xlsx" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".ppt" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".pptx" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".odt" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".ods" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".odp" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".md" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".markdown" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".txt" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".rtf" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".csv" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".tsv" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".eml" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".msg" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".epub" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".html" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".htm" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".xhtml" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".mp3" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".m4a" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".aac" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".wav" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".flac" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".ogg" ""
  WriteRegStr SHCTX "${REBOST_OPEN_WITH}\SupportedTypes" ".oga" ""
  !undef REBOST_OPEN_WITH
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Before Tauri removes $INSTDIR, which only works once it is empty. Tauri
  ; closes a running Rebost only after this hook, and the open app keeps these
  ; DLLs in use, so close it first (the later check then finds nothing).
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  ; No /REBOOTOK: a delete queued for restart would also remove the copies a
  ; reinstall or update writes to the same paths before then. A DLL still
  ; held by a closing llama-server just stays, and the next install
  ; overwrites it.
  DeleteRegKey SHCTX "Software\Classes\Applications\${MAINBINARYNAME}.exe"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  Delete "$INSTDIR\msvcp140*.dll"
  Delete "$INSTDIR\vcruntime140*.dll"
  Delete "$INSTDIR\concrt140.dll"
!macroend
