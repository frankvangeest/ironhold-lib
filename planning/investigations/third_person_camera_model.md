# Third-person camera and control model

_Investigation note (read-only research by a Claude agent, 2026-12-16; found at `86f9b18`). Written after the S1b-1b play-test (Frank: menu not navigable with a pad, camera-stick drift, camera should stay behind the character in `primitive_world`). Claims marked unverified in the text were not checked. Frank accepted the recommendations on 2026-12-17; the accepted decisions are listed here and the work is split into the backlog items named below. Each item needs its own plan and `/plan-review` before code._

**Decisions (Frank, 2026-12-17):**
- Accepted: `camera:` gets `recenter: (when: Never|Moving|Always, delay, speed)`, off unless authored, `primitive_world` writes it; `strafe_mouse_button` default Right; a camera reset input (R3 on a pad); gamepad camera-relative movement after P3a-2 (recentre is the interim step); lock-on stays its own item (`planning/features/lock_on_camera_mode.md`).
- **Frank's default-key decision (2026-12-17): A/D strafe and Q/E rotate is the default for ThirdPerson AND FirstPerson** (today the engine default is A/D turn for ThirdPerson). This changes the engine default roles, the `ControlScheme` remap shipped in S1b-1b (D6: FirstPerson left/right become strafe) and `local_coop_demo`/`3rd_person_game_demo`/`first_person_starter` keys; the plan must say what happens to the remap (the two schemes would share the same default roles) and how the p2-p4 seat entries (arrows = turn) are migrated.
- Backlog items: `Third-person camera: default keys, recenter, reset` (small), `Gamepad camera-relative movement` (after P3a-2), lock-on (existing).

---

Read-only investigation, 2026-12-16, `integration` @ 86f9b18. Code claims were verified by reading the cited lines; nothing was compiled or run. Web claims are marked verified / partly verified / from memory.

## Summary

- Ironhold's third-person model today is "tank controls + free orbit camera, never recentred". Movement is relative to the CHARACTER's facing, the camera yaw is an independent number that only changes on input, and nothing ever pulls it back behind the character.
- That is why `primitive_world` loses the camera: A/D (and the gamepad right stick X) turn the character, but the camera yaw stays put. The project authors no `camera:`, no `controls:` and no `seat_inputs:`, so every default applies.
- Mouse right-drag already behaves like WoW "steer": it orbits the camera AND rotates the character by the same angle, so the camera stays behind. Left-drag orbits only. This part is already close to WoW.
- WoW facts, corrected against your recollection: WoW's default is A/D = TURN, Q/E = STRAFE (you had them the other way round; that is also what Ironhold does for A/D). While right mouse is held A/D strafe instead. The camera does NOT snap back on release; recentring is governed by the "Camera Following Style" setting. Both mouse buttons together run forward.
- Recommended first step (S): an opt-in `recenter` block on `camera:` (Orbit), presentation-only, plus a `camera:` block on `player_capsule` in `primitive_world`. Later: camera reset input, seat/mouse tweaks (RON only), a gamepad camera-relative model (needs the planned P3a-2 "look in the tick"), lock-on (plan already exists).
- Determinism: orbit camera is presentation today, with two known exceptions already logged in the replay plan (RMB character rotation and FirstPerson yaw are written in `Update` with frame-rate scaling). Recentre toward the character's facing is presentation-only and safe. A camera-relative movement mode makes camera yaw an input to the simulation, so it must wait for P3a-2 and live in the tick.

## Current state (file:line)

All paths under `crates/ironhold_core/src/`.

**Camera state.** `ActiveCameraMode::Orbit(OrbitState)` (`capabilities/camera.rs:140-147`, `OrbitState` at `:151-185`) holds `yaw`, `pitch`, `radius`, `min/max_pitch`, `look_at_offset`, `orbit_lmb/rmb` (which mouse buttons orbit), `character_rotate_lmb/rmb`, the four keyboard look keys, `look_speed`, `gamepad_deadzone`. Spawned from `CameraConfig` (`schema/player.rs:125-165`); the `offset` field only seeds the placeholder transform, the pose is recomputed from yaw/pitch/radius every frame.

**Per-frame update** is `camera_orbit_system` in `Update` (`camera.rs:187-295`, registered in the camera chain `lib.rs:523-547`, `camera_blend_system` last):
- Pose: `rot = Y(yaw) * X(-pitch)`; camera = target + `rot * Z * radius`; `look_at(target + look_at_offset)` (`camera.rs:286-293`). Yaw 0 puts the camera on the +Z side of the target. Bevy's forward is -Z (`player.rs:814` uses `transform.forward()`), so a character with identity rotation faces away from a yaw-0 camera: the camera starts "behind".
- Mouse: `orbit_active = (orbit_lmb && LMB) || (orbit_rmb && RMB)` (`:218-220`); while active, `yaw -= dx * orbit_speed * dt`, `pitch -= dy * orbit_speed * dt`, pitch clamped (`:227-231`). Orbit is hold-to-look; there is no always-look mode. Default `orbit_button: "Either"` (`schema/player.rs:315`). Wheel zooms the radius (`:222-225`).
- Character rotate: if `character_rotate_rmb && RMB`, the character `Transform` is rotated by `-dx * orbit_speed * dt` (`:278-284`), the same angle and sign as the yaw change, so the camera-behind relationship is preserved during an RMB drag. Default `character_rotate_button: Some("Right")` (`schema/player.rs:316`). NOTE: this writes the player `Transform` from `Update` (replay gap, see Determinism).
- Keyboard look: `look_left/right/up/down` at `look_speed` rad/s, independent of the mouse gate (`:239-251`); default unbound (`schema/player.rs` InputMap docs).
- Gamepad: only right-stick-Y, which changes PITCH (`:267-276`, `look_speed`, same `gamepad_deadzone`). The right stick does not orbit yaw.
- No auto-recentre anywhere in `Orbit`. `Follow` mode lerps position to a world-space offset and does not rotate with the target either (`camera.rs:532-562`). `FirstPerson` rotates the character directly (`:614-700`).

**Character movement and facing** (`capabilities/player.rs:810-867`, fixed tick):
- `InputAction::Move(dir)` is applied in the CHARACTER's frame: `forward = transform.forward()`, `right = transform.right()` (`:813-818`). The camera is never consulted. So movement is tank-style relative to facing, not camera-relative.
- `InputAction::Turn(v)` accumulates `rotation`; applied as `angle = rotation * rot_speed * dt` (`:843-846`); `rot_speed` defaults to 3.0 rad/s (`runtime/scene_manager/entity_spawner.rs:1107`).
- Character facing is never derived from camera yaw, except FirstPerson (yaw rotates the body) and the RMB case above.

**Input translation** (`runtime/input.rs:322-466`, fixed tick):
- `strafe_mouse_button` (default `Some("Left")`, `schema/player.rs:744`; FirstPerson `None`): while held, `left`/`right` keys produce `Move.x` (strafe); otherwise they produce `Turn` (`input.rs:355-359`, `377-392`). `strafe_left/right` keys are additive, unbound by default (`:369-375`).
- Gamepad (`:397-411`): left stick -> `Move` (x strafe, y forward, character-relative); right stick X -> `Turn` (`turn -= rx`), skipped if a FirstPerson camera owns the stick. Deadzone: a square per-axis cut at `gamepad_deadzone` (default 0.15, `schema/player.rs:750`), with NO rescaling after the cut, so a stick just past 0.15 outputs 0.15 instead of 0.0 (a step), and the same single value is used for move, turn and camera pitch.
- `run_mode`: `Toggle` (default) flips `is_running` on each press, `Hold` runs while held; FirstPerson defaults to `Hold` (`schema/player.rs:681-693`, `player.rs:822-828`, `input.rs:441-464`). Only affects speed, not camera.

**Control scheme / seat model.** `ControlScheme::{ThirdPerson (default), FirstPerson}` (`schema/player.rs:320-331`) only changes the defaults `InputMap::resolve` fills in (`:627-720`): role remap (ThirdPerson `left/right` = turn; FirstPerson = strafe), `strafe_mouse_button`, `run_mode`. It does not select camera behaviour; the camera comes from `camera:` / `camera_mode:` (`CameraModeDef`, `schema/camera.rs`) and `SetCameraMode`. Seats supply `seat_inputs:` in the project file (S1b-1b). `docs/20_data_formats.md:2385-2400` and `:2637-2649` document the fields.

**Split-screen.** Each split player gets its own Orbit camera from its own `camera:` block; because one mouse would drive all of them, split prefabs must set `orbit_button: "None"`, `zoom_speed: 0.0`, `character_rotate_button: None` (`capabilities/CLAUDE.md`, "Split-screen camera prefabs"; `docs/20:2647-2649`). `Party` has no single owner and no keyboard look.

**`primitive_world` today.** Prefab `player_capsule` (`assets/projects/primitive_world/prefabs/prefabs.ron:11-34`) has `movement: (walk_speed 5.5, run_speed 10.0, jump, double_jump)` and no `camera:`/`camera_mode:`/`controls:`; the project file has no `seat_inputs:` (grep, 37-line project file). The scene header comment confirms it inherits `default_camera_config()` (`scenes/main.scene.ron:8-10`). That default is `offset (0,5,10)`, `look_at_offset (0,2,0)`, `orbit_speed 0.5`, `radius 2..20`, `pitch 0.1..0.9`, `orbit_button "Either"`, `character_rotate_button Some("Right")`, `initial_pitch 0.5`, `initial_yaw 0` (`entity_spawner.rs:1701-1719`). The player spawns at (0,0.5,8) with identity rotation (`main.scene.ron:95-99`).

## Why primitive_world does not follow

1. Camera yaw changes only through `orbit_active` mouse drags, keyboard look keys (unbound) and nothing else (`camera.rs:227-231`, `239-251`). Nothing reads the character's yaw to pull it back.
2. The character turns on A/D (and right stick X) through `Turn` at 3 rad/s (`input.rs:386-391`, `410`; `player.rs:843-846`). Press A: the character rotates, the camera stays at yaw 0, so after a quarter turn the camera is beside the character and after a half turn in front of it. W then walks along the character's facing, i.e. toward or across the view.
3. LMB is both the orbit button ("Either") and the strafe button (default `Left`), so a left-drag to look around also switches A/D to strafe. Only RMB-drag (orbit + steer) keeps the camera behind.
4. On a gamepad the right stick X turns the character but not the camera, so the camera falls behind the facing even faster; the right stick Y only tilts the camera.

(Verified by reading; not reproduced in the browser.)

## How other games do it (sources)

Confidence: the WoW input facts below are partly verified (search results) and partly from memory; I could not fetch warcraft.wiki.gg or Blizzard's support page (404/403/login redirect). Treat every row as "to confirm in play" before copying numbers.

**WoW (mouse + keyboard).**
- Default keys (from memory, matches the common community description): W/S forward/back, A/D TURN, Q/E STRAFE. Holding the right mouse button (mouselook/steer) makes A/D strafe and turns the character with the mouse; the character faces where the camera looks. Left button held + drag orbits the camera without changing facing. Both buttons held = run forward (the search results corroborate "both mouse buttons: camera faces the mouse direction"). Your recollection of "A/D strafe, Q/E rotate" is the inverse of the default.
- Camera Following Style (Interface > Camera; verified from search results, Blizzard support article quoted second-hand): "Always adjust camera" keeps the camera behind the character; "Never adjust camera" keeps it where you put it; the middle option ("Smart" in my memory; UI label uncertain) adjusts only in some movement cases (a config guide says by default it adjusts only when moving both horizontally and vertically). "Auto Follow Speed" sets how fast it moves in Always/Smart. So the camera does NOT simply snap back on release; it eases back, speed-configurable, depending on style.
- Zoom collision: camera pulls in on geometry; "water collision" option exists (verified list of Interface > Camera options).
- Sources: https://eu.support.blizzard.com/en/article/15015 and https://support.blizzard.com/en/article/000362342 (via search summary), https://seekingaura.github.io/docs/gaming_notes/wow_retail/config, https://us.forums.blizzard.com/en/wow/t/camera-following-style-problembug/442862, https://www.curseforge.com/wow/addons/mouselook-forever (mouselook toggle/always modes exist as add-ons).

**WoW gamepad ("controller mode", 9.0.1+).** Native gamepad support: left stick moves, right stick moves the camera; a forum report says `/console GamePadTurnWithCamera 2` makes the character turn to match the camera ("always"), implying modes for whether the character follows the camera (user report, not official). WoW: Forever's controller guide lists a "Center Camera" shortcut (LB+RB+L3 by default) (partly verified from a search snippet). Sources: https://us.forums.blizzard.com/en/wow/t/gamepad-locks-camera-facing/1538136, https://www.warcrafttavern.com/forever/guides/controller/, https://worldofwarcraft.blizzard.com/en-us/news/23876525/ . Dragonflight-era complaints that "camera does not recentre even though the setting is on" are in https://us.forums.blizzard.com/en/wow/t/camera-centering-bug/1487440 .

**Guild Wars 2.** Verified (GW2 wiki via search): default camera = hold RMB to rotate camera and steer the character; "use either mouse button to change direction" option; "Action Camera" mode (toggle) moves look to free mouse movement, LMB no longer orbits, RMB locks the target under the reticle; mouse buttons cannot be remapped otherwise. Sources: https://wiki.guildwars2.com/wiki/Camera, https://guildwars2.com/en/news/introducing-the-action-camera . Details (auto-follow, collision) not verified.

**FFXIV.** Verified (Square Enix forum summaries): two schemes. "Standard": the character turns to face the camera's direction when moving (Standard-type camera auto-adjustment option: "only when moving" / "never"). "Legacy": character independent of the camera; the camera keeps re-tracking behind the character on keyboard, which players complain about (motion sickness) and ask to disable. Auto-face-target option turns the character toward the target. Sources: https://forum.square-enix.com/ffxiv/threads/439348-Disable-Legacy-Camera-auto-adjust-Please, https://forum.square-enix.com/ffxiv/threads/438458-Request-Disable-Camera-Auto-Tracking-on-Legacy-Movement-%28For-Controller%29 . Recentre speeds/delays not verified.

**Elden Ring / Dark Souls.** From memory (search did not confirm): right stick orbits the camera freely, left stick moves relative to the CAMERA and the character turns toward the move direction; right-stick click = lock-on toggle and, with no target, recentre behind the player; lock-on makes the camera frame the target and movement becomes strafe-around; no automatic recentre while the right stick is neutral (the camera does drift behind slowly while sprinting/walking in some titles; unverified). A forum post cited by search says vertical centring differs between controller and mouse (https://nexusmods.com/eldenring/mods/5981?tab=posts).

**Zelda BotW.** Verified partly: ZL taps recentre the camera behind Link; holding ZL enters focus/targeting (L-targeting lineage from Ocarina of Time); https://www.tvtropes.org/pmwiki/pmwiki.php/Main/CameraCentering . Movement is camera-relative, Link turns toward the stick direction. Auto-recentre: the camera follows in some cases; numbers not verified.

**God of War (2018).** Verified: over-the-shoulder camera with a "Recenter Camera on Attack" setting (turns behind Kratos when hitting enemies to the sides) (https://game8.co/games/God-of-War-2018/archives/316513). Right stick moves the camera, L3/R3 related shortcuts from memory only. Older GoW fixed camera, not relevant.

**Genshin Impact.** From memory only (no source fetched): left stick camera-relative movement, right stick/mouse orbits, camera recentres behind the character when the character moves toward/away in some situations and via a Reset Camera button (middle mouse / R3-style); lock-on-less. Treat as unverified.

### Distilled models

1. **Tank / mouse-steer (WoW, GW2 default, FFXIV Legacy).** Movement relative to the character. Mouse button hold = look; one button orbits only (facing unchanged), the other steers (character turns with the camera, camera stays behind). A/D turn when no button is held, strafe while steering. Camera recentres by a style setting (Never / when moving / always) with a delay-free ease at a configurable speed. Best fit: mouse + keyboard (needs a cursor and buttons). Fits Ironhold's current movement path closely.
2. **Camera-relative free orbit with recentre (Standard FFXIV on pad, Genshin, BotW, Elden Ring, WoW controller).** Left stick direction is interpreted in camera space and the character turns toward the move direction at a turn rate; right stick/mouse orbits the camera freely; the camera optionally recentres behind the movement direction after a delay or when moving, and a reset button recentres at once. Best fit: gamepad (no buttons to spare for steering; two analog sticks already map to move/look). Also what most action games do with a mouse (mouse always looks, cursor captured), e.g. GW2 Action Camera.
3. **Lock-on / target camera (Souls, Zelda Z-target, GoW aim, WoW soft target on pad).** While a target is held the camera frames player+target, movement becomes strafe/circle-strafe, the right stick may cycle targets; lock release recentres. Orthogonal overlay on model 1 or 2; Ironhold already has a plan (`planning/features/lock_on_camera_mode.md`).

Keyboard+mouse prefers model 1 (optionally 2 as "action camera"); gamepad prefers model 2 plus lock-on. Recentre rule of thumb across games: recentre only while the player moves forward (or on button), pause while the look input is active, restart after a short idle delay; instant on reset.

## Proposed Ironhold design and RON surface

Principles: small surface, one concept per field, per-camera (prefab) tuning like the existing `camera:` block, per-seat bindings in `seat_inputs:`, defaults chosen per input device where the engine can tell (a bound `gamepad` vs mouse).

**1. `camera:` (Orbit) gains `recenter`** (new, `#[serde(default)]`, default off):
```ron
camera: (
  ...,
  recenter: (when: Moving, delay_secs: 1.5, speed: 3.0),  // when: Never | Moving | Always
)
```
- `when: Never` (today's behaviour, default), `Moving` (character velocity non-zero, WoW "adjust when moving"), `Always` (also while idle).
- `delay_secs`: time since the last camera look input (mouse orbit, look keys, right stick) before recentre starts; `speed`: exponential rate (1/s), like `follow_camera_system`'s `1 - exp(-rate*dt)`.
- Target yaw = the character's yaw; the camera takes the shortest angular path. Suppressed while `orbit_active` or a look input is non-zero. Pitch optionally eases toward `initial_pitch` (second field `pitch: bool`, not in the first step).
- Presentation only in the character-relative model (Orbit reads the character Transform, writes only the camera). Not applied to `Party` (no single owner), `Fixed`, `Flycam`, `FirstPerson`.

**2. Mouse look policy.** Add `look: HoldToLook | Always` to `camera:` (default `HoldToLook` = today's `orbit_button` semantics; `Always` = cursor-captured action camera, mouse always looks, uses `cursor_capture_system`/`CursorLockState` as FirstPerson does). Keep `orbit_button` and `character_rotate_button` (they already are the WoW "orbit-only" and "steer" buttons). WoW's both-buttons-run-forward would be `both_buttons_forward: bool` on `seat_inputs` (move, not camera), later and optional.

**3. Seat inputs (RON only, exists today).** WoW-like keys need no engine work: `(seat: "p1", strafe_left: "KeyQ", strafe_right: "KeyE", strafe_mouse_button: "Right")` gives A/D turn, Q/E strafe, A/D strafe while RMB is held (verified fields: `schema/player.rs:368-393`, `input.rs:355-392`). Because RMB is also the camera steer button this matches WoW exactly. Proposal: make this the ThirdPerson scheme default for `strafe_mouse_button` (change `"Left"` -> `"Right"`) so LMB orbit no longer flips A/D to strafe. Breaking for `3rd_person_game_demo` only if it relies on LMB strafe (that prefab uses `orbit_button: "Right"` and left click selects; check on migration).

**4. `camera_reset`.** New `seat_inputs` fields `camera_reset: "Home"`-style key and `gamepad_camera_reset` button (default: R3 / `RightThumb`; WoW uses LB+RB+L3, BotW uses ZL). Effect: yaw eases (or snaps, `reset_secs`) to the character's yaw and pitch to `initial_pitch`. Implemented as a presentation latch in the capture layer (edge via `SimInput`/capture, never `just_pressed` in the tick) while camera yaw is presentation; moves into the tick with Phase 4.

**5. `move_space: Character | Camera` (camera-relative model, gamepad default later).** On the player `movement:` (or on `seat_inputs`, see decision). `Camera`: the stick vector is rotated by the owning slot's look yaw, and the character turns toward the resulting direction at `rot_speed`; right stick X orbits the camera instead of `Turn`. Defaults: gamepad bound -> `Camera`, keyboard-only -> `Character` unless the seat writes it. Requires P3a-2 (per-slot look level in the tick); see Determinism.

**6. Lock-on.** Exists as a plan: `CameraModeDef::LockOn` over Orbit, camera-only first (`lock_on_camera_mode.md`, backlog "Lock-on target camera mode"; movement coupling logged separately "Lock-on movement coupling"). It shares the recentre machinery: lock-on is a `desired_yaw` provider (player->target line) instead of the character yaw. Implement recentre as `desired_yaw(mode)` so lock-on plugs in without a second smoothing path.

**Defaults per device (proposal).**
| | mouse+keyboard | gamepad |
|---|---|---|
| model | tank/steer (RMB steer, LMB orbit, A/D turn, Q/E strafe, RMB-held A/D strafe) | camera-relative (step 4), right stick orbits |
| recenter | `Moving`, delay ~1.5 s, speed ~3 (tuning starting points, not measured) | `Moving`, delay ~1.0 s, speed ~2.5; stick neutral for the delay |
| reset | key (e.g. `Home`), also LMB+RMB-style no | R3 |
| look | HoldToLook (default) / Always opt-in | always (stick) |

**Seat model fit.** `controls: ThirdPerson` stays the scheme name; `recenter`, `look` stay in `camera:` (the prefab, as now). Bindings (`camera_reset`, `strafe_mouse_button`, `move_space` per device) live in `seat_inputs:` and the scheme defaults, resolved by `InputMap::resolve`; `InputMap.sources` gets entries so `ironhold inspect` shows where each default came from. The role remap (ThirdPerson `left/right` = turn) is unchanged: with `Camera` move space `left/right` strafe-turn semantics need a decision (decision 6).

**Split-screen / `screen_layout`.** Recentre and reset are per camera and per owning player, so they work in `Split` unchanged. The shared-mouse problem remains: split prefabs keep `orbit_button: "None"`, `character_rotate_button: None`; recentre then only affects gamepad/keyboard-look seats, which is desired. Pad seats in a split scene get per-pad right-stick look already via `BoundGamepad` (`camera.rs:267-269`). `Shared`/merged `Party` camera: no recentre, no reset (no owner); validate should warn if `recenter` is authored in a `Shared` scene's first player only (it would be ignored).

**FirstPerson.** Not applicable (camera locked to the head); `recenter`/`move_space` ignored, `validate` could warn. `SetCameraMode` switching from FirstPerson to Orbit should start the Orbit yaw from the character yaw so it begins behind the player (today the Orbit state is rebuilt by `apply_camera_mode` from the preset; check that it initialises yaw from the character, unverified).

**Targeting / `target_next`.** Recentre and lock-on both read `PlayerTarget`; keep the rule "any system that touches `PlayerTarget` is ordered against the targeting chain" (`capabilities/CLAUDE.md`). `target_next` is unchanged. Click-select on LMB conflicts with LMB orbit only through `orbit_button: "Either"`; the existing guidance (`orbit_button: "Right"` for combat games) stays.

**`SetCameraMode`.** `recenter` is part of the Orbit `CameraConfig`/preset, so a preset switch changes it; the blend (`camera_blend_system`) already blends the rendered pose, so a switch is smooth; no new action needed. Optional: `Action::ResetCamera(seat)` for RON-triggered recentre (cutscene end) - not in step 1.

## Determinism

**Today.**
- The orbit camera's yaw/pitch/radius are presentation (`Update`, render cadence; `crates/ironhold_core/src/CLAUDE.md` "Physics & movement must use FixedUpdate": camera follow/blend stays in `Update`). The sim digest hashes logic and physics lanes (character transform, velocity); camera is not in it (`runtime/CLAUDE.md`, "The sim digest").
- Exception 1: `camera_orbit_system` writes the player `Transform` from `Update` on RMB drag, scaled by `delta_secs` (`camera.rs:278-284`). Exception 2: FirstPerson yaw rotates the player in `Update` (`camera.rs:684-688`). Both are listed as replay gap 1 ("Look is frame-rate dependent in `Update`") in `planning/features/beta_0_5_deterministic_replay.md:30`.
- The plan to fix it is P3a-2 (`beta_0_5_deterministic_replay.md:49`, "Look and yaw (P3a-2, Decision R3-1)", lines ~98-99): per-slot look level in capture as fixed-point integers, turned into an angle once per tick; `orbit_speed` becomes `orbit_sensitivity` (radians per pixel, ~0.007); orbit camera yaw derived from the same accumulator; camera pitch stays presentation. The guard test (P3a-1) forbids `FixedUpdate` systems from reading `ButtonInput`, `Gamepad`, mouse motion, `Window` or `Camera`. Look is a capture-decided per-slot level keyed by `PlayerSlot`.
- That plan renames `orbit_speed`; any new camera field must be added consistently with it, and `CameraConfig`/`PartyCameraDef` share the migration.

**What belongs where for this feature.**
| Piece | Sim or presentation | Why |
|---|---|---|
| Character-relative `Move`/`Turn` (today) | sim (tick) | unchanged |
| Recentre toward character yaw, character-relative model | presentation (`Update`, reads character `Transform`, writes camera only) | no feedback into the sim; replays can ignore it ("What a replay does not capture: camera" in the P4b docs outline) |
| Camera reset in the character-relative model | presentation (latched input edge from capture) | same |
| Camera-relative `Move` | the yaw it reads must be sim state: per-slot look yaw accumulated in capture, applied in the tick (P3a-2). The render camera `Transform` must never be read by the tick | otherwise native and replay diverge with frame timing |
| Recentre when `move_space: Camera` | must move into the tick too (it changes the yaw that decides movement): the slot's yaw state eases toward the character's facing/velocity direction by tick time | otherwise a feedback loop between presentation and sim |
| Character auto-facing toward the move direction | sim (tick), uses `det_math` (`libm`) for trig as in `player.rs:837-846` | determinism lint |
| Lock-on target selection | sim (`PlayerTarget`); camera framing presentation | lock-on plan Decision 4 |

**Must not break.** The pinned sim-digest golden hash in `tests/sim_digest_tests.rs` (bump `DIGEST_FORMAT_VERSION` + golden together only if per-slot yaw becomes a hashed row; presentation-only recentre changes nothing); `two_app_determinism_tests`; `schedule_order_tests` (a new system touching `InputActionMessage` joins a `GameplaySet`; a new capture system joins `CaptureSet`); `determinism_lint` (no `HashMap` iteration); replay `SimCommand` design (look level per slot, quantised, bits stored). Fit in the Beta 0.5 plan: step 1 and 2 (presentation) are independent of P3; they can ship now. Camera-relative movement and tick-side recentre must be sequenced AFTER P3a-1 and P3a-2 (listed at `beta_0_5_deterministic_replay.md:48-49`); otherwise they would create a second look path to rework.

## Phasing

Each step needs its own plan and plan-review per the repo workflow; test files named below are proposals.

**Step 1 (S): `camera.recenter` + `primitive_world` stays behind.**
- RON: `camera: (..., recenter: (when: Moving, delay_secs: 1.5, speed: 3.0))`; add it to `player_capsule` in `primitive_world`. Because `CameraConfig`'s first six fields have no serde default, the prefab must copy `offset (0,5,10)`, `look_at_offset (0,2,0)`, `zoom_speed 10`, `orbit_speed 0.5`, `min_radius 2`, `max_radius 20` (`entity_spawner.rs:1701-1719`): keep `reference_distance` consistent with that range as the scene comment requires.
- Engine: `RecenterDef` in `schema/player.rs` (serde default = Never), `OrbitState` fields (idle timer, params), a pure `recenter_step(yaw, target_yaw, dt, params) -> yaw` with shortest-arc wrap, called in `camera_orbit_system` after input, reset the idle timer on mouse orbit/look key/stick; "moving" read from the character `LocomotionState`/velocity (presentation read: use `fresh_global_transform` for transforms per `../CLAUDE.md`). `validate`: range checks (speed >= 0, delay >= 0), warn when authored on `Party`/FirstPerson. Docs: `docs/20` camera table, `crates/.../capabilities/CLAUDE.md`.
- Tests: unit tests for `recenter_step` (wrap at +-pi, no overshoot, dt independence); integration in `camera_modes_tests.rs` (character turned 90 degrees, no input, yaw converges after delay; mouse orbit suppresses it; `Never` identical to today); CLI `validate` fixture; `ron_lint`/`ron_validation`; schema change gate `cargo check -p ironhold_cli` and the `query` check.
- Play-test: `primitive_world` (turn with A/D and see the camera swing back after ~1.5 s while moving; right-drag still steers; wheel zoom unaffected). Regression: `3rd_person_game_demo` (`recenter` absent: unchanged), `local_coop_demo` split rooms (unchanged).
- Side fix in the same plan or its own S item: gamepad deadzone (see Redesign candidates).

**Step 2 (S, RON + small engine): WoW keys and reset.** `strafe_mouse_button` default `Right` (decision 5), `camera_reset` + `gamepad_camera_reset` in `seat_inputs` (`SeatInputsDef` + `InputMap` + `validate` + docs); `primitive_world` gets a `seat_inputs:` in its project file (`Q/E` strafe, reset key). Tests: `gamepad_binding_tests.rs`-style resolve tests, a camera test for reset. Play-test: `primitive_world`; `camera_modes` for `SetCameraMode` still correct.

**Step 3 (M): mouse `look: Always` (action camera) and `both_buttons_forward`.** Reuse `cursor_capture_system`. Play-test: `primitive_world` and `first_person_starter` (cursor capture behaviour reference).

**Step 4 (L, after P3a-1/P3a-2): gamepad camera-relative movement.** `move_space`, right stick orbits yaw, character turns toward move direction in the tick, recentre in the tick for this model, per-slot yaw digest row (bump format + golden). Play-test: `primitive_world` with a gamepad; `local_coop_demo` room with a pad seat; replay checks via the harness added by P4a.

**Step 5 (L): lock-on camera**, per the existing plan (`planning/features/lock_on_camera_mode.md`, blocking review items already listed: retarget jump, geometry, click-vs-drag, pad release). Play-test project must exercise `targetable` entities: `3rd_person_game_demo` (verified: `orbit_button: "Right"` plus targeting) rather than `primitive_world`.

## Redesign candidates (separate from step 1)

1. **`CameraConfig` required fields.** `offset, look_at_offset, zoom_speed, orbit_speed, min_radius, max_radius` have no serde default, so tuning one field (recenter) forces copying six. Give the whole struct a `Default` (= `default_camera_config()`) with `#[serde(default)]` so `camera: (recenter: ...)` works. Small, helps every designer.
2. **Gamepad dead zone.** Make it radial and rescaled (`(|v| - dz) / (1 - dz)`), and split `gamepad_deadzone` into move and look (`gamepad_look_deadzone`, larger default ~0.2-0.25), or add a stick response curve. Today a square 0.15 cut with a step (`input.rs:400-410`) plus a shared value is the likely source of right-stick (camera) drift; unverified whether Bevy's own `GamepadSettings` livezone also applies (not read). A stick drifting at 0.2 produces continuous `Turn` at 0.2*3 rad/s.
3. **Camera tuning off the player prefab** (already logged: S1 follow-up (3), `planning/backlog.md:129`). Scene or seat-level camera presets (`camera_modes:` registry exists) would stop prefab duplication per input device.
4. **Camera + control "profile" per device.** A named `control_style: Tank | Action | ...` bundling `strafe_mouse_button`, `move_space`, `look`, `recenter`, reset bindings, selected per seat, so a designer picks one word instead of 8 fields (the FirstPerson scheme is the precedent: `ControlScheme`). Larger design, fits S1b seat model.
5. **Unify the character-rotation path.** Move RMB steer into the tick as a per-slot look level (it is P3a-2 anyway) and delete the `Update` write at `camera.rs:278-284`.
6. **Auto-follow for `Follow` mode** (`offset_space: Target`, in the lock-on plan v1).

## Open decisions for Frank

1. **Recentre default for existing projects.** (a) Off unless authored (`Never`). Pros: no behaviour change, no baseline churn, safe. Cons: every demo must opt in; `3rd_person_game_demo` stays as is. (b) `Moving` by default everywhere. Pros: "camera stays behind" out of the box, matches WoW's feel. Cons: changes every project, may fight `orbit_button`/click-select feel, baselines. Impact: designers get the best default with (b) but with higher risk. Recommendation: (a) now, authored in `primitive_world`; revisit the default in a later scheme-default pass (decision 4).
2. **Where recentre lives.** (a) Field of `camera:` (Orbit). Pros: tiny, matches `look_speed` precedent, per camera so split-screen works. Cons: one more field in a block that is already large and prefab-duplicated. (b) New scene-level `camera_defaults`. Pros: one place per scene. Cons: more architecture. Recommendation: (a), and fix the camera-off-prefab redesign (candidate 3) separately.
3. **Recentre semantics.** Options: `Never | Moving | Always` (proposed) vs WoW-style `Smart` (adjusts only when moving mostly forward). Pros of the three-value form: easy to document and test; cons: `Smart` nuance lost. Recommendation: the three values plus `delay_secs`/`speed`; add `Smart` only if play-test asks.
4. **Gamepad model.** (a) Keep tank controls on the pad and add recentre only. Pros: no sim change, ships now. Cons: poor pad feel (right stick still turns the body, tank steering on a stick is what makes your pad play feel off). (b) Camera-relative movement with auto-facing for pads (model 2). Pros: matches nearly every pad action game; right stick becomes a real camera. Cons: sim change, must follow P3a-2, per-slot yaw in digest, role-remap rework. Impact: highest feel gain for gamepad; engineering L; determinism risk if built before P3a-2. Recommendation: (b), sequenced after P3a-2, with (a)+recentre as the interim step 1.
5. **WoW-like keyboard defaults.** Flip `strafe_mouse_button` default from `Left` to `Right`, and/or add `Q/E` strafe defaults. Pros: matches WoW and removes the LMB orbit vs strafe clash (point 3 of "Why"). Cons: changes every ThirdPerson project that relies on LMB strafe (grep before deciding; the docs show it only as a co-op warning), default `Q/E` strafe changes keys that some projects may bind otherwise (`validate --strict` already checks `duplicate_input_key`). Recommendation: flip `strafe_mouse_button` to `Right` in the scheme default (0.x, one user) after checking each project; leave Q/E unbound by default and set them in `primitive_world`'s `seat_inputs`.
6. **Role remap under camera-relative move.** With `move_space: Camera`, what do `left/right` keys mean? Options: strafe (like FirstPerson), or orbit the camera. Recommendation: strafe, treated exactly like the FirstPerson role remap; decide at step 4.
7. **Reset input defaults.** Key (`Home`? middle mouse? both) and pad button (R3 vs WoW's LB+RB+L3 chord vs L-trigger tap like BotW). R3 is free today (lock-on may later want it, as Souls does). Recommendation: R3 for reset, lock-on on a trigger; revisit when lock-on lands.
8. **Dead-zone work.** Fold into step 1 (small, fixes the drift Frank reported) or its own S item. Recommendation: its own item shipped first or alongside step 1, since it is independent and its test is pure math (radial + rescale), and the drift is a current annoyance.
9. **Presentation vs tick for reset/recentre now.** Build presentation-only now and move to the tick in step 4 (recommended; no rework of the formula, only its host), versus waiting for P3a-2. Pros of now: primitive_world fixed immediately. Cons: one more thing to migrate in P3a-2 (small).

## Not verified

- WoW default keys and Camera Following Style labels ("Smart" as the middle option name), exact Auto Follow Speed numbers; I could not fetch the Blizzard support page or warcraft.wiki.gg.
- Genshin, Elden Ring, BotW recentre delay/speed numbers; GW2 auto-follow details; FFXIV timings.
- Whether Bevy's `GamepadSettings` livezone adds to the 0.15 cut (drift analysis).
- `apply_camera_mode` yaw initialisation after a `SetCameraMode` switch (not read).
- Behaviour in the browser: nothing was run.
