# Feature: Co-op ties go to the lowest `player_index`, and a joiner takes the lowest free one (D4 redesign R2)

_Status: Done 2026-12-06 (`6333129`)_
_Planned at: `7e8acf1` (2026-12-06)_

## What

When two players are the same distance from a monster, or from the monster a player just hit, the engine picks one by the player's number (**`player_index`**, P1 before P2), not by the string order of the player's `SpawnId`. A designer sees "player 1 wins ties" in every co-op scene, whatever ids the players have, including hot-joined ones. A hot-joined player takes the **lowest free** `player_index` (its "seat"), so the engine never creates two players with the same number.

## Why

D4 made every simulation tie deterministic by `SpawnId`. For players that has a hidden catch: a hot-joined player's id is `{prefab_key}_{counter}` (undocumented, R3), and string order puts `player_10` before `player_2`. So "who a zombie chases on a tie" depends on how many players joined before. `player_index` is already the designer-facing identity of a player (split-screen "P{n}" label, colour, action-bar owner), so it is the right tie key. It removes the dependence on the spawn counter. It is not the networking answer: `PlayerIndex` is a local seat (HUD label, ring layer, gamepad seed, action-bar owner), so every machine's local P1 is index 0; networking needs a session-wide player slot (see "Long-term direction"). The helpers therefore take a plain `u32` read through one accessor, so the key can be swapped later. A real inversion in the shipped demos needs one join prefab reused across slots (`player_10` vs `player_2`) or a join-prefab key that sorts before the scene ids; `local_coop_demo` `room8` has id order and index order in agreement today.

Today a hot join computes its index as the live split-slot count plus queued joins (`action_executor.rs` ~l.1590, ~l.1684). So authored indices 0 and 2 plus one joiner give two players index 2 (same P-label, colour, ring layer; the action bar picks one by query order), and hot-leave (`local_coop_hot_join_leave.md` v2) would duplicate indices after any leave. Lowest-free-index fixes both, and is the seat/slot split v2 needs anyway.

## Sites (grep of `cmp_dist_then_id`/`cmp_id` over players, 2026-12-06)

| # | Site | Today | After |
|---|---|---|---|
| 1 | `npc.rs` `find_nearest_visible_player` (~l.160): the player a monster detects | `(distance, SpawnId)` | `(distance, player_index, SpawnId)` |
| 2 | `npc.rs` `nearest_player_pos` (~l.183): the player an `entity.attacked:{id}` is attributed to (`None` NPC position: lowest id wins) | `(distance, SpawnId)` / `SpawnId` | `(distance, player_index, SpawnId)` / `(player_index, SpawnId)` |
| 3 | `interactable.rs` (~l.84): the order the pressing players are visited, which is the order their `entity.interacted:`/`player.attack_missed` events are written | `SpawnId` | `(player_index, SpawnId)` |

**Query-order pickers** (plan-review): these choose a player by index with `.find(...)` in query order, so two players sharing an index fall back to query order: `targeting.rs` ~l.252 (`click_select_capture_system`, feeds `SimInput`), `action_executor.rs` ~l.980/~l.1007 (`SetTarget`/`ClearTarget`), ~l.1667 (`JoinPlayer` fallback placement), ~l.1734 (`resolve_player_entity_by_index`, `owner_player`), `input.rs` ~l.266 (`gamepad_bind_system`, a stable sort over query order). `item_txn::pick_primary_player` (l.185) already is `min_by_key((idx.unwrap_or(0), id))`; it becomes a caller of the new helper. Left out on purpose: `stats.rs`, `entity_fsm_interpreter.rs`, collectible, trigger_zone, despawn_timer, `entity_spawner.rs:625` (mixed players and non-players by id), the Tab/click/aim candidate lists (targets, not players), `action_bar`/`owns_slot` (a yes/no per player), `camera_priority_key`.

## Approach

Two commits on the branch: **(1) the tie-break**, **(2) the join identity**.

**Commit 1: tie-break.**
- `runtime::ordering::cmp_player(slot_a: u32, id_a, slot_b: u32, id_b)` and `cmp_dist_then_player`, next to `cmp_id`, plus `pick_player` (minimum by `cmp_player`) and an "index == n, ties by id" variant. Doc comments say "the player's session slot, today `player_index`". The `SpawnId` compare is a last-resort guard so the order stays total (two authored players may share an index).
- One accessor, `player::player_slot(Option<&PlayerIndex>) -> u32` (missing counts as 0, same as `is_primary_player`); every site and picker reads the key through it. No `PlayerSlot` component yet (it would only duplicate `PlayerIndex`).
- Sites 1-3 and the five pickers take `Option<&PlayerIndex>` (never a required component: a test-built player without it must still be found); `pick_primary_player` calls the helper.
- No schema, RON or CLI change.

**Commit 2: join identity.**
- `Action::JoinPlayer` takes the **lowest free `player_index`** among live players (`scene_state.player_targets` already carries `Option<&PlayerIndex>`, so no new executor parameter) and queued ones (every `pending_spawns` entry that carries a `player_config`, `Action::Spawn` players too). The index keys `join_prefab_keys[index]` and `player_{index+1}_start` (identical to today in contiguous scenes). A join is refused when there is no `join_prefab_keys` entry for that index (as today) or the index would reach `MAX_SPLIT_PLAYERS`.
- The camera slot and `Camera.order` of a joiner come from the contiguous viewport counter in the drain (`entity_spawner.rs` ~l.398: `slot = active_split_slot_count.unwrap_or(0)` before it increments), no longer from `player_config.player_index`. Grid layout and `Camera.order` stay as today.
- Warnings: scene load warns on **any** duplicate `player_index` (today only 2+ at index 0, `entity_spawner.rs` ~l.746); `Action::Spawn` of a player prefab whose authored index is already live **warns and keeps the authored index** (character select and deliberate spawns are intentional).
- Re-confirm by grep over `assets/projects/*/scenes/*.scene.ron` that every scene with `join_prefab_keys` (only `local_coop_demo` `room8` expected) has contiguous authored indices `0..n-1`, so no shipped project changes behaviour.
- `validate` is unchanged in R2 (a join prefab's authored `player_index` is overwritten at join, so checking it would give false positives; gaps are legal now).

## Tasks

- [ ] **Commit 1.** `cmp_player`, `cmp_dist_then_player`, `pick_player` in `runtime/ordering.rs` (pure; map `None` to 0 first, never compare `Option<u32>` directly: `None < Some(0)`); doc comment says callers filter non-finite distances. Unit tests: index first, `None` vs `Some(0)` falls through to the id, shared index falls back to id, `player_10`/`player_2` with indices 1 and 0
- [ ] `player_slot` accessor; sites 1 and 2 in `npc.rs`; site 3 in `interactable.rs`. Fix the stale "runs in Update" comments on `npc_hit_relay_system` (`npc.rs` l.11, ~198, ~261: it runs in `FixedUpdate` `PostExecute`) and the D4 comment in `interactable.rs` l.79
- [ ] Route the five pickers and `pick_primary_player` through `pick_player`
- [ ] Direct tests in `npc_tests.rs` (equal distance, ids that sort the opposite way to the indices; detection and attribution; the no-NPC-position case), an `interactable` order test, one per picker routed
- [ ] D5 scenario in `tests/two_app_determinism_tests.rs`, written to be able to fail: give the hand-built players (`with_player`, the `player_02` spawns) an explicit `PlayerIndex`; in the unperturbed run assert the outcome in index terms (index 0 wins although its id sorts after the other's; message says "vacuous otherwise"), then `check_ties`. The harness cannot run a real `Action::JoinPlayer` (needs a Grid split and a GLB), so "hot-joined" means hand-built players with join-shaped ids. Update the message and intent of `s2_two_players_interact_on_one_tick_each_with_their_own_chest` ("player-id order")
- [ ] **Commit 2.** Lowest-free-index `JoinPlayer`, the camera slot from the counter in the drain, the `MAX_SPLIT_PLAYERS` guard, the two warnings. Tests in `local_coop_tests.rs` (next to the existing join tests, ~l.1422 onward): authored 0 and 2 then a join gives index 1 and camera slot 2; two joins in one frame get distinct indices and slots; a queued `Action::Spawn` player's index counts as taken; a join is refused when the index would reach `MAX_SPLIT_PLAYERS`; the existing join tests pass unchanged; a duplicate authored index warns
- [ ] Every new test fails on the pre-change code (mutation check, as in D4)
- [ ] Docs, scoped honestly to "these cases" (not "players tie by `player_index`" in general): `docs/30_runtime_events_and_logic.md` l.110 (`entity.attacked`, spells out `player_10`/`player_2`), "When two things tie", l.495, l.505-506 ("in player id order"); `docs/20_data_formats.md` `player_index` row (~l.2094: call it the player's seat, P1..P4; a joiner takes the lowest free one; add monster detection, `entity.attacked` attribution, interact order), `join_prefab_keys` row (~l.178) and hot join steps (~l.3236-3275: step 1 "lowest free seat that has an entry", steps 3/4 keyed by the seat, step 5's override "takes a seat", drop "scene players occupy the low slots", step 3's "a join prefab whose name sorts before `player_01` would win every tie"), `own_viewport_only` note (~l.2973-2986: joins can no longer duplicate), the P{n} label note (~l.3410: the P-number is the seat, the quadrant is layout); `docs/dev/40_determinism_and_networking.md` l.155-156; `docs/dev/gamepad-routing.md` if it mentions the slot; `crates/ironhold_core/src/CLAUDE.md` ("Deterministic iteration order": name `cmp_player`); `capabilities/CLAUDE.md` "Ties go to the id that sorts first (D4)". Wording uses `player_index` and "P1 before P2", never `PlayerIndex` or "id order" for players
- [ ] Mark the seat/slot split done in `local_coop_hot_join_leave.md` v2
- [ ] `cargo check -p ironhold_cli`

## Playtest (step 8 mapping)

An exact-distance tie cannot be produced in the browser. Acceptance is by `npc_tests`, the D5 harness and `local_coop_tests`. Step 9 is a smoke of `local_coop_demo` (`room8`: press the join key for P3 and P4 at runtime, positions, labels and colours as before; monsters still chase) only.

## Decisions (Frank, 2026-12-06)

1. **Tie key for players: A.** `(player_index, SpawnId)`, a missing index as 0.
2. **Interact visiting order (site 3): A,** included.
3. **Shared `player_index`: C.** Lowest free index on join, the camera slot split from the index, duplicate warnings; the end-state direction and staged path below are logged as the next backlog items. **3a:** `Action::Spawn` of a player prefab with an already-live index warns and keeps the authored index. The joiner rule stays "lowest free, refused if that index has no `join_prefab_keys` entry".
4. **Query-order pickers: A.** Included via `pick_player`.

## Long-term direction (backlog, not this feature; plan-review round 3, architect and UX reviewer agree on the shape)

Designers keep **one** concept, the player number (P1..P4). The engine separates what is per machine (viewport position, gamepad binding, ring `RenderLayers`, HUD corner: `LocalSeat`) from what is per session (a unique `PlayerSlot`: tie key, action-bar owner, per-player `{target}`, attacker tokens, per-player stats and inventory, label text and colour). An opaque account id is rejected as the sim key (kept only as a slot-to-account mapping in the session layer). The designer-facing RON shape (a scene-level `seats:` table with `prefab`, `spawn_point`, `inputs`, `gamepad`, `joinable`; numbering from 1; `p1`..`p4` aliases; a `{player}` actor token; `seat:` replacing `owner_player`) is settled in the seat redesign, not now: R2 does not rename `player_index` (that would migrate twice).

Staged path:
1. **S1 seat redesign:** `PlayerIndex` becomes `PlayerSlot`, add `LocalSeat`; the `seats:` table, numbering from 1, `p1`..`p4` aliases; `validate`: `duplicate_seat` as an error, `seat_out_of_range`, `unknown_seat_ref`, `joinable_seat_without_prefab`, `seat_spawn_point_missing`; migrate `local_coop_demo` (about 20 player prefabs collapse); docs/20 "Players and seats" section, docs/15 rows.
2. After S1: **S2** hot-leave v2 (frees a seat; renumbers viewports only); **S3** R3 (player `SpawnId` derived from the seat); **S4** R-E/R6 (`{player}` actor token on `entity.attacked`, interact, intent, pickup; seat-named stat events; the nearest-player guess goes away); **S5** one primary-player definition (R-D: lowest occupied seat); **S6** `SimInput` and the replay command stream keyed by slot; **S7** per-slot inventory and per-player stat ownership.
3. **Networking:** the host assigns slots in its join command, `PlayerOwnership` per slot, a session resource maps slot to lobby member or account, `LocalSeat` only on Local players.
4. R-C (one entity-order rule everywhere: stat events, player behaviours, action-bar owner on a shared index) falls out of S1.
5. Validate follow-ups for R2 itself if S1 is far off: `duplicate_player_index` as a default error after a `validate --strict` sweep of every project; a `join_seat_without_prefab` warning.

## Acceptance criteria

- Every new test fails on the pre-change code.
- Two players equidistant from a monster whose ids sort `player_10` < `player_2`, with `player_index` 0 on `player_2` and 1 on `player_10`: the monster detects and targets index 0, and `entity.attacked` attributes to index 0, in both spawn orders.
- Players without a `PlayerIndex` behave as index 0; two with equal indices still tie-break by `SpawnId`.
- The D5 harness record is identical across the two `App`s for the scenario.
- A scene with authored indices 0 and 2 plus a hot join gives the joiner index 1 and camera slot 2; no two live players share an index after any join sequence the tests drive.
- No shipped project changes behaviour (grep confirms contiguous indices wherever `join_prefab_keys` is used).
- `cargo check -p ironhold_cli` clean; the full one-file-at-a-time test loop green.

## Results (2026-12-06)

- Shipped as planned: `cmp_player`/`pick_player`/`lowest_free_index` in `runtime/ordering.rs`; monster detection, `entity.attacked` attribution, interact order and the query-order pickers tie by `(player_index, SpawnId)`; `JoinPlayer` takes the lowest free index, the camera slot comes from the viewport counter; duplicate-index warnings.
- Every new test fails on the old code (the gamepad "lower index before lower id" case is a regression guard that also passes on old code, logged in the R2 follow-ups). 13 of 13 mutations are killed. Full one-file-at-a-time loop and `cargo check -p ironhold_cli` green.
- Playtest (Frank, `local_coop_demo` room8): joins of P3 and P4, labels, colours, cap refusal, no console errors. Room8 has no monsters or action bar, and no project combines those with hot join; logged as "Play modes in the 3rd person demo".
- Follow-ups: backlog "R2 follow-ups (logged 2026-12-06 from the R2 code review)" and "Player seat redesign and its stages".
