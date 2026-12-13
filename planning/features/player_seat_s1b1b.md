# Feature: Player seat redesign, S1b-1b (seat input config)

_Status: Draft (2026-12-13, pre plan-review; Frank accepted Decisions 1-2 as recommended)_
_Planned at: `e9f4935` (2026-12-13)_

Parent plans: `planning/features/player_seat_s1b1.md` (S1b-1 in three phases; this file is the detailed plan of its phase 1b) and `planning/features/player_seat_redesign_s1.md` (Decisions 1-22 stay in force; 2, 12, 13, 15, 16, 20, 22 are the ones this phase builds). S1b-1a (seat identity) is shipped on `integration` (`41e2d8d`).

## What

Keys and controller per seat are written once, in the project file, instead of on every player prefab:

```ron
// my_game.project.ron
seat_inputs: [
    (seat: "p1"),                                            // engine defaults (WASD, Space, ...), pad 1
    (seat: "p2", forward: "ArrowUp", backward: "ArrowDown",
     left: "ArrowLeft", right: "ArrowRight", jump: "Enter"), // pad 2
    (seat: "p3", forward: "KeyI", /* ... */ gamepad: None),  // keyboard only
],
```

and a prefab keeps only what is a trait of the character, its control scheme:

```ron
components: ( controls: FirstPerson, ..)
```

A player takes its keys and pad from the entry of the seat it sits in (1a). `JoinPlayer` takes the joiner's keys from its seat entry instead of from the joiner prefab. `gamepad:` is 1-based and defaults to the seat number.

## Why

After 1a a seat is a name, but who controls it (keys, pad) is still baked into each player prefab, which is why `local_coop_demo` carries 17 player prefabs that differ mostly in keys (26 `gamepad_index` and 17 `inputs:` blocks in that project alone). The master plan's goal is the seat/occupant split that online play needs: the seat says who controls it, the prefab says what is controlled. This phase moves the "who".

## Decisions

Already decided (master plan, Frank): 2 resolved `InputMap.gamepad_index` stays 0-based on the runtime type; 12 the project field is `seat_inputs:`; 13 `gamepad:` is 1-based, defaults to the seat number, `None` opts out; 15 each seat gets its own `target_next` key, `interact` stays shared; 16 no per-scene input override; 20 `controls:` moves to `components.controls`; 22 a joiner binds only the pad that pressed join (S1b-1 Decision 9 pulls this into 1b).

### Decisions answered (Frank, 2026-12-13: accepted both recommendations)

**Decision 1: a seat with no `seat_inputs:` entry (p2 to p4).**
- **(A, recommended) No built-in keys for p2 to p4; `seat_unconfigured` is a `validate` error.** p1 without an entry takes the engine defaults, silently (a single-player project writes nothing). At runtime, a p2 to p4 player with no entry gets the engine defaults plus a warning.
  - Pros: explicit, nothing hidden; one rule ("write an entry per seat you use"); matches master Decision 12; no engine key policy to maintain.
  - Cons: a designer must write the entries for a co-op game (mitigated by the commented example in `blank_project` and the validate error text that shows the fix).
  - Impact: designers: a new-project co-op needs about 6 lines; engineering: one extra check; determinism: none.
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

1. **Schema.** `ProjectConfig.seat_inputs: Vec<SeatInputsDef>` (`#[serde(default)]`; a `Vec` for the determinism lint; one entry per seat, a second entry for the same seat is `duplicate_seat_inputs`). `SeatInputsDef` is `deny_unknown_fields` with `seat: SeatRef`, the same key and gamepad fields as today's `InputMapDef`, **no `controls`**, and `gamepad: Option<Option<u8>>` (absent = the seat number, `None` = opt out, `2` = pad 2; `0` is a `validate` error `gamepad_zero`: the number is 1-based). `InputMapDef` and the `inputs:` field of `PrefabComponents` are removed; `PrefabComponents.controls: ControlScheme` is added (default `ThirdPerson`). The runtime `InputMap` struct keeps its fields (including `controls` and the 0-based `gamepad_index`) so the 117 test lines that build it still compile; it loses its `serde(from)` and is built by `InputMap::resolve(seat: Option<&SeatInputsDef>, controls: ControlScheme, seat_index: u32)` (the old layering function, input changed). `schema/` stays a leaf.
2. **Resource.** `SeatInputs(Vec<SeatInputsDef>)` inserted in both `project_loader.rs` paths, `init_resource`'d in `lib.rs`, read through `SpawnParams` and the scene-loader params. An absent field means an empty list, so every project without `seat_inputs:` works.
3. **Applying it (slot-keyed).** `PlayerConfig` gains `controls` (set by `assemble_player_config` from the prefab). A new `apply_seat_inputs(pc, &SeatInputs)` runs **after the slot is final** at the three sites (before the gamepad warnings at `scene_loader.rs` ~l.893-894; right after `pc.slot = wanted` in `Spawn`; after `player_config.slot = next_index` in `JoinPlayer`). It keys on the resolved slot, never on `requested_seat` (which is `None` for a seatless player, who is p1 or the lowest free slot). No entry: p1 takes the engine defaults silently; p2 to p4 take the engine defaults and warn `seat p2 has no entry in seat_inputs: ...` (Decision 1 A).
4. **Pad.** The resolved `gamepad_index` is `gamepad - 1` (default: the seat's index; `None`: none), so every single-player project now seeds pad 1 (docs and `STATUS` say so, per the S1b-1 plan). **`JoinPlayer` clears the resolved `gamepad_index` before it takes the captured pad** (Decision 22 applied; a keyboard-triggered join binds no pad, as today). The unclaimed-pad path and `BoundGamepad` are unchanged.
5. **`JoinPlayer`.** The prefab key still comes from `join_prefab_keys` (until 1c); keys come from `seat_inputs` for the joiner's slot (point 3). The joiner prefab's `controls` still layers the scheme defaults.
6. **Removed-field hint.** A new `HintCase` and a `SEAT_HINTS` row `("inputs", "PrefabComponents", ..)` covering the whole former block (RON fails at `inputs` before it reaches `controls` or `gamepad_index` inside): `keys and controller now live in the project's seat_inputs: [(seat: "p1", ..)]; the control scheme is components.controls`. The `the_seat_hint_outer_names_are_unique` test forbids `PrefabComponents` as an `outer` today; it is edited deliberately (the key stays unambiguous through `found == "inputs"`), with a test that the split/party hints on `PrefabComponents` still match.
7. **`validate`.** New: `seat_unconfigured` (error, Decision 1 A: a seat a scene places, a `Spawn` fills or a `join_prefab_keys` slot reaches, other than p1, has no entry), `duplicate_seat_inputs` (error), `gamepad_zero` (error), `duplicate_gamepad` (error, replaces `duplicate_gamepad_index`: compares effective pads across seats, defaults included, so `p2` with explicit `gamepad: 1` collides with the p1 default), `seats_share_key` (error: effective keys per (seat, controls scheme of the prefabs placed there) per scene; exempt `interact`, the `gamepad_*` buttons and mouse buttons), `join_key_collides_with_seat` (warning: a joiner seat's key equals a project or scene key binding, e.g. room8's KeyJ). Re-pointed to read seat entries: `invalid_key`, `empty_key_binding`, `duplicate_input_key`, `claimed_gamepad_collision`, `gamepad_key_without_gamepad_index` (now fires only for a seat that writes `gamepad: None`), `movement_key_slot_collision` and `mouse_button_shared_binding` (resolve each player's seat entry, a `Spawn` player by its `seat:`, a join slot by its index), `controls_camera_mismatch` (prefab only: `components.controls` against `camera_mode`). `duplicate_gamepad_index` and the prefab-level `inputs` reads are removed. A look key on a seat is inert under a shared camera (a test pins it; docs say so).
8. **CLI `query`.** `query bindings` prints per seat (keys, effective pad) and, per player prefab, its `controls`.
9. **Docs.** `docs/20` "Players and seats" gets the "where keys and controller live" section (the 1a text was written silent about it), the `seat_inputs:` field table, the `gamepad:` meaning ("the Nth connected controller, in connected-pad order"), the pad-1 default line, hot join ("a joiner uses its seat's keys and binds only the pad that pressed join"), a "Removed" row for prefab `inputs:`; `docs/15` rows for every new check and the re-pointed ones; `docs/30`, `STATUS`, `docs/00`, `README` where `inputs` or `gamepad_index` appears; `docs/dev/gamepad-routing.md`, `action-bar-input-routing.md`, `40_determinism_and_networking.md`, the `schema/`, `runtime/scene_manager/` and `tests/` `CLAUDE.md` files. `blank_project` gets a commented `seat_inputs:` example listing only keys that differ from the defaults (a WASD entry would override an FPS scheme's strafe keys; FPS co-op writes `strafe_left`/`strafe_right`).
10. **Determinism/WASM:** config parsed at load, one lookup at spawn, no per-frame work; no digest, replay-key or format-version change; `wasm-perf-reviewer` skipped.

## RON

See "What". `entity_logic_demo` keeps a commented p1 `seat_inputs:` sample in place of its teaching `inputs:` block.

## Migration (1b is mechanical; the prefab collapse is Decision 2)

- `local_coop_demo`: a project `seat_inputs:` of four entries taken from the keys the prefabs carry today (p1 WASD, p2 arrows, p3 IJKL area, p4 numpad; per-seat `target_next` and look keys from the `_split` prefabs); every prefab's `inputs:` block deleted, the prefab names unchanged (until 1d under Decision 2 A). Keys that differed between room variants collapse to one set per seat: the shared-layout rooms (main, room2) lose nothing (look keys are inert under a shared camera, as the old comment ~l.374-379 said), the split rooms keep theirs.
- `3rd_person_game_demo`: its three `inputs:` blocks and `KeyT` `target_next` become the p1 entry; the comment at `main.scene.ron` ~l.524 naming `gamepad_index` is rewritten. `camera_modes` (4 prefabs, default keys only): `inputs:` deleted. `entity_logic_demo`: block deleted, commented sample. `first_person_starter`: `controls: FirstPerson` becomes `components.controls`, `gamepad_run` and the rest move to its p1 entry; the prefab comments about the old layering are rewritten.
- Tests: 23 core test files and `tests/support/mod.rs` (`inputs_from_ron`-style helpers rewritten around `InputMap::resolve`; the "no pad" regression tests keep `gamepad_index: None` because they build `PlayerConfig` directly, plus one new test through the real loader with `gamepad: None`); 23 CLI fixture dirs (the 11 that use `join_prefab_keys` keep it until 1c; they only need their `inputs:` moved to `seat_inputs:`).

## Tasks

- [x] Frank's answers to Decisions 1-2 (2026-12-13)
- [ ] Plan-review (`/plan-review`)
- [ ] Backlog: mark S1b-1b Active; branch `feature/player_seat_s1b1b` from `integration` (main lags the batch)
- [ ] Schema: `SeatInputsDef`, `ProjectConfig.seat_inputs`, `PrefabComponents.controls`, `inputs` removed, `InputMap::resolve`, hint + hint-test edit
- [ ] Runtime: `SeatInputs` resource (both loader paths), `PlayerConfig.controls`, `apply_seat_inputs` at the three sites, `JoinPlayer` pad clear
- [ ] CLI: new and re-pointed checks, `query bindings`, fixtures (one failing and one passing per new check)
- [ ] Migrate the five projects and the `blank_project` example
- [ ] Tests (core files, support helpers, new loader-path tests), mutation checks for the three new behaviors (slot-keyed lookup, joiner pad clear, `gamepad: None`)
- [ ] Docs, step-4 reviews (cross-read round), step 6 CLI spot-check, WASM dev build, playtest, `/ship-feature` step 10
- [ ] S1b-1d (the prefab collapse) gets its own short plan after 1c ships, if Decision 2 is A

## Open questions

None. Decisions 1 (A) and 2 (A) answered by Frank on 2026-12-13. The plan-review may add more.

## Acceptance criteria

- A project with no `seat_inputs:` behaves exactly as today (engine-default keys), except p1 now seeds pad 1; a test pins both.
- p2 at its `seat_inputs` entry moves with its keys in `local_coop_demo`; a player at `seat: "p2"` takes the p2 entry whatever prefab it uses (test: the same prefab at p1 and p2 gets different keys).
- A joiner at slot 3 uses the p3 entry and binds no pad on a keyboard-triggered join, while a pad-triggered join binds that pad (tests).
- `gamepad: None` on a seat stays keyboard-only with a connected pad (test); `gamepad: 0` is a `validate` error.
- A prefab carrying `inputs:` fails with the new hint in the CLI and on the error screen for the prefab catalog; `grep -rn "inputs:" assets/projects/*/prefabs` returns nothing; every shipped project validates; `cargo check -p ironhold_cli` clean; golden digest unchanged.
- Each new check has a failing and a passing fixture; every new test fails on the pre-change code.
- Playtest: `3rd_person_game_demo` keyboard and (if a pad is available) pad movement; `local_coop_demo` main (both players on their own keys), room 3, room 6 (four seats), room 8 (hot join with the p3 and p4 keys; a keyboard join binds no pad). Real-pad check: the backlog item "Playtest the gamepad join and bind with a real pad" is done here if Frank has a pad.
