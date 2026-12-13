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

**S1 seat-redesign plan-review (2026-12-07, at `3fcd930`):**
- R2's accessor is NOT the only read path: ~10 raw `.0` reads remain (`owns_slot` `i.0 == n`, `is_primary_player`, HUD label `camera.rs` ~905,
  ring colour+layer `target_indicator.rs` ~173/208, `input.rs` warn labels, `inventory.rs` ~338 and `item_actions.rs` ~64 `idx.map(|i| i.0)`), plus every
  `PlayerConfig.player_index` use (ring layers, dup warnings, Spawn/Join). The gamepad SEED is `InputMap.gamepad_index`, not PlayerIndex.
- `sim_digest.rs` does not hash PlayerIndex at all (only `PlayerTarget`): slot is tie-deciding sim state with no digest row.
- Player slot is decided at 4 sites: scene-load collector (`spawn_scene_v2`, Update), terrain-deferred `spawn_player_when_terrain_ready`
  (async terrain, wall-clock timing), executor `Action::Spawn`, executor `JoinPlayer`. Hot join only works in Grid split.
- Split/party layout is read from the FIRST player's prefab `camera` block, so local_coop_demo prefabs differ by layout, not only by index/inputs.
- 3rd_person_game_demo spawns its player by FSM `Spawn(prefab, id: "player_01")` on `scene.ready` (character select): a seats table that owns
  prefabs cannot express it. My recommendation: seat (device: inputs, pad) separate from character (prefab), players reference `seat:`.

**S1 plan-review round 2 (2026-12-07, rev 2 at `80d250a`):**
- Gamepad seed = position in the connected-pad list sorted by `Entity` (`input.rs` `sorted_gamepads`), NOT "first pad pressed";
  the umbrella P3a-1 design also assumes pad order. A plan wording "gamepad: 1 = first pad pressed" is a semantic change.
- Look keys are read only by a per-player `OrbitState` (`entity_spawner.rs` ~1399); `spawn_party_orbit_camera` ignores them, so a
  seat's look keys in a party scene are inert (no per-scene override needed for correctness).
- `spawn_party_orbit_camera(&first_cam, party, ..)` takes offset/radii/zoom/orbit_button from the FIRST player's prefab camera:
  moving `party:` to the scene alone does not remove the first-player dependency. Dynamic split prefabs differ by `max_radius` 15 vs 9,
  party vs split prefabs by orbit_button/zoom/radii, so the local_coop_demo prefab collapse is ~4-6, not ~10, without camera tuning.
- `PendingPlayerConfig` (terrain-deferred) is a component on a placeholder entity with no `SpawnId`: invisible to `lowest_free_index`'s
  scan and to the digest. Digest `pending_spawns` line hashes only spawn ids, not a queued player's slot.
- Umbrella `beta_0_5_deterministic_replay.md` l.68 still says "S1 does not touch the digest code" (stale vs S1 Decision 5).

**S1 plan-review round 3 (2026-12-07, rev 3 at `db94814`):** BF1-BF5 resolved in text and code-consistent. New:
- `reset_scene_bound_queues` runs at BOTH the executor `LoadScene` arm and the Replace teardown; clearing `PlayerSlots` (live+reserved) at the
  arm leaves old live players with no entry during the old-world window ([[scene-load-window-leak]]). Arm: drop reservations only; teardown: clear all.
- Decision 14's "same id" exception: `SpawnRegistry` id reuse orphans the old entity, so a same-id Spawn into a LIVE (not despawning) occupant = 2 live same slot.
- `CameraConfig` gained `deny_unknown_fields` in S1b-2 (feature/camera_layout_to_scene, 2026-12-11): a stale `split:`/`party:` is now a prefab parse error with a hint; before that it was silently ignored.
- `InputMap.gamepad_index` defaults to `None` today; "gamepad defaults to seat number" makes every single-player project bind pad 1.
- `sorted_gamepads` sorts by `Entity::index()` (recyclable), so "connect order" is approximate after a disconnect.

Related: [[d4-spawnid-tiebreak-facts]], [[d5-two-app-harness-facts]], [[player-marker-gap]], [[determinism-networking]]

**S1a code review (2026-12-08, `feature/player_seat_s1a` @ 0ecc5c3):**
- Non-executor player despawns: only the Replace teardown (clears `PlayerSlots`) and tests; `despawn_timer_system` routes through
  `Action::Despawn`. So "freed only at next reconcile" (deviation 6) is unreachable in shipped paths. A second `reconcile` instance before the
  executor would hit `SystemTypeSetAmbiguity` (schedule.rs l.47) — prune inside the executor (e.g. against `SpawnParams.spawned`) instead.
- Digest `Section::Player` hashes the slot SET only, not slot->player mapping; `SlotState::Reserved` carries no spawn id, which is why the
  Despawn arm needs a `player_targets` fallback for a not-yet-reconciled scene player. Redesign candidate: `Reserved(spawn_id)`.
- Ring layer reads `LocalSeat.local_index` (target_indicator) but split-camera `RenderLayers` read `PlayerConfig.slot` (entity_spawner ~804/898/1295):
  two sources, equal only while local_index == slot.
- CLI `duplicate_player_index` message and `owner_player` mirror checks (validate.rs ~2604/2640/4762) still describe/compare the authored request, not
  the resolved slot; docs/20_data_formats.md l.3253/4067 (lobby_full = cap only) went stale.

**S1b-1 plan-review (2026-12-12, `player_seat_s1b1.md` at `dba4098`):**
- One sort point for "viewports follow seat order": `scene_loader.rs` right after `reserve_scene` (~l.862); `player_configs` feeds both the immediate
  and terrain (`PendingPlayerConfig(Vec<PlayerConfig>, layout)`) paths, so sorting there also makes `first`/`entities[0]`/dynamic-split p0,p1 = lowest seat.
- ron 0.11 `struct_variant` sets `NoSuchStructField.outer` = the Action variant name (`CameraShake`), newtype `ActionBar(ActionBarDef)` -> `ActionBarDef`.
  `Action` is embedded in 5 file kinds (state machine, behaviors, dialogues, items, project); CLI kinds are "scene"/"state_machine"/"dialogue"/"project"/field
  names, runtime "state_machine_path". Hints for outer-unique names should not be keyed on file kind.
- `reserve_scene` pass 1 is entity order: a seatless player (request 0) listed before an explicit p1 bumps the explicit one.
- `owner_player` is 0-based like `player_index` (N -> "p{N+1}" for both). CLI fixtures with `player_index`/`owner_player`: ~34 dirs, all break in 1a (PrefabDef deny).
- Rev 2 confirmation (2026-12-12, `1b9270a`): B1-B4 applied. Error screen covers project file + 6 catalogs (incl. items, whose `use.do_actions`
  embed `Action`), not scenes; an outer-keyed hint therefore also shows for items/project, not only prefab catalog + state machine.
  `missing_seat` (2+ players, any seatless) subsumes the seatless cases of `duplicate_seat` -> double report unless one suppresses the other.

**S1b-1a code review (2026-12-12, `feature/player_seat_s1b1a` @ 5f02b6d):** clean boundaries (`MAX_SEATS` in schema, camera aliases it; conversions in
`capabilities/player.rs`); CLI `scene_players` reuses `PlayerSlots::reserve_scene`. Findings: (1) validate's `actions` list has no scene attribution, so the
seatless-`Spawn` half of `missing_seat` is a project-wide cross product at ERROR severity (latent false positive: seatless hub player + seatless Spawn
elsewhere), and seated-Spawn-into-placed-seat is unchecked; fix direction = attribute Spawns to scenes via `scene.ready:<name>` bindings.
(2) `CameraShake` "owns no camera" warn formats `Option<SeatRef>` with `{:?}` (`Some(SeatRef(1))`). (3) a `\`-continuation lost in the
`own_viewport_only` layer warn (`entity_spawner.rs` ~805) -> long space runs. (4) refused `Spawn` logs "queued" + id-collision warn BEFORE the refusal.
(5) "p{n+1}" formatted in 3 places (`SeatRef::name`, Display, `PlayerSlot::seat_name`) while `label()` doc claims "the only place the +1 lives".
