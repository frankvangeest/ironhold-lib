---
name: d4-tiebreak-residuals
description: Where D4's "ties go to the id that sorts first" does NOT hold - global-vs-entity FSM split, composite children with no SpawnId, trigger exit/enter interleave, click-select untested
metadata:
  type: project
---

Read from code 2026-12-04 (D4 review, `feature/d4_spawnid_tiebreak_sim_loops`, `runtime/ordering.rs`). Not run.

- **Cross-interpreter order beats id order.** `fsm_interpreter_system` (global `state_machine.ron`, event-major) pushes all
  its actions before `entity_fsm_interpreter_system` (entity-major, id-sorted). Two interactables whose `OpenContainer`
  handlers live in different interpreters resolve global-first, whatever the ids: "panel ends on the id that sorts last" is
  only true when both are wired the same way (and with no `EmitEvent` hop in one of them).
- **Composite nested children have no `SpawnId`** (`scene_loader.rs` nested `spawn_prefab_instance`, never
  `tag_spawned_entity`) but can carry `StatMap`/`NpcAgent` (npc_id = prefab key). They sort as `None`/equal and keep query
  order: "only hand-built test entities lack an id" (ordering.rs doc) is wrong.
- **Trigger zones sort by zone id across enter AND exit**: crossing from `zone_b` into `zone_a` in one tick now emits
  `entered:zone_a` before `exited:zone_b`, deterministically - an "exit clears, enter sets" region variable ends cleared.
  Exits-before-enters (key `(started, id)`) is the safer order.
- **Click-select tie** (`click_select_capture_system`) has no test that goes red if its `cmp_dist_then_id` is reverted;
  only the pure helper is unit-tested.
- `cmp_dist_then_id` uses `total_cmp`: a NEGATIVE NaN sorts before every finite distance (x86 default NaN is negative);
  `find_nearest_visible_player` does not filter non-finite distances (tab/click/aim do, via `<=` range checks).

**How to apply:** when a later feature (R1 nearest-only interact, R5 event-major entity FSM, replay) claims id order end to
end, check these four first. Related: [[npc-id-vs-spawn-id]], [[d5-harness-perturbation-blind-spots]].
