---
name: d5-two-app-harness-facts
description: D5 two-App determinism plan-review facts (2026-12-03) - Bevy 0.18 allocator/table order vs perturbation, observation points, executor drain blind spot, extra D4-class sites
metadata:
  type: project
---

Facts verified at `1d18ed4` (2026-12-03) while reviewing `planning/features/d5_two_app_determinism_smoke.md`:

- **Bevy 0.18 `EntityAllocator`** (`bevy_ecs/src/entity/mod.rs:704`) is a LIFO free list. Spawn+despawn throwaways changes `Entity` ids
  only; **query order is archetype-creation order then table-row order, never `Entity` index**. Churn before the scene loads in other
  archetypes leaves the scene's query order untouched. To reorder rows: insert+remove an inert *Table* component per entity in a seeded
  order (removal re-appends at the table end). To reorder archetypes: a permanent inert marker on a seeded subset, or an `On<Add, SpawnId>`
  observer so runtime spawns are perturbed too.
- Realistic sources of that divergence across peers: Update-side cosmetic spawns at render rate (ids), async asset completion moving
  entities between archetypes at different ticks (`resolve_pending_behaviors`, behaviour-asymmetry B).
- Row/archetype perturbation also changes Rapier collider insertion order (handles, contact/event order) - outside our code; keep
  physics scenarios unperturbed or classify separately.
- **Executor drains in `while let Some(a) = queue.pop()`** (`action_executor.rs`), and `UseItem` front-inserts its effects mid-drain, so a
  pre-executor `ActionQueue` snapshot is NOT "actions run". Only a hook in the executor sees them.
- `default_panel_actions_system` pushes after `flush_pending_intent_system`; the snapshot point in `schedule.rs`'s D5 doc names only the
  flush (stale). Snapshot must be `.after(default_panel_actions_system).before(action_executor_system)`.
- `GameVariables` is a std `HashMap` (lookup-only) - a digest must sort it. `SpawnRegistry.entities` is a BTreeMap. `Action` holds no `Entity`.
- `collect_step_events` (`scene_ready_order.rs`, pub) gives the interpreters' exact reordered view; a recorder can call it.
- Native tests run Bevy's MultiThreaded executor (default features); web is single-threaded. `set_executor_kind` per App is a cheap
  extra perturbation for scheduling races.
- A test-only recorder in its own test binary cannot affect `schedule_order_tests` (separate `setup_test_app`); "it still passes" is
  vacuous - the real check is comparing the ironhold system order with and without the recorder via `support::inspect_schedule`.
- Query-order sites beyond D4's five: `despawn_timer_system` (pushes `Despawn` in query order), `resolve_pending_behaviors_system`
  (entry_actions in query order), `stat_modifier_system` per-entity expiry, collision-queue order (Rapier handle order).

Related: [[deterministic-container-facts]], [[fixed-tick-pipeline-facts]], [[determinism-networking]]

**Code review of the shipped harness (2026-12-03, `feature/d5_two_app_determinism_smoke`):**
- **One-shot perturbation is erased by runtime inserts.** P1/P2 run once before the script; any query over a component inserted at runtime
  (`DespawnTimer` via `SetDespawnTimer`, behaviour resolve, corpse/burst spawns) gets row/archetype order from command-apply order = action order,
  so those sites are green *by construction* (the despawn-timer and burst "tie" tests cannot fail on query order). Fix shape: re-apply P1 every
  tick from a seeded `FixedFirst` system and/or an `On<Add, SpawnId>` observer.
- **"Unordered + no data conflict => order unobservable" is false for Commands**: `ApplyDeferred` applies buffers in topological index order, so a
  registration change (the recorder, a cfg/feature system) reorders spawns/inserts -> rows, archetype creation, ids. `conflicting_systems()` does
  not see Commands. Cheap evidence: a P4 that registers inert no-op systems to shift tie-breaks.
- `ExecutedActionLog` logs at pop, before the match: it is "dispatched", including refused (`continue`) and deferred (Spawn, LoadScene) actions.
- Digest omits `LoadedStats`, `CooldownMap`, `CurrentTarget`, `NpcAgent`, `ActiveDialogue`, `MerchantStockState` (keyed by `Entity`!),
  velocities, non-`SpawnId` entities. `PlayerTarget` is `Option<String>` (no id leak). `StatMap`/`LoadedStats` are `IndexMap`.
- The digest lives in `tests/support` and reads RON with `std::fs`: unusable in a browser; the cross-platform harness needs it in core.
