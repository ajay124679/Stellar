; Stellar installer (NSIS 3). Builds Stellar-Setup-<version>.exe.
;
;   makensis -DVERSION=0.1.0 -DBIN=path\to\stellar.exe installer\stellar.nsi
;
; Per-user install, no admin rights: %LOCALAPPDATA%\Programs\Stellar.
; It never touches Steam's folder. Themes, plugins and settings live in
; %APPDATA%\Stellar, which the uninstaller keeps unless you ask otherwise.

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true

!ifndef VERSION
  !error "pass -DVERSION=x.y.z"
!endif
!ifndef BIN
  !error "pass -DBIN=path\to\stellar.exe"
!endif
!ifndef OUTDIR
  !define OUTDIR "..\target\installer"
!endif

; makensis won't create the output folder itself.
!system 'mkdir "${OUTDIR}"'

!define APP "Stellar"
!define PUBLISHER "ajay124679"
!define URL "https://github.com/ajay124679/Stellar"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Stellar"

Name "${APP}"
OutFile "${OUTDIR}\Stellar-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\Stellar"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
BrandingText "Stellar ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "Stellar installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT OR Apache-2.0"

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define MUI_ICON "stellar.ico"
!define MUI_UNICON "stellar.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC

!define MUI_WELCOMEPAGE_TITLE "Install Stellar ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Stellar adds themes and plugins to the Steam client while it runs.$\r$\n$\r$\nIt never changes Steam's files: close Stellar and Steam is exactly as it was.$\r$\n$\r$\nNothing else is needed. Stellar is a single program, so you don't need Rust or any other tools."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE-MIT"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "Stellar is installed.$\r$\n$\r$\nOpen it from the Start menu. If Steam is already open, Stellar will offer to restart it with debugging on, which Stellar needs to connect.$\r$\n$\r$\nYou can also use the stellar command in any new terminal."
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Start Stellar now"
!define MUI_FINISHPAGE_RUN_FUNCTION StartStellar
!define MUI_FINISHPAGE_LINK "Read the guide on GitHub"
!define MUI_FINISHPAGE_LINK_LOCATION "${URL}#readme"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Var FreshConfig

Function .onInit
  ; Remember whether this is a first install, before anything is written.
  ${If} ${FileExists} "$APPDATA\Stellar\config.toml"
    StrCpy $FreshConfig 0
  ${Else}
    StrCpy $FreshConfig 1
  ${EndIf}
FunctionEnd

Function StartStellar
  ExecShell "open" "$SMPROGRAMS\Stellar\Stellar.lnk"
FunctionEnd

Section "Stellar (required)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "/oname=stellar.exe" "${BIN}"
  File "stellar.ico"
  File "start-stellar.cmd"
  File "path.ps1"
  File "/oname=LICENSE-MIT.txt" "..\LICENSE-MIT"
  File "/oname=LICENSE-APACHE.txt" "..\LICENSE-APACHE"
  SetOutPath "$INSTDIR\examples"
  File /r "..\examples\themes"
  File /r "..\examples\plugins"
  File "/oname=README.md" "..\examples\README.md"

  CreateDirectory "$SMPROGRAMS\Stellar"
  CreateShortcut "$SMPROGRAMS\Stellar\Stellar.lnk" "$INSTDIR\start-stellar.cmd" "" "$INSTDIR\stellar.ico" 0 SW_SHOWNORMAL "" "Start Stellar and its control panel"
  CreateShortcut "$SMPROGRAMS\Stellar\Themes and plugins folder.lnk" "$APPDATA\Stellar" "" "" 0 SW_SHOWNORMAL "" "Your Stellar themes, plugins and settings"
  CreateShortcut "$SMPROGRAMS\Stellar\Uninstall Stellar.lnk" "$INSTDIR\uninstall.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Stellar"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\stellar.ico"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Example themes and plugins" SecExamples
  ; `stellar add` validates each package and copies it into %APPDATA%\Stellar.
  ; Without --force it leaves packages you already have (and may have edited) alone.
  DetailPrint "Adding example themes and plugins..."
  FindFirst $0 $1 "$INSTDIR\examples\themes\*"
  ${DoWhile} $1 != ""
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never add "$INSTDIR\examples\themes\$1"'
      Pop $2
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  FindFirst $0 $1 "$INSTDIR\examples\plugins\*"
  ${DoWhile} $1 != ""
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never add "$INSTDIR\examples\plugins\$1"'
      Pop $2
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  ; A starter look, on first install only, so a reinstall never re-enables
  ; something you turned off.
  ${If} $FreshConfig == 1
    DetailPrint "Turning on Glacier, Nebula, Snowfall and the Command Palette..."
    nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never enable glacier nebula snowfall command-palette session-clock'
    Pop $2
  ${EndIf}
SectionEnd

Section "Add stellar to PATH (for terminals)" SecPath
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1" -Action add -Dir "$INSTDIR"'
  Pop $0
  ${If} $0 != 0
    DetailPrint "Could not update PATH ($0). You can still run Stellar from the Start menu."
  ${EndIf}
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
SectionEnd

Section /o "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\Stellar.lnk" "$INSTDIR\start-stellar.cmd" "" "$INSTDIR\stellar.ico" 0 SW_SHOWNORMAL "" "Start Stellar and its control panel"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "The stellar program, Start menu shortcuts and an uninstaller."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecExamples} "Eleven themes and plugins: Nebula, Snowfall, Noir, Command Palette, Field Notes and more. A starter set is switched on the first time."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPath} "Lets you type stellar in Command Prompt or PowerShell. Only changes your own user PATH."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "A Stellar shortcut on your desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  ; Stop a running Stellar first so its files can be removed. Stopping it
  ; also removes everything it injected into Steam.
  nsExec::Exec 'taskkill /IM stellar.exe /F'
  Pop $0
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1" -Action remove -Dir "$INSTDIR"'
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000

  Delete "$DESKTOP\Stellar.lnk"
  RMDir /r "$SMPROGRAMS\Stellar"
  Delete "$INSTDIR\stellar.exe"
  Delete "$INSTDIR\stellar.ico"
  Delete "$INSTDIR\start-stellar.cmd"
  Delete "$INSTDIR\path.ps1"
  Delete "$INSTDIR\LICENSE-MIT.txt"
  Delete "$INSTDIR\LICENSE-APACHE.txt"
  RMDir /r "$INSTDIR\examples"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"

  ${IfNot} ${Silent}
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your Stellar themes, plugins and settings?$\r$\n$\r$\n$APPDATA\Stellar" IDNO keep
    RMDir /r "$APPDATA\Stellar"
    keep:
  ${EndIf}
SectionEnd
