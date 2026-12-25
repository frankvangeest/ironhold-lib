use bevy::prelude::*;
use bevy::asset::RenderAssetUsages;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDimension, TextureViewDescriptor,
};
use std::collections::{BTreeMap, HashMap};

use crate::ProjectRoot;
use crate::schema::*;
use crate::schema::scene_v2::GameSceneV2;
use crate::schema::catalog::{AssetCatalog, PrefabCatalog};
use crate::schema::player::{PlayerConfig, AnimationPolicy};
use crate::runtime::model_spawner::ModelSpawner;
use crate::runtime::material_factory::BuiltMaterials;
use crate::capabilities::terrain_material::TerrainMaterial;

pub mod project_loader;
pub mod load_failure;
pub mod scene_loader;
pub mod entity_spawner;
pub mod action_executor;
pub mod item_actions;
pub mod action_substitution;
pub mod fsm_interpreter;
pub mod entity_fsm_interpreter;
pub mod scene_ready_order;
pub mod scene_replace;
pub mod seat_inputs;
pub mod open_seats;

pub use project_loader::*;
pub use load_failure::{LoadFailure, LoadFailureEntry, FailureKind, report_load_failure};
pub use scene_loader::*;
pub use entity_spawner::*;
pub use action_executor::*;
pub use fsm_interpreter::*;
pub use entity_fsm_interpreter::*;
pub use scene_ready_order::SceneReadyWatermark;
pub use seat_inputs::{seat_player, SeatFill, SeatInputs};
pub use open_seats::{OpenSeat, OpenSeats};
pub use scene_replace::{detect_failed_scene_load_system, mark_replace_load_announced_system, reset_scene_bound_queues, ReplaceLoad, ReplaceTeardownParams};

// ─── Resources ────────────────────────────────────────────────────────────────

/// The final merged model-fix map, assembled from inline project fixes and (optionally) an
/// external `model_fixes.ron` file. Always available after project loading completes.
#[derive(Resource, Default)]
pub struct MergedModelFixes(pub HashMap<String, TransformFix>); // det: lookup-only

/// The FSM loaded for the current project. `None` when the project has no `state_machine_path`
/// set at all (a project with no logic file). Populated from `logic/state_machine.ron` (or
/// wherever `state_machine_path` points) when set in the project config.
#[derive(Resource, Default, Clone)]
pub struct LoadedStateMachine(pub Option<crate::schema::project::StateMachineAsset>);

/// The current named logic state for the FSM interpreter.
/// The FSM's current state; empty for a flat (`global_on` only) logic file.
#[derive(Resource, Default, Clone)]
pub struct LogicState(pub String);

/// Project-level key bindings, set once at project load and never modified.
/// Used by `spawn_scene_v2` to rebuild `LoadedKeyBindings` as the base layer each time
/// a new scene loads, so per-scene overrides don't bleed across scene transitions.
#[derive(Resource, Default, Clone)]
pub struct ProjectKeyBindings(pub std::collections::BTreeMap<String, String>);

/// Active key bindings used by `global_input_system`.
/// On each Replace-mode scene load this is rebuilt as: project bindings + scene overrides.
/// Maps key name strings (e.g. "Escape") to event trigger names (e.g. "toggle_pause").
#[derive(Resource, Default, Clone)]
pub struct LoadedKeyBindings(pub std::collections::BTreeMap<String, String>);

/// Project-level gamepad bindings, set once at project load and never modified.
/// Mirrors `ProjectKeyBindings` exactly — see that type's doc comment.
#[derive(Resource, Default, Clone)]
pub struct ProjectGamepadBindings(pub std::collections::BTreeMap<String, String>);

/// `ProjectConfig.global_claimed_gamepad_bindings`, set at project load and never modified: gamepad
/// button name -> trigger, fired for **claimed** pads by `unclaimed_gamepad_trigger_system`. Project
/// level only (no per-scene override in v1). A `BTreeMap` for deterministic emission order.
#[derive(Resource, Default, Clone)]
pub struct ProjectClaimedGamepadBindings(pub std::collections::BTreeMap<String, String>);

/// Active gamepad bindings used by the unclaimed-gamepad join-detection system
/// (`runtime::input::unclaimed_gamepad_trigger_system`). Mirrors `LoadedKeyBindings` exactly:
/// rebuilt on each Replace-mode scene load as project bindings + scene overrides.
/// Maps gamepad button name strings (e.g. "South") to event trigger names (e.g. "join").
#[derive(Resource, Default, Clone)]
pub struct LoadedGamepadBindings(pub std::collections::BTreeMap<String, String>);

/// Carries which unclaimed gamepad (if any) triggered a `LoadedGamepadBindings` match, so `Action::JoinPlayer`'s executor can bind
/// that specific pad to the new player's `InputMap.gamepad_index` instead of leaving it at whatever the join prefab statically
/// authored. **Tick-window-scoped, not sticky** (fixed-tick plan, Phase 4c): `unclaimed_gamepad_trigger_system` (capture, once per frame
/// before the ticks) sets it and emits the matching `UiEvent` only while it is empty (**one join per tick window**), and
/// `clear_tick_payloads_system` clears it at the end of every tick's `Execute`. So a gamepad-bound trigger with no `Action::JoinPlayer`
/// consumer (a pause button, a join with no bound rule) can never leave a stale pad identity for a later, unrelated keyboard-triggered join
/// to inherit. It stays an `Option<Entity>` (the pad is a local hardware identity; a replay records the join as an input and re-binds).
/// See `planning/features/gamepad_hot_join.md`.
#[derive(Resource, Default, Clone, Copy)]
pub struct PendingJoinGamepad(pub Option<Entity>);

/// Holds pre-loaded scene asset handles so they stay cached and are ready instantly when needed.
/// Populated by `Action::PreloadScene`. Cleared on a full `LoadScene` so stale handles don't linger.
#[derive(Resource, Default)]
pub struct PreloadedScenes(pub Vec<Handle<GameSceneV2>>);

/// Runtime audio state — tracks the project-level volume ceiling, the current active fraction,
/// and whether the game is muted. Initialized from `ProjectConfig.audio` at project load.
/// Written by `Action::ToggleMute`, `Action::SetVolume`, and `Action::SyncAudioState`;
/// `audio_state_system` applies the effective volume to Bevy's `GlobalVolume` on each change.
#[derive(Resource)]
pub struct AudioState {
    /// Master volume ceiling from `ProjectConfig.audio.max_volume`. Default: 1.0.
    pub max_volume: f32,
    /// Current volume fraction (0.0–1.0), set by `Action::SetVolume`. Default: 1.0.
    pub active_fraction: f32,
    /// Whether the game is currently muted. Toggled by `Action::ToggleMute`. Default: false.
    pub muted: bool,
}

impl Default for AudioState {
    fn default() -> Self { Self { max_volume: 1.0, active_fraction: 1.0, muted: false } }
}

impl AudioState {
    pub fn effective_volume(&self) -> f32 {
        if self.muted { 0.0 } else { (self.active_fraction * self.max_volume).clamp(0.0, 1.0) }
    }
}

/// Watches `AudioState` for changes and writes the computed effective volume to `GlobalVolume`.
/// Label updates are handled through the RON pipeline: `Action::SyncAudioState` emits
/// `audio.muted` / `audio.unmuted` events which the `global_on` bridge in `state_machine.ron`
/// maps to `SetVariable` — keeping label text in RON where designers can change it.
pub fn audio_state_system(
    audio_state: Res<AudioState>,
    mut global_volume: Option<ResMut<bevy::audio::GlobalVolume>>,
) {
    if !audio_state.is_changed() { return; }
    let effective = audio_state.effective_volume();
    if let Some(ref mut gv) = global_volume {
        gv.volume = bevy::audio::Volume::Linear(effective);
    }
}

/// `GameVariables` key the engine keeps in sync with the chosen volume preset (R4 of
/// `planning/features/audio_volume_readout.md`). Reserved: the engine overwrites it whenever
/// `AudioState` changes, so designers bind a `Label` to it but never `SetVariable` it.
pub const AUDIO_VOLUME_PERCENT_KEY: &str = "audio_volume_percent";

/// The player-facing volume percent for an `AudioState.active_fraction`: the chosen preset
/// (`SetVolume(75)` -> `"75"`), NOT the effective volume after the project's `max_volume` ceiling
/// and mute. Rounds (not truncates): `29 / 100` in f32 is `0.28999999`, which truncates to 28.
pub fn volume_percent_string(active_fraction: f32) -> String {
    let percent = if active_fraction.is_finite() {
        (active_fraction * 100.0).round().clamp(0.0, 100.0) as u32
    } else {
        0
    };
    percent.to_string()
}

/// Mirrors `AudioState.active_fraction` into `GameVariables[AUDIO_VOLUME_PERCENT_KEY]` so a `Label`
/// bound to it shows the live volume with no `state_machine.ron` rules (same shape as the targeting
/// capability's `target_display`). Runs whenever `AudioState` changes: it is `init_resource`d at
/// startup (so the variable exists from frame 1), re-inserted at project load, and mutated by
/// `Action::SetVolume`. Scheduled in `GameplaySet::PostExecute` (after the executor) and `.before(update_dynamic_labels_system)`
/// in `lib.rs` so a `SetVolume` is visible in the label the same frame. Mute is deliberately not
/// reflected here (it has its own `audio.muted`/`audio.unmuted` RON bridge).
pub fn audio_volume_var_system(
    audio_state: Res<AudioState>,
    mut vars: ResMut<crate::GameVariables>,
) {
    if !audio_state.is_changed() { return; }
    let value = volume_percent_string(audio_state.active_fraction);
    // Skip the write when unchanged (e.g. `ToggleMute` only flips `muted`).
    if vars.0.get(AUDIO_VOLUME_PERCENT_KEY) != Some(&value) {
        vars.0.insert(AUDIO_VOLUME_PERCENT_KEY.to_string(), value);
    }
}

/// Holds pre-loaded audio asset handles so the asset server cache is warm before first play.
/// Populated by `preload_audio_system` on each `SceneEvent::Ready`. Keeping these handles alive
/// prevents the asset server from evicting audio between scene loads, eliminating first-play I/O
/// latency (the main cause of audible delay on both native and web).
#[derive(Resource, Default)]
pub struct LoadedAudioHandles(pub Vec<Handle<bevy::audio::AudioSource>>);

/// Holds pre-loaded decal texture handles so HTTP fetch is complete before the first
/// `ProjectDecal` fires. Populated by `preload_decals_system` on each `SceneEvent::Ready`.
/// Cleared and repopulated on each scene transition.
#[derive(Resource, Default)]
pub struct LoadedDecalHandles(pub Vec<Handle<Image>>);

/// Resolved target-indicator config for the current scene.
/// `None` means no indicator is configured — the system early-exits silently.
/// Populated by `spawn_scene_v2` on scene load; cleared on full `LoadScene`.
#[derive(Resource, Default)]
pub struct LoadedTargetIndicator(pub Option<ResolvedTargetIndicator>);

/// Active `GameSceneV2.target_hud` config for the current scene — no catalog lookup needed
/// (unlike `LoadedTargetIndicator`, there's no texture reference), so this is just a direct
/// clone of the scene field. `None` means the per-viewport target HUD readout is disabled —
/// `target_hud_spawn_system` never spawns anything. Populated by `spawn_scene_v2` on scene load;
/// cleared on full `LoadScene`. See `planning/features/per_player_split_screen_targeting.md`.
#[derive(Resource, Default)]
pub struct LoadedTargetHud(pub Option<crate::schema::scene_v2::TargetHudDef>);

/// Active `GameSceneV2.max_view_box` for the current scene, as `(min_x, min_z, max_x, max_z)`.
/// `None` means no clamp — `player_view_box_clamp_system` early-exits silently.
/// Populated by `spawn_scene_v2` on scene load; cleared on full `LoadScene`.
#[derive(Resource, Default)]
pub struct ActiveViewBox(pub Option<(f32, f32, f32, f32)>);

/// Active local co-op split-screen orientation for the current scene, resolved from the scene's
/// `screen_layout: Split(..)`. `None` means no split-screen — `split_screen_viewport_system`
/// early-exits silently. Populated by `spawn_players_and_camera` (the same function that decides
/// party vs. split vs. single-camera fallback, so that decision lives in exactly one place);
/// cleared on full `LoadScene` as a safety net for scenes with 0-1 players that never call it.
/// Deliberately a resource rather than a field on `SplitViewportSlot`/`ActiveCameraMode` — keeps
/// split-screen state out of the camera components so the planned `camera_modes` unification
/// doesn't have to untangle it later.
#[derive(Resource, Default)]
pub struct ActiveSplitScreen(pub Option<crate::schema::player::SplitOrientation>);

/// Active local co-op dynamic-split tuning for the current scene, resolved from the scene's
/// `screen_layout: Split(dynamic: ..)`. `None` means dynamic split is off (Stage 3/4 fixed
/// orientation, or no split at all) — `dynamic_split_screen_system` early-exits silently.
/// Populated by `spawn_players_and_camera`, same as `ActiveSplitScreen`; cleared on full
/// `LoadScene`. Unlike `ActiveSplitScreen`, this is never rewritten after scene load — it's the
/// static config the runtime system reads every frame, not the resolved per-frame state.
#[derive(Resource, Default)]
pub struct DynamicSplitConfig(pub Option<crate::schema::player::DynamicSplitDef>);

/// Number of active `SplitViewportSlot` cameras for a `SplitOrientation::Grid` scene (Stage 6).
/// `None` for `Vertical`/`Horizontal`/no-split scenes, where the slot count is always implicitly
/// 2 or 0. Populated once by `spawn_players_and_camera` at scene load; cleared on full
/// `LoadScene`. Deliberately authoritative rather than derived by counting `SplitViewportSlot`
/// cameras live in `split_screen_viewport_system` — the live-count approach would silently
/// reflow the grid on any mid-transition entity churn (relevant once a future hot join/leave
/// feature builds on top of `Grid`), whereas a stored count only changes on an explicit write.
#[derive(Resource, Default)]
pub struct ActiveSplitSlotCount(pub Option<u32>);

/// Whether target-indicator rings are visible in every split viewport (today's default) or only
/// in their owning player's own viewport, resolved from the scene's
/// `screen_layout: Split(own_viewport_only: ..)`. Populated by `spawn_players_and_camera` alongside
/// `ActiveSplitScreen`, for every scene (including single-player/party-only, so
/// `target_indicator_system` never hits a missing-resource panic); cleared to `AllViewports` on
/// full `LoadScene`. Read by `target_indicator_system` to decide whether a newly-spawned ring
/// gets a `RenderLayers` restriction, and by `spawn_players_and_camera`'s two split-camera spawn
/// loops plus `spawn_party_orbit_camera` to decide the matching camera-side `RenderLayers`.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetRingVisibilityMode {
    #[default]
    AllViewports,
    OwnViewportOnly,
}

/// `true` when the current scene has a `tags: ["flycam"]` entity — flycam takes priority over any
/// player-owned camera (see `planning/features/flycam_scene_conflicts.md`). Player entities still
/// spawn and run normally; only their camera is suppressed. Set by `scene_loader.rs` once the
/// scene's `flycam_start` is resolved; read by both `spawn_players_and_camera` call sites
/// (immediate and terrain-deferred) to decide `CameraSpawnMode`. Reset to `false` on every full
/// `LoadScene` alongside the other camera resources, so a scene without a flycam entity never
/// inherits suppression from a previous one.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SuppressPlayerCameras(pub bool);

/// Whether `spawn_players_and_camera` should spawn the player(s)' own camera and camera-related
/// resources. `Suppressed` when a flycam-tagged entity is also present in the scene — the flycam
/// becomes the sole active camera instead (spectator mode).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CameraSpawnMode {
    Spawn,
    Suppressed,
}

/// Resolved (catalog key → texture path) target indicator config for the current scene.
pub struct ResolvedTargetIndicator {
    pub texture_path: String,
    pub radius: f32,
    /// Scene-level fallback colour used when a prefab has no `indicator_color` or
    /// `indicator_category`, or when the category key is absent from `named_colors`.
    pub color: (f32, f32, f32, f32),
    pub offset_y: f32,
    /// Named colour palette from `TargetIndicatorDef.named_colors`. Keyed by category string.
    pub named_colors: std::collections::HashMap<String, (f32, f32, f32, f32)>, // det: lookup-only
}

/// Holds pre-loaded GLTF scene handles for prefab models, populated by `Action::PreloadPrefab`.
/// Keeping handles alive prevents the asset server from evicting the decoded GLB between scene
/// loads, so the first `Action::Spawn` of that prefab doesn't block the WASM main thread with
/// HTTP fetch + GLTF decode. Cleared on full `LoadScene`.
#[derive(Resource, Default)]
pub struct PreloadedGlbHandles(pub Vec<Handle<bevy::scene::Scene>>);

/// Pending timed events. Each entry is `(remaining_secs, event_name)`.
/// `tick_delayed_events_system` ticks these down each fixed tick (1/64 s) and emits `GameEvent::Trigger`
/// when they expire. Cleared on `Action::LoadScene` so no stale events fire after transitions.
#[derive(Resource, Default)]
pub struct DelayedEventQueue(pub Vec<(f32, String)>);

/// Pre-resolved spawn data waiting to be executed. `Action::Spawn` enqueues here instead of
/// calling `spawn_prefab_instance` inline. `drain_spawn_queue_system` processes at most
/// `SPAWNS_PER_TICK` items per fixed tick, spreading WebGPU pipeline compile stalls across
/// frames when many prefabs are spawned at once (e.g. a wave spawn).
#[derive(Resource, Default)]
pub struct PendingEntitySpawns(pub std::collections::VecDeque<QueuedSpawn>);

impl PendingEntitySpawns {
    /// Queued spawns that will take a split viewport (hot joins and `Spawn`s into an open seat of a Grid scene): they count against the viewport cap
    /// before their camera exists.
    pub fn split_fills(&self) -> u32 {
        self.0.iter().filter(|q| q.fill.takes_split_viewport()).count() as u32
    }

    /// A hot join is still waiting in the queue.
    pub fn has_join(&self) -> bool {
        self.0.iter().any(|q| q.fill.is_join())
    }
}

/// All data `drain_spawn_queue_system` needs to call `spawn_prefab_instance` or, when
/// `player_config` is `Some`, `spawn_player_entity`. Resolved upfront by the action executor
/// so the drain system needs no catalog access.
pub struct QueuedSpawn {
    pub prefab_def: crate::schema::catalog::PrefabDef,
    pub model_path: String,
    pub transform: Transform,
    pub spawn_id: String,
    /// Prefab catalog key (for `PrefabKey`), distinct from `spawn_id`.
    pub prefab_key: String,
    pub project_root: String,
    /// When the prefab has `tags: ["player"]`, the executor assembles a `PlayerConfig` here.
    /// `drain_spawn_queue_system` calls `spawn_player_entity` instead of `spawn_prefab_instance`.
    pub player_config: Option<crate::schema::player::PlayerConfig>,
    /// How the player gets its seat (`SeatFill`): `Join` is set by the hot-join arms and `PlacedIntoSplit` by an `Action::Spawn` into an open seat of a
    /// Grid scene; both make `drain_spawn_queue_system` call `spawn_player_entity_core` (camera-less) + `spawn_split_camera_for_player` instead of
    /// `spawn_player_entity` (which spawns its own dedicated full-window camera — wrong for a split-screen player). Only `Join` raises the join events and
    /// claims a pad. Everything else (an NPC, a placed `Spawn`) is `Placed`. See `planning/features/local_coop_hot_join_leave.md`.
    pub fill: SeatFill,
}

/// Stores the tonemapping setting from the most recently loaded scene.
/// Read by `drain_spawn_queue_system` when spawning a player via `Action::Spawn`
/// (the orbit camera needs the same tonemapping as the rest of the scene).
#[derive(Resource, Clone, Copy)]
pub struct ActiveTonemapping(pub bevy::core_pipeline::tonemapping::Tonemapping);

impl Default for ActiveTonemapping {
    fn default() -> Self {
        Self(bevy::core_pipeline::tonemapping::Tonemapping::AcesFitted)
    }
}

/// The active scene's `label_depth_scale` block, if any. Read by `drain_dynamic_stat_ui_system`
/// so dynamically spawned (`Action::Spawn`) stat labels/bars inherit the same depth-based
/// scaling as scene-placed ones via `resolve_label_depth_scale` — mirrors how `ActiveTonemapping`
/// makes a scene-load-time value available to a later system.
///
/// Not explicitly cleared on `Action::LoadScene` (unlike `ActiveViewBox`) — `spawn_scene_v2`
/// unconditionally re-inserts it on every scene load, so it's never stale by the time anything
/// reads it. This relies on `PendingEntitySpawns` being cleared again at the Replace teardown
/// (`reset_scene_bound_queues`, `scene_replace.rs`): the `LoadScene` arm clears it too, but a `Spawn` that
/// follows `LoadScene` in the same step (or in a later tick of the old world) is queued afterwards, and
/// only the teardown guarantees that no spawn of the old scene drains (and reads this resource) in the new one.
#[derive(Resource, Default, Clone)]
pub struct LoadedLabelDepthScale(pub Option<crate::schema::scene_v2::LabelDepthScaleDef>);

/// One entry queued by `drain_spawn_queue_system` for each dynamic spawn that has a
/// `stat_label` and/or `world_stat_bar` on its `PrefabDef`. Drained each frame by
/// `drain_dynamic_stat_ui_system` in scene_loader.rs, which contains all the mesh/
/// material spawning code for those widgets.
pub struct DynamicStatUiEntry {
    /// The spawned entity the widget should track.
    pub entity: Entity,
    /// Pre-resolved (with `{self}` replaced) stat key and label def.
    pub stat_label: Option<(String, StatLabelDef)>,
    /// Pre-resolved (with `{self}` replaced) stat key and bar def.
    pub world_stat_bar: Option<(String, WorldStatBarDef)>,
}

/// Pending stat-label and world-stat-bar spawns for entities created by `Action::Spawn`.
/// Populated by `drain_spawn_queue_system`, drained by `drain_dynamic_stat_ui_system`.
#[derive(Resource, Default)]
pub struct DynamicStatUiQueue(pub Vec<DynamicStatUiEntry>);

#[derive(Resource)]
pub struct SceneHandleV2(pub Handle<GameSceneV2>);

#[derive(Resource, Default, Clone)]
pub struct LoadedAssetCatalog(pub AssetCatalog);

#[derive(Resource, Default, Clone)]
pub struct LoadedPrefabCatalog(pub PrefabCatalog);

/// Named spawn points from the most recently loaded scene. Available to `Action::Spawn`
/// so dynamically spawned entities can use scene-defined positions.
#[derive(Resource, Default, Clone)]
pub struct LoadedSpawnPoints(pub BTreeMap<String, (f32, f32, f32)>);

/// Named, switchable camera presets from the most recently loaded scene (`GameSceneV2::
/// camera_modes`, **v2**). `Action::SetCameraMode` resolves its `mode: String` against this map
/// (the reserved key `"default"` never appears here — it resolves against each target camera's
/// own `AuthoredCameraMode` instead). Inserted only in `scene_loader.rs`'s Replace branch, mirroring
/// `LoadedSpawnPoints` exactly — an overlay load must not clobber the live world's registry.
#[derive(Resource, Default, Clone)]
pub struct LoadedCameraModes(pub BTreeMap<String, crate::schema::camera::CameraModeDef>);

/// Tracks externally-loaded project config files that are still loading.
/// Inserted by `check_project_loaded` on the first frame the project config is ready,
/// removed implicitly once the project transitions to `LoadingScene`.
#[derive(Resource)]
pub struct PendingProjectLoads {
    pub model_fixes: Option<Handle<ModelFixesAsset>>,
    pub state_machine: Option<Handle<crate::schema::project::StateMachineAsset>>,
    pub asset_catalog: Option<Handle<AssetCatalog>>,
    pub prefab_catalog: Option<Handle<PrefabCatalog>>,
    pub stats: Option<Handle<crate::schema::stats::StatCatalog>>,
    pub items: Option<Handle<crate::schema::items::ItemCatalog>>,
}

/// Tracks all dynamically spawned entities by their spawn ID.
/// Cleared automatically on scene load so stale IDs don't linger.
#[derive(Resource, Default)]
pub struct SpawnRegistry {
    pub counter: u64,
    pub entities: BTreeMap<String, Entity>,
}

// ─── Components ───────────────────────────────────────────────────────────────

/// Marks every entity that belongs to the currently loaded scene.
/// On a full `LoadScene` all `LevelEntity` entities are despawned before new ones are spawned.
/// Overlay entities use `OverlayEntity` instead.
#[derive(Component)]
pub struct LevelEntity;

/// A screen-space annotation rendered by Camera2d but anchored to a 3D position.
///
/// Each frame `world_label_screen_pos_system` determines the world position:
/// - `tracked_entity = Some(e)`: uses that entity's `GlobalTransform` translation + `offset`.
/// - `tracked_entity = None`: uses the fixed `world_pos` directly.
///
/// The resulting world position is projected through Camera3d and the label's
/// Transform is repositioned in Camera2d screen space.
#[derive(Component)]
pub struct WorldLabel {
    /// Fixed world position (used when `tracked_entity` is None).
    pub world_pos: Vec3,
    /// Entity whose world position this label follows (per-entity labels).
    pub tracked_entity: Option<Entity>,
    /// Offset added to the tracked entity's position (or to `world_pos` — not used for fixed labels).
    pub offset: Vec3,
    /// Authored font size. Stored here so the projection system can recompute
    /// the displayed size each frame without drifting from the original value.
    pub base_font_size: f32,
    /// Resolved depth-scale config: `Some((reference_distance, min_scale_floor))`.
    /// `None` means no depth scaling — font size is always `base_font_size`.
    /// `min_scale_floor` is 0.0 when the designer omitted `min_scale`.
    pub depth_scale: Option<(f32, f32)>,
    /// Screen-space pixel offset applied after world→viewport projection.
    /// Used for drop-shadow duplicates. Zero for all standard labels.
    pub screen_offset: Vec2,
}

/// Marks a `WorldLabel` entity as one of several visual siblings of the same logical label,
/// each pinned to a different rank in `world_label_screen_pos_system`'s deterministic
/// active-camera ordering (see that system's doc comment). Rank 0 is implicit — a
/// `WorldLabel` with no `WorldLabelRank` behaves exactly like `WorldLabelRank(0)`. The
/// scene-level `world_labels:` (portal room-name labels) and per-entity `label:` spawn paths
/// always spawn ranks 1..`MAX_SPLIT_PLAYERS` sibling entities unconditionally; `stat_label`
/// and `Ascii`-style `world_stat_bar` (Phase 4, `split_screen_camera_followups.md`) spawn the
/// same ranked siblings but only when the loading scene is actually split-screen (ordinary
/// scenes get exactly 1 entity, no rank overhead, since these widgets are rewritten every
/// frame unlike the static label text). `ShowDamagePopup`/`ShowFloatingText` (Phase 2,
/// `per_player_split_screen_targeting.md`) spawn the same ranked siblings, same split-screen
/// gate as the stat widgets above — needed so a damage popup shows in whichever viewport the
/// target is actually visible in, not just the single highest-priority active camera regardless
/// of which player's action triggered it. `Pixel`-style `world_stat_bar` (see
/// `pixel_world_stat_bar_split_screen_duplication.md`) uses this same gate too, duplicating its
/// whole anchor+children hierarchy per rank. Only nameplate anchors remain single-instance
/// (implicit rank 0 only) — an entity's nameplate shows in **at most one** simultaneously-visible
/// split viewport.
#[derive(Component)]
pub struct WorldLabelRank(pub u8);

/// Stable handle attached to every entity spawned via `Action::Spawn`.
/// Used by `Action::Despawn` to locate and remove the entity.
/// `Ord` is the engine's simulation tie-break order (byte order of the string, `runtime::ordering`): use it, never `Entity` order, to break a tie.
#[derive(Component, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpawnId(pub String);

/// Simulation-owned "hidden by the designer" flag: inserted by `Action::SetEntityVisible(visible: false)` and removed by `visible: true`, never by the engine's
/// own presentation code. The fixed-tick systems skip an entity that carries it: `interactable_system` (interact), the targeting tick side (Tab, held-target
/// validity, auto-clear) and `npc_behavior_system` (a hidden NPC stands still). The capture systems (click, crosshair) additionally skip `Visibility::Hidden`
/// ("pick what you can see").
///
/// It is NOT `Visibility`: the animation guard inserts `Visibility::Hidden` on every `animation_policy` entity at spawn and reveals it once its asset has loaded,
/// so a fixed-tick system reading `Visibility` would depend on asset IO timing (not replay-deterministic, and different on native and WASM). The reveal paths
/// skip an entity that carries this marker, so a designer-hidden entity stays hidden when its model finishes loading.
///
/// Scope: colliders, `trigger_zone`, `collectible` and NPC detection of a hidden player do not look at it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct GameplayHidden;

/// The prefab catalog key this entity was spawned from (e.g. `"enemy_orc_melee"`).
/// Distinct from `SpawnId` which is the per-instance id (e.g. `"orc_01"`). Lets systems
/// show a human-readable type name alongside the instance id (targeting UI, debug, etc.).
#[derive(Component, Debug, Clone)]
pub struct PrefabKey(pub String);

/// Single source of truth for the standard metadata every addressable spawned entity gets,
/// and the only place that registers it in the `SpawnRegistry`. Every spawn site (GLB
/// actor/prop, single-mesh primitive, composite primitive, foliage root, both player paths,
/// and dynamic `Action::Spawn`) routes through this so the set can never drift per-path —
/// the divergence it replaces caused real bugs (GLB actors missing `SpawnId`, GLB player
/// missing `SpeedMultiplier`/`SpawnId`, dynamic spawns missing `PrefabKey`/`LevelEntity`).
///
/// Always inserts `SpawnId` + `PrefabKey` + `LevelEntity` and registers the entity by id.
/// `ClickSelectable`/`Targetable`/`SelectAimHeight` markers are inserted per the flags
/// (players pass `false, false, 1.0`). Player-specific components stay at the call site.
pub fn tag_spawned_entity(
    ec: &mut bevy::ecs::system::EntityCommands,
    registry: &mut SpawnRegistry,
    id: &str,
    prefab_key: &str,
    click_selectable: bool,
    targetable: bool,
    select_aim_height: f32,
) {
    let entity = ec.id();
    ec.insert((SpawnId(id.to_string()), PrefabKey(prefab_key.to_string()), LevelEntity));
    if click_selectable {
        ec.insert(crate::capabilities::targeting::ClickSelectable);
    }
    if targetable {
        ec.insert(crate::capabilities::targeting::Targetable);
    }
    // The aim point is read by click selection AND by crosshair aiming (`aim_target`), which needs only
    // `targetable`: inserting it for a targetable-only prefab is what makes `select_aim_height` work there.
    if click_selectable || targetable {
        ec.insert(crate::capabilities::targeting::SelectAimHeight(select_aim_height));
    }
    registry.entities.insert(id.to_string(), entity);
}

/// Single source of truth for whether a spawned entity should get a `NameplateTag`.
/// `nameplate: Some(false)` always suppresses; otherwise `show` (scene-level
/// `show_nameplates` or the dynamic-spawn equivalent) or an explicit `nameplate: Some(true))`
/// opt-in enables it.
pub fn should_insert_nameplate(nameplate: Option<bool>, show: bool) -> bool {
    nameplate != Some(false) && (show || nameplate == Some(true))
}

/// Single source of truth for resolving a scene's `label_depth_scale` setting for a stat
/// widget/nameplate — no per-widget override exists for these (unlike `WorldLabelDef`/
/// `EntityLabelDef`'s `depth_scale: Option<bool>`), so `per_label` is always `None` at every
/// call site today; the parameter exists to keep this function's contract identical to the one
/// scene `world_labels:`/entity `label:` resolve against, in case a per-widget override is ever
/// added. Returns `Some((reference_distance, min_scale_floor))` when scaling is active, or `None`
/// when the label should always render at its authored size.
///
/// Resolution order:
///   - `per_label = Some(false)` → always disabled, regardless of scene config.
///   - `per_label = Some(true)`  → always enabled; uses scene params or fallback defaults.
///   - `per_label = None`        → inherits scene config (enabled iff scene has a block).
///
/// `min_scale` is silently clamped to `[0.0, 1.0]` here — the documented valid range
/// (`LabelDepthScaleDef.min_scale`'s own doc comment) — since this is a per-widget spawn-time call
/// site (not per-frame, but still not a place to log on every call); the design-time
/// (`ironhold_cli validate`) and scene-load `warn!` diagnostics for an out-of-range authored value
/// live in `validate.rs`/`scene_loader.rs`'s `warn_label_depth_scale_min_scale_out_of_range`
/// respectively, and fire once per scene load, not per widget.
pub(crate) fn resolve_label_depth_scale(
    scene: Option<&crate::schema::scene_v2::LabelDepthScaleDef>,
    per_label: Option<bool>,
) -> Option<(f32, f32)> {
    let enabled = match per_label {
        Some(b) => b,
        None => scene.is_some(),
    };
    if !enabled {
        return None;
    }
    let (ref_dist, raw_min) = match scene {
        Some(cfg) => (cfg.reference_distance, cfg.min_scale.unwrap_or(0.0)),
        None => (crate::schema::scene_v2::default_label_ref_distance(), 0.0),
    };
    let min_floor = if raw_min.is_finite() { raw_min.clamp(0.0, 1.0) } else { 0.0 };
    Some((ref_dist, min_floor))
}

/// Temporary component inserted at spawn time when a prefab has a `behavior` path.
/// Replaced by `BehaviorHandle` + `EntityFsmState` once the asset resolves.
#[derive(Component)]
pub struct PendingBehavior(pub Handle<crate::schema::project::StateMachineAsset>);

/// Keeps the loaded `StateMachineAsset` handle alive so the asset server does not
/// evict the behavior between scene loads. Replaced from `PendingBehavior`.
#[derive(Component)]
pub struct BehaviorHandle(pub Handle<crate::schema::project::StateMachineAsset>);

/// Runtime FSM state for an entity with a `BehaviorHandle`.
/// The current field holds the name of the active state (matches a state in the asset).
#[derive(Component, Default)]
pub struct EntityFsmState {
    pub current: String,
}

/// Holds all `tags: ["player"]` GLB player configs for a scene whose player spawn is delayed
/// until terrain generation completes. A `Vec` (not a single `PlayerConfig`) so local co-op
/// scenes (2+ players) work the same whether or not the scene has terrain. The second field is
/// the scene's camera layout, parked here (a `LevelEntity` component, never a resource) so a
/// second `LoadScene` issued before the terrain is ready tears it down with the scene instead of
/// leaking it into the next one.
#[derive(Component)]
pub struct PendingPlayerConfig(pub Vec<PlayerConfig>, pub SceneCameraLayout);

/// The scene's `screen_layout:` as `spawn_players_and_camera` receives it (`GameSceneV2::screen_layout`).
/// `None` is an omitted field (warns on 2 or more players); `Some(Single)` is the deliberate, silent
/// one-camera form. Holding the authored enum means "both split and party set" cannot exist.
#[derive(Debug, Clone, Default)]
pub struct SceneCameraLayout(pub Option<crate::schema::player::ScreenLayoutDef>);

impl SceneCameraLayout {
    /// Builds the layout from the scene's `screen_layout:` field.
    pub fn from_scene(layout: Option<&crate::schema::player::ScreenLayoutDef>) -> Self {
        Self(layout.cloned())
    }

    /// The split configuration; `Some` only for `Split`.
    pub fn split(&self) -> Option<crate::schema::player::SplitScreenDef> {
        self.0.as_ref().and_then(|l| l.split())
    }

    /// The shared-camera configuration; `Some` only for `Shared`.
    pub fn party(&self) -> Option<crate::schema::player::PartyZoomDef> {
        self.0.as_ref().and_then(|l| l.party())
    }

    /// `true` when the scene wrote a `screen_layout:` (any variant, `Single` included).
    pub fn is_explicit(&self) -> bool {
        self.0.is_some()
    }
}

/// Stores the scene's tonemapping alongside `PendingPlayerConfig` for the terrain-delayed
/// player spawn path. `spawn_player_when_terrain_ready` reads this to apply the correct
/// tonemapping to the orbit camera once terrain generation is complete.
#[derive(Component)]
pub struct PendingTonemapping(pub bevy::core_pipeline::tonemapping::Tonemapping);

/// Holds a handle to an AnimationPolicy asset that is still loading.
/// Replaced by AnimationPolicyComponent once the asset resolves.
#[derive(Component)]
pub struct PendingAnimationPolicy(pub Handle<AnimationPolicy>);

/// Marks entities that belong to an overlay scene (e.g. pause menu, HUD).
/// Overlay entities are despawned by `Action::UnloadOverlay` and by any full `LoadScene`.
#[derive(Component)]
pub struct OverlayEntity;

/// Scene-authored `id` of a spawned UI node, inserted by `spawn_ui_element_node` in every
/// `UiNodeDef` arm so `Action::SetUiVisible` can find it. Ids are unique per scene, not across a
/// base scene plus an open overlay, so lookups apply to every match. Only an id-less `Group` can have
/// an empty id; it gets no `UiNodeId` at all, and the executor ignores an empty id.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct UiNodeId(pub String);

/// Marker component for the currently playing background music entity.
/// Used by `Action::PlayMusicLoop` to stop the previous track before starting a new one.
#[derive(Component)]
pub struct BackgroundMusic;

// ─── Load mode ────────────────────────────────────────────────────────────────

/// Controls whether the next `SceneHandleV2` load replaces the world or adds as an overlay.
/// Set by `action_executor_system` before loading; reset to Replace by `spawn_scene_v2` after use.
#[derive(Resource, Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum PendingSceneLoadMode {
    #[default]
    Replace,
    Overlay,
}

// ─── SystemParams ─────────────────────────────────────────────────────────────

/// Bundled SystemParam for spawn/despawn operations in `action_executor_system`.
/// Groups resources that would otherwise push the system past Bevy's 16-param limit.
#[derive(bevy::ecs::system::SystemParam)]
pub struct SpawnParams<'w, 's> {
    pub registry: ResMut<'w, SpawnRegistry>,
    pub prefab_catalog: Res<'w, LoadedPrefabCatalog>,
    pub spawn_points: Res<'w, LoadedSpawnPoints>,
    pub model_spawner: Res<'w, ModelSpawner>,
    pub merged_fixes: Res<'w, MergedModelFixes>,
    pub spawned: Query<'w, 's, (Entity, &'static SpawnId)>,
    pub pending_spawns: ResMut<'w, PendingEntitySpawns>,
    /// Every slot reserved or live; the four assignment sites decide through it (`capabilities::player::PlayerSlots`).
    pub player_slots: ResMut<'w, crate::capabilities::player::PlayerSlots>,
    pub pending_particles: ResMut<'w, crate::capabilities::particle::PendingParticleEffects>,
    pub pending_decals: ResMut<'w, crate::capabilities::decal::PendingDecalSpawns>,
    pub particle_quality: ResMut<'w, crate::capabilities::particle_budget::ParticleQuality>,
    pub nameplate_config: Res<'w, crate::capabilities::nameplate::NameplateSceneConfig>,
    /// The current scene handle (`Action::LoadScene` and the overlay actions read it). Bundled here (rather than added as a bare
    /// `action_executor_system` param) since that system is already at Bevy's 16-param ceiling. The hot-join arms read `open_seats` instead of the
    /// scene asset. See `planning/features/local_coop_hot_join_leave.md`.
    pub scene_handle: Option<Res<'w, SceneHandleV2>>,
    pub scenes: Res<'w, Assets<GameSceneV2>>,
    /// `Some(n)` only while the current scene is `Grid`-split (`n` = live camera-slot count);
    /// `None` for every other split mode. `Action::JoinPlayer` uses this both as its
    /// "is this scene hot-joinable" scope guard and as the base for computing the next slot.
    /// Read-only here — `drain_spawn_queue_system` (a separate system) owns the `ResMut` that
    /// actually increments it once a hot-join spawn completes.
    pub active_split_slot_count: Res<'w, ActiveSplitSlotCount>,
    /// Read (and cleared after consuming) by `Action::JoinPlayer` to bind the specific gamepad
    /// that triggered a gamepad-driven join directly onto the new player's
    /// `PlayerConfig.bound_gamepad`. `None` for a keyboard-triggered join — see
    /// `planning/features/gamepad_player_binding_hardening.md`.
    pub pending_join_gamepad: ResMut<'w, PendingJoinGamepad>,
    /// The keys and controller of each seat (the project's `seat_inputs:`), read by `Action::Spawn` and `Action::JoinPlayer` through `seat_player`.
    pub seat_inputs: Res<'w, SeatInputs>,
    /// The seats of the current scene that start empty and fill by hot join (`Action::JoinPlayer`, `Action::JoinPlayerBySeat`), resolved at its Replace load.
    pub open_seats: Res<'w, OpenSeats>,
}

/// A bundled SystemParam grouping the catalog resources to stay within Bevy's 16-param limit.
#[derive(bevy::ecs::system::SystemParam)]
pub struct SceneV2Params<'w> {
    pub scene_handle: Option<Res<'w, SceneHandleV2>>,
    pub scenes: Res<'w, Assets<GameSceneV2>>,
    pub config_handle: Res<'w, ProjectConfigHandle>,
    pub configs: Res<'w, Assets<ProjectConfig>>,
    pub asset_catalog: Res<'w, LoadedAssetCatalog>,
    pub prefab_catalog: Res<'w, LoadedPrefabCatalog>,
    pub project_root: Res<'w, ProjectRoot>,
    pub inventory_ui: ResMut<'w, crate::capabilities::inventory::LoadedInventoryUi>,
    pub container_ui: ResMut<'w, crate::capabilities::inventory::LoadedContainerUi>,
    /// What the player assigned to assignable action bar slots (item system S6): a rebuilt bar starts from it.
    pub bar_assignments: Res<'w, crate::capabilities::bar_assign::ActionBarAssignments>,
    /// The bag's size (panel slots past it are spawned faded; a panel smaller than the bag logs a warning).
    pub player_inventory: Res<'w, crate::capabilities::inventory::PlayerInventory>,
    /// `requires_quit` buttons are not spawned when this says the runner cannot quit.
    pub quit_support: Res<'w, crate::QuitSupport>,
    pub loaded_item_catalog: Res<'w, crate::capabilities::inventory::LoadedItemCatalog>,
    /// `spawn_scene_v2` is already at Bevy's 16-top-level-param `SystemParam` ceiling, so a
    /// player's `stat_label`/`world_stat_bar` widget queue (`DynamicStatUiQueue`) is bundled
    /// here rather than added as a bare param. See `planning/features/player_stat_widgets.md`.
    pub dynamic_stat_ui_queue: ResMut<'w, DynamicStatUiQueue>,
    /// Same 16-param ceiling reason as `dynamic_stat_ui_queue` above — the gamepad-bindings
    /// rebuild mirrors `project_key_bindings`/`loaded_key_bindings` (bare params on
    /// `spawn_scene_v2`) but can't join them as bare params without exceeding the limit.
    /// See `planning/features/gamepad_hot_join.md`.
    pub project_gamepad_bindings: Res<'w, ProjectGamepadBindings>,
    /// The keys and controller of each seat, read by `seat_player` when the scene's players are collected. Same 16-param ceiling reason.
    pub seat_inputs: Res<'w, SeatInputs>,
    pub loaded_gamepad_bindings: ResMut<'w, LoadedGamepadBindings>,
    /// A Replace-mode scene load releases the `Menu` hold (auto-resume). Same 16-param ceiling reason as above.
    pub sim_clock: ResMut<'w, crate::runtime::sim_clock::SimClock>,
    /// A Replace-mode scene load drops the latched `FixedUpdate` input edges (see `runtime/sim_input.rs`). Same 16-param ceiling reason as above.
    pub sim_input: ResMut<'w, crate::runtime::sim_input::SimInput>,
    /// A Replace-mode load drops the queued Rapier collisions of the old scene (fixed-tick plan, Phase 4a). Same 16-param ceiling reason.
    pub collision_queue: ResMut<'w, crate::capabilities::physics::CollisionEventQueue>,
    /// ... and the ones Rapier wrote in the last tick but the next tick's drain has not moved yet.
    pub collision_messages: ResMut<'w, Messages<bevy_rapier3d::prelude::CollisionEvent>>,
    /// Where `SceneEvent::Ready` is written the two other streams are stamped, so the interpreters read the new scene's `scene.ready` before
    /// its input (fixed-tick plan Phase 4c, `scene_ready_order.rs`). Same 16-param ceiling reason.
    pub ready_watermark: ResMut<'w, SceneReadyWatermark>,
    /// The old-world window and the teardown reset of a Replace load (`scene_replace.rs`). Same 16-param ceiling reason.
    pub replace: ReplaceTeardownParams<'w>,
    pub ui_messages: Res<'w, Messages<crate::runtime::messages::UiEvent>>,
    pub game_messages: Res<'w, Messages<crate::runtime::messages::GameEvent>>,
}

/// What `Action::Quit` needs: the exit message and whether this runner can quit at all (`QuitSupport`).
#[derive(bevy::ecs::system::SystemParam)]
pub struct QuitParams<'w> {
    pub exit: MessageWriter<'w, AppExit>,
    pub support: Res<'w, crate::QuitSupport>,
}

/// Bundles scene-load state resources to keep `action_executor_system` under Bevy's 16-param limit.
#[derive(bevy::ecs::system::SystemParam)]
pub struct SceneStateParams<'w, 's> {
    /// The player's layout of assignable action bar slots (item system S6): `AssignBarSlot` / `ClearBarSlot` write it.
    pub bar_assignments: ResMut<'w, crate::capabilities::bar_assign::ActionBarAssignments>,
    /// The assignable slots of the scenes that are loaded now: the two actions refuse a bar and slot that none of them is.
    pub assignable_slots: Query<'w, 's, &'static crate::capabilities::bar_assign::AssignableSlot>,
    pub load_mode: ResMut<'w, PendingSceneLoadMode>,
    /// The online actions (`SignIn`, `SubmitScore`, ...) push their requests onto this hub's outbox (`runtime/backend.rs`);
    /// `action_executor_system` is at the 16-param ceiling, so it reaches the hub through this bundle.
    pub backend_hub: ResMut<'w, crate::runtime::backend::BackendHub>,
    /// `PauseGame`/`ResumeGame`/`TogglePause` take/release the `Menu` hold here (`action_executor_system` is at the
    /// 16-param ceiling, so it reaches the clock through this bundle).
    pub sim_clock: ResMut<'w, crate::runtime::sim_clock::SimClock>,
    pub preloaded: ResMut<'w, PreloadedScenes>,
    pub preloaded_glbs: ResMut<'w, PreloadedGlbHandles>,
    pub game_vars: ResMut<'w, crate::GameVariables>,
    pub loaded_stats: ResMut<'w, crate::schema::stats::LoadedStats>,
    pub loaded_modifiers: Res<'w, crate::schema::stats::LoadedModifiers>,
    pub stat_map_query: Query<'w, 's, (&'static SpawnId, &'static mut crate::schema::stats::StatMap)>,
    pub global_transforms: Query<'w, 's, &'static GlobalTransform>,
    pub delayed_events: ResMut<'w, DelayedEventQueue>,
    /// The particle pool, for `reset_scene_bound_queues` at the `LoadScene` arm (`scene_replace.rs`).
    pub particle_pool: ResMut<'w, crate::capabilities::particle_renderer::ParticlePool>,
    /// The old-world window of a Replace load; also read by the overlay loads (refused while one is pending).
    pub replace_load: ResMut<'w, ReplaceLoad>,
    /// Opt-in log of every executed action (`ExecutedActionLog`, tests and the determinism harness); `None` in a game.
    pub executed_log: Option<ResMut<'w, crate::runtime::ExecutedActionLog>>,
    pub project_config: Option<Res<'w, ProjectConfig>>,
    pub current_target: ResMut<'w, crate::capabilities::action_bar::CurrentTarget>,
    /// Lets `SetTarget` resolve a target's prefab key for the target UI variables.
    pub prefab_keys: Query<'w, 's, &'static PrefabKey>,
    /// Read by `Action::ShowDamagePopup`/`ShowFloatingText` to decide whether to spawn
    /// `WorldLabelRank` siblings (same split-screen gate `drain_dynamic_stat_ui_system` uses) —
    /// otherwise a popup only ever renders in one simultaneously-visible split viewport,
    /// regardless of which player's action actually triggered it. See
    /// `planning/features/per_player_split_screen_targeting.md` Phase 2.
    pub active_split: Res<'w, ActiveSplitScreen>,
    pub dynamic_split: Res<'w, DynamicSplitConfig>,
    /// Lets `Action::SetTarget`/`ClearTarget` mirror the primary player's `PlayerTarget` alongside
    /// `current_target` above — without this, the ring (`target_indicator_system`) and
    /// `target_auto_clear_system`, both now driven by `PlayerTarget` rather than `CurrentTarget`,
    /// would silently stop reacting to these two rule-driven actions. See
    /// `planning/features/per_player_split_screen_targeting.md`.
    pub player_targets: Query<'w, 's, (Entity, &'static mut crate::capabilities::player::PlayerTarget, Option<&'static crate::capabilities::player::PlayerSlot>), With<crate::capabilities::player::CharacterController>>,
    pub audio_state: ResMut<'w, AudioState>,
    /// Runtime player preference for their own nameplate, flipped by `Action::ToggleOwnNameplate`.
    pub nameplate_pref: ResMut<'w, crate::capabilities::nameplate::PlayerNameplatePreference>,
    /// Used by `Action::ResetToSpawn` to read the NPC's stored spawn origin.
    pub npc_agents: Query<'w, 's, &'static crate::capabilities::npc::NpcAgent>,
    /// Used by `Action::ResetToSpawn` to teleport the entity's transform. `Without<ActiveCameraMode>`
    /// (**v2**) avoids a query-data conflict with the new `all_cameras` query below, which reads
    /// `&Transform` on camera entities — safe, since `ResetToSpawn` only ever targets NPCs/props,
    /// never a camera.
    pub transforms: Query<'w, 's, &'static mut Transform, Without<crate::capabilities::camera::ActiveCameraMode>>,
    /// Used by `Action::ResetToSpawn` to zero residual velocity after teleport.
    pub npc_velocities: Query<'w, 's, &'static mut bevy_rapier3d::prelude::Velocity>,
    /// Used by `Action::CameraShake` to insert `CameraShakeState` on every active orbit/party
    /// camera. Covers both marker components (not just `OrbitCameraMode`) so a `party:` scene's
    /// shared camera shakes too — see `capabilities::camera::camera_shake_system`'s own filter.
    /// `&CameraTargets` (**v2**) lets `Action::CameraShake`'s `seat` filter to one
    /// player's camera(s) instead of always shaking every active orbit/party camera.
    pub orbit_cameras: Query<'w, 's, (Entity, &'static crate::capabilities::camera::CameraTargets), Or<(
        With<crate::capabilities::camera::OrbitCameraMode>,
        With<crate::capabilities::camera::PartyCameraMode>,
    )>>,
    /// Every camera entity regardless of mode (**v2**, `Action::SetCameraMode`). `&CameraTargets`
    /// for `seat` targeting; `&AuthoredCameraMode` for resolving `mode: "default"`;
    /// `&Transform`/`Option<&Projection>` snapshotted into `CameraBlendState.from_*` before the
    /// mode switch is applied.
    pub all_cameras: Query<'w, 's, (
        Entity,
        &'static crate::capabilities::camera::CameraTargets,
        &'static crate::capabilities::camera::AuthoredCameraMode,
        &'static Transform,
        Option<&'static Projection>,
    ), With<crate::capabilities::camera::ActiveCameraMode>>,
    /// Used by `Action::SetCameraMode` (**v2**) to resolve the owning player's `InputMap` when
    /// switching a camera onto `CameraModeDef::Orbit` (needed for its keyboard-look bindings) —
    /// the switch-time analog of `PlayerConfig.inputs` at spawn time.
    pub character_controllers: Query<'w, 's, &'static crate::capabilities::player::CharacterController>,
    /// Players whose body the engine hid for a `hide_own_body` first-person camera; read by
    /// `Action::SetCameraMode` to un-hide the body when the camera leaves first person.
    pub own_body_hidden: Query<'w, 's, (), With<crate::capabilities::camera::OwnBodyHidden>>,
    /// Entities a designer hid with `SetEntityVisible(false)`: `Action::SetCameraMode` must not un-hide such a body when the camera leaves first person.
    pub gameplay_hidden: Query<'w, 's, (), With<GameplayHidden>>,
    /// Named camera-mode registry for the current scene (**v2**) — `Action::SetCameraMode`
    /// resolves its `mode` string against this (the `"default"` sentinel is handled separately,
    /// against each target camera's own `AuthoredCameraMode`).
    pub loaded_camera_modes: Res<'w, LoadedCameraModes>,
    /// Cleared on `LoadScene` so stale dialogue state doesn't bleed across scene transitions.
    pub active_dialogue: ResMut<'w, crate::capabilities::dialogue::ActiveDialogue>,
    /// Player inventory — persists across scene loads.
    pub player_inventory: ResMut<'w, crate::capabilities::inventory::PlayerInventory>,
    /// Loaded item catalog for the current project.
    pub loaded_item_catalog: Res<'w, crate::capabilities::inventory::LoadedItemCatalog>,
    /// ECS entities for InventoryPanel and ShopPanel (set by scene loader).
    pub inventory_ui: ResMut<'w, crate::capabilities::inventory::LoadedInventoryUi>,
    /// ECS entity for ContainerPanel and active container (set by scene loader / OpenContainer).
    pub container_ui: ResMut<'w, crate::capabilities::inventory::LoadedContainerUi>,
    /// Entity-attached inventories (containers like chests).
    pub container_inventories: Query<'w, 's, (&'static SpawnId, &'static mut crate::capabilities::inventory::Inventory)>,
    /// Visibility query for the InventoryPanel node.
    /// `Without<ShopPanelMarker>` makes this disjoint from `shop_panel_q` so both can borrow `&mut Visibility`.
    pub inventory_panel_q: Query<'w, 's, (Entity, &'static mut Visibility), (With<crate::capabilities::inventory::InventoryPanelMarker>, Without<crate::capabilities::inventory::ShopPanelMarker>, Without<crate::capabilities::inventory::ContainerPanelMarker>)>,
    /// Visibility query for the ShopPanel node. Also reads `ShopPanelMarker` for `font_size`.
    /// `Without<InventoryPanelMarker>` makes this disjoint from `inventory_panel_q`.
    pub shop_panel_q: Query<'w, 's, (Entity, &'static mut Visibility, &'static crate::capabilities::inventory::ShopPanelMarker), (With<crate::capabilities::inventory::ShopPanelMarker>, Without<crate::capabilities::inventory::InventoryPanelMarker>, Without<crate::capabilities::inventory::ContainerPanelMarker>)>,
    /// Used by `OpenShop` to find the entries-area child so only entries are despawned on re-open,
    /// preserving the header + close button.
    pub shop_entries_q: Query<'w, 's, (Entity, &'static ChildOf), With<crate::capabilities::inventory::ShopEntriesContainerMarker>>,
    /// Visibility query for the ContainerPanel node.
    pub container_panel_q: Query<'w, 's, (Entity, &'static mut Visibility), (With<crate::capabilities::inventory::ContainerPanelMarker>, Without<crate::capabilities::inventory::InventoryPanelMarker>, Without<crate::capabilities::inventory::ShopPanelMarker>)>,
    /// UI nodes addressable by `Action::SetUiVisible` (the only core writer of `Node.display`).
    pub ui_nodes_q: Query<'w, 's, (&'static UiNodeId, &'static mut Node)>,
    /// Remaining shop stock per merchant entity (`capabilities/inventory.rs`); cleared on `LoadScene`.
    pub merchant_stock: ResMut<'w, crate::capabilities::inventory::MerchantStockState>,
    /// Every player, read-only, so `item_actions::primary_player_id` can pick the lowest `PlayerSlot`.
    pub primary_players: Query<'w, 's, (&'static SpawnId, Option<&'static crate::capabilities::player::PlayerSlot>), With<crate::capabilities::player::CharacterController>>,
}

/// Bundles material-related assets to keep `spawn_scene_v2` under Bevy's 16-param limit.
#[derive(bevy::ecs::system::SystemParam)]
pub struct SceneMaterialParams<'w> {
    pub images: ResMut<'w, Assets<Image>>,
    pub standard: ResMut<'w, Assets<StandardMaterial>>,
    pub terrain: ResMut<'w, Assets<TerrainMaterial>>,
    pub custom: ResMut<'w, Assets<crate::capabilities::custom_material::CustomMaterial>>,
    pub built: ResMut<'w, BuiltMaterials>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub radar: ResMut<'w, Assets<crate::capabilities::stat_radar::RadarMaterial>>,
    pub color_materials: Option<ResMut<'w, Assets<ColorMaterial>>>,
    pub atlas_layouts: Option<ResMut<'w, Assets<TextureAtlasLayout>>>,
}

// ─── Utilities ────────────────────────────────────────────────────────────────

/// Resolves a project-relative path against the project root directory.
/// If `project_root` is empty the path is returned as-is.
pub fn resolve_project_path(project_root: &str, path: &str) -> String {
    if project_root.is_empty() {
        return path.to_string();
    }
    format!("{}/{}", project_root, path)
}

/// Generates a minimal 1×1 cubemap `Image` from top/bottom gradient colours.
/// Used as a fallback environment map when no `.ktx2` assets are provided.
pub(crate) fn generate_cubemap(config: &crate::schema::GeneratedEnvironmentMapLight) -> Image {
    let top = [
        (config.top_color.0 * 255.0) as u8,
        (config.top_color.1 * 255.0) as u8,
        (config.top_color.2 * 255.0) as u8,
        255,
    ];
    let bottom = [
        (config.bottom_color.0 * 255.0) as u8,
        (config.bottom_color.1 * 255.0) as u8,
        (config.bottom_color.2 * 255.0) as u8,
        255,
    ];
    let mid = [
        ((config.top_color.0 + config.bottom_color.0) * 0.5 * 255.0) as u8,
        ((config.top_color.1 + config.bottom_color.1) * 0.5 * 255.0) as u8,
        ((config.top_color.2 + config.bottom_color.2) * 0.5 * 255.0) as u8,
        255,
    ];

    let mut data = Vec::new();
    for i in 0..6 {
        let color = match i {
            2 => top,
            3 => bottom,
            _ => mid,
        };
        data.extend_from_slice(&color);
    }

    let mut image = Image::new(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 6 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );

    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });

    image
}

#[cfg(test)]
mod scene_camera_layout_tests {
    use super::SceneCameraLayout;
    use crate::schema::player::{ScreenLayoutDef, SplitOrientation};

    #[test]
    fn omitted_and_single_both_give_no_layout_but_only_single_is_explicit() {
        let omitted = SceneCameraLayout::from_scene(None);
        assert!(omitted.split().is_none() && omitted.party().is_none() && !omitted.is_explicit(), "omitted warns on 2+ players");
        let single = SceneCameraLayout::from_scene(Some(&ScreenLayoutDef::Single));
        assert!(single.split().is_none() && single.party().is_none() && single.is_explicit(), "Single is the deliberate, silent form");
    }

    #[test]
    fn split_and_shared_fill_exactly_one_side() {
        let split = SceneCameraLayout::from_scene(Some(&ScreenLayoutDef::Split {
            orientation: SplitOrientation::Grid, dynamic: None, own_viewport_only: true,
        }));
        assert!(split.is_explicit() && split.party().is_none());
        let s = split.split().expect("Split fills `split`");
        assert!(s.orientation == SplitOrientation::Grid && s.own_viewport_only);
        let shared = SceneCameraLayout::from_scene(Some(&ScreenLayoutDef::Shared { zoom_margin: 6.0, allow_manual_zoom: true }));
        assert!(shared.is_explicit() && shared.split().is_none());
        let p = shared.party().expect("Shared fills `party`");
        assert_eq!((p.zoom_margin, p.allow_manual_zoom), (6.0, true));
    }
}

#[cfg(test)]
mod queued_fill_tests {
    use super::*;

    fn queued(fill: SeatFill) -> QueuedSpawn {
        QueuedSpawn {
            prefab_def: Default::default(),
            model_path: String::new(),
            transform: Transform::default(),
            spawn_id: String::new(),
            prefab_key: String::new(),
            project_root: String::new(),
            player_config: None,
            fill,
        }
    }

    /// The viewport cap counts every queued fill that will take a split viewport (a hot join and a `Spawn` into an open seat), never a plain spawn; only a
    /// join counts as a pending join (the `coop.lobby_full` and claimed-pad rules).
    #[test]
    fn queued_split_fills_count_joins_and_placed_into_split_but_not_placed() {
        let mut q = PendingEntitySpawns::default();
        assert_eq!((q.split_fills(), q.has_join()), (0, false));
        q.0.push_back(queued(SeatFill::Placed));
        q.0.push_back(queued(SeatFill::PlacedIntoSplit));
        assert_eq!((q.split_fills(), q.has_join()), (1, false), "a placed fill into the split takes a viewport but is no join");
        q.0.push_back(queued(SeatFill::Join));
        assert_eq!((q.split_fills(), q.has_join()), (2, true));
        assert!(SeatFill::PlacedIntoSplit.takes_split_viewport() && !SeatFill::PlacedIntoSplit.is_join());
        assert!(!SeatFill::Placed.takes_split_viewport() && SeatFill::Join.is_join());
    }
}
