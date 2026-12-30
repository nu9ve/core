#!/usr/bin/env python3
"""Tests of scripts/nu9ve_notices.py with a fake cargo, a fake rustc and a fake NuGet cache in a temporary folder: what
ships and what does not, each text once, and the refusals. No network, no compiler.

    python3 -I scripts/test-nu9ve-notices.py
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import nu9ve_notices as notices  # noqa: E402

failures = []


def check(name, got, want):
    if got != want:
        failures.append('%s: got %r, want %r' % (name, got, want))


def refused(name, call, word):
    try:
        call()
        failures.append(name + ': not refused')
    except notices.NoticeError as error:
        check(name, word in str(error), True)


def put(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding='utf-8')
    return path


def crate(root, name, license, files, source='registry'):
    for file, text in files.items():
        put(root / name / file, text)
    return {'id': name, 'name': name, 'version': '1.0.0', 'license': license, 'repository': None, 'authors': ['Ana'], 'source': source,
            'manifest_path': str(put(root / name / 'Cargo.toml', ''))}


def edge(name, kind=None):
    return {'pkg': name, 'dep_kinds': [{'kind': kind}]}


def rust(root):
    page = '<html><style>p {}</style><body><h1>Notices</h1>\n\n\n\n<pre>  A &amp; B &#60;a@b&#62;</pre></body></html>'
    put(root / 'sysroot/share/doc/rust/COPYRIGHT-library.html', page)
    data = {'packages': [crate(root, 'own', None, {}, source=None), crate(root, 'one', 'MIT', {'LICENSE-MIT': 'same text', 'src/license.rs': 'code'}),
                         crate(root, 'two', 'MIT', {'LICENSE': 'same text\n'}), crate(root, 'nested', 'ISC', {'LICENSE': 'top', 'c/LICENSE': 'inside'}),
                         crate(root, 'bare', 'Zlib', {}), crate(root, 'mozilla', 'MPL-2.0', {}), crate(root, 'builder', None, {})],
            'workspace_members': ['own'],
            'resolve': {'nodes': [{'id': 'own', 'deps': [edge('one'), edge('nested'), edge('bare'), edge('mozilla'), edge('builder', 'build')]},
                                  {'id': 'one', 'deps': [edge('two')]}] + [{'id': n, 'deps': []} for n in ('two', 'nested', 'bare', 'mozilla', 'builder')]}}
    answers = {'metadata': json.dumps(data), '--print': str(root / 'sysroot'), '--version': 'rustc 1.99.1 (abc 2026-10-13)'}
    return lambda command, **_: subprocess.CompletedProcess(command, 0, stdout=answers[command[1]].encode('utf-8'))


def package(root, name, spec, files=()):
    folder = root / 'cache' / name.lower() / '1.0.0'
    put(folder / (name.lower() + '.nuspec'), '\ufeff<package><metadata><authors>Ana</authors>%s</metadata></package>' % spec)
    for file in files:
        put(folder / file, file + ' text')


def dotnet(root, *names, downloads=()):
    return put(root / 'project.assets.json', json.dumps({
        'packageFolders': {str(root / 'missing'): {}, str(root / 'cache'): {}},
        'libraries': dict({name + '/1.0.0': {'type': 'package'} for name in names}, **{'Own/1.0.0': {'type': 'project'}}),
        'project': {'frameworks': {'net10.0': {'downloadDependencies': [{'name': n, 'version': '[1.0.0, 1.0.0]'} for n in downloads]}}}}))


with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    run = rust(root)
    found = list(notices.crates(root / 'own/Cargo.toml', 'any', run))
    check('what ships', sorted(f[0] for f in found), ['bare', 'mozilla', 'nested', 'one', 'two'])
    check('texts of a crate', {f[0]: f[4] for f in found},
          {'one': ['same text'], 'two': ['same text'], 'nested': ['top', 'c/LICENSE:\n\ninside'], 'bare': [], 'mozilla': [notices.MPL]})
    library = notices.standard_library(root / 'own/Cargo.toml', run)
    check('standard library', (library[1], library[4]), ('1.99.1', ['Notices\n\nA & B <a@b>']))

    package(root, 'Typed', '<license type="expression">MIT</license>', ['LICENSE.txt', 'ThirdPartyNotices.txt', 'readme.md'])
    package(root, 'Linked', '<licenseUrl>https://example.com/eula</licenseUrl>')
    package(root, 'Some.BuildTools', '')
    package(root, 'Microsoft.NETCore.App.Runtime.win-x64', '<license type="expression">MIT</license>', ['LICENSE.TXT'])
    package(root, 'Microsoft.AspNetCore.App.Runtime.win-x64', '')
    carried = list(notices.packages(dotnet(root, 'Typed', 'Linked', 'Some.BuildTools', downloads=(
        'Microsoft.NETCore.App.Runtime.win-x64', 'Microsoft.AspNetCore.App.Runtime.win-x64'))))
    check('packages', [(p[0], p[2], len(p[4])) for p in carried],
          [('Typed', 'MIT', 2), ('Linked', 'https://example.com/eula', 0), ('Microsoft.NETCore.App.Runtime.win-x64', 'MIT', 1)])

    runtime = notices.visual_cpp()
    check('the Visual C++ runtime', (runtime[0], runtime[4][0].startswith('Microsoft Visual C++ Runtime. Copyright (c) Microsoft Corporation.')),
          ('Microsoft Visual C++ Runtime', True))
    check('its files', [n for n in ('msvcp140.dll', 'vcomp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') if runtime[4][0].count(n) != 2], [])

    out = root / 'new/out.txt'
    # Twice the same, as two workspaces or an app and its installer would give.
    check('count', notices.write(out, 'Prueba', found + found + [library] + carried), 9)
    text = out.read_text(encoding='utf-8')
    check('the app names itself', text.splitlines()[0], 'Código de terceros en Prueba / Third-party code in Prueba')
    check('a shared text goes once', (text.count('same text'), 'one 1.0.0 · MIT · https://crates.io/crates/one\ntwo 1.0.0 · MIT' in text), (1, True))
    check('without a text it says its license', 'License: Zlib (https://spdx.org/licenses/). Autores / Authors: Ana.' in text, True)
    check('a license at an address', 'License: https://example.com/eula. Autores' in text, True)

    package(root, 'Silent', '')
    refused('no license at all', lambda: notices.write(out, 'Prueba', notices.packages(dotnet(root, 'Silent'))), 'Silent')
    refused('not restored', lambda: list(notices.packages(dotnet(root, 'Absent'))), 'dotnet restore')
    (root / 'sysroot/share/doc/rust/COPYRIGHT-library.html').unlink()
    refused('a compiler without notices', lambda: notices.standard_library(root / 'own/Cargo.toml', run), 'rustup')

if failures:
    sys.exit('\n'.join(failures))
print('nu9ve_notices: ok')
