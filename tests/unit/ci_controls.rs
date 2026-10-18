use super::*;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

fn draw_controls(app: &mut App, terminal: &mut Terminal<TestBackend>) -> crate::ui::Geometry {
    let mut geometry = Default::default();
    terminal
        .draw(|f| geometry = crate::ui::draw(f, app))
        .unwrap();
    geometry
}

fn control(geometry: &crate::ui::Geometry, code: KeyCode) -> Option<ratatui::layout::Rect> {
    geometry
        .shortcuts
        .iter()
        .flatten()
        .find(|hit| hit.key.code == code)
        .map(|hit| hit.area)
}

fn point(kind: MouseEventKind, area: ratatui::layout::Rect) -> MouseEvent {
    MouseEvent {
        kind,
        column: area.x,
        row: area.y,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn ci_controls_hover_without_navigation_and_stale_hits_never_change_the_new_target() {
    for theme in ["github-light", "github-dark-default"] {
        for width in [55, 180] {
            let (_dir, mut app) = fixture();
            app.theme_index = crate::theme::resolve(&app.themes, theme).unwrap();
            app.open_ci(None).unwrap();
            settle(&mut app);
            let job = app.ci.detail.as_ref().unwrap().jobs[0].key;
            app.ci.select_job(Some(job));
            app.ci.view.as_mut().unwrap().tree_focus = false;
            let mut terminal = Terminal::new(TestBackend::new(width, 36)).unwrap();
            draw_controls(&mut app, &mut terminal);
            press(&mut app, KeyCode::Char('n'));
            let geometry = draw_controls(&mut app, &mut terminal);
            let hit = control(&geometry, KeyCode::Char(' ')).expect("local toggle is visible");
            let before = terminal.backend().buffer()[(hit.x, hit.y)].clone();
            let selected = app.ci.view.as_ref().unwrap().selected_group;
            let groups = app.ci.view.as_ref().unwrap().groups.clone();
            assert!(
                crate::ui::mouse(&mut app, geometry, point(MouseEventKind::Moved, hit)).is_none()
            );
            let geometry = draw_controls(&mut app, &mut terminal);
            let after = &terminal.backend().buffer()[(hit.x, hit.y)];
            assert_ne!((before.fg, before.bg), (after.fg, after.bg));
            assert_eq!(app.ci.view.as_ref().unwrap().selected_group, selected);
            assert_eq!(app.ci.view.as_ref().unwrap().groups, groups);

            // Keyboard navigation before another paint invalidates the old Space
            // button, even when it did not increment the CI data revision.
            press(&mut app, KeyCode::Char('n'));
            let groups = app.ci.view.as_ref().unwrap().groups.clone();
            crate::ui::mouse(
                &mut app,
                geometry,
                point(MouseEventKind::Down(MouseButton::Left), hit),
            );
            assert_eq!(app.ci.view.as_ref().unwrap().groups, groups);
            let fresh = draw_controls(&mut app, &mut terminal);
            let hit = control(&fresh, KeyCode::Char(' ')).unwrap();
            let view = app.ci.view.as_ref().unwrap();
            let selected = view.selected_group.unwrap();
            let mut expected = groups.clone();
            expected.insert(
                selected,
                !view
                    .groups
                    .get(&selected)
                    .copied()
                    .unwrap_or(view.groups_default_open),
            );
            crate::ui::mouse(
                &mut app,
                fresh,
                point(MouseEventKind::Down(MouseButton::Left), hit),
            );
            assert_eq!(app.ci.view.as_ref().unwrap().groups, expected);

            let geometry = draw_controls(&mut app, &mut terminal);
            app.ci.view.as_mut().unwrap().tree_focus = true;
            let tree = app.ci.tree.selected;
            let runs = app.ci.tree.open_runs.clone();
            let attempts = app.ci.tree.open_attempts.clone();
            let groups = app.ci.view.as_ref().unwrap().groups.clone();
            crate::ui::mouse(
                &mut app,
                geometry,
                point(MouseEventKind::Down(MouseButton::Left), hit),
            );
            assert_eq!(app.ci.tree.selected, tree);
            assert_eq!(app.ci.tree.open_runs, runs);
            assert_eq!(app.ci.tree.open_attempts, attempts);
            assert_eq!(app.ci.view.as_ref().unwrap().groups, groups);
            let geometry = draw_controls(&mut app, &mut terminal);
            assert!(
                control(&geometry, KeyCode::Char(' ')).is_none(),
                "content footer never advertises a toggle that would act on the tree"
            );
        }
    }
}

#[test]
fn ci_help_owns_keys_and_mouse_and_its_old_background_never_becomes_actionable() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    press(&mut app, KeyCode::Char('?'));
    assert!(app.help);
    let geometry = draw_controls(&mut app, &mut terminal);
    assert!(geometry.ci_owner.is_none());
    let target = geometry.help_tabs[1];
    crate::ui::mouse(
        &mut app,
        geometry,
        point(MouseEventKind::Down(MouseButton::Left), target),
    );
    assert_eq!(app.help_page, 1);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.help_scroll, 1);
    press(&mut app, KeyCode::Esc);
    assert!(!app.help && !app.quit && app.ci.view.is_some());
    let selected = app.ci.tree.selected;
    let runs = app.ci.tree.open_runs.clone();
    let attempts = app.ci.tree.open_attempts.clone();
    crate::ui::mouse(
        &mut app,
        geometry,
        point(MouseEventKind::Down(MouseButton::Left), geometry.ci_tree),
    );
    assert_eq!(app.ci.tree.selected, selected);
    assert_eq!(app.ci.tree.open_runs, runs);
    assert_eq!(app.ci.tree.open_attempts, attempts);
}

#[test]
fn ci_attempt_buttons_are_enabled_only_when_the_attempt_exists() {
    let (_dir, mut app) = fixture();
    app.open_ci(None).unwrap();
    settle(&mut app);
    let mut terminal = Terminal::new(TestBackend::new(180, 36)).unwrap();
    let geometry = draw_controls(&mut app, &mut terminal);
    assert!(control(&geometry, KeyCode::Char('}')).is_none());
    let previous = control(&geometry, KeyCode::Char('{')).unwrap();
    let old = app.ci.view.as_ref().unwrap().run.unwrap();
    crate::ui::mouse(
        &mut app,
        geometry,
        point(MouseEventKind::Down(MouseButton::Left), previous),
    );
    assert_eq!(
        app.ci.view.as_ref().unwrap().run.unwrap().attempt,
        old.attempt - 1
    );
    let geometry = draw_controls(&mut app, &mut terminal);
    assert!(control(&geometry, KeyCode::Char('{')).is_none());
    assert!(control(&geometry, KeyCode::Char('}')).is_some());
}
