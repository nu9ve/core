# Tema de instalador NSIS

`nu9ve-installer-kit.nsh` le da a un instalador de NSIS 3 con Modern UI 2 el tema de la app y tres conductas que la suite pide a todo instalador ([Windows §9](../../contracts/windows-app-v1.md#instalador-con-identidad)):

- **Alto contraste:** si Windows lo tiene activo, sus colores ganan sobre el tema.
- **La app abierta no se cierra a la fuerza:** el instalador se detiene, la persona la cierra y reintenta. Sin ventana (`/S`, o pasivo si la app lo dice), escribe el mensaje y sale con código 2.
- **`/DEMO`:** recorre todas las páginas y no escribe nada en el sistema.

No trae nombre, textos, colores, páginas ni imágenes de ninguna app: la app pasa todo eso como defines. Sólo tiene defines, variables y macros, así que se incluye donde la app incluye sus encabezados, también en la ranura de hooks de una plantilla (`installerHooks` de Tauri).

| Archivo | Qué es |
| --- | --- |
| `nu9ve-installer-kit.nsh` | El tema y las conductas |
| `nu9ve-installer-kit-example.nsi` | El instalador más chico que usa cada macro. No instala nada: es la prueba de compilación y un punto de partida |

## En una app

La app declara en `vendor/nu9ve-core.paths`:

```text
windows/installer
```

y, antes de incluir el kit, define su paleta. Cada color va dos veces: `RRGGBB` para `SetCtlColors` y su COLORREF (`0x00BBGGRR`) para mensajes y DWM.

```nsis
!define NU9VE_CHROME "171010"          ; ventana y cabecera
!define NU9VE_CHROME_REF 0x00101017
!define NU9VE_SHEET "211918"           ; la hoja de cada página
!define NU9VE_TEXT "F6F0EC"
!define NU9VE_TEXT_REF 0x00ECF0F6
!define NU9VE_TEXT_2 "C8C3C1"          ; texto secundario
!define NU9VE_TEXT_2_REF 0x00C1C3C8
!define NU9VE_ACCENT_REF 0x005461D6    ; borde de la ventana y barra de progreso

!include MUI2.nsh
!include "Win\RestartManager.nsh"      ; sólo si usa NU9VE_REQUIRE_APP_CLOSED
!include "vendor\nu9ve-core\windows\installer\nu9ve-installer-kit.nsh"
```

En lugar de los defines sueltos, `!define NU9VE_PALETTE "ruta\palette.nsh"` incluye un archivo con ellos, por ejemplo uno que la app genera desde su tema. Si falta uno obligatorio, `makensis` se detiene y dice cuál.

| Define | Obligatorio | Qué es |
| --- | --- | --- |
| `NU9VE_CHROME`, `NU9VE_SHEET`, `NU9VE_TEXT`, `NU9VE_TEXT_2` | Sí | Colores `RRGGBB` |
| `NU9VE_CHROME_REF`, `NU9VE_TEXT_REF`, `NU9VE_TEXT_2_REF`, `NU9VE_ACCENT_REF` | Sí | Los mismos como COLORREF |
| `NU9VE_PALETTE` | No | Archivo de defines que el kit incluye primero |
| `NU9VE_DISPLAY_FONT` | No | Nombre de la tipografía de la cabecera. Sin él, la del diálogo |
| `NU9VE_DISPLAY_FONT_FILE` | Con la anterior | Ruta del archivo de la tipografía, que va dentro del instalador y se registra sólo para ese proceso |
| `NU9VE_DISPLAY_FONT_EXT` | No | Extensión con la que se extrae (`ttf` por omisión; `otf`, `ttc`) |
| `NU9VE_PASSIVE_VAR` | No | La variable del modo pasivo de la plantilla (`"$PassiveMode"` en la de Tauri): pasivo y app abierta también sale sin preguntar |
| `MUI_BGCOLOR`, `MUI_TEXTCOLOR` | No | Si la app no los define, el kit los toma de la paleta |

El nombre, el ícono (`MUI_ICON`), la cabecera y la barra lateral (`MUI_HEADERIMAGE_BITMAP`, `MUI_WELCOMEFINISHPAGE_BITMAP`), los textos y los idiomas son de la app, con las defines de Modern UI de siempre.

## Macros

| Macro | Dónde | Qué hace |
| --- | --- | --- |
| `NU9VE_READ_MODES` | `.onInit` | Lee `/DEMO` en `$Nu9veDemo` (1 o 0). Las secciones de la app no escriben con `$Nu9veDemo = 1` |
| `NU9VE_DETECT_HIGH_CONTRAST` | `.onInit` | `$Nu9veHighContrast` (1 o 0) |
| `NU9VE_LOAD_FONTS` | Función `GUIINIT` | `$Nu9veFontMark`, `$Nu9veFontDisplay`, `$Nu9veFontLabel` para `SendMessage … WM_SETFONT` |
| `NU9VE_OUTER_DIALOG` | Función `GUIINIT`, después de las fuentes | Título oscuro con el acento como borde (Windows 11), sin líneas ni texto de marca, botones oscuros, la tipografía en la cabecera |
| `NU9VE_INNER_PAGE` | `SHOW` de una página | Pinta la hoja; deja su diálogo en `$R9` |
| `NU9VE_INNER_TEXT ID FG` | Después de la anterior | Pinta el control `ID` de `$R9`; lo deja en `$R8` |
| `NU9VE_COLOR HWND FG BG` | Donde sea | Texto y fondo juntos; en alto contraste, los del sistema |
| `NU9VE_CLASSIC HWND` | Casillas y botones de opción | Dibujo clásico, que sí respeta el color del texto |
| `NU9VE_DARK_BUTTON HWND` | Botones | El botón oscuro de Windows |
| `NU9VE_FULL_PAGE_BEGIN`, `NU9VE_FULL_PAGE_END` | Página que tapa la cabecera | Esconde la cabecera y la devuelve |
| `NU9VE_STYLE_PROGRESS_PAGE` | `SHOW` de `MUI_PAGE_INSTFILES` | Barra de bloques en el acento y lista de detalles oscura |
| `NU9VE_REQUIRE_APP_CLOSED EXE MESSAGE` | Callback de página o sección | Con Restart Manager, sin terminar ningún proceso. Necesita `Win\RestartManager.nsh` |
| `NU9VE_DEMO_PROGRESS TEXT` | Sección, con `$Nu9veDemo = 1` | La barra avanza como en una instalación real |

## Probar

```powershell
makensis windows\installer\nu9ve-installer-kit-example.nsi
.\windows\installer\nu9ve-installer-kit-example.exe /DEMO
```

`makensis` también corre en macOS y Linux (`brew install nsis`) y compila el ejemplo, pero el instalador sólo se ve y se prueba en Windows: alto contraste, el borde de Windows 11, la app abierta y `/S`.

El kit sólo usa los encabezados de NSIS (`LogicLib`, `FileFunc`, `WinMessages`, `Win\RestartManager`) y las llamadas `System::Call` a Windows. No copia código de terceros.

El archivo va en ASCII: `makensis` lee un archivo incluido sin BOM en la página de códigos del sistema.
