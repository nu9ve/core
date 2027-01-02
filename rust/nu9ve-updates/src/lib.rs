//! Whether there is a newer version of the app and when to say so (nu9ve-updates-v1), for an app whose releases are in
//! its public repo on GitHub. The pair of `Nu9veUpdates` (Swift) and `Nu9ve.Updates` (C#), with the same state file.
//!
//! ```no_run
//! # use nu9ve_updates::{Checker, GitHubFeed, Machine, now};
//! # let file = std::path::PathBuf::from("updates.json");
//! let mut updates = Checker::new("1.0.0", Some(file), true);
//! let feed = GitHubFeed::new("owner", "app", "app", Machine::current());
//! // At launch and each time the app comes back to the front, in a thread of the app:
//! if updates.start_if_due(now()) {
//!     let answer = feed.fetch(); // without holding a lock on `updates`
//!     updates.finish(&answer, now());
//! }
//! if let Some(release) = updates.notice(now()) {
//!     // the window says it, and «Descargar…» opens the app's own downloads page
//! }
//! ```

mod checker;
mod github;
mod machine;

pub use checker::{CHECK_INTERVAL, Checker, LATER_INTERVAL, RETRY_INTERVAL, State, now};
pub use github::{GitHubFeed, MAX_LIST_BYTES, MAX_MANIFEST_BYTES, MAX_MANIFESTS, Reply};
pub use machine::Machine;

/// A version that can be compared (§2): one to four numbers; what is missing is zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReleaseVersion([u32; 4]);

impl ReleaseVersion {
    /// None for anything else, a preliminary version included: it is not announced.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = [0; 4];
        for (i, piece) in text.split('.').enumerate() {
            let good = (1..=9).contains(&piece.len()) && piece.bytes().all(|b| b.is_ascii_digit());
            *parts.get_mut(i)? = if good {
                piece.parse().ok()?
            } else {
                return None;
            };
        }
        Some(Self(parts))
    }
}

/// A published version of the app, as the app needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvailableRelease {
    pub version: String,
    /// `YYYY-MM-DD`.
    pub build_date: String,
}

/// What a check said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It could not be asked or read.
    Failed,
    /// The newest release for this machine; None when none is published for it.
    Newest(Option<AvailableRelease>),
}
