#!/usr/bin/env python3
"""Writes data/engine-examples-v1.json, the examples of contracts/nu9ve-engine-v1.md.

Every message is JSON *text*, so each language reads it with its own parser: that is how an example catches a
reader that turns an id beyond 64 bits into a float. The functions below are a reference of the client rules
(envelope, id match, engine_info, the two envelopes of nove's transition, frames, shadow outcome); writing the
file runs every example through them, so an example that contradicts the contract is never written.

    python3 -I scripts/engine-examples.py          rewrite the file
    python3 -I scripts/engine-examples.py --check  fail if the file is not what this script writes
    python3 -I scripts/engine-examples.py --server /path/to/engine serve
    python3 -I scripts/engine-examples.py --framed --server /path/to/engine serve-stdio
"""

import json
import re
import subprocess
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'engine-examples-v1.json'
CODE = re.compile(r'[a-z_]{1,64}')
REASON = re.compile(r'[a-z_]{1,40}')
MAX_FRAME = 1024 * 1024
MAX_DIFFS = 20


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


def valid_id(value):
    """§2.1: an integer, a string or null; never a bool or a float."""
    return value is None or isinstance(value, str) or (isinstance(value, int) and not isinstance(value, bool))


def envelope_problem(text):
    """§3 as a client reads it: None when the envelope is valid, otherwise why not."""
    try:
        value = load(text)
    except ValueError:
        return 'not_json'
    if not isinstance(value, dict):
        return 'not_object'
    if 'id' not in value or not valid_id(value['id']):
        return 'bad_id'
    if not isinstance(value.get('ok'), bool):
        return 'bad_ok'
    if value['ok']:
        return None if 'data' in value and 'error' not in value else 'data_and_error'
    if 'data' in value or not isinstance(value.get('error'), dict):
        return 'data_and_error'
    error = value['error']
    if not isinstance(error.get('code'), str) or not CODE.fullmatch(error['code']):
        return 'bad_code'
    if not isinstance(error.get('message'), str):
        return 'bad_message'
    if error['code'] == 'not_ported' and not (isinstance(error.get('reason'), str) and REASON.fullmatch(error['reason'])):
        return 'not_ported_without_reason'
    return None


def same_id(sent, received):
    """§2.1: same JSON type and same value (7 is not "7", 7 is not 7.0)."""
    a, b = load(sent), load(received)
    return type(a) is type(b) and a == b


def engine_info_problem(text):
    """§4: the fields every engine_info has."""
    data = load(text)
    for key in ('contract', 'protocol', 'engine', 'version'):
        if not isinstance(data.get(key), str) or not data[key]:
            return 'missing_' + key
    if data['contract'] != 'nu9ve-engine/1':
        return 'other_contract'
    if not re.fullmatch(r'[a-z0-9-]+/[0-9]+', data['protocol']):
        return 'bad_protocol'
    for key in ('capabilities', 'ported', 'native'):
        if not isinstance(data.get(key), list) or not all(isinstance(item, str) for item in data[key]):
            return 'missing_' + key
    if set(data['ported']) & set(data['native']):
        return 'ported_and_native_overlap'
    return None


def from_either(text):
    """§12.3 step 1: the v1 envelope as a nove client reads either envelope; None when it is neither."""
    value = load(text)
    if not isinstance(value, dict):
        return None
    if isinstance(value.get('ok'), bool):
        return value if envelope_problem(text) is None else None
    if isinstance(value.get('request_id'), str) and ('result' in value or 'error' in value):
        error = value.get('error')
        if error is not None:
            return {'id': value['request_id'], 'ok': False, 'error': error}
        return {'id': value['request_id'], 'ok': True, 'data': value['result']}
    return None


def frame(payload):
    """§1: 4-byte big-endian length, then the UTF-8 JSON."""
    body = payload.encode('utf-8')
    assert 0 < len(body) <= MAX_FRAME
    return (len(body).to_bytes(4, 'big') + body).hex()


def differences(python, rust, path='$', out=None):
    """§10: JSON paths that differ, strict on type: 1 is not 1.0 and true is not 1 (§13, decision 2)."""
    out = [] if out is None else out
    if len(out) > MAX_DIFFS:
        return out
    if isinstance(python, dict) and isinstance(rust, dict):
        for key in sorted(set(python) | set(rust)):
            if key not in python or key not in rust:
                out.append(path + '.' + key)
            else:
                differences(python[key], rust[key], path + '.' + key, out)
    elif isinstance(python, list) and isinstance(rust, list):
        if len(python) != len(rust):
            out.append(path + '.length')
        for index, (a, b) in enumerate(zip(python, rust)):
            differences(a, b, '%s[%d]' % (path, index), out)
    elif type(python) is not type(rust) or python != rust:
        out.append(path)
    return out


def shadow(oracle_text, candidate_text, volatile=()):
    """§10: the outcome of one read answered by both engines (both envelopes already valid)."""
    oracle, candidate = load(oracle_text), load(candidate_text)
    if not candidate['ok'] and candidate['error']['code'] == 'not_ported':
        return {'outcome': 'not_ported', 'reason': candidate['error']['reason']}
    if not oracle['ok'] or not candidate['ok']:
        codes = [None if e['ok'] else e['error']['code'] for e in (oracle, candidate)]
        return {'outcome': 'same_error' if codes[0] == codes[1] else 'error_mismatch',
                'oracle_error': codes[0], 'candidate_error': codes[1]}
    left, right = oracle['data'], candidate['data']
    for key in volatile:
        if isinstance(left, dict) and isinstance(right, dict) and key in left and key in right:
            left, right = dict(left, **{key: None}), dict(right, **{key: None})
    found = differences(left, right)
    return {'outcome': 'diff', 'diffs': found[:MAX_DIFFS]} if found else {'outcome': 'same'}


VALID = [
    ('ok_integer_id', '{"id":7,"ok":true,"data":{"title":"Día 1"}}'),
    ('ok_string_id', '{"id":"handshake","ok":true,"data":[]}'),
    ('ok_null_id', '{"id":null,"ok":true,"data":null}'),
    ('ok_big_integer_id', '{"id":18446744073709551616,"ok":true,"data":1}'),
    ('ok_unknown_top_level_field', '{"id":7,"ok":true,"data":{},"command":"projects"}'),
    ('error', '{"id":7,"ok":false,"error":{"code":"project_not_found","message":"No project manifest."}}'),
    ('error_extra_fields', '{"id":"a","ok":false,"error":{"code":"engine_busy","message":"Queue full","retryable":true,"retry_after_seconds":2}}'),
    ('not_ported_with_reason', '{"id":9,"ok":false,"error":{"code":"not_ported","message":"This method is available in the Python engine.","reason":"method_unavailable"}}'),
    ('indented_once', '{\n  "id": null,\n  "ok": true,\n  "data": {"a": 1}\n}'),
]

INVALID = [
    ('not_json', '{"id":7,"ok":true', 'not_json'),
    ('nan', '{"id":7,"ok":true,"data":NaN}', 'not_json'),
    ('array', '[{"id":7,"ok":true,"data":1}]', 'not_object'),
    ('no_id', '{"ok":true,"data":1}', 'bad_id'),
    ('float_id', '{"id":7.0,"ok":true,"data":1}', 'bad_id'),
    ('bool_id', '{"id":true,"ok":true,"data":1}', 'bad_id'),
    ('ok_as_string', '{"id":7,"ok":"true","data":1}', 'bad_ok'),
    ('ok_without_data', '{"id":7,"ok":true}', 'data_and_error'),
    ('ok_with_error', '{"id":7,"ok":true,"data":1,"error":{"code":"x","message":"y"}}', 'data_and_error'),
    ('error_with_data', '{"id":7,"ok":false,"data":1,"error":{"code":"x","message":"y"}}', 'data_and_error'),
    ('error_as_string', '{"id":7,"ok":false,"error":"read_only"}', 'data_and_error'),
    ('code_uppercase', '{"id":7,"ok":false,"error":{"code":"ReadOnly","message":"y"}}', 'bad_code'),
    ('code_with_digits', '{"id":7,"ok":false,"error":{"code":"error_2","message":"y"}}', 'bad_code'),
    ('no_message', '{"id":7,"ok":false,"error":{"code":"read_only"}}', 'bad_message'),
    ('not_ported_without_reason', '{"id":7,"ok":false,"error":{"code":"not_ported","message":"Method not ported to the Rust engine yet: volumes"}}', 'not_ported_without_reason'),
    ('nove_legacy_is_not_v1', '{"protocol":1,"request_id":"a1","result":{"stopping":true},"error":null}', 'bad_id'),
]

ID_MATCH = [
    ('same_integer', '7', '7', True),
    ('same_string', '"7"', '"7"', True),
    ('integer_is_not_string', '7', '"7"', False),
    ('integer_is_not_float', '7', '7.0', False),
    ('big_integer_exact', '18446744073709551616', '18446744073709551616', True),
    ('big_integer_as_float', '18446744073709551616', '1.8446744073709552e+19', False),
    ('null', 'null', 'null', True),
]

# What any engine answers. `response` is null when the engine writes nothing; `id` is JSON text.
# `pad_bytes`: the request gets a "pad" string of that many "a", far over the 1 MiB limit.
SERVER = [
    ('engine_info', '{"id":1,"method":"engine_info"}', {'id': '1', 'ok': True}),
    ('engine_info_empty_params', '{"id":1,"method":"engine_info","params":{}}', {'id': '1', 'ok': True}),
    ('id_missing_is_null', '{"method":"engine_info"}', {'id': 'null', 'ok': True}),
    ('id_string', '{"id":"handshake","method":"engine_info"}', {'id': '"handshake"', 'ok': True}),
    ('id_beyond_64_bits', '{"id":18446744073709551616,"method":"engine_info"}', {'id': '18446744073709551616', 'ok': True}),
    ('id_negative', '{"id":-1,"method":"engine_info"}', {'id': '-1', 'ok': True}),
    ('unknown_fields_ignored', '{"id":2,"method":"engine_info","protocol":1,"later":true}', {'id': '2', 'ok': True}),
    ('unknown_method', '{"id":3,"method":"no_such_method_in_any_engine"}', {'id': '3', 'ok': False, 'code': 'unknown_method'}),
    ('params_array', '{"id":4,"method":"engine_info","params":[]}', {'id': '4', 'ok': False, 'code': 'invalid_params'}),
    ('params_string', '{"id":4,"method":"engine_info","params":"{}"}', {'id': '4', 'ok': False, 'code': 'invalid_params'}),
    ('method_missing', '{"id":5}', {'id': '5', 'ok': False, 'code': 'invalid_request'}),
    ('method_not_string', '{"id":5,"method":7}', {'id': '5', 'ok': False, 'code': 'invalid_request'}),
    ('id_float', '{"id":1.5,"method":"engine_info"}', {'id': 'null', 'ok': False, 'code': 'invalid_request'}),
    ('id_exponent', '{"id":1e3,"method":"engine_info"}', {'id': 'null', 'ok': False, 'code': 'invalid_request'}),
    ('id_bool', '{"id":true,"method":"engine_info"}', {'id': 'null', 'ok': False, 'code': 'invalid_request'}),
    ('id_object', '{"id":{"n":1},"method":"engine_info"}', {'id': 'null', 'ok': False, 'code': 'invalid_request'}),
    ('not_json', '{"id":6,"method":', {'id': 'null', 'ok': False, 'code': 'invalid_request'}),
    ('not_object', '["engine_info"]', {'id': 'null', 'ok': False, 'code': 'invalid_request'}),
    ('blank_line', '   ', None),
]
TOO_LARGE = {'name': 'too_large_then_continue', 'pad_bytes': 2 * 1024 * 1024,
             'request': '{"id":8,"method":"engine_info","pad":"<pad>"}',
             'response': {'id': 'null', 'ok': False, 'code': 'request_too_large'},
             'then': {'request': '{"id":9,"method":"engine_info"}', 'response': {'id': '9', 'ok': True}}}

ENGINE_INFO_VALID = [
    ('clipper_like', '{"contract":"nu9ve-engine/1","protocol":"clipper-engine/1","engine":"rust","version":"0.1.0","capabilities":[],"ported":["engine_info","project_summary"],"native":["score_levels"],"queue_views":["tui","cli"]}'),
    ('nuun_like', '{"contract":"nu9ve-engine/1","protocol":"nuun-media/1","engine":"python","version":"0.1.0","capabilities":[],"ported":["engine_info","recipe","snapshot"],"native":[]}'),
    ('no_oracle', '{"contract":"nu9ve-engine/1","protocol":"nove/1","engine":"rust","version":"0.11.0","capabilities":["web_watches_v1"],"ported":[],"native":["engine_info","hello","snapshot"],"limits":{"request_bytes":1048576,"response_bytes":1048576}}'),
]
ENGINE_INFO_INVALID = [
    ('clipper_today', '{"engine":"rust","protocol":"clipper-engine/1","ported":["engine_info"],"native":[]}', 'missing_contract'),
    ('nuun_today', '{"engine":"rust","version":"0.1.0","ported":["recipe"],"writes":[],"once":[]}', 'missing_contract'),
    ('other_contract', '{"contract":"nu9ve-engine/2","protocol":"x/1","engine":"rust","version":"1","capabilities":[],"ported":[],"native":[]}', 'other_contract'),
    ('protocol_without_major', '{"contract":"nu9ve-engine/1","protocol":"clipper-engine","engine":"rust","version":"1","capabilities":[],"ported":[],"native":[]}', 'bad_protocol'),
    ('overlap', '{"contract":"nu9ve-engine/1","protocol":"x/1","engine":"rust","version":"1","capabilities":[],"ported":["a"],"native":["a"]}', 'ported_and_native_overlap'),
]

FRAMES = [
    ('engine_info', '{"id":1,"method":"engine_info"}'),
    ('non_ascii', '{"id":"ñ","ok":true,"data":"Día"}'),
]

NOVE_EITHER = [
    ('legacy_result', '{"protocol":1,"request_id":"a1","result":{"stopping":true},"error":null}',
     {'id': 'a1', 'ok': True, 'data': {'stopping': True}}),
    ('legacy_error', '{"protocol":1,"request_id":"a2","result":null,"error":{"code":"engine_busy","message":"IPC queue is full","retryable":true}}',
     {'id': 'a2', 'ok': False, 'error': {'code': 'engine_busy', 'message': 'IPC queue is full', 'retryable': True}}),
    ('legacy_unreadable_request', '{"protocol":1,"request_id":"","result":null,"error":{"code":"invalid_json","message":"JSON does not match the versioned contract","retryable":false}}',
     {'id': '', 'ok': False, 'error': {'code': 'invalid_json', 'message': 'JSON does not match the versioned contract', 'retryable': False}}),
    ('v1', '{"id":"a3","ok":true,"data":[]}', {'id': 'a3', 'ok': True, 'data': []}),
    ('neither', '{"protocol":1,"data":1}', None),
]

SHADOW = [
    ('same', '{"id":1,"ok":true,"data":{"a":[1,2]}}', '{"id":1,"ok":true,"data":{"a":[1,2]}}', ()),
    ('diff_value_and_missing_key', '{"id":1,"ok":true,"data":{"a":[1,2],"b":"x"}}', '{"id":1,"ok":true,"data":{"a":[1,3]}}', ()),
    ('diff_integer_is_not_float', '{"id":1,"ok":true,"data":{"n":1}}', '{"id":1,"ok":true,"data":{"n":1.0}}', ()),
    ('diff_bool_is_not_integer', '{"id":1,"ok":true,"data":[true]}', '{"id":1,"ok":true,"data":[1]}', ()),
    ('diff_length', '{"id":1,"ok":true,"data":[1,2,3]}', '{"id":1,"ok":true,"data":[1,2]}', ()),
    ('volatile_removed', '{"id":1,"ok":true,"data":{"checked_at":"2026-11-16T10:00:00","n":1}}',
     '{"id":1,"ok":true,"data":{"checked_at":"2026-11-16T10:00:01","n":1}}', ('checked_at',)),
    ('volatile_presence_compared', '{"id":1,"ok":true,"data":{"generated_at":"2026-11-16T10:00:00"}}',
     '{"id":1,"ok":true,"data":{}}', ('generated_at',)),
    ('not_ported', '{"id":1,"ok":true,"data":1}',
     '{"id":1,"ok":false,"error":{"code":"not_ported","message":"m","reason":"platform_unavailable"}}', ()),
    ('same_error', '{"id":1,"ok":false,"error":{"code":"project_not_found","message":"a"}}',
     '{"id":1,"ok":false,"error":{"code":"project_not_found","message":"b"}}', ()),
    ('error_mismatch', '{"id":1,"ok":true,"data":1}',
     '{"id":1,"ok":false,"error":{"code":"internal_error","message":"m"}}', ()),
]


def build():
    examples = {
        'contract': 'nu9ve-engine-v1',
        'regenerate': 'python3 -I scripts/engine-examples.py',
        'note': 'Every message is JSON text: parse it with the language under test. Ids are JSON text too.',
        'envelopes': {
            'valid': [{'name': n, 'text': t} for n, t in VALID],
            'invalid': [{'name': n, 'text': t, 'why': w} for n, t, w in INVALID],
        },
        'id_match': [{'name': n, 'sent': s, 'received': r, 'match': m} for n, s, r, m in ID_MATCH],
        'server': [{'name': n, 'request': q, 'response': r} for n, q, r in SERVER] + [TOO_LARGE],
        'engine_info': {
            'valid': [{'name': n, 'data': t} for n, t in ENGINE_INFO_VALID],
            'invalid': [{'name': n, 'data': t, 'why': w} for n, t, w in ENGINE_INFO_INVALID],
        },
        'frames': [{'name': n, 'payload': p, 'hex': frame(p)} for n, p in FRAMES],
        'nove_either_envelope': [{'name': n, 'text': t, 'v1': v} for n, t, v in NOVE_EITHER],
        'shadow': [dict({'name': n, 'oracle': o, 'candidate': c, 'volatile': list(v)}, **shadow(o, c, v))
                   for n, o, c, v in SHADOW],
    }
    verify(examples)
    return json.dumps(examples, ensure_ascii=False, indent=2) + '\n'


def verify(examples):
    """Each example agrees with the reference rules above; any disagreement stops the write."""
    for item in examples['envelopes']['valid']:
        assert envelope_problem(item['text']) is None, item['name']
    for item in examples['envelopes']['invalid']:
        assert envelope_problem(item['text']) == item['why'], (item['name'], envelope_problem(item['text']))
    for item in examples['id_match']:
        assert same_id(item['sent'], item['received']) == item['match'], item['name']
    for item in examples['server']:
        response = item['response']
        if response is not None:
            assert valid_id(load(response['id'])), item['name']
            assert response['ok'] or CODE.fullmatch(response['code']), item['name']
    for item in examples['engine_info']['valid']:
        assert engine_info_problem(item['data']) is None, item['name']
    for item in examples['engine_info']['invalid']:
        assert engine_info_problem(item['data']) == item['why'], (item['name'], engine_info_problem(item['data']))
    for item in examples['nove_either_envelope']:
        assert from_either(item['text']) == item['v1'], item['name']
    for item in examples['shadow']:
        for text in (item['oracle'], item['candidate']):
            assert envelope_problem(text) is None, item['name']
    # The big id survives Python's own reader, which is why the file keeps ids as text.
    assert load('18446744073709551616') == 2 ** 64


def framed_replies(wire):
    offset = 0
    while offset < len(wire):
        header = wire[offset:offset + 4]
        size = int.from_bytes(header, 'big')
        offset += 4
        end = offset + size
        if len(header) != 4 or not 0 < size <= MAX_FRAME or end > len(wire):
            raise ValueError('invalid response frame')
        yield wire[offset:end]
        offset = end


def run_server(command, framed):
    cases = json.loads(OUT.read_text(encoding='utf-8'))['server']
    wire = bytearray()
    expected = []

    def send(name, request, response):
        data = request.encode('utf-8')
        if framed:
            wire.extend(len(data).to_bytes(4, 'big'))
            wire.extend(data)
            if response is None:
                # Whitespace is ignored only in line mode. A frame must hold a JSON object.
                response = {'id': 'null', 'ok': False, 'code': 'invalid_request'}
        else:
            wire.extend(data + b'\n')
        if response is not None:
            expected.append((name, response))

    for case in cases:
        request = case['request']
        if 'pad_bytes' in case:
            request = request.replace('<pad>', 'a' * case['pad_bytes'])
        send(case['name'], request, case['response'])
        if 'then' in case:
            send(case['name'] + ' (continued)', **case['then'])

    result = subprocess.run(command, input=wire, stdout=subprocess.PIPE, check=True, timeout=30)
    if framed:
        replies = list(framed_replies(result.stdout))
    else:
        if not result.stdout.endswith(b'\n'):
            raise ValueError('missing final newline')
        replies = result.stdout[:-1].split(b'\n')
    if len(replies) != len(expected):
        raise ValueError('expected %d replies, received %d' % (len(expected), len(replies)))
    for wire_reply, (name, want) in zip(replies, expected):
        text = wire_reply.decode('utf-8')
        problem = envelope_problem(text)
        if problem:
            raise ValueError('%s: %s' % (name, problem))
        reply = load(text)
        expected_id = load(want['id'])
        if type(reply['id']) is not type(expected_id) or reply['id'] != expected_id:
            raise ValueError('%s: wrong response id' % name)
        if reply['ok'] != want['ok']:
            raise ValueError('%s: wrong ok status' % name)
        if reply['ok']:
            if not isinstance(reply['data'], dict):
                raise ValueError('%s: engine_info must return an object' % name)
            problem = engine_info_problem(json.dumps(reply['data']))
            if problem:
                raise ValueError('%s: %s' % (name, problem))
        elif reply['error']['code'] != want['code']:
            raise ValueError('%s: expected error %s, received %s' % (name, want['code'], reply['error']['code']))
    print('%d/%d engine cases passed (%s).' % (len(cases), len(cases), 'frames' if framed else 'NDJSON'))


def main():
    args = sys.argv[1:]
    framed = args[:1] == ['--framed']
    server = args[1:] if framed else args
    if server[:1] == ['--server'] and len(server) > 1:
        try:
            run_server(server[1:], framed)
        except (ValueError, OSError, subprocess.SubprocessError) as error:
            print('engine examples: %s' % error, file=sys.stderr)
            return 1
        return 0
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/engine-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
