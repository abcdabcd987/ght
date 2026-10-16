# Pull-request reading, review, and drafts

> Imported from Project Files `spec/requirements.md`, lines 114–158 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

### Continuous PR reading and diff controls

- **Continuous page:** Show title, metadata, CI, description, timeline activity including commits, and comments before the diff in one continuous scroll.
- **Compact context:** Do not reserve an entire screen for an overview or require a separate overview-to-diff navigation step. A short description should leave room for the diff when the window is large enough.
- **Resume:** Reopening a PR restores the previous reading position rather than always starting at the title.
- **Independent controls:** Keep continuous-page/diff-focus, single-file/all-files, unified/split, surrounding/full-file context, search scope, sidebars, and prose width independent.
- **Focus round trip:** Entering and leaving diff focus preserves the active file and reading location where possible.
- **Inline discussion:** Show comments at their source locations, visually distinct from code through labels, spacing, borders, or backgrounds rather than color alone.
- **Search:** Search beyond currently visible content; clearly identify scope, progress, and incomplete coverage.
- **Revision changes:** When changes are updated, notify the user, preserve the previous reading context and drafts, and identify comments that need checking rather than silently moving them.

### File navigation and review progress

- **Tree or flat list:** Provide a visible toggle between hierarchical and flat file views.
- **Compact directories:** Collapse a single-directory chain such as `src/components/review` into one row while retaining meaningful branching.
- **Change type:** Show `A`, `M`, `D`, or `R` for added, modified, deleted, or renamed files.
- **Reviewed checkbox:** Let users mark and unmark files with keyboard or mouse; display this separately from change type in either list mode.
- **Selective reset:** An updated file loses its reviewed mark; an unrelated file changing must not clear every mark.
- **Independent state:** Opening or scrolling a file does not automatically mark it reviewed, and unmarking it does not discard drafts.

### Writing, drafts, and publication

- **Main-view editors:** Put the overall review message and decision controls in the main view. Place inline-comment and thread-reply editors next to their associated source or discussion.
- **Visible entry cues:** At reply locations, show the key that enters the editor and an equivalent clickable affordance.
- **Comfortable writing:** Use substantial multiline writing areas that respect the prose-width limit rather than cramped single-line boxes.
- **Independent drafts:** Preserve separate drafts for the overall review message, each new inline comment, each general conversation reply, and each thread reply.
- **Automatic preservation:** Leaving an editor, changing views or PRs, and normally closing and reopening ght must preserve saved text without a separate Save action.
- **Draft versus staged:** Distinguish unfinished text from comments explicitly queued for review submission; preserve both.
- **Explicit inclusion:** Submit the overall review message and selected staged comments with approve, comment, or request-changes/block. General replies are separate and must not be silently bundled.
- **No implicit publication:** Navigation, closing an editor, Escape, and ordinary Enter in multiline text never publish.
- **Explicit discard:** Confirm before discarding nonempty text. Cancelling a view or operation is not consent to delete a draft.
- **Save feedback:** Distinguish saving, saved, and failed states; never claim unsaved text is safe.
- **Publication safety:** Retain content after a failed or uncertain send, check the outcome before retrying, and clear only confirmed sent compositions.
- **Browser durability disclosure:** Explain what “saved on this device” means and warn when persistent saving is unavailable. Do not promise recovery after the user clears site data.
- **Recovery:** Offer export of unsent text and settings, independently of cache cleanup. A failed save must leave a visible recovery path.

### Timeline and comment sidebar

- **Navigation only:** The right sidebar is an overview, not the review-decision form or staged-comment editor.
- **Immediate jumps:** Up/Down selects the previous/next entry and jumps the main pane without requiring Enter.
- **Stable focus:** Keep focus in the sidebar during those jumps so repeated navigation scans successive entries.
- **Mouse equivalent:** Clicking an entry selects it and navigates to the same destination.
- **Visible destination:** Highlight the selected entry and make its destination identifiable.
- **Draft continuity:** Navigating to a discussion neither enters its editor nor sends or discards a draft.
