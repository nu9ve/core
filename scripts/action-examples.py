#!/usr/bin/env python3
"""Writes data/action-examples-v1.json, the examples of contracts/nu9ve-action-v1.md.

Records go as JSON *text*, so each language reads them with its own parser. The functions below are a
reference of the contract (the request, the record of §3, the rule that the fraction never goes back, and
what a client shows from a series of reads, §4); writing the file runs every example through them, so an
example that contradicts the contract is never written.

    python3 -I scripts/action-examples.py          rewrite the file
    python3 -I scripts/action-examples.py --check  fail if the file is not what this script writes
    python3 -I scripts/action-examples.py --server /path/to/engine serve-stdio
        send the request examples as frames (nu9ve-engine-v1 §1) and validate each reply
    python3 -I scripts/action-examples.py --lines --server /path/to/engine serve
        the same over NDJSON lines, for an engine that speaks lines on stdio
"""

import json
import re
import struct
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'action-examples-v1.json'
CONTRACT = 'nu9ve-action/1'
PROGRESS_ID = re.compile(r'[a-z0-9][a-z0-9._:-]{0,127}')
ACTION = re.compile(r'[a-z][a-z0-9_]{0,63}')
CODE = ACTION
APP_STAGE = re.compile(r'[a-z][a-z0-9-]{0,31}\.[a-z][a-z0-9_]{0,63}')
INSTANT = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
WINDOWS_ABSOLUTE = re.compile(r'[A-Za-z]:[\\/].*')
STAGES = ('preparing', 'listing', 'scanning', 'reviewing', 'copying', 'verifying', 'rendering', 'analyzing',
          'releasing', 'writing', 'finishing')
STATES = ('running', 'complete', 'failed', 'cancelled')
UNITS = ('bytes', 'files', 'items', 'seconds', 'work')
MAX_SAFE = 2 ** 53 - 1
MAX_RECORD = 256 * 1024
MAX_LOG = 60
MAX_WARNINGS = 20
MAX_FRAME = 1024 * 1024
ETA_AFTER_SECONDS = 5
ETA_AFTER_FRACTION = 0.02
ETA_PENDING_SECONDS = 15
NO_SIGNAL_SECONDS = 60


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def text_of(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def count_ok(value):
    return is_int(value) and 0 <= value <= MAX_SAFE


def short_text(value, limit):
    return isinstance(value, str) and 0 < len(value) <= limit and '\0' not in value


def instant(value):
    """The datetime of an RFC 3339 UTC instant with Z, or None."""
    if not isinstance(value, str) or INSTANT.fullmatch(value) is None:
        return None
    whole, _, fraction = value[:-1].partition('.')
    try:
        moment = datetime.strptime(whole, '%Y-%m-%dT%H:%M:%S').replace(tzinfo=timezone.utc)
    except ValueError:
        return None
    return moment.timestamp() + (float('0.' + fraction) if fraction else 0.0)


# §2 ------------------------------------------------------------------------------------------------------

def params_problem(params):
    """None when action_progress accepts the params, otherwise the error code."""
    if not isinstance(params, dict) or set(params) != {'progress_id'}:
        return 'invalid_params'
    value = params['progress_id']
    if not isinstance(value, str) or PROGRESS_ID.fullmatch(value) is None:
        return 'invalid_params'
    return None


# §3 ------------------------------------------------------------------------------------------------------

def counter_problem(value, name):
    """`{index, count, label}` of phase, plus `fraction` for step."""
    if not isinstance(value, dict):
        return 'bad_' + name
    allowed = {'index', 'count', 'label'} | ({'fraction'} if name == 'step' else set())
    if not set(value) <= allowed or not {'index', 'count', 'label'} <= set(value):
        return 'bad_' + name
    index, count = value['index'], value['count']
    if not is_int(index) or not is_int(count) or not 1 <= index <= count <= MAX_SAFE:
        return 'bad_' + name
    if not short_text(value['label'], 200):
        return 'bad_' + name
    fraction = value.get('fraction')
    if fraction is not None and (isinstance(fraction, bool) or not isinstance(fraction, (int, float))
                                 or not 0 <= fraction <= 1):
        return 'bad_' + name
    return None


def current_problem(value):
    if not isinstance(value, dict) or not short_text(value.get('name'), 255) or '/' in value['name']:
        return 'bad_current'
    for key in ('from', 'to', 'action'):
        if key in value and not isinstance(value[key], str):
            return 'bad_current'
    for key in ('file_done', 'file_total'):
        if key in value and not count_ok(value[key]):
            return 'bad_current'
    if 'file_done' in value and 'file_total' in value and value['file_done'] > value['file_total']:
        return 'bad_current'
    return None


def log_problem(value):
    if not isinstance(value, list) or len(value) > MAX_LOG:
        return 'bad_log'
    for entry in value:
        if not isinstance(entry, dict) or instant(entry.get('at')) is None:
            return 'bad_log'
        if not isinstance(entry.get('kind'), str) or ACTION.fullmatch(entry['kind']) is None:
            return 'bad_log'
        if not isinstance(entry.get('name'), str):
            return 'bad_log'
        for key in ('target', 'text'):
            if key in entry and not isinstance(entry[key], str):
                return 'bad_log'
    return None


def absolute(path):
    return isinstance(path, str) and (path.startswith('/') or WINDOWS_ABSOLUTE.fullmatch(path) is not None)


def outcome_problem(value):
    if not isinstance(value, dict) or not short_text(value.get('summary'), 500):
        return 'bad_outcome'
    warnings = value.get('warnings', [])
    if not isinstance(warnings, list) or len(warnings) > MAX_WARNINGS:
        return 'bad_outcome'
    for warning in warnings:
        if (not isinstance(warning, dict) or set(warning) != {'code', 'message'}
                or not isinstance(warning['code'], str) or CODE.fullmatch(warning['code']) is None
                or not short_text(warning['message'], 500)):
            return 'bad_outcome'
    receipt = value.get('receipt')
    if receipt is not None and not absolute(receipt):
        return 'bad_outcome'
    return None


def record_problem(record, progress_id):
    """None when `record` (the data of an action_progress reply) is valid for `progress_id`, otherwise why
    not. An `unknown` reply is valid with only its three fields."""
    if not isinstance(record, dict):
        return 'not_an_object'
    if len(text_of(record).encode('utf-8')) > MAX_RECORD:
        return 'too_large'
    if record.get('contract') != CONTRACT:
        return 'bad_contract'
    if record.get('progress_id') != progress_id:
        return 'other_progress_id'
    state = record.get('state')
    if state == 'unknown':
        return None if set(record) == {'contract', 'progress_id', 'state'} else 'unknown_with_fields'
    if state not in STATES:
        return 'bad_state'
    if not isinstance(record.get('action'), str) or ACTION.fullmatch(record['action']) is None:
        return 'bad_action'
    if 'label' in record and not short_text(record['label'], 200):
        return 'bad_label'
    stage = record.get('stage')
    if not isinstance(stage, str) or (stage not in STAGES and APP_STAGE.fullmatch(stage) is None):
        return 'bad_stage'
    for name in ('phase', 'step'):
        if name in record:
            problem = counter_problem(record[name], name)
            if problem:
                return problem
    done, total = record.get('overall_done'), record.get('overall_total', 'missing')
    if not count_ok(done):
        return 'bad_overall'
    if total != 'missing' and total is not None and not count_ok(total):
        return 'bad_overall'
    if total == 'missing':
        return 'bad_overall'
    if total and done > total:
        return 'done_over_total'
    if record.get('unit') not in UNITS:
        return 'bad_unit'
    for key in ('files_done', 'files_total'):
        if key in record and not count_ok(record[key]):
            return 'bad_files'
    if 'files_done' in record and 'files_total' in record and record['files_done'] > record['files_total']:
        return 'bad_files'
    if 'current' in record:
        problem = current_problem(record['current'])
        if problem:
            return problem
    if 'log' in record:
        problem = log_problem(record['log'])
        if problem:
            return problem
    if not isinstance(record.get('cancellable'), bool):
        return 'bad_cancellable'
    started, progressed, updated = (instant(record.get(k)) for k in ('started_at', 'progressed_at', 'updated_at'))
    if started is None or progressed is None or updated is None:
        return 'bad_instant'
    if not started <= progressed <= updated:
        return 'instants_out_of_order'
    if state == 'running':
        if total and done == total:
            return 'full_while_running'
        for key in ('outcome', 'error', 'resumable'):
            if key in record:
                return 'closing_while_running'
        return None
    # §3.4: a finished record
    if record['cancellable'] or record.get('current'):
        return 'still_working_after_end'
    if 'outcome' in record:
        problem = outcome_problem(record['outcome'])
        if problem:
            return problem
    if state == 'complete':
        if 'outcome' not in record:
            return 'complete_without_outcome'
        if 'error' in record or 'resumable' in record:
            return 'error_on_complete'
        if total and done != total:
            return 'complete_not_full'
        return None
    if not isinstance(record.get('resumable'), bool):
        return 'bad_resumable'
    if state == 'failed':
        error = record.get('error')
        if (not isinstance(error, dict) or set(error) != {'code', 'message'} or not isinstance(error['code'], str)
                or CODE.fullmatch(error['code']) is None or not short_text(error['message'], 500)):
            return 'bad_error'
    elif 'error' in record:
        return 'error_on_cancelled'
    return None


def fraction(record):
    total = record.get('overall_total')
    return record['overall_done'] / total if total else None


def step_problem(before, after):
    """§3.3 and §3.4 between two valid records of the same action, read in this order."""
    if before.get('state') == 'unknown' or after.get('state') == 'unknown':
        return None
    if after['started_at'] != before['started_at']:
        return None  # another action with the same id (§1)
    if before['state'] != 'running' and after['state'] == 'running':
        return 'running_after_end'
    if instant(after['updated_at']) < instant(before['updated_at']):
        return 'updated_went_back'
    a, b = fraction(before), fraction(after)
    if a is not None and b is not None and b < a:
        return 'fraction_went_back'
    return None


# §4 ------------------------------------------------------------------------------------------------------

def run_total(position, count, step_fraction):
    """§4.1: the total of a run of `count` steps while step `position` (from 1) goes at `step_fraction` (None
    without a total). The steps behind count whole; a position past the count makes the count grow."""
    count = max(count, position, 1)
    step = min(max(step_fraction or 0.0, 0.0), 1.0)
    value = min((max(position - 1, 0) + step) / count, 1.0)
    return {'count': count, 'shown': count > 1, 'fraction': value, 'percent': int(value * 100)}


def client_view(reads, progress_id):
    """What the common view shows after each read: `reads` is a list of {at, reply}, with `reply` the JSON
    text of the data. Returns one dict per read."""
    shown, best, seen_record, gone = [], None, False, False
    for read in reads:
        now = instant(read['at'])
        reply = load(read['reply'])
        problem = record_problem(reply, progress_id)
        if problem:
            last = dict(shown[-1]) if shown else {'display': 'preparing', 'percent': None, 'eta': 'none'}
            last['ignored'] = problem
            shown.append(last)
            continue
        if reply['state'] == 'unknown':
            gone = seen_record
            shown.append({'display': 'gone' if gone else 'preparing', 'percent': None, 'eta': 'none'})
            continue
        seen_record = True
        f = fraction(reply)
        if f is not None:
            best = f if best is None else max(best, f)
        percent = None if f is None else int(best * 100)
        state = reply['state']
        if state == 'complete':
            display = 'complete_with_warnings' if reply['outcome'].get('warnings') else 'complete'
            shown.append({'display': display, 'percent': 100 if f is not None else None, 'eta': 'none'})
            continue
        if state in ('failed', 'cancelled'):
            shown.append({'display': state, 'percent': percent, 'eta': 'none', 'resumable': reply['resumable']})
            continue
        elapsed = now - instant(reply['started_at'])
        if now - instant(reply['updated_at']) > NO_SIGNAL_SECONDS:
            display = 'no_signal'
        else:
            display = 'running'
        if best is None or elapsed < ETA_AFTER_SECONDS or best < ETA_AFTER_FRACTION:
            eta = 'none'
        elif now - instant(reply['progressed_at']) > ETA_PENDING_SECONDS:
            eta = 'pending'
        else:
            eta = 'shown'
        shown.append({'display': display, 'percent': percent, 'eta': eta})
    return shown


# Examples ------------------------------------------------------------------------------------------------

PID = 'ingreso-2026-11-26-1'
TOTAL = 4_000_000_000


def running(**changes):
    record = {
        'contract': CONTRACT, 'progress_id': PID, 'action': 'ingest',
        'label': 'Copiando y verificando la tarjeta A7S-03', 'state': 'running', 'stage': 'copying',
        'overall_done': 0, 'overall_total': TOTAL, 'unit': 'bytes', 'files_done': 0, 'files_total': 540,
        'current': {'name': 'C0001.MP4', 'from': 'A7S-03', 'to': 'MEDIA502', 'action': 'copy',
                    'file_done': 0, 'file_total': 104857600},
        'log': [], 'cancellable': True, 'started_at': '2026-11-26T18:00:00Z',
        'progressed_at': '2026-11-26T18:00:00Z', 'updated_at': '2026-11-26T18:00:00Z',
    }
    record.update(changes)
    return {k: v for k, v in record.items() if v is not DROP}


DROP = object()


def finished(state, **changes):
    record = running(state=state, stage='finishing', current=DROP, cancellable=False,
                     progressed_at='2026-11-26T18:40:00Z', updated_at='2026-11-26T18:40:00Z')
    record.update(changes)
    return {k: v for k, v in record.items() if v is not DROP}


UNKNOWN = {'contract': CONTRACT, 'progress_id': PID, 'state': 'unknown'}
COMPLETE = finished('complete', overall_done=TOTAL, files_done=540,
                    outcome={'summary': '540 archivos copiados y verificados en MEDIA502', 'warnings': [],
                             'receipt': '/Volumes/MEDIA502/.nu9ve/apps/nuun/receipts/ingreso-2026-11-26-1.json'})


def build():
    requests = []
    for name, params, ok in [
        ('a progress id', {'progress_id': PID}, True),
        ('an id the engine does not know is answered, not an error', {'progress_id': 'no-existe'}, True),
        ('a uuid', {'progress_id': '3f2a8c1e-5b7d-4e9a-8c21-0d4f6b2a9e17'}, True),
        ('no progress id', {}, False),
        ('an unknown parameter', {'progress_id': PID, 'verbose': True}, False),
        ('upper case is not an id', {'progress_id': 'Ingreso-1'}, False),
        ('a number is not an id', {'progress_id': 7}, False),
    ]:
        assert (params_problem(params) is None) == ok, name
        case = {'name': name, 'request': text_of({'id': len(requests) + 1, 'method': 'action_progress',
                                                  'params': params}), 'ok': ok}
        if not ok:
            case['code'] = params_problem(params)
        requests.append(case)

    log = [{'at': '2026-11-26T18:02:11Z', 'kind': 'copied', 'name': 'C0211.MP4', 'target': 'MEDIA502'}]
    valid = [
        ('copying, in bytes', running(overall_done=1_600_000_000, files_done=211, log=log,
                                      progressed_at='2026-11-26T18:02:12Z', updated_at='2026-11-26T18:02:12Z')),
        ('total not known yet: an indeterminate bar', running(stage='listing', overall_total=None, files_total=DROP,
                                                              current=DROP)),
        ('Clipper: work units with phase and step',
         running(action='export', label='Exportando el proyecto', stage='rendering', unit='work',
                 overall_done=1600, overall_total=10000, files_done=DROP, files_total=DROP, current=DROP,
                 phase={'index': 2, 'count': 7, 'label': 'Render group 1/1'},
                 step={'index': 4, 'count': 8, 'label': 'Compose canvas', 'fraction': 0.09},
                 progressed_at='2026-11-26T18:02:13Z', updated_at='2026-11-26T18:02:13Z')),
        ('an app stage with its prefix', running(action='release', stage='nuun.metadata_backup_after')),
        ('a scan counts items', running(action='scan', stage='scanning', unit='items', overall_done=332,
                                        overall_total=None, files_done=DROP, files_total=DROP, current=DROP,
                                        updated_at='2026-11-26T18:00:05Z')),
        ('an unknown field is ignored', running(nuun_released_files=0)),
        ('complete', COMPLETE),
        ('complete, with a warning', finished('complete', overall_done=TOTAL, files_done=540, outcome={
            'summary': '532 archivos respaldados en MEDIA502', 'receipt': None, 'warnings': [
                {'code': 'changed_during_copy',
                 'message': '8 archivos cambiaron durante la copia: entran en el próximo respaldo'}]})),
        ('failed, resumable, with what got done', finished('failed', overall_done=1_600_000_000, files_done=211,
                                                           outcome={'summary': '211 de 540 archivos copiados'},
                                                           error={'code': 'disk_full',
                                                                  'message': 'MEDIA502 se llenó'},
                                                           resumable=True)),
        ('cancelled, nothing done', finished('cancelled', resumable=False)),
        ('unknown', UNKNOWN),
    ]
    for name, record in valid:
        assert record_problem(record, PID) is None, (name, record_problem(record, PID))

    invalid = [
        ('another contract', running(contract='nu9ve-action/2'), 'bad_contract'),
        ('another progress id', running(progress_id='otro'), 'other_progress_id'),
        ('unknown with more fields', dict(UNKNOWN, stage='copying'), 'unknown_with_fields'),
        ('a state outside the list', running(state='paused'), 'bad_state'),
        ('a stage without prefix outside the list', running(stage='uploading'), 'bad_stage'),
        ('done over total', running(overall_done=TOTAL + 1), 'done_over_total'),
        ('no overall_total at all', running(overall_total=DROP), 'bad_overall'),
        ('a boolean is not a count', running(overall_done=True), 'bad_overall'),
        ('another unit', running(unit='percent'), 'bad_unit'),
        ('a path in current.name', running(current={'name': 'DCIM/C0001.MP4'}), 'bad_current'),
        ('a log of 61 entries', running(log=log * 61), 'bad_log'),
        ('an instant without Z', running(updated_at='2026-11-26T18:00:00+00:00'), 'bad_instant'),
        ('progressed after updated', running(progressed_at='2026-11-26T18:00:09Z'), 'instants_out_of_order'),
        ('100 % while running', running(overall_done=TOTAL), 'full_while_running'),
        ('a phase past its count', running(phase={'index': 8, 'count': 7, 'label': 'x'}), 'bad_phase'),
        ('complete but not full', dict(COMPLETE, overall_done=1), 'complete_not_full'),
        ('complete and still cancellable', dict(COMPLETE, cancellable=True), 'still_working_after_end'),
        ('complete without outcome', finished('complete', overall_done=TOTAL), 'complete_without_outcome'),
        ('failed without error', finished('failed', resumable=True), 'bad_error'),
        ('failed without resumable', finished('failed', error={'code': 'disk_full', 'message': 'lleno'}),
         'bad_resumable'),
    ]
    assert record_problem(running(nuun_blob='x' * MAX_RECORD), PID) == 'too_large'  # kept out of the file: 256 KiB
    for name, record, why in invalid:
        assert record_problem(record, PID) == why, (name, record_problem(record, PID), why)

    def at(seconds):
        return '2026-11-26T18:%02d:%02dZ' % divmod(seconds, 60)

    def tick(seconds, done, progressed=None, **changes):
        return running(overall_done=done, progressed_at=at(seconds if progressed is None else progressed),
                       updated_at=at(seconds), **changes)

    sequences = [
        ('a copy from start to end, with a pause in the middle', [
            (at(0), UNKNOWN),
            (at(1), tick(1, 0, progressed=0)),
            (at(3), tick(3, TOTAL // 100)),
            (at(6), tick(6, TOTAL // 10)),
            (at(25), tick(25, TOTAL // 10, progressed=6)),
            (at(27), tick(27, TOTAL // 2)),
            (at(40), COMPLETE),
        ]),
        ('the heartbeat stops and comes back', [
            (at(10), tick(10, TOTAL // 5)),
            (at(80), tick(10, TOTAL // 5)),
            (at(85), tick(85, TOTAL // 5 + 1)),
        ]),
        ('an engine that moves the bar back: the view keeps the highest', [
            (at(10), tick(10, TOTAL // 2)),
            (at(11), tick(11, TOTAL // 4)),
        ]),
        ('an invalid read keeps the last valid one', [
            (at(10), tick(10, TOTAL // 5)),
            (at(11), running(state='paused')),
        ]),
        ('the record is gone after the end', [
            (at(10), tick(10, TOTAL // 5)),
            (at(30), UNKNOWN),
        ]),
        ('it fails and can resume', [
            (at(10), tick(10, TOTAL // 4)),
            (at(20), finished('failed', overall_done=TOTAL // 4, progressed_at=at(10), updated_at=at(20),
                              error={'code': 'disk_full', 'message': 'MEDIA502 se llenó'}, resumable=True,
                              outcome={'summary': '108 de 540 archivos copiados'})),
        ]),
    ]
    written = []
    for name, reads in sequences:
        texts = [{'at': when, 'reply': text_of(reply)} for when, reply in reads]
        shown = client_view(texts, PID)
        problems = []
        for before, after in zip(reads, reads[1:]):
            b, a = before[1], after[1]
            if record_problem(b, PID) is None and record_problem(a, PID) is None:
                problems.append(step_problem(b, a))
            else:
                problems.append(None)
        written.append({'name': name, 'reads': [dict(t, shows=s) for t, s in zip(texts, shown)],
                        'steps': problems})
    by_name = {s['name']: [r['shows'] for r in s['reads']] for s in written}
    copy_shows = by_name['a copy from start to end, with a pause in the middle']
    assert [s['eta'] for s in copy_shows] == ['none', 'none', 'none', 'shown', 'pending', 'shown', 'none']
    assert copy_shows[0]['display'] == 'preparing' and copy_shows[-1]['display'] == 'complete'
    assert by_name['the heartbeat stops and comes back'][1]['display'] == 'no_signal'
    assert by_name['the heartbeat stops and comes back'][2]['display'] == 'running'
    assert by_name['an engine that moves the bar back: the view keeps the highest'][1]['percent'] == 50
    assert written[2]['steps'] == ['fraction_went_back']
    assert by_name['an invalid read keeps the last valid one'][1]['ignored'] == 'bad_state'
    assert by_name['the record is gone after the end'][1]['display'] == 'gone'
    assert by_name['it fails and can resume'][1] == {'display': 'failed', 'percent': 25, 'eta': 'none',
                                                     'resumable': True}

    runs = []
    for name, position, count, step in [
        ('one step: the total is the step', 1, 1, 0.5),
        ('second of six, a quarter in', 2, 6, 0.25),
        ('the last step done', 6, 6, 1.0),
        ('a step without a total counts nothing yet', 3, 4, None),
        ('a step past the count makes the count grow', 5, 3, 0.5),
        ('a step fraction above one is one', 2, 4, 1.7),
        ('a third of three, truncated', 1, 3, 0.999),
    ]:
        runs.append({'name': name, 'position': position, 'count': count, 'step_fraction': step,
                     'total': run_total(position, count, step)})
    assert runs[1]['total']['percent'] == 20 and runs[4]['total']['count'] == 5
    assert runs[6]['total']['percent'] == 33 and not runs[0]['total']['shown']

    document = {
        'contract': 'contracts/nu9ve-action-v1.md',
        'regenerate': 'python3 -I scripts/action-examples.py',
        'note': 'requests: action_progress requests (§2) with the expected reply; valid and invalid: records (§3) '
                'for progress_id ' + PID + ', or why each invalid one is not valid; sequences: reads of one '
                'action at the instant `at`, what the common view shows after each (§4: display, percent '
                'truncated, eta none/shown/pending, the problem of a read it ignored) and, for each pair of '
                'valid records in a row, the §3.3 problem or null. runs: the total of a run of several steps (§4.1), '
                'with the count it shows, whether it is shown, its fraction and its truncated percent.',
        'requests': requests,
        'valid': [{'name': n, 'record': text_of(r)} for n, r in valid],
        'invalid': [{'name': n, 'record': text_of(r), 'problem': w} for n, r, w in invalid],
        'sequences': written,
        'runs': runs,
    }
    return json.dumps(document, ensure_ascii=False, indent=1) + '\n'


# --server ------------------------------------------------------------------------------------------------

def run_server(command, lines=False):
    cases = load(OUT.read_text(encoding='utf-8'))['requests']
    if lines:
        wire = b''.join(c['request'].encode('utf-8') + b'\n' for c in cases)
    else:
        wire = b''.join(struct.pack('>I', len(c['request'].encode('utf-8'))) + c['request'].encode('utf-8')
                        for c in cases)
    result = subprocess.run(command, input=wire, stdout=subprocess.PIPE, check=True, timeout=60)
    out, replies = result.stdout, []
    if lines:
        replies = [load(line) for line in out.decode('utf-8').splitlines() if line.strip()]
        out = b''
    while out:
        if len(out) < 4:
            raise ValueError('truncated frame header')
        (size,) = struct.unpack('>I', out[:4])
        if not 0 < size <= MAX_FRAME or len(out) < 4 + size:
            raise ValueError('bad frame')
        replies.append(load(out[4:4 + size].decode('utf-8')))
        out = out[4 + size:]
    if len(replies) != len(cases):
        raise ValueError('expected %d replies, received %d' % (len(cases), len(replies)))
    for case, reply in zip(cases, replies):
        request = load(case['request'])
        if reply.get('id') != request['id'] or reply.get('ok') is not case['ok']:
            raise ValueError('%s: wrong id or ok' % case['name'])
        if not case['ok']:
            if reply['error'].get('code') != case['code']:
                raise ValueError('%s: expected %s, received %s' % (case['name'], case['code'],
                                                                   reply['error'].get('code')))
            continue
        problem = record_problem(reply['data'], request['params']['progress_id'])
        if problem:
            raise ValueError('%s: %s' % (case['name'], problem))
    print('%d/%d action_progress cases passed (%s).' % (len(cases), len(cases), 'NDJSON' if lines else 'frames'))


def main():
    args = sys.argv[1:]
    lines = args[:1] == ['--lines']
    if lines:
        args = args[1:]
    if args[:1] == ['--server'] and len(args) > 1:
        try:
            run_server(args[1:], lines)
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            print('action examples: %s' % error, file=sys.stderr)
            return 1
        return 0
    text = build()
    if args == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/action-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if args:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
