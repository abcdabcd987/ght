use super::*;
#[test]
fn every_hunk_palette_is_present_and_true_color() {
    let themes = catalog();
    assert_eq!(themes.len(), 65);
    let mut ids = std::collections::BTreeSet::new();
    for theme in &themes {
        assert!(ids.insert(&theme.id));
        assert!(matches!(rgb(theme.bg), Color::Rgb(..)));
        assert!(matches!(theme.appearance.as_str(), "light" | "dark"));
    }
    assert_eq!(
        resolve(&themes, "paper").unwrap(),
        resolve(&themes, "github-light-default").unwrap()
    );
    assert!(resolve(&themes, "not-a-theme").is_err());
}

#[test]
fn cursor_surfaces_and_separators_are_distinct_and_syntax_uses_actual_backgrounds() {
    let palettes = catalog();
    let light = &palettes[resolve(&palettes, "github-light").unwrap()];
    assert_eq!(light.cursor(light.bg), [211, 212, 213]);
    assert_ne!(light.cursor(light.bg), light.gap);
    assert_ne!(light.cursor(light.added_bg), light.cursor(light.removed_bg));
    assert!(contrast(light.separator(), light.bg) > contrast(light.border, light.bg));
    let mut colors = PaintColors::default();
    for palette in &palettes {
        for color in [
            [227, 98, 9],
            [110, 120, 130],
            [0, 100, 200],
            [200, 200, 200],
        ] {
            for base in [
                palette.bg,
                palette.added_bg,
                palette.removed_bg,
                palette.added_emphasis,
                palette.removed_emphasis,
            ] {
                for bg in [base, palette.cursor(base)] {
                    let painted = colors.foreground(palette, rgb(color), rgb(bg));
                    let Color::Rgb(r, g, b) = painted else {
                        panic!()
                    };
                    assert!(
                        contrast([r, g, b], bg) >= 3.0,
                        "{} {color:?} {bg:?}",
                        palette.id
                    );
                    if contrast(color, bg) >= 3.0 {
                        assert_eq!(painted, rgb(color), "retain already-readable original hues");
                    }
                    assert_eq!(painted, colors.foreground(palette, rgb(color), rgb(bg)));
                }
            }
        }
    }
    // Hunk's orange stays orange on its ordinary source background; a cursor
    // correction cannot pollute that cache entry or another palette.
    assert_eq!(
        colors.foreground(light, rgb([227, 98, 9]), rgb(light.bg)),
        rgb([227, 98, 9])
    );
    colors.foreground(light, rgb([227, 98, 9]), rgb(light.cursor(light.added_bg)));
    assert_eq!(
        colors.foreground(light, rgb([227, 98, 9]), rgb(light.bg)),
        rgb([227, 98, 9])
    );
}
