//! Fixed-tick plan, Phase 2 (`planning/features/gameplay_fixed_tick_pipeline.md`, finding 4): a polled edge (`just_pressed`) read by a
//! `FixedUpdate` system is lost on a frame that runs no tick and seen twice on a frame that runs two. `SimInput` latches the frame's
//! edges in `BeforeFixedMainLoop` and clears them at the end of each tick, so a press is applied exactly once, by the next tick.
//!
//! The harness has no `InputPlugin`, so `ButtonInput` is never cleared between frames by itself: `new_frame` does what Bevy's
//! `PreUpdate` does (the key comes back up and the edges are cleared), then a test presses.

use bevy::input::gamepad::GamepadButton;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

use ironhold_core::capabilities::player::{BoundGamepad, CharacterController};
use ironhold_core::runtime::sim_input::SimInput;
use ironhold_core::runtime::sim_tick::SimTick;
use ironhold_core::runtime::{
    unclaimed_gamepad_trigger_system, InputAction, InputActionMessage, LoadedGamepadBindings, PauseHold, PendingJoinGamepad, SimClock,
};
use ironhold_core::schema::player::InputMap;
use ironhold_core::schema::AppState;

mod support;
use support::{connect_test_gamepad, press_gamepad_button, setup_test_app};

#[derive(Resource, Default)]
struct Counts {
    jumps: u32,
    runs: u32,
}

/// Counts the `Jump` and `Run(true)` messages the translator wrote this tick (runs in `FixedLast`, after every fixed system of the tick).
fn count_actions(mut reader: MessageReader<InputActionMessage>, mut counts: ResMut<Counts>) {
    for message in reader.read() {
        match message.action {
            InputAction::Jump(true) => counts.jumps += 1,
            InputAction::Run(true) => counts.runs += 1,
            _ => {}
        }
    }
}

fn controller() -> CharacterController {
    CharacterController {
        walk_speed: 5.0, run_speed: 8.0, rot_speed: 2.0,
        inputs: InputMap::default(),
        is_running: false, jump_velocity: 5.94, double_jump_enabled: false,
        double_jump_velocity: 5.94, jumps_used: 0, max_jumps: 1,
        collider_radius: 0.4, ground_cast_length: 0.3, max_walkable_slope_deg: 45.0,
        coyote_time_secs: 0.1, coyote_ticks_remaining: 0, idle_drag: 0.8,
        jump_air_grace: 0, jump_liftoff_y: None,
    }
}

fn app_with_cadence(hz: f64) -> App {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / hz)));
    app.init_resource::<Counts>().add_systems(FixedLast, count_actions);
    app
}

/// A test app at `hz` frames per second, with one player (bound to `pad` when given) and the counters. Warmed up past the first
/// `update()`, which runs no tick.
fn app_at(hz: f64, pad: Option<Entity>) -> App {
    let mut app = app_with_cadence(hz);
    for _ in 0..3 {
        app.update();
    }
    let mut player = app.world_mut().spawn((Transform::default(), controller()));
    if let Some(pad) = pad {
        player.insert(BoundGamepad(Some(pad)));
    }
    app.update();
    app
}

fn jumps(app: &App) -> u32 {
    app.world().resource::<Counts>().jumps
}

fn runs(app: &App) -> u32 {
    app.world().resource::<Counts>().runs
}

fn ticks(app: &App) -> u64 {
    app.world().resource::<SimTick>().0
}

/// What the keyboard does between two taps, and what Bevy's `PreUpdate` does at the start of every frame: the key comes back up (so the next
/// `press` is a new edge: `ButtonInput::press` is a no-op on a key that is still held) and the edges of the previous frame are gone.
fn new_frame(app: &mut App) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release_all();
    keys.clear();
}

fn press_key(app: &mut App, key: KeyCode) {
    new_frame(app);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
}

fn press_jump_key(app: &mut App) {
    press_key(app, KeyCode::Space);
}

/// Steps the 144 Hz app to a frame that ran a tick, so that the **next** frame is guaranteed to run none (the accumulated overstep is under
/// 6.95 ms after a tick, and a frame adds 6.94 ms to a 15.6 ms period). Deterministic: no retry loop, no dependence on the warm-up count.
fn step_to_just_after_a_tick(app: &mut App) {
    for _ in 0..20 {
        let before = ticks(app);
        new_frame(app);
        app.update();
        if ticks(app) != before {
            return;
        }
    }
    panic!("a 144 Hz run must run a tick within 20 frames");
}

#[test]
fn a_jump_key_pressed_on_a_frame_with_no_tick_is_applied_by_the_next_tick_exactly_once() {
    let mut app = app_at(144.0, None);
    step_to_just_after_a_tick(&mut app);
    let (before_jumps, before_ticks) = (jumps(&app), ticks(&app));
    press_jump_key(&mut app);
    app.update();
    assert_eq!(ticks(&app), before_ticks, "the frame after a tick runs none at 144 Hz");
    assert_eq!(jumps(&app), before_jumps, "no tick ran, so no jump yet");
    // The next frames carry no press; the first one that runs a tick must apply the latched jump.
    for _ in 0..4 {
        new_frame(&mut app);
        app.update();
        if ticks(&app) != before_ticks {
            break;
        }
    }
    assert_eq!(jumps(&app) - before_jumps, 1, "a press on a frame with no tick must still jump, once");
}

#[test]
fn a_jump_key_pressed_on_a_frame_with_two_ticks_is_applied_once_by_the_first_tick() {
    let mut app = app_at(30.0, None);
    let mut found = false;
    for _ in 0..60 {
        press_jump_key(&mut app);
        let (before_jumps, before_ticks) = (jumps(&app), ticks(&app));
        app.update();
        let ran = ticks(&app) - before_ticks;
        if ran >= 2 {
            assert_eq!(jumps(&app) - before_jumps, 1, "{ran} ticks ran, but the press is one jump");
            found = true;
            break;
        }
    }
    assert!(found, "a 30 Hz run must have a frame with two or more ticks");
}

#[test]
fn a_gamepad_jump_pressed_on_a_frame_with_no_tick_is_applied_by_the_next_tick_exactly_once() {
    let mut app = app_with_cadence(144.0);
    let pad = connect_test_gamepad(&mut app);
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().spawn((Transform::default(), controller(), BoundGamepad(Some(pad))));
    app.update();
    step_to_just_after_a_tick(&mut app);
    let (before_jumps, before_ticks) = (jumps(&app), ticks(&app));
    press_gamepad_button(&mut app, pad, GamepadButton::South);
    app.update();
    assert_eq!(ticks(&app), before_ticks, "the frame after a tick runs none at 144 Hz");
    for _ in 0..4 {
        app.update();
        if ticks(&app) != before_ticks {
            break;
        }
    }
    assert_eq!(jumps(&app) - before_jumps, 1, "a gamepad press on a frame with no tick must still jump, once");
}

#[test]
fn a_run_key_pressed_on_a_frame_with_two_ticks_toggles_once() {
    // `Toggle` run mode (the default) acts on the press edge. At 30 fps every frame runs two or more ticks, so the old per-tick
    // `just_pressed` read toggled the run on and straight off again.
    let mut app = app_at(30.0, None);
    let mut found = false;
    for _ in 0..60 {
        press_key(&mut app, KeyCode::ShiftLeft);
        let (before_runs, before_ticks) = (runs(&app), ticks(&app));
        app.update();
        if ticks(&app) - before_ticks >= 2 {
            assert_eq!(runs(&app) - before_runs, 1, "one press of the run key is one toggle");
            found = true;
            break;
        }
    }
    assert!(found, "a 30 Hz run must have a frame with two or more ticks");
}

#[test]
fn a_jump_pressed_while_the_clock_is_held_does_not_fire_after_resume() {
    // Before the control tick of Phase 4 a held clock runs zero ticks: unioned edges would otherwise fire on the first tick after Resume
    // (today they are dropped).
    let mut app = app_at(64.0, None);
    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
    app.update();
    app.update();
    let before = jumps(&app);
    press_jump_key(&mut app);
    app.update();
    app.update();
    new_frame(&mut app);
    app.world_mut().resource_mut::<SimClock>().release(PauseHold::Menu);
    for _ in 0..10 {
        new_frame(&mut app);
        app.update();
    }
    assert_eq!(jumps(&app), before, "a press made while held must not fire after Resume");
}

#[test]
fn a_jump_pressed_every_frame_still_jumps_once_per_press_at_every_frame_rate() {
    // Press on every frame (a new edge each frame): every press lands in exactly one tick, whatever the cadence, never dropped, never doubled.
    for hz in [30.0, 64.0, 144.0] {
        let mut app = app_at(hz, None);
        let before = jumps(&app);
        let frames = 120;
        for _ in 0..frames {
            press_jump_key(&mut app);
            app.update();
        }
        new_frame(&mut app);
        for _ in 0..4 {
            app.update();
        }
        let applied = jumps(&app) - before;
        let ticks_ran = ticks(&app);
        assert!(applied > 0, "{hz} Hz: no jump at all");
        // At 144 Hz several presses share one tick (they merge into one jump); at 30 Hz each frame has several ticks but one press is one jump.
        // So the count is the number of frames that had a tick or were latched into the next one: never more than the frames pressed.
        assert!(applied <= frames, "{hz} Hz: {applied} jumps from {frames} presses ({ticks_ran} ticks)");
        if hz <= 64.0 {
            assert_eq!(applied, frames, "{hz} Hz: every press (one per frame, each frame has a tick) is exactly one jump");
        }
    }
}

#[test]
fn a_gamepad_press_survives_the_pad_binding_in_the_same_tick() {
    // The latch is keyed by the pad's `Entity`, not by player: `gamepad_bind_system` runs in the tick, after capture, so a press made on
    // the frame a pad binds must still reach its new owner. The bind is emulated by a `FixedFirst` system (after capture, before the
    // translator). The player is spawned *unbound* and the press and the bind land in the very same `update()`.
    fn bind_now(mut players: Query<&mut BoundGamepad>, pads: Query<Entity, With<Gamepad>>) {
        for mut bound in &mut players {
            if bound.0.is_none() {
                bound.0 = pads.iter().next();
            }
        }
    }
    let mut app = app_with_cadence(64.0);
    app.add_systems(FixedFirst, bind_now);
    let pad = connect_test_gamepad(&mut app);
    for _ in 0..3 {
        app.update();
    }
    let player = app.world_mut().spawn((Transform::default(), controller(), BoundGamepad(None))).id();
    let before = jumps(&app);
    press_gamepad_button(&mut app, pad, GamepadButton::South);
    app.update();
    assert_eq!(app.world().get::<BoundGamepad>(player).unwrap().0, Some(pad), "the pad bound in that tick");
    assert_eq!(jumps(&app) - before, 1, "the press made on the frame the pad bound must jump");
}

#[test]
fn a_join_press_on_a_frame_with_no_tick_does_not_make_the_new_player_jump() {
    // `South` is both the join button of `local_coop_demo` and the default gamepad jump. On a frame with no tick the latched edge outlives
    // that frame's `Update`, where the join spawns the new player already bound to the pad: without consuming the edge at the join, the
    // joiner's first tick would find it and jump.
    fn spawn_joiner(pending: Res<PendingJoinGamepad>, mut commands: Commands) {
        if let Some(pad) = pending.0 {
            commands.spawn((Transform::default(), controller(), BoundGamepad(Some(pad))));
        }
    }
    let mut app = app_with_cadence(144.0);
    // No ordering edge needed: the join trigger runs in the capture layer, before all of `Update`.
    app.add_systems(Update, spawn_joiner);
    app.insert_resource(LoadedGamepadBindings(std::collections::BTreeMap::from([("South".to_string(), "join".to_string())])));
    let pad = connect_test_gamepad(&mut app);
    for _ in 0..3 {
        app.update();
    }
    // The harness project does not exist (its load fails and queues `LoadFailed`): `force_app_state` puts the app in game and drops that.
    support::force_app_state(&mut app, AppState::InGame);
    step_to_just_after_a_tick(&mut app);
    assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::InGame, "the join trigger only runs in game");
    let (before_jumps, before_ticks) = (jumps(&app), ticks(&app));
    press_gamepad_button(&mut app, pad, GamepadButton::South);
    app.update();
    assert_eq!(ticks(&app), before_ticks, "the frame after a tick runs none at 144 Hz");
    let joiners = app.world_mut().query::<&CharacterController>().iter(app.world()).count();
    assert_eq!(joiners, 1, "the unclaimed pad's press must have joined a player in that frame's Update");
    for _ in 0..4 {
        app.update();
        if ticks(&app) != before_ticks {
            break;
        }
    }
    assert_ne!(ticks(&app), before_ticks, "a tick ran after the join frame");
    assert_eq!(jumps(&app), before_jumps, "the join press must not also make the new player jump");
}

#[test]
fn the_capture_runs_before_the_fixed_loop_and_the_clears_are_ordered_in_fixed_last() {
    let mut app = setup_test_app();
    let fixed_last = support::inspect_schedule(&mut app, FixedLast);
    assert!(
        fixed_last.systems.iter().any(|s| s.short == "clear_sim_input_edges"),
        "the latch is emptied at the end of every tick"
    );
    let fixed_first = support::inspect_schedule(&mut app, FixedFirst);
    assert!(fixed_first.systems.iter().any(|s| s.short == "advance_sim_tick"), "SimTick advances in FixedFirst");
    let before_loop = support::inspect_schedule(&mut app, RunFixedMainLoop);
    assert!(
        before_loop.systems.iter().any(|s| s.short == "sim_input_capture_system"),
        "the capture runs once per frame in RunFixedMainLoop (BeforeFixedMainLoop), not in a tick"
    );
}

/// The `FixedMain` guard exists in debug builds only (its two systems are registered under `cfg(debug_assertions)`).
#[cfg(debug_assertions)]
#[test]
fn the_guard_is_raised_in_fixed_first_and_dropped_after_the_clear_in_fixed_last() {
    let mut app = setup_test_app();
    let fixed_last = support::inspect_schedule(&mut app, FixedLast);
    assert!(
        fixed_last.last_pos("clear_sim_input_edges") < fixed_last.first_pos("leave_fixed_main"),
        "the latch is emptied before the FixedMain guard drops"
    );
    let fixed_first = support::inspect_schedule(&mut app, FixedFirst);
    assert!(fixed_first.systems.iter().any(|s| s.short == "enter_fixed_main"), "the guard is raised in FixedFirst");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "SimInput was read outside FixedMain")]
fn reading_the_latch_outside_fixed_main_panics_in_tests() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = app_at(64.0, None);
    // Not through `support::run_input_translator_once`: this run has no `FixedMain` guard raised.
    app.world_mut().run_system_once(ironhold_core::runtime::input_translator_system).unwrap();
}

/// Drives a Replace-mode scene load (same shape as `pause_tests::drive_replace_load`), a frame at a time with the keyboard released.
fn drive_replace_load(app: &mut App) {
    use ironhold_core::runtime::SceneHandleV2;
    use ironhold_core::schema::{GameSceneV2, ProjectConfig, ProjectConfigHandle};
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
        new_frame(app);
        app.update();
    }
}

#[test]
fn a_replace_load_drops_a_key_latched_in_the_old_scene() {
    // A Retry key that is also jump: pressed on a frame with no tick, the latch outlives that frame's `Update`. The load that the key triggers
    // spawns the new world in a later frame that also runs no tick (1000 Hz: a tick every ~15 frames), so without the clear the new player's first
    // step would find the press and jump.
    let mut app = app_at(1000.0, None);
    step_to_just_after_a_tick(&mut app);
    let before_ticks = ticks(&app);
    press_jump_key(&mut app);
    app.update();
    assert!(!app.world().resource::<SimInput>().is_empty(), "the press is latched on a frame with no tick");
    drive_replace_load(&mut app);
    assert_eq!(ticks(&app), before_ticks, "no tick ran during the load frames, so only the load can have dropped the press");
    assert!(app.world().resource::<SimInput>().is_empty(), "a Replace-mode load starts with no pending input edge");
}
