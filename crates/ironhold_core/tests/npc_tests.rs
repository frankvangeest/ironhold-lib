use bevy::prelude::*;
use bevy::ecs::system::RunSystemOnce;
use ironhold_core::runtime::{ActionQueue, SpawnId};
use ironhold_core::schema::Action;
use ironhold_core::capabilities::player::{CharacterController, SpeedMultiplier};

mod support;
use support::setup_test_app;

fn npc_aggro_test_player_controller() -> CharacterController {
    use ironhold_core::schema::player::InputMap;
    CharacterController {
        walk_speed: 5.0, run_speed: 8.0, rot_speed: 2.0,
        inputs: InputMap {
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
        },
        is_running: false, jump_velocity: 5.94, double_jump_enabled: false,
        double_jump_velocity: 5.94, jumps_used: 0, max_jumps: 1,
        collider_radius: 0.4, ground_cast_length: 0.3, max_walkable_slope_deg: 45.0, coyote_time_secs: 0.1, coyote_ticks_remaining: 0, idle_drag: 0.8, jump_air_grace: 0, jump_liftoff_y: None,
    }
}

fn npc_aggro_test_npc_agent(id: &str, on_player_near: ironhold_core::schema::catalog::NpcOnPlayerNear, pos: Vec3) -> ironhold_core::capabilities::NpcAgent {
    use ironhold_core::schema::catalog::NpcFaction;
    ironhold_core::capabilities::NpcAgent {
        npc_id: id.to_string(),
        faction: NpcFaction::Hostile,
        on_player_near,
        detection_radius: 8.0,
        chase_radius: 20.0,
        fov_cos: -1.0,
        requires_los: false,
        approach_distance: 2.0,
        patrol_speed: 2.0,
        chase_speed: 4.0,
        waypoints: vec![],
        current_waypoint: 0,
        state: ironhold_core::capabilities::NpcState::Idle,
        target: None,
        state_timer: 0.0,
        origin: pos,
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
    }
}

/// Chase-faction NPC in Idle, outside detection radius → receives hit event → transitions to
/// Investigating so it walks toward the attacker's last-known position.
#[test]
fn test_npc_aggro_on_hit_idle_to_investigating() {
    use ironhold_core::capabilities::{NpcAgent, NpcState, npc_behavior_system};
    use ironhold_core::capabilities::npc::NpcHitQueue;
    use ironhold_core::schema::catalog::NpcOnPlayerNear;
    use bevy_rapier3d::prelude::Velocity;

    let mut app = setup_test_app();
    app.update();

    // Player at origin — 50 m from NPC, outside detection_radius (8.0).
    let player_pos = Vec3::ZERO;
    app.world_mut().spawn((
        Transform::from_translation(player_pos),
        GlobalTransform::default(),
        npc_aggro_test_player_controller(),
    ));

    // NPC at (50, 0, 0) — Idle, Chase faction, outside detection_radius.
    let npc_pos = Vec3::new(50.0, 0.0, 0.0);
    let npc_entity = app.world_mut().spawn((
        SpawnId("enemy_01".to_string()),
        Transform::from_translation(npc_pos),
        GlobalTransform::default(),
        Velocity { linvel: Vec3::ZERO, angvel: Vec3::ZERO },
        npc_aggro_test_npc_agent("enemy_01", NpcOnPlayerNear::Chase, npc_pos),
    )).id();

    // Populate NpcHitQueue with attacker position (mirrors npc_hit_relay_system).
    app.world_mut()
        .resource_mut::<NpcHitQueue>()
        .0.insert("enemy_01".to_string(), player_pos);
    let _ = app.world_mut().run_system_once(npc_behavior_system);

    let npc = app.world().entity(npc_entity).get::<NpcAgent>().unwrap();
    assert!(
        matches!(npc.state, NpcState::Investigating),
        "Chase NPC should transition Idle → Investigating when hit outside detection radius"
    );
    assert_eq!(
        npc.last_known_attacker_pos, Some(player_pos),
        "last_known_attacker_pos should be set to the attacker position"
    );
}

/// R1b: an NPC carrying the simulation-owned `GameplayHidden` marker does nothing (it stands still); one that is only `Visibility::Hidden` (what the
/// animation loading guard sets at spawn) still acts, so the NPC does not depend on asset IO timing. A hidden NPC also drops the hit it was queued
/// (the queues are drained before the loop), so a hit landing while it is hidden is not replayed on show.
#[test]
fn test_npc_gameplay_hidden_stops_the_npc_but_presentation_hidden_does_not() {
    use ironhold_core::capabilities::{NpcAgent, NpcState, npc_behavior_system};
    use ironhold_core::capabilities::npc::NpcHitQueue;
    use ironhold_core::runtime::scene_manager::GameplayHidden;
    use ironhold_core::schema::catalog::NpcOnPlayerNear;
    use bevy_rapier3d::prelude::Velocity;

    let mut app = setup_test_app();
    app.update();
    app.world_mut().spawn((Transform::from_translation(Vec3::ZERO), GlobalTransform::default(), npc_aggro_test_player_controller()));

    let spawn_npc = |app: &mut App, id: &str, z: f32| -> Entity {
        let pos = Vec3::new(50.0, 0.0, z);
        app.world_mut().spawn((
            SpawnId(id.to_string()), Transform::from_translation(pos), GlobalTransform::default(),
            Velocity { linvel: Vec3::ZERO, angvel: Vec3::ZERO },
            npc_aggro_test_npc_agent(id, NpcOnPlayerNear::Chase, pos),
        )).id()
    };
    let marked = spawn_npc(&mut app, "marked", 0.0);
    let presentation = spawn_npc(&mut app, "presentation", 5.0);
    let control = spawn_npc(&mut app, "control", 10.0);
    app.world_mut().entity_mut(marked).insert((GameplayHidden, Visibility::Inherited));
    app.world_mut().entity_mut(presentation).insert(Visibility::Hidden);
    for id in ["marked", "presentation", "control"] {
        app.world_mut().resource_mut::<NpcHitQueue>().0.insert(id.to_string(), Vec3::ZERO);
    }
    let _ = app.world_mut().run_system_once(npc_behavior_system);

    let state = |app: &App, e: Entity| app.world().entity(e).get::<NpcAgent>().unwrap().state.clone();
    assert!(matches!(state(&app, marked), NpcState::Idle), "a GameplayHidden NPC does nothing");
    assert!(matches!(state(&app, presentation), NpcState::Investigating), "a presentation-only Visibility::Hidden NPC still acts");
    assert!(matches!(state(&app, control), NpcState::Investigating), "control: a plain NPC acts");
    assert!(app.world().resource::<NpcHitQueue>().0.is_empty(), "the queue was drained, so the hidden NPC's hit is dropped, not kept for later");

    // Shown again: the marker is gone, the NPC reacts to a new hit.
    app.world_mut().entity_mut(marked).remove::<GameplayHidden>();
    app.world_mut().resource_mut::<NpcHitQueue>().0.insert("marked".to_string(), Vec3::ZERO);
    let _ = app.world_mut().run_system_once(npc_behavior_system);
    assert!(matches!(state(&app, marked), NpcState::Investigating), "shown again: the NPC acts");
}

/// Runs `entity.attacked:{id}` through `npc_hit_relay_system` with the given players and one NPC at `npc_pos`, and
/// returns what ended up in `NpcHitQueue` for that id. Players carry only `Transform` (`GlobalTransform` is left at its
/// default), exactly like the other tests here, so a relay that reads `GlobalTransform` sees every player at the origin.
fn relay_hit(players: &[(Option<&str>, Vec3)], npc_pos: Vec3, hit_id: &str) -> Option<Vec3> {
    let indexed: Vec<(Option<&str>, Option<u32>, Vec3)> = players.iter().map(|(id, pos)| (*id, None, *pos)).collect();
    relay_hit_indexed(&indexed, npc_pos, hit_id)
}

/// Like [`relay_hit`], with an optional `PlayerSlot` per player (`None` = the component is absent, which counts as index 0).
fn relay_hit_indexed(players: &[(Option<&str>, Option<u32>, Vec3)], npc_pos: Vec3, hit_id: &str) -> Option<Vec3> {
    use ironhold_core::capabilities::npc::{npc_hit_relay_system, NpcHitQueue};
    use ironhold_core::capabilities::NpcAgent;
    use ironhold_core::capabilities::player::PlayerSlot;
    use ironhold_core::runtime::GameEvent;
    use ironhold_core::schema::catalog::NpcOnPlayerNear;

    let mut app = setup_test_app();
    app.update();
    for (spawn_id, index, pos) in players {
        let mut player = app.world_mut().spawn((
            Transform::from_translation(*pos),
            GlobalTransform::default(),
            npc_aggro_test_player_controller(),
        ));
        if let Some(spawn_id) = spawn_id {
            player.insert(SpawnId(spawn_id.to_string()));
        }
        if let Some(index) = index {
            player.insert(PlayerSlot(*index));
        }
    }
    app.world_mut().spawn((
        SpawnId("enemy_01".to_string()),
        Transform::from_translation(npc_pos),
        GlobalTransform::default(),
        npc_aggro_test_npc_agent("enemy_01", NpcOnPlayerNear::Chase, npc_pos),
    ));
    let event = format!("entity.attacked:{hit_id}");
    // `.expect`: a relay that silently failed to run would make the "nothing queued" cases pass vacuously.
    app.world_mut()
        .run_system_once(move |mut w: MessageWriter<GameEvent>| {
            w.write(GameEvent::Trigger(event.clone()));
        })
        .expect("event writer ran");
    app.world_mut().run_system_once(npc_hit_relay_system).expect("relay ran");
    let queue = app.world().resource::<NpcHitQueue>();
    queue.0.get(hit_id).copied()
}

/// In co-op the hit NPC must investigate the player nearest to it, not whichever player the query yields first. The
/// attacker's identity is not carried by the event yet, so "nearest player" is the shipped heuristic
/// (`planning/backlog.md`, "Attacker identity on hit events" is the proper fix).
#[test]
fn test_npc_hit_relay_picks_the_player_nearest_the_npc_not_the_first_in_query_order() {
    let near = Vec3::new(48.0, 0.0, 0.0);
    let far = Vec3::new(-100.0, 0.0, 0.0);
    // P1 (far) is spawned first, so it is first in query order.
    let got = relay_hit(&[(Some("player_01"), far), (Some("player_02"), near)], Vec3::new(50.0, 0.0, 0.0), "enemy_01");
    assert_eq!(got, Some(near), "the NPC must investigate the player nearest to it");
}

/// A player whose `Transform` went non-finite (broken physics) must never win: `total_cmp` would otherwise sort a
/// negative-signed NaN below every real distance.
#[test]
fn test_npc_hit_relay_ignores_a_player_with_a_non_finite_position() {
    let real = Vec3::new(10.0, 0.0, 0.0);
    let got = relay_hit(
        &[(Some("player_01"), Vec3::new(f32::NAN, 0.0, 0.0)), (Some("player_02"), real)],
        Vec3::new(50.0, 0.0, 0.0),
        "enemy_01",
    );
    assert_eq!(got, Some(real));
}

/// Two players the same distance from the NPC: the lowest `SpawnId` wins, whatever order they were spawned in.
#[test]
fn test_npc_hit_relay_breaks_distance_ties_by_spawn_id() {
    let p1 = Vec3::new(52.0, 0.0, 0.0);
    let p2 = Vec3::new(48.0, 0.0, 0.0);
    let npc = Vec3::new(50.0, 0.0, 0.0);
    // player_02 is spawned first, player_01 second: query order must not decide.
    assert_eq!(relay_hit(&[(Some("player_02"), p2), (Some("player_01"), p1)], npc, "enemy_01"), Some(p1));
    assert_eq!(relay_hit(&[(Some("player_01"), p1), (Some("player_02"), p2)], npc, "enemy_01"), Some(p1));
    // A player without a `SpawnId` loses the tie to one that has it, whatever the spawn order.
    assert_eq!(relay_hit(&[(None, p2), (Some("player_09"), p1)], npc, "enemy_01"), Some(p1));
    assert_eq!(relay_hit(&[(Some("player_09"), p1), (None, p2)], npc, "enemy_01"), Some(p1));
}

/// R2: two players the same distance from the NPC: the lower `player_index` wins (P1 before P2) even when the other player's `SpawnId` sorts first
/// (`player_10` sorts before `player_2`: a hot-joined player's id carries a counter), whatever order they were spawned in. A player without a
/// `PlayerSlot` counts as index 0; two players sharing an index fall back to the id.
#[test]
fn test_npc_hit_relay_breaks_distance_ties_by_player_number_before_spawn_id() {
    let a = Vec3::new(52.0, 0.0, 0.0);
    let b = Vec3::new(48.0, 0.0, 0.0);
    let npc = Vec3::new(50.0, 0.0, 0.0);
    // `player_2` is P1 (index 0) at `a`; `player_10` sorts first by id but is P2 (index 1) at `b`.
    let crossed = [(Some("player_10"), Some(1), b), (Some("player_2"), Some(0), a)];
    assert_eq!(relay_hit_indexed(&crossed, npc, "enemy_01"), Some(a), "the lower player number wins, not the lower id");
    let reversed = [crossed[1], crossed[0]];
    assert_eq!(relay_hit_indexed(&reversed, npc, "enemy_01"), Some(a), "whatever the spawn order");
    // No `PlayerSlot` counts as 0: it beats index 1 and ties with an explicit 0 (then the id decides).
    let missing = [(Some("player_z"), None, a), (Some("player_a"), Some(1), b)];
    assert_eq!(relay_hit_indexed(&missing, npc, "enemy_01"), Some(a), "a missing index counts as 0");
    let missing_vs_zero = [(Some("player_z"), None, a), (Some("player_a"), Some(0), b)];
    assert_eq!(relay_hit_indexed(&missing_vs_zero, npc, "enemy_01"), Some(b), "a missing index and index 0 tie, the lower id wins");
    // The same number: the lower id.
    let shared = [(Some("player_2"), Some(3), a), (Some("player_10"), Some(3), b)];
    assert_eq!(relay_hit_indexed(&shared, npc, "enemy_01"), Some(b), "a shared index falls back to the id");
    // Distance still comes first: a nearer P2 beats a farther P1.
    let near_p2 = [(Some("player_1"), Some(0), Vec3::new(40.0, 0.0, 0.0)), (Some("player_2"), Some(1), Vec3::new(49.0, 0.0, 0.0))];
    assert_eq!(relay_hit_indexed(&near_p2, npc, "enemy_01"), Some(Vec3::new(49.0, 0.0, 0.0)), "nearest still wins");
}

/// R2, the no-NPC-position case: with no distance to compare, the lowest player number wins, then the lowest id.
#[test]
fn test_npc_hit_relay_for_an_npc_not_in_the_world_picks_the_lowest_player_number() {
    let p_low = Vec3::new(5.0, 0.0, 0.0);
    let p_high = Vec3::new(-5.0, 0.0, 0.0);
    let players = [(Some("player_01"), Some(1), p_high), (Some("player_02"), Some(0), p_low)];
    assert_eq!(relay_hit_indexed(&players, Vec3::new(50.0, 0.0, 0.0), "ghost_99"), Some(p_low));
}

/// A hit for an NPC that is not in the world (not spawned yet: `Spawn` and `entity.attacked` in one frame; or already
/// despawned) still queues, as it always has: `npc_behavior_system` matches the queue by id on a later tick. With no
/// NPC position there is no distance to compare, so the lowest `SpawnId` wins (deterministic, never query order).
#[test]
fn test_npc_hit_relay_for_an_npc_not_in_the_world_picks_the_lowest_spawn_id() {
    let p1 = Vec3::new(5.0, 0.0, 0.0);
    let p2 = Vec3::new(-5.0, 0.0, 0.0);
    let got = relay_hit(&[(Some("player_02"), p2), (Some("player_01"), p1)], Vec3::new(50.0, 0.0, 0.0), "ghost_99");
    assert_eq!(got, Some(p1));
}

/// Flee NPC hit outside detection radius must stay Idle — gated by `on_player_near`.
#[test]
fn test_npc_flee_does_not_aggro_on_hit() {
    use ironhold_core::capabilities::{NpcAgent, NpcState, npc_behavior_system};
    use ironhold_core::capabilities::npc::NpcHitQueue;
    use ironhold_core::schema::catalog::NpcOnPlayerNear;
    use bevy_rapier3d::prelude::Velocity;

    let mut app = setup_test_app();
    app.update();

    app.world_mut().spawn((
        Transform::from_translation(Vec3::ZERO),
        GlobalTransform::default(),
        npc_aggro_test_player_controller(),
    ));

    let npc_pos = Vec3::new(50.0, 0.0, 0.0);
    let mut agent = npc_aggro_test_npc_agent("alpaka_01", NpcOnPlayerNear::Flee, npc_pos);
    agent.npc_id = "alpaka_01".to_string();
    let npc_entity = app.world_mut().spawn((
        SpawnId("alpaka_01".to_string()),
        Transform::from_translation(npc_pos),
        GlobalTransform::default(),
        Velocity { linvel: Vec3::ZERO, angvel: Vec3::ZERO },
        agent,
    )).id();

    app.world_mut()
        .resource_mut::<NpcHitQueue>()
        .0.insert("alpaka_01".to_string(), Vec3::ZERO);
    let _ = app.world_mut().run_system_once(npc_behavior_system);

    let npc = app.world().entity(npc_entity).get::<NpcAgent>().unwrap();
    assert!(
        matches!(npc.state, NpcState::Idle),
        "Flee NPC must not aggro on hit — should remain Idle"
    );
}

/// Hit event for an unknown NPC id must not crash or affect unrelated NPCs.
#[test]
fn test_npc_aggro_unknown_id_is_noop() {
    use ironhold_core::capabilities::{NpcAgent, NpcState, npc_behavior_system};
    use ironhold_core::capabilities::npc::NpcHitQueue;
    use ironhold_core::schema::catalog::NpcOnPlayerNear;
    use bevy_rapier3d::prelude::Velocity;

    let mut app = setup_test_app();
    app.update();

    app.world_mut().spawn((
        Transform::from_translation(Vec3::ZERO),
        GlobalTransform::default(),
        npc_aggro_test_player_controller(),
    ));

    let npc_pos = Vec3::new(50.0, 0.0, 0.0);
    let npc_entity = app.world_mut().spawn((
        SpawnId("orc_01".to_string()),
        Transform::from_translation(npc_pos),
        GlobalTransform::default(),
        Velocity { linvel: Vec3::ZERO, angvel: Vec3::ZERO },
        npc_aggro_test_npc_agent("orc_01", NpcOnPlayerNear::Chase, npc_pos),
    )).id();

    // Hit event for a completely different id — must not affect orc_01.
    app.world_mut()
        .resource_mut::<NpcHitQueue>()
        .0.insert("does_not_exist".to_string(), Vec3::ZERO);
    let _ = app.world_mut().run_system_once(npc_behavior_system);

    let npc = app.world().entity(npc_entity).get::<NpcAgent>().unwrap();
    assert!(
        matches!(npc.state, NpcState::Idle),
        "Unknown hit id must not affect unrelated NPCs — orc_01 should remain Idle"
    );
}

/// Investigating NPC that times out with no new hit transitions to Return.
#[test]
fn test_npc_investigating_timeout_returns() {
    use ironhold_core::capabilities::{NpcAgent, NpcState, npc_behavior_system};
    use ironhold_core::schema::catalog::NpcOnPlayerNear;
    use bevy_rapier3d::prelude::Velocity;

    let mut app = setup_test_app();
    app.update();

    app.world_mut().spawn((
        Transform::from_translation(Vec3::ZERO),
        GlobalTransform::default(),
        npc_aggro_test_player_controller(),
    ));

    let npc_pos = Vec3::new(50.0, 0.0, 0.0);
    let mut agent = npc_aggro_test_npc_agent("snake_01", NpcOnPlayerNear::Chase, npc_pos);
    agent.state = NpcState::Investigating;
    agent.last_known_attacker_pos = Some(Vec3::new(45.0, 0.0, 0.0));
    // Set timer to just past the timeout — no new hit arrives, player not visible.
    agent.investigate_timer = 5.1;
    agent.investigate_timeout_secs = 5.0;

    let npc_entity = app.world_mut().spawn((
        SpawnId("snake_01".to_string()),
        Transform::from_translation(npc_pos),
        GlobalTransform::default(),
        Velocity { linvel: Vec3::ZERO, angvel: Vec3::ZERO },
        agent,
    )).id();

    let _ = app.world_mut().run_system_once(npc_behavior_system);

    let npc = app.world().entity(npc_entity).get::<NpcAgent>().unwrap();
    assert!(
        matches!(npc.state, NpcState::Return),
        "Investigating NPC should transition to Return after timeout with no new hit"
    );
}

/// Hit during Investigating resets the timer and updates the last-known position.
#[test]
fn test_npc_investigating_hit_refresh_resets_timer() {
    use ironhold_core::capabilities::{NpcAgent, NpcState, npc_behavior_system};
    use ironhold_core::capabilities::npc::NpcHitQueue;
    use ironhold_core::schema::catalog::NpcOnPlayerNear;
    use bevy_rapier3d::prelude::Velocity;

    let mut app = setup_test_app();
    app.update();

    let player_pos = Vec3::new(30.0, 0.0, 0.0);
    app.world_mut().spawn((
        Transform::from_translation(player_pos),
        GlobalTransform::default(),
        npc_aggro_test_player_controller(),
    ));

    let npc_pos = Vec3::new(50.0, 0.0, 0.0);
    let mut agent = npc_aggro_test_npc_agent("snake_02", NpcOnPlayerNear::Chase, npc_pos);
    agent.state = NpcState::Investigating;
    agent.last_known_attacker_pos = Some(Vec3::new(45.0, 0.0, 0.0));
    agent.investigate_timer = 3.5; // near timeout but not past it
    agent.investigate_timeout_secs = 5.0;

    let npc_entity = app.world_mut().spawn((
        SpawnId("snake_02".to_string()),
        Transform::from_translation(npc_pos),
        GlobalTransform::default(),
        Velocity { linvel: Vec3::ZERO, angvel: Vec3::ZERO },
        agent,
    )).id();

    // Another hit arrives — should update position and reset timer.
    app.world_mut()
        .resource_mut::<NpcHitQueue>()
        .0.insert("snake_02".to_string(), player_pos);
    let _ = app.world_mut().run_system_once(npc_behavior_system);

    let npc = app.world().entity(npc_entity).get::<NpcAgent>().unwrap();
    assert!(
        matches!(npc.state, NpcState::Investigating),
        "NPC should remain Investigating after a hit refreshes the timer"
    );
    assert_eq!(
        npc.last_known_attacker_pos, Some(player_pos),
        "last_known_attacker_pos should be updated to the new hit position"
    );
    assert!(
        npc.investigate_timer < 0.1,
        "investigate_timer should be reset to ~0 after a new hit"
    );
}

#[test]
fn test_camera_shake_inserts_component_on_orbit_camera() {
    use ironhold_core::capabilities::camera::{ActiveCameraMode, OrbitState, OrbitCameraMode, CameraTargets, CameraShakeState};

    let mut app = setup_test_app();

    // Spawn a stub player so the camera's CameraTargets can point at it.
    let player = app.world_mut().spawn((
        Transform::default(),
        GlobalTransform::default(),
        npc_aggro_test_player_controller(),
        SpeedMultiplier(1.0),
    )).id();

    // Spawn an orbit-mode camera targeting the player.
    let camera_entity = app.world_mut().spawn((
        Transform::default(),
        GlobalTransform::default(),
        ActiveCameraMode::Orbit(OrbitState {
            radius: 5.0,
            offset: bevy::math::Vec3::ZERO,
            zoom_speed: 1.0,
            orbit_speed: 1.0,
            min_radius: 1.0,
            max_radius: 20.0,
            pitch: 0.3,
            yaw_offset: 0.0,
            look_at_offset: bevy::math::Vec3::ZERO,
            min_pitch: -0.5,
            max_pitch: 1.0,
            orbit_lmb: false,
            orbit_rmb: true,
            character_rotate_rmb: false,
            character_rotate_lmb: false,
            camera_left_key: None,
            camera_right_key: None,
            camera_up_key: None,
            camera_down_key: None,
            camera_reset_key: None,
            camera_reset_button: None,
            initial_pitch: 0.5,
            look_speed: 2.0,
            gamepad_deadzone: 0.15,
            recenter: Default::default(),
            idle_secs: 0.0,
        }),
        OrbitCameraMode,
        CameraTargets(vec![player]),
    )).id();

    app.update();

    // Fire CameraShake through the action queue.
    app.world_mut()
        .resource_mut::<ActionQueue>()
        .push(Action::CameraShake { duration_secs: 0.5, intensity: 0.2, seat: None });

    app.update();

    let shake = app.world().entity(camera_entity).get::<CameraShakeState>();
    assert!(shake.is_some(), "CameraShakeState should be inserted on the orbit camera entity");
    let shake = shake.unwrap();
    assert!((shake.remaining - 0.5).abs() < 0.05, "remaining should be ~0.5 s");
    assert!((shake.intensity - 0.2).abs() < 0.001, "intensity should be 0.2");
}

#[test]
fn test_camera_shake_no_orbit_camera_is_noop() {
    // No orbit camera in the scene — the action should log a warning and not panic.
    let mut app = setup_test_app();
    app.update();

    app.world_mut()
        .resource_mut::<ActionQueue>()
        .push(Action::CameraShake { duration_secs: 0.3, intensity: 0.1, seat: None });

    // Should not panic.
    app.update();
}

#[test]
fn test_camera_shake_component_removed_after_expiry() {
    use ironhold_core::capabilities::camera::{ActiveCameraMode, OrbitState, OrbitCameraMode, CameraTargets, CameraShakeState, camera_shake_system};

    let mut app = setup_test_app();

    let player = app.world_mut().spawn((
        Transform::default(),
        GlobalTransform::default(),
        npc_aggro_test_player_controller(),
        SpeedMultiplier(1.0),
    )).id();

    let camera_entity = app.world_mut().spawn((
        Transform::default(),
        GlobalTransform::default(),
        ActiveCameraMode::Orbit(OrbitState {
            radius: 5.0,
            offset: bevy::math::Vec3::ZERO,
            zoom_speed: 1.0,
            orbit_speed: 1.0,
            min_radius: 1.0,
            max_radius: 20.0,
            pitch: 0.3,
            yaw_offset: 0.0,
            look_at_offset: bevy::math::Vec3::ZERO,
            min_pitch: -0.5,
            max_pitch: 1.0,
            orbit_lmb: false,
            orbit_rmb: true,
            character_rotate_rmb: false,
            character_rotate_lmb: false,
            camera_left_key: None,
            camera_right_key: None,
            camera_up_key: None,
            camera_down_key: None,
            camera_reset_key: None,
            camera_reset_button: None,
            initial_pitch: 0.5,
            look_speed: 2.0,
            gamepad_deadzone: 0.15,
            recenter: Default::default(),
            idle_secs: 0.0,
        }),
        OrbitCameraMode,
        CameraTargets(vec![player]),
        // Insert an already-expired shake (remaining <= 0) to trigger removal.
        CameraShakeState {
            remaining: -0.01,
            duration: 0.1,
            intensity: 0.1,
        },
    )).id();

    // One system tick should remove the expired component.
    let _ = app.world_mut().run_system_once(camera_shake_system);

    let shake = app.world().entity(camera_entity).get::<CameraShakeState>();
    assert!(shake.is_none(), "CameraShakeState should be removed when remaining <= 0");
}
