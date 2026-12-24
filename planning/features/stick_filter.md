# Feature: Stick filter and dead zones (scaled radial, separate move and look zones)

_Status: In Progress (branch `feature/stick_filter`; Ready 2026-12-24; plan-review done 2026-12-24, Frank answered D1 and D2 the same day; Frank's decisions of 2026-12-17 and his Xbox 360 measurement of 2026-12-24 folded in)_
_Planned at: `10d24cc` (2026-12-24)_

Sources: `planning/investigations/gamepad_stick_drift.md` (research 2026-12-16, decisions 2026-12-17, measurement 2026-12-24). Code facts below were re-checked against `integration` at `10d24cc` (the investigation's line numbers pre-date camera controls A/B/C). Backlog item: "Stick filter and dead zones".

## What

Gamepad sticks stop drifting. The engine today has one scalar `gamepad_deadzone` (0.15) applied **per axis**, with no rescale: a stick resting at (0.16, 0.03) leaks X, a stick leaving the zone jumps from 0 to 0.15, and the camera integrates any residual into a steady rotation. This feature adds one pure **scaled radial** filter used at every stick read, and splits the field into `left_stick_deadzone` (left stick) and `right_stick_deadzone` (right stick, camera look and character turn). Designers get two RON fields in `seat_inputs:`; players get a stick that goes quiet when released and ramps smoothly from the edge of the zone.

## Why

Frank's play-test of camera controls Phase B (Xbox 360 pad, right stick X rests about 0.10-0.15 to the right, sticks there after a release): the camera/character keeps rotating until a counter-motion. The right stick now drives the pad camera (pitch), the character turn and the first-person look, and the next phases (gamepad UI navigation, gamepad camera-relative movement) read sticks again, so the filter must exist once, before more readers appear.

## Facts (checked at `10d24cc`)

Stick reads, all through `Gamepad::get(GamepadAxis::..)` with a per-axis `abs() > deadzone` cut and no rescale:
- `runtime/input.rs:352` reads `controller.inputs.gamepad_deadzone`; `:379-382` left stick X/Y into `move_vec`; `:390-391` right stick X into `Turn` (skipped for a first-person camera). Runs in `FixedUpdate` (`input_translator_system`), live read, sticks are not latched in `SimInput`.
- `capabilities/camera.rs:339-340` (`camera_orbit_system`, `Update`): right stick **Y only** to pitch, `orbit.gamepad_deadzone` is **spawn-frozen** (`OrbitState.gamepad_deadzone`, `entity_spawner.rs:1424`, fallback 0.15 with no `InputMap`); the comment above it claims live resolution (stale).
- `capabilities/camera.rs:773-776` (`first_person_camera_system`, `Update`): right stick X and Y, `inputs.gamepad_deadzone` live from the target's `CharacterController`.
- Config: `schema/player.rs` `InputMap.gamepad_deadzone` (630), `SeatInputsDef.gamepad_deadzone` (745, serde default 0.15 via `default_gamepad_deadzone`, 980), copied in `resolve` (952); range check `0..1` in `seat_entry_warnings` (`runtime/scene_manager/seat_inputs.rs:105`).
- Uses outside source: 1 project file (`entity_logic_demo.project.ron`, a commented sample), docs (`docs/20_data_formats.md` x2, `docs/dev/gamepad-routing.md`), the capabilities CLAUDE.md line about pitch, and `gamepad_deadzone: 0.15` in 13 test files (29 occurrences in total across assets, docs and tests; `ironhold_cli` source has none). Tests that inject axes: `first_person_tests.rs` (7, full deflection 1.0 except one 0.10 inside-zone test) and `local_coop_tests.rs:5028` (1.0): full deflection stays 1.0 through the outer saturation, so no existing value changes.
- **`Gamepad::get` returns the RAW axis value** (verified in `bevy_input-0.18.0/src/gamepad.rs`: the axis system stores `filtered_value.raw` in `Gamepad::analog`, line 1618; Bevy's default +-0.05 dead zone and linear remap only shape the `GamepadAxisChangedEvent` values, which the engine does not read for sticks; only a 0.01 change threshold gates updates). So there is one zone, ours, and the zone values and Frank's measurement are in raw stick units. No `GamepadSettings` change is needed (the architect's first B1 was checked and withdrawn).
- Determinism: the translator reads the stick live inside the tick; a pure function of the stick vector adds no state, no digest row, no `DIGEST_FORMAT_VERSION` bump. Orbit pitch is presentation only.

## Approach

One pure module `runtime/stick.rs` (core, no platform code, unit-tested without Bevy):

```rust
/// Scaled radial dead zone: |raw| <= dz -> 0; above, rescaled so the output rises 0..1 from the zone edge to the outer
/// saturation; direction kept; NaN/inf -> 0; dz clamped to [0, 0.99].
pub fn stick_filter(raw: Vec2, deadzone: f32) -> Vec2
pub fn move_stick(raw: Vec2, deadzone: f32) -> Vec2   // stick_filter, nothing else
pub fn look_stick(raw: Vec2, deadzone: f32) -> Vec2   // stick_filter, then the look response curve: magnitude m -> m * m.sqrt() (an exact 1.5 power: sqrt is IEEE-exact, powf/libm is not bit-identical native vs wasm32; changing the curve means changing this formula)
pub const DEFAULT_LEFT_STICK_DEADZONE: f32 = 0.15;  // exported so a reader with no seat (gamepad UI navigation) shares the default
pub const DEFAULT_RIGHT_STICK_DEADZONE: f32 = 0.22;
pub const STICK_OUTER: f32 = 0.95;   // magnitude at or above this reads as 1.0 (a worn stick can still reach full tilt)
// look curve power 1.5: an engine constant, not RON (Frank 2026-12-17), fixed by the sqrt form above
```

Call sites (each reads **both** axes of its stick and filters the vector; the unused component is discarded):
- `input_translator_system`: left stick -> `move_stick(.., inputs.left_stick_deadzone)` into `move_vec`; right stick -> `stick_filter(.., inputs.right_stick_deadzone).x` into `Turn` (zone only, no curve: D2; unless a first-person camera owns the stick).
- `camera_orbit_system`: right stick -> `look_stick(.., orbit.right_stick_deadzone).y` to pitch (X discarded; it is `Turn`).
- `first_person_camera_system`: right stick -> `look_stick(.., inputs.right_stick_deadzone)` both axes.

RON surface (`seat_inputs:` entry, and `InputMap`, same names and defaults):
```ron
left_stick_deadzone: 0.15,   // left stick (movement), scaled radial, 0..1
right_stick_deadzone: 0.22,   // right stick (camera look and character turn), scaled radial, 0..1
```
`gamepad_deadzone` is **removed** (0.x, one user; no alias): `SeatInputsDef` keeps `deny_unknown_fields`, so a leftover `gamepad_deadzone` is a **parse error** (the project does not load; the error screen and `validate` show the hint) with a `SEAT_HINTS` row `(found "gamepad_deadzone", outer "SeatInputsDef")` (the mechanism Phase C used for `left`/`right`; it covers `seat_inputs:` entries). Hint text: `removed: split into left_stick_deadzone (default 0.15) and right_stick_deadzone (default 0.22); write your old value into both to keep the old behaviour, or raise the right stick one if the camera keeps turning after you let go`. `OrbitState.gamepad_deadzone` becomes `right_stick_deadzone`; stays spawn-resolved (the stale "resolved live" comment is corrected, not the design changed; redesign candidate below).

Defaults: `left_stick_deadzone` 0.15 (today's value, now scaled), `right_stick_deadzone` 0.22 (decision rule: measured resting 0.10-0.15 + 0.05 margin = 0.20, rounded to 0.22; one 3-decimal reading of Frank's pad can still adjust it before merge).

## Tasks

- [ ] `runtime/stick.rs`: `stick_filter`, `move_stick`, `look_stick`, constants; unit tests (table in the investigation: zero, inside zone, exactly at zone, along an axis, diagonal keeps angle, (1,0) -> (1,0), (1,1) clamps to length 1, outer saturation, symmetric negatives, NaN/inf, dz 0 and dz near 1, monotonic loop, curve cases, the diagonal residual the old per-axis code leaked, a resting offset like (0.14, 0.05) with `right_stick_deadzone` 0.22 -> exactly zero).
- [ ] Schema: replace `gamepad_deadzone` with the two zone fields (names per D1, answered) on `InputMap` and `SeatInputsDef` (serde defaults from `DEFAULT_*`), `resolve`, range validation in `seat_entry_warnings` (each in `0..1`), the `SEAT_HINTS` row (parse error + hint).
- [ ] Wire the three read sites; `OrbitState.right_stick_deadzone` rename and comment fix.
- [ ] Migrate: the 13 test files' `gamepad_deadzone: 0.15` fixtures (`InputMap { .., ..InputMap::default() }` where possible), `entity_logic_demo` sample comment, docs.
- [ ] Tests: extend `first_person_tests.rs` (`right_stick_inside_the_deadzone_does_nothing`, add a diagonal residual that leaks under the old per-axis cut), an orbit-pitch residual test (`camera_modes_tests.rs` pattern), a translator test for right-stick `Turn` and left-stick `Move` with a resting offset, seat-entry validation test, a `ron_validation` fixture for the removed-field hint.
- [ ] CLI: `cargo check -p ironhold_cli`, `cargo test -p ironhold_cli`; `query bindings` rows: it lists the `PadRole`s only, add the two zones so a designer sees the effective values; validate all projects; a CLI fixture for the removed-field hint.
- [ ] A test that pins the raw-read fact: a raw value through `Gamepad::get` equals the injected value (so a future Bevy change of `analog` is caught).
- [ ] Docs: `docs/20_data_formats.md` (seat table: two rows, replace the old; a short "Stick dead zones" paragraph with the scaled-radial behaviour and how to raise `right_stick_deadzone` for a worn pad), `docs/15_authoring_tools.md` (a row for the removed-field hint), `docs/dev/gamepad-routing.md`, `capabilities/CLAUDE.md` (pitch line). docs/20 wording: the zone is **radial** (measured from the stick's centre, not per axis; today's row says "below this magnitude" for a per-axis cut), values are in raw stick units ("your stick rests at 0.12: set the zone above that"), a symptom recipe ("the camera or character keeps turning after you let go: raise the right stick zone in 0.05 steps; a character that creeps: raise the left one"), (no `rot_speed` note needed: the turn is zone only), `runtime/CLAUDE.md` or `schema/CLAUDE.md` (one rule: every stick read goes through `runtime/stick.rs`; never a per-axis `abs() >` cut), `docs/STATUS.md`.

## Plan-review 2026-12-24 (architect + UX, one cross-read round)

Both reviewers: **Ready once D1 and D2 are answered.** The plan's code facts were verified against the source. Folded in above (uncontested): `Gamepad::get` is raw (the architect's first B1, a double Bevy filter, was checked in Bevy's source and withdrawn); the 1.5 power is `m * m.sqrt()` (the architect: `powf` is not bit-identical native vs wasm32); the removed field is a parse error with a `SEAT_HINTS` hint (the UX reviewer and the architect); `DEFAULT_*` constants exported; `query bindings` rows, docs wording (radial, raw units, symptom recipe), playtest lines.

Answered by the reviewers, no decision needed:
- Q2 engine constants (outer 0.95, curve 1.5, no RON field): agreed by both.
- Q3 default right stick zone 0.22: agreed by both (XInput's own recommendation is about 0.24 left / 0.265 right; the scaled zone keeps fine aim); do not wait for the 3-decimal reading.
- Q4 hint lives in `SEAT_HINTS` (`("gamepad_deadzone", "SeatInputsDef")`): agreed.
- Q5 public surface fits future readers; UI navigation later adds a digital "direction pressed" helper with hysteresis on top of `stick_filter` (not reshaping these functions).

### Decisions for Frank (answered 2026-12-24: "i agree with recommendations" -> D1 (c), D2 (a))

**D1. Field names. ANSWERED: (c) `left_stick_deadzone` / `right_stick_deadzone`.** (a) `move_deadzone` / `look_deadzone` (the draft). (b) `gamepad_move_deadzone` / `gamepad_look_deadzone`. (c) `left_stick_deadzone` / `right_stick_deadzone`. Pros/cons: (a) short, but it names a role, and the "look" zone also governs the third-person character turn; (b) groups with the other `gamepad_*` fields, same role problem; (c) names the physical stick that drifts ("my right stick drifts"), stays correct for the turn and for a later southpaw swap, slightly longer. Reviewers: UX recommends (c); the architect agrees. **Recommendation: (c).** Impact: names only; the migration is the same either way.

**D2. Right stick X (character turn in third person): zone only, or zone plus the look curve? ANSWERED: (a) zone only for the turn; zone plus curve for pitch and first-person look; `primitive_world` half-tilt turn is a playtest gate, switching to (b) is a one-line change.** The reviewers **crossed**: each adopted the other's first position in the cross-read.
- (a) Zone only for the turn; zone plus curve for pitch and first-person look. Pros: steering stays responsive (with zone plus curve, half tilt turns at about 0.24 x 3 rad/s = 0.7 rad/s, 40 deg/s); keeps every non-trivial math out of the fixed tick; the camera follows the turn (Phase A), so a sluggish turn reads as a sluggish camera. Cons: X and Y respond differently on one stick (their top speeds already differ); a second change of feel when camera-relative pad movement makes X a real camera orbit and gives it the curve.
- (b) Zone plus curve on the whole right stick. Pros: one feel for the stick now, no later change; per-prefab `rot_speed` can compensate. Cons: mid-tilt turning drags; raising `rot_speed` also raises full-tilt speed; the curve runs in the tick (fine with the exact `m * m.sqrt()` form).
- Reviewers now: the architect wants (a) (zone only), UX wants (b) (curve), each with a playtest gate in `primitive_world` (half-tilt turning must not feel sluggish; if it does, fall back to (a) and record it).
- **Recommendation: (a).** One extra line later is cheap in a 0.x engine, a sluggish steering stick is felt on day one, and (a) keeps the tick free of anything but exact arithmetic. The call site is one function choice, so switching to (b) after the playtest is a one-line change.

**D3 (step-4 review, answered 2026-12-24: "agreed" to option (b)). Third-person right stick, two jobs (X = Turn, Y = pitch): a small scaled AXIAL zone on the component each reader uses, after the radial zone.** One tested helper in `runtime/stick.rs` (`split_role_stick`, plus `split_role_pitch` with the look curve), an engine constant `SPLIT_AXIAL_ZONE`, no RON field; only subtraction, division and clamp (bit-exact on wasm32); full deflection stays exactly 1.0; `look_input` is set only when the pitch is non-zero after the axial step; first-person look keeps `look_stick` (both axes are look). Alternatives rejected: (a) leave the radial zone alone (holding the stick sideways to turn leaks pitch and resets the recenter timer, and the reverse); (c) a RON field per axis (more designer surface for a feel constant); (d) split the two jobs onto separate sticks or buttons (a control-scheme change). Value: the proposal said about 0.10, but after the radial rescale a stick held fully to one side with 0.12 raw slop on the other axis leaves about 0.125 there, so 0.15 was chosen (a deliberate diagonal push still clears it).

## Redesign candidates (not in this feature)

- First-person look writes the player `Transform` from `Update` with render `dt` (frame-rate dependent, not replay-deterministic): becomes a fixed-tick look input.
- Orbit `right_stick_deadzone` resolved live through the target's `InputMap` like the pad (today spawn-frozen on `OrbitState`).
- Player-facing stick settings (dead zone and sensitivity per seat, from an options screen): the UX reviewer raised the priority to soon after this feature, since the RON value is only a designer-time default and a player with a worn pad in a web build has no other fix. `look_sensitivity` and `look_curve` as RON fields later.
- A stick readout in the inspector (raw and filtered vector) so a designer can measure a pad's resting offset instead of guessing.
- Latch stick levels into `SimInput` in the capture layer (filtered and quantised) so replay captures pad play: the P3a direction (architect).
- A digital direction-pressed helper with hysteresis for gamepad UI navigation (add with that phase).

## Acceptance criteria

- Given an Xbox 360 pad whose right stick rests at up to 0.15 off centre, when the player releases the stick, then the orbit pitch, the character turn and the first-person look all read zero.
- Given a stick moved slowly from centre, when it leaves the zone, then the output ramps from 0 (no step to the zone edge).
- Given a resting offset (0.16, 0.03) (magnitude 0.163, below the 0.22 look zone), then nothing moves; the old per-axis cut leaked X there. A diagonal offset (0.14, 0.14) (magnitude 0.198) is silent too.
- Given full deflection (1.0), then the output magnitude is exactly 1.0 (goldens and existing tests unchanged).
- `gamepad_deadzone` in a seat entry is a parse error (the project does not load) whose hint names the two new fields; `ironhold validate` reports the same.
- No `DIGEST_FORMAT_VERSION` change; `two_app_determinism_tests`, `sim_digest_tests`, `sim_input_tests` unchanged.

## Playtest mapping (verify each by playing; not from memory)

| Project | Check |
|---|---|
| `primitive_world` (Xbox 360 pad) | hands off the pad for 30 s: nothing moves; push the right stick right and release: the camera and the character stop; slow deflection ramps smoothly; turn speed at half tilt feels acceptable |
| `first_person_starter` | right-stick look: hands off, nothing drifts; slow ramp; flick and release |
| `local_coop_demo` room3 (two pads) | give p2 a different right stick zone: only p2's camera changes; the pads do not affect each other |
| `3rd_person_game_demo` | left stick walking ramps smoothly from a small tilt; hands off the pad for 30 s: the character does not creep (the left zone 0.15 is below XInput's own guidance of about 0.24, so a worn left stick may need a higher value) |
| `first_person_starter` (second line) | track a slowly moving target with the stick: no dead feel near centre |
| `primitive_world` (Xbox 360 pad, D3) | hold the right stick fully right for 5 s: the camera pitch must not change; hold it fully up: the character must not turn; turn hard while walking: the recenter still swings back after its delay; a slow diagonal push both turns and tilts |
| `primitive_world` | unplug and replug the same pad: the zones still apply |
| `entity_logic_demo` | seat sample comment shows the new fields |
