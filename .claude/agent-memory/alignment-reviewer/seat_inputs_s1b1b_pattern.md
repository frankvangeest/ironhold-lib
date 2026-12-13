---
name: seat-inputs-s1b1b-pattern
description: S1b-1b seat_inputs review (2026-12-13) - SeatInputsDef/InputMap::resolve/seat_player wiring, FP role remap, validate coverage map and the traps found
metadata:
  type: project
---

S1b-1b moved keys/pad from prefab `inputs:` to `ProjectConfig.seat_inputs: Vec<SeatInputsDef>` (schema/player.rs). Prefab keeps `components.controls` + `components.target_range` (-> `TargetRange` component, read Option<&> in targeting.rs).

Wiring (verified): `InputMap::resolve(entry, controls, slot)` is the single resolver (runtime + CLI); `seat_player(pc, slot, SeatFill, &SeatInputs)` (runtime/scene_manager/seat_inputs.rs) is the only writer of `PlayerConfig.inputs` at all 3 sites (scene_loader reserve_scene loop, Action::Spawn, JoinPlayer; Join clears gamepad_index). `SeatInputs` inserted in both project_loader paths. Parse errors (not check codes): duplicate seat entry, `gamepad: 0` (GamepadNumber NonZeroU8). Hints: SEAT_HINTS rows for inputs/controls/gamepad_index/target_range.

Hardcoding verdict: engine default keys + FP remap (enum policy, every field overridable, `None` unbinds) are acceptable; no p2-p4 key defaults (seat_unconfigured error) is the good choice.

**Traps found (open at review):**
- validate.rs movement_key_slot_collision message lost `\` continuation again (26+ space run) - recurring; grep new multi-line format! strings.
- action_executor JoinPlayer comment still says the join prefab's gamepad_index seed resolves (stale after Join clear).
- target_range default 30 in 3 places (catalog.rs fn, capabilities/player.rs DEFAULT_TARGET_RANGE, validate.rs literal).
- seat_input_errors pools project-wide Spawns into every scene -> hard errors repeat per scene (same trap as [[seat-identity-s1b1a-pattern]]); latent, no shipped project has a seat p2+ Spawn.
- mouse_button_shared_binding strafe warning now repeated once per scene player (condition no longer depends on loop var).
- strafe_mouse_button invalid name checked nowhere (runtime or CLI); gamepad_deadzone / target_range ranges unchecked.

**How to apply:** S1b-1c (`seats:` / starts_empty) must call seat_player (SeatFill::Join for starts_empty) and re-check the Spawn pooling; see [[validate-cross-file-blind-spots]].
