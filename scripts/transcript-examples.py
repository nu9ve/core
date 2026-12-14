#!/usr/bin/env python3
"""Writes data/transcript-examples-v1.json, the examples of contracts/nu9ve-transcript-v1.md.

Documents go as JSON *text*, so each language reads them with its own parser. The functions below are the
reference of the contract (one document, its normal form, a line of live captions); writing the file runs every
example through them, so an example that contradicts the contract is never written.

    python3 -I scripts/transcript-examples.py          rewrite the file
    python3 -I scripts/transcript-examples.py --check  fail if the file is not what this script writes
"""

import json
import math
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'transcript-examples-v1.json'

CONTRACT = 'nu9ve-transcript/1'
MAX_DOCUMENT = 64 * 1024 * 1024
MAX_LINE = 16 * 1024
MAX_SAFE = 2 ** 53 - 1
REQUIRED = ('contract', 'duration', 'text', 'words', 'segments')
LANGUAGE = re.compile(r'[a-z]{2,3}(-[A-Za-z0-9]{2,8})*')
PROVIDER = re.compile(r'[a-z][a-z0-9_]{0,63}')
CAPTION_KINDS = ('partial', 'final')
# §3: a gap longer than this, or a segment longer than that, starts a new segment.
GAP_S = 0.9
SPAN_S = 8.0
# §3: the shortest a row lasts.
MIN_S = 0.001
# Unicode's White_Space property, the only characters §3 trims.
WHITE_SPACE = frozenset(
    [chr(c) for c in range(0x09, 0x0E)] + [' ', '\x85', '\xa0', ' ']
    + [chr(c) for c in range(0x2000, 0x200B)] + [' ', ' ', ' ', ' ', '　'])


def control(ch, allow_lines=False):
    if allow_lines and ch in '\n\r\t':
        return False
    c = ord(ch)
    return c < 0x20 or 0x7f <= c <= 0x9f


def short_text(value, limit):
    """1 to limit code points, no control characters."""
    return isinstance(value, str) and 1 <= len(value) <= limit and not any(control(c) for c in value)


def number(value):
    """A finite JSON number; booleans are not numbers."""
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def optional(doc, key, ok):
    return key not in doc or doc[key] is None or ok(doc[key])


def row_ok(row, text_key, extra):
    if not isinstance(row, dict):
        return False
    if not (number(row.get('start')) and number(row.get('end')) and isinstance(row.get(text_key), str)):
        return False
    if not optional(row, 'confidence', lambda c: number(c) and 0 <= c <= 1):
        return False
    if not optional(row, 'speaker_id', lambda s: short_text(s, 64)):
        return False
    return extra(row)


def event_kind_ok(row):
    kind = row.get('kind')
    return isinstance(kind, str) and len(kind) <= 64 and not any(control(c) for c in kind)


def rows_ok(value, text_key, extra=lambda row: True):
    return isinstance(value, list) and all(row_ok(r, text_key, extra) for r in value)


def shape_problem(doc):
    """§2 without the normal form: the first reason doc is not a transcript, or None."""
    if not isinstance(doc, dict):
        return 'not_object'
    for key in REQUIRED:
        if key not in doc:
            return 'missing_' + key
    if doc['contract'] != CONTRACT:
        return 'unknown_contract'
    if not (number(doc['duration']) and doc['duration'] >= 0):
        return 'bad_duration'
    if not optional(doc, 'language', lambda v: isinstance(v, str) and LANGUAGE.fullmatch(v)):
        return 'bad_language'
    if not optional(doc, 'provider', lambda v: isinstance(v, str) and PROVIDER.fullmatch(v)):
        return 'bad_provider'
    if not optional(doc, 'model', lambda v: short_text(v, 256)):
        return 'bad_model'
    if not optional(doc, 'revision', lambda v: short_text(v, 128)):
        return 'bad_revision'
    if not optional(doc, 'epoch_us', lambda v: isinstance(v, int) and not isinstance(v, bool) and 0 <= v <= MAX_SAFE):
        return 'bad_epoch'
    if not isinstance(doc['text'], str):
        return 'bad_text'
    if not rows_ok(doc['words'], 'word'):
        return 'bad_words'
    if not rows_ok(doc['segments'], 'text'):
        return 'bad_segments'
    if not optional(doc, 'events', lambda v: rows_ok(v, 'text', event_kind_ok)):
        return 'bad_events'
    return None


def problem_of(doc):
    """§2.4 on a parsed value: None when it is a transcript in normal form."""
    found = shape_problem(doc)
    if found:
        return found
    normal = normalize(doc)
    if any(normal[k] != doc.get(k, []) for k in ('text', 'words', 'segments', 'events')):
        return 'not_canonical'
    return None


def reject_constant(name):
    raise ValueError(name)


def parse(raw):
    return json.loads(raw, parse_constant=reject_constant)


def problem(raw):
    """§2.4 on a document's bytes."""
    if len(raw) > MAX_DOCUMENT:
        return 'too_large'
    if raw.startswith(b'\xef\xbb\xbf'):
        return 'bom'
    try:
        doc = parse(raw.decode('utf-8'))
    except (UnicodeDecodeError, ValueError):
        return 'not_json'
    return problem_of(doc)


def clean(text, allow_lines=False):
    """§3: every control character becomes a space, then White_Space is trimmed from both ends."""
    text = ''.join(' ' if control(c, allow_lines) else c for c in text)
    start, end = 0, len(text)
    while start < end and text[start] in WHITE_SPACE:
        start += 1
    while end > start and text[end - 1] in WHITE_SPACE:
        end -= 1
    return text[start:end]


def clamp(start, end, duration, event):
    start = max(0.0, start)
    end = max(start + MIN_S, end)
    if duration > 0:
        start = min(start, max(0.0, duration - MIN_S) if event else duration)
        end = min(max(start + MIN_S, end), duration)
    return float(start), float(end)


def by_time(rows):
    """Stable: rows with the same times keep their order."""
    return sorted(rows, key=lambda r: (r['start'], r['end']))


def normal_rows(rows, text_key, duration):
    """§3: times clamped first, then sorted by them, then empty rows dropped."""
    out = []
    for row in rows:
        row = dict(row)
        row['start'], row['end'] = clamp(row['start'], row['end'], duration, False)
        row[text_key] = clean(row[text_key])
        out.append(row)
    return [r for r in by_time(out) if r[text_key] and r['end'] > r['start']]


def normal_events(rows, duration):
    """§3: events keep their text as it is; only a blank one is dropped."""
    out = []
    for row in rows:
        row = dict(row)
        row['start'], row['end'] = clamp(row['start'], row['end'], duration, True)
        out.append(row)
    return [r for r in by_time(out) if clean(r['text'])]


def segments_from(words):
    """§3: words grouped while the gap is at most GAP_S and the segment at most SPAN_S."""
    segments, current = [], []

    def flush():
        text = clean(' '.join(w['word'] for w in current))
        segments.append({'start': current[0]['start'], 'end': current[-1]['end'], 'text': text})

    for word in words:
        if current and (word['start'] - current[-1]['end'] > GAP_S or word['end'] - current[0]['start'] > SPAN_S):
            flush()
            current = []
        current.append(word)
    if current:
        flush()
    return segments


def normalize(doc):
    """§3: the normal form of a document that passes shape_problem."""
    duration = doc['duration']
    words = normal_rows(doc['words'], 'word', duration)
    segments = normal_rows(doc['segments'], 'text', duration)
    if not segments and words:
        segments = segments_from(words)
    events = normal_events(doc.get('events') or [], duration)
    text = clean(doc['text'], allow_lines=True)
    if not text:
        text = clean(' '.join(s['text'] for s in segments))
    out = dict(doc)
    out.update({'text': text, 'words': words, 'segments': segments, 'events': events})
    return out


def caption_problem(raw):
    """§4: the first reason a line of captions.ndjson is not one, or None."""
    if len(raw) > MAX_LINE:
        return 'too_large'
    try:
        line = parse(raw.decode('utf-8'))
    except (UnicodeDecodeError, ValueError):
        return 'not_json'
    if not isinstance(line, dict):
        return 'not_object'
    for key in ('t', 'u', 'kind', 'text'):
        if key not in line:
            return 'missing_' + key
    if not (number(line['t']) and line['t'] >= 0):
        return 'bad_t'
    if not (isinstance(line['u'], int) and not isinstance(line['u'], bool) and 0 <= line['u'] <= MAX_SAFE):
        return 'bad_u'
    if line['kind'] not in CAPTION_KINDS:
        return 'bad_kind'
    if not isinstance(line['text'], str) or any(control(c) for c in line['text']):
        return 'bad_text'
    return None


def captions_view(lines):
    """§4: what a viewer shows after reading lines in order: the finals so far and the open partial, if any."""
    finals, partial = {}, None
    for raw in lines:
        if caption_problem(raw.encode('utf-8')):
            continue
        line = json.loads(raw)
        u = line['u']
        if u in finals:
            continue
        if line['kind'] == 'final':
            finals[u] = line['text']
            if partial and partial['u'] == u:
                partial = None
        elif partial is None or u >= partial['u']:
            partial = {'u': u, 'text': line['text']}
    return {'finals': [finals[u] for u in sorted(finals)], 'partial': partial['text'] if partial else None}


# --- examples ----------------------------------------------------------------------------------------------

def text(value):
    return json.dumps(value, ensure_ascii=False)


VALID = {
    'contract': CONTRACT,
    'language': 'es-MX',
    'provider': 'qwen3_asr_mlx',
    'model': 'mlx-community/Qwen3-ASR-1.7B-8bit',
    'revision': None,
    'epoch_us': 1765648931000000,
    'duration': 4.2,
    'text': 'Hola, esto es una nota.',
    'words': [
        {'start': 0.12, 'end': 0.5, 'word': 'Hola,', 'confidence': 0.98},
        {'start': 0.6, 'end': 0.8, 'word': 'esto', 'confidence': 0.95},
        {'start': 0.82, 'end': 0.95, 'word': 'es', 'confidence': None},
        {'start': 1.0, 'end': 1.1, 'word': 'una', 'speaker_id': 'a'},
        {'start': 1.12, 'end': 1.6, 'word': 'nota.', 'speaker_id': 'a'},
    ],
    'segments': [{'start': 0.12, 'end': 1.6, 'text': 'Hola, esto es una nota.'}],
    'events': [{'start': 2.0, 'end': 2.5, 'kind': 'laughter', 'text': '[risas]'}],
}


def changed(**fields):
    doc = json.loads(json.dumps(VALID))
    for key, value in fields.items():
        if value is DROP:
            del doc[key]
        else:
            doc[key] = value
    return doc


DROP = object()
# Replaced by pad times 'a' before reading, so the file stays small.
PAD = '@PAD@'
MINIMAL = {'contract': CONTRACT, 'duration': 0, 'text': '', 'words': [], 'segments': []}


def build():
    records = []

    def record(name, raw, expected, pad=0):
        got = problem(raw.replace(PAD, 'a' * pad).encode('utf-8'))
        assert got == expected, (name, got, expected)
        records.append({'name': name, 'text': raw, 'pad': pad, 'problem': expected})

    record('a full transcript', text(VALID), None)
    record('the minimal transcript (nothing said)', text(MINIMAL), None)
    record('unknown fields are kept and ignored',
           text(changed(**{'x-example-app': {'cues': [1, 2]}, 'capabilities': {'word_timestamps': True}})), None)
    record('unknown fields in a row are kept and ignored',
           text(changed(words=[dict(w, channel='left') for w in VALID['words']])), None)
    record('integer times are numbers', text(changed(
        duration=4, words=[], segments=[{'start': 0, 'end': 2, 'text': 'Hola'}], text='Hola', events=[])), None)
    record('events may be absent', text(changed(events=DROP)), None)
    record('optional fields may be null', text(changed(language=None, provider=None, model=None, epoch_us=None)), None)
    record('a text with lines', text(changed(text='Hola,\nesto es una nota.')), None)
    record('a byte order mark', '﻿' + text(VALID), 'bom')
    record('not JSON', '{"contract": ', 'not_json')
    record('NaN is not JSON', text(VALID).replace('4.2', 'NaN', 1), 'not_json')
    record('a list', '[]', 'not_object')
    for key in REQUIRED:
        record(f'no {key}', text(changed(**{key: DROP})), 'missing_' + key)
    record('another contract', text(changed(contract='nu9ve-transcript/2')), 'unknown_contract')
    record('a negative duration', text(changed(duration=-1)), 'bad_duration')
    record('a duration as text', text(changed(duration='4.2')), 'bad_duration')
    record('a boolean duration', text(changed(duration=True)), 'bad_duration')
    record('a language with an underscore', text(changed(language='es_MX')), 'bad_language')
    record('a provider with capitals', text(changed(provider='Qwen')), 'bad_provider')
    record('an empty model', text(changed(model='')), 'bad_model')
    record('a model with a newline', text(changed(model='a\nb')), 'bad_model')
    record('an empty revision', text(changed(revision='')), 'bad_revision')
    record('a negative epoch', text(changed(epoch_us=-1)), 'bad_epoch')
    record('a decimal epoch', text(changed(epoch_us=1.5)), 'bad_epoch')
    record('a text that is not text', text(changed(text=None)), 'bad_text')
    record('a word without end', text(changed(words=[{'start': 0.1, 'word': 'Hola'}])), 'bad_words')
    record('a word as a number', text(changed(words=[{'start': 0.1, 'end': 0.2, 'word': 1}])), 'bad_words')
    record('a confidence over one', text(changed(words=[dict(VALID['words'][0], confidence=1.5)])), 'bad_words')
    record('an empty speaker', text(changed(words=[dict(VALID['words'][0], speaker_id='')])), 'bad_words')
    record('words that are not a list', text(changed(words={})), 'bad_words')
    record('a segment without text', text(changed(segments=[{'start': 0.1, 'end': 0.2}])), 'bad_segments')
    record('an event without kind', text(changed(events=[{'start': 2.0, 'end': 2.5, 'text': '[risas]'}])),
           'bad_events')
    record('an event kind with a newline', text(changed(events=[{'start': 2.0, 'end': 2.5, 'kind': 'a\nb',
                                                                 'text': 'x'}])), 'bad_events')
    record('an event keeps its text and kind as they are', text(changed(events=[
        {'start': 2.0, 'end': 2.5, 'kind': ' MUSIC ', 'text': ' [risas] '}])), None)
    record('words out of order', text(changed(words=list(reversed(VALID['words'])))), 'not_canonical')
    record('a word with spaces around it', text(changed(words=[dict(VALID['words'][0], word=' Hola, ')]
                                                        + VALID['words'][1:])), 'not_canonical')
    record('a word after the end of the audio', text(changed(duration=1.0)), 'not_canonical')
    record('words without segments', text(changed(segments=[])), 'not_canonical')
    record('an empty text with segments', text(changed(text='')), 'not_canonical')
    record('a word that lasts nothing', text(changed(
        words=[{'start': 0.5, 'end': 0.5, 'word': 'a'}], segments=[{'start': 0.5, 'end': 0.501, 'text': 'a'}],
        text='a', events=[])), 'not_canonical')
    record('a document over its limit', text(changed(text='@PAD@')), 'too_large', pad=MAX_DOCUMENT)

    normals = []

    def normal(name, doc, expect=None):
        assert shape_problem(doc) is None, name
        out = normalize(doc)
        assert problem_of(out) is None, (name, problem_of(out))
        assert normalize(out) == out, name
        if expect:
            assert expect(out), (name, out)
        normals.append({'name': name, 'input': text(doc), 'output': out})

    base = {'contract': CONTRACT, 'duration': 10.0, 'text': ''}

    normal('already normal', VALID, lambda o: o == VALID)
    normal('rows are sorted by start, then end, keeping the order of equal times', dict(base, segments=[], words=[
        {'start': 2.0, 'end': 2.4, 'word': 'tres'},
        {'start': 1.0, 'end': 1.5, 'word': 'uno'},
        {'start': 1.0, 'end': 1.2, 'word': 'dos'},
        {'start': 1.0, 'end': 1.2, 'word': 'otra'},
    ]), lambda o: [w['word'] for w in o['words']] == ['dos', 'otra', 'uno', 'tres'])
    normal('times are clamped into the audio', dict(base, duration=2.0, segments=[], words=[
        {'start': -0.3, 'end': 0.2, 'word': 'antes'},
        {'start': 1.8, 'end': 2.6, 'word': 'después'},
    ]), lambda o: o['words'][0]['start'] == 0.0 and o['words'][1]['end'] == 2.0)
    normal('rows are sorted by their clamped times', dict(base, segments=[], words=[
        {'start': -1.0, 'end': 0.5, 'word': 'antes'},
        {'start': 0.0, 'end': 0.2, 'word': 'después'},
    ]), lambda o: [w['word'] for w in o['words']] == ['después', 'antes'])
    normal('a row that ends before it starts lasts one millisecond', dict(base, segments=[], words=[
        {'start': 1.0, 'end': 0.5, 'word': 'al revés'},
    ]), lambda o: o['words'][0]['end'] == 1.001)
    normal('a word at the very end is dropped', dict(base, duration=2.0, segments=[], words=[
        {'start': 1.0, 'end': 1.5, 'word': 'queda'},
        {'start': 2.0, 'end': 2.0, 'word': 'fuera'},
    ]), lambda o: [w['word'] for w in o['words']] == ['queda'])
    normal('with no duration, times are not clamped above', dict(base, duration=0, segments=[], words=[
        {'start': 30.0, 'end': 31.0, 'word': 'lejos'},
    ]), lambda o: o['words'][0]['end'] == 31.0)
    normal('empty and blank rows are dropped', dict(base, segments=[], words=[
        {'start': 0.1, 'end': 0.2, 'word': ''},
        {'start': 0.3, 'end': 0.4, 'word': ' 　 '},
        {'start': 0.5, 'end': 0.6, 'word': 'sí'},
    ]), lambda o: [w['word'] for w in o['words']] == ['sí'])
    normal('control characters become spaces and the ends are trimmed', dict(base, segments=[], words=[
        {'start': 0.1, 'end': 0.2, 'word': '\tho\nla '},
    ]), lambda o: o['words'][0]['word'] == 'ho la')
    normal('segments come from words: a long gap starts a new one', dict(base, segments=[], words=[
        {'start': 0.0, 'end': 0.4, 'word': 'uno'},
        {'start': 0.5, 'end': 0.9, 'word': 'dos'},
        {'start': 1.9, 'end': 2.3, 'word': 'tres'},
    ]), lambda o: [s['text'] for s in o['segments']] == ['uno dos', 'tres'])
    normal('a gap of exactly the limit stays in the segment', dict(base, segments=[], words=[
        {'start': 0.0, 'end': 0.1, 'word': 'uno'},
        {'start': 1.0, 'end': 1.5, 'word': 'dos'},
    ]), lambda o: len(o['segments']) == 1)
    normal('segments come from words: a long segment is cut', dict(base, duration=20.0, segments=[], words=[
        {'start': float(i), 'end': i + 0.8, 'word': f'p{i}'} for i in range(10)
    ]), lambda o: [s['text'] for s in o['segments']] == ['p0 p1 p2 p3 p4 p5 p6 p7', 'p8 p9'])
    normal('given segments are kept and words do not replace them', dict(base, segments=[
        {'start': 0.0, 'end': 3.0, 'text': 'una frase'},
    ], words=[
        {'start': 0.0, 'end': 0.4, 'word': 'una'},
        {'start': 2.0, 'end': 2.4, 'word': 'frase'},
    ]), lambda o: [s['text'] for s in o['segments']] == ['una frase'])
    normal('the text comes from the segments when it is empty', dict(base, text=' \n ', segments=[
        {'start': 0.0, 'end': 1.0, 'text': 'Hola.'},
        {'start': 2.0, 'end': 3.0, 'text': 'Adiós.'},
    ], words=[]), lambda o: o['text'] == 'Hola. Adiós.')
    normal('the text keeps its lines', dict(base, text='  Hola.\nAdiós.\u0007 ', segments=[], words=[]),
           lambda o: o['text'] == 'Hola.\nAdiós.')
    normal('an event at the end starts a millisecond before it', dict(base, duration=5.0, segments=[], words=[],
                                                                       events=[{'start': 5.0, 'end': 6.0,
                                                                                'kind': 'music', 'text': '[música]'}]),
           lambda o: o['events'][0]['start'] == 4.999 and o['events'][0]['end'] == 5.0)
    normal('an event keeps its spaces', dict(base, segments=[], words=[], events=[
        {'start': 1.0, 'end': 2.0, 'kind': 'Music', 'text': ' [música] '},
    ]), lambda o: o['events'][0]['text'] == ' [música] ')
    normal('blank events are dropped', dict(base, segments=[], words=[], events=[
        {'start': 1.0, 'end': 2.0, 'kind': 'noise', 'text': ' '},
    ]), lambda o: o['events'] == [])
    normal('fields the contract does not name are kept', dict(base, segments=[], words=[
        {'start': 0.1, 'end': 0.2, 'word': 'sí', 'channel': 'left', 'confidence': 0.5},
    ], **{'x-example-app': {'k': 1}}), lambda o: o['words'][0]['channel'] == 'left' and o['x-example-app'] == {'k': 1})

    captions = []

    def caption(name, raw, expected):
        got = caption_problem(raw.encode('utf-8'))
        assert got == expected, (name, got, expected)
        captions.append({'name': name, 'text': raw, 'problem': expected})

    caption('a partial', text({'t': 1.25, 'u': 0, 'kind': 'partial', 'text': 'hola'}), None)
    caption('a final', text({'t': 2.0, 'u': 0, 'kind': 'final', 'text': 'Hola, ¿qué tal?'}), None)
    caption('an empty partial', text({'t': 0, 'u': 3, 'kind': 'partial', 'text': ''}), None)
    caption('not JSON', 'hola', 'not_json')
    caption('a list', '[]', 'not_object')
    caption('no t', text({'u': 0, 'kind': 'final', 'text': 'a'}), 'missing_t')
    caption('no u', text({'t': 0, 'kind': 'final', 'text': 'a'}), 'missing_u')
    caption('no kind', text({'t': 0, 'u': 0, 'text': 'a'}), 'missing_kind')
    caption('no text', text({'t': 0, 'u': 0, 'kind': 'final'}), 'missing_text')
    caption('a negative time', text({'t': -0.5, 'u': 0, 'kind': 'final', 'text': 'a'}), 'bad_t')
    caption('a decimal utterance', text({'t': 0, 'u': 0.5, 'kind': 'final', 'text': 'a'}), 'bad_u')
    caption('another kind', text({'t': 0, 'u': 0, 'kind': 'draft', 'text': 'a'}), 'bad_kind')
    caption('a text with a newline', text({'t': 0, 'u': 0, 'kind': 'final', 'text': 'a\nb'}), 'bad_text')
    caption('too large', text({'t': 0, 'u': 0, 'kind': 'final', 'text': 'a' * MAX_LINE}), 'too_large')

    views = []

    def view(name, lines, expected):
        got = captions_view(lines)
        assert got == expected, (name, got, expected)
        views.append({'name': name, 'lines': lines, 'view': expected})

    p = lambda t, u, s: text({'t': t, 'u': u, 'kind': 'partial', 'text': s})  # noqa: E731
    f = lambda t, u, s: text({'t': t, 'u': u, 'kind': 'final', 'text': s})  # noqa: E731
    view('partials replace each other', [p(0.1, 0, 'ho'), p(0.3, 0, 'hola')], {'finals': [], 'partial': 'hola'})
    view('a final closes its utterance', [p(0.1, 0, 'ho'), f(0.5, 0, 'Hola.')], {'finals': ['Hola.'], 'partial': None})
    view('a late partial of a closed utterance is ignored', [f(0.5, 0, 'Hola.'), p(0.6, 0, 'hola')],
         {'finals': ['Hola.'], 'partial': None})
    view('the next utterance opens a new partial', [f(0.5, 0, 'Hola.'), p(0.9, 1, 'qué')],
         {'finals': ['Hola.'], 'partial': 'qué'})
    view('an older partial does not replace a newer one', [p(0.9, 1, 'qué'), p(0.4, 0, 'ho')],
         {'finals': [], 'partial': 'qué'})
    view('finals show in utterance order', [f(1.0, 1, 'B.'), f(0.5, 0, 'A.')], {'finals': ['A.', 'B.'], 'partial': None})
    view('invalid lines are skipped', ['hola', f(0.5, 0, 'A.')], {'finals': ['A.'], 'partial': None})

    document = {
        'contract': 'contracts/nu9ve-transcript-v1.md',
        'regenerate': 'python3 -I scripts/transcript-examples.py',
        'note': ('records: a transcript document as text, with every PAD marker replaced by pad times \'a\' first; problem null means valid and in normal form (§2.4); '
                 'normals: a document that passes every check but the normal form, and its normal form (§3), '
                 'compared by value (1 equals 1.0); captions: one line of captions.ndjson (§4); views: what a '
                 'viewer shows after reading lines in order (§4).'),
        'records': records,
        'normals': normals,
        'captions': captions,
        'views': views,
    }
    return json.dumps(document, ensure_ascii=False, indent=2) + '\n'


def main():
    body = build()
    if sys.argv[1:] == ['--check']:
        if OUT.read_text(encoding='utf-8') != body:
            print(f'{OUT} is not what scripts/transcript-examples.py writes; run it.', file=sys.stderr)
            sys.exit(1)
        print(f'{OUT.name} is up to date.')
        return
    OUT.write_text(body, encoding='utf-8')
    print(f'Wrote {OUT}.')


if __name__ == '__main__':
    main()
