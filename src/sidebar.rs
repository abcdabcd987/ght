//! Visual sidebar rows have explicit targets, not interchangeable file indexes.
use crate::{document::Section, domain::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Section(Section),
    File(usize),
    Directory(String),
    Activity(ActivityKey),
    Divider,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub label: String,
    pub target: Target,
}
impl Entry {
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
#[derive(Default)]
struct Node {
    file: Option<usize>,
    children: BTreeMap<String, Node>,
}
pub fn entries(pr: &PullRequest, tree: bool, collapsed: &BTreeSet<String>) -> Vec<Entry> {
    let mut out = vec![
        Entry {
            label: "PR Description".into(),
            target: Target::Section(Section::Description),
        },
        Entry {
            label: "Changed files".into(),
            target: Target::Divider,
        },
    ];
    if !tree {
        out.extend(pr.files.iter().enumerate().map(|(i, f)| Entry {
            label: f.path.clone(),
            target: Target::File(i),
        }));
    } else {
        let mut root = Node::default();
        for (i, file) in pr.files.iter().enumerate() {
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
                        label: format!(
                            "{}{} {name}/",
                            "  ".repeat(depth),
                            if collapsed.contains(&path) {
                                "▸"
                            } else {
                                "▾"
                            }
                        ),
                        target: Target::Directory(path.clone()),
                    });
                    if !collapsed.contains(&path) {
                        visit(child, &path, depth + 1, collapsed, out);
                    }
                }
                if let Some(file) = child.file {
                    out.push(Entry {
                        label: format!("{}  {name}", "  ".repeat(depth)),
                        target: Target::File(file),
                    });
                }
            }
        }
        visit(&root, "", 0, collapsed, &mut out);
    }
    out.push(Entry {
        label: String::new(),
        target: Target::Divider,
    });
    out.push(Entry {
        label: "Activity".into(),
        target: Target::Section(Section::Discussion),
    });
    for (index, entry) in pr.discussion.iter().enumerate() {
        out.push(Entry {
            label: crate::activity::sidebar_label(entry),
            target: Target::Activity(entry.key(index)),
        });
    }
    out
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
