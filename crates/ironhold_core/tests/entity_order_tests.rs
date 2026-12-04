//! D4 entity-order tests for the loops the D5 two-App harness cannot see (`planning/features/d4_spawnid_tiebreak_sim_loops.md`).
//!
//! * `collectible_system` and `trigger_zone_system` read Rapier's `CollisionEventQueue`. Rapier's event order follows its own handle order, which D5's
//!   row/archetype perturbations do not move, so a perturbed run would be green and vacuous. These tests feed the queue directly in two orders instead.
//! * `stat_modifier_system` and `stat_threshold_system` write one event per entity per tick; the entities are spawned in two orders (the query walks rows,
//!   so spawn order is row order) and the events must come out in `SpawnId` order both times.
//!
//! Each test builds its own bare `App` (no process-wide state), so they run on parallel threads.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy_rapier3d::prelude::CollisionEvent;
use bevy_rapier3d::rapier::geometry::CollisionEventFlags;
use ironhold_core::capabilities::inventory::LoadedInventoryUi;
use ironhold_core::capabilities::physics::CollisionEventQueue;
use ironhold_core::capabilities::player::CharacterController;
use ironhold_core::capabilities::{collectible_system, stat_modifier_system, stat_threshold_system, trigger_zone_system, Collectable, TriggerZone, TriggerZoneId};
use ironhold_core::runtime::{GameEvent, SpawnId};
use ironhold_core::schema::player::{InputMap, InputMapDef};
use ironhold_core::schema::stats::StatMap;
use ironhold_core::schema::{ActiveModifier, LiveStat, LoadedStats, StatDef, StatThreshold, ThresholdCondition};

fn bare_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<Messages<GameEvent>>()
        .init_resource::<CollisionEventQueue>()
        .init_resource::<LoadedInventoryUi>()
        .init_resource::<LoadedStats>();
    app.update();
    app
}

fn controller() -> CharacterController {
    CharacterController {
        walk_speed: 5.0,
        run_speed: 8.0,
        rot_speed: 2.0,
        inputs: InputMap::from(InputMapDef::default()),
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
        idle_drag: 0.8,
        jump_air_grace: 0,
        jump_liftoff_y: None,
    }
}

fn events(app: &mut App) -> Vec<String> {
    app.world_mut()
        .run_system_once(|mut r: MessageReader<GameEvent>| r.read().map(|e| { let GameEvent::Trigger(n) = e; n.clone() }).collect::<Vec<_>>())
        .unwrap()
}

fn queue(app: &mut App, event: CollisionEvent) {
    app.world_mut().resource_mut::<CollisionEventQueue>().0.push(event);
}

fn started(a: Entity, b: Entity) -> CollisionEvent {
    CollisionEvent::Started(a, b, CollisionEventFlags::SENSOR)
}

fn stopped(a: Entity, b: Entity) -> CollisionEvent {
    CollisionEvent::Stopped(a, b, CollisionEventFlags::SENSOR)
}

// ── collectible_system ───────────────────────────────────────────────────────

/// Three coins collected on one tick; the queue holds them in `order` (indices into `ids`).
fn collect(order: [usize; 3]) -> Vec<String> {
    let mut app = bare_app();
    let ids = ["coin_c", "coin_a", "coin_b"];
    let player = app.world_mut().spawn(controller()).id();
    let coins: Vec<Entity> = ids.iter().map(|id| app.world_mut().spawn((SpawnId(id.to_string()), Collectable)).id()).collect();
    for i in order {
        queue(&mut app, started(player, coins[i]));
    }
    app.world_mut().run_system_once(collectible_system).unwrap();
    events(&mut app)
}

#[test]
fn collectibles_collected_on_one_tick_are_announced_in_spawn_id_order_whatever_the_queue_order() {
    let want = vec!["entity.collected:coin_a", "entity.collected:coin_b", "entity.collected:coin_c"];
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0], [1, 0, 2]] {
        assert_eq!(collect(order), want, "queue order {order:?}");
    }
}

// ── trigger_zone_system ──────────────────────────────────────────────────────

/// Three zones entered, and zone `zone_b` also exited, in the given queue order.
fn zones(order: [usize; 4]) -> Vec<String> {
    let mut app = bare_app();
    let player = app.world_mut().spawn(controller()).id();
    let zone = |app: &mut App, id: &str| app.world_mut().spawn((TriggerZone, TriggerZoneId(id.to_string()))).id();
    let (zc, za, zb) = (zone(&mut app, "zone_c"), zone(&mut app, "zone_a"), zone(&mut app, "zone_b"));
    let all = [started(player, zc), started(player, za), started(zb, player), stopped(player, zb)];
    for i in order {
        queue(&mut app, all[i].clone());
    }
    app.world_mut().run_system_once(trigger_zone_system).unwrap();
    events(&mut app)
}

#[test]
fn trigger_zone_events_on_one_tick_come_out_in_zone_id_order_and_a_zone_keeps_its_own_order() {
    // zone_a entered, then zone_b entered and exited (its own order is the queue's: indices 2 then 3), then zone_c entered.
    let want = vec!["entity.entered:zone_a", "entity.entered:zone_b", "entity.exited:zone_b", "entity.entered:zone_c"];
    for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 0, 2, 3], [2, 0, 3, 1]] {
        let got = zones(order);
        // The stable sort keeps one zone's events in queue order: zone_b's entered/exited are 2 and 3, so a queue that holds 3 before 2 yields exited first.
        let b_in_queue_order: Vec<usize> = order.iter().copied().filter(|i| *i == 2 || *i == 3).collect();
        let mut expected = want.clone();
        if b_in_queue_order == [3, 2] {
            expected.swap(1, 2);
        }
        assert_eq!(got, expected, "queue order {order:?}");
    }
}

// ── stat_modifier_system / stat_threshold_system ─────────────────────────────

fn def(thresholds: Vec<StatThreshold>) -> StatDef {
    StatDef { base: 0.0, min: 0.0, max: 10.0, soft_max: None, regen_rate: 0.0, regen_delay: 0.0, thresholds }
}

/// Two entities, spawned in `spawn_order`, whose single stat has one expired modifier (named after the entity) and one threshold crossing (named after it too).
fn stat_events(spawn_order: [&str; 2], system_is_modifier: bool) -> Vec<String> {
    let mut app = bare_app();
    for id in spawn_order {
        let mut stat = LiveStat::new(def(vec![StatThreshold { when: ThresholdCondition::BelowOrEqual(0.0), emit: format!("stat.{id}.crossed") }]));
        stat.current = 0.0;
        stat.effective = 0.0;
        stat.prev_threshold_states = vec![false]; // `LiveStat::new` records the threshold as already met at base 0: reset it so this tick is the crossing
        stat.active_modifiers.push(ActiveModifier { key: format!("mod_{id}"), remaining_secs: Some(0.0) });
        let mut map = StatMap::default();
        map.0.insert("health".to_string(), stat);
        app.world_mut().spawn((SpawnId(id.to_string()), map));
    }
    if system_is_modifier {
        app.world_mut().run_system_once(stat_modifier_system).unwrap();
    } else {
        app.world_mut().run_system_once(stat_threshold_system).unwrap();
    }
    events(&mut app)
}

#[test]
fn modifier_expiry_events_come_out_in_owner_spawn_id_order_whatever_the_row_order() {
    let want = vec!["stat.modifier.expired:mod_aa", "stat.modifier.expired:mod_zz"];
    assert_eq!(stat_events(["aa", "zz"], true), want);
    assert_eq!(stat_events(["zz", "aa"], true), want);
}

#[test]
fn threshold_events_come_out_in_owner_spawn_id_order_whatever_the_row_order() {
    let want = vec!["stat.aa.crossed", "stat.zz.crossed"];
    assert_eq!(stat_events(["aa", "zz"], false), want);
    assert_eq!(stat_events(["zz", "aa"], false), want);
}
