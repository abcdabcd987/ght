# Product direction

> Imported from Project Files `spec/requirements.md`, lines 1–40 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

Updated October 10, 2026. This specification defines user-visible behavior for ght in a real terminal and in a browser. Technical mechanisms and engineering constraints belong in [architecture survey](../design/001-direction-and-survey.md); proposed interaction details remain explicitly labeled rather than silently becoming approved choices.

## Problem statement

The user relies heavily on GitHub for code reading, PR review, and CI inspection, but finds the web experience slow, particularly for large diffs. ght should make these workflows responsive and discoverable without waiting for a complete repository download or requiring complex setup or memorization of a help screen.

## Goals

- **Fast reading:** Show useful content without waiting for repository preparation, then accelerate continued browsing through automatic background preparation and local reuse. Keep scrolling, selection, and navigation responsive for large repositories and very large changes.
- **Consistent experience:** Offer the same core reading and review workflows in a real terminal and a terminal-feeling browser application.
- **Discoverable interaction:** Make primary actions visible where they apply, with keyboard and mouse access.
- **Safe continuity:** Preserve reading position, review progress, and independent drafts through navigation, refresh, and normal restarts.
- **Low-friction setup:** Let a first-time user reach a repository with sensible defaults and understand where ght keeps its data.

These are product goals, not measured results. The acceptance section defines observable checks; numerical performance targets still need an agreed reference environment.

## Non-goals

- **Source editing:** Repository source editing is outside scope; writing comments and review text is in scope.
- **Complete GitHub parity:** The core workflows do not imply every administrative or repository-management feature.
- **Legacy compatibility:** Do not constrain the experience to support obsolete terminals, browsers, or operating systems.
- **Terminal emulation in the browser:** A terminal-like appearance and interaction model are sufficient; reproducing a terminal emulator is not a product requirement.
- **Unbounded offline mirroring:** Do not mirror every repository encountered or promise complete offline coverage merely because preparation has started. Automatically preparing a complete small repository is allowed; making reading wait for it is not.

## User stories

- **Large-repository reader:** As a reader of a Linux-scale repository, I want to open a file or change without downloading the entire repository first.
- **Continuing reader:** As I continue browsing, I want ght to prepare useful content automatically in the background so later navigation increasingly uses data already on my device.
- **Reviewer:** As a reviewer, I want description, discussion, changes, and drafts in one continuous workspace so I can retain context.
- **Browser user:** As a browser user, I want the same core workflow without installing terminal software or giving ght access to my local folders.
- **First-time user:** As a new user, I want recommended defaults, an understandable storage choice, and a short guide rather than a configuration-file tutorial.
- **Experienced user:** As an experienced user, I want editable configuration files and a settings interface that agree with each other.
- **Interrupted user:** As a user returning after a restart or connection failure, I want my saved drafts and place restored, with unavailable content clearly identified.

## Requirements

The requirements below define the product direction, not a promise that every item ships in the first prototype. Core reading/review, large-repository access, terminal and browser support, settings, onboarding, and draft safety are must-haves for their corresponding release milestones; candidate shortcuts and detailed presentation defaults remain negotiable.
