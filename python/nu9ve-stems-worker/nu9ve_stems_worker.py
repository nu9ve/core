"""Stem separation worker (contracts/nu9ve-stems-worker-v1.md): JSON events on stdout, library logs on stderr.

The app starts it with its own Python, isolated, and structured arguments:

    python3 -I nu9ve_stems_worker.py --probe [--devices]
    python3 -I nu9ve_stems_worker.py --engine demucs-mlx --model htdemucs --input in.wav --output out/ --cache cache/

Engines, all installed packages that are imported, never bundled: demucs-mlx (Apple Silicon, Metal), demucs (Demucs 4
on PyTorch: CUDA, MPS or CPU) and mlx-audio-separator (Mel-Band RoFormer, voice and instrumental, Apple Silicon).
Adapters checked with demucs-mlx 1.6.1, Demucs 4.0 and mlx-audio-separator 0.1.20.

It reads the input WAV and writes every stem as a 32-bit float WAV itself, never clipped nor normalized: PyTorch's
path needs neither torchaudio's decoders nor FFmpeg (torchaudio 2.9 moved loading to torchcodec). The result is
`<output>/result.json` and one `<stem>.wav` per stem. Standard library only until an engine runs; Python 3.9 or newer.
It knows no app: the app passes its folders as arguments.
"""

import argparse
import contextlib
import importlib.metadata
import json
import math
import os
import platform
import struct
import sys
import threading
import time
import traceback
from array import array
from pathlib import Path

CONTRACT = "nu9ve-stems-worker/1"
RESULT_VERSION = 1
RESULT = "result.json"
# In preference order: the probe lists the usable ones in this order. Each is also its package's name.
ENGINES = ("demucs-mlx", "demucs", "mlx-audio-separator")
FOUR = ("drums", "bass", "other", "vocals")
# The stems of each model, in the model's order.
MODELS = {
    "htdemucs": FOUR,
    "htdemucs_ft": FOUR,
    "htdemucs_6s": FOUR + ("guitar", "piano"),
    "roformer-vocals": ("vocals", "instrumental"),
}
ENGINE_MODELS = {
    "demucs-mlx": ("htdemucs", "htdemucs_ft", "htdemucs_6s"),
    "demucs": ("htdemucs", "htdemucs_ft", "htdemucs_6s"),
    "mlx-audio-separator": ("roformer-vocals",),
}
ROFORMER_MODEL_FILE = "mel-roformer-zfturbo-vocals-v1-mlx"
DEVICES = ("cpu", "mps", "cuda")
EXIT_ERROR = 1
EXIT_BAD_REQUEST = 2
EXIT_PARENT_GONE = 3
WAV_HEADER = 44
WAV_LIMIT = 0xFFFFFFFF - 36


class WorkerError(Exception):
    """A failure with its contract code (§4 of the contract)."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


class Protocol:
    """The event lines (§3). One JSON object per line, flushed at once; a write that fails is dropped."""

    def __init__(self, stream):
        self.stream = stream
        self.lock = threading.Lock()

    def event(self, stage, **values):
        line = json.dumps(dict(stage=stage, **values), separators=(",", ":"), allow_nan=False)
        with self.lock:
            try:
                self.stream.write(line + "\n")
                self.stream.flush()
            except (OSError, ValueError):
                pass


class Progress:
    """The engines' tqdm bars as one fraction in `separating` events, never going down.

    Every engine counts its chunks with tqdm. Every bar is an instance of the same class, so wrapping its `update` and
    `close` reads them all, however the library imported it. A bag of models (htdemucs_ft) draws one bar per model:
    `bars` says how many make up the whole. Events are at least 0.005 apart and 0.25 s apart, except the last one.
    """

    def __init__(self, protocol, bars=1, clock=time.monotonic):
        self.protocol = protocol
        self.bars = max(1, int(bars))
        self.clock = clock
        self.finished = 0
        self.sent = -1.0
        self.last = None

    def start(self):
        self.send(0.0, force=True)

    def report(self, bar):
        total = getattr(bar, "total", None) or 0
        if total <= 0:
            return
        part = min(1.0, max(0.0, float(getattr(bar, "n", 0) or 0) / total))
        # Marked on the bar itself: an id() could come back for the next model's bar.
        done = getattr(bar, "_nu9ve_stems_done", False)
        if part >= 1.0 and not done:
            bar._nu9ve_stems_done = done = True
            self.finished = min(self.bars, self.finished + 1)
        current = 0.0 if done else part
        self.send(min(1.0, (self.finished + current) / self.bars))

    def finish(self):
        self.send(1.0, force=True)

    def send(self, whole, force=False):
        if not math.isfinite(whole):
            return
        whole = round(whole, 4)
        if whole <= self.sent:
            return
        now = self.clock()
        if not force:
            if whole - self.sent < 0.005:
                return
            if self.last is not None and now - self.last < 0.25 and whole < 1.0:
                return
        self.sent, self.last = whole, now
        self.protocol.event("separating", fraction=whole)

    def install(self, tqdm_class=None):
        """Wraps tqdm's `update` and `close`. Without tqdm there is no progress, only the stages."""
        if tqdm_class is None:
            try:
                from tqdm.std import tqdm as tqdm_class
            except ImportError:
                return False
        progress, update, close = self, tqdm_class.update, tqdm_class.close

        def quietly(bar):
            # The bar is only a report: nothing in it may stop the separation.
            try:
                progress.report(bar)
            except Exception:
                pass

        def counted_update(bar, n=1):
            result = update(bar, n)
            quietly(bar)
            return result

        def counted_close(bar):
            # Iterating ends with close(), which sets the bar's last count without update().
            result = close(bar)
            quietly(bar)
            return result

        tqdm_class.update = counted_update
        tqdm_class.close = counted_close
        return True


# --- WAV ------------------------------------------------------------------------------------------------------------


class Wav:
    """A WAV's format and its sample bytes, interleaved."""

    def __init__(self, kind, channels, rate, bits, samples):
        self.kind = kind  # "float" or "pcm"
        self.channels = channels
        self.rate = rate
        self.bits = bits
        self.samples = samples

    @property
    def frames(self):
        return len(self.samples) // (self.channels * self.bits // 8)


def parse_wav(data):
    """Reads the fmt and data chunks: 32-bit float or 16, 24 or 32-bit PCM, mono or stereo (also as
    WAVE_FORMAT_EXTENSIBLE). A data chunk longer than the file, as a streaming writer leaves it, ends with the file."""
    if len(data) < 12 or data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise WorkerError("bad_input", "Input is not a WAV file")
    fmt, samples, offset = None, None, 12
    while offset + 8 <= len(data):
        chunk, size = struct.unpack_from("<4sI", data, offset)
        body = data[offset + 8:offset + 8 + size]
        if chunk == b"fmt " and fmt is None:
            if len(body) < 16:
                raise WorkerError("bad_input", "Input WAV has a short fmt chunk")
            fmt = body
        elif chunk == b"data" and samples is None:
            samples = body
        offset += 8 + size + (size & 1)
    if fmt is None or samples is None:
        raise WorkerError("bad_input", "Input WAV lacks fmt or data")
    tag, channels, rate, _, _, bits = struct.unpack_from("<HHIIHH", fmt)
    if tag == 0xFFFE:
        if len(fmt) < 26:
            raise WorkerError("bad_input", "Input WAV has a short extensible fmt chunk")
        (tag,) = struct.unpack_from("<H", fmt, 24)
    if tag == 3 and bits == 32:
        kind = "float"
    elif tag == 1 and bits in (16, 24, 32):
        kind = "pcm"
    else:
        raise WorkerError("bad_input", "Input WAV must be 32-bit float or 16, 24 or 32-bit PCM")
    if not 1 <= channels <= 2:
        raise WorkerError("bad_input", "Input WAV must be mono or stereo")
    if rate <= 0:
        raise WorkerError("bad_input", "Input WAV has no sample rate")
    frame = channels * bits // 8
    return Wav(kind, channels, rate, bits, samples[:len(samples) // frame * frame])


def read_wav(path):
    try:
        data = Path(path).read_bytes()
    except FileNotFoundError:
        raise WorkerError("no_input", "No input file") from None
    except OSError as error:
        raise WorkerError("no_input", "Cannot read the input: %s" % error.strerror) from None
    return parse_wav(data)


def _pcm24_values(raw):
    values = array("i", bytes(len(raw) // 3 * 4))
    for index in range(len(values)):
        at = index * 3
        values[index] = int.from_bytes(raw[at:at + 3], "little", signed=True)
    return values


def wav_channels(wav):
    """Channels first, each an array('f'), with the standard library: slow, for tests and short files."""
    if wav.kind == "float":
        values = array("f")
        values.frombytes(wav.samples)
        scale = 1.0
    elif wav.bits == 24:
        values = _pcm24_values(wav.samples)
        scale = 1.0 / 8388608.0
    else:
        values = array("h" if wav.bits == 16 else "i")
        values.frombytes(wav.samples)
        scale = 1.0 / (32768.0 if wav.bits == 16 else 2147483648.0)
    if sys.byteorder == "big" and wav.bits != 24:
        values.byteswap()
    return [array("f", (value * scale for value in values[channel::wav.channels])) for channel in range(wav.channels)]


def wav_numpy(wav, np):
    """Channels first, float32, with numpy."""
    if wav.kind == "float":
        audio = np.frombuffer(wav.samples, dtype="<f4").astype(np.float32)
    elif wav.bits == 24:
        raw = np.frombuffer(wav.samples, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
        values = raw[:, 0] | (raw[:, 1] << 8) | (raw[:, 2] << 16)
        values = np.where(values >= 1 << 23, values - (1 << 24), values)
        audio = values.astype(np.float32) / np.float32(8388608.0)
    else:
        dtype, scale = ("<i2", 32768.0) if wav.bits == 16 else ("<i4", 2147483648.0)
        audio = (np.frombuffer(wav.samples, dtype=dtype).astype(np.float64) / scale).astype(np.float32)
    return audio.reshape(-1, wav.channels).T.copy()


def wav_header(channels, rate, frames):
    size = frames * channels * 4
    if size > WAV_LIMIT:
        raise WorkerError("bad_output", "Stem exceeds the WAV size limit")
    return struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF", 36 + size, b"WAVE", b"fmt ", 16, 3, channels, rate,
                       rate * channels * 4, channels * 4, 32, b"data", size)


def write_float_wav(path, audio, rate):
    """Channels first to a 32-bit float WAV with a 44-byte header, never clipped nor normalized. `audio` is a numpy
    array or a sequence of channels."""
    rate = int(rate)
    if rate <= 0:
        raise WorkerError("bad_output", "Invalid stem sample rate")
    if hasattr(audio, "shape") and hasattr(audio, "dtype"):
        import numpy as np
        audio = np.asarray(audio, dtype=np.float32)
        if audio.ndim != 2 or not 1 <= audio.shape[0] <= 2 or not np.isfinite(audio).all():
            raise WorkerError("bad_output", "Invalid stem samples")
        header = wav_header(audio.shape[0], rate, audio.shape[1])
        body = np.ascontiguousarray(audio.T, dtype="<f4").tobytes()
    else:
        channels = [array("f", channel) for channel in audio]
        if not 1 <= len(channels) <= 2 or len({len(channel) for channel in channels}) != 1:
            raise WorkerError("bad_output", "Invalid stem samples")
        if not all(math.isfinite(value) for channel in channels for value in channel):
            raise WorkerError("bad_output", "Invalid stem samples")
        header = wav_header(len(channels), rate, len(channels[0]))
        frames = array("f", bytes(4 * len(channels) * len(channels[0])))
        for index, channel in enumerate(channels):
            frames[index::len(channels)] = channel
        if sys.byteorder == "big":
            frames.byteswap()
        body = frames.tobytes()
    with open(path, "wb") as handle:
        handle.write(header)
        handle.write(body)


def write_result(output, engine, model, rate, names):
    """`result.json` (§5), whole or not at all: a temporary file renamed over it."""
    result = dict(version=RESULT_VERSION, contract=CONTRACT, engine=engine, model=model, rate=int(rate),
                  stems=[dict(name=name, file=name + ".wav") for name in names])
    path = Path(output) / RESULT
    temporary = Path(output) / (RESULT + ".tmp")
    with open(temporary, "w", encoding="utf-8") as handle:
        handle.write(json.dumps(result, separators=(",", ":")))
        handle.flush()
        os.fsync(handle.fileno())
    os.replace(temporary, path)
    return result


# --- Probe ----------------------------------------------------------------------------------------------------------


def probe(devices=False, version=None, system=None, machine=None, torch_devices=None):
    """The probe reply (§2). Asks package metadata only, never imports an engine, unless `devices`."""
    version = version or importlib.metadata.version
    packages = {}
    for name in ENGINES:
        try:
            packages[name] = version(name)
        except importlib.metadata.PackageNotFoundError:
            pass
    apple = (system or platform.system()) == "Darwin" and (machine or platform.machine()) == "arm64"
    engines = [name for name in ENGINES if name in packages and (name == "demucs" or apple)]
    reply = dict(contract=CONTRACT, packages=packages, python=platform.python_version(), appleSilicon=apple,
                 engines=engines)
    if devices:
        reply.update((torch_devices or _torch_devices)("demucs" in packages))
    return reply


def _torch_devices(has_torch):
    found = dict(mps=False, cuda=False)
    if not has_torch:
        return found
    with contextlib.redirect_stdout(sys.stderr):
        try:
            import torch
            found["mps"] = bool(torch.backends.mps.is_available())
            found["cuda"] = bool(torch.cuda.is_available())
        except Exception:
            pass
    return found


# --- Engines --------------------------------------------------------------------------------------------------------


def _normalization(reference_mean, reference_std, whole_std):
    """Demucs' input normalization. Stereo in anti-phase has a near-zero mid: its std must not amplify by 1e8."""
    std = reference_std
    if std < 1e-8:
        std = max(1e-8, whole_std)
    return reference_mean, std


def demucs_mlx(args, protocol):
    import numpy as np
    from demucs_mlx import Separator
    from demucs_mlx.audio import load_audio
    separator = Separator(model=args.model, shifts=1, seed=0, batch_size=1, progress=True)
    progress = Progress(protocol, len(getattr(getattr(separator, "model", None), "models", None) or [None]))
    progress.install()
    progress.start()
    wav, _ = load_audio(args.input, sr=separator.samplerate, dtype="float32")
    wav = np.asarray(wav)
    reference = wav.mean(axis=0)
    mean, std = _normalization(float(reference.mean()), float(reference.std()), float(wav.std()))
    _, stems = separator.separate_tensor((wav - mean) / std)
    progress.finish()
    return {name: np.asarray(audio) * std + mean for name, audio in stems.items()}, separator.samplerate


def demucs_torch(args, protocol):
    import numpy as np
    import torch
    from demucs.apply import apply_model
    from demucs.audio import convert_audio
    from demucs.pretrained import get_model
    model = get_model(args.model).eval()
    source = read_wav(args.input)
    wav = convert_audio(torch.from_numpy(wav_numpy(source, np)), source.rate, model.samplerate, model.audio_channels)
    # A CUDA build of PyTorch with an NVIDIA GPU separates many times faster; otherwise the CPU.
    device = args.device or ("cuda" if torch.cuda.is_available() else "cpu")
    reference = wav.mean(0)
    mean, std = _normalization(float(reference.mean()), float(reference.std()), float(wav.std()))
    progress = Progress(protocol, len(getattr(model, "models", None) or [model]))
    progress.install()
    progress.start()
    with torch.no_grad():
        stems = apply_model(model, ((wav - mean) / std)[None], device=device, shifts=1, split=True, overlap=0.25,
                            progress=True, num_workers=0)[0].cpu()
    progress.finish()
    stems = stems * std + mean
    return {name: stems[index].numpy() for index, name in enumerate(model.sources)}, model.samplerate


def roformer(args, protocol):
    import logging
    import types
    import numpy as np
    from mlx_audio_separator import Separator
    separator = Separator(model_file_dir=str(Path(args.cache) / "roformer"), output_dir=args.output,
                          normalization_threshold=1, amplification_threshold=0, log_level=logging.WARNING,
                          mdxc_params={"batch_size": 1, "segment_size": 256, "overlap": 2})
    separator.load_model(ROFORMER_MODEL_FILE)
    # The library normalizes its input and each stem it writes. Not here: the app owns gain, and float keeps headroom.
    separator.model_instance.normalization_threshold = 1e30
    captured = {}

    def capture(instance, stem_path, stem):
        audio = np.asarray(stem, dtype=np.float32)
        if audio.ndim == 2 and audio.shape[0] > 2:
            audio = audio.T
        captured[Path(stem_path).stem] = (audio, instance.sample_rate)

    separator.model_instance.write_audio = types.MethodType(capture, separator.model_instance)
    progress = Progress(protocol, 1)
    progress.install()
    progress.start()
    outputs = separator.separate(args.input, custom_output_names={"Vocals": "vocals", "Instrumental": "instrumental"})
    if separator.failed_files or len(outputs) != 2:
        raise RuntimeError("RoFormer failed: %s" % (separator.failed_files,))
    progress.finish()
    rates = {rate for _, rate in captured.values()}
    if len(rates) != 1:
        raise WorkerError("bad_output", "RoFormer stems disagree on their sample rate")
    return {name: audio for name, (audio, _) in captured.items()}, rates.pop()


RUNNERS = {"demucs-mlx": demucs_mlx, "demucs": demucs_torch, "mlx-audio-separator": roformer}


# --- Lifetime -------------------------------------------------------------------------------------------------------


def _leave(protocol):
    protocol.event("error", code="parent_gone", message="The parent process ended")
    os._exit(EXIT_PARENT_GONE)


def _alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def watch_parent(pid, protocol, interval=0.5):
    """Exits with 3 when the process `pid` ends (§6)."""
    if os.name == "nt":
        # Not stdin on Windows: while a thread blocks reading a synchronous pipe, any DLL whose C runtime asks
        # GetFileType about stdin waits too, and numpy's import then never returns. Waiting on the parent's own
        # process also works through a venv's launcher process.
        import ctypes
        from ctypes import wintypes
        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel32.OpenProcess.restype = wintypes.HANDLE
        kernel32.OpenProcess.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
        kernel32.WaitForSingleObject.argtypes = (wintypes.HANDLE, wintypes.DWORD)
        handle = kernel32.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
        if not handle:
            _leave(protocol)

        def watch():
            kernel32.WaitForSingleObject(handle, 0xFFFFFFFF)
            _leave(protocol)
    else:
        direct = os.getppid() == pid

        def watch():
            while _alive(pid) and not (direct and os.getppid() != pid):
                time.sleep(interval)
            _leave(protocol)

    threading.Thread(target=watch, daemon=True).start()


def watch_stdin(protocol):
    """Exits with 3 when standard input closes (§6)."""

    def watch():
        # Unbuffered: a buffered read would hold a lock that aborts the interpreter at exit.
        while os.read(0, 4096):
            pass
        _leave(protocol)

    threading.Thread(target=watch, daemon=True).start()


# --- Command line ---------------------------------------------------------------------------------------------------


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise WorkerError("bad_request", message)


def parser():
    found = Parser(prog="nu9ve_stems_worker.py", description="Stem separation worker (nu9ve-stems-worker/1).",
                   allow_abbrev=False)
    found.add_argument("--probe", action="store_true", help="answer the probe reply and exit")
    found.add_argument("--devices", action="store_true", help="with --probe: also ask PyTorch for mps and cuda")
    found.add_argument("--engine", choices=ENGINES)
    found.add_argument("--model", choices=tuple(MODELS))
    found.add_argument("--device", choices=DEVICES, help="demucs only; others run on Metal and ignore it")
    found.add_argument("--input", help="a WAV file: 32-bit float or 16, 24 or 32-bit PCM, mono or stereo")
    found.add_argument("--output", help="a new or empty folder for the stems and result.json")
    found.add_argument("--cache", help="where models are downloaded and kept")
    found.add_argument("--parent", type=int, help="exit when this process ends")
    found.add_argument("--watch-stdin", action="store_true", help="exit when standard input closes")
    return found


def parse(argv):
    """The arguments of one call, checked (§1). A bad request raises WorkerError('bad_request')."""
    args = parser().parse_args(argv)
    if args.probe:
        return args
    missing = [name for name in ("engine", "model", "input", "output", "cache") if not getattr(args, name)]
    if missing:
        raise WorkerError("bad_request", "Missing separation arguments: " + ", ".join("--" + name for name in missing))
    if args.model not in ENGINE_MODELS[args.engine]:
        raise WorkerError("bad_request", "Model %s is not one of engine %s" % (args.model, args.engine))
    if args.devices:
        raise WorkerError("bad_request", "--devices goes only with --probe")
    if args.parent is not None and args.parent <= 0:
        raise WorkerError("bad_request", "--parent must be a process id")
    return args


def check_stems(stems, model):
    """The engine's stems must be the model's, all of them; answers the names in the model's order."""
    expected = MODELS[model]
    if set(stems) != set(expected):
        raise WorkerError("bad_output", "Unexpected stems: %s" % ", ".join(sorted(stems)))
    return list(expected)


def separate(args, protocol, runners=None):
    """One separation (§3–§5). Answers the result written to `result.json`."""
    if not Path(args.input).is_file():
        raise WorkerError("no_input", "No input file")
    read_header(args.input)
    output, cache = Path(args.output), Path(args.cache)
    output.mkdir(parents=True, exist_ok=True)
    cache.mkdir(parents=True, exist_ok=True)
    os.environ["DEMUCS_MLX_CACHE_DIR"] = str(cache / "demucs-mlx")
    # PyTorch hub keeps models under TORCH_HOME, ~/.cache/torch by default: keep them in the app's cache.
    os.environ["TORCH_HOME"] = str(cache / "torch")
    os.environ["PYTORCH_ENABLE_MPS_FALLBACK"] = "1"
    protocol.event("loading")
    runner = (runners or RUNNERS)[args.engine]
    with contextlib.redirect_stdout(sys.stderr):
        try:
            stems, rate = runner(args, protocol)
        except ImportError as error:
            raise WorkerError("missing_engine", "Engine %s cannot load: %s" % (args.engine, error)) from error
        names = check_stems(stems, args.model)
        protocol.event("writing")
        for name in names:
            write_float_wav(output / (name + ".wav"), stems[name], int(rate))
    result = write_result(output, args.engine, args.model, rate, names)
    protocol.event("complete")
    return result


def read_header(path):
    """Checks that the input is a WAV the worker reads, without decoding its samples."""
    try:
        with open(path, "rb") as handle:
            head = handle.read(1 << 16)
    except OSError as error:
        raise WorkerError("no_input", "Cannot read the input: %s" % error.strerror) from None
    if len(head) < 12 or head[:4] != b"RIFF" or head[8:12] != b"WAVE":
        raise WorkerError("bad_input", "Input is not a WAV file")
    offset = 12
    while offset + 8 <= len(head):
        chunk, size = struct.unpack_from("<4sI", head, offset)
        if chunk == b"fmt ":
            body = head[offset + 8:offset + 8 + size] + b"\0" * (size & 1)
            # parse_wav decides; it needs a data chunk, so give it an empty one.
            parse_wav(b"RIFF\0\0\0\0WAVE" + head[offset:offset + 8] + body + b"data\0\0\0\0")
            return
        offset += 8 + size + (size & 1)
    raise WorkerError("bad_input", "Input WAV has no fmt chunk at its start")


def protocol_stream():
    """Event lines get their own copy of stdout; file descriptor 1 then points at stderr, so whatever a native library
    prints never mixes with them."""
    try:
        stream = os.fdopen(os.dup(1), "w", encoding="utf-8", buffering=1)
        os.dup2(2, 1)
        sys.stdout = sys.stderr
        return stream
    except OSError:
        return sys.stdout


def main(argv=None):
    stdout = sys.stdout
    try:
        args = parse(sys.argv[1:] if argv is None else argv)
        if args.probe:
            with contextlib.redirect_stdout(sys.stderr):
                reply = probe(devices=args.devices)
            stdout.write(json.dumps(reply, separators=(",", ":")) + "\n")
            stdout.flush()
            return 0
    except WorkerError as error:
        Protocol(stdout).event("error", code=error.code, message=str(error))
        return EXIT_BAD_REQUEST
    protocol = Protocol(protocol_stream())
    if args.parent is not None:
        watch_parent(args.parent, protocol)
    if args.watch_stdin:
        watch_stdin(protocol)
    try:
        separate(args, protocol)
        return 0
    except WorkerError as error:
        traceback.print_exc(file=sys.stderr)
        protocol.event("error", code=error.code, message=str(error))
    except MemoryError:
        traceback.print_exc(file=sys.stderr)
        protocol.event("error", code="out_of_memory", message="Out of memory")
    except Exception as error:
        traceback.print_exc(file=sys.stderr)
        protocol.event("error", code="failed", message=str(error) or type(error).__name__)
    return EXIT_ERROR


if __name__ == "__main__":
    sys.exit(main())
