//! The group on Windows: a Job Object that only the supervisor holds. When its last handle closes,
//! even because the supervisor was killed, the system ends every process inside, so there is no
//! leader process to re-run.
//!
//! Every process enters the job before its first instruction (it starts suspended), so nothing it
//! launches can escape.
use crate::sys;
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CreateEventW, OpenThread, ResumeThread, SetEvent,
    THREAD_SUSPEND_RESUME,
};

/// The exit code of a process the supervisor cut: what `exit_signal` reads back as SIGKILL.
pub(crate) const CUT: u32 = 0x4E39_0009;

/// How long a cut group may take to let go of its files.
const SWEEP: Duration = Duration::from_secs(2);

/// Nothing to run: on Windows there is no leader. Kept so an app routes its leader arguments the
/// same way on every system.
pub fn watch() -> i32 {
    1
}

/// A kernel handle closed on drop.
struct Owned(HANDLE);

impl Owned {
    fn new(handle: HANDLE) -> io::Result<Self> {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is open and only closed here.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

// SAFETY: job, event and thread handles can be used and closed from any thread.
unsafe impl Send for Owned {}

pub struct Group {
    job: Owned,
    stop: Owned,
    listening: Owned,
    name: OsString,
}

/// A new manual-reset event under `name`; `None` when someone already has that name.
fn event(name: &std::ffi::OsStr) -> io::Result<Option<Owned>> {
    let name = sys::wide(name);
    // SAFETY: the name is NUL-terminated and lives for the call; the last error is read at once.
    unsafe {
        let handle = CreateEventW(std::ptr::null(), 1, 0, name.as_ptr());
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = Owned::new(handle)?;
        Ok((!taken).then_some(handle))
    }
}

fn stop_events() -> io::Result<(Owned, Owned, OsString)> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    for _ in 0..100 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let name = OsString::from(format!(
            "Local\\nu9ve-jobs-{}-{}-{nanos:x}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut listening = name.clone();
        listening.push(sys::LISTENING_SUFFIX);
        if let (Some(stop), Some(listening)) = (event(&name)?, event(&listening)?) {
            return Ok((stop, listening, name));
        }
    }
    Err(io::Error::other("no free event name"))
}

impl Group {
    /// Create the job and make `command` ready for it; [`Group::launch`] starts it. There is no
    /// leader, so `leader_args` go unused. `leases` stay with the supervisor: Windows gives a
    /// lock back when its process ends, the same moment the job ends the group.
    pub fn start(
        command: &mut Command,
        _leases: &[&File],
        _leader_args: &[&str],
    ) -> io::Result<Self> {
        // SAFETY: no name and no attributes, so the handle is private and not inheritable.
        let job = Owned::new(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) })?;
        // SAFETY: an all-zero limits structure means no limits.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the structure and its size match the information class.
        let limited = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        };
        if limited == 0 {
            return Err(io::Error::last_os_error());
        }
        let (stop, listening, name) = stop_events()?;
        let group = Self {
            job,
            stop,
            listening,
            name,
        };
        group.adopt(command);
        Ok(group)
    }

    /// Make another `command` ready for this group (a pipeline's producer).
    pub fn adopt(&self, command: &mut Command) {
        command
            .env(sys::STOP_VARIABLE, &self.name)
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
    }

    /// Start an adopted command inside the job.
    pub(crate) fn launch(&self, command: &mut Command) -> io::Result<Child> {
        let mut child = command.spawn()?;
        // SAFETY: both handles are open for the call.
        let entered = unsafe { AssignProcessToJobObject(self.job.0, child.as_raw_handle()) };
        let entered = if entered == 0 {
            Err(io::Error::last_os_error())
        } else {
            resume(child.id())
        };
        if let Err(error) = entered {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok(child)
    }

    /// Ask the group to stop. `false` when nobody can hear it, so waiting would only lose time:
    /// no process listens and no cancel file tells them either.
    pub(crate) fn ask(&self, cancel_file: Option<&Path>) -> bool {
        // SAFETY: the event is open.
        unsafe {
            SetEvent(self.stop.0);
        }
        sys::is_set(self.listening.0) || cancel_file.is_some_and(|path| path.exists())
    }

    /// End every process of the group now.
    pub(crate) fn kill(&self) {
        // SAFETY: the job is open.
        unsafe {
            TerminateJobObject(self.job.0, CUT);
        }
    }

    /// Processes still inside; 0 when it cannot be read.
    fn active(&self) -> u32 {
        // SAFETY: the structure and its size match the information class.
        unsafe {
            let mut usage: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
            let read = QueryInformationJobObject(
                self.job.0,
                JobObjectBasicAccountingInformation,
                (&raw mut usage).cast(),
                size_of_val(&usage) as u32,
                std::ptr::null_mut(),
            );
            if read == 0 { 0 } else { usage.ActiveProcesses }
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.kill();
        // Terminating is asynchronous: a partial output cannot be moved or removed until its
        // writer is really gone.
        let deadline = Instant::now() + SWEEP;
        while self.active() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Let a process created suspended run. `std` keeps its main thread's handle to itself, so the
/// thread is found by its owner; a process that has not run yet has only that one.
fn resume(process: u32) -> io::Result<()> {
    // SAFETY: the snapshot and each thread handle are checked and closed by `Owned`; `entry` has
    // the size the API asks for.
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0))?;
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snapshot.0, &raw mut entry);
        while more != 0 {
            if entry.th32OwnerProcessID == process {
                let thread = Owned::new(OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID))?;
                if ResumeThread(thread.0) == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                return Ok(());
            }
            more = Thread32Next(snapshot.0, &raw mut entry);
        }
    }
    Err(io::Error::other("the new process has no thread"))
}
