#!/usr/bin/env python3
"""Tests of nu9ve_dmg.py: the description, the readable names, the .DS_Store read back by a second reader and, on
macOS, a real image with a throwaway app, mounted out of sight. No Finder window opens."""
import importlib.util
import json
import os
import plistlib
import struct
import subprocess
import sys
import tempfile
import unicodedata
import zlib
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
failures = []


def load(name):
    spec = importlib.util.spec_from_file_location(name, str(HERE / (name + '.py')))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


dmg = load('nu9ve_dmg')


def check(name, got, wanted):
    if got != wanted:
        failures.append('%s: got %r, wanted %r' % (name, got, wanted))


def refused(name, words, call):
    try:
        call()
    except dmg.WindowError as error:
        check(name, words in str(error), True)
    else:
        failures.append(name + ': accepted')


def png(path, width, height, color, method=0):
    """A flat RGB picture, its rows filtered with `method` (0 to 4)."""
    rows, before = b'', bytes(width * 3)
    line = bytes(color) * width
    for _ in range(height):
        out = bytearray()
        for i, value in enumerate(line):
            left, up = (line[i - 3] if i >= 3 else 0), before[i]
            corner = before[i - 3] if i >= 3 else 0
            p = left + up - corner
            nearest = min((abs(p - left), 0, left), (abs(p - up), 1, up), (abs(p - corner), 2, corner))[2]
            out.append((value - (0, left, up, (left + up) >> 1, nearest)[method]) & 255)
        rows += bytes([method]) + bytes(out)
        before = line

    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
    Path(path).write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0))
                           + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b''))


GOOD = {'background': 'fondo@2x.png', 'size': [400, 300], 'icon': 96, 'text': 13, 'app': [110, 130],
        'applications': [290, 130]}
PLATE = (0xd6, 0x33, 0x6f)


def folder(root, name, color=PLATE, without=(), **changes):
    where = Path(root) / name
    where.mkdir()
    given = {key: value for key, value in {**GOOD, **changes}.items() if key not in without}
    (where / 'window.json').write_text(json.dumps(given))
    png(where / 'fondo@2x.png', 800, 600, color)
    return where


def descriptions(root):
    window, found = dmg.check(folder(root, 'good'))
    check('size', window['size'], (400, 300))
    check('a middle tone reads in black and in white', all(v > 4.5 for v in found.values()), True)
    window, found = dmg.check(folder(root, 'alone', without=['applications']))
    check('the app alone', (window['applications'], sorted(found)), (None, ['app']))
    refused('no app', 'exactly', lambda: dmg.load(folder(root, 'empty', without=['app'])))
    refused('a null is not «without»', 'whole numbers', lambda: dmg.load(folder(root, 'null', applications=None)))
    for method in (1, 2, 3, 4):
        small = Path(root) / ('filter%d.png' % method)
        png(small, 40, 30, PLATE, method)
        check('png filter %d' % method, dmg.pixels(small)[3][29], bytearray(PLATE * 40))
    refused('black', 'hard to read', lambda: dmg.check(folder(root, 'black', color=(10, 10, 10))))
    refused('white', 'hard to read', lambda: dmg.check(folder(root, 'white', color=(250, 250, 250))))
    refused('size does not match', 'twice the size', lambda: dmg.load(folder(root, 'other', size=[500, 300])))
    refused('icon outside', 'outside', lambda: dmg.load(folder(root, 'outside', app=[500, 130])))
    refused('name outside', 'does not fit', lambda: dmg.check(folder(root, 'low', app=[110, 280])))
    refused('a path', 'next to', lambda: dmg.load(folder(root, 'path', background='../fondo@2x.png')))
    refused('a true', 'whole numbers', lambda: dmg.load(folder(root, 'bool', app=[True, 130])))
    refused('an extra key', 'exactly', lambda: dmg.load(folder(root, 'extra', music='x')))
    refused('no folder', 'no readable', lambda: dmg.load(Path(root) / 'nothing'))


def read_store(data):
    """Another reader of the same format: it walks the table, the free lists and the page."""
    magic, start, size, again = struct.unpack('>4sIII', data[4:20])
    check('header', (struct.unpack('>I', data[:4])[0], magic, start == again), (1, b'Bud1', True))
    root = data[4 + start:4 + start + size]
    count, = struct.unpack('>I', root[:4])
    blocks = [(v & ~31, 1 << (v & 31)) for v in struct.unpack('>%dI' % count, root[8:8 + 4 * count])]
    at = 8 + 1024
    check('one tree', root[at:at + 13], struct.pack('>IB4sI', 1, 4, b'DSDB', 1))
    at += 13
    spans = [(0, 32)] + [(a, s) for a, s in blocks]
    for width in range(32):
        many, = struct.unpack('>I', root[at:at + 4])
        at += 4
        for address in struct.unpack('>%dI' % many, root[at:at + 4 * many]):
            spans.append((address, 1 << width))
        at += 4 * many
    end = 0
    for address, length in sorted(spans):
        check('no gap and no overlap at %#x' % address, address, end)
        end = address + length
    check('the whole space', end, 1 << 31)
    node, levels, records, nodes, page = struct.unpack('>5I', data[4 + blocks[1][0]:4 + blocks[1][0] + 20])
    check('tree', (node, levels, nodes, page), (2, 0, 1, 4096))
    body = data[4 + blocks[2][0]:4 + blocks[2][0] + 4096]
    check('leaf', struct.unpack('>II', body[:8]), (0, records))
    at, found = 8, []
    for _ in range(records):
        length, = struct.unpack('>I', body[at:at + 4])
        name = body[at + 4:at + 4 + 2 * length].decode('utf-16-be')
        at += 4 + 2 * length
        code, kind = body[at:at + 4], body[at + 4:at + 8]
        at += 8
        if kind == b'blob':
            size, = struct.unpack('>I', body[at:at + 4])
            value = body[at + 4:at + 4 + size]
            at += 4 + size
        else:
            value = body[at:at + 4]
            at += 4
        found.append((name, code, value))
    return found


def stores(root):
    window = dmg.load(folder(root, 'store'))
    records = read_store(dmg.ds_store(dmg.window_records(window, 'Una Ñ.app', b'alias')))
    check('sorted', [(r[0].lower(), r[1]) for r in records], sorted((r[0].lower(), r[1]) for r in records))
    by = {(name, code): value for name, code, value in records}
    check('the app goes at its place', struct.unpack('>II', by[('Una Ñ.app', b'Iloc')][:8]), (110, 130))
    check('Applications too', struct.unpack('>II', by[('Applications', b'Iloc')][:8]), (290, 130))
    alone = dmg.load(folder(root, 'store-alone', without=['applications']))
    names = {r[0] for r in read_store(dmg.ds_store(dmg.window_records(alone, 'Una Ñ.app', b'alias')))}
    check('no place for a link that is not there', ('Una Ñ.app' in names, 'Applications' in names), (True, False))
    icons = plistlib.loads(by[('.', b'icvp')])
    check('icon view', (icons['backgroundType'], icons['backgroundImageAlias'], icons['iconSize']), (2, b'alias', 96.0))
    check('window', plistlib.loads(by[('.', b'bwsp')])['WindowBounds'], '{{200, 200}, {400, 332}}')
    refused('too much for a page', 'one page', lambda: dmg.ds_store([('.', b'icvp', b'blob', b'x' * 5000)]))
    record = dmg.alias('Una app', 1, '.background.tiff', 20, 2)
    check('alias length', struct.unpack('>hh', record[4:8]), (len(record), 2))


def app(root, shown=None):
    where = Path(root) / 'QA.app'
    (where / 'Contents/MacOS').mkdir(parents=True)
    (where / 'Contents/Resources').mkdir()
    (where / 'Contents/Resources/QA.icns').write_bytes(b'icns')
    (where / 'Contents/MacOS/QA').write_bytes(b'x')
    with open(where / 'Contents/Info.plist', 'wb') as handle:
        plistlib.dump({'CFBundleIconFile': 'QA', **({'CFBundleName': shown} if shown else {})}, handle)
    return where


def alone(root, built):
    """The image of an app that installs itself: nothing to drag it to."""
    out, mount = Path(root) / 'alone.dmg', Path(root) / 'mount-alone'
    mount.mkdir()
    dmg.build(built, out, folder(root, 'real-alone', without=['applications']))
    subprocess.run(['/usr/bin/hdiutil', 'attach', '-quiet', '-readonly', '-nobrowse', '-noautoopen', '-mountpoint',
                    str(mount), str(out)], check=True)
    try:
        check('only the app is seen', [n for n in sorted(os.listdir(str(mount))) if not n.startswith('.')], ['QA.app'])
    finally:
        subprocess.run(['/usr/bin/hdiutil', 'detach', '-quiet', str(mount)], check=True)


def real(root, shown=None):
    """The image itself; macOS resolves the alias of the picture to the picture."""
    out, mount = Path(root) / 'QA.dmg', Path(root) / 'mount'
    mount.mkdir()
    built = app(root, shown)
    alone(root, built)
    dmg.build(built, out, folder(root, 'real'))
    subprocess.run(['/usr/bin/hdiutil', 'attach', '-quiet', '-readonly', '-nobrowse', '-noautoopen', '-mountpoint',
                    str(mount), str(out)], check=True)
    try:
        check('contents', {'QA.app', 'Applications', '.DS_Store', '.background.tiff', '.VolumeIcon.icns'}
              <= set(os.listdir(str(mount))), True)
        given = subprocess.run(['/usr/sbin/diskutil', 'info', '-plist', str(mount)], capture_output=True, check=True)
        check('name of the disk', unicodedata.normalize('NFC', plistlib.loads(given.stdout)['VolumeName']), shown or 'QA')
        check('link', os.readlink(str(mount / 'Applications')), '/Applications')
        shown = subprocess.run(['/usr/bin/tiffutil', '-info', str(mount / '.background.tiff')], capture_output=True, text=True)
        check('both sizes', [w in shown.stdout + shown.stderr for w in ('Image Width: 400', 'Image Width: 800')], [True] * 2)
        records = read_store((mount / '.DS_Store').read_bytes())
        icons = plistlib.loads({(r[0], r[1]): r[2] for r in records}[('.', b'icvp')])
        record = Path(root) / 'alias'
        record.write_bytes(icons['backgroundImageAlias'])
        script = '''ObjC.import("Foundation"); function run(a) {
            const data = $.NSData.dataWithContentsOfFile(a[0]);
            const mark = $.CFURLCreateBookmarkDataFromAliasRecord($(), data);
            const url = $.NSURL.URLByResolvingBookmarkDataOptionsRelativeToURLBookmarkDataIsStaleError(
                ObjC.castRefToObject(mark), 256 | 512, $(), null, null);
            return ObjC.unwrap(url.path); }'''
        found = subprocess.run(['/usr/bin/osascript', '-l', 'JavaScript', '-e', script, str(record)],
                               capture_output=True, text=True)
        check('macOS finds the picture', os.path.realpath(found.stdout.strip() or found.stderr),
              os.path.realpath(str(mount / '.background.tiff')))
    finally:
        subprocess.run(['/usr/bin/hdiutil', 'detach', '-quiet', str(mount)], check=True)


with tempfile.TemporaryDirectory(prefix='nu9ve-dmg-test-') as temporary:
    descriptions(temporary)
    stores(temporary)
    if sys.platform == 'darwin':
        for number, shown in enumerate((None, 'nüün', 'Kyū')):
            place = Path(temporary) / str(number)
            place.mkdir()
            real(place, shown)
if failures:
    sys.exit('\n'.join(['nu9ve_dmg:'] + failures))
print('nu9ve_dmg: all cases pass')
