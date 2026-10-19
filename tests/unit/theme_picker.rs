use super::*;
use crate::{demo, drafts::DraftStore};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};
use std::collections::BTreeSet;

fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(demo::pull_request())));
    (dir, app)
}
fn press(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn render(terminal: &mut Terminal<TestBackend>, app: &mut App) -> Geometry {
    let mut geometry = Geometry::default();
    terminal.draw(|f| geometry = draw(f, app)).unwrap();
    geometry
}
fn pointer(app: &mut App, geometry: Geometry, area: Rect, kind: MouseEventKind) {
    assert!(
        mouse(
            app,
            geometry,
            MouseEvent {
                kind,
                column: area.x,
                row: area.y,
                modifiers: KeyModifiers::NONE,
            }
        )
        .is_none()
    );
}
fn picker_text(terminal: &Terminal<TestBackend>, area: Rect) -> String {
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_catalog_theme_opens_without_changing_brightness_or_selection() {
    let (_dir, mut app) = fixture();
    for index in 0..app.themes.len() {
        app.theme_index = index;
        let appearance = app.theme().appearance.clone();
        press(&mut app, KeyCode::Char('t'));
        let picker = app.theme_picker.as_ref().unwrap();
        assert_eq!(picker.initial, index);
        assert_eq!(picker.selected, index);
        assert!(
            picker
                .indices(&app.themes)
                .iter()
                .all(|i| app.themes[*i].appearance == appearance)
        );
        assert_eq!(app.theme_index, index);
        press(&mut app, KeyCode::Esc);
    }
}

#[test]
fn vertical_navigation_wraps_through_all_and_only_the_current_brightness_group() {
    let (_dir, mut app) = fixture();
    press(&mut app, KeyCode::Char('d'));
    let anchor = app.current_anchor().cloned();
    press(&mut app, KeyCode::Char('t'));
    for (arrow, appearance, count) in [(KeyCode::Left, "light", 21), (KeyCode::Right, "dark", 44)] {
        press(&mut app, arrow);
        let initial = app.theme_index;
        for movement in [
            KeyCode::Down,
            KeyCode::Up,
            KeyCode::Char('j'),
            KeyCode::Char('k'),
        ] {
            let mut seen = BTreeSet::new();
            for _ in 0..count {
                press(&mut app, movement);
                assert_eq!(app.theme().appearance, appearance);
                assert_eq!(app.current_anchor(), anchor.as_ref());
                seen.insert(app.theme_index);
            }
            assert_eq!(seen.len(), count);
            assert_eq!(app.theme_index, initial);
        }
        press(&mut app, KeyCode::End);
        let indices = app.theme_picker.as_ref().unwrap().indices(&app.themes);
        assert_eq!(app.theme_index, *indices.last().unwrap());
        press(&mut app, KeyCode::Home);
        assert_eq!(app.theme_index, indices[0]);
    }
}

#[test]
fn section_switches_remember_each_preview_and_escape_restores_original() {
    let (_dir, mut app) = fixture();
    let original = app.theme_index;
    let preference = app.prefs.theme.clone();
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);
    let dark = app.theme_index;
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Down);
    let light = app.theme_index;
    press(&mut app, KeyCode::Right);
    assert_eq!(app.theme_index, dark);
    press(&mut app, KeyCode::Right);
    assert_eq!(
        app.theme_index, dark,
        "right at Dark must not wrap to Light"
    );
    press(&mut app, KeyCode::Left);
    assert_eq!(app.theme_index, light);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.theme_index, light);
    assert_eq!(app.prefs.theme, preference, "preview must not save");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.theme_index, original);
    assert_eq!(app.prefs.theme, preference);
    assert!(app.theme_picker.is_none());
}

#[test]
fn enter_saves_selected_group_theme_and_restart_opens_that_group() {
    let (dir, mut app) = fixture();
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::End);
    let chosen = app.theme().id.clone();
    press(&mut app, KeyCode::Enter);
    assert!(app.theme_picker.is_none());
    assert_eq!(app.prefs.theme, chosen);
    let root = dir.path().join("state");
    drop(app);
    let mut reopened = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(root).unwrap(),
    );
    assert_eq!(reopened.theme().id, chosen);
    press(&mut reopened, KeyCode::Char('t'));
    assert_eq!(
        reopened
            .theme_picker
            .as_ref()
            .unwrap()
            .section(&reopened.themes),
        ThemeSection::Light
    );
}

#[test]
fn compact_picker_renders_grouped_rows_and_mouse_matches_keyboard() {
    for (width, height) in [(55, 12), (80, 24), (150, 36)] {
        let (_dir, mut app) = fixture();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        press(&mut app, KeyCode::Char('t'));
        let g = render(&mut terminal, &mut app);
        pointer(
            &mut app,
            g,
            g.theme_tabs[0],
            MouseEventKind::Down(MouseButton::Left),
        );
        assert_eq!(app.theme().appearance, "light");
        let g = render(&mut terminal, &mut app);
        let text = picker_text(&terminal, g.theme_picker);
        assert!(text.contains("Light (21)") && text.contains("Dark (44)"));
        assert!(text.contains("Enter") && text.contains("Esc"));
        let selected = terminal.backend().buffer()[(g.theme_tabs[0].x, g.theme_tabs[0].y)].clone();
        assert_eq!(selected.symbol(), "›");
        assert!(selected.modifier.contains(Modifier::BOLD));
        let hits: Vec<_> = g.theme_items.iter().flatten().copied().collect();
        assert!(
            hits.iter()
                .all(|(_, i)| app.themes[*i].appearance == "light")
        );
        let (hit, index) = *hits.last().unwrap();
        pointer(&mut app, g, hit, MouseEventKind::Down(MouseButton::Left));
        assert_eq!(app.theme_index, index);
        assert!(
            app.theme_picker.is_some(),
            "click previews without committing"
        );
        for _ in 0..23 {
            let g = render(&mut terminal, &mut app);
            pointer(&mut app, g, g.theme_picker, MouseEventKind::ScrollDown);
            assert_eq!(app.theme().appearance, "light");
        }
        let g = render(&mut terminal, &mut app);
        pointer(
            &mut app,
            g,
            g.theme_tabs[1],
            MouseEventKind::Down(MouseButton::Left),
        );
        assert_eq!(app.theme().appearance, "dark");
        press(&mut app, KeyCode::End);
        let g = render(&mut terminal, &mut app);
        assert!(picker_text(&terminal, g.theme_picker).contains(&app.theme().id));
        assert!(
            g.theme_items
                .iter()
                .flatten()
                .any(|(_, i)| *i == app.theme_index)
        );
    }
}

#[test]
fn clicking_visible_theme_keeps_its_row_and_section_switch_restores_viewport() {
    for (width, height) in [(55, 12), (80, 24), (150, 36)] {
        let (_dir, mut app) = fixture();
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        press(&mut app, KeyCode::Char('t'));
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::End);
        let scrolled = render(&mut terminal, &mut app);
        let (hit, index) = scrolled.theme_items[1].unwrap();
        let indices = app.theme_picker.as_ref().unwrap().indices(&app.themes);
        assert_ne!(scrolled.theme_items[0].unwrap().1, indices[0]);
        pointer(
            &mut app,
            scrolled,
            hit,
            MouseEventKind::Down(MouseButton::Left),
        );
        let clicked = render(&mut terminal, &mut app);
        assert_eq!(app.theme_index, index);
        assert_eq!(clicked.theme_items, scrolled.theme_items);

        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::End);
        let light = render(&mut terminal, &mut app);
        press(&mut app, KeyCode::Right);
        let restored = render(&mut terminal, &mut app);
        assert_eq!(app.theme_index, index);
        assert_eq!(restored.theme_items, clicked.theme_items);
        press(&mut app, KeyCode::Left);
        let restored = render(&mut terminal, &mut app);
        assert_eq!(restored.theme_items, light.theme_items);
    }
}

#[test]
fn stale_or_outside_mouse_rows_cannot_cross_brightness_sections() {
    let (_dir, mut app) = fixture();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    press(&mut app, KeyCode::Char('t'));
    let dark = render(&mut terminal, &mut app);
    let (hit, index) = dark.theme_items.iter().flatten().next().copied().unwrap();
    press(&mut app, KeyCode::Left);
    let current = app.theme_index;
    pointer(&mut app, dark, hit, MouseEventKind::Down(MouseButton::Left));
    assert_eq!(app.theme_index, current);
    app.preview_theme(index);
    assert_eq!(app.theme_index, current);
    let g = render(&mut terminal, &mut app);
    pointer(
        &mut app,
        g,
        Rect::new(79, 23, 1, 1),
        MouseEventKind::ScrollDown,
    );
    assert_eq!(app.theme_index, current);
}
