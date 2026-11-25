//! The capture layer (fixed tick plan, Phase 3): what happens to a click or a key on the frames around a scene load. The order and
//! membership of the layer are pinned in `schedule_order_tests.rs`; the latch clear in `sim_input_tests.rs`.

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use std::time::Duration;

use ironhold_core::capabilities::inventory::LoadedInventoryUi;
use ironhold_core::capabilities::slot_menu::{MenuConfirm, MenuRowKind, SlotMenu, SlotMenuRow, CONFIRM_ARM_MS};
use ironhold_core::runtime::{LoadedKeyBindings, SceneHandleV2, UiEvent};
use ironhold_core::schema::{AppState, GameSceneV2, ProjectConfig, ProjectConfigHandle};

mod support;
use support::setup_test_app;

#[derive(Resource, Default)]
struct SeenUi(Vec<String>);

fn record_ui(mut reader: MessageReader<UiEvent>, mut seen: ResMut<SeenUi>) {
    for UiEvent::ButtonPressed(t) in reader.read() {
        seen.0.push(t.clone());
    }
}

fn seen(app: &App) -> Vec<String> {
    app.world().resource::<SeenUi>().0.clone()
}

/// An app with a bag menu asking "Destroy 3 potions?" and its Yes row, in `state`.
fn destroy_menu_app(state: AppState) -> (App, Entity) {
    let mut app = setup_test_app();
    app.init_resource::<SeenUi>().add_systems(Update, record_ui);
    // `Time<Real>` is wall-clock: let the confirm be older than its arming delay without waiting on the real clock for each frame.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(CONFIRM_ARM_MS + 50)));
    app.update();
    app.world_mut().insert_resource(State::new(state));
    app.world_mut().resource_mut::<LoadedInventoryUi>().slot_menu = Some(SlotMenu {
        slot_index: 0,
        item_key: "potion".to_string(),
        count: 3,
        total: 3,
        merchant: None,
        confirm: Some(MenuConfirm::Destroy),
        confirm_since_ms: 0,
    });
    let yes = app.world_mut().spawn((SlotMenuRow(MenuRowKind::Yes), Interaction::None)).id();
    // No update here: `slot_menu_sync_system` closes a menu whose panel is missing, and the press must reach the capture layer first.
    (app, yes)
}

fn press_yes(app: &mut App, yes: Entity) {
    *app.world_mut().get_mut::<Interaction>(yes).unwrap() = Interaction::Pressed;
    app.update();
}

#[test]
fn a_destroy_yes_pressed_in_game_is_a_destroy_event_with_the_menus_quantity() {
    // The control for the test below: the same press does fire in game, so the gate is what stops it.
    let (mut app, yes) = destroy_menu_app(AppState::InGame);
    press_yes(&mut app, yes);
    assert_eq!(seen(&app), vec!["destroy_item:potion".to_string()]);
}

#[test]
fn a_destroy_yes_pressed_while_a_scene_loads_does_nothing() {
    // On the frame a Replace load spawns the new scene, `spawn_scene_v2` resets `LoadedInventoryUi` (dropping `menu_action`) AFTER the capture
    // layer ran. A Yes the old bag menu still showed would then reach `default_panel_actions_system` with no quantity, which means every unit
    // of the item. The click systems only act in game.
    let (mut app, yes) = destroy_menu_app(AppState::LoadingScene);
    press_yes(&mut app, yes);
    assert!(seen(&app).is_empty(), "no destroy event while a scene loads: {:?}", seen(&app));
}

#[test]
fn a_key_on_the_first_frame_in_game_uses_the_new_scenes_bindings() {
    // A Replace load rewrites the key bindings in the frame it spawns; `InGame` starts the frame after. Capture runs before `Update`, so the
    // first in-game frame must already read the new scene's bindings, not the old scene's.
    let mut app = setup_test_app();
    app.init_resource::<SeenUi>().add_systems(Update, record_ui);
    for _ in 0..3 {
        app.update();
    }
    app.world_mut().insert_resource(State::new(AppState::InGame));
    app.world_mut().insert_resource(LoadedKeyBindings(std::collections::BTreeMap::from([("KeyR".to_string(), "old_scene_key".to_string())])));

    let config_handle = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
        schema_version: 1,
        initial_scene: "scenes/t.ron".to_string(),
        ..Default::default()
    });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str(r#"(schema_version: 2, entities: [], ui: [], scene_key_bindings: {"KeyR": "new_scene_key"})"#).unwrap();
    let scene_handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);

    let release = |app: &mut App| {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release_all();
        keys.clear();
    };
    let mut pressed_on_first_in_game_frame = false;
    for _ in 0..10 {
        release(&mut app);
        let spawned = app.world().resource::<LoadedKeyBindings>().0.get("KeyR").is_some_and(|t| t == "new_scene_key");
        if spawned {
            // The frame after the spawn frame is the first one in game.
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyR);
            pressed_on_first_in_game_frame = true;
        }
        app.update();
        if spawned {
            break;
        }
    }
    assert!(pressed_on_first_in_game_frame, "the load never spawned the scene");
    assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::InGame);
    assert_eq!(seen(&app), vec!["new_scene_key".to_string()], "the press on the first in-game frame uses the new scene's binding");
}
