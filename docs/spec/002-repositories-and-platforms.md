# Repository access and platform requirements

> Imported from Project Files `spec/requirements.md`, lines 41–80 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

### Core workflows and access

- **Read code:** Browse repository files and read source comfortably without repeatedly returning to GitHub's interface.
- **Review changes:** Read PR descriptions, activity including commits, diffs, and comments; write inline comments and replies; stage review comments and submit them with a review decision.
- **Inspect CI:** See CI status and running-job logs in the same workflow. Identify supported providers and clearly distinguish live output, periodically updated output, completed logs, and unavailable logs.
- **Use issues:** List and preview issues. Creation, editing, labels, assignment, and closing remain unscoped.
- **Authorized access:** Work with repositories the user is authorized to access, including private repositories.
- **Use available content:** Prefer suitable content already on the device and obtain missing content remotely without waiting for local preparation. Keep remotely obtained content for reuse even before broader repository preparation finishes.
- **Automatic preparation:** Begin preparing useful local repository content in the background when the user opens a repository or PR, within the configured resource policy. This is normal behavior, not restricted to explicit offline requests or recovery from a remote limitation.
- **Protect existing work:** Browsing and reviewing must not change the user's active branch, staged changes, or working files.

### Large repositories and large documents

- **Repository-scale target:** Support repositories on the scale of `torvalds/linux`, not only small projects.
- **No full-download prerequisite:** Open repository metadata, directories, files, and available PR content without requiring the whole repository or its complete history to be downloaded first.
- **Adaptive preparation:** A small repository may be prepared completely in the background; a large or unknown-size repository should start with a bounded useful portion and expand as needed. Neither strategy may delay first useful content.
- **Progressive access:** Obtain requested content promptly while broader preparation proceeds independently. Scanning previews must not trigger substantial preparation of every listed repository or PR.
- **Increasing local reuse:** Repeated and nearby reads should increasingly use available local content rather than repeatedly wait for remote requests.
- **Foreground priority:** Background downloads and preparation must not materially impair scrolling, navigation, requested-content loading, or draft saving. Slow or failed preparation must not remove content that is already usable.
- **Seamless readiness:** Begin using newly available local content without changing the revision under review, resetting the reading position, losing selection, or disturbing drafts.
- **Responsive partial availability:** Let the user navigate and read available content while more content is loading; keep progress, failure, cancellation, and retry visible.
- **Truthful coverage:** Distinguish complete results from incomplete or unavailable content. Missing files or context must not look like empty content; an unfinished search must not report a definitive “no matches.”
- **Resource control:** Let users inspect and limit ght's stored content, pause or disable background preparation, and remove disposable content without losing drafts or settings.
- **Large-download control:** Make preparation scope and progress visible, including when size is unknown. Normal preparation within the configured policy need not ask for approval each time; require an explicit choice before exceeding that policy or starting a substantially broader download.
- **Remote-service limits:** Avoid unnecessary remote requests and reduce speculative work when service limits approach. Keep local content useful and explain when unavailable content must wait.
- **Million-line target:** Support viewing and navigating a diff of approximately one million lines without sustained interaction lag. Treat this separately from repository-size support.
- **Difficult content:** Handle many small files, a very large file, unusually long lines, wrapped content, and long logs without making the rest of the application unresponsive.
- **Offline clarity:** Keep already available content useful when offline and identify what is unavailable. Do not imply that a partly stored repository is a complete offline copy.

### Terminal and browser experience

- **Two first-class environments:** Provide a real-terminal application and a browser application for the core workflows. Browser support must influence the initial design rather than become a separate later product with different review semantics.
- **Terminal feel, not terminal restrictions:** Retain compact information density, keyboard navigation, menus, status, and visual identity in the browser while allowing appropriate browser-native text entry and interaction.
- **No local installation prerequisite:** Browser reading must not require local Git tools, a local checkout, or a terminal connection.
- **Same user meaning:** Reading positions, selections, drafts, staged comments, and publication controls must behave consistently across environments; pixel-identical rendering is not required.
- **Browser conventions:** Support browser zoom, text composition, clipboard permissions, and Back/Forward navigation without silently losing drafts or intercepting ordinary text entry.
- **Honest capability differences:** Explain unavailable environment-specific features and provide an actionable path. Do not present an unsupported action as successful.
- **Modern targets:** Target current software and capabilities. Publish the supported environments and explain missing requirements; legacy compatibility is not a priority.
- **No implied synchronization:** Browser and terminal availability do not automatically imply that settings, drafts, or cached content synchronize between devices.
