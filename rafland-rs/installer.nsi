; rafLand installer: one small file that unpacks rafland.exe and hands over to its own setup window
; (src/setup.rs). Nothing of NSIS is ever visible. /UPDATE, /S and /D=dir are passed on.
; Build:  makensis -DEXE=<rafland.exe> -DVERSION=2.7.0 -DOUT=<setup.exe> installer.nsi
Unicode true
SetCompressor /SOLID lzma
!include "FileFunc.nsh"

Name "rafLand"
OutFile "${OUT}"
RequestExecutionLevel user
SilentInstall silent
Icon "assets\icon.ico"
ManifestDPIAware true
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "rafLand"
VIAddVersionKey "FileDescription" "Pemasang rafLand"
VIAddVersionKey "CompanyName" "rafLand"
VIAddVersionKey "LegalCopyright" "rafLand"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

Section
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File "/oname=rafLand-setup.exe" "${EXE}"
  ${GetParameters} $R0
  ExecWait '"$PLUGINSDIR\rafLand-setup.exe" --setup $R0' $R1
  SetErrorLevel $R1
  SetOutPath "$TEMP"   ; so the unpacked folder can be removed
SectionEnd
