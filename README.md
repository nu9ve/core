# nu9ve/core

Lo que comparten las apps de nu9ve: contratos, datos comunes y el código común de Rust, Swift, C#, Kotlin y TypeScript. Aquí se **edita**; cada app lleva una **copia fijada** de lo que usa en `vendor/nu9ve-core/` y compila sin este repo.

| Para | Lee |
| --- | --- |
| Ver las reglas | [Contratos](contracts/README.md) |
| Hacer lo común: QA, instalar, firmar, Windows, MCP | [Guías](docs/README.md) |
| Usar el código | [Rust](rust/README.md), [Swift](swift/README.md), [Windows](windows/README.md), [Kotlin](kotlin/README.md), [TypeScript](ts/README.md) |
| Contribuir | [CONTRIBUTING](CONTRIBUTING.md) |

El remoto es `git@github.com:nu9ve/core.git`, privado por ahora: se abrirá.

## Qué hay aquí

| Carpeta | Qué guarda |
| --- | --- |
| [contracts/](contracts/README.md) | Contratos de toda la suite: ventana de Mac y de Windows, tema, interacción, controles, MCP, sonido, avisos, JSON, archivos, motor, registro, datos, artefactos, benchmarks, acciones, grabación, perfiles, dispositivo, volumen, agente, intercambio, exportar y pantallas |
| [brand/](brand/README.md) | Íconos de cada app en sus dos variantes (Bender y original), las marcas de nu9ve y de los Benders, su generador, y lo que toma una página web: los logos de Fractos y de nu9ve en SVG y los roles del tema en CSS |
| [data/](data/README.md) | Datos que varias apps prueban igual: vectores de tema y controles, ejemplos de cada contrato, vectores de audio, música y MIDI, y los de CPython |
| [docs/](docs/README.md) | Guías: cómo se hace lo común |
| [rust/](rust/README.md) | Workspace de crates `nu9ve-*` |
| [swift/](swift/README.md) | Paquete de Swift: shell de Mac, tema, sonido |
| [windows/](windows/README.md) | `Nu9ve.Core.Portable` (`net10.0`), `Nu9ve.Core` (Windows), `Nu9ve.WinUI` y `Nu9ve.Drawing` (dibujos con Direct2D), con sus pruebas, y el tema de instalador NSIS |
| [kotlin/](kotlin/README.md) | Para las apps de Android, casi todo Kotlin puro de JVM: JSON, elementos, transcripción, sellado, palabras y listas de dibujo, con su reproductor de `Canvas` |
| [ts/](ts/README.md) | Paquetes de TypeScript: la grabadora de listas de dibujo |
| [python/](python/README.md) | Programas de Python que una app corre como proceso aparte, con sus pruebas: el trabajador de separación de stems |
| [scripts/](scripts/) | `sync-core.sh` y su prueba, `check-boundary.sh`, `check-swift.sh`, `check-ts.sh`, `check-android.sh`, los generadores y validadores de ejemplos (`*-examples.py`, `py-vectors.py`), los ayudantes de Python y `nu9ve_screens.py`, el catálogo de pantallas con sus capturas y su visor ([pantallas v1](contracts/nu9ve-screens-v1.md)) |

**Qué no entra:** nada con el nombre o los tipos de una app (`nuun-*`, el motor de curado, el editor de SoundBender), y ninguna pieza con una sola copia que siga cambiando. Una pieza entra cuando dos apps la usan igual, o cuando nació genérica.

## Nombres

`core` es el nombre del repo, no el de lo que hay adentro:

- **Nada se llama sólo `core` o `Core`.** Un crate `core` taparía la biblioteca estándar de Rust. Todo lleva el prefijo de la organización: `nu9ve-json`, `Nu9veTheme`, `Nu9ve.Core`.
- En cada app, la copia va en **`vendor/nu9ve-core/`**, lejos del `core/` propio de la app.
- En los documentos se escribe `nu9ve/core` o «el core común», nunca «el core» a secas.

## Cómo lo usa una app

1. La app declara qué usa en `vendor/nu9ve-core.paths`, una ruta de este repo por línea:

   ```text
   # SoundBender
   contracts/macos-app-v1.md
   data/theme-vectors-v1.json
   rust/nu9ve-loudness
   ```

2. Fija un commit. El script busca el checkout en `--source`, en `NU9VE_CORE_REPO`, al lado de la app (`../core`) y en `~/code/ai/core`, en ese orden; una carpeta cuenta sólo si es `nu9ve/core`, no el `core/` propio de una app:

   ```bash
   ../core/scripts/sync-core.sh
   ```

   Copia esas rutas, más el propio script, y escribe `SOURCE` (repo, commit, fecha, rutas) y `MANIFEST.sha256`.

3. La app referencia la copia por ruta: `nu9ve-json = { path = "vendor/nu9ve-core/rust/nu9ve-json" }`, `.package(path: "vendor/nu9ve-core/swift")`, o un `ProjectReference` a `vendor\nu9ve-core\windows\…`.

4. En su `.gitattributes`, la app deja la copia sin conversión de fines de línea:

   ```text
   vendor/nu9ve-core/** -text
   ```

   Con `core.autocrlf=true`, Git en Windows saca el texto con CRLF, y `--check`, que compara bytes, falla aunque el contenido sea el mismo. `-text` sirve también para los binarios que pueda traer la copia (audio en `data/sound/`), cosa que `text eol=lf` no garantiza. Un `* text=auto eol=lf` en todo el repo también protege el texto. Si la copia ya salió con CRLF, `--check` lo dice y explica cómo sacarla otra vez.

5. Su gate corre la copia del script, que no necesita este repo:

   ```bash
   vendor/nu9ve-core/scripts/sync-core.sh --check
   ```

| Comando | Qué hace | Cuándo |
| --- | --- | --- |
| `sync-core.sh [<commit>]` | Fija ese commit (por omisión `HEAD`) | Al actualizar, en un cambio propio |
| `sync-core.sh --check` | La copia coincide con su manifiesto, no tiene archivos de más y cubre lo declarado; avisa si lo que usa la app cambió aquí | En el gate de cada cambio |
| `sync-core.sh --strict` | Además falla si lo que usa la app cambió aquí, o si no hay checkout para comparar | Antes de una release |
| `sync-core.sh --from <carpeta>` | Copia desde un checkout con cambios sin commitear, para probarlos en la app. La copia queda sucia y `--check` la rechaza | Sólo mientras se desarrolla |

La copia **no se edita**. Un arreglo va primero aquí, y después cada app sincroniza cuando le convenga.

**Otro repo con el mismo mecanismo.** Con `--repo <nombre>`, el script fija `vendor/nu9ve-<nombre>/` desde `vendor/nu9ve-<nombre>.paths`, para un repo de nu9ve que no es éste. Lo busca en `--source`, en `NU9VE_<NOMBRE>_REPO` (con los guiones como `_`), en `../<nombre>` y en `~/code/ai/<nombre>`, y reconoce su checkout por el archivo `.nu9ve-repo`, que dice `nu9ve/<nombre>`. Sin `--repo`, todo es del core.

## Cómo se trabaja

- **Aquí se editan las piezas comunes;** cada app las copia con `sync-core.sh` y no edita su copia. Un arreglo que pide una app se hace aquí, con su prueba, y la app vuelve a fijar en un cambio propio.
- **Las reglas para trabajar en este repo** están en [AGENTS](AGENTS.md).

## Pruebas

```bash
scripts/test-sync-core.sh
```

Crea un `nu9ve/core`, otro repo de prueba y una app desechables en una carpeta temporal y prueba los modos del script: copia íntegra, archivo editado, archivo no declarado, origen adelantado, commit viejo, copia sucia, rutas que no existen o salen del repo, rutas con espacios, dos repos en la misma app con `--repo` (búsqueda del checkout, variables, copia del core en la carpeta del otro). Corre con el bash 3.2 de macOS, en Linux y en Git Bash de Windows (probado en Windows 11 el 2026-11-16). En Windows, las apps lo corren en Git Bash, que viene con Git: no hay versión de PowerShell (decisión del usuario, 2026-11-16).

## Licencia

Todo el código y los documentos de este repo van bajo **MIT o Apache-2.0, a elección de quien los use** ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)), igual que los crates (`license = "MIT OR Apache-2.0"`) y los paquetes de .NET. Las dependencias de Rust se revisan con `cargo-deny` ([`rust/deny.toml`](rust/deny.toml)): sólo licencias permisivas, y MPL-2.0 únicamente como excepción por crate. Las fuentes de los íconos son OFL-1.1 y no viven en el repo ([brand](brand/README.md)).

Los nombres nu9ve y Fractos, los de cada app y sus logotipos e íconos son marcas. La licencia cubre el código, los contratos y el generador de [brand](brand/README.md), no el uso de esas marcas para identificar otro producto (Apache-2.0 §6 lo dice igual). Quien haga un fork le pone su nombre y su ícono.

Las contribuciones se aceptan bajo la misma licencia, con DCO (`git commit -s`), sin CLA: [cómo contribuir](CONTRIBUTING.md).
