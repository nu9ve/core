#!/usr/bin/env python3
"""Writes data/link-examples-v1.json, the examples of contracts/nu9ve-link-v1.md, and checks them.

The functions below are a reference of the contract's shapes: the key as a raw SubjectPublicKeyInfo (§2), the
Bonjour TXT (§1), offer paths and offers (§4), requests (§3) and a fetch in two ranges with the closing
SHA-256 (§5). Ed25519 comes from scripts/nu9ve_ed25519.py. The test key is for examples only.

    python3 -I scripts/link-examples.py          rewrite the file
    python3 -I scripts/link-examples.py --check  fail if the file is not what this script writes
"""

import hashlib
import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'link-examples-v1.json'
UUID4 = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}')
HEX64 = re.compile(r'[0-9a-f]{64}')
OFFER_ID = re.compile(r'[0-9a-f]{32}')
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z')
MODIFIED = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{9}Z')
SPKI_PREFIX = bytes.fromhex('302a300506032b6570032100')
MAX_FILES = 10000
MAX_PATH = 1024
METHODS = {
    'hello': (set(), set()),
    'changed': (set(), set()),
    'exchange': ({'since'}, set()),
    'offers': (set(), {'app'}),
    'fetch': ({'offer_id', 'path', 'offset'}, {'length'}),
}

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from nu9ve_ed25519 import public_key, self_test  # noqa: E402


# ---- the contract ---------------------------------------------------------------------------------------
def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':'), allow_nan=False).encode('utf-8')


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def fingerprint(public):
    """Exchange §4: SHA-256 of the 32 public key bytes, lower-case hex."""
    return hashlib.sha256(public).hexdigest()


def spki(public):
    """§2: the Ed25519 SubjectPublicKeyInfo DER that TLS carries as the raw public key."""
    return SPKI_PREFIX + public


def key_of_spki(data):
    """§2: the 32 key bytes of an Ed25519 SubjectPublicKeyInfo, or None for anything else."""
    if len(data) != 44 or not data.startswith(SPKI_PREFIX):
        return None
    return data[12:]


def txt(device_id, public):
    """§1: the TXT record, and nothing more."""
    return {'v': '1', 'id': device_id, 'fp': fingerprint(public)}


def path_problem(path):
    """§4: None when an offer path is valid, otherwise why not."""
    if not isinstance(path, str):
        return 'not_text'
    raw = path.encode('utf-8', 'surrogatepass')
    if not 1 <= len(raw) <= MAX_PATH:
        return 'length'
    if '\x00' in path or '\\' in path:
        return 'forbidden_character'
    if path.startswith('/'):
        return 'absolute'
    for part in path.split('/'):
        if part == '':
            return 'empty_segment'
        if part in ('.', '..'):
            return 'dot_segment'
    return None


def offer_problem(offer):
    """§4: an offer as `offers` shows it (no root). None when valid."""
    if not isinstance(offer, dict):
        return 'not_object'
    if set(offer) != {'app', 'offer_id', 'files', 'created_at', 'expires_at'}:
        return 'fields'
    if not isinstance(offer['app'], str) or not APP.fullmatch(offer['app']):
        return 'app'
    if not isinstance(offer['offer_id'], str) or not OFFER_ID.fullmatch(offer['offer_id']):
        return 'offer_id'
    for field in ('created_at', 'expires_at'):
        if not isinstance(offer[field], str) or not RFC3339_UTC.fullmatch(offer[field]):
            return field
    if offer['expires_at'] <= offer['created_at']:
        return 'expires_at'
    files = offer['files']
    if not isinstance(files, list) or not 1 <= len(files) <= MAX_FILES:
        return 'files'
    seen = set()
    for item in files:
        if not isinstance(item, dict) or not {'path', 'bytes', 'modified'} <= set(item) <= {'path', 'bytes', 'modified', 'sha256'}:
            return 'file_fields'
        problem = path_problem(item['path'])
        if problem:
            return 'path_' + problem
        if item['path'] in seen:
            return 'duplicate_path'
        seen.add(item['path'])
        if not is_int(item['bytes']) or item['bytes'] < 0:
            return 'bytes'
        if not isinstance(item['modified'], str) or not MODIFIED.fullmatch(item['modified']):
            return 'modified'
        if 'sha256' in item and (not isinstance(item['sha256'], str) or not HEX64.fullmatch(item['sha256'])):
            return 'sha256'
    return None


def request_problem(request):
    """§3: None when a request is well formed, otherwise the error code it gets."""
    if not isinstance(request, dict) or request.get('v') != 1 or not isinstance(request.get('method'), str):
        return 'invalid_params'
    if request['method'] not in METHODS:
        return 'unknown_method'
    required, optional = METHODS[request['method']]
    given = set(request) - {'v', 'method'}
    if not required <= given or not given <= required | optional:
        return 'invalid_params'
    for field in ('since', 'offset', 'length'):
        if field in request and (not is_int(request[field]) or request[field] < 0):
            return 'invalid_params'
    if 'offer_id' in request and (not isinstance(request['offer_id'], str) or not OFFER_ID.fullmatch(request['offer_id'])):
        return 'invalid_params'
    if 'path' in request and path_problem(request['path']):
        return 'invalid_params'
    if 'app' in request and (not isinstance(request['app'], str) or not APP.fullmatch(request['app'])):
        return 'invalid_params'
    return None


def serve_fetch(content, offset, length=None):
    """§5: the three parts a sender writes for a range of `content` (header, bytes, closing)."""
    size = len(content)
    if length is None:
        length = size - offset if offset <= size else 0
    if offset > size or offset + length > size:
        return {'ok': False, 'error': {'code': 'range', 'message': 'outside the file'}}, b'', None
    ends = offset + length == size
    header = {'ok': True, 'data': {'bytes': size, 'offset': offset, 'length': length, 'ends': ends}}
    digest = hashlib.sha256(content).hexdigest() if ends else None
    return header, content[offset:offset + length], {'ok': True, 'data': {'sha256': digest}}


# ---- the examples ---------------------------------------------------------------------------------------
def build():
    self_test()
    secret = hashlib.sha256(b'nu9ve-exchange-v1 example key M4').digest()
    public = public_key(secret)
    device_id = '6f0c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f'
    content = b''.join(b'nu9ve-link-v1 example frame %04d\n' % i for i in range(40))
    offer = {
        'app': 'media', 'offer_id': '9f1c0a2b3c4d5e6f708192a3b4c5d6e7',
        'files': [
            {'path': '2026-12-18/cam-a.mov', 'bytes': len(content), 'modified': '2026-12-18T10:00:00.123456789Z',
             'sha256': hashlib.sha256(content).hexdigest()},
            {'path': '2026-12-18/manifest.json', 'bytes': 312, 'modified': '2026-12-18T10:00:01.000000000Z'},
        ],
        'created_at': '2026-12-18T10:05:00Z', 'expires_at': '2026-12-19T10:05:00Z',
    }

    def broken(**changes):
        value = json.loads(json.dumps(offer))
        for key, val in changes.items():
            if key == 'file':
                value['files'][0].update(val)
            elif key == 'drop_file_field':
                del value['files'][0][val]
            else:
                value[key] = val
        return value

    paths = [
        ('a plain file', 'a.mov', None),
        ('in a folder', '2026-12-18/cam-a.mov', None),
        ('spaces and accents', 'Sesión 1/toma ñ.wav', None),
        ('a dot inside a name', 'dir.v2/file.tar.gz', None),
        ('empty', '', 'length'),
        ('absolute', '/Users/x/a.mov', 'absolute'),
        ('parent', '../secret.txt', 'dot_segment'),
        ('parent inside', 'a/../../b', 'dot_segment'),
        ('current', './a.mov', 'dot_segment'),
        ('double slash', 'a//b', 'empty_segment'),
        ('trailing slash', 'a/', 'empty_segment'),
        ('backslash', 'a\\b', 'forbidden_character'),
        ('NUL', 'a\x00b', 'forbidden_character'),
        ('too long', 'x' * 1025, 'length'),
    ]
    offers = [
        ('valid', offer, None),
        ('root leaks', dict(offer, root='/Users/x/capture'), 'fields'),
        ('bad id', broken(offer_id='9F1C'), 'offer_id'),
        ('bad app', broken(app='Nuun'), 'app'),
        ('expires before created', broken(expires_at='2026-12-18T10:00:00Z'), 'expires_at'),
        ('no files', broken(files=[]), 'files'),
        ('path outside', broken(file={'path': '../x'}), 'path_dot_segment'),
        ('duplicate path', broken(files=[offer['files'][0], offer['files'][0]]), 'duplicate_path'),
        ('modified without nanoseconds', broken(file={'modified': '2026-12-18T10:00:00Z'}), 'modified'),
        ('negative size', broken(file={'bytes': -1}), 'bytes'),
        ('no modified', broken(drop_file_field='modified'), 'file_fields'),
    ]
    requests = [
        ('hello', {'v': 1, 'method': 'hello'}, None),
        ('exchange', {'v': 1, 'method': 'exchange', 'since': 12}, None),
        ('changed', {'v': 1, 'method': 'changed'}, None),
        ('changed says nothing else', {'v': 1, 'method': 'changed', 'app': 'media'}, 'invalid_params'),
        ('offers', {'v': 1, 'method': 'offers'}, None),
        ('offers of an app', {'v': 1, 'method': 'offers', 'app': 'media'}, None),
        ('fetch to the end', {'v': 1, 'method': 'fetch', 'offer_id': offer['offer_id'], 'path': offer['files'][0]['path'], 'offset': 0}, None),
        ('fetch a range', {'v': 1, 'method': 'fetch', 'offer_id': offer['offer_id'], 'path': offer['files'][0]['path'], 'offset': 400, 'length': 100}, None),
        ('write is not a method', {'v': 1, 'method': 'write', 'path': 'a'}, 'unknown_method'),
        ('delete is not a method', {'v': 1, 'method': 'delete', 'path': 'a'}, 'unknown_method'),
        ('exec is not a method', {'v': 1, 'method': 'exec', 'command': 'ls'}, 'unknown_method'),
        ('no version', {'method': 'hello'}, 'invalid_params'),
        ('fetch without offset', {'v': 1, 'method': 'fetch', 'offer_id': offer['offer_id'], 'path': 'a'}, 'invalid_params'),
        ('fetch with a root', {'v': 1, 'method': 'fetch', 'offer_id': offer['offer_id'], 'path': 'a', 'offset': 0, 'root': '/'}, 'invalid_params'),
        ('fetch outside', {'v': 1, 'method': 'fetch', 'offer_id': offer['offer_id'], 'path': '../a', 'offset': 0}, 'invalid_params'),
        ('negative offset', {'v': 1, 'method': 'fetch', 'offer_id': offer['offer_id'], 'path': 'a', 'offset': -1}, 'invalid_params'),
        ('exchange without since', {'v': 1, 'method': 'exchange'}, 'invalid_params'),
    ]
    first = serve_fetch(content, 0, 400)
    second = serve_fetch(content, 400)
    whole = serve_fetch(content, 0)
    beyond = serve_fetch(content, len(content) + 1)
    value = {
        'contract': 'contracts/nu9ve-link-v1.md',
        'regenerate': 'python3 -I scripts/link-examples.py',
        'note': 'Example key only. key: the exchange examples\' M4 test key as the TLS raw public key (§2) and its Bonjour TXT (§1); paths and offers: §4 with the reason each one is rejected; requests: §3 with the error code they get; fetch: §5, one file served whole, in two ranges and out of range.',
        'key': {
            'device_id': device_id,
            'public_key_hex': public.hex(),
            'fingerprint': fingerprint(public),
            'spki_hex': spki(public).hex(),
            'txt': txt(device_id, public),
            'service': '_nu9ve-link._tcp',
            'port': 47100,
        },
        'paths': [{'name': n, 'path': p, 'problem': r} for n, p, r in paths],
        'offers': [{'name': n, 'offer': o, 'problem': r} for n, o, r in offers],
        'requests': [{'name': n, 'request': q, 'problem': r} for n, q, r in requests],
        'fetch': {
            'content_hex': content.hex(),
            'sha256': hashlib.sha256(content).hexdigest(),
            'whole': {'offset': 0, 'length': None, 'header': whole[0], 'closing': whole[2]},
            'ranges': [
                {'offset': 0, 'length': 400, 'header': first[0], 'closing': first[2]},
                {'offset': 400, 'length': None, 'header': second[0], 'closing': second[2]},
            ],
            'out_of_range': {'offset': len(content) + 1, 'length': None, 'header': beyond[0]},
        },
    }
    check(value)
    return json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + '\n'


def check(value):
    """Every example agrees with the functions above."""
    key = value['key']
    public = bytes.fromhex(key['public_key_hex'])
    assert key_of_spki(bytes.fromhex(key['spki_hex'])) == public
    assert key_of_spki(bytes.fromhex(key['spki_hex'])[:-1]) is None
    assert key['txt'] == txt(key['device_id'], public) and UUID4.fullmatch(key['device_id'])
    for case in value['paths']:
        assert path_problem(case['path']) == case['problem'], case['name']
    for case in value['offers']:
        assert offer_problem(case['offer']) == case['problem'], case['name']
    for case in value['requests']:
        assert request_problem(case['request']) == case['problem'], case['name']
    fetch = value['fetch']
    content = bytes.fromhex(fetch['content_hex'])
    got = b''
    for part in fetch['ranges']:
        header, chunk, closing = serve_fetch(content, part['offset'], part['length'])
        assert header == part['header'] and closing == part['closing']
        got += chunk
    assert got == content and fetch['ranges'][-1]['closing']['data']['sha256'] == fetch['sha256']
    assert fetch['ranges'][0]['closing']['data']['sha256'] is None
    assert fetch['whole']['closing']['data']['sha256'] == fetch['sha256']
    assert fetch['out_of_range']['header']['error']['code'] == 'range'


def main():
    args = sys.argv[1:]
    text = build()
    if args == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/link-examples.py' % OUT, file=sys.stderr)
            return 1
        check(json.loads(OUT.read_text(encoding='utf-8')))
        return 0
    if args:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
