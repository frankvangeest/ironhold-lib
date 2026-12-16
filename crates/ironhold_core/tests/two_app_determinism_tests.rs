//! D5: the in-process two-`App` determinism smoke test (`planning/features/d5_two_app_determinism_smoke.md`).
//!
//! The same scripted run goes through several fresh `App`s, each perturbed differently (row order, archetype order, ids, executor
//! kind), and the per-tick records must be identical. **A green run is evidence, not proof:** it only covers the scenarios below,
//! and a race between unordered systems on the multi-threaded executor fails at random, not every time.
//!
//! Each App runs to completion before the next one starts (never frame by frame). Cargo runs this binary's tests on parallel threads, so no test here may
//! touch process-wide state (`cursor_capture`'s `RUNNER_LOCK_REPORT`, env vars): nothing relies on the one-after-another order for isolation.

use bevy::ecs::schedule::ExecutorKind;
use bevy::prelude::*;
use ironhold_core::runtime::{GameEvent, GameplaySet, SpawnId};

mod support;
use support::setup_test_app;

#[path = "support/determinism.rs"]
mod determinism;
use determinism::*;

thread_local! {
    /// P0 before the scene exists: churn entity ids right after the first frame so every scene entity gets a shifted id (a churn after the scene
    /// only shifts the ids of later spawns). Set by `check_ties` around its runs; thread-local because the tests run on parallel threads.
    static PRE_CHURN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// A run: build an App with the recorder, let `setup` populate it, apply the perturbation, then run `script` (which drives the frames).
fn run_with(
    setup: impl Fn(&mut App),
    perturb: impl Fn(&mut World),
    executor: Option<ExecutorKind>,
    script: impl Fn(&mut App),
) -> Vec<Record> {
    let mut app = setup_test_app();
    install_recorder(&mut app);
    if let Some(k) = executor {
        set_fixed_executor(&mut app, k);
    }
    app.update(); // Startup sets `LoadingProject`; one frame before anything else
    if let Some(seed) = PRE_CHURN.with(|c| c.get()) {
        perturb_ids(app.world_mut(), seed);
    }
    setup(&mut app);
    perturb(app.world_mut());
    script(&mut app);
    app.world_mut().remove_resource::<Recorder>().unwrap().records
}

/// `run_with` where the script is just `frames` idle frames.
fn run(
    frames: usize,
    setup: impl Fn(&mut App),
    perturb: impl Fn(&mut World),
    executor: Option<ExecutorKind>,
) -> Vec<Record> {
    run_with(setup, perturb, executor, |app| {
        for _ in 0..frames {
            app.update();
        }
    })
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
    let a = run(3, spawn_ties, |_| {}, None);
    let b = run(3, spawn_ties, |w| perturb_rows(w, 0), None);
    assert!(!a.is_empty());
    assert!(first_diff(&a, &b).is_some(), "P1 (a full reverse) must reorder a query-order loop (the harness is blind to query order otherwise)");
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
fn the_records_hold_no_entity_id() {
    // `Entity` prints as `12v0` / `4294967296v3`: digits, a `v`, digits. Check every section of a real scene's records (inventories, targets, stats, registry).
    let recs = run_with(with_player, |w| perturb_ids(w, 3), None, |app| { idle(app, 2); press(app, KeyCode::KeyT); idle(app, 64); });
    assert!(recs.len() > 3);
    for r in &recs {
        for section in [&r.events, &r.queued, &r.executed, &r.digest] {
            for line in section.iter() {
                let b = line.as_bytes();
                let leak = (1..b.len().saturating_sub(1)).any(|i| b[i] == b'v' && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit());
                assert!(!leak, "an Entity id leaked into a record: {line}");
            }
        }
    }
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

/// Pre-added behaviour assets by prefab key. A path-loaded behaviour is dropped headless (and when it is dropped depends on an IO thread), so every
/// `PendingBehavior` gets the pre-added handle, including the ones of entities spawned while the script runs (corpses, bursts).
#[derive(Resource)]
struct BehaviorCache(std::collections::BTreeMap<String, Handle<StateMachineAsset>>);

fn swap_path_behaviors(mut commands: Commands, pending: Query<(Entity, &PrefabKey), With<PendingBehavior>>, cache: Res<BehaviorCache>) {
    for (e, key) in &pending {
        if let Some(h) = cache.0.get(&key.0) {
            commands.entity(e).insert(PendingBehavior(h.clone()));
        }
    }
}

/// Loads the demo's main scene and gives every path-loaded behaviour a pre-added asset. Identical in every App.
fn load_demo_scene(app: &mut App) {
    app.init_asset::<ColorMaterial>(); // pixel stat bars panic without it
    let prefabs: PrefabCatalog = read("prefabs/prefabs.ron");
    let assets: AssetCatalog = read("assets.ron");
    let mut cache = std::collections::BTreeMap::new();
    for (key, def) in &prefabs.prefabs {
        if let Some(path) = &def.behavior {
            let fsm: StateMachineAsset = read(path);
            cache.insert(key.clone(), app.world_mut().resource_mut::<Assets<StateMachineAsset>>().add(fsm));
        }
    }
    app.world_mut().insert_resource(BehaviorCache(cache));
    app.add_systems(FixedFirst, swap_path_behaviors); // runtime spawns: swapped at the start of the tick after they appear, before they can be dropped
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
    // The scene's own entities: swap before the next frame can drop them (the `FixedFirst` system only runs on a tick).
    let w = app.world_mut();
    let pending: Vec<(Entity, String)> = {
        let mut q = w.query::<(Entity, &PendingBehavior, &PrefabKey)>();
        q.iter(w).map(|(e, _, k)| (e, k.0.clone())).collect()
    };
    assert!(!pending.is_empty(), "the demo scene must have behaviours to pre-add (spike: 6)");
    for (e, key) in pending {
        let h = w.resource::<BehaviorCache>().0[&key].clone();
        w.entity_mut(e).insert(PendingBehavior(h));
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
/// threshold loop in `stats.rs` (D4). Guards the `SpawnId` sort in `stats.rs` (D4).
#[test]
fn s2_two_zombies_die_on_one_tick_identically_under_row_and_archetype_perturbation() {
    let frames = 6 * 64; // six seconds: death anim, corpse swap, overlap timers
    let a = run(frames, s2_kill_script, |_| {}, None);
    assert!(a.iter().any(|r| r.events.iter().any(|e| e.contains("zombie_01"))), "the script must kill something: {:?}", a.len());
    for (name, seed) in [("P1 reverse", 0u64), ("P1 seed 11", 11), ("P1 seed 22", 22)] {
        let b = run(frames, s2_kill_script, |w| perturb_continuous(w, seed, false), None);
        assert_same(name, &a, &b);
    }
    let c = run(frames, s2_kill_script, |w| perturb_continuous(w, 5, true), None);
    assert_same("P1+P2", &a, &c);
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
    for (name, seed) in [("P1 reverse", 0u64), ("P1 seed 11", 11), ("P1 seed 22", 22)] {
        assert_same(name, &a, &run(frames, s2_kill_one_script, |w| perturb_continuous(w, seed, false), None));
    }
    assert_same("P1+P2", &a, &run(frames, s2_kill_one_script, |w| perturb_continuous(w, 5, true), None));
    // P3: single-threaded versus multi-threaded executor (a stand-in for web). A race fails at random: a green run is not proof.
    let st = run(frames, s2_kill_one_script, |_| {}, Some(ExecutorKind::SingleThreaded));
    let mt = run(frames, s2_kill_one_script, |_| {}, Some(ExecutorKind::MultiThreaded));
    assert_same("P3 single vs multi", &st, &mt);
}

// ── S2 ties: one site each, so a failure names its D4 site ─────────────────────────────────────────────────────────────

use ironhold_core::capabilities::player::{CharacterController, PlayerTarget};
use ironhold_core::schema::player::InputMap;

fn player_controller() -> CharacterController {
    let prefabs: PrefabCatalog = read("prefabs/prefabs.ron");
    let project: ironhold_core::schema::ProjectConfig = read("3rd_person_game_demo.project.ron");
    let entry = project.seat_inputs.iter().find(|e| e.seat.index() == 0).expect("the demo configures seat p1");
    let inputs: InputMap = InputMap::resolve(Some(entry), prefabs.prefabs["player_warrior"].components.controls, 0);
    CharacterController {
        walk_speed: 5.0, run_speed: 8.0, rot_speed: 2.0, inputs, is_running: false, jump_velocity: 5.94,
        double_jump_enabled: false, double_jump_velocity: 5.94, jumps_used: 0, max_jumps: 1, collider_radius: 0.4,
        ground_cast_length: 0.3, max_walkable_slope_deg: 45.0, coyote_time_secs: 0.1, coyote_ticks_remaining: 0,
        idle_drag: 0.8, jump_air_grace: 0, jump_liftoff_y: None,
    }
}

fn place(app: &mut App, id: &str, pos: Vec3) {
    let e = *app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities.get(id).unwrap_or_else(|| panic!("the demo scene no longer has `{id}`: these tests rely on 3rd_person_game_demo main.scene.ron ids"));
    app.world_mut().entity_mut(e).get_mut::<Transform>().unwrap().translation = pos;
}

/// The demo scene plus a player at the origin; each test then mirrors the entities under test around it (bit-equal distances).
fn with_player(app: &mut App) {
    load_demo_scene(app);
    app.world_mut().spawn((
        SpawnId("player_01".to_string()),
        Transform::from_translation(Vec3::ZERO),
        player_controller(),
        PlayerTarget::default(),
    ));
    let player = app.world_mut().query_filtered::<Entity, With<CharacterController>>().single(app.world()).unwrap();
    app.world_mut().resource_mut::<ironhold_core::runtime::SpawnRegistry>().entities.insert("player_01".to_string(), player);
}

fn press(app: &mut App, key: KeyCode) {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    app.update();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
}

/// Checks a tie scenario against continuous P1 (a full reverse, and a seeded shuffle every tick), P1+P2 (a tagged subset, runtime spawns included) and
/// P0 before the scene exists. The A run is unperturbed. (A one-shot perturbation would be undone by the first component the script inserts.)
fn check_ties(setup: impl Fn(&mut App) + Copy, script: impl Fn(&mut App) + Copy) {
    let a = run_with(setup, |_| {}, None, script);
    assert!(!a.is_empty());
    assert_same("continuous P1 reverse", &a, &run_with(setup, |w| perturb_continuous(w, 0, false), None, script));
    assert_same("continuous P1 seed 11", &a, &run_with(setup, |w| perturb_continuous(w, 11, false), None, script));
    assert_same("continuous P1+P2 seed 22", &a, &run_with(setup, |w| perturb_continuous(w, 22, true), None, script));
    PRE_CHURN.with(|c| c.set(Some(9)));
    let churned = run_with(setup, |w| perturb_continuous(w, 33, true), None, script);
    PRE_CHURN.with(|c| c.set(None));
    assert_same("P0 before the scene + continuous P1+P2", &a, &churned);
}

fn idle(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

/// FOUND BY D5 (2026-12-03): two NPCs that spot the player on one tick must emit `npc.player_spotted:<id>` in `SpawnId` order whatever the query order (`npc.rs` event emission, D4).
#[test]
fn s2_two_npcs_equidistant_from_one_player() {
    let setup = |app: &mut App| {
        with_player(app);
        place(app, "snake_01", Vec3::new(-5.0, 0.0, 0.0));
        place(app, "snake_02", Vec3::new(5.0, 0.0, 0.0));
        place(app, "spider_01", Vec3::new(0.0, 0.0, -5.0));
        place(app, "spider_02", Vec3::new(0.0, 0.0, 5.0));
    };
    let script = |app: &mut App| idle(app, 3 * 64);
    let a = run_with(setup, |_| {}, None, script);
    assert!(a.iter().any(|r| r.events.iter().any(|e| e.starts_with("npc.player_spotted:"))), "an NPC must spot the player, or this test is vacuous");
    check_ties(setup, script);
}

/// R1b: an NPC the animation loading guard still hides (`Visibility::Hidden`, no `GameplayHidden`) acts exactly like a visible one; a `GameplayHidden` NPC
/// does not. The first run would change with asset IO timing if `npc.rs` read `Visibility`.
#[test]
fn s2_a_presentation_hidden_npc_spots_the_player_but_a_gameplay_hidden_one_does_not() {
    let spotted = |a: &[Record], id: &str| a.iter().any(|r| r.events.iter().any(|e| e == &format!("npc.player_spotted:{id}")));
    let setup = |app: &mut App| {
        with_player(app);
        place(app, "snake_01", Vec3::new(-5.0, 0.0, 0.0));
        place(app, "snake_02", Vec3::new(5.0, 0.0, 0.0));
        let reg = app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities.clone();
        // Inserted after the NPCs' behaviours are active in the real flow; here right after placement, which is the same state for the NPC system.
        app.world_mut().entity_mut(reg["snake_01"]).insert(Visibility::Hidden);
        app.world_mut().entity_mut(reg["snake_02"]).insert(ironhold_core::runtime::scene_manager::GameplayHidden);
    };
    let script = |app: &mut App| {
        idle(app, 3 * 64);
        // The setup inserts must still be in place (a behaviour entry action or the reveal guard must not have overwritten them), or the asserts below prove less.
        let reg = app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities.clone();
        assert_eq!(app.world().get::<Visibility>(reg["snake_01"]), Some(&Visibility::Hidden), "snake_01 is still presentation-hidden");
        assert!(app.world().get::<ironhold_core::runtime::scene_manager::GameplayHidden>(reg["snake_02"]).is_some(), "snake_02 still carries the marker");
    };
    let a = run_with(setup, |_| {}, None, script);
    assert!(spotted(&a, "snake_01"), "a presentation-hidden NPC still spots the player");
    assert!(!spotted(&a, "snake_02"), "a GameplayHidden NPC does nothing");
    check_ties(setup, script);
}

/// The `entity.interacted:` / `entity.interact_blocked:` / `player.attack_missed` events of a run, in order.
fn press_events(a: &[Record]) -> Vec<&String> {
    a.iter().flat_map(|r| r.events.iter()).filter(|e| e.starts_with("entity.interact") || e.as_str() == "player.attack_missed").collect()
}

/// R1 (2026-12-04): one press with two containers at a bit-equal distance acts on ONE of them, the id that sorts first (`interactable.rs`). D4 only ordered the
/// two events; R1 fires the nearest only. The chests are re-placed right before the press (their bodies settle on different heights otherwise).
#[test]
fn s2_interact_with_two_chests_at_an_exact_tie_acts_on_the_first_id_only() {
    let setup = |app: &mut App| { with_player(app); };
    let script = |app: &mut App| {
        idle(app, 2);
        place(app, "chest_01", Vec3::new(-1.0, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(1.0, 0.0, 0.0));
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script);
    assert_eq!(press_events(&a), ["entity.interacted:chest_01"], "exactly one interact, on the id that sorts first");
    check_ties(setup, script);
}

/// R1: the nearer of two containers wins, whatever the ids and the row order.
#[test]
fn s2_interact_with_two_chests_the_nearer_one_wins() {
    let setup = |app: &mut App| { with_player(app); };
    let script = |app: &mut App| {
        idle(app, 2);
        place(app, "chest_01", Vec3::new(-1.5, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(1.0, 0.0, 0.0));
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script);
    assert_eq!(press_events(&a), ["entity.interacted:chest_swords_01"]);
    check_ties(setup, script);
}

/// R1: an interactable hidden by `SetEntityVisible(false)` is skipped (the nearer one is hidden, the press goes to the farther visible one), and a press with only
/// hidden ones in range is a miss. The marker is `GameplayHidden`, set by the action, not `Visibility`.
#[test]
fn s2_interact_skips_an_interactable_hidden_by_set_entity_visible() {
    let setup = |app: &mut App| { with_player(app); };
    let hide = |app: &mut App, id: &str| {
        app.world_mut().resource_mut::<ironhold_core::runtime::ActionQueue>().push(ironhold_core::schema::Action::SetEntityVisible { entity: id.to_string(), visible: false });
        idle(app, 2);
    };
    let script_one = |app: &mut App| {
        idle(app, 2);
        hide(app, "chest_swords_01");
        place(app, "chest_01", Vec3::new(-1.5, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(1.0, 0.0, 0.0));
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script_one);
    assert_eq!(press_events(&a), ["entity.interacted:chest_01"], "the hidden nearer chest must not swallow the press");
    check_ties(setup, script_one);

    let script_both = |app: &mut App| {
        idle(app, 2);
        hide(app, "chest_swords_01");
        hide(app, "chest_01");
        place(app, "chest_01", Vec3::new(-1.5, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(1.0, 0.0, 0.0));
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let b = run_with(setup, |_| {}, None, script_both);
    assert_eq!(press_events(&b), ["player.attack_missed"], "only hidden interactables in range: a miss");
    check_ties(setup, script_both);
}

/// R1: `SetEntityVisible(true)` clears `GameplayHidden`, so a respawned dummy answers F again (the stats_demo / primitive_world pattern).
#[test]
fn s2_interact_answers_again_once_the_entity_is_shown() {
    let setup = |app: &mut App| { with_player(app); };
    let set = |app: &mut App, visible: bool| {
        app.world_mut().resource_mut::<ironhold_core::runtime::ActionQueue>().push(ironhold_core::schema::Action::SetEntityVisible { entity: "chest_01".to_string(), visible });
        idle(app, 2);
    };
    let script = |app: &mut App| {
        idle(app, 2);
        set(app, false);
        set(app, true);
        place(app, "chest_01", Vec3::new(-1.0, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(20.0, 0.0, 0.0));
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script);
    assert_eq!(press_events(&a), ["entity.interacted:chest_01"], "hidden, then shown again: interactable again");
    check_ties(setup, script);
}

/// R1: `Visibility::Hidden` alone (what the animation guard puts on every `animation_policy` entity until its asset has loaded) does NOT make an interactable
/// unreachable: the simulation-owned `GameplayHidden` decides, so interact does not depend on asset IO timing.
#[test]
fn s2_interact_ignores_a_presentation_only_visibility_hidden() {
    let setup = |app: &mut App| { with_player(app); };
    let script = |app: &mut App| {
        idle(app, 2);
        place(app, "chest_01", Vec3::new(-1.0, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(1.5, 0.0, 0.0));
        let e = *app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities.get("chest_01").unwrap();
        app.world_mut().entity_mut(e).insert(Visibility::Hidden);
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script);
    assert_eq!(press_events(&a), ["entity.interacted:chest_01"]);
}

/// D4 (2026-12-04): two players press interact on one tick, each in range of a different chest only. Which player's press is handled first decides the
/// order of the two `entity.interacted` events; with no `PlayerSlot` on either player (both count as index 0) it follows `SpawnId` order
/// (`interactable.rs`), not the order the player query walks; R2 adds the player number first (`s2_interact_presses_are_handled_in_player_number_order`).
/// Added by the D4 mutation check: the two-chests scenario above has one player, so removing the player sort survived.
#[test]
fn s2_two_players_interact_on_one_tick_each_with_their_own_chest() {
    let setup = |app: &mut App| {
        with_player(app);
        let second = app.world_mut().spawn((
            SpawnId("player_02".to_string()),
            Transform::default(),
            player_controller(),
            PlayerTarget::default(),
        )).id();
        app.world_mut().resource_mut::<ironhold_core::runtime::SpawnRegistry>().entities.insert("player_02".to_string(), second);
    };
    let script = |app: &mut App| {
        idle(app, 2);
        // Re-place right before the press (bodies settle on different heights). Each player stands 1 m from one chest and far from the other.
        place(app, "chest_01", Vec3::new(-20.0, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(20.0, 0.0, 0.0));
        // player_01 stands at the chest that sorts LAST, so "player id order" and "chest id order" give opposite results.
        place(app, "player_01", Vec3::new(19.0, 0.0, 0.0));
        place(app, "player_02", Vec3::new(-19.0, 0.0, 0.0));
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script);
    let interacted: Vec<&String> = a.iter().flat_map(|r| r.events.iter()).filter(|e| e.starts_with("entity.interacted:")).collect();
    assert_eq!(
        interacted,
        ["entity.interacted:chest_swords_01", "entity.interacted:chest_01"],
        "each player must interact with its own chest, in player-id order (player_01 first; neither has a PlayerSlot, so both count as index 0), or this test is vacuous"
    );
    check_ties(setup, script);
}

/// FOUND BY D5 (2026-12-03): Tab with two targets at a bit-equal distance picks the first in query order (`targeting.rs` ~415: a stable sort by
/// distance only), so the chosen target follows the row order (D4: tie-break by `SpawnId`).
#[test]
fn s2_tab_target_with_two_equidistant_targets() {
    let setup = |app: &mut App| {
        with_player(app);
        place(app, "zombie_01", Vec3::new(-4.0, 0.0, 0.0));
        place(app, "zombie_02", Vec3::new(4.0, 0.0, 0.0));
    };
    // Re-place both right before the press: the physics bodies settle on slightly different heights, which would break the tie.
    let script = |app: &mut App| {
        idle(app, 2);
        place(app, "zombie_01", Vec3::new(-4.0, 0.0, 0.0));
        place(app, "zombie_02", Vec3::new(4.0, 0.0, 0.0));
        press(app, KeyCode::KeyT); // the demo's `target_next`
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script);
    assert!(a.iter().any(|r| r.digest.iter().any(|d| d.contains("target=Some"))), "Tab must have picked a target, or this test is vacuous");
    check_ties(setup, script);
}

/// FOUND BY D5 (2026-12-03, after the review made the perturbation continuous; the one-shot version was green by construction because the
/// `DespawnTimer` insert re-sorted the rows): two timers expiring on one tick push `Despawn` in `SpawnId` order (`despawn_timer.rs`, D4).
#[test]
fn s2_two_despawn_timers_expire_on_one_tick() {
    let setup = load_demo_scene;
    let script = |app: &mut App| {
        let mut q = app.world_mut().resource_mut::<ActionQueue>();
        q.push(Action::SetDespawnTimer { entity: "chest_swords_01".to_string(), delay_secs: 1.0 });
        q.push(Action::SetDespawnTimer { entity: "chest_01".to_string(), delay_secs: 1.0 });
        idle(app, 3 * 64);
    };
    let a = run_with(setup, |_| {}, None, script);
    let last = a.last().unwrap();
    assert!(!last.digest.iter().any(|d| d.starts_with("ent[chest_01]")) && !last.digest.iter().any(|d| d.starts_with("ent[chest_swords_01]")), "both chests must have despawned, or this test is vacuous");
    check_ties(setup, script);
}

// ── S3 and the spawn burst ─────────────────────────────────────────────────────────────────────────────────────────────

use ironhold_core::runtime::scene_manager::ReplaceLoad;

fn spawn_burst(prefix: &str, n: usize) -> Vec<Action> {
    (0..n)
        .rev() // the later ids first: a loop that is sorted by luck still shows
        .map(|i| Action::Spawn {
            prefab: "enemy_snake".to_string(),
            id: Some(format!("{prefix}{i}")),
            position: Some((i as f32 * 2.0, 0.0, 20.0)),
            spawn_point: None,
            yaw_deg: None,
            at_entity: None,
            seat: None,
        })
        .collect()
}

/// More spawns than `SPAWNS_PER_TICK` in one batch: the drain order and the ids it assigns must not depend on anything but the queue.
/// FOUND BY D5 (2026-12-03, after the review made the perturbation continuous): behaviours of same-prefab entities resolving on one tick push their
/// `entry_actions` in query order (`resolve_pending_behaviors_system`, `entity_spawner.rs` ~582-616), so the order of the first actions of a spawn burst
/// must not follow the row order (D4).
#[test]
fn s2_a_spawn_burst_over_the_per_tick_limit() {
    let setup = load_demo_scene;
    let script = |app: &mut App| {
        let mut q = app.world_mut().resource_mut::<ActionQueue>();
        for a in spawn_burst("burst_", 7) {
            q.push(a);
        }
        idle(app, 6);
    };
    let a = run_with(setup, |_| {}, None, script);
    let last = a.last().unwrap();
    assert!(last.digest.iter().any(|d| d.starts_with("ent[burst_6]")), "the burst must have spawned (is `enemy_snake` still a prefab?)");
    check_ties(setup, script);
}

/// A Replace load with delayed events and spawns pending (Decision 3 of the 4b/4c round: the old scene's queues must not reach the new one).
#[test]
fn s3_a_replace_load_with_delayed_events_and_spawns_pending() {
    let setup = load_demo_scene;
    let script = |app: &mut App| {
        {
            let mut q = app.world_mut().resource_mut::<ActionQueue>();
            q.push(Action::EmitEventAfterDelay { event: "late.b".to_string(), delay_secs: 2.0 });
            q.push(Action::EmitEventAfterDelay { event: "late.a".to_string(), delay_secs: 2.0 });
            for a in spawn_burst("old_", 5) {
                q.push(a);
            }
            q.push(Action::LoadScene("scenes/next.scene.ron".to_string()));
        }
        // Frames until the executor's tick has taken the request.
        for _ in 0..8 {
            app.update();
            if *app.world().resource::<ReplaceLoad>() != ReplaceLoad::Idle {
                break;
            }
        }
        // What the asset server would do once the new scene has loaded: an in-memory scene under the handle the executor inserted.
        let scene: GameSceneV2 = ron::de::from_str("(schema_version: 2, entities: [], ui: [])").unwrap();
        let h = app.world_mut().resource_mut::<Assets<GameSceneV2>>().add(scene);
        app.world_mut().insert_resource(SceneHandleV2(h));
        idle(app, 6 * 64);
    };
    let a = run_with(setup, |_| {}, None, script);
    let last = a.last().unwrap();
    assert!(!last.digest.iter().any(|d| d.starts_with("ent[old_") || d.starts_with("ent[zombie_01]")), "the old world must be gone");
    assert!(!a.iter().any(|r| r.events.iter().any(|e| e == "late.a")), "a delayed event of the old scene must not fire in the new one");
    check_ties(setup, script);
}

// ── The recorder must not change what it observes; the conflict dump ───────────────────────────────────────────────────

fn fixed_report(with_recorder: bool) -> support::UpdateReport {
    let mut app = setup_test_app();
    if with_recorder {
        install_recorder(&mut app);
    }
    support::inspect_schedule(&mut app, FixedUpdate)
}

fn engine_order(r: &support::UpdateReport) -> Vec<String> {
    r.order.iter().filter(|n| n.contains("ironhold_core::")).cloned().collect()
}

#[test]
fn the_recorder_adds_no_ordering_change_and_no_conflict_to_fixed_update() {
    let without = fixed_report(false);
    let with = fixed_report(true);
    // The topological order of *unordered* systems may shift when systems are added (the recorder's registration changes the tie-break). That is
    // harmless for systems with no data conflict, but NOT for `Commands`: command buffers apply in topological order and `conflicting_systems()` does
    // not see them, so a shift can reorder spawns and inserts (rows, archetypes, ids). So compare the set and the conflicts here, and treat
    // `the_recorder_does_not_change_the_final_state` (the end state of a scenario) as the real evidence; a topology perturbation is a logged follow-up.
    let sorted = |r: &support::UpdateReport| { let mut v = engine_order(r); v.sort(); v };
    assert_eq!(sorted(&without), sorted(&with), "the recorder must not add, remove or rename an engine system");
    let is_recorder = |n: &str| n.contains("record_");
    let engine_conflicts = |r: &support::UpdateReport| -> Vec<(String, String, Vec<String>)> {
        r.conflicts.iter().filter(|(a, b, _)| !is_recorder(a) && !is_recorder(b)).cloned().collect()
    };
    assert_eq!(engine_conflicts(&without), engine_conflicts(&with), "the recorder must not change the engine's own conflicts");
    let own: Vec<_> = with.conflicts.iter().filter(|(a, b, _)| is_recorder(a) || is_recorder(b)).collect();
    assert!(own.is_empty(), "the recorder must not be ambiguous with any system: {own:#?}");
}

/// The conflict dump (plan Task): unordered data conflicts between engine `FixedUpdate` systems on simulation state. `schedule_order_tests`
/// only proves there are none on the message and clock resources; a conflict on `StatMap`, `Transform`, `GameVariables`, ... is a flake
/// source on the multi-threaded executor. Empty today, so it is asserted: a new conflict must be ordered or justified (the list prints with `--nocapture`).
#[test]
fn conflict_dump_unordered_fixed_update_pairs_on_sim_state() {
    let r = fixed_report(false);
    let sim = ["StatMap", "Transform", "GameVariables", "SpawnRegistry", "PlayerTarget", "Inventory", "NpcAgent", "CurrentTarget", "DelayedEventQueue"];
    let hits: Vec<_> = r
        .conflicts
        .iter()
        .filter(|(a, b, ids)| a.contains("ironhold_core::") && b.contains("ironhold_core::") && ids.iter().any(|i| sim.iter().any(|s| i.contains(s))))
        .collect();
    println!("CONFLICT DUMP: {} unordered engine pair(s) conflict on sim state", hits.len());
    for (a, b, ids) in &hits {
        println!("  {} <-> {} on {:?}", support::UpdateReport::short(a), support::UpdateReport::short(b), ids);
    }
    assert!(hits.is_empty(), "an unordered pair of engine systems shares sim state (a flake source on the multi-threaded executor): order them or justify it here");
}

/// The end-to-end invariance: the same scripted run with and without the recorder ends in the same digest.
#[test]
fn the_recorder_does_not_change_the_final_state() {
    let end_state = |with_recorder: bool| -> Vec<String> {
        let mut app = setup_test_app();
        if with_recorder {
            install_recorder(&mut app);
        }
        app.update();
        s2_kill_one_script(&mut app);
        idle(&mut app, 6 * 64);
        digest(app.world_mut())
    };
    assert_eq!(end_state(false), end_state(true));
}

/// `entity.attacked` with two players at a bit-equal distance: the NPC must pick the lowest `SpawnId` (`nearest_player_pos`, a D4-style tie-break that
/// already exists). This is the scenario the plan's mutation check breaks.
#[test]
fn s2_an_attacked_npc_picks_the_lowest_spawn_id_of_two_equidistant_players() {
    let setup = |app: &mut App| {
        with_player(app);
        let second = app.world_mut().spawn((
            SpawnId("player_02".to_string()),
            Transform::default(),
            player_controller(),
            PlayerTarget::default(),
        )).id();
        app.world_mut().resource_mut::<ironhold_core::runtime::SpawnRegistry>().entities.insert("player_02".to_string(), second);
        place(app, "player_01", Vec3::new(-10.0, 0.0, 0.0));
        place(app, "player_02", Vec3::new(10.0, 0.0, 0.0));
        place(app, "snake_01", Vec3::new(0.0, 0.0, 0.0));
    };
    let script = |app: &mut App| {
        idle(app, 2);
        place(app, "player_01", Vec3::new(-10.0, 0.0, 0.0));
        place(app, "player_02", Vec3::new(10.0, 0.0, 0.0));
        place(app, "snake_01", Vec3::new(0.0, 0.0, 0.0));
        app.world_mut().resource_mut::<ActionQueue>().push(Action::EmitEvent("entity.attacked:snake_01".to_string()));
        idle(app, 64);
    };
    let a = run_with(setup, |_| {}, None, script);
    let moved = a.last().unwrap().digest.iter().find(|d| d.starts_with("ent[snake_01]")).cloned().unwrap_or_default();
    assert!(!moved.contains("pos=00000000,"), "the snake must have moved toward a player, or this test is vacuous: {moved}");
    check_ties(setup, script);
}

// ── R2: players tie by `player_index` (P1 before P2), then by id ───────────────────────────────────────────────────────

use ironhold_core::capabilities::player::PlayerSlot;

/// The demo scene plus two players (`player_01`, `player_02`) at the origin. `player_01` gets `PlayerSlot(index_01)` and `player_02` gets `PlayerSlot(index_02)`.
/// Index 0 is P1: with the indices crossed (`player_01` = 1, `player_02` = 0) the id order and the player-number order disagree, so a test can only pass
/// if the tie follows the number. (The harness cannot run a real `Action::JoinPlayer`; a hot-joined player's id is `{prefab}_{counter}`, which these ids imitate.)
fn with_two_indexed_players(app: &mut App, index_01: u32, index_02: u32) {
    with_player(app);
    let second = app.world_mut().spawn((
        SpawnId("player_02".to_string()),
        Transform::default(),
        player_controller(),
        PlayerTarget::default(),
    )).id();
    let first = *app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities.get("player_01").unwrap();
    app.world_mut().entity_mut(first).insert(PlayerSlot(index_01));
    app.world_mut().entity_mut(second).insert(PlayerSlot(index_02));
    app.world_mut().resource_mut::<ironhold_core::runtime::SpawnRegistry>().entities.insert("player_02".to_string(), second);
}

/// R2: two players press interact on one tick: the events follow the player NUMBER, not the id. `player_02` is P1 (index 0) and stands at `chest_01`, so
/// its event comes first although `player_01` sorts first by id. Fails on the id-ordered code (it gives `chest_swords_01` first).
#[test]
fn s2_interact_presses_are_handled_in_player_number_order() {
    let setup = |app: &mut App| with_two_indexed_players(app, 1, 0);
    let script = |app: &mut App| {
        idle(app, 2);
        place(app, "chest_01", Vec3::new(-20.0, 0.0, 0.0));
        place(app, "chest_swords_01", Vec3::new(20.0, 0.0, 0.0));
        place(app, "player_01", Vec3::new(19.0, 0.0, 0.0));
        place(app, "player_02", Vec3::new(-19.0, 0.0, 0.0));
        press(app, KeyCode::KeyF);
        idle(app, 4);
    };
    let a = run_with(setup, |_| {}, None, script);
    let interacted: Vec<&String> = a.iter().flat_map(|r| r.events.iter()).filter(|e| e.starts_with("entity.interacted:")).collect();
    assert_eq!(
        interacted,
        ["entity.interacted:chest_01", "entity.interacted:chest_swords_01"],
        "player_02 is P1 (index 0): its press comes first although player_01 sorts first by id, or this test is vacuous"
    );
    check_ties(setup, script);
}

/// R2: two equidistant players inside the snake's detection radius: it chases the one with the lower `player_index`, whatever the ids sort like. Run both
/// ways round: the snake must end up on the side of the index-0 player each time (side = the sign of its lateral offset), so neither run can pass by
/// accident.
#[test]
fn s2_npc_detection_tie_goes_to_the_lower_player_number() {
    for (index_01, index_02) in [(1, 0), (0, 1)] {
        // `player_01` stands on the left (-right), `player_02` on the right (+right); the index-0 player decides the side.
        let expect_right = index_02 == 0;
        let setup = move |app: &mut App| with_two_indexed_players(app, index_01, index_02);
        let script = move |app: &mut App| {
            idle(app, 2);
            place(app, "snake_01", Vec3::ZERO);
            let snake = app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities["snake_01"];
            let (fwd, right) = { let t = app.world().entity(snake).get::<Transform>().unwrap(); (Vec3::from(t.forward()), Vec3::from(t.right())) };
            place(app, "player_01", fwd * 5.0 - right * 3.0);
            place(app, "player_02", fwd * 5.0 + right * 3.0);
            idle(app, 64);
            let lateral = app.world().entity(snake).get::<Transform>().unwrap().translation.dot(right);
            assert!(lateral.abs() > 0.05, "the snake must have moved sideways, or this test is vacuous: {lateral}");
            assert_eq!(lateral > 0.0, expect_right, "indices ({index_01}, {index_02}): the snake must chase the index-0 player (lateral offset {lateral})");
        };
        run_with(setup, |_| {}, None, script);
        check_ties(setup, script);
    }
}

/// R2: `entity.attacked` with two equidistant players is attributed to the lower `player_index` (not the lower id), so the hit snake investigates that
/// player's position. Both ways round, like the detection test.
#[test]
fn s2_an_attacked_npc_picks_the_lower_player_number_of_two_equidistant_players() {
    for (index_01, index_02) in [(1, 0), (0, 1)] {
        // `player_01` at -x, `player_02` at +x; the index-0 player is the attributed attacker.
        let expect_positive_x = index_02 == 0;
        let setup = move |app: &mut App| with_two_indexed_players(app, index_01, index_02);
        let script = move |app: &mut App| {
            idle(app, 2);
            place(app, "player_01", Vec3::new(-10.0, 0.0, 0.0));
            place(app, "player_02", Vec3::new(10.0, 0.0, 0.0));
            place(app, "snake_01", Vec3::ZERO);
            app.world_mut().resource_mut::<ActionQueue>().push(Action::EmitEvent("entity.attacked:snake_01".to_string()));
            idle(app, 64);
            let snake = app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities["snake_01"];
            let x = app.world().entity(snake).get::<Transform>().unwrap().translation.x;
            assert!(x.abs() > 0.05, "the snake must have moved toward a player, or this test is vacuous: {x}");
            assert_eq!(x > 0.0, expect_positive_x, "indices ({index_01}, {index_02}): the snake must investigate the index-0 player (x = {x})");
        };
        run_with(setup, |_| {}, None, script);
        check_ties(setup, script);
    }
}

/// Two players at a bit-equal distance, both inside the snake's detection radius and field of view: `find_nearest_visible_player` keeps the first of
/// a distance tie goes to the `SpawnId` that sorts first (`npc.rs`, D4), so which player the snake chases must not follow the row order.
#[test]
fn s2_npc_detection_between_two_equidistant_players() {
    let setup = |app: &mut App| {
        with_player(app);
        let second = app.world_mut().spawn((
            SpawnId("player_02".to_string()),
            Transform::default(),
            player_controller(),
            PlayerTarget::default(),
        )).id();
        app.world_mut().resource_mut::<ironhold_core::runtime::SpawnRegistry>().entities.insert("player_02".to_string(), second);
    };
    let script = |app: &mut App| {
        idle(app, 2);
        // Re-place right before the run: both players mirrored about the snake's forward axis (inside its field of view), the snake at the origin.
        place(app, "snake_01", Vec3::ZERO);
        let snake = app.world().resource::<ironhold_core::runtime::SpawnRegistry>().entities["snake_01"];
        let (fwd, right) = { let t = app.world().entity(snake).get::<Transform>().unwrap(); (Vec3::from(t.forward()), Vec3::from(t.right())) };
        place(app, "player_01", fwd * 5.0 - right * 3.0);
        place(app, "player_02", fwd * 5.0 + right * 3.0);
        idle(app, 64);
    };
    let a = run_with(setup, |_| {}, None, script);
    let moved = a.last().unwrap().digest.iter().find(|d| d.starts_with("ent[snake_01]")).cloned().unwrap_or_default();
    assert!(!moved.contains("pos=00000000,"), "the snake must have reacted to a player, or this test is vacuous: {moved}");
    check_ties(setup, script);
}
