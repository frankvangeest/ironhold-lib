---
name: gamepad-stick-filter-facts
description: Stick read sites and Bevy 0.18 AxisSettings facts (per-axis 0.05 dead zone WITH linear rescale, threshold 0.01) under the engine's own filter; powf is not cross-platform bit-exact, x*sqrt(x) is (stick_filter plan-review 2026-12-24)
metadata:
  type: project
---

Verified at `04153b2` (2026-12-24) reviewing `planning/features/stick_filter.md`:

- The only stick reads in core: `runtime/input.rs` (left X/Y -> Move, right X -> Turn, in FixedUpdate, live, not latched in SimInput),
  `camera.rs` orbit pitch (right Y, Update, spawn-frozen `OrbitState.gamepad_deadzone`), `first_person_camera_system` (right X/Y, Update, live).
  `Move` is `clamp_length_max(1.0)` before the tick, so a radial clamp does not change diagonal speed.
- Bevy 0.18 `AxisSettings` (deadzone +-0.05, linear remap, threshold 0.01) shapes ONLY the `GamepadAxisChangedEvent` (`scaled`). The axis
  system stores the RAW value in `Gamepad::analog` (`gamepad.rs:1618`, `analog.set(axis, filtered_value.raw)`) and `Gamepad::get` reads
  `analog` (`:405-406`). So `gp.get` is raw, gated only by the 0.01 change threshold (my 2026-12-24 B1 claiming a double filter was WRONG,
  corrected in the cross-read). Read the system that writes a value, not only the settings type.
- `f32::powf` goes through libm (native: platform libm; wasm32: the bundled libm), not guaranteed bit-identical across platforms; sqrt is IEEE
  correctly rounded. For a sim-affecting curve (Turn in the tick) a power of 1.5 should be `m * m.sqrt()`.
- Removed seat fields get a parse error with a hint via `SEAT_HINTS` rows keyed `(field, "SeatInputsDef")` (pattern from camera controls Phase C).

Related: [[gamepad-input-pattern]], [[determinism-networking]], [[orbit-camera-yaw-model]]
