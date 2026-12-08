use super::*;
use std::collections::VecDeque;
use std::sync::Arc;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ContextLine {
    pub id: usize,
    pub text: Arc<str>,
    pub elapsed: Option<i64>,
    pub styles: Arc<[crate::ansi::Run]>,
}

#[cfg(test)]
#[path = "../../tests/unit/ci_output.rs"]
mod tests;

/// A small reading neighborhood, not an accumulating in-memory log.
#[derive(Debug)]
pub struct OutputBuffer {
    pub pages: VecDeque<OutputPage>,
    pub before: Vec<u64>,
    pub prefetched: Option<OutputPage>,
    boundaries: BTreeMap<u64, u64>,
    pub composed: (Log, Vec<usize>),
    context: Arc<Vec<ContextLine>>,
    prefixes: BTreeMap<u64, Arc<Vec<ContextLine>>>,
    context_bytes: usize,
    pub stopped: Option<String>,
    pub seek: Option<(u64, GroupId)>,
    charge: usize,
}
impl OutputBuffer {
    /// Composed IDs combine page BYTE offsets and local line ordinals. Carried
    /// context is not evidence that an evicted body is contiguous with the tail.
    pub(crate) fn adjacent_lines(&self, a: usize, b: usize) -> bool {
        let locate = |id: usize| {
            self.pages.iter().find_map(|p| {
                let index = id.checked_sub(p.start as usize)?;
                (index < p.log.lines.len()).then_some((p, index))
            })
        };
        let (Some((left, i)), Some((right, j))) = (locate(a), locate(b)) else {
            return false;
        };
        if left.start == right.start {
            return i.checked_add(1) == Some(j);
        }
        i + 1 == left.log.lines.len()
            && j == 0
            && left.next == Some(right.start)
            && left.token == right.token
            && left.source == right.source
            && left.output == right.output
    }
    pub fn resident_bytes(&self) -> usize {
        self.charge
    }
    fn recount(&mut self) {
        // Include a conservative allowance for the current rendered projection
        // (text, spans and row identities), not just network payload bytes.
        self.charge = self.composed.0.resident_bytes() * 3
            + self.composed.1.capacity() * std::mem::size_of::<usize>()
            + self
                .pages
                .iter()
                .map(|p| p.log.resident_bytes())
                .sum::<usize>()
            + self
                .prefetched
                .as_ref()
                .map_or(0, |p| p.log.resident_bytes())
            + self.context_bytes
            + self.before.capacity() * 8
            + (self.boundaries.len() + self.prefixes.len()) * 96
            + 1024;
    }
    pub fn new(page: OutputPage) -> Self {
        let boundaries = BTreeMap::from([(page.start, page.next.unwrap_or(page.total))]);
        let composed = Log::compose(std::iter::once(&page));
        let mut buffer = Self {
            pages: VecDeque::from([page]),
            before: Vec::new(),
            prefetched: None,
            boundaries,
            composed,
            context: Arc::default(),
            prefixes: BTreeMap::from([(0, Arc::default())]),
            context_bytes: 0,
            stopped: None,
            seek: None,
            charge: 0,
        };
        buffer.recount();
        buffer
    }
    pub fn first(&self) -> &OutputPage {
        self.pages.front().unwrap()
    }
    pub fn last(&self) -> &OutputPage {
        self.pages.back().unwrap()
    }
    pub fn next(&self) -> Option<u64> {
        self.last().next
    }
    pub fn previous(&self) -> Option<u64> {
        self.before.last().copied()
    }
    pub fn end_for(&self, start: u64) -> Option<u64> {
        self.boundaries.get(&start).copied()
    }
    pub fn seek_group(&mut self, id: GroupId) -> Option<u64> {
        let raw = match id {
            GroupId::Line(n) | GroupId::StepLine(_, n) => n,
            _ => return None,
        };
        if raw >= self.first().start as usize {
            return None;
        }
        let start = *self.boundaries.range(..=raw as u64).next_back()?.0;
        self.seek = Some((start, id));
        Some(start)
    }
    /// Admit only a directly adjacent segment of the same immutable source.
    pub fn receive(&mut self, page: OutputPage) -> bool {
        let end = page.next.unwrap_or(page.total);
        if page.output != self.first().output
            || page.token != self.first().token
            || page.source != self.first().source
            || (page.next.is_some() && end <= page.start)
            || self.end_for(page.start).is_some_and(|known| known != end)
            || (self.previous() == Some(page.start) && page.next != Some(self.first().start))
        {
            return false;
        }
        if self.seek.is_some_and(|(start, _)| start == page.start) {
            let Some(context) = self.prefixes.get(&page.start).cloned() else {
                return false;
            };
            self.before = self
                .boundaries
                .range(..page.start)
                .map(|(&start, _)| start)
                .collect();
            self.pages = VecDeque::from([page]);
            self.prefetched = None;
            self.context = context;
            self.composed = Log::compose_context(self.pages.iter(), &self.context);
            self.stopped = None;
            self.seek = None;
            self.recount();
            return true;
        }
        if self.next() == Some(page.start) || self.previous() == Some(page.start) {
            self.boundaries.insert(page.start, end);
            self.prefetched = Some(page);
            self.recount();
            true
        } else {
            false
        }
    }
    fn promote_plan(
        &self,
        earlier: bool,
        visible: &BTreeSet<GroupId>,
        following: bool,
    ) -> Option<usize> {
        let wanted = if earlier {
            self.previous()
        } else {
            self.next()
        };
        let page = self
            .prefetched
            .as_ref()
            .filter(|p| Some(p.start) == wanted)?;
        let bytes = |p: &OutputPage| p.next.unwrap_or(p.total).saturating_sub(p.start);
        let mut total = self.pages.iter().map(bytes).sum::<u64>() + bytes(page);
        let mut lines =
            self.pages.iter().map(|p| p.log.lines.len()).sum::<usize>() + page.log.lines.len();
        let mut remove = 0;
        for i in 0..self.pages.len() {
            if self.pages.len() + 1 - remove <= 3 && total <= 768 * 1024 && lines <= 24000 {
                break;
            }
            let p = &self.pages[if earlier { self.pages.len() - i - 1 } else { i }];
            let next_start = self.pages.get(i + 1).map_or(page.start, |p| p.start);
            let first = self
                .composed
                .1
                .partition_point(|id| *id < next_start as usize);
            let pinned = !following
                && (p.start as usize..p.start as usize + p.log.lines.len()).any(|n| {
                    visible.contains(&p.output.line(n))
                        && (earlier
                            || self.composed.0.structure_limited
                            || !self.composed.0.groups.iter().any(|g| {
                                self.composed.1[g.start] == n
                                    && (g.end > first
                                        || (!g.complete && g.end == first)
                                        || g.complete)
                            }))
                });
            if pinned {
                break;
            }
            total = total.saturating_sub(bytes(p));
            lines = lines.saturating_sub(p.log.lines.len());
            remove += 1;
        }
        (total <= 768 * 1024 && lines <= 24000).then_some(remove)
    }
    pub fn can_promote_or_stop(
        &self,
        earlier: bool,
        visible: &BTreeSet<GroupId>,
        following: bool,
    ) -> bool {
        let Some(_remove) = self.promote_plan(earlier, visible, following) else {
            return false;
        };
        if earlier {
            let page = self.prefetched.as_ref().unwrap();
            self.prefixes.contains_key(&page.start) || self.stopped.is_none()
        } else {
            self.stopped.is_none()
        }
    }
    pub fn promote(&mut self, earlier: bool, visible: &BTreeSet<GroupId>, following: bool) -> bool {
        let Some(remove) = self.promote_plan(earlier, visible, following) else {
            return false;
        };
        let page = self.prefetched.as_ref().unwrap();
        if !earlier && remove > 0 && self.composed.0.structure_limited {
            self.stopped = Some(
                "Grouping ambiguity or nesting limit; retained output is not the end of the log"
                    .into(),
            );
            return false;
        }
        let context = if earlier {
            let Some(context) = self.prefixes.get(&page.start).cloned() else {
                self.stopped = Some(
                    "Earlier grouping context unavailable; retained output is unchanged".into(),
                );
                return false;
            };
            context
        } else if remove > 0 {
            let mut context = self.context.clone();
            for count in 1..=remove {
                let boundary = self.pages.get(count).map_or(page.start, |p| p.start);
                let (log, ids) = &self.composed;
                let first = ids.partition_point(|id| *id < boundary as usize);
                let mut added = 0;
                let mut markers = BTreeSet::new();
                for g in log.groups.iter().filter(|g| {
                    g.start < first
                        && (g.end > first
                            || (!g.complete && g.end == first)
                            || visible.contains(&page.output.line(ids[g.start])))
                }) {
                    markers.insert(g.start);
                    if g.complete && g.end <= first {
                        // Retain a visible collapsed header with its real end,
                        // not as a fabricated ancestor of subsequent output.
                        markers.insert(g.end - 1);
                    }
                }
                let carried = markers
                    .into_iter()
                    .map(|index| {
                        context
                            .iter()
                            .find(|c| c.id == ids[index])
                            .cloned()
                            .unwrap_or_else(|| {
                                added += log.lines[index].len()
                                    + std::mem::size_of_val(log.styles[index].as_ref());
                                ContextLine {
                                    id: ids[index],
                                    text: Arc::from(log.lines[index].as_str()),
                                    elapsed: log.elapsed[index],
                                    styles: log.styles[index].clone(),
                                }
                            })
                    })
                    .collect::<Vec<_>>();
                context = if carried.as_slice() == context.as_slice() {
                    context.clone()
                } else if let Some(known) = self
                    .prefixes
                    .get(&boundary)
                    .filter(|c| c.as_slice() == carried.as_slice())
                {
                    known.clone()
                } else {
                    added += carried.len() * std::mem::size_of::<ContextLine>();
                    if self.context_bytes.saturating_add(added) > 16 * 1024 * 1024 {
                        self.stopped=Some("Grouping context limit reached; retained output is not the end of the log".into());
                        self.recount();
                        return false;
                    }
                    self.context_bytes += added;
                    Arc::new(carried)
                };
                self.prefixes.insert(boundary, context.clone());
            }
            context
        } else {
            self.context.clone()
        };
        let page = self.prefetched.take().unwrap();
        if earlier {
            self.before.pop();
            self.pages.push_front(page);
            for _ in 0..remove {
                self.pages.pop_back();
            }
        } else {
            self.pages.push_back(page);
            for _ in 0..remove {
                self.before.push(self.pages.pop_front().unwrap().start);
            }
        }
        self.context = context;
        self.composed = Log::compose_context(self.pages.iter(), &self.context);
        if earlier {
            self.stopped = None;
        }
        self.recount();
        true
    }
}

/// Only immutable reading data is spilled. View folds/cursor/scroll are never
/// serialized, so a delayed restoration cannot roll back later input.
#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    pages: VecDeque<OutputPage>,
    before: Vec<u64>,
    prefetched: Option<OutputPage>,
    boundaries: BTreeMap<u64, u64>,
    lines: BTreeMap<usize, ContextLine>,
    contexts: Vec<Vec<usize>>,
    prefixes: BTreeMap<u64, usize>,
    context: usize,
    context_bytes: usize,
    stopped: Option<String>,
    seek: Option<(u64, GroupId)>,
}
impl OutputBuffer {
    pub(super) fn snapshot(&mut self) -> Snapshot {
        let mut lines = BTreeMap::new();
        let mut contexts = Vec::new();
        let mut known = BTreeMap::new();
        let mut intern = |context: &Arc<Vec<ContextLine>>| {
            let address = Arc::as_ptr(context) as usize;
            *known.entry(address).or_insert_with(|| {
                let index = contexts.len();
                contexts.push(
                    context
                        .iter()
                        .map(|line| {
                            lines.entry(line.id).or_insert_with(|| line.clone());
                            line.id
                        })
                        .collect(),
                );
                index
            })
        };
        let context = intern(&self.context);
        let prefixes = self.prefixes.iter().map(|(k, v)| (*k, intern(v))).collect();
        Snapshot {
            pages: std::mem::take(&mut self.pages),
            before: std::mem::take(&mut self.before),
            prefetched: self.prefetched.take(),
            boundaries: std::mem::take(&mut self.boundaries),
            lines,
            contexts,
            prefixes,
            context,
            context_bytes: self.context_bytes,
            stopped: self.stopped.take(),
            seek: self.seek,
        }
    }
}
impl Snapshot {
    pub(super) fn restore(self) -> anyhow::Result<OutputBuffer> {
        // Visible pins may keep more than the nominal three tiny segments.
        // Match promote's actual byte/line bounds, not its eviction preference.
        anyhow::ensure!(
            !self.pages.is_empty()
                && self.pages.iter().fold(0u64, |n, p| n
                    .saturating_add(p.next.unwrap_or(p.total).saturating_sub(p.start)))
                    <= 768 * 1024
                && self
                    .pages
                    .iter()
                    .fold(0usize, |n, p| n.saturating_add(p.log.lines.len()))
                    <= 24000,
            "Invalid reading snapshot"
        );
        let first = self.pages.front().unwrap();
        for page in self.pages.iter().chain(self.prefetched.iter()) {
            page.log.validate()?;
            anyhow::ensure!(
                page.output == first.output
                    && page.token == first.token
                    && page.source == first.source
                    && page.start <= page.total
                    && usize::try_from(page.start)
                        .ok()
                        .and_then(|s| s.checked_add(page.log.lines.len()))
                        .is_some()
                    && page.next.is_none_or(|n| n > page.start && n <= page.total),
                "Invalid cached page identity"
            );
        }
        for line in self.lines.values() {
            validate_line(&line.text, &line.styles)?;
        }
        let contexts = self
            .contexts
            .iter()
            .map(|ids| {
                ids.iter()
                    .map(|id| {
                        self.lines
                            .get(id)
                            .cloned()
                            .ok_or_else(|| anyhow::anyhow!("Missing reading context"))
                    })
                    .collect::<anyhow::Result<Vec<_>>>()
                    .map(Arc::new)
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        let context = contexts
            .get(self.context)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Missing current reading context"))?;
        let prefixes = self
            .prefixes
            .into_iter()
            .map(|(k, v)| {
                contexts
                    .get(v)
                    .cloned()
                    .map(|v| (k, v))
                    .ok_or_else(|| anyhow::anyhow!("Missing prefix reading context"))
            })
            .collect::<anyhow::Result<_>>()?;
        let composed = Log::compose_context(self.pages.iter(), &context);
        let mut buffer = OutputBuffer {
            pages: self.pages,
            before: self.before,
            prefetched: self.prefetched,
            boundaries: self.boundaries,
            composed,
            context,
            prefixes,
            context_bytes: self.context_bytes,
            stopped: self.stopped,
            seek: self.seek,
            charge: 0,
        };
        buffer.recount();
        Ok(buffer)
    }
}
