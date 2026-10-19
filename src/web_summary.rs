//! Opt-in runtime Markdown, separate from Checks output and ordinary CI polling.
//! App state carries intent/results, never authentication material.
mod browser;
mod child;
mod detection;
mod reader;
mod worker;
pub use browser::{Environment, take_environment};
#[doc(hidden)]
pub use child::run as run_child;
pub use detection::detected_sources;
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
    pub(super) fn candidates(platform: &str) -> Vec<Self> {
        let mut choices = vec![Self::Environment];
        if matches!(platform, "macos" | "linux") {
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
        if platform == "macos" {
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
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::Chrome => "chrome",
            Self::Chromium => "chromium",
            Self::Comet => "comet",
            Self::Brave => "brave",
            Self::Edge => "edge",
            Self::Vivaldi => "vivaldi",
            Self::Arc => "arc",
            Self::Opera => "opera",
            Self::Safari => "safari",
        }
    }
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Environment => "Environment",
            Self::Safari => "Safari",
            _ => self.label(),
        }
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

#[derive(Clone)]
pub struct Consent {
    pub target: Target,
    pub sources: Vec<Source>,
    pub source_index: usize,
    pub profile: String,
    pub editing_profile: bool,
    pub error: Option<String>,
    /// The full disclosure must be visible on one page before approval.
    pub fits: bool,
}
impl Consent {
    pub fn source(&self) -> Source {
        self.sources[self.source_index]
    }
}

/// Permission, not a credential. Never serialized or saved in preferences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub repo: String,
    pub account: String,
    pub source: Source,
    pub profile: String,
}
impl Grant {
    pub fn allows(&self, repo: &str, request: &Request) -> bool {
        self.repo == repo
            && self.account == request.target.account
            && self.source == request.source
            && self.profile == request.profile
    }
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Summary {
    pub check: u64,
    pub name: String,
    pub markdown: String,
}
pub struct State {
    pub dialog: Option<Consent>,
    pub next: Option<Request>,
    pub pending: Option<Request>,
    pub result: Option<(Target, Vec<Summary>)>,
    pub error: Option<(Target, String)>,
    pub environment_available: bool,
    pub sources: Vec<Source>,
    pub grant: Option<Grant>,
    pub serial: u64,
}
impl Default for State {
    fn default() -> Self {
        Self {
            dialog: None,
            next: None,
            pending: None,
            result: None,
            error: None,
            environment_available: false,
            sources: vec![Source::Environment],
            grant: None,
            serial: 0,
        }
    }
}
impl State {
    pub fn begin(&mut self, target: Target, source: Source, profile: String) {
        self.serial += 1;
        let request = Request {
            target,
            source,
            profile,
            serial: self.serial,
        };
        self.next = Some(request.clone());
        self.pending = Some(request);
        self.error = None;
    }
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
