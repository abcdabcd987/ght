//! Menus are another input adapter, not another workflow implementation.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
#[derive(Clone, Copy, Debug, Default)]
pub struct Menu {
    pub category: usize,
    pub item: usize,
}
pub const CATEGORIES: [&str; 5] = ["File", "View", "Navigate", "Review", "Help"];
pub struct Item {
    pub label: &'static str,
    pub shortcut: &'static str,
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}
const fn item(label: &'static str, shortcut: &'static str, code: KeyCode) -> Item {
    Item {
        label,
        shortcut,
        code,
        modifiers: KeyModifiers::NONE,
    }
}
impl Item {
    pub fn key(&self) -> KeyEvent {
        KeyEvent::new(self.code, self.modifiers)
    }
}
pub fn items(category: usize) -> &'static [Item] {
    use KeyCode::*;
    const ITEMS: [&[Item]; 5] = [
        &[
            Item {
                label: "Open PR / log / URL…",
                shortcut: "Ctrl+o",
                code: Char('o'),
                modifiers: KeyModifiers::CONTROL,
            },
            Item {
                label: "Refresh",
                shortcut: "Ctrl+r",
                code: Char('r'),
                modifiers: KeyModifiers::CONTROL,
            },
            item("Export private drafts", "x", Char('x')),
            item("Diagnostics", "i", Char('i')),
            item("Back to PR list", "Esc", Esc),
            item("Quit", "q", Char('q')),
        ],
        &[
            item("Unified diff", "1", Char('1')),
            item("Side-by-side diff", "2", Char('2')),
            item("All files / per file", "v", Char('v')),
            item("Tree / flat sidebar", "f", Char('f')),
            item("Rendered / raw Markdown", "m", Char('m')),
            item("Show / hide inline comments", "C", Char('C')),
            item("Themes", "t", Char('t')),
            item("Wider sidebar", "]", Char(']')),
            item("Narrower sidebar", "[", Char('[')),
            item("Local context / full file", "o", Char('o')),
            Item {
                label: "Select terminal screen",
                shortcut: "Ctrl+y",
                code: Char('y'),
                modifiers: KeyModifiers::CONTROL,
            },
        ],
        &[
            item("Files / diff focus", "Tab", Tab),
            Item {
                label: "PR stack",
                shortcut: "Ctrl+k",
                code: Char('k'),
                modifiers: KeyModifiers::CONTROL,
            },
            Item {
                label: "Previous destination",
                shortcut: "Alt+Left",
                code: Left,
                modifiers: KeyModifiers::ALT,
            },
            item("Selected file changes", "d", Char('d')),
            item("PR description", "p", Char('p')),
            item("Activity / discussion", "P", Char('P')),
            item("CI Summary / jobs", "w", Char('w')),
            item("Inline comment → current source", "e", Char('e')),
            item("Fold/unfold selected file", "F", Char('F')),
            item("Toggle locally reviewed", "V", Char('V')),
            item("Next file", "J", Char('J')),
            item("Previous file", "K", Char('K')),
            item("Search this document", "/", Char('/')),
            item("Next match", "n", Char('n')),
            item("Reveal selected source", "z", Char('z')),
            item("Reset horizontal scroll", "0", Char('0')),
            Item {
                label: "Search repository at PR head",
                shortcut: "Ctrl+f",
                code: Char('f'),
                modifiers: KeyModifiers::CONTROL,
            },
        ],
        &[
            item("Comment on source", "c", Char('c')),
            item("Finish review: message and decision", "r", Char('r')),
            item("Saved drafts", "D", Char('D')),
            item("Finish review", "s", Char('s')),
            item("Finish review: Approve", "A", Char('A')),
            item("Reply to selected activity", "R", Char('R')),
            item("New PR conversation comment", "T", Char('T')),
            item("Saved reply drafts", "I", Char('I')),
            item("Resolve / unresolve selected thread", "U", Char('U')),
            item("Mark local reviewed-head checkpoint", "B", Char('B')),
            item("Changes since local checkpoint", "b", Char('b')),
        ],
        &[
            item("Keyboard help", "?", Char('?')),
            item("Diagnostics", "i", Char('i')),
        ],
    ];
    ITEMS[category.min(4)]
}
