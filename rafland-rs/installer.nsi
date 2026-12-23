; rafLand 2.1 native installer (per-user, no admin rights needed)
; Build:  makensis /DEXE=<path to rafland.exe> /DOUT=<setup.exe> installer.nsi
Unicode true
SetCompressor /SOLID lzma
!include "MUI2.nsh"

Name "rafLand"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\rafLand"
InstallDirRegKey HKCU "Software\rafLand" "InstallDir"
RequestExecutionLevel user
BrandingText "rafLand 2.5.2"

!define MUI_ICON "assets\icon.ico"
!define MUI_UNICON "assets\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\rafland.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Jalankan rafLand sekarang"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Indonesian"

Section "rafLand"
  ; close a running copy so the exe can be replaced
  nsExec::Exec 'taskkill /F /IM rafland.exe'
  Sleep 1200
  SetOutPath "$INSTDIR"
  File "/oname=rafland.exe" "${EXE}"
  ; give the taskbar back in case the old copy was replacing it
  ExecWait '"$INSTDIR\rafland.exe" --restore-taskbar'
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\rafLand.lnk" "$INSTDIR\rafland.exe"
  CreateShortcut "$SMPROGRAMS\Pengaturan rafLand.lnk" "$INSTDIR\rafland.exe" "--settings"
  WriteRegStr HKCU "Software\rafLand" "InstallDir" "$INSTDIR"
  !define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\rafLand"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "rafLand"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "2.5.2"
  WriteRegStr HKCU "${UNINST}" "Publisher" "rafLand"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\rafland.exe"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM rafland.exe'
  Sleep 1200
  ; remove only rafLand's Claude Code hooks and the autostart entry; user settings stay
  ExecWait '"$INSTDIR\rafland.exe" --uninstall-hooks'
  Delete "$INSTDIR\rafland.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\rafLand.lnk"
  Delete "$SMPROGRAMS\Pengaturan rafLand.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\rafLand"
  DeleteRegKey HKCU "Software\rafLand"
SectionEnd
