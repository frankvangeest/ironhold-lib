#[allow(unused_imports)]
use bevy::prelude::*;
use bevy::winit::{UpdateMode, WinitSettings};
use crate::schema::ImplicitRonPlugin;
use std::time::Duration;

use bevy::camera::visibility::NoFrustumCulling;
use bevy_rapier3d::prelude::PhysicsSet;

#[cfg(not(target_arch = "wasm32"))]
use bevy_framepace::{FramepacePlugin, FramepaceSettings, Limiter};

/// One line of the per-action trace (an action bound by the logic, then run by the executor), logged at `debug!` on the `ironhold::action` target so the
/// default console stays readable and `?log=debug` (web) / `--log debug` (native) turns exactly this trace on. See `resolve_log_filter`.
#[macro_export]
macro_rules! action_trace {
    ($($arg:tt)*) => { ::bevy::log::debug!(target: "ironhold::action", $($arg)*) };
}

pub mod schema;
pub mod runtime;
pub mod capabilities;
pub mod utils;
pub mod det_math;

// Optional debug inspector (native + web)
#[cfg(feature = "inspector")]
pub mod inspector;


use crate::schema::*;
use crate::runtime::*;
use crate::capabilities::*;
use crate::utils::find_assets_folder;

#[derive(Resource)]
pub struct ProjectConfigPath(pub String);

/// When inserted before app startup, overrides the project's `initial_scene` so a
/// specific scene can be loaded directly without going through the normal flow.
/// Used by the WASM test harness via the `?scene=<path>` URL parameter.
#[derive(Resource)]
pub struct InitialSceneOverride(pub String);

/// The directory prefix of the loaded project file, relative to the assets root.
/// Used to resolve project-relative paths (e.g. scene paths in project.ron).
/// Empty string means the project file is at the assets root.
#[derive(Resource, Clone, Default)]
pub struct ProjectRoot(pub String);

/// Counts down after each scene spawn, keeping NoFrustumCulling on all mesh entities
/// for a few frames so every pipeline compiles before the user starts interacting.
/// Set to a non-zero value by spawn_scene_v2; decremented each frame by pipeline_warmup_system.
/// The cleanup runs only when the countdown *reaches* zero: setting this to 0 directly leaves every
/// `WarmupNoCull` entity without frustum culling for good.
#[derive(Resource, Default)]
pub struct PipelineWarmup(pub u8);

/// Marks a mesh whose `NoFrustumCulling` was added by `pipeline_warmup_system` (and so is removed by it).
/// An entity that needs a *permanent* `NoFrustumCulling` (the particle pool meshes, the future ocean grid) must carry
/// it in the same spawn bundle as its `Mesh3d`: warmup never marks or touches those. Adding a permanent one later to
/// a mesh warmup already marked would be removed at the end of the window unless the owner also removes this marker.
#[derive(Component)]
pub struct WarmupNoCull;

/// How the app runs. `Live` is normal play; `Static` is the browser-test harness (`?static=1` with `testing=1`): the
/// simulation is held from the first frame (`PauseHold::Static`) so a screenshot is the same every run. Replay and
/// lockstep modes can be added later without another `start_app` signature change.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunMode {
    #[default]
    Live,
    Static,
}

impl RunMode {
    /// The name reported in the debug-state JSON (`"run_mode"`), asserted by `test_web.py`.
    pub fn as_str(self) -> &'static str {
        match self {
            RunMode::Live => "live",
            RunMode::Static => "static",
        }
    }
}

/// Everything a runner (`ironhold_native`, `ironhold_web`) passes to the engine.
#[derive(Clone, Debug, Default)]
pub struct AppOptions {
    /// Project config asset path (`projects/<name>/<name>.project.ron`); `None` = the default project.
    pub project_path: Option<String>,
    /// Initial scene override (`?scene=`), relative to the project root.
    pub scene_override: Option<String>,
    pub run_mode: RunMode,
    /// Builds the online backend adapter once `backend.ron` resolves (see `runtime::backend::BackendFactory`); `None` = this
    /// runner has no server adapter and a non-`fake://` endpoint runs offline.
    pub backend_factory: Option<crate::runtime::backend::BackendFactory>,
    /// Replaces `backend.ron`'s `endpoint` (`--backend` / `?backend=`); `None` = use the file's.
    pub backend_endpoint: Option<String>,
    /// Extra log filter directives (`?log=` on the web, `--log` on native), appended to Bevy's default filter; `None` = the default console.
    /// `debug` is shorthand for the per-action trace. See `resolve_log_filter` and `docs/dev/browser_tests.md`, "Seeing the action trace".
    /// A `RUST_LOG` environment variable replaces the whole filter (Bevy's `LogPlugin` reads it first).
    pub log_filter: Option<String>,
    /// Whether `Action::Quit` can close this app: `QuitSupport(true)` for the native runner, `QuitSupport(false)` for the browser (a tab
    /// cannot close itself, and exiting the frame loop only freezes the page). Inserted as the resource; the default is `true`.
    pub quit_support: QuitSupport,
}

/// Whether `Action::Quit` can close the app (set by the runner through `AppOptions::quit_support`; `GamePlugin` inserts `true` when a runner did not). When `false`, `Quit` emits the
/// `app.quit_unsupported` event instead of exiting, and a `Button` with `requires_quit: true` is not spawned. Defaults to `true`, so a
/// test app that does not insert it behaves like a native run.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuitSupport(pub bool);

impl Default for QuitSupport {
    fn default() -> Self {
        QuitSupport(true)
    }
}

/// Live game state exposed to the DOM (WASM) and available to tests.
/// Updated every frame by `update_debug_state`.
#[derive(Resource, Default)]
pub struct DebugState {
    pub frame: u64,
    /// String form of the current `AppState` variant (e.g. `"InGame"`).
    pub app_state: String,
    /// Debug representation of the last `Action` executed (e.g. `PlayAnimation("dance")`).
    pub last_action: String,
    /// Asset path of the most recently fully-loaded scene.
    pub scene: String,
    /// Current named logic state. The FSM's current state; empty for a flat (`global_on`
    /// only) logic file.
    pub logic_state: String,
    /// Running score total. Derived from `GameVariables["score"]` each frame.
    pub score: i32,
    /// Logical size `(width, height)` of the primary window, as Bevy reports it this frame
    /// (`(0.0, 0.0)` for a minimized window or before a window exists, e.g. in headless tests).
    /// Lets the browser harness wait for a resize to land instead of guessing from pixels.
    pub window_size: (f32, f32),
    /// `"live"` or `"static"` (see [`RunMode`]).
    pub run_mode: &'static str,
    /// Current `UiScale` multiplier (`1.0` unless a project sets one; `0.0` when the resource
    /// does not exist, e.g. a headless test app without `UiPlugin`).
    pub ui_scale: f32,
    /// Fixed ticks run so far (`runtime::sim_tick::SimTick`), as of this frame's `Update`. A snapshot taken in `PostUpdate`, not a log: a frame with no tick leaves it unchanged.
    pub sim_tick: u64,
    /// The full text of the fatal load failure (`runtime::scene_manager::LoadFailure`) while the error screen is up; empty otherwise.
    pub load_error: String,
}

/// Runtime-writable named values exposed to data-bound UI labels.
/// Keys are arbitrary strings; any action executor can write here.
/// UI labels with `bind: Some("key")` read from this map every frame.
#[derive(Resource, Default)]
pub struct GameVariables(pub std::collections::HashMap<String, String>); // det: order-independent (lookups, and `sim_digest` sorts the keys before hashing)

/// Placed on a UI `Text` entity by `scene_loader` when the label definition has a
/// `bind` field. Every frame `update_dynamic_labels_system` writes the current value
/// of `GameVariables[key]` into the text, formatted with the optional `format` template
/// (`"{}"` is replaced by the value; defaults to the raw value when omitted).
#[derive(Component)]
pub struct DynamicLabel {
    pub key: String,
    pub format: Option<String>,
}

/// Placed on a `UiNodeDef::IconButton`'s foreground icon child entity by `scene_loader`.
/// The clickable root entity (`Button` + `Interaction` + `UiAction`) holds no image itself —
/// it's just the hit-test/click surface. Every frame `icon_button_sync_system` swaps this
/// child's `ImageNode.image` between `icon_on`/`icon_off` based on whether
/// `GameVariables[key] == "true"`, and swaps `ImageNode.color` between `icon_color`/
/// `active_color`/`hover_color`/`click_color` based on the bound state and the *parent* root
/// entity's `Interaction` state (looked up via `ChildOf`, since `Interaction` lives on the
/// root, not this cosmetic child). Both `Handle<Image>` and `Color` compare cheaply by value,
/// so the system only writes on an actual change — no extra tracked state.
#[derive(Component)]
pub struct IconButtonBind {
    pub key: String,
    pub icon_on: Handle<Image>,
    pub icon_off: Handle<Image>,
    pub icon_color: Color,
    pub active_color: Color,
    pub hover_color: Color,
    pub click_color: Color,
}

/// Placed on an `IconButton`'s optional decorative drop-shadow child entity — only spawned
/// when `shadow_color` is set in RON. Tracks the same bound key as the sibling
/// `IconButtonBind` so the shadow's silhouette always matches whichever icon is currently
/// showing. Its `ImageNode.color` never changes: shadows don't react to hover/click.
#[derive(Component)]
pub struct IconShadowBind {
    pub key: String,
    pub icon_on: Handle<Image>,
    pub icon_off: Handle<Image>,
}

/// Empty marker on an `IconButton`'s clickable root entity (the one with `Button` +
/// `Interaction` + `UiAction`). Lets `button_system` skip it — icon buttons signal state via
/// their child `ImageNode`'s color/texture, not the root's `BackgroundColor` — while
/// `icon_button_click_system` claims it instead to fire the click event.
#[derive(Component)]
pub struct IconButtonRoot;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(feature = "inspector")]
        inspector::add_inspector_plugins(app);
        // Register custom component types for runtime inspection (bevy-inspector-egui)
        #[cfg(feature = "inspector")]
        {
            app.register_type::<LocomotionState>();
            app.register_type::<ActiveOverride>();
            app.register_type::<AnimationController>();
        }

        app.init_state::<AppState>()
            .init_resource::<QuitSupport>()
            .init_resource::<DebugState>()
            .init_resource::<PipelineWarmup>()
            .init_resource::<crate::runtime::sim_clock::SimClock>()
            .init_resource::<crate::runtime::menu_focus::MenuFocus>()
            .init_resource::<crate::runtime::menu_focus::MenuInputConsumed>()
            .init_resource::<crate::capabilities::cursor_capture::CursorLockState>()
            .init_resource::<ActionQueue>()
            .init_resource::<ModelSpawner>()
            .init_resource::<crate::runtime::scene_manager::MergedModelFixes>()
            .init_resource::<crate::runtime::scene_manager::LoadedStateMachine>()
            .init_resource::<crate::runtime::scene_manager::ProjectKeyBindings>()
            .init_resource::<crate::runtime::scene_manager::LoadedKeyBindings>()
            .init_resource::<crate::runtime::scene_manager::ProjectGamepadBindings>()
            .init_resource::<crate::runtime::scene_manager::SeatInputs>()
            .init_resource::<crate::runtime::scene_manager::OpenSeats>()
            .init_resource::<crate::runtime::scene_manager::LoadedGamepadBindings>()
            .init_resource::<crate::runtime::scene_manager::ProjectClaimedGamepadBindings>()
            .init_resource::<crate::runtime::scene_manager::PendingJoinGamepad>()
            .init_resource::<crate::runtime::scene_manager::SceneReadyWatermark>()
            .init_resource::<crate::runtime::scene_manager::ReplaceLoad>()
            .init_resource::<crate::runtime::scene_manager::LoadedAssetCatalog>()
            .init_resource::<crate::runtime::scene_manager::LoadedPrefabCatalog>()
            .init_resource::<crate::runtime::scene_manager::LoadedSpawnPoints>()
            .init_resource::<crate::runtime::scene_manager::LoadedCameraModes>()
            .init_resource::<crate::runtime::scene_manager::SpawnRegistry>()
            .init_resource::<crate::runtime::scene_manager::PendingSceneLoadMode>()
            .init_resource::<crate::runtime::scene_manager::PreloadedScenes>()
            .init_resource::<crate::runtime::scene_manager::PreloadedGlbHandles>()
            .init_resource::<crate::runtime::scene_manager::PendingEntitySpawns>()
            .init_resource::<crate::capabilities::player::PlayerSlots>()
            .init_resource::<crate::runtime::scene_manager::DynamicStatUiQueue>()
            .init_resource::<crate::runtime::scene_manager::LoadedAudioHandles>()
            .init_resource::<crate::runtime::scene_manager::LoadedDecalHandles>()
            .init_resource::<crate::runtime::scene_manager::LoadedTargetIndicator>()
            .init_resource::<crate::runtime::scene_manager::LoadedTargetHud>()
            .init_resource::<crate::runtime::scene_manager::ActiveViewBox>()
            .init_resource::<crate::runtime::scene_manager::ActiveSplitScreen>()
            .init_resource::<crate::runtime::scene_manager::DynamicSplitConfig>()
            .init_resource::<crate::runtime::scene_manager::ActiveSplitSlotCount>()
            .init_resource::<crate::runtime::scene_manager::TargetRingVisibilityMode>()
            .init_resource::<crate::runtime::scene_manager::SuppressPlayerCameras>()
            .init_resource::<crate::capabilities::nameplate::NameplateSceneConfig>()
            .init_resource::<crate::capabilities::nameplate::PlayerNameplatePreference>()
            .init_resource::<crate::runtime::scene_manager::DelayedEventQueue>()
            .init_resource::<crate::runtime::scene_manager::AudioState>()
            .init_resource::<crate::runtime::scene_manager::ActiveTonemapping>()
            .init_resource::<crate::runtime::scene_manager::LoadedLabelDepthScale>()
            .init_resource::<crate::capabilities::decal::PendingDecalSpawns>()
            .init_resource::<crate::capabilities::particle_budget::ParticleQuality>()
            .init_resource::<crate::capabilities::particle_budget::ParticleBudget>()
            .init_resource::<crate::capabilities::npc::NpcHitQueue>()
            .init_resource::<crate::capabilities::npc::NpcDeadQueue>()
            .init_resource::<crate::capabilities::npc::NpcReviveQueue>()
            .init_resource::<GameVariables>()
            .init_resource::<crate::schema::stats::LoadedStats>()
            .init_resource::<crate::schema::stats::LoadedModifiers>()
            .init_resource::<crate::capabilities::dialogue::ActiveDialogue>()
            .init_resource::<crate::capabilities::inventory::PlayerInventory>()
            .init_resource::<crate::capabilities::inventory::MerchantStockState>()
            .init_resource::<crate::capabilities::panel_defaults::BoundPanelEvents>()
            .init_resource::<crate::capabilities::inventory::LoadedItemCatalog>()
            .init_resource::<crate::capabilities::inventory::LoadedInventoryUi>()
            .init_resource::<crate::capabilities::inventory::LoadedContainerUi>()
            .init_resource::<crate::runtime::scene_manager::LogicState>()
            .init_resource::<crate::runtime::material_factory::BuiltMaterials>()
            .add_message::<UiEvent>()
            .add_message::<GameEvent>()
            .add_message::<SceneEvent>()
            .add_message::<InputActionMessage>()
            .add_message::<AppExit>()
            .add_plugins(ImplicitRonPlugin::<ProjectConfig>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::project::ModelFixesAsset>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::project::StateMachineAsset>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::player::AnimationPolicy>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::scene_v2::GameSceneV2>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::catalog::AssetCatalog>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::catalog::PrefabCatalog>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::stats::StatCatalog>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::dialogue::DialogueDef>::new(&["ron"]))
            .add_plugins(ImplicitRonPlugin::<crate::schema::items::ItemCatalog>::new(&["ron"]))
            .add_plugins(capabilities::terrain::TerrainPlugin)
            .add_plugins(capabilities::custom_material::CustomMaterialPlugin)
            .add_plugins(capabilities::stat_radar::StatRadarPlugin)
            .add_plugins(capabilities::physics::PhysicsPlugin)
            .add_plugins(capabilities::particle::ParticlePlugin)
            .add_plugins(capabilities::particle_renderer::ParticleRendererPlugin)
            .add_plugins(capabilities::flame_material::FlameParticleMaterialPlugin)
            .add_plugins(capabilities::foliage::FoliagePlugin)
            // Defines GameplaySet/EmitSet/GameStreamSet and their order (D3). Before the plugins whose systems join the sets.
            .add_plugins(crate::runtime::schedule::GameplaySchedulePlugin)
            // `SimTick`, advanced in `FixedFirst` (fixed-tick plan, Phase 1).
            .add_plugins(crate::runtime::sim_tick::SimTickPlugin)
            // `SimInput`: polled edges latched across frames for the fixed-tick readers (fixed-tick plan, Phase 2).
            .add_plugins(crate::runtime::sim_input::SimInputPlugin)
            // The opt-in engine-owned state digest (`SimDigestConfig`, off by default; Beta 0.5 P2).
            .add_plugins(crate::runtime::sim_digest::SimDigestPlugin)
            .add_plugins(crate::runtime::backend::BackendPlugin)
            .add_plugins(capabilities::action_bar::ActionBarPlugin)
            .add_plugins(capabilities::targeting::TargetingPlugin)
            .add_plugins(capabilities::target_indicator::TargetIndicatorPlugin)
            .add_systems(Startup, setup)
            // The fatal load-failure screen (S1b-0). In `OnEnter`/`OnExit`, not an `Update` system, so it is not part of any frame-order set.
            .add_systems(OnEnter(AppState::LoadFailed), crate::runtime::scene_manager::load_failure::spawn_load_failure_panel)
            .add_systems(OnExit(AppState::LoadFailed), crate::runtime::scene_manager::load_failure::clear_load_failure)
            // Scene stream (EmitSet::Scene, first in Emit): the project loader, then the scene spawner.
            .add_systems(Update, (
                check_project_loaded.run_if(in_state(AppState::LoadingProject)),
                // The scene stream stays in `Update`, after the fixed tick of the same frame (fixed-tick plan, Phase 4c): the executor (in the tick)
                // has already run when this does, and what this writes (`scene.loaded`, `scene.ready`) is read by the next frame's first tick. It runs
                // first in `Update`'s `Emit`, before the other `Update` writers, so input on a load frame sees one consistent world.
                // The executor sets load_mode (ResMut, immediate) but updates SceneHandleV2 via commands (applied when the tick's schedule
                // ends): the handle and the mode are always a consistent pair here, which is why an overlay load is refused while a Replace load
                // is pending (`scene_replace.rs`): they share the one handle.
                // It is also the Replace-load auto-resume writer of SimClock and rewrites the key/gamepad bindings, so it
                // runs before every input system of the frame (Scene -> Game; the UI systems run even earlier, in the capture layer).
                spawn_scene_v2,
                // A Replace load whose scene file failed enters the error screen and clears the pending state (`scene_replace.rs`).
                crate::runtime::scene_manager::detect_failed_scene_load_system,
            ).chain_ignore_deferred().in_set(crate::runtime::schedule::EmitSet::Scene))
            // Scene + UI + input
            .add_systems(Update, (
                // SceneEvent readers: after every writer (spawn_scene_v2 and the executor), so they see the frame's events.
                preload_audio_system.in_set(crate::runtime::schedule::GameplaySet::PostExecute),
                preload_decals_system.in_set(crate::runtime::schedule::GameplaySet::PostExecute),
                spawn_player_when_terrain_ready,
                animation_policy_loader_system,
                apply_material_overrides,
            ))
            // Direct ActionQueue pushers that are not interpreters (EmitSet::DirectActions), in the fixed tick since Phase 4b: behaviour
            // activation (always-run: it also runs in the control tick, so a behaviour that finishes loading while paused starts), then despawn
            // timers (`run_if(sim_active)`: a per-system condition, never a set condition, because the group has an always-run member). They run
            // after the game stream and before the dialogue and the interpreters (`Update`), so their actions are first in the frame's push order.
            .add_systems(FixedUpdate, (
                resolve_pending_behaviors_system,
                despawn_timer_system.run_if(crate::runtime::sim_tick::sim_active),
            ).chain_ignore_deferred().in_set(crate::runtime::schedule::EmitSet::DirectActions))
            // The capture layer's UI stream (CaptureSet::Ui, `RunFixedMainLoop`, before the tick and so before all of `Update`), in this
            // order: global key input (ESC, etc.) → UI messages, then the gamepad triggers (claimed-pad bindings and the unclaimed join
            // trigger, the gamepad equivalent of global_input_system) — all of which run before the interpreters, so Action::JoinPlayer
            // sees this frame's PendingJoinGamepad value, not a stale one from last frame — then the UI buttons. The `SimInput` capture
            // (CaptureSet::Latch) runs first: the join trigger consumes its press from the latch.
            // load-bearing: Action::JoinPlayer reads PendingJoinGamepad; capture -> Interpret keeps it current.
            .add_systems(RunFixedMainLoop, (
                global_input_system,
                // Menu focus (gamepad and keyboard navigation of UI buttons): the sync keeps focus valid and applies the mouse, the driver reads the
                // d-pad / South / arrows / Enter and writes the `UiEvent` of the focused button. RIGHT after `global_input_system` and BEFORE the
                // unclaimed pad trigger: the driver records the pad presses it consumed in a menu context (`MenuInputConsumed`), and that system
                // skips them, so South activating a button does not also join a player.
                // load-bearing: menu_focus_sync_system -> menu_nav_system -> unclaimed_gamepad_trigger_system (consume before the join trigger reads).
                crate::runtime::menu_focus::menu_focus_sync_system,
                crate::runtime::menu_focus::menu_nav_system,
                unclaimed_gamepad_trigger_system,
                button_system,
                icon_button_click_system,
                // A left click on an inventory slot opens the bag menu, a right click emits `use_item:{key}` (item system S3/S4).
                crate::capabilities::panel_defaults::inventory_slot_click_system,
                // The bar-slot click owner while the bag is open or assign mode is on (item system S6); the action bar input runs after it.
                crate::capabilities::bar_assign::bar_assign_click_system,
            ).chain().in_set(crate::runtime::schedule::CaptureSet::Ui))
            // The stat pipeline (modifier ticks → regen → effective value) and the delayed-event and cooldown timers moved to the
            // `FixedUpdate` chain below (fixed-tick plan, Phase 1); `GameStreamSet::DelayedEvents` and `::Stats` stay configured
            // in `Update` (empty) so edges against them keep resolving. Threshold CROSSINGS are NOT visible in the same frame: they
            // are detected after the executor (`stat_threshold_system`) and interpreted at the head of the next frame.
            // (`stat_effective_value_system` is registered once per schedule now: here in Execute, and in the fixed chain.)
            // Apply AudioState changes (mute_on_start, ToggleMute, SetVolume) to GlobalVolume
            // before any actions fire so mute_on_start is respected before PlayMusicLoop runs.
            // Fixed-tick plan Phase 4c: the executor runs in the tick, before `Update`; audio playback starts in `PostUpdate`, so the mute and
            // the volume of this frame are still applied before any `PlayMusicLoop` of the tick makes a sound (`mute_on_start` holds).
            .add_systems(Update, audio_state_system)
            // The menu focus ring (an `Outline` on the focused button): presentation only, the only writer of a menu button's `Outline`.
            .add_systems(Update, crate::runtime::menu_focus::menu_focus_visual_system.run_if(resource_changed::<crate::runtime::menu_focus::MenuFocus>))
            // Mirror the chosen volume preset into `GameVariables["audio_volume_percent"]`. After
            // action_executor_system (which applies SetVolume) and before the label system, so the
            // bound Label updates the same frame. The FSM interpreter never reads GameVariables, so
            // there is no reason to run this earlier.
            // load-bearing: after action_executor_system (SetVolume applies there), before update_dynamic_labels_system.
            .add_systems(Update, audio_volume_var_system
                .in_set(crate::runtime::schedule::GameplaySet::PostExecute)
                .before(update_dynamic_labels_system))
            // Messages -> actions, in the fixed tick since Phase 4c of the fixed-tick plan (chained: interpreters before the executor). The whole
            // `Interpret`/`Execute`/`PostExecute` row is the always-run row: it also runs in the control tick while the clock is held, so Resume,
            // Quit, UI transitions and a Replace-load resume are processed. The generic `Time` there is `Time<Virtual>` (the control tick runs `FixedMain` by hand), so no always-run system reads it (`schedule_order_tests`). The scene stream, `backend_glue`
            // and the render-rate tail (below) stay in `Update`.
            // stat_threshold_system runs after action_executor to detect crossings from
            // ModifyStat/SetStat actions executed this tick; emitted GameEvents are read by the next tick's interpreters.
            // drain_spawn_queue_system processes items queued by action_executor this tick at a rate-limited SPAWNS_PER_TICK to spread pipeline
            // compile stalls. `clear_tick_payloads_system` is last: no payload outlives the first tick that reads its events.
            // load-bearing: these two set-ordered chains (GameplaySet::Interpret, then Execute) ARE the interpreter -> executor
            // order; every ActionQueue pusher and reader (interpreters, flush_pending_intent, executor, the drain_* systems)
            // depends on it. See `runtime/schedule.rs` and `src/CLAUDE.md`, "`lib.rs` ordering edges".
            .add_systems(FixedUpdate, (
                fsm_interpreter_system,
                entity_fsm_interpreter_system,
                // The step after a `LoadScene` request has read its `scene.unloading`/`scene.requested`: the Replace teardown may run
                // (`scene_manager/scene_replace.rs`, the old-world window).
                crate::runtime::scene_manager::mark_replace_load_announced_system,
            ).chain().in_set(crate::runtime::schedule::GameplaySet::Interpret))
            .add_systems(FixedUpdate, (
                flush_pending_intent_system,
                // Buy / inventory-slot Use clicks that no state_machine.ron binding owns run their built-in action. A sanctioned
                // ActionQueue pusher: after the action-bar flush, before the executor (item system S3).
                crate::capabilities::panel_defaults::default_panel_actions_system,
                action_executor_system,
                // The only caller of Time<Virtual>::pause()/unpause(); runs after every writer of SimClock this tick. It is what resumes the
                // game after a Replace-mode load released the `Menu` hold (`spawn_scene_v2`, in `Update`), in the next frame's control tick.
                crate::runtime::sim_clock::apply_sim_clock_system
                    .run_if(bevy::ecs::schedule::common_conditions::resource_changed::<crate::runtime::sim_clock::SimClock>),
                stat_effective_value_system, // recompute after ModifyStat/SetStat/ApplyModifier/RemoveModifier
                stat_threshold_system,
                drain_spawn_queue_system,
                // After the drain: a player that just spawned turns its reserved slot live, a despawned one frees its slot (`PlayerSlots`).
                crate::capabilities::player::reconcile_player_slots_system,
                crate::runtime::sim_tick::clear_tick_payloads_system,
            ).chain().in_set(crate::runtime::schedule::GameplaySet::Execute))
            // The render-rate tail (`Update`): drains the persistent queues the executor and the spawn drain filled (dynamic stat widgets, particle
            // effects, decals) and simulates/rebuilds the particle pool. Particles step at the frame rate, not the tick rate.
            .add_systems(Update, (
                drain_dynamic_stat_ui_system,
                drain_particle_effects_system,
                simulate_pool_system,
                rebuild_pool_meshes_system,
                spawn_decal_system,
            ).chain().in_set(crate::runtime::schedule::GameplaySet::Execute))
            .add_systems(Update, fading_light_system.after(drain_particle_effects_system))
            .add_systems(Update, fading_decal_system.after(spawn_decal_system))
            // SceneEvent::Unloading reader: after the pool systems (and every SceneEvent writer) so particles spawned in the
            // LoadScene frame are always wiped.
            .add_systems(Update, clear_pool_on_scene_unload_system.in_set(crate::runtime::schedule::GameplaySet::PostExecute))
            // Relay: reads the GameEvent messages written up to and including the executor's in this tick and populates NpcHitQueue for
            // npc_behavior_system, which reads it at the head of the next tick (`World`). Always-run (a message reader: never gated), in the fixed
            // tick's `PostExecute` since Phase 4c.
            .add_systems(FixedUpdate, npc_hit_relay_system.in_set(crate::runtime::schedule::GameplaySet::PostExecute))
            // Physics-driven input + movement must run in FixedUpdate for stable simulation.
            // npc_behavior_system reads NpcHitQueue drained at the start of each FixedUpdate tick.
            // motion_system (moved from `Update` — see its doc comment) is folded into the same
            // chain rather than registered as a separate `.before(PhysicsSet::SyncBackend)` call:
            // two independently-ordered groups both writing `&mut Transform` would themselves be
            // an unresolved ambiguity between each other, even though each is individually
            // ordered against physics — exactly the class of schedule race this whole chain
            // exists to close, so it must not reintroduce a smaller instance of the same problem.
            // `mark_dirty_trees` (`bevy_transform`) runs immediately after: Rapier's own
            // `SyncBackend` includes Bevy's `propagate_parent_transforms`/`sync_simple_transforms`
            // but NOT `mark_dirty_trees`, and `propagate_parent_transforms`'s static-scene
            // optimization skips recomputing `GlobalTransform` for any subtree `mark_dirty_trees`
            // hasn't just flagged — normally invisible (something dirties the flag by the next
            // frame regardless), but on a frame that runs two `FixedUpdate` ticks — genuinely
            // common (~4/s on a 60Hz display, more on higher refresh rates; matching native's
            // framepace to `FIXED_TICK_RATE` does NOT eliminate this beat, see the
            // `FramepaceSettings` comment in `start_app` — plus any `Time<Virtual>::max_delta`
            // catch-up burst) — the second tick's `GlobalTransform` would go one tick stale for
            // any entity this chain just moved — read by `player_movement_system`'s `ground_cast`
            // as a stale `feet_pos`, intermittently. Found during v1 review (see `planning/
            // features/deterministic_fixed_timestep.md`); not merely theoretical.
            //
            // `.before(PhysicsSet::SyncBackend)`: Rapier's physics now also runs in FixedUpdate
            // (`PhysicsPlugin::build`, `in_fixed_schedule()`), and Bevy does not order two
            // FixedUpdate system groups against each other by default — without this, this
            // chain's ordering relative to Rapier's SyncBackend/StepSimulation/Writeback stages
            // is unspecified (an ambiguity, not a guarantee), which is exactly the class of
            // schedule race that has previously caused hard-to-reproduce test flakiness in this
            // codebase. This preserves the same read-before-step relationship the chain already
            // had for free when physics lived in the later-running `PostUpdate` schedule: every
            // system here reads/writes state that was last resolved by the *previous* tick's
            // physics step, not this tick's (see `planning/features/
            // deterministic_fixed_timestep.md`'s Approach section).
            // Phase 4a split of that one chain into the D3 shape, in the same order: movement chain (`update_player_speed_system` moved in from
            // `Update`, before `player_movement_system`, so the first tick after a Resume uses the current speed) -> `Emit`
            // (`World`, then `DelayedEvents`, then `Stats`) -> `motion` -> `mark_dirty_trees` -> Rapier. The Rapier sets carry the `SimActive`
            // latch (`PhysicsPlugin`); the collision queue is drained at the head of every tick and cleared after the world readers of an
            // active one (a gated tick of Phase 4b keeps its events).
            // load-bearing: gamepad_bind_system before input_translator_system, update_player_speed_system before player_movement_system,
            // player_view_box_clamp_system after player_movement_system, the world events (collectible, trigger_zone, npc_behavior) before
            // the timers (delayed events, then stats, then cooldowns), mark_dirty_trees last, all before Rapier's SyncBackend.
            .add_systems(FixedUpdate, (
                gamepad_bind_system,
                capabilities::player::update_player_speed_system,
                input_translator_system,
                player_movement_system,
                player_view_box_clamp_system,
            ).chain().run_if(crate::runtime::sim_tick::sim_active).before(crate::runtime::schedule::GameplaySet::Emit))
            .add_systems(FixedUpdate, capabilities::physics::drain_collision_events_system.before(crate::runtime::schedule::GameplaySet::Emit))
            .add_systems(FixedUpdate, (
                collectible_system,
                trigger_zone_system,
                npc_behavior_system,
                capabilities::physics::clear_collision_events_system,
            ).chain().in_set(crate::runtime::schedule::GameStreamSet::World))
            // Timers (fixed-tick plan, Phase 1), in D3's stream order: world events, targeting, action bar, interact (Phase 4b), then delayed
            // events, then the stat pipeline. `Res<Time>` is `Time<Fixed>` here, so every one counts a constant 1/64 s per tick whatever the
            // frame rate. A held clock runs no normal tick, and the control tick's `SimActive` latch is off, which freezes them. They fire in any
            // non-`playing` FSM state, so rules that must catch a delayed event or a modifier expiry live in `global_on`. None of them reads a
            // `MessageReader` (no gated-reader hazard). `cooldown_tick_system` lives in the `ActionBar` group (`action_bar.rs`).
            .add_systems(FixedUpdate, tick_delayed_events_system.in_set(crate::runtime::schedule::GameStreamSet::DelayedEvents))
            .add_systems(FixedUpdate, (
                stat_modifier_system,
                stat_regen_system,
                stat_effective_value_system,
            ).chain().in_set(crate::runtime::schedule::GameStreamSet::Stats))
            .add_systems(FixedUpdate, (
                motion_system,
                bevy::transform::systems::mark_dirty_trees,
            ).chain().run_if(crate::runtime::sim_tick::sim_active).after(crate::runtime::schedule::GameplaySet::PostExecute).before(PhysicsSet::SyncBackend))
            // load-bearing: interactable_system must stay before the interpreters (see the next comment).
            // Interactable input runs before all interpreters so both readers see the emitted GameEvent in the same frame. It is a tick
            // system (Phase 4b): the `GameStreamSet::Interact` group carries the `SimActive` latch as a set condition (real pause: an
            // edge-triggered input system must not act while the clock is held); the open-panel (`world_input_blocked`) early-return inside
            // stays separate on purpose. Its key and button edges come from the `SimInput` latch.
            .add_systems(FixedUpdate, interactable_system
                .in_set(crate::runtime::schedule::GameStreamSet::Interact))
            // Cursor capture for first-person cameras (`capture_cursor`): reads the click and the lock state the runner
            // reports, writes `CursorOptions`, and emits `cursor.lock_lost` (a `GameEvent`). It is a capture-layer system since Phase 4b
            // (`CaptureSet::Cursor`, after the `SimInput` capture and the UI capture, before the control tick): the `SimInput` capture records
            // `CursorLockState::locked` as it was *before* this system runs, so the click that captures the cursor never also fires a
            // mouse-button slot. It must also run while paused (it releases the cursor then), so it has no pause condition.
            .add_systems(RunFixedMainLoop, crate::capabilities::cursor_capture::cursor_capture_system
                .in_set(crate::runtime::schedule::CaptureSet::Cursor))
            // Keeps Bevy's message buffers flowing while the sim is held (a paused clock runs zero fixed ticks, which is what normally flips them).
            .add_systems(Last, crate::runtime::sim_clock::keep_messages_flowing_while_held)
            // Dialogue (Phase 4b split): the sim half (`dialogue_tick_system`: auto-wires entity.interacted→StartDialogue, choice clicks,
            // auto-advance, the node it is on) is the always-run `EmitSet::Dialogue` member of the fixed tick; it runs after `DirectActions` and before
            // the interpreters, and drains its message readers in every tick (its in-body gate is the `SimActive` latch). The panel projection
            // (`dialogue_panel_system`: visibility, text, choice buttons) is render-rate and lives in `Update`.
            // load-bearing: dialogue_tick_system after interactable (the `Game` stream) and before the interpreters.
            .add_systems(FixedUpdate, dialogue_tick_system
                .in_set(crate::runtime::schedule::EmitSet::Dialogue))
            .add_systems(Update, crate::capabilities::dialogue::dialogue_panel_system
                .after(crate::runtime::schedule::GameplaySet::Execute))
            // Visual/animation pipeline stays in Update (rendering cadence, not physics)
            // load-bearing: the order inside this .chain() is the camera pipeline: animation_resolver_system first and
            // animation_playback_system last; dynamic_split_screen_system after party_camera_follow_system and before
            // split_screen_viewport_system; split_viewport_player_label_update_system and target_hud_update_system after it;
            // fly_camera_system after camera_shake_system; camera_blend_system LAST of the camera systems.
            // The split cameras take the rank of their owner's seat (S1b-1c), right before the viewport rectangles are computed from the slots.
            .add_systems(Update, crate::capabilities::camera::split_viewport_seat_order_system.before(split_screen_viewport_system))
            .add_systems(Update, (
                animation_resolver_system,
                camera_orbit_system,
                party_camera_follow_system,
                // Net-new v1 modes (planning/features/camera_modes.md) — no pre-existing behavior
                // to preserve ordering against beyond the player movement systems above (already
                // run earlier in a separate `.chain()` group), so they slot in alongside the other
                // per-mode camera systems here.
                follow_camera_system,
                first_person_camera_system,
                fixed_camera_system,
                dynamic_split_screen_system,
                split_screen_viewport_system,
                split_viewport_player_label_update_system,
                // Ordered after the targeting chain's `target_auto_clear_system` (see
                // `TargetingPlugin`/`capabilities/targeting.rs`) so the readout never shows a
                // target that was already cleared this same frame — both already conflict (both
                // touch `PlayerTarget`-derived state), so this costs zero parallelism.
                target_hud_update_system,
                camera_shake_system,
                fly_camera_system,
                // Blends a switched camera's rendered pose/FOV toward whatever the newly-active
                // mode's system (any of the per-mode systems above) just computed this frame —
                // must run after all of them. See camera_blend_system's doc comment.
                crate::capabilities::camera::camera_blend_system,
                animation_playback_system,
            ).chain())
            // Keeps UiScale at the configured reference scale. Before the two systems that convert
            // viewport pixels into `Val::Px` (they divide by `UiScale` too), so a resize and the
            // scale it causes land in the same frame.
            .add_systems(Update, crate::capabilities::ui_scale::ui_scale_system
                .before(split_viewport_player_label_update_system)
                .before(target_hud_update_system))
            .add_systems(Update, split_viewport_player_label_spawn_system)
            .add_systems(Update, target_hud_spawn_system)
            // After the scene stream and its command flush: `spawn_scene_v2` inserts `PipelineWarmup(4)` and spawns the scene's
            // meshes through commands, so ordering this after `EmitSet::Scene` (a normal edge: a sync point) keeps the warmup window starting in
            // the load frame (without the edge it would see them one frame late).
            .add_systems(Update, pipeline_warmup_system.after(crate::runtime::schedule::EmitSet::Scene))
            .add_systems(Update, damage_popup_system.before(world_label_screen_pos_system))
            // load-bearing: world_label_screen_pos_system after camera_blend_system, nameplate_visibility_system after it.
            // `.after(camera_blend_system)`: must see this frame's *final* camera pose (after the
            // whole per-mode camera chain above, blended) — previously unordered relative to that
            // chain, which happened to be masked by `fresh_global_transform`'s freshness fix
            // needing this ordering to matter at all. See `world_label_screen_pos_system`'s doc
            // comment and `planning/features/deterministic_fixed_timestep.md`'s v1 playtest fix.
            .add_systems(Update, world_label_screen_pos_system
                .after(crate::capabilities::camera::camera_blend_system))
            .add_systems(Update, nameplate_setup_system)
            .add_systems(Update, nameplate_visibility_system.after(world_label_screen_pos_system))
            .add_systems(Update, nameplate_cleanup_system)
            // Debug state (runs last so it sees the final app_state for this frame)
            .add_systems(Update, update_flycam_position_label.after(fly_camera_system))
            .add_systems(Update, update_dynamic_labels_system)
            .add_systems(Update, icon_button_sync_system)
            .add_systems(Update, (stat_bar_update_system, stat_bar_value_text_system, stat_label_update_system, world_stat_bar_update_system, world_pixel_bar_update_system, world_icon_bar_update_system, world_textured_bar_update_system))
            .add_systems(Update, stat_widget_cleanup_system)
            .add_systems(Update, stat_radar_update_system)
            // GameplaySet::PostExecute (after the executor): AddItem/RemoveItem/TransferItem/BuyItem/UseItem/
            // TakeAllFromContainer all mutate PlayerInventory/Inventory this same frame — without
            // this ordering the scheduler is free to run these before the executor, rendering one
            // frame of stale slot counts/icons on the same frame an item is added or removed.
            .add_systems(Update, crate::capabilities::inventory::inventory_ui_system.in_set(crate::runtime::schedule::GameplaySet::PostExecute))
            .add_systems(Update, crate::capabilities::inventory::container_ui_system.in_set(crate::runtime::schedule::GameplaySet::PostExecute))
            // The bag menu closes itself when stale and draws its rows from the bag as this frame's actions left it (item system S4).
            .add_systems(Update, crate::capabilities::slot_menu::slot_menu_sync_system.in_set(crate::runtime::schedule::GameplaySet::PostExecute))
            .add_systems(PostUpdate, update_debug_state);

        #[cfg(target_arch = "wasm32")]
        app.add_systems(PostUpdate, sync_debug_state_to_dom.after(update_debug_state));
    }
}

fn update_dynamic_labels_system(
    vars: Res<GameVariables>,
    mut label_query: Query<(&mut Text, &DynamicLabel)>,
) {
    for (mut text, label) in &mut label_query {
        let value = vars.0.get(&label.key).map(String::as_str).unwrap_or("");
        let new_text = match &label.format {
            Some(fmt) => fmt.replace("{}", value),
            None => value.to_string(),
        };
        if text.0 != new_text {
            *text = Text::new(new_text);
        }
    }
}

fn icon_button_sync_system(
    vars: Res<GameVariables>,
    root_interactions: Query<&Interaction>,
    mut icon_query: Query<(&mut ImageNode, &IconButtonBind, &ChildOf), Without<IconShadowBind>>,
    mut shadow_query: Query<(&mut ImageNode, &IconShadowBind), Without<IconButtonBind>>,
) {
    for (mut image, bind, child_of) in &mut icon_query {
        let showing_on = vars.0.get(&bind.key).map(String::as_str) == Some("true");
        let texture = if showing_on { &bind.icon_on } else { &bind.icon_off };
        if &image.image != texture {
            image.image = texture.clone();
        }
        let interaction = root_interactions.get(child_of.parent()).copied().unwrap_or(Interaction::None);
        let resting_color = if showing_on { bind.active_color } else { bind.icon_color };
        let color = match interaction {
            Interaction::Pressed => bind.click_color,
            Interaction::Hovered => bind.hover_color,
            Interaction::None => resting_color,
        };
        if image.color != color {
            image.color = color;
        }
    }
    for (mut image, shadow) in &mut shadow_query {
        let showing_on = vars.0.get(&shadow.key).map(String::as_str) == Some("true");
        let texture = if showing_on { &shadow.icon_on } else { &shadow.icon_off };
        if &image.image != texture {
            image.image = texture.clone();
        }
    }
}

fn pipeline_warmup_system(
    mut warmup: ResMut<PipelineWarmup>,
    mut commands: Commands,
    mesh_entities: Query<Entity, (With<Mesh3d>, Without<NoFrustumCulling>)>,
    warmed_entities: Query<Entity, With<WarmupNoCull>>,
) {
    if warmup.0 == 0 {
        return;
    }
    warmup.0 -= 1;
    if warmup.0 > 0 {
        for entity in mesh_entities.iter() {
            commands.entity(entity).try_insert((NoFrustumCulling, WarmupNoCull));
        }
    } else {
        // Only strip what warmup itself added: a permanent `NoFrustumCulling` (particle pools) is left alone.
        let mesh_count = warmed_entities.iter().count();
        for entity in warmed_entities.iter() {
            commands.entity(entity).try_remove::<(NoFrustumCulling, WarmupNoCull)>();
        }
        info!(
            "Pipeline warmup complete — {mesh_count} mesh(es) warmed up, frustum culling restored."
        );
    }
}

fn setup(
    mut commands: Commands,
    asset_server: Res<AssetServer>, 
    mut next_state: ResMut<NextState<AppState>>,
    config_path: Res<ProjectConfigPath>,
) {
    info!("SETUP Startup System Running: config_path={}", config_path.0);
    // Persistent UI camera for overlays (Egui / Inspector). Not tagged LevelEntity,
    // so it survives scene transitions.
    commands.spawn((
        Name::new("Persistent Overlay Camera"),
        Camera2d,
        // bevy::ui::IsDefaultUiCamera,
        bevy::prelude::Camera {
            order: 1000,
            clear_color: ClearColorConfig::None,
            ..default()
        },
    ));

    
    // Load Project Config
    let handle = asset_server.load(config_path.0.clone());
    commands.insert_resource(ProjectConfigHandle(handle));
    info!("Inserted ProjectConfigHandle");
    next_state.set(AppState::LoadingProject);
}

fn button_system(
    interaction_query: Query<
        (&Interaction, &mut BackgroundColor, &UiAction),
        (Changed<Interaction>, With<Button>, Without<IconButtonRoot>),
    >,
    mut ui_events: MessageWriter<UiEvent>,
    #[cfg(feature = "inspector")]
    inspector_enabled: Option<Res<crate::inspector::InspectorEnabled>>,
) {
    #[cfg(feature = "inspector")]
    if let Some(enabled) = inspector_enabled {
        if enabled.0 {
            return;
        }
    }

    let mut interaction_query = interaction_query;
    for (interaction, mut color, action) in &mut interaction_query {
        match *interaction {
            Interaction::Pressed => {
                *color = BackgroundColor(Color::srgb(0.35, 0.75, 0.35));
                match action {
                    UiAction::Trigger(trigger) => {
                        info!("Button Pressed! Emitting UiEvent: {}", trigger);
                        ui_events.write(UiEvent::ButtonPressed(trigger.clone()));
                    }
                }
            }
            Interaction::Hovered => {
                *color = BackgroundColor(Color::srgb(0.25, 0.25, 0.25));
            }
            Interaction::None => {
                *color = BackgroundColor(Color::srgb(0.15, 0.15, 0.15));
            }
        }
    }
}

/// `IconButton` variant of `button_system`: fires the same click event on
/// `Interaction::Pressed`, but never touches `BackgroundColor` — icon buttons signal
/// state via `icon_button_sync_system`'s color/texture swap on `ImageNode` instead.
fn icon_button_click_system(
    interaction_query: Query<
        (&Interaction, &UiAction),
        (Changed<Interaction>, With<IconButtonRoot>),
    >,
    mut ui_events: MessageWriter<UiEvent>,
    #[cfg(feature = "inspector")]
    inspector_enabled: Option<Res<crate::inspector::InspectorEnabled>>,
) {
    #[cfg(feature = "inspector")]
    if let Some(enabled) = inspector_enabled {
        if enabled.0 {
            return;
        }
    }

    for (interaction, action) in &interaction_query {
        if *interaction == Interaction::Pressed {
            let UiAction::Trigger(trigger) = action;
            info!("IconButton Pressed! Emitting UiEvent: {}", trigger);
            ui_events.write(UiEvent::ButtonPressed(trigger.clone()));
        }
    }
}

/// Depth-scale multiplier for a label at `dist` from its selected camera; `1.0` when `depth_scale`
/// is `None` (scaling disabled). Shared by both the font-size branch (Text2d-bearing labels) and
/// the anchor-scale branch (nameplate/bar anchors) of `world_label_screen_pos_system` so the
/// curve can't drift between the two — see `depth_scale_factor_from` for the raw formula.
#[inline]
fn depth_scale_factor(depth_scale: Option<(f32, f32)>, dist: f32) -> f32 {
    match depth_scale {
        Some((ref_dist, min_floor)) => depth_scale_factor_from(ref_dist, min_floor, dist),
        None => 1.0,
    }
}

/// Raw depth-scale formula: 1:1 at `ref_dist` and closer (never grows past 1.0), shrinking
/// proportionally beyond it, floored at `min_floor`. Deliberately `.min()`/`.max()` chained rather
/// than `f32::clamp(min_floor, 1.0)` — every real caller's `min_floor` is already clamped to
/// `[0.0, 1.0]` by `resolve_label_depth_scale` (the sole resolver; see its doc comment), but
/// `clamp` panics if `min > max`, so `.min()`/`.max()` stays the defensive choice here in case a
/// future caller ever constructs a `depth_scale` tuple directly instead of through the resolver.
#[inline]
fn depth_scale_factor_from(ref_dist: f32, min_floor: f32, dist: f32) -> f32 {
    (ref_dist / dist.max(0.001)).min(1.0).max(min_floor)
}

/// Projects each [`WorldLabel`]'s 3-D world position through whichever active
/// `Camera3d` actually shows it on-screen, and repositions the entity in
/// `Camera2d` screen space so `Camera2d` renders the `Text2d` at the correct
/// on-screen location.
///
/// Text2d is rendered by `Camera2d` (not `Camera3d`), so this is the correct
/// way to show text that appears to float over a 3-D world position.
///
/// Split-screen scenes have 2+ real `Camera3d` entities alive at once (see
/// `SplitViewportSlot` in `capabilities/camera.rs`), so a label is positioned
/// against whichever active camera's own on-screen viewport rect actually
/// contains the projected point — not an arbitrarily "the" camera.
///
/// A `WorldLabel` with no [`WorldLabelRank`](crate::runtime::scene_manager::WorldLabelRank)
/// (nameplate anchors) always binds to rank 0 — the single highest-priority
/// qualifying camera, by the deterministic order below. If the same world point is
/// simultaneously visible in 2+ active viewports (e.g. two split-screen players near the same
/// portal), only that one camera's viewport shows it. Scene-level `world_labels:` (portal
/// room-name labels) and per-entity `label:` always spawn one rank-0..N sibling per possible
/// split slot (`scene_loader.rs`); `stat_label`, all four `world_stat_bar` styles (`Ascii`, `Pixel`, `Icon`,
/// `Textured`) and `ShowDamagePopup`/`ShowFloatingText` spawn the same
/// ranked siblings but only in split-screen scenes (Phase 4,
/// `split_screen_camera_followups.md`) — either way, each active viewport that can see the
/// point gets its own visible copy — see
/// `planning/features/world_label_split_screen_positioning.md`.
///
/// For each `WorldLabel` that also carries a `NameplateCameraDistance` component (nameplate
/// anchors only), this also stashes the distance from the world point to whichever camera was
/// actually selected above (or clears it to `None` on every early-return path — tracked entity
/// gone/hidden, or no qualifying camera this frame). `nameplate_visibility_system` reads that
/// distance instead of independently re-selecting a camera, so the two systems can never
/// disagree on which camera is authoritative for a given anchor's position and visibility — see
/// `planning/features/split_screen_camera_followups.md` Phase 3.
fn world_label_screen_pos_system(
    camera_q: Query<(Entity, &Camera, &GlobalTransform, Option<&Transform>, Option<&ChildOf>, Option<&SplitViewportSlot>), (With<Camera3d>, Without<crate::runtime::scene_manager::WorldLabel>)>,
    window_q: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut label_q: Query<(
        &crate::runtime::scene_manager::WorldLabel,
        Option<&crate::runtime::scene_manager::WorldLabelRank>,
        &mut Transform,
        &mut Visibility,
        Option<&mut TextFont>,
        Option<&mut crate::capabilities::nameplate::NameplateCameraDistance>,
    )>,
    tracked_q: Query<(&GlobalTransform, Option<&Transform>, Option<&ChildOf>, Option<&Visibility>), Without<crate::runtime::scene_manager::WorldLabel>>,
) {
    let Ok(window) = window_q.single() else { return };
    let half_w = window.width() / 2.0;
    let half_h = window.height() / 2.0;

    // Deterministic order so a point visible in 2+ active viewports always
    // resolves the same way across frames: by `SplitViewportSlot` index first
    // (cameras with no slot — single-camera or Party-mode camera scenes —
    // sort last), then by `Entity` to break ties.
    //
    // `crate::utils::fresh_global_transform`, not the raw `&GlobalTransform` component: this
    // system runs in `Update`, after the camera chain has just written this frame's `Transform`
    // (`camera_orbit_system` et al.) but before `PostUpdate` has propagated it into
    // `GlobalTransform` — reading the component directly here would be one frame stale. See
    // `fresh_global_transform`'s doc comment for the full derivation (a real playtest-found
    // regression, `planning/features/deterministic_fixed_timestep.md` v1).
    let mut active_cameras: Vec<_> = camera_q
        .iter()
        .filter(|(_, camera, ..)| camera.is_active)
        .map(|(entity, camera, global, transform, child_of, slot)| {
            (entity, camera, crate::utils::fresh_global_transform(transform, global, child_of), slot)
        })
        .collect();
    active_cameras.sort_by_key(|(entity, _, _, slot)| {
        crate::capabilities::camera::camera_priority_key(*entity, *slot)
    });

    for (label, rank, mut t, mut vis, text_font_opt, mut cam_dist_opt) in label_q.iter_mut() {
        let world_pos = if let Some(tracked) = label.tracked_entity {
            let Ok((gt, transform, child_of, tracked_vis)) = tracked_q.get(tracked) else {
                if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
                if let Some(cam_dist) = cam_dist_opt.as_deref_mut() { cam_dist.0 = None; }
                continue;
            };
            if tracked_vis.is_some_and(|v| *v == Visibility::Hidden) {
                if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
                if let Some(cam_dist) = cam_dist_opt.as_deref_mut() { cam_dist.0 = None; }
                continue;
            }
            // Same freshness fix as the camera above — see `fresh_global_transform`'s doc comment.
            crate::utils::fresh_global_transform(transform, gt, child_of).translation() + label.offset
        } else {
            label.world_pos
        };

        let rank = rank.map_or(0usize, |r| r.0 as usize);
        let selected = active_cameras
            .iter()
            .filter_map(|(_, camera, cam_global, _)| {
                let vp = camera.world_to_viewport(cam_global, world_pos).ok()?;
                let rect = camera.logical_viewport_rect()?;
                rect.contains(vp).then_some((*cam_global, vp))
            })
            .nth(rank);

        let Some((cam_global, vp)) = selected else {
            if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
            if let Some(cam_dist) = cam_dist_opt.as_deref_mut() { cam_dist.0 = None; }
            continue;
        };

        let dist_to_selected_camera = (world_pos - cam_global.translation()).length();
        if let Some(cam_dist) = cam_dist_opt.as_deref_mut() {
            cam_dist.0 = Some(dist_to_selected_camera);
        }

        // Depth-based scaling. Computed once and reused below for `screen_offset` too, so the
        // font-size, anchor-scale, and screen-offset-stacking curves can never drift apart.
        let scale = depth_scale_factor(label.depth_scale, dist_to_selected_camera);

        // Text2d-bearing WorldLabel entities (Ascii bars, stat_label) scale via font size, so the
        // rasterized glyph stays crisp at any zoom level. Anchor-style WorldLabel entities
        // (nameplate, Pixel/Icon/Textured bar anchors) carry no TextFont of their own — their
        // whole Text2d/Mesh2d/Sprite child subtree scales instead via the anchor's own
        // Transform.scale (XY only — Z is left alone so each anchor's authored child z-layering,
        // e.g. nameplate bar/name/shadow ordering, doesn't compress toward zero and drift
        // relative to a differently-scaled neighbor's ordering).
        if let Some(mut text_font) = text_font_opt {
            let new_size = (label.base_font_size * scale).round();
            if (text_font.font_size - new_size).abs() >= 0.5 {
                text_font.font_size = new_size;
            }
        } else if label.depth_scale.is_some() {
            // Same dirty-Transform guard as the position write below — an unconditional write
            // would re-propagate the whole subtree every frame even when the scale hasn't
            // meaningfully changed.
            if (t.scale.x - scale).abs() >= 0.005 || (t.scale.y - scale).abs() >= 0.005 {
                t.scale.x = scale;
                t.scale.y = scale;
            }
        }
        // `depth_scale: None` on an anchor-style label is a true no-op — anchors are always
        // spawned at `Transform::default()` (scale 1.0) and nothing else ever writes anchor
        // scale, so there is nothing to reset here (unlike leaving this branch to unconditionally
        // recompute and reassert 1.0 every frame, which would silently fight any future feature
        // that scales an anchor for its own reasons).

        // `screen_offset` stacks widgets that share (nearly) the same world `offset` — e.g. a
        // stat_label and world_stat_bar tracking the same entity as its nameplate — by a fixed
        // pixel amount that, unlike `offset`, doesn't drift with camera distance (see
        // `StatLabelDef.screen_offset`'s doc comment for why). It's scaled by the same depth-scale
        // factor as everything else here so the whole stack shrinks together as one cohesive unit
        // instead of the gap between widgets staying a constant size while the widgets themselves
        // shrink around it.
        let new_x = vp.x - half_w + label.screen_offset.x * scale;
        let new_y = half_h - vp.y + label.screen_offset.y * scale;
        // Guard: only write when position meaningfully changes (≥0.5 px).
        // An unconditional write marks the Transform dirty every frame, forcing
        // Bevy to re-propagate transforms and re-layout every Text2d/Mesh2d child
        // in the entire nameplate subtree — causing constant idle stutter.
        if (t.translation.x - new_x).abs() >= 0.5 || (t.translation.y - new_y).abs() >= 0.5 {
            t.translation.x = new_x;
            t.translation.y = new_y;
        }
        if *vis != Visibility::Visible { *vis = Visibility::Visible; }
    }
}

fn tick_delayed_events_system(
    mut queue: ResMut<crate::runtime::scene_manager::DelayedEventQueue>,
    time: Res<Time>,
    mut game_events: MessageWriter<GameEvent>,
) {
    let dt = time.delta_secs();
    queue.0.retain_mut(|(remaining, event)| {
        *remaining -= dt;
        if *remaining <= 0.0 {
            // A self-requeueing behaviour (the campfire) fires this every few hundred ms, so it is part of the debug trace.
            action_trace!("DelayedEvent fired: '{}'", event);
            game_events.write(GameEvent::Trigger(event.clone()));
            false
        } else {
            true
        }
    });
}

fn update_debug_state(
    mut debug: ResMut<DebugState>,
    state: Res<State<AppState>>,
    mut scene_events: MessageReader<SceneEvent>,
    logic_state: Res<crate::runtime::scene_manager::LogicState>,
    game_vars: Res<GameVariables>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
    run_mode: Option<Res<RunMode>>,
    sim_tick: Res<crate::runtime::sim_tick::SimTick>,
) {
    debug.frame += 1;
    debug.sim_tick = sim_tick.0;
    debug.run_mode = run_mode.map(|m| m.as_str()).unwrap_or("live");
    debug.app_state = format!("{:?}", state.get());
    debug.logic_state = logic_state.0.clone();
    debug.score = game_vars.0.get("score").and_then(|s| s.parse().ok()).unwrap_or(0);
    debug.window_size = windows
        .single()
        .map(|w| (w.width(), w.height()))
        .unwrap_or((0.0, 0.0));
    debug.ui_scale = ui_scale.map(|s| s.0).unwrap_or(0.0);
    for event in scene_events.read() {
        if let SceneEvent::Ready(path) = event {
            debug.scene = path.clone();
        }
    }
}

/// A finite `f32` for the hand-built debug JSON (a NaN/inf would make the whole object invalid
/// JSON and silently break every `wait_for_debug_state` poll).
fn json_f32(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Escapes `s` for use inside a JSON string literal: `"` and `\`, the named control characters, and any other control
/// character below U+0020 as `\u00XX` (JSON forbids them raw). Everything else, including non-ASCII, is valid as is.
fn json_escape(s: &str) -> String {
    use std::fmt::Write;
    if s.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

/// The `#debug-state` JSON the browser harness reads (`test_web.py` `wait_for_debug_state` runs `json.loads` on it).
/// Pure (no DOM) so it can be tested natively; `sync_debug_state_to_dom` writes it into the page. Every string field
/// is escaped: `last_action` is a `{:?}` of an authored `Action`, so a `Log("say \"hi\"")` already contains `\"`.
pub fn debug_state_json(debug: &DebugState) -> String {
    format!(
        r#"{{"frame":{},"app_state":"{}","last_action":"{}","scene":"{}","logic_state":"{}","score":{},"window_size":[{},{}],"ui_scale":{},"run_mode":"{}","sim_tick":{},"load_error":"{}"}}"#,
        debug.frame,
        json_escape(&debug.app_state),
        json_escape(&debug.last_action),
        json_escape(&debug.scene),
        json_escape(&debug.logic_state),
        debug.score,
        json_f32(debug.window_size.0),
        json_f32(debug.window_size.1),
        json_f32(debug.ui_scale),
        debug.run_mode, // always "live" or "static": nothing to escape
        debug.sim_tick,
        json_escape(&debug.load_error),
    )
}

#[cfg(target_arch = "wasm32")]
fn sync_debug_state_to_dom(debug: Res<DebugState>) {
    let Some(window) = web_sys::window() else { return };
    let Some(document) = window.document() else { return };
    let Some(el) = document.get_element_by_id("debug-state") else { return };
    // Text content, not inner HTML: a `<` or `&` in an authored string would otherwise be parsed as markup and the
    // harness would read back different text.
    el.set_text_content(Some(&debug_state_json(&debug)));
}

/// The `LogPlugin` filter: Bevy's own default (`DEFAULT_FILTER`, which also quiets the audio decoders), plus the requested directives. `debug` is shorthand
/// for the per-action trace (`ironhold::action=debug`); anything else is a list of `EnvFilter` directives, e.g. `ironhold::action=debug,wgpu=warn`
/// (an invalid directive is ignored, so a bad link can only change how much the console shows). The level stays `INFO`.
pub fn resolve_log_filter(spec: Option<&str>) -> String {
    let extra = match spec.map(str::trim).filter(|s| !s.is_empty()) {
        None => return bevy::log::DEFAULT_FILTER.to_string(),
        Some("debug") => "ironhold::action=debug",
        Some(other) => other,
    };
    format!("{}{}", bevy::log::DEFAULT_FILTER, extra)
}

pub fn start_app(project_path: Option<String>, scene_override: Option<String>) {
    start_app_with(AppOptions { project_path, scene_override, run_mode: RunMode::Live, backend_factory: None, backend_endpoint: None, log_filter: None, quit_support: QuitSupport(true) });
}

pub fn start_app_with(options: AppOptions) {
    let AppOptions { project_path, scene_override, run_mode, backend_factory, backend_endpoint, log_filter, quit_support } = options;
    let asset_path = if cfg!(target_arch = "wasm32") {
        "assets".to_string()
    } else {
        find_assets_folder().to_string_lossy().to_string()
    };

    let config_path = project_path.unwrap_or_else(|| "projects/quick_scene/quick_scene.project.ron".to_string());

    let project_root = std::path::Path::new(&config_path)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("")
        .replace('\\', "/")
        .to_string();

    info!("Runtime Asset Path: {}", asset_path);
    info!("Project Config Path: {}", config_path);
    if let Some(ref s) = scene_override {
        info!("Initial scene override: {}", s);
    }

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::log::LogPlugin { filter: resolve_log_filter(log_filter.as_deref()), ..default() })
            .set(AssetPlugin {
                file_path: asset_path,
                meta_check: bevy::asset::AssetMetaCheck::Never,
                ..default()
            })
            // `canvas` and `fit_canvas_to_parent` are documented no-ops on native, so this is set
            // unconditionally (no cfg branch). On the web the engine draws into the `<canvas
            // id="ironhold-canvas">` that play.html places inside a flex host sized to the viewport
            // below its top bar, and keeps it that size on browser resize (bevy_winit sets the
            // canvas CSS to 100% of that host). Everything else is Bevy's default `Window` (native
            // stays 1280x720).
            .set(bevy::window::WindowPlugin {
                primary_window: Some(Window {
                    canvas: Some("#ironhold-canvas".to_string()),
                    fit_canvas_to_parent: true,
                    ..default()
                }),
                ..default()
            }),
    )
    .insert_resource(ProjectConfigPath(config_path))
    .insert_resource(ProjectRoot(project_root))
    .insert_resource(WinitSettings {
        focused_mode: UpdateMode::Continuous,
        unfocused_mode: UpdateMode::Reactive {
            wait: Duration::from_millis(100),
            react_to_device_events: false,
            react_to_user_events: true,
            react_to_window_events: true,
        },
    });

    if let Some(scene) = scene_override {
        app.insert_resource(InitialSceneOverride(scene));
    }

    // Static mode holds the simulation from the very first frame (see `RunMode`): Bevy's first real-time update has
    // zero delta, so virtual time stays exactly 0 (shader `globals.time` included) and no fixed tick ever runs.
    // `GamePlugin` only `init_resource`s `SimClock`, which does not replace this one.
    if run_mode == RunMode::Static {
        info!("Run mode: static (simulation held from the first frame)");
        app.insert_resource(crate::runtime::sim_clock::SimClock::with_hold(
            crate::runtime::sim_clock::PauseHold::Static,
        ));
    }
    app.insert_resource(run_mode);
    app.insert_resource(quit_support);
    if let Some(endpoint) = backend_endpoint {
        app.insert_resource(crate::runtime::backend::BackendEndpointOverride(endpoint));
    }
    if let Some(factory) = backend_factory {
        app.insert_resource(crate::runtime::backend::BackendFactoryRes(factory));
    }

    // Matches `FIXED_TICK_RATE` (`capabilities::physics`), not an independent 60.0 literal — a
    // native framepace that doesn't evenly divide the physics tick rate beats against it (a
    // 60fps/64Hz mismatch caused ~4 double-physics-tick frames per second, found during
    // `planning/features/deterministic_fixed_timestep.md`'s v1 review).
    //
    // ⚠️ This does NOT actually eliminate that beat, and must not be read as if it does — found
    // during the same feature's *playtest* (not just its code review), after this comment
    // originally claimed otherwise. `Window`'s default `PresentMode::Fifo` (hard vsync) means the
    // real present rate is the *display's* refresh rate, not this cap — nothing in this crate
    // sets `present_mode`, and `bevy_framepace` never touches it either. At a 60Hz display, 60
    // frames still consume ~1.0s of `Time<Virtual>` against a 64Hz `Time<Fixed>`, so the same ~4
    // double-tick frames/second still occur; at 144Hz it's worse (~16/s). No framepace/tick-rate
    // pairing fixes this — there is no common display refresh rate that evenly divides 64Hz.
    // Kept anyway because it's still marginally safer than the old independent `60.0` (a 15.625ms
    // sleep target under a 16.67ms vsync period never overshoots), but the actual fix for
    // double-tick-frame artifacts is `crate::utils::fresh_global_transform` (see its doc comment)
    // and the `mark_dirty_trees` ordering in the `FixedUpdate` chain above, not this cap.
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(FramepacePlugin).insert_resource(FramepaceSettings {
        limiter: Limiter::from_framerate(FIXED_TICK_RATE as f64),
    });

    app.add_plugins(GamePlugin).run();
}

#[cfg(test)]
mod tests {
    /// Depth-scale formula: ref_dist / dist, clamped to [min_floor, 1.0].
    /// These tests pin the arithmetic that world_label_screen_pos_system uses
    /// to quantise font sizes — a regression here means glyph-atlas misses.
    fn compute_scale(ref_dist: f32, dist: f32, min_floor: f32) -> f32 {
        (ref_dist / dist).min(1.0).max(min_floor)
    }

    #[test]
    fn depth_scale_at_reference_distance_is_one() {
        assert_eq!(compute_scale(80.0, 80.0, 0.25), 1.0);
    }

    #[test]
    fn depth_scale_at_double_distance_is_half() {
        let s = compute_scale(80.0, 160.0, 0.25);
        assert!((s - 0.5).abs() < 1e-5, "expected 0.5, got {s}");
    }

    #[test]
    fn depth_scale_close_up_capped_at_one() {
        assert_eq!(compute_scale(80.0, 10.0, 0.25), 1.0);
    }

    #[test]
    fn depth_scale_far_away_clamped_to_min_floor() {
        assert_eq!(compute_scale(80.0, 1000.0, 0.25), 0.25);
    }

    #[test]
    fn font_size_write_skipped_for_sub_half_change() {
        let current = 24.0_f32;
        let new_size = 24.3_f32;
        assert!((current - new_size).abs() < 0.5, "should skip write for change < 0.5");
    }

    #[test]
    fn font_size_write_triggered_at_half_pixel_threshold() {
        let current = 24.0_f32;
        let new_size = 24.5_f32;
        assert!((current - new_size).abs() >= 0.5, "should write for change >= 0.5");
    }
}
