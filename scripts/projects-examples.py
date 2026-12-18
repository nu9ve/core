#!/usr/bin/env python3
"""Writes data/projects-examples-v1.json, the examples of contracts/nu9ve-projects-v1.md.

Snapshots go as JSON *text*, so each language reads them with its own parser. The functions below are the
reference of the contract (the key of a remote, its service, and the first problem of a snapshot); writing the
file runs every example through them, so an example that contradicts the contract is never written.

    python3 -I scripts/projects-examples.py          rewrite the file
    python3 -I scripts/projects-examples.py --check  fail if the file is not what this script writes
"""

import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'projects-examples-v1.json'
CONTRACT = 'nu9ve-projects-snapshot/1'
MAX_BYTES = 1024 * 1024
MAX_ENTRIES = 2000
MAX_COUNT = 2 ** 53 - 1
MAX_KEY = 256
UUID4 = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}')
UTC = re.compile(r'[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]{1,9})?Z')
HOST = re.compile(r'[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+')
SEGMENT = re.compile(r'[a-z0-9._~-]+')
ID = re.compile(r'[A-Za-z0-9_-]{1,64}')
MEDIA_KEY = re.compile(r'[a-z0-9-]{1,64}')
STAGE = re.compile(r'[a-z][a-z0-9_]{0,31}')
SCHEMES = ('https', 'http', 'ssh', 'git', 'git+ssh', 'ssh+git')
# §3: the same service over SSH on port 443 has the key of its main host.
ALIASES = {'ssh.github.com': 'github.com', 'altssh.gitlab.com': 'gitlab.com'}
SERVICES = ('github', 'gitlab', 'other', 'local', 'none')
STATES = ('clean', 'changes', 'ahead', 'behind', 'diverged', 'conflict', 'no_upstream', 'no_remote', 'error')
FORBIDDEN = ('path', 'remote', 'url', 'files', 'diff', 'worktrees')


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def host_service(host):
    """§3: the service of a host that has a key."""
    if host == 'github.com' or host.endswith('.github.com'):
        return 'github'
    if host == 'gitlab.com' or host.startswith('gitlab.'):
        return 'gitlab'
    return 'other'


def remote_key(url):
    """§3: (key, service) of a remote URL, or None when it has no global key (a path, file://, …)."""
    url = url.strip(' \t\r\n')
    if '://' in url:
        scheme, rest = url.split('://', 1)
        if scheme.lower() not in SCHEMES:
            return None
    elif ':' in url:
        before, after = url.split(':', 1)
        # scp-like `user@host:path`; one letter before the colon is a Windows drive, a slash makes it a path.
        if len(before) < 2 or '/' in before or '\\' in before:
            return None
        rest = before + '/' + after
    else:
        return None
    rest = re.split(r'[?#]', rest, maxsplit=1)[0]
    if '/' not in rest:
        return None
    authority, path = rest.split('/', 1)
    host = authority.rsplit('@', 1)[-1]
    if host.startswith('['):
        return None
    host = host.split(':', 1)[0].lower()
    host = ALIASES.get(host, host)
    if not HOST.fullmatch(host):
        return None
    path = path.strip('/')
    if path.endswith('.git'):
        path = path[:-4].rstrip('/')
    path = path.lower()
    segments = path.split('/')
    if not path or any(s in ('.', '..') or not SEGMENT.fullmatch(s) for s in segments):
        return None
    key = host + '/' + path
    if len(key) > MAX_KEY:
        return None
    return key, host_service(host)


def text_ok(value, low, high, slashes=True):
    return (isinstance(value, str) and low <= len(value) <= high
            and not any(ord(c) < 0x20 or 0x7f <= ord(c) <= 0x9f for c in value)
            and (slashes or ('/' not in value and '\\' not in value)))


def count_ok(value):
    return isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= MAX_COUNT


def derived_state(entry):
    """§4.3: the state a repo has from its counts, for every state but error and no_upstream."""
    if entry['conflicts'] > 0:
        return 'conflict'
    if entry['service'] == 'none':
        return 'changes' if entry['changes'] > 0 else 'no_remote'
    if entry['ahead'] > 0 and entry['behind'] > 0:
        return 'diverged'
    if entry['behind'] > 0:
        return 'behind'
    if entry['ahead'] > 0:
        return 'ahead'
    return 'changes' if entry['changes'] > 0 else 'clean'


def absent(entry, field):
    return entry.get(field) is None


def code_problem(entry, ids):
    """§4.2: the first problem of one repo, in the order the contract lists them."""
    if not isinstance(entry, dict):
        return 'bad_entry'
    if any(field in entry for field in FORBIDDEN):
        return 'forbidden_field'
    for field, kind in (('id', str), ('name', str), ('service', str), ('state', str), ('ahead', int),
                        ('behind', int), ('changes', int), ('conflicts', int)):
        if field not in entry:
            return 'missing_field'
        if not isinstance(entry[field], kind) or isinstance(entry[field], bool):
            return 'wrong_type'
    for field in ('key', 'group', 'branch', 'last_fetch'):
        if not absent(entry, field) and not isinstance(entry[field], str):
            return 'wrong_type'
    if not absent(entry, 'last_commit') and not isinstance(entry['last_commit'], dict):
        return 'wrong_type'
    if not ID.fullmatch(entry['id']):
        return 'bad_id'
    if entry['id'] in ids:
        return 'duplicate_id'
    if not text_ok(entry['name'], 1, 128, slashes=False):
        return 'bad_name'
    if entry['service'] not in SERVICES:
        return 'bad_service'
    if absent(entry, 'key'):
        if entry['service'] not in ('local', 'none'):
            return 'bad_key'
    else:
        normal = remote_key('https://' + entry['key'])
        if normal is None or normal[0] != entry['key']:
            return 'bad_key'
        if entry['service'] != normal[1]:
            return 'bad_service'
    if not absent(entry, 'group') and not text_ok(entry['group'], 1, 64):
        return 'bad_group'
    if not absent(entry, 'branch') and not text_ok(entry['branch'], 1, 255):
        return 'bad_branch'
    if entry['state'] not in STATES:
        return 'bad_state'
    if not all(count_ok(entry[f]) for f in ('ahead', 'behind', 'changes', 'conflicts')):
        return 'bad_count'
    if entry['state'] == 'no_upstream':
        if (entry['service'] == 'none' or entry['conflicts'] > 0 or entry['ahead'] > 0
                or entry['behind'] > 0):
            return 'state_mismatch'
    elif entry['state'] != 'error' and entry['state'] != derived_state(entry):
        return 'state_mismatch'
    if not absent(entry, 'last_commit'):
        commit = entry['last_commit']
        if not (isinstance(commit.get('at'), str) and UTC.fullmatch(commit['at'])
                and text_ok(commit.get('subject'), 0, 200)):
            return 'bad_last_commit'
    if not absent(entry, 'last_fetch') and not UTC.fullmatch(entry['last_fetch']):
        return 'bad_last_fetch'
    return None


def media_problem(entry, keys):
    if not isinstance(entry, dict):
        return 'bad_entry'
    for field, kind in (('key', str), ('name', str), ('stage', str), ('pending', int)):
        if field not in entry:
            return 'missing_field'
        if not isinstance(entry[field], kind) or isinstance(entry[field], bool):
            return 'wrong_type'
    if not MEDIA_KEY.fullmatch(entry['key']):
        return 'bad_key'
    if entry['key'] in keys:
        return 'duplicate_key'
    if not text_ok(entry['name'], 1, 128):
        return 'bad_name'
    if not STAGE.fullmatch(entry['stage']):
        return 'bad_stage'
    if not count_ok(entry['pending']):
        return 'bad_count'
    return None


def snapshot_problem(text):
    """§4: None when the snapshot is valid, otherwise {problem, at}: the first problem, and where."""
    def found(problem, at=None):
        return {'problem': problem, 'at': at}
    if len(text.encode('utf-8')) > MAX_BYTES:
        return found('too_large')
    if text.startswith('\ufeff'):
        return found('bom')
    try:
        value = load(text)
    except ValueError:
        return found('not_json')
    if not isinstance(value, dict):
        return found('not_object')
    for field, kind in (('contract', str), ('device_id', str), ('device_name', str), ('taken_at', str),
                        ('code', list)):
        if field not in value:
            return found('missing_field')
        if not isinstance(value[field], kind):
            return found('wrong_type')
    if value.get('media') is not None and not isinstance(value['media'], list):
        return found('wrong_type')
    if value['contract'] != CONTRACT:
        return found('unknown_contract')
    if not UUID4.fullmatch(value['device_id']):
        return found('bad_device_id')
    if not text_ok(value['device_name'], 1, 64):
        return found('bad_device_name')
    if not UTC.fullmatch(value['taken_at']):
        return found('bad_taken_at')
    media = value.get('media') or []
    if len(value['code']) > MAX_ENTRIES or len(media) > MAX_ENTRIES:
        return found('too_many')
    ids = set()
    for i, entry in enumerate(value['code']):
        problem = code_problem(entry, ids)
        if problem:
            return found(problem, f'code/{i}')
        ids.add(entry['id'])
    keys = set()
    for i, entry in enumerate(media):
        problem = media_problem(entry, keys)
        if problem:
            return found(problem, f'media/{i}')
        keys.add(entry['key'])
    return None


DEVICE = '5577236d-8f1e-4c2b-9a3d-0e1f2a3b4c5d'


def repo(**fields):
    base = {'id': 'r1', 'name': 'notas', 'key': 'github.com/ana/notas', 'service': 'github', 'branch': 'main',
            'state': 'clean', 'ahead': 0, 'behind': 0, 'changes': 0, 'conflicts': 0}
    base.update(fields)
    return {k: v for k, v in base.items() if v is not ...}


def snapshot(code=None, **fields):
    base = {'contract': CONTRACT, 'device_id': DEVICE, 'device_name': 'M1', 'taken_at': '2026-12-17T20:00:00Z',
            'code': [repo()] if code is None else code}
    base.update(fields)
    return {k: v for k, v in base.items() if v is not ...}


def text(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


FULL = snapshot(code=[
    repo(id='a7Qe2', name='notas', key='github.com/ana/notas', group='Escritura', branch='main', state='ahead',
         ahead=2, changes=3, last_commit={'at': '2026-12-17T18:42:10Z', 'subject': 'Índice por fecha'},
         last_fetch='2026-12-17T19:55:00Z'),
    repo(id='b81kz', name='web', key='gitlab.com/ana/web', service='gitlab', branch='feat/menu', state='diverged',
         ahead=1, behind=4, last_fetch='2026-12-16T09:00:00.250Z'),
    repo(id='c0', name='herramientas', key='git.example.org/equipo/herramientas', service='other', branch=None,
         state='no_upstream', changes=1),
    repo(id='d-9_', name='borrador', key=..., service='none', branch='main', state='changes', changes=7,
         last_commit={'at': '2026-12-01T10:00:00Z', 'subject': ''}),
    repo(id='e1', name='espejo', key=..., service='local', branch='main', state='behind', behind=1),
    repo(id='f1', name='notas-copia', key='github.com/ana/notas', branch='main', state='behind', behind=3),
    repo(id='g1', name='roto', key=..., service='none', branch=None, state='error'),
], media=[{'key': 'terra', 'name': 'Terra', 'stage': 'editing', 'pending': 4}])

SNAPSHOTS = [
    ('every state and service, with media; the same key twice on one machine', text(FULL)),
    ('code only, the smallest', text(snapshot())),
    ('empty code, media null', text(snapshot(code=[], media=None))),
    ('unknown fields are ignored', text(snapshot(code=[repo(stars=3)], extra={'a': 1}))),
    ('a 64-character device name', text(snapshot(device_name='M' * 64))),
    ('pretty-printed', json.dumps(snapshot(), indent=2)),
    ('a BOM', '\ufeff' + text(snapshot())),
    ('not JSON', '{"contract":'),
    ('NaN is not JSON', text(snapshot(code=[]))[:-1] + ',"x":NaN}'),
    ('an array', '[]'),
    ('no device_id', text(snapshot(device_id=...))),
    ('code is not an array', text(snapshot(code={}))),
    ('media is not an array', text(snapshot(media={}))),
    ('another contract', text(snapshot(contract='nu9ve-projects-snapshot/2'))),
    ('an uppercase device_id', text(snapshot(device_id=DEVICE.upper()))),
    ('an empty device name', text(snapshot(device_name=''))),
    ('a device name with a newline', text(snapshot(device_name='M1\n'))),
    ('a local time', text(snapshot(taken_at='2026-12-17T20:00:00+01:00'))),
    ('a repo that is not an object', text(snapshot(code=['notas']))),
    ('a repo with its path', text(snapshot(code=[repo(path='/Users/ana/code/notas')]))),
    ('a repo with its remote URL', text(snapshot(code=[repo(remote='git@github.com:ana/notas.git')]))),
    ('a repo with its files', text(snapshot(code=[repo(files=['README.md'])]))),
    ('a repo without state', text(snapshot(code=[repo(state=...)]))),
    ('a count as a string', text(snapshot(code=[repo(ahead='2')]))),
    ('a count as a float', text(snapshot(code=[repo(ahead=2.0, state='ahead')]))),
    ('a count as a boolean', text(snapshot(code=[repo(conflicts=False)]))),
    ('a key that is a number', text(snapshot(code=[repo(key=7)]))),
    ('an id with a slash', text(snapshot(code=[repo(id='a/b')]))),
    ('two repos with the same id', text(snapshot(code=[repo(), repo(name='otra', key='github.com/ana/otra')]))),
    ('a name that is a path', text(snapshot(code=[repo(name='code/notas')]))),
    ('a Windows path as name', text(snapshot(code=[repo(name='C:\\code\\notas')]))),
    ('an empty name', text(snapshot(code=[repo(name='')]))),
    ('an unknown service', text(snapshot(code=[repo(service='bitbucket')]))),
    ('github without key', text(snapshot(code=[repo(key=...)]))),
    ('a key with uppercase', text(snapshot(code=[repo(key='github.com/Ana/notas')]))),
    ('a key ending in .git', text(snapshot(code=[repo(key='github.com/ana/notas.git')]))),
    ('a key that is a URL', text(snapshot(code=[repo(key='https://github.com/ana/notas')]))),
    ('a key with a host alias', text(snapshot(code=[repo(key='ssh.github.com/ana/notas')]))),
    ('a key for a repo without remote', text(snapshot(code=[repo(service='none', state='no_remote')]))),
    ('a key with the wrong service', text(snapshot(code=[repo(key='gitlab.com/ana/web')]))),
    ('an empty group', text(snapshot(code=[repo(group='')]))),
    ('an empty branch', text(snapshot(code=[repo(branch='')]))),
    ('an unknown state', text(snapshot(code=[repo(state='dirty')]))),
    ('a negative count', text(snapshot(code=[repo(changes=-1)]))),
    ('clean with changes', text(snapshot(code=[repo(changes=2)]))),
    ('ahead and behind but not diverged', text(snapshot(code=[repo(state='ahead', ahead=1, behind=1)]))),
    ('conflicts that do not say so', text(snapshot(code=[repo(state='changes', changes=2, conflicts=1)]))),
    ('no_remote with a remote', text(snapshot(code=[repo(state='no_remote')]))),
    ('no_upstream that is behind', text(snapshot(code=[repo(state='no_upstream', behind=2)]))),
    ('a commit without time', text(snapshot(code=[repo(last_commit={'subject': 'x'})]))),
    ('a commit subject too long', text(snapshot(code=[repo(last_commit={'at': '2026-12-17T18:00:00Z',
                                                                         'subject': 'x' * 201})]))),
    ('a fetch time without zone', text(snapshot(code=[repo(last_fetch='2026-12-17T19:55:00')]))),
    ('the problem of the second repo', text(snapshot(code=[repo(), repo(id='r2', branch='')]))),
    ('a media key with a space', text(snapshot(media=[{'key': 'mi viaje', 'name': 'Viaje', 'stage': 'ingest',
                                                        'pending': 0}]))),
    ('a media entry without pending', text(snapshot(media=[{'key': 'terra', 'name': 'Terra',
                                                             'stage': 'editing'}]))),
    ('two media entries with one key', text(snapshot(media=[{'key': 'terra', 'name': 'T', 'stage': 'a', 'pending': 0},
                                                            {'key': 'terra', 'name': 'U', 'stage': 'b', 'pending': 1}]))),
    ('too many repos, counted before any is read', text(snapshot(code=[{}] * (MAX_ENTRIES + 1)))),
]

REMOTES = [
    ('git@github.com:ana/notas.git', 'github.com/ana/notas', 'github'),
    ('git@github.com:Ana/Notas.git', 'github.com/ana/notas', 'github'),
    ('https://github.com/ana/notas', 'github.com/ana/notas', 'github'),
    ('https://github.com/ana/notas.git/', 'github.com/ana/notas', 'github'),
    ('HTTPS://GitHub.com/ana/notas', 'github.com/ana/notas', 'github'),
    ('https://x-access-token:ghp_secreto@github.com/ana/notas.git', 'github.com/ana/notas', 'github'),
    ('ssh://git@github.com:22/ana/notas.git', 'github.com/ana/notas', 'github'),
    ('ssh://git@ssh.github.com:443/ana/notas.git', 'github.com/ana/notas', 'github'),
    ('git+ssh://git@github.com/ana/notas', 'github.com/ana/notas', 'github'),
    ('git@github.com:/ana/notas.git', 'github.com/ana/notas', 'github'),
    ('  https://github.com/ana/notas\n', 'github.com/ana/notas', 'github'),
    ('https://github.com/ana/notas?tab=readme#top', 'github.com/ana/notas', 'github'),
    ('git@gitlab.com:ana/grupo/web.git', 'gitlab.com/ana/grupo/web', 'gitlab'),
    ('https://gitlab.example.com/equipo/app.git', 'gitlab.example.com/equipo/app', 'gitlab'),
    ('ssh://git@altssh.gitlab.com:443/ana/web.git', 'gitlab.com/ana/web', 'gitlab'),
    ('git://git.example.org/equipo/herramientas.git', 'git.example.org/equipo/herramientas', 'other'),
    ('https://git.example.org/~ana/notas', 'git.example.org/~ana/notas', 'other'),
    ('/Volumes/Disco/notas.git', None, None),
    ('../notas.git', None, None),
    ('file:///tmp/notas.git', None, None),
    ('C:\\code\\notas.git', None, None),
    ('C:/code/notas.git', None, None),
    ('\\\\servidor\\repos\\notas.git', None, None),
    ('ftp://example.org/ana/notas.git', None, None),
    ('ssh://git@servidor/ana/notas.git', None, None),
    ('ssh://git@[::1]:22/ana/notas.git', None, None),
    ('https://github.com', None, None),
    ('https://github.com/', None, None),
    ('https://github.com/ana//notas', None, None),
    ('https://github.com/ana/../notas', None, None),
    ('https://github.com/ana/mis notas', None, None),
    ('https://github.com/ana/ñandú', None, None),
    ('notas', None, None),
    ('', None, None),
]

HOSTS = [
    ('github.com', 'github'),
    ('ssh.github.com', 'github'),
    ('gitlab.com', 'gitlab'),
    ('gitlab.example.com', 'gitlab'),
    ('codeberg.org', 'other'),
    ('notgithub.com', 'other'),
]


def build():
    remotes = []
    for url, key, service in REMOTES:
        got = remote_key(url)
        expected = None if key is None else (key, service)
        assert got == expected, (url, got, expected)
        remotes.append({'url': url, 'key': key, 'service': service})
    for host, service in HOSTS:
        assert host_service(host) == service, host
    snapshots = []
    for name, value in SNAPSHOTS:
        problem = snapshot_problem(value)
        snapshots.append({'name': name, 'text': value,
                          'problem': None if problem is None else problem['problem'],
                          'at': None if problem is None else problem['at']})
    valid = [s['name'] for s in snapshots if s['problem'] is None]
    assert valid == ['every state and service, with media; the same key twice on one machine',
                     'code only, the smallest', 'empty code, media null', 'unknown fields are ignored',
                     'a 64-character device name', 'pretty-printed'], valid
    # Each invalid example fails for the reason its name gives, not for an earlier one.
    expected = {
        'a BOM': 'bom', 'not JSON': 'not_json', 'NaN is not JSON': 'not_json', 'an array': 'not_object',
        'no device_id': 'missing_field', 'code is not an array': 'wrong_type', 'media is not an array': 'wrong_type',
        'another contract': 'unknown_contract', 'an uppercase device_id': 'bad_device_id',
        'an empty device name': 'bad_device_name', 'a device name with a newline': 'bad_device_name',
        'a local time': 'bad_taken_at', 'a repo that is not an object': 'bad_entry',
        'a repo with its path': 'forbidden_field', 'a repo with its remote URL': 'forbidden_field',
        'a repo with its files': 'forbidden_field', 'a repo without state': 'missing_field',
        'a count as a string': 'wrong_type', 'a count as a float': 'wrong_type',
        'a count as a boolean': 'wrong_type', 'a key that is a number': 'wrong_type', 'an id with a slash': 'bad_id',
        'two repos with the same id': 'duplicate_id', 'a name that is a path': 'bad_name',
        'a Windows path as name': 'bad_name', 'an empty name': 'bad_name', 'an unknown service': 'bad_service',
        'github without key': 'bad_key', 'a key with uppercase': 'bad_key', 'a key ending in .git': 'bad_key',
        'a key that is a URL': 'bad_key', 'a key with a host alias': 'bad_key',
        'a key for a repo without remote': 'bad_service', 'a key with the wrong service': 'bad_service',
        'an empty group': 'bad_group', 'an empty branch': 'bad_branch', 'an unknown state': 'bad_state',
        'a negative count': 'bad_count', 'clean with changes': 'state_mismatch',
        'ahead and behind but not diverged': 'state_mismatch', 'conflicts that do not say so': 'state_mismatch',
        'no_remote with a remote': 'state_mismatch', 'no_upstream that is behind': 'state_mismatch',
        'a commit without time': 'bad_last_commit', 'a commit subject too long': 'bad_last_commit',
        'a fetch time without zone': 'bad_last_fetch', 'the problem of the second repo': 'bad_branch',
        'a media key with a space': 'bad_key', 'a media entry without pending': 'missing_field',
        'two media entries with one key': 'duplicate_key', 'too many repos, counted before any is read': 'too_many',
    }
    for s in snapshots:
        if s['problem'] is not None:
            assert expected[s['name']] == s['problem'], (s['name'], s['problem'])
    assert {s['name'] for s in snapshots if s['problem']} == set(expected)
    return {
        'contract': 'contracts/nu9ve-projects-v1.md',
        'regenerate': 'python3 -I scripts/projects-examples.py',
        'note': 'remotes: §3, key null means no global key; hosts: §3; snapshots: §4, problem null means valid, '
                'at is code/<i> or media/<i> for a problem inside one entry.',
        'remotes': remotes,
        'hosts': [{'host': h, 'service': s} for h, s in HOSTS],
        'snapshots': snapshots,
    }


def main():
    text_out = json.dumps(build(), ensure_ascii=False, indent=2) + '\n'
    if sys.argv[1:] == ['--check']:
        if not OUT.exists() or OUT.read_text(encoding='utf-8') != text_out:
            print(f'{OUT} is not what scripts/projects-examples.py writes', file=sys.stderr)
            sys.exit(1)
        return
    OUT.write_text(text_out, encoding='utf-8')


if __name__ == '__main__':
    main()
