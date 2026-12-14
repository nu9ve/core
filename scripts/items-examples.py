#!/usr/bin/env python3
"""Writes data/items-examples-v1.json, the examples of contracts/nu9ve-items-v1.md.

Versions go as JSON *text*, so each language reads them with its own parser. The functions below are the
reference of the contract (folder, names, one version, the writer's next version, reading a folder, joining
folders with annotations); writing the file runs every example through them, so an example that contradicts
the contract is never written.

    python3 -I scripts/items-examples.py          rewrite the file
    python3 -I scripts/items-examples.py --check  fail if the file is not what this script writes
"""

import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'items-examples-v1.json'

CONTRACT = 'nu9ve-items/1'
MAX_LINE = 128 * 1024
MAX_TEXT = 64 * 1024
MAX_SAFE = 2 ** 53 - 1
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
MONTH_FILE = re.compile(r'[0-9]{4}-(0[1-9]|1[0-2])\.ndjson')
MONTH = re.compile(r'[0-9]{4}-(0[1-9]|1[0-2])')
UUID4 = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}')
PROFILE = re.compile(r'[a-z0-9][a-z0-9-]{0,31}')
TIME = re.compile(r'([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\.([0-9]{1,9}))?Z')
LANGUAGE = re.compile(r'[a-z]{2,3}(-[A-Za-z0-9]{2,8})*')
KINDS = ('note', 'link', 'sound', 'idea', 'annotation')
APP_KIND = re.compile(r'x-[a-z][a-z0-9-]{0,31}\.[a-z][a-z0-9_]{0,31}')
TARGET_KIND = re.compile(r'[a-z][a-z0-9_-]{0,31}')
TARGET_ID = re.compile(r'[A-Za-z0-9._:-]{1,128}')
ROLE = re.compile(r'[a-z][a-z0-9_]{0,31}')
SHA256 = re.compile(r'[0-9a-f]{64}')
COMMAND = re.compile(r'[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+')
PRIVACY = ('public', 'restricted', 'personal')
TRIGGERS = ('ui', 'hotkey', 'midi', 'menu', 'mcp', 'voice', 'automation', 'import')
RELS = ('derived_from', 'during', 'about', 'same_as', 'annotates')
REQUIRED = ('contract', 'id', 'app', 'kind', 'rev', 'seq', 'created_at', 'updated_at', 'deleted', 'privacy', 'body')
SET_KEYS = ('title', 'done', 'pinned', 'project', 'tags_add', 'tags_remove')


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def control(ch, allow_lines=False):
    code = ord(ch)
    if allow_lines and ch in '\n\r\t':
        return False
    return code < 0x20 or 0x7f <= code <= 0x9f


def short_text(value, maximum):
    """1 to `maximum` code points, no control characters."""
    return isinstance(value, str) and 1 <= len(value) <= maximum and not any(control(c) for c in value)


# --- §1 folder and names -------------------------------------------------------------------------------------

def items_dir(platform, env, qa_root=None):
    """§1: the root, or None when there is none (never a guess). `qa_root` is the app's QA root, if in QA."""
    override = env.get('NU9VE_ITEMS_DIR')
    if override is not None:
        absolute = override.startswith('/') if platform == 'macos' else re.match(r'[A-Za-z]:\\', override)
        return override if absolute else None
    if qa_root is not None:
        if platform == 'macos':
            return qa_root + '/Library/Application Support/nu9ve/items'
        return qa_root + '\\AppData\\Local\\nu9ve\\items'
    if platform == 'macos' and env.get('HOME'):
        return env['HOME'] + '/Library/Application Support/nu9ve/items'
    if platform == 'windows' and env.get('LOCALAPPDATA'):
        return env['LOCALAPPDATA'] + '\\nu9ve\\items'
    return None


def listed_app(name):
    return APP.fullmatch(name) is not None


def listed_month(name):
    return MONTH_FILE.fullmatch(name) is not None


# --- §2 one version -----------------------------------------------------------------------------------------

def days_from_civil(y, m, d):
    """Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm)."""
    y -= m <= 2
    era = (y if y >= 0 else y - 399) // 400
    yoe = y - era * 400
    doy = (153 * (m + (-3 if m > 2 else 9)) + 2) // 5 + d - 1
    doe = yoe * 365 + yoe // 4 - yoe // 100 + doy
    return era * 146097 + doe - 719468


def instant(value):
    """(seconds since the epoch, nanoseconds) of an RFC 3339 UTC time, or None when it is not one."""
    if not isinstance(value, str):
        return None
    match = TIME.fullmatch(value)
    if not match:
        return None
    y, mo, d, h, mi, s = (int(match.group(i)) for i in range(1, 7))
    leap = y % 4 == 0 and (y % 100 != 0 or y % 400 == 0)
    days_in = [31, 29 if leap else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    if not (1 <= mo <= 12 and 1 <= d <= days_in[mo - 1] and h <= 23 and mi <= 59 and s <= 59):
        return None
    nanos = int((match.group(7) or '').ljust(9, '0'))
    return days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s, nanos


def tag_list(value):
    if not isinstance(value, list) or len(value) > 64:
        return False
    return all(short_text(tag, 64) for tag in value) and len(set(value)) == len(value)


def url(value):
    if not isinstance(value, str) or len(value.encode('utf-8')) > 8192:
        return False
    scheme, sep, rest = value.partition('://')
    if not sep or scheme.lower() not in ('http', 'https') or not rest:
        return False
    return not any(ord(c) <= 0x20 or ord(c) == 0x7f for c in value)


def absolute_path(value):
    if not isinstance(value, str) or not value or len(value.encode('utf-8')) > 4096:
        return False
    if any(control(c) for c in value):
        return False
    if not (value.startswith('/') or re.match(r'[A-Za-z]:\\', value)):
        return False
    return not any(part in ('.', '..') for part in re.split(r'[/\\]', value))


def file_ok(value):
    if not isinstance(value, dict) or not {'role', 'path', 'sha256', 'bytes'} <= value.keys():
        return False
    if not isinstance(value['role'], str) or not ROLE.fullmatch(value['role']):
        return False
    if not absolute_path(value['path']):
        return False
    if value['sha256'] is not None and not (isinstance(value['sha256'], str) and SHA256.fullmatch(value['sha256'])):
        return False
    return value['bytes'] is None or (is_int(value['bytes']) and 0 <= value['bytes'] <= MAX_SAFE)


def ref_ok(value):
    if not isinstance(value, dict) or not {'rel', 'target'} <= value.keys():
        return False
    if value['rel'] not in RELS:
        return False
    target = value['target']
    if not isinstance(target, dict) or not {'app', 'kind', 'id'} <= target.keys():
        return False
    if not (isinstance(target['app'], str) and APP.fullmatch(target['app'])):
        return False
    if not (isinstance(target['kind'], str) and (TARGET_KIND.fullmatch(target['kind']) or APP_KIND.fullmatch(target['kind']))):
        return False
    if not (isinstance(target['id'], str) and TARGET_ID.fullmatch(target['id'])):
        return False
    if 't_us' in value and value['t_us'] is not None:
        return value['rel'] == 'during' and is_int(value['t_us']) and 0 <= value['t_us'] <= MAX_SAFE
    return True


def optional_list(doc, key):
    """The list under `key`, [] when absent or null, None when it is not a list."""
    value = doc.get(key)
    if value is None:
        return []
    return value if isinstance(value, list) else None


def body_ok(kind, body, files, refs):
    """§2.2."""
    if kind == 'note':
        if body.get('input') not in ('voice', 'typed'):
            return False
        if 'duration_s' in body and not (is_number(body['duration_s']) and body['duration_s'] >= 0):
            return False
        if 'transcript' in body:
            t = body['transcript']
            if not isinstance(t, dict) or not short_text(t.get('model'), 128) or not isinstance(t.get('final'), bool):
                return False
            if t.get('revision') is not None and not short_text(t['revision'], 128):
                return False
        return True
    if kind == 'link':
        if not url(body.get('url')):
            return False
        return 'favorite' not in body or isinstance(body['favorite'], bool)
    if kind == 'sound':
        if not (is_number(body.get('duration_s')) and body['duration_s'] > 0):
            return False
        if not (is_int(body.get('channels')) and 1 <= body['channels'] <= 32):
            return False
        if not (is_int(body.get('sample_rate')) and 0 < body['sample_rate'] <= MAX_SAFE):
            return False
        if 'gain' in body and not is_number(body['gain']):
            return False
        if 'mode' in body and body['mode'] not in ('once', 'loop', 'hold'):
            return False
        return any(f['role'] == 'audio' and f['sha256'] is not None for f in files)
    if kind == 'annotation':
        changes = body.get('set')
        if not isinstance(changes, dict) or not any(key in changes for key in SET_KEYS):
            return False
        if 'title' in changes and changes['title'] is not None and not short_text(changes['title'], 512):
            return False
        for key in ('done', 'pinned'):
            if key in changes and not isinstance(changes[key], bool):
                return False
        if 'project' in changes and changes['project'] is not None and not short_text(changes['project'], 128):
            return False
        for key in ('tags_add', 'tags_remove'):
            if key in changes and not tag_list(changes[key]):
                return False
        return sum(1 for r in refs if r['rel'] == 'annotates') == 1
    return True  # idea and x-<app>.<name>


def doc_problem(doc):
    """§2.5 on a parsed value: None when it is a valid version, otherwise the first reason it is not."""
    if not isinstance(doc, dict):
        return 'not_object'
    for key in REQUIRED:
        if key not in doc:
            return 'missing_' + key
    if doc['contract'] != CONTRACT:
        return 'unknown_contract'
    if not (isinstance(doc['id'], str) and UUID4.fullmatch(doc['id'])):
        return 'bad_id'
    if not (isinstance(doc['app'], str) and APP.fullmatch(doc['app'])):
        return 'bad_app'
    kind = doc['kind']
    if not (isinstance(kind, str) and (kind in KINDS or APP_KIND.fullmatch(kind))):
        return 'bad_kind'
    if not (is_int(doc['rev']) and 1 <= doc['rev'] <= MAX_SAFE):
        return 'bad_rev'
    if not (is_int(doc['seq']) and 1 <= doc['seq'] <= MAX_SAFE):
        return 'bad_seq'
    created, updated = instant(doc['created_at']), instant(doc['updated_at'])
    if created is None or updated is None:
        return 'bad_time'
    if updated < created:
        return 'bad_time_order'
    if doc.get('device_id') is not None and not (isinstance(doc['device_id'], str) and UUID4.fullmatch(doc['device_id'])):
        return 'bad_device_id'
    if doc.get('profile_id') is not None and not (isinstance(doc['profile_id'], str) and PROFILE.fullmatch(doc['profile_id'])):
        return 'bad_profile_id'
    if not isinstance(doc['deleted'], bool):
        return 'bad_deleted'
    if doc['privacy'] not in PRIVACY:
        return 'bad_privacy'
    if doc.get('title') is not None and not short_text(doc['title'], 512):
        return 'bad_title'
    text = doc.get('text')
    if text is not None and not (isinstance(text, str) and len(text.encode('utf-8')) <= MAX_TEXT
                                 and not any(control(c, allow_lines=True) for c in text)):
        return 'bad_text'
    if doc.get('language') is not None and not (isinstance(doc['language'], str) and LANGUAGE.fullmatch(doc['language'])):
        return 'bad_language'
    tags = optional_list(doc, 'tags')
    if tags is None or not tag_list(tags):
        return 'bad_tags'
    links = optional_list(doc, 'links')
    if links is None or len(links) > 64 or not all(url(link) for link in links):
        return 'bad_links'
    files = optional_list(doc, 'files')
    if files is None or len(files) > 32 or not all(file_ok(f) for f in files):
        return 'bad_files'
    refs = optional_list(doc, 'refs')
    if refs is None or len(refs) > 64 or not all(ref_ok(r) for r in refs):
        return 'bad_refs'
    source = doc.get('source')
    if source is not None:
        if not isinstance(source, dict) or source.get('trigger') not in TRIGGERS:
            return 'bad_source'
        if source.get('command') is not None and not (isinstance(source['command'], str) and len(source['command']) <= 64
                                                      and COMMAND.fullmatch(source['command'])):
            return 'bad_source'
    body = doc['body']
    if not isinstance(body, dict):
        return 'bad_body'
    if doc['deleted']:
        empty = (doc.get('title') is None and text is None and not tags and not links and not files and not refs
                 and body == {})
        return None if empty else 'deleted_with_content'
    if not body_ok(kind, body, files, refs):
        return 'bad_body'
    return None


def problem(text):
    """§2.5 on a line of text."""
    if len(text.encode('utf-8')) > MAX_LINE:
        return 'too_large'
    if text.startswith('\ufeff'):
        return 'bom'
    try:
        doc = load(text)
    except ValueError:
        return 'not_json'
    return doc_problem(doc)


# --- §3 the writer's next version ---------------------------------------------------------------------------

def next_problem(last, last_seq, new):
    """§3: None when the writer may append `new` (a valid version) after `last` (the latest version of the same
    id, or None) in a folder whose last line has `last_seq`; otherwise the code it refuses with."""
    if last is not None and last['deleted']:
        return 'deleted_item'
    if new['rev'] != (last['rev'] + 1 if last is not None else 1):
        return 'bad_rev'
    if last is not None and new['kind'] != last['kind']:
        return 'kind_changed'
    if last is not None and new['created_at'] != last['created_at']:
        return 'created_at_changed'
    if new['seq'] != last_seq + 1:
        return 'bad_seq'
    return None


# --- §4 reading a folder ------------------------------------------------------------------------------------

def index_ok(app, index_text):
    """§4.1: the parsed index, or None when it is discarded."""
    try:
        index = load(index_text)
    except ValueError:
        return None
    if not isinstance(index, dict) or index.get('contract') != CONTRACT or index.get('app') != app:
        return None
    seq, month, items = index.get('seq'), index.get('log_month'), index.get('items')
    if not (is_int(seq) and 0 <= seq <= MAX_SAFE) or not isinstance(items, list):
        return None
    if seq == 0:
        if month is not None or items:
            return None
    elif not (isinstance(month, str) and MONTH.fullmatch(month)):
        return None
    for item in items:
        if doc_problem(item) is not None or item['app'] != app or item['seq'] > seq:
            return None
    return index


def read_folder(app, index_text, logs):
    """§4: `logs` maps a month file name to its text. Returns the latest version of each id (deleted ones too),
    sorted by id, with how many lines were skipped as invalid and how many same-rev conflicts were seen."""
    latest, invalid, conflicts = {}, 0, 0
    index = index_ok(app, index_text) if index_text is not None else None
    from_seq, from_month = 0, None
    if index is not None:
        for item in index['items']:
            latest[item['id']] = item
        from_seq, from_month = index['seq'], index['log_month']
    for name in sorted(n for n in logs if listed_month(n)):
        if from_month is not None and name[:7] < from_month:
            continue
        for line in logs[name].split('\n'):
            if line == '':
                continue
            if problem(line) is not None:
                invalid += 1
                continue
            doc = load(line)
            if doc['app'] != app:
                invalid += 1
                continue
            if doc['seq'] <= from_seq:
                continue
            seen = latest.get(doc['id'])
            if seen is None or doc['rev'] > seen['rev']:
                latest[doc['id']] = doc
            elif doc['rev'] == seen['rev']:
                if doc != seen:
                    conflicts += 1
                if doc['seq'] > seen['seq']:
                    latest[doc['id']] = doc
    return {'items': [latest[k] for k in sorted(latest)], 'invalid': invalid, 'conflicts': conflicts}


# --- §5 joining folders and annotations ---------------------------------------------------------------------

def resolve(folders):
    """§5: `folders` maps an app to its latest versions (read_folder's items). Returns the view of every visible
    element that is not an annotation, sorted by (app, id)."""
    items = {(doc['app'], doc['id']): doc for docs in folders.values() for doc in docs}
    notes = {}
    for key, doc in items.items():
        if doc['kind'] != 'annotation' or doc['deleted']:
            continue
        target = next(r['target'] for r in doc['refs'] if r['rel'] == 'annotates')
        notes.setdefault((target['app'], target['id']), []).append(doc)
    views = []
    for key in sorted(items):
        doc = items[key]
        if doc['deleted'] or doc['kind'] == 'annotation':
            continue
        view = {'app': doc['app'], 'id': doc['id'], 'kind': doc['kind'], 'title': doc.get('title'),
                'tags': list(doc.get('tags') or []), 'done': False, 'pinned': False, 'project': None,
                'annotated_by': []}
        for note in sorted(notes.get(key, []), key=lambda n: (instant(n['updated_at']), n['app'], n['id'])):
            changes = note['body']['set']
            for field in ('title', 'done', 'pinned', 'project'):
                if field in changes:
                    view[field] = changes[field]
            removed = set(changes.get('tags_remove', []))
            view['tags'] = [t for t in view['tags'] if t not in removed]
            for tag in changes.get('tags_add', []):
                if tag not in view['tags']:
                    view['tags'].append(tag)
            view['annotated_by'].append({'app': note['app'], 'id': note['id']})
        views.append(view)
    return views


# --- the examples -------------------------------------------------------------------------------------------

APP_A = 'example-app'
APP_B = 'organizer'
DEVICE = '6f0c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f'
NOTE_ID = '3f1c9a2e-7b4d-4e8f-9a1b-2c3d4e5f6a7b'
LINK_ID = '0a9b8c7d-6e5f-4a3b-8c1d-0e9f8a7b6c5d'
SOUND_ID = '5d4c3b2a-1f0e-4d9c-ab7a-6f5e4d3c2b1a'
IDEA_ID = '7e6d5c4b-3a29-4180-9f7e-6d5c4b3a2918'
ANN_ID = 'c1d2e3f4-a5b6-4c7d-8e9f-a0b1c2d3e4f5'
ANN2_ID = 'd2e3f4a5-b6c7-4d8e-9fa0-b1c2d3e4f5a6'
SESSION = 'ded6fcd1-7019-42e1-835e-c25896147a7f'
SHA = '9b2c' + '0' * 60
PAD = '@PAD@'


def note(**changes):
    value = {
        'contract': CONTRACT, 'id': NOTE_ID, 'app': APP_A, 'kind': 'note', 'rev': 1, 'seq': 1,
        'created_at': '2026-12-13T18:02:11.204Z', 'updated_at': '2026-12-13T18:02:11.204Z',
        'device_id': DEVICE, 'profile_id': 'e64', 'deleted': False, 'privacy': 'personal',
        'title': None, 'text': 'Claude, en el grabador revisa por qué la escena tarda en abrir', 'language': 'es',
        'tags': [], 'links': [],
        'files': [{'role': 'audio', 'path': '/Users/ana/Movies/Example/Notes/3f1c9a2e/audio.m4a', 'sha256': SHA,
                   'bytes': 48213}],
        'refs': [{'rel': 'during', 'target': {'app': APP_A, 'kind': 'session', 'id': SESSION}, 't_us': 812400000}],
        'source': {'trigger': 'midi', 'command': 'notes.capture'},
        'body': {'input': 'voice', 'duration_s': 6.4,
                 'transcript': {'model': 'apple-speech', 'revision': None, 'final': True}},
    }
    value.update(changes)
    return value


def link(**changes):
    value = {
        'contract': CONTRACT, 'id': LINK_ID, 'app': APP_B, 'kind': 'link', 'rev': 1, 'seq': 1,
        'created_at': '2026-12-12T09:00:00Z', 'updated_at': '2026-12-12T09:00:00Z',
        'deleted': False, 'privacy': 'personal', 'title': 'Open ASR Leaderboard', 'tags': ['asr'],
        'body': {'url': 'https://huggingface.co/spaces/hf-audio/open_asr_leaderboard', 'favorite': True},
    }
    value.update(changes)
    return value


def sound(**changes):
    value = {
        'contract': CONTRACT, 'id': SOUND_ID, 'app': APP_A, 'kind': 'sound', 'rev': 1, 'seq': 2,
        'created_at': '2026-12-13T18:05:00Z', 'updated_at': '2026-12-13T18:05:00Z',
        'deleted': False, 'privacy': 'personal', 'title': 'Aplauso', 'tags': ['sfx'],
        'files': [{'role': 'audio', 'path': '/Users/ana/Movies/Example/Samples/aplauso.wav', 'sha256': SHA,
                   'bytes': 1323044}],
        'body': {'duration_s': 7.5, 'channels': 2, 'sample_rate': 44100, 'gain': -3.0, 'mode': 'once',
                 'legacy_id': 'aplauso-1'},
    }
    value.update(changes)
    return value


def annotation(ann_id=ANN_ID, seq=2, updated='2026-12-13T19:00:00Z', target=(APP_A, NOTE_ID, 'note'), **changes):
    value = {
        'contract': CONTRACT, 'id': ann_id, 'app': APP_B, 'kind': 'annotation', 'rev': 1, 'seq': seq,
        'created_at': updated, 'updated_at': updated, 'deleted': False, 'privacy': 'personal',
        'refs': [{'rel': 'annotates', 'target': {'app': target[0], 'kind': target[2], 'id': target[1]}}],
        'body': {'set': {'done': True, 'tags_add': ['revisar']}},
    }
    value.update(changes)
    return value


def deleted(doc, rev, seq, updated):
    return {**{k: doc[k] for k in ('contract', 'id', 'app', 'kind', 'created_at', 'privacy')},
            'rev': rev, 'seq': seq, 'updated_at': updated, 'deleted': True, 'body': {}}


def text(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


def without(doc, key):
    return {k: v for k, v in doc.items() if k != key}


def build():
    folders = [{'platform': p, 'env': env, 'qa_root': qa, 'dir': items_dir(p, env, qa)} for p, env, qa in [
        ('macos', {'HOME': '/Users/ana'}, None),
        ('windows', {'LOCALAPPDATA': 'C:\\Users\\ana\\AppData\\Local'}, None),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_ITEMS_DIR': '/tmp/qa/items'}, None),
        ('macos', {'HOME': '/Users/ana', 'NU9VE_ITEMS_DIR': 'qa/items'}, None),
        ('macos', {'HOME': '/Users/ana'}, '/tmp/qa-root'),
        ('macos', {}, None),
    ]]
    assert folders[3]['dir'] is None and folders[5]['dir'] is None

    names = ([{'name': n, 'kind': 'app', 'listed': listed_app(n)}
              for n in ['example-app', 'organizer', 'Example', '.example-app', 'x' * 33, '9app']]
             + [{'name': n, 'kind': 'month', 'listed': listed_month(n)}
                for n in ['2026-12.ndjson', '2026-13.ndjson', '2026-1.ndjson', '2026-12.ndjson.tmp', '2026-12.json']])

    records = []

    def record(name, body, want, pad=0):
        value = body if isinstance(body, str) else text(body)
        # A long text goes as a PAD marker and how many times to repeat 'a' there, to keep the file small.
        got = problem(value.replace(PAD, 'a' * pad))
        assert got == want, (name, got, want)
        records.append({'name': name, 'text': value, 'pad': pad, 'problem': got})

    record('a voice note while recording', note(), None)
    record('a typed note, minimal', {k: note()[k] for k in REQUIRED} | {'body': {'input': 'typed'}}, None)
    record('a link', link(), None)
    record('a sound with its audio file', sound(), None)
    record('an idea', note(id=IDEA_ID, kind='idea', files=[], refs=[], source=None, body={}), None)
    record('an annotation', annotation(), None)
    record("an app's own kind", note(kind='x-example-app.marker', body={'anything': [1, 2]}), None)
    record('unknown fields are ignored', note(extra={'future': True}), None)
    record('a deleted version', deleted(note(), 2, 3, '2026-12-13T20:00:00Z'), None)
    record('nine decimals in a time', note(updated_at='2026-12-13T18:02:11.204000001Z'), None)
    record('too large', note(text=PAD), 'too_large', pad=MAX_LINE)
    record('a text at its limit', note(text=PAD), None, pad=MAX_TEXT)
    record('a text over its limit', note(text=PAD), 'bad_text', pad=MAX_TEXT + 1)
    record('a BOM', '\ufeff' + text(note()), 'bom')
    record('not JSON', '{"contract":', 'not_json')
    record('NaN is not JSON', text(note()).replace('6.4', 'NaN'), 'not_json')
    record('not an object', '[]', 'not_object')
    record('no id', without(note(), 'id'), 'missing_id')
    record('no body', without(note(), 'body'), 'missing_body')
    record('another major', note(contract='nu9ve-items/2'), 'unknown_contract')
    record('an uppercase id', note(id=NOTE_ID.upper()), 'bad_id')
    record('a UUID that is not version 4', note(id='3f1c9a2e-7b4d-1e8f-9a1b-2c3d4e5f6a7b'), 'bad_id')
    record('a bad app', note(app='Example'), 'bad_app')
    record('an unknown kind', note(kind='memo'), 'bad_kind')
    record('rev 0', note(rev=0), 'bad_rev')
    record('rev as a float', text(note()).replace('"rev":1', '"rev":1.0'), 'bad_rev')
    record('seq as a string', note(seq='1'), 'bad_seq')
    record('a time without Z', note(created_at='2026-12-13T18:02:11'), 'bad_time')
    record('February 30', note(created_at='2026-02-30T00:00:00Z'), 'bad_time')
    record('ten decimals', note(updated_at='2026-12-13T18:02:11.2040000000Z'), 'bad_time')
    record('updated before created', note(updated_at='2026-12-13T18:02:11.2Z'), 'bad_time_order')
    record('a bad device id', note(device_id='M1'), 'bad_device_id')
    record('a bad profile id', note(profile_id='E64'), 'bad_profile_id')
    record('deleted as a string', note(deleted='false'), 'bad_deleted')
    record('an unknown privacy', note(privacy='private'), 'bad_privacy')
    record('a control character in the title', note(title='a\u0007b'), 'bad_title')
    record('an empty title', note(title=''), 'bad_title')
    record('a control character in the text', note(text='a\u0000b'), 'bad_text')
    record('lines and tabs in the text are fine', note(text='uno\ndos\tthree\r\n'), None)
    record('a bad language', note(language='ES'), 'bad_language')
    record('a repeated tag', note(tags=['a', 'a']), 'bad_tags')
    record('tags as a string', note(tags='a'), 'bad_tags')
    record('a link that is not http', note(links=['ftp://example.com/x']), 'bad_links')
    record('a link with a space', note(links=['https://example.com/a b']), 'bad_links')
    record('a relative file path', note(files=[{'role': 'audio', 'path': 'Notes/a.m4a', 'sha256': None,
                                                'bytes': None}]), 'bad_files')
    record('a file path with ..', note(files=[{'role': 'audio', 'path': '/Users/ana/../bob/a.m4a',
                                               'sha256': None, 'bytes': None}]), 'bad_files')
    record('a Windows file path', note(files=[{'role': 'audio', 'path': 'C:\\Users\\ana\\a.m4a', 'sha256': None,
                                               'bytes': None}]), None)
    record('an uppercase sha256', note(files=[{'role': 'audio', 'path': '/a.m4a', 'sha256': SHA.upper(),
                                               'bytes': 1}]), 'bad_files')
    record('an unknown rel', note(refs=[{'rel': 'likes', 'target': {'app': APP_A, 'kind': 'note', 'id': 'x'}}]),
           'bad_refs')
    record('t_us without during', note(refs=[{'rel': 'about', 'target': {'app': APP_A, 'kind': 'session',
                                                                         'id': SESSION}, 't_us': 5}]), 'bad_refs')
    record('an unknown trigger', note(source={'trigger': 'telepathy'}), 'bad_source')
    record('a bad command id', note(source={'trigger': 'midi', 'command': 'Notes'}), 'bad_source')
    record('a note without input', note(body={'duration_s': 1}), 'bad_body')
    record('a transcript without model', note(body={'input': 'voice', 'transcript': {'final': True}}), 'bad_body')
    record('a link without url', link(body={'favorite': True}), 'bad_body')
    record('a sound without its audio sha256', sound(files=[{'role': 'audio', 'path': '/a.wav', 'sha256': None,
                                                             'bytes': None}]), 'bad_body')
    record('a sound with 0 channels', sound(body={'duration_s': 1, 'channels': 0, 'sample_rate': 44100}), 'bad_body')
    record('an annotation with nothing to set', annotation(body={'set': {}}), 'bad_body')
    record('an annotation without annotates', annotation(refs=[]), 'bad_body')
    record('an annotation with two annotates', annotation(refs=annotation()['refs'] * 2), 'bad_body')
    record('a deleted version with text', {**deleted(note(), 2, 3, '2026-12-13T20:00:00Z'), 'text': 'still here'},
           'deleted_with_content')

    nexts = []
    for name, last, last_seq, new, want in [
        ('the first version', None, 0, note(), None),
        ('the first version in a folder with lines', None, 5, note(seq=6), None),
        ('a new version', note(), 1, note(rev=2, seq=2, updated_at='2026-12-13T18:03:00Z'), None),
        ('a new item must start at rev 1', None, 0, note(rev=2), 'bad_rev'),
        ('a skipped rev', note(), 1, note(rev=3, seq=2), 'bad_rev'),
        ('the kind cannot change', note(), 1, note(rev=2, seq=2, kind='idea', body={}), 'kind_changed'),
        ('created_at cannot change', note(), 1, note(rev=2, seq=2, created_at='2026-12-13T18:02:12Z',
                                                    updated_at='2026-12-13T18:02:12Z'), 'created_at_changed'),
        ('a skipped seq', note(), 1, note(rev=2, seq=3), 'bad_seq'),
        ('a deleted item does not come back', deleted(note(), 2, 2, '2026-12-13T20:00:00Z'), 2,
         note(rev=3, seq=3), 'deleted_item'),
    ]:
        assert doc_problem(new) is None, name
        got = next_problem(last, last_seq, new)
        assert got == want, (name, got)
        nexts.append({'name': name, 'last': last, 'last_seq': last_seq, 'new': new, 'problem': got})

    def lines(*docs):
        return ''.join(text(d) + '\n' for d in docs)

    v1 = note()
    v2 = note(rev=2, seq=3, updated_at='2026-12-13T18:02:40.880Z', text='Claude, en el grabador revisa por qué tarda')
    s1 = sound()
    d3 = deleted(note(), 3, 5, '2026-12-14T10:00:00Z')
    other = note(id=IDEA_ID, kind='idea', seq=4, files=[], refs=[], source=None, body={})
    index_at_2 = text({'contract': CONTRACT, 'app': APP_A, 'seq': 2, 'log_month': '2026-12',
                       'items': [v1, s1]})
    reads = []
    for name, index, logs in [
        ('only the log', None, {'2026-12.ndjson': lines(v1, s1, v2)}),
        ('the index and the tail', index_at_2, {'2026-12.ndjson': lines(v1, s1, v2)}),
        ('an old month before the index is not read', index_at_2,
         {'2026-11.ndjson': 'not even json\n', '2026-12.ndjson': lines(v1, s1, v2)}),
        ('the tail goes on in the next month', index_at_2,
         {'2026-12.ndjson': lines(v1, s1, v2, other), '2027-01.ndjson': lines(d3)}),
        ('an invalid line is skipped and counted', None, {'2026-12.ndjson': lines(v1) + '{"oops"\n' + lines(s1)}),
        ('a line of another app is skipped', None, {'2026-12.ndjson': lines(v1, link(seq=2))}),
        ('a same-rev conflict keeps the higher seq', None,
         {'2026-12.ndjson': lines(v1, note(seq=2, text='otra cosa'))}),
        ('an index of another app is discarded', text({'contract': CONTRACT, 'app': APP_B, 'seq': 2,
                                                       'log_month': '2026-12', 'items': []}),
         {'2026-12.ndjson': lines(v1, s1)}),
        ('an index with an invalid item is discarded', text({'contract': CONTRACT, 'app': APP_A, 'seq': 1,
                                                             'log_month': '2026-12', 'items': [note(rev=0)]}),
         {'2026-12.ndjson': lines(v1, s1)}),
        ('an empty index', text({'contract': CONTRACT, 'app': APP_A, 'seq': 0, 'log_month': None, 'items': []}),
         {'2026-12.ndjson': lines(v1)}),
        ('files that are not months are ignored', None, {'2026-12.ndjson': lines(v1), 'notes.json': '{}'}),
    ]:
        got = read_folder(APP_A, index, logs)
        reads.append({'name': name, 'app': APP_A, 'index': index, 'logs': logs,
                      'items': [{'id': d['id'], 'rev': d['rev'], 'seq': d['seq'], 'deleted': d['deleted']}
                                for d in got['items']],
                      'invalid': got['invalid'], 'conflicts': got['conflicts']})
    by = {r['name']: r for r in reads}
    assert by['only the log']['items'] == by['the index and the tail']['items']
    assert by['the tail goes on in the next month']['items'][0]['deleted'] is True
    assert by['an invalid line is skipped and counted']['invalid'] == 1
    assert by['a same-rev conflict keeps the higher seq']['conflicts'] == 1

    a_items = [v2, s1]
    later = annotation(ANN2_ID, 3, '2026-12-13T21:00:00Z',
                       body={'set': {'done': False, 'project': 'escena', 'tags_add': ['voz'],
                                     'tags_remove': ['revisar']}})
    resolves = []
    for name, folders_in in [
        ('no annotations', {APP_A: a_items, APP_B: [link()]}),
        ('an annotation from another app', {APP_A: a_items, APP_B: [link(), annotation()]}),
        ('two annotations apply in time order', {APP_A: a_items, APP_B: [link(), later, annotation()]}),
        ('a deleted annotation does not apply', {APP_A: a_items,
                                                 APP_B: [link(), deleted(annotation(), 2, 3, '2026-12-13T19:30:00Z')]}),
        ('an annotation to a deleted item is kept but shows nothing',
         {APP_A: [d3, s1], APP_B: [annotation()]}),
        ('an annotation to something not seen yet', {APP_A: [s1], APP_B: [annotation()]}),
        ('an annotation of an annotation is ignored',
         {APP_A: a_items, APP_B: [annotation(),
                                  annotation(ANN2_ID, 3, target=(APP_B, ANN_ID, 'annotation'),
                                             body={'set': {'pinned': True}})]}),
        ('the same id in two apps is two items', {APP_A: [v2], APP_B: [link(id=NOTE_ID)]}),
    ]:
        resolves.append({'name': name, 'folders': folders_in, 'views': resolve(folders_in)})
    by = {r['name']: r['views'] for r in resolves}
    two = next(v for v in by['two annotations apply in time order'] if v['id'] == NOTE_ID)
    assert two['done'] is False and two['project'] == 'escena' and two['tags'] == ['voz']
    assert len(by['the same id in two apps is two items']) == 2

    document = {
        'contract': 'contracts/nu9ve-items-v1.md',
        'regenerate': 'python3 -I scripts/items-examples.py',
        'note': ('folders: §1, qa_root is the app\'s QA root or null; names: which app folders and month files are '
                 'listed (§1); records: problem null means valid (§2.5), with every PAD marker in text replaced by pad times \'a\' first; next: whether a writer may append new after '
                 'last, the latest version of the same id, in a folder whose last line has last_seq (§3); reads: one '
                 'folder from its index text (or null) and its month files, as the latest version of each id with '
                 'the invalid lines and the same-rev conflicts (§4); resolves: the views of several folders with '
                 'their annotations (§5).'),
        'folders': folders,
        'names': names,
        'records': records,
        'next': nexts,
        'reads': reads,
        'resolves': resolves,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    body = build()
    if sys.argv[1:] == ['--check']:
        if OUT.read_text(encoding='utf-8') != body:
            print(f'{OUT} is not what scripts/items-examples.py writes; run it.', file=sys.stderr)
            sys.exit(1)
        print(f'{OUT.name} is up to date.')
        return
    OUT.write_text(body, encoding='utf-8')
    print(f'Wrote {OUT}.')


if __name__ == '__main__':
    main()
