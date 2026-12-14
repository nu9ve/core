; The smallest installer that uses every macro of nu9ve-installer-kit.nsh. It installs
; nothing: it is the compile check of the kit and a starting point for an app's script.
;
;   makensis windows\installer\nu9ve-installer-kit-example.nsi
;   nu9ve-installer-kit-example.exe /DEMO
;
; Keep this file ASCII, like the kit.

Unicode true
Name "nu9ve installer kit example"
OutFile "nu9ve-installer-kit-example.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\nu9ve-installer-kit-example"

; The app's palette: each color as RRGGBB and as its COLORREF (0x00BBGGRR).
!define NU9VE_CHROME "171010"
!define NU9VE_CHROME_REF 0x00101017
!define NU9VE_SHEET "211918"
!define NU9VE_TEXT "F6F0EC"
!define NU9VE_TEXT_REF 0x00ECF0F6
!define NU9VE_TEXT_2 "C8C3C1"
!define NU9VE_TEXT_2_REF 0x00C1C3C8
!define NU9VE_ACCENT_REF 0x005461D6
; With a display font: !define NU9VE_DISPLAY_FONT "Face Name" and NU9VE_DISPLAY_FONT_FILE "path\to\font.ttf".

!include MUI2.nsh
!include "Win\RestartManager.nsh"
!include "${__FILEDIR__}\nu9ve-installer-kit.nsh"

!define MUI_CUSTOMFUNCTION_GUIINIT ExampleGuiInit
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ExampleDirectoryShow
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ExampleProgressShow
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  !insertmacro NU9VE_READ_MODES
  !insertmacro NU9VE_DETECT_HIGH_CONTRAST
FunctionEnd

Function ExampleGuiInit
  !insertmacro NU9VE_LOAD_FONTS
  !insertmacro NU9VE_OUTER_DIALOG
FunctionEnd

Function ExampleDirectoryShow
  !insertmacro NU9VE_INNER_PAGE
  !insertmacro NU9VE_INNER_TEXT 1001 "${NU9VE_TEXT_2}"
  !insertmacro NU9VE_CLASSIC $R8
FunctionEnd

Function ExampleProgressShow
  !insertmacro NU9VE_STYLE_PROGRESS_PAGE
FunctionEnd

Section "Example"
  !insertmacro NU9VE_REQUIRE_APP_CLOSED "$INSTDIR\example.exe" "Close the example app, then try again."
  ${If} $Nu9veDemo = 1
    !insertmacro NU9VE_DEMO_PROGRESS "Demo: nothing is written."
  ${Else}
    DetailPrint "The example installs nothing."
  ${EndIf}
  !insertmacro NU9VE_FULL_PAGE_BEGIN
  !insertmacro NU9VE_FULL_PAGE_END
SectionEnd
