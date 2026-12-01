---
name: scene-load-window-leak
description: Old-scene side effects (delayed events, queued spawns, dialogue/panels) leak across a Replace LoadScene because the clear is at the LoadScene arm, not at teardown; the load window keeps ticking the old world
metadata:
  type: project
---

Fact (verified at feature/fixed_tick_4bc 5de33a7, 2026-12-01, F3 plan review):
- `Action::LoadScene` (action_executor.rs ~43-74) clears DelayedEventQueue + PendingEntitySpawns + dialogue/panels/merchant/target state, then only `next_state.set(LoadingScene)`. The teardown is in `spawn_scene_v2`'s Replace branch (Update), in the SAME call that spawns the new world and writes `SceneEvent::Ready` -- at the earliest the next frame.
- Nothing in FixedUpdate is gated on AppState: the old world keeps ticking through the load window (timers, NPCs, entity FSMs). `drain_spawn_queue_system` is in the always-run Execute row, so even a clock hold (PauseHold::Loading idea) still drains 2 spawns per control tick into the dying world.
- So anything queued after the LoadScene arm and before teardown survives into the new scene; whether a queued Spawn survives depends on ticks-per-frame and asset latency (non-deterministic). Pre-existing class; 4c's scene.ready front-insert just added a same-drain instance.
- The teardown branch already clears old-scene leftovers (sim_input, collision queue) -- the precedent for "clear at teardown". mod.rs LoadedLabelDepthScale doc and the JoinPlayer invariant (2) comment claim the LoadScene clear closes this; they are wrong today.

**Why:** recommended fix = keep the LoadScene-time clear AND add the same clear (one shared helper) at the teardown; scene-epoch tagging is the redesign candidate.
**How to apply:** when a review touches scene loads, delayed events, spawn queue, particles (`clear_pool_on_scene_unload_system` clears on Unloading = same class) or Phase 5 replay, check whether the reset happens at the teardown, not only at the LoadScene action. Related: [[fixed-tick-pipeline-facts]], [[delayed-event-staleness-class]].
