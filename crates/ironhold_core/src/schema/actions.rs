use bevy::prelude::*;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Action {
    /// Replace the current scene with the given `.scene.ron`. Also **releases a designer pause** (`PauseGame`/
    /// `TogglePause`) when the new scene loads, so a Retry or "main menu" button in a paused state never boots the
    /// new scene frozen. To start a scene paused, run `PauseGame` from its `scene.ready:<scene>` rule. Example:
    /// `LoadScene("scenes/main.scene.ron")`.
    LoadScene(String),
    /// Closes the app. Only the native runner can: a browser tab cannot close itself, so on the web (`QuitSupport(false)`) `Quit` does
    /// nothing but emit the event `app.quit_unsupported` (once per action), which a rule may bind (for example to `LoadScene` the start menu).
    /// Give a Quit `Button` `requires_quit: true` so it is not shown where quitting is impossible.
    Quit,
    Log(String),
    /// Spawn a prefab by ID.
    /// - `id` — optional stable handle for later `Despawn`; auto-generated if omitted. Supports
    ///   `{self}`/`{target}` substitution — resolved earlier, by the interpreter systems, so this
    ///   only works when the action is queued via an entity's own `.behavior.ron` (`{self}`) or a
    ///   rule/state-machine action with a live `CurrentTarget` (`{target}`); a dialogue choice's
    ///   `do_actions` does not currently resolve `{self}` here — see `capabilities/dialogue.rs`.
    ///   Also supports `{new_id}` (resolved here, at spawn time, downstream of the above) — a
    ///   fresh, monotonically increasing counter value, unique among ids produced by `{new_id}`
    ///   or the auto-generated fallback within the current scene. It does **not** guard against
    ///   colliding with a hand-authored literal id of the same shape (e.g. `id: "crate_{new_id}"`
    ///   can still collide with a scene-placed entity literally named `"crate_1"`) — the same
    ///   collision risk any static id already has, just not eliminated by this token. Repeated
    ///   `{new_id}` occurrences in one `id` all resolve to the same counter value (one id per
    ///   spawn). An id built with `{new_id}` cannot be referenced by literal string from another
    ///   RON file — only the spawned entity's own behavior (`{self}`) or the current target
    ///   (`{target}`) can address it afterward. Shares its counter with the auto-generated
    ///   fallback used when `id` is omitted entirely; resets on `LoadScene` (safe — no spawned
    ///   entity survives a scene transition anyway).
    /// - `position` — explicit world-space position `(x, y, z)`; takes precedence over `spawn_point`.
    /// - `spawn_point` — name of a spawn point defined in the scene's `spawn_points` map.
    ///   If neither `position` nor `spawn_point` is given, the entity spawns at the world origin.
    /// - `yaw_deg` — optional Y-axis rotation in degrees (0 = model default facing, 90 = 90° clockwise).
    ///   Covers N/S/E/W compass orientations. Defaults to 0 if omitted.
    /// - `at_entity` — spawn ID of a live entity to copy the full transform from (resolved via
    ///   `SpawnRegistry` → `GlobalTransform::compute_transform()`, same registry lookup
    ///   `SpawnEffect`'s `entity` field uses) — position, rotation, *and* scale, not just
    ///   position and facing; harmless for a unit-scale, upright source entity but worth knowing
    ///   if the source has a non-default scale or pitch/roll. Takes precedence over
    ///   `position`/`spawn_point` for position, and over `yaw_deg` for rotation — one field
    ///   captures both. Supports `{self}`/`{target}` substitution. If the named entity can't be
    ///   resolved and neither `position` nor `spawn_point` is also given, the spawn is skipped
    ///   with a warning rather than falling back to the world origin.
    Spawn {
        prefab: String,
        #[serde(default)]
        id: Option<String>,
        #[serde(default)]
        position: Option<(f32, f32, f32)>,
        #[serde(default)]
        spawn_point: Option<String>,
        #[serde(default)]
        yaw_deg: Option<f32>,
        #[serde(default)]
        at_entity: Option<String>,
        /// A player prefab only: the seat it takes (`"p1"` to `"p4"`). Left out means p1. Refused with a warning when that seat is already
        /// filled or reserved (a second `Spawn(seat: "p1")` in one action list, a live p1); `Despawn` the old player first. A `seat:` on a
        /// prefab that is not a player is ignored with a warning (an error in `validate`).
        #[serde(default)]
        seat: Option<crate::schema::seat::SeatRef>,
    },
    /// Despawn a previously spawned entity by the ID used in Spawn.
    Despawn(String),
    /// Arm a self-contained despawn timer directly on an entity: after `delay_secs` of real time,
    /// that entity despawns automatically, no event round-trip required. Re-arming (calling this
    /// again on the same entity) overwrites any previous countdown rather than stacking.
    /// - `entity` — spawn ID to resolve via `SpawnRegistry`. Supports `{self}`/`{target}`.
    /// Prefer this over `EmitEventAfterDelay` + a `Despawn` reacting to a global string event for
    /// any timer whose derived spawn ID might be reused by a *later*, unrelated entity (e.g. a
    /// disposable prop respawned under the same id) — a global delayed event has no owner and
    /// will match whichever entity currently holds that id when it fires, not necessarily the one
    /// that armed it. This timer lives on the entity itself, so it is inert once that entity is
    /// gone and can never affect a different entity that later reuses the same id.
    SetDespawnTimer {
        entity: String,
        delay_secs: f32,
    },
    PlayAnimation(String),
    /// Play a one-shot sound effect by catalog key.
    /// `volume` (0.0–1.0) multiplies the entry's catalog volume. Defaults to 1.0 when omitted.
    PlaySound {
        key: String,
        #[serde(default = "default_action_volume")]
        volume: f32,
    },
    /// Play an audio file in a loop as background music. Stops any currently playing music.
    /// `volume` (0.0–1.0) multiplies the entry's catalog volume. Defaults to 1.0 when omitted.
    PlayMusicLoop {
        key: String,
        #[serde(default = "default_action_volume")]
        volume: f32,
    },
    /// Stop the currently playing background music.
    StopMusic,
    /// Load a scene on top of the current one without unloading the game world.
    /// Only the UI section of the overlay scene is spawned; 3D entities are ignored.
    /// Entities are tagged OverlayEntity and removed by UnloadOverlay or any full LoadScene.
    /// A transparent full-screen backdrop is automatically spawned beneath the overlay content,
    /// blocking pointer events so base-scene buttons are not clickable through the overlay.
    LoadSceneOverlay(String),
    /// Remove all OverlayEntity entities (dismiss the current overlay).
    UnloadOverlay,
    /// If an overlay is currently active: unload it. Otherwise: load the given path as an overlay.
    /// Use this for ESC-style toggles so the same key/button opens and closes the overlay.
    ToggleOverlay(String),
    /// Set global audio volume. Value is 0–100 (percent).
    /// Scales against the project's `max_volume` ceiling — `SetVolume(100)` equals `max_volume`, not 1.0.
    /// Emits the `audio.volume_changed` pipeline event.
    SetVolume(u8),
    /// Toggle the global mute state.
    /// Muting sets `GlobalVolume` to 0 and emits `audio.muted`.
    /// Unmuting restores `GlobalVolume` to `active_fraction * max_volume` and emits `audio.unmuted`.
    ToggleMute,
    /// Re-emit the current audio mute state as a pipeline event without changing it.
    /// Emits `audio.muted` if currently muted, `audio.unmuted` if not.
    /// Use in state `entry_actions` alongside a `global_on` bridge to ensure bound labels
    /// reflect the true state on every state entry — including the first project load where
    /// no toggle has yet fired.
    SyncAudioState,
    /// Toggle the local player's own nameplate visibility as a runtime preference, independent
    /// of the scene-authored `NameplateOptionsDef.show_player_nameplate` default. Flips
    /// `PlayerNameplatePreference` and emits `nameplate.own_shown` / `nameplate.own_hidden`.
    /// Has no effect on NPC/prop nameplates (`show_nameplates`/`faction_filter`), and is
    /// overridden by an explicit per-prefab `nameplate: Some(true)`/`Some(false)` on the
    /// player prefab, same precedence as `show_player_nameplate` itself.
    ToggleOwnNameplate,
    /// Pre-load a scene asset into the cache so it's ready instantly when first needed.
    /// Takes a project-relative path to a `.scene.ron`. Does not spawn or transition; purely
    /// warms the cache so a subsequent `LoadScene` resolves instantly.
    PreloadScene(String),
    /// Pre-load a prefab's GLB model so the first `Spawn` of that prefab doesn't block the
    /// game loop with asset decode on the WASM main thread. Takes a prefab key (as defined in
    /// `prefabs.ron`). Fire on `scene.ready:{name}` so the GLB is warm before the player
    /// can trigger a spawn. Does not create any visible entity.
    PreloadPrefab(String),
    /// Pre-load a model catalog GLB so the GLTF file (and all animation clips inside it) is
    /// decoded before it is first needed. Takes a model catalog key (as defined in `assets.ron`
    /// under `models:`). Especially useful for animation-source GLBs that have no prefab entry.
    /// Stores the handle in `PreloadedGlbHandles` alongside `PreloadPrefab` handles; cleared on
    /// `LoadScene`. Does not create any visible entity.
    PreloadGlb(String),
    /// Set a named runtime variable to a string value.
    /// The value is stored in `GameVariables` and readable by data-bound UI labels.
    /// Example: `SetVariable("level", "2")` or `SetVariable("player_name", "Hero")`.
    SetVariable(String, String),
    /// Add (or subtract if negative) a numeric delta to a named variable.
    /// The variable is parsed as `i32`; missing or unparseable values default to `0`.
    /// Example: `IncrementVariable("score", 10)` awards 10 points;
    ///          `IncrementVariable("score", -5)` deducts 5.
    IncrementVariable(String, i32),
    /// Play an animation clip on a specific entity identified by its spawn ID.
    /// Use `target: "{self}"` inside behavior files — the entity FSM interpreter
    /// substitutes `{self}` with the entity's spawn ID before queuing the action.
    ///
    /// `start_at_fraction` (0.0–1.0, a *fraction* of the clip's duration, not seconds) seeks
    /// into the clip before playback starts — e.g. `1.0` starts at the final frame. `freeze`
    /// (default `false`) pauses the clip instead of letting it continue playing — at
    /// `start_at_fraction` if given, otherwise at `0.0` (a "hard stop on the first frame" use).
    /// The two are independent: `freeze: true` with no `start_at_fraction` is a legitimate,
    /// fully-supported combination, not a no-op. Both default to "play from the start, keep
    /// playing" — identical to the pre-existing behavior. Only available on `PlayAnimationOn`,
    /// not the broadcast `PlayAnimation(String)` (a tuple variant — adding fields to it would
    /// break every existing call site); target the player explicitly
    /// (`PlayAnimationOn(target: "player_01", ...)`) if seeking/freezing is needed there.
    ///
    /// If the resolved override also has its own `duration: Some(_)` (see
    /// `AnimationOverrideDef`), that timer still auto-expires on schedule regardless of
    /// `freeze` — the override clears and playback falls back to the base/idle clip. `freeze`
    /// does not cancel or extend an override's own expiry.
    /// Example: `PlayAnimationOn(target: "{self}", clip: "death", start_at_fraction: 1.0, freeze: true)`.
    PlayAnimationOn {
        /// Spawn ID of the target entity, or `"{self}"` inside behavior files.
        target: String,
        /// Name of the animation clip to play.
        clip: String,
        /// Fraction (0.0–1.0) of the clip's duration to start playback at. Defaults to `0.0`
        /// (start of clip). Values outside `[0.0, 1.0]` are clamped with a runtime warning
        /// (`ironhold_cli validate` also rejects them outright at design time).
        #[serde(default)]
        start_at_fraction: Option<f32>,
        /// If `true`, pause the clip at `start_at_fraction` (or `0.0` if unset) instead of
        /// continuing playback.
        #[serde(default)]
        freeze: bool,
    },
    /// Emit a `GameEvent::Trigger` with the given name.
    /// Inside behavior files, `{self}` in the event name is replaced with the entity's
    /// spawn ID before the event is written, allowing reusable behavior-driven signals.
    EmitEvent(String),
    /// Add `delta` to a named stat (defined in `stats.ron`). Clamps to `[min, max]`.
    /// Negative delta reduces the stat and resets the regen cooldown.
    /// Example: `ModifyStat(key: "health", delta: -25.0)`.
    ModifyStat {
        key: String,
        delta: f32,
    },
    /// Set a named stat to an absolute value (defined in `stats.ron`). Clamps to `[min, max]`.
    /// Example: `SetStat(key: "health", value: 100.0)`.
    SetStat {
        key: String,
        value: f32,
    },
    /// Apply a named modifier template (defined in `stats.ron`) to its target stat.
    /// Multiple applications stack according to the modifier's `stack_rule`.
    /// Timed modifiers expire automatically; permanent ones persist until `RemoveModifier`.
    /// Example: `ApplyModifier(modifier_key: "speed_boost")`.
    ApplyModifier {
        modifier_key: String,
    },
    /// Remove all active instances of a named modifier from its target stat.
    /// Emits `stat.modifier.removed:{modifier_key}` when at least one instance was removed.
    /// No-op if the modifier is not currently active.
    /// Example: `RemoveModifier(modifier_key: "poison")`.
    RemoveModifier {
        modifier_key: String,
    },
    /// Spawn a floating damage number above a named entity.
    /// Positive `amount` renders in green (healing); negative in red (damage).
    /// The number rises ~1.5 m over 1.2 s then despawns automatically.
    /// Inside behavior files, `{self}` in `entity` is resolved to the entity's spawn ID.
    /// Example: `ShowDamagePopup(entity: "{self}", amount: -25.0)`.
    ShowDamagePopup {
        entity: String,
        amount: f32,
    },
    /// Show a floating text label above a named entity.
    /// The label rises and fades using the same animation as `ShowDamagePopup`.
    /// Colour is warm yellow; use `ShowDamagePopup` when you need green/red numeric feedback.
    /// Inside behavior files, `{self}` in both `entity` and `text` is resolved to the spawn ID.
    /// `offset` overrides `DamagePopupStyle.spawn_offset` when set — use to avoid stacking.
    /// Example: `ShowFloatingText(entity: "player_01", text: "Speed Boost!", offset: (0.0, 2.5, 0.0))`.
    ShowFloatingText {
        entity: String,
        text: String,
        #[serde(default)]
        offset: Option<(f32, f32, f32)>,
    },
    /// Show or hide a spawned entity by its ID.
    /// `visible: true` restores the entity; `visible: false` hides it (entity remains in ECS).
    /// World labels (health bars, stat labels) tracking the entity are hidden automatically.
    /// Gameplay effect: a hidden entity is skipped by the interact key and by Tab/click/crosshair targeting (a target held on it clears), and a hidden NPC
    /// stands still and ignores hits, `npc.dead` and `npc.revive` sent while hidden. It stays hidden when its model finishes loading. Colliders, `trigger_zone`,
    /// collectibles and NPC detection of a hidden player ignore it. Shown again (`visible: true`) it is interactable and targetable again.
    /// Inside behavior files, `{self}` in `entity` is resolved to the entity's spawn ID.
    /// Example: `SetEntityVisible(entity: "{self}", visible: false)`.
    SetEntityVisible {
        entity: String,
        visible: bool,
    },
    /// Show or hide a UI node by its scene `id`; a `Group` hides its whole subtree.
    /// `visible: false` sets `Display::None` (the node stops taking flex space and cannot be
    /// clicked); `visible: true` restores it. Applies to every live node with that `id` (base
    /// scene and open overlay alike) and is a silent no-op if none exists yet, so author initial
    /// hides on `scene.ready:<scene>`. Not in the same list as `LoadScene`/`LoadSceneOverlay` (the
    /// new UI does not exist yet), and overlay nodes cannot start hidden (overlays fire no
    /// `scene.ready`). Not for panels or the `ActionBar` (validate rejects them);
    /// the `id` is a literal UI id, `{self}`/`{target}` are not substituted. Hidden state resets
    /// on `LoadScene`.
    /// Example: `SetUiVisible(id: "station_b", visible: false)`.
    SetUiVisible {
        id: String,
        visible: bool,
    },
    /// Emit a `GameEvent::Trigger` with the given name after a delay (in seconds).
    /// The event is buffered in `DelayedEventQueue` and fired by `tick_delayed_events_system`.
    /// Cleared on `Action::LoadScene` so no stale events fire after a scene transition.
    /// Inside behavior files, `{self}` in `event` is resolved to the entity's spawn ID.
    /// Example: `EmitEventAfterDelay(event: "entity.respawning:{self}", delay_secs: 15.0)`.
    EmitEventAfterDelay {
        event: String,
        delay_secs: f32,
    },
    /// Spawn a named particle burst effect defined in `AssetCatalog.effects`.
    /// Position resolution precedence:
    ///   1. `entity` (spawn ID, resolved via `SpawnRegistry` → `GlobalTransform`) + `EffectDef.offset`
    ///   2. `position` (explicit world coords) + `EffectDef.offset`
    ///   3. Neither given → no-op with a warning logged
    /// If both `entity` and `position` are given, `entity` wins and a warning is logged.
    /// Inside behavior files, `{self}` in `entity` is substituted with the entity's spawn ID.
    /// Example: `SpawnEffect(key: "hit_spark", entity: "{self}")`.
    SpawnEffect {
        key: String,
        #[serde(default)]
        position: Option<(f32, f32, f32)>,
        #[serde(default)]
        entity: Option<String>,
    },
    /// Spawn a flat textured quad on the ground plane. Used for AoE circles, cast indicators,
    /// impact splats, and persistent debuff zones.
    ///
    /// - `key` — decal catalog key defined in `assets.ron decals` map.
    /// - `entity` — if set, the decal XZ position tracks this entity each frame.
    ///   Use `"{self}"` in behavior files. Mutually exclusive with `position`; `entity` wins.
    /// - `position` — explicit world-space origin `(x, y, z)`. The y component is ignored;
    ///   decals always float at y=0.02 above the ground.
    /// - `radius` — decal radius in metres (scales the quad uniformly in XZ).
    /// - `duration_secs` — lifetime in seconds before the decal despawns.
    /// - `color` — RGBA tint `(r, g, b, a)` in linear 0–1 range. Defaults to opaque white.
    /// - `pulse_speed` — cycles per second for opacity heartbeat. 0.0 = no pulse.
    ///
    /// Example:
    /// ```ron
    /// ProjectDecal(key: "aoe_fire_circle", entity: "boss_01", radius: 3.0,
    ///              duration_secs: 5.0, color: (1.0, 0.4, 0.1, 0.7), pulse_speed: 0.8)
    /// ```
    ProjectDecal {
        key: String,
        #[serde(default)]
        entity: Option<String>,
        #[serde(default)]
        position: Option<(f32, f32, f32)>,
        radius: f32,
        duration_secs: f32,
        #[serde(default = "default_decal_color")]
        color: (f32, f32, f32, f32),
        #[serde(default)]
        pulse_speed: f32,
    },
    /// Set the global particle quality level. Scales particle counts for all subsequent
    /// `SpawnEffect` calls. Does not affect already-spawned particles.
    /// `High` (default) = full count; `Minimal` = 0.25× count, minimum 1 per layer.
    /// Persists across scene transitions — call again to restore full quality.
    /// Example: `SetParticleQuality(Low)`.
    SetParticleQuality(crate::schema::catalog::QualityLevel),
    /// Set `CurrentTarget` to the given spawn ID and emit `target.changed:{id}`.
    /// Cleared automatically on `LoadScene`. Use `ClearTarget` to remove the selection.
    /// Example: `SetTarget("enemy_01")`.
    SetTarget(String),
    /// Clear `CurrentTarget` and emit `target.cleared`.
    /// Also cleared automatically on `LoadScene`.
    ClearTarget,
    /// Instantly teleport a spawned NPC entity back to its scene-placed origin and zero its velocity.
    /// Call before `SetEntityVisible(visible: true)` so the entity appears at its spawn point
    /// rather than wherever it died. Warns and no-ops for non-NPC entities (requires `NpcAgent`).
    /// Inside behavior files, `{self}` is substituted with the entity's spawn ID.
    /// Example: `ResetToSpawn("{self}")`
    ResetToSpawn(String),
    /// Apply a procedural position shake to the active orbit camera for `duration_secs` seconds.
    /// `intensity` is the peak displacement in world-space metres (typically 0.05–0.3).
    /// Re-triggering while a shake is active restarts it with the new parameters.
    /// No-op (with a warning) in scenes that use a flycam instead of an orbit camera.
    /// `seat` (**v2**) targets one seat's camera(s) in local co-op — omitted shakes
    /// every active orbit/party camera.
    /// Example: `CameraShake(duration_secs: 0.4, intensity: 0.15)`
    /// Example (co-op, seat p1's viewport only): `CameraShake(duration_secs: 0.4, intensity: 0.15, seat: "p1")`
    CameraShake {
        duration_secs: f32,
        intensity: f32,
        #[serde(default)]
        seat: Option<crate::schema::seat::SeatRef>,
    },
    /// Switch a camera's active mode at runtime (**v2**). `mode` is either the reserved key
    /// `"default"` (restores the camera's own scene-authored starting mode — see
    /// `AuthoredCameraMode`) or a key from the current scene's `GameSceneV2.camera_modes` registry.
    /// `seat`: omitted targets every active camera; `seat: "p2"` targets only that seat's
    /// camera (local co-op) — `warn!`+no-op if nobody has joined that seat yet or it
    /// owns a shared party camera (no single per-player camera to retarget there).
    /// Example: `SetCameraMode(mode: "cutscene_fixed")`
    /// Example (co-op, seat p2's viewport only): `SetCameraMode(mode: "topdown", seat: "p2")`
    SetCameraMode {
        mode: String,
        #[serde(default)]
        seat: Option<crate::schema::seat::SeatRef>,
    },
    /// Open the dialogue panel and begin playing a `.dialogue.ron` conversation.
    /// `npc_id` is the spawn ID of the NPC entity; `dialogue_path` is the project-relative path
    /// to the `.dialogue.ron` file. The dialogue_tick_system handles this via the
    /// auto-wire path (entity.interacted:{id} on entities with `PrefabDef.dialogue` set) but
    /// designers can also fire it directly from state_machine.ron.
    StartDialogue {
        npc_id: String,
        dialogue_path: String,
    },
    /// Advance the current dialogue to the next node.
    /// No-op when no dialogue is active or when the current node has unresolved choices.
    AdvanceDialogue,
    /// Close the current dialogue panel immediately.
    /// No-op when no dialogue is active. Emits `dialogue.ended:{path}` into the pipeline.
    EndDialogue,
    /// Add items to an entity's inventory.
    /// `entity: "player"` routes to `PlayerInventory` (persistent across scenes).
    /// Any other value routes to the entity's `Inventory` component by spawn ID.
    /// Emits `inventory.added:{entity}:{item_key}:{count}` for what was added (the count that actually fit).
    /// Emits `inventory.full:{entity}` when part or all of it did not fit (the rest is not added).
    /// A currency item (`ItemDef.currency_stat`) given to `"player"` credits that stat instead of using a slot,
    /// up to the stat's max, and still emits `inventory.added:player:{item_key}:{credited}`.
    AddItem {
        entity: String,
        item_key: String,
        #[serde(default = "one_u32")]
        count: u32,
    },
    /// Remove items from an entity's inventory. By default removes all held if count exceeds what's held.
    /// `entity: "player"` targets `PlayerInventory`; any other value targets the entity's `Inventory`.
    /// Emits `inventory.removed:{entity}:{item_key}:{actual_count}` on success. When nothing is removed (none held,
    /// or `all_or_nothing: true` and fewer than `count` held, in which case nothing at all is removed) it emits
    /// `inventory.remove_failed:{entity}` and `inventory.remove_failed:{entity}:{item_key}` instead, never the success event.
    RemoveItem {
        entity: String,
        item_key: String,
        #[serde(default = "one_u32")]
        count: u32,
        #[serde(default)]
        all_or_nothing: bool,
    },
    /// Transfer items from one entity's inventory to another.
    /// `from` / `to` each accept `"player"` or a spawn ID.
    /// Moves what fits and leaves the rest in the source (nothing is destroyed). Emits
    /// `inventory.transferred:{from}:{to}:{item_key}` only when something moved, `inventory.full:{to}` when part of
    /// it did not fit, and `inventory.transfer_failed:{from}:{to}:{item_key}` when nothing moved. A currency item
    /// sent to `"player"` credits its stat instead of using a slot.
    TransferItem {
        from: String,
        to: String,
        item_key: String,
        #[serde(default = "one_u32")]
        count: u32,
    },
    /// Show the `InventoryPanel` UI node for the player's inventory.
    OpenInventory,
    /// Hide the `InventoryPanel` UI node.
    CloseInventory,
    /// Toggle the `InventoryPanel`: show it if hidden, hide it if visible.
    ToggleInventory,
    /// Populate the `ShopPanel` UI node with the given merchant's stock and show it.
    /// The argument is the merchant entity's spawn ID.
    OpenShop(String),
    /// Hide the `ShopPanel` UI node.
    CloseShop,
    /// Buy one unit of `item_key` from the currently open shop, all or nothing: the stock, the gold and the bag
    /// slot are checked together (in that order) and nothing changes unless all three work. The currency is the
    /// primary player's own stat if it has one, otherwise the shared pool. No-op with a warning if no shop is open
    /// or the item is not in the merchant's list.
    /// Success: `item.bought:{item_key}` and a "Bought X!" message. Failures (never `item.bought`), each with a
    /// short built-in message: `shop.sold_out` + `shop.sold_out:{item_key}`; `shop.insufficient_funds` +
    /// `shop.insufficient_funds:{item_key}`; `shop.no_room:{item_key}` + `inventory.full:player`.
    BuyItem(String),
    /// Use one of `item_key` (an `items.ron` key) from the player's bag: take `use.consume` units (none for `consume: 0`)
    /// and, only if that worked, run the item's `use.do_actions` immediately afterwards (before anything else already
    /// queued), with `{self}` as the primary player. Clicking or right-clicking an item in the inventory does this unless
    /// your `state_machine.ron` binds `ui.button_pressed:use_item:{item_key}`.
    /// Success: `item.used:{item_key}`. Failure (not held, no `use:` block, unknown item), never `item.used`:
    /// `item.use_failed` and `item.use_failed:{item_key}`.
    UseItem(String),
    /// Sell `count` (default 1) of `item_key` from the player's bag to the currently open shop, or every unit of it across
    /// all stacks with `all: true`. All or nothing. The price per unit is the merchant's own `ShopEntry.sell_price` for the item,
    /// otherwise the item's `sell_price` in items.ron; an item with neither (or `0`) is not bought. The merchant pays in its
    /// `currency_stat` (the primary player's own stat if it has one, otherwise the shared pool). The stock is not changed
    /// (there is no buy-back). Choosing Sell in the bag menu does this unless your `state_machine.ron` binds
    /// `ui.button_pressed:sell_item:{item_key}` (one unit) or `ui.button_pressed:sell_stack:{item_key}` (the clicked stack).
    /// Success: `item.sold:{item_key}` and a "Sold X for N gold" message. Refused (changes nothing, never `item.sold`):
    /// `item.sell_refused` + `item.sell_refused:{item_key}` when no shop is open, the item is unknown or not bought here, not
    /// enough is held, `count` is 0 without `all`, or the payment would pass the currency stat's maximum.
    SellItem {
        item_key: String,
        #[serde(default = "one_u32")]
        count: u32,
        #[serde(default)]
        all: bool,
    },
    /// Destroy `count` (default 1) of `item_key` from the player's bag, or every unit across all stacks with `all: true`. All
    /// or nothing, no payment. Never asks for confirmation (the bag menu does that before it fires the event). Refused for an
    /// item with `destroyable: false`. Choosing Destroy in the bag menu does this unless your `state_machine.ron` binds
    /// `ui.button_pressed:destroy_item:{item_key}`.
    /// Success: `item.destroyed:{item_key}`. Refused (changes nothing, never `item.destroyed`): `item.destroy_refused` +
    /// `item.destroy_refused:{item_key}` when the item is unknown, not destroyable, not held in that count, or `count` is 0
    /// without `all`.
    DestroyItem {
        item_key: String,
        #[serde(default = "one_u32")]
        count: u32,
        #[serde(default)]
        all: bool,
    },
    /// Puts `item_key` on an `assignable` action bar slot (item system S6): `bar` is the bar's `id`, `slot` the slot's `key`. What was there is
    /// replaced; the assignment is kept across scenes. The item does not have to be in the bag (a tutorial may pre-assign); the player's own
    /// gesture only offers items the bag holds. Refused (changes nothing, `action_bar.assign_failed:{slot}`) when no slot of the scene
    /// that is loaded now has that bar and key, the slot is not `assignable`, or the item is not in `items.ron`, has no `use:` block or is a
    /// currency item (a slot of a scene that is not loaded yet cannot be pre-assigned). Success: `action_bar.slot_assigned:{slot}` and
    /// `action_bar.slot_assigned:{slot}:{item_key}`.
    AssignBarSlot {
        bar: String,
        slot: String,
        item_key: String,
    },
    /// Empties an `assignable` action bar slot (item system S6), even one that has an authored default (it stays empty until `AssignBarSlot`
    /// puts something back). Same refusal rules as `AssignBarSlot` for the bar and slot. Success: `action_bar.slot_cleared:{slot}`.
    ClearBarSlot {
        bar: String,
        slot: String,
    },
    /// Show the `ContainerPanel` UI node populated with the given entity's inventory.
    /// The argument is the container entity's spawn ID (e.g. `"chest_01"`).
    /// Emits `container.opened:{entity_id}` on success.
    OpenContainer(String),
    /// Hide the `ContainerPanel` UI node and clear the active container.
    CloseContainer,
    /// Transfer all items from the currently open container to the player's inventory.
    /// No-op if no container is open. Only what fits is taken: the rest stays in the container and
    /// `inventory.full:player` is emitted. Emits `container.looted:{entity_id}` once the container is empty.
    TakeAllFromContainer,
    /// Empties the player's bag (the `PlayerInventory`; no player entity is needed, so it works in a run-start rule that fires before the
    /// player spawns). All or nothing through the item transaction primitive, so it never half-clears. Leaves the action bar assignments,
    /// stats (gold included) and every other inventory alone, emits no event, and does nothing on an empty bag. Use it in a run-start
    /// rule so a new run does not keep the last run's loot.
    ClearInventory,
    /// Fill the **lowest free open seat** of the current scene (its `seats:` list) with a new player at runtime, growing the
    /// `Grid` split-screen layout live (up to `MAX_SPLIT_PLAYERS`) -- no scene reload, existing players and cameras untouched. The prefab
    /// and spawn point come from the seat's `seats:` entry (spawn point default `player_{n}_start`, falling back to the primary player's
    /// position plus a small offset). Refused with a `warn!` when the scene is not `Grid`-split, is at `MAX_SPLIT_PLAYERS` or has no free
    /// open seat. The joiner binds only the pad that pressed the join button (a keyboard join binds none). Emits `coop.player_joined` and
    /// `coop.player_joined:p3` when the player exists, then `coop.lobby_full` when no open seat is left.
    /// Typically bound via `scene_key_bindings: {"KeyG": "join"}` (avoid a key the joining seat's own `seat_inputs:` entry binds) and a
    /// rule `ui.button_pressed:join -> Action::JoinPlayer`. See `planning/features/done/player_seat_s1b1c.md`.
    JoinPlayer,
    /// Like `JoinPlayer`, but fills the named open seat: `JoinPlayerBySeat("p3")`. Refused with a `warn!` (no event) when the seat is not
    /// open in this scene or is already taken; the other refusals are the same as for `JoinPlayer`.
    JoinPlayerBySeat(crate::schema::seat::SeatRef),
    /// Hold the simulation (`planning/features/real_pause.md`): freezes `Time<Virtual>` (so physics, NPCs,
    /// the player, motion, particles, timers and animations stop) and gates edge-triggered input
    /// (interact, loot, targeting, action bar, first-person/flycam look). The UI, the interpreters and
    /// audio keep running. A **request**: the engine emits `game.paused` only when your pause
    /// takes effect, so build pause UI around that event. A no-op if the menu hold is already set (no nesting:
    /// one `ResumeGame` always undoes it). Put it in a paused state's `entry_actions` and `ResumeGame` in
    /// the **same state's** `exit_actions`. Example: `PauseGame`.
    PauseGame,
    /// Release the menu hold taken by `PauseGame`/`TogglePause`. A no-op if not held. A Replace-mode
    /// `LoadScene` also releases it automatically. Example: `ResumeGame`.
    ResumeGame,
    /// Flip the menu hold. For flat (`global_on`-only) projects; inside `entry_actions`/`exit_actions` use
    /// the `PauseGame`/`ResumeGame` pair instead (entering a state while already paused would unpause).
    TogglePause,
    /// Sign in to the project's online backend (`backend.ron`). A request: the answer arrives later as
    /// `backend.signed_in`, `backend.sign_in_failed` or `backend.unreachable`, with `backend.status` and
    /// `backend.display_name` kept up to date for Labels. With no backend configured it answers `backend.offline`; while one is
    /// already signing in, `backend.busy`. Bind the answers in `global_on` (they arrive while paused and survive `LoadScene`).
    /// See `planning/features/backend_abstraction.md`.
    SignIn,
    /// End the online session; answers `backend.signed_out`.
    SignOut,
    /// Submit the whole number held in the variable `score_var` to a leaderboard declared in `backend.ron`. Answers
    /// `score.submitted:{leaderboard}` or `score.submit_failed:{leaderboard}` (the reason goes to `backend.last_error`).
    /// Fails (never silently submits 0) when the variable is not a whole number or the leaderboard is not declared.
    SubmitScore { leaderboard: String, score_var: String },
    /// Fetch the top `count` (1-10, default 10) rows of a leaderboard. Answers `leaderboard.listed:{leaderboard}` after writing
    /// `leaderboard.<name>.count`, `leaderboard.<name>.<n>.name`/`.score`, `.my_rank` and `.my_best`, or
    /// `leaderboard.list_failed:{leaderboard}`.
    FetchLeaderboard {
        leaderboard: String,
        #[serde(default = "default_leaderboard_count")]
        count: u32,
    },
    /// Ask the server for the open lobbies (needs `Lobbies` in `backend.ron`'s `features`). Answers `lobby.listed` after writing
    /// `lobby.count` and `lobby.<n>.name`/`.players`/`.host` (n = 1..10), then `lobby.row_filled:<n>` or `lobby.row_empty:<n>` for every
    /// n in 1..10 (and `lobby.list_empty` when there is nothing), or `lobby.list_failed` followed by `lobby.list_failed:<reason>`.
    /// A second call within 5 seconds is answered from the last list. See `docs/20_data_formats.md`.
    ListLobbies,
    /// Open a lobby named `name` (one of `lobby_names` in `backend.ron`) for 2-8 players and join it as host. Answers `lobby.created`
    /// (then `lobby.member_row_filled:<n>`/`lobby.member_row_empty:<n>`) or `lobby.create_failed` then `lobby.create_failed:<reason>`.
    CreateLobby { name: String, max_players: u32 },
    /// Join the lobby shown in row `row` (1-10) of the last `ListLobbies`. Answers `lobby.joined` or `lobby.join_failed` then
    /// `lobby.join_failed:<reason>` (an empty row answers reason `no_lobby`).
    JoinLobby { row: u32 },
    /// Leave the current lobby (also when this client has lost track of it, for example after a page reload). Answers `lobby.left`.
    LeaveLobby,
    /// Host only: mark the lobby started. Answers `lobby.started` (for every member, on its next heartbeat) or `lobby.start_failed`
    /// then `lobby.start_failed:<reason>`.
    StartLobby,
}

impl Action {
    /// True for actions that only change presentation and never touch game state, entities or
    /// scene flow. Today only `SetUiVisible` qualifies; every other variant is conservatively
    /// `false` until it is classified individually (`responsive_ui.md` Phase 3 decides which
    /// audio/camera/feedback actions to add). Exhaustive by design, no `_` arm: a new `Action`
    /// variant must be classified here (compile error until it is).
    pub fn is_presentation_only(&self) -> bool {
        match self {
            Action::SetUiVisible { .. } => true,
            Action::LoadScene(_) | Action::Quit | Action::Log(_) | Action::Spawn { .. }
            | Action::Despawn(_) | Action::SetDespawnTimer { .. } | Action::PlayAnimation(_)
            | Action::PlaySound { .. } | Action::PlayMusicLoop { .. } | Action::StopMusic
            | Action::LoadSceneOverlay(_) | Action::UnloadOverlay | Action::ToggleOverlay(_)
            | Action::SetVolume(_) | Action::PreloadScene(_) | Action::PreloadPrefab(_)
            | Action::PreloadGlb(_) | Action::SetVariable(_, _) | Action::IncrementVariable(_, _)
            | Action::PlayAnimationOn { .. } | Action::EmitEvent(_) | Action::ModifyStat { .. }
            | Action::SetStat { .. } | Action::ApplyModifier { .. } | Action::RemoveModifier { .. }
            | Action::ShowDamagePopup { .. } | Action::SetEntityVisible { .. }
            | Action::EmitEventAfterDelay { .. } | Action::SpawnEffect { .. }
            | Action::ProjectDecal { .. } | Action::SetParticleQuality(_)
            | Action::ShowFloatingText { .. } | Action::SetTarget(_) | Action::ClearTarget
            | Action::ToggleMute | Action::SyncAudioState | Action::ResetToSpawn(_)
            | Action::CameraShake { .. } | Action::SetCameraMode { .. }
            | Action::StartDialogue { .. } | Action::AdvanceDialogue | Action::EndDialogue
            | Action::AddItem { .. } | Action::RemoveItem { .. } | Action::TransferItem { .. }
            | Action::OpenInventory | Action::CloseInventory | Action::ToggleInventory
            | Action::PauseGame | Action::ResumeGame | Action::TogglePause
            | Action::OpenShop(_) | Action::CloseShop | Action::BuyItem(_) | Action::UseItem(_)
            | Action::SellItem { .. } | Action::DestroyItem { .. }
            | Action::AssignBarSlot { .. } | Action::ClearBarSlot { .. }
            | Action::OpenContainer(_) | Action::CloseContainer | Action::TakeAllFromContainer | Action::ClearInventory
            | Action::ToggleOwnNameplate | Action::JoinPlayer | Action::JoinPlayerBySeat(_)
            | Action::SignIn | Action::SignOut | Action::SubmitScore { .. } | Action::FetchLeaderboard { .. }
            | Action::ListLobbies | Action::CreateLobby { .. } | Action::JoinLobby { .. } | Action::LeaveLobby
            | Action::StartLobby => false,
        }
    }
}

fn default_action_volume() -> f32 { 1.0 }
fn default_decal_color() -> (f32, f32, f32, f32) { (1.0, 1.0, 1.0, 1.0) }
fn one_u32() -> u32 { 1 }
fn default_leaderboard_count() -> u32 { crate::schema::backend::MAX_LEADERBOARD_ROWS }

#[cfg(test)]
mod tests {
    use super::Action;
    use crate::schema::seat::SeatRef;

    fn parse<T: serde::de::DeserializeOwned>(text: &str) -> T {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(text)
            .unwrap_or_else(|e| panic!("parse: {e}"))
    }

    fn by_seat(n: u32) -> Action {
        Action::JoinPlayerBySeat(SeatRef::from_index(n).unwrap())
    }

    /// `JoinPlayerBySeat("p3")` is a plain tuple variant: it parses on its own and inside every file kind that embeds `Action` (S1b-1c). `JoinPlayer`
    /// stays a unit action.
    #[test]
    fn join_player_by_seat_round_trips_in_all_five_file_kinds() {
        use crate::schema::{dialogue::DialogueDef, items::ItemCatalog, project::StateMachineAsset, GameSceneV2};
        assert_eq!(parse::<Action>("JoinPlayerBySeat(\"p3\")"), by_seat(2));
        assert_eq!(parse::<Action>("JoinPlayer"), Action::JoinPlayer);
        let fsm: StateMachineAsset = parse(
            "(schema_version: 3, initial_state: \"a\", states: [(name: \"a\", entry_actions: [JoinPlayerBySeat(\"p3\")], on: [(event: \"x\", do_actions: [JoinPlayerBySeat(\"p4\")])])], global_on: [(event: \"y\", do_actions: [JoinPlayerBySeat(\"p2\")])])",
        );
        assert_eq!(fsm.states[0].entry_actions, vec![by_seat(2)]);
        assert_eq!(fsm.states[0].on[0].do_actions, vec![by_seat(3)]);
        assert_eq!(fsm.global_on[0].do_actions, vec![by_seat(1)], "a behavior file is the same StateMachineAsset type");
        let dialogue: DialogueDef = parse(
            "(schema_version: 1, nodes: [(id: \"n\", speaker: \"s\", body: \"t\", choices: [(label: \"l\", do_actions: [JoinPlayerBySeat(\"p3\")])])])",
        );
        assert_eq!(dialogue.nodes[0].choices[0].do_actions, vec![by_seat(2)]);
        let items: ItemCatalog = parse(
            "(schema_version: 1, items: {\"i\": (display_name: \"I\", use: (do_actions: [JoinPlayerBySeat(\"p3\")]))})",
        );
        assert_eq!(items.items["i"].use_def.as_ref().unwrap().do_actions, vec![by_seat(2)]);
        let scene: GameSceneV2 = parse(
            "(schema_version: 2, ui: [ActionBar((id: \"b\", slots: [(key: \"1\", do_actions: [JoinPlayerBySeat(\"p3\")])]))])",
        );
        let bar = crate::schema::scene_v2::walk_ui_nodes(&scene.ui)
            .find_map(|n| match n { crate::schema::scene_v2::UiNodeDef::ActionBar(b) => Some(b), _ => None })
            .expect("bar");
        assert_eq!(bar.slots[0].do_actions, vec![by_seat(2)]);
        let err = ron::Options::default().from_str::<Action>("JoinPlayerBySeat(\"p5\")").unwrap_err().to_string();
        assert!(err.contains("unknown seat \"p5\"; write \"p1\" to \"p4\""), "a seat beyond p4 is a parse error naming it and the fix: {err}");
    }

    #[test]
    fn is_presentation_only_pins_the_current_classification() {
        assert!(Action::SetUiVisible { id: "x".into(), visible: false }.is_presentation_only());
        assert!(!Action::SetVariable("k".into(), "v".into()).is_presentation_only());
        assert!(!Action::SetEntityVisible { entity: "e".into(), visible: false }.is_presentation_only());
        // Pause changes how many simulation ticks run: the opposite of presentation-only.
        assert!(!Action::PauseGame.is_presentation_only());
        assert!(!Action::ResumeGame.is_presentation_only());
        assert!(!Action::TogglePause.is_presentation_only());
    }
}
