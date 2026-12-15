use super::*;
use crate::navigation::{Destination, Dialog, Opened};

impl App {
    pub(crate) fn navigation_key(&mut self, key: KeyEvent) -> Result<Option<Effect>> {
        if key.kind == crossterm::event::KeyEventKind::Release {
            return Ok(None);
        }
        if self.stack.popup {
            match key.code {
                KeyCode::Esc => self.stack.popup = false,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.stack.selected = self.stack.selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.stack.selected = (self.stack.selected + 1).min(
                        self.stack
                            .data
                            .as_ref()
                            .map_or(0, |s| s.members.len().saturating_sub(1)),
                    )
                }
                KeyCode::Home => self.stack.selected = 0,
                KeyCode::End => {
                    self.stack.selected = self
                        .stack
                        .data
                        .as_ref()
                        .map_or(0, |s| s.members.len().saturating_sub(1))
                }
                KeyCode::Enter
                    if key.modifiers.is_empty()
                        && key.kind == crossterm::event::KeyEventKind::Press =>
                {
                    if let Some(number) = self
                        .stack
                        .data
                        .as_ref()
                        .and_then(|s| s.members.get(self.stack.selected))
                        .map(|m| m.number)
                    {
                        return self.open_target(Target {
                            repo: self.repo.clone(),
                            pr: Some(number),
                            actions: None,
                        });
                    }
                }
                KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => {
                    self.stack.serial = self.stack.serial.wrapping_add(1);
                    self.stack.loaded = false;
                    self.stack.loading = false;
                    self.stack.error = None;
                }
                _ => {}
            }
            return Ok(None);
        }
        if self.navigation.dialog.is_some() {
            if key.code == KeyCode::Esc {
                if self.navigation.pending.take().is_some() {
                    self.generation += 1;
                    self.busy = false;
                    self.status = "Navigation cancelled; current destination retained".into();
                }
                self.navigation.dialog = None;
                self.navigation.returning = false;
            } else if self.navigation.pending.is_none() {
                if key.code == KeyCode::Enter
                    && key.modifiers.is_empty()
                    && key.kind == crossterm::event::KeyEventKind::Press
                {
                    let text = self
                        .navigation
                        .dialog
                        .as_ref()
                        .unwrap()
                        .text
                        .lines()
                        .join("");
                    match Destination::parse(&text, &self.repo) {
                        Ok(Destination::Internal(_))
                            if text.contains("://") && !self.navigation.url_transport =>
                        {
                            self.navigation.dialog.as_mut().unwrap().error =
                                Some("GitHub.com URLs cannot be redirected to this GH_HOST".into());
                        }
                        Ok(Destination::Internal(target)) => return self.open_target(target),
                        Ok(Destination::Browser(url)) => {
                            self.navigation.dialog = None;
                            if self.demo {
                                self.status = "Demo: external browser launch disabled".into();
                            } else {
                                self.navigation.browser = Some(url);
                            }
                        }
                        Err(e) => {
                            self.navigation.dialog.as_mut().unwrap().error = Some(e.to_string())
                        }
                    }
                } else if !matches!(key.code, KeyCode::Enter | KeyCode::Tab | KeyCode::BackTab) {
                    let dialog = self.navigation.dialog.as_mut().unwrap();
                    let previous = dialog.text.clone();
                    dialog.text.input(key);
                    if dialog.text.lines().len() != 1
                        || dialog.text.lines()[0].len() > crate::navigation::ADDRESS_LIMIT
                    {
                        dialog.text = previous;
                        dialog.error = Some("Address must be one line, at most 8 KiB".into());
                    } else {
                        dialog.error = None;
                    }
                }
            }
            return Ok(None);
        }
        Ok(None)
    }
    pub fn open_target(&mut self, target: Target) -> Result<Option<Effect>> {
        ensure!(
            crate::navigation::available(self),
            "Finish/save the current editor or dialog before navigating"
        );
        ensure!(
            self.navigation.pending.is_none(),
            "A destination is already opening"
        );
        if self.demo {
            ensure!(
                target.repo.owner() == "example" && matches!(target.repo.name(), "demo" | "other"),
                "Offline demo supports example/demo and example/other only"
            );
        }
        self.selection.clear();
        self.stack.popup = false;
        if self.navigation.dialog.is_none() {
            self.navigation.dialog = Some(Dialog::default());
        }
        self.navigation.pending = Some(target.clone());
        self.navigation.dialog.as_mut().unwrap().error = None;
        Ok(Some(Effect::Navigate(target)))
    }
    pub(crate) fn navigation_paste(&mut self, text: &str) {
        let Some(dialog) = &mut self.navigation.dialog else {
            return;
        };
        if self.navigation.pending.is_some() {
            return;
        }
        if text.len() + dialog.text.lines().iter().map(String::len).sum::<usize>()
            > crate::navigation::ADDRESS_LIMIT
            || text.trim().chars().any(char::is_control)
        {
            dialog.error = Some("Address must be one line, at most 8 KiB".into());
        } else {
            dialog.text.insert_str(text.trim());
            dialog.error = None;
        }
    }
    pub(crate) fn interrupt_pr_read(&mut self) {
        if let Some(pr) = &mut self.pr
            && (self.diff_pending || pr.discussion_state == DiscussionState::Loading)
        {
            pr.discussion_state = DiscussionState::Partial;
            let message = "PR read interrupted by navigation; retained content is incomplete. Ctrl+r retries.";
            if !pr.warnings.iter().any(|w| w == message) {
                pr.warnings.push(message.into());
            }
            // Keep diff_pending: an unvalidated header must not grant write authority.
            self.rebuild_sidebar();
            self.rebuild_rows();
        }
    }
    fn current_destination(&self) -> Target {
        let actions = self.ci.view.as_ref().and_then(|view| {
            view.run.map(|run| ActionsTarget {
                run: run.id,
                attempt: Some(run.attempt),
                job: view.job.map(|job| job.id),
                pr_hint: None,
            })
        });
        Target {
            repo: self.repo.clone(),
            pr: if actions.is_none() && self.page == Page::Review {
                self.pr.as_ref().map(|pr| pr.summary.number)
            } else {
                None
            },
            actions,
        }
    }
    pub(crate) fn install_destination(&mut self, target: Target, opened: Opened) -> Result<()> {
        ensure!(
            self.navigation.pending.as_ref() == Some(&target),
            "Destination no longer requested"
        );
        ensure!(
            self.editor.is_none()
                && !self.conversation.active()
                && !self.unsaved
                && !self.conversation.unsaved
                && self.review_dialog.is_none(),
            "Unsaved work prevents navigation"
        );
        let store = DraftStore::new(self.store.root().to_path_buf())?;
        let mut next = App::new(target.repo.clone(), self.account.clone(), self.demo, store);
        next.pictures = self.pictures.for_navigation();
        next.generation = self.generation;
        next.projection_generation = self.projection_generation.wrapping_add(1);
        next.prefs = self.prefs.clone();
        next.theme_index = self.theme_index;
        next.web_summary = self
            .web_summary
            .take_for_navigation(&self.repo, &target.repo);
        let previous = self.current_destination();
        next.navigation = std::mem::take(&mut self.navigation);
        if next.navigation.returning {
            next.navigation.history.pop();
        } else if previous != target {
            next.navigation.history.push(previous);
            if next.navigation.history.len() > 20 {
                next.navigation.history.remove(0);
            }
        }
        next.navigation.current = Some(target.clone());
        next.navigation.pending = None;
        next.navigation.dialog = None;
        next.navigation.returning = false;
        next.navigation.epoch = next.navigation.epoch.wrapping_add(1);
        next.local.enabled = next.navigation.local_git_enabled && target.actions.is_none();
        *self = next;
        match opened {
            Opened::Pr(pr) => {
                self.retry_load = Some(pr.summary.number);
                let response = if self.demo {
                    Response::Loaded(*pr)
                } else {
                    Response::Header(*pr)
                };
                self.receive(self.generation, Ok(response));
            }
            Opened::List(prs) => self.receive(self.generation, Ok(Response::List(prs))),
            Opened::Actions(run, job) => self.open_ci_entry(*run, job),
        }
        Ok(())
    }
}
