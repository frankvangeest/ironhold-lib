---
name: third-person-camera-controls-plan-review
description: WoW-style camera/keys plan review r1 (2026-12-21) - phases A (recenter), C (A/D strafe, Q/E turn, strafe_mouse_button removed), B (R3 reset); left/right changes meaning silently
metadata:
  type: project
---

Plan-review r1 of `planning/features/third_person_camera_controls.md` (f986a13). Frank decided: `left`/`right` = strafe in both schemes, new `turn_left`/`turn_right` (Q/E), `strafe_left/right` and `strafe_mouse_button` removed; no button = UI mode, RMB-drag turns character+camera, LMB-drag orbits only; R3 reset, keyboard reset unbound.

Hazards raised:
- Existing `left:`/`right:` entries change from turn to strafe with NO parse error (only the removed `strafe_*` fields get hints). local_coop p2-p4 are the shipped case.
- With `orbit_button: "Either"`, LMB both click-selects a target and drag-orbits: needs a click-vs-drag pin test. 3rd_person_game_demo uses `orbit_button: "Right"`, so LMB orbit-only does not exist there.
- Right stick X turns the character (not camera yaw), so R3 reset mostly helps pitch/LMB-orbit until camera-relative pad movement ships.
- The plan has no playtest table; primitive_world is the natural demo of all three phases.

Phases A and C shipped (7aed85d); Taunt moved to KeyR. Phase B plan-review (2026-12-23): `camera_reset` (key, unbound) + `gamepad_camera_reset` (R3). Recommended: typed PadRole, snap, make pad roles unbindable (`None`), R3 default (it is also the Souls lock-on convention: a future lock-on can be "lock if a target, else reset"), primitive_world `KeyV` (matches entity_logic_demo's "V: reset camera").

Phase B impl review (worktree _b): docs good. Open: docs/20 ~1234-1237 still says slot vs pad-button overlap "not flagged" (now pad_button_slot_collision); docs/20 ~2410 suggests RightThumb for target_next (collides with R3 reset); entity_logic_demo has its own unrelated `camera_reset` trigger (KeyV -> SetCameraMode) with the same name; plan playtest row B lacks pause/co-op/FirstPerson lines.

**How to apply:** at the Phase C plan-review, check the "changed meaning" docs row for `left`/`right`, the removed-field hint texts, the local_coop p2-p4 strafe decision and the 3rd_person Taunt key move. Related: [[player-seat-redesign-s1-plan-review]], [[gamepad-input-system]].
