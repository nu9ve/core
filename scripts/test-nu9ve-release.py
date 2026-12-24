#!/usr/bin/env python3
"""Tests of scripts/nu9ve_release.py: the manifest of a Windows package, and uploading, checking and publishing against
a GitHub that lives in memory and answers like `gh`. Nothing touches the network, git or the keychain.

    python3 -I scripts/test-nu9ve-release.py
"""

import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import nu9ve_release as release  # noqa: E402
import nu9ve_sign as sign  # noqa: E402

COMMIT = 'a1b2c3d' + '0' * 33
OTHER = 'f' * 40
failures = []


def check(name, got, want):
    if got != want:
        failures.append('%s: got %r, want %r' % (name, got, want))


def refused(name, words, call, *args, **options):
    """The call fails with a ReleaseError that says `words`."""
    try:
        call(*args, **options)
        failures.append('accepted: ' + name)
    except release.ReleaseError as error:
        if words not in str(error):
            failures.append('%s: %r does not say %r' % (name, str(error), words))


class FakeGitHub:
    """`gh` with one repo: its commits, tags and releases. It is the `run` of the script."""

    def __init__(self, visibility='PUBLIC', session=True):
        self.visibility, self.session = visibility, session
        self.commits, self.tags, self.releases = {COMMIT, OTHER}, {}, {}
        self.calls, self.gatekeeper = [], 0

    def answer(self, code=0, out='', err=''):
        return subprocess.CompletedProcess([], code, stdout=out, stderr=err)

    def __call__(self, command, **options):
        self.calls.append(command)
        if command[0] != 'gh':
            return self.answer(self.gatekeeper, err='rejected' if self.gatekeeper else '')
        area, verb, rest = command[1], command[2], list(command[3:])
        if area == 'auth':
            return self.answer(0 if self.session else 1)
        if area == 'api':
            name = verb.rsplit('/', 1)[1]
            found = name if name in self.commits else self.tags.get(name)
            return self.answer(0, found + '\n') if found else self.answer(1, err='gh: No commit found (HTTP 422)')
        if area == 'repo':
            return self.answer(0, json.dumps({'visibility': self.visibility}))
        tag, value = rest[0], lambda flag: rest[rest.index(flag) + 1] if flag in rest else None
        if verb == 'create':
            notes = Path(value('--notes-file')).read_text() if value('--notes-file') else value('--notes')
            self.releases[tag] = {'draft': '--draft' in rest, 'target': value('--target'), 'body': notes, 'assets': {},
                                  'prerelease': False}
            return self.answer()
        if tag not in self.releases:
            return self.answer(1, err='release not found')
        held = self.releases[tag]
        if verb == 'view':
            return self.answer(0, json.dumps({
                'isDraft': held['draft'], 'isPrerelease': held['prerelease'], 'body': held['body'],
                # What GitHub answers once a release is public: the branch, not the commit.
                'targetCommitish': held['target'] if held['draft'] else 'main', 'url': 'https://github.test/' + tag,
                'assets': [{'name': name, 'digest': 'sha256:' + hashlib.sha256(data).hexdigest()}
                           for name, data in held['assets'].items()]}))
        if verb == 'upload':
            path = Path(rest[1])
            if path.name in held['assets'] and '--clobber' not in rest:
                return self.answer(1, err='asset under the same name already exists')
            held['assets'][path.name] = path.read_bytes()
        elif verb == 'download':
            for name, data in held['assets'].items():
                (Path(value('--dir')) / name).write_bytes(data)
        elif verb == 'edit':
            if value('--notes-file'):
                held['body'] = Path(value('--notes-file')).read_text()
            if '--draft=false' in rest:
                held['draft'] = False
                self.tags[tag] = held['target']
        return self.answer()

    def verbs(self):
        return [command[2] for command in self.calls if command[:2] == ('gh', 'release')]


def make(root, system, version='1.2.0', data=b'packed', **changes):
    """A file, its .sha256 and its manifest in a folder of its own. Returns the manifest's path."""
    folder = Path(tempfile.mkdtemp(dir=str(root)))
    name = 'QA-%s%s' % (version, '.dmg' if system == 'macos' else '-windows-x64.zip')
    (folder / name).write_bytes(data)
    digest = hashlib.sha256(data).hexdigest()
    (folder / (name + '.sha256')).write_text('%s  %s\n' % (digest, name))
    shown = {'manifest': 1, 'product': 'qa', 'version': version, 'build': '1', 'bundle_id': 'xyz.nu9ve.qa',
             'build_date': '2026-12-14', 'built_at': '2026-12-14T09:30:00Z', 'build_id': 'a1b2c3d',
             'platform': system, 'arch': 'arm64' if system == 'macos' else 'x64', 'minimum_system': '15.0',
             'file': name, 'size': len(data), 'sha256': digest, 'signature': 'public',
             'notarized': system == 'macos'}
    shown.update(changes)
    path = folder / ('qa-%s-%s.json' % (version, system))
    path.write_text(json.dumps(shown))
    return path


def package(root, version='1.2.0.7'):
    path = Path(root) / 'QA.msix'
    with zipfile.ZipFile(path, 'w') as archive:
        archive.writestr('AppxManifest.xml', '''<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">
  <Identity Name="xyz.nu9ve.qa" Publisher="CN=x" Version="%s" ProcessorArchitecture="x64"/>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.22000.0" MaxVersionTested="10.0.26100.0"/></Dependencies>
</Package>''' % version)
    return path


def windows_cases(root):
    folder = Path(root) / 'windows'
    folder.mkdir()
    facts = release.msix_facts(package(folder))
    check('the release version leaves the packing revision out', (facts['version'], facts['build']), ('1.2.0', '1.2.0.7'))
    refused('a package of three numbers', 'four numbers', release.msix_facts, package(folder, '1.2.0'))
    artifact = folder / 'QA-1.2.0-windows-x64.zip'
    artifact.write_bytes(b'zip')
    refused('a file that is not a package', 'not a readable package', release.msix_facts, artifact)
    described = release.describe_windows(artifact, 'qa', 'development', facts, '2026-12-14T23:30:00Z', COMMIT)
    digest = hashlib.sha256(b'zip').hexdigest()
    shown = release.read_manifest(described)
    check('windows manifest', shown, {
        'manifest': 1, 'product': 'qa', 'version': '1.2.0', 'build': '1.2.0.7', 'bundle_id': 'xyz.nu9ve.qa',
        'build_date': '2026-12-14', 'built_at': '2026-12-14T23:30:00Z', 'build_id': COMMIT, 'platform': 'windows',
        'arch': 'x64', 'minimum_system': '10.0.22000.0', 'file': artifact.name, 'size': 3, 'sha256': digest,
        'signature': 'development', 'notarized': False})
    check('sha256 with LF on any system', Path(str(artifact) + '.sha256').read_bytes(),
          ('%s  %s\n' % (digest, artifact.name)).encode())
    release.check_files(folder, shown)
    refused('a date that does not exist', 'ISO 8601', release.describe_windows, artifact, 'qa', 'public', facts, '2026-02-30')

    # A Mac's manifest has the same fields, and this script reads it.
    mac = Path(root) / 'QA-1.2.0.dmg'
    mac.write_bytes(b'dmg')
    ours = sign.manifest('qa', {'version': '1.2.0', 'build': '1', 'bundle_id': 'x', 'build_date': '2026-12-14',
                                'built_at': '2026-12-14', 'build_id': None, 'arch': 'arm64', 'minimum_system': '15.0'},
                         mac, 'a' * 64)
    check('both platforms describe the same fields', sorted(ours), sorted(shown))
    path = sign.release_paths(root, 'QA.app', 'qa', '1.2.0', 'dmg')[2]
    path.write_text(json.dumps(ours))
    check('a Mac manifest is read', release.read_manifest(path)['platform'], 'macos')


def manifest_cases(root):
    for name, words, changes in (('an unknown platform', 'should be named', {'platform': 'windows'}),
                                 ('no signature', 'signature must be', {'signature': None}),
                                 ('a path as file', 'file is missing', {'file': '../x.dmg'}),
                                 ('a size as text', 'size is missing', {'size': '6'}),
                                 ('a later manifest', 'not a manifest', {'manifest': 2})):
        refused(name, words, release.read_manifest, make(root, 'macos', **changes))


def upload_cases(root, notes):
    fake = FakeGitHub()
    github = release.GitHub('owner/qa', fake)
    mac, windows = make(root, 'macos'), make(root, 'windows', data=b'zip')
    url, warnings = release.upload(github, [mac], COMMIT, notes_file=notes)
    held = fake.releases['v1.2.0']
    check('a draft at the exact commit', (held['draft'], held['target'], url, warnings),
          (True, COMMIT, 'https://github.test/v1.2.0', []))
    check('the manifest goes last', list(held['assets']), ['QA-1.2.0.dmg', 'QA-1.2.0.dmg.sha256', 'qa-1.2.0-macos.json'])
    release.upload(github, [windows], COMMIT)
    check('the other machine joins the same draft', (len(held['assets']), fake.verbs().count('create'), held['body']),
          (6, 1, 'What is new'))
    before = len(fake.verbs())
    release.upload(github, [mac, windows], COMMIT)
    check('the same files again change nothing', fake.verbs()[before:], ['view'])

    changed = make(root, 'macos', data=b'another')
    refused('another file of the same name', '--replace', release.upload, github, [changed], COMMIT)
    check('nothing was replaced', held['assets']['QA-1.2.0.dmg'], b'packed')
    release.upload(github, [changed], COMMIT, replace=True)
    check('--replace overwrites', held['assets']['QA-1.2.0.dmg'], b'another')

    refused('a build of another commit', 'was built from', release.upload, github, [mac], OTHER)
    refused('a dirty build', 'clean commit', release.upload, github, [make(root, 'macos', build_id='a1b2c3d-dirty')], COMMIT)
    refused('the draft of another commit', 'same commit', release.upload, github,
            [make(root, 'macos', build_id=None)], OTHER)
    refused('a commit that was not pushed', 'push it first', release.upload, github,
            [make(root, 'macos', build_id=None)], 'e' * 40)
    refused('two versions at once', 'one version', release.upload, github, [mac, make(root, 'windows', '1.3.0')], COMMIT)
    refused('the same platform twice', 'same platform', release.upload, github, [mac, changed], COMMIT)
    broken = make(root, 'macos')
    (broken.parent / 'QA-1.2.0.dmg').write_bytes(b'pocked')
    refused('a file that changed', 'not the file', release.upload, github, [broken], COMMIT)
    (broken.parent / 'QA-1.2.0.dmg').unlink()
    refused('a missing file', 'is missing', release.upload, github, [broken], COMMIT)

    tagged = FakeGitHub()
    tagged.tags['v1.2.0'] = OTHER
    refused('a tag of another commit', 'already names', release.upload, release.GitHub('owner/qa', tagged), [mac], COMMIT)
    check('nothing was created', tagged.releases, {})
    refused('no session', 'gh auth login', release.upload, release.GitHub('owner/qa', FakeGitHub(session=False)), [mac], COMMIT)
    refused('a repo that is not owner/name', 'owner/name', release.GitHub, 'qa')
    _, warnings = release.upload(release.GitHub('owner/qa', FakeGitHub()), [make(root, 'macos', build_id=None)], COMMIT)
    check('a build without a commit is said', 'no build_id' in warnings[0], True)


def drafted(root, notes, *manifests, **options):
    fake = FakeGitHub(**options)
    github = release.GitHub('owner/qa', fake)
    release.upload(github, manifests, COMMIT, notes_file=notes)
    return fake, github


def publish_cases(root, notes):
    both = ['macos', 'windows']
    fake, github = drafted(root, notes, make(root, 'macos'), make(root, 'windows'))
    _, manifests, _, reasons = release.check(github, '1.2.0', both, 'darwin', fake)
    check('check changes nothing', (len(manifests), reasons, fake.releases['v1.2.0']['draft']), (2, [], True))
    check('Gatekeeper sees the downloaded dmg', [command[0] for command in fake.calls if command[0] != 'gh'],
          ['/usr/bin/xcrun', '/usr/sbin/spctl'])
    refused('fewer platforms than it has', 'you asked for macos', release.publish, github, '1.2.0', ['macos'], 'darwin', fake)
    release.publish(github, '1.2.0', both, 'darwin', fake)
    check('public, with its tag', (fake.releases['v1.2.0']['draft'], fake.tags), (False, {'v1.2.0': COMMIT}))
    before = fake.verbs().count('edit')
    release.publish(github, '1.2.0', both, 'darwin', fake)
    check('publishing again only checks', fake.verbs().count('edit'), before)

    fake, github = drafted(root, notes, make(root, 'macos'))
    release.publish(github, '1.2.0', ['macos'], 'darwin', fake)
    windows = make(root, 'windows')
    refused('adding to a public release', '--published', release.upload, github, [windows], COMMIT)
    release.upload(github, [windows], COMMIT, published=True)
    check('--published adds the platform', len(fake.releases['v1.2.0']['assets']), 6)
    refused('a public release of another commit', 'same commit', release.upload, github,
            [make(root, 'windows', build_id=None)], OTHER, published=True)

    for name, words, manifest, options, system in (
            ('a development signature', 'not signed for the public', make(root, 'windows', signature='development'), {}, 'darwin'),
            ('an unsigned file', 'not signed for the public', make(root, 'windows', signature='none'), {}, 'darwin'),
            ('a Mac file not notarized', 'not notarized', make(root, 'macos', notarized=False), {}, 'darwin'),
            ('a Mac file away from a Mac', 'publish from a Mac', make(root, 'macos'), {}, 'win32'),
            ('a private repo', 'is private', make(root, 'macos'), {'visibility': 'PRIVATE'}, 'darwin')):
        fake, github = drafted(root, notes, manifest, **options)
        platform = [json.loads(manifest.read_text())['platform']]
        refused(name, words, release.publish, github, '1.2.0', platform, system, fake)
        check(name + ' stays a draft', fake.releases['v1.2.0']['draft'], True)

    fake, github = drafted(root, None, make(root, 'macos'))
    refused('no notes', 'no notes', release.publish, github, '1.2.0', ['macos'], 'darwin', fake)
    fake, github = drafted(root, notes, make(root, 'macos'))
    fake.gatekeeper = 3
    refused('Gatekeeper says no', 'macOS refuses', release.publish, github, '1.2.0', ['macos'], 'darwin', fake)
    fake.gatekeeper = 0
    fake.releases['v1.2.0']['assets']['QA-1.2.0.dmg'] = b'pocked'
    refused('GitHub holds another file', 'not the file', release.publish, github, '1.2.0', ['macos'], 'darwin', fake)
    fake.releases['v1.2.0']['assets'].update({'QA-1.2.0.dmg': b'packed', 'notes.txt': b'x'})
    refused('a file no manifest names', 'notes.txt', release.publish, github, '1.2.0', ['macos'], 'darwin', fake)
    check('still a draft', fake.releases['v1.2.0']['draft'], True)
    refused('a version nobody uploaded', 'there is no release', release.publish, github, '9.0.0', ['macos'], 'darwin', fake)


def real_gh():
    """The installed gh knows every JSON field and flag used here. It asks for help only: no network, no session."""
    if not shutil.which('gh'):
        return False
    for verb, words in (('view', release.FIELDS.split(',') + ['--json']), ('upload', ['--clobber']),
                        ('create', ['--draft', '--target', '--title', '--notes-file', '--notes ']),
                        ('edit', ['--draft', '--title', '--notes-file']), ('download', ['--dir'])):
        shown = subprocess.run(['gh', 'release', verb, '--help'], capture_output=True, text=True).stdout
        check('real gh: release ' + verb, [word for word in words if word not in shown], [])
    return True


def main():
    with tempfile.TemporaryDirectory(prefix='nu9ve-release-test-') as root:
        notes = Path(root) / 'notes.md'
        notes.write_text('What is new')
        windows_cases(root)
        manifest_cases(root)
        upload_cases(root, notes)
        publish_cases(root, notes)
        real = real_gh()
    if failures:
        print('\n'.join(failures), file=sys.stderr)
        return 1
    print('nu9ve_release: all cases pass' + ('' if real else ' (gh is not installed: its flags were not checked)'))
    return 0


if __name__ == '__main__':
    sys.exit(main())
