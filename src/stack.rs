//! Native GitHub stack membership, not inferred branch ancestry.
use crate::domain::{PrState, Repo};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub repo: Repo,
    pub pr: u64,
    pub generation: u64,
}
#[derive(Clone, Debug)]
pub struct Member {
    pub number: u64,
    pub title: String,
    pub branch: String,
    pub state: PrState,
}
#[derive(Clone, Debug)]
pub struct Stack {
    pub number: u64,
    pub base: String,
    /// Authoritative bottom-to-top order; PR numbers need not be monotonic.
    pub members: Vec<Member>,
}
#[derive(Default)]
pub struct State {
    pub owner: Option<Owner>,
    pub data: Option<Stack>,
    pub error: Option<String>,
    pub loading: bool,
    pub loaded: bool,
    pub serial: u64,
    pub popup: bool,
    pub selected: usize,
    pub offset: usize,
}
impl State {
    pub fn receive(&mut self, owner: &Owner, serial: u64, result: Result<Option<Stack>, String>) {
        if self.owner.as_ref() != Some(owner) || self.serial != serial {
            return;
        }
        self.loading = false;
        self.loaded = true;
        match result {
            Ok(data) => {
                let selected = self
                    .data
                    .as_ref()
                    .and_then(|s| s.members.get(self.selected))
                    .map(|m| m.number);
                self.selected = data
                    .as_ref()
                    .and_then(|s| {
                        s.members
                            .iter()
                            .position(|p| Some(p.number) == selected)
                            .or_else(|| s.members.iter().position(|p| p.number == owner.pr))
                    })
                    .unwrap_or(0);
                self.data = data;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(error);
            }
        }
    }
    pub fn label(&self, current: u64) -> String {
        if let Some(stack) = &self.data {
            let position = stack
                .members
                .iter()
                .position(|p| p.number == current)
                .map_or(0, |i| i + 1);
            format!("Stack {position}/{}", stack.members.len())
        } else if self.error.is_some() {
            "Stack unavailable".into()
        } else if self.loaded {
            "No stack".into()
        } else {
            "Stack loading…".into()
        }
    }
}

pub fn demo(pr: u64) -> Option<Stack> {
    (35..=46).contains(&pr).then(|| Stack {
        number: 47,
        base: "main".into(),
        members: (35..=46)
            .map(|number| Member {
                number,
                title: if number == 42 {
                    "Expire cached entries before returning them".into()
                } else {
                    format!("Cache layer {number}: independent stack change")
                },
                branch: format!("cache/layer-{number}"),
                state: match number {
                    35..=39 => PrState::Merged,
                    40 => PrState::Closed,
                    44..=46 => PrState::Draft,
                    _ => PrState::Open,
                },
            })
            .collect(),
    })
}
