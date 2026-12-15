# Windows

La base de Windows de la suite ([windows-app-v1](../contracts/windows-app-v1.md)), en C# con .NET 10 y Windows App SDK 1.8. Nació en nüün (`n-creator-utils/native/windows`) y se mudó aquí el 2026-11-16.

| Proyecto | Qué tiene | Depende de |
| --- | --- | --- |
| `Nu9ve.Core` | Tema sin UI: `ThemeColor`, `ThemeRoles` y `ThemeSurfaces` (la misma receta que `Nu9veTheme` en Swift), `ThemeSkin` con sus medidas y `Commons`, `ThemePreferences` (formato común), `SurfaceChrome`. Shell: reglas de atajos, canaleta y encaje de ventana, treemap, argumentos y formas de instalador. `Format`: el par de `Nu9veFormat` (`ParamSpec`, `NumberText`, `Timecode`, `Instant`), de [`nu9ve-controls-v1`](../contracts/nu9ve-controls-v1.md). `Engine/OneShotWorker`: un trabajador de una vez dentro de un Job Object que lo mata al cerrarse, con su archivo de cancelación, plazo de gracia y `TerminateJobObject` ([motor §6.2](../contracts/nu9ve-engine-v1.md#62-progreso-y-cancelación)). `Engine/EngineEnvelope` y `Engine/EngineError`: el sobre v1 comprobado (`TryParse`, y `Unwrap` con el id esperado), `EngineId` con los enteros tal como se escribieron, y `EngineException` con `Code`, `Retryable`, `RetryAfterSeconds`, `Reason` y el `error` entero, más los códigos de la [§7](../contracts/nu9ve-engine-v1.md#7-códigos-de-error) en `EngineErrorCodes`. `Engine/EnginePipeClient`: el cliente del named pipe de un motor ([motor §1, §6.5 y §9](../contracts/nu9ve-engine-v1.md#9-seguridad-sólo-local-sólo-el-usuario)), un marco por conexión con tope de 1 MiB, plazos de conexión y de respuesta, `engine_busy` con espera creciente, y antes de enviar la vida del registro y que el servidor sea el PID publicado y del usuario actual; `EnginePipeEndpoint` sale de un registro o del archivo `{pipe, pid}` de la raíz privada de la app. `Engine/EngineRegistryRecord`: el registro de [`nu9ve-registry-v1`](../contracts/nu9ve-registry-v1.md) leído como en `nu9ve-ipc`. El transporte de líneas por stdio sigue en cada app | — |
| `Nu9ve.WinUI` | `ThemeService` (roles → pinceles compartidos, con los fondos de aviso `dangerSoft`, `warningSoft`, `infoSoft` y `successSoft`; alto contraste del sistema, Mica), `NuSurface`/`NuButton`/`NuToggle`, `SkinCaption`, `WindowChrome` (esquinas DWM, botones del sistema teñidos), `Storage` por app, constructores `UI.*` | `Nu9ve.Core`, Windows App SDK |
| `installer/` | `nu9ve-installer-kit.nsh`: el tema de un instalador NSIS con Modern UI 2 (paleta y tipografía de la app por defines, alto contraste, la app abierta no se cierra a la fuerza, `/DEMO`), con un ejemplo que compila cada macro. [Cómo incluirlo](installer/README.md) | NSIS 3 |
| `Nu9ve.Core.Tests` | Matriz de contraste por skin y modo, vectores de [`data/theme-vectors-v1.json`](../data/theme-vectors-v1.json), contraste por superficie, preferencias, atajos, ventana e instalador; vectores de controles de [`data/ui-format-vectors-v1.json`](../data/ui-format-vectors-v1.json) (`FormatVectorsTests`); el trabajador de una vez con trabajadores falsos (`OneShotWorkerTests`: `sh` en macOS y Linux, PowerShell en Windows); el sobre, los ids y los errores con los ejemplos de [`data/engine-examples-v1.json`](../data/engine-examples-v1.json) (`EngineEnvelopeTests`); el cliente de pipe contra un motor falso y los registros de [`data/registry-examples-v1.json`](../data/registry-examples-v1.json) (`EnginePipeClientTests`) | `Nu9ve.Core`, xUnit |

**Pendiente:** los pares de `Nu9veBanner` (sus cuatro roles, `success` incluido), `Nu9veSectionHeader` y `Nu9veEmptyState` (tema §8, «Avisos» y «Secciones»). Los pinceles ya están; falta cada control con `NuSurface` por skin, o el `InfoBar` de WinUI con esos pinceles, y probarlo en Windows: la UI no compila en macOS (el compilador de XAML necesita Windows).

## La identidad es de cada app

La base no trae colores ni textos de ninguna app ([tema §7](../contracts/nu9ve-theme-v1.md)). Cada app pasa los suyos:

```csharp
Storage.Configure("app", "APP_QA_ROOT", developmentBuild);
ThemeService.Current.Install(Resources, ThemePreferences.For("#RRGGBB", ThemeSkin.Glass));
```

Los presets, cuál skin es el original y cuál el contraste, y el texto de cada skin en Apariencia también son de la app. Si el original no está en el catálogo, la app arma sus superficies con `ThemeSurfaces` y le da a `Install` cómo calcular sus roles: las reglas de contraste son las mismas.

## Compilar y probar

```powershell
dotnet test windows\Nu9ve.Core.Tests
dotnet build windows\Nu9ve.WinUI
```

Para regenerar los vectores a propósito: `$env:NU9VE_WRITE_THEME_VECTORS = "1"` antes de `dotnet test`.

**En macOS** (desde el 2026-11-26, con el SDK de Homebrew `dotnet@10`): `Nu9ve.Core` y sus pruebas compilan y corren con `-p:EnableWindowsTargeting=true`. Lo de Windows (el Job Object, el PID, el usuario y la hora de inicio del servidor de un pipe, la UI) sólo se prueba en Windows; los marcos del cliente de pipe sí corren en macOS, por un socket Unix.

```bash
DOTNET_ROOT="$(brew --prefix dotnet@10)/libexec" "$(brew --prefix dotnet@10)/bin/dotnet" test Nu9ve.Core.Tests -p:EnableWindowsTargeting=true
```

## En una app

La app declara en `vendor/nu9ve-core.paths`:

```text
windows/Directory.Build.props
windows/Nu9ve.Core
windows/Nu9ve.WinUI
```

y referencia `vendor\nu9ve-core\windows\Nu9ve.WinUI\Nu9ve.WinUI.csproj`. Dentro de la copia, `Directory.Build.props` manda `bin/` y `obj/` a `vendor/.nu9ve-core-build/`. Así la copia queda intacta y `sync-core.sh --check` pasa. La app añade esa carpeta a su `.gitignore`.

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

Los errores son `EngineException`: los del motor tal como llegaron (`FromEngine`), y los del cliente con los códigos de la [§7](../contracts/nu9ve-engine-v1.md#7-códigos-de-error): `engine_unavailable` (no hay pipe, no acepta a tiempo o el registro está viejo), `peer_user` (el servidor no es el PID publicado o es de otro usuario), `timeout` y `connection_lost` (con `Dispatched` si la petición llegó entera: entonces se pregunta el estado, no se repite a ciegas), `invalid_response`, `request_too_large` y `response_too_large`. `engine_busy`, `response_timeout` y `timeout` no son «desconectado» ([§6.5](../contracts/nu9ve-engine-v1.md#65-ocupado-y-vencido-versión-menor-del-2026-12-07)). `CallOverAsync` hace lo mismo sobre un `Stream` ya conectado, para un motor falso en las pruebas.
