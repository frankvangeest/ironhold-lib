---
name: simactive-latch-facts
description: Fixed-tick Phase 4a SimActive latch - when it can actually be false, and why gating Rapier's SyncBackend is safe for removals
metadata:
  type: project
---

`SimActive` (sim_tick.rs) = `SimClock::is_running() && !Time<Virtual>::is_paused()`, latched in `FixedFirst`. In production (4a) it is
false in a real tick only if a SimClock hold is written *before* `RunFixedMainLoop` of a frame whose `Time<Virtual>` is still unpaused:
every production writer runs in Update before `apply_sim_clock_system` (Execute), so there is no such frame. Tests that write
`resource_mut::<SimClock>().hold(..)` and then `app.update()` DO hit it: that frame's ticks run with the latch off (frozen, SimTick
not advanced) where before 4a they ran fully (fixed_tick_timer_tests.rs:155 comment predates this).

bevy_rapier 0.33 `in_fixed_schedule()` also registers `sync_removals` in `PostUpdate` (ungated, plugin.rs ~290), so gating
`PhysicsSet::SyncBackend` with `run_if` does not lose removal events; but `init_colliders`/`update_character_controls` etc. use
Added/Changed filters and inherit the [[runif-skip-stale-change-baseline]] replay behaviour once a gated tick (Phase 4b) exists.

**Why:** reviewed on feature/fixed_tick_4a (2026-11-25); the hold-gap is the only latch-false path before the 4b control tick.
**How to apply:** when a 4b/4c review asks "does the latch change behaviour", check for SimClock writers outside Update first.
