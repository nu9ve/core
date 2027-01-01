# Versiones nuevas v1

Estado: **propuesta** (2026-12-27). Cómo se entera una app de que hay una versión nueva de sí misma, cuándo lo dice y qué no hace. Bajarla y ponerla queda para una versión menor.

**Debe** es obligatorio. **Conviene** es lo recomendado.

## 1. La lista

Una dirección `https` fija por app y sistema, pública, que responde 200 con el sobre de la suite:

```json
{"ok":true,"data":{"product":"demo","releases":[{"version":"1.2.0","platform":"macos","arch":"arm64","build_date":"2027-01-10","minimum_system":"14.0","size":52428800,"sha256":"…","published_at":"2027-01-10T18:00:00Z"}]}}
```

- La app sólo lee `version`, `platform`, `arch`, `build_date` y `minimum_system`. Las claves que no conoce se ignoran. `arch` y `minimum_system` pueden faltar o ser `null`: la versión sirve en cualquiera.
- **Debe** rechazar entera una lista de más de 1 MiB, que no sea ese sobre o que sea de otro `product`. Una fila mal escrita se salta; las demás valen.

## 2. Qué versión es nueva

- Una versión se compara si son de uno a cuatro números separados por puntos, cada uno de hasta nueve cifras. Lo que falta es cero: `1.2` es `1.2.0`. Con cualquier otra cosa (`1.3.0-beta`) la fila se salta: una versión preliminar no se anuncia.
- Se elige la mayor de este sistema, cuya `arch` sea la del equipo o `universal`, y cuyo `minimum_system` no pase del sistema instalado.
- **Debe** avisar sólo si es mayor que la instalada. Nunca ofrece volver atrás.

## 3. Cuándo se pregunta

- **Debe** preguntar sola como mucho una vez cada 24 horas: al abrir la app y al volver a ella. Una consulta que falla no cuenta, no dice nada y no se repite antes de una hora.
- **Debe** poder preguntar cuando la persona lo pide, desde el menú de la app, y entonces decir siempre qué pasó: hay una, ya tienes la última o no se pudo.
- **Debe** haber un ajuste para no preguntar sola. Una copia de QA nunca pregunta sola.
- **Debe** ser una petición igual para todos: sin versión instalada, licencia, cuenta, equipo, idioma ni cookies, y sin seguir redirecciones.

## 4. Cómo se avisa

- Un aviso dentro de la ventana que no detiene nada, con tres respuestas: **bajarla**, **después** (vuelve a los tres días) y **omitir esta versión** (no vuelve hasta que haya otra mayor).
- **Debe** abrir la página de descargas de la app, que es fija: la lista no dice a dónde ir.
- **Debe** decir antes de bajar lo que cambia para esa persona; por ejemplo, que esa versión es posterior a lo que cubre su licencia.
- **No debe** bajar, poner ni reiniciar nada sin que la persona lo pida.
- Lo que se recuerda (última consulta, versión encontrada, omitida, hasta cuándo esperar y el ajuste) es de la máquina, junto a los datos de la app. Si no se puede leer, se empieza de cero.

## 5. Ejemplos

[`data/updates-examples-v1.json`](../data/updates-examples-v1.json): comparaciones de versiones, listas con la versión elegida para un equipo y cuándo se avisa. En Swift, el módulo `Nu9veUpdates`; en C#, `Nu9ve.Updates` (en `Nu9ve.Core.Portable`).
