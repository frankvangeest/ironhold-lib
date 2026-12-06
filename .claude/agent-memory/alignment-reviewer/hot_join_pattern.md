---
name: hot-join-pattern
description: Action::JoinPlayer hot-join touchpoints; R2 (2026-12-06) lowest-free player_index seat vs contiguous camera slot split; validate twin gaps
metadata:
  type: project
---

`Action::JoinPlayer` (no payload) grows an already-`Grid`-split local-coop scene live, up to
`MAX_SPLIT_PLAYERS` (4). Grid-only, GLB-players-only, join-only. See
`planning/features/local_coop_hot_join_leave.md`. Related: [[local_coop_pattern]],
[[spawnid-tiebreak-pattern]], [[gamepad_hot_join_pattern]], [[render_layers_reserved_scheme]].

**Touchpoints:** `schema/actions.rs` variant; `schema/scene_v2.rs` `join_prefab_keys: Vec<Option<String>>`
(indexed by player_index = seat); `action_executor.rs` JoinPlayer arm (pushes `QueuedSpawn{is_hot_join}`,
NOT ActionQueue - pipeline-correct); `entity_spawner.rs` drain `is_hot_join` branch +
`spawn_split_camera_for_player`; cli `query.rs` arm; trigger = `scene_key_bindings` -> `ui.button_pressed:{t}` -> rule.

**R2 (feature/co_op_ties_by_player_index, reviewed 2026-12-06):** two numbers now, keep them apart:
- seat = `player_index` = `runtime::ordering::lowest_free_index` over live players + every queued
  `player_config` (Action::Spawn players too). Keys `join_prefab_keys[seat]`, `player_{seat+1}_start`
  (the old 0-based/1-based footgun is fixed, `+1` in code), P-label, colour, ring layer (`ring_layer_for_player(player_index)`).
- camera slot = contiguous `ActiveSplitSlotCount` in the drain -> `SplitViewportSlot`, `Camera.order`.
- `coop.lobby_full` is keyed on camera slot count, not seats; no event tells RON which seat a joiner took
  (redesign candidate: `coop.player_joined:{n}`).
- Ties between players: `cmp_player`/`pick_player` (index, then SpawnId), accessor `player::player_slot`.

**Validate twin state after R2:** `duplicate_player_index` exists but is `--strict` + `entities:`-only
(validate.rs ~4732); its comment still says `= next_slot`. `join_prefab_keys` walk (~1976) validates
every entry < MAX, including dead entries at seats an `entities:` player holds (possible false-positive
spawn-point error) and does not flag a gap seat with no entry. Both logged in backlog ~224 (S1 seat redesign).
