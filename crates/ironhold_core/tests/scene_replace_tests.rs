//! Fixed-tick plan, Phase 4c, Open questions 17 and 18: the old-world window of a Replace load and what the teardown throws away.
//!
//! These tests drive the **real** path: the executor's `LoadScene` arm (in the tick), the state change, `spawn_scene_v2` (`Update`). Only the asset is
//! swapped for an in-memory scene, because a test app has no files to load.

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

use ironhold_core::runtime::scene_manager::{
    BehaviorHandle, DelayedEventQueue, PendingBehavior, PendingEntitySpawns, PendingSceneLoadMode, ReplaceLoad, SceneHandleV2, SceneReadyWatermark,
};
use ironhold_core::runtime::sim_tick::SimTick;
use ironhold_core::runtime::{ActionQueue, GameEvent, LevelEntity, LoadedAssetCatalog, LoadedPrefabCatalog, LoadedStateMachine, SceneEvent, SpawnId, SpawnRegistry, UiEvent};
use ironhold_core::schema::project::StateMachineAsset;
use ironhold_core::schema::{Action, GameSceneV2, ProjectConfig, ProjectConfigHandle};

mod support;
use support::setup_test_app;

#[derive(Resource, Default)]
struct Seen(Vec<String>);

fn record(mut reader: MessageReader<GameEvent>, mut seen: ResMut<Seen>) {
    for GameEvent::Trigger(name) in reader.read() {
        seen.0.push(name.clone());
    }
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

fn tick(app: &App) -> u64 {
    app.world().resource::<SimTick>().0
}

fn replace_load(app: &App) -> ReplaceLoad {
    *app.world().resource::<ReplaceLoad>()
}

/// What the asset server would do once `b.scene.ron` has loaded: an in-memory scene under the handle the executor inserted.
fn provide_the_new_scene(app: &mut App) {
    let config_handle = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
        schema_version: 1,
        initial_scene: "scenes/t.ron".to_string(),
        ..Default::default()
    });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str("(schema_version: 2, entities: [], ui: [])").unwrap();
    let scene_handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
}

fn rules(src: &str) -> LoadedStateMachine {
    LoadedStateMachine(Some(ron::de::from_str(src).expect("state machine")))
}

#[test]
fn the_teardown_waits_for_a_tick_to_read_scene_unloading_even_when_the_next_frame_runs_no_tick() {
    let mut app = app_at(144.0);
    app.world_mut().insert_resource(rules(
        "(schema_version: 1, initial_state: \"a\", states: [(name: \"a\")], global_on: [\
            (event: \"scene.unloading:old\", do_actions: [EmitEvent(\"ran.unloading\")]),\
            (event: \"scene.requested:level\", do_actions: [EmitEvent(\"ran.requested\")]),\
        ])",
    ));
    app.world_mut().resource_mut::<ironhold_core::DebugState>().scene = "scenes/old.scene.ron".to_string();
    let old_world = app.world_mut().spawn(LevelEntity).id();

    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadScene("scenes/level.scene.ron".to_string()));
    // Run frames until the executor's tick has taken the request.
    for _ in 0..8 {
        app.update();
        if replace_load(&app) != ReplaceLoad::Idle {
            break;
        }
    }
    assert_eq!(replace_load(&app), ReplaceLoad::Requested, "the request was taken and nothing has read its events yet");
    provide_the_new_scene(&mut app);

    // From here every frame could tear the old world down (the new scene is in memory). It must not before an interpreter step has read the events.
    let mut waited_on_a_tickless_frame = false;
    for _ in 0..20 {
        let before = tick(&app);
        let announced_before = replace_load(&app) != ReplaceLoad::Requested;
        app.update();
        if tick(&app) == before && !announced_before {
            waited_on_a_tickless_frame = true;
            assert!(app.world().get_entity(old_world).is_ok(), "the old world is still there on a frame that ran no tick");
            assert_eq!(replace_load(&app), ReplaceLoad::Requested);
        }
        if replace_load(&app) == ReplaceLoad::Idle {
            break;
        }
    }
    assert!(waited_on_a_tickless_frame, "precondition: at 144 Hz a frame without a tick follows the request frame");
    assert_eq!(replace_load(&app), ReplaceLoad::Idle, "the teardown ran once the events were read");
    let seen = app.world().resource::<Seen>().0.clone();
    assert!(seen.contains(&"ran.unloading".to_string()), "scene.unloading ran (in the old world): {seen:?}");
    assert!(seen.contains(&"ran.requested".to_string()), "scene.requested ran: {seen:?}");
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().get_entity(old_world).is_err(), "and the old world is gone afterwards");
}

#[test]
fn an_overlay_load_is_refused_while_a_replace_load_is_pending() {
    let mut app = app_at(64.0);
    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadScene("level.scene.ron".to_string()));
    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadSceneOverlay("pause.scene.ron".to_string()));
    app.world_mut().resource_mut::<ActionQueue>().push(Action::ToggleOverlay("pause.scene.ron".to_string()));
    app.update();
    assert!(replace_load(&app).is_pending());
    assert_eq!(*app.world().resource::<PendingSceneLoadMode>(), PendingSceneLoadMode::Replace, "the overlay did not take the load mode over");
    let handle = app.world().resource::<SceneHandleV2>();
    let path = app.world().resource::<AssetServer>().get_path(&handle.0).map(|p| p.path().to_string_lossy().replace('\\', "/")).unwrap_or_default();
    assert!(path.ends_with("level.scene.ron"), "the handle is still the scene's: {path}");
}

// ---------------------------------------------------------------------------------------------------------------------
// Decision 3: what the old scene set in motion does not reach the new one
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Resource, Default)]
struct LoadFrame(bool);

fn spawn_action(id: &str) -> String {
    format!("Spawn(prefab: \"enemy_orc_melee\", id: Some(\"{id}\"), position: None, spawn_point: None, yaw_deg: None, at_entity: None)")
}

fn orc_catalogs(app: &mut App) {
    use ironhold_core::schema::catalog::{AssetCatalog, ModelCatalogEntry, PrefabCatalog, PrefabDef, PrefabKind};
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([("orc".to_string(), ModelCatalogEntry { path: "shared/models/creatures/orc.glb#Scene0".to_string() })]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([("enemy_orc_melee".to_string(), PrefabDef { kind: PrefabKind::Actor, model: "orc".to_string(), ..Default::default() })]),
        ..Default::default()
    }));
}

#[test]
fn a_spawn_and_a_delayed_event_that_follow_a_scene_ready_load_scene_do_not_reach_the_new_scene() {
    // Scene A's `scene.ready:t` rule loads B. A behaviour's `entry_actions` (which run after the scene's rules in the same tick, Open question 13) spawn three
    // orcs (the cap is two per tick, so one stays queued) and start a delayed event: all pushed *after* the `LoadScene` arm cleared the queues.
    let mut app = app_at(64.0);
    orc_catalogs(&mut app);
    app.init_resource::<LoadFrame>();
    app.world_mut().insert_resource(rules(
        "(schema_version: 1, initial_state: \"a\", states: [(name: \"a\")], global_on: [(event: \"scene.ready:t\", do_actions: [LoadScene(\"b.scene.ron\")])])",
    ));
    let entry = format!(
        "[{}, {}, {}, EmitEventAfterDelay(event: \"leaked.delayed\", delay_secs: 5.0)]",
        spawn_action("leak_a"), spawn_action("leak_b"), spawn_action("leak_c")
    );
    let handle = app.world_mut().resource_mut::<Assets<StateMachineAsset>>().add(
        ron::de::from_str::<StateMachineAsset>(&format!("(schema_version: 1, initial_state: \"s\", states: [(name: \"s\", entry_actions: {entry})])")).unwrap(),
    );
    app.add_systems(
        Update,
        move |mut flag: ResMut<LoadFrame>,
              mut commands: Commands,
              mut events: MessageWriter<SceneEvent>,
              mut watermark: ResMut<SceneReadyWatermark>,
              ui: Res<Messages<UiEvent>>,
              game: Res<Messages<GameEvent>>| {
            if std::mem::take(&mut flag.0) {
                commands.spawn((SpawnId("npc_1".to_string()), PendingBehavior(handle.clone())));
                watermark.stamp(&ui, &game);
                events.write(SceneEvent::Ready("t".to_string()));
            }
        },
    );
    app.world_mut().resource_mut::<LoadFrame>().0 = true;
    // The load frame, then the tick that reads `scene.ready`: it runs `LoadScene` first, then the behaviour's entry actions.
    for _ in 0..8 {
        app.update();
        if replace_load(&app).is_pending() {
            break;
        }
    }
    assert!(replace_load(&app).is_pending(), "the scene.ready rule requested the load");
    let npc = app.world_mut().query_filtered::<Entity, With<BehaviorHandle>>().iter(app.world()).next();
    assert!(npc.is_some(), "the behaviour started in that tick");
    assert!(!app.world().resource::<DelayedEventQueue>().0.is_empty(), "precondition: the old world's delayed event is queued (it followed LoadScene)");
    let queued = app.world().resource::<PendingEntitySpawns>().0.len();
    let spawned = app.world().resource::<SpawnRegistry>().entities.keys().filter(|k| k.starts_with("leak_")).count();
    assert_eq!(queued + spawned, 3, "precondition: the three spawns followed LoadScene (queued {queued}, spawned {spawned})");
    assert!(queued >= 1, "precondition: the spawn cap left one in the queue");

    provide_the_new_scene(&mut app);
    for _ in 0..8 {
        app.update();
        if !replace_load(&app).is_pending() {
            break;
        }
    }
    assert_eq!(replace_load(&app), ReplaceLoad::Idle, "the new scene is up");
    for _ in 0..6 {
        app.update();
    }
    assert!(app.world().resource::<DelayedEventQueue>().0.is_empty(), "no delayed event of the old scene");
    assert!(app.world().resource::<PendingEntitySpawns>().0.is_empty(), "no queued spawn of the old scene");
    let leaked: Vec<String> = app.world_mut().query::<&SpawnId>().iter(app.world()).map(|s| s.0.clone()).filter(|id| id.starts_with("leak_")).collect();
    assert!(leaked.is_empty(), "no spawn of the old scene exists in the new one: {leaked:?}");
    assert!(!app.world().resource::<SpawnRegistry>().entities.keys().any(|k| k.starts_with("leak_")), "and none is registered");
    assert!(!app.world().resource::<Seen>().0.iter().any(|n| n == "leaked.delayed"), "the delayed event never fired");
}
