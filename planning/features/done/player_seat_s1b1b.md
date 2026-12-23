# Feature: Player seat redesign, S1b-1b (seat input config)

_Status: Done (2026-12-16; Frank accepted Decisions 1-8, play-test passed)_
_Planned at: `e9f4935` (2026-12-13)_

Parent plans: `planning/features/player_seat_s1b1.md` (S1b-1 in three phases; this file is the detailed plan of its phase 1b) and `planning/features/player_seat_redesign_s1.md` (Decisions 1-22 stay in force; 2, 12, 13, 15, 16, 20, 22 are the ones this phase builds). S1b-1a (seat identity) is shipped on `integration` (`41e2d8d`).

## What

Keys and controller per seat are written once, in the project file, instead of on every player prefab:

```ron
// my_game.project.ron
seat_inputs: [
    (seat: "p1", target_next: "KeyT"),                       // everything else: engine defaults (WASD, Space, ShiftLeft run), controller 1
    (seat: "p2", forward: "ArrowUp", backward: "ArrowDown",
     left: "ArrowLeft", right: "ArrowRight", jump: "Enter",
     run: "ShiftRight", target_next: "KeyM"),                // controller 2; run and target_next are written because
                                                             // a key left out is the SAME default key for every seat
    (seat: "p3", forward: "KeyI", /* ... */ gamepad: None),  // keyboard only
],
```

and a prefab keeps only what is a trait of the character, its control scheme:

```ron
components: ( controls: FirstPerson, ..)
```

A player takes its keys and pad from the entry of the seat it sits in (1a). `JoinPlayer` takes the joiner's keys from its seat entry instead of from the joiner prefab. `gamepad:` is 1-based and defaults to the seat number. The fields are flat in the entry (the master plan nested them under `inputs: (..)`; flat is one bracket level less and is the shape docs and examples show).

## Why

After 1a a seat is a name, but who controls it (keys, pad) is still baked into each player prefab, which is why `local_coop_demo` carries 17 player prefabs that differ mostly in keys (26 `gamepad_index` and 17 `inputs:` blocks in that project alone). The master plan's goal is the seat/occupant split that online play needs: the seat says who controls it, the prefab says what is controlled. This phase moves the "who".

## Decisions

Already decided (master plan, Frank): 2 resolved `InputMap.gamepad_index` stays 0-based on the runtime type; 12 the project field is `seat_inputs:`; 13 `gamepad:` is 1-based, defaults to the seat number, `None` opts out; 15 each seat gets its own `target_next` key, `interact` stays shared; 16 no per-scene input override; 20 `controls:` moves to `components.controls`; 22 a joiner binds only the pad that pressed join (S1b-1 Decision 9 pulls this into 1b).

> **Superseded in part (2026-12-23, `planning/features/third_person_camera_controls.md` Phase C):** Decisions 4 and 6 (the role remap: a `FirstPerson` seat's `left`/`right` became its strafe keys, with the "write both" turn-key rule) no longer apply. `left`/`right` and `strafe_mouse_button` were removed; A/D (`strafe_*`) strafe and Q/E (`turn_*`) turn in both schemes, and the scheme only picks `run_mode`. `look_*` was renamed `camera_*`.

### Decisions answered (Frank, 2026-12-13: accepted both recommendations)

**Decision 1: a seat with no `seat_inputs:` entry (p2 to p4).**
- **(A, recommended) No built-in keys for p2 to p4; `seat_unconfigured` is a `validate` error.** p1 without an entry takes the engine defaults, silently (a single-player project writes nothing). At runtime, a p2 to p4 player with no entry gets the engine defaults plus a warning.
  - Pros: explicit, nothing hidden; one rule ("write an entry per seat you use"); matches master Decision 12; no engine key policy to maintain.
  - Cons: a designer must write the entries for a co-op game (mitigated by the commented example in `blank_project` and the validate error text that shows the fix).
  - Impact: designers: a new-project co-op needs about 7 fields per extra seat; engineering: one extra check; determinism: none.
- **(B) Built-in defaults for p2 to p4** (arrows, IJKL, numpad), so co-op works with no config.
  - Pros: zero boilerplate for the common case.
  - Cons: the engine owns a key policy designers cannot see in their project; a built-in p3 default can silently collide with a project's own bindings; one more table in docs; pressure to add per-seat defaults for every control scheme.
  - Impact: more hidden behavior, harder to document.

**Decision 2: where the `local_coop_demo` prefab collapse goes.** (The master plan puts it in S1b-1; it is a RON-only refactor.)
- **(A, recommended) Own phase S1b-1d, after 1c.** 1b removes prefab `inputs:` and moves the keys; prefabs keep their current names in the interim (a `player_p1_split` that no longer carries keys is harmless). The collapse then runs once, after 1c has also rewritten room8's joiners.
  - Pros: 1b stays reviewable (mechanism plus mechanical migration, no judgment calls about which prefabs are "really" the same); room8's `player_p3_grid`/`player_p4_grid` change in 1c anyway, so collapsing before 1c means touching them twice; the collapse is verified purely by baselines and `validate`, which is a clean separate gate.
  - Cons: one more phase and run (`/ship-feature`, playtest); until 1d the demo still has seat numbers in prefab names.
  - Impact: designers: the demo shows the final shape only after 1d; effort: about the same total, split.
- **(B) Collapse inside 1b.**
  - Pros: one fewer phase; the demo is clean as soon as the keys move.
  - Cons: 1b becomes the largest phase (schema, loader, three spawn sites, about 12 checks, 23 core test files, 23 fixtures, 17 doc files, five projects) plus a hand-judged collapse of 17 prefabs and 24 scene references; the room8 prefabs are touched twice.
  - Impact: bigger review surface, higher chance of a missed visual diff.

### Plan-review round 1 (Frank, 2026-12-13: accepted every recommendation)

3. **A duplicate `seat_inputs` entry for one seat is a parse error** (`seat p2 has two entries in seat_inputs; keep one entry per seat`), like `gamepad: 0` (below): both show on the error screen, and no invisible state reaches runtime. Cost: the project file fails to load. (Reviewer divergence: the architect wanted the parse error, the UX reviewer first-entry-wins plus a warning; Frank chose the parse error.)
4. **`FirstPerson` remaps roles, not keys.** A seat's `left`/`right` are its sideways keys: a `ThirdPerson` prefab turns with them, a `FirstPerson` prefab strafes with them; a seat that also writes `strafe_left`/`strafe_right` keeps `left`/`right` as turn keys. One seat entry is correct for every prefab, first-person co-op needs no workaround, and `first_person_starter` behaves as today.
5. **`target_range` moves from the seat to the prefab** (`components.target_range`, default 30): it is targeting tuning, not "who controls". `gamepad_deadzone` stays on the seat (it belongs to the controller).

Applied without a contested choice (both reviewers agreed): see "Review changes (round 1)" below.

## Current state (explorer fact sheet at `e9f4935`; line refs approximate)

- `InputMapDef` (`schema/player.rs` ~l.448-482, `deny_unknown_fields`): 11 key fields as `Option<Option<String>>` (three-state `written`), `run_mode`, `target_range`, `gamepad_index: Option<usize>`, `gamepad_jump/run/interact/target_next`, `gamepad_deadzone`, `look_*`, and `controls`. `InputMap` (~l.363-407) is `#[serde(from = "InputMapDef")]`; layering lives in `From<InputMapDef>` (~l.558-628): the prefab's scheme (`controls`) sets the key defaults (FirstPerson: `run_mode` Hold, strafe keys), then the engine defaults.
- `controls` is read at runtime **only** during that layering; the CLI reads it in `controls_camera_mismatch` (`validate.rs` ~l.4413) and `query.rs` ~l.182, ~l.196. `input.rs` ~l.405 says the first-person look decision uses the live camera, not `InputMap.controls`.
- `PrefabComponents.inputs: Option<InputMap>` (`schema/catalog.rs` ~l.1399, `deny_unknown_fields`, `Default`). `assemble_player_config` (`entity_spawner.rs` ~l.1732-1805) clones it (`unwrap_or_default`, ~l.1757) and **sets `slot: 0`** (~l.1788); the real slot is written afterwards at three sites: `scene_loader.rs` ~l.874-886 (`reserve_scene`), `Action::Spawn` ~l.342-344, `JoinPlayer` ~l.1704-1714. Terrain-deferred players reuse the scene-load result (`PendingPlayerConfig`), so they are covered.
- Gamepad seed reads: `input.rs` ~l.143, ~l.268, ~l.293 (`gamepad_index` is a 0-based index into the entity-index-sorted pads; a one-time seed locked into `BoundGamepad`); `None` means keyboard-only forever. `JoinPlayer` binds the captured pad at `action_executor.rs` ~l.1726 (`player_config.bound_gamepad = spawn_params.pending_join_gamepad.0.take()`); the comment at ~l.1716-1725 says a keyboard-triggered join with a prefab seed still goes through the pending-bind path, so a default pad-3 seed would bind a keyboard joiner to pad 3 unless the arm clears it first.
- `join_prefab_keys: Vec<Option<String>>` (`scene_v2.rs` ~l.144) supplies **only the prefab key** (`action_executor.rs` ~l.1639-1645); the joiner's keys come from that prefab's baked `inputs`. It stays until 1c.
- `ProjectConfig` (`schema/project.rs` ~l.146-224) is `deny_unknown_fields` + `Default`; it is a loaded asset, not itself a resource. Derived resources (`ProjectGamepadBindings` etc.) are inserted in **two** `project_loader.rs` paths (the no-pending-loads path ~l.139-171 and the post-load path ~l.238-345) and `init_resource`'d in `lib.rs` ~l.215-217 (types in `runtime/scene_manager/mod.rs` ~l.60-80). `SpawnParams` (`mod.rs` ~l.676+) already bundles params because `action_executor_system` is at the 16-parameter limit.
- CLI: `validate.rs` parses `Option<ProjectConfig>` (~l.5288) and passes it as `LoadedProject.project_config` (~l.79), so a `seat_inputs` field is readable in every check.
- Blast radius: 26 prefab `inputs:` blocks (`local_coop_demo` 17, `camera_modes` 4, `3rd_person_game_demo` 3, `entity_logic_demo` 1, `first_person_starter` 1), 1 `controls:` use (`first_person_starter`), 33 `gamepad_index` mentions, 1 real `join_prefab_keys` (room8); 23 core test files and `tests/support/mod.rs` (about 117 lines; `action_tests` has 8 full `InputMap { .. }` literals with no `..default()`); 23 CLI fixture dirs; `docs/20` 59 hits, `docs/15` 8, `docs/30` 6, `STATUS` 4, `docs/00` 2, `docs/dev` 9 files.
- No digest or replay impact: `SimInput` and the digest hold no `InputMap` or pad index (gamepad edges are per pad entity and resolve through `BoundGamepad`); `DIGEST_FORMAT_VERSION` unchanged. `determinism_lint` forbids std `HashMap`/`HashSet` in core.

## Design

1. **Schema.** `ProjectConfig.seat_inputs: Vec<SeatInputsDef>` (`#[serde(default)]`; a `Vec` for the determinism lint). A custom `deserialize_with` on the `Vec` rejects a second entry for one seat (Decision 3). `SeatInputsDef` is `deny_unknown_fields` with `seat: SeatRef`, the key fields of today's `InputMapDef` (flat), `run_mode`, `gamepad_jump/run/interact/target_next`, `gamepad_deadzone`, `look_*`, **no `controls`, no `target_range`, no `gamepad_index`**, and `gamepad: Option<Option<GamepadNumber>>` with `deserialize_with = "written"` so the three states survive `implicit_some` (absent = the seat number, `None` = opt out, `2` = controller 2). `GamepadNumber` wraps `NonZeroU8`; `0` is a **parse error** with the hint `controllers count from 1: write gamepad: 1 for the first controller, or None for keyboard only`, so 0 never reaches runtime (no `checked_sub`, no `gamepad_zero` check code; docs/15 words it as a parse-error row like `bad_seat_name`). `InputMapDef` and `PrefabComponents.inputs` are removed; `PrefabComponents` gains `controls: ControlScheme` (default `ThirdPerson`) and `target_range: f32` (serde default function 30 plus a hand-written `Default`, the schema-defaults pattern; forwarded through `assemble_player_config` into a separate `TargetRange(f32)` component, read in `targeting.rs` ~l.441 as `Option<&TargetRange>` with the default 30, so the ~78 `CharacterController` test literals in about 10 test files do not change). The runtime `InputMap` keeps its fields (`controls`, the 0-based `gamepad_index`; `target_range` leaves it) so the test literals still compile apart from that one field. It loses `serde(from)`. **`InputMap::default()` stays "engine keys, no pad"**; runtime players and every CLI "effective inputs" computation (`validate.rs` ~l.4492, ~l.4590) go through `InputMap::resolve(seat: Option<&SeatInputsDef>, controls: ControlScheme, seat_index: u32)`; the `schema/CLAUDE.md` rule ("`InputMap::default()` is `InputMap::from(InputMapDef::default())`") is rewritten.
2. **Role remap in `resolve` (Decision 4).** Third-person: `left`/`right` are turn keys, `strafe_*` as written (unbound by default). First-person: `strafe_left` = written `strafe_left`, else the seat's `left`, else `KeyA` (same for right); `left`/`right` stay turn keys only if the seat also writes `strafe_left`/`strafe_right`, else unbound. A test pins both schemes with the same seat entry.
3. **Resource.** `SeatInputs(Vec<SeatInputsDef>)` inserted in both `project_loader.rs` paths, `init_resource`'d in `lib.rs`, read through `SpawnParams` and the scene-loader params (derived `SystemParam` structs; the 16-parameter limit is not touched). Absent field means an empty list.
4. **One helper writes slot and inputs together.** `seat_player(&mut PlayerConfig, slot, SeatFill, &SeatInputs)` (`SeatFill::Placed | SeatFill::Join`) replaces the three `pc.slot =` writes (`scene_loader.rs` ~l.884, before the warnings at ~l.893-894; `Action::Spawn` ~l.345; `JoinPlayer` ~l.1713), so a fourth site (1c's `seats:` path) cannot forget the inputs. It keys on the resolved slot, never on `requested_seat`. `PlayerConfig` gains `controls` (from the prefab, set by `assemble_player_config`); the helper is the only writer of `PlayerConfig.inputs`, and for `SeatFill::Join` it drops the configured controller itself (1c's `starts_empty` path reuses the flag instead of copying the clear). Terrain-deferred players reuse the scene-load result, so they are covered. No entry: p1 takes the engine defaults silently; p2 to p4 take the engine defaults and warn **once per seat per scene load** (Decision 1 A).
5. **Pad.** The resolved `gamepad_index` is `gamepad - 1` (default: the seat's index; `None`: none), so every single-player project now seeds controller 1 (docs say so, see Docs). **For a join the helper (`SeatFill::Join`) clears the resolved `gamepad_index` before `bound_gamepad = pending_join_gamepad.take()`** (a keyboard-triggered join binds no pad); because a seat that only fills by joining ignores its `gamepad:`, docs say so and a `--strict` warning `gamepad_on_join_only_seat` (wording shared with 1c's `starts_empty` warning) catches it. The unclaimed-pad path and `BoundGamepad` are unchanged.
6. **`JoinPlayer`.** The prefab key still comes from `join_prefab_keys` (until 1c); keys come from `seat_inputs` for the joiner's slot (point 4); the joiner prefab's `controls` picks the role mapping.
7. **Removed-field hints** (a new `HintCase` each, `SEAT_HINTS` rows; the `the_seat_hint_outer_names_are_unique` test is edited deliberately and a test pins that the split/party hints on `PrefabComponents` still match):
   - `("inputs", "PrefabComponents")`: `keys and controller now live in the project's seat_inputs: [(seat: "p1", ..)]; the control scheme is components.controls. gamepad_index: 0 is now gamepad: 1 (controllers count from 1; the seat's own number is the default). Only the first prefab is reported; search prefabs.ron for "inputs:"`.
   - `("controls", "SeatInputsDef")`: `the control scheme belongs to the character: write components.controls on the prefab`.
   - `("gamepad_index", "SeatInputsDef")`: `renamed gamepad:, counted from 1 (gamepad_index: 0 is gamepad: 1); leave it out for the seat's own number`.
   - `("target_range", "SeatInputsDef")`: `target_range moved to the prefab: components.target_range`.
8. **`validate`** (message texts below). New: `seat_unconfigured` (error), `duplicate_gamepad` (error, replaces `duplicate_gamepad_index`: effective controllers across the seats a scene's `entities:` and `Spawn`s place, defaults included; join-only seats are left out because their pad is ignored), `seats_share_key` (error), `join_key_collides_with_seat` (warning), `gamepad_on_join_only_seat` and `unused_seat_inputs` (strict), a strict warning for `gamepad:` above the number of seats (probably a typo; a controller 5 does work when five pads are connected, so the docs line stays "no upper limit"), and one for `components.controls`/`target_range` on a prefab that is not a player. `duplicate_seat_inputs` and `gamepad_zero` are **parse errors with hints** (no check codes). Re-pointed to seat entries (via `resolve`, never `InputMap::default()`): `invalid_key`, `empty_key_binding`, `duplicate_input_key`, `claimed_gamepad_collision`, `movement_key_slot_collision`, `mouse_button_shared_binding`; `controls_camera_mismatch` reads only the prefab (`components.controls` against `camera_mode`); `gamepad_key_without_gamepad_index` is **renamed `gamepad_key_on_keyboard_seat`** (a slot `gamepad_key` on a seat that writes `gamepad: None`; docs/15 row says "this check was ..."; the `duplicate_gamepad_index_*` fixture dirs are renamed with it). `same_player_gamepad_duplicate_key` reads only the bars and needs no change. **Attribution rule:** per scene for `entities:` players and join slots; seats filled by a `Spawn` count project-wide (as `missing_seat` does); a seat-vs-action-bar-slot-key comparison is never fully project-wide (rooms 3, 9 and 10 bind slot `L`, which is p3's `right`, and p3 is never there). `seats_share_key` compares effective keys per (seat, role mapping of the placed prefab), exempts `interact`, the `gamepad_*` buttons and mouse buttons (`mouse_button_shared_binding` covers those), and is **not** reported for a seat that is already `seat_unconfigured`. `join_key_collides_with_seat` means exactly "the key whose trigger runs `JoinPlayer` is also a key of a joining seat" and is excluded from `movement_key_slot_collision`.
9. **Message texts (seat wording rule from 1a: "seat p2" in prose, `seat: "p2"` echoing RON, "controller" in prose, never `gamepad_index`, `slot` or a prefab `inputs`).**
   - `seat_unconfigured`: `seat p2 is used in scene "room3" (entity player_02) but has no entry in seat_inputs: of local_coop_demo.project.ron; it would get the default keys, the same as seat p1. Add (seat: "p2", forward: .., run: .., target_next: ..) to seat_inputs.`
   - `seats_share_key`: `seats p1 and p2 both use ShiftLeft for run in scene "room3" (neither writes run, so both use the default); one press makes both players run. Write run: "ShiftRight" (or another key) in the seat_inputs entry of seat p2.`
   - `duplicate_gamepad`: `seats p1 and p2 both use controller 1 (p1 by default, p2 writes gamepad: 1); write gamepad: None on p1 if p1 plays on the keyboard, or give p2 another number.`
   - parse errors: `seat p2 has two entries in seat_inputs; keep one entry per seat`; the `gamepad: 0` text above.
   - `join_key_collides_with_seat`: `key KeyJ runs JoinPlayer in scene "room8" and is also a key of seat p3 (left); pressing it moves p3's player and joins again. Give seat p3 another key or bind the join to another key.`
   - Runtime (`input.rs` ~l.301-306 and the scene-load duplicate warning, both worded "seat p2: ..."): `seat p2: controller 2 is already bound to seat p1; seat p2 stays on the keyboard. Give each seat its own gamepad: number in seat_inputs.` The duplicate-pad and gamepad-button-name warnings (now per spawn in `assemble_player_config` ~l.1758 and `scene_loader.rs` ~l.1794, ~l.1829) move to project load, once per seat entry.
10. **`query bindings`** prints, per seat and per role mapping used in the project, the effective keys with their source (`seat_inputs`, `scheme:FirstPerson`, `default`) and the effective controller.
11. **Docs.** `docs/20` "Players and seats": the "where keys and controller live" section; the `seat_inputs:` field table and `ProjectConfig` table row plus a commented line in its example (~l.105-144); the `PrefabComponents` table (`components.inputs` row replaced by `components.controls` and `components.target_range`, ~l.2132); a "what left out means" row for a seat with no entry (p1 = defaults, p2 to p4 = `seat_unconfigured`); the line "every key you leave out is the same default for every seat, so give each extra seat its own run and target keys"; the control-scheme table rewritten as "what the scheme does with your keys" (Decision 4; the ~l.2386 example comment changes meaning: writing `strafe_left`/`strafe_right` under `FirstPerson` makes the default A/D turn keys, so the comment says "A and D then turn", not "A then does nothing"; the `first_person_starter` prefab comment ~l.50-58 says the same); the resolution order "the seat's entry, then the prefab's scheme, then the engine default" (~l.2374); "How a controller gets assigned" (~l.2420-2475) translated to 1-based, including the troubleshooting line (`gamepad: 2`), keeping the browser caveat that "connected order" means press order; the pad-1 default line and its consequence ("controller 1 is claimed by the player, so `global_unclaimed_gamepad_bindings` no longer fire from it; put in-game buttons for a player's own controller in `global_claimed_gamepad_bindings`"); the couch recipe (p1 `gamepad: None`, p2 `gamepad: 1`); "a seat that only fills by joining ignores its `gamepad:`"; "there is no upper limit on `gamepad:`, a number above the connected controllers is simply never filled"; a "Removed" row for prefab `inputs:`. `docs/15` rows for every new, renamed and re-pointed check and the parse-error rows. `docs/30` ("Pausing the game", tie wording), `STATUS` (lines ~52, ~58, ~117), `docs/00`, `README`, `docs/dev/gamepad-routing.md`, `action-bar-input-routing.md`, `40_determinism_and_networking.md`, `60_contributing.md` (~l.186), `moved-sections-index.md`, the `schema/` `CLAUDE.md` (the "duplicate gamepad_index checks scoped to entities on purpose" paragraph is rewritten), `runtime/` (hot-join text: a keyboard join binds no pad), `runtime/scene_manager/` and `tests/` `CLAUDE.md` files, and the `BindingSource::Authored` doc comment. `blank_project` gets a commented `seat_inputs:` example listing only keys that differ from the defaults (a co-op example shows `run` and `target_next` for p2).
12. **Determinism/WASM:** config parsed at load, one lookup at spawn, no per-frame work; the `Vec` lookup is linear and first-match; no digest, replay-key or format-version change; `wasm-perf-reviewer` skipped.

## Review changes (round 1)

Both reviewers agreed on: the corrected p2 sample (`run` and `target_next` are the same default for every seat; a valid p2 entry writes about 7 fields); `Semicolon` and `Numpad8` as p3/p4 `target_next`; messages counted from 1 and naming the seat (including the room3 "pad 0/1" label); the hints for fields copied into a seat entry; the pad-1 claim effect on unclaimed bindings; the `InputMap::default()` pin; the single helper; the attribution rule; the narrowed `join_key_collides_with_seat`; the rename; migrate only non-default keys, teaching comments move onto the seat entries; the flat shape. Backlog candidates (not 1b work): attribute `Spawn`s to scenes in validate; per-scene seat override; one helper for the project-derived resources in `project_loader.rs`; a smarter pad default (architect disagrees for 1b).

## RON

See "What". `entity_logic_demo` keeps a commented p1 `seat_inputs:` sample in place of its teaching `inputs:` block.

## Migration (1b is mechanical; the prefab collapse is S1b-1d, Decision 2)

- `local_coop_demo`: `seat_inputs:` with four entries in `local_coop_demo.project.ron`, **writing only keys that differ from the defaults**: p1 `strafe_mouse_button: None`, `target_next: "KeyT"`, look keys Z/X; p2 arrows + Enter + `run: "ShiftRight"`, `target_next: "KeyM"`, look Comma/Period, `strafe_mouse_button: None`; p3 the IJKL cluster + U/O, look H/Y, `strafe_mouse_button: None`, `target_next: "Semicolon"`; p4 the numpad cluster, look 7/9, `strafe_mouse_button: None`, `target_next: "Numpad8"` (the engine default `strafe_mouse_button` is `"Left"` and `seats_share_key` exempts mouse buttons, so every seat in the demo writes `None` or one click in room6/room8 would put p3 and p4 in strafe mode together). Keys checked free against `KeyP` (pause), `KeyC` (shake), `KeyF` (interact), room8 `KeyG` (join) and the room3/9/10 slot keys. The teaching comments of the old blocks (why `strafe_mouse_button: None`, why `target_next` is not Tab because browsers take it, why shared-camera rooms have no look keys, pad connect-order notes) move onto the `seat_inputs` entries; p1's commented `look_up: "KeyC"` is **not** carried over (it collides with the global `KeyC`). Every prefab `inputs:` block is deleted; prefab names stay until 1d. **Behavior changes, all intended:** rooms that used the default Tab for both players (main, room2, `_split_h`, dynamic, grid, primitive, camera_switch) now have KeyT/KeyM per seat; room7 gains look keys; shared-camera rooms keep look keys inert. Stale comments rewritten: `prefabs.ron` ~l.334, ~l.387, ~l.861 ("Player 3 - IJKL"), ~l.904, ~l.1240-1242, ~l.1379-1381; room3 ~l.259/283 and its label `"+controller (pad 0/1)"` (~l.173, becomes "controller 1/2"); room9 ~l.202/223; room10 ~l.199-201/245/266-268; room8 ~l.34-36 and ~l.45-53 ("join prefab's keyboard scheme").
- `3rd_person_game_demo`: its three `inputs:` blocks and `KeyT` `target_next` become the p1 entry (only keys that differ); the comment at `main.scene.ron` ~l.524 is rewritten. `camera_modes`: `inputs:` deleted. `entity_logic_demo`: block deleted (comment ~l.42-48 reworded), a commented p1 `seat_inputs:` sample added. `first_person_starter`: `controls: FirstPerson` becomes `components.controls`, `gamepad_run` and the rest move to its p1 entry; the prefab comments ~l.50-58 are rewritten.
- Tests: 23 core test files and `tests/support/mod.rs` (`inputs_from_ron`-style helpers rewritten around `InputMap::resolve`; the `target_range` field leaves `InputMap` (it is not added to `CharacterController`) so the 8 `action_tests` literals and the `camera_modes`, `entity_logic` and `gamepad_binding` ones change by one field; the "no pad" regression tests keep `gamepad_index: None` because they build `PlayerConfig` directly, plus one new test through the real loader with `gamepad: None`); 23 CLI fixture dirs (the 11 that use `join_prefab_keys` keep it until 1c; their `inputs:` moves to `seat_inputs:`; `duplicate_gamepad_index_*` renamed).

## Playtest (mapped to real content; each path was grepped under `assets/projects/`)

| Path | Project and room | Check |
|---|---|---|
| Seat keys from the project | `local_coop_demo` main and room2 (shared camera) | p1 on WASD, p2 on arrows; Z/X do nothing; T and M cycle targets separately (they shared Tab before) |
| Look and target keys | room3, room9, room10 | T/M target, Z/X and Comma/Period look |
| Gained keys | room7 (primitive pair) | now also has T/M and look keys |
| Four seats | room6 | p3 IJKL+U+O, p4 numpad; nothing collides |
| Hot join | room8 | G joins p3 then p4 on IJKL / numpad with no pad bound; A on a free pad binds that pad (real pad if available: the backlog item "Playtest the gamepad join and bind with a real pad") |
| Keys follow the seat, not the prefab | `3rd_person_game_demo` character select | choose male, then female (both `seat: "p1"`): T targets and controller 1 moves for each |
| `components.controls` and role remap | `first_person_starter` | A/D strafe, LT sprints on the pad, Start pauses |
| Controller 1 default | a project with no pad config before, e.g. `primitive_world` | plug in a pad: the stick moves the player |
| Removed-field hints | a scratch copy of `blank_project` | `inputs: (forward: "KeyW")` on a player prefab, then `gamepad_index: 0` in a seat entry: the error screen shows each hint |
| `gamepad: None` | no shipped project | covered by tests; `entity_logic_demo` carries a commented line |

## Tasks

- [x] Frank's answers to Decisions 1-2 and 3-5 (2026-12-13)
- [x] Plan-review round 1 (architect and UX, cross-read done; revision 2 written)
- [x] Confirmation review of revision 2 (Ready, 2026-12-13)
- [ ] Backlog: mark S1b-1b Active; branch `feature/player_seat_s1b1b` from `integration` (main lags the batch)
- [ ] Schema: `SeatInputsDef` (parse errors), `ProjectConfig.seat_inputs`, `PrefabComponents.controls` and `target_range`, `inputs` removed, `InputMap::resolve` with the role remap, hints and the hint-test edit
- [ ] Runtime: `SeatInputs` resource (both loader paths), `PlayerConfig.controls`, `seat_player` helper at the three sites, `JoinPlayer` pad clear, warnings reworded and moved to project load
- [ ] CLI: new, renamed and re-pointed checks with the message texts above, `query bindings`, fixtures (one failing and one passing per check, parse-error cases)
- [ ] Migrate the five projects and the `blank_project` example
- [ ] Tests (core files, support helpers, new loader-path tests), mutation checks for the slot-keyed lookup, the joiner pad clear, `gamepad: None`, the role remap and the `seat_unconfigured` suppression
- [ ] Docs, step-4 reviews (cross-read round), step 6 CLI spot-check, WASM dev build, playtest, `/ship-feature` step 10
- [ ] After 1c: a short plan for S1b-1d, the prefab collapse (Decision 2)

## Open questions

None. Decisions 1-5 answered by Frank on 2026-12-13; Decisions 6-8 (step-4 review) answered the same day:

- **Decision 6 (answered 2026-12-13):** a `FirstPerson` seat keeps a turn key on a side only when the seat writes both `left` and `strafe_left` (resp. `right` and `strafe_right`); writing only the strafe key leaves no turn key, writing only `left` makes it strafe.
- **Decision 7 (answered 2026-12-13):** docs line plus a `--strict` warning `join_scene_seat_seeds_pad` for a scene with join slots whose placed seats keep the default controller (no `gamepad:` written). No smarter runtime default.
- **Decision 8 (answered 2026-12-13):** the co-op samples (blank_project, docs/20) write `strafe_mouse_button: None`, plus a `--strict` check `seats_share_strafe_mouse_button`; the p2-p4 defaults are not changed.

## Acceptance criteria

- A project with no `seat_inputs:` behaves as today (engine-default keys), except p1 now seeds controller 1; a test pins both.
- The same prefab at `seat: "p1"` and `"p2"` gets different keys (test); one seat entry gives the right sideways keys for a `ThirdPerson` and a `FirstPerson` prefab (test).
- A joiner at slot 3 uses the p3 entry and binds no pad on a keyboard-triggered join, while a pad-triggered join binds that pad (tests).
- `gamepad: None` stays keyboard-only with a connected pad (test); `gamepad: 0` and a duplicate seat entry fail to parse with their hints (tests, CLI and error screen); a p2 entry that repeats a default key (`run`) is `seats_share_key`, a missing p2 entry is `seat_unconfigured` and not also `seats_share_key` (fixtures).
- A prefab carrying `inputs:` fails with the hint in the CLI and on the error screen; `gamepad_index` or `controls` or `target_range` inside a seat entry each show their own hint.
- `grep -rnE "gamepad_index|(^|[^_])inputs:" assets/projects docs/*.md` returns only the Removed and rename rows (and test-only prose); every shipped project validates; `cargo check -p ironhold_cli` clean; golden digest unchanged.
- Each new check has a failing and a passing fixture; every new test fails on the pre-change code.
- The playtest table above passes; the real-pad check is done here if Frank has a pad.
