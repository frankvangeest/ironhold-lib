//! D5 harness: records what one scripted run of an `App` did, per tick, in a form two runs can be compared on.
//! See `planning/features/d5_two_app_determinism_smoke.md`.
//!
//! * `Record` is keyed by `(SimTick, control_seq)`: `events` the interpreters read, `executed` actions (the opt-in
//!   `ExecutedActionLog`, so it includes what `UseItem` front-inserts inside the drain), and a `digest` of sim state.
//! * The digest never holds an `Entity` id (a unit test checks the text form), floats are `to_bits` integers, maps are sorted.
//! * `stable_hash` is FNV-1a over a canonical encoding: never `DefaultHasher` (its keys are per-process random).
//! * Perturbations change *query order* (P1 rows, P2 archetypes) and `Entity` ids (P0); P3 changes the executor kind.
#![allow(dead_code, unused_imports)]

use bevy::ecs::schedule::ExecutorKind;
use bevy::prelude::*;
use ironhold_core::capabilities::inventory::{Inventory, PlayerInventory};
use ironhold_core::runtime::scene_manager::scene_ready_order::collect_step_events;
use ironhold_core::runtime::sim_tick::SimTick;
use ironhold_core::runtime::{
    ActionQueue, DelayedEventQueue, EntityFsmState, ExecutedActionLog, GameEvent, GameplaySet, LogicState,
    SceneEvent, SceneReadyWatermark, SpawnId, SpawnRegistry, UiEvent,
};
use ironhold_core::schema::stats::StatMap;
use ironhold_core::GameVariables;

use std::fmt::Write as _;

/// One tick's worth of observations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub key: (u64, u32),
    pub events: Vec<String>,
    pub queued: Vec<String>,
    pub executed: Vec<String>,
    pub digest: Vec<String>,
}

impl Record {
    pub fn hash(&self) -> u64 {
        let mut h = Fnv::new();
        h.u64(self.key.0);
        h.u64(self.key.1 as u64);
        for section in [&self.events, &self.queued, &self.executed, &self.digest] {
            h.u64(section.len() as u64);
            for s in section.iter() {
                h.str(s);
            }
        }
        h.finish()
    }
}

/// FNV-1a, 64 bit. A fixed algorithm so the same record hashes the same on every platform and in every process.
pub struct Fnv(u64);
impl Fnv {
    pub fn new() -> Self { Fnv(0xcbf29ce484222325) }
    fn byte(&mut self, b: u8) { self.0 ^= b as u64; self.0 = self.0.wrapping_mul(0x100000001b3); }
    pub fn u64(&mut self, v: u64) { for b in v.to_le_bytes() { self.byte(b); } }
    pub fn str(&mut self, s: &str) { self.u64(s.len() as u64); for b in s.bytes() { self.byte(b); } }
    pub fn finish(&self) -> u64 { self.0 }
}

/// The recorder's state, one per `App`.
#[derive(Resource, Default)]
pub struct Recorder {
    pub records: Vec<Record>,
    pending_events: Vec<String>,
    pending_queued: Vec<String>,
    last_tick: Option<u64>,
    seq: u32,
    last_digest: Vec<String>,
}

fn action_names(queue: &ActionQueue) -> Vec<String> {
    queue.0.iter().map(|a| format!("{a:?}")).collect()
}

/// Reads this step's events with the recorder's own readers (own cursors: the interpreters are not disturbed). Ungated, so a held
/// control tick is recorded too.
fn record_events(
    mut ui: MessageReader<UiEvent>,
    mut game: MessageReader<GameEvent>,
    mut scene: MessageReader<SceneEvent>,
    watermark: Res<SceneReadyWatermark>,
    mut rec: ResMut<Recorder>,
) {
    let step = collect_step_events(&mut ui, &mut game, &mut scene, &watermark);
    rec.pending_events.extend(step.names);
}

/// A snapshot of the queue just before the executor: both interpreters, the action-bar flush and the panel defaults have pushed by now.
/// Named "queued": it does not contain what the executor front-inserts (that is in `executed`).
fn record_queue(queue: Res<ActionQueue>, mut rec: ResMut<Recorder>) {
    rec.pending_queued.extend(action_names(&queue));
}

/// Builds the sim-state digest (sorted rows, floats as bits, no `Entity` ids).
pub fn digest(world: &mut World) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    rows.push(format!("tick={}", world.resource::<SimTick>().0));
    if let Some(s) = world.get_resource::<LogicState>() {
        rows.push(format!("logic={}", s.0));
    }
    let mut ents: Vec<(String, Entity)> = world.query::<(Entity, &SpawnId)>().iter(world).map(|(e, id)| (id.0.clone(), e)).collect();
    ents.sort();
    for (id, e) in ents {
        let er = world.entity(e);
        let mut row = format!("ent[{id}]");
        if let Some(t) = er.get::<Transform>() {
            let _ = write!(row, " pos={:08x},{:08x},{:08x}", t.translation.x.to_bits(), t.translation.y.to_bits(), t.translation.z.to_bits());
            let _ = write!(row, " rot={:08x},{:08x},{:08x},{:08x}", t.rotation.x.to_bits(), t.rotation.y.to_bits(), t.rotation.z.to_bits(), t.rotation.w.to_bits());
        }
        if let Some(f) = er.get::<EntityFsmState>() {
            let _ = write!(row, " fsm={}", f.current);
        }
        if let Some(t) = er.get::<ironhold_core::capabilities::player::PlayerTarget>() {
            let _ = write!(row, " target={:?}", t.0);
        }
        if let Some(sm) = er.get::<StatMap>() {
            for (k, s) in sm.0.iter() {
                let _ = write!(row, " stat.{k}={:08x}/{:08x}/m{}", s.current.to_bits(), s.effective.to_bits(), s.active_modifiers.len());
            }
        }
        if let Some(inv) = er.get::<Inventory>() {
            let _ = write!(row, " inv={:?}", inv.slots);
        }
        rows.push(row);
    }
    if let Some(inv) = world.get_resource::<PlayerInventory>() {
        rows.push(format!("player_inv={:?}", inv.slots));
    }
    if let Some(vars) = world.get_resource::<GameVariables>() {
        // std HashMap: sort the keys (never iterate it as is).
        let mut kv: Vec<(&String, &String)> = vars.0.iter().collect();
        kv.sort();
        for (k, v) in kv {
            rows.push(format!("var[{k}]={v}"));
        }
    }
    if let Some(reg) = world.get_resource::<SpawnRegistry>() {
        rows.push(format!("registry counter={} ids={:?}", reg.counter, reg.entities.keys().collect::<Vec<_>>()));
    }
    if let Some(q) = world.get_resource::<DelayedEventQueue>() {
        let v: Vec<String> = q.0.iter().map(|(t, n)| format!("{:08x}:{n}", t.to_bits())).collect();
        rows.push(format!("delayed={v:?}"));
    }
    if let Some(q) = world.get_resource::<ironhold_core::runtime::PendingEntitySpawns>() {
        let v: Vec<&str> = q.0.iter().map(|s| s.spawn_id.as_str()).collect();
        rows.push(format!("pending_spawns={v:?}"));
    }
    if let Some(c) = world.get_resource::<ironhold_core::runtime::sim_clock::SimClock>() {
        rows.push(format!("clock={c:?}"));
    }
    rows
}

/// Closes the tick: digest, the executed log, and one `Record` when anything happened. A held control tick that did nothing is not
/// recorded, so the number of idle held frames never shows.
fn record_close(world: &mut World) {
    let d = digest(world);
    let executed: Vec<String> = world
        .get_resource_mut::<ExecutedActionLog>()
        .map(|mut l| l.take().iter().map(|a| format!("{a:?}")).collect())
        .unwrap_or_default();
    let tick = world.resource::<SimTick>().0;
    let mut rec = world.resource_mut::<Recorder>();
    let events = std::mem::take(&mut rec.pending_events);
    let queued = std::mem::take(&mut rec.pending_queued);
    let changed = d != rec.last_digest;
    if events.is_empty() && queued.is_empty() && executed.is_empty() && !changed {
        return;
    }
    rec.seq = if rec.last_tick == Some(tick) { rec.seq + 1 } else { 0 };
    rec.last_tick = Some(tick);
    rec.last_digest = d.clone();
    let key = (tick, rec.seq);
    rec.records.push(Record { key, events, queued, executed, digest: d });
}

/// Adds the recorder to a test `App` (call after `setup_test_app()`, before the first `update`).
pub fn install_recorder(app: &mut App) {
    use ironhold_core::capabilities::panel_defaults::default_panel_actions_system;
    use ironhold_core::runtime::action_executor_system;
    app.init_resource::<Recorder>().init_resource::<ExecutedActionLog>();
    app.add_systems(
        FixedUpdate,
        (
            record_events.after(GameplaySet::Emit).before(GameplaySet::Interpret),
            record_queue.after(default_panel_actions_system).before(action_executor_system),
        ),
    );
    app.add_systems(FixedLast, record_close);
}

// ---------------------------------------------------------------------------------------------------------------------
// Perturbation. All of it is applied directly to the `World`, never with extra `app.update()` frames (an idle held frame runs a
// control tick and advances `Time<Real>`).
// ---------------------------------------------------------------------------------------------------------------------

/// Inert marker for P1/P2: no system reads it.
#[derive(Component)]
pub struct PerturbMark;
#[derive(Component)]
pub struct PerturbTag;

/// splitmix64: a seeded, portable PRNG (the harness must not use `rand`, whose output is not part of the test's contract).
pub struct Seeded(pub u64);
impl Seeded {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    pub fn shuffle<T>(&mut self, v: &mut Vec<T>) {
        for i in (1..v.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

/// P1: insert then remove an inert marker on every `SpawnId` entity, in a seeded order. Removal appends the entity at the end of its
/// table, so the query order within an archetype becomes the seeded order. Call after colliders exist, never before.
pub fn perturb_rows(world: &mut World, seed: u64) {
    let mut ents: Vec<Entity> = world.query_filtered::<Entity, With<SpawnId>>().iter(world).collect();
    Seeded(seed).shuffle(&mut ents);
    for e in &ents {
        world.entity_mut(*e).insert(PerturbMark);
    }
    for e in &ents {
        world.entity_mut(*e).remove::<PerturbMark>();
    }
}

/// P2: a permanent inert tag on a seeded subset: those entities move to a different archetype, so the archetype order the queries
/// walk changes (ties between entities of different prefabs). Never apply to physics bodies.
pub fn perturb_archetypes(world: &mut World, seed: u64, only: impl Fn(&World, Entity) -> bool) {
    let mut ents: Vec<Entity> = world.query_filtered::<Entity, With<SpawnId>>().iter(world).collect();
    Seeded(seed).shuffle(&mut ents);
    for (i, e) in ents.iter().enumerate() {
        if i % 2 == 0 && only(world, *e) {
            world.entity_mut(*e).insert(PerturbTag);
        }
    }
}

/// P0: id churn. Changes `Entity` ids only (never the query order), so it proves no id leaks into a record.
pub fn perturb_ids(world: &mut World, seed: u64) {
    let n = 3 + (seed % 5) as usize;
    let tmp: Vec<Entity> = (0..n).map(|_| world.spawn_empty().id()).collect();
    for e in tmp.into_iter().rev() {
        world.despawn(e);
    }
}

/// P3: the executor kind of `FixedUpdate` (a stand-in for the single-threaded web build).
pub fn set_fixed_executor(app: &mut App, kind: ExecutorKind) {
    app.edit_schedule(FixedUpdate, |s| {
        s.set_executor_kind(kind);
    });
}

/// The first difference between two runs, with both records, for a readable failure.
pub fn first_diff(a: &[Record], b: &[Record]) -> Option<String> {
    for i in 0..a.len().max(b.len()) {
        match (a.get(i), b.get(i)) {
            (Some(x), Some(y)) if x == y => continue,
            (Some(x), Some(y)) => {
                let mut why = String::new();
                if x.key != y.key { let _ = write!(why, "key {:?} vs {:?}; ", x.key, y.key); }
                if x.events != y.events { let _ = write!(why, "events differ; "); }
                if x.queued != y.queued { let _ = write!(why, "queued actions differ; "); }
                if x.executed != y.executed { let _ = write!(why, "executed actions differ; "); }
                if x.digest != y.digest {
                    let row = x.digest.iter().zip(&y.digest).find(|(p, q)| p != q);
                    let _ = write!(why, "digest differs: {row:?}; ");
                }
                return Some(format!("record #{i} (hash {:016x} vs {:016x}): {why}\n A = {x:#?}\n B = {y:#?}", x.hash(), y.hash()));
            }
            (x, y) => return Some(format!("record #{i}: A has {:?}, B has {:?} (lengths {} vs {})", x.map(|r| r.key), y.map(|r| r.key), a.len(), b.len())),
        }
    }
    None
}
