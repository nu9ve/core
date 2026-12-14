#!/usr/bin/env python3
"""Writes data/commands-examples-v1.json, the examples of contracts/nu9ve-commands-v1.md.

Catalogs go as JSON *text*, so each language reads them with its own parser. The functions below are the
reference of §1, §2 and §4: validating a catalog and deriving its faces (MCP tools, the surface catalog, flow
nodes). Writing the file runs every example through them, so an example that contradicts the contract is
never written.

    python3 -I scripts/commands-examples.py          rewrite the file
    python3 -I scripts/commands-examples.py --check  fail if the file is not what this script writes
    python3 -I scripts/commands-examples.py --validate <catalog.json>
        check an app's catalog (exit 1 with the problem) and print its faces (§4) as JSON
"""

import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'commands-examples-v1.json'
CONTRACT = 'nu9ve-commands/1'
ID = re.compile(r'[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+')
METHOD = re.compile(r'[a-z][a-z0-9_]{0,63}')
EXTENSION_ORIGIN = re.compile(r'extension:[a-z0-9][a-z0-9.-]{0,63}')
KINDS = ('trigger', 'continuous', 'gesture')
LEVELS = ('read', 'show', 'edit', 'act')
MAX_COMMANDS = 1000
MAX_BYTES = 512 * 1024
EMPTY_SCHEMA = {'type': 'object', 'properties': {}, 'additionalProperties': False}


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def text_ok(value, longest):
    return (isinstance(value, str) and 1 <= len(value) <= longest
            and not any(ord(c) < 0x20 or 0x7f <= ord(c) < 0xa0 for c in value))


def schema_ok(value):
    return isinstance(value, dict) and value.get('type') == 'object'


def arguments_ok(value):
    if not isinstance(value, list) or len(value) > 128:
        return False
    return all(isinstance(a, dict) and isinstance(a.get('value'), str) and a['value']
               and text_ok(a.get('title'), 120) for a in value)


def tool_name(command_id):
    return command_id.replace('.', '_')


FIELDS = (('id', str), ('title', str), ('group', str), ('kind', str), ('level', str))
OPTIONAL = (('irreversible', bool), ('short', str), ('keys', str), ('input_schema', dict), ('output_schema', dict),
            ('arguments', list), ('long', bool), ('run', dict), ('mcp', bool), ('origin', str))


def command_problem(command, seen):
    if not isinstance(command, dict):
        return 'wrong_type'
    for name, kind in FIELDS:
        if name not in command:
            return 'missing_field'
        if not isinstance(command[name], kind):
            return 'wrong_type'
    for name, kind in OPTIONAL:
        if name in command and (not isinstance(command[name], kind)
                                or kind is not bool and isinstance(command[name], bool)):
            return 'wrong_type'
    if len(command['id']) > 64 or ID.fullmatch(command['id']) is None:
        return 'bad_id'
    if command['id'] in seen:
        return 'duplicate_id'
    if not text_ok(command['title'], 120):
        return 'bad_title'
    if not text_ok(command['group'], 64):
        return 'bad_group'
    if command['kind'] not in KINDS:
        return 'bad_kind'
    if command['level'] not in LEVELS:
        return 'bad_level'
    if 'short' in command and not text_ok(command['short'], 24):
        return 'bad_short'
    for name in ('input_schema', 'output_schema'):
        if name in command and not schema_ok(command[name]):
            return 'bad_schema'
    if 'arguments' in command and not arguments_ok(command['arguments']):
        return 'bad_arguments'
    if 'run' in command:
        method = command['run'].get('method')
        if not isinstance(method, str) or METHOD.fullmatch(method) is None:
            return 'bad_run'
    if 'origin' in command and command['origin'] != 'app' and EXTENSION_ORIGIN.fullmatch(command['origin']) is None:
        return 'bad_origin'
    if command['kind'] == 'gesture' and ('run' in command or command.get('mcp')):
        return 'gesture_runs'
    if command.get('mcp') and 'run' not in command:
        return 'mcp_without_run'
    if command.get('irreversible') and command['level'] != 'act':
        return 'irreversible_not_act'
    return None


def catalog_problem(text):
    """§2: None when the data of a `commands` reply is valid, otherwise the code of its first problem."""
    if len(text.encode('utf-8')) > MAX_BYTES:
        return 'too_large'
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    for name, kind in (('contract', str), ('revision', str), ('commands', list)):
        if name not in value:
            return 'missing_field'
        if not isinstance(value[name], kind):
            return 'wrong_type'
    if value['contract'] != CONTRACT:
        return 'unknown_contract'
    if not text_ok(value['revision'], 64):
        return 'bad_revision'
    if len(value['commands']) > MAX_COMMANDS:
        return 'too_many'
    seen = set()
    for command in value['commands']:
        problem = command_problem(command, seen)
        if problem:
            return problem
        seen.add(command['id'])
    names = [tool_name(c['id']) for c in value['commands'] if c.get('mcp')]
    if len(names) != len(set(names)):
        return 'name_collision'
    return None


def faces(text):
    """§4: what a valid catalog gives each face."""
    commands = load(text)['commands']
    tools = [{'name': tool_name(c['id']), 'title': c['title'], 'level': c['level'],
              'input_schema': c.get('input_schema', EMPTY_SCHEMA), 'method': c['run']['method'],
              'confirm_in_app': bool(c.get('irreversible'))}
             for c in commands if c.get('mcp')]
    surface = []
    for c in commands:
        if c['kind'] == 'gesture':
            continue
        entry = {'id': c['id'], 'title': c['title'], 'group': c['group'], 'kind': c['kind']}
        if 'arguments' in c:
            entry['arguments'] = c['arguments']
        surface.append(entry)
    nodes = [c['id'] for c in commands if 'run' in c and c['kind'] != 'gesture']
    return {'mcp_tools': tools, 'surface_catalog': surface, 'flow_nodes': nodes}


def catalog(commands, **changes):
    base = {'contract': CONTRACT, 'revision': '7', 'commands': commands}
    for key, value in changes.items():
        if value is None:
            base.pop(key)
        else:
            base[key] = value
    return json.dumps(base, ensure_ascii=False, separators=(',', ':'))


def command(**fields):
    base = {'id': 'transport.play_pause', 'title': 'Reproducir o pausar', 'group': 'Reproducción', 'kind': 'trigger',
            'level': 'edit', 'short': 'Play', 'keys': 'Espacio', 'run': {'method': 'transport_play_pause'},
            'mcp': True}
    for key, value in fields.items():
        if value is None:
            base.pop(key, None)
        else:
            base[key] = value
    return base


STEMS = command(id='track.separate_stems', title='Separar en stems', group='Pistas', level='act', short='Stems',
                keys='⌥⌘S', long=True,
                input_schema={'type': 'object', 'properties': {'track': {'type': 'string'}},
                              'required': ['track'], 'additionalProperties': False},
                output_schema={'type': 'object', 'properties': {'stems': {'type': 'array'}}},
                run={'method': 'track_separate_stems'})
FULLSCREEN = command(id='view.fullscreen', title='Pantalla completa', group='Ver', level='show', short='Pantalla',
                     keys='⌃⌘F', run=None, mcp=None)
PINCH = command(id='gesture.pinch_zoom', title='Acercar con dos dedos', group='Gestos', kind='gesture', level='show',
                keys='Pellizcar', short=None, run=None, mcp=None)
PRESET = command(id='preset.select', title='Elegir preset', group='Presets', level='edit', short='Preset', keys=None,
                 arguments=[{'value': '6f1c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f', 'title': 'Clean'}],
                 input_schema={'type': 'object', 'properties': {'preset': {'type': 'string'}},
                               'required': ['preset'], 'additionalProperties': False},
                 run={'method': 'preset_select'})
CROSSFADE = command(id='scene.crossfade', title='Mezcla A/B', group='Escena', kind='continuous', level='edit',
                    keys=None, short='A/B', run={'method': 'scene_crossfade'}, mcp=None)
RELEASE = command(id='card.release_originals', title='Liberar originales de la tarjeta', group='Tarjetas',
                  level='act', irreversible=True, keys=None, short='Liberar', long=True,
                  run={'method': 'card_release'}, mcp=False)
PUBLISH = command(id='output.publish', title='Publicar la salida', group='Salidas', level='act', irreversible=True,
                  keys=None, short='Publicar', long=True, run={'method': 'output_publish'})
LOOP = command(id='transport.loop', title='Repetir la selección', group='Reproducción', level='show', short='Loop',
               keys='L', run={'method': 'transport_loop_toggle'}, mcp=None)
NASA = command(id='source.nasa_apod.read', title='Leer la imagen astronómica del día', group='Fuentes',
               level='act', keys=None, short='NASA', origin='extension:nasa-apod', run={'method': 'source_read'})


def build():
    full = [command(), STEMS, FULLSCREEN, PINCH, PRESET, CROSSFADE, RELEASE, PUBLISH, LOOP, NASA]
    valid = [
        ('every face: play, stems, a UI-only command, a gesture, presets, continuous, irreversible, a saved toggle '
         'outside undo (show), extension',
         catalog(full)),
        ('an empty catalog', catalog([])),
        ('a field the client does not know is ignored', catalog([command(agent_hint='x')], future=True)),
    ]
    invalid = [
        ('not an object', '[]', 'not_object'),
        ('NaN is not JSON', catalog([command()]).replace('"7"', 'NaN'), 'not_json'),
        ('no revision', catalog([command()], revision=None), 'missing_field'),
        ('commands as an object', catalog({}), 'wrong_type'),
        ('another major version', catalog([command()], contract='nu9ve-commands/2'), 'unknown_contract'),
        ('empty revision', catalog([command()], revision=''), 'bad_revision'),
        ('more than 1000 commands', catalog([command(id='a.c%d' % i) for i in range(1001)]), 'too_many'),
        ('a command without level', catalog([command(level=None)]), 'missing_field'),
        ('mcp as a string', catalog([command(mcp='yes')]), 'wrong_type'),
        ('an id with one part', catalog([command(id='play')]), 'bad_id'),
        ('an id with upper case', catalog([command(id='Transport.play')]), 'bad_id'),
        ('an id with a hyphen', catalog([command(id='transport.play-pause')]), 'bad_id'),
        ('the same id twice', catalog([command(), command(title='Otra')]), 'duplicate_id'),
        ('empty title', catalog([command(title='')]), 'bad_title'),
        ('unknown kind', catalog([command(kind='toggle')]), 'bad_kind'),
        ('unknown level', catalog([command(level='write')]), 'bad_level'),
        ('short longer than a keycap', catalog([command(short='x' * 25)]), 'bad_short'),
        ('input_schema that is not an object schema', catalog([command(input_schema={'type': 'string'})]), 'bad_schema'),
        ('arguments without title', catalog([command(arguments=[{'value': 'a'}])]), 'bad_arguments'),
        ('run without method', catalog([command(run={})]), 'bad_run'),
        ('run with a method that is a command line', catalog([command(run={'method': 'rm -rf'})]), 'bad_run'),
        ('origin from nowhere', catalog([command(origin='plugin')]), 'bad_origin'),
        ('a gesture that runs', catalog([command(kind='gesture')]), 'gesture_runs'),
        ('mcp without run', catalog([command(run=None)]), 'mcp_without_run'),
        ('irreversible but edit', catalog([command(irreversible=True)]), 'irreversible_not_act'),
        ('two ids that make the same tool', catalog([command(id='a.b_c'), command(id='a_b.c')]), 'name_collision'),
    ]
    valid_cases = []
    for name, text in valid:
        assert catalog_problem(text) is None, (name, catalog_problem(text))
        valid_cases.append({'name': name, 'text': text, 'faces': faces(text)})
    invalid_cases = []
    for name, text, want in invalid:
        got = catalog_problem(text)
        assert got == want, (name, got, want)
        invalid_cases.append({'name': name, 'text': text, 'problem': want})
    every = valid_cases[0]['faces']
    assert [t['name'] for t in every['mcp_tools']] == [
        'transport_play_pause', 'track_separate_stems', 'preset_select', 'output_publish', 'source_nasa_apod_read']
    assert 'gesture.pinch_zoom' not in [s['id'] for s in every['surface_catalog']]
    assert 'view.fullscreen' not in every['flow_nodes'] and 'scene.crossfade' in every['flow_nodes']
    document = {
        'contract': 'contracts/nu9ve-commands-v1.md',
        'regenerate': 'python3 -I scripts/commands-examples.py',
        'note': 'valid: the data of a commands reply (§2) and its faces (§4): mcp_tools (name without the app '
                'prefix, the method a call runs and whether the app confirms it), surface_catalog and flow_nodes '
                '(ids that can be a flow node); invalid: why each catalog is not valid (§2).',
        'valid': valid_cases,
        'invalid': invalid_cases,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/commands-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if len(sys.argv) == 3 and sys.argv[1] == '--validate':
        text = Path(sys.argv[2]).read_text(encoding='utf-8')
        problem = catalog_problem(text)
        if problem:
            print('%s: %s' % (sys.argv[2], problem), file=sys.stderr)
            return 1
        print(json.dumps(faces(text), ensure_ascii=False, indent=2))
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
