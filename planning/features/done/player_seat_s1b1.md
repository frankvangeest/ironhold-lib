# Feature: Player seat redesign, S1b-1 (seats and input config), three phases

_Status: Done (S1b-1a, S1b-1b, S1b-1c and S1b-1d Done); Ready (revision 2; confirmation review 2026-12-12, architect and UX reviewer: small wording fixes applied; Frank accepted Decisions 1-9)_
_Planned at: `d3d8696` (2026-12-12)_

Master plan: `planning/features/player_seat_redesign_s1.md` (Decisions 1-22 stay in force; this file refines its S1b-1 task and answers its S1b-1 text items). S1a, S1b-0 and S1b-2 are shipped.

## Phases

| Phase | Backlog item | Status | Completed |
|---|---|---|---|
| S1b-1a | Seat identity: `SeatRef`, `seat:` on entities, `Spawn`, `ActionBar`, `CameraShake`, `SetCameraMode` | Done | `41e2d8d` (2026-12-13) |
| S1b-1b | Seat input config: project `seat_inputs:`, `components.controls`, `gamepad:` default, `JoinPlayer` keys from `seat_inputs:` | Done | `3ab9991` (2026-12-16) |
| S1b-1c | Open seats: scene `seats:`, `JoinPlayerBySeat`, `coop.player_joined`, `join_prefab_keys` removed (detailed plan: `player_seat_s1b1c.md`, Ready 2026-12-17) | Done 2026-12-18 | â€” |
| S1b-1d | `local_coop_demo` player prefabs named for what they are (detailed plan: `done/player_seat_s1b1d.md`, Ready 2026-12-18) | Done 2026-12-20 | — |

All four ship to `integration` before anything goes to `main` (Frank: nothing on `main` until the fixed-tick batch is done). Each phase keeps every project under `assets/projects/` valid and migrated; no compat shim between phases.

## What

A designer names a seat ("p1" to "p4") instead of a number: `seat:` replaces `player_index` and `owner_player`; keys and controller per seat live once in the project (`seat_inputs:`) instead of on every player prefab; extra co-op seats that fill by hot join are declared on the scene (`seats:`), replacing `join_prefab_keys`.

## Why

S1a gave the engine a stable internal identity (`PlayerSlot`, `LocalSeat`, `PlayerSlots`); S1b-2 moved the camera layout to the scene. What remains is the designer surface, where `local_coop_demo` has about 25 player prefabs that differ only in keys and layout. It is split by dependency: keys per seat need a seat identity first, and open seats need both.

## Decisions (Frank, 2026-12-12)

Round 1 (accepted every recommendation):
1. **Three phases** (a identity, b input config, c open seats), each with its own plan review, `/ship-feature` run and playtest.
2. **Resolved `InputMap.gamepad_index: Option<usize>` (0-based) stays on the runtime type**, filled from the seat's 1-based `gamepad:`.
3. **Superseded by Decision 6.** (Was: seatless player falls back to the lowest free slot with a warning.)
4. **Decision 4's session device-binding resource is not built in S1b-1**; logged with "seats and occupants persisting across scenes" (backlog). Supersedes master text item (2).
5. **Viewports follow seat order** (p1 left or top), not `entities:` order.

Round 2 (plan-review findings, accepted every recommendation):
6. **Seatless players: explicit seats reserve first, then seatless players take the lowest free slots in a second pass; a warning fires only when a seatless player ends up anywhere but p1.** A single-player project with no `seat:` stays silent. `validate`: `missing_seat` (error: a scene with 2+ players where one has no `seat:`; it covers every seatless case, including seatless plus explicit p1 and two seatless; counts `entities:` and a seatless `Spawn` of a player prefab into a scene that already places a player); `duplicate_seat` covers only two explicit equal seats.
7. **`Spawn` without `seat:` means p1 and is refused if p1 is filled** (Decisions 14, 21), documented in the "left out means" table.
8. **`--strict` check `action_bar_without_seat`**: an `ActionBar` without `seat:` in a scene with 2+ players (false positive on a deliberate shared bar; the fix is writing `seat: "p1"`).
9. **Keep the 1a/1b/1c split, and pull three things into 1b:** `JoinPlayer` reads the slot's `seat_inputs:` entry, the p3 and p4 `seat_inputs:` entries (IJKL area and numpad) are added, and a joiner ignores the configured `gamepad:` (Decision 22 applied early; otherwise the default would bind pad 3 or 4 to a keyboard joiner). 1c shrinks to `seats:`, `coop.player_joined` and the `join_prefab_keys` removal.

Also applied without a contested choice (both reviewers agreed): see "Review changes" under S1b-1a.

Smaller points: **no `schema_version` bump** (`deny_unknown_fields` plus the hints make each removal loud; Frank may ask for one); the `gamepad:` default flips every single-player project to a pad-1 seed (S1b-1b): docs line plus `gamepad: None` in the "no pad" regression tests.

## Current state (explorer fact sheet at `d3d8696`, line refs approximate, confirmed by the architect)

- `PrefabDef.player_index` (`schema/catalog.rs` ~l.881, `deny_unknown_fields`); `PrefabComponents.inputs: Option<InputMap>` (~l.1407), no `controls` field yet; `InputMapDef` (`schema/player.rs` ~l.448-499).
- `SceneEntityDef` (`schema/scene_v2.rs` ~l.410) and `ActionBarDef` (~l.1503) are `deny_unknown_fields`; `Action::CameraShake`/`SetCameraMode` `owner_player` (`actions.rs` ~l.347, ~l.360); `Action::Spawn` (~l.46-58).
- `assemble_player_config` (`entity_spawner.rs` ~l.1735; sets `player_index` and `slot` from the prefab ~l.1789-1790) has 4 callers (`scene_loader.rs` ~l.394, ~l.779; `action_executor.rs` ~l.305, ~l.1685). `reserve_scene` pass 1 runs in entity order (`scene_loader.rs` ~l.862). `first = player_configs.first()` (`entity_spawner.rs` ~l.765) feeds camera tuning and the `Single` target (`entities[0]`).
- Gamepad seed reads at `input.rs` ~l.143, ~l.268, ~l.293. `JoinPlayer` arm `action_executor.rs` ~l.1570-1730 reads `join_prefab_keys`. No `coop.player_joined`; no session device-binding resource.
- `Action` is embedded in 5 file kinds (state machine, behaviors, dialogues, items, project `entry_actions`/`do_actions`); `removed_field_hint` (`load_failure.rs` ~l.171) knows only split/party, and only for the prefab catalog and scene.
- Reference sites: `local_coop_demo` has 17 `player_index` fields in prefabs and 24 player entities over 11 scenes (main, room2-11), every room listing P1 first; `owner_player` at room3, room9, room10, room11 (~l.29, 31, 68) and `logic/state_machine.ron` ~l.58-64. `3rd_person_game_demo` authors no `player_index`; its 3 `Spawn`s are at `state_machine.ron` ~l.95, ~l.137, ~l.147.
- `tools/bin/ironhold.exe` is a local gitignored cache: rebuild after the schema change (step 6).

## S1b-1a: seat identity (fully detailed)

### Design

1. `SeatRef` newtype in `schema/` (a leaf: no dependency on capabilities). Parses `"p1"` to `"p4"`; the maximum comes from one shared constant with `MAX_SPLIT_PLAYERS`. Parse error: `unknown seat "P2"; write "p1" to "p4"`. `SeatRef::index() -> u32`; `From<SeatRef> for PlayerSlot` and `PlayerSlot::seat_ref()` live in `capabilities/player.rs`.
2. `seat: Option<SeatRef>` on `SceneEntityDef`, `Action::Spawn`, `ActionBarDef` (replaces `owner_player`) and `Action::CameraShake`/`SetCameraMode` (replace `owner_player`). The runtime `ActionBar` component field `owner_player` (`action_bar.rs` ~l.82) becomes slot-typed.
3. **Slot assignment (Decision 6):** `reserve_scene` takes `&[Option<u32>]` and runs two passes: explicit seats first, then seatless players into the lowest free slots. All four assignment sites keep going through `PlayerSlots`. The warning fires only when a seatless player lands anywhere but p1.
4. **`Spawn` (Decision 7):** `Spawn(.., seat:)` into a filled seat is refused with a warning, including a seat held by a `Reserved` entry (a second `Spawn(seat: "p1")` in one action list, a terrain-deferred reservation). An occupant mid-despawn does not block it (`Action::Despawn` releases the slot at once). `Spawn` of a player prefab without `seat:` is p1.
5. **One sort, one place:** `player_configs.sort_by_key(|pc| pc.slot)` in `scene_loader` right after `reserve_scene`. It feeds the immediate and the terrain-deferred path (`PendingPlayerConfig`), so viewport order (Decision 5), the camera tuning source and the `Single` target all follow it. The runtime rule is "the lowest seat" (equal to p1 in any valid project). Slots are unique, so the order is total and the digest does not change (golden hash unchanged; a test confirms).
6. **`seat_on_non_player`:** a `seat:` on a scene entity or `Spawn` whose prefab is not tagged player is a `validate` error and a runtime warn-and-ignore.
7. Removed: `PrefabDef.player_index`, `owner_player` on the three sites. **Removed-field hints** match on the unique `outer` name (`PrefabDef`, `ActionBarDef`, `CameraShake`, `SetCameraMode`) in any file kind, with a uniqueness test and one test per `outer`. The hint maps `player_index: N` and `owner_player: N` to `seat: "p{N+1}"`.
8. Prefab `inputs:` and scene `join_prefab_keys` stay for now (1b, 1c). `validate` checks that read them (`seats_share_key`-like logic, `unknown_seat_ref`) count `join_prefab_keys` slots as filled until 1c.
9. Every designer-visible message says "seat p2", never "slot", `player_index` or `owner_player`. Re-word: the S1a duplicate warning (`player.rs` ~l.183), `scene_loader.rs` ~l.1731 and ~l.1762 (and the `owner_player.unwrap_or(0)` keyed ones ~l.1464, ~l.1723, ~l.1755), the `own_viewport_only` layer-collision warning (`entity_spawner.rs` ~l.805), and the checks `missing_player_stat_template` and `gamepad_key_without_gamepad_index` (`validate.rs` ~l.2679, ~l.2715), which must look up the entity by its `seat:`.
10. Determinism/WASM: spawn-time parsing and one load-time sort, no per-frame work; `wasm-perf-reviewer` skipped.

### RON

```ron
entities: [ (id: "player_01", prefab: "hero_blue", seat: "p1", ..), (id: "player_02", prefab: "heroine_pink", seat: "p2", ..) ],
Spawn(prefab: "player_male", id: "player_01", spawn_point: "start", seat: "p1"),
ActionBar(.., seat: "p2")
CameraShake(.., seat: "p2")
```

### validate (identity checks)

`bad_seat_name` is a **parse error with a hint**, not a code (docs/15 words it like the split/party rows); `seat_out_of_range` is dropped (`SeatRef` cannot express it). Checks: `duplicate_seat` (error, two explicit equal seats: `seat "p2" is filled twice in scene "room8" (entity player_02, entity player_03); give each seat one occupant`), `missing_seat` (error, Decision 6: `scene "room3" has 2 players and entity player_02 has no seat:; write seat: "p1" to "p4" on every player`), `seat_on_non_player` (error), `seat_gap` (**warning**: p1, p3; a p1 filled by `Spawn(seat:)` while `entities:` holds p2 is not a gap), `unknown_seat_ref` (an `ActionBar`/camera action seat nobody fills; seats filled by any `Spawn` count; walks `walk_ui_nodes` so a bar inside `ui_flex_group` is seen; project-wide "any scene" for now), `action_bar_without_seat` (`--strict`, Decision 8). Re-point `duplicate_player_index` (becomes `duplicate_seat`), `action_slot_item_other_player`, `assignable_slot_other_player`. Fixtures: one failing and one passing per check.

### Migration

- `local_coop_demo`: `player_index` to `seat:` (17 prefab fields removed, `seat:` on the 24 entities); `owner_player` to `seat:` at room3, room9, room10, room11 and `state_machine.ron` ~l.58-64; stale RON comments (`prefabs.ron` ~l.337-341, ~l.1004, ~l.1402; room11 ~l.29, 31, 68; room3 ~l.226; room8 ~l.60; `state_machine.ron` ~l.58) rewritten. Prefab names are not changed (1b collapses them). The reorder changes nothing visible (every room lists P1 first); only the test exercises it.
- `3rd_person_game_demo`: `seat: "p1"` written on its three `Spawn`s (it is the character-select example docs/20 will cite).
- Other projects author no `player_index`; each is verified and left unchanged (task lines record the check).
- **Size (re-estimated):** about 34 CLI fixture dirs and 167 references in 42 core test files change in 1a (`PrefabDef` is `deny_unknown_fields`); many valid two-player fixtures need `seat:` on both entities or the new checks fail them.

### Docs

- `docs/20_data_formats.md` (72 hits): "Players and seats" written in its final shape but **silent about where keys live until 1b**; a 4-row "left out means" table (entity, `Spawn`, `ActionBar`, camera actions, each with its reason); the lowercase "p2" in RON versus "P2" on screen, once next to the numbering paragraph; the `owner_player` table (~l.2723-2729), "indexed by `player_index`" (~l.179), hot-join steps (~l.3235-3268, drop the "baked `player_index` is ignored" passage), ~l.1108-1109, the ring `% 4` passage (~l.3016-3027, now impossible), the HUD label (~l.3403-3408), per-player bars (~l.1283-1338, ~l.5296); a "Removed" callout: the CLI prints the hint in every file kind, the error screen only for the project file and the catalogs it loads (prefab, state machine, items), not for scenes, behaviors or dialogues (run `ironhold validate` or open the console there).
- `docs/30_runtime_events_and_logic.md` (tie rule, ~l.498-499, ~l.514), `docs/15_authoring_tools.md` (move `duplicate_player_index` to "Players, items and dialogue" as `duplicate_seat`; reword ~l.126-127; a hint row like ~l.166), `docs/STATUS.md`, `docs/README.md` (link to "Players and seats"), `docs/dev/40_determinism_and_networking.md`, `docs/dev/action-bar-input-routing.md`, `docs/dev/split-screen-cameras-and-widgets.md`, `docs/dev/player-spawn-sites.md`, `docs/dev/moved-sections-index.md`, and the `capabilities/`, `runtime/scene_manager/`, `schema/` and `crates/ironhold_core/tests/` `CLAUDE.md` files.

### Acceptance (1a)

- A scene listing `seat: "p2"` first still puts P2 in the second viewport; the p1-seated player's prefab drives camera tuning and the `Single` target.
- Explicit `seat: "p1"` listed after a seatless player is not bumped (test); a lone seatless player is p1 with no warning (test).
- `Spawn(.., seat:)` into a filled, `Reserved` or terrain-deferred seat is refused; Despawn-then-Spawn in one action list succeeds (tests).
- `player_index` or `owner_player` in any file loads as a `removed_field` hint naming `seat:` in the CLI for every file kind; the error screen shows it for the project file and the catalogs it loads (prefab, state machine, items), not for scenes, behaviors or dialogues.
- `grep -rn "player_index\|owner_player" docs/*.md assets/projects/` returns only the docs/20 "Removed" callout and the docs/15 hint and `duplicate_player_index` rename rows; every shipped project validates; `cargo check -p ironhold_cli` clean; golden digest unchanged.
- Every new test fails on the pre-change code (mutation check).
- Playtest checklist note: between 1a and 1b a prefab's keys still come from the prefab, so `player_p2` at `seat: "p1"` gives p1 the arrow keys (accepted interim state).

## S1b-1b: input config (detailed plan: `planning/features/done/player_seat_s1b1b.md`; this outline is kept for context)

Project `seat_inputs:` (`ProjectConfig`, `schema/project.rs` ~l.195-224, resource inserted in `project_loader.rs`), the `InputMapDef` shape minus `controls`; `gamepad:` 1-based default = seat number, `None` opts out; resolved `InputMap.gamepad_index` 0-based filled from it (Decision 2); `PrefabComponents.controls: ControlScheme` (default `ThirdPerson`, Decision 20); the implicit p1 uses the p1 entry. **Pulled in from 1c (Decision 9):** `JoinPlayer` reads the slot's `seat_inputs:` entry, p3/p4 entries added (IJKL area, numpad), a joiner ignores `gamepad:`. `seats_share_key` and `unknown_seat_ref` keep counting `join_prefab_keys` slots until 1c. Removed-field hints for prefab `inputs` fields; the `local_coop_demo` prefab collapse (about 25 prefabs to those that really differ; names after what they are, not a seat number); migrate `3rd_person_game_demo`, `camera_modes`, `entity_logic_demo`, `first_person_starter`, `local_coop_demo` and a commented example in `blank_project`; checks `seat_unconfigured`, `duplicate_gamepad`, `seats_share_key`, `join_key_collides_with_seat`, re-pointed input checks (`invalid_key`, `gamepad_key_without_gamepad_index`, `empty_key_binding`, `duplicate_input_key`, `controls_camera_mismatch`, `movement_key_slot_collision`, `same_player_gamepad_duplicate_key`); `query bindings`; docs line for the pad-1 default; real-pad playtest if a pad is available (backlog item).

## S1b-1c: open seats (outline)

Scene `seats:` with `starts_empty: true` entries (prefab, optional `spawn_point`, default `player_{n}_start`); `join_prefab_keys` removed; `JoinPlayer` reads the seat entries; `coop.player_joined:{n}`; an explicit `gamepad:` on a `starts_empty` entry is **ignored at runtime with a `validate` warning**; checks `starts_empty_seat_without_prefab`, `seat_spawn_point_missing`, `seat_prefab_not_player`, `starts_empty_needs_grid`, `starts_empty_unjoinable`; `local_coop_demo` room8; about 11 join fixtures rewritten; docs "hot join".

## Backlog candidates raised by the review (log at step 10 of 1a, not S1b-1 work)

Logic/behavior/dialogue parse errors on the failure screen; `seat: All` for camera actions (removes the ActionBar-vs-camera default asymmetry); a `{seat}` token and `{actor}` references in actions; per-scene `unknown_seat_ref` following `LoadScene` reachability; viewport staying tied to the seat after a hot leave (S2); a `removed_field_hint` table typed by file kind; session device binding with seats and occupants persisting across scenes (Decision 4).

## Tasks

- [x] Confirmation plan-review of revision 2 (Ready, 2026-12-12)
- [x] S1b-1a: `/ship-feature` (own run; Done 2026-12-13)
- [x] S1b-1b: detailed plan written (`done/player_seat_s1b1b.md`, Draft 2026-12-13)
- [x] S1b-1b: plan-review (Ready 2026-12-13), `/ship-feature` (Done 2026-12-16)
- [x] S1b-1c: detailed plan written (`done/player_seat_s1b1c.md`), plan-review (Ready 2026-12-17), `/ship-feature` (Done 2026-12-18)
- [x] Log the backlog candidates above (logged with each phase's follow-ups)

## Open questions

None. Decisions 1-9 answered by Frank on 2026-12-12.

## Acceptance criteria

See S1b-1a above; 1b and 1c get theirs when their detailed plans are written. After 1c: no `player_index`, `owner_player`, `join_prefab_keys` or prefab `inputs` field remains anywhere, every project validates, and the whole batch passes the full test loop.
