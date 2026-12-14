#!/usr/bin/env python3
"""Writes data/midi/effect-vectors-v1.json, the shared cases of the effects of nu9ve-surface-v1 §4.1.

The functions below are the reference of the contract: how an `effect` message is read (§4.1), the six
built-in effects (seven since `sweep`, 2026-11-30) as pure functions of time, seed and parameters on a profile's face, the layers that dim
them while a recording captures, and how a pixel becomes a light the profile can draw (controller map §1).
`nu9ve-midi` (Rust, `tests/effect_vectors.rs`) passes the same file, with ±1 per channel.

    python3 -I scripts/effect-vectors.py          rewrite the file
    python3 -I scripts/effect-vectors.py --check  fail if the file is not what this script writes
"""

import json
import math
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / 'data' / 'midi' / 'effect-vectors-v1.json'
PROFILE = HERE.parent / 'data' / 'midi' / 'novation-launchpad-pro-v2.json'

KINDS = ('breathe', 'particles', 'converge', 'glow', 'burst', 'finish', 'sweep')
COLORS = ('red', 'orange', 'yellow', 'green', 'cyan', 'blue', 'purple', 'pink', 'white')
# The color an effect draws when it has no `rgb`: the nine of map §2 as exact colors.
NAMED = {'red': (255, 0, 0), 'orange': (255, 128, 0), 'yellow': (255, 255, 0), 'green': (0, 255, 0),
         'cyan': (0, 255, 255), 'blue': (0, 0, 255), 'purple': (128, 0, 255), 'pink': (255, 0, 160),
         'white': (255, 255, 255)}
ID = re.compile(r'[A-Za-z0-9._-]{1,64}')
RGB = re.compile(r'#[0-9a-fA-F]{6}')
MAX_REGION = 128
# One cycle of each kind, in seconds. `once` ends after it.
PERIOD = {'breathe': 4.0, 'particles': None, 'converge': 2.4, 'glow': 3.0, 'burst': 0.7, 'finish': 1.4, 'sweep': 2.0}
# `sweep`: a bar every this many rows; one cycle moves them this far, so the cycle has no seam.
SWEEP_GAP = 4
LEVEL = {'breathe': 0.6, 'glow': 0.35}
ENERGY = 0.5
# §5 of the proposal, by default: while a recording captures, half the brightness and a quarter of the energy.
CAPTURING = {'brightness': 0.5, 'energy': 0.25}
# Palette and on/off profiles: a pixel this bright is the bright color, this dim the `.dim` one.
BRIGHT, DIM = 0.5, 0.15
FPS = 30
FADE = 0.3


def clamp01(x):
    return min(1.0, max(0.0, x))


def number(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v)


def read_effect(message):
    """§4.1: an `effect` message → ('ok', normalized), ('unknown', id) or ('invalid', reason)."""
    if not isinstance(message, dict) or message.get('type') != 'effect':
        return 'invalid', 'not an effect'
    id_ = message.get('id')
    if not isinstance(id_, str) or not ID.fullmatch(id_):
        return 'invalid', 'id'
    kind = message.get('kind')
    if kind not in KINDS:
        return 'unknown', id_
    region = message.get('region', 'all')
    if isinstance(region, list):
        if not region or len(region) > MAX_REGION or not all(isinstance(c, str) and c for c in region):
            return 'invalid', 'region'
        region = list(dict.fromkeys(region))
    elif region not in ('quadrant', 'ring', 'all'):
        return 'invalid', 'region'
    anchor = message.get('anchor')
    if anchor is not None and (not isinstance(anchor, str) or not anchor):
        return 'invalid', 'anchor'
    if region in ('quadrant', 'ring') and anchor is None:
        return 'invalid', 'anchor'
    color = message.get('color', 'white')
    if color not in COLORS:
        return 'invalid', 'color'
    rgb = message.get('rgb')
    rgb = rgb.lower() if isinstance(rgb, str) and RGB.fullmatch(rgb) else None
    energy = clamp01(message['energy']) if number(message.get('energy')) else ENERGY
    level = clamp01(message['level']) if number(message.get('level')) else LEVEL.get(kind, 1.0)
    once = message.get('once') is True
    return 'ok', {'id': id_, 'kind': kind, 'anchor': anchor, 'region': region, 'color': color, 'rgb': rgb,
                  'energy': energy, 'level': level, 'once': once}


def period(effect):
    if effect['kind'] == 'particles':
        return 1.8 - 1.0 * effect['energy']
    return PERIOD[effect['kind']]


# --- seed and hash: 32-bit, the same in every language ---

def fnv1a(text):
    h = 0x811c9dc5
    for b in text.encode('utf-8'):
        h = ((h ^ b) * 0x01000193) & 0xffffffff
    return h


def mix(x):
    x &= 0xffffffff
    x ^= x >> 16
    x = (x * 0x7feb352d) & 0xffffffff
    x ^= x >> 15
    x = (x * 0x846ca68b) & 0xffffffff
    x ^= x >> 16
    return x


def unit(seed, j, k):
    """A number in [0, 1) from the seed, a lane and a cycle."""
    inner = mix(((j * 0x9e3779b9) & 0xffffffff) ^ mix(k & 0xffffffff))
    return mix(seed ^ inner) / 4294967296.0


# --- the face ---

def face(profile):
    """Lit controls with a place on the face: id → (column, row, kind, channel)."""
    fb = profile.get('feedback')
    out = {}
    for c in profile['controls']:
        if 'grid' not in c or c.get('mirrorOf') or fb is None:
            continue
        if not c.get('lit', fb['allControls']):
            continue
        out[c['id']] = (float(c['grid'][0]), float(c['grid'][1]), c['kind'], c['channel'])
    return out


def region_of(effect, controls):
    """The controls an effect may draw on, in profile order, or None when the anchor is not on this face."""
    anchor = effect['anchor']
    if anchor is not None and anchor not in controls:
        return None
    region = effect['region']
    if isinstance(region, list):
        return [c for c in controls if c in region]
    if region == 'all':
        return list(controls)
    ax, ay, akind, achannel = controls[anchor]
    if region == 'ring':
        return [c for c, (x, y, _, _) in controls.items()
                if c != anchor and max(abs(x - ax), abs(y - ay)) <= 2]
    # quadrant: the anchor's grid (its kind and channel) split in halves.
    same = [(x, y) for (x, y, k, ch) in controls.values() if k == akind and ch == achannel]
    x0, x1 = min(p[0] for p in same), max(p[0] for p in same)
    y0, y1 = min(p[1] for p in same), max(p[1] for p in same)
    mx, my = (x0 + x1) / 2, (y0 + y1) / 2
    right, bottom = ax > mx, ay > my
    return [c for c, (x, y, k, ch) in controls.items()
            if k == akind and ch == achannel and (x > mx) == right and (y > my) == bottom]


def center(effect, controls, region):
    if effect['anchor'] is not None:
        x, y, _, _ = controls[effect['anchor']]
        return x, y
    xs = [controls[c][0] for c in region]
    ys = [controls[c][1] for c in region]
    return (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2


def falloff(d, width):
    return max(0.0, 1.0 - d / width)


def intensities(effect, seed, t, controls, capturing=False, on_off=False):
    """id → intensity 0–1 of each control of the region at `t` seconds since the effect started."""
    region = region_of(effect, controls)
    if not region:
        return {}
    kind = effect['kind']
    if on_off:
        # An on/off profile only shows on or off: the moving effects reduce to breathe and finish.
        kind = {'particles': 'breathe', 'converge': 'breathe', 'glow': 'breathe', 'burst': 'finish'}.get(kind, kind)
    energy = effect['energy'] * (CAPTURING['energy'] if capturing else 1.0)
    level = effect['level']
    ax, ay = center(effect, controls, region)
    dist = {c: math.hypot(controls[c][0] - ax, controls[c][1] - ay) for c in region}
    reach = max(1.0, max(dist.values()))
    out = {}
    if kind == 'breathe':
        floor = 0.1 * level
        i = floor + (level - floor) * (0.5 - 0.5 * math.cos(2 * math.pi * t / PERIOD['breathe']))
        out = {c: i for c in region}
    elif kind == 'glow':
        p = PERIOD['glow']
        out = {c: level * (0.8 + 0.2 * math.sin(2 * math.pi * (t / p - dist[c] / 8))) for c in region}
    elif kind in ('particles', 'converge'):
        # Each lane flies toward (particles) or from (converge) a control of the region, so every spark is
        # seen wherever the anchor sits in it.
        targets = sorted((c for c in region if dist[c] > 0),
                         key=lambda c: (math.atan2(controls[c][1] - ay, controls[c][0] - ax), dist[c]))
        if kind == 'particles':
            lanes = math.ceil(energy * 8 - 1e-9)
            p = 1.8 - 1.0 * energy
        else:
            lanes = max(4, math.ceil(energy * 8 - 1e-9))
            p = PERIOD['converge']
        out = {c: 0.0 for c in region}
        for j in range(lanes if targets else 0):
            if kind == 'particles':
                tau = t + unit(seed, j, 0xffff) * p
                k = math.floor(tau / p)
                u = tau / p - k
                target = targets[min(len(targets) - 1, math.floor(unit(seed, j, k) * len(targets)))]
                jitter = (unit(seed, j, k ^ 0x5bd1) - 0.5) * 0.5
            else:
                tau = t + j / lanes * p
                k = math.floor(tau / p)
                u = tau / p - k
                target = targets[min(len(targets) - 1, math.floor((j + unit(seed, j, 0) * 0.5) / lanes * len(targets)))]
                jitter = 0.0
            tx, ty = controls[target][0] - ax, controls[target][1] - ay
            angle = math.atan2(ty, tx) + jitter
            length = math.hypot(tx, ty) + 1
            if kind == 'particles':
                r = u * length
                points = [(r, 1 - u * u, 1.0)]
                if r >= 1:
                    points.append((r - 1, 0.4 * (1 - u * u), 1.0))
            else:
                points = [((1 - u) * length, 0.3 + 0.7 * u, 1.0)]
            for r, b, width in points:
                qx, qy = ax + r * math.cos(angle), ay + r * math.sin(angle)
                for c in region:
                    e = math.hypot(controls[c][0] - qx, controls[c][1] - qy)
                    out[c] = max(out[c], b * falloff(e, width))
        out = {c: level * i for c, i in out.items()}
    elif kind == 'burst':
        u = (t / PERIOD['burst']) % 1.0
        r = u * (reach + 1)
        out = {c: level * (1 - u) * falloff(abs(dist[c] - r), 1.0) for c in region}
    elif kind == 'finish':
        u = (t / PERIOD['finish']) % 1.0
        if u < 0.7:
            front = reach * (1 - u / 0.7)
            out = {c: level * falloff(abs(dist[c] - front), 1.5) for c in region}
        else:
            v = (u - 0.7) / 0.3
            out = {c: level * (1 - v) if dist[c] < 0.5 else 0.0 for c in region}
    elif kind == 'sweep':
        # Bars across the rows of the region that move away from the anchor's row (or from its first row),
        # a bar every SWEEP_GAP rows, each with a dimmer row behind it.
        y0 = controls[effect['anchor']][1] if effect['anchor'] is not None else min(controls[c][1] for c in region)
        u = (t / PERIOD['sweep']) % 1.0
        out = {}
        for c in region:
            w = (u * SWEEP_GAP - abs(controls[c][1] - y0)) % SWEEP_GAP
            out[c] = level * max(0.0, 1 - w / 2)
    if capturing:
        out = {c: i * CAPTURING['brightness'] for c, i in out.items()}
    return {c: clamp01(i) for c, i in out.items()}


def base_rgb(effect):
    if effect['rgb']:
        h = int(effect['rgb'][1:], 16)
        return (h >> 16 & 0xff, h >> 8 & 0xff, h & 0xff)
    return NAMED[effect['color']]


def pixels(effect, seed, t, controls, capturing=False, on_off=False):
    """id → (r, g, b) floats 0–255, only the lit ones."""
    rgb = base_rgb(effect)
    out = {}
    for c, i in intensities(effect, seed, t, controls, capturing, on_off).items():
        if i > 0:
            out[c] = tuple(ch * i for ch in rgb)
    return out


def blend(layers):
    """Several effects on one control: the brightest of each channel (lighten)."""
    out = {}
    for layer in layers:
        for c, px in layer.items():
            old = out.get(c, (0.0, 0.0, 0.0))
            out[c] = tuple(max(a, b) for a, b in zip(old, px))
    return out


def fade(old, new, a):
    """A replaced effect: the old one fades out while the new one fades in, `a` from 0 to 1 in 300 ms."""
    out = {}
    for c in set(old) | set(new):
        o, n = old.get(c, (0.0, 0.0, 0.0)), new.get(c, (0.0, 0.0, 0.0))
        out[c] = tuple(x * (1 - a) + y * a for x, y in zip(o, n))
    return out


def quantize(px, color, feedback):
    """A pixel → the light the profile draws (map §1 and §2): exact color with `rgb`, else the palette."""
    level = max(px) / 255
    if feedback['kind'] == 'onOff':
        return {'color': color} if level >= BRIGHT else None
    rgb = feedback.get('rgb')
    if rgb:
        m = rgb['max']
        levels = [round(ch / 255 * m) for ch in px]
        if not any(levels):
            return None
        # The largest 0–255 value that the profile scales back to the same level: frames that look the
        # same on the device compare equal, so nothing is sent again.
        exact = [(lv * 255) // m for lv in levels]
        return {'color': color, 'rgb': '#%02x%02x%02x' % tuple(exact)}
    if level >= BRIGHT:
        return {'color': color}
    if level >= DIM:
        return {'color': color, 'dim': True}
    return None


def hex_px(px):
    return '#%02x%02x%02x' % tuple(min(255, max(0, round(ch))) for ch in px)


def frame_case(name, message, times, capturing=False, on_off=False, controls=None):
    status, effect = read_effect(message)
    assert status == 'ok', (name, status, effect)
    seed = fnv1a(effect['id'])
    frames = []
    for t in times:
        px = pixels(effect, seed, t, controls, capturing, on_off)
        frames.append({'t': t, 'expect': {c: hex_px(p) for c, p in sorted(px.items()) if hex_px(p) != '#000000'}})
    return {'name': name, 'effect': message, 'capturing': capturing, 'onOff': on_off, 'frames': frames}


def main():
    profile = json.loads(PROFILE.read_text(encoding='utf-8'))
    controls = face(profile)
    feedback = profile['feedback']

    messages = [
        {'type': 'effect', 'id': 'catchup', 'kind': 'particles', 'anchor': 'pad-1-8', 'region': 'quadrant',
         'color': 'cyan', 'rgb': '#3FA9F5', 'energy': 0.7},
        {'type': 'effect', 'id': 'catchup', 'kind': 'converge', 'anchor': 'pad-1-8', 'region': 'quadrant',
         'color': 'cyan', 'rgb': '#3fa9f5'},
        {'type': 'effect', 'id': 'glow', 'kind': 'glow', 'region': 'all', 'color': 'cyan', 'level': 0.35},
        {'type': 'effect', 'id': 'done', 'kind': 'finish', 'anchor': 'pad-1-8', 'region': 'all', 'color': 'cyan',
         'once': True},
        {'type': 'effect', 'id': 'idle', 'kind': 'breathe', 'anchor': 'pad-1-8', 'region': 'ring', 'level': 2,
         'energy': 'much', 'rgb': 'blue'},
        {'type': 'effect', 'id': 'list', 'kind': 'burst', 'anchor': 'pad-1-8', 'region': ['pad-1-7', 'pad-1-7', 'pad-2-8']},
        {'type': 'effect', 'id': 'beat', 'kind': 'strobe', 'region': 'all'},
        {'type': 'effect', 'kind': 'glow'},
        {'type': 'effect', 'id': 'has space', 'kind': 'glow'},
        {'type': 'effect', 'id': 'q', 'kind': 'glow', 'region': 'quadrant'},
        {'type': 'effect', 'id': 'q', 'kind': 'glow', 'region': 'half'},
        {'type': 'effect', 'id': 'q', 'kind': 'glow', 'region': []},
        {'type': 'effect', 'id': 'q', 'kind': 'glow', 'color': 'teal'},
        {'type': 'effect', 'id': 'q', 'kind': 'glow', 'anchor': 7},
    ]
    reads = []
    for m in messages:
        status, value = read_effect(m)
        entry = {'message': m, 'status': status}
        if status == 'ok':
            entry['effect'] = value
        elif status == 'unknown':
            entry['id'] = value
        else:
            entry['problem'] = value
        reads.append(entry)

    times = [0.0, 0.1, 0.25, 0.5, 0.9, 1.3, 2.0, 3.7]
    m = lambda **kw: dict({'type': 'effect'}, **kw)
    frames = [
        frame_case('breathe on the ring', m(id='idle', kind='breathe', anchor='pad-1-8', region='ring', color='cyan',
                                            level=0.3), times, controls=controls),
        frame_case('particles in the quadrant', m(id='catchup', kind='particles', anchor='pad-1-8', region='quadrant',
                                                  color='cyan', rgb='#3fa9f5', energy=0.7), times, controls=controls),
        frame_case('particles while a recording captures', m(id='catchup', kind='particles', anchor='pad-1-8',
                                                             region='quadrant', color='cyan', rgb='#3fa9f5', energy=0.7),
                   times, capturing=True, controls=controls),
        frame_case('no energy, no particles', m(id='catchup', kind='particles', anchor='pad-1-8', region='quadrant',
                                                color='cyan', energy=0), times[:3], controls=controls),
        frame_case('converge in the quadrant', m(id='catchup', kind='converge', anchor='pad-1-8', region='quadrant',
                                                 color='cyan', rgb='#3fa9f5'), times, controls=controls),
        frame_case('glow on everything', m(id='glow', kind='glow', region='all', color='cyan', rgb='#3fa9f5',
                                           level=0.35), times[:4], controls=controls),
        frame_case('burst from the anchor', m(id='go', kind='burst', anchor='pad-1-8', region='all', color='white',
                                              once=True), [0.0, 0.1, 0.3, 0.6], controls=controls),
        frame_case('finish ends on the anchor', m(id='done', kind='finish', anchor='pad-1-8', region='all',
                                                  color='green', once=True), [0.0, 0.4, 0.8, 1.1, 1.3], controls=controls),
        frame_case('a list of controls', m(id='list', kind='glow', anchor='pad-1-8', region=['pad-1-7', 'pad-2-8', 'top-8'],
                                           color='red'), [0.0, 1.0], controls=controls),
        frame_case('sweep from the anchor row', m(id='transfer', kind='sweep', anchor='pad-1-8', region='all',
                                                  color='green', level=0.8), [0.0, 0.25, 0.5, 0.8, 1.3], controls=controls),
        frame_case('sweep with no anchor starts at the first row', m(id='transfer', kind='sweep', region='all',
                                                                     color='green'),
                   [0.0, 0.6], controls=controls),
        frame_case('on/off: particles reduce to breathe', m(id='catchup', kind='particles', anchor='pad-1-8',
                                                            region='quadrant', color='cyan', energy=1),
                   [0.0, 2.0], on_off=True, controls=controls),
    ]

    a = read_effect(m(id='catchup', kind='particles', anchor='pad-1-8', region='quadrant', color='cyan', energy=0.7))[1]
    b = read_effect(m(id='catchup', kind='converge', anchor='pad-1-8', region='quadrant', color='cyan'))[1]
    g = read_effect(m(id='glow', kind='glow', region='all', color='blue', level=0.35))[1]
    seed = fnv1a('catchup')
    composed = {
        'name': 'a replaced effect fades in 300 ms, over a glow, keeping its phase',
        'effects': [m(id='glow', kind='glow', region='all', color='blue', level=0.35),
                    m(id='catchup', kind='particles', anchor='pad-1-8', region='quadrant', color='cyan', energy=0.7)],
        'replace': m(id='catchup', kind='converge', anchor='pad-1-8', region='quadrant', color='cyan'),
        'frames': [],
    }
    for t, since in [(1.0, 0.0), (1.1, 0.1), (1.3, 0.3)]:
        mixed = fade(pixels(a, seed, t, controls), pixels(b, seed, t, controls), clamp01(since / FADE))
        out = blend([pixels(g, fnv1a('glow'), t, controls), mixed])
        composed['frames'].append({'t': t, 'sinceReplace': since,
                                   'expect': {c: hex_px(p) for c, p in sorted(out.items()) if hex_px(p) != '#000000'}})

    on_off = {'kind': 'onOff', 'allControls': True}
    palette = {k: v for k, v in feedback.items() if k != 'rgb'}
    quantized = []
    for px in [(255, 255, 255), (63.75, 168.0, 245.0), (2.0, 2.0, 2.0), (3.0, 0.0, 0.0), (100.0, 40.0, 0.0),
               (30.0, 30.0, 30.0)]:
        quantized.append({'pixel': list(px), 'color': 'cyan', 'rgb': quantize(px, 'cyan', feedback),
                          'palette': quantize(px, 'cyan', palette), 'onOff': quantize(px, 'cyan', on_off)})

    doc = {
        'about': 'Shared cases of nu9ve-surface-v1 §4.1, the effects the agent draws: how an effect message is read, '
                 'the built-in effects as pixels (#rrggbb, before the profile draws them) at given seconds since '
                 'the effect started, a replace that fades over another effect, and how a pixel becomes a light. '
                 'Written by scripts/effect-vectors.py, the reference; nu9ve-midi (Rust) passes the same file with '
                 '±1 per channel. The face is data/midi/novation-launchpad-pro-v2.json. Seeds are FNV-1a 32 of the id.',
        'schemaVersion': 1,
        'regenerate': 'python3 -I scripts/effect-vectors.py',
        'profile': 'novation-launchpad-pro',
        'fps': FPS,
        'fade': FADE,
        'capturing': CAPTURING,
        'thresholds': {'bright': BRIGHT, 'dim': DIM},
        'seeds': {i: fnv1a(i) for i in ['catchup', 'glow', 'done', '']},
        'units': [{'seed': fnv1a('catchup'), 'lane': j, 'cycle': k, 'expect': round(unit(fnv1a('catchup'), j, k), 9)}
                  for j, k in [(0, 0), (1, 0), (3, 7), (7, 0xffff)]],
        'periods': {k: (PERIOD[k] if PERIOD[k] else '1.8 - energy') for k in KINDS},
        'regions': [
            {'effect': m(id='r', kind='glow', anchor='pad-1-8', region='quadrant'),
             'expect': region_of(read_effect(m(id='r', kind='glow', anchor='pad-1-8', region='quadrant'))[1], controls)},
            {'effect': m(id='r', kind='glow', anchor='pad-8-1', region='quadrant'),
             'expect': region_of(read_effect(m(id='r', kind='glow', anchor='pad-8-1', region='quadrant'))[1], controls)},
            {'effect': m(id='r', kind='glow', anchor='pad-1-8', region='ring'),
             'expect': region_of(read_effect(m(id='r', kind='glow', anchor='pad-1-8', region='ring'))[1], controls)},
            {'effect': m(id='r', kind='glow', anchor='nowhere', region='ring'), 'expect': None},
        ],
        'reads': reads,
        'frames': frames,
        'composed': composed,
        'quantize': quantized,
    }
    text = json.dumps(doc, ensure_ascii=False, indent=1, sort_keys=False) + '\n'
    if '--check' in sys.argv:
        sys.exit(0 if OUT.read_text(encoding='utf-8') == text else 1)
    OUT.write_text(text, encoding='utf-8')


if __name__ == '__main__':
    main()
