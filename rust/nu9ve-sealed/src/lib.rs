//! Sealed objects (`contracts/nu9ve-sealed-v1.md`): bytes encrypted and authenticated by chunks with AES-256-GCM,
//! under a key derived from a keyring's key (named by the keyring and an epoch) and a salt of the object.
//!
//! Sealing and opening stream: neither holds more than two chunks in memory. An opener that writes as it goes must
//! treat its output as untrusted until it returns `Ok` (§3): on an error, throw the output away.
//!
//! ```
//! let key = [7u8; 32];
//! let sealed = nu9ve_sealed::seal(&key, "my-keyring", 1, b"hola").unwrap();
//! let (header, plain) = nu9ve_sealed::open(&sealed, |keyring, epoch| {
//!     (keyring == "my-keyring" && epoch == 1).then_some(key)
//! }).unwrap();
//! assert_eq!((header.epoch, plain.as_slice()), (1, &b"hola"[..]));
//! ```

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{self, Read, Write};

/// The first four bytes of every sealed object.
pub const MAGIC: &[u8; 4] = b"N9S1";
/// The largest header, in bytes.
pub const MAX_HEADER: usize = 4096;
/// What a writer should use for `chunk` (§1).
pub const DEFAULT_CHUNK: u32 = 65536;
const TAG: usize = 16;
const INFO: &[u8] = b"nu9ve-sealed/1";
const MAX_EPOCH: u64 = (1 << 53) - 1;

/// What the header of an object says (§1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub keyring: String,
    pub epoch: u64,
    pub chunk: u32,
    pub salt: [u8; 32],
}

impl Header {
    /// A header for a new object: a fresh salt from the system generator and `DEFAULT_CHUNK`.
    pub fn new(keyring: &str, epoch: u64) -> Result<Header, Problem> {
        let salt = nu9ve_json::random_bytes::<32>()
            .map_err(|e| Problem::Io(io::Error::other(e.to_string())))?;
        Header::with(keyring, epoch, DEFAULT_CHUNK, salt)
    }

    /// A header with every field given (for tests and examples). `BadHeader` if one is out of its form.
    pub fn with(keyring: &str, epoch: u64, chunk: u32, salt: [u8; 32]) -> Result<Header, Problem> {
        let header = Header {
            keyring: keyring.to_owned(),
            epoch,
            chunk,
            salt,
        };
        if !keyring_ok(keyring) || !(1..=MAX_EPOCH).contains(&epoch) || !chunk_ok(u64::from(chunk))
        {
            return Err(Problem::BadHeader);
        }
        Ok(header)
    }

    /// The header's bytes: canonical JSON (nu9ve-json-v1 §1).
    pub fn bytes(&self) -> Vec<u8> {
        nu9ve_json::canonical(&json!({
            "alg": "AES-256-GCM", "chunk": self.chunk, "epoch": self.epoch, "keyring": self.keyring,
            "salt": URL_SAFE_NO_PAD.encode(self.salt), "v": 1,
        }))
    }

    fn parse(raw: &[u8]) -> Result<Header, Problem> {
        let value: Value = serde_json::from_slice(raw).map_err(|_| Problem::BadHeader)?;
        let fields = value.as_object().ok_or(Problem::BadHeader)?;
        let mut names: Vec<&str> = fields.keys().map(String::as_str).collect();
        names.sort_unstable();
        if names != ["alg", "chunk", "epoch", "keyring", "salt", "v"]
            || fields["v"].as_u64() != Some(1)
            || fields["alg"].as_str() != Some("AES-256-GCM")
        {
            return Err(Problem::BadHeader);
        }
        let chunk = fields["chunk"]
            .as_u64()
            .filter(|c| chunk_ok(*c))
            .ok_or(Problem::BadHeader)?;
        let epoch = fields["epoch"].as_u64().ok_or(Problem::BadHeader)?;
        let keyring = fields["keyring"].as_str().ok_or(Problem::BadHeader)?;
        let salt_text = fields["salt"].as_str().ok_or(Problem::BadHeader)?;
        let salt: [u8; 32] = URL_SAFE_NO_PAD
            .decode(salt_text)
            .ok()
            .and_then(|s| s.try_into().ok())
            .filter(|s: &[u8; 32]| URL_SAFE_NO_PAD.encode(s) == salt_text)
            .ok_or(Problem::BadHeader)?;
        let header = Header::with(keyring, epoch, chunk as u32, salt)?;
        if header.bytes() != raw {
            return Err(Problem::BadHeader);
        }
        Ok(header)
    }
}

fn keyring_ok(keyring: &str) -> bool {
    (1..=64).contains(&keyring.len())
        && keyring
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn chunk_ok(chunk: u64) -> bool {
    chunk.is_power_of_two() && (1024..=1_048_576).contains(&chunk)
}

/// What a reader says of an object that does not open (§5), or an I/O error of the streams.
#[derive(Debug)]
pub enum Problem {
    BadMagic,
    BadHeader,
    UnknownKey,
    Truncated,
    CannotOpen,
    Io(io::Error),
}

impl Problem {
    /// The code of §5, or `io` for an error of the streams.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::BadMagic => "bad_magic",
            Problem::BadHeader => "bad_header",
            Problem::UnknownKey => "unknown_key",
            Problem::Truncated => "truncated",
            Problem::CannotOpen => "cannot_open",
            Problem::Io(_) => "io",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Io(e) => write!(f, "io: {e}"),
            other => f.write_str(other.code()),
        }
    }
}

impl std::error::Error for Problem {}

impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Self {
        Problem::Io(e)
    }
}

/// The object's key (§2).
fn object_key(key: &[u8; 32], header_bytes: &[u8], salt: &[u8; 32]) -> Aes256Gcm {
    let mut info = INFO.to_vec();
    info.extend_from_slice(&Sha256::digest(header_bytes));
    let mut okm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(salt), key)
        .expand(&info, &mut okm)
        .expect("32 bytes is a valid HKDF-SHA256 length");
    Aes256Gcm::new(&okm.into())
}

fn nonce(index: u64, last: bool) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[3..11].copy_from_slice(&index.to_be_bytes());
    n[11] = u8::from(last);
    n
}

/// Reads until `buf` is full or the stream ends; how many bytes it got.
fn fill(input: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match input.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

/// Seals what `input` gives into `output` with `key`, the keyring's key for `header.epoch`. The number of bytes
/// written.
pub fn seal_stream(
    key: &[u8; 32],
    header: &Header,
    mut input: impl Read,
    mut output: impl Write,
) -> Result<u64, Problem> {
    let header_bytes = header.bytes();
    let cipher = object_key(key, &header_bytes, &header.salt);
    output.write_all(MAGIC)?;
    output.write_all(&(header_bytes.len() as u32).to_be_bytes())?;
    output.write_all(&header_bytes)?;
    let mut written = (8 + header_bytes.len()) as u64;
    let chunk = header.chunk as usize;
    let mut current = vec![0u8; chunk];
    let mut next = vec![0u8; chunk];
    let mut len = fill(&mut input, &mut current)?;
    let mut index = 0u64;
    loop {
        let next_len = if len == chunk {
            fill(&mut input, &mut next)?
        } else {
            0
        };
        let last = next_len == 0;
        let sealed = cipher
            .encrypt(Nonce::from_slice(&nonce(index, last)), &current[..len])
            .map_err(|_| Problem::Io(io::Error::other("AES-GCM could not seal a chunk")))?;
        output.write_all(&sealed)?;
        written += sealed.len() as u64;
        if last {
            return Ok(written);
        }
        std::mem::swap(&mut current, &mut next);
        len = next_len;
        index += 1;
    }
}

/// Opens what `input` gives into `output`, with the key `keys` returns for the header's keyring and epoch. The
/// header, or the first problem of §5. On an error, what was written to `output` must be thrown away.
pub fn open_stream(
    mut input: impl Read,
    mut output: impl Write,
    keys: impl Fn(&str, u64) -> Option<[u8; 32]>,
) -> Result<Header, Problem> {
    let mut magic = [0u8; 4];
    if fill(&mut input, &mut magic)? < 4 || &magic != MAGIC {
        return Err(Problem::BadMagic);
    }
    let mut size = [0u8; 4];
    if fill(&mut input, &mut size)? < 4 {
        return Err(Problem::BadHeader);
    }
    let size = u32::from_be_bytes(size) as usize;
    if !(1..=MAX_HEADER).contains(&size) {
        return Err(Problem::BadHeader);
    }
    let mut raw = vec![0u8; size];
    if fill(&mut input, &mut raw)? < size {
        return Err(Problem::BadHeader);
    }
    let header = Header::parse(&raw)?;
    let key = keys(&header.keyring, header.epoch).ok_or(Problem::UnknownKey)?;
    let cipher = object_key(&key, &raw, &header.salt);

    let block = header.chunk as usize + TAG;
    let mut current = vec![0u8; block];
    let mut len = fill(&mut input, &mut current)?;
    if len == 0 {
        return Err(Problem::Truncated);
    }
    let mut index = 0u64;
    loop {
        // A full block is the last one only if nothing follows it.
        let mut peek = [0u8; 1];
        let last = len < block || fill(&mut input, &mut peek)? == 0;
        if len < TAG {
            return Err(Problem::Truncated);
        }
        let plain = cipher
            .decrypt(Nonce::from_slice(&nonce(index, last)), &current[..len])
            .map_err(|_| Problem::CannotOpen)?;
        if last && index > 0 && plain.is_empty() {
            return Err(Problem::CannotOpen);
        }
        output.write_all(&plain)?;
        if last {
            return Ok(header);
        }
        current[0] = peek[0];
        len = 1 + fill(&mut input, &mut current[1..])?;
        index += 1;
    }
}

/// Seals `plaintext` in memory with a new header (fresh salt, `DEFAULT_CHUNK`).
pub fn seal(
    key: &[u8; 32],
    keyring: &str,
    epoch: u64,
    plaintext: &[u8],
) -> Result<Vec<u8>, Problem> {
    let header = Header::new(keyring, epoch)?;
    let mut out =
        Vec::with_capacity(plaintext.len() + plaintext.len() / DEFAULT_CHUNK as usize * TAG + 256);
    seal_stream(key, &header, plaintext, &mut out)?;
    Ok(out)
}

/// Opens `sealed` in memory: its header and contents.
pub fn open(
    sealed: &[u8],
    keys: impl Fn(&str, u64) -> Option<[u8; 32]>,
) -> Result<(Header, Vec<u8>), Problem> {
    let mut out = Vec::new();
    let header = open_stream(sealed, &mut out, keys)?;
    Ok((header, out))
}

/// The object's id (§4): SHA-256 of all its bytes, lowercase hex.
pub fn object_id(sealed: &[u8]) -> String {
    nu9ve_json::sha256_hex(sealed)
}
