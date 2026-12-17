# Player-construction sites

Every place a player entity is constructed, and what a new "every player gets X" change has to touch.

> Moved from `crates/ironhold_core/src/CLAUDE.md` on 2026-10-08 (the core CLAUDE.md split). The hard rules for this area stay in the folder `CLAUDE.md` files; this page keeps the long-form reference and history verbatim.

## Player-construction sites inventory (1-5) + post-dispatch rule

<!-- b:1121.ref -->

### Player-construction sites

Any feature that changes player spawning (local co-op, character select, respawn, possession)
must account for all of these or players diverge silently. Before
`player_model_source_unification.md` v1, this was **four** genuinely separate sites — one of
them (the primitive/capsule path) bypassed `PlayerConfig` entirely and silently lacked
`PlayerSlot`/material override/`StatMap`. v1 collapsed that gap for the common case; what
remains is:

1. **Unified scene-load collector** — `scene_loader.rs` builds `player_configs: Vec<PlayerConfig>`
   from every scene entity whose prefab has `tags: ["player"]`, **for both GLB (`kind: Actor`) and
   primitive (`kind: Primitive`) prefabs**, via the shared `assemble_player_config()` helper
   (`entity_spawner.rs`) — dispatched on `prefab.kind == PrefabKind::Primitive`, not on
   `shape`/`children` presence. This is the only collector now; the old separate
   primitive-collector-plus-inline-spawn path is gone for the non-terrain case. **It also decides every
   player's slot** (S1a): after the entity loop `spawn_scene_v2` reserves one slot per player in the one
   `PlayerSlots` table (`reserve_scene` takes the authored `seat:` of each player, `Option<SeatRef>` as an index, in two passes: every explicit seat
   is honoured for its first holder, then seatless players and duplicates take the lowest free slots, with the warning `seat p2 is already taken in this scene; this player takes seat p3. Give each player its own seat.`
   for a duplicate, and `no seat: written; this player takes seat pN. ...` for a seatless player that lands anywhere but p1; a lone seatless player on p1 is silent).
   `scene_loader` then sorts `player_configs` by slot once (`sort_by_key(|pc| pc.slot)`), so the viewport order, the camera tuning source (`first`) and the `Single` target follow seat order, not `entities:` order.
   The immediate and the terrain-deferred branch below both read `PlayerConfig.slot` from that decision.
2. **Dynamic spawn** — `action_executor.rs`'s `Action::Spawn` handler assembles a `PlayerConfig`
   for a `tags: ["player"]` prefab (the character-select flow). **GLB-only in practice**: a
   primitive-shaped player prefab has no `model` key (empty string), so the
   `asset_catalog.models.get(&prefab_def.model)` lookup fails and rejects it with a `warn!` before
   `assemble_player_config` is ever reached — v3-deferred, not a v1 regression (primitive players
   never worked here). The slot is decided **here, when the spawn is queued**: `PlayerSlots::reserve`
   takes the `Spawn`'s `seat:` (p1 when left out) when it is free and **refuses the spawn with a warning** when it is filled or reserved (a live player, an earlier `Spawn` in the same action list, a terrain-deferred player): a spawn never moves to another seat.
   `Action::Despawn` of a player frees its slot at once, so a respawn in the same step gets the slot back.
3. **Terrain-deferred spawn** — `spawn_delayed_players_system` via `PendingPlayerConfig`
   (`Vec<PlayerConfig>`). Also **GLB-only in practice**: a primitive player prefab combined with
   `scene.terrain: Some(...)` gets a scene-load `warn!` and an `ironhold_cli validate` error
   (`unsupported_primitive_player_on_terrain`) instead of spawning — v3-deferred, since the
   built-materials map/mesh-asset access primitive body construction needs isn't yet threaded
   through this resource-poor path (see `planning/features/player_model_source_unification.md`'s
   v3 section). The slots of its players are **already reserved at scene load** (site 1; the placeholder entity
   carrying `PendingPlayerConfig` has no `SpawnId` and is invisible to any entity scan, so only the table can
   hold the reservation); this system only spawns them, wall-clock timing never decides a slot.
4. **Shared spawn functions** — `entity_spawner.rs`'s `spawn_player_entity` (single player, own
   `ActiveCameraMode::Orbit`), `spawn_players_and_camera` (1+ players; 2+ share one camera or split-screen),
   and `spawn_player_when_terrain_ready`. Only `spawn_players_and_camera` takes a `CameraSpawnMode`
   (`Spawn`/`Suppressed`) parameter — when a scene also has a `tags: ["flycam"]` entity, both its
   call sites (scene load, and `spawn_player_when_terrain_ready` reading the `SuppressPlayerCameras`
   resource) pass `Suppressed`, skipping every camera resource insert/spawn after the player-entity
   loop (see `planning/features/done/flycam_scene_conflicts.md`). `spawn_player_entity` (site 1, dynamic
   `Action::Spawn`/character-select) and the hot-join path (site 5, later on this page) do **not** check
   `SuppressPlayerCameras` — a player dynamically spawned at runtime always gets its own camera,
   even in a scene that started in spectator mode; a known, documented limitation, not an oversight.
   All three call the private `spawn_player_entity_core`,
   which dispatches body construction on `PlayerConfig.model_source: PlayerModelSource` (`Glb(key)`
   or `Primitive { shape, params, children }`) — everything **after** that dispatch (physics
   bundle, `tag_spawned_entity`, `PlayerSlot`/`LocalSeat`/`PlayerOwnership`/`PlayerTarget`/`BoundGamepad`,
   `StatMap`, stat widgets, nameplate) is now shared, unconditional code for both model sources, not
   a GLB-only path. `BoundGamepad(player_config.bound_gamepad)` is the one field here that isn't
   always `None` — see site 5, later on this page. Only site 1 passes a real `PrimitivePlayerCtx` (mesh/material
   assets, prefab catalog, built-materials map) so the `Primitive` arm can actually build a body;
   sites 2 and 3 pass `None` and would panic if they ever reached the `Primitive` arm — which they
   can't, since both reject primitive-shaped prefabs earlier (see sites 2 and 3).
5. **Hot-join spawn** (`local_coop_hot_join_leave.md`, S1b-1c) — `action_executor.rs`'s `Action::JoinPlayer` / `Action::JoinPlayerBySeat` arm
   (one arm, `JoinPlayerBySeat` carries the seat) assembles a `PlayerConfig` via the same `assemble_player_config()` helper as site 2, then
   picks the **lowest free open seat** of the `OpenSeats` resource (`PlayerSlots::lowest_free_where`, behind the one guard `can_join()`), or the named
   seat (refused with a warning when it is not open or taken); both are refused quietly while a Replace load is pending. The viewport slot is NOT
   decided here: `split_viewport_seat_order_system` (`Update`, before the viewport rectangles are computed) ranks every split camera by its owner's seat, so the order follows the seats however the
   joins arrive. The arm reserves the slot right there, sets `PlayerConfig.bound_gamepad` directly from any
   captured `PendingJoinGamepad` (see `docs/dev/gamepad-routing.md`, "Gamepad-triggered hot join"), and pushes a
   `QueuedSpawn` with `fill: SeatFill::Join`.
   `drain_spawn_queue_system`'s split-fill branch (`SeatFill::takes_split_viewport`) calls `spawn_player_entity_core` directly
   (camera-less, `PrimitivePlayerCtx: None` — **GLB-only**, same reasoning as site 2) followed by
   `spawn_split_camera_for_player` (a thin wrapper factored out of `spawn_players_and_camera`'s
   `Grid` loop, adding just `SplitViewportSlot`/`Camera.order`), then increments
   `ActiveSplitSlotCount` by one. Scoped to `Grid`-split scenes only — see the doc comment on
   `ActiveSplitSlotCount` (see `docs/dev/split-screen-cameras-and-widgets.md`), which this site resolves. See `docs/dev/gamepad-routing.md`, "Gamepad-triggered hot join",
   for the `bound_gamepad` hand-off `PlayerConfig.bound_gamepad` (set in `action_executor.rs`'s `Action::JoinPlayer` arm from `pending_join_gamepad.0.take()`) feeds into.

Because `PlayerSlot`, `LocalSeat`, `PlayerTarget`, `BoundGamepad`, `StatMap` (when `stat_templates` is
non-empty), stat widgets, and material override are now inserted in the shared post-dispatch code
rather than per-model-source, **a new "every player gets X" component only needs adding in one
place**
(`spawn_player_entity_core`, after the model-source match) instead of being checked against
multiple divergent spawn paths — this is the exact class of bug the old inventory of separate player-construction sites on this page
existed to flag, and the risk surface for it is now much smaller. What still needs checking
against multiple paths: whether a *new* `PlayerConfig`/`PrefabDef` field is forwarded correctly in
`assemble_player_config`'s two call sites (sites 1 and 2), and whether a fix belongs in the
model-source-dispatch match (body-construction-specific) vs. the shared post-match code
(everything else).

Note `PlayerSlot` can still be entirely absent from an entity in principle (a test fixture; Decision 9 of
`planning/features/player_seat_redesign_s1.md` keeps the `Option` read until S5) — "primary player" is
defined as "`PlayerSlot(0)` **or no `PlayerSlot` at all**" (`capabilities/targeting.rs::
is_primary_player`) — but as of v1 this is no longer reachable via any *spawning* primitive
player; it's only meaningful for the v3-deferred terrain/character-select paths, which don't spawn
primitive players at all yet (sites 2/3 reject them outright, they don't spawn one without a
`PlayerSlot`).


## Player slots, `LocalSeat` and `PlayerSlots` (S1a of the seat redesign)

`PlayerSlot(u32)` (0-based) replaced the old `PlayerIndex` component: the unique, session-wide player key (tie key, action-bar and
camera owner, per-player `{target}` owner, later the replay and network key). `PlayerSlot::label()` ("P{n+1}") is the **only** place the
`+1` lives. What is per machine is `LocalSeat { local_index, viewport }`, on local players only: the ring and camera `RenderLayers` and the
label colour key on `local_index` (equal to the slot while every player is local), `viewport` is the split slot of the player's camera
(`SplitViewportSlot` is written from the same value) and is `None` for a party player, a cameraless player past the viewport cap, a
single-camera player and an `Action::Spawn` player with its own full-window camera. `LocalSeat` is never hashed by the sim digest.

**All four assignment sites decide through the one `PlayerSlots` resource** (a `BTreeMap<slot, Reserved | Live(Entity)>`):

| Site | When the slot is decided | Rule |
|---|---|---|
| Scene-load collector (`spawn_scene_v2`) | after the entity loop, before any player spawns | `reserve_scene`, two passes: the first holder of each explicit `seat:` keeps it, then seatless players and duplicates take the lowest free slots (a warning unless a lone seatless player lands on p1); then one sort by slot |
| Terrain-deferred (`spawn_player_when_terrain_ready`) | the same collector run, at scene load (the placeholder has no `SpawnId`) | same call; the system only spawns |
| `Action::Spawn` | when the spawn is queued | `reserve`: the `Spawn`'s `seat:` (p1 when left out) when free; filled or reserved refuses the spawn with a warning, it never moves to another seat |
| `Action::JoinPlayer` / `Action::JoinPlayerBySeat` | when the join is queued | the lowest free open seat (`OpenSeats`, the scene's `seats:` resolved at its Replace load), or the named one; reserved at once |

**The keys and the controller are decided at the same place, by one helper.** Every site finishes through `seat_player`, the only writer of `PlayerConfig.slot` and `PlayerConfig.inputs`: it resolves the seat's `seat_inputs:` entry (`InputMap::resolve(entry, prefab controls, slot)`) and, with `SeatFill::Placed`, the seat's controller; `SeatFill::Join` clears the resolved controller (a joiner binds the pad that pressed the join button). A new spawn site calls it instead of writing those fields itself.

`reconcile_player_slots_system` (fixed tick, after the spawn drain) turns a reservation live when its `PlayerSlot` appears and frees the slot of
a player that is gone. `Action::Despawn` frees a player's slot **at once** (a respawn whose old entity is still despawning must get slot 0
back, not slot 1). On a Replace load the `LoadScene` arm (through `reset_scene_bound_queues`) drops only the **reserved** slots, because the
old world keeps ticking until the teardown; `spawn_scene_v2`'s teardown clears the live entries. **`can_join()`** (`action_executor.rs`) is the
one join guard: Grid split, viewport cap not reached, and a free open seat; `drain_spawn_queue_system` also asks it (once per tick, after any fill of an open seat) to decide `coop.lobby_full`, and writes `coop.player_joined` / `coop.player_joined:p3` for a hot join once the player exists. Tests:
`local_coop_tests.rs` (`test_s1a_*`) reconcile the table against the live components after every path.
