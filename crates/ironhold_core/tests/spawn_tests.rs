use std::collections::BTreeMap;
use bevy::prelude::*;
use std::collections::HashMap;
use ironhold_core::runtime::{ActionQueue, LoadedAssetCatalog, LoadedPrefabCatalog, SpawnId, SpawnRegistry, PreloadedGlbHandles, PendingEntitySpawns, SceneHandleV2, LevelEntity, DynamicStatUiQueue, DynamicStatUiEntry, LoadedLabelDepthScale, WorldLabel, ActiveSplitScreen, DynamicSplitConfig};
use ironhold_core::runtime::scene_manager::WorldLabelRank;
use ironhold_core::capabilities::stat_display::{StatLabelMarker, WorldStatBarFillMarker};
use ironhold_core::capabilities::camera::MAX_SPLIT_PLAYERS;
use ironhold_core::schema::player::SplitOrientation;
use ironhold_core::schema::{AppState, Action, ProjectConfig, ProjectConfigHandle, GameSceneV2, StatLabelDef, WorldStatBarDef, WorldStatBarStyle, LabelDepthScaleDef};
use ironhold_core::capabilities::animation_resolver::LocomotionState;

mod support;
use support::setup_test_app;

fn minimal_orc_catalogs(app: &mut App) {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind};
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("orc".to_string(), ModelCatalogEntry { path: "shared/models/creatures/orc.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("enemy_orc_melee".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "orc".to_string(),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));
}

#[test]
fn test_spawn_action_assigns_spawn_id_and_registers() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind};

    let mut app = setup_test_app();
    app.update();

    // Provide minimal catalog entries for the orc prefab
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("orc".to_string(), ModelCatalogEntry { path: "shared/models/creatures/orc.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("enemy_orc_melee".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "orc".to_string(),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    // Spawn with an explicit ID
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: Some("orc_test".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    // SpawnId component should exist on the spawned entity
    let ids: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert!(ids.contains(&"orc_test".to_string()), "SpawnId 'orc_test' should be present, got: {:?}", ids);

    // Registry should track the entity
    let registry = app.world().resource::<SpawnRegistry>();
    assert!(registry.entities.contains_key("orc_test"), "Registry should contain 'orc_test'");
}

/// Regression for the spawn-site consolidation (`tag_spawned_entity`): a dynamically-spawned
/// entity must also get `PrefabKey` (drives the targeting `target_display`) and `LevelEntity`
/// (scene-unload cleanup) — not just `SpawnId`. These were the dynamic-path gaps the shared
/// helper closed; before it, runtime `Action::Spawn` entities had neither.
#[test]
fn test_spawn_action_attaches_prefab_key_and_level_entity() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind};
    use ironhold_core::runtime::PrefabKey;

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("orc".to_string(), ModelCatalogEntry { path: "shared/models/creatures/orc.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("enemy_orc_melee".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "orc".to_string(),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: Some("orc_meta".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    let mut q = app.world_mut().query::<(&SpawnId, Option<&PrefabKey>, Option<&LevelEntity>)>();
    let world = app.world();
    let (_, prefab_key, level) = q.iter(world)
        .find(|(id, _, _)| id.0 == "orc_meta")
        .expect("spawned entity 'orc_meta' should exist");
    assert_eq!(
        prefab_key.map(|p| p.0.as_str()), Some("enemy_orc_melee"),
        "dynamic spawn must attach PrefabKey = prefab catalog key",
    );
    assert!(level.is_some(), "dynamic spawn must attach LevelEntity for scene-unload cleanup");
}

#[test]
fn test_spawn_auto_id_increments_counter() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind};

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("orc".to_string(), ModelCatalogEntry { path: "shared/models/creatures/orc.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("enemy_orc_melee".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "orc".to_string(),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    // Spawn twice without explicit IDs
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: None, position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: None, position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    let ids: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert_eq!(ids.len(), 2, "Two entities should have been spawned");
    assert!(ids.iter().any(|id| id.starts_with("enemy_orc_melee_")), "IDs should be auto-prefixed with prefab name");

    let registry = app.world().resource::<SpawnRegistry>();
    assert_eq!(registry.counter, 2, "Counter should be 2 after two auto-spawns");
    assert_eq!(registry.entities.len(), 2);
}

/// `{new_id}` resolves to a fresh, monotonically increasing counter value at spawn time —
/// two spawns authored with the same `id` template must not collide.
#[test]
fn test_new_id_token_produces_unique_ids_across_spawns() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    // Same authored id template, fired twice in the same frame — must not collide.
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: Some("orc_corpse_{new_id}".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: Some("orc_corpse_{new_id}".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    let ids: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert_eq!(ids.len(), 2, "both spawns must produce distinct entities");
    assert!(ids.iter().all(|id| id.starts_with("orc_corpse_") && !id.contains("{new_id}")),
        "{{new_id}} must be replaced with a literal counter value, got: {:?}", ids);
    assert_ne!(ids[0], ids[1], "{{new_id}} must resolve to a different value per spawn, got: {:?}", ids);

    let registry = app.world().resource::<SpawnRegistry>();
    assert_eq!(registry.entities.len(), 2, "registry must track both uniquely-resolved ids");
}

/// `{new_id}` composes with the pre-existing counter used by the no-id-given fallback — both
/// paths share `SpawnRegistry.counter`, so a mix of the two must never collide either.
#[test]
fn test_new_id_token_shares_counter_with_auto_generated_fallback() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    // One auto-generated id (id: None), one {new_id}-templated id — must not collide, and the
    // counter must have advanced by exactly 2.
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: None, position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: Some("loot_{new_id}".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    let ids: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().any(|id| id.starts_with("enemy_orc_melee_")), "auto-generated id must be unaffected: {:?}", ids);
    assert!(ids.iter().any(|id| id.starts_with("loot_") && !id.contains("{new_id}")), "{{new_id}} must resolve: {:?}", ids);

    let registry = app.world().resource::<SpawnRegistry>();
    assert_eq!(registry.counter, 2, "both id-generation paths must share one counter");
}

#[test]
fn test_despawn_removes_entity_by_spawn_id() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind};

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("orc".to_string(), ModelCatalogEntry { path: "shared/models/creatures/orc.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("enemy_orc_melee".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "orc".to_string(),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    // Spawn then despawn
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_orc_melee".to_string(), id: Some("doomed_orc".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    assert!(app.world_mut().query::<&SpawnId>().iter(app.world()).any(|s| s.0 == "doomed_orc"));

    app.world_mut().resource_mut::<ActionQueue>().push(Action::Despawn("doomed_orc".to_string()));
    app.update(); // executor queues despawn
    app.update(); // commands flush and entity is removed

    let still_exists = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .any(|s| s.0 == "doomed_orc");
    assert!(!still_exists, "Entity 'doomed_orc' should have been despawned");

    let registry = app.world().resource::<SpawnRegistry>();
    assert!(!registry.entities.contains_key("doomed_orc"), "Registry should no longer contain 'doomed_orc'");
}

#[test]
fn test_despawn_unknown_id_does_not_panic() {
    let mut app = setup_test_app();
    app.update();

    app.world_mut().resource_mut::<ActionQueue>().push(Action::Despawn("ghost".to_string()));
    app.update(); // should warn and not panic
}

#[test]
fn test_spawn_id_collision_orphans_old_entity() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind};

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("box".to_string(), ModelCatalogEntry {
                path: "shared/models/box.glb#Scene0".to_string(),
            }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("crate".to_string(), PrefabDef {
                kind: PrefabKind::Prop,
                model: "box".to_string(),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    // First spawn with explicit ID "crate_1".
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "crate".to_string(), id: Some("crate_1".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, },
    );
    app.update();

    // Second spawn with the same ID â€” silently overwrites the registry entry.
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "crate".to_string(), id: Some("crate_1".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, },
    );
    app.update();

    // Both entities carry SpawnId("crate_1"); registry tracks only the latest one.
    let id_count = app
        .world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .filter(|s| s.0 == "crate_1")
        .count();
    assert_eq!(id_count, 2,
        "Both spawns should produce a SpawnId('crate_1') â€” the first entity is now orphaned");

    let registry = app.world().resource::<SpawnRegistry>();
    assert_eq!(registry.entities.len(), 1,
        "Registry must track only one entity under 'crate_1' after the collision");

    // Despawn by ID removes the registry entry but leaves the orphaned entity alive.
    app.world_mut()
        .resource_mut::<ActionQueue>()
        .push(Action::Despawn("crate_1".to_string()));
    app.update(); // executor issues despawn command
    app.update(); // command flushed

    let remaining = app
        .world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .filter(|s| s.0 == "crate_1")
        .count();
    assert_eq!(remaining, 1,
        "After despawn the orphaned entity (not tracked by registry) must still exist");

    let registry = app.world().resource::<SpawnRegistry>();
    assert!(
        !registry.entities.contains_key("crate_1"),
        "Registry must be empty for 'crate_1' after the despawn"
    );
}

#[test]
fn test_spawn_yaw_deg_sets_transform_rotation() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind};

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: BTreeMap::from([
            ("box".to_string(), ModelCatalogEntry { path: "shared/models/box.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: BTreeMap::from([
            ("crate".to_string(), PrefabDef {
                kind: PrefabKind::Prop,
                model: "box".to_string(),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn {
            prefab: "crate".to_string(),
            id: Some("rotated_crate".to_string()),
            position: Some((0.0, 0.0, 0.0)),
            spawn_point: None,
            yaw_deg: Some(90.0),
            at_entity: None,
            seat: None,
        }
    );
    app.update();

    let mut q = app.world_mut().query::<(&SpawnId, &Transform)>();
    let transform = q
        .iter(app.world())
        .find(|(sid, _)| sid.0 == "rotated_crate")
        .map(|(_, t)| *t)
        .expect("rotated_crate should have been spawned");

    let expected = Quat::from_rotation_y(90f32.to_radians());
    assert!(
        transform.rotation.abs_diff_eq(expected, 1e-5),
        "yaw_deg: 90 should produce a 90Â° Y-axis rotation, got {:?}",
        transform.rotation,
    );
}

#[test]
fn test_preload_prefab_stores_glb_handle() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::PreloadPrefab("enemy_orc_melee".to_string()));
    app.update();

    let handles = app.world().resource::<PreloadedGlbHandles>();
    assert_eq!(handles.0.len(), 1, "PreloadedGlbHandles should hold one handle after PreloadPrefab");
}

#[test]
fn test_preload_prefab_unknown_key_does_not_panic() {
    let mut app = setup_test_app();
    app.update();

    // No catalogs inserted â€” should log a warning and keep going, not panic.
    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::PreloadPrefab("nonexistent_prefab".to_string()));
    app.update();

    let handles = app.world().resource::<PreloadedGlbHandles>();
    assert_eq!(handles.0.len(), 0, "No handle should be stored for an unknown prefab key");
}

/// Regression for a debug-detective finding on `player_model_source_unification.md` v1: the
/// `Action::Spawn` rejection of a primitive-shaped player prefab must fire regardless of whether
/// `model` happens to resolve in the asset catalog — `model: ""` is only a convention for
/// `kind: Primitive` prefabs (schema/catalog.rs), not schema-enforced. Before this fix, a
/// primitive player prefab with a *resolvable* `model` key sailed past the (failure-only) model
/// lookup, got assembled with `PlayerModelSource::Primitive`, and panicked at spawn time
/// (`spawn_player_entity` always passes `None` for `PrimitivePlayerCtx` on this path). This test
/// deliberately gives the primitive player prefab a resolvable `model` key to prove the rejection
/// doesn't depend on the lookup failing.
#[test]
fn test_primitive_player_prefab_with_resolvable_model_key_rejected_not_panicked_on_dynamic_spawn() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabDef, PrefabComponents, ModelCatalogEntry, PrefabKind};

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("character_male".to_string(), ModelCatalogEntry { path: "shared/models/characters/male.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("primitive_player_wrong_model".to_string(), PrefabDef {
                kind: PrefabKind::Primitive,
                // Deliberately resolvable — this is the exact misconfiguration the finding
                // describes (a designer copies a GLB player prefab and forgets to clear `model`
                // after switching `kind` to `Primitive`).
                model: "character_male".to_string(),
                components: PrefabComponents { tags: vec!["player".to_string()], ..Default::default() },
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn {
            prefab: "primitive_player_wrong_model".to_string(),
            id: Some("bad_primitive_player".to_string()),
            position: None, spawn_point: None, yaw_deg: None, at_entity: None,
            seat: None,
        }
    );
    // Must not panic.
    app.update();
    app.update();

    let ids: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert!(
        !ids.contains(&"bad_primitive_player".to_string()),
        "primitive-shaped player prefab should be rejected, not spawned: {:?}", ids
    );
}

#[test]
fn test_spawn_queue_rate_limits_to_two_per_frame() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    // Queue 3 spawns â€” only 2 should be processed in the first update.
    for i in 0..3 {
        app.world_mut().resource_mut::<ActionQueue>().push(
            Action::Spawn {
                prefab: "enemy_orc_melee".to_string(),
                id: Some(format!("orc_{}", i)),
                position: None, spawn_point: None, yaw_deg: None, at_entity: None,
                seat: None,
            }
        );
    }
    app.update();

    let ids_after_first: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert_eq!(ids_after_first.len(), 2, "Only 2 of 3 queued spawns should process in the first frame");

    let queue_len = app.world().resource::<PendingEntitySpawns>().0.len();
    assert_eq!(queue_len, 1, "One spawn should remain in the queue after the first frame");

    // Second update drains the remaining spawn.
    app.update();

    let ids_after_second: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert_eq!(ids_after_second.len(), 3, "All 3 spawns should be present after the second frame");

    let queue_len = app.world().resource::<PendingEntitySpawns>().0.len();
    assert_eq!(queue_len, 0, "Queue should be empty after all spawns are drained");
}

#[test]
fn test_pending_spawns_cleared_on_load_scene() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    // Pre-populate the queue directly (simulates spawns queued in a prior frame).
    {
        use ironhold_core::runtime::QueuedSpawn;
        use ironhold_core::schema::catalog::PrefabKind;
        let mut pending = app.world_mut().resource_mut::<PendingEntitySpawns>();
        pending.0.push_back(QueuedSpawn {
            prefab_def: ironhold_core::schema::catalog::PrefabDef {
                kind: PrefabKind::Actor,
                model: "orc".to_string(),
                ..Default::default()
            },
            model_path: "shared/models/creatures/orc.glb#Scene0".to_string(),
            transform: Transform::default(),
            spawn_id: "should_be_cancelled".to_string(),
            prefab_key: "enemy_orc_melee".to_string(),
            project_root: String::new(),
            player_config: None,
            fill: ironhold_core::runtime::scene_manager::SeatFill::Placed,
        });
    }

    // LoadScene should clear the queue before the drain system runs.
    app.world_mut().resource_mut::<ActionQueue>()
        .push(Action::LoadScene("scenes/dummy.scene.ron".to_string()));
    app.update();

    let queue_len = app.world().resource::<PendingEntitySpawns>().0.len();
    assert_eq!(queue_len, 0, "LoadScene should clear PendingEntitySpawns");

    let ids: Vec<String> = app.world_mut()
        .query::<&SpawnId>()
        .iter(app.world())
        .map(|s| s.0.clone())
        .collect();
    assert!(!ids.contains(&"should_be_cancelled".to_string()), "Queued spawn should not have been executed after LoadScene");
}

#[test]
fn test_composite_prefab_with_trigger_zone_spawns_trigger_zone_component() {
    // Regression test for the composite-primitive branch of spawn_scene_v2.
    // Before the fix, trigger_zone was only inserted on the single-mesh path;
    // a composite prefab (model: "", non-empty children) silently dropped it.
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog};
    use ironhold_core::capabilities::trigger_zone::TriggerZone;

    let mut app = setup_test_app();
    app.update();

    // Build a minimal catalog with a composite prefab that has trigger_zone set.
    // Deserialise the prefab catalog from RON to avoid constructing the structs by hand
    // (ChildPrimitiveDef does not derive Default).
    let prefab_ron = r#"
        (
            schema_version: 2,
            prefabs: {
                "danger_zone": (
                    kind: Primitive,
                    model: "",
                    trigger_zone: (radius: 2.0),
                    children: [
                        (
                            shape: Cuboid,
                            primitive: (size: (4.0, 0.1, 4.0)),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(prefab_ron)
        .expect("inline prefab catalog must parse");
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog::default()));
    app.world_mut().insert_resource(LoadedPrefabCatalog(catalog));

    // Insert a ProjectConfig and a scene that uses the composite prefab.
    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let scene: GameSceneV2 = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(r#"
            (
                schema_version: 2,
                entities: [
                    ( id: "pad_01", prefab: "danger_zone", transform: () ),
                ],
                ui: [],
            )
        "#)
        .expect("test scene must parse");
    let scene_handle = app
        .world_mut()
        .resource_mut::<Assets<GameSceneV2>>()
        .add(scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update(); // state transitions to LoadingScene
    app.update(); // spawn_scene_v2 fires, commands queued
    app.update(); // commands flushed

    // The spawned entity must carry a TriggerZone component.
    let count = app
        .world_mut()
        .query::<&TriggerZone>()
        .iter(app.world())
        .count();
    assert_eq!(count, 1,
        "composite prefab with trigger_zone must produce exactly one entity with a TriggerZone component");
}

/// A `trigger_zone` sensor only detects: it must never add mass to the rigid body it hangs on. Rapier sums every
/// enabled attached collider's mass, sensors included (`rigid_body_components.rs`
/// `recompute_mass_properties_from_colliders` has no sensor check), so a sensor with the default density turned a
/// `radius: 2.5` zone into ~65 kg on a Dynamic NPC body (about 146x its capsule) and made it unpushable.
#[test]
fn test_trigger_zone_sensor_contributes_no_mass() {
    use bevy_rapier3d::prelude::ColliderMassProperties;
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog};
    use ironhold_core::capabilities::trigger_zone::TriggerZone;

    let mut app = setup_test_app();
    app.update();

    let prefab_ron = r#"
        (
            schema_version: 2,
            prefabs: {
                "danger_zone": (
                    kind: Primitive,
                    model: "",
                    trigger_zone: (radius: 2.5),
                    children: [
                        (
                            shape: Cuboid,
                            primitive: (size: (4.0, 0.1, 4.0)),
                        ),
                    ],
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(prefab_ron)
        .expect("inline prefab catalog must parse");
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog::default()));
    app.world_mut().insert_resource(LoadedPrefabCatalog(catalog));

    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let scene: GameSceneV2 = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(r#"
            (
                schema_version: 2,
                entities: [
                    ( id: "pad_01", prefab: "danger_zone", transform: () ),
                ],
                ui: [],
            )
        "#)
        .expect("test scene must parse");
    let scene_handle = app
        .world_mut()
        .resource_mut::<Assets<GameSceneV2>>()
        .add(scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update();
    app.update();
    app.update();

    // The sensor is the child carrying `TriggerZone`; its collider must be explicitly massless.
    let mass_props: Vec<Option<ColliderMassProperties>> = app
        .world_mut()
        .query_filtered::<Option<&ColliderMassProperties>, With<TriggerZone>>()
        .iter(app.world())
        .map(|m| m.copied())
        .collect();
    assert_eq!(mass_props.len(), 1, "exactly one trigger zone sensor expected");
    match mass_props[0] {
        Some(ColliderMassProperties::Density(d)) => assert_eq!(d, 0.0, "sensor density must be 0"),
        Some(ColliderMassProperties::Mass(m)) => assert_eq!(m, 0.0, "sensor mass must be 0"),
        other => panic!("trigger_zone sensor must carry an explicit zero ColliderMassProperties, got {other:?}"),
    }
}

/// Regression guard for the GLB Actor NPC spawn path added in df8c94b.
/// A prefab with `kind: Actor` + `components.npc` must receive `NpcAgent` on
/// the spawned entity. With `animation_policy` set, `LocomotionState` must also
/// be inserted so `npc_behavior_system` can update locomotion without a panic.
#[test]
fn test_glb_actor_npc_attaches_npc_agent_and_locomotion_state() {
    use ironhold_core::schema::catalog::{
        AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind,
        PrefabComponents, NpcDef, NpcFaction, NpcOnPlayerNear,
    };
    use ironhold_core::capabilities::npc::NpcAgent;

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: BTreeMap::from([
            ("snake".to_string(), ModelCatalogEntry { path: "shared/models/creatures/snake01.glb#Scene0".to_string() }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: BTreeMap::from([
            ("enemy_snake".to_string(), PrefabDef {
                kind: PrefabKind::Actor,
                model: "snake".to_string(),
                animation_policy: Some("fake_policy.ron".to_string()),
                components: PrefabComponents {
                    npc: Some(NpcDef {
                        faction: NpcFaction::Hostile,
                        on_player_near: NpcOnPlayerNear::Chase,
                        detection_radius: 7.0,
                        chase_radius: 14.0,
                        fov_degrees: None,
                        requires_los: false,
                        approach_distance: 1.5,
                        patrol_speed: 1.5,
                        chase_speed: 3.5,
                        patrol_waypoints: vec![],
                        eye_height: 0.3,
                        alerted_duration: 0.3,
                        drag: 0.8,
                        waypoint_reach_radius: 0.5,
                        interact_leave_factor: 1.5,
                        home_arrival_radius: 0.5,
                        linear_damping: 0.5,
                        angular_damping: 0.5,
                        collider_radius: None,
                        collider_height: None,
                        investigate_timeout_secs: 5.0,
                        waypoint_wait_secs: 0.0,
                    }),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));

    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "enemy_snake".to_string(), id: Some("snake_01".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    let has_npc_agent = app.world_mut()
        .query::<(&SpawnId, &NpcAgent)>()
        .iter(app.world())
        .any(|(id, _)| id.0 == "snake_01");
    assert!(has_npc_agent, "GLB Actor with components.npc must attach NpcAgent");

    let has_locomotion = app.world_mut()
        .query::<(&SpawnId, &LocomotionState)>()
        .iter(app.world())
        .any(|(id, _)| id.0 == "snake_01");
    assert!(has_locomotion, "GLB Actor with animation_policy must attach LocomotionState");
}

#[test]
fn test_reset_to_spawn_teleports_npc_to_origin_and_zeros_velocity() {
    use ironhold_core::capabilities::npc::{NpcAgent, NpcState};
    use ironhold_core::schema::catalog::{NpcFaction, NpcOnPlayerNear};
    use bevy_rapier3d::prelude::Velocity;

    let mut app = setup_test_app();
    app.update();

    let origin = Vec3::new(5.0, 0.0, 3.0);

    let entity = app.world_mut().spawn((
        SpawnId("npc_01".to_string()),
        Transform::from_translation(Vec3::new(20.0, 0.0, 15.0)),
        Velocity { linvel: Vec3::new(3.0, 0.0, 2.0), angvel: Vec3::ZERO },
        NpcAgent {
            npc_id: "npc_01".to_string(),
            faction: NpcFaction::Hostile,
            on_player_near: NpcOnPlayerNear::Chase,
            detection_radius: 8.0,
            chase_radius: 16.0,
            fov_cos: -1.0,
            requires_los: false,
            approach_distance: 2.0,
            patrol_speed: 2.0,
            chase_speed: 4.0,
            waypoints: vec![],
            current_waypoint: 0,
            state: NpcState::Idle,
            target: None,
            state_timer: 0.0,
            origin,
            eye_height: 1.0,
            alerted_duration: 0.3,
            drag: 0.8,
            waypoint_reach_radius: 0.5,
            interact_leave_factor: 1.5,
            home_arrival_radius: 0.5,
            investigate_timeout_secs: 5.0,
            waypoint_wait_secs: 0.0,
            waypoint_wait_timer: 0.0,
            last_known_attacker_pos: None,
            investigate_timer: 0.0,
        },
    )).id();
    app.world_mut()
        .resource_mut::<SpawnRegistry>()
        .entities
        .insert("npc_01".to_string(), entity);

    app.world_mut()
        .resource_mut::<ActionQueue>()
        .push(Action::ResetToSpawn("npc_01".to_string()));
    app.update();

    let tf = app.world().entity(entity).get::<Transform>().unwrap();
    assert_eq!(tf.translation, origin, "entity must be teleported to NpcAgent.origin");

    let vel = app.world().entity(entity).get::<Velocity>().unwrap();
    assert_eq!(vel.linvel, Vec3::ZERO, "entity velocity must be zeroed after ResetToSpawn");
}

#[test]
fn test_set_entity_visible_hides_then_shows_spawned_entity() {
    let mut app = setup_test_app();
    app.update();

    // Manually register an entity in the SpawnRegistry and give it a Visibility component.
    let entity = app.world_mut().spawn((
        SpawnId("test_obj".to_string()),
        Visibility::Visible,
    )).id();
    app.world_mut()
        .resource_mut::<SpawnRegistry>()
        .entities
        .insert("test_obj".to_string(), entity);

    // Hide it.
    app.world_mut()
        .resource_mut::<ActionQueue>()
        .push(Action::SetEntityVisible { entity: "test_obj".to_string(), visible: false });
    app.update();

    let vis = *app.world().entity(entity).get::<Visibility>().unwrap();
    assert_eq!(vis, Visibility::Hidden, "entity must be hidden after SetEntityVisible(false)");

    // Show it again.
    app.world_mut()
        .resource_mut::<ActionQueue>()
        .push(Action::SetEntityVisible { entity: "test_obj".to_string(), visible: true });
    app.update();

    let vis = *app.world().entity(entity).get::<Visibility>().unwrap();
    assert_eq!(vis, Visibility::Visible, "entity must be visible after SetEntityVisible(true)");
}

/// Full-scene-load regression: exercises the *populate* half of the fix
/// (`spawn_scene_v2` wiring `scene.label_depth_scale` into `LoadedLabelDepthScale`), not just
/// the *read* half the other two dynamic-spawn tests below cover directly against the queue.
#[test]
fn test_scene_load_populates_label_depth_scale_for_dynamically_spawned_prefab() {
    use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog};

    let mut app = setup_test_app();
    app.update();

    // Action::Spawn's executor requires prefab.model to resolve in the asset catalog's `models`
    // map before it will even queue the spawn (action_executor.rs) — unlike scene-placed
    // primitive/composite prefabs, which don't need a model entry at all. Use kind: Actor with a
    // real (if nonexistent-on-disk) model key, matching test_spawn_action_assigns_spawn_id_and_registers.
    let prefab_ron = r#"
        (
            schema_version: 2,
            prefabs: {
                "test_stat_prefab": (
                    kind: Actor,
                    model: "dummy",
                    stat_label: (stat_key: "health"),
                ),
            },
        )
    "#;
    let catalog: PrefabCatalog = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(prefab_ron)
        .expect("inline prefab catalog must parse");
    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: BTreeMap::from([
            ("dummy".to_string(), ironhold_core::schema::catalog::ModelCatalogEntry {
                path: "shared/models/dummy.glb#Scene0".to_string(),
            }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(catalog));

    let config_handle = app
        .world_mut()
        .resource_mut::<Assets<ProjectConfig>>()
        .add(ProjectConfig {
            schema_version: 1,
            initial_scene: "scenes/t.ron".to_string(),
            ..Default::default()
        });
    app.world_mut().insert_resource(ProjectConfigHandle(config_handle));

    let scene: GameSceneV2 = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(r#"
            (
                schema_version: 2,
                label_depth_scale: (reference_distance: 35.0, min_scale: 0.4),
                entities: [],
                ui: [],
            )
        "#)
        .expect("test scene must parse");
    let scene_handle = app
        .world_mut()
        .resource_mut::<Assets<GameSceneV2>>()
        .add(scene);
    app.world_mut().insert_resource(SceneHandleV2(scene_handle));

    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(AppState::LoadingScene);
    app.update(); // state transitions to LoadingScene
    app.update(); // spawn_scene_v2 fires — LoadedLabelDepthScale should now be populated
    app.update(); // commands flushed

    // Spawn the prefab dynamically via Action::Spawn, exactly like a wave-spawner would.
    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "test_stat_prefab".to_string(), id: Some("dyn_stat_01".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update(); // executor -> drain_spawn_queue_system -> drain_dynamic_stat_ui_system, all chained this frame

    let spawned_entity = *app.world()
        .resource::<SpawnRegistry>()
        .entities
        .get("dyn_stat_01")
        .expect("dynamically spawned entity must register in SpawnRegistry");

    let label = app.world_mut()
        .query::<&WorldLabel>()
        .iter(app.world())
        .find(|l| l.tracked_entity == Some(spawned_entity))
        .expect("drain_dynamic_stat_ui_system must spawn a WorldLabel tracking the dynamically spawned entity");

    assert_eq!(
        label.depth_scale,
        Some((35.0, 0.4)),
        "spawn_scene_v2 must populate LoadedLabelDepthScale from the scene's label_depth_scale block, \
         and a prefab spawned via Action::Spawn afterward must inherit it"
    );
}

fn make_stat_label_def(stat_key: &str) -> StatLabelDef {
    StatLabelDef {
        stat_key: stat_key.to_string(),
        offset: (0.0, 2.5, 0.0),
        screen_offset: (0.0, 0.0),
        font_size: 16.0,
        color: (0.2, 0.9, 0.2, 1.0),
        show_max: true,
    }
}

#[test]
fn test_dynamic_stat_label_inherits_scene_label_depth_scale() {
    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedLabelDepthScale(Some(LabelDepthScaleDef {
        reference_distance: 40.0,
        min_scale: Some(0.25),
    })));

    let tracked = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<DynamicStatUiQueue>()
        .0
        .push(DynamicStatUiEntry {
            entity: tracked,
            stat_label: Some(("health".to_string(), make_stat_label_def("health"))),
            world_stat_bar: None,
        });
    app.update();

    let label = app.world_mut()
        .query::<&WorldLabel>()
        .iter(app.world())
        .find(|l| l.tracked_entity == Some(tracked))
        .expect("drain_dynamic_stat_ui_system must spawn a WorldLabel for the queued stat_label");

    assert_eq!(
        label.depth_scale,
        Some((40.0, 0.25)),
        "a dynamically spawned stat label must inherit the scene's label_depth_scale, matching what a scene-placed stat label would resolve to"
    );
}

fn make_world_stat_bar_def(stat_key: &str) -> WorldStatBarDef {
    WorldStatBarDef {
        stat_key: stat_key.to_string(),
        offset: (0.0, 2.8, 0.0),
        screen_offset: (0.0, 0.0),
        fill_color: (0.15, 0.85, 0.15, 0.95),
        bg_color: (0.25, 0.08, 0.08, 0.75),
        color_bands: vec![],
        style: WorldStatBarStyle::Ascii { cells: 10, font_size: 14.0 },
    }
}

#[test]
fn test_dynamic_world_stat_bar_inherits_scene_label_depth_scale() {
    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedLabelDepthScale(Some(LabelDepthScaleDef {
        reference_distance: 30.0,
        min_scale: None,
    })));

    let tracked = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<DynamicStatUiQueue>()
        .0
        .push(DynamicStatUiEntry {
            entity: tracked,
            stat_label: None,
            world_stat_bar: Some(("health".to_string(), make_world_stat_bar_def("health"))),
        });
    app.update();

    let depth_scales: Vec<Option<(f32, f32)>> = app.world_mut()
        .query::<&WorldLabel>()
        .iter(app.world())
        .filter(|l| l.tracked_entity == Some(tracked))
        .map(|l| l.depth_scale)
        .collect();

    assert_eq!(depth_scales.len(), 2, "Ascii world_stat_bar must spawn a background and a fill WorldLabel");
    for depth_scale in &depth_scales {
        assert_eq!(
            *depth_scale,
            Some((30.0, 0.0)),
            "a dynamically spawned world_stat_bar must inherit the scene's label_depth_scale, matching a scene-placed bar"
        );
    }
}

#[test]
fn test_dynamic_stat_label_has_no_depth_scale_when_scene_has_no_block() {
    let mut app = setup_test_app();
    app.update();

    // LoadedLabelDepthScale defaults to None — no label_depth_scale block authored.
    let tracked = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<DynamicStatUiQueue>()
        .0
        .push(DynamicStatUiEntry {
            entity: tracked,
            stat_label: Some(("mana".to_string(), make_stat_label_def("mana"))),
            world_stat_bar: None,
        });
    app.update();

    let label = app.world_mut()
        .query::<&WorldLabel>()
        .iter(app.world())
        .find(|l| l.tracked_entity == Some(tracked))
        .expect("drain_dynamic_stat_ui_system must spawn a WorldLabel for the queued stat_label");

    assert_eq!(
        label.depth_scale, None,
        "no regression: a scene with no label_depth_scale block must still yield no depth scaling for dynamic spawns"
    );
}

/// Phase 4 (`split_screen_camera_followups.md`): `drain_dynamic_stat_ui_system` (the
/// `Action::Spawn`/wave-spawn path) must duplicate stat label / Ascii world stat bar ranks
/// exactly like the scene-loader's spawn loops, gated on the same split-screen check —
/// `ActiveSplitScreen.0.is_some() || DynamicSplitConfig.0.is_some()`. Using `DynamicSplitConfig`
/// alone here (not `ActiveSplitScreen`) exercises the "dynamic split, currently merged" case
/// that `ActiveSplitScreen` alone would miss (see the doc comment on the system).
#[test]
fn test_dynamic_stat_widgets_duplicate_ranks_when_split_screen_active() {
    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(ActiveSplitScreen(Some(SplitOrientation::Vertical)));

    let tracked = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<DynamicStatUiQueue>()
        .0
        .push(DynamicStatUiEntry {
            entity: tracked,
            stat_label: Some(("health".to_string(), make_stat_label_def("health"))),
            world_stat_bar: Some(("health".to_string(), make_world_stat_bar_def("health"))),
        });
    app.update();

    let label_ranks: Vec<Option<u8>> = {
        let mut q = app.world_mut().query::<(&StatLabelMarker, Option<&WorldLabelRank>)>();
        q.iter(app.world()).map(|(_, rank)| rank.map(|r| r.0)).collect()
    };
    assert_eq!(
        label_ranks.len(), MAX_SPLIT_PLAYERS as usize,
        "a dynamically-spawned stat label must duplicate MAX_SPLIT_PLAYERS ranks when the scene \
         is split-screen, matching the scene-loader's own spawn loop"
    );

    let bar_fill_ranks: Vec<Option<u8>> = {
        let mut q = app.world_mut().query::<(&WorldStatBarFillMarker, Option<&WorldLabelRank>)>();
        q.iter(app.world()).map(|(_, rank)| rank.map(|r| r.0)).collect()
    };
    assert_eq!(
        bar_fill_ranks.len(), MAX_SPLIT_PLAYERS as usize,
        "a dynamically-spawned Ascii world_stat_bar fill must also duplicate MAX_SPLIT_PLAYERS ranks"
    );

    let total_tracking = app.world_mut()
        .query::<&WorldLabel>()
        .iter(app.world())
        .filter(|l| l.tracked_entity == Some(tracked))
        .count();
    // 4 stat-label ranks + 4 bar-bg ranks + 4 bar-fill ranks = 12.
    assert_eq!(total_tracking, 12);
}

/// Same gate, exercised via `DynamicSplitConfig` alone (a dynamic split scene that starts, or
/// currently is, merged) — `ActiveSplitScreen` stays `None` in that state, but 2 real
/// per-player cameras still exist and will duplicate-visible once the players separate, so this
/// must still duplicate ranks, not fall back to single-instance.
#[test]
fn test_dynamic_stat_widgets_duplicate_ranks_when_dynamic_split_configured_but_merged() {
    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(ActiveSplitScreen(None));
    app.world_mut().insert_resource(DynamicSplitConfig(Some(
        ironhold_core::schema::player::DynamicSplitDef {
            split_distance: 6.0,
            merge_distance: 3.0,
            merged_zoom_margin: 2.0,
            merged_allow_manual_zoom: false,
        }
    )));

    let tracked = app.world_mut().spawn_empty().id();
    app.world_mut()
        .resource_mut::<DynamicStatUiQueue>()
        .0
        .push(DynamicStatUiEntry {
            entity: tracked,
            stat_label: Some(("health".to_string(), make_stat_label_def("health"))),
            world_stat_bar: None,
        });
    app.update();

    let label_ranks: Vec<Option<u8>> = {
        let mut q = app.world_mut().query::<(&StatLabelMarker, Option<&WorldLabelRank>)>();
        q.iter(app.world()).map(|(_, rank)| rank.map(|r| r.0)).collect()
    };
    assert_eq!(
        label_ranks.len(), MAX_SPLIT_PLAYERS as usize,
        "a merged dynamic split must still duplicate ranks — ActiveSplitScreen being None here \
         does not mean the scene isn't split-screen-capable"
    );
}

// ── Action::Spawn.at_entity (planning/features/monster_corpse_loot.md v2) ──────────────────

#[test]
fn test_spawn_at_entity_copies_position_and_facing_from_a_live_entity() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    // A live "source" entity with a distinctive position and yaw — nothing about it needs to be
    // a real spawned prefab; at_entity only ever reads Transform via GlobalTransform.
    let source = app.world_mut()
        .spawn((
            SpawnId("zombie_01".to_string()),
            Transform::from_xyz(3.0, 0.0, -4.0).with_rotation(Quat::from_rotation_y(200f32.to_radians())),
        ))
        .id();
    app.world_mut().resource_mut::<SpawnRegistry>().entities.insert("zombie_01".to_string(), source);
    app.update(); // let TransformPropagate populate GlobalTransform

    app.world_mut().resource_mut::<ActionQueue>().push(Action::Spawn {
        prefab: "enemy_orc_melee".to_string(),
        id: Some("zombie_01_corpse".to_string()),
        position: None,
        spawn_point: None,
        yaw_deg: None,
        at_entity: Some("zombie_01".to_string()),
        seat: None,
    });
    app.update();

    let corpse = *app.world().resource::<SpawnRegistry>().entities.get("zombie_01_corpse")
        .expect("at_entity spawn must succeed and register");
    let tf = app.world().get::<Transform>(corpse).unwrap();
    assert_eq!(tf.translation, Vec3::new(3.0, 0.0, -4.0), "at_entity must copy the source's position");

    let (_, source_rot, _) = app.world().get::<GlobalTransform>(source).unwrap().to_scale_rotation_translation();
    assert!(
        tf.rotation.angle_between(source_rot) < 0.01,
        "at_entity must also copy the source's facing, not just position (got {:?}, expected {:?})",
        tf.rotation, source_rot
    );
}

#[test]
fn test_spawn_at_entity_position_wins_over_position_and_spawn_point_with_a_warning() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    let source = app.world_mut()
        .spawn((SpawnId("src".to_string()), Transform::from_xyz(9.0, 0.0, 9.0)))
        .id();
    app.world_mut().resource_mut::<SpawnRegistry>().entities.insert("src".to_string(), source);
    app.update();

    app.world_mut().resource_mut::<ActionQueue>().push(Action::Spawn {
        prefab: "enemy_orc_melee".to_string(),
        id: Some("both_given".to_string()),
        position: Some((0.0, 0.0, 0.0)), // deliberately conflicting — at_entity must win
        spawn_point: None,
        yaw_deg: None,
        at_entity: Some("src".to_string()),
        seat: None,
    });
    app.update();

    let spawned = *app.world().resource::<SpawnRegistry>().entities.get("both_given").unwrap();
    assert_eq!(
        app.world().get::<Transform>(spawned).unwrap().translation, Vec3::new(9.0, 0.0, 9.0),
        "at_entity must take precedence over an explicit position, not the other way around"
    );
}

#[test]
fn test_spawn_at_entity_unresolvable_with_no_fallback_skips_the_spawn() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::Spawn {
        prefab: "enemy_orc_melee".to_string(),
        id: Some("never_spawned".to_string()),
        position: None,
        spawn_point: None,
        yaw_deg: None,
        at_entity: Some("does_not_exist".to_string()),
        seat: None,
    });
    app.update();

    assert!(
        !app.world().resource::<SpawnRegistry>().entities.contains_key("never_spawned"),
        "an unresolvable at_entity with no position/spawn_point fallback must skip the spawn \
         entirely — never fall back to the world origin"
    );
}

#[test]
fn test_spawn_at_entity_unresolvable_falls_back_to_position_when_given() {
    let mut app = setup_test_app();
    app.update();
    minimal_orc_catalogs(&mut app);

    app.world_mut().resource_mut::<ActionQueue>().push(Action::Spawn {
        prefab: "enemy_orc_melee".to_string(),
        id: Some("fallback_used".to_string()),
        position: Some((5.0, 0.0, 5.0)),
        spawn_point: None,
        yaw_deg: None,
        at_entity: Some("does_not_exist".to_string()),
        seat: None,
    });
    app.update();

    let spawned = *app.world().resource::<SpawnRegistry>().entities.get("fallback_used")
        .expect("an unresolvable at_entity with an explicit position fallback must still spawn");
    assert_eq!(app.world().get::<Transform>(spawned).unwrap().translation, Vec3::new(5.0, 0.0, 5.0));
}

// ── inventory.initial_items must respect the real ItemCatalog max_stack ────────────────────

/// Regression test: `attach_prefab_features` (via `spawn_prefab_instance`, reached here through
/// the real `Action::Spawn` -> `drain_spawn_queue_system` path) used to call `add_to_slots` with
/// a hardcoded `None` item catalog, silently discarding the real `LoadedItemCatalog` resource and
/// falling back to the default 99-per-stack cap for every item regardless of its authored
/// `stackable`/`max_stack` fields. `gold_coin` here authors `max_stack: 500` — with the bug, 250
/// units would still be split across 3 slots (99, 99, 52) because the fallback ignored the real
/// resource entirely; with the fix, they fit in a single slot.
#[test]
fn test_spawn_action_initial_items_respect_real_item_catalog_max_stack() {
    use ironhold_core::schema::catalog::{
        AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind,
        InventoryContainerDef, InitialItemEntry,
    };
    use ironhold_core::schema::items::{ItemCatalog, ItemDef, ITEM_CATALOG_SCHEMA_VERSION};
    use ironhold_core::capabilities::inventory::{Inventory, LoadedItemCatalog};

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("crate_model".to_string(), ModelCatalogEntry {
                path: "shared/models/props/crate.glb#Scene0".to_string(),
            }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("loot_crate".to_string(), PrefabDef {
                kind: PrefabKind::Prop,
                model: "crate_model".to_string(),
                inventory: Some(InventoryContainerDef {
                    max_slots: 9,
                    initial_items: vec![
                        InitialItemEntry { item_key: "gold_coin".to_string(), count: 250 },
                    ],
                }),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedItemCatalog(Some(ItemCatalog {
        schema_version: ITEM_CATALOG_SCHEMA_VERSION,
        items: std::collections::BTreeMap::from([
            ("gold_coin".to_string(), ItemDef {
                display_name: "Gold Coin".to_string(),
                icon_sheet: None,
                icon_index: 0,
                icon_color: None,
                stackable: true,
                max_stack: 500,
                weight: 0.01,
                tags: vec![],
                currency_stat: None,
                sell_price: None,
                destroyable: true,
                use_def: None,
            }),
        ]),
    })));

    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "loot_crate".to_string(), id: Some("crate_test".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    let inv = app.world_mut().query::<&Inventory>().iter(app.world()).next()
        .expect("spawned loot_crate should have an Inventory component");

    let filled: Vec<u32> = inv.slots.iter().filter_map(|s| s.as_ref().map(|stack| stack.count)).collect();
    assert_eq!(
        filled, vec![250],
        "250 gold_coin at the catalog's real max_stack of 500 must fit in a single slot; a hardcoded \
         99-cap fallback would split it into multiple slots instead (got {:?})", filled
    );
}

/// Companion regression covering the other direction: a `stackable: false` item forces
/// `max_stack: 1` regardless of `count`, so N units occupy N slots (one item per slot) rather than
/// piling into a single stack — the old hardcoded-99 fallback would have wrongly allowed up to 99
/// units of a non-stackable item to share one slot. Also exercises `initial_items` overflowing
/// `max_slots`: `count: 12` into `max_slots: 9` must silently cap at 9 filled slots, never panic.
#[test]
fn test_spawn_action_non_stackable_initial_item_occupies_one_slot_per_unit() {
    use ironhold_core::schema::catalog::{
        AssetCatalog, PrefabCatalog, PrefabDef, ModelCatalogEntry, PrefabKind,
        InventoryContainerDef, InitialItemEntry,
    };
    use ironhold_core::schema::items::{ItemCatalog, ItemDef, ITEM_CATALOG_SCHEMA_VERSION};
    use ironhold_core::capabilities::inventory::{Inventory, LoadedItemCatalog};

    let mut app = setup_test_app();
    app.update();

    app.world_mut().insert_resource(LoadedAssetCatalog(AssetCatalog {
        models: std::collections::BTreeMap::from([
            ("crate_model".to_string(), ModelCatalogEntry {
                path: "shared/models/props/crate.glb#Scene0".to_string(),
            }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedPrefabCatalog(PrefabCatalog {
        prefabs: std::collections::BTreeMap::from([
            ("sword_crate".to_string(), PrefabDef {
                kind: PrefabKind::Prop,
                model: "crate_model".to_string(),
                inventory: Some(InventoryContainerDef {
                    max_slots: 9,
                    initial_items: vec![
                        InitialItemEntry { item_key: "iron_sword".to_string(), count: 12 },
                    ],
                }),
                ..Default::default()
            }),
        ]),
        ..Default::default()
    }));
    app.world_mut().insert_resource(LoadedItemCatalog(Some(ItemCatalog {
        schema_version: ITEM_CATALOG_SCHEMA_VERSION,
        items: std::collections::BTreeMap::from([
            ("iron_sword".to_string(), ItemDef {
                display_name: "Iron Sword".to_string(),
                icon_sheet: None,
                icon_index: 0,
                icon_color: None,
                stackable: false,
                max_stack: 99, // ignored: non-stackable always caps at 1
                weight: 3.5,
                tags: vec![],
                currency_stat: None,
                sell_price: None,
                destroyable: true,
                use_def: None,
            }),
        ]),
    })));

    app.world_mut().resource_mut::<ActionQueue>().push(
        Action::Spawn { prefab: "sword_crate".to_string(), id: Some("sword_crate_test".to_string()), position: None, spawn_point: None, yaw_deg: None, at_entity: None, seat: None, }
    );
    app.update();

    let inv = app.world_mut().query::<&Inventory>().iter(app.world()).next()
        .expect("spawned sword_crate should have an Inventory component");

    let filled: Vec<u32> = inv.slots.iter().filter_map(|s| s.as_ref().map(|stack| stack.count)).collect();
    assert_eq!(
        filled, vec![1; 9],
        "12 units of a stackable:false item into 9 slots must fill 9 slots of 1 each and silently \
         drop the remaining 3 (got {:?})", filled
    );
}
