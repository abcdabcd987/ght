# Prototype defaults and deferred decisions

Status: October 15, 2026. The user has no time for an up-front decision review.
Proceed with reversible, documented defaults and gather feedback from use.
The older question register below is preserved for later milestones; it is not
a questionnaire blocking the first prototype.

| Earlier decision | First-prototype treatment | Revisit when |
|---|---|---|
| D1 environments | Qualify this native Linux build and terminal; document other environments as untested | Actual installation feedback or packaging work |
| D2 live CI | Deferred | PR reading/review is usable |
| D3 native dependencies | Rust build and authenticated `gh`; no Git clone requirement | Packaging or background Git work |
| D4/D7 drafts | Device-local atomic files, separate from cache; visible failure and recovery | User needs synchronization/encryption/stronger backup |
| D5 reviewed marks | Not required for M1 | Reading feedback establishes value |
| D6 performance | Report measured fixture results, not an invented scale guarantee | Large-diff work starts |
| D8 sequence | TUI + PR review first | First prototype is available for use |
| D9 head changes/unknown writes | Reject detected stale heads; retain uncertain intent and block blind resend | Reconciliation UX can be qualified |
| D10 wrapped scrollbar | Per-file unified viewport first | Wrapped/split/document-scale work |
| D11 concurrent writers | One writer per state profile; fail visibly on contention | Multiple-instance editing is needed |
| D12 web trust | No hosted service or web implementation | Browser work is explicitly started |

## Historical instructions that are superseded

The prior research-only restriction ("do not implement; keep documents outside
GitHub") and dual-host-first proposed sequencing no longer govern this milestone.
The user now explicitly asks for repository docs and a working TUI prototype,
with direct default-branch pushes and no PRs.

Longer-term requirements are retained. Deferred does not mean completed,
disapproved, or optional forever. Engineering choices should be made from tests
and actual usage, not escalated as arbitrary crate-choice questions.

Source: [prototype kickoff](https://www.perplexity.ai/teammate/db3b5d21-e3d5-415d-8c7c-ad54637d9fa5).
