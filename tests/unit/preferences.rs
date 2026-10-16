use super::*;
#[test]
fn real_preferences_roundtrip_and_corruption_is_not_discarded() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = Preferences {
        layout: DiffLayout::Split,
        all_files: true,
        theme: "nord".into(),
        ..Default::default()
    };
    prefs.save(dir.path()).unwrap();
    let loaded = Preferences::load(dir.path()).unwrap();
    assert_eq!(loaded.layout, DiffLayout::Split);
    assert!(loaded.all_files);
    assert_eq!(loaded.theme, "nord");
    fs::write(dir.path().join("view.json"), b"bad").unwrap();
    assert!(Preferences::load(dir.path()).is_err());
    assert_eq!(fs::read(dir.path().join("view.json")).unwrap(), b"bad");
}
