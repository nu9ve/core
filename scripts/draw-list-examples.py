#!/usr/bin/env python3
"""The reference player of nu9ve-draw-list-v1, and the images of its examples.

  python3 -I scripts/draw-list-examples.py            paints data/draw-list-examples-v1/*.png
  python3 -I scripts/draw-list-examples.py --check    fails if an image is not what this paints, or if a list of
                                                      `invalid` is not rejected with its problem

The lists come from data/draw-list-examples-v1.json, which ts/nu9ve-draw-list/examples/write.ts writes. This paints
them without any graphics API: it computes how much of each pixel a shape covers (16 lines per pixel, exact along
each line), so the image owes nothing to the players it judges. Plain Python, no dependencies.
"""

import json
import math
import pathlib
import struct
import sys
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXAMPLES = ROOT / "data" / "draw-list-examples-v1.json"
IMAGES = ROOT / "data" / "draw-list-examples-v1"

LINES = 16  # scan lines per pixel
CURVE = 48  # straight pieces per curve
ROUND = 64  # sides of a round cap or join
MAX_CLIPS = 7

# Arguments of each order that has a fixed count (§2), its code included.
SIZES = {0: 1, 1: 1, 2: 1, 3: 3, 4: 7, 8: 5, 9: 4, 10: 4, 11: 3, 12: 5, 14: 2}
SEGMENTS = {0: 3, 1: 3, 2: 5, 3: 7, 4: 1}


class Problem(Exception):
    def __init__(self, code, position):
        super().__init__(f"{code} at {position}")
        self.code, self.position = code, position


# --- Reading (§7) ---


def whole(value, low, high):
    return value == int(value) and low <= value <= high


def check(values):
    """Raises the first problem of a list."""
    i = paths = gradients = 0
    clips, saved = 0, []
    while True:
        if i >= len(values):
            raise Problem("truncated", i)
        code = values[i]
        if not (math.isfinite(code) and whole(code, 0, 14)):
            raise Problem("unknown_code", i)
        size = order_size(values, i)
        if i + size > len(values):
            raise Problem("truncated", i)
        a = values[i + 1 : i + size]
        if not all(math.isfinite(v) for v in a):
            raise Problem("bad_value", i)
        good = True
        if code == 0:
            if saved:
                raise Problem("unbalanced", i)
            if i + 1 != len(values):
                raise Problem("trailing", i + 1)
            return
        if code == 1:
            saved.append(clips)
        elif code == 2:
            if not saved:
                raise Problem("unbalanced", i)
            clips = saved.pop()
        elif code == 4:
            good = a[0] * a[3] - a[1] * a[2] != 0
        elif code == 5:
            good = good_path(a[1:])
            paths += 1
        elif code in (6, 7):
            stops = a[5:] if code == 6 else a[7:]
            good = good_stops(stops) and (code == 6 or (a[2] >= 0 and a[5] >= 0))
            gradients += 1
        elif code == 12:
            good = a[0] > 0 and whole(a[1], 0, 2) and whole(a[2], 0, 2) and a[3] > 0
        elif code == 13:
            good = all(v >= 0 for v in a[2:]) and (not a[2:] or any(v > 0 for v in a[2:]))
        elif code == 14:
            good = 0 <= a[0] <= 1
        else:  # 3, 8, 9, 10, 11: a path first
            if not whole(a[0], 0, paths - 1):
                raise Problem("unknown_path", i)
            if code in (9, 11) and not whole(a[1], 0, gradients - 1):
                raise Problem("unknown_gradient", i)
            if code in (8, 10):
                good = whole(a[1], 0, 0xFFFFFF) and 0 <= a[2] <= 1
            if code in (3, 8, 9):
                good = good and whole(a[-1], 0, 1)
            if good and code == 3:
                clips += 1
                if clips > MAX_CLIPS:
                    raise Problem("too_deep", i)
        if not good:
            raise Problem("bad_value", i)
        i += size


def order_size(values, i):
    """How many values the order at `i` takes. A count that is missing or makes no sense is a problem."""
    code = values[i]
    at, each, head = {5: (1, 1, 2), 6: (5, 3, 6), 7: (7, 3, 8), 13: (2, 1, 3)}.get(code, (0, 0, 0))
    if not head:
        return SIZES[code]
    if i + at >= len(values):
        raise Problem("truncated", i)
    count = values[i + at]
    least = 1 if code in (6, 7) else 0
    if not (math.isfinite(count) and whole(count, least, 1 << 24)) or (code == 13 and count % 2):
        raise Problem("bad_value", i)
    return head + each * int(count)


def good_path(data):
    k = 0
    while k < len(data):
        if data[k] not in SEGMENTS or (k == 0 and data[k] != 0):
            return False
        k += SEGMENTS[data[k]]
    return k == len(data)


def good_stops(stops):
    last = 0
    for k in range(0, len(stops), 3):
        if not (last <= stops[k] <= 1 and whole(stops[k + 1], 0, 0xFFFFFF) and 0 <= stops[k + 2] <= 1):
            return False
        last = stops[k]
    return True


# --- Shapes ---


def flatten(data):
    """The subpaths of a path as (points, smooth, closed): `smooth` marks the points inside a curve."""
    done, points, smooth, closed = [], [], [], False
    k, start = 0, (0, 0)

    def finish():
        if len(points) > 1:
            done.append((points, smooth, closed))

    while k < len(data):
        code = data[k]
        p = [(data[j], data[j + 1]) for j in range(k + 1, k + SEGMENTS[code], 2)]
        k += SEGMENTS[code]
        if code == 0 or closed:
            finish()
            start = p[0] if code == 0 else start
            points, smooth, closed = [start], [False], False
        if code == 1:
            points.append(p[0])
            smooth.append(False)
        elif code == 2 or code == 3:
            a = points[-1]
            if code == 2:  # the same curve as a cubic
                q, e = p
                p = [tuple(s + (c - s) * 2 / 3 for s, c in zip(o, q)) for o in (a, e)] + [e]
            for n in range(1, CURVE + 1):
                t = n / CURVE
                u = 1 - t
                w = (u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t)
                points.append(tuple(sum(f * c[axis] for f, c in zip(w, [a] + p)) for axis in (0, 1)))
                smooth.append(n < CURVE)
        elif code == 4:
            closed = True
    finish()
    return done


def dashed(points, smooth, closed, phase, lengths):
    """The painted pieces of a subpath, as open subpaths."""
    if closed:
        points, smooth = points + [points[0]], smooth + [False]
    total = sum(lengths)
    phase %= total
    n = 0
    while phase >= lengths[n]:
        phase -= lengths[n]
        n = (n + 1) % len(lengths)
    left, on = lengths[n] - phase, n % 2 == 0
    pieces, piece, marks = [], [points[0]], [False]
    for a, b, mark in zip(points, points[1:], smooth[1:]):
        length = math.dist(a, b)
        gone = 0
        while length - gone > left:
            gone += left
            at = tuple(p + (q - p) * gone / length for p, q in zip(a, b))
            if on:
                pieces.append((piece + [at], marks + [False], False))
            piece, marks, on = [at], [False], not on
            n = (n + 1) % len(lengths)
            left = lengths[n]
        left -= length - gone
        piece.append(b)
        marks.append(mark)
    if on and len(piece) > 1:
        pieces.append((piece, marks, False))
    return pieces


def outline(points, smooth, closed, width, cap, join, miter):
    """The stroke of a subpath as convex pieces, all turning the same way: together they are one shape."""
    r = width / 2
    kept = [(points[0], smooth[0])]
    for p, mark in zip(points[1:], smooth[1:]):
        if math.dist(p, kept[-1][0]) > 1e-9:
            kept.append((p, mark))
    if closed and len(kept) > 1 and math.dist(kept[0][0], kept[-1][0]) <= 1e-9:
        kept.pop()
    if len(kept) < 2:
        return []
    ends = kept + [kept[0]] if closed else kept
    pieces, turns = [], []
    for (a, _), (b, _) in zip(ends, ends[1:]):
        length = math.dist(a, b)
        d = ((b[0] - a[0]) / length, (b[1] - a[1]) / length)
        n = (-d[1] * r, d[0] * r)
        turns.append((d, n))
        pieces.append([(a[0] + n[0], a[1] + n[1]), (b[0] + n[0], b[1] + n[1]), (b[0] - n[0], b[1] - n[1]), (a[0] - n[0], a[1] - n[1])])

    def disc(p):
        return [(p[0] + r * math.cos(k * math.tau / ROUND), p[1] + r * math.sin(k * math.tau / ROUND)) for k in range(ROUND)]

    count = len(kept)
    for k in range(0 if closed else 1, count if closed else count - 1):
        p, mark = kept[k]
        (d0, n0), (d1, n1) = turns[k - 1], turns[k]
        cross = d0[0] * d1[1] - d0[1] * d1[0]
        side = -1 if cross > 0 else 1  # the outer side of the turn
        a = (p[0] + side * n0[0], p[1] + side * n0[1])
        b = (p[0] + side * n1[0], p[1] + side * n1[1])
        if join == 1 and not mark:
            pieces.append(disc(p))
            continue
        piece = [p, a, b]
        cosine = d0[0] * d1[0] + d0[1] * d1[1]
        half = math.sqrt(max(0, (1 + cosine) / 2))  # of the turn: 1 / half is the miter's length over the width
        if join == 0 and not mark and half > 1e-9 and 1 / half <= miter:
            m = (n0[0] + n1[0], n0[1] + n1[1])
            size = side * r / half / math.hypot(*m)
            piece = [p, a, (p[0] + m[0] * size, p[1] + m[1] * size), b]
        pieces.append(piece)
    if not closed and cap:
        for (p, _), (d, n), way in ((kept[0], turns[0], -1), (kept[-1], turns[-1], 1)):
            if cap == 1:
                pieces.append(disc(p))
            else:
                e = (p[0] + way * d[0] * r, p[1] + way * d[1] * r)
                pieces.append([(p[0] + n[0], p[1] + n[1]), (e[0] + n[0], e[1] + n[1]), (e[0] - n[0], e[1] - n[1]), (p[0] - n[0], p[1] - n[1])])
    for piece in pieces:
        area = sum(p[0] * q[1] - p[1] * q[0] for p, q in zip(piece, piece[1:] + piece[:1]))
        if area < 0:
            piece.reverse()
    return pieces


def moved(points, m):
    return [(m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]) for x, y in points]


def coverage(polygons, even_odd, width, height):
    """How much of each pixel the polygons cover, from 0 to 1."""
    rows = [[] for _ in range(height * LINES)]
    for polygon in polygons:
        for (x0, y0), (x1, y1) in zip(polygon, polygon[1:] + polygon[:1]):
            if y0 == y1:
                continue
            way = 1
            if y0 > y1:
                x0, y0, x1, y1, way = x1, y1, x0, y0, -1
            first = max(0, math.ceil(y0 * LINES - 0.5))
            last = min(len(rows), math.ceil(y1 * LINES - 0.5))
            slope = (x1 - x0) / (y1 - y0)
            for row in range(first, last):
                rows[row].append((x0 + ((row + 0.5) / LINES - y0) * slope, way))
    out = [0.0] * (width * height)
    for row, crossings in enumerate(rows):
        crossings.sort()
        base, winding = row // LINES * width, 0
        for (x0, way), (x1, _) in zip(crossings, crossings[1:]):
            winding += way
            if not (winding % 2 if even_odd else winding):
                continue
            x0, x1 = max(0, x0), min(width, x1)
            if x0 >= x1:
                continue
            p, q = int(x0), min(width - 1, int(x1))
            if p == q:
                out[base + p] += (x1 - x0) / LINES
                continue
            out[base + p] += (p + 1 - x0) / LINES
            for x in range(p + 1, q):
                out[base + x] += 1 / LINES
            out[base + q] += (x1 - q) / LINES
    return [min(1.0, v) for v in out]


# --- Paint ---


def color(rgb, alpha):
    rgb = int(rgb)
    return ((rgb >> 16) / 255, (rgb >> 8 & 255) / 255, (rgb & 255) / 255, alpha)


def gradient(code, a):
    """A function from a point to its color, or None where nothing is painted."""
    head = 4 if code == 6 else 6
    stops = [(a[k], color(a[k + 1], a[k + 2])) for k in range(head + 1, len(a), 3)]

    def at(t):
        if t < stops[0][0]:
            return stops[0][1]
        for (o0, c0), (o1, c1) in zip(stops, stops[1:]):
            if o0 <= t < o1:
                f = (t - o0) / (o1 - o0)
                return tuple(p + (q - p) * f for p, q in zip(c0, c1))
        return stops[-1][1]

    if code == 6:
        x0, y0, dx, dy = a[0], a[1], a[2] - a[0], a[3] - a[1]
        square = dx * dx + dy * dy
        return None if square == 0 else lambda x, y: at(((x - x0) * dx + (y - y0) * dy) / square)
    x0, y0, r0, dx, dy, dr = a[0], a[1], a[2], a[3] - a[0], a[4] - a[1], a[5] - a[2]
    if dx == dy == dr == 0:
        return None

    def radial(x, y):
        # |p - c(t)| = r(t): qa·t² - 2·qb·t + qc = 0
        px, py = x - x0, y - y0
        qa, qb, qc = dx * dx + dy * dy - dr * dr, px * dx + py * dy + r0 * dr, px * px + py * py - r0 * r0
        if abs(qa) <= 1e-9 * max(dx * dx + dy * dy, dr * dr):
            found = [qc / (2 * qb)] if qb else []
        else:
            inside = qb * qb - qa * qc
            found = [(qb + s * math.sqrt(inside)) / qa for s in (1, -1)] if inside >= 0 else []
        found = [t for t in found if r0 + t * dr >= 0]
        return at(max(found)) if found else None

    return radial


def paint(values, width, height):
    """The list on a clear canvas: red, green, blue (premultiplied) and alpha of each pixel."""
    check(values)
    canvas = [[0.0] * (width * height) for _ in range(4)]
    paths, gradients, saved = [], [], []
    state = {"m": (1, 0, 0, 1, 0, 0), "clip": None, "line": (1, 0, 0, 10), "dash": (0, []), "alpha": 1}
    i = 0

    def fill(polygons, even_odd, source):
        cover = coverage([moved(p, state["m"]) for p in polygons], even_odd, width, height)
        m, clip = state["m"], state["clip"]
        det = m[0] * m[3] - m[1] * m[2]
        for at, share in enumerate(cover):
            if clip:
                share *= clip[at]
            if share <= 0:
                continue
            c = source
            if callable(source):
                x, y = at % width + 0.5 - m[4], at // width + 0.5 - m[5]
                c = source((m[3] * x - m[2] * y) / det, (m[0] * y - m[1] * x) / det)
                if c is None:
                    continue
            alpha = c[3] * state["alpha"] * share
            for k in range(3):
                canvas[k][at] = c[k] * alpha + canvas[k][at] * (1 - alpha)
            canvas[3][at] = alpha + canvas[3][at] * (1 - alpha)

    def inside(path):
        return [points for points, _, _ in flatten(paths[int(path)])]

    def stroke(path):
        line, (phase, lengths) = state["line"], state["dash"]
        subpaths = flatten(paths[int(path)])
        if lengths:
            subpaths = [piece for s in subpaths for piece in dashed(*s, phase, lengths)]
        return [piece for s in subpaths for piece in outline(*s, *line)]

    while values[i] != 0:
        code, size = values[i], order_size(values, i)
        a = values[i + 1 : i + size]
        i += size
        if code == 1:
            saved.append(dict(state))
        elif code == 2:
            state = saved.pop()
        elif code == 3:
            cover = coverage([moved(p, state["m"]) for p in inside(a[0])], a[1] == 1, width, height)
            state["clip"] = [p * q for p, q in zip(state["clip"], cover)] if state["clip"] else cover
        elif code == 4:
            state["m"] = a
        elif code == 5:
            paths.append(a[1:])
        elif code in (6, 7):
            gradients.append(gradient(code, a))
        elif code == 8:
            fill(inside(a[0]), a[3] == 1, color(a[1], a[2]))
        elif code == 9 and gradients[int(a[1])]:
            fill(inside(a[0]), a[2] == 1, gradients[int(a[1])])
        elif code == 10:
            fill(stroke(a[0]), False, color(a[1], a[2]))
        elif code == 11 and gradients[int(a[1])]:
            fill(stroke(a[0]), False, gradients[int(a[1])])
        elif code == 12:
            state["line"] = a
        elif code == 13:
            state["dash"] = (a[0], a[2:])
        elif code == 14:
            state["alpha"] = a[0]
    return canvas


# --- PNG: RGBA, 8 bits, not premultiplied ---


def pixels(canvas):
    red, green, blue, alpha = canvas
    out = bytearray()
    for at, a in enumerate(alpha):
        level = round(a * 255)
        out += bytes((*(round(min(1, c[at] / a) * 255) if level else 0 for c in (red, green, blue)), level))
    return bytes(out)


def same(one, other):
    """The same image, give or take 1 in 255: the sine of another system rounds the other way."""
    return one[:2] == other[:2] and len(one[2]) == len(other[2]) and all(
        abs(a - b) <= 1 for a, b in zip(one[2], other[2]))


def write_png(path, width, height, data):
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    rows = b"".join(b"\0" + data[y * width * 4 : (y + 1) * width * 4] for y in range(height))
    head = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"sRGB", b"\0") + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
    )


def read_png(path):
    """Only what write_png writes: the check compares pixels, because zlib's bytes change between versions."""
    raw, i, body = path.read_bytes(), 8, b""
    while i < len(raw):
        size, kind = struct.unpack(">I4s", raw[i : i + 8])
        if kind == b"IHDR":
            width, height = struct.unpack(">II", raw[i + 8 : i + 16])
        if kind == b"IDAT":
            body += raw[i + 8 : i + 8 + size]
        i += size + 12
    rows, stride = zlib.decompress(body), width * 4 + 1
    return width, height, b"".join(rows[y * stride + 1 : (y + 1) * stride] for y in range(height))


def single(values):
    """The numbers of the JSON as the 32-bit ones they stand for."""
    return [struct.unpack("<f", struct.pack("<f", v))[0] for v in values]


def main():
    checking = "--check" in sys.argv[1:]
    examples = json.loads(EXAMPLES.read_text())
    failed = []
    for case in examples["invalid"]:
        try:
            check(single(case["list"]))
            got = None
        except Problem as problem:
            got = (problem.code, problem.position)
        if got != (case["problem"], case["position"]):
            failed.append(f"invalid “{case['name']}”: {got}, not {(case['problem'], case['position'])}")
    IMAGES.mkdir(exist_ok=True)
    expected = set()
    for case in examples["valid"]:
        width, height = case["width"], case["height"]
        data = pixels(paint(single(case["list"]), width, height))
        file = IMAGES / f"{case['name']}.png"
        expected.add(file.name)
        if not checking:
            write_png(file, width, height, data)
        elif not file.exists() or not same(read_png(file), (width, height, data)):
            failed.append(f"{file.relative_to(ROOT)} is not what the list paints")
    for file in IMAGES.glob("*.png"):
        if file.name not in expected:
            failed.append(f"{file.relative_to(ROOT)} belongs to no example")
    if failed:
        sys.exit("\n".join(failed))
    print(f"{len(examples['valid'])} images, {len(examples['invalid'])} rejected lists")


if __name__ == "__main__":
    main()
