# Feature: Third-person camera controls (WoW-style keys, camera behind the character, recenter, reset)

_Status: In Progress (Phases A and C Done, B In Progress (plan Ready 2026-12-23); A Done 2026-12-22, C Done 2026-12-23; revision 1; plan-review round 1 folded in, confirmation review by architect and UX: Ready, 2026-12-21). Phases A, C, B each still get their own detail review before code._
_Planned at: `ecb841e` (2026-12-21)_

Sources: `planning/investigations/third_person_camera_model.md` (Frank's decisions 2026-12-17), fact sheet (explorer, read-only, [V]/[U] marks; nothing was compiled): scratchpad `camkeys_facts.md`. Plan-review round 1 (architect + UX, one cross-read round) 2026-12-21. Backlog item: "Third-person camera: default keys, recenter, reset".

## Phases

| Phase | What | Status | Completed |
|---|---|---|---|
| A | Camera yaw as an offset from the character's facing, `CameraConfig` serde defaults, `recenter`, primitive_world prefab/label, Start to pause | Done | 46ad48a (2026-12-22) |
| C | Role fields: `strafe_*` (A/D), new `turn_*` (Q/E), `left`/`right` removed, `strafe_mouse_button` removed, `look_*` renamed `camera_*`, demo migration (breaking) | Done | f83e953 (2026-12-23) |
| B | Camera reset input (pad R3 default), typed `PadRole`, pad buttons unbindable | In Progress | — |

Order A, C, B (Frank, 2026-12-21). Each phase ships on its own branch and can be reverted alone. A changes how every Orbit camera follows turning (presentation only). C is the only phase that breaks RON. B follows C so the seat-input code and tests are touched once. A and C each get their own `/plan-review` pass for detail before code (C especially).

## What

Third-person characters play like a classic MMO: **A/D strafe, Q/E turn, W/S move**, in ThirdPerson and FirstPerson alike. With no mouse button held the cursor is free (UI mode). **Right button held and dragged** turns the character and the camera behind it together. **Left button held and dragged** orbits the camera only, so the player can look at the character from all sides; a left click still selects a target. A/D strafe whatever mouse button is held. The camera stays behind the character while it turns (keys, stick or mouse), and designers can author a `recenter` block so an orbited camera swings back. Players get a camera reset (R3 on a pad). `primitive_world` is the feature demo: recenter, a controls label, Start to pause.

## Why

The old default (A/D turn, strafe only with the left button held) fits neither WoW habits nor a gamepad. The Orbit camera uses a world-space yaw, so any turn that is not a mouse drag leaves the camera behind (architect finding B1): the offset model fixes that at the root and is the base for lock-on and camera-relative pad movement (after P3a-2). Presentation only, so no digest change.

## Decisions (Frank)

2026-12-21, plan phase:
1. **A:** one multi-phase plan, phases A, C, B shipped separately in that order.
2. **A (Option 2), refined below by round 2 decision 2:** `left`/`right` strafe, new turn keys Q/E.
3. **Custom (Frank's words):** with no mouse button pressed the mouse is in UI mode. Right button click-hold-move changes what the character faces: character model and camera both turn. Left button click-hold-move moves only the camera behind the character; the model does not turn. Left/right (A/D) are always strafe regardless of mouse buttons. `strafe_mouse_button` has no job left and is **removed**.
4. **A:** camera reset: pad R3 (`gamepad_camera_reset`, default `RightThumb`); keyboard `camera_reset` unbound by default, `primitive_world` writes a key.

Earlier (2026-12-17): `recenter` is off unless authored; lock-on stays its own item.

2026-12-21, plan-review round 1 (Frank: "I accept your recommendations"):
1. **A:** camera yaw = character yaw + `yaw_offset`, shipped in Phase A.
2. **B (supersedes the field names of decision 2 above; behaviour unchanged):** keep `strafe_left`/`strafe_right` as the sideways names (A/D), add `turn_left`/`turn_right` (Q/E), **remove `left`/`right`** with a hint so old entries fail loudly.
3. **A:** rename `look_left/right/up/down` to `camera_left/right/up/down` in Phase C (one breaking migration).
4. **A:** migrate `3rd_person_game_demo` `orbit_button` from `"Right"` to `"Either"` in Phase C so left-drag orbit exists there.

2026-12-21, Phase A step-4 review (Frank: "accept recommendations"): **A:** any held mouse drag (including right-drag steering and its pitch) pauses recenter. Also folded in by agreement: click vs drag measured as cursor position at press and release in logical pixels (5 px), gesture blocked when the clock is held at press and re-checked at release, the rotate button wins over the offset when both buttons are held, the character `rotate_y` write gated on the held clock, shared `RecenterDef::problems()` plus a one-time spawn warning. Follow-ups logged in the backlog.

2026-12-23, Phase C plan-review (architect + UX, one cross-read round; both Ready; Frank: "accept recommendations"):
1. **C:** replace the string lookup `InputMap::key(&str)` with a typed `KeyRole` enum (exhaustive match; a forgotten role is a compile error, not silent dead keys).
2. **C:** keep the name `CameraConfig.look_speed`; document it as "speed of the `camera_*` keys and the right stick, in rad/s" (no extra breaking rename).
Folded in by agreement (see the Phase C section): corrected `left`/`right` hint, Taunt slot to `KeyR`, inventory additions, mouse-slot collision with `character_rotate_button`, flycam Q overlap accepted with a comment, label/doc updates.

Agreed by both reviewers and folded in without a decision: `when: Moving` reads `LocomotionState.moving` (not Rapier velocity); `CameraConfig` gets per-field default fns plus a hand-written `Default` (no struct-level `#[serde(default)]` mixed with per-field attributes); the recenter speed carries its unit (`speed_deg`); `p2` to `p4` in `local_coop_demo` get `turn_*` on their current keys and strafe left unbound; FirstPerson also gets Q/E turn; phase order A, C, B.

## Phase A: camera behind the character, `CameraConfig` defaults, recenter

### A1. Yaw as an offset (presentation only)
- `OrbitState.yaw` becomes `yaw_offset`: the camera's angle relative to the character's facing. `camera_orbit_system` (`Update`, `camera.rs:186-295`) builds the pose from `character_yaw + yaw_offset`, reading the character's `Transform.rotation` (yaw component) and position. Sign and axis conventions are verified in implementation against a character at several yaws (Bevy forward is -Z, camera default offset +Z).
- Mouse: the button in `character_rotate_button` (default Right) rotates only the character (existing write, `camera.rs:278-284`, must not grow: it stays the single presentation-side write to the character and the known replay gap of P3a-2). A button in `orbit_button` that is not the rotate button changes `yaw_offset`. So with defaults `orbit_button: "Either"`, `character_rotate_button: "Right"`: Right-drag turns character and camera together (offset unchanged), Left-drag changes the offset only. Look keys (`look_left/right`, renamed in C) change the offset.
- `initial_yaw` is relative to the character's facing. Fixed/split cameras with `orbit_button: "None"` and `character_rotate_button: None` keep offset 0 and now follow the character's turning (the camera swings when a player turns in split-screen rooms: playtest `local_coop_demo` room3 and room6).
- `Follow`, `Fixed`, FirstPerson and Party/Shared camera paths are untouched.

### A2. `CameraConfig` serde defaults
- `schema/player.rs:120-165`: give all fields (including the six required ones) per-field default fns and a hand-written `impl Default` that calls them; no struct-level `#[serde(default)]`. Move `default_camera_config()` into `schema/` as that `Default` and keep a thin wrapper for the existing callers (runtime `entity_spawner.rs:1738-1757`, the CLI label-depth range) or switch every caller in the same change. `deny_unknown_fields` stays; `Orbit((recenter: ...))` (`CameraModeDef::Orbit`) and `PrefabComponents.camera` parse. Check the `load_failure.rs:219-233` removed-field hints keyed on `CameraConfig`.

### A3. `recenter`
```ron
camera: ( recenter: ( when: Moving, delay_secs: 1.5, speed_deg: 180.0 ) ),
```
- `when: Never | Moving | Always`, default `Never`. `delay_secs`: seconds since the last look input (any held mouse drag, including right-drag steering and its pitch (Frank, 2026-12-21, step-4 decision), camera keys, plus the pad right stick Y; stick X is `Turn`, not camera look, so it does not reset the timer). `speed_deg`: degrees per second at which `yaw_offset` decays to 0 along the shortest arc (never overshoots). `Moving`: recenters only while `LocomotionState.moving` is true, evaluated every frame, so movement that starts during the delay recenters once the delay has passed. `Always`: recenters after the delay whatever the character does.
- Pure `recenter_step(offset, dt, speed) -> offset` called in `camera_orbit_system`; idle timer lives in `OrbitState`. Drag input pauses it. The look-input test for the stick uses the same `gamepad_deadzone` as move/turn/pitch.
- Read path: `orbit_state_from_config` (`entity_spawner.rs:1390-1421`) is the one builder; verify `apply_camera_mode` (`action_executor.rs` ~1121-1240) goes through it. `resolve_orbit_config_for_multiplayer` returns the whole `CameraConfig`, so split cameras get `recenter` for free. Party/Shared and FirstPerson ignore it: validate warns when set there. Validate errors: `delay_secs < 0`, `speed_deg <= 0`.
- No `DIGEST_FORMAT_VERSION` bump, no golden-hash change (confirm with `sim_digest_tests`, `two_app_determinism_tests`).

### A4. primitive_world (the feature demo)
- `player_capsule` prefab: `camera: ( recenter: ( when: Moving, delay_secs: 1.5, speed_deg: 180.0 ) )`; keep `label_depth_scale.reference_distance` consistent with the default 2..20 range (scene comment `main.scene.ron:8-10`).
- `primitive_world.project.ron`: `global_claimed_gamepad_bindings: { "Start": "toggle_pause" },` (NOT `global_key_bindings`; precedent `local_coop_demo.project.ron:33`). The state machine already handles `toggle_pause`.
- A controls label in the main scene (plain ASCII): "W/S move, A/D strafe, Q/E turn, right-drag steer, left-drag look around". (A/D and Q/E are true only after Phase C; word the label for what Phase A really does, update it in C.)

### A5. Tests and docs
- Unit: `recenter_step` (shortest arc, no overshoot, wraparound); camera-yaw-from-character composition at several character yaws; serde (struct default, partial `camera:` parses, unknown field still rejected).
- Camera tests (`camera_modes_tests.rs`): camera stays behind after `Turn`; Right-drag changes character yaw and leaves the offset; Left-drag changes the offset only; recenter delay and suppression by drag; split camera with orbit disabled follows turning.
- **Pin: a click selects a target, a drag does not.** `targeting.rs:226` selects on `just_pressed(Left)` today; with Left-drag orbit the selection must not change after a drag past a small pixel threshold (implementation chooses: select on release below the threshold). Test it. The release and threshold logic stays in the capture layer (`click_select_capture_system` records the pick in `SimInput`), never in the fixed tick (architect note).
- CLI validate fixtures for the range errors and the Party/FirstPerson warning.
- Docs: docs/20 `CameraConfig` table (~2632-2662; document the offset meaning of `initial_yaw`, mouse button roles, the click-vs-drag rule), `capabilities/CLAUDE.md`, STATUS.

## Phase C: role fields (breaking; detail at its own plan-review)

- `schema/player.rs`: `InputMap`/`SeatInputsDef` fields: `forward`, `backward`, `strafe_left`/`strafe_right` (defaults `KeyA`/`KeyD`), new `turn_left`/`turn_right` (defaults `KeyQ`/`KeyE`; three-state keys, `defaults_for`, `resolve`). Removed with hints: `left`, `right`, `strafe_mouse_button`, and the old `look_*` names (renamed `camera_left/right/up/down`). The FirstPerson remap in `resolve` and its "write both" rule disappear; the schemes differ only in `run_mode` and stick ownership.
- Hint texts (`load_failure.rs` `SEAT_HINTS`, keyed by (found, outer)):
  - `left`/`right`: "removed: write turn_left/turn_right (Q/E by default) for keys that turn the character, or strafe_left/strafe_right (A/D by default) for keys that move it sideways" (neutral wording: in FirstPerson seats `left`/`right` meant sideways). Hints fire only for `SeatInputsDef` in the project file (`InputMap` is not `Deserialize`, prefab `inputs:` is gone); say so once in docs/15 and add the three rows to docs/15 and the docs/20 "Removed" table.
  - `strafe_mouse_button`: "removed: strafe_left/strafe_right (A/D) always strafe; hold the right mouse button to turn the character with the camera, or the left button to orbit the camera only".
  - `look_left` ... `look_down`: "renamed to camera_left, camera_right, camera_up, camera_down".
- `runtime/input.rs:355-392`: `strafe_*` always `Move.x`, `turn_*` always `Turn`; sim input structs unchanged (`Move`, `Turn`), no digest row.
- `seat_inputs.rs`, `validate.rs` (`input_map_key_fields`, `seat_compared_keys`, `empty_key_binding`, `controls_camera_mismatch` wording; remove `seats_share_strafe_mouse_button` and the strafe case of `mouse_button_shared_binding`), `query.rs` bindings rows, the camera look-key resolution in `entity_spawner.rs`.
- Migration (every project under `assets/projects/` validates and plays):
  - `local_coop_demo` p1: `camera_left KeyZ, camera_right KeyX`. p2 to p4: today's `left`/`right` become `turn_left`/`turn_right` on the same keys (arrows, J/L, numpad), `strafe_left`/`strafe_right: None`, each entry commented; look keys renamed.
  - `3rd_person_game_demo`: `orbit_button: "Either"` (prefabs.ron:29, 89, 134), move the `KeyE` ActionBar slot "Taunt" (`main.scene.ron:551`) to a free key, `options.scene.ron:54` mentions Q/E.
  - `first_person_starter`: comments (`.project.ron:35-37`, `prefabs.ron:49-50`) and hint label rewritten; Q/E turn works with mouse look. `blank_project` example comment rewritten.
  - `primitive_world` controls label updated to the final scheme.
  - CLI fixtures that put `KeyQ`/`KeyE` ActionBar slots on a default p1 may fire `movement_key_slot_collision`: find by `cargo test -p ironhold_cli`, fix fixture slots.
- Tests to rewrite: `first_person_tests.rs:331-357`, `ron_validation.rs:4389-4500`, `validate_cross_file.rs` ~2746, 2960-2990, 3022, `schema/player.rs` unit tests ~1070-1124, `local_coop_tests.rs` mouse tests (pin RMB turns character+camera, LMB orbits only, A/D never turn).
- Docs: docs/20 (331-354, 2379-2429, 2549) with a "Changed" row, docs/15, STATUS, `docs/dev/gamepad-routing.md`, `docs/dev/action-bar-input-routing.md`, `schema/CLAUDE.md`, `capabilities/CLAUDE.md`, supersede note on S1b-1b Decisions 4 and 6 in `planning/features/done/player_seat_s1b1b.md`.
- Keys are physical `KeyCode`s, so Q/E sit next to the movement keys on AZERTY too (labels differ); say so in one docs sentence.
- **Review additions (2026-12-23, agreed):**
  - Typed `KeyRole` enum replaces `InputMap::key(&str)` (schema/player.rs ~876-890; 11 callers in `input.rs`, 1 in `interactable.rs`).
  - Rename also: `first_person_camera_system` look-key reads (`capabilities/camera.rs` ~744-747), `OrbitState.look_*_key` (~178-184, 297-310) to `camera_*_key`, doc text `schema/camera.rs:208`; delete the dead `Parse InputMap.strafe_mouse_button` parser (~1317); `seat_inputs.rs` (~99, 109, 116-118, tests 141-149); `query.rs` 141-147.
  - `CameraConfig.look_speed` keeps its name; doc: "speed of the `camera_*` keys and the right stick, in rad/s".
  - Extra tests to check/update: `gamepad_binding_tests`, `entity_logic_tests`, `local_coop_tests` (press KeyA/KeyD), `same_frame_order_tests` (scene key binding, probably unaffected).
  - `mouse_button_shared_binding`: keep and extend (orbit case exists, ~validate.rs 4960): a `mouse_button: "Right"` (or matching) ActionBar slot also collides with `character_rotate_button`. Message: `slot "Q" uses the right mouse button, which also steers the character (character_rotate_button); one click both steers and fires. Use mouse_button: "Middle", or set character_rotate_button: None`.
  - `controls_camera_mismatch`: recheck wording ("leaves nothing to turn the character" is false once Q/E turn) or drop it; docs/20 control-scheme table shrinks to `run_mode` plus the stick note ("the scheme only picks run toggle vs hold, and who owns the right stick").
  - Taunt slot in `3rd_person_game_demo` moves `KeyE` to **`KeyR`** (free: taken are 1-8, i, T, P, Esc, F, WASD, Space, Shift, now Q/E); re-run `movement_key_slot_collision`.
  - Flycam: `KeyQ` (flycam `down`) now also turns the player in `camera_modes` flycam spectator room; accept, update the comment in `flycam_spectator_test.scene.ron` (~line 40).
  - Labels: `first_person_starter` hint add "Q/E turn"; `blank_project` p2 example as `turn_left`/`turn_right` arrows + `strafe_left`/`strafe_right: None`, drop `strafe_mouse_button` lines; `primitive_world` "A/D strafe, Q/E turn. Left-drag: look around. Right-drag: steer."; `3rd_person_game_demo` `options.scene.ron` add "Turn: Q/E" and fix the wrong "Sprint: Shift / Left Trigger" line (pad run default is East/B); local_coop p2 to p4 comment notes p1 strafes+turns, the others turn only.
  - `first_person_starter.project.ron:37` comment rewrite (old Q/E-strafe remap).
- Redesign candidates (own backlog items, not Phase C): retire `components.controls` (only `run_mode` default differs afterwards); flycam keys get their own seat-style config; per-seat control hints generated from `seat_inputs`; gamepad orbit around the character plus camera-relative movement (after P3a-2).

## Phase B: camera reset (detail draft 2026-12-23, for plan-review; planned at `7aed85d`)

Facts checked at `7aed85d`: pad buttons are string fields (`gamepad_jump/run/interact/target_next`, defaults South/East/West/North) read through `InputMap::gamepad_button(&str)` (3 callers: `input.rs`, `interactable.rs`, `targeting.rs`) and four hand-written `(field, name)` lists (`validate.rs` ~4662 collision list, `seat_inputs.rs:85`, plus the typed `parse_gamepad_button`); nothing under `assets/` uses `RightThumb`; `camera_*` keys are plain `Option<String>` (None = unbound) and `KeyRole` has 14 variants with `is_camera()`; `camera_orbit_system` (`Update`) already resolves the bound pad live via `BoundGamepad` (stick Y) and gates the character write on `sim.is_running()`; `primitive_world` has no `seat_inputs:` and its taken keys are W/A/S/D/Q/E/Space/Shift/Tab/F, M, C, Esc, 1-3.

Proposed design (decisions D1-D6 below are open):
- **Keyboard:** new `KeyRole::CameraReset` (15 roles, `is_camera()` true), field `camera_reset: Option<String>` on `SeatInputsDef` and `InputMap`, default unbound, same shape as `camera_left` etc. (so `KeyRole::ALL` already feeds validate, seat-entry warnings and `query bindings`). Resolved at spawn into `OrbitState.camera_reset_key`.
- **Pad:** `gamepad_camera_reset: String`, default `"RightThumb"` (R3), on `SeatInputsDef`/`InputMap`, resolved at spawn into `OrbitState.camera_reset_button: Option<GamepadButton>`; read in `camera_orbit_system` through `BoundGamepad` (`Gamepad::just_pressed`, fine in `Update`; the rule against polled edges applies to `FixedUpdate` only).
- **Effect (Orbit mode only):** `yaw_offset = 0`, `pitch = initial_pitch`, `idle_secs = 0`; zoom (radius) unchanged; ignored while the sim clock is held (pause); First-person, Flycam, Fixed ignore the fields. Presentation only: no digest change, not captured in replay (documented camera policy).
- **Recenter timer:** reset and the `camera_*` keys count as look input (reset clears `idle_secs`).
- **Validate / query:** `gamepad_camera_reset` joins the claimed-gamepad collision list and the seat-entry button-name check; `query bindings` shows the new rows; a `camera_reset` key equal to another seat key or an action-bar slot key is caught through `KeyRole::ALL`.
- **Demo:** `primitive_world` gets `seat_inputs: [(seat: "p1", camera_reset: "KeyV")]` in its project file and the controls label gains "V or R3: reset camera" (V is free there). Other projects get R3 by default, no key.
- **Tests:** resolve defaults and sources; `KeyRole::ALL` includes the new role; reset by key and by pad (offset and pitch restored, radius kept, `idle_secs` cleared); no reset while the clock is held; no effect on a first-person camera; validate fixtures (pad collision with `global_claimed_gamepad_bindings`, duplicate key). Docs: `docs/20` seat table and camera section, `gamepad-routing.md`, `schema/CLAUDE.md`, `capabilities/CLAUDE.md`, STATUS.

Plan-review round (architect + UX, 2026-12-23, no divergence so no cross-read; verdict Ready once D1 and D3 are answered). Folded in by agreement (no decision involved):
- The snap must be gated on `sim.is_running()` explicitly: the other orbit inputs freeze in a pause only because they scale by `Res<Time>` (`Time<Virtual>`), and a snap is not time-scaled. Say so in the code comment.
- Each Orbit camera resolves its own target's `BoundGamepad`, so seat p2's R3 resets only p2's camera; the key lives on each camera's `OrbitState`, so two seats sharing a key reset both (`seats_share_key` already reports it through `KeyRole::ALL`). Shared, Party, First-person, Flycam and Fixed cameras ignore the reset (document it). A reset during a drag snaps and the drag continues from 0; no special case.
- Checks: `seat_entry_warnings` and the claimed-gamepad collision include `gamepad_camera_reset`; an action-bar slot `gamepad_key: "RightThumb"` on the same seat is flagged like jump/run/interact/target_next (verify the seat's own buttons are in that comparison).
- Docs: reset paragraph in the docs/20 camera section (what it resets, Orbit only, ignored while paused, how to free R3), seat table rows, `gamepad-routing.md`, `schema/CLAUDE.md` PadRole rule. `primitive_world` label "V or R3: reset camera" as a fourth line at 34 px spacing: check it does not overlap the HUD at 1280x720; it matches `entity_logic_demo`'s existing "V: reset camera" label.
- Playtest additions: paused V/R3 does nothing; after a reset recenter waits its full delay; `local_coop_demo` room3 with two pads: each R3 resets only its own camera; `3rd_person_game_demo` R3 works unconfigured; `first_person_starter` R3 does nothing; scratch fixture: slot `gamepad_key: "RightThumb"` reports the collision and `gamepad_camera_reset: None` frees R3.
- Tests: `PadRole::ALL` completeness guard (same pattern as `KeyRole`); a seat with `gamepad_camera_reset: None` has no reset.
- Redesign candidates (own backlog items): one `RoleBinding` model for keys and pad buttons (shared three-state layering and sources); eased reset option (`reset_speed_deg`); R3 reset versus lock-on when the lock-on plan is detailed (reset as the no-target fallback); first-person "center view" on the same input.

Decisions for the plan-review (answered 2026-12-23: all recommendations accepted, see Open questions):
- **D1 pad-button typing:** typed `PadRole` enum (Jump, Run, Interact, TargetNext, CameraReset; `ALL`, `field()`, `InputMap::pad_button(PadRole)`, replacing `gamepad_button(&str)` and the hand-written lists) versus one more string arm. Recommended: typed, for the same reason `KeyRole` exists (a new role cannot be missed by validate, seat warnings, query).
- **D2 reset motion:** instant snap versus an eased sweep at the recenter speed. Recommended: instant (predictable, matches the key's intent; recenter already provides the gentle behaviour).
- **D3 unbinding the pad reset:** `gamepad_camera_reset` stays a plain button name (like the other four, no "None"), versus a layered optional that can be unbound. Recommended: decide with the reviewers; a designer who needs R3 free (for example a game using R3 for sprint) needs a way off.
- **D4 default pad button:** `RightThumb` (R3) versus unbound by default. Recommended: R3 (nothing in `assets/` uses it, it is the common convention, and the pad otherwise has no reset).
- **D5 default key:** unbound (as `camera_*`) versus a default letter. Recommended: unbound; designers choose, `primitive_world` shows how.
- **D6 `primitive_world` key:** `KeyV` (proposed) versus another letter.

## Playtest mapping (verified by grep at phase time, per workflow step 8)

| Phase | Project | What to try |
|---|---|---|
| A | `primitive_world` | walk, left-drag to look at the character's face, stop dragging and walk: camera swings back after ~1.5 s; turn with the stick: camera stays behind; Start pauses on a pad |
| A | `local_coop_demo` room3, room6 | split cameras follow each player's turning |
| A | `3rd_person_game_demo` | right-drag steer unchanged; a click still selects a target |
| C | `3rd_person_game_demo` | A/D strafe, Q/E turn, right-drag steer, left-drag orbit (new), click selects, the moved Taunt slot |
| C | `first_person_starter` | Q/E turn with the mouse captured |
| C | `local_coop_demo` room3, room6 | per-seat turn keys, strafe unbound |
| C | `blank_project` | defaults and the commented seat example |
| C | `primitive_world` | label reads right; A/D strafe, Q/E turn, left/right-drag as in Phase A |
| C | `camera_modes` flycam spectator room | Q lowers the flycam and also turns the player (accepted, commented) |
| C | `local_coop_demo` room3 | Z/X still orbit p1's camera after the rename |
| C | scratch project (not committed) | RON with `left:`, `strafe_mouse_button:`, `look_left:` shows each hint on the error screen; `query bindings` rows show turn/strafe/camera keys |
| B | `primitive_world` | R3 and the reset key (V) put the camera behind the character; V and R3 while paused do nothing; after a reset the recenter does not kick in at once (it waits its full delay); the fourth label "V or R3: reset camera" does not overlap the HUD at 1280x720 |
| B | `local_coop_demo` room3 (two pads) | each seat's R3 resets only its own player's camera |
| B | `3rd_person_game_demo` | R3 works with no configuration |
| B | `first_person_starter` | R3 does nothing |
| B | scratch fixture (not committed) | a slot `gamepad_key: "RightThumb"` reports `pad_button_slot_collision`; `gamepad_camera_reset: None` frees it |

## Open questions (for the phase plans)

- Phase A: confirm sign conventions and that `LocomotionState.moving` is readable from `camera_orbit_system`'s ordering without a new system dependency.
- Phase A: exact click-vs-drag threshold and whether selection moves to release.
- Phase C: ~~which free key the Taunt slot moves to~~ answered 2026-12-23: `KeyR`.
- Phase B, answered 2026-12-23 (Frank: "I accept the recommendations"): D1 typed `PadRole` enum; D2 instant snap; D3 every pad button becomes `Option<String>` with `None` = unbound (three-state, no RON migration); D4 `gamepad_camera_reset` defaults to `RightThumb` (R3); D5 `camera_reset` key unbound by default; D6 `primitive_world` uses `KeyV`, label "V or R3: reset camera".

## Acceptance criteria

- A: a character turned by any means keeps the camera behind it; Right-drag turns character and camera, Left-drag orbits only; `camera: (recenter: (...))` parses; `primitive_world` camera swings back after the delay while moving; a left click selects a target and a left drag does not; digest tests unchanged.
- C: default scene: A/D strafe, Q/E turn, in both schemes; all projects validate (strict clean where it was); removed fields (`left`, `right`, `strafe_mouse_button`, `look_*`) give a hint with the fix.
- B: R3 puts the camera behind the character on a pad; no keyboard key is bound by default.
