# Feature: Player seat redesign, S1a (internal) and S1b (designer surface)

_Status: Needs more design work (plan-review round 1 done 2026-12-07, architect and UX reviewer; Frank's decisions pending; the sections above this line are the unrevised draft)_
_Planned at: `3fcd930` (2026-12-07)_
_Part of: `planning/features/beta_0_5_deterministic_replay.md` (phases S1a, S1b; gates P3a-1). Origin: `planning/features/done/co_op_ties_by_player_index.md`, "Long-term direction"._

## What

Today one number, `player_index` (component `PlayerIndex`), does five jobs: the designer's player number (P1..P4), the machine-local viewport/ring layer/HUD corner/gamepad seed, the action-bar and camera owner (`owner_player`), the tie key (R2: `cmp_player`), and the hot-join slot. R2 put every read behind one accessor (`player::player_slot`) so this split can happen in one place.

S1 separates two things:

- **`PlayerSlot`**: the unique, session-wide player key. Tie key, action-bar owner, per-player `{target}`, replay/network key. Never two live players with the same slot.
- **`LocalSeat`**: what is per machine: viewport position, ring `RenderLayers`, HUD corner, gamepad binding, which keys drive this player.

and gives the designer **one** concept: a scene-level `seats:` table (P1..P4, numbering from 1) that says which prefab sits in each seat, where it spawns, which inputs and gamepad drive it, and whether it can hot-join. About 20 player prefabs in `local_coop_demo` collapse (a prefab per seat per room today, because `player_index`, `gamepad_index` and the keys are baked into the prefab).

## Phases

- **S1a (internal, L):** `PlayerIndex` becomes `PlayerSlot` + `LocalSeat` components behind the existing accessor; the lowest-free rule, one "can another player join?" predicate (R2 follow-ups 1, 2, 5). **No RON change.** The digest, P5 snapshot and P3a-1 only see the accessor.
- **S1b (designer, L):** the `seats:` table, numbering from 1, `p1`..`p4` aliases, `seat:` replacing `owner_player`, the `validate` checks, `local_coop_demo` migration, docs. A hard break of the RON, taken once (0.x, one user: migrate every project and test it).

## Current state (verified by grep 2026-12-07; reviewers to re-verify)

- `PlayerIndex` is read in about 58 places over 18 files in `crates/ironhold_core/src` (action_bar 9, targeting 10, player 7, action_executor 6, camera 3, ...), 656 mentions of the three terms over 65 files incl. tests (`local_coop_tests` 128, `camera_modes_tests` 43, `entity_logic_tests` 46) and `ironhold_cli/src/commands/validate.rs` (54).
- `local_coop_demo` has 23 `player_index` mentions in `prefabs.ron` (`player_p1`, `player_p2`, `*_split`, `*_split_h`, `*_dynamic`, `*_grid` p1..p4, `*_primitive`, `*_split_ring`, `*_camera_switch`), `owner_player` in room3, room9, room10 (action bars, 0/1) and `state_machine.ron` (`SetCameraMode(.., owner_player: 0)`), and `join_prefab_keys: [None, None, "player_p3_grid", "player_p4_grid"]` in room8.
- A prefab's `gamepad_index` and keyboard keys are authored on each player prefab (`inputs`), so a seat's input is not separable from its prefab today.
- `Action::JoinPlayer` takes the lowest free `player_index` (R2) and a joiner's authored index is overwritten; the camera slot comes from the viewport counter in the drain.

## Design

### S1a
1. `PlayerSlot(u32)` (0-based internally, unique among live players, assigned by the spawn drain / `JoinPlayer`), `LocalSeat { viewport: u32, ... }` on Local players only. `player::player_slot(Option<&PlayerSlot>) -> u32` stays the one read path; `LocalSeat` is read only by viewport, ring layer, HUD and gamepad code.
2. A free-slot function replaces `lowest_free_index`: lowest free slot **that has a join entry** (follow-up 1), counting deferred despawns (5), used by `JoinPlayer` and by one predicate `can_join()` that also feeds `coop.lobby_full` (2).
3. Authored duplicates: until S1b, a duplicate authored `player_index` is assigned the next free slot with a warning (so the invariant "unique" holds); S1b makes it a `validate` error.
4. Digest and snapshot: no change (accessor only).

### S1b (RON surface, proposal)
```ron
seats: [
  (prefab: "player", spawn_point: "player_1_start", inputs: Some("wasd"), gamepad: Some(0), joinable: false),
  (prefab: "player", spawn_point: "player_2_start", inputs: Some("arrows"), gamepad: Some(1), joinable: false),
  (prefab: "player", spawn_point: "player_3_start", gamepad: Some(2), joinable: true),
],
```
Seats are numbered from 1 in docs and `p1`..`p4` aliases (`seat: "p2"` replaces `owner_player: 1`). `entities:` no longer lists players; the `seats:` table spawns them. `join_prefab_keys` is replaced by `joinable: true`. New `validate` checks: `duplicate_seat` (error), `seat_out_of_range`, `unknown_seat_ref`, `joinable_seat_without_prefab`, `seat_spawn_point_missing`. `local_coop_demo` is migrated (about 20 prefabs collapse to one or two player prefabs plus the per-room seat tables).

## Decisions for Frank (round 1; options and recommendations to be completed by the reviewers)

1. **Seats table owns players, or players stay in `entities:` with a `seat:` field?** Table: one place, validates well, collapses prefabs; a bigger break and loses per-entity position/rotation fields unless `spawn_point` covers them. `seat:` on an entity: smaller migration, keeps scene entities uniform; seat data (inputs, gamepad) still lives on prefabs. Recommendation: table.
2. **Where do `inputs`/`gamepad` live?** On the seat (per scene) or on the prefab (as today) with the seat overriding? Recommendation: seat, because the keys belong to the seat, not the character.
3. **Numbering from 1 in RON and docs (`p1`..`p4`), 0-based internally?** Recommendation: yes; one off-by-one boundary, tested.
4. **Cross-scene seat persistence:** does P2's seat carry into the next scene on a Replace load, or does each scene's `seats:` start fresh (today's behaviour)? Recommendation: fresh per scene, as today.
5. **Do S1a and S1b ship as two merges or one?** Recommendation: two (S1a is invisible to designers and unblocks review of the log design; S1b is the break).
6. **`PlayerSlot` after hot-leave (S2):** reuse the lowest free slot (matches the lowest-free rule, but a replay must log joins) or never reuse in a session? Recommendation: reuse, joins are logged commands.

## Open questions for the reviewers

- Which of the 58 read sites are viewport/gamepad (LocalSeat) and which are session identity (PlayerSlot)? Produce the table.
- Does `seats:` fit the existing `scene.ready` / spawn-order contract (D4) and the `{new_id}`/id scheme, or does it need a new spawn path?
- What does the single-player case look like (one implicit seat; must `seats:` be required)?
- How is the hot-join camera slot related to `LocalSeat.viewport` now?
- Interaction with the character select flow (`Action::Spawn` of a player prefab).
- Networking: does `LocalSeat` exist only on Local players, and is the shape stable for host-assigned slots?

## Acceptance criteria (draft)

- No two live players share a `PlayerSlot` after any join, spawn or despawn sequence the tests drive.
- S1a: every shipped project behaves the same (tests plus a `local_coop_demo` and `3rd_person_game_demo` smoke).
- S1b: every project under `assets/projects/` migrated; `validate` has the new checks with fixtures; `cargo check -p ironhold_cli` clean; docs 20 "Players and seats" and docs 15 rows written.
- Every new test fails on the pre-change code (mutation check).

## Tasks (to be refined after plan-review)

- [ ] Site table (slot vs seat) for the 58 read sites
- [ ] S1a code + tests, own `/ship-feature` run
- [ ] S1b schema, loader, `validate`, fixtures, `local_coop_demo` migration, docs; own run
- [ ] Update the umbrella plan and backlog

## Playtest (to fill at step 8)

`local_coop_demo` room8 (join P3, P4), rooms 2-11 smoke; `3rd_person_game_demo` solo.

## Plan-review round 1 findings (2026-12-07; not yet folded into the design above)

**Both reviewers: Needs more design work.** S1a is close; S1b is not ready.

S1a blockers (architect):
- Slot assignment happens in four places (scene-load collector, the terrain-deferred `spawn_player_when_terrain_ready`, the executor's `Spawn` arm, `JoinPlayer`), so a slot must be reserved when the spawn is collected or queued, never when it is spawned (a terrain-deferred player depends on wall-clock time otherwise). Deferred-despawn counting (R2 follow-up 5) must land with the "duplicate gets the next free slot" rule.
- The digest does NOT read the player number (it hashes only `PlayerTarget`): S1a adds a `slot` row to the logic lane, a test that changes only that field, and bumps `DIGEST_FORMAT_VERSION` with the golden hash.
- The "one accessor" claim is false: about 10 raw reads remain (`owns_slot`, `is_primary_player`, HUD label, ring colour and layer, `input.rs` warnings, `inventory.rs`, `item_actions.rs`). `PlayerIndex` is not the gamepad seed (`CharacterController.inputs.gamepad_index` is). `LocalSeat` should be `{ local_index, viewport: Option<u32> }` (ring/camera layer on the stable local index; viewport renumbers on hot-leave). One `PlayerSlot::label()` owns the `+1`.
- `can_join()` must also include "scene is Grid-split" and "viewport cap not reached".
- Site table (slot vs seat) and `coop.lobby_full` facts are in the architect's memory file `.claude/agent-memory/system-architect/player_index_identity_facts.md`.

S1b blockers (both):
- The "about 20 prefabs collapse" claim fails unless `split:`/`party:` move from the first player's prefab to the scene (about 10 collapse with that move; 1-3 without).
- A player's `SpawnId` (`"player_01"`, a shared contract in `3rd_person_game_demo` and `stats_demo`) is undefined under `seats:`; yaw, label and stat overrides are lost.
- Character select (`Spawn(prefab, id, spawn_point)` in an FSM) has no path.
- `inputs: "wasd"` names a layout concept that does not exist; `joinable` is ambiguous; a positional list cannot trigger `duplicate_seat`; the RON example breaks `implicit_some` (`ron_lint`).
- Migration scope: player prefabs exist in about 12 projects (incl. `blank_project`, the `/new-project` template), not only `local_coop_demo`.
- Missing `validate` checks and docs/15 rows to re-point are in the UX reviewer's memory file `.claude/agent-memory/ux-gamedesigner-reviewer/project_player_seat_redesign_s1_plan_review.md`.
