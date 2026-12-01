---
name: project-fixed-tick-4bc
description: Fixed-tick Phases 4b+4c (control tick, Emit + interpreters/executor in FixedUpdate) - per-tick overhead, spawn-cap catch-up amplifier, idle alloc profile
metadata:
  type: project
---

Reviewed 2026-12-01 (feature/fixed_tick_4bc). Whole pipeline now in FixedUpdate; capture layer (RunFixedMainLoop/BeforeFixedMainLoop,
once per frame) does all camera/cursor/ray work (click_select_capture, aim_target_capture) so raycasts are NOT multiplied by ticks.

- **Control tick** (`sim_tick::control_tick_system`, exclusive, CaptureSet::Control): `world.run_schedule(FixedMain)` once per frame
  while `SimClock` held OR `Time<Virtual>` paused. Menus hold the clock, so title/menu screens run it every frame, not just pause.
  Rapier's three PhysicsSets are `run_if(sim_active)` (bevy_rapier 0.33 registers nothing else in the fixed schedule; sync_removals is PostUpdate).
  Always-run row in control tick: interpreters, Execute chain (incl. stat_effective_value 2nd + stat_threshold full StatMap iter_mut),
  PostExecute, target_auto_clear, resolve_pending_behaviors, dialogue sim half (in-body gate), drain_collision_events. Idle cost ~tens of us.
- **Spawn cap is per TICK** (`SPAWNS_PER_TICK=2`, entity_spawner.rs): catch-up frame after a stall drains up to 32 -> render-time
  pipeline compiles in one frame -> next long frame -> another 16-tick burst. Bounded by queue length, but it is a positive-feedback
  amplifier. Accepted/documented (docs/30 + docs/20 recommend max_frame_delta_secs 0.1). Plan's "logical spawn / render-attach split"
  was promised as own backlog item but was NOT in backlog.md at review time.
- Idle per tick alloc-free: collect_step_events (scene_ready_order.rs) collects of empty readers don't alloc; non-idle path builds
  3-4 Vecs (ui/game/scene + names) and runs TWICE (both interpreters) -> redesign candidate: build step event names once per tick.
- aim_target_capture with an aiming FP camera: ~3 small allocs/frame (samples Vec + 2 Strings), set_aim drops if equal.
- 144 Hz zero-tick frames: no interpreter/executor work; UiEvents survive because message swap only signalled after a FixedMain run.
- See [[project-deterministic-fixed-timestep]], [[project-sim-input-latch]], [[project-capture-layer]], [[project-fixed-tick-timers]].
