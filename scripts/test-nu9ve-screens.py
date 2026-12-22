#!/usr/bin/env python3
"""Tests of scripts/nu9ve_screens.py in throwaway repos, with a fake app that answers the plan. With --app, also the
sample app for real (macOS, with a graphic session): every screen in every theme, its clip, and a screen that fails.
Nothing leaves this machine; the remote is a folder.

    python3 -I scripts/test-nu9ve-screens.py [--app swift/.build/debug/NuMacShellFixture]
"""

import contextlib
import http.client
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import nu9ve_screens as screens  # noqa: E402

REAL_APP = None
FAKE_APP = '''#!%s
import json, os, struct, sys, zlib
folder = sys.argv[sys.argv.index('--qa-screens') + 1]
json.dump(dict(os.environ), open(os.environ['FAKE_ROOT'] + '/../../seen.json', 'w')) if os.environ.get('FAKE_SEEN') else None
fail, crash = os.environ.get('FAKE_FAIL', '').split(','), os.environ.get('FAKE_CRASH')
if os.environ.get('FAKE_DEAF'): sys.exit(0)
assert os.path.isdir(os.environ['FAKE_ROOT'])
def png(w, h, tone):
    def chunk(kind, data): return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    rows = (b'\\0' + bytes([tone, 90, 160]) * w) * h
    return b'\\x89PNG\\r\\n\\x1a\\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b'')
result = {'contract': 'nu9ve-screens-result/1', 'version': '1.2.3', 'registered': ['library', 'settings', 'extra'], 'shots': []}
for shot in json.load(open(folder + '/plan.json'))['shots']:
    if shot['screen'] == crash: sys.exit(9)
    entry = {k: shot[k] for k in ('screen', 'theme', 'mode')}
    if shot['screen'] in fail: entry['error'] = 'no window'
    else:
        print('drawing', shot['screen'], flush=True)
        entry.update(file='%%s--%%s-%%s.png' %% (shot['screen'], shot['theme'], shot['mode']), method=os.environ.get('FAKE_METHOD', 'window'),
                     method_error='no real window' if os.environ.get('FAKE_METHOD') == 'view' else None)
        open(folder + '/' + entry['file'], 'wb').write(png(2000, 1000, int(os.environ.get('FAKE_TONE', 20))))
    result['shots'].append(entry)
    json.dump(result, open(folder + '/result.json', 'w'))
''' % sys.executable
CATALOG = {
    'contract': screens.CATALOG, 'app': 'muestra', 'update_after': 2, 'qa': {'env': {'FAKE_ROOT': '{root}'}},
    'themes': [{'id': 'glass'}, {'id': 'terminal', 'modes': ['dark']}], 'reference': {'theme': 'glass', 'mode': 'light'},
    'screens': [
        {'id': 'library', 'name': 'Biblioteca', 'files': {'macos': ['src/library/**']}, 'use': ['reference']},
        {'id': 'settings', 'name': 'Ajustes', 'parent': 'library', 'files': {'macos': ['src/settings.swift']}}]}


def git(repo, *args):
    return subprocess.run(['git', '-C', str(repo), '-c', 'user.name=t', '-c', 'user.email=t@example.com'] + list(args),
                          check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout.decode().strip()


@unittest.skipIf(sys.platform == 'win32', 'the fake app needs a shebang')
class Command(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.base = Path(holder.name).resolve()
        self.repo = self.base / 'app con espacios'
        (self.repo / 'src' / 'library').mkdir(parents=True)
        (self.repo / 'src' / 'library' / 'grid.swift').write_text('grid')
        (self.repo / 'src' / 'settings.swift').write_text('settings')
        self.catalog(CATALOG)
        git(self.repo, 'init', '-q', '-b', 'main')
        git(self.repo, 'config', 'user.name', 't')
        git(self.repo, 'config', 'user.email', 't@example.com')
        git(self.repo, 'add', '-A')
        git(self.repo, 'commit', '-q', '-m', 'one')
        self.app = self.base / 'fake-app'
        self.app.write_text(FAKE_APP)
        self.app.chmod(0o755)
        self.folder = self.repo / '.nu9ve-screens'

    def catalog(self, value):
        self.current = value
        (self.repo / 'screens.json').write_text(json.dumps(value))

    def run_command(self, *args, **env):
        out, before = io.StringIO(), dict(os.environ)
        # main() sets the encoding of the real streams.
        out.reconfigure = lambda **_: None
        os.environ.update(env)
        try:
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
                code = screens.main([args[0], '--platform', 'macos', '--catalog', str(self.repo / 'screens.json')] + list(args[1:]))
        finally:
            os.environ.clear()
            os.environ.update(before)
        return code, out.getvalue()

    def capture(self, *args, **env):
        """`env` reaches the app through the catalog, the only way there is."""
        catalog = self.current
        self.catalog(dict(catalog, qa={'env': dict(catalog['qa']['env'], **env)}))
        try:
            return self.run_command('capture', '--app', str(self.app), *args)
        finally:
            self.catalog(catalog)

    def index(self):
        return json.loads((self.folder / 'macos' / 'index.json').read_text())

    def status(self):
        return json.loads(self.run_command('status', '--json')[1])

    def test_captures_everything_and_replaces(self):
        code, out = self.capture()
        self.assertEqual(code, 0, out)
        self.assertIn('La app la registra y el catálogo no la tiene: extra', out)
        index = self.index()
        self.assertEqual([(s['screen'], s['theme'], s['mode']) for s in index['shots']][:3],
                         [('library', 'glass', 'light'), ('library', 'glass', 'dark'), ('library', 'terminal', 'dark')])
        first = index['shots'][0]
        self.assertEqual((first['width'], first['height'], first['version'], first['commit']),
                         (1600, 800, '1.2.3', git(self.repo, 'rev-parse', 'HEAD')))
        self.assertEqual(git(self.repo, 'status', '--porcelain'), '')
        old = (self.folder / 'macos' / first['file']).read_bytes()
        dark = (self.folder / 'macos' / 'glass-dark' / 'library.webp').read_bytes()
        self.assertEqual(self.capture('--screens', 'library', '--modes', 'light', FAKE_TONE='200')[0], 0)
        self.assertNotEqual((self.folder / 'macos' / first['file']).read_bytes(), old)
        self.assertEqual((self.folder / 'macos' / 'glass-dark' / 'library.webp').read_bytes(), dark)
        self.assertEqual(len(self.index()['shots']), 6)
        self.assertEqual(self.capture('--screens', 'nope')[0], 2)

    def test_a_failure_is_never_a_success(self):
        self.capture()
        code, out = self.capture(FAKE_FAIL='settings')
        self.assertEqual(code, 1)
        self.assertIn('settings en terminal-dark: no window', out)
        index = self.index()
        self.assertEqual((len(index['failed']), len(index['shots'])), (3, 6))
        self.assertEqual(self.run_command('branch')[0], 2)
        code, out = self.capture(FAKE_CRASH='settings')
        self.assertEqual(code, 1)
        self.assertIn('la app se cerró antes de llegar (salida 9)', out)
        self.assertIn('Lo último que dijo:\ndrawing library', out)
        code, out = self.capture(FAKE_DEAF='1')
        self.assertEqual(code, 2)
        self.assertIn('--qa-screens', out)
        self.assertEqual(self.capture()[0], 0)
        self.assertEqual(self.index()['failed'], [])

    def test_the_app_gets_only_the_basics(self):
        seen = self.base / 'seen.json'
        self.app.write_text(FAKE_APP.replace("os.environ['FAKE_ROOT'] + '/../../seen.json'", repr(str(seen))))
        self.catalog(dict(CATALOG, qa={'env': {'FAKE_ROOT': '{root}', 'FAKE_SEEN': '1', 'TZ': 'UTC'}}))
        os.environ['SOMEONES_ENGINES_DIR'] = '/somewhere'
        self.addCleanup(os.environ.pop, 'SOMEONES_ENGINES_DIR')
        self.assertEqual(self.capture()[0], 0)
        got = json.loads(seen.read_text())
        self.assertNotIn('SOMEONES_ENGINES_DIR', got)
        self.assertEqual((got['TZ'], got['PATH'], got['HOME']), ('UTC', os.environ['PATH'], os.environ['HOME']))

    def test_the_view_method_is_said(self):
        code, out = self.capture('--screens', 'library', FAKE_METHOD='view')
        self.assertEqual(code, 0)
        self.assertIn('(el vidrio y Metal no salen): library', out)
        self.assertIn('Motivo: no real window', out)
        self.assertNotIn('Metal', self.capture()[1])

    def test_a_build_that_is_not_of_these_sources(self):
        self.capture()
        source = self.repo / 'src' / 'settings.swift'
        os.utime(str(source), (4e9, 4e9))
        self.assertNotIn('¿La compilaste?', self.capture()[1])
        source.write_text('changed')
        self.assertIn('cambiaron los archivos de settings, y', self.capture('--modes', 'light')[1])
        self.app.write_text(FAKE_APP + '# built again\n')
        self.assertNotIn('¿La compilaste?', self.capture()[1])

    def test_the_pinned_core_is_said_and_not_counted(self):
        def pin(commit):
            path = self.repo / 'vendor' / 'nu9ve-core' / 'SOURCE'
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('repo=nu9ve/core\ncommit=%s\n' % (commit * 40))
        self.capture()
        pin('a')
        self.assertIsNone(self.status()['core_changed'])  # captured before the index said it
        self.capture()
        pin('b')
        status = self.status()
        self.assertEqual((status['core_changed'], status['to_update']), (['a' * 40, 'b' * 40], 0))
        self.assertIn('El core fijado cambió', self.run_command('status')[1])
        self.capture('--modes', 'light')
        self.assertIsNotNone(self.status()['core_changed'])
        self.capture()
        self.assertIsNone(self.status()['core_changed'])

    def test_an_index_of_before_still_reads(self):
        self.capture()
        index = self.index()
        index.pop('core', None)
        for shot in index['shots']:
            shot.pop('build')
        (self.folder / 'macos' / 'index.json').write_text(json.dumps(index))
        self.assertEqual(self.status()['to_update'], 0)
        self.assertEqual(self.run_command('view', '--static')[0], 0)
        code, out = self.capture('--modes', 'light')
        self.assertEqual((code, len(self.index()['shots'])), (0, 6), out)

    def test_a_slow_app_is_ended(self):
        self.app.write_text('#!/bin/sh\nexec sleep 30\n')
        code, out = self.capture('--timeout', '1')
        self.assertEqual(code, 2)
        self.assertIn('la app no terminó en 1 s', out)

    def test_status_compares_the_files(self):
        self.assertTrue(self.status()['update'])
        self.capture()
        self.assertEqual(self.status()['to_update'], 0)
        # The same content in another commit is the same screen; a change without commit already counts.
        git(self.repo, 'commit', '-q', '--amend', '-m', 'other')
        self.assertEqual(self.status()['to_update'], 0)
        (self.repo / 'src' / 'library' / 'new.swift').write_text('new')
        status = self.status()
        self.assertEqual((status['to_update'], status['update']), (1, False))
        self.assertEqual((status['screens'][0]['state'], status['screens'][0]['files']), ('changed', ['src/library/new.swift']))
        (self.repo / 'src' / 'settings.swift').unlink()
        status = self.status()
        self.assertEqual((status['screens'][1]['state'], status['screens'][1]['dead_globs']), ('unknown', ['src/settings.swift']))

    def test_what_leaves_the_catalog_leaves_the_folder(self):
        self.capture()
        (self.folder / 'macos' / 'glass-dark' / 'mine.txt').write_text('x')
        self.catalog(dict(CATALOG, screens=CATALOG['screens'][:1]))
        self.assertEqual(self.status()['gone'], ['settings'])
        self.assertIn('se quitó: settings', self.capture('--modes', 'light')[1])
        self.assertFalse((self.folder / 'macos' / 'glass-dark' / 'settings.webp').exists())
        self.assertTrue((self.folder / 'macos' / 'glass-dark' / 'library.webp').exists())
        self.assertTrue((self.folder / 'macos' / 'glass-dark' / 'mine.txt').exists())

    def test_reference(self):
        self.assertEqual(self.run_command('reference')[0], 2)
        self.capture()
        target = self.repo / 'docs' / 'screens' / 'macos'
        self.assertEqual(self.run_command('reference')[0], 0)
        self.assertEqual(sorted(p.name for p in target.iterdir()), ['library.webp', 'reference.json'])
        (target / 'mine.webp').write_text('x')
        other = [dict(CATALOG['screens'][0], use=['product']), dict(CATALOG['screens'][1], use=['reference'])]
        self.catalog(dict(CATALOG, screens=other))
        self.run_command('reference')
        self.assertEqual(sorted(p.name for p in target.iterdir()), ['mine.webp', 'reference.json', 'settings.webp'])

    def test_the_branch_keeps_one_commit_and_the_other_platform(self):
        remote = self.base / 'remote.git'
        git(self.base, 'init', '-q', '--bare', str(remote))
        git(self.repo, 'remote', 'add', 'origin', str(remote))
        self.capture()
        before = git(self.repo, 'rev-parse', 'HEAD')
        code, out = self.run_command('branch')
        self.assertEqual(code, 0, out)
        self.assertIn('--force-with-lease=capturas: origin capturas', out)
        self.assertEqual(git(remote, 'for-each-ref'), '')  # nothing was pushed
        self.assertEqual((git(self.repo, 'rev-parse', 'HEAD'), git(self.repo, 'status', '--porcelain')), (before, ''))
        git(self.repo, 'push', '-q', 'origin', 'capturas')

        windows = self.base / 'windows'
        git(self.base, 'clone', '-q', '-b', 'capturas', str(remote), str(windows))
        shutil.copytree(str(windows / 'macos'), str(windows / 'windows'))
        index = json.loads((windows / 'windows' / 'index.json').read_text())
        (windows / 'windows' / 'index.json').write_text(json.dumps(dict(index, platform='windows')))
        git(windows, 'add', '-A')
        git(windows, 'commit', '-q', '--amend', '-m', 'both')
        git(windows, 'push', '-q', '--force', 'origin', 'capturas')

        code, out = self.run_command('bring')
        self.assertEqual(code, 0, out)
        here, other = ('macos', 'windows') if sys.platform == 'darwin' else ('windows', 'macos')
        self.assertTrue((self.folder / other / 'index.json').exists())
        shutil.rmtree(str(self.folder / 'windows'), ignore_errors=True)
        self.capture(FAKE_TONE='99')
        self.assertEqual(self.run_command('branch')[0], 0)
        self.assertEqual(git(self.repo, 'rev-list', '--count', 'capturas'), '1')
        self.assertEqual(git(self.repo, 'ls-tree', '--name-only', 'capturas').split(), ['macos', 'windows'])
        self.assertIn('--force-with-lease=capturas:%s ' % git(remote, 'rev-parse', 'capturas'), self.run_command('branch')[1])

    def test_an_index_does_not_name_files_outside(self):
        self.capture()
        index = self.index()
        index['shots'][0]['file'] = '../../../secret'
        (self.folder / 'macos' / 'index.json').write_text(json.dumps(index))
        self.assertEqual(self.run_command('view', '--static')[0], 2)

    def test_the_viewer_saves_comments(self):
        self.catalog(dict(CATALOG, name='</script><b>x'))
        self.capture()
        self.assertEqual(self.run_command('view', '--static')[0], 0)
        page = (self.folder / 'index.html').read_text('utf-8')
        self.assertNotIn('</script><b>', page)
        running = screens.server([self.folder], self.folder, 'secreto')
        thread = threading.Thread(target=running.serve_forever)
        thread.start()
        self.addCleanup(thread.join)
        self.addCleanup(running.server_close)
        self.addCleanup(running.shutdown)
        port = running.server_address[1]

        def ask(method, path, body=None, **headers):
            connection = http.client.HTTPConnection('127.0.0.1', port, timeout=5)
            connection.request(method, path, body, {k.replace('_', '-'): v for k, v in headers.items()})
            answer = connection.getresponse()
            data = answer.read()
            connection.close()
            return answer.status, data

        self.assertEqual(ask('GET', '/secreto')[0], 200)
        self.assertEqual(ask('GET', '/')[0], 404)
        self.assertEqual(ask('GET', '/secreto', Host='evil.example:%d' % port)[0], 403)
        self.assertEqual(ask('GET', '/secreto/0/macos/glass-light/library.webp')[1][:4], b'RIFF')
        self.assertEqual(ask('GET', '/secreto/0/macos/..%2f..%2fscreens.json')[0], 404)
        self.assertEqual(ask('GET', '/secreto/0/macos/index.json')[0], 404)
        comment = {'id': 'a1', 'app': 'muestra', 'platform': 'macos', 'screen': 'library', 'text': 'ñandú', 'at': '2026-12-21T18:00:00Z'}
        body = json.dumps({'contract': screens.COMMENTS, 'comments': [comment]})
        self.assertEqual(ask('POST', '/comments', body)[0], 403)
        self.assertEqual(ask('POST', '/comments', '{}', X_Token='secreto')[0], 400)
        self.assertEqual(ask('POST', '/comments', body, X_Token='secreto')[0], 204)
        self.assertEqual(json.loads((self.folder / 'comments.json').read_text('utf-8'))['comments'], [comment])


class SampleApp(unittest.TestCase):
    """The whole way with the sample app, its real windows and nobody's data."""

    def setUp(self):
        if not REAL_APP:
            self.skipTest('without --app')
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.out = Path(holder.name)

    def capture(self, *args, fault=None):
        catalog = ROOT / 'data' / 'screens-fixture-v1' / 'screens.json'
        if fault:
            value = json.loads(catalog.read_text('utf-8'))
            value['qa']['env']['SCREENS_FIXTURE'] = fault
            git(self.out, 'init', '-q')
            catalog = self.out / 'screens.json'
            catalog.write_text(json.dumps(value), 'utf-8')
        done = subprocess.run([sys.executable, '-I', str(ROOT / 'scripts' / 'nu9ve_screens.py'), 'capture', '--catalog',
                               str(catalog), '--app', REAL_APP, '--out', str(self.out)] + list(args),
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        return done.returncode, done.stdout.decode('utf-8'), json.loads((self.out / 'macos' / 'index.json').read_text('utf-8'))

    def test_every_screen_in_every_theme(self):
        code, out, index = self.capture()
        self.assertEqual(code, 0, out)
        self.assertEqual(len(index['shots']), 24)
        self.assertEqual({s['method'] for s in index['shots']}, {'window'})
        clips = [s for s in index['shots'] if 'clip' in s]
        self.assertEqual([(s['screen'], s['theme'], s['mode']) for s in clips], [('player', 'glass', 'light')])
        self.assertLessEqual(clips[0]['clip']['gif_bytes'], screens.GIF_LIMIT)
        # Metal: a corner of the player is the accent, not the empty layer that cacheDisplay gives.
        raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', str(self.out / 'macos' / 'glass-light' / 'player.webp'), '-vf',
                              'crop=2:2:iw-60:120', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'], stdout=subprocess.PIPE).stdout
        self.assertGreater(raw[2], raw[0] + 60)
        # Every theme is a different picture of the same screen.
        self.assertEqual(len({(self.out / 'macos' / s['file']).read_bytes() for s in index['shots'] if s['screen'] == 'library'}), 6)

    def test_a_screen_that_no_longer_opens(self):
        code, out, index = self.capture('--screens', 'library,settings', '--themes', 'terminal', fault='none:settings')
        self.assertEqual(code, 1, out)
        self.assertEqual([s['screen'] for s in index['shots']], ['library'])
        self.assertEqual(index['failed'][0]['reason'], 'the screen gave no window')

    def test_a_bad_picture_is_a_failure(self):
        for fault, reason in (('blank', 'a single color'), ('shrink', 'the capture is ')):
            with self.subTest(fault):
                code, out, index = self.capture('--screens', 'library', '--themes', 'terminal', fault=fault + ':library')
                self.assertEqual((code, index['shots']), (1, []), out)
                self.assertIn(reason, index['failed'][0]['reason'])

    def test_a_bad_picture_is_taken_again(self):
        code, out, index = self.capture('--screens', 'library', '--themes', 'terminal', fault='blank-once:library')
        self.assertEqual((code, len(index['shots']), index['failed']), (0, 1, []), out)


if __name__ == '__main__':
    if '--app' in sys.argv:
        at = sys.argv.index('--app')
        REAL_APP = str(Path(sys.argv[at + 1]).resolve())
        del sys.argv[at:at + 2]
    if not shutil.which('cwebp'):
        sys.exit('test-nu9ve-screens: needs cwebp')
    unittest.main()
