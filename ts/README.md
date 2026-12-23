# TypeScript

Paquetes de TypeScript sin dependencias al correr. Una app los usa por su copia fijada: declara `ts/<paquete>` en `vendor/nu9ve-core.paths`, sincroniza y lo importa por ruta o como paquete de su workspace. Se distribuyen como código fuente: los compila quien los usa.

| Paquete | Qué hace | Estado |
| --- | --- | --- |
| [`nu9ve-draw-list`](nu9ve-draw-list) | La grabadora de la [lista de dibujo](../contracts/nu9ve-draw-list-v1.md): `DrawListRecorder`, un contexto 2D de canvas que no pinta sino que emite la lista, con `DrawListPath` en lugar de `Path2D`. No usa el DOM: corre en un navegador, en Bun y en un motor de JavaScript suelto, como JavaScriptCore | Emite la lista exacta de los 12 ejemplos |

```ts
import { DrawListPath, DrawListRecorder } from 'nu9ve-draw-list';

const recorder = new DrawListRecorder();
recorder.begin();
recorder.fillStyle = '#d84315';
recorder.arc(50, 50, 40, 0, 2 * Math.PI);
recorder.fill();
const list = recorder.end(); // Float32Array; vale hasta el siguiente begin()
```

- **Una grabadora, muchos cuadros:** guarda su memoria entre uno y otro. `end()` da una vista de ella, así que se copia o se usa antes de volver a empezar.
- **Un código que ya dibuja en canvas sirve sin cambios** si recibe el contexto. Si crea `Path2D` por su cuenta, fuera del navegador se pone `globalThis.Path2D = DrawListPath`; no lee texto de SVG.
- **Lo que la lista no puede decir, falla:** texto, imágenes, patrones, sombras, filtros, mezclas, un color que no es hexadecimal ni `rgb()`, un octavo recorte a la vez y `clearRect` después de pintar.
- **La misma entrada da los mismos bytes** en cualquier motor, siempre que quien dibuja no traiga diferencias en sus números: redondea su propia trigonometría a 11 decimales.

## Probar

`scripts/check-ts.sh` corre los tipos, las pruebas y los ejemplos; pide [Bun](https://bun.sh). Dependencias sólo para desarrollo, fijadas en `bun.lock`: `typescript` (Apache-2.0) y `@types/bun` (MIT).

**Un ejemplo nuevo** se escribe en `examples/drawings.ts` como llamadas de canvas; después `bun examples/write.ts` graba su lista en `data/` y `python3 -I scripts/draw-list-examples.py` pinta su imagen. Los reproductores lo prueban sin más cambios.
