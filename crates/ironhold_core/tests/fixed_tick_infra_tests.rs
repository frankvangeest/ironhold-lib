//! Fixed-tick plan, Phase 4a (`planning/features/gameplay_fixed_tick_pipeline.md`): the infrastructure under the sim move.
//!
//! * the `SimActive` latch is written once per tick in `FixedFirst`, before `advance_sim_tick`, from the clock and `Time<Virtual>`;
//! * a tick with the latch off steps no physics, advances no `SimTick` and moves no timer (the spike: a held clock runs zero ticks today, so
//!   these tests force the latch by holding the clock and calling `FixedMain` directly, as the control tick of Phase 4b will);
//! * a Resume in the middle of a tick (the latch was written before it) runs no physics step that tick;
//! * `CollisionEventQueue` keeps Rapier's collisions for the world readers, and a Replace-mode load drops the old scene's.

use bevy::ecs::system::RunSystemOnce;
use bevy::app::FixedMain;
use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use bevy_rapier3d::rapier::geometry::CollisionEventFlags;

use ironhold_core::capabilities::physics::CollisionEventQueue;
use ironhold_core::runtime::scene_manager::DelayedEventQueue;
use ironhold_core::runtime::sim_tick::{SimActive, SimTick};
use ironhold_core::runtime::{PauseHold, SceneHandleV2, SimClock};
use ironhold_core::schema::{AppState, GameSceneV2, ProjectConfig, ProjectConfigHandle};

mod support;
use support::setup_test_app;

fn ticks(app: &App) -> u64 {
    app.world().resource::<SimTick>().0
}

fn active(app: &App) -> bool {
    app.world().resource::<SimActive>().0
}

/// One `FixedMain` run, outside the frame loop: a tick (or a control tick) on demand.
fn fixed_main(app: &mut App) {
    // What `run_fixed_main_schedule` does around `FixedMain`: the generic `Time` is `Time<Fixed>` with a one-tick delta inside it.
    let world = app.world_mut();
    let step = world.resource::<Time<Fixed>>().timestep();
    world.resource_mut::<Time<Fixed>>().advance_by(step);
    let fixed = world.resource::<Time<Fixed>>().as_generic();
    *world.resource_mut::<Time>() = fixed;
    world.run_schedule(FixedMain);
    let virtual_time = world.resource::<Time<Virtual>>().as_generic();
    *world.resource_mut::<Time>() = virtual_time;
}

fn hold_menu(app: &mut App) {
    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
}

/// Releases the hold. Since Phase 4c `apply_sim_clock_system` runs in the tick, so `Time<Virtual>` is unpaused by the first tick after the
/// release, which still latches off (the latch reads `Time<Virtual>` live at its start): that tick is run here, so the next one is active.
fn release_menu(app: &mut App) {
    app.world_mut().resource_mut::<SimClock>().release(PauseHold::Menu);
    fixed_main(app);
}

/// A falling ball in a world with gravity, warmed up so Rapier owns it.
fn app_with_falling_ball() -> (App, Entity) {
    let mut app = setup_test_app();
    let ball = app
        .world_mut()
        .spawn((
            Transform::from_xyz(0.0, 50.0, 0.0),
            RigidBody::Dynamic,
            Collider::ball(0.5),
            Velocity::default(),
        ))
        .id();
    for _ in 0..3 {
        app.update();
    }
    (app, ball)
}

fn y(app: &App, e: Entity) -> f32 {
    app.world().get::<Transform>(e).unwrap().translation.y
}

#[test]
fn the_latch_follows_the_clock_and_gates_the_sim_tick() {
    let mut app = setup_test_app();
    app.update();
    app.world_mut().run_schedule(FixedFirst);
    assert!(active(&app), "a running clock latches active");
    let running = ticks(&app);

    hold_menu(&mut app);
    app.world_mut().run_schedule(FixedFirst);
    assert!(!active(&app), "a held clock latches inactive");
    assert_eq!(ticks(&app), running, "an inactive tick does not advance SimTick");

    // Only `FixedFirst` runs here (no `apply_sim_clock_system` ever paused `Time<Virtual>`), so the plain release is enough.
    app.world_mut().resource_mut::<SimClock>().release(PauseHold::Menu);
    app.world_mut().run_schedule(FixedFirst);
    assert!(active(&app));
    assert_eq!(ticks(&app), running + 1, "an active tick advances SimTick by one");

    // `Time<Virtual>` paused on its own (the clock says running) also latches inactive: `SimActive` is the conjunction.
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    app.world_mut().run_schedule(FixedFirst);
    assert!(!active(&app), "a paused Time<Virtual> latches inactive");
    assert_eq!(ticks(&app), running + 1);
}

#[test]
fn rapier_does_not_step_in_a_tick_with_the_latch_off_and_steps_when_it_is_on() {
    let (mut app, ball) = app_with_falling_ball();
    // Warm run: the ball falls while the latch is on, so the precondition (the test world really steps) is proved, not assumed.
    let start = y(&app, ball);
    for _ in 0..4 {
        fixed_main(&mut app);
    }
    let after_active = y(&app, ball);
    assert!(after_active < start, "precondition: the ball falls in active ticks ({start} -> {after_active})");

    hold_menu(&mut app);
    let tick_before = ticks(&app);
    for _ in 0..6 {
        fixed_main(&mut app);
    }
    assert!(!active(&app));
    assert_eq!(y(&app, ball), after_active, "no physics step in a tick with the latch off");
    assert_eq!(ticks(&app), tick_before, "SimTick does not advance either");

    release_menu(&mut app);
    for _ in 0..4 {
        fixed_main(&mut app);
    }
    assert!(y(&app, ball) < after_active, "the ball falls again once the clock runs");
}

#[test]
fn no_timer_moves_in_a_tick_with_the_latch_off() {
    let mut app = setup_test_app();
    app.update();
    app.world_mut().resource_mut::<DelayedEventQueue>().0.push((0.5, "test.delayed".to_string()));
    hold_menu(&mut app);
    for _ in 0..8 {
        fixed_main(&mut app);
    }
    assert_eq!(
        app.world().resource::<DelayedEventQueue>().0[0].0,
        0.5,
        "a delayed-event timer does not count in a tick with the latch off"
    );
    release_menu(&mut app);
    fixed_main(&mut app);
    assert!(app.world().resource::<DelayedEventQueue>().0[0].0 < 0.5, "it counts again when the latch is on");
}

/// Releases the clock in the middle of a tick, after `FixedFirst` latched it and before Rapier's `SyncBackend`.
fn resume_mid_tick(mut clock: ResMut<SimClock>) {
    clock.release(PauseHold::Menu);
}

#[test]
fn a_resume_in_the_middle_of_a_tick_runs_no_physics_step_that_tick() {
    let (mut app, ball) = app_with_falling_ball();
    for _ in 0..2 {
        fixed_main(&mut app);
    }
    hold_menu(&mut app);
    // Registered after the world is warm: runs in `FixedUpdate`, before the Rapier sets.
    app.add_systems(FixedUpdate, resume_mid_tick.before(PhysicsSet::SyncBackend));
    let at_pause = y(&app, ball);
    let tick_before = ticks(&app);
    fixed_main(&mut app);
    assert!(app.world().resource::<SimClock>().is_running(), "the clock was released inside the tick");
    assert!(!active(&app), "but the latch was written before it: still inactive for this tick");
    assert_eq!(y(&app, ball), at_pause, "so the tick that resumed steps no physics");
    assert_eq!(ticks(&app), tick_before, "and does not advance SimTick");
    fixed_main(&mut app);
    assert!(active(&app));
    assert!(y(&app, ball) < at_pause, "the next tick steps");
}

fn collision(a: Entity, b: Entity) -> CollisionEvent {
    CollisionEvent::Started(a, b, CollisionEventFlags::SENSOR)
}

/// What the world readers would see: the queue length at the end of the `World` group, recorded by a probe in the group.
#[derive(Resource, Default)]
struct SeenByWorldReaders(Vec<usize>);

fn probe_world_readers(queue: Res<CollisionEventQueue>, mut seen: ResMut<SeenByWorldReaders>) {
    seen.0.push(queue.0.len());
}

#[test]
fn a_collision_is_queued_at_the_head_of_the_tick_and_cleared_after_the_world_readers() {
    use ironhold_core::runtime::schedule::GameStreamSet;
    let mut app = setup_test_app();
    app.update();
    app.init_resource::<SeenByWorldReaders>();
    // Inside `World`, after the real readers and before the clear: ordered `.before` the clear system by sitting in the set's first slot is not
    // enough, so run it as a member of `World` after `trigger_zone_system`.
    app.add_systems(
        FixedUpdate,
        probe_world_readers
            .in_set(GameStreamSet::World)
            .after(ironhold_core::capabilities::trigger_zone::trigger_zone_system)
            .before(ironhold_core::capabilities::physics::clear_collision_events_system),
    );
    let a = app.world_mut().spawn_empty().id();
    let b = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<Messages<CollisionEvent>>().write(collision(a, b));
    fixed_main(&mut app);
    assert_eq!(
        app.world().resource::<SeenByWorldReaders>().0,
        vec![1],
        "the tick's own drain moved the message into the queue before the world readers ran"
    );
    assert!(
        app.world().resource::<CollisionEventQueue>().0.is_empty(),
        "and an active tick clears the queue after them"
    );
}

#[test]
fn a_tick_with_the_latch_off_keeps_the_queued_collisions() {
    let mut app = setup_test_app();
    app.update();
    let a = app.world_mut().spawn_empty().id();
    let b = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<Messages<CollisionEvent>>().write(collision(a, b));
    hold_menu(&mut app);
    fixed_main(&mut app);
    assert_eq!(
        app.world().resource::<CollisionEventQueue>().0.len(),
        1,
        "drained (ungated) but not cleared (the readers did not run): the collision waits for the next active tick"
    );
    release_menu(&mut app);
    fixed_main(&mut app);
    assert!(app.world().resource::<CollisionEventQueue>().0.is_empty());
}

fn drive_replace_load(app: &mut App) {
    let config_handle = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
        schema_version: 1,
        initial_scene: "scenes/t.ron".to_string(),
        ..Default::default()
    });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str("(schema_version: 2, entities: [], ui: [])").unwrap();
    let scene_handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    for _ in 0..3 {
        app.update();
    }
}

#[test]
fn a_replace_load_drops_the_old_scenes_collisions_so_no_entered_event_reaches_the_new_scene() {
    let mut app = setup_test_app();
    // No time passes, so no tick runs during the load frames: only the load itself can drop the collisions (a tick would drain and clear them anyway).
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
    app.update();
    let a = app.world_mut().spawn_empty().id();
    let b = app.world_mut().spawn_empty().id();
    // One collision already queued, one still a message that the next tick's drain has not moved.
    app.world_mut().resource_mut::<CollisionEventQueue>().0.push(collision(a, b));
    app.world_mut().resource_mut::<Messages<CollisionEvent>>().write(collision(a, b));
    let tick_before = ticks(&app);
    drive_replace_load(&mut app);
    assert_eq!(ticks(&app), tick_before, "precondition: no tick ran during the load frames");
    assert!(app.world().resource::<CollisionEventQueue>().0.is_empty(), "the queue is dropped by the load");
    app.world_mut().run_system_once(ironhold_core::capabilities::physics::drain_collision_events_system).unwrap();
    assert!(
        app.world().resource::<CollisionEventQueue>().0.is_empty(),
        "the pending message is dropped too, so the next drain brings nothing from the old world"
    );
}

#[test]
fn pause_then_replace_load_then_resume_latches_active_again() {
    let mut app = setup_test_app();
    app.update();
    hold_menu(&mut app);
    app.world_mut().run_schedule(FixedFirst);
    assert!(!active(&app));
    drive_replace_load(&mut app); // `spawn_scene_v2` releases the Menu hold and `apply_sim_clock_system` unpauses `Time<Virtual>`; the frame-loop version is below
    assert!(app.world().resource::<SimClock>().is_running());
    app.world_mut().run_schedule(FixedFirst);
    assert!(active(&app), "after the load the next tick is active: the pause cannot outlive a Replace load through the latch");
}

// ---------------------------------------------------------------------------------------------------------------------
// The gates on the rest of the tick: each must stop moving things when the latch is off (a mutation that drops one fails here).
// ---------------------------------------------------------------------------------------------------------------------

fn stat_def() -> ironhold_core::schema::StatDef {
    ironhold_core::schema::StatDef { base: 1.0, min: 0.0, max: 100.0, soft_max: None, regen_rate: 0.0, regen_delay: 0.0, thresholds: vec![] }
}

#[test]
fn the_stat_cooldown_and_motion_groups_do_not_move_in_a_tick_with_the_latch_off() {
    use ironhold_core::capabilities::action_bar::CooldownMap;
    use ironhold_core::capabilities::motion::Motion;
    use ironhold_core::schema::{ActiveModifier, LiveStat, LoadedStats};
    let mut app = setup_test_app();
    app.update();
    app.world_mut().resource_mut::<CooldownMap>().0.insert("1".to_string(), (0.5, 0.5));
    let mut hp = LiveStat::new(stat_def());
    hp.active_modifiers.push(ActiveModifier { key: "buff".to_string(), remaining_secs: Some(0.5) });
    let mut stats = LoadedStats::default();
    stats.0.insert("hp".to_string(), hp);
    app.world_mut().insert_resource(stats);
    let spinner = app
        .world_mut()
        .spawn((Transform::default(), Motion { rotate: Vec3::new(0.0, 2.0, 0.0), ..default() }))
        .id();

    hold_menu(&mut app);
    for _ in 0..6 {
        fixed_main(&mut app);
    }
    assert_eq!(app.world().resource::<CooldownMap>().0["1"].0, 0.5, "the cooldown group (Stats) does not count with the latch off");
    let remaining = app.world().resource::<LoadedStats>().0["hp"].active_modifiers[0].remaining_secs;
    assert_eq!(remaining, Some(0.5), "the modifier timer (Stats) does not count with the latch off");
    assert_eq!(app.world().get::<Transform>(spinner).unwrap().rotation, Quat::IDENTITY, "`motion` (the gated tail) does not run with the latch off");

    release_menu(&mut app);
    fixed_main(&mut app);
    assert!(app.world().resource::<CooldownMap>().0["1"].0 < 0.5, "they all run when the latch is on");
    assert!(app.world().resource::<LoadedStats>().0["hp"].active_modifiers[0].remaining_secs.unwrap() < 0.5);
    assert_ne!(app.world().get::<Transform>(spinner).unwrap().rotation, Quat::IDENTITY);
}

#[test]
fn the_movement_chain_is_gated_and_the_speed_update_runs_before_the_movement() {
    use ironhold_core::capabilities::player::SpeedMultiplier;
    use ironhold_core::schema::{LiveStat, LoadedStats};
    let mut app = setup_test_app();
    app.update();
    let mut speed = LiveStat::new(stat_def());
    speed.current = 3.0;
    let mut stats = LoadedStats::default();
    stats.0.insert("player_speed".to_string(), speed);
    app.world_mut().insert_resource(stats);
    let player = app.world_mut().spawn(SpeedMultiplier(1.0)).id();

    hold_menu(&mut app);
    fixed_main(&mut app);
    assert_eq!(app.world().get::<SpeedMultiplier>(player).unwrap().0, 1.0, "the movement chain (with the speed update) is gated by the latch");
    release_menu(&mut app);
    fixed_main(&mut app);
    assert!(app.world().get::<SpeedMultiplier>(player).unwrap().0 > 1.0, "and runs when the latch is on");

    // Order: the speed update is before `player_movement_system` in the movement chain.
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    let pos = |n: &str| fixed.order.iter().position(|s| s.ends_with(n)).unwrap_or_else(|| panic!("{n} not in FixedUpdate"));
    assert!(pos("update_player_speed_system") < pos("player_movement_system"));
}

// ---------------------------------------------------------------------------------------------------------------------
// Phase 4b: the control tick through the real frame loop (the 4a follow-ups that needed it).
// ---------------------------------------------------------------------------------------------------------------------

/// The 4a spike ran the deadlock case with the latch forced by hand. Here the frame loop does it: a pause, a Replace-mode load while held, then
/// ordinary frames. The control tick runs while the clock is held; `spawn_scene_v2` releases the `Menu` hold in `Update` but only
/// `apply_sim_clock_system` unpauses `Time<Virtual>` (also in `Update`), so the next frame runs ticks again and `SimTick` advances.
#[test]
fn pause_then_replace_load_then_resume_through_the_frame_loop_runs_active_ticks_again() {
    let mut app = setup_test_app();
    for _ in 0..4 {
        app.update();
    }
    hold_menu(&mut app);
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().resource::<Time<Virtual>>().is_paused(), "the hold paused Time<Virtual>");
    let held = ticks(&app);
    drive_replace_load(&mut app);
    assert!(app.world().resource::<SimClock>().is_running(), "the Replace load released the Menu hold");
    assert!(!app.world().resource::<Time<Virtual>>().is_paused(), "and `apply_sim_clock_system` unpaused Time<Virtual> in the load frame");
    for _ in 0..4 {
        app.update();
    }
    assert!(active(&app), "after the load the next tick is active");
    assert!(ticks(&app) > held, "SimTick advances again through the frame loop: the pause cannot outlive a Replace load");
}

/// `?static=1` (the screenshot harness) holds the clock for the whole run, so the control tick now runs every frame. The always-run row must not
/// move anything on its own: no physics step, no timer, no `SimTick`, no event.
#[test]
fn a_static_hold_runs_control_ticks_that_move_nothing() {
    use ironhold_core::capabilities::action_bar::CooldownMap;
    use ironhold_core::capabilities::motion::Motion;
    use ironhold_core::runtime::GameEvent;
    let (mut app, ball) = app_with_falling_ball();
    app.world_mut().resource_mut::<CooldownMap>().0.insert("1".to_string(), (0.5, 0.5));
    app.world_mut().resource_mut::<DelayedEventQueue>().0.push((0.5, "test.delayed".to_string()));
    let spinner = app.world_mut().spawn((Transform::default(), Motion { rotate: Vec3::new(0.0, 2.0, 0.0), ..default() })).id();
    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Static);
    app.update();
    let at = y(&app, ball);
    let tick_at = ticks(&app);
    let events_at = app.world().resource::<Messages<GameEvent>>().len();
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(y(&app, ball), at, "no physics step under a static hold");
    assert_eq!(ticks(&app), tick_at, "no SimTick");
    assert_eq!(app.world().resource::<CooldownMap>().0["1"].0, 0.5, "no cooldown moves");
    assert_eq!(app.world().resource::<DelayedEventQueue>().0[0].0, 0.5, "no delayed event moves");
    assert_eq!(app.world().get::<Transform>(spinner).unwrap().rotation, Quat::IDENTITY, "no motion");
    assert_eq!(app.world().resource::<Messages<GameEvent>>().len(), events_at, "and the control tick emits no event on its own");
}
