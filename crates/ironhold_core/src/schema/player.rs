use bevy::prelude::*;
use bevy::input::mouse::MouseButton;
use bevy::input::gamepad::GamepadButton;
use serde::Deserialize;
use std::collections::HashMap;
use crate::schema::catalog::MovementConfig;

/// Where a player's visual body + physics collider come from. Dispatched on by
/// `spawn_player_entity_core` for body construction only — every other player-construction
/// concern (`PlayerSlot`, `StatMap`, material override, nameplate, stat widgets) is shared
/// unconditionally by both variants. See `planning/features/player_model_source_unification.md`.
#[derive(Debug, Clone)]
pub enum PlayerModelSource {
    /// A GLB model, resolved from the asset catalog. The `#`-fragment (if any) is the scene
    /// name within the glTF file — stripped by the loader before use.
    Glb(String),
    /// A primitive (capsule/etc.) shape built at spawn time — same construction path a
    /// `kind: Primitive` NPC/prop already uses, plus cosmetic `children`.
    Primitive {
        shape: crate::schema::catalog::PrimitiveShapeKind,
        params: crate::schema::catalog::PrimitiveParams,
        children: Vec<crate::schema::catalog::ChildPrimitiveDef>,
    },
}

// `PlayerConfig` is assembled programmatically (`assemble_player_config`), never deserialized
// directly from scene RON — so it doesn't need `Deserialize`, and `PlayerModelSource` (which
// can't derive it meaningfully anyway, since RON never authors this type) doesn't need it either.
#[derive(Debug, Clone)]
pub struct PlayerConfig {
    pub model_source: PlayerModelSource,
    pub initial_position: (f32, f32, f32),
    /// Legacy orbit-camera tuning — always resolved (defaulted if the prefab omits `camera:`).
    /// Used directly as the fallback `CameraModeDef::Orbit` payload when `camera_mode` is absent,
    /// and as the base tuning for the local-coop party/split camera dispatch (which reads this
    /// player's `camera` regardless of `camera_mode`, since that dispatch predates and is
    /// orthogonal to camera-mode selection — see `planning/features/camera_modes.md`). The
    /// co-op LAYOUT (split / shared) is not here: it is the scene's `screen_layout:` field.
    pub camera: CameraConfig,
    /// Named camera preset, from `PrefabComponents.camera_mode`. `None` means "use the legacy
    /// `camera` field as an `Orbit` mode" — resolved by `resolve_camera_mode`, not by re-checking
    /// field presence (both `camera` and `camera_mode` are independently already-defaulted/
    /// optional, so there's no tag-vs-field ambiguity by the time a `PlayerConfig` exists).
    pub camera_mode: Option<crate::schema::camera::CameraModeDef>,
    /// The resolved keys and controller of the seat this player sits in. **Written only by `seat_player`** (`scene_manager/seat_inputs.rs`), together with
    /// `slot`, so no spawn site can decide a slot and forget the keys; `assemble_player_config` leaves the engine defaults here.
    pub inputs: InputMap,
    /// The prefab's control scheme (`components.controls`), the role mapping `seat_player` resolves the seat's keys with.
    pub controls: ControlScheme,
    /// Maximum distance for `target_next` targeting (`components.target_range`, default 30). Spawned as the `TargetRange` component.
    pub target_range: f32,

    /// Path to the animation policy file, relative to the project root.
    /// e.g. "prefabs/animation/player_policy.ron"
    /// When absent, no animation system is attached to the player.
    pub animation_policy: Option<String>,

    /// Movement tuning read from `prefab.components.movement`.
    pub movement: MovementConfig,

    /// Scene entity id (e.g. `"player_01"`) — set by the scene loader so the player gets a
    /// `SpawnId` + `SpawnRegistry` entry like every other entity (enables id-targeted actions
    /// such as `ShowDamagePopup(entity: "player_01")`). Defaults empty for any RON-loaded use.
    pub spawn_id: String,
    /// Prefab catalog key (e.g. `"player_warrior"`) — set by the scene loader for `PrefabKey`.
    pub prefab_key: String,
    /// Resolved display name for the player's nameplate widget. `None` = no nameplate.
    pub nameplate_display_name: Option<String>,
    /// `PrefabDef.nameplate` override forwarded to `NameplateTag`.
    pub nameplate_override: Option<bool>,
    /// The player's own body is hidden from the start (`FirstPersonCameraDef.hide_own_body` on a
    /// `FirstPerson` camera): `Visibility::Hidden` on the player root, plus no nameplate, stat label
    /// or world stat bar (all of which would hover over an invisible body). See `OwnBodyHidden`.
    pub hide_own_body: bool,
    /// The seat the designer wrote on the scene entity or `Action::Spawn` (`seat: "p2"`), the *request*; `None` when none was written.
    /// The assignment site (`PlayerSlots`) turns it into `slot`.
    pub requested_seat: Option<crate::schema::seat::SeatRef>,
    /// The slot this player was **assigned** (`PlayerSlots`, S1a): decided when the spawn is collected or queued, never when it spawns. Starts at `0`
    /// in `assemble_player_config`; the assignment site overwrites it (explicit seats first, then seatless players take the lowest free seats).
    /// `spawn_player_entity_core` writes it as `PlayerSlot`, and `LocalSeat.local_index` equals it while every player is local.
    pub slot: u32,
    /// Pre-resolved gamepad `Entity` for a hot-joined player only (`Action::JoinPlayer`'s
    /// executor arm sets this from the `PendingJoinGamepad` it captured at join-input time).
    /// Scene-load-time player construction always leaves this `None` — those players resolve
    /// their `InputMap.gamepad_index` seed through the normal pending `BoundGamepad` retry in
    /// `gamepad_bind_system` instead, same as before this field existed. Not deserialized: this
    /// is a pure runtime field with no RON representation (`PlayerConfig` is not `Deserialize`).
    /// See `planning/features/gamepad_player_binding_hardening.md`.
    pub bound_gamepad: Option<Entity>,
    /// Forwarded from `PrefabDef.material`. Applied via `PendingMaterialOverride` in
    /// `spawn_player_entity_core`, same mechanism as the generic Actor/Prop spawn path
    /// (`spawn_prefab_instance`) — players have their own dedicated spawn path that does not
    /// otherwise read `PrefabDef.material` at all.
    pub material: Option<String>,
    /// Forwarded from `PrefabDef.stat_templates`. When non-empty, `spawn_player_entity_core`
    /// inserts a `StatMap` component on the player entity (same mechanism NPCs/props already use
    /// via `attach_prefab_features`) — giving this player their own independent stat pool. Empty
    /// by default, so a player prefab with no `stat_templates` gets no `StatMap` and the action
    /// bar's `SlotCost` falls back to the global `LoadedStats` resource exactly as before this
    /// field existed. See `planning/features/per_player_stat_pools.md`.
    pub stat_templates: Vec<crate::schema::stats::StatTemplateDef>,
    /// Forwarded from `PrefabDef.stat_label`. When set, `spawn_player_entity_core` queues a
    /// floating stat-label widget for this player via `DynamicStatUiQueue`, the same mechanism
    /// NPC/prop `Action::Spawn` entities use — giving players first-class stat widgets instead
    /// of the field silently parsing and doing nothing. See
    /// `planning/features/player_stat_widgets.md`.
    pub stat_label: Option<crate::schema::catalog::StatLabelDef>,
    /// Forwarded from `PrefabDef.world_stat_bar`. Same mechanism as `stat_label` above.
    pub world_stat_bar: Option<crate::schema::catalog::WorldStatBarDef>,
}

impl PlayerConfig {
    /// The stable local number (ring and camera `RenderLayers`, label colour): **the one source** every spawn site reads, equal to the slot while every
    /// player is local. Becomes `LocalSeat.local_index`.
    pub fn local_index(&self) -> u32 {
        self.slot
    }
}

/// Camera tuning (offset, radii, speeds). `deny_unknown_fields`: the co-op layout fields
/// `split:` / `party:` used to live here and moved to the scene's `screen_layout:`, so a stale
/// leftover is a load error with a hint, not a silently ignored field.
///
/// Every field has its own serde default (the values of `CameraConfig::default()`), so a prefab can
/// write just the part it wants to change, e.g. `camera: ( recenter: ( when: Moving ) )`. Per-field
/// defaults (not a struct-level `#[serde(default)]`) so the defaults live in one place, the
/// `Default` impl below calls the same functions.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct CameraConfig {
    /// Camera offset from the character at start (x, y, z). Its length is the start radius.
    /// Default: (0, 5, 10).
    #[serde(default = "default_camera_offset")]
    pub offset: (f32, f32, f32),
    /// Point the camera looks at, relative to the character. Default: (0, 2, 0).
    #[serde(default = "default_camera_look_at_offset")]
    pub look_at_offset: (f32, f32, f32),
    /// Scroll-wheel zoom speed. Default: 10.0.
    #[serde(default = "default_camera_zoom_speed")]
    pub zoom_speed: f32,
    /// Mouse-drag orbit speed. Default: 0.5.
    #[serde(default = "default_camera_orbit_speed")]
    pub orbit_speed: f32,
    /// Closest zoom radius. Default: 2.0.
    #[serde(default = "default_camera_min_radius")]
    pub min_radius: f32,
    /// Farthest zoom radius. Default: 20.0.
    #[serde(default = "default_camera_max_radius")]
    pub max_radius: f32,
    /// Minimum pitch in radians (looking up). Default: 0.1.
    #[serde(default = "default_min_pitch")]
    pub min_pitch: f32,
    /// Maximum pitch in radians (looking down). Default: 0.9.
    #[serde(default = "default_max_pitch")]
    pub max_pitch: f32,
    /// Mouse button that orbits the camera. `"Left"`, `"Right"`, or `"Either"`. Default: `"Either"`.
    #[serde(default = "default_orbit_button")]
    pub orbit_button: String,
    /// Mouse button that also rotates the character yaw while orbiting.
    /// `"Left"`, `"Right"`, or `None`. Default: `"Right"`.
    #[serde(default = "default_character_rotate_button")]
    pub character_rotate_button: Option<String>,
    /// Camera pitch at scene start in radians. Default: 0.5.
    #[serde(default = "default_initial_pitch")]
    pub initial_pitch: f32,
    /// Camera yaw at scene start in radians, **relative to the character's facing** (0 = directly
    /// behind it). Default: 0.0.
    #[serde(default)]
    pub initial_yaw: f32,
    /// Angular rate (radians/sec) for keyboard-held camera look (`InputMap.look_left`/
    /// `look_right`/`look_up`/`look_down`). Deliberately NOT the same field as `orbit_speed`,
    /// which is tuned as a mouse-pixel-delta multiplier and would be far too slow
    /// (~15s/revolution at this scene's `orbit_speed: 0.4`) if reused as a keyboard-hold rate.
    /// Default: 2.0 (~3.1s per full yaw revolution held).
    #[serde(default = "default_look_speed")]
    pub look_speed: f32,
    /// Field of view in degrees. Static in v1 (applied once at spawn); interpolating it during
    /// a `SetCameraMode` transition is v2 scope. Default: 45.0.
    #[serde(default = "default_fov")]
    pub fov: f32,
    /// Blend behavior when `SetCameraMode` switches onto this mode (**v2**). Absent = instant cut.
    #[serde(default)]
    pub transition: Option<crate::schema::camera::CameraTransition>,
    /// Swing an orbited camera back behind the character. Default: off (`when: Never`). See
    /// `RecenterDef`.
    #[serde(default)]
    pub recenter: RecenterDef,
}

fn default_camera_offset() -> (f32, f32, f32) { (0.0, 5.0, 10.0) }
fn default_camera_look_at_offset() -> (f32, f32, f32) { (0.0, 2.0, 0.0) }
fn default_camera_zoom_speed() -> f32 { 10.0 }
fn default_camera_orbit_speed() -> f32 { 0.5 }
fn default_camera_min_radius() -> f32 { 2.0 }
fn default_camera_max_radius() -> f32 { 20.0 }

/// The engine's fallback `Orbit` camera tuning, used whenever a player prefab authors neither
/// `camera` nor `camera_mode`, and the base a partially written `camera: ( ... )` fills up from.
/// `ironhold_cli` reads `min_radius`/`max_radius` from here for its `label_depth_scale` check.
impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            offset: default_camera_offset(),
            look_at_offset: default_camera_look_at_offset(),
            zoom_speed: default_camera_zoom_speed(),
            orbit_speed: default_camera_orbit_speed(),
            min_radius: default_camera_min_radius(),
            max_radius: default_camera_max_radius(),
            min_pitch: default_min_pitch(),
            max_pitch: default_max_pitch(),
            orbit_button: default_orbit_button(),
            character_rotate_button: default_character_rotate_button(),
            initial_pitch: default_initial_pitch(),
            initial_yaw: 0.0,
            look_speed: default_look_speed(),
            fov: default_fov(),
            transition: None,
            recenter: RecenterDef::default(),
        }
    }
}

/// When an orbited camera swings back to sit behind the character (`CameraConfig.recenter`).
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecenterWhen {
    /// Never recenter (default): the camera stays where the player left it relative to the character.
    #[default]
    Never,
    /// Recenter only while the character is moving, once `delay_secs` have passed since the last look input.
    Moving,
    /// Recenter after `delay_secs` without look input, whatever the character does.
    Always,
}

/// Recenter tuning for an `Orbit` camera: the camera's angle relative to the character's facing
/// decays to 0 (directly behind) along the shortest arc. Presentation only (never changes the
/// character, not part of the sim digest). Ignored by `Party`/`Shared` and `FirstPerson` cameras.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RecenterDef {
    /// When to recenter. Default: `Never`.
    #[serde(default)]
    pub when: RecenterWhen,
    /// Seconds without look input (orbit drag, camera look keys, pad right stick Y) before
    /// recentering starts. Must be >= 0. Default: 1.5.
    #[serde(default = "default_recenter_delay_secs")]
    pub delay_secs: f32,
    /// Degrees per second the camera swings back at. Must be > 0. Default: 180.0.
    #[serde(default = "default_recenter_speed_deg")]
    pub speed_deg: f32,
}

fn default_recenter_delay_secs() -> f32 { 1.5 }
fn default_recenter_speed_deg() -> f32 { 180.0 }

impl RecenterDef {
    /// Range problems, one message each (shared by `ironhold_cli validate` and the runtime spawn warning):
    /// a negative or non-finite `delay_secs`, a non-positive or non-finite `speed_deg`.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !(self.delay_secs.is_finite() && self.delay_secs >= 0.0) {
            out.push(format!("recenter.delay_secs {} must be 0 or more (seconds without look input before the camera swings back)", self.delay_secs));
        }
        if !(self.speed_deg.is_finite() && self.speed_deg > 0.0) {
            out.push(format!("recenter.speed_deg {} must be greater than 0 (degrees per second the camera swings back at)", self.speed_deg));
        }
        out
    }
}

impl Default for RecenterDef {
    fn default() -> Self {
        Self {
            when: RecenterWhen::Never,
            delay_secs: default_recenter_delay_secs(),
            speed_deg: default_recenter_speed_deg(),
        }
    }
}

// 45.0, not a rounder "60.0", deliberately: Bevy's `PerspectiveProjection::default()` is exactly
// `(PI / 4.0).to_degrees()` = 45°, and every camera in every existing project rendered at that
// FOV before this field existed (nothing inserted a `Projection` component at all). Defaulting to
// anything else silently widens every existing scene's framing the moment `fov` starts being
// applied — caught by 3 independent post-implementation reviews, since it would also invalidate
// every `screenshot_baselines/scenes/` entry. Omitting `fov:` must reproduce the exact pre-v1
// framing; a designer who wants a wider/narrower view now has an explicit dial to reach for it.
pub(crate) fn default_fov() -> f32 { 45.0 }

/// Local co-op shared-camera zoom behavior: the RUNTIME form of `ScreenLayoutDef::Shared` (built by
/// `ScreenLayoutDef::party`). Not deserialized: `ScreenLayoutDef` is the authored type, so a field added
/// here must be added to `Shared` too (a test pins the defaults of both).
#[derive(Debug, Clone, PartialEq)]
pub struct PartyZoomDef {
    /// Extra distance added beyond the raw max pairwise distance between players, so they
    /// aren't framed edge-to-edge.
    pub zoom_margin: f32,
    /// Whether manual scroll-zoom still nudges the derived radius (as an offset on top of the
    /// distance-driven value, not a replacement for it). Default: `false` — radius is fully
    /// derived from player separation, matching "camera zooms based on player distance" with
    /// no player-controlled override fighting it.
    pub allow_manual_zoom: bool,
}

/// Local co-op split-screen configuration: the RUNTIME form of `ScreenLayoutDef::Split` (built by
/// `ScreenLayoutDef::split`). Not deserialized: `ScreenLayoutDef` is the authored type, so a field added
/// here must be added to `Split` too (a test pins the defaults of both).
#[derive(Debug, Clone, PartialEq)]
pub struct SplitScreenDef {
    /// The fixed split axis when `dynamic` is unset (Stage 3/4 behavior). When `dynamic` IS set,
    /// this instead becomes a rare tie-break hint — used only on the exact frame the two players
    /// are equally separated on both axes — since the live split axis is otherwise chosen
    /// automatically from their actual relative position. Optional because dynamic-mode authors
    /// usually don't need to think about it; defaults to `Vertical` (in `ScreenLayoutDef::Split`).
    pub orientation: SplitOrientation,
    /// Local co-op only: when set, the screen starts merged into a single shared camera (framing
    /// both players like `party`) and automatically splits into two independent per-player
    /// cameras once they separate beyond `split_distance`, merging back below `merge_distance`.
    /// See `DynamicSplitDef`.
    pub dynamic: Option<DynamicSplitDef>,
    /// When `true`, a player's target-indicator ring is visible only in their own viewport,
    /// instead of every ring being visible in every split viewport (the default). Applies to
    /// `Vertical`/`Horizontal`/`Grid`/`dynamic` split; a party-only scene (no split cameras) has
    /// no per-viewport concept to restrict to, so the field is simply inert there. Rings are
    /// still tinted per-owner by `PLAYER_LABEL_COLORS` regardless of this setting.
    pub own_viewport_only: bool,
}

/// How the screen is shared between local co-op players: the scene's `screen_layout:` field.
/// Struct variants (single parens, like `Action`), so `Split(orientation: Vertical)` is the
/// form, never `Split((..))`. Every variant rejects unknown fields: a typo is an error, not a
/// silently applied default. An omitted field means "no layout" (fine for one player; a
/// `validate` error for two or more). The camera TUNING stays on the player prefab.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum ScreenLayoutDef {
    /// One viewport per player. The same fields as the runtime type `SplitScreenDef` (keep both in step;
    /// `split()` converts, and a test pins the defaults).
    Split {
        #[serde(default)]
        orientation: SplitOrientation,
        #[serde(default)]
        dynamic: Option<DynamicSplitDef>,
        #[serde(default)]
        own_viewport_only: bool,
    },
    /// One camera follows everyone. The same fields as the runtime type `PartyZoomDef` (keep both in step;
    /// `party()` converts, and a test pins the defaults).
    Shared {
        zoom_margin: f32,
        #[serde(default)]
        allow_manual_zoom: bool,
    },
    /// One camera on the first player, deliberately (no warning).
    Single,
}

impl ScreenLayoutDef {
    /// The runtime split configuration, `Some` only for `Split`.
    pub fn split(&self) -> Option<SplitScreenDef> {
        match self {
            ScreenLayoutDef::Split { orientation, dynamic, own_viewport_only } => Some(SplitScreenDef {
                orientation: *orientation,
                dynamic: dynamic.clone(),
                own_viewport_only: *own_viewport_only,
            }),
            _ => None,
        }
    }

    /// The runtime shared-camera configuration, `Some` only for `Shared`.
    pub fn party(&self) -> Option<PartyZoomDef> {
        match self {
            ScreenLayoutDef::Shared { zoom_margin, allow_manual_zoom } => Some(PartyZoomDef {
                zoom_margin: *zoom_margin,
                allow_manual_zoom: *allow_manual_zoom,
            }),
            _ => None,
        }
    }
}

/// How the window is divided between local co-op players' individual cameras.
/// `Vertical`, `Horizontal`, and `Grid` are all implemented; when `SplitScreenDef.dynamic` is set,
/// the live split axis is chosen automatically between `Vertical`/`Horizontal` instead (see
/// `SplitScreenDef.orientation`'s doc) — `dynamic` does not support `Grid`.
#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SplitOrientation {
    /// Left half / right half, split down the middle. Always exactly 2-way.
    #[default]
    Vertical,
    /// Top half / bottom half, split down the middle. Always exactly 2-way.
    Horizontal,
    /// N-way grid (`cols = ceil(sqrt(count))`, `rows = ceil(count / cols)`), static only (no
    /// `dynamic` support). Player count is read from the scene's entity count at load, capped at
    /// `MAX_SPLIT_PLAYERS` — see `capabilities::camera::split_screen_viewport_system`. A count of
    /// 3 leaves one grid cell empty; more than `MAX_SPLIT_PLAYERS` players spawn cameraless.
    Grid,
}

/// Local co-op dynamic split-screen tuning, authored as `screen_layout: Split(.., dynamic: (..))`.
/// Self-contained rather than reusing `Shared(..)` — `Split` and `Shared` are different variants,
/// so dynamic mode carries its own merged-camera margin. `merged_zoom_margin`/
/// `merged_allow_manual_zoom` mirror `PartyZoomDef`'s fields exactly; dynamic mode spawns its own
/// internal Party-mode camera for the merged state using them.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DynamicSplitDef {
    /// Distance beyond which the merged camera splits into two independent per-player cameras.
    /// No default — the right value depends on room size and player `walk_speed`, so it must be
    /// authored per-scene.
    pub split_distance: f32,
    /// Distance below which a split view merges back into one shared camera. Must be less than
    /// `split_distance` (the gap prevents flicker right at either boundary) — if authored
    /// backwards, a warning is logged and it's clamped just below `split_distance`. No default,
    /// same reasoning as `split_distance`.
    pub merge_distance: f32,
    /// Extra distance added beyond the raw pairwise distance between players while merged —
    /// same meaning as `PartyZoomDef.zoom_margin`.
    pub merged_zoom_margin: f32,
    /// Whether manual scroll-zoom still nudges the merged camera's derived radius — same meaning
    /// as `PartyZoomDef.allow_manual_zoom`. Default: `false`.
    #[serde(default)]
    pub merged_allow_manual_zoom: bool,
}

fn default_min_pitch() -> f32 { 0.1 }
fn default_max_pitch() -> f32 { 0.9 }
fn default_orbit_button() -> String { "Either".to_string() }
fn default_character_rotate_button() -> Option<String> { Some("Right".to_string()) }
fn default_initial_pitch() -> f32 { 0.5 }
fn default_look_speed() -> f32 { 2.0 }

/// Which control scheme (`components.controls` on a player prefab) decides how a seat's keys are used and supplies the **defaults** for the `seat_inputs:` fields a designer left out.
/// Any field the designer writes always wins over the scheme, and a bare `None` unbinds it.
/// `ThirdPerson` (the default) reproduces the engine's long-standing defaults exactly.
///
/// `FirstPerson` defaults: `left`/`right` (turn) unbound, `strafe_left: "KeyA"`,
/// `strafe_right: "KeyD"`, `strafe_mouse_button: None` (the left mouse button is the fire
/// button), `run_mode: Hold`. See `planning/features/done/first_person_starter.md`.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlScheme {
    #[default]
    ThirdPerson,
    FirstPerson,
}

/// How the run key behaves: `Toggle` flips between walking and running on each press (the
/// engine's long-standing behaviour); `Hold` runs only while the key (or gamepad button) is held.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunMode {
    #[default]
    Toggle,
    Hold,
}

/// Where a resolved `InputMap` binding came from, for `ironhold inspect`/`query`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingSource {
    /// The designer wrote the field in the seat's `seat_inputs:` entry.
    Authored,
    /// The field was left out and the selected scheme supplies a non-engine default.
    Scheme(ControlScheme),
    /// The field was left out and the engine default applies.
    Default,
}

/// A player's input bindings. **This is the resolved type**: every consumer reads it as-is. It is never
/// written in RON: [`InputMap::resolve`] builds it from the seat's `seat_inputs:` entry (the project file), the
/// prefab's `components.controls` scheme and the engine defaults, in that order.
///
/// Every key field is an `Option<String>`: `None` means **unbound**. **`InputMap::default()` is "the engine
/// keys, no controller"**; a runtime player always goes through `resolve`, which also seeds the controller.
#[derive(Debug, Clone)]
pub struct InputMap {
    /// Which scheme supplied the defaults (`controls:` in RON). Default: `ThirdPerson`.
    pub controls: ControlScheme,
    /// Move forward. Default: `"KeyW"`.
    pub forward: Option<String>,
    /// Move backward. Default: `"KeyS"`.
    pub backward: Option<String>,
    /// **Turn** left (rotate the character). Strafes instead while `strafe_mouse_button` is held.
    /// Default: `"KeyA"` (`FirstPerson`: unbound).
    pub left: Option<String>,
    /// **Turn** right (rotate the character). Strafes instead while `strafe_mouse_button` is held.
    /// Default: `"KeyD"` (`FirstPerson`: unbound).
    pub right: Option<String>,
    /// Strafe left, relative to the character's facing. Default: unbound (`FirstPerson`: `"KeyA"`).
    pub strafe_left: Option<String>,
    /// Strafe right, relative to the character's facing. Default: unbound (`FirstPerson`: `"KeyD"`).
    pub strafe_right: Option<String>,
    /// Default: `"Space"`.
    pub jump: Option<String>,
    /// Default: `"ShiftLeft"`.
    pub run: Option<String>,
    /// How `run` behaves. Default: `Toggle` (`FirstPerson`: `Hold`).
    pub run_mode: RunMode,
    /// Default: `"KeyF"`.
    pub interact: Option<String>,
    /// Mouse button that enables strafe-mode (A/D strafe instead of rotate).
    /// `"Left"`, `"Right"`, or `None` to disable mouse-strafe entirely.
    /// Default: `"Left"` (`FirstPerson`: `None`).
    pub strafe_mouse_button: Option<String>,
    /// Key to cycle to the next nearest `targetable: true` entity (default: `"Tab"`).
    /// Hold Shift while pressing to cycle in reverse (nearest-last).
    pub target_next: Option<String>,
    /// The 0-based index of the controller this player reads, resolved from the seat's `gamepad:` (1-based in RON; absent
    /// means the seat's own number, `None` means keyboard only). **Additive**: the keyboard bindings stay fully active. Read only
    /// **once**, as a one-time seed the moment a matching gamepad first becomes available, then locked to that exact controller
    /// (`BoundGamepad`, `capabilities/player.rs`; `gamepad_bind_system`, `runtime/input.rs`). `None` keeps the player keyboard-only
    /// for good. See "How a controller gets assigned to a player" in `docs/20_data_formats.md`.
    pub gamepad_index: Option<usize>,
    /// Gamepad button for jump. Default `"South"` (Xbox A / PlayStation Cross) matches the
    /// hardcoded behavior every scene had before this field existed.
    pub gamepad_jump: String,
    /// Gamepad button for run. Default `"East"` (Xbox B / PlayStation Circle) matches the
    /// hardcoded behavior every scene had before this field existed.
    pub gamepad_run: String,
    /// Gamepad button for interact. Default `"West"` — the genre-conventional "use/interact/
    /// action" face button (Xbox X / PlayStation Square), not merely "whatever doesn't collide
    /// with South/East".
    pub gamepad_interact: String,
    /// Gamepad button to cycle Tab-targeting. Default `"North"` — the genre-conventional
    /// "cycle/secondary" face button (Xbox Y / PlayStation Triangle).
    pub gamepad_target_next: String,
    /// Analog stick input below this magnitude is ignored, to avoid stick drift producing tiny
    /// unintended movement/turn/camera-pitch. Default `0.15` matches the hardcoded constant every
    /// scene had before this field existed.
    pub gamepad_deadzone: f32,
    /// Keyboard-held camera yaw/pitch turning, independent of every other player's camera —
    /// needed because split-screen scenes disable mouse-orbit per camera (`orbit_button: "None"`,
    /// since one shared mouse can't drive 2+ independently-active Orbit-mode cameras). `None`
    /// (default) leaves that axis unbound; all four are optional and independent of each other.
    /// See `docs/20_data_formats.md`'s `InputMap` table for the "valid key name strings" this
    /// accepts (parsed the same way as `forward`/`jump`/etc., via `InputMap::parse_key`).
    pub look_left: Option<String>,
    pub look_right: Option<String>,
    pub look_up: Option<String>,
    pub look_down: Option<String>,
    /// Where each layered binding (`forward` ... `target_next`, `strafe_mouse_button`, `run_mode`)
    /// came from, keyed by RON field name. For `ironhold inspect`/`query`; never read at runtime.
    pub sources: std::collections::BTreeMap<&'static str, BindingSource>,
}

/// Deserializes a field **only when it is present** in the RON, wrapping the parsed value in
/// `Some`. Together with `#[serde(default)]` on `Option<Option<..>>` fields this separates the
/// three states a layered binding needs: omitted (`None`), written as `None` (`Some(None)`, an
/// explicit unbind), and written as a key (`Some(Some(..))`). A plain `Option<String>` cannot:
/// under `implicit_some` an omitted field and a written `None` both come out as `None`.
fn written<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}

/// A controller number as written in RON: **1-based** (`gamepad: 1` is the first controller). `0` is a parse error, so a 0 never reaches the
/// runtime and nothing downstream needs a `checked_sub`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "u32")]
pub struct GamepadNumber(std::num::NonZeroU8);

impl GamepadNumber {
    /// The 1-based number as written.
    pub fn get(self) -> u8 {
        self.0.get()
    }
    /// The 0-based index of the controller (the runtime seed): `gamepad: 1` is `0`.
    pub fn index(self) -> usize {
        self.0.get() as usize - 1
    }
    /// From a 0-based index (a seat's own number as the default). `None` when it does not fit.
    pub fn from_index(index: usize) -> Option<Self> {
        u8::try_from(index + 1).ok().and_then(std::num::NonZeroU8::new).map(Self)
    }
}

impl TryFrom<u32> for GamepadNumber {
    type Error = String;
    fn try_from(n: u32) -> Result<Self, String> {
        u8::try_from(n)
            .ok()
            .and_then(std::num::NonZeroU8::new)
            .map(Self)
            .ok_or_else(|| "controllers count from 1: write gamepad: 1 for the first controller, or None for keyboard only".to_string())
    }
}

impl std::fmt::Display for GamepadNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// One entry of the project's `seat_inputs:` list: the keys and the controller of **one seat**. A player takes them from the entry of the seat it sits in
/// (`InputMap::resolve`), whichever prefab it is. Layered key fields are three-state (see `written`): left out = the scheme's or the engine's key, written
/// `None` = unbound, written key = that key. `gamepad:` is 1-based, left out = the seat's own number, `None` = keyboard only.
///
/// Not here on purpose: `controls` (a trait of the character: `components.controls` on the prefab), `target_range` (`components.target_range` on the
/// prefab) and `gamepad_index` (this entry's `gamepad:`). Each gets its own removed-field hint.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SeatInputsDef {
    pub seat: crate::schema::seat::SeatRef,
    #[serde(default, deserialize_with = "written")]
    pub forward: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub backward: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub left: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub right: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub strafe_left: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub strafe_right: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub jump: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub run: Option<Option<String>>,
    #[serde(default)]
    pub run_mode: Option<RunMode>,
    #[serde(default, deserialize_with = "written")]
    pub interact: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub strafe_mouse_button: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub target_next: Option<Option<String>>,
    /// 1-based controller number. Left out (`None` here): the seat's own number. `Some(None)`: written `None`, keyboard only.
    #[serde(default, deserialize_with = "written")]
    pub gamepad: Option<Option<GamepadNumber>>,
    #[serde(default = "default_gamepad_jump")]
    pub gamepad_jump: String,
    #[serde(default = "default_gamepad_run")]
    pub gamepad_run: String,
    #[serde(default = "default_gamepad_interact")]
    pub gamepad_interact: String,
    #[serde(default = "default_gamepad_target_next")]
    pub gamepad_target_next: String,
    #[serde(default = "default_gamepad_deadzone")]
    pub gamepad_deadzone: f32,
    #[serde(default)]
    pub look_left: Option<String>,
    #[serde(default)]
    pub look_right: Option<String>,
    #[serde(default)]
    pub look_up: Option<String>,
    #[serde(default)]
    pub look_down: Option<String>,
}

impl SeatInputsDef {
    /// An entry that writes nothing for `seat`: every key is the scheme's or the engine's default. (Hand-written: a derived `Default` would give the
    /// gamepad button fields empty strings.)
    pub fn defaults_for(seat: crate::schema::seat::SeatRef) -> Self {
        Self {
            seat,
            forward: None,
            backward: None,
            left: None,
            right: None,
            strafe_left: None,
            strafe_right: None,
            jump: None,
            run: None,
            run_mode: None,
            interact: None,
            strafe_mouse_button: None,
            target_next: None,
            gamepad: None,
            gamepad_jump: default_gamepad_jump(),
            gamepad_run: default_gamepad_run(),
            gamepad_interact: default_gamepad_interact(),
            gamepad_target_next: default_gamepad_target_next(),
            gamepad_deadzone: default_gamepad_deadzone(),
            look_left: None,
            look_right: None,
            look_up: None,
            look_down: None,
        }
    }
}

/// The `seat_inputs:` list: a second entry for one seat is a parse error (`seat p2 has two entries in seat_inputs; keep one entry per seat`), so no
/// invisible "which entry wins" state reaches the runtime.
pub fn deserialize_seat_inputs<'de, D>(d: D) -> Result<Vec<SeatInputsDef>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let list = Vec::<SeatInputsDef>::deserialize(d)?;
    for (i, entry) in list.iter().enumerate() {
        if list[..i].iter().any(|e| e.seat == entry.seat) {
            return Err(serde::de::Error::custom(format!("seat {} has two entries in seat_inputs; keep one entry per seat", entry.seat)));
        }
    }
    Ok(list)
}

impl Default for InputMap {
    /// The engine keys, third-person scheme, **no controller**. A runtime player is built by [`InputMap::resolve`] instead (which seeds a controller).
    fn default() -> Self {
        let mut map = InputMap::resolve(None, ControlScheme::ThirdPerson, 0);
        map.gamepad_index = None;
        map
    }
}

/// One layered key: written by the seat > the scheme's key > the engine default, recording which one won.
fn layer(
    sources: &mut std::collections::BTreeMap<&'static str, BindingSource>,
    controls: ControlScheme,
    field: &'static str,
    authored: &Option<Option<String>>,
    scheme: Option<Option<String>>,
    engine: Option<String>,
) -> Option<String> {
    match authored {
        Some(v) => {
            sources.insert(field, BindingSource::Authored);
            v.clone()
        }
        None => match scheme {
            Some(v) => {
                sources.insert(field, BindingSource::Scheme(controls));
                v
            }
            None => {
                sources.insert(field, BindingSource::Default);
                engine
            }
        },
    }
}

impl InputMap {
    /// The one place a player's inputs are decided: the seat's entry (`None`: the seat has no entry, so every key is a default), then the prefab's
    /// `controls` scheme, then the engine default. `seat_index` is the 0-based seat (`p1` is `0`); it only matters for the controller seed: a seat that
    /// does not write `gamepad:` reads the controller with its own number.
    ///
    /// **Role remap** (S1b-1b Decisions 4 and 6): a seat's `left`/`right` are its *sideways* keys. A `ThirdPerson` prefab turns with them. A `FirstPerson`
    /// prefab strafes with them: `strafe_left` = the written `strafe_left`, else the seat's written `left`, else `KeyA` (the same on the right). Under
    /// `FirstPerson` a *turn* key exists on one side only when the seat writes **both** `left` and `strafe_left` (resp. `right` and `strafe_right`): then
    /// `left` turns and `strafe_left` strafes. In every other case `left`/`right` are unbound as turn keys (a first-person character is turned by the
    /// mouse and the right stick), so a seat that writes only `strafe_left` gets no turn key, not a default A.
    pub fn resolve(seat: Option<&SeatInputsDef>, controls: ControlScheme, seat_index: u32) -> InputMap {
        let default_entry;
        let d = match seat {
            Some(d) => d,
            None => {
                default_entry = SeatInputsDef::defaults_for(
                    crate::schema::seat::SeatRef::from_index(seat_index).unwrap_or_else(|| crate::schema::seat::SeatRef::from_index(0).expect("p1 exists")),
                );
                &default_entry
            }
        };
        let first_person = controls == ControlScheme::FirstPerson;
        let mut sources: std::collections::BTreeMap<&'static str, BindingSource> = std::collections::BTreeMap::new();
        let keep_turn_left = d.strafe_left.is_some() && d.left.is_some();
        let keep_turn_right = d.strafe_right.is_some() && d.right.is_some();
        let forward = layer(&mut sources, controls, "forward", &d.forward, None, default_forward_key());
        let backward = layer(&mut sources, controls, "backward", &d.backward, None, default_backward_key());
        // FirstPerson: the seat's sideways key becomes the strafe key; the turn key survives only if the seat also wrote a strafe key.
        let left = if first_person && !keep_turn_left {
            sources.insert("left", BindingSource::Scheme(controls));
            None
        } else {
            layer(&mut sources, controls, "left", &d.left, None, default_left_key())
        };
        let right = if first_person && !keep_turn_right {
            sources.insert("right", BindingSource::Scheme(controls));
            None
        } else {
            layer(&mut sources, controls, "right", &d.right, None, default_right_key())
        };
        let strafe_left = if first_person && d.strafe_left.is_none() {
            let from_left = d.left.clone().unwrap_or_else(default_left_key);
            sources.insert("strafe_left", if d.left.is_some() { BindingSource::Authored } else { BindingSource::Scheme(controls) });
            from_left
        } else {
            layer(&mut sources, controls, "strafe_left", &d.strafe_left, None, None)
        };
        let strafe_right = if first_person && d.strafe_right.is_none() {
            let from_right = d.right.clone().unwrap_or_else(default_right_key);
            sources.insert("strafe_right", if d.right.is_some() { BindingSource::Authored } else { BindingSource::Scheme(controls) });
            from_right
        } else {
            layer(&mut sources, controls, "strafe_right", &d.strafe_right, None, None)
        };
        let jump = layer(&mut sources, controls, "jump", &d.jump, None, default_jump_key());
        let run = layer(&mut sources, controls, "run", &d.run, None, default_run_key());
        let interact = layer(&mut sources, controls, "interact", &d.interact, None, default_interact_key());
        let strafe_mouse_button = layer(&mut sources, controls, "strafe_mouse_button", &d.strafe_mouse_button, if first_person { Some(None) } else { None }, default_strafe_mouse_button());
        let target_next = layer(&mut sources, controls, "target_next", &d.target_next, None, default_target_next_key());
        let run_mode = match d.run_mode {
            Some(m) => {
                sources.insert("run_mode", BindingSource::Authored);
                m
            }
            None if first_person => {
                sources.insert("run_mode", BindingSource::Scheme(controls));
                RunMode::Hold
            }
            None => {
                sources.insert("run_mode", BindingSource::Default);
                RunMode::Toggle
            }
        };
        sources.insert("gamepad", if d.gamepad.is_some() { BindingSource::Authored } else { BindingSource::Default });
        let gamepad_index = match d.gamepad {
            Some(Some(n)) => Some(n.index()),
            Some(None) => None,
            None => Some(seat_index as usize),
        };
        InputMap {
            controls,
            forward,
            backward,
            left,
            right,
            strafe_left,
            strafe_right,
            jump,
            run,
            run_mode,
            interact,
            strafe_mouse_button,
            target_next,
            gamepad_index,
            gamepad_jump: d.gamepad_jump.clone(),
            gamepad_run: d.gamepad_run.clone(),
            gamepad_interact: d.gamepad_interact.clone(),
            gamepad_target_next: d.gamepad_target_next.clone(),
            gamepad_deadzone: d.gamepad_deadzone,
            look_left: d.look_left.clone(),
            look_right: d.look_right.clone(),
            look_up: d.look_up.clone(),
            look_down: d.look_down.clone(),
            sources,
        }
    }
}

fn default_forward_key() -> Option<String> { Some("KeyW".to_string()) }
fn default_backward_key() -> Option<String> { Some("KeyS".to_string()) }
fn default_left_key() -> Option<String> { Some("KeyA".to_string()) }
fn default_right_key() -> Option<String> { Some("KeyD".to_string()) }
fn default_jump_key() -> Option<String> { Some("Space".to_string()) }

fn default_run_key() -> Option<String> {
    Some("ShiftLeft".to_string())
}

fn default_interact_key() -> Option<String> {
    Some("KeyF".to_string())
}

fn default_strafe_mouse_button() -> Option<String> { Some("Left".to_string()) }
fn default_target_next_key() -> Option<String> { Some("Tab".to_string()) }
fn default_gamepad_jump() -> String { "South".to_string() }
fn default_gamepad_run() -> String { "East".to_string() }
fn default_gamepad_interact() -> String { "West".to_string() }
fn default_gamepad_target_next() -> String { "North".to_string() }
fn default_gamepad_deadzone() -> f32 { 0.15 }

impl InputMap {
    pub fn parse_mouse_button(s: &str) -> Option<MouseButton> {
        match s {
            "Left"   => Some(MouseButton::Left),
            "Right"  => Some(MouseButton::Right),
            "Middle" => Some(MouseButton::Middle),
            _        => None,
        }
    }

    pub fn key(&self, name: &str) -> Option<KeyCode> {
        let s = match name {
            "forward" => &self.forward,
            "backward" => &self.backward,
            "left" => &self.left,
            "right" => &self.right,
            "strafe_left" => &self.strafe_left,
            "strafe_right" => &self.strafe_right,
            "jump" => &self.jump,
            "run" => &self.run,
            "interact" => &self.interact,
            _ => return None,
        };
        s.as_deref().and_then(Self::parse_key)
    }

    /// Looks up a gamepad button field by name (`"jump"`, `"run"`, `"interact"`,
    /// `"target_next"`) and parses it, mirroring `key()`'s keyboard lookup.
    pub fn gamepad_button(&self, name: &str) -> Option<GamepadButton> {
        let s = match name {
            "jump" => &self.gamepad_jump,
            "run" => &self.gamepad_run,
            "interact" => &self.gamepad_interact,
            "target_next" => &self.gamepad_target_next,
            _ => return None,
        };
        Self::parse_gamepad_button(s)
    }

    pub fn parse_key(s: &str) -> Option<KeyCode> {
        // Normalize a single lowercase ASCII letter (e.g. "q" -> "Q") so the single-character
        // letter form is case-insensitive; multi-character key names (e.g. "Escape", "KeyQ")
        // stay case-sensitive as authored.
        let normalized;
        let s = if s.len() == 1 && s.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
            normalized = s.to_ascii_uppercase();
            normalized.as_str()
        } else {
            s
        };
        match s {
            // Letters
            "KeyA" | "A" => Some(KeyCode::KeyA),
            "KeyB" | "B" => Some(KeyCode::KeyB),
            "KeyC" | "C" => Some(KeyCode::KeyC),
            "KeyD" | "D" => Some(KeyCode::KeyD),
            "KeyE" | "E" => Some(KeyCode::KeyE),
            "KeyF" | "F" => Some(KeyCode::KeyF),
            "KeyG" | "G" => Some(KeyCode::KeyG),
            "KeyH" | "H" => Some(KeyCode::KeyH),
            "KeyI" | "I" => Some(KeyCode::KeyI),
            "KeyJ" | "J" => Some(KeyCode::KeyJ),
            "KeyK" | "K" => Some(KeyCode::KeyK),
            "KeyL" | "L" => Some(KeyCode::KeyL),
            "KeyM" | "M" => Some(KeyCode::KeyM),
            "KeyN" | "N" => Some(KeyCode::KeyN),
            "KeyO" | "O" => Some(KeyCode::KeyO),
            "KeyP" | "P" => Some(KeyCode::KeyP),
            "KeyQ" | "Q" => Some(KeyCode::KeyQ),
            "KeyR" | "R" => Some(KeyCode::KeyR),
            "KeyS" | "S" => Some(KeyCode::KeyS),
            "KeyT" | "T" => Some(KeyCode::KeyT),
            "KeyU" | "U" => Some(KeyCode::KeyU),
            "KeyV" | "V" => Some(KeyCode::KeyV),
            "KeyW" | "W" => Some(KeyCode::KeyW),
            "KeyX" | "X" => Some(KeyCode::KeyX),
            "KeyY" | "Y" => Some(KeyCode::KeyY),
            "KeyZ" | "Z" => Some(KeyCode::KeyZ),
            // Digits
            "Digit0" | "0" => Some(KeyCode::Digit0),
            "Digit1" | "1" => Some(KeyCode::Digit1),
            "Digit2" | "2" => Some(KeyCode::Digit2),
            "Digit3" | "3" => Some(KeyCode::Digit3),
            "Digit4" | "4" => Some(KeyCode::Digit4),
            "Digit5" | "5" => Some(KeyCode::Digit5),
            "Digit6" | "6" => Some(KeyCode::Digit6),
            "Digit7" | "7" => Some(KeyCode::Digit7),
            "Digit8" | "8" => Some(KeyCode::Digit8),
            "Digit9" | "9" => Some(KeyCode::Digit9),
            // Numpad (physical keys, unaffected by NumLock state)
            "Numpad0" => Some(KeyCode::Numpad0),
            "Numpad1" => Some(KeyCode::Numpad1),
            "Numpad2" => Some(KeyCode::Numpad2),
            "Numpad3" => Some(KeyCode::Numpad3),
            "Numpad4" => Some(KeyCode::Numpad4),
            "Numpad5" => Some(KeyCode::Numpad5),
            "Numpad6" => Some(KeyCode::Numpad6),
            "Numpad7" => Some(KeyCode::Numpad7),
            "Numpad8" => Some(KeyCode::Numpad8),
            "Numpad9" => Some(KeyCode::Numpad9),
            // Function keys
            "F1"  => Some(KeyCode::F1),
            "F2"  => Some(KeyCode::F2),
            "F3"  => Some(KeyCode::F3),
            "F4"  => Some(KeyCode::F4),
            "F5"  => Some(KeyCode::F5),
            "F6"  => Some(KeyCode::F6),
            "F7"  => Some(KeyCode::F7),
            "F8"  => Some(KeyCode::F8),
            "F9"  => Some(KeyCode::F9),
            "F10" => Some(KeyCode::F10),
            "F11" => Some(KeyCode::F11),
            "F12" => Some(KeyCode::F12),
            // Modifiers
            "ShiftLeft"   => Some(KeyCode::ShiftLeft),
            "ShiftRight"  => Some(KeyCode::ShiftRight),
            "ControlLeft" => Some(KeyCode::ControlLeft),
            "ControlRight"=> Some(KeyCode::ControlRight),
            "AltLeft"     => Some(KeyCode::AltLeft),
            "AltRight"    => Some(KeyCode::AltRight),
            // Common
            "Space"     => Some(KeyCode::Space),
            "Escape"    => Some(KeyCode::Escape),
            "Enter"     => Some(KeyCode::Enter),
            "Tab"       => Some(KeyCode::Tab),
            "Backspace" => Some(KeyCode::Backspace),
            "Delete"    => Some(KeyCode::Delete),
            // Arrow keys
            "ArrowUp"    => Some(KeyCode::ArrowUp),
            "ArrowDown"  => Some(KeyCode::ArrowDown),
            "ArrowLeft"  => Some(KeyCode::ArrowLeft),
            "ArrowRight" => Some(KeyCode::ArrowRight),
            // Punctuation — added for the Arrows control scheme's camera-look bindings
            // (Comma/Period sit physically beside the arrow cluster on a standard layout); the
            // rest of the row is added alongside for a complete, non-arbitrary set.
            "Comma"        => Some(KeyCode::Comma),
            "Period"       => Some(KeyCode::Period),
            "Semicolon"    => Some(KeyCode::Semicolon),
            "Quote"        => Some(KeyCode::Quote),
            "Slash"        => Some(KeyCode::Slash),
            "BracketLeft"  => Some(KeyCode::BracketLeft),
            "BracketRight" => Some(KeyCode::BracketRight),
            "Minus"        => Some(KeyCode::Minus),
            "Equal"        => Some(KeyCode::Equal),
            _ => None,
        }
    }

    /// Parses a gamepad button name (e.g. `"South"`, `"West"`, `"DPadUp"`) into a Bevy
    /// `GamepadButton`. An unrecognized name returns `None` — callers `warn!` and no-op at load
    /// time, mirroring `parse_key`'s existing key-name validation seam.
    pub fn parse_gamepad_button(s: &str) -> Option<GamepadButton> {
        match s {
            "South" => Some(GamepadButton::South),
            "East" => Some(GamepadButton::East),
            "North" => Some(GamepadButton::North),
            "West" => Some(GamepadButton::West),
            "LeftTrigger" => Some(GamepadButton::LeftTrigger),
            "LeftTrigger2" => Some(GamepadButton::LeftTrigger2),
            "RightTrigger" => Some(GamepadButton::RightTrigger),
            "RightTrigger2" => Some(GamepadButton::RightTrigger2),
            "Select" => Some(GamepadButton::Select),
            "Start" => Some(GamepadButton::Start),
            "LeftThumb" => Some(GamepadButton::LeftThumb),
            "RightThumb" => Some(GamepadButton::RightThumb),
            "DPadUp" => Some(GamepadButton::DPadUp),
            "DPadDown" => Some(GamepadButton::DPadDown),
            "DPadLeft" => Some(GamepadButton::DPadLeft),
            "DPadRight" => Some(GamepadButton::DPadRight),
            _ => None,
        }
    }
}

// -----------------------
// Animation policy schema
// -----------------------

#[derive(Deserialize, Asset, TypePath, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct AnimationPolicy {
    /// Base locomotion clips used when no override is active.
    pub base: BaseAnimations,

    /// Optional semantic aliases (e.g. "dance" -> "Dance_Loop").
    #[serde(default)]
    pub clips: HashMap<String, String>, // det: order-independent

    /// Data-defined overrides / abilities.
    #[serde(default)]
    pub overrides: Vec<AnimationOverrideDef>,

    /// Default transition duration (milliseconds) when switching animations.
    /// If omitted, transitions are instant.
    #[serde(default)]
    pub default_transition_ms: Option<u64>,

    /// Extra GLB catalog keys whose `named_animations` are merged into this character's
    /// animation graph alongside the model GLB's own clips.
    /// All listed GLBs must share the same bone names as the model GLB.
    /// Last entry wins on duplicate clip names.
    #[serde(default)]
    pub animation_sources: Vec<String>,

    /// An override `id` (from `overrides`) to apply synchronously the moment this policy
    /// attaches — before any `PlayAnimationOn` request has had a chance to arrive, and before
    /// the resolver's own `base.idle` fallback would otherwise apply. Use this to spawn an
    /// entity already in a specific pose (e.g. a lootable corpse's frozen death pose) with no
    /// visible flash of the wrong animation first. Without this, an entity whose `base.idle`
    /// deliberately points at a non-idle clip (as a corpse's does — see `corpse_policy_zombie.
    /// ron`) can briefly play that clip unseeked and looping if its own posing request arrives
    /// via a slower path (e.g. a behavior file's entry_actions, which round-trips through the
    /// full action pipeline) than this policy's own load does — found via a real playtest, not
    /// by inspection: the corpse visibly fell, snapped back to standing as the untended loop
    /// wrapped, then fell again once the real request finally won.
    #[serde(default)]
    pub initial_override: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct BaseAnimations {
    pub idle: String,
    pub walk: String,
    pub run: String,
    pub jump_loop: String,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct AnimationOverrideDef {
    /// Semantic ID used by PlayAnimation("<id>")
    pub id: String,

    /// The actual glTF animation clip name (e.g. "Sitting_Idle_Loop")
    pub clip: String,

    /// Higher priority overrides lower priority.
    #[serde(default = "default_priority")]
    pub priority: i32,

    /// If true, any movement cancels this override.
    #[serde(default)]
    pub cancel_on_move: bool,

    /// Optional stop command that cancels this override
    /// (e.g. PlayAnimation("stand") cancels "sit").
    #[serde(default)]
    pub stop_action: Option<String>,

    /// Whether this should loop.
    #[serde(default = "default_looping")]
    pub looping: bool,

    /// Optional duration (seconds) for one-shot overrides.
    /// If set, the override will auto-expire after this duration.
    #[serde(default)]
    pub duration: Option<f32>,

    /// Per-override transition duration (ms). If set, overrides the global default.
    #[serde(default)]
    pub transition_ms: Option<u64>,

    /// Fraction (0.0-1.0) of the clip's duration to seek to, and whether to freeze there —
    /// consulted ONLY when this override is applied via `AnimationPolicy.initial_override`, not
    /// by an ordinary `PlayAnimationOn(clip: "<this id>")` call (which has its own, independent
    /// `start_at_fraction`/`freeze` fields and ignores these). Kept separate rather than acting
    /// as a default for every trigger of this override, to avoid an unresolvable ambiguity: a
    /// runtime request's `freeze: false` has no way to mean "explicitly false" vs "unset, inherit
    /// the override's own default" once both are plain `bool`s.
    #[serde(default)]
    pub start_at_fraction: Option<f32>,
    #[serde(default)]
    pub freeze: bool,
}

fn default_priority() -> i32 {
    0
}

fn default_looping() -> bool {
    true
}

#[cfg(test)]
mod seat_inputs_tests {
    use super::*;
    use crate::schema::ProjectConfig;

    fn config(seat_inputs: &str) -> Result<ProjectConfig, ron::error::SpannedError> {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(&format!("(schema_version: 1, initial_scene: \"s\", seat_inputs: [{seat_inputs}])"))
    }

    fn entry(text: &str) -> SeatInputsDef {
        config(text).expect("seat_inputs parses").seat_inputs.remove(0)
    }

    #[test]
    fn gamepad_is_three_state_and_one_based() {
        assert_eq!(entry(r#"(seat: "p1")"#).gamepad, None, "left out: the seat's own number");
        assert_eq!(entry(r#"(seat: "p1", gamepad: None)"#).gamepad, Some(None), "written None: keyboard only");
        assert_eq!(entry(r#"(seat: "p1", gamepad: 2)"#).gamepad.flatten().map(|n| n.get()), Some(2));
        let err = config(r#"(seat: "p1", gamepad: 0)"#).unwrap_err().to_string();
        assert!(err.contains("controllers count from 1: write gamepad: 1 for the first controller, or None for keyboard only"), "{err}");
    }

    #[test]
    fn two_entries_for_one_seat_are_a_parse_error() {
        let err = config(r#"(seat: "p2"), (seat: "p2", jump: "Enter")"#).unwrap_err().to_string();
        assert!(err.contains("seat p2 has two entries in seat_inputs; keep one entry per seat"), "{err}");
        assert!(config(r#"(seat: "p1"), (seat: "p2")"#).is_ok());
    }

    #[test]
    fn a_seat_reads_its_own_entry_and_the_controller_defaults_to_the_seat_number() {
        let p2 = entry(r#"(seat: "p2", forward: "ArrowUp", run: "ShiftRight")"#);
        let on_p2 = InputMap::resolve(Some(&p2), ControlScheme::ThirdPerson, 1);
        assert_eq!(on_p2.forward.as_deref(), Some("ArrowUp"));
        assert_eq!(on_p2.run.as_deref(), Some("ShiftRight"));
        assert_eq!(on_p2.jump.as_deref(), Some("Space"), "a key left out is the engine default");
        assert_eq!(on_p2.gamepad_index, Some(1), "no gamepad: written, seat p2 reads controller 2 (index 1)");
        let none = InputMap::resolve(None, ControlScheme::ThirdPerson, 0);
        assert_eq!(none.forward.as_deref(), Some("KeyW"));
        assert_eq!(none.gamepad_index, Some(0), "a seat with no entry still seeds its own controller");
        let keyboard = entry(r#"(seat: "p1", gamepad: None)"#);
        assert_eq!(InputMap::resolve(Some(&keyboard), ControlScheme::ThirdPerson, 0).gamepad_index, None);
        let second = entry(r#"(seat: "p1", gamepad: 2)"#);
        assert_eq!(InputMap::resolve(Some(&second), ControlScheme::ThirdPerson, 0).gamepad_index, Some(1));
        assert_eq!(InputMap::default().gamepad_index, None, "InputMap::default() is the engine keys with no controller");
    }

    /// One seat entry gives the right sideways keys for both schemes (Decision 4: the scheme remaps roles, not keys).
    #[test]
    fn the_scheme_remaps_the_sideways_roles_not_the_keys() {
        let e = entry(r#"(seat: "p2", left: "ArrowLeft", right: "ArrowRight")"#);
        let third = InputMap::resolve(Some(&e), ControlScheme::ThirdPerson, 1);
        assert_eq!((third.left.as_deref(), third.right.as_deref()), (Some("ArrowLeft"), Some("ArrowRight")), "third person turns with them");
        assert_eq!((third.strafe_left.as_deref(), third.strafe_right.as_deref()), (None, None));
        let first = InputMap::resolve(Some(&e), ControlScheme::FirstPerson, 1);
        assert_eq!((first.strafe_left.as_deref(), first.strafe_right.as_deref()), (Some("ArrowLeft"), Some("ArrowRight")), "first person strafes with them");
        assert_eq!((first.left.as_deref(), first.right.as_deref()), (None, None), "and has no turn keys");
        assert_eq!(first.run_mode, RunMode::Hold);
        assert_eq!(first.strafe_mouse_button, None);
        // No entry: the scheme's own defaults (what first_person_starter does today).
        let plain = InputMap::resolve(None, ControlScheme::FirstPerson, 0);
        assert_eq!((plain.strafe_left.as_deref(), plain.strafe_right.as_deref(), plain.left.as_deref()), (Some("KeyA"), Some("KeyD"), None));
    }

    /// Decision 6: under `FirstPerson` a turn key exists on a side only when the seat writes BOTH `left` and `strafe_left` (resp. the right side).
    /// Mutation check: go back to "a written strafe key keeps the default KeyA as turn key" and the first case fails.
    #[test]
    fn first_person_turn_keys_need_both_the_turn_and_the_strafe_key_written() {
        let resolve = |text: &str| InputMap::resolve(Some(&entry(text)), ControlScheme::FirstPerson, 0);
        // Strafe written, left not written: no turn key (and not a default A either).
        let only_strafe = resolve(r#"(seat: "p1", strafe_left: "KeyQ", strafe_right: "KeyE")"#);
        assert_eq!((only_strafe.left.as_deref(), only_strafe.right.as_deref()), (None, None), "no turn keys");
        assert_eq!((only_strafe.strafe_left.as_deref(), only_strafe.strafe_right.as_deref()), (Some("KeyQ"), Some("KeyE")));
        // Both written: `left` turns, `strafe_left` strafes.
        let both = resolve(r#"(seat: "p1", left: "ArrowLeft", strafe_left: "KeyQ", right: "ArrowRight", strafe_right: "KeyE")"#);
        assert_eq!((both.left.as_deref(), both.right.as_deref()), (Some("ArrowLeft"), Some("ArrowRight")), "turn keys");
        assert_eq!((both.strafe_left.as_deref(), both.strafe_right.as_deref()), (Some("KeyQ"), Some("KeyE")), "strafe keys");
        // Only `left` written: it strafes, and there is no turn key.
        let only_left = resolve(r#"(seat: "p1", left: "ArrowLeft")"#);
        assert_eq!((only_left.strafe_left.as_deref(), only_left.left.as_deref()), (Some("ArrowLeft"), None));
        assert_eq!((only_left.strafe_right.as_deref(), only_left.right.as_deref()), (Some("KeyD"), None), "the other side keeps the scheme default");
        // One side only: the left pair is complete, the right pair is not.
        let mixed = resolve(r#"(seat: "p1", left: "ArrowLeft", strafe_left: "KeyQ", strafe_right: "KeyE")"#);
        assert_eq!((mixed.left.as_deref(), mixed.right.as_deref()), (Some("ArrowLeft"), None));
        // ThirdPerson is unchanged: left/right turn.
        let third = InputMap::resolve(Some(&entry(r#"(seat: "p1", left: "ArrowLeft")"#)), ControlScheme::ThirdPerson, 0);
        assert_eq!((third.left.as_deref(), third.strafe_left.as_deref()), (Some("ArrowLeft"), None));
    }
}

#[cfg(test)]
mod camera_config_tests {
    use super::*;

    fn parse(text: &str) -> Result<CameraConfig, ron::error::SpannedError> {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(text)
    }

    #[test]
    fn an_empty_camera_block_is_the_engine_default() {
        let c = parse("()").expect("empty camera parses");
        let d = CameraConfig::default();
        assert_eq!((c.offset, c.look_at_offset, c.zoom_speed, c.orbit_speed), (d.offset, d.look_at_offset, d.zoom_speed, d.orbit_speed));
        assert_eq!((c.min_radius, c.max_radius), (2.0, 20.0));
        assert_eq!(c.orbit_button, "Either");
        assert_eq!(c.character_rotate_button.as_deref(), Some("Right"));
        assert_eq!(c.recenter, RecenterDef::default());
        assert_eq!(c.recenter.when, RecenterWhen::Never, "recenter is off unless authored");
    }

    #[test]
    fn a_partial_camera_block_with_recenter_parses() {
        let c = parse("(recenter: (when: Moving, delay_secs: 1.5, speed_deg: 180.0))").expect("partial camera parses");
        assert_eq!(c.recenter, RecenterDef { when: RecenterWhen::Moving, delay_secs: 1.5, speed_deg: 180.0 });
        assert_eq!(c.max_radius, 20.0, "untouched fields keep their defaults");
        let c = parse("(max_radius: 30.0, recenter: (when: Always))").expect("partial recenter parses");
        assert_eq!((c.max_radius, c.min_radius), (30.0, 2.0));
        assert_eq!((c.recenter.when, c.recenter.delay_secs, c.recenter.speed_deg), (RecenterWhen::Always, 1.5, 180.0));
    }

    #[test]
    fn the_orbit_camera_mode_takes_a_recenter_block() {
        let m: crate::schema::camera::CameraModeDef = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str("Orbit((recenter: (when: Moving)))")
            .expect("Orbit with recenter parses");
        match m {
            crate::schema::camera::CameraModeDef::Orbit(c) => assert_eq!(c.recenter.when, RecenterWhen::Moving),
            other => panic!("expected Orbit, got {other:?}"),
        }
    }

    #[test]
    fn recenter_problems_lists_each_range_error() {
        assert!(RecenterDef::default().problems().is_empty());
        let both = RecenterDef { when: RecenterWhen::Moving, delay_secs: -1.0, speed_deg: 0.0 }.problems();
        assert_eq!(both.len(), 2);
        assert!(both[0].contains("delay_secs") && both[1].contains("speed_deg"));
        assert_eq!(RecenterDef { when: RecenterWhen::Never, delay_secs: f32::NAN, speed_deg: f32::INFINITY }.problems().len(), 2, "non-finite values are problems too");
    }

    #[test]
    fn unknown_fields_are_still_rejected() {
        assert!(parse("(bogus: 1.0)").is_err(), "deny_unknown_fields stays on CameraConfig");
        assert!(parse("(recenter: (when: Moving, bogus: 1.0))").is_err(), "and on RecenterDef");
        assert!(parse("(split: Vertical)").is_err(), "the removed split field still errors");
    }
}
