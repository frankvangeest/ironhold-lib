# runtime/scene_manager/ — scene loading, the FSM interpreters and the action executor

Rules for the files in this folder (`scene_loader.rs`, `entity_spawner.rs`, `action_executor.rs`,
`action_substitution.rs`, `project_loader.rs`, `mod.rs` and the interpreter systems). Loaded when you touch a file
here; the crate-wide rules are in `../../CLAUDE.md`, the other `runtime/` files have `../CLAUDE.md`.

## Topic references

- Every place a player entity is constructed, and what a new "every player gets X" component has to touch:
  `docs/dev/player-spawn-sites.md`.
- Lootable corpses, container panels and the respawn loop: `docs/dev/lootable-corpse.md`.
- Gamepad claiming and hot join: `docs/dev/gamepad-routing.md` (the rules are in `../CLAUDE.md`).

<!-- b:70 -->
## Conditions on rules: only `LogicState`

The only runtime condition the FSM has is `LogicState`, a single named string; a binding in a state's `on:` list fires
only while the FSM is in that state. To add a condition: have a gameplay system emit a `GameEvent` (like
`stat_threshold_system`'s `"hp.low"`), add a `transitions` entry (`( from: None, on: "hp.low", to: "hp_low" )`;
`from: None` matches any state), and put the conditional logic in that state's `on:` list or its `entry_actions`.

**Never change `LogicState` from a gameplay system directly** (there is no `Action::EnterState`; it was removed in
2026-09): only a transition's firing runs the destination's `entry_actions` and the source's `exit_actions`, and forcing
the state skipped both, a silent-desync bug class. Do not add a general condition system to the interpreter unless this
pattern is genuinely insufficient. Worked example: the "Removed: rules.ron" callout in `docs/20_data_formats.md`.

<!-- b:111 -->
## Entity FSM and the interpreter chain

Per-entity behavior uses the same `StateMachineAsset` schema as the global FSM (files in `behaviors/`). In behavior
files `{self}` in any event pattern or action target is replaced by the entity's spawn id. The pipeline is declared in
`runtime/schedule.rs`: `GameplaySet::Interpret` is `fsm_interpreter_system` -> `entity_fsm_interpreter_system`, then
`GameplaySet::Execute` is `flush_pending_intent_system` (flushes action-bar slot actions not suppressed by a matched intent) ->
`action_executor_system` -> `apply_sim_clock_system` -> the drain/pool/decal tail. Everything that feeds them is in `GameplaySet::Emit`
(`spawn_scene_v2` first, in `EmitSet::Scene`), so a new writer joins a set instead of ordering against the interpreters. An entity FSM sees its own spawn-frame `scene.loaded/ready` only if its behavior asset is already loaded (first load vs reload differ; backlog follow-up).

**Never bypass the pipeline from entity behavior.** Entry/exit actions in a `.behavior.ron` push to the global
`ActionQueue` and go through the same executor as everything else. Do not give the entity FSM interpreter `Commands`
access.

<!-- b:188 -->
## `{target}` substitution

`{target}` in any action field (key, entity, event, id, spawn_point) is replaced by the current `CurrentTarget` spawn
id in the interpreter systems before the action reaches `ActionQueue`; the action bar instead rewrites it with the **acting
player's own** `PlayerTarget` (per-player targeting, `action_bar.rs`). If
`CurrentTarget` is `None` the literal `"{target}"` stays and the action usually no-ops. The substitution sites are listed
in `../../schema/CLAUDE.md` (four sites; a new field must be handled at all of them).

<!-- b:144 -->
## `{new_id}` on `Spawn.id`

`{new_id}` works only in `Spawn`'s `id` field, and unlike `{self}`/`{target}` it is **resolved by `action_executor.rs`'s
`Action::Spawn` arm**, not by the interpreters: that arm is the only place with mutable access to the counter
(`SpawnRegistry.counter`, shared with the auto-generated id used when `id` is omitted), and resolving downstream of every
interpreter and dialogue makes it work whichever one queued the action. Deliberate, not an inconsistency.

- Use it to compose an id that will not collide with an earlier spawn from the same source, e.g.
  `Spawn(prefab: "...", id: "{self}_corpse_{new_id}")`. **It is not an absolute uniqueness guarantee:** a hand-authored
  literal id of the same shape can still collide, since `SpawnRegistry.entities` is one flat namespace. The executor warns
  if the resolved id is already registered, and if it still contains a literal `{` (a typo'd `{new_id}`, or `{self}`/
  `{target}` authored where nothing resolves them).
- Repeated `{new_id}` in one `id` resolve to the same value (one id per spawn). The counter resets to 0 on `LoadScene`.
- **The resolved id is not observable from other RON files.** Only the spawned entity's own behavior file can reach it
  (via `{self}`), or whatever holds `CurrentTarget` (via `{target}`); a literal `Despawn("thing_{new_id}")` in
  `state_machine.ron` never resolves. Use `{new_id}` only for entities that manage their own lifetime.
- `{self}` also resolves inside a dialogue choice's `Spawn.id`/`Spawn.spawn_point`
  (`capabilities/dialogue.rs::substitute_self_in_action`); `{new_id}` resolves there too, later, at the executor.

<!-- b:92 -->
## Composite and nested prefab spawning

All child spawning goes through `spawn_primitive_children` (`scene_loader.rs`); **never duplicate its mesh/material
dispatch arms** (the two callers are composite non-player prefabs and player cosmetic children). It handles inline
primitive children and nested prefab references (`ChildPrimitiveDef.prefab`), dispatching on `nested_prefab.kind`:
`Primitive` with `children` spawns an anchor and recurses; `Primitive` without children spawns an anchor plus one mesh
child (`build_primitive_mesh`); `Actor`/`Prop` calls `spawn_prefab_instance` and parents the result at the child's
`offset`/`rotation_euler_deg`/`scale`. `ChildSpawnCtx` carries `item_catalog` so a nested prefab's
`attach_prefab_features` stacks `inventory.initial_items` against the real `ItemCatalog`, not a `max_stack: 99` fallback.

Cycle detection at load time is `PrefabCatalog::validate()` (`prefab_has_cycle()`); the spawn-time depth limit is 8.
Transform composition is multiplicative, so non-uniform scale on a parent anchor shears rotated children (say so in RON
comments where relevant). The `behavior` field works on every prefab kind, including composite primitives.

<!-- b:464 -->
## `behavior` on composite primitive prefabs

Both the single-mesh and the composite (multi-child) primitive paths in `scene_loader.rs` attach `PendingBehavior`.

<!-- b:489 -->
## `Spawn.at_entity` copies a live entity's transform

`Action::Spawn.at_entity` resolves position **and facing, rotation and scale** from a live entity's `GlobalTransform`
(`compute_transform()`), via the same `SpawnRegistry` lookup `SpawnEffect.entity` uses; `{self}`/`{target}` work in it.
**If the entity cannot be resolved and no `position`/`spawn_point` fallback was given, the spawn is skipped with a
warning, never placed at the origin** (an important dynamic entity such as a lootable corpse at `(0,0,0)` is worse than
none). The transform is resolved at executor time into `QueuedSpawn.transform`, before `drain_spawn_queue_system`
reads it, so a same-frame `Despawn("{self}")` after it can never race it.

<!-- b:554 -->
## `Action::Despawn` closes an open container panel

When the despawned entity is the open container, `Action::Despawn` runs the same teardown `CloseContainer` does.
Without it, `LoadedContainerUi.active_container` points at a gone entity and `PanelKind::Container` stays in `open_panels`, permanently
blocking interact, pickup and tab-targeting.

<!-- b:587 -->
## Panel open-state is a set (`LoadedInventoryUi.open_panels`)

Two `OpenContainer` calls can still land in one frame (two co-op players pressing at once, or rules that open panels themselves; one interact press acts on the nearest
interactable only). The single `ContainerPanel` shows one container, so a second
`OpenContainer` while one is open only re-targets `active_container`. Open-state is a `BTreeSet<PanelKind>`
(`Inventory`/`Shop`/`Container`, `capabilities/inventory.rs`), never a counter: Open inserts, Close removes, a repeat of either is a
no-op, `LoadScene` clears it. A counter drifted both ways (a stray Close re-enabled interact under a visible panel, a doubled Open
suppressed it until the next `LoadScene`). Interact, pickup and tab-targeting read `world_input_blocked()`, true only while a
*modal* panel (shop, container; `PanelKind::is_modal`) is open: the inventory panel is non-modal on purpose. A new panel adds a
`PanelKind` and decides its modality there.

<!-- b:598 -->
## A `trigger_zone` sensor is massless

`attach_prefab_features` spawns the `trigger_zone` sensor with `ColliderMassProperties::Density(0.0)`. Rapier sums every
enabled attached collider's mass, sensors included, so without it a `radius: 2.5` zone added ~65 kg to a Dynamic (NPC)
body and made it unpushable. `trigger_zone` is therefore safe on a Dynamic-body prefab; keep the zero density on any new
sensor collider attached to a rigid body.

<!-- b:1060 -->
## `audio_volume_var_system`

Mirrors `AudioState.active_fraction` into `GameVariables[AUDIO_VOLUME_PERCENT_KEY]` (`"audio_volume_percent"`, the
chosen preset as an integer string, not the effective volume) whenever `AudioState` changes, so a bound `Label` shows
the live volume with no RON rules. Scheduled in `GameplaySet::PostExecute` (after the executor) and `.before(update_dynamic_labels_system)` (the
FSM interpreter never reads `GameVariables`, so running it before the interpreters would only add a frame of lag). Mute
is deliberately **not** mirrored: it still goes through the `audio.muted`/`audio.unmuted` RON `global_on` bridge. A test
standing in for the project loader's `AudioState` re-insert must insert a non-default `active_fraction`, or it passes
vacuously (the harness never completes a project load).

<!-- b:1053 -->
## Audio preloading

`preload_audio_system` runs on every `SceneEvent::Ready` and calls `asset_server.load::<AudioSource>()` for every
`LoadedAssetCatalog.audio` entry, so `Action::PlaySound` resolves without file I/O. **The handles stored in
`LoadedAudioHandles` must stay alive** or the asset server evicts the audio between scenes; the resource is cleared and
repopulated on each `Ready`, so it never accumulates stale handles.

<!-- b:1067 -->
## `tag_spawned_entity` is the single spawn-metadata source

Every addressable spawned entity gets its metadata from `tag_spawned_entity` (`mod.rs`): GLB actor/prop, single-mesh and
composite primitive, foliage root, every player spawn path and dynamic `Action::Spawn`. It always inserts `SpawnId` +
`PrefabKey` + `LevelEntity`, registers the entity in `SpawnRegistry`, and inserts `ClickSelectable`/`Targetable` per the
prefab flags (players pass `false`); player-specific components stay at the call site.

**Do not hand-insert `SpawnId`/`PrefabKey`/`LevelEntity` or call `spawn_registry.entities.insert` at a spawn site.** The
earlier divergent copies caused real bugs (GLB actors without `SpawnId`, dynamic spawns without `PrefabKey`/
`LevelEntity`). A new "every entity gets X" field means editing this helper once. `PrefabKey` (catalog key, e.g.
`"enemy_orc_melee"`) is not `SpawnId` (instance id, e.g. `"orc_01"`).

<!-- b:1201 -->
## Player `stat_label` / `world_stat_bar`

Players use the same floating-widget path as NPCs: `spawn_player_entity_core` pushes a `DynamicStatUiEntry` (with
`{self}` already resolved) onto `DynamicStatUiQueue` when `PlayerConfig.stat_label`/`.world_stat_bar` is set, for GLB and
primitive players alike. The widget entities are spawned by `capabilities/stat_display.rs`. `spawn_scene_v2` is at Bevy's
16-top-level-param `SystemParam` ceiling, so new resources it needs go into the existing `SceneV2Params` struct, not in
as bare params.

<!-- b:247 -->
## Every player entity must carry `PlayerTarget`

`action_bar_input_system` queries `(&SpawnId, &PlayerTarget, Option<&PlayerSlot>)` over `CharacterController` entities,
so a player built without `PlayerTarget` silently drops out of the match and **that player's whole action bar never
fires**. Every player-construction site inserts it today; re-check all of them whenever you touch player construction
(`docs/dev/player-spawn-sites.md`).

<!-- b:1224 -->
## Player `Friction` is set in two places that must agree

`spawn_player_entity_core` (`entity_spawner.rs`) inserts the initial `Friction` for every player, and
`player_movement_system` re-syncs `Friction.coefficient` every tick: `PLAYER_IDLE_FRICTION` (`0.15`, one shared constant
in `capabilities/player.rs`) only while `raw_grounded && !loco.moving`, `0.0` otherwise. **Never apply the non-zero
coefficient unconditionally:** Rapier's Coulomb friction at a wall contact resists the full tangent plane, so a live
coefficient while moving or airborne crushes jump height by up to ~83% and lets a falling player hang against a wall
(`tests/wall_friction_tests.rs`).

<!-- b:1213 -->
## A new rendering `PrefabDef` field must be forwarded on the player path

`spawn_player_entity_core` is separate from `spawn_prefab_instance`; a new rendering field (like `material`) must be
carried by `PlayerConfig` and forwarded by `assemble_player_config`. The rule and its reason are in
`../../schema/CLAUDE.md`.

<!-- b:1606.rule -->
## Hot join: the executor `.take()`s `PendingJoinGamepad`

`Action::JoinPlayer`'s arm (`action_executor.rs`) `.take()`s `PendingJoinGamepad` after resolving the joiner's
`PlayerConfig` and writes it into `PlayerConfig.bound_gamepad`; do not route it through `inputs.gamepad_index`. `seat_player(.., SeatFill::Join, ..)` has already cleared the resolved `gamepad_index`, so a keyboard-triggered
join binds no pad. The keys come from the `seat_inputs:` entry of the joiner's slot (`SeatInputs`, `seat_inputs.rs`), never from the joiner prefab. The full
rules are in `../CLAUDE.md`.

<!-- b:1121.rule -->
## Player construction: where a new "every player gets X" goes

A component every player must get is added **once**, in `spawn_player_entity_core` after the model-source match (shared,
unconditional code for GLB and primitive players), not at each spawn site. A new `PlayerConfig`/`PrefabDef` field must be
forwarded by `assemble_player_config` at its two call sites (the scene-load collector and the dynamic `Action::Spawn`
arm; hot join reuses it). The terrain-deferred and hot-join paths are GLB-only (a primitive player there is rejected
earlier; those sites pass `PrimitivePlayerCtx: None` and would panic if the rejection were removed), and `spawn_player_entity` and hot join do not check `SuppressPlayerCameras`. The full site inventory is
`docs/dev/player-spawn-sites.md`.

<!-- b:1713.rule -->
## GLB preloading handles must stay alive

`Action::PreloadPrefab(key)` (a prefab key) and `Action::PreloadGlb(key)` (a **model catalog** key, for animation-source
GLBs with no prefab) load a `Handle<Scene>` into `PreloadedGlbHandles`, avoiding the 1-2 s WASM stall of fetch plus GLTF
decode on first use. **Those handles must stay alive** to keep the decoded GLB in the asset-server cache between preload
and first use; the resource is cleared on `Action::LoadScene`. Designer reference: `docs/20_data_formats.md`.

<!-- b:206 -->
## Action-bar duplicate-key detectors

The cross-bar duplicate-key warning (`scene_loader.rs`) and `validate`'s `cross_bar_duplicate_key` decide "same bar or a different
bar" by **positional index, never `ActionBar.id`** (nothing enforces `id` uniqueness, so comparing ids would misclassify a real
cross-bar collision).

<!-- b:256 -->
The same-player gamepad duplicate check (`warn_same_player_gamepad_duplicate_slots` in `scene_loader.rs` and `validate`) keys by
`(seat index, GamepadButton)` (the bar's `seat` as a 0-based index, `0` when it has none): no seat and p1 both mean the primary player, and two different players
sharing a button name are correctly not flagged.

<!-- b:1261 -->
## Local co-op camera rules (`entity_spawner.rs`)

**Never spawn one `ActiveCameraMode::Orbit` per player without split viewports**: the cameras would fight over the full-window
viewport with no RON-visible symptom (with no `screen_layout:` on a 2+ player scene, warn and fall back to one Orbit camera for the player in the lowest seat; `screen_layout: Single` is the silent, deliberate form). The layout is the scene's: `spawn_scene_v2` builds a
`SceneCameraLayout` from `GameSceneV2.screen_layout` and passes it to `spawn_players_and_camera`; the terrain-deferred path carries
it inside the `PendingPlayerConfig` component (a `LevelEntity`), never a resource, so a second `LoadScene` cannot leak it. `ActiveSplitSlotCount` is written explicitly (`spawn_players_and_camera` at scene load, and +1 in
`drain_spawn_queue_system`'s hot-join branch) and **never derived live** from a camera query, which would reflow the grid on
mid-transition entity churn. **Open seats (S1b-1c):** `OpenSeats` (`open_seats.rs`) is the scene's `seats:` resolved once in `spawn_scene_v2`'s Replace
branch as a **local value** that is passed to the readers that run there (`action_bar_seat_warnings`, `warn_label_depth_scale_reference_distance`) and
only then inserted (`commands.insert_resource` is deferred, so reading the resource in that system would give the previous scene's list); an overlay
never touches it, and the join arms (`Action::JoinPlayer`, `Action::JoinPlayerBySeat`) read the resource, refusing quietly while a Replace load is pending.
`drain_spawn_queue_system` writes `coop.player_joined` / `coop.player_joined:pN` for a hot join once the player exists, then `coop.lobby_full` once per tick
after any fill of an open seat; the split cameras' slots are assigned by `split_viewport_seat_order_system` (an `Update` system, before `split_screen_viewport_system`, its only reader: two joins
can drain in one tick and the second joiner's camera is not yet queryable inside the drain), never shifted inside the drain. The slot, `Camera.order` and
`LocalSeat.viewport` are projection state: a fixed-tick system must not read them. **Fill kind (`SeatFill`):** a queued spawn carries `fill` (`Placed`,
`PlacedIntoSplit`, `Join`) instead of a bool: `takes_split_viewport()` (a join, or a `Spawn` into an open seat of a Grid scene) picks the split camera path and
counts against the viewport cap, `is_join()` alone raises the join events and claims a pad. `coop.lobby_full` is raised once per drain, only when no join is
still queued and `join_check` refuses with `ViewportCap` or `NoFreeEntry` (not `NotGrid`). `dynamic_split_screen_system` only toggles `Camera.is_active` and never spawns or despawns cameras.

<!-- b:383 -->
`ring_layer_for_player(local_index)` and `all_ring_layers()` (`capabilities/camera.rs`) are the sole owners of the `RenderLayers`
arithmetic (`1 + local_index % MAX_SPLIT_PLAYERS`; seats are p1 to p4, so the wrap never makes two players share a layer): every insertion site (four in `entity_spawner.rs`) calls one of them and never
re-derives it, and the components are inserted only when `own_viewport_only` is true.

**A player's seat is decided in `PlayerSlots` only, and the scene's players are sorted by seat once.** `reserve_scene` takes the authored `seat:` per
player (explicit seats first, then seatless players into the lowest free seats); `scene_loader` then runs `player_configs.sort_by_key(|pc| pc.slot)` right
after it, for the immediate and the terrain-deferred path alike, so the viewport order, the camera tuning source (`first`) and the `Single` target follow seat
order, never `entities:` order. Never read a seat from `entities:` order or sort the players a second time elsewhere. `Action::Spawn` reserves its `seat:` (p1
when left out) with `PlayerSlots::reserve` and refuses the spawn when it is taken; it never moves to another seat. Designer messages name the seat
("seat p2"), see `schema/CLAUDE.md`.

<!-- b:1383 -->
## Camera-mode switching

`Action::SetCameraMode` (`action_executor.rs`) resolves `mode: "default"` against `AuthoredCameraMode` and every other mode
against `LoadedCameraModes` (inserted in `scene_loader.rs`'s Replace branch only); `entity_spawner.rs::apply_camera_mode` is its
switch-time analog. The blend ordering and `CameraModeOverride` rules are in `../../capabilities/CLAUDE.md`.

<!-- b:1374 -->
`Action::CameraShake`'s query (`SceneStateParams.orbit_cameras`, `mod.rs`) must stay `Or<(With<OrbitCameraMode>,
With<PartyCameraMode>)>` and must **exclude** `Fixed`/`FirstPerson`/`Flycam`, so a flycam scene keeps its explicit "no orbit
camera" `warn!`.

<!-- b:1406 -->
## World-space widget spawn sites follow the `WorldLabelRank` pattern

A new world-space widget spawn site (the `world_labels:`/`label:`/stat loops in `scene_loader.rs`,
`drain_dynamic_stat_ui_system`, `ShowDamagePopup`/`ShowFloatingText` in `action_executor.rs`) must duplicate per `WorldLabelRank`:
`world_labels:` and `label:` unconditionally, the others only in split-screen scenes; nameplate anchors stay single-instance.
Details in `../../capabilities/CLAUDE.md`.

<!-- b:1646 -->
## Spawn queue

`Action::Spawn` **does not call `spawn_prefab_instance` inline**: it pushes a pre-resolved `QueuedSpawn` onto
`PendingEntitySpawns`, and `drain_spawn_queue_system` (end of the interpreter chain) processes at most
`SPAWNS_PER_TICK = 2` per fixed tick (the drain runs in the tick: at most 128 a second, 4 a frame at 30 fps, up to 32 in a default-delta catch-up burst). This caps wave-spawn WebGPU pipeline-compile stalls (each new mesh+material
combination is a synchronous `createRenderPipeline()` of roughly 100-300 ms on WASM). Single spawns are transparent: push
and drain happen in the same tick. A Replace load has an **old-world window** (`scene_replace.rs`): `LoadScene` is a request, the old
world keeps ticking until `spawn_scene_v2` tears it down, and that teardown waits (`ReplaceLoad`) until a tick has read the request's `scene.unloading`/`scene.requested`.
`reset_scene_bound_queues` (delayed events, `PendingEntitySpawns`, queued particles, the pool) runs at the `LoadScene` arm **and** at the teardown, so a `Spawn` queued after `LoadScene` in the
same list never reaches the new scene; an overlay load is refused while a Replace load is pending. Anything new that holds scene-bound state in a queue joins that helper.
**`PlayerSlots` (S1a)** is released through the same two call sites, but not in the same way: the `LoadScene` arm (through `reset_scene_bound_queues`) drops only the **reserved** slots (the queued spawns just dropped; a terrain-deferred player not yet spawned), because the old world keeps ticking and its live players keep their slots until the teardown, where `spawn_scene_v2` clears the live entries too (`ReplaceTeardownParams`). Every player-spawn site decides its slot through `PlayerSlots` (`docs/dev/player-spawn-sites.md`); `Action::Despawn` of a player frees its slot at once so a same-step respawn keeps slot 0.

<!-- b:1657.rule -->
## Component parity: dynamic spawns match scene-placed entities

A dynamically spawned entity gets the same prefab-driven components as a scene-placed one. **Nameplate gating has one
source of truth, `should_insert_nameplate(prefab.nameplate, show)` (`mod.rs`, beside `tag_spawned_entity`); never
re-inline the predicate at a new call site** (today `scene_loader.rs` x5, `entity_spawner.rs` x1, `action_executor.rs`
x1). `nameplate: Some(false)` always suppresses; otherwise `show` or an explicit `Some(true)` enables it. `show` differs
by entity type: NPCs/props use `scene.show_nameplates`/`nameplate_config.enabled`, `Player` entities use the independent
`show_player_nameplate`/`nameplate_config.player_enabled` and never `show_nameplates`.

<!-- b:1657.ref -->
- `motion`, `interactable`, `trigger_zone`, `colliders`, `stat_templates` and `behavior` are inserted inside
  `spawn_prefab_instance`, so scene and dynamic paths both get them. `stat_label`/`world_stat_bar` for a dynamic spawn go
  through `DynamicStatUiQueue` and `drain_dynamic_stat_ui_system` (one slot after `drain_spawn_queue_system`), a one-frame
  deferral.
- `nameplate_setup_system` queries `Added<NameplateTag>` every `Update` and re-checks `player_enabled` vs `enabled` per
  entity (`Option<&Player>`); `nameplate_visibility_system`'s `faction_filter` is NPC/prop-only (`Player` entities are
  distance-only).
- `Player`/`PlayerOwnership` (`capabilities/player.rs`) is inserted wherever a player spawns; `PlayerOwnership` is always
  `Local` today and reserved for LAN co-op.
- `Action::ToggleOwnNameplate` flips `PlayerNameplatePreference` (emits `nameplate.own_shown`/`own_hidden`); it is read
  only by `nameplate_visibility_system`, is re-seeded from `show_player_nameplate` on every scene load (it does not
  persist across scenes, deliberately), and an explicit per-prefab `nameplate: Some(..)` always wins.

<!-- b:1668.rule -->
## Label depth scale

`LoadedLabelDepthScale(Option<LabelDepthScaleDef>)` holds the scene's `label_depth_scale`. **`resolve_label_depth_scale`
(`mod.rs`) is the single resolver every consumer calls** (`drain_dynamic_stat_ui_system`, the scene-load stat widget
loops, `nameplate_setup_system`), so a wave-spawned widget, a scene-placed one and a nameplate shrink identically. There
is no per-widget override on `StatLabelDef`/`WorldStatBarDef`/`NameplateOptionsDef`: they always inherit the scene
setting. All four `world_stat_bar` styles scale: `Ascii` through the font-size branch of
`world_label_screen_pos_system`, the others and nameplates through the anchor's `Transform.scale` (XY only, Z untouched),
and both use one shared `depth_scale_factor()` so the curve cannot drift.

<!-- b:1668.ref -->
- Validation: `default_label_ref_distance()` (`schema/scene_v2.rs`) is `20.0`, matching `default_camera_config()`'s
  `max_radius` (that function is `pub` so `ironhold_cli` reuses the same numbers). `resolve_label_depth_scale` clamps
  `min_scale` to `[0.0, 1.0]` silently (per-widget call site, too hot to log); the diagnostics are `validate`'s
  out-of-range `min_scale` error and `--strict` `reference_distance` warning, and `scene_loader.rs`'s matching
  scene-load `warn!`s for designers without the CLI. `CameraModeDef::radius_range()` (`schema/camera.rs`) is the single
  source of truth for camera classification; both checks union the open seats' (`scene.seats:`) join prefabs and skip player cameras
  when a `tags: ["flycam"]` entity is present. The CLI additionally scans project-wide `Action::Spawn` actions for player prefabs and the runtime cannot, so the two
  camera sets differ on purpose (a known, accepted asymmetry, not a bug; `planning/claude_suggestions.md`).

## Item actions go through the transaction primitive (`item_actions.rs`, `capabilities/item_txn.rs`)

`BuyItem`, `TransferItem` and `RemoveItem` (and the coin handling in `AddItem` and Take All) do not add and remove slots
themselves. `item_actions.rs` gathers an owned `TxnLedger` (cloned slots, stat values, remaining stock), calls the pure
`item_txn::plan` (all-or-nothing on a clone, ordered `Vec` ops, no ECS types), and on success writes each touched entry back
one at a time (a `get_mut`, or a scan by `SpawnId` for a container), so no two `&mut` ECS borrows are held across the call. **A new item-moving action builds ops and calls `plan`; never call
`add_to_slots`/`remove_from_slots` for a multi-part change** (that is how a buy once took the gold and lost the item). A failure
emits its failure events and never its success event; `BuyItem` orders its ops stock, gold, item so "sold out" wins.
Currency is resolved in one place (`item_txn::resolve_stat_source`: the primary player's own `StatMap`, else the pool) for the
shop, `AddItem`, Take All, the action bar and the gold footer, and "the player" is `item_txn::pick_primary_player` (lowest
`PlayerSlot`, a player without one counting as 0 like `targeting::is_primary_player`; `PlayerInventory.player_spawn_id` is only a fallback; the action bar resolves a slot's cost against its own owner, not the primary player). Merchant stock is `MerchantStockState`, runtime state keyed
by the merchant entity, seeded from `MerchantDef` on first use and cleared on `LoadScene`; never read `stock_count` from the
prefab catalog at action time. A successful buy refreshes the shop rows in place (`rebuild_shop_rows`) only while that shop is still the open one; never push `Action::OpenShop` to refresh (the queue is FIFO, so it would run after a `CloseShop` or `LoadScene` queued behind the buy and re-open the shop). `TakeAllFromContainer` is a deliberate exception to "build ops and call `plan`": it is partial by design, one stack at a time, and shares only the currency rule.

## `UseItem` effects jump the queue, and Buy/Use clicks have a built-in default (`item_actions::use_item`, `capabilities/panel_defaults.rs`)

`Action::UseItem` takes the item through `item_txn::plan` and then **front-inserts** the item's `use.do_actions` with `ActionQueue::push_front_all`
(`{self}` rewritten to `primary_player_id`), so `[UseItem(x), LoadScene(..)]` runs the effects before the load. That is the one exception to "push
order = execution order" and it is **executor-only**: interpreters and capability systems never call it. A `UseItem` inside any `use.do_actions` is
skipped with a `warn!` (the executor drains the queue to empty in one frame, so it could loop forever; `ironhold validate` reports it too).
**Never push a refresh, or anything that must run before later queued actions, to the back of the queue** (the S2a shop refresh bug; a message such as a buy's floating text may go to the back). The default for a Buy or inventory-slot
click is `default_panel_actions_system` (`GameplaySet::Execute`, after `flush_pending_intent_system`, a sanctioned pusher): it pushes `BuyItem`/`UseItem`
for `ui.button_pressed:buy_item:{key}` / `use_item:{key}` unless `BoundPanelEvents` has the event, a lookup-only set rebuilt when `LoadedStateMachine`
changes from the `global_on` and in-state `on:` bindings only (not transitions, not behaviors). "Bound anywhere" is deliberate: a rule scoped to `playing`
keeps a click in another state doing nothing, as before S3. `inventory_slot_click_system` (`CaptureSet::Ui`, after `icon_button_click_system`, gated on
`SimClock` in the body) owns the bag menu (item system S4): a right click on a slot emits `use_item:{key}`, a left click opens the menu
(`LoadedInventoryUi.slot_menu`, drawn and closed by `slot_menu_sync_system` in `PostExecute`), its rows emit `use_item:` / `sell_item:` /
`sell_stack:` / `destroy_item:` and nothing else (slots and menu rows are plain `Button`s with no `UiAction`: `button_system` must keep ignoring them).
`default_panel_actions_system` turns the last three into `SellItem`/`DestroyItem`; `sell_stack:`/`destroy_item:` take the clicked stack's quantity from
`LoadedInventoryUi.menu_action`, a `Vec` pushed in capture together with its event (the first entry for the verb and key is taken even when a rule owns the event, so two clicks that wait for one tick keep their own quantities; a click with no menu behind it acts on every unit; `clear_tick_payloads_system` empties what is left at the end of every tick). The prefix list is
`panel_defaults::DEFAULT_BACKED_PREFIXES`, the one list `ironhold validate` shares: add a new default-backed click there, never in a second place.
`SellItem`/`DestroyItem` (`item_actions.rs`) use `all: true` resolved at run time with `count_item`, never a count read earlier from the bag.
`assign_slot:{key}` / `clear_slot:{key}` (item system S6) carry only the slot key: the bar and the picked item travel in `LoadedInventoryUi.assign_handoff`, taken by the pusher even when a rule owns the event. `AssignBarSlot` / `ClearBarSlot` check the live `AssignableSlot`s and only write `ActionBarAssignments`; the reconcile updates the slots.
The player bag is sized once, in `check_project_loaded`'s tail from `ProjectConfig.player_inventory` (clamped 1..=256), never lazily in an action; `PlayerInventory::default()` is 20 slots (hand-written, never derived).

## A configured file that fails to load is fatal (`load_failure.rs`, `check_project_loaded`)

The project file and the six catalogs it names (model fixes, state machine, asset catalog, prefab catalog, stats, items) are required once their field is **present**: `check_project_loaded` reads `LoadState` and on `Failed` calls `report_load_failure`, the only way into `AppState::LoadFailed` (a terminal state unless something leaves it). Never go back to "log an error and proceed with an empty catalog": that ran the game with no logic and a flood of misleading follow-on warnings. An absent field is no handle and no failure; `backend_path` deliberately stays offline-with-reason (`backend.rs`, not this path).
- The failures of one pass are collected and reported together: when every pending file has settled, or `SETTLE_SECS` (2 s) after the first failure with the unsettled files listed as "still loading" (a web fetch has no timeout). `report_load_failure` is idempotent within a frame (it does nothing while `NextState` is already `Pending(LoadFailed)`).
- Classification (`classify_failure`) reads `AssetLoadError::AssetLoaderError` -> `RonLoadError::Ron(SpannedError)` for line, column and the message (`code.to_string()` only: `SpannedError`'s own `Display` already prints the position); the `rules_path` / `rules` hint is a structural match on `ron::Error::NoSuchStructField`, never a string search. Every hint is one entry of the const `HINTS` table with a docs pointer, ASCII only (a test checks it).
- The panel (`spawn_load_failure_panel`) is `OnEnter(LoadFailed)`, opaque, `DespawnOnExit`, and uses engine defaults only: it must work with no project loaded, so it never reads a project font, colour or catalog, and it is not styleable (no schema hook). Panel text is ASCII only: non-ASCII author text becomes `?` on the panel (the log keeps it), because the built-in font draws an empty box for it.
- A catalog added to `.project.ron` (and to `PendingProjectLoads`) must also get a row in the `rows` array of `check_project_loaded`'s Phase 2 (label = the field name; `every_catalog_field_is_labelled_with_its_own_name_and_path` checks the six that exist), or its failure silently goes back to "proceed with an empty catalog". The pass decision itself is the pure `evaluate_pass` (timer and clock are parameters; unit-tested).
- Do not add `LoadFailed` to `can_spawn_state` in `scene_loader.rs`: no scene may spawn in the failed state. A scene that a `LoadScene` (Replace) load cannot load IS covered: `detect_failed_scene_load_system` (`scene_replace.rs`, chained after `spawn_scene_v2`) reads `LoadState::Failed` on `SceneHandleV2` while `ReplaceLoad` is pending, calls `report_load_failure` with a `scene` entry (`classify_scene_failure`), resets `ReplaceLoad` to `Idle` and sweeps the old world (level, overlay, music, menu focus; the panel blocks clicks) so no old button answers input behind the error screen (so the `ResumeGame` / `TogglePause` block never traps a player). Not covered yet: the first scene (`initial_scene`, `?scene=`), overlay loads, `.behavior.ron` and `.dialogue.ron` (they still log and degrade).
- Headless tests: `setup_test_app`'s project does not exist, so its app ends in `LoadFailed` shortly after boot (harmless: the tests that matter set their own state). Test real loading with `setup_test_app_at` and the fixtures in `tests/fixtures/load_failure/` (`tests/CLAUDE.md`).
