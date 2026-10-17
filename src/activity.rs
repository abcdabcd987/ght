//! Read-only activity presentation. Remote metadata is never a source anchor.
use crate::{domain::*, theme::Theme};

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
        "@{} · {}{}",
        label(&entry.author),
        kind(entry),
        entry.id.map_or_else(String::new, |id| format!(" #{id}"))
    )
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
    let mut text = entry.posted_at.map_or_else(
        || "Date unavailable".into(),
        |date| {
            date.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M %:z")
                .to_string()
        },
    );
    if let Some(id) = entry.id {
        text.push_str(&format!(" · #{id}"));
    }
    if let DiscussionKind::Inline(location) = &entry.kind {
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
