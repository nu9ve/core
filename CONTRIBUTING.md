# Contribuir

Se aceptan contribuciones: arreglos, pruebas, documentos y piezas nuevas que sigan las reglas de [AGENTS](AGENTS.md) (prefijo `nu9ve-`, nada con el nombre o los tipos de una app, pruebas en Rust, Swift y C# donde aplique).

## Licencia de lo que aportas

Lo que aportas entra bajo la misma licencia que el resto del repo: **MIT o Apache-2.0, a elección de quien lo use** ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). No hay CLA.

## Developer Certificate of Origin (DCO)

Cada commit lleva una línea `Signed-off-by` con tu nombre y tu correo. Con ella certificas el [Developer Certificate of Origin 1.1](https://developercertificate.org/): que tienes derecho a aportar ese cambio bajo la licencia del repo. Git la agrega solo:

```bash
git commit -s
```

Un commit sin esa línea no se integra. Para firmar commits que ya hiciste: `git rebase --signoff main`.

## Cómo

1. Abre un issue antes de un cambio grande, para acordar el enfoque.
2. Corre las pruebas de lo que tocas antes de mandar el cambio (ver [Pruebas](README.md#pruebas) y el README de cada carpeta). El CI corre sólo a mano.
3. Un pull request por cambio, con un mensaje que diga qué pieza cambia y si rompe algo.

Los documentos están en español.
