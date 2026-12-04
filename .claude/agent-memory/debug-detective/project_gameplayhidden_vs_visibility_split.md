---
name: project-gameplayhidden-vs-visibility-split
description: R1 (2026-12-04) added sim-owned GameplayHidden for interact only; targeting still reads Visibility::Hidden, and the animation-guard reveal can leave an entity visible yet GameplayHidden
metadata:
  type: project
---

Since R1 (`feature/interact_nearest_only`, 2026-12-04) "hidden" has two sources of truth:
`GameplayHidden` (inserted/removed only by `Action::SetEntityVisible`, read by `interactable_system`)
and `Visibility::Hidden` (read by `targeting.rs` `is_hidden_target` and friends, which the animation
guard also sets at spawn on every `animation_policy` entity until asset IO finishes).

**Why:** R1 avoided `Visibility` in the tick for determinism but did not migrate targeting. Also,
per [[project-visibility-hide-overridden-by-reveal-and-unparented-widgets]], the guard's reveal
re-inserts `Visibility::Inherited`, so a designer hide issued before the asset loads leaves the
entity visible on screen but still `GameplayHidden` (F does nothing, counts as a miss).

**How to apply:** when reviewing anything that asks "is this entity hidden/dead", check which flag it
reads; flag new `Visibility` reads in fixed-tick systems. Only `SetEntityVisible(true)` clears the
marker (respawn via a fresh `Spawn` gets a new entity, so no leak).
