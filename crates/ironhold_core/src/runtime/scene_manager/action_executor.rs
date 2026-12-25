use bevy::prelude::*;
use bevy::audio::AudioSinkPlayback;
use crate::ProjectRoot;
use crate::schema::*;
use crate::schema::scene_v2::GameSceneV2;
use crate::schema::stats::{ActiveModifier, StackRule};
use crate::runtime::messages::*;
use crate::runtime::actions::ActionQueue;
use crate::capabilities::animation_resolver::{AnimationRequests, AnimationRequest};
use crate::capabilities::camera::{MAX_SPLIT_PLAYERS, CameraBlendState};
use crate::capabilities::inventory::PanelKind;
use crate::schema::camera::CameraModeDef;
use crate::capabilities::damage_popup::DamagePopup;
use crate::capabilities::particle::QueuedParticleEffect;
use super::{
    BackgroundMusic, LevelEntity, LoadedAssetCatalog, OverlayEntity, PendingSceneLoadMode,
    SceneHandleV2, SceneStateParams, SpawnParams, SpawnId, WorldLabel, WorldLabelRank,
    resolve_project_path,
};
use super::entity_spawner::{assemble_player_config, apply_camera_mode};

pub fn action_executor_system(
    mut commands: Commands,
    mut action_queue: ResMut<ActionQueue>,
    asset_server: Res<AssetServer>,
    mut next_state: ResMut<NextState<AppState>>,
    mut quit: super::QuitParams,
    mut scene_events: MessageWriter<SceneEvent>,
    mut animation_requests: Query<(&mut AnimationRequests, Option<&SpawnId>)>,
    project_root: Res<ProjectRoot>,
    asset_catalog: Res<LoadedAssetCatalog>,
    mut spawn_params: SpawnParams,
    mut debug: ResMut<crate::DebugState>,
    mut global_volume: Option<ResMut<bevy::audio::GlobalVolume>>,
    mut bg_music_query: Query<(Entity, Option<&mut bevy::audio::AudioSink>, Option<&bevy::audio::PlaybackSettings>), With<BackgroundMusic>>,
    overlay_entities: Query<Entity, With<OverlayEntity>>,
    mut scene_state: SceneStateParams,
    mut game_events: MessageWriter<GameEvent>,
) {
    while let Some(action) = action_queue.pop() {
        if let Some(log) = scene_state.executed_log.as_mut() {
            log.0.push(action.clone());
        }
        debug.last_action = format!("{:?}", action);
        match action {
            Action::LoadScene(path) => {
                // Notify rules that the current scene is about to be replaced.
                if !debug.scene.is_empty() {
                    scene_events.write(SceneEvent::Unloading(debug.scene.clone()));
                }
                scene_state.current_target.0 = None;
                crate::capabilities::targeting::clear_target_vars(&mut scene_state.game_vars);
                scene_state.preloaded.0.clear();
                scene_state.preloaded_glbs.0.clear();
                // Delayed events, queued spawns and particles of the old scene; the Replace teardown clears them again (`scene_replace.rs`).
                super::reset_scene_bound_queues(
                    &mut scene_state.delayed_events,
                    &mut spawn_params.pending_spawns,
                    &mut spawn_params.player_slots,
                    &mut spawn_params.pending_particles,
                    &mut scene_state.particle_pool,
                );
                *scene_state.replace_load = super::ReplaceLoad::Requested;
                scene_state.active_dialogue.clear();
                scene_state.inventory_ui.open_panels.clear();
                scene_state.merchant_stock.0.clear();
                scene_state.inventory_ui.active_merchant_id = None;
                scene_state.container_ui.active_container = None;
                commands.insert_resource(crate::runtime::scene_manager::LoadedTargetIndicator(None));
                commands.insert_resource(crate::runtime::scene_manager::LoadedTargetHud(None));
                commands.insert_resource(crate::runtime::scene_manager::ActiveViewBox(None));
                commands.insert_resource(crate::runtime::scene_manager::ActiveSplitScreen(None));
                commands.insert_resource(crate::runtime::scene_manager::DynamicSplitConfig(None));
                commands.insert_resource(crate::runtime::scene_manager::ActiveSplitSlotCount(None));
                commands.insert_resource(crate::runtime::scene_manager::TargetRingVisibilityMode::AllViewports);
                commands.insert_resource(crate::runtime::scene_manager::SuppressPlayerCameras(false));
                *scene_state.load_mode = PendingSceneLoadMode::Replace;
                let resolved = resolve_project_path(&project_root.0, &path);
                info!("Executing Action::LoadScene: {}", resolved);
                let handle: Handle<GameSceneV2> = asset_server.load(resolved.clone());
                commands.insert_resource(SceneHandleV2(handle));
                scene_events.write(SceneEvent::Requested(resolved));
                next_state.set(AppState::LoadingScene);
            }
            Action::LoadSceneOverlay(path) => {
                if scene_state.replace_load.is_pending() {
                    warn!("LoadSceneOverlay {path:?} ignored: a scene load is pending (an overlay load shares its scene handle); load the overlay from the new scene's `scene.ready` rule");
                    continue;
                }
                *scene_state.load_mode = PendingSceneLoadMode::Overlay;
                let resolved = resolve_project_path(&project_root.0, &path);
                info!("Executing Action::LoadSceneOverlay: {}", resolved);
                let handle: Handle<GameSceneV2> = asset_server.load(resolved.clone());
                commands.insert_resource(SceneHandleV2(handle));
                scene_events.write(SceneEvent::Requested(resolved));
            }
            Action::UnloadOverlay => {
                info!("Executing Action::UnloadOverlay");
                // try_despawn: only overlay roots are OverlayEntity-tagged (descendants aren't,
                // so recursion is fine) — but this shares its query snapshot with
                // ToggleOverlay's close branch below and scene_loader.rs's own overlay sweep;
                // two of those queued in the same frame would double-despawn the same root.
                for entity in overlay_entities.iter() {
                    commands.entity(entity).try_despawn();
                }
            }
            Action::ToggleOverlay(path) => {
                if scene_state.replace_load.is_pending() {
                    warn!("ToggleOverlay {path:?} ignored: a scene load is pending (an overlay load shares its scene handle)");
                    continue;
                }
                if overlay_entities.is_empty() {
                    // No overlay active — load it.
                    *scene_state.load_mode = PendingSceneLoadMode::Overlay;
                    let resolved = resolve_project_path(&project_root.0, &path);
                    info!("Action::ToggleOverlay: opening overlay {}", resolved);
                    let handle: Handle<GameSceneV2> = asset_server.load(resolved.clone());
                    commands.insert_resource(SceneHandleV2(handle));
                    scene_events.write(SceneEvent::Requested(resolved));
                } else {
                    // Overlay is active — dismiss it.
                    info!("Action::ToggleOverlay: closing overlay");
                    for entity in overlay_entities.iter() {
                        commands.entity(entity).try_despawn();
                    }
                }
            }
            a @ (Action::SignIn
            | Action::SignOut
            | Action::SubmitScore { .. }
            | Action::FetchLeaderboard { .. }
            | Action::ListLobbies
            | Action::CreateLobby { .. }
            | Action::JoinLobby { .. }
            | Action::LeaveLobby
            | Action::StartLobby) => {
                crate::runtime::backend::dispatch_backend_action(
                    &a,
                    &mut scene_state.backend_hub,
                    &mut scene_state.game_vars,
                    &mut game_events,
                );
            }
            Action::Quit => {
                // No `cfg` here: the runner says whether the app can close (`QuitSupport`).
                if quit.support.0 {
                    info!("Executing Action::Quit");
                    quit.exit.write(AppExit::Success);
                } else {
                    // A browser tab cannot close itself; exiting would only freeze the frame loop. Tell the rules instead.
                    info!("Action::Quit ignored: this runner cannot quit; emitting app.quit_unsupported");
                    game_events.write(GameEvent::Trigger("app.quit_unsupported".to_string()));
                }
            }
            Action::ClearInventory => {
                super::item_actions::clear_inventory(&mut scene_state);
            }
            Action::Log(msg) => {
                info!("Action::Log: {}", msg);
            }
            Action::Spawn { prefab, id, position, spawn_point, yaw_deg, at_entity, seat } => {
                let Some(prefab_def) = spawn_params.prefab_catalog.0.prefabs.get(&prefab) else {
                    warn!("Action::Spawn: prefab {:?} not found in catalog", prefab);
                    continue;
                };
                // Reject a primitive-shaped player prefab unconditionally, BEFORE the model
                // lookup below — not just when that lookup happens to fail. `model: ""` is only
                // a convention for `kind: Primitive` prefabs (schema/catalog.rs), not enforced;
                // a primitive player prefab that also sets a resolvable `model` key would
                // otherwise sail past the lookup, get assembled with
                // `PlayerModelSource::Primitive`, and panic at spawn time (`spawn_player_entity`
                // always passes `None` for `PrimitivePlayerCtx` on this path — debug-detective
                // finding, player_model_source_unification.md). Dynamic (character-select) spawn
                // of a primitive-bodied player is v3-deferred, regardless of what `model` is set to.
                if prefab_def.kind == crate::schema::catalog::PrefabKind::Primitive
                    && prefab_def.is_player()
                {
                    warn!(
                        "Action::Spawn: primitive-shaped player prefab '{}' can't be spawned \
                         dynamically (via character-select/Action::Spawn) yet — only the \
                         immediate scene-load path supports primitive players in v1. Use a \
                         GLB (Actor-kind) player prefab for character-select, or place this \
                         player directly in the scene's `entities:` list instead.",
                        prefab
                    );
                    continue;
                }
                let Some(model_entry) = asset_catalog.0.models.get(&prefab_def.model) else {
                    warn!("Action::Spawn: model key {:?} not found in asset catalog", prefab_def.model);
                    continue;
                };
                let model_path = model_entry.path.clone();
                let prefab_def = prefab_def.clone();

                // `{new_id}` inside an authored id resolves to a fresh, monotonically increasing
                // counter value -- lets a designer compose an id (e.g. "{self}_corpse_{new_id}")
                // that won't collide with an earlier spawn from the same source, without relying
                // on a fixed, reused literal. Shares the same counter as the no-id-given fallback
                // below -- it does not guard against colliding with a hand-authored literal id of
                // the same shape (see the doc comment on Action::Spawn).
                let spawn_id = match id {
                    Some(raw) if raw.contains("{new_id}") => {
                        spawn_params.registry.counter += 1;
                        raw.replace("{new_id}", &spawn_params.registry.counter.to_string())
                    }
                    Some(raw) => raw,
                    None => {
                        spawn_params.registry.counter += 1;
                        format!("{}_{}", prefab, spawn_params.registry.counter)
                    }
                };
                // The seat is checked here, first, before anything else is logged about this spawn (`PlayerSlots`, one table for live and reserved seats);
                // it is reserved further down, once nothing can skip the spawn any more (so a skipped spawn never leaks a reservation).
                // `Spawn` without `seat:` means p1. A seat that is filled or reserved (a live player, an earlier `Spawn` in this action list, a
                // terrain-deferred player) refuses the spawn: a spawn never moves to another seat. `Action::Despawn` frees its seat at once, so
                // Despawn-then-Spawn in one list works.
                let player_slot: Option<u32> = if prefab_def.is_player() {
                    let wanted = seat.map(|s| s.index()).unwrap_or(0);
                    if spawn_params.player_slots.is_taken(wanted) {
                        warn!(
                            "Action::Spawn: seat {} is already filled, so '{}' (prefab '{prefab}') is not spawned. Despawn that player first, or give the Spawn another seat.",
                            crate::schema::seat_name(wanted),
                            spawn_id
                        );
                        continue;
                    }
                    Some(wanted)
                } else {
                    if let Some(seat) = seat {
                        warn!(
                            "Action::Spawn: seat: \"{seat}\" is only for a player (a prefab tagged \"player\"), and prefab '{prefab}' is not one; the seat is ignored."
                        );
                    }
                    None
                };
                // A leftover `{` means a substitution token was never resolved -- most likely
                // `{new_id}` misspelled, or `{self}`/`{target}` authored somewhere that doesn't
                // resolve them (e.g. a dialogue choice's do_actions, or a global
                // state_machine.ron rule for `{self}`). Baking literal braces into a live spawn
                // id silently produces the exact collision-prone id this feature exists to avoid.
                if spawn_id.contains('{') {
                    warn!(
                        "Action::Spawn: id {:?} still contains an unresolved '{{...}}' token after \
                         substitution -- check for a typo'd {{new_id}}, or {{self}}/{{target}} used \
                         somewhere they don't resolve (e.g. dialogue do_actions)",
                        spawn_id
                    );
                }
                // Collision guard: registry.entities silently overwrites on a repeated id
                // (pre-existing behavior, see test_spawn_id_collision_orphans_old_entity), which
                // orphans the earlier entity rather than failing loudly. {new_id} only guarantees
                // uniqueness among counter-derived ids, not against a hand-authored literal of the
                // same shape, so this is the diagnostic that catches the remaining collision risk.
                if spawn_params.registry.entities.contains_key(&spawn_id) {
                    warn!(
                        "Action::Spawn: id {:?} is already registered to another live entity -- \
                         the earlier entity will be orphaned (no longer reachable by Despawn/\
                         SetEntityVisible/etc.), only the registry entry is overwritten",
                        spawn_id
                    );
                }

                if position.is_some() && spawn_point.is_some() {
                    warn!(
                        "Action::Spawn '{}': both position and spawn_point are set; position wins",
                        spawn_id
                    );
                }
                if at_entity.is_some() && (position.is_some() || spawn_point.is_some()) {
                    // debug!, not warn! — authoring a position/spawn_point fallback alongside
                    // at_entity is the documented, encouraged safe pattern (it's what makes the
                    // "unresolvable at_entity" case degrade to a known position instead of
                    // skipping the spawn entirely), not a misconfiguration. Warning on the
                    // correct usage every time would be spurious noise (system-architect finding).
                    debug!(
                        "Action::Spawn '{}': both at_entity and position/spawn_point are set; at_entity wins",
                        spawn_id
                    );
                }
                let fallback_pos = if let Some(pos) = position {
                    Some(pos)
                } else if let Some(ref name) = spawn_point {
                    match spawn_params.spawn_points.0.get(name.as_str()) {
                        Some(&pt) => Some(pt),
                        None => {
                            warn!("Action::Spawn: spawn_point {:?} not found in scene, using origin", name);
                            Some((0.0, 0.0, 0.0))
                        }
                    }
                } else {
                    None
                };
                // `at_entity` resolves both position and facing from a live entity's
                // GlobalTransform (same SpawnRegistry lookup SpawnEffect's `entity` field uses) —
                // it takes precedence over position/spawn_point/yaw_deg entirely, since the caller
                // doesn't know its own current yaw to also write a matching `yaw_deg`. Unlike a
                // missing spawn_point (which falls back to the origin), an unresolvable
                // `at_entity` with no other position given skips the spawn outright — placing a
                // dynamically-important entity (e.g. a lootable corpse) at the origin would be
                // worse than not spawning it at all.
                let at_entity_transform = at_entity.as_ref().and_then(|target_id| {
                    spawn_params.registry.entities.get(target_id)
                        .and_then(|e| scene_state.global_transforms.get(*e).ok())
                        .map(|gt| gt.compute_transform())
                });
                let transform = if let Some(tf) = at_entity_transform {
                    tf
                } else if at_entity.is_some() {
                    let Some((sx, sy, sz)) = fallback_pos else {
                        warn!(
                            "Action::Spawn: at_entity {:?} not found and no position/spawn_point \
                             fallback given; skipping spawn",
                            at_entity
                        );
                        continue;
                    };
                    warn!(
                        "Action::Spawn: at_entity {:?} not found in registry; falling back to \
                         position/spawn_point",
                        at_entity
                    );
                    Transform::from_xyz(sx, sy, sz)
                        .with_rotation(Quat::from_rotation_y(yaw_deg.unwrap_or(0.0).to_radians()))
                } else {
                    let (sx, sy, sz) = fallback_pos.unwrap_or((0.0, 0.0, 0.0));
                    Transform::from_xyz(sx, sy, sz)
                        .with_rotation(Quat::from_rotation_y(yaw_deg.unwrap_or(0.0).to_radians()))
                };

                info!(
                    "Action::Spawn: queued '{}' (prefab: {}) at ({:.1}, {:.1}, {:.1})",
                    spawn_id, prefab, transform.translation.x, transform.translation.y, transform.translation.z
                );

                // Detect player-tagged prefabs and assemble a PlayerConfig so the drain
                // system calls spawn_player_entity (camera + controller) instead of the
                // normal spawn_prefab_instance path.
                let mut player_config = if prefab_def.is_player() {
                    Some(assemble_player_config(
                        &prefab_def,
                        &prefab,
                        &spawn_id,
                        Some(model_path.clone()),
                        (transform.translation.x, transform.translation.y, transform.translation.z),
                        spawn_params.nameplate_config.player_enabled,
                        seat,
                    ))
                } else {
                    None
                };

                if let (Some(pc), Some(wanted)) = (player_config.as_mut(), player_slot) {
                    spawn_params.player_slots.reserve(wanted);
                    scene_state.player_inventory.player_spawn_id = Some(spawn_id.clone());
                    if super::seat_inputs::seat_player(pc, wanted, super::seat_inputs::SeatFill::Placed, &spawn_params.seat_inputs) {
                        warn!("{}", super::seat_inputs::unconfigured_seat_message(&format!("Action::Spawn '{}'", spawn_id), wanted));
                    }
                }
                // A `Spawn` into an OPEN seat of a Grid scene is a seat fill like a join: the player takes a split viewport (the grid grows) instead of
                // a full-window camera on top of the split layout. Not when the viewport cap is already reached (queued fills count), and never for a
                // primitive-shaped prefab (the split path is GLB-only). It raises no `coop.player_joined`: the rule that ran the `Spawn` knows.
                let mut fill = super::SeatFill::Placed;
                if let (Some(pc), Some(live)) = (player_config.as_ref(), spawn_params.active_split_slot_count.0) {
                    if spawn_params.open_seats.contains(pc.slot)
                        && prefab_def.kind != crate::schema::catalog::PrefabKind::Primitive
                        && live + spawn_params.pending_spawns.split_fills() < MAX_SPLIT_PLAYERS
                    {
                        fill = super::SeatFill::PlacedIntoSplit;
                    }
                }
                spawn_params.pending_spawns.0.push_back(super::QueuedSpawn {
                    prefab_def,
                    model_path,
                    transform,
                    spawn_id,
                    prefab_key: prefab.clone(),
                    project_root: project_root.0.clone(),
                    player_config,
                    fill,
                });
            }
            Action::Despawn(target_id) => {
                let found = spawn_params
                    .spawned
                    .iter()
                    .find(|(_, sid)| sid.0 == target_id)
                    .map(|(e, _)| e);
                if let Some(entity) = found {
                    crate::action_trace!("Action::Despawn: removing '{}' (entity {:?})", target_id, entity);
                    // try_despawn: two Action::Despawn(same_id) in one executor run both read
                    // the same `spawned` query snapshot, so the second still finds the entity
                    // (its removal is deferred, not yet applied) and would double-despawn it.
                    commands.entity(entity).try_despawn();
                    let was_registered = spawn_params.registry.entities.remove(&target_id).is_some();
                    // A leaving player frees its slot NOW, not when the entity is really gone: a Despawn followed by a Spawn in the same step (a respawn) must
                    // get the same slot back, not slot 1. Guarded by the registry entry so a second Despawn of the same id in this run (same query snapshot)
                    // cannot free a slot a Spawn in between has just reserved.
                    if was_registered && spawn_params.player_slots.release_entity(entity).is_none() {
                        // A scene-placed player that no tick has reconciled yet is still `Reserved`: free it by the slot it carries.
                        if let Ok((_, _, Some(slot))) = scene_state.player_targets.get(entity) {
                            if matches!(spawn_params.player_slots.get(slot.0), Some(crate::capabilities::player::SlotState::Reserved { .. })) {
                                spawn_params.player_slots.release_slot(slot.0);
                            }
                        }
                    }

                    // If the despawned entity was the currently-open container (e.g. a lootable
                    // corpse decaying while its panel is still open), tear the panel down the
                    // same way CloseContainer does. Otherwise this leaves a ghost panel bound to
                    // a gone entity and the container still counted as open, permanently
                    // blocking interact/pickup/tab-targeting (debug-detective finding,
                    // monster_corpse_loot.md v2).
                    if scene_state.container_ui.active_container == Some(entity) {
                        for (_, mut vis) in scene_state.container_panel_q.iter_mut() {
                            if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
                        }
                        scene_state.inventory_ui.set_panel_open(PanelKind::Container, false);
                        game_events.write(GameEvent::Trigger("ui.panel_closed".to_string()));
                        scene_state.container_ui.active_container = None;
                        game_events.write(GameEvent::Trigger("container.closed".to_string()));
                    }
                } else {
                    warn!("Action::Despawn: no entity with spawn id {:?}", target_id);
                }
            }
            Action::SetDespawnTimer { entity: target_id, delay_secs } => {
                let found = spawn_params
                    .spawned
                    .iter()
                    .find(|(_, sid)| sid.0 == target_id)
                    .map(|(e, _)| e);
                if let Some(entity) = found {
                    crate::action_trace!(
                        "Action::SetDespawnTimer: '{}' (entity {:?}) despawns in {:.1}s",
                        target_id, entity, delay_secs
                    );
                    commands
                        .entity(entity)
                        .insert(crate::capabilities::DespawnTimer { remaining_secs: delay_secs });
                } else {
                    warn!("Action::SetDespawnTimer: no entity with spawn id {:?}", target_id);
                }
            }
            Action::PlayAnimation(anim) => {
                crate::action_trace!("Executing Action::PlayAnimation: {}", anim);
                for (mut req, _) in &mut animation_requests {
                    req.queue.push_back(anim.clone().into());
                }
            }
            Action::PlayAnimationOn { target, clip, start_at_fraction, freeze } => {
                crate::action_trace!(
                    "Executing Action::PlayAnimationOn: target={} clip={} start_at_fraction={:?} freeze={}",
                    target, clip, start_at_fraction, freeze
                );
                let mut found = false;
                for (mut req, sid) in &mut animation_requests {
                    if sid.map_or(false, |s| s.0 == target) {
                        req.queue.push_back(AnimationRequest {
                            clip_or_id: clip.clone(),
                            start_at_fraction,
                            freeze,
                        });
                        found = true;
                    }
                }
                if !found {
                    warn!("Action::PlayAnimationOn: no entity with spawn id {:?}", target);
                }
            }
            Action::EmitEvent(event) => {
                crate::action_trace!("Executing Action::EmitEvent: {}", event);
                game_events.write(GameEvent::Trigger(event));
            }
            Action::StopMusic => {
                info!("Executing Action::StopMusic");
                // try_despawn: StopMusic + PlayMusicLoop (or two StopMusic) in the same
                // executor run both iterate this same bg_music_query snapshot.
                for (entity, _, _) in bg_music_query.iter_mut() {
                    commands.entity(entity).try_despawn();
                }
            }
            Action::PlayMusicLoop { key, volume: action_volume } => {
                // Stop any currently playing background music. try_despawn: see StopMusic above.
                for (entity, _, _) in bg_music_query.iter_mut() {
                    commands.entity(entity).try_despawn();
                }
                if let Some(entry) = asset_catalog.0.audio.get(&key) {
                    const SUPPORTED: &[&str] = &["wav", "ogg", "mp3"];
                    let ext = std::path::Path::new(entry.path.as_str())
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if !SUPPORTED.contains(&ext.as_str()) {
                        warn!(
                            "Action::PlayMusicLoop: unsupported format '.{}' for key {:?}",
                            ext, key
                        );
                    } else {
                        let combined = (entry.volume * action_volume).clamp(0.0, 1.0);
                        info!("Action::PlayMusicLoop: {} -> {} (volume {:.2})", key, entry.path, combined);
                        let handle: Handle<bevy::audio::AudioSource> =
                            asset_server.load(entry.path.clone());
                        commands.spawn((
                            BackgroundMusic,
                            bevy::audio::AudioPlayer::new(handle),
                            bevy::audio::PlaybackSettings {
                                volume: bevy::audio::Volume::Linear(combined),
                                ..bevy::audio::PlaybackSettings::LOOP
                            },
                        ));
                    }
                } else {
                    warn!("Action::PlayMusicLoop: key {:?} not found in audio catalog", key);
                }
            }
            Action::SetVolume(pct) => {
                let fraction = (pct.min(100) as f32) / 100.0;
                scene_state.audio_state.active_fraction = fraction;
                let effective = scene_state.audio_state.effective_volume();
                info!("Action::SetVolume: {}% (effective {:.2}, max {:.2})", pct, effective, scene_state.audio_state.max_volume);
                if let Some(ref mut gv) = global_volume {
                    gv.volume = bevy::audio::Volume::Linear(effective);
                } else {
                    warn!("Action::SetVolume: GlobalVolume resource not available");
                }
                // Update already-playing sinks: GlobalVolume only applies at sink creation time.
                for (_, sink_opt, settings_opt) in bg_music_query.iter_mut() {
                    if let (Some(mut sink), Some(settings)) = (sink_opt, settings_opt) {
                        sink.set_volume(bevy::audio::Volume::Linear(settings.volume.to_linear() * effective));
                    }
                }
                game_events.write(GameEvent::Trigger("audio.volume_changed".to_string()));
            }
            Action::ToggleMute => {
                scene_state.audio_state.muted = !scene_state.audio_state.muted;
                let effective = scene_state.audio_state.effective_volume();
                let event_name = if scene_state.audio_state.muted { "audio.muted" } else { "audio.unmuted" };
                info!("Action::ToggleMute: muted={} (effective {:.2})", scene_state.audio_state.muted, effective);
                if let Some(ref mut gv) = global_volume {
                    gv.volume = bevy::audio::Volume::Linear(effective);
                } else {
                    warn!("Action::ToggleMute: GlobalVolume resource not available");
                }
                // Update already-playing sinks: GlobalVolume only applies at sink creation time.
                for (_, sink_opt, settings_opt) in bg_music_query.iter_mut() {
                    if let (Some(mut sink), Some(settings)) = (sink_opt, settings_opt) {
                        sink.set_volume(bevy::audio::Volume::Linear(settings.volume.to_linear() * effective));
                    }
                }
                game_events.write(GameEvent::Trigger(event_name.to_string()));
            }
            Action::SyncAudioState => {
                let event_name = if scene_state.audio_state.muted { "audio.muted" } else { "audio.unmuted" };
                info!("Action::SyncAudioState: emitting {}", event_name);
                game_events.write(GameEvent::Trigger(event_name.to_string()));
            }
            Action::ToggleOwnNameplate => {
                scene_state.nameplate_pref.0 = !scene_state.nameplate_pref.0;
                let event_name = if scene_state.nameplate_pref.0 { "nameplate.own_shown" } else { "nameplate.own_hidden" };
                info!("Action::ToggleOwnNameplate: shown={} (emitting {})", scene_state.nameplate_pref.0, event_name);
                game_events.write(GameEvent::Trigger(event_name.to_string()));
            }
            Action::PreloadScene(path) => {
                let resolved = resolve_project_path(&project_root.0, &path);
                info!("Action::PreloadScene: warming cache for {}", resolved);
                if resolved.ends_with(".scene.ron") {
                    let handle: Handle<GameSceneV2> = asset_server.load(resolved);
                    scene_state.preloaded.0.push(handle);
                } else {
                    warn!(
                        "Action::PreloadScene: only .scene.ron paths are supported (got {})",
                        resolved
                    );
                }
            }
            Action::PreloadPrefab(prefab_key) => {
                let Some(prefab_def) = spawn_params.prefab_catalog.0.prefabs.get(&prefab_key) else {
                    warn!("Action::PreloadPrefab: prefab {:?} not found in catalog", prefab_key);
                    continue;
                };
                let Some(model_entry) = asset_catalog.0.models.get(&prefab_def.model) else {
                    warn!("Action::PreloadPrefab: model key {:?} not found in asset catalog", prefab_def.model);
                    continue;
                };
                let model_path = model_entry.path.clone();
                info!("Action::PreloadPrefab: warming GLB cache for '{}' -> {}", prefab_key, model_path);
                let handle: Handle<bevy::scene::Scene> = asset_server.load(model_path);
                scene_state.preloaded_glbs.0.push(handle);
            }
            Action::PreloadGlb(model_key) => {
                let Some(model_entry) = asset_catalog.0.models.get(&model_key) else {
                    warn!("Action::PreloadGlb: model key {:?} not found in asset catalog", model_key);
                    continue;
                };
                let model_path = model_entry.path.clone();
                info!("Action::PreloadGlb: warming GLB cache for model '{}' -> {}", model_key, model_path);
                let handle: Handle<bevy::scene::Scene> = asset_server.load(model_path);
                scene_state.preloaded_glbs.0.push(handle);
            }
            Action::PlaySound { key, volume: action_volume } => {
                if let Some(entry) = asset_catalog.0.audio.get(&key) {
                    const SUPPORTED: &[&str] = &["wav", "ogg", "mp3"];
                    let ext = std::path::Path::new(entry.path.as_str())
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if !SUPPORTED.contains(&ext.as_str()) {
                        warn!(
                            "Action::PlaySound: unsupported audio format '.{}' for key {:?} \
                             (path: {}). Supported formats: {:?}",
                            ext, key, entry.path, SUPPORTED
                        );
                    } else {
                        let combined = (entry.volume * action_volume).clamp(0.0, 1.0);
                        crate::action_trace!("Executing Action::PlaySound: {} -> {} (volume {:.2})", key, entry.path, combined);
                        let handle: Handle<bevy::audio::AudioSource> =
                            asset_server.load(entry.path.clone());
                        commands.spawn((
                            bevy::audio::AudioPlayer::new(handle),
                            bevy::audio::PlaybackSettings {
                                volume: bevy::audio::Volume::Linear(combined),
                                ..bevy::audio::PlaybackSettings::DESPAWN
                            },
                        ));
                    }
                } else {
                    warn!("Action::PlaySound: key {:?} not found in audio catalog", key);
                }
            }
            Action::SetVariable(key, value) => {
                crate::action_trace!("Action::SetVariable: \"{}\" = \"{}\"", key, value);
                scene_state.game_vars.0.insert(key, value);
            }
            Action::IncrementVariable(key, delta) => {
                let raw = scene_state.game_vars.0.get(&key).map(String::as_str).unwrap_or("0");
                let current: i32 = match raw.parse() {
                    Ok(n) => n,
                    Err(_) => {
                        warn!(
                            "Action::IncrementVariable: variable \"{}\" has non-numeric value \"{}\", treating as 0",
                            key, raw
                        );
                        0
                    }
                };
                let next = current + delta;
                crate::action_trace!("Action::IncrementVariable: \"{}\" {} -> {}", key, delta, next);
                scene_state.game_vars.0.insert(key, next.to_string());
            }
            Action::ModifyStat { key, delta } => {
                if let Some((entity_id, stat_name)) = key.split_once('.') {
                    // Instance stat — find entity by spawn ID, mutate its StatMap component.
                    let entity = spawn_params.registry.entities.get(entity_id).copied();
                    if let Some(e) = entity {
                        if let Ok((_, mut stat_map)) = scene_state.stat_map_query.get_mut(e) {
                            if let Some(stat) = stat_map.0.get_mut(stat_name) {
                                let new_val = stat.apply_delta(delta);
                                crate::action_trace!("Action::ModifyStat: \"{}.{}\" {:+.2} -> {:.2}", entity_id, stat_name, delta, new_val);
                            } else {
                                warn!("Action::ModifyStat: stat {:?} not found in StatMap of entity {:?}", stat_name, entity_id);
                            }
                        } else {
                            warn!("Action::ModifyStat: entity {:?} has no StatMap component", entity_id);
                        }
                    } else {
                        warn!("Action::ModifyStat: entity {:?} not found in spawn registry", entity_id);
                    }
                } else {
                    // Global stat — LoadedStats resource.
                    if let Some(stat) = scene_state.loaded_stats.0.get_mut(&key) {
                        let new_val = stat.apply_delta(delta);
                        crate::action_trace!("Action::ModifyStat: \"{}\" {:+.2} -> {:.2}", key, delta, new_val);
                    } else {
                        warn!("Action::ModifyStat: stat {:?} not found in stats catalog", key);
                    }
                }
            }
            Action::SetStat { key, value } => {
                if let Some((entity_id, stat_name)) = key.split_once('.') {
                    // Instance stat — find entity by spawn ID, set its StatMap component.
                    let entity = spawn_params.registry.entities.get(entity_id).copied();
                    if let Some(e) = entity {
                        if let Ok((_, mut stat_map)) = scene_state.stat_map_query.get_mut(e) {
                            if let Some(stat) = stat_map.0.get_mut(stat_name) {
                                let new_val = stat.set_value(value);
                                crate::action_trace!("Action::SetStat: \"{}.{}\" = {:.2}", entity_id, stat_name, new_val);
                            } else {
                                warn!("Action::SetStat: stat {:?} not found in StatMap of entity {:?}", stat_name, entity_id);
                            }
                        } else {
                            warn!("Action::SetStat: entity {:?} has no StatMap component", entity_id);
                        }
                    } else {
                        warn!("Action::SetStat: entity {:?} not found in spawn registry", entity_id);
                    }
                } else {
                    // Global stat — LoadedStats resource.
                    if let Some(stat) = scene_state.loaded_stats.0.get_mut(&key) {
                        let new_val = stat.set_value(value);
                        crate::action_trace!("Action::SetStat: \"{}\" = {:.2}", key, new_val);
                    } else {
                        warn!("Action::SetStat: stat {:?} not found in stats catalog", key);
                    }
                }
            }
            Action::ApplyModifier { modifier_key } => {
                let Some(def) = scene_state.loaded_modifiers.0.get(&modifier_key) else {
                    warn!("Action::ApplyModifier: modifier {:?} not defined in stats catalog", modifier_key);
                    continue;
                };
                let stat_key = def.stat.clone();
                let duration = def.duration_secs;
                let stack_rule = def.stack_rule.clone();

                let modifier = ActiveModifier {
                    key: modifier_key.clone(),
                    remaining_secs: duration,
                };

                if let Some(stat) = scene_state.loaded_stats.0.get_mut(&stat_key) {
                    match stack_rule {
                        StackRule::Replace => {
                            stat.active_modifiers.retain(|am| am.key != modifier_key);
                            stat.active_modifiers.push(modifier);
                        }
                        _ => stat.active_modifiers.push(modifier),
                    }
                    crate::action_trace!("Action::ApplyModifier: \"{}\" applied to stat \"{}\"", modifier_key, stat_key);
                } else {
                    warn!("Action::ApplyModifier: stat {:?} not found for modifier {:?}", stat_key, modifier_key);
                }
            }
            Action::RemoveModifier { modifier_key } => {
                let stat_key = scene_state.loaded_modifiers.0.get(&modifier_key)
                    .map(|d| d.stat.clone());

                if let Some(stat_key) = stat_key {
                    if let Some(stat) = scene_state.loaded_stats.0.get_mut(&stat_key) {
                        let before = stat.active_modifiers.len();
                        stat.active_modifiers.retain(|am| am.key != modifier_key);
                        if stat.active_modifiers.len() < before {
                            let event = format!("stat.modifier.removed:{}", modifier_key);
                            crate::action_trace!("Action::RemoveModifier: \"{}\" removed from stat \"{}\" -> emitting \"{}\"", modifier_key, stat_key, event);
                            game_events.write(GameEvent::Trigger(event));
                        } else {
                            crate::action_trace!("Action::RemoveModifier: \"{}\" was not active (no-op)", modifier_key);
                        }
                    } else {
                        warn!("Action::RemoveModifier: stat {:?} not found for modifier {:?}", stat_key, modifier_key);
                    }
                } else {
                    warn!("Action::RemoveModifier: modifier {:?} not defined in stats catalog", modifier_key);
                }
            }
            Action::ShowDamagePopup { entity: entity_id, amount } => {
                let entity = spawn_params.registry.entities.get(&entity_id).copied();
                if let Some(e) = entity {
                    if let Ok(gtf) = scene_state.global_transforms.get(e) {
                        let default_style = crate::schema::project::DamagePopupStyle::default();
                        let style = scene_state.project_config
                            .as_ref()
                            .and_then(|pc| pc.damage_popup_style.as_ref())
                            .unwrap_or(&default_style);
                        let text = if amount >= 0.0 {
                            format!("+{:.0}", amount)
                        } else {
                            format!("{:.0}", amount)
                        };
                        let (r, g, b, a) = if amount >= 0.0 { style.heal_color } else { style.damage_color };
                        crate::action_trace!(
                            "Action::ShowDamagePopup: '{}' ({}) at {:?}",
                            entity_id, text, gtf.translation()
                        );
                        let (ox, oy, oz) = style.spawn_offset;
                        let popup_offset = Vec3::new(ox, oy, oz);
                        // Split-screen scenes duplicate one rank-0 primary plus rank
                        // 1..MAX_SPLIT_PLAYERS siblings — same gate drain_dynamic_stat_ui_system
                        // uses — so the popup renders in whichever viewport(s) the target is
                        // actually visible in, not just the single highest-priority active camera
                        // regardless of which player's action triggered it. See
                        // planning/features/per_player_split_screen_targeting.md Phase 2.
                        let is_split_screen = scene_state.active_split.0.is_some() || scene_state.dynamic_split.0.is_some();
                        let popup_ranks = if is_split_screen { MAX_SPLIT_PLAYERS } else { 1 };
                        for rank in 0..popup_ranks {
                            let mut shadow_entity = commands.spawn((
                                Text2d::new(text.clone()),
                                TextFont { font_size: style.font_size, ..default() },
                                TextColor(Color::srgba(0.0, 0.0, 0.0, a)),
                                Transform::from_xyz(0.0, 0.0, 9.0),
                                WorldLabel {
                                    world_pos: Vec3::ZERO,
                                    tracked_entity: Some(e),
                                    offset: popup_offset,
                                    base_font_size: style.font_size,
                                    depth_scale: None,
                                    screen_offset: Vec2::new(1.0, -1.0),
                                },
                                DamagePopup { elapsed: 0.0, duration: style.duration_secs, rise_speed: style.rise_speed },
                                LevelEntity,
                            ));
                            if rank > 0 {
                                shadow_entity.insert((WorldLabelRank(rank as u8), Visibility::Hidden));
                            }
                            let mut main_entity = commands.spawn((
                                Text2d::new(text.clone()),
                                TextFont { font_size: style.font_size, ..default() },
                                TextColor(Color::srgba(r, g, b, a)),
                                Transform::from_xyz(0.0, 0.0, 10.0),
                                WorldLabel {
                                    world_pos: Vec3::ZERO,
                                    tracked_entity: Some(e),
                                    offset: popup_offset,
                                    base_font_size: style.font_size,
                                    depth_scale: None,
                                    screen_offset: Vec2::ZERO,
                                },
                                DamagePopup { elapsed: 0.0, duration: style.duration_secs, rise_speed: style.rise_speed },
                                LevelEntity,
                            ));
                            if rank > 0 {
                                main_entity.insert((WorldLabelRank(rank as u8), Visibility::Hidden));
                            }
                        }
                    } else {
                        warn!("Action::ShowDamagePopup: entity '{}' has no GlobalTransform", entity_id);
                    }
                } else {
                    warn!("Action::ShowDamagePopup: entity '{}' not found in spawn registry", entity_id);
                }
            }
            Action::ShowFloatingText { entity: entity_id, text, offset: offset_override } => {
                let entity = spawn_params.registry.entities.get(&entity_id).copied();
                if let Some(e) = entity {
                    if let Ok(gtf) = scene_state.global_transforms.get(e) {
                        let default_style = crate::schema::project::DamagePopupStyle::default();
                        let style = scene_state.project_config
                            .as_ref()
                            .and_then(|pc| pc.damage_popup_style.as_ref())
                            .unwrap_or(&default_style);
                        let (ox, oy, oz) = offset_override.unwrap_or(style.spawn_offset);
                        let popup_offset = Vec3::new(ox, oy, oz);
                        crate::action_trace!("Action::ShowFloatingText: '{}' \"{}\" at {:?}", entity_id, text, gtf.translation());
                        // Same split-screen rank-duplication gate as Action::ShowDamagePopup above
                        // — see planning/features/per_player_split_screen_targeting.md Phase 2.
                        let is_split_screen = scene_state.active_split.0.is_some() || scene_state.dynamic_split.0.is_some();
                        let popup_ranks = if is_split_screen { MAX_SPLIT_PLAYERS } else { 1 };
                        for rank in 0..popup_ranks {
                            let mut shadow_entity = commands.spawn((
                                Text2d::new(text.clone()),
                                TextFont { font_size: style.font_size, ..default() },
                                TextColor(Color::srgba(0.0, 0.0, 0.0, 1.0)),
                                Transform::from_xyz(0.0, 0.0, 9.0),
                                WorldLabel {
                                    world_pos: Vec3::ZERO,
                                    tracked_entity: Some(e),
                                    offset: popup_offset,
                                    base_font_size: style.font_size,
                                    depth_scale: None,
                                    screen_offset: Vec2::new(1.0, -1.0),
                                },
                                DamagePopup { elapsed: 0.0, duration: style.duration_secs, rise_speed: style.rise_speed },
                                LevelEntity,
                            ));
                            if rank > 0 {
                                shadow_entity.insert((WorldLabelRank(rank as u8), Visibility::Hidden));
                            }
                            let mut main_entity = commands.spawn((
                                Text2d::new(text.clone()),
                                TextFont { font_size: style.font_size, ..default() },
                                TextColor(Color::srgba(1.0, 0.92, 0.3, 1.0)),
                                Transform::from_xyz(0.0, 0.0, 10.0),
                                WorldLabel {
                                    world_pos: Vec3::ZERO,
                                    tracked_entity: Some(e),
                                    offset: popup_offset,
                                    base_font_size: style.font_size,
                                    depth_scale: None,
                                    screen_offset: Vec2::ZERO,
                                },
                                DamagePopup { elapsed: 0.0, duration: style.duration_secs, rise_speed: style.rise_speed },
                                LevelEntity,
                            ));
                            if rank > 0 {
                                main_entity.insert((WorldLabelRank(rank as u8), Visibility::Hidden));
                            }
                        }
                    } else {
                        warn!("Action::ShowFloatingText: entity '{}' has no GlobalTransform", entity_id);
                    }
                } else {
                    warn!("Action::ShowFloatingText: entity '{}' not found in spawn registry", entity_id);
                }
            }
            Action::SetEntityVisible { entity: entity_id, visible } => {
                let entity = spawn_params.registry.entities.get(&entity_id).copied();
                if let Some(e) = entity {
                    let vis = if visible { Visibility::Visible } else { Visibility::Hidden };
                    // The designer's explicit visibility is the last writer: it clears the marker the engine
                    // uses for `hide_own_body`, so a later camera switch does not undo it.
                    commands.entity(e).insert(vis).remove::<crate::capabilities::camera::OwnBodyHidden>();
                    // R1: the simulation's own "hidden" flag (interact skips it); `Visibility` is presentation state, see `GameplayHidden`.
                    if visible {
                        commands.entity(e).remove::<crate::runtime::scene_manager::GameplayHidden>();
                    } else {
                        commands.entity(e).insert(crate::runtime::scene_manager::GameplayHidden);
                    }
                    crate::action_trace!("Action::SetEntityVisible: '{}' -> {:?}", entity_id, vis);
                } else {
                    warn!("Action::SetEntityVisible: entity '{}' not found in spawn registry", entity_id);
                }
            }
            Action::SetUiVisible { id, visible } => {
                // `Display::None` drops the node from flex layout and hit-testing; a `Group`
                // takes its subtree with it. Applies to every match (base scene + overlay);
                // an unknown id is a silent no-op (the node may not be spawned yet).
                // An empty id never matches (id-less Groups carry no `UiNodeId`; `validate` rejects
                // the action, but the runtime must not depend on validate having been run).
                if id.is_empty() {
                    warn!("Action::SetUiVisible: empty id ignored");
                } else {
                    let display = if visible { Display::Flex } else { Display::None };
                    let mut matched = 0usize;
                    for (node_id, mut node) in scene_state.ui_nodes_q.iter_mut() {
                        if node_id.0 == id {
                            matched += 1;
                            if node.display != display {
                                node.display = display;
                            }
                        }
                    }
                    if matched == 0 {
                        debug!("Action::SetUiVisible: no UI node with id '{}'", id);
                    }
                }
            }
            Action::EmitEventAfterDelay { event, delay_secs } => {
                crate::action_trace!("Action::EmitEventAfterDelay: '{}' in {:.1}s", event, delay_secs);
                scene_state.delayed_events.0.push((delay_secs, event));
            }
            Action::SpawnEffect { key, position, entity } => {
                let Some(def) = asset_catalog.0.effects.get(&key).cloned() else {
                    warn!("Action::SpawnEffect: unknown effect key {:?}", key);
                    continue;
                };
                let offset = Vec3::new(def.offset.0, def.offset.1, def.offset.2);

                let world_pos: Option<Vec3> = if let Some(ref entity_id) = entity {
                    if position.is_some() {
                        warn!("Action::SpawnEffect {:?}: both entity and position given; entity wins", key);
                    }
                    spawn_params.registry.entities.get(entity_id)
                        .and_then(|e| scene_state.global_transforms.get(*e).ok())
                        .map(|gt| gt.translation() + offset)
                } else {
                    position.map(|(x, y, z)| Vec3::new(x, y, z) + offset)
                };

                let Some(origin) = world_pos else {
                    warn!("Action::SpawnEffect {:?}: no entity or position resolved; skipping", key);
                    continue;
                };

                crate::action_trace!(
                    "Action::SpawnEffect: queued {:?} at ({:.1}, {:.1}, {:.1}) ({} particles)",
                    key, origin.x, origin.y, origin.z, def.particle_count
                );
                spawn_params.pending_particles.0.push(QueuedParticleEffect { origin, def });
            }
            Action::ProjectDecal { key, entity, position, radius, duration_secs, color, pulse_speed } => {
                let Some(texture_path) = asset_catalog.0.decals.get(&key).cloned() else {
                    warn!("Action::ProjectDecal: unknown decal key {:?}", key);
                    continue;
                };

                let world_pos: Option<Vec3> = if let Some(ref entity_id) = entity {
                    if position.is_some() {
                        warn!("Action::ProjectDecal {:?}: both entity and position given; entity wins", key);
                    }
                    spawn_params.registry.entities.get(entity_id)
                        .and_then(|e| scene_state.global_transforms.get(*e).ok())
                        .map(|gt| gt.translation())
                } else {
                    position.map(|(x, y, z)| Vec3::new(x, y, z))
                };

                let Some(origin) = world_pos else {
                    warn!("Action::ProjectDecal {:?}: no entity or position resolved; skipping", key);
                    continue;
                };

                let track_entity = entity.as_ref()
                    .and_then(|id| spawn_params.registry.entities.get(id))
                    .copied();

                crate::action_trace!(
                    "Action::ProjectDecal: queued {:?} at ({:.1}, {:.1}, {:.1}) r={:.1} dur={:.1}s",
                    key, origin.x, origin.y, origin.z, radius, duration_secs
                );
                spawn_params.pending_decals.0.push(crate::capabilities::decal::QueuedDecal {
                    texture_path,
                    world_pos: origin,
                    radius,
                    duration_secs,
                    color,
                    pulse_speed,
                    track_entity,
                });
            }
            Action::SetParticleQuality(level) => {
                info!("Action::SetParticleQuality: {:?}", level);
                spawn_params.particle_quality.level = level;
            }
            Action::ResetToSpawn(entity_id) => {
                let Some(&entity) = spawn_params.registry.entities.get(&entity_id) else {
                    warn!("Action::ResetToSpawn: entity '{}' not found in spawn registry", entity_id);
                    continue;
                };
                let Ok(npc) = scene_state.npc_agents.get(entity) else {
                    warn!("Action::ResetToSpawn: entity '{}' has no NpcAgent — ResetToSpawn only works on NPC entities", entity_id);
                    continue;
                };
                let origin = npc.origin;
                if let Ok(mut tf) = scene_state.transforms.get_mut(entity) {
                    tf.translation = origin;
                    info!("Action::ResetToSpawn: '{}' teleported to ({:.1}, {:.1}, {:.1})", entity_id, origin.x, origin.y, origin.z);
                }
                if let Ok(mut vel) = scene_state.npc_velocities.get_mut(entity) {
                    vel.linvel = Vec3::ZERO;
                }
            }
            Action::SetTarget(id) => {
                crate::action_trace!("Action::SetTarget: {:?}", id);
                // Update the target UI variables so a rule-driven SetTarget updates a bound
                // label identically to click/Tab selection (resolve the prefab key via the
                // spawn registry, falling back to id-only display if it isn't found).
                let prefab = spawn_params.registry.entities.get(&id)
                    .and_then(|e| scene_state.prefab_keys.get(*e).ok())
                    .map(|p| p.0.clone());
                let is_multiplayer = scene_state.player_targets.iter().count() >= 2;
                let primary = primary_player_entity(&scene_state.player_targets, &scene_state.primary_players);
                // Mirror into the primary player's PlayerTarget (not just CurrentTarget) —
                // otherwise the ring (target_indicator_system) and target_auto_clear_system,
                // both now driven by PlayerTarget, would never react to a rule-driven SetTarget.
                if let Some(entity) = primary {
                    if let Ok((_, mut player_target, _)) = scene_state.player_targets.get_mut(entity) {
                        crate::capabilities::targeting::apply_player_target(
                            &id, prefab.as_deref(), true, is_multiplayer,
                            &mut player_target, &mut scene_state.current_target,
                            &mut scene_state.game_vars, &mut game_events,
                        );
                    }
                } else {
                    // No player entities in this scene at all (e.g. a menu) — fall back to the
                    // resource/vars-only behavior that predates per-player targeting.
                    scene_state.current_target.0 = Some(id.clone());
                    crate::capabilities::targeting::write_target_vars(
                        &mut scene_state.game_vars, prefab.as_deref(), &id,
                    );
                    game_events.write(GameEvent::Trigger(format!("target.changed:{}", id)));
                    game_events.write(GameEvent::Trigger("target.changed".to_string()));
                }
            }
            Action::ClearTarget => {
                crate::action_trace!("Action::ClearTarget");
                let primary = primary_player_entity(&scene_state.player_targets, &scene_state.primary_players);
                if let Some(entity) = primary {
                    if let Ok((_, mut player_target, _)) = scene_state.player_targets.get_mut(entity) {
                        crate::capabilities::targeting::clear_player_target(
                            true, &mut player_target, &mut scene_state.current_target,
                            &mut scene_state.game_vars, &mut game_events,
                        );
                    }
                } else {
                    scene_state.current_target.0 = None;
                    crate::capabilities::targeting::clear_target_vars(&mut scene_state.game_vars);
                    game_events.write(GameEvent::Trigger("target.cleared".to_string()));
                }
            }
            Action::CameraShake { duration_secs, intensity, seat } => {
                info!(
                    "Action::CameraShake: duration={:.2}s intensity={:.3} seat={}",
                    duration_secs, intensity, seat.map_or("all".to_string(), |s| s.to_string())
                );
                let target_player = seat.and_then(|seat| {
                    let resolved = resolve_player_entity_by_index(seat.index(), &scene_state.player_targets, &scene_state.primary_players);
                    if resolved.is_none() {
                        warn!(
                            "Action::CameraShake: nobody is in seat {} \
                             in this scene — shake ignored",
                            seat
                        );
                    }
                    resolved
                });
                if seat.is_some() && target_player.is_none() {
                    continue; // warned above; nothing to shake
                }
                let mut found = false;
                for (camera_entity, targets) in scene_state.orbit_cameras.iter() {
                    let applies = match target_player {
                        None => true, // seat omitted — every active orbit/party camera
                        Some(player) => targets.0.contains(&player),
                    };
                    if !applies {
                        continue;
                    }
                    commands.entity(camera_entity).insert(
                        crate::capabilities::camera::CameraShakeState {
                            remaining: duration_secs,
                            duration: duration_secs,
                            intensity,
                        },
                    );
                    found = true;
                }
                if !found && target_player.is_none() {
                    warn!("Action::CameraShake: no orbit camera in scene — shake ignored");
                } else if !found {
                    warn!(
                        "Action::CameraShake: seat {} owns no orbit/party camera in \
                         scene — shake ignored",
                        seat.map_or("all".to_string(), |s| s.to_string())
                    );
                }
            }
            Action::SetCameraMode { mode, seat } => {
                info!("Action::SetCameraMode: mode='{}' seat={}", mode, seat.map_or("all".to_string(), |s| s.to_string()));

                // Resolve `mode` against the scene's camera_modes registry — except "default",
                // which resolves per-camera below (each target restores its OWN authored mode,
                // not one shared value).
                let registry_mode: Option<CameraModeDef> = if mode == "default" {
                    None
                } else {
                    match scene_state.loaded_camera_modes.0.get(&mode) {
                        Some(m) => Some(m.clone()),
                        None => {
                            warn!(
                                "Action::SetCameraMode: no camera mode named '{}' in this scene's \
                                 camera_modes registry (and it isn't \"default\") — ignoring",
                                mode
                            );
                            continue;
                        }
                    }
                };

                // Resolve seat -> target camera entities. Omitted = every active camera
                // EXCEPT a shared Party camera (see below); a seat = only that seat's own
                // single-owner camera(s), warn+no-op for every other case in the targeting table
                // (unjoined seat, or that seat's player owns only a shared Party camera
                // — no single per-player camera to retarget there).
                let targets: Vec<Entity> = match seat {
                    // A Party-authored camera can never round-trip through apply_camera_mode
                    // (which rejects Party as an unreachable target — see its own doc), so a
                    // "default" restore on one would resolve back to Party and fail forever,
                    // permanently stuck on whatever preset it was switched to and permanently
                    // breaking dynamic_split_screen_system's is_active toggling (its party_camera
                    // query requires PartyCameraMode, which the failed switch already removed).
                    // Excluding it here — rather than trying to recover after the fact — is what
                    // keeps every camera this action ever touches switchable back to "default".
                    None => scene_state.all_cameras.iter()
                        .filter(|(_, _, authored, ..)| !matches!(authored.0, CameraModeDef::Party(_)))
                        .map(|(e, ..)| e)
                        .collect(),
                    Some(seat) => {
                        let Some(player_entity) = resolve_player_entity_by_index(seat.index(), &scene_state.player_targets, &scene_state.primary_players) else {
                            warn!(
                                "Action::SetCameraMode: nobody is in seat {} \
                                 in this scene — ignoring",
                                seat
                            );
                            continue;
                        };
                        // Filtered to single-owner cameras only — a split.dynamic scene's player
                        // owns BOTH their own split camera (CameraTargets = [self]) and the
                        // shared merged party camera (CameraTargets = [p0, p1, ...]); rejecting
                        // the whole action just because ONE owned camera happens to be shared
                        // would make seat targeting unreachable in every split.dynamic
                        // scene, the exact scenario CameraModeOverride was built for.
                        let matching: Vec<Entity> = scene_state.all_cameras.iter()
                            .filter(|(_, targets, ..)| targets.0.len() == 1 && targets.0.contains(&player_entity))
                            .map(|(e, ..)| e)
                            .collect();
                        if matching.is_empty() {
                            warn!(
                                "Action::SetCameraMode: seat {} owns no single-owner \
                                 camera in this scene (either no camera at all, or only a shared \
                                 Party camera with no single per-player camera to retarget) — \
                                 ignoring",
                                seat
                            );
                            continue;
                        }
                        matching
                    }
                };
                if targets.is_empty() && seat.is_none() {
                    // Every camera in scope was excluded (no camera at all, or every camera is a
                    // shared Party camera) — without this, a scene with no AuthoredCameraMode-
                    // bearing camera in it (e.g. a standalone flycam-tagged spawn missing the
                    // component) would silently do nothing with zero diagnostic.
                    warn!("Action::SetCameraMode: no switchable camera found in this scene — ignoring");
                    continue;
                }

                for camera_entity in targets {
                    let Ok((_, camera_targets, authored, transform, projection)) =
                        scene_state.all_cameras.get(camera_entity) else { continue };
                    let resolved_mode = match &registry_mode {
                        Some(m) => m.clone(),
                        None => authored.0.clone(), // "default"
                    };
                    let from_translation = transform.translation;
                    let from_rotation = transform.rotation;
                    let from_fov = match projection {
                        Some(Projection::Perspective(persp)) => persp.fov.to_degrees(),
                        _ => 45.0, // matches PerspectiveProjection::default() / this codebase's default_fov()
                    };
                    let transition = resolved_mode.transition().cloned();
                    let owner_inputs = camera_targets.0.first()
                        .and_then(|owner| scene_state.character_controllers.get(*owner).ok())
                        .map(|cc| &cc.inputs);
                    let Some(new_fov) = apply_camera_mode(&mut commands, camera_entity, from_rotation, &resolved_mode, owner_inputs) else {
                        continue; // Party(...) rejected inside apply_camera_mode; already warned there
                    };
                    // `hide_own_body`: hide the owning player's body when a first-person camera that asks for it
                    // takes over, and un-hide it (only if the engine hid it) when the camera leaves.
                    if let Some(&owner) = camera_targets.0.first() {
                        let hide = matches!(&resolved_mode, CameraModeDef::FirstPerson(fp) if fp.hide_own_body);
                        if hide {
                            commands.entity(owner).insert((
                                Visibility::Hidden,
                                crate::capabilities::camera::OwnBodyHidden,
                            ));
                        } else if scene_state.own_body_hidden.get(owner).is_ok() {
                            commands.entity(owner).remove::<crate::capabilities::camera::OwnBodyHidden>();
                            // A designer's `SetEntityVisible(false)` since the camera hid the body wins: stay hidden (else visible but `GameplayHidden`).
                            if scene_state.gameplay_hidden.get(owner).is_err() {
                                commands.entity(owner).insert(Visibility::Inherited);
                            }
                        }
                    }
                    // A registry preset switch marks this camera "overridden" so
                    // dynamic_split_screen_system suspends its automatic merge/split is_active
                    // toggling on it; restoring "default" clears the marker again.
                    if registry_mode.is_some() {
                        commands.entity(camera_entity).insert(crate::capabilities::camera::CameraModeOverride);
                    } else {
                        commands.entity(camera_entity).remove::<crate::capabilities::camera::CameraModeOverride>();
                    }
                    match transition {
                        Some(t) => {
                            commands.entity(camera_entity).insert(CameraBlendState {
                                remaining: t.duration_secs,
                                duration: t.duration_secs,
                                ease: t.ease,
                                from_translation,
                                from_rotation,
                                from_fov,
                                to_fov: new_fov,
                            });
                        }
                        None => {
                            // Instant cut — cancel any transition already in progress on this
                            // camera rather than letting it keep blending toward a now-stale target.
                            commands.entity(camera_entity).remove::<CameraBlendState>();
                        }
                    }
                }
            }
            Action::StartDialogue { npc_id, dialogue_path } => {
                info!("Action::StartDialogue: npc='{}' path='{}'", npc_id, dialogue_path);
                let resolved = resolve_project_path(&project_root.0, &dialogue_path);
                let handle: Handle<crate::schema::dialogue::DialogueDef> = asset_server.load(resolved);
                scene_state.active_dialogue.npc_id = npc_id.clone();
                scene_state.active_dialogue.dialogue_path = dialogue_path.clone();
                scene_state.active_dialogue.current_node_index = 0;
                scene_state.active_dialogue.last_rendered_node = None;
                scene_state.active_dialogue.armed_node = None;
                scene_state.active_dialogue.auto_advance_timer = None;
                scene_state.active_dialogue.handle = Some(handle);
                game_events.write(GameEvent::Trigger(format!("dialogue.started:{}", npc_id)));
            }
            Action::AdvanceDialogue => {
                if scene_state.active_dialogue.is_active() {
                    info!("Action::AdvanceDialogue");
                    scene_state.active_dialogue.current_node_index += 1;
                    scene_state.active_dialogue.last_rendered_node = None;
                scene_state.active_dialogue.armed_node = None;
                    scene_state.active_dialogue.auto_advance_timer = None;
                } else {
                    warn!("Action::AdvanceDialogue: no dialogue active — ignored");
                }
            }
            Action::EndDialogue => {
                if scene_state.active_dialogue.is_active() {
                    let path = scene_state.active_dialogue.dialogue_path.clone();
                    info!("Action::EndDialogue: closing '{}'", path);
                    scene_state.active_dialogue.clear();
                    game_events.write(GameEvent::Trigger(format!("dialogue.ended:{}", path)));
                }
            }
            Action::AddItem { entity: entity_id, item_key, count } => {
                use crate::capabilities::inventory::add_to_slots;
                // A coin item given to the player credits its currency stat instead of using a slot.
                if entity_id == "player" {
                    if let Some(credited) = super::item_actions::credit_coins(&mut scene_state, &item_key, count) {
                        if credited > 0 {
                            game_events.write(GameEvent::Trigger(
                                format!("inventory.added:player:{}:{}", item_key, credited)));
                        }
                        if credited < count {
                            game_events.write(GameEvent::Trigger("inventory.full:player".to_string()));
                        }
                        continue;
                    }
                }
                let catalog_ref = scene_state.loaded_item_catalog.0.as_ref();
                if entity_id == "player" {
                    let inv = &mut *scene_state.player_inventory;
                    let (added, full) = add_to_slots(&mut inv.slots, inv.max_slots, &item_key, count, catalog_ref);
                    if added > 0 {
                        game_events.write(GameEvent::Trigger(
                            format!("inventory.added:player:{}:{}", item_key, added)));
                    }
                    if full {
                        game_events.write(GameEvent::Trigger("inventory.full:player".to_string()));
                    }
                } else {
                    let mut found = false;
                    for (sid, mut inv) in scene_state.container_inventories.iter_mut() {
                        if sid.0 == entity_id {
                            found = true;
                            let max = inv.max_slots;
                            let (added, full) = add_to_slots(&mut inv.slots, max, &item_key, count, catalog_ref);
                            if added > 0 {
                                game_events.write(GameEvent::Trigger(
                                    format!("inventory.added:{}:{}:{}", entity_id, item_key, added)));
                            }
                            if full {
                                game_events.write(GameEvent::Trigger(
                                    format!("inventory.full:{}", entity_id)));
                            }
                            break;
                        }
                    }
                    if !found {
                        warn!("Action::AddItem: entity '{}' not found or has no Inventory", entity_id);
                    }
                }
            }
            Action::RemoveItem { entity: entity_id, item_key, count, all_or_nothing } => {
                super::item_actions::remove_item(entity_id, item_key, count, all_or_nothing, &mut scene_state, &mut game_events);
            }
            Action::TransferItem { from, to, item_key, count } => {
                super::item_actions::transfer_item(from, to, item_key, count, &mut scene_state, &mut game_events);
            }
            Action::PauseGame => {
                // Idempotent: check through `Deref` first so a redundant PauseGame does not even mark the clock changed.
                if !scene_state.sim_clock.is_held(crate::runtime::sim_clock::PauseHold::Menu) {
                    scene_state.sim_clock.hold(crate::runtime::sim_clock::PauseHold::Menu);
                }
            }
            Action::ResumeGame => {
                // While a Replace load is pending the old world keeps ticking until the new scene is up; resuming now would unpause it (Main Menu
                // from the pause menu). The load releases the pause itself when it completes, and a failed load ends in the error screen.
                if scene_state.replace_load.is_pending() {
                    info!("ResumeGame ignored: a scene load is pending (the load releases the pause when it completes)");
                    continue;
                }
                if scene_state.sim_clock.is_held(crate::runtime::sim_clock::PauseHold::Menu) {
                    scene_state.sim_clock.release(crate::runtime::sim_clock::PauseHold::Menu);
                }
            }
            Action::TogglePause => {
                if scene_state.replace_load.is_pending() {
                    info!("TogglePause ignored: a scene load is pending");
                    continue;
                }
                scene_state.sim_clock.toggle(crate::runtime::sim_clock::PauseHold::Menu);
            }
            Action::OpenInventory => {
                for (_, mut vis) in scene_state.inventory_panel_q.iter_mut() {
                    if *vis != Visibility::Visible { *vis = Visibility::Visible; }
                }
                scene_state.inventory_ui.set_panel_open(PanelKind::Inventory, true);
                game_events.write(GameEvent::Trigger("ui.panel_opened".to_string()));
            }
            Action::CloseInventory => {
                for (_, mut vis) in scene_state.inventory_panel_q.iter_mut() {
                    if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
                }
                scene_state.inventory_ui.set_panel_open(PanelKind::Inventory, false);
                game_events.write(GameEvent::Trigger("ui.panel_closed".to_string()));
            }
            Action::ToggleInventory => {
                let is_visible = {
                    scene_state.inventory_panel_q.iter()
                        .next()
                        .map(|(_, vis)| *vis == Visibility::Visible)
                        .unwrap_or(false)
                };
                let target = if is_visible { Visibility::Hidden } else { Visibility::Visible };
                for (_, mut vis) in scene_state.inventory_panel_q.iter_mut() {
                    if *vis != target { *vis = target; }
                }
                scene_state.inventory_ui.set_panel_open(PanelKind::Inventory, !is_visible);
                game_events.write(GameEvent::Trigger(if is_visible {
                    "ui.panel_closed".to_string()
                } else {
                    "ui.panel_opened".to_string()
                }));
            }
            Action::OpenShop(merchant_id) => {
                // Resolve merchant's PrefabKey from the SpawnRegistry.
                let entity_opt = spawn_params.registry.entities.get(&merchant_id).copied();
                let prefab_key_opt = entity_opt.and_then(|e| {
                    scene_state.prefab_keys.get(e).ok().map(|k| k.0.clone())
                });
                let merchant_def = prefab_key_opt.and_then(|key| {
                    spawn_params.prefab_catalog.0.prefabs.get(&key)
                        .and_then(|p| p.merchant.clone())
                });

                let Some(merchant_def) = merchant_def else {
                    warn!("Action::OpenShop: entity '{}' not found or has no MerchantDef", merchant_id);
                    continue;
                };

                // Find the ShopPanel entity, make it visible, read font_size.
                let shop_panel_data = scene_state.shop_panel_q.iter_mut().next()
                    .map(|(e, mut vis, marker)| {
                        if *vis != Visibility::Visible { *vis = Visibility::Visible; }
                        (e, marker.font_size)
                    });

                let Some((shop_entity, font_size)) = shop_panel_data else {
                    warn!("Action::OpenShop: no ShopPanel in scene — add a ShopPanel UI node");
                    continue;
                };
                // The single ShopPanel can only ever show one merchant at a time, so a second
                // OpenShop while one is already active (two co-op players pressing at once, or rules that
                // open the shop themselves; one interact press acts on one merchant only) only re-targets it and emits no second
                // `ui.panel_opened`. The insert is unconditional (the set is idempotent) so the
                // panel can never be visible yet missing from the set; only the event is guarded.
                let was_open = scene_state.inventory_ui.is_panel_open(PanelKind::Shop);
                scene_state.inventory_ui.set_panel_open(PanelKind::Shop, true);
                if !was_open {
                    game_events.write(GameEvent::Trigger("ui.panel_opened".to_string()));
                }

                // Track active merchant so BuyItem knows where to look up prices.
                scene_state.inventory_ui.active_merchant_id = Some(merchant_id.clone());

                // Populate only the entries container — the header + close button live above it.
                let entries_entity = scene_state.shop_entries_q.iter()
                    .find(|(_, child_of)| child_of.parent() == shop_entity)
                    .map(|(e, _)| e);
                let Some(entries_entity) = entries_entity else {
                    warn!("Action::OpenShop: ShopPanel has no entries container — scene may need a rebuild");
                    continue;
                };

                super::item_actions::rebuild_shop_rows(
                    &mut commands, &mut scene_state, entries_entity, entity_opt, &merchant_def, font_size,
                );
            }
            Action::CloseShop => {
                scene_state.inventory_ui.active_merchant_id = None;
                for (_, mut vis, _) in scene_state.shop_panel_q.iter_mut() {
                    if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
                }
                scene_state.inventory_ui.set_panel_open(PanelKind::Shop, false);
                game_events.write(GameEvent::Trigger("ui.panel_closed".to_string()));
            }
            Action::BuyItem(item_key) => {
                super::item_actions::buy_item(item_key, &mut commands, &mut scene_state, &spawn_params, &mut game_events, &mut action_queue);
            }
            Action::UseItem(item_key) => {
                super::item_actions::use_item(item_key, &mut scene_state, &mut game_events, &mut action_queue);
            }
            Action::SellItem { item_key, count, all } => {
                super::item_actions::sell_item(item_key, count, all, &mut scene_state, &spawn_params, &mut game_events, &mut action_queue);
            }
            Action::DestroyItem { item_key, count, all } => {
                super::item_actions::destroy_item(item_key, count, all, &mut scene_state, &mut game_events, &mut action_queue);
            }
            Action::AssignBarSlot { bar, slot, item_key } => {
                super::item_actions::assign_bar_slot(bar, slot, item_key, &mut scene_state, &mut game_events);
            }
            Action::ClearBarSlot { bar, slot } => {
                super::item_actions::clear_bar_slot(bar, slot, &mut scene_state, &mut game_events);
            }
            Action::OpenContainer(entity_id) => {
                // Verify a ContainerPanel exists in the scene.
                if scene_state.container_panel_q.iter().next().is_none() {
                    warn!("Action::OpenContainer: no ContainerPanel in scene — add a ContainerPanel UI node");
                    continue;
                }

                // Resolve spawn ID → ECS entity.
                let entity_opt = spawn_params.registry.entities.get(&entity_id).copied();
                let Some(container_entity) = entity_opt else {
                    warn!("Action::OpenContainer: entity '{}' not found", entity_id);
                    continue;
                };

                // Verify it has an Inventory component.
                if scene_state.container_inventories.get(container_entity).is_err() {
                    warn!("Action::OpenContainer: entity '{}' has no Inventory component", entity_id);
                    continue;
                }

                // Show the container panel.
                for (_, mut vis) in scene_state.container_panel_q.iter_mut() {
                    if *vis != Visibility::Visible { *vis = Visibility::Visible; }
                }

                // The ContainerPanel is a single UI node with one `active_container` slot — a second
                // OpenContainer while one is already showing just re-targets that same slot (two co-op
                // players pressing at once, or rules that open panels themselves; one interact press
                // acts on the nearest interactable only), so only the first emits `ui.panel_opened`. The insert is unconditional (the set is idempotent) so
                // the panel can never be visible yet missing from the set; only the event is guarded.
                let was_open = scene_state.inventory_ui.is_panel_open(PanelKind::Container);
                scene_state.inventory_ui.set_panel_open(PanelKind::Container, true);
                if !was_open {
                    game_events.write(GameEvent::Trigger("ui.panel_opened".to_string()));
                }
                scene_state.container_ui.active_container = Some(container_entity);
                game_events.write(GameEvent::Trigger(format!("container.opened:{}", entity_id)));
            }
            Action::CloseContainer => {
                for (_, mut vis) in scene_state.container_panel_q.iter_mut() {
                    if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
                }
                scene_state.inventory_ui.set_panel_open(PanelKind::Container, false);
                game_events.write(GameEvent::Trigger("ui.panel_closed".to_string()));
                scene_state.container_ui.active_container = None;
                game_events.write(GameEvent::Trigger("container.closed".to_string()));
            }
            Action::TakeAllFromContainer => {
                use crate::capabilities::inventory::{add_to_slots, remove_from_slots};
                let Some(container_entity) = scene_state.container_ui.active_container else {
                    warn!("Action::TakeAllFromContainer: no container is open");
                    continue;
                };

                // Collect all items from the container.
                let items_to_transfer: Vec<(String, u32)> = {
                    if let Ok((_, inv)) = scene_state.container_inventories.get(container_entity) {
                        inv.slots.iter()
                            .filter_map(|s| s.as_ref().map(|stack| (stack.item_key.clone(), stack.count)))
                            .collect()
                    } else {
                        warn!("Action::TakeAllFromContainer: container entity has no Inventory");
                        continue;
                    }
                };

                if items_to_transfer.is_empty() { continue; }

                // Deliberate exception to "item moves go through `item_txn::plan`" (see `scene_manager/CLAUDE.md`): Take All
                // is partial by design, one stack at a time, and adds before it removes only what was added. It shares the
                // currency rule (`item_actions::resolve_currency`). The catalog is cloned so its borrow does not block the
                // shared currency helpers below.
                let catalog_owned = scene_state.loaded_item_catalog.0.clone();
                let catalog_ref = catalog_owned.as_ref();
                let player_id = super::item_actions::primary_player_id(&scene_state);

                // Currency items go to their stat; others go to the player's inventory. Only what actually fits is
                // taken out of the container: the overflow stays in it (it used to be removed first and lost).
                let mut any_transferred = false;
                let mut left_behind = false;
                for (item_key, count) in &items_to_transfer {
                    // Checked before anything is added to the player, so an add can never be left without its remove.
                    if scene_state.container_inventories.get(container_entity).is_err() { break; }
                    let currency_stat = catalog_ref
                        .and_then(|c| c.items.get(item_key.as_str()))
                        .and_then(|def| def.currency_stat.clone());
                    let take = if let Some(stat_key) = &currency_stat {
                        // A currency whose stat does not exist stays in the container too (it used to be destroyed),
                        // and so do coins that would pass the stat's max. One currency rule: `item_actions::resolve_currency`.
                        match super::item_actions::resolve_currency(&scene_state, stat_key, player_id.as_deref()) {
                            Some((_, stat)) => (*count).min(super::item_actions::stat_room(&stat)),
                            None => {
                                warn!("TakeAllFromContainer: currency_stat {:?} not found in stats; {} stays in the container", stat_key, item_key);
                                0
                            }
                        }
                    } else {
                        let player = &mut *scene_state.player_inventory;
                        let max = player.max_slots;
                        add_to_slots(&mut player.slots, max, item_key, *count, catalog_ref).0
                    };
                    if take < *count { left_behind = true; }
                    if take == 0 { continue; }
                    let Ok((_, mut inv)) = scene_state.container_inventories.get_mut(container_entity) else { continue };
                    let removed = remove_from_slots(&mut inv.slots, item_key, take);
                    if removed == 0 { continue; }
                    if let Some(ref stat_key) = currency_stat {
                        if let Some((r, stat)) = super::item_actions::resolve_currency(&scene_state, stat_key, player_id.as_deref()) {
                            super::item_actions::store_stat(&mut scene_state, &r, stat.current, stat.current + removed as f32);
                            info!("TakeAllFromContainer: {} x{} → stat \"{}\"", item_key, removed, stat_key);
                        }
                    }
                    game_events.write(GameEvent::Trigger(
                        format!("inventory.added:player:{}:{}", item_key, removed)));
                    any_transferred = true;
                }

                if left_behind {
                    game_events.write(GameEvent::Trigger("inventory.full:player".to_string()));
                }
                // `container.looted` means "now empty": a corpse that still holds items must stay lootable.
                let emptied = scene_state.container_inventories.get(container_entity)
                    .map(|(_, inv)| inv.slots.iter().all(|s| s.is_none()))
                    .unwrap_or(false);
                if any_transferred && emptied {
                    // Resolve entity ID from registry for the event.
                    let entity_id = spawn_params.registry.entities.iter()
                        .find_map(|(id, &e)| if e == container_entity { Some(id.clone()) } else { None })
                        .unwrap_or_default();
                    game_events.write(GameEvent::Trigger(format!("container.looted:{}", entity_id)));
                }
            }
            join_action @ (Action::JoinPlayer | Action::JoinPlayerBySeat(_)) => {
                let requested_seat = match join_action {
                    Action::JoinPlayerBySeat(seat) => Some(seat),
                    _ => None,
                };
                let what = if requested_seat.is_some() { "Action::JoinPlayerBySeat" } else { "Action::JoinPlayer" };
                // A Replace load is pending: the old world keeps ticking until the teardown, and a spawn queued now would be dropped there. Quiet refusal.
                if scene_state.replace_load.is_pending() {
                    debug!("{what}: a scene load is pending; ignoring join.");
                    continue;
                }
                // Slot-assignment correctness here depends on three invariants that live in
                // different files — noted together so a future change to any one of them doesn't
                // silently corrupt slot assignment: (1) `action_executor_system` always runs
                // before `drain_spawn_queue_system` within a frame (the `.chain()` in `lib.rs`),
                // so `active_split_slot_count` reflects only *already-drained* joins, never one
                // still sitting in `pending_spawns`; (2) `pending_spawns` is cleared synchronously
                // on `Action::LoadScene` above and again at the Replace teardown (`reset_scene_bound_queues`:
                // a spawn queued after the `LoadScene` arm is cleared there), so a stale queued-fill count
                // can't survive a scene transition; (3) `queued_split_fills` below counts *only*
                // the entries that take a split viewport (`SeatFill::takes_split_viewport`), so a concurrently-queued
                // `Action::Spawn` (NPC, etc.) never perturbs the next-slot computation.
                //
                // `ActiveSplitSlotCount` is `Some` only while the scene is currently
                // `Grid`-split (see its own doc comment) — every other split mode
                // (party/dynamic/Vertical/Horizontal) and single-camera scenes read `None` here
                // and are correctly rejected without needing their own separate checks.
                // Same-frame double-join safety: count already-queued-but-not-yet-drained
                // split-viewport fills too, not just the live (already-flushed) slot count —
                // two JoinPlayer actions processed in this same executor pass must not both
                // compute the same next slot.
                let queued_split_fills = spawn_params.pending_spawns.split_fills();
                // The open seats of the current scene, resolved once at its Replace load (`OpenSeats`): never read from the scene asset at press time
                // (an overlay replaces the scene handle but not this list).
                let has_join_entry = |slot: u32| spawn_params.open_seats.contains(slot);
                if let Some(seat) = requested_seat {
                    if !has_join_entry(seat.index()) {
                        warn!("{what}: seat {seat} is not open (not in the scene's seats:, or a placed player holds it; see the load warnings) — ignoring join.");
                        continue;
                    }
                    if spawn_params.player_slots.is_taken(seat.index()) {
                        warn!("{what}: seat {seat} is already taken — ignoring join.");
                        continue;
                    }
                }
                // The one guard (`join_check`, which `can_join` wraps): Grid split (`ActiveSplitSlotCount` is `Some` only then, so party, dynamic,
                // Vertical/Horizontal and single-camera scenes are refused here and nowhere else), viewport cap not reached, and a free open seat.
                // It says WHY it refused.
                if let Err(reason) = join_check(spawn_params.active_split_slot_count.0, queued_split_fills, &spawn_params.player_slots, &has_join_entry) {
                    // More split cameras than players that could own one: a split player was despawned and its camera stays until the scene reloads
                    // (no hot-leave yet), so it still counts against the viewport cap.
                    let orphan = reason == JoinRefusal::ViewportCap
                        && spawn_params.active_split_slot_count.0.is_some_and(|live| live + queued_split_fills > spawn_params.player_slots.len() as u32);
                    let orphan_note = if orphan {
                        " (a despawned split player's camera is not removed until a scene reload; rejoining can be refused with ViewportCap)"
                    } else {
                        ""
                    };
                    warn!("{what}: {} — ignoring join{orphan_note}.", reason.text());
                    continue;
                }
                let slot_count = spawn_params.active_split_slot_count.0.unwrap_or(0);
                // The camera slot is provisional here: the join takes the next free viewport now, and `split_viewport_seat_order_system` re-ranks every split
                // camera by its owner's seat after the drain, so the final slot can differ. It is never the joiner's `PlayerSlot`.
                let viewport_slot = slot_count + queued_split_fills;
                // The joiner's slot is the seat asked for, else the LOWEST FREE open seat, over live players and every reserved slot (queued hot joins,
                // `Action::Spawn` players and terrain-deferred players alike); it is reserved right here, so a second join in this pass cannot take it.
                let next_index = match requested_seat {
                    Some(seat) => seat.index(),
                    None => spawn_params.player_slots
                        .lowest_free_where(MAX_SPLIT_PLAYERS, &has_join_entry)
                        .expect("join_check() said a free open seat exists"),
                };
                // The entry was resolved at scene load (prefab exists, is a GLB player, model known); a broken one is not in the list.
                let open_seat = spawn_params.open_seats.get(next_index).expect("the seat is open: checked above");
                let prefab_key = open_seat.prefab_key.clone();
                let model_path = open_seat.model_path.clone();
                let spawn_point_name = open_seat.spawn_point.clone();
                let Some(prefab_def) = spawn_params.prefab_catalog.0.prefabs.get(&prefab_key) else {
                    warn!("{what}: join prefab '{}' not found in catalog", prefab_key);
                    continue;
                };
                let prefab_def = prefab_def.clone();

                spawn_params.registry.counter += 1;
                let spawn_id = format!("{}_{}", prefab_key, spawn_params.registry.counter);

                // The spawn point name was decided at scene load (`resolve_open_seats`: the entry's `spawn_point:`, else `player_{n}_start`, 1-based).
                let (sx, sy, sz) = match spawn_params.spawn_points.0.get(spawn_point_name.as_str()) {
                    Some(&pt) => pt,
                    None => {
                        let primary_pos = primary_player_entity(&scene_state.player_targets, &scene_state.primary_players)
                            .and_then(|e| scene_state.global_transforms.get(e).ok())
                            .map(|gt| gt.translation())
                            .unwrap_or(Vec3::ZERO);
                        let nudged = primary_pos + Vec3::new(1.5 * next_index as f32, 0.0, 0.0);
                        (nudged.x, nudged.y, nudged.z)
                    }
                };

                let mut player_config = assemble_player_config(
                    &prefab_def,
                    &prefab_key,
                    &spawn_id,
                    Some(model_path.clone()),
                    (sx, sy, sz),
                    spawn_params.nameplate_config.player_enabled,
                    crate::schema::seat::SeatRef::from_index(next_index),
                );
                if super::seat_inputs::seat_player(&mut player_config, next_index, super::seat_inputs::SeatFill::Join, &spawn_params.seat_inputs) {
                    warn!("{}", super::seat_inputs::unconfigured_seat_message(&format!("{what} '{}'", spawn_id), next_index));
                }
                spawn_params.player_slots.reserve(next_index);

                // Gamepad-triggered join: bind the specific pad that pressed the join button
                // directly to this player's `PlayerConfig.bound_gamepad` — no round-trip through
                // `inputs.gamepad_index` (a sorted-position *seed*, re-resolved by
                // `gamepad_bind_system` a frame later against a possibly-different sorted slice,
                // which could silently rebind to the wrong pad). A keyboard-triggered join (or any
                // frame with no captured pad) leaves this `None` and binds **no** pad at all:
                // `seat_player(.., SeatFill::Join, ..)` above already cleared the resolved
                // `gamepad_index` seed, so a joiner never inherits its seat's configured controller
                // (that would steal a newcomer's pad from a placed seat). `take()` both reads and clears the value, so it can't be reused by a
                // second JoinPlayer processed later in this same executor pass. See
                // `planning/features/gamepad_player_binding_hardening.md`.
                player_config.bound_gamepad = spawn_params.pending_join_gamepad.0.take();

                info!(
                    "{what}: queued join as {} (camera slot {}, prefab '{}') at ({:.1}, {:.1}, {:.1})",
                    crate::capabilities::player::PlayerSlot(next_index).label(), viewport_slot, prefab_key, sx, sy, sz
                );

                spawn_params.pending_spawns.0.push_back(super::QueuedSpawn {
                    prefab_def,
                    model_path,
                    transform: Transform::from_xyz(sx, sy, sz),
                    spawn_id,
                    prefab_key: prefab_key.clone(),
                    project_root: project_root.0.clone(),
                    player_config: Some(player_config),
                    fill: super::SeatFill::Join,
                });
                // `coop.player_joined` and `coop.lobby_full` are written by `drain_spawn_queue_system`, when the player exists.
            }
        }
    }
}

/// Why a hot join is refused (`join_check`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinRefusal {
    /// The scene is not Grid-split (party, dynamic, Vertical/Horizontal, single camera): hot join is not supported there in v1.
    NotGrid,
    /// The viewport cap (`MAX_SPLIT_PLAYERS`) is reached, counting the hot joins still queued.
    ViewportCap,
    /// No open seat of the scene is free.
    NoFreeEntry,
}

impl JoinRefusal {
    /// The text for the warning.
    pub fn text(self) -> String {
        match self {
            JoinRefusal::NotGrid => "the current scene is not Grid-split: Shared, dynamic, Vertical/Horizontal split and single-camera scenes don't support hot-join in v1".to_string(),
            JoinRefusal::ViewportCap => format!("the viewport cap (MAX_SPLIT_PLAYERS {MAX_SPLIT_PLAYERS}) is reached"),
            JoinRefusal::NoFreeEntry => "no open seat is free (the scene's seats: list names none, or every one is taken)".to_string(),
        }
    }
}

/// **The one join guard** (S1a): it feeds the `Action::JoinPlayer` arm and the `coop.lobby_full` event. `Ok` when the scene is Grid-split
/// (`grid_slot_count` is `Some`: `ActiveSplitSlotCount`), the viewport cap is not reached (live split cameras plus the hot joins still queued stay
/// below `MAX_SPLIT_PLAYERS`), and a free slot has a join entry (the lowest free slot **that has an entry**: a gap without an entry is skipped, not a
/// refusal).
pub fn join_check(
    grid_slot_count: Option<u32>,
    queued_hot_joins: u32,
    slots: &crate::capabilities::player::PlayerSlots,
    has_join_entry: &dyn Fn(u32) -> bool,
) -> Result<(), JoinRefusal> {
    let Some(live_viewports) = grid_slot_count else { return Err(JoinRefusal::NotGrid) };
    if live_viewports + queued_hot_joins >= MAX_SPLIT_PLAYERS {
        return Err(JoinRefusal::ViewportCap);
    }
    slots.lowest_free_where(MAX_SPLIT_PLAYERS, has_join_entry).map(|_| ()).ok_or(JoinRefusal::NoFreeEntry)
}

/// Whether another local player can hot-join right now: `join_check(..).is_ok()`.
pub fn can_join(
    grid_slot_count: Option<u32>,
    queued_hot_joins: u32,
    slots: &crate::capabilities::player::PlayerSlots,
    has_join_entry: &dyn Fn(u32) -> bool,
) -> bool {
    join_check(grid_slot_count, queued_hot_joins, slots, has_join_entry).is_ok()
}

/// Resolves `seat: "pN"` (`Action::CameraShake`/`Action::SetCameraMode`, **v2**; `n` here is the 0-based slot) to the
/// live player entity carrying `PlayerSlot(n)` — or, for `n == 0`, a player with no `PlayerSlot`
/// component at all, matching `targeting::is_primary_player`'s existing convention for the
/// single-player (no local-coop) case. Returns `None` if no live player currently has that index
/// (seat not yet hot-joined) — the caller's cue to `warn!` + no-op rather
/// than silently acting on the wrong player or on nobody.
fn resolve_player_entity_by_index(
    n: u32,
    player_targets: &Query<
        (Entity, &mut crate::capabilities::player::PlayerTarget, Option<&crate::capabilities::player::PlayerSlot>),
        With<crate::capabilities::player::CharacterController>,
    >,
    primary_players: &Query<(&SpawnId, Option<&crate::capabilities::player::PlayerSlot>), With<crate::capabilities::player::CharacterController>>,
) -> Option<Entity> {
    // R2: two players sharing the index go to the lower `SpawnId`, not to query order.
    crate::runtime::ordering::pick_player_with_slot(
        n,
        player_targets.iter().map(|(entity, _, idx)| {
            (crate::capabilities::player::slot_of(idx), primary_players.get(entity).ok().map(|(s, _)| s.0.as_str()), entity)
        }),
    )
}

/// The primary player (index 0, or no `PlayerSlot`: the `targeting::is_primary_player` definition) for the actions that act on "the player" (`SetTarget`,
/// `ClearTarget`, a `JoinPlayer` spawn-point fallback). Two players sharing index 0 go to the lower `SpawnId` (R2), never to query order.
fn primary_player_entity(
    player_targets: &Query<
        (Entity, &mut crate::capabilities::player::PlayerTarget, Option<&crate::capabilities::player::PlayerSlot>),
        With<crate::capabilities::player::CharacterController>,
    >,
    primary_players: &Query<(&SpawnId, Option<&crate::capabilities::player::PlayerSlot>), With<crate::capabilities::player::CharacterController>>,
) -> Option<Entity> {
    resolve_player_entity_by_index(0, player_targets, primary_players)
}
