//! Independent reply drafts and mutation journal. No staged-review state.
use crate::{domain::Repo, drafts::DraftStore};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Target {
    Pr,
    Inline { root_id: u64 },
}
impl Target {
    fn validate(&self) -> Result<()> {
        if let Self::Inline { root_id } = self {
            ensure!(*root_id > 0, "invalid root comment");
        }
        Ok(())
    }
    pub fn label(&self) -> String {
        match self {
            Self::Pr => "New PR conversation comment (not a nested reply)".into(),
            Self::Inline { root_id } => format!("Reply to inline thread · root comment #{root_id}"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplyDraft {
    pub id: u64,
    pub target: Target,
    pub body: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Action {
    Reply(ReplyDraft),
    Resolve { thread_id: String },
    Unresolve { thread_id: String },
}
impl Action {
    pub fn label(&self) -> String {
        match self {
            Self::Reply(draft) => draft.target.label(),
            Self::Resolve { thread_id } => format!("Resolve review thread {thread_id}"),
            Self::Unresolve { thread_id } => format!("Unresolve review thread {thread_id}"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub id: u64,
    pub repo: String,
    pub number: u64,
    pub account: String,
    pub action: Action,
}
impl Operation {
    fn validate_receipt(&self, receipt: &Receipt) -> Result<()> {
        ensure!(
            match (&self.action, receipt) {
                (Action::Reply(_), Receipt::Comment { id, url }) =>
                    *id > 0
                        && url::Url::parse(url).is_ok_and(|u| u.scheme() == "https"
                            && u.host_str().is_some()
                            && u.username().is_empty()
                            && u.password().is_none()),
                (
                    Action::Resolve { thread_id },
                    Receipt::Resolved {
                        thread_id: actual, ..
                    },
                )
                | (
                    Action::Unresolve { thread_id },
                    Receipt::Unresolved {
                        thread_id: actual, ..
                    },
                ) => thread_id == actual,
                _ => false,
            },
            "receipt target/type mismatch"
        );
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.id > 0 && self.number > 0 && !self.account.is_empty(),
            "invalid operation identity"
        );
        let _: Repo = self.repo.parse()?;
        match &self.action {
            Action::Reply(draft) => {
                ensure!(
                    draft.id > 0 && !draft.body.trim().is_empty() && draft.body.len() <= 64 * 1024,
                    "reply must contain 1–65536 bytes"
                );
                draft.target.validate()?;
                ensure!(
                    draft.id < self.id,
                    "reply/operation identity ordering invalid"
                );
            }
            Action::Resolve { thread_id } | Action::Unresolve { thread_id } => ensure!(
                !thread_id.is_empty() && thread_id.len() <= 256,
                "invalid thread ID"
            ),
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Receipt {
    Comment {
        id: u64,
        url: String,
    },
    Resolved {
        thread_id: String,
        #[serde(default)]
        can_resolve: Option<bool>,
        #[serde(default)]
        can_unresolve: Option<bool>,
    },
    Unresolved {
        thread_id: String,
        #[serde(default)]
        can_resolve: Option<bool>,
        #[serde(default)]
        can_unresolve: Option<bool>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Journal {
    Idle,
    Uncertain(Operation),
    Confirmed {
        operation: Operation,
        receipt: Receipt,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    version: u32,
    pub repo: String,
    pub number: u64,
    pub account: String,
    next_id: u64,
    pub drafts: Vec<ReplyDraft>,
    pub journal: Journal,
}
impl Book {
    pub fn load(store: &DraftStore, repo: &Repo, number: u64, account: &str) -> Result<Self> {
        let book = store.load_document(Self::path(store, repo, number), |book: &Self| {
            ensure!(
                book.version == 1
                    && book.repo == repo.to_string()
                    && book.number == number
                    && book.account == account,
                "conversation file version/identity mismatch; preserved"
            );
            let mut ids = std::collections::BTreeSet::new();
            let mut targets = std::collections::BTreeSet::new();
            ensure!(
                book.next_id > 0 && book.drafts.len() <= 1000,
                "invalid conversation draft bounds"
            );
            for draft in &book.drafts {
                draft.target.validate()?;
                ensure!(
                    draft.id > 0
                        && draft.id < book.next_id
                        && ids.insert(draft.id)
                        && targets.insert(draft.target.clone()),
                    "invalid draft identity"
                );
            }
            if let Journal::Confirmed { operation, receipt } = &book.journal {
                operation.validate_receipt(receipt)?;
            }
            if let Journal::Uncertain(Operation {
                action: Action::Reply(draft),
                ..
            }) = &book.journal
            {
                ensure!(
                    book.drafts.contains(draft),
                    "uncertain reply composition missing/changed"
                );
            }
            if let Journal::Uncertain(op) | Journal::Confirmed { operation: op, .. } = &book.journal
            {
                op.validate()?;
                ensure!(
                    op.repo == book.repo
                        && op.number == number
                        && op.account == account
                        && op.id < book.next_id,
                    "journal identity mismatch"
                );
            }
            Ok(())
        })?;
        Ok(book.unwrap_or_else(|| Self {
            version: 1,
            repo: repo.to_string(),
            number,
            account: account.into(),
            next_id: 1,
            drafts: Vec::new(),
            journal: Journal::Idle,
        }))
    }
    pub fn path(store: &DraftStore, repo: &Repo, number: u64) -> std::path::PathBuf {
        store.path(repo, number).with_extension("conversation.json")
    }
    pub fn save(&self, store: &DraftStore) -> Result<()> {
        store.save_document(Self::path(store, &self.repo.parse()?, self.number), self)
    }
    pub fn uncertain(&self) -> bool {
        matches!(self.journal, Journal::Uncertain(_))
    }
    pub fn editable(&self) -> Result<()> {
        ensure!(
            !self.uncertain(),
            "Previous conversation action uncertain; inspect GitHub before archival. No automatic retry."
        );
        Ok(())
    }
    pub fn open(&mut self, target: Target) -> Result<u64> {
        self.editable()?;
        target.validate()?;
        if let Some(draft) = self.drafts.iter().find(|d| d.target == target) {
            return Ok(draft.id);
        }
        ensure!(self.drafts.len() < 1000, "reply draft limit reached");
        let id = self.next_id;
        self.next_id = id.checked_add(1).context("draft ID exhausted")?;
        self.drafts.push(ReplyDraft {
            id,
            target,
            body: String::new(),
        });
        Ok(id)
    }
    pub fn prepare(&self, action: Action) -> Result<Operation> {
        self.editable()?;
        let op = Operation {
            id: self.next_id,
            repo: self.repo.clone(),
            number: self.number,
            account: self.account.clone(),
            action,
        };
        op.validate()?;
        if let Action::Reply(draft) = &op.action {
            ensure!(self.drafts.contains(draft), "reply changed since preview");
        }
        Ok(op)
    }
    pub fn intent(&mut self, op: &Operation) -> Result<()> {
        ensure!(
            self.prepare(op.action.clone())? == *op,
            "stale conversation preview"
        );
        self.next_id = self
            .next_id
            .checked_add(1)
            .context("operation ID exhausted")?;
        self.journal = Journal::Uncertain(op.clone());
        Ok(())
    }
    pub fn confirmed(&mut self, op: &Operation, receipt: Receipt) -> Result<()> {
        ensure!(
            matches!(&self.journal, Journal::Uncertain(saved) if saved == op),
            "receipt does not match saved intent"
        );
        op.validate_receipt(&receipt)?;
        if let Action::Reply(sent) = &op.action {
            self.drafts.retain(|d| d != sent);
        }
        self.journal = Journal::Confirmed {
            operation: op.clone(),
            receipt,
        };
        Ok(())
    }
}
