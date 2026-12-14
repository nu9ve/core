#!/usr/bin/env python3
"""Writes data/stems-worker-examples-v1.json, the examples of contracts/nu9ve-stems-worker-v1.md.

The functions below are a reference of what the launcher reads: the probe reply (§2), the event lines (§3), the
result (§5) and the outcome of a run (§7). Requests go through the worker's own argument check
(python/nu9ve-stems-worker), so an example the worker would answer otherwise is never written.

    python3 -I scripts/stems-worker-examples.py          rewrite the file
    python3 -I scripts/stems-worker-examples.py --check  fail if the file is not what this script writes
"""

import json
import math
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'python' / 'nu9ve-stems-worker'))
import nu9ve_stems_worker as worker  # noqa: E402

OUT = ROOT / 'data' / 'stems-worker-examples-v1.json'
CONTRACT = 'nu9ve-stems-worker/1'
STAGES = ('loading', 'separating', 'writing', 'complete', 'error')
CODE = re.compile(r'[a-z][a-z0-9_]{0,63}')
VERSION = re.compile(r'\S{1,64}')
MAX_RESULT = 64 * 1024


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def request_code(argv):
    """§1: None when the worker takes the request, else the error code it answers (exit 2)."""
    try:
        worker.parse(argv)
    except worker.WorkerError as error:
        return error.code
    return None


def probe_problem(text):
    """§2: None for a valid probe reply, else why not."""
    try:
        reply = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(reply, dict):
        return 'not_object'
    if reply.get('contract') != CONTRACT:
        return 'contract'
    packages = reply.get('packages')
    if not isinstance(packages, dict) or not all(
            isinstance(v, str) and VERSION.fullmatch(v) for v in packages.values()):
        return 'packages'
    if not isinstance(reply.get('python'), str) or not isinstance(reply.get('appleSilicon'), bool):
        return 'fields'
    engines = reply.get('engines')
    if not isinstance(engines, list) or any(e not in worker.ENGINES or e not in packages for e in engines):
        return 'engines'
    if len(set(engines)) != len(engines) or engines != [e for e in worker.ENGINES if e in engines]:
        return 'engines'
    if not reply['appleSilicon'] and any(e != 'demucs' for e in engines):
        return 'engines'
    for device in ('mps', 'cuda'):
        if device in reply and not isinstance(reply[device], bool):
            return 'devices'
    return None


def read_event(line):
    """§3 and §7.1: the event of one stdout line, or None when the reader skips it."""
    try:
        event = load(line)
    except ValueError:
        return None
    if not isinstance(event, dict) or event.get('stage') not in STAGES:
        return None
    if event['stage'] == 'separating':
        fraction = event.get('fraction')
        if isinstance(fraction, bool) or not isinstance(fraction, (int, float)) or not math.isfinite(fraction) \
                or not 0 <= fraction <= 1:
            return None
    if event['stage'] == 'error':
        code = event.get('code')
        message = event.get('message')
        event = dict(stage='error', code=code if isinstance(code, str) and CODE.fullmatch(code) else 'failed',
                     message=message if isinstance(message, str) else '')
    return event


def result_problem(text, engine, model):
    """§5: None for a valid result.json of that request, else why not."""
    if text is None:
        return 'missing'
    if len(text.encode('utf-8')) > MAX_RESULT:
        return 'too_large'
    try:
        result = load(text)
    except ValueError:
        return 'not_json'
    version = result.get('version') if isinstance(result, dict) else None
    if isinstance(version, bool) or not isinstance(version, int) or version != 1:
        return 'version'
    if result.get('engine') != engine or result.get('model') != model:
        return 'request'
    rate = result.get('rate')
    if isinstance(rate, bool) or not isinstance(rate, int) or not 1 <= rate <= 768000:
        return 'rate'
    stems = result.get('stems')
    if not isinstance(stems, list) or not all(isinstance(s, dict) for s in stems):
        return 'stems'
    names = [s.get('name') for s in stems]
    if sorted(map(str, names)) != sorted(worker.MODELS[model]) or len(set(names)) != len(names):
        return 'stems'
    if any(s.get('file') != '%s.wav' % s['name'] for s in stems):
        return 'file'
    return None


def outcome(engine, model, lines, exit_code, cancelled, result):
    """§7: what the launcher makes of a finished run."""
    fraction, stages, error, complete = 0.0, [], None, False
    for line in lines:
        event = read_event(line)
        if event is None:
            continue
        if not stages or stages[-1] != event['stage']:
            stages.append(event['stage'])
        if event['stage'] == 'separating':
            fraction = max(fraction, float(event['fraction']))
        elif event['stage'] == 'error':
            error = dict(code=event['code'], message=event['message'])
        elif event['stage'] == 'complete':
            complete = True
    view = dict(stages=stages, fraction=fraction)
    if cancelled:
        view.update(outcome='cancelled', error=None)
    elif error is not None:
        view.update(outcome='failed', error=error)
    elif exit_code != 0:
        view.update(outcome='failed', error=dict(code='crashed', message=''))
    elif not complete:
        view.update(outcome='failed', error=dict(code='incomplete', message=''))
    else:
        problem = result_problem(result, engine, model)
        if problem is None:
            view.update(outcome='complete', error=None)
        else:
            view.update(outcome='failed', error=dict(code='bad_result', message=problem))
    return view


def dumps(value):
    return json.dumps(value, separators=(',', ':'))


def result_text(engine, model, rate=44100, names=None, **extra):
    names = list(worker.MODELS[model]) if names is None else names
    value = dict(version=1, contract=CONTRACT, engine=engine, model=model, rate=rate,
                 stems=[dict(name=n, file=n + '.wav') for n in names])
    value.update(extra)
    return dumps(value)


BASE = ['--input', '/work/job/input.wav', '--output', '/work/job/out', '--cache', '/data/models']
REQUESTS = [
    ['--probe'],
    ['--probe', '--devices'],
    ['--engine', 'demucs-mlx', '--model', 'htdemucs'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs_ft', '--device', 'cuda'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs_6s', '--device', 'mps', '--parent', '4242'] + BASE,
    ['--engine', 'mlx-audio-separator', '--model', 'roformer-vocals', '--watch-stdin'] + BASE,
    ['--engine', 'demucs-mlx', '--model', 'htdemucs', '--device', 'cpu'] + BASE,
    ['--engine', 'demucs'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs', '--input', '/work/job/input.wav', '--output', '/work/job/out'],
    ['--engine', 'demucs', '--model', 'mdx_extra'] + BASE,
    ['--engine', 'demucs', '--model', 'roformer-vocals'] + BASE,
    ['--engine', 'mlx-audio-separator', '--model', 'htdemucs'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs', '--device', 'tpu'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs', '--devices'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs', '--parent', '0'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs', '--group'] + BASE,
    ['--engine', 'demucs', '--model', 'htdemucs', '--dev', 'cpu'] + BASE,
]

PROBES = [
    {'contract': CONTRACT, 'packages': {'demucs-mlx': '1.6.1', 'mlx-audio-separator': '0.1.20'},
     'python': '3.10.13', 'appleSilicon': True, 'engines': ['demucs-mlx', 'mlx-audio-separator']},
    {'contract': CONTRACT, 'packages': {'demucs': '4.0.1', 'demucs-mlx': '1.6.1'}, 'python': '3.11.9',
     'appleSilicon': True, 'engines': ['demucs-mlx', 'demucs'], 'mps': True, 'cuda': False},
    {'contract': CONTRACT, 'packages': {'demucs': '4.0.1'}, 'python': '3.12.4', 'appleSilicon': False,
     'engines': ['demucs'], 'mps': False, 'cuda': True},
    {'contract': CONTRACT, 'packages': {}, 'python': '3.9.6', 'appleSilicon': False, 'engines': []},
    {'contract': CONTRACT, 'packages': {'demucs': '4.0.1'}, 'python': '3.12.4', 'appleSilicon': False,
     'engines': ['demucs'], 'extra': {'ignored': True}},
]
BAD_PROBES = [
    'Traceback (most recent call last):',
    '[]',
    dumps({'packages': {}, 'python': '3.9.6', 'appleSilicon': False, 'engines': []}),
    dumps({'contract': CONTRACT, 'packages': {'demucs': 4}, 'python': '3.9.6', 'appleSilicon': False,
           'engines': ['demucs']}),
    dumps({'contract': CONTRACT, 'packages': {}, 'python': '3.9.6', 'appleSilicon': 'yes', 'engines': []}),
    dumps({'contract': CONTRACT, 'packages': {'demucs-mlx': '1.6.1'}, 'python': '3.9.6', 'appleSilicon': False,
           'engines': ['demucs-mlx']}),
    dumps({'contract': CONTRACT, 'packages': {}, 'python': '3.9.6', 'appleSilicon': True, 'engines': ['demucs']}),
    dumps({'contract': CONTRACT, 'packages': {'demucs': '4.0.1', 'demucs-mlx': '1.6.1'}, 'python': '3.9.6',
           'appleSilicon': True, 'engines': ['demucs', 'demucs-mlx']}),
    dumps({'contract': CONTRACT, 'packages': {}, 'python': '3.9.6', 'appleSilicon': False, 'engines': [],
           'mps': 1}),
]

LOADING = '{"stage":"loading"}'
WRITING = '{"stage":"writing"}'
COMPLETE = '{"stage":"complete"}'


def separating(*fractions):
    return ['{"stage":"separating","fraction":%s}' % repr(float(f)) for f in fractions]


RUNS = [
    ('a bag of four, every stem', 'demucs', 'htdemucs_ft',
     [LOADING] + separating(0, 0.1, 0.25, 0.5, 0.75, 1) + [WRITING, COMPLETE], 0, False,
     result_text('demucs', 'htdemucs_ft')),
    ('voice and instrumental', 'mlx-audio-separator', 'roformer-vocals',
     [LOADING] + separating(0, 0.5, 1) + [WRITING, COMPLETE], 0, False,
     result_text('mlx-audio-separator', 'roformer-vocals')),
    ('six stems, unknown result fields ignored', 'demucs-mlx', 'htdemucs_6s',
     [LOADING] + separating(0, 1) + [WRITING, COMPLETE], 0, False,
     result_text('demucs-mlx', 'htdemucs_6s', rate=48000, seconds=12.5)),
    ('a line that is not an event, a fraction that goes down, an unknown stage', 'demucs', 'htdemucs',
     [LOADING, 'Downloading: "https://example.invalid/htdemucs.th"', '{"stage":"downloading","fraction":0.4}']
     + separating(0, 0.6, 0.4) + ['{"stage":"separating","fraction":1.5}', '{"stage":"separating"}']
     + separating(1) + [WRITING, COMPLETE], 0, False, result_text('demucs', 'htdemucs')),
    ('the engine is not installed', 'demucs', 'htdemucs',
     [LOADING, '{"stage":"error","code":"missing_engine","message":"Engine demucs cannot load: No module named \'demucs\'"}'],
     1, False, None),
    ('the input is not a WAV', 'demucs-mlx', 'htdemucs',
     ['{"stage":"error","code":"bad_input","message":"Input is not a WAV file"}'], 1, False, None),
    ('a bad request', 'demucs', 'htdemucs',
     ['{"stage":"error","code":"bad_request","message":"Missing separation arguments: --cache"}'], 2, False, None),
    ('an error without a code', 'demucs', 'htdemucs',
     [LOADING] + separating(0, 0.3) + ['{"stage":"error","message":"CUDA out of memory"}'], 1, False, None),
    ('killed without a word', 'demucs', 'htdemucs', [LOADING] + separating(0, 0.3), None, False, None),
    ('cancelled with SIGTERM', 'demucs', 'htdemucs', [LOADING] + separating(0, 0.3), None, True, None),
    ('cancelled while it was finishing', 'demucs', 'htdemucs',
     [LOADING] + separating(0, 1) + [WRITING, COMPLETE], 0, True, result_text('demucs', 'htdemucs')),
    ('the parent went away', 'demucs', 'htdemucs',
     [LOADING, '{"stage":"error","code":"parent_gone","message":"The parent process ended"}'], 3, False, None),
    ('exit 0 without complete', 'demucs', 'htdemucs', [LOADING] + separating(0, 1) + [WRITING], 0, False, None),
    ('complete without result.json', 'demucs', 'htdemucs',
     [LOADING] + separating(0, 1) + [WRITING, COMPLETE], 0, False, None),
    ('a result for another model', 'demucs', 'htdemucs',
     [LOADING] + separating(0, 1) + [WRITING, COMPLETE], 0, False, result_text('demucs', 'htdemucs_6s')),
]

BAD_RESULTS = [
    ('demucs', 'htdemucs', 'not json'),
    ('demucs', 'htdemucs', dumps({'version': 2, 'engine': 'demucs', 'model': 'htdemucs', 'rate': 44100,
                                  'stems': []})),
    ('demucs', 'htdemucs', result_text('demucs', 'htdemucs').replace('"version":1', '"version":1.0')),
    ('demucs', 'htdemucs', result_text('demucs-mlx', 'htdemucs')),
    ('demucs', 'htdemucs', result_text('demucs', 'htdemucs', rate=0)),
    ('demucs', 'htdemucs', result_text('demucs', 'htdemucs', rate=44100.5)),
    ('demucs', 'htdemucs', result_text('demucs', 'htdemucs', names=['drums', 'bass', 'other'])),
    ('demucs', 'htdemucs', result_text('demucs', 'htdemucs', names=['drums', 'bass', 'other', 'vocals', 'vocals'])),
    ('mlx-audio-separator', 'roformer-vocals', result_text('mlx-audio-separator', 'roformer-vocals',
                                                           names=['vocals', 'no_vocals'])),
    ('demucs', 'htdemucs', dumps({'version': 1, 'engine': 'demucs', 'model': 'htdemucs', 'rate': 44100,
                                  'stems': [{'name': n, 'file': '../%s.wav' % n} for n in worker.FOUR]})),
]


def build():
    requests = [dict(argv=argv, code=request_code(argv)) for argv in REQUESTS]
    probes = [dict(text=dumps(p), problem=probe_problem(dumps(p))) for p in PROBES]
    probes += [dict(text=t, problem=probe_problem(t)) for t in BAD_PROBES]
    runs = []
    for name, engine, model, lines, exit_code, cancelled, result in RUNS:
        runs.append(dict(name=name, engine=engine, model=model, lines=lines, exit=exit_code, cancelled=cancelled,
                         result=result, expected=outcome(engine, model, lines, exit_code, cancelled, result)))
    results = [dict(engine=e, model=m, text=result_text(e, m), problem=None)
               for e, models in worker.ENGINE_MODELS.items() for m in models]
    results += [dict(engine=e, model=m, text=t, problem=result_problem(t, e, m)) for e, m, t in BAD_RESULTS]
    for case in probes[:len(PROBES)] + results[:-len(BAD_RESULTS)]:
        assert case['problem'] is None, case
    for case in probes[len(PROBES):] + results[-len(BAD_RESULTS):]:
        assert case['problem'] is not None, case
    data = {
        'contract': 'contracts/nu9ve-stems-worker-v1.md',
        'regenerate': 'python3 -I scripts/stems-worker-examples.py',
        'note': 'requests: code null means the worker takes it, else the error code it answers with exit 2 (§1). '
                'probes: problem null means valid (§2). runs: stdout lines in order, exit null means ended by a '
                'signal, cancelled means the launcher sent SIGTERM, result is the text of result.json or null; '
                'expected is what the launcher reads (§7): stages without repeats, the highest valid fraction, '
                'outcome and error. results: problem null means valid for that engine and model (§5).',
        'models': {m: list(s) for m, s in worker.MODELS.items()},
        'engine_models': {e: list(m) for e, m in worker.ENGINE_MODELS.items()},
        'requests': requests,
        'probes': probes,
        'runs': runs,
        'results': results,
    }
    return json.dumps(data, ensure_ascii=False, indent=1) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/stems-worker-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
