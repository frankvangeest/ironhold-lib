# Feature: Player seat redesign, S1b-1 (seats and input config), three phases

_Status: Draft (awaiting plan-review; Frank answered Decisions 1-5 on 2026-12-12)_
_Planned at: `d3d8696` (2026-12-12)_

Master plan: `planning/features/player_seat_redesign_s1.md` (Decisions 1-22 stay in force; this file refines its S1b-1 task and answers its S1b-1 text items). S1a, S1b-0 and S1b-2 are shipped.

## Phases

| Phase | Backlog item | Status | Completed |
|---|---|---|---|
| S1b-1a | Seat identity: `SeatRef`, `seat:` on entities, `Spawn`, `ActionBar`, `CameraShake`, `SetCameraMode` | Queued | — |
| S1b-1b | Seat input config: project `seat_inputs:`, `components.controls`, `gamepad:` default | Queued | — |
| S1b-1c | Open seats: scene `seats:` (`starts_empty`), `coop.player_joined`, `join_prefab_keys` removed | Queued | — |

All three ship to `integration` before anything goes to `main` (Frank: nothing on `main` until the fixed-tick batch is done). Each phase keeps every project under `assets/projects/` valid and migrated; no compat shim between phases.

## What

A designer names a seat ("p1" to "p4") instead of a number: `seat:` replaces `player_index` and `owner_player`; keys and controller per seat live once in the project (`seat_inputs:`) instead of on every player prefab; extra co-op seats that fill by hot join are declared on the scene (`seats:`), replacing `join_prefab_keys`.

## Why

S1a gave the engine a stable internal identity (`PlayerSlot`, `LocalSeat`, `PlayerSlots`); S1b-2 moved the camera layout to the scene. What remains is the designer surface, where `local_coop_demo` has about 25 player prefabs that differ only in keys and layout. Estimated size is 3-4 times S1b-2 (about 450-550 test-line edits, 57 fixture files, about 25 docs passages), so it is split by dependency: keys per seat need a seat identity first, and open seats need both.

## Decisions (Frank, 2026-12-12: accepted every recommendation)

1. **Three phases** (a identity, b input config, c open seats), each with its own plan review, `/ship-feature` run and playtest.
2. **Resolved `InputMap.gamepad_index: Option<usize>` (0-based) stays on the runtime type**, filled from the seat's 1-based `gamepad:`. RON loses `gamepad_index`; the binder and tests change little.
3. **A scene player without `seat:` keeps the runtime fallback** (lowest free slot, with a warning; never a crash). `validate` reports `duplicate_seat` when two players have none.
4. **Decision 4's session device-binding resource is not built in S1b-1.** It is logged with "seats and occupants persisting across scenes" (backlog). Reason: hot-joined players do not survive a Replace load today, and a pad `Entity` goes stale on reconnect. This supersedes S1b-1 text item (2) of the master plan.
5. **Viewports follow seat order** (p1 left or top), not `entities:` order. Today order is entity order (`entity_spawner.rs` ~l.886, ~l.936-941).

Smaller points: **no `schema_version` bump** (`deny_unknown_fields` plus the hints make each removal loud; Frank may ask for a bump); the `gamepad:` default flips every single-player project to a pad-1 seed (S1b-1b): docs line plus `gamepad: None` in the "no pad" regression tests.

## Current state (explorer fact sheet at `d3d8696`)

- `PrefabDef.player_index` (`schema/catalog.rs` ~l.881); `PrefabComponents.inputs: Option<InputMap>` (~l.1407), no `controls` field yet; `InputMapDef` (`schema/player.rs` ~l.448-499, `deny_unknown_fields`).
- `SceneEntityDef` (`schema/scene_v2.rs` ~l.408-421) has no seat; `ActionBarDef.owner_player` (~l.1513); `Action::CameraShake`/`SetCameraMode` `owner_player` (`actions.rs` ~l.344-361); `Action::Spawn` (~l.46-58).
- `assemble_player_config` (`entity_spawner.rs` ~l.1735) has 4 callers (`scene_loader.rs` ~l.394, ~l.779; `action_executor.rs` ~l.305, ~l.1685). `first = player_configs.first()` (`entity_spawner.rs` ~l.765) feeds camera tuning (~l.840, ~l.949) and the `Single` target (`entities[0]`, ~l.969).
- Gamepad seed reads at `input.rs` ~l.143, ~l.268, ~l.293. `JoinPlayer` arm `action_executor.rs` ~l.1570-1730 reads `join_prefab_keys`. No `coop.player_joined` exists (only `coop.lobby_full`). No session device-binding resource exists.
- Reference sites: `local_coop_demo` room3 (~l.249, ~l.273), room9 (~l.192, ~l.213), room10 (~l.235, ~l.256), `logic/state_machine.ron` ~l.58-64; `3rd_person_game_demo` has 3 player prefabs (`player_warrior` unreferenced) and 3 `Spawn`s in `state_machine.ron` (~l.95, ~l.137, ~l.147).
- Validate checks to re-point (line ranges in `commands/validate.rs`): ~l.513, 984-1010, 1968-2125, 2585-2790, 4045-4370, 4505-4545, 4823-4870, plus `query.rs` bindings. `removed_field_hint` (shared helper in `load_failure.rs`) knows only split/party today.
- `tools/bin/ironhold.exe` is a local, gitignored cache: rebuild after the schema change (step 6).

## S1b-1a: seat identity (fully detailed)

### Design

1. `SeatRef` newtype in `schema/` (serde from `"p1"`..`"p4"`, `deny_unknown_fields` irrelevant; custom deserialize error: `unknown seat "P2"; write "p1" to "p4"`). `SeatRef::slot() -> PlayerSlot` (p1 = slot 0) and `PlayerSlot::seat_ref()`.
2. `seat: Option<SeatRef>` on `SceneEntityDef` (players), `Action::Spawn`, `ActionBarDef` (replaces `owner_player`; left out = P1 as today), `Action::CameraShake` and `Action::SetCameraMode` (replace `owner_player`; left out = every camera as today).
3. Slot assignment: an entity's `seat:` is the slot it reserves through `PlayerSlots` (all four assignment sites still go through the resource). No `seat:` = today's lowest-free-slot fallback with a warning (Decision 3). `Spawn(.., seat:)` into a filled seat is refused with a warning unless the occupant is mid-despawn (Decision 21); a `Spawn` of a player prefab without `seat:` is p1.
4. Removed: `PrefabDef.player_index`, `owner_player` on the three sites. `removed_field_hint` gets entries for both, naming `seat:` (and the old `player_index` N becoming `"p{N+1}"`).
5. Camera tuning reads from the **p1-seated** player (Decision 18), not `player_configs.first()` (`entity_spawner.rs` ~l.765). `Single` target: the p1 player.
6. Viewport order follows seat order (Decision 5): sort the per-scene player list by slot before assigning viewports (~l.886, ~l.936-941).
7. Prefab `inputs:` and scene `join_prefab_keys` stay for now (1b and 1c own them); a joiner's keys still come from its slot's prefab entry, so `JoinPlayer` is untouched.
8. Determinism: slots already feed `Section::Player`; no digest change expected (a test confirms the golden hash is unchanged). WASM/perf: spawn-time parsing only, no per-frame work (`wasm-perf-reviewer` skipped unless the viewport sort proves per-frame).

### RON

```ron
entities: [ (id: "player_01", prefab: "hero_blue", seat: "p1", ..), (id: "player_02", prefab: "heroine_pink", seat: "p2", ..) ],
// state machine:
Spawn(prefab: "player_male", id: "player_01", spawn_point: "start", seat: "p1"),
ActionBar(.., seat: "p2")
CameraShake(.., seat: "p2")
```

### validate (identity checks only)

`bad_seat_name` (error, from the parse message), `duplicate_seat` (error: `seat "p2" is filled twice in scene "room8" (entity player_02, entity player_03); give each seat one occupant`; also two players without `seat:`), `seat_out_of_range`, `seat_gap` (p1, p3), `unknown_seat_ref` (an `ActionBar`/camera action seat nobody fills; project-wide references checked against any scene), `missing_seat` (reference that needs a seat has none). Re-point `duplicate_player_index` (becomes `duplicate_seat`), `action_slot_item_other_player`, `assignable_slot_other_player`, and the `owner_player` rows in `docs/15_authoring_tools.md`. Fixtures: one failing and one passing fixture per check (`crates/ironhold_cli/tests`).

### Migration

- `local_coop_demo`: `player_index` to `seat:` on every player (about 18-25 prefabs and entities; prefabs stop carrying the number); `owner_player` to `seat:` at room3, room9, room10 and `logic/state_machine.ron` ~l.58-64.
- `3rd_person_game_demo`: the three `Spawn`s get `seat: "p1"` (optional); drop any authored `player_index` on its three player prefabs.
- The other projects with player prefabs author no `player_index`; each is verified and left unchanged (task lines record the check).
- Tests: about 150-200 of the estimated 450-550 test-line edits fall in this phase (the `player_index` ones); the 57 fixture files are touched mainly in 1c.

### Docs

`docs/20_data_formats.md` ("Players and seats" starts here: concept, `seat:`, numbering, the removed fields in a "Removed" callout), the `owner_player` passages (ActionBar, camera actions), `docs/15_authoring_tools.md` rows, `schema/CLAUDE.md`, `runtime/scene_manager/CLAUDE.md`, `docs/dev/player-spawn-sites.md`.

### Acceptance (1a)

- A scene with `seat: "p2"` listed first still puts P2 in the second viewport; the p1-seated player's prefab drives camera tuning.
- `Spawn(.., seat: "p2")` into a filled seat is refused (test); no `seat:` falls back with a warning (test).
- `player_index` and `owner_player` anywhere in a project load as a `removed_field` hint naming `seat:`; every shipped project validates; `cargo check -p ironhold_cli` clean.
- Every new test fails on the pre-change code (mutation check). Golden digest unchanged.

## S1b-1b: input config (outline; detailed plan written after 1a ships)

Project `seat_inputs:` (`ProjectConfig`, `schema/project.rs` ~l.195-224, resource inserted in `project_loader.rs`), the `InputMapDef` shape minus `controls`; `gamepad:` 1-based default = seat number, `None` opts out; resolved `InputMap.gamepad_index` 0-based filled from it (Decision 2); `PrefabComponents.controls: ControlScheme` (default `ThirdPerson`, Decision 20), `removed_field` hints for `inputs` fields on a prefab; the implicit p1 uses the p1 entry; the `local_coop_demo` prefab collapse (about 25 prefabs to those that really differ); migrate five projects (`3rd_person_game_demo`, `camera_modes`, `entity_logic_demo`, `first_person_starter`, `local_coop_demo`) and `blank_project` (commented example); checks `seat_unconfigured`, `duplicate_gamepad`, `seats_share_key`, `join_key_collides_with_seat`, re-pointed input checks (`invalid_key`, `gamepad_key_without_gamepad_index`, `empty_key_binding`, `duplicate_input_key`, `controls_camera_mismatch`, `movement_key_slot_collision`, `same_player_gamepad_duplicate_key`); `query bindings`; docs line for the pad-1 default; real-pad playtest if a pad is available (backlog item).

## S1b-1c: open seats (outline)

Scene `seats:` with `starts_empty: true` entries (prefab, optional `spawn_point`, default `player_{n}_start`); `join_prefab_keys` removed; `JoinPlayer` reads the seat entries; `coop.player_joined:{n}` event; an explicit `gamepad:` on a `starts_empty` entry: **ignored at runtime, with a `validate` warning** (resolves master text item 3; Decision 22 binds only the pad that pressed join); checks `starts_empty_seat_without_prefab`, `seat_spawn_point_missing`, `seat_prefab_not_player`, `starts_empty_needs_grid`, `starts_empty_unjoinable`; `local_coop_demo` room8 with new `target_next` keys; about 11 join fixtures rewritten; docs "hot join".

## Tasks

- [ ] S1b-1a: plan review, then `/ship-feature` (own run)
- [ ] S1b-1b: detailed plan + plan-review, then `/ship-feature`
- [ ] S1b-1c: detailed plan + plan-review, then `/ship-feature`
- [ ] Backlog: log "session device binding with seats and occupants persisting across scenes" (Decision 4)

## Open questions

None. Decisions 1-5 answered by Frank on 2026-12-12. The plan-review may add more.

## Acceptance criteria

See S1b-1a above; 1b and 1c get theirs when their detailed plans are written. After 1c: no `player_index`, `owner_player`, `join_prefab_keys` or prefab `inputs` field remains anywhere, every project validates, and the whole batch passes the full test loop.
