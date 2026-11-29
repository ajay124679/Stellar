; Stellar installer (NSIS 3). Builds Stellar-Setup-<version>.exe.
;
;   makensis -DVERSION=0.1.0 -DBIN=path\to\stellar.exe -DAPPBIN=path\to\stellar-app.exe installer\stellar.nsi
;
; stellar-app.exe is the desktop app (the Start menu's "Stellar"); stellar.exe
; is the engine it runs, and the `stellar` command for terminals.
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
!ifndef APPBIN
  !error "pass -DAPPBIN=path\to\stellar-app.exe"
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
!define MUI_FINISHPAGE_TEXT "Stellar is installed.$\r$\n$\r$\nOpen it from the Start menu: it runs in its own window. If Steam is open without debugging, Stellar offers to restart it for you.$\r$\n$\r$\nClosing the window stops Stellar and puts Steam back exactly as it was."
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
  Exec '"$INSTDIR\stellar-app.exe"'
FunctionEnd

; Close a running Stellar window first so its files can be replaced. Without
; /F, taskkill asks the window to close, and Stellar cleans up Steam as usual.
!macro CloseStellarApp
  nsExec::Exec 'taskkill /IM stellar-app.exe'
  Pop $0
  ${If} $0 == 0
    Sleep 2500
  ${EndIf}
!macroend

Section "Stellar (required)" SecCore
  SectionIn RO
  !insertmacro CloseStellarApp
  SetOutPath "$INSTDIR"
  File "/oname=stellar.exe" "${BIN}"
  File "/oname=stellar-app.exe" "${APPBIN}"
  File "stellar.ico"
  File "path.ps1"
  ; Left by 0.1.0's first build, which started Stellar from a console script.
  Delete "$INSTDIR\start-stellar.cmd"
  File "/oname=LICENSE-MIT.txt" "..\LICENSE-MIT"
  File "/oname=LICENSE-APACHE.txt" "..\LICENSE-APACHE"
  SetOutPath "$INSTDIR\examples"
  File /r "..\examples\themes"
  File /r "..\examples\plugins"
  File "/oname=README.md" "..\examples\README.md"

  CreateDirectory "$SMPROGRAMS\Stellar"
  CreateShortcut "$SMPROGRAMS\Stellar\Stellar.lnk" "$INSTDIR\stellar-app.exe" "" "$INSTDIR\stellar-app.exe" 0 SW_SHOWNORMAL "" "Themes and plugins for Steam"
  CreateShortcut "$SMPROGRAMS\Stellar\Themes and plugins folder.lnk" "$APPDATA\Stellar" "" "" 0 SW_SHOWNORMAL "" "Your Stellar themes, plugins and settings"
  CreateShortcut "$SMPROGRAMS\Stellar\Uninstall Stellar.lnk" "$INSTDIR\uninstall.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Stellar"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\stellar-app.exe"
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
  ; `stellar add --force` validates each package and copies it into
  ; %APPDATA%\Stellar, so an update brings the new versions of the bundled
  ; themes and plugins. Identical copies are left alone; a copy that differs
  ; (an older version, or one you edited) is kept in %APPDATA%\Stellar\backups.
  DetailPrint "Adding example themes and plugins..."
  FindFirst $0 $1 "$INSTDIR\examples\themes\*"
  ${DoWhile} $1 != ""
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never add --force "$INSTDIR\examples\themes\$1"'
      Pop $2
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  FindFirst $0 $1 "$INSTDIR\examples\plugins\*"
  ${DoWhile} $1 != ""
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never add --force "$INSTDIR\examples\plugins\$1"'
      Pop $2
    ${EndIf}
    FindNext $0 $1
  ${Loop}
  FindClose $0
  ; A starter look, on first install only, so a reinstall never re-enables
  ; something you turned off.
  ${If} $FreshConfig == 1
    DetailPrint "Turning on SpaceTheme, the Command Palette and the Session Clock..."
    nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never enable spacetheme command-palette session-clock'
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
  CreateShortcut "$DESKTOP\Stellar.lnk" "$INSTDIR\stellar-app.exe" "" "$INSTDIR\stellar-app.exe" 0 SW_SHOWNORMAL "" "Themes and plugins for Steam"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "The Stellar app and engine, Start menu shortcuts and an uninstaller."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecExamples} "Twenty-one themes and plugins: SpaceTheme, Classic XP, Afterglow, Nebula, Command Palette, Install Size, FACEIT Stats and more. A starter set is switched on the first time."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPath} "Lets you type stellar in Command Prompt or PowerShell. Only changes your own user PATH."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "A Stellar shortcut on your desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  ; Stop a running Stellar first so its files can be removed. Closing the
  ; app stops its engine, which removes everything it injected into Steam;
  ; a `stellar` left running in a terminal is stopped last.
  !insertmacro CloseStellarApp
  nsExec::Exec 'taskkill /IM stellar-app.exe /F'
  Pop $0
  nsExec::Exec 'taskkill /IM stellar.exe /F'
  Pop $0
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1" -Action remove -Dir "$INSTDIR"'
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000

  Delete "$DESKTOP\Stellar.lnk"
  RMDir /r "$SMPROGRAMS\Stellar"
  Delete "$INSTDIR\stellar.exe"
  Delete "$INSTDIR\stellar-app.exe"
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
    RMDir /r "$LOCALAPPDATA\Stellar"
    keep:
  ${EndIf}
SectionEnd
