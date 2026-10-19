use crate::{
    app::App,
    web_summary::{Consent, Grant, ReadMode, Source, Target},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    pub fn web_summary_display_target(&self) -> Option<Target> {
        self.web_summary_target().or_else(|| {
            self.web_summary
                .visible_target()
                .filter(|target| {
                    self.ci.view.as_ref().and_then(|v| v.run) == Some(target.run)
                        && self.ci_context().as_ref() == Some(&target.context)
                        && self.account == target.account
                })
                .cloned()
        })
    }
    pub fn web_summary_target(&self) -> Option<Target> {
        let run = self.ci.view.as_ref()?.run?;
        let detail = self.ci.detail.as_ref().filter(|d| d.run.key == run)?;
        if !detail.warnings.is_empty() {
            return None;
        }
        Some(Target {
            context: self.ci_context()?,
            run,
            account: self.account.clone(),
            jobs: detail
                .jobs
                .iter()
                .filter_map(|j| Some((j.check_id?, j.name.clone())))
                .collect(),
        })
    }
    pub fn open_web_summary(&mut self) {
        self.web_summary_action(false);
    }
    pub fn configure_web_summary(&mut self) {
        self.web_summary_action(true);
    }
    fn web_summary_action(&mut self, configure: bool) {
        if !configure && self.ci.view.as_ref().is_some_and(|view| view.job.is_some()) {
            self.status = "Select the run's Summary to read runtime job summaries.".into();
            return;
        }
        let target = if configure {
            self.web_summary_display_target()
        } else {
            self.web_summary_target()
        };
        let Some(target) = target else {
            self.status =
                "Select a run and wait for its complete job list before reading web summaries."
                    .into();
            return;
        };
        if !configure
            && let Some(grant) = &self.web_summary.grant
            && grant.repo == self.repo.to_string()
            && grant.account == target.account
        {
            self.web_summary
                .begin(target, grant.source, grant.profile.clone());
            self.status = "Reading web summaries… Ctrl+g cancels.".into();
            self.ci.revision += 1;
            return;
        }
        let previous = self.web_summary.grant.as_ref();
        let sources = self.web_summary.sources.clone();
        let source_index = previous
            .and_then(|g| sources.iter().position(|s| *s == g.source))
            .unwrap_or_else(|| {
                usize::from(!self.web_summary.environment_available && sources.len() > 1)
            });
        self.web_summary.dialog = Some(Consent {
            target,
            sources,
            source_index,
            profile: previous.map_or_else(|| "Default".into(), |g| g.profile.clone()),
            editing_profile: false,
            error: None,
            fits: false,
        });
        self.projection_generation += 1;
    }
    pub fn select_web_summary_source(&mut self, index: usize) {
        if let Some(dialog) = &mut self.web_summary.dialog
            && !dialog.editing_profile
            && index < dialog.sources.len()
        {
            dialog.source_index = index;
            dialog.error = None;
            dialog.fits = false;
            self.projection_generation += 1;
        }
    }
    pub fn web_summary_key(&mut self, key: KeyEvent) {
        if self.input_suspended {
            if key.code == KeyCode::Esc {
                self.web_summary.dialog = None;
            }
            return;
        }
        let current = self.web_summary_target();
        let Some(dialog) = &mut self.web_summary.dialog else {
            return;
        };
        self.projection_generation += 1;
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            if key.code == KeyCode::Char('c') {
                self.web_summary.dialog = None;
            }
            return;
        }
        if dialog.editing_profile {
            dialog.fits = false;
            match key.code {
                KeyCode::Esc | KeyCode::Enter => dialog.editing_profile = false,
                KeyCode::Backspace => {
                    dialog.profile.pop();
                }
                KeyCode::Char(c)
                    if !c.is_control()
                        && !['/', '\\'].contains(&c)
                        && dialog.profile.len() < 100 =>
                {
                    dialog.profile.push(c)
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Esc => self.web_summary.dialog = None,
            KeyCode::Left => {
                let i = (dialog.source_index + dialog.sources.len() - 1) % dialog.sources.len();
                self.select_web_summary_source(i);
            }
            KeyCode::Right | KeyCode::Tab => {
                let i = (dialog.source_index + 1) % dialog.sources.len();
                self.select_web_summary_source(i);
            }
            KeyCode::Char('p') if dialog.source().has_profile() => dialog.editing_profile = true,
            KeyCode::Char('x') if self.web_summary.grant.is_some() => {
                self.web_summary.grant = None;
                self.web_summary.cancel();
                self.web_summary.dialog = None;
                self.status = "Web-cookie permission revoked for this session.".into();
                self.ci.revision += 1;
            }
            KeyCode::Char('y' | 'Y') => {
                if current.as_ref() != Some(&dialog.target) {
                    dialog.error =
                        Some("The selected run changed. Close and reopen this dialog.".into());
                } else if !dialog.fits {
                    dialog.error =
                        Some("Enlarge the terminal to see the full one-page disclosure.".into());
                } else if dialog.source() == Source::Environment
                    && !self.web_summary.environment_available
                {
                    dialog.error = Some(
                        "Environment value not supplied; choose a browser or relaunch with it."
                            .into(),
                    );
                } else {
                    let grant = Grant {
                        repo: self.repo.to_string(),
                        account: dialog.target.account.clone(),
                        source: dialog.source(),
                        profile: dialog.profile.clone(),
                        mode: if key.code == KeyCode::Char('Y') {
                            ReadMode::Prefetch
                        } else {
                            ReadMode::OnDemand
                        },
                    };
                    let target = dialog.target.clone();
                    self.web_summary.authorize(grant.clone());
                    self.web_summary
                        .begin(target, grant.source, grant.profile.clone());
                    self.web_summary.dialog = None;
                    self.status = "Reading web summaries… Ctrl+g cancels.".into();
                    self.ci.revision += 1;
                }
            }
            _ => {}
        }
    }
}
