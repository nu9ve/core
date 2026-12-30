#!/usr/bin/env python3
"""The window a person sees when a .dmg opens: the app's own picture with the app alone, for one that installs itself, or
with the app on one side and Applications on the other (practices §2.2). macOS shows only a still picture and icons there; the rest of the identity is in the picture.

    nu9ve_dmg.py <built.app> <out.dmg> --window <folder>     an unsigned image, to look at the window
    nu9ve_dmg.py --check <folder>                            the description and its picture, without building

The folder has a `window.json` and its picture:

    {"background": "window@2x.png", "size": [720, 460], "icon": 112, "text": 13,
     "app": [170, 210], "applications": [520, 210]}

- `size` is the picture in points, and the PNG is exactly twice that: the image carries both sizes. The window opens
  with that content, plus its title bar.
- `app` and `applications` are the centers of the two icons, in points from the top left. Without `applications` the
  image has no link to that folder: the app alone, to open it and let it install itself (Nu9veStage).
- Finder writes the name below each icon, in black or white as the person's appearance asks, and nothing here can
  choose. Under each name the picture must be readable with both: `--check` measures it (3:1 at least).

It writes the .DS_Store itself: no Finder window opens, no permission is asked, and nothing is installed. nu9ve_sign.py
uses it for `release --window`; an app that passes it pins both scripts. Only the standard library, and macOS's own
hdiutil, sips, tiffutil and xattr. Python 3.9 or later.
"""
import argparse
import json
import os
import plistlib
import shutil
import struct
import subprocess
import sys
import tempfile
import unicodedata
import zlib
from pathlib import Path

DESCRIPTION = 'window.json'
BACKGROUND = '.background.tiff'
VOLUME_ICON = '.VolumeIcon.icns'
TITLE_BAR = 32       # points Finder adds above the content when the window has neither toolbar nor status bar
PAGE = 4096
MAC_EPOCH = 2082844800  # seconds from 1904 to 1970
CONTRAST = 3.0


class WindowError(ValueError):
    """A window that would not open as described."""


# ---- The description -------------------------------------------------------------------------------------------------

def point(value, name, size):
    if (not isinstance(value, list) or len(value) != 2
            or any(isinstance(v, bool) or not isinstance(v, int) for v in value)):
        raise WindowError('%s is two whole numbers: %r' % (name, value))
    if size and not (0 < value[0] < size[0] and 0 < value[1] < size[1]):
        raise WindowError('%s is outside the picture: %r' % (name, value))
    return tuple(value)


def number(value, name, low, high):
    if isinstance(value, bool) or not isinstance(value, int) or not low <= value <= high:
        raise WindowError('%s goes from %d to %d: %r' % (name, low, high, value))
    return value


def load(folder):
    """The window of a folder, checked: {'picture', 'size', 'icon', 'text', 'app', 'applications'}. `applications` is None
    when the app goes alone."""
    folder = Path(folder)
    try:
        given = json.loads((folder / DESCRIPTION).read_text(encoding='utf-8'))
    except (OSError, ValueError) as error:
        raise WindowError('no readable %s in %s: %s' % (DESCRIPTION, folder, error))
    if not isinstance(given, dict):
        raise WindowError('%s is an object' % DESCRIPTION)
    keys = {'background', 'size', 'icon', 'text', 'app'}
    if set(given) - {'applications'} != keys:
        raise WindowError('%s has exactly: %s; and applications, for an app that is dragged'
                          % (DESCRIPTION, ', '.join(sorted(keys))))
    name = given['background']
    if not isinstance(name, str) or Path(name).name != name or not name.endswith('.png'):
        raise WindowError('background is a .png next to %s: %r' % (DESCRIPTION, name))
    size = point(given['size'], 'size', None)
    if not (400 <= size[0] <= 1200 and 300 <= size[1] <= 800):
        raise WindowError('size goes from 400x300 to 1200x800 points: %r' % (size,))
    window = {'picture': folder / name, 'size': size, 'icon': number(given['icon'], 'icon', 48, 256),
              'text': number(given['text'], 'text', 10, 16), 'app': point(given['app'], 'app', size),
              'applications': point(given['applications'], 'applications', size) if 'applications' in given else None}
    try:
        with open(window['picture'], 'rb') as handle:
            head = handle.read(24)
    except OSError as error:
        raise WindowError('no picture: %s' % error)
    if head[:8] != b'\x89PNG\r\n\x1a\n' or struct.unpack('>II', head[16:24]) != (size[0] * 2, size[1] * 2):
        raise WindowError('%s must be a PNG of %dx%d pixels, twice the size' % (name, size[0] * 2, size[1] * 2))
    return window


def pixels(path):
    """(width, height, channels, rows) of an 8-bit RGB or RGBA PNG without interlacing."""
    data = Path(path).read_bytes()
    width, height, depth, kind, _, _, interlace = struct.unpack('>IIBBBBB', data[16:29])
    if depth != 8 or kind not in (2, 6) or interlace:
        raise WindowError('%s must be 8-bit RGB or RGBA, not interlaced' % Path(path).name)
    channels, offset, packed = 3 if kind == 2 else 4, 8, b''
    while offset < len(data):
        length, = struct.unpack('>I', data[offset:offset + 4])
        if data[offset + 4:offset + 8] == b'IDAT':
            packed += data[offset + 8:offset + 8 + length]
        offset += 12 + length
    raw, stride, rows, before = zlib.decompress(packed), width * channels, [], None
    before = bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        method, row = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        if method == 1:
            for i in range(channels, stride):
                row[i] = (row[i] + row[i - channels]) & 255
        elif method == 2:
            row = bytearray((a + b) & 255 for a, b in zip(row, before))
        elif method in (3, 4):
            for i in range(stride):
                left, up = row[i - channels] if i >= channels else 0, before[i]
                if method == 3:
                    guess = (left + up) >> 1
                else:
                    corner = before[i - channels] if i >= channels else 0
                    p = left + up - corner
                    a, b, c = abs(p - left), abs(p - up), abs(p - corner)
                    guess = left if a <= b and a <= c else up if b <= c else corner
                row[i] = (row[i] + guess) & 255
        rows.append(row)
        before = row
    return width, height, channels, rows


def label_area(window, center, name):
    """Where Finder writes a name, in points: below the icon, about as wide as its letters."""
    half = min(window['icon'] * 0.75, len(name) * window['text'] * 0.31 + 4)
    top = center[1] + window['icon'] / 2 + 3
    return center[0] - half, top, center[0] + half, top + window['text'] * 1.35


def contrasts(window, app='Application'):
    """For each name, the lowest contrast of the picture under it with black and with white text. The picture is
    averaged in squares of 4 points, as the eye does with grain."""
    width, height, channels, rows = pixels(window['picture'])

    def light(value):
        value /= 255
        return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4
    table = [light(v) for v in range(256)]
    found = {}
    for key, name in (('app', app), ('applications', 'Applications')):
        if window[key] is None:
            continue
        left, top, right, bottom = (int(v * 2) for v in label_area(window, window[key], name))
        if left < 0 or right > width or bottom > height:
            raise WindowError('the name under %s does not fit in the picture' % key)
        worst = 99
        for y in range(top, bottom, 8):
            for x in range(left, right, 8):
                total = count = 0
                for row in rows[y:min(y + 8, height)]:
                    for i in range(x * channels, min(x + 8, width) * channels, channels):
                        total += 0.2126 * table[row[i]] + 0.7152 * table[row[i + 1]] + 0.0722 * table[row[i + 2]]
                        count += 1
                level = total / count
                worst = min(worst, 1.05 / (level + 0.05), (level + 0.05) / 0.05)
        found[key] = round(worst, 2)
    return found


def check(folder, app='Application'):
    window = load(folder)
    found = contrasts(window, app)
    for key, value in found.items():
        if value < CONTRAST:
            raise WindowError('the name under %s is hard to read in light or in dark mode: %.2f:1, and %.1f:1 is the '
                              'least' % (key, value, CONTRAST))
    return window, found


# ---- What Finder reads -----------------------------------------------------------------------------------------------

def alias(volume, volume_created, name, inode, created):
    """An alias record (version 2) to a file at the top of a volume: how icvp names its picture."""
    volume = unicodedata.normalize('NFD', volume)  # as HFS+ keeps it, or macOS does not find the volume
    def pascal(text, size):
        data = text.encode('mac_roman', 'replace')[:size - 1]
        return bytes([len(data)]) + data.ljust(size - 1, b'\0')

    def wide(text):
        return struct.pack('>H', len(text.encode('utf-16-be')) // 2) + text.encode('utf-16-be')

    def seconds(value):
        return int(value) + MAC_EPOCH
    tags = [(0, volume.encode('mac_roman', 'replace')), (16, struct.pack('>Q', seconds(volume_created) << 16)),
            (17, struct.pack('>Q', seconds(created) << 16)),
            (2, (volume + ':' + name).encode('mac_roman', 'replace')), (14, wide(name)), (15, wide(volume)),
            (18, ('/' + name).encode()), (19, ('/Volumes/' + volume).encode())]
    extra = b''.join(struct.pack('>hh', tag, len(value)) + value + b'\0' * (len(value) & 1) for tag, value in tags)
    extra += struct.pack('>hh', -1, 0)
    fixed = struct.pack('>h28sI2shI64sII4s4shhI2s10s', 0, pascal(volume, 28), seconds(volume_created), b'H+', 0, 2,
                        pascal(name, 64), inode, seconds(created), b'\0' * 4, b'\0' * 4, -1, -1, 0, b'\0' * 2, b'\0' * 10)
    return struct.pack('>4shh', b'\0' * 4, 8 + len(fixed) + len(extra), 2) + fixed + extra


def ds_store(records):
    """A .DS_Store with one page of records: [(file name, code, type, value)]."""
    page = b''
    ordered = sorted(records, key=lambda r: (r[0].lower(), r[1]))
    for name, code, kind, value in ordered:
        text = name.encode('utf-16-be')
        body = {b'blob': lambda: struct.pack('>I', len(value)) + value, b'long': lambda: struct.pack('>I', value),
                b'type': lambda: value}[kind]()
        page += struct.pack('>I', len(text) // 2) + text + code + kind + body
    page = struct.pack('>II', 0, len(ordered)) + page
    if len(page) > PAGE:
        raise WindowError('the window does not fit in one page of its .DS_Store')
    # Three blocks: the table at 0x800 (2 KiB), the tree's summary at 0x20 (32 bytes) and the page at 0x1000 (4 KiB).
    root = struct.pack('>II', 3, 0) + struct.pack('>256I', 0x800 | 11, 0x20 | 5, 0x1000 | 12, *([0] * 253))
    root += struct.pack('>IB4sI', 1, 4, b'DSDB', 1)
    free = {width: 1 << width for width in (6, 7, 8, 9, 10, *range(13, 31))}
    for width in range(32):
        root += struct.pack('>II', 1, free[width]) if width in free else struct.pack('>I', 0)
    head = struct.pack('>I4sIII', 1, b'Bud1', 0x800, 0x800, 0x800) + bytes.fromhex('0000100c000000870000200b00000000')
    out = bytearray(4 + 0x2000)
    for offset, data in ((0, head), (4 + 0x20, struct.pack('>5I', 2, 0, len(ordered), 1, PAGE)), (4 + 0x800, root),
                         (4 + 0x1000, page)):
        out[offset:offset + len(data)] = data
    return bytes(out)


def window_records(window, app, picture):
    """The records of an open window: its frame, its picture and where each icon goes."""
    width, height = window['size']
    frame = plistlib.dumps({
        'ContainerShowSidebar': False, 'PreviewPaneVisibility': False, 'ShowPathbar': False, 'ShowSidebar': False,
        'ShowStatusBar': False, 'ShowTabView': False, 'ShowToolbar': False, 'SidebarWidth': 180,
        'WindowBounds': '{{200, 200}, {%d, %d}}' % (width, height + TITLE_BAR)}, fmt=plistlib.FMT_BINARY)
    icons = plistlib.dumps({
        'viewOptionsVersion': 1, 'backgroundType': 2, 'backgroundImageAlias': picture, 'backgroundColorRed': 1.0,
        'backgroundColorGreen': 1.0, 'backgroundColorBlue': 1.0, 'gridOffsetX': 0.0, 'gridOffsetY': 0.0,
        'gridSpacing': 100.0, 'arrangeBy': 'none', 'showIconPreview': False, 'showItemInfo': False,
        'labelOnBottom': True, 'textSize': float(window['text']), 'iconSize': float(window['icon']),
        'scrollPositionX': 0.0, 'scrollPositionY': 0.0}, fmt=plistlib.FMT_BINARY)

    def at(x, y):
        return struct.pack('>IIII', x, y, 0xffffffff, 0xffff0000)
    records = [('.', b'bwsp', b'blob', frame), ('.', b'icvl', b'type', b'icnv'), ('.', b'icvp', b'blob', icons),
               ('.', b'vSrn', b'long', 1), (app, b'Iloc', b'blob', at(*window['app']))]
    if window['applications']:
        records.append(('Applications', b'Iloc', b'blob', at(*window['applications'])))
    # Whoever shows hidden files finds these below the picture, not on it.
    for i, name in enumerate((BACKGROUND, '.DS_Store', VOLUME_ICON, '.fseventsd')):
        records.append((name, b'Iloc', b'blob', at(100 + 150 * i, height + 200)))
    return records


# ---- The image -------------------------------------------------------------------------------------------------------

def bundle_info(app):
    with open(Path(app) / 'Contents/Info.plist', 'rb') as handle:
        return plistlib.load(handle)


def volume_name(app):
    """What the window and the sidebar say: the app's own name, which may have accents its file has not."""
    name = bundle_info(app).get('CFBundleName')
    fits = isinstance(name, str) and name.strip() and not set(name) & set('/:') and len(name.encode()) <= 27
    return name if fits else Path(app).stem


def app_icon(app):
    """The .icns the app declares, or None."""
    name = bundle_info(app).get('CFBundleIconFile')
    if not isinstance(name, str) or not name:
        return None
    icon = Path(app) / 'Contents/Resources' / (name if name.endswith('.icns') else name + '.icns')
    return icon if icon.is_file() else None


def build(app, artifact, folder, run=subprocess.run):
    """A compressed .dmg with the app, the link to Applications if the window has a place for it, and the window of
    `folder`. It is not signed here."""
    app, artifact = Path(app), Path(artifact)
    window, _ = check(folder, app.stem)
    called = volume_name(app)
    with tempfile.TemporaryDirectory(prefix='nu9ve-dmg-') as temporary:
        temporary = Path(temporary)
        staging, mount, draft = temporary / app.stem, temporary / 'mount', temporary / 'draft.dmg'
        staging.mkdir()
        mount.mkdir()
        run(['/usr/bin/ditto', str(app), str(staging / app.name)], check=True)
        if window['applications']:
            os.symlink('/Applications', str(staging / 'Applications'))
        both = [temporary / 'one.png', temporary / 'two.png']
        for path, scale in zip(both, (1, 2)):
            run(['/usr/bin/sips', '-s', 'dpiWidth', str(72 * scale), '-s', 'dpiHeight', str(72 * scale), '-z',
                 str(window['size'][1] * scale), str(window['size'][0] * scale), str(window['picture']), '--out',
                 str(path)], check=True, stdout=subprocess.DEVNULL)
        run(['/usr/bin/tiffutil', '-cathidpicheck', str(both[0]), str(both[1]), '-out', str(staging / BACKGROUND)],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        icon = app_icon(app)
        if icon:
            shutil.copyfile(str(icon), str(staging / VOLUME_ICON))
        (staging / '.DS_Store').write_bytes(b'\0' * (4 + 0x2000))  # its room; the real one needs the mounted volume
        run(['/usr/bin/hdiutil', 'create', '-quiet', '-volname', called, '-srcfolder', str(staging), '-fs', 'HFS+',
             '-format', 'UDRW', str(draft)], check=True)
        run(['/usr/bin/hdiutil', 'attach', '-quiet', '-readwrite', '-nobrowse', '-noautoopen', '-mountpoint',
             str(mount), str(draft)], check=True)
        try:
            volume, picture = os.stat(str(mount)), os.stat(str(mount / BACKGROUND))
            name = alias(called, volume.st_birthtime, BACKGROUND, picture.st_ino, picture.st_birthtime)
            (mount / '.DS_Store').write_bytes(ds_store(window_records(window, app.name, name)))
            if icon:  # kHasCustomIcon, in the Finder flags of the volume
                run(['/usr/bin/xattr', '-wx', 'com.apple.FinderInfo', '00' * 8 + '0400' + '00' * 22, str(mount)],
                    check=True)
        finally:
            run(['/usr/bin/hdiutil', 'detach', '-quiet', str(mount)], check=True)
        run(['/usr/bin/hdiutil', 'convert', '-quiet', str(draft), '-ov', '-format', 'UDZO', '-imagekey',
             'zlib-level=9', '-o', str(artifact)], check=True)


def main(argv=None):
    parser = argparse.ArgumentParser(description="A .dmg that opens with the app's own window.")
    parser.add_argument('app', nargs='?', help='the built .app')
    parser.add_argument('out', nargs='?', help='the .dmg to write')
    parser.add_argument('--window', help='the folder with window.json and its picture')
    parser.add_argument('--check', metavar='FOLDER', help='only check that folder')
    args = parser.parse_args(argv)
    try:
        if args.check:
            window, found = check(args.check)
            print('Window: %dx%d, names at %s' % (*window['size'], ', '.join('%s %.2f:1' % i for i in found.items())))
            return 0
        if not (args.app and args.out and args.window):
            parser.error('an .app, an output .dmg and --window')
        if Path(args.out).exists():
            raise WindowError('%s already exists' % args.out)
        build(args.app, args.out, args.window)
        print('Image: %s (not signed)' % args.out)
        return 0
    except (WindowError, OSError, subprocess.CalledProcessError) as error:
        print('nu9ve_dmg: %s' % error, file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
