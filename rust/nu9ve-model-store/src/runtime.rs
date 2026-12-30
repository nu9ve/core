//! §3.1: the Visual C++ runtime beside a runner. A Windows just installed does not have it, and the archives of the
//! runners do not bring it: without it their program does not even open. Empty elsewhere.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// Name and bytes, those of `build.rs`.
static FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/runtime.rs"));

/// Leaves in `folder` what is missing. What is there stays: it may be in use, or newer.
pub(crate) fn complete(folder: &Path) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    for (name, bytes) in FILES {
        let to = folder.join(name);
        if to.exists() {
            continue;
        }
        // Another process may be doing the same, and the program may open meanwhile: it comes in whole.
        let aside = folder.join(format!(
            ".{name}.{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let done = fs::write(&aside, bytes).and_then(|()| fs::rename(&aside, &to));
        if let Err(e) = done {
            let _ = fs::remove_file(&aside);
            if !to.exists() {
                return Err(e);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_comes_in_and_what_is_there_stays() {
        let names: Vec<&str> = FILES.iter().map(|f| f.0).collect();
        if cfg!(all(windows, target_arch = "x86_64")) {
            assert_eq!(
                names,
                [
                    "msvcp140.dll",
                    "vcomp140.dll",
                    "vcruntime140.dll",
                    "vcruntime140_1.dll"
                ]
            );
        } else if !cfg!(windows) {
            assert!(names.is_empty());
        }
        assert!(FILES.iter().all(|(_, bytes)| bytes.starts_with(b"MZ")));
        let folder = std::env::temp_dir().join(format!("nu9ve-runtime-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        if let Some(first) = names.first() {
            fs::write(folder.join(first), b"theirs").unwrap();
        }
        complete(&folder).unwrap();
        for (i, (name, bytes)) in FILES.iter().enumerate() {
            let expected = if i == 0 { b"theirs" } else { *bytes };
            assert!(fs::read(folder.join(name)).unwrap() == expected, "{name}");
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), names.len());
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(complete(&folder).is_err(), !names.is_empty());
    }
}
