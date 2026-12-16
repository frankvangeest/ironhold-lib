use bevy::prelude::*;
use std::collections::HashMap;
use serde::{
    Serialize,
    Deserialize,
};

use crate::schema::actions::Action;

#[derive(Clone, Eq, PartialEq, Debug, Hash, Default, States)]
pub enum AppState {
    #[default]
    Bootstrap,
    LoadingProject,
    LoadingScene,
    InGame,
    /// A required load failed (the project file or a catalog the project names): the engine's error screen is up.
    /// Terminal unless something leaves it. Entered only through `report_load_failure`
    /// (`runtime/scene_manager/load_failure.rs`).
    LoadFailed,
}

/// A standalone `.ron` asset that holds per-model transform corrections.
#[derive(Deserialize, Asset, TypePath, Debug, Clone)]
pub struct ModelFixesAsset {
    pub schema_version: u32,
    #[serde(default)]
    pub model_fixes: HashMap<String, TransformFix>, // det: order-independent
}

impl ModelFixesAsset {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version < 1 || self.schema_version > 2 {
            return Err(format!(
                "Unsupported ModelFixesAsset schema_version {} (expected 1 or 2)",
                self.schema_version
            ));
        }
        Ok(())
    }
}

/// A standalone `.ron` asset holding a finite-state machine definition (schema v1).
/// The project's logic file, and the schema of every behavior file.
/// Referenced via `state_machine_path` in the project config.
#[derive(Deserialize, Asset, TypePath, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct StateMachineAsset {
    pub schema_version: u32,
    /// The logic state the machine starts in before any transitions fire.
    /// Defaults to empty string. `validate()` rejects empty only when `states` is non-empty:
    /// "if you declare states, name the starting one".
    #[serde(default)]
    pub initial_state: String,
    /// Named states with entry/exit actions and in-state event bindings.
    #[serde(default)]
    pub states: Vec<FsmState>,
    /// State-change transitions triggered by events.
    #[serde(default)]
    pub transitions: Vec<FsmTransition>,
    /// Event bindings that fire from any state without changing state.
    #[serde(default)]
    pub global_on: Vec<FsmEventBinding>,
}

impl StateMachineAsset {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "Unsupported StateMachineAsset schema_version {} (expected 1)",
                self.schema_version
            ));
        }
        if self.initial_state.is_empty() && !self.states.is_empty() {
            return Err("StateMachineAsset initial_state must not be empty when states are declared".to_string());
        }
        let mut state_names = std::collections::HashSet::new(); // det: lookup-only
        for state in &self.states {
            if state.name.is_empty() {
                return Err("FSM state has empty name".to_string());
            }
            if !state_names.insert(state.name.as_str()) {
                return Err(format!("Duplicate FSM state name: \"{}\"", state.name));
            }
        }
        if !self.states.is_empty() && !state_names.contains(self.initial_state.as_str()) {
            return Err(format!(
                "StateMachineAsset initial_state \"{}\" not found in states list",
                self.initial_state
            ));
        }
        for transition in &self.transitions {
            if !state_names.contains(transition.to.as_str()) {
                return Err(format!(
                    "FSM transition to \"{}\" references unknown state",
                    transition.to
                ));
            }
            if let Some(ref from) = transition.from {
                if !state_names.contains(from.as_str()) {
                    return Err(format!(
                        "FSM transition from \"{}\" references unknown state",
                        from
                    ));
                }
            }
        }
        Ok(())
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct FsmState {
    pub name: String,
    /// Actions queued automatically when entering this state.
    #[serde(default)]
    pub entry_actions: Vec<Action>,
    /// Actions queued automatically when leaving this state.
    #[serde(default)]
    pub exit_actions: Vec<Action>,
    /// In-state event bindings; fire while in this state without changing state.
    #[serde(default)]
    pub on: Vec<FsmEventBinding>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct FsmTransition {
    /// Source state name. Omit (or `None`) to match any current state.
    #[serde(default)]
    pub from: Option<String>,
    /// Event string that triggers this transition (e.g. `"ui.button_pressed:start_game"`).
    pub on: String,
    /// Target state after the transition fires.
    pub to: String,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct FsmEventBinding {
    pub event: String,
    pub do_actions: Vec<Action>,
}

#[derive(Deserialize, Asset, TypePath, Debug, Clone, Resource, Default)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    pub schema_version: u32,
    pub initial_scene: String,

    /// Path to an external `logic/state_machine.ron` file (FSM workflow).
    /// Referenced via `state_machine_path` in the project config.
    #[serde(default)]
    pub state_machine_path: Option<String>,

    /// Path to this project's `backend.ron` (online features: sign-in, leaderboards, ...). No convention-path fallback: if
    /// unset the project runs fully offline and the online actions answer `backend.offline`. Example: `"backend.ron"`.
    /// See `planning/features/backend_abstraction.md`.
    #[serde(default)]
    pub backend_path: Option<String>,

    // V1: inline per-model transform corrections
    #[serde(default)]
    pub model_fixes: HashMap<String, TransformFix>, // det: order-independent
    // V1/V2: path to external overrides/model_fixes.ron
    #[serde(default)]
    pub model_fixes_path: Option<String>,

    // V2 metadata (stored, not yet used by the runtime)
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,

    /// Path to an `assets.ron` file defining this project's asset catalog (models, effects,
    /// audio, decals, materials, textures). No convention-path fallback: if unset, no asset
    /// catalog loads for this project at all. Example: `"assets.ron"`.
    #[serde(default)]
    pub asset_catalog: Option<String>,
    /// Path to a `prefabs/prefabs.ron` file defining this project's prefab catalog. No
    /// convention-path fallback: if unset, no prefab catalog loads for this project at all.
    /// Example: `"prefabs/prefabs.ron"`.
    #[serde(default)]
    pub prefab_catalog: Option<String>,

    #[serde(default)]
    pub global_environment: Option<EnvironmentMapConfig>,

    /// Global key → event trigger mappings, applied regardless of which scene is active.
    /// Key names use the same string format as InputMap (e.g. "Escape", "Tab", "F1").
    /// The value is the trigger name fired as `ui.button_pressed:<trigger>`.
    /// Example: `{ "Escape": "toggle_pause" }` fires `ui.button_pressed:toggle_pause` on Escape.
    #[serde(default)]
    pub global_key_bindings: HashMap<String, String>, // det: order-independent

    /// Global gamepad button → event trigger mappings, applied regardless of which scene is
    /// active. Button names use the same format as `InputMap`'s `gamepad_*` fields (e.g.
    /// "South", "Start", "DPadUp" — see `InputMap::parse_gamepad_button`). The value is the
    /// trigger name fired as `ui.button_pressed:<trigger>`. **Named `unclaimed` deliberately,
    /// unlike `global_key_bindings` — this is NOT a general gamepad analogue of that field.** A
    /// match only ever fires on a gamepad not currently assigned to any live player (including a
    /// player whose seed is about to resolve to it, even before their binding is written this
    /// exact frame) — an already-joined player's own button presses never reach this map, no
    /// matter what trigger name is bound here. Intended for join-style triggers (a new player
    /// pressing a button to enter the game) — see the "Local co-op hot join" docs. For an
    /// already-joined player's own in-game gamepad actions, use that player's own `InputMap`
    /// fields (`gamepad_jump`/`gamepad_run`/`gamepad_interact`/`gamepad_target_next`) instead.
    #[serde(default)]
    pub global_unclaimed_gamepad_bindings: HashMap<String, String>, // det: order-independent

    /// Global gamepad button -> event trigger mappings that fire **only for a gamepad a live player
    /// already owns** (the mirror image of `global_unclaimed_gamepad_bindings`). Button names use the
    /// same format (`InputMap::parse_gamepad_button`, e.g. "Start"); the value fires as
    /// `ui.button_pressed:<trigger>`. This is how a joined gamepad player reaches a pause menu:
    /// `global_claimed_gamepad_bindings: { "Start": "toggle_pause" }`. A pad is claimed or unclaimed
    /// each frame, never both, so "Start = join" on a free pad (`global_unclaimed_gamepad_bindings`) and
    /// "Start = toggle_pause" on a joined pad never conflict. Each trigger is emitted **at most once
    /// per frame across all pads** (two players pressing Start in the same frame must not toggle
    /// twice). It never takes part in hot join and keeps working while the game is paused. Avoid
    /// buttons a player's own `InputMap` or action-bar slots already use. See
    /// `planning/features/real_pause.md`.
    #[serde(default)]
    pub global_claimed_gamepad_bindings: std::collections::BTreeMap<String, String>,

    /// Default base color applied to every `kind: "primitive"` prefab that does not
    /// specify its own `primitive.color`. Expressed as linear sRGB (r, g, b) in the
    /// 0.0–1.0 range. When absent, the engine falls back to a neutral grey (0.7, 0.7, 0.7).
    #[serde(default)]
    pub primitive_default_color: Option<(f32, f32, f32)>,

    /// Path to a `stats.ron` file that defines named stats (health, mana, etc.).
    /// Optional: when absent, the stat system is inactive for this project.
    /// Example: `"stats/stats.ron"`.
    #[serde(default)]
    pub stats_path: Option<String>,

    /// Path to an `items/items.ron` file that defines the item catalog for this project.
    /// Optional: when absent, the inventory system has no items.
    /// Example: `"items/items.ron"`.
    #[serde(default)]
    pub items_path: Option<String>,

    /// Size of the player's bag: `( max_slots: 20 )` (default 20, range 1-256). One bag shared by every player in local co-op.
    /// Make it equal to your `InventoryPanel`'s `columns * rows`; `ironhold validate` checks this. Slots the bag does not have
    /// are drawn faded and cannot be used. Not a prefab's `inventory:` field (that is a container's own inventory).
    #[serde(default)]
    pub player_inventory: PlayerInventoryDef,

    /// The keys and the controller of each seat, one entry per seat: `seat_inputs: [(seat: "p1", target_next: "KeyT"), (seat: "p2", forward: "ArrowUp", ..)]`.
    /// A player takes them from the entry of the seat it sits in, whichever prefab it is. A key left out is the engine default (the same default for every seat,
    /// so an extra seat writes its own `run` and `target_next`); `gamepad:` counts controllers from 1 and defaults to the seat number. Seat p1 without an
    /// entry takes the defaults; a seat p2 to p4 that is used needs an entry (`ironhold validate`: `seat_unconfigured`). Two entries for one seat are a parse error.
    #[serde(default, deserialize_with = "crate::schema::player::deserialize_seat_inputs")]
    pub seat_inputs: Vec<crate::schema::player::SeatInputsDef>,

    /// Visual style for floating damage/heal popups shown by `Action::ShowDamagePopup`.
    /// Omit to use the built-in defaults (22 px font, 1.2 s duration, 1.5 m/s rise).
    #[serde(default)]
    pub damage_popup_style: Option<DamagePopupStyle>,

    /// Project-level audio settings. Omit to use defaults (`max_volume: 1.0, mute_on_start: false`).
    #[serde(default)]
    pub audio: AudioConfig,

    /// Caps `Time<Virtual>::max_delta` — the largest delta the *whole* virtual clock reports for
    /// a single frame, in seconds (default 0.25s / ~16 ticks at this engine's 64Hz
    /// `FIXED_TICK_RATE`). This is not `FixedUpdate`-only: it also clamps `Time::delta_secs()` as
    /// seen by ordinary `Update`-schedule systems (camera smoothing, animation blending), so a
    /// very small value visibly slows down more than physics catch-up. `capabilities::motion`
    /// itself now runs in `FixedUpdate` (`deterministic_fixed_timestep` v1), so it's bounded by
    /// this cap via the tick budget rather than a direct `delta_secs()` read. Omit to use Bevy's
    /// default.
    ///
    /// A stall longer than this cap (a slow asset load, a GC pause, a shader-pipeline-compile
    /// hitch) does not make the recovery frame run more ticks than this allows — the game falls
    /// further behind real time instead (graceful slow-motion), rather than one very expensive
    /// catch-up frame. Lower this for a tighter worst-case per-frame cost at the price of
    /// entering visible slow-motion sooner on smaller stalls; raise it to tolerate bigger stalls
    /// before slow-motion becomes visible, at the price of a larger worst-case single-frame
    /// catch-up cost. Typical values: `0.1`–`0.25` for a responsive feel, up to `0.5` to ride out
    /// bigger hitches before showing slow-motion.
    ///
    /// Deliberately **not** the same kind of knob as the physics tick rate itself
    /// (`FIXED_TICK_RATE`, not RON-authorable — see `capabilities/physics.rs`): changing this
    /// cannot desync any tick-derived gameplay constant (`jump_air_grace_ticks()`,
    /// `coyote_ticks()`), since `dt` per tick never changes — it only changes how many ticks a
    /// single frame is allowed to run to catch up. See
    /// `planning/investigations/fixed_timestep_max_delta.md` for the measurement behind this.
    ///
    /// Must be at least two fixed-tick periods (`2.0 / FIXED_TICK_RATE`, ~0.03s at 64Hz) —
    /// `ProjectConfig::validate()` rejects anything smaller, since below that floor the game runs
    /// in **permanent**, silent slow-motion on every frame (not just after a stall), for no
    /// visible reason in the RON file.
    #[serde(default)]
    pub max_frame_delta_secs: Option<f32>,

    /// Optional reference-resolution UI scale. Author the UI at `reference` and the engine scales
    /// every fixed-pixel UI value and text size by `window / reference` (snapped down, clamped), so
    /// the same layout stays usable on a bigger monitor, a tablet or a phone. Omit the block to
    /// leave UI scale at exactly 1.0 (every existing project). Presentation only. Documented in
    /// `docs/20_data_formats.md` ("Responsive UI").
    #[serde(default)]
    pub ui_scale: Option<UiScaleConfig>,
}

/// Which window axis(es) decide the UI scale. Written unquoted in RON: `fit: Fit`.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiScaleFit {
    /// The whole reference rectangle fits in the window: `min(window_w / ref_w, window_h / ref_h)`.
    #[default]
    Fit,
    /// Match the reference width: `window_w / ref_w`.
    FitWidth,
    /// Match the reference height: `window_h / ref_h`.
    FitHeight,
}

/// `ProjectConfig.ui_scale`: scale the UI against a reference resolution.
///
/// ```ron
/// ui_scale: (
///     reference: (1280.0, 720.0),   // required: the resolution the UI is authored at
///     fit: Fit,                     // Fit (default) | FitWidth | FitHeight
///     min_scale: 0.5,               // default 0.5
///     max_scale: 2.0,               // default 2.0
///     snap: 0.25,                   // default 0.25; 0.0 disables snapping
/// ),
/// ```
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct UiScaleConfig {
    /// `(width, height)` the UI was authored at; both must be > 0 and finite.
    pub reference: (f32, f32),
    #[serde(default)]
    pub fit: UiScaleFit,
    /// Lowest scale ever applied. Below this the UI overflows the window (the engine logs one
    /// warning when the floor starts raising the scale). Default 0.5.
    #[serde(default = "default_ui_min_scale")]
    pub min_scale: f32,
    /// Highest scale ever applied. Default 2.0.
    #[serde(default = "default_ui_max_scale")]
    pub max_scale: f32,
    /// The scale is snapped **down** to a multiple of this (bounds blurry text and glyph-atlas
    /// variants). `0.0` disables snapping. Default 0.25.
    #[serde(default = "default_ui_snap")]
    pub snap: f32,
}

/// Smallest `ui_scale.min_scale` that validates (see `UiScaleConfig::validate`).
pub const MIN_UI_SCALE_FLOOR: f32 = 0.05;

fn default_ui_min_scale() -> f32 { 0.5 }
fn default_ui_max_scale() -> f32 { 2.0 }
fn default_ui_snap() -> f32 { 0.25 }

impl UiScaleConfig {
    /// Every invariant, each message naming the field and the fix. Shared by the runtime
    /// (`ProjectConfig::validate()` at load) and `ironhold validate`.
    pub fn validate(&self) -> Result<(), String> {
        let (w, h) = self.reference;
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
            return Err(format!(
                "ui_scale.reference must be two positive, finite numbers (the resolution the UI is authored at, e.g. (1280.0, 720.0)), got ({w}, {h})"
            ));
        }
        // 0.05 floor: a smaller scale would divide viewport pixels by ~0 in the UI-unit conversions
        // (`Val::Px(inf)`) and shrink the UI to nothing; nothing legible exists below it anyway.
        if !(self.min_scale.is_finite() && self.min_scale >= MIN_UI_SCALE_FLOOR) {
            return Err(format!(
                "ui_scale.min_scale must be a finite number of at least {MIN_UI_SCALE_FLOOR} (a smaller UI is unreadable), got {}",
                self.min_scale
            ));
        }
        if !(self.max_scale.is_finite() && self.max_scale > 0.0) {
            return Err(format!("ui_scale.max_scale must be a positive, finite number, got {}", self.max_scale));
        }
        if self.min_scale > self.max_scale {
            return Err(format!(
                "ui_scale.min_scale ({}) > ui_scale.max_scale ({}): swap them",
                self.min_scale, self.max_scale
            ));
        }
        if !(self.snap.is_finite() && self.snap >= 0.0) {
            return Err(format!(
                "ui_scale.snap must be 0.0 (no snapping) or a positive step such as 0.25, got {}",
                self.snap
            ));
        }
        if self.snap > self.max_scale {
            return Err(format!(
                "ui_scale.snap ({}) is larger than ui_scale.max_scale ({}): the scale could only ever be min_scale or max_scale; use a smaller step such as 0.25",
                self.snap, self.max_scale
            ));
        }
        Ok(())
    }
}

/// Slots the player's bag has when `player_inventory` is not set in the project config.
pub const DEFAULT_PLAYER_SLOTS: usize = 20;
/// Largest bag a project may ask for (a sanity cap: a bag this big has no UI).
pub const MAX_PLAYER_SLOTS: usize = 256;

fn default_player_slots() -> usize { DEFAULT_PLAYER_SLOTS }

/// The player's bag, set in the `.project.ron` (`player_inventory: ( max_slots: 12 )`). One bag shared by every local player.
/// Not the same as a prefab's `inventory:` field, which is a container's own inventory.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlayerInventoryDef {
    /// Number of slots in the bag, 1 to 256. Default: 20 (the default 5x4 `InventoryPanel`).
    #[serde(default = "default_player_slots")]
    pub max_slots: usize,
}

// Written by hand, never derived: a derived default would be 0 slots.
impl Default for PlayerInventoryDef {
    fn default() -> Self { Self { max_slots: DEFAULT_PLAYER_SLOTS } }
}

impl PlayerInventoryDef {
    /// The slot count the runtime uses: `max_slots` clamped to `1..=MAX_PLAYER_SLOTS` (`validate()` reports a value outside it).
    pub fn effective_slots(&self) -> usize { self.max_slots.clamp(1, MAX_PLAYER_SLOTS) }
}

/// Floor for `ProjectConfig::max_frame_delta_secs`: two fixed-tick periods. Below this, the cap
/// clamps ordinary healthy frames (not just stall recovery), producing permanent slow-motion with
/// no visible cause in the RON file — see that field's doc comment. Also comfortably above the
/// ~5e-10s threshold where `Duration::from_secs_f32` rounds to `Duration::ZERO`, which Bevy's own
/// `Time::<Virtual>::set_max_delta` refuses (panics on `Duration::ZERO`).
pub const MIN_MAX_FRAME_DELTA_SECS: f32 = 2.0 / crate::capabilities::physics::FIXED_TICK_RATE;

/// Ceiling for `ProjectConfig::max_frame_delta_secs`. Comfortably below the ~1.8e19s point where
/// `Duration::from_secs_f32` overflows and panics, and far past any value a real stall-recovery
/// tuning decision would ever use — anything this large exists only to catch authoring mistakes
/// (e.g. a stray extra zero) before they reach the panic-prone conversion at runtime.
pub const MAX_MAX_FRAME_DELTA_SECS: f32 = 60.0;

/// Project-level audio configuration. All fields have data-driven defaults so existing projects
/// that omit the `audio:` block behave identically to `max_volume: 1.0, mute_on_start: false`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct AudioConfig {
    /// Master volume ceiling for this project (0.0–1.0). Effective `GlobalVolume` is
    /// `active_fraction * max_volume` when unmuted. Default: 1.0.
    #[serde(default = "default_max_volume")]
    pub max_volume: f32,
    /// Start the project muted. Default: false.
    #[serde(default)]
    pub mute_on_start: bool,
}

impl Default for AudioConfig {
    fn default() -> Self { Self { max_volume: default_max_volume(), mute_on_start: false } }
}

fn default_max_volume() -> f32 { 1.0 }

/// Visual style for `Action::ShowDamagePopup` popups. Set once per project in `.project.ron`.
/// All fields are optional — omit any to use the built-in default shown in the comment.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct DamagePopupStyle {
    /// Font size in screen pixels. Default: 22.0.
    #[serde(default = "default_popup_font_size")]
    pub font_size: f32,
    /// Seconds the popup is visible before fading out completely. Default: 1.2.
    #[serde(default = "default_popup_duration")]
    pub duration_secs: f32,
    /// Metres per second the popup rises. Default: 1.5.
    #[serde(default = "default_popup_rise_speed")]
    pub rise_speed: f32,
    /// World-space offset from the entity origin where the popup spawns. Default: `(0.0, 1.2, 0.0)`.
    /// Increase Y for tall entities (bosses) so the label appears above the head.
    #[serde(default = "default_popup_spawn_offset")]
    pub spawn_offset: (f32, f32, f32),
    /// Colour for negative amounts (damage). Linear RGBA. Default: red `(0.95, 0.25, 0.20, 1.0)`.
    #[serde(default = "default_popup_damage_color")]
    pub damage_color: (f32, f32, f32, f32),
    /// Colour for positive amounts (healing). Linear RGBA. Default: green `(0.20, 0.90, 0.20, 1.0)`.
    #[serde(default = "default_popup_heal_color")]
    pub heal_color: (f32, f32, f32, f32),
}

impl Default for DamagePopupStyle {
    fn default() -> Self {
        Self {
            font_size: default_popup_font_size(),
            duration_secs: default_popup_duration(),
            rise_speed: default_popup_rise_speed(),
            spawn_offset: default_popup_spawn_offset(),
            damage_color: default_popup_damage_color(),
            heal_color: default_popup_heal_color(),
        }
    }
}

fn default_popup_font_size() -> f32 { 22.0 }
fn default_popup_duration() -> f32 { 1.2 }
fn default_popup_rise_speed() -> f32 { 1.5 }
fn default_popup_spawn_offset() -> (f32, f32, f32) { (0.0, 1.2, 0.0) }
fn default_popup_damage_color() -> (f32, f32, f32, f32) { (0.95, 0.25, 0.20, 1.0) }
fn default_popup_heal_color() -> (f32, f32, f32, f32) { (0.20, 0.90, 0.20, 1.0) }

#[derive(Resource)]
pub struct ProjectConfigHandle(pub Handle<ProjectConfig>);


impl ProjectConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version < 1 || self.schema_version > 3 {
            return Err(format!(
                "Unsupported ProjectConfig schema_version {} (expected 1, 2, or 3)",
                self.schema_version
            ));
        }
        if let Some(secs) = self.max_frame_delta_secs {
            if !(secs >= MIN_MAX_FRAME_DELTA_SECS && secs <= MAX_MAX_FRAME_DELTA_SECS) {
                return Err(format!(
                    "max_frame_delta_secs must be between {MIN_MAX_FRAME_DELTA_SECS} (two fixed \
                     ticks — anything smaller runs the whole game in permanent slow-motion) and \
                     {MAX_MAX_FRAME_DELTA_SECS} seconds, got {secs}"
                ));
            }
        }
        if let Some(ui_scale) = &self.ui_scale {
            ui_scale.validate()?;
        }
        let slots = self.player_inventory.max_slots;
        if !(1..=MAX_PLAYER_SLOTS).contains(&slots) {
            return Err(format!(
                "player_inventory.max_slots must be between 1 and {MAX_PLAYER_SLOTS}, got {slots} (the game would use {})",
                self.player_inventory.effective_slots()
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformFix {
    #[serde(default)]
    pub pivot_offset: (f32, f32, f32),
    #[serde(default)]
    pub rotation_deg: (f32, f32, f32),
    #[serde(default = "one_vec3")]
    pub scale: (f32, f32, f32),
}

fn one_vec3() -> (f32, f32, f32) { (1.0, 1.0, 1.0) }

impl Default for TransformFix {
    fn default() -> Self {
        Self { pivot_offset: (0.0, 0.0, 0.0), rotation_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0) }
    }
}

// ─── Environment map ──────────────────────────────────────────────────────────

fn default_env_map_intensity() -> f32 { 1.0 }

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentMapConfig {
    #[serde(default)]
    pub diffuse_path: Option<String>,
    #[serde(default)]
    pub specular_path: Option<String>,
    #[serde(default = "default_env_map_intensity")]
    pub intensity: f32,
    #[serde(default)]
    pub fallback: Option<GeneratedEnvironmentMapLight>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct GeneratedEnvironmentMapLight {
    pub top_color: (f32, f32, f32),
    pub bottom_color: (f32, f32, f32),
}
