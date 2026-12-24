#!/usr/bin/env python3
"""Writes data/recording-examples-v1.json, the examples of contracts/nu9ve-recording-v1.md.

State files go as JSON *text*, so each language reads them with its own parser. The functions below are a
reference of the consumer rules (folder, file name, state file, liveness, what a consumer derives, `seq` order,
session time from the epoch); writing the file runs every example through them, so an example that contradicts
the contract is never written.

    python3 -I scripts/recording-examples.py          rewrite the file
    python3 -I scripts/recording-examples.py --check  fail if the file is not what this script writes
"""

import base64
import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'recording-examples-v1.json'
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
UUID = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
RFC3339_UTC_MS = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z')
STATES = ('idle', 'preparing', 'recording', 'finalizing')
CAPTURES = ('screen', 'system_audio', 'microphone', 'camera')
CLOCKS = ('coremedia-host-clock', 'qpc')
MAX_BYTES = 4 * 1024
MAX_SAFE = 2 ** 53 - 1
REQUIRED = ('contract', 'app', 'app_version', 'pid', 'process_start_us', 'seq', 'state', 'session_id', 'epoch',
            'epoch_wall_clock', 'captures', 'ended_at', 'written_at')


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def recording_dir(platform, env, qa_root=None):
    """§1: the folder, or None when there is none (never a guess). `qa_root` is the app's QA root, if in QA."""
    override = env.get('NU9VE_RECORDING_DIR')
    if override is not None:
        absolute = override.startswith('/') if platform == 'macos' else re.match(r'[A-Za-z]:\\', override)
        return override if absolute else None
    if qa_root is not None:
        # The same relative path as under the user's folder, so QA never meets the real signal.
        if platform == 'macos':
            return qa_root + '/Library/Application Support/nu9ve/recording'
        return qa_root + '\\AppData\\Local\\nu9ve\\recording'
    if platform == 'macos' and env.get('HOME'):
        return env['HOME'] + '/Library/Application Support/nu9ve/recording'
    if platform == 'windows' and env.get('LOCALAPPDATA'):
        return env['LOCALAPPDATA'] + '\\nu9ve\\recording'
    return None


def listed(file_name):
    """§4: only `<app>.json` with a valid app name; temporaries and the rest are ignored."""
    return file_name.endswith('.json') and APP.fullmatch(file_name[:-5]) is not None


def problem(file_name, text):
    """§2: None when the state file is valid, otherwise the first reason it is not."""
    if len(text.encode('utf-8')) > MAX_BYTES:
        return 'too_large'
    if text.startswith('\ufeff'):
        return 'bom'
    try:
        doc = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(doc, dict):
        return 'not_object'
    for key in REQUIRED:
        if key not in doc:
            return 'missing_' + key
    if doc['contract'] != 'nu9ve-recording/1':
        return 'bad_contract'
    if not isinstance(doc['app'], str) or doc['app'] + '.json' != file_name or not APP.fullmatch(doc['app']):
        return 'app_mismatch'
    if not isinstance(doc['app_version'], str) or not doc['app_version']:
        return 'bad_app_version'
    if not is_int(doc['pid']) or not 1 <= doc['pid'] <= 2 ** 32 - 1:
        return 'bad_pid'
    if not is_int(doc['process_start_us']) or not 0 <= doc['process_start_us'] <= MAX_SAFE:
        return 'bad_process_start_us'
    if not is_int(doc['seq']) or not 1 <= doc['seq'] <= MAX_SAFE:
        return 'bad_seq'
    state = doc['state']
    if state not in STATES:
        return 'bad_state'
    if not isinstance(doc['written_at'], str) or not RFC3339_UTC.fullmatch(doc['written_at']):
        return 'bad_written_at'

    session = doc['session_id']
    if state == 'idle':
        if session is not None:
            return 'bad_session_id'
    elif not isinstance(session, str) or not UUID.fullmatch(session):
        return 'bad_session_id'

    epoch, wall = doc['epoch'], doc['epoch_wall_clock']
    if state in ('recording', 'finalizing'):
        if (not isinstance(epoch, dict) or epoch.get('clock') not in CLOCKS or not is_int(epoch.get('value'))
                or not is_int(epoch.get('timescale')) or not 0 < epoch['timescale'] <= MAX_SAFE
                or not -MAX_SAFE <= epoch['value'] <= MAX_SAFE):
            return 'bad_epoch'
        if not isinstance(wall, str) or not RFC3339_UTC_MS.fullmatch(wall):
            return 'bad_epoch_wall_clock'
    else:
        if epoch is not None:
            return 'bad_epoch'
        if wall is not None:
            return 'bad_epoch_wall_clock'

    captures = doc['captures']
    if (not isinstance(captures, list) or any(c not in CAPTURES for c in captures)
            or len(set(captures)) != len(captures)):
        return 'bad_captures'
    if (state == 'idle') != (captures == []):
        return 'bad_captures'

    ended = doc['ended_at']
    if state == 'finalizing':
        if not isinstance(ended, str) or not RFC3339_UTC.fullmatch(ended):
            return 'bad_ended_at'
    elif ended is not None:
        return 'bad_ended_at'
    return None


def alive(doc, processes):
    """Registry §4: the process exists, is the current user's and started at the same microsecond."""
    proc = processes.get(str(doc['pid']))
    return proc is not None and proc['own_user'] and proc['start_us'] == doc['process_start_us']


def status(file_name, text, processes):
    """`invalid`, `stale` or `live`. Invalid and stale count as idle (§4)."""
    if problem(file_name, text) is not None:
        return 'invalid'
    return 'live' if alive(load(text), processes) else 'stale'


def derive(files, processes):
    """§4 table: what a consumer derives from every file in the folder."""
    live = []
    for file_name in sorted(files):
        if listed(file_name) and status(file_name, files[file_name], processes) == 'live':
            live.append(load(files[file_name]))
    sessions = [{'app': d['app'], 'session_id': d['session_id'], 'state': d['state'], 'captures': d['captures'],
                 'epoch': d['epoch']} for d in live if d['state'] != 'idle']
    return {
        'capturing': any(d['state'] == 'recording' for d in live),
        'quiet': any(d['state'] in ('preparing', 'recording') for d in live),
        'sessions': sessions,
    }


def newer(seen, doc):
    """§4: a notification is acted on only if its file has a higher `seq` for the same process."""
    if seen is None or (seen['pid'], seen['process_start_us']) != (doc['pid'], doc['process_start_us']):
        return True
    return doc['seq'] > seen['seq']


def session_time_us(epoch, now_ns):
    """§5: µs since the epoch, an integer; None before the epoch (no event is written then)."""
    epoch_ns = epoch['value'] * 1_000_000_000 // epoch['timescale']
    if now_ns < epoch_ns:
        return None
    return (now_ns - epoch_ns) // 1000


SESSION = 'ded6fcd1-7019-42e1-835e-c25896147a7f'
EPOCH = {'clock': 'coremedia-host-clock', 'value': 123456789000, 'timescale': 1000000000}
# Windows: QueryPerformanceCounter, in units of 100 ns.
QPC = {'clock': 'qpc', 'value': 987654321012, 'timescale': 10000000}


def doc(**changes):
    base = {
        'contract': 'nu9ve-recording/1', 'app': 'stalker', 'app_version': '0.6.0', 'pid': 5120,
        'process_start_us': 1795600000123456, 'seq': 7, 'state': 'recording', 'session_id': SESSION,
        'epoch': EPOCH, 'epoch_wall_clock': '2026-11-27T18:00:00.123Z',
        'captures': ['screen', 'system_audio', 'microphone'], 'ended_at': None,
        'written_at': '2026-11-27T18:00:00.125Z',
    }
    for key, value in changes.items():
        if value is ...:
            base.pop(key)
        else:
            base[key] = value
    return base


def text(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


IDLE = dict(state='idle', session_id=None, epoch=None, epoch_wall_clock=None, captures=[], seq=1)
PREPARING = dict(state='preparing', epoch=None, epoch_wall_clock=None, seq=6)
FINALIZING = dict(state='finalizing', ended_at='2026-11-27T18:12:31Z', seq=8)


def build():
    record_cases = []

    def case(name, body, want, file_name='stalker.json'):
        got = problem(file_name, body)
        assert got == want, (name, got, want)
        entry = {'name': name, 'file': file_name, 'text': body, 'problem': want}
        if body.startswith('\ufeff'):
            # Some parsers (Foundation's JSONSerialization) drop a leading U+FEFF from a string: the bytes say it.
            entry['bytes_base64'] = base64.b64encode(body.encode('utf-8')).decode('ascii')
        record_cases.append(entry)

    case('recording', text(doc()), None)
    case('idle', text(doc(**IDLE)), None)
    case('preparing: session, no epoch yet', text(doc(**PREPARING)), None)
    case('finalizing with ended_at', text(doc(**FINALIZING)), None)
    case('only the camera', text(doc(captures=['camera'])), None)
    case('unknown fields are ignored', text(doc(library='personal')), None)
    case('another producer', text(doc(app='escenario')), None, 'escenario.json')
    case('epoch with another timescale', text(doc(epoch={**EPOCH, 'value': 123456789, 'timescale': 1000})), None)
    case('recording on Windows', text(doc(epoch=QPC)), None)
    case('finalizing on Windows', text(doc(**FINALIZING, epoch=QPC)), None)
    case('not JSON', '{"contract":', 'not_json')
    case('NaN is not JSON', text(doc()).replace('5120', 'NaN'), 'not_json')
    case('too large', text(doc(note='x' * MAX_BYTES)), 'too_large')
    case('BOM', '\ufeff' + text(doc()), 'bom')
    case('missing seq', text(doc(seq=...)), 'missing_seq')
    case('missing ended_at even when null', text(doc(ended_at=...)), 'missing_ended_at')
    case('another major', text(doc(contract='nu9ve-recording/2')), 'bad_contract')
    case('app does not match the file', text(doc()), 'app_mismatch', 'nuun.json')
    case('pid zero', text(doc(pid=0)), 'bad_pid')
    case('pid as text', text(doc(pid='5120')), 'bad_pid')
    case('seq zero', text(doc(seq=0)), 'bad_seq')
    case('seq true is not an integer', text(doc(seq=True)), 'bad_seq')
    case('unknown state', text(doc(state='paused')), 'bad_state')
    case('session id in capitals', text(doc(session_id=SESSION.upper())), 'bad_session_id')
    case('recording without session', text(doc(session_id=None)), 'bad_session_id')
    case('idle with a session', text(doc(**{**IDLE, 'session_id': SESSION})), 'bad_session_id')
    case('recording without epoch', text(doc(epoch=None)), 'bad_epoch')
    case('epoch timescale zero', text(doc(epoch={**EPOCH, 'timescale': 0})), 'bad_epoch')
    case('epoch from another clock', text(doc(epoch={**EPOCH, 'clock': 'wall-clock'})), 'bad_epoch')
    case('clock names are exact', text(doc(epoch={**QPC, 'clock': 'QPC'})), 'bad_epoch')
    case('preparing with an epoch', text(doc(**{**PREPARING, 'epoch': EPOCH})), 'bad_epoch')
    case('wall clock without milliseconds', text(doc(epoch_wall_clock='2026-11-27T18:00:00Z')),
         'bad_epoch_wall_clock')
    case('unknown capture', text(doc(captures=['screen', 'webcam'])), 'bad_captures')
    case('repeated capture', text(doc(captures=['screen', 'screen'])), 'bad_captures')
    case('recording nothing', text(doc(captures=[])), 'bad_captures')
    case('idle with captures', text(doc(**{**IDLE, 'captures': ['screen']})), 'bad_captures')
    case('finalizing without ended_at', text(doc(state='finalizing')), 'bad_ended_at')
    case('recording with ended_at', text(doc(ended_at='2026-11-27T18:12:31Z')), 'bad_ended_at')
    case('written_at in local time', text(doc(written_at='2026-11-27T11:00:00-07:00')), 'bad_written_at')

    live = {'5120': {'own_user': True, 'start_us': 1795600000123456}}
    liveness_cases = []
    for name, procs, want in [
        ('the process that wrote it', live, 'live'),
        ('the process is gone: it died recording', {}, 'stale'),
        ('pid reused by another process', {'5120': {'own_user': True, 'start_us': 1795600099000000}}, 'stale'),
        ('pid of another user', {'5120': {'own_user': False, 'start_us': 1795600000123456}}, 'stale'),
    ]:
        got = status('stalker.json', text(doc()), procs)
        assert got == want, name
        liveness_cases.append({'name': name, 'file': 'stalker.json', 'text': text(doc()), 'processes': procs,
                               'status': want})
    assert status('stalker.json', text(doc(pid=0)), live) == 'invalid'
    liveness_cases.append({'name': 'an invalid file is never live', 'file': 'stalker.json',
                           'text': text(doc(pid=0)), 'processes': live, 'status': 'invalid'})

    stage = {'escenario.json': text(doc(app='escenario', pid=6200, process_start_us=1795600050000000,
                                        session_id='0b1c2d3e-4f50-4617-8899-aabbccddeeff', captures=['camera']))}
    both = {'5120': live['5120'], '6200': {'own_user': True, 'start_us': 1795600050000000}}
    derive_cases = []
    for name, files, procs in [
        ('empty folder', {}, live),
        ('recording', {'stalker.json': text(doc())}, live),
        ('recording on Windows', {'stalker.json': text(doc(epoch=QPC))}, live),
        ('preparing: quiet, not capturing yet', {'stalker.json': text(doc(**PREPARING))}, live),
        ('finalizing: neither quiet nor capturing', {'stalker.json': text(doc(**FINALIZING))}, live),
        ('idle', {'stalker.json': text(doc(**IDLE))}, live),
        ('died recording: counts as idle', {'stalker.json': text(doc())}, {}),
        ('an invalid file counts as idle', {'stalker.json': text(doc(epoch=None))}, live),
        ('temporaries are not listed', {'.stalker.json.3f2a.tmp': text(doc())}, live),
        ('two producers at once', {'stalker.json': text(doc(**FINALIZING)), **stage}, both),
    ]:
        derive_cases.append({'name': name, 'files': files, 'processes': procs, 'derived': derive(files, procs)})
    by_name = {c['name']: c['derived'] for c in derive_cases}
    assert by_name['recording']['capturing'] and by_name['recording']['quiet']
    assert by_name['recording on Windows'] == {**by_name['recording'], 'sessions': [
        {**by_name['recording']['sessions'][0], 'epoch': QPC}]}
    assert by_name['preparing: quiet, not capturing yet'] == {
        'capturing': False, 'quiet': True,
        'sessions': [{'app': 'stalker', 'session_id': SESSION, 'state': 'preparing',
                      'captures': ['screen', 'system_audio', 'microphone'], 'epoch': None}]}
    assert not by_name['finalizing: neither quiet nor capturing']['quiet']
    assert by_name['died recording: counts as idle'] == {'capturing': False, 'quiet': False, 'sessions': []}
    assert len(by_name['two producers at once']['sessions']) == 2

    seen = {'pid': 5120, 'process_start_us': 1795600000123456, 'seq': 7}
    order_cases = []
    for name, prev, cur, want in [
        ('first one seen', None, doc(), True),
        ('higher seq', seen, doc(seq=8), True),
        ('same seq: a repeated notification', seen, doc(), False),
        ('lower seq: an old notification', seen, doc(seq=6), False),
        ('a new process starts again at 1', seen, doc(seq=1, process_start_us=1795600099000000), True),
    ]:
        got = newer(prev, cur)
        assert got == want, name
        order_cases.append({'name': name, 'seen': prev, 'file': {k: cur[k] for k in ('pid', 'process_start_us', 'seq')},
                            'act': want})

    epoch_ns = 123456789000
    qpc_ns = 98_765_432_101_200
    time_cases = []
    for name, epoch, now_ns, want in [
        ('at the epoch', EPOCH, epoch_ns, 0),
        ('12.5 s later', EPOCH, epoch_ns + 12_500_000_000, 12_500_000),
        ('sub-microsecond is truncated', EPOCH, epoch_ns + 1_999, 1),
        ('before the epoch: no event', EPOCH, epoch_ns - 1, None),
        ('epoch in milliseconds', {**EPOCH, 'value': 123456, 'timescale': 1000}, 123_456_000_000 + 1_000_000, 1000),
        ('qpc: at the epoch', QPC, qpc_ns, 0),
        ('qpc: 12.5 s later', QPC, qpc_ns + 12_500_000_000, 12_500_000),
        ('qpc: nine units are not a microsecond', QPC, qpc_ns + 900, 0),
        ('qpc: one unit before the epoch', QPC, qpc_ns - 100, None),
        ('timescale that does not divide', {**EPOCH, 'value': 1, 'timescale': 3}, 333_333_334, 0),
    ]:
        got = session_time_us(epoch, now_ns)
        assert got == want, (name, got)
        time_cases.append({'name': name, 'epoch': epoch, 'now_ns': now_ns, 't_us': want})

    folders = [
        ('macos', {'HOME': '/Users/ana'}, None, '/Users/ana/Library/Application Support/nu9ve/recording'),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, None, 'C:\\Users\\ana\\AppData\\Local\\nu9ve\\recording'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_RECORDING_DIR': '/tmp/qa/recording'}, None, '/tmp/qa/recording'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_RECORDING_DIR': 'qa/recording'}, None, None),
        ('windows', {}, None, None),
        ('macos', {'HOME': '/Users/ana'}, '/tmp/qa-stalker', '/tmp/qa-stalker/Library/Application Support/nu9ve/recording'),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, 'D:\\qa', 'D:\\qa\\AppData\\Local\\nu9ve\\recording'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_RECORDING_DIR': '/tmp/qa/recording'}, '/tmp/qa-stalker', '/tmp/qa/recording'),
    ]
    folder_cases = []
    for platform, env, qa_root, want in folders:
        got = recording_dir(platform, env, qa_root)
        assert got == want, (platform, env, qa_root, got)
        folder_cases.append({'platform': platform, 'env': env, 'qa_root': qa_root, 'dir': want})

    name_cases = []
    for file_name, want in [('stalker.json', True), ('escenario.json', True), ('.stalker.json.3f2a.tmp', False),
                            ('Stalker.json', False), ('stalker', False)]:
        assert listed(file_name) == want, file_name
        name_cases.append({'file': file_name, 'listed': want})

    document = {
        'contract': 'contracts/nu9ve-recording-v1.md',
        'regenerate': 'python3 -I scripts/recording-examples.py',
        'note': 'folders: §1, qa_root is the app\'s QA root or null; names: which files a consumer lists (§4); records: problem null means valid (§2), bytes_base64 when the text starts with a BOM that a parser may drop; '
                'liveness: status against a process table (registry §4); derive: capturing, quiet and sessions '
                'from a whole folder (§4); order: whether a notification is acted on (§4); session_time: t in µs '
                'from the epoch (§5).',
        'folders': folder_cases,
        'names': name_cases,
        'records': record_cases,
        'liveness': liveness_cases,
        'derive': derive_cases,
        'order': order_cases,
        'session_time': time_cases,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    body = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != body:
            print('%s is out of date: python3 -I scripts/recording-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(body, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
