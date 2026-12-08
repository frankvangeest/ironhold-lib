---
name: hot-join-pattern
description: Action::JoinPlayer hot-join touchpoints; S1a (2026-12-08) PlayerSlots/can_join/lowest-free-slot-WITH-entry semantics, lobby_full change, stale-doc sites; validate twin gaps
metadata:
  type: project
---

`Action::JoinPlayer` (no payload) grows an already-`Grid`-split local-coop scene live, up to
`MAX_SPLIT_PLAYERS` (4). Grid-only, GLB-players-only, join-only. See
`planning/features/local_coop_hot_join_leave.md`. Related: [[local_coop_pattern]],
[[spawnid-tiebreak-pattern]], [[gamepad_hot_join_pattern]], [[render_layers_reserved_scheme]].

**Touchpoints:** `schema/actions.rs` variant; `schema/scene_v2.rs` `join_prefab_keys: Vec<Option<String>>`
(indexed by slot); `action_executor.rs` JoinPlayer arm (pushes `QueuedSpawn{is_hot_join}`, NOT
ActionQueue - pipeline-correct); `entity_spawner.rs` drain; cli `query.rs` arm; trigger =
`scene_key_bindings` -> `ui.button_pressed:{t}` -> rule.

**S1a (feature/player_seat_s1a, reviewed 2026-12-08):** `PlayerIndex` -> `PlayerSlot` + `LocalSeat`;
`capabilities::player::PlayerSlots` (BTreeMap, Reserved|Live) decides slots at all 4 sites
(`reserve_scene` collector, `reserve_requested` Action::Spawn, `lowest_free_where` JoinPlayer).
`can_join()` (action_executor.rs) = Grid && cap not reached && a free slot WITH a join entry;
lobby_full now fires when that turns false after a join (can be below the viewport cap).
Gaps without an entry are SKIPPED (old docs said "every join stops at that gap").
- Stale-doc trap: docs/20 had 4+ sites saying "lowest free player_index"/"gap is filled"/
  "lobby_full on the join that reaches the cap" (~3247, 3251-3253, 2976, 3412, 4067 action table)
  plus docs/30 ~498 "two players that share a number go to the id"; only item 5 (~3267) updated.
- CLI `duplicate_player_index` message (validate.rs ~4763) still claims identical P-label/ring;
  runtime now remaps -> message must say "gets the next free slot". Comment ~4737 cites a removed warn.
- Designer-facing warns say "slot" (engine term) where RON says `player_index` (until S1b `seat:`).
- lobby_full only evaluated after a join: a Spawn/Despawn that closes/reopens the last joinable
  slot emits nothing; no `coop.lobby_open` (redesign candidate). coop.lobby_full absent from docs/30.
- room8 still never binds coop.lobby_full although SetUiVisible exists (cheap playtest aid).
