# ght documentation

Start with [the first prototype](spec/000-first-prototype.md), [the implementation plan](design/000-engineering-plan.md), and [temporary defaults](questions/000-prototype-defaults.md).

Before changing UX, read [UX principles and prior corrections](spec/007-ux-principles.md)
and the repository's [UX contract](../AGENTS.md#ux-contract). These incorporate later
human corrections and take precedence over historical interaction proposals.
The [CI log and opening-latency investigation](design/030-ci-reading-diagnosis.md)
records reproduced slice029 failures and the remaining correction order; it is
diagnosis, not a claim that those fixes have shipped.
The [review groups and local actions iteration](design/031-review-groups-and-local-actions.md)
records exact review membership, contextual controls, and explicit unresolve confirmation.

For the delivered slice, see [prototype qualification](design/008-prototype-qualification.md)
and the [README](../README.md) for installation, keys, and recovery.
The subsequent [reading iteration](design/009-reading-iteration.md) adds progressive
loading, PR URLs, split/continuous diffs, Markdown, themes, and sidebar controls.
The [local Git iteration](design/013-local-git.md) adds asynchronous missing-patch
recovery, context/full-file reads, repository search and local review checkpoints,
with exact-object acquisition and measured limits.

The numbered files below split the existing Project Files documents into repository-owned topics. They preserve earlier requirements, proposals, evidence links, and unanswered questions. Historical research is not fresh verification or approval of a dependency graph. The current milestone documents take precedence over old delivery sequencing and the research-only restriction.

## Source and coverage map

Ranges are inclusive lines of the originals as imported. Every original line is covered once; content is preserved apart from headings/provenance and references to the relocated documents.

| Document | Original | Lines |
|---|---|---|
| [Product direction](spec/001-product-direction.md) | `spec/requirements.md` | 1–40 |
| [Repository access and platform requirements](spec/002-repositories-and-platforms.md) | `spec/requirements.md` | 41–80 |
| [Navigation, reading, and background activity](spec/003-navigation-and-reading.md) | `spec/requirements.md` | 81–113 |
| [Pull-request reading, review, and drafts](spec/004-pull-request-review.md) | `spec/requirements.md` | 114–158 |
| [Settings and first-run setup](spec/005-settings-and-onboarding.md) | `spec/requirements.md` | 159–182 |
| [Proposed interaction and product acceptance](spec/006-interaction-and-acceptance.md) | `spec/requirements.md` | 183–262 |
| [Open product decisions](questions/002-product-questions.md) | `spec/requirements.md` | 263–274 |
| [Cross-platform direction and technology survey](design/001-direction-and-survey.md) | `design/architecture.md` | 1–90 |
| [Shared components and typed contracts](design/002-components-and-contracts.md) | `design/architecture.md` | 91–206 |
| [Asynchronous repository acquisition](design/003-repository-acquisition.md) | `design/architecture.md` | 207–310 |
| [Browser networking, storage, and recovery](design/004-browser-and-storage.md) | `design/architecture.md` | 311–384 |
| [Settings and first-run design](design/005-settings-design.md) | `design/architecture.md` | 385–435 |
| [Responsiveness, execution, and correctness](design/006-execution-and-correctness.md) | `design/architecture.md` | 436–484 |
| [Long-term qualification gates](design/007-qualification-gates.md) | `design/architecture.md` | 485–509 |
| [Open architecture decisions](questions/003-architecture-questions.md) | `design/architecture.md` | 510–520 |
| [Historical implementation decision register](questions/001-decision-register.md) | `research/implementation-decisions.md` | 1–94 |
| [Initial native implementation research](design/020-native-library-research.md) | `research/implementation-research.md` | 1–251 |

## Source snapshots

SHA-256 digests identify the exact original files used for this split; originals remain in Project Files.

- `spec/requirements.md`: `5caa8e87db03630866277e3f94717be85eb0997bce0ab934b4671c57093cc10a`
- `design/architecture.md`: `c6a5cdc61985be917ec22c6cc855d99c41fa26f8d0b123fe6b6fced6be7aa669`
- `research/implementation-decisions.md`: `b3bb91939527cec1c12df3813565c2613c250f9f2d3602201d138f10934320c4`
- `research/implementation-research.md`: `ea16d37e5c365c337d36ac746d26891460384823407c031a115397660b1c022e`

## Discussion provenance

- [UX and engineering principles](https://www.perplexity.ai/search/5a8e952d-8f2a-4732-8b3c-a0b5e51d2885)
- [Implementation research](https://www.perplexity.ai/search/86853ef6-d598-4d07-8786-a06bee49d0db)
- [Cross-platform and acquisition clarifications](https://www.perplexity.ai/search/016afd8a-92ba-42a2-9438-174ad4b4a958)
- [Prototype kickoff](https://www.perplexity.ai/teammate/db3b5d21-e3d5-415d-8c7c-ad54637d9fa5)
