//! Opt-in runtime Markdown, separate from Checks output and ordinary CI polling.
//! App state carries intent/results, never authentication material.
mod browser;
mod child;
mod reader;
mod worker;
pub use browser::{Environment, take_environment};
#[doc(hidden)]
pub use child::run as run_child;
pub use worker::Worker;

use crate::{ci, domain::safe_text};

pub const ENV: &str = "GHT_GITHUB_USER_SESSION";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Source {
    Environment,
    Chrome,
    Chromium,
    Comet,
    Brave,
    Edge,
    Vivaldi,
    Arc,
    Opera,
    Safari,
}
impl Source {
    pub fn choices() -> Vec<Self> {
        let mut choices = vec![Self::Environment];
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            choices.extend([
                Self::Chrome,
                Self::Chromium,
                Self::Comet,
                Self::Brave,
                Self::Edge,
                Self::Vivaldi,
                Self::Opera,
            ]);
        }
        if cfg!(target_os = "macos") {
            choices.extend([Self::Arc, Self::Safari]);
        }
        choices
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Environment => "Environment variable",
            Self::Chrome => "Chrome",
            Self::Chromium => "Chromium",
            Self::Comet => "Comet",
            Self::Brave => "Brave",
            Self::Edge => "Edge",
            Self::Vivaldi => "Vivaldi",
            Self::Arc => "Arc",
            Self::Opera => "Opera",
            Self::Safari => "Safari (default profile)",
        }
    }
    pub fn has_profile(self) -> bool {
        !matches!(self, Self::Environment | Self::Safari)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Target {
    pub context: ci::Context,
    pub run: ci::RunKey,
    pub account: String,
    pub jobs: Vec<(u64, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Request {
    pub target: Target,
    pub source: Source,
    pub profile: String,
    pub serial: u64,
}

pub struct Consent {
    pub target: Target,
    pub source_index: usize,
    pub profile: String,
    pub editing_profile: bool,
    pub scroll: usize,
    pub error: Option<String>,
    /// Consent is disabled until the complete explanation fits or has been read.
    pub read_to_end: bool,
}
impl Consent {
    pub fn source(&self) -> Source {
        Source::choices()[self.source_index]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Summary {
    pub check: u64,
    pub name: String,
    pub markdown: String,
}
#[derive(Default)]
pub struct State {
    pub dialog: Option<Consent>,
    pub next: Option<Request>,
    pub pending: Option<Request>,
    pub result: Option<(Target, Vec<Summary>)>,
    pub error: Option<(Target, String)>,
    pub environment_available: bool,
    pub serial: u64,
}
impl State {
    pub fn cancel(&mut self) {
        self.serial += 1;
        self.next = None;
        self.pending = None;
    }
    pub fn receive(&mut self, request: Request, result: Result<Vec<Summary>, String>) -> bool {
        if self.pending.as_ref() != Some(&request) {
            return false;
        }
        self.pending = None;
        match result {
            Ok(value) => {
                self.error = None;
                self.result = Some((request.target, value));
            }
            Err(error) => self.error = Some((request.target, safe_text(&error))),
        }
        true
    }
}

#[cfg(test)]
#[path = "../tests/unit/web_summary.rs"]
mod tests;
