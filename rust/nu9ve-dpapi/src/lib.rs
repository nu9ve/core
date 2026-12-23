//! Windows Data Protection (DPAPI) for the current user: [`seal`] gives bytes that only this user on this
//! machine opens, with no size limit, to keep in a file of the app. The Credential Manager holds 2560 bytes
//! per entry, which a session with its tokens can pass.
//!
//! It protects from other users, from another machine and from a copy of the file. Any program of the same
//! user can open it, as with the Credential Manager. `purpose` is not a secret: it ties the bytes to their
//! place, so one sealed file put in the place of another does not open.
#![cfg(windows)]

use std::io;
use std::ptr;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

fn blob(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(|_| io::ErrorKind::InvalidInput)?,
        // The calls below only read their inputs.
        pbData: bytes.as_ptr().cast_mut(),
    })
}

/// Copies what the system allocated, wipes it and frees it.
fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: a successful call gave `cbData` bytes at `pbData`, ours until LocalFree, freed once here.
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = bytes.to_vec();
        for b in bytes {
            ptr::write_volatile(b, 0);
        }
        LocalFree(out.pbData.cast());
        copy
    }
}

const EMPTY: CRYPT_INTEGER_BLOB = CRYPT_INTEGER_BLOB {
    cbData: 0,
    pbData: ptr::null_mut(),
};

/// Seals `secret` for this user on this machine. Never shows a window.
pub fn seal(purpose: &str, secret: &[u8]) -> io::Result<Vec<u8>> {
    let (input, entropy, mut out) = (blob(secret)?, blob(purpose.as_bytes())?, EMPTY);
    // SAFETY: the inputs outlive the call; `out` is filled by the system and freed in `take`.
    let done = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            &entropy,
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(take(out))
}

/// Opens what [`seal`] gave with the same `purpose`. Fails for another user, another machine, another
/// purpose or bytes that changed.
pub fn open(purpose: &str, sealed: &[u8]) -> io::Result<Vec<u8>> {
    let (input, entropy, mut out) = (blob(sealed)?, blob(purpose.as_bytes())?, EMPTY);
    // SAFETY: as in `seal`; the description is not asked for.
    let done = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            &entropy,
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(take(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_with_its_purpose_and_unchanged() {
        for secret in [&b""[..], b"one", &[7; 64 * 1024]] {
            let sealed = seal("service/name", secret).unwrap();
            assert_eq!(open("service/name", &sealed).unwrap(), secret);
            assert!(open("service/other", &sealed).is_err());
            let mut changed = sealed.clone();
            let last = changed.len() - 1;
            changed[last] ^= 1;
            assert!(open("service/name", &changed).is_err());
        }
        let sealed = seal("p", b"a secret of the person").unwrap();
        assert!(!sealed.windows(8).any(|w| w == b"a secret"));
        assert!(open("p", b"").is_err());
        assert!(open("p", b"not sealed").is_err());
    }
}
