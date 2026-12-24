---
name: stick-filter-plan-review
description: Stick filter / dead zones plan review r1 (2026-12-24) - move_deadzone 0.15 / look_deadzone 0.22 replace gamepad_deadzone; right stick X is character TURN in third person (curve makes half tilt ~0.24)
metadata:
  type: project
---

Plan-review r1 of `planning/features/stick_filter.md` (04153b2). Scaled radial filter `runtime/stick.rs`, `LOOK_CURVE` 1.5 and `STICK_OUTER` 0.95 as engine constants.

Raised:
- Acceptance says the leftover `gamepad_deadzone` is a "load warning", but `SeatInputsDef` is `deny_unknown_fields`, so it is a parse error with a `SEAT_HINTS` row (same mechanism Phase C used for `left`/`right`).
- Names: `look_deadzone` also governs the third-person TURN (right stick X); drift is a property of the physical stick, so I recommended `left_stick_deadzone` / `right_stick_deadzone`.
- Reference: the XInput docs' recommended dead zones are about 0.24 (left) and 0.265 (right), so 0.22 for the right stick is conservative; 0.15 for the left is below the guidance.
- A player with a worn pad cannot fix drift in a web build (the value is designer-time RON): the player setting is the real fix (redesign).

Impl (worktree stick_filter): shipped as `left_stick_deadzone` 0.15 / `right_stick_deadzone` 0.22; turn = zone only, pitch/FP look = zone + curve. Docs consistent; open: no way given to MEASURE a resting offset, hint "raise the right stick one" wording.

**How to apply:** at the impl review, check the hint text, the docs symptom recipe ("camera keeps turning after release -> raise the zone in 0.05 steps"), and the decision taken on curve vs zone-only for turning. Related: [[third-person-camera-controls-plan-review]], [[gamepad-input-system]].
