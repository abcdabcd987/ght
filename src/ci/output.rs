use super::*;
use std::collections::VecDeque;
use std::sync::Arc;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ContextLine {
    pub id: usize,
    pub text: Arc<str>,
    pub elapsed: Option<i64>,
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
}
impl OutputBuffer {
    pub fn new(page: OutputPage) -> Self {
        let boundaries = BTreeMap::from([(page.start, page.next.unwrap_or(page.total))]);
        let composed = Log::compose(std::iter::once(&page));
        Self {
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
        }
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
            return true;
        }
        if self.next() == Some(page.start) || self.previous() == Some(page.start) {
            self.boundaries.insert(page.start, end);
            self.prefetched = Some(page);
            true
        } else {
            false
        }
    }
    pub fn promote(&mut self, earlier: bool, visible: &BTreeSet<GroupId>, following: bool) -> bool {
        let wanted = if earlier {
            self.previous()
        } else {
            self.next()
        };
        if !self
            .prefetched
            .as_ref()
            .is_some_and(|p| Some(p.start) == wanted)
        {
            return false;
        }
        let page = self.prefetched.as_ref().unwrap();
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
        if total > 768 * 1024 || lines > 24000 {
            return false;
        }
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
                                added += log.lines[index].len();
                                ContextLine {
                                    id: ids[index],
                                    text: Arc::from(log.lines[index].as_str()),
                                    elapsed: log.elapsed[index],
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
        true
    }
}
