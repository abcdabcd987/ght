use super::*;
use crate::{
    activity::{self, Block},
    app::conversation::ComposerOwner,
    conversation::Target as ReplyTarget,
    demo,
    document::{self, Band},
    domain::*,
    drafts::DraftStore,
    github::DiscussionUpdate,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

fn inline(entry: &mut DiscussionEntry) -> &mut InlineLocation {
    let DiscussionKind::Inline(location) = &mut entry.kind else {
        panic!()
    };
    location
}
fn scenario() -> PullRequest {
    let mut pr = demo::pull_request();
    pr.discussion.truncate(4);
    pr.discussion[2].body = "ROOT_A: Is this boundary intentional?".into();
    pr.discussion[3].kind = DiscussionKind::Review(PublishedReviewState::Commented);
    let mut other = pr.discussion[2].clone();
    other.id = Some(20);
    other.body = "ROOT_B: A separate thread at the same source line.".into();
    let info = inline(&mut other).thread.as_mut().unwrap();
    info.root_id = 20;
    info.node_id = "THREAD_20".into();
    let mut a = pr.discussion[2].clone();
    a.id = Some(21);
    a.author = "reply-author-a".into();
    a.body = "REPLY_A: Yes, equality is covered.".into();
    a.posted_at = "2026-10-19T18:56:00Z".parse().ok();
    inline(&mut a).in_reply_to = Some(2);
    inline(&mut a).review_id = Some(3);
    let mut b = other.clone();
    b.id = Some(22);
    b.author = "reply-author-b".into();
    b.body = "REPLY_B: Keeping this separate.".into();
    inline(&mut b).in_reply_to = Some(20);
    inline(&mut b).review_id = Some(3);
    pr.discussion.extend([other, a, b]);
    pr
}
fn projection(pr: &PullRequest) -> Vec<Vec<usize>> {
    activity::blocks(&pr.discussion, pr.discussion_state)
        .iter()
        .map(Block::indices)
        .collect()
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
fn render(app: &mut App, width: u16, height: u16) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            draw(frame, app);
        })
        .unwrap();
}
fn key(app: &mut App, code: KeyCode) {
    assert!(app.key(KeyEvent::new(code, KeyModifiers::NONE)).is_none());
}
fn update(app: &mut App, entries: Vec<DiscussionEntry>) {
    let pr = app.pr.as_ref().unwrap();
    app.receive(
        0,
        Ok(Response::Discussion(DiscussionUpdate {
            number: pr.summary.number,
            head_sha: pr.summary.head_sha.clone(),
            base_sha: pr.base_sha.clone(),
            entries,
            warnings: vec![],
        })),
    );
}
fn reply_key() -> ActivityKey {
    ActivityKey::Remote(ActivitySource::Inline, 21)
}

#[test]
fn cross_review_replies_are_contiguous_with_their_distinct_roots() {
    let pr = scenario();
    assert_eq!(projection(&pr), [vec![0], vec![1, 2, 5, 4, 6]]);
    // Identical path/line is not thread identity; author/time never join threads.
    let groups = activity::threads(&pr.discussion);
    assert_eq!(
        groups
            .iter()
            .map(|t| t.indices().collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [vec![2, 5], vec![4, 6]]
    );
    let mut reversed = pr.discussion;
    reversed.reverse();
    for group in activity::threads(&reversed) {
        let root = reversed[group.root].id.unwrap();
        assert!(group.replies.iter().all(|&i| {
            matches!(&reversed[i].kind, DiscussionKind::Inline(l) if l.in_reply_to == Some(root))
        }));
    }
}

#[test]
fn missing_or_duplicate_review_parent_does_not_split_a_valid_thread() {
    for duplicate in [false, true] {
        let mut pr = scenario();
        if duplicate {
            pr.discussion.push(pr.discussion[1].clone());
        } else {
            pr.discussion.remove(1);
        }
        let groups = activity::blocks(&pr.discussion, pr.discussion_state);
        let thread = groups
            .iter()
            .find_map(|b| match b {
                Block::Thread(t) if pr.discussion[t.root].id == Some(2) => Some(t),
                _ => None,
            })
            .unwrap();
        assert_eq!(pr.discussion[thread.replies[0]].id, Some(21));
    }
}

#[test]
fn malformed_ancestry_is_visible_once_without_borrowed_membership() {
    for case in 0..8 {
        let mut pr = scenario();
        match case {
            0 => inline(&mut pr.discussion[5]).in_reply_to = Some(999),
            1 => inline(&mut pr.discussion[5]).in_reply_to = Some(21),
            2 => {
                inline(&mut pr.discussion[2]).in_reply_to = Some(21);
            }
            3 => pr.discussion.push(pr.discussion[2].clone()),
            4 => {
                inline(&mut pr.discussion[5])
                    .thread
                    .as_mut()
                    .unwrap()
                    .root_id = 20
            }
            5 => {
                inline(&mut pr.discussion[5])
                    .thread
                    .as_mut()
                    .unwrap()
                    .node_id = "wrong".into()
            }
            6 => pr.discussion.push(pr.discussion[5].clone()),
            _ => inline(&mut pr.discussion[5]).in_reply_to = Some(1), // Review ID, not inline ID.
        }
        let groups = activity::threads(&pr.discussion);
        assert!(
            groups.iter().any(|t| t.root == 5 && t.replies.is_empty()),
            "case {case}"
        );
        let mut actual: Vec<_> = groups.iter().flat_map(|t| t.indices()).collect();
        actual.sort_unstable();
        let expected: Vec<_> = pr
            .discussion
            .iter()
            .enumerate()
            .filter_map(|(i, e)| matches!(e.kind, DiscussionKind::Inline(_)).then_some(i))
            .collect();
        assert_eq!(actual, expected, "case {case}");
    }
}

#[test]
fn transitive_and_transient_replies_keep_indices_without_requiring_current_source() {
    let mut pr = scenario();
    let mut chained = pr.discussion[5].clone();
    chained.id = None;
    inline(&mut chained).in_reply_to = Some(21);
    pr.discussion.push(chained);
    for i in [2, 5, 7] {
        let info = inline(&mut pr.discussion[i]).thread.as_mut().unwrap();
        info.outdated = Some(true);
        info.resolved = Some(true);
    }
    let groups = activity::threads(&pr.discussion);
    assert_eq!(groups.iter().find(|t| t.root == 2).unwrap().replies, [5, 7]);
    assert_eq!(pr.discussion[7].key(7), ActivityKey::Transient(7));
    assert!(
        inline(&mut pr.discussion[7])
            .thread
            .as_ref()
            .unwrap()
            .anchor(&scenario())
            .is_none()
    );
}

#[test]
fn only_complete_empty_commented_reply_only_shells_are_suppressed() {
    for case in 0..10 {
        let mut pr = scenario();
        match case {
            0 => {}
            1 => pr.discussion[3].body = "A substantive overall review.".into(),
            2 => pr.discussion[3].kind = DiscussionKind::Review(PublishedReviewState::Approved),
            3 => {
                pr.discussion[3].kind =
                    DiscussionKind::Review(PublishedReviewState::ChangesRequested)
            }
            4 => pr.discussion[3].kind = DiscussionKind::Review(PublishedReviewState::Dismissed),
            5 => pr.discussion[3].kind = DiscussionKind::Review(PublishedReviewState::Pending),
            6 => pr.discussion[3].kind = DiscussionKind::Review(PublishedReviewState::Unknown),
            7 => pr.discussion_state = DiscussionState::Partial,
            8 => inline(&mut pr.discussion[5]).in_reply_to = Some(999),
            _ => {
                inline(&mut pr.discussion[5]).review_id = None;
                inline(&mut pr.discussion[6]).review_id = None;
            }
        }
        let visible = projection(&pr).iter().flatten().any(|&i| i == 3);
        assert_eq!(visible, case != 0, "case {case}");
    }
}

#[test]
fn composed_activity_sidebar_and_source_share_thread_order_and_show_context_once() {
    for (width, height) in [(55, 12), (120, 40)] {
        for layout in [DiffLayout::Unified, DiffLayout::Split] {
            let (_dir, mut app) = fixture(scenario());
            app.prefs.layout = layout;
            app.prefs.show_comments = true;
            render(&mut app, width, height);
            let expected =
                [0, 1, 2, 5, 4, 6].map(|i| app.pr.as_ref().unwrap().discussion[i].key(i));
            let activity: Vec<_> = app
                .rows
                .iter()
                .filter_map(|r| match r.band {
                    Some(Band::Activity(k)) => Some(k),
                    _ => None,
                })
                .collect();
            assert_eq!(activity, expected);
            assert_eq!(
                app.sidebar_entries
                    .iter()
                    .filter_map(|e| e.activity())
                    .collect::<Vec<_>>(),
                expected
            );
            let source: Vec<_> = app
                .rows
                .iter()
                .filter_map(|r| match r.band {
                    Some(Band::Thread(k)) => Some(k),
                    _ => None,
                })
                .collect();
            assert_eq!(
                source,
                [2, 21, 20, 22].map(|id| ActivityKey::Remote(ActivitySource::Inline, id))
            );
            assert_eq!(
                app.rows
                    .iter()
                    .filter(|r| r.text.starts_with("Recorded comment diff"))
                    .count(),
                2
            );
            let range = app.activity_range(Band::Activity(reply_key())).unwrap();
            let heading = &app.rows[range.start].text;
            assert!(
                heading.contains("@reply-author-a")
                    && heading.contains("2026-10-19")
                    && heading.contains("#21")
            );
            assert!(
                app.rows[range.clone()]
                    .iter()
                    .all(|r| r.anchor.is_none() && r.file.is_none())
            );
            app.jump_activity(reply_key());
            assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(reply_key())));
            key(&mut app, KeyCode::Char('R'));
            let editor = app.conversation.editor.as_ref().unwrap();
            assert_eq!(
                editor.owner,
                ComposerOwner::Comment(Band::Activity(reply_key()))
            );
            let draft = app
                .conversation
                .book
                .as_ref()
                .unwrap()
                .drafts
                .iter()
                .find(|d| d.id == editor.id)
                .unwrap();
            assert_eq!(draft.target, ReplyTarget::Inline { root_id: 2 });
            key(&mut app, KeyCode::Esc);
        }
    }
}

#[test]
fn late_root_regrouping_retains_reply_selection_and_open_draft_owner() {
    let pr = scenario();
    let mut missing = pr.discussion.clone();
    missing.remove(2);
    let (_dir, mut app) = fixture(pr.clone());
    update(&mut app, missing.clone());
    render(&mut app, 120, 40);
    app.jump_activity(reply_key());
    key(&mut app, KeyCode::Char('R'));
    key(&mut app, KeyCode::Char('x'));
    let id = app.conversation.editor.as_ref().unwrap().id;
    for entries in [pr.discussion, missing] {
        update(&mut app, entries);
        render(&mut app, 120, 40);
        let editor = app.conversation.editor.as_ref().unwrap();
        assert_eq!(editor.id, id);
        assert_eq!(
            editor.owner,
            ComposerOwner::Comment(Band::Activity(reply_key()))
        );
        assert_eq!(editor.text.lines(), ["x"]);
        let draft = app
            .conversation
            .book
            .as_ref()
            .unwrap()
            .drafts
            .iter()
            .find(|d| d.id == id)
            .unwrap();
        assert_eq!(draft.target, ReplyTarget::Inline { root_id: 2 });
        assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(reply_key())));
    }
    key(&mut app, KeyCode::Esc);
}

#[test]
fn fresh_feed_never_retargets_transient_source_reply_or_its_editor() {
    for editing in [false, true] {
        let mut pr = scenario();
        pr.discussion[5].id = None;
        let (_dir, mut app) = fixture(pr.clone());
        app.prefs.show_comments = true;
        render(&mut app, 120, 12);
        let owner = Band::Thread(ActivityKey::Transient(5));
        let index = app.rows.iter().position(|r| r.band == Some(owner)).unwrap();
        app.cursor = index;
        app.content_view.top = index;
        app.focus = Focus::Content;
        render(&mut app, 120, 12);
        if editing {
            key(&mut app, KeyCode::Char('R'));
            key(&mut app, KeyCode::Char('x'));
            assert_eq!(
                app.conversation.editor.as_ref().unwrap().owner,
                ComposerOwner::Comment(owner)
            );
        }
        pr.discussion[5].body = "An unrelated replacement at the same ordinal.".into();
        inline(&mut pr.discussion[5]).in_reply_to = Some(20);
        inline(&mut pr.discussion[5]).thread = inline(&mut pr.discussion[4].clone()).thread.clone();
        update(&mut app, pr.discussion);
        let fallback = Some(Band::Section(document::Section::Discussion));
        assert_eq!(app.rows[app.cursor].band, fallback);
        assert_eq!(app.rows[app.content_view.top].band, fallback);
        render(&mut app, 120, 12);
        assert_eq!(app.rows[app.cursor].band, fallback);
        if editing {
            let editor = app.conversation.editor.as_ref().unwrap();
            assert_eq!(editor.owner, ComposerOwner::Detached);
            assert_eq!(editor.text.lines(), ["x"]);
            assert!(app.reply_position().unwrap().2);
            let draft = app
                .conversation
                .book
                .as_ref()
                .unwrap()
                .drafts
                .iter()
                .find(|d| d.id == editor.id)
                .unwrap();
            assert_eq!(draft.target, ReplyTarget::Inline { root_id: 2 });
            // Painting deliberately reveals the detached editor at Activity's
            // end; it must not attach to the new comment at this ordinal.
        } else {
            assert_eq!(app.rows[app.content_view.top].band, fallback);
        }
    }
}

#[test]
fn source_grouping_never_lends_root_authority_to_metadata_less_reply() {
    let mut pr = scenario();
    inline(&mut pr.discussion[5]).thread = None;
    let (_dir, mut app) = fixture(pr);
    app.prefs.show_comments = true;
    render(&mut app, 120, 40);
    let owner = Band::Thread(reply_key());
    let range = app.activity_range(owner).unwrap();
    assert!(
        app.rows[range.clone()].iter().all(|r| r.file.is_none()
            && r.anchor.is_none()
            && r.left.is_none()
            && r.right.is_none())
    );
    app.cursor = range.start;
    app.content_view.top = range.start;
    app.focus = Focus::Content;
    render(&mut app, 120, 40);
    for code in ['e', 'U', 'c'] {
        key(&mut app, KeyCode::Char(code));
        assert!(app.current_anchor().is_none());
        assert!(app.editor.is_none());
        assert!(app.conversation.dialog.is_none());
        assert!(app.conversation.editor.is_none());
        assert_eq!(app.rows[app.cursor].band, Some(owner));
    }
    key(&mut app, KeyCode::Char('R'));
    let editor = app.conversation.editor.as_ref().unwrap();
    assert_eq!(editor.owner, ComposerOwner::Comment(owner));
    let draft = app
        .conversation
        .book
        .as_ref()
        .unwrap()
        .drafts
        .iter()
        .find(|d| d.id == editor.id)
        .unwrap();
    assert_eq!(draft.target, ReplyTarget::Inline { root_id: 2 });
}

#[test]
fn transient_reply_reset_does_not_reset_following_actual_source_rows() {
    let mut pr = scenario();
    pr.discussion[6].id = None;
    let (_dir, mut app) = fixture(pr.clone());
    app.prefs.show_comments = true;
    app.prefs.layout = DiffLayout::Unified;
    render(&mut app, 120, 12);
    let start = app
        .activity_range(Band::Thread(ActivityKey::Transient(6)))
        .unwrap()
        .start;
    let code = (start + 1..app.rows.len())
        .find(|&i| app.rows[i].file.is_some() && app.rows[i].anchor.is_some())
        .unwrap();
    app.cursor = code;
    app.content_view.top = code;
    app.focus = Focus::Content;
    render(&mut app, 120, 12);
    let anchor = app.current_anchor().unwrap().clone();
    assert!(app.rows[app.content_view.top].contains_anchor(&anchor));
    pr.discussion[6].body = "Replacement transient reply.".into();
    update(&mut app, pr.discussion);
    render(&mut app, 120, 12);
    assert_eq!(app.current_anchor(), Some(&anchor));
    assert!(app.rows[app.content_view.top].contains_anchor(&anchor));
}

#[test]
fn completed_feed_hiding_selected_reply_shell_falls_back_to_activity() {
    let mut pr = scenario();
    pr.discussion_state = DiscussionState::Partial;
    let (_dir, mut app) = fixture(pr.clone());
    render(&mut app, 120, 12);
    let shell = ActivityKey::Remote(ActivitySource::Review, 3);
    app.jump_activity(shell);
    render(&mut app, 120, 12);
    assert_eq!(app.rows[app.cursor].band, Some(Band::Activity(shell)));
    update(&mut app, pr.discussion);
    render(&mut app, 120, 12);
    assert!(
        !app.rows
            .iter()
            .any(|r| r.band == Some(Band::Activity(shell)))
    );
    assert_eq!(
        app.rows[app.cursor].band,
        Some(Band::Section(document::Section::Discussion))
    );
    assert_eq!(
        app.rows[app.content_view.top].band,
        Some(Band::Section(document::Section::Discussion))
    );
    assert_eq!(
        app.sidebar_entries[app.sidebar_cursor].section(),
        Some(document::Section::Discussion)
    );
}
