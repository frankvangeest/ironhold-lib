---
name: camera-yaw-offset-recenter-pattern
description: Third-person camera Phase A review (2026-12-21) - OrbitState.yaw_offset model, CameraConfig per-field serde defaults, recenter, click-vs-drag gesture in capture layer
metadata:
  type: project
---

Phase A (feature/third_person_camera_controls_a): `OrbitState.yaw` became `yaw_offset` relative to the character's yaw (camera.rs `orbit_camera_position`); `CameraConfig` got per-field default fns + hand-written `Default` (values equal the old `default_camera_config()`); `RecenterDef { when: Never|Moving|Always, delay_secs 1.5, speed_deg 180 }` (serde defaults, overridable); click-select moved to RELEASE via `ClickGesture` in `click_select_capture_system` with `SELECT_DRAG_PIXELS = 5.0`.

Verdict ALIGNED. Accepted as engine constants: the 5 px threshold (input-normalization class, see [[input-normalization-constants]]) and the recenter serde defaults (documented in docs/20).

**Gaps found:** no runtime warn twin for invalid `recenter` (CLI-only `invalid_recenter`; runtime silently clamps step to 0); `recenter_ignored` misses Fixed/Follow `camera_mode` with a `camera.recenter`; threshold sums raw `MouseMotion` (device counts, path length), applies even where Left does not orbit; `CameraConfig.fov` doc says "Default: 60.0" but `default_fov()` is 45.

**How to apply:** Phase C/B touch the same OrbitState and seat fields; check recenter idle timer gets the new camera keys and the reset input.
