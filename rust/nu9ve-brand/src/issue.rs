//! Findings of validating and resolving a DNA (and of whoever checks designs against it): a stable code, a severity and where it happened.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// One finding. `code` is stable and documented in the contract; `message` is for people, in Spanish: an app in
/// another language says it from `code`, `at` and its own words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    /// JSON-pointer-like location inside the input (`/colors/primary`, `/design/images/0`).
    pub at: String,
}

impl Issue {
    pub fn new(
        code: &'static str,
        severity: Severity,
        at: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            severity,
            message: message.into(),
            at: at.into(),
        }
    }

    pub fn error(code: &'static str, at: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Error, at, message)
    }

    pub fn warning(code: &'static str, at: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Warning, at, message)
    }

    pub fn info(code: &'static str, at: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Info, at, message)
    }
}

/// True when no finding is an error: the input can go to production (warnings are allowed).
pub fn passes(issues: &[Issue]) -> bool {
    issues.iter().all(|i| i.severity != Severity::Error)
}
