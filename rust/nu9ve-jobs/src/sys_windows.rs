//! The Windows side of [`crate::sys`]: the same names, without signals.
//!
//! The Unix signal numbers stay as names for «asked to stop» and «cut» in the events and in
//! [`received`], so an app reads one vocabulary on every system. A process learns that it was asked
//! to stop through a named event its supervisor created (`NU9VE_JOBS_STOP`), never through
//! `GenerateConsoleCtrlEvent`, which does not reach a process without a console
//! (nu9ve-engine-v1 §6.2). In a terminal, Ctrl+C and closing the window count too.
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
use windows_sys::Win32::System::Console::{CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows_sys::Win32::System::Threading::{
    EVENT_MODIFY_STATE, OpenEventW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForSingleObject,
};
use windows_sys::core::BOOL;

pub const SIGHUP: i32 = 1;
pub const SIGINT: i32 = 2;
pub const SIGKILL: i32 = 9;
pub const SIGTERM: i32 = 15;
/// `ERROR_NOT_SAME_DEVICE`, the cross-device error of a rename or a hard link.
pub const EXDEV: i32 = 17;

/// The variable with the name of the event that asks a process to stop.
pub(crate) const STOP_VARIABLE: &str = "NU9VE_JOBS_STOP";
/// Added to that name: the event a process sets to say it listens to the first one.
pub(crate) const LISTENING_SUFFIX: &str = "-listening";

/// The last cancellation request received (0 = none).
static RECEIVED: AtomicI32 = AtomicI32::new(0);
/// The stop event of this process's supervisor (0 = none). Open until the process ends.
static STOP: AtomicIsize = AtomicIsize::new(0);

pub(crate) fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Whether an event is set, without waiting.
pub(crate) fn is_set(event: HANDLE) -> bool {
    // SAFETY: the caller keeps the handle open; a zero timeout never blocks.
    unsafe { WaitForSingleObject(event, 0) == WAIT_OBJECT_0 }
}

/// Runs on its own thread. Closing the window, logging off and shutting down end the process as
/// soon as this returns, so those wait for the supervisor to stop its group first.
unsafe extern "system" fn console(event: u32) -> BOOL {
    if event == CTRL_C_EVENT {
        RECEIVED.store(SIGINT, Ordering::SeqCst);
        return 1;
    }
    RECEIVED.store(SIGHUP, Ordering::SeqCst);
    if event > 1 {
        std::thread::sleep(Duration::from_secs(5));
    }
    1
}

/// Turn Ctrl+C, a closed console and the supervisor's stop event into a cancellation request
/// instead of dying with the child still running. Tells the supervisor that this process listens,
/// so it gives it the grace period.
pub fn install_cancellation_handlers() {
    // SAFETY: `console` only stores into an atomic and sleeps; registering it twice is harmless.
    unsafe {
        SetConsoleCtrlHandler(Some(console), 1);
    }
    if STOP.load(Ordering::SeqCst) != 0 {
        return;
    }
    let Some(name) = std::env::var_os(STOP_VARIABLE) else {
        return;
    };
    let mut listening = name.clone();
    listening.push(LISTENING_SUFFIX);
    let (name, listening) = (wide(&name), wide(&listening));
    // SAFETY: both names are NUL-terminated and live for the calls; null handles are checked.
    unsafe {
        let stop = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if stop.is_null() {
            return;
        }
        if STOP
            .compare_exchange(0, stop as isize, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            CloseHandle(stop);
            return;
        }
        let heard = OpenEventW(EVENT_MODIFY_STATE, 0, listening.as_ptr());
        if !heard.is_null() {
            SetEvent(heard);
            CloseHandle(heard);
        }
    }
}

pub fn received() -> i32 {
    let received = RECEIVED.load(Ordering::SeqCst);
    let stop = STOP.load(Ordering::SeqCst);
    if received == 0 && stop != 0 && is_set(stop as HANDLE) {
        RECEIVED.store(SIGTERM, Ordering::SeqCst);
        return SIGTERM;
    }
    received
}

pub fn pid() -> i32 {
    i32::try_from(std::process::id()).unwrap_or(0)
}

/// Atomic exclusive placement. Hard links are preferred where available.
pub fn place_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    match std::fs::hard_link(source, target) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(error),
        Err(_) => {}
    }
    rename_exclusive(source, target)
}

/// Rename that fails when `target` exists (`std::fs::rename` replaces it).
pub(crate) fn rename_exclusive(source: &Path, target: &Path) -> io::Result<()> {
    let (from, to) = (wide(source.as_os_str()), wide(target.as_os_str()));
    // SAFETY: both pointers are NUL-terminated and remain live for the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
