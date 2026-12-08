//! Beta 0.5 P2: the engine-owned sim digest (`runtime/sim_digest.rs`, `planning/features/sim_digest_engine.md`).
//! Most tests build a bare `World` (the digest reads every resource optionally); the opt-in test runs a real `App`.
mod support;

use bevy::prelude::*;
use bevy_rapier3d::prelude::Velocity;
use ironhold_core::capabilities::inventory::Inventory;
use ironhold_core::capabilities::player::{LocalSeat, PlayerSlots, PlayerTarget};
use ironhold_core::runtime::scene_manager::GameplayHidden;
use ironhold_core::runtime::sim_clock::{PauseHold, SimClock};
use ironhold_core::runtime::DelayedEventQueue;
use ironhold_core::schema::items::ItemStack;
use ironhold_core::schema::stats::{LiveStat, StatDef, StatMap};
use ironhold_core::runtime::sim_digest::{compute, DigestReport, DigestSink, LatestDigest, Lane, Section, SimDigestConfig};
use ironhold_core::runtime::{EntityFsmState, SceneReadyWatermark, SpawnId, SpawnRegistry};
use ironhold_core::GameVariables;

#[path = "support/determinism.rs"]
#[allow(dead_code)]
mod determinism;

/// Three entities with a transform, a velocity and an FSM state, and a registry plus variables.
fn world_with(order: &[&str]) -> World {
    let mut world = World::new();
    fill(&mut world, order);
    world
}

fn fill(world: &mut World, order: &[&str]) {
    world.insert_resource(SpawnRegistry::default());
    world.insert_resource(GameVariables::default());
    for id in order {
        let n = id.bytes().map(|b| b as f32).sum::<f32>();
        world.spawn((
            SpawnId((*id).to_string()),
            Transform::from_xyz(n, 1.0, 2.0),
            Velocity { linvel: Vec3::new(n * 0.5, 0.0, 0.0), angvel: Vec3::ZERO },
            EntityFsmState { current: "idle".to_string() },
            PlayerTarget(None),
        ));
    }
}

fn stat(current: f32) -> LiveStat {
    let mut s = LiveStat::new(StatDef { base: 10.0, min: 0.0, max: 20.0, soft_max: None, regen_rate: 0.0, regen_delay: 0.0, thresholds: Vec::new() });
    s.current = current;
    s.effective = current;
    s
}

/// `world_with` plus one non-empty value per `Debug`-hashed kind: a stat, an inventory, a hidden flag, a target, variables, registry ids, a
/// delayed event and a clock hold.
fn golden_world() -> World {
    let mut w = world_with(&["a", "b", "c"]);
    let (a, b, c) = (by_id(&mut w, "a"), by_id(&mut w, "b"), by_id(&mut w, "c"));
    let mut stats = StatMap(Default::default());
    stats.0.insert("hp".to_string(), stat(7.5));
    w.entity_mut(a).insert(stats);
    w.entity_mut(b).insert(Inventory { slots: vec![Some(ItemStack { item_key: "sword".to_string(), count: 2 }), None], max_slots: 2 });
    w.entity_mut(c).insert((GameplayHidden, PlayerTarget(Some("a".to_string()))));
    w.resource_mut::<GameVariables>().0.insert("coins".to_string(), "3".to_string());
    {
        let mut reg = w.resource_mut::<SpawnRegistry>();
        reg.counter = 7;
        for (id, e) in [("a", a), ("b", b), ("c", c)] {
            reg.entities.insert(id.to_string(), e);
        }
    }
    w.insert_resource(DelayedEventQueue(vec![(1.5, "boom".to_string())]));
    w.insert_resource(SimClock::with_hold(PauseHold::Menu));
    // Player slots (S1a): slot 0 reserved (a queued spawn), slot 2 live (entity c).
    let mut slots = PlayerSlots::default();
    slots.reserve(0);
    slots.mark_live(2, c);
    w.insert_resource(slots);
    w
}

fn differing(a: &DigestReport, b: &DigestReport) -> Vec<&'static str> {
    a.sections.iter().zip(&b.sections).filter(|(x, y)| x.1 != y.1).map(|(x, _)| x.0).collect()
}

fn by_id(world: &mut World, id: &str) -> Entity {
    world.query::<(Entity, &SpawnId)>().iter(world).find(|(_, s)| s.0 == id).map(|(e, _)| e).expect("entity")
}

struct Rows(Vec<(String, String)>);
impl DigestSink for Rows {
    fn row(&mut self, scope: &'static str, text: &str) {
        self.0.push((scope.to_string(), text.to_string()));
    }
}

#[test]
fn the_same_world_gives_the_same_report() {
    let mut a = world_with(&["a", "b", "c"]);
    let mut b = world_with(&["a", "b", "c"]);
    assert_eq!(compute(&mut a, None), compute(&mut b, None));
}

#[test]
fn a_golden_world_keeps_its_hashes() {
    // Pinned on purpose: a change to the encoding, the field set or the order of the digest must bump these (and `DIGEST_FORMAT_VERSION`, and
    // P4a's checkpoints with them). It holds one non-empty value of every `Debug`-hashed kind, so a derive change or a toolchain bump shows here.
    let mut w = golden_world();
    let r = compute(&mut w, None);
    assert_eq!((r.logic, r.physics), (GOLDEN_LOGIC, GOLDEN_PHYSICS), "actual: logic {:#018x}, physics {:#018x}", r.logic, r.physics);
}
const GOLDEN_LOGIC: u64 = 0x441130fc6b55075d;
const GOLDEN_PHYSICS: u64 = 0xf55e9c90829a3dc6;

#[test]
fn an_fsm_change_touches_only_the_fsm_section_and_the_logic_lane() {
    let mut w = world_with(&["a", "b"]);
    let before = compute(&mut w, None);
    let e = by_id(&mut w, "b");
    w.get_mut::<EntityFsmState>(e).unwrap().current = "attack".to_string();
    let after = compute(&mut w, None);
    assert_eq!(differing(&before, &after), vec!["fsm"]);
    assert_ne!(before.logic, after.logic);
    assert_eq!(before.physics, after.physics, "an FSM change must not touch the physics lane");
}

#[test]
fn moving_an_entity_touches_only_the_transform_section_and_the_physics_lane() {
    let mut w = world_with(&["a", "b"]);
    let before = compute(&mut w, None);
    let e = by_id(&mut w, "a");
    w.get_mut::<Transform>(e).unwrap().translation.x += 0.001;
    let after = compute(&mut w, None);
    assert_eq!(differing(&before, &after), vec!["transform"]);
    assert_ne!(before.physics, after.physics);
    assert_eq!(before.logic, after.logic);
}

#[test]
fn a_velocity_change_touches_only_the_velocity_section() {
    let mut w = world_with(&["a", "b"]);
    let before = compute(&mut w, None);
    let e = by_id(&mut w, "b");
    w.get_mut::<Velocity>(e).unwrap().angvel.y = 0.25;
    let after = compute(&mut w, None);
    assert_eq!(differing(&before, &after), vec!["velocity"]);
    assert_eq!(before.logic, after.logic);
}

#[test]
fn a_variable_change_touches_only_the_variables_section() {
    let mut w = world_with(&["a"]);
    let before = compute(&mut w, None);
    w.resource_mut::<GameVariables>().0.insert("coins".to_string(), "3".to_string());
    let after = compute(&mut w, None);
    assert_eq!(differing(&before, &after), vec!["variables"]);
}

#[test]
fn float_bits_are_hashed_not_values() {
    // 0.0 and -0.0 compare equal as floats but are different bits: a digest that rounded or compared values would hide a real divergence.
    let mut w = world_with(&["a"]);
    let e = by_id(&mut w, "a");
    w.get_mut::<Transform>(e).unwrap().translation.z = 0.0;
    let zero = compute(&mut w, None);
    w.get_mut::<Transform>(e).unwrap().translation.z = -0.0;
    let neg = compute(&mut w, None);
    assert_ne!(zero.physics, neg.physics);
}

#[test]
fn spawn_order_query_order_and_entity_ids_do_not_reach_the_hash() {
    let mut a = world_with(&["a", "b", "c", "d"]);
    // Reverse spawn order, entity-id churn first (so every `Entity` differs), then the query rows shuffled.
    let mut b = World::new();
    determinism::perturb_ids(&mut b, 7);
    fill(&mut b, &["d", "c", "b", "a"]);
    determinism::perturb_rows(&mut b, 5);
    assert_eq!(compute(&mut a, None), compute(&mut b, None));
}

#[test]
fn a_sink_receives_rows_and_never_changes_the_hashes() {
    let mut w = world_with(&["a", "b"]);
    let plain = compute(&mut w, None);
    let mut rows = Rows(Vec::new());
    let verbose = compute(&mut w, Some(&mut rows));
    assert_eq!(plain, verbose, "verbose mode must hash exactly what quiet mode hashes");
    let ent_a = rows.0.iter().find(|(s, t)| s == "entity" && t.starts_with("ent[a] ")).expect("a's row").1.clone();
    assert!(ent_a.contains(" pos=") && ent_a.contains(" vel=") && ent_a.contains(" fsm=idle"), "row: {ent_a}");
    assert!(!ent_a.contains('\u{1f}') && !ent_a.contains('\u{1e}'), "no hash separators in the text: {ent_a:?}");
    assert!(rows.0.iter().any(|(_, t)| t.starts_with("tick=")));
    // Rows come out sorted by `SpawnId`.
    let order: Vec<&str> = rows.0.iter().filter(|(s, _)| s == "entity").map(|(_, t)| t.split(' ').next().unwrap()).collect();
    assert_eq!(order, vec!["ent[a]", "ent[b]"]);
}

#[test]
fn duplicate_spawn_ids_are_counted_in_the_registry_section() {
    let mut unique = world_with(&["a", "b"]);
    let mut dup = world_with(&["a", "a"]);
    let mut rows = Rows(Vec::new());
    let d = compute(&mut dup, Some(&mut rows));
    assert!(rows.0.iter().any(|(s, t)| s == "registry" && t.contains("duplicate_ids=1")), "rows: {:?}", rows.0);
    assert_ne!(compute(&mut unique, None).section(Section::Registry), d.section(Section::Registry));
}

#[test]
fn the_ready_stamp_is_derived_never_the_message_counts() {
    let stamp = |ui: Option<usize>, game: Option<usize>| {
        let mut w = world_with(&["a"]);
        w.insert_resource(SceneReadyWatermark { ui, game });
        compute(&mut w, None)
    };
    // The counts depend on how many events a machine emitted before the stamp; they must not be in a cross-machine checkpoint.
    assert_eq!(stamp(Some(3), Some(5)), stamp(Some(100), Some(200)));
    assert_ne!(stamp(None, None).section(Section::SceneReady), stamp(Some(3), Some(5)).section(Section::SceneReady));
}

#[test]
fn every_section_has_one_lane_and_physics_is_transform_and_velocity_only() {
    let physics: Vec<_> = Section::ALL.iter().filter(|s| s.lane() == Lane::Physics).map(|s| s.name()).collect();
    assert_eq!(physics, vec!["transform", "velocity"]);
}

#[test]
fn the_digest_is_off_until_enabled_and_then_reports_each_tick() {
    let mut app = support::setup_test_app();
    assert_eq!(*app.world().resource::<SimDigestConfig>(), SimDigestConfig { enabled: false });
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().resource::<LatestDigest>().0.is_none(), "disabled: nothing is computed");
    app.world_mut().resource_mut::<SimDigestConfig>().enabled = true;
    app.update();
    let first = app.world().resource::<LatestDigest>().0.clone().expect("enabled: a report per tick");
    app.update();
    let second = app.world().resource::<LatestDigest>().0.clone().expect("report");
    assert!(second.tick > first.tick, "the report follows the tick ({} then {})", first.tick, second.tick);
}

#[test]
fn a_stat_change_touches_only_the_stats_section_and_the_logic_lane() {
    let mut w = golden_world();
    let before = compute(&mut w, None);
    let a = by_id(&mut w, "a");
    w.get_mut::<StatMap>(a).unwrap().0.get_mut("hp").unwrap().current = 6.0;
    let after = compute(&mut w, None);
    assert_eq!(differing(&before, &after), vec!["stats"]);
    assert_ne!(before.logic, after.logic);
    assert_eq!(before.physics, after.physics);
}

#[test]
fn every_logic_section_in_the_golden_world_reacts_to_its_own_field() {
    // One mutation per section the golden world fills: each must move exactly that section (a deleted field survives otherwise).
    let cases: Vec<(&str, Box<dyn Fn(&mut World)>)> = vec![
        ("inventory", Box::new(|w| {
            let b = by_id(w, "b");
            w.get_mut::<Inventory>(b).unwrap().slots[1] = Some(ItemStack { item_key: "gem".to_string(), count: 1 });
        })),
        ("hidden", Box::new(|w| {
            let c = by_id(w, "c");
            w.entity_mut(c).remove::<GameplayHidden>();
        })),
        ("target", Box::new(|w| {
            let c = by_id(w, "c");
            w.get_mut::<PlayerTarget>(c).unwrap().0 = None;
        })),
        ("queues", Box::new(|w| w.resource_mut::<DelayedEventQueue>().0.push((2.0, "later".to_string())))),
        ("clock", Box::new(|w| {
            w.resource_mut::<SimClock>().hold(PauseHold::Session);
        })),
        ("registry", Box::new(|w| w.resource_mut::<SpawnRegistry>().counter = 8)),
        ("player", Box::new(|w| { w.resource_mut::<PlayerSlots>().reserve(3); })),
    ];
    for (section, mutate) in cases {
        let mut w = golden_world();
        let before = compute(&mut w, None);
        mutate(&mut w);
        let after = compute(&mut w, None);
        assert_eq!(differing(&before, &after), vec![section], "mutating the {section} field must move only that section");
    }
}

#[test]
fn the_verbose_rows_carry_the_lists_the_hash_saw() {
    // A list-valued line is formatted twice (hash, then text). A single-use iterator would print an empty list the second time.
    let mut w = golden_world();
    let mut rows = Rows(Vec::new());
    compute(&mut w, Some(&mut rows));
    let line = |scope: &str| rows.0.iter().find(|(s, _)| s == scope).map(|(_, t)| t.clone()).unwrap_or_default();
    assert!(line("registry").contains("ids=[\"a\", \"b\", \"c\"]"), "registry row: {}", line("registry"));
    assert!(line("queues").contains("delayed=[3fc00000:boom]"), "queues row: {}", line("queues"));
}

#[test]
fn duplicate_ids_with_different_values_hash_the_same_in_any_query_order() {
    let build = |reverse: bool| {
        let mut w = World::new();
        fill(&mut w, &["x"]);
        let mut spawn = |dx: f32| {
            w.spawn((SpawnId("dup".to_string()), Transform::from_xyz(dx, 0.0, 0.0), EntityFsmState { current: format!("s{dx}") }));
        };
        if reverse {
            spawn(2.0);
            spawn(1.0);
        } else {
            spawn(1.0);
            spawn(2.0);
        }
        determinism::perturb_rows(&mut w, if reverse { 3 } else { 0 });
        w
    };
    assert_eq!(compute(&mut build(false), None), compute(&mut build(true), None));
}

#[test]
fn a_value_containing_the_framing_bytes_cannot_forge_another_field() {
    // Without escaping, these two byte streams are identical (`var[a]\x1fb\x1evar[c]\x1fd\x1e`).
    let state = |vars: &[(&str, &str)]| {
        let mut w = world_with(&["a"]);
        for (k, v) in vars {
            w.resource_mut::<GameVariables>().0.insert(k.to_string(), v.to_string());
        }
        compute(&mut w, None)
    };
    let forged = state(&[("a", "b\u{1e}var[c]\u{1f}d")]);
    let real = state(&[("a", "b"), ("c", "d")]);
    assert_ne!(forged.section(Section::Variables), real.section(Section::Variables));
    assert_ne!(forged.logic, real.logic);
}

#[test]
fn an_entity_with_no_hashed_component_still_counts() {
    let mut empty = world_with(&["a"]);
    let before = compute(&mut empty, None);
    empty.spawn(SpawnId("ghost".to_string()));
    let after = compute(&mut empty, None);
    assert_eq!(differing(&before, &after), vec!["registry"], "a bare entity is visible in a logic section, not only as physics drift");
}

#[test]
fn a_held_tick_is_reported_as_inactive_with_the_same_tick() {
    let mut app = support::setup_test_app();
    app.world_mut().resource_mut::<SimDigestConfig>().enabled = true;
    app.update();
    app.update();
    let running = app.world().resource::<LatestDigest>().0.clone().expect("report");
    assert!(running.active);
    app.world_mut().resource_mut::<SimClock>().hold(PauseHold::Menu);
    app.update();
    let held = app.world().resource::<LatestDigest>().0.clone().expect("report");
    assert_eq!(held.tick, running.tick, "a held (control) tick does not advance the tick");
    assert!(!held.active, "and says so");
}

#[test]
fn the_player_section_hashes_the_set_of_slots_without_their_reserved_or_live_state() {
    // A terrain-deferred player turns live at a wall-clock moment: "reserved" vs "live" must not reach the hash, only the SET of slots.
    let mut reserved = golden_world();
    let mut live = golden_world();
    let (a, c) = (by_id(&mut live, "a"), by_id(&mut live, "c"));
    {
        let mut slots = PlayerSlots::default();
        slots.mark_live(0, a); // was reserved
        slots.reserve(2); // was live
        live.insert_resource(slots);
    }
    let _ = c;
    let (r, l) = (compute(&mut reserved, None), compute(&mut live, None));
    assert_eq!(r, l, "the same set of slots hashes the same, whichever state each slot is in");
    // A different set moves only the player section (and the logic lane).
    live.resource_mut::<PlayerSlots>().release_slot(0);
    let after = compute(&mut live, None);
    assert_eq!(differing(&l, &after), vec!["player"]);
    assert_ne!(l.logic, after.logic);
    assert_eq!(l.physics, after.physics);
    assert_eq!(Section::Player.lane(), Lane::Logic);
}

#[test]
fn a_local_seat_is_never_hashed() {
    // `LocalSeat` is machine-local (ring layer, viewport): two machines with different viewports must agree.
    let mut a = golden_world();
    let before = compute(&mut a, None);
    let e = by_id(&mut a, "a");
    a.entity_mut(e).insert(LocalSeat { local_index: 5, viewport: Some(3) });
    assert_eq!(before, compute(&mut a, None));
    a.get_mut::<LocalSeat>(e).unwrap().viewport = None;
    assert_eq!(before, compute(&mut a, None));
}

#[test]
fn the_verbose_player_row_lists_the_slots() {
    let mut w = golden_world();
    let mut rows = Rows(Vec::new());
    compute(&mut w, Some(&mut rows));
    let row = rows.0.iter().find(|(s, _)| s == "player").map(|(_, t)| t.clone()).unwrap_or_default();
    assert!(row.contains("slots=[0, 2]"), "player row: {row:?}");
}
