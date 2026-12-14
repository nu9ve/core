; nu9ve installer kit for NSIS 3 with Modern UI 2.
;
; App-agnostic: no product name, text, color or page lives here. The app passes its
; palette and display font as defines, and the kit gives its installer the theme
; (header and pages in those colors, dark window chrome, the display font) and three
; behaviours the suite asks of every installer:
;   - high contrast: Windows' own colors win over the theme;
;   - an open app is never ended, the user closes it;
;   - /DEMO walks every page and writes nothing.
;
; It holds only defines, variables and macros, so it can go wherever an app's script
; includes headers (a template's hook slot included). The app inserts the macros once
; its pages and languages exist. How to include it: README.md next to this file.
;
; Keep this file ASCII: makensis reads an included file without a byte-order mark in
; the system code page.

!ifndef NU9VE_INSTALLER_KIT
!define NU9VE_INSTALLER_KIT

; The palette may come as a file of defines, written by the app (or generated from its theme).
!ifdef NU9VE_PALETTE
  !include "${NU9VE_PALETTE}"
!endif

; Each color as "RRGGBB" for SetCtlColors and as its COLORREF (0x00BBGGRR) for messages and DWM.
!macro _NU9VE_REQUIRE NAME
  !ifndef ${NAME}
    !error "nu9ve-installer-kit: define ${NAME} before including the kit (see README.md)."
  !endif
!macroend
!insertmacro _NU9VE_REQUIRE NU9VE_CHROME
!insertmacro _NU9VE_REQUIRE NU9VE_CHROME_REF
!insertmacro _NU9VE_REQUIRE NU9VE_SHEET
!insertmacro _NU9VE_REQUIRE NU9VE_TEXT
!insertmacro _NU9VE_REQUIRE NU9VE_TEXT_REF
!insertmacro _NU9VE_REQUIRE NU9VE_TEXT_2
!insertmacro _NU9VE_REQUIRE NU9VE_TEXT_2_REF
!insertmacro _NU9VE_REQUIRE NU9VE_ACCENT_REF
!ifdef NU9VE_DISPLAY_FONT
  !insertmacro _NU9VE_REQUIRE NU9VE_DISPLAY_FONT_FILE
  ; The extension the font is extracted with; AddFontResourceEx reads ttf, otf and ttc.
  !define /ifndef NU9VE_DISPLAY_FONT_EXT "ttf"
!endif

; Stock NSIS headers, each guarded against a second include.
!include LogicLib.nsh
!include FileFunc.nsh
!include WinMessages.nsh

; Header and standard pages take the theme from Modern UI itself.
!define /ifndef MUI_BGCOLOR "${NU9VE_CHROME}"
!define /ifndef MUI_TEXTCOLOR "${NU9VE_TEXT}"

!define /ifndef PBM_SETBARCOLOR 0x0409
!define /ifndef PBM_SETBKCOLOR 0x2001
!define /ifndef PBM_SETRANGE32 0x0406
!define /ifndef PBM_SETPOS 0x0402
!define /ifndef LVM_SETBKCOLOR 0x1001
!define /ifndef LVM_SETTEXTCOLOR 0x1024
!define /ifndef LVM_SETTEXTBKCOLOR 0x1026

Var Nu9veHighContrast
Var Nu9veDemo
Var Nu9veFontMark
Var Nu9veFontDisplay
Var Nu9veFontLabel

; ---- Modes ------------------------------------------------------------------

; Reads the command line. /DEMO shows every page and writes nothing to the system:
; the app's sections check $Nu9veDemo before writing.
!macro NU9VE_READ_MODES
  StrCpy $Nu9veDemo 0
  ClearErrors
  ${GetOptions} $CMDLINE "/DEMO" $R0
  ${IfNot} ${Errors}
    StrCpy $Nu9veDemo 1
  ${EndIf}
  ClearErrors
!macroend

; SPI_GETHIGHCONTRAST. The installer is a 32-bit process, so HIGHCONTRAST is 12 bytes.
!macro NU9VE_DETECT_HIGH_CONTRAST
  StrCpy $Nu9veHighContrast 0
  System::Call '*(i 12, i 0, p 0) p .r0'
  ${If} $0 P<> 0
    System::Call 'user32::SystemParametersInfoW(i 0x42, i 12, p r0, i 0) i .r1'
    ${If} $1 <> 0
      System::Call '*$0(i, i .r1, p)'
      IntOp $Nu9veHighContrast $1 & 1
    ${EndIf}
    System::Free $0
  ${EndIf}
!macroend

; ---- Colors and themes ------------------------------------------------------

; Colors for one control or dialog. Text and background are always set together, so a
; half-applied theme cannot leave unreadable text; in high contrast both are the system's.
!macro NU9VE_COLOR HWND FG BG
  ${If} $Nu9veHighContrast = 1
    SetCtlColors ${HWND} SYSCLR:8 SYSCLR:5
  ${Else}
    SetCtlColors ${HWND} "${FG}" "${BG}"
  ${EndIf}
!macroend

; A themed check box or radio button ignores its text color. Classic drawing honors it.
!macro NU9VE_CLASSIC HWND
  ${If} $Nu9veHighContrast <> 1
    System::Call 'uxtheme::SetWindowTheme(p s, w " ", w " ")' ${HWND}
  ${EndIf}
!macroend

; Windows' own dark push button. Older builds keep the light one, which still reads.
!macro NU9VE_DARK_BUTTON HWND
  ${If} $Nu9veHighContrast <> 1
    System::Call 'uxtheme::SetWindowTheme(p s, w "DarkMode_Explorer", p 0)' ${HWND}
  ${EndIf}
!macroend

; The display font ships inside the installer and is registered for this process only
; (FR_PRIVATE). Without NU9VE_DISPLAY_FONT the fonts are the dialog's own.
!macro NU9VE_LOAD_FONTS
  !ifdef NU9VE_DISPLAY_FONT
    InitPluginsDir
    File "/oname=$PLUGINSDIR\nu9ve-display.${NU9VE_DISPLAY_FONT_EXT}" "${NU9VE_DISPLAY_FONT_FILE}"
    System::Call 'gdi32::AddFontResourceExW(w "$PLUGINSDIR\nu9ve-display.${NU9VE_DISPLAY_FONT_EXT}", i 0x10, p 0) i .r0'
    CreateFont $Nu9veFontMark "${NU9VE_DISPLAY_FONT}" 34 400
    CreateFont $Nu9veFontDisplay "${NU9VE_DISPLAY_FONT}" 16 400
  !else
    CreateFont $Nu9veFontMark "$(^Font)" 24 700
    CreateFont $Nu9veFontDisplay "$(^Font)" 12 700
  !endif
  CreateFont $Nu9veFontLabel "$(^Font)" 7 700
!macroend

; Outer dialog: dark caption with the accent as the window border (Windows 11; older
; builds ignore the attributes), flat chrome without etched lines or branding text, and
; the display font in the header. Call from the GUIINIT function.
!macro NU9VE_OUTER_DIALOG
  ${If} $Nu9veHighContrast = 1
    SetCtlColors $mui.Header.Text SYSCLR:8 SYSCLR:5
    SetCtlColors $mui.Header.SubText SYSCLR:8 SYSCLR:5
    SetCtlColors $mui.Header.Background SYSCLR:8 SYSCLR:5
  ${Else}
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i ${NU9VE_CHROME_REF}, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 36, *i ${NU9VE_TEXT_REF}, i 4)'
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 34, *i ${NU9VE_ACCENT_REF}, i 4)'
    SetCtlColors $mui.Header.SubText "${NU9VE_TEXT_2}" "${NU9VE_CHROME}"
    SendMessage $mui.Header.Text ${WM_SETFONT} $Nu9veFontDisplay 0
  ${EndIf}
  !insertmacro NU9VE_COLOR $HWNDPARENT "${NU9VE_TEXT}" "${NU9VE_CHROME}"
  ShowWindow $mui.Line.Standard ${SW_HIDE}
  ShowWindow $mui.Line.FullWindow ${SW_HIDE}
  ShowWindow $mui.Branding.Background ${SW_HIDE}
  ShowWindow $mui.Branding.Text ${SW_HIDE}
  !insertmacro NU9VE_DARK_BUTTON $mui.Button.Next
  !insertmacro NU9VE_DARK_BUTTON $mui.Button.Cancel
  !insertmacro NU9VE_DARK_BUTTON $mui.Button.Back
!macroend

; A page that covers the header: hide what would show through it, and put it back after.
!macro NU9VE_FULL_PAGE_BEGIN
  LockWindow on
  ShowWindow $mui.Header.Text ${SW_HIDE}
  ShowWindow $mui.Header.SubText ${SW_HIDE}
  ShowWindow $mui.Header.Image ${SW_HIDE}
  LockWindow off
!macroend
!macro NU9VE_FULL_PAGE_END
  LockWindow on
  ShowWindow $mui.Header.Text ${SW_NORMAL}
  ShowWindow $mui.Header.SubText ${SW_NORMAL}
  ShowWindow $mui.Header.Image ${SW_NORMAL}
  LockWindow off
!macroend

; The sheet a standard page sits on, and its text. $R9 is the inner dialog afterwards.
!macro NU9VE_INNER_PAGE
  FindWindow $R9 "#32770" "" $HWNDPARENT
  !insertmacro NU9VE_COLOR $R9 "${NU9VE_TEXT}" "${NU9VE_SHEET}"
!macroend
!macro NU9VE_INNER_TEXT ID FG
  GetDlgItem $R8 $R9 ${ID}
  !insertmacro NU9VE_COLOR $R8 "${FG}" "${NU9VE_SHEET}"
!macroend

; Progress page: a classic block progress bar in the accent and a dark details list.
; Call from the page's SHOW function, where Modern UI has filled its handles.
!macro NU9VE_STYLE_PROGRESS_PAGE
  !insertmacro NU9VE_COLOR $mui.InstFilesPage "${NU9VE_TEXT}" "${NU9VE_SHEET}"
  !insertmacro NU9VE_COLOR $mui.InstFilesPage.Text "${NU9VE_TEXT_2}" "${NU9VE_SHEET}"
  !insertmacro NU9VE_DARK_BUTTON $mui.InstFilesPage.ShowLogButton
  ${If} $Nu9veHighContrast <> 1
    System::Call 'uxtheme::SetWindowTheme(p s, w " ", w " ")' $mui.InstFilesPage.ProgressBar
    SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETBKCOLOR} 0 ${NU9VE_CHROME_REF}
    SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETBARCOLOR} 0 ${NU9VE_ACCENT_REF}
    SendMessage $mui.InstFilesPage.Log ${LVM_SETBKCOLOR} 0 ${NU9VE_CHROME_REF}
    SendMessage $mui.InstFilesPage.Log ${LVM_SETTEXTBKCOLOR} 0 ${NU9VE_CHROME_REF}
    SendMessage $mui.InstFilesPage.Log ${LVM_SETTEXTCOLOR} 0 ${NU9VE_TEXT_2_REF}
  ${EndIf}
!macroend

; ---- Behaviour --------------------------------------------------------------

; Stops while EXE is open and never ends it: the app may be playing. With a window the
; user closes the app and retries; silent runs print MESSAGE and abort (exit code 2), and
; so does a passive run when the app names its passive flag in NU9VE_PASSIVE_VAR (for
; example !define NU9VE_PASSIVE_VAR "$PassiveMode"). In a page callback Abort keeps the
; page; in a section it ends the run. Needs the stock Win\RestartManager.nsh.
!macro NU9VE_REQUIRE_APP_CLOSED EXE MESSAGE
  !ifmacrondef RestartManager_StartSession
    !error "nu9ve-installer-kit: NU9VE_REQUIRE_APP_CLOSED needs !include Win\RestartManager.nsh."
  !endif
  !define Nu9veCheck ${__COUNTER__}
  nu9ve_check_${Nu9veCheck}:
  StrCpy $R1 0
  !insertmacro RestartManager_StartSession $R0
  ${If} $R0 != ""
    !insertmacro RestartManager_RegisterFile $R0 "${EXE}"
    ${If} $0 = 0
      System::Call 'RSTRTMGR::RmGetList(p R0, *i .r1, *i .r2, p 0, *i .r3) i .r0'
      ; ERROR_MORE_DATA: at least one process holds the file
      ${If} $0 = 234
        StrCpy $R1 1
      ${EndIf}
    ${EndIf}
    !insertmacro RestartManager_EndSession $R0
  ${EndIf}
  ${If} $R1 = 1
    ${If} ${Silent}
      System::Call 'kernel32::AttachConsole(i -1) i .r0'
      ${If} $0 <> 0
        System::Call 'kernel32::GetStdHandle(i -11) p .r0'
        FileWrite $0 "${MESSAGE}$\n"
      ${EndIf}
      Abort "${MESSAGE}"
    ${EndIf}
    !ifdef NU9VE_PASSIVE_VAR
      ${If} ${NU9VE_PASSIVE_VAR} = 1
        Abort "${MESSAGE}"
      ${EndIf}
    !endif
    MessageBox MB_RETRYCANCEL|MB_ICONINFORMATION "${MESSAGE}" IDRETRY nu9ve_check_${Nu9veCheck}
    Abort "${MESSAGE}"
  ${EndIf}
  !undef Nu9veCheck
!macroend

; /DEMO: the progress page moves like a real run while nothing is written.
; A silent run has no progress page, and must not go looking for one.
!macro NU9VE_DEMO_PROGRESS TEXT
  ${IfNot} ${Silent}
  ${AndIf} $mui.InstFilesPage.ProgressBar P<> 0
    SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETRANGE32} 0 30
    ${ForEach} $R7 1 30 + 1
      SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETPOS} $R7 0
      DetailPrint "${TEXT}"
      Sleep 60
    ${Next}
  ${EndIf}
!macroend

!endif
