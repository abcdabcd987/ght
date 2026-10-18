//! Read-only presentation of independent drafts and the checked outgoing payload.
use crate::{
    app::App,
    domain::*,
    drafts::SubmissionState,
    theme::{Theme, rgb},
};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

pub(super) fn literal(out: &mut Vec<Line<'static>>, text: &str, width: usize, style: Style) {
    for line in safe_text(text).split('\n') {
        for part in textwrap::wrap(line, width.max(1)) {
            out.push(Line::styled(part.into_owned(), style));
        }
    }
}
fn heading(out: &mut Vec<Line<'static>>, text: &str, width: usize, theme: &Theme) {
    out.push(Line::raw(""));
    literal(
        out,
        text,
        width,
        Style::default()
            .fg(rgb(theme.accent))
            .add_modifier(Modifier::BOLD),
    );
    out.push(Line::styled(
        "─".repeat(width),
        Style::default().fg(rgb(theme.separator())),
    ));
}
pub(super) fn decision(decision: ReviewDecision, theme: &Theme) -> Span<'static> {
    let (label, color) = match decision {
        ReviewDecision::Approve => ("APPROVE", theme.added),
        ReviewDecision::Comment => ("COMMENT", theme.accent),
        ReviewDecision::RequestChanges => ("REQUEST CHANGES", theme.removed),
    };
    Span::styled(
        label,
        Style::default().fg(rgb(color)).add_modifier(Modifier::BOLD),
    )
}
pub(super) fn preview(
    request: &ReviewRequest,
    repo: &Repo,
    excluded: usize,
    width: usize,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let mut out = vec![Line::from(vec![
        Span::raw("Decision: "),
        decision(request.decision(), theme),
    ])];
    literal(
        &mut out,
        &format!(
            "{repo} · PR #{}\nBase {}\nHead {}",
            request.number(),
            request.base_sha(),
            request.head_sha()
        ),
        width,
        Style::default(),
    );
    literal(
        &mut out,
        &format!(
            "Included: review message + {} staged inline comments\nExcluded: {excluded} unstaged inline comments",
            request.comments().len()
        ),
        width,
        Style::default(),
    );
    heading(&mut out, "REVIEW MESSAGE · always included", width, theme);
    literal(
        &mut out,
        if request.body().is_empty() {
            "(empty message)"
        } else {
            request.body()
        },
        width,
        Style::default(),
    );
    for (i, c) in request.comments().iter().enumerate() {
        heading(
            &mut out,
            &format!(
                "STAGED INLINE {} · {}{}",
                i + 1,
                if c.side == Side::Left { "L" } else { "R" },
                c.line
            ),
            width,
            theme,
        );
        literal(
            &mut out,
            &c.path,
            width,
            Style::default().add_modifier(Modifier::BOLD),
        );
        literal(&mut out, &c.body, width, Style::default());
    }
    out.push(Line::raw(""));
    literal(
        &mut out,
        "Only the payload above is included. Other drafts and replies are not sent.",
        width,
        Style::default().fg(rgb(theme.muted)),
    );
    out
}

pub(super) fn overview(app: &App, width: usize, theme: &Theme) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let Some(draft) = &app.draft else {
        literal(
            &mut out,
            "Drafts unavailable. Preserve existing state; see diagnostics.",
            width,
            Style::default().fg(rgb(theme.removed)),
        );
        return out;
    };
    let staged = draft.comments.iter().filter(|c| c.staged).count();
    let excluded = draft.comments.len() - staged;
    let controls =
        crate::shortcuts::hints(theme, "`Enter` edit · `Space` stage · `s` finish review");
    if controls.width() <= width {
        out.push(controls);
    } else {
        for text in ["`Enter` edit", "`Space` stage", "`s` finish review"] {
            out.push(crate::shortcuts::hints(theme, text));
        }
    }
    literal(
        &mut out,
        &format!(
            "{staged} staged · {excluded} unstaged\nThe overall message is always included. Staging is not publication."
        ),
        width,
        Style::default().add_modifier(Modifier::BOLD),
    );
    let mut warnings = Vec::new();
    if app.unsaved {
        warnings.push("UNSAVED · save or export before publication.");
    }
    if app.draft_error.is_some() {
        warnings.push("DRAFT ERROR · preserve/export your text.");
    }
    if matches!(draft.submission, SubmissionState::Uncertain { .. }) {
        warnings.push(
            "SEND UNCERTAIN · inspect GitHub and the journal; editing and resend are blocked.",
        );
    }
    if app
        .pr
        .as_ref()
        .is_some_and(|pr| draft.head_sha != pr.summary.head_sha || draft.base_sha != pr.base_sha)
    {
        warnings.push(
            "OLD COMPARISON · these drafts are preserved, not retargeted. Publication is blocked.",
        );
    }
    if app.diff_pending {
        warnings.push("Diff is still loading. Source validation is not complete.");
    }
    for warning in warnings {
        literal(
            &mut out,
            warning,
            width,
            Style::default()
                .fg(rgb(theme.removed))
                .add_modifier(Modifier::BOLD),
        );
    }
    if app.selected_draft == 0 {
        heading(&mut out, "REVIEW MESSAGE · always included", width, theme);
        literal(
            &mut out,
            if draft.review_body.is_empty() {
                "No message yet. Empty approval is allowed; request changes needs a message."
            } else {
                &draft.review_body
            },
            width,
            Style::default(),
        );
    } else if let Some(comment) = draft.comments.get(app.selected_draft - 1) {
        let included = if comment.staged {
            "STAGED · included in preview"
        } else {
            "UNSTAGED · not included"
        };
        heading(
            &mut out,
            &format!("INLINE #{} · {included}", comment.id),
            width,
            theme,
        );
        literal(
            &mut out,
            &format!(
                "{}{} · {}\nSaved base {}\nSaved head {}",
                if comment.anchor.side() == Side::Left {
                    "L"
                } else {
                    "R"
                },
                comment.anchor.line(),
                comment.anchor.path(),
                comment.anchor.base_sha(),
                comment.anchor.head_sha()
            ),
            width,
            Style::default(),
        );
        if !app
            .pr
            .as_ref()
            .is_some_and(|pr| pr.allows_review_anchor(&comment.anchor))
        {
            literal(
                &mut out,
                "BLOCKED · source is outdated or unavailable. This draft is preserved, not retargeted to another line.",
                width,
                Style::default()
                    .fg(rgb(theme.removed))
                    .add_modifier(Modifier::BOLD),
            );
        } else if comment.body.trim().is_empty() {
            literal(
                &mut out,
                "EMPTY · cannot stage or publish this inline comment.",
                width,
                Style::default().fg(rgb(theme.removed)),
            );
        }
        literal(&mut out, &comment.body, width, Style::default());
    }
    out
}
