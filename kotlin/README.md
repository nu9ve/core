# Kotlin

Kotlin puro de JVM, sin Android, para las apps de Android de la suite. Es una compilación de Gradle propia: Java 17, Kotlin 2.5.0 y Gradle 9.8.1. Las versiones viven en [`gradle/libs.versions.toml`](gradle/libs.versions.toml).

| Módulo | Qué hace | Contrato |
| --- | --- | --- |
| `nu9ve-json` | `JsonValue`, el lector estricto (`parseJson`), los bytes canónicos (`canonicalBytes`), `digest`, los ids y el sobre de errores | [JSON v1](../contracts/nu9ve-json-v1.md) |
| `nu9ve-items` | `Items` (validar, leer carpetas y réplicas, juntar y resolver anotaciones), `ItemsWriter` (crear, actualizar, borrar con purga) y `PrivateFiles` (escritura atómica) | [Elementos v1](../contracts/nu9ve-items-v1.md) |
| `nu9ve-transcript` | `Transcript` (validar, forma normal y subtítulos) y `CaptionsView` | [Transcripción v1](../contracts/nu9ve-transcript-v1.md) |
| `nu9ve-sealed` | `Sealed` (sellar y abrir objetos en memoria, su cabecera y su id) y `Hkdf` | [Sellado v1](../contracts/nu9ve-sealed-v1.md) |
| `nu9ve-words` | `Words` (una llave en 12 a 24 palabras, leer lo que alguien teclea y la huella de seis) | [Palabras v1](../contracts/nu9ve-words-v1.md) |

Estado: escritos el 2026-12-22; compilan y sus pruebas pasan los ejemplos de los contratos. Falta de elementos 1.1: escribir réplicas (§3.2) y la fuente (§10).

## Usarlo en una app

1. Declara `kotlin` en `vendor/nu9ve-core.paths` y sincroniza.
2. En `settings.gradle.kts`: `includeBuild("vendor/nu9ve-core/kotlin")`.
3. En el módulo: `implementation("nu9ve.core:nu9ve-items")`, sin versión.

En una copia fijada, lo compilado va a `build/nu9ve-kotlin` de la app, porque un archivo de más dentro de la copia hace fallar `sync-core.sh --check`. Si Gradle o Kotlin dejan ahí `.gradle/` o `.kotlin/`, el gate de la app los borra antes de comprobar.

- **Sólo API de Java 17 que también esté en Android 12.** El compilador comprueba lo primero, no lo segundo: `HexFormat`, `InputStream.readAllBytes` y `Files.readString` no están.
- **El candado de `ItemsWriter`** es el de Java (`fcntl`), que no ve el `flock` de Swift y Rust. Todos los que escriben la carpeta de una app usan la misma pieza.

## Añadir un módulo

Una carpeta `nu9ve-<pieza>/` con su `build.gradle.kts` (sólo descripción y dependencias), su línea `include` en `settings.gradle.kts` y el paquete `nu9ve.<pieza>`. Lo común está en [`build.gradle.kts`](build.gradle.kts). Las pruebas leen los ejemplos de [`data/`](../data/README.md) por la propiedad `nu9ve.data`.

```bash
./gradlew test
```
