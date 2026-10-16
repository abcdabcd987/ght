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
