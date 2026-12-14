#!/usr/bin/env python3
"""Writes the examples of contracts/nu9ve-artifact-v1.md and validates artifact packages.

Writes data/artifact-example-v1/atlas-dsm.nu9ve-artifact/ (a real package: exact data, SVG, PNG poster and 24
frames, drawn here in plain Python so nothing depends on a renderer), data/artifact-example-v1/
canvas-outputs.nu9ve-artifact/ (the minor version of 2026-11-24: a PDF in the render and Markdown, DOCX and
images in `documents`, as nove's Outputs tab writes them) and data/artifact-examples-v1.json
(valid and invalid manifests as JSON text, each invalid one with the first rule it breaks, and consumer cases
that change one thing in the package). The functions below are a reference of the contract; writing the
files runs every example through them, so an example that contradicts the contract is never written.

    python3 -I scripts/artifact-examples.py            rewrite the files
    python3 -I scripts/artifact-examples.py --check    fail if they are not what this script writes
    python3 -I scripts/artifact-examples.py --package DIR [--allow-personal]
        validate a package as a consumer does (manifest, sizes, hashes, PNG sizes, signatures)

PNG bytes depend on the zlib that compresses them, so --check compares their pixels, not their bytes.
"""

import copy
import hashlib
import json
import math
import os
import re
import stat
import struct
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'data' / 'artifact-examples-v1.json'
PACKAGE = ROOT / 'data' / 'artifact-example-v1' / 'atlas-dsm.nu9ve-artifact'
CANVAS_PACKAGE = ROOT / 'data' / 'artifact-example-v1' / 'canvas-outputs.nu9ve-artifact'
PACKAGES = (PACKAGE, CANVAS_PACKAGE)

CONTRACT = 'nu9ve-artifact/1'
ID = re.compile(r'[a-z0-9][a-z0-9._:-]{0,127}')
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
KIND = re.compile(r'[a-z][a-z0-9_]{0,31}')
TARGET = re.compile(r'[a-z0-9][a-z0-9._:-]{0,63}')
SHA256 = re.compile(r'[0-9a-f]{64}')
COLOR = re.compile(r'#[0-9a-f]{6}')
RFC3339_UTC = re.compile(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z')
PRIVACY = ('public', 'restricted', 'personal')
DATA_TYPES = {'application/json', 'text/csv'}
PNG = 'image/png'
SVG = 'image/svg+xml'
PDF = 'application/pdf'
JPEG = 'image/jpeg'
MARKDOWN = 'text/markdown'
DOCX = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document'
DOCUMENT_TYPES = {MARKDOWN, DOCX, PNG, JPEG}
MAX_DOCUMENTS = 4096
SIGNATURES = {PDF: b'%PDF-', DOCX: b'PK\x03\x04', JPEG: b'\xff\xd8\xff', PNG: b'\x89PNG\r\n\x1a\n'}
PROPERTIES = {'progress': (0, 1), 'opacity': (0, 1), 'scale': (0, 16), 'value': (None, None)}
EASES = {'linear', 'in', 'out', 'in_out', 'step'}
MAX_SAFE = 2 ** 53 - 1
MAX_MANIFEST = 1024 * 1024
PNG_SIGNATURE = b'\x89PNG\r\n\x1a\n'


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def is_int(value):
    return isinstance(value, int) and not isinstance(value, bool)


def is_number(value):
    return (is_int(value) or isinstance(value, float)) and not isinstance(value, bool) and math.isfinite(value)


def text_ok(value, longest):
    return isinstance(value, str) and 1 <= len(value) <= longest


def utc(value):
    return isinstance(value, str) and RFC3339_UTC.fullmatch(value) is not None


# §3 ------------------------------------------------------------------------------------------------------

PATH_PART = re.compile(r'[A-Za-z0-9._-]+')


def path_ok(path):
    """Relative, `/`-separated, only ASCII letters, digits, `.`, `_` and `-` in each part (§3): no spaces, quotes,
    control characters or anything a consumer's tools (shells, ffmpeg concat lists) would have to escape."""
    if not isinstance(path, str) or not 1 <= len(path) <= 512 or path == 'artifact.json':
        return False
    return all(part not in ('.', '..') and PATH_PART.fullmatch(part) for part in path.split('/'))


def file_problem(entry, types):
    if not isinstance(entry, dict):
        return 'bad_file'
    if not path_ok(entry.get('path')):
        return 'bad_path'
    if entry.get('media_type') not in types:
        return 'bad_file'
    if not (is_int(entry.get('bytes')) and 0 <= entry['bytes'] <= MAX_SAFE):
        return 'bad_file'
    if not (isinstance(entry.get('sha256'), str) and SHA256.fullmatch(entry['sha256'])):
        return 'bad_file'
    return None


def files_of(manifest):
    """Every file entry of a valid manifest, in the order a consumer checks them."""
    entries = list(manifest['data']) + list(manifest['render']['files'])
    motion = manifest.get('motion')
    if isinstance(motion, dict) and motion.get('kind') == 'frames':
        entries += motion['frames']
    return entries + list(manifest.get('documents') or [])


def documents_problem(documents):
    """§3.1 (minor version of 2026-11-24): Markdown and DOCX with the images they cite."""
    if not isinstance(documents, list) or not 1 <= len(documents) <= MAX_DOCUMENTS:
        return 'bad_documents'
    for entry in documents:
        problem = file_problem(entry, DOCUMENT_TYPES)
        if problem:
            return problem
    return None


# §2 to §8 ------------------------------------------------------------------------------------------------

REQUIRED = ('contract', 'id', 'producer', 'kind', 'title', 'created_at', 'privacy', 'data', 'render', 'recipe',
            'lineage')


def rank(privacy):
    return PRIVACY.index(privacy) if privacy in PRIVACY else len(PRIVACY) - 1


def motion_problem(motion, render):
    if not isinstance(motion, dict) or not isinstance(motion.get('loop'), bool):
        return 'bad_motion'
    fps = motion.get('fps')
    if not (is_number(fps) and 1 <= fps <= 120):
        return 'bad_motion'
    if motion.get('kind') == 'frames':
        frames = motion.get('frames')
        if not isinstance(frames, list) or not 1 <= len(frames) <= 18000:
            return 'bad_motion'
        for frame in frames:
            problem = file_problem(frame, {PNG})
            if problem:
                return problem
        return None
    if motion.get('kind') != 'declared':
        return 'bad_motion'
    duration = motion.get('duration_s')
    tracks = motion.get('tracks')
    if not (is_number(duration) and 0 < duration <= 600) or not isinstance(tracks, list) or not 1 <= len(tracks) <= 256:
        return 'bad_motion'
    for track in tracks:
        if not isinstance(track, dict) or not (isinstance(track.get('target'), str) and TARGET.fullmatch(track['target'])):
            return 'bad_motion'
        if track.get('property') not in PROPERTIES:
            return 'bad_motion'
        keys = track.get('keys')
        if not isinstance(keys, list) or not 1 <= len(keys) <= 1024:
            return 'bad_motion'
        low, high = PROPERTIES[track['property']]
        last = None
        for key in keys:
            if not isinstance(key, dict) or not is_number(key.get('t')) or not is_number(key.get('v')):
                return 'bad_keys'
            if key.get('ease', 'linear') not in EASES:
                return 'bad_keys'
            if not 0 <= key['t'] <= duration or (last is not None and key['t'] <= last):
                return 'bad_keys'
            if (low is not None and key['v'] < low) or (high is not None and key['v'] > high):
                return 'bad_keys'
            last = key['t']
    return None


def manifest_problem(manifest):
    """None when the manifest follows §2 to §8, otherwise the first rule it breaks."""
    if not isinstance(manifest, dict):
        return 'not_object'
    contract = manifest.get('contract')
    if contract is None:
        return 'missing_field'
    if contract != CONTRACT:
        if isinstance(contract, str) and contract.startswith('nu9ve-artifact/'):
            return 'unsupported_contract'
        return 'bad_contract'
    if any(name not in manifest for name in REQUIRED):
        return 'missing_field'
    if not (isinstance(manifest['id'], str) and ID.fullmatch(manifest['id'])):
        return 'bad_id'
    producer = manifest['producer']
    if not (isinstance(producer, dict) and isinstance(producer.get('app'), str) and APP.fullmatch(producer['app'])
            and text_ok(producer.get('version'), 64)):
        return 'bad_producer'
    if not (isinstance(manifest['kind'], str) and KIND.fullmatch(manifest['kind'])):
        return 'bad_kind'
    if not text_ok(manifest['title'], 200):
        return 'bad_text'
    if 'description' in manifest and not (isinstance(manifest['description'], str)
                                          and len(manifest['description']) <= 2000):
        return 'bad_text'
    if not utc(manifest['created_at']):
        return 'bad_time'
    if manifest['privacy'] not in PRIVACY:
        return 'bad_privacy'
    release = manifest.get('release')
    if release is None:
        if manifest['privacy'] == 'personal':
            return 'release_missing'
    elif not (isinstance(release, dict) and release.get('by') == 'person' and utc(release.get('at'))
              and text_ok(release.get('what'), 2000)):
        return 'bad_release'

    data = manifest['data']
    if not isinstance(data, list) or not 1 <= len(data) <= 16:
        return 'bad_data'
    for entry in data:
        problem = file_problem(entry, DATA_TYPES)
        if problem:
            return problem
        if entry.get('role') not in ('primary', 'support'):
            return 'bad_data'
    if sum(1 for entry in data if entry['role'] == 'primary') != 1:
        return 'no_primary_data'

    render = manifest['render']
    if not isinstance(render, dict):
        return 'bad_render'
    for side in ('width', 'height'):
        if not (is_int(render.get(side)) and 16 <= render[side] <= 8192):
            return 'bad_render'
    if render.get('theme') not in ('light', 'dark'):
        return 'bad_render'
    background = render.get('background')
    if not (background == 'transparent' or (isinstance(background, str) and COLOR.fullmatch(background))):
        return 'bad_render'
    if not isinstance(render.get('files'), list):
        return 'bad_render'
    for entry in render['files']:
        problem = file_problem(entry, {PNG, SVG, PDF})
        if problem:
            return problem
    types = [entry['media_type'] for entry in render['files']]
    if types.count(PNG) != 1 or types.count(SVG) > 1:
        return 'render_needs_one_png'
    if types.count(PDF) > 1:
        return 'bad_render'

    recipe = manifest['recipe']
    if not (isinstance(recipe, dict) and isinstance(recipe.get('id'), str) and ID.fullmatch(recipe['id'])
            and text_ok(recipe.get('version'), 32) and isinstance(recipe.get('params'), dict)):
        return 'bad_recipe'

    lineage = manifest['lineage']
    if not isinstance(lineage, dict):
        return 'bad_lineage'
    inputs = lineage.get('inputs')
    if not isinstance(inputs, list) or not 1 <= len(inputs) <= 64:
        return 'bad_lineage'
    for item in inputs:
        if not (isinstance(item, dict) and isinstance(item.get('owner'), str) and APP.fullmatch(item['owner'])
                and isinstance(item.get('dataset'), str) and ID.fullmatch(item['dataset'])
                and text_ok(item.get('revision'), 128) and isinstance(item.get('privacy'), str)):
            return 'bad_lineage'
        digest = item.get('hash')
        if not (isinstance(digest, dict) and digest.get('algorithm') == 'sha256'
                and isinstance(digest.get('value'), str) and SHA256.fullmatch(digest['value'])):
            return 'bad_lineage'
    run = lineage.get('run')
    if not (isinstance(run, dict) and all(text_ok(run.get(name), 128) for name in ('id', 'engine', 'engine_version'))):
        return 'bad_lineage'
    if rank(manifest['privacy']) < max(rank(item['privacy']) for item in inputs):
        return 'privacy_below_inputs'

    if 'motion' in manifest:
        problem = motion_problem(manifest['motion'], render)
        if problem:
            return problem
    if 'documents' in manifest:
        problem = documents_problem(manifest['documents'])
        if problem:
            return problem

    paths = [entry['path'] for entry in files_of(manifest)]
    if len(set(paths)) != len(paths):
        return 'duplicate_path'
    return None


# §9: a consumer opening a package ------------------------------------------------------------------------

def png_size(data):
    if len(data) < 24 or data[:8] != PNG_SIGNATURE or data[12:16] != b'IHDR':
        return None
    return struct.unpack('>II', data[16:24])


def regular_file(package, relative):
    """The bytes of package/relative, or the problem. No component may be a symbolic link."""
    current = package
    parts = relative.split('/')
    for index, part in enumerate(parts):
        current = current / part
        try:
            mode = os.lstat(current).st_mode
        except FileNotFoundError:
            return None, 'missing_file'
        last = index == len(parts) - 1
        if stat.S_ISLNK(mode) or (last and not stat.S_ISREG(mode)) or (not last and not stat.S_ISDIR(mode)):
            return None, 'not_a_file'
    return current.read_bytes(), None


def open_package(package, allow_personal=False):
    """(manifest, None) when a consumer may use the package, otherwise (None, problem)."""
    package = Path(package)
    raw, problem = regular_file(package, 'artifact.json')
    if problem:
        return None, 'missing_manifest' if problem == 'missing_file' else problem
    if len(raw) > MAX_MANIFEST:
        return None, 'manifest_too_large'
    try:
        manifest = load(raw.decode('utf-8'))
    except (ValueError, UnicodeDecodeError):
        return None, 'not_json'
    problem = manifest_problem(manifest)
    if problem:
        return None, problem
    if manifest['privacy'] == 'personal' and not allow_personal:
        return None, 'personal_needs_action'
    size = (manifest['render']['width'], manifest['render']['height'])
    sized = {id(entry) for entry in files_of(manifest)} - {id(entry) for entry in manifest.get('documents') or []}
    for entry in files_of(manifest):
        data, problem = regular_file(package, entry['path'])
        if problem:
            return None, problem
        if len(data) != entry['bytes']:
            return None, 'size_mismatch'
        if hashlib.sha256(data).hexdigest() != entry['sha256']:
            return None, 'hash_mismatch'
        if entry['media_type'] == PNG and id(entry) in sized:
            if png_size(data) != size:
                return None, 'png_size_mismatch'
        elif not content_ok(entry['media_type'], data):
            return None, 'media_type_mismatch'
    return manifest, None


def content_ok(media_type, data):
    """The bytes start like their type (PDF, DOCX, PNG, JPEG) or, for Markdown, are UTF-8."""
    if media_type == MARKDOWN:
        try:
            data.decode('utf-8')
        except UnicodeDecodeError:
            return False
        return True
    signature = SIGNATURES.get(media_type)
    return signature is None or data.startswith(signature)


# The example package -------------------------------------------------------------------------------------

W, H = 960, 540
FRAMES, FPS, GROW = 24, 12, 17
PALETTE = [(0x10, 0x14, 0x18), (0x2a, 0x31, 0x38), (0xe0, 0x79, 0x5b), (0x5b, 0xc0, 0xa8), (0xe8, 0xed, 0xf2),
           (0x8a, 0x96, 0xa3), (0xf2, 0xc1, 0x4e)]
BG, GRID, BAR_A, BAR_B, INK, MUTED, ACCENT = range(7)
ROWS = [('openmvs', 'OPENMVS', 641.0, '641 MIN', BAR_A), ('propio-v2', 'PROPIO V2', 10.5, '10.5 MIN', BAR_B)]
SPEEDUP = round(641.0 / 10.5, 1)
TITLE = 'DSM DE ATLAS · MINUTOS'
SPEEDUP_LABEL = '61× MÁS RÁPIDO'
BAR_X, BAR_MAX, BAR_H = 260, 500, 90
BAR_Y = (170, 320)

# 5×7 bitmap glyphs, only the characters the example draws.
GLYPHS = {
    'A': ['01110', '10001', '10001', '11111', '10001', '10001', '10001'],
    'Á': ['00010', '00100', '01110', '10001', '11111', '10001', '10001'],
    'D': ['11110', '10001', '10001', '10001', '10001', '10001', '11110'],
    'E': ['11111', '10000', '10000', '11110', '10000', '10000', '11111'],
    'I': ['01110', '00100', '00100', '00100', '00100', '00100', '01110'],
    'L': ['10000', '10000', '10000', '10000', '10000', '10000', '11111'],
    'M': ['10001', '11011', '10101', '10101', '10001', '10001', '10001'],
    'N': ['10001', '11001', '10101', '10011', '10001', '10001', '10001'],
    'O': ['01110', '10001', '10001', '10001', '10001', '10001', '01110'],
    'P': ['11110', '10001', '10001', '11110', '10000', '10000', '10000'],
    'R': ['11110', '10001', '10001', '11110', '10100', '10010', '10001'],
    'S': ['01111', '10000', '10000', '01110', '00001', '00001', '11110'],
    'T': ['11111', '00100', '00100', '00100', '00100', '00100', '00100'],
    'U': ['10001', '10001', '10001', '10001', '10001', '10001', '01110'],
    'V': ['10001', '10001', '10001', '10001', '10001', '01010', '00100'],
    '0': ['01110', '10001', '10011', '10101', '11001', '10001', '01110'],
    '1': ['00100', '01100', '00100', '00100', '00100', '00100', '01110'],
    '2': ['01110', '10001', '00001', '00010', '00100', '01000', '11111'],
    '4': ['00010', '00110', '01010', '10010', '11111', '00010', '00010'],
    '5': ['11111', '10000', '11110', '00001', '00001', '10001', '01110'],
    '6': ['00110', '01000', '10000', '11110', '10001', '10001', '01110'],
    '.': ['00000', '00000', '00000', '00000', '00000', '01100', '01100'],
    '·': ['00000', '00000', '00000', '01100', '01100', '00000', '00000'],
    '×': ['00000', '10001', '01010', '00100', '01010', '10001', '00000'],
    ' ': ['00000'] * 7,
}


class Canvas:
    def __init__(self):
        self.pixels = bytearray([BG]) * (W * H)

    def rect(self, x, y, w, h, color):
        x0, y0, x1, y1 = max(0, x), max(0, y), min(W, x + w), min(H, y + h)
        for row in range(y0, y1):
            self.pixels[row * W + x0:row * W + x1] = bytes([color]) * (x1 - x0)

    def text(self, x, y, text, scale, color):
        for char in text:
            for row, bits in enumerate(GLYPHS[char]):
                for col, bit in enumerate(bits):
                    if bit == '1':
                        self.rect(x + col * scale, y + row * scale, scale, scale, color)
            x += 6 * scale


def draw(progress, labels):
    """The chart with its bars at `progress` (0..1); value labels and speedup only when `labels`."""
    canvas = Canvas()
    canvas.text(48, 48, TITLE, 4, INK)
    canvas.rect(BAR_X - 2, 150, 2, 280, GRID)
    for (_, label, value, value_label, color), y in zip(ROWS, BAR_Y):
        canvas.text(48, y + 34, label, 3, MUTED)
        full = max(6, round(BAR_MAX * value / ROWS[0][2]))
        canvas.rect(BAR_X, y, round(full * progress), BAR_H, color)
        if labels:
            canvas.text(BAR_X + full + 16, y + 34, value_label, 3, INK)
    if labels:
        canvas.text(48, 460, SPEEDUP_LABEL, 4, ACCENT)
    return bytes(canvas.pixels)


def png_raw(pixels):
    return b''.join(b'\x00' + pixels[row * W:(row + 1) * W] for row in range(H))


def png_bytes(pixels):
    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body) & 0xffffffff)
    header = struct.pack('>IIBBBBB', W, H, 8, 3, 0, 0, 0)
    palette = b''.join(bytes(color) for color in PALETTE)
    return (PNG_SIGNATURE + chunk(b'IHDR', header) + chunk(b'PLTE', palette)
            + chunk(b'IDAT', zlib.compress(png_raw(pixels), 9)) + chunk(b'IEND', b''))


def png_same_pixels(data, pixels):
    """Whether an existing PNG of ours holds exactly these pixels, whatever zlib compressed it."""
    if png_size(data) != (W, H):
        return False
    position, idat, head = 8, b'', None
    while position < len(data):
        (length,) = struct.unpack('>I', data[position:position + 4])
        kind, body = data[position + 4:position + 8], data[position + 8:position + 8 + length]
        if kind == b'IHDR':
            head = body
        elif kind == b'PLTE' and body != b''.join(bytes(color) for color in PALETTE):
            return False
        elif kind == b'IDAT':
            idat += body
        position += 12 + length
    try:
        return head == struct.pack('>IIBBBBB', W, H, 8, 3, 0, 0, 0) and zlib.decompress(idat) == png_raw(pixels)
    except zlib.error:
        return False


def ease_out(t):
    return 1 - (1 - t) ** 2


def svg_text():
    def hex_of(index):
        return '#%02x%02x%02x' % PALETTE[index]
    parts = ['<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" viewBox="0 0 %d %d">' % (W, H, W, H),
             '<rect width="%d" height="%d" fill="%s"/>' % (W, H, hex_of(BG)),
             '<g font-family="system-ui, -apple-system, Segoe UI, sans-serif" font-weight="600">',
             '<text x="48" y="76" font-size="30" fill="%s">DSM de Atlas · minutos</text>' % hex_of(INK),
             '<rect x="%d" y="150" width="2" height="280" fill="%s"/>' % (BAR_X - 2, hex_of(GRID))]
    for (key, _, value, _, color), y in zip(ROWS, BAR_Y):
        full = max(6, round(BAR_MAX * value / ROWS[0][2]))
        name = 'OpenMVS' if key == 'openmvs' else 'Propio v2'
        amount = '%g' % value
        parts += ['<text x="48" y="%d" font-size="22" fill="%s">%s</text>' % (y + 54, hex_of(MUTED), name),
                  '<rect id="series:%s" x="%d" y="%d" width="%d" height="%d" fill="%s"/>'
                  % (key, BAR_X, y, full, BAR_H, hex_of(color)),
                  '<text x="%d" y="%d" font-size="22" fill="%s">%s min</text>'
                  % (BAR_X + full + 16, y + 54, hex_of(INK), amount)]
    parts += ['<text id="label:speedup" x="48" y="488" font-size="30" fill="%s">%s× más rápido</text>'
              % (hex_of(ACCENT), ('%g' % SPEEDUP)), '</g>', '</svg>', '']
    return '\n'.join(parts)


def entry(path, media_type, data, **extra):
    return dict({'path': path, 'media_type': media_type, 'bytes': len(data),
                 'sha256': hashlib.sha256(data).hexdigest()}, **extra)


def package_files(existing):
    """{relative path: bytes} of the example package. `existing` keeps PNG bytes whose pixels match."""
    files = {}
    csv = 'engine,case,minutes,wall_clock\n' + ''.join(
        '%s,atlas-dsm,%g,%s\n' % (key, value, '10 h 41 min' if key == 'openmvs' else '10.5 min')
        for key, _, value, _, _ in ROWS)
    files['data/bench.csv'] = csv.encode('utf-8')
    support = {'unit': 'minutes', 'case': 'atlas-dsm', 'speedup': SPEEDUP,
               'note': 'Ejemplo del contrato nu9ve-artifact-v1. Cifras de nove docs/data-hub.md §9b.'}
    files['data/bench.json'] = (json.dumps(support, ensure_ascii=False, indent=2) + '\n').encode('utf-8')
    files['render/chart.svg'] = svg_text().encode('utf-8')

    def png(path, pixels):
        old = existing.get(path)
        files[path] = old if old is not None and png_same_pixels(old, pixels) else png_bytes(pixels)

    png('render/chart.png', draw(1.0, True))
    for index in range(FRAMES):
        progress = ease_out(min(1.0, index / GROW))
        png('frames/%05d.png' % index, draw(progress, index >= GROW + 3))
    return files


def example_manifest(files):
    frames = [entry(path, PNG, files[path]) for path in sorted(files) if path.startswith('frames/')]
    return {
        'contract': CONTRACT,
        'id': 'bench-atlas-dsm-2026-11',
        'producer': {'app': 'nove', 'version': '0.9.0'},
        'kind': 'comparison',
        'title': 'DSM de Atlas: OpenMVS contra el motor propio v2 (ejemplo)',
        'description': 'Minutos de reloj del caso atlas-dsm. Ejemplo del contrato; las cifras vienen de nove '
                       'docs/data-hub.md §9b.',
        'created_at': '2026-11-19T18:00:00Z',
        'privacy': 'public',
        'data': [entry('data/bench.csv', 'text/csv', files['data/bench.csv'], role='primary'),
                 entry('data/bench.json', 'application/json', files['data/bench.json'], role='support')],
        'render': {'width': W, 'height': H, 'theme': 'dark', 'background': '#%02x%02x%02x' % PALETTE[BG],
                   'files': [entry('render/chart.png', PNG, files['render/chart.png']),
                             entry('render/chart.svg', SVG, files['render/chart.svg'])]},
        'recipe': {'id': 'chart.bar.compare', 'version': '1',
                   'params': {'value': 'minutes', 'label': 'engine', 'order': 'input', 'annotate': 'speedup'}},
        'lineage': {'inputs': [{'owner': 'nove', 'dataset': 'bench:atlas-dsm', 'revision': 'r-2026-11-19',
                                'hash': {'algorithm': 'sha256',
                                         'value': hashlib.sha256(files['data/bench.csv']).hexdigest()},
                                'privacy': 'public'}],
                    'run': {'id': 'run-2026-11-19-0001', 'engine': 'nove-engine', 'engine_version': '0.9.0'}},
        'motion': {'kind': 'frames', 'fps': FPS, 'loop': False, 'frames': frames},
    }


# The canvas package (minor version of 2026-11-24) ---------------------------------------------------------

CANVAS_MD = '''# Benchmarks (ejemplo)

## DSM de Atlas

![DSM de Atlas: OpenMVS contra el motor propio v2](frames/bench/chart.png)

Minutos de reloj del caso atlas-dsm. Ejemplo del contrato; las cifras vienen de nove docs/data-hub.md §9b.

- Aceleración: 61×

![Muestra de color](media/swatch.png)
'''


def pdf_bytes():
    """A one-page PDF of 960 × 540 points with the title, written by hand so its bytes never change."""
    content = (b'0.063 0.078 0.094 rg 0 0 960 540 re f\n'
               b'BT /F1 36 Tf 0.91 0.93 0.95 rg 48 456 Td (DSM de Atlas - minutos) Tj ET\n')
    objects = [b'<< /Type /Catalog /Pages 2 0 R >>',
               b'<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
               b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 960 540] /Contents 4 0 R '
               b'/Resources << /Font << /F1 5 0 R >> >> >>',
               b'<< /Length %d >>\nstream\n' % len(content) + content + b'endstream',
               b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>']
    out = bytearray(b'%PDF-1.4\n')
    offsets = []
    for number, body in enumerate(objects, start=1):
        offsets.append(len(out))
        out += b'%d 0 obj\n' % number + body + b'\nendobj\n'
    xref = len(out)
    out += b'xref\n0 %d\n0000000000 65535 f \n' % (len(objects) + 1)
    out += b''.join(b'%010d 00000 n \n' % offset for offset in offsets)
    out += b'trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n' % (len(objects) + 1, xref)
    return bytes(out)


def docx_bytes():
    """A minimal WordprocessingML document, stored (not deflated) with fixed dates so its bytes never change."""
    import io
    import zipfile
    word = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main'
    parts = [
        ('[Content_Types].xml',
         '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
         '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
         '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
         '<Default Extension="xml" ContentType="application/xml"/>'
         '<Override PartName="/word/document.xml" '
         'ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'),
        ('_rels/.rels',
         '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
         '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
         '<Relationship Id="rId1" '
         'Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" '
         'Target="word/document.xml"/></Relationships>'),
        ('word/document.xml',
         '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
         '<w:document xmlns:w="%s"><w:body>'
         '<w:p><w:r><w:t>Benchmarks (ejemplo)</w:t></w:r></w:p>'
         '<w:p><w:r><w:t>DSM de Atlas: 641 min con OpenMVS, 10.5 min con el motor propio v2.</w:t></w:r></w:p>'
         '</w:body></w:document>' % word),
    ]
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, 'w', zipfile.ZIP_STORED) as archive:
        for name, text in parts:
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 0
            info.external_attr = 0
            archive.writestr(info, text.encode('utf-8'))
    return buffer.getvalue()


def small_png(width, height, rgb):
    """A truecolor PNG with stored (level 0) zlib, whose bytes do not depend on the zlib version."""
    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body) & 0xffffffff)
    raw = b''.join(b'\x00' + b''.join(bytes(rgb(x, y)) for x in range(width)) for y in range(height))
    header = struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)
    return (PNG_SIGNATURE + chunk(b'IHDR', header) + chunk(b'IDAT', zlib.compress(raw, 0))
            + chunk(b'IEND', b''))


def canvas_files(poster):
    """{relative path: bytes} of the canvas package. `poster` is the PNG of the first package."""
    swatch = small_png(16, 16, lambda x, y: PALETTE[[BAR_A, BAR_B, ACCENT, INK][(x // 8) + 2 * (y // 8)]])
    csv = 'canvas,frame,engine,minutes\n' + ''.join(
        'bench,chart,%s,%g\n' % (key, value) for key, _, value, _, _ in ROWS)
    return {
        'data/bench/chart.csv': csv.encode('utf-8'),
        'pages/1-bench.png': poster,
        'document.pdf': pdf_bytes(),
        'document.md': CANVAS_MD.encode('utf-8'),
        'document.docx': docx_bytes(),
        'frames/bench/chart.png': poster,
        'media/swatch.png': swatch,
    }


def canvas_manifest(files):
    return {
        'contract': CONTRACT,
        'id': 'canvas-bench-2026-11-24',
        'producer': {'app': 'nove', 'version': '0.9.0'},
        'kind': 'canvas',
        'title': 'Benchmarks (ejemplo de Salidas)',
        'created_at': '2026-11-24T18:00:00Z',
        'privacy': 'public',
        'data': [entry('data/bench/chart.csv', 'text/csv', files['data/bench/chart.csv'], role='primary')],
        'render': {'width': W, 'height': H, 'theme': 'dark', 'background': '#%02x%02x%02x' % PALETTE[BG],
                   'files': [entry('pages/1-bench.png', PNG, files['pages/1-bench.png']),
                             entry('document.pdf', PDF, files['document.pdf'])]},
        'documents': [entry('document.md', MARKDOWN, files['document.md']),
                      entry('document.docx', DOCX, files['document.docx']),
                      entry('frames/bench/chart.png', PNG, files['frames/bench/chart.png']),
                      entry('media/swatch.png', PNG, files['media/swatch.png'])],
        'recipe': {'id': 'nove.canvas', 'version': '1', 'params': {'canvases': ['bench']}},
        'lineage': {'inputs': [{'owner': 'nove', 'dataset': 'bench:runs', 'revision': '3',
                                'hash': {'algorithm': 'sha256',
                                         'value': hashlib.sha256(files['data/bench/chart.csv']).hexdigest()},
                                'privacy': 'public'}],
                    'run': {'id': 'export-2026-11-24-0001', 'engine': 'nove-engine', 'engine_version': '0.9.0'}},
    }


def manifest_text(manifest):
    return json.dumps(manifest, ensure_ascii=False, indent=2) + '\n'


def variant(base, change):
    value = copy.deepcopy(base)
    change(value)
    return value


def build(existing):
    """{path under ROOT: bytes} of every file this script writes."""
    files = package_files(existing)
    manifest = example_manifest(files)
    assert manifest_problem(manifest) is None
    files['artifact.json'] = manifest_text(manifest).encode('utf-8')
    out = {PACKAGE / path: data for path, data in files.items()}
    canvas = canvas_files(files['render/chart.png'])
    canvas_m = canvas_manifest(canvas)
    assert manifest_problem(canvas_m) is None
    canvas['artifact.json'] = manifest_text(canvas_m).encode('utf-8')
    out.update({CANVAS_PACKAGE / path: data for path, data in canvas.items()})

    still = variant(manifest, lambda m: m.pop('motion'))
    declared = variant(manifest, lambda m: m.update(motion={
        'kind': 'declared', 'fps': 30, 'duration_s': 2.0, 'loop': False, 'tracks': [
            {'target': 'series:openmvs', 'property': 'progress',
             'keys': [{'t': 0, 'v': 0}, {'t': 1.4, 'v': 1, 'ease': 'out'}]},
            {'target': 'series:propio-v2', 'property': 'progress',
             'keys': [{'t': 0, 'v': 0}, {'t': 1.4, 'v': 1, 'ease': 'out'}]},
            {'target': 'label:speedup', 'property': 'opacity',
             'keys': [{'t': 1.4, 'v': 0}, {'t': 1.8, 'v': 1, 'ease': 'in_out'}]},
            {'target': 'label:speedup', 'property': 'value', 'keys': [{'t': 1.4, 'v': 1}, {'t': 1.8, 'v': SPEEDUP}]}]}))
    personal = variant(still, lambda m: (
        m.update(id='agents-weekly-minutes', kind='chart', title='Minutos por semana con agentes', privacy='personal',
                 release={'by': 'person', 'at': '2026-11-19T18:02:00Z',
                          'what': 'Minutos por semana de mis sesiones de Claude Code, sin títulos ni rutas'}),
        m['lineage']['inputs'][0].update(owner='nuun', dataset='collection:claude-code', privacy='personal')))
    transparent = variant(still, lambda m: m['render'].update(background='transparent', theme='light'))
    unknown_kind = variant(still, lambda m: m.update(kind='sankey', nove_view='v-12'))
    valid = [{'name': 'frames (the example package)', 'text': manifest_text(manifest)},
             {'name': 'still image', 'text': manifest_text(still)},
             {'name': 'declared animation', 'text': manifest_text(declared)},
             {'name': 'personal with release', 'text': manifest_text(personal)},
             {'name': 'transparent background, light theme', 'text': manifest_text(transparent)},
             {'name': 'unknown kind and producer field', 'text': manifest_text(unknown_kind)},
             {'name': 'canvas with PDF and documents (minor version, the canvas package)',
              'text': manifest_text(canvas_m)},
             {'name': 'DOCX only, with a JPEG image (minor version)', 'text': manifest_text(variant(canvas_m, lambda m: (
                 m.update(documents=[m['documents'][1], dict(m['documents'][3], path='media/photo.jpg',
                                                             media_type=JPEG)]))))},
             {'name': 'documents with only images: the other pages of a PNG export (minor version)',
              'text': manifest_text(variant(canvas_m, lambda m: m.update(documents=m['documents'][2:])))},
             {'name': 'PDF next to the SVG (minor version)', 'text': manifest_text(variant(manifest, lambda m: (
                 m['render']['files'].append(dict(canvas_m['render']['files'][1], path='render/chart.pdf')))))}]
    for case in valid:
        assert manifest_problem(load(case['text'])) is None, case['name']

    def drop(name):
        return lambda m: m.pop(name)

    def frame0(change):
        return lambda m: change(m['motion']['frames'][0])

    def track(index, change):
        return lambda m: change(declared_tracks(m)[index])

    def declared_tracks(m):
        return m['motion']['tracks']

    bad = [
        ('not an object', manifest, lambda m: None, 'not_object', True),
        ('no contract', manifest, drop('contract'), 'missing_field', False),
        ('another version', manifest, lambda m: m.update(contract='nu9ve-artifact/2'), 'unsupported_contract', False),
        ('another contract', manifest, lambda m: m.update(contract='nu9ve-data/1'), 'bad_contract', False),
        ('no lineage', manifest, drop('lineage'), 'missing_field', False),
        ('id with capitals', manifest, lambda m: m.update(id='Bench'), 'bad_id', False),
        ('producer without version', manifest, lambda m: m['producer'].pop('version'), 'bad_producer', False),
        ('kind with a space', manifest, lambda m: m.update(kind='bar chart'), 'bad_kind', False),
        ('empty title', manifest, lambda m: m.update(title=''), 'bad_text', False),
        ('title of 201 characters', manifest, lambda m: m.update(title='x' * 201), 'bad_text', False),
        ('created_at with offset', manifest, lambda m: m.update(created_at='2026-11-19T12:00:00-06:00'),
         'bad_time', False),
        ('unknown privacy', manifest, lambda m: m.update(privacy='internal'), 'bad_privacy', False),
        ('personal without release', personal, drop('release'), 'release_missing', False),
        ('release by a program', personal, lambda m: m['release'].update(by='nove'), 'bad_release', False),
        ('no data', manifest, lambda m: m.update(data=[]), 'bad_data', False),
        ('data path with ..', manifest, lambda m: m['data'][0].update(path='../bench.csv'), 'bad_path', False),
        ('frame path with a newline and a second concat line', manifest,
         frame0(lambda f: f.update(path="frames/a.png'\nfile '/Users/x/otra.png")), 'bad_path', False),
        ('data path with a single quote', manifest, lambda m: m['data'][0].update(path="data/it's.csv"), 'bad_path', False),
        ('data path with a space', manifest, lambda m: m['data'][0].update(path='data/bench 2.csv'), 'bad_path', False),
        ('data path with a carriage return', manifest, lambda m: m['data'][0].update(path='data/bench.csv\r'),
         'bad_path', False),
        ('data path with a tab', manifest, lambda m: m['data'][0].update(path='data/\tbench.csv'), 'bad_path', False),
        ('data path not ASCII', manifest, lambda m: m['data'][0].update(path='data/año.csv'), 'bad_path', False),
        ('data path absolute', manifest, lambda m: m['data'][0].update(path='/tmp/bench.csv'), 'bad_path', False),
        ('data path is the manifest', manifest, lambda m: m['data'][0].update(path='artifact.json'), 'bad_path', False),
        ('data as parquet', manifest, lambda m: m['data'][0].update(media_type='application/vnd.apache.parquet'),
         'bad_file', False),
        ('hash in capitals', manifest, lambda m: m['data'][0].update(sha256=m['data'][0]['sha256'].upper()),
         'bad_file', False),
        ('negative bytes', manifest, lambda m: m['data'][0].update(bytes=-1), 'bad_file', False),
        ('data without role', manifest, lambda m: m['data'][0].pop('role'), 'bad_data', False),
        ('two primary', manifest, lambda m: m['data'][1].update(role='primary'), 'no_primary_data', False),
        ('render too small', manifest, lambda m: m['render'].update(width=8), 'bad_render', False),
        ('height as float', manifest, lambda m: m['render'].update(height=540.0), 'bad_render', False),
        ('background in capitals', manifest, lambda m: m['render'].update(background='#ABCDEF'),
         'bad_render', False),
        ('only SVG', manifest, lambda m: m['render']['files'].pop(0), 'render_needs_one_png', False),
        ('two PNG', manifest, lambda m: m['render']['files'].append(
            dict(m['render']['files'][0], path='render/other.png')), 'render_needs_one_png', False),
        ('recipe without params', manifest, lambda m: m['recipe'].pop('params'), 'bad_recipe', False),
        ('no inputs', manifest, lambda m: m['lineage'].update(inputs=[]), 'bad_lineage', False),
        ('input without hash', manifest, lambda m: m['lineage']['inputs'][0].pop('hash'), 'bad_lineage', False),
        ('run without engine', manifest, lambda m: m['lineage']['run'].pop('engine'), 'bad_lineage', False),
        ('public with a restricted input', manifest, lambda m: m['lineage']['inputs'][0].update(privacy='restricted'),
         'privacy_below_inputs', False),
        ('restricted with an unknown-class input', manifest, lambda m: (
            m.update(privacy='restricted'), m['lineage']['inputs'][0].update(privacy='secret')),
         'privacy_below_inputs', False),
        ('motion without loop', manifest, lambda m: m['motion'].pop('loop'), 'bad_motion', False),
        ('fps 0', manifest, lambda m: m['motion'].update(fps=0), 'bad_motion', False),
        ('video motion', manifest, lambda m: m['motion'].update(kind='video'), 'bad_motion', False),
        ('no frames', manifest, lambda m: m['motion'].update(frames=[]), 'bad_motion', False),
        ('frame as JPEG', manifest, frame0(lambda f: f.update(media_type='image/jpeg')), 'bad_file', False),
        ('frame path with backslash', manifest, frame0(lambda f: f.update(path='frames\\00000.png')),
         'bad_path', False),
        ('frame repeats the poster path', manifest, frame0(lambda f: f.update(path='render/chart.png')),
         'duplicate_path', False),
        ('declared without duration', declared, lambda m: m['motion'].pop('duration_s'), 'bad_motion', False),
        ('declared longer than 600 s', declared, lambda m: m['motion'].update(duration_s=601), 'bad_motion', False),
        ('unknown property', declared, track(0, lambda t: t.update(property='color')), 'bad_motion', False),
        ('target with a space', declared, track(0, lambda t: t.update(target='series openmvs')), 'bad_motion', False),
        ('keys out of order', declared, track(0, lambda t: t['keys'].reverse()), 'bad_keys', False),
        ('two keys at the same t', declared, track(0, lambda t: t['keys'][1].update(t=0)), 'bad_keys', False),
        ('key after the end', declared, track(0, lambda t: t['keys'][1].update(t=2.5)), 'bad_keys', False),
        ('progress above 1', declared, track(0, lambda t: t['keys'][1].update(v=1.5)), 'bad_keys', False),
        ('unknown ease', declared, track(0, lambda t: t['keys'][1].update(ease='bounce')), 'bad_keys', False),
        ('two PDF', canvas_m, lambda m: m['render']['files'].append(
            dict(m['render']['files'][1], path='other.pdf')), 'bad_render', False),
        ('PDF as data', canvas_m, lambda m: m['data'][0].update(media_type=PDF), 'bad_file', False),
        ('PDF without a PNG poster', canvas_m, lambda m: m['render']['files'].pop(0), 'render_needs_one_png', False),
        ('documents empty', canvas_m, lambda m: m.update(documents=[]), 'bad_documents', False),
        ('documents not a list', canvas_m, lambda m: m.update(documents={'md': 'document.md'}), 'bad_documents', False),
        ('document as HTML', canvas_m, lambda m: m['documents'][0].update(media_type='text/html'), 'bad_file', False),
        ('document image as SVG', canvas_m, lambda m: m['documents'][3].update(media_type=SVG), 'bad_file', False),
        ('document path with ..', canvas_m, lambda m: m['documents'][0].update(path='../document.md'), 'bad_path',
         False),
        ('document repeats the poster path', canvas_m, lambda m: m['documents'][2].update(path='pages/1-bench.png'),
         'duplicate_path', False),
    ]
    invalid = []
    for name, base, change, problem, raw in bad:
        value = [] if raw else variant(base, change)
        text = manifest_text(value)
        got = manifest_problem(load(text))
        assert got == problem, (name, got, problem)
        invalid.append({'name': name, 'text': text, 'problem': problem})

    def set_value(path, value):
        return {'op': 'set', 'path': path, 'value': value}

    consumer = [
        {'name': 'the example package as it is', 'changes': [], 'allow_personal': False, 'problem': None},
        {'name': 'one byte of the poster changed', 'changes': [{'op': 'flip_byte', 'file': 'render/chart.png'}],
         'allow_personal': False, 'problem': 'hash_mismatch'},
        {'name': 'a frame grew', 'changes': [{'op': 'append_byte', 'file': 'frames/00007.png'}],
         'allow_personal': False, 'problem': 'size_mismatch'},
        {'name': 'a data file is missing', 'changes': [{'op': 'remove', 'file': 'data/bench.json'}],
         'allow_personal': False, 'problem': 'missing_file'},
        {'name': 'a data file is a symbolic link', 'changes': [{'op': 'symlink', 'file': 'data/bench.csv'}],
         'allow_personal': False, 'problem': 'not_a_file'},
        {'name': 'declared width is not the PNG width', 'changes': [set_value(['render', 'width'], 961)],
         'allow_personal': False, 'problem': 'png_size_mismatch'},
        {'name': 'personal, without the consumer action',
         'changes': [set_value(['privacy'], 'personal'), set_value(['release'], personal['release'])],
         'allow_personal': False, 'problem': 'personal_needs_action'},
        {'name': 'personal, with the consumer action',
         'changes': [set_value(['privacy'], 'personal'), set_value(['release'], personal['release'])],
         'allow_personal': True, 'problem': None},
        {'name': 'manifest is not JSON', 'changes': [{'op': 'replace_manifest', 'text': '{"contract": NaN}'}],
         'allow_personal': False, 'problem': 'not_json'},
        {'name': 'no manifest', 'changes': [{'op': 'remove', 'file': 'artifact.json'}],
         'allow_personal': False, 'problem': 'missing_manifest'},
    ]
    canvas_dir = CANVAS_PACKAGE.relative_to(ROOT).as_posix()
    consumer += [dict(case, package=canvas_dir) for case in [
        {'name': 'the canvas package as it is', 'changes': [], 'allow_personal': False, 'problem': None},
        {'name': 'a document image is missing', 'changes': [{'op': 'remove', 'file': 'media/swatch.png'}],
         'allow_personal': False, 'problem': 'missing_file'},
        {'name': 'the DOCX changed', 'changes': [{'op': 'flip_byte', 'file': 'document.docx'}],
         'allow_personal': False, 'problem': 'hash_mismatch'},
        {'name': 'the PDF is not a PDF', 'changes': [{'op': 'replace_file', 'file': 'document.pdf', 'text': 'hola'}],
         'allow_personal': False, 'problem': 'media_type_mismatch'},
        {'name': 'the DOCX is not a ZIP', 'changes': [{'op': 'replace_file', 'file': 'document.docx', 'text': '<w/>'}],
         'allow_personal': False, 'problem': 'media_type_mismatch'},
        {'name': 'a document image is not a PNG',
         'changes': [{'op': 'replace_file', 'file': 'media/swatch.png', 'text': 'GIF89a'}],
         'allow_personal': False, 'problem': 'media_type_mismatch'},
        {'name': 'a document image of any size is fine',
         'changes': [{'op': 'replace_file_from', 'file': 'frames/bench/chart.png', 'from': 'media/swatch.png'}],
         'allow_personal': False, 'problem': None},
    ]]
    document = {
        'contract': 'contracts/nu9ve-artifact-v1.md',
        'regenerate': 'python3 -I scripts/artifact-examples.py',
        'package': 'data/artifact-example-v1/atlas-dsm.nu9ve-artifact',
        'note': 'Manifests go as JSON text. valid/invalid: §2 to §8 (problem names the first rule broken). consumer: '
                'copy the package (the case\'s package, or the default one), apply the changes in order (flip_byte: '
                'xor 0xff into the last byte; append_byte: add 0x00; remove; symlink: replace the file by a link to a '
                'copy of itself outside the package; set: put value at the key path of artifact.json, rewritten as '
                'JSON; replace_manifest: write text as artifact.json; replace_file: write text as the file and set its '
                'bytes and sha256 in every entry of artifact.json with that path; replace_file_from: the same with the '
                'bytes of another file of the package), then open it as a consumer (§9) with allow_personal.',
        'valid': valid,
        'invalid': invalid,
        'consumer': consumer,
    }
    out[OUT] = (json.dumps(document, ensure_ascii=False, indent=2) + '\n').encode('utf-8')
    return out


def apply_changes(package, changes, outside):
    """Applies consumer-case changes to a copy of the example package (used by --check and by the Rust tests)."""
    for change in changes:
        op = change['op']
        if op == 'flip_byte':
            target = package / change['file']
            data = bytearray(target.read_bytes())
            data[-1] ^= 0xff
            target.write_bytes(bytes(data))
        elif op == 'append_byte':
            target = package / change['file']
            target.write_bytes(target.read_bytes() + b'\x00')
        elif op == 'remove':
            (package / change['file']).unlink()
        elif op == 'symlink':
            target = package / change['file']
            copy_path = outside / target.name
            copy_path.write_bytes(target.read_bytes())
            target.unlink()
            target.symlink_to(copy_path)
        elif op == 'set':
            manifest = load((package / 'artifact.json').read_text(encoding='utf-8'))
            node = manifest
            for key in change['path'][:-1]:
                node = node[key]
            node[change['path'][-1]] = change['value']
            (package / 'artifact.json').write_text(manifest_text(manifest), encoding='utf-8')
        elif op == 'replace_manifest':
            (package / 'artifact.json').write_text(change['text'], encoding='utf-8')
        elif op in ('replace_file', 'replace_file_from'):
            data = change['text'].encode('utf-8') if op == 'replace_file' else (package / change['from']).read_bytes()
            (package / change['file']).write_bytes(data)
            manifest = load((package / 'artifact.json').read_text(encoding='utf-8'))
            for listed in files_of(manifest):
                if listed['path'] == change['file']:
                    listed.update(bytes=len(data), sha256=hashlib.sha256(data).hexdigest())
            (package / 'artifact.json').write_text(manifest_text(manifest), encoding='utf-8')
        else:
            raise ValueError('unknown change ' + op)


def check_consumer_cases(text):
    import shutil
    import tempfile
    for case in load(text)['consumer']:
        with tempfile.TemporaryDirectory() as temp:
            copy_dir = Path(temp) / 'package'
            outside = Path(temp) / 'outside'
            outside.mkdir()
            shutil.copytree(ROOT / case['package'] if 'package' in case else PACKAGE, copy_dir)
            apply_changes(copy_dir, case['changes'], outside)
            _, problem = open_package(copy_dir, case['allow_personal'])
            if problem != case['problem']:
                raise ValueError('%s: expected %s, got %s' % (case['name'], case['problem'], problem))


def existing_pngs():
    found = {}
    if PACKAGE.is_dir():
        for path in PACKAGE.rglob('*.png'):
            found[path.relative_to(PACKAGE).as_posix()] = path.read_bytes()
    return found


def main():
    args = sys.argv[1:]
    if args[:1] == ['--package'] and len(args) in (2, 3) and args[2:] in ([], ['--allow-personal']):
        manifest, problem = open_package(args[1], allow_personal=args[2:] == ['--allow-personal'])
        if problem:
            print('artifact: %s' % problem, file=sys.stderr)
            return 1
        motion = manifest.get('motion', {}).get('kind', 'still')
        print('ok: %s:%s, %s, %dx%d, %s' % (manifest['producer']['app'], manifest['id'], manifest['privacy'],
                                          manifest['render']['width'], manifest['render']['height'], motion))
        return 0
    files = build(existing_pngs())
    if args == ['--check']:
        stale = [path for path, data in files.items() if not path.is_file() or path.read_bytes() != data]
        extra = []
        for package in PACKAGES:
            listed = {path for path in files if package in path.parents}
            extra += [path for path in package.rglob('*') if path.is_file() and path not in listed] if package.is_dir() else []
        if stale or extra:
            for path in stale + extra:
                print('out of date: %s' % path.relative_to(ROOT), file=sys.stderr)
            print('regenerate: python3 -I scripts/artifact-examples.py', file=sys.stderr)
            return 1
        for package in PACKAGES:
            _, problem = open_package(package)
            if problem:
                print('example package %s: %s' % (package.name, problem), file=sys.stderr)
                return 1
        try:
            check_consumer_cases(files[OUT].decode('utf-8'))
        except ValueError as error:
            print('consumer cases: %s' % error, file=sys.stderr)
            return 1
        return 0
    if args:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    for package in PACKAGES:
        if package.is_dir():
            listed = {path for path in files if package in path.parents}
            for path in package.rglob('*'):
                if path.is_file() and path not in listed:
                    path.unlink()
    for path, data in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    check_consumer_cases(files[OUT].decode('utf-8'))
    return 0


if __name__ == '__main__':
    sys.exit(main())
