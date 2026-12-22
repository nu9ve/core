#!/usr/bin/env python3
"""Writes data/words-examples-v1.json, the examples of contracts/nu9ve-words-v1.md.

The functions below are the reference of the contract: bytes as words with a checksum (§2), reading what a person
wrote (§2) and a fingerprint in six words (§3). The list is checked (2048 words, sorted as given, its SHA-256,
unique four-letter prefixes without accents) before anything is written. Keys are TEST values from fixed phrases.

    python3 -I scripts/words-examples.py          rewrite the file
    python3 -I scripts/words-examples.py --check  fail if the file is not what this script writes
"""

import hashlib
import json
import re
import sys
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = ROOT / 'data' / 'bip39-es.txt'
OUT = ROOT / 'data' / 'words-examples-v1.json'
SWIFT_LIST = ROOT / 'swift' / 'Sources' / 'Nu9veWords' / 'List.swift'
KOTLIN_LIST = ROOT.joinpath('kotlin', 'nu9ve-words', 'src', 'main', 'kotlin', 'nu9ve', 'words', 'List.kt')
LIST_SHA256 = '0c639b0d58b6e56c18dcf418017ff341418a129e45fbf303361e8569edb02efe'
COUNTS = (12, 15, 18, 21, 24)


class Problem(Exception):
    def __init__(self, code, position=None):
        super().__init__(code)
        self.code = code
        self.position = position


def plain(text):
    """Lowercase, without accents or diaeresis; ñ becomes n."""
    decomposed = unicodedata.normalize('NFD', text.lower())
    return ''.join(c for c in decomposed if not unicodedata.combining(c))


def load_list():
    raw = LIST.read_bytes()
    if hashlib.sha256(raw).hexdigest() != LIST_SHA256:
        raise SystemExit('data/bip39-es.txt is not the list of the contract')
    words = raw.decode('utf-8').split('\n')[:-1]
    stripped = [plain(w) for w in words]
    assert len(words) == 2048 and len(set(words)) == 2048
    assert all(unicodedata.is_normalized('NFC', w) for w in words)
    assert len({s[:4] for s in stripped}) == 2048
    return words, stripped


WORDS, STRIPPED = load_list()


def to_words(data):
    if len(data) not in (16, 20, 24, 28, 32):
        raise ValueError('16, 20, 24, 28 or 32 bytes')
    check_bits = len(data) * 8 // 32
    bits = int.from_bytes(data, 'big') << check_bits | hashlib.sha256(data).digest()[0] >> (8 - check_bits)
    total = len(data) * 8 + check_bits
    return [WORDS[(bits >> (total - 11 * (i + 1))) & 0x7FF] for i in range(total // 11)]


def find(token):
    t = plain(token)
    if t in STRIPPED:
        return STRIPPED.index(t)
    if len(t) >= 4:
        matches = [i for i, s in enumerate(STRIPPED) if s.startswith(t)]
        if len(matches) == 1:
            return matches[0]
    return None


def from_words(text):
    tokens = [t for t in re.split(r'[\s,]+', text) if t]
    if len(tokens) not in COUNTS:
        raise Problem('wrong_count')
    indexes = []
    for position, token in enumerate(tokens, 1):
        i = find(token)
        if i is None:
            raise Problem('unknown_word', position)
        indexes.append(i)
    total = 11 * len(indexes)
    check_bits = total // 33
    size = (total - check_bits) // 8
    bits = 0
    for i in indexes:
        bits = bits << 11 | i
    data = (bits >> check_bits).to_bytes(size, 'big')
    if bits & ((1 << check_bits) - 1) != hashlib.sha256(data).digest()[0] >> (8 - check_bits):
        raise Problem('bad_checksum')
    return data


def fingerprint_words(data):
    head = int.from_bytes(hashlib.sha256(data).digest()[:9], 'big') >> 6  # 72 bits, the first 66
    return [WORDS[(head >> (55 - 11 * i)) & 0x7FF] for i in range(6)]


def test_bytes(phrase, size):
    return hashlib.sha256(phrase.encode()).digest()[:size]


def build():
    keys = []
    for size in (16, 20, 24, 28, 32):
        data = test_bytes('nu9ve-words-v1 example key of %d bytes' % size, size)
        words = to_words(data)
        assert from_words(' '.join(words)) == data
        keys.append({'hex': data.hex(), 'words': words})
    edge = [bytes(32), b'\xff' * 32]
    for data in edge:
        keys.append({'hex': data.hex(), 'words': to_words(data)})

    words = keys[-3]['words']  # the 32-byte test key
    key_hex = keys[-3]['hex']

    def swap_one(ws, n):
        out = list(ws)
        out[n] = WORDS[(WORDS.index(out[n]) + 1) % 2048]
        return out

    reads = [
        ('as shown', ' '.join(words), key_hex),
        ('without accents, upper case', ' '.join(plain(w).upper() for w in words), key_hex),
        ('four letters each', ' '.join(plain(w)[:4] for w in words), key_hex),
        ('commas and line breaks', ',\n'.join(words), key_hex),
        ('combining accents (NFD)', ' '.join(unicodedata.normalize('NFD', w) for w in words), key_hex),
        ('extra spaces around', '   ' + '  '.join(words) + '\n', key_hex),
    ]
    readable = []
    for name, text, expected in reads:
        assert from_words(text).hex() == expected, name
        readable.append({'name': name, 'text': text, 'hex': expected})

    bad = [
        ('23 words', ' '.join(words[:23]), 'wrong_count', None),
        ('25 words', ' '.join(words + words[:1]), 'wrong_count', None),
        ('nothing', '   ', 'wrong_count', None),
        ('a word not in the list', ' '.join(words[:5] + ['mantel'] + words[6:]), 'unknown_word', 6),
        ('three letters', ' '.join([plain(words[0])[:3]] + words[1:]), 'unknown_word', 1),
        ('another word in place of the last', ' '.join(swap_one(words, 23)), 'bad_checksum', None),
        ('two words swapped', ' '.join(words[1:2] + words[:1] + words[2:]), 'bad_checksum', None),
    ]
    unreadable = []
    for name, text, code, position in bad:
        try:
            from_words(text)
            raise AssertionError('read: ' + name)
        except Problem as e:
            assert (e.code, e.position) == (code, position), (name, e.code, e.position)
        case = {'name': name, 'text': text, 'problem': code}
        if position is not None:
            case['position'] = position
        unreadable.append(case)

    fingerprints = []
    for phrase in ('a device key', 'another device key', 'a recovery key'):
        data = test_bytes('nu9ve-words-v1 example ' + phrase, 32)
        fingerprints.append({'hex': data.hex(), 'words': fingerprint_words(data)})

    return {'contract': 'nu9ve-words/1', 'list_sha256': LIST_SHA256, 'keys': keys, 'readable': readable,
            'unreadable': unreadable, 'fingerprints': fingerprints}


def swift_list():
    """The list inside Nu9veWords, so an iOS build needs no resource."""
    lines = ['// Written by scripts/words-examples.py from data/bip39-es.txt (nu9ve-words-v1 §1). Do not edit.', '',
             'extension Nu9veWords {', '    /// The 2048 words of the Spanish BIP-39 list, in order, in NFC.',
             '    public static let list: [String] = [']
    row = []
    for word in WORDS:
        item = '"' + word + '",'
        if sum(len(x) + 1 for x in row) + len(item) > 110:
            lines.append('        ' + ' '.join(row))
            row = []
        row.append(item)
    lines.append('        ' + ' '.join(row))
    return '\n'.join(lines + ['    ]', '}', ''])


def kotlin_list():
    """The list inside nu9ve-words: one constant, because an array literal this long is slow to load."""
    lines = ['package nu9ve.words', '',
             '// Written by scripts/words-examples.py from data/bip39-es.txt (nu9ve-words-v1 §1). Do not edit.', '',
             '/** The 2048 words of the Spanish BIP-39 list, in order, in NFC, separated by spaces and newlines. */',
             'internal const val LIST = """']
    row = ''
    for word in WORDS:
        if len(row) + 1 + len(word) > 110:
            lines.append(row)
            row = ''
        row = row + ' ' + word if row else word
    return '\n'.join(lines + [row, '"""', ''])


def main():
    text = json.dumps(build(), ensure_ascii=False, indent=2) + '\n'
    swift = swift_list()
    kotlin = kotlin_list()
    if sys.argv[1:] == ['--check']:
        if not OUT.exists() or OUT.read_text(encoding='utf-8') != text:
            sys.exit('data/words-examples-v1.json is not what scripts/words-examples.py writes: run it')
        if not SWIFT_LIST.exists() or SWIFT_LIST.read_text(encoding='utf-8') != swift:
            sys.exit('swift/Sources/Nu9veWords/List.swift is not what scripts/words-examples.py writes: run it')
        if not KOTLIN_LIST.exists() or KOTLIN_LIST.read_text(encoding='utf-8') != kotlin:
            sys.exit('kotlin/nu9ve-words List.kt is not what scripts/words-examples.py writes: run it')
        print('words-examples-v1.json ok')
        return
    if sys.argv[1:]:
        sys.exit(__doc__)
    OUT.write_text(text, encoding='utf-8')
    SWIFT_LIST.write_text(swift, encoding='utf-8')
    KOTLIN_LIST.write_text(kotlin, encoding='utf-8')
    print('wrote', ', '.join(str(p.relative_to(ROOT)) for p in (OUT, SWIFT_LIST, KOTLIN_LIST)))


if __name__ == '__main__':
    main()
