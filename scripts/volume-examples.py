#!/usr/bin/env python3
"""Writes data/volume-examples-v1.json, the examples of contracts/nu9ve-volume-v1.md.

Markers and indexes go as JSON *text*, so each language reads them with its own parser. The functions below are
a reference of the contract (marker, who may create it with which role, the state an observer gives a mounted
volume, app folder names and the per-app index); writing the file runs every example through them, so an example
that contradicts the contract is never written. Indexes are catalogs of nu9ve-data-v1, checked with the reference
in scripts/data-examples.py.

    python3 -I scripts/volume-examples.py          rewrite the file
    python3 -I scripts/volume-examples.py --check  fail if the file is not what this script writes
"""

import importlib.util
import json
import re
import sys
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / 'data' / 'volume-examples-v1.json'
UUID4 = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
ROLES = ('archive', 'work', 'other')
OS = ('macos', 'windows', 'linux')
KINDS = ('apfs', 'hfsplus', 'exfat', 'fat32', 'ntfs', 'ext4', 'other')
MAX_MARKER = 16 * 1024
MAX_INDEX = 8 * 1024 * 1024


def data_reference():
    spec = importlib.util.spec_from_file_location('data_examples', HERE / 'data-examples.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


DATA = data_reference()


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def text_ok(value, longest):
    return (isinstance(value, str) and 1 <= len(value) <= longest
            and not any(unicodedata.category(c) == 'Cc' for c in value))


def marker_problem(text):
    """§1: None when the marker is valid, otherwise why not."""
    if len(text.encode('utf-8')) > MAX_MARKER:
        return 'too_large'
    if text.startswith('﻿'):
        return 'bom'
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    kinds = {'contract': str, 'volume_id': str, 'role': str, 'label': str, 'registered_at': str,
             'registered_by': dict, 'fs': dict}
    for name, kind in kinds.items():
        if name not in value:
            return 'missing_field'
        if not isinstance(value[name], kind):
            return 'wrong_type'
    if value['contract'] != 'nu9ve-volume/1':
        return 'unknown_contract'
    if not UUID4.fullmatch(value['volume_id']):
        return 'bad_volume_id'
    if value['role'] not in ROLES:
        return 'bad_role'
    if not text_ok(value['label'], 64):
        return 'bad_label'
    if not RFC3339_UTC.fullmatch(value['registered_at']):
        return 'bad_time'
    by = value['registered_by']
    if not (isinstance(by.get('device_id'), str) and UUID4.fullmatch(by['device_id'])
            and isinstance(by.get('app'), str) and APP.fullmatch(by['app'])):
        return 'bad_registered_by'
    fs = value['fs']
    if fs.get('os') not in OS or fs.get('kind') not in KINDS or not text_ok(fs.get('serial'), 128):
        return 'bad_fs'
    if 'role_changed_at' in value and not (isinstance(value['role_changed_at'], str)
                                           and RFC3339_UTC.fullmatch(value['role_changed_at'])):
        return 'bad_time'
    if 'previous_volume_id' in value:
        previous = value['previous_volume_id']
        if not (isinstance(previous, str) and UUID4.fullmatch(previous)) or previous == value['volume_id']:
            return 'bad_previous_volume_id'
    return None


def may_register(app, role):
    """§2: only nüün registers a disk as archive."""
    return role in ROLES and (role != 'archive' or app == 'nuun')


def volume_state(volume, others, os_name, remembered):
    """§5. volume: {readable, marker (text or None), serial (or None)}; others: volume_ids mounted at the same
    time on this machine; remembered: {os: serial} this observer keeps for this volume_id (§4)."""
    if not volume['readable']:
        return 'unreadable'
    if volume['marker'] is None:
        return 'unmarked'
    if marker_problem(volume['marker']):
        return 'invalid'
    marker = load(volume['marker'])
    if marker['volume_id'] in others:
        return 'duplicate'
    serial = volume['serial']
    if serial is None:
        return 'unverified'
    if os_name in remembered:
        return 'ok' if remembered[os_name] == serial else 'suspect'
    if marker['fs']['os'] == os_name:
        return 'ok' if marker['fs']['serial'] == serial else 'suspect'
    return 'ok'


def app_folder_listed(name):
    """§8."""
    return APP.fullmatch(name) is not None


def index_problem(folder_app, volume_id, text):
    """§8: None when an app's index is valid, otherwise why not."""
    if len(text.encode('utf-8')) > MAX_INDEX:
        return 'too_large'
    problem = DATA.catalog_problem(folder_app, text)
    if problem:
        return problem
    value = load(text)
    if value['next_cursor'] is not None:
        return 'paged_index'
    return None


def build():
    volume_id = '2b7d4c1e-8f3a-4e6b-9c0d-1a2b3c4d5e6f'
    copy_id = '7e4a1b9c-2d3f-4a5b-8c6d-0e1f2a3b4c5d'
    device_id = '6f0c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f'

    def marker(**changes):
        value = {'contract': 'nu9ve-volume/1', 'volume_id': volume_id, 'role': 'archive', 'label': 'MEDIA501',
                 'registered_at': '2026-11-22T21:00:00Z',
                 'registered_by': {'device_id': device_id, 'app': 'nuun'},
                 'fs': {'os': 'macos', 'kind': 'exfat', 'serial': '5A1C-93F2'}}
        for key, val in changes.items():
            if val is None:
                value.pop(key, None)
            else:
                value[key] = val
        return json.dumps(value, ensure_ascii=False, separators=(',', ':'))

    work = marker(role='work', label='XSSD', registered_by={'device_id': device_id, 'app': 'atlas'},
                  fs={'os': 'macos', 'kind': 'apfs', 'serial': '4C1D8E2A-7B3F-4A60-9D1E-2F3A4B5C6D7E'})
    markers = [
        ('an archive registered by nüün on a Mac', marker(), None),
        ('a work disk registered by Atlas', work, None),
        ('registered on Windows', marker(fs={'os': 'windows', 'kind': 'exfat', 'serial': '5A1C-93F2'}), None),
        ('role changed by nüün', marker(role='work', role_changed_at='2026-11-23T10:00:00Z'), None),
        ('a disk registered as a copy', marker(volume_id=copy_id, previous_volume_id=volume_id), None),
        ('unknown fields are ignored', marker(note='SSD de 2 TB'), None),
        ('volume_id not a UUID 4', marker(volume_id='MEDIA501'), 'bad_volume_id'),
        ('unknown role', marker(role='backup'), 'bad_role'),
        ('empty label', marker(label=''), 'bad_label'),
        ('label longer than 64', marker(label='M' * 65), 'bad_label'),
        ('time with an offset', marker(registered_at='2026-11-22T14:00:00-07:00'), 'bad_time'),
        ('registered_by without device', marker(registered_by={'app': 'nuun'}), 'bad_registered_by'),
        ('registered_by with an upper-case app', marker(registered_by={'device_id': device_id, 'app': 'Nuun'}), 'bad_registered_by'),
        ('unknown file system', marker(fs={'os': 'macos', 'kind': 'zfs', 'serial': 'x'}), 'bad_fs'),
        ('empty serial', marker(fs={'os': 'macos', 'kind': 'apfs', 'serial': ''}), 'bad_fs'),
        ('fs from an unknown system', marker(fs={'os': 'ios', 'kind': 'apfs', 'serial': 'x'}), 'bad_fs'),
        ('previous is itself', marker(previous_volume_id=volume_id), 'bad_previous_volume_id'),
        ('role_changed_at not a time', marker(role_changed_at='ayer'), 'bad_time'),
        ('missing fs', marker(fs=None), 'missing_field'),
        ('fs as a string', marker(fs='exfat'), 'wrong_type'),
        ('other contract', marker(contract='nu9ve-volume/2'), 'unknown_contract'),
        ('not an object', '"MEDIA501"', 'not_object'),
        ('not JSON', '{', 'not_json'),
        ('larger than 16 KiB', marker(padding='x' * MAX_MARKER), 'too_large'),
        ('starts with a BOM', '﻿' + marker(), 'bom'),
    ]
    marker_cases = []
    for name, text, want in markers:
        got = marker_problem(text)
        assert got == want, (name, got)
        marker_cases.append({'name': name, 'text': text, 'problem': want})

    registering = []
    for app, role, want in (('nuun', 'archive', True), ('nuun', 'work', True), ('nove', 'work', True),
                            ('clipper', 'other', True), ('nove', 'archive', False), ('atlas', 'archive', False),
                            ('nuun', 'backup', False)):
        assert may_register(app, role) == want, (app, role)
        registering.append({'app': app, 'role': role, 'allowed': want})

    mac_serial = '5A1C-93F2'
    win_serial = '93F2-5A1C'

    def vol(text=marker(), serial=mac_serial, readable=True):
        return {'readable': readable, 'marker': text, 'serial': serial}

    scenarios = [
        ('same Mac, same serial', vol(), [], 'macos', {}, 'ok'),
        ('another Mac, never seen, same serial', vol(), [], 'macos', {}, 'ok'),
        ('files copied to a new disk: other serial on the same system', vol(serial='0B7E-11C4'), [], 'macos', {}, 'suspect'),
        ('first time on Windows: other format, accepted and remembered', vol(serial=win_serial), [], 'windows', {}, 'ok'),
        ('Windows again, same serial it remembers', vol(serial=win_serial), [], 'windows', {'windows': win_serial}, 'ok'),
        ('Windows again, another serial', vol(serial='0000-0001'), [], 'windows', {'windows': win_serial}, 'suspect'),
        ('the person said it is the same disk: remembered serial wins over the marker', vol(serial='0B7E-11C4'), [], 'macos', {'macos': '0B7E-11C4'}, 'ok'),
        ('no serial from the system', vol(serial=None), [], 'macos', {}, 'unverified'),
        ('two mounted with the same volume_id', vol(), [volume_id], 'macos', {}, 'duplicate'),
        ('no marker', vol(text=None), [], 'macos', {}, 'unmarked'),
        ('invalid marker', vol(text=marker(role='backup')), [], 'macos', {}, 'invalid'),
        ('HFS+ on Windows', vol(text=None, serial=None, readable=False), [], 'windows', {}, 'unreadable'),
    ]
    state_cases = []
    for name, volume, others, os_name, remembered, want in scenarios:
        got = volume_state(volume, others, os_name, remembered)
        assert got == want, (name, got)
        state_cases.append({'name': name, 'os': os_name, 'volume': volume, 'other_mounted': others,
                            'remembered': remembered, 'state': want})

    folders = []
    for name, want in (('nuun', True), ('atlas', True), ('my-app2', True), ('Nuun', False), ('2nove', False),
                       ('.tmp', False), ('nuun.json', False)):
        assert app_folder_listed(name) == want, name
        folders.append({'name': name, 'listed': want})

    def index(app='nuun', next_cursor=None, root_change=None):
        catalog = {
            'contract': 'nu9ve-data/1', 'app': app, 'generated_at': '2026-11-22T21:05:00Z',
            'projects': [{'project_key': 'subaereo', 'title': 'Subaéreo', 'parent_key': None, 'state': 'active'}],
            'roots': [{'id': 'media501-2026', 'label': 'MEDIA501 · 2026', 'state': 'ok',
                       'volume_id': volume_id, 'volume_path': '2026'}],
            'datasets': [{'id': 'project:subaereo:footage', 'owner': app, 'title': 'Subaéreo · tomas de dron',
                          'modality': 'media', 'privacy': 'restricted', 'storage': 'in_place',
                          'location': {'root_id': 'media501-2026', 'path': 'subaereo'},
                          'projects': [{'project_key': 'subaereo'}], 'state': 'unverified',
                          'updated_at': '2026-11-22T21:00:00Z'}],
            'next_cursor': next_cursor,
        }
        for key, val in (root_change or {}).items():
            if val is None:
                catalog['roots'][0].pop(key)
            else:
                catalog['roots'][0][key] = val
        return json.dumps(catalog, ensure_ascii=False, separators=(',', ':'))

    indexes = [
        ("nüün's index on MEDIA501", 'nuun', index(), None),
        ('a root on another disk is just a root', 'nuun', index(root_change={'volume_id': copy_id}), None),
        ('index of another app in this folder', 'nove', index(), 'app_mismatch'),
        ('an index is one document, not a page', 'nuun', index(next_cursor='p2'), 'paged_index'),
        ('a root with volume_id but no volume_path', 'nuun', index(root_change={'volume_path': None}), 'bad_root'),
    ]
    index_cases = []
    for name, folder_app, text, want in indexes:
        got = index_problem(folder_app, volume_id, text)
        assert got == want, (name, got)
        index_cases.append({'name': name, 'folder': folder_app, 'volume_id': volume_id, 'text': text, 'problem': want})

    document = {
        'contract': 'contracts/nu9ve-volume-v1.md',
        'regenerate': 'python3 -I scripts/volume-examples.py',
        'note': 'markers: problem null means valid (§1); registering: who may create a marker with a role (§2); '
                'states: what an observer gives a mounted volume (§5), serial null means the system gives none, '
                'remembered is what this observer keeps per system (§4); app_folders: §8; indexes: §8, checked as '
                'nu9ve-data-v1 catalogs.',
        'markers': marker_cases,
        'registering': registering,
        'states': state_cases,
        'app_folders': folders,
        'indexes': index_cases,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/volume-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
