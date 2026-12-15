use super::*;
use crate::github::{Api, GitHub};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};
use std::cell::Cell;

struct ThreadApi {
    thread: Value,
    final_head: String,
    final_base: String,
    malformed_page: bool,
    duplicate_node: bool,
    pages: usize,
    change_page: Option<usize>,
    graphql_reads: Cell<usize>,
}
impl ThreadApi {
    fn new() -> Self {
        let pr = demo::pull_request();
        Self {
            thread: json!({
                "id":"THREAD7","path":"src/cache.rs","line":18,"diffSide":"LEFT",
                "isOutdated":false,"isResolved":false,"viewerCanResolve":true,
                "comments":{"totalCount":2,"pageInfo":{"hasNextPage":true},"nodes":[{
                    "fullDatabaseId":"4294967303","replyTo":null
                }]}
            }),
            final_head: pr.summary.head_sha,
            final_base: pr.base_sha,
            malformed_page: false,
            duplicate_node: false,
            pages: 1,
            change_page: None,
            graphql_reads: Cell::new(0),
        }
    }
}
impl Api for &ThreadApi {
    fn request(&self, endpoint: &str, payload: Option<Value>) -> Result<Value> {
        let pr = demo::pull_request();
        if endpoint == "graphql" {
            ensure!(
                payload
                    .as_ref()
                    .is_some_and(|p| p["query"].as_str().is_some_and(|q| q.starts_with("query"))),
                "not a read query"
            );
            self.graphql_reads.set(self.graphql_reads.get() + 1);
            let page = self.graphql_reads.get();
            let mut node = self.thread.clone();
            if page > 1 {
                node["id"] = json!(format!("THREAD{page}"));
                node["comments"]["nodes"][0]["fullDatabaseId"] = json!(4294967303u64 + page as u64);
            }
            let mut nodes = vec![node];
            if self.duplicate_node {
                let mut another = self.thread.clone();
                another["comments"]["nodes"][0]["fullDatabaseId"] = json!("999");
                nodes.push(another);
            }
            return Ok(
                json!({"data":{"repository":{"nameWithOwner":"example/demo","pullRequest":{
                    "number":42,"headRefOid":pr.summary.head_sha,"baseRefOid":if self.change_page==Some(page) { "changed".into() } else { pr.base_sha },
                    "reviewThreads":{"totalCount":if self.duplicate_node { 2 } else { self.pages },
                        "pageInfo": if self.malformed_page { json!({}) } else { json!({"hasNextPage":page<self.pages,"endCursor":format!("page:{page}")}) },
                        "nodes":nodes}
                }}}}),
            );
        }
        ensure!(payload.is_none(), "no mutation authorized");
        if endpoint.ends_with("/pulls/42") {
            return Ok(json!({"head":{"sha":self.final_head},"base":{"sha":self.final_base}}));
        }
        if endpoint.contains("/pulls/42/comments?") {
            return Ok(json!([
                {"id":4294967303u64,"user":{"login":"root"},"path":"previous.rs","line":18,"side":"RIGHT","body":"root body"},
                {"id":4294967304u64,"user":{"login":"reply"},"path":"previous.rs","line":18,"side":"RIGHT","in_reply_to_id":4294967303u64,"body":"distinct reply body"}
            ]));
        }
        Ok(json!([]))
    }
}
fn qualified(api: &ThreadApi) -> PullRequest {
    let mut pr = demo::pull_request();
    let update = GitHub::with_api("example/demo".parse().unwrap(), api).load_discussion(
        42,
        pr.summary.head_sha.clone(),
        pr.base_sha.clone(),
    );
    pr.discussion = update.entries;
    pr.discussion_state = if update.warnings.is_empty() {
        DiscussionState::Complete
    } else {
        DiscussionState::Partial
    };
    pr.warnings = update.warnings;
    pr
}
fn fixture(pr: PullRequest) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(
        "example/demo".parse().unwrap(),
        "demo".into(),
        true,
        DraftStore::new(dir.path().join("state")).unwrap(),
    );
    app.receive(0, Ok(Response::Loaded(pr)));
    (dir, app)
}
fn press(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn draw(app: &mut App, width: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 36)).unwrap();
    terminal
        .draw(|frame| {
            crate::ui::draw(frame, app);
        })
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect()
}

#[test]
fn read_thread_metadata_qualifies_exact_current_side_and_big_root() {
    let api = ThreadApi::new();
    let pr = qualified(&api);
    assert!(pr.warnings.is_empty());
    assert_eq!(api.graphql_reads.get(), 1);
    for entry in &pr.discussion {
        let DiscussionKind::Inline(location) = &entry.kind else {
            panic!()
        };
        let thread = location.thread.as_ref().unwrap();
        assert_eq!(thread.root_id, 4294967303);
        assert_eq!(location.path.as_deref(), Some("previous.rs"));
        let anchor = thread.anchor(&pr).unwrap();
        assert_eq!(
            (anchor.path(), anchor.side(), anchor.line()),
            ("src/cache.rs", Side::Left, 18)
        );
    }
    let entries = sidebar::entries(&pr, false, &Default::default());
    assert!(
        entries
            .iter()
            .find(|e| e.file() == Some(0))
            .unwrap()
            .label()
            .ends_with("[2]")
    );
    assert_eq!(
        entries
            .iter()
            .find(|e| e.file() == Some(1))
            .unwrap()
            .label(),
        "tests/cache.rs"
    );
}

#[test]
fn unknown_outdated_or_unqualified_metadata_preserves_bodies_without_source_targets() {
    for field in ["isOutdated", "line", "diffSide", "path"] {
        let mut api = ThreadApi::new();
        api.thread[field] = Value::Null;
        let pr = qualified(&api);
        let (_dir, app) = fixture(pr);
        assert!(
            !app.rows
                .iter()
                .any(|r| matches!(r.band, Some(document::Band::Thread(_))))
        );
        assert!(
            app.rows
                .iter()
                .any(|r| r.text.contains("distinct reply body"))
        );
    }
    for case in 0..7 {
        let mut api = ThreadApi::new();
        match case {
            0 => api.thread["comments"]["nodes"][0]
                .as_object_mut()
                .unwrap()
                .remove("replyTo")
                .map(|_| ())
                .unwrap(),
            1 => api.thread["comments"]["nodes"][0]["replyTo"] = json!({"id":"NOT_ROOT"}),
            2 => api.thread["comments"]["nodes"][0]["fullDatabaseId"] = json!(0),
            3 => api.malformed_page = true,
            4 => api.final_head = "changed".into(),
            5 => api.final_base = "changed".into(),
            _ => {
                api.thread["comments"]["nodes"][0]["fullDatabaseId"] = json!("18446744073709551616")
            }
        }
        let pr = qualified(&api);
        assert_eq!(pr.discussion_state, DiscussionState::Partial);
        assert_eq!(pr.discussion.len(), 2);
        assert!(
            pr.discussion
                .iter()
                .all(|e| matches!(&e.kind, DiscussionKind::Inline(l) if l.thread.is_none()))
        );
    }
    let mut api = ThreadApi::new();
    api.thread["isOutdated"] = json!(true);
    let pr = qualified(&api);
    let DiscussionKind::Inline(location) = &pr.discussion[0].kind else {
        panic!()
    };
    assert!(location.thread.as_ref().unwrap().anchor(&pr).is_none());
}

#[test]
fn thread_projection_toggle_and_collapsed_tree_jump_preserve_typed_ownership() {
    for layout in [DiffLayout::Unified, DiffLayout::Split] {
        for all_files in [false, true] {
            let api = ThreadApi::new();
            let (_dir, mut app) = fixture(qualified(&api));
            app.prefs.layout = layout;
            app.prefs.all_files = all_files;
            app.prefs.tree = true;
            app.collapsed.insert("src".into());
            app.folded.insert("src/cache.rs".into());
            app.rebuild_sidebar();
            app.rebuild_rows();
            let key = ActivityKey::Remote(ActivitySource::Inline, 4294967304);
            app.jump_activity(key);
            press(&mut app, KeyCode::Char('e'));
            assert_eq!(app.current_anchor().unwrap().side(), Side::Left);
            assert_eq!(app.current_anchor().unwrap().line(), 18);
            assert_eq!(app.sidebar_entries[app.sidebar_cursor].file(), Some(0));
            assert!(sidebar::visible(
                &app.sidebar_entries,
                app.sidebar_cursor,
                app.sidebar_view
            ));
            let anchor = app.current_anchor().cloned();
            press(&mut app, KeyCode::Char('C'));
            assert_eq!(app.current_anchor(), anchor.as_ref());
            press(&mut app, KeyCode::Char('C'));
            assert_eq!(app.current_anchor(), anchor.as_ref());
            let row = app
                .rows
                .iter()
                .position(|r| r.band == Some(document::Band::Thread(key)))
                .unwrap();
            app.select_content(row + 1, None);
            let body = &app.rows[app.cursor];
            assert!(
                body.anchor.is_none()
                    && body.left.is_none()
                    && body.right.is_none()
                    && body.file.is_none()
            );
            app.local.qualified = true;
            for c in ['c', 'o', 'F', 'V'] {
                press(&mut app, KeyCode::Char(c));
                assert!(app.editor.is_none() && app.local.request.is_none());
                assert!(app.action_file().is_none());
            }
            assert_eq!(
                app.sidebar_entries[app.sidebar_cursor].activity(),
                Some(key)
            );
            let frame = draw(&mut app, 120);
            assert!(frame.contains("distinct reply body"));
            draw(&mut app, 55);
            assert!(app.current_anchor().is_none());
            press(&mut app, KeyCode::Char('C'));
            assert_eq!(
                app.rows[app.cursor].band,
                Some(document::Band::Activity(key))
            );
            assert!(app.current_anchor().is_none());
            assert!(app.draft.as_ref().unwrap().comments.is_empty());
        }
    }
}

#[test]
fn refresh_removed_thread_body_never_inherits_numeric_source_and_counts_deduplicate() {
    let api = ThreadApi::new();
    let mut pr = qualified(&api);
    pr.discussion.push(pr.discussion[0].clone());
    let entries = sidebar::entries(&pr, false, &Default::default());
    assert!(
        entries
            .iter()
            .find(|e| e.file() == Some(0))
            .unwrap()
            .label()
            .ends_with("[2]")
    );
    let (_dir, mut app) = fixture(pr.clone());
    let row = app
        .rows
        .iter()
        .position(|r| matches!(r.band, Some(document::Band::Thread(_))))
        .unwrap();
    app.select_content(row + 1, None);
    app.content_view.top = row + 1;
    pr.discussion.clear();
    pr.discussion_state = DiscussionState::Partial;
    app.receive(0, Ok(Response::Loaded(pr)));
    assert_eq!(
        app.rows[app.cursor].band,
        Some(document::Band::Section(document::Section::Discussion))
    );
    assert_eq!(
        app.rows[app.content_view.top].band,
        Some(document::Band::Section(document::Section::Discussion))
    );
    assert!(app.current_anchor().is_none());
    assert_eq!(
        app.sidebar_entries
            .iter()
            .find(|e| e.file() == Some(0))
            .unwrap()
            .label(),
        "src/cache.rs"
    );
}

#[test]
fn zero_comment_badges_are_absent_in_flat_and_tree_sidebar_frames() {
    for tree in [false, true] {
        for state in [
            DiscussionState::Complete,
            DiscussionState::Partial,
            DiscussionState::Loading,
        ] {
            let mut pr = qualified(&ThreadApi::new());
            pr.discussion_state = state;
            let plain = sidebar::files(&pr.files, tree, &Default::default());
            let (_dir, mut app) = fixture(pr);
            app.prefs.tree = tree;
            app.rebuild_sidebar();
            let zero = app
                .sidebar_entries
                .iter()
                .find(|e| e.file() == Some(1))
                .unwrap();
            assert_eq!(
                zero.label(),
                plain.iter().find(|e| e.file() == Some(1)).unwrap().label()
            );
            for width in [55, 120] {
                let text = draw(&mut app, width);
                assert!(!text.contains("[0]") && !text.contains("[0+]"));
                assert!(text.contains(if state == DiscussionState::Complete {
                    "[2]"
                } else {
                    "[2+]"
                }));
            }
        }
    }
}

#[test]
fn comment_badges_do_not_change_nested_filename_alignment_or_targets() {
    for state in [DiscussionState::Complete, DiscussionState::Partial] {
        let mut pr = demo::pull_request();
        let directory = "lotus/lotus/trainer/kernels";
        let names = ["a.rs", "b.rs", "c.rs"];
        pr.files = names
            .iter()
            .map(|name| {
                let mut file = pr.files[0].clone();
                file.path = format!("{directory}/{name}");
                file
            })
            .collect();
        pr.discussion.clear();
        for (file, count) in [(1, 1), (2, 12)] {
            for i in 0..count {
                pr.discussion.push(DiscussionEntry {
                    id: Some(100 * file as u64 + i),
                    author: "reviewer".into(),
                    kind: DiscussionKind::Inline(InlineLocation {
                        path: Some(pr.files[file].path.clone()),
                        ..Default::default()
                    }),
                    posted_at: None,
                    body: "Comment".into(),
                });
            }
        }
        pr.discussion_state = state;
        let plain = sidebar::files(&pr.files, true, &Default::default());
        let (_dir, mut app) = fixture(pr);
        app.prefs.tree = true;
        app.prefs.sidebar_width = 55;
        app.rebuild_sidebar();
        for entry in &plain {
            let actual = app
                .sidebar_entries
                .iter()
                .find(|e| e.target == entry.target)
                .unwrap();
            if entry.file().is_some_and(|i| i > 0) {
                assert!(actual.label().starts_with(&format!("{} [", entry.label())));
            } else {
                assert_eq!(actual.label(), entry.label());
            }
        }
        let suffix = if state == DiscussionState::Complete {
            "[12]"
        } else {
            "[12+]"
        };
        let (terminal, geometry) = frame(&mut app, 180, 36);
        let mut positions = Vec::new();
        for (file, name) in names.iter().enumerate() {
            let index = app
                .sidebar_entries
                .iter()
                .position(|e| e.file() == Some(file))
                .unwrap();
            let y = geometry.sidebar.y
                + (sidebar::row_range(&app.sidebar_entries, index).start - app.sidebar_view.top)
                    as u16;
            let line = cells(&terminal, geometry.sidebar.x, y, geometry.sidebar.width);
            positions.push(line.find(name).unwrap());
            if file == 2 {
                assert!(line.contains(suffix), "{line}");
            }
            click(&mut app, &geometry, geometry.sidebar.x + 3, y);
            assert_eq!(app.file, file);
            assert_eq!(app.sidebar_entries[app.sidebar_cursor].file(), Some(file));
        }
        assert!(positions.iter().all(|x| *x == positions[0]));

        let parent = app
            .sidebar_entries
            .iter()
            .position(|e| e.directory() == Some(directory))
            .unwrap();
        app.select_sidebar(parent);
        app.toggle_directory();
        assert!(app.sidebar_entries.iter().all(|e| e.file().is_none()));
        app.toggle_directory();
        let index = app
            .sidebar_entries
            .iter()
            .position(|e| e.file() == Some(2))
            .unwrap();
        app.select_sidebar(index);
        assert_eq!(app.file, 2);
        assert!(app.sidebar_entries[index].label().ends_with(suffix));

        // At minimum width the deep name/badge needs horizontal scrolling,
        // but its complete suffix remains reachable without changing identity.
        frame(&mut app, 55, 36);
        let mut found = false;
        for offset in 0..=app.sidebar_horizontal_limit {
            app.sidebar_horizontal = offset;
            let (terminal, geometry) = frame(&mut app, 55, 36);
            let y = geometry.sidebar.y
                + (sidebar::row_range(&app.sidebar_entries, index).start - app.sidebar_view.top)
                    as u16;
            let line = cells(&terminal, geometry.sidebar.x, y, geometry.sidebar.width);
            if line.contains(suffix) {
                assert!(!line.contains('›'));
                click(&mut app, &geometry, geometry.sidebar.x + 3, y);
                found = true;
                break;
            }
        }
        assert!(found);
        assert_eq!(app.sidebar_entries[app.sidebar_cursor].file(), Some(2));
        assert_eq!(app.file, 2);
    }
}

#[test]
fn thread_pagination_and_duplicate_identity_remain_bounded_and_snapshot_qualified() {
    let mut api = ThreadApi::new();
    api.duplicate_node = true;
    let pr = qualified(&api);
    assert_eq!(pr.discussion_state, DiscussionState::Partial);
    assert!(
        pr.discussion
            .iter()
            .all(|e| matches!(&e.kind, DiscussionKind::Inline(l) if l.thread.is_none()))
    );
    for change in [None, Some(2), Some(3)] {
        let mut api = ThreadApi::new();
        api.pages = 4;
        api.change_page = change;
        let pr = qualified(&api);
        assert!(api.graphql_reads.get() <= 3);
        assert_eq!(pr.discussion_state, DiscussionState::Partial);
        let DiscussionKind::Inline(location) = &pr.discussion[0].kind else {
            panic!()
        };
        assert_eq!(location.thread.is_some(), change.is_none());
    }
}

#[test]
fn current_local_git_thread_is_readable_but_cannot_create_new_review_authority() {
    let api = ThreadApi::new();
    let mut pr = qualified(&api);
    pr.files[0].coverage = PatchCoverage::Local;
    pr.files[0].review_lines = Some(Vec::new());
    let (_dir, mut app) = fixture(pr);
    let key = ActivityKey::Remote(ActivitySource::Inline, 4294967303);
    assert!(
        app.rows
            .iter()
            .any(|r| r.band == Some(document::Band::Thread(key)))
    );
    app.jump_activity(key);
    press(&mut app, KeyCode::Char('e'));
    let anchor = app.current_anchor().unwrap();
    assert!(!app.pr.as_ref().unwrap().allows_review_anchor(anchor));
    press(&mut app, KeyCode::Char('c'));
    assert!(app.editor.is_none());
    assert!(app.draft.as_ref().unwrap().comments.is_empty());
}

fn frame(app: &mut App, width: u16, height: u16) -> (Terminal<TestBackend>, crate::ui::Geometry) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let mut geometry = crate::ui::Geometry::default();
    terminal
        .draw(|f| geometry = crate::ui::draw(f, app))
        .unwrap();
    (terminal, geometry)
}
fn cells(terminal: &Terminal<TestBackend>, x: u16, y: u16, width: u16) -> String {
    (x..x + width)
        .map(|x| terminal.backend().buffer()[(x, y)].symbol())
        .collect()
}
fn click(app: &mut App, geometry: &crate::ui::Geometry, x: u16, y: u16) {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    assert!(
        crate::ui::mouse(
            app,
            *geometry,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: x,
                row: y,
                modifiers: KeyModifiers::NONE,
            },
        )
        .is_none()
    );
}

#[test]
fn split_comments_paint_and_hit_only_right_without_changing_left_source_identity() {
    let key = ActivityKey::Remote(ActivitySource::Inline, 4294967303);
    for width in [55, 120, 121] {
        let (_dir, mut app) = fixture(qualified(&ThreadApi::new()));
        app.prefs.layout = DiffLayout::Split;
        app.rebuild_rows();
        frame(&mut app, width, 36);
        let header = app
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::Thread(key)))
            .unwrap();
        let end = app.rows[header + 1..]
            .iter()
            .position(|r| r.band.is_some())
            .unwrap()
            + header
            + 1;
        app.content_view.top = header;
        app.select_content(header + 1, None);
        let (terminal, geometry) = frame(&mut app, width, 36);
        let right = geometry.content.x + geometry.content.width.div_ceil(2);
        let right_width = geometry.content.right() - right;
        for (offset, row) in app.rows[header..end].iter().enumerate() {
            let index = header + offset;
            assert!(row.is_split_right(DiffLayout::Split));
            assert!(row.file.is_none() && row.anchor.is_none());
            assert!(row.left.is_none() && row.right.is_none());
            let y = geometry.content.y + (index - geometry.content_start) as u16;
            assert!(
                cells(&terminal, geometry.content.x, y, right - geometry.content.x)
                    .trim()
                    .is_empty()
            );
            if index != header {
                assert_eq!(
                    cells(&terminal, right, y, right_width).trim(),
                    row.text.trim()
                );
            }
        }
        // Header, body and spacer all have inert matching space on the left.
        app.select_content(header - 1, Some(Side::Left));
        assert!(app.current_anchor().is_some());
        app.focus = Focus::Files;
        let before = (
            app.cursor,
            app.side,
            app.sidebar_cursor,
            app.content_view.top,
            app.sidebar_view.top,
        );
        for index in header..end {
            let y = geometry.content.y + (index - geometry.content_start) as u16;
            for x in [geometry.content.x + 2, right - 1] {
                click(&mut app, &geometry, x, y);
                assert_eq!(app.focus, Focus::Files);
                assert_eq!(
                    (
                        app.cursor,
                        app.side,
                        app.sidebar_cursor,
                        app.content_view.top,
                        app.sidebar_view.top
                    ),
                    before
                );
            }
        }
        press(&mut app, KeyCode::Char('c'));
        assert!(app.editor.is_none());
        let y = geometry.content.y + 1;
        click(&mut app, &geometry, right + 1, y);
        assert_eq!(app.cursor, header + 1);
        assert_eq!(
            app.sidebar_entries[app.sidebar_cursor].activity(),
            Some(key)
        );
        app.local.qualified = true;
        for code in ['c', 'o', 'F', 'V'] {
            press(&mut app, KeyCode::Char(code));
            assert!(app.current_anchor().is_none() && app.action_file().is_none());
            assert!(app.editor.is_none() && app.local.request.is_none());
        }
        // Right-hand placement and mouse side cannot change a qualified LEFT target.
        press(&mut app, KeyCode::Char('e'));
        let anchor = app.current_anchor().unwrap().clone();
        assert_eq!((anchor.side(), anchor.line()), (Side::Left, 18));
        assert_eq!(app.sidebar_entries[app.sidebar_cursor].file(), Some(0));
        press(&mut app, KeyCode::Char('c'));
        assert!(app.editor.is_some());
        let (terminal, geometry) = frame(&mut app, width, 36);
        let saved_cursor = app.cursor;
        click(
            &mut app,
            &geometry,
            geometry.content.x + 2,
            geometry.content.y + 2,
        );
        assert_eq!(app.cursor, saved_cursor);
        assert_eq!(app.current_anchor(), Some(&anchor));
        assert!(app.editor.is_some());
        assert!(
            terminal
                .backend()
                .buffer()
                .content
                .iter()
                .any(|c| c.symbol() != " ")
        );
    }
}

#[test]
fn split_comment_reflow_above_prose_cap_rejects_stale_prepared_width_and_preserves_owner() {
    use crate::{
        local::{Recovery, Snapshot},
        local_worker::{Event, Reply},
    };
    let mut pr = qualified(&ThreadApi::new());
    pr.base_sha = "b".repeat(40);
    for entry in &mut pr.discussion {
        let DiscussionKind::Inline(location) = &mut entry.kind else {
            panic!()
        };
        location.thread.as_mut().unwrap().base_sha = pr.base_sha.clone();
    }
    pr.discussion[0].body =
        "A readable comment with Unicode 界 and enough words to wrap. ".repeat(20);
    let mut recovered = pr.files[1].clone();
    recovered.coverage = PatchCoverage::Local;
    pr.files[1].coverage = PatchCoverage::Missing;
    pr.files[1].lines.clear();
    let (_dir, mut app) = fixture(pr);
    app.prefs.layout = DiffLayout::Split;
    app.prefs.all_files = true;
    app.rebuild_rows();
    let (_, wide) = frame(&mut app, 200, 36);
    let key = ActivityKey::Remote(ActivitySource::Inline, 4294967303);
    let header = app
        .rows
        .iter()
        .position(|r| r.band == Some(document::Band::Thread(key)))
        .unwrap();
    app.select_content(header + 1, None);
    app.content_view.top = header + 1;
    let old_rows = app.rows.len();
    let mut projected = app.pr.as_ref().unwrap().clone();
    projected.files[1] = recovered.clone();
    let prepared = crate::projection::PreparedView::build(&projected, app.view_spec());
    let (_, narrow) = frame(&mut app, 180, 36);
    assert!(wide.content.width > 88 && narrow.content.width > 88);
    assert!(app.rows.len() > old_rows);
    assert_ne!(prepared.generation, app.projection_generation);
    assert_eq!(app.rows[app.cursor].band, Some(document::Band::Thread(key)));
    assert_eq!(
        app.rows[app.content_view.top].band,
        Some(document::Band::Thread(key))
    );
    let current_rows = crate::projection::PreparedView::build(&projected, app.view_spec())
        .rows
        .len();
    assert_ne!(prepared.rows.len(), current_rows);
    app.receive_local(Event {
        snapshot: Snapshot::from_pr(app.pr.as_ref().unwrap()).unwrap(),
        id: 0,
        revision: None,
        result: Ok(Reply::Recovered(
            app.local.revision,
            Recovery {
                files: vec![recovered],
                notes: vec![],
                projection: Some(Box::new(prepared)),
                syntax_contexts: Default::default(),
            },
        )),
    });
    assert_eq!(app.rows.len(), current_rows);
    let body = &app.rows[app.cursor + 1];
    assert!(body.is_split_right(DiffLayout::Split));
    assert!(body.width(DiffLayout::Split) <= (narrow.content.width / 2) as usize);
    assert!(app.current_anchor().is_none());
    // Unified comments and the Activity copy still use the full reading pane.
    press(&mut app, KeyCode::Char('1'));
    let (terminal, geometry) = frame(&mut app, 180, 36);
    assert_eq!(app.rows[app.cursor].band, Some(document::Band::Thread(key)));
    let y = geometry.content.y + (app.cursor - geometry.content_start) as u16;
    assert!(cells(&terminal, geometry.content.x, y, 40).contains("@root"));
    app.jump_activity(key);
    press(&mut app, KeyCode::Char('2'));
    let (terminal, geometry) = frame(&mut app, 180, 36);
    assert_eq!(
        app.rows[app.cursor].band,
        Some(document::Band::Activity(key))
    );
    let y = geometry.content.y + (app.cursor - geometry.content_start) as u16;
    assert!(cells(&terminal, geometry.content.x, y, 40).contains("@root"));
    assert!(!app.rows[app.cursor].is_split_right(DiffLayout::Split));
}

#[test]
fn split_comment_tables_and_header_suffix_remain_reachable_at_narrow_width() {
    for markdown in [true, false] {
        let mut pr = qualified(&ThreadApi::new());
        pr.discussion[0].body = include_str!("../fixtures/ownership-table.md").into();
        let (_dir, mut app) = fixture(pr);
        app.prefs.layout = DiffLayout::Split;
        app.prefs.markdown = markdown;
        app.rebuild_rows();
        frame(&mut app, 55, 12);
        let key = ActivityKey::Remote(ActivitySource::Inline, 4294967303);
        let header = app
            .rows
            .iter()
            .position(|r| r.band == Some(document::Band::Thread(key)))
            .unwrap();
        let table = app.rows[header + 1..]
            .iter()
            .position(|r| r.text.contains("Approval policy"))
            .map(|i| i + header + 1);
        if markdown {
            let index = table.unwrap();
            app.select_content(index, None);
            app.content_view.top = index;
            let (_, geometry) = frame(&mut app, 55, 12);
            let right = geometry.content.x + geometry.content.width.div_ceil(2);
            let width = geometry.content.right() - right;
            let extent = app.rows[index].width(DiffLayout::Split);
            assert_eq!(
                crate::projection::widths(&app.rows[index..index + 1], DiffLayout::Split),
                (extent, 0)
            );
            let offset = extent.saturating_sub(width as usize) + 1;
            app.horizontal = offset;
            let (terminal, geometry) = frame(&mut app, 55, 12);
            assert_eq!(app.horizontal, offset);
            let line = cells(&terminal, right, geometry.content.y, width);
            assert!(
                line.contains('‹') && line.contains('│') && !line.contains('›'),
                "{line}"
            );
            assert!(
                cells(
                    &terminal,
                    geometry.content.x,
                    geometry.content.y,
                    right - geometry.content.x
                )
                .trim()
                .is_empty()
            );
            assert!(app.current_anchor().is_none());
        }
        app.select_content(header, None);
        app.content_view.top = header;
        let (_, geometry) = frame(&mut app, 55, 12);
        let width = document::split_right_width(geometry.content.width as usize);
        let offset = app.rows[header]
            .width(DiffLayout::Split)
            .saturating_sub(width)
            + 1;
        app.horizontal = offset;
        let (terminal, geometry) = frame(&mut app, 55, 12);
        assert_eq!(app.horizontal, offset);
        let right = geometry.content.x + geometry.content.width.div_ceil(2);
        let line = cells(
            &terminal,
            right,
            geometry.content.y,
            geometry.content.right() - right,
        );
        assert!(
            line.contains("previous.rs") && !line.contains('›'),
            "{line}"
        );
        assert!(
            app.rows[header + 1..]
                .iter()
                .take_while(|r| r.band.is_none())
                .any(|r| r.text.contains("Reply"))
        );
        assert!(app.current_anchor().is_none());
    }
}
