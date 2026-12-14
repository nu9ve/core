#!/usr/bin/env python3
"""Writes data/device-examples-v1.json, the examples of contracts/nu9ve-device-v1.md.

Files go as JSON *text*, so each language reads them with its own parser. The functions below are a reference
of the contract (where the file is, what a valid file is, host_check, and the state a reader gets); writing the
file runs every example through them, so an example that contradicts the contract is never written.

    python3 -I scripts/device-examples.py          rewrite the file
    python3 -I scripts/device-examples.py --check  fail if the file is not what this script writes
"""

import hashlib
import json
import re
import sys
import unicodedata
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'device-examples-v1.json'
UUID4 = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}')
HEX64 = re.compile(r'[0-9a-f]{64}')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
OS = ('macos', 'windows', 'linux')
MAX_BYTES = 4 * 1024


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def device_file(platform, env):
    """§1: the file, or None when there is none (never a guess)."""
    override = env.get('NU9VE_DEVICE_FILE')
    if override is not None:
        absolute = re.match(r'[A-Za-z]:\\', override) if platform == 'windows' else override.startswith('/')
        return override if absolute else None
    if platform == 'macos' and env.get('HOME', '').startswith('/'):
        return env['HOME'].rstrip('/') + '/Library/Application Support/nu9ve/device.json'
    if platform == 'windows' and env.get('LOCALAPPDATA'):
        return env['LOCALAPPDATA'].rstrip('\\') + '\\nu9ve\\device.json'
    if platform == 'linux':
        data = env.get('XDG_DATA_HOME', '')
        if data.startswith('/'):
            return data.rstrip('/') + '/nu9ve/device.json'
        if env.get('HOME', '').startswith('/'):
            return env['HOME'].rstrip('/') + '/.local/share/nu9ve/device.json'
    return None


def name_ok(name):
    return (isinstance(name, str) and 1 <= len(name) <= 64
            and not any(unicodedata.category(c) == 'Cc' for c in name))


def file_problem(text):
    """§2: None when the file is valid, otherwise why not."""
    if len(text.encode('utf-8')) > MAX_BYTES:
        return 'too_large'
    if text.startswith('\ufeff'):
        return 'bom'
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    for field in ('contract', 'device_id', 'name', 'created_at', 'os'):
        if field not in value:
            return 'missing_field'
        if not isinstance(value[field], str):
            return 'wrong_type'
    if value['contract'] != 'nu9ve-device/1':
        return 'unknown_contract'
    if not UUID4.fullmatch(value['device_id']):
        return 'bad_device_id'
    if not name_ok(value['name']):
        return 'bad_name'
    if not RFC3339_UTC.fullmatch(value['created_at']):
        return 'bad_time'
    if value['os'] not in OS:
        return 'bad_os'
    if 'host_check' in value and not (isinstance(value['host_check'], str) and HEX64.fullmatch(value['host_check'])):
        return 'bad_host_check'
    if 'previous_device_id' in value:
        previous = value['previous_device_id']
        if not (isinstance(previous, str) and UUID4.fullmatch(previous)) or previous == value['device_id']:
            return 'bad_previous_device_id'
    return None


def host_check(device_id, platform_id):
    """§5."""
    return hashlib.sha256(('nu9ve-device/1\n' + device_id + '\n' + platform_id).encode('utf-8')).hexdigest()


def state(text, platform_id):
    """§4 and §5: ok, copied or none. text None means there is no file; platform_id None means unreadable."""
    if text is None or file_problem(text):
        return 'none'
    value = load(text)
    if 'host_check' in value and platform_id is not None:
        if host_check(value['device_id'], platform_id) != value['host_check']:
            return 'copied'
    return 'ok'


def default_name(os_name, device_id):
    """§2: the name while the person has not chosen one."""
    return {'macos': 'Mac', 'windows': 'PC', 'linux': 'Linux'}[os_name] + ' ' + device_id[:4]


def build():
    device_id = '6f0c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f'
    other_id = '9a1e7c55-3d2b-4f60-a1b2-c3d4e5f60718'
    mac_platform = '8B3F0C2D-1A4E-5F60-9C7B-2D3E4F5A6B7C'
    other_platform = '0D1C2B3A-4F5E-6D7C-8B9A-A1B2C3D4E5F6'

    def device(**changes):
        value = {'contract': 'nu9ve-device/1', 'device_id': device_id, 'name': 'M2',
                 'created_at': '2026-11-22T20:00:00Z', 'os': 'macos',
                 'host_check': host_check(device_id, mac_platform)}
        for key, val in changes.items():
            if val is None:
                value.pop(key, None)
            else:
                value[key] = val
        return json.dumps(value, ensure_ascii=False, separators=(',', ':'))

    files = [
        ('a Mac with host_check', device(), None),
        ('without host_check', device(host_check=None), None),
        ('a copy that was detected', device(device_id=other_id, host_check=host_check(other_id, mac_platform),
                                            previous_device_id=device_id, name='M2 (nueva)'), None),
        ('name with accents and spaces', device(name='Mac de diseño'), None),
        ('unknown fields are ignored', device(key={'algorithm': 'ed25519'}), None),
        ('Windows', device(os='windows', name='PC'), None),
        ('missing name', device(name=None), 'missing_field'),
        ('device_id not a UUID 4', device(device_id='6f0c2a4e-9b1d-1c3a-8e5f-0a1b2c3d4e5f'), 'bad_device_id'),
        ('device_id in upper case', device(device_id=device_id.upper()), 'bad_device_id'),
        ('empty name', device(name=''), 'bad_name'),
        ('name with a control character', device(name='M2\n'), 'bad_name'),
        ('name longer than 64', device(name='x' * 65), 'bad_name'),
        ('time without Z', device(created_at='2026-11-22T20:00:00+00:00'), 'bad_time'),
        ('unknown os', device(os='ios'), 'bad_os'),
        ('other contract', device(contract='nu9ve-device/2'), 'unknown_contract'),
        ('host_check not hex', device(host_check='xyz'), 'bad_host_check'),
        ('previous is itself', device(previous_device_id=device_id), 'bad_previous_device_id'),
        ('number as name', device(name=4), 'wrong_type'),
        ('not an object', '[]', 'not_object'),
        ('not JSON', '{"contract":', 'not_json'),
        ('NaN is not JSON', '{"contract":NaN}', 'not_json'),
        ('larger than 4 KiB', device(padding='x' * 4096), 'too_large'),
        ('starts with a BOM', '\ufeff' + device(), 'bom'),
    ]
    file_cases = []
    for name, text, want in files:
        got = file_problem(text)
        assert got == want, (name, got)
        file_cases.append({'name': name, 'text': text, 'problem': want})

    checks = []
    for did, pid in ((device_id, mac_platform), (device_id, other_platform), (other_id, mac_platform),
                     (device_id, '5c2e9a1f-0b3d-4e6f-8a7b-9c0d1e2f3a4b')):
        checks.append({'device_id': did, 'platform_id': pid, 'host_check': host_check(did, pid)})
    assert len({c['host_check'] for c in checks}) == len(checks)

    states = [
        ('same machine', device(), mac_platform, 'ok'),
        ('copied to another machine', device(), other_platform, 'copied'),
        ('platform id unreadable', device(), None, 'ok'),
        ('no host_check: nothing to compare', device(host_check=None), other_platform, 'ok'),
        ('no file', None, mac_platform, 'none'),
        ('invalid file', device(os='ios'), mac_platform, 'none'),
    ]
    state_cases = []
    for name, text, pid, want in states:
        got = state(text, pid)
        assert got == want, (name, got)
        state_cases.append({'name': name, 'text': text, 'platform_id': pid, 'state': want})

    locations = [
        ('macos', {'HOME': '/Users/ana'}, '/Users/ana/Library/Application Support/nu9ve/device.json'),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, 'C:\\Users\\ana\\AppData\\Local\\nu9ve\\device.json'),
        ('linux', {'HOME': '/home/ana'}, '/home/ana/.local/share/nu9ve/device.json'),
        ('linux', {'HOME': '/home/ana', 'XDG_DATA_HOME': '/data/ana'}, '/data/ana/nu9ve/device.json'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_DEVICE_FILE': '/tmp/qa/device.json'}, '/tmp/qa/device.json'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_DEVICE_FILE': 'qa/device.json'}, None),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local', 'NU9VE_DEVICE_FILE': 'D:\\qa\\device.json'}, 'D:\\qa\\device.json'),
        ('windows', {}, None),
    ]
    location_cases = []
    for platform, env, want in locations:
        got = device_file(platform, env)
        assert got == want, (platform, env, got)
        location_cases.append({'platform': platform, 'env': env, 'file': want})

    names = []
    for os_name in OS:
        names.append({'os': os_name, 'device_id': device_id, 'name': default_name(os_name, device_id)})
    assert names[0]['name'] == 'Mac 6f0c'

    document = {
        'contract': 'contracts/nu9ve-device-v1.md',
        'regenerate': 'python3 -I scripts/device-examples.py',
        'note': 'locations: §1; files: problem null means valid (§2); default_names: §2; host_check: §5; '
                'states: what a reader gets (§4, §5), platform_id null means it cannot be read, text null means no file.',
        'locations': location_cases,
        'files': file_cases,
        'default_names': names,
        'host_check': checks,
        'states': state_cases,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/device-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
