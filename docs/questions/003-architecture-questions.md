# Open architecture decisions

> Imported from Project Files `design/architecture.md`, lines 510–520 (October 2026 discussions). This preserves the longer-term record; see [the current prototype scope](../spec/000-first-prototype.md) and [temporary defaults](../questions/000-prototype-defaults.md) for implementation now. Recommendations are not automatically approved or implemented.

## Decisions still needed

- **Deployment trust:** Approve hosted versus self-hosted gateway scope, or require client-only web. This controls private auth and the fallback for API-truncated comparisons.
- **Current-environment matrix:** Name the current terminal/browser/OS combinations to qualify; no legacy tail is assumed.
- **Durability and synchronization:** Decide whether device-local acknowledged saving plus export meets the draft requirement, or whether remote backup/sync must ship.
- **Budgets and baselines:** Set reference hardware/network and numerical latency, memory, cache, repository, and prefetch budgets after initial measurements.
- **Adaptive preparation policy:** Engineering must qualify small/full versus large/bounded thresholds, initial scope/history depth, proactive warming, persistence, and contention controls. Automatic preparation is the agreed direction; these implementation parameters are not yet approved.
- **Concurrent editing:** Approve the simple one-writer/read-only-secondary proposal or require collaborative multi-tab/multi-process draft editing.
- **Native dependencies and CI:** Decide native Git/`gh` installation expectations and first live-log provider.

The research supports a concrete architecture proposal, not proof of performance or compatibility. Keep requirements, proposed mechanisms, approved decisions, and measured evidence visibly separate as implementation begins.
