//! `str` methods.

/// `str.isspace` for one character.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `str.strip()`.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `" ".join(text.split())`.
pub fn collapse_spaces(text: &str) -> String {
    text.split(is_space)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `str.lower()`. Rust 1.89 and later and Python 3.14 share Unicode 16.0, final sigma included.
pub fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// `str.lower()` and `str.casefold()` restricted to ASCII, where both agree with Rust on any version.
pub fn lower_ascii(text: &str) -> Option<String> {
    text.is_ascii().then(|| text.to_ascii_lowercase())
}

/// `str.casefold()` from the pinned Unicode 15.0 tables; `None` for a code point 15.0 leaves unassigned.
/// Case folding is stable for assigned characters, so later Pythons fold them the same.
pub fn casefold(text: &str) -> Option<String> {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars() {
        match crate::unicode::casefold(c)? {
            Some(mapping) => folded.push_str(mapping),
            None => folded.push(c),
        }
    }
    Some(folded)
}

/// Python's «cased»: lowercase, uppercase or titlecase. `None` outside the pinned Unicode 15.0.
fn cased(c: char) -> Option<bool> {
    Some(c.is_lowercase() || c.is_uppercase() || crate::unicode::titlecase(c)?)
}

/// `str.title()`: a cased character after an uncased one starts a word with its titlecase; the rest of
/// the word lowers, a capital sigma at its end to the final `ς`. `None` for a code point Unicode 15.0
/// leaves unassigned.
pub fn title(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut previous = false;
    for (index, c) in text.char_indices() {
        let cased = cased(c)?;
        if cased && !previous {
            match crate::unicode::title(c)? {
                Some(mapping) => out.push_str(mapping),
                None => out.extend(c.to_uppercase()),
            }
        } else if c == 'Σ' {
            out.push(if sigma_is_final(text, index) {
                'ς'
            } else {
                'σ'
            });
        } else if cased {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
        previous = cased;
    }
    Some(out)
}

/// Whether the capital sigma at byte `index` lowers to the final form. Rust's `to_lowercase` applies
/// Unicode's Final_Sigma rule (a cased letter before, none after, skipping case-ignorable ones) to the
/// whole string; this asks it about one sigma by lowering a copy where every other cased letter is `a`
/// and everything else stays, so each character keeps its place.
fn sigma_is_final(text: &str, index: usize) -> bool {
    let probe: String = text
        .char_indices()
        .map(|(at, c)| {
            if at == index || !(c.is_lowercase() || c.is_uppercase()) {
                c
            } else {
                'a'
            }
        })
        .collect();
    let position = text[..index].chars().count();
    probe.to_lowercase().chars().nth(position) == Some('ς')
}

/// `str.splitlines()`.
pub fn splitlines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut current));
            }
            '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}'
            | '\u{2029}' => {
                lines.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// `text[-count:]`, by code points.
pub fn tail(text: &str, count: usize) -> &str {
    let total = text.chars().count();
    if total <= count {
        return text;
    }
    match text.char_indices().nth(total - count) {
        Some((index, _)) => &text[index..],
        None => "",
    }
}
