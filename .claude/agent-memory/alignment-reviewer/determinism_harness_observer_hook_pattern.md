---
name: determinism-harness-observer-hook
description: D5 two-App harness + opt-in ExecutedActionLog hook - how to judge test-only observer hooks in engine systems, and which D4 query-order sites are confirmed vs unswept (as of 2026-12-03)
metadata:
  type: project
---

D5 (feature/d5_two_app_determinism_smoke, reviewed 2026-12-03) added `ExecutedActionLog` (runtime/actions.rs), an
`Option<ResMut<..>>` field in `SceneStateParams` that `action_executor_system` appends to. Nothing in src inserts it.

**Why aligned:** pure observer, no RON surface, no gameplay read, absent by default (one Option check). Accept such
hooks when (1) no engine code inserts the resource, (2) no system reads it, (3) the write side adds no new conflict
(SceneStateParams is used only by the executor, so `Option<ResMut>` adds no ambiguity). Re-check (1)/(2) by grep
whenever a later feature (Phase 5 replay, DebugState digest = redesign candidate R2) starts inserting it in a real
game: then it becomes unbounded growth unless something drains it every tick.

**D4 site inventory after D5** (useful when reviewing D4):
- Confirmed by ignored tests: stat THRESHOLD loop (stats.rs ~116), npc event emission (~236), npc nearest visible
  player (~118-160), interactable inner loop (~79), Tab-target distance-only stable sort (targeting.rs ~415).
- NOT swept despite plan listing them: entity FSM outer loop, resolve_pending_behaviors, dialogue_tick, stat
  modifier EXPIRY (stats.rs ~20, separate loop from threshold), collectible/trigger_zone. Backlog D4 entry
  conflated "threshold/expiry" under one line number - watch for that.
- Already tie-broken precedents: `nearest_player_pos` (SpawnId, mutation-checked), aim-target crosshair
  (targeting.rs ~525, distance then SpawnId).

**Update 2026-12-04:** D4 swept all of the above (incl. expiry, collectible, trigger_zone, entity FSM, resolve_pending);
see [[spawnid-tiebreak-pattern]]. The "unswept" list is history now.

**How to apply:** designer doc docs/30 "Same-frame event order" carries the between-entities caveat; when D4 lands
check that caveat and docs/30 line ~644 ("order ... is fixed") are reconciled. Tests depend on
3rd_person_game_demo content ids (zombie_01, chest_01, snake_01, player_warrior, key T) - demo edits can break them.
Related: [[same-frame-order-determinism]], [[system-ordering-determinism]], [[fixed-tick-timers-phase1]].
