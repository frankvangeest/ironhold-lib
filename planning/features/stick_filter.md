# Feature: Stick filter and dead zones (scaled radial, separate move and look zones)

_Status: Draft (2026-12-24; Frank's decisions of 2026-12-17 and his Xbox 360 measurement of 2026-12-24 folded in; needs `/plan-review`)_
_Planned at: `10d24cc` (2026-12-24)_

Sources: `planning/investigations/gamepad_stick_drift.md` (research 2026-12-16, decisions 2026-12-17, measurement 2026-12-24). Code facts below were re-checked against `integration` at `10d24cc` (the investigation's line numbers pre-date camera controls A/B/C). Backlog item: "Stick filter and dead zones".

## What

Gamepad sticks stop drifting. The engine today has one scalar `gamepad_deadzone` (0.15) applied **per axis**, with no rescale: a stick resting at (0.16, 0.03) leaks X, a stick leaving the zone jumps from 0 to 0.15, and the camera integrates any residual into a steady rotation. This feature adds one pure **scaled radial** filter used at every stick read, and splits the field into `move_deadzone` (left stick) and `look_deadzone` (right stick, camera look and character turn). Designers get two RON fields in `seat_inputs:`; players get a stick that goes quiet when released and ramps smoothly from the edge of the zone.

## Why

Frank's play-test of camera controls Phase B (Xbox 360 pad, right stick X rests about 0.10-0.15 to the right, sticks there after a release): the camera/character keeps rotating until a counter-motion. The right stick now drives the pad camera (pitch), the character turn and the first-person look, and the next phases (gamepad UI navigation, gamepad camera-relative movement) read sticks again, so the filter must exist once, before more readers appear.

## Facts (checked at `10d24cc`)

Stick reads, all through `Gamepad::get(GamepadAxis::..)` with a per-axis `abs() > deadzone` cut and no rescale:
- `runtime/input.rs:352` reads `controller.inputs.gamepad_deadzone`; `:379-382` left stick X/Y into `move_vec`; `:390-391` right stick X into `Turn` (skipped for a first-person camera). Runs in `FixedUpdate` (`input_translator_system`), live read, sticks are not latched in `SimInput`.
- `capabilities/camera.rs:339-340` (`camera_orbit_system`, `Update`): right stick **Y only** to pitch, `orbit.gamepad_deadzone` is **spawn-frozen** (`OrbitState.gamepad_deadzone`, `entity_spawner.rs:1424`, fallback 0.15 with no `InputMap`); the comment above it claims live resolution (stale).
- `capabilities/camera.rs:773-776` (`first_person_camera_system`, `Update`): right stick X and Y, `inputs.gamepad_deadzone` live from the target's `CharacterController`.
- Config: `schema/player.rs` `InputMap.gamepad_deadzone` (630), `SeatInputsDef.gamepad_deadzone` (745, serde default 0.15 via `default_gamepad_deadzone`, 980), copied in `resolve` (952); range check `0..1` in `seat_entry_warnings` (`runtime/scene_manager/seat_inputs.rs:105`).
- Uses outside source: 1 project file (`entity_logic_demo.project.ron`, a commented sample), docs (`docs/20_data_formats.md` x2, `docs/dev/gamepad-routing.md`), the capabilities CLAUDE.md line about pitch, and `gamepad_deadzone: 0.15` in 13 test files (29 occurrences in total across assets, docs and tests; `ironhold_cli` source has none). Tests that inject axes: `first_person_tests.rs` (7, full deflection 1.0 except one 0.10 inside-zone test) and `local_coop_tests.rs:5028` (1.0): full deflection stays 1.0 through the outer saturation, so no existing value changes.
- Bevy 0.18 already clamps at +-0.05 (`AxisSettings` default, nothing overrides it): the engine's zone sits on top of it; harmless.
- Determinism: the translator reads the stick live inside the tick; a pure function of the stick vector adds no state, no digest row, no `DIGEST_FORMAT_VERSION` bump. Orbit pitch is presentation only.

## Approach

One pure module `runtime/stick.rs` (core, no platform code, unit-tested without Bevy):

```rust
/// Scaled radial dead zone: |raw| <= dz -> 0; above, rescaled so the output rises 0..1 from the zone edge to the outer
/// saturation; direction kept; NaN/inf -> 0; dz clamped to [0, 0.99].
pub fn stick_filter(raw: Vec2, deadzone: f32) -> Vec2
pub fn move_stick(raw: Vec2, deadzone: f32) -> Vec2   // stick_filter, nothing else
pub fn look_stick(raw: Vec2, deadzone: f32) -> Vec2   // stick_filter, then the look response curve (power LOOK_CURVE on the magnitude)
pub const STICK_OUTER: f32 = 0.95;   // magnitude at or above this reads as 1.0 (a worn stick can still reach full tilt)
pub const LOOK_CURVE: f32 = 1.5;     // engine constant, not RON (Frank 2026-12-17)
```

Call sites (each reads **both** axes of its stick and filters the vector; the unused component is discarded):
- `input_translator_system`: left stick -> `move_stick(.., inputs.move_deadzone)` into `move_vec`; right stick -> `look_stick(.., inputs.look_deadzone).x` into `Turn` (unless a first-person camera owns the stick).
- `camera_orbit_system`: right stick -> `look_stick(.., orbit.look_deadzone).y` to pitch (X discarded; it is `Turn`).
- `first_person_camera_system`: right stick -> `look_stick(.., inputs.look_deadzone)` both axes.

RON surface (`seat_inputs:` entry, and `InputMap`, same names and defaults):
```ron
move_deadzone: 0.15,   // left stick (movement), scaled radial, 0..1
look_deadzone: 0.22,   // right stick (camera look and character turn), scaled radial, 0..1
```
`gamepad_deadzone` is **removed** (0.x, one user; no alias): `SeatInputsDef` keeps `deny_unknown_fields` and a leftover `gamepad_deadzone` gets a hint naming the two new fields (the `SEAT_HINTS` mechanism in `runtime/scene_manager/load_failure.rs` — verify it covers `seat_inputs:` entries, else the hint goes in the existing seat-entry parse-error path). `OrbitState.gamepad_deadzone` becomes `look_deadzone`; stays spawn-resolved (the stale "resolved live" comment is corrected, not the design changed; redesign candidate below).

Defaults: `move_deadzone` 0.15 (today's value, now scaled), `look_deadzone` 0.22 (decision rule: measured resting 0.10-0.15 + 0.05 margin = 0.20, rounded to 0.22; one 3-decimal reading of Frank's pad can still adjust it before merge).

## Tasks

- [ ] `runtime/stick.rs`: `stick_filter`, `move_stick`, `look_stick`, constants; unit tests (table in the investigation: zero, inside zone, exactly at zone, along an axis, diagonal keeps angle, (1,0) -> (1,0), (1,1) clamps to length 1, outer saturation, symmetric negatives, NaN/inf, dz 0 and dz near 1, monotonic loop, curve cases, the diagonal residual the old per-axis code leaked, a resting offset like (0.14, 0.05) with `look_deadzone` 0.22 -> exactly zero).
- [ ] Schema: replace `gamepad_deadzone` with `move_deadzone` and `look_deadzone` on `InputMap` and `SeatInputsDef` (serde defaults), `resolve`, range validation in `seat_entry_warnings` (each in `0..1`), the removed-field hint.
- [ ] Wire the three read sites; `OrbitState.look_deadzone` rename and comment fix.
- [ ] Migrate: the 13 test files' `gamepad_deadzone: 0.15` fixtures (`InputMap { .., ..InputMap::default() }` where possible), `entity_logic_demo` sample comment, docs.
- [ ] Tests: extend `first_person_tests.rs` (`right_stick_inside_the_deadzone_does_nothing`, add a diagonal residual that leaks under the old per-axis cut), an orbit-pitch residual test (`camera_modes_tests.rs` pattern), a translator test for right-stick `Turn` and left-stick `Move` with a resting offset, seat-entry validation test, a `ron_validation` fixture for the removed-field hint.
- [ ] CLI: `cargo check -p ironhold_cli`, `cargo test -p ironhold_cli`; `query bindings` shows the two zones if it lists the old one (it does not today, verify); validate all projects.
- [ ] Docs: `docs/20_data_formats.md` (seat table: two rows, replace the old; a short "Stick dead zones" paragraph with the scaled-radial behaviour and how to raise `look_deadzone` for a worn pad), `docs/dev/gamepad-routing.md`, `capabilities/CLAUDE.md` (pitch line), `runtime/CLAUDE.md` or `schema/CLAUDE.md` (one rule: every stick read goes through `runtime/stick.rs`; never a per-axis `abs() >` cut), `docs/STATUS.md`.

## Open questions (for `/plan-review`)

1. The right stick X in orbit and third-person play drives the **character turn**, not the camera. Should that read use `look_stick` (zone **and** curve) or `move_stick`-style (zone only)? Proposed: `look_stick` for the whole right stick everywhere (one stick, one feel; the curve also gives finer turning). Playtest-sensitive: turn speed at half tilt drops a lot (0.5 -> (0.5-0.22)/(0.95-0.22) = 0.38 after the rescale, about 0.24 after the 1.5 curve), so the turn may feel sluggish at mid tilt: the alternative is zone-only for the turn.
2. `LOOK_CURVE` 1.5 and `STICK_OUTER` 0.95 as engine constants (accepted 2026-12-17); confirm no RON field now.
3. `look_deadzone` default 0.22 vs 0.20 (computed from Frank's estimate) vs waiting for the 3-decimal reading. Proposed: 0.22.
4. Hint for the removed `gamepad_deadzone` (breaking RON, one fixture-only user): where the hint lives.
5. Future readers (gamepad UI navigation, camera-relative movement) call `stick_filter` / `move_stick`: confirm the module's public surface is what they want, so it is not reshaped again.

## Redesign candidates (not in this feature)

- First-person look writes the player `Transform` from `Update` with render `dt` (frame-rate dependent, not replay-deterministic): becomes a fixed-tick look input.
- Orbit `look_deadzone` resolved live through the target's `InputMap` like the pad (today spawn-frozen on `OrbitState`).
- Player-facing deadzone and sensitivity settings (Phase 3 in the investigation), `look_sensitivity` and `look_curve` as RON fields, a debug stick overlay (`inspector`).

## Acceptance criteria

- Given an Xbox 360 pad whose right stick rests at up to 0.15 off centre, when the player releases the stick, then the orbit pitch, the character turn and the first-person look all read zero.
- Given a stick moved slowly from centre, when it leaves the zone, then the output ramps from 0 (no step to 0.15).
- Given a resting offset (0.16, 0.03) (magnitude 0.163, below the 0.22 look zone), then nothing moves; the old per-axis cut leaked X there. A diagonal offset (0.14, 0.14) (magnitude 0.198) is silent too.
- Given full deflection (1.0), then the output magnitude is exactly 1.0 (goldens and existing tests unchanged).
- `gamepad_deadzone` in a seat entry is a load warning with a hint naming `move_deadzone` and `look_deadzone`.
- No `DIGEST_FORMAT_VERSION` change; `two_app_determinism_tests`, `sim_digest_tests`, `sim_input_tests` unchanged.

## Playtest mapping (verify each by playing; not from memory)

| Project | Check |
|---|---|
| `primitive_world` (Xbox 360 pad) | hands off the pad for 30 s: nothing moves; push the right stick right and release: the camera and the character stop; slow deflection ramps smoothly; turn speed at half tilt feels acceptable |
| `first_person_starter` | right-stick look: hands off, nothing drifts; slow ramp; flick and release |
| `local_coop_demo` room3 (two pads) | two pads drift independently of each other |
| `3rd_person_game_demo` | left stick walking ramps smoothly from a small tilt |
| `entity_logic_demo` | seat sample comment shows the new fields |
