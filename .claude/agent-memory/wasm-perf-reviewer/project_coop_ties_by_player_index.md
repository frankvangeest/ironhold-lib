---
name: project-coop-ties-by-player-index
description: R2 cmp_player/pick_player tie-break (player_index then SpawnId) — perf-neutral; SpawnId has NO mutable writers so new read queries never serialize; lowest_free_index BTreeSet is join-time only
metadata:
  type: project
---

Reviewed 2026-12-06, `feature/co_op_ties_by_player_index` (R2). Verdict OK for web build.

- `runtime/ordering.rs` gained `cmp_player`, `cmp_dist_then_player`, `pick_player(_with_slot)`,
  `lowest_free_index`. All are inlined comparators; no allocation except `lowest_free_index`
  (BTreeSet, runs on `Action::JoinPlayer` only).
- **`SpawnId` is never accessed mutably** in `ironhold_core/src` (grep for `&mut SpawnId` empty),
  so adding a `Query<&SpawnId>` to any system cannot create a new schedule conflict. Re-verify
  with grep before relying on this.
- `npc_behavior_system` player snapshot tuple grew a u32 but stays 40 bytes (padding absorbed it).
- `SceneStateParams` now has BOTH `primary_players` (`(&SpawnId, Option<&PlayerIndex>)`) and the
  R2 `player_spawn_ids` (`&SpawnId`), same `With<CharacterController>` filter — redundant (nit).
- See [[project-gamepad-binding-hardening]] for the pending_order keyboard-only alloc note.
