# Windows

La base de Windows de la suite ([windows-app-v1](../contracts/windows-app-v1.md)), en C# con .NET 10 y Windows App SDK 1.8. Nació en nüün (`n-creator-utils/native/windows`) y se mudó aquí el 2026-11-16.

| Proyecto | Qué tiene | Depende de |
| --- | --- | --- |
| `Nu9ve.Core.Portable` | `net10.0`, sin APIs de Windows: lo referencia un proyecto que no es de Windows y se prueba en cualquier sistema. Tema sin UI: `ThemeColor`, `ThemeRoles` y `ThemeSurfaces` (la misma receta que `Nu9veTheme` en Swift), `ThemeSkin` con sus medidas y `Commons`, `ThemePreferences` (formato común), `SurfaceChrome` (también la cápsula de la navegación, `SurfaceKind.Navigation`/`NavigationItem`/`NavigationItemSelected`, y el aviso de cada rol, `SurfaceChrome.Banner` con `BannerRole`). Shell: reglas de atajos, canaleta y encaje de ventana, treemap, argumentos y formas de instalador. `Format`: el par de `Nu9veFormat` (`ParamSpec`, `NumberText`, `Timecode`, `Instant`), de [`nu9ve-controls-v1`](../contracts/nu9ve-controls-v1.md). `Engine/EngineEnvelope` y `Engine/EngineError`: el sobre v1 comprobado (`TryParse`, y `Unwrap` con el id esperado), `EngineId` con los enteros tal como se escribieron, y `EngineException` con `Code`, `Retryable`, `RetryAfterSeconds`, `Reason` y el `error` entero, más los códigos de la [§7](../contracts/nu9ve-engine-v1.md#7-códigos-de-error) en `EngineErrorCodes`. `Engine/EngineFrame`: el marco de 4 bytes sobre cualquier `Stream` ([motor §1](../contracts/nu9ve-engine-v1.md)), con tope de 1 MiB, plazo de respuesta, la petición compacta de la §2 (`BuildRequest`, `NewId`), `CallOverAsync` y `engine_busy` con espera creciente (`RetryingBusyAsync`): sirve igual al pipe, al stdio de un motor hijo o a un socket Unix. `Engine/EngineRegistryRecord`: el registro de [`nu9ve-registry-v1`](../contracts/nu9ve-registry-v1.md) leído como en `nu9ve-ipc`. `Commands/CommandCatalogRules`: las reglas del catálogo de [`nu9ve-commands-v1`](../contracts/nu9ve-commands-v1.md) (§1 y §2, con los códigos y el orden de la referencia, en `CommandProblems`) y sus caras (§4, `Faces`), como `Nu9veCommands` en Swift. `Workspace` (`Nu9ve.Workspace`): el mosaico de paneles de [`nu9ve-workspace-v1`](../contracts/nu9ve-workspace-v1.md) como funciones puras (`MosaicNode`, `PanelLayout` con lectura, reparación y escritura que conserva lo desconocido, el layout genérico `IMosaicLayout` para paneles propios con las mismas ediciones en `MosaicLayouts`, geometría, ocultos y plegado, `WorkspaceCommands`, `PanelKind`, `MosaicSplitRoom`, `MosaicChrome`), como `Nu9veWorkspace` en Swift. `Json/CanonicalJson`: el JSON canónico de [`nu9ve-json-v1`](../contracts/nu9ve-json-v1.md). `Commands` también da las teclas del catálogo en Windows (`WindowsKeys`, `CommandKeys` con choques y cambios, `CommandSearch` de la paleta), `ActionProgress` (`Nu9ve.ActionProgress`) el progreso de una acción larga de [`nu9ve-action-v1`](../contracts/nu9ve-action-v1.md) (`ActionRecord`, `ActionWatch`, `ActionMonitor`, `ActionTexts`) y `Sound` (`Nu9ve.Sound`) las reglas de [`nu9ve-sound-v1`](../contracts/nu9ve-sound-v1.md) (`SoundDecision`, `SoundSettings`, `InterfaceSounds`, `SoundThrottle`) ([guía](../docs/commands-sound-progress-windows.md)) | — |
| `Nu9ve.Core` | Lo que sólo existe en Windows, y re-exporta `Nu9ve.Core.Portable` (los mismos tipos y espacios de nombres que antes de partirlo). `Engine/EnginePipeClient`: el cliente del named pipe de un motor ([motor §1, §6.5 y §9](../contracts/nu9ve-engine-v1.md#9-seguridad-sólo-local-sólo-el-usuario)), un marco por conexión (`EngineFrame`), plazo de conexión, y antes de enviar la vida del registro y que el servidor sea el PID publicado y del usuario actual; `EnginePipeEndpoint` sale de un registro o del archivo `{pipe, pid}` de la raíz privada de la app. `Engine/OneShotWorker`: un trabajador de una vez dentro de un Job Object que lo mata al cerrarse, con su archivo de cancelación, plazo de gracia y `TerminateJobObject` ([motor §6.2](../contracts/nu9ve-engine-v1.md#62-progreso-y-cancelación)) | `Nu9ve.Core.Portable` |
| `Nu9ve.WinUI` | `ThemeService` (roles → pinceles compartidos, con los fondos de aviso `dangerSoft`, `warningSoft`, `infoSoft` y `successSoft`; alto contraste del sistema, Mica), `NuSurface` (con `CustomSpec` y la sombra dura de Macintosh)/`NuButton`/`NuToggle` (`Navigation` para una pestaña), `SkinCaption`, `WindowChrome` (esquinas DWM, botones del sistema teñidos), `Storage` por app, constructores `UI.*`. Avisos y secciones (tema §8): `NuBanner`, `NuSectionHeader` y `NuEmptyState`. Barra de título (tema §8, windows-app-v1 §1 y §3): `NuNavigationTabs` y `PeriodWindowBar`. Espacios de trabajo (`Nu9ve.WinUI.Workspace`): `MosaicTreeView` (el árbol con sus divisores; la app pone cada panel por su id), `MosaicWorkspaceView` (sobre ella), `PanelRegistry`, `SidePane` y `MosaicStyle` ([guía](../docs/workspace-windows-next.md)). Atajos (`Nu9ve.WinUI.Commands`): `CommandAccelerators` y `NuShortcutsView`; sonido (`Nu9ve.WinUI.Sound`): `NuSoundPlayer` con AudioGraph y `SoundContextTracker`; progreso: `NuActionProgressBar`, `NuActionProgressRing` y `NuActionProgressView` ([guía](../docs/commands-sound-progress-windows.md)). Ver [Controles](#controles) | `Nu9ve.Core`, Windows App SDK |
| `installer/` | `nu9ve-installer-kit.nsh`: el tema de un instalador NSIS con Modern UI 2 (paleta y tipografía de la app por defines, alto contraste, la app abierta no se cierra a la fuerza, `/DEMO`), con un ejemplo que compila cada macro. [Cómo incluirlo](installer/README.md) | NSIS 3 |
| `Nu9ve.Core.Portable.Tests` | `net10.0`. Matriz de contraste por skin y modo, vectores de [`data/theme-vectors-v1.json`](../data/theme-vectors-v1.json), contraste por superficie (también la navegación y los avisos, `BannerAndNavigationTests`), preferencias, atajos, ventana e instalador; vectores de controles de [`data/ui-format-vectors-v1.json`](../data/ui-format-vectors-v1.json) (`FormatVectorsTests`); el sobre, los ids y los errores con [`data/engine-examples-v1.json`](../data/engine-examples-v1.json) (`EngineEnvelopeTests`); el marco contra un motor falso por pipe y los registros de [`data/registry-examples-v1.json`](../data/registry-examples-v1.json) (`EngineFrameTests`); el catálogo de comandos con [`data/commands-examples-v1.json`](../data/commands-examples-v1.json) (`CommandCatalogRulesTests`); el mosaico con los casos de Swift y [`data/workspace-examples-v1.json`](../data/workspace-examples-v1.json) (`WorkspaceTests`) y sobre un layout propio sin `kind` (`MosaicLayoutTests`); el JSON canónico con [`data/json-vectors-v1.json`](../data/json-vectors-v1.json) (`CanonicalJsonTests`); las teclas en Windows, el progreso y el sonido con los casos de Swift y los ejemplos de `data/` (`CommandKeysTests`, `ActionProgressTests`, `SoundRulesTests`) | `Nu9ve.Core.Portable`, xUnit |
| `Nu9ve.Core.Tests` | El trabajador de una vez con trabajadores falsos (`OneShotWorkerTests`: `sh` en macOS y Linux, PowerShell en Windows); el endpoint del pipe y, sólo en Windows, las comprobaciones del servidor (`EnginePipeClientTests`) | `Nu9ve.Core`, xUnit |

## Controles

Los dibuja el skin: las vistas dicen qué son, nunca qué skin está activo (tema §1). Se reconstruyen solos con `ThemeService.Changed`. Los textos que dicen ellos mismos están en español; una app en inglés pone `NuText.English = true` una vez.

| Control | Qué es | API |
| --- | --- | --- |
| `NuBanner` | Un aviso arriba del contenido (tema §8 «Avisos»): icono del rol (forma distinta por rol), mensaje en `ink` seleccionable, a lo más una acción y cerrar opcional. Narrador lo lee como región viva («Error: …») | `Role` (`BannerRole.Danger`, `Warning`, `Info`, `Success`), `Message`, `ActionTitle`, `CanClose`; eventos `ActionInvoked` y `Closed`; `Announce()` tras cambiar el mensaje |
| `NuSectionHeader` | La cabecera de una sección (tema §8 «Secciones»): título en el rol `heading`, cuenta en `muted` dibujada por skin, anillo mientras carga y acciones a la derecha. Encabezado para Narrador con su cuenta | `Title`, `Count` (negativo: sin cuenta), `IsLoading`, `Actions` (contenido en XAML) |
| `NuEmptyState` | Una lista o panel vacío: icono decorativo, una línea en `muted` y una acción opcional; centrado o `Compact` en una línea. En Terminal, monoespaciada tras `>` y sin icono | `Message`, `Glyph` (Segoe Fluent Icons), `ActionTitle`, `Compact`; evento `ActionInvoked` |
| `NuNavigationTabs` | La navegación en cápsula del centro de la barra (tema §8 «Superficie de la navegación»): la cápsula de cada skin y el activo en semibold sobre `accentSoft`. Una parada de tabulador y flechas entre pestañas | `Items` (`NuNavigationItem`: `Id`, `Title`, `Glyph`, `Shortcut`, `AccessKey`, `Badge`), `SelectedId`; evento `SelectionChanged` (el id); `Build()` tras cambiar un elemento |
| `PeriodWindowBar` | La barra de la ventana (windows-app-v1 §1 y §3): `SkinCaption` detrás de la `TitleBar` del sistema, la marca y el nombre a la izquierda, la navegación al centro y las acciones antes de los botones del sistema. Con franja de título de época (Macintosh, Windows 9x) y `SingleRow` (la ventana principal, tema §8) todo va en la franja de 32, cada grupo en su `NuPeriodPlate`; sin `SingleRow` (Ajustes, Acerca de) la navegación y las acciones bajan a una segunda fila sobre el canvas con la regla de la época; en alto contraste, una fila | `Attach(window)` (extiende el contenido y llama a `SetTitleBar`), `Title`, `Mark` (`IconElement`), `Navigation`, `Actions`, `SingleRow` (todo en la franja, tema §8), `TwoRows`, `TitleBar`, `Caption`, `Rearrange()`, evento `Arranged` |
| `NuPeriodPlate` | Un grupo de la barra sobre una franja de época (el `periodClearing()`/`periodPlate()` de Mac): margen de papel (`surface`) en Macintosh, 2 px bajo el borde y 1 px sobre la regla; con `Plate`, panel en relieve en Windows 9x. En otro skin o en alto contraste no dibuja nada | `Child`, `Plate`, `OnCaption` |
| `NuShortcutsView` | La hoja de atajos (interacción §3), o el cuerpo de la paleta con `Invokable`: buscador y grupos del catálogo, cada fila un botón con sus teclas | `Show(bindings)`, `Invokable`, `ShowUnassigned`, `Query`, `FocusSearch()`; evento `CommandInvoked` (el id) |
| `NuActionProgressView` | La pantalla de una acción larga (interacción §7): titular, `TransferAnimation`, barra con fases, cierre en el rol de cómo terminó, detalles y registro. También `NuActionProgressBar` y `NuActionProgressRing` | `Snapshot`, `Title`, `Run`, `Animates`; eventos `CancelRequested`, `ResumeRequested`, `RetryRequested`, `Dismissed` |

```csharp
var bar = new PeriodWindowBar { Title = "app", Mark = new PathIcon { Data = markGeometry } };
var tabs = new NuNavigationTabs { SelectedId = "home" };
tabs.Items.Add(new NuNavigationItem { Id = "home", Title = "Inicio", Glyph = "\uE80F", Shortcut = "nav.home" });
tabs.SelectionChanged += (_, id) => Navigate(id);
bar.Navigation = tabs;
bar.Actions = UI.Row(4, UI.Button("Agregar", Add, prominent: true));
root.Children.Add(bar);   // fila 0 de la raíz
bar.Attach(this);         // en el constructor de la ventana
```

La UI no compila en macOS (el compilador de XAML necesita Windows): estos controles se prueban en el PC; lo que deciden (superficies y contraste) está en `SurfaceChrome` y se prueba en `Nu9ve.Core.Portable.Tests`.

## La identidad es de cada app

La base no trae colores ni textos de ninguna app ([tema §7](../contracts/nu9ve-theme-v1.md)). Cada app pasa los suyos:

```csharp
Storage.Configure("app", "APP_QA_ROOT", developmentBuild);
ThemeService.Current.Install(Resources, ThemePreferences.For("#RRGGBB", ThemeSkin.Glass));
```

Los presets, cuál skin es el original y cuál el contraste, y el texto de cada skin en Apariencia también son de la app. Si el original no está en el catálogo, la app arma sus superficies con `ThemeSurfaces` y le da a `Install` cómo calcular sus roles: las reglas de contraste son las mismas.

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
