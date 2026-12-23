#!/usr/bin/env python3
"""Writes data/json-vectors-v1.json, the vectors of contracts/nu9ve-json-v1.md.

The oracle is CPython's json module with the contract's exact arguments, the same call nüün makes in
media/common.py (`canonical`). Every input is JSON text, so each language parses it with its own reader
before writing canonical bytes; that is how the vectors also catch a reader that turns 1e-7 into 1e-07
too early or an integer into a float.

    python3 -I scripts/json-vectors.py          rewrite the file
    python3 -I scripts/json-vectors.py --check  fail if the file is not what this script writes
"""

import hashlib
import json
import sys
import uuid
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'json-vectors-v1.json'


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':'), allow_nan=False).encode('utf-8')


# (name, JSON text). Grouped by what they test.
ACCEPTED = [
    # Key order: by code point, which is UTF-8 byte order and not UTF-16 order.
    ('keys_sorted', '{"b": 1, "a": 2, "c": 3}'),
    ('keys_nested', '{"z": {"y": 1, "x": [{"b": 1, "a": 2}]}, "a": null}'),
    ('keys_case', '{"a": 1, "B": 2, "_": 3, "A": 4, "1": 5}'),
    ('keys_non_ascii', '{"é": 1, "z": 2, "Á": 3, "ñ": 4}'),
    ('keys_astral_after_bmp', '{"\\uffff": 1, "\\ud83d\\ude00": 2, "\\ue000": 3}'),
    ('keys_duplicate_last_wins', '{"a": 1, "a": 2}'),
    ('empty_object', '{}'),
    ('empty_array', '[]'),
    ('array_order_kept', '[3, 1, 2]'),
    ('literals', '[true, false, null]'),
    # Integers.
    ('int_zero', '0'),
    ('int_negative', '-42'),
    ('int_i64_max', '9223372036854775807'),
    ('int_i64_min', '-9223372036854775808'),
    ('int_u64_max', '18446744073709551615'),
    # Decimals: Python's float repr, shortest digits that round-trip.
    ('float_integral', '1.0'),
    ('float_integral_large', '100.0'),
    ('float_exponent_integral', '1e2'),
    ('float_tenth', '0.1'),
    ('float_sum_classic', '0.30000000000000004'),
    ('float_negative_zero', '-0.0'),
    ('float_zero', '0.0'),
    ('float_fixed_small', '0.0001'),
    ('float_sci_small', '0.00001'),
    ('float_sci_tiny', '1e-7'),
    ('float_fixed_largest', '1234567890123456.0'),
    ('float_sci_large', '1e16'),
    ('float_sci_large_digits', '12345678901234568.0'),
    ('float_17_digits', '1234567890123.4568'),
    ('float_sci_big', '1.5e300'),
    ('float_subnormal', '-2.5e-310'),
    ('float_min_positive', '5e-324'),
    ('float_max', '1.7976931348623157e308'),
    ('float_many_digits', '0.12345678901234568'),
    ('float_rounds_to_shortest', '0.1000000000000000055511151231257827'),
    ('float_exponent_upper', '2E-3'),
    # A reader that does not round to the nearest double changes the last digit of about one in ten of these.
    ('float_reads_nearest', '10.478027277614267'),
    ('float_reads_nearest_list', '[14.613973572684927, 1789812859.1615043, 9037.137137137137, -7.609666419769839e-160]'),
    # Halfway between two doubles: the even one.
    ('float_tie_more_digits', '9007199254740993.0'),
    ('float_tie_sci', '12345678901234567.0'),
    # Two shortest texts at the same distance from the double: the even last digit.
    ('float_shortest_tie', '0.59140777587890625'),
    ('float_shortest_tie_list', '[-1737136758.31640625, 800238925.69140625, 1272089542691403.25, 5.6843418860808015e-14]'),
    # Strings: Python's escapes with ensure_ascii=False.
    ('string_escapes', '"a\\"b\\\\c\\n\\r\\t\\b\\f"'),
    ('string_controls', '"\\u0000\\u0001\\u001f"'),
    ('string_slash_not_escaped', '"a\\/b"'),
    ('string_del_kept', '"\\u007f"'),
    ('string_line_separators_kept', '"\\u2028\\u2029"'),
    ('string_non_ascii_kept', '"ñandú — 東京"'),
    ('string_astral_kept', '"\\ud83c\\udfac 🎬"'),
    ('string_combining_not_normalized', '["é", "e\\u0301"]'),
    ('string_bom_kept', '"\\ufeffx"'),
    # The two shapes of the error envelope (rpc-serve).
    ('envelope_ok', '{"id": 7, "ok": true, "data": {"items": [], "total": 0}}'),
    ('envelope_error', '{"id": null, "ok": false, "error": {"code": "read_only", "message": "No se puede escribir."}}'),
    ('mixed_document', '{"version": 1, "plan": {"units": [{"bytes": 1048576, "ratio": 0.5, "name": "C0001.MP4"}], "created_at": "2026-11-16T10:00:00Z"}, "ok": true}'),
]

# Inputs no implementation may turn into canonical bytes. Python reads some of them and fails while
# writing; a strict reader fails while reading. Either is a pass.
REJECTED = [
    ('nan', '[NaN]', 'NaN no es JSON y allow_nan=False lo rechaza'),
    ('infinity', '[Infinity]', 'Infinity no es JSON'),
    ('negative_infinity', '[-Infinity]', '-Infinity no es JSON'),
    ('float_overflow', '[1e400]', 'Se sale de un double: Python lo lee como inf y luego lo rechaza'),
    ('lone_high_surrogate', '"\\ud800"', 'Un surrogate suelto no se puede escribir en UTF-8'),
    ('lone_low_surrogate', '"\\udc00x"', 'Un surrogate suelto no se puede escribir en UTF-8'),
]

# Inputs where the implementations differ today (contract §8). Producers must not write them.
LIMITS = [
    ('int_negative_zero', '-0', 'serde_json lo lee como el float -0.0 y escribe -0.0'),
    ('int_beyond_u64', '18446744073709551616', 'serde_json lo lee como float y escribe 1.8446744073709552e+19'),
    ('int_below_i64', '-9223372036854775809', 'serde_json lo lee como float y escribe -9.223372036854776e+18'),
]

# Name-based ids (uuid5). The namespace of the suite is uuid.NAMESPACE_URL.
UUID5 = [
    ('6ba7b811-9dad-11d1-80b4-00c04fd430c8', 'http://python.org/'),
    ('6ba7b811-9dad-11d1-80b4-00c04fd430c8', ''),
    ('6ba7b811-9dad-11d1-80b4-00c04fd430c8', 'nu9ve-living:/Volumes/A|b|c'),
    ('6ba7b811-9dad-11d1-80b4-00c04fd430c8', 'ñandú:🎬'),
    ('6ba7b810-9dad-11d1-80b4-00c04fd430c8', 'python.org'),
]


def accepted(name, text):
    value = json.loads(text)
    data = canonical(value)
    return {'name': name, 'input': text, 'canonical': data.decode('utf-8'),
            'digest': hashlib.sha256(data).hexdigest()}


def rejected(name, text, why):
    try:
        canonical(json.loads(text))
    except (ValueError, UnicodeEncodeError):
        return {'name': name, 'input': text, 'why': why}
    raise SystemExit('json-vectors: {} was accepted by the oracle'.format(name))


def build():
    content_id = {'source': 'card-A', 'members': ['C0001.MP4', 'C0002.MP4']}
    digest = hashlib.sha256(canonical(content_id)).hexdigest()
    return {
        'contract': 'nu9ve-json-v1',
        'oracle': "CPython json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':'), "
                  "allow_nan=False).encode('utf-8')",
        'regenerate': 'python3 -I scripts/json-vectors.py',
        'accepted': [accepted(n, t) for n, t in ACCEPTED],
        'rejected': [rejected(n, t, w) for n, t, w in REJECTED],
        'limits': [dict(accepted(n, t), why=w) for n, t, w in LIMITS],
        'uuid5': [{'namespace': ns, 'name': name, 'uuid': str(uuid.uuid5(uuid.UUID(ns), name))} for ns, name in UUID5],
        'content_id': {
            'value': content_id,
            'digest': digest,
            'uuid': str(uuid.uuid5(uuid.NAMESPACE_URL, digest)),
        },
    }


def render():
    return json.dumps(build(), ensure_ascii=False, indent=2) + '\n'


def main():
    text = render()
    if sys.argv[1:] == ['--check']:
        if not OUT.exists() or OUT.read_text(encoding='utf-8') != text:
            raise SystemExit('json-vectors: {} is stale. Run python3 -I scripts/json-vectors.py'.format(OUT))
        return
    if sys.argv[1:]:
        raise SystemExit(__doc__)
    OUT.write_text(text, encoding='utf-8')
    print('Wrote {}: {} accepted, {} rejected, {} uuid5.'.format(OUT.name, len(ACCEPTED), len(REJECTED), len(UUID5)))


if __name__ == '__main__':
    main()
