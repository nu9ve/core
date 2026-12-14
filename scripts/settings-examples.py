#!/usr/bin/env python3
"""Writes data/settings-examples-v1.json, the examples of contracts/nu9ve-settings-v1.md.

Files go as JSON *text*, so each language reads them with its own parser. The functions below are the reference
of the contract (the folder and its files, a key, a value of the catalog, one layer, resolving a key through the
layers); writing the file runs every example through them, so an example that contradicts the contract is never
written.

    python3 -I scripts/settings-examples.py          rewrite the file
    python3 -I scripts/settings-examples.py --check  fail if the file is not what this script writes
"""

import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'settings-examples-v1.json'

CONTRACT = 'nu9ve-settings/1'
MAX_FILE = 256 * 1024
MAX_VALUES = 1024
MAX_KEY = 128
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
PROFILE = re.compile(r'[a-z0-9][a-z0-9-]{0,31}')
BASE_KEY = re.compile(r'[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+')
QUALIFIER = re.compile(r'[A-Za-z0-9]{1,8}(-[A-Za-z0-9]{1,8})*')
LANGUAGE = re.compile(r'[a-z]{2,3}(-[A-Za-z0-9]{2,8})*')
# §2: the layers, most specific first. The first two live in the app; the next four are files of §1.
LAYERS = ('clip', 'project', 'profile_app', 'profile', 'app', 'machine', 'default')

# §4: the catalog. A key not in it takes any value; one in it takes only its type.
CATALOG = {
    'speech.language': {'type': 'language', 'default': 'es'},
    'models.asr': {'type': 'string', 'max': 256},
    'models.llm': {'type': 'string', 'max': 256},
}


# --- §1 the folder -----------------------------------------------------------------------------------------

def directory_for(windows, env, qa_root):
    override = env.get('NU9VE_SETTINGS_DIR')
    if override is not None:
        absolute = bool(re.match(r'[A-Za-z]:\\', override)) if windows else override.startswith('/')
        return override if absolute else None
    if windows:
        base = qa_root + '\\AppData\\Local' if qa_root is not None else env.get('LOCALAPPDATA')
        return None if base is None else base + '\\nu9ve\\settings'
    home = qa_root if qa_root is not None else env.get('HOME')
    return None if home is None else home + '/Library/Application Support/nu9ve/settings'


def layer_files(app, profile_id):
    """§1: the files of the four layers of the folder, most specific first, as paths relative to the folder."""
    assert APP.fullmatch(app)
    files = []
    if profile_id is not None:
        assert PROFILE.fullmatch(profile_id)
        files += [('profile_app', f'profiles/{profile_id}/{app}.json'), ('profile', f'profiles/{profile_id}.json')]
    return files + [('app', f'apps/{app}.json'), ('machine', 'machine.json')]


# --- §3 keys and values ------------------------------------------------------------------------------------

def split_key(key):
    """The base key and its qualifier (None without one), or None when key is not a key of §3."""
    if not isinstance(key, str) or not key or len(key.encode('utf-8')) > MAX_KEY:
        return None
    base, at, qualifier = key.partition('@')
    if not BASE_KEY.fullmatch(base):
        return None
    if at and not QUALIFIER.fullmatch(qualifier):
        return None
    return base, (qualifier if at else None)


def control(ch):
    c = ord(ch)
    return c < 0x20 or 0x7f <= c <= 0x9f


def value_ok(spec, value):
    """§4: value fits the type of a catalog entry."""
    kind = spec['type']
    if kind == 'language':
        return isinstance(value, str) and (value == 'auto' or bool(LANGUAGE.fullmatch(value)))
    if kind == 'string':
        return (isinstance(value, str) and 1 <= len(value) <= spec['max']
                and not any(control(c) for c in value))
    raise AssertionError(kind)


def entry_problem(key, value):
    """§3: why one entry does not count (bad_key, bad_value), or None. A null value is not a problem: it is
    absent."""
    split = split_key(key)
    if split is None:
        return 'bad_key'
    spec = CATALOG.get(split[0])
    if spec is not None and value is not None and not value_ok(spec, value):
        return 'bad_value'
    return None


# --- §2 one layer --------------------------------------------------------------------------------------------

def reject_constant(name):
    raise ValueError(name)


def file_problem(raw):
    """§2.1: the problem of a whole file, or None. A file with a problem counts as absent."""
    if len(raw) > MAX_FILE:
        return 'too_large'
    if raw.startswith(b'\xef\xbb\xbf'):
        return 'bom'
    try:
        doc = json.loads(raw.decode('utf-8'), parse_constant=reject_constant)
    except (UnicodeDecodeError, ValueError):
        return 'not_json'
    return values_problem(doc, file=True)


def values_problem(doc, file):
    if not isinstance(doc, dict):
        return 'not_object'
    if file:
        if 'contract' not in doc:
            return 'missing_contract'
        if doc['contract'] != CONTRACT:
            return 'unknown_contract'
        if 'values' not in doc:
            return 'missing_values'
        doc = doc['values']
        if not isinstance(doc, dict):
            return 'bad_values'
    if len(doc) > MAX_VALUES:
        return 'too_many_values'
    return None


def code_point_order(keys):
    return sorted(keys)


def layer(values):
    """§2.2: the entries of a values object that count, and the problems of those that do not, in key order."""
    entries, problems = {}, []
    for key in code_point_order(values):
        value = values[key]
        found = entry_problem(key, value)
        if found:
            problems.append({'key': key, 'problem': found})
        elif value is not None:
            entries[key] = value
    return entries, problems


def read_file(raw):
    """A file of §1 as (entries, problems, file problem)."""
    found = file_problem(raw)
    if found:
        return {}, [], found
    entries, problems = layer(json.loads(raw.decode('utf-8'))['values'])
    return entries, problems, None


# --- §2.3 resolving ------------------------------------------------------------------------------------------

def resolve(layers, key, qualifiers=()):
    """§2.3: the value of key through layers (pairs of a layer name and its entries, most specific first) and the
    catalog default. In each layer, the qualified keys in the order given and then the plain key."""
    base = split_key(key)
    assert base is not None and base[1] is None, key
    for q in qualifiers:
        assert QUALIFIER.fullmatch(q), q
    names = [f'{key}@{q}' for q in qualifiers] + [key]
    for name, entries in layers:
        for candidate in names:
            if candidate in entries:
                return {'layer': name, 'key': candidate, 'value': entries[candidate]}
    spec = CATALOG.get(key)
    if spec is not None and 'default' in spec:
        return {'layer': 'default', 'key': key, 'value': spec['default']}
    return None


def keys_under(layers, prefix):
    """§2.3: the plain keys under prefix (prefix and a dot) in any layer or with a default, in code point order."""
    found = set()
    for _, entries in layers:
        for key in entries:
            base = split_key(key)[0]
            if base.startswith(prefix + '.'):
                found.add(base)
    found |= {k for k, spec in CATALOG.items() if 'default' in spec and k.startswith(prefix + '.')}
    return code_point_order(found)


# --- examples --------------------------------------------------------------------------------------------

# Replaced by pad times 'x' before reading, so the file stays small.
PAD = '@PAD@'


def text(value):
    return json.dumps(value, ensure_ascii=False)


def file_text(values):
    return text({'contract': CONTRACT, 'values': values})


def build():
    folders = []
    for name, windows, env, qa_root in [
        ('macOS', False, {'HOME': '/Users/ana'}, None),
        ('macOS in QA', False, {'HOME': '/Users/ana'}, '/tmp/qa'),
        ('macOS with an override', False, {'HOME': '/Users/ana', 'NU9VE_SETTINGS_DIR': '/Volumes/x/settings'}, None),
        ('a relative override means no folder', False, {'HOME': '/Users/ana', 'NU9VE_SETTINGS_DIR': 'settings'}, None),
        ('macOS without HOME', False, {}, None),
        ('Windows', True, {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, None),
        ('Windows in QA', True, {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, 'C:\\qa'),
        ('Windows with an override', True, {'NU9VE_SETTINGS_DIR': 'D:\\settings'}, None),
        ('Windows with a relative override', True, {'NU9VE_SETTINGS_DIR': 'settings'}, None),
    ]:
        folders.append({'name': name, 'platform': 'windows' if windows else 'macos', 'env': env,
                        'qa_root': qa_root, 'dir': directory_for(windows, env, qa_root)})

    files = []
    for app, profile_id in [('example-app', 'e64'), ('example-app', None)]:
        files.append({'app': app, 'profile_id': profile_id,
                      'files': [{'layer': n, 'path': p} for n, p in layer_files(app, profile_id)]})

    keys = []
    for key, expected in [
        ('speech.language', ('speech.language', None)),
        ('models.asr@es', ('models.asr', 'es')),
        ('models.asr@es-MX', ('models.asr', 'es-MX')),
        ('example_app.export.folder', ('example_app.export.folder', None)),
        ('speech', None),
        ('Speech.language', None),
        ('speech..language', None),
        ('speech.language.', None),
        ('speech.1language', None),
        ('speech-x.language', None),
        ('speech.language@', None),
        ('speech.language@es_MX', None),
        ('speech.language@es@mx', None),
        ('speech.language@abcdefghi', None),
        ('a.' + 'b' * 126, ('a.' + 'b' * 126, None)),
        ('a.' + 'b' * 127, None),
        ('', None),
    ]:
        got = split_key(key)
        assert got == expected, (key, got)
        keys.append({'key': key, 'base': got[0] if got else None, 'qualifier': got[1] if got else None})

    records = []

    def record(name, raw, expected_problem, expected_entries=None, expected_problems=(), pad=0):
        entries, problems, found = read_file(raw.replace(PAD, 'x' * pad).encode('utf-8'))
        assert found == expected_problem, (name, found)
        if expected_entries is not None:
            assert entries == expected_entries, (name, entries)
        assert problems == list(expected_problems), (name, problems)
        records.append({'name': name, 'text': raw, 'pad': pad, 'problem': found, 'entries': entries,
                        'problems': problems})

    record('a machine file', file_text({'speech.language': 'es', 'models.asr': 'qwen3-asr-1.7b'}), None,
           {'models.asr': 'qwen3-asr-1.7b', 'speech.language': 'es'})
    record('an empty file', file_text({}), None, {})
    record('keys an app owns take any value', file_text({'example_app.export': {'folder': '/x', 'n': [1, 2]}}),
           None, {'example_app.export': {'folder': '/x', 'n': [1, 2]}})
    record('a qualified key has the type of its base', file_text({'models.asr@en': 'parakeet-tdt-0.6b-v3'}), None,
           {'models.asr@en': 'parakeet-tdt-0.6b-v3'})
    record('auto is a language', file_text({'speech.language': 'auto'}), None, {'speech.language': 'auto'})
    record('null is absent', file_text({'speech.language': None, 'models.asr': 'a'}), None, {'models.asr': 'a'})
    record('a bad key is skipped and the rest counts', file_text({'Speech': 1, 'models.asr': 'a'}), None,
           {'models.asr': 'a'}, [{'key': 'Speech', 'problem': 'bad_key'}])
    record('a bad value is skipped and the rest counts', file_text({'speech.language': 'Spanish', 'models.asr': 'a'}),
           None, {'models.asr': 'a'}, [{'key': 'speech.language', 'problem': 'bad_value'}])
    record('a model must be text', file_text({'models.asr': 3}), None, {},
           [{'key': 'models.asr', 'problem': 'bad_value'}])
    record('an empty model is not one', file_text({'models.llm': ''}), None, {},
           [{'key': 'models.llm', 'problem': 'bad_value'}])
    record('problems come in key order', file_text({'z.b': 1, 'speech.language': 'x y', 'A.b': 1}), None,
           {'z.b': 1}, [{'key': 'A.b', 'problem': 'bad_key'}, {'key': 'speech.language', 'problem': 'bad_value'}])
    record('a byte order mark', '\ufeff' + file_text({}), 'bom')
    record('not JSON', '{"contract":', 'not_json')
    record('NaN is not JSON', '{"contract": "nu9ve-settings/1", "values": {"a.b": NaN}}', 'not_json')
    record('a list', '[]', 'not_object')
    record('no contract', text({'values': {}}), 'missing_contract')
    record('another contract', text({'contract': 'nu9ve-settings/2', 'values': {}}), 'unknown_contract')
    record('no values', text({'contract': CONTRACT}), 'missing_values')
    record('values that are a list', text({'contract': CONTRACT, 'values': []}), 'bad_values')
    record('too many values', file_text({f'a.k{i}': i for i in range(MAX_VALUES + 1)}), 'too_many_values')
    record('too large', file_text({'a.b': PAD}), 'too_large', pad=MAX_FILE)

    resolves = []

    def case(name, layers_in, key, qualifiers, expected):
        layers_ok = [(n, layer(v)[0]) for n, v in layers_in]
        got = resolve(layers_ok, key, qualifiers)
        assert got == expected, (name, got)
        resolves.append({'name': name, 'layers': [{'layer': n, 'values': v} for n, v in layers_in], 'key': key,
                         'qualifiers': list(qualifiers), 'result': got})

    case('the default of the catalog', [], 'speech.language', [],
         {'layer': 'default', 'key': 'speech.language', 'value': 'es'})
    case('the machine beats the default', [('machine', {'speech.language': 'en'})], 'speech.language', [],
         {'layer': 'machine', 'key': 'speech.language', 'value': 'en'})
    case('the most specific layer wins', [
        ('clip', {'speech.language': 'en'}), ('project', {'speech.language': 'fr'}),
        ('profile', {'speech.language': 'es'}),
    ], 'speech.language', [], {'layer': 'clip', 'key': 'speech.language', 'value': 'en'})
    case('an absent key falls through', [
        ('clip', {}), ('project', {'models.asr': 'a'}), ('machine', {'speech.language': 'en'}),
    ], 'speech.language', [], {'layer': 'machine', 'key': 'speech.language', 'value': 'en'})
    case('null falls through', [('project', {'speech.language': None}), ('app', {'speech.language': 'fr'})],
         'speech.language', [], {'layer': 'app', 'key': 'speech.language', 'value': 'fr'})
    case('a bad value falls through', [('project', {'speech.language': 'x y'}), ('app', {'speech.language': 'fr'})],
         'speech.language', [], {'layer': 'app', 'key': 'speech.language', 'value': 'fr'})
    case('no layer and no default', [], 'models.asr', [], None)
    case('a qualified key beats the plain one in the same layer', [
        ('machine', {'models.asr': 'general', 'models.asr@en': 'english'}),
    ], 'models.asr', ['en'], {'layer': 'machine', 'key': 'models.asr@en', 'value': 'english'})
    case('a plain key in a more specific layer beats a qualified one below', [
        ('project', {'models.asr': 'project-model'}), ('machine', {'models.asr@es': 'spanish'}),
    ], 'models.asr', ['es'], {'layer': 'project', 'key': 'models.asr', 'value': 'project-model'})
    case('qualifiers are tried in the order given', [
        ('machine', {'models.asr@es': 'spanish', 'models.asr@es-MX': 'mexican'}),
    ], 'models.asr', ['es-MX', 'es'], {'layer': 'machine', 'key': 'models.asr@es-MX', 'value': 'mexican'})
    case('without that qualifier, the plain key', [('machine', {'models.asr@en': 'english', 'models.asr': 'g'})],
         'models.asr', ['es'], {'layer': 'machine', 'key': 'models.asr', 'value': 'g'})
    case('a qualified key without the qualifier asked does not count', [('machine', {'models.asr@en': 'english'})],
         'models.asr', [], None)
    case('keys outside the catalog resolve the same way', [
        ('profile_app', {'example_app.export.folder': '/a'}), ('app', {'example_app.export.folder': '/b'}),
    ], 'example_app.export.folder', [], {'layer': 'profile_app', 'key': 'example_app.export.folder', 'value': '/a'})
    case('any JSON value of a key outside the catalog', [('app', {'example_app.grid': {'cols': 3, 'show': False}})],
         'example_app.grid', [], {'layer': 'app', 'key': 'example_app.grid', 'value': {'cols': 3, 'show': False}})
    case('false is a value, not an absence', [('clip', {'example_app.show': False}), ('app', {'example_app.show': True})],
         'example_app.show', [], {'layer': 'clip', 'key': 'example_app.show', 'value': False})

    prefixes = []
    for name, layers_in, prefix, expected in [
        ('keys under a prefix in every layer', [
            ('profile', {'destinations.core': {'kind': 'codex'}, 'speech.language': 'es'}),
            ('machine', {'destinations.chat': {'kind': 'llm'}, 'destinations.core@en': {'kind': 'codex'}}),
        ], 'destinations', ['destinations.chat', 'destinations.core']),
        ('defaults of the catalog count', [], 'speech', ['speech.language']),
        ('a prefix is whole segments', [('app', {'models.asr': 'a', 'modelsx.b': 1})], 'models', ['models.asr']),
    ]:
        layers_ok = [(n, layer(v)[0]) for n, v in layers_in]
        got = keys_under(layers_ok, prefix)
        assert got == expected, (name, got)
        prefixes.append({'name': name, 'layers': [{'layer': n, 'values': v} for n, v in layers_in],
                         'prefix': prefix, 'keys': got})

    document = {
        'contract': 'contracts/nu9ve-settings-v1.md',
        'regenerate': 'python3 -I scripts/settings-examples.py',
        'note': ('catalog: the keys of §4; folders: §1, qa_root is the app\'s QA root or null; files: the layer '
                 'files of §1 for an app and a profile (or none), most specific first; keys: a key split in its '
                 'base and qualifier, both null when it is not a key (§3); records: a file as text, with every PAD marker '
                 'replaced by pad times \'x\' first, with its file '
                 'problem (null when it counts), the entries that count and the problems of the others (§2.1, '
                 '§2.2); resolves: a key through layers (most specific first) with the qualifiers asked, and the '
                 'layer, key and value it gives, or null (§2.3); prefixes: the plain keys under a prefix (§2.3).'),
        'catalog': CATALOG,
        'folders': folders,
        'files': files,
        'keys': keys,
        'records': records,
        'resolves': resolves,
        'prefixes': prefixes,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    body = build()
    if sys.argv[1:] == ['--check']:
        if OUT.read_text(encoding='utf-8') != body:
            print(f'{OUT} is not what scripts/settings-examples.py writes; run it.', file=sys.stderr)
            sys.exit(1)
        print(f'{OUT.name} is up to date.')
        return
    OUT.write_text(body, encoding='utf-8')
    print(f'Wrote {OUT}.')


if __name__ == '__main__':
    main()
