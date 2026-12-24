; Voltray setup: installs for the current user only, no admin rights.
;   %LOCALAPPDATA%\Programs\Voltray\voltray.exe
;   Start menu shortcut, an entry in Settings > Apps > Installed apps,
;   "Start with Windows" (the same Run entry the app's own menu switches).
; Built by scripts/build_installer.sh:
;   makensis -DVERSION=0.16.2 -DEXE=path\to\voltray.exe -DOUT=path\to\setup.exe voltray.nsi

Target amd64-unicode
ManifestDPIAware true
ManifestSupportedOS all
RequestExecutionLevel user
SetCompressor /SOLID lzma

!ifndef VERSION
  !error "VERSION not defined"
!endif
!ifndef EXE
  !error "EXE not defined"
!endif
!ifndef OUT
  !define OUT "VoltraySetup-${VERSION}.exe"
!endif

!define APP "Voltray"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Voltray"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
!define SETTINGS_KEY "Software\Voltray"

; Battery Tray, Voltray's name before 0.19. The setup takes an installed one
; out; the app brings its settings and history along at its first start.
!define OLD_APP "Battery Tray"
!define OLD_UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BatteryTray"
!define OLD_SETTINGS_KEY "Software\BatteryTray"

Name "${APP}"
Caption "$(CAPTION)"
UninstallCaption "$(UN_CAPTION)"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
BrandingText " "
; The Windows 11 font, as in the app.
SetFont "Segoe UI" 9
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} setup"
VIAddVersionKey "CompanyName" "${APP}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 ${APP}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "WinMessages.nsh"
!include "FileFunc.nsh"

!define MUI_CUSTOMFUNCTION_GUIINIT GuiInit
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.GuiInit
!define MUI_ICON "..\app\assets\voltray.ico"
!define MUI_UNICON "..\app\assets\voltray.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "welcome.bmp"

; Filled in by .onInit: a PC with Battery Tray gets its own words.
Var WelcomeTitle
Var WelcomeText
; "Start with Windows" as Battery Tray left it: 1, 0, or empty (never had it).
Var OldAutostart
; The uninstaller's box "Delete my settings and history too", and its answer.
Var ForgetBox
Var Forget
; 1 when Windows' apps are in dark mode.
Var Dark

!define MUI_WELCOMEPAGE_TITLE "$WelcomeTitle"
!define MUI_WELCOMEPAGE_TEXT "$WelcomeText"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeShow
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_SHOW InstallShow
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_TITLE "$(DONE_TITLE)"
!define MUI_FINISHPAGE_TEXT "$(DONE_TEXT)"
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "$(START_NOW)"
!define MUI_FINISHPAGE_RUN_FUNCTION StartApp
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(START_WITH_WINDOWS)"
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION NoOp
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE FinishLeave
!define MUI_FINISHPAGE_NOREBOOTSUPPORT
!insertmacro MUI_PAGE_FINISH

!define MUI_WELCOMEPAGE_TITLE "$(UN_TITLE)"
!define MUI_WELCOMEPAGE_TEXT "$(UN_TEXT)"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW un.WelcomeShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE un.WelcomeLeave
!insertmacro MUI_UNPAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_SHOW un.InstallShow
!insertmacro MUI_UNPAGE_INSTFILES

; One file per language, with every text in it; the setup picks the one Windows
; is in, or the first. How to add one: CONTRIBUTING.md.
!include /CHARSET=UTF8 "lang\en.nsh"
!include /CHARSET=UTF8 "lang\fr.nsh"
!include /CHARSET=UTF8 "lang\de.nsh"
!include /CHARSET=UTF8 "lang\es.nsh"
!include /CHARSET=UTF8 "lang\pt-br.nsh"
!include /CHARSET=UTF8 "lang\pl.nsh"
!include /CHARSET=UTF8 "lang\zh-hans.nsh"

Function .onInit
  StrCpy $WelcomeTitle "$(NEW_TITLE)"
  StrCpy $WelcomeText "$(NEW_TEXT)"
  ReadRegStr $0 HKCU "${OLD_UNINST_KEY}" "DisplayVersion"
  ${If} $0 != ""
    StrCpy $WelcomeTitle "$(RENAMED_TITLE)"
    StrCpy $WelcomeText "$(RENAMED_TEXT)"
  ${EndIf}
FunctionEnd

; ---------------------------------------------------------------- dark mode

; The setup follows Windows' light or dark apps, like Voltray. The wizard is
; light by itself; in dark mode each page is recoloured as it shows.
!define DARK_PAGE "1F1F1F"
!define DARK_BAR "2B2B2B"
!define DARK_TEXT "F2F2F2"
!define DARK_SUB "BDBDBD"

!macro DarkMode UN
Function ${UN}GuiInit
  StrCpy $Dark 0
  ; Before Windows 10 1903 there are no dark buttons to ask for.
  ReadRegStr $0 HKLM "Software\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
  ClearErrors
  ReadRegDWORD $1 HKCU "Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" "AppsUseLightTheme"
  ${If} ${Errors}
  ${OrIf} $1 != 0
  ${OrIf} $0 < 18362
    Return
  ${EndIf}
  StrCpy $Dark 1
  ; SetPreferredAppMode(ForceDark), then the title bar.
  System::Call 'uxtheme::#135(i 2)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
  SetCtlColors $HWNDPARENT "${DARK_TEXT}" "${DARK_BAR}"
  SetCtlColors $mui.Header.Text "${DARK_TEXT}" "${DARK_PAGE}"
  SetCtlColors $mui.Header.SubText "${DARK_SUB}" "${DARK_PAGE}"
  SetCtlColors $mui.Header.Background "" "${DARK_PAGE}"
  SetCtlColors $mui.Header.Image "" "${DARK_PAGE}"
  SetCtlColors $mui.Branding.Background "" "${DARK_BAR}"
  SetCtlColors $mui.Branding.Text "${DARK_SUB}" "${DARK_BAR}"
  !insertmacro DarkControl $mui.Button.Next
  !insertmacro DarkControl $mui.Button.Cancel
  !insertmacro DarkControl $mui.Button.Back
FunctionEnd

; The lines between the parts of the window are white: the colours tell the
; parts apart. The wizard shows them again on every page.
Function ${UN}HideLines
  ShowWindow $mui.Line.Standard ${SW_HIDE}
  ShowWindow $mui.Line.FullWindow ${SW_HIDE}
  GetDlgItem $0 $HWNDPARENT 1036
  ShowWindow $0 ${SW_HIDE}
FunctionEnd

Function ${UN}InstallShow
  ${If} $Dark == 1
    Call ${UN}HideLines
    SetCtlColors $mui.InstFilesPage "${DARK_TEXT}" "${DARK_BAR}"
    SetCtlColors $mui.InstFilesPage.Text "${DARK_TEXT}" "${DARK_BAR}"
    ; A flat bar in Voltray's yellow: Windows' own has a light background.
    System::Call 'uxtheme::SetWindowTheme(p $mui.InstFilesPage.ProgressBar, w " ", w " ")'
    System::Call 'user32::GetWindowLong(p $mui.InstFilesPage.ProgressBar, i -20) i.r0'
    IntOp $0 $0 & 0xFFFDFDFF
    System::Call 'user32::SetWindowLong(p $mui.InstFilesPage.ProgressBar, i -20, i r0)'
    System::Call 'user32::SetWindowPos(p $mui.InstFilesPage.ProgressBar, p 0, i 0, i 0, i 0, i 0, i 0x37)'
    SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETBARCOLOR} 0 0x1AD9FF
    SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETBKCOLOR} 0 0x4A4A4A
  ${EndIf}
FunctionEnd

; A click on a box's words ticks the box.
Function ${UN}WordsClick
  Pop $0
  nsDialogs::GetUserData $0
  Pop $0
  SendMessage $0 ${BM_CLICK} 0 0
FunctionEnd
!macroend

!macro DarkControl HWND
  System::Call 'uxtheme::#133(p ${HWND}, i 1)' ; AllowDarkModeForWindow
  System::Call 'uxtheme::SetWindowTheme(p ${HWND}, w "DarkMode_Explorer", p 0)'
  SetCtlColors ${HWND} "${DARK_TEXT}" "${DARK_BAR}"
!macroend

; Windows always draws a box's own words in black. In dark mode the box keeps
; them (for screen readers) but is only as wide as its square, and a label
; beside it shows them.
!macro DarkCheckbox UN PAGE HWND TEXT
  !insertmacro DarkControl ${HWND}
  SetCtlColors ${HWND} "${DARK_TEXT}" "${DARK_PAGE}"
  System::Call '*(i, i, i, i) p.r9'
  System::Call 'user32::GetWindowRect(p ${HWND}, p r9)'
  System::Call 'user32::MapWindowPoints(p 0, p ${PAGE}, p r9, i 2)'
  System::Call '*$9(i.r1, i.r2, i.r3, i.r4)'
  System::Free $9
  IntOp $3 $3 - $1 ; width
  IntOp $4 $4 - $2 ; height
  IntOp $6 $4 * 3
  IntOp $6 $6 / 4 ; the square, before the first letter
  System::Call 'user32::SetWindowPos(p ${HWND}, p 0, i 0, i 0, i r6, i r4, i 0x16)'
  IntOp $1 $1 + $4
  IntOp $1 $1 + 2
  IntOp $3 $3 - $4
  IntOp $3 $3 - 2
  ${NSD_CreateLabel} $1 $2 $3 $4 "${TEXT}"
  Pop $5
  SetCtlColors $5 "${DARK_TEXT}" "${DARK_PAGE}"
  nsDialogs::SetUserData $5 ${HWND}
  ${NSD_OnClick} $5 ${UN}WordsClick
!macroend

!insertmacro DarkMode ""
!insertmacro DarkMode "un."

; ---------------------------------------------------------------- pages

!macro WelcomeColors UN
  ${If} $Dark == 1
    Call ${UN}HideLines
    SetCtlColors $mui.WelcomePage "" "${DARK_PAGE}"
    SetCtlColors $mui.WelcomePage.Title "${DARK_TEXT}" "${DARK_PAGE}"
    SetCtlColors $mui.WelcomePage.Text "${DARK_TEXT}" "${DARK_PAGE}"
  ${EndIf}
!macroend

; The welcome page's button says what it does: the next page installs.
Function WelcomeShow
  !insertmacro WelcomeColors ""
  SendMessage $mui.Button.Next ${WM_SETTEXT} 0 "STR:$(INSTALL_BUTTON)"
FunctionEnd

Function un.WelcomeShow
  ${NSD_CreateCheckbox} 120u 110u 195u 10u "$(UN_FORGET)"
  Pop $ForgetBox
  SetCtlColors $ForgetBox "${MUI_TEXTCOLOR}" "${MUI_BGCOLOR}"
  ; The page's text would cover the box: make it end above.
  System::Call '*(i 0, i 0, i 195, i 60) p.r9'
  System::Call 'user32::MapDialogRect(p $mui.WelcomePage, p r9)'
  System::Call '*$9(i, i, i.r1, i.r2)'
  System::Free $9
  System::Call 'user32::SetWindowPos(p $mui.WelcomePage.Text, p 0, i 0, i 0, i r1, i r2, i 0x16)'
  !insertmacro WelcomeColors "un."
  ${If} $Dark == 1
    !insertmacro DarkCheckbox "un." $mui.WelcomePage $ForgetBox "$(UN_FORGET)"
  ${EndIf}
  SendMessage $mui.Button.Next ${WM_SETTEXT} 0 "STR:$(UNINSTALL_BUTTON)"
FunctionEnd

Function un.WelcomeLeave
  ${NSD_GetState} $ForgetBox $Forget
FunctionEnd

; ---------------------------------------------------------------- helpers

; Close every running copy (each one closes on WM_CLOSE), waiting up to 10 s.
!macro CloseApp CLASS
  StrCpy $R1 0
  ${Do}
    FindWindow $R0 "${CLASS}"
    ${If} $R0 == 0
      ${Break}
    ${EndIf}
    SendMessage $R0 ${WM_CLOSE} 0 0 /TIMEOUT=2000
    Sleep 250
    IntOp $R1 $R1 + 1
  ${LoopUntil} $R1 >= 40
  Sleep 300
!macroend

Function NoOp
FunctionEnd

; Is "Start with Windows" on for this name? $0: 1 on, 0 off (or switched off in
; Settings > Apps > Startup), empty if it never had one.
!macro ReadAutostart NAME SETTINGS
  StrCpy $0 ""
  ReadRegDWORD $1 HKCU "${SETTINGS}" "AutostartDefaultApplied"
  ${If} $1 != ""
    StrCpy $0 0
  ${EndIf}
  ReadRegStr $1 HKCU "${RUN_KEY}" "${NAME}"
  ${If} $1 != ""
    StrCpy $0 1
    ; 12 bytes; an odd first byte means "switched off".
    System::Call '*(&i12 0) p.r1'
    System::Call 'advapi32::RegGetValueW(p -2147483647, w "${APPROVED_KEY}", w "${NAME}", i 0x8, p 0, p r1, *i 12) i.r2'
    ${If} $2 == 0
      System::Call '*$1(&i1 .r3)'
      IntOp $3 $3 & 1
      ${If} $3 == 1
        StrCpy $0 0
      ${EndIf}
    ${EndIf}
    System::Free $1
  ${EndIf}
!macroend

; An installed Battery Tray goes: its program files, its Start menu shortcut,
; its place in Settings > Apps, its "Start with Windows" entry. Its settings
; and history stay for Voltray, which brings them along at its first start.
; A copy that was never installed is left where the user put it.
Function TakeOverFromBatteryTray
  !insertmacro ReadAutostart "BatteryTray" "${OLD_SETTINGS_KEY}"
  StrCpy $OldAutostart $0
  !insertmacro ReadAutostart "Voltray" "${SETTINGS_KEY}"
  ${If} $0 == ""
  ${AndIf} $OldAutostart != ""
    StrCpy $0 $OldAutostart
    Call ApplyAutostart
  ${EndIf}
  DeleteRegValue HKCU "${RUN_KEY}" "BatteryTray"
  DeleteRegValue HKCU "${APPROVED_KEY}" "BatteryTray"

  ReadRegStr $0 HKCU "${OLD_UNINST_KEY}" "InstallLocation"
  ${If} $0 != ""
    Delete "$0\battery-tray.exe"
    Delete "$0\uninstall.exe"
    RMDir "$0"
    Delete "$SMPROGRAMS\${OLD_APP}.lnk"
    DeleteRegKey HKCU "${OLD_UNINST_KEY}"
  ${EndIf}
FunctionEnd

Function StartApp
  Exec '"$INSTDIR\voltray.exe"'
FunctionEnd

; "Start with Windows" starts as it was on this PC (Battery Tray's choice came
; along during the install), else ticked.
Function FinishShow
  !insertmacro ReadAutostart "Voltray" "${SETTINGS_KEY}"
  ${If} $0 != 0
    SendMessage $mui.FinishPage.ShowReadme ${BM_SETCHECK} ${BST_CHECKED} 0
  ${EndIf}
  ${If} $Dark == 1
    Call HideLines
    SetCtlColors $mui.FinishPage "" "${DARK_PAGE}"
    SetCtlColors $mui.FinishPage.Title "${DARK_TEXT}" "${DARK_PAGE}"
    SetCtlColors $mui.FinishPage.Text "${DARK_TEXT}" "${DARK_PAGE}"
    !insertmacro DarkCheckbox "" $mui.FinishPage $mui.FinishPage.Run "$(START_NOW)"
    !insertmacro DarkCheckbox "" $mui.FinishPage $mui.FinishPage.ShowReadme "$(START_WITH_WINDOWS)"
  ${EndIf}
FunctionEnd

Function FinishLeave
  ${NSD_GetState} $mui.FinishPage.ShowReadme $0
  Call ApplyAutostart
FunctionEnd

; Silent installs (from VoltraySetup.exe, or an update from the app) have
; no last page: the choice comes as /AUTOSTART=1 or /AUTOSTART=0. Without it,
; nothing changes. /START (an update from the app): start the new version.
Function .onInstSuccess
  ${IfNot} ${Silent}
    Return
  ${EndIf}
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/AUTOSTART=" $2
  ${IfNot} ${Errors}
    StrCpy $0 0
    ${If} $2 == "1"
      StrCpy $0 ${BST_CHECKED}
    ${EndIf}
    Call ApplyAutostart
  ${EndIf}
  ClearErrors
  ${GetOptions} $1 "/START" $2
  ${IfNot} ${Errors}
    Call StartApp
  ${EndIf}
FunctionEnd

; Apply the choice ($0) the way the app's own menu does, so the two always agree.
Function ApplyAutostart
  DeleteRegValue HKCU "${APPROVED_KEY}" "Voltray"
  ${If} $0 == ${BST_CHECKED}
    WriteRegStr HKCU "${RUN_KEY}" "Voltray" '"$INSTDIR\voltray.exe"'
  ${Else}
    DeleteRegValue HKCU "${RUN_KEY}" "Voltray"
  ${EndIf}
  ; The app switches "Start with Windows" on at its first run; the choice is made now.
  WriteRegDWORD HKCU "${SETTINGS_KEY}" "AutostartDefaultApplied" 1
FunctionEnd

; ---------------------------------------------------------------- install

Section "Install"
  SetShellVarContext current
  !insertmacro CloseApp "BatteryTrayWindow"
  !insertmacro CloseApp "VoltrayWindow"
  SetOutPath "$INSTDIR"
  SetOverwrite on
  ClearErrors
  File "/oname=voltray.exe" "${EXE}"
  ${While} ${Errors}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(STILL_RUNNING)" IDRETRY retry
    Abort
    retry:
    !insertmacro CloseApp "VoltrayWindow"
    ClearErrors
    File "/oname=voltray.exe" "${EXE}"
  ${EndWhile}

  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\voltray.exe" "" "$INSTDIR\voltray.exe" 0 SW_SHOWNORMAL "" "${APP}"

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" '"$INSTDIR\voltray.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "https://github.com/Octaz08/voltray"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" 2300
  Call TakeOverFromBatteryTray
SectionEnd

; ---------------------------------------------------------------- uninstall

Section "Uninstall"
  SetShellVarContext current
  !insertmacro CloseApp "VoltrayWindow"
  Delete "$INSTDIR\voltray.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"

  DeleteRegValue HKCU "${RUN_KEY}" "Voltray"
  DeleteRegValue HKCU "${APPROVED_KEY}" "Voltray"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\Voltray.App"
  ; The "Update now" link (registered while updates are on) and downloaded setups.
  DeleteRegKey HKCU "Software\Classes\voltray"
  RMDir /r "$LOCALAPPDATA\Voltray\update"
  DeleteRegKey HKCU "${UNINST_KEY}"

  ; Settings and the history stay unless the box was ticked (silent: kept).
  ${If} $Forget == ${BST_CHECKED}
    DeleteRegKey HKCU "${SETTINGS_KEY}"
    RMDir /r "$LOCALAPPDATA\Voltray"
  ${EndIf}
SectionEnd
