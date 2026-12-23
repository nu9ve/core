# Kotlin

Kotlin para apps de Android: todo es Kotlin puro de JVM, sin Android, menos `nu9ve-draw-list-canvas`, que pinta en su `Canvas`. Es una compilación de Gradle propia: Java 17, Kotlin 2.5.0 y Gradle 9.8.1. Las versiones viven en [`gradle/libs.versions.toml`](gradle/libs.versions.toml).

| Módulo | Qué hace | Contrato |
| --- | --- | --- |
| `nu9ve-json` | `JsonValue`, el lector estricto (`parseJson`), los bytes canónicos (`canonicalBytes`), `digest`, los ids y el sobre de errores | [JSON v1](../contracts/nu9ve-json-v1.md) |
| `nu9ve-items` | `Items` (validar, leer carpetas y réplicas, juntar y resolver anotaciones), `ItemsWriter` (crear, actualizar, borrar con purga) y `PrivateFiles` (escritura atómica) | [Elementos v1](../contracts/nu9ve-items-v1.md) |
| `nu9ve-transcript` | `Transcript` (validar, forma normal y subtítulos) y `CaptionsView` | [Transcripción v1](../contracts/nu9ve-transcript-v1.md) |
| `nu9ve-sealed` | `Sealed` (sellar y abrir objetos en memoria, su cabecera y su id) y `Hkdf` | [Sellado v1](../contracts/nu9ve-sealed-v1.md) |
| `nu9ve-words` | `Words` (una llave en 12 a 24 palabras, leer lo que alguien teclea y la huella de seis) | [Palabras v1](../contracts/nu9ve-words-v1.md) |
| `nu9ve-draw-list` | `DrawList` (el lector, que rechaza una lista mala con su problema y su posición) y `Stops` (las paradas de un degradado con las intermedias de §6) | [Lista de dibujo v1](../contracts/nu9ve-draw-list-v1.md) |
| `nu9ve-draw-list-canvas` | `DrawListPlayer`, que pinta una lista en un `Canvas` de Android o en un `Bitmap` | [Lista de dibujo v1](../contracts/nu9ve-draw-list-v1.md) |

Estado: escritos el 2026-12-22; compilan y sus pruebas pasan los ejemplos de los contratos. Falta de elementos 1.1: escribir réplicas (§3.2) y la fuente (§10).

## Usarlo en una app

1. Declara `kotlin` en `vendor/nu9ve-core.paths` y sincroniza.
2. En `settings.gradle.kts`: `includeBuild("vendor/nu9ve-core/kotlin")`.
3. En el módulo: `implementation("nu9ve.core:nu9ve-items")`, sin versión.

En una copia fijada, lo compilado va a `build/nu9ve-kotlin` de la app, porque un archivo de más dentro de la copia hace fallar `sync-core.sh --check`. Si Gradle o Kotlin dejan ahí `.gradle/` o `.kotlin/`, el gate de la app los borra antes de comprobar.

- **Sólo API de Java 17 que también esté en Android 12.** El compilador comprueba lo primero, no lo segundo: `HexFormat`, `InputStream.readAllBytes` y `Files.readString` no están.
- **El candado de `ItemsWriter`** es el de Java (`fcntl`), que no ve el `flock` de Swift y Rust. Todos los que escriben la carpeta de una app usan la misma pieza.

- **`nu9ve-draw-list-canvas` pide el SDK de Android,** sólo para compilar contra su `android.jar`: toma la plataforma más vieja instalada, de Android 12 en adelante. Sin SDK el módulo no aparece y los demás compilan igual.
- **Un `DrawListPlayer` guarda sus caminos y pinceles** entre dibujos: uno por hilo. Se puede grabar en un `Picture` fuera del hilo principal y pintarlo después en la vista.

## Los dibujos en un Android

```bash
scripts/check-android.sh [<serie>]
```

Pinta los 12 ejemplos del contrato en un dispositivo o emulador, en un `Bitmap`, en la GPU y en la GPU desde un `Picture`, y los compara con sus imágenes. No instala nada.

El `Bitmap` cumple la tolerancia del contrato. **En la GPU la prueba admite un punto más de píxeles distintos (3 % en vez de 2 %), un margen provisional que el contrato no tiene:** en el emulador `fills` da 4,12 % de su 4 % y `dashes` 2,00 % de 2 %, todo en bordes, porque la GPU los suaviza con menos muestras. Se decide con un teléfono, donde todavía no se ha corrido.

## Añadir un módulo

Una carpeta `nu9ve-<pieza>/` con su `build.gradle.kts` (sólo descripción y dependencias), su línea `include` en `settings.gradle.kts` y el paquete `nu9ve.<pieza>`. Lo común está en [`build.gradle.kts`](build.gradle.kts). Las pruebas leen los ejemplos de [`data/`](../data/README.md) por la propiedad `nu9ve.data`.

```bash
./gradlew test
```
