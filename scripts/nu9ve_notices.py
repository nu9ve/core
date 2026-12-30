#!/usr/bin/env python3
"""Writes the notices of the third-party code an app ships, for one platform: the crates linked into its binaries, the
Rust standard library, on Windows the Visual C++ runtime and, with --assets, the .NET packages and the runtime a
self-contained app carries. MIT, BSD and ISC ask for their text in every copy, so the app bundles this file and opens it
from its About page.

    python3 -I scripts/nu9ve_notices.py <out.txt> --app <name> --target aarch64-apple-darwin
        [--workspace <Cargo.toml>]… [--assets <project>/obj/project.assets.json]…

Give one --workspace per Cargo.lock and one --assets per restored project that ends in the download, the installer's
included. Reads `cargo metadata --offline --locked` and the NuGet cache: everything must already be downloaded. It fails
if something ships without a license text nor a declared license, because the app could not be distributed. Standard
library only.
"""
import argparse
import collections
import html
import json
import re
import subprocess
import sys
from pathlib import Path

NAMES = ('license', 'licence', 'copying', 'notice', 'unlicense', 'copyright')
MPL = ('Mozilla Public License 2.0: https://www.mozilla.org/MPL/2.0/. Se incluye sin cambios; su fuente está en la dirección '
       'de arriba. / Included unmodified; its source is at the address above.')
# Restored with `downloadDependencies`, outside `libraries`, and copied beside the app: the runtime and the Windows projections.
CARRIED = ('Microsoft.NETCore.App.Runtime.', 'Microsoft.Windows.SDK.NET.Ref')
# Packages that only build: nothing of theirs is in the app.
TOOLS = ('.BuildTools', '.ILLink.Tasks')


class NoticeError(Exception):
    pass


def read(path):
    return path.read_text(encoding='utf-8-sig', errors='replace').strip()


def crates(manifest, target, run=subprocess.run):
    """The crates that end inside the binaries: from the workspace's own, by normal dependencies only."""
    command = ['cargo', 'metadata', '--format-version', '1', '--offline', '--locked', '--filter-platform', target,
               '--manifest-path', str(manifest)]
    # From the manifest's folder, so its rust-toolchain.toml decides the compiler.
    data = json.loads(run(command, check=True, stdout=subprocess.PIPE, cwd=manifest.parent).stdout)
    packages = {p['id']: p for p in data['packages']}
    nodes = {n['id']: n for n in data['resolve']['nodes']}
    pending, seen = list(data['workspace_members']), set()
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        pending += [d['pkg'] for d in nodes[current]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
    # A crate by path, without a registry, is the suite's own.
    for package in (packages[i] for i in seen if packages[i]['source']):
        folder = Path(package['manifest_path']).parent
        # Also the ones of the code a crate carries inside, after its own.
        files = sorted((f for f in folder.rglob('*') if f.name.lower().startswith(NAMES) and f.is_file()
                        and (f.parent == folder or f.suffix.lower() in ('', '.md', '.txt'))),
                       key=lambda f: (len(f.relative_to(folder).parts), f.as_posix()))
        body = [read(f) if f.parent == folder else '%s:\n\n%s' % (f.relative_to(folder).as_posix(), read(f)) for f in files]
        license = package['license'] or ''
        yield (package['name'], package['version'], license, package['repository'] or 'https://crates.io/crates/' + package['name'],
               body or ([MPL] if 'MPL-2.0' in license else []), ', '.join(package['authors']))


def standard_library(manifest, run=subprocess.run):
    """Every Rust binary carries it. rustup leaves its notices beside the compiler, as a page."""
    ask = lambda *what: run(['rustc', *what], check=True, stdout=subprocess.PIPE, cwd=manifest.parent).stdout.decode('utf-8').strip()
    page = Path(ask('--print', 'sysroot')) / 'share/doc/rust/COPYRIGHT-library.html'
    if not page.is_file():
        raise NoticeError('Falta %s: usa el compilador de rustup.' % page)
    text = html.unescape(re.sub(r'<(style|title)\b.*?</\1>|<[^>]*>', '', read(page), flags=re.S))
    text = re.sub(r'\n{3,}', '\n\n', '\n'.join(line.strip() for line in text.splitlines())).strip()
    return 'Rust standard library', ask('--version').split()[1], 'MIT OR Apache-2.0', 'https://github.com/rust-lang/rust', [text], ''


def visual_cpp():
    """Every Windows binary of the suite links it (scripts/windows/private-paths.ps1), and Microsoft asks for terms that protect it."""
    notice = Path(__file__).resolve().parent / 'windows/visual-cpp-notice.txt'
    if not notice.is_file():
        raise NoticeError('Falta %s: fija scripts/windows del core.' % notice)
    return 'Microsoft Visual C++ Runtime', '14', 'Microsoft', 'https://aka.ms/vs/18/redistribution', [read(notice)], 'Microsoft'


def packages(assets):
    """What a self-contained .NET app copies beside itself, each package with its own texts."""
    data = json.loads(assets.read_text(encoding='utf-8-sig'))
    folders = [Path(f) for f in data['packageFolders']]
    wanted = [tuple(key.split('/')) for key, library in data['libraries'].items() if library['type'] == 'package']
    for framework in data['project']['frameworks'].values():
        wanted += [(d['name'], d['version'].strip('[]').split(',')[0]) for d in framework.get('downloadDependencies', [])
                   if d['name'].startswith(CARRIED)]
    for name, version in wanted:
        if any(tool in name for tool in TOOLS):
            continue
        folder = next((f for f in (root / name.lower() / version for root in folders) if f.is_dir()), None)
        if folder is None:
            raise NoticeError('Falta %s %s en la caché de NuGet: corre dotnet restore.' % (name, version))
        spec = read(next(folder.glob('*.nuspec')))
        field = lambda tag: html.unescape((re.findall(r'<%s\b[^>]*>([^<]+)</%s>' % (tag, tag), spec) or [''])[0].strip())
        files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(NAMES + ('third', 'sdk_license')))
        license = field('license') if re.search(r'<license\b[^>]*type="expression"', spec) else ''
        yield (name, version, license or ('' if files else field('licenseUrl')), field('projectUrl') or 'https://www.nuget.org/packages/' + name,
               [read(f) for f in files], field('authors'))


def write(out, app, found):
    """One block per distinct text, with everything that shares it on top."""
    groups, missing = collections.OrderedDict(), []
    for name, version, license, address, body, authors in sorted(set((*f[:4], tuple(f[4]), f[5]) for f in found)):
        if not body and not license:
            missing.append(name)
            continue
        # It names its license and authors but ships no text: say exactly that.
        text = '\n\n'.join(body) or 'Licencia / License: %s%s. Autores / Authors: %s.' % (
            license, '' if '://' in license else ' (https://spdx.org/licenses/)', authors or name)
        groups.setdefault(text, []).append('%s %s · %s · %s' % (name, version, license or 'ver abajo / see below', address))
    if missing:
        raise NoticeError('Sin licencia declarada: ' + ', '.join(missing))
    lines = ['Código de terceros en %s / Third-party code in %s' % (app, app), '',
             '%s incluye estas bibliotecas, con la licencia de cada una. El resto es de nu9ve.' % app,
             '%s includes these libraries, each under its own license. Everything else is by nu9ve.' % app, '']
    for text, heads in groups.items():
        lines += ['=' * 80] + heads + ['', text, '']
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text('\n'.join(lines), encoding='utf-8')
    return sum(len(heads) for heads in groups.values())


def main():
    if hasattr(sys.stdout, 'reconfigure'):
        sys.stdout.reconfigure(encoding='utf-8')
        sys.stderr.reconfigure(encoding='utf-8')
    parser = argparse.ArgumentParser()
    parser.add_argument('out', type=Path)
    parser.add_argument('--app', required=True)
    parser.add_argument('--target')
    parser.add_argument('--workspace', type=Path, action='append', default=[])
    parser.add_argument('--assets', type=Path, action='append', default=[])
    options = parser.parse_args()
    if not options.workspace and not options.assets or options.workspace and not options.target:
        parser.error('hace falta --workspace con --target, o --assets')
    found = []
    try:
        for manifest in (w.resolve() for w in options.workspace):
            found += [*crates(manifest, options.target), standard_library(manifest)]
        if options.workspace and options.target.endswith('windows-msvc'):
            found.append(visual_cpp())
        for assets in options.assets:
            found += packages(assets)
        count = write(options.out, options.app, found)
    except NoticeError as error:
        sys.exit(str(error))
    print('%d bibliotecas de terceros → %s' % (count, options.out))


if __name__ == '__main__':
    main()
