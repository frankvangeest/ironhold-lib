use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

pub const GAME_SCENE_V2_SCHEMA_VERSION: u32 = 2;

/// Tonemapping algorithm applied to all cameras in a scene.
///
/// `TonyMcMapface` and `BlenderFilmic` are intentionally excluded — they require a
/// LUT texture lookup that reduces performance and breaks consistency across platforms.
/// HDR and bloom are not supported for the same reason: performant web builds are
/// the baseline, and the engine prioritises a consistent look on all platforms over
/// native-only visual upgrades.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TonemappingOption {
    /// Cinematic, high-contrast filmic tonemapper. High performance (no LUT).
    /// Good default for most 3D scenes.
    #[default]
    AcesFitted,
    /// No tonemapping. Raw linear output; colours clip at 1.0.
    /// Useful for stylised looks or purely flat scenes.
    None,
    /// Smooth, muted tonemapper. Can appear "washed out" at high exposures.
    Reinhard,
    /// Like Reinhard but preserves colour hue better in high-contrast areas.
    ReinhardLuminance,
    /// Neutral, predictable transform with minimal artistic flavour.
    SomewhatBoringDisplayTransform,
}

impl TonemappingOption {
    pub fn to_bevy(self) -> bevy::core_pipeline::tonemapping::Tonemapping {
        use bevy::core_pipeline::tonemapping::Tonemapping;
        match self {
            Self::AcesFitted => Tonemapping::AcesFitted,
            Self::None => Tonemapping::None,
            Self::Reinhard => Tonemapping::Reinhard,
            Self::ReinhardLuminance => Tonemapping::ReinhardLuminance,
            Self::SomewhatBoringDisplayTransform => Tonemapping::SomewhatBoringDisplayTransform,
        }
    }
}

/// Whether a scene's menu buttons can be driven from a gamepad or the keyboard (`menu_navigation:` on a scene). `Auto` (the default): in a menu context, i.e.
/// while the game is paused by `PauseGame`, or when the scene has no live player and no live flycam camera. `On`: always. `Off`: never. An overlay's
/// field applies while the overlay is the active layer, otherwise the base scene's.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuNavigation {
    #[default]
    Auto,
    On,
    Off,
}

/// Scene file format version 2.
#[derive(Deserialize, Asset, TypePath, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct GameSceneV2 {
    pub schema_version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub lighting: Option<SceneLightingV2>,
    #[serde(default)]
    pub terrain: Option<TerrainConfigV2>,
    #[serde(default)]
    pub spawn_points: BTreeMap<String, (f32, f32, f32)>,
    /// Named, switchable camera presets for this scene (**v2**) — what
    /// `Action::SetCameraMode(mode: "...")` resolves `mode` against. Does NOT change what any
    /// camera starts as (that's each player prefab's singular `components.camera_mode`, v1); this
    /// is the list of presets available to switch *to* at runtime. The key `"default"` is reserved
    /// (restores a camera's own scene-authored starting mode) and must not be defined here — a
    /// scene that does is a load-time `warn!` and an `ironhold_cli validate` error. `Party(...)`
    /// values are likewise rejected (see `CameraModeDef` doc). See
    /// `planning/features/camera_modes.md`'s "Named mode registry" resolution.
    #[serde(default)]
    pub camera_modes: BTreeMap<String, crate::schema::camera::CameraModeDef>,
    #[serde(default)]
    pub entities: Vec<SceneEntityDef>,
    #[serde(default)]
    pub ui: Vec<UiNodeDef>,
    /// When set, the UI elements are laid out in a centered panel box instead of
    /// using absolute positioning. `position` on each element is ignored in this mode.
    #[serde(default)]
    pub ui_panel: Option<UiPanelDef>,
    /// The id of the `Button` / `IconButton` that starts focused when a gamepad or keyboard first navigates this scene's menu (see "Gamepad and
    /// keyboard navigation" in `docs/20_data_formats.md`). Left out: the button focused before (after an overlay closes), else the top-left-most one.
    /// An overlay scene uses its own field. `ironhold validate` errors on an id that is not a button of the scene.
    #[serde(default)]
    pub default_focus: Option<String>,
    /// Gamepad and keyboard navigation of this scene's buttons: `Auto` (default), `On` or `Off` (see `MenuNavigation`). Written without `Some`.
    #[serde(default)]
    pub menu_navigation: MenuNavigation,
    /// Tonemapping applied to all cameras spawned for this scene.
    /// Defaults to `AcesFitted` when omitted.
    /// `TonyMcMapface` and `BlenderFilmic` are not available — see `TonemappingOption`.
    #[serde(default)]
    pub tonemapping: TonemappingOption,
    /// Per-scene key bindings. Keys present here override `global_key_bindings` from the
    /// project config for this scene. Cleared and rebuilt from the project config each time
    /// a new scene loads, so a later scene cannot accidentally inherit bindings from an earlier one.
    /// Same key-name format as `global_key_bindings` (e.g. `"Escape"`, `"Space"`, `"KeyP"`).
    #[serde(default)]
    pub scene_key_bindings: BTreeMap<String, String>,
    /// Per-scene gamepad button bindings. Entries here override
    /// `global_unclaimed_gamepad_bindings` from the project config for this scene (same per-key
    /// overlay rule as `scene_key_bindings`). Same button-name format as `InputMap`'s `gamepad_*`
    /// fields. **Unclaimed-pad-only, like the project-level field** — see
    /// `global_unclaimed_gamepad_bindings`'s doc comment and the "Local co-op hot join" docs.
    #[serde(default)]
    pub scene_unclaimed_gamepad_bindings: BTreeMap<String, String>,
    /// World-space billboard text labels. Each label is placed at a 3D position and
    /// automatically rotates to face the active camera. Use for row headers, area names,
    /// or any annotation that should exist in the 3D world rather than the screen overlay.
    #[serde(default)]
    pub world_labels: Vec<WorldLabelDef>,
    /// Depth-based label scaling for all labels in this scene.
    /// When set, labels shrink as the camera moves away from them.
    /// Individual labels can opt out via `depth_scale: Some(false)`.
    #[serde(default)]
    pub label_depth_scale: Option<LabelDepthScaleDef>,
    /// Maximum live particle count for this scene. `Ambient` effects are silently skipped
    /// when the cap is reached; `Npc` effects are halved; `Player` effects always fire.
    /// Applied to `ParticleBudget` on scene load. Defaults to 2000 when omitted.
    #[serde(default)]
    pub particle_budget: Option<u32>,
    /// Ground-ring decal shown under the currently selected target entity.
    /// When set, a flat unlit quad tracks the selected entity's XZ position each frame.
    /// Disappears on `ClearTarget` or when the targeted entity is hidden/despawned.
    /// Omit this field to disable the indicator for this scene (no ring, no error).
    #[serde(default)]
    pub target_indicator: Option<TargetIndicatorDef>,
    /// Per-viewport target-name HUD readout for local co-op split-screen scenes. When set, each
    /// `SplitViewportSlot` camera gets its own automatically-positioned readout showing that
    /// player's currently selected target — independent of every other player's. Has no effect
    /// in non-split scenes (there are no `SplitViewportSlot` cameras to attach to). Omit this
    /// field to disable the per-viewport readout entirely — the legacy global `target_display`/
    /// `target_name`/`target_id` `GameVariables` still exist for single-player scenes regardless.
    /// See `planning/features/per_player_split_screen_targeting.md`.
    #[serde(default)]
    pub target_hud: Option<TargetHudDef>,
    /// Enable the nameplate system for NPCs/props in this scene. When `true`, entities tagged
    /// with `NameplateTag` at spawn time display a floating name + pixel stat bars above them.
    /// Individual prefabs can override this per-entity via `PrefabDef.nameplate`. Does NOT
    /// govern the player's own nameplate — see `NameplateOptionsDef.show_player_nameplate`.
    #[serde(default)]
    pub show_nameplates: bool,
    /// Scene-wide nameplate display options (cosmetic fields apply regardless of
    /// `show_nameplates`/`show_player_nameplate`; `faction_filter` only matters when
    /// `show_nameplates: true`).
    #[serde(default)]
    pub nameplate_options: Option<NameplateOptionsDef>,
    /// Hard XZ position clamp `(min_x, min_z, max_x, max_z)` applied to every
    /// `CharacterController` entity (both players in local co-op). Y (vertical/jump) is
    /// untouched. Omit to disable — most scenes have no view box.
    #[serde(default)]
    pub max_view_box: Option<(f32, f32, f32, f32)>,
    /// The **open seats** of this scene: seats that start empty and fill by hot join (`Action::JoinPlayer` takes the lowest free one,
    /// `Action::JoinPlayerBySeat("p3")` that seat). Each entry names the seat, the player prefab the joiner plays and, optionally, the
    /// `spawn_points` entry it appears at (default `player_{n}_start`, 1-based). Only joinable when the scene is `Grid`-split with at least
    /// 2 players placed in `entities:` (`ironhold validate` errors otherwise). Replaces the old positional prefab list (a removed field with its own load hint).
    /// See `planning/features/done/player_seat_s1b1c.md`.
    #[serde(default)]
    pub seats: Vec<SceneSeatDef>,
    /// How the screen is shared between the scene's local co-op players (needs 2 or more
    /// `tags: ["player"]` entities): `Split(orientation: Vertical|Horizontal|Grid, dynamic: (..),
    /// own_viewport_only: bool)` (one viewport per player), `Shared(zoom_margin: f32,
    /// allow_manual_zoom: bool)` (one camera follows everyone) or `Single` (one camera on the first
    /// player, on purpose). Omitted = no layout: fine for one player; two or more players fall back
    /// to one camera with a runtime warning and `validate` reports an error. The camera TUNING
    /// (offset, radii, speeds) stays on the player prefab. A static scene input: it is not part
    /// of the sim digest or the replay key.
    #[serde(default)]
    pub screen_layout: Option<crate::schema::player::ScreenLayoutDef>,
}

impl GameSceneV2 {
    /// The raw `seats:` entries, in the order written (the runtime and `ironhold validate` both read the open seats through here).
    pub fn open_seats(&self) -> &[SceneSeatDef] {
        &self.seats
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != GAME_SCENE_V2_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported GameSceneV2 schema_version {} (expected {})",
                self.schema_version, GAME_SCENE_V2_SCHEMA_VERSION
            ));
        }
        let mut entity_ids = std::collections::HashSet::new(); // det: lookup-only
        for entity in &self.entities {
            if entity.id.is_empty() {
                return Err("Scene entity has empty id".to_string());
            }
            if !entity_ids.insert(entity.id.as_str()) {
                return Err(format!("Duplicate scene entity id: \"{}\"", entity.id));
            }
        }
        let mut ui_ids = std::collections::HashSet::new(); // det: lookup-only
        // Walks nested nodes too: ids are unique per scene across every node that has one.
        // A `Group` is a pure layout wrapper, so it may have no id; "" is never a duplicate.
        for (path, elem) in walk_ui_nodes_pathed(&self.ui) {
            let id = elem.id();
            if id.is_empty() {
                if matches!(elem, UiNodeDef::Group(_)) {
                    continue;
                }
                return Err(format!("UI element at {path} has empty id"));
            }
            if !ui_ids.insert(id) {
                return Err(format!("Duplicate UI element id: \"{id}\" (at {path})"));
            }
        }
        let mut wl_ids = std::collections::HashSet::new(); // det: lookup-only
        for label in &self.world_labels {
            if label.id.is_empty() {
                return Err("World label has empty id".to_string());
            }
            if !wl_ids.insert(label.id.as_str()) {
                return Err(format!("Duplicate world label id: \"{}\"", label.id));
            }
        }
        Ok(())
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SceneLightingV2 {
    /// Scene-wide ambient light colour (sRGB). Written to Bevy's `GlobalAmbientLight` on every base-scene load; omit
    /// both `ambient` and `ambient_brightness` to get Bevy's default (white, 80 cd/m^2). An overlay's `lighting:` is
    /// ignored.
    #[serde(default)]
    pub ambient: Option<(f32, f32, f32)>,
    /// Ambient brightness in cd/m^2 (a multiplier on the linearised `ambient` colour), default 150.0 when `ambient`
    /// is set. Setting only this keeps a white colour. Dark tints need a large value to match Bevy's white-at-80
    /// default (`ambient: (1.0, 1.0, 1.0), ambient_brightness: 80.0` reproduces it exactly).
    #[serde(default)]
    pub ambient_brightness: Option<f32>,
    #[serde(default)]
    pub directional: Option<DirectionalLightDefV2>,
    #[serde(default)]
    pub point_lights: Vec<PointLightDefV2>,
    /// Resolution of the directional-light shadow map texture (width = height).
    /// Applies globally to all directional lights in the scene.
    /// Must be a power of two from 64 to 4096 (`MIN_SHADOW_MAP_SIZE`..=`MAX_SHADOW_MAP_SIZE`); anything else is an
    /// `ironhold validate` error and falls back to 2048 at runtime. Bevy default: 2048. Use 1024 or 512 for better
    /// performance on small scenes; use 4096 for crisp shadows on large terrain.
    #[serde(default)]
    pub shadow_map_size: Option<u32>,
    /// Resolution of each cube-face of point-light shadow maps.
    /// Applies globally to all shadow-casting point lights in the scene.
    /// Must be a power of two from 64 to 4096; anything else is an `ironhold validate` error and falls back to 1024 at
    /// runtime. Bevy default: 1024. Use 512 or 256 for cheaper point shadows.
    #[serde(default)]
    pub point_shadow_map_size: Option<u32>,
}

/// Smallest and largest shadow-map texel size accepted (a power of two in between). The cap is about GPU memory, not a
/// hard limit: a `Depth32Float` map costs 64 MiB per layer at 4096 and 256 MiB at 8192, so a directional light with
/// Bevy's default 4 cascades would take 1 GiB and a shadow-casting point light (6 faces) 1.5 GiB at 8192, which loses the
/// device in a browser. (WebGL2 only guarantees 2048-texel textures and WebGPU 8192, so a very low-end device can still
/// fall short of 4096; see the backlog item on clamping to the device limit.)
pub const MIN_SHADOW_MAP_SIZE: u32 = 64;
pub const MAX_SHADOW_MAP_SIZE: u32 = 4096;

/// Bevy's `CascadeShadowConfigBuilder::build` asserts `maximum_distance > minimum_distance`, with `minimum_distance`
/// fixed at its default 0.1 by the scene loader.
pub const CASCADE_MIN_DISTANCE: f32 = 0.1;

impl SceneLightingV2 {
    /// Why the authored `ambient` / `ambient_brightness` cannot be used, if they cannot. RON numbers are unclamped: a
    /// non-finite value (NaN poisons the whole scene's lighting) or a negative one (darkens it) is rejected. Shared by
    /// `ironhold validate` (a hard error) and the scene loader (a warning, then the default ambient).
    pub fn ambient_problem(&self) -> Option<String> {
        self.ambient_problems().into_iter().next()
    }

    /// Every ambient problem (colour and brightness are checked independently), so validate reports both at once.
    pub fn ambient_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some((r, g, b)) = self.ambient {
            if ![r, g, b].iter().all(|c| c.is_finite() && *c >= 0.0) {
                out.push(format!("lighting.ambient {:?} must have finite components >= 0", (r, g, b)));
            }
        }
        if let Some(b) = self.ambient_brightness {
            if !(b.is_finite() && b >= 0.0) {
                out.push(format!("lighting.ambient_brightness {b} must be finite and >= 0"));
            }
        }
        out
    }

    /// Why a shadow-map size cannot be used (`field` names it in the message), if it cannot: it must be a power of two
    /// from [`MIN_SHADOW_MAP_SIZE`] to [`MAX_SHADOW_MAP_SIZE`].
    pub fn shadow_map_size_problem(size: Option<u32>, field: &str) -> Option<String> {
        let size = size?;
        if size.is_power_of_two() && (MIN_SHADOW_MAP_SIZE..=MAX_SHADOW_MAP_SIZE).contains(&size) {
            None
        } else {
            Some(format!(
                "lighting.{field} {size} must be a power of two between {MIN_SHADOW_MAP_SIZE} and {MAX_SHADOW_MAP_SIZE}"
            ))
        }
    }

    /// Every problem in this block, for `ironhold validate`.
    pub fn problems(&self) -> Vec<String> {
        let mut out = self.ambient_problems();
        out.extend(Self::shadow_map_size_problem(self.shadow_map_size, "shadow_map_size"));
        out.extend(Self::shadow_map_size_problem(self.point_shadow_map_size, "point_shadow_map_size"));
        if let Some(dl) = &self.directional {
            out.extend(dl.cascade_problems());
        }
        out
    }
}

impl DirectionalLightDefV2 {
    /// Why the authored cascade settings cannot be used, if they cannot. Bevy's `CascadeShadowConfigBuilder::build`
    /// `assert!`s `num_cascades > 0`, `maximum_distance > minimum_distance` and `overlap_proportion` in `[0, 1)`, so any
    /// of these values panics at scene load (a release build too). Shared by `ironhold validate` (a hard error) and the
    /// scene loader (a warning, then Bevy's default cascades).
    pub fn cascade_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.num_cascades == Some(0) {
            out.push("lighting.directional.num_cascades 0 must be at least 1".to_string());
        }
        if let Some(d) = self.shadow_distance {
            if !(d.is_finite() && d > CASCADE_MIN_DISTANCE) {
                out.push(format!(
                    "lighting.directional.shadow_distance {d} must be finite and greater than {CASCADE_MIN_DISTANCE}"
                ));
            }
        }
        if let Some(o) = self.cascade_overlap {
            if !(o.is_finite() && (0.0..1.0).contains(&o)) {
                out.push(format!(
                    "lighting.directional.cascade_overlap {o} must be at least 0.0 and less than 1.0"
                ));
            }
        }
        out
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct DirectionalLightDefV2 {
    /// RGB color of the light as linear sRGB 0.0–1.0. Default: white `(1.0, 1.0, 1.0)`.
    #[serde(default = "default_directional_color")]
    pub color: (f32, f32, f32),
    /// Illuminance in lux. Default: 10000.0 (bright overcast sky).
    #[serde(default = "default_directional_intensity")]
    pub intensity: f32,
    /// Euler angles in degrees (XYZ order) orienting the light direction. Default: `(45, 0, 0)` (sunlight from above).
    #[serde(default = "default_directional_rotation")]
    pub rotation_euler_deg: (f32, f32, f32),
    #[serde(default = "default_true")]
    pub shadows_enabled: bool,
    /// Maximum distance in world units at which shadow cascades are rendered.
    /// Must be finite and greater than 0.1. Omit to use Bevy's default (150 units).
    /// Tune downward for sharper cascades on a smaller scene.
    #[serde(default)]
    pub shadow_distance: Option<f32>,
    /// Fraction of each cascade's range that overlaps with the next cascade,
    /// used to blend the transition zone so the seam is invisible.
    /// Range 0.0 up to but not including 1.0 (1.0 panics in Bevy). Bevy's built-in default is 0.2; 0.5 eliminates most
    /// visible seams on large flat surfaces. Omit to use Bevy's default.
    #[serde(default)]
    pub cascade_overlap: Option<f32>,
    /// Number of shadow cascade levels, at least 1. Bevy default: 4.
    /// Fewer cascades mean fewer depth passes per frame — 2 is usually enough for
    /// small or medium scenes. Only meaningful when `shadows_enabled: true`.
    #[serde(default)]
    pub num_cascades: Option<u32>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct PointLightDefV2 {
    pub position: (f32, f32, f32),
    #[serde(default = "default_point_color")]
    pub color: (f32, f32, f32),
    /// Luminous power in lumens (default: 800.0 ≈ a bright 60 W bulb).
    #[serde(default = "default_point_intensity")]
    pub intensity: f32,
    /// Radius of the sphere used for specular highlights (default: 0.0).
    #[serde(default)]
    pub radius: f32,
    /// Maximum range in world units (default: 20.0).
    #[serde(default = "default_point_range")]
    pub range: f32,
    #[serde(default)]
    pub shadows_enabled: bool,
}

fn default_true() -> bool { true }
fn default_point_color() -> (f32, f32, f32) { (1.0, 1.0, 1.0) }
fn default_point_intensity() -> f32 { 800.0 }
fn default_point_range() -> f32 { 20.0 }
fn default_directional_color() -> (f32, f32, f32) { (1.0, 1.0, 1.0) }
fn default_directional_intensity() -> f32 { 10000.0 }
fn default_directional_rotation() -> (f32, f32, f32) { (45.0, 0.0, 0.0) }

#[derive(Deserialize, Debug, Clone, Component)]
#[serde(deny_unknown_fields)]
pub struct TerrainConfigV2 {
    pub heightmap: String,
    pub splatmap: String,
    /// `(horizontal, height, horizontal_z)` — world units per heightmap pixel (X/Z)
    /// and maximum terrain height in world units (Y).
    /// Example: `(5.0, 30.0, 5.0)` gives a 635×635 unit terrain with 30 units of
    /// elevation, using a 128×128 heightmap.
    pub scale: (f32, f32, f32),
    pub material_paths: Vec<String>,
    #[serde(default = "default_chunk_size")]
    pub chunk_size: u32,
    /// World-space offset applied to the entire terrain mesh.
    /// Defaults to the origin `(0, 0, 0)`.
    #[serde(default)]
    pub position: Option<(f32, f32, f32)>,
    /// UV tiling scale for terrain layer textures. Higher values tile textures more finely.
    /// Defaults to 10.0.
    #[serde(default = "default_terrain_uv_scale")]
    pub uv_scale: f32,
}

fn default_chunk_size() -> u32 { 64 }
fn default_terrain_uv_scale() -> f32 { 10.0 }

/// One open seat of a scene (`seats:`): empty at scene load, filled by a hot join.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SceneSeatDef {
    /// The seat this entry opens: `"p1"` to `"p4"`.
    pub seat: crate::schema::seat::SeatRef,
    /// Prefab key of the player a joiner plays in this seat (must be a `tags: ["player"]` actor prefab).
    pub prefab: String,
    /// Name of a `spawn_points` entry of this scene the joiner appears at. Default: `player_{n}_start` (n = seat number, 1-based).
    #[serde(default)]
    pub spawn_point: Option<String>,
}

impl SceneSeatDef {
    /// The spawn point name this entry resolves to: the written one, else `player_{n}_start`.
    pub fn spawn_point_name(&self) -> String {
        self.spawn_point.clone().unwrap_or_else(|| format!("player_{}_start", self.seat.index() + 1))
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SceneEntityDef {
    pub id: String,
    pub prefab: String,
    pub transform: SceneTransformV2,
    /// Which seat this player takes, `"p1"` to `"p4"` (local co-op). Only for a `tags: ["player"]` prefab (an error in `validate`, ignored with a
    /// warning at runtime otherwise). Left out: the lowest free seat; a scene with two or more players needs it on every player (`validate`:
    /// `missing_seat`). The viewport order follows the seat order, not the `entities:` order.
    #[serde(default)]
    pub seat: Option<crate::schema::seat::SeatRef>,
    /// Optional text annotation that follows this entity as it moves.
    /// The label floats `offset` world units above the entity's origin.
    #[serde(default)]
    pub label: Option<EntityLabelDef>,
    /// Override the initial `base` value for named stats from the prefab's `stat_templates`.
    /// Keys are stat names (e.g. `"health"`); unknown keys emit a `warn!` at load time.
    /// `min`/`max`/`regen`/`thresholds` are unchanged — only the starting value differs.
    #[serde(default)]
    pub stat_overrides: HashMap<String, f32>, // det: order-independent (log order only: unknown-key warnings)
}

/// A text annotation attached to a scene entity.
/// Rendered in Camera2d screen space, projected from the entity's world position
/// plus `offset` each frame — so it appears to float above the object.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct EntityLabelDef {
    pub text: String,
    /// Offset from the entity's world origin in world units. Default: 7 units up.
    #[serde(default = "default_label_offset")]
    pub offset: (f32, f32, f32),
    /// Font size in screen pixels. Default: 18.
    #[serde(default = "default_wl_font_size")]
    pub font_size: f32,
    /// Label colour as linear RGBA (0.0–1.0). Default: near-white.
    #[serde(default = "default_wl_color")]
    pub color: (f32, f32, f32, f32),
    /// Per-label depth-scale override.
    /// `Some(false)` pins this label at its authored size regardless of the scene setting.
    /// `Some(true)` forces scaling on even if the scene has no `label_depth_scale` block.
    /// `None` (default) inherits the scene's `label_depth_scale` setting.
    #[serde(default)]
    pub depth_scale: Option<bool>,
}

fn default_label_offset() -> (f32, f32, f32) { (0.0, 7.0, 0.0) }

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct SceneTransformV2 {
    #[serde(default)]
    pub translation: (f32, f32, f32),
    #[serde(default)]
    pub rotation_euler_deg: (f32, f32, f32),
    #[serde(default = "one_vec3")]
    pub scale: (f32, f32, f32),
}

fn one_vec3() -> (f32, f32, f32) { (1.0, 1.0, 1.0) }

/// A typed UI node definition. The enum variant determines the element type;
/// each variant only exposes fields that are relevant to that type.
#[derive(Deserialize, Debug, Clone)]
pub enum UiNodeDef {
    Button(ButtonDef),
    IconButton(IconButtonDef),
    Label(LabelDef),
    Rect(RectDef),
    StatBar(StatBarDef),
    StatSpread(StatSpreadDef),
    StatRadar(StatRadarDef),
    ActionBar(ActionBarDef),
    DialoguePanel(DialoguePanelDef),
    InventoryPanel(InventoryPanelDef),
    ShopPanel(ShopPanelDef),
    ContainerPanel(ContainerPanelDef),
    /// Nestable flexbox layout node; holds its own `children`.
    Group(GroupDef),
}

/// Maximum nesting depth of `ui:` nodes (a top-level node is depth 1). The spawner and every
/// `scene.ui` walker share this one cap, so diagnostics cover exactly the nodes that spawn.
pub const MAX_UI_DEPTH: usize = 16;

/// Location of a UI node inside `scene.ui`, for diagnostics: `ui[2]`, `ui[2].children[0]`, ...
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiPath(pub Vec<usize>);

impl std::fmt::Display for UiPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (depth, index) in self.0.iter().enumerate() {
            if depth == 0 {
                write!(f, "ui[{index}]")?;
            } else {
                write!(f, ".children[{index}]")?;
            }
        }
        Ok(())
    }
}

/// Pre-order, depth-capped (`MAX_UI_DEPTH`) walk over a `ui:` node list: a node is yielded before
/// its children. Uses an explicit stack (no recursion, deterministic order). Every consumer of
/// `scene.ui` must go through this instead of iterating the top-level `Vec` flat, or it silently
/// under-covers nested nodes.
pub struct UiNodeWalk<'a> {
    /// One entry per open nesting level: the nodes at that level and the index of the next to yield.
    stack: Vec<(&'a [UiNodeDef], usize)>,
    /// Children of the node yielded last, pushed on the next call to `next` (after the caller has
    /// had a chance to read `current_path`).
    pending: Option<&'a [UiNodeDef]>,
}

impl<'a> UiNodeWalk<'a> {
    /// Path of the node most recently yielded by `next`. Only meaningful after `next` has
    /// returned `Some`; before the first call (or once exhausted) it is an empty path.
    pub fn current_path(&self) -> UiPath {
        // Every open level has yielded at least one node once `next` has returned `Some`, so a
        // level still at index 0 means no node has been yielded yet.
        if self.stack.iter().any(|(_, next)| *next == 0) {
            return UiPath(Vec::new());
        }
        UiPath(self.stack.iter().map(|(_, next)| next - 1).collect())
    }
}

impl<'a> Iterator for UiNodeWalk<'a> {
    type Item = &'a UiNodeDef;

    fn next(&mut self) -> Option<&'a UiNodeDef> {
        if let Some(children) = self.pending.take() {
            self.stack.push((children, 0));
        }
        loop {
            let (nodes, next) = self.stack.last_mut()?;
            if let Some(node) = nodes.get(*next) {
                *next += 1;
                let children = node.children();
                if !children.is_empty() && self.stack.len() < MAX_UI_DEPTH {
                    self.pending = Some(children);
                }
                return Some(node);
            }
            self.stack.pop();
        }
    }
}

/// See [`UiNodeWalk`]. Callers that need a unique-per-node tag `.enumerate()` the iterator.
pub fn walk_ui_nodes(nodes: &[UiNodeDef]) -> UiNodeWalk<'_> {
    UiNodeWalk { stack: vec![(nodes, 0)], pending: None }
}

/// Same traversal as [`walk_ui_nodes`], also yielding each node's [`UiPath`] for diagnostics.
pub fn walk_ui_nodes_pathed(nodes: &[UiNodeDef]) -> impl Iterator<Item = (UiPath, &UiNodeDef)> {
    let mut walk = walk_ui_nodes(nodes);
    std::iter::from_fn(move || {
        let node = walk.next()?;
        Some((walk.current_path(), node))
    })
}

// ── Layout diagnostics for `Group` ───────────────────────────────────────────────────────────
//
// One pure function shared by the engine (scene-load `warn!`) and `ironhold validate`, so both
// report the same things with the same wording. It needs parent context (is the parent's axis
// definite?), which the flat `walk_ui_nodes` iterator does not carry, so it recurses structurally
// under the same `MAX_UI_DEPTH` cap.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiDiagnosticSeverity {
    /// Definitely wrong (invalid value, content that will never spawn).
    Error,
    /// Legal but the setting does nothing / surprises the author.
    Warning,
}

#[derive(Debug, Clone)]
pub struct UiDiagnostic {
    pub path: UiPath,
    pub severity: UiDiagnosticSeverity,
    /// Stable machine-readable kind, e.g. `inert_justify_content`.
    pub kind: &'static str,
    pub message: String,
}

/// What a node's parent looks like for percentage-size resolution.
#[derive(Clone, Copy)]
enum UiParentBox {
    /// Scene root in absolute mode: the window, always definite.
    Window,
    /// `ui_panel:` box; each axis is definite only when `width`/`height` is set.
    Panel { width: bool, height: bool },
    /// Another `Group`.
    Group { width: UiSizeDef, height: UiSizeDef },
}

fn describe_ui_node(node: &UiNodeDef, path: &UiPath) -> String {
    let kind = match node {
        UiNodeDef::Group(_) => "Group",
        UiNodeDef::ActionBar(_) => "ActionBar",
        UiNodeDef::DialoguePanel(_) => "DialoguePanel",
        UiNodeDef::InventoryPanel(_) => "InventoryPanel",
        UiNodeDef::ShopPanel(_) => "ShopPanel",
        UiNodeDef::ContainerPanel(_) => "ContainerPanel",
        _ => "UI node",
    };
    if node.id().is_empty() {
        format!("{kind} at {path}")
    } else {
        format!("{kind} {:?} ({path})", node.id())
    }
}

fn size_is_valid(size: UiSizeDef) -> bool {
    match size {
        UiSizeDef::Auto => true,
        UiSizeDef::Px(v) | UiSizeDef::Percent(v) => v.is_finite() && v >= 0.0,
    }
}

/// How an `InventoryPanel`'s slot count compares with the player's bag (`ProjectConfig.player_inventory.max_slots`).
/// One pure check shared by `ironhold validate` and the scene loader's warning (CLI/runtime mirror).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryBagIssue {
    /// The panel shows fewer slots than the bag holds: `hidden` bag slots have no cell, so their items are invisible and unusable.
    PanelSmaller { hidden: usize },
    /// The panel shows more slots than the bag holds: `faded` cells are drawn faded and do nothing (can be deliberate).
    PanelLarger { faded: usize },
}

pub fn inventory_panel_bag_issue(panel_slots: usize, bag_slots: usize) -> Option<InventoryBagIssue> {
    match panel_slots.cmp(&bag_slots) {
        std::cmp::Ordering::Less => Some(InventoryBagIssue::PanelSmaller { hidden: bag_slots - panel_slots }),
        std::cmp::Ordering::Greater => Some(InventoryBagIssue::PanelLarger { faded: panel_slots - bag_slots }),
        std::cmp::Ordering::Equal => None,
    }
}

/// All `Group` layout diagnostics for a scene's `ui:` tree. Empty when the scene has no `Group`s.
pub fn ui_layout_diagnostics(scene: &GameSceneV2) -> Vec<UiDiagnostic> {
    let parent = match &scene.ui_panel {
        Some(panel) => UiParentBox::Panel { width: panel.width.is_some(), height: panel.height.is_some() },
        None => UiParentBox::Window,
    };
    let mut out = Vec::new();
    diagnose_ui_level(&scene.ui, &mut Vec::new(), parent, 1, &mut out);
    out
}

fn diagnose_ui_level(
    nodes: &[UiNodeDef],
    prefix: &mut Vec<usize>,
    parent: UiParentBox,
    depth: usize,
    out: &mut Vec<UiDiagnostic>,
) {
    for (index, node) in nodes.iter().enumerate() {
        prefix.push(index);
        let path = UiPath(prefix.clone());
        if let UiNodeDef::Group(g) = node {
            diagnose_group(node, g, &path, parent, out);
            if depth >= MAX_UI_DEPTH {
                if !g.children.is_empty() {
                    out.push(UiDiagnostic {
                        path: path.clone(),
                        severity: UiDiagnosticSeverity::Error,
                        kind: "ui_depth_exceeded",
                        message: format!(
                            "{} is at the maximum UI nesting depth ({MAX_UI_DEPTH}); its {} children are never spawned. Flatten the nesting (move these children up a level)",
                            describe_ui_node(node, &path),
                            g.children.len()
                        ),
                    });
                }
            } else {
                diagnose_ui_level(
                    &g.children,
                    prefix,
                    UiParentBox::Group { width: g.width, height: g.height },
                    depth + 1,
                    out,
                );
            }
        }
        // Panels/bars are hard-coded `absolute`; nested in a Group their `position:` silently
        // becomes relative to the group's box, and the panel types are singletons.
        if matches!(parent, UiParentBox::Group { .. })
            && matches!(
                node,
                UiNodeDef::ActionBar(_)
                    | UiNodeDef::DialoguePanel(_)
                    | UiNodeDef::InventoryPanel(_)
                    | UiNodeDef::ShopPanel(_)
                    | UiNodeDef::ContainerPanel(_)
            )
        {
            out.push(UiDiagnostic {
                path: path.clone(),
                severity: UiDiagnosticSeverity::Warning,
                kind: "panel_nested_in_group",
                message: format!(
                    "{} is nested inside a Group: it always positions absolutely, so its position: is measured from the group's box, not the screen. Move it to the top-level ui: list",
                    describe_ui_node(node, &path)
                ),
            });
        }
        prefix.pop();
    }
}

fn diagnose_group(node: &UiNodeDef, g: &GroupDef, path: &UiPath, parent: UiParentBox, out: &mut Vec<UiDiagnostic>) {
    let name = describe_ui_node(node, path);
    let mut push = |severity, kind, message: String| {
        out.push(UiDiagnostic { path: path.clone(), severity, kind, message });
    };

    for (field, value) in [("gap", g.gap), ("padding", g.padding)] {
        if !value.is_finite() || value < 0.0 {
            push(UiDiagnosticSeverity::Error, "invalid_group_value",
                format!("{name}: {field} must be a finite number >= 0 (got {value})"));
        }
    }
    for (field, size) in [("width", g.width), ("height", g.height)] {
        if !size_is_valid(size) {
            push(UiDiagnosticSeverity::Error, "invalid_group_value",
                format!("{name}: {field} must be a finite number >= 0 (got {size:?})"));
        }
    }

    let row = matches!(g.flex_direction, FlexDirectionDef::Row | FlexDirectionDef::RowReverse);
    let main_is_auto = if row { g.width == UiSizeDef::Auto } else { g.height == UiSizeDef::Auto };
    if main_is_auto
        && matches!(
            g.justify_content,
            JustifyContentDef::SpaceBetween | JustifyContentDef::SpaceAround | JustifyContentDef::SpaceEvenly
        )
    {
        push(UiDiagnosticSeverity::Warning, "inert_justify_content", format!(
            "{name}: {:?} distributes free space, but this group's {} is Auto (it sizes to its content, so there is none). Give it a Px or Percent {}",
            g.justify_content,
            if row { "width" } else { "height" },
            if row { "width" } else { "height" },
        ));
    }

    let both_auto = g.width == UiSizeDef::Auto && g.height == UiSizeDef::Auto;
    if g.clip && both_auto {
        push(UiDiagnosticSeverity::Warning, "inert_clip", format!(
            "{name}: clip: true has no effect while width and height are both Auto (the box grows to fit its children)"));
    }
    if both_auto && g.padding == 0.0 && !g.children.is_empty() && g.children.iter().all(UiNodeDef::absolute) {
        push(UiDiagnosticSeverity::Warning, "collapsed_group", format!(
            "{name}: every child is absolute: true and width/height are Auto, so the group collapses to a zero-size box (absolute children do not contribute to content size). Set a width/height"));
    }

    for (field, size, definite) in [
        ("width", g.width, match parent {
            UiParentBox::Window => true,
            UiParentBox::Panel { width, .. } => width,
            UiParentBox::Group { width, .. } => width != UiSizeDef::Auto,
        }),
        ("height", g.height, match parent {
            UiParentBox::Window => true,
            UiParentBox::Panel { height, .. } => height,
            UiParentBox::Group { height, .. } => height != UiSizeDef::Auto,
        }),
    ] {
        // An absolute child resolves percentages against the parent's final, already laid-out
        // box, so it works even under an Auto parent.
        if matches!(size, UiSizeDef::Percent(_)) && !definite && !g.absolute {
            let fix = if matches!(parent, UiParentBox::Panel { .. }) {
                format!("Set {field}: <number> on ui_panel: (a bare number, not Px(..))")
            } else {
                format!("Give the parent group a Px or Percent {field}")
            };
            push(UiDiagnosticSeverity::Warning, "percent_under_auto", format!(
                "{name}: {field}: Percent(..) is measured against the parent's {field}, which is Auto here (or a ui_panel: without {field}:), so it resolves against the parent's content size instead of a fixed box. {fix}"));
        }
    }
}

impl UiNodeDef {
    /// Child nodes laid out inside this node. This is the single place the walkers learn about
    /// nesting.
    pub fn children(&self) -> &[UiNodeDef] {
        match self {
            UiNodeDef::Group(d) => &d.children,
            _ => &[],
        }
    }
    pub fn id(&self) -> &str {
        match self {
            UiNodeDef::Button(d) => &d.id,
            UiNodeDef::IconButton(d) => &d.id,
            UiNodeDef::Label(d) => &d.id,
            UiNodeDef::Rect(d) => &d.id,
            UiNodeDef::StatBar(d) => &d.id,
            UiNodeDef::StatSpread(d) => &d.id,
            UiNodeDef::StatRadar(d) => &d.id,
            UiNodeDef::ActionBar(d) => &d.id,
            UiNodeDef::DialoguePanel(d) => &d.id,
            UiNodeDef::InventoryPanel(d) => &d.id,
            UiNodeDef::ShopPanel(d) => &d.id,
            UiNodeDef::ContainerPanel(d) => &d.id,
            UiNodeDef::Group(d) => &d.id,
        }
    }
    pub fn size(&self) -> (f32, f32) {
        match self {
            UiNodeDef::Button(d) => d.size,
            UiNodeDef::IconButton(d) => d.size,
            UiNodeDef::Label(d) => d.size,
            UiNodeDef::Rect(d) => d.size,
            UiNodeDef::StatBar(d) => d.size,
            UiNodeDef::StatSpread(d) => {
                let n = d.stats.len() as f32;
                let h = n * d.row_height + (n - 1.0).max(0.0) * d.row_gap;
                (d.label_width + d.bar_width, h)
            }
            UiNodeDef::StatRadar(d) => d.size,
            UiNodeDef::ActionBar(d) => {
                let n = d.slots.len() as f32;
                let w = n * d.slot_size + (n - 1.0).max(0.0) * d.slot_gap + 8.0;
                (w, d.slot_size + 8.0)
            }
            UiNodeDef::DialoguePanel(d) => d.size,
            UiNodeDef::InventoryPanel(d) => {
                let w = d.columns as f32 * (d.slot_size + d.slot_gap) + d.slot_gap + 16.0;
                // + 40 for header, + 28 for gold footer row
                let h = d.rows as f32 * (d.slot_size + d.slot_gap) + d.slot_gap + 68.0;
                (w, h)
            }
            UiNodeDef::ShopPanel(d) => d.size,
            UiNodeDef::ContainerPanel(d) => {
                let w = d.columns as f32 * (d.slot_size + d.slot_gap) + d.slot_gap + 16.0;
                let h = d.rows as f32 * (d.slot_size + d.slot_gap) + d.slot_gap + 72.0;
                (w, h)
            }
            // Unused for groups: the spawner overwrites width/height from `GroupDef` (which may be
            // `Auto`/`Percent`, not representable as a pixel tuple).
            UiNodeDef::Group(_) => (0.0, 0.0),
        }
    }
    pub fn position(&self) -> (f32, f32) {
        match self {
            UiNodeDef::Button(d) => d.position,
            UiNodeDef::IconButton(d) => d.position,
            UiNodeDef::Label(d) => d.position,
            UiNodeDef::Rect(d) => d.position,
            UiNodeDef::StatBar(d) => d.position,
            UiNodeDef::StatSpread(d) => d.position,
            UiNodeDef::StatRadar(d) => d.position,
            UiNodeDef::ActionBar(d) => d.position,
            UiNodeDef::DialoguePanel(d) => d.position,
            UiNodeDef::InventoryPanel(d) => d.position,
            UiNodeDef::ShopPanel(d) => d.position,
            UiNodeDef::ContainerPanel(d) => d.position,
            UiNodeDef::Group(d) => d.position,
        }
    }
    pub fn absolute(&self) -> bool {
        match self {
            UiNodeDef::Button(d) => d.absolute,
            UiNodeDef::IconButton(d) => d.absolute,
            UiNodeDef::Label(d) => d.absolute,
            UiNodeDef::Rect(d) => d.absolute,
            UiNodeDef::StatBar(d) => d.absolute,
            UiNodeDef::StatSpread(d) => d.absolute,
            UiNodeDef::StatRadar(d) => d.absolute,
            UiNodeDef::Group(d) => d.absolute,
            UiNodeDef::ActionBar(_) => true,
            UiNodeDef::DialoguePanel(_) => true,
            UiNodeDef::InventoryPanel(_) => true,
            UiNodeDef::ShopPanel(_) => true,
            UiNodeDef::ContainerPanel(_) => true,
        }
    }
    pub fn align(&self) -> UiTextAlign {
        match self {
            UiNodeDef::Button(d) => d.align,
            UiNodeDef::IconButton(_) => UiTextAlign::Center,
            UiNodeDef::Label(d) => d.align,
            UiNodeDef::Rect(_) => UiTextAlign::Center,
            UiNodeDef::StatBar(_) => UiTextAlign::Center,
            UiNodeDef::StatSpread(_) => UiTextAlign::Center,
            UiNodeDef::StatRadar(_) => UiTextAlign::Center,
            UiNodeDef::ActionBar(_) => UiTextAlign::Center,
            UiNodeDef::DialoguePanel(_) => UiTextAlign::Left,
            UiNodeDef::InventoryPanel(_) => UiTextAlign::Left,
            UiNodeDef::ShopPanel(_) => UiTextAlign::Left,
            UiNodeDef::ContainerPanel(_) => UiTextAlign::Left,
            // Unused for groups; kept only so the shared match stays exhaustive.
            UiNodeDef::Group(_) => UiTextAlign::Center,
        }
    }
}

/// An interactive button that emits a `UiEvent::ButtonPressed` trigger when clicked.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ButtonDef {
    pub id: String,
    pub text: String,
    /// Trigger string; `"ui."` prefix is stripped when firing (e.g. `"ui.dance"` → `"dance"`).
    #[serde(default)]
    pub action: String,
    /// Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    /// Width and height in pixels. Default: `(120.0, 32.0)`.
    #[serde(default = "default_ui_size")]
    pub size: (f32, f32),
    /// Background colour as linear RGBA (0.0–1.0). Default: dark grey.
    #[serde(default = "default_ui_dark_color")]
    pub color: (f32, f32, f32, f32),
    /// Horizontal text alignment. Default: `Center`.
    #[serde(default)]
    pub align: UiTextAlign,
    /// Inside `ui_panel:` or a `Group`: position this element absolutely, relative to that
    /// container's top-left corner using its `position` field, instead of flowing.
    #[serde(default)]
    pub absolute: bool,
    /// Font size in screen pixels. `size:` sets this button's layout box only — it does NOT
    /// scale the rendered text, so a `font_size`/`size:` mismatch is on the designer to catch.
    /// Bevy's default font is ~monospace: budget roughly `size.0 / (font_size * 0.6)` characters
    /// per line, and at least `font_size * 1.2` of `size.1` per line of text. See `clip` below —
    /// by default, text that doesn't fit its box overflows visibly rather than being hidden.
    #[serde(default = "default_button_font_size")]
    pub font_size: f32,
    /// When `true`, text that doesn't fit this button's box is clipped at the box edge instead
    /// of overflowing past it. Off by default — many shipped buttons/labels rely on overflow
    /// remaining visible (a multi-line hint that intentionally spills below a short backdrop),
    /// so this is opt-in, not a blanket safety net. When enabled, text is also top-anchored
    /// (instead of vertically centered) so a too-short box clips only the trailing/bottom
    /// content, not a jagged slice out of every line. Note Bevy clips inside the button's own
    /// 5px border, so the effective clip area is `size` shrunk by 10px in each dimension.
    #[serde(default)]
    pub clip: bool,
    /// `true` = this button only makes sense where the app can quit (give it to a button whose action runs `Quit`). The scene loader does
    /// not spawn it when the runner cannot quit (the browser build, `QuitSupport(false)`), so there is no dead button and no gap in the
    /// layout. Default `false`.
    #[serde(default)]
    pub requires_quit: bool,
}

fn default_button_font_size() -> f32 { 26.0 }

/// An interactive icon-only button that swaps between two catalog textures
/// based on a bound `GameVariables` key, and emits a `UiEvent::ButtonPressed`
/// trigger when clicked (same pipeline as `ButtonDef`).
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct IconButtonDef {
    pub id: String,
    /// Trigger string; `"ui."` prefix is stripped when firing (e.g. `"ui.toggle_mute"` → `"toggle_mute"`).
    #[serde(default)]
    pub action: String,
    /// Asset catalog texture key shown when `bind` resolves to `"true"`.
    pub icon_on: String,
    /// Asset catalog texture key shown when `bind` resolves to anything other than `"true"`
    /// (including when the key is absent from `GameVariables`).
    pub icon_off: String,
    /// `GameVariables` key holding `"true"`/`"false"`. Re-evaluated every frame.
    pub bind: String,
    /// Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    /// Width and height in pixels. Default: `(36.0, 36.0)`.
    #[serde(default = "default_icon_button_size")]
    pub size: (f32, f32),
    /// Inside `ui_panel:` or a `Group`: position this element absolutely, relative to that
    /// container's top-left corner using its `position` field, instead of flowing.
    #[serde(default)]
    pub absolute: bool,
    /// RGBA replacement color for the icon in its normal state (same convention as
    /// `ActionSlotDef.icon_color`: works cleanly on white/greyscale source art, since it's
    /// applied as a multiply tint). Omit to render the icon as-is (unmodified white).
    #[serde(default)]
    pub icon_color: Option<(f32, f32, f32, f32)>,
    /// RGBA replacement color shown at rest while `bind` resolves to `"true"` (i.e. `icon_on`
    /// is showing). Falls back to `icon_color` (or as-is, if that is also omitted) when unset —
    /// i.e. the active/inactive states look identical by default. Overridden by
    /// `hover_color`/`click_color` while the cursor is hovering/pressing.
    #[serde(default)]
    pub active_color: Option<(f32, f32, f32, f32)>,
    /// RGBA replacement color shown while the cursor hovers the button (not pressed).
    /// Falls back to `icon_color` (or as-is, if that is also omitted) when unset —
    /// i.e. no hover feedback by default.
    #[serde(default)]
    pub hover_color: Option<(f32, f32, f32, f32)>,
    /// RGBA replacement color shown while the button is pressed. Falls back to `icon_color`
    /// (or as-is, if that is also omitted) when unset — i.e. no click feedback by default.
    #[serde(default)]
    pub click_color: Option<(f32, f32, f32, f32)>,
    /// Pixel offset `(dx, dy)` of an optional drop-shadow copy of the icon, rendered behind
    /// the main icon. Positive `dx` shifts right, positive `dy` shifts down. Only used when
    /// `shadow_color` is set.
    #[serde(default = "default_icon_shadow_offset")]
    pub shadow_offset: (f32, f32),
    /// RGBA replacement color for the drop-shadow copy. Omit to disable the shadow entirely
    /// (no shadow child is spawned).
    #[serde(default)]
    pub shadow_color: Option<(f32, f32, f32, f32)>,
    /// `true` = this button only makes sense where the app can quit (give it to a button whose action runs `Quit`). The scene loader does
    /// not spawn it when the runner cannot quit (the browser build, `QuitSupport(false)`), so there is no dead button and no gap in the
    /// layout. Default `false`.
    #[serde(default)]
    pub requires_quit: bool,
}

/// Non-interactive text display. Can be data-bound to a `GameVariables` key.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct LabelDef {
    pub id: String,
    #[serde(default)]
    pub text: String,
    /// Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    /// Width and height in pixels. Default: `(120.0, 32.0)`.
    #[serde(default = "default_ui_size")]
    pub size: (f32, f32),
    /// Horizontal text alignment. Default: `Center`.
    #[serde(default)]
    pub align: UiTextAlign,
    /// Name of a `GameVariables` key. When set, the label text is replaced every
    /// frame with the variable's current value.
    #[serde(default)]
    pub bind: Option<String>,
    /// Template used with `bind`. `"{}"` is replaced by the variable value
    /// (e.g. `"Score: {}"`). Defaults to the raw value when omitted.
    #[serde(default)]
    pub format: Option<String>,
    /// Inside `ui_panel:` or a `Group`: position this element absolutely, relative to that
    /// container's top-left corner using its `position` field, instead of flowing.
    #[serde(default)]
    pub absolute: bool,
    /// Font size in screen pixels. `size:` sets this label's layout box only — it does NOT
    /// scale the rendered text, so a `font_size`/`size:` mismatch is on the designer to catch.
    /// Bevy's default font is ~monospace: budget roughly `size.0 / (font_size * 0.6)` characters
    /// per line, and at least `font_size * 1.2` of `size.1` per line of text. See `clip` below —
    /// by default, text that doesn't fit its box overflows visibly rather than being hidden.
    #[serde(default = "default_label_font_size")]
    pub font_size: f32,
    /// When `true`, text that doesn't fit this label's box is clipped at the box edge instead
    /// of overflowing past it. Off by default — many shipped labels rely on overflow remaining
    /// visible (e.g. a multi-line hint that intentionally spills below a short backdrop), so
    /// this is opt-in, not a blanket safety net. When enabled, text is also top-anchored
    /// (instead of vertically centered) so a too-short box clips only the trailing/bottom
    /// content, not a jagged slice out of every line.
    #[serde(default)]
    pub clip: bool,
}

fn default_label_font_size() -> f32 { 22.0 }

/// Per-axis size of a [`GroupDef`]. `Auto` sizes to content.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
pub enum UiSizeDef {
    #[default]
    Auto,
    /// Logical pixels.
    Px(f32),
    /// Percentage of the parent box (0.0-100.0).
    Percent(f32),
}

/// Main-axis direction of a [`GroupDef`]'s children. Default: `Row`.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlexDirectionDef {
    #[default]
    Row,
    Column,
    RowReverse,
    ColumnReverse,
}

/// Main-axis distribution. `Start`/`End` map to CSS `flex-start`/`flex-end` (they follow the
/// reversed directions). Distributing variants need a `Px`/`Percent` main-axis size to do anything.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum JustifyContentDef {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

/// Cross-axis alignment of a [`GroupDef`]'s children. `Start`/`End` map to CSS
/// `flex-start`/`flex-end`.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlignItemsDef {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FlexWrapDef {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

/// Nestable flexbox layout node. Holds its own `children`; groups nest arbitrarily (depth is
/// capped at [`MAX_UI_DEPTH`]). A pure layout wrapper: it never blocks pointer input.
/// See `planning/features/ui_flex_group.md`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct GroupDef {
    /// Optional: a pure layout wrapper needs no meaningful id. Ids that are set must be unique
    /// per scene across all nodes.
    #[serde(default)]
    pub id: String,
    pub children: Vec<UiNodeDef>,
    #[serde(default)]
    pub flex_direction: FlexDirectionDef,
    #[serde(default)]
    pub justify_content: JustifyContentDef,
    #[serde(default)]
    pub align_items: AlignItemsDef,
    #[serde(default)]
    pub flex_wrap: FlexWrapDef,
    /// Gap between children in pixels; sets both the row and column gap (like CSS `gap`).
    #[serde(default)]
    pub gap: f32,
    /// Inner padding on all four sides, in pixels.
    #[serde(default)]
    pub padding: f32,
    #[serde(default)]
    pub width: UiSizeDef,
    #[serde(default)]
    pub height: UiSizeDef,
    /// Background colour as sRGB RGBA (0.0-1.0). `None` = transparent (pure layout wrapper).
    #[serde(default)]
    pub background_color: Option<(f32, f32, f32, f32)>,
    /// Clip children to this box. Only meaningful when `width`/`height` are not both `Auto`.
    #[serde(default)]
    pub clip: bool,
    /// Top-left corner in pixels (screen for a top-level group, the parent's box otherwise).
    /// Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    #[serde(default)]
    pub absolute: bool,
}

/// Non-interactive coloured rectangle. Used for decorative backgrounds, dividers, and map tiles.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct RectDef {
    pub id: String,
    /// Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    /// Width and height in pixels. Default: `(120.0, 32.0)`.
    #[serde(default = "default_ui_size")]
    pub size: (f32, f32),
    /// Fill colour as linear RGBA (0.0–1.0). Default: dark grey.
    #[serde(default = "default_ui_dark_color")]
    pub color: (f32, f32, f32, f32),
    /// Inside `ui_panel:` or a `Group`: position this element absolutely, relative to that
    /// container's top-left corner using its `position` field, instead of flowing.
    #[serde(default)]
    pub absolute: bool,
}

#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
pub enum UiTextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// When present on a scene, UI elements are laid out in a centered panel box
/// instead of using absolute positioning.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct UiPanelDef {
    /// Background color of the panel box as RGBA (0.0–1.0). Default: near-black `(0.1, 0.1, 0.1, 0.95)`.
    #[serde(default = "default_panel_bg")]
    pub background_color: (f32, f32, f32, f32),
    /// Inner padding around panel contents in pixels.
    #[serde(default = "default_panel_padding")]
    pub padding: f32,
    /// Gap between child elements in pixels.
    #[serde(default = "default_panel_gap")]
    pub gap: f32,
    /// Optional fixed width of the panel in pixels. Auto-sized if omitted.
    #[serde(default)]
    pub width: Option<f32>,
    /// Optional fixed height of the panel in pixels. Auto-sized if omitted.
    /// Set this when the panel contains absolutely-positioned children (e.g. a map),
    /// so the panel has a known size to contain them.
    #[serde(default)]
    pub height: Option<f32>,
}

fn default_panel_bg() -> (f32, f32, f32, f32) { (0.1, 0.1, 0.1, 0.95) }
fn default_panel_padding() -> f32 { 20.0 }
fn default_panel_gap() -> f32 { 12.0 }
fn default_ui_size() -> (f32, f32) { (120.0, 32.0) }
fn default_icon_button_size() -> (f32, f32) { (36.0, 36.0) }
fn default_icon_shadow_offset() -> (f32, f32) { (-2.0, 2.0) }
fn default_ui_dark_color() -> (f32, f32, f32, f32) { (0.15, 0.15, 0.15, 1.0) }

/// A text annotation anchored to a 3-D world position.
/// The engine projects `translation` through the active Camera3d each frame
/// and repositions the label in Camera2d screen space, so it appears to float
/// above that world point at a fixed readable size regardless of camera distance.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct WorldLabelDef {
    pub id: String,
    pub text: String,
    /// 3-D world position the label tracks (typically above the object of interest).
    pub translation: (f32, f32, f32),
    /// Font size in screen pixels. Default: 18.
    #[serde(default = "default_wl_font_size")]
    pub font_size: f32,
    /// Label colour as linear RGBA (0.0–1.0). Default: near-white.
    #[serde(default = "default_wl_color")]
    pub color: (f32, f32, f32, f32),
    /// Per-label depth-scale override.
    /// `Some(false)` pins this label at its authored size regardless of the scene setting.
    /// `Some(true)` forces scaling on even if the scene has no `label_depth_scale` block.
    /// `None` (default) inherits the scene's `label_depth_scale` setting.
    #[serde(default)]
    pub depth_scale: Option<bool>,
}

/// Ground-ring decal configuration for the selected-target indicator.
/// The indicator is a flat, double-sided, unlit `StandardMaterial` quad (alpha blend)
/// that tracks the selected entity's XZ position each frame. Not parented to the target
/// so it doesn't inherit animation scale transforms.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct TargetIndicatorDef {
    /// Decal texture catalog key (from `assets.ron` `decals:` section).
    pub texture: String,
    /// Ring radius in metres (the quad is scaled to `radius * 2` in X and Z). Default: 1.0.
    #[serde(default = "default_indicator_radius")]
    pub radius: f32,
    /// RGBA tint applied to the decal texture. Default: cyan-white `(0.3, 0.8, 1.0, 0.75)`.
    #[serde(default = "default_indicator_color")]
    pub color: (f32, f32, f32, f32),
    /// Y lift above ground to avoid z-fighting. Default: 0.05.
    #[serde(default = "default_indicator_offset_y")]
    pub offset_y: f32,
    /// Named colour palette for `indicator_category` lookups on prefabs.
    /// Key = category string (e.g. `"enemy"`, `"ally"`, `"loot"`); value = RGBA tint.
    /// A prefab whose category key is absent falls through to `color`.
    #[serde(default)]
    pub named_colors: std::collections::HashMap<String, (f32, f32, f32, f32)>, // det: lookup-only
}

fn default_indicator_radius() -> f32 { 1.0 }
fn default_indicator_color() -> (f32, f32, f32, f32) { (1.0, 0.15, 0.15, 0.85) }
fn default_indicator_offset_y() -> f32 { 0.05 }

/// Per-viewport target HUD readout configuration for local co-op split-screen scenes. Spawned
/// automatically once per `SplitViewportSlot` camera (same pattern as the "P{n}" corner label,
/// see `capabilities/camera.rs`'s `target_hud_spawn_system`) — there is no per-widget placement
/// control beyond that, matching the corner label's own "no opt-out, no repositioning" precedent.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct TargetHudDef {
    /// Which of prefab/id/name to display. Default: `Full` (`"prefab_key id"`, matching the
    /// legacy `target_display` `GameVariables` format).
    #[serde(default)]
    pub show: TargetHudDisplay,
    /// Font size in screen pixels. Default: 16.0.
    #[serde(default = "default_target_hud_font_size")]
    pub font_size: f32,
    /// Text colour as sRGB RGBA (0.0-1.0). Default: near-white `(0.9, 0.9, 0.9, 1.0)`.
    #[serde(default = "default_target_hud_color")]
    pub color: (f32, f32, f32, f32),
}

/// Which part of the selected target's identity `TargetHudDef` shows.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TargetHudDisplay {
    /// `"prefab_key id"` — e.g. `"enemy_orc_melee orc_01"`. Matches the legacy
    /// `target_display` `GameVariables` format.
    #[default]
    Full,
    /// Prefab catalog key only — e.g. `"enemy_orc_melee"`.
    NameOnly,
    /// Per-instance spawn ID only — e.g. `"orc_01"`.
    IdOnly,
}

fn default_target_hud_font_size() -> f32 { 16.0 }
fn default_target_hud_color() -> (f32, f32, f32, f32) { (0.9, 0.9, 0.9, 1.0) }

/// Scene-level depth-scale configuration for all labels.
/// Labels shrink as camera distance increases; `font_size` is the size at `reference_distance`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct LabelDepthScaleDef {
    /// Camera distance at which labels render at their authored `font_size` (1:1).
    /// Labels further away shrink proportionally; labels closer stay at 1:1.
    #[serde(default = "default_label_ref_distance")]
    pub reference_distance: f32,
    /// Minimum scale floor as a fraction of `font_size` (0.0–1.0).
    /// `Some(0.3)` means labels never shrink below 30% of their authored size.
    /// `None` means no floor — labels scale toward zero at extreme distances.
    #[serde(default)]
    pub min_scale: Option<f32>,
}

/// `20.0` matches `entity_spawner::default_camera_config()`'s `max_radius` — the engine's own
/// fallback `Orbit` camera, used whenever a player prefab authors no `camera`/`camera_mode` at
/// all. A scene that adds `label_depth_scale: ()` with no custom camera config now lands at the
/// edge of that default camera's zoom-out range (scaling just starts to engage at max zoom-out)
/// instead of sitting entirely outside every typical camera range and never engaging at all — see
/// `planning/features/label_depth_scale_validation.md`.
pub(crate) fn default_label_ref_distance() -> f32 { 20.0 }

fn default_wl_font_size() -> f32 { 18.0 }
fn default_wl_color() -> (f32, f32, f32, f32) { (0.95, 0.95, 0.95, 1.0) }

// ─── Stat display ─────────────────────────────────────────────────────────────

/// Fill direction of a stat bar.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
pub enum BarOrientation {
    /// Fill left-to-right.
    #[default]
    Horizontal,
    /// Fill bottom-to-top.
    Vertical,
}

/// Row / column layout for a `StatSpread` panel.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
pub enum StatSpreadLayout {
    /// One labelled row per stat.
    #[default]
    Rows,
}

/// Optional fill-colour override when the stat crosses a threshold.
/// `above_percent` is in the range 0.0–1.0; the band with the highest value
/// that is still ≤ the current fill ratio is selected.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ColorBand {
    pub above_percent: f32,
    pub color: (f32, f32, f32, f32),
}

/// A horizontal (or vertical) bar that fills proportionally to `current / max`
/// for a named stat. Updated automatically each frame — no event wiring needed.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct StatBarDef {
    pub id: String,
    /// Key of the stat to display (matches a key in `stats.ron`).
    pub stat_key: String,
    #[serde(default)]
    pub orientation: BarOrientation,
    /// Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    /// Width and height in pixels. Default: `(200.0, 20.0)`.
    #[serde(default = "default_stat_bar_size")]
    pub size: (f32, f32),
    /// Colour of the filled portion. Default: red.
    #[serde(default = "default_bar_fill_color")]
    pub fill_color: (f32, f32, f32, f32),
    /// Colour of the unfilled portion behind the fill. Default: dark red.
    #[serde(default = "default_bar_bg_color")]
    pub background_color: (f32, f32, f32, f32),
    /// Show a `"current / max"` text overlay centred on the bar. Default: false.
    #[serde(default)]
    pub show_value: bool,
    /// Threshold-based colour bands. The highest `above_percent` ≤ the current
    /// fill ratio is chosen; when no band matches, `fill_color` is used.
    #[serde(default)]
    pub color_bands: Vec<ColorBand>,
    #[serde(default)]
    pub absolute: bool,
}

/// A panel listing multiple stats as labelled minibar rows.
/// Each row shows the stat name, a minibar fill, and optionally the numeric value.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct StatSpreadDef {
    pub id: String,
    /// Stat keys to display (each matches a key in `stats.ron`).
    pub stats: Vec<String>,
    #[serde(default)]
    pub layout: StatSpreadLayout,
    /// Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    /// Width of the stat-name label column in pixels. Default: 80.0.
    #[serde(default = "default_spread_label_width")]
    pub label_width: f32,
    /// Width of the minibar column in pixels. Default: 120.0.
    #[serde(default = "default_spread_bar_width")]
    pub bar_width: f32,
    /// Height of each row in pixels. Default: 22.0.
    #[serde(default = "default_spread_row_height")]
    pub row_height: f32,
    /// Vertical gap between rows in pixels. Default: 4.0.
    #[serde(default = "default_spread_row_gap")]
    pub row_gap: f32,
    /// Label text colour as linear RGBA. Default: near-white.
    #[serde(default = "default_wl_color")]
    pub label_color: (f32, f32, f32, f32),
    /// Fill colour for each minibar. Default: blue.
    #[serde(default = "default_spread_fill_color")]
    pub bar_fill_color: (f32, f32, f32, f32),
    /// Background colour behind each minibar fill. Default: dark blue.
    #[serde(default = "default_spread_bg_color")]
    pub bar_background_color: (f32, f32, f32, f32),
    /// Show `"current / max"` text after each minibar. Default: true.
    #[serde(default = "default_true")]
    pub show_values: bool,
    #[serde(default)]
    pub absolute: bool,
}

fn default_stat_bar_size() -> (f32, f32) { (200.0, 20.0) }
fn default_bar_fill_color() -> (f32, f32, f32, f32) { (0.85, 0.15, 0.15, 1.0) }
fn default_bar_bg_color() -> (f32, f32, f32, f32) { (0.25, 0.10, 0.10, 1.0) }
fn default_spread_label_width() -> f32 { 80.0 }
fn default_spread_bar_width() -> f32 { 120.0 }
fn default_spread_row_height() -> f32 { 22.0 }
fn default_spread_row_gap() -> f32 { 4.0 }
fn default_spread_fill_color() -> (f32, f32, f32, f32) { (0.3, 0.6, 1.0, 1.0) }
fn default_spread_bg_color() -> (f32, f32, f32, f32) { (0.1, 0.1, 0.25, 1.0) }

/// An N-sided (3–12) radar/spider chart that fills each axis proportionally
/// to a named stat's `current / max` ratio.  Updated automatically each frame
/// by `stat_radar_update_system` — no event wiring needed.
///
/// The grid and outer boundary are straight-edged polygons (no circles).
/// Labels for each axis are not rendered by the current implementation and are
/// planned as a follow-up (`stat_radar_labels` backlog item).
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct StatRadarDef {
    pub id: String,
    /// Stat keys to display, 3–12 entries (matches keys in `stats.ron`).
    pub stats: Vec<String>,
    /// Width and height of the bounding square in pixels. Default: `(240.0, 240.0)`.
    #[serde(default = "default_radar_size")]
    pub size: (f32, f32),
    /// Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that
    /// container's box, not the screen).
    #[serde(default)]
    pub position: (f32, f32),
    /// Number of concentric grid rings drawn inside the polygon. Default: 3.
    #[serde(default = "default_radar_grid_steps")]
    pub grid_steps: u32,
    /// Width of the polygon outline in pixels. Converted to UV fractions at spawn time
    /// using the smaller of `size.width` / `size.height`. Default: 2.0 px.
    #[serde(default = "default_radar_outline_width")]
    pub outline_width: f32,
    /// Fill colour as linear RGBA. Default: blue, 45 % opacity.
    #[serde(default = "default_radar_fill_color")]
    pub fill_color: (f32, f32, f32, f32),
    /// Polygon outline colour as linear RGBA. Default: bright blue, opaque.
    #[serde(default = "default_radar_outline_color")]
    pub outline_color: (f32, f32, f32, f32),
    /// Grid ring and spoke colour as linear RGBA. Default: grey, 45 % opacity.
    #[serde(default = "default_radar_grid_color")]
    pub grid_color: (f32, f32, f32, f32),
    /// Background colour inside the max circle as linear RGBA. Default: dark blue, 80 % opacity.
    #[serde(default = "default_radar_background_color")]
    pub background_color: (f32, f32, f32, f32),
    #[serde(default)]
    pub absolute: bool,
}

fn default_radar_size() -> (f32, f32) { (240.0, 240.0) }
fn default_radar_grid_steps() -> u32 { 3 }
fn default_radar_outline_width() -> f32 { 2.0 }
fn default_radar_fill_color() -> (f32, f32, f32, f32) { (0.35, 0.65, 1.0, 0.45) }
fn default_radar_outline_color() -> (f32, f32, f32, f32) { (0.55, 0.85, 1.0, 1.0) }
fn default_radar_grid_color() -> (f32, f32, f32, f32) { (0.40, 0.45, 0.55, 0.45) }
fn default_radar_background_color() -> (f32, f32, f32, f32) { (0.10, 0.12, 0.20, 0.80) }

// ─── Action bar ───────────────────────────────────────────────────────────────

/// A row of skill slots, each bound to any key name recognised by `InputMap::parse_key()`
/// (digits, letters, `F1`-`F12`, `Space`, `Escape`, `Tab`, arrows, etc. — see `ActionSlotDef.key`).
/// Pressing a slot's key fires its `do_actions` through the existing pipeline,
/// checks an optional cooldown, and deducts an optional stat cost.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ActionBarDef {
    pub id: String,
    /// Which seat this bar belongs to (`"p1"` to `"p4"`), matched against that player's seat.
    /// Omit it for the default single-shared-bar behavior: resolves against the primary
    /// player (p1, or a player with no seat at all). `seat: "p2"` scopes this bar's slots to the
    /// player in seat p2; a split-screen scene authors one `ActionBar` block per player, each
    /// positioned in that player's half and tagged with their seat. See
    /// `planning/features/per_player_split_screen_targeting.md` (Phase 2).
    #[serde(default)]
    pub seat: Option<crate::schema::seat::SeatRef>,
    /// Top-left corner in pixels (always absolute).
    #[serde(default)]
    pub position: (f32, f32),
    /// Width and height of each slot square in pixels. Default: 64.0.
    #[serde(default = "default_slot_size")]
    pub slot_size: f32,
    /// Pixel gap between slots. Default: 4.0.
    #[serde(default = "default_slot_gap")]
    pub slot_gap: f32,
    /// Background colour of the bar container as linear RGBA. Default: near-black, 70 % alpha.
    #[serde(default = "default_bar_bg")]
    pub background_color: (f32, f32, f32, f32),
    pub slots: Vec<ActionSlotDef>,
    /// Texture catalog key for the icon atlas sheet shared by all slots in this bar.
    /// When set, slots with `icon_index` show the corresponding cell from this atlas.
    #[serde(default)]
    pub icon_sheet: Option<String>,
    /// Columns in the icon atlas grid. Default: 4.
    #[serde(default = "default_icon_cols")]
    pub icon_cols: u32,
    /// Rows in the icon atlas grid. Default: 4.
    #[serde(default = "default_icon_rows")]
    pub icon_rows: u32,
    /// Pixel size of each square cell in the atlas. Default: 64.
    #[serde(default = "default_icon_cell_size")]
    pub icon_cell_size: u32,
}

/// One slot in an `ActionBar`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ActionSlotDef {
    /// Key that activates this slot. Accepts any name `InputMap::parse_key()` recognises:
    /// digits (`"1"`-`"9"`), bare letters (`"q"`/`"Q"`) or `"KeyQ"`-style names, function keys
    /// (`"F1"`-`"F12"`), `"Space"`, `"Escape"`, `"Tab"`, `"Enter"`, `"Backspace"`, `"Delete"`,
    /// arrow keys (`"ArrowUp"` etc). Not supported: mouse buttons, modifier chords (`"Shift+1"`) —
    /// an unrecognised key name logs a `warn!` at scene load and the slot never fires from the
    /// keyboard. (Clicking or tapping the slot itself always activates it too - that needs no
    /// binding and works on every slot.) This string is also the slot's identity: `CooldownMap`/`PendingIntentActions`
    /// keys and every emitted `action_bar.*:{key}` event use it verbatim, so rebinding a slot
    /// (changing `key`) also renames its event contract — update any `state_machine.ron` wired to
    /// the old key string. Gamepad buttons are a separate opt-in field, `gamepad_
    /// key` below — this field stays required and keyboard-only even for a gamepad-routed slot,
    /// and must still be scene-globally unique (see the cross-bar duplicate-key check) even
    /// though a gamepad-driven player may never actually press it.
    pub key: String,
    /// Optional gamepad button that also activates this slot, in addition to `key`. Accepts any
    /// name `InputMap::parse_gamepad_button()` recognises (`"South"`, `"East"`, `"North"`,
    /// `"West"`, `"LeftTrigger"`, etc. — see `docs/20_data_formats.md`'s gamepad button names
    /// table). Resolved against the slot's **owning player's own** controller (`ActionBarDef.
    /// seat` -> that player's own bound gamepad), never any connected pad — a
    /// gamepad is not shared hardware the way a keyboard is. An unparseable name logs a `warn!`
    /// naming the bar and slot at scene load; the slot then simply never fires from gamepad (its
    /// `key` binding, if any, is unaffected). Omit for a keyboard-only slot (default, preserves
    /// all existing behavior).
    #[serde(default)]
    pub gamepad_key: Option<String>,
    /// Optional mouse button that also activates this slot: `"Left"`, `"Right"` or `"Middle"`.
    /// Mirrors `gamepad_key`: `key` stays required and stays the slot's identity (events are
    /// `action_bar.*:{key}`), so a fire slot is e.g. `key: "1", mouse_button: "Left"` and the key is
    /// also a keyboard fallback. The mouse is shared hardware, so the press acts for the slot's own
    /// seat; it fires **only while the cursor is captured** (`CursorLockState.locked`, i.e.
    /// a first-person camera with `capture_cursor: true`), so a click on an in-game panel never also
    /// shoots and the click that captures the cursor is swallowed. One shot per press (semi-auto),
    /// bounded by `cooldown_secs`. An unrecognised name logs a `warn!` at scene load and `ironhold
    /// validate` reports it; the slot then never fires from the mouse.
    #[serde(default)]
    pub mouse_button: Option<String>,
    /// Per-slot texture catalog key override. When non-empty, overrides the bar's `icon_sheet`
    /// for this slot. Leave empty to use the bar-level `icon_sheet`.
    #[serde(default)]
    pub icon: String,
    /// Zero-based index into the icon atlas (row-major). `icon_sheet` on the bar must be set. Ignored on an `item:` slot without `icon:` (the item's own index is used).
    /// Row 0 = top row; index `col + row * icon_cols`. Default: 0.
    #[serde(default)]
    pub icon_index: u32,
    /// Linear RGBA replacement color for the icon. Replaces the icon's RGB with this color; texture alpha provides the shape. Omit to render the icon as-is.
    #[serde(default)]
    pub icon_color: Option<(f32, f32, f32, f32)>,
    /// Actions fired through the pipeline when the slot activates. Omit them on an `item:` slot (it fires `UseItem(item)`).
    #[serde(default)]
    pub do_actions: Vec<crate::schema::actions::Action>,
    /// An `items.ron` key: makes this an item slot. The slot shows the item's icon (resolved like the bag's: the item's `icon_sheet`,
    /// else the `InventoryPanel`'s sheet; set `icon:` to use your own picture instead) and the total number held over every stack
    /// (grey `0` and dimmed when none), and pressing it fires `UseItem(item)` through the usual intent path (`cooldown_secs`, `cost`,
    /// `intent.slot.*` all apply). With none in the bag the press emits `action_bar.no_item:{key}` instead: no cooldown, no cost.
    /// Do not combine with `do_actions` (`ironhold validate` errors; at load the item wins). The item needs a `use:` block.
    #[serde(default)]
    pub item: Option<String>,
    /// Makes this a slot the player fills from the bag (item system S6): with the bag open the player picks an item and puts it on the
    /// slot (menu row "Put on bar"), moves it to another assignable slot or removes it again; `AssignBarSlot` / `ClearBarSlot` do the
    /// same from a rule. It behaves like an `item:` slot while it holds an item (icon, bag count, dim, uses it) and shows a faint `+`
    /// when empty (pressing an empty one emits `action_bar.empty_slot:{key}`, no cooldown). `item:` next to `assignable: true` is the
    /// replaceable default. What the player assigned is kept across scenes (keyed by the bar's `id` and the slot's `key`) and lost on a
    /// page reload. Not with `do_actions` or an own `icon:` (`ironhold validate` errors).
    #[serde(default)]
    pub assignable: bool,
    /// Seconds before this slot can be used again. Omit for no cooldown.
    #[serde(default)]
    pub cooldown_secs: Option<f32>,
    /// Stat cost deducted at activation time. Activation is blocked if the stat is
    /// below `amount`; emits `action_bar.insufficient_resource:{key}` instead.
    #[serde(default)]
    pub cost: Option<SlotCost>,
    /// Optional tooltip label shown on hover (future use). Distinct from `key_hint` below —
    /// `label` is the ability/tooltip name (e.g. `"Heavy Strike"`); it does not affect the
    /// on-screen corner glyph.
    #[serde(default)]
    pub label: Option<String>,
    /// Overrides the on-screen corner key glyph. When omitted, the corner renders a pretty-print
    /// of `key` (the `"Key"` prefix stripped, so `"KeyQ"` -> `"Q"`; digits and `"F2"`-style names
    /// render as-is). Set this for a custom glyph/word (e.g. `key_hint: "Dash"`) instead of the
    /// raw key string. Distinct from `label` above.
    #[serde(default)]
    pub key_hint: Option<String>,
}

/// Stat cost for an `ActionSlotDef`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SlotCost {
    /// Key of the stat to check and deduct from (matches a key in `stats.ron`).
    pub stat: String,
    /// Amount to deduct. Activation is blocked if current value < amount.
    pub amount: f32,
}

fn default_slot_size() -> f32 { 64.0 }
fn default_slot_gap()  -> f32 { 4.0 }
fn default_bar_bg() -> (f32, f32, f32, f32) { (0.0, 0.0, 0.0, 0.70) }
fn default_icon_cols() -> u32 { 4 }
fn default_icon_rows() -> u32 { 4 }
fn default_icon_cell_size() -> u32 { 64 }

// ─── Dialogue panel ───────────────────────────────────────────────────────────

/// A data-driven dialogue panel that displays NPC conversation text and player choices.
/// Spawned as a UI element; visibility is managed at runtime by `dialogue_tick_system`.
/// Always uses absolute positioning. Start hidden by default (`initially_hidden: true`).
///
/// ```ron
/// DialoguePanel((
///     id: "npc_panel",
///     position: (16.0, 430.0),
///     size: (1200.0, 200.0),
/// ))
/// ```
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct DialoguePanelDef {
    pub id: String,
    /// Top-left corner in pixels (always absolute).
    pub position: (f32, f32),
    /// Width and height of the panel in pixels.
    pub size: (f32, f32),
    /// Panel background colour as linear RGBA. Default: near-black, 92 % alpha.
    #[serde(default = "default_dialogue_bg")]
    pub background_color: (f32, f32, f32, f32),
    /// Font size for the speaker name line. Default: 18.
    #[serde(default = "default_speaker_font_size")]
    pub speaker_font_size: f32,
    /// Font size for the body text. Default: 15.
    #[serde(default = "default_body_font_size")]
    pub body_font_size: f32,
    /// Font size for dynamically spawned choice buttons. Default: 13.
    #[serde(default = "default_choice_font_size")]
    pub choice_font_size: f32,
    /// When `true` (default) the panel starts invisible and is shown by the dialogue system.
    #[serde(default = "default_true_bool")]
    pub initially_hidden: bool,
}

fn default_dialogue_bg() -> (f32, f32, f32, f32) { (0.05, 0.05, 0.08, 0.92) }
fn default_speaker_font_size() -> f32 { 18.0 }
fn default_body_font_size() -> f32 { 15.0 }
fn default_choice_font_size() -> f32 { 13.0 }
fn default_true_bool() -> bool { true }

// ─── Inventory panel ──────────────────────────────────────────────────────────

/// A UI panel showing the player's inventory as a grid of item slots.
/// Managed at runtime by the inventory system; toggled via `OpenInventory`/`CloseInventory`.
/// Always uses absolute positioning. Starts hidden by default.
///
/// ```ron
/// InventoryPanel((
///     id: "inventory_panel",
///     position: (20.0, 20.0),
///     columns: 5,
///     rows: 4,
///     slot_size: 48.0,
/// ))
/// ```
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct InventoryPanelDef {
    pub id: String,
    /// Top-left corner in pixels (always absolute).
    pub position: (f32, f32),
    /// Number of slot columns. Default: 5.
    #[serde(default = "default_inv_columns")]
    pub columns: u32,
    /// Number of slot rows. Default: 4.
    #[serde(default = "default_inv_rows")]
    pub rows: u32,
    /// Size of each slot square in pixels. Default: 48.
    #[serde(default = "default_inv_slot_size")]
    pub slot_size: f32,
    /// Gap between slots in pixels. Default: 4.
    #[serde(default = "default_inv_slot_gap")]
    pub slot_gap: f32,
    /// Panel background colour as linear RGBA. Default: near-black, 90 % alpha.
    #[serde(default = "default_inv_bg")]
    pub background_color: (f32, f32, f32, f32),
    /// Font size for item name / count labels inside slots. Default: 11.
    #[serde(default = "default_inv_font_size")]
    pub font_size: f32,
    /// Catalog key for the icon atlas used to display item icons in slots.
    /// When set, each slot shows the icon at the item's `icon_index` from this sheet.
    #[serde(default)]
    pub icon_sheet: Option<String>,
    /// Number of columns in the icon atlas grid. Default: 11.
    #[serde(default = "default_inv_icon_cols")]
    pub icon_cols: u32,
    /// Number of rows in the icon atlas grid. Default: 11.
    #[serde(default = "default_inv_icon_rows")]
    pub icon_rows: u32,
    /// Pixel size of each square icon cell in the atlas. Default: 114.
    #[serde(default = "default_inv_icon_cell_size")]
    pub icon_cell_size: u32,
    /// When `true` (default) the panel starts hidden.
    #[serde(default = "default_true_bool")]
    pub initially_hidden: bool,
}

fn default_inv_columns() -> u32 { 5 }
fn default_inv_rows() -> u32 { 4 }
fn default_inv_slot_size() -> f32 { 48.0 }
fn default_inv_slot_gap() -> f32 { 4.0 }
fn default_inv_bg() -> (f32, f32, f32, f32) { (0.05, 0.05, 0.08, 0.90) }
fn default_inv_font_size() -> f32 { 11.0 }
fn default_inv_icon_cols() -> u32 { 8 }
fn default_inv_icon_rows() -> u32 { 8 }
fn default_inv_icon_cell_size() -> u32 { 64 }

// ─── Shop panel ───────────────────────────────────────────────────────────────

/// A UI panel showing a merchant's stock with buy/sell prices.
/// Populated dynamically by `Action::OpenShop(entity_id)`.
/// Always uses absolute positioning. Starts hidden by default.
///
/// ```ron
/// ShopPanel((
///     id: "shop_panel",
///     position: (500.0, 20.0),
///     size: (320.0, 400.0),
/// ))
/// ```
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ShopPanelDef {
    pub id: String,
    /// Top-left corner in pixels (always absolute).
    pub position: (f32, f32),
    /// Width and height of the panel in pixels. Default: (320.0, 400.0).
    #[serde(default = "default_shop_size")]
    pub size: (f32, f32),
    /// Panel background colour as linear RGBA. Default: near-black, 90 % alpha.
    #[serde(default = "default_inv_bg")]
    pub background_color: (f32, f32, f32, f32),
    /// Font size for shop item rows. Default: 13.
    #[serde(default = "default_shop_font_size")]
    pub font_size: f32,
    /// When `true` (default) the panel starts hidden.
    #[serde(default = "default_true_bool")]
    pub initially_hidden: bool,
}

fn default_shop_size() -> (f32, f32) { (320.0, 400.0) }
fn default_shop_font_size() -> f32 { 13.0 }

// ─── Container panel ──────────────────────────────────────────────────────────

/// A UI panel that shows a container entity's inventory (chest, crate, etc.).
/// Populated by `Action::OpenContainer(entity_id)`. Always absolute.
/// Starts hidden; shown by `OpenContainer`, hidden by `CloseContainer`.
/// Includes an embedded close button (`close_container`) and a take-all button
/// (`take_all_from_container`).
///
/// ```ron
/// ContainerPanel((
///     id: "chest_panel",
///     position: (230.0, 80.0),
///     columns: 3,
///     rows: 3,
///     slot_size: 52.0,
///     icon_sheet: "icons_items",
///     icon_cols: 8,
///     icon_rows: 8,
///     icon_cell_size: 64,
/// ))
/// ```
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct ContainerPanelDef {
    pub id: String,
    /// Top-left corner in pixels (always absolute).
    pub position: (f32, f32),
    /// Number of slot columns. Default: 3.
    #[serde(default = "default_container_columns")]
    pub columns: u32,
    /// Number of slot rows. Default: 3.
    #[serde(default = "default_container_rows")]
    pub rows: u32,
    /// Size of each slot square in pixels. Default: 52.
    #[serde(default = "default_inv_slot_size")]
    pub slot_size: f32,
    /// Gap between slots in pixels. Default: 4.
    #[serde(default = "default_inv_slot_gap")]
    pub slot_gap: f32,
    /// Panel background colour as linear RGBA. Default: near-black, 90 % alpha.
    #[serde(default = "default_inv_bg")]
    pub background_color: (f32, f32, f32, f32),
    /// Font size for item count labels inside slots. Default: 11.
    #[serde(default = "default_inv_font_size")]
    pub font_size: f32,
    /// Catalog key for the icon atlas used to display item icons in slots.
    #[serde(default)]
    pub icon_sheet: Option<String>,
    /// Number of columns in the icon atlas grid. Default: 8.
    #[serde(default = "default_inv_icon_cols")]
    pub icon_cols: u32,
    /// Number of rows in the icon atlas grid. Default: 8.
    #[serde(default = "default_inv_icon_rows")]
    pub icon_rows: u32,
    /// Pixel size of each square icon cell in the atlas. Default: 64.
    #[serde(default = "default_inv_icon_cell_size")]
    pub icon_cell_size: u32,
}

fn default_container_columns() -> u32 { 3 }
fn default_container_rows() -> u32 { 3 }

// ─── Nameplate system ─────────────────────────────────────────────────────────

/// Which entities receive a nameplate when `show_nameplates: true`.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
pub enum NameplateFactionFilter {
    /// Only entities with `NpcAgent` (hostile NPCs). Default.
    #[default]
    HostileOnly,
    /// Entities without `NpcAgent` (friendly, props, player).
    FriendlyOnly,
    /// All entities tagged for nameplates.
    All,
}

/// One pixel stat bar row in the nameplate widget.
/// Only rendered when the entity has the named stat in its `StatMap`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct NameplateBarDef {
    /// Stat key. `{self}` is substituted with the entity's spawn ID at spawn time.
    pub stat_key: String,
    /// Filled portion colour as sRGB RGBA.
    pub fill_color: (f32, f32, f32, f32),
    /// Background / track colour as sRGB RGBA.
    pub bg_color: (f32, f32, f32, f32),
}

/// Scene-wide nameplate display configuration. Authored in `GameSceneV2.nameplate_options`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct NameplateOptionsDef {
    /// Which entities receive a nameplate (when not overridden per-prefab). Default: `HostileOnly`.
    /// Governs NPCs/props only — the player's own nameplate is controlled independently by
    /// `show_player_nameplate` and never subject to this filter.
    #[serde(default)]
    pub faction_filter: NameplateFactionFilter,
    /// Whether the player's own nameplate is shown, independent of `show_nameplates` (which
    /// governs NPCs/props via `faction_filter`). Default: `false`, matching genre convention
    /// (most 3rd-person RPGs hide your own nameplate — it only occludes your own character).
    /// A per-prefab `nameplate: Some(true)`/`Some(false)` override on the player prefab still
    /// wins over this default, same as for any other entity.
    #[serde(default)]
    pub show_player_nameplate: bool,
    /// Maximum camera distance (world units) at which nameplates remain visible. Default: 20.0.
    #[serde(default = "default_nameplate_max_distance")]
    pub max_distance: f32,
    /// World-space offset from entity origin to the nameplate anchor. Default: `(0.0, 2.4, 0.0)`.
    #[serde(default = "default_nameplate_offset")]
    pub offset: (f32, f32, f32),
    /// Font size of the name line in screen pixels. Default: 14.0.
    #[serde(default = "default_nameplate_font_size")]
    pub name_font_size: f32,
    /// Name text colour as sRGB RGBA. Default: near-white.
    #[serde(default = "default_wl_color")]
    pub name_color: (f32, f32, f32, f32),
    /// Render a drop shadow behind the name text. Default: true.
    #[serde(default = "default_true")]
    pub text_shadow: bool,
    /// Pixel stat bars rendered below the name, in declaration order.
    /// Each bar only appears when the entity has the named stat in its `StatMap`.
    #[serde(default)]
    pub stat_bars: Vec<NameplateBarDef>,
    /// Width of each stat bar in screen pixels. Default: 100.0.
    #[serde(default = "default_nameplate_bar_width")]
    pub bar_width: f32,
    /// Height of each stat bar in screen pixels. Default: 6.0.
    #[serde(default = "default_nameplate_bar_height")]
    pub bar_height: f32,
    /// Vertical gap between bars in screen pixels. Default: 9.0.
    #[serde(default = "default_nameplate_bar_spacing")]
    pub bar_spacing: f32,
}

fn default_nameplate_max_distance() -> f32 { 20.0 }
fn default_nameplate_offset() -> (f32, f32, f32) { (0.0, 2.4, 0.0) }
fn default_nameplate_font_size() -> f32 { 14.0 }
fn default_nameplate_bar_width() -> f32 { 100.0 }
fn default_nameplate_bar_height() -> f32 { 6.0 }
fn default_nameplate_bar_spacing() -> f32 { 9.0 }
