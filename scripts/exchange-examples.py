#!/usr/bin/env python3
"""Writes data/exchange-examples-v1.json, the examples of contracts/nu9ve-exchange-v1.md.

Records go as JSON *text*, signed with a test key, so each language verifies them with its own Ed25519. The
functions below are a reference of the contract (record, signature, trust, reader state, personal datasets);
Ed25519 comes from scripts/nu9ve_ed25519.py (the reference code of RFC 8032), checked against its test vector
1 before anything is written. The test key is for examples only.

    python3 -I scripts/exchange-examples.py          rewrite the file
    python3 -I scripts/exchange-examples.py --check  fail if the file is not what this script writes
"""

import base64
import hashlib
import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'exchange-examples-v1.json'
UUID4 = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
KINDS = ('device', 'volumes', 'catalog', 'leases', 'requests', 'objects', 'app')
MAX_JSON = 16 * 1024 * 1024
PERSONAL_SHAPE = ('owner', 'id', 'modality', 'privacy', 'size', 'state')

# ---- Ed25519: scripts/nu9ve_ed25519.py -------------------------------------------------------------------
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from nu9ve_ed25519 import public_key, self_test, sign, verify  # noqa: E402,F401


# ---- the contract ---------------------------------------------------------------------------------------
def canonical(value):
    """nu9ve-json-v1 canonical bytes."""
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':'), allow_nan=False).encode('utf-8')


def fingerprint(public):
    """§4: SHA-256 of the 32 public key bytes, lower-case hex."""
    return hashlib.sha256(public).hexdigest()


def shown(fp):
    """§4: the first 32 hex characters in groups of four."""
    return ' '.join(fp[i:i + 4] for i in range(0, 32, 4))


def signed(secret, record):
    unsigned = {k: v for k, v in record.items() if k != 'signature'}
    value = base64.b64encode(sign(secret, canonical(unsigned))).decode('ascii')
    return dict(unsigned, signature={'alg': 'ed25519', 'key': fingerprint(public_key(secret)), 'value': value})


def load(text):
    def reject(constant):
        raise ValueError(constant)
    return json.loads(text, parse_constant=reject)


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def record_problem(text, folder_device):
    """§2 and §3 shape: None when the record is well formed, otherwise why not (the 'invalid' reasons)."""
    if len(text.encode('utf-8')) > MAX_JSON:
        return 'too_large'
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    for field, kind in (('contract', str), ('device_id', str), ('kind', str), ('seq', int), ('written_at', str),
                        ('body', dict), ('signature', dict)):
        if field not in value:
            return 'missing_field'
        if (kind is int and not is_int(value[field])) or (kind is not int and not isinstance(value[field], kind)):
            return 'wrong_type'
    if value['contract'] != 'nu9ve-exchange/1':
        return 'unknown_contract'
    if not UUID4.fullmatch(value['device_id']) or value['device_id'] != folder_device:
        return 'other_device'
    if value['seq'] < 1 or value['seq'] > 2 ** 53 - 1:
        return 'bad_seq'
    if not RFC3339_UTC.fullmatch(value['written_at']):
        return 'bad_time'
    sig = value['signature']
    if sig.get('alg') != 'ed25519' or not isinstance(sig.get('key'), str) or not isinstance(sig.get('value'), str):
        return 'bad_signature_field'
    return None


def reader_state(text, folder_device, paired, last_seq):
    """§5: ok, stale, untrusted or invalid. paired: {device_id: public key bytes}; last_seq: the last accepted."""
    if record_problem(text, folder_device):
        return 'invalid'
    value = load(text)
    public = paired.get(folder_device)
    if public is None or value['signature']['key'] != fingerprint(public):
        return 'untrusted'
    try:
        signature = base64.b64decode(value['signature']['value'], validate=True)
    except ValueError:
        return 'untrusted'
    unsigned = {k: v for k, v in value.items() if k != 'signature'}
    if not verify(public, canonical(unsigned), signature):
        return 'untrusted'
    if last_seq is not None and value['seq'] <= last_seq:
        return 'stale'
    return 'ok'


def known_kind(record):
    return record['kind'] in KINDS


def publish_personal(dataset, shared):
    """§6: a personal dataset goes whole only if the person shared it; otherwise its shape."""
    if dataset.get('privacy') != 'personal' or '%s:%s' % (dataset['owner'], dataset['id']) in shared:
        return dataset
    shape = {k: dataset[k] for k in PERSONAL_SHAPE if k in dataset}
    time = (dataset.get('axes') or {}).get('time')
    if time is not None:
        shape['axes'] = {'time': time}
    return shape


def lease_outcome(me, taken_seq, my_from, other, theirs, their_seq):
    """§7.1: what this machine (`me`) does with its lease of (app, project_key) after reading `theirs`, the same
    lease in the accepted leases.json of `other`, whose record has seq `their_seq`. `taken_seq` is the seq of my
    leases.json record in which I took it, and `my_from` the `from` I wrote then (or None)."""
    frm = theirs.get('from')
    if frm is not None and frm['device_id'] == me and frm['seq'] >= taken_seq:
        return 'release'
    if my_from is not None and my_from['device_id'] == other and their_seq <= my_from['seq']:
        return 'keep'
    return 'conflict'


def object_answer(request, held, limit=64 * 1024 * 1024):
    """§7: the objects.json entry a machine writes for `request` (the asked one), given what it `held` for it
    ({'sha256', 'bytes', 'media_type', 'where'}, {'refused': 'not_shared'} for a personal dataset the person
    did not share, or None)."""
    if held is None:
        return {'request': request['id'], 'refused': 'not_found'}
    if 'refused' in held:
        return {'request': request['id'], 'refused': held['refused']}
    if held['bytes'] > limit:
        return {'request': request['id'], 'refused': 'too_large', 'where': held['where']}
    return {'sha256': held['sha256'], 'bytes': held['bytes'], 'media_type': held['media_type'], 'request': request['id']}


def build():
    self_test()
    m2_secret = hashlib.sha256(b'nu9ve-exchange-v1 example key M4').digest()
    m1_secret = hashlib.sha256(b'nu9ve-exchange-v1 example key M1').digest()
    m2_public, m1_public = public_key(m2_secret), public_key(m1_secret)
    m2 = '6f0c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f'
    m1 = '5577236d-0a13-4ed5-9076-cd4e2d8ea4b9'
    volume = '2b7d4c1e-8f3a-4e6b-9c0d-1a2b3c4d5e6f'

    def record(kind, seq, body, device=m2, secret=m2_secret):
        return signed(secret, {'contract': 'nu9ve-exchange/1', 'device_id': device, 'kind': kind, 'seq': seq,
                               'written_at': '2026-11-22T23:00:00Z', 'body': body})

    def text(value):
        return json.dumps(value, ensure_ascii=False, separators=(',', ':'))

    dataset_personal = {'id': 'collection:claude-code', 'owner': 'nuun', 'title': 'Sesiones de Claude Code',
                        'modality': 'files', 'privacy': 'personal', 'storage': 'in_place',
                        'location': {'root_id': 'home-claude', 'path': 'projects'},
                        'size': {'bytes': 734003200, 'items': 1830, 'unit': 'files'},
                        'axes': {'time': {'kind': 'collected', 'start': '2025-03-02T00:00:00Z', 'end': '2026-11-19T00:00:00Z', 'precision': 'day'}},
                        'projects': [{'project_key': 'conversaciones'}], 'state': 'unverified', 'updated_at': '2026-11-19T14:58:00Z'}
    catalog = {'contract': 'nu9ve-data/1', 'app': 'nuun', 'generated_at': '2026-11-22T22:59:00Z',
               'projects': [{'project_key': 'conversaciones', 'title': 'Mis conversaciones', 'parent_key': None, 'state': 'active'}],
               'roots': [{'id': 'home-claude', 'label': '~/.claude', 'state': 'ok'}],
               'datasets': [publish_personal(dataset_personal, set())], 'next_cursor': None}

    valid = {
        'device': record('device', 1, {'name': 'M2', 'os': 'macos', 'public_key': base64.b64encode(m2_public).decode(), 'agent_version': '0.3.0'}),
        'volumes': record('volumes', 2, {'sightings': [{'volume_id': volume, 'os': 'macos', 'serial': '26B381C0-74B3-3F56-B1A3-35533249F725',
                                                         'label': 'MEDIA502', 'mounted': True, 'first_seen': '2026-11-22T21:00:00Z', 'last_seen': '2026-11-22T23:00:00Z'}]}),
        'catalog': record('catalog', 3, {'app': 'nuun', 'catalog': catalog}),
        'leases': record('leases', 4, {'leases': [{'app': 'atlas', 'project_key': 'subaereo', 'since': '2026-11-22T20:00:00Z'},
                                                   {'app': 'nove', 'project_key': 'hermosillo', 'since': '2026-11-22T21:00:00Z',
                                                    'from': {'device_id': m1, 'seq': 12}}]}),
        'requests': record('requests', 5, {'requests': [{'id': 'r1', 'to': m1, 'object': 'a' * 64}]}),
        'objects': record('objects', 6, {'objects': [{'sha256': 'b' * 64, 'bytes': 20480, 'media_type': 'application/geo+json', 'request': 'r7'},
                                                     {'request': 'r8', 'refused': 'too_large', 'where': {'volume_id': volume, 'path': '001_raw/dron'}},
                                                     {'request': 'r9', 'refused': 'not_found'}]}),
        'app': record('app', 7, {'event': 'project_created', 'project_key': 'subaereo'}),
    }
    for kind, value in valid.items():
        assert reader_state(text(value), m2, {m2: m2_public}, None) == 'ok', kind
    records = [{'name': 'a %s record' % kind, 'kind': kind, 'text': text(value)} for kind, value in valid.items()]

    good = valid['volumes']
    tampered = dict(good, body={'sightings': []})
    from_m1 = record('volumes', 2, good['body'], device=m1, secret=m1_secret)
    signed_by_other = signed(m1_secret, {k: v for k, v in good.items() if k != 'signature'})
    cases = [
        ('signed and paired', text(good), m2, {m2: m2_public}, None, 'ok'),
        ('newer than the last accepted', text(good), m2, {m2: m2_public}, 1, 'ok'),
        ('same seq as the last accepted: a stale copy', text(good), m2, {m2: m2_public}, 2, 'stale'),
        ('older than the last accepted', text(good), m2, {m2: m2_public}, 9, 'stale'),
        ('body changed after signing', text(tampered), m2, {m2: m2_public}, None, 'untrusted'),
        ('device not paired', text(good), m2, {m1: m1_public}, None, 'untrusted'),
        ('paired with another key', text(signed_by_other), m2, {m2: m2_public}, None, 'untrusted'),
        ('a record of another device in this folder', text(from_m1), m2, {m2: m2_public, m1: m1_public}, None, 'invalid'),
        ('seq 0', text(record('volumes', 0, good['body'])), m2, {m2: m2_public}, None, 'invalid'),
        ('time with an offset', text(dict(good, written_at='2026-11-22T16:00:00-07:00')), m2, {m2: m2_public}, None, 'invalid'),
        ('other contract', text(dict(good, contract='nu9ve-exchange/2')), m2, {m2: m2_public}, None, 'invalid'),
        ('not JSON', '{"contract":', m2, {m2: m2_public}, None, 'invalid'),
        ('signature without alg', text(dict(good, signature={'key': 'x', 'value': 'y'})), m2, {m2: m2_public}, None, 'invalid'),
    ]
    reading = []
    for name, record_text, folder, paired, last, want in cases:
        got = reader_state(record_text, folder, paired, last)
        assert got == want, (name, got)
        reading.append({'name': name, 'text': record_text, 'folder_device': folder,
                        'paired': {k: base64.b64encode(v).decode() for k, v in paired.items()}, 'last_seq': last, 'state': want})

    unknown = record('telemetry', 8, {'x': 1})
    assert reader_state(text(unknown), m2, {m2: m2_public}, None) == 'ok' and not known_kind(unknown)

    shared = publish_personal(dataset_personal, {'nuun:collection:claude-code'})
    shape = publish_personal(dataset_personal, set())
    assert shared == dataset_personal and 'title' not in shape and 'location' not in shape and 'projects' not in shape

    # §7.1: one owner per project, handed over without clocks.
    lease = {'app': 'atlas', 'project_key': 'subaereo', 'since': '2026-11-22T20:00:00Z'}
    lease_cases = [
        ('they took it from me after I took it', 5, None, dict(lease, **{'from': {'device_id': m1, 'seq': 7}}), 9, 'release'),
        ('they took it from me in the record I took it', 7, None, dict(lease, **{'from': {'device_id': m1, 'seq': 7}}), 9, 'release'),
        ('they took it from me before I took it back', 8, {'device_id': m2, 'seq': 9}, dict(lease, **{'from': {'device_id': m1, 'seq': 4}}), 9, 'keep'),
        ('I took it from them and they have not read it yet', 8, {'device_id': m2, 'seq': 9}, lease, 9, 'keep'),
        ('I took it from them and they wrote again still holding it', 8, {'device_id': m2, 'seq': 9}, lease, 10, 'conflict'),
        ('both took it, no hand-over', 3, None, lease, 4, 'conflict'),
        ('they took it from a third machine', 3, None, dict(lease, **{'from': {'device_id': volume, 'seq': 50}}), 4, 'conflict'),
    ]
    leases = []
    for name, taken, mine_from, theirs, their_seq, want in lease_cases:
        got = lease_outcome(m1, taken, mine_from, m2, theirs, their_seq)
        assert got == want, (name, got)
        leases.append({'name': name, 'me': m1, 'taken_seq': taken, 'my_from': mine_from, 'other': m2,
                       'theirs': theirs, 'their_seq': their_seq, 'outcome': want})

    small = {'sha256': 'b' * 64, 'bytes': 20480, 'media_type': 'application/geo+json', 'where': {'volume_id': None, 'path': '/x'}}
    big = {'sha256': None, 'bytes': 64 * 1024 * 1024 + 1, 'media_type': 'image/x-adobe-dng',
           'where': {'volume_id': volume, 'path': '001_raw/dron'}}
    answer_cases = [
        ('held and small', {'id': 'r7', 'to': m2, 'object': 'b' * 64}, small),
        ('exactly 64 MiB is still small', {'id': 'r6', 'to': m2, 'object': 'b' * 64}, dict(small, bytes=64 * 1024 * 1024)),
        ('held and larger than 64 MiB', {'id': 'r8', 'to': m2, 'dataset': 'nove:ds-31'}, big),
        ('not held', {'id': 'r9', 'to': m2, 'object': 'c' * 64}, None),
        ('personal and not shared', {'id': 'r10', 'to': m2, 'dataset': 'nove:ds-12'}, {'refused': 'not_shared'}),
    ]
    answers = []
    for name, req, held, in answer_cases:
        answers.append({'name': name, 'request': req, 'held': held, 'entry': object_answer(req, held)})
    assert answers[0]['entry']['sha256'] and answers[1]['entry'].get('refused') is None
    assert answers[2]['entry']['refused'] == 'too_large' and answers[3]['entry']['refused'] == 'not_found' and answers[4]['entry']['refused'] == 'not_shared'

    document = {
        'contract': 'contracts/nu9ve-exchange-v1.md',
        'regenerate': 'python3 -I scripts/exchange-examples.py',
        'note': 'Example keys only. key: the M2 test public key (base64), its fingerprint (§4) and how it is shown; '
                'records: one signed record of each kind (§2, §3), all ok for a reader that paired the M2; '
                'reading: the state of §5 for a record, the folder it is in, the reader\'s paired keys and the last accepted seq; '
                'unknown_kind: a valid record whose kind a reader ignores; personal: §6, shared and not shared; '
                'leases: what a machine does with its lease after reading the same one from another (§7.1); '
                'answers: the objects.json entry for a request, given what the asked machine holds (§7).',
        'rfc8032_test_1': True,
        'key': {'device_id': m2, 'public_key': base64.b64encode(m2_public).decode(), 'fingerprint': fingerprint(m2_public),
                'shown': shown(fingerprint(m2_public))},
        'records': records,
        'reading': reading,
        'unknown_kind': {'text': text(unknown), 'state': 'ok', 'ignored': True},
        'personal': {'dataset': dataset_personal, 'not_shared': shape, 'shared': shared},
        'leases': leases,
        'answers': answers,
    }
    return json.dumps(document, ensure_ascii=False, indent=1) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/exchange-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
