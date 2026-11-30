//! Fixed-tick plan, Phase 4b (`planning/features/gameplay_fixed_tick_pipeline.md`): the control tick and the input groups that moved into the
//! fixed tick (`Targeting`, `ActionBar`, `Interact`, `DirectActions`, the dialogue sim half, `cursor_capture` in the capture layer).
//!
//! * a click or a press made on a frame that runs no tick (144 Hz) is kept by the capture layer and acted on exactly once by the next tick;
//! * a slot clicked or a key pressed while the clock is held never fires after Resume, and the pause wins over a press made in the same
//!   frame as the pause when that frame ran no tick;
//! * the control tick (one `FixedMain` run per frame while the clock is held) runs the always-run row and nothing else;
//! * the order inside the tick (world events before targeting, action bar and interact; behaviour activation before despawn).
//!
//! **Every 144 Hz test asserts that `SimTick` did not advance on the chosen frame**, so it cannot pass vacuously on a frame that happened to run a tick.

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy_rapier3d::prelude::CollisionEvent;
use bevy_rapier3d::rapier::geometry::CollisionEventFlags;
use std::time::Duration;

use ironhold_core::capabilities::action_bar::ActionSlotUi;
use ironhold_core::capabilities::despawn_timer::DespawnTimer;
use ironhold_core::capabilities::dialogue::ActiveDialogue;
use ironhold_core::capabilities::interactable::Interactable;
use ironhold_core::capabilities::player::{CharacterController, PlayerTarget};
use ironhold_core::capabilities::targeting::Targetable;
use ironhold_core::capabilities::trigger_zone::{TriggerZone, TriggerZoneId};
use ironhold_core::runtime::scene_manager::{BehaviorHandle, PendingBehavior, SpawnRegistry};
use ironhold_core::runtime::sim_input::{SimInput, TargetClick};
use ironhold_core::runtime::sim_tick::SimTick;
use ironhold_core::runtime::{ActionQueue, GameEvent, GameplaySet, LoadedStateMachine, SceneEvent, SimClock, SpawnId, UiEvent};
use ironhold_core::schema::dialogue::DialogueDef;
use ironhold_core::schema::player::InputMap;
use ironhold_core::schema::project::StateMachineAsset;
use ironhold_core::schema::Action;

mod support;
use support::setup_test_app;

#[derive(Resource, Default)]
struct Seen(Vec<String>);

/// Records every `GameEvent` in the order `Update` sees it (after the tick of the same frame).
fn record(mut reader: MessageReader<GameEvent>, mut seen: ResMut<Seen>) {
    for GameEvent::Trigger(name) in reader.read() {
        seen.0.push(name.clone());
    }
}

fn count(app: &App, name: &str) -> usize {
    app.world().resource::<Seen>().0.iter().filter(|n| n.as_str() == name).count()
}

fn position(app: &App, name: &str) -> usize {
    app.world().resource::<Seen>().0.iter().position(|n| n == name).unwrap_or_else(|| panic!("`{name}` was never emitted"))
}

fn tick(app: &App) -> u64 {
    app.world().resource::<SimTick>().0
}

/// An app whose every `update()` advances the clock by `1/hz` seconds, warmed up past the first (zero-delta) frames.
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

/// Whether the next `update()` runs no fixed tick (the accumulated overstep plus the frame time stays below one timestep).
fn next_frame_runs_no_tick(app: &App, hz: f64) -> bool {
    let fixed = app.world().resource::<Time<Fixed>>();
    fixed.overstep() + Duration::from_secs_f64(1.0 / hz) < fixed.timestep()
}

/// Plays frames until the next one runs no tick (at 144 Hz that is within two frames).
fn advance_to_a_frame_with_no_tick(app: &mut App, hz: f64) {
    for _ in 0..20 {
        if next_frame_runs_no_tick(app, hz) {
            return;
        }
        app.update();
    }
    panic!("no frame without a tick within 20 frames at {hz} Hz");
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

fn slot(key: &str, keycode: Option<KeyCode>) -> ActionSlotUi {
    ActionSlotUi {
        bar_id: "bar".to_string(),
        slot_key: key.to_string(),
        resolved_key: keycode,
        resolved_gamepad_button: None,
        resolved_mouse_button: None,
        do_actions: vec![Action::SetVariable("fired".to_string(), "yes".to_string())],
        cooldown_secs: None,
        cost: None,
        owner_player: None,
    }
}

fn queue(app: &mut App, action: Action) {
    app.world_mut().resource_mut::<ActionQueue>().push(action);
}

fn hold_via_pause_action(app: &mut App) {
    queue(app, Action::PauseGame);
    app.update();
    app.update();
}

// ---------------------------------------------------------------------------------------------------------------------
// A click or a press on a frame with no tick
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_slot_click_on_a_frame_with_no_tick_fires_exactly_once_at_144_hz() {
    let mut app = app_at(144.0);
    let slot_entity = app.world_mut().spawn((slot("1", None), Interaction::None)).id();
    app.world_mut().spawn((SpawnId("player_01".to_string()), controller(), PlayerTarget::default()));
    app.update();

    advance_to_a_frame_with_no_tick(&mut app, 144.0);
    let before = tick(&app);
    app.world_mut().entity_mut(slot_entity).insert(Interaction::Pressed);
    app.update();
    assert_eq!(tick(&app), before, "precondition: the click frame ran no tick");
    assert_eq!(count(&app, "action_bar.pressed:1"), 0, "the tick has not read the click yet");
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(count(&app, "action_bar.pressed:1"), 1, "the next tick reads the click, exactly once (the slot stays `Pressed`)");
}

#[test]
fn a_key_press_on_a_frame_with_no_tick_fires_a_slot_exactly_once_at_144_hz() {
    let mut app = app_at(144.0);
    app.world_mut().spawn(slot("1", Some(KeyCode::Digit1)));
    app.world_mut().spawn((SpawnId("player_01".to_string()), controller(), PlayerTarget::default()));
    app.update();

    advance_to_a_frame_with_no_tick(&mut app, 144.0);
    let before = tick(&app);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Digit1);
    app.update();
    assert_eq!(tick(&app), before, "precondition: the press frame ran no tick");
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::Digit1); // no InputPlugin: clear the edge like a frame boundary
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(count(&app, "action_bar.pressed:1"), 1);
}

#[test]
fn interact_on_a_frame_with_no_tick_fires_once_at_144_hz() {
    let mut app = app_at(144.0);
    app.world_mut().spawn((SpawnId("chest".to_string()), Transform::from_xyz(0.5, 0.0, 0.0), Interactable { radius: 3.0, hint_text: None, requires_item: None }));
    app.world_mut().spawn((SpawnId("player_01".to_string()), Transform::default(), controller(), PlayerTarget::default()));
    app.update();

    advance_to_a_frame_with_no_tick(&mut app, 144.0);
    let before = tick(&app);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyF);
    app.update();
    assert_eq!(tick(&app), before, "precondition: the press frame ran no tick");
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::KeyF);
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(count(&app, "entity.interacted:chest"), 1);
}

fn targeting_world(app: &mut App) -> (Entity, Entity) {
    let player = app.world_mut().spawn((SpawnId("player_01".to_string()), Transform::default(), controller(), PlayerTarget::default())).id();
    let orc = app.world_mut().spawn((SpawnId("orc".to_string()), Transform::from_xyz(2.0, 0.0, 0.0), Targetable)).id();
    // Registered like the scene loader does: `target_auto_clear_system` clears any `SpawnId` the registry does not know.
    app.world_mut().resource_mut::<SpawnRegistry>().entities.insert("orc".to_string(), orc);
    (player, orc)
}

fn selected(app: &App, player: Entity) -> Option<String> {
    app.world().get::<PlayerTarget>(player).unwrap().0.clone()
}

#[test]
fn a_recorded_target_click_on_a_frame_with_no_tick_is_applied_once_at_144_hz() {
    let mut app = app_at(144.0);
    let (player, _) = targeting_world(&mut app);
    app.update();

    advance_to_a_frame_with_no_tick(&mut app, 144.0);
    let before = tick(&app);
    // What `click_select_capture_system` records for a click on the orc (it needs a camera and a cursor, which a headless app lacks).
    app.world_mut()
        .resource_mut::<SimInput>()
        .push_target_click(TargetClick::Select { player: "player_01".to_string(), target: "orc".to_string() });
    app.update();
    assert_eq!(tick(&app), before, "precondition: the click frame ran no tick");
    assert_eq!(selected(&app, player), None, "nothing applies the click before a tick");
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(selected(&app, player).as_deref(), Some("orc"));
    assert_eq!(count(&app, "target.clicked:orc"), 1, "applied by the first tick only, not by every later tick");
    assert_eq!(count(&app, "target.changed"), 1);
}

// ---------------------------------------------------------------------------------------------------------------------
// The held clock: Resume, pause wins, the control tick
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn a_slot_still_pressed_across_resume_does_not_fire_at_144_hz_but_a_new_click_does() {
    let mut app = app_at(144.0);
    let slot_entity = app.world_mut().spawn((slot("1", None), Interaction::None)).id();
    app.world_mut().spawn((SpawnId("player_01".to_string()), controller(), PlayerTarget::default()));
    app.update();

    hold_via_pause_action(&mut app);
    app.world_mut().entity_mut(slot_entity).insert(Interaction::Pressed);
    for _ in 0..4 {
        app.update();
    }
    // A second press in the very frame the Resume is executed: the capture of that frame still sees the held clock, and what it records must not
    // survive into the first running frame (the held capture clears at the start of a frame, so only the last held frame's leftovers matter).
    app.world_mut().entity_mut(slot_entity).insert(Interaction::None);
    app.update();
    app.world_mut().entity_mut(slot_entity).insert(Interaction::Pressed);
    queue(&mut app, Action::ResumeGame);
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(count(&app, "action_bar.pressed:1"), 0, "a click made while held, still `Pressed` after Resume, must not fire");

    app.world_mut().entity_mut(slot_entity).insert(Interaction::None);
    app.update();
    app.world_mut().entity_mut(slot_entity).insert(Interaction::Pressed);
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(count(&app, "action_bar.pressed:1"), 1, "a fresh click after Resume fires");
}

/// A skill key pressed in the same frame as a pause (here a `PauseGame` queued in that frame, which is what a pause key's rule does).
fn press_skill_and_pause(hz: f64) -> (App, u64, u64) {
    let mut app = app_at(hz);
    app.world_mut().spawn(slot("1", Some(KeyCode::Digit1)));
    app.world_mut().spawn((SpawnId("player_01".to_string()), controller(), PlayerTarget::default()));
    app.update();
    if hz > 100.0 {
        advance_to_a_frame_with_no_tick(&mut app, hz);
    }
    let before = tick(&app);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Digit1);
    queue(&mut app, Action::PauseGame);
    app.update();
    let after = tick(&app);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::Digit1);
    for _ in 0..6 {
        app.update();
    }
    (app, before, after)
}

/// Phase 4c supersedes the 4b rule "the pause wins on a frame with no tick" (Open question 15): the pause is decided by the interpreters, which
/// now run in the same tick as the action bar and after it (`Emit` before `Interpret`), so the key and the pause are read in one step at every frame
/// rate: the skill fires, then the pause lands.
#[test]
fn a_skill_key_and_the_pause_in_one_frame_fire_the_skill_then_pause_even_when_that_frame_ran_no_tick() {
    let (app, before, after) = press_skill_and_pause(144.0);
    assert_eq!(after, before, "precondition: the frame ran no tick, so the key and the pause wait for the same next tick");
    assert_eq!(count(&app, "action_bar.pressed:1"), 1, "the tick reads the key (action bar, `Emit`) before the pause executes (`Execute`)");
}

#[test]
fn a_skill_key_and_the_pause_in_one_frame_still_fire_the_skill_at_60_hz() {
    let (app, before, after) = press_skill_and_pause(60.0);
    assert!(after > before, "precondition: every frame at 60 Hz runs a tick, which reads the key before the pause lands");
    assert_eq!(count(&app, "action_bar.pressed:1"), 1, "as before the move: the skill fires, then the pause");
}

#[derive(Resource, Default)]
struct Probe(Vec<Action>);

/// Copies the `ActionQueue` right before the interpreters read it: the pushes of the frame's tick(s), in push order.
fn snapshot_queue(queue: Res<ActionQueue>, mut probe: ResMut<Probe>) {
    if probe.0.is_empty() {
        probe.0 = queue.0.iter().cloned().collect();
    }
}

fn behavior_asset(entry: &str) -> StateMachineAsset {
    ron::de::from_str(&format!("(schema_version: 1, initial_state: \"s\", states: [(name: \"s\", entry_actions: [EmitEvent(\"{entry}\")])])"))
        .expect("behavior asset")
}

#[test]
fn a_held_clock_runs_the_always_run_row_and_nothing_else() {
    let mut app = app_at(64.0);
    let (player, _orc) = targeting_world(&mut app);
    // A despawn timer (gated): it must not count down while held.
    let timer = app.world_mut().spawn((SpawnId("tmp".to_string()), DespawnTimer { remaining_secs: 0.3 })).id();
    app.update();
    hold_via_pause_action(&mut app);
    let held_tick = tick(&app);
    let remaining_at_hold = app.world().get::<DespawnTimer>(timer).unwrap().remaining_secs;

    // Spawned while held, so only the control tick can act on them:
    // a behaviour whose asset is ready (`resolve_pending_behaviors_system`, always-run) ...
    let handle = app.world_mut().resource_mut::<Assets<StateMachineAsset>>().add(behavior_asset("behavior.started.while_held"));
    let npc = app.world_mut().spawn((SpawnId("npc_2".to_string()), PendingBehavior(handle))).id();
    // ... a target that is not in the registry (`target_auto_clear_system`, always-run) ...
    app.world_mut().entity_mut(player).insert(PlayerTarget(Some("ghost".to_string())));
    // ... and a click recorded while held, which the held capture drops (click, Tab and the crosshair are gated).
    app.world_mut()
        .resource_mut::<SimInput>()
        .push_target_click(TargetClick::Select { player: "player_01".to_string(), target: "orc".to_string() });
    for _ in 0..4 {
        app.update();
    }

    // Every check is collected first, so a mutation that breaks several gates names all of them.
    let mut problems: Vec<&str> = Vec::new();
    if tick(&app) != held_tick {
        problems.push("the control tick advanced SimTick");
    }
    if app.world().get::<BehaviorHandle>(npc).is_none() {
        problems.push("`resolve_pending_behaviors_system` did not run in the control tick");
    }
    if selected(&app, player).is_some() {
        problems.push("`target_auto_clear_system` did not clear the ghost target in the control tick, or the held click selected something");
    }
    if count(&app, "target.clicked:orc") != 0 {
        problems.push("the held click was applied");
    }
    if app.world().get::<DespawnTimer>(timer).unwrap().remaining_secs != remaining_at_hold {
        problems.push("the despawn timer counted down while held (it is gated)");
    }
    assert!(problems.is_empty(), "the control tick must run the always-run row and nothing else: {problems:?}");

    queue(&mut app, Action::ResumeGame);
    for _ in 0..40 {
        app.update();
    }
    assert!(app.world().get::<DespawnTimer>(timer).is_none(), "the timer counts again and runs out once the clock runs");
}

#[test]
fn a_collision_on_the_last_tick_before_a_pause_is_processed_after_resume() {
    use ironhold_core::capabilities::physics::CollisionEventQueue;
    let mut app = app_at(64.0);
    let player = app.world_mut().spawn((SpawnId("player_01".to_string()), controller(), PlayerTarget::default())).id();
    let zone = app.world_mut().spawn((TriggerZone, TriggerZoneId("zone".to_string()))).id();
    app.update();
    hold_via_pause_action(&mut app);
    // The physics step of the last active tick queued this collision; the world readers did not get to it.
    app.world_mut().resource_mut::<Messages<CollisionEvent>>().write(CollisionEvent::Started(player, zone, CollisionEventFlags::SENSOR));
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(count(&app, "entity.entered:zone"), 0, "nothing reads it while held");
    assert_eq!(app.world().resource::<CollisionEventQueue>().0.len(), 1, "the control tick drains it into the queue and keeps it");
    queue(&mut app, Action::ResumeGame);
    for _ in 0..6 {
        app.update();
    }
    assert_eq!(count(&app, "entity.entered:zone"), 1, "processed once the clock runs again, exactly once");
}

// ---------------------------------------------------------------------------------------------------------------------
// The order inside the tick
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn walking_into_a_zone_and_pressing_interact_in_the_same_step_reads_the_zone_first() {
    let mut app = app_at(64.0);
    app.world_mut().spawn((SpawnId("chest".to_string()), Transform::from_xyz(0.5, 0.0, 0.0), Interactable { radius: 3.0, hint_text: None, requires_item: None }));
    let player = app.world_mut().spawn((SpawnId("player_01".to_string()), Transform::default(), controller(), PlayerTarget::default())).id();
    let zone = app.world_mut().spawn((TriggerZone, TriggerZoneId("zone".to_string()))).id();
    app.update();
    app.world_mut().resource_mut::<Messages<CollisionEvent>>().write(CollisionEvent::Started(player, zone, CollisionEventFlags::SENSOR));
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyF);
    app.update();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::KeyF);
    app.update();
    assert!(
        position(&app, "entity.entered:zone") < position(&app, "entity.interacted:chest"),
        "the world events come first, then the interact key (docs/30, Same-frame event order): {:?}",
        app.world().resource::<Seen>().0
    );
}

#[test]
fn behaviour_activation_runs_before_a_despawn_timer_in_the_same_tick() {
    let mut app = app_at(64.0);
    app.init_resource::<Probe>();
    app.add_systems(
        FixedUpdate,
        snapshot_queue.in_set(GameplaySet::Interpret).before(ironhold_core::runtime::fsm_interpreter_system),
    );
    let handle = app.world_mut().resource_mut::<Assets<StateMachineAsset>>().add(behavior_asset("behavior.started"));
    app.world_mut().spawn((SpawnId("npc_1".to_string()), PendingBehavior(handle)));
    app.world_mut().spawn((SpawnId("tmp".to_string()), DespawnTimer { remaining_secs: 0.0 }));
    app.update();
    let order: Vec<String> = app.world().resource::<Probe>().0.iter().map(|a| format!("{a:?}")).collect();
    let activated = order.iter().position(|a| a.contains("behavior.started")).unwrap_or_else(|| panic!("entry action missing: {order:?}"));
    let despawned = order.iter().position(|a| a.contains("Despawn") && a.contains("tmp")).unwrap_or_else(|| panic!("despawn missing: {order:?}"));
    assert!(activated < despawned, "activation, then despawn (docs/30, What order your actions run in): {order:?}");
}

/// Phase 4c, Open question 13: a scene's `scene.ready` actions run before the behaviours' `entry_actions`, at every frame rate. The scene stream is in
/// `Update`, after the tick, so the load frame writes `scene.ready` (and stamps the watermark) and spawns a behaviour whose asset is ready; the next tick
/// pushes the behaviour's `entry_actions` (`DirectActions`, `Emit`) and then reads `scene.ready`, whose actions go to the front of the queue.
#[derive(Resource, Default)]
struct LoadFrame(bool);

fn fake_scene_load(
    mut flag: ResMut<LoadFrame>,
    mut commands: Commands,
    mut events: MessageWriter<SceneEvent>,
    mut assets: ResMut<Assets<StateMachineAsset>>,
    mut watermark: ResMut<ironhold_core::runtime::scene_manager::SceneReadyWatermark>,
    ui: Res<Messages<UiEvent>>,
    game: Res<Messages<GameEvent>>,
) {
    if std::mem::take(&mut flag.0) {
        // What `spawn_scene_v2` does on the load frame: spawn the scene's entities (a behaviour whose asset is ready), stamp the streams and write `scene.ready`.
        let handle = assets.add(behavior_asset("behavior.started"));
        commands.spawn((SpawnId("npc_1".to_string()), PendingBehavior(handle)));
        watermark.stamp(&ui, &game);
        events.write(SceneEvent::Ready("t".to_string()));
    }
}

fn the_load_frame_orders_ready_actions_before_behaviour_start(hz: f64, zero_tick_frames_after_the_load: bool) {
    let mut app = app_at(hz);
    app.init_resource::<LoadFrame>();
    app.add_systems(Update, fake_scene_load.in_set(ironhold_core::runtime::EmitSet::Scene));
    let fsm: StateMachineAsset = ron::de::from_str(
        "(schema_version: 1, initial_state: \"a\", states: [(name: \"a\")], global_on: [(event: \"scene.ready:t\", do_actions: [EmitEvent(\"scene.ready.rule\")])])",
    )
    .unwrap();
    app.world_mut().insert_resource(LoadedStateMachine(Some(fsm)));
    app.update();
    if zero_tick_frames_after_the_load {
        // Load on a frame that ran a tick, so the frame after it runs none (the accumulator is nearly empty).
        for _ in 0..20 {
            if !next_frame_runs_no_tick(&app, hz) {
                break;
            }
            app.update();
        }
    }
    app.world_mut().resource_mut::<LoadFrame>().0 = true;
    app.update(); // the load frame
    let after_load = tick(&app);
    app.update();
    if zero_tick_frames_after_the_load {
        assert_eq!(tick(&app), after_load, "precondition: the frame after the load frame ran no tick, so the behaviour starts two frames later");
    }
    for _ in 0..8 {
        app.update();
    }
    let seen = app.world().resource::<Seen>().0.clone();
    assert!(seen.iter().any(|n| n == "scene.ready.rule"), "the scene.ready rule ran: {seen:?}");
    assert!(seen.iter().any(|n| n == "behavior.started"), "the behaviour started: {seen:?}");
    assert!(
        position(&app, "scene.ready.rule") < position(&app, "behavior.started"),
        "scene.ready actions run before the behaviour's entry_actions: {seen:?}"
    );
}

#[test]
fn scene_ready_runs_before_behaviour_start_at_60_hz() {
    the_load_frame_orders_ready_actions_before_behaviour_start(60.0, false);
}

#[test]
fn scene_ready_runs_before_behaviour_start_at_144_hz() {
    the_load_frame_orders_ready_actions_before_behaviour_start(144.0, true);
}

// ---------------------------------------------------------------------------------------------------------------------
// Dialogue: the sim half drains its readers in every tick
// ---------------------------------------------------------------------------------------------------------------------

fn dialogue_app() -> App {
    let mut app = app_at(64.0);
    let def: DialogueDef = ron::de::from_str(
        r#"(schema_version: 1, nodes: [
            (id: "a", speaker: "NPC", body: "first", choices: [(label: "next")]),
            (id: "b", speaker: "NPC", body: "second"),
        ])"#,
    )
    .expect("dialogue");
    let handle = app.world_mut().resource_mut::<Assets<DialogueDef>>().add(def);
    *app.world_mut().resource_mut::<ActiveDialogue>() = ActiveDialogue {
        npc_id: "npc_1".to_string(),
        dialogue_path: "d.dialogue.ron".to_string(),
        handle: Some(handle),
        ..Default::default()
    };
    app.update();
    app
}

fn node_index(app: &App) -> usize {
    app.world().resource::<ActiveDialogue>().current_node_index
}

#[test]
fn a_dialogue_choice_clicked_while_held_is_dropped_not_replayed_after_resume() {
    let mut app = dialogue_app();
    hold_via_pause_action(&mut app);
    app.world_mut().resource_mut::<Messages<UiEvent>>().write(UiEvent::ButtonPressed("dialogue_choice:0".to_string()));
    for _ in 0..4 {
        app.update();
    }
    queue(&mut app, Action::ResumeGame);
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(node_index(&app), 0, "the control tick drained the click without acting on it, and Resume does not replay it");
}

#[test]
fn a_dialogue_choice_clicked_while_running_advances_the_node_once() {
    let mut app = dialogue_app();
    app.world_mut().resource_mut::<Messages<UiEvent>>().write(UiEvent::ButtonPressed("dialogue_choice:0".to_string()));
    for _ in 0..6 {
        app.update();
    }
    assert_eq!(node_index(&app), 1, "the sim half reads the choice in the tick: one advance, not one per tick");
}

// ---------------------------------------------------------------------------------------------------------------------
// The gates themselves: a tick with the latch off acts on nothing it was handed
// ---------------------------------------------------------------------------------------------------------------------

fn emitted(app: &App, name: &str) -> usize {
    app.world()
        .resource::<Messages<GameEvent>>()
        .iter_current_update_messages()
        .filter(|e| matches!(e, GameEvent::Trigger(n) if n == name))
        .count()
}

/// One `FixedMain` run outside the frame loop (what the control tick or a normal tick does), with the generic `Time` set the way the loop does.
fn fixed_main(app: &mut App) {
    use bevy::app::FixedMain;
    let world = app.world_mut();
    let step = world.resource::<Time<Fixed>>().timestep();
    world.resource_mut::<Time<Fixed>>().advance_by(step);
    let fixed = world.resource::<Time<Fixed>>().as_generic();
    *world.resource_mut::<Time>() = fixed;
    world.run_schedule(FixedMain);
    let virtual_time = world.resource::<Time<Virtual>>().as_generic();
    *world.resource_mut::<Time>() = virtual_time;
}

/// The world every gate test shares: a player, a chest in reach, a slot on `1`, two targetables.
fn gate_world() -> (App, Entity) {
    let mut app = setup_test_app();
    for _ in 0..4 {
        app.update();
    }
    app.world_mut().spawn(slot("1", Some(KeyCode::Digit1)));
    app.world_mut().spawn((SpawnId("chest".to_string()), Transform::from_xyz(0.5, 0.0, 0.0), Interactable { radius: 3.0, hint_text: None, requires_item: None }));
    let player = app.world_mut().spawn((SpawnId("player_01".to_string()), Transform::default(), controller(), PlayerTarget::default())).id();
    let orc = app.world_mut().spawn((SpawnId("orc".to_string()), Transform::from_xyz(2.0, 0.0, 0.0), Targetable)).id();
    let wolf = app.world_mut().spawn((SpawnId("wolf".to_string()), Transform::from_xyz(5.0, 0.0, 0.0), Targetable)).id();
    app.world_mut().resource_mut::<SpawnRegistry>().entities.insert("orc".to_string(), orc);
    app.world_mut().resource_mut::<SpawnRegistry>().entities.insert("wolf".to_string(), wolf);
    app.update();
    (app, player)
}

/// Latches `key` while the clock runs (the capture, run by hand).
fn latch_key(app: &mut App, key: KeyCode) {
    use bevy::ecs::system::RunSystemOnce;
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    app.world_mut().run_system_once(ironhold_core::runtime::sim_input::sim_input_capture_system).unwrap();
}

fn hold(app: &mut App) {
    app.world_mut().resource_mut::<SimClock>().hold(ironhold_core::runtime::PauseHold::Menu);
}

/// Releases the hold, then runs the tick that unpauses `Time<Virtual>` (`apply_sim_clock_system` is in the tick since Phase 4c; that tick still
/// latches off), so the next hand-run tick is active.
fn release(app: &mut App) {
    app.world_mut().resource_mut::<SimClock>().release(ironhold_core::runtime::PauseHold::Menu);
    fixed_main(app);
}

/// The gate tests below each hand **one** edge to a tick with the latch off (the clock is held and a tick is run by hand: the control-tick path
/// cannot latch an edge itself, because the capture drops everything while held) and expect nothing; after the release the next, active tick acts
/// on it exactly once. Each test exercises only its own gate, so removing a gate fails exactly its test. Mutation targets: the `ActionBar`
/// and `Interact` set conditions, the per-system conditions on the click, Tab and crosshair appliers and on `despawn_timer`, and the gate on
/// the end-of-tick clear.
#[test]
fn a_tick_with_the_latch_off_does_not_fire_a_latched_slot_key_and_the_next_active_tick_fires_it_once() {
    let (mut app, _) = gate_world();
    latch_key(&mut app, KeyCode::Digit1);
    hold(&mut app);
    fixed_main(&mut app);
    assert_eq!(emitted(&app, "action_bar.pressed:1"), 0, "the action bar group is gated by the latch");
    assert!(!app.world().resource::<SimInput>().is_empty(), "the end-of-tick clear is gated: an inactive tick leaves the latch for the next active one");
    release(&mut app);
    fixed_main(&mut app);
    assert_eq!(emitted(&app, "action_bar.pressed:1"), 1, "the slot fires once in the next active tick");
}

#[test]
fn a_tick_with_the_latch_off_does_not_interact_and_the_next_active_tick_does_once() {
    let (mut app, _) = gate_world();
    latch_key(&mut app, KeyCode::KeyF);
    hold(&mut app);
    fixed_main(&mut app);
    assert_eq!(emitted(&app, "entity.interacted:chest"), 0, "the interact group is gated by the latch");
    release(&mut app);
    fixed_main(&mut app);
    assert_eq!(emitted(&app, "entity.interacted:chest"), 1);
}

#[test]
fn a_tick_with_the_latch_off_does_not_apply_a_recorded_click_and_the_next_active_tick_does_once() {
    let (mut app, player) = gate_world();
    app.world_mut()
        .resource_mut::<SimInput>()
        .push_target_click(TargetClick::Select { player: "player_01".to_string(), target: "orc".to_string() });
    hold(&mut app);
    fixed_main(&mut app);
    assert_eq!(emitted(&app, "target.clicked:orc"), 0, "the click applier carries the latch as a per-system condition");
    assert_eq!(selected(&app, player), None);
    release(&mut app);
    fixed_main(&mut app);
    assert_eq!(emitted(&app, "target.clicked:orc"), 1);
    assert_eq!(selected(&app, player).as_deref(), Some("orc"));
}

#[test]
fn a_tick_with_the_latch_off_does_not_cycle_targets_on_tab_and_the_next_active_tick_does_once() {
    let (mut app, player) = gate_world();
    latch_key(&mut app, KeyCode::Tab);
    hold(&mut app);
    fixed_main(&mut app);
    assert_eq!(selected(&app, player), None, "Tab targeting carries the latch as a per-system condition");
    release(&mut app);
    fixed_main(&mut app);
    assert_eq!(selected(&app, player).as_deref(), Some("orc"), "the nearest targetable");
    assert_eq!(emitted(&app, "target.changed:orc"), 1);
}

#[test]
fn a_tick_with_the_latch_off_does_not_apply_the_crosshair_sample_and_the_next_active_tick_does() {
    use ironhold_core::runtime::sim_input::AimSample;
    let (mut app, player) = gate_world();
    app.world_mut()
        .resource_mut::<SimInput>()
        .set_aim(vec![AimSample { player: "player_01".to_string(), target: Some("wolf".to_string()) }]);
    hold(&mut app);
    fixed_main(&mut app);
    assert_eq!(selected(&app, player), None, "the crosshair applier carries the latch as a per-system condition");
    release(&mut app);
    fixed_main(&mut app);
    assert_eq!(selected(&app, player).as_deref(), Some("wolf"));
}

#[test]
fn the_crosshair_wins_over_tab_in_one_tick() {
    use ironhold_core::runtime::sim_input::AimSample;
    let (mut app, player) = gate_world();
    latch_key(&mut app, KeyCode::Tab); // Tab would pick the orc (nearest)
    app.world_mut()
        .resource_mut::<SimInput>()
        .set_aim(vec![AimSample { player: "player_01".to_string(), target: Some("wolf".to_string()) }]);
    fixed_main(&mut app);
    assert_eq!(selected(&app, player).as_deref(), Some("wolf"), "click -> Tab -> auto-clear -> crosshair: the crosshair writes last");
}

#[test]
fn a_tick_with_the_latch_off_does_not_run_a_despawn_timer_and_the_next_active_tick_does() {
    let (mut app, _) = gate_world();
    let timer = app.world_mut().spawn((SpawnId("tmp".to_string()), DespawnTimer { remaining_secs: 0.0 })).id();
    hold(&mut app);
    fixed_main(&mut app);
    assert!(app.world().get::<DespawnTimer>(timer).is_some(), "the despawn timer carries the latch as a per-system condition");
    release(&mut app);
    fixed_main(&mut app);
    assert!(app.world().get::<DespawnTimer>(timer).is_none(), "it runs out in the next active tick");
}

/// The end-of-tick clear is gated on the latch: a tick with the latch off must leave every latched edge alone (mutation target: drop the gate on
/// `clear_sim_input_edges`; the other gate tests cannot see it, because their own group would also act).
#[test]
fn a_tick_with_the_latch_off_leaves_the_latch_alone() {
    let (mut app, _) = gate_world();
    latch_key(&mut app, KeyCode::Digit1);
    assert!(!app.world().resource::<SimInput>().is_empty(), "precondition: the key is latched");
    hold(&mut app);
    fixed_main(&mut app);
    assert!(!app.world().resource::<SimInput>().is_empty(), "the end-of-tick clear is gated: an inactive tick must not empty the latch");
    release(&mut app);
    fixed_main(&mut app);
    assert!(app.world().resource::<SimInput>().is_empty(), "an active tick clears it");
}
