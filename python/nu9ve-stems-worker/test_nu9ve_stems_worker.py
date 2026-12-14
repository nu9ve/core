#!/usr/bin/env python3
"""Tests of nu9ve_stems_worker.py that need no engine: arguments, events, progress, WAV, result.json, the probe, a
separation with a fake engine, and the worker as a process. Standard library only; numpy is tested when it imports.

    python3 -I python/nu9ve-stems-worker/test_nu9ve_stems_worker.py
"""

import io
import json
import math
import os
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from array import array
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import nu9ve_stems_worker as worker  # noqa: E402

WORKER = HERE / "nu9ve_stems_worker.py"

try:
    import numpy
except Exception:  # Missing, or installed but broken: either way, not here.
    numpy = None


class Lines:
    """A stream that keeps what the protocol writes."""

    def __init__(self):
        self.buffer = io.StringIO()

    def write(self, text):
        self.buffer.write(text)

    def flush(self):
        pass

    def events(self):
        return [json.loads(line) for line in self.buffer.getvalue().splitlines()]


def fmt_chunk(tag, channels, rate, bits, extensible_tag=None):
    block = channels * bits // 8
    body = struct.pack("<HHIIHH", tag, channels, rate, rate * block, block, bits)
    if extensible_tag is not None:
        body += struct.pack("<HHI", 22, bits, 3) + struct.pack("<H", extensible_tag) + b"\x00\x00\x00\x00\x10\x00" \
            + b"\x80\x00\x00\xaa\x00\x38\x9b\x71"
    return b"fmt " + struct.pack("<I", len(body)) + body


def riff(*chunks):
    body = b"WAVE" + b"".join(chunks)
    return b"RIFF" + struct.pack("<I", len(body)) + body


def data_chunk(samples, declared=None):
    size = len(samples) if declared is None else declared
    return b"data" + struct.pack("<I", size) + samples + (b"\x00" if len(samples) & 1 else b"")


class Arguments(unittest.TestCase):
    base = ["--engine", "demucs", "--model", "htdemucs", "--input", "in.wav", "--output", "out", "--cache", "c"]

    def test_a_full_request(self):
        args = worker.parse(self.base + ["--device", "mps", "--parent", "42"])
        self.assertEqual((args.engine, args.model, args.device, args.parent), ("demucs", "htdemucs", "mps", 42))
        self.assertFalse(args.watch_stdin)

    def test_the_probe_needs_nothing_else(self):
        args = worker.parse(["--probe", "--devices"])
        self.assertTrue(args.probe and args.devices)

    def refused(self, argv, fragment):
        with self.assertRaises(worker.WorkerError) as caught:
            worker.parse(argv)
        self.assertEqual(caught.exception.code, "bad_request")
        self.assertIn(fragment, str(caught.exception))

    def test_bad_requests(self):
        self.refused(self.base[:-2], "--cache")
        self.refused(["--engine", "demucs"], "--model")
        self.refused(self.base + ["--device", "tpu"], "invalid choice")
        self.refused(["--engine", "mlx-audio-separator"] + self.base[2:], "not one of engine")
        self.refused(["--engine", "demucs", "--model", "roformer-vocals"] + self.base[4:], "not one of engine")
        self.refused(self.base + ["--devices"], "--devices")
        self.refused(self.base + ["--parent", "0"], "--parent")
        self.refused(self.base + ["--dev", "cpu"], "unrecognized")
        self.refused(self.base + ["--group"], "unrecognized")

    def test_every_model_of_every_engine_is_known(self):
        for engine, models in worker.ENGINE_MODELS.items():
            self.assertIn(engine, worker.ENGINES)
            for model in models:
                self.assertIn(model, worker.MODELS)

    def test_a_bad_request_says_so_and_exits_2(self):
        lines = Lines()
        saved, sys.stdout = sys.stdout, lines
        try:
            code = worker.main(["--engine", "demucs"])
        finally:
            sys.stdout = saved
        self.assertEqual(code, worker.EXIT_BAD_REQUEST)
        [event] = lines.events()
        self.assertEqual(event["stage"], "error")
        self.assertEqual(event["code"], "bad_request")


class Events(unittest.TestCase):
    def test_one_compact_line_per_event(self):
        lines = Lines()
        protocol = worker.Protocol(lines)
        protocol.event("loading")
        protocol.event("separating", fraction=0.25)
        protocol.event("error", code="failed", message="línea")
        self.assertEqual(lines.buffer.getvalue().splitlines()[:2],
                         ['{"stage":"loading"}', '{"stage":"separating","fraction":0.25}'])
        self.assertEqual(lines.events()[2], {"stage": "error", "code": "failed", "message": "línea"})

    def test_a_closed_stream_does_not_stop_the_worker(self):
        stream = io.StringIO()
        stream.close()
        worker.Protocol(stream).event("loading")


class Clock:
    def __init__(self):
        self.now = 0.0

    def __call__(self):
        return self.now


class Bar:
    def __init__(self, total):
        self.total = total
        self.n = 0


class Progress(unittest.TestCase):
    def setUp(self):
        self.lines = Lines()
        self.clock = Clock()

    def fractions(self):
        return [event["fraction"] for event in self.lines.events()]

    def run_bars(self, progress, bars, steps=10):
        for bar in bars:
            for _ in range(steps):
                bar.n += bar.total / steps
                self.clock.now += 1.0
                progress.report(bar)

    def test_a_bag_of_four_is_one_fraction(self):
        progress = worker.Progress(worker.Protocol(self.lines), bars=4, clock=self.clock)
        progress.start()
        self.run_bars(progress, [Bar(17.5) for _ in range(4)])
        progress.finish()
        fractions = self.fractions()
        self.assertEqual(fractions[0], 0.0)
        self.assertEqual(fractions[-1], 1.0)
        self.assertTrue(all(a < b for a, b in zip(fractions, fractions[1:])), fractions)
        self.assertIn(0.25, fractions)
        self.assertIn(0.5, fractions)

    def test_never_goes_down(self):
        progress = worker.Progress(worker.Protocol(self.lines), bars=1, clock=self.clock)
        bar = Bar(10)
        for n in (5, 2, 7, 1, 10, 3):
            bar.n = n
            self.clock.now += 1.0
            progress.report(bar)
        self.assertEqual(self.fractions(), [0.5, 0.7, 1.0])

    def test_more_bars_than_expected_stay_at_one(self):
        progress = worker.Progress(worker.Protocol(self.lines), bars=1, clock=self.clock)
        self.run_bars(progress, [Bar(4), Bar(4)])
        progress.finish()
        self.assertEqual(self.fractions()[-1], 1.0)
        self.assertEqual(self.fractions().count(1.0), 1)

    def test_throttled_except_the_end(self):
        progress = worker.Progress(worker.Protocol(self.lines), bars=1, clock=self.clock)
        bar = Bar(1000)
        for n in range(1, 1001):
            bar.n = n
            self.clock.now += 0.01
            progress.report(bar)
        fractions = self.fractions()
        self.assertLessEqual(len(fractions), 41)
        self.assertEqual(fractions[-1], 1.0)

    def test_bars_without_total_are_ignored(self):
        progress = worker.Progress(worker.Protocol(self.lines), clock=self.clock)
        for total in (None, 0, -1):
            progress.report(Bar(total))
        self.assertEqual(self.fractions(), [])

    def test_install_wraps_update_and_close(self):
        class FakeTqdm:
            def __init__(self, total):
                self.total, self.n = total, 0

            def update(self, n=1):
                self.n += n

            def close(self):
                self.n = self.total

        progress = worker.Progress(worker.Protocol(self.lines), bars=2, clock=self.clock)
        self.assertTrue(progress.install(FakeTqdm))
        first = FakeTqdm(4)
        first.update(2)
        self.clock.now += 1
        first.close()
        self.clock.now += 1
        second = FakeTqdm(4)
        second.update(2)
        self.assertEqual(self.fractions(), [0.25, 0.5, 0.75])

    def test_a_failing_report_does_not_stop_the_bar(self):
        class FakeTqdm:
            total = property(lambda self: 1 / 0)
            n = 0

            def update(self, n=1):
                return "updated"

            def close(self):
                return None

        progress = worker.Progress(worker.Protocol(self.lines))
        progress.install(FakeTqdm)
        self.assertEqual(FakeTqdm().update(), "updated")


class Wav(unittest.TestCase):
    def test_float_round_trip_with_a_44_byte_header(self):
        left = [0.0, 0.5, -1.5, 2.0]
        right = [1e-9, -0.25, 3.0, -2.0]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "stem.wav"
            worker.write_float_wav(path, [left, right], 44100)
            data = path.read_bytes()
        self.assertEqual(len(data), 44 + 4 * 2 * 4)
        self.assertEqual(data[:4], b"RIFF")
        self.assertEqual(data[36:40], b"data")
        self.assertEqual(struct.unpack_from("<HHIIHH", data, 20), (3, 2, 44100, 44100 * 8, 8, 32))
        wav = worker.parse_wav(data)
        self.assertEqual((wav.kind, wav.channels, wav.rate, wav.frames), ("float", 2, 44100, 4))
        channels = worker.wav_channels(wav)
        self.assertEqual(list(channels[0]), list(array("f", left)))
        self.assertEqual(list(channels[1]), list(array("f", right)))

    def test_never_clipped_but_finite(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "stem.wav"
            for bad in ([[0.0, math.inf]], [[0.0, math.nan]], [[0.0], [0.0, 1.0]], [[0.0]] * 3, []):
                with self.assertRaises(worker.WorkerError) as caught:
                    worker.write_float_wav(path, bad, 44100)
                self.assertEqual(caught.exception.code, "bad_output")
            with self.assertRaises(worker.WorkerError):
                worker.write_float_wav(path, [[0.0]], 0)

    def test_pcm_16_24_32(self):
        cases = [
            (16, struct.pack("<hhhh", 0, 16384, -32768, 32767), [0.0, -1.0], [0.5, 32767 / 32768]),
            (24, b"\x00\x00\x00" + b"\x00\x00\x40" + b"\x00\x00\x80" + b"\xff\xff\x7f", [0.0, -1.0],
             [0.5, 8388607 / 8388608]),
            (32, struct.pack("<iiii", 0, 1 << 30, -(1 << 31), (1 << 31) - 1), [0.0, -1.0], [0.5, 1.0]),
        ]
        for bits, samples, left, right in cases:
            wav = worker.parse_wav(riff(fmt_chunk(1, 2, 48000, bits), data_chunk(samples)))
            self.assertEqual((wav.kind, wav.bits, wav.frames, wav.rate), ("pcm", bits, 2, 48000))
            channels = worker.wav_channels(wav)
            for got, want in zip(channels, (left, right)):
                for g, w in zip(got, want):
                    self.assertAlmostEqual(g, w, places=6, msg="%d bits" % bits)

    def test_extensible_mono_float(self):
        samples = struct.pack("<ff", 0.25, -0.75)
        wav = worker.parse_wav(riff(fmt_chunk(0xFFFE, 1, 22050, 32, extensible_tag=3), data_chunk(samples)))
        self.assertEqual((wav.kind, wav.channels, wav.frames), ("float", 1, 2))
        self.assertEqual(list(worker.wav_channels(wav)[0]), [0.25, -0.75])

    def test_odd_chunks_and_a_streaming_data_size(self):
        odd = b"LIST" + struct.pack("<I", 3) + b"abc\x00"
        samples = struct.pack("<ff", 0.5, 0.5) * 3
        wav = worker.parse_wav(riff(odd, fmt_chunk(3, 2, 44100, 32), data_chunk(samples, declared=0xFFFFFFFF)))
        self.assertEqual(wav.frames, 3)
        partial = riff(fmt_chunk(3, 2, 44100, 32), data_chunk(samples + b"\x01\x02"))
        self.assertEqual(worker.parse_wav(partial).frames, 3)

    def test_what_it_does_not_read(self):
        for data, fragment in [
            (b"OggS" + b"\x00" * 40, "not a WAV"),
            (riff(fmt_chunk(1, 2, 44100, 8), data_chunk(b"\x00\x00")), "PCM"),
            (riff(fmt_chunk(3, 2, 44100, 64), data_chunk(b"\x00" * 16)), "float"),
            (riff(fmt_chunk(3, 3, 44100, 32), data_chunk(b"\x00" * 12)), "mono or stereo"),
            (riff(fmt_chunk(0xFFFE, 2, 44100, 16, extensible_tag=0x55), data_chunk(b"\x00" * 4)), "PCM"),
            (riff(fmt_chunk(3, 2, 44100, 32)), "lacks"),
            (riff(data_chunk(b"\x00" * 8)), "lacks"),
        ]:
            with self.assertRaises(worker.WorkerError) as caught:
                worker.parse_wav(data)
            self.assertEqual(caught.exception.code, "bad_input")
            self.assertIn(fragment, str(caught.exception))

    def test_the_header_check_reads_only_the_start(self):
        with tempfile.TemporaryDirectory() as folder:
            good = Path(folder) / "good.wav"
            good.write_bytes(riff(fmt_chunk(1, 2, 44100, 16), data_chunk(b"\x00" * 4000)))
            worker.read_header(good)
            bad = Path(folder) / "bad.wav"
            bad.write_bytes(riff(fmt_chunk(1, 2, 44100, 12), data_chunk(b"\x00" * 6)))
            with self.assertRaises(worker.WorkerError) as caught:
                worker.read_header(bad)
            self.assertEqual(caught.exception.code, "bad_input")
            with self.assertRaises(worker.WorkerError) as caught:
                worker.read_wav(Path(folder) / "missing.wav")
            self.assertEqual(caught.exception.code, "no_input")

    @unittest.skipIf(numpy is None, "numpy does not import here")
    def test_numpy_reads_and_writes_the_same(self):
        cases = [
            riff(fmt_chunk(1, 2, 44100, 16), data_chunk(struct.pack("<hhhh", 0, 16384, -32768, 32767))),
            riff(fmt_chunk(1, 2, 44100, 24), data_chunk(b"\x00\x00\x00\x00\x00\x40\x00\x00\x80\xff\xff\x7f")),
            riff(fmt_chunk(1, 1, 44100, 32), data_chunk(struct.pack("<ii", 1 << 30, -(1 << 31)))),
            riff(fmt_chunk(3, 2, 44100, 32), data_chunk(struct.pack("<ffff", 0.1, -2.5, 3.0, 1e-7))),
        ]
        for data in cases:
            wav = worker.parse_wav(data)
            fast = worker.wav_numpy(wav, numpy)
            slow = worker.wav_channels(wav)
            self.assertEqual(fast.shape, (wav.channels, wav.frames))
            self.assertEqual(fast.dtype, numpy.float32)
            for channel in range(wav.channels):
                self.assertEqual(list(fast[channel]), list(slow[channel]))
        audio = numpy.array([[0.0, 0.5, -3.0], [1.0, -1.0, 2.0]], dtype=numpy.float64)
        with tempfile.TemporaryDirectory() as folder:
            a, b = Path(folder) / "a.wav", Path(folder) / "b.wav"
            worker.write_float_wav(a, audio, 48000)
            worker.write_float_wav(b, audio.tolist(), 48000)
            self.assertEqual(a.read_bytes(), b.read_bytes())
            with self.assertRaises(worker.WorkerError):
                worker.write_float_wav(a, numpy.array([[0.0, numpy.nan]]), 48000)


class Result(unittest.TestCase):
    def test_written_whole(self):
        with tempfile.TemporaryDirectory() as folder:
            result = worker.write_result(folder, "demucs", "htdemucs", 44100.0, list(worker.FOUR))
            on_disk = json.loads((Path(folder) / "result.json").read_text(encoding="utf-8"))
            self.assertEqual(on_disk, result)
            self.assertEqual(sorted(os.listdir(folder)), ["result.json"])
        self.assertEqual(result["version"], 1)
        self.assertEqual(result["contract"], "nu9ve-stems-worker/1")
        self.assertEqual(result["rate"], 44100)
        self.assertEqual(result["stems"][3], {"name": "vocals", "file": "vocals.wav"})

    def test_the_stems_must_be_the_models(self):
        self.assertEqual(worker.check_stems({"vocals": 0, "instrumental": 0}, "roformer-vocals"),
                         ["vocals", "instrumental"])
        for stems in ({"vocals": 0}, {"vocals": 0, "instrumental": 0, "drums": 0}):
            with self.assertRaises(worker.WorkerError) as caught:
                worker.check_stems(stems, "roformer-vocals")
            self.assertEqual(caught.exception.code, "bad_output")


class Probe(unittest.TestCase):
    @staticmethod
    def versions(installed):
        def version(name):
            if name not in installed:
                raise worker.importlib.metadata.PackageNotFoundError(name)
            return installed[name]
        return version

    def test_apple_silicon_prefers_mlx(self):
        installed = {"demucs": "4.0.1", "demucs-mlx": "1.6.1", "mlx-audio-separator": "0.1.20"}
        reply = worker.probe(version=self.versions(installed), system="Darwin", machine="arm64")
        self.assertEqual(reply["contract"], "nu9ve-stems-worker/1")
        self.assertEqual(reply["packages"], installed)
        self.assertTrue(reply["appleSilicon"])
        self.assertEqual(reply["engines"], ["demucs-mlx", "demucs", "mlx-audio-separator"])
        self.assertNotIn("mps", reply)

    def test_elsewhere_only_pytorch(self):
        installed = {"demucs": "4.0.1", "demucs-mlx": "1.6.1"}
        reply = worker.probe(version=self.versions(installed), system="Linux", machine="x86_64")
        self.assertFalse(reply["appleSilicon"])
        self.assertEqual(reply["engines"], ["demucs"])
        empty = worker.probe(version=self.versions({}), system="Darwin", machine="arm64")
        self.assertEqual((empty["packages"], empty["engines"]), ({}, []))

    def test_devices_only_when_asked(self):
        asked = []

        def devices(has_torch):
            asked.append(has_torch)
            return {"mps": True, "cuda": False}

        reply = worker.probe(devices=True, version=self.versions({"demucs": "4.0.1"}), system="Darwin",
                             machine="arm64", torch_devices=devices)
        self.assertEqual((reply["mps"], reply["cuda"], asked), (True, False, [True]))
        self.assertEqual(worker._torch_devices(False), {"mps": False, "cuda": False})


def float_input(path, frames=8, rate=44100):
    samples = array("f", [((i % 5) - 2) / 4 for i in range(frames * 2)])
    if sys.byteorder == "big":
        samples.byteswap()
    path.write_bytes(riff(fmt_chunk(3, 2, rate, 32), data_chunk(samples.tobytes())))


class Separation(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = Path(self.folder.name)
        self.input = self.root / "in.wav"
        float_input(self.input)
        self.lines = Lines()
        self.protocol = worker.Protocol(self.lines)
        self.saved_env = dict(os.environ)

    def tearDown(self):
        os.environ.clear()
        os.environ.update(self.saved_env)
        self.folder.cleanup()

    def args(self, engine="demucs", model="htdemucs"):
        return worker.parse(["--engine", engine, "--model", model, "--input", str(self.input),
                             "--output", str(self.root / "out"), "--cache", str(self.root / "cache")])

    def test_a_fake_engine_end_to_end(self):
        seen = {}

        def engine(args, protocol):
            seen["env"] = (os.environ["TORCH_HOME"], os.environ["DEMUCS_MLX_CACHE_DIR"],
                           os.environ["PYTORCH_ENABLE_MPS_FALLBACK"])
            print("library chatter")  # Must not reach the protocol.
            wav = worker.read_wav(args.input)
            channels = worker.wav_channels(wav)
            progress = worker.Progress(protocol, 1)
            progress.start()
            progress.finish()
            return {name: channels for name in reversed(worker.FOUR)}, wav.rate

        result = worker.separate(self.args(), self.protocol, runners={"demucs": engine})
        stages = [event["stage"] for event in self.lines.events()]
        self.assertEqual(stages, ["loading", "separating", "separating", "writing", "complete"])
        self.assertEqual([stem["name"] for stem in result["stems"]], list(worker.FOUR))
        out = self.root / "out"
        self.assertEqual(sorted(os.listdir(out)), ["bass.wav", "drums.wav", "other.wav", "result.json", "vocals.wav"])
        stem = worker.parse_wav((out / "vocals.wav").read_bytes())
        self.assertEqual((stem.kind, stem.channels, stem.frames, stem.rate), ("float", 2, 8, 44100))
        cache = self.root / "cache"
        self.assertEqual(seen["env"], (str(cache / "torch"), str(cache / "demucs-mlx"), "1"))

    def test_an_engine_that_is_not_installed(self):
        def engine(args, protocol):
            raise ModuleNotFoundError("No module named 'demucs'")

        with self.assertRaises(worker.WorkerError) as caught:
            worker.separate(self.args(), self.protocol, runners={"demucs": engine})
        self.assertEqual(caught.exception.code, "missing_engine")
        self.assertFalse((self.root / "out" / "result.json").exists())

    def test_wrong_stems_write_nothing(self):
        def engine(args, protocol):
            return {"vocals": [[0.0]], "instrumental": [[0.0]]}, 44100

        with self.assertRaises(worker.WorkerError) as caught:
            worker.separate(self.args(), self.protocol, runners={"demucs": engine})
        self.assertEqual(caught.exception.code, "bad_output")
        self.assertEqual(os.listdir(self.root / "out"), [])

    def test_the_input_is_checked_before_loading(self):
        self.input.write_bytes(b"ID3\x04" + b"\x00" * 100)
        with self.assertRaises(worker.WorkerError) as caught:
            worker.separate(self.args(), self.protocol, runners={})
        self.assertEqual(caught.exception.code, "bad_input")
        self.input.unlink()
        with self.assertRaises(worker.WorkerError) as caught:
            worker.separate(self.args(), self.protocol, runners={})
        self.assertEqual(caught.exception.code, "no_input")
        self.assertEqual(self.lines.events(), [])


def run_worker(*arguments, timeout=60):
    return subprocess.run([sys.executable, "-I", str(WORKER)] + list(arguments), stdin=subprocess.DEVNULL,
                          capture_output=True, text=True, timeout=timeout)


class Process(unittest.TestCase):
    def test_the_probe_is_one_line(self):
        done = run_worker("--probe")
        self.assertEqual(done.returncode, 0, done.stderr)
        [line] = done.stdout.splitlines()
        reply = json.loads(line)
        self.assertEqual(reply["contract"], "nu9ve-stems-worker/1")
        self.assertEqual(reply["python"], "%d.%d.%d" % sys.version_info[:3])
        self.assertIsInstance(reply["engines"], list)

    def test_a_bad_request_exits_2(self):
        done = run_worker("--engine", "demucs")
        self.assertEqual(done.returncode, 2)
        self.assertEqual(json.loads(done.stdout)["code"], "bad_request")

    def test_a_failure_is_the_last_line_and_exits_1(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            float_input(root / "in.wav")
            # Only events on stdout, whatever the engine's imports print. An engine that is installed here would
            # really run: pick the one whose package is missing, or skip.
            reply = json.loads(run_worker("--probe").stdout)
            missing = [name for name in ("demucs", "demucs-mlx") if name not in reply["packages"]]
            if not missing:
                self.skipTest("every Demucs engine is installed here")
            done = run_worker("--engine", missing[0], "--model", "htdemucs", "--input", str(root / "in.wav"),
                              "--output", str(root / "out"), "--cache", str(root / "cache"))
        self.assertEqual(done.returncode, 1, done.stderr)
        events = [json.loads(line) for line in done.stdout.splitlines()]
        self.assertEqual([event["stage"] for event in events], ["loading", "error"])
        self.assertEqual(events[-1]["code"], "missing_engine")
        self.assertIn("Traceback", done.stderr)

    @unittest.skipIf(os.name == "nt", "the parent watch on Windows waits on a process handle")
    def test_it_leaves_with_its_parent(self):
        parent = subprocess.Popen([sys.executable, "-I", "-c", "import time; time.sleep(0.5)"])
        code = ("import sys, time; sys.dont_write_bytecode = True; sys.path.insert(0, %r); "
                "import nu9ve_stems_worker as w; w.watch_parent(%d, w.Protocol(sys.stdout), interval=0.05); "
                "time.sleep(30)") % (str(HERE), parent.pid)
        child = subprocess.Popen([sys.executable, "-I", "-c", code], stdout=subprocess.PIPE, text=True)
        # Reaped, so it is gone, not a zombie that still answers kill(pid, 0).
        parent.wait()
        started = time.monotonic()
        self.assertEqual(child.wait(timeout=10), worker.EXIT_PARENT_GONE)
        self.assertLess(time.monotonic() - started, 5)
        self.assertEqual(json.loads(child.stdout.read())["code"], "parent_gone")
        child.stdout.close()

    def test_it_leaves_when_stdin_closes(self):
        code = ("import sys, time; sys.dont_write_bytecode = True; sys.path.insert(0, %r); "
                "import nu9ve_stems_worker as w; w.watch_stdin(w.Protocol(sys.stdout)); time.sleep(30)") % str(HERE)
        child = subprocess.Popen([sys.executable, "-I", "-c", code], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 text=True)
        time.sleep(0.2)
        child.stdin.close()
        self.assertEqual(child.wait(timeout=10), worker.EXIT_PARENT_GONE)
        self.assertEqual(json.loads(child.stdout.read())["code"], "parent_gone")
        child.stdout.close()


if __name__ == "__main__":
    unittest.main(verbosity=1)
