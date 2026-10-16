# Navigation, reading, and background activity

> Imported from Project Files `spec/requirements.md`, lines 81–113 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

### Navigation, layout, and reading

- **Immediate interaction:** Keep scrolling, navigation, and selection responsive while loading, searching, or preparing other content.
- **Discoverable keyboard and mouse:** Show primary actions and shortcut cues where relevant; the help screen supplements rather than replaces discoverability.
- **No function-key shortcuts:** Every keyboard action, including menu access, must be available without F-keys or an Fn modifier.
- **Permanent chrome:** Always show the menu bar and status bar, including in focus modes and when sidebars are hidden.
- **Independent layouts:** Support side-by-side, stacked, and automatic main-pane arrangements, with independently toggleable left file and right timeline/comment sidebars.
- **Diff presentation:** Offer unified and side-by-side diffs, a clear divider, readable wrapping, and understandable correspondence between sides.
- **Visual clarity:** Provide syntax highlighting, change and selection indicators, and useful real images such as user pictures.
- **Themes:** Offer selectable color themes that retain their intended colors rather than unexpectedly inheriting a terminal palette.
- **Stable presentation:** Avoid flashing, blanking during refresh, leftover images, and unexpected movement of the content being read.
- **Readable prose:** Provide a configurable maximum width for descriptions, comments, previews, and editors. Wrap to the smaller of that limit and available space without truncating or changing the original text.
- **Focus continuity:** Make the focused pane obvious and preserve reading location, selected item, and draft text through resizing and layout changes.

### Selection and copying

- **Source-aware selection:** Select source text rather than a rectangular screen area.
- **Logical lines:** A source line wrapped onto several displayed rows remains one logical line for selection and copying.
- **Pane isolation:** Selection in one code pane excludes its gutter, the divider, the other pane, and inline discussion blocks.
- **Faithful copying:** Copy selected source text with its original line breaks, not display-only wraps or decorative text.
- **Continuity:** Keep selection attached to the same source through scrolling, resizing, and presentation changes.

### Lists and background activity

- **Preview versus open:** Selecting a PR or issue updates a preview without leaving the list. Opening a PR replaces the list/preview workspace with that PR's dedicated page.
- **Bounded anticipation:** Prepare likely next destinations, such as adjacent previews, rather than scanning or downloading the entire result set.
- **Local loading cues:** Place loading states in the affected field or pane when possible.
- **Global activity cues:** Put activities without a clear destination in the permanent status bar.
- **Preparation visibility:** Show background repository preparation and its paused, failed, or ready state without covering the content being read. A failure should offer retry while leaving available reading paths usable.
- **Previously loaded content:** Display it promptly with a freshness cue and keep it visible during refresh or a refresh failure.
- **No redundant downloads:** Reuse unchanged content where possible without falsely claiming it is current.
- **No stale-result takeover:** Finishing a request for a previously selected item must not replace the current preview.
