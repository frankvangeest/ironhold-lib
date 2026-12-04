---
name: d4-spawnid-tiebreak-facts
description: D4 plan-review facts (2026-12-04) - Bevy 0.18 QueryIter::sort pitfalls, entity FSM is entity-major (co-cause of D5 ties), collision-queue sites green by construction, existing ad-hoc tie-break copies
metadata:
  type: project
---

Verified at `094eff6` (2026-12-04) reviewing `planning/features/d4_spawnid_tiebreak_sim_loops.md`:

- **Bevy 0.18 `QueryIter::sort*`** (`bevy_ecs/src/query/iter.rs:854`): calls `transmute_filtered` every call (new
  `QueryState`, `FilteredAccess` clones; a lens not in the query's access is a *runtime* `assert!` panic, `state.rs:674`), then two
  `Vec`s, then random-access fetch. `QuerySortedIter` gets `world.last_change_tick()`, not the system's `last_run`, so change
  detection inside a sorted iteration is not the system's view. `sort::<&SpawnId>` needs `SpawnId: Ord` (it derives only
  Component/Debug/Clone, `scene_manager/mod.rs:472`) and a required `&SpawnId` lens; `Option` orders `None` first (opposite of
  "no id sorts last"). Cheaper and safer: mutate in query order, collect the writes, stable-sort them only if non-empty.
- **`entity_fsm_interpreter_system` is entity-major** (outer loop entities, inner events, `entity_fsm_interpreter.rs:30-34`):
  its pushed action order follows query order whatever the event order, so it is a co-cause of the D5 ties whose events are
  `{self}`-scoped behaviour bindings (zombie death, spotted). Sorting the upstream event emitter alone cannot turn those tests green.
- **Collision-queue readers** (`collectible.rs:45`, `trigger_zone.rs:38`) follow Rapier pair order; D5's P1/P2 re-append rows
  *after* colliders exist, so Rapier handles do not move and a perturbed scenario is green by construction. Test by feeding the
  queue in two orders. Trigger sensors carry `TriggerZoneId`, not `SpawnId` (a `SpawnId`-typed helper cannot key them).
- Existing ad-hoc tie-breaks the helper should absorb: `nearest_player_pos` (`npc.rs` ~178), `aim_target_capture_system`
  (`targeting.rs:525`), D1's action-bar slot sort. `partial_cmp().unwrap_or(Equal)` (`targeting.rs:415`, `:525`) is not a total
  order (NaN): Rust >= 1.81 `sort_by` may panic on it; use `total_cmp`.
- `dialogue_tick_system` is order-free by inspection (event order drives it; the query is a lookup with `break`).

Code review (2026-12-04, branch at `00e126f`): implementation matched the plan. Facts worth keeping:
- `f32::total_cmp` orders a **negative** NaN before every number; x86 and WASM produce sign-set (or, on WASM, unspecified-sign)
  NaNs from `inf-inf`/`0*inf`. So "total_cmp, NaN is safe" holds only for *no panic*; a nearest-wins loop still needs a finite
  or `<= range` filter. `find_nearest_visible_player` (360-degree FOV, no LOS) has neither; Tab/click/aim filter by `<=`.
- Collecting `Mut<T>` from `iter_mut()` into a `Vec` does not mark changed; only `DerefMut` does.
- A `sort_unstable` mutation is undetectable by small tests (std's unstable sort uses insertion sort for short slices, which
  is stable), so the "stable sort" rule is enforced by review/docs only.

Related: [[d5-two-app-harness-facts]], [[deterministic-container-facts]], [[determinism-networking]]
