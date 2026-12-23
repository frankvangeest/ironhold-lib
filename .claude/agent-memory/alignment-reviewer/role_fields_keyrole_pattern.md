---
name: role-fields-keyrole-pattern
description: Third-person camera Phase C review (2026-12-23) - strafe_*/turn_*/camera_* seat fields, KeyRole enum, removed-field hints; the parallel hand-written key lists KeyRole does not protect
metadata:
  type: project
---

Phase C: `SeatInputsDef`/`InputMap` now `strafe_*` (A/D, always strafe), `turn_*` (Q/E), `camera_*` (renamed from `look_*`); `left`/`right`/`strafe_mouse_button`/`look_*` removed with SEAT_HINTS rows keyed `(field, "SeatInputsDef")`. `ControlScheme` only picks `run_mode` default now. `InputMap::key(KeyRole)` exhaustive match; `KeyRole::ALL` + `field()`.

Verdict ALIGNED. Steer-button vs ActionBar `mouse_button` collision as `--strict` warning is right (mouse slots fire only while captured; matches orbit sibling).

**Trap: KeyRole exhaustiveness covers only `InputMap::key`.** At least 4 hand-written string lists still enumerate key fields: validate.rs `input_map_key_fields` (~537) and empty-key list (~4768), query.rs (~142), seat_inputs.rs `seat_entry_warnings` (~99, ~109). Phase B's `camera_reset` must touch all of them; recommend driving them from `KeyRole::ALL`.

**Stale after rename (found):** docs/20 ~2576/3051/3185/3237 still say `look_*`; catalog.rs ~1396 `PrefabComponents.controls` doc still describes the old FP remap. The orbit half of `mouse_button_shared_binding` only reads `camera_mode: Orbit`, not `camera:` blocks/defaults (steer half uses `prefab_orbit_config`).

See [[camera-yaw-offset-recenter-pattern]], [[seat-inputs-s1b1b-pattern]].
