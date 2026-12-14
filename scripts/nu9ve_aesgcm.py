"""AES-256-GCM in pure Python, standard library only: the reference for the examples of contracts that encrypt.

Slow: it exists so a contract's Python reference needs no package, not to encrypt real data. The S-box is
computed, not typed, and self_test() checks the 256-bit test cases of the GCM specification (McGrew and Viega,
cases 13 to 16) before anything uses it.

    from nu9ve_aesgcm import encrypt, decrypt, self_test
    sealed = encrypt(key, nonce, plaintext, aad=b'')   # ciphertext followed by the 16-byte tag
    plain = decrypt(key, nonce, sealed, aad=b'')       # None if the tag does not match
"""

import hmac


def _xtime(a):
    a <<= 1
    return (a ^ 0x11B) & 0xFF if a & 0x100 else a


def _mul(a, b):
    out = 0
    while b:
        if b & 1:
            out ^= a
        a = _xtime(a)
        b >>= 1
    return out


def _sbox():
    box = [0] * 256
    for x in range(256):
        inv = 0
        if x:
            inv = next(y for y in range(1, 256) if _mul(x, y) == 1)
        s = inv
        for shift in range(1, 5):
            s ^= ((inv << shift) | (inv >> (8 - shift))) & 0xFF
        box[x] = s ^ 0x63
    return box


SBOX = _sbox()
_RCON = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40]


def _expand(key):
    if len(key) != 32:
        raise ValueError('AES-256 needs a 32-byte key')
    words = [list(key[i:i + 4]) for i in range(0, 32, 4)]
    for i in range(8, 60):
        t = list(words[i - 1])
        if i % 8 == 0:
            t = [SBOX[b] for b in t[1:] + t[:1]]
            t[0] ^= _RCON[i // 8 - 1]
        elif i % 8 == 4:
            t = [SBOX[b] for b in t]
        words.append([a ^ b for a, b in zip(words[i - 8], t)])
    return [sum(words[4 * r:4 * r + 4], []) for r in range(15)]


def _block(rounds, block):
    s = [a ^ b for a, b in zip(block, rounds[0])]
    for r in range(1, 15):
        s = [SBOX[b] for b in s]
        s = [s[(i + 4 * (i % 4)) % 16] for i in range(16)]  # ShiftRows, column-major state
        if r != 14:
            mixed = []
            for c in range(4):
                a = s[4 * c:4 * c + 4]
                mixed += [_xtime(a[0]) ^ _xtime(a[1]) ^ a[1] ^ a[2] ^ a[3],
                          a[0] ^ _xtime(a[1]) ^ _xtime(a[2]) ^ a[2] ^ a[3],
                          a[0] ^ a[1] ^ _xtime(a[2]) ^ _xtime(a[3]) ^ a[3],
                          _xtime(a[0]) ^ a[0] ^ a[1] ^ a[2] ^ _xtime(a[3])]
            s = mixed
        s = [a ^ b for a, b in zip(s, rounds[r])]
    return bytes(s)


_R = 0xE1 << 120


def _gmul(x, y):
    z, v = 0, x
    for i in range(127, -1, -1):
        if (y >> i) & 1:
            z ^= v
        v = (v >> 1) ^ _R if v & 1 else v >> 1
    return z


def _ghash(h, aad, ct):
    y = 0
    for data in (aad, ct):
        for i in range(0, len(data), 16):
            y = _gmul(y ^ int.from_bytes(data[i:i + 16].ljust(16, b'\0'), 'big'), h)
    lengths = (len(aad) * 8).to_bytes(8, 'big') + (len(ct) * 8).to_bytes(8, 'big')
    return _gmul(y ^ int.from_bytes(lengths, 'big'), h)


def _ctr(rounds, j0, data):
    out = bytearray()
    counter = int.from_bytes(j0, 'big')
    for i in range(0, len(data), 16):
        counter = (counter & ~0xFFFFFFFF) | ((counter + 1) & 0xFFFFFFFF)
        stream = _block(rounds, counter.to_bytes(16, 'big'))
        out += bytes(a ^ b for a, b in zip(data[i:i + 16], stream))
    return bytes(out)


def _tag(rounds, j0, aad, ct):
    h = int.from_bytes(_block(rounds, bytes(16)), 'big')
    s = _ghash(h, aad, ct)
    return (s ^ int.from_bytes(_block(rounds, j0), 'big')).to_bytes(16, 'big')


def encrypt(key, nonce, plaintext, aad=b''):
    """The ciphertext followed by the 16-byte tag. Only 12-byte nonces."""
    if len(nonce) != 12:
        raise ValueError('only 12-byte nonces')
    rounds = _expand(key)
    j0 = nonce + b'\0\0\0\1'
    ct = _ctr(rounds, j0, plaintext)
    return ct + _tag(rounds, j0, aad, ct)


def decrypt(key, nonce, sealed, aad=b''):
    """The plaintext, or None if the tag does not match (or the input is shorter than a tag)."""
    if len(nonce) != 12:
        raise ValueError('only 12-byte nonces')
    if len(sealed) < 16:
        return None
    rounds = _expand(key)
    j0 = nonce + b'\0\0\0\1'
    ct, tag = sealed[:-16], sealed[-16:]
    if not hmac.compare_digest(_tag(rounds, j0, aad, ct), tag):
        return None
    return _ctr(rounds, j0, ct)


# The 256-bit test cases of the GCM specification: (key, iv, plaintext, aad, ciphertext, tag), in hex.
_K = 'feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308'
_P = ('d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a72'
      '1c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b391aafd255')
_VECTORS = [
    ('00' * 32, '00' * 12, '', '', '', '530f8afbc74536b9a963b4f1c4cb738b'),
    ('00' * 32, '00' * 12, '00' * 16, '', 'cea7403d4d606b6e074ec5d3baf39d18', 'd0d1c8a799996bf0265b98b5d48ab919'),
    (_K, 'cafebabefacedbaddecaf888', _P, '',
     '522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa'
     '8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662898015ad', 'b094dac5d93471bdec1a502270e3cc6c'),
    (_K, 'cafebabefacedbaddecaf888', _P[:120], 'feedfacedeadbeeffeedfacedeadbeefabaddad2',
     '522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa'
     '8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662', '76fc6ece0f4e1768cddf8853bb2d551b'),
]


def self_test():
    """Raises if this AES-256-GCM does not give the specification's ciphertexts and tags."""
    for key, iv, p, a, c, t in _VECTORS:
        key, iv, p, a, c, t = (bytes.fromhex(x) for x in (key, iv, p, a, c, t))
        if encrypt(key, iv, p, a) != c + t:
            raise AssertionError('AES-256-GCM does not match the GCM specification')
        if decrypt(key, iv, c + t, a) != p or decrypt(key, iv, c + bytes(16), a) is not None:
            raise AssertionError('AES-256-GCM decrypt does not match the GCM specification')
