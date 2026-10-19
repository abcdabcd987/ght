use super::*;

pub(super) fn draw(
    frame: &mut Frame,
    app: &mut App,
    bounds: Rect,
    geometry: &mut Geometry,
    theme: &Theme,
) {
    let Some(picker) = &app.theme_picker else {
        return;
    };
    let area = Rect::new(
        bounds.x + 1,
        bounds.y,
        43.min(bounds.width.saturating_sub(2)),
        14.min(bounds.height),
    );
    geometry.theme_picker = area;
    overlays::surface(frame, bounds, area, theme, false);
    let controls = hints(theme, "`↑``↓` preview  `Enter` save  `Esc` back");
    let panel = overlays::block(" Themes ", theme).title_bottom(controls.clone());
    let inner = panel.inner(area);
    frame.render_widget(panel, area);
    let section = picker.section(&app.themes);
    for (i, group) in ThemeSection::ALL.into_iter().enumerate() {
        let x = inner.x + inner.width * i as u16 / 2;
        let end = inner.x + inner.width * (i + 1) as u16 / 2;
        let tab = Rect::new(x, inner.y, end - x, inner.height.min(1));
        geometry.theme_tabs[i] = tab;
        let count = app
            .themes
            .iter()
            .filter(|t| ThemeSection::of(t) == group)
            .count();
        let selected = section == group;
        let label = Line::from(vec![
            Span::raw(if selected { "› " } else { "  " }),
            key(theme, if i == 0 { "←" } else { "→" }),
            Span::raw(format!(" {} ({count})", group.label())),
        ]);
        frame.render_widget(
            Paragraph::new(label).style(
                Style::default()
                    .fg(rgb(theme.fg))
                    .bg(rgb(if selected {
                        theme.selection
                    } else {
                        theme.panel
                    }))
                    .add_modifier(if selected {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            tab,
        );
        pointer::highlight(frame, app, tab, count > 0);
    }
    let list = Rect::new(
        inner.x,
        inner.y + inner.height.min(1),
        inner.width,
        inner.height.saturating_sub(1),
    );
    let indices = picker.indices(&app.themes);
    let position = indices.iter().position(|i| *i == picker.selected).unwrap();
    let items: Vec<_> = indices
        .iter()
        .map(|i| ListItem::new(app.themes[*i].id.clone()))
        .collect();
    let mut state = ListState::default()
        .with_offset(picker.offset(section))
        .with_selected(Some(position));
    frame.render_stateful_widget(
        List::new(items)
            .style(Style::default().fg(rgb(theme.fg)).bg(rgb(theme.panel)))
            .highlight_style(
                Style::default()
                    .bg(rgb(theme.selection))
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("› "),
        list,
        &mut state,
    );
    for (row, index) in indices
        .iter()
        .skip(state.offset())
        .take(list.height as usize)
        .enumerate()
    {
        let hit = Rect::new(list.x, list.y + row as u16, list.width, 1);
        geometry.theme_items[row] = Some((hit, *index));
        pointer::highlight(frame, app, hit, true);
    }
    pointer::shortcuts(
        frame,
        app,
        geometry,
        &controls,
        Rect::new(inner.x, area.bottom().saturating_sub(1), inner.width, 1),
        0,
        None,
    );
    // Keep visible mouse selections stationary and restore each section's viewport.
    // Ratatui still adjusts the offset when keyboard movement or resizing needs it.
    if let Some(picker) = &mut app.theme_picker {
        picker.remember_offset(section, state.offset());
    }
}
