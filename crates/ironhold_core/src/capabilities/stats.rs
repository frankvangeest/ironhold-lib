use bevy::prelude::*;
use crate::runtime::messages::GameEvent;
use crate::runtime::SpawnId;
use crate::schema::stats::{LiveStat, LoadedStats, LoadedModifiers, StatMap};

/// Ticks all active modifier durations and removes expired ones.
/// Emits `stat.modifier.expired:{key}` for each unique modifier key that expired this **tick** (de-duplicated per tick, not per
/// frame: two stacks of one modifier that expire on different ticks of a two-tick frame emit twice).
/// Runs in the `FixedUpdate` chain (`lib.rs`, fixed-tick plan Phase 1), so `Res<Time>` is `Time<Fixed>` and `dt` is 1/64 s.
/// Must run before `stat_regen_system` so expiry is visible in the same tick.
pub fn stat_modifier_system(
    mut loaded_stats: ResMut<LoadedStats>,
    mut stat_map_query: Query<(&mut StatMap, Option<&SpawnId>)>,
    mut game_events: MessageWriter<GameEvent>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    let mut global_events: Vec<String> = Vec::new();
    for (stat_key, stat) in loaded_stats.0.iter_mut() {
        tick_modifiers(stat_key, stat, dt, &mut global_events);
    }
    for ev in global_events {
        game_events.write(GameEvent::Trigger(ev));
    }
    // Per-entity events are collected and written in `SpawnId` order: the query walks rows, which depend on spawn history (D4).
    let mut entity_events: Vec<(Option<String>, String)> = Vec::new();
    let mut scratch: Vec<String> = Vec::new();
    for (mut stat_map, spawn_id) in stat_map_query.iter_mut() {
        for (stat_key, stat) in stat_map.0.iter_mut() {
            tick_modifiers(stat_key, stat, dt, &mut scratch);
        }
        for ev in scratch.drain(..) {
            entity_events.push((spawn_id.map(|s| s.0.clone()), ev));
        }
    }
    write_sorted_by_owner(entity_events, &mut game_events);
}

/// Writes per-entity events in the tie-break order of their owner's id (stable: one entity keeps its own order). Nothing is sorted on a quiet tick.
fn write_sorted_by_owner(mut events: Vec<(Option<String>, String)>, game_events: &mut MessageWriter<GameEvent>) {
    if events.len() > 1 {
        events.sort_by(|a, b| crate::runtime::ordering::cmp_id(a.0.as_deref(), b.0.as_deref()));
    }
    for (_, ev) in events {
        game_events.write(GameEvent::Trigger(ev));
    }
}

fn tick_modifiers(
    stat_key: &str,
    stat: &mut LiveStat,
    dt: f32,
    out: &mut Vec<String>,
) {
    for am in &mut stat.active_modifiers {
        if let Some(rem) = &mut am.remaining_secs {
            *rem -= dt;
        }
    }

    // Collect unique modifier keys that just expired (deduplicated — one event per key per frame)
    let mut expired_keys: Vec<String> = Vec::new();
    for am in &stat.active_modifiers {
        if let Some(rem) = am.remaining_secs {
            if rem <= 0.0 && !expired_keys.contains(&am.key) {
                expired_keys.push(am.key.clone());
            }
        }
    }

    stat.active_modifiers.retain(|am| am.remaining_secs.map_or(true, |r| r > 0.0));

    for key in &expired_keys {
        let event = format!("stat.modifier.expired:{}", key);
        info!("stat modifier expired: stat=\"{}\" modifier=\"{}\" -> emitting \"{}\"", stat_key, key, event);
        out.push(event);
    }
}

/// Recomputes the `effective` value for every stat from its active modifier stack.
/// Must run after `stat_modifier_system` and `stat_regen_system`, before `stat_threshold_system`.
pub fn stat_effective_value_system(
    mut loaded_stats: ResMut<LoadedStats>,
    mut stat_map_query: Query<&mut StatMap>,
    modifier_defs: Res<LoadedModifiers>,
) {
    for stat in loaded_stats.0.values_mut() {
        stat.effective = stat.compute_effective(&modifier_defs.0);
    }
    for mut stat_map in stat_map_query.iter_mut() {
        for stat in stat_map.0.values_mut() {
            stat.effective = stat.compute_effective(&modifier_defs.0);
        }
    }
}

/// Ticks the regen cooldown and applies regen_rate each fixed tick (1/64 s) for both global and instance stats.
/// Runs in the `FixedUpdate` chain, ahead of the interpreters and of the executor-side `stat_threshold_system`, so
/// regen-triggered threshold crossings are detected in the same frame.
pub fn stat_regen_system(
    mut loaded_stats: ResMut<LoadedStats>,
    mut stat_map_query: Query<&mut StatMap>,
    time: Res<Time>,
) {
    let dt = time.delta_secs();
    for stat in loaded_stats.0.values_mut() {
        tick_regen(stat, dt);
    }
    for mut stat_map in stat_map_query.iter_mut() {
        for stat in stat_map.0.values_mut() {
            tick_regen(stat, dt);
        }
    }
}

fn tick_regen(stat: &mut LiveStat, dt: f32) {
    if stat.def.regen_rate == 0.0 { return; }
    if stat.regen_cooldown > 0.0 {
        stat.regen_cooldown = (stat.regen_cooldown - dt).max(0.0);
    } else if stat.current < stat.def.max {
        stat.current = (stat.current + stat.def.regen_rate * dt).min(stat.def.max);
    }
}

/// Checks each stat's thresholds after mutations and emits a `GameEvent::Trigger`
/// on the frame a condition transitions from false to true.
/// Edge-triggered: does not re-fire every frame while the condition remains true.
/// Uses `stat.effective` (not `stat.current`) so modifier-driven threshold crossings fire correctly.
/// Covers both global `LoadedStats` and per-entity `StatMap` components.
pub fn stat_threshold_system(
    mut loaded_stats: ResMut<LoadedStats>,
    mut stat_map_query: Query<(&mut StatMap, Option<&SpawnId>)>,
    mut game_events: MessageWriter<GameEvent>,
) {
    let mut global_events: Vec<String> = Vec::new();
    for (stat_key, stat) in loaded_stats.0.iter_mut() {
        fire_threshold_crossings(stat_key, stat, &mut global_events);
    }
    for ev in global_events {
        game_events.write(GameEvent::Trigger(ev));
    }
    // Per-entity events in `SpawnId` order, not row order (D4); see `stat_modifier_system`.
    let mut entity_events: Vec<(Option<String>, String)> = Vec::new();
    let mut scratch: Vec<String> = Vec::new();
    for (mut stat_map, spawn_id) in stat_map_query.iter_mut() {
        for (stat_key, stat) in stat_map.0.iter_mut() {
            fire_threshold_crossings(stat_key, stat, &mut scratch);
        }
        for ev in scratch.drain(..) {
            entity_events.push((spawn_id.map(|s| s.0.clone()), ev));
        }
    }
    write_sorted_by_owner(entity_events, &mut game_events);
}

fn fire_threshold_crossings(
    stat_key: &str,
    stat: &mut LiveStat,
    out: &mut Vec<String>,
) {
    let max = stat.def.max;
    let effective = stat.effective;
    for (i, threshold) in stat.def.thresholds.iter().enumerate() {
        let is_met = threshold.when.is_met(effective, max);
        let was_met = stat.prev_threshold_states.get(i).copied().unwrap_or(false);
        if is_met && !was_met {
            info!(
                "stat threshold crossed: stat=\"{}\" -> emitting \"{}\"",
                stat_key, threshold.emit
            );
            out.push(threshold.emit.clone());
        }
        if let Some(prev) = stat.prev_threshold_states.get_mut(i) {
            *prev = is_met;
        }
    }
}
