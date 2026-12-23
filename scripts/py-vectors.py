#!/usr/bin/env python3
"""Writes data/py-vectors-v1.json: what CPython answers, for rust/nu9ve-py to match.

Run it with CPython 3.14 (Neumaier's `sum` is 3.12+, `random.shuffle` and `str.lower` follow 3.14):

    python3.14 -I scripts/py-vectors.py          rewrite the file
    python3.14 -I scripts/py-vectors.py --check  fail if the file is not what this script writes

Floats travel as the hex of their 64 bits, so no JSON parser rounds them on the way. A case the crate
refuses on purpose (it returns None and the engine answers not_ported) says so with `refused: true`;
the rule for refusing is written next to each section, and the Rust test holds the crate to it.
"""

import hashlib
import json
import math
import random
import struct
import sys
import unicodedata
from pathlib import Path, PurePosixPath

OUT = Path(__file__).resolve().parent.parent / 'data' / 'py-vectors-v1.json'


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', value))[0]


FLOATS = [0.0, -0.0, 4.0, 0.1, 1e16, 1e15, 0.0001, 0.00001, -2.5, 123456789.125, 1.5e-07, 2.0 ** 60, 1 / 3,
          2.675, 0.125, 0.375, 1e-320, 5e-324, 1.7976931348623157e308, 123456.0, 1234567.0, 0.000123456, 9.999995,
          -0.5, 0.5, 1.5, 2.5, 3.5, -2.5, 1e22, 12345678901234567.0,
          # Two shortest texts at the same distance: repr takes the even last digit.
          0.59140777587890625, -1737136758.31640625, 800238925.69140625, 1272089542691403.25, 2.0 ** -44,
          # A JSON reader that does not round to the nearest double changes the last digit of these.
          10.478027277614267, 1789812859.1615043]


def float_section():
    reprs = [{'bits': bits(x), 'repr': repr(x)} for x in FLOATS]
    gs = [{'bits': bits(x), 'text': format(x, 'g')} for x in FLOATS]
    rounds = [{'bits': bits(x), 'digits': d, 'result': bits(round(x, d))}
              for x in FLOATS if abs(x) < 1e300 for d in (0, 1, 2, 3)]
    ints = [{'bits': bits(x), 'result': round(x)} for x in FLOATS if abs(x) <= 9e15]
    parse = []
    for text in ['1', '-2.5', ' 3.0 ', '1e3', '.5', '5.', '+0.1', '1_000', 'inf', 'nan', '١٢', '', '-', '0x10',
                 '1e400', '2.675']:
        plain = text.strip().lstrip('+-')
        accepted = (plain != '' and all(c.isdigit() and c.isascii() or c in '.eE+-' for c in plain)
                    and (plain[0].isascii() and plain[0].isdigit() or plain[0] == '.'))
        try:
            value = float(text)
        except ValueError:
            value = None
        ok = accepted and value is not None and math.isfinite(value)
        parse.append({'text': text, 'bits': bits(value) if ok else None, 'refused': not ok})
    return {'repr': reprs, 'format_g': gs, 'round_to': rounds, 'round_int': ints, 'parse_float': parse}


TEXTS = ['', 'hola', "it's", 'say "hi"', 'both \' and "', 'tab\there', 'line\nbreak\r', 'back\\slash', 'ñandú Straße',
         'ΣΑΣ', 'ǅungla', 'ﬁn ﬂor', 'K', 'nbsp here', 'ctrl\x01', 'zero​width', 'emoji 🎛️', 'İstanbul',
         '  \t spaced \x1c out   ', 'a\r\nb\rc\nd\x0be\x0cf\x1cg h i\x85j', 'trailing\n', 'hello WORLD 3rd',
         "they're bill's friends", 'µ Ωmega', 'ĞÜŞ İ']


def text_section():
    def printable_repr(t):
        return all(c.isprintable() or c in '\n\r\t' for c in t)
    return {
        'repr': [{'text': t, 'repr': repr(t), 'refused': not printable_repr(t)} for t in TEXTS],
        'strip': [{'text': t, 'result': t.strip()} for t in TEXTS],
        'collapse': [{'text': t, 'result': ' '.join(t.split())} for t in TEXTS],
        'lower': [{'text': t, 'result': t.lower()} for t in TEXTS],
        'casefold': [{'text': t, 'result': t.casefold()} for t in TEXTS],
        'title': [{'text': t, 'result': t.title()} for t in TEXTS],
        'splitlines': [{'text': t, 'result': t.splitlines()} for t in TEXTS],
    }


DOCS = ['null', 'true', '0', '-7', '12345678901234567890', '2.5', '1e16', '0.1', '-0.0', '1e-05', '"ñ\\u0001\\"\\\\/"',
        '[]', '{}', '[1, [2, []], {}]', '{"b": [1, 2.50, "ñ"], "a": null, "c": {"z": 1, "y": {}}}',
        '{"é": "\\ud83c\\udf9b", "a": [true, false]}']
STYLES = [
    {'indent': None, 'sort_keys': False, 'ensure_ascii': True, 'compact': False},
    {'indent': None, 'sort_keys': True, 'ensure_ascii': True, 'compact': True},
    {'indent': None, 'sort_keys': True, 'ensure_ascii': False, 'compact': True},
    {'indent': 2, 'sort_keys': False, 'ensure_ascii': False, 'compact': False},
    {'indent': 1, 'sort_keys': True, 'ensure_ascii': True, 'compact': False},
    {'indent': None, 'sort_keys': False, 'ensure_ascii': False, 'compact': True},
]


def keys_sorted(value):
    """Whether every object in `value` already has its keys sorted, so a sorted map writes it the same."""
    if isinstance(value, dict):
        return list(value) == sorted(value) and all(keys_sorted(v) for v in value.values())
    if isinstance(value, list):
        return all(keys_sorted(v) for v in value)
    return True


def json_section():
    dumps = []
    for doc in DOCS:
        value = json.loads(doc)
        for style in STYLES:
            kwargs = {'indent': style['indent'], 'sort_keys': style['sort_keys'], 'ensure_ascii': style['ensure_ascii']}
            if style['compact']:
                kwargs['separators'] = (',', ':')
            # Without sort_keys the output keeps insertion order, which a Rust map keeps only with
            # serde_json's preserve_order: the test runs those cases only then.
            dumps.append({'value': doc, 'style': style, 'text': json.dumps(value, **kwargs),
                          'needs_order': not style['sort_keys'] and not keys_sorted(value)})
    pairs = [('1', '1.0'), ('true', '1'), ('false', '0.0'), ('1', '"1"'), ('null', 'null'), ('[1, 2]', '[1.0, 2]'),
             ('{"a": 1}', '{"a": true}'), ('{"a": 1}', '{"b": 1}'), ('0.1', '0.1'), ('[]', '{}'),
             ('12345678901234567890', '12345678901234567890'), ('"a"', '"a"')]
    eq = [{'a': a, 'b': b, 'result': json.loads(a) == json.loads(b)} for a, b in pairs]
    truthy = [{'value': d, 'result': bool(json.loads(d))} for d in DOCS + ['""', '"0"', '0.0']]
    return {'dumps': dumps, 'eq': eq, 'truthy': truthy}


def num(value):
    return {'int': value} if isinstance(value, int) else {'float': bits(value)}


def num_section():
    lists = [[1, 2, 3], [1, 2.5], [0.1] * 10, [1e16, 1.0, -1e16], [2.5, 1], [], [-0.0], [1, 1.0], [1.0, 1], [3, -2, 7.5, 7.5],
             [0.1, 0.2, 0.3], [1e308, 1e308]]
    sums = [{'items': [num(x) for x in items], 'result': num(sum(items))} for items in lists]
    extremes = [{'items': [num(x) for x in items], 'max': num(max(items)), 'min': num(min(items))}
                for items in lists if items]
    floordiv = [{'a': num(a), 'b': num(b), 'result': num(a // b)}
                for a, b in [(7, 2), (-7, 2), (7, -2), (-7, -2), (7.5, 2), (-7.5, 2), (6, 3)]]
    literals = []
    for text in ['0', ' 42 ', '-17', '+5', '1_000', '_1', '1__0', '1_', '', '3.0', '0x10', '١٢',
                 '170141183460469231731687303715884105727', '170141183460469231731687303715884105728', '007']:
        unsupported = not text.strip().isascii()
        try:
            value = int(text)
        except ValueError:
            value = None
        if value is not None and not -(2 ** 127) <= value < 2 ** 127:
            unsupported = True
        result = 'unsupported' if unsupported else ('invalid' if value is None else str(value))
        literals.append({'text': text, 'result': result})
    return {'sum': sums, 'extremes': extremes, 'floordiv': floordiv, 'int_literal': literals}


PATHS = ['', '.', '/', '//', '///a', '//a//b/', 'a/../b', './x', '/a/./b/', 'a/b.tar.gz', '/x/.hidden', 'dir/', 'name.',
         'a/b']


def path_section():
    normalize = [{'text': t, 'result': str(PurePosixPath(t))} for t in PATHS]
    names = [{'text': t, 'result': PurePosixPath(t).name} for t in PATHS]
    parents = [{'text': t, 'result': str(PurePosixPath(t).parent)} for t in PATHS]
    joins = [{'base': b, 'child': c, 'result': str(PurePosixPath(b) / c)}
             for b, c in [('/root', 'overlays/assets//x.png'), ('a', '/abs'), ('a/', './b'), ('', 'x'), ('/', '..')]]
    suffixes = []
    for t in PATHS:
        for suffix in ['.mp4', '']:
            name = PurePosixPath(t).name
            refused = name in ('', '.') or name.endswith('.')
            try:
                result = str(PurePosixPath(t).with_suffix(suffix))
            except ValueError:
                result = None
                refused = True
            suffixes.append({'text': t, 'suffix': suffix, 'result': None if refused else result, 'refused': refused})
    return {'normalize': normalize, 'name': names, 'parent': parents, 'join': joins, 'with_suffix': suffixes}


def random_section():
    cases = []
    for seed in [0, 1, 42, 2 ** 32 + 5, 2 ** 64 - 1, 'clip-7', '', 'ñandú']:
        r = random.Random(seed)
        draws = [bits(r.random()) for _ in range(5)]
        r = random.Random(seed)
        below = [r.randrange(n) for n in (1, 2, 3, 10, 1000, 2 ** 31)]
        r = random.Random(seed)
        shuffled = list(range(10))
        r.shuffle(shuffled)
        r = random.Random(seed)
        choices = [r.choice('abcdefgh') for _ in range(4)]
        r = random.Random(seed)
        sample = r.sample(range(21), 5)
        r = random.Random(seed)
        uniform = bits(r.uniform(-3.0, 7.0))
        cases.append({'seed': seed, 'random': draws, 'randbelow': below, 'shuffle': shuffled, 'choice': choices,
                      'sample': sample, 'uniform': uniform})
    return cases


def math_section():
    pairs = [(3.0, 4.0), (1e-310, 1e-310), (1e308, 1e308), (0.1, 0.2), (-5.5, 12.25), (0.0, -0.0), (1.0, 1e-17),
             (123456.789, 0.000321)]
    hypot = [{'x': bits(x), 'y': bits(y), 'result': bits(math.hypot(x, y))} for x, y in pairs]
    triples = [{'values': [bits(v) for v in vs], 'result': bits(math.hypot(*vs))}
               for vs in [(1.0, 2.0, 3.0), (0.1, 0.1, 0.1, 0.1), (5e-324, 5e-324, 1.0)]]
    powers = [{'x': bits(x), 'y': bits(y), 'result': bits(x ** y)}
              for x, y in [(2.0, 0.5), (10.0, -3.0), (1.0001, 10000.0), (0.5, 3.3), (7.0, 1 / 3)]]
    sha1 = [{'text': t, 'hex': hashlib.sha1(t.encode()).hexdigest()} for t in ['', 'abc', 'a' * 1000, 'ñandú']]
    return {'hypot': hypot, 'hypot_n': triples, 'pow': powers, 'sha1': sha1}


ISO = ['2026-11-04', '2026-11-04 16:32:12', '2026-11-04T16:32', '2026-11-04T16:32:12.123', '2026-11-04T16:32:12.123456',
       '2026-11-04T16:32:12-07:00', '2026-11-04T16:32:12+05:30:15', '0001-01-01', '9999-12-31T23:59:59.999999',
       '2024-02-29T00:00:00+00:00', '2026-11-04T16:32:12.5000', '2026-13-01', '2026/11/04', '2026-11-04T1:2',
       '2026-02-30', '2026-11-04T24:00:00']


def time_section():
    from datetime import datetime, timezone
    parse = []
    for text in ISO:
        # nu9ve-time takes Python 3.7-3.10's fromisoformat; 3.11+ also takes `Z`, week dates and 1-digit
        # fractions, which it refuses on purpose. The vectors keep to forms both versions answer alike.
        try:
            value = datetime.fromisoformat(text)
            iso = value.isoformat()
        except ValueError:
            iso = None
        # Accepted only by 3.11+: a 4-digit fraction and the hour 24.
        refused = iso is not None and (text.endswith('.5000') or 'T24:' in text)
        parse.append({'text': text, 'isoformat': iso, 'refused': refused})
    stamps = [{'t': bits(t), 'isoformat': datetime.fromtimestamp(t, timezone.utc).isoformat()}
              for t in [0.0, -0.25, 1778000000.0000005, 1783000000.123456, 1.5, -86400.000001, 1700000000.9999996]]
    formats = []
    for text in ['2026-11-04T06:02:09', '1999-01-31T23:00:00', '2000-07-15T12:34:56']:
        value = datetime.fromisoformat(text)
        for pattern in ['%Y-%m-%d %H:%M:%S', '%y%b%d', '%d/%m/%Y %%', '%H%M%S-%Y']:
            formats.append({'text': text, 'pattern': pattern, 'result': value.strftime(pattern)})
    return {'fromisoformat': parse, 'fromtimestamp_utc': stamps, 'strftime': formats}


def build():
    if sys.version_info[:2] != (3, 14):
        raise SystemExit('Write the vectors with CPython 3.14, not %s.' % sys.version.split()[0])
    document = {
        'contract': 'rust/nu9ve-py',
        'regenerate': 'python3.14 -I scripts/py-vectors.py',
        'python': '.'.join(map(str, sys.version_info[:3])),
        'unicode': unicodedata.unidata_version,
        'note': 'Floats are the hex of their 64 bits. `refused: true` marks a case nu9ve-py answers None on '
                'purpose (the engine says not_ported); the rest must match CPython exactly.',
        'float': float_section(),
        'text': text_section(),
        'json': json_section(),
        'num': num_section(),
        'paths': path_section(),
        'random': random_section(),
        'math': math_section(),
        'time': time_section(),
    }
    return json.dumps(document, ensure_ascii=False, indent=1) + '\n'


def main():
    args = sys.argv[1:]
    text = build()
    if args == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3.14 -I scripts/py-vectors.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if args:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
