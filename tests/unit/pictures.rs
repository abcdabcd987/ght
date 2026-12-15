use super::*;
use crate::{app::Response, demo, domain::Target, drafts::DraftStore, navigation::Opened};
use ratatui::{Terminal, backend::TestBackend};
use std::time::{Duration, Instant};

fn fixture() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let repo: Repo = "example/demo".parse().unwrap();
    let store = DraftStore::new(dir.path().join("state")).unwrap();
    let mut app = App::new(repo.clone(), "demo".into(), true, store);
    app.pictures.enabled = true;
    app.receive(0, Ok(Response::Loaded(demo::pull_request_at(&repo, 43))));
    (dir, app)
}

fn paint(app: &mut App, gallery: &mut Gallery) -> (Geometry, String) {
    let mut terminal = Terminal::new(TestBackend::new(130, 34)).unwrap();
    let mut geo = Geometry::default();
    let rendered = terminal
        .draw(|frame| {
            geo = ui::draw(frame, app);
            gallery.draw(frame, app, geo);
        })
        .unwrap();
    let cells = rendered.buffer.content.iter().map(|c| c.symbol()).collect();
    (geo, cells)
}

fn settle(app: &App, gallery: &mut Gallery, geo: Geometry, output: &mut Vec<u8>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let changed = gallery.drive(app, geo, output).unwrap();
        if !gallery.is_active() && !changed {
            return;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn gallery_loads_once_clips_hides_for_popups_and_releases_only_its_own_id() {
    let (_dir, mut app) = fixture();
    let mut gallery = Gallery::new("github.com".into());
    let mut output = vec![];
    let (geo, loading) = paint(&mut app, &mut gallery);
    assert!(loading.contains("Loading image"));
    let changes = |app: &App| {
        app.rows
            .iter()
            .position(|r| r.band == Some(Band::Section(Section::Changes)))
            .unwrap()
    };
    let original = changes(&app);
    settle(&app, &mut gallery, geo, &mut output);
    let (_, first) = paint(&mut app, &mut gallery);
    assert!(first.contains("a=T,U=1") && first.contains('\u{10eeee}'));
    assert_eq!(changes(&app), original);
    let id = first
        .split_once("q=2,i=")
        .unwrap()
        .1
        .split(',')
        .next()
        .unwrap();
    assert!(
        app.rows[app.pictures.starts[0] - 1]
            .text
            .contains("Cache read timeline")
    );
    app.content_view.top = app.pictures.starts[0] + 2;
    let (_, clipped) = paint(&mut app, &mut gallery);
    assert!(!clipped.contains("a=T"));
    assert!(clipped.matches('\u{10eeee}').count() > 0);
    assert!(clipped.matches('\u{10eeee}').count() < first.matches('\u{10eeee}').count());
    app.help = true;
    assert!(!paint(&mut app, &mut gallery).1.contains('\u{10eeee}'));
    app.help = false;
    app.prefs.markdown = false;
    app.rebuild_rows();
    let (geo, raw) = paint(&mut app, &mut gallery);
    assert!(!raw.contains('\u{10eeee}'));
    settle(&app, &mut gallery, geo, &mut output);
    assert_eq!(output, format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\").as_bytes());
}

#[test]
fn mixed_descriptions_keep_before_and_after_images_next_to_their_captions() {
    let (_dir, mut app) = fixture();
    app.pr.as_mut().unwrap().summary.body =
        "Before:\n\n<img src='a.svg' alt='Original'>\n\nAfter:\n\n![Updated](b.png)\n\nRelease notes".into();
    app.rebuild_rows();
    let [first, second] = app.pictures.starts[..] else {
        panic!("expected two images")
    };
    assert_eq!(app.rows[first - 1].text.trim(), "Original");
    assert_eq!(app.rows[second - 1].text.trim(), "Updated");
    assert!(
        app.rows[first + HEIGHT as usize..second]
            .iter()
            .any(|r| r.text.contains("After:"))
    );
    assert!(
        app.rows[second + HEIGHT as usize..]
            .iter()
            .any(|r| r.text.contains("Release notes"))
    );
}

#[test]
fn navigation_preserves_capability_and_cannot_reuse_an_old_image() {
    let (_dir, mut app) = fixture();
    let mut gallery = Gallery::new("github.com".into());
    let mut output = vec![];
    let (geo, _) = paint(&mut app, &mut gallery);
    gallery.drive(&app, geo, &mut output).unwrap();
    let mut pr = demo::pull_request_at(&app.repo, 44);
    pr.summary.body = "![Other document](unavailable.svg)".into();
    let target = Target {
        repo: app.repo.clone(),
        pr: Some(44),
        actions: None,
    };
    app.navigation.pending = Some(target.clone());
    app.install_destination(target, Opened::Pr(Box::new(pr)))
        .unwrap();
    settle(&app, &mut gallery, geo, &mut output);
    let (_, failed) = paint(&mut app, &mut gallery);
    assert!(failed.contains("Image unavailable"));
    assert!(!failed.contains('\u{10eeee}'));
    app.pictures.refresh();
    assert!(paint(&mut app, &mut gallery).1.contains("Loading image"));
}

#[test]
fn preview_bounds_rasters_and_refuses_independently_sized_svg_tiles() {
    let fonts = usvg::FontdbResolver::system();
    let mut png = Cursor::new(vec![]);
    DynamicImage::new_rgba8(280, 150)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let (_, kitty) = encode(png.get_ref(), 10, &fonts).unwrap();
    let size = SlicedProtocol::Kitty(kitty).size();
    assert!(size.width <= 10 && size.height <= HEIGHT);
    assert!(encode(b"GIF89a", 20, &fonts).is_none());
    let svg = br##"<svg width="32" height="32" xmlns="http://www.w3.org/2000/svg">
        <defs><pattern id="p" width="128" height="128" patternUnits="userSpaceOnUse">
            <rect width="8" height="8" fill="black"/></pattern></defs>
        <rect width="32" height="32" fill="url(#p)"/></svg>"##;
    assert!(encode(svg, 12, &fonts).is_none());
}
