//! D3 (`planning/features/done/gameplay_pipeline_system_sets.md`): the declared order of the message -> interpreter ->
//! executor pipeline. Graph-reading tests only: they build the `Update` schedule with `initialize` and never run a frame.

use bevy::prelude::*;

mod support;
use support::{inspect_update_schedule, setup_test_app, update_schedule_conflicts, update_schedule_order, UpdateReport};

fn report() -> UpdateReport {
    let mut app = setup_test_app();
    inspect_update_schedule(&mut app)
}

/// Writes the `Update` run order to the file named by `SCHEDULE_ORDER_DUMP` (used to diff the order before/after a
/// registration change), and otherwise just checks the schedule builds and is non-empty.
#[test]
fn update_schedule_builds_and_can_be_dumped() {
    let mut app = setup_test_app();
    let order = update_schedule_order(&mut app);
    assert!(order.len() > 50, "expected the full GamePlugin Update schedule, got {} systems", order.len());
    if let Ok(path) = std::env::var("SCHEDULE_ORDER_DUMP") {
        std::fs::write(&path, order.join("\n")).expect("write the schedule dump");
    }
}

/// Writes every remaining unordered conflict to the file named by `SCHEDULE_CONFLICT_DUMP` (`a|b|components`, one per
/// line), for reviewing which unordered pairs could swap on the single-threaded (web) executor between two builds.
#[test]
fn update_schedule_conflicts_can_be_dumped() {
    let mut app = setup_test_app();
    let conflicts = update_schedule_conflicts(&mut app);
    if let Ok(path) = std::env::var("SCHEDULE_CONFLICT_DUMP") {
        let text: Vec<String> = conflicts.iter().map(|(a, b, c)| format!("{a}|{b}|{}", c.join(","))).collect();
        std::fs::write(&path, text.join("\n")).expect("write the conflict dump");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Structure: the documented systems are in the documented sets, in the documented order.
// ---------------------------------------------------------------------------------------------------------------------

/// Every system of `a` runs before every system of `b` in the executable (single-threaded) order.
fn assert_set_before(r: &UpdateReport, a: &str, b: &str) {
    let a_members = r.members.get(a).unwrap_or_else(|| panic!("set {a} is empty or missing"));
    let b_members = r.members.get(b).unwrap_or_else(|| panic!("set {b} is empty or missing"));
    // A name registered twice (`stat_effective_value_system`, once in Stats and once in Execute) cannot be located by
    // name alone: leave it out of the position comparison (its two memberships are asserted separately).
    let a_last = a_members.iter().filter(|n| r.count(n) == 1).map(|n| r.last_pos(n)).max().unwrap();
    let b_first = b_members.iter().filter(|n| r.count(n) == 1).map(|n| r.first_pos(n)).min().unwrap();
    assert!(a_last < b_first, "{a} must run entirely before {b} (last of {a} at {a_last}, first of {b} at {b_first})");
}

fn assert_chain(r: &UpdateReport, names: &[&str]) {
    for w in names.windows(2) {
        assert!(r.last_pos(w[0]) < r.first_pos(w[1]), "`{}` must run before `{}`", w[0], w[1]);
    }
}

#[test]
fn the_documented_systems_are_in_the_documented_sets() {
    let r = report();
    let expect: &[(&str, &[&str])] = &[
        ("EmitSet::Scene", &["check_project_loaded", "spawn_scene_v2"]),
        ("GameStreamSet::Backend", &["load_backend_config_system", "backend_glue_system"]),
        // Phase 4c: the render-rate tail of `Execute` and the projections of `PostExecute`; the interpreters, the executor and the sim half of
        // `PostExecute` are checked in `FixedUpdate` below.
        (
            "GameplaySet::Execute",
            &["drain_dynamic_stat_ui_system", "drain_particle_effects_system", "simulate_pool_system", "rebuild_pool_meshes_system", "spawn_decal_system"],
        ),
        (
            "GameplaySet::PostExecute",
            &[
                "inventory_ui_system", "container_ui_system", "slot_menu_sync_system", "action_bar_item_slot_system", "bar_assign_sync_system",
                "audio_volume_var_system", "preload_audio_system", "preload_decals_system", "clear_pool_on_scene_unload_system",
            ],
        ),
    ];
    for (set, systems) in expect {
        for sys in *systems {
            assert!(r.in_set(set, sys), "`{sys}` must be a member of {set}");
        }
    }
    // GameplaySet::Emit contains every Emit sub-set's systems (nested membership).
    for sub in ["EmitSet::Scene", "GameStreamSet::Backend"] {
        for sys in r.members.get(sub).unwrap() {
            assert!(r.in_set("GameplaySet::Emit", sys), "`{sys}` ({sub}) must also be inside GameplaySet::Emit");
        }
    }
    // The interpreters left `Update` for good: nothing of the sim half of the pipeline is registered there any more.
    for moved in [
        "fsm_interpreter_system", "entity_fsm_interpreter_system", "flush_pending_intent_system", "default_panel_actions_system", "action_executor_system",
        "apply_sim_clock_system", "stat_effective_value_system", "stat_threshold_system", "drain_spawn_queue_system", "npc_hit_relay_system",
        "apply_bar_assignments_system", "clear_tick_payloads_system",
    ] {
        assert_eq!(r.count(moved), 0, "`{moved}` must not also run in Update");
    }
    // Fixed-tick plan, Phases 4b and 4c: the whole pipeline runs in the fixed tick.
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    let expect_fixed: &[(&str, &[&str])] = &[
        ("GameplaySet::Interpret", &["fsm_interpreter_system", "entity_fsm_interpreter_system"]),
        (
            "GameplaySet::Execute",
            &[
                "flush_pending_intent_system", "default_panel_actions_system", "action_executor_system", "apply_sim_clock_system", "stat_effective_value_system",
                "stat_threshold_system", "drain_spawn_queue_system", "clear_tick_payloads_system",
            ],
        ),
        ("GameplaySet::PostExecute", &["npc_hit_relay_system", "apply_bar_assignments_system"]),
        ("EmitSet::DirectActions", &["resolve_pending_behaviors_system", "despawn_timer_system"]),
        ("EmitSet::Dialogue", &["dialogue_tick_system"]),
        ("GameStreamSet::World", &["collectible_system", "trigger_zone_system", "npc_behavior_system"]),
        ("GameStreamSet::Targeting", &["target_click_apply_system", "tab_targeting_system", "target_auto_clear_system", "aim_target_apply_system"]),
        ("GameStreamSet::ActionBar", &["cooldown_tick_system", "action_bar_input_system"]),
        ("GameStreamSet::Interact", &["interactable_system"]),
        ("GameStreamSet::DelayedEvents", &["tick_delayed_events_system"]),
    ];
    for (set, systems) in expect_fixed {
        for sys in *systems {
            assert!(fixed.in_set(set, sys), "`{sys}` must be a member of {set} in FixedUpdate");
        }
    }
    for sub in ["EmitSet::DirectActions", "EmitSet::Dialogue", "GameStreamSet::Interact", "GameStreamSet::Targeting", "GameStreamSet::ActionBar"] {
        for sys in fixed.members.get(sub).unwrap() {
            assert!(fixed.in_set("GameplaySet::Emit", sys), "`{sys}` ({sub}) must also be inside GameplaySet::Emit in FixedUpdate");
        }
    }
}

#[test]
fn the_pipeline_phases_and_streams_run_in_the_documented_order() {
    let r = report();
    // `Update` (the render-rate side): `Emit` (scene stream, backend replies), the render-rate tail, the projections. `Interpret` is not there.
    assert_set_before(&r, "GameplaySet::Emit", "GameplaySet::Execute");
    assert_set_before(&r, "GameplaySet::Execute", "GameplaySet::PostExecute");
    assert!(r.members.get("GameplaySet::Interpret").is_none_or(|m| m.is_empty()), "no interpreter runs in Update any more");
    // Inside `Update`'s Emit: the scene stream first, then the backend's online replies. Everything else of `Emit` left for the fixed tick
    // (fixed-tick plan, Phases 1, 4a and 4b): `the_fixed_tick_emit_stream_...` below pins its order there.
    assert_set_before(&r, "EmitSet::Scene", "EmitSet::Game");
    assert_chain(&r, &["check_project_loaded", "spawn_scene_v2"]);
    // The tail keeps the order it had inside `Execute`.
    assert_chain(&r, &["drain_dynamic_stat_ui_system", "drain_particle_effects_system", "simulate_pool_system", "rebuild_pool_meshes_system", "spawn_decal_system"]);
    // `FixedUpdate` (the simulation): Emit -> Interpret -> Execute -> PostExecute, with the interpreters and the executor chained inside.
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    assert_set_before(&fixed, "GameplaySet::Emit", "GameplaySet::Interpret");
    assert_set_before(&fixed, "GameplaySet::Interpret", "GameplaySet::Execute");
    assert_set_before(&fixed, "GameplaySet::Execute", "GameplaySet::PostExecute");
    assert_chain(&fixed, &["fsm_interpreter_system", "entity_fsm_interpreter_system"]);
    assert_chain(
        &fixed,
        &[
            "flush_pending_intent_system", "default_panel_actions_system", "action_executor_system", "apply_sim_clock_system", "stat_threshold_system",
            "drain_spawn_queue_system", "clear_tick_payloads_system",
        ],
    );
    // The payload clear is last of `Execute`: nothing may read a payload after it, and it must follow every consumer (the executor takes the join pad,
    // `default_panel_actions_system` the menu quantities).
    assert!(fixed.last_pos("default_panel_actions_system") < fixed.first_pos("clear_tick_payloads_system"));
    // Motion and Rapier come after the whole pipeline (`motion` is `.after(PostExecute)`).
    assert!(fixed.last_pos("npc_hit_relay_system") < fixed.first_pos("motion_system"));
    // The projections that left the game stream no longer carry `GameplaySet` membership (Phase 4b).
    assert!(!r.in_set("GameplaySet::Emit", "action_bar_visual_system"));
    assert!(!r.in_set("GameplaySet::Emit", "dialogue_panel_system"));
    // Item system S6: the bar-slot click owner runs before the action bar's input, or a click consumed by assign mode could also use the slot:
    // it runs in the capture layer, before all of `Update` (pinned by `the_capture_layer_runs_before_the_fixed_loop_in_the_documented_order`).
    // and the assign mode's derived cancels settle before the refresh that draws the slots
    assert!(r.last_pos("bar_assign_sync_system") < r.first_pos("action_bar_item_slot_system"));
    assert!(r.last_pos("slot_menu_sync_system") < r.first_pos("bar_assign_sync_system"));
    // apply_sim_clock_system runs after the executor, a writer of SimClock, in the tick. The other writer, `spawn_scene_v2`, runs in `Update`
    // after the tick: its release is applied by the next frame's tick or control tick (`pause_then_replace_load_...` in `fixed_tick_control_tests`).
    assert!(fixed.last_pos("action_executor_system") < fixed.first_pos("apply_sim_clock_system"));
    // Item system S6 (the sim half): the assignment reconcile runs in the tick, the slot refresh that draws it in `Update`.
    assert!(fixed.system("apply_bar_assignments_system").short == "apply_bar_assignments_system");
    assert_eq!(r.count("apply_bar_assignments_system"), 0);
}

#[test]
fn stat_effective_value_system_has_its_two_instances_in_the_fixed_tick_and_is_never_ordered_by_name() {
    // Phase 4c: both instances (the stat timer chain of `Stats`, and the recompute after the executor in `Execute`) are in `FixedUpdate`, none in
    // `Update`. Nothing may order against the function by name (`SystemTypeSetAmbiguity` is the build error for a function with two instances in one
    // schedule): order against `GameplaySet::Execute`, `GameStreamSet::Stats` or the chain's neighbours instead.
    let r = report();
    assert_eq!(r.count("stat_effective_value_system"), 0, "no instance left in Update");
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    assert_eq!(fixed.count("stat_effective_value_system"), 2, "the `Stats` chain and `Execute`");
    assert!(fixed.in_set("GameplaySet::Execute", "stat_effective_value_system"));
    assert!(fixed.in_set("GameStreamSet::Stats", "stat_effective_value_system"));
}

/// Fixed-tick plan, Phase 1: the delayed events, the stat pipeline and the cooldowns run in the `FixedUpdate` chain, after the
/// world events (D3's stream order: world, delayed, stats) and before `motion`, and are no longer in `Update`.
#[test]
fn the_fixed_tick_timers_run_after_the_world_events_and_before_motion() {
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    assert_chain(&fixed, &["collectible_system", "trigger_zone_system", "npc_behavior_system"]);
    assert_chain(
        &fixed,
        &[
            "npc_behavior_system", "tick_delayed_events_system", "stat_modifier_system", "stat_regen_system",
            "stat_effective_value_system", "motion_system",
        ],
    );
    let update = report();
    for moved in [
        "tick_delayed_events_system", "stat_modifier_system", "stat_regen_system", "cooldown_tick_system",
        "despawn_timer_system", "dialogue_tick_system", "resolve_pending_behaviors_system",
    ] {
        assert!(!update.systems.iter().any(|s| s.short == moved), "`{moved}` must not also run in Update");
        assert!(fixed.systems.iter().any(|s| s.short == moved), "`{moved}` runs in FixedUpdate");
    }
    // The dialogue panel is the projection of the sim half: it stays in `Update`.
    assert!(update.systems.iter().any(|s| s.short == "dialogue_panel_system"));
    assert!(!fixed.systems.iter().any(|s| s.short == "dialogue_panel_system"));
}

/// Fixed-tick plan, Phase 4b: the whole `Emit` stream in the fixed tick keeps D3's internal order: the world events first, then targeting
/// (click, Tab, auto-clear, crosshair), the action bar (cooldowns, then input), interact, the delayed events, the stats; then behaviour
/// activation and despawn timers, then the dialogue sim half; all before the interpreters' phase (`Interpret`, in the tick since Phase 4c).
#[test]
fn the_fixed_tick_emit_stream_runs_in_the_documented_order() {
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    assert_chain(&fixed, &["collectible_system", "trigger_zone_system", "npc_behavior_system"]);
    assert_set_before(&fixed, "GameStreamSet::World", "GameStreamSet::Targeting");
    assert_set_before(&fixed, "GameStreamSet::Targeting", "GameStreamSet::ActionBar");
    assert_set_before(&fixed, "GameStreamSet::ActionBar", "GameStreamSet::Interact");
    assert_set_before(&fixed, "GameStreamSet::Interact", "GameStreamSet::DelayedEvents");
    assert_set_before(&fixed, "GameStreamSet::DelayedEvents", "GameStreamSet::Stats");
    assert_set_before(&fixed, "GameStreamSet::Stats", "EmitSet::DirectActions");
    assert_set_before(&fixed, "EmitSet::DirectActions", "EmitSet::Dialogue");
    // Inside the groups: click -> tab -> auto-clear -> crosshair (the crosshair still wins over Tab; the auto-clear runs between them, ungated).
    assert_chain(&fixed, &["target_click_apply_system", "tab_targeting_system", "target_auto_clear_system", "aim_target_apply_system"]);
    assert_chain(&fixed, &["cooldown_tick_system", "action_bar_input_system"]);
    // Activation, then despawn (docs/30, "What order your actions run in").
    assert_chain(&fixed, &["resolve_pending_behaviors_system", "despawn_timer_system"]);
    // `World` is first in `Emit`: pickups and trigger zones are read before the action bar and interact, as they always were.
    assert!(fixed.last_pos("npc_behavior_system") < fixed.first_pos("target_click_apply_system"));
    assert!(fixed.last_pos("npc_behavior_system") < fixed.first_pos("interactable_system"));
}

/// Fixed-tick plan, Phase 4b (Approach 6): the whitelist. A tick that runs while the clock is held moves only the always-run row, so a set
/// condition (the `SimActive` latch) may sit only on a group with no always-run member, never on `Targeting`, `DirectActions` or `Dialogue`
/// (their always-run members would be skipped too).
#[test]
fn the_sim_active_set_condition_sits_on_exactly_the_groups_with_no_always_run_member() {
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    let mut with_condition = fixed.set_conditions.clone();
    with_condition.sort();
    assert_eq!(
        with_condition,
        vec![
            "GameStreamSet::ActionBar".to_string(),
            "GameStreamSet::DelayedEvents".to_string(),
            "GameStreamSet::Interact".to_string(),
            "GameStreamSet::Stats".to_string(),
            "GameStreamSet::World".to_string(),
        ],
        "the groups that carry the latch as a set condition"
    );
    for mixed in ["GameStreamSet::Targeting", "EmitSet::DirectActions", "EmitSet::Dialogue"] {
        assert!(!fixed.set_conditions.iter().any(|s| s == mixed), "{mixed} has an always-run member: it gets per-system conditions only");
    }
    // The per-system conditions of the mixed groups: the gated members read the latch (through their run condition), the always-run members do not.
    for gated in ["target_click_apply_system", "tab_targeting_system", "aim_target_apply_system", "despawn_timer_system"] {
        assert!(fixed.system(gated).cond_reads.contains("SimActive"), "`{gated}` must carry `run_if(sim_active)` (it sits in a mixed group)");
    }
    for always in ["target_auto_clear_system", "resolve_pending_behaviors_system", "dialogue_tick_system"] {
        assert!(!fixed.system(always).cond_reads.contains("SimActive"), "`{always}` is always-run: no `run_if(sim_active)`");
    }
}

/// Fixed-tick plan, Phase 4a follow-up (the access-based gated-reader test): a system under the `SimActive` latch must not own a `MessageReader`,
/// or it would lose (or replay) the messages of the ticks it skipped. Persistent queues drained ungated (`CollisionEventQueue`, `NpcHitQueue`) and
/// an in-body gate in an always-run system (the dialogue sim half) are the two allowed patterns. The one named exception is
/// `player_movement_system`: its single `InputActionMessage` writer is in the same gated chain.
#[test]
fn no_system_under_the_latch_owns_a_message_reader() {
    use std::collections::BTreeSet;
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    let gated_groups = ["GameStreamSet::World", "GameStreamSet::ActionBar", "GameStreamSet::Interact", "GameStreamSet::DelayedEvents", "GameStreamSet::Stats"];
    let mut gated: BTreeSet<String> = gated_groups.iter().flat_map(|g| fixed.members.get(*g).cloned().unwrap_or_default()).collect();
    for name in [
        "gamepad_bind_system", "update_player_speed_system", "input_translator_system", "player_movement_system", "player_view_box_clamp_system",
        "target_click_apply_system", "tab_targeting_system", "aim_target_apply_system", "despawn_timer_system", "motion_system",
    ] {
        gated.insert(name.to_string());
    }
    let streams = ["UiEvent", "GameEvent", "SceneEvent", "InputActionMessage"];
    let named_exceptions = ["player_movement_system"];
    let offenders: Vec<String> = fixed
        .systems
        .iter()
        .filter(|s| gated.contains(&s.short))
        .filter(|s| streams.iter().any(|st| s.reads.contains(st) && !s.writes.contains(st)))
        .filter(|s| !named_exceptions.contains(&s.short.as_str()))
        .map(|s| format!("{} (reads {:?}, writes {:?})", s.short, s.reads, s.writes))
        .collect();
    assert!(offenders.is_empty(), "gated systems that read a message stream (use a persistent queue or an in-body gate):\n  {}", offenders.join("\n  "));
    // Self-check: the scan sees the exception, so it is not vacuous.
    assert!(
        fixed.system("player_movement_system").reads.contains("InputActionMessage"),
        "the scan must see `player_movement_system` read its message stream"
    );
}

#[test]
fn the_schedule_has_no_redundant_membership_warnings() {
    // A system registered both in a specific set and directly in a parent set shows up as a hierarchy redundancy.
    let r = report();
    assert!(r.warnings.is_empty(), "schedule build warnings: {:#?}", r.warnings);
}

// ---------------------------------------------------------------------------------------------------------------------
// Access-based checks (they see writers hidden inside `SystemParam` bundles, which a signature grep cannot).
// ---------------------------------------------------------------------------------------------------------------------

const PIPELINE_WRITES: &[&str] = &["UiEvent", "GameEvent", "SceneEvent", "ActionQueue", "SimClock"];
const PIPELINE_READS: &[&str] = &["UiEvent", "GameEvent", "SceneEvent"];

fn in_any_gameplay_set(r: &UpdateReport, short: &str) -> bool {
    ["GameplaySet::Emit", "GameplaySet::Interpret", "GameplaySet::Execute", "GameplaySet::PostExecute"]
        .iter()
        .any(|set| r.in_set(set, short))
}

#[test]
fn every_pipeline_message_or_queue_system_is_in_a_gameplay_set() {
    // Every `Update` system that writes UiEvent/GameEvent/SceneEvent, pushes ActionQueue or writes SimClock, or reads the
    // three message streams, must be a member of a `GameplaySet`: an unlisted system is unordered against the rest of the
    // pipeline, which is exactly what D3 exists to prevent.
    let r = report();
    let mut missing: Vec<String> = r
        .systems
        .iter()
        .filter(|s| {
            s.writes.iter().any(|w| PIPELINE_WRITES.contains(w)) || s.reads.iter().any(|w| PIPELINE_READS.contains(w))
        })
        .filter(|s| !in_any_gameplay_set(&r, &s.short))
        .map(|s| format!("{} (reads {:?}, writes {:?})", s.short, s.reads, s.writes))
        .collect();
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "Update systems that touch the pipeline messages/queue/SimClock but are in no GameplaySet (add them to the right \
         set in lib.rs, see runtime/schedule.rs):\n  {}",
        missing.join("\n  ")
    );
}

/// The only accepted unordered conflicts on pipeline resources: first-person and flycam look, and the orbit camera's steer gate, read `SimClock` and run in
/// the camera chain, which is not yet ordered against the clock's writers (D-g; the deferred `CameraChainSet` follow-up
/// orders it after `GameplaySet::Execute` and removes both entries).
const ACCEPTED_CAMERA_CONFLICTS: &[(&str, &str)] = &[
    ("spawn_scene_v2", "first_person_camera_system"),
    ("spawn_scene_v2", "fly_camera_system"),
    ("action_executor_system", "first_person_camera_system"),
    ("action_executor_system", "fly_camera_system"),
    // The orbit camera's right-drag steer (the one presentation-side character write) is gated on the held clock like first-person look.
    ("spawn_scene_v2", "camera_orbit_system"),
    ("action_executor_system", "camera_orbit_system"),
];

/// Resources and components whose same-frame order is part of the declared pipeline (the message buffers, the action
/// queue, the pause clock, plus the bindings `spawn_scene_v2` rewrites (the capture layer reads them the frame after) and the
/// targeting state the targeting chain writes before the action bar reads it). Removing the edge that orders them makes
/// the pair conflict here, which a position check in the built order cannot see.
const ORDERED_STATE: &[&str] = &[
    "UiEvent", "GameEvent", "SceneEvent", "ActionQueue", "SimClock", "LoadedKeyBindings", "LoadedGamepadBindings", "CurrentTarget",
];

fn touches_pipeline_resource(components: &[String]) -> bool {
    components.iter().any(|c| ORDERED_STATE.iter().any(|p| c.contains(p)))
}

#[test]
fn no_unordered_conflict_on_the_pipeline_resources() {
    // `conflicting_systems()` is computed on every build regardless of `ScheduleBuildSettings`. Hard-fail on a conflict
    // on the three message buffers, `ActionQueue` or `SimClock`; the assertion is "found conflicts are a SUBSET of the
    // allowlist", because shared sync nodes can order a pair incidentally.
    let r = report();
    let unexpected: Vec<String> = r
        .conflicts
        .iter()
        .filter(|(_, _, c)| touches_pipeline_resource(c))
        .filter(|(a, b, _)| {
            let (a, b) = (UpdateReport::short(a), UpdateReport::short(b));
            !ACCEPTED_CAMERA_CONFLICTS.iter().any(|(x, y)| (a == *x && b == *y) || (a == *y && b == *x))
        })
        .map(|(a, b, c)| format!("{} <-> {} on {:?}", UpdateReport::short(a), UpdateReport::short(b), c))
        .collect();
    assert!(
        unexpected.is_empty(),
        "unordered systems conflict on a pipeline resource (put them in a GameplaySet, see runtime/schedule.rs):\n  {}",
        unexpected.join("\n  ")
    );
}

#[test]
fn no_exclusive_system_conflict_involves_a_gameplay_system() {
    // A conflict caused by an exclusive system (or `AccessConflicts::All`) comes back with an EMPTY component list, so
    // the filter above silently drops it: treat any such conflict that involves a gameplay-set member as a failure.
    let r = report();
    let bad: Vec<String> = r
        .conflicts
        .iter()
        .filter(|(_, _, c)| c.is_empty())
        .filter(|(a, b, _)| in_any_gameplay_set(&r, UpdateReport::short(a)) || in_any_gameplay_set(&r, UpdateReport::short(b)))
        .map(|(a, b, _)| format!("{} <-> {}", UpdateReport::short(a), UpdateReport::short(b)))
        .collect();
    assert!(bad.is_empty(), "exclusive-system conflicts with gameplay systems: {bad:?}");
}

#[test]
fn the_fixed_update_gameplay_writers_are_ordered_against_each_other() {
    // The `FixedUpdate` GameEvent writers (collectible, trigger_zone, npc_behavior, player) are one `.chain()`; the sets
    // are re-homed into FixedUpdate by the fixed-tick item. Guard the same property there.
    let mut app = setup_test_app();
    let r = support::inspect_schedule(&mut app, FixedUpdate);
    let bad: Vec<String> = r
        .conflicts
        .iter()
        .filter(|(_, _, c)| touches_pipeline_resource(c))
        .map(|(a, b, c)| format!("{} <-> {} on {:?}", UpdateReport::short(a), UpdateReport::short(b), c))
        .collect();
    assert!(bad.is_empty(), "unordered FixedUpdate conflicts on pipeline resources:\n  {}", bad.join("\n  "));
}

#[test]
fn every_simclock_reader_is_ordered_against_the_clocks_writers() {
    // `conflicting_systems()` ignores run-condition access, so check it separately: a system whose body OR condition
    // reads `SimClock` must run after EmitSet::Scene (which may release the clock on a Replace load) and either before
    // the executor (which may take it) or after `apply_sim_clock_system`, i.e. be a member of an Emit sub-set after Scene
    // or of PostExecute. Carve-outs: the writers themselves, and the two camera systems on the accepted-conflict list.
    let r = report();
    let writers_and_apply = ["spawn_scene_v2", "action_executor_system", "apply_sim_clock_system"];
    let camera_allowlist = ["first_person_camera_system", "fly_camera_system", "camera_orbit_system"];
    let bad: Vec<String> = r
        .systems
        .iter()
        .filter(|s| s.reads.contains("SimClock") || s.cond_reads.contains("SimClock"))
        .filter(|s| !writers_and_apply.contains(&s.short.as_str()) && !camera_allowlist.contains(&s.short.as_str()))
        .filter(|s| {
            let after_scene = ["EmitSet::Game", "EmitSet::DirectActions", "EmitSet::Dialogue"]
                .iter()
                .any(|set| r.in_set(set, &s.short));
            !(after_scene || r.in_set("GameplaySet::PostExecute", &s.short))
        })
        .map(|s| s.short.clone())
        .collect();
    assert!(bad.is_empty(), "SimClock readers not ordered after EmitSet::Scene / around the clock writers: {bad:?}");
}

#[test]
fn every_edge_triggered_input_system_reads_the_pause_clock() {
    // Real pause gates edge-triggered input per system (some in the function body on purpose, so a set-level `run_if`
    // cannot replace them). A new input system that emits pipeline messages without reading `SimClock` would keep
    // acting while the game is paused: see the pause rule in `crates/ironhold_core/src/CLAUDE.md`.
    let r = report();
    // What is left of the `Update` input systems (the camera look systems); the rest moved to the fixed tick and the capture layer in Phase 4b.
    let gated = ["first_person_camera_system", "fly_camera_system"];
    for name in gated {
        let s = r.system(name);
        assert!(s.reads.contains("SimClock") || s.cond_reads.contains("SimClock"), "`{name}` must read SimClock (pause gate)");
    }
    // The fixed tick's edge systems are gated by the `SimActive` latch: a set condition (`ActionBar`, `Interact`: pinned by
    // `the_sim_active_set_condition_sits_on_exactly_...`) or a per-system condition; the dialogue sim half gates itself in its body.
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    for name in ["interactable_system", "action_bar_input_system"] {
        let group = if name == "interactable_system" { "GameStreamSet::Interact" } else { "GameStreamSet::ActionBar" };
        assert!(fixed.in_set(group, name) && fixed.set_conditions.iter().any(|s| s == group), "`{name}` must sit in {group}, which carries the latch");
    }
    for name in ["target_click_apply_system", "tab_targeting_system", "aim_target_apply_system"] {
        assert!(fixed.system(name).cond_reads.contains("SimActive"), "`{name}` must carry the latch as a run condition (pause gate)");
    }
    assert!(fixed.system("dialogue_tick_system").reads.contains("UiEvent"), "the dialogue sim half reads UiEvent and gates itself in its body");
    // The capture-side half of the same input (click, crosshair, slot click, cursor) reads the clock itself.
    let mut app = setup_test_app();
    let capture = support::inspect_schedule(&mut app, bevy::app::RunFixedMainLoop);
    for name in ["click_select_capture_system", "aim_target_capture_system", "action_bar_click_capture_system", "cursor_capture_system"] {
        assert!(capture.system(name).reads.contains("SimClock"), "`{name}` must read SimClock (pause gate)");
    }
    // Inventory: anything reading a keyboard/mouse resource AND writing pipeline messages must be gated, unless it is a
    // UI writer that must keep working while paused (the pause/resume key itself comes through `global_input_system`): those live in the
    // capture layer now, see `the_capture_layer_runs_before_the_fixed_loop_in_the_documented_order`.
    let ungated: Vec<String> = r
        .systems
        .iter()
        .filter(|s| ["KeyCode", "MouseButton", "MouseMotion"].iter().any(|i| s.reads.contains(i)))
        .filter(|s| s.writes.iter().any(|w| ["UiEvent", "GameEvent", "SceneEvent", "ActionQueue"].contains(w)))
        .filter(|s| !(s.reads.contains("SimClock") || s.cond_reads.contains("SimClock")))
        .map(|s| s.short.clone())
        .collect();
    assert!(ungated.is_empty(), "input systems that emit pipeline messages but do not read SimClock: {ungated:?}");
}

// ---------------------------------------------------------------------------------------------------------------------
// Behaviour: the documented order, observed at the point where the interpreters read it.
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Resource, Default)]
struct SeenGameEvents(Vec<String>);

/// Reads `GameEvent`s at the interpreters' own position (after the entity interpreter), i.e. in the order they read them.
fn record_game_events(mut reader: MessageReader<ironhold_core::runtime::GameEvent>, mut seen: ResMut<SeenGameEvents>) {
    for ironhold_core::runtime::GameEvent::Trigger(name) in reader.read() {
        seen.0.push(name.clone());
    }
}

#[test]
fn pause_events_arrive_after_the_actions_that_ran_before_them_in_the_same_frame() {
    // `action_executor_system` runs, then `apply_sim_clock_system`: an event the executor emitted and the `game.paused` it
    // triggered are both interpreted at the head of the NEXT frame, in that order, before anything the same frame's
    // stat thresholds would add.
    use ironhold_core::runtime::{ActionQueue, GameplaySet};
    use ironhold_core::schema::Action;
    let mut app = setup_test_app();
    app.init_resource::<SeenGameEvents>();
    // The interpreters run in `FixedUpdate` since Phase 4c, and so does the observation point.
    app.add_systems(
        FixedUpdate,
        record_game_events
            .in_set(GameplaySet::Interpret)
            .after(ironhold_core::runtime::entity_fsm_interpreter_system),
    );
    app.update();

    {
        let mut queue = app.world_mut().resource_mut::<ActionQueue>();
        queue.push(Action::EmitEvent("test.before_pause".to_string()));
        queue.push(Action::PauseGame);
    }
    app.update(); // frame N: executor emits test.before_pause, apply_sim_clock_system emits game.paused
    app.update(); // frame N+1: the clock is held, so the control tick runs and the interpreters read both

    let seen = &app.world().resource::<SeenGameEvents>().0;
    let before = seen.iter().position(|n| n == "test.before_pause").expect("test.before_pause was read");
    let paused = seen.iter().position(|n| n == "game.paused").expect("game.paused was read");
    assert!(before < paused, "executor events come before game.paused (got {seen:?})");
}

#[test]
fn the_gameplay_sets_carry_no_run_conditions() {
    // Bevy evaluates a set condition once, at the first member's turn, and skips every member: conditions stay on the
    // systems (`sim_running`, `any_action_slots`, `resource_changed::<SimClock>`), never on a set.
    let r = report();
    assert!(r.set_conditions.is_empty(), "gameplay sets with a run condition: {:?}", r.set_conditions);
}

#[test]
fn every_game_stream_set_is_inside_emit() {
    let r = report();
    for sub in [
        "GameStreamSet::Targeting", "GameStreamSet::ActionBar", "GameStreamSet::Interact", "GameStreamSet::Backend", "EmitSet::Game",
    ] {
        for sys in r.members.get(sub).unwrap_or_else(|| panic!("{sub} is empty")) {
            assert!(r.in_set("GameplaySet::Emit", sys), "`{sys}` ({sub}) must also be inside GameplaySet::Emit");
            assert!(r.in_set("EmitSet::Game", sys), "`{sys}` ({sub}) must also be inside EmitSet::Game");
        }
    }
}

#[test]
fn update_system_short_names_are_unique_except_the_documented_double() {
    // The tests match systems by the last path segment; two different functions with the same short name in different
    // modules would be conflated.
    let r = report();
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    for s in &r.systems {
        *seen.entry(s.short.as_str()).or_default() += 1;
    }
    let dupes: Vec<_> = seen.into_iter().filter(|(_, c)| *c > 1).collect();
    assert!(dupes.is_empty(), "duplicate Update system short names (key the tests by full name): {dupes:?}");
}

// ---------------------------------------------------------------------------------------------------------------------
// Dead ordering edges (fixed tick plan, Phase 3): an `.after(x)` / `.before(x)` whose target has no system in the schedule is dropped
// silently by Bevy. Moving a system to another schedule must not leave such an edge behind.
// ---------------------------------------------------------------------------------------------------------------------

/// The self-test: the scan must see a system-type set that `.after(unregistered_fn)` created and nothing registers.
#[test]
fn the_dead_edge_scan_flags_an_ordering_target_with_no_system() {
    fn registered() {}
    fn unregistered() {}
    let mut app = App::new();
    app.add_systems(Update, registered.after(unregistered));
    app.finish();
    app.cleanup();
    let dead = support::dead_ordering_targets(&mut app, Update);
    assert_eq!(dead.len(), 1, "exactly the unregistered target must be flagged, got {dead:?}");
    assert!(dead[0].contains("unregistered"), "{dead:?}");
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
enum ScanSet {
    Empty,
    Outer,
    Inner,
}

/// The other two shapes: a *named* set with an edge and no member is flagged; a set whose only member sits in a nested set is not.
#[test]
fn the_dead_edge_scan_flags_an_empty_named_set_and_follows_nested_sets() {
    fn a() {}
    fn b() {}
    let mut app = App::new();
    app.configure_sets(Update, (ScanSet::Inner.in_set(ScanSet::Outer), ScanSet::Empty));
    app.add_systems(Update, (a.in_set(ScanSet::Inner), b.after(ScanSet::Outer).after(ScanSet::Empty)));
    app.finish();
    app.cleanup();
    let dead = support::dead_ordering_targets(&mut app, Update);
    assert_eq!(dead.len(), 1, "only the empty named set must be flagged, got {dead:?}");
    assert!(dead[0].contains("Empty"), "{dead:?}");
}

/// Ordering targets that are known to have no system in a schedule of the test app: `(schedule, set debug name, reason)`. Everything else is a
/// bug: either delete the edge or move/add the target.
const DEAD_EDGE_ALLOWLIST: &[(&str, &str, &str)] = &[
    ("Update", "DelayedEvents", "`GameStreamSet::DelayedEvents` is empty in `Update` since Phase 1 (its systems run in `FixedUpdate`); the set stays configured as an order point"),
    ("Update", "Stats", "`GameStreamSet::Stats` is empty in `Update` since Phase 1 (its systems run in `FixedUpdate`); the set stays configured as an order point"),
    ("Update", "World", "`GameStreamSet::World` is empty in `Update` since Phase 4a (the world events run in `FixedUpdate`); the set stays configured as an order point"),
    ("Update", "Targeting", "`GameStreamSet::Targeting` is empty in `Update` since Phase 4b (it runs in `FixedUpdate`); the set stays configured as an order point"),
    ("Update", "ActionBar", "`GameStreamSet::ActionBar` is empty in `Update` since Phase 4b (it runs in `FixedUpdate`); the set stays configured as an order point"),
    ("Update", "Interact", "`GameStreamSet::Interact` is empty in `Update` since Phase 4b (it runs in `FixedUpdate`); the set stays configured as an order point"),
    ("Update", "DirectActions", "`EmitSet::DirectActions` is empty in `Update` since Phase 4b (behaviour activation and despawn timers run in `FixedUpdate`); the set stays configured as an order point"),
    ("Update", "Dialogue", "`EmitSet::Dialogue` is empty in `Update` since Phase 4b (the dialogue sim half runs in `FixedUpdate`, its panel projection in `Update` has no set); the set stays configured as an order point"),
    ("FixedUpdate", "Backend", "configured in `FixedUpdate` by Phase 4a; `backend_glue` is Phase 4d (deferred)"),
    ("FixedUpdate", "Propagate", "`TransformSystems::Propagate` is ordered against in `FixedUpdate` by a third-party physics edge (not Ironhold's); the transform plugin runs the propagation in `PostUpdate`"),
    ("RunFixedMainLoop", "AfterFixedMainLoop", "Bevy configures `RunFixedMainLoopSystems::AfterFixedMainLoop` as a chain endpoint; nothing in Ironhold uses it"),
];

#[test]
fn every_ordering_target_resolves_in_its_schedule() {
    use bevy::app::{FixedFirst, FixedLast, RunFixedMainLoop};
    let mut app = support::setup_test_app();
    app.finish();
    app.cleanup();
    let mut dead: Vec<(&str, String)> = Vec::new();
    for (name, found) in [
        ("Update", support::dead_ordering_targets(&mut app, Update)),
        ("FixedUpdate", support::dead_ordering_targets(&mut app, FixedUpdate)),
        ("RunFixedMainLoop", support::dead_ordering_targets(&mut app, RunFixedMainLoop)),
        ("FixedFirst", support::dead_ordering_targets(&mut app, FixedFirst)),
        ("FixedLast", support::dead_ordering_targets(&mut app, FixedLast)),
    ] {
        dead.extend(found.into_iter().map(|d| (name, d)));
    }
    if let Ok(path) = std::env::var("DEAD_EDGE_DUMP") {
        std::fs::write(&path, dead.iter().map(|(s, d)| format!("{s}|{d}")).collect::<Vec<_>>().join("\n")).expect("write the dead edge dump");
    }
    let unexpected: Vec<String> = dead
        .iter()
        .filter(|(s, d)| !DEAD_EDGE_ALLOWLIST.iter().any(|(sched, name, _)| sched == s && name == d))
        .map(|(s, d)| format!("{s}: {d}"))
        .collect();
    assert!(unexpected.is_empty(), "ordering targets with no system in their schedule (the edge is silently ignored):\n{}", unexpected.join("\n"));
}

// ---------------------------------------------------------------------------------------------------------------------
// The capture layer (fixed tick plan, Phase 3): what reads input once per frame, before the fixed tick.
// ---------------------------------------------------------------------------------------------------------------------

const CAPTURE_UI: &[&str] = &[
    "global_input_system",
    "unclaimed_gamepad_trigger_system",
    "button_system",
    "icon_button_click_system",
    "inventory_slot_click_system",
    "bar_assign_click_system",
];

/// Phase 4b additions to `CaptureSet::Ui`, in their documented order after the six above: the slot click, then the click and the crosshair
/// (they all write `SimInput`).
const CAPTURE_UI_SIM: &[&str] = &["action_bar_click_capture_system", "click_select_capture_system", "aim_target_capture_system"];

#[test]
fn the_capture_layer_runs_before_the_fixed_loop_in_the_documented_order() {
    use bevy::app::RunFixedMainLoop;
    let mut app = setup_test_app();
    let r = support::inspect_schedule(&mut app, RunFixedMainLoop);
    assert!(r.in_set("CaptureSet::Latch", "sim_input_capture_system"), "the latch capture is the first capture system");
    for sys in CAPTURE_UI {
        assert!(r.in_set("CaptureSet::Ui", sys), "`{sys}` must be a member of CaptureSet::Ui in RunFixedMainLoop");
    }
    // The latch first (the join trigger consumes its press from it), then the UI chain in its documented order.
    for sys in CAPTURE_UI_SIM {
        assert!(r.in_set("CaptureSet::Ui", sys), "`{sys}` must be a member of CaptureSet::Ui in RunFixedMainLoop");
    }
    assert!(r.in_set("CaptureSet::Cursor", "cursor_capture_system"), "the cursor capture has its own slot after Ui (insertion order must not decide)");
    assert!(r.in_set("CaptureSet::Control", "control_tick_system"), "the control tick is the last of the capture layer");
    let mut chain = vec!["sim_input_capture_system"];
    chain.extend(CAPTURE_UI);
    chain.extend(CAPTURE_UI_SIM);
    // The latch first, then the UI chain, then `cursor_capture_system` (it needs the lock state *before* it ran, recorded by the latch), then
    // the control tick (a Resume click captured this frame is processed this frame).
    chain.push("cursor_capture_system");
    chain.push("control_tick_system");
    assert_chain(&r, &chain);
    // The load-bearing property: all of it runs before the fixed loop itself (not just in the right order among themselves; the chain alone
    // could be dropped and insertion order would still pass the check above).
    for sys in &chain {
        assert!(r.last_pos(sys) < r.first_pos("run_fixed_main_schedule"), "`{sys}` must run before `run_fixed_main_schedule`");
    }
    assert!(r.warnings.is_empty(), "no redundant membership or ambiguity warnings: {:?}", r.warnings);
    assert!(r.set_conditions.is_empty(), "the capture sets carry no run condition: {:?}", r.set_conditions);
    // None of them is registered in `Update` any more (a second copy would read every click twice). Item system S6: the bar-slot click owner
    // therefore runs before everything in `Update`, so a click consumed by assign mode cannot also use the slot.
    let update = report();
    for sys in CAPTURE_UI {
        assert_eq!(update.count(sys), 0, "`{sys}` must not also run in Update");
    }
    // The two that read a clicked slot are gated on the pause clock in their bodies; the UI buttons and the global keys must keep working
    // while paused (the pause/resume key itself comes through `global_input_system`).
    for name in ["inventory_slot_click_system", "bar_assign_click_system", "action_bar_click_capture_system", "click_select_capture_system"] {
        assert!(r.system(name).reads.contains("SimClock"), "`{name}` must read SimClock (pause gate)");
    }
    // The same inventory `every_edge_triggered_input_system_reads_the_pause_clock` makes over `Update`, over the capture layer: anything that
    // reads a key or mouse resource and writes pipeline messages must read the clock, except the four that must work while paused (the pause
    // and resume keys and buttons come through them).
    let may_act_while_paused = ["global_input_system", "unclaimed_gamepad_trigger_system", "button_system", "icon_button_click_system"];
    // `sim_input_capture_system` and `cursor_capture_system` write no `UiEvent` (the cursor capture writes a `GameEvent` and reads the clock).
    let ungated: Vec<String> = r
        .systems
        .iter()
        .filter(|s| ["KeyCode", "MouseButton", "MouseMotion"].iter().any(|i| s.reads.contains(i)))
        .filter(|s| s.writes.contains("UiEvent"))
        .filter(|s| !(s.reads.contains("SimClock") || s.cond_reads.contains("SimClock")))
        .filter(|s| !may_act_while_paused.contains(&s.short.as_str()))
        .map(|s| s.short.clone())
        .collect();
    assert!(ungated.is_empty(), "capture systems that emit UiEvents but do not read SimClock: {ungated:?}");
    // And no `UiEvent` writer is left in `Update`: the interpreters read them in the same frame, so a writer there would be the old order again.
    let writers_in_update: Vec<&str> = update.systems.iter().filter(|s| s.writes.contains("UiEvent")).map(|s| s.short.as_str()).collect();
    assert!(writers_in_update.is_empty(), "UiEvent writers left in Update: {writers_in_update:?}");
}

// ---------------------------------------------------------------------------------------------------------------------
// Fixed-tick plan, Phase 4a: the scans that only looked at `Update` now also look at `FixedUpdate` and `RunFixedMainLoop`.
// ---------------------------------------------------------------------------------------------------------------------

/// `FixedUpdate` systems that touch the pipeline messages, the action queue or the clock but are not yet in a `GameplaySet`, each with
/// the reason. Everything else that touches them must be in one (so the world events are `World`, the timers `DelayedEvents`/`Stats`).
/// `player_movement_system` is the named exception (plan, Approach 6): it writes `GameEvent`s and reads `MessageReader<InputActionMessage>`,
/// whose single writer is `input_translator_system`, in the same movement chain (ordered before `Emit`, gated by `SimActive` as a whole), so a
/// tick that skips the chain loses nothing and the gated-reader rule (no gated system may be the only reader of a stream) does not apply.
const FIXED_UPDATE_OUTSIDE_THE_SETS: &[(&str, &str)] = &[
    ("player_movement_system", "movement chain, before `Emit`; writes `GameEvent`s, reads `InputActionMessage` whose only writer is `input_translator_system` in the same gated chain"),
];

#[test]
fn every_fixed_update_pipeline_system_is_in_a_gameplay_set() {
    let mut app = setup_test_app();
    let r = support::inspect_schedule(&mut app, FixedUpdate);
    let mut missing: Vec<String> = r
        .systems
        .iter()
        .filter(|s| s.writes.iter().any(|w| PIPELINE_WRITES.contains(w)) || s.reads.iter().any(|w| PIPELINE_READS.contains(w)))
        .filter(|s| !in_any_gameplay_set(&r, &s.short))
        .filter(|s| !FIXED_UPDATE_OUTSIDE_THE_SETS.iter().any(|(n, _)| *n == s.short))
        .map(|s| format!("{} (reads {:?}, writes {:?})", s.short, s.reads, s.writes))
        .collect();
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "FixedUpdate systems that touch the pipeline messages/queue/SimClock but are in no GameplaySet (see runtime/schedule.rs):\n  {}",
        missing.join("\n  ")
    );
    // The named exceptions must still exist, or the list is stale.
    for (name, _) in FIXED_UPDATE_OUTSIDE_THE_SETS {
        assert!(r.systems.iter().any(|s| s.short == *name), "`{name}` is on the exception list but is not in FixedUpdate any more");
    }
}

#[test]
fn every_capture_layer_pipeline_system_is_in_a_capture_set() {
    use bevy::app::RunFixedMainLoop;
    let mut app = setup_test_app();
    let r = support::inspect_schedule(&mut app, RunFixedMainLoop);
    let missing: Vec<String> = r
        .systems
        .iter()
        .filter(|s| s.writes.iter().any(|w| PIPELINE_WRITES.contains(w)) || s.reads.iter().any(|w| PIPELINE_READS.contains(w)))
        .filter(|s| !["Latch", "Ui", "Cursor", "Control"].iter().any(|set| r.in_set(&format!("CaptureSet::{set}"), &s.short)))
        .map(|s| format!("{} (reads {:?}, writes {:?})", s.short, s.reads, s.writes))
        .collect();
    assert!(missing.is_empty(), "RunFixedMainLoop systems that touch the pipeline but are in no CaptureSet:\n  {}", missing.join("\n  "));
}

#[test]
fn no_fixed_tick_system_polls_an_input_edge_and_emits_pipeline_messages_without_the_pause_gate() {
    // The pause-gate inventory of `every_edge_triggered_input_system_reads_the_pause_clock`, for the schedules the input systems move to
    // (Phase 4b: `click_select`, `aim`, `cursor_capture`, the action bar; the planned `container_click`). A `FixedUpdate` system must read the
    // edge through `SimInput`, never `ButtonInput` (`FixedUpdate` runs 0 to 16 times per frame), so this list must stay empty; the capture layer
    // is the one place that polls, and it is on the documented ungated list (the pause/resume key itself comes through it).
    use bevy::app::RunFixedMainLoop;
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    let polling: Vec<String> = fixed
        .systems
        .iter()
        .filter(|s| ["KeyCode", "MouseButton", "MouseMotion"].iter().any(|i| s.reads.contains(i)))
        .filter(|s| s.writes.iter().any(|w| PIPELINE_WRITES.contains(w)))
        // `tab_targeting_system` reads the Shift keys' held state (level state, read live by rule); its edge comes from `SimInput`.
        .filter(|s| s.short != "tab_targeting_system")
        .map(|s| s.short.clone())
        .collect();
    assert!(polling.is_empty(), "FixedUpdate systems polling `ButtonInput` and writing pipeline messages (read `SimInput` instead): {polling:?}");
    assert!(
        fixed.system("tab_targeting_system").reads.contains("SimInput"),
        "the named exception reads its edge through `SimInput`, so the exception stays honest"
    );
    let mut app = setup_test_app();
    let capture = support::inspect_schedule(&mut app, RunFixedMainLoop);
    let ungated_outside_ui: Vec<String> = capture
        .systems
        .iter()
        .filter(|s| ["KeyCode", "MouseButton", "MouseMotion"].iter().any(|i| s.reads.contains(i)))
        .filter(|s| s.writes.iter().any(|w| PIPELINE_WRITES.contains(w)))
        .filter(|s| !capture.in_set("CaptureSet::Ui", &s.short) && !capture.in_set("CaptureSet::Cursor", &s.short))
        .map(|s| s.short.clone())
        .collect();
    assert!(ungated_outside_ui.is_empty(), "RunFixedMainLoop input pollers outside `CaptureSet::Ui` / `Cursor`: {ungated_outside_ui:?}");
}

// ---------------------------------------------------------------------------------------------------------------------
// Phase 4c review round: the always-run inventory, the generic `Time` guard and the `push_front_all` guard.
// ---------------------------------------------------------------------------------------------------------------------

/// The `ironhold_core` systems of `FixedFirst..FixedLast` that carry **no** run condition (neither their own nor a set's, an anonymous `run_if`
/// group included): they run in every tick, the control tick (clock held, `SimActive` off) too. `(schedule, system, reason)`. A new ungated system
/// fails this test until it is listed here with a reason, so "this also runs while paused" is always a decision, never an accident.
const ALWAYS_RUN: &[(&str, &str, &str)] = &[
    ("FixedFirst", "latch_sim_active", "writes the latch itself, so it cannot sit behind it"),
    ("FixedFirst", "enter_fixed_main", "raises the `InFixedMain` guard the capture and tick systems check; it must be set in every tick"),
    ("FixedLast", "leave_fixed_main", "lowers the `InFixedMain` guard again; the pair brackets every tick, the control tick included"),
    ("FixedUpdate", "fsm_interpreter_system", "the interpreters read every message once, in the tick: a gated reader would skip and later replay them; Resume, Quit and UI transitions need them while paused"),
    ("FixedUpdate", "entity_fsm_interpreter_system", "same as the state-machine interpreter: reads the three message streams for the per-entity behaviours"),
    ("FixedUpdate", "mark_replace_load_announced_system", "ends the old-world window of a Replace load; the control tick must be able to announce it while the game is paused"),
    ("FixedUpdate", "flush_pending_intent_system", "pushes the action bar's pending intent actions; part of the interpreter -> executor row"),
    ("FixedUpdate", "default_panel_actions_system", "the built-in Buy/Use for a panel click no rule owns; a click while the bag is open is read in the control tick too (it checks the clock in its body)"),
    ("FixedUpdate", "action_executor_system", "executes every queued action, Resume, Quit and scene loads included, while the clock is held"),
    ("FixedUpdate", "stat_effective_value_system", "the second instance (`Execute`) recomputes after ModifyStat/SetStat even in the control tick; the `Stats` instance sits in the gated group"),
    ("FixedUpdate", "stat_threshold_system", "detects threshold crossings of the actions the executor just ran; a ModifyStat in the control tick must not lose its crossing"),
    ("FixedUpdate", "drain_spawn_queue_system", "a persistent queue the executor fills; draining it is not a time step (the cap is per tick)"),
    ("FixedUpdate", "reconcile_player_slots_system", "keeps `PlayerSlots` equal to the live players right after the spawn drain (a persistent table, not a time step); a despawn in a held tick must free its slot too"),
    ("FixedUpdate", "clear_tick_payloads_system", "no payload outlives the first tick that reads its events: it must run in every tick"),
    ("FixedUpdate", "npc_hit_relay_system", "a message reader: gating it would skip and later replay the events it relays"),
    ("FixedUpdate", "apply_bar_assignments_system", "applies the assign-mode handoffs of the interpreters' actions; a message reader of the executor's output"),
    ("FixedUpdate", "target_auto_clear_system", "clears a target that was hidden or despawned, also while paused (a mixed group: a per-system condition would be wrong)"),
    ("FixedUpdate", "resolve_pending_behaviors_system", "starts a behaviour whose asset finished loading, also while paused"),
    ("FixedUpdate", "dialogue_tick_system", "the dialogue sim half; it gates its time-driven part in the body because it also reads both message streams"),
    ("FixedUpdate", "drain_collision_events_system", "moves Rapier's collision messages into the persistent queue at the head of every tick (a message reader: never gated)"),
];

/// The reports of the fixed schedules that exist in the app (a schedule nobody added a system to is not created).
fn fixed_reports() -> Vec<(&'static str, UpdateReport)> {
    use bevy::ecs::schedule::Schedules;
    let mut out = Vec::new();
    macro_rules! one {
        ($label:ident) => {{
            let mut app = setup_test_app();
            if app.world().resource::<Schedules>().contains($label) {
                out.push((stringify!($label), support::inspect_schedule(&mut app, $label)));
            }
        }};
    }
    one!(FixedFirst);
    one!(FixedPreUpdate);
    one!(FixedUpdate);
    one!(FixedPostUpdate);
    one!(FixedLast);
    out
}

fn ungated_ironhold_systems() -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for (label, report) in fixed_reports() {
        for s in &report.systems {
            if s.name.starts_with("ironhold_core::") && !s.gated {
                out.push((label, s.short.clone()));
            }
        }
    }
    out
}

#[test]
fn the_always_run_inventory_is_exactly_the_documented_list() {
    let mut actual = ungated_ironhold_systems();
    actual.sort();
    actual.dedup();
    let mut documented: Vec<(&str, String)> = ALWAYS_RUN.iter().map(|(sched, name, _)| (*sched, name.to_string())).collect();
    documented.sort();
    let missing: Vec<_> = actual.iter().filter(|a| !documented.contains(a)).collect();
    let stale: Vec<_> = documented.iter().filter(|d| !actual.contains(d)).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "the ungated ironhold systems of FixedFirst..FixedLast changed.\nrunning in every tick (control tick included) but not listed in ALWAYS_RUN: {missing:#?}\nlisted but gated or gone: {stale:#?}"
    );
    for (_, name, reason) in ALWAYS_RUN {
        assert!(reason.len() > 10, "`{name}` needs a reason");
    }
}

/// In the control tick `FixedMain` is run by hand from `BeforeFixedMainLoop`: the generic `Time` there is `Time<Virtual>` (delta 0 while paused, the
/// frame delta on the frame the hold was taken), not `Time<Fixed>`. A system that runs in every tick must therefore never read the generic `Time`.
#[test]
fn no_always_run_system_reads_the_generic_time() {
    for (label, report) in fixed_reports() {
        for s in &report.systems {
            if s.name.starts_with("ironhold_core::") && !s.gated {
                assert!(!s.reads.contains("Time"), "{label}: always-run `{}` reads the generic `Time` (it is `Time<Virtual>` in the control tick)", s.short);
            }
        }
    }
}

/// `ActionQueue::push_front_all` (the `scene.ready` rules, `scene_ready_order.rs`) assumes the queue is written only inside the tick: a writer in `Update`,
/// `RunFixedMainLoop` (the capture layer) or `PostUpdate` would interleave with the step's order or push between ticks.
#[test]
fn no_system_outside_the_fixed_tick_writes_the_action_queue() {
    let mut offenders = Vec::new();
    {
        let mut app = setup_test_app();
        let r = support::inspect_schedule(&mut app, Update);
        offenders.extend(r.systems.iter().filter(|s| s.writes.contains("ActionQueue")).map(|s| format!("Update: {}", s.short)));
    }
    {
        let mut app = setup_test_app();
        let r = support::inspect_schedule(&mut app, RunFixedMainLoop);
        offenders.extend(r.systems.iter().filter(|s| s.writes.contains("ActionQueue")).map(|s| format!("RunFixedMainLoop: {}", s.short)));
    }
    {
        let mut app = setup_test_app();
        let r = support::inspect_schedule(&mut app, PostUpdate);
        offenders.extend(r.systems.iter().filter(|s| s.writes.contains("ActionQueue")).map(|s| format!("PostUpdate: {}", s.short)));
    }
    assert!(offenders.is_empty(), "systems that write the ActionQueue outside the fixed tick: {offenders:?}");
}

/// R1b: no fixed-tick system reads `Visibility`, bar the allowlist below (each entry needs a reason). `Visibility` is presentation state (the animation guard
/// hides every `animation_policy` entity at spawn and reveals it after asset IO), so a sim system that decides gameplay from it is not replay-deterministic.
/// The simulation's own "hidden" is `GameplayHidden` (`runtime::scene_manager`); the capture layer (`RunFixedMainLoop`) may read `Visibility` ("pick what you
/// can see"). The check reads each system's real query access, so a new file or a reader hidden in a `SystemParam` bundle is caught too.
#[test]
fn fixed_update_systems_do_not_read_visibility() {
    // (system, why it may touch `Visibility`)
    const ALLOWED: &[(&str, &str)] = &[(
        "action_executor_system",
        "its `SceneV2Params` bundle borrows the UI panels' `Visibility` (shop, container, dialogue, inventory panels; every query is `With<*PanelMarker>`) to open and close \
         them, and `ToggleInventory` decides open versus close from the inventory panel's `Visibility` (deterministic: only executor/UI code writes it; redesign: read \
         `inventory_ui` state instead). It makes no gameplay decision from an entity's `Visibility`",
    )];
    let mut app = setup_test_app();
    let fixed = support::inspect_schedule(&mut app, FixedUpdate);
    let mut offenders: Vec<&str> = fixed.systems.iter().filter(|s| s.reads_visibility).map(|s| s.short.as_str()).collect();
    offenders.sort();
    offenders.dedup();
    let unexpected: Vec<&&str> = offenders.iter().filter(|o| !ALLOWED.iter().any(|(a, _)| a == *o)).collect();
    assert!(
        unexpected.is_empty(),
        "a FixedUpdate system reads `Visibility` (presentation state: not replay-deterministic). Read `GameplayHidden` instead, or move the read to the capture layer: {unexpected:?}"
    );
    for (name, reason) in ALLOWED {
        assert!(offenders.contains(name), "stale allowlist entry `{name}` ({reason}): it no longer reads `Visibility`, remove it");
    }
}
