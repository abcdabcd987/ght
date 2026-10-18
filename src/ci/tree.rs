use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TreeTarget {
    #[default]
    Summary,
    Run(u64),
    Attempt(RunKey),
    Job(JobKey),
}
impl TreeTarget {
    pub fn parent(self) -> Self {
        match self {
            Self::Summary | Self::Run(_) => Self::Summary,
            Self::Attempt(run) => Self::Run(run.id),
            Self::Job(job) => Self::Attempt(job.run),
        }
    }
}
pub struct TreeRow {
    pub target: Option<TreeTarget>,
    pub owner: TreeTarget,
    pub label: String,
    pub status: Option<Status>,
    pub depth: usize,
    pub open: Option<bool>,
}
impl TreeRow {
    fn item(
        target: TreeTarget,
        label: String,
        status: Option<Status>,
        depth: usize,
        open: Option<bool>,
    ) -> Self {
        Self {
            target: Some(target),
            owner: target,
            label,
            status,
            depth,
            open,
        }
    }
    fn notice(owner: TreeTarget, label: &str, depth: usize) -> Self {
        Self {
            target: None,
            owner,
            label: label.into(),
            status: None,
            depth,
            open: None,
        }
    }
}
#[derive(Default)]
pub struct Tree {
    pub selected: TreeTarget,
    pub open_runs: BTreeSet<u64>,
    pub open_attempts: BTreeSet<RunKey>,
    pub rows: Vec<TreeRow>,
    pub revision: Option<u64>,
    pub reveal: bool,
}
impl State {
    pub fn tree_rows(&self, summary: Option<&Summary>) -> Vec<TreeRow> {
        let mut rows = vec![TreeRow::item(
            TreeTarget::Summary,
            "Current-head summary".into(),
            None,
            0,
            None,
        )];
        let mut runs = summary
            .map(|s| s.runs.iter().collect::<Vec<_>>())
            .unwrap_or_default();
        runs.sort_by_key(|r| (r.status != Status::Failed, std::cmp::Reverse(r.key.id)));
        for run in runs {
            let owner = TreeTarget::Run(run.key.id);
            let open = self.tree.open_runs.contains(&run.key.id);
            rows.push(TreeRow::item(
                owner,
                format!("#{} {} · attempt {}", run.number, run.name, run.key.attempt),
                Some(run.status),
                0,
                Some(open),
            ));
            if !open {
                continue;
            }
            self.tree_jobs(&mut rows, run.key, owner, 1);
            // Keep an adversarial attempt count from expanding the projection
            // without bound. Explicit { / } navigation can still select older
            // attempts, and the selected one remains represented.
            let mut attempts = (run.key.attempt.saturating_sub(20).max(1)..run.key.attempt)
                .collect::<BTreeSet<_>>();
            if let Some(selected) = self
                .view
                .as_ref()
                .and_then(|v| v.run)
                .filter(|k| k.id == run.key.id && k.attempt < run.key.attempt)
            {
                attempts.insert(selected.attempt);
            }
            for attempt in attempts.into_iter().rev() {
                let key = RunKey {
                    id: run.key.id,
                    attempt,
                };
                let owner = TreeTarget::Attempt(key);
                let open = self.tree.open_attempts.contains(&key);
                rows.push(TreeRow::item(
                    owner,
                    format!("Attempt {attempt}"),
                    None,
                    1,
                    Some(open),
                ));
                if open {
                    self.tree_jobs(&mut rows, key, owner, 2);
                }
            }
            if run.key.attempt > 21 {
                rows.push(TreeRow::notice(owner, "Earlier attempts: { / }", 1));
            }
        }
        if summary.is_none_or(|s| !s.loaded) {
            rows.push(TreeRow::notice(TreeTarget::Summary, "Loading runs…", 0));
        } else if summary.is_some_and(|s| s.runs.is_empty() && s.warnings.is_empty()) {
            rows.push(TreeRow::notice(
                TreeTarget::Summary,
                "No runs for this head",
                0,
            ));
        }
        if summary.is_some_and(|s| !s.warnings.is_empty()) {
            rows.push(TreeRow::notice(
                TreeTarget::Summary,
                "Partial run/check listing",
                0,
            ));
        }
        rows
    }
    fn tree_jobs(&self, rows: &mut Vec<TreeRow>, key: RunKey, owner: TreeTarget, depth: usize) {
        let detail = self
            .detail
            .as_ref()
            .filter(|d| d.run.key == key)
            .or_else(|| self.details.get(&key));
        if let Some(detail) = detail {
            let mut jobs = detail.jobs.iter().collect::<Vec<_>>();
            jobs.sort_by_key(|j| (j.status != Status::Failed, j.key.id));
            for job in jobs {
                rows.push(TreeRow::item(
                    TreeTarget::Job(job.key),
                    job.name.clone(),
                    Some(job.status),
                    depth,
                    None,
                ));
            }
            if !detail.warnings.is_empty() {
                rows.push(TreeRow::notice(
                    owner,
                    "Partial jobs · loading or limited",
                    depth,
                ));
            } else if detail.jobs.is_empty() {
                rows.push(TreeRow::notice(owner, "No jobs in this attempt", depth));
            }
        } else {
            rows.push(TreeRow::notice(
                owner,
                if self
                    .error
                    .as_ref()
                    .is_some_and(|(r, _)| *r == Read::Detail(key))
                {
                    "Jobs unavailable · r retry"
                } else {
                    "Loading jobs…"
                },
                depth,
            ));
        }
    }
    pub fn sync_tree(&mut self, rows: Vec<TreeRow>) {
        let Some(view) = &mut self.view else {
            return;
        };
        let top = self
            .tree
            .rows
            .get(view.tree_scroll.top)
            .map(|r| (r.target.unwrap_or(r.owner), r.target.is_none()));
        let visible = self
            .tree
            .rows
            .iter()
            .position(|r| r.target == Some(self.tree.selected))
            .is_some_and(|i| view.tree_scroll.contains(i));
        if !rows.iter().any(|r| r.target == Some(self.tree.selected)) {
            // Collapsing hides descendants; retain content and select its own
            // visible ancestor, never the job now occupying the same row.
            let mut parent = self.tree.selected;
            while parent != TreeTarget::Summary && !rows.iter().any(|r| r.target == Some(parent)) {
                parent = parent.parent();
            }
            self.tree.selected = parent;
        }
        if let Some((mut key, notice)) = top {
            let original = key;
            while key != TreeTarget::Summary && !rows.iter().any(|r| r.target == Some(key)) {
                key = key.parent();
            }
            let i = rows.iter().position(|r| r.target == Some(key)).unwrap_or(0);
            view.tree_scroll.top = i + usize::from(
                notice
                    && key == original
                    && rows
                        .get(i + 1)
                        .is_some_and(|r| r.target.is_none() && r.owner == key),
            );
        }
        if (visible || self.tree.reveal)
            && let Some(i) = rows
                .iter()
                .position(|r| r.target == Some(self.tree.selected))
        {
            view.tree_scroll.reveal(i, rows.len());
        } else {
            view.tree_scroll.resize(view.tree_scroll.height, rows.len());
        }
        self.tree.reveal = false;
        self.tree.rows = rows;
        self.tree.revision = Some(self.revision);
    }
}
