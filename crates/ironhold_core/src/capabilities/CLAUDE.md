# capabilities/ — gameplay systems

Rules for the systems in `crates/ironhold_core/src/capabilities/`. Loaded when you touch a file in this folder; the
crate-wide rules (schedule, determinism, `lib.rs` ordering edges) are in `../CLAUDE.md`. The long-form history and
reference for each area is in `docs/dev/`; read the matching page before changing that area.

## Topic references

- Player ground detection, jumping and coyote time: `docs/dev/player-ground-detection.md`.
- Split-screen cameras, `RenderLayers` rings, per-viewport labels and widgets: `docs/dev/split-screen-cameras-and-widgets.md`.
- Action-bar input (keyboard, gamepad, mouse click) and `{target}` routing: `docs/dev/action-bar-input-routing.md`.
- Animation resolver/playback pipeline and field ownership: `docs/dev/animation-pipeline.md`.
- Gamepad binding and hot join: `docs/dev/gamepad-routing.md`.

<!-- b:247 -->
## Every player needs `PlayerTarget`

`action_bar_input_system` queries `(&SpawnId, &PlayerTarget, Option<&PlayerSlot>)` over `CharacterController`, so a
player built without `PlayerTarget` silently drops out and its whole action bar never fires. Every
player-construction site inserts it; re-check all of them when touching player construction.

<!-- b:286 -->
## Targeting systems are ordered on purpose

`TargetingPlugin`'s `target_click_apply_system` -> `tab_targeting_system` -> `target_auto_clear_system` -> `aim_target_apply_system` run in the
fixed tick and are `.chain()`ed in `GameStreamSet::Targeting`, which the pipeline declares before `GameStreamSet::ActionBar` (`runtime/schedule.rs`, asserted by
`tests/schedule_order_tests.rs`); the crosshair still wins over Tab. The click and the crosshair are decided in the capture layer (`click_select_capture_system`,
`aim_target_capture_system`: camera, cursor and a Rapier ray) and recorded in `SimInput` by `SpawnId`. **This is load-bearing:** they touch
`PlayerTarget`/`CurrentTarget` with no data dependency, so an unordered system races the action bar on the frame a target despawns (flaky tests).
`target_auto_clear_system` is the always-run member (no `run_if`): the others carry `run_if(sim_active)`, so `Targeting` has no set condition.
`target_indicator_system` and `target_hud_update_system` are `Update` projections and see the frame's final target.
**Any new system that reads or writes `PlayerTarget`/`CurrentTarget` must be ordered explicitly against this chain** (a passing run does not prove an ordering).

<!-- b:284.rule -->
## Mouse-click action-bar slots

A slot click is a third fire source in `action_bar_input_system` (a tick system). The press edge is detected in the capture layer
(`action_bar_click_capture_system`): `i.is_changed() && *i == Interaction::Pressed` on `Ref<Interaction>` (the `Ref` change flag is the edge detector), recorded in
`SimInput` as `(bar id, slot key)` (cleared after every active tick and by a Replace load); the capture applies the inspector, assign-mode and mouse-button-slot
checks and keeps running while the clock is held, so a slot still `Pressed` after Resume does not fire. Click and key collapse into one `keyboard_fired`
decision (a click plus a key on one frame activates once), and a click acts for the bar's own `seat` (`ActionSlotUi.owner_slot`) whichever viewport the cursor is in. In tests, write `Interaction::Pressed` once after a warm-up update, never every frame.

<!-- b:323 -->
## The bag slot menu (`slot_menu.rs`, item system S4)

One hidden overlay node per `InventoryPanel`, re-parented under the clicked slot (so no cursor or window pixel math and no `UiScale` correction),
`GlobalZIndex(110)`, `FocusPolicy::Block`. `inventory_slot_click_system` (`panel_defaults.rs`) is the **one** owner of opening, outside-click closing, the
Yes/No step and emitting, so an opening click can never also count as an outside click; `slot_menu_sync_system` (`PostExecute`) derives closing from state
every frame (panel hidden, `!sim.is_running()`, the open shop changed, the slot's item or count changed), **never from a list of actions that close it**.
Its rows are plain `Button`s with no `UiAction`. The menu nodes carry no `UiNodeId`, so `SetUiVisible` cannot reach them: `slot_menu.rs` is the only
writer of their `Node.display` (keep the guarded writes). The row text rules are the pure `menu_view` (unit-tested without Bevy): change a label there, not in the
systems. Escape deliberately does nothing here (backlog "Escape closes the topmost window before it pauses"): when that lands, register the menu as a closable layer.

## Action bar item slots (`action_bar.rs`, item system S5)

A slot with `item:` carries `ActionSlotItem` (its own component, not a field of `ActionSlotUi`, so S6 can insert and remove it at runtime), **the one source of what the slot does**:
`action_bar_input_system` fires `[UseItem(item)]` from it (`ActionSlotUi.do_actions` is empty for an item slot), through the same `pending`/intent path as any slot.
Removing it clears the label and hides the icon (`RemovedComponents`); the icon and count children are spawned by the loader (S6 must spawn them for an assignable slot). **The no-item gate sits after the
owning player is resolved and the gamepad cooldown check, before the cost check** (cooldown, then no-item, then cost); it refuses when fewer are held than one use takes (`item_needed`: `use.consume`, at least 1), not only when none are; a refusal pushes nothing, starts no
cooldown and emits neither `action_bar.pressed` nor `intent.slot.*`. The icon and the bag count are refreshed by `action_bar_item_slot_system` in
`GameplaySet::PostExecute` (after the executor, so the label never lags a use), gated on the bag, the catalog, `LoadedInventoryUi` or a changed
`ActionSlotItem`; the dim in `action_bar_visual_system` reads the count that system stored on `SlotItemCount`. **The item's icon is resolved by
`inventory::resolve_item_icon`, the same function as the bag's (the item's sheet, else the `InventoryPanel`'s, against the panel's grid): never against
the bar's own sheet.** Do not add `Added<SlotItemCount>` to a filter next to the `&mut SlotItemCount` query (it conflicts and panics every test).

## Assignable action bar slots (`bar_assign.rs`, item system S6)

A slot with `assignable: true` carries `AssignableSlot { bar, key, default }`; what it holds is its `ActionSlotItem`, set by one **reconcile**
(`apply_bar_assignments_system`, `PostExecute`, `.before(action_bar_item_slot_system)`): the `ActionBarAssignments` entry (`Assigned` / `Cleared`) if there is one, else the
authored default. The resource is `init_resource`'d by `ActionBarPlugin` and **never reset by `LoadScene`**; the loader reads it (through `SceneV2Params`) so a rebuilt
bar starts from it. **Assign mode lives in `LoadedInventoryUi`** (a Replace load resets it whole). **One owner of bar-slot clicks:** `bar_assign_click_system`
(`CaptureSet::Ui`, after `inventory_slot_click_system`; it runs before all of `Update`, so before `action_bar_input_system`) only *writes* the mode, `assign_handoff` and `assign_end` in Emit;
`default_panel_actions_system` (Execute) turns the handoff into `AssignBarSlot` / `ClearBarSlot` and ends the mode, even when a rule owns `assign_slot:` /
`clear_slot:`. **Never end the mode during Emit** (a click in the mode must still look consumed to the action bar: it folds `assign_mode.is_some()` into `click_fired`).
State-dependent cancels (bag hidden, pause, no assignable slot, the item left the bag) are derived every frame in `bar_assign_sync_system`, never from a list of
actions. A right click never clears a slot (it cancels the mode; `inventory_slot_click_system` skips its right-click Use while the mode is on). A move pushes `AssignBarSlot` before `ClearBarSlot` (a refused assign must not drop the item off the bar); `bar_assign::item_can_be_assigned` is the one "can this item go on a slot" predicate (executor and the bag menu row). An empty assignable slot refuses (`action_bar.empty_slot`) before the intent is built. The bar's
bag-menu rows and the strip are part of the `InventoryPanel` (spawned by `spawn_slot_menu` / `spawn_assign_strip`).

## `target.*` events and selection

Selection is **screen-space proximity** (`camera.world_to_viewport`, nearest to the cursor), not mesh raycasting, which
hits bind-pose geometry and misses animated GLBs. Tab-cycle is nearest-first by world distance and runs for every
player independently; `click_select_system` maps the resolved camera to its owner via `CameraTargets` (the `Party` and
no-player cameras fall back to the primary player; one mouse acts for one player per click). `target.changed*` and
`target.cleared` fire **only for the primary player**, and the `target_display`/`target_name`/`target_id`
`GameVariables` go **blank whenever 2+ players exist** (a plain `CharacterController` count, not split-screen state): a
multi-player scene needs the per-viewport `target_hud:` block instead. `select_aim_height` on `PrefabDef` (default 1.0)
sets the click-projection height.

## Hidden means `GameplayHidden` in the tick, `Visibility` only in capture (R1b)

`Visibility` is presentation state: the animation guard hides every `animation_policy` entity at spawn and reveals it after asset IO, so a fixed-tick system
that reads it is not replay-deterministic. The simulation's own "hidden" is the `GameplayHidden` marker (`runtime/scene_manager`, set only by
`Action::SetEntityVisible`). The tick side (`valid_target`/`is_hidden_target`, Tab, `target_auto_clear_system`, `npc_behavior_system`, `interactable_system`) reads
the marker only. The capture systems (`click_select_capture_system`, `aim_target_capture_system`) skip `GameplayHidden` **or** `Visibility::Hidden` ("pick what
you can see"; the pick is recorded by id, so replay-safe). The three reveal paths (`animation_playback_system` x2, `animation_policy_loader_system`) do not
reveal a `GameplayHidden` entity. `schedule_order_tests::fixed_update_systems_do_not_read_visibility` fails when a `FixedUpdate` system reads `Visibility`
outside its allowlist.

<!-- b:545 -->
## `target_auto_clear_system` clears on despawn

It must treat "not found in `SpawnRegistry`" the same as hidden: a capability that `Despawn`s a targeted entity
removes it from the registry outright, and a hidden-only check lets a stale `PlayerTarget`/`CurrentTarget` survive
until the id is reused.

<!-- b:472 -->
## Cursor capture and the right stick

`cursor_capture_system` is the only writer of `CursorOptions`, `CursorLockState` and `cursor.lock_lost`; core never touches the DOM
(`ironhold_web` pushes the web lock state via `report_pointer_lock`). A player seen through a `FirstPersonCameraMode` camera has its
right stick owned by `first_person_camera_system`: the translator skips stick-X `Turn`, decided from the live camera, not
`InputMap.controls`. Detail: `docs/dev/cursor-capture.md`.

## Ties go to the id that sorts first (D4)

A system that writes events or actions inside a loop over a query, or picks a nearest one, must not let query or `Entity` order decide: collect the writes as
`(id, payload)`, `sort_by` (stable) with `runtime::ordering::cmp_id` when there are two or more, then write; compare `(distance, id)` with
`cmp_dist_then_id` for nearest-wins. Sorting the loops that issue `Commands` also normalises downstream row order: a side effect, never load-bearing. A new
system like this adds a scenario to `tests/two_app_determinism_tests.rs` (or a direct test in `tests/entity_order_tests.rs` when the order comes from Rapier).
**Players tie by number first (R2):** between two players (monster detection, `entity.attacked` attribution, the interact visiting order, and every "which player" pick) the key is `(slot, id)` through `cmp_player`/`pick_player` and the `slot_of` accessor (`player.rs`), never the id alone and never a raw `PlayerSlot.0` read, because a hot-joined id is `{prefab}_{counter}`. A new "first player that..." loop must use `pick_player`/`pick_player_with_slot`, never `.find` in query order. **`PlayerSlot` replaced `PlayerIndex` (S1a):** the slot is unique among live players, decided when a spawn is collected or queued through the one `PlayerSlots` resource (all four assignment sites; `docs/dev/player-spawn-sites.md`), never read as a raw number: `slot_of`, and `PlayerSlot::label()` for the "P{n+1}" text. What is per machine (ring `RenderLayers`, label colour, viewport) is `LocalSeat`, never the slot. A joiner takes a free **open seat** (`OpenSeats`, the scene's `seats:` resolved at its Replace load: the lowest free one for `JoinPlayer`, the named one for `JoinPlayerBySeat`), through the one guard `can_join()`; the split cameras' slots are re-ranked by their owner's seat (`split_viewport_seat_order_system`, `Update`, before `split_screen_viewport_system`), so the viewport order is the seat order.
Designer rule: `docs/30_runtime_events_and_logic.md`, "When two things tie".

## `Interactable`

`interactable: (radius: ..)` on a `PrefabDef`, no collider needed. On the interact key within `radius` it emits
`entity.interacted:{id}`, or `entity.interact_blocked:{id}` instead (never both) when `requires_item` names an item the
player lacks; a blocked press still counts as a hit for miss detection. **One press acts on the nearest `Interactable` in range
only** (per pressing player; `cmp_dist_then_id`, so a tie goes to the first id; a locked nearest swallows the press), and an entity carrying `GameplayHidden`
is skipped. `GameplayHidden` is the simulation's own "hidden by the designer" flag, inserted and removed only by `Action::SetEntityVisible`: never read
`Visibility` in a fixed-tick system (the animation guard hides every `animation_policy` entity at spawn and reveals it after asset IO, so it is not replay-deterministic).
Interactables may overlap. It runs in the fixed tick in `GameStreamSet::Interact` (before the interpreters); `trigger_zone_system` runs in `FixedUpdate`.

<!-- b:524 -->
## Per-entity decay timers use `SetDespawnTimer`

Prefer `Action::SetDespawnTimer` (a `DespawnTimer` component on the target, ticked by `despawn_timer_system`) over
`EmitEventAfterDelay` + `Despawn` for **any** timer whose target's id might later be reused: a delayed event is global
and string-matched with no owner, so a stale timer from an older entity can despawn a newer one that reuses the id.

<!-- b:406 -->
## `RenderLayers` invariants for the party camera

The shared `ActiveCameraMode::Party` camera (`spawn_party_orbit_camera`, also the merged `dynamic` split camera) must
carry `all_ring_layers()` when `own_viewport_only` is true; with implicit layer 0 only it renders **zero** rings the
moment any ring restricts itself to a non-zero layer. Treat this as an invariant if the mechanism is extended.

<!-- b:352 -->
## Target-indicator ring colour

In a single-player scene a ring's colour comes from three-tier precedence: `PrefabDef.indicator_color`, then
`indicator_category` looked up in `TargetIndicatorDef.named_colors`, then `TargetIndicatorDef.color`. **With 2+ players
every ring uses the fixed `PLAYER_LABEL_COLORS` palette instead and the per-target precedence is overridden entirely.**
Two players on the same entity render two coincident rings, one per player colour, with **no deduplication: deliberate**
(a per-target colour could not show whose ring is whose). `target_indicator_system` runs in `Update` and keeps one
`TrackingTarget { target, owner }` per player.

<!-- b:433 -->
`pipeline_warmup_system`'s 4-frame `NoFrustumCulling` pass does not touch `RenderLayers`: a new `RenderLayers` consumer
must not assume warmup covers layer-restricted entities.

<!-- b:439 -->
Bevy's light visibility check intersects the **light's** `RenderLayers` (default layer 0) with the mesh's, so a mesh on
a non-zero layer only is dropped from every layer-0 light's shadow pass. The reserved-layer scheme is therefore only
clean for **unlit** cosmetics (rings are `unlit: true`); restricting a lit prefab to a player layer loses its shadows.

<!-- b:452.rule -->
`target_hud_update_system` is chained `.after(split_screen_viewport_system)` in `lib.rs`, like the corner-label update
system, so there is no stale frame across a `dynamic` split's merge/split transition.

<!-- b:1406 -->
## Per-rank duplication of world-space widgets

`world_label_screen_pos_system` (`lib.rs`) picks, per `WorldLabel`, the `WorldLabelRank`-th active camera whose
`logical_viewport_rect()` contains the projected point. Scene `world_labels:` and per-entity `label:` spawn
`MAX_SPLIT_PLAYERS` (4) rank siblings unconditionally. `stat_label`, the `Ascii`/`Pixel`/`Icon`/`Textured`
`world_stat_bar` styles and `ShowDamagePopup`/`ShowFloatingText` spawn one `WorldLabelRank` sibling per split slot **only
when the scene is split-screen** (`ActiveSplitScreen`/`DynamicSplitConfig` set) and exactly one rank-less entity
otherwise (they are rewritten every frame, so unconditional duplication is pure overhead). **Nameplate anchors are the
only `WorldLabel` widget that stays single-instance** (implicit rank 0: visible in at most one split viewport). A new
world-space widget spawn site must follow the same rank pattern.

<!-- b:1476 -->
`click_select_system` is viewport-aware: it filters active cameras to those whose `logical_viewport_rect()` contains
the cursor (ties by `camera_priority_key`); a click in a region no viewport covers does nothing.

<!-- b:1488 -->
**`nameplate_visibility_system` must read the `NameplateCameraDistance` that `world_label_screen_pos_system` stashes
on the anchor, never re-select a camera** (so the two cannot disagree). No stashed distance means off every active
viewport, which is out of range (hidden).

<!-- b:647 -->
## Animation pipeline rules

**Resume a paused clip before the next `transitions.play()`:** `AnimationTransitions::play` skips the fade-out for an
outgoing clip that `is_paused()`, so it would stay blended at full weight forever; `animation_playback_system` resumes
`last_played` first, and that is required, not cleanup.

<!-- b:658 -->
Seek with `ActiveAnimation::set_seek_time`, **not** `seek_to` (which replays every animation event between the old and
new time). Resolve a seek's clip duration from the live `AnimationGraph`/`AnimationNodeType::Clip`, not from a second
clip-name map that could desync from `node_indices`.

<!-- b:670 -->
`ActiveOverride.seek_fraction`/`.frozen` must stay **durable**, never consumed on first apply: the WASM-only
GLTF-hierarchy-respawn recovery path in `animation.rs` replays `transitions.play()` later, and a one-shot seek would
silently un-freeze a frozen pose (a corpse) on the web.

<!-- b:686 -->
## Dialogue system (`dialogue.rs`)

`DialoguePath(String)` is inserted by the scene loader on entities whose `PrefabDef.dialogue` is set;
`dialogue_tick_system` matches `entity.interacted:{id}` against them and fires `Action::StartDialogue`. It is in
`EmitSet::Dialogue` (last in `Emit`) and `.after(interactable_system)`, in `FixedUpdate`; its timer reads `Time<Fixed>`, never the generic `Time`. `ActiveDialogue` tracks the current
conversation and is cleared on `EndDialogue` and `LoadScene`. `advance_delay_secs` applies only when
`node.choices.is_empty()`. `{self}` in a choice's `do_actions` is replaced with `active.npc_id` by
`substitute_self_in_action()` before queueing. Events: `dialogue.started:{npc_id}`, `dialogue.ended:{dialogue_path}`.
`portrait` is reserved in `DialogueNodeDef` but not rendered; mark it unimplemented in authoring docs.

<!-- b:759 -->
## Deliberately left in `Update`

`targeting.rs`'s click-ray origin and tab-target distance sort (a one-tick error is far under any perceptual
threshold) and `particle_renderer.rs`'s billboard basis (uses only camera rotation) were reviewed and are deliberately
unconverted to the fixed tick. Do not re-investigate them as missed.

<!-- b:765 -->
On a display faster than 64Hz, motion-carrying entities (`motion.rs`) and physics bodies step visibly: a known,
accepted tradeoff, not a bug.

<!-- b:856.rule -->
## Ground detection hard rules (`player.rs`)

**The `jumps_used`/`jump_liftoff_y` reset must read `raw_grounded`, never the coyote-buffered
`LocomotionState.is_grounded`.** A buffer that smooths feel must not leak into a correctness check: with the buffered
value the reset fired on a flat-ground jump while `linvel.y` was still positive. The buffered value is fine for
`animation_resolver.rs`'s jump/land clip choice; the reset's grace/velocity/liftoff-height gate keeps `raw_grounded`.

<!-- b:779 -->
`jumps_used` is **not** reset on a `!was_grounded && is_grounded` edge (an edge-triggered reset can starve permanently if the
edge never fires); the landing animation request (`jump_exit`) still fires on that real edge. The reset is a separate
level-gated check re-evaluated every tick. A surface steeper than `CharacterController.max_walkable_slope_deg` (default 45;
`>= 90.0` restores the old proximity-only behaviour) never counts as grounded.

<!-- b:815 -->
`CharacterController.jump_air_grace` (a `FixedUpdate` tick countdown set when the jump fires) is derived analytically by
`jump_air_grace_ticks()` from the jump's own velocity, `GRAVITY` and the controller's `collider_radius`/`ground_cast_length`:
**never a separate hand-tuned constant**, which would drift from a project's authored values. While it is positive a grounded
reading is not even considered a landing.

<!-- b:950 -->
In the `ground_cast` re-query loop a hit may be excluded only if **both** conditions fail: it is not underfoot (contact at or
under `feet_pos.y + collider_radius * 0.5`) **and** it is not walkable (`is_walkable_contact`). "Not underfoot" alone imposes a
hidden 60-degree slope ceiling independent of `max_walkable_slope_deg` and ungrounds genuine floor contacts after a teleport or
`at_entity` placement; requiring both keeps the loop monotone and keeps the `>= 90.0` escape hatch exact.

<!-- b:912 -->
`can_jump`'s first-jump branch is `raw_grounded || (coyote_ticks_remaining > 0 && jumps_used == 0)`; the airborne
(double-jump) branch has no buffering and depends only on `raw_grounded`. **The coyote buffer may only ever unlock a
first jump (`jumps_used == 0`); gating the grounded branch on the buffered value without that qualifier makes
a double jump unreachable for the whole coyote window.**

<!-- b:929 -->
**The ground shape-cast must `.exclude_sensors()` and must `normalize_or_zero()` a hit normal before using it.** A
nearby prop's `trigger_zone` sensor can otherwise be swept like geometry: the cast starts embedded, its `toi == 0`
penetrating hit beats the real floor, and the radial normal reads as an unwalkable wall (the player plays the falling
animation on flat ground near any such prop). A penetrating hit's normal is not unit length, so a bare
`.dot(Vec3::Y).acos()` biases the angle toward 90 degrees. Any new physics query here follows the same rule. See
`tests/prop_ground_veto_tests.rs`.

<!-- b:206 -->
## Action-bar slot cost

A slot's cost check and its deferred deduct action's stat key are resolved **once** per firing slot (`resolve_cost_source` in
`action_bar.rs`) and reused for both, so the two can never disagree about which stat pool the cost hits.

<!-- b:1224 -->
**The player `Friction` coefficient is `PLAYER_IDLE_FRICTION` (0.15, `player.rs`) only while
`raw_grounded && !loco.moving`, and `0.0` otherwise**, re-synced every tick by `player_movement_system`; the initial
value is set in `spawn_player_entity_core`. Never apply it unconditionally: Rapier's Coulomb friction at a wall
contact resists the full tangent plane, crushing jump height by up to ~83% (`tests/wall_friction_tests.rs`). GLB and
primitive collider sizing deliberately stay different (capsule from `movement` config vs the prefab's `shape`).

<!-- b:1027 -->
## Terrain generation is async

Use `AsyncComputeTaskPool` and poll `Task` components; never block the main thread on terrain mesh generation.

<!-- b:1331 -->
## Split-screen camera prefabs

The co-op layout is the **scene's** `screen_layout:` (`Split` / `Shared` / `Single`), never a prefab field (a leftover
`split:`/`party:` on a prefab fails the catalog parse). Only the **first** player-tagged scene entity's prefab supplies the
tuning of the shared / merged camera, so `entities:` order still matters in local co-op; every split player still gets a real `ActiveCameraMode::Orbit` from their own `camera` block. A shared
mouse would drive every split camera, so **every split-screen player prefab must set all three of
`zoom_speed: 0.0`, `orbit_button: "None"` and `character_rotate_button: None`**: `character_rotate_button` is a
separate switch (default right-mouse) that otherwise spins every split player's character at once.

## Orbit camera: yaw is an offset from the character's facing

`OrbitState.yaw_offset` is the camera's angle **relative to the character**; `camera_orbit_system` (`Update`) builds the pose from
`character_yaw(Transform.rotation) + yaw_offset` (pure `orbit_camera_position`), so any turn (fixed-tick `Turn`, right-drag) takes the camera
along (Bevy forward is -Z, the camera sits at +Z, so offset 0 is behind). The button in `character_rotate_button` turns only the character
(the one presentation-side write to the character, the known replay gap, which must not grow); another `orbit_button` button changes
`yaw_offset`; every orbit button changes pitch. `CameraConfig.initial_yaw` is relative too. `recenter` (`RecenterDef`, `when` Never/Moving/Always,
`delay_secs`, `speed_deg`) decays `yaw_offset` to 0 through the pure `recenter_step` after `OrbitState.idle_secs` (time since a look input: offset drag,
look keys, pad stick Y after `look_stick` with `right_stick_deadzone`; stick X is `Turn`, not look). `Moving` reads `LocomotionState.moving` (written in FixedUpdate, read here in Update).
Presentation only: nothing here feeds the sim digest. `orbit_state_from_config` is the one builder (spawn and `apply_camera_mode` both use it).
`click_select_capture_system` decides a left click on release below `SELECT_DRAG_PIXELS` of pointer travel (`ClickGesture`, capture layer, recorded
in `SimInput`), because the left button also orbits.

**Camera reset** (`camera_reset` key, `gamepad_camera_reset` button, R3 by default; both resolved at spawn onto `OrbitState.camera_reset_key` /
`camera_reset_button`): in `camera_orbit_system` only, so First-person, Flycam, Fixed, Follow and Party/Shared cameras ignore it. It snaps `yaw_offset` to 0 and
`pitch` to `initial_pitch` (radius untouched, `idle_secs` cleared, counts as look input) and is gated on `sim.is_running()` explicitly: the other orbit inputs freeze
in a pause only because they scale by `Res<Time>`, a snap is not time-scaled. The pad press is `Gamepad::just_pressed` through the target's `BoundGamepad`
(fine in `Update`; the polled-edge rule is for `FixedUpdate`), so each seat's R3 resets only its own camera. Presentation only: no digest, not in replay.

<!-- b:1359 -->
## Keyboard camera look

`orbit_button: "None"` disables only mouse orbit. Each player's `InputMap.camera_left/right/up/down` (renamed from `look_*`) are
pre-resolved at spawn onto `OrbitState.camera_*_key` and applied in `camera_orbit_system` independent of the mouse gate; `CameraConfig.look_speed`
(rad/s, default 2.0) is the rate of the `camera_*` keys and the right stick, deliberately not `orbit_speed` (a mouse-pixel multiplier). Pitch direction is pinned
to the mouse convention (`camera_up` raises `pitch` toward `max_pitch`) by a regression test. `Party` has no equivalent
(no single owner).

<!-- b:1374 -->
`Action::CameraShake`'s camera query must stay `Or<(With<OrbitCameraMode>, With<PartyCameraMode>)>` and must **exclude**
`Fixed`/`FirstPerson`/`Flycam`: a flycam scene must keep the explicit "no orbit camera" `warn!`, because
`fly_camera_system` runs after the shake and rewrites `Transform::rotation` every frame.

<!-- b:1383 -->
## `SetCameraMode` and the camera-mode registry

The runtime switch is in `action_executor.rs`; `entity_spawner.rs::apply_camera_mode` is its switch-time analog of the
spawn-time arms in `spawn_active_camera_for_player` (some duplication, logged in `planning/claude_suggestions.md`).
- `AuthoredCameraMode` (starting mode, written once at spawn, never mutated) and `ActiveCameraMode` (live state) are
  **separate on purpose**: `SetCameraMode(mode: "default")` resolves against the former, everything else against
  `LoadedCameraModes` (the scene's registry, inserted in `scene_loader.rs`'s Replace branch only).
- `camera_blend_system` blends the rendered pose/FOV toward whatever the new mode's own system computed this frame, so
  it **must run after every per-mode camera system**: it is the last camera entry in `lib.rs`'s `Update` chain, right
  before `animation_playback_system`. Player input is not suppressed during a blend (a v2 simplification).
- `CameraModeOverride` is on a camera only while a registry-preset switch is active; `dynamic_split_screen_system`
  skips its automatic merge/split `is_active` toggle on any camera that has it.

<!-- b:1530.rule -->
## Gamepad consumers take `Option<&BoundGamepad>`

`input_translator_system`, `tab_targeting_system`, `interactable_system` and `action_bar_input_system` take
`Option<&BoundGamepad>`, **never a required `&BoundGamepad`** (a required one silently drops any test-built player
missing it from the whole query tuple, not just gamepad logic), and look the pad up with
`bound.and_then(|b| b.0).and_then(|e| gamepad_query.get(e).ok())`: no sorting and no positional lookup (`input_translator_system` does that lookup only for held state, the sticks and `pressed`; its polled edges, jump and the run toggle, come from `SimInput` keyed by the pad `Entity`, see `../runtime/CLAUDE.md`). `camera_orbit_system`
has no player entity in its query, so it resolves through a disjoint `Query<&BoundGamepad>` via `CameraTargets`. The
binding invariants themselves are in `../runtime/CLAUDE.md`.

<!-- b:1638 -->
## View-box clamp

`GameSceneV2.max_view_box` is read into `ActiveViewBox` on scene load (cleared on `LoadScene`).
`player_view_box_clamp_system` (`FixedUpdate`, after `player_movement_system`) clamps every `CharacterController`'s XZ
into the box and **zeroes the clamped axis's `Velocity.linvel`**; without that Rapier keeps integrating the outward
velocity and the player jitters against the edge.

<!-- b:1731 -->
## Particle pipeline warmup

Pool group entities are created lazily on first use (spawned with a permanent `NoFrustumCulling`, which `pipeline_warmup_system` never strips), so it cannot pre-warm them, and each new
material/blend combination (additive, blend, `PoolFlameMaterial`) compiles a pipeline synchronously on WASM (about
300-1000 ms). Fire one `SpawnEffect` per variant you use during scene load (at `y=-100`, next to `PreloadScene`/
`PreloadPrefab`; recipe in `docs/20_data_formats.md`, "Warming up particle pipelines"). **Those warmup effects are real particle allocations and consume `ParticleBudget`:** use low-count
effects, fire them on `scene.ready` before continuous emitters fill the pool, or size the budget for them.
