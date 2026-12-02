//! Fixed-tick plan, Phase 4c (`planning/features/gameplay_fixed_tick_pipeline.md`): the interpreters, `Execute` and `PostExecute` run in the tick.
//!
//! * `scene.ready` is the first event the new scene's rules read, at every frame rate (the `SceneReadyWatermark`), and its actions run before the
//!   behaviours' `entry_actions`;
//! * the payloads that travel with a click (the bag menu's quantities, the pad of a hot join) survive a frame with no tick and none outlives the first tick
//!   that reads its event;
//! * `LoadSceneOverlay` / `LoadScene` in one list;
//! * the control tick's `|| paused` leg: after a pause and a Replace-mode load the game resumes.
//!
//! **Every 144 Hz test asserts that `SimTick` did not advance on the frame it chose**, so it cannot pass vacuously.

use bevy::input::gamepad::GamepadButton;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

use ironhold_core::capabilities::inventory::LoadedInventoryUi;
use ironhold_core::capabilities::panel_defaults::{SELL_STACK_PREFIX, DESTROY_ITEM_PREFIX};
use ironhold_core::runtime::scene_manager::{PendingJoinGamepad, PendingSceneLoadMode, SceneHandleV2, SceneReadyWatermark};
use ironhold_core::runtime::sim_tick::SimTick;
use ironhold_core::runtime::{ActionQueue, EmitSet, GameEvent, GameplaySet, LoadedGamepadBindings, LoadedStateMachine, SceneEvent, UiEvent};
use ironhold_core::schema::project::StateMachineAsset;
use ironhold_core::schema::{Action, AppState};

mod support;
use support::{connect_test_gamepad, press_gamepad_button, setup_test_app};

#[derive(Resource, Default)]
struct Seen(Vec<String>);

/// The order the executor ran the actions in (every rule below does `EmitEvent(<name>)`, which the executor turns into a `GameEvent` of that name).
fn record(mut reader: MessageReader<GameEvent>, mut seen: ResMut<Seen>) {
    for GameEvent::Trigger(name) in reader.read() {
        seen.0.push(name.clone());
    }
}

fn tick(app: &App) -> u64 {
    app.world().resource::<SimTick>().0
}

fn app_at(hz: f64) -> App {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / hz)));
    app.init_resource::<Seen>();
    app.add_systems(Update, record);
    for _ in 0..4 {
        app.update();
    }
    app
}

fn next_frame_runs_no_tick(app: &App, hz: f64) -> bool {
    let fixed = app.world().resource::<Time<Fixed>>();
    fixed.overstep() + Duration::from_secs_f64(1.0 / hz) < fixed.timestep()
}

fn advance_to_a_frame_with_no_tick(app: &mut App, hz: f64) {
    for _ in 0..20 {
        if next_frame_runs_no_tick(app, hz) {
            return;
        }
        app.update();
    }
    panic!("no frame without a tick within 20 frames at {hz} Hz");
}

// ---------------------------------------------------------------------------------------------------------------------
// Payloads: the bag menu's quantities
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Resource, Default)]
struct QueueProbe(Vec<String>);

/// The `ActionQueue` right after the built-in pusher and before the executor takes it.
fn probe_queue(queue: Res<ActionQueue>, mut probe: ResMut<QueueProbe>) {
    probe.0.extend(queue.0.iter().map(|a| format!("{a:?}")));
}

#[test]
fn two_menu_clicks_across_a_frame_with_no_tick_carry_their_own_quantities() {
    let mut app = app_at(144.0);
    app.init_resource::<QueueProbe>();
    app.add_systems(
        FixedUpdate,
        probe_queue
            .in_set(GameplaySet::Execute)
            .after(ironhold_core::capabilities::panel_defaults::default_panel_actions_system)
            .before(ironhold_core::runtime::action_executor_system),
    );
    advance_to_a_frame_with_no_tick(&mut app, 144.0);
    let before = tick(&app);
    // What the capture layer does for two "Yes" clicks of the bag menu (a Sell N and a Destroy) that land before any tick: an event and a payload each.
    {
        let mut ui = app.world_mut().resource_mut::<LoadedInventoryUi>();
        ui.menu_action.push((SELL_STACK_PREFIX, "potion".to_string(), 5));
        ui.menu_action.push((DESTROY_ITEM_PREFIX, "potion".to_string(), 3));
    }
    app.world_mut().resource_mut::<Messages<UiEvent>>().write(UiEvent::ButtonPressed(format!("{SELL_STACK_PREFIX}potion")));
    app.world_mut().resource_mut::<Messages<UiEvent>>().write(UiEvent::ButtonPressed(format!("{DESTROY_ITEM_PREFIX}potion")));
    app.update();
    assert_eq!(tick(&app), before, "precondition: the frame ran no tick, so the payloads waited");
    assert_eq!(app.world().resource::<LoadedInventoryUi>().menu_action.len(), 2, "both quantities are still waiting");
    for _ in 0..4 {
        app.update();
        if tick(&app) != before {
            break;
        }
    }
    assert_ne!(tick(&app), before, "a tick ran");
    let queue = app.world().resource::<QueueProbe>().0.clone();
    let sell = queue.iter().find(|a| a.contains("SellItem")).unwrap_or_else(|| panic!("no SellItem pushed: {queue:?}"));
    let destroy = queue.iter().find(|a| a.contains("DestroyItem")).unwrap_or_else(|| panic!("no DestroyItem pushed: {queue:?}"));
    assert!(sell.contains("count: 5") && sell.contains("all: false"), "the sell kept its own quantity: {sell}");
    assert!(destroy.contains("count: 3") && destroy.contains("all: false"), "the destroy kept its own quantity: {destroy}");
    assert!(app.world().resource::<LoadedInventoryUi>().menu_action.is_empty(), "nothing is left over after the tick");
}

#[test]
fn a_leftover_payload_is_cleared_at_the_end_of_the_first_tick_that_reads_the_events() {
    // A quantity whose event never came (a rule owned it, it was dropped, a test left it): it must not reach a later click.
    let mut app = app_at(64.0);
    app.world_mut().resource_mut::<LoadedInventoryUi>().menu_action.push((SELL_STACK_PREFIX, "gem".to_string(), 7));
    app.world_mut().resource_mut::<PendingJoinGamepad>().0 = Some(Entity::from_raw_u32(99).unwrap());
    app.update();
    assert!(app.world().resource::<LoadedInventoryUi>().menu_action.is_empty());
    assert_eq!(app.world().resource::<PendingJoinGamepad>().0, None, "a keyboard-triggered join after this tick gets no stale pad");
}

// ---------------------------------------------------------------------------------------------------------------------
// Payloads: the hot-join pad
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Resource, Default)]
struct JoinSeen {
    pad: Vec<Option<Entity>>,
}

fn record_join_pad(pending: Res<PendingJoinGamepad>, mut seen: ResMut<JoinSeen>) {
    seen.pad.push(pending.0);
}

#[test]
fn two_pads_pressing_join_across_frames_with_no_tick_give_one_event_one_join_and_the_right_pad() {
    // 288 Hz: four frames per tick, so two pads can press on two different frames before any tick runs.
    let mut app = app_at(288.0);
    app.init_resource::<JoinSeen>();
    app.add_systems(FixedUpdate, record_join_pad.before(GameplaySet::Interpret));
    app.insert_resource(LoadedGamepadBindings(std::collections::BTreeMap::from([("South".to_string(), "join".to_string())])));
    let pad_a = connect_test_gamepad(&mut app);
    let pad_b = connect_test_gamepad(&mut app);
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().insert_resource(State::new(AppState::InGame));
    // Sorted capture order is by entity index: pad_a was created first.
    assert!(pad_a.index() < pad_b.index());
    for _ in 0..8 {
        if app.world().resource::<Time<Fixed>>().overstep() < Duration::from_millis(2) {
            break;
        }
        app.update();
    }
    advance_to_a_frame_with_no_tick(&mut app, 288.0);
    let before = tick(&app);
    let join_events = |app: &App| {
        app.world()
            .resource::<Messages<UiEvent>>()
            .iter_current_update_messages()
            .filter(|e| matches!(e, UiEvent::ButtonPressed(t) if t == "join"))
            .count()
    };
    let mut total_join_events = 0;
    press_gamepad_button(&mut app, pad_b, GamepadButton::South);
    app.update();
    assert_eq!(tick(&app), before, "precondition: the first press frame ran no tick");
    total_join_events += join_events(&app);
    assert_eq!(app.world().resource::<PendingJoinGamepad>().0, Some(pad_b), "the first press holds the slot");
    // The second pad presses on the next frame; if that frame also runs no tick the slot is still taken and the press is not serviced.
    if next_frame_runs_no_tick(&app, 288.0) {
        press_gamepad_button(&mut app, pad_a, GamepadButton::South);
        app.update();
        assert_eq!(tick(&app), before, "precondition: the second press frame ran no tick either");
        total_join_events += join_events(&app).saturating_sub(total_join_events);
        assert_eq!(app.world().resource::<PendingJoinGamepad>().0, Some(pad_b), "the slot still names the first pad: one join per tick window");
    }
    for _ in 0..6 {
        app.update();
        if tick(&app) != before {
            break;
        }
    }
    assert_eq!(total_join_events, 1, "one unclaimed-pad `UiEvent` for the whole window (the second pad's press is not serviced)");
    let seen = &app.world().resource::<JoinSeen>().pad;
    assert_eq!(seen.last().copied().flatten(), Some(pad_b), "the tick that read the event saw the first pad, not the second");
    assert_eq!(app.world().resource::<PendingJoinGamepad>().0, None, "a join with no bound rule leaves no stale pad: the tick cleared it");
}

// ---------------------------------------------------------------------------------------------------------------------
// `scene.ready` first
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Resource, Default)]
struct LoadFrame(bool);

fn behavior_asset(entry: &str) -> StateMachineAsset {
    ron::de::from_str(&format!("(schema_version: 1, initial_state: \"s\", states: [(name: \"s\", entry_actions: [EmitEvent(\"{entry}\")])])"))
        .expect("behavior asset")
}

/// What `spawn_scene_v2` does on the load frame: stamp the streams, then write `scene.ready`.
fn fake_ready(mut flag: ResMut<LoadFrame>, mut events: MessageWriter<SceneEvent>, mut watermark: ResMut<SceneReadyWatermark>, ui: Res<Messages<UiEvent>>, game: Res<Messages<GameEvent>>) {
    if std::mem::take(&mut flag.0) {
        watermark.stamp(&ui, &game);
        events.write(SceneEvent::Ready("t".to_string()));
    }
}

fn ready_rules() -> StateMachineAsset {
    ron::de::from_str(
        "(schema_version: 1, initial_state: \"a\", states: [(name: \"a\")], global_on: [\
            (event: \"ui.button_pressed:old_click\", do_actions: [EmitEvent(\"ran.old_ui\")]),\
            (event: \"old.game\", do_actions: [EmitEvent(\"ran.old_game\")]),\
            (event: \"scene.ready:t\", do_actions: [EmitEvent(\"ran.ready\")]),\
            (event: \"ui.button_pressed:new_click\", do_actions: [EmitEvent(\"ran.new_ui\")]),\
            (event: \"new.game\", do_actions: [EmitEvent(\"ran.new_game\")]),\
        ])",
    )
    .unwrap()
}

fn write_ui(app: &mut App, name: &str) {
    app.world_mut().resource_mut::<Messages<UiEvent>>().write(UiEvent::ButtonPressed(name.to_string()));
}

fn write_game(app: &mut App, name: &str) {
    app.world_mut().resource_mut::<Messages<GameEvent>>().write(GameEvent::Trigger(name.to_string()));
}

fn ran(app: &App) -> Vec<String> {
    app.world().resource::<Seen>().0.iter().filter(|n| n.starts_with("ran.")).cloned().collect()
}

/// `old_*` events wait unread when the load frame happens; `new_*` arrive after it. The step that reads `scene.ready` reads the old ones first, then
/// `scene.ready`, then the new ones.
fn run_the_load(hz: f64, load_frame_runs_no_tick: bool) -> App {
    let mut app = app_at(hz);
    app.init_resource::<LoadFrame>();
    app.add_systems(Update, fake_ready.in_set(EmitSet::Scene));
    app.world_mut().insert_resource(LoadedStateMachine(Some(ready_rules())));
    if load_frame_runs_no_tick {
        advance_to_a_frame_with_no_tick(&mut app, hz);
    }
    let before = tick(&app);
    // The old screen's leftovers, written before the load frame: an old-UI click captured and an old game event.
    write_ui(&mut app, "old_click");
    write_game(&mut app, "old.game");
    app.world_mut().resource_mut::<LoadFrame>().0 = true;
    app.update(); // the load frame
    if load_frame_runs_no_tick {
        assert_eq!(tick(&app), before, "precondition: the load frame ran no tick, so the old events are still unread when `scene.ready` is written");
    }
    // What arrives after the load: the new scene's first key and a game event.
    write_ui(&mut app, "new_click");
    write_game(&mut app, "new.game");
    for _ in 0..6 {
        app.update();
    }
    app
}

fn assert_ready_order(app: &App) {
    assert_eq!(
        ran(app),
        vec!["ran.old_ui", "ran.old_game", "ran.ready", "ran.new_ui", "ran.new_game"],
        "old leftovers, then scene.ready, then the new scene's input: {:?}",
        app.world().resource::<Seen>().0
    );
}

#[test]
fn scene_ready_is_read_before_the_new_scenes_input_at_144_hz_with_a_load_frame_that_ran_no_tick() {
    assert_ready_order(&run_the_load(144.0, true));
}

#[test]
fn scene_ready_is_read_before_the_new_scenes_input_at_60_hz() {
    assert_ready_order(&run_the_load(60.0, false));
}

#[test]
fn scene_ready_is_read_before_the_new_scenes_input_at_30_fps_with_two_ticks_per_frame() {
    assert_ready_order(&run_the_load(30.0, false));
}

#[test]
fn without_a_stamp_the_order_is_unchanged_ui_then_game_then_scene() {
    // `fsm_tests` and `audio_tests` write `Ready` directly: no stamp, so today's order.
    let mut app = app_at(64.0);
    app.world_mut().insert_resource(LoadedStateMachine(Some(ready_rules())));
    write_game(&mut app, "new.game");
    app.world_mut().resource_mut::<Messages<SceneEvent>>().write(SceneEvent::Ready("t".to_string()));
    write_ui(&mut app, "new_click");
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(ran(&app), vec!["ran.new_ui", "ran.new_game", "ran.ready"]);
}

#[test]
fn an_entity_behaviour_still_sees_scene_ready_and_its_entry_actions_come_after_the_scene_rules() {
    use ironhold_core::runtime::scene_manager::{BehaviorHandle, PendingBehavior};
    use ironhold_core::runtime::SpawnId;
    let mut app = app_at(64.0);
    app.init_resource::<LoadFrame>();
    app.world_mut().insert_resource(LoadedStateMachine(Some(ready_rules())));
    let handle = app.world_mut().resource_mut::<Assets<StateMachineAsset>>().add(
        ron::de::from_str::<StateMachineAsset>("(schema_version: 1, initial_state: \"s\", states: [(name: \"s\", entry_actions: [EmitEvent(\"ran.entry\")])], global_on: [(event: \"scene.ready:t\", do_actions: [EmitEvent(\"ran.entity_ready\")])])")
            .unwrap(),
    );
    // The load frame (`Update`): the scene spawns an entity whose behaviour asset is ready, stamps the streams and writes `scene.ready`.
    let npc_cell = std::sync::Arc::new(std::sync::Mutex::new(None));
    let cell = npc_cell.clone();
    app.add_systems(
        Update,
        move |mut flag: ResMut<LoadFrame>,
              mut commands: Commands,
              mut events: MessageWriter<SceneEvent>,
              mut watermark: ResMut<SceneReadyWatermark>,
              ui: Res<Messages<UiEvent>>,
              game: Res<Messages<GameEvent>>| {
            if std::mem::take(&mut flag.0) {
                *cell.lock().unwrap() = Some(commands.spawn((SpawnId("npc_1".to_string()), PendingBehavior(handle.clone()))).id());
                watermark.stamp(&ui, &game);
                events.write(SceneEvent::Ready("t".to_string()));
            }
        },
    );
    app.world_mut().resource_mut::<LoadFrame>().0 = true;
    for _ in 0..6 {
        app.update();
    }
    let npc = npc_cell.lock().unwrap().expect("the load frame spawned the npc");
    assert!(app.world().get::<BehaviorHandle>(npc).is_some(), "the behaviour started");
    let order = ran(&app);
    let pos = |n: &str| order.iter().position(|x| x == n).unwrap_or_else(|| panic!("`{n}` never ran: {order:?}"));
    assert!(pos("ran.ready") < pos("ran.entry"), "the scene's rule first, then the behaviour's entry_actions: {order:?}");
    // The behaviour starts in the tick that reads `scene.ready` (`DirectActions`, `Emit`), so its own `global_on` sees the event: it keeps a plain `push`, so its
    // reaction runs after its `entry_actions`.
    assert!(pos("ran.entry") < pos("ran.entity_ready"), "an entity's own scene.ready reaction runs after its entry_actions: {order:?}");
}

// ---------------------------------------------------------------------------------------------------------------------
// LoadSceneOverlay / LoadScene in one list
// ---------------------------------------------------------------------------------------------------------------------

fn handle_path(app: &App) -> String {
    let handle = app.world().resource::<SceneHandleV2>();
    app.world().resource::<AssetServer>().get_path(&handle.0).map(|p| p.path().to_string_lossy().replace('\\', "/")).unwrap_or_default()
}

#[test]
fn an_overlay_then_a_scene_in_one_multi_tick_frame_loads_the_scene() {
    let mut app = app_at(30.0); // two ticks per frame
    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadSceneOverlay("pause.scene.ron".to_string()));
    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadScene("level.scene.ron".to_string()));
    app.update();
    assert_eq!(*app.world().resource::<PendingSceneLoadMode>(), PendingSceneLoadMode::Replace, "the later LoadScene wins");
    assert!(handle_path(&app).ends_with("level.scene.ron"), "the handle is the scene's: {}", handle_path(&app));
}

#[test]
fn a_scene_then_an_overlay_in_one_list_keeps_the_scene_the_overlay_is_refused() {
    // Open question 17: an overlay load while a Replace load is pending is refused (it shares the one scene handle and used to overwrite the scene's).
    let mut app = app_at(30.0);
    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadScene("level.scene.ron".to_string()));
    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadSceneOverlay("pause.scene.ron".to_string()));
    app.update();
    assert_eq!(*app.world().resource::<PendingSceneLoadMode>(), PendingSceneLoadMode::Replace);
    assert!(handle_path(&app).ends_with("level.scene.ron"), "the handle is still the scene's: {}", handle_path(&app));
}

// ---------------------------------------------------------------------------------------------------------------------
// The control tick's `|| paused` leg
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_release_written_after_the_tick_is_applied_by_the_control_tick_while_virtual_time_is_still_paused() {
    // The deadlock the `|| paused` leg prevents: `spawn_scene_v2` (`Update`) releases the `Menu` hold after the frame's tick, so next frame `SimClock` says
    // running, `Time<Virtual>` is still paused (delta 0, no normal tick) and only `apply_sim_clock_system` (in the tick) can unpause it. Without the
    // control tick's `|| paused` leg nothing would ever run it.
    use ironhold_core::runtime::{PauseHold, SimClock};
    let mut app = app_at(64.0);
    app.world_mut().resource_mut::<ActionQueue>().push(Action::PauseGame);
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().resource::<Time<Virtual>>().is_paused(), "precondition: paused");
    // The release, as `spawn_scene_v2` writes it (in `Update`, after the frame's tick).
    app.add_systems(Update, |mut clock: ResMut<SimClock>, mut done: Local<bool>| {
        if !*done {
            *done = true;
            clock.release(PauseHold::Menu);
        }
    });
    app.update();
    assert!(app.world().resource::<SimClock>().is_running(), "precondition: the clock says running");
    for _ in 0..4 {
        app.update();
    }
    assert!(!app.world().resource::<Time<Virtual>>().is_paused(), "the control tick ran `apply_sim_clock_system`, which unpaused the virtual time");
    let t = tick(&app);
    for _ in 0..3 {
        app.update();
    }
    assert!(tick(&app) > t, "and the simulation ticks again");
}
