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
