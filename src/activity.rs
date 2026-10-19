//! Read-only activity presentation. Remote metadata is never a source anchor.
use crate::{domain::*, theme::Theme};
use std::collections::{BTreeMap, BTreeSet};

/// Original indices/keys survive regrouping. Membership grants no source or
/// publication authority; those remain with each comment's checked metadata.
#[derive(Debug, PartialEq, Eq)]
pub struct Thread {
    pub root: usize,
    pub replies: Vec<usize>,
}
impl Thread {
    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.root).chain(self.replies.iter().copied())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    Activity(usize),
    Review { entry: usize, threads: Vec<Thread> },
    Thread(Thread),
}
impl Block {
    pub fn indices(&self) -> Vec<usize> {
        match self {
            Self::Activity(i) => vec![*i],
            Self::Review { entry, threads } => std::iter::once(*entry)
                .chain(threads.iter().flat_map(Thread::indices))
                .collect(),
            Self::Thread(thread) => thread.indices().collect(),
        }
    }
}

/// Only unique inline IDs establish ancestry. Missing, conflicting or cyclic
/// relationships stay readable as separate threads, even on partial feeds.
pub fn threads(entries: &[DiscussionEntry]) -> Vec<Thread> {
    let mut ids = BTreeMap::new();
    for (i, entry) in entries.iter().enumerate() {
        if matches!(entry.kind, DiscussionKind::Inline(_))
            && let Some(id) = entry.id.filter(|&id| id > 0)
        {
            ids.entry(id)
                .and_modify(|index| *index = None)
                .or_insert(Some(i));
        }
    }
    let resolve = |start: usize| -> Option<usize> {
        let mut index = start;
        let mut visited = BTreeSet::new();
        loop {
            if !visited.insert(index) {
                return None;
            }
            let entry = &entries[index];
            let DiscussionKind::Inline(location) = &entry.kind else {
                return None;
            };
            if entry
                .id
                .is_some_and(|id| ids.get(&id) != Some(&Some(index)))
            {
                return None;
            }
            if let Some(parent) = location.in_reply_to {
                index = ids.get(&parent).copied().flatten()?;
                continue;
            }
            // REST ancestry and qualified thread metadata must agree.
            for &member in &visited {
                let DiscussionKind::Inline(link) = &entries[member].kind else {
                    unreachable!()
                };
                if let Some(info) = &link.thread
                    && (Some(info.root_id) != entry.id
                        || location
                            .thread
                            .as_ref()
                            .is_some_and(|root| root.node_id != info.node_id))
                {
                    return None;
                }
            }
            return Some(index);
        }
    };
    let mut replies = vec![Vec::new(); entries.len()];
    let mut attached = vec![false; entries.len()];
    for (i, entry) in entries.iter().enumerate() {
        if matches!(entry.kind, DiscussionKind::Inline(_))
            && let Some(root) = resolve(i).filter(|root| *root != i)
        {
            replies[root].push(i);
            attached[i] = true;
        }
    }
    entries
        .iter()
        .enumerate()
        .filter(|(i, e)| !attached[*i] && matches!(e.kind, DiscussionKind::Inline(_)))
        .map(|(i, _)| Thread {
            root: i,
            replies: std::mem::take(&mut replies[i]),
        })
        .collect()
}

pub fn blocks(entries: &[DiscussionEntry], completeness: DiscussionState) -> Vec<Block> {
    let mut reviews = BTreeMap::new();
    for (i, entry) in entries.iter().enumerate() {
        if matches!(entry.kind, DiscussionKind::Review(_))
            && let Some(id) = entry.id.filter(|&id| id > 0)
        {
            reviews
                .entry(id)
                .and_modify(|index| *index = None)
                .or_insert(Some(i));
        }
    }
    let mut children = (0..entries.len()).map(|_| Vec::new()).collect::<Vec<_>>();
    let mut standalone = BTreeMap::new();
    let mut moved_replies = BTreeSet::new();
    for thread in threads(entries) {
        moved_replies.extend(thread.replies.iter().copied());
        let DiscussionKind::Inline(location) = &entries[thread.root].kind else {
            unreachable!()
        };
        if let Some(parent) = location
            .review_id
            .and_then(|id| reviews.get(&id))
            .copied()
            .flatten()
        {
            children[parent].push(thread);
        } else {
            standalone.insert(thread.root, thread);
        }
    }
    let mut out = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        match &entry.kind {
            DiscussionKind::Inline(_) => {
                if let Some(thread) = standalone.remove(&i) {
                    out.push(Block::Thread(thread));
                }
            }
            DiscussionKind::Review(state) => {
                let owned: Vec<_> = entries.iter().enumerate().filter_map(|(j, e)| {
                    matches!(&e.kind, DiscussionKind::Inline(l) if l.review_id.is_some() && l.review_id == entry.id).then_some(j)
                }).collect();
                // A reply-only COMMENTED shell carries no additional message or
                // decision. Preserve all other review events, including orphans.
                let reply_only = completeness == DiscussionState::Complete
                    && *state == PublishedReviewState::Commented
                    && entry.body.trim().is_empty()
                    && children[i].is_empty()
                    && entry
                        .id
                        .is_some_and(|id| reviews.get(&id) == Some(&Some(i)))
                    && !owned.is_empty()
                    && owned.iter().all(|j| moved_replies.contains(j));
                if !reply_only {
                    out.push(Block::Review {
                        entry: i,
                        threads: std::mem::take(&mut children[i]),
                    });
                }
            }
            DiscussionKind::Conversation => out.push(Block::Activity(i)),
        }
    }
    out
}

pub fn inline_location(location: &InlineLocation, compact: bool) -> String {
    let path = location.path.as_deref().unwrap_or("Path unavailable");
    let path = if compact {
        path.rsplit('/').next().unwrap_or(path)
    } else {
        path
    };
    let coordinate = match location.line {
        Some(line) => format!("{line}"),
        None => location
            .original_line
            .map_or_else(|| "?".into(), |line| format!("{line} (old)")),
    };
    format!("{}:{coordinate}", label(path))
}

pub fn label(text: &str) -> String {
    safe_text(text).replace('\n', "⏎").replace('\t', "⇥")
}
pub fn kind(entry: &DiscussionEntry) -> &'static str {
    match &entry.kind {
        DiscussionKind::Conversation => "COMMENT",
        DiscussionKind::Inline(location) if location.in_reply_to.is_some() => "INLINE REPLY",
        DiscussionKind::Inline(_) => "INLINE COMMENT",
        DiscussionKind::Review(state) => state.label(),
    }
}
pub fn sidebar_label(entry: &DiscussionEntry) -> String {
    format!(
        "@{} · {}{}{}",
        label(&entry.author),
        kind(entry),
        entry.id.map_or_else(String::new, |id| format!(" #{id}")),
        if matches!(&entry.kind, DiscussionKind::Inline(l) if l.thread.as_ref().is_some_and(|t| t.resolved==Some(true)))
        {
            " · resolved"
        } else {
            ""
        },
    )
}
pub fn date(entry: &DiscussionEntry) -> String {
    format_date(entry.posted_at)
}
pub fn format_date(date: Option<chrono::DateTime<chrono::Utc>>) -> String {
    let Some(date) = date else {
        return "Date unavailable".into();
    };
    if let (Ok(zone), Ok(instant)) = (
        jiff::tz::TimeZone::try_system(),
        jiff::Timestamp::new(date.timestamp(), date.timestamp_subsec_nanos() as i32),
    ) {
        let info = zone.to_offset_info(instant);
        let name = info.abbreviation();
        // Some tzdb abbreviations are themselves numeric. Prefer the actual
        // zone name in that case, rather than disguising an offset as a name.
        let name = if name.starts_with(['+', '-']) || name.is_empty() {
            zone.iana_name().unwrap_or("local")
        } else {
            name
        };
        return format!(
            "{} {}",
            instant.to_zoned(zone.clone()).strftime("%Y-%m-%d %H:%M"),
            label(name)
        );
    }
    format!(
        "{} UTC · local zone unavailable",
        date.format("%Y-%m-%d %H:%M")
    )
}

/// A bounded one-line teaser; full raw/Markdown text remains in the main view.
pub fn preview(body: &str) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let raw: String = body.chars().take(2048).collect();
    let input = safe_text(&raw);
    let mut text = String::new();
    let html = pulldown_cmark::Parser::new(&input).any(|e| {
        matches!(
            e,
            pulldown_cmark::Event::Html(_) | pulldown_cmark::Event::InlineHtml(_)
        )
    });
    if html {
        let mut markup = String::new();
        pulldown_cmark::html::push_html(&mut markup, pulldown_cmark::Parser::new(&input));
        if let Ok(lines) = html2text::config::rich()
            .min_wrap_width(1)
            .lines_from_read(markup.as_bytes(), 256)
        {
            for line in lines {
                for fragment in line.tagged_strings() {
                    text.push_str(&fragment.s);
                }
                text.push(' ');
                if text.len() >= 512 {
                    break;
                }
            }
        }
    } else {
        for event in pulldown_cmark::Parser::new(&input) {
            use pulldown_cmark::Event;
            match event {
                Event::Text(s) | Event::Code(s) => text.push_str(&s),
                Event::SoftBreak | Event::HardBreak | Event::End(_) => text.push(' '),
                _ => {}
            }
            if text.len() >= 512 {
                break;
            }
        }
    }
    let text = safe_text(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        if body.trim().is_empty() {
            "(No message)".into()
        } else {
            "(Open to read message)".into()
        }
    } else {
        let mut preview: String = text.graphemes(true).take(256).collect();
        if preview.len() < text.len() || raw.len() < body.len() {
            preview.push('…');
        }
        preview
    }
}
pub fn appearance(entry: &DiscussionEntry, theme: &Theme) -> (&'static str, [u8; 3]) {
    match &entry.kind {
        DiscussionKind::Conversation => ("COMMENT", theme.accent),
        DiscussionKind::Inline(location) => (
            if location.in_reply_to.is_some() {
                "INLINE REPLY"
            } else {
                "INLINE COMMENT"
            },
            theme.accent,
        ),
        DiscussionKind::Review(state) => (
            state.label(),
            match state {
                PublishedReviewState::Approved => theme.added,
                PublishedReviewState::ChangesRequested => theme.removed,
                PublishedReviewState::Commented => theme.accent,
                _ => theme.muted,
            },
        ),
    }
}
pub fn metadata(entry: &DiscussionEntry) -> String {
    let mut text = date(entry);
    if let Some(id) = entry.id {
        text.push_str(&format!(" · #{id}"));
    }
    if let DiscussionKind::Inline(location) = &entry.kind {
        if let Some(thread) = &location.thread {
            text.push_str(match thread.resolved {
                Some(true) => " · Resolved",
                Some(false) => " · Unresolved",
                None => " · Resolution unknown",
            });
        }
        let line = location.line.map_or_else(
            || {
                format!(
                    "Outdated / current line unavailable{}",
                    location
                        .original_line
                        .map_or_else(String::new, |n| format!(" · originally line {n}"))
                )
            },
            |n| match location.side {
                Some(Side::Left) => format!("L{n}"),
                Some(Side::Right) => format!("R{n}"),
                None => format!("Line {n} · side unavailable"),
            },
        );
        text.push_str(&format!(
            " · {line} · {}",
            label(location.path.as_deref().unwrap_or("Path unavailable"))
        ));
        if let Some(parent) = location.in_reply_to {
            text.push_str(&format!(" · Reply to inline comment #{parent}"));
        }
    }
    text
}
