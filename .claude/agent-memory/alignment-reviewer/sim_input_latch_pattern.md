---
name: sim-input-latch-pattern
description: Fixed-tick Phase 2 SimInput edge latch (runtime/sim_input.rs) - RON-neutral, but latched edges outlive the frame and can reach entities spawned in that frame's Update (hot-join South=join=jump)
metadata:
  type: project
---

Phase 2 of `planning/features/gameplay_fixed_tick_pipeline.md` (reviewed 2026-11-19, `feature/sim_input`): `SimInput` latches
`just_pressed` keys + per-pad gamepad edges once per frame in `BeforeFixedMainLoop`, cleared in `FixedLast`; skip+clear while
`SimClock` held or `Time<Virtual>` paused. Only `input_translator_system` (jump, Toggle-run) reads it via `SimInputRead`.

Alignment verdict: RON-neutral. Keys/buttons still come from `InputMap::key("jump"/"run")` / `gamepad_button(...)`; no hardcoding.
Designer-visible effect is a bug FIX (jump dropped at >64 fps, Toggle-run double-toggled = no-op at 30 fps) that was never documented.

**Footgun to re-check in later phases:** a latched edge survives a 0-tick frame, so an entity spawned in that frame's `Update`
sees it on the next tick. Concrete: local_coop_demo room8 binds unclaimed `"South": "join"` and `gamepad_jump` defaults to `"South"`;
`drain_spawn_queue` spawns the hot-joiner with `BoundGamepad` the same frame -> the joiner may jump on its first tick at >64 fps
(masked if not yet grounded). Same class for a keyboard key that spawns/joins a player whose jump key is the same.
Phase 4 (Update readers moving to SimInput: interact, action bar, targeting) widens this class.

**Phase 3 outcome (reviewed 2026-11-23, `feature/capture_layer`):** footgun closed on the consumer side: Replace branch of
`spawn_scene_v2` calls `SimInput::clear()` (overlay does NOT clear, by design); pad join keeps `consume_pad_button`; keyboard edges
never consumed (a key bound to trigger+jump does both). Six UI systems moved to `CaptureSet::Ui` (RunFixedMainLoop, after
`CaptureSet::Latch`): RON-neutral. Keys are inert on the load frame because the state is `LoadingScene` (StateTransition runs before
RunFixedMainLoop), but `button_system` has NO AppState gate, so old-scene authored buttons are now clickable on the load frame
(before: despawned by the Scene->Ui normal edge). Negligible (needs press-release-press inside one frame) but a real 1-frame window.
Seed reservation in `unclaimed_gamepad_trigger_system` also feeds the claimed set, so a claimed Start on the bind frame IS serviced.

**How to apply:** when reviewing Phase 3/4, ask whether any edge consumed by a capture/Update system (join, UI) must be
removed from the latch so a downstream fixed reader can't see it again. Related: [[hot-join-pattern]], [[gamepad-hot-join-pattern]],
[[fixed-tick-timers-phase1-pattern]].
