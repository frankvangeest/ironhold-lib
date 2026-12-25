//! "Main Menu" in the pause and game-over menus, the web-safe `Quit` and `ClearInventory`
//! (`planning/features/pause_main_menu_web_quit.md`).
//!
//! The leave-path tests load the demos' **real** `state_machine.ron` and scene files from `assets/projects/` (so an edit to those files is covered), and
//! drive real scene loads with in-memory scenes (the harness has no asset files: see `tests/CLAUDE.md`). `scene.ready` has no path to read from an
//! in-memory scene, so the tests write `SceneEvent::Ready("scenes/<name>.scene.ron")` themselves, exactly what the loader writes for a file.

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

use ironhold_core::capabilities::bar_assign::{ActionBarAssignments, Assignment};
use ironhold_core::capabilities::inventory::{add_to_slots, PlayerInventory};
use ironhold_core::capabilities::player::CharacterController;
use ironhold_core::runtime::menu_focus::MenuFocusable;
use ironhold_core::runtime::scene_manager::{LoadedStateMachine, LogicState, ReplaceLoad, UiNodeId};
use ironhold_core::runtime::sim_clock::{PauseHold, SimClock};
use ironhold_core::runtime::{ActionQueue, GameEvent, LevelEntity, OverlayEntity, PendingSceneLoadMode, SceneEvent, SceneHandleV2, SpawnId, UiEvent};
use ironhold_core::schema::player::InputMap;
use ironhold_core::schema::stats::{LiveStat, LoadedModifiers, LoadedStats, StatCatalog, StatDef};
use ironhold_core::schema::{Action, AppState, GameSceneV2, ProjectConfig, ProjectConfigHandle};
use ironhold_core::{GameVariables, QuitSupport};

mod support;
use support::{force_app_state, setup_test_app};
use bevy::input::gamepad::GamepadButton;
use ironhold_core::schema::UiAction;

// ── harness ──────────────────────────────────────────────────────────────────────────────────

#[derive(Resource, Default)]
struct Seen(Vec<String>);

#[derive(Resource, Default)]
struct Exits(u32);

fn record(mut reader: MessageReader<GameEvent>, mut seen: ResMut<Seen>, mut exits: MessageReader<AppExit>, mut n: ResMut<Exits>) {
    for GameEvent::Trigger(name) in reader.read() {
        seen.0.push(name.clone());
    }
    n.0 += exits.read().count() as u32;
}

/// A test app at one fixed tick per update, with the recorders in place and a few frames run.
fn app() -> App {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 64.0)));
    app.init_resource::<Seen>();
    app.init_resource::<Exits>();
    app.add_systems(Update, record);
    for _ in 0..4 {
        app.update();
    }
    app
}

fn seen_count(app: &App, name: &str) -> usize {
    app.world().resource::<Seen>().0.iter().filter(|n| n.as_str() == name).count()
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn run(app: &mut App, action: Action) {
    app.world_mut().resource_mut::<ActionQueue>().push(action);
    frames(app, 4);
}

fn click(app: &mut App, trigger: &str) {
    app.world_mut().resource_mut::<Messages<UiEvent>>().write(UiEvent::ButtonPressed(trigger.to_string()));
    frames(app, 3);
}

fn paused(app: &App) -> bool {
    app.world().resource::<Time<Virtual>>().is_paused()
}

fn asset_text(project: &str, file: &str) -> String {
    let path = format!("{}/../../assets/projects/{project}/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn real_scene(project: &str, file: &str) -> GameSceneV2 {
    ron::de::from_str(&format!("#![enable(implicit_some)]\n{}", asset_text(project, file))).unwrap_or_else(|e| panic!("{project}/{file}: {e}"))
}

fn real_state_machine(project: &str) -> LoadedStateMachine {
    LoadedStateMachine(Some(real_machine(project)))
}

fn real_machine(project: &str) -> ironhold_core::schema::StateMachineAsset {
    ron::de::from_str(&format!("#![enable(implicit_some)]\n{}", asset_text(project, "logic/state_machine.ron"))).expect("state machine")
}

fn scene_from(name: &str, extra: &str, ui_ron: &str) -> GameSceneV2 {
    ron::de::from_str(&format!("#![enable(implicit_some)]\n(schema_version: 2, name: \"{name}\", entities: [], {extra} ui: [{ui_ron}])")).unwrap()
}

fn give_project_config(app: &mut App) {
    let config_handle = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
        schema_version: 1,
        initial_scene: "scenes/t.ron".to_string(),
        ..Default::default()
    });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
}

/// A real Replace load of `scene` (the executor's own `LoadScene` is the usual way in; this is the shortcut for a first scene).
fn load_base(app: &mut App, scene: GameSceneV2) {
    give_project_config(app);
    let handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    frames(app, 3);
}

/// A real Overlay load on top of the running scene.
fn load_overlay(app: &mut App, scene: GameSceneV2) {
    let handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(handle));
    app.world_mut().insert_resource(PendingSceneLoadMode::Overlay);
    frames(app, 3);
}

/// What the asset server does once the scene a `LoadScene` asked for is loaded: an in-memory scene under the handle the executor inserted.
fn finish_replace_load(app: &mut App, scene: GameSceneV2) {
    give_project_config(app);
    let handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(handle));
    for _ in 0..12 {
        app.update();
        if *app.world().resource::<ReplaceLoad>() == ReplaceLoad::Idle && *app.world().resource::<State<AppState>>().get() == AppState::InGame {
            break;
        }
    }
    frames(app, 3);
}

/// A click whose rule runs `LoadScene`, answered like a real load: the frame that turns the Replace load pending is followed at once by the
/// new scene's in-memory handle, before the asset server could report the (missing) file as failed (that is the error-screen path, tested
/// separately). Asserts the click did ask for a Replace load.
fn click_and_load(app: &mut App, trigger: &str, scene: GameSceneV2) {
    app.world_mut().resource_mut::<Messages<UiEvent>>().write(UiEvent::ButtonPressed(trigger.to_string()));
    let mut requested = false;
    for _ in 0..12 {
        app.update();
        if app.world().resource::<ReplaceLoad>().is_pending() {
            requested = true;
            break;
        }
    }
    assert!(requested, "the {trigger} button asked for a Replace load");
    finish_replace_load(app, scene);
}

fn scene_ready(app: &mut App, path: &str) {
    app.world_mut().resource_mut::<Messages<SceneEvent>>().write(SceneEvent::Ready(path.to_string()));
    frames(app, 3);
}

fn ids(app: &mut App) -> Vec<String> {
    app.world_mut().query::<&UiNodeId>().iter(app.world()).map(|n| n.0.clone()).collect()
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

fn spawn_player(app: &mut App) -> Entity {
    app.world_mut().spawn((SpawnId("player_01".to_string()), controller(), LevelEntity)).id()
}

fn fill_bag(app: &mut App, items: &[(&str, u32)]) {
    let mut bag = app.world_mut().resource_mut::<PlayerInventory>();
    let max = bag.max_slots;
    for (key, count) in items {
        add_to_slots(&mut bag.slots, max, key, *count, None);
    }
}

fn bag_total(app: &App) -> u32 {
    app.world().resource::<PlayerInventory>().slots.iter().flatten().map(|s| s.count).sum()
}

fn var(app: &App, key: &str) -> String {
    app.world().resource::<GameVariables>().0.get(key).cloned().unwrap_or_default()
}

fn health_stat(current: f32) -> LiveStat {
    let mut s = LiveStat::new(StatDef { base: 100.0, min: 0.0, max: 100.0, soft_max: None, regen_rate: 0.0, regen_delay: 0.0, thresholds: Vec::new() });
    s.current = current;
    s
}

/// The demo's real `stats.ron` (stats and modifiers), loaded like the project loader does.
fn real_stats(app: &mut App, project: &str) {
    let catalog: StatCatalog = ron::de::from_str(&format!("#![enable(implicit_some)]\n{}", asset_text(project, "stats/stats.ron"))).expect("stats.ron");
    app.world_mut().insert_resource(LoadedModifiers(catalog.modifiers.clone()));
    let mut stats = app.world_mut().resource_mut::<LoadedStats>();
    for (key, def) in catalog.stats {
        stats.0.insert(key, LiveStat::new(def));
    }
}

fn stat_now(app: &App, key: &str) -> f32 {
    app.world().resource::<LoadedStats>().0[key].current
}

fn active_modifiers(app: &App) -> usize {
    app.world().resource::<LoadedStats>().0.values().map(|s| s.active_modifiers.len()).sum()
}

// ── Quit ──────────────────────────────────────────────────────────────────────────────────────

#[test]
fn quit_exits_the_app_when_the_runner_can_quit() {
    let mut app = app();
    app.insert_resource(QuitSupport(true));
    run(&mut app, Action::Quit);
    assert_eq!(app.world().resource::<Exits>().0, 1, "Quit writes AppExit on a native runner");
    assert_eq!(seen_count(&app, "app.quit_unsupported"), 0, "and says nothing about being unsupported");
}

#[test]
fn a_test_app_defaults_to_a_runner_that_can_quit() {
    // `GamePlugin` inserts `QuitSupport(true)` when a runner did not; `AppOptions::default()` agrees (one default, no mismatch).
    let app = app();
    assert_eq!(*app.world().resource::<QuitSupport>(), QuitSupport(true));
    assert_eq!(ironhold_core::AppOptions::default().quit_support, QuitSupport(true));
}

#[test]
fn quit_emits_one_event_and_no_exit_when_the_runner_cannot_quit() {
    let mut app = app();
    app.insert_resource(QuitSupport(false));
    run(&mut app, Action::Quit);
    assert_eq!(app.world().resource::<Exits>().0, 0, "the web build must never write AppExit (it would freeze the page)");
    assert_eq!(seen_count(&app, "app.quit_unsupported"), 1, "exactly one event per Quit action");
    run(&mut app, Action::Quit);
    assert_eq!(seen_count(&app, "app.quit_unsupported"), 2, "one more per further Quit");
    assert_eq!(app.world().resource::<Exits>().0, 0);
}

#[test]
fn a_rule_on_quit_unsupported_can_load_the_start_menu_from_a_paused_state() {
    let mut app = app();
    app.insert_resource(QuitSupport(false));
    app.world_mut().insert_resource(LoadedStateMachine(Some(
        ron::de::from_str(
            "(schema_version: 1, initial_state: \"paused\", states: [(name: \"paused\", exit_actions: [ResumeGame], on: [\
                (event: \"app.quit_unsupported\", do_actions: [LoadScene(\"scenes/start_menu.scene.ron\")]),\
            ])])",
        )
        .unwrap(),
    )));
    app.world_mut().resource_mut::<LogicState>().0 = "paused".to_string();
    run(&mut app, Action::PauseGame);
    assert!(paused(&app));
    app.world_mut().resource_mut::<ActionQueue>().push(Action::Quit);
    let mut requested = false;
    for _ in 0..8 {
        app.update();
        if app.world().resource::<ReplaceLoad>().is_pending() {
            requested = true;
            break;
        }
    }
    assert!(requested, "the control tick while paused read app.quit_unsupported and the rule's LoadScene ran");
    assert_eq!(app.world().resource::<Exits>().0, 0);
}

// ── requires_quit ─────────────────────────────────────────────────────────────────────────────

const QUIT_MENU: &str = r#"
    Group((children: [
        Button((id: "play_button", text: "Play", action: "ui.play", size: (200.0, 40.0))),
        Button((id: "quit_button", text: "Quit", action: "ui.quit", size: (200.0, 40.0), requires_quit: true)),
        IconButton((id: "mute_button", action: "ui.mute", icon_on: "on", icon_off: "off", bind: "muted", size: (36.0, 36.0), requires_quit: true)),
        Button((id: "options_button", text: "Options", action: "ui.options", size: (200.0, 40.0))),
    ])),
"#;

#[test]
fn a_requires_quit_button_is_spawned_where_the_app_can_quit() {
    let mut app = app();
    app.insert_resource(QuitSupport(true));
    load_base(&mut app, scene_from("menu", "", QUIT_MENU));
    let ids = ids(&mut app);
    for id in ["play_button", "quit_button", "mute_button", "options_button"] {
        assert!(ids.iter().any(|i| i == id), "{id} is spawned with quit support: {ids:?}");
    }
    let focusable = app.world_mut().query::<&MenuFocusable>().iter(app.world()).count();
    assert_eq!(focusable, 4, "every spawned button is menu-focusable");
}

#[test]
fn a_requires_quit_button_is_not_spawned_where_the_app_cannot_quit() {
    let mut app = app();
    app.insert_resource(QuitSupport(false));
    load_base(&mut app, scene_from("menu", "", QUIT_MENU));
    let ids = ids(&mut app);
    assert!(ids.iter().any(|i| i == "play_button") && ids.iter().any(|i| i == "options_button"), "the other buttons stay: {ids:?}");
    assert!(!ids.iter().any(|i| i == "quit_button" || i == "mute_button"), "neither the Button nor the IconButton with requires_quit exists: {ids:?}");

    // Not focusable and no gap in the focus order: the two remaining buttons are numbered 0 and 1.
    let mut orders: Vec<u32> = app.world_mut().query::<&MenuFocusable>().iter(app.world()).map(|m| m.order).collect();
    orders.sort_unstable();
    assert_eq!(orders, vec![0, 1], "a skipped button takes no focus slot");

    // Nothing was hidden: the loader skips the node, it never writes Node.display (that stays SetUiVisible's job).
    let hidden = app.world_mut().query::<&Node>().iter(app.world()).filter(|n| n.display == Display::None).count();
    assert_eq!(hidden, 0, "no node is display:none");
}

#[test]
fn the_demos_overlays_keep_main_menu_and_drop_quit_on_the_web() {
    for (project, file, main_menu, quit, default_focus) in [
        ("primitive_world", "scenes/pause.scene.ron", "main_menu_button", "quit_button", "resume_button"),
        ("primitive_world", "scenes/game_over.scene.ron", "game_over_main_menu_button", "game_over_quit_button", "retry_button"),
        ("3rd_person_game_demo", "scenes/pause.scene.ron", "main_menu_button", "quit_button", "resume_button"),
    ] {
        for support in [true, false] {
            let mut app = app();
            app.insert_resource(QuitSupport(support));
            load_base(&mut app, scene_from("base", "", ""));
            load_overlay(&mut app, real_scene(project, file));
            let ids = ids(&mut app);
            assert!(ids.iter().any(|i| i == main_menu), "{project}/{file}: Main Menu is always there: {ids:?}");
            assert!(ids.iter().any(|i| i == default_focus), "{project}/{file}: the default-focus button exists");
            assert_eq!(ids.iter().any(|i| i == quit), support, "{project}/{file}: Quit exists only where the app can quit (support: {support})");
            assert!(app.world_mut().query::<&OverlayEntity>().iter(app.world()).count() > 0, "the overlay loaded");
            assert_eq!(real_scene(project, file).default_focus.as_deref(), Some(default_focus), "{project}/{file}: default_focus is never the destructive button");
        }
    }
}

// ── ClearInventory ────────────────────────────────────────────────────────────────────────────

#[test]
fn clear_inventory_empties_the_primary_players_bag_and_keeps_the_bar_assignments() {
    let mut app = app();
    app.world_mut().insert_resource(PlayerInventory::new(8));
    spawn_player(&mut app);
    fill_bag(&mut app, &[("potion", 7), ("sword", 1), ("pelt", 3)]);
    {
        let mut assignments = app.world_mut().resource_mut::<ActionBarAssignments>();
        assignments.assign("main", "7", "potion");
        assignments.clear("main", "8");
    }
    assert!(bag_total(&app) > 0, "precondition: the bag holds items");
    app.world_mut().resource_mut::<Messages<GameEvent>>().clear();

    run(&mut app, Action::ClearInventory);

    assert_eq!(bag_total(&app), 0, "every stack is gone");
    assert_eq!(app.world().resource::<PlayerInventory>().slots.len(), 8, "the bag keeps its size");
    assert!(app.world().resource::<PlayerInventory>().slots.iter().all(Option::is_none));
    let assignments = app.world().resource::<ActionBarAssignments>();
    assert_eq!(assignments.get("main", "7"), Some(&Assignment::Assigned("potion".to_string())), "assignments are left alone");
    assert_eq!(assignments.get("main", "8"), Some(&Assignment::Cleared));
    assert_eq!(assignments.len(), 2);
    assert!(!app.world().resource::<Seen>().0.iter().any(|n| n.starts_with("inventory.")), "no inventory event, failure or success: {:?}", app.world().resource::<Seen>().0);
}

#[test]
fn clear_inventory_on_an_empty_bag_does_nothing_and_says_nothing() {
    let mut app = app();
    app.world_mut().insert_resource(PlayerInventory::new(4));
    spawn_player(&mut app);
    let before = app.world().resource::<Seen>().0.len();
    run(&mut app, Action::ClearInventory);
    assert_eq!(bag_total(&app), 0);
    assert_eq!(app.world().resource::<Seen>().0.len(), before, "no event at all on an empty bag: {:?}", app.world().resource::<Seen>().0);
}

#[test]
fn clear_inventory_clears_the_bag_without_a_player_entity() {
    // The bag is the PlayerInventory resource: a run-start rule fires before the player spawns and must still clear it.
    let mut app = app();
    app.world_mut().insert_resource(PlayerInventory::new(4));
    fill_bag(&mut app, &[("potion", 2)]);
    run(&mut app, Action::ClearInventory);
    assert_eq!(bag_total(&app), 0, "no player entity and no remembered spawn id: the bag is still cleared");
}

// ── the leave path, end to end ────────────────────────────────────────────────────────────────

/// A running `primitive_world` (its real FSM), a player in the world, the pause menu open (the real pause scene as an overlay). A score and health of
/// a half-played run are set so the reset on the next start is visible.
fn paused_primitive_world() -> (App, Entity) {
    let mut app = app();
    app.world_mut().insert_resource(real_state_machine("primitive_world"));
    app.world_mut().resource_mut::<LogicState>().0 = "playing".to_string();
    load_base(&mut app, scene_from("main", "", ""));
    let player = spawn_player(&mut app);
    real_stats(&mut app, "primitive_world");
    app.world_mut().resource_mut::<LoadedStats>().0.insert("player_health".to_string(), health_stat(20.0));
    for key in ["poison", "overheal", "mana_surge"] {
        app.world_mut().resource_mut::<ActionQueue>().push(Action::ApplyModifier { modifier_key: key.to_string() });
    }
    frames(&mut app, 4);
    assert_eq!(active_modifiers(&app), 3, "precondition: the run has three active buffs");
    app.world_mut().resource_mut::<GameVariables>().0.insert("score".to_string(), "40".to_string());
    app.world_mut().resource_mut::<GameVariables>().0.insert("health".to_string(), "20".to_string());

    click(&mut app, "toggle_pause");
    assert_eq!(app.world().resource::<LogicState>().0, "paused", "the pause key / button takes the FSM to paused");
    assert!(paused(&app), "and PauseGame ran");
    load_overlay(&mut app, real_scene("primitive_world", "scenes/pause.scene.ron"));
    assert!(app.world_mut().query::<&OverlayEntity>().iter(app.world()).count() > 0, "the pause overlay is up");
    (app, player)
}

#[test]
fn main_menu_from_pause_returns_to_the_start_menu_and_a_second_start_is_clean() {
    let (mut app, player) = paused_primitive_world();
    let resumed_before = seen_count(&app, "game.resumed");

    click_and_load(&mut app, "pause_main_menu", scene_from("start_menu", "", r#"Button((id: "start_game_button", text: "Play", action: "ui.start_game", size: (300.0, 65.0))),"#));
    scene_ready(&mut app, "scenes/start_menu.scene.ron");

    assert_eq!(app.world().resource::<LogicState>().0, "menu", "scene.ready:start_menu took the FSM to the start menu");
    assert_eq!(app.world_mut().query::<&OverlayEntity>().iter(app.world()).count(), 0, "the pause overlay is gone");
    assert!(!paused(&app), "nothing is frozen");
    assert!(!app.world().resource::<SimClock>().is_held(PauseHold::Menu), "the Menu hold is released");
    assert_eq!(seen_count(&app, "game.resumed") - resumed_before, 1, "game.resumed fires exactly once (the Replace load's, the exit action's ResumeGame is a no-op)");
    assert!(app.world().get_entity(player).is_err(), "the player and the rest of the run's world are gone");
    let ids = ids(&mut app);
    assert!(ids.iter().any(|i| i == "start_game_button") && !ids.iter().any(|i| i == "main_menu_button"), "only the start menu's UI is left: {ids:?}");
    assert_eq!(app.world().resource::<Exits>().0, 0);

    // Play again: the run-start rule resets what the last run left (primitive_world's reset list: score, health, status, buff, player_health).
    scene_ready(&mut app, "scenes/main.scene.ron");
    assert_eq!(var(&app, "score"), "0");
    assert_eq!(var(&app, "health"), "100");
    assert_eq!(stat_now(&app, "player_health"), 100.0);
    assert_eq!(stat_now(&app, "player_mana"), 80.0, "mana is back at its stats.ron base");
    assert_eq!(active_modifiers(&app), 0, "no poison / overheal / mana_surge survives into the new run");
    assert_eq!(app.world().resource::<LogicState>().0, "playing", "the second start is a normal run");
}

#[test]
fn the_start_menu_silences_the_run_music() {
    // `menu`'s entry_actions run StopMusic: the music of a run must not play under the start menu.
    let sm = real_machine("primitive_world");
    let menu = sm.states.iter().find(|s| s.name == "menu").expect("menu state");
    assert!(menu.entry_actions.contains(&Action::StopMusic), "primitive_world's start menu stops the run music: {:?}", menu.entry_actions);
    let sm = real_machine("3rd_person_game_demo");
    let menu = sm.states.iter().find(|s| s.name == "menu").expect("menu state");
    assert!(menu.entry_actions.contains(&Action::StopMusic), "3rd_person_game_demo's start menu stops the run music: {:?}", menu.entry_actions);
}

#[test]
fn main_menu_from_game_over_also_loads_the_start_menu() {
    let mut app = app();
    app.world_mut().insert_resource(real_state_machine("primitive_world"));
    app.world_mut().resource_mut::<LogicState>().0 = "game_over".to_string();
    click_and_load(&mut app, "game_over_main_menu", scene_from("start_menu", "", ""));
}

#[test]
fn the_3rd_person_pause_menu_has_a_working_main_menu_binding() {
    let mut app = app();
    app.world_mut().insert_resource(real_state_machine("3rd_person_game_demo"));
    app.world_mut().resource_mut::<LogicState>().0 = "paused".to_string();
    run(&mut app, Action::PauseGame);
    click_and_load(&mut app, "pause_main_menu", scene_from("start_menu", "", ""));
    scene_ready(&mut app, "scenes/start_menu.scene.ron");
    assert_eq!(app.world().resource::<LogicState>().0, "menu");
    assert!(!paused(&app));
}

#[test]
fn the_3rd_person_run_start_empties_the_bag_of_the_last_run() {
    let mut app = app();
    app.world_mut().insert_resource(PlayerInventory::new(20));
    app.world_mut().insert_resource(real_state_machine("3rd_person_game_demo"));
    app.world_mut().resource_mut::<LogicState>().0 = "menu".to_string();
    real_stats(&mut app, "3rd_person_game_demo");
    // No player entity: scene.ready:main fires before the Spawn rule runs, so the reset must not depend on one.
    fill_bag(&mut app, &[("health_potion", 3), ("iron_sword", 1)]);
    app.world_mut().resource_mut::<LoadedStats>().0.get_mut("gold").unwrap().current = 5.0;
    app.world_mut().resource_mut::<LoadedStats>().0.get_mut("player_mana").unwrap().current = 3.0;
    assert!(bag_total(&app) > 0);

    scene_ready(&mut app, "scenes/main.scene.ron");

    assert_eq!(bag_total(&app), 0, "Main Menu then Play gives an empty bag");
    assert_eq!(stat_now(&app, "gold"), 200.0, "gold is back at its stats.ron base");
    assert_eq!(stat_now(&app, "player_mana"), 60.0);
}

// ── a failed scene load, and Resume / TogglePause while a load is pending ─────────────────────

/// Runs real frames (the asset server reads in the background) until the app is in `state`, at most 5 s.
fn wait_for_state(app: &mut App, state: AppState) -> AppState {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        app.update();
        let now = app.world().resource::<State<AppState>>().get().clone();
        if now == state || std::time::Instant::now() >= deadline {
            return now;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn failure_paths(app: &App) -> Vec<String> {
    app.world().resource::<ironhold_core::runtime::scene_manager::LoadFailure>().entries.iter().map(|e| e.path.clone()).collect()
}

#[test]
fn a_replace_load_of_a_missing_scene_enters_the_error_screen_and_clears_the_pending_state() {
    let mut app = app();
    force_app_state(&mut app, AppState::InGame);
    run(&mut app, Action::LoadScene("scenes/does_not_exist.scene.ron".to_string()));
    let reached = wait_for_state(&mut app, AppState::LoadFailed);
    assert_eq!(reached, AppState::LoadFailed, "a scene that cannot be loaded ends on the error screen, not in LoadingScene forever");
    assert_eq!(*app.world().resource::<ReplaceLoad>(), ReplaceLoad::Idle, "no pending state leaks out of the failure");
    let paths = failure_paths(&app);
    assert!(paths.len() == 1 && paths[0].ends_with("scenes/does_not_exist.scene.ron"), "the entry names the scene: {paths:?}");
    assert!(app.world().resource::<ironhold_core::DebugState>().load_error.contains("scene failed to load"));
}

#[test]
fn main_menu_from_pause_with_an_unloadable_start_menu_ends_on_the_error_screen() {
    let mut app = app();
    force_app_state(&mut app, AppState::InGame);
    app.world_mut().insert_resource(real_state_machine("primitive_world"));
    app.world_mut().resource_mut::<LogicState>().0 = "paused".to_string();
    run(&mut app, Action::PauseGame);
    assert!(paused(&app));
    click(&mut app, "pause_main_menu");
    // The harness has no asset files, so the real LoadScene("scenes/start_menu.scene.ron") fails.
    assert_eq!(wait_for_state(&mut app, AppState::LoadFailed), AppState::LoadFailed);
    assert_eq!(*app.world().resource::<ReplaceLoad>(), ReplaceLoad::Idle);
    assert!(failure_paths(&app).iter().any(|p| p.ends_with("scenes/start_menu.scene.ron")));
}

#[test]
fn resume_and_toggle_pause_are_ignored_while_a_replace_load_is_pending_and_work_after_it() {
    let mut app = app();
    run(&mut app, Action::PauseGame);
    assert!(app.world().resource::<SimClock>().is_held(PauseHold::Menu));
    app.world_mut().insert_resource(ReplaceLoad::Requested);
    run(&mut app, Action::ResumeGame);
    assert!(app.world().resource::<SimClock>().is_held(PauseHold::Menu), "ResumeGame does nothing while a scene load is pending");
    run(&mut app, Action::TogglePause);
    assert!(app.world().resource::<SimClock>().is_held(PauseHold::Menu), "and neither does TogglePause");
    app.world_mut().insert_resource(ReplaceLoad::Idle);
    run(&mut app, Action::ResumeGame);
    assert!(!app.world().resource::<SimClock>().is_held(PauseHold::Menu), "once the load is done (or failed) Resume works again");
    app.world_mut().insert_resource(ReplaceLoad::Announced);
    run(&mut app, Action::TogglePause);
    assert!(!app.world().resource::<SimClock>().is_held(PauseHold::Menu), "TogglePause cannot pause while a load is pending either");
}

#[test]
fn a_failed_main_menu_load_removes_the_old_world_and_nothing_behind_the_error_screen_answers_input() {
    use ironhold_core::runtime::menu_focus::MenuFocus;
    use ironhold_core::runtime::BackgroundMusic;
    use ironhold_core::runtime::scene_manager::LoadFailure;
    let mut app = app();
    app.world_mut().insert_resource(real_state_machine("primitive_world"));
    app.world_mut().resource_mut::<LogicState>().0 = "playing".to_string();
    load_base(&mut app, scene_from("main", "", ""));
    spawn_player(&mut app);
    app.world_mut().spawn(BackgroundMusic);
    click(&mut app, "toggle_pause");
    load_overlay(&mut app, real_scene("primitive_world", "scenes/pause.scene.ron"));
    assert!(app.world_mut().query::<&OverlayEntity>().iter(app.world()).count() > 0, "precondition: the pause overlay is up");
    assert!(app.world_mut().query::<&UiAction>().iter(app.world()).count() > 0, "precondition: its buttons exist");
    let pad = support::connect_test_gamepad(&mut app);

    // The harness has no asset files, so the real LoadScene of the start menu fails.
    click(&mut app, "pause_main_menu");
    assert_eq!(wait_for_state(&mut app, AppState::LoadFailed), AppState::LoadFailed);
    frames(&mut app, 3);

    assert_eq!(app.world_mut().query::<&OverlayEntity>().iter(app.world()).count(), 0, "the pause overlay is gone");
    assert_eq!(app.world_mut().query::<&LevelEntity>().iter(app.world()).count(), 0, "the level (player, world UI) is gone");
    assert_eq!(app.world_mut().query::<&BackgroundMusic>().iter(app.world()).count(), 0, "the music is stopped");
    assert_eq!(app.world_mut().query::<&UiAction>().iter(app.world()).count(), 0, "no button of the old world is left to click");
    assert!(app.world().resource::<MenuFocus>().is_idle(), "the menu focus is cleared");
    let panel_blocks = app.world_mut().query::<(&Name, &bevy::ui::FocusPolicy)>().iter(app.world()).any(|(n, f)| n.as_str() == "LoadFailurePanel" && *f == bevy::ui::FocusPolicy::Block);
    assert!(panel_blocks, "the error panel exists and blocks clicks");

    // South / Enter on the (gone) focused button emit nothing, and the app stays on the error screen.
    app.world_mut().resource_mut::<Messages<UiEvent>>().clear();
    support::press_gamepad_button(&mut app, pad, GamepadButton::South);
    app.update();
    let emitted: Vec<String> = app.world().resource::<Messages<UiEvent>>().iter_current_update_messages().map(|e| { let UiEvent::ButtonPressed(t) = e; t.clone() }).collect();
    assert!(emitted.is_empty(), "no UiEvent from a press behind the error screen: {emitted:?}");
    assert!(app.world().get_resource::<LoadFailure>().is_some());
    assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::LoadFailed, "LoadFailed stays terminal");
}
