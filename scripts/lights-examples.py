#!/usr/bin/env python3
"""Writes data/lights-examples-v1.json, the examples of contracts/nu9ve-lights-v1.md.

The functions below are a reference of the contract: ids (§1), states and what the agent sends for them (§3),
the library files and their layers (§5), holds that restore (§6) and the queue of a bridge (§7). Writing the
file runs every example through them, so an example that contradicts the contract is never written. The crate
nu9ve-lights reads the same file in its tests.

    python3 -I scripts/lights-examples.py          rewrite the file
    python3 -I scripts/lights-examples.py --check  fail if the file is not what this script writes
"""

import copy
import json
import re
import sys
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / 'data' / 'lights-examples-v1.json'

ID = re.compile(r'([a-z][a-z0-9]{1,15})(?::(room|zone|group|scene|bridge))?:([A-Za-z0-9._-]{1,64})')
IPV4 = re.compile(r'\d{1,3}(\.\d{1,3}){3}')
NAME = re.compile(r'[a-z0-9][a-z0-9-]{0,47}')
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
PROFILE = re.compile(r'[a-z0-9][a-z0-9-]{0,31}')
COLOR = re.compile(r'#[0-9a-f]{6}')
CAPABILITIES = ('on', 'brightness', 'color', 'temperature', 'gradient', 'switch')
BUILTIN_TRANSITIONS = [
    {'id': 'cut', 'title': 'Corte', 'ms': 0},
    {'id': 'fast', 'title': 'Rápida', 'ms': 300},
    {'id': 'slow', 'title': 'Lenta', 'ms': 3000},
]
MAX_FILE = 256 * 1024
MAX_TRANSITION_MS = 600_000
# §3: what counts as "the same" between a wanted value and a read one.
BRIGHTNESS_TOLERANCE = 0.5
XY_TOLERANCE = 0.001


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def text_ok(value, longest):
    return (isinstance(value, str) and 1 <= len(value) <= longest
            and not any(unicodedata.category(c) == 'Cc' for c in value))


def is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


# §1 ---------------------------------------------------------------------------------------------------------

def id_kind(text):
    """§1: 'fixture', 'room', 'zone', 'group', 'scene' or 'bridge'; None when it is not an id."""
    if not isinstance(text, str):
        return None
    m = ID.fullmatch(text)
    if not m or IPV4.fullmatch(m.group(3)):
        return None
    if m.group(2) == 'group' and m.group(1) != 'suite':
        return None
    if m.group(1) == 'suite' and m.group(2) != 'group':
        return None
    return m.group(2) or 'fixture'


# §3 ---------------------------------------------------------------------------------------------------------

def state_problem(state):
    """§3: None when a wanted state is valid."""
    if not isinstance(state, dict):
        return 'not_object'
    if not state:
        return 'empty_state'
    for key in state:
        if key not in ('on', 'brightness', 'xy', 'mirek'):
            return 'unknown_field'
    if 'on' in state and not isinstance(state['on'], bool):
        return 'bad_on'
    if 'brightness' in state and not (is_number(state['brightness']) and 0 <= state['brightness'] <= 100):
        return 'bad_brightness'
    if 'xy' in state:
        xy = state['xy']
        if not (isinstance(xy, list) and len(xy) == 2 and all(is_number(v) and 0 <= v <= 1 for v in xy)):
            return 'bad_xy'
    if 'mirek' in state and not (isinstance(state['mirek'], int) and not isinstance(state['mirek'], bool)
                                 and 153 <= state['mirek'] <= 500):
        return 'bad_mirek'
    if 'xy' in state and 'mirek' in state:
        return 'color_and_temperature'
    return None


def can(capabilities, field):
    need = {'on': ('on', 'switch'), 'brightness': ('brightness',), 'xy': ('color',), 'mirek': ('temperature',)}
    return any(c in capabilities for c in need[field])


def same(field, wanted, read):
    if read is None:
        return False
    if field == 'brightness':
        return abs(wanted - read) <= BRIGHTNESS_TOLERANCE
    if field == 'xy':
        return all(abs(a - b) <= XY_TOLERANCE for a, b in zip(wanted, read))
    return wanted == read


def diff(wanted, read, capabilities):
    """§3: what the agent sends so that `read` becomes `wanted`; {} when nothing.

    Only what the fixture can do. Off is only off. Color and temperature are one mode: asking for one while
    the light shows the other always sends it."""
    wanted = {k: v for k, v in wanted.items() if can(capabilities, k)}
    if wanted.get('on') is False:
        return {} if read.get('on') is False else {'on': False}
    out = {}
    if wanted.get('on') is True and read.get('on') is not True:
        out['on'] = True
    for field in ('brightness', 'xy', 'mirek'):
        if field in wanted and not same(field, wanted[field], read.get(field)):
            out[field] = wanted[field]
    if out.get('on') is True and can(capabilities, 'brightness') and ('xy' in wanted or 'mirek' in wanted):
        saved = read.get('brightness', 0)
        out['brightness'] = wanted.get('brightness', saved if 2 <= saved <= 100 else 50)
    return out


def merge(read, sent):
    """The state the agent expects after `sent` (§3): xy and mirek replace each other."""
    out = dict(read)
    if 'xy' in sent:
        out.pop('mirek', None)
    if 'mirek' in sent:
        out.pop('xy', None)
    out.update(sent)
    return out


def matches(applied, read):
    """§6: the read state still shows everything the agent applied (nobody changed it by hand)."""
    if applied.get('on') is False:
        return read.get('on') is False
    return all(same(k, v, read.get(k)) for k, v in applied.items())


# §5 ---------------------------------------------------------------------------------------------------------

def look_problem(look):
    if not isinstance(look, dict):
        return 'bad_look'
    if not (isinstance(look.get('id'), str) and NAME.fullmatch(look['id'])):
        return 'bad_look_id'
    if not text_ok(look.get('title'), 64):
        return 'bad_title'
    if 'color' in look and not (isinstance(look['color'], str) and COLOR.fullmatch(look['color'])):
        return 'bad_color'
    if 'transition' in look and not (isinstance(look['transition'], str) and NAME.fullmatch(look['transition'])):
        return 'bad_transition'
    if 'origin' in look:
        origin = look['origin']
        if not isinstance(origin, str) or ':' not in origin:
            return 'bad_origin'
        layer, _, ref = origin.partition(':')
        if not ((layer == 'suite' or APP.fullmatch(layer)) and NAME.fullmatch(ref)):
            return 'bad_origin'
    has_scene, has_states = 'scene' in look, 'states' in look
    if has_scene == has_states:
        return 'scene_or_states'
    if has_scene:
        if id_kind(look['scene']) != 'scene':
            return 'bad_scene'
        return None
    states = look['states']
    if not isinstance(states, list) or not states or len(states) > 64:
        return 'bad_states'
    for entry in states:
        if not isinstance(entry, dict) or set(entry) != {'target', 'state'}:
            return 'bad_states'
        if id_kind(entry['target']) not in ('fixture', 'room', 'zone', 'group'):
            return 'bad_target'
        problem = state_problem(entry['state'])
        if problem:
            return problem
    return None


def transition_problem(t):
    if not isinstance(t, dict) or not (isinstance(t.get('id'), str) and NAME.fullmatch(t['id'])):
        return 'bad_transition'
    if not text_ok(t.get('title'), 64):
        return 'bad_title'
    if not (isinstance(t.get('ms'), int) and not isinstance(t['ms'], bool) and 0 <= t['ms'] <= MAX_TRANSITION_MS):
        return 'bad_ms'
    if t['id'] in [b['id'] for b in BUILTIN_TRANSITIONS]:
        return 'builtin_transition'
    return None


def group_problem(g):
    if not isinstance(g, dict) or id_kind(g.get('id')) != 'group':
        return 'bad_group'
    if not text_ok(g.get('title'), 64):
        return 'bad_title'
    members = g.get('members')
    if (not isinstance(members, list) or not members or len(members) > 128
            or any(id_kind(m) != 'fixture' for m in members) or len(set(members)) != len(members)):
        return 'bad_members'
    return None


def transition_ref_ok(t):
    if t is None:
        return True
    if isinstance(t, str):
        return bool(NAME.fullmatch(t))
    return isinstance(t, int) and not isinstance(t, bool) and 0 <= t <= MAX_TRANSITION_MS


def recording_problem(r, looks):
    """§6.1: the recording trigger of the suite layer, a look of the same file and two transitions."""
    if not isinstance(r, dict) or any(k not in ('look', 'transition', 'release') for k in r):
        return 'bad_recording'
    if not (isinstance(r.get('look'), str) and NAME.fullmatch(r['look'])):
        return 'bad_recording'
    if r['look'] not in [look['id'] for look in looks]:
        return 'unknown_recording_look'
    if not (transition_ref_ok(r.get('transition')) and transition_ref_ok(r.get('release'))):
        return 'bad_recording'
    return None


def file_problem(text, layer, app=None):
    """§5: None when a library file of `layer` ('suite', 'app' or 'profile') is valid."""
    if len(text.encode('utf-8')) > MAX_FILE:
        return 'too_large'
    try:
        doc = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(doc, dict):
        return 'not_object'
    if doc.get('contract') != 'nu9ve-lights/1':
        return 'unknown_contract'
    if doc.get('layer') != layer:
        return 'bad_layer'
    if layer in ('app', 'profile') and doc.get('app') != app:
        return 'bad_app'
    allowed = {'contract', 'layer', 'looks', 'transitions'}
    allowed |= {'groups', 'recording'} if layer == 'suite' else {'app', 'selection'}
    if any(k not in allowed for k in doc):
        return 'unknown_field'
    looks = doc.get('looks', [])
    if not isinstance(looks, list) or len(looks) > 256:
        return 'bad_looks'
    for look in looks:
        problem = look_problem(look)
        if problem:
            return problem
    if len({look['id'] for look in looks}) != len(looks):
        return 'duplicate_look'
    transitions = doc.get('transitions', [])
    if not isinstance(transitions, list) or len(transitions) > 64:
        return 'bad_transitions'
    for t in transitions:
        problem = transition_problem(t)
        if problem:
            return problem
    if len({t['id'] for t in transitions}) != len(transitions):
        return 'duplicate_transition'
    for g in doc.get('groups', []) if isinstance(doc.get('groups', []), list) else [None]:
        problem = group_problem(g)
        if problem:
            return problem
    groups = doc.get('groups', [])
    if len({g['id'] for g in groups}) != len(groups):
        return 'duplicate_group'
    if doc.get('recording') is not None:
        problem = recording_problem(doc['recording'], looks)
        if problem:
            return problem
    if 'selection' in doc:
        s = doc['selection']
        if not isinstance(s, dict) or any(k not in ('show', 'favorites') for k in s):
            return 'bad_selection'
        for key in ('show', 'favorites'):
            ids = s.get(key, [])
            if (not isinstance(ids, list) or len(ids) > 256
                    or any(not (isinstance(i, str) and NAME.fullmatch(i)) for i in ids) or len(set(ids)) != len(ids)):
                return 'bad_selection'
    return None


def resolve(suite, app_doc, profile_doc):
    """§5: what an app shows in a profile and how it finds a look by id.

    Own looks are the app's, with the profile's replacing them by id and adding theirs after. The profile's
    selection, when it has one, replaces the app's whole. Unknown ids in a selection are left out and listed."""
    suite_looks = suite.get('looks', []) if suite else []
    own = list((app_doc or {}).get('looks', []))
    for look in (profile_doc or {}).get('looks', []):
        at = [i for i, o in enumerate(own) if o['id'] == look['id']]
        if at:
            own[at[0]] = look
        else:
            own.append(look)
    selection = (profile_doc or {}).get('selection', (app_doc or {}).get('selection', {}))
    own_ids = [o['id'] for o in own]
    by_id = {look['id']: ('suite', look) for look in suite_looks}
    by_id.update({o['id']: ('app', o) for o in own})
    missing = [i for i in selection.get('favorites', []) + selection.get('show', []) if i not in by_id]
    favorites = [i for i in selection.get('favorites', []) if i in by_id]
    chosen = [i for i in selection.get('show', []) if i in by_id and by_id[i][0] == 'suite' and i not in favorites]
    rest = [look['id'] for look in suite_looks
            if look['id'] not in favorites and look['id'] not in chosen and look['id'] not in own_ids]
    transitions = list(BUILTIN_TRANSITIONS) + list((suite or {}).get('transitions', []))
    for t in (app_doc or {}).get('transitions', []) + (profile_doc or {}).get('transitions', []):
        transitions = [x for x in transitions if x['id'] != t['id']] + [t]
    return {
        'favorites': favorites,
        'own': [i for i in own_ids if i not in favorites],
        'chosen': chosen,
        'suite': rest,
        'missing': sorted(set(missing)),
        'layers': {i: layer for i, (layer, _) in sorted(by_id.items())},
        'transitions': [t['id'] for t in transitions],
    }


# §6 ---------------------------------------------------------------------------------------------------------

FULL = ('on', 'brightness', 'color', 'temperature')


def run_holds(fixtures, steps):
    """§6: holds per fixture, a stack. Returns what each step sends and the reads after it."""
    reads = copy.deepcopy(fixtures)
    stacks = {f: [] for f in fixtures}
    out = []
    for step in steps:
        sent = {}
        if step['do'] == 'set':
            for fixture, wanted in step['states'].items():
                change = diff(wanted, reads[fixture], FULL)
                if step.get('hold'):
                    asked = {k: v for k, v in wanted.items() if can(FULL, k)}
                    stack = stacks[fixture]
                    mine = [e for e in stack if e['hold'] == step['hold']]
                    if mine:
                        mine[0]['applied'] = merge(mine[0]['applied'], asked)
                    else:
                        stack.append({'hold': step['hold'], 'previous': dict(reads[fixture]), 'applied': asked})
                if change:
                    sent[fixture] = change
                    reads[fixture] = merge(reads[fixture], change)
        elif step['do'] == 'by_hand':
            for fixture, state in step['states'].items():
                reads[fixture] = merge(reads[fixture], state)
        elif step['do'] == 'release':
            for fixture, stack in stacks.items():
                at = [i for i, e in enumerate(stack) if e['hold'] == step['hold']]
                if not at:
                    continue
                i = at[0]
                entry = stack.pop(i)
                if i < len(stack):
                    # A later hold sits on top: it now restores to what was there before this one.
                    stack[i]['previous'] = entry['previous']
                    continue
                if not matches(entry['applied'], reads[fixture]):
                    continue  # changed by hand: the person wins
                change = diff(entry['previous'], reads[fixture], FULL)
                if change:
                    sent[fixture] = change
                    reads[fixture] = merge(reads[fixture], change)
        out.append({'sent': sent, 'reads': copy.deepcopy(reads)})
    return out


# §7 ---------------------------------------------------------------------------------------------------------

def run_queue(interval_ms, events):
    """§7: one queue per bridge and kind. The latest value of a target wins; targets go out in the order they
    first came in; one command per interval."""
    pending = {}  # target -> state, in insertion order
    sent, last, now, i = [], None, 0, 0
    events = sorted(events, key=lambda e: e['t'])
    while True:
        while i < len(events) and events[i]['t'] <= now:
            e = events[i]
            if e['target'] in pending:
                pending[e['target']] = merge(pending[e['target']], e['state'])
            else:
                pending[e['target']] = dict(e['state'])
            i += 1
        if pending and (last is None or now >= last + interval_ms):
            target = next(iter(pending))
            sent.append({'t': now, 'target': target, 'state': pending.pop(target)})
            last = now
            continue
        times = []
        if i < len(events):
            times.append(events[i]['t'])
        if pending:
            times.append(last + interval_ms)
        if not times:
            return sent
        now = max(now, min(times))


# Examples ---------------------------------------------------------------------------------------------------

LIGHT = 'hue:3f1c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f'
LAMP = 'hue:7a0b1c2d-3e4f-4a5b-8c6d-7e8f9a0b1c2d'
PLUG = 'kasa:8006A1B2C3D4E5F60718293A4B5C6D7E8F901234'
ROOM = 'hue:room:5c6d7e8f-9a0b-4c1d-8e2f-3a4b5c6d7e8f'
SCENE = 'hue:scene:9e8d7c6b-5a49-4382-a716-152433425160'


def suite_doc():
    return {
        'contract': 'nu9ve-lights/1', 'layer': 'suite',
        'looks': [
            {'id': 'recording', 'title': 'Grabación', 'color': '#ff2020', 'transition': 'fast',
             'states': [{'target': ROOM, 'state': {'on': True, 'brightness': 100, 'mirek': 233}},
                        {'target': PLUG, 'state': {'on': True}}]},
            {'id': 'relax', 'title': 'Relax', 'color': '#ffb060',
             'states': [{'target': ROOM, 'state': {'on': True, 'brightness': 40, 'mirek': 454}}]},
            {'id': 'reading', 'title': 'Lectura', 'scene': SCENE},
            {'id': 'off', 'title': 'Apagar', 'transition': 'slow',
             'states': [{'target': ROOM, 'state': {'on': False}}, {'target': PLUG, 'state': {'on': False}}]},
        ],
        'transitions': [{'id': 'dawn', 'title': 'Amanecer', 'ms': 60000}],
        'groups': [{'id': 'suite:group:desk', 'title': 'Escritorio', 'members': [LAMP, PLUG]}],
    }


def app_doc():
    return {
        'contract': 'nu9ve-lights/1', 'layer': 'app', 'app': 'demo',
        'looks': [{'id': 'interview', 'title': 'Entrevista', 'color': '#a0c0ff',
                   'states': [{'target': LIGHT, 'state': {'on': True, 'brightness': 80, 'xy': [0.3127, 0.329]}}]},
                  {'id': 'relax-warm', 'title': 'Relax cálido', 'origin': 'suite:relax',
                   'states': [{'target': ROOM, 'state': {'on': True, 'brightness': 30, 'mirek': 500}}]}],
        'selection': {'show': ['relax', 'off', 'gone'], 'favorites': ['recording', 'interview']},
    }


def profile_doc():
    return {
        'contract': 'nu9ve-lights/1', 'layer': 'profile', 'app': 'demo',
        'looks': [{'id': 'interview', 'title': 'Entrevista (estudio)',
                   'states': [{'target': LIGHT, 'state': {'on': True, 'brightness': 100}}]},
                  {'id': 'night', 'title': 'Noche', 'states': [{'target': LAMP, 'state': {'on': True, 'brightness': 5}}]}],
        'selection': {'favorites': ['night', 'relax']},
    }


def dumps(doc):
    return json.dumps(doc, ensure_ascii=False, separators=(',', ':'))


def build():
    ids = [
        (LIGHT, 'fixture'), (PLUG, 'fixture'), (ROOM, 'room'), ('hue:zone:a1b2', 'zone'), (SCENE, 'scene'),
        ('hue:bridge:001788fffe123456', 'bridge'), ('suite:group:desk', 'group'), ('dmx:universe1.12', 'fixture'),
        ('kasa:192.168.1.40', None), ('hue:group:x', None), ('suite:desk', None), ('Hue:abc', None),
        ('hue:', None), ('hue:room:a b', None), ('h:abc', None), ('hue:light:abc', None),
    ]
    id_cases = []
    for text, want in ids:
        assert id_kind(text) == want, text
        id_cases.append({'id': text, 'kind': want})

    states = [
        ({'on': True, 'brightness': 50}, None), ({'on': False}, None), ({'xy': [0.3127, 0.329]}, None),
        ({'mirek': 153}, None), ({}, 'empty_state'), ({'on': 1}, 'bad_on'), ({'brightness': 101}, 'bad_brightness'),
        ({'xy': [0.3, 1.2]}, 'bad_xy'), ({'mirek': 600}, 'bad_mirek'), ({'mirek': 300.5}, 'bad_mirek'),
        ({'xy': [0.3, 0.3], 'mirek': 300}, 'color_and_temperature'), ({'hue': 3}, 'unknown_field'),
    ]
    state_cases = []
    for state, want in states:
        assert state_problem(state) == want, state
        state_cases.append({'state': state, 'problem': want})

    full = ['on', 'brightness', 'color', 'temperature']
    diffs = [
        ('already there', {'on': True, 'brightness': 50}, {'on': True, 'brightness': 50.2}, full, {}),
        ('turn on and dim', {'on': True, 'brightness': 50}, {'on': False, 'brightness': 80}, full,
         {'on': True, 'brightness': 50}),
        ('wake in color with the saved level', {'on': True, 'xy': [0.3, 0.3]}, {'on': False, 'brightness': 80}, full,
         {'on': True, 'xy': [0.3, 0.3], 'brightness': 80}),
        ('Hue standby minimum is not a wake level', {'on': True, 'xy': [0.3, 0.3]}, {'on': False, 'brightness': 1.19}, full,
         {'on': True, 'xy': [0.3, 0.3], 'brightness': 50}),
        ('wake in white with no previous level', {'on': True, 'mirek': 366}, {'on': False}, full,
         {'on': True, 'mirek': 366, 'brightness': 50}),
        ('explicit dim color on wake', {'on': True, 'brightness': 1, 'xy': [0.3, 0.3]}, {'on': False, 'brightness': 1.19}, full,
         {'on': True, 'xy': [0.3, 0.3], 'brightness': 1}),
        ('color without dimming', {'on': True, 'xy': [0.3, 0.3]}, {'on': False}, ['on', 'color'],
         {'on': True, 'xy': [0.3, 0.3]}),
        ('color when already on keeps a dim level', {'on': True, 'xy': [0.3, 0.3]}, {'on': True, 'brightness': 1.19}, full,
         {'xy': [0.3, 0.3]}),
        ('power alone leaves the level to the bulb', {'on': True}, {'on': False, 'brightness': 1.19}, full, {'on': True}),
        ('off is only off', {'on': False, 'brightness': 10}, {'on': True, 'brightness': 80}, full, {'on': False}),
        ('off when off sends nothing', {'on': False}, {'on': False, 'brightness': 80}, full, {}),
        ('color while in temperature mode', {'xy': [0.3127, 0.329]}, {'on': True, 'mirek': 300}, full,
         {'xy': [0.3127, 0.329]}),
        ('color within tolerance', {'xy': [0.3127, 0.329]}, {'on': True, 'xy': [0.3131, 0.3285]}, full, {}),
        ('a plug only switches', {'on': True, 'brightness': 100, 'mirek': 233}, {'on': False}, ['switch'],
         {'on': True}),
        ('white light ignores color', {'on': True, 'xy': [0.6, 0.3], 'brightness': 70}, {'on': True, 'brightness': 70},
         ['on', 'brightness'], {}),
        ('brightness alone does not turn on', {'brightness': 30}, {'on': False, 'brightness': 80}, full,
         {'brightness': 30}),
    ]
    diff_cases = []
    for name, wanted, read, caps, want in diffs:
        assert diff(wanted, read, caps) == want, name
        diff_cases.append({'name': name, 'wanted': wanted, 'read': read, 'capabilities': caps, 'send': want})

    def mutated(doc, **change):
        d = copy.deepcopy(doc)
        d.update(change)
        return d

    bad_look = copy.deepcopy(suite_doc())
    bad_look['looks'][0]['states'][0]['state'] = {'xy': [0.3, 0.3], 'mirek': 300}
    files = [
        ('the suite layer', 'suite', None, dumps(suite_doc()), None),
        ('an app layer', 'app', 'demo', dumps(app_doc()), None),
        ('a profile layer', 'profile', 'demo', dumps(profile_doc()), None),
        ('not JSON', 'suite', None, '{"contract":', 'not_json'),
        ('another contract', 'suite', None, dumps(mutated(suite_doc(), contract='nu9ve-lights/2')), 'unknown_contract'),
        ('an app file read as the suite', 'suite', None, dumps(app_doc()), 'bad_layer'),
        ('another app\'s file', 'app', 'other', dumps(app_doc()), 'bad_app'),
        ('groups only in the suite', 'app', 'demo', dumps(mutated(app_doc(), groups=[])), 'unknown_field'),
        ('color and temperature in one state', 'suite', None, dumps(bad_look), 'color_and_temperature'),
        ('the same look twice', 'suite', None,
         dumps(mutated(suite_doc(), looks=suite_doc()['looks'] + [suite_doc()['looks'][0]])), 'duplicate_look'),
        ('a look with scene and states', 'suite', None,
         dumps(mutated(suite_doc(), looks=[dict(suite_doc()['looks'][0], scene=SCENE)])), 'scene_or_states'),
        ('a look aimed at a scene', 'suite', None,
         dumps(mutated(suite_doc(), looks=[{'id': 'x', 'title': 'X', 'states': [{'target': SCENE, 'state': {'on': True}}]}])),
         'bad_target'),
        ('an IP is never an id', 'suite', None,
         dumps(mutated(suite_doc(), looks=[{'id': 'x', 'title': 'X',
                                            'states': [{'target': 'kasa:10.0.0.7', 'state': {'on': True}}]}])),
         'bad_target'),
        ('a builtin transition redefined', 'suite', None,
         dumps(mutated(suite_doc(), transitions=[{'id': 'slow', 'title': 'Lenta', 'ms': 5000}])), 'builtin_transition'),
        ('a group of groups', 'suite', None,
         dumps(mutated(suite_doc(), groups=[{'id': 'suite:group:a', 'title': 'A', 'members': [ROOM]}])), 'bad_members'),
        ('a selection with a bad id', 'app', 'demo',
         dumps(mutated(app_doc(), selection={'favorites': ['Relax']})), 'bad_selection'),
        ('a group of two brands', 'suite', None,
         dumps(mutated(suite_doc(), groups=[{'id': 'suite:group:studio', 'title': 'Estudio', 'members': [LIGHT, PLUG]}])),
         None),
        ('the same group twice', 'suite', None,
         dumps(mutated(suite_doc(), groups=suite_doc()['groups'] * 2)), 'duplicate_group'),
        ('the recording trigger', 'suite', None,
         dumps(mutated(suite_doc(), recording={'look': 'recording', 'transition': 'cut', 'release': 'dawn'})), None),
        ('a trigger in milliseconds', 'suite', None,
         dumps(mutated(suite_doc(), recording={'look': 'recording', 'release': 1500})), None),
        ('a trigger for a look the file does not have', 'suite', None,
         dumps(mutated(suite_doc(), recording={'look': 'interview'})), 'unknown_recording_look'),
        ('a trigger with a bad transition', 'suite', None,
         dumps(mutated(suite_doc(), recording={'look': 'recording', 'release': 700000})), 'bad_recording'),
        ('a trigger only in the suite', 'app', 'demo',
         dumps(mutated(app_doc(), recording={'look': 'interview'})), 'unknown_field'),
    ]
    file_cases = []
    for name, layer, app, text, want in files:
        got = file_problem(text, layer, app)
        assert got == want, (name, got)
        file_cases.append({'name': name, 'layer': layer, 'app': app, 'text': text, 'problem': want})

    layers = [
        ('the suite alone', suite_doc(), None, None),
        ('an app with its selection', suite_doc(), app_doc(), None),
        ('a profile over the app', suite_doc(), app_doc(), profile_doc()),
        ('no suite file yet', None, app_doc(), None),
    ]
    layer_cases = []
    for name, s, a, p in layers:
        layer_cases.append({'name': name, 'suite': s, 'app': a, 'profile': p, 'view': resolve(s, a, p)})
    view = layer_cases[2]['view']
    assert view['favorites'] == ['night', 'relax'] and 'interview' in view['own'] and view['missing'] == []
    assert layer_cases[1]['view']['missing'] == ['gone']

    fixtures = {LIGHT: {'on': False, 'brightness': 60, 'mirek': 366},
                LAMP: {'on': True, 'brightness': 40, 'xy': [0.5, 0.41]}}
    holds = [
        ('restore after a temporary look', [
            {'do': 'set', 'hold': 'recording', 'states': {LIGHT: {'on': True, 'brightness': 100, 'mirek': 233},
                                                          LAMP: {'on': True, 'brightness': 100, 'mirek': 233}}},
            {'do': 'release', 'hold': 'recording'}]),
        ('the person wins', [
            {'do': 'set', 'hold': 'recording', 'states': {LIGHT: {'on': True, 'brightness': 100},
                                                          LAMP: {'on': True, 'brightness': 100}}},
            {'do': 'by_hand', 'states': {LAMP: {'brightness': 20}}},
            {'do': 'release', 'hold': 'recording'}]),
        ('a hold under another one', [
            {'do': 'set', 'hold': 'recording', 'states': {LIGHT: {'on': True, 'brightness': 100}}},
            {'do': 'set', 'hold': 'flash', 'states': {LIGHT: {'on': True, 'xy': [0.6, 0.3]}}},
            {'do': 'release', 'hold': 'recording'},
            {'do': 'release', 'hold': 'flash'}]),
        ('turned off while held', [
            {'do': 'set', 'hold': 'recording', 'states': {LAMP: {'on': False}}},
            {'do': 'release', 'hold': 'recording'}]),
    ]
    hold_cases = []
    for name, steps in holds:
        hold_cases.append({'name': name, 'fixtures': fixtures, 'steps': steps, 'results': run_holds(fixtures, steps)})
    assert hold_cases[0]['results'][1]['reads'][LAMP] == fixtures[LAMP]
    assert hold_cases[0]['results'][1]['reads'][LIGHT]['on'] is False
    assert LAMP not in hold_cases[1]['results'][2]['sent']
    assert hold_cases[2]['results'][2]['sent'] == {}
    assert hold_cases[2]['results'][3]['reads'][LIGHT]['on'] is False

    queues = [
        ('one command per interval', 100, [
            {'t': 0, 'target': LIGHT, 'state': {'on': True}},
            {'t': 10, 'target': LAMP, 'state': {'on': True}},
            {'t': 20, 'target': PLUG, 'state': {'on': True}}]),
        ('the latest value wins', 100, [
            {'t': 0, 'target': LIGHT, 'state': {'brightness': 10}},
            {'t': 5, 'target': LIGHT, 'state': {'brightness': 20}},
            {'t': 30, 'target': LIGHT, 'state': {'brightness': 30}},
            {'t': 60, 'target': LIGHT, 'state': {'brightness': 40, 'on': True}}]),
        ('a group once a second', 1000, [
            {'t': 0, 'target': ROOM, 'state': {'on': True}},
            {'t': 100, 'target': ROOM, 'state': {'brightness': 50}},
            {'t': 1500, 'target': ROOM, 'state': {'brightness': 60}}]),
    ]
    queue_cases = []
    for name, interval, events in queues:
        queue_cases.append({'name': name, 'interval_ms': interval, 'events': events, 'sent': run_queue(interval, events)})
    assert [s['t'] for s in queue_cases[0]['sent']] == [0, 100, 200]
    assert queue_cases[1]['sent'][-1]['state'] == {'brightness': 40, 'on': True}

    document = {
        'contract': 'contracts/nu9ve-lights-v1.md',
        'regenerate': 'python3 -I scripts/lights-examples.py',
        'note': 'ids: kind null means not an id (§1); states: problem null means valid (§3); diffs: what the agent '
                'sends for a wanted state (§3); files: library files, problem null means valid (§5); layers: what an '
                'app shows in a profile (§5); holds: steps and, per step, what is sent and the reads after it (§6); '
                'queues: what a bridge queue sends and when (§7).',
        'builtin_transitions': BUILTIN_TRANSITIONS,
        'tolerance': {'brightness': BRIGHTNESS_TOLERANCE, 'xy': XY_TOLERANCE},
        'ids': id_cases,
        'states': state_cases,
        'diffs': diff_cases,
        'files': file_cases,
        'layers': layer_cases,
        'holds': hold_cases,
        'queues': queue_cases,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/lights-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
