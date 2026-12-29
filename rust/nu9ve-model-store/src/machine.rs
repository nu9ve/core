//! What this machine is, as far as choosing a model goes. It never leaves the machine by itself.
//!
//! The free memory is not here: it changes with every window the person opens, and the model would change with it.

use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gpu {
    pub name: String,
    /// Its own, or on Apple silicon the memory of the machine, which it shares.
    pub memory_bytes: Option<u64>,
    /// How a runner reaches it: `metal`. `None` when the suite has no runner that uses it.
    pub api: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    /// As in `std::env::consts`.
    pub os: String,
    pub arch: String,
    pub cpu: Option<String>,
    /// What decides whether a model is usable here: `avx2` on x86_64, `neon` on aarch64.
    pub cpu_features: Vec<String>,
    pub cores: u64,
    /// `None` when the system did not say.
    pub memory_bytes: Option<u64>,
    pub gpus: Vec<Gpu>,
}

fn cpu_features() -> Vec<String> {
    #[cfg(target_arch = "x86_64")]
    let known = [("avx2", std::arch::is_x86_feature_detected!("avx2"))];
    #[cfg(not(target_arch = "x86_64"))]
    let known = [("neon", cfg!(target_arch = "aarch64"))];
    let there = known.into_iter().filter(|(_, there)| *there);
    there.map(|(name, _)| name.to_owned()).collect()
}

impl Machine {
    pub fn detect() -> Self {
        let cpu = system::cpu();
        let memory_bytes = system::memory();
        Self {
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            cpu_features: cpu_features(),
            cores: std::thread::available_parallelism().map_or(1, |n| n.get() as u64),
            gpus: system::gpus(cpu.as_deref(), memory_bytes),
            cpu,
            memory_bytes,
        }
    }

    pub fn to_json(&self) -> Value {
        let gpus: Vec<Value> = self
            .gpus
            .iter()
            .map(|g| json!({"name": g.name, "memory_bytes": g.memory_bytes, "api": g.api}))
            .collect();
        json!({"os": self.os, "arch": self.arch, "cpu": self.cpu, "cpu_features": self.cpu_features,
               "cores": self.cores, "memory_bytes": self.memory_bytes, "gpus": gpus})
    }

    /// What [`Machine::to_json`] wrote: a test, or a machine that tells another one what it is.
    pub fn from_json(v: &Value) -> Option<Self> {
        let text = |v: &Value| v.as_str().map(str::to_owned);
        Some(Self {
            os: text(&v["os"])?,
            arch: text(&v["arch"])?,
            cpu: text(&v["cpu"]),
            cpu_features: v["cpu_features"]
                .as_array()?
                .iter()
                .filter_map(text)
                .collect(),
            cores: v["cores"].as_u64()?,
            memory_bytes: v["memory_bytes"].as_u64(),
            gpus: v["gpus"]
                .as_array()?
                .iter()
                .filter_map(|g| {
                    Some(Gpu {
                        name: text(&g["name"])?,
                        memory_bytes: g["memory_bytes"].as_u64(),
                        api: text(&g["api"]),
                    })
                })
                .collect(),
        })
    }
}

/// The free space where `path` is or will be. `None` when the system does not say.
pub fn disk_free(path: &Path) -> Option<u64> {
    system::disk_free(path.ancestors().find(|p| p.is_dir())?)
}

#[cfg(unix)]
pub(crate) fn statvfs_free(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: a zeroed statvfs is valid, `path` ends in NUL and the call only fills `info`.
    let info = unsafe {
        let mut info: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(path.as_ptr(), &mut info) != 0 {
            return None;
        }
        info
    };
    #[allow(clippy::unnecessary_cast)]
    Some((info.f_bavail as u64).saturating_mul(info.f_frsize as u64))
}

#[cfg(target_os = "macos")]
mod system {
    use super::Gpu;
    pub(super) use super::statvfs_free as disk_free;

    /// What `sysctl` has under `name`, up to 256 bytes.
    fn sysctl(name: &std::ffi::CStr) -> Option<Vec<u8>> {
        let mut bytes = vec![0_u8; 256];
        let mut size = bytes.len();
        // SAFETY: `name` ends in NUL, and the call writes at most `size` bytes in `bytes`.
        let done = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                bytes.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (done == 0).then(|| {
            bytes.truncate(size);
            bytes
        })
    }

    pub fn cpu() -> Option<String> {
        let bytes = sysctl(c"machdep.cpu.brand_string")?;
        let text = String::from_utf8_lossy(&bytes);
        Some(text.trim_end_matches('\0').trim().to_owned()).filter(|t| !t.is_empty())
    }

    pub fn memory() -> Option<u64> {
        Some(u64::from_ne_bytes(sysctl(c"hw.memsize")?.try_into().ok()?))
    }

    /// Apple silicon: the graphics are in the chip. The card of an Intel Mac is not looked for.
    pub fn gpus(cpu: Option<&str>, memory: Option<u64>) -> Vec<Gpu> {
        if !cfg!(target_arch = "aarch64") {
            return vec![];
        }
        vec![Gpu {
            name: cpu.unwrap_or("Apple").to_owned(),
            memory_bytes: memory,
            api: Some("metal".into()),
        }]
    }
}

#[cfg(windows)]
mod system {
    use super::Gpu;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_ANY, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    /// A value of the machine's registry, up to 512 bytes.
    fn registry(key: &str, value: &str, kind: u32) -> Option<Vec<u8>> {
        let mut bytes = vec![0_u8; 512];
        let mut size = bytes.len() as u32;
        // SAFETY: both names end in NUL, and the call writes at most `size` bytes in `bytes`.
        let done = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                wide(key).as_ptr(),
                wide(value).as_ptr(),
                kind,
                std::ptr::null_mut(),
                bytes.as_mut_ptr().cast(),
                &mut size,
            )
        };
        (done == 0).then(|| {
            bytes.truncate(size as usize);
            bytes
        })
    }

    fn registry_text(key: &str, value: &str) -> Option<String> {
        let bytes = registry(key, value, RRF_RT_REG_SZ)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        let text = String::from_utf16_lossy(&units).trim().to_owned();
        Some(text).filter(|t| !t.is_empty())
    }

    pub fn cpu() -> Option<String> {
        registry_text(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
    }

    pub fn memory() -> Option<u64> {
        // SAFETY: a zeroed MEMORYSTATUSEX with its own size is what the call asks for.
        unsafe {
            let mut status: MEMORYSTATUSEX = std::mem::zeroed();
            status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.ullTotalPhys)
        }
    }

    /// The display adapters with a driver. None has an `api`: the build of whisper.cpp for Windows in the catalog
    /// uses the processor only.
    pub fn gpus(_: Option<&str>, _: Option<u64>) -> Vec<Gpu> {
        const DISPLAY: &str =
            r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let mut found: Vec<Gpu> = vec![];
        for n in 0..16 {
            let key = format!(r"{DISPLAY}\{n:04}");
            // Only a real card says its memory: a remote desktop or a virtual screen does not.
            let Some(memory) = registry(&key, "HardwareInformation.qwMemorySize", RRF_RT_ANY)
                .and_then(|b| Some(u64::from_le_bytes(b.try_into().ok()?)))
            else {
                continue;
            };
            let gpu = Gpu {
                name: registry_text(&key, "DriverDesc").unwrap_or_else(|| "GPU".into()),
                memory_bytes: Some(memory),
                api: None,
            };
            // A card that changed its driver or its slot is there twice.
            if !found.contains(&gpu) {
                found.push(gpu);
            }
        }
        found
    }

    pub fn disk_free(folder: &Path) -> Option<u64> {
        let mut free = 0;
        // SAFETY: the path ends in NUL and the call only writes `free`; the other two may be null.
        let done = unsafe {
            GetDiskFreeSpaceExW(
                wide(folder).as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (done != 0).then_some(free)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use super::Gpu;
    #[cfg(unix)]
    pub(super) use super::statvfs_free as disk_free;

    #[cfg(not(unix))]
    pub fn disk_free(_: &std::path::Path) -> Option<u64> {
        None
    }

    /// The first line of a file of `/proc` that starts with `key`, after its colon.
    fn line(file: &str, key: &str) -> Option<String> {
        let text = std::fs::read_to_string(file).ok()?;
        let line = text.lines().find(|l| l.starts_with(key))?;
        Some(line.split_once(':')?.1.trim().to_owned())
    }

    pub fn cpu() -> Option<String> {
        line("/proc/cpuinfo", "model name")
    }

    pub fn memory() -> Option<u64> {
        let kib: u64 = line("/proc/meminfo", "MemTotal")?
            .strip_suffix("kB")?
            .trim()
            .parse()
            .ok()?;
        kib.checked_mul(1024)
    }

    pub fn gpus(_: Option<&str>, _: Option<u64>) -> Vec<Gpu> {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_machine_says_what_it_is() {
        let machine = Machine::detect();
        assert!(machine.cores > 0);
        assert_eq!(
            Machine::from_json(&machine.to_json()),
            Some(machine.clone())
        );
        #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
        assert!(machine.memory_bytes.unwrap() > 1 << 30, "{machine:?}");
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            assert!(machine.cpu.unwrap().starts_with("Apple"));
            assert_eq!(machine.gpus[0].api.as_deref(), Some("metal"));
            assert_eq!(machine.cpu_features, ["neon"]);
        }
    }

    #[test]
    fn the_free_space_is_that_of_the_nearest_folder_there_is() {
        let folder = std::env::temp_dir();
        assert!(disk_free(&folder).unwrap() > 0);
        assert!(disk_free(&folder.join("not/there/yet")).unwrap() > 0);
    }
}
