use bevy::prelude::*;
use bevy::ecs::system::RunSystemOnce;
use std::collections::HashMap;
use ironhold_core::{PipelineWarmup, WarmupNoCull};
use bevy::camera::visibility::NoFrustumCulling;
use ironhold_core::runtime::{ActionQueue, SceneEvent, InputAction, InputActionMessage, ModelSpawner, OverlayEntity, PendingSceneLoadMode, PreloadedScenes, SceneHandleV2, LevelEntity, LoadedKeyBindings, ProjectKeyBindings, PendingProjectLoads};
use ironhold_core::schema::{AppState, Action, ProjectConfig, ProjectConfigHandle, TransformFix, GameSceneV2};
use ironhold_core::capabilities::player::{CharacterController, SpeedMultiplier, player_movement_system};
use ironhold_core::capabilities::animation::AnimationController;
use ironhold_core::schema::player::{InputMap, AnimationPolicy, BaseAnimations};
use ironhold_core::capabilities::animation_resolver::{AnimationPolicyComponent, LocomotionState, AnimationRequests, ActiveOverride};

mod support;
use support::setup_test_app;

/// Drive a Replace-mode scene load through `spawn_scene_v2`.
/// Inserts a minimal ProjectConfig override and a synthetic empty scene, then
/// transitions state to LoadingScene and runs enough updates for the system to
/// fire and its despawn commands to flush.
fn drive_replace_load(app: &mut App) {
    drive_replace_load_with(app, "(schema_version: 2, entities: [], ui: [])");
}

/// Same as `drive_replace_load` but loads the given scene RON (used by the lighting tests).
fn drive_replace_load_with(app: &mut App, scene_ron: &str) {
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let scene: GameSceneV2 = ron::de::from_str(scene_ron).unwrap();
    let scene_handle = app
        .world_mut()
        .resource_mut::<Assets<GameSceneV2>>()
        .add(scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update(); // state transitions to LoadingScene
    app.update(); // spawn_scene_v2 fires, despawn commands queued
    app.update(); // commands flushed
}

#[test]
fn test_scene_lifecycle_events() {
    let mut app = setup_test_app();
       
    app.update();
    
    // 1. Trigger LoadScene action
    app.world_mut().resource_mut::<ActionQueue>().push(Action::LoadScene("scenes/tests/test_scene.ron".to_string()));
    
    // 2. Run executor
    app.update();
    
    // 3. Verify SceneEvent::Requested was emitted with the project-root-resolved path
    app.world_mut().run_system_once(|mut scene_events: MessageReader<SceneEvent>| {
        let events: Vec<_> = scene_events.read().cloned().collect();
        assert!(events.iter().any(|e| matches!(e, SceneEvent::Requested(path) if path == "projects/integration_tests/scenes/tests/test_scene.ron")));
    }).unwrap();
}

#[test]
fn test_input_abstraction_flow() {
    let mut app = setup_test_app();
    app.update();

    // 1. Spawn entity with CharacterController.
    let entity = app.world_mut().spawn((
        Transform::from_xyz(0.0, 0.0, 0.0),
        GlobalTransform::default(),
        CharacterController {
            walk_speed: 10.0,
            run_speed: 20.0,
            rot_speed: 2.0,
            inputs: InputMap {
                forward: Some("KeyW".to_string()),
                backward: Some("KeyS".to_string()),
                left: Some("KeyA".to_string()),
                right: Some("KeyD".to_string()),
                strafe_left: None,
                strafe_right: None,
                jump: Some("Space".to_string()),
                run: Some("ShiftLeft".to_string()),
                interact: Some("KeyF".to_string()),
                strafe_mouse_button: Some("Left".to_string()),
                target_next: Some("Tab".to_string()),
                target_range: 30.0,
                gamepad_index: None, look_left: None, look_right: None, look_up: None, look_down: None,
                gamepad_jump: "South".to_string(), gamepad_run: "East".to_string(),
                gamepad_interact: "West".to_string(), gamepad_target_next: "North".to_string(),
                gamepad_deadzone: 0.15, ..InputMap::default()
            },
            is_running: false,
            jump_velocity: 5.94,
            double_jump_enabled: false,
            double_jump_velocity: 5.94,
            jumps_used: 0,
            max_jumps: 1,
            collider_radius: 0.4,
            ground_cast_length: 0.3,
            max_walkable_slope_deg: 45.0,
            coyote_time_secs: 0.1,
            coyote_ticks_remaining: 0,
            jump_air_grace: 0, jump_liftoff_y: None,
            idle_drag: 0.8,
        },
        LocomotionState::default(),
        AnimationRequests::default(),
        ActiveOverride::default(),
        AnimationPolicyComponent(AnimationPolicy {
            base: BaseAnimations {
                idle: "idle".to_string(),
                walk: "walk".to_string(),
                run: "run".to_string(),
                jump_loop: "idle".to_string(),
            },
            clips: std::collections::HashMap::new(),
            overrides: vec![],
            default_transition_ms: None,
            animation_sources: vec![],
            initial_override: None,
        }),
        AnimationController {
            current: "idle".to_string(),
            last_played: String::new(),
            gltf_path: String::new(),
            gltf_handle: Default::default(),
            source_handles: vec![],
            node_indices: Default::default(),
            graph_initialized: false,
            transition_ms: 0,
            should_loop: true,
            last_player_entity: None,
            pending_seek: false,
            graph_handle: None,
            awaiting_reveal: false,
            awaiting_reveal_since: None,
        },
        bevy_rapier3d::prelude::RigidBody::Dynamic,
        bevy_rapier3d::prelude::Velocity::zero(),
        SpeedMultiplier(1.0),
    )).id();

    // Remove the DefaultRapierContext so player_movement_system falls into its headless
    // else-branch (is_grounded = true). Same approach as test_player_jump_emits_game_event.
    {
        use bevy_rapier3d::plugin::context::DefaultRapierContext;
        let rapier_entity = app.world_mut()
            .query_filtered::<Entity, With<DefaultRapierContext>>()
            .iter(app.world())
            .next();
        if let Some(e) = rapier_entity { app.world_mut().despawn(e); }
    }

    // 2. Write InputActionMessage directly — bypasses input_translator and FixedUpdate timing.
    // MessageReader as a SystemParam starts at the current buffer end, so writing first and
    // then calling run_system_once immediately (without an intervening app.update()) is the
    // only reliable pattern in headless tests. See test_player_jump_emits_game_event.
    app.world_mut()
        .resource_mut::<Messages<InputActionMessage>>()
        .write(InputActionMessage { entity, action: InputAction::Move(Vec2::new(0.0, 1.0)) });

    // 3. Run player_movement_system with a fresh MessageCursor that sees the Move message.
    app.world_mut().run_system_once(player_movement_system).unwrap();

    // 4. Verify forward movement (Transform::forward = (0, 0, -1) in Bevy 3D).
    let velocity = app.world().entity(entity).get::<bevy_rapier3d::prelude::Velocity>().unwrap();
    assert!(velocity.linvel.z < 0.0, "Expected Z velocity < 0 (forward movement), got {}", velocity.linvel.z);
}

#[test]
fn model_fixup_persists_reset() {
    let mut app = setup_test_app();
    
    // 1. Run once to process Startup (setup)
    app.update();
    
    // 2. Mock ProjectConfig with a specific model fix
    let test_path = "shared/models/test-model.glb#Scene0".to_string();
    let fix = TransformFix {
        pivot_offset: (1.0, 2.0, 3.0),
        rotation_deg: (0.0, 90.0, 0.0),
        scale: (2.0, 2.0, 2.0),
    };
    
    {
        let mut configs = app.world_mut().resource_mut::<Assets<ProjectConfig>>();
        let config_handle = configs.add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/tests/test_scene.ron".to_string(),
            state_machine_path: None,
            model_fixes: {
                let mut map = std::collections::HashMap::new();
                map.insert(test_path.clone(), fix.clone());
                map
            },
            model_fixes_path: None,
            project_id: None,
            display_name: None,
            asset_catalog: None,
            prefab_catalog: None,
            ..Default::default()
        });
        app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    }
    
    // Populate MergedModelFixes so spawn_instance can find the fix.
    {
        let mut merged = app.world_mut().resource_mut::<ironhold_core::runtime::MergedModelFixes>();
        merged.0.insert(test_path.clone(), fix.clone());
    }

    // 3. Helper to verify fix is applied
    let verify_fix = |app: &mut App, path: String| {
        let (parent, child) = app.world_mut().run_system_once(move |
            mut commands: Commands,
            spawner: Res<ModelSpawner>,
            asset_server: Res<AssetServer>,
            merged_fixes: Res<ironhold_core::runtime::MergedModelFixes>,
        | {
            let spawned = spawner.spawn_instance(
                &mut commands,
                &asset_server,
                &merged_fixes.0,
                path.clone(),
                Transform::IDENTITY,
            );
            (spawned.parent, spawned.child)
        }).unwrap();

        app.update(); // Flush commands

        let child_transform = app.world().get::<Transform>(child).expect("Child should have Transform");

        // Verify translation (pivot_offset)
        assert_eq!(child_transform.translation, Vec3::new(1.0, 2.0, 3.0));

        // Verify scale
        assert_eq!(child_transform.scale, Vec3::new(2.0, 2.0, 2.0));

        // Verify rotation (90 deg around Y)
        let expected_rot = Quat::from_rotation_y(90.0f32.to_radians());
        assert!(child_transform.rotation.abs_diff_eq(expected_rot, 0.0001));

        parent
    };

    // 4. Test first spawn
    let _parent1 = verify_fix(&mut app, test_path.clone());

    // 5. Simulate "reset" (clearing entities, though ModelSpawner is a resource so it persists)
    // In our context, "persists reset" means if we spawn it again (even after scene clear), it still uses the config.
    let _parent2 = verify_fix(&mut app, test_path.clone());

    // 6. Verify with a path that doesn't have a fix (should use default)
    {
        app.world_mut().run_system_once(|
            mut commands: Commands,
            spawner: Res<ModelSpawner>,
            asset_server: Res<AssetServer>,
            merged_fixes: Res<ironhold_core::runtime::MergedModelFixes>,
        | {
            let unknown_path = "models/unknown.glb#Scene0".to_string();
            let _spawned = spawner.spawn_instance(
                &mut commands,
                &asset_server,
                &merged_fixes.0,
                unknown_path,
                Transform::IDENTITY,
            );
        }).unwrap();
    }
    
    app.update(); // Flush commands from system_once
}

#[test]
fn test_load_scene_overlay_sets_overlay_load_mode() {
    let mut app = setup_test_app();
    app.update();

    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::LoadSceneOverlay("scenes/pause.scene.ron".to_string()));
    app.update();

    let mode = app.world().resource::<PendingSceneLoadMode>();
    assert_eq!(*mode, PendingSceneLoadMode::Overlay,
        "LoadSceneOverlay should set PendingSceneLoadMode to Overlay");
}

#[test]
fn test_unload_overlay_despawns_overlay_entities() {
    let mut app = setup_test_app();
    app.update();

    // Spawn two overlay entities.
    app.world_mut().spawn(OverlayEntity);
    app.world_mut().spawn(OverlayEntity);

    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::UnloadOverlay);
    app.update(); // executor queues despawn commands
    app.update(); // flush

    let count = app.world_mut()
        .query::<&OverlayEntity>()
        .iter(app.world())
        .count();
    assert_eq!(count, 0, "UnloadOverlay should despawn all OverlayEntity entities");
}

#[test]
fn test_toggle_overlay_opens_when_no_overlay_active() {
    let mut app = setup_test_app();
    app.update();

    // No OverlayEntity present â€” toggle should open (set load mode to Overlay).
    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::ToggleOverlay("scenes/pause.scene.ron".to_string()));
    app.update();

    let mode = app.world().resource::<PendingSceneLoadMode>();
    assert_eq!(*mode, PendingSceneLoadMode::Overlay,
        "ToggleOverlay with no active overlay should set load mode to Overlay");
}

#[test]
fn test_toggle_overlay_closes_when_overlay_active() {
    let mut app = setup_test_app();
    app.update();

    // Spawn an overlay entity so ToggleOverlay sees an active overlay.
    app.world_mut().spawn(OverlayEntity);

    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::ToggleOverlay("scenes/pause.scene.ron".to_string()));
    app.update(); // executor queues despawn
    app.update(); // flush

    let count = app.world_mut()
        .query::<&OverlayEntity>()
        .iter(app.world())
        .count();
    assert_eq!(count, 0,
        "ToggleOverlay with an active overlay should despawn all OverlayEntity entities");
}

#[test]
fn test_preload_scene_ron_pushes_handle() {
    let mut app = setup_test_app();
    app.update();

    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::PreloadScene("scenes/pause.scene.ron".to_string()));
    app.update();

    let preloaded = app.world().resource::<PreloadedScenes>();
    assert_eq!(preloaded.0.len(), 1, "PreloadScene should store the handle in PreloadedScenes");
}

#[test]
fn test_preload_non_scene_path_does_not_panic() {
    let mut app = setup_test_app();
    app.update();

    // Non-.scene.ron path â€” executor should warn, not push a handle.
    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::PreloadScene("textures/something.png".to_string()));
    app.update(); // must not panic

    let preloaded = app.world().resource::<PreloadedScenes>();
    assert_eq!(preloaded.0.len(), 0,
        "Non-.scene.ron path should not be added to PreloadedScenes");
}

#[test]
fn test_animation_graph_only_includes_present_clips() {
    // When an AnimationPolicy declares clips that don't exist in the GLB,
    // the graph still initialises and node_indices contains only the clips
    // that were actually present in the GLTF (the missing ones are warned
    // about but never added).
    let mut app = setup_test_app();
    app.init_asset::<bevy::animation::AnimationClip>();
    app.update();

    // Build a Gltf asset that only has "Walk_Loop" in named_animations.
    let gltf = Gltf {
        scenes: vec![],
        named_scenes: Default::default(),
        meshes: vec![],
        named_meshes: Default::default(),
        materials: vec![],
        named_materials: Default::default(),
        nodes: vec![],
        named_nodes: Default::default(),
        skins: vec![],
        named_skins: Default::default(),
        default_scene: None,
        animations: vec![],
        named_animations: Default::default(),
        source: None,
    };
    let gltf_handle = app.world_mut().resource_mut::<Assets<Gltf>>().add(gltf);

    let walk_clip = app.world_mut()
        .resource_mut::<Assets<bevy::animation::AnimationClip>>()
        .add(bevy::animation::AnimationClip::default());
    app.world_mut()
        .resource_mut::<Assets<Gltf>>()
        .get_mut(&gltf_handle)
        .unwrap()
        .named_animations
        .insert("Walk_Loop".into(), walk_clip);

    // Policy declares four clips â€” only "Walk_Loop" exists in the Gltf.
    let policy = AnimationPolicy {
        base: BaseAnimations {
            idle: "Idle_Loop".to_string(),
            walk: "Walk_Loop".to_string(),
            run: "Run_Loop".to_string(),
            jump_loop: "Jump_Loop".to_string(),
        },
        clips: HashMap::new(),
        overrides: vec![],
        default_transition_ms: None,
        animation_sources: vec![],
        initial_override: None,
    };

    // Spawn with AnimationPlayer on the same entity so find_player_entity_recursive
    // locates it without needing a child hierarchy.
    let entity = app.world_mut().spawn((
        Transform::default(),
        GlobalTransform::default(),
        AnimationPolicyComponent(policy),
        ActiveOverride::default(),
        AnimationController {
            current: "Walk_Loop".to_string(),
            last_played: String::new(),
            gltf_path: "test.glb".to_string(),
            gltf_handle,
            source_handles: vec![],
            node_indices: Default::default(),
            graph_initialized: false,
            transition_ms: 0,
            should_loop: true,
            last_player_entity: None,
            pending_seek: false,
            graph_handle: None,
            awaiting_reveal: false,
            awaiting_reveal_since: None,
        },
        bevy::animation::AnimationPlayer::default(),
    )).id();

    app.update();
    app.update();

    let controller = app.world().entity(entity).get::<AnimationController>().unwrap();

    assert!(controller.graph_initialized,
        "Graph should be initialized even when some policy clips are missing from the GLTF");

    assert!(controller.node_indices.contains_key("Walk_Loop"),
        "Walk_Loop is in the GLTF and must be in node_indices");
    assert!(!controller.node_indices.contains_key("Idle_Loop"),
        "Idle_Loop is not in the GLTF and must not be in node_indices");
    assert!(!controller.node_indices.contains_key("Run_Loop"),
        "Run_Loop is not in the GLTF and must not be in node_indices");
    assert!(!controller.node_indices.contains_key("Jump_Loop"),
        "Jump_Loop is not in the GLTF and must not be in node_indices");
}

#[test]
fn test_animation_missing_clip_stops_retrying() {
    // When animation_playback_system can't find the requested clip in node_indices,
    // it must update last_played so it doesn't re-warn every frame.
    let mut app = setup_test_app();
    app.update();

    // graph_initialized=true with an empty node_indices simulates the case where
    // the graph was built but the requested clip was not in the GLTF.
    let entity = app.world_mut().spawn((
        Transform::default(),
        GlobalTransform::default(),
        AnimationPolicyComponent(AnimationPolicy {
            base: BaseAnimations {
                idle: "Idle_Loop".to_string(),
                walk: "Walk_Loop".to_string(),
                run: "Run_Loop".to_string(),
                jump_loop: "Jump_Loop".to_string(),
            },
            clips: HashMap::new(),
            overrides: vec![],
            default_transition_ms: None,
            animation_sources: vec![],
            initial_override: None,
        }),
        ActiveOverride::default(),
        AnimationController {
            current: "missing_clip".to_string(),
            last_played: String::new(),
            gltf_path: String::new(),
            gltf_handle: Default::default(),
            source_handles: vec![],
            node_indices: Default::default(),
            graph_initialized: true,
            transition_ms: 0,
            should_loop: true,
            last_player_entity: None,
            pending_seek: false,
            graph_handle: None,
            awaiting_reveal: false,
            awaiting_reveal_since: None,
        },
        bevy::animation::AnimationPlayer::default(),
    )).id();

    app.update();

    let controller = app.world().entity(entity).get::<AnimationController>().unwrap();
    assert_eq!(
        controller.last_played, "missing_clip",
        "last_played must equal current after a missing-clip warn so the system stops retrying"
    );
}

#[test]
fn test_level_entity_despawned_on_replace_load() {
    let mut app = setup_test_app();
    app.update();

    // Pre-spawn entities that belong to the "previous" scene.
    let old_a = app.world_mut().spawn(LevelEntity).id();
    let old_b = app.world_mut().spawn(LevelEntity).id();

    drive_replace_load(&mut app);

    assert!(
        app.world().get_entity(old_a).is_err(),
        "LevelEntity 'old_a' must be despawned on Replace-mode scene load"
    );
    assert!(
        app.world().get_entity(old_b).is_err(),
        "LevelEntity 'old_b' must be despawned on Replace-mode scene load"
    );
}

#[test]
fn test_level_entity_parent_with_level_entity_children_cleans_up_without_double_despawn_warning() {
    // Regression for a real bug: several widgets (Pixel-style world_stat_bar anchors, nameplate
    // anchors) attach their own children as separate LevelEntity-tagged siblings via add_child.
    // Bevy's despawn() is recursive, so the teardown loop (which iterates a flat query over all
    // LevelEntity entities, parents and children alike) can visit a parent before its children —
    // despawning the parent recursively removes the children too, so the loop's later visit to
    // an already-gone child entity would double-despawn it. try_despawn() (not despawn()) makes
    // that silently safe. This test can't directly assert "no warning was logged" (no test
    // infrastructure captures Bevy's own internal error-handler warnings — see
    // planning/claude_suggestions.md), so the meaningful assertion is the functional one: every
    // level of the hierarchy is cleanly gone after the sweep, with no panic, regardless of the
    // parent/child iteration order this particular ECS storage happens to produce.
    let mut app = setup_test_app();
    app.update();

    let parent = app.world_mut().spawn(LevelEntity).id();
    let child_a = app.world_mut().spawn(LevelEntity).id();
    let child_b = app.world_mut().spawn(LevelEntity).id();
    app.world_mut().entity_mut(parent).add_child(child_a);
    app.world_mut().entity_mut(parent).add_child(child_b);

    drive_replace_load(&mut app);

    assert!(app.world().get_entity(parent).is_err(), "parent LevelEntity must be despawned");
    assert!(app.world().get_entity(child_a).is_err(), "child_a LevelEntity must be despawned");
    assert!(app.world().get_entity(child_b).is_err(), "child_b LevelEntity must be despawned");
}

#[test]
fn test_overlay_entities_despawned_on_replace_load() {
    let mut app = setup_test_app();
    app.update();

    // Pre-spawn overlay entities (e.g. from a previously open pause menu).
    let overlay_a = app.world_mut().spawn(OverlayEntity).id();
    let overlay_b = app.world_mut().spawn(OverlayEntity).id();

    drive_replace_load(&mut app);

    assert!(
        app.world().get_entity(overlay_a).is_err(),
        "OverlayEntity 'overlay_a' must be despawned on Replace-mode scene load"
    );
    assert!(
        app.world().get_entity(overlay_b).is_err(),
        "OverlayEntity 'overlay_b' must be despawned on Replace-mode scene load"
    );
}

#[test]
fn test_key_bindings_do_not_bleed_across_scenes() {
    let mut app = setup_test_app();
    app.update();

    // Simulate a binding left over from a previous scene.
    app.world_mut().insert_resource(LoadedKeyBindings(std::collections::BTreeMap::from([
        ("KeyX".to_string(), "previous_scene_action".to_string()),
    ])));
    // Project-level bindings do NOT include "KeyX".
    app.world_mut()
        .insert_resource(ProjectKeyBindings(std::collections::BTreeMap::new()));

    drive_replace_load(&mut app);

    // Replace-mode load must rebuild LoadedKeyBindings from ProjectKeyBindings only.
    // "KeyX" must not survive the scene transition.
    let bindings = app.world().resource::<LoadedKeyBindings>();
    assert!(
        !bindings.0.contains_key("KeyX"),
        "LoadedKeyBindings must not carry 'KeyX' forward from a previous scene â€” no bleed allowed"
    );
}

#[test]
fn test_model_fixes_external_overrides_inline() {
    // Mirrors the merge logic in project_loader.rs:
    //   merged = config.model_fixes  (inline)
    //   merged.extend(fixes_asset.model_fixes)  (external file)
    // When the same key exists in both sources, the external file wins.
    let inline_fix = TransformFix {
        pivot_offset: (1.0, 0.0, 0.0),
        rotation_deg: (0.0, 0.0, 0.0),
        scale: (1.0, 1.0, 1.0),
    };
    let external_fix = TransformFix {
        pivot_offset: (99.0, 0.0, 0.0),
        rotation_deg: (0.0, 0.0, 0.0),
        scale: (2.0, 2.0, 2.0),
    };

    // Start with inline fixes.
    let mut merged: HashMap<String, TransformFix> = HashMap::from([
        ("models/hero.glb".to_string(), inline_fix.clone()),
    ]);

    // Extend with external file â€” same key present in both.
    let external: HashMap<String, TransformFix> = HashMap::from([
        ("models/hero.glb".to_string(), external_fix.clone()),
        ("models/prop.glb".to_string(), inline_fix.clone()), // key only in external
    ]);
    merged.extend(external.into_iter());

    assert_eq!(
        merged["models/hero.glb"].pivot_offset.0, 99.0,
        "External model fix must override the inline fix for shared keys"
    );
    assert_eq!(
        merged["models/hero.glb"].scale.0, 2.0,
        "External scale must override inline scale"
    );
    assert!(
        merged.contains_key("models/prop.glb"),
        "External-only key must be present in the merged output"
    );
    assert_eq!(
        merged.len(), 2,
        "Merged map should contain exactly the two unique keys"
    );
}

#[test]
fn test_model_fixes_base_path_fallback() {
    // spawn_instance looks up the fix first by the full fragment path
    // ("models/hero.glb#Scene0"), then by the base path ("models/hero.glb").
    // When the fix is stored under the base path only, it must still apply.
    let mut app = setup_test_app();
    app.update();

    let base_path = "shared/models/hero.glb".to_string();
    let fragment_path = "shared/models/hero.glb#Scene0".to_string();
    let fix = TransformFix {
        pivot_offset: (5.0, 0.0, 0.0),
        rotation_deg: (0.0, 0.0, 0.0),
        scale: (1.0, 1.0, 1.0),
    };

    // Store fix under the BASE path only â€” no fragment path entry.
    {
        let mut merged = app
            .world_mut()
            .resource_mut::<ironhold_core::runtime::MergedModelFixes>();
        merged.0.insert(base_path.clone(), fix.clone());
        assert!(!merged.0.contains_key(&fragment_path),
            "Precondition: fragment path must not be in fixes");
    }

    // Spawn using the FRAGMENT path â€” base path fallback should apply the fix.
    let (_, child) = app
        .world_mut()
        .run_system_once(move |
            mut commands: Commands,
            spawner: Res<ModelSpawner>,
            asset_server: Res<AssetServer>,
            merged_fixes: Res<ironhold_core::runtime::MergedModelFixes>,
        | {
            let spawned = spawner.spawn_instance(
                &mut commands,
                &asset_server,
                &merged_fixes.0,
                fragment_path.clone(),
                Transform::IDENTITY,
            );
            (spawned.parent, spawned.child)
        })
        .unwrap();

    app.update(); // flush spawn commands

    let child_transform = app
        .world()
        .get::<Transform>(child)
        .expect("Child entity must exist after spawn");

    assert_eq!(
        child_transform.translation,
        Vec3::new(5.0, 0.0, 0.0),
        "Base path fallback must apply the fix stored under 'hero.glb' when spawning 'hero.glb#Scene0'"
    );
}

#[test]
fn test_pipeline_warmup_decrements_to_zero() {
    let mut app = setup_test_app();
    app.update(); // Startup

    app.world_mut().insert_resource(PipelineWarmup(4));

    // pipeline_warmup_system runs each Update frame; 4 ticks should drain the counter.
    for _ in 0..4 {
        app.update();
    }

    let warmup = app.world().resource::<PipelineWarmup>();
    assert_eq!(warmup.0, 0, "PipelineWarmup should reach 0 after 4 frames");
}

#[test]
fn max_frame_delta_secs_is_applied_by_check_project_loaded_during_project_load() {
    // F4 (debug-detective, max_frame_delta_secs review): the pure apply_max_frame_delta() unit
    // tests in project_loader.rs would all still pass if the actual call site inside
    // check_project_loaded were deleted — this test drives the real system through a project
    // load so the wiring itself is under test, not just the pure logic.
    let mut app = setup_test_app();
    // `setup_test_app`'s project does not exist (the harness asset root is `crates/ironhold_core/assets`, which is not
    // there), so its config load fails and the app does not "boot" a real project. Run a few frames anyway; the swap below
    // replaces the handle with a synthetic config.
    for _ in 0..5 {
        app.update();
    }

    // Swap in a synthetic ProjectConfig with max_frame_delta_secs set and no external file
    // references, so Phase 1 of check_project_loaded completes in a single frame (including the
    // apply_max_frame_delta call), independent of real asset-loading timing.
    let config_handle = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
        schema_version: 1,
        initial_scene: "scenes/t.ron".to_string(),
        max_frame_delta_secs: Some(0.1),
        ..Default::default()
    });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
    app.world_mut().remove_resource::<PendingProjectLoads>();
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingProject);
    app.update();
    app.update();

    let max_delta = app.world().resource::<Time<Virtual>>().max_delta();
    assert_eq!(
        max_delta,
        std::time::Duration::from_secs_f32(0.1),
        "check_project_loaded must apply ProjectConfig.max_frame_delta_secs to Time<Virtual>"
    );
}

#[test]
fn the_player_bag_is_sized_from_the_project_config_during_project_load() {
    // Item system S2b: check_project_loaded inserts the bag once, clamped to 1..=256 (a runtime validate() failure only logs).
    use ironhold_core::capabilities::inventory::PlayerInventory;
    use ironhold_core::schema::project::PlayerInventoryDef;
    for (asked, expected) in [(None, 20usize), (Some(7usize), 7), (Some(0), 1), (Some(300), 256)] {
        let mut app = setup_test_app();
        for _ in 0..5 {
            app.update();
        }
        let config_handle = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            player_inventory: asked.map(|n| PlayerInventoryDef { max_slots: n }).unwrap_or_default(),
            ..Default::default()
        });
        app.world_mut().insert_resource(ProjectConfigHandle(config_handle));
        app.world_mut().remove_resource::<PendingProjectLoads>();
        app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingProject);
        app.update();
        app.update();
        let bag = app.world().resource::<PlayerInventory>();
        assert_eq!((bag.max_slots, bag.slots.len()), (expected, expected), "player_inventory asked for {asked:?}");
    }
}

#[test]
fn test_pipeline_warmup_stops_at_zero() {
    let mut app = setup_test_app();
    app.update(); // Startup

    app.world_mut().insert_resource(PipelineWarmup(2));

    // Run more frames than the initial count â€” should not underflow.
    for _ in 0..10 {
        app.update();
    }

    let warmup = app.world().resource::<PipelineWarmup>();
    assert_eq!(warmup.0, 0, "PipelineWarmup must not go below 0");
}

// ---- Scene lighting resources (prerelease_render_fixes phase A) ----

fn ambient(app: &App) -> (Color, f32) {
    let a = app.world().resource::<bevy::light::GlobalAmbientLight>();
    (a.color, a.brightness)
}

#[test]
fn test_scene_ambient_sets_global_ambient_light_resource() {
    // Regression: `lighting.ambient` used to spawn a bare `AmbientLight` entity, which Bevy 0.18 ignores (it is a
    // per-camera override that requires a `Camera`); scene-wide ambient is the `GlobalAmbientLight` resource.
    let mut app = setup_test_app();
    app.update();
    drive_replace_load_with(
        &mut app,
        "(schema_version: 2, entities: [], ui: [], lighting: Some((ambient: Some((0.0, 0.0, 0.0)), ambient_brightness: Some(0.0))))",
    );
    let (color, brightness) = ambient(&app);
    assert_eq!(brightness, 0.0, "authored ambient_brightness must reach GlobalAmbientLight");
    assert_eq!(color, Color::srgba(0.0, 0.0, 0.0, 1.0), "authored ambient colour must reach GlobalAmbientLight");
}

#[test]
fn test_scene_ambient_defaults_and_either_field_rule() {
    let mut app = setup_test_app();
    app.update();
    // Colour only: brightness defaults to 150.
    drive_replace_load_with(
        &mut app,
        "(schema_version: 2, entities: [], ui: [], lighting: Some((ambient: Some((0.5, 0.25, 0.125)))))",
    );
    let (color, brightness) = ambient(&app);
    assert_eq!(brightness, 150.0);
    assert_eq!(color, Color::srgba(0.5, 0.25, 0.125, 1.0));

    // Brightness only: not silently dropped, white colour.
    drive_replace_load_with(
        &mut app,
        "(schema_version: 2, entities: [], ui: [], lighting: Some((ambient_brightness: Some(500.0))))",
    );
    let (color, brightness) = ambient(&app);
    assert_eq!(brightness, 500.0);
    assert_eq!(color, Color::srgba(1.0, 1.0, 1.0, 1.0));
}

/// RON numbers are unclamped: a negative or non-finite ambient value used to reach `GlobalAmbientLight` as authored
/// (NaN poisons the whole scene's lighting, a negative value darkens it). An invalid value now warns and the scene
/// gets Bevy's default ambient instead, the same as an unauthored one.
#[test]
fn test_scene_ambient_with_invalid_values_falls_back_to_default() {
    let default = bevy::light::GlobalAmbientLight::default();
    for bad in [
        "ambient: Some((0.5, 0.5, 0.5)), ambient_brightness: Some(-5.0)",
        "ambient: Some((0.5, 0.5, 0.5)), ambient_brightness: Some(inf)",
        "ambient: Some((-0.5, 0.5, 0.5))",
        "ambient: Some((0.5, inf, 0.5))",
    ] {
        let mut app = setup_test_app();
        app.update();
        let scene = format!("(schema_version: 2, entities: [], ui: [], lighting: Some(({bad})))");
        drive_replace_load_with(&mut app, &scene);
        let (color, brightness) = ambient(&app);
        assert_eq!(brightness, default.brightness, "invalid ambient must fall back to the default ({bad})");
        assert_eq!(color, default.color, "invalid ambient must fall back to the default colour ({bad})");
    }
}

/// A shadow-map size that is zero, not a power of two, or above the 4096 memory cap warns and the default size is
/// used (a point map of 0 or above the device limit is a GPU error; Bevy rounds or clamps a directional one).
#[test]
fn test_scene_shadow_map_sizes_invalid_fall_back_to_default() {
    let dir_default = bevy::light::DirectionalLightShadowMap::default().size;
    let point_default = bevy::light::PointLightShadowMap::default().size;
    for bad in [0u32, 3, 3000, 8192, 16384, 1 << 30] {
        let mut app = setup_test_app();
        app.update();
        let scene = format!(
            "(schema_version: 2, entities: [], ui: [], lighting: Some((shadow_map_size: Some({bad}), point_shadow_map_size: Some({bad}))))"
        );
        drive_replace_load_with(&mut app, &scene);
        assert_eq!(app.world().resource::<bevy::light::DirectionalLightShadowMap>().size, dir_default, "size {bad}");
        assert_eq!(app.world().resource::<bevy::light::PointLightShadowMap>().size, point_default, "size {bad}");
    }
    // A valid power of two still applies.
    let mut app = setup_test_app();
    app.update();
    drive_replace_load_with(
        &mut app,
        "(schema_version: 2, entities: [], ui: [], lighting: Some((shadow_map_size: Some(1024), point_shadow_map_size: Some(512))))",
    );
    assert_eq!(app.world().resource::<bevy::light::DirectionalLightShadowMap>().size, 1024);
    assert_eq!(app.world().resource::<bevy::light::PointLightShadowMap>().size, 512);
}

/// Bevy's `CascadeShadowConfigBuilder::build` `assert!`s `num_cascades > 0`, `maximum_distance > minimum_distance` and
/// `overlap_proportion` in `[0, 1)`, so these authored values used to panic the whole app at scene load. Now they warn and
/// the light keeps Bevy's default cascades; a valid override still applies.
#[test]
fn test_scene_invalid_cascade_settings_keep_default_cascades() {
    use bevy::light::CascadeShadowConfig;
    let default_cascades = CascadeShadowConfig::default().bounds.len();
    for bad in [
        "num_cascades: Some(0)",
        "shadow_distance: Some(0.05)",
        "shadow_distance: Some(NaN)",
        "cascade_overlap: Some(1.0)",
        "cascade_overlap: Some(-0.1)",
    ] {
        let mut app = setup_test_app();
        app.update();
        let scene = format!(
            "(schema_version: 2, entities: [], ui: [], lighting: Some((directional: Some(({bad})))))"
        );
        drive_replace_load_with(&mut app, &scene);
        let cascades: Vec<usize> = app
            .world_mut()
            .query::<&CascadeShadowConfig>()
            .iter(app.world())
            .map(|c| c.bounds.len())
            .collect();
        assert_eq!(cascades, vec![default_cascades], "invalid cascade setting must keep the default ({bad})");
    }
    let mut app = setup_test_app();
    app.update();
    drive_replace_load_with(
        &mut app,
        "(schema_version: 2, entities: [], ui: [], lighting: Some((directional: Some((num_cascades: Some(2), shadow_distance: Some(60.0), cascade_overlap: Some(0.5))))))",
    );
    let cascades: Vec<usize> = app.world_mut().query::<&CascadeShadowConfig>().iter(app.world()).map(|c| c.bounds.len()).collect();
    assert_eq!(cascades, vec![2], "a valid cascade override must still apply");
}

#[test]
fn test_scene_ambient_resets_to_default_on_next_scene() {
    // The resource outlives the scene (the old entity was LevelEntity and was torn down), so the next Replace load must
    // reset it: both a scene with no `lighting:` block and one with a `lighting:` block but no ambient fields.
    let default = bevy::light::GlobalAmbientLight::default();
    for next in [
        "(schema_version: 2, entities: [], ui: [])",
        "(schema_version: 2, entities: [], ui: [], lighting: Some((point_lights: [])))",
    ] {
        let mut app = setup_test_app();
        app.update();
        drive_replace_load_with(
            &mut app,
            "(schema_version: 2, entities: [], ui: [], lighting: Some((ambient: Some((0.1, 0.1, 0.1)), ambient_brightness: Some(5.0))))",
        );
        assert_eq!(ambient(&app).1, 5.0, "precondition: first scene's ambient applied");

        drive_replace_load_with(&mut app, next);
        let (color, brightness) = ambient(&app);
        assert_eq!(brightness, default.brightness, "unauthored ambient must reset ({next})");
        assert_eq!(color, default.color, "unauthored ambient colour must reset ({next})");
    }
}

#[test]
fn test_scene_shadow_map_sizes_reset_on_next_scene() {
    // Same leak class as ambient: shadow-map sizes are resources too.
    let mut app = setup_test_app();
    app.update();
    drive_replace_load_with(
        &mut app,
        "(schema_version: 2, entities: [], ui: [], lighting: Some((shadow_map_size: Some(4096), point_shadow_map_size: Some(256))))",
    );
    assert_eq!(app.world().resource::<bevy::light::DirectionalLightShadowMap>().size, 4096);
    assert_eq!(app.world().resource::<bevy::light::PointLightShadowMap>().size, 256);

    drive_replace_load_with(&mut app, "(schema_version: 2, entities: [], ui: [])");
    assert_eq!(
        app.world().resource::<bevy::light::DirectionalLightShadowMap>().size,
        bevy::light::DirectionalLightShadowMap::default().size
    );
    assert_eq!(
        app.world().resource::<bevy::light::PointLightShadowMap>().size,
        bevy::light::PointLightShadowMap::default().size
    );
}

#[test]
fn test_scene_lighting_spawns_no_stray_camera() {
    // The old `AmbientLight` entity carried `#[require(Camera)]`, so every ambient scene spawned a render-graph-less Camera.
    // A scene load spawns its own cameras, so compare the same scene with and without `ambient:` rather than before/after.
    let camera_count_after_load = |scene_ron: &str| {
        let mut app = setup_test_app();
        app.update();
        drive_replace_load_with(&mut app, scene_ron);
        app.world_mut().query::<&Camera>().iter(app.world()).count()
    };
    let without = camera_count_after_load("(schema_version: 2, entities: [], ui: [])");
    let with = camera_count_after_load(
        "(schema_version: 2, entities: [], ui: [], lighting: Some((ambient: Some((0.2, 0.2, 0.2)))))",
    );
    assert_eq!(with, without, "scene `ambient:` must not spawn a Camera entity");
}

// ---- Pipeline warmup only strips the NoFrustumCulling it added (prerelease_render_fixes phase B) ----

#[test]
fn test_pipeline_warmup_strips_only_what_it_added() {
    // Regression: warmup removed `NoFrustumCulling` from EVERY entity at the end of its window, including the particle
    // pool meshes that carry a permanent one (world-space vertices, identity transform), so they were then culled
    // against a stale AABB. Warmup must now remove only the component it inserted (marked `WarmupNoCull`).
    let mut app = setup_test_app();
    app.update(); // Startup

    // Spawned before warmup starts, with its own permanent NFC (an existing particle pool).
    let permanent_early = app.world_mut().spawn((Mesh3d(Handle::default()), NoFrustumCulling)).id();
    let ordinary = app.world_mut().spawn(Mesh3d(Handle::default())).id();
    app.world_mut().insert_resource(PipelineWarmup(4));

    app.update(); // warmup frame 1: ordinary mesh gets NFC + marker
    // A pool group created *inside* the warmup window (the `scene.ready` SpawnEffect warmup recipe).
    let permanent_late = app.world_mut().spawn((Mesh3d(Handle::default()), NoFrustumCulling)).id();
    for _ in 0..3 {
        app.update();
    }
    app.update(); // flush the deferred removes

    assert_eq!(app.world().resource::<PipelineWarmup>().0, 0);
    let w = app.world();
    assert!(w.get::<NoFrustumCulling>(permanent_early).is_some(), "permanent NFC (spawned before warmup) must survive");
    assert!(w.get::<NoFrustumCulling>(permanent_late).is_some(), "permanent NFC (spawned inside the window) must survive");
    assert!(w.get::<WarmupNoCull>(permanent_early).is_none() && w.get::<WarmupNoCull>(permanent_late).is_none(),
        "warmup must never mark an entity that already had NoFrustumCulling");
    assert!(w.get::<NoFrustumCulling>(ordinary).is_none(), "the NFC warmup added must be removed at the end");
    assert!(w.get::<WarmupNoCull>(ordinary).is_none(), "the marker must be removed with it");
}

#[test]
fn test_pipeline_warmup_adds_nfc_to_meshes_during_the_window() {
    let mut app = setup_test_app();
    app.update(); // Startup
    let mesh = app.world_mut().spawn(Mesh3d(Handle::default())).id();
    app.world_mut().insert_resource(PipelineWarmup(4));
    app.update();
    app.update(); // flush the deferred insert
    assert!(app.world().get::<NoFrustumCulling>(mesh).is_some(), "warmup must keep meshes always-visible during the window");
    assert!(app.world().get::<WarmupNoCull>(mesh).is_some());
}
