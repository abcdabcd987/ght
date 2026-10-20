//! Qualified destinations. Parsing an address never executes it or changes context.
use crate::domain::{Repo, Target};
use anyhow::{Context, Result, ensure};
use tui_textarea::TextArea;

pub const ADDRESS_LIMIT: usize = 8192;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Internal(Target),
    Browser(String),
}
impl Destination {
    pub fn parse(input: &str, current: &Repo) -> Result<Self> {
        let input = input.trim();
        ensure!(
            !input.is_empty() && input.len() <= ADDRESS_LIMIT,
            "Enter an address (up to 8 KiB)"
        );
        ensure!(
            !input.chars().any(char::is_control),
            "Address contains a control character"
        );
        let number = |value: &str| -> Result<u64> {
            ensure!(
                !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()),
                "Expected a positive PR number"
            );
            value
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .context("Expected a positive PR number")
        };
        if input.bytes().all(|c| c.is_ascii_digit()) || input.starts_with('#') {
            return Ok(Self::Internal(Target {
                repo: current.clone(),
                pr: Some(number(input.strip_prefix('#').unwrap_or(input))?),
                actions: None,
            }));
        }
        if !input.contains("://") {
            if let Some((repo, pr)) = input.split_once('#') {
                return Ok(Self::Internal(Target {
                    repo: repo.parse()?,
                    pr: Some(number(pr)?),
                    actions: None,
                }));
            }
            return Ok(Self::Internal(input.parse()?));
        }
        let url = url::Url::parse(input).context("Invalid URL")?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none(),
            "Only http(s) URLs without embedded credentials are supported"
        );
        let parts: Vec<_> = url
            .path_segments()
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        if url.scheme() == "https"
            && url.host_str() == Some("github.com")
            && url.port().is_none()
            // Preserve deep-link anchors in the browser until there is an exact
            // internal comment/step/line address model; never silently drop one.
            && url.fragment().is_none()
            && (parts.len() == 2 || parts.get(2) == Some(&"pull") || parts.get(3) == Some(&"runs"))
        {
            return Ok(Self::Internal(input.parse()?));
        }
        Ok(Self::Browser(url.to_string()))
    }
    pub fn label(&self) -> String {
        match self {
            Self::Browser(_) => "Open in your browser (not inside ght)".into(),
            Self::Internal(t) => match (t.pr, t.actions) {
                (Some(n), _) => format!("Open {} PR #{n} in ght", t.repo),
                (_, Some(a)) => format!(
                    "Open {} Actions run {}{} in ght",
                    t.repo,
                    a.run,
                    a.job.map_or(String::new(), |j| format!(" · job {j}"))
                ),
                _ => format!("Open {} pull requests in ght", t.repo),
            },
        }
    }
}
#[derive(Default)]
pub struct Dialog {
    pub text: TextArea<'static>,
    pub error: Option<String>,
}
#[derive(Default)]
pub struct State {
    pub dialog: Option<Dialog>,
    pub pending: Option<Target>,
    pub browser: Option<String>,
    pub current: Option<Target>,
    pub history: Vec<Target>,
    pub returning: bool,
    /// Native workers are rebound only after a successful destination read.
    pub epoch: u64,
    pub local_git_enabled: bool,
    pub url_transport: bool,
}
pub enum Opened {
    Pr(Box<crate::domain::PullRequest>),
    List(Vec<crate::domain::PrSummary>),
    Actions(Box<crate::ci::Run>, Option<crate::ci::JobKey>),
}
pub fn available(app: &crate::app::App) -> bool {
    !app.input_suspended
        && app.editor.is_none()
        && !app.conversation.active()
        && !app.unsaved
        && !app.conversation.unsaved
        && app.review_dialog.is_none()
        && app.web_summary.dialog.is_none()
        && app.theme_picker.is_none()
        && app.search.is_none()
        && app.local.pane.is_none()
        && !app.help
        && app.diagnostics.is_none()
        && app.menu.is_none()
}

#[cfg(test)]
#[path = "../tests/unit/navigation.rs"]
mod tests;
