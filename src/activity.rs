//! Read-only activity presentation. Remote metadata is never a source anchor.
use crate::{domain::*, theme::Theme};

/// Read-only projection. Indices always refer to the original discussion vector,
/// including for transient keys; review membership never grants reply authority.
pub struct Block {
    pub entry: usize,
    pub comments: Vec<usize>,
}
pub fn blocks(entries: &[DiscussionEntry]) -> Vec<Block> {
    let mut reviews = std::collections::BTreeMap::new();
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
    let mut children = vec![Vec::new(); entries.len()];
    let mut grouped = vec![false; entries.len()];
    for (i, entry) in entries.iter().enumerate() {
        if let DiscussionKind::Inline(location) = &entry.kind
            && let Some(parent) = location
                .review_id
                .and_then(|id| reviews.get(&id))
                .copied()
                .flatten()
        {
            children[parent].push(i);
            grouped[i] = true;
        }
    }
    entries
        .iter()
        .enumerate()
        .filter(|(i, _)| !grouped[*i])
        .map(|(i, _)| Block {
            entry: i,
            comments: std::mem::take(&mut children[i]),
        })
        .collect()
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
