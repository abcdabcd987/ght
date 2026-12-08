//! Process-private reading cache. Expansion is user intent, not a cache slot.
//! One owned task performs all snapshot IO/composition away from the UI thread.
use super::{output::Snapshot, *};
use std::{
    io::{BufReader, BufWriter, Read as IoRead, Seek, SeekFrom, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
};

const RESIDENT_BYTES: usize = 64 * 1024 * 1024;
// Accounted working space, not a process RSS guarantee. Reserve room for a
// bounded foreground response before launching its request.
const WORKING_HEADROOM: usize = 256 * 1024 * 1024;
const OUTPUT_RESERVATION: usize = 128 * 1024 * 1024;
const DISK_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug)]
struct Spool {
    file: std::fs::File,
    size: u64,
    used: Arc<AtomicU64>,
}
impl Drop for Spool {
    fn drop(&mut self) {
        self.used.fetch_sub(self.size, Ordering::Relaxed);
    }
}
#[derive(Debug)]
pub struct ColdOutput {
    id: u64,
    token: [u8; 32],
    source: OutputSource,
    cost: usize,
    file: Option<Arc<Spool>>,
    pub restoring: bool,
    pub error: Option<String>,
    pub(crate) fold: Option<bool>,
    resume: Option<(GroupId, isize)>,
}
impl ColdOutput {
    pub(crate) fn forget_resume(&mut self) {
        self.resume = None;
    }
}
enum Completion {
    Spilled(Arc<Spool>),
    Restored(OutputBuffer),
    Failed(String, Option<OutputBuffer>),
}
struct Task {
    id: u64,
    cancel: Arc<AtomicBool>,
    charge: usize,
    anchor: Option<(u64, (GroupId, isize))>,
    handle: JoinHandle<Completion>,
}
pub struct Residency {
    active: Option<Task>,
    used: Arc<AtomicU64>,
    next_id: u64,
    interest: Option<(Option<JobKey>, u64)>,
    demand: Option<(u64, Option<(GroupId, isize)>)>,
    pub(crate) budget: usize,
    working_limit: usize,
    blocked: bool,
}
impl Default for Residency {
    fn default() -> Self {
        Self {
            active: None,
            used: Arc::default(),
            next_id: 0,
            interest: None,
            demand: None,
            budget: RESIDENT_BYTES,
            working_limit: RESIDENT_BYTES + WORKING_HEADROOM,
            blocked: false,
        }
    }
}
impl Drop for Residency {
    fn drop(&mut self) {
        if let Some(task) = self.active.take() {
            task.cancel.store(true, Ordering::Relaxed);
            if task.handle.is_finished() {
                let _ = task.handle.join();
            }
            // A retired task owns only anonymous files/data. It checks between
            // bounded IO chunks and cannot touch App. Never wait on disk in UI.
        }
    }
}
struct Limited<W> {
    out: W,
    remaining: u64,
    written: u64,
    cancel: Arc<AtomicBool>,
}
impl<W: Write> Write for Limited<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        if bytes.len() as u64 > self.remaining {
            return Err(std::io::Error::other(
                "Local reading-cache disk budget reached",
            ));
        }
        let n = self.out.write(bytes)?;
        self.remaining -= n as u64;
        self.written += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}
fn spill(
    snapshot: &Snapshot,
    used: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
) -> anyhow::Result<Arc<Spool>> {
    let file = tempfile::tempfile()?;
    let mut writer = Limited {
        out: BufWriter::new(file.try_clone()?),
        remaining: DISK_BYTES.saturating_sub(used.load(Ordering::Relaxed)),
        written: 0,
        cancel,
    };
    serde_json::to_writer(&mut writer, snapshot)?;
    writer.flush()?;
    used.fetch_add(writer.written, Ordering::Relaxed);
    Ok(Arc::new(Spool {
        file,
        size: writer.written,
        used,
    }))
}
struct CheckedRead {
    file: std::fs::File,
    cancel: Arc<AtomicBool>,
}
impl IoRead for CheckedRead {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let length = bytes.len().min(65536);
        self.file.read(&mut bytes[..length])
    }
}
fn views(state: &State) -> impl Iterator<Item = &View> {
    state
        .view
        .iter()
        .chain(state.parked.iter())
        .chain(state.readings.values())
}
fn views_mut(state: &mut State) -> impl Iterator<Item = &mut View> {
    state
        .view
        .iter_mut()
        .chain(state.parked.iter_mut())
        .chain(state.readings.values_mut())
}
impl State {
    pub fn residency_active(&self) -> bool {
        self.residency.active.is_some()
    }
    pub fn maintain_reading_cache(&mut self) {
        let mut cache = std::mem::take(&mut self.residency);
        cache.drive(self);
        self.residency = cache;
    }
    pub fn resident_reading_bytes(&self) -> usize {
        views(self)
            .flat_map(|v| v.output_pages.values())
            .map(OutputBuffer::resident_bytes)
            .sum()
    }
    fn pending_reading_reservation(&self) -> usize {
        if self
            .pending
            .as_ref()
            .is_some_and(|r| matches!(r.read, Read::Output(_)))
        {
            OUTPUT_RESERVATION
        } else {
            0
        }
    }
    pub fn reading_working_bytes(&self) -> usize {
        self.resident_reading_bytes()
            .saturating_add(self.pending_reading_reservation())
            .saturating_add(self.residency.active.as_ref().map_or(0, |t| t.charge))
    }
    pub fn can_request_output(&self, output: OutputId) -> bool {
        if self.residency.blocked {
            return false;
        }
        let charge = self.reading_working_bytes();
        if charge.saturating_add(OUTPUT_RESERVATION) > self.residency.working_limit {
            return false;
        }
        if charge <= self.residency.budget {
            return true;
        }
        if self.residency.active.is_some() {
            return false;
        }
        // Only the explicit/current reading owner may use working headroom.
        // Background reads wait; they never turn pressure into a step error.
        self.view.as_ref().is_some_and(|v| {
            v.requested_reveal == Some(output)
                || v.selected_group.is_some_and(|g| output.owns(g))
                || v.follow_output == Some(output)
        })
    }
    pub fn reading_cache_retry_available(&self) -> bool {
        self.residency.blocked
            || self.view.as_ref().is_some_and(|v| {
                !v.tree_focus
                    && v.output_cold.iter().any(|(o, c)| {
                        c.error.is_some() && v.selected_group.is_some_and(|g| o.owns(g))
                    })
            })
    }
    /// Retry local pressure handling. A corrupt/unreadable selected snapshot
    /// requires an explicit source restart, never a silent network re-fetch.
    pub fn retry_reading_cache(&mut self) -> bool {
        let blocked = std::mem::replace(&mut self.residency.blocked, false);
        let Some(view) = &mut self.view else {
            return blocked;
        };
        let failed = view
            .output_cold
            .iter()
            .find(|(o, c)| {
                !view.tree_focus
                    && c.error.is_some()
                    && view.selected_group.is_some_and(|g| o.owns(g))
            })
            .map(|(o, _)| *o);
        if let Some(output) = failed {
            let error = view.output_cold.remove(&output).unwrap().error.unwrap();
            view.output_errors.insert(output, error);
            view.output_failed.insert(output, 0);
            view.output_notice =
                Some("Local snapshot unavailable; reloading this step from its source.".into());
            return false; // Existing exact-output retry now owns this read.
        }
        if blocked {
            view.output_notice = None;
        }
        blocked
    }
}
impl Residency {
    fn receive(&mut self, state: &mut State) {
        if !self.active.as_ref().is_some_and(|t| t.handle.is_finished()) {
            return;
        }
        let task = self.active.take().unwrap();
        let result = task
            .handle
            .join()
            .unwrap_or_else(|_| Completion::Failed("Local reading-cache task failed".into(), None));
        let Some((view, output)) = views_mut(state).find_map(|v| {
            v.output_cold
                .iter()
                .find(|(_, c)| c.id == task.id)
                .map(|(o, _)| *o)
                .map(|o| (v, o))
        }) else {
            return;
        }; // Its view/context/token was retired while IO ran.
        let cold = view.output_cold.get_mut(&output).unwrap();
        match result {
            Completion::Spilled(file) => cold.file = Some(file),
            Completion::Restored(mut buffer) => {
                // The private file is data, not authority to change a selection.
                if buffer.first().output == output
                    && buffer.first().token == cold.token
                    && buffer.first().source == cold.source
                {
                    if view.requested_reveal != Some(output) {
                        buffer.seek = None;
                    }
                    if let Some(open) = cold.fold {
                        let (log, ids) = &buffer.composed;
                        for group in &log.groups {
                            view.groups.insert(output.line(ids[group.start]), open);
                        }
                    }
                    view.output_cold.remove(&output);
                    view.output_pages.insert(output, buffer);
                    if view.follow && view.follow_output == Some(output) {
                        view.open_tail(output);
                    }
                    if let Some((epoch, anchor)) = task.anchor
                        && epoch == view.reading_epoch
                        && view
                            .groups
                            .get(&output.group())
                            .copied()
                            .unwrap_or(view.groups_default_open)
                    {
                        view.restore_anchor = Some((epoch, anchor));
                    }
                } else {
                    cold.restoring = false;
                    cold.error = Some("Local reading snapshot identity changed".into());
                }
            }
            Completion::Failed(error, original) => {
                if let Some(buffer) = original {
                    view.output_cold.remove(&output);
                    view.output_pages.insert(output, buffer);
                    view.output_notice = Some(format!("Local reading cache unavailable: {error}"));
                    self.blocked = true; // Do not spin on a full/unwritable disk.
                } else {
                    cold.restoring = false;
                    cold.error = Some(error);
                }
            }
        }
        state.revision += 1;
    }
    fn drive(&mut self, state: &mut State) {
        self.receive(state);
        let current = state.view.as_ref().map(|v| (v.job, v.reading_epoch));
        let reentry = self.interest.map(|(job, _)| job) != current.map(|(job, _)| job);
        if self.interest != current {
            // Invalidate old intent immediately. Waiting for painted geometry
            // must not re-authorize its bookmark under a newer input epoch.
            self.demand = None;
        }
        let geometry_ready = state
            .view
            .as_ref()
            .is_none_or(|v| v.cache_demand.is_some() || v.geometry_revision == state.revision);
        if self.interest != current && geometry_ready {
            self.interest = current;
            self.demand = state.view.as_ref().and_then(|v| {
                let open = |o: OutputId| {
                    v.groups
                        .get(&o.group())
                        .copied()
                        .unwrap_or(v.groups_default_open)
                };
                v.cache_demand
                    .filter(|o| open(*o))
                    .and_then(|o| v.output_cold.get(&o))
                    .or_else(|| {
                        reentry
                            .then(|| {
                                v.output_cold
                                    .iter()
                                    .find(|(o, c)| {
                                        open(**o) && c.error.is_none() && c.resume.is_some()
                                    })
                                    .map(|(_, c)| c)
                            })
                            .flatten()
                    })
                    .or_else(|| {
                        v.output_cold
                            .iter()
                            .filter(|(o, c)| open(**o) && c.error.is_none())
                            .filter_map(|(o, c)| {
                                v.output_ranges
                                    .get(o)
                                    .filter(|(a, b)| {
                                        *a < v.scroll.top + v.scroll.height && *b >= v.scroll.top
                                    })
                                    .map(|(a, _)| (a.abs_diff(v.scroll.top), c))
                            })
                            .min_by_key(|(distance, _)| *distance)
                            .map(|(_, c)| c)
                    })
                    .map(|c| (c.id, if reentry { c.resume } else { None }))
            });
        }
        if self.active.is_some() {
            return;
        }
        let restore = self.demand.and_then(|(id, anchor)| {
            state.view.as_ref().and_then(|v| {
                v.output_cold
                    .iter()
                    .find(|(o, c)| {
                        c.id == id
                            && c.error.is_none()
                            && v.groups
                                .get(&o.group())
                                .copied()
                                .unwrap_or(v.groups_default_open)
                    })
                    .and_then(|(o, c)| c.file.clone().map(|file| (*o, id, c.cost, file, anchor)))
            })
        });
        let target = self
            .budget
            .saturating_sub(restore.as_ref().map_or(0, |(_, _, cost, _, _)| *cost));
        if state.resident_reading_bytes() > target && !self.blocked {
            let charge = state
                .resident_reading_bytes()
                .saturating_add(state.pending_reading_reservation());
            let limit = self.working_limit;
            let pending = state.pending.as_ref().and_then(|r| {
                if let Read::Output(p) = r.read {
                    Some(p)
                } else {
                    None
                }
            });
            let current_job = state.view.as_ref().and_then(|v| v.job);
            let has_view = state.view.is_some();
            // Saved jobs first, then offscreen bodies. A protected reading
            // neighborhood may exceed the target by the bounded active buffers;
            // never replace the reader's painted top just to admit prefetch.
            let victim = views(state)
                .enumerate()
                .flat_map(|(index, v)| {
                    v.output_pages.iter().filter_map(move |(o, b)| {
                        // Moving the buffer removes C from Views and charges
                        // 2C to the task. Reserve that scratch before launch.
                        if charge.saturating_add(b.resident_bytes()) > limit {
                            return None;
                        }
                        if pending.is_some_and(|p| Some(p.job) == v.job && p.output == *o) {
                            return None;
                        }
                        let current = index == 0 && current_job == v.job && has_view;
                        let at_top = v
                            .output_ranges
                            .get(o)
                            .is_some_and(|(a, z)| *a <= v.scroll.top && *z >= v.scroll.top);
                        let selected = v.selected_group.is_some_and(|g| o.owns(g));
                        let restoring_top = v
                            .restore_anchor
                            .is_some_and(|(epoch, (g, _))| epoch == v.reading_epoch && o.owns(g));
                        if current && (at_top || selected || restoring_top) {
                            return None;
                        }
                        let visible = current
                            && v.output_ranges.get(o).is_some_and(|(a, z)| {
                                *a < v.scroll.top + v.scroll.height && *z >= v.scroll.top
                            });
                        Some((
                            (current, visible, std::cmp::Reverse(b.resident_bytes())),
                            index,
                            *o,
                        ))
                    })
                })
                .min_by_key(|(priority, _, _)| *priority);
            if let Some((_, index, output)) = victim {
                let view = views_mut(state).nth(index).unwrap();
                let mut buffer = view.output_pages.remove(&output).unwrap();
                let charge = buffer.resident_bytes();
                self.next_id += 1;
                let id = self.next_id;
                view.output_cold.insert(
                    output,
                    ColdOutput {
                        id,
                        token: buffer.first().token,
                        source: buffer.first().source.clone(),
                        cost: buffer.resident_bytes(),
                        file: None,
                        restoring: false,
                        error: None,
                        fold: None,
                        resume: view.top_landmark.filter(|(g, _)| output.owns(*g)),
                    },
                );
                let used = self.used.clone();
                let cancel = Arc::new(AtomicBool::new(false));
                let cancelled = cancel.clone();
                let handle = thread::spawn(move || {
                    let snapshot = buffer.snapshot();
                    drop(buffer);
                    match spill(&snapshot, used, cancelled.clone()) {
                        Ok(file) => Completion::Spilled(file),
                        Err(_) if cancelled.load(Ordering::Relaxed) => {
                            Completion::Failed("cancelled".into(), None)
                        }
                        Err(error) => {
                            Completion::Failed(error.to_string(), snapshot.restore().ok())
                        }
                    }
                });
                self.active = Some(Task {
                    id,
                    cancel,
                    charge: charge.saturating_mul(2),
                    anchor: None,
                    handle,
                });
                state.revision += 1;
                return;
            }
        }
        if let Some((output, id, charge, file, anchor)) = restore {
            if state
                .resident_reading_bytes()
                .saturating_add(state.pending_reading_reservation())
                .saturating_add(charge.saturating_mul(2))
                > self.working_limit
            {
                // Valid files remain usable after an unrelated spill failure,
                // but repeated requests cannot materialize an unbounded cache.
                return;
            }
            let epoch = state.view.as_ref().unwrap().reading_epoch;
            let cold = state
                .view
                .as_mut()
                .unwrap()
                .output_cold
                .get_mut(&output)
                .unwrap();
            cold.restoring = true;
            let cancel = Arc::new(AtomicBool::new(false));
            let cancelled = cancel.clone();
            let handle = thread::spawn(move || {
                let result = (|| -> anyhow::Result<OutputBuffer> {
                    let mut input = file.file.try_clone()?;
                    input.seek(SeekFrom::Start(0))?;
                    let snapshot: Snapshot =
                        serde_json::from_reader(BufReader::new(CheckedRead {
                            file: input,
                            cancel: cancelled.clone(),
                        }))?;
                    anyhow::ensure!(!cancelled.load(Ordering::Relaxed), "cancelled");
                    snapshot.restore()
                })();
                match result {
                    Ok(buffer) => Completion::Restored(buffer),
                    Err(e) => {
                        Completion::Failed(format!("Local reading cache unavailable: {e}"), None)
                    }
                }
            });
            self.active = Some(Task {
                id,
                cancel,
                charge: charge.saturating_mul(2),
                anchor: anchor.map(|a| (epoch, a)),
                handle,
            });
            self.demand = None;
            state.revision += 1;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/ci_residency.rs"]
mod tests;
