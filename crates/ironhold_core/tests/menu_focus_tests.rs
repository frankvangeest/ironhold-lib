//! Menu focus core (`planning/features/menu_focus_core.md`): gamepad and keyboard navigation of UI buttons.
//!
//! Real scene loads spawn the buttons (so the loader's `MenuFocusable` marker, layer and `default_focus` are exercised); the harness has no UI
//! layout, so each test gives the buttons a `ComputedNode`, `UiGlobalTransform` and `InheritedVisibility` itself (`layout`).

use bevy::input::gamepad::{GamepadButton, RawGamepadButtonChangedEvent, RawGamepadEvent};
use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use std::time::Duration;

use ironhold_core::capabilities::player::CharacterController;
use ironhold_core::capabilities::camera::FlycamCameraMode;
use ironhold_core::capabilities::player::BoundGamepad;
use ironhold_core::runtime::menu_focus::{MenuFocus, MenuFocusable, MenuLayer, PULSE_SECS};
use ironhold_core::runtime::scene_manager::ProjectClaimedGamepadBindings;
use ironhold_core::runtime::scene_manager::UiNodeId;
use ironhold_core::runtime::sim_clock::{PauseHold, SimClock};
use ironhold_core::runtime::{ActionQueue, PendingSceneLoadMode, SceneHandleV2, UiEvent};
use ironhold_core::schema::player::InputMap;
use ironhold_core::schema::{Action, AppState, GameSceneV2, ProjectConfig, ProjectConfigHandle};

mod support;
use support::{connect_test_gamepad, press_gamepad_button, setup_test_app};

const MENU: &str = r#"
    Button((id: "play_button", text: "Play", action: "ui.play", position: (16.0, 16.0), size: (200.0, 40.0))),
    Button((id: "options_button", text: "Options", action: "ui.options", position: (16.0, 66.0), size: (200.0, 40.0))),
    Button((id: "quit_button", text: "Quit", action: "ui.quit", position: (16.0, 116.0), size: (200.0, 40.0))),
"#;

/// Loads `ui_ron` as the base scene (a real Replace load). `extra` is extra top-level scene fields (`default_focus: ..`, bindings).
fn load_base(app: &mut App, extra: &str, ui_ron: &str) {
    let config_handle = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
        schema_version: 1,
        initial_scene: "scenes/t.ron".to_string(),
        ..Default::default()
    });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str(&format!("#![enable(implicit_some)]\n(schema_version: 2, name: \"base\", entities: [], {extra} ui: [{ui_ron}])")).unwrap();
    let handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    for _ in 0..3 {
        app.update();
    }
}

/// Loads `ui_ron` as an overlay on top of the running base scene (a real Overlay load).
fn load_overlay(app: &mut App, extra: &str, ui_ron: &str) {
    let scene: GameSceneV2 = ron::de::from_str(&format!("#![enable(implicit_some)]\n(schema_version: 2, name: \"overlay\", entities: [], {extra} ui: [{ui_ron}])")).unwrap();
    let handle = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(handle));
    app.world_mut().insert_resource(PendingSceneLoadMode::Overlay);
    for _ in 0..3 {
        app.update();
    }
}

/// Gives every menu button a layout (the harness has no UI layout pass): `ids` are `(button id, x, y)` centres in logical pixels, 200 x 40.
fn layout(app: &mut App, ids: &[(&str, f32, f32)]) {
    let mut q = app.world_mut().query::<(Entity, &UiNodeId)>();
    let found: Vec<(Entity, String)> = q.iter(app.world()).map(|(e, n)| (e, n.0.clone())).collect();
    for (entity, id) in found {
        if let Some((_, x, y)) = ids.iter().find(|(i, _, _)| *i == id) {
            app.world_mut().entity_mut(entity).insert((
                ComputedNode { size: Vec2::new(200.0, 40.0), inverse_scale_factor: 1.0, ..default() },
                UiGlobalTransform::from_xy(*x, *y),
                InheritedVisibility::VISIBLE,
            ));
        }
    }
}

const MENU_LAYOUT: [(&str, f32, f32); 3] = [("play_button", 116.0, 36.0), ("options_button", 116.0, 86.0), ("quit_button", 116.0, 136.0)];

/// A menu app: the base `MENU` scene loaded, laid out, one pad connected. Ticks 1/20 s per update so the real-time pulse is measurable.
fn menu_app() -> (App, Entity) {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.update();
    load_base(&mut app, "", MENU);
    let pad = connect_test_gamepad(&mut app);
    layout(&mut app, &MENU_LAYOUT);
    app.update();
    app.update();
    (app, pad)
}

fn entity_of(app: &mut App, id: &str) -> Entity {
    let mut q = app.world_mut().query::<(Entity, &UiNodeId)>();
    q.iter(app.world()).find(|(_, n)| n.0 == id).map(|(e, _)| e).unwrap_or_else(|| panic!("no node with id {id}"))
}

fn focused(app: &App) -> Option<Entity> {
    app.world().resource::<MenuFocus>().shared().focused
}

fn visible(app: &App) -> bool {
    app.world().resource::<MenuFocus>().shared().visible
}

/// Releases then presses `button` in one frame, so every call is a fresh `just_pressed` (a pad button that is still down would not edge again).
fn press(app: &mut App, pad: Entity, button: GamepadButton) {
    app.world_mut()
        .resource_mut::<Messages<RawGamepadEvent>>()
        .write(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(pad, button, 0.0)));
    press_gamepad_button(app, pad, button);
    app.update();
}

/// Every `ButtonPressed` trigger written in the last update.
fn pressed_triggers(app: &App) -> Vec<String> {
    app.world()
        .resource::<Messages<UiEvent>>()
        .iter_current_update_messages()
        .map(|e| {
            let UiEvent::ButtonPressed(t) = e;
            t.clone()
        })
        .collect()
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

// ── the marker ────────────────────────────────────────────────────────────────────────────────

#[test]
fn the_loader_marks_buttons_and_icon_buttons_with_their_layer_and_spawn_order() {
    let (mut app, _pad) = menu_app();
    let mut q = app.world_mut().query::<(&UiNodeId, &MenuFocusable)>();
    let mut got: Vec<(String, MenuLayer, u32)> = q.iter(app.world()).map(|(n, m)| (n.0.clone(), m.layer, m.order)).collect();
    got.sort_by_key(|g| g.2);
    assert_eq!(
        got,
        vec![
            ("play_button".to_string(), MenuLayer::Base, 0),
            ("options_button".to_string(), MenuLayer::Base, 1),
            ("quit_button".to_string(), MenuLayer::Base, 2),
        ]
    );
}

#[test]
fn a_button_without_a_ui_action_is_never_focusable() {
    let (mut app, pad) = menu_app();
    // An inventory-slot style `Button`: no `UiAction`, no `MenuFocusable`.
    let slot = app.world_mut().spawn((
        Button,
        Node::default(),
        ComputedNode { size: Vec2::new(200.0, 40.0), inverse_scale_factor: 1.0, ..default() },
        UiGlobalTransform::from_xy(116.0, 6.0),
        InheritedVisibility::VISIBLE,
    )).id();
    press(&mut app, pad, GamepadButton::DPadDown);
    for _ in 0..3 {
        press(&mut app, pad, GamepadButton::DPadUp);
    }
    assert_ne!(focused(&app), Some(slot), "the slot Button is above every menu button and must still be unreachable");
    assert_eq!(focused(&app), Some(entity_of(&mut app, "play_button")));
    assert!(app.world().get::<MenuFocusable>(slot).is_none());
}

// ── showing the ring, moving, activating ──────────────────────────────────────────────────────

#[test]
fn the_first_press_only_shows_the_ring_and_emits_nothing() {
    let (mut app, pad) = menu_app();
    let play = entity_of(&mut app, "play_button");
    assert!(!visible(&app), "the ring starts hidden");
    assert_eq!(focused(&app), Some(play), "focus is chosen (top-left) but not shown");
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(visible(&app));
    assert_eq!(focused(&app), Some(play), "the first press does not move the focus");
    assert!(pressed_triggers(&app).is_empty());
}

#[test]
fn a_first_south_press_only_shows_the_ring_it_does_not_activate() {
    let (mut app, pad) = menu_app();
    press(&mut app, pad, GamepadButton::South);
    assert!(visible(&app));
    assert!(pressed_triggers(&app).is_empty(), "the first press of any kind only shows the ring");
}

#[test]
fn the_dpad_moves_focus_down_a_column_and_back() {
    let (mut app, pad) = menu_app();
    press(&mut app, pad, GamepadButton::DPadDown); // show
    press(&mut app, pad, GamepadButton::DPadDown);
    assert_eq!(focused(&app), Some(entity_of(&mut app, "options_button")));
    press(&mut app, pad, GamepadButton::DPadDown);
    assert_eq!(focused(&app), Some(entity_of(&mut app, "quit_button")));
    press(&mut app, pad, GamepadButton::DPadUp);
    assert_eq!(focused(&app), Some(entity_of(&mut app, "options_button")));
}

#[test]
fn south_emits_exactly_the_event_a_click_emits_and_never_touches_interaction() {
    let (mut app, pad) = menu_app();
    press(&mut app, pad, GamepadButton::DPadDown); // show
    press(&mut app, pad, GamepadButton::DPadDown); // options
    press(&mut app, pad, GamepadButton::South);
    assert_eq!(pressed_triggers(&app), vec!["options".to_string()], "exactly one ButtonPressed with the focused button's trigger");
    let mut q = app.world_mut().query_filtered::<&Interaction, With<MenuFocusable>>();
    assert!(q.iter(app.world()).all(|i| *i == Interaction::None), "the pad never writes Interaction");
}

#[test]
fn the_keyboard_arrows_and_enter_navigate_and_activate_too() {
    let (mut app, _pad) = menu_app();
    let press_key = |app: &mut App, key: KeyCode| {
        app.world_mut().resource_mut::<Messages<UiEvent>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
    };
    press_key(&mut app, KeyCode::ArrowDown); // show
    press_key(&mut app, KeyCode::ArrowDown);
    assert_eq!(focused(&app), Some(entity_of(&mut app, "options_button")));
    press_key(&mut app, KeyCode::Enter);
    assert_eq!(pressed_triggers(&app), vec!["options".to_string()]);
    press_key(&mut app, KeyCode::Space);
    assert!(pressed_triggers(&app).is_empty(), "Space is not an activate key (it is jump and flycam up)");
}

// ── the ring and its pulse ────────────────────────────────────────────────────────────────────

#[test]
fn the_ring_is_an_outline_on_the_focused_button_only_while_visible() {
    let (mut app, pad) = menu_app();
    let play = entity_of(&mut app, "play_button");
    assert!(app.world().get::<Outline>(play).is_none(), "hidden: no outline");
    press(&mut app, pad, GamepadButton::DPadDown);
    app.update();
    let ring = app.world().get::<Outline>(play).expect("the ring on the focused button");
    assert_eq!(ring.width, Val::Px(3.0));
    press(&mut app, pad, GamepadButton::DPadDown);
    app.update();
    assert!(app.world().get::<Outline>(play).is_none(), "the old button loses its ring");
    let options = entity_of(&mut app, "options_button");
    assert!(app.world().get::<Outline>(options).is_some());
    // The ring never writes the button's colours (that is `button_system`'s).
    assert!(app.world().get::<BackgroundColor>(play).is_some());
}

#[test]
fn the_activation_pulse_starts_on_activate_and_ends() {
    let (mut app, pad) = menu_app();
    let play = entity_of(&mut app, "play_button");
    press(&mut app, pad, GamepadButton::DPadDown);
    assert_eq!(app.world().resource::<MenuFocus>().shared().pulse_remaining, 0.0);
    press(&mut app, pad, GamepadButton::South); // the driver starts the pulse; the visual system (same frame, `Update`) draws it
    assert!(app.world().resource::<MenuFocus>().shared().pulse_remaining > 0.0, "the pulse runs after an activate");
    assert_eq!(app.world().get::<Outline>(play).unwrap().width, Val::Px(6.0), "thicker while pulsing");
    for _ in 0..4 {
        app.update(); // 50 ms of real time per update: PULSE_SECS (0.1 s) is over after a few
    }
    assert!(PULSE_SECS <= 0.2);
    assert_eq!(app.world().resource::<MenuFocus>().shared().pulse_remaining, 0.0, "the pulse ends");
    assert_eq!(app.world().get::<Outline>(play).unwrap().width, Val::Px(3.0), "back to the normal ring");
}

// ── mouse ─────────────────────────────────────────────────────────────────────────────────────

#[test]
fn a_hover_moves_focus_and_a_mouse_move_hides_the_ring() {
    let (mut app, pad) = menu_app();
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(visible(&app));
    let quit = entity_of(&mut app, "quit_button");
    app.world_mut().entity_mut(quit).insert(Interaction::Hovered);
    app.update();
    assert_eq!(focused(&app), Some(quit), "hovering a button focuses it");
    app.world_mut().resource_mut::<Messages<MouseMotion>>().write(MouseMotion { delta: Vec2::new(3.0, 0.0) });
    app.update();
    assert!(!visible(&app), "a mouse move hides the ring");
    press(&mut app, pad, GamepadButton::DPadUp);
    assert!(visible(&app) && focused(&app) == Some(quit), "the next pad press shows it again without moving");
}

// ── overlays ──────────────────────────────────────────────────────────────────────────────────

const OVERLAY: &str = r#"
    Button((id: "resume_button", text: "Resume", action: "ui.resume", position: (300.0, 16.0), size: (200.0, 40.0))),
    Button((id: "exit_button", text: "Exit", action: "ui.exit", position: (300.0, 66.0), size: (200.0, 40.0))),
"#;
const OVERLAY_LAYOUT: [(&str, f32, f32); 2] = [("resume_button", 400.0, 36.0), ("exit_button", 400.0, 86.0)];

#[test]
fn an_overlay_restricts_focus_to_its_own_buttons_and_close_restores_the_base_focus() {
    let (mut app, pad) = menu_app();
    press(&mut app, pad, GamepadButton::DPadDown); // show
    press(&mut app, pad, GamepadButton::DPadDown); // options
    let options = entity_of(&mut app, "options_button");
    assert_eq!(focused(&app), Some(options));

    load_overlay(&mut app, "", OVERLAY);
    layout(&mut app, &OVERLAY_LAYOUT);
    app.update();
    let resume = entity_of(&mut app, "resume_button");
    assert_eq!(app.world().get::<MenuFocusable>(resume).unwrap().layer, MenuLayer::Overlay);
    assert_eq!(focused(&app), Some(resume), "the overlay's first button is focused");
    let exit = entity_of(&mut app, "exit_button");
    for dir in [GamepadButton::DPadDown, GamepadButton::DPadDown, GamepadButton::DPadLeft, GamepadButton::DPadUp, GamepadButton::DPadUp] {
        press(&mut app, pad, dir);
        let f = focused(&app).unwrap();
        assert!(f == resume || f == exit, "the base buttons are unreachable while an overlay is open");
    }

    app.world_mut().resource_mut::<ActionQueue>().push(Action::UnloadOverlay);
    app.update();
    app.update();
    assert_eq!(focused(&app), Some(options), "closing the overlay restores the previously focused base button");
}

#[test]
fn closing_an_overlay_falls_back_when_the_remembered_base_button_is_gone() {
    let (mut app, pad) = menu_app();
    press(&mut app, pad, GamepadButton::DPadDown);
    press(&mut app, pad, GamepadButton::DPadDown); // options
    let options = entity_of(&mut app, "options_button");
    load_overlay(&mut app, "", OVERLAY);
    layout(&mut app, &OVERLAY_LAYOUT);
    app.update();
    app.world_mut().despawn(options);
    app.world_mut().resource_mut::<ActionQueue>().push(Action::UnloadOverlay);
    app.update();
    app.update();
    assert_eq!(focused(&app), Some(entity_of(&mut app, "play_button")), "the top-left-most button when the remembered one is gone");
}

// ── visibility ────────────────────────────────────────────────────────────────────────────────

#[test]
fn a_button_hidden_by_set_ui_visible_is_skipped() {
    let (mut app, pad) = menu_app();
    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetUiVisible { id: "options_button".to_string(), visible: false });
    app.update();
    press(&mut app, pad, GamepadButton::DPadDown); // show
    press(&mut app, pad, GamepadButton::DPadDown);
    assert_eq!(focused(&app), Some(entity_of(&mut app, "quit_button")), "the hidden middle button is skipped");
}

// ── the menu context gate ─────────────────────────────────────────────────────────────────────

#[test]
fn navigation_is_ignored_while_a_player_is_in_play_and_active_under_the_menu_hold() {
    let (mut app, pad) = menu_app();
    let player = app.world_mut().spawn((Transform::default(), controller())).id();
    press(&mut app, pad, GamepadButton::DPadDown);
    press(&mut app, pad, GamepadButton::South);
    assert!(!visible(&app), "gameplay keeps the d-pad and South: no ring, nothing consumed");
    assert!(pressed_triggers(&app).is_empty());

    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(visible(&app), "under the Menu hold (the pause overlay) navigation is active");
    app.world_mut().resource_mut::<SimClock>().release(PauseHold::Menu);
    app.world_mut().despawn(player);
    app.world_mut().resource_mut::<MenuFocus>().shared_mut().visible = false;
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(visible(&app), "a player-less scene (start menu, flycam-only) is a menu context");
}

#[test]
fn a_focus_loss_hold_is_not_a_menu_context() {
    let (mut app, pad) = menu_app();
    app.world_mut().spawn((Transform::default(), controller()));
    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::FocusLoss);
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(!visible(&app));
}

// ── join consumption (the room8 shape) ────────────────────────────────────────────────────────

const JOIN_BINDINGS: &str = r#"scene_unclaimed_gamepad_bindings: { "South": "join" },"#;

fn join_app() -> (App, Entity) {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.update();
    load_base(&mut app, JOIN_BINDINGS, MENU);
    let pad = connect_test_gamepad(&mut app);
    layout(&mut app, &MENU_LAYOUT);
    app.update();
    app.update();
    (app, pad)
}

#[test]
fn south_in_a_menu_context_activates_the_button_and_does_not_join() {
    let (mut app, pad) = join_app();
    press(&mut app, pad, GamepadButton::South); // only shows the ring: still consumed
    assert!(pressed_triggers(&app).is_empty(), "no join from the ring-only press: {:?}", pressed_triggers(&app));
    press(&mut app, pad, GamepadButton::South); // activates the focused button
    assert_eq!(pressed_triggers(&app), vec!["play".to_string()], "the button's trigger, and no `join`");
}

#[test]
fn south_outside_a_menu_context_still_joins() {
    let (mut app, pad) = join_app();
    app.world_mut().spawn((Transform::default(), controller()));
    press(&mut app, pad, GamepadButton::South);
    assert_eq!(pressed_triggers(&app), vec!["join".to_string()], "with a live player the menu consumes nothing and the join trigger works as today");
}

#[test]
fn a_scene_without_buttons_consumes_nothing_so_a_join_press_still_joins() {
    let mut app = setup_test_app();
    app.update();
    load_base(&mut app, JOIN_BINDINGS, "");
    let pad = connect_test_gamepad(&mut app);
    app.update();
    press(&mut app, pad, GamepadButton::South);
    assert_eq!(pressed_triggers(&app), vec!["join".to_string()]);
}

// ── default_focus ─────────────────────────────────────────────────────────────────────────────

#[test]
fn default_focus_names_the_button_that_starts_focused() {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.update();
    load_base(&mut app, r#"default_focus: "quit_button","#, MENU);
    layout(&mut app, &MENU_LAYOUT);
    app.update();
    app.update();
    assert_eq!(focused(&app), Some(entity_of(&mut app, "quit_button")), "default_focus beats the top-left-most button");
}

#[test]
fn an_unknown_default_focus_falls_back_to_the_top_left_button() {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.update();
    load_base(&mut app, r#"default_focus: "no_such_button","#, MENU);
    layout(&mut app, &MENU_LAYOUT);
    app.update();
    app.update();
    assert_eq!(focused(&app), Some(entity_of(&mut app, "play_button")));
    let mut q = app.world_mut().query::<&ironhold_core::runtime::menu_focus::MenuDefaultFocus>();
    assert_eq!(q.iter(app.world()).count(), 0, "an unknown id is dropped at load (with one warn!), not kept");
}

#[test]
fn an_overlay_uses_its_own_default_focus() {
    let (mut app, _pad) = menu_app();
    load_overlay(&mut app, r#"default_focus: "exit_button","#, OVERLAY);
    layout(&mut app, &OVERLAY_LAYOUT);
    app.update();
    assert_eq!(focused(&app), Some(entity_of(&mut app, "exit_button")));
}

// ── step-4 review: overlay without buttons, context exit, flycam, menu_navigation, claimed bindings ─────────

#[test]
fn an_open_overlay_without_buttons_blocks_navigation_and_consumes_nothing() {
    let (mut app, pad) = join_app();
    load_overlay(&mut app, "", ""); // a button-less overlay (only its backdrop and no UI root)
    app.update();
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(!visible(&app), "nothing is navigable under a button-less overlay");
    assert!(pressed_triggers(&app).is_empty());
    press(&mut app, pad, GamepadButton::South);
    assert_eq!(pressed_triggers(&app), vec!["join".to_string()], "the press was not consumed, so the scene's join binding still fires");
    assert!(!visible(&app));
}

fn player_with_hud_app() -> (App, Entity, Entity) {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.update();
    load_base(&mut app, "", r#"Button((id: "hud_button", text: "HUD", action: "ui.hud", position: (16.0, 16.0), size: (200.0, 40.0))),"#);
    let pad = connect_test_gamepad(&mut app);
    let player = app.world_mut().spawn((Transform::default(), controller())).id();
    layout(&mut app, &[("hud_button", 116.0, 36.0)]);
    app.update();
    (app, pad, player)
}

#[test]
fn the_ring_and_focus_are_gone_after_the_menu_context_ends() {
    let (mut app, pad, _player) = player_with_hud_app();
    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
    load_overlay(&mut app, "", OVERLAY);
    layout(&mut app, &OVERLAY_LAYOUT);
    app.update();
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(visible(&app), "the pause overlay is a menu context");
    app.update();
    let resume = entity_of(&mut app, "resume_button");
    assert!(app.world().get::<Outline>(resume).is_some());
    // The pause closes: the hold is released and the overlay unloaded.
    app.world_mut().resource_mut::<SimClock>().release(PauseHold::Menu);
    app.world_mut().resource_mut::<ActionQueue>().push(Action::UnloadOverlay);
    app.update();
    app.update();
    app.update();
    assert_eq!(focused(&app), None, "no focus outside a menu context");
    assert!(!visible(&app));
    assert!(app.world().resource::<MenuFocus>().shared().remembered_base.is_none());
    let hud = entity_of(&mut app, "hud_button");
    assert!(app.world().get::<Outline>(hud).is_none(), "no ring left on the HUD button");
    let mut q = app.world_mut().query_filtered::<&Outline, With<MenuFocusable>>();
    assert_eq!(q.iter(app.world()).count(), 0);
}

#[derive(Resource, Default)]
struct FocusChanges(u32);

fn count_focus_changes(focus: Res<MenuFocus>, mut n: ResMut<FocusChanges>) {
    if focus.is_changed() {
        n.0 += 1;
    }
}

#[test]
fn idle_gameplay_does_not_mark_menu_focus_changed() {
    let (mut app, _pad, _player) = player_with_hud_app();
    app.init_resource::<FocusChanges>();
    app.add_systems(Last, count_focus_changes);
    for _ in 0..3 {
        app.update();
    }
    let before = app.world().resource::<FocusChanges>().0;
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(app.world().resource::<FocusChanges>().0, before, "a frame of gameplay with a player in play must not touch MenuFocus");
}

#[test]
fn a_claimed_pad_binding_skips_a_press_the_menu_consumed_but_start_still_fires() {
    let (mut app, pad, _player) = player_with_hud_app();
    // The player owns the pad; a pause overlay is open (Menu hold) with buttons; the project binds South and Start for claimed pads.
    app.world_mut().insert_resource(ProjectClaimedGamepadBindings(
        [("South".to_string(), "claimed_south".to_string()), ("Start".to_string(), "claimed_start".to_string())].into_iter().collect(),
    ));
    let mut q = app.world_mut().query_filtered::<Entity, With<CharacterController>>();
    let player = q.single(app.world()).unwrap();
    app.world_mut().entity_mut(player).insert(BoundGamepad(Some(pad)));
    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
    load_overlay(&mut app, "", OVERLAY);
    layout(&mut app, &OVERLAY_LAYOUT);
    app.update();
    press(&mut app, pad, GamepadButton::South); // shows the ring: consumed
    assert!(!pressed_triggers(&app).contains(&"claimed_south".to_string()), "{:?}", pressed_triggers(&app));
    press(&mut app, pad, GamepadButton::South); // activates the overlay's focused button: consumed
    assert_eq!(pressed_triggers(&app), vec!["resume".to_string()]);
    app.world_mut().resource_mut::<Messages<UiEvent>>().clear();
    press(&mut app, pad, GamepadButton::Start);
    assert_eq!(pressed_triggers(&app), vec!["claimed_start".to_string()], "Start is not a menu key, so its claimed binding fires");
}

#[test]
fn a_flycam_scene_is_not_a_menu_context_under_auto_and_enter_works_under_on() {
    let flycam_scene = |extra: &str| {
        let mut app = setup_test_app();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
        app.update();
        load_base(&mut app, extra, r#"Button((id: "quit_button", text: "Quit", action: "ui.quit", position: (16.0, 16.0), size: (200.0, 40.0))),"#);
        app.world_mut().spawn((Transform::default(), FlycamCameraMode));
        layout(&mut app, &[("quit_button", 116.0, 36.0)]);
        app.update();
        app
    };
    let key = |app: &mut App, k: KeyCode| {
        app.world_mut().resource_mut::<Messages<UiEvent>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(k);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(k);
    };
    let mut auto = flycam_scene("");
    key(&mut auto, KeyCode::Space);
    key(&mut auto, KeyCode::Space);
    assert!(pressed_triggers(&auto).is_empty(), "Space is the flycam's up key and never presses a button");
    key(&mut auto, KeyCode::Enter);
    assert!(pressed_triggers(&auto).is_empty() && !visible(&auto), "a flying flycam is gameplay: Auto does nothing");

    let mut on = flycam_scene("menu_navigation: On,");
    key(&mut on, KeyCode::Space);
    key(&mut on, KeyCode::Space);
    assert!(pressed_triggers(&on).is_empty() && !visible(&on), "Space never navigates, even with On");
    key(&mut on, KeyCode::Enter);
    assert!(visible(&on) && pressed_triggers(&on).is_empty(), "the first Enter only shows the ring");
    key(&mut on, KeyCode::Enter);
    assert_eq!(pressed_triggers(&on), vec!["quit".to_string()]);
}

#[test]
fn menu_navigation_off_never_navigates_and_an_overlay_uses_its_own_mode() {
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.update();
    load_base(&mut app, "menu_navigation: Off,", MENU);
    let pad = connect_test_gamepad(&mut app);
    layout(&mut app, &MENU_LAYOUT);
    app.update();
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(!visible(&app), "Off: a player-less scene with buttons is still not navigable");
    // An overlay with its own (default Auto) mode is navigable while it is the active layer.
    load_overlay(&mut app, "", OVERLAY);
    layout(&mut app, &OVERLAY_LAYOUT);
    app.update();
    press(&mut app, pad, GamepadButton::DPadDown);
    assert!(visible(&app), "the overlay's own mode (Auto) applies while it is open");
}

#[test]
fn an_overlay_default_focus_id_is_looked_up_among_the_overlay_buttons_only() {
    let (mut app, _pad) = menu_app();
    // The overlay has a button whose id equals a base button's id.
    load_overlay(
        &mut app,
        r#"default_focus: "quit_button","#,
        r#"Button((id: "resume_button", text: "Resume", action: "ui.resume", position: (300.0, 16.0), size: (200.0, 40.0))),
           Button((id: "quit_button", text: "Quit", action: "ui.quit_overlay", position: (300.0, 66.0), size: (200.0, 40.0))),"#,
    );
    let mut q = app.world_mut().query::<(Entity, &UiNodeId, &MenuFocusable)>();
    let overlay_quit: Entity = q.iter(app.world()).find(|(_, n, m)| n.0 == "quit_button" && m.layer == MenuLayer::Overlay).map(|(e, _, _)| e).unwrap();
    let ids: Vec<(Entity, String)> = q.iter(app.world()).map(|(e, n, _)| (e, n.0.clone())).collect();
    for (e, id) in ids {
        let (x, y) = match id.as_str() {
            "resume_button" => (400.0, 36.0),
            "quit_button" if e == overlay_quit => (400.0, 86.0),
            _ => continue,
        };
        app.world_mut().entity_mut(e).insert((ComputedNode { size: Vec2::new(200.0, 40.0), inverse_scale_factor: 1.0, ..default() }, UiGlobalTransform::from_xy(x, y), InheritedVisibility::VISIBLE));
    }
    app.update();
    app.update();
    assert_eq!(focused(&app), Some(overlay_quit), "the overlay's own button, not the base button with the same id");
}

// ── the unknown default_focus warns exactly once ─────────────────────────────────────────────────

static LOG_SINK: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

struct SinkWriter;
impl std::io::Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        LOG_SINK.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn an_unknown_default_focus_warns_exactly_once() {
    use bevy::log::tracing_subscriber;
    // One global capture for this test binary (the harness has no LogPlugin); counted by a marker id unique to this test.
    let sub = tracing_subscriber::fmt().with_writer(|| SinkWriter).with_ansi(false).with_max_level(bevy::log::tracing::Level::WARN).finish();
    let _ = bevy::log::tracing::subscriber::set_global_default(sub);
    let mut app = setup_test_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.update();
    load_base(&mut app, r#"default_focus: "warn_once_marker_xyz","#, MENU);
    for _ in 0..5 {
        app.update();
    }
    let log = String::from_utf8_lossy(&LOG_SINK.lock().unwrap()).to_string();
    let n = log.matches("warn_once_marker_xyz").count();
    assert_eq!(n, 1, "one warning at load, not one per frame; log was:\n{log}");
}
