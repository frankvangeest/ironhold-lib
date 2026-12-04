---
name: panels-open-refcount-leak
description: FIXED - LoadedInventoryUi.panels_open u8 refcount replaced by an idempotent open_panels BTreeSet; two OpenContainers in one drain now just re-target the panel
metadata:
  type: project
---

**Status (verified 2026-12-04, D4 review):** fixed. `LoadedInventoryUi` now holds `open_panels: BTreeSet<PanelKind>`
(`capabilities/inventory.rs`), `blocking_panel()` finds a modal one; `runtime/sim_clock.rs` says holds are idempotent set
members "never a counter: a counter can leak, as the old `panels_open` counter did". Two `OpenContainer`s in one drain now
leave the panel on the later one (D4 documents: the chest whose id sorts last).

History: `panels_open: u8` was incremented by every `Open*` and never guarded, so two interactables in range answering with
`OpenContainer` leaked an increment and soft-locked interact, pickup and Tab for the scene.

**How to apply:** don't cite the soft-lock as live. Still live: `interactable_system` fires for every in-range interactable
(see [[interactable-multifire-and-floatingtext-despawn]]); the "last OpenContainer wins" rule only holds when both handlers
live in the same interpreter (see [[d4-tiebreak-residuals]]).
