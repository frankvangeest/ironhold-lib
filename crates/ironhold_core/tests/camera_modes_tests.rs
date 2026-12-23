// Integration tests for camera_modes v2 (planning/features/camera_modes.md):
// Action::SetCameraMode, the camera_modes: registry, CameraBlendState transitions, and their
// interaction with dynamic split-screen and hot-join. v1 (mode unification) is covered by
// local_coop_tests.rs; this file is scoped to what v2 added on top.

use ironhold_core::schema::SeatRef;
use bevy::prelude::*;
use bevy::ecs::system::RunSystemOnce;

use ironhold_core::runtime::{ActionQueue, LoadedAssetCatalog, LoadedPrefabCatalog, SceneHandleV2, SuppressPlayerCameras, ActiveSplitScreen, WorldLabelRank, SpawnRegistry};
use ironhold_core::capabilities::player::CharacterController;
use ironhold_core::schema::catalog::StatLabelDef;
use ironhold_core::schema::{AppState, ProjectConfig, ProjectConfigHandle, GameSceneV2, Action};
use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, PrefabKind, ModelCatalogEntry, PrefabComponents, ChildPrimitiveDef, PrimitiveShapeKind, PrimitiveParams};
use ironhold_core::schema::player::{CameraConfig, SplitOrientation, DynamicSplitDef, InputMap, ScreenLayoutDef};
use ironhold_core::schema::camera::{CameraModeDef, EaseKind};
use ironhold_core::capabilities::camera::{
    ActiveCameraMode, CameraTargets, AuthoredCameraMode, CameraModeOverride, CameraBlendState,
    CameraShakeState, OrbitCameraMode, FixedCameraMode, FlycamCameraMode, PartyCameraMode,
    SplitViewportSlot, camera_blend_system, dynamic_split_screen_system,
};

mod support;
use support::setup_test_app;

fn test_input_map() -> InputMap {
    InputMap {
        forward: Some("KeyW".to_string()), backward: Some("KeyS".to_string()),
        turn_left: Some("KeyA".to_string()), turn_right: Some("KeyD".to_string()),
        strafe_left: None, strafe_right: None,
        jump: Some("Space".to_string()), run: Some("ShiftLeft".to_string()),
        interact: Some("KeyF".to_string()), 
        target_next: Some("Tab".to_string()),
        gamepad_index: None, camera_left: None, camera_right: None, camera_up: None, camera_down: None,
        gamepad_jump: Some("South".to_string()), gamepad_run: Some("East".to_string()),
        gamepad_interact: Some("West".to_string()), gamepad_target_next: Some("North".to_string()),
        gamepad_deadzone: 0.15, ..InputMap::default()
    }
}

fn base_camera_config() -> CameraConfig {
    CameraConfig {
        offset: (0.0, 5.0, 10.0),
        look_at_offset: (0.0, 2.0, 0.0),
        zoom_speed: 10.0,
        orbit_speed: 0.5,
        min_radius: 4.0,
        max_radius: 20.0,
        min_pitch: 0.1,
        max_pitch: 0.9,
        orbit_button: "Either".to_string(),
        character_rotate_button: None,
        initial_pitch: 0.5,
        initial_yaw: 0.0,
        look_speed: 2.0,
        fov: 60.0,
        transition: None,
        recenter: Default::default(),
    }
}

// ── Scene-load helpers ──────────────────────────────────────────────────────────

/// Registers one Orbit-mode player prefab (`camera_mode:`, not the legacy `camera:` field, per
/// v2's own demo convention) plus a `camera_modes:` registry entry loaded via `camera_modes_ron`
/// (raw RON for the `{ "key": ... }` map body, or empty string for none).
fn one_player_catalogs(app: &mut App) {
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("char_a".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-male-01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("test_player_1".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_a".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    camera_mode: Some(CameraModeDef::Orbit(base_camera_config())),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));
}

fn load_one_player_scene(app: &mut App, camera_modes_ron: &str) {
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let ron_str = format!(
        r#"#![enable(implicit_some)]
        (
            schema_version: 2,
            entities: [
                (id: "p1", prefab: "test_player_1", transform: (translation: (0.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
            ],
            ui: [],
            camera_modes: {{ {camera_modes_ron} }},
        )"#
    );
    let scene: GameSceneV2 = ron::de::from_str(&ron_str).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update(); // state transitions to LoadingScene
    app.update(); // spawn_scene_v2 fires
    app.update(); // commands flushed
}

/// The `screen_layout:` of the scenes the helpers below build: the catalog helpers store the layout the test wants, and
/// `add_scene` writes it into the scene (the layout is a scene field, never a prefab field).
/// NOTE: the stored layout persists for the whole test: a second scene added later without its own `screen_layout`
/// (a reload) inherits it, unlike a real scene file.
#[derive(Resource, Default)]
struct TestScreenLayout(Option<ScreenLayoutDef>);

fn set_test_screen_layout(app: &mut App, layout: ScreenLayoutDef) {
    app.world_mut().insert_resource(TestScreenLayout(Some(layout)));
}

fn add_scene(world: &mut World, mut scene: GameSceneV2) -> Handle<GameSceneV2> {
    if scene.screen_layout.is_none() {
        scene.screen_layout = world.get_resource::<TestScreenLayout>().and_then(|l| l.0.clone());
    }
    world.resource_mut::<Assets<GameSceneV2>>().add(scene)
}

fn two_player_split_catalogs(app: &mut App) {
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("char_a".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-male-01.glb#Scene0".to_string() }),
            ("char_b".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-female-01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    set_test_screen_layout(app, ScreenLayoutDef::Split { orientation: SplitOrientation::Vertical, dynamic: None, own_viewport_only: false });
    let p1_camera = base_camera_config();
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("test_player_1".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_a".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    camera: Some(p1_camera),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ("test_player_2".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_b".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));
}

fn load_two_player_split_scene(app: &mut App, camera_modes_ron: &str) {
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let ron_str = format!(
        r#"#![enable(implicit_some)]
        (
            schema_version: 2,
            entities: [
                (id: "p1", prefab: "test_player_1", transform: (translation: (-4.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
                (id: "p2", prefab: "test_player_2", transform: (translation: (4.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
            ],
            ui: [],
            camera_modes: {{ {camera_modes_ron} }},
        )"#
    );
    let scene: GameSceneV2 = ron::de::from_str(&ron_str).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();
}

/// A `split.dynamic` scene: player 0 owns both their own `SplitViewportSlot` camera
/// (`CameraTargets = [p0]`) AND is a member of the shared merged party camera's
/// `CameraTargets = [p0, p1]` — the exact shape that made `owner_player` targeting
/// unconditionally reject every player in this scene type before the fix (debug-detective
/// finding #3).
fn two_player_dynamic_split_catalogs(app: &mut App) {
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("char_a".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-male-01.glb#Scene0".to_string() }),
            ("char_b".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-female-01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    set_test_screen_layout(app, ScreenLayoutDef::Split {
        orientation: SplitOrientation::Vertical,
        dynamic: Some(DynamicSplitDef {
            split_distance: 20.0,
            merge_distance: 15.0,
            merged_zoom_margin: 4.0,
            merged_allow_manual_zoom: false,
        }),
        own_viewport_only: false,
    });
    let p1_camera = base_camera_config();
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("test_player_1".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_a".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    camera: Some(p1_camera),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ("test_player_2".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_b".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));
}

fn load_party_scene(app: &mut App) {
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("char_a".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-male-01.glb#Scene0".to_string() }),
            ("char_b".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-female-01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    set_test_screen_layout(app, ScreenLayoutDef::Shared { zoom_margin: 4.0, allow_manual_zoom: false });
    let p1_camera = base_camera_config();
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("test_player_1".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_a".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    camera: Some(p1_camera),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ("test_player_2".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_b".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let scene: GameSceneV2 = ron::de::from_str(r#"(
        schema_version: 2,
        entities: [
            (id: "p1", prefab: "test_player_1", transform: (translation: (-4.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
            (id: "p2", prefab: "test_player_2", transform: (translation: (4.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
    )"#).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();
}

/// A scene with a single `tags: ["flycam"]` entity and no player at all — the one camera spawn
/// site that was missing `AuthoredCameraMode` (found independently by 3 reviewers), which made
/// `SetCameraMode` a completely silent no-op in every flycam-only scene (`terrain_demo`,
/// `custom_materials`).
fn load_flycam_only_scene(app: &mut App) {
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog::default()));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("test_flycam".to_string(), PrefabDef {
                kind: PrefabKind::Primitive,
                model: String::new(),
                components: PrefabComponents {
                    tags: vec!["flycam".to_string()],
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let scene: GameSceneV2 = ron::de::from_str(r#"(
        schema_version: 2,
        entities: [
            (id: "cam", prefab: "test_flycam", transform: (translation: (0.0, 2.0, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
    )"#).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();
}

// ── CameraBlendState (unit-level) ───────────────────────────────────────────────

#[test]
fn test_camera_blend_system_interpolates_toward_live_target_and_expires() {
    let mut app = setup_test_app();
    app.update();

    // The "live target" a per-mode system would have already written this frame — the blend
    // system interpolates the RENDERED transform from `from_translation` toward whatever
    // `Transform` currently holds, not toward a value it computes itself (Design A — see
    // camera_blend_system's own doc comment).
    let camera = app.world_mut().spawn((
        Transform::from_xyz(10.0, 0.0, 0.0),
        CameraBlendState {
            remaining: 1.0,
            duration: 1.0,
            ease: EaseKind::Linear,
            from_translation: Vec3::ZERO,
            from_rotation: Quat::IDENTITY,
            from_fov: 45.0,
            to_fov: 45.0,
        },
    )).id();

    app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(0.5));
    app.world_mut().run_system_once(camera_blend_system).unwrap();

    let transform = app.world().get::<Transform>(camera).unwrap();
    // Halfway through a 1.0s linear blend from (0,0,0) toward (10,0,0) should land ~5.0.
    assert!(
        (transform.translation.x - 5.0).abs() < 0.5,
        "expected translation.x near 5.0 at the blend's midpoint, got {}", transform.translation.x
    );
    assert!(
        app.world().get::<CameraBlendState>(camera).is_some(),
        "blend should still be in progress"
    );

    app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(1.0));
    app.world_mut().run_system_once(camera_blend_system).unwrap();

    assert!(
        app.world().get::<CameraBlendState>(camera).is_none(),
        "CameraBlendState must be removed once remaining reaches zero"
    );
}

#[test]
fn test_camera_blend_system_interpolates_fov() {
    let mut app = setup_test_app();
    app.update();

    let camera = app.world_mut().spawn((
        Transform::IDENTITY,
        Projection::Perspective(PerspectiveProjection { fov: 90.0_f32.to_radians(), ..default() }),
        CameraBlendState {
            remaining: 1.0,
            duration: 1.0,
            ease: EaseKind::Linear,
            from_translation: Vec3::ZERO,
            from_rotation: Quat::IDENTITY,
            from_fov: 40.0,
            to_fov: 90.0,
        },
    )).id();

    app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(0.5));
    app.world_mut().run_system_once(camera_blend_system).unwrap();

    let Projection::Perspective(persp) = app.world().get::<Projection>(camera).unwrap() else {
        panic!("expected Projection::Perspective");
    };
    let fov_deg = persp.fov.to_degrees();
    assert!(
        (fov_deg - 65.0).abs() < 5.0,
        "expected FOV near the 40..90 midpoint (~65 deg) at t~0.5, got {fov_deg}"
    );
}

// ── dynamic_split_screen_system suspend/resume (unit-level) ─────────────────────

#[test]
fn test_dynamic_split_screen_system_skips_is_active_toggle_on_overridden_camera() {
    let mut app = setup_test_app();
    app.update();
    app.world_mut().insert_resource(ironhold_core::runtime::scene_manager::DynamicSplitConfig(Some(
        ironhold_core::schema::player::DynamicSplitDef {
            split_distance: 6.0,
            merge_distance: 3.0,
            merged_zoom_margin: 4.0,
            merged_allow_manual_zoom: false,
        },
    )));
    app.world_mut().insert_resource(ironhold_core::runtime::scene_manager::ActiveSplitScreen(None));

    let p1 = app.world_mut().spawn((CharacterController_stub(), Transform::from_xyz(-10.0, 0.0, 0.0))).id();
    let p2 = app.world_mut().spawn((CharacterController_stub(), Transform::from_xyz(10.0, 0.0, 0.0))).id();

    // Split camera A is overridden — must NOT be toggled active even though the players are far
    // enough apart to trigger a merged->split transition. Split camera B is untouched and must
    // toggle normally.
    let cam_a = app.world_mut().spawn((
        Camera { is_active: false, ..default() },
        OrbitCameraMode,
        SplitViewportSlot(0),
        CameraTargets(vec![p1]),
        CameraModeOverride,
    )).id();
    let cam_b = app.world_mut().spawn((
        Camera { is_active: false, ..default() },
        OrbitCameraMode,
        SplitViewportSlot(1),
        CameraTargets(vec![p2]),
    )).id();
    let party_cam = app.world_mut().spawn((
        Camera { is_active: true, ..default() },
        PartyCameraMode,
    )).id();

    app.world_mut().run_system_once(dynamic_split_screen_system).unwrap();

    assert!(!app.world().get::<Camera>(cam_a).unwrap().is_active, "overridden split camera must stay inactive, not follow the automatic merge/split toggle");
    assert!(app.world().get::<Camera>(cam_b).unwrap().is_active, "non-overridden split camera must activate on the merged->split transition");
    assert!(!app.world().get::<Camera>(party_cam).unwrap().is_active, "party camera (not overridden) must deactivate on the merged->split transition");
}

// A tiny stand-in so this file doesn't need to build a full CharacterController just to give
// dynamic_split_screen_system's `transforms: Query<&Transform>` something to query against —
// only `Transform` matters to that system, but it's spawned via a real CharacterController-typed
// helper name for readability at the call sites above.
#[allow(non_snake_case)]
fn CharacterController_stub() -> ironhold_core::capabilities::player::CharacterController {
    ironhold_core::capabilities::player::CharacterController {
        walk_speed: 5.0, run_speed: 8.0, rot_speed: 2.0,
        inputs: test_input_map(),
        is_running: false, jump_velocity: 5.94, double_jump_enabled: false,
        double_jump_velocity: 5.94, jumps_used: 0, max_jumps: 1,
        collider_radius: 0.4, ground_cast_length: 0.3, max_walkable_slope_deg: 45.0, coyote_time_secs: 0.1, coyote_ticks_remaining: 0, idle_drag: 0.8, jump_air_grace: 0, jump_liftoff_y: None,
    }
}

// ── Action::SetCameraMode — single player, registry + "default" round-trip ─────

#[test]
fn test_set_camera_mode_switches_to_registry_preset_and_swaps_marker() {
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 0.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    // Sanity: spawned with the authored Orbit mode.
    let mut orbit_q = app.world_mut().query_filtered::<Entity, With<OrbitCameraMode>>();
    assert_eq!(orbit_q.iter(app.world()).count(), 1, "player must spawn with an Orbit camera");

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: None });
    app.update();

    let mut fixed_q = app.world_mut().query_filtered::<Entity, With<FixedCameraMode>>();
    let cameras: Vec<Entity> = fixed_q.iter(app.world()).collect();
    assert_eq!(cameras.len(), 1, "camera must now carry the Fixed marker, and only one camera should exist");
    let camera = cameras[0];
    assert!(app.world().get::<OrbitCameraMode>(camera).is_none(), "OrbitCameraMode must be removed on switch");
    assert!(matches!(app.world().get::<ActiveCameraMode>(camera).unwrap(), ActiveCameraMode::Fixed(_)));
    assert!(app.world().get::<CameraModeOverride>(camera).is_some(), "a registry-preset switch must mark the camera overridden");
}

#[test]
fn test_set_camera_mode_default_restores_authored_mode_and_clears_override() {
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 0.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: None });
    app.update();
    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "default".to_string(), seat: None });
    app.update();

    let mut q = app.world_mut().query::<(Entity, &ActiveCameraMode)>();
    let (camera, mode) = q.iter(app.world()).next().expect("exactly one camera");
    assert!(matches!(mode, ActiveCameraMode::Orbit(_)), "\"default\" must restore the scene-authored Orbit mode");
    assert!(app.world().get::<OrbitCameraMode>(camera).is_some(), "OrbitCameraMode marker must be restored");
    assert!(app.world().get::<FixedCameraMode>(camera).is_none(), "FixedCameraMode marker must be removed");
    assert!(app.world().get::<CameraModeOverride>(camera).is_none(), "\"default\" must clear the override marker");
}

#[test]
fn test_set_camera_mode_unknown_key_is_noop() {
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, "");

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "nonexistent".to_string(), seat: None });
    app.update(); // must not panic

    let mut q = app.world_mut().query::<&ActiveCameraMode>();
    let mode = q.iter(app.world()).next().expect("exactly one camera");
    assert!(matches!(mode, ActiveCameraMode::Orbit(_)), "an unresolvable mode key must leave the camera untouched");
}

#[test]
fn test_set_camera_mode_rejects_party_in_registry_leaving_camera_unchanged() {
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, r#""shared": Party((zoom_margin: 4.0, min_radius: 4.0, max_radius: 20.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "shared".to_string(), seat: None });
    app.update(); // must not panic

    let mut q = app.world_mut().query::<(Entity, &ActiveCameraMode)>();
    let (camera, mode) = q.iter(app.world()).next().expect("exactly one camera");
    assert!(matches!(mode, ActiveCameraMode::Orbit(_)), "Party(...) in the registry must be rejected, leaving the camera on its prior mode");
    assert!(app.world().get::<CameraModeOverride>(camera).is_none(), "a rejected switch must not mark the camera overridden");
}

#[test]
fn test_set_camera_mode_with_transition_inserts_camera_blend_state() {
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 0.0), look_at: (0.0, 0.0, 0.0), fov: 50.0, transition: (duration_secs: 0.4, ease: EaseInOut)))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: None });
    app.update();

    let mut q = app.world_mut().query_filtered::<Entity, With<FixedCameraMode>>();
    let camera = q.iter(app.world()).next().expect("camera must exist");
    let blend = app.world().get::<CameraBlendState>(camera);
    assert!(blend.is_some(), "an authored transition: must insert CameraBlendState");
    assert_eq!(blend.unwrap().duration, 0.4);
}

#[test]
fn test_set_camera_mode_instant_cut_has_no_camera_blend_state() {
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 0.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: None });
    app.update();

    let mut q = app.world_mut().query_filtered::<Entity, With<FixedCameraMode>>();
    let camera = q.iter(app.world()).next().expect("camera must exist");
    assert!(app.world().get::<CameraBlendState>(camera).is_none(), "absent transition: must be an instant cut, no CameraBlendState");
}

// ── Action::SetCameraMode — owner_player targeting (split-screen) ──────────────

#[test]
fn test_set_camera_mode_seat_targets_only_that_players_camera() {
    let mut app = setup_test_app();
    app.update();
    two_player_split_catalogs(&mut app);
    load_two_player_split_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 0.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: Some(SeatRef::from_index(0).unwrap()) });
    app.update();

    let mut fixed_q = app.world_mut().query_filtered::<Entity, With<FixedCameraMode>>();
    assert_eq!(fixed_q.iter(app.world()).count(), 1, "exactly one camera (player 0's) must switch to Fixed");
    let mut orbit_q = app.world_mut().query_filtered::<Entity, With<OrbitCameraMode>>();
    assert_eq!(orbit_q.iter(app.world()).count(), 1, "player 1's own camera must remain Orbit, untouched");
}

#[test]
fn test_set_camera_mode_seat_nobody_has_joined_is_noop() {
    let mut app = setup_test_app();
    app.update();
    two_player_split_catalogs(&mut app);
    load_two_player_split_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 0.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: Some(SeatRef::from_index(3).unwrap()) });
    app.update(); // must not panic

    let mut fixed_q = app.world_mut().query_filtered::<Entity, With<FixedCameraMode>>();
    assert_eq!(fixed_q.iter(app.world()).count(), 0, "a seat nobody has joined must leave every camera untouched");
    let mut orbit_q = app.world_mut().query_filtered::<Entity, With<OrbitCameraMode>>();
    assert_eq!(orbit_q.iter(app.world()).count(), 2, "both cameras must remain Orbit");
}

#[test]
fn test_set_camera_mode_seat_in_party_scene_is_noop() {
    let mut app = setup_test_app();
    app.update();
    load_party_scene(&mut app);

    let mut party_q = app.world_mut().query_filtered::<Entity, With<PartyCameraMode>>();
    assert_eq!(party_q.iter(app.world()).count(), 1, "scene must spawn one shared party camera");

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode {
        mode: "default".to_string(),
        seat: SeatRef::from_index(0),
    });
    app.update(); // must not panic

    let mut party_q2 = app.world_mut().query_filtered::<Entity, With<PartyCameraMode>>();
    assert_eq!(party_q2.iter(app.world()).count(), 1, "the shared party camera must be untouched — owner_player has no single per-player camera to retarget there");
}

// ── Action::CameraShake — owner_player targeting ────────────────────────────────

#[test]
fn test_camera_shake_seat_targets_only_that_players_camera() {
    let mut app = setup_test_app();
    app.update();
    two_player_split_catalogs(&mut app);
    load_two_player_split_scene(&mut app, "");

    let mut cams = app.world_mut().query_filtered::<(Entity, &CameraTargets), With<OrbitCameraMode>>();
    let targets: Vec<(Entity, Entity)> = cams.iter(app.world())
        .map(|(e, t)| (e, t.0[0]))
        .collect();
    assert_eq!(targets.len(), 2);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::CameraShake { duration_secs: 0.4, intensity: 0.2, seat: Some(SeatRef::from_index(0).unwrap()) });
    app.update();

    let mut shaking = app.world_mut().query_filtered::<Entity, With<ironhold_core::capabilities::camera::CameraShakeState>>();
    assert_eq!(shaking.iter(app.world()).count(), 1, "seat p1 must shake exactly one camera, not both");
}

// ── AuthoredCameraMode round-trip sanity ─────────────────────────────────────────

#[test]
fn test_authored_camera_mode_matches_scene_authored_mode_at_spawn() {
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, "");

    let mut q = app.world_mut().query::<(Entity, &AuthoredCameraMode)>();
    let (_camera, authored) = q.iter(app.world()).next().expect("camera must exist");
    assert!(matches!(authored.0, CameraModeDef::Orbit(_)), "AuthoredCameraMode must record the scene-authored Orbit mode this player was actually spawned with");
}

// ── Post-review fixes: regression tests ──────────────────────────────────────────
//
// The 5 tests below each pin one bug found by the camera_modes v2 post-implementation review
// (alignment-reviewer, system-architect, debug-detective, wasm-perf-reviewer all independently
// converged on a subset of these).

#[test]
fn test_set_camera_mode_fixed_actually_relocates_the_camera() {
    // The headline bug: FixedCameraDef.position was only ever applied at spawn time.
    // apply_camera_mode's Fixed arm + fixed_camera_system now write it every frame, which is what
    // both shipped demos (entity_logic_demo's "birdseye", room11's "cinematic_fixed") depend on.
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 5.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: None });
    app.update();
    app.update(); // let fixed_camera_system run at least once past the switch frame

    let mut q = app.world_mut().query_filtered::<&Transform, With<FixedCameraMode>>();
    let transform = q.iter(app.world()).next().expect("camera must exist");
    assert!(
        transform.translation.distance(Vec3::new(20.0, 10.0, 5.0)) < 0.01,
        "camera must actually relocate to the Fixed preset's position, got {:?}", transform.translation
    );
}

#[test]
fn test_set_camera_mode_seat_none_excludes_party_camera_and_stays_restorable() {
    // A Party-authored camera can never round-trip through apply_camera_mode (which rejects Party
    // as a target). Excluding it from owner_slot: None targeting means every OTHER camera can
    // still be switched, and the party camera itself is simply left alone rather than getting
    // permanently stuck off a failed "default" restore.
    let mut app = setup_test_app();
    app.update();
    load_party_scene(&mut app);

    let mut party_q = app.world_mut().query_filtered::<Entity, With<PartyCameraMode>>();
    let party_camera = party_q.iter(app.world()).next().expect("party camera must exist");

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "default".to_string(), seat: None });
    app.update(); // must not panic

    assert!(app.world().get::<PartyCameraMode>(party_camera).is_some(), "the party camera must be excluded from owner_slot: None targeting, not switched then stranded");
    assert!(matches!(app.world().get::<ActiveCameraMode>(party_camera).unwrap(), ActiveCameraMode::Party(_)));
}

#[test]
fn test_set_camera_mode_seat_targets_own_split_camera_in_dynamic_scene() {
    // debug-detective finding: in a split.dynamic scene, player 0 owns BOTH their own
    // single-target split camera and a share of the merged party camera's multi-target
    // CameraTargets. seat "p1" must still find and switch their own split camera
    // rather than unconditionally rejecting the action because ONE owned camera is shared.
    let mut app = setup_test_app();
    app.update();
    two_player_dynamic_split_catalogs(&mut app);
    load_two_player_split_scene(&mut app, r#""cine": Fixed((position: (1.0, 1.0, 1.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: Some(SeatRef::from_index(0).unwrap()) });
    app.update();

    let mut fixed_q = app.world_mut().query_filtered::<Entity, With<FixedCameraMode>>();
    assert_eq!(fixed_q.iter(app.world()).count(), 1, "seat p1 must switch player 0's own split camera in a split.dynamic scene, not no-op");
}

#[test]
fn test_flycam_only_scene_camera_has_authored_camera_mode() {
    // wasm-perf-reviewer/alignment-reviewer/debug-detective all independently found this gap:
    // the standalone flycam-tagged scene-load spawn never got an AuthoredCameraMode, making it
    // invisible to SetCameraMode's targeting query with zero warning.
    let mut app = setup_test_app();
    app.update();
    load_flycam_only_scene(&mut app);

    let mut q = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    let camera = q.iter(app.world()).next().expect("flycam camera must exist");
    assert!(
        app.world().get::<AuthoredCameraMode>(camera).is_some(),
        "the standalone flycam-tagged camera must carry AuthoredCameraMode like every other camera spawn site"
    );

    // And SetCameraMode must actually be able to act on it now.
    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "default".to_string(), seat: None });
    app.update(); // must not panic, and must not silently skip it
    assert!(app.world().get::<FlycamCameraMode>(camera).is_some(), "restoring \"default\" on the only camera in scope must leave it Flycam");
}

#[test]
fn test_set_camera_mode_removes_stale_camera_shake_state() {
    // debug-detective finding: without this, a shake active at the moment of a mode switch is
    // orphaned (its owning system no longer matches the camera) and can replay stale offsets
    // seconds later if a later switch brings the camera back onto Orbit/Party.
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, r#""cine": Fixed((position: (20.0, 10.0, 0.0), look_at: (0.0, 0.0, 0.0), fov: 50.0))"#);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::CameraShake { duration_secs: 1.0, intensity: 0.2, seat: None });
    app.update();
    let mut shaking_before = app.world_mut().query_filtered::<Entity, With<CameraShakeState>>();
    assert_eq!(shaking_before.iter(app.world()).count(), 1, "shake must be applied before the switch");

    app.world_mut().resource_mut::<ActionQueue>().push(Action::SetCameraMode { mode: "cine".to_string(), seat: None });
    app.update();

    let mut shaking_after = app.world_mut().query_filtered::<Entity, With<CameraShakeState>>();
    assert_eq!(shaking_after.iter(app.world()).count(), 0, "CameraShakeState must not survive a mode switch");
}

// ── flycam_scene_conflicts.md: duplicate flycam tags + player/flycam priority ───────────────────
//
// Plan reviewed pre-implementation by system-architect + ux-gamedesigner-reviewer (2026-08-17):
// `is_split_screen` must gate on flycam presence (else split-screen `WorldLabelRank`/stat-widget
// entities duplicate for cameras that never spawn), and the split/party-ignored combo needed its
// own diagnostic distinct from the generic suppression warning. Both covered below.

fn flycam_prefab() -> PrefabDef {
    PrefabDef {
        kind: PrefabKind::Primitive,
        model: String::new(),
        components: PrefabComponents {
            tags: vec!["flycam".to_string()],
            ..Default::default()
        },
        ..Default::default()
    }
}

fn player_and_flycam_catalogs(app: &mut App) {
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("char_a".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-male-01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("test_player_1".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_a".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    camera_mode: Some(CameraModeDef::Orbit(base_camera_config())),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ("test_flycam".to_string(), flycam_prefab()),
        ]),
        ..Default::default()
    }));
}

fn load_player_and_flycam_scene(app: &mut App, terrain: bool) {
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let terrain_block = if terrain {
        r#"Some((
            heightmap: "projects/terrain_demo/terrain/heightmap.png",
            splatmap: "shared/terrain/splatmap.png",
            scale: (0.5, 30.0, 0.5),
            material_paths: ["shared/terrain/grass.png"],
        ))"#
    } else {
        "None"
    };
    let ron_str = format!(r#"(
        schema_version: 2,
        entities: [
            (id: "p1", prefab: "test_player_1", transform: (translation: (0.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
            (id: "cam", prefab: "test_flycam", transform: (translation: (0.0, 2.0, 5.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
        terrain: {terrain_block},
    )"#);
    let scene: GameSceneV2 = ron::de::from_str(&ron_str).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();
}

#[test]
fn test_duplicate_flycam_tags_only_last_one_used() {
    let mut app = setup_test_app();
    app.update();
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog::default()));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([("test_flycam".to_string(), flycam_prefab())]),
        ..Default::default()
    }));
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig { schema_version: 1, initial_scene: "scenes/t.ron".to_string(), ..Default::default() });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str(r#"(
        schema_version: 2,
        entities: [
            (id: "cam_a", prefab: "test_flycam", transform: (translation: (0.0, 2.0, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
            (id: "cam_b", prefab: "test_flycam", transform: (translation: (10.0, 2.0, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
    )"#).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();

    let mut q = app.world_mut().query_filtered::<(Entity, &Transform), With<FlycamCameraMode>>();
    let cams: Vec<_> = q.iter(app.world()).map(|(e, t)| (e, *t)).collect();
    assert_eq!(cams.len(), 1, "only one flycam camera must ever spawn, even with 2 flycam-tagged entities");
    assert!(
        cams[0].1.translation.distance(Vec3::new(10.0, 2.0, 0.0)) < 0.01,
        "the LAST flycam-tagged entity in `entities:` order must win — unchanged behavior, got {:?}", cams[0].1.translation
    );
}

// ── flycam_model_never_renders_warning.md: body-defining fields stay silently unspawned ─────────

fn flycam_with_model_prefab(model_key: &str) -> PrefabDef {
    // `kind: Prop` (not `Primitive`) matches both the reported bug and the CLI fixture —
    // `model:` is the field a Prop/Actor-kind prefab actually uses for its visible body.
    PrefabDef {
        kind: PrefabKind::Prop,
        model: model_key.to_string(),
        components: PrefabComponents {
            tags: vec!["flycam".to_string()],
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn test_flycam_with_model_field_still_spawns_only_camera_no_mesh() {
    // Regression guard: the new scene-load `warn!`/CLI validate diagnostic must not change
    // runtime behavior — a flycam-tagged prefab's `model:` stays silently ignored, not spawned.
    let mut app = setup_test_app();
    app.update();
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("anvil".to_string(), ModelCatalogEntry { path: "shared/models/props/anvil.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([("test_flycam_model".to_string(), flycam_with_model_prefab("anvil"))]),
        ..Default::default()
    }));
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig { schema_version: 1, initial_scene: "scenes/t.ron".to_string(), ..Default::default() });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str(r#"(
        schema_version: 2,
        entities: [
            (id: "cam_a", prefab: "test_flycam_model", transform: (translation: (0.0, 2.0, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
    )"#).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();

    let mut cam_q = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    assert_eq!(cam_q.iter(app.world()).count(), 1, "exactly one flycam camera must spawn despite model: being set");

    assert!(
        !app.world().resource::<SpawnRegistry>().entities.contains_key("cam_a"),
        "a flycam entity must never be registered as an addressable spawned entity — model: must stay unspawned"
    );

    let mut mesh_q = app.world_mut().query::<&Mesh3d>();
    assert_eq!(mesh_q.iter(app.world()).count(), 0, "flycam's model: must never spawn a Mesh3d");
}

#[test]
fn test_flycam_with_children_still_spawns_only_camera_no_mesh() {
    // Regression guard for the `children:` half of `flycam_ignored_fields()` — a composite
    // `kind: Primitive` flycam prefab with children must stay just as camera-only as a `model:`
    // one; the composite path (`spawn_primitive_children`) is a different code path than the GLB
    // `model:` path the test above covers, so this isn't redundant with it.
    let mut app = setup_test_app();
    app.update();
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog::default()));
    let mut flycam_with_children = flycam_prefab();
    flycam_with_children.kind = PrefabKind::Primitive;
    flycam_with_children.children = vec![ChildPrimitiveDef {
        shape: Some(PrimitiveShapeKind::Cuboid),
        primitive: PrimitiveParams::default(),
        offset: (0.0, 0.0, 0.0),
        rotation_euler_deg: (0.0, 0.0, 0.0),
        scale: (1.0, 1.0, 1.0),
        material: None,
        prefab: None,
    }];
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([("test_flycam_children".to_string(), flycam_with_children)]),
        ..Default::default()
    }));
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig { schema_version: 1, initial_scene: "scenes/t.ron".to_string(), ..Default::default() });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str(r#"(
        schema_version: 2,
        entities: [
            (id: "cam_a", prefab: "test_flycam_children", transform: (translation: (0.0, 2.0, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
    )"#).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();

    let mut cam_q = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    assert_eq!(cam_q.iter(app.world()).count(), 1, "exactly one flycam camera must spawn despite children: being set");

    assert!(
        !app.world().resource::<SpawnRegistry>().entities.contains_key("cam_a"),
        "a flycam entity must never be registered as an addressable spawned entity — children: must stay unspawned"
    );

    let mut mesh_q = app.world_mut().query::<&Mesh3d>();
    assert_eq!(mesh_q.iter(app.world()).count(), 0, "flycam's children: must never spawn a Mesh3d");
}

#[test]
fn test_dual_player_flycam_tag_prefab_spawns_no_character_controller() {
    // Regression guard for the dual-tag case: a prefab with both "player" and "flycam" tags
    // must spawn zero player components — the flycam branch takes over entirely.
    let mut app = setup_test_app();
    app.update();
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("char_a".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-male-01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    let confused_prefab = PrefabDef {
        kind: PrefabKind::Actor,
        model: "char_a".to_string(),
        components: PrefabComponents {
            tags: vec!["player".to_string(), "flycam".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([("test_confused".to_string(), confused_prefab)]),
        ..Default::default()
    }));
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig { schema_version: 1, initial_scene: "scenes/t.ron".to_string(), ..Default::default() });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    let scene: GameSceneV2 = ron::de::from_str(r#"(
        schema_version: 2,
        entities: [
            (id: "cam_a", prefab: "test_confused", transform: (translation: (0.0, 2.0, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
    )"#).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();

    let mut cam_q = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    assert_eq!(cam_q.iter(app.world()).count(), 1, "the flycam tag must still spawn exactly one flycam camera");

    let mut player_q = app.world_mut().query_filtered::<Entity, With<CharacterController>>();
    assert_eq!(player_q.iter(app.world()).count(), 0, "a dual-tagged prefab's player components must never spawn");
}

#[test]
fn test_player_and_flycam_scene_flycam_takes_priority_no_player_camera() {
    let mut app = setup_test_app();
    app.update();
    player_and_flycam_catalogs(&mut app);
    load_player_and_flycam_scene(&mut app, false);

    let mut flycam_q = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    assert_eq!(flycam_q.iter(app.world()).count(), 1, "exactly one flycam camera must spawn");

    let mut orbit_q = app.world_mut().query_filtered::<Entity, With<OrbitCameraMode>>();
    assert_eq!(orbit_q.iter(app.world()).count(), 0, "the player must NOT get its own camera when a flycam is also present");

    let mut player_q = app.world_mut().query_filtered::<Entity, With<CharacterController>>();
    assert_eq!(player_q.iter(app.world()).count(), 1, "the player entity must still spawn and act normally");

    assert!(
        app.world().resource::<SuppressPlayerCameras>().0,
        "SuppressPlayerCameras must be set when a flycam is present alongside a player"
    );
}

#[test]
fn test_player_and_flycam_terrain_deferred_scene_flycam_takes_priority() {
    let mut app = setup_test_app();
    app.update();
    player_and_flycam_catalogs(&mut app);
    load_player_and_flycam_scene(&mut app, true);

    // Flycam has no terrain dependency — it must already be active even before terrain (and thus
    // the player) is ready.
    let mut flycam_q = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    assert_eq!(flycam_q.iter(app.world()).count(), 1, "flycam must spawn immediately, without waiting for terrain");

    let mut pending_q = app.world_mut().query::<&ironhold_core::runtime::PendingPlayerConfig>();
    assert_eq!(pending_q.iter(app.world()).count(), 1, "the player must be terrain-deferred, not spawned immediately");

    // Fake terrain becoming ready without running the real (async) terrain generation pipeline —
    // `spawn_player_when_terrain_ready` only checks `Added<TerrainReady>`, not who owns it.
    app.world_mut().spawn(ironhold_core::capabilities::terrain::TerrainReady);
    app.update();

    let mut player_q = app.world_mut().query_filtered::<Entity, With<CharacterController>>();
    assert_eq!(player_q.iter(app.world()).count(), 1, "the player must spawn once terrain is ready");

    let mut orbit_q = app.world_mut().query_filtered::<Entity, With<OrbitCameraMode>>();
    assert_eq!(orbit_q.iter(app.world()).count(), 0, "the terrain-deferred player must also get no camera of its own when a flycam is present");

    let mut flycam_q_after = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    assert_eq!(flycam_q_after.iter(app.world()).count(), 1, "still exactly one flycam camera after the player spawns");
}

#[test]
fn test_flycam_and_split_screen_combo_suppresses_split_resources() {
    // A stray flycam entity in an otherwise-split-screen scene must fully suppress split-screen
    // (not just fall back to a single camera) — `ActiveSplitScreen` must stay at its post-LoadScene
    // default (`None`), never populated, since `spawn_players_and_camera` returns before touching
    // it when suppressed.
    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("char_a".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-male-01.glb#Scene0".to_string() }),
            ("char_b".to_string(), ModelCatalogEntry { path: "shared/models/characters/character-female-01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    set_test_screen_layout(&mut app, ScreenLayoutDef::Split { orientation: SplitOrientation::Vertical, dynamic: None, own_viewport_only: false });
    let p1_camera = base_camera_config();
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("test_player_1".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_a".to_string(),
                // A stat_label exercises `is_split_screen`'s gating directly (system-architect
                // finding from post-implementation review): with the flycam-presence gate
                // missing, this would wrongly spawn MAX_SPLIT_PLAYERS ranked siblings for a
                // split-screen layout that never actually exists.
                stat_label: Some(StatLabelDef {
                    stat_key: "{self}.health".to_string(),
                    offset: (0.0, 2.5, 0.0),
                    screen_offset: (0.0, 0.0),
                    font_size: 16.0,
                    color: (0.2, 0.9, 0.2, 1.0),
                    show_max: true,
                }),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    camera: Some(p1_camera),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ("test_player_2".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "char_b".to_string(),
                components: PrefabComponents {
                    tags: vec!["player".to_string()],
                    ..Default::default()
                },
                ..Default::default()
            }),
            ("test_flycam".to_string(), flycam_prefab()),
        ]),
        ..Default::default()
    }));

    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig { schema_version: 1, initial_scene: "scenes/t.ron".to_string(), ..Default::default() });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let scene: GameSceneV2 = ron::de::from_str(r#"(
        schema_version: 2,
        entities: [
            (id: "p1", prefab: "test_player_1", transform: (translation: (-4.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
            (id: "p2", prefab: "test_player_2", transform: (translation: (4.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
            (id: "cam", prefab: "test_flycam", transform: (translation: (0.0, 2.0, 10.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0))),
        ],
        ui: [],
    )"#).unwrap();
    let scene_handle = add_scene(app.world_mut(), scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<ActiveSplitScreen>().0, None,
        "split-screen must be fully suppressed (not downgraded to one camera) when a flycam is also present"
    );
    let mut split_q = app.world_mut().query_filtered::<Entity, With<SplitViewportSlot>>();
    assert_eq!(split_q.iter(app.world()).count(), 0, "no split-viewport cameras must spawn when a flycam is present");
    let mut flycam_q = app.world_mut().query_filtered::<Entity, With<FlycamCameraMode>>();
    assert_eq!(flycam_q.iter(app.world()).count(), 1, "the flycam must still be the sole active camera");
    let mut player_q = app.world_mut().query_filtered::<Entity, With<CharacterController>>();
    assert_eq!(player_q.iter(app.world()).count(), 2, "both players must still spawn and act normally");
    let mut rank_q = app.world_mut().query_filtered::<Entity, With<WorldLabelRank>>();
    assert_eq!(
        rank_q.iter(app.world()).count(), 0,
        "is_split_screen must be false with a flycam present, so stat_label must spawn exactly \
         1 entity (no WorldLabelRank siblings) even though 2 players are in the scene"
    );
}

#[test]
fn test_suppress_player_cameras_resets_on_load_scene() {
    // debug-detective finding: `SuppressPlayerCameras` must not leak a stale `true` from a
    // previous flycam scene into the next `Action::LoadScene`'s player-only scene, before
    // `scene_loader.rs` gets a chance to re-evaluate it for the new scene's own content.
    let mut app = setup_test_app();
    app.update();
    app.world_mut().insert_resource(SuppressPlayerCameras(true));

    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadScene("scenes/does_not_need_to_exist.ron".to_string()));
    app.update();

    assert!(
        !app.world().resource::<SuppressPlayerCameras>().0,
        "Action::LoadScene must reset SuppressPlayerCameras to false alongside the other camera resources, not carry over the previous scene's value"
    );
}

#[test]
fn test_player_only_scene_still_gets_its_own_camera_regression() {
    // Regression guard for the flycam_scene_conflicts.md restructure: a scene with no flycam
    // entity must be byte-identical to pre-fix behavior — the player still gets its own camera.
    let mut app = setup_test_app();
    app.update();
    one_player_catalogs(&mut app);
    load_one_player_scene(&mut app, "");

    let mut orbit_q = app.world_mut().query_filtered::<Entity, With<OrbitCameraMode>>();
    assert_eq!(orbit_q.iter(app.world()).count(), 1, "a player-only scene must still get its own camera");
    assert!(
        !app.world().resource::<SuppressPlayerCameras>().0,
        "SuppressPlayerCameras must stay false when no flycam entity is present"
    );
}

// ── Third-person camera controls, Phase A: yaw is an offset from the character's facing ─────
// (planning/features/done/third_person_camera_controls.md). The camera system is run directly on a hand-built
// character + Orbit camera, with the mouse state and Time driven by the test.

mod orbit_offset {
    use super::*;
    use bevy::input::mouse::{MouseButton, MouseMotion};
    use ironhold_core::capabilities::animation_resolver::LocomotionState;
    use ironhold_core::capabilities::camera::{camera_orbit_system, OrbitState};
    use ironhold_core::schema::player::{RecenterDef, RecenterWhen};

    const EPS: f32 = 1e-3;

    fn orbit(f: impl FnOnce(&mut OrbitState)) -> OrbitState {
        let mut o = OrbitState {
            radius: 10.0,
            offset: Vec3::new(0.0, 5.0, 10.0),
            zoom_speed: 0.0,
            orbit_speed: 1.0,
            min_radius: 2.0,
            max_radius: 20.0,
            pitch: 0.5,
            yaw_offset: 0.0,
            look_at_offset: Vec3::ZERO,
            min_pitch: 0.1,
            max_pitch: 0.9,
            // The defaults: orbit_button "Either", character_rotate_button "Right".
            orbit_lmb: true,
            orbit_rmb: true,
            character_rotate_lmb: false,
            character_rotate_rmb: true,
            camera_left_key: None,
            camera_right_key: None,
            camera_up_key: None,
            camera_down_key: None,
            camera_reset_key: None,
            camera_reset_button: None,
            initial_pitch: 0.5,
            look_speed: 2.0,
            gamepad_deadzone: 0.15,
            recenter: RecenterDef::default(),
            idle_secs: 0.0,
        };
        f(&mut o);
        o
    }

    struct Rig { app: App, character: Entity, camera: Entity }

    fn rig(state: OrbitState, character_yaw: f32) -> Rig {
        let mut app = setup_test_app();
        app.update();
        let character = app.world_mut().spawn((
            Transform::from_xyz(3.0, 0.0, -2.0).with_rotation(Quat::from_rotation_y(character_yaw)),
            CharacterController_stub(),
            LocomotionState::default(),
        )).id();
        let camera = app.world_mut().spawn((
            Transform::default(),
            ActiveCameraMode::Orbit(state),
            OrbitCameraMode,
            CameraTargets(vec![character]),
        )).id();
        Rig { app, character, camera }
    }

    impl Rig {
        /// One camera frame of `dt` seconds with `motion` pixels of mouse movement.
        fn frame(&mut self, dt: f32, motion: Vec2) {
            self.app.world_mut().resource_mut::<Messages<MouseMotion>>().clear();
            if motion != Vec2::ZERO {
                self.app.world_mut().resource_mut::<Messages<MouseMotion>>().write(MouseMotion { delta: motion });
            }
            self.app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs_f32(dt));
            self.app.world_mut().run_system_once(camera_orbit_system).unwrap();
        }
        fn press(&mut self, b: MouseButton) { self.app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(b); }
        fn release(&mut self, b: MouseButton) { self.app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(b); }
        fn offset(&self) -> f32 {
            match self.app.world().get::<ActiveCameraMode>(self.camera).unwrap() {
                ActiveCameraMode::Orbit(o) => o.yaw_offset,
                _ => panic!("not orbit"),
            }
        }
        fn idle(&self) -> f32 {
            match self.app.world().get::<ActiveCameraMode>(self.camera).unwrap() {
                ActiveCameraMode::Orbit(o) => o.idle_secs,
                _ => panic!("not orbit"),
            }
        }
        fn char_rotation(&self) -> Quat { self.app.world().get::<Transform>(self.character).unwrap().rotation }
        fn turn_character(&mut self, radians: f32) {
            self.app.world_mut().get_mut::<Transform>(self.character).unwrap().rotate_y(radians);
        }
        fn set_moving(&mut self, moving: bool) {
            self.app.world_mut().get_mut::<LocomotionState>(self.character).unwrap().moving = moving;
        }
        /// Horizontal unit vector from the character to the camera.
        fn camera_dir(&self) -> Vec3 {
            let c = self.app.world().get::<Transform>(self.character).unwrap().translation;
            let cam = self.app.world().get::<Transform>(self.camera).unwrap().translation;
            let d = cam - c;
            Vec3::new(d.x, 0.0, d.z).normalize()
        }
        /// 1.0 when the camera is exactly behind the character's facing, -1.0 when in front of it.
        fn behindness(&self) -> f32 {
            let forward = self.char_rotation() * Vec3::NEG_Z;
            -self.camera_dir().dot(Vec3::new(forward.x, 0.0, forward.z).normalize())
        }
    }

    #[test]
    fn camera_starts_and_stays_behind_the_character_after_it_turns() {
        // Turn (keys, stick) rotates the character in the fixed tick; the camera must follow.
        let mut r = rig(orbit(|_| {}), 0.0);
        r.frame(0.016, Vec2::ZERO);
        assert!((r.behindness() - 1.0).abs() < EPS);
        for step in [0.5_f32, 1.4, -3.0, 2.2] {
            r.turn_character(step);
            r.frame(0.016, Vec2::ZERO);
            assert!((r.behindness() - 1.0).abs() < EPS, "after turning by {step} the camera must still be behind");
            assert!(r.offset().abs() < EPS, "turning the character never changes the offset");
        }
    }

    #[test]
    fn right_drag_turns_the_character_and_leaves_the_offset() {
        let mut r = rig(orbit(|_| {}), 0.0);
        r.frame(0.016, Vec2::ZERO);
        let before = r.char_rotation();
        r.press(MouseButton::Right);
        r.frame(0.1, Vec2::new(30.0, 0.0));
        assert!(r.char_rotation().angle_between(before) > 0.1, "Right-drag must rotate the character");
        assert!(r.offset().abs() < EPS, "Right-drag must not change the offset");
        assert!((r.behindness() - 1.0).abs() < EPS, "camera turned with the character");
    }

    #[test]
    fn left_drag_changes_the_offset_only() {
        let mut r = rig(orbit(|_| {}), 0.0);
        r.frame(0.016, Vec2::ZERO);
        let before = r.char_rotation();
        r.press(MouseButton::Left);
        r.frame(0.1, Vec2::new(30.0, 0.0));
        assert!(r.char_rotation().angle_between(before) < EPS, "Left-drag must not turn the character");
        assert!((r.offset() + 3.0).abs() < EPS, "offset -= delta.x * orbit_speed * dt, got {}", r.offset());
        assert!(r.behindness() < 0.99, "the camera has left its spot behind the character");
    }

    #[test]
    fn the_offset_survives_the_character_turning_afterwards() {
        let mut r = rig(orbit(|_| {}), 0.0);
        r.press(MouseButton::Left);
        r.frame(0.1, Vec2::new(10.0, 0.0));
        r.release(MouseButton::Left);
        let off = r.offset();
        let rel_before = r.behindness();
        r.turn_character(1.2);
        r.frame(0.016, Vec2::ZERO);
        assert!((r.offset() - off).abs() < EPS);
        assert!((r.behindness() - rel_before).abs() < EPS, "the camera keeps its angle relative to the facing");
    }

    #[test]
    fn a_drag_on_the_rotate_button_still_pitches() {
        let mut r = rig(orbit(|_| {}), 0.0);
        r.press(MouseButton::Right);
        r.frame(0.1, Vec2::new(0.0, 10.0));
        match r.app.world().get::<ActiveCameraMode>(r.camera).unwrap() {
            ActiveCameraMode::Orbit(o) => assert!(o.pitch < 0.5, "mouse down lowers pitch as before, got {}", o.pitch),
            _ => unreachable!(),
        }
    }

    #[test]
    fn split_camera_with_orbit_disabled_follows_turning() {
        // `orbit_button: "None"`, `character_rotate_button: None`: a split-screen camera with no mouse job.
        let mut r = rig(orbit(|o| { o.orbit_lmb = false; o.orbit_rmb = false; o.character_rotate_rmb = false; }), 0.0);
        r.frame(0.016, Vec2::ZERO);
        r.press(MouseButton::Left);
        r.press(MouseButton::Right);
        r.turn_character(-2.0);
        r.frame(0.1, Vec2::new(40.0, 0.0));
        assert!(r.offset().abs() < EPS, "the mouse must not move a camera with orbit disabled");
        assert!((r.behindness() - 1.0).abs() < EPS, "it follows the character's turning instead of staying put");
    }

    #[test]
    fn initial_yaw_is_relative_to_the_facing() {
        let mut r = rig(orbit(|o| o.yaw_offset = std::f32::consts::PI), 1.0);
        r.frame(0.016, Vec2::ZERO);
        assert!((r.behindness() + 1.0).abs() < EPS, "an initial_yaw of PI puts the camera in front of the character, at any facing");
    }

    #[test]
    fn look_keys_change_the_offset() {
        let mut r = rig(orbit(|o| { o.camera_left_key = Some(KeyCode::KeyZ); }), 0.5);
        r.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyZ);
        r.frame(0.1, Vec2::ZERO);
        assert!((r.offset() - 0.2).abs() < EPS, "look_speed 2.0 * 0.1s, got {}", r.offset());
    }

    fn recentering(when: RecenterWhen) -> OrbitState {
        orbit(move |o| {
            o.yaw_offset = 1.0;
            o.recenter = RecenterDef { when, delay_secs: 1.0, speed_deg: 90.0 };
        })
    }

    #[test]
    fn recenter_waits_for_the_delay_then_swings_back_while_moving() {
        let mut r = rig(recentering(RecenterWhen::Moving), 0.0);
        r.set_moving(true);
        for _ in 0..9 { r.frame(0.1, Vec2::ZERO); }
        assert!((r.offset() - 1.0).abs() < EPS, "no recentering inside the delay, got {}", r.offset());
        for _ in 0..4 { r.frame(0.1, Vec2::ZERO); }
        let expected = 1.0 - 90.0_f32.to_radians() * 0.4; // idle crosses 1.0 on the 10th frame: frames 10..13 recenter
        assert!((r.offset() - expected).abs() < 0.2, "swinging back at speed_deg, got {} want about {expected}", r.offset());
        assert!(r.offset() < 1.0);
        for _ in 0..40 { r.frame(0.1, Vec2::ZERO); }
        assert_eq!(r.offset(), 0.0, "ends exactly behind the character and stays there");
        assert!((r.behindness() - 1.0).abs() < EPS);
    }

    #[test]
    fn recenter_moving_does_not_run_while_standing_still_but_starts_when_movement_starts() {
        let mut r = rig(recentering(RecenterWhen::Moving), 0.0);
        for _ in 0..30 { r.frame(0.1, Vec2::ZERO); }
        assert!((r.offset() - 1.0).abs() < EPS, "standing still: the camera stays where it is");
        r.set_moving(true);
        r.frame(0.1, Vec2::ZERO);
        assert!(r.offset() < 1.0, "movement that starts after the delay recenters at once");
    }

    #[test]
    fn recenter_always_ignores_movement_and_never_never() {
        let mut always = rig(recentering(RecenterWhen::Always), 0.0);
        for _ in 0..13 { always.frame(0.1, Vec2::ZERO); }
        assert!(always.offset() < 1.0, "Always recenters while standing still");
        let mut never = rig(recentering(RecenterWhen::Never), 0.0);
        never.set_moving(true);
        for _ in 0..50 { never.frame(0.1, Vec2::ZERO); }
        assert!((never.offset() - 1.0).abs() < EPS, "Never leaves the camera alone");
    }

    #[test]
    fn a_drag_suppresses_recentering_and_restarts_the_delay() {
        // orbit_speed 0: the drag itself must not move the offset, so the test sees only recentering.
        let mut r = rig(orbit(|o| {
            o.yaw_offset = 1.0;
            o.orbit_speed = 0.0;
            o.recenter = RecenterDef { when: RecenterWhen::Moving, delay_secs: 1.0, speed_deg: 90.0 };
        }), 0.0);
        r.set_moving(true);
        for _ in 0..8 { r.frame(0.1, Vec2::ZERO); }
        r.press(MouseButton::Left);
        r.frame(0.1, Vec2::new(1.0, 0.0)); // a held button with the mouse moving is look input
        let held = r.offset();
        assert_eq!(r.idle(), 0.0);
        for _ in 0..30 { r.frame(0.1, Vec2::new(1.0, 0.0)); }
        assert!((r.offset() - held).abs() < EPS, "while the look button is dragged nothing recenters");
        r.release(MouseButton::Left);
        for _ in 0..9 { r.frame(0.1, Vec2::ZERO); }
        assert!((r.offset() - held).abs() < EPS, "a fresh delay starts at the release");
        for _ in 0..5 { r.frame(0.1, Vec2::ZERO); }
        assert!(r.offset() < held);
    }

    #[test]
    fn any_held_mouse_drag_pauses_recenter_including_steering() {
        // Frozen decision (Frank, option A): right-drag steering (and its pitch) is a look input too.
        let mut r = rig(recentering(RecenterWhen::Moving), 0.0);
        r.set_moving(true);
        r.press(MouseButton::Right);
        for _ in 0..13 { r.frame(0.1, Vec2::new(1.0, 0.0)); }
        assert!((r.offset() - 1.0).abs() < EPS, "steering with the mouse keeps the camera where it is, got {}", r.offset());
        assert_eq!(r.idle(), 0.0);
        // A button held with the mouse still is not a drag: the delay runs and the camera swings back.
        for _ in 0..13 { r.frame(0.1, Vec2::ZERO); }
        assert!(r.offset() < 1.0, "held but not moving does not pause recenter");
    }

    #[test]
    fn pad_stick_x_alone_does_not_reset_the_recenter_timer() {
        // Stick X is `Turn` (the character), never camera look: nothing in this system reads it, so idle keeps counting.
        let mut r = rig(recentering(RecenterWhen::Moving), 0.0);
        r.set_moving(true);
        r.turn_character(0.5); // what a Turn does
        for _ in 0..13 { r.frame(0.1, Vec2::ZERO); }
        assert!(r.offset() < 1.0 && r.idle() > 1.0);
    }

    #[test]
    fn with_both_buttons_held_the_rotate_button_wins_and_the_offset_is_untouched() {
        let mut r = rig(orbit(|_| {}), 0.0);
        r.frame(0.016, Vec2::ZERO);
        let before = r.char_rotation();
        r.press(MouseButton::Left);
        r.press(MouseButton::Right);
        r.frame(0.1, Vec2::new(30.0, 0.0));
        assert!(r.char_rotation().angle_between(before) > 0.1, "the character turns");
        assert!(r.offset().abs() < EPS, "and the camera does not also orbit (it would turn at twice the rate), got {}", r.offset());
        assert!((r.behindness() - 1.0).abs() < EPS);
    }

    #[test]
    fn right_drag_does_not_turn_the_character_while_the_sim_is_held() {
        use ironhold_core::runtime::sim_clock::{PauseHold, SimClock};
        let mut r = rig(orbit(|_| {}), 0.0);
        r.frame(0.016, Vec2::ZERO);
        let before = r.char_rotation();
        r.app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
        r.press(MouseButton::Right);
        r.frame(0.1, Vec2::new(30.0, 0.0));
        assert!(r.char_rotation().angle_between(before) < EPS, "paused: no mouse steering");
        r.app.world_mut().resource_mut::<SimClock>().release(PauseHold::Menu);
        r.frame(0.1, Vec2::new(30.0, 0.0));
        assert!(r.char_rotation().angle_between(before) > 0.1, "resumed: steering works again");
    }

    #[test]
    fn a_tilted_character_root_still_gives_its_heading() {
        use ironhold_core::capabilities::camera::character_yaw;
        let q = Quat::from_rotation_y(1.1) * Quat::from_rotation_x(0.2);
        assert!((character_yaw(q) - 1.1).abs() < 0.05);
    }
}

// ── Phase B: camera reset (key) on an Orbit camera ──────────────────────────────────────────

mod orbit_reset {
    use super::*;
    use bevy::input::mouse::MouseMotion;
    use ironhold_core::capabilities::animation_resolver::LocomotionState;
    use ironhold_core::capabilities::camera::{camera_orbit_system, OrbitState};
    use ironhold_core::runtime::sim_clock::{PauseHold, SimClock};
    use ironhold_core::schema::player::{RecenterDef, RecenterWhen};

    fn orbit(f: impl FnOnce(&mut OrbitState)) -> OrbitState {
        let mut o = OrbitState {
            radius: 7.0, offset: Vec3::new(0.0, 5.0, 10.0), zoom_speed: 0.0, orbit_speed: 1.0, min_radius: 2.0, max_radius: 20.0,
            pitch: 0.85, yaw_offset: 1.2, look_at_offset: Vec3::ZERO, min_pitch: 0.1, max_pitch: 0.9,
            orbit_lmb: true, orbit_rmb: true, character_rotate_lmb: false, character_rotate_rmb: true,
            camera_left_key: None, camera_right_key: None, camera_up_key: None, camera_down_key: None,
            camera_reset_key: Some(KeyCode::KeyV), camera_reset_button: None, initial_pitch: 0.5,
            look_speed: 2.0, gamepad_deadzone: 0.15, recenter: RecenterDef::default(), idle_secs: 3.0,
        };
        f(&mut o);
        o
    }

    fn rig(state: OrbitState) -> (App, Entity) {
        let mut app = setup_test_app();
        app.update();
        let character = app.world_mut().spawn((Transform::default(), CharacterController_stub(), LocomotionState::default())).id();
        let camera = app.world_mut().spawn((Transform::default(), ActiveCameraMode::Orbit(state), OrbitCameraMode, CameraTargets(vec![character]))).id();
        (app, camera)
    }

    fn frame(app: &mut App) {
        app.world_mut().resource_mut::<Messages<MouseMotion>>().clear();
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(16));
        app.world_mut().run_system_once(camera_orbit_system).unwrap();
    }

    fn state(app: &App, camera: Entity) -> (f32, f32, f32, f32) {
        match app.world().get::<ActiveCameraMode>(camera).unwrap() {
            ActiveCameraMode::Orbit(o) => (o.yaw_offset, o.pitch, o.radius, o.idle_secs),
            _ => panic!("not orbit"),
        }
    }

    #[test]
    fn the_reset_key_snaps_offset_and_pitch_keeps_the_radius_and_clears_the_idle_timer() {
        let (mut app, cam) = rig(orbit(|_| {}));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyV);
        frame(&mut app);
        let (off, pitch, radius, idle) = state(&app, cam);
        assert_eq!((off, pitch, radius, idle), (0.0, 0.5, 7.0, 0.0), "offset 0, pitch back to initial_pitch, zoom untouched, idle timer cleared");
    }

    #[test]
    fn no_reset_without_a_bound_key_or_a_press() {
        let (mut app, cam) = rig(orbit(|o| o.camera_reset_key = None));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyV);
        frame(&mut app);
        let (off, pitch, _, _) = state(&app, cam);
        assert_eq!((off, pitch), (1.2, 0.85), "an unbound key resets nothing");
        let (mut app, cam) = rig(orbit(|_| {}));
        frame(&mut app);
        assert_eq!(state(&app, cam).0, 1.2, "no press, no reset");
    }

    #[test]
    fn a_reset_restarts_the_recenter_delay() {
        let (mut app, cam) = rig(orbit(|o| {
            o.recenter = RecenterDef { when: RecenterWhen::Always, delay_secs: 1.0, speed_deg: 90.0 };
            o.yaw_offset = 1.0;
        }));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyV);
        frame(&mut app);
        // The harness has no input plugin to clear the per-frame `just_pressed`, so clear it as a real frame would.
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        // Nudge the offset by hand: the delay must start over after the reset, so nothing recenters for ~1 s.
        if let ActiveCameraMode::Orbit(o) = &mut *app.world_mut().get_mut::<ActiveCameraMode>(cam).unwrap() { o.yaw_offset = 1.0; }
        for _ in 0..30 { frame(&mut app); }
        assert_eq!(state(&app, cam).0, 1.0, "the full delay runs again after a reset");
    }

    #[test]
    fn no_reset_while_the_sim_clock_is_held() {
        let (mut app, cam) = rig(orbit(|_| {}));
        app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyV);
        frame(&mut app);
        let (off, pitch, _, _) = state(&app, cam);
        assert_eq!((off, pitch), (1.2, 0.85), "a reset is a snap, not time-scaled: it needs its own pause gate");
    }
}
