---
name: fixed-tick-timers-phase1
description: Reviewing gameplay_fixed_tick_pipeline phases (timers/SimTick onto FixedUpdate) - what is designer-visible, where the stale "each frame" doc sites hide, and the plan items that tend to be left out
metadata:
  type: project
---

Phase 1 (`feature/fixed_tick_timers`, reviewed 2026-11-19) moved `tick_delayed_events`, `stat_modifier -> regen -> effective`
and `cooldown_tick` into the FixedUpdate chain (after `npc_behavior`, before `motion`) and added `SimTick` (FixedFirst) +
`DebugState.sim_tick`. Code is RON-neutral: seconds stay seconds, no new schema, no new GameVariable, `FIXED_DT` derives
from `FIXED_TICK_RATE` (engine constant, no RON knob is correct, see [[fixed-timestep-det-math]]).

**Designer-visible effects (must be in docs, the code alone does not count):**
- Same-frame order inversion: delayed and `stat.modifier.expired:*` events now reach interpreters BEFORE that frame's
  targeting/action-bar/interact `GameEvent`s (until Phase 4). Plan requires docs/30 wording + one test.
- Timers round up to 1/64 s; repeating timers re-arm a step later; cooldown sweep/regen visibly step at 64 Hz on 144 Hz.
- Action-bar cost gate now sees THIS frame's regen (was previous frame) - schedule.rs "Accepted consequences" goes stale.
- `despawn_timer` and dialogue stay frame-based until Phase 4 - the docs/20 "Timing resolution" note must name only the
  Phase 1 timers.
- Pause is unchanged: held clock = zero ticks freezes them exactly as `Res<Time<Virtual>>` did; nothing was gated before.

**Stale-comment sites to grep each phase:** `src/CLAUDE.md` (`tick_delayed_events_system` "reads the virtual Res<Time>"),
`runtime/schedule.rs` rules (stat_effective "once in Stats") and "Accepted consequences", `capabilities/stats.rs` doc
comments ("this frame", "runs before the interpreter chain"), `scene_manager/mod.rs` DelayedEventQueue "each frame",
`schema/stats.rs` "Computed each frame".

**Phase 4a (reviewed 2026-11-25, `feature/fixed_tick_4a`): RON-neutral, ALIGNED.** `SimActive` latch is always true in a real tick
because every `SimClock` writer (executor, `spawn_scene_v2`) runs before `apply_sim_clock` in the same `Update`, and `?static=1`
never ticks (zero first-frame delta). So the latch/Rapier-set gating is inert until 4b's control tick. Real (tiny) deltas:
`update_player_speed` now per-tick before movement (same or 1 tick sooner; only `player_movement` reads `SpeedMultiplier`);
`collectible_system`'s panel-block early-return now DROPS a Started pair (queue cleared each tick) instead of leaving it unread
for ~2 updates, so a pickup entered while a shop/container is open no longer fires if the panel closes within ~2 frames (matches
docs/20 "Panels, interact and pickup"). A collision in the last tick before a pause is still lost in 4a (no tick drains while
held; fixed only by 4b control ticks). Stale after 4a: `player.rs` `update_player_speed_system` doc ("once per rendered frame
(Update) ... out of FixedUpdate"), `schedule.rs` rule "run conditions stay on their systems" (now has FixedUpdate set conditions).

**Phase 4b+4c (reviewed 2026-12-01, `feature/fixed_tick_4bc`): RON/schema/CLI-neutral, ALIGNED with doc warnings.** Interpreters +
executor in `FixedUpdate`; `scene_ready_order.rs` watermark + `push_front_all` of scene.ready-step actions; `SPAWNS_PER_TICK = 2`;
`ActionSlotUi.bar_id` (component, not schema); Open question 16 = "skill fires, then pause" on every screen. Doc traps found:
- docs/30 "Same-frame event order" item 2.2 kept "when a frame runs two steps their events arrive together" (false once rules run
  per step) and 2.3 "after the steps: backend replies" contradicts the backend section's "item 2.1".
- "A backend reply that arrives during the load is read after `scene.ready`" is over-broad: ticks/interpreters are NOT gated on
  `AppState`, so replies in earlier loading frames are read before Ready; only the load frame's post-stamp reply is "new".
- frame->step sweep misses: docs/30:207, :725 ("processed each frame", "only exception UseItem"), docs/20:1172, :3365-3386, :4420,
  :5252, :5471. Grep `frame` in docs/20 + docs/30 every phase.
- Pre-existing, window widened to a step: a `playing`-scoped `intent.slot.*` override is skipped when the pause key lands in the
  same step, so the slot's built-in default fires instead.

**Plan items left out at first review:** all docs (docs/20, docs/30, STATUS.md JSON example), the interim-inversion
test, the `ironhold validate` info note for `delay_secs`/`cooldown_secs` in (0, 1/64). Check these at every later phase:
the plan lists exact doc line numbers per phase.
