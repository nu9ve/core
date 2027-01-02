# Windows

La base de Windows de la suite ([windows-app-v1](../contracts/windows-app-v1.md)), en C# con .NET 10 y Windows App SDK 1.8. Nació en nüün (`n-creator-utils/native/windows`) y se mudó aquí el 2026-11-16.

| Proyecto | Qué tiene | Depende de |
| --- | --- | --- |
| `Nu9ve.Core.Portable` | `net10.0`, sin APIs de Windows: lo referencia un proyecto que no es de Windows y se prueba en cualquier sistema. Tema sin UI: `ThemeColor`, `ThemeRoles` y `ThemeSurfaces` (la misma receta que `Nu9veTheme` en Swift), `ThemeSkin` con sus medidas y `Commons`, `ThemePreferences` (formato común), `SurfaceChrome` (también la cápsula de la navegación, `SurfaceKind.Navigation`/`NavigationItem`/`NavigationItemSelected`, y el aviso de cada rol, `SurfaceChrome.Banner` con `BannerRole`). `MarkRaster`, la marca de la barra reducida y teñida. Shell: reglas de atajos, canaleta y encaje de ventana, treemap, argumentos y formas de instalador, `LaunchArguments` y `SpanishCulture` (el [arranque](#arranque)), y `StageLanguage`, el idioma del instalador. `Format`: el par de `Nu9veFormat` (`ParamSpec`, `ParamDrag`, `NumberText`, `Timecode`, `Instant`), de [`nu9ve-controls-v1`](../contracts/nu9ve-controls-v1.md), con `ParamGesture` y `WheelTurn`, el manejo de un número sin interfaz, y `LevelScale`, `LevelHold` y `LevelMeterLook`, lo que decide un medidor de nivel. `Theme/AppearanceOptions`: qué muestra Ajustes → Apariencia (`AppearanceOptions`, `AppearanceSkin`, `ColorDraft`), como en `Nu9veTheme`. `Profiles` (`Nu9ve.Profiles`): `ProfileMenuState` y `ProfileChoice`, lo que muestra el selector de perfil. `Engine/EngineEnvelope` y `Engine/EngineError`: el sobre v1 comprobado (`TryParse`, y `Unwrap` con el id esperado), `EngineId` con los enteros tal como se escribieron, y `EngineException` con `Code`, `Retryable`, `RetryAfterSeconds`, `Reason` y el `error` entero, más los códigos de la [§7](../contracts/nu9ve-engine-v1.md#7-códigos-de-error) en `EngineErrorCodes`. `Engine/EngineFrame`: el marco de 4 bytes sobre cualquier `Stream` ([motor §1](../contracts/nu9ve-engine-v1.md)), con tope de 1 MiB, plazo de respuesta, la petición compacta de la §2 (`BuildRequest`, `NewId`), `CallOverAsync` y `engine_busy` con espera creciente (`RetryingBusyAsync`): sirve igual al pipe, al stdio de un motor hijo o a un socket Unix. `Engine/EngineRegistryRecord`: el registro de [`nu9ve-registry-v1`](../contracts/nu9ve-registry-v1.md) leído como en `nu9ve-ipc`. `Commands/CommandCatalogRules`: las reglas del catálogo de [`nu9ve-commands-v1`](../contracts/nu9ve-commands-v1.md) (§1 y §2, con los códigos y el orden de la referencia, en `CommandProblems`) y sus caras (§4, `Faces`), como `Nu9veCommands` en Swift. `Workspace` (`Nu9ve.Workspace`): el mosaico de paneles de [`nu9ve-workspace-v1`](../contracts/nu9ve-workspace-v1.md) como funciones puras (`MosaicNode`, `PanelLayout` con lectura, reparación y escritura que conserva lo desconocido, el layout genérico `IMosaicLayout` para paneles propios con las mismas ediciones en `MosaicLayouts`, geometría, ocultos y plegado, `WorkspaceCommands`, `PanelKind`, `MosaicSplitRoom`, `MosaicChrome`), como `Nu9veWorkspace` en Swift. `Json/CanonicalJson`: el JSON canónico de [`nu9ve-json-v1`](../contracts/nu9ve-json-v1.md). `Commands` también da las teclas del catálogo en Windows (`WindowsKeys`, que escribe los signos [como están impresos](#teclas-como-están-impresas), `CommandKeys` con choques y cambios, `CommandSearch` de la paleta), `ActionProgress` (`Nu9ve.ActionProgress`) el progreso de una acción larga de [`nu9ve-action-v1`](../contracts/nu9ve-action-v1.md) (`ActionRecord`, `ActionWatch`, `ActionMonitor`, `ActionTexts`) y `Sound` (`Nu9ve.Sound`) las reglas de [`nu9ve-sound-v1`](../contracts/nu9ve-sound-v1.md) (`SoundDecision`, `SoundSettings`, `InterfaceSounds`, `SoundThrottle`, y `AppSounds`, los [sonidos de una app](#sonidos-de-la-interfaz)) ([guía](../docs/commands-sound-progress-windows.md)). `Updates` (`Nu9ve.Updates`): las [versiones nuevas](../contracts/nu9ve-updates-v1.md) de una app, como `Nu9veUpdates` en Swift (`UpdateFeed` lee la lista pública y `GitHubFeed`, las releases de un repo público ([abajo](#versiones-nuevas)); `UpdateChecker` decide cuándo preguntar y avisar y guarda el mismo archivo; la app pone el texto y su página de descargas). `Agent/` y `Account/`: la oferta del agente, el cliente de la cuenta y su estado ([abajo](#el-agente-y-la-cuenta)) | — |
| `Nu9ve.Core` | Lo que sólo existe en Windows, y re-exporta `Nu9ve.Core.Portable` (los mismos tipos y espacios de nombres que antes de partirlo). `Engine/EnginePipeClient`: el cliente del named pipe de un motor ([motor §1, §6.5 y §9](../contracts/nu9ve-engine-v1.md#9-seguridad-sólo-local-sólo-el-usuario)), un marco por conexión (`EngineFrame`), plazo de conexión, y antes de enviar la vida del registro y que el servidor sea el PID publicado y del usuario actual; `EnginePipeEndpoint` sale de un registro o del archivo `{pipe, pid}` de la raíz privada de la app. `Engine/OneShotWorker`: un trabajador de una vez dentro de un Job Object que lo mata al cerrarse, con su archivo de cancelación, plazo de gracia y `TerminateJobObject` ([motor §6.2](../contracts/nu9ve-engine-v1.md#62-progreso-y-cancelación)). `Agent/AgentLink` y `Agent/AgentProcess`: el enlace al agente y quien corre su binario ([abajo](#el-agente-y-la-cuenta)) | `Nu9ve.Core.Portable` |
| `Nu9ve.WinUI` | `ThemeService` (roles → pinceles compartidos, con los fondos de aviso `dangerSoft`, `warningSoft`, `infoSoft` y `successSoft`; alto contraste del sistema, Mica), `NuSurface` (con `CustomSpec` y la sombra dura de Macintosh)/`NuButton`/`NuToggle` (`Navigation` para una pestaña), `SkinCaption`, `WindowChrome` (esquinas DWM, botones del sistema teñidos), `Storage` por app, `AppEntry` ([arranque](#arranque)), constructores `UI.*`. Números y elecciones: `NuSlider`, `NuNumberField`, `NuSliderRow` y `NuSegments`; `NuLevelMeter`, un medidor en dBFS; `NuWrap`, una fila que sigue en la línea de abajo. Ajustes → Apariencia (`Nu9ve.WinUI.Appearance`): `NuAppearancePage` y `NuSkinCard`. Perfiles (`Nu9ve.WinUI.Profiles`): `NuProfileMenu`. Avisos y secciones (tema §8): `NuBanner`, `NuSectionHeader` y `NuEmptyState`. Barra de título (tema §8, windows-app-v1 §1 y §3): `NuNavigationTabs` y `PeriodWindowBar`. Espacios de trabajo (`Nu9ve.WinUI.Workspace`): `MosaicTreeView` (el árbol con sus divisores; la app pone cada panel por su id), `MosaicWorkspaceView` (sobre ella), `PanelRegistry`, `SidePane` y `MosaicStyle` ([guía](../docs/workspace-windows-next.md)). Atajos (`Nu9ve.WinUI.Commands`): `CommandAccelerators` y `NuShortcutsView`; sonido (`Nu9ve.WinUI.Sound`): `AppSoundsPlayer`, que pone a sonar los [sonidos de una app](#sonidos-de-la-interfaz), sobre `NuSoundPlayer` con AudioGraph; `SoundContextTracker`; progreso: `NuActionProgressBar`, `NuActionProgressRing` y `NuActionProgressView` ([guía](../docs/commands-sound-progress-windows.md)). Ver [Controles](#controles) | `Nu9ve.Core`, Windows App SDK |
| `Nu9ve.Drawing` | `DrawListCanvas`: pinta una lista de dibujo ([§Dibujos](#dibujos)). Aparte de `Nu9ve.WinUI` para que sólo cargue Win2D quien lo usa | `Nu9ve.Core.Portable`, Win2D |
| `Nu9ve.Stage` | La escena de un Setup: ventana con la forma del dibujo, arte por capas, música y páginas ([§Escena](#escena-de-un-setup-nu9vestage)). Aparte de `Nu9ve.WinUI` para que ninguna app cargue Win2D por ella: sólo la enlaza el ejecutable del Setup | `Nu9ve.WinUI`, Win2D |
| `installer/` | `nu9ve-installer-kit.nsh`: el tema de un instalador NSIS con Modern UI 2 (paleta y tipografía de la app por defines, alto contraste, la app abierta no se cierra a la fuerza, `/DEMO`), con un ejemplo que compila cada macro. [Cómo incluirlo](installer/README.md) | NSIS 3 |
| `Nu9ve.Core.Testing` | `net10.0`, sólo para proyectos de pruebas: `FakeAccount`, la cuenta de la suite en memoria | `Nu9ve.Core.Portable` |
| `Nu9ve.Core.Portable.Tests` | `net10.0`. Lo que se rechaza y se acepta de una lista de dibujo (`DrawListTests`). La marca de la barra (`MarkRasterTests`). Matriz de contraste por skin y modo, vectores de [`data/theme-vectors-v1.json`](../data/theme-vectors-v1.json), contraste por superficie (también la navegación y los avisos, `BannerAndNavigationTests`), preferencias, atajos, ventana e instalador; vectores de controles de [`data/ui-format-vectors-v1.json`](../data/ui-format-vectors-v1.json) (`FormatVectorsTests`); el manejo de un número, Apariencia y el menú de perfiles con los casos de Swift (`ParamGestureTests`, `AppearanceOptionsTests`, `ProfileMenuStateTests`); el sobre, los ids y los errores con [`data/engine-examples-v1.json`](../data/engine-examples-v1.json) (`EngineEnvelopeTests`); el marco contra un motor falso por pipe y los registros de [`data/registry-examples-v1.json`](../data/registry-examples-v1.json) (`EngineFrameTests`); el catálogo de comandos con [`data/commands-examples-v1.json`](../data/commands-examples-v1.json) (`CommandCatalogRulesTests`); el mosaico con los casos de Swift y [`data/workspace-examples-v1.json`](../data/workspace-examples-v1.json) (`WorkspaceTests`) y sobre un layout propio sin `kind` (`MosaicLayoutTests`); el JSON canónico con [`data/json-vectors-v1.json`](../data/json-vectors-v1.json) (`CanonicalJsonTests`); las teclas en Windows, el progreso y el sonido con los casos de Swift y los ejemplos de `data/` (`CommandKeysTests`, `ActionProgressTests`, `SoundRulesTests`); la cuenta y la oferta del agente con los casos de Swift (`SuiteAccountTests`, `AgentOfferTests`); las versiones nuevas con los casos de Swift y [`data/updates-examples-v1.json`](../data/updates-examples-v1.json) (`UpdatesTests`); el arranque, los sonidos de una app y el medidor de nivel (`LaunchTests`, `AppSoundsTests`, y `LevelMeterTests` con los números de Swift) | `Nu9ve.Core.Portable`, `Nu9ve.Core.Testing`, xUnit |
| `Nu9ve.Core.Tests` | El trabajador de una vez con trabajadores falsos (`OneShotWorkerTests`: `sh` en macOS y Linux, PowerShell en Windows); el endpoint del pipe y, sólo en Windows, las comprobaciones del servidor (`EnginePipeClientTests`); el enlace al agente por un registro y un pipe de verdad (`AgentLinkTests`, también con el agente real en QA) | `Nu9ve.Core`, xUnit |
| `Nu9ve.Drawing.Tests` | Las 12 imágenes de [`data/draw-list-examples-v1/`](../data/draw-list-examples-v1) dentro de su tolerancia, con la tarjeta de video y con WARP; a otra densidad, una lista larga y varias seguidas con los mismos pinceles. Sin ventana | `Nu9ve.Drawing`, xUnit |

## Dibujos

Un dibujo que calcula otro lenguaje llega como una [lista de números](../contracts/nu9ve-draw-list-v1.md). `DrawList` la comprueba y la copia; `DrawListCanvas` la pinta con Direct2D, igual sobre una imagen que sobre una `CanvasSwapChain`.

```csharp
var list = new DrawList(numbers);                                // DrawListException con el problema y su posición
using var image = DrawListCanvas.Image(list, device, 256, 256);   // píxeles de la lista, premultiplicada
player.Draw(session, list);                                      // uno por dibujo que se mueve: new DrawListCanvas()
```

La sesión va en píxeles de la lista: a 96 DPI, o con `session.Units = CanvasUnits.Pixels`; su transformación se respeta. Un `DrawListCanvas` guarda los pinceles de los degradados de un cuadro al siguiente y sólo los mueve: hacerlos cuesta más que pintar con ellos. Se usa desde un hilo a la vez.

`new CanvasDevice(forceSoftwareRenderer: true)` pinta sin tarjeta de video (WARP). Un degradado entre dos círculos que no se contienen no tiene pincel en Direct2D: sus píxeles se calculan en el procesador, así que cuesta más.

## Controles

Los dibuja el skin: las vistas dicen qué son, nunca qué skin está activo (tema §1). Se reconstruyen solos con `ThemeService.Changed`. Los textos que dicen ellos mismos están en español; una app en inglés pone `NuText.English = true` una vez.

| Control | Qué es | API |
| --- | --- | --- |
| `NuBanner` | Un aviso arriba del contenido (tema §8 «Avisos»): icono del rol (forma distinta por rol), mensaje en `ink` seleccionable, a lo más una acción y cerrar opcional. Narrador lo lee como región viva («Error: …») | `Role` (`BannerRole.Danger`, `Warning`, `Info`, `Success`), `Message`, `ActionTitle`, `CanClose`; eventos `ActionInvoked` y `Closed`; `Announce()` tras cambiar el mensaje |
| `NuSectionHeader` | La cabecera de una sección (tema §8 «Secciones»): título en el rol `heading`, cuenta en `muted` dibujada por skin, anillo mientras carga y acciones a la derecha. Encabezado para Narrador con su cuenta | `Title`, `Count` (negativo: sin cuenta), `IsLoading`, `Actions` (contenido en XAML) |
| `NuEmptyState` | Una lista o panel vacío: icono decorativo, una línea en `muted` y una acción opcional; centrado o `Compact` en una línea. En Terminal, monoespaciada tras `>` y sin icono | `Message`, `Glyph` (Segoe Fluent Icons), `ActionTitle`, `Compact`; evento `ActionInvoked` |
| `NuDialog` | Una hoja con el skin: superficie, tinta, línea y radio del tema | `new NuDialog(xamlRoot)` como un `ContentDialog`; `ShowSafelyAsync()` (null si ya había otra abierta), `NuDialog.ConfirmAsync(…, destructive:)` |
| `NuNavigationTabs` | La navegación en cápsula del centro de la barra (tema §8 «Superficie de la navegación»): la cápsula de cada skin y el activo en semibold sobre `accentSoft`. Una parada de tabulador y flechas entre pestañas | `Items` (`NuNavigationItem`: `Id`, `Title`, `Glyph`, `Shortcut`, `AccessKey`, `Badge`), `SelectedId`; evento `SelectionChanged` (el id); `Build()` tras cambiar un elemento |
| `PeriodWindowBar` | La barra de la ventana (windows-app-v1 §1 y §3): `SkinCaption` detrás de la `TitleBar` del sistema, la marca y el nombre a la izquierda, la navegación al centro y las acciones antes de los botones del sistema. Con franja de título de época (Macintosh, Windows 9x) y `SingleRow` (la ventana principal, tema §8) todo va en la franja de 32, cada grupo en su `NuPeriodPlate`; sin `SingleRow` (Ajustes, Acerca de) la navegación y las acciones bajan a una segunda fila sobre el canvas con la regla de la época; en alto contraste, una fila | `Attach(window)` (extiende el contenido y llama a `SetTitleBar`), `Title`, `Mark` (`NuMark` u otro `IconElement`; la barra le da tamaño y tinta: `accentText`, blanco en Windows 9x), `BrandInset` (12 del borde por omisión), `Navigation`, `Actions`, `SingleRow` (todo en la franja, tema §8), `TwoRows`, `TitleBar`, `Caption`, `Rearrange()` (también antes de cargar, en una o dos filas), evento `Arranged` |
| `NuMark` | La marca de la app en la barra ([icono §6](../contracts/nu9ve-icon-v1.md)): la silueta de un PNG en la tinta de `Foreground`, redibujada al píxel exacto de la ventana (`MarkRaster`). `BitmapIcon` rompe las líneas finas a 14 px, y WinUI no dibuja la máscara de `mark.svg` | `NuMark.FromFile(ruta)` con el `mark-20@3x.png` del generador (null si no está: queda el nombre), `Aspect` |
| `NuPeriodPlate` | Un grupo de la barra sobre una franja de época (el `periodClearing()`/`periodPlate()` de Mac): margen de papel (`surface`) en Macintosh, 2 px bajo el borde y 1 px sobre la regla; con `Plate`, panel en relieve en Windows 9x. En otro skin o en alto contraste no dibuja nada | `Child`, `Plate`, `OnCaption` |
| `NuShortcutsView` | La hoja de atajos (interacción §3), o el cuerpo de la paleta con `Invokable`: buscador y grupos del catálogo, cada fila un botón con sus teclas | `Show(bindings)`, `Invokable`, `ShowUnassigned`, `Query`, `FocusSearch()`; evento `CommandInvoked` (el id) |
| `NuSlider`, `NuNumberField`, `NuSliderRow` | Un número declarado (controles §3): el `Slider` del sistema con las reglas de la §3.2 encima, la cifra que se puede escribir, y la fila con nombre, deslizador y cifra. El relleno del `Slider` del sistema sale siempre del mínimo, no de `Origin` | `new NuSliderRow(spec)`, `Value` (ponerlo no avisa); eventos `Moved` (en vivo) y `Editing` (`true` antes del primer cambio de un gesto, `false` tras el último: ahí se guarda) |
| `NuSegments` | Una de pocas opciones: una parada de tabulador y flechas entre ellas | `new NuSegments(título, [(id, nombre, glifo)], elegido)`, `SelectedId`; evento `Chosen` |
| `NuLevelMeter` | Un medidor de nivel en dBFS (controles §2 y §4), el par de `Nu9veLevelMeter`: `accent`, `warning` y `danger` según su escala, con los bloques y el borde de cada skin y sin animación. Horizontal o vertical. El nivel mantiene un contraste mínimo de 3 a 1 contra la pista y el fondo. Narrador lee el nivel cuando se lo preguntan. `UI.Meter` es otra cosa: la barra de uso, de 0 a 1 | `new NuLevelMeter("Entrada") { HoldsPeak = true }`; `Level` en dBFS (`null`, apagado; de lineal, `LevelScale.Decibels`), `Peak`, `LevelScale`, `Orientation`, `Thickness` |
| `NuAppearancePage` | Ajustes → Apariencia (tema §4), con el orden y los nombres del contrato. Lee y escribe `ThemeService`, se redibuja cuando cambia el tema y deja el foco donde estaba. El color se aplica al soltar, con muestra en vivo. Si sólo cambia el color base, se actualizan la muestra, los canales y las tarjetas, conservando las demás secciones | `new NuAppearancePage(options) { Only, IconImage, SoundsSection, AppSection, SkinStrip }` |
| `NuProfileMenu` | El selector de perfil: el chip con la inicial, el nombre y el menú, en el orden de la Mac. `Fill` da los mismos ítems a otro menú | `new NuProfileMenu(state, switchTo) { Adopt, Create, Manage, Extra, HidingSingle, ShowsName }`, `State` |
| `NuActionProgressView` | La pantalla de una acción larga (interacción §7): titular, `TransferAnimation`, barra con fases, cierre en el rol de cómo terminó, detalles y registro. También `NuActionProgressBar` y `NuActionProgressRing` | `Snapshot`, `Title`, `Run`, `Animates`; eventos `CancelRequested`, `ResumeRequested`, `RetryRequested`, `Dismissed` |

```csharp
var bar = new PeriodWindowBar { Title = "app", Mark = NuMark.FromFile(markFile) };   // mark-20@3x.png
var tabs = new NuNavigationTabs { SelectedId = "home" };
tabs.Items.Add(new NuNavigationItem { Id = "home", Title = "Inicio", Glyph = "\uE80F", Shortcut = "nav.home" });
tabs.SelectionChanged += (_, id) => Navigate(id);
bar.Navigation = tabs;
bar.Actions = UI.Row(4, UI.Button("Agregar", Add, prominent: true));
root.Children.Add(bar);   // fila 0 de la raíz
bar.Attach(this);         // en el constructor de la ventana
```

Apariencia y perfiles, en Ajustes y en la barra:

```csharp
var options = new AppearanceOptions(MyTheme.Defaults,
    [new("paper", "Papel", "El original.", ThemeSkinPart.Original, ThemeSkin.Glass), AppearanceSkin.Catalog(ThemeSkin.ClassicMac),
     AppearanceSkin.Catalog(ThemeSkin.Win9x), AppearanceSkin.Catalog(ThemeSkin.Terminal)],
    [new(new ThemePreset("blue", "#3366CC"), "Azul")]);
ThemeService.Current.Install(Resources, options.Defaults, MyTheme.Roles, options.OwnSkins);   // al arrancar
page.Content = new ScrollViewer { Content = new NuAppearancePage(options) };

bar.Actions = new NuProfileMenu(new ProfileMenuState(profiles, currentId, others, problem, blocker), id => Switch(id))
{
    Create = AskName, Manage = OpenProfiles,   // sin poner una, su ítem no sale
};
```

`ThemeService` no dibuja «Contraste» con los skins del catálogo: `Contrasts` se pasa sólo si los roles de la app lo aplican. Los perfiles los da el motor de la app, ya en su orden; aquí no se lee `profiles.json`.

`NuLevelMeter` ya se vio en Windows, horizontal y vertical, con su zona cálida y su pico, en el skin de cristal; faltan los demás skins, Narrador y alto contraste. `NuSlider`, `NuSegments`, `NuAppearancePage` y `NuProfileMenu` están comprobados por el compilador de C# y sus reglas, por las pruebas portables. **Falta abrirlos en Windows:** ratón, rueda, Narrador, texto grande y alto contraste.

La UI no compila en macOS (el compilador de XAML necesita Windows): estos controles se prueban en el PC; lo que deciden (superficies y contraste) está en `SurfaceChrome` y se prueba en `Nu9ve.Core.Portable.Tests`.

## Arranque

`AppEntry` es lo que se repite en el `Main` de cada app: pasar la llamada a la que ya está abierta, antes de cargar XAML, y dejar escrito por qué no abrió. Los roles del ejecutable, la clave y los argumentos son de la app.

```csharp
[STAThread]
static int Main(string[] args)
{
    WinRT.ComWrappersSupport.InitializeComWrappers();
    Storage.Configure("app", "APP_QA_ROOT", developmentBuild);
    if (args.Contains("--tray")) return Tray.Run();              // los roles de la app, antes
    return AppEntry.Run("app-main", () => new App(), prepare: AppEntry.UseSpanish);
}
```

- `Run(clave, app, prepare, failed)`. Con otra abierta le pasa la activación, con permiso para ponerse delante, espera como mucho 10 s y devuelve 0. Con `clave` en `null` no busca a nadie. En QA nunca pasa la llamada: cada prueba abre la suya.
- Si algo falla antes de la primera ventana queda en `last-start-error.txt`, en la carpeta de `Storage`, y el error sigue su camino; con `failed`, lo recibe la app y `Run` devuelve 1. Una redirección que falla también queda ahí. `Keep(error)` escribe el mismo archivo desde donde la app lo necesite.
- `UseSpanish()`: español de la región de la persona, o de México si la región no lo habla.
- `LaunchArguments.Value(args, "--nombre")` lee un valor de la línea de órdenes.

## Sonidos de la interfaz

`AppSounds` ([sonido v1](../contracts/nu9ve-sound-v1.md)) es el par del `AppSounds` de Swift: las vistas dicen qué pasó y él decide si suena. La app sólo dice dónde guarda y qué momento es.

```csharp
static readonly AppSounds Sounds = new(new SoundSource
{
    Settings = () => prefs.Sounds, Save = prefs.SaveSounds,      // al momento y durable
    Look = AppSoundsPlayer.Look,                                 // el skin y la voz de ThemeService
    Moment = () => SoundSystem.Moment(recording: engine.Recording, playback: player.Playing),
    NoticeShown = () => prefs.SoundNotice, KeepNoticeShown = prefs.KeepSoundNotice,
});

output = AppSoundsPlayer.Attach(Sounds);                         // con la ventana, después del tema; Dispose al cerrar
Sounds.Play(SoundCueKind.Press);
Sounds.JobsEnded(failed: false);
```

- `Attach` busca los `.wav` en `Assets\sounds`, junto a la app (o en la carpeta que se le dé). Sin ellos, o en QA, devuelve `null` y todo sigue igual, en silencio. `HasPack` lo dice para Ajustes.
- El momento y la voz se leen en cada sonido; `adjusting:` cambia el momento de uno solo. Los ajustes, al adjuntar, con `Change` y con `Reread`, que es lo que se llama cuando cambiaron por otro lado. Un skin nuevo suena `shift` en su voz: `AppSoundsPlayer` sigue el tema solo; una app con skins fuera de `ThemeService` llama a `Reread`.
- `ToggleMuted()` para el menú (`answers: true` contesta al encender) y `Mute()` para el aviso, que sólo apaga. `ShowsNotice` y `NoticeChanged` son el aviso del primer sonido: la app lo dibuja y llama a `DismissNotice` al cerrarlo.
- Una app que no quiere abrir el audio mientras está en silencio da `Voice: null` en su `Look`.
- `Decide` y `NotificationSound` contestan sin sonar, para lo que suena por su cuenta y para los avisos del sistema.

`InterfaceSounds` con `SoundContextTracker` sigue sirviendo sin esto. **Falta oírlo en Windows.**

## Teclas como están impresas

El nombre de una tecla en `KeyChord` es su sitio en un teclado de EE. UU. En uno latinoamericano la tecla de `=` imprime `+`, la de `[` imprime `'` y la de `\` imprime `|`. La app lo conecta una vez al arrancar, antes de escribir ninguna tecla:

```csharp
VirtualKeys.WriteAsPrinted();   // Nu9ve.WinUI.Commands: WindowsKeys.Printed lee el teclado en uso
```

Desde ahí lo dicen igual `WindowsKeys.Text` y `KeyText`, `KeyChord.Label`, los avisos de `UI.Describe`, los menús y `NuShortcutsView`, y la búsqueda encuentra lo que la persona ve (`Ctrl++`). Si cambia el teclado, lo siguiente que se escriba ya lo sigue; lo que está a la vista, no. Sin esa línea, los signos son los de EE. UU. Cambia el texto, nunca qué tecla corre un comando. Para volver de una tecla de Windows a la del catálogo está `WindowsKeys.CatalogKey`, no `KeyText`: no depende del teclado.

## La identidad es de cada app

La base no trae colores ni textos de ninguna app ([tema §7](../contracts/nu9ve-theme-v1.md)). Cada app pasa los suyos:

```csharp
Storage.Configure("app", "APP_QA_ROOT", developmentBuild);
ThemeService.Current.Install(Resources, ThemePreferences.For("#RRGGBB", ThemeSkin.Glass));
```

Los presets, cuál skin es el original y cuál el contraste, y el texto de cada skin en Apariencia también son de la app. Si el original no está en el catálogo, la app arma sus superficies con `ThemeSurfaces` y le da a `Install` cómo calcular sus roles: las reglas de contraste son las mismas.

## El agente y la cuenta

El par en Windows de `Nu9veAgentLink`, `Nu9veAgentOffer` y `Nu9veAccount` de [Swift](../swift/README.md), para el [agente §3.2, §5.2, §5.3 y §5.4](../contracts/nu9ve-agent-v1.md). La app no guarda tokens ni llaves: todo pasa por el agente.

| Pieza | Proyecto | Qué hace |
| --- | --- | --- |
| `AgentLink` | `Nu9ve.Core` | Encuentra el agente por `engines\suite.json`, comprueba en cada llamada que vive y anuncia la capacidad, y habla con él por `EnginePipeClient`. `Standard()` es null sin carpeta de registro |
| `AgentOffer`, `AgentOfferText`, `AgentProcess.Runner` | `Nu9ve.Core.Portable`, y el que corre el binario en `Nu9ve.Core` | La oferta de instalarlo: `StartAsync` una vez al arrancar, `RequireAgentAsync` antes de algo que lo necesita, «Activar», «Actualizar» y «Arrancar». Nunca instala por su cuenta; al arrancar sí actualiza uno más viejo, si la app viene de un paquete que publicó la suite y trae el agente 0.26.0 o posterior ([agente §3.1](../contracts/nu9ve-agent-v1.md#31-actualizar-solo-versión-menor-del-2026-11-29)). `LookAsync` sólo mira: una app que nada más llama a ése nunca lo actualiza |
| `AgentFolders` | `Nu9ve.Core.Portable` | Con qué agente habla esta ejecución: fuera de pruebas, el de la persona; en una prueba, sólo uno propio (`NU9VE_AGENT_DIR`), con sus cuatro carpetas juntas. `Registry` va a `AgentLink` y `Environment` a `AgentProcess.Runner`; null, ninguno. |
| `AccountClient`, `SuiteAccountStore`, `AccountTexts` | `Nu9ve.Core.Portable` | Los métodos `cloud_*` con sus tipos, lo que muestra la pantalla (fase, máquinas, llave, notas, lo que se publica y un aviso) y sus palabras en español e inglés |
| `AgentOfferSheet`, `AgentOfferInline` | `Nu9ve.WinUI.Agent` | La hoja «Funciones de la suite» y la oferta en contexto |
| `AccountView` | `Nu9ve.WinUI.Account` | La pantalla «Cuenta» entera, igual en todas las apps; sin agente, muestra la oferta |

```csharp
// Una vez por app, fuera de las vistas. `nu9ve.exe` va dentro del paquete de la app.
var offer = new AgentOffer("app", AgentProcess.Runner(Path.Combine(AppContext.BaseDirectory, "nu9ve.exe")),
    new AgentOfferText("App", "Ajustes › Cuenta.", NuText.English),
    new AgentOfferMemory(() => Storage.Read("agent-offer"), answer => Storage.Write("agent-offer", answer)));
var link = SuiteAccountStore.MayShow(Storage.IsQa) ? AgentLink.Standard() : null;
var account = new SuiteAccountStore(link is null ? null : new AccountClient(link), includesSpace: true);

var sheet = new AgentOfferSheet(offer, root, when: () => !recording);   // en la ventana; sheet.Update() al cambiar `recording`
_ = offer.StartAsync();
settings.Content = new ScrollViewer { Content = new AccountView(account, offer) };
```

- **Si la actualización falla al arrancar,** `StartAsync` la intenta otra vez a los 10 s, al minuto y a los 5 min. No sale en pantalla: con `AgentOfferMemory.InFile(…\agent-offer.txt)`, cada falla y su motivo quedan en `agent-offer.log`, al lado, y también a qué versión se actualizó. Una app que guarda la respuesta de otro modo da su propio `Note`.
- **Desde el hilo de la interfaz.** `SuiteAccountStore` y `AgentOffer` vuelven al hilo que los llamó y avisan ahí con `Changed`.
- **El paquete MSIX** lleva `FileSystemWriteVirtualization` en `disabled`: si no, el agente que instala la app quedaría en la copia privada de `AppData`.
- **En QA,** la app usa `AgentFolders`, o da su propio `NU9VE_AGENT_DIR` (con `environment` en `AgentProcess.Runner` si no está en el suyo), o contestaría el agente de la persona.
- **No hay aviso de notas nuevas** en Windows ([agente §5.3](../contracts/nu9ve-agent-v1.md#53-el-espacio-y-las-fuentes-cloud_v1-012)): la vista relee al abrirse.
- **Pruebas con el binario real,** sólo en carpetas de QA: `NU9VE_AGENT_DIR` y `NU9VE_OFFER_BINARY` para la oferta; un agente de QA servido, con `NU9VE_ENGINES_DIR` y `NU9VE_ACCOUNT_LIVE=1`, para la cuenta.

## Versiones nuevas

Una app abierta se entera por las releases de su repo en GitHub ([versiones nuevas §1.1](../contracts/nu9ve-updates-v1.md#11-las-releases-de-github)), con `Nu9ve.Updates` de `Nu9ve.Core.Portable`:

```csharp
var v = Package.Current.Id.Version;
var feed = new GitHubFeed("owner", "app", "app", UpdateMachine.Current);
var updates = new UpdateChecker($"{v.Major}.{v.Minor}.{v.Build}.{v.Revision}", Path.Combine(folder, "updates.json"),
    feed.FetchAsync, automatic: !isQa);
updates.Changed += ShowNotice;
```

- **Al abrir y cada vez que la ventana se activa:** `await updates.CheckIfDueAsync()`. Pregunta sólo si ya pasó un día. Se usa desde el hilo de la interfaz, y ahí llega `Changed`.
- **En el menú,** «Buscar actualizaciones…»: `await updates.CheckAsync()` y decir `updates.Phase` (`Available`, `UpToDate` o `Failed`).
- **El aviso,** en la ventana, mientras `updates.Notice` no sea `null`: «Descargar…» abre la página fija de descargas de la app, «Después» es `updates.Later()` y «Omitir esta versión», `updates.Skip()`.
- **El ajuste:** `updates.Automatic`.
- **Las cuatro cifras.** Lo instalado se dice con las mismas cifras que lleva el nombre del manifiesto publicado. Si la release es `app-1.2.0.7-windows.json` y la app dice ser la `1.2.0`, avisaría siempre de la que ya tiene.
- **En un PC con ARM,** `UpdateMachine.Current` es `arm64` y una descarga `x64` no cuenta. Una app que sólo publica `x64` y corre ahí emulada pasa `UpdateMachine.Current with { Arch = "x64" }`.

Para leer un repo de verdad desde las pruebas: `NU9VE_UPDATES_LIVE="owner/app app" dotnet test windows/Nu9ve.Core.Portable.Tests --filter TheRealReleases`.

## Setup con identidad (`Nu9ve.WinUI.Setup`)

Lo que repite cada Setup propio junto al MSIX ([windows-app-v1 §9](../contracts/windows-app-v1.md#instalador-con-identidad)), en `Nu9ve.WinUI/Setup/`. La app pone su forma, sus textos y su tema; el ejecutable del Setup referencia `Nu9ve.WinUI` como la app, así que `sync-core.sh` no cambia.

| Pieza | Qué hace | Puro |
| --- | --- | --- |
| `SetupArguments` | Sobre `InstallerArguments`: `--demo` (no toma el paquete de la carpeta), rechazo de palabras desconocidas y de opciones sin valor, skin desconocido, `Usage(exe, paquete, skins)`, `Usual` (`/quiet` es `--quiet`, y así cada palabra que conoce) y `PackageBeside(carpeta, "app-*.msix")` (la carpeta del Setup o la de arriba) | Sí |
| `PackageIdentity` | La identidad leída de `AppxManifest.xml` dentro del `.msix`, `Refusal` (ilegible o de otra app), `Upgrade`/`VersionLine` contra la instalada (Windows rechaza la misma o una más vieja) y `Size` (`SizeIn`, en cada idioma) | Sí |
| `InstallerTexts` + `InstallerVoice` | Los HRESULT del despliegue en palabras con el nombre de la app, su certificado y sus scripts como parámetros; `Untrusted`, `Installed`, `CertificateBeside` (sólo el `.cer` junto al paquete) y `ExitName`. `InstallerVoice.Language` los da en inglés; las demás reglas reciben un `StageLanguage` al final, y sin él hablan español | Sí |
| `WindowOutline` | La geometría de una silueta en DIPs: a píxeles, `IsSimple` (la región se llena como se dibuja), `Wave` (con envolvente) y `Arc` | Sí |
| `PackageInstaller` | `AddPackageByUriAsync` con porcentaje real y Cancelar, `InstalledVersion`, `OpenAsync` (por la lista de apps), `ShortcutAsync` (el acceso directo del escritorio, a la entrada de la app en esa lista) y `TrustAsync` (UAC sólo para `Import-Certificate` en `LocalMachine\TrustedPeople`) | No |
| `ShapedWindow` | `Borderless` (sin marco ni título, tamaño fijo); `Apply`, al cargar: tamaño y centro en el área de trabajo; `Reshape`, al cambiar de escala: el tamaño nuevo sin mover el centro de donde lo dejó la persona. Los dos ponen `SetWindowRgn` con la silueta, **`DWMWA_BORDER_COLOR` = `DWMWA_COLOR_NONE` y `DWMWA_WINDOW_CORNER_PREFERENCE` = `DONOTROUND`** (sin eso Windows 11 dibuja un borde redondeado de 1 px fuera de la región) y las zonas de arrastre | No |
| `QuietConsole` | La salida de `--quiet`: los streams heredados o la consola de quien lo lanzó (`AttachConsole(-1)`), sin escribir archivos | No |
| `SetupThemePreview` | Lee el `theme.json` de la app y muestra un skin sin guardarlo: reinstala el tema con `Storage` apuntando a una carpeta que no existe. Es un rodeo hasta que `ThemeService` tenga un `Preview` que no escriba | No |

```csharp
var (arguments, problem) = SetupArguments.Resolve(args, SetupArguments.Usage("AppSetup.exe", "app.msix", skins),
    () => SetupArguments.PackageBeside(AppContext.BaseDirectory, "app-*.msix"), File.Exists, skins);
var voice = new InstallerVoice("App", DataFolder: @"%LOCALAPPDATA%\App");
var result = await PackageInstaller.InstallAsync(arguments.Package!, voice, progress, cancel.Token);
ShapedWindow.Apply(window, width, height, scale, outline, [(0, 0, width - 160, 64)]);     // al cargar
ShapedWindow.Reshape(window, width, height, newScale, outline, [(0, 0, width - 160, 64)]); // XamlRoot.Changed con otra escala
```

Las reglas puras se prueban en `Nu9ve.Setup.Tests` (`net10.0`, compila esos cuatro archivos enlazados y los puros de la escena; también los dos idiomas, el acceso directo y la duración), en cualquier sistema: `dotnet test windows\Nu9ve.Setup.Tests`. Sin probar todavía con una app de prueba: el paso de UAC. **Windows no quita el acceso directo al desinstalar la app:** queda en el escritorio, sin nada que abrir.

## Escena de un Setup (`Nu9ve.Stage`)

Todo lo que un Setup con identidad repite cuando su ventana es un dibujo vivo. La app pone una `StageSpec` (textos, silueta, zonas de arrastre, dónde va la página), sus estilos y una `StageScene` que pinta; el resto es de aquí.

| Pieza | Qué hace |
| --- | --- |
| Duración y versión | Una instalación dura en pantalla al menos ocho pulsos de la música del estilo (`StagePace.Least`; medio segundo por pulso si no tiene), nada con las animaciones de Windows apagadas o con `--quiet`; cancelar y fallar no esperan. Con esa misma versión ya instalada, la bienvenida lo dice y ofrece «Abrir», porque Windows no la repite; con una más nueva, «Abrir la que tengo». Si con la misma todavía hay una app anterior por quitar (`Former`), sigue diciendo «Instalar» y la quita. Las dos valen para todos, sin pedirlas |
| `StageSetup` | `Run(args, exe, "app-*.msix", spec, () => new App())` desde `Main` y `Open()` desde `OnLaunched`. Resuelve los argumentos, encuentra el paquete (el que lleva dentro o el que tiene al lado), dice si hace falta Windows 11, atiende `--quiet` sin ventana y devuelve `InstallerExit`. Con `packages: null` sólo instala el que lleva dentro; si tampoco lo hay, es demostración. `Run(…, demo => spec, …)` cuando los textos cambian en una demostración |
| `SetupPayload` y `SetupPayload.targets` | El Setup de un solo archivo ([abajo](#un-solo-archivo)) |
| `StageContext` | El contexto del hilo de la ventana, que pone `StageSetup.Run`: sus esperas no atienden mensajes, porque XAML cierra el proceso si le llega un cambio de foco a mitad de un cuadro. En ese hilo todo lo que tenga que volver a él se espera con `await`, nunca bloqueando |
| `StageWindow` | Las páginas (bienvenida con la elección de estilo, instalando, listo, no puedo empezar), silenciar, minimizar y cerrar, Esc, Narrador, alto contraste y pantallas bajas |
| `StageSpec.Before` | Lo que tiene que acabar antes de instalar, como una grabación en curso: recibe la carpeta del paquete y devuelve un `StageWait(título, texto)`, o nada si se puede seguir. La ventana lo vuelve a preguntar cada segundo y al pulsar Instalar; `StageWaitAct` le da un botón que lo resuelve. Con `--quiet` corre el botón sólo si es `Unattended`, vuelve a preguntar y, si algo sigue, termina con error y su texto (`StageWait.Unattended`, si el de la ventana promete seguir solo) |
| `StageSpec.After` | Lo que queda por hacer cuando una instalación de verdad terminó bien, como quitar la de otro instalador al que ésta reemplaza: un `StageWait` o nada. Si su `StageWaitAct` es `Unattended`, es parte de instalar y corre solo, también con `--quiet`; la bienvenida **debe** decirlo antes (`Facts`). Lo que no se pudo, o lo que necesita permiso, queda en la página final con su botón y el motivo, y con `--quiet` en la línea del resultado. Una demostración nunca lo pregunta |
| `StageSpec.Former` | Las identidades que la app tuvo antes de cambiar de nombre. Su paquete, y el de la misma identidad con otra firma, se quitan solos al terminar de instalar, antes de lo que pida `After` (`StageFormer`): la bienvenida dice «quita tu …» y «Detalles», qué se pierde. Uno abierto no se corta: queda en la página final con su botón |
| `StageSpec.Keep` | Guarda el estilo elegido para la app. Sin él, el estilo es sólo del Setup y la página final no promete que la app abra así |
| `StageSpec.Opens` | El aspecto con el que abre la app cuando no es uno de los estilos del Setup: quien actualiza y no toca el estilo conserva el suyo, y la página final dice ese |
| `StageSpec.Language` | El idioma de lo que dice el instalador, también sus errores, sus números y `--quiet`: `StageLanguage.En`, o `StageLanguages.Shown` para seguir a Windows. La app da sus textos en el mismo. Sin él, español. La app puede dar `Question`, `Later` y `Ready`. El instalador elige «Instalar», «Actualizar» o «Abrir» según la versión. Ignora `Install` y toma un `Open` personalizado como petición de añadir el nombre de la app. En la demostración «Abrir» sólo muestra la salida |
| Progreso y versiones | La bienvenida muestra la versión instalada y la ofrecida cuando difieren. Si se va a retirar otra copia, la identifica. El título del avance distingue instalar, actualizar y ver la demostración en el idioma elegido. |
| `StageSpec.LanguagePicker` | Opcional. Asigna `(new Point(x, y), idioma => Crear(idioma))` con la esquina superior izquierda del botón de 38 × 32. La traducción debe conservar identidad, dimensiones e identificadores de estilos en orden. Sólo cambian los textos de la página y los estilos. Se conservan la música, el estilo elegido, el avance, las acciones y la instalación. Los diagnósticos del sistema y los mensajes que entregan las funciones de la app conservan su idioma |
| `StageSpec.Shortcut` | **Dejar sin asignar** mientras la desinstalación del MSIX deje un enlace roto. Para pruebas, `new StageShortcut()` ofrece en la primera página un acceso directo en el escritorio, sin marcar. Sólo la primera vez que se instala: al actualizar no se ofrece ni se toca el que haya. Nunca con `--quiet`; una demostración lo muestra y no crea nada. Si no se pudo crear, o ya había uno con ese nombre, lo dice la página final. Sin él, el Setup no lo menciona |
| `StageSpec.Departure` | Cómo se va la ventana entera mientras suena `open`, en vez de cerrarse al momento: la app la pinta en cada cuadro desde un `StageDeparture` (`Window`, la escena viva con su página y sus botones; `Place`; el estilo; `Seconds`, `Duration` y `Part`, el reloj de las muestras que ya sonaron, sin temporizador propio). Lo que no pinta deja ver lo de atrás, y nada se ve fuera de `Outline`. La app abre desde el clic, por debajo; la ventana queda encima sin recibir clics y se va cuando el sonido termina (4 s como máximo). Si la app no abre, la ventana vuelve y lo dice. Cerrar sin abrir, el silencio, un estilo sin `open`, el contraste alto y las animaciones apagadas omiten el gesto. La demostración sale igual, sin abrir nada. Es el par de `departure` en la Mac |
| `StageSpec.Check` | Lo que le falta a esta PC para la app, en palabras. Se pregunta una vez, antes de abrir; la ventana sólo lo dice y `--quiet` devuelve 1 |
| `StageView` | Pinta la escena por cuadro sobre una cadena transparente; cada cuadro se pinta aparte y se entrega completo. `Flash` es un velo que se apaga |
| `StageFrame`, `StagePace` | De qué pinta una escena: `Time`, `Delta`, `Progress`, `Step`, `Drive` (0.06 en reposo, sube con el progreso, 1 al terminar), `Beat`, `Level` y 16 `Bands`. `StagePace` es puro |
| `StageScene.Record`, `StagePlatter` | Lo que gira en el dibujo y una mano puede agarrar: la escena da un `StageRecord` (centro, anillo y vueltas por segundo de su motor) y pinta con `StageFrame.Turn`. Con `FollowsProgress = true` el motor recibe el avance suavizado en vez de `Drive`. El texto del disco usa el mismo giro. Un toque lo para o lo arranca, sostenerlo lo frena y arrastrarlo lo mueve con la música a la velocidad de la mano, también hacia atrás. En silencio el motor se apaga y lo demás sigue vivo; al instalar gira aunque no suene. Es sólo juego: la instalación, su avance y el teclado no dependen de él, y con las animaciones de Windows apagadas no se agarra. `StageSpec.Drag` no debe tapar el anillo. Sin `Record`, la escena y la música son las de siempre, muestra por muestra. `StagePlatter` es puro |
| `StageFrame.Pointer`, `Press`, `Held`, `Sound`; `StageScene.Pads` | Una escena que responde al ratón: dónde está sobre el dibujo (también sobre lo que arrastra la ventana), qué se pulsó de sus `Pads` y con qué efecto de su música contesta. Mientras la mano no suelta, `Held` lo dice y `Pointer` la sigue aunque salga de la ventana: así se agarra y se arrastra algo del dibujo. Los `Pads` no pueden estar en `StageSpec.Drag`, que se queda con los clics. Con las animaciones de Windows apagadas no llega nada |
| `StageScene.Insert` | Lo que una escena le hace a su música mientras suena, como un ecualizador que se mueve con la mano: recibe cada muestra, izquierda y derecha, antes de los efectos y del volumen. Corre en el hilo del sonido: no espera, no reserva memoria y no toca la ventana. Sin nada que hacer **debe** dejar la muestra igual, y no subir el volumen más que un poco. Sin `Insert`, la música es la del archivo |
| `StageArt` | Una capa desde `nombre.jpg` y su alfa `nombre-alfa.png`, a la escala de la pantalla; `Shadow` la suaviza |
| `StageSound` | Un `StageTrack`: dos tomas del mismo largo (tranquila y llena) que se cruzan con el progreso, ciclo exacto a la muestra y una tira de efectos con nombre. `open` es la entrada a la app: al pulsar el botón que la abre suena el clic, la ventana se va cuando la app ya abrió y la entrada termina sola (4 s como máximo); con `StageSpec.Departure` empieza en el clic y la ventana se va con ella, y `Entrance` dice por dónde va; sin ese efecto, o en silencio, sólo se cierra. Cerrar sin abrir no suena. La demostración sale igual, sin abrir nada. Los `.m4a` se decodifican a 44.1 kHz por su nombre y `StageWave` (puro) lo comprueba: a otra frecuencia los efectos salen corridos y la música lenta. Sin sonido el Setup sigue igual |
| `ClearBackdrop` | Ventana transparente por pixel, sin el marco de diálogo |

### Un solo archivo

El Setup que se descarga y se abre con doble clic, con el MSIX dentro. La app agrega una línea al `.csproj` de su Setup:

```xml
<Import Project="..\..\..\vendor\nu9ve-core\windows\Nu9ve.Stage\SetupPayload.targets" />
```

`package-msix.ps1 -Sign -SetupProject` la detecta: compila el SHA-256 del paquete recién firmado y, si el certificado es de desarrollo, mete su parte pública; revisa que quede un solo `.exe`, le pega el paquete al final y lo firma. Al abrir, la versión se lee del propio `.exe`; con la ventana ya a la vista, `SetupPayload.Prepare` saca los dos archivos a una carpeta suya en `%TEMP%\nu9ve-setup`, los comprueba y los mantiene abiertos hasta cerrar, cuando los borra. Si alguien pulsa Instalar antes de que termine, el Setup lo dice y espera, y se puede cancelar. Si cierra antes, la ventana se va al momento y el proceso termina cuando el antivirus suelta el paquete, hasta un minuto después. Si algo no coincide, no instala: lo dice en la ventana, y `--quiet` devuelve 1. Un `StageSpec.Before` que necesite leer el paquete lo abre con `StageSetup.OpenPackage`: su ruta puede no existir todavía. `--package` sigue sirviendo para otro paquete de la misma identidad. Sin la línea, o al compilar desde el editor, el Setup es una carpeta como siempre.

WinUI y .NET van sin comprimir, porque [el contrato](../contracts/windows-app-v1.md#instalador-con-identidad) no admite compresores: son unos 212 MB más el paquete. La primera vez se extraen a `%TEMP%\.net\<Setup>`. Los recursos de WinUI van también como `resources.pri`: con sólo `<Setup>.pri`, un `.exe` al que le cambian el nombre (la versión, o el «(1)» del navegador) abre, pero se cae al pulsar Instalar. Un Setup **se ensaya con el nombre con que se publica** y pulsando el botón (`--demo`). El paquete no va entre ellos: el antivirus lo revisa entero antes de dejar seguir, y con uno de 100 MB la ventana tardaba medio minuto en salir.

`NU9VE_SETUP_SILENT=1` abre sin sonido, para quien sólo mira la ventana desde un script. Una lista hacia un tipo de WinRT va como arreglo: CsWinRT rechaza las expresiones de colección hacia interfaces de sólo lectura.

Probado en Windows 11 (22000) a 100 %, con una app de prueba firmada: instalar, actualizar, cancelar, cerrar durante la subida, la misma versión, una más nueva, quitar la anterior, `--quiet`, el acceso directo, los dos idiomas, y la salida con `Departure`, en silencio y con una app que no abre. Sin probar: las animaciones apagadas, la espera de `Before` en pantalla, alto contraste, otras escalas, Narrador escuchado y Windows 10.

## Scripts de Windows (`scripts/windows/`)

Lo que cada app copiaba de otra, sin el nombre de ninguna. Una app los fija con `scripts/windows` en `vendor/nu9ve-core.paths` y los llama desde sus propios scripts, que sólo pasan sus rutas. Los `.ps1` van con LF, para que la copia fijada tenga los mismos bytes en cualquier app, y en UTF-8 con BOM: Windows PowerShell 5.1 lee un archivo sin BOM con la página de códigos del sistema y rompe los acentos.

| Script | Para qué |
| --- | --- |
| `package-msix.ps1` | El MSIX por usuario: versión `x.y.z` de `-VersionFile` o `-Version` más una revisión que sólo sube (con `-Identity`, también sobre la del paquete instalado, leída con `Get-AppxPackage`), `dotnet publish` de `-Project` o la carpeta ya construida de `-Built` (una app que no es de .NET, como una de Tauri), lo que va al lado (`-Include origen=destino`, como un motor), logos (`-Assets`) e íconos por variante (`-Icons`), manifiesto con `{{VERSION}}` y `{{PUBLISHER}}`, comprobación en palabras de cada `Assets\…` que pide el manifiesto, `index-assets.ps1`, `makeappx`; `-Sign` con `CN=nu9ve dev (local)` en `<Dist>`, `-NoSign` en `<Dist>\unsigned\`, y `-SetupProject` para publicar y firmar el Setup, [en un solo archivo](#un-solo-archivo) si su proyecto lo pide Con `-Store -PackageVersion x.y.z -Subject <Publisher> -Fill @{…}`, el que se sube a la Microsoft Store: `<Dist>\store\`, sin firma ni Setup, con la versión del paquete aparte de la de la app (la cuarta cifra en 0 y la primera mayor que 0) y los marcadores propios del manifiesto |
| `index-assets.ps1` | `-Stage <carpeta> -Executable <nombre>`: escribe `resources.pri` con los recursos de la app y los logos de `Assets\`, y falla si alguno no queda registrado o se pierde un recurso. Con `-New`, para una app sin `.pri` propio, lo crea sólo con los logos. Lo llama `package-msix.ps1`; una app con empaquetado propio, antes de `makeappx` |
| `trust-dev-cert.ps1` | Confía `CN=nu9ve dev (local)` en `LocalMachine\TrustedPeople`, como administrador; `-Remove` lo quita. Uno para toda la suite |
| `make-icons.ps1` | `-App <clave> -Out <carpeta>`: corre el generador de `brand/` con `py -3 -I` y deja `<carpeta>\<clave>\<variante>\app.ico` y los logos del MSIX en `<carpeta>\<clave>\bender\msix\` ([nu9ve-icon-v1 §4](../contracts/nu9ve-icon-v1.md#4-archivos)); necesita Pillow, fontTools y `resvg-py`. `-Source <png>`: `app.ico` y logos desde otro PNG, con System.Drawing; `-KeepIco` usa el `app.ico` que haya junto al PNG y `-MacTile` recorta un `icon-1024.png` de la suite a su loseta |
| `release.ps1` | Lo que se descarga. Con un Setup de un solo archivo, `<App>Setup-<versión>-windows-x64.exe`. Con uno en carpeta, la carpeta y su `.zip`: Setup, `.msix`, `LEEME.txt`, `SHA256SUMS.txt` y, con el certificado de desarrollo, su `.cer`. Al lado, el `.sha256` y el manifiesto `<producto>-<versión>-windows.json` ([prácticas §2.2](../docs/practices.md#22-publicar-una-release)), que escribe `scripts/nu9ve_release.py` con `py -3`: la app lo fija también en `vendor/nu9ve-core.paths` |
| `private-paths.ps1` | Lo que se baja no nombra a quien lo compiló y [abre en un PC recién instalado](../docs/platforms/windows.md#el-runtime-de-visual-c). Se carga con `.`: `Set-PrivatePaths <repo> <nombre>` antes de compilar (Rust y C#), que además mete el runtime de Visual C++ en lo de Rust; y después `Assert-NoPersonalPaths <carpetas>`, que `release.ps1` corre sobre el paquete y el Setup, y `Assert-NoMissingRuntime <carpetas>`, que corren `package-msix.ps1` sobre el paquete y `release.ps1` sobre los dos |
| `capture-window.ps1` | Captura una ventana con `PrintWindow` (sirve con WinUI y tapada), sin activarla; `-Title` elige una ventana propia y `-Handle`, una exacta |
| `ui-invoke.ps1` | Lista o invoca por UI Automation, el árbol de Narrador |
| `qa-skins.ps1` | Con `-Run`, las capturas del catálogo de pantallas ([pantallas v1 §3](../contracts/nu9ve-screens-v1.md#3-la-corrida)): lo llama `nu9ve_screens.py`, y la app responde con `Nu9ve.Shell.ScreenRun`. Sin catálogo, cada skin por pantalla con una raíz de QA temporal (`-QaVariable`), `--skin` y `--page` de la app |

## Compilar y probar

```powershell
dotnet test windows\Nu9ve.Core.Portable.Tests
dotnet test windows\Nu9ve.Core.Tests
dotnet build windows\Nu9ve.WinUI
```

Para regenerar los vectores a propósito: `$env:NU9VE_WRITE_THEME_VECTORS = "1"` antes de `dotnet test`.

**En macOS o Linux** (con el SDK de Homebrew `dotnet@10` en la Mac): `Nu9ve.Core.Portable.Tests` corre tal cual, sin `EnableWindowsTargeting`; el marco del motor corre por un socket Unix. `Nu9ve.Core` y sus pruebas compilan y corren con `-p:EnableWindowsTargeting=true`. Lo de Windows (el Job Object, el PID, el usuario y la hora de inicio del servidor de un pipe, la UI) sólo se prueba en Windows.

```bash
DOTNET_ROOT="$(brew --prefix dotnet@10)/libexec" "$(brew --prefix dotnet@10)/bin/dotnet" test Nu9ve.Core.Portable.Tests
DOTNET_ROOT="$(brew --prefix dotnet@10)/libexec" "$(brew --prefix dotnet@10)/bin/dotnet" test Nu9ve.Core.Tests -p:EnableWindowsTargeting=true
```

## En una app

La app declara en `vendor/nu9ve-core.paths`:

```text
windows/Directory.Build.props
windows/Nu9ve.Core.Portable
windows/Nu9ve.Core
windows/Nu9ve.WinUI
```

y referencia `vendor\nu9ve-core\windows\Nu9ve.WinUI\Nu9ve.WinUI.csproj` (o `Nu9ve.Core\Nu9ve.Core.csproj` desde una capa sin UI). Un proyecto `net10.0` (modelos de vista, transporte por stdio, pruebas de contrato que corren en cualquier sistema) referencia `vendor\nu9ve-core\windows\Nu9ve.Core.Portable\Nu9ve.Core.Portable.csproj`: el sobre, los errores, el marco (`EngineFrame`), el registro y el catálogo de comandos (`CommandCatalogRules`) sin repetir sus reglas. `Nu9ve.Core` re-exporta la parte portable, así que lo que ya lo referenciaba sigue igual; sólo hay que añadir `windows/Nu9ve.Core.Portable` al manifiesto en el mismo paso en que se vuelve a fijar. Dentro de la copia, `Directory.Build.props` manda `bin/` y `obj/` a `vendor/.nu9ve-core-build/`. Así la copia queda intacta y `sync-core.sh --check` pasa. La app añade esa carpeta a su `.gitignore`.

## Hablar con el motor por su pipe

```csharp
using Nu9ve.Engine;

// Desde el registro de la suite (nu9ve-registry-v1), con la vida comprobada en cada llamada:
var record = EngineRegistryRecord.Read(Path.Combine(EngineRegistryRecord.DefaultFolder()!, "app.json"), out var problem);
// O desde el archivo que el motor publica en la raíz privada de la app, con el prefijo de sus pipes:
var endpoint = EnginePipeEndpoint.ReadEndpointFile(Path.Combine(root, "runtime", "ipc-pipe.json"), "app-");

var client = new EnginePipeClient(endpoint!);   // o EnginePipeEndpoint.FromRecord(record!)
var info = await client.CallAsync("engine_info");
var saved = await client.CallRetryingBusyAsync("item_put", new JsonObject { ["name"] = "x" }, idempotencyKey: key);
```

Los errores son `EngineException`: los del motor tal como llegaron (`FromEngine`), y los del cliente con los códigos de la [§7](../contracts/nu9ve-engine-v1.md#7-códigos-de-error): `engine_unavailable` (no hay pipe, no acepta a tiempo o el registro está viejo), `peer_user` (el servidor no es el PID publicado o es de otro usuario), `timeout` y `connection_lost` (con `Dispatched` si la petición llegó entera: entonces se pregunta el estado, no se repite a ciegas), `invalid_response`, `request_too_large` y `response_too_large`. `engine_busy`, `response_timeout` y `timeout` no son «desconectado» ([§6.5](../contracts/nu9ve-engine-v1.md#65-ocupado-y-vencido-versión-menor-del-2026-12-07)). `EngineFrame.CallOverAsync` (también `EnginePipeClient.CallOverAsync`) hace lo mismo sobre un `Stream` ya conectado: un motor falso en las pruebas, o el stdio de un motor hijo.
