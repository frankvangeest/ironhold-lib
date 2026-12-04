---
name: spawnid-tiebreak-pattern
description: D4 entity-order tie-break (runtime/ordering.rs cmp_id / cmp_dist_then_id, SpawnId Ord) - designer surface is the RON id itself; what to check when a new sim loop or a new engine-generated id appears (reviewed 2026-12-04)
metadata:
  type: project
---

D4 (feature/d4_spawnid_tiebreak_sim_loops, reviewed 2026-12-04) made every sim loop that decides or orders writes by
query order tie-break by id: `runtime/ordering.rs` (`cmp_id` byte order, None last; `cmp_dist_then_id` total_cmp then id).
No RON/schema change: the designer's only knob is the spawn `id` string they author. Designer doc: docs/30
"When two things tie"; docs/20 interactable/targetable/target_next rows and hot-join step 3 link to it.

**Why aligned:** no constants, no new ActionQueue pushers (despawn_timer + resolve_pending_behaviors already pushed),
keys are SpawnId / NpcAgent.npc_id (== scene id) / TriggerZoneId (== owner id), all designer-authored.

**Review checklist for later features:**
- A new sim loop that writes events/actions per entity must collect + stable-sort with `cmp_id` (rule in
  capabilities/CLAUDE.md ~108, src/CLAUDE.md ~143). `iter().sort::<&SpawnId>()` is explicitly rejected.
- A new engine-generated id format must be added to the docs/30 tie section's "ids the engine makes" list. At D4 review
  the list had `{new_id}` and hot-join `{prefab_key}_{counter}` but NOT unnamed `Action::Spawn` (same
  `{prefab}_{counter}` format, action_executor.rs ~198) - the most common same-spot tie (spawn waves on one spawn_point).
- Interactable is player-major: pressed players in id order, then interactables in id order; two co-op players pressing
  one tick near one chest fire it twice. Nearest-only redesign = backlog R1 (queued behind D4); R2-R7 in backlog ~224.
- Residuals: trigger-zone enter/exit by two players same tick stays Rapier order (event has no player).

Related: [[determinism-harness-observer-hook]], [[same-frame-order-determinism]], [[new-id-token-pattern]], [[hot-join-pattern]].
