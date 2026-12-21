# brand

Los íconos de la suite, según [nu9ve-icon-v1](../contracts/nu9ve-icon-v1.md): uno **Bender** (por omisión, futurista) y uno **original** (el throwback de cada app) por app, más las marcas de nu9ve y de los Benders.

![Bender](preview-bender.png)

![Originales](preview-original.png)

## Qué hay aquí

| Carpeta | Qué guarda |
| --- | --- |
| `preview-bender.png`, `preview-original.png` | Vista previa de todos |
| `icons/` | Lo generado, sólo en tu máquina (fuera de git): `<clave>/bender/` y `<clave>/original/` con SVG, PNG 1024, `AppIcon.icns` (sólo en macOS), `app.ico`, y en el Bender los favicons, la plantilla de la barra de menús, la marca de la barra de título (`mark.*`) y los logos del MSIX (`msix/`) |
| `scripts/` | `make-icons.py` (el que se corre), `bender_icons.py` (chasis y glifos), `original_icons.py` (los originales) y `text_paths.py` (texto como trazados) |
| `web/` | Lo que una página web toma de Fractos y de nu9ve, y sí se guarda: `<marca>/mark.svg` (el ícono) y `<marca>/logo.svg` (el logotipo, con el nombre escrito), del color del texto; `theme.css`, los roles del [tema](../contracts/nu9ve-theme-v1.md#2-roles-de-color) como variables CSS para cada marca de `brands.json`, en claro, oscuro y Alto según el sistema |
| `sources/` | Lo que viene de fuera, todo de `nu9ve.xyz`, su dueño: `fracto.svg`, el cristal de Fractos, y `fractos-logo.svg`, su logotipo; `n9v.png`, el 9 del MNIST de nu9ve, y `nu9vexyz.png`, su logotipo en letra gótica |
| `fonts.json` | Las fuentes OFL de los textos, fijadas a un commit de `google/fonts` y a su sha256. Se bajan una vez a la caché del usuario (`~/Library/Caches/nu9ve/brand-fonts` en macOS, `%LOCALAPPDATA%\nu9ve\brand-fonts` en Windows, o `NU9VE_BRAND_FONTS`) y `scripts/text_paths.py` las convierte en trazados |

Las claves son `nuun`, `nove`, `stalker`, `soundbender`, `fractos`, `clipper`, `curado`, `neuf`, `kyu`, `nu9ve` y `benders`. Fractos y `benders` no tienen original.

## Cómo lo usa una app

Ningún repo guarda lo generado: cada app genera lo suyo al empaquetar, desde su copia fijada del generador ([§4](../contracts/nu9ve-icon-v1.md#4-archivos)).

1. Declara en `vendor/nu9ve-core.paths` el contrato y el generador, y vuelve a fijar el core:

   ```text
   contracts/nu9ve-icon-v1.md
   brand/scripts
   brand/sources
   brand/fonts.json
   ```

2. En su paso de empaquetado, genera hacia una carpeta fuera de git y toma de ahí el ícono:

   ```bash
   python3 -I vendor/nu9ve-core/brand/scripts/make-icons.py kyu --out build/icons
   ```

   Usa `build/icons/kyu/bender/AppIcon.icns` (o `app.ico` y `msix/` en Windows) como ícono del paquete y el original como recurso. En Windows: `py -3 -I vendor\nu9ve-core\brand\scripts\make-icons.py kyu --out build\icons`, o `scripts\windows\make-icons.ps1 -App kyu -Out build\icons` de la copia fijada. Cuando vuelve a fijar el core, la siguiente build sale con los íconos al día.
3. Ofrece Apariencia → Ícono y lo aplica con `AppIconSwitcher` (`NuMacShell`) o `AppIconStyle.IcoPath` (`Nu9ve.Core`), como dice el [contrato §6](../contracts/nu9ve-icon-v1.md#6-cómo-se-aplica).

La Mac que empaqueta necesita `rsvg-convert` y `magick` (`brew install librsvg imagemagick`), Pillow y fontTools. Un PC con Windows (o Linux) necesita sólo Python 3 con Pillow, fontTools y `resvg-py` (`py -3 -m pip install Pillow fontTools resvg-py`), y genera todo menos `AppIcon.icns`, los PDF de la marca y las hojas de vista previa, que son de la Mac ([nu9ve-icon-v1 §4](../contracts/nu9ve-icon-v1.md#4-archivos)). Desde la copia fijada el generador no escribe nada dentro de ella, así que `sync-core.sh --check` sigue en verde.

## Cómo lo usa una página web

Con los logos de verdad, nunca los glifos Bender, que son de los íconos de las apps:

| Marca | Ícono (`mark.svg`) | Logotipo (`logo.svg`) |
| --- | --- | --- |
| Fractos | El cristal | El cristal con «fractos» escrito |
| nu9ve | El 9 del MNIST | «nu9ve.xyz» en su letra gótica |

Donde se escribe el nombre va el logotipo; el ícono va solo, sin el nombre al lado (el de una app en una lista, una loseta). Los cuatro son SVG en texto, para ponerlos en línea, y toman el color del texto (`currentColor`). Los de nu9ve llevan su PNG como imagen `data:`: la página admite `img-src data:` en su CSP.

Sin JavaScript ni otra receta de color: la página declara `brand/web` en `vendor/nu9ve-core.paths`, pone el CSS en su `<style>` y los logos en línea, y sus estilos leen sólo los roles (`var(--surface)`, `var(--accent)`, `var(--on-accent)`, `var(--radius-control)`…):

```html
<html lang="es" data-brand="nu9ve">
<style>/* brand/web/theme.css */ body{background:var(--canvas);color:var(--ink)}</style>
<header role="img" aria-label="nu9ve"><!-- brand/web/nu9ve/logo.svg --></header>
```

`data-brand` elige la marca; sin él vale la primera de `brands.json`. Claro u oscuro, y Alto si el sistema pide más contraste, cambian solos con `prefers-color-scheme` y `prefers-contrast`.

Una marca nueva en la web es su clave y su color base en claro y en oscuro en `brands.json`, sus dos logos en `make-web.py`, y volver a escribir:

```bash
python3 -I brand/scripts/make-web.py
```

```bash
NU9VE_WRITE_WEB_THEME=1 swift test --package-path swift --filter WebTheme
```

El CSS lo escribe la receta de `Nu9veTheme`. `scripts/check-swift.sh` falla si el CSS o los logos no son los que dan sus fuentes.

## Regenerar

```bash
python3 -I brand/scripts/make-icons.py
```

Genera todas en `brand/icons/` (fuera de git) y rehace la vista previa, que sí se sube. Es determinista: sin cambios de diseño, los mismos bytes.

Hace falta macOS, `rsvg-convert` y `magick` (`brew install librsvg imagemagick`), `iconutil`, Pillow y fontTools. Las fuentes ([§7](../contracts/nu9ve-icon-v1.md#7-fuentes)) se bajan solas la primera vez, con red. Un cambio de diseño va en los scripts, nunca a mano en un archivo de `icons/`, y su commit pone al día el estado.
