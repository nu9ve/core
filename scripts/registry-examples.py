#!/usr/bin/env python3
"""Writes data/registry-examples-v1.json, the examples of contracts/nu9ve-registry-v1.md.

Records go as JSON *text*, so each language reads them with its own parser. The functions below are a
reference of the client rules (folder, file name, record, permissions, liveness, Windows start time); writing
the file runs every example through them, so an example that contradicts the contract is never written.

    python3 -I scripts/registry-examples.py          rewrite the file
    python3 -I scripts/registry-examples.py --check  fail if the file is not what this script writes
"""

import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'registry-examples-v1.json'
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
CAPABILITY = re.compile(r'[a-z][a-z0-9_]*_v[0-9]+')
PROFILE_ID = re.compile(r'[a-z0-9][a-z0-9-]{0,31}')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
MAX_BYTES = 16 * 1024
MAX_SAFE = 2 ** 53 - 1
FILETIME_UNIX_EPOCH = 116444736000000000


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def engines_dir(platform, env):
    """§1: the folder, or None when there is none (never a guess)."""
    override = env.get('NU9VE_ENGINES_DIR')
    if override is not None:
        absolute = override.startswith('/') if platform == 'macos' else re.match(r'[A-Za-z]:\\', override)
        return override if absolute else None
    if 'NU9VE_AGENT_DIR' in env:
        return None  # a QA agent never sees the person's folder
    if platform == 'macos' and env.get('HOME', '').startswith('/'):
        return env['HOME'].rstrip('/') + '/Library/Application Support/nu9ve/engines'
    if platform == 'windows' and env.get('LOCALAPPDATA'):
        return env['LOCALAPPDATA'].rstrip('\\') + '\\nu9ve\\engines'
    return None


def listed(file_name):
    """§5: only <app>.json with a valid app name is a registry file."""
    return file_name.endswith('.json') and APP.fullmatch(file_name[:-5]) is not None


def record_problem(file_name, text, stat=None):
    """§2, §3, §5 and §6 as a client reads a record: None when valid, otherwise why not."""
    if stat is not None:
        if stat['kind'] != 'file' or stat['owner'] != 'self' or int(stat['mode'], 8) & 0o077:
            return 'unsafe_permissions'
    if len(text.encode('utf-8')) > MAX_BYTES:
        return 'too_large'
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    fields = {
        'contract': str, 'app': str, 'app_version': str, 'pid': int, 'process_start_us': int,
        'transport': dict, 'engine': dict, 'capabilities': list, 'written_at': str,
    }
    for name, kind in fields.items():
        if name not in value:
            return 'missing_field'
        if kind is int and not is_int(value[name]) or kind is not int and not isinstance(value[name], kind):
            return 'wrong_type'
    if value['contract'] != 'nu9ve-registry/1':
        return 'unknown_contract'
    if not APP.fullmatch(value['app']):
        return 'bad_app'
    if file_name != value['app'] + '.json':
        return 'app_mismatch'
    if not 1 <= value['pid'] <= 2 ** 32 - 1:
        return 'bad_pid'
    if not 0 < value['process_start_us'] <= MAX_SAFE:
        return 'bad_start'
    if not RFC3339_UTC.fullmatch(value['written_at']):
        return 'bad_time'
    engine = value['engine']
    if any(not isinstance(engine.get(k), str) or not engine[k] for k in ('contract', 'protocol', 'engine', 'version')):
        return 'bad_engine'
    if not all(isinstance(c, str) and CAPABILITY.fullmatch(c) for c in value['capabilities']):
        return 'bad_capability'
    transport = value['transport']
    if transport.get('kind') == 'unix':
        if not isinstance(transport.get('path'), str) or not transport['path'].startswith('/'):
            return 'bad_transport'
    elif transport.get('kind') == 'pipe':
        name = transport.get('name')
        if not isinstance(name, str) or not name.startswith('\\\\.\\pipe\\') or len(name) <= 9:
            return 'bad_transport'
    else:
        return 'unknown_transport'
    if 'profile_id' in value:  # minor version of 2026-11-25 (nu9ve-profile-v1 §2)
        profile_id = value['profile_id']
        if not isinstance(profile_id, str) or not PROFILE_ID.fullmatch(profile_id):
            return 'bad_profile_id'
    return None


INSTALLED_FIELDS = (
    ('contract', str), ('app', str), ('app_version', str), ('bundle', str), ('engine', str),
    ('serve', str), ('profile_arg', bool), ('team_id', (str, type(None))), ('written_at', str),
)
# Apple's team, or Windows' publisher id (§10.6).
TEAM_ID = re.compile(r'[A-Z0-9]{10}|[0-9a-hjkmnp-tv-z]{13}')


def has_control(text):
    return any(ord(c) < 0x20 or 0x7f <= ord(c) < 0xa0 for c in text)


def installed_problem(file_name, text, stat=None):
    """§10.1 as a client reads installed/<app>.json: None when valid, otherwise why not."""
    if stat is not None:
        if stat['kind'] != 'file' or stat['owner'] != 'self' or int(stat['mode'], 8) & 0o077:
            return 'unsafe_permissions'
    if len(text.encode('utf-8')) > MAX_BYTES:
        return 'too_large'
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    for name, kind in INSTALLED_FIELDS:
        if name not in value:
            return 'missing_field'
        if kind is bool and not isinstance(value[name], bool) or kind is str and not isinstance(value[name], str) \
                or isinstance(kind, tuple) and (isinstance(value[name], bool) or not isinstance(value[name], kind)):
            return 'wrong_type'
    if value['contract'] != 'nu9ve-installed/1':
        return 'unknown_contract'
    if not APP.fullmatch(value['app']):
        return 'bad_app'
    if file_name != value['app'] + '.json':
        return 'app_mismatch'
    version = value['app_version']
    if not 1 <= len(version) <= 64 or has_control(version):
        return 'bad_version'
    bundle = value['bundle']
    windows_absolute = re.match(r'[A-Za-z]:\\', bundle) or bundle.startswith('\\\\')
    parts = re.split(r'[\\/]', bundle)
    if not (bundle.startswith('/') or windows_absolute) or len(bundle) > 1024 or has_control(bundle) \
            or any(part in ('.', '..') for part in parts):
        return 'bad_bundle'
    engine = value['engine']
    if not 1 <= len(engine) <= 512 or has_control(engine) or '\\' in engine or engine.startswith('/') \
            or any(part in ('', '.', '..') for part in engine.split('/')):
        return 'bad_engine'
    if value['serve'] not in ('lines', 'frames'):
        return 'bad_serve'
    if value['team_id'] is not None and not TEAM_ID.fullmatch(value['team_id']):
        return 'bad_team_id'
    if not RFC3339_UTC.fullmatch(value['written_at']):
        return 'bad_time'
    return None


def launch(text, profile_id):
    """§10.3: the command line a valid record gives, or why it gives none. The executable is shown
    unresolved (bundle + '/' + engine); a client runs the real path §10.4 resolved."""
    value = load(text)
    if profile_id is not None and not PROFILE_ID.fullmatch(profile_id):
        return {'problem': 'bad_profile_id'}
    if profile_id is not None and not value['profile_arg']:
        return {'problem': 'profile_unsupported'}
    argv = [value['bundle'].rstrip('/') + '/' + value['engine'], 'serve']
    if profile_id is not None:
        argv += ['--profile', profile_id]
    return {'argv': argv, 'serve': value['serve'], 'signed': value['team_id'] is not None}


def installed(**changes):
    base = {
        'contract': 'nu9ve-installed/1',
        'app': 'nuun',
        'app_version': '0.40.0',
        'bundle': '/Users/qa/Applications/nuun.app',
        'engine': 'Contents/Resources/backend/nuun-engine',
        'serve': 'lines',
        'profile_arg': True,
        'team_id': 'AB12CD34EF',
        'written_at': '2026-11-28T18:00:00Z',
    }
    for key, value in changes.items():
        if value is None and key != 'team_id':
            base.pop(key)
        else:
            base[key] = value
    return json.dumps(base, ensure_ascii=False, separators=(',', ':'))


def windows_start_us(filetime):
    """§4: CreationTime (100 ns since 1601) to microseconds since 1970, truncated."""
    return (filetime - FILETIME_UNIX_EPOCH) // 10


def state(file_name, text, processes, stat=None):
    """§6: live, stale or invalid, against a process table {pid: {"user": …, "start_us": …}}."""
    if record_problem(file_name, text, stat):
        return 'invalid'
    record = load(text)
    process = processes.get(str(record['pid']))
    if process is None or process['user'] != 'self' or process['start_us'] != record['process_start_us']:
        return 'stale'
    return 'live'


def record(**changes):
    base = {
        'contract': 'nu9ve-registry/1',
        'app': 'nove',
        'app_version': '0.12.0',
        'pid': 4242,
        'process_start_us': 1795100645123456,
        'transport': {'kind': 'unix', 'path': '/Users/qa/Library/Application Support/nove-development/engine/runtime/ipc'},
        'engine': {'contract': 'nu9ve-engine/1', 'protocol': 'nove/1', 'engine': 'rust', 'version': '0.12.0'},
        'capabilities': ['data_catalog_v1', 'mcp_tools_v1'],
        'written_at': '2026-11-19T15:04:05Z',
    }
    for key, value in changes.items():
        if value is None:
            base.pop(key)
        else:
            base[key] = value
    return json.dumps(base, ensure_ascii=False, separators=(',', ':'))


def pipe_record():
    return json.dumps({
        'contract': 'nu9ve-registry/1', 'app': 'nuun', 'app_version': '1.4.0', 'pid': 9001,
        'process_start_us': 1795100700000001,
        'transport': {'kind': 'pipe', 'name': '\\\\.\\pipe\\nuun-6f1c2a9e0b7d4c3a'},
        'engine': {'contract': 'nu9ve-engine/1', 'protocol': 'nuun-media/1', 'engine': 'rust', 'version': '0.1.0'},
        'capabilities': ['data_catalog_v1'], 'written_at': '2026-11-19T15:05:00Z', 'library': 'personal',
    }, ensure_ascii=False, separators=(',', ':'))


def build():
    records = [
        ('unix socket', 'nove.json', record(), None, None),
        ('pipe, with an optional field the client ignores', 'nuun.json', pipe_record(), None, None),
        ('no capabilities is valid', 'nove.json', record(capabilities=[]), None, None),
        ('a field the client does not know is ignored', 'nove.json', record(future={'x': 1}), None, None),
        ('with the profile of its library', 'nove.json', record(profile_id='e64'), None, None),
        ('profile_id with upper case', 'nove.json', record(profile_id='E64'), None, 'bad_profile_id'),
        ('profile_id as a list', 'nove.json', record(profile_id=[]), None, 'bad_profile_id'),
        ('file name and app differ', 'clipper.json', record(), None, 'app_mismatch'),
        ('another major version', 'nove.json', record(contract='nu9ve-registry/2'), None, 'unknown_contract'),
        ('missing process_start_us', 'nove.json', record(process_start_us=None), None, 'missing_field'),
        ('pid as a string', 'nove.json', record(pid='4242'), None, 'wrong_type'),
        ('pid as a decimal', 'nove.json', record(pid=4242.0), None, 'wrong_type'),
        ('pid 0', 'nove.json', record(pid=0), None, 'bad_pid'),
        ('start beyond 2^53 - 1', 'nove.json', record(process_start_us=2 ** 53), None, 'bad_start'),
        ('upper-case app', 'Nove.json', record(app='Nove'), None, 'bad_app'),
        ('written_at with an offset', 'nove.json', record(written_at='2026-11-19T09:04:05-06:00'), None, 'bad_time'),
        ('engine without contract', 'nove.json', record(engine={'protocol': 'nove/1', 'engine': 'rust', 'version': '0.12.0'}), None, 'bad_engine'),
        ('capability without version suffix', 'nove.json', record(capabilities=['data_catalog']), None, 'bad_capability'),
        ('relative socket path', 'nove.json', record(transport={'kind': 'unix', 'path': 'runtime/ipc'}), None, 'bad_transport'),
        ('tcp is not a transport', 'nove.json', record(transport={'kind': 'tcp', 'port': 7777}), None, 'unknown_transport'),
        ('not an object', 'nove.json', '[]', None, 'not_object'),
        ('NaN is not JSON', 'nove.json', record().replace('4242', 'NaN'), None, 'not_json'),
        ('over 16 KiB', 'nove.json', record(padding='x' * MAX_BYTES), None, 'too_large'),
        ('group-readable file', 'nove.json', record(), {'kind': 'file', 'owner': 'self', 'mode': '0640'}, 'unsafe_permissions'),
        ('symbolic link', 'nove.json', record(), {'kind': 'symlink', 'owner': 'self', 'mode': '0600'}, 'unsafe_permissions'),
        ('owned by another user', 'nove.json', record(), {'kind': 'file', 'owner': 'other', 'mode': '0600'}, 'unsafe_permissions'),
        ('private file', 'nove.json', record(), {'kind': 'file', 'owner': 'self', 'mode': '0600'}, None),
    ]
    record_cases = []
    for name, file_name, text, stat, want in records:
        got = record_problem(file_name, text, stat)
        assert got == want, (name, got, want)
        case = {'name': name, 'file': file_name, 'text': text, 'problem': want}
        if stat is not None:
            case['stat'] = stat
        record_cases.append(case)

    live = {'4242': {'user': 'self', 'start_us': 1795100645123456}}
    liveness = [
        ('same pid, same start', live, 'live'),
        ('no such process', {}, 'stale'),
        ('pid reused: same pid, later start', {'4242': {'user': 'self', 'start_us': 1795200000000000}}, 'stale'),
        ('start differs by one microsecond', {'4242': {'user': 'self', 'start_us': 1795100645123457}}, 'stale'),
        ('pid of another user', {'4242': {'user': 'other', 'start_us': 1795100645123456}}, 'stale'),
    ]
    liveness_cases = []
    for name, processes, want in liveness:
        got = state('nove.json', record(), processes)
        assert got == want, (name, got, want)
        liveness_cases.append({'name': name, 'file': 'nove.json', 'text': record(), 'processes': processes, 'state': want})
    got = state('nove.json', record(pid=0), live)
    assert got == 'invalid'
    liveness_cases.append({'name': 'an invalid record is never live', 'file': 'nove.json', 'text': record(pid=0), 'processes': live, 'state': 'invalid'})

    starts = []
    for filetime in (FILETIME_UNIX_EPOCH, 133761542451234567, 133761542451234560 + 9):
        starts.append({'filetime': filetime, 'process_start_us': windows_start_us(filetime)})
    assert starts[0]['process_start_us'] == 0
    assert starts[1]['process_start_us'] == starts[2]['process_start_us']  # sub-microsecond is truncated

    folders = [
        ('macos', {'HOME': '/Users/ana'}, '/Users/ana/Library/Application Support/nu9ve/engines'),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, 'C:\\Users\\ana\\AppData\\Local\\nu9ve\\engines'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_ENGINES_DIR': '/tmp/qa/engines'}, '/tmp/qa/engines'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_ENGINES_DIR': 'qa/engines'}, None),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local', 'NU9VE_ENGINES_DIR': 'D:\\qa\\engines'}, 'D:\\qa\\engines'),
        ('windows', {}, None),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_AGENT_DIR': '/tmp/qa/agent'}, None),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_AGENT_DIR': 'qa/agent'}, None),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_AGENT_DIR': '/tmp/qa/agent', 'NU9VE_ENGINES_DIR': '/tmp/qa/engines'}, '/tmp/qa/engines'),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local', 'NU9VE_AGENT_DIR': 'D:\\qa\\agent'}, None),
    ]
    folder_cases = []
    for platform, env, want in folders:
        got = engines_dir(platform, env)
        assert got == want, (platform, env, got)
        folder_cases.append({'platform': platform, 'env': env, 'dir': want})

    names = [('nove.json', True), ('nuun.json', True), ('my-app2.json', True), ('.nove.json.3f2a.tmp', False),
             ('nove.json.tmp', False), ('Nove.json', False), ('2nove.json', False), ('nove', False)]
    name_cases = []
    for file_name, want in names:
        assert listed(file_name) == want, file_name
        name_cases.append({'file': file_name, 'listed': want})

    installed_records = [
        ('installed app with its team', 'nuun.json', installed(), None, None),
        ('ad hoc: no team', 'nuun.json', installed(team_id=None), None, None),
        ('frames on stdio, no profile argument', 'nove.json', installed(app='nove', serve='frames', profile_arg=False,
                                                                          bundle='/Applications/nove.app',
                                                                          engine='Contents/Helpers/nove-engine'), None, None),
        ('a field the client does not know is ignored', 'nuun.json', installed(future={'x': 1}), None, None),
        ('Windows package folder', 'nove.json', installed(app='nove', bundle='C:\\Program Files\\WindowsApps\\nove_1.0_x64',
                                                            engine='nove-engine.exe'), None, None),
        ('the registry record is not an installed record', 'nuun.json', record(app='nuun'), None, 'missing_field'),
        ('another major version', 'nuun.json', installed(contract='nu9ve-installed/2'), None, 'unknown_contract'),
        ('file name and app differ', 'clipper.json', installed(), None, 'app_mismatch'),
        ('profile_arg as a string', 'nuun.json', installed(profile_arg='true'), None, 'wrong_type'),
        ('team_id as a number', 'nuun.json', installed(team_id=12), None, 'wrong_type'),
        ('missing team_id', 'nuun.json', installed(team_id='drop').replace(',"team_id":"drop"', ''), None, 'missing_field'),
        ('empty version', 'nuun.json', installed(app_version=''), None, 'bad_version'),
        ('relative bundle', 'nuun.json', installed(bundle='Applications/nuun.app'), None, 'bad_bundle'),
        ('bundle with ..', 'nuun.json', installed(bundle='/Users/qa/Applications/../nuun.app'), None, 'bad_bundle'),
        ('absolute engine', 'nuun.json', installed(engine='/usr/bin/python3'), None, 'bad_engine'),
        ('engine that climbs out', 'nuun.json', installed(engine='../../../usr/bin/python3'), None, 'bad_engine'),
        ('engine with a backslash', 'nuun.json', installed(engine='Contents\\MacOS\\nuun'), None, 'bad_engine'),
        ('engine with an empty component', 'nuun.json', installed(engine='Contents//nuun-engine'), None, 'bad_engine'),
        ('engine with arguments is just a strange name, never split', 'nuun.json',
         installed(engine='Contents/Resources/backend/nuun-engine --evil'), None, None),
        ('serve is not a command', 'nuun.json', installed(serve='rpc-serve'), None, 'bad_serve'),
        ('a Windows publisher', 'nuun.json', installed(team_id='8wekyb3d8bbwe'), None, None),
        ('a Windows publisher with a letter it never has', 'nuun.json', installed(team_id='8wekyb3d8bblo'), None, 'bad_team_id'),
        ('team_id in lower case', 'nuun.json', installed(team_id='ab12cd34ef'), None, 'bad_team_id'),
        ('written_at with an offset', 'nuun.json', installed(written_at='2026-11-28T12:00:00-06:00'), None, 'bad_time'),
        ('over 16 KiB', 'nuun.json', installed(padding='x' * MAX_BYTES), None, 'too_large'),
        ('group-readable file', 'nuun.json', installed(), {'kind': 'file', 'owner': 'self', 'mode': '0644'}, 'unsafe_permissions'),
    ]
    installed_cases = []
    for name, file_name, text, stat, want in installed_records:
        got = installed_problem(file_name, text, stat)
        assert got == want, (name, got, want)
        case = {'name': name, 'file': file_name, 'text': text, 'problem': want}
        if stat is not None:
            case['stat'] = stat
        installed_cases.append(case)

    launches = [
        ('no profile', installed(), None),
        ('with a profile', installed(), 'e64'),
        ('ad hoc says unsigned', installed(team_id=None), None),
        ('frames', installed(serve='frames'), None),
        ('profile to an engine without --profile', installed(profile_arg=False), 'e64'),
        ('profile that could be an option', installed(), '--help'),
        ('the engine name is one argument, never split', installed(engine='Contents/Resources/backend/nuun-engine --evil'), None),
    ]
    launch_cases = []
    for name, text, profile_id in launches:
        assert installed_problem('nuun.json', text) is None, name
        launch_cases.append({'name': name, 'text': text, 'profile_id': profile_id, 'want': launch(text, profile_id)})

    document = {
        'contract': 'contracts/nu9ve-registry-v1.md',
        'regenerate': 'python3 -I scripts/registry-examples.py',
        'note': 'records: problem null means valid (§2, §3, §5); liveness: state against a process table (§4, §6); '
                'windows_start: §4 conversion; folders: §1; names: which files a client lists (§5); '
                'installed: §10.1 records, problem null means valid; launch: the command line of §10.3 for a valid '
                'record and a profile (null for none), with the executable unresolved.',
        'folders': folder_cases,
        'names': name_cases,
        'records': record_cases,
        'liveness': liveness_cases,
        'windows_start': starts,
        'installed': installed_cases,
        'launch': launch_cases,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/registry-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
