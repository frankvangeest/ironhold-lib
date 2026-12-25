use bevy::prelude::*;
use bevy::input::gamepad::GamepadButton;
use std::collections::{HashMap, HashSet};
use bevy_rapier3d::prelude::{
    Collider, RigidBody, LockedAxes, Damping, Velocity,
    Friction, CoefficientCombineRule, Sensor, ActiveEvents,
};
use crate::schema::*;
use crate::schema::catalog::{PrefabKind, PrimitiveShapeKind};
use crate::schema::scene_v2::{walk_ui_nodes, GameSceneV2};
use crate::schema::player::PlayerConfig;
use crate::runtime::messages::*;
use crate::runtime::material_factory::MaterialFactory;
use super::{
    reset_scene_bound_queues, ReplaceLoad, SceneV2Params, SceneMaterialParams,
    LevelEntity, OverlayEntity, PendingSceneLoadMode,
    LoadedSpawnPoints, LoadedCameraModes, SpawnRegistry, MergedModelFixes,
    ProjectKeyBindings, LoadedKeyBindings, tag_spawned_entity, should_insert_nameplate,
    resolve_label_depth_scale, WorldLabel,
    WorldLabelRank, LoadedGamepadBindings,
    LoadedAudioHandles, LoadedDecalHandles, LoadedAssetCatalog,
    DynamicStatUiQueue, UiNodeId,
};
use crate::capabilities::collectible::Collectable;
use crate::capabilities::motion::Motion;
use crate::capabilities::camera::MAX_SPLIT_PLAYERS;
use crate::capabilities::stat_display::{
    StatBarFill, StatValueText, spawn_stat_label_widget, spawn_world_stat_bar_widget,
    StatWidgetSpawnCtx,
};
use crate::capabilities::stat_radar::{RadarMaterial, RadarUniforms, StatRadarNode};
use crate::schema::scene_v2::BarOrientation;

const TAG_COLLECTABLE: &str = "collectable";
use crate::capabilities::npc::{NpcAgent, NpcState};
use crate::PipelineWarmup;
use super::entity_spawner::{
    spawn_prefab_instance, attach_prefab_features, assemble_player_config,
};

pub fn spawn_scene_v2(
    mut commands: Commands,
    mut params: SceneV2Params,
    asset_server: Res<AssetServer>,
    mut events: MessageReader<AssetEvent<GameSceneV2>>,
    mut next_state: ResMut<NextState<AppState>>,
    state: Res<State<AppState>>,
    level_entities: Query<Entity, With<LevelEntity>>,
    overlay_entities: Query<Entity, With<OverlayEntity>>,
    mut scene_events: MessageWriter<SceneEvent>,
    model_spawner: Res<crate::runtime::model_spawner::ModelSpawner>,
    merged_fixes: Res<MergedModelFixes>,
    mut mats: SceneMaterialParams,
    mut spawn_registry: ResMut<SpawnRegistry>,
    mut load_mode: ResMut<PendingSceneLoadMode>,
    project_key_bindings: Res<ProjectKeyBindings>,
    mut loaded_key_bindings: ResMut<LoadedKeyBindings>,
) {
    let Some(scene_handle) = params.scene_handle.as_ref() else { return; };
    let Some(project) = params.configs.get(&params.config_handle.0) else { return; };
    let is_overlay = *load_mode == PendingSceneLoadMode::Overlay;

    let mut ready_to_spawn = false;
    for event in events.read() {
        if event.is_loaded_with_dependencies(&scene_handle.0) {
            ready_to_spawn = true;
        }
    }
    let can_spawn_state = *state.get() == AppState::LoadingScene
        || *state.get() == AppState::LoadingProject
        || (is_overlay && *state.get() == AppState::InGame);
    if can_spawn_state && params.scenes.get(&scene_handle.0).is_some() {
        ready_to_spawn = true;
    }

    if !ready_to_spawn { return; }
    if *state.get() == AppState::InGame && !is_overlay { return; }
    // The old world's window (`scene_replace.rs`): the teardown waits until a tick has read the request's `scene.unloading`/`scene.requested`.
    if !is_overlay && *params.replace.replace_load == ReplaceLoad::Requested { return; }

    let Some(scene) = params.scenes.get(&scene_handle.0) else { return; };

    // Independent of `scene.show_nameplates` (which governs NPCs/props via `faction_filter`):
    // whether the player's own nameplate shows is controlled by this separate scene field.
    let show_player_nameplate = scene.nameplate_options.as_ref()
        .map(|o| o.show_player_nameplate)
        .unwrap_or(false);

    scene_events.write(SceneEvent::Loaded(
        asset_server
            .get_path(&scene_handle.0)
            .map(|p| p.path().to_string_lossy().into_owned())
            .unwrap_or_default(),
    ));

    info!(
        "Scene V2 Loaded! name={}, {} entities, {} ui nodes ({} top-level)",
        scene.name,
        scene.entities.len(),
        walk_ui_nodes(&scene.ui).count(),
        scene.ui.len()
    );

    warn_cross_bar_duplicate_keys(scene);
    warn_same_player_gamepad_duplicate_slots(scene);
    warn_camera_modes_registry(scene);
    for d in crate::schema::scene_v2::ui_layout_diagnostics(scene) {
        warn!("UI layout in scene {:?} [{}]: {}", scene.name, d.kind, d.message);
    }

    // Always remove any existing overlay (loading a new scene or new overlay replaces it).
    // `try_despawn` (not `despawn`): only the 3 overlay root entities are tagged
    // `OverlayEntity` (their descendants are untagged, so recursive despawn does the right
    // thing here) — but `UnloadOverlay`/`ToggleOverlay` iterate this same query snapshot, and
    // `Commands` are deferred, so two of those actions (or one of them plus this sweep) queued
    // in the same frame both still see the same not-yet-removed root and would double-despawn
    // it. `try_despawn()` silently no-ops on an already-gone entity instead. See the LevelEntity
    // sweep below for the *other* try_despawn reason (actual recursive-children hazard).
    for entity in overlay_entities.iter() {
        commands.entity(entity).try_despawn();
    }

    if is_overlay {
        // Overlay mode: keep the game world, only spawn the UI section.
        // Reset load_mode immediately so subsequent loads default to Replace.
        *load_mode = PendingSceneLoadMode::Replace;
        // An overlay contributes UI only: its key/gamepad bindings are never merged into the running scene (the
        // effective bindings are rebuilt in the Replace branch below), so they would silently do nothing. Say so.
        if !scene.scene_key_bindings.is_empty() || !scene.scene_unclaimed_gamepad_bindings.is_empty() {
            let overlay_path = asset_server
                .get_path(scene_handle.0.id())
                .map(|p| p.to_string())
                .unwrap_or_else(|| "<unknown>".to_string());
            warn!(
                "Overlay scene '{overlay_path}' defines scene_key_bindings/scene_unclaimed_gamepad_bindings, which are \
                 ignored when a scene is loaded as an overlay; bind the key in global_key_bindings (project file) or \
                 the base scene instead"
            );
        }
    } else {
        // Replace mode: tear down the existing world.
        // Auto-resume (real_pause.md): a Replace load releases the designer's pause (the `Menu` hold only; never a
        // static/focus-loss/session hold) in the same frame the old world is despawned, so a Retry from a paused
        // `game_over` cannot boot the new scene frozen. Overlay loads never reach this branch and never resume.
        if params.sim_clock.is_held(crate::runtime::sim_clock::PauseHold::Menu) {
            info!("Replace-mode scene load: releasing the menu pause (auto-resume)");
            params.sim_clock.release(crate::runtime::sim_clock::PauseHold::Menu);
        }
        // The latch (`SimInput`) outlives a frame that runs no tick, so a key pressed in the old scene (a Retry key that is also jump) would
        // reach the first step of the new world and make its player jump on a fast screen: a load starts with no pending edge.
        params.sim_input.clear();
        // Same for a collision queued by the old world's last tick (`entity.entered` of the old scene must not reach the new scene's rules).
        params.collision_queue.0.clear();
        params.collision_messages.clear();
        // Whatever the old world queued after the `LoadScene` arm cleared the queues (later actions of the same list, the old world's ticks while the
        // scene loaded) must not reach the new scene. Also ends the old-world window.
        {
            let r = &mut params.replace;
            reset_scene_bound_queues(&mut r.delayed_events, &mut r.pending_spawns, &mut r.player_slots, &mut r.pending_particles, &mut r.particle_pool);
            // The old world is gone now: its live slots go too (the arm dropped only the reserved ones). The new scene's collector reserves below.
            r.player_slots.clear();
            *r.replace_load = ReplaceLoad::Idle;
        }
        commands.insert_resource(LoadedSpawnPoints(scene.spawn_points.clone()));
        commands.insert_resource(LoadedCameraModes(scene.camera_modes.clone()));
        spawn_registry.entities.clear();
        spawn_registry.counter = 0;

        let mut load_errors: Vec<String> = Vec::new();

        // Rebuild effective key bindings: project base + scene-level overrides.
        // This ensures bindings from a previous scene never bleed into the next one.
        {
            let mut effective = project_key_bindings.0.clone();
            for (key_name, trigger) in &scene.scene_key_bindings {
                if InputMap::parse_key(key_name).is_none() {
                    load_errors.push(format!(
                        "scene_key_bindings: unrecognised key name {:?} — binding will have no effect",
                        key_name
                    ));
                }
                effective.insert(key_name.clone(), trigger.clone());
            }
            *loaded_key_bindings = LoadedKeyBindings(effective);
        }

        // Rebuild effective gamepad bindings: project base + scene-level overrides.
        // Mirrors the key-bindings rebuild above exactly (per-key overlay, not whole-map replace).
        {
            let mut effective = params.project_gamepad_bindings.0.clone();
            for (button_name, trigger) in &scene.scene_unclaimed_gamepad_bindings {
                if InputMap::parse_gamepad_button(button_name).is_none() {
                    load_errors.push(format!(
                        "scene_unclaimed_gamepad_bindings: unrecognised button name {:?} — binding will have no effect",
                        button_name
                    ));
                }
                effective.insert(button_name.clone(), trigger.clone());
            }
            *params.loaded_gamepad_bindings = LoadedGamepadBindings(effective);
        }

        // `try_despawn` (not `despawn`): Bevy 0.18's `despawn()` is recursive, and several
        // `LevelEntity` widgets (e.g. `Pixel`-style world_stat_bar anchors, nameplate anchors)
        // attach their own children as separate `LevelEntity`-tagged siblings via `add_child`.
        // Archetype-iteration order can visit a parent before its children, so a child this
        // query later reaches may already be gone (recursively despawned with its parent) —
        // `despawn()` on an already-despawned entity logs a "double despawn" error; `try_despawn()`
        // silently no-ops instead. Debug-detective finding, local_coop_hot_join_leave.md playtest.
        for entity in level_entities.iter() {
            commands.entity(entity).try_despawn();
        }

        // Build material handles from the asset catalog for this scene.
        mats.built.0.clear();
        for (name, mat_def) in &params.asset_catalog.0.materials {
            let handle = MaterialFactory::build(
                &asset_server,
                &mut mats.standard,
                &mut mats.terrain,
                &mut mats.custom,
                name,
                mat_def,
            );
            mats.built.0.insert(name.clone(), handle);
        }
        if !params.asset_catalog.0.materials.is_empty() {
            info!("Built {} material(s) from asset catalog", params.asset_catalog.0.materials.len());
        }

        let prefab_catalog = &params.prefab_catalog.0;
        let asset_catalog  = &params.asset_catalog.0;
        let project_root   = params.project_root.0.as_str();
        let item_catalog   = params.loaded_item_catalog.0.as_ref();
        let dyn_stat_ui_queue: &mut DynamicStatUiQueue = &mut params.dynamic_stat_ui_queue;

        // Spawn entities from prefabs
        let mut pending_labels: Vec<(Entity, crate::schema::scene_v2::EntityLabelDef)> = Vec::new();
        let mut pending_stat_labels: Vec<(Entity, String, crate::schema::catalog::StatLabelDef)> = Vec::new();
        let mut pending_world_bars: Vec<(Entity, String, crate::schema::catalog::WorldStatBarDef)> = Vec::new();
        // One entry per `tags: ["player"]` prefab in the scene (GLB or primitive, for the
        // non-terrain case) — supports local co-op (2+ players) with no structural cap on
        // either model source. See
        // `planning/features/player_model_source_unification.md`.
        let mut player_configs: Vec<PlayerConfig> = Vec::new();
        let mut flycam_start: Option<(Transform, crate::schema::camera::CameraModeDef)> = None;
        // Tracks the id of whichever flycam-tagged entity `flycam_start` currently holds, purely
        // to name both offenders in the duplicate-flycam-tags warning below.
        let mut flycam_id: Option<String> = None;
        for entity_def in &scene.entities {
            let Some(prefab) = params.prefab_catalog.0.prefabs.get(&entity_def.prefab) else {
                load_errors.push(format!(
                    "entity '{}': prefab '{}' not found in catalog, entity skipped",
                    entity_def.id, entity_def.prefab
                ));
                continue;
            };

            let is_flycam = prefab.is_flycam();
            let is_player = prefab.is_player();
            if let Some(seat) = entity_def.seat {
                if !is_player {
                    warn!(
                        "entity '{}': seat: \"{seat}\" is only for a player (a prefab tagged \"player\"), and prefab '{}' is not one; the seat is ignored.",
                        entity_def.id, entity_def.prefab
                    );
                } else if is_flycam {
                    warn!(
                        "entity '{}': seat: \"{seat}\" is ignored, because prefab '{}' is tagged both \"player\" and \"flycam\" and spawns as a flycam, not as a player.",
                        entity_def.id, entity_def.prefab
                    );
                }
            }

            // Build transform early — needed before model lookup so flycam can early-out.
            let t = &entity_def.transform;
            let translation = Vec3::new(t.translation.0, t.translation.1, t.translation.2);
            let rotation = Quat::from_euler(
                EulerRot::XYZ,
                t.rotation_euler_deg.0.to_radians(),
                t.rotation_euler_deg.1.to_radians(),
                t.rotation_euler_deg.2.to_radians(),
            );
            let scale = Vec3::new(t.scale.0, t.scale.1, t.scale.2);
            let transform = Transform { translation, rotation, scale };

            if is_flycam {
                // See `planning/features/flycam_model_never_renders_warning.md`. `is_flycam`
                // takes priority below (the `continue` a few lines down) before `prefab.model`/
                // `.shape`/`.primitive`/`.children` or `is_player` are ever consulted for
                // anything — any of these being non-default on a flycam-tagged prefab placed as
                // a scene entity is a silent discard. (A dynamically `Action::Spawn`ed flycam
                // prefab does NOT go through this branch and is not covered — logged as a known
                // gap in `planning/claude_suggestions.md`.)
                if is_player {
                    warn!(
                        "Flycam prefab '{}' (entity '{}') has both \"player\" and \"flycam\" \
                         tags — the flycam tag makes it spawn as a camera-only entity and its \
                         player components never spawn at all. Use camera_mode: Flycam(...) on a \
                         \"player\"-only prefab instead if you want a flying player character, or \
                         remove the \"player\" tag if you wanted a plain camera-only flycam.",
                        entity_def.prefab, entity_def.id
                    );
                } else {
                    let ignored_fields = prefab.flycam_ignored_fields();
                    if !ignored_fields.is_empty() {
                        let remedy = PrefabDef::flycam_ignored_fields_remedy(&ignored_fields);
                        warn!(
                            "Flycam prefab '{}' (entity '{}') sets {} — a flycam is camera-only \
                             and never renders a body, so that body will never appear. To \
                             silence this, {}. To give a flying camera a visible body, use \
                             camera_mode: Flycam(...) on a \"player\" prefab instead, or spawn \
                             the body as a separate non-flycam entity at the same position.",
                            entity_def.prefab, entity_def.id,
                            ignored_fields.join(", "),
                            remedy
                        );
                    }
                }

                // No model needed — just record the spawn transform and the resolved mode.
                // Backward compat is tag-driven, not field-presence-driven (2026-08-07
                // confirmation pass): `flycam` is already unconditionally defaulted below, so an
                // explicit `camera_mode:` override (if any) simply takes priority over it — no
                // separate "is the field present" check needed. See
                // `planning/features/camera_modes.md`.
                let fc_def = prefab.components.flycam.clone().unwrap_or_default();
                let mode = prefab.components.camera_mode.clone()
                    .unwrap_or_else(|| crate::schema::camera::CameraModeDef::Flycam(fc_def));
                if let Some(previous_id) = flycam_id.replace(entity_def.id.clone()) {
                    warn!(
                        "Scene has 2+ `tags: [\"flycam\"]` entities ('{}' and '{}') — only the \
                         last one in `entities:` order is used, the rest are silently discarded. \
                         Remove all but one flycam-tagged entity from this scene to silence this \
                         warning.",
                        previous_id, entity_def.id
                    );
                }
                flycam_start = Some((transform, mode));
                continue;
            }

            if prefab.kind == PrefabKind::Foliage {
                let foliage_def = prefab.foliage.clone().unwrap_or_default();
                let root = commands.spawn((
                    Name::new(entity_def.id.clone()),
                    transform,
                    Visibility::default(),
                    crate::capabilities::foliage::PendingFoliage(foliage_def.clone()),
                )).id();
                tag_spawned_entity(
                    &mut commands.entity(root), &mut spawn_registry,
                    &entity_def.id, &entity_def.prefab,
                    prefab.click_selectable, prefab.targetable,
                    prefab.select_aim_height,
                );

                // Spawn trunk GLB as a child entity if defined.
                if let Some(trunk_key) = &foliage_def.trunk {
                    if let Some(catalog_entry) = params.asset_catalog.0.models.get(trunk_key) {
                        let trunk = spawn_prefab_instance(
                            &mut commands,
                            &asset_server,
                            &model_spawner,
                            &merged_fixes.0,
                            &params.project_root.0,
                            prefab,
                            catalog_entry.path.clone(),
                            Transform::IDENTITY,
                            trunk_key,
                            &Default::default(),
                            item_catalog,
                        );
                        commands.entity(root).add_child(trunk);
                    } else {
                        load_errors.push(format!(
                            "entity '{}': foliage trunk key '{}' not found in asset catalog, trunk skipped",
                            entity_def.id, trunk_key
                        ));
                    }
                }
                continue;
            }

            if prefab.kind == PrefabKind::Primitive {
                // ── Primitive player: fold into the same `player_configs` flow the GLB
                // collector uses, via `assemble_player_config` — removes the old single-
                // primitive-player structural cap (see
                // `planning/features/player_model_source_unification.md`). Only for the
                // non-terrain case in v1; terrain-deferred primitive-player spawn is a distinct,
                // deferred resource-architecture problem (v3), not a v1 regression — a primitive
                // player in a terrain scene simply doesn't spawn yet, with a clear warning
                // instead of the silent "spawns immediately regardless of terrain" behavior this
                // path had before (untested territory, not a v1 regression: terrain+primitive-
                // player was never validated to work correctly to begin with).
                if is_player {
                    if scene.terrain.is_some() {
                        warn!(
                            "entity '{}': primitive-shaped player prefabs in a scene with \
                             `terrain:` set aren't supported yet (v3 of \
                             player_model_source_unification.md) — entity skipped. Use a GLB \
                             (Actor-kind) player prefab in terrain scenes for now.",
                            entity_def.id
                        );
                        continue;
                    }
                    player_configs.push(assemble_player_config(
                        prefab,
                        &entity_def.prefab,
                        &entity_def.id,
                        None,
                        (translation.x, translation.y, translation.z),
                        show_player_nameplate,
                        entity_def.seat,
                    ));
                    continue;
                }

                // ── Composite prefab: non-empty `children` list ───────────────────────────
                if !prefab.children.is_empty() {
                    // LevelEntity is attached by tag_spawned_entity below (sole owner).
                    let parent = commands.spawn((
                        Name::new(entity_def.id.clone()),
                        transform,
                        Visibility::default(),
                    )).id();
                    {
                        let mut ctx = ChildSpawnCtx {
                            meshes:    &mut mats.meshes,
                            standard:  &mut mats.standard,
                            built_mats: &mats.built.0,
                            custom_mats: &mats.custom,
                            primitive_default_color: project.primitive_default_color,
                            asset_server:  &asset_server,
                            model_spawner: &model_spawner,
                            fixes: &merged_fixes.0,
                            asset_catalog,
                            project_root,
                            item_catalog,
                        };
                        spawn_primitive_children(
                            &mut commands, parent, &prefab.children,
                            prefab_catalog, &mut ctx,
                            &mut load_errors, &entity_def.id, 0, &mut HashSet::new(), // det: lookup-only
                            transform,
                        );
                    }

                    // Register composite entities in the spawn registry so that
                    // Action::Despawn can locate them by id — same as single-mesh entities.
                    tag_spawned_entity(
                        &mut commands.entity(parent), &mut spawn_registry,
                        &entity_def.id, &entity_def.prefab,
                        prefab.click_selectable, prefab.targetable,
                        prefab.select_aim_height,
                    );

                    // ── NPC agent ────────────────────────────────────────────────────────
                    // Composite prefabs with an `npc` config get a dynamic physics body
                    // and an NpcAgent component so the behaviour system can drive them.
                    if let Some(npc_def) = &prefab.components.npc {
                        let p = prefab.primitive.as_ref().cloned().unwrap_or_default();
                        let cap_radius = p.radius.unwrap_or(0.4);
                        let npc_height = p.height.unwrap_or(1.8);
                        let cap_half = (npc_height / 2.0 - cap_radius).max(0.0);
                        let body_y = cap_half + cap_radius;

                        let waypoints: Vec<Vec3> = npc_def.patrol_waypoints.iter()
                            .map(|(x, y, z)| translation + Vec3::new(*x, *y, *z))
                            .collect();

                        let fov_cos = npc_def.fov_degrees
                            .map(|deg| (deg.to_radians() / 2.0).cos())
                            .unwrap_or(-1.0);

                        let initial_state = if waypoints.is_empty() {
                            NpcState::Idle
                        } else {
                            NpcState::Patrol
                        };

                        commands.entity(parent).insert((
                            NpcAgent {
                                npc_id: entity_def.id.clone(),
                                faction: npc_def.faction.clone(),
                                on_player_near: npc_def.on_player_near.clone(),
                                detection_radius: npc_def.detection_radius,
                                chase_radius: npc_def.chase_radius,
                                fov_cos,
                                requires_los: npc_def.requires_los,
                                approach_distance: npc_def.approach_distance,
                                patrol_speed: npc_def.patrol_speed,
                                chase_speed: npc_def.chase_speed,
                                waypoints,
                                current_waypoint: 0,
                                state: initial_state,
                                target: None,
                                state_timer: 0.0,
                                origin: translation,
                                eye_height: npc_def.eye_height,
                                alerted_duration: npc_def.alerted_duration,
                                drag: npc_def.drag,
                                waypoint_reach_radius:    npc_def.waypoint_reach_radius,
                                waypoint_wait_secs:       npc_def.waypoint_wait_secs,
                                waypoint_wait_timer:      0.0,
                                interact_leave_factor:    npc_def.interact_leave_factor,
                                home_arrival_radius:      npc_def.home_arrival_radius,
                                investigate_timeout_secs: npc_def.investigate_timeout_secs,
                                last_known_attacker_pos:  None,
                                investigate_timer:        0.0,
                            },
                            RigidBody::Dynamic,
                            Collider::compound(vec![(
                                Vec3::new(0.0, body_y, 0.0),
                                Quat::IDENTITY,
                                Collider::capsule_y(cap_half, cap_radius),
                            )]),
                            LockedAxes::ROTATION_LOCKED,
                            Damping { linear_damping: npc_def.linear_damping, angular_damping: npc_def.angular_damping },
                            Velocity::default(),
                            Friction { coefficient: 0.0, combine_rule: CoefficientCombineRule::Min },
                        ));
                    }

                    // Capability features (behavior, interactable, dialogue, inventory,
                    // stat_templates, trigger_zone) — consolidated via helper to stay in sync
                    // with the single-mesh branch and GLB spawn_prefab_instance path.
                    attach_prefab_features(
                        &mut commands, parent, prefab,
                        params.project_root.0.as_str(), &asset_server,
                        &entity_def.id, &entity_def.stat_overrides, &entity_def.prefab,
                        item_catalog,
                    );

                    // Motion: continuous rotation and/or vertical bob on the root entity.
                    // Children inherit the transform via Bevy's hierarchy, so the whole
                    // composite moves together.
                    if let Some(motion_def) = &prefab.motion {
                        let rotate = motion_def.rotate
                            .map(|(x, y, z)| Vec3::new(x, y, z))
                            .unwrap_or(Vec3::ZERO);
                        commands.entity(parent).insert(Motion {
                            rotate,
                            bob: motion_def.bob,
                            bob_origin_y: Some(translation.y),
                        });
                    }

                    if let Some(label_def) = &entity_def.label {
                        pending_labels.push((parent, label_def.clone()));
                    }

                    if let Some(sl) = &prefab.stat_label {
                        let resolved_key = sl.stat_key.replace("{self}", &entity_def.id);
                        pending_stat_labels.push((parent, resolved_key, sl.clone()));
                    }

                    if let Some(wb) = &prefab.world_stat_bar {
                        let resolved_key = wb.stat_key.replace("{self}", &entity_def.id);
                        pending_world_bars.push((parent, resolved_key, wb.clone()));
                    }

                    if should_insert_nameplate(prefab.nameplate, scene.show_nameplates) {
                        let display_name = prefab.display_name.clone().unwrap_or_else(|| entity_def.prefab.clone());
                        commands.entity(parent).insert(crate::capabilities::nameplate::NameplateTag {
                            display_name,
                            prefab_override: prefab.nameplate,
                        });
                    }

                    continue;
                }

                // ── Single primitive mesh ─────────────────────────────────────────────────
                let p = prefab.primitive.as_ref().cloned().unwrap_or_default();
                let prim_shape = prefab.shape.as_ref().unwrap();
                let mesh_handle = mats.meshes.add(build_primitive_mesh(prim_shape, &p));
                let built_mat = prefab.material.as_ref()
                    .and_then(|key| mats.built.0.get(key));

                let spawned = match built_mat {
                            Some(crate::runtime::material_factory::BuiltMaterialHandle::Standard(h)) => {
                                commands.spawn((
                                    Name::new(entity_def.id.clone()),
                                    Mesh3d(mesh_handle),
                                    MeshMaterial3d(h.clone()),
                                    transform,
                                    LevelEntity,
                                )).id()
                            }
                            Some(crate::runtime::material_factory::BuiltMaterialHandle::Terrain(h)) => {
                                commands.spawn((
                                    Name::new(entity_def.id.clone()),
                                    Mesh3d(mesh_handle),
                                    MeshMaterial3d(h.clone()),
                                    transform,
                                    LevelEntity,
                                )).id()
                            }
                            Some(crate::runtime::material_factory::BuiltMaterialHandle::Custom(h)) => {
                                commands.spawn((
                                    Name::new(entity_def.id.clone()),
                                    Mesh3d(mesh_handle),
                                    MeshMaterial3d(h.clone()),
                                    transform,
                                    LevelEntity,
                                )).id()
                            }
                            None => {
                                let mat_handle = mats.standard.add(
                                    primitive_material(&p, project.primitive_default_color)
                                );
                                commands.spawn((
                                    Name::new(entity_def.id.clone()),
                                    Mesh3d(mesh_handle),
                                    MeshMaterial3d(mat_handle),
                                    transform,
                                    LevelEntity,
                                )).id()
                            }
                        };

                        // Unlit custom materials are outside the lighting system — they must
                        // not cast shadows either, since shadow maps are a lighting concept.
                        if let Some(crate::runtime::material_factory::BuiltMaterialHandle::Custom(h)) = built_mat {
                            if mats.custom.get(h).map(|m| m.unlit).unwrap_or(false) {
                                commands.entity(spawned).insert(bevy::light::NotShadowCaster);
                            }
                        }

                        // Sensor takes precedence; otherwise check for static physics collider.
                        if p.sensor {
                            if let Some(collider) = build_primitive_collider(prim_shape, &p) {
                                commands.entity(spawned).insert((Sensor, collider, ActiveEvents::COLLISION_EVENTS));
                            } else {
                                load_errors.push(format!(
                                    "entity '{}': sensor: true on shape '{:?}' — no collider builder, sensor skipped",
                                    entity_def.id, prim_shape
                                ));
                            }
                        } else if p.physics {
                            if let Some(collider) = build_primitive_collider(prim_shape, &p) {
                                commands.entity(spawned).insert((RigidBody::Fixed, collider));
                            } else {
                                load_errors.push(format!(
                                    "entity '{}': physics: true on shape '{:?}' — no collider builder, physics skipped",
                                    entity_def.id, prim_shape
                                ));
                            }
                        }

                        // Standard metadata (SpawnId/PrefabKey/LevelEntity/registry + markers)
                        // via the shared helper so this path can't drift from the others.
                        tag_spawned_entity(
                            &mut commands.entity(spawned), &mut spawn_registry,
                            &entity_def.id, &entity_def.prefab,
                            prefab.click_selectable, prefab.targetable,
                            prefab.select_aim_height,
                        );

                        // Collectable marker: collision triggers GameEvent into the rules pipeline.
                        // What happens on collection (Despawn, PlaySound, IncrementVariable, etc.)
                        // is defined in state_machine.ron — not hardcoded here.
                        if prefab.components.tags.contains(&TAG_COLLECTABLE.to_string()) {
                            commands.entity(spawned).insert(Collectable);
                        }
                        // Motion: continuous world-space rotation and/or vertical bob.
                        if let Some(motion_def) = &prefab.motion {
                            let rotate = motion_def.rotate
                                .map(|(x, y, z)| Vec3::new(x, y, z))
                                .unwrap_or(Vec3::ZERO);
                            commands.entity(spawned).insert(Motion {
                                rotate,
                                bob: motion_def.bob,
                                bob_origin_y: Some(translation.y),
                            });
                        }

                        // ── NPC agent (single-mesh variant) ──────────────────────────────────
                        // Applies to single-mesh primitives that carry an `npc` config.
                        // (Composite NPC prefabs — those with `children` — are handled above.)
                        if let Some(npc_def) = &prefab.components.npc {
                            let cap_radius = p.radius.unwrap_or(0.4);
                            let npc_height = p.height.unwrap_or(1.8);
                            let cap_half = (npc_height / 2.0 - cap_radius).max(0.0);
                            let body_y = cap_half + cap_radius;

                            let waypoints: Vec<Vec3> = npc_def.patrol_waypoints.iter()
                                .map(|(x, y, z)| translation + Vec3::new(*x, *y, *z))
                                .collect();

                            let fov_cos = npc_def.fov_degrees
                                .map(|deg| (deg.to_radians() / 2.0).cos())
                                .unwrap_or(-1.0);

                            let initial_state = if waypoints.is_empty() {
                                NpcState::Idle
                            } else {
                                NpcState::Patrol
                            };

                            commands.entity(spawned).insert((
                                NpcAgent {
                                    npc_id: entity_def.id.clone(),
                                    faction: npc_def.faction.clone(),
                                    on_player_near: npc_def.on_player_near.clone(),
                                    detection_radius: npc_def.detection_radius,
                                    chase_radius: npc_def.chase_radius,
                                    fov_cos,
                                    requires_los: npc_def.requires_los,
                                    approach_distance: npc_def.approach_distance,
                                    patrol_speed: npc_def.patrol_speed,
                                    chase_speed: npc_def.chase_speed,
                                    waypoints,
                                    current_waypoint: 0,
                                    state: initial_state,
                                    target: None,
                                    state_timer: 0.0,
                                    origin: translation,
                                    eye_height: npc_def.eye_height,
                                    alerted_duration: npc_def.alerted_duration,
                                    drag: npc_def.drag,
                                    waypoint_reach_radius:    npc_def.waypoint_reach_radius,
                                    waypoint_wait_secs:       npc_def.waypoint_wait_secs,
                                    waypoint_wait_timer:      0.0,
                                    interact_leave_factor:    npc_def.interact_leave_factor,
                                    home_arrival_radius:      npc_def.home_arrival_radius,
                                    investigate_timeout_secs: npc_def.investigate_timeout_secs,
                                    last_known_attacker_pos:  None,
                                    investigate_timer:        0.0,
                                },
                                RigidBody::Dynamic,
                                Collider::compound(vec![(
                                    Vec3::new(0.0, body_y, 0.0),
                                    Quat::IDENTITY,
                                    Collider::capsule_y(cap_half, cap_radius),
                                )]),
                                LockedAxes::ROTATION_LOCKED,
                                Damping { linear_damping: npc_def.linear_damping, angular_damping: npc_def.angular_damping },
                                Velocity::default(),
                                Friction { coefficient: 0.0, combine_rule: CoefficientCombineRule::Min },
                            ));
                        }

                        // Capability features (behavior, interactable, dialogue, inventory,
                        // stat_templates, trigger_zone) — consolidated via helper to stay in sync
                        // with the composite branch and GLB spawn_prefab_instance path.
                        attach_prefab_features(
                            &mut commands, spawned, prefab,
                            params.project_root.0.as_str(), &asset_server,
                            &entity_def.id, &entity_def.stat_overrides, &entity_def.prefab,
                            item_catalog,
                        );

                        if let Some(label_def) = &entity_def.label {
                            pending_labels.push((spawned, label_def.clone()));
                        }

                        if let Some(sl) = &prefab.stat_label {
                            let resolved_key = sl.stat_key.replace("{self}", &entity_def.id);
                            pending_stat_labels.push((spawned, resolved_key, sl.clone()));
                        }

                        if let Some(wb) = &prefab.world_stat_bar {
                            let resolved_key = wb.stat_key.replace("{self}", &entity_def.id);
                            pending_world_bars.push((spawned, resolved_key, wb.clone()));
                        }

                        if should_insert_nameplate(prefab.nameplate, scene.show_nameplates) {
                            let display_name = prefab.display_name.clone().unwrap_or_else(|| entity_def.prefab.clone());
                            commands.entity(spawned).insert(crate::capabilities::nameplate::NameplateTag {
                                display_name,
                                prefab_override: prefab.nameplate,
                            });
                        }

                continue;
            }

            let model_path = if let Some(catalog_entry) =
                params.asset_catalog.0.models.get(&prefab.model)
            {
                catalog_entry.path.clone()
            } else {
                load_errors.push(format!(
                    "entity '{}': model key '{}' not found in asset catalog, entity skipped",
                    entity_def.id, prefab.model
                ));
                continue;
            };

            if is_player {
                player_configs.push(assemble_player_config(
                    prefab,
                    &entity_def.prefab,
                    &entity_def.id,
                    Some(model_path),
                    (translation.x, translation.y, translation.z),
                    show_player_nameplate,
                    entity_def.seat,
                ));
            } else {
                let parent = spawn_prefab_instance(
                    &mut commands,
                    &asset_server,
                    &model_spawner,
                    &merged_fixes.0,
                    &params.project_root.0,
                    prefab,
                    model_path,
                    transform,
                    &entity_def.id,
                    &entity_def.stat_overrides,
                    item_catalog,
                );
                tag_spawned_entity(
                    &mut commands.entity(parent), &mut spawn_registry,
                    &entity_def.id, &entity_def.prefab,
                    prefab.click_selectable, prefab.targetable,
                    prefab.select_aim_height,
                );
                if let Some(label_def) = &entity_def.label {
                    pending_labels.push((parent, label_def.clone()));
                }

                if let Some(sl) = &prefab.stat_label {
                    let resolved_key = sl.stat_key.replace("{self}", &entity_def.id);
                    pending_stat_labels.push((parent, resolved_key, sl.clone()));
                }

                if let Some(wb) = &prefab.world_stat_bar {
                    let resolved_key = wb.stat_key.replace("{self}", &entity_def.id);
                    pending_world_bars.push((parent, resolved_key, wb.clone()));
                }

                if should_insert_nameplate(prefab.nameplate, scene.show_nameplates) {
                    let display_name = prefab.display_name.clone().unwrap_or_else(|| entity_def.prefab.clone());
                    commands.entity(parent).insert(crate::capabilities::nameplate::NameplateTag {
                        display_name,
                        prefab_override: prefab.nameplate,
                    });
                }

            }
        }

        let tonemapping = scene.tonemapping.to_bevy();
        commands.insert_resource(crate::runtime::scene_manager::ActiveTonemapping(tonemapping));
        commands.insert_resource(crate::runtime::scene_manager::LoadedLabelDepthScale(scene.label_depth_scale.clone()));

        // The scene's co-op camera layout (`screen_layout:`), built once here and handed to
        // `spawn_players_and_camera` (or parked in `PendingPlayerConfig` for a terrain scene).
        let camera_layout = super::SceneCameraLayout::from_scene(scene.screen_layout.as_ref());

        // Captured before `player_configs` is potentially moved into `PendingPlayerConfig`
        // below (terrain-delayed spawn path) — used later by the stat label / world stat bar
        // spawn loops to gate `WorldLabelRank` duplication on the scene actually being
        // split-screen (see `planning/features/split_screen_camera_followups.md` Phase 4).
        // Mirrors `spawn_players_and_camera`'s own activation check (`entities.len() < 2`
        // short-circuits to a single fallback camera regardless of `split`) — a lone player
        // in a scene that happens to carry `screen_layout: Split(..)` (e.g. copy-pasted from a
        // co-op scene) must not trigger 4-way rank duplication when the engine only ever renders
        // one full-window camera for it.
        // A flycam entity elsewhere in this scene takes camera priority over any player-owned
        // camera (spectator mode, `planning/features/flycam_scene_conflicts.md`) — a split-screen
        // scene combined with a flycam never actually spawns split cameras, so `is_split_screen`
        // must not report `true` in that case (it gates `WorldLabelRank`/stat-widget duplication
        // below, which would otherwise duplicate entities that can never display).
        let has_flycam = flycam_start.is_some();
        let is_split_screen = !has_flycam
            && player_configs.len() >= 2
            && camera_layout.split().is_some();

        // Decide every player's seat now, once (`PlayerSlots`): explicit `seat:` values first, then seatless players take the lowest free seats. Immediate
        // and terrain-deferred players alike reserve here, before any of them spawns. Then ONE sort by seat, so everything downstream (the viewport order,
        // the camera tuning source `first`, the `Single` target, the terrain-deferred `PendingPlayerConfig`s) follows seat order, never `entities:` order.
        {
            let requested: Vec<Option<u32>> = player_configs.iter().map(|pc| pc.requested_seat.map(|s| s.index())).collect();
            let assigned = params.replace.player_slots.reserve_scene(&requested, scene.terrain.is_some());
            for ((pc, (slot, how)), requested) in player_configs.iter_mut().zip(assigned).zip(requested) {
                if let Some(msg) = crate::capabilities::player::seat_assignment_message(&format!("player '{}'", pc.spawn_id), requested, slot, how) {
                    warn!("{msg}");
                }
                if super::seat_inputs::seat_player(pc, slot, super::seat_inputs::SeatFill::Placed, &params.seat_inputs) {
                    warn!("{}", super::seat_inputs::unconfigured_seat_message(&format!("player '{}'", pc.spawn_id), slot));
                }
            }
            player_configs.sort_by_key(|pc| pc.slot);
        }

        // The open seats (`seats:`), resolved here once for this Replace load. A **local value** first: it goes to the two readers below, and only then
        // into the resource (`commands.insert_resource` is deferred, so reading `OpenSeats` inside this system would give the previous scene's list).
        let placed_slots: Vec<u32> = player_configs.iter().map(|p| p.slot).collect();
        let (open_seats, open_seat_warnings) = super::open_seats::resolve_open_seats(scene, &placed_slots, prefab_catalog, asset_catalog);
        for msg in open_seat_warnings {
            warn!("{msg}");
        }
        for msg in action_bar_seat_warnings(scene, &placed_slots, &open_seats) {
            warn!("{msg}");
        }
        warn_missing_player_stat_templates(scene, &player_configs);
        warn_gamepad_key_on_keyboard_seat(scene, &player_configs);
        warn_duplicate_controller(scene, &player_configs);
        warn_missing_stat_widget_templates(scene, prefab_catalog);
        warn_label_depth_scale_min_scale_out_of_range(scene);
        warn_label_depth_scale_reference_distance(scene, &player_configs, &open_seats, prefab_catalog, has_flycam);
        commands.insert_resource(open_seats);
        warn_missing_interactable_item_key(scene, prefab_catalog, item_catalog);

        // Flycam spawns unconditionally and immediately, ahead of the player/spawn-points/default
        // dispatch below — it has no terrain dependency (a plain Transform + Camera3d spawn) and,
        // per `planning/features/flycam_scene_conflicts.md`, takes priority over any player-owned
        // camera when both are present (the player still spawns and plays normally, just without
        // its own camera — see `SuppressPlayerCameras` below).
        if let Some((fc_transform, mode)) = flycam_start {
            // Extract initial yaw/pitch from the spawn transform so the camera
            // starts oriented correctly and the first mouse move causes no jump.
            let (yaw, pitch, _) = fc_transform.rotation.to_euler(EulerRot::YXZ);
            // Spawn with yaw and pitch only. The authored rotation is built with `EulerRot::XYZ`, so a combined
            // yaw + pitch (e.g. `(-30, 45, 0)`) carries a roll that `FlycamState` cannot represent. In live play
            // `fly_camera_system` rewrites the rotation from yaw/pitch on the first frame and the roll vanishes,
            // but a held clock (`?static=1`, a pause) skips that write and the camera would stay tilted.
            let fc_transform = Transform { rotation: Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0), ..fc_transform };
            let fc_def = match mode {
                crate::schema::camera::CameraModeDef::Flycam(fc) => fc,
                other => {
                    warn!(
                        "flycam-tagged entity: camera_mode {:?} has no defined behavior for a \
                         standalone flycam-tagged prefab (it has no player target) — falling \
                         back to Flycam defaults. Only `camera_mode: Flycam(...)` (or the legacy \
                         `flycam:` field) is supported here.",
                        other
                    );
                    crate::schema::catalog::FlyCamDef::default()
                }
            };
            info!(
                "Spawning Flycam at ({:.1}, {:.1}, {:.1})",
                fc_transform.translation.x,
                fc_transform.translation.y,
                fc_transform.translation.z,
            );
            commands.spawn((
                Name::new("Flycam"),
                Camera3d::default(),
                tonemapping,
                fc_transform,
                LevelEntity,
                {
                    use crate::schema::player::InputMap;
                    use crate::capabilities::flycam::parse_flycam_look_button;
                    let (look_lmb, look_rmb) = parse_flycam_look_button(&fc_def.look_button);
                    crate::capabilities::camera::ActiveCameraMode::Flycam(crate::capabilities::camera::FlycamState {
                        speed: fc_def.speed,
                        fast_speed: fc_def.fast_speed,
                        sensitivity: fc_def.sensitivity,
                        pitch,
                        yaw,
                        key_forward:  InputMap::parse_key(&fc_def.forward).unwrap_or(KeyCode::KeyW),
                        key_backward: InputMap::parse_key(&fc_def.backward).unwrap_or(KeyCode::KeyS),
                        key_left:     InputMap::parse_key(&fc_def.left).unwrap_or(KeyCode::KeyA),
                        key_right:    InputMap::parse_key(&fc_def.right).unwrap_or(KeyCode::KeyD),
                        key_up:       InputMap::parse_key(&fc_def.up).unwrap_or(KeyCode::Space),
                        key_down:     InputMap::parse_key(&fc_def.down).unwrap_or(KeyCode::KeyQ),
                        look_lmb,
                        look_rmb,
                    })
                },
                crate::capabilities::camera::FlycamCameraMode,
                crate::capabilities::camera::CameraTargets::default(),
                // Without this, Action::SetCameraMode's `all_cameras` query (which requires
                // &AuthoredCameraMode) can never see this camera — seat: None would
                // silently skip it with zero warning (found in camera_modes.md v2's
                // post-implementation review; every other camera-spawn site already has this).
                crate::capabilities::camera::AuthoredCameraMode(
                    crate::schema::camera::CameraModeDef::Flycam(fc_def.clone()),
                ),
            ));

            if !player_configs.is_empty() {
                warn!(
                    "Scene has both a `tags: [\"player\"]` entity and a `tags: [\"flycam\"]` \
                     entity — flycam takes priority; the player spawns and plays normally but \
                     gets no camera of its own. This is supported (spectator mode) — remove the \
                     flycam entity if you wanted the player's own camera."
                );
                // `len() >= 2` guard mirrors `is_split_screen` above: a lone player in a scene
                // that carries `screen_layout: Split(..)`/`Shared(..)` (e.g. copy-pasted from a
                // co-op scene) never actually reaches split/party — `spawn_players_and_camera`'s
                // own `entities.len() < 2` branch would give it a single Orbit camera regardless of
                // a flycam. Without this guard, the warning falsely claims removing the flycam
                // "restores split-screen" when it would just produce a single-camera fallback.
                if player_configs.len() >= 2
                    && (camera_layout.split().is_some() || camera_layout.party().is_some())
                {
                    warn!(
                        "Scene has `screen_layout: Split(..)`/`Shared(..)`, but a \
                         `tags: [\"flycam\"]` entity is also present — that layout is ignored \
                         entirely, split-screen is fully suppressed rather than downgraded to a \
                         single camera. Remove the flycam entity to restore split-screen."
                    );
                }
            }
        }

        commands.insert_resource(crate::runtime::scene_manager::SuppressPlayerCameras(has_flycam));

        // Spawn player(s) (delayed if terrain present), or a fallback camera when there's no
        // flycam to fall back to. GLB and primitive players share this one path —
        // `spawn_players_and_camera` dispatches body construction per player via
        // `PlayerConfig.model_source`. See `planning/features/player_model_source_unification.md`.
        if !player_configs.is_empty() {
            if scene.terrain.is_some() {
                info!("Terrain detected. Delaying player spawn...");
                commands.spawn((
                    crate::runtime::scene_manager::PendingPlayerConfig(player_configs, camera_layout),
                    crate::runtime::scene_manager::PendingTonemapping(tonemapping),
                    LevelEntity,
                ));
            } else {
                // Built unconditionally (cheap borrows) even if every player in this scene is
                // GLB — only actually read by `spawn_player_entity_core`'s `Primitive` arm.
                let mut primitive_ctx = super::entity_spawner::PrimitivePlayerCtx {
                    child_ctx: ChildSpawnCtx {
                        meshes:    &mut mats.meshes,
                        standard:  &mut mats.standard,
                        built_mats: &mats.built.0,
                        custom_mats: &mats.custom,
                        primitive_default_color: project.primitive_default_color,
                        asset_server:  &asset_server,
                        model_spawner: &model_spawner,
                        fixes: &merged_fixes.0,
                        asset_catalog,
                        project_root,
                        item_catalog,
                    },
                    prefab_catalog,
                    load_errors: &mut load_errors,
                };
                super::entity_spawner::spawn_players_and_camera(
                    &mut commands,
                    &asset_server,
                    &merged_fixes.0,
                    &model_spawner,
                    &player_configs,
                    &camera_layout,
                    &params.project_root.0,
                    tonemapping,
                    &mut spawn_registry,
                    dyn_stat_ui_queue,
                    Some(&mut primitive_ctx),
                    if has_flycam {
                        crate::runtime::scene_manager::CameraSpawnMode::Suppressed
                    } else {
                        crate::runtime::scene_manager::CameraSpawnMode::Spawn
                    },
                );
            }
        } else if !has_flycam && !scene.spawn_points.is_empty() {
            // Spawn points exist → the FSM will spawn the player (and orbit camera).
            // Do not create a redundant fallback camera that would waste GPU time.
            info!("No direct player entity but spawn_points present — skipping fallback camera; expecting FSM to spawn player.");
        } else if !has_flycam {
            info!("No player entity in v2 scene, spawning default camera...");
            commands.spawn((
                Name::new("Default Camera"),
                Camera3d::default(),
                tonemapping,
                Transform::from_xyz(0.0, 5.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
                LevelEntity,
            ));
        }

        // Moved below the player-spawn block above (was previously logged before
        // `spawn_players_and_camera` ran, so any errors that call added via `primitive_ctx`'s
        // `load_errors` — e.g. an unresolvable nested prefab in a primitive player's `children:`
        // — were silently dropped; found during `player_model_source_unification.md` v2 review).
        if !load_errors.is_empty() {
            error!(
                "Scene '{}' — {} problem(s) found during load:\n  - {}",
                scene.name,
                load_errors.len(),
                load_errors.join("\n  - ")
            );
        }

        // Spawn Terrain
        if let Some(terrain_v2) = &scene.terrain {
            info!("Spawning V2 Terrain...");
            commands.spawn((Name::new("Terrain"), LevelEntity, terrain_v2.clone()));
        }

        // Spawn world-label annotations (fixed positions).
        //
        // Spawns one rank-0 primary plus rank 1..MAX_SPLIT_PLAYERS sibling entities, all
        // identical, differing only by `WorldLabelRank`. `world_label_screen_pos_system`
        // binds each rank to a different priority in its deterministic active-camera
        // ordering, so a label simultaneously visible in 2+ active split viewports at once
        // (e.g. two players standing near the same portal in a fixed or grid split scene)
        // shows in every viewport that can see it, not just the highest-priority one. Ranks
        // with no qualifying camera this frame simply stay hidden — see
        // `planning/features/world_label_split_screen_positioning.md`.
        for label in &scene.world_labels {
            let (r, g, b, a) = label.color;
            let depth_scale = resolve_label_depth_scale(scene.label_depth_scale.as_ref(), label.depth_scale);
            for rank in 0..MAX_SPLIT_PLAYERS {
                let mut label_entity = commands.spawn((
                    Name::new(format!("WorldLabel: {} (rank {})", label.id, rank)),
                    Text2d::new(label.text.clone()),
                    TextFont { font_size: label.font_size, ..default() },
                    TextColor(Color::srgba(r, g, b, a)),
                    Transform::from_xyz(0.0, 0.0, 1.0),
                    WorldLabel {
                        world_pos: Vec3::from(label.translation),
                        tracked_entity: None,
                        offset: Vec3::ZERO,
                        base_font_size: label.font_size,
                        depth_scale,
                        screen_offset: Vec2::ZERO,
                    },
                    LevelEntity,
                ));
                if rank > 0 {
                    // Hidden until world_label_screen_pos_system's first tick confirms a
                    // qualifying camera exists for this rank — otherwise this sibling would
                    // render for one frame at its default Transform (screen center),
                    // flashing a stack of duplicate labels before its real position resolves.
                    label_entity.insert((WorldLabelRank(rank as u8), Visibility::Hidden));
                }
            }
        }

        // Spawn per-entity labels collected during the entity loop above (e.g. portal
        // room-name labels authored via a scene entity's `label:` field). Same rank-duplication
        // rationale as the `world_labels:` loop above — one rank-0 primary plus rank
        // 1..MAX_SPLIT_PLAYERS sibling entities, so a label attached to an entity (like a
        // portal) simultaneously visible in 2+ active split viewports at once shows in every
        // one of them, not just the highest-priority camera. See
        // `planning/features/world_label_split_screen_positioning.md`.
        for (tracked, label_def) in pending_labels {
            let (r, g, b, a) = label_def.color;
            let depth_scale = resolve_label_depth_scale(scene.label_depth_scale.as_ref(), label_def.depth_scale);
            for rank in 0..MAX_SPLIT_PLAYERS {
                let mut label_entity = commands.spawn((
                    Name::new(format!("EntityLabel: {} (rank {})", label_def.text, rank)),
                    Text2d::new(label_def.text.clone()),
                    TextFont { font_size: label_def.font_size, ..default() },
                    TextColor(Color::srgba(r, g, b, a)),
                    Transform::from_xyz(0.0, 0.0, 1.0),
                    WorldLabel {
                        world_pos: Vec3::ZERO,
                        tracked_entity: Some(tracked),
                        offset: Vec3::from(label_def.offset),
                        base_font_size: label_def.font_size,
                        depth_scale,
                        screen_offset: Vec2::ZERO,
                    },
                    LevelEntity,
                ));
                if rank > 0 {
                    label_entity.insert((WorldLabelRank(rank as u8), Visibility::Hidden));
                }
            }
        }

        // Spawn floating stat labels from PrefabDef.stat_label.
        // Uses the same WorldLabel + Text2d infrastructure as entity labels, but with
        // a StatLabelMarker component so stat_label_update_system drives the text.
        //
        // Split-screen scenes duplicate one rank-0 primary plus rank 1..MAX_SPLIT_PLAYERS
        // sibling entities (same pattern as the world_labels/label loops above), so a stat
        // label simultaneously visible in 2+ active split viewports shows in every one of
        // them. Ordinary single-camera scenes get exactly 1 entity per label — no rank
        // overhead, pixel-identical to pre-Phase-4 behavior — since stat_label_update_system
        // rewrites every instance's `Text2d` each frame regardless of `Visibility`, unlike the
        // static world_labels/label text this pattern was first used for. See
        // `planning/features/split_screen_camera_followups.md` Phase 4.
        for (tracked, stat_key, sl) in pending_stat_labels {
            let depth_scale = resolve_label_depth_scale(scene.label_depth_scale.as_ref(), None);
            let ctx = StatWidgetSpawnCtx {
                meshes: &mut mats.meshes,
                color_materials: mats.color_materials.as_deref_mut(),
                depth_scale,
                is_split_screen,
                atlas_layouts: None,
                asset_server: None,
                asset_catalog: None,
            };
            spawn_stat_label_widget(&mut commands, tracked, &stat_key, &sl, &ctx);
        }

        // Spawn world-space stat bars from PrefabDef.world_stat_bar.
        // Dispatches on wb.style: Ascii → two Text2d entities; Pixel → anchor + 3 Mesh2d
        // children; Icon → anchor + N Sprite children. All three duplicate per split-screen
        // rank (see spawn_world_stat_bar_widget's doc comment).
        for (tracked, stat_key, wb) in pending_world_bars {
            let depth_scale = resolve_label_depth_scale(scene.label_depth_scale.as_ref(), None);
            let mut ctx = StatWidgetSpawnCtx {
                meshes: &mut mats.meshes,
                color_materials: mats.color_materials.as_deref_mut(),
                depth_scale,
                is_split_screen,
                atlas_layouts: mats.atlas_layouts.as_deref_mut(),
                asset_server: Some(&asset_server),
                asset_catalog: Some(asset_catalog),
            };
            spawn_world_stat_bar_widget(&mut commands, tracked, &stat_key, &wb, &mut ctx);
        }

        // Apply lighting
        apply_lighting_v2(&mut commands, scene, project, &asset_server, &mut mats.images);

        // Force all mesh pipelines to compile before the player interacts.
        // pipeline_warmup_system adds NoFrustumCulling for the first N frames so every
        // material pipeline compiles while meshes are "always visible", preventing
        // per-entity stalls as the camera moves and new objects enter the frustum.
        commands.insert_resource(PipelineWarmup(4));

        commands.insert_resource(crate::capabilities::particle_budget::ParticleBudget {
            max_count: scene.particle_budget.unwrap_or(2000),
        });

        // Resolve target indicator config from the decal catalog key.
        {
            use crate::runtime::scene_manager::{LoadedTargetIndicator, ResolvedTargetIndicator};
            let resolved = scene.target_indicator.as_ref().and_then(|def| {
                let Some(path) = params.asset_catalog.0.decals.get(&def.texture).cloned() else {
                    warn!(
                        "target_indicator: unknown decal key {:?} — indicator disabled for this scene",
                        def.texture
                    );
                    return None;
                };
                Some(ResolvedTargetIndicator {
                    texture_path: path,
                    radius: def.radius,
                    color: def.color,
                    offset_y: def.offset_y,
                    named_colors: def.named_colors.clone(),
                })
            });
            commands.insert_resource(LoadedTargetIndicator(resolved));
        }

        // Per-viewport target HUD readout config — no catalog lookup needed, just a direct clone.
        commands.insert_resource(crate::runtime::scene_manager::LoadedTargetHud(scene.target_hud.clone()));

        commands.insert_resource(crate::runtime::scene_manager::ActiveViewBox(scene.max_view_box));

        // Populate nameplate system config from the scene definition. The player's runtime
        // ToggleOwnNameplate preference is re-seeded here too — it does not persist across
        // scene transitions, matching player_enabled's own per-scene-authored behavior.
        commands.insert_resource(crate::capabilities::nameplate::PlayerNameplatePreference(show_player_nameplate));
        commands.insert_resource(crate::capabilities::nameplate::NameplateSceneConfig {
            enabled: scene.show_nameplates,
            player_enabled: show_player_nameplate,
            options: scene.nameplate_options.clone(),
        });

        // Reset inventory/container UI entity references so stale handles from previous scene don't linger.
        *params.inventory_ui = crate::capabilities::inventory::LoadedInventoryUi::default();
        *params.container_ui = crate::capabilities::inventory::LoadedContainerUi::default();

        next_state.set(AppState::InGame);
    } // end if !is_overlay

    // Spawn UI — always runs for both Replace and Overlay mode.
    // Pre-create RadarMaterial handles for any StatRadar elements so we can pass owned
    // handles into the with_children closures without borrowing `mats` inside them.
    let radar_handles: HashMap<String, Handle<RadarMaterial>> = walk_ui_nodes(&scene.ui) // det: lookup-only
        .filter_map(|el| {
            if let crate::schema::scene_v2::UiNodeDef::StatRadar(d) = el {
                let (fr, fg, fb, fa) = d.fill_color;
                let (or, og, ob, oa) = d.outline_color;
                let (gr, gg, gb, ga) = d.grid_color;
                let (br, bg_c, bb, ba) = d.background_color;
                let mat = RadarMaterial {
                    uniforms: RadarUniforms {
                        ratios_0: Vec4::ZERO,
                        ratios_1: Vec4::ZERO,
                        ratios_2: Vec4::ZERO,
                        // outline_width is authored in pixels; convert to UV fraction.
                        config: Vec4::new(d.stats.len().min(12) as f32, d.grid_steps as f32, d.outline_width / d.size.0.min(d.size.1).max(1.0), 0.0),
                        fill_color: Vec4::new(fr, fg, fb, fa),
                        outline_color: Vec4::new(or, og, ob, oa),
                        grid_color: Vec4::new(gr, gg, gb, ga),
                        background_color: Vec4::new(br, bg_c, bb, ba),
                    },
                };
                Some((d.id.clone(), mats.radar.add(mat)))
            } else {
                None
            }
        })
        .collect();

    // When loading an overlay, spawn a transparent full-screen backdrop first.
    // It sits at GlobalZIndex(100), above all base-scene UI (which has no GlobalZIndex → 0).
    // FocusPolicy::Block is required to actually stop base-scene buttons from being
    // clickable through the overlay — Node's FocusPolicy defaults to Pass, so
    // ui_focus_system would otherwise walk straight past this node regardless of
    // z-index or screen coverage (same root cause as the panel click-through bug
    // fixed via per-rect FocusPolicy::Block on panel roots). Interaction::default()
    // is required for that Block to be evaluated by the focus pass.
    // Tagged OverlayEntity so it despawns with UnloadOverlay automatically.
    if is_overlay {
        commands.spawn((
            Name::new("Overlay Backdrop"),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            GlobalZIndex(100),
            bevy::ui::FocusPolicy::Block,
            Interaction::default(),
            OverlayEntity,
        ));
    }

    // `default_focus`: the button that starts focused. Resolved against the scene's own `Button` / `IconButton` ids; an unknown id warns once here and
    // the focus falls back (remembered base button, then the top-left-most one).
    let default_focus_id = scene.default_focus.as_ref().and_then(|id| {
        let is_button = walk_ui_nodes(&scene.ui).any(|n| match n {
            UiNodeDef::Button(b) => &b.id == id,
            UiNodeDef::IconButton(b) => &b.id == id,
            _ => false,
        });
        if !is_button {
            warn!("scene {:?}: default_focus {:?} is not the id of a Button or IconButton of this scene; the focus falls back to the top-left-most button", scene.name, id);
        }
        is_button.then(|| id.clone())
    });

    if !scene.ui.is_empty() {
        if let Some(panel_def) = &scene.ui_panel {
            // Panel mode: full-screen flex root → centered panel box → column of elements.
            let mut root_cmd = commands.spawn((
                Name::new("UI Root"),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ));
            if is_overlay {
                root_cmd.insert(OverlayEntity);
                root_cmd.insert(GlobalZIndex(101));
            } else {
                root_cmd.insert(LevelEntity);
            }
            if let Some(id) = &default_focus_id {
                root_cmd.insert(crate::runtime::menu_focus::MenuDefaultFocus(id.clone()));
            }
            root_cmd.insert(crate::runtime::menu_focus::MenuNavigationMode(scene.menu_navigation));
            let (pr, pg, pb, pa) = panel_def.background_color;
            let padding = panel_def.padding;
            let gap = panel_def.gap;
            let panel_width = panel_def.width.map(Val::Px).unwrap_or(Val::Auto);
            let panel_height = panel_def.height.map(Val::Px).unwrap_or(Val::Auto);
            let ui_elements = scene.ui.clone();
            let mut menu_order = 0u32;
            root_cmd.with_children(|parent| {
                parent
                    .spawn((
                        Name::new("Panel"),
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            padding: UiRect::all(Val::Px(padding)),
                            row_gap: Val::Px(gap),
                            width: panel_width,
                            height: panel_height,
                            overflow: Overflow::clip(),
                            position_type: PositionType::Relative,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(pr, pg, pb, pa)),
                    ))
                    .with_children(|parent| {
                        for el in &ui_elements {
                            let node = build_child_node(el, false);
                            let mut ctx = UiSpawnCtx {
                                radar_handles: &radar_handles,
                                asset_server: &asset_server,
                                atlas_layouts: mats.atlas_layouts.as_deref_mut(),
                                asset_catalog: &params.asset_catalog.0,
                                item_catalog: params.loaded_item_catalog.0.as_ref(),
                                inventory_ui: &mut params.inventory_ui,
                                container_ui: &mut params.container_ui,
                                assignments: &params.bar_assignments,
                                bag_slots: params.player_inventory.max_slots,
                                depth: 1,
                                menu_layer: menu_layer(is_overlay),
                                menu_order,
                                quit_supported: params.quit_support.as_ref().map_or(true, |q| q.0),
                            };
                            spawn_ui_element_node(parent, el, node, &mut ctx);
                            menu_order = ctx.menu_order;
                        }
                    });
            });
        } else {
            // Absolute positioning mode.
            let mut root_cmd = commands.spawn((
                Name::new("UI Root"),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
            if is_overlay {
                root_cmd.insert(OverlayEntity);
                root_cmd.insert(GlobalZIndex(101));
            } else {
                root_cmd.insert(LevelEntity);
            }
            if let Some(id) = &default_focus_id {
                root_cmd.insert(crate::runtime::menu_focus::MenuDefaultFocus(id.clone()));
            }
            root_cmd.insert(crate::runtime::menu_focus::MenuNavigationMode(scene.menu_navigation));
            let mut menu_order = 0u32;
            root_cmd.with_children(|parent| {
                for el in &scene.ui {
                    let node = build_child_node(el, true);
                    let mut ctx = UiSpawnCtx {
                        radar_handles: &radar_handles,
                        asset_server: &asset_server,
                        atlas_layouts: mats.atlas_layouts.as_deref_mut(),
                        asset_catalog: &params.asset_catalog.0,
                        item_catalog: params.loaded_item_catalog.0.as_ref(),
                        inventory_ui: &mut params.inventory_ui,
                        container_ui: &mut params.container_ui,
                        assignments: &params.bar_assignments,
                        bag_slots: params.player_inventory.max_slots,
                        depth: 1,
                        menu_layer: menu_layer(is_overlay),
                        menu_order,
                        quit_supported: params.quit_support.as_ref().map_or(true, |q| q.0),
                    };
                    spawn_ui_element_node(parent, el, node, &mut ctx);
                    menu_order = ctx.menu_order;
                }
            });
        }
    }

    // Only emit Ready for full scene loads. Overlays must not overwrite debug.scene
    // (which tracks the active main scene) — otherwise the scene.unloading:<name>
    // event fires with the overlay's name instead of the main scene's name, breaking
    // rules like `scene.unloading:main → StopMusic`.
    if !is_overlay {
        // Stamp the UI and game streams where `Ready` is written: what is below the stamp is the old scene's, what follows is the new one's
        // (`scene_ready_order.rs`; the interpreters read `scene.ready` between the two).
        params.ready_watermark.stamp(&params.ui_messages, &params.game_messages);
        scene_events.write(SceneEvent::Ready(
            asset_server
                .get_path(&scene_handle.0)
                .map(|p| p.path().to_string_lossy().into_owned())
                .unwrap_or_default(),
        ));
    }
}

/// Warns when 2+ `ActionBar`s in the same scene share a resolved key across different bars.
/// The existing per-bar duplicate check (in the `UiNodeDef::ActionBar` spawn arm below) only
/// catches collisions within one bar's own slots. A cross-bar collision is worse than "the wrong
/// slot fires": `CooldownMap`/`PendingIntentActions`/`HandledIntentSlots` are keyed by the literal
/// `slot_key` string alone, scene-wide — so a `state_machine.ron` binding that handles one player's
/// intent on a colliding key silently suppresses the other player's pending slot too, via
/// `intent_slot_key()`/`HandledIntentSlots` in `action_substitution.rs`/`fsm_interpreter.rs`. Per-player action bars
/// (Phase 2 of `planning/features/per_player_split_screen_targeting.md`) are the first feature to
/// author 2+ `ActionBar`s in one scene, so this check has nothing to catch before that.
fn warn_cross_bar_duplicate_keys(scene: &GameSceneV2) {
    use crate::schema::scene_v2::UiNodeDef;
    // Keyed by positional bar index, not `bar.id` — `id` is documented "Unique identifier" but
    // nothing actually enforces that, and comparing by `id` would misclassify (or silently miss)
    // a real cross-bar collision if two bars happened to share an id (system-architect finding).
    let mut seen: HashMap<KeyCode, (usize, String, String)> = HashMap::new(); // resolved key -> (bar index, bar id, slot key) // det: lookup-only
    let mut bar_index = 0usize;
    for el in walk_ui_nodes(&scene.ui) {
        let UiNodeDef::ActionBar(bar) = el else { continue };
        for slot in &bar.slots {
            let Some(kc) = InputMap::parse_key(&slot.key) else { continue }; // unparseable keys are already warned per-bar
            match seen.get(&kc) {
                Some((prev_bar_index, prev_bar_id, prev_slot_key)) if *prev_bar_index != bar_index => {
                    warn!(
                        "Scene has 2+ ActionBars sharing key {:?}: bar '{}' slot '{}' and bar '{}' \
                         slot '{}'. The intent/cooldown pipeline is keyed by slot_key alone, \
                         scene-wide — a state_machine.ron rule handling one bar's intent on this key will \
                         also silently suppress the other bar's pending slot. Use disjoint slot \
                         keys across bars in the same scene.",
                        kc, prev_bar_id, prev_slot_key, bar.id, slot.key
                    );
                }
                _ => {
                    seen.insert(kc, (bar_index, bar.id.clone(), slot.key.clone()));
                }
            }
        }
        bar_index += 1;
    }
}

/// A scene that places players and has an `ActionBar` for a seat nobody sits in (and no open seat in `seats:` can fill): that bar never fires. A scene with
/// no placed player is skipped on purpose: its players come from `Action::Spawn`, which this load cannot see. Pure, so a test can read the texts.
pub(crate) fn action_bar_seat_warnings(scene: &GameSceneV2, placed_slots: &[u32], open_seats: &super::OpenSeats) -> Vec<String> {
    use crate::schema::scene_v2::UiNodeDef;
    let mut out = Vec::new();
    if placed_slots.is_empty() {
        return out;
    }
    for el in walk_ui_nodes(&scene.ui) {
        let UiNodeDef::ActionBar(bar) = el else { continue };
        let Some(seat) = bar.seat else { continue };
        let placed = placed_slots.contains(&seat.index());
        let joinable = open_seats.contains(seat.index());
        if !placed && !joinable {
            out.push(format!(
                "ActionBar '{}' is for seat {seat} (seat: \"{seat}\"), but nobody is in seat {seat} in this scene and no open seat in seats: can fill it, so this bar will not fire unless a Spawn puts a player there.",
                bar.id
            ));
        }
    }
    out
}

/// Warns when the **same player** has 2+ `gamepad_key`-bound slots resolving to the same
/// `GamepadButton`, across their own bar(s). A different failure mode than the keyboard check
/// above: the intent/cooldown pipeline is never keyed by `gamepad_key`, so there's no cross-bar
/// pipeline entanglement to warn about — the risk here is a same-player **double-fire** (one
/// physical button press activating two different slots for the same player). Keyed by
/// `(seat index, GamepadButton)` (no `seat:` counts as p1) — matching `owns_slot`'s and
/// `warn_missing_player_stat_templates`'s existing "no seat and p1 both mean the primary player"
/// normalization — so two *different* players' bars sharing a button name (expected: each has
/// their own physical pad) is correctly not flagged. See
/// `planning/features/gamepad_action_bar_slots.md`.
fn warn_same_player_gamepad_duplicate_slots(scene: &GameSceneV2) {
    use crate::schema::scene_v2::UiNodeDef;
    let mut seen: HashMap<(u32, GamepadButton), (String, String)> = HashMap::new(); // (player, button) -> (bar id, slot key) // det: lookup-only
    for el in walk_ui_nodes(&scene.ui) {
        let UiNodeDef::ActionBar(bar) = el else { continue };
        let owner_player = bar.seat.map_or(0, |s| s.index());
        for slot in &bar.slots {
            let Some(gk) = slot.gamepad_key.as_ref() else { continue };
            let Some(btn) = InputMap::parse_gamepad_button(gk) else { continue }; // unparseable gamepad_key is already warned per-slot
            match seen.get(&(owner_player, btn)) {
                Some((prev_bar_id, prev_slot_key)) => {
                    warn!(
                        "Seat {} has 2+ ActionBar slots bound to gamepad button {:?}: bar '{}' \
                         slot '{}' and bar '{}' slot '{}'. One press of this button would activate \
                         both slots for this player. Use disjoint gamepad_key bindings across this \
                         player's own bar(s) (a different player sharing this button name is fine \
                         — that's a different physical pad).",
                        crate::capabilities::player::PlayerSlot(owner_player).seat_name(), btn, prev_bar_id, prev_slot_key, bar.id, slot.key
                    );
                }
                None => {
                    seen.insert((owner_player, btn), (bar.id.clone(), slot.key.clone()));
                }
            }
        }
    }
}

/// `camera_modes:` registry entries (**v2**, `planning/features/camera_modes.md` "Named mode
/// registry" resolution) have two authoring mistakes that parse fine but are silently wrong at
/// runtime: a key literally named `"default"` (reserved — it's what `SetCameraMode(mode:
/// "default")` restores to, not a definable preset) and a `Party(...)` value (dead schema outside
/// the engine-internal split/party dispatch; no per-camera meaning under a `SetCameraMode` fired at
/// one camera). Mirrors the CLI-side checks in `ironhold_cli::commands::validate`.
fn warn_camera_modes_registry(scene: &GameSceneV2) {
    for (key, mode) in &scene.camera_modes {
        if key == "default" {
            warn!(
                "camera_modes: scene defines a preset named \"default\", which is a reserved key \
                 (SetCameraMode(mode: \"default\") always restores a camera's own scene-authored \
                 starting mode, never a designer-defined preset). This entry will never be reachable \
                 by that name — rename it."
            );
        }
        if matches!(mode, crate::schema::camera::CameraModeDef::Party(_)) {
            warn!(
                "camera_modes: preset \"{}\" is Party(...), which is not usable from this registry — \
                 Party has no per-camera meaning under a SetCameraMode fired at a single camera, and \
                 the engine's own split/party dispatch never reads camera_modes. This entry will be \
                 rejected if referenced by a SetCameraMode action.",
                key
            );
        }
    }
}

/// Design-time counterpart: `ironhold_cli validate`'s `label_depth_scale_min_scale_out_of_range`
/// hard error. `resolve_label_depth_scale` silently clamps any out-of-range `min_scale` to
/// `[0.0, 1.0]` at every consumer (see its doc comment) — this is the one-time scene-load signal
/// for the WASM-only designer who never runs `ironhold_cli validate`. A value `> 1.0` pins every
/// depth-scaled widget in this scene at that factor forever; a negative value is inert (never
/// binds against an already-non-negative ratio) rather than doing anything useful. See
/// `planning/features/label_depth_scale_validation.md`.
fn warn_label_depth_scale_min_scale_out_of_range(scene: &GameSceneV2) {
    let Some(cfg) = &scene.label_depth_scale else { return };
    let Some(min_scale) = cfg.min_scale else { return };
    if !min_scale.is_finite() {
        warn!(
            "label_depth_scale.min_scale in scene {:?} is {} (not a finite number) — clamped to \
             0.0 at runtime (no floor). Fix the authored value in the scene file.",
            scene.name, min_scale
        );
    } else if min_scale > 1.0 {
        warn!(
            "label_depth_scale.min_scale in scene {:?} is {} — outside [0.0, 1.0]. Without this \
             fix, every nameplate/stat label/bar in this scene would pin at {:.0}% size forever, \
             regardless of camera distance — the engine now clamps it to 1.0 (100%) instead. Fix \
             the authored value in the scene file.",
            scene.name, min_scale, min_scale * 100.0
        );
    } else if min_scale < 0.0 {
        warn!(
            "label_depth_scale.min_scale in scene {:?} is {} — outside [0.0, 1.0]. Negative \
             values are silently inert (no effect on scaling) rather than doing anything useful. \
             Clamped to 0.0 at runtime; fix the authored value in the scene file.",
            scene.name, min_scale
        );
    }
}

/// Design-time counterpart: `ironhold_cli validate --strict`'s
/// `label_depth_scale_reference_distance_outside_camera_range` warning — same camera-radius-union
/// approach (player-tagged prefabs' `camera`/`camera_mode`, the open seats' (`seats:`) local-coop
/// join prefabs, plus the scene's own `camera_modes:` registry), same generous
/// `0.5x`/`2.0x` band (this bug's own root cause showed actual camera-to-widget distance can
/// exceed the raw radius range — `3rd_person_game_demo`: `Orbit` `3.0`-`18.0`, but real
/// NPC-to-camera distances landed `16`-`26`). Skips entirely when no reachable camera has a radius
/// concept (every player is `Fixed`/`FirstPerson`/`Flycam`, or the scene has no players), or when a
/// `tags: ["flycam"]` entity is present — a flycam scene suppresses every player camera entirely
/// (`SuppressPlayerCameras`, see "Player-construction sites" in this crate's `CLAUDE.md`), so
/// unioning player radii there would compare against cameras that never actually spawn. See
/// `planning/features/label_depth_scale_validation.md`.
fn warn_label_depth_scale_reference_distance(
    scene: &GameSceneV2,
    player_configs: &[PlayerConfig],
    open_seats: &super::OpenSeats,
    prefab_catalog: &crate::schema::catalog::PrefabCatalog,
    has_flycam: bool,
) {
    let Some(cfg) = &scene.label_depth_scale else { return };

    let mut overall_min = f32::INFINITY;
    let mut overall_max = f32::NEG_INFINITY;
    let mut widen = |range: Option<(f32, f32)>| {
        if let Some((min_r, max_r)) = range {
            overall_min = overall_min.min(min_r);
            overall_max = overall_max.max(max_r);
        }
    };
    if !has_flycam {
        for player in player_configs {
            match &player.camera_mode {
                Some(mode) => widen(mode.radius_range()),
                None => widen(Some((player.camera.min_radius, player.camera.max_radius))),
            }
        }
        for open in &open_seats.0 {
            let Some(prefab) = prefab_catalog.prefabs.get(&open.prefab_key) else { continue };
            match &prefab.components.camera_mode {
                Some(mode) => widen(mode.radius_range()),
                None => {
                    if let Some(c) = &prefab.components.camera {
                        widen(Some((c.min_radius, c.max_radius)));
                    }
                }
            }
        }
    }
    for mode in scene.camera_modes.values() {
        widen(mode.radius_range());
    }

    if !overall_min.is_finite() || !overall_max.is_finite() {
        return;
    }
    let rd = cfg.reference_distance;
    if !rd.is_finite() {
        warn!(
            "label_depth_scale.reference_distance in scene {:?} is {} (not a finite number) — \
             depth scaling will never engage. Fix the authored value in the scene file.",
            scene.name, rd
        );
    } else if rd < overall_min * 0.5 || rd > overall_max * 2.0 {
        let suggested = (overall_min + overall_max) / 2.0;
        warn!(
            "label_depth_scale.reference_distance in scene {:?} is {:.1}, outside this scene's \
             typical camera zoom range ({:.1}-{:.1}) — depth scaling may never visibly engage, or \
             may engage immediately at max zoom-out. Try ~{:.1} (the range midpoint), then confirm \
             in-browser.",
            scene.name, rd, overall_min, overall_max, suggested
        );
    }
}

/// `stat_label`/`world_stat_bar` authored with an entity-local (`"{self}.<stat>"`) key require a
/// matching entry in that SAME prefab's `stat_templates`, or the widget silently renders empty
/// forever with no runtime feedback. Generic across every entity kind (players included, since a
/// player prefab is just a prefab with `tags: ["player"]`) — NPCs/props have had this exact
/// silent-failure mode all along; `player_stat_widgets` just makes it far more likely a designer
/// hits it on a player prefab for the first time (carrying over a `{self}.mana` habit onto a
/// player prefab with no matching `stat_templates` entry). Checking every `scene.entities` entry
/// against its own prefab (rather than a separate `player_configs` pass) already covers GLB and
/// primitive players uniformly with everything else — a player entity's prefab lookup doesn't
/// depend on `is_player`, so a second player-specific pass would just double-warn the same
/// entity. Mirrors the CLI-side `missing_stat_widget_template` check in
/// `ironhold_cli::commands::validate`. See `planning/features/player_stat_widgets.md` Part C.
fn warn_missing_stat_widget_templates(
    scene: &GameSceneV2,
    prefab_catalog: &crate::schema::catalog::PrefabCatalog,
) {
    for entity_def in &scene.entities {
        let Some(prefab) = prefab_catalog.prefabs.get(&entity_def.prefab) else { continue };
        for (widget_kind, stat_key) in [
            ("stat_label", prefab.stat_label.as_ref().map(|sl| sl.stat_key.as_str())),
            ("world_stat_bar", prefab.world_stat_bar.as_ref().map(|wb| wb.stat_key.as_str())),
        ] {
            let Some(stat_key) = stat_key else { continue };
            let Some(local_stat) = stat_key.strip_prefix("{self}.") else { continue };
            if !prefab.stat_templates.iter().any(|t| t.key == local_stat) {
                warn!(
                    "Entity '{}' (prefab '{}') has a {} keyed \"{{self}}.{}\", but this prefab's \
                     stat_templates has no entry for '{}' — the widget will render empty (no \
                     value to show) with no further warning. Add a stat_templates entry for \
                     '{}', or point the widget at a global stat instead.",
                    entity_def.id, entity_def.prefab, widget_kind, local_stat, local_stat, local_stat
                );
            }
        }
    }
}

/// Warns at scene load when an `interactable.requires_item` names a key not in the loaded
/// `ItemCatalog`, **or when there is no loaded `ItemCatalog` at all**. `ironhold_cli validate`
/// catches the first case too (see `commands/validate.rs`'s matching `requires_item` reference
/// check), but that check silently skips entirely in a project with no `items_path` configured —
/// this function is the only diagnostic that still fires in that case, and a WASM-only designer
/// has no local CLI access regardless. Unlike a typo'd stat/widget key (which degrades to an
/// empty display), a typo'd or catalog-less `requires_item` fails *closed*: the entity
/// permanently blocks every player, since no item any player could ever hold matches. Scoped to
/// `scene.entities` (only prefabs actually placed in this scene), mirroring
/// `warn_missing_stat_widget_templates`'s shape.
fn warn_missing_interactable_item_key(
    scene: &GameSceneV2,
    prefab_catalog: &crate::schema::catalog::PrefabCatalog,
    item_catalog: Option<&crate::schema::items::ItemCatalog>,
) {
    // Deliberately does NOT early-return when `item_catalog` is `None` (unlike this function's
    // sibling `warn_*` checks) -- a project with `requires_item` authored but no `items_path` set
    // at all is the single worst case this diagnostic exists for: `ironhold_cli validate`'s
    // matching check also silently skips when there's no item catalog to check against, so
    // without this branch NEITHER diagnostic layer would ever fire for it. Found by
    // debug-detective's post-implementation review: 7 of the 8 shipped projects using
    // `interactable:` have no `items_path` configured at all.
    for entity_def in &scene.entities {
        let Some(prefab) = prefab_catalog.prefabs.get(&entity_def.prefab) else { continue };
        let Some(interactable) = &prefab.interactable else { continue };
        let Some(requires_item) = &interactable.requires_item else { continue };
        let missing = match item_catalog {
            Some(items) => !items.items.contains_key(requires_item),
            None => true,
        };
        if !missing { continue; }
        let reason = if item_catalog.is_none() {
            "but this project loads no item catalog at all (no items_path set in .project.ron)"
        } else {
            "but no such key exists in the loaded item catalog"
        };
        warn!(
            "Entity '{}' (prefab '{}') has interactable.requires_item \"{}\", {} — this entity \
             will emit entity.interact_blocked:{} for every player, forever, regardless of what \
             they're carrying. Fix the typo, add '{}' to items.ron, or set items_path.",
            entity_def.id, entity_def.prefab, requires_item, reason, entity_def.id, requires_item
        );
    }
}

/// Warns at scene load when a player's `ActionBar` has a `cost:` slot referencing a stat that
/// isn't among that player's own declared `stat_templates` — even though the player clearly
/// opted into a per-player pool by declaring *some* `stat_templates`. Silently falling back to
/// the shared global `LoadedStats` pool in that one case would reproduce, for that single stat
/// key, the exact cross-player bleed per-player stat pools exist to fix. Deliberately does
/// **not** warn when the owning player declares no `stat_templates` at all — that's the ordinary,
/// unchanged fallback (every ActionBar/single-player project without an opt-in `stat_templates`
/// block behaves exactly as before this feature), not a mistake.
///
/// a bar with no `seat:` counting as p1 (**not** an early-continue on `None`) matches `owns_slot`'s
/// own "no seat and p1 both mean the primary player" resolution exactly (debug-detective
/// finding): the primary player's own `stat_templates` are just as reachable via a default
/// (`seat` omitted) bar as via an explicit `seat: "p1"`, so this check must cover
/// both the same way the runtime does, or the most common single-bar authoring form would get no
/// diagnostic coverage at all. See `planning/features/per_player_stat_pools.md`.
fn warn_missing_player_stat_templates(scene: &GameSceneV2, player_configs: &[PlayerConfig]) {
    use crate::schema::scene_v2::UiNodeDef;
    for el in walk_ui_nodes(&scene.ui) {
        let UiNodeDef::ActionBar(bar) = el else { continue };
        let owner_player = bar.seat.map_or(0, |s| s.index());
        let Some(player_config) = player_configs.iter().find(|p| p.slot == owner_player)
        else { continue };
        if player_config.stat_templates.is_empty() { continue; }
        for slot in &bar.slots {
            let Some(cost) = &slot.cost else { continue };
            if !player_config.stat_templates.iter().any(|t| t.key == cost.stat) {
                warn!(
                    "ActionBar '{}' slot '{}' costs stat '{}', but seat {}'s prefab \
                     declares stat_templates without that key — this slot's cost will silently \
                     fall back to the shared global LoadedStats pool instead of this player's own \
                     pool. Add a stat_templates entry for '{}' to this player's prefab, or remove \
                     the cost if the shared pool is intended.",
                    bar.id, slot.key, cost.stat, crate::capabilities::player::PlayerSlot(owner_player).seat_name(), cost.stat
                );
            }
        }
    }
}

/// A slot's `gamepad_key` resolves against its owning player's own `BoundGamepad` (seeded once
/// from `InputMap.gamepad_index`; `gamepad_bind_system` never falls back to "any connected pad")
/// — so a slot that declares
/// `gamepad_key` for a seat that writes `gamepad: None` (keyboard only) is silently inert: no
/// crash, no warning, the slot simply never fires from gamepad (its `key` binding, if any, still
/// works). Mirrors `warn_missing_player_stat_templates`'s seat -> player_config
/// cross-check exactly, including the "no seat and p1 both mean the primary player"
/// normalization. See `planning/features/gamepad_action_bar_slots.md`.
fn warn_gamepad_key_on_keyboard_seat(scene: &GameSceneV2, player_configs: &[PlayerConfig]) {
    use crate::schema::scene_v2::UiNodeDef;
    for el in walk_ui_nodes(&scene.ui) {
        let UiNodeDef::ActionBar(bar) = el else { continue };
        let owner_player = bar.seat.map_or(0, |s| s.index());
        let Some(player_config) = player_configs.iter().find(|p| p.slot == owner_player)
        else { continue };
        if player_config.inputs.gamepad_index.is_some() { continue; }
        for slot in &bar.slots {
            let Some(gamepad_key) = &slot.gamepad_key else { continue };
            warn!(
                "ActionBar '{}' slot '{}' declares gamepad_key '{}', but seat {} writes gamepad: None in seat_inputs, so this binding will never fire from a controller (the slot's keyboard key, if any, still works). Remove gamepad: None from that seat, or remove gamepad_key.",
                bar.id, slot.key, gamepad_key, crate::schema::seat_name(owner_player)
            );
        }
    }
}

/// Warns at scene load when two or more **placed players of this scene** read the same controller (the same resolved `gamepad_index`: two seats that
/// write the same `gamepad:`, or one that writes another seat's default number) -- one physical controller would drive both characters at once (only
/// the first-iterated player's seed resolves via `gamepad_bind_system`'s cross-player invariant; the rest stay pending). Scoped to this scene's
/// players, not the whole project: `local_coop_demo` configures four seats once and uses different ones in different rooms. Mirrored by the hard
/// error `duplicate_gamepad` in `ironhold_cli`'s `validate`, which also reads the seats a `Spawn` creates and leaves a join-only seat out (a joiner
/// binds the pad that pressed join, never its seat's configured one, so there is nothing to collide before the join).
fn warn_duplicate_controller(scene: &GameSceneV2, player_configs: &[PlayerConfig]) {
    let mut seen: HashMap<usize, &str> = HashMap::new(); // det: lookup-only
    for player_config in player_configs {
        let Some(seed) = player_config.inputs.gamepad_index else { continue };
        // Keep-first-on-collision (`entry()`, not `insert()`) -- so a 3rd+ colliding player cites
        // the SAME first-seen player as their partner, matching `ironhold_cli validate`'s
        // identical fix (debug-detective finding, `cli_validate_small_wins` review: this warn!
        // was still overwrite-on-insert, diverging from the CLI side's own claimed parity).
        let other_spawn_id = match seen.entry(seed) {
            std::collections::hash_map::Entry::Occupied(e) => Some(*e.get()),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(player_config.spawn_id.as_str());
                None
            }
        };
        if let Some(other_spawn_id) = other_spawn_id {
            warn!(
                "Scene '{}': players '{}' and '{}' both use controller {} (gamepad: {} in their seat_inputs entries, or the default for their seat); one physical controller would drive both characters at once. Give each seat its own gamepad: number.",
                scene.name, other_spawn_id, player_config.spawn_id, seed + 1, seed + 1
            );
        }
    }
}

/// Shared state threaded through the (recursive) UI node spawner. Mirrors `ChildSpawnCtx`: a new
/// resource a panel arm needs is one field here, not an edit to every call site.
struct UiSpawnCtx<'a> {
    radar_handles: &'a HashMap<String, Handle<RadarMaterial>>, // det: lookup-only
    asset_server: &'a AssetServer,
    atlas_layouts: Option<&'a mut Assets<TextureAtlasLayout>>,
    asset_catalog: &'a crate::schema::catalog::AssetCatalog,
    item_catalog: Option<&'a crate::schema::items::ItemCatalog>,
    inventory_ui: &'a mut crate::capabilities::inventory::LoadedInventoryUi,
    container_ui: &'a mut crate::capabilities::inventory::LoadedContainerUi,
    /// What the player assigned to assignable action bar slots (item system S6): a rebuilt bar starts from it.
    assignments: &'a crate::capabilities::bar_assign::ActionBarAssignments,
    /// Slots in the player's bag (`PlayerInventory.max_slots`): panel cells past it spawn faded.
    bag_slots: usize,
    /// Nesting depth of the node being spawned; a top-level node is depth 1 (matches
    /// `walk_ui_nodes`, so spawning and diagnostics cover exactly the same nodes).
    depth: usize,
    /// The menu-focus layer of the scene being spawned: `Overlay` while spawning an overlay scene (`LoadSceneOverlay` / `ToggleOverlay`), else `Base`.
    menu_layer: crate::runtime::menu_focus::MenuLayer,
    /// Counts the menu buttons spawned in this scene (their spawn order, the tie-break of the focus search).
    menu_order: u32,
    /// `QuitSupport`: false = skip every `requires_quit` button (not spawned at all, so no focus entry and no layout gap).
    quit_supported: bool,
}

impl UiSpawnCtx<'_> {
    /// The `MenuFocusable` marker for the next menu button (`Button` / `IconButton` arms only), numbering them in spawn order.
    fn next_menu_focusable(&mut self) -> crate::runtime::menu_focus::MenuFocusable {
        let order = self.menu_order;
        self.menu_order += 1;
        crate::runtime::menu_focus::MenuFocusable { layer: self.menu_layer, order }
    }
}

fn menu_layer(is_overlay: bool) -> crate::runtime::menu_focus::MenuLayer {
    if is_overlay { crate::runtime::menu_focus::MenuLayer::Overlay } else { crate::runtime::menu_focus::MenuLayer::Base }
}

/// Builds the wrapping `Node` for one child. Panel mode and `Group` children honour
/// `el.absolute()`; the scene's top-level absolute mode passes `force_absolute: true`.
fn build_child_node(el: &crate::schema::scene_v2::UiNodeDef, force_absolute: bool) -> Node {
    let mut node = Node {
        width: Val::Px(el.size().0),
        height: Val::Px(el.size().1),
        justify_content: ui_justify(el.align()),
        align_items: AlignItems::Center,
        ..default()
    };
    if force_absolute || el.absolute() {
        node.position_type = PositionType::Absolute;
        node.left = Val::Px(el.position().0);
        node.top = Val::Px(el.position().1);
    }
    node
}

fn ui_size_val(size: crate::schema::scene_v2::UiSizeDef) -> Val {
    use crate::schema::scene_v2::UiSizeDef;
    match size {
        UiSizeDef::Auto => Val::Auto,
        UiSizeDef::Px(v) => Val::Px(v),
        UiSizeDef::Percent(v) => Val::Percent(v),
    }
}

fn spawn_ui_element_node(
    parent: &mut ChildSpawnerCommands,
    el: &crate::schema::scene_v2::UiNodeDef,
    node: Node,
    ctx: &mut UiSpawnCtx<'_>,
) {
    // Shared (Copy) refs are copied out; the two `&mut` loaders and the atlas-layout assets are
    // reborrowed from `ctx` so the recursive `Group` arm can still use `ctx` itself.
    let radar_handles = ctx.radar_handles;
    let asset_server = ctx.asset_server;
    let asset_catalog = ctx.asset_catalog;
    let item_catalog = ctx.item_catalog;
    let atlas_layouts = &mut ctx.atlas_layouts;
    let inventory_ui = &mut *ctx.inventory_ui;
    let container_ui = &mut *ctx.container_ui;
    let assignments = ctx.assignments;
    let ctx_bag_slots = ctx.bag_slots;
    use crate::schema::scene_v2::UiNodeDef;
    match el {
        UiNodeDef::Group(g) => {
            use crate::schema::scene_v2::{AlignItemsDef, FlexDirectionDef, FlexWrapDef, JustifyContentDef, MAX_UI_DEPTH};
            let mut group_node = node;
            group_node.flex_direction = match g.flex_direction {
                FlexDirectionDef::Row => FlexDirection::Row,
                FlexDirectionDef::Column => FlexDirection::Column,
                FlexDirectionDef::RowReverse => FlexDirection::RowReverse,
                FlexDirectionDef::ColumnReverse => FlexDirection::ColumnReverse,
            };
            // `Start`/`End` map to CSS flex-start/flex-end (they follow the reversed directions).
            group_node.justify_content = match g.justify_content {
                JustifyContentDef::Start => JustifyContent::FlexStart,
                JustifyContentDef::Center => JustifyContent::Center,
                JustifyContentDef::End => JustifyContent::FlexEnd,
                JustifyContentDef::SpaceBetween => JustifyContent::SpaceBetween,
                JustifyContentDef::SpaceAround => JustifyContent::SpaceAround,
                JustifyContentDef::SpaceEvenly => JustifyContent::SpaceEvenly,
            };
            group_node.align_items = match g.align_items {
                AlignItemsDef::Start => AlignItems::FlexStart,
                AlignItemsDef::Center => AlignItems::Center,
                AlignItemsDef::End => AlignItems::FlexEnd,
            };
            group_node.flex_wrap = match g.flex_wrap {
                FlexWrapDef::NoWrap => FlexWrap::NoWrap,
                FlexWrapDef::Wrap => FlexWrap::Wrap,
                FlexWrapDef::WrapReverse => FlexWrap::WrapReverse,
            };
            // Both gaps, like CSS `gap`.
            group_node.row_gap = Val::Px(g.gap);
            group_node.column_gap = Val::Px(g.gap);
            group_node.padding = UiRect::all(Val::Px(g.padding));
            group_node.width = ui_size_val(g.width);
            group_node.height = ui_size_val(g.height);
            if g.clip {
                group_node.overflow = Overflow::clip();
            }
            // A Group is a pure layout wrapper: no Interaction / FocusPolicy::Block, so clicks on
            // its empty area reach the world (a Node's default FocusPolicy is already Pass).
            let name = if g.id.is_empty() { "Group".to_string() } else { format!("Group: {}", g.id) };
            let mut ec = parent.spawn((Name::new(name), group_node));
            if !g.id.is_empty() {
                ec.insert(UiNodeId(g.id.clone()));
            }
            if let Some((r, gr, b, a)) = g.background_color {
                ec.insert(BackgroundColor(Color::srgba(r, gr, b, a)));
            }
            // Past the cap the children are simply not spawned; `ui_layout_diagnostics` (logged
            // at scene load, and by `ironhold validate`) already reports it as `ui_depth_exceeded`
            // with the node's path.
            if ctx.depth < MAX_UI_DEPTH {
                ec.with_children(|parent| {
                    ctx.depth += 1;
                    for child in &g.children {
                        let mut child_node = build_child_node(child, false);
                        // `size:` means exactly that many px: Bevy's default flex_shrink of 1.0
                        // would shrink leaves in a Group narrower than its content.
                        child_node.flex_shrink = 0.0;
                        spawn_ui_element_node(parent, child, child_node, ctx);
                    }
                    ctx.depth -= 1;
                });
            }
        }
        UiNodeDef::Rect(rect) => {
            let (r, g, b, a) = rect.color;
            parent.spawn((
                Name::new(format!("Rect: {}", rect.id)),
                UiNodeId(rect.id.clone()),
                node,
                BackgroundColor(Color::srgba(r, g, b, a)),
            ));
        }
        UiNodeDef::Label(label) => {
            let label_id = label.id.clone();
            let mut label_node = node;
            if label.clip {
                label_node.overflow = Overflow::clip();
                label_node.align_items = AlignItems::FlexStart;
            }
            parent
                .spawn((
                    Name::new(format!("Label: {}", label.text)),
                    UiNodeId(label.id.clone()),
                    label_node,
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
                ))
                .with_children(|parent| {
                    let mut text_cmd = parent.spawn((
                        Name::new(format!("Text: {}", label.text)),
                        Text::new(label.text.clone()),
                        TextFont { font_size: label.font_size, ..default() },
                        TextColor(Color::WHITE),
                    ));
                    if label_id == "flycam_position" {
                        text_cmd.insert(crate::capabilities::flycam::FlyCamPositionLabel);
                    }
                    if let Some(key) = &label.bind {
                        text_cmd.insert(crate::DynamicLabel {
                            key: key.clone(),
                            format: label.format.clone(),
                        });
                    }
                });
        }
        UiNodeDef::Button(btn) => {
            if btn.requires_quit && !ctx.quit_supported {
                return;
            }
            let (r, g, b, a) = btn.color;
            let bg_color = Color::srgba(r, g, b, a);
            let trigger = btn.action.strip_prefix("ui.").unwrap_or(&btn.action).to_string();
            let mut btn_node = node;
            btn_node.border = UiRect::all(Val::Px(5.0));
            if btn.clip {
                btn_node.overflow = Overflow::clip();
                btn_node.align_items = AlignItems::FlexStart;
            }
            parent
                .spawn((
                    Name::new(format!("Button: {}", btn.text)),
                    UiNodeId(btn.id.clone()),
                    Button,
                    btn_node,
                    BorderColor::from(Color::BLACK),
                    BackgroundColor(bg_color),
                    UiAction::Trigger(trigger),
                    ctx.next_menu_focusable(),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new(format!("Text: {}", btn.text)),
                        Text::new(btn.text.clone()),
                        TextFont { font_size: btn.font_size, ..default() },
                        TextColor(Color::srgb(0.9, 0.9, 0.9)),
                    ));
                });
        }
        UiNodeDef::IconButton(icon_btn) => {
            if icon_btn.requires_quit && !ctx.quit_supported {
                return;
            }
            let trigger = icon_btn.action.strip_prefix("ui.").unwrap_or(&icon_btn.action).to_string();
            let icon_on: Handle<Image> = asset_catalog.textures.get(&icon_btn.icon_on)
                .map(|p| asset_server.load(p.clone()))
                .unwrap_or_default();
            let icon_off: Handle<Image> = asset_catalog.textures.get(&icon_btn.icon_off)
                .map(|p| asset_server.load(p.clone()))
                .unwrap_or_default();
            let icon_color = icon_btn.icon_color
                .map(|(r, g, b, a)| Color::srgba(r, g, b, a))
                .unwrap_or(Color::WHITE);
            let active_color = icon_btn.active_color
                .map(|(r, g, b, a)| Color::srgba(r, g, b, a))
                .unwrap_or(icon_color);
            let hover_color = icon_btn.hover_color
                .map(|(r, g, b, a)| Color::srgba(r, g, b, a))
                .unwrap_or(icon_color);
            let click_color = icon_btn.click_color
                .map(|(r, g, b, a)| Color::srgba(r, g, b, a))
                .unwrap_or(icon_color);
            let shadow_color = icon_btn.shadow_color.map(|(r, g, b, a)| Color::srgba(r, g, b, a));
            let (shadow_dx, shadow_dy) = icon_btn.shadow_offset;
            parent
                .spawn((
                    Name::new(format!("IconButton: {}", icon_btn.id)),
                    UiNodeId(icon_btn.id.clone()),
                    Button,
                    node,
                    BackgroundColor(Color::NONE),
                    UiAction::Trigger(trigger),
                    crate::IconButtonRoot,
                    ctx.next_menu_focusable(),
                ))
                .with_children(|parent| {
                    if let Some(shadow_color) = shadow_color {
                        parent.spawn((
                            Name::new(format!("IconButtonShadow: {}", icon_btn.id)),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(shadow_dx),
                                top: Val::Px(shadow_dy),
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            ImageNode { image: icon_off.clone(), color: shadow_color, ..default() },
                            crate::IconShadowBind {
                                key: icon_btn.bind.clone(),
                                icon_on: icon_on.clone(),
                                icon_off: icon_off.clone(),
                            },
                        ));
                    }
                    parent.spawn((
                        Name::new(format!("IconButtonIcon: {}", icon_btn.id)),
                        Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                        ImageNode { image: icon_off.clone(), color: icon_color, ..default() },
                        crate::IconButtonBind {
                            key: icon_btn.bind.clone(),
                            icon_on,
                            icon_off,
                            icon_color,
                            active_color,
                            hover_color,
                            click_color,
                        },
                    ));
                });
        }
        UiNodeDef::StatBar(bar) => {
            let (br, bg_c, bb, ba) = bar.background_color;
            let (fr, fg, fb, fa) = bar.fill_color;
            let orientation = bar.orientation;
            let color_bands: Vec<(f32, (f32, f32, f32, f32))> = bar
                .color_bands.iter()
                .map(|cb| (cb.above_percent, cb.color))
                .collect();
            let mut bar_node = node;
            bar_node.overflow = Overflow::clip();
            match orientation {
                BarOrientation::Horizontal => {
                    bar_node.flex_direction = FlexDirection::Row;
                    bar_node.align_items = AlignItems::Stretch;
                }
                BarOrientation::Vertical => {
                    // ColumnReverse stacks children from the bottom, so the fill rect
                    // grows upward as its height percentage increases.
                    bar_node.flex_direction = FlexDirection::ColumnReverse;
                    bar_node.align_items = AlignItems::Stretch;
                }
            }
            let fill_node = match orientation {
                BarOrientation::Horizontal => Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BarOrientation::Vertical => Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(0.0),
                    ..default()
                },
            };
            parent
                .spawn((
                    Name::new(format!("StatBar: {}", bar.id)),
                    UiNodeId(bar.id.clone()),
                    bar_node,
                    BackgroundColor(Color::srgba(br, bg_c, bb, ba)),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new("Fill"),
                        fill_node,
                        BackgroundColor(Color::srgba(fr, fg, fb, fa)),
                        StatBarFill {
                            stat_key: bar.stat_key.clone(),
                            orientation,
                            fill_color: (fr, fg, fb, fa),
                            color_bands,
                        },
                    ));
                    if bar.show_value {
                        parent.spawn((
                            Name::new("ValueText"),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(0.0),
                                top: Val::Px(0.0),
                                right: Val::Px(0.0),
                                bottom: Val::Px(0.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            Text::new(""),
                            TextFont { font_size: 13.0, ..default() },
                            TextColor(Color::WHITE),
                            StatValueText { stat_key: bar.stat_key.clone() },
                        ));
                    }
                });
        }
        UiNodeDef::StatSpread(spread) => {
            let (bfr, bfg, bfb, bfa) = spread.bar_fill_color;
            let (bbr, bbg, bbb, bba) = spread.bar_background_color;
            let (lr, lg, lb, la) = spread.label_color;
            let font_size_label = (spread.row_height * 0.70).max(10.0);
            let font_size_value = (spread.row_height * 0.65).max(10.0);
            let bar_width = spread.bar_width;
            let label_width = spread.label_width;
            let row_height = spread.row_height;
            let row_gap = spread.row_gap;
            let show_values = spread.show_values;
            let stats = spread.stats.clone();
            let mut spread_node = node;
            spread_node.flex_direction = FlexDirection::Column;
            spread_node.row_gap = Val::Px(row_gap);
            spread_node.width = Val::Auto;
            spread_node.height = Val::Auto;
            parent
                .spawn((
                    Name::new(format!("StatSpread: {}", spread.id)),
                    UiNodeId(spread.id.clone()),
                    spread_node,
                ))
                .with_children(|parent| {
                    for stat_key in &stats {
                        parent
                            .spawn((
                                Name::new(format!("Row: {}", stat_key)),
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(4.0),
                                    height: Val::Px(row_height),
                                    ..default()
                                },
                            ))
                            .with_children(|parent| {
                                // Stat name label
                                parent.spawn((
                                    Name::new("Label"),
                                    Node {
                                        width: Val::Px(label_width),
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    Text::new(stat_key.clone()),
                                    TextFont { font_size: font_size_label, ..default() },
                                    TextColor(Color::srgba(lr, lg, lb, la)),
                                ));
                                // Minibar background + fill
                                parent
                                    .spawn((
                                        Name::new("Bar"),
                                        Node {
                                            width: Val::Px(bar_width),
                                            height: Val::Percent(100.0),
                                            overflow: Overflow::clip(),
                                            flex_direction: FlexDirection::Row,
                                            align_items: AlignItems::Stretch,
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgba(bbr, bbg, bbb, bba)),
                                    ))
                                    .with_children(|parent| {
                                        parent.spawn((
                                            Name::new("Fill"),
                                            Node {
                                                width: Val::Percent(0.0),
                                                height: Val::Percent(100.0),
                                                ..default()
                                            },
                                            BackgroundColor(Color::srgba(bfr, bfg, bfb, bfa)),
                                            StatBarFill {
                                                stat_key: stat_key.clone(),
                                                orientation: BarOrientation::Horizontal,
                                                fill_color: (bfr, bfg, bfb, bfa),
                                                color_bands: vec![],
                                            },
                                        ));
                                    });
                                // Optional value text
                                if show_values {
                                    parent.spawn((
                                        Name::new("Value"),
                                        Node {
                                            min_width: Val::Px(50.0),
                                            align_items: AlignItems::Center,
                                            ..default()
                                        },
                                        Text::new(""),
                                        TextFont { font_size: font_size_value, ..default() },
                                        TextColor(Color::srgba(lr, lg, lb, la)),
                                        StatValueText { stat_key: stat_key.clone() },
                                    ));
                                }
                            });
                    }
                });
        }
        UiNodeDef::StatRadar(radar) => {
            if let Some(handle) = radar_handles.get(&radar.id) {
                parent.spawn((
                    Name::new(format!("StatRadar: {}", radar.id)),
                    UiNodeId(radar.id.clone()),
                    node,
                    MaterialNode(handle.clone()),
                    StatRadarNode { stat_keys: radar.stats.clone() },
                ));
            } else {
                warn!("StatRadar {:?}: no pre-created material handle — skipping spawn", radar.id);
            }
        }
        UiNodeDef::DialoguePanel(panel) => {
            use crate::capabilities::dialogue::{
                DialoguePanelMarker, DialogueTextMarker, DialogueTextRole, DialogueChoicesContainer,
            };
            let (r, g, b, a) = panel.background_color;
            let visibility = if panel.initially_hidden {
                Visibility::Hidden
            } else {
                Visibility::Visible
            };
            let speaker_font_size = panel.speaker_font_size;
            let body_font_size = panel.body_font_size;
            let choice_font_size = panel.choice_font_size;
            let mut panel_node = node;
            panel_node.flex_direction = FlexDirection::Column;
            panel_node.padding = UiRect::all(Val::Px(12.0));
            panel_node.row_gap = Val::Px(6.0);
            parent
                .spawn((
                    Name::new(format!("DialoguePanel: {}", panel.id)),
                    UiNodeId(panel.id.clone()),
                    panel_node,
                    BackgroundColor(Color::srgba(r, g, b, a)),
                    visibility,
                    DialoguePanelMarker { choice_font_size },
                ))
                .with_children(|p| {
                    // Speaker name label.
                    p.spawn((
                        Name::new("Speaker"),
                        Node { width: Val::Percent(100.0), ..default() },
                        Text::new(""),
                        TextFont { font_size: speaker_font_size, ..default() },
                        TextColor(Color::srgba(0.70, 0.85, 1.0, 1.0)),
                        DialogueTextMarker(DialogueTextRole::Speaker),
                    ));
                    // Thin separator line.
                    p.spawn((
                        Name::new("Separator"),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(1.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.30, 0.30, 0.42, 0.55)),
                    ));
                    // Body text.
                    p.spawn((
                        Name::new("Body"),
                        Node { width: Val::Percent(100.0), flex_grow: 1.0, ..default() },
                        Text::new(""),
                        TextFont { font_size: body_font_size, ..default() },
                        TextColor(Color::WHITE),
                        DialogueTextMarker(DialogueTextRole::Body),
                    ));
                    // Choice buttons container (populated dynamically by dialogue_tick_system).
                    p.spawn((
                        Name::new("Choices"),
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                        DialogueChoicesContainer,
                    ));
                });
        }
        UiNodeDef::ActionBar(bar) => {
            use crate::capabilities::action_bar::{ActionSlotItem, ActionSlotUi, CooldownOverlay, SlotIcon, SlotItemCount};
            use crate::capabilities::bar_assign::{desired_item, AssignableSlot};
            let (br, bg_c, bb, ba) = bar.background_color;
            let slot_size = bar.slot_size;
            let slot_gap = bar.slot_gap;
            let mut bar_node = node;
            bar_node.flex_direction = FlexDirection::Row;
            bar_node.column_gap = Val::Px(slot_gap);
            bar_node.padding = UiRect::all(Val::Px(4.0));
            bar_node.align_items = AlignItems::Center;
            // Build one shared atlas layout for the whole bar (all slots share the same grid).
            let shared_layout: Option<Handle<TextureAtlasLayout>> = atlas_layouts.as_mut()
                .map(|layouts| layouts.add(TextureAtlasLayout::from_grid(
                    UVec2::splat(bar.icon_cell_size),
                    bar.icon_cols,
                    bar.icon_rows,
                    None,
                    None,
                )));

            // Pre-resolve (texture, layout) for every slot before entering the with_children closure.
            let slot_atlases: Vec<Option<(Handle<Image>, Handle<TextureAtlasLayout>)>> =
                bar.slots.iter().map(|slot| {
                    // An item slot (or an assignable one: it may hold an item) without its own `icon:` shows the item's icon (resolved at
                    // runtime like the bag's), not the bar's sheet.
                    if (slot.item.is_some() || slot.assignable) && slot.icon.is_empty() {
                        return None;
                    }
                    let sheet_key = if !slot.icon.is_empty() {
                        Some(slot.icon.as_str())
                    } else {
                        bar.icon_sheet.as_deref().filter(|s| !s.is_empty())
                    };
                    sheet_key
                        .and_then(|key| asset_catalog.textures.get(key))
                        .and_then(|path| {
                            let tex: Handle<Image> = asset_server.load(path.clone());
                            shared_layout.clone().map(|layout| (tex, layout))
                        })
                }).collect();

            let slots = bar.slots.clone();
            let mut seen_resolved_keys: HashMap<KeyCode, String> = HashMap::new(); // det: lookup-only
            parent
                .spawn((
                    Name::new(format!("ActionBar: {}", bar.id)),
                    UiNodeId(bar.id.clone()),
                    bar_node,
                    BackgroundColor(Color::srgba(br, bg_c, bb, ba)),
                ))
                .with_children(|parent| {
                    for (slot, resolved_atlas) in slots.iter().zip(slot_atlases) {
                        let key = slot.key.clone();
                        let icon_index = slot.icon_index as usize;
                        let icon_tint = match slot.icon_color {
                            Some((r, g, b, a)) => Color::srgba(r, g, b, a),
                            None => Color::WHITE,
                        };
                        let resolved_key = InputMap::parse_key(&key);
                        match resolved_key {
                            None => warn!(
                                "ActionBar '{}': slot '{}' has an unrecognised key {:?} — it will never fire from the keyboard (clicking the slot still works)",
                                bar.id, key, key
                            ),
                            Some(kc) => {
                                if let Some(prev) = seen_resolved_keys.insert(kc, key.clone()) {
                                    warn!(
                                        "ActionBar '{}': slots '{}' and '{}' both resolve to {:?} — they share one cooldown and one set of event names (first-listed: '{}'); give each a unique key",
                                        bar.id, prev, key, kc, prev
                                    );
                                }
                            }
                        }
                        let resolved_gamepad_button = slot.gamepad_key.as_ref().and_then(|gk| {
                            let parsed = InputMap::parse_gamepad_button(gk);
                            if parsed.is_none() {
                                warn!(
                                    "ActionBar '{}': slot '{}' has an unrecognised gamepad_key {:?} — it will never fire from gamepad",
                                    bar.id, key, gk
                                );
                            }
                            parsed
                        });
                        let resolved_mouse_button = slot.mouse_button.as_ref().and_then(|mb| {
                            let parsed = InputMap::parse_mouse_button(mb);
                            if parsed.is_none() {
                                warn!(
                                    "ActionBar '{}': slot '{}' has an unrecognised mouse_button {:?} (expected \"Left\", \"Right\" or \"Middle\") — it will never fire from the mouse",
                                    bar.id, key, mb
                                );
                            }
                            parsed
                        });
                        let hint_text = slot.key_hint.clone().unwrap_or_else(|| {
                            key.strip_prefix("Key").map(str::to_string).unwrap_or_else(|| key.clone())
                        });
                        // An item slot fires `UseItem(item)`. Load-time diagnostics for designers without the CLI (`validate` is the real net).
                        let slot_actions: Vec<Action> = match &slot.item {
                            Some(item) => {
                                if !slot.do_actions.is_empty() {
                                    warn!(
                                        "ActionBar '{}': slot \"{}\" has both item: and do_actions: - use one (item: uses the item's use: block); the item wins",
                                        bar.id, key
                                    );
                                }
                                match item_catalog.and_then(|c| c.items.get(item)) {
                                    None => warn!(
                                        "ActionBar '{}': slot \"{}\" names item {:?}, which is not in the item catalog (no items.ron, or a typo): the slot has no icon, reads 0 and every press only reports action_bar.no_item",
                                        bar.id, key, item
                                    ),
                                    Some(def) if def.use_def.is_none() => warn!(
                                        "ActionBar '{}': slot \"{}\" item {:?} has no use: block, so pressing it only fails with item.use_failed (its cost and cooldown are still spent)",
                                        bar.id, key, item
                                    ),
                                    Some(_) => {}
                                }
                                // The item slot's actions come from `ActionSlotItem` (the input system builds `UseItem`): nothing is baked in here.
                                Vec::new()
                            }
                            // An assignable slot fires the item it holds (from `ActionSlotItem`), never authored `do_actions`.
                            None if slot.assignable => Vec::new(),
                            None => slot.do_actions.clone(),
                        };
                        let own_icon = !slot.icon.is_empty();
                        if slot.assignable && !slot.do_actions.is_empty() {
                            warn!(
                                "ActionBar '{}': slot \"{}\" is assignable and has do_actions: they are ignored (an assignable slot fires the item it holds; ironhold validate errors)",
                                bar.id, key
                            );
                        }
                        // An assignable slot's item: the player's assignment if there is one, else the authored default.
                        let assignable_info = AssignableSlot { bar: bar.id.clone(), key: key.clone(), default: slot.item.clone() };
                        let initial_item: Option<String> = if slot.assignable {
                            desired_item(assignments, &assignable_info).map(str::to_string)
                        } else {
                            slot.item.clone()
                        };
                        let is_item_slot = slot.item.is_some() || slot.assignable;
                        let count_font = (slot_size * 0.3).max(10.0);
                        let mut slot_cmd = parent
                            .spawn((
                                Name::new(format!("Slot:{}", key)),
                                Button,
                                Node {
                                    width: Val::Px(slot_size),
                                    height: Val::Px(slot_size),
                                    position_type: PositionType::Relative,
                                    overflow: Overflow::clip(),
                                    justify_content: JustifyContent::FlexEnd,
                                    align_items: AlignItems::FlexEnd,
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.18, 0.18, 0.22, 0.95)),
                                BorderColor::from(crate::capabilities::action_bar::ACTION_SLOT_BORDER),
                                ActionSlotUi {
                                    bar_id: bar.id.clone(),
                                    slot_key: key.clone(),
                                    resolved_key,
                                    resolved_gamepad_button,
                                    resolved_mouse_button,
                                    do_actions: slot_actions,
                                    cooldown_secs: slot.cooldown_secs,
                                    cost: slot.cost.clone(),
                                    owner_slot: bar.seat.map(crate::capabilities::player::PlayerSlot::from),
                                },
                            ));
                        if let Some(item) = &initial_item {
                            slot_cmd.insert(ActionSlotItem(item.clone()));
                        }
                        if slot.assignable {
                            slot_cmd.insert(assignable_info);
                        }
                        slot_cmd.with_children(|parent| {
                                // Icon — rendered first (bottom z-layer).
                                // icon_color is applied as a multiplicative sRGB tint via ImageNode.color.
                                if let Some((tex, layout)) = resolved_atlas {
                                    parent.spawn((
                                        Name::new("Icon"),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            top: Val::Px(0.0),
                                            left: Val::Px(0.0),
                                            right: Val::Px(0.0),
                                            bottom: Val::Px(0.0),
                                            ..default()
                                        },
                                        ImageNode {
                                            image: tex,
                                            texture_atlas: Some(TextureAtlas {
                                                layout,
                                                index: icon_index,
                                            }),
                                            color: icon_tint,
                                            ..default()
                                        },
                                    ));
                                }
                                // Item slot (S5): the item's own icon, written at runtime by `action_bar_item_slot_system` (hidden until
                                // a sheet resolves), and the bag-count label (bottom-left; the key hint stays bottom-right).
                                if is_item_slot && !own_icon {
                                    parent.spawn((
                                        Name::new("ItemIcon"),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            top: Val::Px(0.0),
                                            left: Val::Px(0.0),
                                            right: Val::Px(0.0),
                                            bottom: Val::Px(0.0),
                                            ..default()
                                        },
                                        ImageNode {
                                            texture_atlas: Some(TextureAtlas { layout: Handle::default(), index: 0 }),
                                            ..default()
                                        },
                                        Visibility::Hidden,
                                        SlotIcon { tint_override: slot.icon_color.map(|(r, g, b, a)| Color::srgba(r, g, b, a)) },
                                    ));
                                }
                                // Full-slot overlay — alpha-fade only; no Node height writes
                                // so Bevy's UI layout is never invalidated by the visual system.
                                parent.spawn((
                                    Name::new("CooldownOverlay"),
                                    Node {
                                        position_type: PositionType::Absolute,
                                        top: Val::Px(0.0),
                                        left: Val::Px(0.0),
                                        right: Val::Px(0.0),
                                        bottom: Val::Px(0.0),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
                                    CooldownOverlay { slot_key: key.clone() },
                                ));
                                // Keybind hint — bottom-right corner. `key_hint` overrides;
                                // otherwise a pretty-print of `key` (strip "Key" prefix).
                                parent.spawn((
                                    Name::new(format!("Key:{}", key)),
                                    Node {
                                        position_type: PositionType::Absolute,
                                        bottom: Val::Px(3.0),
                                        right: Val::Px(5.0),
                                        ..default()
                                    },
                                    Text::new(hint_text.clone()),
                                    TextFont { font_size: 13.0, ..default() },
                                    TextColor(Color::srgba(0.85, 0.85, 0.85, 0.75)),
                                ));
                                if is_item_slot {
                                    parent.spawn((
                                        Name::new(format!("Count:{}", key)),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            bottom: Val::Px(3.0),
                                            left: Val::Px(4.0),
                                            ..default()
                                        },
                                        Text::new(""),
                                        TextFont { font_size: count_font, ..default() },
                                        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.95)),
                                        SlotItemCount::default(),
                                    ));
                                }
                            });
                    }
                });
        }
        UiNodeDef::InventoryPanel(panel) => {
            use crate::capabilities::inventory::{InventoryPanelMarker, InventorySlotMarker, InventorySlotIconMarker};
            let (r, g, b, a) = panel.background_color;
            let visibility = if panel.initially_hidden { Visibility::Hidden } else { Visibility::Visible };
            let columns = panel.columns;
            let rows = panel.rows;
            let slot_size = panel.slot_size;
            let slot_gap = panel.slot_gap;
            let font_size = panel.font_size;
            // Close icon shared by all panel headers. Falls back to Unicode × if not in catalog.
            let close_icon_handle: Option<Handle<Image>> = asset_catalog.textures.get("ui/cross")
                .map(|p| asset_server.load(p.clone()));
            // Outer panel = Column so the header row + slot grid stack vertically.
            // The position (left/top) stays on the outer node from the caller.
            let mut panel_node = node;
            panel_node.flex_direction = FlexDirection::Column;

            // Pre-load ALL icon atlases referenced by this panel:
            //   1. The panel's default icon_sheet.
            //   2. Any per-item icon_sheet overrides in the item catalog.
            // All sheets share the same grid dimensions (icon_cols/rows/cell_size from the panel).
            // Stored in LoadedInventoryUi so inventory_ui_system can resolve them without
            // loading at runtime.
            inventory_ui.icon_atlases.clear();
            inventory_ui.panel_icon_sheet = panel.icon_sheet.clone();

            // Collect all unique sheet keys upfront (panel default + item overrides).
            let mut sheet_keys: Vec<String> = Vec::new();
            if let Some(ref key) = panel.icon_sheet {
                if !sheet_keys.contains(key) { sheet_keys.push(key.clone()); }
            }
            if let Some(catalog) = item_catalog {
                for item_def in catalog.items.values() {
                    if let Some(ref key) = item_def.icon_sheet {
                        if !sheet_keys.contains(key) { sheet_keys.push(key.clone()); }
                    }
                }
            }

            // Load each sheet and build its TextureAtlasLayout. Done before with_children
            // so atlas_layouts (&mut) is available.
            if let Some(layouts) = atlas_layouts.as_mut() {
                for key in &sheet_keys {
                    if let Some(path) = asset_catalog.textures.get(key.as_str()).cloned() {
                        let layout = layouts.add(TextureAtlasLayout::from_grid(
                            UVec2::splat(panel.icon_cell_size),
                            panel.icon_cols,
                            panel.icon_rows,
                            None,
                            None,
                        ));
                        let tex: Handle<Image> = asset_server.load(path);
                        inventory_ui.icon_atlases.insert(key.clone(), (tex, layout));
                    }
                }
            }

            // Default slot atlas (panel's sheet) used as placeholder for icon entities.
            let slot_atlas: Option<(Handle<Image>, Handle<TextureAtlasLayout>)> =
                panel.icon_sheet.as_deref()
                    .and_then(|key| inventory_ui.icon_atlases.get(key))
                    .map(|(t, l)| (t.clone(), l.clone()));

            // A panel with fewer cells than the bag holds hides items; say so (the CLI reports the same as an error).
            if let Some(crate::schema::scene_v2::InventoryBagIssue::PanelSmaller { hidden }) =
                crate::schema::scene_v2::inventory_panel_bag_issue((columns as usize).saturating_mul(rows as usize), ctx_bag_slots)
            {
                warn!(
                    "InventoryPanel \"{}\" shows {} cells but the bag holds {} slots (player_inventory.max_slots, default {} when not set); \
                     items in the last {} bag slots would be invisible and unusable. Either make the panel bigger or lower player_inventory.max_slots.",
                    panel.id, (columns as usize).saturating_mul(rows as usize), ctx_bag_slots, crate::capabilities::inventory::DEFAULT_PLAYER_SLOTS, hidden
                );
            }

            let entity = parent
                .spawn((
                    Name::new(format!("InventoryPanel: {}", panel.id)),
                    UiNodeId(panel.id.clone()),
                    panel_node,
                    BackgroundColor(Color::srgba(r, g, b, a)),
                    visibility,
                    InventoryPanelMarker { columns, rows, font_size },
                    GlobalZIndex(99),
                    // Interaction + FocusPolicy::Block: clicks anywhere within the panel rect
                    // are absorbed here (or by a child button above it in z-order).
                    // Prevents click-through to base-scene UI and world targeting.
                    Interaction::default(),
                    bevy::ui::FocusPolicy::Block,
                ))
                .with_children(|p| {
                    // ── Header row: title + close button ─────────────────────────────
                    p.spawn((
                        Name::new("InvHeader"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            width: Val::Percent(100.0),
                            padding: UiRect::new(
                                Val::Px(8.0), Val::Px(6.0), Val::Px(4.0), Val::Px(4.0),
                            ),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(r * 0.6, g * 0.6, b * 0.6, a)),
                    ))
                    .with_children(|h| {
                        h.spawn((
                            Name::new("InvTitle"),
                            Text::new("Inventory"),
                            TextFont { font_size: 12.0, ..default() },
                            TextColor(Color::srgba(0.85, 0.85, 0.90, 0.90)),
                        ));
                        h.spawn((
                            Name::new("InvCloseBtn"),
                            Button,
                            Node {
                                width: Val::Px(22.0),
                                height: Val::Px(22.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BorderColor::from(Color::srgba(0.5, 0.1, 0.1, 0.7)),
                            BackgroundColor(Color::srgba(0.22, 0.05, 0.05, 0.85)),
                            UiAction::Trigger("close_inventory".into()),
                        ))
                        .with_children(|b| {
                            if let Some(ref tex) = close_icon_handle {
                                b.spawn((
                                    Name::new("CloseBtnIcon"),
                                    Node { width: Val::Px(14.0), height: Val::Px(14.0), ..default() },
                                    ImageNode { image: tex.clone(), color: Color::srgba(0.90, 0.60, 0.60, 1.0), ..default() },
                                ));
                            } else {
                                b.spawn((
                                    Name::new("CloseBtnText"),
                                    Text::new("\u{2715}"),
                                    TextFont { font_size: 11.0, ..default() },
                                    TextColor(Color::srgba(0.90, 0.60, 0.60, 1.0)),
                                ));
                            }
                        });
                    });

                    // ── Slot grid ─────────────────────────────────────────────────────
                    p.spawn((
                        Name::new("InvSlotGrid"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            padding: UiRect::all(Val::Px(8.0)),
                            column_gap: Val::Px(slot_gap),
                            row_gap: Val::Px(slot_gap),
                            ..default()
                        },
                    ))
                    .with_children(|p| {
                        for row in 0..rows {
                            for col in 0..columns {
                                let idx = (row * columns + col) as usize;
                                let mut slot_cmd = p.spawn((
                                    Name::new(format!("Slot:{}", idx)),
                                    // A Button (no UiAction) so the slot gets an `Interaction`: `inventory_slot_click_system` reads it.
                                    Button,
                                    Node {
                                        width: Val::Px(slot_size),
                                        height: Val::Px(slot_size),
                                        ..default()
                                    },
                                    BackgroundColor(if idx < ctx_bag_slots { crate::capabilities::inventory::SLOT_BG } else { crate::capabilities::inventory::SLOT_BG_DEAD }),
                                    InventorySlotMarker { slot_index: idx },
                                ));
                                slot_cmd.with_children(|slot_parent| {
                                    // Normal icon (ImageNode) — shown when item has no icon_color.
                                    if let Some((ref tex, ref layout)) = slot_atlas {
                                        let t = tex.clone();
                                        let l = layout.clone();
                                        slot_parent.spawn((
                                            Name::new("SlotIcon"),
                                            Node {
                                                position_type: PositionType::Absolute,
                                                width: Val::Px(slot_size - 6.0),
                                                height: Val::Px(slot_size - 6.0),
                                                top: Val::Px(3.0),
                                                left: Val::Px(3.0),
                                                ..default()
                                            },
                                            ImageNode {
                                                image: t,
                                                texture_atlas: Some(TextureAtlas {
                                                    layout: l,
                                                    index: 0,
                                                }),
                                                color: Color::WHITE,
                                                ..default()
                                            },
                                            Visibility::Hidden,
                                            InventorySlotIconMarker { slot_index: idx },
                                        ));
                                    }
                                    // Label — spawned after icons so it renders on top.
                                    slot_parent.spawn((
                                        Name::new("SlotLabel"),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            bottom: Val::Px(2.0),
                                            right: Val::Px(2.0),
                                            ..default()
                                        },
                                        Text::new(""),
                                        TextFont { font_size, ..default() },
                                        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
                                        crate::capabilities::inventory::InventorySlotLabelMarker { slot_index: idx },
                                    ));
                                });
                            }
                        }
                    });
                    // ── Gold footer ───────────────────────────────────────────────
                    p.spawn((
                        Name::new("InvGoldFooter"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            width: Val::Percent(100.0),
                            padding: UiRect::new(Val::Px(6.0), Val::Px(6.0), Val::Px(4.0), Val::Px(2.0)),
                            border: UiRect::top(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor::from(Color::srgba(0.6, 0.5, 0.1, 0.3)),
                    )).with_children(|footer| {
                        footer.spawn((
                            Name::new("SlotCountLabel"),
                            Text::new(crate::capabilities::inventory::slot_count_text(0, ctx_bag_slots)),
                            TextFont { font_size, ..default() },
                            TextColor(crate::capabilities::inventory::SLOT_COUNT_COLOR),
                            crate::capabilities::inventory::SlotCountLabelMarker,
                        ));
                        footer.spawn((
                            Name::new("GoldLabel"),
                            Text::new("Gold: 0"),
                            TextFont { font_size, ..default() },
                            TextColor(Color::srgba(0.95, 0.85, 0.35, 1.0)),
                            crate::capabilities::inventory::GoldLabelMarker {
                                stat_key: "gold".to_string(),
                            },
                        ));
                    });
                    // The bag menu: hidden until a slot is clicked, then re-parented under that slot (capabilities/slot_menu.rs).
                    crate::capabilities::slot_menu::spawn_slot_menu(p, columns, rows, slot_size, font_size);
                    // The strip shown while the player is putting an item on the action bar (item system S6).
                    crate::capabilities::bar_assign::spawn_assign_strip(p, font_size);
                })
                .id();
            inventory_ui.inventory_panel = Some(entity);
        }
        UiNodeDef::ShopPanel(panel) => {
            use crate::capabilities::inventory::ShopPanelMarker;
            let (r, g, b, a) = panel.background_color;
            let visibility = if panel.initially_hidden { Visibility::Hidden } else { Visibility::Visible };
            let font_size = panel.font_size;
            let close_icon_handle: Option<Handle<Image>> = asset_catalog.textures.get("ui/cross")
                .map(|p| asset_server.load(p.clone()));
            let mut panel_node = node;
            panel_node.flex_direction = FlexDirection::Column;
            // No outer padding and no row_gap here — matching InventoryPanel/ContainerPanel,
            // whose header rows and content areas sit flush against the panel edge, pad
            // themselves internally, and rely on that internal padding alone for header/content
            // separation. (Previously `padding: UiRect::all(Val::Px(10.0))` plus this `row_gap`
            // inset and over-spaced the whole panel relative to the other two.)
            let entity = parent
                .spawn((
                    Name::new(format!("ShopPanel: {}", panel.id)),
                    UiNodeId(panel.id.clone()),
                    panel_node,
                    BackgroundColor(Color::srgba(r, g, b, a)),
                    visibility,
                    ShopPanelMarker { font_size },
                    GlobalZIndex(99),
                    Interaction::default(),
                    bevy::ui::FocusPolicy::Block,
                ))
                .with_children(|p| {
                    // Header row: title + inline close button (child of panel so it hides together).
                    // Padding matches InvHeader/ContainerHeader exactly for visual consistency.
                    p.spawn((
                        Name::new("ShopHeader"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            width: Val::Percent(100.0),
                            padding: UiRect::new(
                                Val::Px(8.0), Val::Px(6.0), Val::Px(4.0), Val::Px(4.0),
                            ),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(r * 0.6, g * 0.6, b * 0.6, a)),
                    ))
                    .with_children(|h| {
                        h.spawn((
                            Name::new("ShopTitle"),
                            Text::new("Shop"),
                            TextFont { font_size: 12.0, ..default() },
                            TextColor(Color::srgba(0.85, 0.80, 0.95, 0.90)),
                        ));
                        h.spawn((
                            Name::new("ShopCloseBtn"),
                            Button,
                            Node {
                                width: Val::Px(22.0),
                                height: Val::Px(22.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BorderColor::from(Color::srgba(0.5, 0.1, 0.1, 0.7)),
                            BackgroundColor(Color::srgba(0.22, 0.05, 0.05, 0.85)),
                            UiAction::Trigger("close_shop".into()),
                        ))
                        .with_children(|b| {
                            if let Some(ref tex) = close_icon_handle {
                                b.spawn((
                                    Name::new("CloseBtnIcon"),
                                    Node { width: Val::Px(14.0), height: Val::Px(14.0), ..default() },
                                    ImageNode { image: tex.clone(), color: Color::srgba(0.90, 0.60, 0.60, 1.0), ..default() },
                                ));
                            } else {
                                b.spawn((
                                    Name::new("CloseBtnText"),
                                    Text::new("\u{2715}"),
                                    TextFont { font_size: 11.0, ..default() },
                                    TextColor(Color::srgba(0.90, 0.60, 0.60, 1.0)),
                                ));
                            }
                        });
                    });
                    // Entries area — `OpenShop` despawns only this node's children each time
                    // the shop opens, leaving the header + close button intact.
                    p.spawn((
                        Name::new("ShopEntries"),
                        Node {
                            flex_direction: FlexDirection::Column,
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            row_gap: Val::Px(4.0),
                            padding: UiRect::all(Val::Px(8.0)),
                            ..default()
                        },
                        crate::capabilities::inventory::ShopEntriesContainerMarker,
                    ));
                })
                .id();
            inventory_ui.shop_panel = Some(entity);
        }
        UiNodeDef::ContainerPanel(panel) => {
            use crate::capabilities::inventory::{
                ContainerPanelMarker, ContainerSlotMarker, ContainerSlotIconMarker,
            };
            let (r, g, b, a) = panel.background_color;
            let columns = panel.columns;
            let rows = panel.rows;
            let slot_size = panel.slot_size;
            let slot_gap = panel.slot_gap;
            let font_size = panel.font_size;
            let close_icon_handle: Option<Handle<Image>> = asset_catalog.textures.get("ui/cross")
                .map(|p| asset_server.load(p.clone()));

            // Pre-load icon atlases (same pattern as InventoryPanel).
            container_ui.icon_atlases.clear();
            container_ui.panel_icon_sheet = panel.icon_sheet.clone();
            let mut sheet_keys: Vec<String> = Vec::new();
            if let Some(ref key) = panel.icon_sheet {
                if !sheet_keys.contains(key) { sheet_keys.push(key.clone()); }
            }
            if let Some(layouts) = atlas_layouts.as_mut() {
                for key in &sheet_keys {
                    if let Some(path) = asset_catalog.textures.get(key.as_str()).cloned() {
                        let layout = layouts.add(TextureAtlasLayout::from_grid(
                            UVec2::splat(panel.icon_cell_size),
                            panel.icon_cols,
                            panel.icon_rows,
                            None,
                            None,
                        ));
                        let tex: Handle<Image> = asset_server.load(path);
                        container_ui.icon_atlases.insert(key.clone(), (tex, layout));
                    }
                }
            }

            let slot_atlas: Option<(Handle<Image>, Handle<TextureAtlasLayout>)> =
                panel.icon_sheet.as_deref()
                    .and_then(|key| container_ui.icon_atlases.get(key))
                    .map(|(t, l)| (t.clone(), l.clone()));

            let mut panel_node = node;
            panel_node.flex_direction = FlexDirection::Column;

            let entity = parent
                .spawn((
                    Name::new(format!("ContainerPanel: {}", panel.id)),
                    UiNodeId(panel.id.clone()),
                    panel_node,
                    BackgroundColor(Color::srgba(r, g, b, a)),
                    Visibility::Hidden,
                    ContainerPanelMarker { columns, rows, font_size },
                    GlobalZIndex(99),
                    Interaction::default(),
                    bevy::ui::FocusPolicy::Block,
                ))
                .with_children(|p| {
                    // Header: title + close button.
                    p.spawn((
                        Name::new("ContainerHeader"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            width: Val::Percent(100.0),
                            padding: UiRect::new(
                                Val::Px(8.0), Val::Px(6.0), Val::Px(4.0), Val::Px(4.0),
                            ),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(r * 0.6, g * 0.6, b * 0.6, a)),
                    ))
                    .with_children(|h| {
                        h.spawn((
                            Name::new("ContainerTitle"),
                            Text::new("Loot"),
                            TextFont { font_size: 12.0, ..default() },
                            TextColor(Color::srgba(0.85, 0.80, 0.65, 0.90)),
                        ));
                        h.spawn((
                            Name::new("ContainerCloseBtn"),
                            Button,
                            Node {
                                width: Val::Px(22.0),
                                height: Val::Px(22.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BorderColor::from(Color::srgba(0.5, 0.1, 0.1, 0.7)),
                            BackgroundColor(Color::srgba(0.22, 0.05, 0.05, 0.85)),
                            UiAction::Trigger("close_container".into()),
                        ))
                        .with_children(|b| {
                            if let Some(ref tex) = close_icon_handle {
                                b.spawn((
                                    Name::new("CloseBtnIcon"),
                                    Node { width: Val::Px(14.0), height: Val::Px(14.0), ..default() },
                                    ImageNode { image: tex.clone(), color: Color::srgba(0.90, 0.60, 0.60, 1.0), ..default() },
                                ));
                            } else {
                                b.spawn((
                                    Name::new("CloseBtnText"),
                                    Text::new("\u{2715}"),
                                    TextFont { font_size: 11.0, ..default() },
                                    TextColor(Color::srgba(0.90, 0.60, 0.60, 1.0)),
                                ));
                            }
                        });
                    });

                    // Slot grid.
                    p.spawn((
                        Name::new("ContainerSlotGrid"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            padding: UiRect::all(Val::Px(8.0)),
                            column_gap: Val::Px(slot_gap),
                            row_gap: Val::Px(slot_gap),
                            ..default()
                        },
                    ))
                    .with_children(|p| {
                        for row in 0..rows {
                            for col in 0..columns {
                                let idx = (row * columns + col) as usize;
                                let mut slot_cmd = p.spawn((
                                    Name::new(format!("ContainerSlot:{}", idx)),
                                    Node {
                                        width: Val::Px(slot_size),
                                        height: Val::Px(slot_size),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.12, 0.10, 0.08, 0.85)),
                                ));
                                slot_cmd.with_children(|slot_parent| {
                                    // Normal icon (ImageNode) — shown when item has no icon_color.
                                    if let Some((ref tex, ref layout)) = slot_atlas {
                                        let t = tex.clone();
                                        let l = layout.clone();
                                        slot_parent.spawn((
                                            Name::new("SlotIcon"),
                                            Node {
                                                position_type: PositionType::Absolute,
                                                width: Val::Px(slot_size - 6.0),
                                                height: Val::Px(slot_size - 6.0),
                                                ..default()
                                            },
                                            ImageNode {
                                                image: t,
                                                texture_atlas: Some(TextureAtlas {
                                                    layout: l,
                                                    index: 0,
                                                }),
                                                color: Color::WHITE,
                                                ..default()
                                            },
                                            Visibility::Hidden,
                                            ContainerSlotIconMarker { slot_index: idx },
                                        ));
                                    }
                                    // Label — spawned after the icon so it renders on top, and as
                                    // its own absolutely-positioned child (not Text on the slot
                                    // entity itself) so it actually respects a bottom-right
                                    // position, matching InventoryPanel's SlotLabel exactly. Text
                                    // on a node with children doesn't honor that node's own
                                    // justify_content/align_items (those lay out children, not
                                    // this node's own text content) — the previous Text-on-slot
                                    // approach rendered top-left regardless of the FlexEnd/FlexEnd
                                    // style that was set, visibly inconsistent with the inventory
                                    // panel's count labels sitting bottom-right.
                                    slot_parent.spawn((
                                        Name::new("ContainerSlotLabel"),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            bottom: Val::Px(2.0),
                                            right: Val::Px(2.0),
                                            ..default()
                                        },
                                        Text::new(""),
                                        TextFont { font_size, ..default() },
                                        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
                                        ContainerSlotMarker { slot_index: idx },
                                    ));
                                });
                            }
                        }
                    });

                    // Take All button.
                    p.spawn((
                        Name::new("TakeAllBtn"),
                        Button,
                        Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                            margin: UiRect::new(Val::Px(8.0), Val::Px(8.0), Val::Px(0.0), Val::Px(6.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor::from(Color::srgba(0.35, 0.28, 0.10, 0.8)),
                        BackgroundColor(Color::srgba(0.20, 0.16, 0.04, 0.90)),
                        UiAction::Trigger("take_all_from_container".into()),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Name::new("TakeAllText"),
                            Text::new("Take All"),
                            TextFont { font_size: 12.0, ..default() },
                            TextColor(Color::srgba(0.90, 0.82, 0.50, 1.0)),
                        ));
                    });
                })
                .id();
            container_ui.container_panel = Some(entity);
        }
    }
}

/// The scene-wide ambient light for a scene's `lighting:` block.
///
/// Scene-wide ambient is Bevy's `GlobalAmbientLight` *resource*; the `AmbientLight` component is a per-camera
/// override that requires a `Camera` (spawning it as a bare entity does nothing and adds a stray camera). A resource
/// outlives the scene, so the caller inserts this on every Replace load: a scene with no authored ambient resets to
/// Bevy's default (white, 80 cd/m^2) instead of inheriting the previous scene's light. Setting either field authors
/// the light (colour defaults to white, brightness to 150).
fn scene_ambient_light(lighting: Option<&crate::schema::scene_v2::SceneLightingV2>) -> bevy::light::GlobalAmbientLight {
    let Some(l) = lighting.filter(|l| l.ambient.is_some() || l.ambient_brightness.is_some()) else {
        return bevy::light::GlobalAmbientLight::default();
    };
    if let Some(problem) = l.ambient_problem() {
        warn!("{problem}: ignoring both ambient fields and using the default ambient light (white, brightness 80)");
        return bevy::light::GlobalAmbientLight::default();
    }
    let (r, g, b) = l.ambient.unwrap_or((1.0, 1.0, 1.0));
    bevy::light::GlobalAmbientLight {
        color: Color::srgba(r, g, b, 1.0),
        brightness: l.ambient_brightness.unwrap_or(150.0),
        ..default()
    }
}

fn apply_lighting_v2(
    commands: &mut Commands,
    scene: &crate::schema::scene_v2::GameSceneV2,
    project: &ProjectConfig,
    asset_server: &AssetServer,
    images: &mut Assets<Image>,
) {
    // These three are resources, not LevelEntity-tagged entities, so nothing tears them down on a scene change:
    // always write them (default when unauthored) or a 4096 shadow map / a dark ambient leaks into the next scene.
    commands.insert_resource(scene_ambient_light(scene.lighting.as_ref()));
    use crate::schema::scene_v2::SceneLightingV2;
    // An invalid size (zero, not a power of two, or above the 4096 memory cap) warns and falls back to the default.
    // Directional maps are silently rounded or clamped by Bevy anyway; a point map of 0 or above the device limit is a
    // GPU error, which is why the check is enforced here rather than left to Bevy.
    let shadow_size = |size: Option<u32>, field: &str, default: usize| -> usize {
        if let Some(problem) = SceneLightingV2::shadow_map_size_problem(size, field) {
            warn!("{problem}: using the default size instead");
            return default;
        }
        size.map_or(default, |s| s as usize)
    };
    let lighting = scene.lighting.as_ref();
    commands.insert_resource(bevy::light::DirectionalLightShadowMap {
        size: shadow_size(
            lighting.and_then(|l| l.shadow_map_size),
            "shadow_map_size",
            bevy::light::DirectionalLightShadowMap::default().size,
        ),
    });
    commands.insert_resource(bevy::light::PointLightShadowMap {
        size: shadow_size(
            lighting.and_then(|l| l.point_shadow_map_size),
            "point_shadow_map_size",
            bevy::light::PointLightShadowMap::default().size,
        ),
    });

    if let Some(lighting) = &scene.lighting {
        for (i, pl) in lighting.point_lights.iter().enumerate() {
            commands.spawn((
                Name::new(format!("Point Light {}", i)),
                PointLight {
                    color: Color::srgb(pl.color.0, pl.color.1, pl.color.2),
                    intensity: pl.intensity,
                    radius: pl.radius,
                    range: pl.range,
                    shadows_enabled: pl.shadows_enabled,
                    ..default()
                },
                Transform::from_translation(Vec3::new(pl.position.0, pl.position.1, pl.position.2)),
                LevelEntity,
            ));
        }

        if let Some(dl) = &lighting.directional {
            let rot = Quat::from_euler(
                EulerRot::XYZ,
                dl.rotation_euler_deg.0.to_radians(),
                dl.rotation_euler_deg.1.to_radians(),
                dl.rotation_euler_deg.2.to_radians(),
            );
            let mut dir_light = commands.spawn((
                Name::new("Directional Light"),
                DirectionalLight {
                    color: Color::srgba(dl.color.0, dl.color.1, dl.color.2, 1.0),
                    illuminance: dl.intensity,
                    shadows_enabled: dl.shadows_enabled,
                    ..default()
                },
                Transform::from_rotation(rot),
                LevelEntity,
            ));
            // `CascadeShadowConfigBuilder::build` `assert!`s on these three values, which would panic the whole app, so an
            // invalid combination warns and keeps Bevy's default cascades.
            let cascade_problems = dl.cascade_problems();
            for problem in &cascade_problems {
                warn!("{problem}: using Bevy's default shadow cascades instead");
            }
            if cascade_problems.is_empty()
                && (dl.shadow_distance.is_some() || dl.cascade_overlap.is_some() || dl.num_cascades.is_some())
            {
                let mut builder = bevy::light::CascadeShadowConfigBuilder::default();
                if let Some(dist) = dl.shadow_distance {
                    builder.maximum_distance = dist;
                }
                if let Some(overlap) = dl.cascade_overlap {
                    builder.overlap_proportion = overlap;
                }
                if let Some(n) = dl.num_cascades {
                    builder.num_cascades = n as usize;
                }
                dir_light.insert(builder.build());
            }
        }
    }

    // Environment map from project global_environment
    if let Some(env) = &project.global_environment {
        let (d_handle, s_handle) = if env.diffuse_path.is_none() && env.specular_path.is_none() {
            if let Some(fallback) = &env.fallback {
                let img = super::generate_cubemap(fallback);
                let handle = images.add(img);
                (handle.clone(), handle)
            } else {
                (Handle::default(), Handle::default())
            }
        } else {
            let d = env.diffuse_path.as_ref().map(|p| asset_server.load(p)).unwrap_or_default();
            let s = env.specular_path.as_ref().map(|p| asset_server.load(p)).unwrap_or_default();
            (d, s)
        };

        if d_handle != Handle::default() || s_handle != Handle::default() {
            commands.spawn((
                Name::new("Environment Map Light"),
                EnvironmentMapLight {
                    diffuse_map: d_handle,
                    specular_map: s_handle,
                    intensity: env.intensity,
                    ..default()
                },
                LevelEntity,
            ));
        }
    }
}

/// Drains `DynamicStatUiQueue` and spawns `stat_label` / `world_stat_bar` entities for each
/// entry. These are entities created by `Action::Spawn`; scene-placed entities still go through
/// the inline path in `spawn_scene_v2`. Reads `LoadedLabelDepthScale` (the active scene's
/// `label_depth_scale` block, if any) so dynamic spawns inherit the same depth-based scaling as
/// scene-placed widgets — see `resolve_label_depth_scale` in `mod.rs`.
pub fn drain_dynamic_stat_ui_system(
    mut commands: Commands,
    mut queue: ResMut<DynamicStatUiQueue>,
    mut mats: SceneMaterialParams,
    label_depth_scale: Res<crate::runtime::scene_manager::LoadedLabelDepthScale>,
    active_split: Res<crate::runtime::scene_manager::ActiveSplitScreen>,
    dynamic_split: Res<crate::runtime::scene_manager::DynamicSplitConfig>,
    asset_server: Res<AssetServer>,
    asset_catalog: Res<crate::runtime::scene_manager::LoadedAssetCatalog>,
) {
    // Same split-screen rank-duplication gate as the scene-loader's stat label/Ascii bar spawn
    // loops (see `planning/features/split_screen_camera_followups.md` Phase 4) — checks both
    // resources, not just `ActiveSplitScreen`, because a dynamic split that starts (or is
    // currently) merged reports `None` there even though 2 real per-player cameras are alive and
    // will duplicate-visible once split; `DynamicSplitConfig` stays `Some` for the scene's whole
    // lifetime regardless of merge state.
    let is_split_screen = active_split.0.is_some() || dynamic_split.0.is_some();
    for entry in queue.0.drain(..) {
        if let Some((stat_key, sl)) = entry.stat_label {
            let depth_scale = resolve_label_depth_scale(label_depth_scale.0.as_ref(), None);
            let ctx = StatWidgetSpawnCtx {
                meshes: &mut mats.meshes,
                color_materials: mats.color_materials.as_deref_mut(),
                depth_scale,
                is_split_screen,
                atlas_layouts: None,
                asset_server: None,
                asset_catalog: None,
            };
            spawn_stat_label_widget(&mut commands, entry.entity, &stat_key, &sl, &ctx);
        }

        if let Some((stat_key, wb)) = entry.world_stat_bar {
            let depth_scale = resolve_label_depth_scale(label_depth_scale.0.as_ref(), None);
            let mut ctx = StatWidgetSpawnCtx {
                meshes: &mut mats.meshes,
                color_materials: mats.color_materials.as_deref_mut(),
                depth_scale,
                is_split_screen,
                atlas_layouts: mats.atlas_layouts.as_deref_mut(),
                asset_server: Some(&asset_server),
                asset_catalog: Some(&asset_catalog.0),
            };
            spawn_world_stat_bar_widget(&mut commands, entry.entity, &stat_key, &wb, &mut ctx);
        }
    }
}

// ─── Jump velocity helper ─────────────────────────────────────────────────────

/// Standard gravitational acceleration (m/s²), matching Rapier's default.
/// `pub(crate)` so `capabilities/player.rs`'s jump air-grace window (uphill_jump_lock fix) can
/// derive its detach-time estimate from the same constant `resolve_jump_velocity` uses below —
/// keeping the two formulas from silently drifting apart.
pub(crate) const GRAVITY: f32 = 9.81;

fn ui_justify(align: UiTextAlign) -> JustifyContent {
    match align {
        UiTextAlign::Left   => JustifyContent::FlexStart,
        UiTextAlign::Center => JustifyContent::Center,
        UiTextAlign::Right  => JustifyContent::FlexEnd,
    }
}

/// Convert a `JumpConfig` (or `None` → jump own height) to an initial Y velocity.
/// Uses kinematic relation: v = √(2 · g · h).
pub(super) fn resolve_jump_velocity(config: Option<&crate::schema::catalog::JumpConfig>, player_height: f32) -> f32 {
    use crate::schema::catalog::JumpConfig;
    let h = match config {
        None => player_height,
        Some(JumpConfig::Fixed { height }) => *height,
        Some(JumpConfig::RelativeToHeight { percent }) => player_height * percent / 100.0,
    };
    (2.0 * GRAVITY * h).sqrt()
}

/// Warns when a player prefab's jump can never ballistically clear its own ground-detection
/// sensor's combined reach (`collider_radius + ground_cast_length`) — the non-slope-specific
/// instance of the "uphill jump lock" bug class (`planning/features/uphill_jump_lock.md`): even
/// on perfectly flat ground, `player_movement_system`'s downward shape-cast can then never
/// truthfully report "ungrounded", so the jump-reset relies entirely on the bounded
/// `jump_air_grace` fallback (capping at one full jump's airborne duration) rather than a real
/// landing. Not a hard error — the grace fallback keeps this from permanently locking — but worth
/// flagging so a designer can fix the root authoring mismatch (raise `jump`/`double_jump_height`,
/// or lower `ground_cast_length`) instead of relying on the fallback.
pub(super) fn warn_jump_cannot_clear_ground_sensor(
    spawn_id: &str,
    field_name: &str,
    jump_velocity: f32,
    collider_radius: f32,
    ground_cast_length: f32,
) {
    let reach = collider_radius + ground_cast_length;
    let apex = jump_velocity * jump_velocity / (2.0 * GRAVITY);
    // `!(apex > reach)`, not `apex <= reach`: a negative/zero authored jump height (or a
    // negative `RelativeToHeight` percent) makes `resolve_jump_velocity`'s `sqrt` produce NaN,
    // and `NaN <= reach` is false — silently skipping the exact misconfiguration this check
    // exists to catch. `!(NaN > reach)` is true, correctly flagging it.
    if !(apex > reach) {
        warn!(
            "Player '{}': `{}` gives a jump apex of {:.2}m, which does not clear this player's \
             ground-check reach of {:.2}m (collider_radius {:.2}m + ground_cast_length {:.2}m) — \
             the ground sensor may never report \"ungrounded\" even on flat ground, so the jump \
             will only re-arm via a bounded fallback rather than a real landing. Raise `{}` \
             (or `double_jump_height`) or lower `ground_cast_length` to fix this cleanly.",
            spawn_id, field_name, apex, reach, collider_radius, ground_cast_length, field_name
        );
    }
}

/// Warns when a player prefab's `max_walkable_slope_deg` is outside the valid `(0, 90]` range,
/// which silently breaks grounding rather than just mis-tuning it: at or below `0`, no surface is
/// ever walkable (jump then only works via `double_jump`, if enabled at all); above `90`, every
/// surface — however overhanging — counts as walkable. `90.0` itself is the valid, meaningful
/// "disable this check" escape hatch (falls back to proximity-only grounding, this project's
/// pre-fix behavior), not an error. See `MovementConfig.max_walkable_slope_deg`'s doc comment and
/// `planning/features/uphill_jump_lock.md`.
pub(super) fn warn_invalid_walkable_slope_limit(spawn_id: &str, max_walkable_slope_deg: f32) {
    if !(max_walkable_slope_deg > 0.0 && max_walkable_slope_deg <= 90.0) {
        warn!(
            "Player '{}': `max_walkable_slope_deg` is {:.2}, outside the valid (0, 90] range — a \
             value at or below 0 means no surface is ever walkable (jump only works via \
             double_jump, if enabled at all); above 90 makes every surface, however overhanging, \
             count as walkable.",
            spawn_id, max_walkable_slope_deg
        );
    }
}

/// Unlike `max_walkable_slope_deg`, `coyote_time_secs` has no invalid *range* that breaks
/// grounding outright — any non-negative value just makes the debounce buffer bigger or smaller
/// (see `MovementConfig::coyote_time_secs`'s doc comment). It does have a practical upper bound,
/// though not a fixed one: a value large enough relative to the time the ground sensor actually
/// reports "ungrounded" during the jump (narrower than the raw ballistic airtime
/// `2 * jump_velocity / GRAVITY`, since the sensor keeps reading "grounded" for as long as height
/// is at or below `collider_radius + ground_cast_length`) can mask the entire jump/fall,
/// suppressing the airborne animation and `jump_exit` clip — this is jump-height-dependent, so it
/// isn't checked here at load time (no shipped project is anywhere near it at the 0.1s default);
/// `ironhold_cli validate --strict` (`coyote_time_exceeds_jump_airtime`) checks it at design time
/// instead, with no runtime `warn!` counterpart. A
/// negative value is the one case worth flagging unconditionally: it silently launders to a
/// zero-tick buffer (`coyote_ticks()`'s `f32::max` clamp in `capabilities/player.rs`), which is
/// very likely not what a designer typing a negative number intended — most plausibly a sign-flip
/// typo rather than a deliberate "disable" (`0.0` already means that unambiguously).
pub(super) fn warn_negative_coyote_time_secs(spawn_id: &str, coyote_time_secs: f32) {
    if coyote_time_secs < 0.0 {
        warn!(
            "Player '{}': `coyote_time_secs` is {:.3}, which is negative — this silently disables \
             the coyote-time buffer entirely (same as `0.0`) rather than doing anything with the \
             negative value. If you meant to disable it, use `0.0` instead.",
            spawn_id, coyote_time_secs
        );
    }
}

// ─── Nested-prefab child spawner ──────────────────────────────────────────────

/// Holds the asset references needed by `spawn_primitive_children`.
/// Splits out the mutable and read-only slices of `SceneMaterialParams` so we can
/// pass them into a recursive free function without fighting the borrow checker.
pub(crate) struct ChildSpawnCtx<'a> {
    pub(crate) meshes:    &'a mut Assets<Mesh>,
    pub(crate) standard:  &'a mut Assets<StandardMaterial>,
    pub(crate) built_mats: &'a std::collections::HashMap<String, crate::runtime::material_factory::BuiltMaterialHandle>, // det: lookup-only
    pub(crate) custom_mats: &'a Assets<crate::capabilities::custom_material::CustomMaterial>,
    pub(crate) primitive_default_color: Option<(f32, f32, f32)>,
    pub(crate) asset_server:  &'a AssetServer,
    pub(crate) model_spawner: &'a crate::runtime::model_spawner::ModelSpawner,
    pub(crate) fixes: &'a std::collections::HashMap<String, crate::schema::project::TransformFix>, // det: lookup-only
    pub(crate) asset_catalog: &'a crate::schema::catalog::AssetCatalog,
    pub(crate) project_root:  &'a str,
    pub(crate) item_catalog: Option<&'a crate::schema::items::ItemCatalog>,
}

/// Spawns the `children` list of a composite prefab under `parent`, recursing into
/// nested prefab references.  `visiting` tracks the keys currently on the call stack
/// for cycle detection; `depth` enforces a hard nesting limit.
pub(crate) fn spawn_primitive_children(
    commands: &mut Commands,
    parent: Entity,
    children: &[crate::schema::catalog::ChildPrimitiveDef],
    prefab_catalog: &crate::schema::catalog::PrefabCatalog,
    ctx: &mut ChildSpawnCtx<'_>,
    load_errors: &mut Vec<String>,
    entity_id: &str,
    depth: u8,
    visiting: &mut HashSet<String>, // det: lookup-only
    parent_world_tf: Transform,
) {
    const MAX_DEPTH: u8 = 8;

    for child_def in children {
        let child_tf = Transform {
            translation: Vec3::from(child_def.offset),
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                child_def.rotation_euler_deg.0.to_radians(),
                child_def.rotation_euler_deg.1.to_radians(),
                child_def.rotation_euler_deg.2.to_radians(),
            ),
            scale: Vec3::from(child_def.scale),
        };

        // ── Nested prefab reference ───────────────────────────────────────────
        if let Some(nested_key) = &child_def.prefab {
            if depth >= MAX_DEPTH {
                load_errors.push(format!(
                    "entity '{}': nested prefab '{}' exceeds max nesting depth ({}), skipped",
                    entity_id, nested_key, MAX_DEPTH
                ));
                continue;
            }
            if visiting.contains(nested_key.as_str()) {
                load_errors.push(format!(
                    "entity '{}': circular prefab reference detected at '{}', skipped",
                    entity_id, nested_key
                ));
                continue;
            }
            let Some(nested_prefab) = prefab_catalog.prefabs.get(nested_key.as_str()) else {
                load_errors.push(format!(
                    "entity '{}': nested prefab '{}' not found, skipped",
                    entity_id, nested_key
                ));
                continue;
            };

            match nested_prefab.kind {
                PrefabKind::Foliage => {
                    // Foliage nested inside a composite is not supported — skip silently.
                    load_errors.push(format!(
                        "entity '{}': nested prefab '{}' has kind Foliage; foliage cannot be nested inside composite prefabs, skipped",
                        entity_id, nested_key
                    ));
                    continue;
                }
                PrefabKind::Actor | PrefabKind::Prop => {
                    // GLB branch: resolve model path and spawn via the shared instance spawner.
                    let Some(catalog_entry) = ctx.asset_catalog.models.get(&nested_prefab.model) else {
                        load_errors.push(format!(
                            "entity '{}': nested prefab '{}' model key '{}' not found in asset catalog, skipped",
                            entity_id, nested_key, nested_prefab.model
                        ));
                        continue;
                    };
                    let model_path = catalog_entry.path.clone();
                    visiting.insert(nested_key.clone());
                    // Compose the child's world transform from the composite parent's world
                    // transform and the child's local offset/rotation.  We spawn the entity
                    // at this world position WITHOUT parenting it in the Bevy hierarchy.
                    // If we added it as a child first, Rapier would read the entity's
                    // GlobalTransform before TransformPropagate runs — at that moment
                    // GlobalTransform equals the local offset (not the world position) —
                    // and would lock the physics body there permanently.  As a root entity,
                    // GlobalTransform == Transform from day one, so Rapier initialises at
                    // the correct world position.  model_spawner inserts LevelEntity, so
                    // scene cleanup still finds and removes it.
                    let world_child_tf = parent_world_tf.mul_transform(child_tf);
                    spawn_prefab_instance(
                        commands,
                        ctx.asset_server,
                        ctx.model_spawner,
                        ctx.fixes,
                        ctx.project_root,
                        nested_prefab,
                        model_path,
                        world_child_tf,
                        nested_key,
                        &Default::default(),
                        ctx.item_catalog,
                    );
                    visiting.remove(nested_key.as_str());
                }
                PrefabKind::Primitive => {
                    // Primitive branch: anchor + children list or single shape.
                    let anchor = commands.spawn((
                        Name::new(nested_key.clone()),
                        child_tf,
                        Visibility::default(),
                    )).id();
                    commands.entity(parent).add_child(anchor);

                    if !nested_prefab.children.is_empty() {
                        // Composite primitive: recurse into children.
                        visiting.insert(nested_key.clone());
                        spawn_primitive_children(
                            commands, anchor, &nested_prefab.children,
                            prefab_catalog, ctx, load_errors, entity_id, depth + 1, visiting,
                            parent_world_tf.mul_transform(child_tf),
                        );
                        visiting.remove(nested_key.as_str());
                    } else if let Some(nested_shape) = nested_prefab.shape.as_ref() {
                        // Single-shape primitive: build one mesh child under the anchor.
                        let pparams = nested_prefab.primitive.as_ref().cloned().unwrap_or_default();
                        let mesh_h = ctx.meshes.add(build_primitive_mesh(nested_shape, &pparams));
                        let shape_name = format!("{:?}", nested_shape);
                        let built_mat = nested_prefab.material.as_ref()
                            .and_then(|k| ctx.built_mats.get(k));
                        let mesh_entity = match built_mat {
                            Some(crate::runtime::material_factory::BuiltMaterialHandle::Standard(h)) => {
                                commands.spawn((
                                    Name::new(shape_name),
                                    Mesh3d(mesh_h),
                                    MeshMaterial3d(h.clone()),
                                    Transform::IDENTITY,
                                )).id()
                            }
                            Some(crate::runtime::material_factory::BuiltMaterialHandle::Custom(h)) => {
                                let e = commands.spawn((
                                    Name::new(shape_name),
                                    Mesh3d(mesh_h),
                                    MeshMaterial3d(h.clone()),
                                    Transform::IDENTITY,
                                )).id();
                                if ctx.custom_mats.get(h).map(|m| m.unlit).unwrap_or(false) {
                                    commands.entity(e).insert(bevy::light::NotShadowCaster);
                                }
                                e
                            }
                            Some(crate::runtime::material_factory::BuiltMaterialHandle::Terrain(h)) => {
                                commands.spawn((
                                    Name::new(shape_name),
                                    Mesh3d(mesh_h),
                                    MeshMaterial3d(h.clone()),
                                    Transform::IDENTITY,
                                )).id()
                            }
                            None => {
                                let mat_h = ctx.standard.add(
                                    primitive_material(&pparams, ctx.primitive_default_color)
                                );
                                commands.spawn((
                                    Name::new(shape_name),
                                    Mesh3d(mesh_h),
                                    MeshMaterial3d(mat_h),
                                    Transform::IDENTITY,
                                )).id()
                            }
                        };
                        commands.entity(anchor).add_child(mesh_entity);
                    }
                    // else: primitive with no shape and no children — valid empty anchor.
                }
            }
            continue;
        }

        // ── Inline primitive shape ────────────────────────────────────────────
        let child_shape = child_def.shape.as_ref().unwrap();
        let child_mesh_h = ctx.meshes.add(build_primitive_mesh(child_shape, &child_def.primitive));
        let built_mat = child_def.material.as_ref().and_then(|key| ctx.built_mats.get(key));

        let child_entity = match built_mat {
            Some(crate::runtime::material_factory::BuiltMaterialHandle::Standard(h)) => {
                commands.spawn((
                    Name::new(format!("{:?}", child_shape)),
                    Mesh3d(child_mesh_h),
                    MeshMaterial3d(h.clone()),
                    child_tf,
                )).id()
            }
            Some(crate::runtime::material_factory::BuiltMaterialHandle::Custom(h)) => {
                let entity = commands.spawn((
                    Name::new(format!("{:?}", child_shape)),
                    Mesh3d(child_mesh_h),
                    MeshMaterial3d(h.clone()),
                    child_tf,
                )).id();
                if ctx.custom_mats.get(h).map(|m| m.unlit).unwrap_or(false) {
                    commands.entity(entity).insert(bevy::light::NotShadowCaster);
                }
                entity
            }
            Some(crate::runtime::material_factory::BuiltMaterialHandle::Terrain(h)) => {
                commands.spawn((
                    Name::new(format!("{:?}", child_shape)),
                    Mesh3d(child_mesh_h),
                    MeshMaterial3d(h.clone()),
                    child_tf,
                )).id()
            }
            None => {
                let mat_h = ctx.standard.add(
                    primitive_material(&child_def.primitive, ctx.primitive_default_color)
                );
                commands.spawn((
                    Name::new(format!("{:?}", child_shape)),
                    Mesh3d(child_mesh_h),
                    MeshMaterial3d(mat_h),
                    child_tf,
                )).id()
            }
        };
        commands.entity(parent).add_child(child_entity);

        // Static physics collider: child entity gets the collider shape; parent gets
        // RigidBody::Fixed so Rapier treats the children as a compound static body.
        if child_def.primitive.physics {
            if let Some(collider) = build_primitive_collider(child_shape, &child_def.primitive) {
                commands.entity(child_entity).insert(collider);
                commands.entity(parent).insert(RigidBody::Fixed);
            }
        }
    }
}

// ─── Primitive shape helpers ───────────────────────────────────────────────────

pub(crate) fn build_primitive_mesh(shape: &PrimitiveShapeKind, p: &crate::schema::catalog::PrimitiveParams) -> Mesh {
    use bevy::math::primitives as bmp;
    match shape {
        PrimitiveShapeKind::Cuboid => {
            let (x, y, z) = p.size.unwrap_or((3.0, 3.0, 3.0));
            bmp::Cuboid::new(x, y, z).mesh().build()
        }
        PrimitiveShapeKind::Sphere => bmp::Sphere::new(p.radius.unwrap_or(2.0)).mesh().build(),
        PrimitiveShapeKind::Cylinder => bmp::Cylinder::new(
            p.radius.unwrap_or(1.5),
            p.height.unwrap_or(4.0),
        ).mesh().build(),
        PrimitiveShapeKind::Capsule3d => {
            let radius = p.radius.unwrap_or(1.5);
            let total_height = p.height.unwrap_or(4.0);
            let half_length = (total_height / 2.0 - radius).max(0.0);
            bmp::Capsule3d { radius, half_length }.mesh().build()
        }
        PrimitiveShapeKind::Cone => bmp::Cone {
            radius: p.radius.unwrap_or(2.0),
            height: p.height.unwrap_or(4.0),
        }.mesh().build(),
        PrimitiveShapeKind::Torus => bmp::Torus::new(
            p.radius_top.unwrap_or(0.5),  // inner radius
            p.radius.unwrap_or(2.0),      // outer radius
        ).mesh().build(),
        PrimitiveShapeKind::ConicalFrustum => bmp::ConicalFrustum {
            radius_top:    p.radius_top.unwrap_or(1.0),
            radius_bottom: p.radius.unwrap_or(2.0),
            height:        p.height.unwrap_or(4.0),
        }.mesh().build(),
        PrimitiveShapeKind::Plane => {
            let (x, _, z) = p.size.unwrap_or((2.0, 0.0, 2.0));
            bmp::Plane3d::default().mesh().size(x, z).build()
        }
    }
}

/// Returns a Rapier3D static collider matching the given shape, or `None` for shapes
/// without a direct Rapier equivalent (Cone, Torus, ConicalFrustum, Plane).
fn build_primitive_collider(shape: &PrimitiveShapeKind, p: &crate::schema::catalog::PrimitiveParams) -> Option<Collider> {
    match shape {
        PrimitiveShapeKind::Cuboid => {
            let (x, y, z) = p.size.unwrap_or((3.0, 3.0, 3.0));
            Some(Collider::cuboid(x / 2.0, y / 2.0, z / 2.0))
        }
        PrimitiveShapeKind::Sphere => Some(Collider::ball(p.radius.unwrap_or(2.0))),
        PrimitiveShapeKind::Cylinder => Some(Collider::cylinder(
            p.height.unwrap_or(4.0) / 2.0,
            p.radius.unwrap_or(1.5),
        )),
        PrimitiveShapeKind::Capsule3d => {
            let radius = p.radius.unwrap_or(1.5);
            let total_height = p.height.unwrap_or(4.0);
            let half_length = (total_height / 2.0 - radius).max(0.0);
            Some(Collider::capsule_y(half_length, radius))
        }
        _ => None,
    }
}

/// Builds a `StandardMaterial` for a primitive shape.
///
/// Color priority (highest wins):
/// 1. `p.color` — set per-prefab in the prefab catalog RON
/// 2. `project_default` — set via `primitive_default_color` in the project RON
/// 3. Neutral grey `(0.7, 0.7, 0.7)` — engine fallback
pub(crate) fn primitive_material(
    p: &crate::schema::catalog::PrimitiveParams,
    project_default: Option<(f32, f32, f32)>,
) -> StandardMaterial {
    let (r, g, b) = p.color
        .or(project_default)
        .unwrap_or((0.7, 0.7, 0.7));
    StandardMaterial {
        base_color: Color::srgb(r, g, b),
        perceptual_roughness: p.roughness.unwrap_or(0.5),
        metallic: p.metallic.unwrap_or(0.0),
        ..default()
    }
}

/// Warms the asset server cache for all audio files in the current project's catalog.
/// Runs once per scene load (triggered by `SceneEvent::Ready`) so audio handles are live
/// before the player can interact, eliminating the first-play I/O delay.
pub fn preload_audio_system(
    mut events: MessageReader<SceneEvent>,
    asset_catalog: Res<LoadedAssetCatalog>,
    asset_server: Res<AssetServer>,
    mut audio_handles: ResMut<LoadedAudioHandles>,
) {
    for event in events.read() {
        if matches!(event, SceneEvent::Ready(_)) {
            audio_handles.0.clear();
            for entry in asset_catalog.0.audio.values() {
                let handle: Handle<bevy::audio::AudioSource> = asset_server.load(entry.path.clone());
                audio_handles.0.push(handle);
            }
            if !audio_handles.0.is_empty() {
                info!("Audio preload: {} file(s) warmed up", audio_handles.0.len());
            }
        }
    }
}

pub fn preload_decals_system(
    mut events: MessageReader<SceneEvent>,
    asset_catalog: Res<LoadedAssetCatalog>,
    asset_server: Res<AssetServer>,
    mut decal_handles: ResMut<LoadedDecalHandles>,
) {
    for event in events.read() {
        if matches!(event, SceneEvent::Ready(_)) {
            decal_handles.0.clear();
            for path in asset_catalog.0.decals.values() {
                let handle: Handle<Image> = asset_server.load(path.clone());
                decal_handles.0.push(handle);
            }
            if !decal_handles.0.is_empty() {
                info!("Decal preload: {} texture(s) warmed up", decal_handles.0.len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::catalog::PrimitiveParams;

    fn color_of(mat: &StandardMaterial) -> (f32, f32, f32) {
        let c = mat.base_color.to_srgba();
        (
            (c.red   * 1000.0).round() / 1000.0,
            (c.green * 1000.0).round() / 1000.0,
            (c.blue  * 1000.0).round() / 1000.0,
        )
    }

    #[test]
    fn primitive_material_prefab_color_wins_over_all() {
        let p = PrimitiveParams {
            color: Some((1.0, 0.0, 0.0)),
            ..Default::default()
        };
        let mat = primitive_material(&p, Some((0.0, 1.0, 0.0)));
        assert_eq!(color_of(&mat), (1.0, 0.0, 0.0), "prefab color must take priority");
    }

    #[test]
    fn primitive_material_project_default_wins_over_grey() {
        let p = PrimitiveParams::default(); // no color set
        let mat = primitive_material(&p, Some((0.2, 0.4, 0.8)));
        assert_eq!(color_of(&mat), (0.2, 0.4, 0.8), "project default must win over grey fallback");
    }

    #[test]
    fn primitive_material_falls_back_to_grey_when_no_defaults() {
        let p = PrimitiveParams::default();
        let mat = primitive_material(&p, None);
        assert_eq!(color_of(&mat), (0.7, 0.7, 0.7), "should fall back to neutral grey");
    }

    #[test]
    fn primitive_material_roughness_and_metallic_defaults() {
        let p = PrimitiveParams::default();
        let mat = primitive_material(&p, None);
        assert!((mat.perceptual_roughness - 0.5).abs() < 1e-6);
        assert!((mat.metallic - 0.0).abs() < 1e-6);
    }

    #[test]
    fn primitive_material_roughness_and_metallic_overrides() {
        let p = PrimitiveParams {
            roughness: Some(0.1),
            metallic: Some(0.9),
            ..Default::default()
        };
        let mat = primitive_material(&p, None);
        assert!((mat.perceptual_roughness - 0.1).abs() < 1e-6);
        assert!((mat.metallic - 0.9).abs() < 1e-6);
    }
}

#[cfg(test)]
mod seat_warning_tests {
    use super::*;

    fn scene(ron_text: &str) -> GameSceneV2 {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(ron_text)
            .expect("scene parses")
    }

    fn open(slots: &[u32]) -> super::super::OpenSeats {
        super::super::OpenSeats(
            slots.iter().map(|s| super::super::OpenSeat { slot: *s, prefab_key: "hero".into(), model_path: "m.glb".into(), spawn_point: "p".into() }).collect(),
        )
    }

    const BAR_P2: &str = r#"(schema_version: 2, entities: [], ui: [ActionBar((id: "bar", seat: "p2", slots: []))]"#;

    #[test]
    fn a_bar_for_a_seat_nobody_fills_warns_naming_the_seat() {
        let s = scene(&format!("{BAR_P2})"));
        let w = action_bar_seat_warnings(&s, &[0], &open(&[]));
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("ActionBar 'bar' is for seat p2") && w[0].contains("seat: \"p2\""), "{}", w[0]);
    }

    #[test]
    fn a_placed_player_in_the_seat_silences_it() {
        assert!(action_bar_seat_warnings(&scene(&format!("{BAR_P2})")), &[0, 1], &open(&[])).is_empty());
    }

    /// The seat fills later through `JoinPlayer`: an open seat (a `seats:` entry) for p2 is enough, so no warning.
    #[test]
    fn a_seat_a_hot_join_can_fill_later_does_not_warn() {
        let s = scene(&format!("{BAR_P2})"));
        assert!(action_bar_seat_warnings(&s, &[0], &open(&[1])).is_empty());
        assert_eq!(action_bar_seat_warnings(&s, &[0], &open(&[2])).len(), 1, "an open seat p3 cannot fill the bar of p2");
    }

    /// A scene that places no player (its players come from `Spawn`) is not judged here.
    #[test]
    fn a_scene_without_placed_players_is_skipped() {
        assert!(action_bar_seat_warnings(&scene(&format!("{BAR_P2})")), &[], &open(&[])).is_empty());
    }
}
