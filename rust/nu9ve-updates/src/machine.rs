/// What a release has to match to run here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// `macos` or `windows`, as in the manifest.
    pub platform: String,
    pub arch: String,
    pub system: String,
}

impl Machine {
    /// This machine, with the processor the app was built for. On another system there is never a release.
    pub fn current() -> Self {
        let arch = match std::env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "x64",
            other => other,
        };
        Self {
            platform: std::env::consts::OS.to_owned(),
            arch: arch.to_owned(),
            system: system().unwrap_or_default(),
        }
    }
}

#[cfg(target_os = "macos")]
fn system() -> Option<String> {
    let mut text = [0u8; 32];
    let mut size = text.len();
    // SAFETY: the name ends in zero, and `size` is the size of `text`, which the call does not pass.
    let failed = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            text.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    let text = std::ffi::CStr::from_bytes_until_nul(&text).ok()?;
    (failed == 0).then(|| text.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn system() -> Option<String> {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid structure that says its own size.
    let status = unsafe { RtlGetVersion(&mut info) };
    (status == 0).then(|| {
        format!(
            "{}.{}.{}",
            info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
        )
    })
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system() -> Option<String> {
    None
}
