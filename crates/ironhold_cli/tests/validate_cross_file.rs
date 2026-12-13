use std::path::Path;
use std::process::Command;

fn ironhold() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ironhold"))
}

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn validate(fixture_name: &str) -> (i32, String) {
    let out = ironhold()
        .args(["validate"])
        .arg(fixture(fixture_name))
        .output()
        .unwrap_or_else(|e| panic!("failed to run ironhold: {e}"));
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code().unwrap_or(-1), stdout)
}

fn validate_strict(fixture_name: &str) -> (i32, String) {
    let out = ironhold()
        .args(["validate", "--strict"])
        .arg(fixture(fixture_name))
        .output()
        .unwrap_or_else(|e| panic!("failed to run ironhold: {e}"));
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code().unwrap_or(-1), stdout)
}

/// Invokes `ironhold validate .` with the process's own working directory set to the fixture --
/// the single most common real invocation shape (`cd` into a project, then `validate .`), and
/// the one that regressed `find_assets_root`'s first draft (a relative `.` has no resolvable
/// second `.parent()` at all, so the checks silently never ran). See
/// `asset_root_paths_checked_from_relative_dot_invocation_exits_1` below.
fn validate_relative_dot(fixture_name: &str) -> (i32, String) {
    let out = ironhold()
        .args(["validate", "."])
        .current_dir(fixture(fixture_name))
        .output()
        .unwrap_or_else(|e| panic!("failed to run ironhold: {e}"));
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code().unwrap_or(-1), stdout)
}

// ── Valid project ─────────────────────────────────────────────────────────────

#[test]
fn valid_project_exits_0() {
    let (code, _) = validate("valid_project");
    assert_eq!(code, 0);
}

// ── Cross-file reference errors ───────────────────────────────────────────────

#[test]
fn missing_effect_key_exits_1() {
    let (code, stdout) = validate("bad_effect_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("missing_effect"),
        "expected 'missing_effect' in output:\n{stdout}"
    );
}

#[test]
fn missing_audio_key_exits_1() {
    let (code, stdout) = validate("bad_audio_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("missing_sound"),
        "expected 'missing_sound' in output:\n{stdout}"
    );
}

#[test]
fn missing_prefab_in_scene_exits_1() {
    let (code, stdout) = validate("bad_prefab_in_scene");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("missing_prefab"),
        "expected 'missing_prefab' in output:\n{stdout}"
    );
}

#[test]
fn new_id_token_outside_spawn_id_exits_1() {
    let (code, stdout) = validate("bad_new_id_placement");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("only resolves inside Action::Spawn"),
        "expected the misplaced-{{new_id}} message in output:\n{stdout}"
    );
}

#[test]
fn missing_prefab_in_spawn_action_exits_1() {
    let (code, stdout) = validate("bad_prefab_in_spawn");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("missing_prefab"),
        "expected 'missing_prefab' in output:\n{stdout}"
    );
}

#[test]
fn missing_scene_path_in_load_scene_exits_1() {
    let (code, stdout) = validate("bad_scene_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("does_not_exist.scene.ron") && stdout.contains("not found on disk"),
        "expected the missing LoadScene path in output:\n{stdout}"
    );
    assert!(
        stdout.contains("also_does_not_exist.scene.ron"),
        "expected the missing ToggleOverlay path in output too:\n{stdout}"
    );
}

#[test]
fn missing_initial_scene_exits_1() {
    let (code, stdout) = validate("bad_initial_scene");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("missing_boot_scene.scene.ron") && stdout.contains("initial_scene"),
        "expected the missing initial_scene path in output:\n{stdout}"
    );
}

#[test]
fn wrong_case_scene_path_exits_1() {
    // Real file on disk is scenes/main.scene.ron; the LoadScene action authors "Main" (capital M).
    // Path::exists() is case-insensitive on NTFS so this would otherwise validate clean while
    // 404ing over HTTP in the actual WASM/browser build. On a case-sensitive filesystem (Linux/
    // macOS/WSL/a per-directory case-sensitive NTFS dir) `exists()` itself fails for the wrong
    // case, so this falls through to the pre-existing "not found on disk" message instead — still
    // exit 1, just not proof of the new check specifically. Accept either.
    let (code, stdout) = validate("bad_scene_path_case");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        (stdout.contains("resolves on disk to") && stdout.contains("main.scene.ron"))
            || stdout.contains("not found on disk"),
        "expected the case-mismatch or missing-file message in output:\n{stdout}"
    );
}

#[test]
fn backslash_scene_path_exits_1() {
    // Path::join accepts `\` on Windows, so a backslash-separated authored path resolves locally
    // even though the WASM/browser build only understands `/`. On a case-sensitive/Unix-like
    // filesystem `\` is a literal filename character, so this falls through to the pre-existing
    // "not found on disk" message instead — still exit 1, just not proof of the new check
    // specifically. Accept either.
    let (code, stdout) = validate("bad_scene_path_backslash");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        (stdout.contains("backslash") && stdout.contains("forward slashes"))
            || stdout.contains("not found on disk"),
        "expected the backslash-separator or missing-file message in output:\n{stdout}"
    );
}

#[test]
fn matching_case_scene_path_exits_0() {
    let (code, stdout) = validate("valid_scene_path_case_matches");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

#[test]
fn scene_outside_convention_dir_is_parsed_and_cross_checked_exits_1() {
    // A scene path referenced by a LoadScene action but living outside scenes/ used to be
    // existence-checked only -- its contents (here, an entity referencing a nonexistent prefab)
    // were never parsed or cross-checked at all. do_validate now folds any such path into the
    // same scenes list a conventionally-placed scene participates in.
    let (code, stdout) = validate("scene_outside_convention_dir_validated");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("levels/custom.scene.ron")
            && stdout.contains("missing_prefab_outside_convention")
            && stdout.contains("not found in prefabs.ron"),
        "expected a missing_prefab error attributed to the out-of-convention scene:\n{stdout}"
    );
}

#[test]
fn initial_scene_outside_convention_dir_is_parsed_and_cross_checked_exits_1() {
    // Same gap, but via ProjectConfig.initial_scene rather than a LoadScene action.
    let (code, stdout) = validate("initial_scene_outside_convention_dir_validated");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("boot/main.scene.ron")
            && stdout.contains("missing_prefab_via_initial_scene")
            && stdout.contains("not found in prefabs.ron"),
        "expected a missing_prefab error attributed to the out-of-convention initial_scene:\n{stdout}"
    );
}

#[test]
fn valid_scene_outside_convention_dir_exits_0() {
    // Positive control: a well-formed scene living outside scenes/, reached via a LoadScene
    // action, should not trip anything just by being discovered and parsed -- carries a real
    // entity referencing a real prefab so the cross-check actually runs (rather than a fixture
    // with nothing for the parse-and-check step to exercise either way).
    let (code, stdout) = validate("valid_scene_outside_convention_dir");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

#[test]
fn broken_initial_scene_is_not_double_reported() {
    // Regression guard: a malformed scenes/main.scene.ron that's ALSO the project's
    // initial_scene must be reported once, not twice -- discovery must not re-discover (and
    // re-parse-fail) a path the scenes/ glob already attempted, whether or not that attempt
    // succeeded.
    let (code, stdout) = validate("broken_initial_scene_not_double_reported");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    let occurrences = stdout.matches("scenes/main.scene.ron").count();
    assert_eq!(
        occurrences, 1,
        "expected scenes/main.scene.ron to appear exactly once, got {occurrences}:\n{stdout}"
    );
}

#[test]
fn initial_scene_case_variant_is_not_double_parsed() {
    // Regression guard: initial_scene: "Scenes/main.scene.ron" (wrong case) referencing the same
    // real scenes/main.scene.ron the glob already parsed must not ALSO be parsed a second time
    // under the mis-cased spelling -- that would duplicate every one of that scene's cross-file
    // errors. The case mismatch itself is still reported (by the pre-existing path_case_mismatch
    // check), just not compounded by a duplicate parse.
    let (code, stdout) = validate("initial_scene_case_variant_not_double_parsed");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    let occurrences = stdout.matches("missing_prefab_case_variant").count();
    assert_eq!(
        occurrences, 1,
        "expected the missing-prefab error to appear exactly once, got {occurrences}:\n{stdout}"
    );
    assert!(
        stdout.contains("resolves on disk to"),
        "expected the pre-existing path_case_mismatch error to still fire:\n{stdout}"
    );
}

#[test]
fn load_scene_path_traversal_is_rejected() {
    // Regression guard: a LoadScene path containing a `..` segment must never be parsed as a
    // scene of THIS project -- doing so would read and cross-check a file outside project_dir
    // (here, a sibling fixture directory) and attribute its errors to this one.
    let (code, stdout) = validate("load_scene_path_traversal_rejected");
    assert_eq!(code, 0, "expected exit 0 (traversal must not be followed), got {code}:\n{stdout}");
    assert!(
        !stdout.contains("missing_prefab_in_a_different_project_entirely"),
        "expected the sibling fixture's content to never be read or cross-checked:\n{stdout}"
    );
}

#[test]
fn wrong_case_configured_catalog_path_exits_1() {
    // Real file on disk is data/subdir/my_prefabs.ron; prefab_catalog authors "Subdir" (capital
    // S) in .project.ron. Exercises the load_configured_catalog call site specifically, not the
    // action/scene-path sites the other three tests above cover. See the case-sensitive-filesystem
    // caveat on wrong_case_scene_path_exits_1 above — same fallback applies here.
    let (code, stdout) = validate("bad_prefab_catalog_path_case");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        (stdout.contains("resolves on disk to") && stdout.contains("subdir/my_prefabs.ron"))
            || stdout.contains("does not exist on disk"),
        "expected the case-mismatch or missing-path message in output:\n{stdout}"
    );
}

#[test]
fn wrong_case_configured_catalog_path_still_parses_and_checks_downstream() {
    // Regression guard: a case-mismatched (but locally readable) configured catalog path must
    // still be parsed, not just reported and dropped — otherwise every check that depends on the
    // catalog having loaded (here, the scene's typo'd prefab key) silently vanishes until the
    // designer fixes the casing, ambushing them with a fresh wave of unrelated errors afterward.
    let (_, stdout) = validate("bad_prefab_catalog_path_case");
    assert!(
        stdout.contains("typo_prefab_key_not_in_catalog")
            && stdout.contains("not found in prefabs.ron"),
        "expected the scene's missing_prefab error to still fire despite the catalog-path case \
         mismatch:\n{stdout}"
    );
}

#[test]
fn missing_items_path_target_exits_1() {
    let (code, stdout) = validate("bad_items_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("items_path") && stdout.contains("does not exist on disk"),
        "expected a diagnostic for the missing items_path target in output:\n{stdout}"
    );
}

#[test]
fn missing_prefab_catalog_path_exits_1() {
    let (code, stdout) = validate("bad_prefab_catalog_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("prefab_catalog") && stdout.contains("does not exist on disk"),
        "expected a diagnostic for the missing prefab_catalog target in output:\n{stdout}"
    );
}

#[test]
fn missing_asset_catalog_path_exits_1() {
    let (code, stdout) = validate("bad_asset_catalog_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("asset_catalog") && stdout.contains("does not exist on disk"),
        "expected a diagnostic for the missing asset_catalog target in output:\n{stdout}"
    );
}

#[test]
fn missing_stats_path_target_exits_1() {
    let (code, stdout) = validate("bad_stats_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("stats_path") && stdout.contains("does not exist on disk"),
        "expected a diagnostic for the missing stats_path target in output:\n{stdout}"
    );
}

#[test]
fn relocated_prefab_catalog_is_actually_checked_exits_1() {
    // Proves prefab_catalog's configured path is what gets read, not the "prefabs/prefabs.ron"
    // convention path (which doesn't exist at all in this fixture) -- if the relocated catalog
    // were silently skipped instead of loaded, this scene's bad prefab reference would go
    // undetected and the run would incorrectly exit 0.
    let (code, stdout) = validate("relocated_prefab_catalog");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("typo_prefab_key"),
        "expected the missing prefab key from the relocated catalog in output:\n{stdout}"
    );
}

#[test]
fn unset_prefab_catalog_with_convention_file_present_is_clean_without_strict_but_warns_with_strict() {
    // A real .project.ron exists but never sets prefab_catalog, while prefabs/prefabs.ron sits on
    // disk anyway -- validate's convention-path fallback checks it clean (matching every other
    // convention-path check in this file), but --strict should flag the divergence from the
    // runtime, which loads nothing at all for an unset field.
    let (code, _stdout) = validate("strict_unset_prefab_catalog");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}");

    let (strict_code, strict_stdout) = validate_strict("strict_unset_prefab_catalog");
    assert_eq!(strict_code, 1, "expected exit 1 under --strict, got {strict_code}");
    assert!(
        strict_stdout.contains("prefab_catalog") && strict_stdout.contains("prefabs/prefabs.ron"),
        "expected the unset-catalog-path warning in output:\n{strict_stdout}"
    );
}

#[test]
fn missing_merchant_currency_stat_exits_1() {
    let (code, stdout) = validate("bad_merchant_currency_stat");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("silver") && stdout.contains("not found in stats.ron"),
        "expected the missing currency_stat in output:\n{stdout}"
    );
}

#[test]
fn missing_merchant_item_key_exits_1() {
    let (code, stdout) = validate("bad_merchant_item_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("iron_sword") && stdout.contains("not found in items.ron"),
        "expected the missing item_key in output:\n{stdout}"
    );
}

#[test]
fn missing_action_item_key_exits_1() {
    let (code, stdout) = validate("bad_action_item_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    for typo in [
        "typo_add_item",
        "typo_remove_item",
        "typo_transfer_item",
        "typo_buy_item",
    ] {
        assert!(
            stdout.contains(typo) && stdout.contains("not found in items.ron"),
            "expected missing item_key {typo:?} in output:\n{stdout}"
        );
    }
}

#[test]
fn missing_inventory_item_key_exits_1() {
    let (code, stdout) = validate("bad_inventory_item_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("typo_chest_item") && stdout.contains("not found in items.ron"),
        "expected the missing inventory item_key in output:\n{stdout}"
    );
}

#[test]
fn missing_interactable_item_key_exits_1() {
    let (code, stdout) = validate("bad_interactable_item_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("typo_old_key") && stdout.contains("not found in items.ron"),
        "expected the missing interactable requires_item in output:\n{stdout}"
    );
}

#[test]
fn valid_interactable_item_key_exits_0() {
    let (code, stdout) = validate("valid_interactable_item_key");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

#[test]
fn missing_item_currency_stat_exits_1() {
    let (code, stdout) = validate("bad_item_currency_stat");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("currency_stat \"silver\"") && stdout.contains("not found in stats.ron"),
        "expected the missing item currency_stat in output:\n{stdout}"
    );
}

#[test]
fn missing_behavior_file_exits_1() {
    let (code, stdout) = validate("bad_behavior_file");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("ghost.behavior.ron"),
        "expected 'ghost.behavior.ron' in output:\n{stdout}"
    );
}

#[test]
fn behavior_file_with_states_but_no_initial_state_exits_1() {
    // StateMachineAsset::validate() now rejects a behavior file that declares states
    // but has no initial_state. This tests the CLI validation wiring.
    let (code, stdout) = validate("behavior_no_initial_state");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("initial_state must not be empty when states are declared"),
        "expected validation error about empty initial_state in output:\n{stdout}"
    );
}

#[test]
fn project_fsm_with_states_but_no_initial_state_exits_1() {
    // Same validation for the project-level state_machine.ron
    let (code, stdout) = validate("fsm_no_initial_state");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("initial_state must not be empty when states are declared"),
        "expected validation error about empty initial_state in output:\n{stdout}"
    );
}

/// The prefab-catalog loop (behavior/camera_mode/foliage/stat-widget checks) iterates sorted
/// keys, not the `HashMap`'s arbitrary iteration order — otherwise error output would depend on
/// hash-seed-driven ordering instead of being stable across runs. 3 prefabs authored out of
/// alphabetical order, all with a missing `behavior` file, must always be reported in
/// alphabetical key order (`aaa_ghost`, then `mmm_ghost`, then `zzz_ghost`).
#[test]
fn prefab_catalog_errors_are_sorted_by_key_exits_1() {
    let (code, stdout) = validate("sorted_prefab_catalog_errors");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    let aaa = stdout.find("aaa_ghost").expect("expected 'aaa_ghost' in output");
    let mmm = stdout.find("mmm_ghost").expect("expected 'mmm_ghost' in output");
    let zzz = stdout.find("zzz_ghost").expect("expected 'zzz_ghost' in output");
    assert!(
        aaa < mmm && mmm < zzz,
        "expected errors in alphabetical key order (aaa, mmm, zzz), got positions {aaa}, {mmm}, {zzz}:\n{stdout}"
    );
}

#[test]
fn dialogue_parse_error_exits_1() {
    // ironhold_cli validate never parsed dialogues/*.dialogue.ron at all before this fix — a
    // typo'd field (here: jump_to0 instead of jump_to) produced zero diagnostic. Confirms the
    // file is now actually deserialized, not just cross-checked.
    let (code, stdout) = validate("bad_dialogue_parse");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("broken.dialogue.ron"),
        "expected 'broken.dialogue.ron' in output:\n{stdout}"
    );
    assert!(
        stdout.contains("jump_to0"),
        "expected the unexpected field name in output:\n{stdout}"
    );
}

#[test]
fn dialogue_do_actions_missing_effect_key_exits_1() {
    // collect_actions previously skipped dialogue do_actions entirely for cross-file checks.
    // Confirms a dialogue choice's action is now walked the same as a rule's, with the source
    // label correctly pointing at the dialogue file (not silently defaulting to some other path).
    let (code, stdout) = validate("bad_dialogue_action_reference");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("missing_effect"),
        "expected 'missing_effect' in output:\n{stdout}"
    );
    assert!(
        stdout.contains("dialogues/npc.dialogue.ron"),
        "expected the error to be attributed to the dialogue file, not some other source:\n{stdout}"
    );
}

#[test]
fn missing_prefab_dialogue_path_exits_1() {
    // PrefabDef.dialogue had no existence check while its structural twin PrefabDef.behavior
    // did — same silent-failure class this whole feature exists to close.
    let (code, stdout) = validate("bad_dialogue_prefab_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("does_not_exist.dialogue.ron"),
        "expected the missing dialogue path in output:\n{stdout}"
    );
}

#[test]
fn missing_start_dialogue_action_path_exits_1() {
    // Action::StartDialogue.dialogue_path had no existence check while LoadScene/
    // LoadSceneOverlay/PreloadScene/ToggleOverlay did.
    let (code, stdout) = validate("bad_dialogue_action_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("does_not_exist.dialogue.ron"),
        "expected the missing StartDialogue path in output:\n{stdout}"
    );
}

#[test]
fn missing_foliage_leaf_texture_exits_1() {
    let (code, stdout) = validate("bad_foliage_texture");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("nonexistent_leaf"),
        "expected 'nonexistent_leaf' in output:\n{stdout}"
    );
}

#[test]
fn primitive_player_on_terrain_exits_1() {
    let (code, stdout) = validate("primitive_player_on_terrain");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("primitive_player") && stdout.contains("terrain"),
        "expected a primitive-player-on-terrain error in output:\n{stdout}"
    );
}

#[test]
fn label_font_size_zero_exits_1() {
    let (code, stdout) = validate("bad_font_size");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("broken_label") && stdout.contains("font_size"),
        "expected an invalid_font_size error naming the label in output:\n{stdout}"
    );
}

#[test]
fn unparseable_action_bar_key_exits_1() {
    let (code, stdout) = validate("bad_action_bar_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("MouseLeft"),
        "expected the unrecognised key name in output:\n{stdout}"
    );
}

#[test]
fn duplicate_resolved_action_bar_key_exits_1() {
    let (code, stdout) = validate("duplicate_action_bar_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("q") && stdout.contains("KeyQ"),
        "expected both colliding slot keys in output:\n{stdout}"
    );
}

/// Per-player action bars (Phase 2, `per_player_split_screen_targeting.md`) are the first
/// feature to author 2+ `ActionBar`s in one scene — a shared slot key across different bars must
/// be caught too, not just within one bar's own slots (the intent/cooldown pipeline is keyed by
/// slot_key alone, scene-wide).
#[test]
fn cross_bar_duplicate_action_bar_key_exits_1() {
    let (code, stdout) = validate("cross_bar_duplicate_action_bar_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("bar_p1") && stdout.contains("bar_p2"),
        "expected both colliding bar ids in output:\n{stdout}"
    );
}

/// Regression test for the keep-first-on-collision fix (`gamepad_action_bar_slots.md` review,
/// system-architect + debug-detective): with 3+ bars sharing a key, every collision must cite the
/// SAME first-seen bar (`bar_p1`) as its partner, matching the runtime `warn!`'s
/// `seen.get()`-then-insert-only-when-absent behavior — not the immediately-preceding bar, which
/// is what an overwrite-on-insert implementation would report for the 3rd collision.
#[test]
fn cross_bar_duplicate_action_bar_key_three_way_keeps_first_exits_1() {
    let (code, stdout) = validate("cross_bar_duplicate_action_bar_key_three_way");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("ActionBar \"bar_p1\" slot \"KeyQ\" and ActionBar \"bar_p2\" slot \"KeyQ\""),
        "expected bar_p2's collision to cite first-seen bar_p1 in output:\n{stdout}"
    );
    assert!(
        stdout.contains("ActionBar \"bar_p1\" slot \"KeyQ\" and ActionBar \"bar_p3\" slot \"KeyQ\""),
        "expected bar_p3's collision to ALSO cite first-seen bar_p1 (not bar_p2) in output:\n{stdout}"
    );
    assert!(
        !stdout.contains("ActionBar \"bar_p2\" slot \"KeyQ\" and ActionBar \"bar_p3\""),
        "bar_p3's collision must not cite bar_p2 -- that would be the old overwrite-on-insert bug:\n{stdout}"
    );
}

/// `gamepad_action_bar_slots.md`: an unrecognised `gamepad_key` name is a distinct check from the
/// keyboard `key` check above — same shape, different field.
#[test]
fn unparseable_action_bar_gamepad_key_exits_1() {
    let (code, stdout) = validate("bad_action_bar_gamepad_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("NotAButton"),
        "expected the unrecognised gamepad_key name in output:\n{stdout}"
    );
}

/// `gamepad_action_bar_slots.md`: the same player binding 2+ slots to the same gamepad button is
/// a same-player double-fire risk — a different failure mode than the keyboard cross-bar check
/// (the intent/cooldown pipeline is never keyed by `gamepad_key`), so it gets its own check.
#[test]
fn same_player_gamepad_duplicate_key_exits_1() {
    let (code, stdout) = validate("same_player_gamepad_duplicate_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("bar_p0_a") && stdout.contains("bar_p0_b"),
        "expected both colliding bar ids in output:\n{stdout}"
    );
}

/// Two *different* players' bars both binding `gamepad_key: "South"` must NOT be flagged — each
/// player has their own physical pad, so this isn't a real collision (unlike the keyboard case,
/// which is genuinely shared hardware).
#[test]
fn gamepad_action_bar_different_players_share_button_exits_0() {
    let (code, stdout) = validate("gamepad_action_bar_different_players_share_button");
    assert_eq!(code, 0, "expected exit 0 (no false collision), got {code}:\n{stdout}");
}

/// An omitted `seat:` and an explicit `seat: "p1"` both mean "the primary player" —
/// the same normalization the runtime's `owns_slot` uses. Two bars sharing a
/// `gamepad_key` this way must collide exactly like two bars both writing `seat: "p1"`
/// would.
#[test]
fn gamepad_action_bar_omitted_owner_matches_explicit_zero_exits_1() {
    let (code, stdout) = validate("gamepad_action_bar_omitted_owner_matches_explicit_zero");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("bar_omitted") && stdout.contains("bar_explicit_zero"),
        "expected both colliding bar ids in output:\n{stdout}"
    );
}

/// A `gamepad_key`-bound slot for a seat that writes `gamepad: None` in `seat_inputs` is silently inert at runtime (a keyboard-only seat reads no
/// controller): this cross-file check is the one diagnostic for it. (This check was `gamepad_key_without_gamepad_index`, when the controller was
/// written on the prefab.)
#[test]
fn gamepad_key_on_a_keyboard_seat_exits_1() {
    let (code, stdout) = validate("gamepad_key_on_keyboard_seat");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(
        stdout.contains("gamepad_key_on_keyboard_seat") && stdout.contains("skill_bar") && stdout.contains("seat p1 writes gamepad: None"),
        "expected the bar id and the seat in output:
{stdout}"
    );
}

/// The same bar on a seat that reads a controller (the default) is fine.
#[test]
fn gamepad_key_on_a_pad_seat_exits_0() {
    let (code, stdout) = validate("gamepad_key_on_pad_seat");
    assert_eq!(code, 0, "expected exit 0, got {code}:
{stdout}");
}

/// Two seats of one scene on one controller (both write `gamepad: 1`) are a hard error: one physical controller would drive both characters.
#[test]
fn duplicate_gamepad_same_scene_exits_1() {
    let (code, stdout) = validate("duplicate_gamepad_same_scene");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(
        stdout.contains("duplicate_gamepad")
            && stdout.contains("seats p1 and p2 both use controller 1 (p1 writes gamepad: 1, p2 writes gamepad: 1)")
            && stdout.contains("write gamepad: None on p1 if p1 plays on the keyboard, or give p2 another number"),
        "expected the two seats and the fix in output:
{stdout}"
    );
}

/// Keep-first-on-collision: three seats on controller 1 are all cited against the SAME first-seen seat (p1).
#[test]
fn duplicate_gamepad_three_way_keeps_first_exits_1() {
    let (code, stdout) = validate("duplicate_gamepad_three_way");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(stdout.contains("seats p1 and p2 both use controller 1"), "{stdout}");
    assert!(stdout.contains("seats p1 and p3 both use controller 1"), "p3 cites first-seen p1, not p2:
{stdout}");
    assert!(!stdout.contains("seats p2 and p3 both use controller 1"), "{stdout}");
}

/// A join-only seat ignores its `gamepad:` (a joiner binds the pad that pressed join), so a shared number there is no `duplicate_gamepad`; it is a
/// `--strict` warning instead (`gamepad_on_join_only_seat`).
#[test]
fn a_gamepad_on_a_join_only_seat_is_a_strict_warning_not_a_duplicate() {
    let (code, stdout) = validate("gamepad_on_join_only_seat");
    assert_eq!(code, 0, "a join-only seat is left out of duplicate_gamepad:
{stdout}");
    let (code, stdout) = validate_strict("gamepad_on_join_only_seat");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("gamepad_on_join_only_seat") && stdout.contains("seat p2 only fills by joining") && stdout.contains("gamepad: 1"), "{stdout}");
}

// ── S1b-1b: the keys and controller of each seat (`seat_inputs:` in the project file) ─────────────────────────────────────

/// `seat_unconfigured` (error): seat p2 is placed but the project has no entry for it. The passing twin writes both entries.
#[test]
fn a_placed_seat_without_a_seat_inputs_entry_is_an_error() {
    let (code, stdout) = validate("seat_unconfigured");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("seat_unconfigured")
            && stdout.contains("seat p2 is used in scene \"main\" (entity player_02) but has no entry in seat_inputs: of seat_unconfigured.project.ron")
            && stdout.contains("it would get the default keys, the same as seat p1")
            && stdout.contains("Add (seat: \"p2\", forward: .., run: .., target_next: ..) to seat_inputs."),
        "{stdout}"
    );
    let (code, stdout) = validate_strict("seat_inputs_two_seats_valid");
    assert_eq!(code, 0, "both seats configured, distinct keys:\n{stdout}");
}

/// p1 without an entry is silent (a single-player project writes nothing).
#[test]
fn seat_p1_without_an_entry_is_not_an_error() {
    let (code, stdout) = validate_strict("controls_on_player_valid");
    assert_eq!(code, 0, "{stdout}");
}

/// `seats_share_key` (error): p2 writes only its movement keys, so `run`, `jump` and `target_next` are the same defaults as p1's.
#[test]
fn two_seats_on_the_same_default_key_are_an_error() {
    let (code, stdout) = validate("seats_share_key");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("seats_share_key")
            && stdout.contains("seats p1 and p2 both use ShiftLeft for run in scene \"main\" (neither writes run, so both use the default)")
            && stdout.contains("Write run: \"..\" with another key in the seat_inputs entry of seat p2."),
        "{stdout}"
    );
    assert!(stdout.contains("both use Space for jump") && stdout.contains("both use Tab for target_next"), "{stdout}");
    // `interact` is shared on purpose (one shared interact key), and the arrow keys p2 wrote are not reported.
    assert!(!stdout.contains("for interact") && !stdout.contains("ArrowUp"), "{stdout}");
}

/// A seat that is already `seat_unconfigured` is not also reported as `seats_share_key` (the defaults it would get are the same as p1's by definition).
#[test]
fn an_unconfigured_seat_is_not_also_a_shared_key() {
    let (code, stdout) = validate("seat_unconfigured_not_also_share_key");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("seat_unconfigured") && !stdout.contains("seats_share_key"), "{stdout}");
}

/// `unused_seat_inputs` (strict): an entry for a seat nobody fills.
#[test]
fn an_entry_for_a_seat_nobody_fills_is_a_strict_warning() {
    let (code, stdout) = validate("unused_seat_inputs");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("unused_seat_inputs");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("unused_seat_inputs") && stdout.contains("an entry for seat p3"), "{stdout}");
}

/// `gamepad:` above the number of seats (strict): probably a typo.
#[test]
fn a_gamepad_number_above_the_seat_count_is_a_strict_warning() {
    let (code, stdout) = validate("gamepad_number_above_seats");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("gamepad_number_above_seats");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("gamepad_number_above_seats") && stdout.contains("gamepad: 5 is above the number of seats (4)"), "{stdout}");
}

/// `join_key_collides_with_seat` (strict): the key whose trigger runs JoinPlayer is also a key of a joining seat. The passing twin moves the seat's key.
#[test]
fn the_join_key_colliding_with_a_joining_seats_key_is_a_strict_warning() {
    let (code, stdout) = validate_strict("join_key_collides_with_seat");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("join_key_collides_with_seat")
            && stdout.contains("key KeyJ runs JoinPlayer in scene \"main\" and is also a key of seat p3 (left)")
            && stdout.contains("pressing it moves p3's player and joins again"),
        "{stdout}"
    );
    assert!(!stdout.contains("movement_key_slot_collision"), "excluded from the generic collision check:\n{stdout}");
    for clean in ["join_key_free_of_seats", "join_only_seat_valid"] {
        let (code, stdout) = validate_strict(clean);
        assert_eq!(code, 0, "{clean}:\n{stdout}");
    }
}

/// `components.controls` / `target_range` on a prefab that is not a player (strict); on a player they are fine.
#[test]
fn controls_on_a_prop_is_a_strict_warning() {
    let (code, stdout) = validate_strict("controls_on_non_player");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("controls_on_non_player") || stdout.contains("only mean something on a player"), "{stdout}");
    let (code, stdout) = validate_strict("controls_on_player_valid");
    assert_eq!(code, 0, "{stdout}");
}

/// `gamepad: 0`, a second entry for one seat and a removed field inside an entry are parse errors, each with its text or hint.
#[test]
fn seat_inputs_parse_errors_carry_their_text_and_hint() {
    let (code, stdout) = validate("seat_inputs_gamepad_zero");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("controllers count from 1: write gamepad: 1 for the first controller, or None for keyboard only"), "{stdout}");
    let (code, stdout) = validate("seat_inputs_duplicate_entry");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("seat p2 has two entries in seat_inputs; keep one entry per seat"), "{stdout}");
    let (code, stdout) = validate("seat_inputs_removed_fields");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("Unexpected field named `controls`") && stdout.contains("write components.controls on the prefab"), "{stdout}");
}

// ── input_strafe_bindings.md: `InputMap` key diagnostics ─────────────────────────────────────

/// An unrecognised key name in a `seat_inputs:` entry is silently unbound at runtime, so it is a
/// hard error (the sibling of `bad_action_bar_key` for slot keys).
#[test]
fn unrecognised_input_map_key_exits_1() {
    let (code, stdout) = validate("bad_input_map_key");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(
        stdout.contains("KeyWW") && stdout.contains("seat p1") && stdout.contains("forward"),
        "expected the bad key name and field in output:
{stdout}"
    );
}

/// `None` unbinds and `strafe_left`/`strafe_right` are valid fields: a clean project, exit 0, with
/// no strict warnings either (A/D moved to the strafe fields, turn keys unbound).
#[test]
fn none_unbind_and_strafe_keys_are_clean_even_strict() {
    let (code, stdout) = validate_strict("clean_input_map_none_unbind");
    assert_eq!(code, 0, "expected exit 0, got {code}:
{stdout}");
}

/// `--strict`: `left`/`strafe_left` on one key (turn and strafe at once), an empty-string binding,
/// and a movement key that is also an action-bar slot key (`KeyE`) in a scene using that player.
#[test]
fn strict_input_map_binding_warnings() {
    let (code, stdout) = validate_strict("strict_input_map_bindings");
    assert_eq!(code, 1, "expected exit 1 (strict warnings), got {code}:
{stdout}");
    assert!(
        stdout.contains("seat p1: left and strafe_left are both bound"),
        "expected the duplicate left/strafe_left warning:
{stdout}"
    );
    assert!(
        stdout.contains("seat p1: jump is an empty string"),
        "expected the empty-string binding warning:
{stdout}"
    );
    assert!(
        stdout.contains("strafe_right") && stdout.contains("ActionBar \"skill_bar\" slot \"KeyE\""),
        "expected the movement-key/slot-key collision warning:
{stdout}"
    );
    // Not an error: the plain (non-strict) run of the same project passes.
    let (plain_code, plain_out) = validate("strict_input_map_bindings");
    assert_eq!(plain_code, 0, "non-strict run must stay clean, got {plain_code}:
{plain_out}");
}

// ── first_person_starter.md: control schemes ─────────────────────────────────────────────────

fn query_bindings(fixture_name: &str, json: bool) -> (i32, String) {
    let mut cmd = ironhold();
    if json {
        cmd.arg("--json");
    }
    let out = cmd
        .args(["query", "bindings"])
        .arg(fixture(fixture_name))
        .output()
        .unwrap_or_else(|e| panic!("failed to run ironhold: {e}"));
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `controls: FirstPerson` on a prefab with no first-person camera is almost certainly a mistake:
/// a `--strict` warning, not an error (the plain run passes).
#[test]
fn strict_controls_first_person_without_a_first_person_camera_warns() {
    let (code, stdout) = validate_strict("strict_controls_camera_mismatch");
    assert_eq!(code, 1, "expected exit 1 (strict warning), got {code}:\n{stdout}");
    assert!(
        stdout.contains("components.controls is FirstPerson but its camera_mode is not"),
        "expected the controls/camera mismatch warning:\n{stdout}"
    );
    let (plain_code, plain_out) = validate("strict_controls_camera_mismatch");
    assert_eq!(plain_code, 0, "the plain run must stay clean, got {plain_code}:\n{plain_out}");
}

/// A first-person scheme with a first-person camera (capture_cursor / hide_own_body set), an
/// authored strafe key and an authored run mode is clean even under `--strict`.
#[test]
fn clean_first_person_controls_pass_strict() {
    let (code, stdout) = validate_strict("clean_controls_first_person");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// `query bindings` lists each seat's effective bindings (per control scheme the player prefabs use) with their source.
#[test]
fn query_bindings_shows_each_effective_binding_and_where_it_came_from() {
    let (code, stdout) = query_bindings("clean_controls_first_person", false);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("seat p1") && stdout.contains("controls: FirstPerson") && stdout.contains("used by test_player"), "{stdout}");
    let line = |field: &str| {
        stdout
            .lines()
            .find(|l| l.trim_start().starts_with(field))
            .unwrap_or_else(|| panic!("no {field} row:\n{stdout}"))
            .to_string()
    };
    assert!(line("strafe_left").contains("KeyA") && line("strafe_left").contains("scheme:FirstPerson"), "{}", line("strafe_left"));
    assert!(line("strafe_right").contains("KeyE") && line("strafe_right").contains("authored"), "{}", line("strafe_right"));
    assert!(line("left ").contains("(unbound)") && line("left ").contains("scheme:FirstPerson"), "{}", line("left "));
    assert!(line("forward").contains("KeyW") && line("forward").contains("default"), "{}", line("forward"));
    assert!(line("run_mode").contains("Toggle") && line("run_mode").contains("authored"), "{}", line("run_mode"));
    assert!(line("controller").contains('1') && line("controller").contains("default"), "{}", line("controller"));
}

#[test]
fn query_bindings_json_has_one_entry_per_seat_and_scheme() {
    let (code, stdout) = query_bindings("clean_controls_first_person", true);
    assert_eq!(code, 0, "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    let arr = v.as_array().expect("an array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["seat"], "p1");
    assert_eq!(arr[0]["prefabs"], serde_json::json!(["test_player"]));
    assert_eq!(arr[0]["controls"], "FirstPerson");
    assert!(arr[0]["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b["field"] == "strafe_left" && b["source"] == "scheme:FirstPerson"));
}

// ── first_person_starter.md v2: mouse_button slots and aim_target ────────────────────────────

#[test]
fn unrecognised_mouse_button_exits_1() {
    let (code, stdout) = validate("bad_mouse_button");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("Primary") && stdout.contains("mouse_button"), "{stdout}");
}

#[test]
fn two_slots_on_one_mouse_button_exit_1() {
    let (code, stdout) = validate("duplicate_mouse_button");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("2+ ActionBar slots on mouse button"), "{stdout}");
}

/// A mouse slot without a capturing first-person player never fires; the default `strafe_mouse_button: "Left"`
/// would also strafe on the click; an `aim_target` with nothing targetable has nothing to aim at.
#[test]
fn strict_aim_and_mouse_wiring_warnings() {
    let (code, stdout) = validate_strict("strict_aim_mouse_wiring");
    assert_eq!(code, 1, "expected exit 1 (strict warnings), got {code}:\n{stdout}");
    assert!(stdout.contains("only fires while the mouse is captured"), "{stdout}");
    assert!(stdout.contains("is also a player's `strafe_mouse_button`"), "{stdout}");
    assert!(stdout.contains("has nothing to aim at"), "{stdout}");
    let (plain, plain_out) = validate("strict_aim_mouse_wiring");
    assert_eq!(plain, 0, "the plain run stays clean, got {plain}:\n{plain_out}");
}

#[test]
fn clean_aim_and_mouse_wiring_pass_strict() {
    let (code, stdout) = validate_strict("clean_aim_mouse_wiring");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// An action-bar slot's `do_actions` are real actions: a sound or effect used only there is used, not an orphan
/// (before this fix `--strict` reported them as "defined but never used").
#[test]
fn strict_counts_action_bar_slot_actions_as_uses() {
    let (code, stdout) = validate_strict("strict_slot_actions_count_as_use");
    assert_eq!(code, 0, "a slot-only sound/effect must not be reported unused, got {code}:
{stdout}");
}

/// `aim_target.radius_deg` outside (0, 90) or `range <= 0` makes the crosshair never target anything.
#[test]
fn invalid_aim_target_exits_1() {
    let (code, stdout) = validate("invalid_aim_target");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("aim_target.radius_deg"), "{stdout}");
    assert!(stdout.contains("aim_target.range"), "{stdout}");
}

/// `Action::Spawn` of a model-less primitive prefab is skipped at runtime, so it is an error.
#[test]
fn spawn_of_primitive_prefab_exits_1() {
    let (code, stdout) = validate("spawn_primitive_prefab");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("kind: Primitive") && stdout.contains("crate"), "{stdout}");
}

// ── Lobbies (backend v3a-1) ───────────────────────────────────────────────────

#[test]
fn lobby_actions_outside_the_range_or_the_declared_names_exit_1() {
    let (code, out) = validate("bad_lobby_actions");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("JoinLobby(row: 11): row must be 1-10"), "{out}");
    assert!(out.contains("CreateLobby(max_players: 1): must be 2-8 players"), "{out}");
    assert!(out.contains("\"Other room\") is not in lobby_names"), "{out}");
    assert!(!out.contains("ListLobbies"), "a valid ListLobbies is not reported: {out}");
}

#[test]
fn lobby_vocabulary_typos_are_strict_warnings_not_errors() {
    let (code, out) = validate("lobby_vocabulary_typos");
    assert_eq!(code, 0, "without --strict the typos are not errors: {out}");
    let (code, out) = validate_strict("lobby_vocabulary_typos");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("the event \"lobby.joind\", which the engine never emits"), "{out}");
    assert!(out.contains("\"lobby.11.name\", but the list shows at most 10 rows"), "{out}");
    assert!(out.contains("\"lobby.current.nmae\", but the engine never writes it"), "{out}");
    assert!(!out.contains("lobby.join_failed:full") && !out.contains("\"lobby.1.name\""), "names the engine does produce must not be reported: {out}");
}

// ── Item `use:` (item system S3) ─────────────────────────────────────────────────

/// `UseItem` on an item with no `use:` block can only ever fail at runtime: reported, while `UseItem` on a usable item is fine.
#[test]
fn use_item_on_an_item_without_a_use_block_exits_1() {
    let (code, stdout) = validate("bad_use_item_without_use_block");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(
        stdout.contains("iron_sword") && stdout.contains("no `use:` block"),
        "expected the item without a use: block in output:\n{stdout}"
    );
    assert!(
        !stdout.contains("\"health_potion\"): the item has no"),
        "a usable item must not be reported:\n{stdout}"
    );
}

/// A `UseItem` inside an item's own `use:` could loop forever in one frame; `{target}` is unavailable there. A fine potion is clean.
#[test]
fn item_use_loop_and_target_token_exit_1() {
    let (code, stdout) = validate("bad_item_use_loop_and_target");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(
        stdout.contains("looping_potion") && stdout.contains("UseItem") && stdout.contains("loop forever"),
        "expected the looping item reported:\n{stdout}"
    );
    assert!(
        stdout.contains("targeting_potion") && stdout.contains("{target}"),
        "expected the {{target}} use reported:\n{stdout}"
    );
    assert!(!stdout.contains("fine_potion"), "the valid potion must not be reported:\n{stdout}");
}

/// A rule overriding the built-in inventory click (`use_item:{key}`) is reachable (the panel's slots emit it), so it is not an
/// orphan under `--strict`, and the whole fixture validates clean.
#[test]
fn use_item_override_rule_is_not_an_orphan_strict_exits_0() {
    let (code, stdout) = validate_strict("valid_use_item_override_no_orphan");
    assert_eq!(code, 0, "expected exit 0 under --strict, got {code}:\n{stdout}");
}

/// An authored Button/key bound to a default-backed trigger (`use_item:{key}`, `buy_item:{key}`) works with no rule: the engine
/// runs the built-in action, so it is not an `unreachable_trigger`.
#[test]
fn authored_buttons_with_default_backed_triggers_exit_0() {
    let (code, stdout) = validate("valid_authored_panel_event_buttons");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// ...except `use_item:{key}` for an item with no `use:` block: the built-in does nothing for it, so the button is dead.
#[test]
fn authored_use_item_button_for_an_item_without_use_exits_1() {
    let (code, stdout) = validate("bad_authored_use_item_without_use_block");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("use_item:iron_sword") && stdout.contains("will do nothing"), "{stdout}");
}

/// An item verb in `use:` that addresses the bag as `{self}` is an error: `{self}` becomes the player's spawn id, which names no
/// inventory (the bag is the literal "player").
#[test]
fn item_use_self_bag_address_exits_1() {
    let (code, stdout) = validate("bad_item_use_loop_and_target");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(
        stdout.contains("bow") && stdout.contains("addresses the bag as `{self}`"),
        "expected the {{self}} bag address reported:\n{stdout}"
    );
}

/// --strict: `item.used:x -> UseItem(x)` reuses the item every frame, and a `buy_item:` click bound in a transition does not stop
/// the built-in (a click runs both).
#[test]
fn item_event_rule_warnings_strict_exit_1() {
    let (code, stdout) = validate_strict("warn_item_event_rules");
    assert_eq!(code, 1, "expected exit 1 under --strict, got {code}:\n{stdout}");
    assert!(stdout.contains("UseItem(\"horn\")") && stdout.contains("every frame"), "{stdout}");
    assert!(stdout.contains("transition") && stdout.contains("buy_item:iron_sword"), "{stdout}");
}

/// Item system S2b: a panel with fewer cells than the bag hides items. Reported as an error that names the panel, both sizes
/// and the fix; the panel here is nested in a Group and the bag size is the default (20).
#[test]
fn inventory_panel_smaller_than_the_bag_exits_1() {
    let (code, stdout) = validate("bad_inventory_panel_smaller_than_bag");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("inventory_panel_smaller_than_bag"), "{stdout}");
    assert!(stdout.contains("bag_panel") && stdout.contains("3 x 4 = 12") && stdout.contains("holds 20") && stdout.contains("(max_slots: 12)"), "{stdout}");
    assert!(stdout.contains("player_inventory"), "the message names the fix: {stdout}");
}

/// A `max_slots` outside 1..=256 is a validate error (the runtime only clamps it and logs).
#[test]
fn player_inventory_max_slots_out_of_range_exits_1() {
    let (code, stdout) = validate("bad_player_inventory_out_of_range");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("player_inventory.max_slots"), "{stdout}");
}

/// A panel with more cells than the bag is allowed (faded "locked" cells): clean normally, a warning under --strict.
#[test]
fn inventory_panel_larger_than_the_bag_is_a_strict_warning_only() {
    let (code, stdout) = validate("warn_inventory_panel_larger_than_bag");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");
    let (code, stdout) = validate_strict("warn_inventory_panel_larger_than_bag");
    assert_eq!(code, 1, "expected exit 1 under --strict, got {code}:\n{stdout}");
    assert!(stdout.contains("inventory_panel_larger_than_bag") && stdout.contains("8 cells will show faded") && stdout.contains("max_slots: 20"), "{stdout}");
}

#[test]
fn inventory_panel_matching_the_bag_is_clean_under_strict() {
    let (code, stdout) = validate_strict("valid_inventory_panel_matches_bag");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// A typo in `player_inventory` makes the project config fail to parse: the real bag size is unknown, so the panel-vs-bag check must
/// stay quiet instead of reporting against a made-up default (the parse error is the one to fix).
#[test]
fn a_project_config_typo_does_not_also_report_the_panel_vs_bag_error() {
    let (code, stdout) = validate("bad_player_inventory_typo_with_small_panel");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(stdout.contains("max_slot"), "the parse error names the typo: {stdout}");
    assert!(!stdout.contains("inventory_panel_smaller_than_bag"), "no made-up bag size: {stdout}");
}

// ── Selling and destroying (item system S4) ─────────────────────────────────────

/// `SellItem`/`DestroyItem` naming an item that is not in items.ron, and `count: 0` without `all: true` (always refused), are errors.
#[test]
fn sell_and_destroy_actions_with_a_bad_item_or_zero_count_exit_1() {
    let (code, stdout) = validate("bad_sell_destroy_actions");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("nonsense") && stdout.contains("not found in items.ron"), "{stdout}");
    assert!(stdout.contains("DestroyItem(\"iron_sword\")") && stdout.contains("count: 0"), "{stdout}");
    // `count: 0, all: true` is fine: only the DestroyItem is a zero-count error, the SellItem with `all: true` is not.
    assert_eq!(stdout.matches("always refused").count(), 1, "count 0 with all: true is allowed: {stdout}");
}

/// --strict: a sell price on a currency item, SellItem on an item no merchant buys, DestroyItem on a key item, a `requires_item`
/// key the player can sell or destroy, and a merchant that pays more than it charges. Not reported without --strict.
#[test]
fn sell_and_destroy_hygiene_warnings_are_strict_only() {
    let (code, stdout) = validate("warn_sell_destroy_strict");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");
    let (code, stdout) = validate_strict("warn_sell_destroy_strict");
    assert_eq!(code, 1, "expected exit 1 under --strict, got {code}:\n{stdout}");
    for fragment in [
        "`sell_price` on a currency item", "no merchant in this project buys it", "is `destroyable: false`, so it is always refused",
        "can be destroyed by the player", "can be sold to a merchant", "buying and selling it back makes gold",
        "item \"ring\": merchant on prefab \"jeweller\" pays 70 for it but merchant on prefab \"pedlar\" sells it for 30",
    ] {
        assert!(stdout.contains(fragment), "expected {fragment:?} in output:
{stdout}");
    }
}

/// Rules that override the three bag-menu events are reachable (not orphans), authored buttons with those triggers need no rule,
/// a key item with no price that is `destroyable: false` is clean, and a merchant `sell_price: 0` does not trip the exploit check.
#[test]
fn sell_and_destroy_overrides_and_buttons_are_clean_under_strict() {
    let (code, stdout) = validate_strict("valid_sell_destroy_overrides");
    assert_eq!(code, 0, "expected exit 0 under --strict, got {code}:\n{stdout}");
}

// -- Action bar item slots (item system S5) --------------------------------------

/// `item:` next to `do_actions`, an unknown item and an item with no `use:` block are errors; the good potion slot is not reported.
#[test]
fn bad_action_bar_item_slots_exit_1() {
    let (code, stdout) = validate("bad_action_slot_item");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(stdout.contains("has both item: and do_actions") && stdout.contains("\"6\""), "{stdout}");
    assert!(stdout.contains("nonsense") && stdout.contains("not found in items.ron"), "{stdout}");
    assert!(stdout.contains("iron_sword") && stdout.contains("no `use:` block"), "{stdout}");
}

/// --strict: a currency item on a slot, no icon source (no InventoryPanel, no own `icon:`) and a player-2 bar. Clean without --strict.
#[test]
fn action_bar_item_slot_hygiene_warnings_are_strict_only() {
    let (code, stdout) = validate("warn_action_slot_item_strict");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:
{stdout}");
    let (code, stdout) = validate_strict("warn_action_slot_item_strict");
    assert_eq!(code, 1, "expected exit 1 under --strict, got {code}:
{stdout}");
    for fragment in ["is a currency item", "takes its icon from the scene's InventoryPanel", "always acts on p1"] {
        assert!(stdout.contains(fragment), "expected {fragment:?} in output:
{stdout}");
    }
}

/// A well-formed item slot (and one with its own icon) is clean under --strict, including a rule on `action_bar.no_item:6`.
#[test]
fn well_formed_action_bar_item_slots_are_clean_under_strict() {
    let (code, stdout) = validate_strict("valid_action_slot_item");
    assert_eq!(code, 0, "expected exit 0 under --strict, got {code}:
{stdout}");
}

// -- Assignable action bar slots (item system S6) ---------------------------------

/// An assignable slot with `do_actions` or its own `icon:`, two bars of one scene sharing an id, and AssignBarSlot / ClearBarSlot naming an unknown slot,
/// an item with no `use:` block, an unknown item or an unknown bar are errors.
#[test]
fn bad_assignable_slots_exit_1() {
    let (code, stdout) = validate("bad_assignable_slots");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(stdout.contains("is assignable and has do_actions") && stdout.contains("\"6\""), "{stdout}");
    assert!(stdout.contains("is assignable and has its own icon:") && stdout.contains("\"8\""), "{stdout}");
    assert!(stdout.contains("share the id") && stdout.contains("\"main\""), "{stdout}");
    assert!(stdout.contains("slot: \"9\"") && stdout.contains("no scene has an assignable slot"), "{stdout}");
    assert!(stdout.contains("bar: \"nope\"") && stdout.contains("ClearBarSlot"), "{stdout}");
    assert!(stdout.contains("iron_sword") && stdout.contains("no `use:` block"), "{stdout}");
    assert!(stdout.contains("nonsense") && stdout.contains("not found in items.ron"), "{stdout}");
}

/// --strict: an assignable slot in a project with no InventoryPanel, and one on a player-2 bar. Clean without --strict.
#[test]
fn assignable_slot_hygiene_warnings_are_strict_only() {
    let (code, stdout) = validate("warn_assignable_slots_strict");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:
{stdout}");
    let (code, stdout) = validate_strict("warn_assignable_slots_strict");
    assert_eq!(code, 1, "expected exit 1 under --strict, got {code}:
{stdout}");
    for fragment in ["no scene of this project has an InventoryPanel", "always acts on p1"] {
        assert!(stdout.contains(fragment), "expected {fragment:?} in output:
{stdout}");
    }
}

/// A well-formed assignable bar is clean under --strict: rules on assign_slot:/clear_slot: are reachable (not orphans), AssignBarSlot names a real slot.
#[test]
fn well_formed_assignable_slots_are_clean_under_strict() {
    let (code, stdout) = validate_strict("valid_assignable_slots");
    assert_eq!(code, 0, "expected exit 0 under --strict, got {code}:
{stdout}");
}

/// --strict: a bag that is always on screen (`initially_hidden: false`) is always edit mode, so a click on an assignable slot only ever picks its item up.
#[test]
fn an_always_open_bag_with_assignable_slots_is_a_strict_warning() {
    let (code, stdout) = validate("warn_assignable_slot_bag_always_open");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:
{stdout}");
    let (code, stdout) = validate_strict("warn_assignable_slot_bag_always_open");
    assert_eq!(code, 1, "expected exit 1 under --strict, got {code}:
{stdout}");
    assert!(stdout.contains("always on screen") && stdout.contains("picks its item up"), "{stdout}");
}

// ── Sub-step timers (fixed-tick plan, Phase 1) ──────────────

/// A `delay_secs` or `cooldown_secs` above 0 and below one simulation step (1/64 s) is rounded up to one step: a `--strict`-only note, since
/// it still works. `0.0` and ordinary values stay quiet.
#[test]
fn sub_step_timers_without_strict_exit_0() {
    let (code, _) = validate("sub_step_timers");
    assert_eq!(code, 0, "a sub-step timer is only a --strict note");
}

#[test]
fn sub_step_timers_strict_flags_the_short_delay_and_the_short_cooldown_only() {
    let (code, stdout) = validate_strict("sub_step_timers");
    assert_eq!(code, 1, "expected exit 1 under --strict, got {code}:\n{stdout}");
    assert_eq!(stdout.matches("shorter than one simulation step").count(), 2, "exactly the delayed event and the slot cooldown:
{stdout}");
    assert!(stdout.contains("too.soon") && stdout.contains("0.005"), "the 0.005 s delayed event must be named:\n{stdout}");
    assert!(stdout.contains("cooldown_secs 0.005"), "the 0.005 s slot cooldown must be named:\n{stdout}");
    assert!(!stdout.contains("fine.delay"), "a 0.5 s delay must not be flagged:\n{stdout}");
    assert!(!stdout.contains("next.step"), "a 0.0 delay means \"next step\" and must not be flagged:\n{stdout}");
    assert!(!stdout.contains("cooldown_secs 2"), "a 2 s cooldown must not be flagged:\n{stdout}");
}

// ── screen_layout (camera_layout_to_scene.md, S1b-2) ──────────────────────────

#[test]
fn removed_split_sibling_in_prefab_shows_the_hint() {
    let (code, stdout) = validate("removed_split_sibling");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("Unexpected field named `split`"), "{stdout}");
    assert!(stdout.contains(REMOVED_HINT) && stdout.contains(REMOVED_HINT_DOCS), "{stdout}");
}

#[test]
fn removed_party_in_legacy_camera_shows_the_hint() {
    let (code, stdout) = validate("removed_party_camera_nested");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("Unexpected field named `party`"), "{stdout}");
    assert!(stdout.contains(REMOVED_HINT), "{stdout}");
}

#[test]
fn removed_split_in_camera_mode_orbit_shows_the_hint() {
    let (code, stdout) = validate("removed_split_in_camera_mode");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains(REMOVED_HINT), "{stdout}");
}

#[test]
fn two_players_without_screen_layout_exits_1() {
    let (code, stdout) = validate("missing_screen_layout");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
        assert!(stdout.contains("has 2 players but no screen_layout"), "{stdout}");
    assert!(stdout.contains("Single (one camera on purpose)"), "the message names all three forms:\n{stdout}");
}

#[test]
fn valid_screen_layouts_exit_0_even_strict() {
    // Split, Shared, Single on two players, no layout on one player, and a Grid scene with a hot-join entry.
    let (code, stdout) = validate("screen_layout_valid");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
    let (_, strict) = validate_strict("screen_layout_valid");
    assert!(
        !strict.contains("screen_layout:") && !strict.contains("players"),
        "no screen_layout diagnostic expected under --strict:\n{strict}"
    );
}

#[test]
fn join_prefab_keys_without_grid_layout_exits_1() {
    let (code, stdout) = validate("bad_join_prefab_keys_without_grid");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("no `screen_layout: Split(orientation: Grid, ..)`"), "{stdout}");
}

#[test]
fn grid_with_dynamic_exits_1() {
    let (code, stdout) = validate("bad_grid_with_dynamic");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("dynamic split is always a 2-way"), "{stdout}");
}

#[test]
fn split_layout_on_one_player_warns_only_under_strict() {
    let (code, stdout) = validate("screen_layout_one_player_strict");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");
    let (code, stdout) = validate_strict("screen_layout_one_player_strict");
    assert_eq!(code, 1, "expected exit 1 with --strict, got {code}:\n{stdout}");
    assert!(stdout.contains("`screen_layout: Split(..)` but fewer than 2 players"), "{stdout}");
}

#[test]
fn screen_layout_typos_are_scene_parse_errors() {
    // A misspelled field, a newtype-style `Split((..))`, an unknown variant and an unknown `Shared` field all fail the
    // scene parse; none is silently replaced by a default.
    let (code, out) = validate("bad_screen_layout_typo");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("orientaton"), "names the typo'd field:\n{out}");
    assert!(out.contains("orientation"), "lists the valid fields:\n{out}");
    let (code, out) = validate("bad_screen_layout_newtype");
    assert_eq!(code, 1, "{out}");
    let (code, out) = validate("bad_screen_layout_unknown_variant");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Split") && out.contains("Shared") && out.contains("Single"), "lists the variants:\n{out}");
    let (code, out) = validate("bad_screen_layout_shared_unknown_field");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("min_radius"), "names the unknown field:\n{out}");
}

#[test]
fn join_prefab_keys_need_two_placed_players_in_a_grid_layout() {
    // Grid layout, but the scene places 0 or 1 players: the runtime resets the split resources below 2 placed players, so no
    // join can ever happen.
    for fixture in ["bad_join_grid_zero_players", "bad_join_grid_one_player"] {
        let (code, stdout) = validate(fixture);
        assert_eq!(code, 1, "{fixture}: expected exit 1, got {code}:\n{stdout}");
        assert!(stdout.contains("the scene places fewer than 2 players"), "{fixture}:\n{stdout}");
        assert!(stdout.contains("start with 2 or more placed players"), "{fixture}: says what a hot join needs:\n{stdout}");
    }
    // A flycam entity suppresses every player camera, so a join cannot happen there either.
    let (code, stdout) = validate("bad_join_grid_with_flycam");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("a flycam entity suppresses every player camera"), "{stdout}");
}

#[test]
fn join_prefab_keys_with_two_placed_players_in_a_grid_layout_is_joinable() {
    // Positive control: 2 placed players, Grid, a valid join prefab and its spawn point.
    let (code, stdout) = validate("valid_join_player_spawn_point");
    assert_eq!(code, 0, "{stdout}");
    // A join list with only `None` entries is no join list at all (`any(is_some)`, not `!is_empty()`).
    let (code, stdout) = validate("join_prefab_keys_all_none");
    assert_eq!(code, 0, "a [None, None] list on a Vertical split is fine:\n{stdout}");
}

#[test]
fn a_flycam_scene_with_two_players_and_no_layout_exits_0() {
    // Spectator mode: the flycam suppresses every player camera, so there is no layout to choose.
    let (code, stdout) = validate("flycam_two_players_no_layout");
    assert_eq!(code, 0, "{stdout}");
}

#[test]
fn a_prefab_tagged_player_and_flycam_counts_as_a_flycam_not_a_player() {
    // One real player plus a player+flycam prefab: not a 2-player scene (the runtime branches on the flycam tag first).
    let (code, stdout) = validate("dual_tagged_player_flycam_counts_as_flycam");
    assert!(!stdout.contains("has 2 players but no screen_layout"), "{stdout}");
    assert!(!stdout.contains("no screen_layout"), "{stdout}");
    let _ = code;
}

#[test]
fn a_single_layout_on_one_player_gives_no_strict_warning_but_split_does() {
    let (_, stdout) = validate_strict("screen_layout_single_one_player_strict");
    assert!(!stdout.contains("fewer than 2 players"), "Single is fine on any scene:\n{stdout}");
    // The same advice differs when join keys are present.
    let (_, stdout) = validate_strict("bad_join_grid_one_player");
    assert!(stdout.contains("join_prefab_keys need 2 placed players"), "no `use Single` advice next to join keys:\n{stdout}");
    assert!(!stdout.contains("use `Single` or remove the field"), "{stdout}");
}

#[test]
fn a_scene_level_split_or_party_gets_the_screen_layout_hint() {
    let (code, stdout) = validate("removed_split_on_scene");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("Unexpected field named `split` in `GameSceneV2`"), "{stdout}");
    assert!(stdout.contains("split / party are not scene fields: write screen_layout:"), "{stdout}");
    // The prefab hint is for prefab catalogs only.
    assert!(!stdout.contains(REMOVED_HINT), "{stdout}");
}

#[test]
fn the_newtype_double_paren_trap_reports_the_real_parse_error() {
    let (code, stdout) = validate("bad_screen_layout_newtype_grid");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("scenes/main.scene.ron") && stdout.contains("line 4, col "), "{stdout}");
    assert!(stdout.contains("Expected identifier"), "the actual parse text for `Split((orientation: Grid))`:\n{stdout}");
}
