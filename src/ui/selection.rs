//! Semantic hits are derived from the same projections and geometry as paint.
//! The owning snapshot freezes them together, so indices cannot outlive their data.
use super::*;
use crate::{
    document::{ActivityRow, Band, DocRow, ReviewRail},
    selection::{Map, Owner},
};
use std::sync::Arc;
use unicode_width::UnicodeWidthStr;

pub(super) fn capture(frame: &mut Frame, app: &mut App, geometry: Geometry) {
    let buffer = frame.buffer_mut();
    if buffer.area.area() > 65536
        || buffer
            .content
            .iter()
            .map(|c| c.symbol().len())
            .sum::<usize>()
            > 1024 * 1024
    {
        app.selection.clear();
        app.status = "Selection unavailable: screen snapshot exceeds its safety budget".into();
        return;
    }
    let mut map = std::mem::take(&mut app.selection.painting);
    if let Some(crate::reading::Pane::Document(doc)) = &app.local.pane {
        map = Map::default(); // The local panel occludes the main document.
        for (index, row) in doc
            .rows
            .iter()
            .enumerate()
            .skip(doc.view.top)
            .take(doc.view.height)
        {
            let rect = Rect::new(
                geometry.local.x,
                geometry.local.y + 1 + (index - doc.view.top) as u16,
                geometry.local.width,
                1,
            );
            document_row(
                &doc.pr,
                RowView {
                    layout: doc.layout,
                    horizontal: doc.horizontal,
                    side: doc.side,
                    file_review: None,
                    actions_blocked: None,
                    actions_active: false,
                },
                row,
                index,
                rect,
                &mut map,
            );
        }
    } else if app.ci.view.is_some() {
        ci::selection_rows(app, geometry.ci_content, geometry.ci_progress_row, &mut map);
    } else if app.page == Page::Review && !geometry.draft_overview {
        for (index, row) in app
            .rows
            .iter()
            .enumerate()
            .skip(geometry.content_start)
            .take(geometry.content.height as usize)
        {
            let rect = Rect::new(
                geometry.content.x,
                geometry.content.y + (index - geometry.content_start) as u16,
                geometry.content.width,
                1,
            );
            if let Some(pr) = &app.pr {
                document_row(pr, RowView::from(&*app), row, index, rect, &mut map);
            }
        }
    }
    for hit in geometry.shortcuts.iter().flatten() {
        map.mask(hit.area);
    }
    if let Some((rect, _, _)) = geometry.add_comment {
        map.mask(rect);
    }
    let area = frame.area();
    map.mask(Rect::new(area.x, area.bottom() - 1, area.width, 1));
    app.selection.capture(
        frame.buffer_mut().clone(),
        map,
        geometry,
        crate::selection::click_stamp(app),
    );
    app.selection.render(frame, &app.theme().clone());
}
fn document_row(
    pr: &crate::domain::PullRequest,
    view: RowView,
    row: &DocRow,
    index: usize,
    mut area: Rect,
    map: &mut Map,
) {
    if row.is_split_right(view.layout) {
        area = right_pane(area);
    }
    if row.review_rail != ReviewRail::None {
        let n = area.width.min(3);
        area.x += n;
        area.width -= n;
    }
    if let Some(Band::File) = row.band {
        if let Some(file) = row.file.and_then(|i| pr.files.get(i)) {
            let stats = row
                .statistics
                .map_or(0, |(a, d)| format!("+{a} −{d}").width() + 2);
            map.path(
                row.file.unwrap(),
                &file.path,
                Rect::new(
                    area.x + 2,
                    area.y,
                    area.width.saturating_sub(2 + stats as u16),
                    1,
                ),
            );
        }
        return;
    }
    let split = view.layout == DiffLayout::Split && (row.left.is_some() || row.right.is_some());
    if split {
        let left = area.width.saturating_sub(1) / 2;
        for (cell, rect) in [
            (row.left.as_ref(), Rect::new(area.x, area.y, left, 1)),
            (
                row.right.as_ref(),
                Rect::new(
                    area.x + left + 1,
                    area.y,
                    area.width.saturating_sub(left + 1),
                    1,
                ),
            ),
        ] {
            if let Some(cell) = cell {
                source(
                    pr,
                    view,
                    row,
                    cell,
                    rect,
                    (row.gutter_digits + 2) as u16,
                    map,
                );
            }
        }
    } else if row.left.is_some() || row.right.is_some() {
        let cell = match row.kind {
            LineKind::Removed => row.left.as_ref(),
            LineKind::Added => row.right.as_ref(),
            _ if view.side == Side::Left => row.left.as_ref(),
            _ => row.right.as_ref(),
        };
        if let Some(cell) = cell {
            source(
                pr,
                view,
                row,
                cell,
                area,
                row.unified_gutter().width() as u16,
                map,
            );
        }
        if row.kind == LineKind::Context {
            let other = if view.side == Side::Left {
                row.right.as_ref()
            } else {
                row.left.as_ref()
            };
            if let Some(other) = other {
                source(
                    pr,
                    view,
                    row,
                    other,
                    area,
                    row.unified_gutter().width() as u16,
                    map,
                );
            }
        }
    } else if row.activity_role == ActivityRow::Content
        && !matches!(row.band, Some(Band::Gap { .. }))
    {
        let (id, text, fragment) = if let Some((text, range)) = &row.copy_text {
            (
                Arc::as_ptr(text) as *const () as usize,
                text.clone(),
                range.clone(),
            )
        } else {
            (
                usize::MAX - index,
                Arc::<str>::from(row.text.as_str()),
                0..row.text.len(),
            )
        };
        let prefix = if row.band.is_some() {
            if row.is_divider() { "─ " } else { " " }
        } else {
            ""
        };
        map.line(
            Owner::Prose,
            id,
            text,
            fragment,
            prefix,
            area,
            view.horizontal,
            false,
            false,
        );
    }
}
fn source(
    pr: &crate::domain::PullRequest,
    view: RowView,
    row: &DocRow,
    cell: &crate::document::Cell,
    area: Rect,
    gutter: u16,
    map: &mut Map,
) {
    let Some(file) = row.file else { return };
    let Some(line) = pr
        .files
        .get(file)
        .and_then(|f| f.lines.get(cell.source_index))
    else {
        return;
    };
    let n = gutter.min(area.width);
    let area = Rect::new(area.x + n, area.y, area.width - n, 1);
    let raw = line.text.get(1..).unwrap_or("");
    if !map.room(raw.len().saturating_mul(3), area) {
        return;
    }
    let text = safe_text(raw);
    map.line(
        Owner::Source(file, cell.anchor.side()),
        cell.anchor.line() as usize,
        text.as_str().into(),
        0..text.len(),
        "",
        area,
        view.horizontal,
        true,
        true,
    );
}
