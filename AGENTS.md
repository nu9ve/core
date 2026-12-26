# Trabajar en nu9ve/core

Repo común de la suite nu9ve: contratos, datos y piezas de Rust, Swift, C#, Kotlin y TypeScript. Empieza por el [README](README.md).

- Aquí se edita lo compartido; las apps sólo lo copian con `scripts/sync-core.sh`. Nunca edites una copia en `vendor/nu9ve-core/` de una app: el arreglo va aquí y la app sincroniza.
- Nada con el nombre, los tipos o las rutas de una app. Las apps se pasan como parámetro (`Storage.Configure("nuun", …)`). Tampoco en los documentos: un contrato dice la regla, no quién la cumple.
- Todo lleva el prefijo `nu9ve-` (`Nu9ve` en Swift y C#). Ningún crate, módulo o paquete se llama sólo `core`.
- Los documentos dicen el estado de hoy, sin bitácora: la historia está en git, y el mensaje de cada commit dice qué pieza cambió y si rompe algo. Un contrato cambia sólo cuando cambia su regla; uno que rompe sube de versión (`-v2`) y las dos conviven mientras las apps migran.
- Este repo habla sólo de sí mismo: ni el estado de las apps, ni sus decisiones, ni enlaces a repos privados, porque es público.
- Una pieza entra cuando dos apps la usan igual o nació genérica. Mudar una pieza es un cambio propio, sin mezclarlo con otro trabajo; la app de origen deja un enlace y su primera copia fijada en el mismo paso.
- Corre `scripts/test-sync-core.sh` al tocar el script. Las pruebas de Rust (`cargo test`, `clippy -D warnings`), Swift (`scripts/check-swift.sh`), C# (`dotnet test windows/Nu9ve.Core.Portable.Tests` en cualquier sistema, y `dotnet test windows/Nu9ve.Core.Tests -p:EnableWindowsTargeting=true` también en la Mac), Kotlin (`kotlin/gradlew -p kotlin test`, con JDK 17 o posterior, y `scripts/check-android.sh` con un dispositivo o emulador al tocar lo que pinta en Android), TypeScript (`scripts/check-ts.sh`, con Bun) y Python (`python3 -I python/<pieza>/test_*.py`) corren aquí, en los sistemas que cada pieza soporta; las apps prueban que la usan bien. `scripts/check-boundary.sh` comprueba que el código no nombre una app.
- Rust: `edition = "2024"`, el toolchain de `rust/rust-toolchain.toml`, que también debe pasar con `rust-version = "1.89"`; dependencias fijadas y anotadas, y licencias aptas para un binario cerrado (`cargo-deny`), porque alguna app puede venderse.
- CI sólo a mano (`workflow_dispatch`): las pruebas se corren en local antes de cada commit.
- Los documentos están en español mientras el usuario no decida otra cosa.
- El remoto es `nu9ve/core` en GitHub, público: lo que subes lo ve cualquiera. No subas ni publiques sin que el usuario lo pida. Git directo; `git pull --rebase` antes de cada commit.
- Commits y PRs: el autor es el usuario. Sin `Co-Authored-By` de Claude ni de ningún agente, y sin líneas de «generado con».
