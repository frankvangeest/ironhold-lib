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
    /// Speed of the `camera_*` keys (`InputMap.camera_left`/`camera_right`/`camera_up`/`camera_down`)
    /// and the right stick, in radians/sec. Deliberately NOT the same field as `orbit_speed`,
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
/// The scheme no longer changes any key: A/D strafe and Q/E turn in both. It only picks the `run_mode` default
/// (`ThirdPerson`: `Toggle`, `FirstPerson`: `Hold`) and tells the input system who owns the right stick (a first-person
/// camera does). See `planning/features/done/third_person_camera_controls.md` (Phase C).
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

/// Declares a role enum together with its `COUNT` and `ALL` from ONE variant list, so the list and the enum cannot drift apart (a variant
/// cannot be forgotten in `ALL`). The exhaustive `field()` matches below still force every variant to be handled where it is read.
macro_rules! role_enum {
    ($(#[$em:meta])* $vis:vis enum $name:ident { $( $(#[$vm:meta])* $v:ident ),+ $(,)? }) => {
        $(#[$em])*
        $vis enum $name { $( $(#[$vm])* $v ),+ }

        impl $name {
            /// How many roles there are.
            pub const COUNT: usize = [$(Self::$v),+].len();
            /// Every role, in `InputMap` field order.
            pub const ALL: [$name; Self::COUNT] = [$(Self::$v),+];
        }
    };
}

role_enum! {
    /// One keyboard role of an [`InputMap`]: what [`InputMap::key`] looks up. A typed enum (not a field-name string) so a
    /// role without a field is a compile error and a typo cannot silently read as "unbound".
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum KeyRole {
        Forward,
        Backward,
        StrafeLeft,
        StrafeRight,
        TurnLeft,
        TurnRight,
        Jump,
        Run,
        Interact,
        /// Cycles targets. Note `tab_targeting_system` (targeting.rs) reads `InputMap.target_next` directly with a `Tab` fallback for an
        /// unrecognised name (and writing `None` turns keyboard cycling off), not through `InputMap::key`.
        TargetNext,
        CameraLeft,
        CameraRight,
        CameraUp,
        CameraDown,
        /// Resets an Orbit camera behind the character (`yaw_offset` 0, pitch back to `initial_pitch`). Unbound by default.
        CameraReset,
    }
}

impl KeyRole {
    /// Whether this is one of the `camera_*` keys (plain `Option<String>` in `SeatInputsDef`, not three-state).
    pub fn is_camera(self) -> bool {
        matches!(self, KeyRole::CameraLeft | KeyRole::CameraRight | KeyRole::CameraUp | KeyRole::CameraDown | KeyRole::CameraReset)
    }

    /// The RON field name of the role (`seat_inputs:` entry, `query bindings`).
    pub fn field(self) -> &'static str {
        match self {
            KeyRole::Forward => "forward",
            KeyRole::Backward => "backward",
            KeyRole::StrafeLeft => "strafe_left",
            KeyRole::StrafeRight => "strafe_right",
            KeyRole::TurnLeft => "turn_left",
            KeyRole::TurnRight => "turn_right",
            KeyRole::Jump => "jump",
            KeyRole::Run => "run",
            KeyRole::Interact => "interact",
            KeyRole::TargetNext => "target_next",
            KeyRole::CameraLeft => "camera_left",
            KeyRole::CameraRight => "camera_right",
            KeyRole::CameraUp => "camera_up",
            KeyRole::CameraDown => "camera_down",
            KeyRole::CameraReset => "camera_reset",
        }
    }
}

role_enum! {
    /// One gamepad button role of an [`InputMap`]: what [`InputMap::pad_button`] looks up. A typed enum for the same reason as [`KeyRole`]:
    /// validate, the seat-entry checks and `query bindings` walk `PadRole::ALL`, so a new role cannot be missed.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum PadRole {
        Jump,
        Run,
        Interact,
        TargetNext,
        /// Resets an Orbit camera behind the character. Default `"RightThumb"` (R3); write `None` to free the button.
        CameraReset,
    }
}

impl PadRole {
    /// Whether this role does anything for a player whose authored camera is `camera_mode` (`None`: no `camera_mode`, which is the default
    /// Orbit camera). Only the camera reset depends on the camera: it applies to an Orbit camera only. `validate` uses this so a first-person,
    /// fixed or follow seat is not told to free R3. Blind spot, on purpose: a runtime `SetCameraMode` onto an Orbit camera is not visible here.
    pub fn applies_to(self, camera_mode: Option<&crate::schema::camera::CameraModeDef>) -> bool {
        match self {
            PadRole::CameraReset => matches!(camera_mode, None | Some(crate::schema::camera::CameraModeDef::Orbit(_))),
            PadRole::Jump | PadRole::Run | PadRole::Interact | PadRole::TargetNext => true,
        }
    }

    /// The RON field name of the role (`seat_inputs:` entry, `query bindings`).
    pub fn field(self) -> &'static str {
        match self {
            PadRole::Jump => "gamepad_jump",
            PadRole::Run => "gamepad_run",
            PadRole::Interact => "gamepad_interact",
            PadRole::TargetNext => "gamepad_target_next",
            PadRole::CameraReset => "gamepad_camera_reset",
        }
    }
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
    /// Strafe left, relative to the character's facing. Always strafes, whatever mouse button is held. Default: `"KeyA"`.
    pub strafe_left: Option<String>,
    /// Strafe right, relative to the character's facing. Always strafes. Default: `"KeyD"`.
    pub strafe_right: Option<String>,
    /// **Turn** left (rotate the character). Default: `"KeyQ"`.
    pub turn_left: Option<String>,
    /// **Turn** right (rotate the character). Default: `"KeyE"`.
    pub turn_right: Option<String>,
    /// Default: `"Space"`.
    pub jump: Option<String>,
    /// Default: `"ShiftLeft"`.
    pub run: Option<String>,
    /// How `run` behaves. Default: `Toggle` (`FirstPerson`: `Hold`).
    pub run_mode: RunMode,
    /// Default: `"KeyF"`.
    pub interact: Option<String>,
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
    /// hardcoded behavior every scene had before this field existed. `None` = unbound (all five pad buttons can be unbound).
    pub gamepad_jump: Option<String>,
    /// Gamepad button for run. Default `"East"` (Xbox B / PlayStation Circle) matches the
    /// hardcoded behavior every scene had before this field existed.
    pub gamepad_run: Option<String>,
    /// Gamepad button for interact. Default `"West"` — the genre-conventional "use/interact/
    /// action" face button (Xbox X / PlayStation Square), not merely "whatever doesn't collide
    /// with South/East".
    pub gamepad_interact: Option<String>,
    /// Gamepad button to cycle Tab-targeting. Default `"North"` — the genre-conventional
    /// "cycle/secondary" face button (Xbox Y / PlayStation Triangle).
    pub gamepad_target_next: Option<String>,
    /// Gamepad button that resets an Orbit camera behind the character. Default `"RightThumb"` (R3).
    pub gamepad_camera_reset: Option<String>,
    /// Dead zone of the left stick (movement): a radial zone measured from the stick centre in raw stick units, rescaled above it
    /// (`runtime/stick.rs`). Default `0.15`.
    pub left_stick_deadzone: f32,
    /// Dead zone of the right stick (camera look and character turn), same shape. Default `0.22` (a worn Xbox 360 stick rests up to ~0.15 off centre).
    pub right_stick_deadzone: f32,
    /// Keyboard-held camera yaw/pitch turning, independent of every other player's camera —
    /// needed because split-screen scenes disable mouse-orbit per camera (`orbit_button: "None"`,
    /// since one shared mouse can't drive 2+ independently-active Orbit-mode cameras). `None`
    /// (default) leaves that axis unbound; all four are optional and independent of each other.
    /// See `docs/20_data_formats.md`'s `InputMap` table for the "valid key name strings" this
    /// accepts (parsed the same way as `forward`/`jump`/etc., via `InputMap::parse_key`).
    pub camera_left: Option<String>,
    pub camera_right: Option<String>,
    pub camera_up: Option<String>,
    pub camera_down: Option<String>,
    /// Resets an Orbit camera behind the character (`yaw_offset` 0, pitch back to `initial_pitch`). Unbound by default.
    pub camera_reset: Option<String>,
    /// Where each layered binding (`forward` ... `target_next`, `run_mode`)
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
    pub strafe_left: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub strafe_right: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub turn_left: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub turn_right: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub jump: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub run: Option<Option<String>>,
    #[serde(default)]
    pub run_mode: Option<RunMode>,
    #[serde(default, deserialize_with = "written")]
    pub interact: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub target_next: Option<Option<String>>,
    /// 1-based controller number. Left out (`None` here): the seat's own number. `Some(None)`: written `None`, keyboard only.
    #[serde(default, deserialize_with = "written")]
    pub gamepad: Option<Option<GamepadNumber>>,
    #[serde(default, deserialize_with = "written")]
    pub gamepad_jump: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub gamepad_run: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub gamepad_interact: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub gamepad_target_next: Option<Option<String>>,
    #[serde(default, deserialize_with = "written")]
    pub gamepad_camera_reset: Option<Option<String>>,
    /// `None` = left out (the default zone); written = authored (recorded in `InputMap.sources`).
    #[serde(default)]
    pub left_stick_deadzone: Option<f32>,
    #[serde(default)]
    pub right_stick_deadzone: Option<f32>,
    #[serde(default)]
    pub camera_left: Option<String>,
    #[serde(default)]
    pub camera_right: Option<String>,
    #[serde(default)]
    pub camera_up: Option<String>,
    #[serde(default)]
    pub camera_down: Option<String>,
    #[serde(default)]
    pub camera_reset: Option<String>,
}

impl SeatInputsDef {
    /// The key name this entry writes for `role` (`Some("")` for an empty string); `None` when the field is left out or written `None`.
    /// The one exhaustive match for the entry: the seat-entry checks walk `KeyRole::ALL` through it.
    pub fn written_key(&self, role: KeyRole) -> Option<&str> {
        fn three_state(v: &Option<Option<String>>) -> Option<&str> {
            v.as_ref().and_then(|v| v.as_deref())
        }
        match role {
            KeyRole::Forward => three_state(&self.forward),
            KeyRole::Backward => three_state(&self.backward),
            KeyRole::StrafeLeft => three_state(&self.strafe_left),
            KeyRole::StrafeRight => three_state(&self.strafe_right),
            KeyRole::TurnLeft => three_state(&self.turn_left),
            KeyRole::TurnRight => three_state(&self.turn_right),
            KeyRole::Jump => three_state(&self.jump),
            KeyRole::Run => three_state(&self.run),
            KeyRole::Interact => three_state(&self.interact),
            KeyRole::TargetNext => three_state(&self.target_next),
            KeyRole::CameraLeft => self.camera_left.as_deref(),
            KeyRole::CameraRight => self.camera_right.as_deref(),
            KeyRole::CameraUp => self.camera_up.as_deref(),
            KeyRole::CameraDown => self.camera_down.as_deref(),
            KeyRole::CameraReset => self.camera_reset.as_deref(),
        }
    }

    /// Problems with the two stick dead zones this entry writes, one message each (shared by the runtime seat-entry warnings and `ironhold validate`):
    /// outside `0..1` (the filter clamps a zone at 0.99), or `0.5` and above, which leaves less than half of the stick's travel so the stick barely responds.
    pub fn stick_zone_problems(&self, seat: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (field, zone) in [("left_stick_deadzone", self.left_stick_deadzone), ("right_stick_deadzone", self.right_stick_deadzone)] {
            let Some(zone) = zone else { continue };
            if !(0.0..1.0).contains(&zone) {
                out.push(format!(
                    "seat_inputs: seat {seat}: {field} {zone} should be at least 0 and below 1 (stick values only reach 1; the filter treats anything above {MAX_STICK_DEADZONE} as {MAX_STICK_DEADZONE})"
                ));
            } else if zone >= 0.5 {
                out.push(format!(
                    "seat_inputs: seat {seat}: {field} {zone} is a very large dead zone: it leaves less than half of the stick's travel, so the stick will barely respond (a worn stick usually needs 0.2 to 0.3)"
                ));
            }
        }
        out
    }

    /// The button name this entry writes for `role` (`Some("")` for an empty string); `None` when left out or written `None`.
    pub fn written_pad(&self, role: PadRole) -> Option<&str> {
        let w = match role {
            PadRole::Jump => &self.gamepad_jump,
            PadRole::Run => &self.gamepad_run,
            PadRole::Interact => &self.gamepad_interact,
            PadRole::TargetNext => &self.gamepad_target_next,
            PadRole::CameraReset => &self.gamepad_camera_reset,
        };
        w.as_ref().and_then(|v| v.as_deref())
    }

    /// An entry that writes nothing for `seat`: every key is the scheme's or the engine's default. (Hand-written: a derived `Default` would give the
    /// gamepad button fields empty strings.)
    pub fn defaults_for(seat: crate::schema::seat::SeatRef) -> Self {
        Self {
            seat,
            forward: None,
            backward: None,
            strafe_left: None,
            strafe_right: None,
            turn_left: None,
            turn_right: None,
            jump: None,
            run: None,
            run_mode: None,
            interact: None,
            target_next: None,
            gamepad: None,
            gamepad_jump: None,
            gamepad_run: None,
            gamepad_interact: None,
            gamepad_target_next: None,
            gamepad_camera_reset: None,
            left_stick_deadzone: None,
            right_stick_deadzone: None,
            camera_left: None,
            camera_right: None,
            camera_up: None,
            camera_down: None,
            camera_reset: None,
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
    field: &'static str,
    authored: &Option<Option<String>>,
    engine: Option<String>,
) -> Option<String> {
    match authored {
        Some(v) => {
            sources.insert(field, BindingSource::Authored);
            v.clone()
        }
        None => {
            sources.insert(field, BindingSource::Default);
            engine
        }
    }
}

impl InputMap {
    /// The one place a player's inputs are decided: the seat's entry (`None`: the seat has no entry, so every key is a default), then the prefab's
    /// `controls` scheme, then the engine default. `seat_index` is the 0-based seat (`p1` is `0`); it only matters for the controller seed: a seat that
    /// does not write `gamepad:` reads the controller with its own number.
    ///
    /// The scheme only decides `run_mode` (see `ControlScheme`): A/D strafe and Q/E turn for every seat, whatever the scheme.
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
        let forward = layer(&mut sources, "forward", &d.forward, default_forward_key());
        let backward = layer(&mut sources, "backward", &d.backward, default_backward_key());
        let strafe_left = layer(&mut sources, "strafe_left", &d.strafe_left, default_strafe_left_key());
        let strafe_right = layer(&mut sources, "strafe_right", &d.strafe_right, default_strafe_right_key());
        let turn_left = layer(&mut sources, "turn_left", &d.turn_left, default_turn_left_key());
        let turn_right = layer(&mut sources, "turn_right", &d.turn_right, default_turn_right_key());
        let jump = layer(&mut sources, "jump", &d.jump, default_jump_key());
        let run = layer(&mut sources, "run", &d.run, default_run_key());
        let interact = layer(&mut sources, "interact", &d.interact, default_interact_key());
        let target_next = layer(&mut sources, "target_next", &d.target_next, default_target_next_key());
        let gamepad_jump = layer(&mut sources, "gamepad_jump", &d.gamepad_jump, Some("South".to_string()));
        let gamepad_run = layer(&mut sources, "gamepad_run", &d.gamepad_run, Some("East".to_string()));
        let gamepad_interact = layer(&mut sources, "gamepad_interact", &d.gamepad_interact, Some("West".to_string()));
        let gamepad_target_next = layer(&mut sources, "gamepad_target_next", &d.gamepad_target_next, Some("North".to_string()));
        let gamepad_camera_reset = layer(&mut sources, "gamepad_camera_reset", &d.gamepad_camera_reset, Some("RightThumb".to_string()));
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
        // A source for every key and pad role (`Authored` when the entry writes it, `Default` otherwise), so `query bindings` and the seat
        // checks never see a role without one. The layered ones already recorded theirs; the `camera_*` keys have no layering.
        for role in KeyRole::ALL {
            sources.entry(role.field()).or_insert(if d.written_key(role).is_some() { BindingSource::Authored } else { BindingSource::Default });
        }
        for role in PadRole::ALL {
            sources.entry(role.field()).or_insert(if d.written_pad(role).is_some() { BindingSource::Authored } else { BindingSource::Default });
        }
        sources.insert("left_stick_deadzone", if d.left_stick_deadzone.is_some() { BindingSource::Authored } else { BindingSource::Default });
        sources.insert("right_stick_deadzone", if d.right_stick_deadzone.is_some() { BindingSource::Authored } else { BindingSource::Default });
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
            strafe_left,
            strafe_right,
            turn_left,
            turn_right,
            jump,
            run,
            run_mode,
            interact,
            target_next,
            gamepad_index,
            gamepad_jump,
            gamepad_run,
            gamepad_interact,
            gamepad_target_next,
            gamepad_camera_reset,
            left_stick_deadzone: d.left_stick_deadzone.unwrap_or(DEFAULT_LEFT_STICK_DEADZONE),
            right_stick_deadzone: d.right_stick_deadzone.unwrap_or(DEFAULT_RIGHT_STICK_DEADZONE),
            camera_left: d.camera_left.clone(),
            camera_right: d.camera_right.clone(),
            camera_up: d.camera_up.clone(),
            camera_down: d.camera_down.clone(),
            camera_reset: d.camera_reset.clone(),
            sources,
        }
    }
}

fn default_forward_key() -> Option<String> { Some("KeyW".to_string()) }
fn default_backward_key() -> Option<String> { Some("KeyS".to_string()) }
fn default_strafe_left_key() -> Option<String> { Some("KeyA".to_string()) }
fn default_strafe_right_key() -> Option<String> { Some("KeyD".to_string()) }
fn default_turn_left_key() -> Option<String> { Some("KeyQ".to_string()) }
fn default_turn_right_key() -> Option<String> { Some("KeyE".to_string()) }
fn default_jump_key() -> Option<String> { Some("Space".to_string()) }

fn default_run_key() -> Option<String> {
    Some("ShiftLeft".to_string())
}

fn default_interact_key() -> Option<String> {
    Some("KeyF".to_string())
}

fn default_target_next_key() -> Option<String> { Some("Tab".to_string()) }
/// Default dead zone of the left stick (movement), in raw stick units (`runtime/stick.rs` re-exports it).
pub const DEFAULT_LEFT_STICK_DEADZONE: f32 = 0.15;
/// Default dead zone of the right stick (camera look and character turn), in raw stick units. A worn Xbox 360 stick rests up to about 0.15 off centre.
pub const DEFAULT_RIGHT_STICK_DEADZONE: f32 = 0.22;
/// The filter clamps a zone at this value (`runtime/stick.rs`): anything above reads as 0.99.
pub const MAX_STICK_DEADZONE: f32 = 0.99;

impl InputMap {
    pub fn parse_mouse_button(s: &str) -> Option<MouseButton> {
        match s {
            "Left"   => Some(MouseButton::Left),
            "Right"  => Some(MouseButton::Right),
            "Middle" => Some(MouseButton::Middle),
            _        => None,
        }
    }

    /// The parsed key of one role. An exhaustive match on [`KeyRole`]: a role added without a field here does not compile.
    pub fn key(&self, role: KeyRole) -> Option<KeyCode> {
        self.field(role).as_deref().and_then(Self::parse_key)
    }

    /// The raw (unparsed) binding of one role. The one exhaustive match on [`KeyRole`]: validate, `query bindings` and the seat-entry checks
    /// walk `KeyRole::ALL` through it, so a new role cannot be missed by any of them.
    pub fn field(&self, role: KeyRole) -> &Option<String> {
        match role {
            KeyRole::Forward => &self.forward,
            KeyRole::Backward => &self.backward,
            KeyRole::StrafeLeft => &self.strafe_left,
            KeyRole::StrafeRight => &self.strafe_right,
            KeyRole::TurnLeft => &self.turn_left,
            KeyRole::TurnRight => &self.turn_right,
            KeyRole::Jump => &self.jump,
            KeyRole::Run => &self.run,
            KeyRole::Interact => &self.interact,
            KeyRole::TargetNext => &self.target_next,
            KeyRole::CameraLeft => &self.camera_left,
            KeyRole::CameraRight => &self.camera_right,
            KeyRole::CameraUp => &self.camera_up,
            KeyRole::CameraDown => &self.camera_down,
            KeyRole::CameraReset => &self.camera_reset,
        }
    }

    /// The parsed gamepad button of one role (`None`: unbound, or an unrecognised name).
    pub fn pad_button(&self, role: PadRole) -> Option<GamepadButton> {
        self.pad_field(role).as_deref().and_then(Self::parse_gamepad_button)
    }

    /// The raw (unparsed) pad binding of one role. The one exhaustive match on [`PadRole`]; validate, the seat-entry checks and
    /// `query bindings` walk `PadRole::ALL` through it.
    pub fn pad_field(&self, role: PadRole) -> &Option<String> {
        match role {
            PadRole::Jump => &self.gamepad_jump,
            PadRole::Run => &self.gamepad_run,
            PadRole::Interact => &self.gamepad_interact,
            PadRole::TargetNext => &self.gamepad_target_next,
            PadRole::CameraReset => &self.gamepad_camera_reset,
        }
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
    /// A button name with its physical name for messages: `"RightThumb"` -> `RightThumb (R3)`, `"South"` -> `South (A / Cross)`. The names are the
    /// ones in the docs' button table; an unrecognised name is returned unchanged.
    pub fn gamepad_button_label(name: &str) -> String {
        let physical = match name {
            "South" => "A / Cross",
            "East" => "B / Circle",
            "North" => "Y / Triangle",
            "West" => "X / Square",
            "LeftTrigger" => "LB / L1",
            "LeftTrigger2" => "LT / L2",
            "RightTrigger" => "RB / R1",
            "RightTrigger2" => "RT / R2",
            "Select" => "View / Share",
            "Start" => "Menu / Options",
            "LeftThumb" => "L3",
            "RightThumb" => "R3",
            "DPadUp" => "D-pad up",
            "DPadDown" => "D-pad down",
            "DPadLeft" => "D-pad left",
            "DPadRight" => "D-pad right",
            _ => return name.to_string(),
        };
        format!("{name} ({physical})")
    }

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

    /// The scheme changes no key (Phase C of the camera controls plan): A/D strafe and Q/E turn in both, whatever the entry writes.
    #[test]
    fn the_scheme_changes_no_key_only_the_run_mode() {
        for text in [r#"(seat: "p1")"#, r#"(seat: "p2", turn_left: "ArrowLeft", turn_right: "ArrowRight", strafe_left: None, strafe_right: None)"#] {
            let e = entry(text);
            let third = InputMap::resolve(Some(&e), ControlScheme::ThirdPerson, 0);
            let first = InputMap::resolve(Some(&e), ControlScheme::FirstPerson, 0);
            for role in KeyRole::ALL {
                assert_eq!(third.key(role), first.key(role), "{role:?} must not depend on the scheme ({text})");
            }
            assert_eq!(third.run_mode, RunMode::Toggle);
            assert_eq!(first.run_mode, RunMode::Hold);
        }
    }

    #[test]
    fn strafe_and_turn_have_their_own_defaults_and_layers() {
        let d = InputMap::default();
        assert_eq!((d.strafe_left.as_deref(), d.strafe_right.as_deref()), (Some("KeyA"), Some("KeyD")), "A/D strafe");
        assert_eq!((d.turn_left.as_deref(), d.turn_right.as_deref()), (Some("KeyQ"), Some("KeyE")), "Q/E turn");
        // Written keys win, a written None unbinds, a key left out keeps its own default (the layers are independent).
        let e = InputMap::resolve(Some(&entry(r#"(seat: "p2", turn_left: "ArrowLeft", turn_right: "ArrowRight", strafe_left: None)"#)), ControlScheme::ThirdPerson, 1);
        assert_eq!((e.turn_left.as_deref(), e.turn_right.as_deref()), (Some("ArrowLeft"), Some("ArrowRight")));
        assert_eq!((e.strafe_left.as_deref(), e.strafe_right.as_deref()), (None, Some("KeyD")));
        assert_eq!(e.sources.get("turn_left"), Some(&BindingSource::Authored));
        assert_eq!(e.sources.get("strafe_right"), Some(&BindingSource::Default));
    }

    /// `InputMap::key` is an exhaustive match on `KeyRole`: every role resolves to its own field, and the field names are unique.
    #[test]
    fn key_role_reads_each_field_and_field_names_are_unique() {
        let all = InputMap::resolve(Some(&entry(
            r#"(seat: "p1", forward: "KeyI", backward: "KeyK", strafe_left: "KeyJ", strafe_right: "KeyL", turn_left: "KeyU", turn_right: "KeyO",
                jump: "KeyN", run: "KeyM", interact: "KeyG", target_next: "KeyT",
                camera_left: "KeyZ", camera_right: "KeyX", camera_up: "KeyC", camera_down: "KeyV", camera_reset: "KeyB")"#)), ControlScheme::ThirdPerson, 0);
        let expect = [
            (KeyRole::Forward, KeyCode::KeyI), (KeyRole::Backward, KeyCode::KeyK), (KeyRole::StrafeLeft, KeyCode::KeyJ), (KeyRole::StrafeRight, KeyCode::KeyL),
            (KeyRole::TurnLeft, KeyCode::KeyU), (KeyRole::TurnRight, KeyCode::KeyO), (KeyRole::Jump, KeyCode::KeyN), (KeyRole::Run, KeyCode::KeyM),
            (KeyRole::Interact, KeyCode::KeyG), (KeyRole::TargetNext, KeyCode::KeyT),
            (KeyRole::CameraLeft, KeyCode::KeyZ), (KeyRole::CameraRight, KeyCode::KeyX), (KeyRole::CameraUp, KeyCode::KeyC), (KeyRole::CameraDown, KeyCode::KeyV),
            (KeyRole::CameraReset, KeyCode::KeyB),
        ];
        assert_eq!(expect.len(), KeyRole::ALL.len(), "the table covers every role");
        for (role, key) in expect {
            assert_eq!(all.key(role), Some(key), "{role:?}");
        }
        let mut names: Vec<&str> = KeyRole::ALL.iter().map(|r| r.field()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), KeyRole::ALL.len(), "field names are unique");
    }

    /// `KeyRole::ALL` and `PadRole::ALL` are generated from the same variant list as the enums (`role_enum!`), so they cannot miss one; this
    /// pins that every entry is distinct and that every field name is unique.
    #[test]
    fn role_lists_are_generated_from_the_enums_and_names_are_unique() {
        assert_eq!(KeyRole::ALL.len(), KeyRole::COUNT);
        assert_eq!(PadRole::ALL.len(), PadRole::COUNT);
        for (i, a) in KeyRole::ALL.iter().enumerate() {
            assert!(KeyRole::ALL[i + 1..].iter().all(|b| a != b), "{a:?} is listed twice");
        }
        for (i, a) in PadRole::ALL.iter().enumerate() {
            assert!(PadRole::ALL[i + 1..].iter().all(|b| a != b), "{a:?} is listed twice");
        }
        let mut names: Vec<&str> = KeyRole::ALL.iter().map(|r| r.field()).chain(PadRole::ALL.iter().map(|r| r.field())).collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n, "field names are unique");
    }

    #[test]
    fn every_role_has_a_source_in_a_resolved_map() {
        let m = InputMap::resolve(Some(&entry(r#"(seat: "p1", camera_up: "KeyC", gamepad_run: "East", forward: None)"#)), ControlScheme::ThirdPerson, 0);
        for role in KeyRole::ALL {
            assert!(m.sources.contains_key(role.field()), "{role:?}");
        }
        for role in PadRole::ALL {
            assert!(m.sources.contains_key(role.field()), "{role:?}");
        }
        assert_eq!(m.sources.get("camera_up"), Some(&BindingSource::Authored));
        assert_eq!(m.sources.get("camera_down"), Some(&BindingSource::Default));
        assert_eq!(m.sources.get("forward"), Some(&BindingSource::Authored), "a written None is authored");
        assert_eq!(m.sources.get("gamepad_run"), Some(&BindingSource::Authored));
        assert_eq!(m.sources.get("gamepad_jump"), Some(&BindingSource::Default));
    }

    #[test]
    fn the_camera_reset_pad_role_applies_to_orbit_cameras_only() {
        use crate::schema::camera::CameraModeDef;
        let orbit = CameraModeDef::Orbit(CameraConfig::default());
        let fp: CameraModeDef = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str("FirstPerson((eye_offset: (0.0, 1.6, 0.0)))").unwrap();
        assert!(PadRole::CameraReset.applies_to(None), "no camera_mode is the default Orbit camera");
        assert!(PadRole::CameraReset.applies_to(Some(&orbit)));
        assert!(!PadRole::CameraReset.applies_to(Some(&fp)));
        for role in [PadRole::Jump, PadRole::Run, PadRole::Interact, PadRole::TargetNext] {
            assert!(role.applies_to(Some(&fp)), "{role:?} does not depend on the camera");
        }
    }

    #[test]
    fn gamepad_buttons_get_their_physical_names_in_messages() {
        assert_eq!(InputMap::gamepad_button_label("RightThumb"), "RightThumb (R3)");
        assert_eq!(InputMap::gamepad_button_label("LeftThumb"), "LeftThumb (L3)");
        assert_eq!(InputMap::gamepad_button_label("South"), "South (A / Cross)");
        assert_eq!(InputMap::gamepad_button_label("RightTrigger2"), "RightTrigger2 (RT / R2)");
        assert_eq!(InputMap::gamepad_button_label("DPadUp"), "DPadUp (D-pad up)");
        assert_eq!(InputMap::gamepad_button_label("Nope"), "Nope");
        // Every name the parser accepts has a label (the two tables cannot drift).
        for name in ["South", "East", "North", "West", "LeftTrigger", "LeftTrigger2", "RightTrigger", "RightTrigger2", "Select", "Start",
            "LeftThumb", "RightThumb", "DPadUp", "DPadDown", "DPadLeft", "DPadRight"] {
            assert!(InputMap::parse_gamepad_button(name).is_some());
            assert_ne!(InputMap::gamepad_button_label(name), name, "{name} needs a label");
        }
    }

    /// Pad defaults (South/East/West/North, R3 for the camera reset), the three-state layering and `None` = unbound, and the sources.
    #[test]
    fn pad_buttons_default_layer_and_can_be_unbound() {
        let d = InputMap::default();
        let want = [("South", PadRole::Jump), ("East", PadRole::Run), ("West", PadRole::Interact), ("North", PadRole::TargetNext), ("RightThumb", PadRole::CameraReset)];
        for (name, role) in want {
            assert_eq!(d.pad_field(role).as_deref(), Some(name), "{role:?}");
            assert!(d.pad_button(role).is_some(), "{role:?} parses");
            assert_eq!(d.sources.get(role.field()), Some(&BindingSource::Default), "{role:?}");
        }
        let e = InputMap::resolve(Some(&entry(r#"(seat: "p1", gamepad_run: "LeftTrigger2", gamepad_camera_reset: None, gamepad_jump: None)"#)), ControlScheme::ThirdPerson, 0);
        assert_eq!(e.gamepad_run.as_deref(), Some("LeftTrigger2"));
        assert_eq!(e.sources.get("gamepad_run"), Some(&BindingSource::Authored));
        assert_eq!((e.gamepad_camera_reset.clone(), e.pad_button(PadRole::CameraReset)), (None, None), "a written None unbinds R3");
        assert_eq!(e.sources.get("gamepad_camera_reset"), Some(&BindingSource::Authored));
        assert_eq!(e.pad_button(PadRole::Jump), None, "every pad button can be unbound");
        assert_eq!(e.gamepad_interact.as_deref(), Some("West"), "left out: the default");
        assert_eq!(entry(r#"(seat: "p1", gamepad_run: "East")"#).written_pad(PadRole::Run), Some("East"));
        assert_eq!(entry(r#"(seat: "p1", gamepad_run: None)"#).written_pad(PadRole::Run), None);
    }

    /// The camera reset key is unbound by default and written like the other `camera_*` keys.
    #[test]
    fn camera_reset_key_is_unbound_by_default_and_resolves() {
        assert_eq!(InputMap::default().key(KeyRole::CameraReset), None);
        let m = InputMap::resolve(Some(&entry(r#"(seat: "p1", camera_reset: "KeyV")"#)), ControlScheme::ThirdPerson, 0);
        assert_eq!(m.key(KeyRole::CameraReset), Some(KeyCode::KeyV));
        assert!(KeyRole::CameraReset.is_camera());
    }

    /// The seat entry and the resolved map agree for every role (both are driven from `KeyRole::ALL` by validate and query).
    #[test]
    fn written_key_and_field_agree_for_every_role() {
        let e = entry(r#"(seat: "p1", forward: "KeyI", backward: None, jump: "", camera_up: "KeyC", camera_down: "")"#);
        let m = InputMap::resolve(Some(&e), ControlScheme::ThirdPerson, 0);
        assert_eq!(e.written_key(KeyRole::Forward), Some("KeyI"));
        assert_eq!(e.written_key(KeyRole::Backward), None, "a written None is not a written key");
        assert_eq!(e.written_key(KeyRole::Run), None, "left out");
        assert_eq!(e.written_key(KeyRole::Jump), Some(""));
        assert_eq!(e.written_key(KeyRole::CameraUp), Some("KeyC"));
        assert_eq!(e.written_key(KeyRole::CameraDown), Some(""));
        for role in KeyRole::ALL {
            if let Some(w) = e.written_key(role) {
                assert_eq!(m.field(role).as_deref(), Some(w), "{role:?}");
            }
        }
        assert!(KeyRole::CameraLeft.is_camera() && !KeyRole::TurnLeft.is_camera());
    }

    #[test]
    fn the_two_stick_zones_default_and_resolve_and_the_old_field_is_gone() {
        let d = InputMap::default();
        assert_eq!((d.left_stick_deadzone, d.right_stick_deadzone), (0.15, 0.22));
        assert_eq!((d.sources.get("left_stick_deadzone"), d.sources.get("right_stick_deadzone")), (Some(&BindingSource::Default), Some(&BindingSource::Default)));
        // A seat that writes the default value still counts as authored (the source is not guessed from the value).
        let a = InputMap::resolve(Some(&entry(r#"(seat: "p1", left_stick_deadzone: 0.15)"#)), ControlScheme::ThirdPerson, 0);
        assert_eq!(a.sources.get("left_stick_deadzone"), Some(&BindingSource::Authored));
        assert_eq!(a.sources.get("right_stick_deadzone"), Some(&BindingSource::Default));
        let m = InputMap::resolve(Some(&entry(r#"(seat: "p1", right_stick_deadzone: 0.3)"#)), ControlScheme::ThirdPerson, 0);
        assert_eq!((m.left_stick_deadzone, m.right_stick_deadzone), (0.15, 0.3), "left out: its own default");
        assert!(config(r#"(seat: "p1", gamepad_deadzone: 0.2)"#).is_err(), "gamepad_deadzone was removed");
    }

    #[test]
    fn the_removed_seat_fields_do_not_parse() {
        for field in [r#"left: "KeyA""#, r#"right: "KeyD""#, "strafe_mouse_button: None", r#"look_left: "KeyZ""#, r#"look_up: "KeyC""#] {
            assert!(config(&format!(r#"(seat: "p1", {field})"#)).is_err(), "{field} was removed");
        }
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
