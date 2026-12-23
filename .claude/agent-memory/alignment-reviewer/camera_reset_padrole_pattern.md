---
name: camera-reset-padrole-pattern
description: Third-person camera Phase B review (2026-12-23) - camera_reset/gamepad_camera_reset seat fields, PadRole enum, every pad button three-state Option (None = unbound); within-seat pad duplicate gap
metadata:
  type: project
---

Phase B: `KeyRole::CameraReset` (`camera_reset: Option<String>`, unbound default) and `PadRole` {Jump, Run, Interact, TargetNext, CameraReset} with `ALL`/`field()`/`pad_button()`/`pad_field()`/`written_pad()`; all `gamepad_*` buttons now `Option<Option<String>>` in `SeatInputsDef` (written `None` unbinds), defaults inlined in `InputMap::resolve` (South/East/West/North/RightThumb). Reset = input-only snap in `camera_orbit_system`, gated on `sim.is_running()`. Phase C finding (hand-written key lists) was fixed: validate/query/seat_inputs walk `KeyRole::ALL`/`PadRole::ALL`.

Verdict ALIGNED.

**Gaps found:** no within-seat duplicate check for pad buttons (keys have `duplicate_input_key`, pads don't) while docs/20 ~2410 still suggests `gamepad_target_next: "RightThumb"` = default R3 reset; reset has no `Action` (UI button / rule cannot reset; entity_logic_demo's "camera_reset" trigger is `SetCameraMode("default")`, a different thing); `ALL` completeness guard depends on a hand-updated `LAST` const.

See [[role-fields-keyrole-pattern]], [[camera-yaw-offset-recenter-pattern]].
