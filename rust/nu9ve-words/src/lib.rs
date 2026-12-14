//! Bytes as Spanish words (`contracts/nu9ve-words-v1.md`): a key in words with a checksum, as a BIP-39 mnemonic
//! without its seed derivation (the bytes are the key), and a key's fingerprint in six words to compare two screens.
//!
//! ```
//! let key = [0u8; 32];
//! let words = nu9ve_words::to_words(&key).unwrap();
//! assert_eq!(words.len(), 24);
//! let typed = words.iter().map(|w| w.chars().take(4).collect::<String>()).collect::<Vec<_>>().join(" ");
//! assert_eq!(nu9ve_words::from_words(&typed).unwrap(), key.to_vec());
//! ```

use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The list of §1: 2048 words, NFC, one per line.
pub const LIST: &str = include_str!("../../../data/bip39-es.txt");
/// The SHA-256 of `LIST`, as the contract gives it.
pub const LIST_SHA256: &str = "0c639b0d58b6e56c18dcf418017ff341418a129e45fbf303361e8569edb02efe";

struct Words {
    shown: Vec<&'static str>,
    plain: Vec<String>,
}

fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    WORDS.get_or_init(|| {
        let shown: Vec<&str> = LIST.lines().collect();
        assert_eq!(shown.len(), 2048, "data/bip39-es.txt must have 2048 words");
        let plain = shown.iter().map(|w| plain(w)).collect();
        Words { shown, plain }
    })
}

/// Lowercase, without accents or diaeresis; ñ becomes n (§2).
pub fn plain(text: &str) -> String {
    text.to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect()
}

/// Why a text is not a key in words (§2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    WrongCount,
    /// The position of the word, from 1.
    UnknownWord(usize),
    BadChecksum,
}

impl Problem {
    pub fn code(&self) -> &'static str {
        match self {
            Problem::WrongCount => "wrong_count",
            Problem::UnknownWord(_) => "unknown_word",
            Problem::BadChecksum => "bad_checksum",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::UnknownWord(n) => write!(f, "unknown_word: word {n}"),
            other => f.write_str(other.code()),
        }
    }
}

impl std::error::Error for Problem {}

/// Reads `count` bits of `bytes` from bit `at`, most significant first.
fn bits(bytes: &[u8], at: usize, count: usize) -> usize {
    (at..at + count).fold(0, |acc, i| {
        acc << 1 | usize::from(bytes[i / 8] >> (7 - i % 8) & 1)
    })
}

/// The words of `data` (16, 20, 24, 28 or 32 bytes) with their checksum; `None` for another length.
pub fn to_words(data: &[u8]) -> Option<Vec<&'static str>> {
    if ![16, 20, 24, 28, 32].contains(&data.len()) {
        return None;
    }
    let mut all = data.to_vec();
    all.push(Sha256::digest(data)[0]);
    let count = (data.len() * 8 + data.len() / 4) / 11;
    Some(
        (0..count)
            .map(|i| words().shown[bits(&all, 11 * i, 11)])
            .collect(),
    )
}

/// The index of what a person wrote for one word: equal to a word without accents, or the start (four letters or
/// more) of exactly one.
fn find(token: &str) -> Option<usize> {
    let t = plain(token);
    let list = &words().plain;
    if let Some(i) = list.iter().position(|w| *w == t) {
        return Some(i);
    }
    if t.chars().count() < 4 {
        return None;
    }
    let mut matches = list.iter().enumerate().filter(|(_, w)| w.starts_with(&t));
    match (matches.next(), matches.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

/// The bytes of a key in words, as a person wrote it, or the first problem of §2.
pub fn from_words(text: &str) -> Result<Vec<u8>, Problem> {
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    if ![12, 15, 18, 21, 24].contains(&tokens.len()) {
        return Err(Problem::WrongCount);
    }
    let mut bitstring = Vec::with_capacity(tokens.len() * 11);
    for (n, token) in tokens.iter().enumerate() {
        let i = find(token).ok_or(Problem::UnknownWord(n + 1))?;
        bitstring.extend((0..11).rev().map(|b| (i >> b) & 1 == 1));
    }
    let check = bitstring.len() / 33;
    let data: Vec<u8> = bitstring[..bitstring.len() - check]
        .chunks(8)
        .map(|byte| byte.iter().fold(0u8, |acc, b| acc << 1 | u8::from(*b)))
        .collect();
    let expected = Sha256::digest(&data)[0] >> (8 - check);
    let got = bitstring[bitstring.len() - check..]
        .iter()
        .fold(0u8, |acc, b| acc << 1 | u8::from(*b));
    if got != expected {
        return Err(Problem::BadChecksum);
    }
    Ok(data)
}

/// The fingerprint of `data` in six words (§3): the first 66 bits of its SHA-256. Not a key: only to compare.
pub fn fingerprint_words(data: &[u8]) -> [&'static str; 6] {
    let digest = Sha256::digest(data);
    std::array::from_fn(|i| words().shown[bits(&digest, 11 * i, 11)])
}
