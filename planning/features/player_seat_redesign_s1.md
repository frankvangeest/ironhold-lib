# Feature: Player seat redesign, S1a (internal) and S1b (designer surface)

_Status: Draft revision 2 (plan-review round 1 done 2026-12-07; Frank accepted every recommendation the same day; awaiting round 2)_
_Planned at: `3fcd930` (2026-12-07)_
_Part of: `planning/features/beta_0_5_deterministic_replay.md` (phases S1a, S1b; gates P3a-1). Origin: `planning/features/done/co_op_ties_by_player_index.md`, "Long-term direction"._

## What

Today one number, `player_index` (component `PlayerIndex`), does five jobs: the designer's player number (P1..P4), the machine-local viewport/ring layer/HUD corner, the action-bar and camera owner (`owner_player`), the tie key (R2: `cmp_player`) and the hot-join slot. The keys and the controller of a player are authored on every player prefab, and the co-op camera layout (`split:`/`party:`) is read from the first player's prefab. That is why `local_coop_demo` has about 20 player prefabs.

S1 separates three things and gives the designer one concept, the **seat** (P1..P4):

- **`PlayerSlot`**: the unique session-wide player key (tie key, action-bar owner, per-player `{target}`, replay and network key). Never two live players with the same slot.
- **`LocalSeat`**: what is per machine: a stable local index (ring `RenderLayers`, colour) and an optional viewport slot.
- **Seat config** (designer): who controls the seat (keys, controller), kept apart from **what is controlled** (the player prefab and entity).

## Decisions (Frank, 2026-12-07, round 1: accepted every recommendation)

1. **Hybrid (1C).** A `seats:` table describes **seats only**; players stay in `entities:` or come from `Spawn(prefab, seat: "p1")`. Players keep their `id:` (the `"player_01"` contract), yaw, labels and stat overrides.
2. **Keys and controller live in project-level seat config (2C).** The prefab keeps only its `controls:` scheme; layering is seat-written, then the prefab's scheme, then the engine default. `InputMap.gamepad_index` leaves the prefab.
3. **Numbering:** `"p1"`..`"p4"` in RON (one spelling, parsed into a `SeatRef` newtype that rejects anything else), 0-based inside the engine, one `PlayerSlot::label()` owns the `+1`. Controllers are 1-based too (`gamepad: 1` = first pad pressed).
4. **Cross-scene:** spawns start fresh per scene, as today; the seat's device binding is kept in a session resource (a hot-joiner keeps the pad across a Replace load). Carrying occupants and character choice across scenes: backlog item.
5. **Two merges:** S1a then S1b; S1a includes the digest row and the slot-reservation fix.
6. **Reuse the lowest free slot after a leave** (S2 must clear the leaver's delayed events and timers).
7. **The co-op camera layout (`split:`/`party:`) moves to the scene**, inside S1b (split into S1b-1 seats and references, S1b-2 camera layout, if S1b grows too big).
8. **Hot-joiner ids deferred** to S2/S3.
9. **`PlayerSlot` stays an `Option` read in S1a**; "make it required" goes with S5.
10. **Seat table shape:** each entry has an explicit `seat: "p1"`; `starts_empty: true` (not `joinable`); a gap (p1, p3) is an error.

Round-1 contested points resolved by those answers: table-owns-players (UX) vs hybrid (architect) = hybrid; seat config per scene (UX) vs project level (architect) = project level.

## Phases

- **S1a (internal, L), no RON change.** `PlayerSlot` + `LocalSeat`; slot reservation; the lowest-free rule; one `can_join()`; the digest row; accessor completion. Closes R2 follow-ups (1), (2), (5).
- **S1b (designer, L), a hard break taken once:** project-level seat config, scene `seats:`, `seat:` on entities, `Spawn` and the three `owner_player` sites, `join_prefab_keys` removed, `gamepad_index` removed from the prefab `inputs`, the camera layout moved to the scene, `validate` checks, migration of every project, docs. Closes R2 follow-ups (3) and (4).

## Current state (verified in round 1 by the architect against the code)

- `PlayerIndex` is read at about 18 `.rs` files; about 10 reads bypass the accessor `player::player_slot`: `owns_slot` (`action_bar.rs` ~l.474), `is_primary_player` (`targeting.rs` ~l.123), the HUD label (`camera.rs` ~l.905), ring colour and layer (`target_indicator.rs` ~l.173, ~l.208), `input.rs` warnings (~l.285, ~l.304), `inventory.rs` ~l.338, `item_actions.rs` ~l.64, and every `PlayerConfig.player_index` read.
- The gamepad seed is `CharacterController.inputs.gamepad_index`, not `PlayerIndex` (`PlayerIndex` only orders pending binders and labels warnings).
- Slots are assigned in four places: the scene-load collector (`spawn_scene_v2`, `Update`), the terrain-deferred `spawn_player_when_terrain_ready` (`entity_spawner.rs` ~l.635, wall-clock timing), the executor's `Action::Spawn` arm (~l.316), `JoinPlayer` (~l.1611). The camera layout is read from the first player's prefab (`entity_spawner.rs` ~l.801).
- `sim_digest.rs` does not read a player number (it hashes `PlayerTarget`).
- Hot join works only in a Grid split (`ActiveSplitSlotCount` is `Some`); `coop.lobby_full` fires only at the viewport cap.
- Projects with player prefabs (about 12): `3rd_person_game_demo`, `blank_project`, `camera_modes`, `first_person_starter`, `effect_mayhem_demo`, `entity_logic_demo`, `integration_tests`, `particles_demo`, `primitive_world`, `quick_scene`, `stats_demo`, `local_coop_demo`. `gamepad_index` is authored on prefabs in `3rd_person_game_demo` (3), `entity_logic_demo` (1), `first_person_starter` (1). `3rd_person_game_demo` has no player in `entities:`: its FSM runs `Spawn(prefab: "player_male"|"player_female", id: "player_01", spawn_point: ..)`.
- Site table (slot vs local) and full facts: `.claude/agent-memory/system-architect/player_index_identity_facts.md`.

## Design

### S1a
1. `PlayerSlot(u32)`, 0-based, unique among live players, inserted unconditionally in `spawn_player_entity_core` (where `PlayerIndex` is inserted today). `LocalSeat { local_index: u32, viewport: Option<u32> }` on Local players only: the ring and camera `RenderLayers` key on `local_index` (stable; hot-leave renumbers viewports only), `viewport` is the split slot (`None` for party players, cameraless players past the cap, and an `Action::Spawn` player with its own full-window camera); `SplitViewportSlot` is written from the same value.
2. **Slot reservation:** a slot is decided when a spawn is collected or queued, never when it spawns. A terrain-deferred player reserves at scene load. Counting despawns still deferred (follow-up 5) lands together with "a duplicate authored index gets the next free slot, with a warning" (otherwise a respawn whose old entity is still despawning would become slot 1 and stop being primary).
3. `can_join()` = scene is Grid-split and the viewport cap is not reached and a free slot has a join entry (follow-up 1: the lowest free slot **that has an entry**). It feeds the guard and `coop.lobby_full` (fires when `can_join()` becomes false after a queued join).
4. All raw reads route through the accessor (or `LocalSeat` for ring layer and viewport). `PlayerSlot::label()` ("P{n+1}") replaces the repeated `+1` (`camera.rs`, `input.rs` x2, `action_executor.rs`).
5. **Digest:** add a `slot` row to the logic lane (a test that changes only that field), bump `DIGEST_FORMAT_VERSION` and the golden hash together (`runtime/CLAUDE.md`).
6. Docs: `docs/dev/player-spawn-sites.md`, the `PlayerIndex` rules in `capabilities/`, `runtime/`, `runtime/scene_manager/` and `schema/CLAUDE.md`, `docs/dev/40_determinism_and_networking.md`.
7. Designer-visible: a duplicate authored `player_index` is now assigned the next free slot with a warning (the warning text is written in the plan at S1a step 1 of tasks).

### S1b: RON surface

Project-level seat config (the single place where keys and controller live), in `*.project.ron`:
```ron
seats: [
  (seat: "p1", inputs: (forward: "KeyW", backward: "KeyS", left: "KeyA", right: "KeyD", jump: "Space"), gamepad: 1),
  (seat: "p2", inputs: (forward: "ArrowUp", backward: "ArrowDown", left: "ArrowLeft", right: "ArrowRight", jump: "Enter"), gamepad: 2),
],
```
(implicit_some house style; `inputs` is the existing `InputMapDef` shape. A scene or room that needs different keys (party vs look keys) gets a per-scene override in a later step, not S1b: **open question Q2**.)

Scene `seats:` table (seats only):
```ron
split: (orientation: Grid),           // moved from the first player's prefab (Decision 7)
seats: [
  (seat: "p3", starts_empty: true, prefab: "hero_green", spawn_point: "player_3_start"),
  (seat: "p4", starts_empty: true, prefab: "heroine_red"),   // spawn_point defaults to "player_{n}_start"
],
entities: [ (id: "player_01", prefab: "hero_blue", seat: "p1", ..), (id: "player_02", prefab: "heroine_pink", seat: "p2", ..) ],
```
- `seat: "p2"` replaces `owner_player: 1` on `ActionBar`, `CameraShake`, `SetCameraMode`; a left-out `seat:` keeps today's meaning (ActionBar: P1; camera actions: every camera), stated in one docs sentence.
- A player entity without `seat:` in a scene with no `seats:` is the single-player case (implicit p1, default keys, pad 1): `seats:` stays optional.
- `Spawn(prefab, id, spawn_point, seat: "p1")` is how character select fills a seat; `join_prefab_keys` is removed in favour of `starts_empty` seats.
- Removed fields (hard break, a "Removed" callout in docs/20 mapping old to new): `player_index`, `owner_player`, `join_prefab_keys`, the `gamepad_index` field of a prefab's `inputs`, `split:`/`party:` on a player prefab.

### validate (new and re-pointed)
`duplicate_seat` (a seat filled twice by `entities:`, `Spawn` and starts-empty seats; error), `bad_seat_name` (`"P2"`, `"2"`; suggests `"p2"`), `seat_out_of_range`, `seat_gap` (p1, p3), `unknown_seat_ref` (an `ActionBar`/camera action seat nobody fills; project-wide references checked against any scene), `starts_empty_seat_without_prefab`, `seat_spawn_point_missing`, `seat_prefab_not_player`, `starts_empty_needs_grid` (hot join is a no-op outside a Grid split), `seat_unconfigured` (a seat used but absent from the project seat config), `duplicate_gamepad` (re-pointed `duplicate_gamepad_index`), `seats_share_key` (two seats bind one key), `join_key_collides_with_seat` (warn; room8's KeyJ trap), `split_with_one_seat` (strict), `party_binds_look_keys` (a seat's look keys in a `party:` scene). Docs/15 rows to re-point (UX reviewer's list, `.claude/agent-memory/ux-gamedesigner-reviewer/project_player_seat_redesign_s1_plan_review.md`): owner_player rows, `invalid_key` source, `gamepad_key_without_gamepad_index`, `missing_player_stat_template`, `duplicate_player_index`, `empty_key_binding`, `duplicate_input_key`, `controls_camera_mismatch`.

### Migration (every project; each gets its own line in the tasks)
`blank_project` (the `/new-project` template: a designer's first sight of seats), `3rd_person_game_demo`, `camera_modes`, `first_person_starter`, `effect_mayhem_demo`, `entity_logic_demo`, `integration_tests`, `particles_demo`, `primitive_world`, `quick_scene`, `stats_demo` (single-player: delete `gamepad_index`/`player_index`, nothing else if `seats:` is optional) and `local_coop_demo` (project seat config; the camera layout to each room; `player_p1`/`p2`/`*_split`/`*_grid` collapse to the prefabs that really differ: model, tint, mana; `room8` `starts_empty` seats p3 and p4; `owner_player` to `seat:`). Honest count of the collapse: about 10 prefabs with the layout moved, 4 more with seat-level cosmetic overrides (a redesign candidate, not S1).

### Docs (S1b)
docs/20 "Players and seats" (concept, single-player in one line, co-op, hot join, character select via `Spawn(.., seat:)`, ids and numbering, where keys and controllers live, scenes start fresh); scene field table (`seats`, `split`; `join_prefab_keys` removed); `PrefabDef.player_index` removed; `InputMap.gamepad_index` and project `seats:`; the passages that cite `owner_player`/`player_index` (ActionBar, camera actions, gamepad assignment, split screen, `JoinPlayer`); docs/30 tie-break wording; `STATUS.md`; docs/15 rows; RON comments in every migrated project.

## Open questions for round 2

- **Q1.** Is the project-level seat config plus scene `seats:` (starts-empty and join data) a coherent pair, or should starts-empty join data live in project config too?
- **Q2.** Per-scene input override (party rooms must not bind look keys; room-specific key sets): needed in S1b or a later step? What does `local_coop_demo` need to keep working?
- **Q3.** `Spawn(.., seat:)` of a seat that is already filled: warn and keep (R2 3a) or refuse?
- **Q4.** Does `coop_camera` (`split:`/`party:` on the scene) need its own plan section (fields, defaults, interaction with `own_viewport_only`)?
- **Q5.** S1b-1/S1b-2 split: is the layout move separable?

## Acceptance criteria

- No two live players share a `PlayerSlot` after any join, spawn, terrain-deferred or despawn sequence the tests drive (a test per spawn path).
- S1a: every shipped project behaves the same (the tests plus a `local_coop_demo` and `3rd_person_game_demo` smoke); the digest has a `slot` row and the new golden.
- S1b: every project under `assets/projects/` migrated, `cargo check -p ironhold_cli` clean, `validate` has the checks above with fixtures, docs written.
- Every new test fails on the pre-change code (mutation check).

## Tasks (refined after round 2)

- [ ] S1a: slot reservation, `PlayerSlot`/`LocalSeat`, `can_join()`, accessor completion, digest row, tests per spawn path, docs; own `/ship-feature` run
- [ ] S1b-1: project seat config, scene `seats:`, `seat:` on entities/`Spawn`/the three owner sites, removals, `validate`, fixtures; S1b-2: camera layout to the scene; migration lines per project; docs; own run(s)
- [ ] Backlog items: seats persisting across scenes, per-seat cosmetic overrides, camera tuning off the prefab, `InputMap` layout/feel split, required `PlayerSlot` (S5)
- [ ] Update the umbrella plan and backlog

## Playtest (to fill at step 8)

`local_coop_demo` room8 (join P3, P4), rooms 2-11 smoke; `3rd_person_game_demo` solo (character select, `player_01` references).
