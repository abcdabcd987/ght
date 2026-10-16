# Shared components and typed contracts

> Imported from Project Files `design/architecture.md`, lines 91–206 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Shared core and platform boundaries

### Architecture

```text
 Terminal events -> Native input adapter --+
                                          +-> typed actions -> Rust workflows
 Browser events -> Web input adapter -----+                      |
                                                        semantic view projection
                                                       /                       \
                                             Ratatui renderer             Web DOM renderer

 Rust workflows -> document / review / config / acquisition / task policy
                                 |
                        narrow effect contracts
                      /                         \
 Native host: Git, HTTP, SQLite, files     Web host: Fetch, IDB, OPFS, workers
                                                   |
                                      optional authenticated gateway
```

This is a module boundary, not a requirement for a crate or process per box. Start with a small workspace containing a portable core and two explicit host entry points; extract additional crates only when dependency isolation or reuse warrants it.

| Component | Owns | Must not know |
|---|---|---|
| `AppSession` and workflow components | PR/code/issue/CI flows, focus intent, navigation, typed actions, current snapshots | SQL, Git command lines, terminal escape codes, DOM nodes |
| `DocumentEngine` | Immutable source, block/line indexes, source anchors, diff correspondence, search coverage, shared wrap algorithms | Credentials, transport, draft deletion authority |
| `ViewProjection` | Addressable blocks, visible fragments, styles by semantic role, controls, labels, source hit targets | Native paths, browser storage, HTTP responses |
| Native/web renderers | Platform geometry, painting, text metrics, accessible controls, host input normalization | Repository preparation or publication policy |
| `AcquisitionCoordinator` | Local-first reads, API fallback, proactive preparation, per-object readiness, deduplication, provenance, exact identity matching, completeness | Renderer internals or editor text |
| `RepositoryPreparationPlanner` | Desired local coverage, full/partial/shallow strategy, existing-store reuse, preparation budgets and priorities | UI geometry, publication authority, raw credential material |
| `ReviewSession` | Independent compositions, staged state, reviewed fingerprints, checked anchors, publication reconciliation | Worktree paths, visual row numbers, raw HTTP |
| `SettingsService` | Typed values, validation, defaults, changes, source provenance, effective configuration | Renderer widgets or repository content execution |
| `DraftStore`, `ConfigStore`, `CacheStore`, `ContentStore` | Separate persistence contracts and acknowledgements | Global UI state; cache code must not receive draft deletion capability |
| `ManagedRepositoryStore` | App-owned native repositories, leases, optional worktree materialization, recovery | User checkout mutation authority |
| Host assembly | Concrete implementations, task execution, credentials, shutdown, storage roots | Hidden global service location |

### Semantic, not cell-based, rendering interface

The portable projection should contain items such as `CodeFragment`, `ProseBlock`, `ThreadBlock`, `EditorSlot`, `MenuItem`, and `ActivityStatus`. Stable IDs and source spans accompany them so a renderer can report a meaningful action without reverse-engineering a painted string.

- **Shared behavior:** One selection model, review state machine, copy operation, configuration validation, and navigation policy. Native and browser input both produce the same typed actions.
- **Platform layout:** Native uses cells; web uses CSS pixels and browser font metrics. Share line-breaking rules and source mapping where useful, but let each host supply measurements rather than assuming identical glyph widths.
- **Source selection:** Hit testing resolves to snapshot/path/side/source offsets. Copy reads the underlying source, never a terminal buffer or DOM `textContent` spanning adjacent panes.
- **Web editing:** Use an actual textarea or qualified browser editor for review prose, with composition/IME handling, paste, undo, and focus semantics. Feed acknowledged edit revisions into the shared draft owner.
- **Native editing:** Reuse a qualified terminal text control behind the same composition contract. A widget's internal draft buffer is not the persistence model.
- **Accessibility:** Web controls carry semantic roles and labels; preserve keyboard focus and zoom. Keep pixel/cell output separate from the meaningful document structure.
- **Untrusted content:** Sanitize Markdown/HTML, paths, links, log escapes, and images independently for DOM and terminal output. Never render repository HTML as trusted UI or forward arbitrary terminal control sequences.
- **Navigation:** Web history entries identify repository/PR/source destinations. Back/Forward changes workflow state without discarding compositions; reloading does not imply publication.

### Narrow typed contracts

The following is an interface sketch, not compiled implementation code. Concrete host assemblies should use ordinary composition and static dispatch where practical; the shared contracts must not impose native `Send`, filesystem paths, or Tokio types on browser implementations.

```rust
/// Immutable identity after resolving a moving branch/PR reference.
struct SnapshotId {
    access: AccessContextId,
    repository: RepositoryId,
    commit: CommitOid,
}

/// The comparison policy is part of identity, not a rendering preference.
enum ComparisonSpec {
    Direct { base: SnapshotId, head: SnapshotId },
    PullRequest {
        base_tip: SnapshotId,
        head: SnapshotId,
        merge_base: CommitOid,
    },
}

/// Only source coordinates may become review publication coordinates.
struct SourceAnchor {
    comparison: ComparisonId,
    path: RepoPath,
    side: DiffSide,
    range: SourceRange,
}

/// Partial data is useful but cannot satisfy a complete-result claim.
enum Coverage {
    Complete,
    Partial { known: CoverageSet, missing: MissingScope },
}

/// Reading does not grant checkout or deletion capabilities.
trait RepositoryContent {
    async fn list_tree(&self, at: TreeRequest) -> Result<TreePage, ReadError>;
    async fn read_blob(&self, at: BlobRequest) -> Result<BlobHandle, ReadError>;
}

/// CAS prevents old saves or another writer from erasing newer text.
trait DraftStore {
    async fn save(
        &self,
        edit: DraftEdit,
        expected: DraftVersion,
    ) -> Result<SaveReceipt, DraftSaveError>;
}

/// Native capability, deliberately absent from generic content readers.
trait WorkspaceMaterializer {
    async fn acquire(
        &self,
        request: MaterializationRequest,
    ) -> Result<ManagedWorkspaceLease, WorkspaceError>;
}
```

Use wide logical offsets and checked conversions at native and WASM boundaries, including JavaScript number conversion. An active blob lease guarantees readable bytes for its lifetime; it is not an arbitrary pathname that cleanup may remove.

Construct comparison values through checked constructors that require compatible repository/access identities. `DraftSaveError` must distinguish conflicting versions from quota, permission, unavailable-storage, and other persistence failures; neither conflict handling nor a transport error may be converted into a successful save receipt.

Keep geometry and paint-generation identifiers out of publication APIs. Add negative type tests showing that a `DisplayRow`, unvalidated remote payload, or unchecked draft cannot be passed as a valid review anchor or ready-to-send review.
