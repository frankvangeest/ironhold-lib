---
name: capture-layer
description: Fixed-tick Phase 3 capture layer - six UI systems moved Update -> RunFixedMainLoop (BeforeFixedMainLoop); perf-neutral on WASM; no Commands so no new sync points
metadata:
  type: project
---

Phase 3 (feature/capture_layer, reviewed 2026-11-23): global_input, unclaimed_gamepad_trigger, button, icon_button_click,
inventory_slot_click, bar_assign_click moved from Update EmitSet::Ui to RunFixedMainLoop CaptureSet::Ui (after CaptureSet::Latch).

- bevy_app 0.18 main_schedule.rs hard-codes Main, FixedMain AND RunFixedMainLoop to ExecutorKind::SingleThreaded -> native
  loses parallelism of these 6 (cheap, Changed<Interaction>-filtered), WASM unaffected (already single-threaded).
- None of the six take Commands -> auto_insert_apply_deferred adds no sync point in RunFixedMainLoop. Keep it that way
  (doc rule: "capture queues no Commands"); a Commands param there would add an ApplyDeferred before the tick.
- BeforeFixedMainLoop runs every frame even with paused Time<Virtual> (0 ticks), so pause-menu buttons still fire.
- ui_focus_system (PreUpdate) still precedes it -> Changed<Interaction> semantics unchanged.
- SceneV2Params +ResMut<SimInput>: Replace-load-only clear(); HashSet clear keeps capacity; no Update reader conflict.
- Pre-existing nit still live: unclaimed_gamepad_trigger_system per-frame sorted Vec + HashSet + second Vec when any
  gamepad binding exists in InGame (see [[gamepad-binding-hardening]]).

**How to apply:** a new system joining CaptureSet must not take Commands; future capture moves are WASM-neutral by default.
