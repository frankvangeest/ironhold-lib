---
name: executor-in-tick-scene-event-split
description: Since fixed-tick 4c the executor runs in the tick before Update, so a load's Unloading/Requested are read one step before spawn_scene_v2 at <=64 Hz but together with Ready at 144 Hz (frame-rate dependent)
metadata:
  type: project
---

Fixed-tick Phase 4c (feature/fixed_tick_4bc, reviewed 2026-12-01): `Action::LoadScene` runs in tick k of frame N and only sets
`NextState(LoadingScene)`; the state applies in N+1's `StateTransition` (before `RunFixedMainLoop`), so `spawn_scene_v2` (Update) spawns in
N+1 at the earliest. `SceneEvent::Unloading/Requested` (written by the executor) are read by the next tick: at <=64 Hz that is N+1's tick,
*before* the teardown (old world, old FSM step); at 144 Hz N+1 often runs zero ticks, so they arrive in the `scene.ready` step after the
teardown (watermark phase 2, front-inserted). Pre-4c they were always read together, after the spawn.

Consequence: `scene.requested`/`scene.unloading` rules that touch the world are frame-rate dependent, and a `LoadSceneOverlay` in such a rule
overwrites `load_mode`/`SceneHandleV2` before the main spawn at <=64 Hz (overlay branch never sets `InGame` -> stuck `LoadingScene`).

**Why:** tests use a `fake_ready` system, never the real executor -> state -> spawn path, so the split is invisible to them.
**How to apply:** when reviewing anything about scene-load ordering, trace the AppState transition delay, not only the message order.
Related: [[loadscene-teardown-atomicity]], [[overlay-no-scene-ready]], [[aim-sample-reapplies-hidden-target]].
