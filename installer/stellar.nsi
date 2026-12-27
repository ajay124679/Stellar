; Stellar installer (NSIS 3). Builds Stellar-Setup-<version>.exe.
;
;   makensis -DVERSION=0.1.0 -DBIN=path\to\stellar.exe -DAPPBIN=path\to\stellar-app.exe installer\stellar.nsi
;
; stellar-app.exe is the desktop app (the Start menu's "Stellar"); stellar.exe
; is the engine it runs, and the `stellar` command for terminals.
;
; Per-user install, no admin rights: %LOCALAPPDATA%\Programs\Stellar.
; Themes, plugins and settings live in %APPDATA%\Stellar, which the
; uninstaller keeps unless you ask otherwise.
;
; Two options run Stellar in the background: a sign-in entry (HKCU Run), and
; "Steam starts ready", which adds one empty file to Steam's folder
; (.cef-enable-remote-debugging) so Steam turns on debugging by itself. None
; of Steam's own files change; unticking it, or uninstalling, deletes it.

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
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define MARKER ".cef-enable-remote-debugging"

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
!include "Sections.nsh"

!define MUI_ICON "stellar.ico"
!define MUI_UNICON "stellar.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC

!define MUI_WELCOMEPAGE_TITLE "Install Stellar ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Stellar is a fast, lightweight Steam theme changer written in Rust. It runs Stellar and Millennium themes and plugins.$\r$\n$\r$\nIt never changes Steam's own files: quit Stellar and Steam is exactly as it was.$\r$\n$\r$\nNothing else is needed. Stellar is a single program, so you don't need Rust or any other tools."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE-MIT"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "Stellar is installed.$\r$\n$\r$\nOpen it from the Start menu. Closing its window keeps Stellar running in the background, so your themes stay on. To stop it, use Quit Stellar in its System page.$\r$\n$\r$\nIf Steam is open right now, restart it once so it picks Stellar up."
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


Function StartStellar
  Exec '"$INSTDIR\stellar-app.exe"'
FunctionEnd

; Stop a running Stellar first so its files can be replaced. `stellar stop`
; asks the engine to clean Steam up and exit; then the window is closed (it
; no longer owns the engine), and anything left is ended.
; A bundled example that's no longer bundled: switch it off and move the
; installed copy (one with Stellar's manifest) to backups.
!macro RetireExample KIND ID
  ${If} ${FileExists} "$APPDATA\Stellar\${KIND}\${ID}\stellar.toml"
    nsExec::Exec '"$INSTDIR\stellar.exe" --color never disable ${ID}'
    Pop $0
    CreateDirectory "$APPDATA\Stellar\backups\${KIND}"
    Rename "$APPDATA\Stellar\${KIND}\${ID}" "$APPDATA\Stellar\backups\${KIND}\${ID}-removed-in-1.1.0"
  ${EndIf}
!macroend

!macro StopStellar
  ${If} ${FileExists} "$INSTDIR\stellar.exe"
    nsExec::Exec '"$INSTDIR\stellar.exe" --color never stop'
    Pop $0
  ${EndIf}
  nsExec::Exec 'taskkill /IM stellar-app.exe'
  Pop $0
  ${If} $0 == 0
    Sleep 1500
  ${EndIf}
  nsExec::Exec 'taskkill /IM stellar-app.exe /F'
  Pop $0
  nsExec::Exec 'taskkill /IM stellar.exe /F'
  Pop $0
!macroend

Section "Stellar (required)" SecCore
  SectionIn RO
  !insertmacro StopStellar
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

Section "Themes and example plugins" SecExamples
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
  ; Aika isn't licensed for redistribution, so it isn't in this installer:
  ; Stellar downloads it from its author's GitHub (github.com/hatewxb/Aika),
  ; as you would yourself. Without internet, SpaceTheme is there anyway.
  StrCpy $3 1
  ${IfNot} ${FileExists} "$APPDATA\Stellar\themes\Aika\skin.json"
    DetailPrint "Downloading Aika from github.com/hatewxb/Aika..."
    nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never get aika'
    Pop $3
  ${Else}
    StrCpy $3 0
  ${EndIf}
  ; A starter look, on first install only, so a reinstall never re-enables
  ; something you turned off.
  ${If} $FreshConfig == 1
    ${If} $3 == 0
      DetailPrint "Turning on Aika, the Command Palette and the Session Clock..."
      nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never enable aika command-palette session-clock'
    ${Else}
      DetailPrint "Turning on SpaceTheme, the Command Palette and the Session Clock..."
      nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never enable spacetheme-for-steam command-palette session-clock'
    ${EndIf}
    Pop $2
  ${EndIf}
SectionEnd

Section "Start Stellar when you sign in" SecStartup
  ; Runs with no window, so Steam is themed as soon as it opens.
  WriteRegStr HKCU "${RUN_KEY}" "Stellar" '"$INSTDIR\stellar-app.exe" --background'
SectionEnd

Section "Steam starts ready for Stellar" SecReady
  nsExec::ExecToLog '"$INSTDIR\stellar.exe" --color never steam-ready on'
  Pop $0
  ${If} $0 != 0
    DetailPrint "Couldn't add the file to Steam's folder. Stellar will restart Steam with debugging when needed instead."
  ${EndIf}
SectionEnd

; Unticked background options are turned off, so the installer always
; leaves things as shown.
Section "-Apply background choices"
  ${IfNot} ${SectionIsSelected} ${SecStartup}
    DeleteRegValue HKCU "${RUN_KEY}" "Stellar"
  ${EndIf}
  ${IfNot} ${SectionIsSelected} ${SecReady}
    nsExec::Exec '"$INSTDIR\stellar.exe" --color never steam-ready off'
    Pop $0
  ${EndIf}
  WriteRegDWORD HKCU "${UNINST_KEY}" "BackgroundOffered" 1
  ; Classic XP left the bundled themes in 1.0.0: switch it off and keep the
  ; installed copy in backups, so nothing you had is deleted.
  ${If} ${FileExists} "$APPDATA\Stellar\themes\classic-xp\stellar.toml"
    nsExec::Exec '"$INSTDIR\stellar.exe" --color never disable classic-xp'
    Pop $0
    CreateDirectory "$APPDATA\Stellar\backups\themes"
    Rename "$APPDATA\Stellar\themes\classic-xp" "$APPDATA\Stellar\backups\themes\classic-xp-removed-in-1.0.0"
  ${EndIf}
  ; 1.1.0: Stellar's own looks, the old SpaceTheme port and Theme Tuner left
  ; the bundle (themes are Millennium ones now). Switched off and kept in
  ; backups, never deleted.
  !insertmacro RetireExample themes afterglow
  !insertmacro RetireExample themes aurora
  !insertmacro RetireExample themes deep-space
  !insertmacro RetireExample themes glacier
  !insertmacro RetireExample themes nebula
  !insertmacro RetireExample themes noir
  !insertmacro RetireExample themes oled
  !insertmacro RetireExample themes sakura
  !insertmacro RetireExample themes snowfall
  !insertmacro RetireExample themes synthwave
  !insertmacro RetireExample themes instant
  !insertmacro RetireExample themes system-type
  !insertmacro RetireExample themes stellar
  !insertmacro RetireExample themes spacetheme
  !insertmacro RetireExample plugins theme-tuner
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
  !insertmacro MUI_DESCRIPTION_TEXT ${SecExamples} "SpaceTheme and thirteen plugins (Command Palette, Library Tools, Playtime Stats, ProtonDB and more), plus Aika, downloaded from its author's GitHub. A starter set is switched on the first time. Any Millennium theme works: drop it in your themes folder."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartup} "Starts Stellar in the background, with no window, when you sign in to Windows, so your themes are on as soon as Steam opens."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecReady} "Steam turns on debugging by itself however it's opened, so it never needs restarting for Stellar. Adds one empty file (.cef-enable-remote-debugging) to Steam's folder; Steam's own files don't change."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPath} "Lets you type stellar in Command Prompt or PowerShell. Only changes your own user PATH."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "A Stellar shortcut on your desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; After the sections, so their ids are known here.
Function .onInit
  ; Remember whether this is a first install, before anything is written.
  ${If} ${FileExists} "$APPDATA\Stellar\config.toml"
    StrCpy $FreshConfig 0
  ${Else}
    StrCpy $FreshConfig 1
  ${EndIf}
  ; The background options start ticked the first time they're offered;
  ; after that, an update shows them as you left them.
  ReadRegDWORD $0 HKCU "${UNINST_KEY}" "BackgroundOffered"
  ${If} $0 == 1
    ReadRegStr $1 HKCU "${RUN_KEY}" "Stellar"
    ${If} $1 == ""
      !insertmacro UnselectSection ${SecStartup}
    ${EndIf}
    ReadRegStr $1 HKCU "Software\Valve\Steam" "SteamPath"
    ${If} $1 == ""
    ${OrIfNot} ${FileExists} "$1\${MARKER}"
      !insertmacro UnselectSection ${SecReady}
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ; Stop a running Stellar first so its files can be removed; it removes
  ; everything it injected into Steam as it goes.
  !insertmacro StopStellar
  ; Put Steam and Windows back: no sign-in entry, no file in Steam's folder.
  DeleteRegValue HKCU "${RUN_KEY}" "Stellar"
  ${If} ${FileExists} "$INSTDIR\stellar.exe"
    nsExec::Exec '"$INSTDIR\stellar.exe" --color never steam-ready off'
    Pop $0
  ${EndIf}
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
