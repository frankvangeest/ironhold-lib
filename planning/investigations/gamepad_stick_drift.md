# Gamepad stick drift (camera stick)

_Investigation note (read-only research by a Claude agent, 2026-12-16; found at `86f9b18`). Written after the S1b-1b play-test (Frank: menu not navigable with a pad, camera-stick drift, camera should stay behind the character in `primitive_world`). Claims marked unverified in the text were not checked. Frank accepted the recommendations on 2026-12-17; the accepted decisions are listed here and the work is split into the backlog items named below. Each item needs its own plan and `/plan-review` before code._

**Decisions (Frank, 2026-12-17):**
- Accepted: one pure scaled-radial `stick_filter` used at every call site; split `gamepad_deadzone` into `move_deadzone` (0.15) and `look_deadzone` (provisional 0.22, final = measured resting value + 0.05); engine constants for the outer zone and the look curve; old field removed and everything migrated.
- Frank measures his own pad first (web gamepad tester or Windows calibration); the drift is on the camera stick (right stick). Which pad: ask Frank.
- **Measurement (Frank, 2026-12-24, camera controls Phase B playtest; an estimate by eye, no logged values):** Xbox 360 controller. The right stick X rests slightly to the right, roughly 10-15% (0.10-0.15) of travel, not always (sometimes it is centred), and after pushing right and releasing it stays a little off to the right (spring hysteresis). After a small move or an R3 click and release the orbit keeps rotating until a small counter-motion. Reading: resting magnitude up to about 0.15, which the provisional `look_deadzone` 0.22 (decision rule: 0.15 + 0.05, rounded up to the next 0.025 = 0.20, so 0.22 covers it) would silence, and the residual after a release is the sticky case a scaled radial zone handles. Still worth one 3-decimal reading (web gamepad tester, right stick released from each direction, 10 s) to fix the final value; the Xbox 360 pad is the reference pad for the final number and the diagonal-residual regression test.
- Backlog item: `Stick filter and dead zones`. Note the orbit camera's right-stick X turns the CHARACTER (not the camera): that belongs to the camera item below.

---

Date 2026-12-16. Read-only. Code claims verified by reading the files cited; unverified items are marked UNVERIFIED. Paths are relative to `crates/ironhold_core/src/` unless noted.

## Summary

- The engine's only dead zone is one scalar, `InputMap.gamepad_deadzone` (default 0.15, `schema/player.rs:750`), applied PER AXIS, NOT rescaled, with NO smoothing and no outer zone. Movement, character turn (right stick X), first-person look and orbit pitch (right stick Y) all share it.
- Bevy 0.18 already filters before us: default `AxisSettings` has a +-0.05 dead zone, livezone +-1.0, threshold 0.01 (`bevy_input-0.18.0/src/gamepad.rs:1000-1010`). Nothing in `crates/` overrides `GamepadSettings`/`AxisSettings` (grep for `GamepadSettings|set_axis_settings|AxisSettings` in `crates` returned no file). So there are two stacked filters: Bevy 0.05 (clamps to 0, no rescale), then ours 0.15 (cut, no rescale). Effective inner dead zone is 0.15, and a stick that rests at 0.15-0.2 leaks straight through.
- Per-axis (square) dead zone: a stick resting at (0.12, 0.14) is silent, but a stick resting at (0.16, 0.03) emits X only, and any diagonal drift can pass on one axis while the other is cut. There is also a step: output jumps from 0 to 0.15 at the threshold (no rescale), so slow deliberate input feels notchy and a resting value just above 0.15 is a constant creep.
- Camera look integrates: pitch (orbit) and yaw/pitch (first person) accumulate `axis * rate * dt` every frame, so any residual above the dead zone is a permanent steady rotation until the camera hits its clamp. Orbit pitch at residual 0.16 with `look_speed` 2.0 rad/s = 0.32 rad/s (about 18 deg/s), so it pins to min/max pitch within seconds. That matches "drift" being noticed on the camera and not on movement (movement stops the moment you let go, a camera does not).
- Right stick X in the orbit (3rd person) case does not touch the camera at all: it emits `Turn` which rotates the CHARACTER (`runtime/input.rs:410`, `capabilities/player.rs:819,843-845`, `rot_speed` default 3.0 rad/s, `entity_spawner.rs:1107`). Residual 0.16 on X = 0.48 rad/s (27 deg/s) character spin. Frank may be seeing that as "camera drift". Orbit `yaw` is never written by the stick (grep of `orbit.yaw` shows only mouse and keyboard look), which is also why the camera does not stay behind the character (separate topic).
- Determinism: orbit pitch is presentation only. Character `Turn` and the first-person look are not (see Q3). Changing the dead zone changes sim inputs for a pad-driven run, but gamepad sticks are sampled live and are not latched in `SimInput`, so there is no recorded-replay of sticks to break today (UNVERIFIED for the replay harness; see Q3).
- Whether Frank's pad is worn or the engine is at fault cannot be decided from code: 0.15 is a normal default, a worn stick commonly rests at 0.08-0.2. Measure first (section How to measure).

## Current state with file:line

1. Axis reads
   - `runtime/input.rs:398-401`: `LeftStickX/Y` via `gp.get(GamepadAxis::...)`, `if lx.abs() > deadzone { move_vec.x += lx }`, same for Y. Per axis, no rescale. Deadzone read at `input.rs:353` from `controller.inputs.gamepad_deadzone`.
   - `runtime/input.rs:409-410`: `RightStickX`, `if !first_person_look && rx.abs() > deadzone { turn -= rx }`. Sent as `InputAction::Turn(turn)` (`input.rs:422-427`).
   - `capabilities/camera.rs:270-276` (orbit): `RightStickY`, `if stick_y.abs() > orbit.gamepad_deadzone { pitch = (pitch + stick_y * look_speed * dt).clamp(..) }`. `dt = time.delta_secs()` (line 239), system in `Update`, so render delta. `orbit.gamepad_deadzone` is pre-resolved at spawn from the player's `InputMap` (`entity_spawner.rs:1380`, fallback 0.15 when no InputMap), comment at `camera.rs:182-184`. NOTE: the orbit doc comment at 262-266 says it is resolved live from `BoundGamepad`, but the deadzone is spawn-frozen (the stale-copy problem the comment warns about, harmless unless a seat's deadzone changes at runtime).
   - `capabilities/camera.rs:672-680` (first person): `RightStickX/Y`, per-axis `> inputs.gamepad_deadzone`, `yaw_rate -= rx`, `pitch_rate += ry`; applied at 684-697 as `rate * fp.look_speed * dt` (default 2.5 rad/s, `schema/camera.rs:158`), `dt = time.delta_secs()` or 0 when the sim is held (line 647).
   - Character turn consumer: `capabilities/player.rs:819-821`, `843-845`: `angle = rotation * rot_speed * time.delta_secs()` in `FixedUpdate`, so `Time<Fixed>` delta.
2. Dead zone config: `InputMap.gamepad_deadzone` (`schema/player.rs:415`, serde default 0.15 at 527/750); also on `SeatInputsDef` entries (validated 0..1 at `runtime/scene_manager/seat_inputs.rs:103`). Documented `docs/20_data_formats.md:2400` ("movement, turn, and camera pitch"). Same value for move and look: yes, one field.
3. Shape: per-axis (square), no radial magnitude, no rescale, no outer dead zone/saturation (Bevy livezone 1.0 only), no curve, no smoothing, no sensitivity setting for sticks (rates are the camera/controller `look_speed`/`rot_speed`).
4. Bevy: 0.18.0 (`Cargo.toml:12`). `AxisSettings::default`: deadzone +-0.05, livezone +-1.0, threshold 0.01; `clamp` returns 0 inside the dead zone and passes raw values elsewhere, so `Gamepad::get` returns the raw value outside +-0.05 (no rescale). The 0.01 change threshold means tiny jitter below 0.01 does not even update the axis. Mild double filtering (0.05 inside our 0.15), harmless. UNVERIFIED: that `Gamepad::get` returns the `clamp`ed value rather than the "scaled" one; I read `clamp` and `filter` (gamepad.rs:1265, 1290) but did not trace `Gamepad::get` itself.
5. Test: `tests/first_person_tests.rs:214-222` pins "inside deadzone does nothing" for first person. Many tests construct `gamepad_deadzone: 0.15`.

## Likely cause

Ranked:
1. Worn/uncentred right stick resting above 0.15 on one axis (hardware, common on used Xbox/PS pads, often 0.1-0.3), made visible because the engine integrates the axis into a rotation and has a non-scaled hard threshold. Engine-side it is "right behaviour for the wrong filter".
2. Engine weaknesses that make it worse: per-axis square zone, no rescale (jump to 0.15 on leaving the zone), one value for move and look, no per-player/player-facing sensitivity or deadzone setting, and the orbit camera/character turn being stick-integrated with no smoothing.
3. Less likely: the drift is on the LEFT stick (move) -- movement would show as slow walking; or a second pad bound to the wrong seat. Check which stick via the measurement below.

## What good games do (web sources)

- Scaled radial dead zone: measure the stick vector's magnitude, zero it below the dead zone, and rescale the remainder so output goes 0..1 continuously: `out = dir * (mag - dz) / (1 - dz)`, clamped to 1. Avoids the jump at the edge and keeps diagonals/angles correct. Source: [Doing thumbstick dead zones right (Game Developer)](https://www.gamedeveloper.com/disciplines/doing-thumbstick-dead-zones-right); also [Input is hard: Deadzones](https://medium.com/@_Gaeel_/input-is-hard-deadzones-73426e9608d3).
- Typical values: Microsoft XInput sample constants 7849/32767 = 0.24 (left) and 8689/32767 = 0.27 (right) -- reported via a secondary source ([techbloat](https://www.techbloat.com/xbox-controller-dead_zone...) search result: https://www.techbloat.com/xbox-controller-dead-zone-and-stick-sensitivity-settings-explained.html), not verified against Microsoft's own page. Note the RIGHT stick default is larger than the left. Common practice: 0.15-0.25 inner; many games expose it as a slider. Godot docs: a dead zone should be high enough to ignore drift and low enough not to eat real input ([Godot controllers docs](https://docs.godotengine.org/en/stable/tutorials/inputs/controllers_gamepads_joysticks.html)). Game Developer notes vendors' recommended inner value is a start, test on many pads, and there is no standard outer value (typical outer/saturation 0.95-0.98 so a worn stick can still reach 1.0).
- Steam Input users report a non-scaled 20% zone makes output jump to 20% on leaving the zone ([Steam Deck thread](https://steamcommunity.com/app/1675200/discussions/2/3761104682792152736), user report, not official).
- Not found: official recommended defaults for Unity Input System or Steam Input (UNVERIFIED from memory: Unity's stick dead zone processor defaults to min 0.125, max 0.925; verify in its docs before citing).
- Camera look additionally: a response curve (power 1.5-2, so small deflection is slow and fine aiming is easy) and a look sensitivity setting for players. A power curve also shrinks leaked drift: 0.1 residual -> 0.03 at power 1.5 (after scaling).

Drift arithmetic for our code (orbit pitch `look_speed` 2.0 rad/s, FP 2.5 rad/s, character turn 3.0 rad/s, current zone 0.15, unscaled):
- residual 0.14: silent. residual 0.16: 0.32 rad/s pitch (18 deg/s), 0.40 rad/s FP (23 deg/s), 0.48 rad/s turn (27 deg/s): obvious.
- With scaled 0.2 zone: residual 0.16 -> 0; residual 0.22 -> (0.22-0.2)/0.8 = 0.025 -> 0.05 rad/s (3 deg/s), barely noticeable. With scaled 0.25: tolerates residual up to 0.25.
- So a scaled radial 0.20-0.25 look zone hides typical drift (residual up to 0.2-0.25) and removes the step. Movement can stay about 0.15-0.2.

## Determinism (Q3)

- Orbit pitch (`camera_orbit_system`, `Update`, writes only `OrbitState` and the camera transform) is presentation only. UNVERIFIED that it is in the `Update` chain (I saw `Res<Time>` and `time.delta_secs()`; the crate CLAUDE says camera follow stays in `Update`).
- Right stick X -> `InputAction::Turn` -> `player_movement_system` in `FixedUpdate` rotates the player Transform: SIM state. It samples the stick live in the tick (`input.rs:398-411`; sticks are explicitly not latched, `docs/dev/40_determinism_and_networking.md:284`). A dead zone change alters the simulated turn for a given stick value, which only matters if a recorded stick trace were replayed; sticks are not in `SimInput` (edges only), so there is no stick recording to invalidate today. UNVERIFIED: whether a replay/harness path feeds synthetic `Gamepad` axes (check `tests/sim_input_tests.rs`, `two_app_determinism_tests.rs`, `local_coop_tests.rs`); tests that set axes with exact values (0.15 fixtures) must be re-checked.
- First-person look (`first_person_camera_system`, line 532 of `lib.rs`, `Update`) writes the PLAYER Transform (`camera.rs:686-688`) with render `dt`: this is presentation driving sim state, existing behaviour, outside this question but worth knowing: the FP stick look has frame-rate-dependent integration and is not deterministic regardless of dead zone. Flag as redesign candidate.
- Digest: `sim_digest` hashes transforms, so a stick-driven run changes the digest if input values change; no test or golden hash is affected by a pure-function change unless a test feeds a stick value between 0.15 and the new zone edge. Implementation must apply the same function in one place so move/turn/look cannot disagree.

## Options and recommendation

Option A: keep the scalar, replace the per-axis cut with an engine-side scaled radial dead zone (pure function `stick_filter(raw: Vec2, dz: f32, outer: f32, curve: f32) -> Vec2`) used by all five read sites.
Option B: A plus split `gamepad_deadzone` into `move_deadzone` and `look_deadzone` (look default higher, 0.2) plus `look_curve`/outer saturation as engine consts first.
Option C: B plus player-facing settings (runtime, persisted) for deadzone and sensitivity.
Option D: leave it, tell Frank to raise `gamepad_deadzone` in RON (cheap, but per-axis no-rescale stays, and one value for both sticks).

Pros/cons/impact:
- A: fixes jump and diagonal bias; low risk; no RON change; changes feel slightly for everyone (the edge is now smooth). Does not by itself pick a per-stick value.
- B: right fix for the data: movement tolerates small zone, look wants bigger; a RON field rename is a breaking change but only `entity_logic_demo`, `local_coop_demo` (commented) and test fixtures (about 25 `gamepad_deadzone: 0.15` occurrences in tests) use it. Matches design priorities (long-term design over compat).
- C: biggest designer/player value, but needs a settings/persistence surface the engine may not have; larger scope; defer.
- D: no code, does not fix cause; useful as an immediate experiment.

Recommendation: A + B now (one phase), engine consts for outer zone (0.95) and a mild look curve (power 1.5) inside the function, defaults `move_deadzone: 0.15`, `look_deadzone: 0.22`; defer C. Choose the final defaults only after measuring Frank's pads.

## Proposed RON surface

On `InputMap` and the `seat_inputs:` entry (same names, same defaults, so seat entries keep mirroring `InputMap`):

```
move_deadzone: 0.15,   // left stick, scaled radial, 0..1
look_deadzone: 0.22,   // right stick (camera look and character turn), scaled radial
```
Remove `gamepad_deadzone` (breaking; migrate every project and the validation at `seat_inputs.rs:103`, docs `20_data_formats.md:2400,2559`, `entity_logic_demo.project.ron:26`, tests). Optional later: `look_curve: 1.5`, `look_sensitivity: 1.0` (multiplier on `look_speed`/`rot_speed` for stick only). Outer saturation stays an engine const. Validation: both in `0.0..1.0`, warn if look < move by more than 0.1 is NOT needed.

Where to apply: ONE helper in `runtime/input.rs` (or a small `runtime/stick.rs`), used by `input_translator_system` (left stick, right stick X turn), `camera_orbit_system` (needs both RightStickX and Y read together to be radial: today it reads only Y, so radial filtering needs the X read too; X is discarded, only filtered Y used), `first_person_camera_system`. Decide per consumer which stick vector component is used, always after filtering the vector.

## How to measure

Before choosing the default (data, not guesses):
- Cheapest: a temporary `info!` once a second logging `LeftStickX/Y`, `RightStickX/Y` raw values per bound pad with the stick untouched, for 10 s, for each pad Frank owns (also after releasing from each direction: let go from up/left/down/right, since worn sticks rest differently depending on the last direction). Needs code, but is throwaway (do not commit).
- No-code alternatives: the browser Gamepad API tester (e.g. any online gamepad-tester page; Chrome `chrome://` has no built-in one, so use a web tester) shows raw axes with 3 decimals; Windows "Set up USB game controllers" calibration view shows centre. Both show the OS/driver raw value, before Bevy's 0.05 filter. The numbers to record: max abs resting value per axis over 10 s and per release direction.
- The dev build's `inspector` (egui world inspector, backtick) can show the `OrbitState.pitch` and the player Transform rotation changing with no input: if `pitch` pins to a clamp or the character spins with the stick untouched, that confirms engine-visible drift. It does not list raw gamepad axes (UNVERIFIED that a `Gamepad` component is inspectable; the inspector shows entities with reflectable components and Bevy's `Gamepad` is likely reflected).
- A proper dev overlay (stick position dot + dead zone ring, F-key toggle under the `inspector` feature) is a reasonable small follow-up feature since it also helps designers tune; flag as optional.
Decision rule: default look zone = (max resting magnitude over all pads and release directions) + 0.05 margin, rounded up to the next 0.025; if it exceeds about 0.25, treat that pad as worn and advise the player setting (option C) rather than raising the engine default.

## Tests

- Unit tests on the pure function (table): (0,0)->0; below zone -> 0 for (0.1,0.1) with dz 0.2 (magnitude 0.141); exactly at zone -> 0; above zone along an axis (0.6,0) dz 0.2 -> 0.5; diagonal keeps angle ((0.6,0.6) dz 0.2: mag 0.849 -> 0.811 along 45 degrees); (1,0)->(1,0); (1,1) clamps to length 1; outer saturation (0.96,0)->1.0; negative values symmetric; NaN/inf -> 0; dz 0 passes through; dz just below 1 does not divide by zero (clamp dz to 0.99); monotonic (property loop). Add curve cases if added.
- Integration: extend `first_person_tests.rs` (`right_stick_inside_the_deadzone_does_nothing`, line 214) with a diagonal residual that the old per-axis code would leak; add an orbit pitch test (existing pattern in `camera_modes_tests.rs`) and a translator test for right-stick Turn; use the existing way tests inject axes (UNVERIFIED which helper; read `first_person_tests.rs` ~200-225 and `gamepad_binding_tests.rs`). Without a physical pad: inject `GamepadAxis` values on a spawned `Gamepad` entity as the existing tests do.
- Determinism: re-run `two_app_determinism_tests`, `sim_input_tests`, `sim_digest_tests`, `local_coop_tests`, `camera_modes_tests`, `first_person_tests`, `gamepad_binding_tests`, `ron_validation` (seat validation), plus `ron_lint`/`ron_validation` after migrating RON, and `ironhold validate` on each project.

## Projects exercising pad camera look (play-test checklist)

(grep of `assets/projects` for gamepad/look config; verify each by playing)
- `first_person_starter`: FP right-stick look (yaw+pitch, `look_speed: 2.5`, `prefabs/prefabs.ron:31`); `first_person_starter.project.ron:30` pad Start pauses.
- `entity_logic_demo`: seat with orbit camera, `look_speed: 2.0` (`prefabs.ron:33`), seat_inputs comment at `entity_logic_demo.project.ron:26`; keyboard look keys plus pad.
- `local_coop_demo`: two seats, pad per seat, orbit; checks that two pads drift independently (`local_coop_demo.project.ron`, rooms 3 and 10).
- `3rd_person_game_demo` (orbit, mouse look, action bar on D-pad in `scenes/main.scene.ron:529-545`) and `camera_modes`: pad right stick pitch/turn in orbit.
- `primitive_world`: not grepped for gamepad settings (its menu/camera are the other investigations); play it for the "camera stays behind" check.
Checks per project: hands off the pad for 30 s (camera and character must not move), then flick each stick and release (return to rest must not creep), then slow deflection from centre (should ramp smoothly after the change), then move + look at the same time.

## Suggested phasing

1. Measure Frank's pads (this week, no code, or a throwaway log).
2. Phase 1 (small feature): pure `stick_filter` fn + unit tests, used at all read sites, keep ONE scalar `gamepad_deadzone` temporarily? No: do the RON split in the same step (0.x, one user): `move_deadzone`/`look_deadzone`, migrate projects and docs, seat validation, CLI check (`cargo check -p ironhold_cli` is mandatory for schema changes).
3. Phase 2 (optional): response curve + `look_sensitivity` as RON fields, debug overlay.
4. Phase 3 (optional, larger): player-facing settings for deadzone/sensitivity.
Full code workflow applies (feature branch, review agents, tests, WASM dev build, playtest).

## Redesign candidates (separate)

- First-person look writes the player Transform from `Update` with render dt (not deterministic, frame-rate dependent); should become a fixed-tick `Turn`-style input (look as sim input) with the camera only for pitch.
- Orbit stick yaw: right stick X turns the character but not the camera yaw, so the orbit camera does not stay behind (`orbit.yaw` only changes by mouse and keys); belongs to the camera-follow investigation.
- Orbit `gamepad_deadzone` is spawn-frozen on `OrbitState` while the comment claims live resolution: resolve live like the pad lookup, or drop the field.
- Orbit stick look is not gated by sim pause (the FP path sets dt 0 when held; the orbit path uses `time.delta_secs()`, and `Time<Virtual>` pause makes it 0 in `Update` generally, so probably fine; UNVERIFIED).
- Right stick Y orbit pitch ignores the stick X component: a radial filter needs both.

## Open decisions for Frank

1. Scope of the fix: (A) engine-side scaled radial only; (B) A plus move/look split; (C) plus player settings; (D) raise the scalar only. Recommendation B. Pros of B: correct per-stick tuning, one small RON surface, no step. Cons: breaking field rename across ~25 test fixtures and docs (low cost, one user). Impact: designers get two fields; engine effort small (one pure function, 4 call sites).
2. Default look dead zone: 0.15 (current), 0.20, 0.25. Recommendation 0.22 provisional, final from measurements (decision rule above). A higher default protects worn pads but eats fine aim; scaled zone reduces that cost.
3. Response curve on look (none / power 1.5 / 2.0, engine const vs RON field). Recommendation: engine const 1.5 first, RON later if someone asks.
4. Keep `gamepad_deadzone` as a deprecated alias for one release? Recommendation no (0.x, long-term design preferred; migrate all projects).
5. Build a debug stick overlay (F-key, `inspector` feature) now or use external tools to measure. Recommendation: external tools first; overlay only if you want to tune pads repeatedly.
6. Whether to bundle the FP-look fixed-tick redesign or the orbit camera-follow work with this: recommendation no, separate items (the camera-follow one is already being investigated).
