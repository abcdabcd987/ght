//! A sidebar row is not a file index. Collapsing folders cannot change identity.
use crate::domain::ChangedFile;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug)]
pub struct Entry {
    pub label: String,
    pub file: Option<usize>,
    pub directory: Option<String>,
}
#[derive(Default)]
struct Node {
    file: Option<usize>,
    children: BTreeMap<String, Node>,
}
pub fn entries(files: &[ChangedFile], tree: bool, collapsed: &BTreeSet<String>) -> Vec<Entry> {
    if !tree {
        return files
            .iter()
            .enumerate()
            .map(|(i, f)| Entry {
                label: f.path.clone(),
                file: Some(i),
                directory: None,
            })
            .collect();
    }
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
                    label: format!(
                        "{}{} {name}/",
                        "  ".repeat(depth),
                        if collapsed.contains(&path) {
                            "▸"
                        } else {
                            "▾"
                        }
                    ),
                    file: None,
                    directory: Some(path.clone()),
                });
                if !collapsed.contains(&path) {
                    visit(child, &path, depth + 1, collapsed, out);
                }
            }
            if let Some(file) = child.file {
                out.push(Entry {
                    label: format!("{}  {name}", "  ".repeat(depth)),
                    file: Some(file),
                    directory: None,
                });
            }
        }
    }
    let mut out = Vec::new();
    visit(&root, "", 0, collapsed, &mut out);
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
