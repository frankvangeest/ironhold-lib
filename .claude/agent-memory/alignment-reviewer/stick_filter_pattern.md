---
name: stick-filter-pattern
description: Stick filter review (2026-12-24) - runtime/stick.rs scaled radial zone, left/right_stick_deadzone seat fields, read-site map, the radial-Y-leaks-into-pitch/look_input trap
metadata:
  type: project
---

`runtime/stick.rs`: `stick_filter` (scaled radial, STICK_OUTER 0.95), `move_stick`, `look_stick` (m * sqrt(m), exact). Seat fields `left_stick_deadzone` 0.15 / `right_stick_deadzone` 0.22 (defaults = `DEFAULT_*` consts in runtime/stick.rs, schema default fns call them); `gamepad_deadzone` removed via SEAT_HINTS. Read sites (all through stick.rs, verified by grepping `GamepadAxis::`): input.rs translator (move + Turn = zone only), camera.rs orbit pitch (look_stick, spawn-frozen `OrbitState.right_stick_deadzone`), camera.rs first-person look (live).

Verdict ALIGNED. Curve + STICK_OUTER as engine constants accepted.

**Traps found:** radial filter on the whole right-stick vector means a hard X steer with a small Y component now pitches the orbit camera AND sets `look_input` (pauses `recenter`), where the old per-axis cut gave exact 0; zone range check is runtime-only (`seat_entry_warnings`, `0..1`) with no CLI twin and accepts 0.9-0.99 where the 0.01 MIN_SPAN makes the stick near-binary; hint says "write your old value into both to keep the old behaviour" (old was per-axis unscaled, so not identical); schema default fns depend on `runtime::stick` (schema->runtime direction).

See [[camera-yaw-offset-recenter-pattern]], [[input-normalization-constants]].
