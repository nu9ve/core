#!/usr/bin/env python3
"""Writes data/sealed-examples-v1.json, the examples of contracts/nu9ve-sealed-v1.md.

The functions below are the reference of the contract: how an object is sealed (§1 to §3), its id (§4) and what a
reader says of it (§5). Writing the file opens every example with them, so an example that contradicts the
contract is never written. AES-256-GCM comes from scripts/nu9ve_aesgcm.py, checked against the GCM specification
before anything is sealed; HKDF and SHA-256 from the standard library. Keys and salts are TEST values derived from
fixed phrases: public on purpose.

    python3 -I scripts/sealed-examples.py          rewrite the file
    python3 -I scripts/sealed-examples.py --check  fail if the file is not what this script writes
"""

import base64
import hashlib
import hmac
import json
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'data' / 'sealed-examples-v1.json'
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from nu9ve_aesgcm import decrypt, encrypt, self_test  # noqa: E402

MAGIC = b'N9S1'
MAX_HEADER = 4096
INFO = b'nu9ve-sealed/1'
FIELDS = {'alg', 'chunk', 'epoch', 'keyring', 'salt', 'v'}
KEYRING = re.compile(r'[A-Za-z0-9._-]{1,64}')
SALT = re.compile(r'[A-Za-z0-9_-]{43}')


class Problem(Exception):
    def __init__(self, code):
        super().__init__(code)
        self.code = code


def canonical(value):
    """nu9ve-json-v1 §1 for what a header holds: ASCII strings and small integers."""
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode()


def b64u(data):
    return base64.urlsafe_b64encode(data).rstrip(b'=').decode()


def unb64u(text):
    return base64.urlsafe_b64decode(text + '=' * (-len(text) % 4))


def hkdf(ikm, salt, info, length=32):
    prk = hmac.new(salt, ikm, hashlib.sha256).digest()
    out, block, i = b'', b'', 1
    while len(out) < length:
        block = hmac.new(prk, block + info + bytes([i]), hashlib.sha256).digest()
        out += block
        i += 1
    return out[:length]


def object_key(space_key, header_bytes, salt):
    return hkdf(space_key, salt, INFO + hashlib.sha256(header_bytes).digest())


def nonce(index, last):
    return index.to_bytes(11, 'big') + (b'\x01' if last else b'\x00')


def seal(plaintext, key, keyring, epoch, salt, chunk=65536):
    header = canonical({'alg': 'AES-256-GCM', 'chunk': chunk, 'epoch': epoch, 'keyring': keyring,
                        'salt': b64u(salt), 'v': 1})
    k = object_key(key, header, salt)
    pieces = [plaintext[i:i + chunk] for i in range(0, len(plaintext), chunk)] or [b'']
    body = b''.join(encrypt(k, nonce(i, i == len(pieces) - 1), p) for i, p in enumerate(pieces))
    return MAGIC + len(header).to_bytes(4, 'big') + header + body


def object_id(data):
    return hashlib.sha256(data).hexdigest()


def read_header(data):
    if data[:4] != MAGIC:
        raise Problem('bad_magic')
    if len(data) < 8:
        raise Problem('bad_header')
    size = int.from_bytes(data[4:8], 'big')
    if not 1 <= size <= MAX_HEADER or len(data) < 8 + size:
        raise Problem('bad_header')
    raw = data[8:8 + size]
    try:
        header = json.loads(raw.decode('utf-8'))
    except (UnicodeDecodeError, ValueError):
        raise Problem('bad_header')
    ok = (isinstance(header, dict) and set(header) == FIELDS and header['v'] == 1 and type(header['v']) is int
          and header['alg'] == 'AES-256-GCM'
          and type(header['chunk']) is int and header['chunk'] in [2 ** n for n in range(10, 21)]
          and type(header['epoch']) is int and 1 <= header['epoch'] <= 2 ** 53 - 1
          and isinstance(header['keyring'], str) and KEYRING.fullmatch(header['keyring'])
          and isinstance(header['salt'], str) and SALT.fullmatch(header['salt'])
          and b64u(unb64u(header['salt'])) == header['salt'])
    if not ok or canonical(header) != raw:
        raise Problem('bad_header')
    return header, raw, 8 + size


def open_sealed(data, keys):
    """(header, plaintext), or raises Problem with the first code of §5. `keys` maps (keyring, epoch) to a key."""
    header, raw, at = read_header(data)
    key = keys.get((header['keyring'], header['epoch']))
    if key is None:
        raise Problem('unknown_key')
    k = object_key(key, raw, unb64u(header['salt']))
    block = header['chunk'] + 16
    out, index = b'', 0
    if at >= len(data):
        raise Problem('truncated')
    while at < len(data):
        rest = len(data) - at
        if rest < 16:
            raise Problem('truncated')
        last = rest <= block
        piece = data[at:at + block] if not last else data[at:]
        plain = decrypt(k, nonce(index, last), piece)
        if plain is None or (last and index > 0 and not plain):
            raise Problem('cannot_open')
        out += plain
        at += len(piece)
        index += 1
    return header, out


def test_value(phrase, size=32):
    return hashlib.sha256(phrase.encode()).digest()[:size]


def build():
    self_test()
    k1 = test_value('nu9ve-sealed-v1 example key, keyring A, epoch 1')
    k2 = test_value('nu9ve-sealed-v1 example key, keyring A, epoch 2')
    keyring = 'k7q2m9x4b8c1d5f6g0h3j7n2p4'
    keys = {(keyring, 1): k1, (keyring, 2): k2}
    chunk = 1024
    text = 'Hola: esto es un objeto sellado de prueba, en dos máquinas.\n'.encode()

    def body(n):
        return bytes((i * 31 + 7) % 256 for i in range(n))

    valid_cases = [
        ('empty', b'', 1, 'salt 1'),
        ('short text', text, 1, 'salt 2'),
        ('one byte less than a chunk', body(chunk - 1), 1, 'salt 3'),
        ('exactly one chunk', body(chunk), 1, 'salt 4'),
        ('one byte more than a chunk', body(chunk + 1), 1, 'salt 5'),
        ('exactly three chunks', body(3 * chunk), 2, 'salt 6'),
        ('two and a half chunks, epoch 2', body(2 * chunk + chunk // 2), 2, 'salt 7'),
    ]
    valid = []
    for name, plain, epoch, salt_phrase in valid_cases:
        salt = test_value('nu9ve-sealed-v1 example ' + salt_phrase)
        sealed = seal(plain, keys[(keyring, epoch)], keyring, epoch, salt, chunk)
        header, back = open_sealed(sealed, keys)
        assert back == plain, name
        valid.append({'name': name, 'epoch': epoch, 'salt': b64u(salt), 'chunk': chunk,
                      'plaintext': b64u(plain), 'header': header, 'sealed': b64u(sealed),
                      'object_id': object_id(sealed)})

    base_plain = body(2 * chunk + 100)
    base_salt = test_value('nu9ve-sealed-v1 example salt 8')
    base = seal(base_plain, k1, keyring, 1, base_salt, chunk)
    _, raw, at = read_header(base)
    blocks = [base[at:at + chunk + 16], base[at + chunk + 16:at + 2 * (chunk + 16)], base[at + 2 * (chunk + 16):]]
    head = base[:at]

    def with_header(fields, canonical_form=True):
        h = canonical(fields) if canonical_form else json.dumps(fields).encode()
        return MAGIC + len(h).to_bytes(4, 'big') + h + base[at:]

    good = dict(json.loads(raw))

    def changed(**edits):
        fields = dict(good)
        for k, v in edits.items():
            if v is None:
                fields.pop(k)
            else:
                fields[k] = v
        return fields

    # The last chunk without its mark: every chunk sealed as if another followed.
    k_obj = object_key(k1, raw, base_salt)
    pieces = [base_plain[i:i + chunk] for i in range(0, len(base_plain), chunk)]
    unmarked = head + b''.join(encrypt(k_obj, nonce(i, False), p) for i, p in enumerate(pieces))
    # A final empty chunk after full ones.
    full = body(2 * chunk)
    full_salt = test_value('nu9ve-sealed-v1 example salt 9')
    full_sealed = seal(full, k1, keyring, 1, full_salt, chunk)
    _, full_raw, full_at = read_header(full_sealed)
    fk = object_key(k1, full_raw, full_salt)
    empty_last = (full_sealed[:full_at] + encrypt(fk, nonce(0, False), full[:chunk])
                  + encrypt(fk, nonce(1, False), full[chunk:]) + encrypt(fk, nonce(2, True), b''))
    flipped = bytearray(base)
    flipped[at + 5] ^= 0x01

    invalid_cases = [
        ('not sealed', b'%PDF-1.7 not a sealed object', 'bad_magic'),
        ('only the magic', MAGIC, 'bad_header'),
        ('header length zero', MAGIC + bytes(4) + base[at:], 'bad_header'),
        ('header longer than 4096', MAGIC + (4097).to_bytes(4, 'big') + b'{' * 4097, 'bad_header'),
        ('ends inside the header', base[:at - 3], 'bad_header'),
        ('header not canonical', with_header(good, canonical_form=False), 'bad_header'),
        ('header with an extra field', with_header(changed(note='x')), 'bad_header'),
        ('header without salt', with_header(changed(salt=None)), 'bad_header'),
        ('other version', with_header(changed(v=2)), 'bad_header'),
        ('other algorithm', with_header(changed(alg='AES-128-GCM')), 'bad_header'),
        ('chunk not a power of two', with_header(changed(chunk=1000)), 'bad_header'),
        ('chunk too small', with_header(changed(chunk=512)), 'bad_header'),
        ('epoch zero', with_header(changed(epoch=0)), 'bad_header'),
        ('keyring with a slash', with_header(changed(keyring='a/b')), 'bad_header'),
        ('salt of 31 bytes', with_header(changed(salt=b64u(bytes(31)))), 'bad_header'),
        ('unknown keyring', with_header(changed(keyring='otro')), 'unknown_key'),
        ('unknown epoch', with_header(changed(epoch=3)), 'unknown_key'),
        ('no chunks', head, 'truncated'),
        ('a last piece of 15 bytes', head + blocks[0] + blocks[1] + blocks[2][:15], 'truncated'),
        ('epoch changed in the header', with_header(changed(epoch=2)), 'cannot_open'),
        ('one byte changed', bytes(flipped), 'cannot_open'),
        ('last chunk removed', head + blocks[0] + blocks[1], 'cannot_open'),
        ('chunks swapped', head + blocks[1] + blocks[0] + blocks[2], 'cannot_open'),
        ('a chunk repeated', head + blocks[0] + blocks[0] + blocks[1] + blocks[2], 'cannot_open'),
        ('bytes after the last chunk', base + bytes(20), 'cannot_open'),
        ('last chunk without its mark', unmarked, 'cannot_open'),
        ('a final empty chunk after full ones', empty_last, 'cannot_open'),
        ('the other key of the keyring', head[:8] + raw + seal(base_plain, k2, keyring, 1, base_salt, chunk)[at:],
         'cannot_open'),
    ]
    invalid = []
    for name, data, code in invalid_cases:
        try:
            open_sealed(data, keys)
            raise AssertionError('opened: ' + name)
        except Problem as e:
            assert e.code == code, (name, e.code, code)
        invalid.append({'name': name, 'sealed': b64u(data), 'problem': code})

    return {
        'contract': 'nu9ve-sealed/1',
        'keys': [{'keyring': keyring, 'epoch': 1, 'key': b64u(k1)}, {'keyring': keyring, 'epoch': 2, 'key': b64u(k2)}],
        'valid': valid,
        'invalid': invalid,
    }


def main():
    text = json.dumps(build(), ensure_ascii=False, indent=2) + '\n'
    if sys.argv[1:] == ['--check']:
        if not OUT.exists() or OUT.read_text(encoding='utf-8') != text:
            sys.exit('data/sealed-examples-v1.json is not what scripts/sealed-examples.py writes: run it')
        print('sealed-examples-v1.json ok')
        return
    if sys.argv[1:]:
        sys.exit(__doc__)
    OUT.write_text(text, encoding='utf-8')
    print('wrote', OUT.relative_to(OUT.parent.parent))


if __name__ == '__main__':
    main()
