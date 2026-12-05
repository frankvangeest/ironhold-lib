---
name: interact-nearest-gameplay-hidden
description: R1/R1b sim-owned GameplayHidden marker (set only by SetEntityVisible) for interact, targeting tick, NPC; capture-vs-tick split; doc traps to check when reviewing "hidden" changes
metadata:
  type: project
---

R1 (2026-12-04, ALIGNED): `interactable_system` picks ONE interactable per pressing player (`cmp_dist_then_id`); skips `GameplayHidden`.
R1b (feature/sim_hidden_marker, reviewed 2026-12-05): marker moved to `runtime/scene_manager/mod.rs`; targeting tick side (`valid_target`,
`is_hidden_target`, Tab, auto-clear) and `npc_behavior_system` read the marker only; capture (click, crosshair) skip marker OR `Visibility::Hidden`;
3 reveal sites skip it via `reveal_blocked`; `schedule_order_tests::fixed_update_systems_do_not_read_visibility` is the guard (allowlist: action_executor).

**Why:** `Visibility` is presentation (animation guard hides every animation_policy entity at spawn), so reading it in FixedUpdate is not
replay-deterministic. Designer route = existing `SetEntityVisible`, no new RON surface.

**How to apply (doc traps seen in R1b review):**
- The NPC system is `npc_behavior_system`; R1b docs called it `npc_ai_system` (mod.rs doc, capabilities/CLAUDE.md).
- `schema/actions.rs` SetEntityVisible doc comment lags behind docs/20 each round (R1b: still "interact only").
- "events queued are dropped" for a hidden NPC means npc.hit/dead/revive relay queues only; the entity FSM keeps running. Wording easily
  reads as "FSM events dropped".
- A hidden NPC mid-attack never emits `npc.player_lost`, so its behavior FSM stays in its attack loop and keeps damaging the player.
- docs/20 `animation_policy` row: a 404 policy entity is invisible forever yet Tab-targetable; click/crosshair never pick it.
- docs/30 "nearest visible player" = FOV/LOS, not GameplayHidden (detection ignores the marker).
- Redesign candidate: SetEntityVisible conflates presentation and gameplay-active (no invisible-but-active ghost/stealth enemy) -> R-b SetEntityActive.
Related: [[item-gated-interactable]], [[spawnid-tiebreak]], [[lootable-corpse]].
