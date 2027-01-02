#!/usr/bin/env python3
"""Writes the `github` part of data/updates-examples-v1.json, the examples of contracts/nu9ve-updates-v1.md §1.1.

Each case is what GitHub answers: the list of releases, and the text of each manifest by «tag/name» (one that is not
there cannot be downloaded). The functions below are the reference of the contract; writing the file runs every example
through them, so an example that contradicts the contract is never written. The rest of the file is written by hand and
stays as it is.

    python3 -I scripts/updates-examples.py          rewrite that part
    python3 -I scripts/updates-examples.py --check  fail if it is not what this script writes
"""

import hashlib
import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'updates-examples-v1.json'
PRODUCT = 'demo'
MAX_MANIFESTS = 5
VERSION = re.compile(r'[0-9]{1,9}(\.[0-9]{1,9}){0,3}')
TAG = re.compile(r'[A-Za-z0-9][A-Za-z0-9._+-]*')
DAY = re.compile(r'[0-9]{4}-[0-9]{2}-[0-9]{2}')
DIGEST = re.compile(r'sha256:[0-9a-f]{64}')

MAC = {'platform': 'macos', 'arch': 'arm64', 'system': '15.2'}
PC = {'platform': 'windows', 'arch': 'x64', 'system': '10.0.26100'}


# --- The reference -------------------------------------------------------------------------------------------

def version(text):
    """§2: a comparable version, or None."""
    if not isinstance(text, str) or not VERSION.fullmatch(text):
        return None
    numbers = [int(part) for part in text.split('.')]
    return tuple(numbers + [0] * (4 - len(numbers)))


def candidates(reply, platform):
    """§1.1: the manifests of this system in the list, the greatest version first. None: not a list of releases."""
    if not isinstance(reply, list):
        return None
    found = []
    for release in reply:
        if not isinstance(release, dict) or release.get('draft') is not False or release.get('prerelease') is not False:
            continue
        tag, assets = release.get('tag_name'), release.get('assets')
        if not isinstance(tag, str) or not TAG.fullmatch(tag) or not isinstance(assets, list):
            continue
        ready = [a for a in assets if isinstance(a, dict) and isinstance(a.get('name'), str) and a.get('state') == 'uploaded']
        for asset in ready:
            start, end = PRODUCT + '-', '-%s.json' % platform
            name, digest = asset['name'], asset.get('digest')
            if not name.startswith(start) or not name.endswith(end) or len(name) <= len(start) + len(end):
                continue
            text = name[len(start):-len(end)]
            if version(text) is None or not isinstance(digest, str) or not DIGEST.fullmatch(digest):
                continue
            found.append({'version': text, 'path': tag + '/' + name, 'digest': digest, 'files': {a['name'] for a in ready}})
    return sorted(found, key=lambda one: version(one['version']), reverse=True)


def usable(text, candidate, machine):
    """The release its manifest describes, if it is that one and this machine can use it."""
    if 'sha256:' + hashlib.sha256(text.encode()).hexdigest() != candidate['digest']:
        return None
    try:
        shown = json.loads(text)
    except ValueError:
        return None
    if not isinstance(shown, dict) or shown.get('product') != PRODUCT or shown.get('platform') != machine['platform']:
        return None
    if candidate['version'] not in (shown.get('version'), shown.get('build')) or shown.get('file') not in candidate['files']:
        return None
    if not isinstance(shown.get('build_date'), str) or not DAY.fullmatch(shown['build_date']):
        return None
    if shown.get('arch') not in (None, 'universal', machine['arch']):
        return None
    minimum = shown.get('minimum_system')
    if minimum is not None and (version(minimum) is None or version(minimum) > version(machine['system'])):
        return None
    return {'version': candidate['version'], 'build_date': shown['build_date']}


def newest(reply, manifests, machine):
    """(readable, the release or None, the manifests asked for, in order)."""
    found, asked = candidates(reply, machine['platform']), []
    if found is None:
        return False, None, asked
    for candidate in found[:MAX_MANIFESTS]:
        asked.append(candidate['path'])
        if candidate['path'] not in manifests:
            return False, None, asked
        release = usable(manifests[candidate['path']], candidate, machine)
        if release:
            return True, release, asked
    return True, None, asked


# --- The examples --------------------------------------------------------------------------------------------

def asset(name, digest='sha256:' + 'a' * 64, state='uploaded'):
    return {'name': name, 'state': state, 'digest': digest}


def release(v, platform='macos', day='2027-01-10', name=None, tag=None, draft=False, prerelease=False, digest=None,
            file_state='uploaded', manifest_state='uploaded', **fields):
    """A release with one system, and the text of its manifest: (release, {path: text})."""
    windows = platform == 'windows'
    file = 'DemoSetup-%s-windows-x64.exe' % v if windows else 'demo-%s.dmg' % v
    shown = {'manifest': 1, 'product': PRODUCT, 'version': '.'.join(v.split('.')[:3]), 'build': v if windows else '42',
             'build_date': day, 'platform': platform, 'arch': 'x64' if windows else 'arm64',
             'minimum_system': '10.0.22000.0' if windows else '14.0', 'file': file}
    shown.update(fields)
    text = json.dumps(shown, indent=2) + '\n'
    tag, name = tag or 'v' + v, name or 'demo-%s-%s.json' % (v, platform)
    own = 'sha256:' + hashlib.sha256(text.encode()).hexdigest()
    return ({'tag_name': tag, 'draft': draft, 'prerelease': prerelease, 'assets': [
        asset(name, own if digest is None else digest or None, manifest_state), asset(file, state=file_state),
        asset(file + '.sha256')]}, {tag + '/' + name: text})


def case(name, machine, *releases, without=(), reply=None):
    manifests = {path: text for _, texts in releases for path, text in texts.items() if path not in without}
    reply = [one for one, _ in releases] if reply is None else reply
    readable, found, asked = newest(reply, manifests, machine)
    return {'name': name, 'machine': machine, 'reply': reply, 'manifests': manifests, 'asked': asked, 'readable': readable,
            'newest': found and found['version'], 'build_date': found and found['build_date']}


def both():
    """One release with the two systems."""
    (mac, one), (pc, two) = release('1.2.0'), release('1.2.0', 'windows', build='1.2.0.7')
    return dict(mac, assets=mac['assets'] + pc['assets']), {**one, **two}


def build():
    mixed = (release('0.7.0.16', 'windows'), release('0.5.5', day='2027-01-09'), release('0.7.0.14', 'windows'))
    cases = [
        (case('one release per system, on a Mac', MAC, *mixed), '0.5.5'),
        (case('one release per system, on Windows', PC, *mixed), '0.7.0.16'),
        (case('the fourth number of Windows counts, in any order', PC, release('0.7.0.9', 'windows'),
              release('0.7.0.13', 'windows'), release('0.7.0.10', 'windows')), '0.7.0.13'),
        (case('the two systems in one release, on a Mac', MAC, both()), '1.2.0'),
        (case('the two systems in one release, on Windows', PC, both()), '1.2.0'),
        (case('any tag', MAC, release('1.2.0', tag='mac-1.2.0'), release('1.1.0')), '1.2.0'),
        (case('drafts and prereleases do not count', MAC, release('1.5.0', draft=True), release('1.4.0', prerelease=True),
              release('1.2.0')), '1.2.0'),
        (case('a preliminary version in the name does not count', MAC, release('1.3.0-beta'), release('1.2.0')), '1.2.0'),
        (case('only the other system', MAC, release('1.2.0.1', 'windows')), None),
        (case('a system this machine does not have', MAC, release('2.0.0', minimum_system='16.0'),
              release('1.2.0', minimum_system='15.2')), '1.2.0'),
        (case('another arch, then universal', MAC, release('2.0.0', arch='x64'), release('1.2.0', arch='universal')), '1.2.0'),
        (case('null arch and minimum_system', MAC, release('1.2.0', arch=None, minimum_system=None)), '1.2.0'),
        (case('a manifest that is not the one the list says', MAC, release('1.3.0', digest='sha256:' + 'b' * 64),
              release('1.2.0')), '1.2.0'),
        (case('a manifest without digest is not asked for', MAC, release('1.3.0', digest=''), release('1.2.0')), '1.2.0'),
        (case('a manifest of another product', MAC, release('1.4.0', product='otra'),
              release('1.3.0', name='demo-pro-1.3.0-macos.json'), release('1.2.0')), '1.2.0'),
        (case('a manifest of another version', MAC, release('1.3.0', version='1.2.9'), release('1.2.0')), '1.2.0'),
        (case('a manifest without a good date', MAC, release('1.3.0', day='hoy'), release('1.2.0')), '1.2.0'),
        (case('a file that is not in the release', MAC, release('1.4.0', file='other.dmg'),
              release('1.3.0', file_state='starter'), release('1.2.0')), '1.2.0'),
        (case('a manifest still uploading', MAC, release('1.3.0', manifest_state='starter'), release('1.2.0')), '1.2.0'),
        (case('at most five manifests', MAC, *[release('2.%d.0' % n, minimum_system='16.0') for n in range(5)],
              release('1.2.0')), None),
        (case('a manifest that cannot be downloaded', MAC, release('1.3.0'), release('1.2.0'),
              without=['v1.3.0/demo-1.3.0-macos.json']), False),
        (case('no releases', MAC), None),
        (case('the request limit', MAC, reply={'message': 'API rate limit exceeded', 'documentation_url': 'https://docs.github.com'}), False),
    ]
    odd = release('1.3.0', tag='v1.3.0/../x')
    good = release('1.2.0')
    cases.append((case('rows that cannot be read are skipped', MAC, good, reply=[
        3, {}, {'tag_name': 'v9.0.0', 'draft': False, 'prerelease': False}, odd[0],
        {'tag_name': 'v9.0.0', 'draft': False, 'prerelease': False, 'assets': [3, {}, {'name': 7}, {'name': 'demo-macos.json',
         'state': 'uploaded', 'digest': 'sha256:' + 'a' * 64}]}, good[0]]), '1.2.0'))
    for made, expected in cases:
        said = made['newest'] if made['readable'] else False
        assert said == expected, '%s: %r, not %r' % (made['name'], said, expected)
    return [made for made, _ in cases]


def main():
    held = json.loads(OUT.read_text(encoding='utf-8'))
    text = json.dumps({**held, 'github': build()}, indent=1, ensure_ascii=False) + '\n'
    if '--check' in sys.argv[1:]:
        if OUT.read_text(encoding='utf-8') != text:
            print('%s is not what scripts/updates-examples.py writes' % OUT.name, file=sys.stderr)
            return 1
        return 0
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
