# Feature: Player seat redesign, S1a (internal) and S1b (designer surface)

_Status: Draft revision 3 (plan-review rounds 1 and 2 done 2026-12-07; Frank accepted every recommendation of both rounds the same day; awaiting round 3)_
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
3. **Numbering:** `"p1"`..`"p4"` in RON (one spelling, parsed into a `SeatRef` newtype that rejects anything else), 0-based inside the engine, one `PlayerSlot::label()` owns the `+1`. Controllers are 1-based too: `gamepad: 1` means the 1st connected controller (see Decision 13).
4. **Cross-scene:** spawns start fresh per scene, as today; the seat's device binding is kept in a session resource (a hot-joiner keeps the pad across a Replace load). Carrying occupants and character choice across scenes: backlog item.
5. **Two merges:** S1a then S1b; S1a includes the digest row and the slot-reservation fix.
6. **Reuse the lowest free slot after a leave** (S2 must clear the leaver's delayed events and timers).
7. **The co-op camera layout (`split:`/`party:`) moves to the scene**, inside S1b (split into S1b-1 seats and references, S1b-2 camera layout, if S1b grows too big).
8. **Hot-joiner ids deferred** to S2/S3.
9. **`PlayerSlot` stays an `Option` read in S1a**; "make it required" goes with S5.
10. **Seat table shape:** each entry has an explicit `seat: "p1"`; `starts_empty: true` (not `joinable`); a gap (p1, p3) is an error.

## Decisions (Frank, 2026-12-07, round 2: accepted every recommendation)

11. **Slot reservations: one `PlayerSlots` resource (B)**, reserved or live. One digest line covers reservations, a respawn works by construction, and it has the same shape as the future host-authoritative table. Tests reconcile it against the live players. Released on a Replace load through `reset_scene_bound_queues`.
12. **Two seat fields, two names:** the scene `seats:` lists **open seats only** (`starts_empty: true`, prefab, spawn point); the project-level field is **`seat_inputs:`**. The gap check runs over entity `seat:` values plus the scene's `seats:` entries. S2 can add rejoin entries to the same table.
13. **`gamepad:` defaults to the seat number; `None` opts out.** Meaning: the Nth connected controller, 1-based, in connect order (`sorted_gamepads` by `Entity`, as today). A joiner's captured pad wins over the configured one. Press-order assignment goes to the backlog, tied to P3a-1.
14. **`Spawn(.., seat:)` into a filled seat is refused with a warning**, unless the occupant is mid-despawn or has the same `id`. Keys follow the seat, so "next free slot" would give P1's player P2's keys. `Spawn` without `seat:` on a player prefab means p1.
15. **`interact` and `target_next`:** the migration gives each seat its own `target_next` key; `interact` stays shared (nearest-only makes it safe). `seats_share_key` compares effective keys per (seat, prefab) per scene.
16. **No per-scene input override in S1b** (a project-wide superset works in every room); backlog item.
17. **The `.project.ron` parse hang is fixed first, as an S1b prerequisite** (backlog Bugs: a parse error in `.project.ron` leaves the loading screen forever). The `SeatRef` read error carries the suggestion: write `"p1"`..`"p4"`.
18. **Order inside S1b: S1b-2 (camera layout to the scene) first, then S1b-1 (seats, `seat:`, prefab collapse)**, both in one integration batch before `main`. S1b-1 reads the layout from the p1-seated player, not the first entity.
19. **Camera layout:** `split:` and `party:` are two sibling scene fields, an error when both are set. Camera tuning stays on the prefab in S1; the full collapse needs the backlog redesign "camera tuning off the prefab".

Round-1 contested points resolved by those answers: table-owns-players (UX) vs hybrid (architect) = hybrid; seat config per scene (UX) vs project level (architect) = project level.

## Phases

- **S1a (internal, L), no RON change and no replay-key change (P3a-1 owns that switch).** `PlayerSlot` replaces `PlayerIndex` (the component is removed, not kept beside it) + `LocalSeat`; R2's accessor `player_slot` is renamed to match; slot reservation; the lowest-free rule; one `can_join()`; the digest row; accessor completion. Closes R2 follow-ups (1), (2), (5).
- **S1b (designer, L), a hard break taken once; prerequisite: the `.project.ron` parse-hang fix. S1b-2 ships first (camera layout to the scene), then S1b-1:** project `seat_inputs:`, scene `seats:`, `seat:` on entities, `Spawn` and the three `owner_player` sites, `join_prefab_keys` removed, `gamepad_index` removed from the prefab `inputs`, the camera layout moved to the scene, `validate` checks, migration of every project, docs. Closes R2 follow-ups (3) and (4).

## Current state (verified in round 1 by the architect against the code)

- `PlayerIndex` is read at about 18 `.rs` files; about 10 reads bypass the accessor `player::player_slot`: `owns_slot` (`action_bar.rs` ~l.474), `is_primary_player` (`targeting.rs` ~l.123), the HUD label (`camera.rs` ~l.905), ring colour and layer (`target_indicator.rs` ~l.173, ~l.208), `input.rs` warnings (~l.285, ~l.304), `inventory.rs` ~l.338, `item_actions.rs` ~l.64, and every `PlayerConfig.player_index` read.
- The gamepad seed is `CharacterController.inputs.gamepad_index`, not `PlayerIndex` (`PlayerIndex` only orders pending binders and labels warnings). That seed is the position in the connected pads sorted by `Entity` (`input.rs` `sorted_gamepads`, ~l.290), not press order.
- Slots are assigned in four places: the scene-load collector (`spawn_scene_v2`, `Update`), the terrain-deferred `spawn_player_when_terrain_ready` (`entity_spawner.rs` ~l.635, wall-clock timing), the executor's `Action::Spawn` arm (~l.316), `JoinPlayer` (~l.1611). The camera layout is read from the first player's prefab (`entity_spawner.rs` ~l.801); only about 4-6 prefabs differ in nothing but that layout, about 10 also carry camera tuning (stays on the prefab, Decision 19).
- `sim_digest.rs` does not read a player number (it hashes `PlayerTarget`).
- Hot join works only in a Grid split (`ActiveSplitSlotCount` is `Some`); `coop.lobby_full` fires only at the viewport cap.
- Projects with player prefabs (about 12): `3rd_person_game_demo`, `blank_project`, `camera_modes`, `first_person_starter`, `effect_mayhem_demo`, `entity_logic_demo`, `integration_tests`, `particles_demo`, `primitive_world`, `quick_scene`, `stats_demo`, `local_coop_demo`. `gamepad_index` is authored on prefabs in `3rd_person_game_demo` (3), `entity_logic_demo` (1), `first_person_starter` (1). `3rd_person_game_demo` has no player in `entities:`: its FSM runs `Spawn(prefab: "player_male"|"player_female", id: "player_01", spawn_point: ..)`.
- Site table (slot vs local) and full facts: `.claude/agent-memory/system-architect/player_index_identity_facts.md`.

## Design

### S1a
1. `PlayerSlot(u32)`, 0-based, unique among live players, inserted unconditionally in `spawn_player_entity_core` (where `PlayerIndex` is inserted today). `LocalSeat { local_index: u32, viewport: Option<u32> }` on Local players only: the ring and camera `RenderLayers` key on `local_index` (stable; hot-leave renumbers viewports only), `viewport` is the split slot (`None` for party players, cameraless players past the cap, and an `Action::Spawn` player with its own full-window camera); `SplitViewportSlot` is written from the same value.
2. **Slot reservation (Decision 11):** one `PlayerSlots` resource holds each slot as reserved or live. A slot is decided when a spawn is collected or queued, never when it spawns; a terrain-deferred player (placeholder entity, no `SpawnId`) reserves at scene load; all four assignment sites go through it. A leave frees the lowest slot first. A Replace load clears it in `reset_scene_bound_queues`. Tests reconcile the resource against the live `PlayerSlot` components after every spawn path. Counting despawns still deferred (follow-up 5) lands together with "a duplicate authored index gets the next free slot, with a warning" (otherwise a respawn whose old entity is still despawning would become slot 1 and stop being primary).
3. `can_join()` = scene is Grid-split and the viewport cap is not reached and a free slot has a join entry (follow-up 1: the lowest free slot **that has an entry**). It feeds the guard and `coop.lobby_full` (fires when `can_join()` becomes false after a queued join).
4. All raw reads route through the accessor (or `LocalSeat` for ring layer and viewport). `PlayerSlot::label()` ("P{n+1}") replaces the repeated `+1` (`camera.rs`, `input.rs` x2, `action_executor.rs`).
5. **Digest:** a new `Section::Player` in the Logic lane hashes the live `PlayerSlot` values and the reserved-but-unspawned slots; `LocalSeat` is never hashed (machine-local). A test changes only that field; `DIGEST_FORMAT_VERSION` and the golden hash are bumped together (`runtime/CLAUDE.md`). Verbose rows through `DigestSink` get a matching row.
6. Docs: `docs/dev/player-spawn-sites.md`, the `PlayerIndex` rules in `capabilities/`, `runtime/`, `runtime/scene_manager/` and `schema/CLAUDE.md`, `docs/dev/40_determinism_and_networking.md`.
7. Designer-visible: a duplicate authored `player_index` is now assigned the next free slot with a warning (the warning text is written in the plan at S1a step 1 of tasks).

### S1b: RON surface

Project-level seat input config (the single place where keys and controller live), in `*.project.ron`, field **`seat_inputs:`**:
```ron
seat_inputs: [
  (seat: "p1", inputs: (forward: "KeyW", backward: "KeyS", left: "KeyA", right: "KeyD", jump: "Space"), gamepad: 1),
  (seat: "p2", inputs: (forward: "ArrowUp", backward: "ArrowDown", left: "ArrowLeft", right: "ArrowRight", jump: "Enter"), gamepad: 2),
],
```
(implicit_some house style; `inputs` is the existing `InputMapDef` shape and **all** its fields move here: movement keys, `run_mode`, `target_range`, `target_next`, `gamepad_*`, `strafe_mouse_button`, look keys. `gamepad:` defaults to the seat number, `None` opts out. A prefab keeps only its `controls:` scheme. The implicit p1 (a player without `seat:`) uses the project's p1 entry, so `3rd_person_game_demo` keeps its `target_next` key. No per-scene override in S1b: Decision 16.)

Scene `seats:` table (open seats only, Decision 12):
```ron
split: (orientation: Grid),           // or party: (..); both set = error. Moved from the first player's prefab (Decisions 7, 19)
seats: [
  (seat: "p3", starts_empty: true, prefab: "hero_green", spawn_point: "player_3_start"),
  (seat: "p4", starts_empty: true, prefab: "heroine_red"),   // spawn_point defaults to "player_{n}_start"
],
entities: [ (id: "player_01", prefab: "hero_blue", seat: "p1", ..), (id: "player_02", prefab: "heroine_pink", seat: "p2", ..) ],
```
- `seat: "p2"` replaces `owner_player: 1` on `ActionBar`, `CameraShake`, `SetCameraMode`; a left-out `seat:` keeps today's meaning (ActionBar: P1; camera actions: every camera), stated in one docs sentence.
- A player entity without `seat:` in a scene with no `seats:` is the single-player case (implicit p1, default keys, pad 1): `seats:` stays optional.
- `Spawn(prefab, id, spawn_point, seat: "p1")` is how character select fills a seat (refused when filled, Decision 14; `Spawn` of a player prefab without `seat:` is p1); `join_prefab_keys` is removed in favour of `starts_empty` seats. In a Grid scene a `Spawn(.., seat:)` player gets a full-window camera, as an `Action::Spawn` player does today.
- Filling a `starts_empty` seat fires `coop.player_joined:{n}` (n = the seat number, follow-up 3); `coop.lobby_full` as in S1a.
- The `SeatRef` parse error reads: `unknown seat "P2"; write "p1" to "p4"`.
- Removed fields (hard break, a "Removed" callout in docs/20 mapping old to new): `player_index`, `owner_player`, `join_prefab_keys`, every `InputMapDef` field of a prefab (they move to `seat_inputs:`), `split:`/`party:` on a player prefab.

### validate (new and re-pointed)
Messages (exact texts are written with the checks; shape: what is wrong, where, the fix):
- `duplicate_seat` (error): `seat "p2" is filled twice in scene "room8" (entity player_02, starts-empty entry); give each seat one occupant`.
- `bad_seat_name` (error): `unknown seat "P2"; write "p1" to "p4"`.
- `seat_out_of_range`, `seat_gap` (p1, p3; runs over entity `seat:` values plus the scene's `seats:` entries).
- `unknown_seat_ref` (an `ActionBar`/camera action seat nobody fills; project-wide references checked against any scene), `missing_seat` (a reference that needs a seat has none).
- `starts_empty_seat_without_prefab`, `seat_spawn_point_missing`, `seat_prefab_not_player`, `starts_empty_needs_grid` (hot join is a no-op outside a Grid split), `starts_empty_unjoinable` (no free slot can reach it).
- `seat_unconfigured` (a seat used but absent from `seat_inputs:`), `duplicate_gamepad` (re-pointed `duplicate_gamepad_index`), `seats_share_key` (two seats bind one key; effective keys per (seat, prefab) per scene), `join_key_collides_with_seat` (warn; room8's KeyJ trap), `split_with_one_seat` (strict), `split_and_party_both_set` (error).
- `removed_field` hints: `player_index`, `owner_player`, `join_prefab_keys`, a prefab `inputs` field now in `seat_inputs:`, and `split:`/`party:` on a prefab each name the new place.
- Dropped: `party_binds_look_keys` (look keys act only where a player has their own camera; it would fire forever on `local_coop_demo`).
- Docs/15 rows to re-point (UX reviewer's list, `.claude/agent-memory/ux-gamedesigner-reviewer/project_player_seat_redesign_s1_plan_review.md`): owner_player rows, `invalid_key` source, `gamepad_key_without_gamepad_index`, `missing_player_stat_template`, `duplicate_player_index`, `empty_key_binding`, `duplicate_input_key`, `controls_camera_mismatch`, `camera_mode_nested_split_party`, `unsupported_join_prefab`, `unreachable_join_slot`, `movement_key_slot_collision`, `mouse_button_shared_binding`, `same_player_gamepad_duplicate_key`, `action_slot_item_other_player`, `assignable_slot_other_player`.

### Migration (every project; each gets its own line in the tasks)
- `blank_project` (the `/new-project` template, a designer's first sight of seats): a commented `seat_inputs:` example in `blank_project.project.ron`.
- Single-player projects (`effect_mayhem_demo`, `integration_tests`, `particles_demo`, `primitive_world`, `quick_scene`, `stats_demo`): delete `player_index`; nothing else (`seat_inputs:` is optional).
- `3rd_person_game_demo`: the three `gamepad_index` fields and `target_next` (`KeyT`) move to the p1 `seat_inputs:` entry; the two `Spawn` actions get `seat: "p1"`.
- `camera_modes`, `entity_logic_demo`, `first_person_starter`: move their `InputMapDef` fields (`run_mode`, `target_range`, `gamepad_*`, `strafe_mouse_button`, look keys, `gamepad_index`) to `seat_inputs:`; one migration line each in the tasks.
- `local_coop_demo`: project `seat_inputs:` with per-seat `target_next` keys (`interact` stays shared); the camera layout to each room; `player_p1`/`p2`/`*_split`/`*_grid` collapse to the prefabs that really differ (model, tint, mana); `room8` `starts_empty` seats p3 and p4; `owner_player` to `seat:`.
- Honest count of the collapse: about 4-6 prefabs with only the layout moved; the other ~10 need camera tuning off the prefab (redesign candidate, backlog, not S1).

### Docs (S1b)
docs/20 "Players and seats" (concept, single-player in one line, co-op, hot join, character select via `Spawn(.., seat:)`, ids and numbering, where keys and controllers live, scenes start fresh); scene field table (`seats`, `split`, `party`; `join_prefab_keys` removed); `PrefabDef.player_index` removed; project `seat_inputs:`; the controller meaning (Nth connected pad); the passages that cite `owner_player`/`player_index` (ActionBar, camera actions, gamepad assignment, split screen, `JoinPlayer`); docs/30 tie-break wording; `STATUS.md`; docs/15 rows; RON comments in every migrated project.

## Open questions

All round-2 questions are answered (Decisions 11-19, Frank, 2026-12-07). Round 3 asks only: does revision 3 contradict itself or the code, and are the messages and migration lines complete?

## Acceptance criteria

- No two live players share a `PlayerSlot` after any join, spawn, terrain-deferred or despawn sequence the tests drive (a test per spawn path).
- S1a: every shipped project behaves the same (the tests plus a `local_coop_demo` and `3rd_person_game_demo` smoke); the digest has a `slot` row and the new golden.
- S1b: the parse-hang fix landed first; every project under `assets/projects/` migrated, `cargo check -p ironhold_cli` clean, `validate` has the checks above with fixtures, docs written.
- Every new test fails on the pre-change code (mutation check).

## Tasks (refined after round 3)

- [ ] S1a: `PlayerSlots` resource and reservation at all four sites, `PlayerSlot`/`LocalSeat` (replace `PlayerIndex`), `can_join()`, accessor completion and rename, `Section::Player` digest row, tests per spawn path (mutation-checked), docs; own `/ship-feature` run
- [ ] S1b-0: fix the `.project.ron` parse hang (backlog Bugs) with a failed-load screen
- [ ] S1b-2: camera layout (`split:`/`party:`) to the scene; migrate the layout; own run
- [ ] S1b-1: `seat_inputs:`, scene `seats:`, `seat:` on entities/`Spawn`/the three owner sites, removals, `validate` and fixtures, per-project migration lines (see Migration), docs, `blank_project` example; own run
- [ ] Backlog items: seats persisting across scenes, per-seat cosmetic overrides, camera tuning off the prefab, `InputMap` layout/feel split, required `PlayerSlot` (S5), press-order controller list (tied to P3a-1), per-scene seat key override, `split:` forcing mouse orbit/zoom/rotate off, per-slot logical intents, follow-up 7 test gaps
- [ ] Update the umbrella plan (done: digest line) and backlog

## Playtest (to fill at step 8)

`local_coop_demo` room8 (join P3, P4), rooms 2-11 smoke; `3rd_person_game_demo` solo (character select, `player_01` references).
