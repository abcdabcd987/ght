//! Read-only, frame-owned selection. A drag pins both pixels and immutable
//! logical text; no later cursor, cache promotion or request can retarget copy.
use crate::{app::App, domain::Side, theme::rgb, ui::Geometry};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
};
use std::{ops::Range, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const COPY_LIMIT: usize = 64 * 1024;
const SNAPSHOT_LIMIT: usize = 1024 * 1024;

/// These coordinates exist only inside one immutable frame snapshot. They are
/// never publication anchors or reused against another source/page/revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Source(usize, Side),
    Prose,
    Path(usize),
    Log(crate::ci::OutputId),
    Screen,
}
pub(crate) struct Hit {
    pub owner: Owner,
    pub id: usize,
    pub text: Arc<str>,
    pub area: Rect,
    cells: Vec<Option<Range<usize>>>,
    strict: bool,
    next: Option<usize>,
    whole: bool,
}
#[derive(Default)]
pub(crate) struct Map {
    hits: Vec<Hit>,
    charge: usize,
    retained: std::collections::HashSet<usize>,
    blocked: Vec<Rect>,
}
impl Map {
    pub(crate) fn room(&mut self, len: usize, area: Rect) -> bool {
        let okay =
            len <= SNAPSHOT_LIMIT
                && self.charge.saturating_add(len).saturating_add(
                    area.width as usize * std::mem::size_of::<Option<Range<usize>>>(),
                ) <= SNAPSHOT_LIMIT;
        if !okay {
            self.blocked.push(area);
        }
        okay
    }
    /// Use the same cell window and grapheme boundaries as viewport::window.
    /// Prefixes and clipped-wide-glyph padding have no source byte authority.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn line(
        &mut self,
        owner: Owner,
        id: usize,
        text: Arc<str>,
        fragment: Range<usize>,
        prefix: &str,
        area: Rect,
        offset: usize,
        tabs: bool,
        strict: bool,
    ) -> bool {
        let identity = Arc::as_ptr(&text) as *const () as usize;
        let bytes = if self.retained.contains(&identity) {
            0
        } else {
            text.len()
        };
        if area.width == 0 || !self.room(bytes, area) {
            return false;
        }
        let Some(part) = text.get(fragment.clone()) else {
            return false;
        };
        let glyph_width = |glyph: &str| {
            if tabs && glyph == "\t" {
                4
            } else {
                glyph.width()
            }
        };
        let total = prefix.width() + part.graphemes(true).map(glyph_width).sum::<usize>();
        let (left, capacity) = crate::viewport::window_cells(total, offset, area.width as usize);
        let mut cells = vec![None; area.width as usize];
        let mut column = prefix.width();
        for (byte, glyph) in part.grapheme_indices(true) {
            let end = column + glyph_width(glyph);
            if column >= offset.saturating_add(capacity) {
                break;
            }
            if (tabs && glyph == "\t")
                || (column >= offset && end <= offset.saturating_add(capacity))
            {
                for cell in column.max(offset)..end.min(offset.saturating_add(capacity)) {
                    cells[left + cell - offset] =
                        Some(fragment.start + byte..fragment.start + byte + glyph.len());
                }
            }
            column = end;
        }
        // End-of-line padding is a caret boundary, not copied whitespace.
        if offset + capacity >= total {
            for cell in cells
                .iter_mut()
                .take(left + capacity)
                .skip(left + total.saturating_sub(offset))
            {
                *cell = Some(fragment.end..fragment.end);
            }
        }
        self.charge += bytes + cells.len() * std::mem::size_of::<Option<Range<usize>>>();
        self.retained.insert(identity);
        self.hits.push(Hit {
            owner,
            id,
            text,
            area,
            cells,
            strict,
            next: Some(id.saturating_add(1)),
            whole: false,
        });
        true
    }
    pub(crate) fn path(&mut self, id: usize, text: &str, area: Rect) {
        let text = crate::domain::safe_text(text);
        if text.len() > COPY_LIMIT || !self.room(text.len(), area) || area.width == 0 {
            return;
        }
        self.charge +=
            text.len() + area.width as usize * std::mem::size_of::<Option<Range<usize>>>();
        let len = text.len();
        self.hits.push(Hit {
            owner: Owner::Path(id),
            id,
            text: text.into(),
            area,
            cells: vec![Some(0..len); area.width as usize],
            strict: false,
            next: Some(id),
            whole: true,
        });
    }
    pub(crate) fn next_line(&mut self, next: Option<usize>) {
        if let Some(hit) = self.hits.last_mut() {
            hit.next = next;
        }
    }
    pub(crate) fn mask(&mut self, area: Rect) {
        for hit in &mut self.hits {
            if hit.area.y < area.y || hit.area.y >= area.bottom() {
                continue;
            }
            for x in area.x.max(hit.area.x)..area.right().min(hit.area.right()) {
                hit.cells[(x - hit.area.x) as usize] = None;
            }
        }
    }
    fn point(&self, x: u16, y: u16, owner: Option<Owner>) -> Option<Point> {
        let (index, hit) = self.hits.iter().enumerate().find(|(_, h)| {
            h.area.y == y
                && owner.is_none_or(|o| h.owner == o)
                && (owner.is_some() || h.area.contains((x, y).into()))
        })?;
        let x = x.clamp(hit.area.x, hit.area.right().saturating_sub(1));
        let bytes = hit.cells.get((x - hit.area.x) as usize)?.clone()?;
        Some(Point { hit: index, bytes })
    }
}
#[derive(Clone)]
struct Point {
    hit: usize,
    bytes: Range<usize>,
}
#[derive(PartialEq, Eq)]
pub(crate) struct ClickStamp {
    stack: u64,
    generation: u64,
    projection: u64,
    ci: u64,
    local: u64,
    local_rows: usize,
    list: Vec<(u64, String)>,
}
pub(crate) fn click_stamp(app: &App) -> ClickStamp {
    ClickStamp {
        stack: app.stack.serial,
        generation: app.generation,
        projection: app.projection_generation,
        ci: app.ci.revision,
        local: app.local.id,
        local_rows: if let Some(crate::reading::Pane::Document(doc)) = &app.local.pane {
            doc.rows.as_ptr() as usize
        } else {
            0
        },
        list: app
            .prs
            .iter()
            .map(|p| (p.number, p.head_sha.clone()))
            .collect(),
    }
}
struct Snapshot {
    buffer: Buffer,
    map: Map,
    geometry: Geometry,
    stamp: ClickStamp,
}
struct Frozen {
    snapshot: Snapshot,
    anchor: Option<Point>,
    end: Option<Point>,
    screen: bool,
    dragged: bool,
    press: Option<MouseEvent>,
    notice: String,
    side_locked: bool,
    /// A new press in an established selection; true when outside its highlight.
    /// A drag consumes this candidate and starts a fresh selection instead.
    click_away: Option<bool>,
}
impl Frozen {
    fn selected_at(&self, x: u16, y: u16) -> bool {
        let Some((a, b)) = self.anchor.as_ref().zip(self.end.as_ref()) else {
            return false;
        };
        let (a, b) = if (a.hit, a.bytes.start) <= (b.hit, b.bytes.start) {
            (a, b)
        } else {
            (b, a)
        };
        let owner = self.snapshot.map.hits[a.hit].owner;
        self.snapshot
            .map
            .hits
            .iter()
            .enumerate()
            .take(b.hit + 1)
            .skip(a.hit)
            .any(|(i, hit)| {
                if hit.owner != owner || !hit.area.contains((x, y).into()) {
                    return false;
                }
                let start = if i == a.hit { a.bytes.start } else { 0 };
                let end = if i == b.hit {
                    b.bytes.end
                } else {
                    hit.text.len()
                };
                hit.cells[(x - hit.area.x) as usize]
                    .as_ref()
                    .is_some_and(|r| hit.whole || (r.start < end && r.end > start))
            })
    }
}
struct ControlPress {
    event: MouseEvent,
    geometry: Geometry,
    stamp: ClickStamp,
    dragged: bool,
}
struct Piece {
    id: usize,
    text: Arc<str>,
    range: Range<usize>,
    next: Option<usize>,
}
#[derive(Default)]
pub struct State {
    pub(crate) painting: Map,
    screen_requested: bool,
    control_press: Option<ControlPress>,
    latest: Option<Snapshot>,
    frozen: Option<Frozen>,
    pub clipboard: Option<String>,
}
impl State {
    pub fn active(&self) -> bool {
        self.frozen.is_some()
    }
    pub fn clear(&mut self) {
        self.frozen = None;
        self.latest = None;
        self.screen_requested = false;
        self.control_press = None;
    }
    pub fn clipboard_result(&mut self, result: std::io::Result<()>) {
        if let Some(f) = &mut self.frozen {
            f.notice = if result.is_ok() {
                "Clipboard request sent · Esc return".into()
            } else {
                "Clipboard write failed · y retry · Esc return".into()
            };
        }
    }
    pub(crate) fn capture(
        &mut self,
        buffer: Buffer,
        map: Map,
        geometry: Geometry,
        stamp: ClickStamp,
    ) {
        self.latest = Some(Snapshot {
            buffer,
            map,
            geometry,
            stamp,
        });
        if self.screen_requested {
            self.screen_requested = false;
            self.screen();
        }
    }
    fn screen(&mut self) {
        let Some(mut snapshot) = self.latest.take() else {
            self.screen_requested = true;
            return;
        };
        snapshot.map = literal_map(&snapshot.buffer);
        self.frozen = Some(Frozen {
            snapshot,
            anchor: None,
            end: None,
            screen: true,
            dragged: false,
            press: None,
            notice: String::new(),
            side_locked: false,
            click_away: None,
        });
    }
    pub fn selected_text(&self) -> Result<String, &'static str> {
        let f = self.frozen.as_ref().ok_or("Drag to select text first")?;
        let (a, b) = f
            .anchor
            .as_ref()
            .zip(f.end.as_ref())
            .ok_or("Drag to select text first")?;
        let (a, b) = if (a.hit, a.bytes.start) <= (b.hit, b.bytes.start) {
            (a, b)
        } else {
            (b, a)
        };
        let first = &f.snapshot.map.hits[a.hit];
        if first.whole {
            return Ok(first.text.to_string());
        }
        let mut lines: Vec<Piece> = Vec::new();
        for (i, hit) in f
            .snapshot
            .map
            .hits
            .iter()
            .enumerate()
            .take(b.hit + 1)
            .skip(a.hit)
        {
            if hit.owner != first.owner {
                continue;
            }
            let start = if i == a.hit { a.bytes.start } else { 0 };
            let end = if i == b.hit {
                b.bytes.end
            } else {
                hit.text.len()
            };
            if let Some(piece) = lines.last_mut()
                && piece.id == hit.id
            {
                if piece.text.as_ref() != hit.text.as_ref() {
                    return Err("Source changed; select again");
                }
                piece.range.end = end;
            } else {
                if first.strict && lines.last().is_some_and(|p| p.next != Some(hit.id)) {
                    return Err("Selection crosses omitted lines; select one continuous block");
                }
                lines.push(Piece {
                    id: hit.id,
                    text: hit.text.clone(),
                    range: start..end,
                    next: hit.next,
                });
            }
        }
        let size =
            lines.iter().map(|p| p.range.len()).sum::<usize>() + lines.len().saturating_sub(1);
        if size > COPY_LIMIT {
            return Err("Selection exceeds 64 KiB; select a smaller block");
        }
        let result = lines
            .iter()
            .map(|p| &p.text[p.range.clone()])
            .collect::<Vec<_>>()
            .join("\n");
        if result.is_empty() {
            return Err("Selection is empty");
        }
        Ok(result)
    }
    pub(crate) fn render(
        &mut self,
        frame: &mut ratatui::Frame,
        theme: &crate::theme::Theme,
    ) -> Option<Geometry> {
        let f = self.frozen.as_ref()?;
        if frame.area() != f.snapshot.buffer.area {
            self.clear();
            return None;
        }
        *frame.buffer_mut() = f.snapshot.buffer.clone();
        if !f.dragged && !f.screen {
            return Some(f.snapshot.geometry);
        }
        if let Some((a, b)) = f.anchor.as_ref().zip(f.end.as_ref()) {
            let (a, b) = if (a.hit, a.bytes.start) <= (b.hit, b.bytes.start) {
                (a, b)
            } else {
                (b, a)
            };
            let owner = f.snapshot.map.hits[a.hit].owner;
            for (i, hit) in f
                .snapshot
                .map
                .hits
                .iter()
                .enumerate()
                .take(b.hit + 1)
                .skip(a.hit)
            {
                if hit.owner != owner {
                    continue;
                }
                let start = if i == a.hit { a.bytes.start } else { 0 };
                let end = if i == b.hit {
                    b.bytes.end
                } else {
                    hit.text.len()
                };
                for (x, range) in hit.cells.iter().enumerate() {
                    if range
                        .as_ref()
                        .is_some_and(|r| hit.whole || (r.start < end && r.end > start))
                    {
                        frame.buffer_mut()[(hit.area.x + x as u16, hit.area.y)].set_style(
                            Style::default()
                                .fg(rgb(theme.bg))
                                .bg(rgb(theme.fg))
                                .add_modifier(Modifier::BOLD),
                        );
                    }
                }
            }
        }
        let title = if !f.notice.is_empty() {
            f.notice.as_str()
        } else if f.screen {
            "SCREEN SELECT · drag · y copy · Esc return"
        } else if f
            .anchor
            .as_ref()
            .is_some_and(|p| f.snapshot.map.hits[p.hit].whole)
        {
            "PATH SELECT · y full path · Esc return"
        } else {
            "TEXT SELECT · y copy · Esc return"
        };
        let area = frame.area();
        frame.buffer_mut().set_stringn(
            area.x,
            area.bottom() - 1,
            " ".repeat(area.width as usize),
            area.width as usize,
            Style::default().fg(rgb(theme.bg)).bg(rgb(theme.fg)),
        );
        frame.buffer_mut().set_line(
            area.x,
            area.bottom() - 1,
            &Line::styled(
                title,
                Style::default()
                    .fg(rgb(theme.bg))
                    .bg(rgb(theme.fg))
                    .add_modifier(Modifier::BOLD),
            ),
            area.width,
        );
        Some(f.snapshot.geometry)
    }
}
pub(crate) fn available(app: &App) -> bool {
    !app.input_suspended
        && app.navigation.dialog.is_none()
        && !app.stack.popup
        && app.editor.is_none()
        && !app.conversation.active()
        && app.review_dialog.is_none()
        && app.web_summary.dialog.is_none()
        && app.search.is_none()
        && (app.local.pane.is_none()
            || matches!(app.local.pane, Some(crate::reading::Pane::Document(_))))
        && app.theme_picker.is_none()
        && app.menu.is_none()
        && !app.help
        && app.diagnostics.is_none()
}
pub(crate) fn key(app: &mut App, key: KeyEvent) -> bool {
    app.selection.control_press = None;
    let toggle = key.code == KeyCode::Char('y') && key.modifiers == KeyModifiers::CONTROL;
    if app.selection.active() {
        match key.code {
            KeyCode::Esc => app.selection.clear(),
            KeyCode::Char('y') if key.modifiers.is_empty() => {
                let result = app.selection.selected_text();
                let notice = match result {
                    Ok(text) => {
                        app.selection.clipboard = Some(text);
                        "Clipboard request queued · Esc return".into()
                    }
                    Err(message) => message.into(),
                };
                if let Some(f) = &mut app.selection.frozen {
                    f.notice = notice;
                }
            }
            _ if toggle => app.selection.clear(),
            _ => {}
        }
        return true;
    }
    if !toggle {
        return false;
    }
    if !available(app) {
        // Never let the screen-selection shortcut approve an unrelated modal.
        // Editable text retains its own Ctrl+y behavior.
        return app.review_dialog.is_some()
            || app.conversation.dialog.is_some()
            || app.web_summary.dialog.is_some();
    }
    app.selection.screen();
    true
}
fn literal_map(buffer: &Buffer) -> Map {
    let mut map = Map::default();
    let area = buffer.area;
    // The last physical row is the mode bar, never hidden original content.
    for y in area.y..area.bottom().saturating_sub(1) {
        let mut text = String::new();
        let mut x = area.x;
        while x < area.right() {
            let s = buffer[(x, y)].symbol();
            text.push_str(s);
            x = x.saturating_add(s.width().max(1) as u16);
        }
        let n = text.len();
        map.line(
            Owner::Screen,
            y as usize,
            text.into(),
            0..n,
            "",
            Rect::new(area.x, y, area.width, 1),
            0,
            false,
            true,
        );
    }
    map
}
/// Native gesture adapter: legacy mouse() remains the ordinary click action.
/// No click action is committed until a non-drag release.
pub fn mouse(app: &mut App, geometry: Geometry, event: MouseEvent) -> Option<crate::app::Effect> {
    if let Some(press) = &mut app.selection.control_press {
        match event.kind {
            MouseEventKind::Drag(MouseButton::Left) => press.dragged = true,
            MouseEventKind::Up(MouseButton::Left) => {
                let press = app.selection.control_press.take().unwrap();
                if !press.dragged
                    && press.event.column == event.column
                    && press.event.row == event.row
                    && press.stamp == click_stamp(app)
                    && press.geometry == geometry
                {
                    return crate::ui::mouse(app, press.geometry, press.event);
                }
            }
            _ => {}
        }
        return None;
    }
    let confirmation = app.review_dialog.is_some()
        || app.navigation.dialog.is_some()
        || app.stack.popup
        || app.conversation.dialog.is_some()
        || app.web_summary.dialog.is_some();
    if confirmation && event.kind == MouseEventKind::Down(MouseButton::Left) {
        app.selection.control_press = Some(ControlPress {
            event,
            geometry,
            stamp: click_stamp(app),
            dragged: false,
        });
        return None;
    }
    if let Some(f) = &mut app.selection.frozen {
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) if f.screen || f.dragged => {
                f.click_away = Some(!f.selected_at(event.column, event.row));
                f.press = Some(event);
                f.notice.clear();
                f.side_locked = false;
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if f.click_away.take().is_some()
                    && let Some(press) = f.press
                {
                    f.anchor = f.snapshot.map.point(press.column, press.row, None);
                    f.end = f.anchor.clone();
                }
                f.dragged = true;
                if f.anchor.is_none() {
                    f.notice = if f.press.is_some_and(|p| {
                        f.snapshot
                            .map
                            .blocked
                            .iter()
                            .any(|r| r.contains((p.column, p.row).into()))
                    }) {
                        "Text exceeds selection budget · Esc return"
                    } else {
                        "No selectable text here · Esc return"
                    }
                    .into();
                }
                // Unified context is valid on both sides. A deliberate drag into
                // an added/removed row disambiguates an unchanged starting row.
                if !f.side_locked
                    && let Some(candidate) = f.snapshot.map.point(event.column, event.row, None)
                    && let Some(anchor) = &f.anchor
                {
                    let source = &f.snapshot.map.hits[anchor.hit];
                    let target = &f.snapshot.map.hits[candidate.hit];
                    let ambiguous = f.snapshot.map.hits.iter().any(|h| {
                        h.owner != target.owner && h.area == target.area && h.text == target.text
                    });
                    if !ambiguous
                        && matches!((source.owner,target.owner),(Owner::Source(a,_),Owner::Source(b,_)) if a==b)
                    {
                        f.side_locked = true;
                    }
                    if !ambiguous
                        && matches!((source.owner,target.owner),(Owner::Source(a,_),Owner::Source(b,_)) if a==b)
                        && source.owner != target.owner
                        && let Some((index, _)) =
                            f.snapshot.map.hits.iter().enumerate().find(|(_, h)| {
                                h.owner == target.owner
                                    && h.area == source.area
                                    && h.text == source.text
                            })
                    {
                        f.anchor = Some(Point {
                            hit: index,
                            bytes: anchor.bytes.clone(),
                        });
                    }
                }
                if let Some(anchor) = &f.anchor {
                    let owner = f.snapshot.map.hits[anchor.hit].owner;
                    if let Some(end) = f.snapshot.map.point(event.column, event.row, Some(owner)) {
                        f.end = Some(end);
                    }
                }
            }
            MouseEventKind::Up(MouseButton::Left)
                if f.click_away == Some(true)
                    && f.press
                        .is_some_and(|p| p.column == event.column && p.row == event.row) =>
            {
                // Dismiss only. Never replay a click against a frozen or now
                // replaced control, even when background work changed the view.
                app.selection.clear();
            }
            MouseEventKind::Up(MouseButton::Left) if !f.screen && !f.dragged => {
                let f = app.selection.frozen.take().unwrap();
                if !available(app) || f.snapshot.stamp != click_stamp(app) {
                    app.status = "Content changed during click; click again".into();
                    return None;
                }
                if let Some(press) = f.press
                    && press.column == event.column
                    && press.row == event.row
                {
                    let effect = crate::ui::mouse(app, f.snapshot.geometry, press);
                    let released = crate::ui::mouse(app, f.snapshot.geometry, event);
                    return effect.or(released);
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                f.press = None;
                f.click_away = None;
            }
            _ => {}
        }
        return None;
    }
    let text_start = app
        .selection
        .latest
        .as_ref()
        .and_then(|s| s.map.point(event.column, event.row, None))
        .is_some_and(|p| !p.bytes.is_empty());
    let resize = app.resizing_sidebar
        || (app.page == crate::app::Page::Review
            && !text_start
            && event.column.abs_diff(geometry.divider) <= 1
            && event.row >= geometry.sidebar.y
            && event.row < geometry.sidebar.bottom());
    if available(app)
        && event.kind == MouseEventKind::Down(MouseButton::Left)
        && !resize
        && let Some(snapshot) = app.selection.latest.take()
    {
        let anchor = snapshot.map.point(event.column, event.row, None);
        app.selection.frozen = Some(Frozen {
            snapshot,
            end: anchor.clone(),
            anchor,
            screen: false,
            dragged: false,
            press: Some(event),
            notice: String::new(),
            side_locked: false,
            click_away: None,
        });
        return None;
    }
    crate::ui::mouse(app, geometry, event)
}
/// Write-only, fixed-destination OSC52. No shell, clipboard read, or passthrough.
pub fn write_clipboard(writer: &mut impl std::io::Write, text: &str) -> std::io::Result<()> {
    if text.is_empty() || text.len() > COPY_LIMIT {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "clipboard payload outside 1..=64 KiB",
        ));
    }
    crossterm::execute!(
        writer,
        crossterm::clipboard::CopyToClipboard::to_clipboard_from(text)
    )
}

#[cfg(test)]
#[path = "../tests/unit/selection.rs"]
mod tests;
