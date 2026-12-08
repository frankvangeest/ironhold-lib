//! The engine-owned sim digest (Beta 0.5 phase P2, `planning/features/sim_digest_engine.md`): a hash of the simulation state, in two
//! lanes, with per-section sub-hashes and an optional row sink for diagnosing a divergence.
//!
//! * **Opt-in.** [`SimDigestConfig::enabled`] is off by default; [`sim_digest_system`] (`FixedLast`) only runs when it is on, so the disabled
//!   path costs one run-condition read per tick and allocates nothing. [`compute`] can also be called directly (tests, the harness).
//! * **Streaming.** Values are written through `fmt::Write` straight into FNV-1a: no `String` is built per row unless a [`DigestSink`] is given
//!   (verbose / bisect mode). With a sink the same calls also append the row text, so the hash path and the verbose path cannot drift apart.
//! * **Two lanes.** The *logic* lane is everything but the numbers Rapier integrates; the *physics* lane is transform and velocity bits. P6
//!   reports native-vs-WASM drift in the physics lane separately from a logic divergence.
//! * **No `Entity` id and no query order reach a hash.** Entities are visited sorted by [`SpawnId`]; maps are walked in a deterministic order
//!   (`BTreeMap`, `IndexMap`, or a `HashMap`'s keys sorted first); floats are `to_bits`. Two entities with the same `SpawnId` (a bug elsewhere)
//!   are ordered by a hash of their own values and counted in the `registry` section; every entity's presence is hashed into `registry`.
//! * **Framing.** Fields are separated by `0x1f`/`0x1e`; those bytes (and the escape byte `0x1b`) are escaped when they occur inside a value, so
//!   two different states never share a byte stream.
//! * **Control ticks.** The system also runs in a held (control) tick; [`DigestReport::active`] says whether the tick was an active one. A consumer
//!   (P4a checkpoints) must run in `FixedLast` after [`sim_digest_system`] or drain a buffer: `LatestDigest` keeps only the last tick of a frame.
//! * **Cost when enabled:** about 5 us per entity per tick on wasm32 (estimate): for tests and the harness, not always-on web use.
//! * **Adding a field:** write it in [`compute`] through `field`/`line` into the right [`Section`], and add a test that changes only it.
//!   Composite values go through `Debug` (`{:?}`): a derive change on such a type changes the digest on purpose (the golden-hash test is bumped,
//!   and [`DIGEST_FORMAT_VERSION`] with it; a replay stores the version it was recorded with).

use std::fmt::{self, Write as _};

use bevy::prelude::*;
use bevy_rapier3d::prelude::Velocity;

use crate::runtime::sim_tick::SimTick;
use crate::runtime::SpawnId;

/// Bumped whenever the encoding, the field set or the section list changes. Stored in a replay header (P4a) so a stale checkpoint is told apart
/// from a real divergence.
pub const DIGEST_FORMAT_VERSION: u32 = 2;

/// FNV-1a, 64 bit. A fixed algorithm so the same input hashes the same on every platform and in every process (never `DefaultHasher`).
#[derive(Clone, Debug)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv {
    pub fn new() -> Self {
        Fnv(0xcbf29ce484222325)
    }
    fn byte(&mut self, b: u8) {
        self.0 ^= b as u64;
        self.0 = self.0.wrapping_mul(0x100000001b3);
    }
    pub fn bytes(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.byte(*b);
        }
    }
    pub fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    /// Length-prefixed, so `("ab", "c")` and `("a", "bc")` differ.
    pub fn str(&mut self, s: &str) {
        self.u64(s.len() as u64);
        self.bytes(s.as_bytes());
    }
    pub fn finish(&self) -> u64 {
        self.0
    }
}

/// The two hash lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Logic,
    Physics,
}

/// The sub-hash a value belongs to. A section is in exactly one lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Clock,
    SceneReady,
    Transform,
    Velocity,
    Fsm,
    Npc,
    Target,
    Stats,
    Hidden,
    Inventory,
    Variables,
    Registry,
    Queues,
    Ui,
    /// The set of player slots (reserved or live, no state), S1a. Appended at the end: the section list is part of the format.
    Player,
}

impl Section {
    pub const ALL: [Section; 15] = [
        Section::Clock,
        Section::SceneReady,
        Section::Transform,
        Section::Velocity,
        Section::Fsm,
        Section::Npc,
        Section::Target,
        Section::Stats,
        Section::Hidden,
        Section::Inventory,
        Section::Variables,
        Section::Registry,
        Section::Queues,
        Section::Ui,
        Section::Player,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Clock => "clock",
            Section::SceneReady => "scene_ready",
            Section::Transform => "transform",
            Section::Velocity => "velocity",
            Section::Fsm => "fsm",
            Section::Npc => "npc",
            Section::Target => "target",
            Section::Stats => "stats",
            Section::Hidden => "hidden",
            Section::Inventory => "inventory",
            Section::Variables => "variables",
            Section::Registry => "registry",
            Section::Queues => "queues",
            Section::Ui => "ui",
            Section::Player => "player",
        }
    }

    pub fn lane(self) -> Lane {
        match self {
            Section::Transform | Section::Velocity => Lane::Physics,
            _ => Lane::Logic,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// One digest of the simulation at one tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DigestReport {
    pub tick: u64,
    /// `false` in a control tick (the clock is held): the same `tick` can then carry a different report.
    pub active: bool,
    pub logic: u64,
    pub physics: u64,
    /// One sub-hash per [`Section`], in `Section::ALL` order (a section nothing was written to keeps the empty-hash value).
    pub sections: Vec<(&'static str, u64)>,
}

impl DigestReport {
    /// The sub-hash of one section.
    pub fn section(&self, section: Section) -> u64 {
        self.sections[section.index()].1
    }
}

/// Receives the row text in verbose mode. `scope` is `"entity"` for a per-entity row, otherwise the section name.
pub trait DigestSink {
    fn row(&mut self, scope: &'static str, text: &str);
}

/// Turns the digest on. Off by default: the system does nothing and allocates nothing.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimDigestConfig {
    pub enabled: bool,
}

/// The digest of the latest tick that ran while [`SimDigestConfig::enabled`].
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct LatestDigest(pub Option<DigestReport>);

/// Hashes into a lane hash and a section hash (the text form, in verbose mode, is written separately). Separator and escape bytes inside a
/// value are escaped, so the framing is injective; the framing bytes themselves go through [`Tee::sep`].
struct Tee<'a> {
    lane: &'a mut Fnv,
    section: &'a mut Fnv,
}

const FIELD_SEP: u8 = 0x1f;
const ROW_SEP: u8 = 0x1e;
const ESCAPE: u8 = 0x1b;

impl Tee<'_> {
    fn raw(&mut self, b: u8) {
        self.lane.bytes(&[b]);
        self.section.bytes(&[b]);
    }
    /// A framing byte (never escaped).
    fn sep(&mut self, b: u8) {
        self.raw(b);
    }
}

impl fmt::Write for Tee<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == FIELD_SEP || b == ROW_SEP || b == ESCAPE {
                self.raw(ESCAPE);
            }
            self.raw(b);
        }
        Ok(())
    }
}

/// The streaming hasher [`compute_with`] drives.
pub struct DigestWriter<'a> {
    logic: Fnv,
    physics: Fnv,
    sections: [Fnv; Section::ALL.len()],
    sink: Option<&'a mut dyn DigestSink>,
    /// The text of the entity row being written (verbose mode only).
    row: String,
}

impl<'a> DigestWriter<'a> {
    fn new(sink: Option<&'a mut dyn DigestSink>) -> Self {
        DigestWriter { logic: Fnv::new(), physics: Fnv::new(), sections: std::array::from_fn(|_| Fnv::new()), sink, row: String::new() }
    }

    /// Hashes `id, name, value` (framed, so no two different triples share a byte stream) into the section and its lane. `name` and `value` are
    /// formatted once here and, with a sink, once more for the text: a value must therefore format the same way twice (see [`DebugIter`]).
    fn hash(&mut self, section: Section, id: Option<&str>, name: fmt::Arguments, value: fmt::Arguments) {
        let lane = match section.lane() {
            Lane::Logic => &mut self.logic,
            Lane::Physics => &mut self.physics,
        };
        let mut tee = Tee { lane, section: &mut self.sections[section.index()] };
        if let Some(id) = id {
            let _ = tee.write_str(id);
            tee.sep(FIELD_SEP);
        }
        let _ = tee.write_fmt(name);
        tee.sep(FIELD_SEP);
        let _ = tee.write_fmt(value);
        tee.sep(ROW_SEP);
    }

    /// One global line: `name=value`, a row of its own in `section`.
    pub fn line(&mut self, section: Section, name: fmt::Arguments, value: fmt::Arguments) {
        self.hash(section, None, name, value);
        if let Some(sink) = self.sink.as_deref_mut() {
            sink.row(section.name(), &format!("{name}={value}"));
        }
    }

    /// Starts the row of one entity; its fields are written through the returned guard. The entity's presence is hashed into `registry`
    /// (a logic section), so an entity with no hashed component still counts and a missing entity never shows up only as physics drift.
    pub fn entity<'w>(&'w mut self, id: &'w str) -> EntityRow<'w, 'a> {
        self.hash(Section::Registry, None, format_args!("entity"), format_args!("{id}"));
        self.row.clear();
        if self.sink.is_some() {
            let _ = write!(self.row, "ent[{id}]");
        }
        EntityRow { w: self, id }
    }

    fn finish(self, tick: u64, active: bool) -> DigestReport {
        DigestReport {
            tick,
            active,
            logic: self.logic.finish(),
            physics: self.physics.finish(),
            sections: Section::ALL.iter().map(|s| (s.name(), self.sections[s.index()].finish())).collect(),
        }
    }
}

/// The fields of one entity. Dropping the guard flushes the row to the sink.
pub struct EntityRow<'w, 'a> {
    w: &'w mut DigestWriter<'a>,
    id: &'w str,
}

impl EntityRow<'_, '_> {
    /// One field of the entity: hashed as `id, name, value` into the section and its lane; in verbose mode appended to the row as ` name=value`.
    pub fn field(&mut self, section: Section, name: &str, value: fmt::Arguments) {
        self.field_args(section, format_args!("{name}"), value);
    }

    /// Like [`EntityRow::field`] with a computed name (`format_args!("stat.{k}")`), so no `String` is built per field.
    pub fn field_args(&mut self, section: Section, name: fmt::Arguments, value: fmt::Arguments) {
        self.w.hash(section, Some(self.id), name, value);
        if self.w.sink.is_some() {
            let _ = write!(self.w.row, " {name}={value}");
        }
    }

    /// A flag with no value (`gameplay_hidden`).
    pub fn flag(&mut self, section: Section, name: &str) {
        self.w.hash(section, Some(self.id), format_args!("{name}"), format_args!("1"));
        if self.w.sink.is_some() {
            let _ = write!(self.w.row, " {name}");
        }
    }
}

impl Drop for EntityRow<'_, '_> {
    fn drop(&mut self) {
        if let Some(sink) = self.w.sink.as_deref_mut() {
            sink.row("entity", &self.w.row);
        }
        self.w.row.clear();
    }
}

/// `Debug` for a (cloneable) iterator: prints a list without collecting it. Re-entrant (it iterates a clone), because the hash pass and the
/// verbose text pass format the same `fmt::Arguments` twice and both must see the whole list.
struct DebugIter<I>(I);

impl<I: Iterator + Clone> fmt::Debug for DebugIter<I>
where
    I::Item: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.clone()).finish()
    }
}

/// One delayed event as `<remaining secs bits>:<name>`.
struct DelayRow<'a>(f32, &'a str);

impl fmt::Display for DelayRow<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:08x}:{}", self.0.to_bits(), self.1)
    }
}

impl fmt::Debug for DelayRow<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A stat's state as text (floats as bits).
struct StatText<'a>(&'a crate::schema::stats::LiveStat);

impl fmt::Display for StatText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0;
        write!(f, "{:08x}/{:08x}/cd{:08x}/{:?}/[", s.current.to_bits(), s.effective.to_bits(), s.regen_cooldown.to_bits(), s.prev_threshold_states)?;
        for (i, m) in s.active_modifiers.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{}:{:?}", m.key, m.remaining_secs.map(f32::to_bits))?;
        }
        f.write_str("]")
    }
}

/// The cached query the digest walks.
pub type EntityIds = QueryState<(Entity, &'static SpawnId)>;

/// A tie-break for two entities with the same `SpawnId`: a hash of their own values (never `Entity`, never query order).
fn tie_key(world: &World, e: Entity) -> u64 {
    let er = world.entity(e);
    let mut h = Fnv::new();
    if let Some(t) = er.get::<Transform>() {
        for f in [t.translation.x, t.translation.y, t.translation.z, t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w, t.scale.x, t.scale.y, t.scale.z] {
            h.u64(f.to_bits() as u64);
        }
    }
    if let Some(v) = er.get::<Velocity>() {
        for f in [v.linvel.x, v.linvel.y, v.linvel.z, v.angvel.x, v.angvel.y, v.angvel.z] {
            h.u64(f.to_bits() as u64);
        }
    }
    if let Some(f) = er.get::<crate::runtime::EntityFsmState>() {
        h.str(&f.current);
    }
    h.finish()
}

/// Computes the digest of the simulation state. `sink` receives the row text (verbose mode); pass `None` for the hash only.
pub fn compute(world: &mut World, sink: Option<&mut dyn DigestSink>) -> DigestReport {
    let mut ids = world.query::<(Entity, &SpawnId)>();
    compute_with(world, &mut ids, sink)
}

/// [`compute`] with a cached `QueryState` (the system keeps one, so the archetype scan is not rebuilt every tick).
pub fn compute_with(world: &mut World, ids: &mut EntityIds, sink: Option<&mut dyn DigestSink>) -> DigestReport {
    use crate::capabilities::action_bar::CurrentTarget;
    use crate::capabilities::inventory::{Inventory, LoadedContainerUi, LoadedInventoryUi, PlayerInventory};
    use crate::capabilities::npc::NpcAgent;
    use crate::capabilities::player::PlayerTarget;
    use crate::runtime::scene_manager::GameplayHidden;
    use crate::runtime::sim_clock::SimClock;
    use crate::runtime::sim_tick::SimActive;
    use crate::runtime::{DelayedEventQueue, EntityFsmState, LogicState, PendingEntitySpawns, SceneReadyWatermark, SpawnRegistry};
    use crate::schema::stats::{LoadedStats, StatMap};
    use crate::GameVariables;

    let world: &World = world;
    let tick = world.get_resource::<SimTick>().map(|t| t.0).unwrap_or(0);
    let active = world.get_resource::<SimActive>().map(|a| a.0).unwrap_or(true);
    let mut w = DigestWriter::new(sink);

    w.line(Section::Clock, format_args!("format"), format_args!("{DIGEST_FORMAT_VERSION}"));
    w.line(Section::Clock, format_args!("tick"), format_args!("{tick}"));
    if let Some(s) = world.get_resource::<LogicState>() {
        w.line(Section::Fsm, format_args!("logic"), format_args!("{}", s.0));
    }

    let mut ents: Vec<(&str, Entity)> = ids.iter(world).map(|(e, id)| (id.0.as_str(), e)).collect();
    // By id; equal ids by a hash of their own values; never by `Entity` or query order. Duplicates are counted in the registry section.
    ents.sort_by(|a, b| a.0.cmp(b.0).then_with(|| tie_key(world, a.1).cmp(&tie_key(world, b.1))));
    let duplicate_ids = ents.windows(2).filter(|p| p[0].0 == p[1].0).count();
    for (id, e) in &ents {
        let er = world.entity(*e);
        let mut row = w.entity(id);
        if let Some(t) = er.get::<Transform>() {
            row.field(Section::Transform, "pos", format_args!("{:08x},{:08x},{:08x}", t.translation.x.to_bits(), t.translation.y.to_bits(), t.translation.z.to_bits()));
            row.field(Section::Transform, "rot", format_args!("{:08x},{:08x},{:08x},{:08x}", t.rotation.x.to_bits(), t.rotation.y.to_bits(), t.rotation.z.to_bits(), t.rotation.w.to_bits()));
            row.field(Section::Transform, "scale", format_args!("{:08x},{:08x},{:08x}", t.scale.x.to_bits(), t.scale.y.to_bits(), t.scale.z.to_bits()));
        }
        if let Some(v) = er.get::<Velocity>() {
            row.field(
                Section::Velocity,
                "vel",
                format_args!(
                    "{:08x},{:08x},{:08x}/{:08x},{:08x},{:08x}",
                    v.linvel.x.to_bits(),
                    v.linvel.y.to_bits(),
                    v.linvel.z.to_bits(),
                    v.angvel.x.to_bits(),
                    v.angvel.y.to_bits(),
                    v.angvel.z.to_bits()
                ),
            );
        }
        if let Some(f) = er.get::<EntityFsmState>() {
            row.field(Section::Fsm, "fsm", format_args!("{}", f.current));
        }
        if let Some(t) = er.get::<PlayerTarget>() {
            row.field(Section::Target, "target", format_args!("{:?}", t.0));
        }
        if let Some(n) = er.get::<NpcAgent>() {
            row.field(Section::Npc, "npc", format_args!("{:?}/wp{}", n.state, n.current_waypoint));
        }
        if let Some(sm) = er.get::<StatMap>() {
            for (k, s) in sm.0.iter() {
                row.field_args(Section::Stats, format_args!("stat.{k}"), format_args!("{}", StatText(s)));
            }
        }
        if er.contains::<GameplayHidden>() {
            row.flag(Section::Hidden, "gameplay_hidden");
        }
        if let Some(inv) = er.get::<Inventory>() {
            row.field(Section::Inventory, "inv", format_args!("{:?}", inv.slots));
        }
    }

    if let Some(g) = world.get_resource::<LoadedStats>() {
        for (k, v) in g.0.iter() {
            w.line(Section::Stats, format_args!("global_stat[{k}]"), format_args!("{}", StatText(v)));
        }
    }
    if let Some(t) = world.get_resource::<CurrentTarget>() {
        w.line(Section::Target, format_args!("current_target"), format_args!("{:?}", t.0));
    }
    if let Some(m) = world.get_resource::<SceneReadyWatermark>() {
        // Derived: "has the scene-ready point been stamped", never the message counts (they depend on how many events a machine emitted).
        w.line(Section::SceneReady, format_args!("ready_stamped"), format_args!("{},{}", m.ui.is_some(), m.game.is_some()));
    }
    if let Some(u) = world.get_resource::<LoadedInventoryUi>() {
        w.line(Section::Ui, format_args!("open_panels"), format_args!("{:?}", u.open_panels));
    }
    if let Some(c) = world.get_resource::<LoadedContainerUi>() {
        // The container's `SpawnId`, never its `Entity`.
        let id = c.active_container.and_then(|e| world.get::<SpawnId>(e)).map(|s| s.0.as_str());
        w.line(Section::Ui, format_args!("active_container"), format_args!("{id:?}"));
    }
    if let Some(inv) = world.get_resource::<PlayerInventory>() {
        w.line(Section::Inventory, format_args!("player_inv"), format_args!("{:?}", inv.slots));
    }
    if let Some(vars) = world.get_resource::<GameVariables>() {
        // std HashMap: sort the keys (never iterate it as is).
        let mut kv: Vec<(&String, &String)> = vars.0.iter().collect();
        kv.sort();
        for (k, v) in kv {
            w.line(Section::Variables, format_args!("var[{k}]"), format_args!("{v}"));
        }
    }
    if let Some(reg) = world.get_resource::<SpawnRegistry>() {
        w.line(Section::Registry, format_args!("registry"), format_args!("counter={} ids={:?} duplicate_ids={duplicate_ids}", reg.counter, DebugIter(reg.entities.keys())));
    }
    if let Some(q) = world.get_resource::<DelayedEventQueue>() {
        w.line(Section::Queues, format_args!("delayed"), format_args!("{:?}", DebugIter(q.0.iter().map(|(t, n)| DelayRow(*t, n.as_str())))));
    }
    if let Some(q) = world.get_resource::<PendingEntitySpawns>() {
        w.line(Section::Queues, format_args!("pending_spawns"), format_args!("{:?}", DebugIter(q.0.iter().map(|s| s.spawn_id.as_str()))));
    }
    if let Some(slots) = world.get_resource::<crate::capabilities::player::PlayerSlots>() {
        // The SET of slots, reserved or live, without that state: a terrain-deferred player turns live at a wall-clock moment, so a row that said
        // "reserved" or "live" would depend on timing. `LocalSeat` (machine-local) is never hashed. `PlayerSlots` is a `BTreeMap`: ascending order.
        w.line(Section::Player, format_args!("slots"), format_args!("{:?}", slots.iter().map(|(slot, _)| slot).collect::<Vec<u32>>()));
    }
    if let Some(c) = world.get_resource::<SimClock>() {
        w.line(Section::Clock, format_args!("clock"), format_args!("{c:?}"));
    }
    w.finish(tick, active)
}

/// Run condition: the digest is switched on.
pub fn sim_digest_enabled(config: Res<SimDigestConfig>) -> bool {
    config.enabled
}

/// Writes [`LatestDigest`] at the end of every tick that runs while the digest is enabled (a control tick too: see [`DigestReport::active`]).
/// Keeps its `QueryState` between ticks.
pub fn sim_digest_system(world: &mut World, mut ids: Local<Option<EntityIds>>) {
    let state = ids.get_or_insert_with(|| world.query::<(Entity, &SpawnId)>());
    let report = compute_with(world, state, None);
    world.resource_mut::<LatestDigest>().0 = Some(report);
}

/// Registers the opt-in digest. Off until `SimDigestConfig::enabled` is set.
pub struct SimDigestPlugin;

impl Plugin for SimDigestPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimDigestConfig>()
            .init_resource::<LatestDigest>()
            .add_systems(FixedLast, sim_digest_system.run_if(sim_digest_enabled));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv(s: &str) -> u64 {
        let mut h = Fnv::new();
        h.bytes(s.as_bytes());
        h.finish()
    }

    #[test]
    fn fnv_matches_the_published_vectors() {
        // FNV-1a 64 test vectors (Fowler, Noll, Vo).
        assert_eq!(fnv(""), 0xcbf29ce484222325);
        assert_eq!(fnv("a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv("foobar"), 0x85944171f73967e8);
    }

    #[test]
    fn strings_are_length_prefixed() {
        let mut a = Fnv::new();
        a.str("ab");
        a.str("c");
        let mut b = Fnv::new();
        b.str("a");
        b.str("bc");
        assert_ne!(a.finish(), b.finish());
    }

    #[test]
    fn every_section_is_in_one_lane_and_listed_once() {
        for (i, s) in Section::ALL.iter().enumerate() {
            assert_eq!(s.index(), i, "Section::ALL must be in declaration order");
        }
        assert_eq!(Section::Transform.lane(), Lane::Physics);
        assert_eq!(Section::Velocity.lane(), Lane::Physics);
        assert_eq!(Section::Stats.lane(), Lane::Logic);
    }
}
