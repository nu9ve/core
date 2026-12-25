# nu9ve-sound

Los sonidos de interfaz de la suite, sintetizados en Rust: el camino B de [`nu9ve-sound-v1`](../../contracts/nu9ve-sound-v1.md) §4, y el exportador del paquete de archivos del camino A. Es un puerto de `SoundEngine` de `Nu9veSound` (Swift): 10 voces, 26 gestos, estéreo a 48 kHz, receta 3. No abre el audio: reproducir, silenciar y decidir qué suena son de cada plataforma.

Fija `rust/nu9ve-sound` con `rust/nu9ve-json` (y `data` si corres sus pruebas). La biblioteca usa sólo la estándar; `nu9ve-json` y `serde_json` son del exportador.

## API

```rust
use nu9ve_sound::{SoundControls, SoundGesture, SoundHint, SoundMetrics, SoundTheme, prepare, render, target};

prepare(SoundTheme::Win99);                                   // la sala y el ruido de la voz, antes del primer clic
let hint = SoundHint { direction: 1, ..Default::default() };  // también `pan` y `duration_ms`
let sound = render(SoundGesture::Tab, SoundTheme::Win99, 0, SoundControls::default(), hint, true);
let wav = sound.to_wav();                                     // o sound.left y sound.right, f32 a 48 kHz
let measured = SoundMetrics::measure(&sound, None);           // loudness, true_peak, duration_ms, centroid…
let goal = target(SoundGesture::Tab);                         // loudness y true_peak_max
```

- `render` da las mismas muestras con los mismos argumentos. Las variantes no se acaban; `normalized: false` lo da sin la ganancia de la tabla (`gain`).
- `code()` y `from_code()` son los nombres del contrato (`toggleOn`, `win99`); `ALL`, todos en orden.
- `RECIPE_VERSION` es la de `data/sound/web-reference-v3.json`.

## Exportador

```
cargo run --release -p nu9ve-sound --bin nu9ve-sound-export -- <carpeta> [--voices a,b] [--gestures a,b] [--variants N] [--commit C]
```

Sin opciones escribe todo: 900 archivos, 225 MB. Una app exporta sólo sus voces y sus gestos.

- **Nombres**, los de `SoundRecipe.PackPath` (`Nu9ve.Core.Portable`): `<voz>/<gesto>-<n>.wav` con `n` desde 0 (3 variantes si no se dice otra cosa), y para `tab` y `nav` también `<gesto>-1-<n>.wav` y `<gesto>+1-<n>.wav`. La receta no da dirección a `nav`: sus tres archivos son iguales.
- **Formato:** PCM de 16 bits, sin dither.
- **`manifest.json`:** versión de receta, motor, versión y commit (si se da `--commit`), formato, y por archivo su voz, gesto, dirección, variante, cuadros, sonoridad y pico verdadero medidos sobre los 16 bits, y su SHA-256.
- Dos exportaciones iguales dan los mismos bytes. Un archivo que pasa en 1.5 el objetivo o el pico de su gesto detiene la exportación.
- Lo hace todo en una carpeta temporal al lado y lo mueve al final, el manifiesto el último. Sólo reemplaza lo que nombra el manifiesto de una exportación anterior; si en el lugar de un archivo hay otro ajeno, no escribe nada. Nunca borra: lo que una exportación anterior dejó y ésta no escribe se queda, y lo dice.

## Verificación

`cargo test --release -p nu9ve-sound` corre todo; sin `--release`, una muestra.

- **La referencia:** las 520 celdas medidas del motor de la web, con las tolerancias de `SoundEngineTests` (2.5 LU de sonoridad y 0.1 de correlación). Pico, duración, centroide y bandas no tienen tolerancia allá ni aquí; con `--nocapture` la prueba imprime la mayor desviación de cada medida.
- **El motor Swift, por sus medidas:** la tabla de niveles se calibró con él (5 variantes de cada una de las 260 combinaciones, redondeada a centésimas). Medida otra vez con este puerto, sale la misma en las 260, dentro de ese redondeo.
- **El paquete:** nombres, cabecera, hashes, medidas, bytes iguales dos veces, y cada archivo bajo su objetivo y su pico con la tolerancia de 1.5. La tabla se calibra sin dirección y sobre cinco variantes, así que una toma suelta puede quedar por debajo: hasta 3.5 LU en `tab` y `nav` de `nora94`.

**Sin verificar:** nadie lo ha escuchado. Tampoco se ha comparado muestra por muestra con la salida de Swift, que no corre en Windows; las transformadas y las sumas de `Accelerate` redondean distinto, así que no se espera igualdad bit a bit. Los bytes son iguales entre corridas en un mismo sistema; entre sistemas o versiones de Rust no se ha probado, porque `sin`, `exp` y `pow` son los de cada plataforma.
