# nu9ve-settings

Los [ajustes en cascada](../../contracts/nu9ve-settings-v1.md): un ajuste que vale distinto en un clip, un proyecto, un perfil, una app o la máquina, resuelto de la capa más específica a la menos, con la capa de la que salió. Tiene las mismas reglas que `Nu9veSettings` en Swift y que la referencia, `scripts/settings-examples.py`.

- `split_key` separa una clave en su base y su calificador (`models.asr@es`); `CATALOG` y `catalog` dan las claves de la suite con su tipo y su valor por omisión.
- `read_layer(bytes)` lee un archivo de capa: las entradas que cuentan, los problemas de las demás (`bad_key`, `bad_value`) y el problema del archivo entero (`too_large`, `not_json`, `unknown_contract`…), con el que cuenta como ausente. `layer(values)` hace lo mismo con el objeto `values` que una app guarda en su proyecto.
- `read_layers(carpeta, app, perfil)` lee las capas de §1 de la más específica a la menos; `layer_file` y `layer_files` dan sus rutas.
- `resolve(capas, clave, calificadores)` da `Resolved { layer, key, value }`, con el valor por omisión del catálogo al final; `keys_under` lista las claves bajo un prefijo.
- `write(carpeta, archivo, cambios)` toma `settings.lock`, relee, cambia sólo esas entradas (`null` borra), conserva lo demás y escribe atómicamente con `0600`. No escribe entradas con problema ni reescribe un archivo con problema.
- `directory_for` y `directory` resuelven la carpeta de §1, con `NU9VE_SETTINGS_DIR` y la raíz de QA, en macOS y en Windows.

## Fijar y verificar

```text
rust/nu9ve-settings
rust/nu9ve-fs
```

Desde `rust/`: `cargo test --locked -p nu9ve-settings`, que pasa `data/settings-examples-v1.json` caso por caso y prueba el escritor en una carpeta temporal, y `cargo clippy --locked -p nu9ve-settings --all-targets -- -D warnings`.
