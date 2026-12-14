//! POSIX paths as CPython's `pathlib` writes them.
use std::path::PathBuf;

/// `str(PurePosixPath(text))`.
pub fn normalize(text: &str) -> String {
    let leading = if text.starts_with("//") && !text.starts_with("///") {
        "//"
    } else if text.starts_with('/') {
        "/"
    } else {
        ""
    };
    let parts: Vec<&str> = text
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let body = parts.join("/");
    if leading.is_empty() && body.is_empty() {
        ".".into()
    } else {
        format!("{leading}{body}")
    }
}

/// `str(PurePosixPath(base) / child)`.
pub fn join(base: &str, child: &str) -> String {
    if child.starts_with('/') || base.is_empty() {
        return normalize(child);
    }
    // On the normalized base, so a root («/», «//») is not doubled into another one.
    let base = normalize(base);
    if base.ends_with('/') {
        normalize(&format!("{base}{child}"))
    } else {
        normalize(&format!("{base}/{child}"))
    }
}

/// `PurePosixPath(text).name` of a normalized path (see [`normalize`]): its last part, or `""` for
/// `.` and the roots.
pub fn name(text: &str) -> &str {
    let normalized = text.trim_end_matches('/');
    match normalized.rsplit('/').next().unwrap_or("") {
        "." => "",
        last => last,
    }
}

/// `str(PurePosixPath(text).parent)`.
pub fn parent(text: &str) -> String {
    let normalized = normalize(text);
    match normalized.rfind('/') {
        Some(0) => "/".into(),
        Some(1) if normalized.starts_with("//") => "//".into(),
        Some(index) => normalized[..index].to_string(),
        None => ".".into(),
    }
}

/// `str(PurePosixPath(text).with_suffix(suffix))`; `None` for names where pathlib versions disagree or
/// Python raises (an empty name, `.`, a name ending in a dot).
pub fn with_suffix(text: &str, suffix: &str) -> Option<String> {
    let normalized = normalize(text);
    let name = name(&normalized);
    if name.is_empty() || name == "." || name.ends_with('.') {
        return None;
    }
    let stem = match name.rfind('.') {
        Some(index) if index > 0 => &name[..index],
        _ => name,
    };
    let base = &normalized[..normalized.len() - name.len()];
    Some(format!("{base}{stem}{suffix}"))
}

/// `str(Path(text).expanduser())` for `~` and `~/…`; `~user` is refused.
pub fn expanduser(text: &str) -> Option<String> {
    if text == "~" || text.starts_with("~/") {
        let home = std::env::var("HOME")
            .ok()
            .filter(|home| !home.is_empty())
            .or_else(|| std::env::home_dir().map(|home| home.to_string_lossy().into_owned()))?;
        let rest = text[1..].trim_start_matches('/');
        return Some(if rest.is_empty() {
            normalize(&home)
        } else {
            join(&home, rest)
        });
    }
    if text.starts_with('~') {
        return None;
    }
    Some(normalize(text))
}

/// `str(Path(text).resolve())`, non-strict like `os.path.realpath`. `None` past 40 links, where
/// CPython keeps the unresolved rest.
pub fn resolve(text: &str) -> Option<String> {
    let absolute = if text.starts_with('/') {
        text.to_string()
    } else {
        join(std::env::current_dir().ok()?.to_str()?, text)
    };
    let mut resolved = PathBuf::from("/");
    let mut pending: Vec<String> = absolute
        .split('/')
        .filter(|p| !p.is_empty())
        .rev()
        .map(String::from)
        .collect();
    let mut links = 0;
    while let Some(part) = pending.pop() {
        match part.as_str() {
            "." => continue,
            ".." => {
                resolved.pop();
                continue;
            }
            _ => {}
        }
        let candidate = resolved.join(&part);
        match std::fs::symlink_metadata(&candidate) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                links += 1;
                if links > 40 {
                    return None;
                }
                let target = std::fs::read_link(&candidate).ok()?;
                let target = target.to_str()?;
                if target.starts_with('/') {
                    resolved = PathBuf::from("/");
                }
                pending.extend(
                    target
                        .split('/')
                        .filter(|p| !p.is_empty())
                        .rev()
                        .map(String::from),
                );
            }
            _ => resolved = candidate,
        }
    }
    Some(normalize(resolved.to_str()?))
}
