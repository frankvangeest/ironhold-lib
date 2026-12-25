//! The "old world" window of a Replace load (fixed-tick plan, Phase 4c, Open questions 17 and 18).
//!
//! `Action::LoadScene` is a *request*. From the tick that executes it until `spawn_scene_v2` tears the old scene down, the **old world keeps ticking**
//! (the asset may take frames to load, and the fixed tick runs in `LoadingScene` like in any state). Two rules keep that window predictable:
//!
//!  1. **`scene.unloading` and `scene.requested` are read by a tick that runs in the old world.** The executor writes them with the request; the
//!     teardown waits ([`ReplaceLoad`]) until an interpreter step has read them. Without the wait a screen faster than 64 Hz (a frame with no tick)
//!     could tear the scene down first and the unloading rules would run in the new world.
//!  2. **Nothing scene-bound outlives the teardown** ([`reset_scene_bound_queues`]). The `LoadScene` arm clears the queues, but the same step's
//!     later actions (the behaviours' `entry_actions` run after `scene.ready`) and the old world's later ticks push more into them: the teardown
//!     clears them again, so a `Spawn` or an `EmitEventAfterDelay` that follows a `LoadScene` in one list cannot reach the new scene.
//!
//! An overlay load is refused while a Replace load is pending: it shares the one `SceneHandleV2` and would replace the pending scene.

use bevy::prelude::*;

use crate::capabilities::particle::PendingParticleEffects;
use crate::capabilities::particle_renderer::ParticlePool;
use crate::capabilities::player::PlayerSlots;
use crate::runtime::scene_manager::{DelayedEventQueue, PendingEntitySpawns};

/// Where a Replace load is: `Idle` (none pending), `Requested` (`LoadScene` ran, its `scene.unloading`/`scene.requested` are not read yet: the
/// teardown must wait) or `Announced` (an interpreter step read them: the teardown may run, any frame from now on).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceLoad {
    #[default]
    Idle,
    Requested,
    Announced,
}

impl ReplaceLoad {
    /// A Replace load is between its request and its teardown.
    pub fn is_pending(self) -> bool {
        self != ReplaceLoad::Idle
    }
}

/// Marks the pending Replace load as announced once an interpreter step has run after the request. Runs last of `GameplaySet::Interpret`, in the
/// tick and in the control tick: the executor (later in the tick) sets `Requested`, so the *next* step is the first one that can have read the events.
pub fn mark_replace_load_announced_system(mut replace: ResMut<ReplaceLoad>) {
    if *replace == ReplaceLoad::Requested {
        *replace = ReplaceLoad::Announced;
    }
}

/// A Replace load whose scene file cannot be loaded (missing, or a RON error) enters the fatal error screen (`AppState::LoadFailed`, through
/// `report_load_failure`) and clears the pending state, so nothing waits on a teardown that will never come (a paused player is not stuck behind
/// the `ResumeGame` / `TogglePause` block, and the app does not sit in `LoadingScene` forever). Only a handle from the asset server can read
/// `Failed`; an in-memory scene (tests) never does. Overlay loads are not covered: a failed overlay just does not appear.
pub fn detect_failed_scene_load_system(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    scene_handle: Option<Res<crate::runtime::scene_manager::SceneHandleV2>>,
    load_mode: Res<crate::runtime::scene_manager::PendingSceneLoadMode>,
    mut replace_load: ResMut<ReplaceLoad>,
    state: Res<State<crate::schema::AppState>>,
    mut next_state: ResMut<NextState<crate::schema::AppState>>,
    mut debug: ResMut<crate::DebugState>,
    project_root: Res<crate::ProjectRoot>,
    config_path: Res<crate::ProjectConfigPath>,
    level: Query<Entity, With<crate::runtime::scene_manager::LevelEntity>>,
    overlays: Query<Entity, With<crate::runtime::scene_manager::OverlayEntity>>,
    music: Query<Entity, With<crate::runtime::scene_manager::BackgroundMusic>>,
    mut focus: ResMut<crate::runtime::menu_focus::MenuFocus>,
) {
    use crate::runtime::scene_manager::load_failure::{classify_scene_failure, report_load_failure, LoadFailure, ProjectContext};
    if !replace_load.is_pending() || *load_mode != crate::runtime::scene_manager::PendingSceneLoadMode::Replace {
        return;
    }
    let Some(handle) = scene_handle else { return };
    let bevy::asset::LoadState::Failed(error) = asset_server.load_state(&handle.0) else { return };
    let path = asset_server.get_path(&handle.0).map(|p| p.path().to_string_lossy().into_owned()).unwrap_or_else(|| "<unknown>".to_string());
    let ctx = ProjectContext::new(&project_root.0, &config_path.0);
    let entry = classify_scene_failure(&path, &error, &ctx);
    report_load_failure(&mut commands, &mut next_state, &state, &mut debug, LoadFailure { entries: vec![entry], project: ctx });
    *replace_load = ReplaceLoad::Idle;
    // The old world must not stay alive behind the error screen: its buttons would still answer a click, Enter or South (re-running a LoadScene,
    // resuming or quitting the hidden game), and its music would keep playing. Same sweep as a Replace teardown (`try_despawn`: a widget's
    // children are `LevelEntity` siblings too). Done here and not on `OnEnter(LoadFailed)`: a startup failure has no old world, and the test
    // harness's own project failure must not wipe entities a test spawned.
    for entity in level.iter().chain(overlays.iter()).chain(music.iter()) {
        commands.entity(entity).try_despawn();
    }
    *focus = crate::runtime::menu_focus::MenuFocus::default();
}

/// Throws away what the scene being replaced has set in motion and that lives in a queue instead of an entity: the delayed events, the queued
/// spawns (and with them the reserved player slots) and the particle effects (queued and live). **One helper, two call sites:** the `LoadScene` arm of the executor and the Replace
/// teardown of `spawn_scene_v2`. It takes plain references because both systems already hold some of these resources inside other `SystemParam`
/// bundles. What is global (variables, shared stats, the bag, music) is not touched.
pub fn reset_scene_bound_queues(
    delayed_events: &mut DelayedEventQueue,
    pending_spawns: &mut PendingEntitySpawns,
    player_slots: &mut PlayerSlots,
    pending_particles: &mut PendingParticleEffects,
    particle_pool: &mut ParticlePool,
) {
    delayed_events.0.clear();
    pending_spawns.0.clear();
    // Only the RESERVED slots (the queued spawns just dropped; a terrain-deferred player not yet spawned): the old world's live players keep theirs, the
    // old world keeps ticking until the teardown, which clears the live entries too (`ReplaceTeardownParams`).
    player_slots.drop_reserved();
    pending_particles.0.clear();
    particle_pool.particles.clear();
}

/// What `spawn_scene_v2` needs for the teardown rules above (a bundle: the system is at Bevy's 16-parameter ceiling).
#[derive(bevy::ecs::system::SystemParam)]
pub struct ReplaceTeardownParams<'w> {
    pub replace_load: ResMut<'w, ReplaceLoad>,
    pub delayed_events: ResMut<'w, DelayedEventQueue>,
    pub pending_spawns: ResMut<'w, PendingEntitySpawns>,
    pub player_slots: ResMut<'w, PlayerSlots>,
    pub pending_particles: ResMut<'w, PendingParticleEffects>,
    pub particle_pool: ResMut<'w, ParticlePool>,
}
