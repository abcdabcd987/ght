//! A bounded latest-value slot for read-only log acquisition, never diagnostics.
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Locating,
    Connecting,
    Downloading,
    Decoding,
    Indexing,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub received: u64,
    pub total: Option<u64>,
}
pub type Shared = Arc<Mutex<Progress>>;
impl Progress {
    pub fn compact(self) -> String {
        if self.phase != Phase::Downloading {
            return match self.phase {
                Phase::Locating => "Locating…",
                Phase::Connecting => "Connecting…",
                Phase::Decoding => "Preparing…",
                Phase::Indexing => "Indexing…",
                Phase::Downloading => unreachable!(),
            }
            .into();
        }
        let n = self.total.unwrap_or(self.received).max(self.received);
        let (unit, scale) = if n >= 1024 * 1024 {
            ("MiB", 1048576.)
        } else if n >= 1024 {
            ("KiB", 1024.)
        } else {
            ("B", 1.)
        };
        match self.total.filter(|n| *n >= self.received) {
            Some(total) => format!(
                "↓ {:.1}/{:.1} {unit}",
                self.received as f64 / scale,
                total as f64 / scale
            ),
            None => format!("↓ {:.1} {unit} received", self.received as f64 / scale),
        }
    }
    pub fn phase(phase: Phase) -> Self {
        Self {
            phase,
            ..Self::default()
        }
    }
    pub fn label(self) -> String {
        let size = |n: u64| {
            if n >= 1024 * 1024 {
                format!("{:.1} MiB", n as f64 / (1024. * 1024.))
            } else if n >= 1024 {
                format!("{:.1} KiB", n as f64 / 1024.)
            } else {
                format!("{n} B")
            }
        };
        match self.phase {
            Phase::Locating => "Locating log output…".into(),
            Phase::Connecting => "Connecting to log source…".into(),
            Phase::Decoding => "Preparing downloaded log…".into(),
            Phase::Indexing => "Finding step boundaries…".into(),
            Phase::Downloading => match self.total.filter(|n| *n >= self.received) {
                Some(total) => format!(
                    "Downloading logs: {} / {}{}",
                    size(self.received),
                    size(total),
                    if total > 0 && self.received < total {
                        format!(" ({}%)", self.received.saturating_mul(100) / total)
                    } else {
                        String::new()
                    }
                ),
                None => format!("Downloading logs: {} received", size(self.received)),
            },
        }
    }
}
