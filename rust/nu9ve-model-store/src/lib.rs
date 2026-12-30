//! The models a machine can use (nu9ve-speech-v1 §2 and §3), whatever they do: speech to text today, others later.
//!
//! * [`catalog`]: what the suite has tried, with its fixed revision, hashes, license and what it asks of a machine.
//! * [`machine`]: what this machine is.
//! * [`choice`]: which model suits it, and which one is used when nobody names one.
//! * [`store`]: the weights in one folder of the machine, downloaded once and checked.

pub mod catalog;
pub mod choice;
pub mod machine;
mod runtime;
pub mod store;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Why something did not happen: a code of nu9ve-speech-v1 §6 and one line about it, never for the person as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
}

impl Failure {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Failure {}

pub type Result<T> = std::result::Result<T, Failure>;

/// Ends the work that holds a clone of it, from another thread.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// `cancelled` once it was.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            return Err(Failure::new("cancelled", "cancelled"));
        }
        Ok(())
    }
}

/// A program that shows no window of its own and yields to what the person is doing.
pub fn quiet(program: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    command
}

/// Waits for a child and kills it if `cancel` says so. `tick` runs a few times per second.
pub fn wait(
    child: &mut std::process::Child,
    cancel: &Cancel,
    mut tick: impl FnMut(),
) -> Result<std::process::ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(e) => return Err(Failure::new("failed", e.to_string())),
        }
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            cancel.check()?;
        }
        tick();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
