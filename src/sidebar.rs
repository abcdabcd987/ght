//! Visual sidebar rows have explicit targets, not interchangeable file indexes.
use crate::{document::Section, domain::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Section(Section),
    Ci(crate::ci::CheckId),
    File(usize),
    Directory(String),
    Activity(ActivityKey),
    Divider,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub content: Content,
    pub target: Target,
}
#[derive(Clone, Debug)]
pub enum Content {
    Label(String),
    Activity {
        lines: [String; 3],
        has_children: bool,
    },
    Inline {
        line: String,
        location_bytes: usize,
        last_child: Option<bool>,
        /// Attached replies occupy a second tree level, with an optional outer rail.
        reply_rail: Option<bool>,
    },
}
impl Entry {
    pub fn label(&self) -> &str {
        match &self.content {
            Content::Label(s) | Content::Inline { line: s, .. } => s,
            Content::Activity { lines, .. } => &lines[0],
        }
    }
    pub fn lines(&self) -> &[String] {
        match &self.content {
            Content::Label(s) | Content::Inline { line: s, .. } => std::slice::from_ref(s),
            Content::Activity { lines, .. } => lines,
        }
    }
    pub fn height(&self) -> usize {
        self.lines().len()
    }
    pub fn file(&self) -> Option<usize> {
        match self.target {
            Target::File(i) => Some(i),
            _ => None,
        }
    }
    pub fn section(&self) -> Option<Section> {
        match self.target {
            Target::Section(s) => Some(s),
            _ => None,
        }
    }
    pub fn directory(&self) -> Option<&str> {
        match &self.target {
            Target::Directory(path) => Some(path),
            _ => None,
        }
    }
    pub fn activity(&self) -> Option<ActivityKey> {
        match self.target {
            Target::Activity(key) => Some(key),
            _ => None,
        }
    }
    pub fn selectable(&self) -> bool {
        self.target != Target::Divider
    }
}
pub fn row_count(entries: &[Entry]) -> usize {
    entries.iter().map(Entry::height).sum()
}
pub fn row_range(entries: &[Entry], index: usize) -> std::ops::Range<usize> {
    let start = entries.iter().take(index).map(Entry::height).sum();
    start..start + entries.get(index).map_or(0, Entry::height)
}
pub fn entry_at_row(entries: &[Entry], row: usize) -> Option<usize> {
    let mut start = 0;
    entries.iter().position(|entry| {
        start += entry.height();
        row < start
    })
}
pub fn visible(entries: &[Entry], index: usize, view: crate::viewport::Scroll) -> bool {
    let range = row_range(entries, index);
    view.height == 0 || (range.start < view.top.saturating_add(view.height) && range.end > view.top)
}
pub fn reveal(entries: &[Entry], index: usize, view: &mut crate::viewport::Scroll) {
    let range = row_range(entries, index);
    let len = row_count(entries);
    if range.is_empty() {
        return;
    }
    view.reveal(range.end - 1, len);
    view.reveal(range.start, len);
}
#[derive(Default)]
struct Node {
    file: Option<usize>,
    children: BTreeMap<String, Node>,
}
pub fn files(files: &[ChangedFile], tree: bool, collapsed: &BTreeSet<String>) -> Vec<Entry> {
    let mut out = Vec::new();
    if !tree {
        out.extend(files.iter().enumerate().map(|(i, f)| Entry {
            content: Content::Label(f.path.clone()),
            target: Target::File(i),
        }));
    } else {
        let mut root = Node::default();
        for (i, file) in files.iter().enumerate() {
            let mut node = &mut root;
            for part in file.path.split('/') {
                node = node.children.entry(part.into()).or_default();
            }
            node.file = Some(i);
        }
        fn visit(
            node: &Node,
            prefix: &str,
            depth: usize,
            collapsed: &BTreeSet<String>,
            out: &mut Vec<Entry>,
        ) {
            for (name, child) in &node.children {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                if !child.children.is_empty() {
                    out.push(Entry {
                        content: Content::Label(format!(
                            "{}{} {name}/",
                            "  ".repeat(depth),
                            if collapsed.contains(&path) {
                                "▸"
                            } else {
                                "▾"
                            }
                        )),
                        target: Target::Directory(path.clone()),
                    });
                    if !collapsed.contains(&path) {
                        visit(child, &path, depth + 1, collapsed, out);
                    }
                }
                if let Some(file) = child.file {
                    out.push(Entry {
                        content: Content::Label(format!("{}  {name}", "  ".repeat(depth))),
                        target: Target::File(file),
                    });
                }
            }
        }
        visit(&root, "", 0, collapsed, &mut out);
    }
    out
}
pub fn entries(pr: &PullRequest, tree: bool, collapsed: &BTreeSet<String>) -> Vec<Entry> {
    entries_with_ci(pr, tree, collapsed, false)
}
pub fn entries_with_ci(
    pr: &PullRequest,
    tree: bool,
    collapsed: &BTreeSet<String>,
    expanded: bool,
) -> Vec<Entry> {
    let mut out = vec![Entry {
        content: Content::Label("PR Description".into()),
        target: Target::Section(Section::Description),
    }];
    if let Some(ci) = &pr.ci {
        out.push(Entry {
            content: Content::Label(format!(
                "{} {}",
                if expanded { "▾" } else { "▸" },
                ci.label()
            )),
            target: Target::Section(Section::Ci),
        });
        for check in ci
            .checks
            .iter()
            .filter(|c| expanded || c.status == crate::ci::Status::Failed)
        {
            out.push(Entry {
                content: Content::Label(format!("  {} · {}", check.status.label(), check.name)),
                target: Target::Ci(check.id),
            });
        }
    } else {
        out.push(Entry {
            content: Content::Label("CI · loading…".into()),
            target: Target::Section(Section::Ci),
        });
    }
    out.push(Entry {
        content: Content::Label("Changed files · [comments]".into()),
        target: Target::Divider,
    });
    let mut counts: BTreeMap<&str, BTreeSet<u64>> = BTreeMap::new();
    let mut partial = pr.discussion_state != DiscussionState::Complete;
    for entry in &pr.discussion {
        if let DiscussionKind::Inline(location) = &entry.kind {
            let path = location
                .thread
                .as_ref()
                .and_then(|thread| thread.current_location(pr).map(|(path, _, _)| path))
                .or(location.path.as_deref());
            match (path, entry.id) {
                (Some(path), Some(id)) => {
                    counts.entry(path).or_default().insert(id);
                }
                _ => partial = true,
            }
        }
    }
    out.extend(
        files(&pr.files, tree, collapsed)
            .into_iter()
            .map(|mut entry| {
                if let Some(file) = entry.file() {
                    let count = counts
                        .get(pr.files[file].path.as_str())
                        .map_or(0, BTreeSet::len);
                    if count > 0 {
                        entry.content = Content::Label(format!(
                            "{} [{count}{}]",
                            entry.label(),
                            if partial { "+" } else { "" }
                        ));
                    }
                }
                entry
            }),
    );
    out.push(Entry {
        content: Content::Label(String::new()),
        target: Target::Divider,
    });
    out.push(Entry {
        content: Content::Label(
            match pr.discussion_state {
                crate::domain::DiscussionState::Loading => "Activity · loading…",
                crate::domain::DiscussionState::Partial => "Activity · partial / unavailable",
                crate::domain::DiscussionState::Complete => "Activity",
            }
            .into(),
        ),
        target: Target::Section(Section::Discussion),
    });
    for block in crate::activity::blocks(&pr.discussion, pr.discussion_state) {
        match block {
            crate::activity::Block::Activity(index) => {
                out.push(activity_entry(
                    &pr.discussion[index],
                    index,
                    None,
                    false,
                    None,
                ));
            }
            crate::activity::Block::Review { entry, threads } => {
                out.push(activity_entry(
                    &pr.discussion[entry],
                    entry,
                    None,
                    !threads.is_empty(),
                    None,
                ));
                for (i, thread) in threads.iter().enumerate() {
                    activity_thread(&mut out, pr, thread, Some(i + 1 == threads.len()));
                }
            }
            crate::activity::Block::Thread(thread) => {
                activity_thread(&mut out, pr, &thread, None);
            }
        }
    }
    out
}
fn activity_thread(
    out: &mut Vec<Entry>,
    pr: &PullRequest,
    thread: &crate::activity::Thread,
    last_child: Option<bool>,
) {
    out.push(activity_entry(
        &pr.discussion[thread.root],
        thread.root,
        last_child,
        false,
        None,
    ));
    for (i, &index) in thread.replies.iter().enumerate() {
        out.push(activity_entry(
            &pr.discussion[index],
            index,
            Some(i + 1 == thread.replies.len()),
            false,
            Some(last_child == Some(false)),
        ));
    }
}
fn activity_entry(
    entry: &DiscussionEntry,
    index: usize,
    last_child: Option<bool>,
    children: bool,
    reply_rail: Option<bool>,
) -> Entry {
    let content = if let DiscussionKind::Inline(location) = &entry.kind {
        let location = if reply_rail.is_some() {
            format!("@{}", crate::activity::label(&entry.author))
        } else {
            crate::activity::inline_location(location, true)
        };
        Content::Inline {
            location_bytes: location.len(),
            line: format!(
                "{location}{} — {}",
                if matches!(&entry.kind, DiscussionKind::Inline(l) if l.thread.as_ref().is_some_and(|t| t.resolved == Some(true)))
                {
                    " ✓"
                } else {
                    ""
                },
                crate::activity::preview(&entry.body)
            ),
            last_child,
            reply_rail,
        }
    } else {
        Content::Activity {
            lines: [
                crate::activity::sidebar_label(entry),
                crate::activity::date(entry),
                crate::activity::preview(&entry.body),
            ],
            has_children: children,
        }
    };
    Entry {
        content,
        target: Target::Activity(entry.key(index)),
    }
}
#[cfg(test)]
#[path = "../tests/unit/sidebar.rs"]
mod tests;
pub fn status(status: &str) -> &'static str {
    match status {
        "added" => "A",
        "removed" => "D",
        "renamed" => "R",
        "modified" | "changed" => "M",
        "copied" => "C",
        _ => "?",
    }
}
