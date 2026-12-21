# Feature: Third-person camera controls (WoW-style keys, recenter, reset)

_Status: Draft_
_Planned at: `ecb841e` (2026-12-21)_

Sources: `planning/investigations/third_person_camera_model.md` (Frank's decisions 2026-12-17), fact sheet (explorer, read-only, [V]/[U] marks; nothing was compiled): scratchpad `camkeys_facts.md`. Backlog item: "Third-person camera: default keys, recenter, reset".

## Phases

| Phase | What | Status | Completed |
|---|---|---|---|
| A | `CameraConfig` serde defaults, `recenter`, primitive_world prefab, Start to pause | Queued | — |
| C | Role defaults: A/D strafe, Q/E turn, remove `strafe_mouse_button` (breaking) | Queued | — |
| B | Camera reset input (pad R3 default) | Queued | — |

Order A, C, B (Frank, 2026-12-21, Decision 1). Each phase ships on its own branch and can be reverted alone. C is the only phase that changes behaviour of existing projects. B follows C so the seat-input code and tests are touched once.

## What

Third-person characters play like a classic MMO: **A/D strafe, Q/E turn, W/S move**, in both ThirdPerson and FirstPerson schemes. With no mouse button held the cursor is free (UI mode). **Right button held and dragged** turns the character and the camera behind it together. **Left button held and dragged** orbits the camera only, so the player can look at the character from all sides. A/D strafe regardless of any mouse button. Designers can author a `recenter` block on `camera:` so the camera swings back behind the character, and players get a camera reset button (R3 on a pad). `primitive_world` gets recenter and Start-to-pause.

## Why

The current default (A/D turn, strafe only with the left button held) fits neither WoW habits nor a gamepad. The camera never returns behind the character after an orbit. Both are needed before gamepad camera-relative movement (after P3a-2) and lock-on. Presentation only, so no digest change.

## Decisions (Frank, 2026-12-21)

1. **A:** one multi-phase plan, phases A, C, B shipped separately in that order.
2. **A (Option 2):** `left`/`right` mean sideways (strafe) in both schemes. New `turn_left`/`turn_right` default `KeyQ`/`KeyE`. `strafe_left`/`strafe_right` are removed (removed-field hint pointing to `left`/`right`). The FirstPerson remap in `resolve` and its "write both" rule go away; FirstPerson also gets Q/E turn.
3. **Custom (Frank's words):** with no mouse button pressed the mouse is in UI mode. Right button click-hold-move changes what the character faces: character model and camera both turn. Left button click-hold-move moves only the camera behind the character; the model does not turn. Left/right (A/D) are always strafe regardless of mouse buttons. Consequence: `strafe_mouse_button` has no job left and is **removed** (removed-field hint), together with `seats_share_strafe_mouse_button` and the `mouse_button_shared_binding` strafe case. The mouse behaviour already exists: `orbit_button` default `Either` plus `character_rotate_button` default `Right` (`camera.rs:218-284`). Phase C pins it with a test and documents it; it adds no new mouse code unless the test shows a gap.
4. **A:** camera reset: pad R3 (`gamepad_camera_reset`, default `RightThumb`); keyboard `camera_reset` unbound by default, designers opt in; `primitive_world` writes a key.

Already decided earlier (2026-12-17): `recenter` is off unless authored and `primitive_world` writes it; lock-on stays its own item. Field name `delay_secs` (repo `_secs` convention).

## Phase A: recenter (non-breaking, presentation only)

- `CameraConfig` (`schema/player.rs:120-165`): add struct-level `#[serde(default)]` and `impl Default` (= today's `default_camera_config()` value from `entity_spawner.rs:1738-1757`; move that fn next to the type and call it from both places). The six formerly required fields become optional, so `camera: (recenter: ...)` parses. `deny_unknown_fields` stays. Check the `load_failure.rs:219-233` removed-field hints keyed on `CameraConfig` still work.
- New `recenter: RecenterDef` on `CameraConfig`, default `when: Never`:
  ```ron
  camera: ( recenter: ( when: Moving, delay_secs: 1.5, speed: 3.0 ) ),
  ```
  `when: Never | Moving | Always`. `Moving`: only while the character moves (reads the character's velocity or per-tick position delta; exact source chosen in implementation, must be a component the camera already may read in `Update`). `Always`: after `delay_secs` without look input. `delay_secs` (seconds since the last look input) and `speed` (yaw radians per second toward the target). Validate: `delay_secs >= 0`, `speed > 0`, warn when set on a Party/FirstPerson camera (ignored there).
- `RecenterDef` read path: `orbit_state_from_config` (`entity_spawner.rs:1390-1421`) copies it into new `OrbitState` fields (`camera.rs:151-185`); `apply_camera_mode` (`action_executor.rs` ~1121-1240) and the multiplayer resolvers (`resolve_orbit_config_for_multiplayer`) must carry them too.
- `camera_orbit_system` (`Update`, `camera.rs:186-295`): pure `recenter_step(yaw, target_yaw, dt, speed) -> yaw` (shortest arc) called after input, before the pose is built. Idle timer resets on any look input: mouse orbit, look keys, pad right-stick X/Y beyond `gamepad_deadzone` (same value as move/turn/pitch, so a drifting stick does not block recenter forever). Writes only `OrbitState.yaw` and the camera `Transform`; never the character (`rotate_y` at `camera.rs:278-284` stays the single existing exception).
- `primitive_world`: `player_capsule` gets `camera: ( recenter: ( when: Moving, delay_secs: 1.5, speed: 3.0 ) )` (keep `label_depth_scale.reference_distance` consistent with the default 2..20 range, scene comment `main.scene.ron:8-10`) and `global_claimed_gamepad_bindings: { "Start": "toggle_pause" },` in `primitive_world.project.ron` (NOT `global_key_bindings`; precedent `local_coop_demo.project.ron:33`). The state machine already handles `toggle_pause`.
- Tests: unit tests for `recenter_step` (shortest arc, no overshoot, wraparound), serde tests (struct default, partial `camera:` parses, unknown field still rejected), a camera test (idle delay, suppression by look input), CLI validate fixture for the range errors. No `DIGEST_FORMAT_VERSION` bump, no golden hash change (verify by running `sim_digest_tests` and `two_app_determinism_tests`).
- Docs: docs/20 `CameraConfig` table (~2632-2662), `capabilities/CLAUDE.md`, STATUS.

## Phase C: role defaults (breaking; outline, detail at its own plan-review)

- `schema/player.rs`: `SeatInputsDef`/`InputMap` gain `turn_left`/`turn_right` (three-state keys like the others, `defaults_for`, `resolve`); defaults `left KeyA, right KeyD, turn_left KeyQ, turn_right KeyE`. `strafe_left`/`strafe_right` and `strafe_mouse_button` removed from schema, with removed-field hints (`load_failure.rs`). `resolve` loses the scheme remap; the schemes differ only in `run_mode` (and FirstPerson stick ownership).
- `runtime/input.rs:355-392` (`input_translator_system`): `left/right` always `Move.x`; `turn_left/turn_right` always `Turn`. Sim input structs unchanged (`Move`, `Turn`), so no digest row.
- `runtime/scene_manager/seat_inputs.rs`, `validate.rs` (`input_map_key_fields` gains the turn keys, `seat_compared_keys`, `empty_key_binding`, `controls_camera_mismatch` wording, remove `seats_share_strafe_mouse_button` and the strafe case of `mouse_button_shared_binding`), `query.rs` bindings rows.
- Migration (every project under `assets/projects/` must validate and play):
  - `local_coop_demo` p2 to p4 write `left`/`right` as **turn** keys today; they become `turn_left`/`turn_right` (arrows, J/L, numpad) and each must also write `left`/`right` strafe keys or `None`, otherwise they inherit P1's A/D (`seats_share_key` error, runtime double-drive). Decide in the phase plan: strafe keys vs `None`.
  - `3rd_person_game_demo` `main.scene.ron:551` ActionBar slot `KeyE` ("Taunt") collides with the new turn-right default: move the slot; `options.scene.ron:54` text mentions Q/E.
  - `first_person_starter` comments (`.project.ron:35-37`, `prefabs.ron:49-50`) and hint label rewritten; `blank_project` example comment rewritten.
  - CLI fixtures that put `KeyQ`/`KeyE` ActionBar slots on a default p1 may now fire `movement_key_slot_collision`: find by running `cargo test -p ironhold_cli`, fix fixture slots.
- Tests to rewrite: `first_person_tests.rs:331-357`, `ron_validation.rs:4389-4500`, `validate_cross_file.rs` ~2746, 2960-2990, 3022, `schema/player.rs` unit tests 1070-1124, `local_coop_tests.rs` mouse tests (pin: RMB turns character+camera, LMB orbits only, A/D never turn).
- Docs: docs/20 (331-354, 2379-2429, 2549), docs/15, STATUS, `docs/dev/gamepad-routing.md`, `docs/dev/action-bar-input-routing.md`, `schema/CLAUDE.md`, `capabilities/CLAUDE.md`, supersede note on S1b-1b Decisions 4 and 6 in `planning/features/done/player_seat_s1b1b.md`.
- Layout note: keys are physical `KeyCode`s, so Q/E sit next to the movement keys on AZERTY too (labels differ).

## Phase B: camera reset (outline)

- New seat fields `camera_reset` (key, layered `Option<Option<String>>`, default unbound) and `gamepad_camera_reset` (String, default `RightThumb`), in `SeatInputsDef`, `InputMap`, `defaults_for`, `resolve`, `gamepad_button`, `input_map_key_fields`, `seat_inputs.rs`, `query.rs`.
- `camera_orbit_system` (`Update`, `just_pressed`): snaps/eases yaw to behind the character and pitch to `initial_pitch`; zoom unchanged. Presentation only; not captured in replay (documented camera policy).
- `primitive_world` writes a reset key. Tests: resolve defaults, camera reset test. Docs: seat table, `gamepad-routing.md`.

## Open questions (for plan-review)

- `recenter` `Moving`: which velocity source, and does a pad right-stick hold count as look input?
- Phase C: p2 to p4 strafe keys or `None` in `local_coop_demo`?
- Does any scene need the removed `strafe_mouse_button` behaviour (WoW's "turn keys strafe while right button held")? Frank's Decision 3 says no.

## Acceptance criteria

- A: `camera: (recenter: (...))` parses; `primitive_world` camera swings behind the character after the delay while moving; no look input is overridden; digest tests unchanged.
- C: default scene: A/D strafe, Q/E turn, in both schemes; RMB drag turns character and camera, LMB drag orbits the camera only; all projects validate (strict clean where it was); `strafe_*` fields give a removed-field hint.
- B: R3 puts the camera behind the character on a pad; no default key is bound on the keyboard.
