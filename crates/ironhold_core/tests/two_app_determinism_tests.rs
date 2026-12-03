//! D5: the in-process two-`App` determinism smoke test (`planning/features/d5_two_app_determinism_smoke.md`).
//!
//! The same scripted run goes through several fresh `App`s, each perturbed differently (row order, archetype order, ids, executor
//! kind), and the per-tick records must be identical. **A green run is evidence, not proof:** it only covers the scenarios below,
//! and a race between unordered systems on the multi-threaded executor fails at random, not every time.
//!
//! Each App runs to completion before the next one starts (never frame by frame: `RUNNER_LOCK_REPORT` is process-wide).

use bevy::ecs::schedule::ExecutorKind;
use bevy::prelude::*;
use ironhold_core::runtime::{GameEvent, GameplaySet, SpawnId};

mod support;
use support::setup_test_app;

#[path = "support/determinism.rs"]
mod determinism;
use determinism::*;

/// A run: build an App with the recorder, let `setup` populate it, apply the perturbation, then run `frames` frames.
fn run(
    frames: usize,
    setup: impl Fn(&mut App),
    perturb: impl Fn(&mut World),
    executor: Option<ExecutorKind>,
) -> Vec<Record> {
    let mut app = setup_test_app();
    install_recorder(&mut app);
    if let Some(k) = executor {
        set_fixed_executor(&mut app, k);
    }
    app.update(); // Startup sets `LoadingProject`; one frame before anything else
    setup(&mut app);
    perturb(app.world_mut());
    for _ in 0..frames {
        app.update();
    }
    app.world_mut().remove_resource::<Recorder>().unwrap().records
}

/// A readable failure: the first differing record, both sides, printed as text (not the escaped `Debug` of an `Option<String>`).
fn assert_same(what: &str, a: &[Record], b: &[Record]) {
    if let Some(d) = first_diff(a, b) {
        panic!("{what}: the two runs differ
{d}");
    }
}

// ── Canaries: the harness must be able to fail ─────────────────────────────────────────────────────────────────────────

#[derive(Resource)]
struct Bag(std::collections::HashMap<String, u32>); // det: canary, deliberately order-dependent

/// Emits one event per map entry in iteration order: a std `HashMap` re-seeds per instance, so two Apps disagree.
fn hashmap_canary(bag: Res<Bag>, mut ev: MessageWriter<GameEvent>) {
    for (k, _) in bag.0.iter() {
        ev.write(GameEvent::Trigger(format!("canary.hashmap:{k}")));
    }
}

#[test]
fn canary_a_hashmap_iteration_is_reported_as_a_difference() {
    // 16 or more entries: with two the order would agree half the time.
    let setup = |app: &mut App| {
        let bag = Bag((0..24).map(|i| (format!("k{i:02}"), i)).collect());
        app.insert_resource(bag);
        app.add_systems(FixedUpdate, hashmap_canary.in_set(GameplaySet::Emit));
    };
    let a = run(3, setup, |_| {}, None);
    let b = run(3, setup, |_| {}, None);
    assert!(!a.is_empty(), "the canary must produce records");
    assert!(first_diff(&a, &b).is_some(), "a std HashMap loop must differ between two fresh Apps (the harness is blind to it otherwise)");
}

#[derive(Component)]
struct Tie;

/// Emits one event per entity in *query* order: only a change of row or archetype order moves it.
fn query_order_canary(q: Query<&SpawnId, With<Tie>>, mut ev: MessageWriter<GameEvent>) {
    for id in &q {
        ev.write(GameEvent::Trigger(format!("canary.query:{}", id.0)));
    }
}

fn spawn_ties(app: &mut App) {
    for i in 0..12 {
        app.world_mut().spawn((SpawnId(format!("t{i:02}")), Tie, Transform::default()));
    }
    app.add_systems(FixedUpdate, query_order_canary.in_set(GameplaySet::Emit));
}

#[test]
fn canary_b_query_order_is_reported_as_a_difference_under_row_perturbation() {
    let a = run(3, spawn_ties, |w| perturb_rows(w, 1), None);
    let b = run(3, spawn_ties, |w| perturb_rows(w, 2), None);
    assert!(!a.is_empty());
    assert!(first_diff(&a, &b).is_some(), "P1 with two seeds must reorder a query-order loop (the harness is blind to query order otherwise)");
}

#[test]
fn id_churn_alone_does_not_change_query_order() {
    // P0 changes `Entity` ids only: a query-order canary must NOT move. This is the plan-review finding that made P1/P2 necessary.
    let a = run(3, spawn_ties, |_| {}, None);
    let b = run(3, spawn_ties, |w| perturb_ids(w, 7), None);
    assert_eq!(first_diff(&a, &b), None, "id churn must not reorder queries (if it does, the premise of P1 is wrong)");
}

// ── Harness self-tests ─────────────────────────────────────────────────────────────────────────────────────────────────

#[test]
fn the_same_run_twice_gives_identical_records() {
    let a = run(5, spawn_ties, |_| {}, None);
    let b = run(5, spawn_ties, |_| {}, None);
    assert_eq!(first_diff(&a, &b), None);
    assert_eq!(a.iter().map(|r| r.hash()).collect::<Vec<_>>(), b.iter().map(|r| r.hash()).collect::<Vec<_>>());
}

#[test]
fn the_digest_text_holds_no_entity_id() {
    let recs = run(3, spawn_ties, |w| perturb_ids(w, 3), None);
    let text = format!("{:?}", recs.iter().map(|r| &r.digest).collect::<Vec<_>>());
    // `Entity` prints as `12v0` / `4294967296v0`; a digest row must never contain that shape.
    let bytes = text.as_bytes();
    let leak = (1..bytes.len().saturating_sub(1)).any(|i| bytes[i] == b'v' && bytes[i - 1].is_ascii_digit() && bytes[i + 1].is_ascii_digit() && !text[..i].ends_with("pos="));
    assert!(!leak, "an Entity id leaked into the digest: {text}");
}

#[test]
fn the_fnv_hash_is_pinned() {
    // A fixed algorithm: if this changes, every stored hash changes (and the cross-platform harness breaks).
    let mut h = Fnv::new();
    h.str("ironhold");
    h.u64(42);
    assert_eq!(h.finish(), 3781329231250592360); // cross-checked with an independent FNV-1a implementation (Python)
}

// ── S2: the real 3rd_person_game_demo main scene ───────────────────────────────────────────────────────────────────────
// Recipe from the D5 spike (see the plan): `init_asset::<ColorMaterial>`, one frame before `LoadingScene`, real catalogs, and the
// path-loaded behaviours replaced by pre-added handles (a path load is dropped headless, which would make every FSM inert).

use ironhold_core::runtime::{ActionQueue, LoadedAssetCatalog, LoadedPrefabCatalog, PendingBehavior, PrefabKey, SceneHandleV2};
use ironhold_core::schema::catalog::{AssetCatalog, PrefabCatalog};
use ironhold_core::schema::{Action, AppState, GameSceneV2, ProjectConfig, ProjectConfigHandle, StateMachineAsset};

const DEMO: &str = "../../assets/projects/3rd_person_game_demo";

fn ron_opts() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

fn read<T: serde::de::DeserializeOwned>(path: &str) -> T {
    let s = std::fs::read_to_string(format!("{DEMO}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"));
    ron_opts().from_str(&s).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Loads the demo's main scene and gives every path-loaded behaviour a pre-added asset. Identical in every App.
fn load_demo_scene(app: &mut App) {
    app.init_asset::<ColorMaterial>(); // pixel stat bars panic without it
    let prefabs: PrefabCatalog = read("prefabs/prefabs.ron");
    let assets: AssetCatalog = read("assets.ron");
    app.world_mut().insert_resource(LoadedPrefabCatalog(prefabs.clone()));
    app.world_mut().insert_resource(LoadedAssetCatalog(assets));
    let cfg = app.world_mut().resource_mut::<Assets<ProjectConfig>>().add(ProjectConfig {
        schema_version: 1,
        initial_scene: "scenes/main.scene.ron".to_string(),
        ..Default::default()
    });
    app.world_mut().insert_resource(ProjectConfigHandle(cfg));
    let scene: GameSceneV2 = read("scenes/main.scene.ron");
    let h = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
    app.world_mut().insert_resource(SceneHandleV2(h));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadingScene);
    app.update(); // spawn_scene_v2 runs; the behaviours are still PendingBehavior here (the path load has not been dropped yet)
    let w = app.world_mut();
    let pending: Vec<(Entity, String)> = {
        let mut q = w.query::<(Entity, &PendingBehavior, &PrefabKey)>();
        q.iter(w).map(|(e, _, k)| (e, k.0.clone())).collect()
    };
    assert!(!pending.is_empty(), "the demo scene must have behaviours to pre-add (spike: 6)");
    for (e, key) in pending {
        let path = prefabs.prefabs[&key].behavior.clone().unwrap();
        let fsm: StateMachineAsset = read(&path);
        let handle = w.resource_mut::<Assets<StateMachineAsset>>().add(fsm);
        w.entity_mut(e).insert(PendingBehavior(handle));
    }
    app.update(); // behaviours resolve, entry actions queue
}

fn kill_both_zombies(app: &mut App) {
    // The same tick, the later id first: a loop that happens to be sorted by luck still shows.
    let mut q = app.world_mut().resource_mut::<ActionQueue>();
    q.push(Action::ModifyStat { key: "zombie_02.health".to_string(), delta: -500.0 });
    q.push(Action::ModifyStat { key: "zombie_01.health".to_string(), delta: -500.0 });
}

fn s2_kill_script(app: &mut App) {
    load_demo_scene(app);
    kill_both_zombies(app);
}

/// FOUND BY D5 (2026-12-03): with two same-prefab monsters dying on one tick, the order of the `stat.<id>.health.depleted` events (and so of
/// every action and delayed event after them) follows the `StatMap` query order, which row/archetype perturbation changes. Site: the
/// threshold loop in `stats.rs` (D4). Remove the `ignore` when D4 sorts that loop by `SpawnId`.
#[test]
#[ignore = "D4: stat threshold/expiry loop order (stats.rs ~116)"]
fn s2_two_zombies_die_on_one_tick_identically_under_row_and_archetype_perturbation() {
    let frames = 6 * 64; // six seconds: death anim, corpse swap, overlap timers
    let a = run(frames, s2_kill_script, |_| {}, None);
    assert!(a.iter().any(|r| r.events.iter().any(|e| e.contains("zombie_01"))), "the script must kill something: {:?}", a.len());
    for (name, seed) in [("P1 seed 11", 11u64), ("P1 seed 22", 22), ("P1 seed 33", 33)] {
        let b = run(frames, s2_kill_script, |w| perturb_rows(w, seed), None);
        assert_same(name, &a, &b);
    }
    let c = run(frames, s2_kill_script, |w| { perturb_rows(w, 5); perturb_archetypes(w, 6, |_, _| true); perturb_ids(w, 9) }, None);
    assert_same("P1+P2+P0", &a, &c);
}

fn s2_kill_one_script(app: &mut App) {
    load_demo_scene(app);
    app.world_mut().resource_mut::<ActionQueue>().push(Action::ModifyStat { key: "zombie_01.health".to_string(), delta: -500.0 });
}

/// No tie, so the order must not matter: one zombie dies, swaps to a corpse (a dynamic spawn with a counter id), overlap timers run.
#[test]
fn s2_one_zombie_dies_identically_under_every_perturbation() {
    let frames = 6 * 64;
    let a = run(frames, s2_kill_one_script, |_| {}, None);
    assert!(a.iter().any(|r| r.executed.iter().any(|x| x.contains("Spawn {"))), "the corpse swap must have spawned something");
    for (name, seed) in [("P1 seed 11", 11u64), ("P1 seed 22", 22)] {
        assert_same(name, &a, &run(frames, s2_kill_one_script, |w| perturb_rows(w, seed), None));
    }
    assert_same("P1+P2+P0", &a, &run(frames, s2_kill_one_script, |w| { perturb_rows(w, 5); perturb_archetypes(w, 6, |_, _| true); perturb_ids(w, 9) }, None));
    // P3: single-threaded versus multi-threaded executor (a stand-in for web). A race fails at random: a green run is not proof.
    let st = run(frames, s2_kill_one_script, |_| {}, Some(ExecutorKind::SingleThreaded));
    let mt = run(frames, s2_kill_one_script, |_| {}, Some(ExecutorKind::MultiThreaded));
    assert_same("P3 single vs multi", &st, &mt);
    assert_same("P3 single vs default", &a, &st);
}
