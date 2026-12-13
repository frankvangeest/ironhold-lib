//! S1b-0: the fatal load-failure screen. These tests load real fixture files through the asset server
//! (`tests/fixtures/load_failure/<case>/<case>.project.ron`, via `setup_test_app_at`), so they wait for the async load
//! with a bounded wall-clock loop, never a fixed frame count.

mod support;
use support::{setup_test_app, setup_test_app_at, wait_while_loading_project};

use bevy::prelude::*;
use ironhold_core::debug_state_json;
use ironhold_core::DebugState;
use ironhold_core::runtime::SceneEvent;
use ironhold_core::runtime::scene_manager::load_failure::{
    panel_lines, still_loading_entry, LoadFailure, LoadFailureEntry, FailureKind, ProjectContext, STILL_LOADING_TEXT,
};
use ironhold_core::runtime::scene_manager::{report_load_failure, SceneHandleV2};
use ironhold_core::schema::AppState;

const FIXTURES: &str = "tests/fixtures/load_failure";
const WAIT_SECS: f32 = 5.0;

fn app_for(case: &str) -> App {
    setup_test_app_at(FIXTURES, &format!("{case}/{case}.project.ron"), case)
}

/// Boots the fixture and waits until it leaves `LoadingProject`; returns the app and the state it stopped in.
fn boot(case: &str) -> (App, AppState) {
    let mut app = app_for(case);
    let state = wait_while_loading_project(&mut app, WAIT_SECS);
    (app, state)
}

fn failure_of(case: &str) -> (App, LoadFailure) {
    let (mut app, state) = boot(case);
    assert_eq!(state, AppState::LoadFailed, "{case}: a failing file must end in LoadFailed, not hang in LoadingProject");
    app.update(); // OnEnter ran at the transition; one more frame to publish DebugState
    let failure = app.world().resource::<LoadFailure>().clone();
    (app, failure)
}

fn panel_texts(app: &mut App) -> Vec<String> {
    let mut q = app.world_mut().query::<&Text>();
    q.iter(app.world()).map(|t| t.0.clone()).collect()
}

#[test]
fn unknown_field_in_the_project_file_enters_load_failed() {
    let (mut app, failure) = failure_of("parse_error");
    assert_eq!(failure.entries.len(), 1);
    let e = &failure.entries[0];
    assert_eq!(e.kind, FailureKind::Parse);
    assert_eq!(e.path, "assets/parse_error/parse_error.project.ron");
    assert_eq!(e.field, "", "the project file is not named by a field");
    let (line, col) = e.line_col.expect("a parse error has a line and column");
    assert_eq!(line, 4, "rules_path is on line 4 of the fixture");
    assert!(col >= 1);
    // The message is the parser code only: no "line:col:" prefix (the panel shows line and column itself) and no wrapper text.
    assert!(!e.message.starts_with(&format!("{line}:")), "message must not repeat the position: {}", e.message);
    assert!(!e.message.contains("RON parse error"), "message must be the code text only: {}", e.message);
    assert!(e.message.contains("rules_path"), "the parser names the field: {}", e.message);
    let hint = e.hint.as_deref().expect("a leftover rules_path has a hint");
    assert!(hint.contains("state_machine_path"), "{hint}");

    let texts = panel_texts(&mut app);
    assert!(texts.iter().any(|t| t == "assets/parse_error/parse_error.project.ron"), "the panel names the path: {texts:?}");
    assert!(texts.iter().any(|t| t.starts_with(&format!("line {line}, col {col}: "))), "{texts:?}");
    assert!(
        !texts.iter().any(|t| t.starts_with("named by")),
        "the project file is not named by a field, so there is no named-by line: {texts:?}"
    );
    assert!(texts.iter().any(|t| t == "Optional: ironhold validate assets/parse_error checks every file at once."), "{texts:?}");
    assert!(app.world().resource::<DebugState>().load_error.contains("parse_error.project.ron"));
    assert_eq!(app.world().resource::<DebugState>().app_state, "LoadFailed");
}

#[test]
fn a_missing_catalog_file_is_not_found_and_names_the_field() {
    let (mut app, failure) = failure_of("missing_catalog");
    let e = &failure.entries[0];
    assert_eq!(e.kind, FailureKind::NotFound);
    assert_eq!(e.field, "state_machine_path");
    assert_eq!(e.what, "state machine");
    assert_eq!(e.path, "assets/missing_catalog/logic/does_not_exist.ron");
    assert!(e.hint.as_deref().unwrap().contains("state_machine_path in missing_catalog.project.ron"));
    let texts = panel_texts(&mut app);
    assert!(texts.iter().any(|t| t == "file not found"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "named by state_machine_path"), "{texts:?}");
}

#[test]
fn a_catalog_that_fails_to_parse_is_fatal_not_an_empty_catalog() {
    // Before S1b-0 this logged an error and ran the game with no logic.
    let (mut app, failure) = failure_of("bad_state_machine");
    // The footer names the project folder, not the folder of the failing file (.../logic).
    let texts = panel_texts(&mut app);
    assert!(
        texts.iter().any(|t| t == "Optional: ironhold validate assets/bad_state_machine checks every file at once."),
        "{texts:?}"
    );
    assert_eq!(failure.project.dir, "assets/bad_state_machine");
    assert_eq!(failure.entries.len(), 1);
    let e = &failure.entries[0];
    assert_eq!(e.kind, FailureKind::Parse);
    assert_eq!(e.what, "state machine");
    assert_eq!(e.field, "state_machine_path");
    assert_eq!(e.path, "assets/bad_state_machine/logic/state_machine.ron");
    assert_eq!(e.line_col.map(|(l, _)| l), Some(3));
    assert!(e.message.contains("global_onn"), "{}", e.message);
}

#[test]
fn a_prefab_with_the_removed_split_or_party_field_gets_the_screen_layout_hint_in_every_placement() {
    // The co-op layout moved from the first player's prefab to the scene (`screen_layout:`). All three places the old field
    // could be written fail the prefab catalog parse with the same hint: a sibling of `camera_mode:` in `components:`,
    // inside the legacy `camera:` block, and inside a `camera_mode: Orbit((..))` payload.
    for (case, found, outer) in [
        ("removed_split_sibling", "split", "PrefabComponents"),
        ("removed_party_in_camera", "party", "CameraConfig"),
        ("removed_split_in_camera_mode", "split", "CameraConfig"),
    ] {
        let (mut app, failure) = failure_of(case);
        assert_eq!(failure.entries.len(), 1, "{case}");
        let e = &failure.entries[0];
        assert_eq!(e.kind, FailureKind::Parse, "{case}");
        assert_eq!(e.field, "prefab_catalog", "{case}");
        assert_eq!(e.path, format!("assets/{case}/prefabs/prefabs.ron"), "{case}");
        assert!(e.line_col.is_some(), "{case}: a parse error has a line and column");
        if case == "removed_split_sibling" {
            assert_eq!(e.line_col, Some((9, 17)), "{case}: the stray field is on line 9, column 17 of the fixture");
        }
        assert!(e.message.contains(&format!("`{found}`")) && e.message.contains(outer), "{case}: {}", e.message);
        let hint = e.hint.as_deref().unwrap_or_else(|| panic!("{case}: the removed field has a hint"));
        assert!(hint.contains("split / party moved to the scene: write screen_layout:"), "{case}: {hint}");
        assert!(hint.contains("Removed: split/party on the player prefab"), "{case}: the docs pointer: {hint}");
        assert!(hint.is_ascii(), "{case}: the hint is ASCII: {hint}");
        let texts = panel_texts(&mut app);
        assert!(texts.iter().any(|t| t.contains("split / party moved to the scene: write screen_layout:")), "{case}: the panel shows the hint: {texts:?}");
    }
}

#[test]
fn two_failing_catalogs_are_both_listed() {
    let (mut app, failure) = failure_of("two_bad");
    let fields: Vec<&str> = failure.entries.iter().map(|e| e.field).collect();
    assert!(fields.contains(&"state_machine_path") && fields.contains(&"prefab_catalog"), "{fields:?}");
    let texts = panel_texts(&mut app);
    assert!(texts.iter().any(|t| t == "assets/two_bad/logic/state_machine.ron"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "assets/two_bad/prefabs/prefabs.ron"), "{texts:?}");
}

#[test]
fn a_valid_project_and_a_project_with_no_catalogs_still_load_the_scene() {
    for case in ["valid", "no_catalogs"] {
        let (app, state) = boot(case);
        assert_eq!(state, AppState::LoadingScene, "{case}: loading must go on to the start scene");
        assert!(app.world().get_resource::<LoadFailure>().is_none(), "{case}");
        assert!(app.world().get_resource::<SceneHandleV2>().is_some(), "{case}: the start scene was requested");
    }
}

/// `seat_inputs:` reaches the `SeatInputs` resource in both project-loader paths (no external files, and the post-load path with catalogs).
#[test]
fn seat_inputs_reaches_the_resource_in_both_loader_paths() {
    use ironhold_core::runtime::scene_manager::SeatInputs;
    for case in ["seat_inputs_inline", "seat_inputs_files"] {
        let (app, state) = boot(case);
        assert_eq!(state, AppState::LoadingScene, "{case}");
        let seats = app.world().resource::<SeatInputs>();
        assert_eq!(seats.0.len(), 2, "{case}: both entries reached the resource");
        assert_eq!(seats.entry(0).expect("p1").target_next, Some(Some("KeyT".to_string())), "{case}");
        let p2 = seats.entry(1).expect("p2");
        assert_eq!(p2.forward, Some(Some("ArrowUp".to_string())), "{case}");
        assert_eq!(p2.gamepad, Some(None), "{case}: `gamepad: None` survives the load (keyboard only)");
    }
    // A project that writes no `seat_inputs:` has an empty list.
    let (app, _) = boot("valid");
    assert!(app.world().resource::<SeatInputs>().0.is_empty());
}

/// `gamepad: 0`, a second entry for one seat, and the removed fields are project-file parse errors on the error screen, each with its text or hint.
#[test]
fn the_seat_inputs_parse_errors_show_their_text_or_hint_on_the_error_screen() {
    for (case, expected) in [
        ("seat_inputs_gamepad_zero", "controllers count from 1: write gamepad: 1 for the first controller, or None for keyboard only"),
        ("seat_inputs_duplicate_entry", "seat p2 has two entries in seat_inputs; keep one entry per seat"),
    ] {
        let (_app, failure) = failure_of(case);
        let e = &failure.entries[0];
        assert_eq!(e.kind, FailureKind::Parse, "{case}");
        assert!(e.message.contains(expected), "{case}: {}", e.message);
    }
    let (_app, failure) = failure_of("seat_inputs_gamepad_index");
    let hint = failure.entries[0].hint.as_deref().expect("gamepad_index in a seat entry has a hint");
    assert!(hint.contains("renamed gamepad:, counted from 1"), "{hint}");
    // A prefab with the removed `inputs:` block: the hint names `seat_inputs:` and the control scheme.
    let (mut app, failure) = failure_of("removed_prefab_inputs");
    let e = &failure.entries[0];
    assert_eq!(e.field, "prefab_catalog");
    let hint = e.hint.as_deref().expect("a prefab `inputs:` block has a hint");
    assert!(hint.contains("seat_inputs") && hint.contains("components.controls") && hint.is_ascii(), "{hint}");
    let texts = panel_texts(&mut app);
    assert!(texts.iter().any(|t| t.contains("seat_inputs")), "the panel shows the hint: {texts:?}");
}

#[test]
fn load_failed_never_requests_a_scene_and_the_loader_stops() {
    let (mut app, _failure) = failure_of("parse_error");
    app.world_mut().resource_mut::<Messages<SceneEvent>>().clear();
    for _ in 0..30 {
        app.update();
    }
    assert!(app.world().get_resource::<SceneHandleV2>().is_none(), "no scene handle in LoadFailed");
    let requested = app
        .world()
        .resource::<Messages<SceneEvent>>()
        .iter_current_update_messages()
        .any(|m| matches!(m, SceneEvent::Requested(_)));
    assert!(!requested, "no SceneEvent::Requested in LoadFailed");
    assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::LoadFailed, "LoadFailed is terminal");
}

#[test]
fn a_failure_is_reported_once_per_frame() {
    use bevy::ecs::system::RunSystemOnce;
    let mut app = setup_test_app();
    let make = |n: usize| LoadFailure {
        entries: (0..n).map(|_| still_loading_entry("state machine", "state_machine_path", "p/x.ron")).collect(),
        project: ProjectContext::default(),
    };
    app.world_mut()
        .run_system_once(move |mut commands: Commands, mut next: ResMut<NextState<AppState>>, state: Res<State<AppState>>, mut debug: ResMut<DebugState>| {
            report_load_failure(&mut commands, &mut next, &state, &mut debug, make(1));
            report_load_failure(&mut commands, &mut next, &state, &mut debug, make(2)); // a second call in the same frame
        })
        .unwrap();
    let failure = app.world().resource::<LoadFailure>();
    assert_eq!(failure.entries.len(), 1, "the second call must not add or replace entries");
    assert!(!app.world().resource::<DebugState>().load_error.is_empty());

    // Already in LoadFailed (no transition pending): a late report changes nothing either.
    let mut app = setup_test_app();
    support::force_app_state(&mut app, AppState::LoadFailed);
    app.world_mut()
        .run_system_once(move |mut commands: Commands, mut next: ResMut<NextState<AppState>>, state: Res<State<AppState>>, mut debug: ResMut<DebugState>| {
            report_load_failure(&mut commands, &mut next, &state, &mut debug, make(1));
        })
        .unwrap();
    assert!(app.world().get_resource::<LoadFailure>().is_none(), "a report while in LoadFailed is refused");
}

#[test]
fn leaving_load_failed_despawns_the_panel_and_removes_the_failure() {
    let (mut app, _failure) = failure_of("parse_error");
    let panels = |app: &mut App| {
        let mut q = app.world_mut().query::<&Name>();
        q.iter(app.world()).filter(|n| n.as_str() == "LoadFailurePanel").count()
    };
    assert_eq!(panels(&mut app), 1);
    // Not LoadingProject: the failed project handle would fail again there and re-enter LoadFailed.
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Bootstrap);
    app.update();
    app.update();
    assert_eq!(panels(&mut app), 0, "the panel is DespawnOnExit(LoadFailed)");
    assert!(app.world().get_resource::<LoadFailure>().is_none(), "LoadFailure is removed OnExit");
    assert!(app.world().resource::<DebugState>().load_error.is_empty(), "load_error is cleared OnExit");
}

#[test]
fn force_app_state_drops_the_panel_and_the_failure() {
    let (mut app, _failure) = failure_of("parse_error");
    assert!(!app.world().resource::<DebugState>().load_error.is_empty());
    support::force_app_state(&mut app, AppState::InGame);
    assert!(panel_texts(&mut app).is_empty(), "the panel entities are gone");
    assert!(app.world().get_resource::<LoadFailure>().is_none());
    assert!(app.world().resource::<DebugState>().load_error.is_empty());
    app.update();
    assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::InGame);
}

#[test]
fn a_missing_project_file_is_not_found_and_says_what_the_name_must_match() {
    let (mut app, failure) = failure_of("missing_project");
    let e = &failure.entries[0];
    assert_eq!(e.kind, FailureKind::NotFound);
    assert_eq!(e.field, "");
    assert_eq!(e.path, "assets/missing_project/missing_project.project.ron");
    let hint = e.hint.as_deref().unwrap();
    assert!(
        hint.contains("the folder name and the file name missing_project.project.ron must match the ?project= name in the address"),
        "{hint}"
    );
    assert!(hint.ends_with("(see docs/20_data_formats.md, .project.ron)"), "{hint}");
    let texts = panel_texts(&mut app);
    assert!(texts.iter().any(|t| t == "file not found"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("named by")), "{texts:?}");
}

#[test]
fn every_catalog_field_is_labelled_with_its_own_name_and_path() {
    // One fixture names all six catalogs and none exists: each entry's field, label and path must agree. Swapping two labels
    // in check_project_loaded (stats and items, say) makes this fail.
    let (_app, failure) = failure_of("all_missing");
    let want = [
        ("model_fixes_path", "model fixes", "assets/all_missing/missing/model_fixes.ron"),
        ("state_machine_path", "state machine", "assets/all_missing/missing/state_machine.ron"),
        ("asset_catalog", "asset catalog", "assets/all_missing/missing/assets.ron"),
        ("prefab_catalog", "prefab catalog", "assets/all_missing/missing/prefabs.ron"),
        ("stats_path", "stats catalog", "assets/all_missing/missing/stats.ron"),
        ("items_path", "item catalog", "assets/all_missing/missing/items.ron"),
    ];
    assert_eq!(failure.entries.len(), 6, "{:?}", failure.entries);
    for (field, what, path) in want {
        let e = failure.entries.iter().find(|e| e.field == field).unwrap_or_else(|| panic!("no entry for {field}"));
        assert_eq!(e.what, what, "{field}");
        assert_eq!(e.path, path, "{field}");
        assert_eq!(e.kind, FailureKind::NotFound, "{field}");
        assert!(e.hint.as_deref().unwrap().contains(&format!("check {field} in all_missing.project.ron")), "{field}");
    }
}

#[test]
fn debug_state_json_carries_load_error_escaped() {
    let debug = DebugState { load_error: "a \"quoted\"\nline".to_string(), ..Default::default() };
    let json: serde_json::Value = serde_json::from_str(&debug_state_json(&debug)).expect("valid JSON");
    assert_eq!(json["load_error"], "a \"quoted\"\nline");
    let none: serde_json::Value = serde_json::from_str(&debug_state_json(&DebugState::default())).unwrap();
    assert_eq!(none["load_error"], "");
}

#[test]
fn panel_text_is_ascii_even_for_author_text() {
    let entry = LoadFailureEntry {
        what: "state machine",
        field: "state_machine_path",
        path: "assets/p/gr\u{fc}\u{df}e.ron".to_string(),
        kind: FailureKind::Parse,
        line_col: Some((3, 5)),
        message: format!("unexpected \u{2014} \u{e9}{}", "x".repeat(400)),
        hint: None,
    };
    let lines = panel_lines(&LoadFailure {
        entries: vec![entry, still_loading_entry("asset catalog", "asset_catalog", "p/a.ron")],
        project: ProjectContext::new("projects/p", "projects/p/p.project.ron"),
    });
    for (_, text) in &lines {
        assert!(text.is_ascii(), "panel line is not ASCII: {text}");
    }
    let all: Vec<&str> = lines.iter().map(|(_, t)| t.as_str()).collect();
    assert!(all.iter().any(|t| t.contains("gr??e.ron")), "non-ASCII is replaced by ?: {all:?}");
    let detail = all.iter().find(|t| t.starts_with("line 3, col 5: ")).unwrap();
    assert!(detail.ends_with("..."), "a long message is cut on the panel");
    assert!(detail.len() < 260);
    assert!(all.iter().any(|t| *t == STILL_LOADING_TEXT), "a sibling that had not settled is listed: {all:?}");
    assert_eq!(all.iter().filter(|t| t.starts_with("named by")).count(), 1, "a still-loading entry is not named by a field: {all:?}");
    // The fix-and-reload instruction comes right after the title, before any path.
    assert!(all[1].starts_with("Fix the file"), "{all:?}");
}

#[test]
fn the_panel_lists_three_in_full_then_short_lines_then_a_count() {
    let entries: Vec<LoadFailureEntry> = (0..8)
        .map(|i| LoadFailureEntry {
            what: "asset catalog",
            field: "asset_catalog",
            path: format!("assets/p/f{i}.ron"),
            kind: FailureKind::NotFound,
            line_col: None,
            message: "file not found".to_string(),
            hint: None,
        })
        .collect();
    let lines = panel_lines(&LoadFailure { entries, project: ProjectContext::default() });
    let texts: Vec<&str> = lines.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(texts.iter().filter(|t| **t == "file not found").count(), 3, "three entries in full");
    for i in 0..3 {
        assert!(texts.contains(&format!("assets/p/f{i}.ron").as_str()), "f{i} is listed in full");
    }
    for i in 3..6 {
        assert!(texts.contains(&format!("assets/p/f{i}.ron (file not found)").as_str()), "f{i} is a short line with its reason");
    }
    assert!(!texts.iter().any(|t| t.contains("f6.ron")));
    assert!(texts.contains(&"+2 more, see the browser console"), "{texts:?}");
}

#[test]
fn every_panel_line_reaches_the_spawned_ui_including_the_footer() {
    // panel_lines() only produces the list; this checks what OnEnter(LoadFailed) really spawns under the panel: the footer,
    // a hint, a "named by" line, a still-loading entry and the "+N more" line must all be Text entities in the hierarchy.
    let mut app = setup_test_app();
    let entry = |i: usize, kind: FailureKind| LoadFailureEntry {
        what: "asset catalog",
        field: "asset_catalog",
        path: format!("assets/projects/demo/f{i}.ron"),
        kind,
        line_col: None,
        message: if kind == FailureKind::StillLoading { STILL_LOADING_TEXT.to_string() } else { "file not found".to_string() },
        hint: (kind == FailureKind::NotFound).then(|| "a hint (see docs/x)".to_string()),
    };
    let mut entries: Vec<LoadFailureEntry> = (0..6).map(|i| entry(i, FailureKind::NotFound)).collect();
    entries.push(entry(6, FailureKind::StillLoading));
    entries.push(entry(7, FailureKind::StillLoading));
    let failure = LoadFailure { entries, project: ProjectContext::new("projects/demo", "projects/demo/demo.project.ron") };
    let expected: Vec<String> = panel_lines(&failure).into_iter().map(|(_, t)| t).collect();
    assert!(expected.iter().any(|t| t == "Optional: ironhold validate assets/projects/demo checks every file at once."));
    assert!(expected.iter().any(|t| t.starts_with("+2 more")));
    assert!(expected.iter().any(|t| t.starts_with("named by")));
    assert!(expected.iter().any(|t| t.starts_with("a hint")));

    // The harness project does not exist and would report its own failure from LoadingProject: leave that state first.
    app.update(); // Startup runs and queues LoadingProject
    support::force_app_state(&mut app, AppState::InGame);
    app.world_mut().insert_resource(failure);
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadFailed);
    app.update();
    app.update();

    // Only Text entities that sit under the LoadFailurePanel root count.
    let world = app.world_mut();
    let panel: Vec<Entity> = {
        let mut q = world.query::<(Entity, &Name)>();
        q.iter(world).filter(|(_, n)| n.as_str() == "LoadFailurePanel").map(|(e, _)| e).collect()
    };
    assert_eq!(panel.len(), 1);
    let mut q = world.query::<(Entity, &Text)>();
    let mut spawned: Vec<String> = Vec::new();
    for (e, t) in q.iter(world) {
        let mut cur = e;
        let mut under = false;
        while let Some(parent) = world.get::<ChildOf>(cur) {
            cur = parent.parent();
            if cur == panel[0] {
                under = true;
                break;
            }
        }
        if under {
            spawned.push(t.0.clone());
        }
    }
    let mut want = expected.clone();
    want.sort();
    spawned.sort();
    assert_eq!(spawned, want, "every panel line must be a Text under the panel root, none dropped");
}

#[test]
fn a_project_with_a_ui_scale_still_gets_a_panel_with_the_base_font_size() {
    // bad_state_machine_ui_scale is the playtest fixture for a project scaled from a 1280x720 reference: its catalog fails
    // after the project's UiScale applies, so the panel divides its font size by UiScale to stay legible.
    let (_app, failure) = failure_of("bad_state_machine_ui_scale");
    assert_eq!(failure.entries.len(), 1);
    assert_eq!(failure.entries[0].field, "state_machine_path");
    assert_eq!(failure.entries[0].kind, FailureKind::Parse);

    let mut app = setup_test_app();
    app.update();
    support::force_app_state(&mut app, AppState::InGame);
    app.world_mut().insert_resource(bevy::ui::UiScale(0.5));
    app.world_mut().insert_resource(failure);
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::LoadFailed);
    app.update();
    app.update();
    let mut q = app.world_mut().query::<(&Text, &TextFont)>();
    let sizes: Vec<f32> = q.iter(app.world()).map(|(_, f)| f.font_size).collect();
    assert!(!sizes.is_empty());
    // 16 px base / 0.5 UiScale = 32 logical px, which UiScale turns back into 16 px on screen.
    assert!(sizes.iter().all(|s| (*s - 32.0).abs() < 1e-4), "panel font sizes: {sizes:?}");
}
