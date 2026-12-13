---
name: seat-inputs-s1b1b-facts
description: S1b-1b plan-review facts (2026-12-13, d6f02a2) - seat_inputs vs FirstPerson scheme keys are absolute not role-relative, gamepad 0 underflow, slot writes are exactly 3, runtime gamepad warns/duplicate check, local_coop target_next Tab->KeyT change
metadata:
  type: project
---

Verified at `d6f02a2` (2026-12-13) reviewing `planning/features/player_seat_s1b1b.md`:

- `pc.slot =` is written at exactly 3 src sites (scene_loader ~884 inside the reserve block, executor Spawn ~345, JoinPlayer ~1713);
  terrain-deferred configs are built after the reserve block, so a post-pass there covers them. No other `PlayerConfig {` literal in src.
- **`scheme_key` (schema/player.rs) gives ABSOLUTE keys** (FirstPerson strafe_left = KeyA, left = unbound), not a role remap. Once keys move
  to a project-wide seat entry, a FirstPerson prefab at p2 gets ArrowLeft as a TURN key and KeyA as strafe (collides with p1). One seat entry
  cannot serve both a FirstPerson and a ThirdPerson prefab. My recommendation: FirstPerson remaps the seat's left/right to strafe in `resolve`.
- `InputMap::default()` today = no pad (`gamepad_index: None`); a `resolve(None, ThirdPerson, 0)` with the seat-number default gives pad 0,
  so Default and the runtime p1 path diverge unless the plan pins which one Default is. CLI uses `InputMap::default()` at validate ~4492/4590.
- `gamepad: 0` reaching runtime: `u8 - 1` panics in debug. Runtime validate is advisory ([[runtime-validate-is-advisory]]), so use checked_sub.
- Runtime mirrors not in the plan: `warn_gamepad_key_without_gamepad_index` / `warn_duplicate_gamepad_index` (scene_loader ~1794/1829, texts
  name prefab `gamepad_index`), gamepad-button-name warns per spawn in `assemble_player_config`; `gamepad_bind_system` warn text says gamepad_index.
- local_coop_demo: main/room2/split_h/dynamic/grid/primitive/camera_switch players all use default Tab target_next today (p1 and p2 cycle in
  lockstep); only `_split` prefabs carry KeyT/KeyM. Collapsing to one set per seat changes main/room2 targeting keys. Room3/9/10 action bars use
  KeyL (= p3's right key): any project-wide (not per-scene) seat-vs-slot-key check would false-positive there.
- No shipped project uses `global_unclaimed_gamepad_bindings`; room8 uses `scene_unclaimed_gamepad_bindings` (South = join). The pad-1 default
  makes pad 1 "claimed" in every single-player project, so unclaimed bindings stop firing from pad 1 (doc consequence).
- Master plan's RON nests `inputs: (..)` inside a seat entry; the 1b plan flattens it (deviation to state). Master Decision 20 also asked for a
  removed-field hint for `controls` inside a seat entry (outer `SeatInputsDef`), missing from the 1b plan.
- No tools/*.py, test_web.py or web harness reads `inputs`/`gamepad_index`; docs/dev/60_contributing.md and runtime/CLAUDE.md hot-join text do.

Related: [[player-index-identity-facts]], [[inputmap-layering-and-fps-facts]], [[gamepad-input-pattern]]
