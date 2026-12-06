---
name: player-index-identity-facts
description: R2 plan-review facts (2026-12-06) - how PlayerIndex is assigned (hot-join = slot count, not lowest free seat), the query-order `.find(is_primary_player)` sites, pick_primary_player already encodes (index, id), PlayerIndex is a per-machine seat
metadata:
  type: project
---

Verified at `7e8acf1` (2026-12-06) reviewing `planning/features/co_op_ties_by_player_index.md`:

- **Hot-join index** (`action_executor.rs` `Action::JoinPlayer`, ~l.1590/1684): `next_slot = ActiveSplitSlotCount + queued is_hot_join`,
  then `player_config.player_index = next_slot` (overrides the prefab's value). `ActiveSplitSlotCount` at load = number of scene players
  (`entity_spawner.rs` ~l.930), NOT max index + 1, so authored non-contiguous indices (0 and 2) make a joiner collide with a live player.
  Hot-leave v2 (`local_coop_hot_join_leave.md`, unshipped) already planned "lowest free seat among live + queued".
- The hot-join drain uses `slot = player_config.player_index` for `SplitViewportSlot`/`Camera.order` (`entity_spawner.rs` ~l.398),
  but scene-load cameras use `SplitViewportSlot(i)` (~l.902). A lowest-free-seat join must take the slot from `ActiveSplitSlotCount`
  at drain time instead, or two cameras end up sharing a slot. That one line is the whole seat/slot split v2 asked for, without leave.
- `Action::Spawn` of a player prefab keeps the authored `player_index` (duplicates possible). Duplicate checks: scene-load `warn!` only for
  2+ index 0 (`entity_spawner.rs` ~l.746); `validate --strict` `duplicate_player_index` is `entities:`-only.
- **Query-order player pickers** (tie among duplicate indices = query order): `targeting.rs` ~252 (click acting player, capture),
  executor `SetTarget`/`ClearTarget` (~980/1007), JoinPlayer spawn-point fallback (~1667), `resolve_player_entity_by_index` (~1734,
  CameraShake/SetCameraMode owner), `gamepad_bind_system` stable `sort_by_key(index)` over query order (`input.rs` ~266).
- `item_txn::pick_primary_player` already = `min_by_key((idx.unwrap_or(0), id))`: the same rule a new `ordering::cmp_player` would encode;
  consolidate rather than duplicate.
- **PlayerIndex is a local seat** (HUD "P{n}", ring `RenderLayers`, gamepad seed, action-bar owner), not a session-global identity; every
  machine's local P1 would be 0 under networking (`PlayerOwnership::Remote` reserved). A tie key for networking needs a session player slot.
- My end-state recommendation (2026-12-06, not yet decided by Frank): split into `PlayerSlot` (sim identity: session-wide, unique,
  assigned by the session authority, used as the tie key, action-bar owner, attacker token, label colour) and `LocalSeat` (one
  machine only: viewport, gamepad, ring layer, HUD position). The authored index moves from the prefab to the scene entity, or is
  auto-assigned in entity order. A persistent account id maps to a slot in a session resource; it is never the sim key.
- Stale doc comments: `npc.rs` l.11/198/261 say `npc_hit_relay_system` runs in Update; it is `FixedUpdate` `PostExecute` (`lib.rs:411`).
- D5 note: a two-App scenario for a semantic tie-key change passes before AND after (D4 already deterministic); it needs an in-A-run
  outcome assertion that fails pre-change.

**R2 code review (2026-12-06, branch on `c30953d`):**
- Plan's exclusion "`action_bar`/`owns_slot` (a yes/no per player)" was WRONG (I missed it in plan review too): `owns_slot` is a
  predicate, but `action_bar_input_system` (~l.306) and the cooldown-overlay system (~l.554) call it inside `players.iter().find(..)`,
  a query-order picker deciding whose stats/target/gamepad a slot uses. Lesson: when a plan excludes a "predicate", grep its call
  sites for `.find(`/`.next()` wrappers.
- Two "primary player" definitions coexist: `item_txn::pick_primary_player` = lowest index overall (P2 if no P1); executor
  `primary_player_entity` = exactly index 0 (None if no P1). And `is_primary_player` (CurrentTarget mirror flag) is true for EVERY
  index-0 player, so duplicate index 0 still mirrors last-writer-wins.
- `SceneStateParams` has ~47 fields (derive SystemParam has no 16 limit here) and already had `primary_players: Query<(&SpawnId,
  Option<&PlayerIndex>), With<CharacterController>>`; R2 added a near-duplicate `player_spawn_ids`.
- Camera slot now = `ActiveSplitSlotCount` at drain (executor -> drain in the same FixedUpdate chain, FIFO, so contiguous).

Related: [[d4-spawnid-tiebreak-facts]], [[d5-two-app-harness-facts]], [[player-marker-gap]], [[determinism-networking]]
