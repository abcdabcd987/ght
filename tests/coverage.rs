//! Production adapter -> document -> renderer, with small functional API data.
use anyhow::{Result, bail, ensure};
use ght::{
    app::{App, Response},
    domain::{PatchCoverage, PullRequest},
    drafts::DraftStore,
    github::{Api, GitHub},
    ui,
};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};

struct CoverageApi;
impl Api for CoverageApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        ensure!(payload.is_none(), "read-only fixture");
        if endpoint == "repos/owner/repo/pulls/1" {
            return Ok(
                json!({"number":1,"title":"Large PR","head":{"sha":"head"},"base":{"sha":"base"},"body":"","html_url":"https://github.com/owner/repo/pull/1","changed_files":28}),
            );
        }
        if endpoint == "repos/owner/repo/pulls/1/files?per_page=100&page=1" {
            let mut files = vec![
                json!({"filename":"first.rs","status":"added","additions":1,"deletions":0,"patch":"@@ -0,0 +1 @@\n+let visible = true;"}),
            ];
            files.extend((0..27).map(|i| {
                json!({
                    "filename":format!("file{i:02}.cu"),
                    "previous_filename":format!("old{i:02}.cu"),
                    "status": if i < 8 {"renamed"} else {"added"},
                    "additions":if i < 8 {0} else {5000}, "deletions":0
                })
            }));
            return Ok(Value::Array(files));
        }
        bail!("endpoint not modeled: {endpoint}")
    }
}
fn fixture() -> (tempfile::TempDir, App, PullRequest) {
    let repo: ght::domain::Repo = "owner/repo".parse().unwrap();
    let github = GitHub::with_api(repo.clone(), CoverageApi);
    let pr = github.load_diff(github.read_header(1).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        repo,
        "test".into(),
        true,
        DraftStore::new(dir.path().into()).unwrap(),
    );
    app.prefs.all_files = true;
    app.receive(0, Ok(Response::Loaded(pr.clone())));
    (dir, app, pr)
}
fn text(t: &Terminal<TestBackend>) -> String {
    t.backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}
#[test]
fn many_missing_patches_have_one_summary_local_explanations_and_no_false_rename_warning() {
    let (_dir, mut app, pr) = fixture();
    assert!(pr.warnings.is_empty());
    assert_eq!(pr.unavailable_files(), 19);
    assert_eq!(pr.files[1].coverage, PatchCoverage::RenameMetadata);
    assert!(pr.coverage_summary().unwrap().contains("+95000 / -0"));
    assert!(pr.coverage_summary().unwrap().contains("8 renames"));
    let first_source = app.rows.iter().position(|r| r.anchor.is_some()).unwrap();
    assert!(
        first_source < 15,
        "missing-file notices must not bury first readable diff"
    );
    for index in 1..pr.files.len() {
        let rows = app
            .rows
            .iter()
            .filter(|r| r.file == Some(index))
            .collect::<Vec<_>>();
        assert!(
            rows.iter()
                .all(|r| r.anchor.is_none() && r.left.is_none() && r.right.is_none())
        );
        let rendered = rows
            .iter()
            .map(|r| r.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if index <= 8 {
            assert!(!rendered.contains("patch unavailable"));
            assert!(rendered.contains("Renamed from:"));
            assert!(rendered.contains("not compared"));
        } else {
            assert!(rendered.contains("! patch unavailable"));
            assert!(rendered.contains("inline commenting disabled"));
        }
    }
    let mut t = Terminal::new(TestBackend::new(160, 48)).unwrap();
    let mut geometry = ui::Geometry::default();
    t.draw(|f| geometry = ui::draw(f, &mut app)).unwrap();
    assert!(text(&t).contains("19 unavailable"));
    for (i, entry) in app.sidebar_entries.iter().enumerate() {
        let Some(index) = entry.file() else { continue };
        let cell = &t.backend().buffer()[(geometry.sidebar.x + 1, geometry.sidebar.y + i as u16)];
        assert_eq!(
            cell.symbol() == "!",
            pr.files[index].coverage.is_unavailable()
        );
    }
}
#[test]
fn missing_file_rows_cannot_open_inline_editor_and_coverage_survives_view_changes() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let (_dir, mut app, _) = fixture();
    let mut t = Terminal::new(TestBackend::new(120, 36)).unwrap();
    for key in ['2', 'f', '1', 'f'] {
        app.key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
        let index = app.rows.iter().position(|r| r.file == Some(9)).unwrap();
        app.cursor = index;
        app.content_view.top = index;
        t.draw(|f| {
            ui::draw(f, &mut app);
        })
        .unwrap();
        app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(app.editor.is_none());
        assert!(text(&t).contains("19 unavailable"));
    }
}
