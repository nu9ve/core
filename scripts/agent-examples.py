#!/usr/bin/env python3
"""Writes data/agent-examples-v1.json, the examples of contracts/nu9ve-agent-v1.md.

A reference of the contract (agent.json, version order, what an installer does, what an app sees); writing the
file runs every example through it, so an example that contradicts the contract is never written.

    python3 -I scripts/agent-examples.py          rewrite the file
    python3 -I scripts/agent-examples.py --check  fail if the file is not what this script writes
"""

import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'agent-examples-v1.json'
VERSION = re.compile(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
DOC = re.compile(r'[a-z][a-z0-9.-]{0,63}/[0-9]{1,6}')
DOC_EVERY = 60


def load(text):
    def reject(constant):
        raise ValueError(constant)
    return json.loads(text, parse_constant=reject)


def agent_problem(text):
    """§2: None when agent.json is valid, otherwise why not."""
    if len(text.encode('utf-8')) > 4096:
        return 'too_large'
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    for field in ('contract', 'version', 'build', 'installed_at', 'installed_by', 'binary'):
        if field not in value:
            return 'missing_field'
        if not isinstance(value[field], str):
            return 'wrong_type'
    if value['contract'] != 'nu9ve-agent/1':
        return 'unknown_contract'
    if not VERSION.fullmatch(value['version']):
        return 'bad_version'
    if value['build'] not in ('public', 'cloud'):
        return 'bad_build'
    if not RFC3339_UTC.fullmatch(value['installed_at']):
        return 'bad_time'
    if value['installed_by'] != 'installer' and not APP.fullmatch(value['installed_by']):
        return 'bad_installed_by'
    if value['binary'] not in ('nu9ve', 'nu9ve.exe'):
        return 'bad_binary'
    return None


def version_key(version):
    return tuple(int(part) for part in VERSION.fullmatch(version).groups())


def action(bundled, installed):
    """§3: what an installer carrying `bundled` (version, build) does over `installed` (or None)."""
    if installed is None:
        return 'install'
    (v, build), (i, build_i) = bundled, installed
    if build == 'public' and build_i == 'cloud':
        return 'keep'
    if version_key(v) > version_key(i):
        return 'offer_update'
    if version_key(v) == version_key(i) and build == 'cloud' and build_i == 'public':
        return 'offer_update'
    return 'keep'


def app_state(agent_json, registry_live, bundled):
    """§5: absent, installed, running or outdated. bundled: what the app carries, or None."""
    if agent_json is None or agent_problem(agent_json):
        return 'absent'
    value = load(agent_json)
    if bundled is not None and action(bundled, (value['version'], value['build'])) == 'offer_update':
        return 'outdated'
    return 'running' if registry_live else 'installed'


SUITE_TEAMS = ('CL6T53DD56',)


def auto(qa, installed, bundled, location, app_team, agent_team):
    """§3.1: what `install --auto` does. location: where the outermost .app that carries the binary is
    (`applications`, `user_applications`, `elsewhere`), or None outside an app. app_team, agent_team: the Team ID
    of a valid signature, or None (ad hoc, unsigned or invalid). With no agent, conditions 4 to 7 come before 2 (§3.2)."""
    if qa:
        return 'qa'
    if installed is not None and action(bundled, installed) != 'offer_update':
        return 'keep'
    if location is None:
        return 'not_in_app'
    if location not in ('applications', 'user_applications'):
        return 'app_elsewhere'
    if app_team is None:
        return 'unsigned'
    if app_team not in SUITE_TEAMS:
        return 'team_not_suite'
    if agent_team != app_team:
        return 'team_mismatch'
    return 'ask_install' if installed is None else 'update'


# CN=nu9ve.xyz, the certificate of what is downloaded; g49r0g1yd47fa is the one for development and is not one.
SUITE_PUBLISHERS = ('8b124fd5admty',)


def auto_windows(qa, installed, bundled, packaged, publisher):
    """§3.1 on Windows. packaged: whether the binary is in an installed package; publisher: who signed that package,
    or None when it was registered without a signature."""
    if qa:
        return 'qa'
    if installed is not None and action(bundled, installed) != 'offer_update':
        return 'keep'
    if not packaged:
        return 'not_in_app'
    if publisher is None:
        return 'unsigned'
    if publisher not in SUITE_PUBLISHERS:
        return 'team_not_suite'
    return 'ask_install' if installed is None else 'update'


def agent_dir(platform, env):
    """§1: the agent folder, or None."""
    override = env.get('NU9VE_AGENT_DIR')
    if override is not None:
        absolute = re.match(r'[A-Za-z]:\\', override) if platform == 'windows' else override.startswith('/')
        return override if absolute else None
    if platform == 'macos' and env.get('HOME', '').startswith('/'):
        return env['HOME'].rstrip('/') + '/Library/Application Support/nu9ve/agent'
    if platform == 'windows' and env.get('LOCALAPPDATA'):
        return env['LOCALAPPDATA'].rstrip('\\') + '\\nu9ve\\agent'
    return None


def is_doc(doc):
    """§5.4: a document's name, <name>/<version>."""
    return DOC.fullmatch(doc) is not None


def turn(last_sent, now):
    """§5.4: when a document may go out, in seconds: None (now) or the instant it waits for."""
    if last_sent is not None and now < last_sent + DOC_EVERY:
        return last_sent + DOC_EVERY
    return None


def build():
    def agent(**changes):
        value = {'contract': 'nu9ve-agent/1', 'version': '0.3.0', 'build': 'public', 'installed_at': '2026-11-22T22:00:00Z',
                 'installed_by': 'nuun', 'binary': 'nu9ve'}
        for key, val in changes.items():
            if val is None:
                value.pop(key, None)
            else:
                value[key] = val
        return json.dumps(value, separators=(',', ':'))

    files = [
        ('installed by nüün', agent(), None),
        ('installed by its own installer, cloud build, Windows', agent(installed_by='installer', build='cloud', binary='nu9ve.exe'), None),
        ('unknown fields are ignored', agent(channel='beta'), None),
        ('version with a leading zero', agent(version='0.03.0'), 'bad_version'),
        ('version with two parts', agent(version='0.3'), 'bad_version'),
        ('unknown build', agent(build='debug'), 'bad_build'),
        ('installed_by with upper case', agent(installed_by='Nuun'), 'bad_installed_by'),
        ('binary from elsewhere', agent(binary='/usr/local/bin/nu9ve'), 'bad_binary'),
        ('missing build', agent(build=None), 'missing_field'),
        ('other contract', agent(contract='nu9ve-agent/2'), 'unknown_contract'),
        ('not JSON', '{', 'not_json'),
    ]
    file_cases = []
    for name, text, want in files:
        got = agent_problem(text)
        assert got == want, (name, got)
        file_cases.append({'name': name, 'text': text, 'problem': want})

    order = ['0.2.9', '0.3.0', '0.3.1', '0.10.0', '1.0.0']
    assert sorted(order, key=version_key) == order   # 0.10.0 is newer than 0.3.1: numbers, not text

    actions = [
        ('nothing installed', ('0.3.0', 'public'), None, 'install'),
        ('newer public over public', ('0.4.0', 'public'), ('0.3.0', 'public'), 'offer_update'),
        ('0.10.0 over 0.9.0', ('0.10.0', 'public'), ('0.9.0', 'public'), 'offer_update'),
        ('same version and build', ('0.3.0', 'public'), ('0.3.0', 'public'), 'keep'),
        ('older: never downgrade', ('0.2.0', 'public'), ('0.3.0', 'public'), 'keep'),
        ('cloud over public of the same version', ('0.3.0', 'cloud'), ('0.3.0', 'public'), 'offer_update'),
        ('newer cloud over public', ('0.4.0', 'cloud'), ('0.3.0', 'public'), 'offer_update'),
        ('newer public over cloud: cloud updates itself', ('0.9.0', 'public'), ('0.3.0', 'cloud'), 'keep'),
        ('older cloud over public', ('0.2.0', 'cloud'), ('0.3.0', 'public'), 'keep'),
    ]
    action_cases = []
    for name, bundled, installed, want in actions:
        got = action(bundled, installed)
        assert got == want, (name, got)
        action_cases.append({'name': name, 'bundled': list(bundled), 'installed': list(installed) if installed else None, 'action': want})

    states = [
        ('no agent.json', None, False, ('0.3.0', 'public'), 'absent'),
        ('invalid agent.json', agent(build='debug'), True, ('0.3.0', 'public'), 'absent'),
        ('installed, not running', agent(), False, ('0.3.0', 'public'), 'installed'),
        ('running', agent(), True, ('0.3.0', 'public'), 'running'),
        ('running, the app carries a newer one', agent(), True, ('0.4.0', 'public'), 'outdated'),
        ('running, the app carries an older one', agent(), True, ('0.2.0', 'public'), 'running'),
        ('an app that carries no agent', agent(), True, None, 'running'),
    ]
    state_cases = []
    for name, text, live, bundled, want in states:
        got = app_state(text, live, bundled)
        assert got == want, (name, got)
        state_cases.append({'name': name, 'agent_json': text, 'registry_live': live, 'bundled': list(bundled) if bundled else None, 'state': want})

    team = SUITE_TEAMS[0]
    newer, same, old = ('0.3.2', 'public'), ('0.3.1', 'public'), ('0.3.1', 'public')
    autos = [
        ('signed app in ~/Applications carries a newer agent', False, old, newer, 'user_applications', team, team, 'update'),
        ('signed app in /Applications', False, old, newer, 'applications', team, team, 'update'),
        ('ad hoc agent installed, signed app carries a newer one', False, ('0.2.2', 'public'), newer, 'user_applications', team, team, 'update'),
        ('QA never updates by itself', True, old, newer, 'user_applications', team, team, 'qa'),
        ('no agent: installing is the person\'s choice', False, None, newer, 'user_applications', team, team, 'ask_install'),
        ('same version', False, same, same, 'user_applications', team, team, 'keep'),
        ('never downgrade', False, ('0.4.0', 'public'), newer, 'user_applications', team, team, 'keep'),
        ('never public over cloud', False, ('0.3.0', 'cloud'), newer, 'user_applications', team, team, 'keep'),
        ('a binary outside any app', False, old, newer, None, team, team, 'not_in_app'),
        ('a development build in its checkout', False, old, newer, 'elsewhere', team, team, 'app_elsewhere'),
        ('an ad hoc app', False, old, newer, 'user_applications', None, None, 'unsigned'),
        ('an app of another team', False, old, newer, 'applications', 'ABCDE12345', 'ABCDE12345', 'team_not_suite'),
        ('the agent signed by another team', False, old, newer, 'user_applications', team, 'ABCDE12345', 'team_mismatch'),
        ('the agent ad hoc inside a signed app', False, old, newer, 'user_applications', team, None, 'team_mismatch'),
        ('up to date: keep wherever the app is', False, same, same, 'elsewhere', None, None, 'keep'),
        ('no agent, app in /Applications', False, None, newer, 'applications', team, team, 'ask_install'),
        ('no agent, QA', True, None, newer, 'user_applications', team, team, 'qa'),
        ('no agent, a binary outside any app', False, None, newer, None, team, team, 'not_in_app'),
        ('no agent, a development build or a mounted disk image', False, None, newer, 'elsewhere', team, team, 'app_elsewhere'),
        ('no agent, an ad hoc app', False, None, newer, 'user_applications', None, None, 'unsigned'),
        ('no agent, an app of another team', False, None, newer, 'applications', 'ABCDE12345', 'ABCDE12345', 'team_not_suite'),
        ('no agent, the agent signed by another team', False, None, newer, 'user_applications', team, 'ABCDE12345', 'team_mismatch'),
    ]
    auto_cases = []
    for name, qa, installed, bundled, location, app_team, agent_team, want in autos:
        got = auto(qa, installed, bundled, location, app_team, agent_team)
        assert got == want, (name, got)
        auto_cases.append({'name': name, 'qa': qa, 'installed': list(installed) if installed else None,
                           'bundled': list(bundled), 'location': location, 'app_team': app_team,
                           'agent_team': agent_team, 'auto': want})

    folders = [
        ('macos', {'HOME': '/Users/ana'}, '/Users/ana/Library/Application Support/nu9ve/agent'),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, 'C:\\Users\\ana\\AppData\\Local\\nu9ve\\agent'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_AGENT_DIR': '/tmp/qa/agent'}, '/tmp/qa/agent'),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_AGENT_DIR': 'qa/agent'}, None),
    ]
    folder_cases = []
    for platform, env, want in folders:
        got = agent_dir(platform, env)
        assert got == want, (platform, env, got)
        folder_cases.append({'platform': platform, 'env': env, 'dir': want})

    docs = []
    for doc, valid in [('nu9ve-projects-snapshot/1', True), ('example-doc/12', True), ('a.b-c/123456', True),
                       ('x/0', True), ('a' * 64 + '/1', True), ('a' * 65 + '/1', False),
                       ('Example/1', False), ('9doc/1', False), ('doc', False), ('doc/', False),
                       ('doc/1234567', False), ('doc/1/2', False), ('doc/v1', False), ('../doc/1', False),
                       ('doc_x/1', False), ('', False)]:
        assert is_doc(doc) == valid, doc
        docs.append({'doc': doc, 'valid': valid})
    turns = []
    for name, last_sent, now, wait_until in [
            ('never published: now', None, 0, None),
            ('published 10 s ago: waits until its minute ends', 0, 10, 60),
            ('published 59 s ago: waits one second', 0, 59, 60),
            ('published a minute ago: now', 0, 60, None),
            ('published long ago: now', 0, 86400, None)]:
        assert turn(last_sent, now) == wait_until, name
        turns.append({'name': name, 'last_sent': last_sent, 'now': now, 'wait_until': wait_until})

    suite, dev, other = '8b124fd5admty', 'g49r0g1yd47fa', '8wekyb3d8bbwe'
    old, new = ('0.16.0', 'public'), ('0.25.0', 'public')
    windows_cases = []
    for name, qa, installed, bundled, packaged, publisher, result in [
            ('an app of the suite brings a newer one', False, old, new, True, suite, 'update'),
            ('no agent: it is offered', False, None, new, True, suite, 'ask_install'),
            ('the same version', False, new, new, True, suite, 'keep'),
            ('an older one never replaces a newer one', False, new, old, True, suite, 'keep'),
            ('public never replaces cloud', False, ('0.16.0', 'cloud'), new, True, suite, 'keep'),
            ('cloud over public', False, old, ('0.25.0', 'cloud'), True, suite, 'update'),
            ('a QA folder', True, old, new, True, suite, 'qa'),
            ('a build outside a package', False, old, new, False, None, 'not_in_app'),
            ('a package registered by a developer', False, old, new, True, None, 'unsigned'),
            ('signed for development', False, old, new, True, dev, 'team_not_suite'),
            ('signed by another publisher', False, None, new, True, other, 'team_not_suite')]:
        assert auto_windows(qa, installed, bundled, packaged, publisher) == result, name
        windows_cases.append({'name': name, 'qa': qa, 'installed': installed, 'bundled': bundled, 'packaged': packaged,
                              'publisher': publisher, 'auto': result})

    document = {
        'contract': 'contracts/nu9ve-agent-v1.md',
        'regenerate': 'python3 -I scripts/agent-examples.py',
        'note': 'folders: §1; files: agent.json, problem null means valid (§2); version_order: oldest first (§3); '
                'actions: what an installer carrying bundled does over installed (§3); auto: what install --auto does (§3.1), '
                'with suite_teams, and on Windows, with suite_publishers; states: what an app sees (§5); cloud_publish: document names and when a document goes out '
                '(§5.4), in seconds.',
        'folders': folder_cases,
        'files': file_cases,
        'version_order': order,
        'actions': action_cases,
        'suite_teams': list(SUITE_TEAMS),
        'auto': auto_cases,
        'suite_publishers': list(SUITE_PUBLISHERS),
        'auto_windows': windows_cases,
        'states': state_cases,
        'cloud_publish': {'every_seconds': DOC_EVERY, 'docs': docs, 'turns': turns},
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/agent-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
