# Versiones nuevas v1

Estado: **propuesta** (2026-12-27; las releases de GitHub, §1.1, el 2027-01-02). Cómo se entera una app de que hay una versión nueva de sí misma, cuándo lo dice y qué no hace. Bajarla y ponerla queda para una versión menor.

**Debe** es obligatorio. **Conviene** es lo recomendado.

## 1. La lista

La app lee una de dos: la lista de su servicio, que es ésta, o [las releases de su repo en GitHub](#11-las-releases-de-github). Lo demás (§2 a §4) es igual.

Una dirección `https` fija por app y sistema, pública, que responde 200 con el sobre de la suite:

```json
{"ok":true,"data":{"product":"demo","releases":[{"version":"1.2.0","platform":"macos","arch":"arm64","build_date":"2027-01-10","minimum_system":"14.0","size":52428800,"sha256":"…","published_at":"2027-01-10T18:00:00Z"}]}}
```

- La app sólo lee `version`, `platform`, `arch`, `build_date` y `minimum_system`. Las claves que no conoce se ignoran. `arch` y `minimum_system` pueden faltar o ser `null`: la versión sirve en cualquiera.
- **Debe** rechazar entera una lista de más de 1 MiB, que no sea ese sobre o que sea de otro `product`. Una fila mal escrita se salta; las demás valen.

### 1.1. Las releases de GitHub

Para una app abierta. La app pone el dueño, el repo y su `product`. Sirve igual con una release por sistema, cada una con su versión y su tag, que con los dos sistemas en una.

**La lista.** `GET https://api.github.com/repos/<dueño>/<repo>/releases?per_page=100`, sin sesión. No `releases/latest`: la última puede ser la del otro sistema.

- **Debe** saltar los borradores (`draft`) y las previas (`prerelease`).
- De cada release cuenta sólo el manifiesto de este sistema ([prácticas §2.2](../docs/practices.md#22-publicar-una-release)), `<product>-<versión>-<platform>.json`, ya subido (`state` es `uploaded`) y con su `digest`. Si no lo trae, esa release no existe para esta app. El tag no decide nada.
- **La versión es la del nombre del manifiesto.** El campo `version` no basta: el de Windows puede traer tres cifras y dejar la cuarta en `build`.
- **Debe** rechazar entera una respuesta de más de 4 MiB o que no sea una lista. Una fila mal escrita se salta.

**El manifiesto.** Dice lo que la lista no: `arch`, `minimum_system` y `build_date`. Se piden de la versión mayor a la menor, hasta la primera que sirva en este equipo y **como mucho cinco**. Si ninguna de las cinco sirve, no hay versión nueva. Uno que no se pudo bajar hace fallar la consulta entera: no se puede decir «ya tienes la última».

- Se baja de `https://github.com/<dueño>/<repo>/releases/download/<tag>/<nombre>`, una dirección que arma la app: la de la lista no se usa. Un tag con algo más que letras, cifras y `. _ + -` se salta.
- **GitHub redirige esa descarga, y es la única redirección que se sigue:** una sola vez, a una dirección `https` de `githubusercontent.com`, con la misma petición sin datos de nadie. Cualquier otra es un fallo.
- **Debe** comprobar que el SHA-256 de lo que llegó es el `digest` que dio la lista. Por eso no importa a dónde lleve la redirección: nadie ahí puede cambiar lo que dice el manifiesto.
- Vale si es de este `product` y esta `platform`, su `version` o su `build` es la versión del nombre, y el archivo que nombra (`file`) está en esa misma release. Si no, se salta, igual que uno de más de 64 KiB.

**El límite de GitHub** es de 60 consultas por hora y por dirección de red, compartidas con quien esté en la misma. Pasarlo (403 o 429) es una consulta que falla, como las de §3.

**Lo que esto pide de quien publica:**

- La versión del nombre es la misma que la app dice de sí misma, **con las mismas cifras.** Una app de Windows que se publica como `1.2.0.7` y dice ser la `1.2.0` avisaría siempre de la que ya tiene.
- El dueño y el repo quedan dentro de cada copia instalada. Si el repo cambia de nombre, GitHub redirige la lista, la app no la sigue y las copias de antes dejan de avisar.
- Sólo se ven las últimas 100 releases, contando las dos plataformas.

## 2. Qué versión es nueva

- Una versión se compara si son de uno a cuatro números separados por puntos, cada uno de hasta nueve cifras. Lo que falta es cero: `1.2` es `1.2.0`. Con cualquier otra cosa (`1.3.0-beta`) la fila se salta: una versión preliminar no se anuncia.
- Se elige la mayor de este sistema, cuya `arch` sea la del equipo o `universal`, y cuyo `minimum_system` no pase del sistema instalado.
- **Debe** avisar sólo si es mayor que la instalada. Nunca ofrece volver atrás.

## 3. Cuándo se pregunta

- **Debe** preguntar sola como mucho una vez cada 24 horas: al abrir la app y al volver a ella. Una consulta que falla no cuenta, no dice nada y no se repite antes de una hora.
- **Debe** poder preguntar cuando la persona lo pide, desde el menú de la app, y entonces decir siempre qué pasó: hay una, ya tienes la última o no se pudo.
- **Debe** haber un ajuste para no preguntar sola. Una copia de QA nunca pregunta sola.
- **Debe** ser una petición igual para todos: sin versión instalada, licencia, cuenta, equipo, idioma ni cookies, y sin seguir redirecciones, salvo la de [§1.1](#11-las-releases-de-github). Lo que se pide tampoco depende de la versión instalada: de GitHub se lee el manifiesto de la mayor aunque ya se tenga.

## 4. Cómo se avisa

- Un aviso dentro de la ventana que no detiene nada, con tres respuestas: **bajarla**, **después** (vuelve a los tres días) y **omitir esta versión** (no vuelve hasta que haya otra mayor).
- **Debe** abrir la página de descargas de la app, que es fija: la lista no dice a dónde ir.
- **Debe** decir antes de bajar lo que cambia para esa persona; por ejemplo, que esa versión es posterior a lo que cubre su licencia.
- **No debe** bajar, poner ni reiniciar nada sin que la persona lo pida.
- Lo que se recuerda (última consulta, versión encontrada, omitida, hasta cuándo esperar y el ajuste) es de la máquina, junto a los datos de la app. Si no se puede leer, se empieza de cero.

## 5. Ejemplos

[`data/updates-examples-v1.json`](../data/updates-examples-v1.json): comparaciones de versiones, listas con la versión elegida para un equipo, cuándo se avisa y, en `github`, lo que responde GitHub con la versión elegida y los manifiestos que se piden. Esa parte la escribe [`scripts/updates-examples.py`](../scripts/updates-examples.py), que es también la referencia de §1.1. En Swift, el módulo `Nu9veUpdates`; en C#, `Nu9ve.Updates` (en `Nu9ve.Core.Portable`); en Rust, el crate [`nu9ve-updates`](../rust/nu9ve-updates), que sólo lee GitHub.
