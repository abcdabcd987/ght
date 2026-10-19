use crate::{
    app::App,
    web_summary::{Consent, Request, Source, Target},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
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
        if self.ci.view.as_ref().is_some_and(|view| view.job.is_some()) {
            self.status = "Select the run's Summary to read runtime job summaries.".into();
            return;
        }
        let Some(target) = self.web_summary_target() else {
            self.status =
                "Select a run and wait for its complete job list before reading web summaries."
                    .into();
            return;
        };
        self.web_summary.dialog = Some(Consent {
            target,
            source_index: usize::from(
                !self.web_summary.environment_available && Source::choices().len() > 1,
            ),
            profile: "Default".into(),
            editing_profile: false,
            scroll: 0,
            error: None,
            read_to_end: false,
        });
        self.projection_generation += 1;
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
                dialog.source_index = dialog.source_index.saturating_sub(1);
                dialog.error = None;
            }
            KeyCode::Right | KeyCode::Tab => {
                dialog.source_index = (dialog.source_index + 1) % Source::choices().len();
                dialog.error = None;
            }
            KeyCode::Char('p') if dialog.source().has_profile() => dialog.editing_profile = true,
            KeyCode::Up | KeyCode::Char('k') => dialog.scroll = dialog.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => dialog.scroll = dialog.scroll.saturating_add(1),
            KeyCode::PageDown => dialog.scroll = dialog.scroll.saturating_add(5),
            KeyCode::PageUp => dialog.scroll = dialog.scroll.saturating_sub(5),
            KeyCode::Home => dialog.scroll = 0,
            KeyCode::End => dialog.scroll = usize::MAX,
            KeyCode::Char('y') => {
                if !dialog.read_to_end {
                    dialog.error = Some("Scroll to the end of the explanation first.".into());
                } else if current.as_ref() != Some(&dialog.target) {
                    dialog.error =
                        Some("The selected run changed. Close and reopen this dialog.".into());
                } else if dialog.source() == Source::Environment
                    && !self.web_summary.environment_available
                {
                    dialog.error = Some(
                        "Environment value not supplied; choose a browser or relaunch with it."
                            .into(),
                    );
                } else {
                    self.web_summary.serial += 1;
                    let request = Request {
                        target: dialog.target.clone(),
                        source: dialog.source(),
                        profile: dialog.profile.clone(),
                        serial: self.web_summary.serial,
                    };
                    self.web_summary.next = Some(request.clone());
                    self.web_summary.pending = Some(request);
                    self.web_summary.error = None;
                    self.web_summary.dialog = None;
                    self.status = "Reading web summaries… Ctrl+g cancels.".into();
                    self.ci.revision += 1;
                }
            }
            _ => {}
        }
    }
}
