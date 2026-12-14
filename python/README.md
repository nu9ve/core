# Python

Programas que una app corre con un Python que no es suyo, como proceso aparte. Una app los fija igual que el resto (`python/nu9ve-stems-worker` en su `vendor/nu9ve-core.paths`) y los corre desde su copia, o los embebe y los escribe en su caché. Corren con `python3 -I`, y sus pruebas, con la biblioteca estándar: ninguna necesita los paquetes pesados que usan.

| Carpeta | Qué es | Contrato |
| --- | --- | --- |
| [`nu9ve-stems-worker`](nu9ve-stems-worker/) | El trabajador que separa stems: Demucs en MLX (`demucs-mlx`) o en PyTorch (`demucs`), y Mel-Band RoFormer de voz e instrumental (`mlx-audio-separator`). Sondeo de paquetes, motores y dispositivos sin importar los motores; eventos `{stage, fraction}` en stdout con el progreso de las barras de tqdm en una fracción que no baja; lee el WAV de entrada (float o PCM de 16, 24 y 32 bits) y escribe cada stem en WAV float sin recortar ni normalizar, sin torchaudio ni FFmpeg; `result.json` entero o nada; `--parent` y `--watch-stdin` para no sobrevivir a la app. Un solo archivo, `nu9ve_stems_worker.py`, Python 3.9 o más nuevo. En Rust lo lanza y lo lee `nu9ve-stems` | [nu9ve-stems-worker-v1](../contracts/nu9ve-stems-worker-v1.md), con sus ejemplos en [data/](../data/stems-worker-examples-v1.json) |

## Trabajador de stems

```bash
python3 -I vendor/nu9ve-core/python/nu9ve-stems-worker/nu9ve_stems_worker.py --probe
python3 -I …/nu9ve_stems_worker.py --engine demucs-mlx --model htdemucs \
    --input /tmp/trabajo/entrada.wav --output /tmp/trabajo/stems --cache ~/Library/Caches/<app>/stems
```

- **Licencias.** Importa los motores como paquetes instalados y no trae su código ni sus pesos: `demucs`, `demucs-mlx` y `mlx-audio-separator` son MIT. Envuelve `update` y `close` de tqdm (MPL-2.0 y MIT) en memoria, sin copiar nada de él. Los pesos los baja cada biblioteca la primera vez, cada uno con su licencia: la app decide qué modelos ofrece.
- **Probado** con demucs-mlx 1.6.1 y mlx-audio-separator 0.1.20 en Apple Silicon (separación real de un WAV de 12 s, 2026-12-07). El camino de PyTorch sigue el de Demucs 4 (`get_model`, `apply_model`, `convert_audio`); sus pruebas aquí no corren Demucs.
- **Pruebas:** `python3 -I python/nu9ve-stems-worker/test_nu9ve_stems_worker.py`. Argumentos, eventos, el progreso con un tqdm falso y un reloj propio, WAV (float y PCM, extensible, bloques impares, `data` más largo que el archivo; con numpy cuando importa, contra el camino sin numpy), `result.json`, el sondeo con metadatos falsos, una separación con un motor falso y el trabajador como proceso: el sondeo, una orden mala, un motor que falta y la salida al morir el padre o cerrarse stdin. Escriben sólo en carpetas temporales y no dejan `__pycache__`.
