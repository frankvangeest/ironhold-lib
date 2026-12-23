---
name: orbit-camera-yaw-model
description: Orbit camera yaw is WORLD-space (camera.rs pose = Y(yaw)*X(-pitch)), so a character turned by Turn (keys/stick) leaves the camera behind; RMB steer only stays behind because orbit Either + character_rotate both apply the same delta; FirstPerson is character-relative
metadata:
  type: project
---

Verified at `f986a13` (2026-12-21) reviewing `planning/features/third_person_camera_controls.md`:

- `camera_orbit_system` builds the pose from `OrbitState.yaw` alone (`camera.rs` ~286-293); it reads only the character's translation, never its rotation.
  So `InputAction::Turn` (A/D today, Q/E after phase C, pad right-stick X) turns the character in the tick while the camera stays put.
- RMB steer "keeps the camera behind" only because `orbit_button: "Either"` changes `yaw` by `-dx*orbit_speed*dt` and `character_rotate_button: Right`
  rotates the character by the same amount (`camera.rs:278-284`). A relative-yaw model would have to stop the orbit half on RMB, or it double-turns.
- `first_person_camera_system` rotates the character incrementally (`rotate_y(yaw_delta)`) and copies its rotation, so FP is character-relative:
  a tick-side Turn and the mouse compose.
- My recommendation (2026-12-21, plan-review): store the Orbit yaw as an offset from the character's facing; recenter = decay offset to 0; reset = 0.
- `LocomotionState.moving` is the sim's own input-driven moving flag: better than Rapier `Velocity` for a `when: Moving` recenter (no recenter while falling/pushed).

- Shipped (Phase A/C, `7aed85d`): `yaw_offset` model, `KeyRole` typed keys, `camera_*` keys. Orbit input is not pause-gated explicitly, but every
  input except the character write is scaled by `Res<Time>` (= Virtual in Update), so it freezes while paused; an instant (non-dt) action such as a
  reset must be gated on the clock explicitly. Pad buttons were still `gamepad_button(&str)` at Phase B planning.

Related: [[camera-architecture]], [[camera-pose-writer-taxonomy]], [[inputmap-layering-and-fps-facts]]
