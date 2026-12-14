#!/usr/bin/env python3
"""Writes data/export-examples-v1.json, the examples of contracts/nu9ve-export-v1.md.

Replies go as JSON *text*, so each language reads them with its own parser. The functions below are a
reference of the contract (request parameters, the reply of each status, and what the agent writes in
objects.json for a dataset request, §3); writing the file runs every example through them, so an example
that contradicts the contract is never written.

    python3 -I scripts/export-examples.py          rewrite the file
    python3 -I scripts/export-examples.py --check  fail if the file is not what this script writes
    python3 -I scripts/export-examples.py --server /path/to/engine serve-stdio
        send the request examples as frames (nu9ve-engine-v1 §1) and validate each reply
"""

import json
import re
import struct
import subprocess
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'export-examples-v1.json'
CONTRACT = 'nu9ve-export/1'
DATASET_ID = re.compile(r'[a-z0-9][a-z0-9._:-]{0,127}')
SHA256 = re.compile(r'[0-9a-f]{64}')
MEDIA_TYPE = re.compile(r'[a-z0-9][a-z0-9.+-]{0,63}/[a-z0-9][a-z0-9.+-]{0,127}')
UUID4 = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}')
WINDOWS_ABSOLUTE = re.compile(r'[A-Za-z]:[\\/].*')
STATUSES = {'ready', 'too_large', 'pending', 'not_found'}
MAX_SAFE = 2 ** 53 - 1
MAX_OBJECT = 64 * 1024 * 1024
MAX_PATH = 4096
MAX_FRAME = 1024 * 1024


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


# §1 ------------------------------------------------------------------------------------------------------

def params_problem(params):
    """None when data_export accepts the params, otherwise the error code."""
    if not isinstance(params, dict) or 'dataset' not in params:
        return 'invalid_params'
    for name, value in params.items():
        if name == 'dataset':
            ok = isinstance(value, str) and DATASET_ID.fullmatch(value) is not None
        elif name == 'max_bytes':
            ok = is_int(value) and 1 <= value <= MAX_SAFE
        else:
            ok = False
        if not ok:
            return 'invalid_params'
    return None


# §2 ------------------------------------------------------------------------------------------------------

def absolute(path):
    return path.startswith('/') or WINDOWS_ABSOLUTE.fullmatch(path) is not None


def path_text_ok(path):
    return isinstance(path, str) and len(path.encode('utf-8')) <= MAX_PATH and '\0' not in path


def where_problem(where):
    """`where` of a too_large answer (exchange §7): a disk and a path inside it, or no disk and a path here."""
    if not isinstance(where, dict) or set(where) != {'volume_id', 'path'}:
        return 'bad_where'
    volume, path = where['volume_id'], where['path']
    if not path_text_ok(path):
        return 'bad_where'
    if volume is None:
        return None if absolute(path) else 'bad_where'
    if not isinstance(volume, str) or UUID4.fullmatch(volume) is None:
        return 'bad_where'
    if path.startswith('/') or '\\' in path or any(p in ('.', '..') for p in path.split('/')):
        return 'bad_where'
    return None


def reply_problem(dataset, reply, max_bytes=MAX_OBJECT):
    """None when `reply` (the data of a data_export reply) is valid for a request of `dataset` with
    `max_bytes`, otherwise why not. An unknown status is valid: the client reads it as not_found."""
    if not isinstance(reply, dict):
        return 'not_an_object'
    if reply.get('contract') != CONTRACT:
        return 'bad_contract'
    if reply.get('dataset') != dataset:
        return 'other_dataset'
    status = reply.get('status')
    if not isinstance(status, str):
        return 'bad_status'
    if status == 'ready':
        path, size = reply.get('path'), reply.get('bytes')
        if not path_text_ok(path) or not absolute(path):
            return 'bad_path'
        if not is_int(size) or size < 0:
            return 'bad_bytes'
        if size > max_bytes:
            return 'over_max_bytes'
        if not isinstance(reply.get('sha256'), str) or SHA256.fullmatch(reply['sha256']) is None:
            return 'bad_sha256'
        if not isinstance(reply.get('media_type'), str) or MEDIA_TYPE.fullmatch(reply['media_type']) is None:
            return 'bad_media_type'
    elif status == 'too_large':
        if 'bytes' in reply and (not is_int(reply['bytes']) or not 0 <= reply['bytes'] <= MAX_SAFE):
            return 'bad_bytes'
        problem = where_problem(reply.get('where'))
        if problem:
            return problem
    return None


def read_status(dataset, reply, max_bytes=MAX_OBJECT):
    """What a client does with a reply: its status, `not_found` for one it does not know, and `pending`
    for an invalid reply."""
    if reply_problem(dataset, reply, max_bytes):
        return 'pending'
    return reply['status'] if reply['status'] in STATUSES else 'not_found'


# §3 ------------------------------------------------------------------------------------------------------

def catalog_where(catalog, dataset):
    root_id = (dataset.get('location') or {}).get('root_id')
    root = next((r for r in catalog['roots'] if r['id'] == root_id), {})
    return {'volume_id': root.get('volume_id'), 'path': (dataset.get('location') or {}).get('path', '')}


def agent_answer(request, catalog, shared, offered, engine):
    """§3: the objects.json entry the asked agent writes for a dataset `request`, or None while the request
    waits. `catalog` is the published catalog that lists the dataset (or None), `shared` whether the person
    marked it, `offered` what `offer` holds for it ({'sha256', 'bytes', 'media_type', 'where'}, or None), and
    `engine` the data of the owner's data_export reply (None: not live, or no data_export_v1)."""
    rid = request['id']
    owner, _, local = request['dataset'].partition(':')
    dataset = None
    if catalog is not None:
        dataset = next(d for d in catalog['datasets'] if d['owner'] == owner and d['id'] == local)
    if dataset is not None and dataset['privacy'] == 'personal' and not shared:
        return {'request': rid, 'refused': 'not_shared'}
    if offered is not None:
        if offered['bytes'] > MAX_OBJECT:
            return {'request': rid, 'refused': 'too_large', 'where': offered['where']}
        return {'sha256': offered['sha256'], 'bytes': offered['bytes'], 'media_type': offered['media_type'], 'request': rid}
    if dataset is None:
        return {'request': rid, 'refused': 'not_found'}
    if (dataset.get('size') or {}).get('bytes', 0) > MAX_OBJECT:
        return {'request': rid, 'refused': 'too_large', 'where': catalog_where(catalog, dataset)}
    if engine is None:
        return None
    status = read_status(local, engine)
    if status == 'ready':
        return {'sha256': engine['sha256'], 'bytes': engine['bytes'], 'media_type': engine['media_type'], 'request': rid}
    if status == 'too_large':
        return {'request': rid, 'refused': 'too_large', 'where': engine['where']}
    if status == 'not_found':
        return {'request': rid, 'refused': 'not_found'}
    return None


# Examples ------------------------------------------------------------------------------------------------

M2 = '6f0c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f'
VOLUME = '3f2b8c1e-5a4d-4e6f-9b7a-1c2d3e4f5a6b'
SHA = '9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08'
READY = {'contract': CONTRACT, 'dataset': 'baches-2026-11', 'status': 'ready',
         'path': '/Users/ana/Library/Caches/una-app/export/baches-2026-11.geojson',
         'bytes': 20480, 'media_type': 'application/geo+json', 'sha256': SHA}
TOO_LARGE = {'contract': CONTRACT, 'dataset': 'tanda-7', 'status': 'too_large', 'bytes': 9126805504,
             'where': {'volume_id': VOLUME, 'path': '001_raw/dron/tanda-7'}}
PENDING = {'contract': CONTRACT, 'dataset': 'baches-2026-11', 'status': 'pending'}
NOT_FOUND = {'contract': CONTRACT, 'dataset': 'baches-2026-11', 'status': 'not_found'}

CATALOG = {
    'contract': 'nu9ve-data/1', 'app': 'una-app', 'generated_at': '2026-11-22T18:00:00Z',
    'projects': [{'project_key': 'subaereo', 'title': 'Subaéreo', 'parent_key': None, 'state': 'active'}],
    'roots': [{'id': 'media', 'label': 'MEDIA', 'state': 'ok', 'volume_id': VOLUME, 'volume_path': ''}],
    'datasets': [
        {'id': 'baches-2026-11', 'owner': 'una-app', 'title': 'Baches de noviembre', 'modality': 'geo_vector',
         'privacy': 'public', 'storage': 'copied', 'size': {'bytes': 20480, 'items': 312, 'unit': 'features'},
         'axes': {}, 'projects': [{'project_key': 'subaereo', 'role': 'output'}], 'state': 'unverified',
         'updated_at': '2026-11-22T17:58:00Z'},
        {'id': 'tanda-7', 'owner': 'una-app', 'title': 'Tanda 7', 'modality': 'media', 'privacy': 'restricted',
         'storage': 'in_place', 'location': {'root_id': 'media', 'path': '001_raw/dron/tanda-7'},
         'size': {'bytes': 9126805504, 'items': 412, 'unit': 'files'}, 'axes': {},
         'projects': [{'project_key': 'subaereo', 'role': 'base'}], 'state': 'unverified',
         'updated_at': '2026-11-22T17:58:00Z'},
        {'id': 'notas', 'owner': 'una-app', 'title': 'Notas', 'modality': 'documents', 'privacy': 'personal',
         'storage': 'copied', 'size': {'bytes': 4096}, 'axes': {}, 'projects': [], 'state': 'unverified',
         'updated_at': '2026-11-22T17:58:00Z'},
        {'id': 'sin-tamano', 'owner': 'una-app', 'title': 'Sin tamaño', 'modality': 'table', 'privacy': 'public',
         'storage': 'copied', 'axes': {}, 'projects': [], 'state': 'unverified',
         'updated_at': '2026-11-22T17:58:00Z'},
    ],
    'next_cursor': None,
}


def data_reference():
    """scripts/data-examples.py, loaded by its path: the catalog of the examples must be one an engine
    can serve (nu9ve-data-v1)."""
    import importlib.util
    spec = importlib.util.spec_from_file_location('data_examples', Path(__file__).resolve().parent / 'data-examples.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def text_of(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


def variant(base, change):
    value = json.loads(json.dumps(base))
    change(value)
    return value


def drop(name):
    return lambda v: v.pop(name)


def build():
    assert data_reference().catalog_problem('una-app', text_of(CATALOG)) is None
    requests = []
    for name, params, code in [
        ('a dataset id', {'dataset': 'baches-2026-11'}, None),
        ('with the 64 MiB limit', {'dataset': 'baches-2026-11', 'max_bytes': MAX_OBJECT}, None),
        ('an id the catalog does not have is answered, not an error', {'dataset': 'no-existe'}, None),
        ('no dataset', {}, 'invalid_params'),
        ('owner:id is not an id of this engine', {'dataset': 'Una-App:baches'}, 'invalid_params'),
        ('an unknown parameter', {'dataset': 'baches-2026-11', 'format': 'csv'}, 'invalid_params'),
        ('max_bytes of zero', {'dataset': 'baches-2026-11', 'max_bytes': 0}, 'invalid_params'),
        ('max_bytes as text', {'dataset': 'baches-2026-11', 'max_bytes': '64'}, 'invalid_params'),
    ]:
        assert params_problem(params) == code, name
        request = text_of({'id': len(requests) + 1, 'method': 'data_export', 'params': params})
        case = {'name': name, 'request': request, 'ok': code is None}
        if code:
            case['code'] = code
        requests.append(case)

    valid = []
    for name, reply in [
        ('ready', READY),
        ('ready, exactly 64 MiB', variant(READY, lambda v: v.update(bytes=MAX_OBJECT))),
        ('ready, a Windows path', variant(READY, lambda v: v.update(path='C:\\Users\\ana\\AppData\\Local\\una-app\\baches.geojson'))),
        ('too_large on a disk', TOO_LARGE),
        ('too_large, size unknown, not on a disk', variant(TOO_LARGE, lambda v: (v.pop('bytes'), v.update(where={'volume_id': None, 'path': '/Users/ana/tandas/7'})))),
        ('pending', PENDING),
        ('not_found', NOT_FOUND),
        ('a status the client does not know is not_found', variant(NOT_FOUND, lambda v: v.update(status='archived'))),
    ]:
        assert reply_problem(reply['dataset'], reply) is None, name
        valid.append({'name': name, 'dataset': reply['dataset'], 'text': text_of(reply), 'reads_as': read_status(reply['dataset'], reply)})
    assert valid[-1]['reads_as'] == 'not_found'

    invalid = []
    for name, dataset, reply, problem in [
        ('another contract', 'baches-2026-11', variant(READY, lambda v: v.update(contract='nu9ve-export/2')), 'bad_contract'),
        ('another dataset', 'otro', READY, 'other_dataset'),
        ('no status', 'baches-2026-11', variant(READY, drop('status')), 'bad_status'),
        ('a relative path', 'baches-2026-11', variant(READY, lambda v: v.update(path='export/baches.geojson')), 'bad_path'),
        ('ready without a path', 'baches-2026-11', variant(READY, drop('path')), 'bad_path'),
        ('over max_bytes', 'baches-2026-11', variant(READY, lambda v: v.update(bytes=MAX_OBJECT + 1)), 'over_max_bytes'),
        ('negative bytes', 'baches-2026-11', variant(READY, lambda v: v.update(bytes=-1)), 'bad_bytes'),
        ('bytes as text', 'baches-2026-11', variant(READY, lambda v: v.update(bytes='20480')), 'bad_bytes'),
        ('a hash in upper case', 'baches-2026-11', variant(READY, lambda v: v.update(sha256=SHA.upper())), 'bad_sha256'),
        ('a short hash', 'baches-2026-11', variant(READY, lambda v: v.update(sha256=SHA[:63])), 'bad_sha256'),
        ('ready without media_type', 'baches-2026-11', variant(READY, drop('media_type')), 'bad_media_type'),
        ('a media type without a subtype', 'baches-2026-11', variant(READY, lambda v: v.update(media_type='geojson')), 'bad_media_type'),
        ('too_large without where', 'tanda-7', variant(TOO_LARGE, drop('where')), 'bad_where'),
        ('too_large with .. on the disk', 'tanda-7', variant(TOO_LARGE, lambda v: v['where'].update(path='001_raw/../x')), 'bad_where'),
        ('too_large, an absolute path on a disk', 'tanda-7', variant(TOO_LARGE, lambda v: v['where'].update(path='/001_raw')), 'bad_where'),
        ('too_large, a relative path and no disk', 'tanda-7', variant(TOO_LARGE, lambda v: v['where'].update(volume_id=None)), 'bad_where'),
        ('too_large, a volume_id that is not a UUID 4', 'tanda-7', variant(TOO_LARGE, lambda v: v['where'].update(volume_id='MEDIA501')), 'bad_where'),
    ]:
        assert reply_problem(dataset, reply) == problem, (name, reply_problem(dataset, reply))
        assert read_status(dataset, reply) == 'pending'
        invalid.append({'name': name, 'dataset': dataset, 'text': text_of(reply), 'problem': problem})

    small_offer = {'sha256': 'b' * 64, 'bytes': 1024, 'media_type': 'text/csv', 'where': {'volume_id': None, 'path': '/Users/ana/notas.csv'}}
    answers = []
    for name, wanted, listed, shared, offered, engine in [
        ('the engine exports it', 'una-app:baches-2026-11', True, False, None, READY),
        ('the engine is not live: the request waits', 'una-app:baches-2026-11', True, False, None, None),
        ('the engine is preparing it: the request waits', 'una-app:baches-2026-11', True, False, None, PENDING),
        ('an invalid reply: the request waits', 'una-app:baches-2026-11', True, False, None, variant(READY, lambda v: v.update(sha256='x'))),
        ('the engine no longer has it', 'una-app:baches-2026-11', True, False, None, NOT_FOUND),
        ('the engine says it is too large', 'una-app:baches-2026-11', True, False, None,
         variant(TOO_LARGE, lambda v: v.update(dataset='baches-2026-11'))),
        ('the catalog says it is too large: the engine is not asked', 'una-app:tanda-7', True, False, None, READY),
        ('no size in the catalog: the engine is asked', 'una-app:sin-tamano', True, False, None,
         variant(READY, lambda v: v.update(dataset='sin-tamano'))),
        ('not in any catalog', 'una-app:otro', False, False, None, None),
        ('personal and not shared', 'una-app:notas', True, False, None, variant(READY, lambda v: v.update(dataset='notas'))),
        ('personal, not shared, even if offered', 'una-app:notas', True, False, small_offer, None),
        ('personal and shared, offered', 'una-app:notas', True, True, small_offer, None),
        ('personal and shared, exported', 'una-app:notas', True, True, None, variant(READY, lambda v: v.update(dataset='notas'))),
        ('offered and in no catalog: the offer decides', 'una-app:otro', False, False, small_offer, None),
    ]:
        request = {'id': 'r-%d' % (len(answers) + 1), 'to': M2, 'dataset': wanted}
        catalog = CATALOG if listed else None
        entry = agent_answer(request, catalog, shared, offered, engine)
        answers.append({'name': name, 'request': request, 'listed': listed, 'shared': shared, 'offered': offered,
                        'engine': None if engine is None else text_of(engine), 'entry': entry})
    by_name = {a['name']: a['entry'] for a in answers}
    assert by_name['the engine exports it']['sha256'] == SHA
    assert by_name['the engine is not live: the request waits'] is None
    assert by_name['personal and not shared']['refused'] == 'not_shared'
    assert by_name['personal, not shared, even if offered']['refused'] == 'not_shared'
    assert by_name['the catalog says it is too large: the engine is not asked']['where'] == {'volume_id': VOLUME, 'path': '001_raw/dron/tanda-7'}
    assert by_name['not in any catalog']['refused'] == 'not_found'

    document = {
        'contract': 'contracts/nu9ve-export-v1.md',
        'regenerate': 'python3 -I scripts/export-examples.py',
        'note': 'requests: data_export requests (§1) with the expected reply; valid and invalid: reply data (§2) for '
                'a request of `dataset` with max_bytes 64 MiB, what a client reads each as, or its problem; '
                'catalog: the catalog of the owner engine, as the agent publishes it (the personal dataset whole only if shared); answers: the objects.json entry the asked agent '
                'writes for a dataset request (§3), or null while it waits, given whether the catalog lists it, '
                'whether it is shared, what is offered for it and the owner engine\'s reply (null: not live).',
        'requests': requests,
        'valid': valid,
        'invalid': invalid,
        'catalog': text_of(CATALOG),
        'answers': answers,
    }
    return json.dumps(document, ensure_ascii=False, indent=1) + '\n'


# --server ------------------------------------------------------------------------------------------------

def run_server(command):
    cases = load(OUT.read_text(encoding='utf-8'))['requests']
    wire = b''.join(struct.pack('>I', len(c['request'].encode('utf-8'))) + c['request'].encode('utf-8') for c in cases)
    result = subprocess.run(command, input=wire, stdout=subprocess.PIPE, check=True, timeout=60)
    out, replies = result.stdout, []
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
                raise ValueError('%s: expected %s, received %s' % (case['name'], case['code'], reply['error'].get('code')))
            continue
        params = request['params']
        problem = reply_problem(params['dataset'], reply['data'], params.get('max_bytes', MAX_OBJECT))
        if problem:
            raise ValueError('%s: %s' % (case['name'], problem))
    print('%d/%d data_export cases passed.' % (len(cases), len(cases)))


def main():
    args = sys.argv[1:]
    if args[:1] == ['--server'] and len(args) > 1:
        try:
            run_server(args[1:])
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            print('export examples: %s' % error, file=sys.stderr)
            return 1
        return 0
    text = build()
    if args == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/export-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if args:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
