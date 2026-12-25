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
    assert!(stdout.contains("seat p2 only fills by joining") && stdout.contains("gamepad: 1"), "{stdout}");
}

/// S1b-1a seat identity checks. Each check has one failing fixture and one passing fixture. `duplicate_seat` and `missing_seat` are hard errors (exit 1
/// without `--strict`); `seat_gap` and `action_bar_without_seat` are `--strict` warnings.
#[test]
fn duplicate_seat_is_an_error_without_strict() {
    let (code, stdout) = validate("duplicate_seat_same_scene");
    assert_eq!(code, 1, "two explicit equal seats are a hard error:\n{stdout}");
    assert!(
        stdout.contains("duplicate_seat") && stdout.contains("two players in scene") && stdout.contains("ask for seat p1") && stdout.contains("player_01") && stdout.contains("player_02")
            && stdout.contains("give each player its own seat"),
        "expected the seat, both entity ids and the fix in output:\n{stdout}"
    );
}

#[test]
fn distinct_seats_in_one_scene_pass_strict() {
    let (code, stdout) = validate_strict("distinct_seats_same_scene");
    assert_eq!(code, 0, "distinct seats are fine, got {code}:\n{stdout}");
}

/// `bad_seat_name` is a parse error with a hint, not a check code.
#[test]
fn a_misspelled_seat_name_is_a_parse_error_that_says_what_to_write() {
    let (code, stdout) = validate("bad_seat_name");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("unknown seat \"P2\"") && stdout.contains("write \"p1\" to \"p4\""), "expected the seat parse error in output:\n{stdout}");
}

#[test]
fn missing_seat_on_the_second_player_is_an_error() {
    let (code, stdout) = validate("missing_seat_second_player");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("missing_seat") && stdout.contains("has 2 players") && stdout.contains("player_02 has no seat") && !stdout.contains("player_01 has no seat"),
        "expected the scene, the player count and only the seatless entity in output:\n{stdout}"
    );
}

/// Seatless plus an explicit p1, and two seatless players, are both covered by `missing_seat` (not by `duplicate_seat`).
#[test]
fn two_seatless_players_are_missing_seats_not_duplicates() {
    let (code, stdout) = validate("missing_seat_two_seatless");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("player_01 has no seat") && stdout.contains("player_02 has no seat"), "{stdout}");
    assert!(!stdout.contains("duplicate_seat"), "{stdout}");
}

/// A lone player with no `seat:` is fine: it is p1 and nothing is said.
#[test]
fn a_lone_seatless_player_is_valid_and_silent_in_strict() {
    let (code, stdout) = validate_strict("seatless_single_player_valid");
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("all valid"), "strict finds nothing to say about seats:\n{stdout}");
}

#[test]
fn a_seat_on_a_prop_is_an_error() {
    let (code, stdout) = validate("seat_on_non_player");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("seat_on_non_player") && stdout.contains("crate_01") && stdout.contains("not a player"), "{stdout}");
}

#[test]
fn an_action_bar_for_a_seat_nobody_fills_is_an_error_and_a_filled_seat_passes() {
    let (code, stdout) = validate("unknown_seat_ref");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("unknown_seat_ref") && stdout.contains("bar_p2") && stdout.contains("for seat p2"), "{stdout}");
    let (code, stdout) = validate_strict("known_seat_ref");
    assert_eq!(code, 0, "bars for filled seats pass:\n{stdout}");
}

#[test]
fn a_seat_gap_is_a_strict_warning_only() {
    let (code, stdout) = validate("seat_gap");
    assert_eq!(code, 0, "a gap is only a strict warning:\n{stdout}");
    let (code, stdout) = validate_strict("seat_gap");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("seat_gap") && stdout.contains("p3") && stdout.contains("p2") && stdout.contains("labelled P3") && !stdout.contains("blank"), "{stdout}");
}

#[test]
fn passing_twins_of_the_seat_checks_exit_0_even_strict() {
    for fixture in [
        "seat_on_player_valid",                         // seat only on players, a prop without one
        "seat_gap_filled_by_spawn",                     // p1 and p3 placed, a Spawn(seat: "p2") fills the gap
        "seat_gap_scene_without_players",               // no placed player: nothing to leave a gap in
        "action_bar_single_player_without_seat_valid",  // one player, a bar without a seat
    ] {
        let (code, stdout) = validate_strict(fixture);
        assert_eq!(code, 0, "{fixture} must pass --strict, got {code}:
{stdout}");
    }
}

/// The `Spawn` half of `missing_seat` is a `--strict` warning only (a `Spawn` is not tied to one scene); the scene-placed half is an error.
#[test]
fn a_seatless_spawn_of_a_player_next_to_a_placed_player_is_a_strict_warning_only() {
    let (code, stdout) = validate("missing_seat_spawn_strict");
    assert_eq!(code, 0, "an error would be a false positive across scenes:
{stdout}");
    let (code, stdout) = validate_strict("missing_seat_spawn_strict");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("coop_player_b") && stdout.contains("has no seat") && stdout.contains("means p1"), "{stdout}");
}

/// `player_index` in a prefab and `owner_player` in a state machine are parse errors that carry the removal hint (the CLI prints it in every file kind).
#[test]
fn the_removed_seat_fields_get_their_hint_in_the_cli() {
    let (code, stdout) = validate("removed_player_index_hint");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("prefabs/prefabs.ron") && stdout.contains("Unexpected field named `player_index`"), "{stdout}");
    assert!(stdout.contains("player_index was removed: write seat:") && stdout.contains("docs/20_data_formats.md, Players and seats"), "{stdout}");
    let (code, stdout) = validate("removed_owner_player_hint");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("logic/state_machine.ron") && stdout.contains("Unexpected field named `owner_player`"), "{stdout}");
    assert!(stdout.contains("owner_player was renamed seat:"), "{stdout}");
}

#[test]
fn an_action_bar_without_a_seat_in_a_two_player_scene_is_a_strict_warning() {
    let (code, stdout) = validate("action_bar_without_seat");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("action_bar_without_seat");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("ActionBar \"shared_bar\" has no seat in a scene with 2 players, so it belongs to p1"), "{stdout}");
}

/// `player_stat_widgets.md` Part C: a `stat_label`/`world_stat_bar` keyed `"{self}.<stat>"` with
/// no matching `stat_templates` entry on that SAME prefab used to render empty forever with no
/// diagnostic — this cross-file check (and its scene-load `warn!` counterpart) catches it.
/// Generic across every prefab kind, not player-specific — this fixture uses a plain `Primitive`
/// prop precisely to prove that.
#[test]
fn missing_stat_widget_template_exits_1() {
    let (code, stdout) = validate("bad_stat_widget_template");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("bad_widget_prop") && stdout.contains("stat_templates has no entry"),
        "expected the offending prefab key and the missing-template message in output:\n{stdout}"
    );
}

/// `flycam_scene_conflicts.md`: 2+ `tags: ["flycam"]` entities in one scene silently keep only
/// the last one at runtime (`scene_loader.rs`) — this is the design-time counterpart.
#[test]
fn duplicate_flycam_entity_exits_1() {
    let (code, stdout) = validate("duplicate_flycam_entity");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("camera_a") && stdout.contains("camera_b") && stdout.contains("flycam"),
        "expected both colliding entity ids and a mention of flycam in output:\n{stdout}"
    );
}

/// `flycam_model_never_renders_warning.md`: a `tags: ["flycam"]` prefab's `model:` is silently
/// discarded at scene load (`scene_loader.rs`) — this is the design-time counterpart. Scoped to
/// the prefab catalog, so this reports once per offending *prefab*, not per scene entity.
#[test]
fn flycam_model_never_renders_exits_1() {
    let (code, stdout) = validate("flycam_model_never_renders");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("flycam_with_body") && stdout.contains("model") && stdout.contains("never render"),
        "expected the offending prefab key and a mention of the ignored field in output:\n{stdout}"
    );
}

/// Same check, `children:` half — a composite `kind: Primitive` flycam prefab. Distinct code path
/// from `model:` (`flycam_ignored_fields()`'s `children` branch), previously untested.
#[test]
fn flycam_children_never_render_exits_1() {
    let (code, stdout) = validate("flycam_children_never_render");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("flycam_with_children") && stdout.contains("children") && stdout.contains("never render"),
        "expected the offending prefab key and a mention of the ignored field in output:\n{stdout}"
    );
    assert!(
        !stdout.contains("model") || stdout.contains("children"),
        "remedy must not tell a children-only offender to set model: \"\" as if that were the cause:\n{stdout}"
    );
}

/// Same check, `shape`/`primitive` half — a `kind: Primitive` flycam prefab authored the
/// idiomatic single-shape way (no `model:`, no `children:`), the dominant authoring style for
/// every other visible `Primitive` prefab in this repo's example projects. Previously a total
/// blind spot: neither `model` nor `children` fire for this shape.
#[test]
fn flycam_shape_never_renders_exits_1() {
    let (code, stdout) = validate("flycam_shape_never_renders");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("flycam_with_shape") && stdout.contains("shape/primitive") && stdout.contains("never render"),
        "expected the offending prefab key and a mention of the ignored field in output:\n{stdout}"
    );
}

/// `flycam_model_never_renders_warning.md`: a prefab tagged both `"player"` and `"flycam"` never
/// spawns its player components at all (the flycam branch `continue`s first) — distinct error
/// from the ignored-fields case above since the fix and the failure are different. Asserts the
/// distinguishing phrase, not just "player"/"flycam" (both appear in the *other* message's
/// remedy text too, so a looser assertion couldn't tell the two error types apart).
#[test]
fn flycam_player_tag_conflict_exits_1() {
    let (code, stdout) = validate("flycam_player_tag_conflict");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("confused_flying_player") && stdout.contains("never spawn at all"),
        "expected the offending prefab key and the dual-tag-specific failure text in output:\n{stdout}"
    );
    assert!(
        !stdout.contains("never render"),
        "a dual-tagged prefab must get only the dual-tag error, not also the ignored-fields error:\n{stdout}"
    );
}

/// See `planning/features/done/uphill_jump_lock.md`. `bad_jump_player` sets `jump: Fixed(height: 0.2)`
/// — well under the default ground-check reach (collider_radius 0.4 + ground_cast_length 0.3 =
/// 0.7m) — so its jump can never ballistically clear the sensor, even on flat ground. A
/// `--strict`-only warning, not a hard error: the runtime's `jump_air_grace` fallback keeps this
/// from actually breaking the jump (see `planning/features/done/uphill_jump_lock.md`), matching the
/// scene-load side (`warn_jump_cannot_clear_ground_sensor`, a `warn!`, not a rejected spawn).
#[test]
fn jump_cannot_clear_ground_sensor_without_strict_exits_0() {
    let (code, _) = validate("bad_jump_ground_sensor");
    assert_eq!(code, 0, "jump-sensor-reach misconfiguration without --strict should exit 0");
}

#[test]
fn jump_cannot_clear_ground_sensor_strict_exits_1() {
    let (code, stdout) = validate_strict("bad_jump_ground_sensor");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("bad_jump_player")
            && stdout.contains("does not clear this player's ground-check reach"),
        "expected the offending prefab key and the jump-sensor-reach message in output:\n{stdout}"
    );
}

/// See `planning/features/done/uphill_jump_lock.md`. `bad_slope_player` sets
/// `max_walkable_slope_deg: 0.0` — outside the valid `(0, 90]` range — which silently breaks
/// grounding entirely (no surface is ever walkable) rather than just mis-tuning slope behavior.
/// `--strict`-only, matching `jump_cannot_clear_ground_sensor`'s severity.
#[test]
fn invalid_walkable_slope_limit_without_strict_exits_0() {
    let (code, _) = validate("bad_walkable_slope_limit");
    assert_eq!(code, 0, "invalid max_walkable_slope_deg without --strict should exit 0");
}

#[test]
fn invalid_walkable_slope_limit_strict_exits_1() {
    let (code, stdout) = validate_strict("bad_walkable_slope_limit");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("bad_slope_player") && stdout.contains("outside the valid"),
        "expected the offending prefab key and the range message in output:\n{stdout}"
    );
}

// ── coyote_time_secs negative (soft, --strict only) ────────────────────────────
//
// Unlike `max_walkable_slope_deg`, a negative `coyote_time_secs` doesn't break grounding at all —
// it silently launders to a zero-tick (disabled) buffer, same as `0.0` — so this is `--strict`-only
// too, but for a different reason: it's flagging a likely typo (a negative value spelling "off"
// when `0.0` already does that unambiguously), not a design-time misconfiguration that breaks a
// feature. See `planning/features/done/uphill_jump_lock.md`'s coyote-time section.
#[test]
fn negative_coyote_time_secs_without_strict_exits_0() {
    let (code, _) = validate("bad_coyote_time");
    assert_eq!(code, 0, "negative coyote_time_secs without --strict should exit 0");
}

#[test]
fn negative_coyote_time_secs_strict_exits_1() {
    let (code, stdout) = validate_strict("bad_coyote_time");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("bad_coyote_player") && stdout.contains("negative"),
        "expected the offending prefab key and the negative-value message in output:\n{stdout}"
    );
}

// ── coyote_time_secs upper bound (soft, --strict only) ─────────────────────────
//
// Unlike the negative case above, this flags a coyote_time_secs value disproportionate to the
// prefab's own resolved jump airtime (`2 * jump_velocity / GRAVITY`) -- large enough to mask the
// entire jump/fall. See `planning/claude_suggestions.md`'s entry on this, verified empirically
// during `uphill_jump_lock.md`'s sensor-veto fix review.
#[test]
fn coyote_time_exceeds_jump_airtime_without_strict_exits_0() {
    let (code, _) = validate("bad_coyote_time_upper_bound");
    assert_eq!(code, 0, "coyote_time_secs exceeding jump airtime without --strict should exit 0");
}

#[test]
fn coyote_time_exceeds_jump_airtime_strict_exits_1() {
    let (code, stdout) = validate_strict("bad_coyote_time_upper_bound");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("coyote_upper_player") && stdout.contains("actually reports \"ungrounded\" during a `jump`"),
        "expected the offending prefab key and the airtime message in output:\n{stdout}"
    );
}

// ── Parse error ───────────────────────────────────────────────────────────────

#[test]
fn parse_error_exits_1() {
    let (code, stdout) = validate("parse_error");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("ERROR"),
        "expected 'ERROR' in output:\n{stdout}"
    );
}

// ── Strict mode ───────────────────────────────────────────────────────────────

#[test]
fn valid_project_strict_exits_0() {
    let (code, _) = validate_strict("valid_project");
    assert_eq!(code, 0);
}

#[test]
fn orphan_prefab_without_strict_exits_0() {
    let (code, _) = validate("orphan_prefab");
    assert_eq!(code, 0, "orphan prefab without --strict should exit 0");
}

#[test]
fn orphan_prefab_strict_exits_1() {
    let (code, stdout) = validate_strict("orphan_prefab");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("orphan_prop"),
        "expected 'orphan_prop' in output:\n{stdout}"
    );
}

#[test]
fn orphan_effect_strict_exits_1() {
    let (code, stdout) = validate_strict("orphan_effect");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("orphan_smoke"),
        "expected 'orphan_smoke' in output:\n{stdout}"
    );
}

#[test]
fn orphan_audio_strict_exits_1() {
    let (code, stdout) = validate_strict("orphan_audio");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("orphan_sound"),
        "expected 'orphan_sound' in output:\n{stdout}"
    );
}

// ── camera_modes registry (camera_modes.md v2) ─────────────────────────────────

#[test]
fn camera_mode_reserved_default_key_exits_1() {
    let (code, stdout) = validate("camera_mode_reserved_default_key");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("reserved key"),
        "expected 'reserved key' in output:\n{stdout}"
    );
}

#[test]
fn camera_mode_party_in_registry_exits_1() {
    let (code, stdout) = validate("camera_mode_party_in_registry");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("cannot be reached via SetCameraMode"),
        "expected 'cannot be reached via SetCameraMode' in output:\n{stdout}"
    );
}

#[test]
fn camera_mode_missing_look_at_entity_exits_1() {
    let (code, stdout) = validate("camera_mode_missing_look_at_entity");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("look_at_entity"),
        "expected 'look_at_entity' in output:\n{stdout}"
    );
}

#[test]
fn camera_mode_unknown_set_camera_mode_reference_exits_1() {
    let (code, stdout) = validate("camera_mode_unknown_set_camera_mode");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("nonexistent_preset"),
        "expected 'nonexistent_preset' in output:\n{stdout}"
    );
}

#[test]
fn camera_mode_valid_registry_and_reference_exits_0() {
    let (code, stdout) = validate("camera_mode_valid_registry_and_reference");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

const REMOVED_HINT: &str = "split / party moved to the scene: write screen_layout:";
const REMOVED_HINT_DOCS: &str = "docs/20_data_formats.md, Removed: split/party on the player prefab";

#[test]
fn camera_mode_nested_split_in_prefab_exits_1() {
    // `split:` authored INSIDE `camera_mode: Orbit(...)`: `CameraConfig` rejects unknown fields, so this is a prefab-catalog
    // parse error, with the same removed-field hint the error screen prints (`removed_field_hint`).
    let (code, stdout) = validate("camera_mode_nested_split_in_prefab");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(stdout.contains("prefabs/prefabs.ron"), "names the prefab file:\n{stdout}");
    assert!(stdout.contains("Unexpected field named `split`"), "the real parse error is kept:\n{stdout}");
    assert!(stdout.contains(REMOVED_HINT) && stdout.contains(REMOVED_HINT_DOCS), "expected the removed-field hint:\n{stdout}");
}

#[test]
fn camera_mode_nested_party_in_registry_exits_1() {
    // `party:` inside a scene's `camera_modes:` registry entry: the scene no longer parses (`CameraConfig` rejects unknown
    // fields). The hint is keyed on the file kind and only printed for a prefab catalog, so there is none here.
    let (code, stdout) = validate("camera_mode_nested_party_in_registry");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("scenes/main.scene.ron") && stdout.contains("Unexpected field named `party`"),
        "expected a scene parse error naming `party`:\n{stdout}"
    );
    assert!(!stdout.contains(REMOVED_HINT), "a scene gets no prefab hint:\n{stdout}");
}

#[test]
fn camera_mode_fixed_both_look_at_in_prefab_strict_exits_1() {
    // A Fixed camera with both look_at/look_at_entity set is working (look_at_entity wins when it
    // resolves, look_at otherwise), not broken -- --strict advisory, not a hard error.
    let (code, stdout) = validate("camera_mode_fixed_both_look_at_in_prefab");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");
    let (code, stdout) = validate_strict("camera_mode_fixed_both_look_at_in_prefab");
    assert_eq!(code, 1, "expected exit 1 with --strict, got {code}");
    assert!(
        stdout.contains("has both `look_at` and `look_at_entity` set"),
        "expected the ambiguous-look-at message in output:\n{stdout}"
    );
}

#[test]
fn camera_mode_fixed_neither_look_at_in_prefab_strict_exits_1() {
    let (code, stdout) = validate("camera_mode_fixed_neither_look_at_in_prefab");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");
    let (code, stdout) = validate_strict("camera_mode_fixed_neither_look_at_in_prefab");
    assert_eq!(code, 1, "expected exit 1 with --strict, got {code}");
    assert!(
        stdout.contains("has neither `look_at` nor `look_at_entity` set"),
        "expected the missing-look-at message in output:\n{stdout}"
    );
}

#[test]
fn camera_mode_valid_prefab_camera_mode_exits_0() {
    // Positive control: the layout in the scene (`screen_layout: Split(..)`, two players), and a Fixed camera with
    // exactly one of look_at/look_at_entity set -- neither should trip the prefab-level checks.
    let (code, stdout) = validate("camera_mode_valid_prefab_camera_mode");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
    // --strict on this fixture is expected to warn about unrelated pre-existing checks (both
    // prefabs are unplaced, and the tagging needed to exercise the player-only gate above also
    // pulls in the unrelated jump-apex-vs-ground-sensor check) -- only assert the two new
    // camera_mode_fixed_* checks specifically stay silent, not that --strict is fully clean.
    let (_, stdout) = validate_strict("camera_mode_valid_prefab_camera_mode");
    assert!(
        !stdout.contains("has both `look_at`") && !stdout.contains("has neither `look_at`"),
        "expected no Fixed look_at --strict warning on a well-formed camera_mode:\n{stdout}"
    );
}

// ── Action::Spawn spawn_point reference (planning/backlog.md) ──────────────────

#[test]
fn bad_spawn_point_exits_1() {
    let (code, stdout) = validate("bad_spawn_point");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("typo_spawn"),
        "expected 'typo_spawn' in output:\n{stdout}"
    );
}

#[test]
fn valid_spawn_point_exits_0() {
    let (code, stdout) = validate("valid_spawn_point");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// `spawn_point` is `{self}`/`{target}`-substituted at interpret time (action_substitution.rs,
/// dialogue.rs) — a templated value like `"{self}_spawn"`, used to share one behavior rule across
/// several named spawn points, is not the literal runtime key and must not be checked as one.
#[test]
fn spawn_point_self_substitution_no_false_positive_exits_0() {
    let (code, stdout) = validate("spawn_point_self_substitution");
    assert_eq!(code, 0, "expected exit 0 (templated spawn_point), got {code}:\n{stdout}");
}

// ── label_depth_scale (planning/features/label_depth_scale_validation.md) ─────

/// `min_scale` above 1.0 pins every depth-scaled widget in the scene forever — a hard error,
/// not `--strict`-gated (unlike `reference_distance` below, which is a heuristic).
#[test]
fn label_depth_scale_min_scale_too_high_exits_1() {
    let (code, stdout) = validate("label_depth_scale_min_scale_too_high");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("min_scale") && stdout.contains("1.5") && stdout.contains("pin"),
        "expected the min_scale value and the pin consequence in output:\n{stdout}"
    );
}

/// A negative `min_scale` is inert (never binds against an already-non-negative ratio), not a
/// pin — still a hard error, just a different documented consequence in the message.
#[test]
fn label_depth_scale_min_scale_negative_exits_1() {
    let (code, stdout) = validate("label_depth_scale_min_scale_negative");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("min_scale") && stdout.contains("inert"),
        "expected the min_scale field and the inert-no-op consequence in output:\n{stdout}"
    );
}

/// `reference_distance` inside the scene's reachable Orbit camera range must not warn, even
/// under `--strict`.
#[test]
fn label_depth_scale_reference_distance_in_range_exits_0() {
    let (code, stdout) = validate_strict("label_depth_scale_reference_distance_in_range");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// `reference_distance` far outside the scene's reachable Orbit camera range is `--strict`-only
/// (a heuristic band, not a provable misconfiguration) — plain `validate` must stay clean.
#[test]
fn label_depth_scale_reference_distance_out_of_range_without_strict_exits_0() {
    let (code, _) = validate("label_depth_scale_reference_distance_out_of_range");
    assert_eq!(code, 0, "reference_distance misconfiguration without --strict should exit 0");
}

#[test]
fn label_depth_scale_reference_distance_out_of_range_strict_exits_1() {
    let (code, stdout) = validate_strict("label_depth_scale_reference_distance_out_of_range");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("reference_distance") && stdout.contains("500"),
        "expected the reference_distance value in output:\n{stdout}"
    );
}

/// `CameraModeDef::Follow` contributes a fixed point (`offset.length()`, both bounds) to the
/// camera-range union rather than being skipped like Fixed/FirstPerson/Flycam — proven here by a
/// scene with ONLY a Follow-mode player, where `reference_distance` is set well below that fixed
/// distance's own band.
#[test]
fn label_depth_scale_follow_camera_narrows_band_strict_exits_1() {
    let (code, stdout) = validate_strict("label_depth_scale_follow_camera_narrows_band");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("reference_distance"),
        "expected a reference_distance warning in output:\n{stdout}"
    );
}

/// A player whose only camera is `Fixed` (no radius concept) must not trigger the check, no
/// matter how absurd `reference_distance` is — there's no meaningful range to compare against.
#[test]
fn label_depth_scale_fixed_camera_only_no_warn_exits_0() {
    let (code, stdout) = validate_strict("label_depth_scale_fixed_camera_only_no_warn");
    assert_eq!(code, 0, "expected exit 0 (no radius-bearing camera, skip), got {code}:\n{stdout}");
}

/// A scene with no player prefabs at all must not trigger the check or crash.
#[test]
fn label_depth_scale_no_players_no_warn_exits_0() {
    let (code, stdout) = validate_strict("label_depth_scale_no_players_no_warn");
    assert_eq!(code, 0, "expected exit 0 (no players, skip), got {code}:\n{stdout}");
}

/// Two players with very different Orbit ranges: `reference_distance` is far outside the first
/// player's own tight range, but well inside the *union* with the second player's much wider
/// range. Proves the union approach (fewer false positives) rather than a per-player-worst-case
/// check, matching the plan's documented design choice.
#[test]
fn label_depth_scale_split_screen_union_no_false_positive_exits_0() {
    let (code, stdout) = validate_strict("label_depth_scale_split_screen_union");
    assert_eq!(code, 0, "expected exit 0 (in range via union), got {code}:\n{stdout}");
}

/// `3rd_person_game_demo`'s own player is spawned entirely via `Action::Spawn` in
/// `state_machine.ron`'s entry_actions, never appearing in `scene.entities` — this fixture
/// mirrors that exact pattern to prove the check also scans Action::Spawn for player-tagged
/// prefabs, not just scene-placed entities.
#[test]
fn label_depth_scale_dynamic_spawn_reference_distance_strict_exits_1() {
    let (code, stdout) = validate_strict("label_depth_scale_dynamic_spawn_reference_distance");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("reference_distance") && stdout.contains("500"),
        "expected the reference_distance value in output:\n{stdout}"
    );
}

/// `min_scale` exactly at the boundary values (`0.0`, `1.0`) is valid, not out-of-range — the
/// hard error check uses an inclusive `0.0..=1.0` range, must not off-by-one.
#[test]
fn label_depth_scale_min_scale_zero_boundary_exits_0() {
    let (code, stdout) = validate("label_depth_scale_min_scale_zero_boundary");
    assert_eq!(code, 0, "expected exit 0 (0.0 is a valid boundary), got {code}:\n{stdout}");
}

#[test]
fn label_depth_scale_min_scale_one_boundary_exits_0() {
    let (code, stdout) = validate("label_depth_scale_min_scale_boundary_values");
    assert_eq!(code, 0, "expected exit 0 (1.0 is a valid boundary), got {code}:\n{stdout}");
}

/// A NaN `reference_distance` must not silently escape the check — `NaN < x` and `NaN > y` are
/// both `false` in Rust, so a naive band comparison would let it through even though
/// `(NaN / dist).min(1.0)` at runtime is `1.0`, meaning scaling silently never engages (exactly
/// the failure mode this feature exists to catch).
#[test]
fn label_depth_scale_reference_distance_nan_strict_exits_1() {
    let (code, stdout) = validate_strict("label_depth_scale_reference_distance_nan");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("reference_distance") && stdout.contains("NaN"),
        "expected a NaN reference_distance warning in output:\n{stdout}"
    );
}

/// A `Follow` camera with a degenerate zero-length `offset` must not corrupt the band into
/// `(0.0, 0.0)`, which would make any positive `reference_distance` falsely fail — it must be
/// treated as contributing no radius information at all (same as "no radius-bearing camera").
#[test]
fn label_depth_scale_follow_zero_offset_no_warn_exits_0() {
    let (code, stdout) = validate_strict("label_depth_scale_follow_zero_offset_no_warn");
    assert_eq!(code, 0, "expected exit 0 (degenerate offset contributes nothing), got {code}:\n{stdout}");
}

/// A `tags: ["flycam"]` entity suppresses every player camera in the scene
/// (`SuppressPlayerCameras`) — a player prefab's Orbit range must NOT be unioned in when a
/// flycam is present, since that camera never actually spawns.
#[test]
fn label_depth_scale_flycam_with_player_no_warn_exits_0() {
    let (code, stdout) = validate_strict("label_depth_scale_flycam_with_player_no_warn");
    assert_eq!(code, 0, "expected exit 0 (flycam suppresses player camera), got {code}:\n{stdout}");
}

/// The prefabs of a scene's open seats (`seats:`, the hot-join characters) are player-tagged prefabs reachable
/// independently of `scene.entities` — omitting them from the union would narrow the band and
/// risk a false positive.
#[test]
fn label_depth_scale_open_seats_union_strict_exits_1() {
    let (code, stdout) = validate_strict("label_depth_scale_open_seats_union");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("reference_distance") && stdout.contains("500"),
        "expected the reference_distance value in output:\n{stdout}"
    );
}

/// A player prefab authoring neither `camera` nor `camera_mode` falls back to
/// `default_camera_config()` (min_radius 2.0 / max_radius 20.0) at spawn time — the check must
/// exercise that fallback, not treat a camera-less player prefab as "no radius-bearing camera"
/// and wrongly skip.
#[test]
fn label_depth_scale_default_camera_config_fallback_strict_exits_1() {
    let (code, stdout) = validate_strict("label_depth_scale_default_camera_config_fallback");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("reference_distance") && stdout.contains("500"),
        "expected the reference_distance value in output:\n{stdout}"
    );
}

// ── UI trigger reachability ───────────────────────────────────────────────────

#[test]
fn bad_ui_trigger_button_exits_1() {
    let (code, stdout) = validate("bad_ui_trigger_button");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("mute_button") && stdout.contains("ui.button_pressed:toggle_mute"),
        "expected the mismatched Button's id and derived event in output:\n{stdout}"
    );
    assert!(
        stdout.contains("settings_icon") && stdout.contains("ui.button_pressed:open_settings"),
        "expected the mismatched IconButton's id and derived event in output:\n{stdout}"
    );
}

#[test]
fn bad_ui_trigger_key_binding_exits_1() {
    let (code, stdout) = validate("bad_ui_trigger_key_binding");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("global_key_bindings") && stdout.contains("ui.button_pressed:menu_toggle"),
        "expected the mismatched global_key_bindings entry and derived event in output:\n{stdout}"
    );
    assert!(
        stdout.contains("scene_key_bindings") && stdout.contains("ui.button_pressed:pause_toggle"),
        "expected the mismatched scene_key_bindings entry and derived event in output:\n{stdout}"
    );
    assert!(
        stdout.contains("global_unclaimed_gamepad_bindings")
            && stdout.contains("ui.button_pressed:join"),
        "expected the mismatched global_unclaimed_gamepad_bindings entry and derived event in output:\n{stdout}"
    );
    assert!(
        stdout.contains("scene_unclaimed_gamepad_bindings")
            && stdout.contains("ui.button_pressed:scene_join"),
        "expected the mismatched scene_unclaimed_gamepad_bindings entry and derived event in output:\n{stdout}"
    );
    // A key binding or gamepad binding is never "clicked" — the message must not claim it is.
    assert!(
        !stdout.contains("on click"),
        "key/gamepad binding mismatches must not use button-click phrasing:\n{stdout}"
    );
}

/// A malformed `logic/state_machine.ron` must not cascade into a wave of `unreachable_trigger` errors on
/// top of the real parse error — the UI trigger reachability check is skipped entirely whenever
/// any logic file failed to parse, since "nothing parsed" cannot be distinguished from "nothing
/// is handled" without fabricating noise.
#[test]
fn bad_state_machine_parse_does_not_cascade_into_unreachable_trigger_exits_1() {
    let (code, stdout) = validate("bad_state_machine_parse_no_cascade");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("Expected comma"),
        "expected the state_machine.ron parse error reported in output:\n{stdout}"
    );
    assert!(
        !stdout.contains("wired_button") && !stdout.contains("but no binding/transition"),
        "a state_machine.ron parse error must not also produce unreachable_trigger noise for its \
         (would-be-correctly-wired) button:\n{stdout}"
    );
    assert!(
        stdout.contains("Cross-file checks") && stdout.contains(" OK"),
        "expected cross-file checks to report clean (check skipped, not fabricated) in output:\n{stdout}"
    );
}

/// Every trigger source (`Button`, `IconButton`, `global_key_bindings`, `scene_key_bindings`,
/// `global_unclaimed_gamepad_bindings`, `scene_unclaimed_gamepad_bindings`) and every
/// event-handling source (`state_machine.ron`'s `global_on:`, an in-state `on:`, its
/// `transitions`, and a `behaviors/*.behavior.ron` file) wired correctly — must not
/// false-positive.
#[test]
fn valid_ui_trigger_exits_0() {
    let (code, stdout) = validate("valid_ui_trigger");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// The reverse direction of `valid_ui_trigger_exits_0`: this fixture's every rule/transition/
/// binding is matched to exactly one button/binding, so `--strict`'s `orphan_binding` check must
/// not false-positive on any of them either. Doubles as a drift guard for
/// `collect_reachable_ui_triggers` (the orphan check's data source, deliberately a separate
/// function from `check_ui_trigger_reachability` rather than a refactor of it) — the fixture
/// exercises all six trigger-source shapes (global/scene key bindings, global/scene unclaimed
/// gamepad bindings, `Button`, `IconButton`), so losing coverage of any one of them here would
/// fail this test, not just silently diverge from the forward check.
#[test]
fn valid_ui_trigger_strict_exits_0() {
    let (code, stdout) = validate_strict("valid_ui_trigger");
    assert_eq!(code, 0, "expected exit 0 under --strict, got {code}:\n{stdout}");
}

// ── Configurable state_machine_path (planning/backlog.md) ──────────────────────

#[test]
fn state_machine_path_custom_filename_is_discovered_exits_1() {
    // The other direction of the same bug: a custom state_machine_path filename (not the
    // "logic/state_machine.ron" convention) must still be discovered and cross-checked.
    let (code, stdout) = validate("state_machine_path_custom_filename_is_discovered");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("missing_prefab_in_custom_named_rules_file"),
        "expected the custom-named state_machine file's own missing_prefab error in output:\n{stdout}"
    );
}

#[test]
fn project_with_rules_path_fails_to_parse_exits_1() {
    // A .project.ron with a stale rules_path: field fails to parse (deny_unknown_fields).
    // This replaces the old inline_rules_are_discovered test which tested inline V1 rules.
    let (code, stdout) = validate("project_with_rules_path_fails_to_parse");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("rules_path"),
        "expected the parse error to name the rules_path field:\n{stdout}"
    );
}

#[test]
fn missing_state_machine_path_exits_1() {
    // A configured-but-missing state_machine_path is a hard error, matching the
    // existing load_configured_catalog precedent for the four catalog paths.
    let (code, stdout) = validate("bad_state_machine_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("logic/also_missing.ron")
            && stdout.contains("state_machine_path in .project.ron does not exist on disk"),
        "expected the missing state_machine_path error in output:\n{stdout}"
    );
}

#[test]
fn state_machine_path_case_mismatch_exits_1() {
    // state_machine_path is a designer-authored path like any other -- it must get the same
    // path_case_mismatch coverage every other configurable path in this file has.
    let (code, stdout) = validate("state_machine_path_case_mismatch");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        (stdout.contains("resolves on disk to") && stdout.contains("logic/state_machine.ron"))
            || stdout.contains("does not exist on disk"),
        "expected the case-mismatch or missing-path message in output:\n{stdout}"
    );
}

#[test]
fn state_machine_path_pointed_at_wrong_file_type_does_not_corrupt_that_files_own_report() {
    // Regression guard: a state_machine_path typo'd onto an existing, valid, different-type file (here,
    // prefabs/prefabs.ron, itself also configured as prefab_catalog) must not be re-parsed as a
    // StateMachineAsset and reported as broken -- that file already has its own, correct FileResult
    // from loading it as a catalog. The scene's own unrelated missing_prefab error must still
    // fire, proving the catalog itself loaded fine despite the state_machine_path collision attempt.
    let (code, stdout) = validate("state_machine_path_pointed_at_wrong_file_type");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert_eq!(
        stdout.matches("prefabs/prefabs.ron").count(),
        1,
        "expected prefabs/prefabs.ron to appear exactly once, not re-parsed under a second type:\n{stdout}"
    );
    assert!(
        stdout.contains("typo_prefab_key_should_still_be_caught"),
        "expected the scene's own missing_prefab error to still fire:\n{stdout}"
    );
}

#[test]
fn unset_state_machine_path_with_convention_file_strict_exits_1() {
    // A project with a logic/state_machine.ron convention file on disk but no state_machine_path
    // in .project.ron must get a --strict signal that the file is dead and unchecked.
    let (code, stdout) = validate("unset_state_machine_path_with_convention_file");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");
    let (code, stdout) = validate_strict("unset_state_machine_path_with_convention_file");
    assert_eq!(code, 1, "expected exit 1 with --strict, got {code}");
    assert!(
        stdout.contains("logic/state_machine.ron exists but state_machine_path is not set"),
        "expected the unset state_machine_path warning in output:\n{stdout}"
    );
}

/// Copies the `leftover_rules_ron` fixture into a temp dir and writes `logic/rules.ron` there. The file is created at
/// test time because `ironhold_core`'s `regression_no_rules_ron_files_remain` tripwire forbids a checked-in
/// `rules.ron` anywhere under the CLI fixtures. `project_ron` overrides the fixture's `.project.ron` when given.
fn leftover_rules_ron_project(tag: &str, rules_ron: &str, project_ron: Option<&str>) -> std::path::PathBuf {
    let src = fixture("leftover_rules_ron");
    let dir = std::env::temp_dir().join(format!("ironhold_leftover_rules_ron_{}_{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for rel in [
        "leftover_rules_ron.project.ron",
        "scenes/main.scene.ron",
        "logic/state_machine.ron",
    ] {
        let to = dir.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(src.join(rel), &to).unwrap();
    }
    std::fs::write(dir.join("logic/rules.ron"), rules_ron).unwrap();
    if let Some(project_ron) = project_ron {
        std::fs::write(dir.join("leftover_rules_ron.project.ron"), project_ron).unwrap();
    }
    dir
}

fn run_validate_at(dir: &Path, strict: bool) -> (i32, String) {
    let mut cmd = ironhold();
    cmd.arg("validate");
    if strict {
        cmd.arg("--strict");
    }
    let out = cmd.arg(dir).output().unwrap_or_else(|e| panic!("failed to run ironhold: {e}"));
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `rules.ron` was folded into `state_machine.ron`'s `global_on`: nothing loads a `logic/rules.ron` any more, so a copy
/// left on disk is silently inert. `--strict` says so (the same severity class as `unset_logic_path_with_convention_file`).
#[test]
fn leftover_rules_ron_strict_exits_1() {
    let old_format = "(\n    schema_version: 1,\n    rules: [ ( on: \"scene.ready:main\", do_actions: [ Log(\"never runs\") ] ) ],\n)\n";
    let dir = leftover_rules_ron_project("leftover", old_format, None);
    let (code, stdout) = run_validate_at(&dir, false);
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");
    let (code, stdout) = run_validate_at(&dir, true);
    assert_eq!(code, 1, "expected exit 1 with --strict, got {code}:\n{stdout}");
    assert!(
        stdout.contains("logic/rules.ron is no longer supported"),
        "expected the leftover rules.ron warning in output:\n{stdout}"
    );
    assert!(!stdout.contains("  into"), "the message must not contain runs of spaces:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project that kept the old file name for its live state machine loads it, so it is not leftover and must not be
/// flagged (the advice would have the author delete live logic).
#[test]
fn rules_ron_that_is_the_configured_state_machine_is_not_flagged() {
    let live = "(\n    schema_version: 1,\n    global_on: [],\n)\n";
    let project = "(\n    schema_version: 3,\n    initial_scene: \"scenes/main.scene.ron\",\n    state_machine_path: \"./logic/rules.ron\",\n)\n";
    let dir = leftover_rules_ron_project("live", live, Some(project));
    let (code, stdout) = run_validate_at(&dir, true);
    assert_eq!(code, 0, "a configured logic/rules.ron is live, expected a clean strict run, got {code}:\n{stdout}");
    assert!(!stdout.contains("no longer supported"), "must not warn about a live state machine:\n{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A scene's `lighting:` numbers are unclamped RON: a negative or non-finite ambient value, a shadow-map size that is
/// not a power of two between 64 and 4096, or a cascade count, distance or overlap Bevy `assert!`s on is a hard error
/// (the runtime would only warn and fall back).
#[test]
fn invalid_lighting_values_exit_1() {
    let (code, stdout) = validate("bad_lighting");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("lighting.ambient (0.5, -0.5, 0.5)"), "{stdout}");
    assert!(stdout.contains("lighting.shadow_map_size 3000"), "{stdout}");
    assert!(stdout.contains("lighting.point_shadow_map_size 16384"), "{stdout}");
    // Both ambient fields are reported in one run, and the cascade values Bevy `assert!`s on.
    assert!(stdout.contains("lighting.ambient_brightness -5"), "{stdout}");
    assert!(stdout.contains("lighting.directional.num_cascades 0"), "{stdout}");
    assert!(stdout.contains("lighting.directional.shadow_distance 0.05"), "{stdout}");
    assert!(stdout.contains("lighting.directional.cascade_overlap 1"), "{stdout}");
}

#[test]
fn orphan_ui_rule_strict_exits_1() {
    // A rule handling ui.button_pressed:truly_orphaned with no button/binding anywhere in the
    // project -- dead code, only reported under --strict (same severity class as unused_prefab).
    let (code, stdout) = validate("orphan_ui_rule");
    assert_eq!(code, 0, "expected exit 0 without --strict, got {code}:\n{stdout}");

    let (strict_code, strict_stdout) = validate_strict("orphan_ui_rule");
    assert_eq!(strict_code, 1, "expected exit 1 under --strict, got {strict_code}");
    assert!(
        strict_stdout.contains("ui.button_pressed:truly_orphaned")
            && strict_stdout.contains("no button/key/gamepad binding"),
        "expected the orphan_binding warning for the unreachable rule in output:\n{strict_stdout}"
    );
}

/// The five engine-hardcoded panel triggers (`close_inventory`/`close_shop`/`close_container`/
/// `take_all_from_container`/`buy_item:{item_key}`) are never authored as a scene `Button.action`
/// string -- they're emitted internally by `InventoryPanel`/`ShopPanel`/`ContainerPanel` widgets.
/// A rule correctly handling one of these must NOT be flagged as orphaned just because no scene
/// button authors that exact string.
#[test]
fn valid_panel_triggers_no_orphan_strict_exits_0() {
    let (code, stdout) = validate_strict("valid_panel_triggers_no_orphan");
    assert_eq!(code, 0, "expected exit 0 under --strict, got {code}:\n{stdout}");
}

/// The same fixture also proves the *forward* direction: a scene with `InventoryPanel`/
/// `ShopPanel`/`ContainerPanel`, each correctly wired to a matching rule, must not false-positive
/// as `unreachable_trigger` either.
#[test]
fn valid_panel_triggers_no_orphan_exits_0() {
    let (code, stdout) = validate("valid_panel_triggers_no_orphan");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// A scene with `InventoryPanel`/`ShopPanel`/`ContainerPanel` but no matching rule for any of
/// their five built-in triggers -- these panels' own close/buy buttons will silently do nothing.
/// Worse than the authored-button case: there's no `action:` string in the designer's own RON to
/// spot the mistake from, only the panel's mere presence.
#[test]
fn bad_panel_trigger_unreachable_exits_1() {
    let (code, stdout) = validate("bad_panel_trigger_unreachable");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("InventoryPanel") && stdout.contains("ui.button_pressed:close_inventory"),
        "expected the unreachable InventoryPanel close trigger in output:\n{stdout}"
    );
    assert!(
        stdout.contains("ShopPanel") && stdout.contains("ui.button_pressed:close_shop"),
        "expected the unreachable ShopPanel close trigger in output:\n{stdout}"
    );
    // A Buy click needs no rule any more (the engine runs `BuyItem` itself unless state_machine.ron binds the event),
    // so a missing `buy_item:{key}` rule is not an error.
    assert!(
        !stdout.contains("buy_item:sword"),
        "a missing buy_item rule must not be reported (Buy is default-backed):\n{stdout}"
    );
    assert!(
        stdout.contains("ContainerPanel") && stdout.contains("ui.button_pressed:close_container"),
        "expected the unreachable ContainerPanel close trigger in output:\n{stdout}"
    );
    assert!(
        stdout.contains("ui.button_pressed:take_all_from_container"),
        "expected the unreachable ContainerPanel take-all trigger in output:\n{stdout}"
    );
}

/// A malformed scene must not cascade into a bogus `orphan_binding` warning for the rule that would
/// otherwise be reachable via that scene's own (now-unparseable) button -- the orphan check is
/// skipped entirely whenever any scene failed to parse, mirroring `check_ui_trigger_reachability`'s
/// existing logic-file parse-failure protection but for the opposite data set.
#[test]
fn bad_scene_parse_does_not_cascade_into_orphan_binding_strict_exits_1() {
    let (code, stdout) = validate_strict("bad_scene_parse_no_orphan_cascade");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("Expected comma"),
        "expected the scene parse error reported in output:\n{stdout}"
    );
    assert!(
        !stdout.contains("Strict checks") && !stdout.contains("wired_trigger"),
        "a scene parse error must not also produce a bogus orphan_binding report for the \
         (would-be-correctly-wired) rule:\n{stdout}"
    );
}

// ── Non-ASCII character in `text:` (soft, --strict only) ────────────────────────
//
// The embedded UI font has no glyph for ANY non-ASCII character (its cmap covers only
// U+0020..U+007E, per debug-detective's `cli_validate_small_wins` review) -- it renders as a
// tofu box instead. `--strict`-only: the rest of the text still displays correctly, so this is
// an authoring-hygiene lint, not a load-time regression.
#[test]
fn non_ascii_dash_in_label_without_strict_exits_0() {
    let (code, _) = validate("non_ascii_dash_in_label");
    assert_eq!(code, 0, "em-dash in a Label's text without --strict should exit 0");
}

#[test]
fn non_ascii_dash_in_label_strict_exits_1() {
    let (code, stdout) = validate_strict("non_ascii_dash_in_label");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("tofu_label") && stdout.contains("em dash") && stdout.contains("U+2014"),
        "expected the offending label id and the em-dash message in output:\n{stdout}"
    );
}

/// Regression test (debug-detective finding): the check must not be a dash-only allowlist -- the
/// embedded font has zero non-ASCII glyph coverage at all, so an unrelated non-ASCII character
/// like `×` (multiplication sign, no friendly name in `NAMED_NON_ASCII_CHARS`) must also be
/// flagged, with the generic "non-ASCII character" fallback name.
#[test]
fn non_ascii_non_dash_char_in_label_strict_exits_1() {
    let (code, stdout) = validate_strict("non_ascii_non_dash_char_in_label");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("multiply_label") && stdout.contains("non-ASCII character") && stdout.contains("U+00D7"),
        "expected the offending label id and the generic-fallback message in output:\n{stdout}"
    );
}

/// Regression test (debug-detective finding): the check must also cover dialogue prose
/// (`speaker`/`body`/choice `label`), not just short UI labels -- narrative text is the highest-
/// risk surface for a pasted-in em-dash or curly quote.
#[test]
fn non_ascii_char_in_dialogue_body_strict_exits_1() {
    let (code, stdout) = validate_strict("non_ascii_char_in_dialogue");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("DialogueNode.body") && stdout.contains("em dash") && stdout.contains("U+2014"),
        "expected the dialogue node kind and the em-dash message in output:\n{stdout}"
    );
}

/// An ASCII hyphen must not be flagged — proving the check is genuinely about non-ASCII dash
/// characters, not hyphens/dashes in general.
#[test]
fn ascii_hyphen_in_label_strict_exits_0() {
    let (code, stdout) = validate_strict("ascii_hyphen_in_label");
    assert_eq!(code, 0, "expected exit 0 (ASCII hyphen, no false positive), got {code}:\n{stdout}");
}

// ── AssetCatalog / material / terrain path existence + case checks ─────────────
//
// Previously, every `AssetCatalog` entry (model/texture/audio/decal), `MaterialDef`'s own nested
// texture/shader/splatmap paths, `ProjectConfig.global_environment`'s IBL paths, and
// `GameSceneV2.terrain`'s heightmap/splatmap/material_paths were only ever key-existence checked
// (does an action's `key:` resolve to a catalog entry) — never checked for whether the entry's
// own underlying file path actually exists on disk, let alone with correct case. These fixtures
// deliberately live at `tests/fixtures/assets/projects/{case}` (not a bare
// `tests/fixtures/{case}`) since these checks are resolved against a shared "assets root" —
// the nearest ancestor of `project_dir` literally named `assets` (`find_assets_root`) —
// `tests/fixtures/assets/` plays that role here, exactly matching the real
// `assets/projects/{name}/` + `assets/shared/` convention every shipped project uses.
#[test]
fn valid_asset_paths_exits_0() {
    let (code, stdout) = validate("assets/projects/valid_asset_paths");
    assert_eq!(code, 0, "expected exit 0 (every path resolves), got {code}:\n{stdout}");
}

#[test]
fn missing_asset_catalog_model_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_model_missing");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("model \"hero\"") && stdout.contains("not found on disk"),
        "expected the offending model key and missing-file message in output:\n{stdout}"
    );
}

/// Regression test (system-architect/debug-detective finding): `find_assets_root`'s first draft
/// used `project_dir.parent().parent()` on the raw, uncanonicalized CLI argument -- so the single
/// most common real invocation shape, `cd`-ing into a project and running `ironhold validate .`,
/// had no resolvable second parent at all and silently skipped every asset-path check (a
/// genuinely broken texture path validated clean). Reproduces that exact invocation shape against
/// the same broken fixture the plain (absolute-path) test above uses.
#[test]
fn asset_root_paths_checked_from_relative_dot_invocation_exits_1() {
    let (code, stdout) = validate_relative_dot("assets/projects/bad_model_missing");
    assert_eq!(
        code, 1,
        "expected exit 1 even when invoked as `validate .` from inside the project, got {code}:\n{stdout}"
    );
    assert!(
        stdout.contains("model \"hero\"") && stdout.contains("not found on disk"),
        "expected the offending model key and missing-file message in output:\n{stdout}"
    );
}

/// Also proves the GLB `#Scene0` sub-asset fragment doesn't accidentally mask a real
/// missing-file error — the fixture's `path:` carries one, and the base file genuinely doesn't
/// exist.
#[test]
fn missing_asset_catalog_model_path_reports_full_authored_path_with_fragment() {
    let (code, stdout) = validate("assets/projects/bad_model_missing");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("nonexistent_hero.glb#Scene0"),
        "expected the full authored path, fragment included, in output:\n{stdout}"
    );
}

#[test]
fn wrong_case_asset_catalog_model_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_model_case");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("model \"hero\"") && stdout.contains("resolves on disk to"),
        "expected the offending model key and case-mismatch message in output:\n{stdout}"
    );
}

#[test]
fn missing_asset_catalog_texture_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_texture_missing");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("texture \"hero_diffuse\"") && stdout.contains("not found on disk"),
        "expected the offending texture key and missing-file message in output:\n{stdout}"
    );
}

#[test]
fn missing_asset_catalog_audio_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_audio_missing");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("audio \"click\"") && stdout.contains("not found on disk"),
        "expected the offending audio key and missing-file message in output:\n{stdout}"
    );
}

#[test]
fn missing_asset_catalog_decal_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_decal_missing");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("decal \"ring\"") && stdout.contains("not found on disk"),
        "expected the offending decal key and missing-file message in output:\n{stdout}"
    );
}

/// `MaterialDef`'s `MaterialKind::Standard` texture fields are raw `asset_server.load()` paths
/// (`material_factory.rs`), not `AssetCatalog.textures` keys — unlike e.g.
/// `FoliageMaterialDef.leaf_texture`, which genuinely is a catalog key and is correctly left
/// unchecked by this feature.
#[test]
fn missing_standard_material_texture_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_material_standard");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("material \"mat_standard\".base_color_texture") && stdout.contains("not found on disk"),
        "expected the offending material key/field and missing-file message in output:\n{stdout}"
    );
}

#[test]
fn missing_terrain_material_splatmap_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_material_terrain");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("material \"mat_terrain\".splatmap") && stdout.contains("not found on disk"),
        "expected the offending material key/field and missing-file message in output:\n{stdout}"
    );
}

#[test]
fn missing_custom_material_shader_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_material_custom");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("material \"mat_custom\".shader") && stdout.contains("not found on disk"),
        "expected the offending material key/field and missing-file message in output:\n{stdout}"
    );
}

/// `ProjectConfig.global_environment`'s IBL paths — project-scoped, not catalog-scoped, but the
/// identical raw-path shape.
#[test]
fn missing_global_environment_diffuse_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_global_environment");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("global_environment.diffuse_path") && stdout.contains("not found on disk"),
        "expected the offending field and missing-file message in output:\n{stdout}"
    );
}

/// `GameSceneV2.terrain`'s heightmap/splatmap/material_paths — scene-scoped, same raw-path shape
/// again.
#[test]
fn missing_scene_terrain_heightmap_path_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_scene_terrain");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("terrain.heightmap") && stdout.contains("not found on disk"),
        "expected the offending field and missing-file message in output:\n{stdout}"
    );
}

/// A bare `tests/fixtures/{name}/` fixture (no `assets/projects/{name}/` + `assets/shared/`
/// nesting) must not trip any of the new checks at all — `find_assets_root` correctly returns
/// `None` rather than guessing wrong and resolving paths against some unrelated directory.
/// Reuses an existing fixture with a real `assets.ron` model entry.
#[test]
fn asset_catalog_path_checks_are_skipped_for_bare_fixtures_exits_0() {
    let (code, stdout) = validate("valid_project");
    assert_eq!(code, 0, "expected exit 0 (checks skipped, not fabricated), got {code}:\n{stdout}");
}

/// Regression test (debug-detective finding): `find_assets_root` matching on directory NAME
/// alone ("nearest ancestor literally named `assets`") fabricates a false assets root -- and
/// therefore false `missing_file` errors -- for a project living anywhere under a directory that
/// merely happens to be named `assets` for an unrelated reason. This fixture's `project_dir` is
/// `.../assets_name_without_corroboration/assets/decoy_project` -- its `assets`-named ancestor is
/// real, but has no `projects/`/`shared/` child, so `find_assets_root` must still return `None`
/// (checks skipped) despite the name matching, rather than fabricating an error against the
/// unrelated `shared/audio/click.wav` reference this fixture deliberately can't resolve.
#[test]
fn assets_named_ancestor_without_corroboration_is_not_treated_as_assets_root_exits_0() {
    let (code, stdout) = validate("assets_name_without_corroboration/assets/decoy_project");
    assert_eq!(
        code, 0,
        "an `assets`-named ancestor with no projects/shared child must not be treated as the \
         assets root, got {code}:\n{stdout}"
    );
}

/// Regression test (debug-detective finding): an absolute authored path (e.g. pasted from a
/// file-browser "copy path" on the author's own machine) must be rejected explicitly, not
/// silently joined -- `Path::join` with an absolute RHS discards the LHS entirely, so
/// `assets_root.join(absolute_path)` would resolve to whatever file genuinely exists at that
/// absolute path on the machine running `validate`, producing a perfect false negative: valid
/// only there, never over the actual asset-relative path a real build serves from.
#[test]
fn absolute_asset_catalog_path_is_rejected_exits_1() {
    let (code, stdout) = validate("assets/projects/bad_absolute_path");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("model \"hero\"") && stdout.contains("is an absolute path"),
        "expected the offending model key and absolute-path message in output:\n{stdout}"
    );
}

// ── Batch: 6 more silent-failure gap closures (cli_validate_gap_closures) ─────

/// `PrefabDef.animation_policy` is resolved the same way as `behavior`/`dialogue`
/// (project-relative, `entity_spawner.rs`'s `resolve_project_path`) but was previously checked by
/// nothing at all -- a 404 here leaves the entity permanently `Visibility::Hidden`.
#[test]
fn missing_animation_policy_path_exits_1() {
    let (code, stdout) = validate("bad_animation_policy_missing");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("animation_policy") && stdout.contains("not found on disk"),
        "expected the missing animation_policy path in output:\n{stdout}"
    );
}

/// A `jump_to` naming no node in its own dialogue (and not the reserved `"__end__"`) only ever
/// surfaced at runtime as a `warn!` that silently closes the dialogue mid-conversation.
#[test]
fn dialogue_jump_to_unresolved_target_exits_1() {
    let (code, stdout) = validate("bad_dialogue_jump_to_target");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("does_not_exist") && stdout.contains("jump_to"),
        "expected the unresolved jump_to target in output:\n{stdout}"
    );
}

/// A duplicate `DialogueNode.id` within one file made the second node permanently unreachable by
/// jump (`dialogue.rs`'s `nodes.iter().position(...)` only ever matches the first), with zero
/// diagnostic anywhere before this check existed.
#[test]
fn dialogue_duplicate_node_id_exits_1() {
    let (code, stdout) = validate("bad_dialogue_duplicate_node_id");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("duplicate DialogueNode id") && stdout.contains("\"start\""),
        "expected the duplicate node id in output:\n{stdout}"
    );
}

/// `jump_to: "__end__"` (close the dialogue) and a `jump_to` naming a real sibling node must both
/// be accepted without a false positive -- this is the positive control for the check above.
#[test]
fn valid_dialogue_jump_to_end_and_sibling_exits_0() {
    let (code, stdout) = validate("valid_dialogue_jump_to_end");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// `DialogueCondition::StatAtLeast { stat_key }` is the same unchecked global-stats reference
/// shape as the merchant `currency_stat`/`ApplyModifier`/`RemoveModifier` checks -- a typo
/// silently hides the choice forever with no runtime message at all.
#[test]
fn dialogue_stat_at_least_unresolved_stat_key_exits_1() {
    let (code, stdout) = validate("bad_dialogue_stat_at_least");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("strenght") && stdout.contains("not found in stats.ron"),
        "expected the misspelled stat_key in output:\n{stdout}"
    );
}

/// An open seat appears at its `spawn_point:` (default `player_{n}_start`) of the SAME scene's `spawn_points`; a join into a scene without it silently
/// spawns next to the primary player, so `open_seat_spawn_point_missing` is an error.
#[test]
fn an_open_seat_without_its_spawn_point_exits_1() {
    let (code, stdout) = validate("bad_join_player_spawn_point");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 appears at spawn point \"player_3_start\", which this scene's spawn_points does not define, so the joiner would appear next to player 1. Add the spawn point, or name another one with spawn_point:"),
        "{stdout}"
    );
}

/// Positive control for the check above -- an open seat with a matching `player_{N}_start` spawn point, and one that names its spawn point.
#[test]
fn valid_open_seat_spawn_points_exit_0() {
    let (code, stdout) = validate("valid_join_player_spawn_point");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
    let (code, stdout) = validate("open_seat_named_spawn_point");
    assert_eq!(code, 0, "a spawn_point: that exists is fine:\n{stdout}");
    let (code, stdout) = validate("bad_open_seat_named_spawn_point");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("open seat p3 appears at spawn point \"bonus_start\""), "the written name is the one checked, not the default:\n{stdout}");
}

/// `SeatRef` cannot name a seat beyond p4, so an entry for p5 is a scene parse error naming the seat (it replaced the old "slot beyond
/// MAX_SPLIT_PLAYERS" check).
#[test]
fn an_open_seat_beyond_p4_is_a_parse_error() {
    let (code, stdout) = validate("bad_open_seat_beyond_p4");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("line 19, col 21: unknown seat \"p5\"; write \"p1\" to \"p4\""), "the parse error names the seat and the fix:\n{stdout}");
    assert!(!stdout.contains("player_5_start"), "no spawn point is demanded for a seat that cannot exist:\n{stdout}");
}

/// An open seat whose prefab doesn't exist can never be joined, so the missing-prefab error must be the ONLY error -- not paired with a second, false
/// spawn point complaint about a seat nobody could reach anyway.
#[test]
fn an_open_seat_with_a_missing_prefab_does_not_also_demand_a_spawn_point_exits_1() {
    let (code, stdout) = validate("bad_open_seat_missing_prefab");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 names prefab \"typo_prefab\", which is not in the prefab catalog, so nobody can join there. Fix the prefab name in seats:"),
        "{stdout}"
    );
    assert!(!stdout.contains("spawn_points does not define"), "{stdout}");
}

/// `open_seat_prefab_not_player`: an open seat names a prefab without `tags: ["player"]`, or a primitive-shaped one (a hot join is GLB-only).
#[test]
fn an_open_seat_prefab_that_is_not_a_joinable_player_exits_1() {
    let (code, stdout) = validate("bad_open_seat_prefab_not_player");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 names prefab \"coop_prop\", which has no `tags: [\"player\"]`, so a hot join there is refused. Point seats: at a player prefab"),
        "{stdout}"
    );
    assert!(!stdout.contains("spawn_points does not define"), "the spawn point check is gated behind the prefab checks:\n{stdout}");
    let (code, stdout) = validate("bad_open_seat_primitive_prefab");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("open seat p3 names prefab \"coop_player_b\", which is primitive-shaped (kind: Primitive); a hot join supports GLB (Actor-kind) players only. Use a GLB player prefab for seat p3"), "{stdout}");
}

/// `duplicate_seat`, open-seat half: a `seats:` entry for a seat a placed player holds, and two `seats:` entries for one seat.
#[test]
fn a_seats_entry_for_a_held_or_repeated_seat_is_a_duplicate_seat_error() {
    let (code, stdout) = validate("bad_open_seat_held_by_entity");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("seat p2 is filled twice in scene \"main\" (entity player_02 and an open seat entry in seats:); an open seat starts empty, so a placed player cannot sit in it. Remove the seats: entry, or give entity player_02 another seat:"),
        "{stdout}"
    );
    let (code, stdout) = validate("bad_open_seat_twice");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("seat p3 is filled twice in scene \"main\" (two open seat entries in seats:); the second one can never be used. Remove one of them, or give it another seat:"),
        "{stdout}"
    );
}

/// `join_seat_not_open`: `JoinPlayerBySeat("p4")` where no scene opens p4 is always refused: an error that names the seat and the fix.
#[test]
fn a_join_by_seat_for_a_seat_no_scene_opens_is_an_error() {
    let (code, stdout) = validate("bad_join_seat_not_open");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("JoinPlayerBySeat(\"p4\") names seat p4, but no scene in this project opens it (no usable seats: entry for p4: a seat a placed player holds is not open), so the join is always refused. Add a seats: entry for p4 to the scene that should open it, or fix the seat"),
        "{stdout}"
    );
    let (code, stdout) = validate_strict("join_by_seat_valid");
    assert_eq!(code, 0, "the passing twin opens p3 and joins p3:\n{stdout}");
}

/// `join_seat_not_open_here` (strict): the scene's own key binding triggers `JoinPlayerBySeat("p4")`, but this scene opens only p3 (another scene opens
/// p4, so it is not the project-wide error).
#[test]
fn a_scene_triggering_a_join_for_a_seat_it_does_not_open_is_a_strict_warning() {
    let (code, stdout) = validate("join_seat_not_open_here");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("join_seat_not_open_here");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\" triggers JoinPlayerBySeat(\"p4\"), but this scene does not open seat p4 (no seats: entry for p4), so the join is refused here. Add a seats: entry for p4 to this scene, or trigger the join from a scene that opens it"),
        "{stdout}"
    );
    assert!(!stdout.contains("scene \"other\" triggers"), "{stdout}");
}

/// `open_seat_no_join_action` (strict): nothing in the project runs a join for the open seat. The message says "no join action found", with the note
/// that an `EmitEvent` chain is not followed.
#[test]
fn an_open_seat_nothing_can_join_is_a_strict_warning() {
    let (code, stdout) = validate("open_seat_no_join_action");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("open_seat_no_join_action");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 has no join action: no JoinPlayer and no JoinPlayerBySeat for it was found anywhere in the project's actions (state machine, behaviors, dialogues, items and action bar slots; the trigger is not checked and an EmitEvent chain is not followed), so nobody can fill it. Add a rule that runs JoinPlayer, or JoinPlayerBySeat(\"p3\")"),
        "{stdout}"
    );
    assert!(!stdout.contains("unreachable"), "never claims the seat is unreachable:\n{stdout}");
    // The action may sit in any of the five file kinds; here an action bar slot of the scene runs it.
    let (code, stdout) = validate_strict("open_seat_join_in_action_bar");
    assert_eq!(code, 0, "a JoinPlayerBySeat in an action bar slot counts:\n{stdout}");
}

/// `ItemDef.icon_sheet` is an `AssetCatalog.textures` key sitting in the same loop the
/// pre-existing `currency_stat` check already uses, but was never itself cross-checked.
#[test]
fn item_icon_sheet_unresolved_exits_1() {
    let (code, stdout) = validate("bad_item_icon_sheet");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("potion_icons") && stdout.contains("not found in assets.ron's textures"),
        "expected the missing icon_sheet texture key in output:\n{stdout}"
    );
}

/// `AssetCatalog::validate()` was never called by `ironhold_cli` at all -- its own schema-level
/// invariants (e.g. rejecting an empty model path) were runtime-only. This fixture has no
/// `assets`-named ancestor with a `projects`/`shared` child, so `check_asset_root_paths` itself
/// is inert here (deliberately isolating this test to the newly-wired `.validate()` call alone).
#[test]
fn asset_catalog_validate_invariant_exits_1() {
    let (code, stdout) = validate("bad_asset_catalog_invariant");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("broken") && stdout.contains("empty path"),
        "expected the AssetCatalog::validate() invariant message in output:\n{stdout}"
    );
}

/// `ProjectConfig::validate()` was never called by `ironhold_cli` either -- a negative
/// `max_frame_delta_secs` was runtime-only before this (a bare `error!` at scene-load time,
/// `project_loader.rs`). See `feature/fixed_timestep_max_delta`.
#[test]
fn project_config_validate_invariant_exits_1() {
    let (code, stdout) = validate("bad_max_frame_delta_secs");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("max_frame_delta_secs") && stdout.contains("between"),
        "expected the ProjectConfig::validate() invariant message in output:\n{stdout}"
    );
}

/// A valid `max_frame_delta_secs` value must not be flagged — regression coverage for the actual
/// valid path, not just the negative fixture above (no shipped project or doc example used a
/// positive value before this, per the `max_frame_delta_secs` review cycle).
#[test]
fn good_max_frame_delta_secs_exits_0() {
    let (code, stdout) = validate("good_max_frame_delta_secs");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// Same as above for `PrefabCatalog::validate()` -- a `kind: Foliage` prefab missing its
/// `foliage` block is a real schema invariant that was runtime-only before this batch.
#[test]
fn prefab_catalog_validate_invariant_exits_1() {
    let (code, stdout) = validate("bad_prefab_catalog_invariant");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("broken_bush") && stdout.contains("no `foliage` block"),
        "expected the PrefabCatalog::validate() invariant message in output:\n{stdout}"
    );
}

/// System-architect finding: `AssetCatalog`/`PrefabCatalog` were only 2 of the 4 catalog types
/// `project_loader.rs` calls `.validate()` on at runtime -- `StatCatalog` and `ItemCatalog` have
/// real invariants too (`min > max`, `max_stack: 0`) and were left runtime-only. Completing the
/// set here.
#[test]
fn stat_catalog_validate_invariant_exits_1() {
    let (code, stdout) = validate("bad_stat_catalog_invariant");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("broken") && stdout.contains("min (10) > max (5)"),
        "expected the StatCatalog::validate() invariant message in output:\n{stdout}"
    );
}

#[test]
fn item_catalog_validate_invariant_exits_1() {
    let (code, stdout) = validate("bad_item_catalog_invariant");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("broken") && stdout.contains("max_stack must be at least 1"),
        "expected the ItemCatalog::validate() invariant message in output:\n{stdout}"
    );
}

// ── Batch: icon_sheet texture-key family + camera-mode/flycam checks (cli_validate_batch3) ────

#[test]
fn inventory_panel_icon_sheet_unresolved_exits_1() {
    let (code, stdout) = validate("bad_ui_texture_keys");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("InventoryPanel") && stdout.contains("missing_inventory_icons"),
        "expected the missing InventoryPanel icon_sheet in output:\n{stdout}"
    );
}

#[test]
fn container_panel_icon_sheet_unresolved_exits_1() {
    let (code, stdout) = validate("bad_ui_texture_keys");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("ContainerPanel") && stdout.contains("missing_container_icons"),
        "expected the missing ContainerPanel icon_sheet in output:\n{stdout}"
    );
}

#[test]
fn action_bar_icon_sheet_unresolved_exits_1() {
    let (code, stdout) = validate("bad_ui_texture_keys");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("ActionBar") && stdout.contains("missing_bar_icons"),
        "expected the missing ActionBar icon_sheet in output:\n{stdout}"
    );
}

#[test]
fn action_bar_slot_icon_unresolved_exits_1() {
    let (code, stdout) = validate("bad_ui_texture_keys");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("slot[0]") && stdout.contains("missing_slot_icon"),
        "expected the missing ActionBar slot icon in output:\n{stdout}"
    );
}

#[test]
fn world_stat_bar_icon_sheet_unresolved_exits_1() {
    let (code, stdout) = validate("bad_world_stat_bar_icon_sheet");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("world_stat_bar Icon") && stdout.contains("missing_heart_icons"),
        "expected the missing world_stat_bar Icon icon_sheet in output:\n{stdout}"
    );
}

#[test]
fn world_stat_bar_texture_sheet_unresolved_exits_1() {
    let (code, stdout) = validate("bad_world_stat_bar_texture_sheet");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("world_stat_bar Textured") && stdout.contains("missing_bar_sheet"),
        "expected the missing world_stat_bar Textured texture_sheet in output:\n{stdout}"
    );
}

/// `target_indicator.texture` is a `decals` key despite the field name -- confirmed by reading
/// `scene_loader.rs`'s own "unknown decal key" runtime warning before writing this check, since
/// an earlier (uncommitted) claim that this resolves against `.textures` turned out to be wrong.
#[test]
fn target_indicator_texture_unresolved_exits_1() {
    let (code, stdout) = validate("bad_target_indicator_texture");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("target_indicator") && stdout.contains("missing_ring_decal")
            && stdout.contains("decals"),
        "expected the missing target_indicator decal key in output:\n{stdout}"
    );
}

/// `CameraModeDef::Party(_)` authored directly on a player prefab has no meaning for a single
/// player -- `entity_spawner.rs` silently falls back to Orbit at runtime.
#[test]
fn camera_mode_party_on_player_prefab_exits_1() {
    let (code, stdout) = validate("bad_camera_mode_party_on_player");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("solo_player") && stdout.contains("Party(...)"),
        "expected the Party-on-player-prefab error in output:\n{stdout}"
    );
}

/// A flycam-tagged prefab's `camera_mode` is only rejected by `scene_loader.rs`'s flycam-spawn
/// match arm if it isn't `Flycam(...)` -- that arm already `warn!`s and falls back to
/// `FlyCamDef::default()`; this is the design-time counterpart to that existing runtime warn.
#[test]
fn flycam_prefab_wrong_camera_mode_exits_1() {
    let (code, stdout) = validate("bad_flycam_wrong_camera_mode");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("confused_flycam") && stdout.contains("not") && stdout.contains("Flycam"),
        "expected the flycam-wrong-camera_mode error in output:\n{stdout}"
    );
}

#[test]
fn orbit_button_and_character_rotate_button_unrecognized_exits_1() {
    let (code, stdout) = validate("bad_orbit_buttons");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("orbit_button") && stdout.contains("\"Middle\""),
        "expected the unrecognised orbit_button in output:\n{stdout}"
    );
    assert!(
        stdout.contains("character_rotate_button"),
        "expected the unrecognised character_rotate_button in output:\n{stdout}"
    );
}

/// `FlyCamDef.look_button` is an unchecked vocabulary field (same shape as `orbit_button`), but
/// the movement keys are the more severe sibling debug-detective found alongside it: they go
/// through `InputMap::parse_key(..).unwrap_or(KeyCode::KeyW)` with NO warning at all, not even at
/// runtime -- the most silent authoring mistake this whole batch closes.
#[test]
fn flycam_look_button_and_movement_key_unrecognized_exits_1() {
    let (code, stdout) = validate("bad_flycam_vocab");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("look_button") && stdout.contains("\"Middle\""),
        "expected the unrecognised look_button in output:\n{stdout}"
    );
    assert!(
        stdout.contains("forward") && stdout.contains("NotAKey"),
        "expected the unrecognised forward key in output:\n{stdout}"
    );
}

/// Positive control: a valid Orbit config with `orbit_button: "None"` (a real, working opt-out)
/// and a valid Flycam config must not false-positive.
#[test]
fn valid_camera_mode_vocab_exits_0() {
    let (code, stdout) = validate("valid_camera_mode_vocab");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// System-architect finding: the legacy `components.camera` field (superseded by, but still
/// live alongside, `camera_mode: Orbit(...)`) carries the identical `orbit_button` vocabulary and
/// is in practice the DOMINANT authoring surface (`local_coop_demo` alone authors 12 `camera:`
/// blocks and 2 `camera_mode: Orbit(...)` blocks) -- a `camera_mode`-only check would have missed
/// almost every real occurrence of this mistake.
#[test]
fn legacy_camera_field_orbit_button_unrecognized_exits_1() {
    let (code, stdout) = validate("bad_legacy_camera_orbit_button");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("\"solo_player\"") && stdout.contains("orbit_button \"Middle\""),
        "expected the unrecognised legacy-camera orbit_button in output:\n{stdout}"
    );
}

/// Debug-detective finding: the legacy `components.flycam` field is resolved by the identical
/// runtime parsers as `camera_mode: Flycam(...)` (`entity_spawner.rs`/`scene_loader.rs` both fall
/// back to it when `camera_mode` is unset) and ships in 2 real projects
/// (`foliage_demo`/`dynamic_animation_control`) that author `flycam:` with no `camera_mode` at
/// all -- a `camera_mode`-only check reaches none of that.
#[test]
fn legacy_flycam_field_vocab_unrecognized_exits_1() {
    let (code, stdout) = validate("bad_legacy_flycam_vocab");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("look_button") && stdout.contains("\"Middle\""),
        "expected the unrecognised legacy-flycam look_button in output:\n{stdout}"
    );
    assert!(
        stdout.contains("forward") && stdout.contains("NotAKey"),
        "expected the unrecognised legacy-flycam forward key in output:\n{stdout}"
    );
}

/// Debug-detective finding: the movement-key message must name the REAL per-field runtime
/// default, not hardcode "KeyW" for all six fields -- `down`'s actual fallback is `KeyQ`.
#[test]
fn flycam_movement_key_message_names_correct_default_exits_1() {
    let (code, stdout) = validate("bad_flycam_movement_key_down");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("down") && stdout.contains("NotAKey") && stdout.contains("KeyQ"),
        "expected the down key's REAL fallback (KeyQ, not KeyW) named in output:\n{stdout}"
    );
    assert!(
        !stdout.contains("falls back to KeyW"),
        "must not claim the down key falls back to KeyW -- its real default is KeyQ:\n{stdout}"
    );
}

/// Debug-detective finding: `ActionBarDef.icon_sheet: Some("")` is a documented, runtime-legitimate
/// way to say "no bar-level default sheet" (`scene_loader.rs` filters it identically to `None`) --
/// must not false-positive as a missing texture key.
#[test]
fn action_bar_icon_sheet_empty_string_is_not_a_missing_key_exits_0() {
    let (code, stdout) = validate("valid_action_bar_icon_sheet_empty");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// Debug-detective finding: `IconButtonDef.icon_on`/`icon_off` are required, non-`Option` texture
/// keys resolved with zero runtime warning on a miss (`scene_loader.rs`) -- every `IconButton` in
/// every scene authors both, making this the family's highest-density unchecked surface.
#[test]
fn icon_button_icon_on_and_icon_off_unresolved_exits_1() {
    let (code, stdout) = validate("bad_icon_button_icons");
    assert_eq!(code, 1, "expected exit 1, got {code}");
    assert!(
        stdout.contains("icon_on") && stdout.contains("missing_audio_off"),
        "expected the missing icon_on texture key in output:\n{stdout}"
    );
    assert!(
        stdout.contains("icon_off") && stdout.contains("missing_audio_on"),
        "expected the missing icon_off texture key in output:\n{stdout}"
    );
}

// ── GameSceneV2::validate() wiring + nested UI ids ────────────────────────────

#[test]
fn duplicate_ui_id_across_nested_group_exits_1() {
    let (code, stdout) = validate("duplicate_nested_ui_id");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("Duplicate UI element id") && stdout.contains("ui[1].children[0]"),
        "the duplicate must be reported with its UI path:\n{stdout}");
}

#[test]
fn idless_groups_exit_0() {
    let (code, stdout) = validate("idless_group_ok");
    assert_eq!(code, 0, "id-less Groups are pure layout wrappers and must validate, got {code}:\n{stdout}");
}

// ── Group layout diagnostics ──────────────────────────────────────────────────

#[test]
fn group_negative_gap_exits_1() {
    let (code, stdout) = validate("group_negative_gap");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("gap must be a finite number") && stdout.contains("ui[0]"), "{stdout}");
}

#[test]
fn group_inert_justify_is_a_strict_warning_only() {
    let (code, stdout) = validate("group_inert_justify");
    assert_eq!(code, 0, "an inert-but-legal layout setting must not fail a normal validate:\n{stdout}");
    let (code, stdout) = validate_strict("group_inert_justify");
    assert_eq!(code, 1, "--strict must surface it:\n{stdout}");
    assert!(stdout.contains("SpaceBetween") && stdout.contains("ui[0]"), "{stdout}");
}

/// An `ActionBar` nested in a `Group` must still be covered by the cross-bar duplicate-key check
/// (every `scene.ui` scan goes through `walk_ui_nodes`).
#[test]
fn nested_action_bar_duplicate_key_across_bars_exits_1() {
    let (code, stdout) = validate("group_nested_duplicate_action_bar");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("bar_a") && stdout.contains("bar_b") && stdout.contains("both resolve to"), "{stdout}");
}

/// `ProjectConfig.ui_scale` invariants flow through `ProjectConfig::validate()` into the CLI, so a
/// project that would log an error at load fails `ironhold validate` instead (responsive_ui Phase 2).
#[test]
fn ui_scale_min_greater_than_max_exits_1_with_the_fix() {
    let (code, stdout) = validate("bad_ui_scale_min_gt_max");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(
        stdout.contains("ui_scale.min_scale (1.5) > ui_scale.max_scale (1): swap them"),
        "expected the swap-them message in output:\n{stdout}"
    );
}

#[test]
fn ui_scale_non_positive_reference_exits_1() {
    let (code, stdout) = validate("bad_ui_scale_reference");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("ui_scale.reference"), "expected the reference message in output:\n{stdout}");
}

#[test]
fn good_ui_scale_exits_0() {
    let (code, stdout) = validate("good_ui_scale");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}
// -- SetUiVisible (ui_set_visible.md) --

#[test]
fn good_set_ui_visible_exits_0() {
    // `hud_b` only exists in a second scene: valid, `global_on` is project-wide.
    let (code, stdout) = validate("good_set_ui_visible");
    assert_eq!(code, 0, "expected exit 0, got {code}:
{stdout}");
}

#[test]
fn set_ui_visible_unknown_id_exits_1_including_actionbar_slot_actions() {
    let (code, stdout) = validate("bad_set_ui_visible_unknown_id");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(stdout.contains("\"hud_typo\" matches no UI node"), "{stdout}");
    assert!(stdout.contains("\"slot_typo\" matches no UI node"), "slot do_actions must be scanned:
{stdout}");
    assert!(stdout.contains("SetUiVisible has an empty id"), "{stdout}");
    assert!(stdout.contains("(Groups and leaves need a non-empty id"), "message text must be a single clean sentence:
{stdout}");
}

#[test]
fn set_ui_visible_group_containing_panel_exits_1() {
    let (code, stdout) = validate("bad_set_ui_visible_panel");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(stdout.contains("contains InventoryPanel \"inv\"; panels open and close with OpenInventory/CloseInventory"), "{stdout}");
}

#[test]
fn set_ui_visible_group_containing_action_bar_exits_1() {
    let (code, stdout) = validate("bad_set_ui_visible_action_bar");
    assert_eq!(code, 1, "expected exit 1, got {code}:
{stdout}");
    assert!(stdout.contains("contains ActionBar \"skill_bar\"") && stdout.contains("keys would keep firing"), "{stdout}");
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
    // (The human output prints messages, not check codes: the negative check reads the message text of `seats_share_key`.)
    assert!(stdout.contains("seat p2 is used in scene") && !stdout.contains("both use"), "{stdout}");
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

/// `join_key_collides_with_seat` (strict): the key whose trigger runs JoinPlayer (any open seat) or JoinPlayerBySeat (exactly that seat) is also a key of a
/// joining seat. The passing twin moves the seat's key.
#[test]
fn the_join_key_colliding_with_a_joining_seats_key_is_a_strict_warning() {
    let (code, stdout) = validate_strict("join_key_collides_with_seat");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("key KeyJ runs JoinPlayer in scene \"main\" and is also a key of seat p3 (turn_left)")
            && stdout.contains("pressing it moves p3's player and joins again"),
        "{stdout}"
    );
    assert!(!stdout.contains("press does both"), "excluded from the generic collision check:\n{stdout}");
    for clean in ["join_key_free_of_seats", "join_only_seat_valid"] {
        let (code, stdout) = validate_strict(clean);
        assert_eq!(code, 0, "{clean}:\n{stdout}");
    }
    // A per-seat join is exact: JoinPlayerBySeat("p3") on the key seat p3 uses collides; the same rule on a key only seat p4 uses does not name a join.
    let (code, stdout) = validate_strict("join_key_by_seat_collides");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("key KeyJ runs JoinPlayerBySeat(\"p3\") in scene \"main\" and is also a key of seat p3 (turn_left)"), "{stdout}");
    let (code, stdout) = validate_strict("join_key_by_seat_other_seat");
    assert_eq!(code, 1, "the key still moves seat p4: a plain key collision:\n{stdout}");
    assert!(!stdout.contains("runs JoinPlayerBySeat"), "the join key is p3's, seat p4's key is not a join collision:\n{stdout}");
    assert!(stdout.contains("seat p4") && stdout.contains("press does both"), "{stdout}");
}

/// `components.controls` / `target_range` on a prefab that is not a player (strict); on a player they are fine.
#[test]
fn controls_on_a_prop_is_a_strict_warning() {
    let (code, stdout) = validate_strict("controls_on_non_player");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("prefab \"crate\": components.controls and components.target_range only mean something on a player"), "{stdout}");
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

// ── S1b-1b review fixes: Decisions 6-8, target_range, the query from the seats a project uses ─────────────────────────────

/// Two seats that each write their own keys are clean under `--strict` (the `seats_share_strafe_mouse_button` check went with `strafe_mouse_button`).
#[test]
fn two_seats_with_their_own_keys_are_strict_clean() {
    let (code, stdout) = validate_strict("seat_inputs_two_seats_valid");
    assert_eq!(code, 0, "{stdout}");
}

/// Decision 7: a scene with join slots whose placed seats keep the default controller (`join_scene_seat_seeds_pad`, strict). Writing `gamepad:` silences it.
#[test]
fn a_join_scene_whose_placed_seats_keep_the_default_controller_is_a_strict_warning() {
    let (code, stdout) = validate("join_scene_seat_seeds_pad");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("join_scene_seat_seeds_pad");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\" lets players join, but seat p1 and p2 keep the default controller (no gamepad: written); a newcomer's controller can bind to such a seat instead of joining. Write gamepad: None on a keyboard seat, or the controller number you mean."),
        "{stdout}"
    );
    let (code, stdout) = validate_strict("join_only_seat_valid");
    assert_eq!(code, 0, "gamepad: None written on the placed seats:\n{stdout}");
}

/// `components.target_range` must be a number above 0 (an error, like `aim_target.range`).
#[test]
fn a_zero_target_range_is_an_error() {
    let (code, stdout) = validate("invalid_target_range");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("prefab \"test_player\": components.target_range 0 must be a number above 0 -- otherwise target_next never finds a target") || stdout.contains("components.target_range 0 must be a number above 0"), "{stdout}");
    let (code, stdout) = validate_strict("controls_on_player_valid");
    assert_eq!(code, 0, "a valid range is fine:\n{stdout}");
}

/// `query bindings` shows the seats the project uses: p1 up to the highest used seat, a used seat without an entry with a marker and the defaults, and
/// only the prefabs placed in that seat.
#[test]
fn query_bindings_shows_the_seats_the_project_uses_and_marks_a_seat_without_an_entry() {
    let (code, stdout) = query_bindings("seat_unconfigured", false);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("seat p1  (controls: ThirdPerson, used by coop_player_a)"), "{stdout}");
    assert!(stdout.contains("seat p2  (controls: ThirdPerson, used by coop_player_b, no seat_inputs entry: defaults)"), "{stdout}");
    assert!(!stdout.contains("seat p3"), "only seats up to the highest used one:\n{stdout}");
    let p2 = stdout.split("seat p2").nth(1).unwrap();
    assert!(p2.lines().any(|l| l.trim_start().starts_with("forward") && l.contains("KeyW") && l.contains("default")), "{stdout}");
    let (code, stdout) = query_bindings("seat_unconfigured", true);
    assert_eq!(code, 0, "{stdout}");
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!((arr[0]["seat"].as_str(), arr[0]["has_entry"].as_bool()), (Some("p1"), Some(true)));
    assert_eq!((arr[1]["seat"].as_str(), arr[1]["has_entry"].as_bool()), (Some("p2"), Some(false)));
}

/// `seat_gap` counts a scene's open seats as filled: players in p1 and p2 plus an open p4 leave p3 empty (the joiner would land in a later quadrant),
/// while an open p3 right after p2 is no gap.
#[test]
fn an_open_seat_after_a_gap_is_a_seat_gap_warning() {
    let (code, stdout) = validate_strict("seat_gap_open_seat");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\" fills seat p4 but leaves p3 empty; the viewports stay next to each other, so the viewport of the seat p4 player is labelled P4; seat p3 has no seats: entry, so nobody can join it later either. Fill the gap, open it in seats:, or move the player down"),
        "{stdout}"
    );
    assert!(!stdout.contains("later quadrant"), "the gap cannot be joined later: no such claim:\n{stdout}");
    let (code, stdout) = validate_strict("join_only_seat_valid");
    assert_eq!(code, 0, "an open p3 right after p2 is no gap and the fixture is otherwise clean:\n{stdout}");
}

/// `ironhold query actions` lists `JoinPlayerBySeat` next to `JoinPlayer`.
#[test]
fn query_actions_lists_join_player_by_seat() {
    let out = ironhold().args(["query", "actions"]).arg(fixture("join_by_seat_valid")).output().expect("run ironhold");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("JoinPlayerBySeat"), "{stdout}");
}

/// The open-seat problems come from core's `check_open_seats`, the function the scene load warns from: a prefab whose model is not in the asset catalog,
/// and a prefab tagged both player and flycam, are dropped at runtime and reported here.
#[test]
fn an_open_seat_prefab_with_a_missing_model_or_a_flycam_tag_exits_1() {
    let (code, stdout) = validate("bad_open_seat_model_missing");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 names prefab \"coop_player_c\" whose model \"gone_model\" is not in the asset catalog, so nobody can join there. Fix the model key of the prefab"),
        "{stdout}"
    );
    let (code, stdout) = validate("bad_open_seat_flycam_prefab");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 names prefab \"coop_player_c\", which is tagged both player and flycam (it spawns as a flycam, not a player), so a hot join there is refused. Use a plain player prefab for seat p3"),
        "{stdout}"
    );
}

/// A seat that is both placed and listed is not open: `JoinPlayerBySeat` for it is `join_seat_not_open` (next to the `duplicate_seat` of the entry).
#[test]
fn a_join_by_seat_for_a_seat_a_placed_player_holds_is_join_seat_not_open() {
    let (code, stdout) = validate("bad_join_seat_held_and_listed");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("JoinPlayerBySeat(\"p2\") names seat p2, but no scene in this project opens it (no usable seats: entry for p2: a seat a placed player holds is not open), so the join is always refused."),
        "{stdout}"
    );
    assert!(stdout.contains("seat p2 is filled twice in scene \"main\" (entity player_02 and an open seat entry in seats:)"), "{stdout}");
}

/// `coop_player_joined_unknown_seat` (strict): a `coop.player_joined:<suffix>` binding must name a seat (`p1` to `p4`) that some scene opens in `seats:`;
/// the bare `coop.player_joined` is always fine.
#[test]
fn a_player_joined_binding_for_an_unknown_or_unopened_seat_is_a_strict_warning() {
    let (code, stdout) = validate("coop_player_joined_bad_suffix");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("coop_player_joined_bad_suffix");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("binding \"coop.player_joined:3\": \"3\" is not a seat, so the event never fires. Name a seat exactly as in seats: (\"p1\" to \"p4\"), e.g. \"coop.player_joined:p3\""),
        "{stdout}"
    );
    assert!(
        stdout.contains("binding \"coop.player_joined:p4\": no scene in this project opens seat p4 in seats:, so nobody ever joins it and the event never fires. Add a seats: entry for p4, or bind the seat a scene opens"),
        "{stdout}"
    );
    let (code, stdout) = validate_strict("coop_player_joined_valid");
    assert_eq!(code, 0, "p3 is opened by the scene and the bare event is always fine:\n{stdout}");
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
        stdout.contains("seat_inputs: seat p1: forward \"KeyWW\" is not a recognised key name"),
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

/// `--strict`: `turn_left`/`strafe_left` on one key (turn and strafe at once), an empty-string binding,
/// and a movement key that is also an action-bar slot key (`KeyE`) in a scene using that player.
#[test]
fn strict_input_map_binding_warnings() {
    let (code, stdout) = validate_strict("strict_input_map_bindings");
    assert_eq!(code, 1, "expected exit 1 (strict warnings), got {code}:
{stdout}");
    assert!(
        stdout.contains("seat p1: strafe_left and turn_left are both bound to \"ArrowLeft\" -- one key press triggers both actions"),
        "expected the duplicate turn_left/strafe_left warning:
{stdout}"
    );
    assert!(
        stdout.contains("seat_inputs: seat p1: jump is an empty string -- it is treated as an unrecognised key, so the binding is silently ignored"),
        "expected the empty-string binding warning:
{stdout}"
    );
    assert!(
        stdout.contains("seat p1 (entity player_01): strafe_right \"KeyE\" is also ActionBar \"skill_bar\" slot \"KeyE\" -- one key press does both"),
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
    assert!(line("strafe_left").contains("KeyA") && line("strafe_left").contains("default"), "{}", line("strafe_left"));
    assert!(line("strafe_right").contains("KeyC") && line("strafe_right").contains("seat_inputs"), "{}", line("strafe_right"));
    assert!(line("turn_left").contains("KeyQ") && line("turn_left").contains("default"), "{}", line("turn_left"));
    assert!(line("turn_right").contains("KeyE") && line("turn_right").contains("default"), "{}", line("turn_right"));
    assert!(line("forward").contains("KeyW") && line("forward").contains("default"), "{}", line("forward"));
    assert!(line("run_mode").contains("Toggle") && line("run_mode").contains("seat_inputs"), "{}", line("run_mode"));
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
        .any(|b| b["field"] == "strafe_right" && b["source"] == "seat_inputs"));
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

/// A mouse slot without a capturing first-person player never fires; an `aim_target` with nothing targetable has nothing to aim at.
#[test]
fn strict_aim_and_mouse_wiring_warnings() {
    let (code, stdout) = validate_strict("strict_aim_mouse_wiring");
    assert_eq!(code, 1, "expected exit 1 (strict warnings), got {code}:\n{stdout}");
    assert!(stdout.contains("so the slot never fires"), "{stdout}");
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
fn open_seats_without_a_grid_layout_exit_1() {
    let (code, stdout) = validate("bad_open_seat_needs_grid");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 can never be joined: a hot join needs screen_layout: Split(orientation: Grid) and this scene has none. Add the Grid layout, or remove the seats: entries"),
        "{stdout}"
    );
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
fn open_seats_need_two_placed_players_in_a_grid_layout() {
    // Grid layout, but the scene places 0 or 1 players: the runtime resets the split resources below 2 placed players, so no
    // join can ever happen.
    for fixture in ["bad_join_grid_zero_players", "bad_join_grid_one_player"] {
        let (code, stdout) = validate(fixture);
        assert_eq!(code, 1, "{fixture}: expected exit 1, got {code}:\n{stdout}");
        assert!(
            stdout.contains("scene \"main\": open seat p3 can never be joined: a hot join needs screen_layout: Split(orientation: Grid) and at least 2 players placed in entities: (this scene places")
                && stdout.contains("Place a second player, or remove the seats: entries"),
            "{fixture}: says what a hot join needs and the fix:\n{stdout}"
        );
    }
    // A flycam entity suppresses every player camera, so a join cannot happen there either.
    let (code, stdout) = validate("bad_join_grid_with_flycam");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("scene \"main\": open seat p3 can never be joined: this scene has a flycam entity, and a hot join needs player cameras. Remove the flycam, or remove the seats: entries"),
        "{stdout}"
    );
}

#[test]
fn open_seats_with_two_placed_players_in_a_grid_layout_are_joinable() {
    // Positive control: 2 placed players, Grid, a valid join prefab and its spawn point.
    let (code, stdout) = validate("valid_join_player_spawn_point");
    assert_eq!(code, 0, "{stdout}");
    // No open seats at all: a Vertical split is fine.
    let (code, stdout) = validate("open_seats_empty");
    assert_eq!(code, 0, "an empty seats: list on a Vertical split is fine:\n{stdout}");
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
    assert!(stdout.contains("open seats (seats:) need 2 placed players"), "no `use Single` advice next to open seats:\n{stdout}");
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

// ── CameraConfig.recenter (third_person_camera_controls, Phase A) ──────────────

/// `delay_secs < 0` and `speed_deg <= 0` are hard errors (the camera would never settle or swing the wrong way).
#[test]
fn recenter_out_of_range_is_an_error() {
    let (code, stdout) = validate("bad_recenter_range");
    assert_eq!(code, 1, "expected exit 1, got {code}:\n{stdout}");
    assert!(stdout.contains("recenter.delay_secs -1"), "expected the delay_secs error:\n{stdout}");
    assert!(stdout.contains("recenter.speed_deg 0"), "expected the speed_deg error:\n{stdout}");
}

/// A valid recenter block on an Orbit player prefab is clean even under `--strict`.
#[test]
fn valid_recenter_passes_strict() {
    let (code, stdout) = validate_strict("clean_recenter");
    assert_eq!(code, 0, "expected exit 0, got {code}:\n{stdout}");
}

/// A first-person camera ignores `camera:`, so a recenter block there is a `--strict` warning, not an error.
#[test]
fn recenter_on_a_first_person_prefab_warns_in_strict() {
    let (code, stdout) = validate_strict("strict_recenter_first_person");
    assert_eq!(code, 1, "expected exit 1 (strict warning), got {code}:\n{stdout}");
    assert!(stdout.contains("recenter_ignored") || stdout.contains("camera.recenter is set"), "expected the recenter warning:\n{stdout}");
    let (plain, out) = validate("strict_recenter_first_person");
    assert_eq!(plain, 0, "the plain run must stay clean, got {plain}:\n{out}");
}

/// The one shared party camera of a `Shared` layout has no yaw offset, so recenter there is a `--strict` warning.
#[test]
fn recenter_in_a_shared_layout_scene_warns_in_strict() {
    let (code, stdout) = validate_strict("strict_recenter_shared");
    assert_eq!(code, 1, "expected exit 1 (strict warning), got {code}:\n{stdout}");
    assert!(stdout.contains("Shared") && stdout.contains("recenter"), "expected the Shared/recenter warning:\n{stdout}");
    let (plain, out) = validate("strict_recenter_shared");
    assert_eq!(plain, 0, "the plain run must stay clean, got {plain}:\n{out}");
}

/// A Fixed (or Follow) camera also ignores a `camera:` block, so recenter next to it is a `--strict` warning.
#[test]
fn recenter_on_a_fixed_camera_prefab_warns_in_strict() {
    let (code, stdout) = validate_strict("strict_recenter_fixed");
    assert_eq!(code, 1, "expected exit 1 (strict warning), got {code}:\n{stdout}");
    assert!(stdout.contains("camera_mode is Fixed(...)") && stdout.contains("recenter"), "expected the Fixed/recenter warning:\n{stdout}");
}

/// An Orbit preset with recenter in a `Shared` scene's `camera_modes:` registry is named in the warning, with the fix.
#[test]
fn recenter_in_a_shared_scene_preset_names_the_preset_and_the_fix() {
    let (code, stdout) = validate_strict("strict_recenter_shared_preset");
    assert_eq!(code, 1, "expected exit 1 (strict warning), got {code}:\n{stdout}");
    assert!(stdout.contains("orbit_back") && stdout.contains("use a Split or Single layout"), "expected the preset name and the fix:\n{stdout}");
}

/// The Shared-layout warning names the scene and the prefab and gives the fix.
#[test]
fn recenter_shared_warning_names_scene_prefab_and_fix() {
    let (_, stdout) = validate_strict("strict_recenter_shared");
    assert!(stdout.contains("test_player") && stdout.contains("main.scene.ron") && stdout.contains("use a Split or Single layout"), "{stdout}");
}

// ── Phase C: removed and renamed seat key fields get a hint ────────────────────────────────

#[test]
fn removed_left_right_strafe_mouse_button_and_renamed_look_fields_get_hints() {
    let (code, stdout) = validate("seat_inputs_removed_left");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("Unexpected field named `left`") && stdout.contains("write turn_left/turn_right (Q/E by default)"), "{stdout}");
    let (code, stdout) = validate("seat_inputs_removed_strafe_mouse_button");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("strafe_mouse_button") && stdout.contains("A/D) always strafe; hold the right mouse button"), "{stdout}");
    let (code, stdout) = validate("seat_inputs_renamed_look");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("look_left") && stdout.contains("renamed to camera_left, camera_right, camera_up, camera_down"), "{stdout}");
}

/// A mouse slot fires only while the cursor is captured, so the steer collision matters in a MIXED scene: a capturing first-person camera
/// (here a `camera_modes:` preset) plus an Orbit player whose `character_rotate_button` (default Right) is the slot's button.
#[test]
fn strict_mouse_slot_on_the_steer_button_in_a_mixed_scene_warns() {
    let (code, stdout) = validate_strict("strict_mouse_slot_steers");
    assert_eq!(code, 1, "expected exit 1 (strict warning), got {code}:\n{stdout}");
    assert!(
        stdout.contains("slot \"KeyG\" uses the right mouse button, which also steers the character (character_rotate_button); one click both steers and fires. Use mouse_button: \"Middle\", or set character_rotate_button: None"),
        "{stdout}"
    );
    assert!(!stdout.contains("never fires"), "a capturing camera exists, so the slot can fire:\n{stdout}");
}

/// An orbit-only scene has no capturing camera: the slot never fires, so the warning names that (with the fix) and does not claim a steer collision.
#[test]
fn a_mouse_slot_in_an_orbit_only_scene_warns_it_never_fires_not_that_it_steers() {
    let (code, stdout) = validate_strict("mouse_slot_orbit_only");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("ActionBar \"skill_bar\" slot \"KeyG\" uses mouse_button \"Right\", but no player camera in this scene captures the cursor (a FirstPerson camera with capture_cursor: true), so the slot never fires. Give the player a captured first-person camera, or use a key"),
        "{stdout}"
    );
    assert!(!stdout.contains("steers the character"), "{stdout}");
}

/// `character_rotate_button: "Either"` means Left or Right: a Middle slot in a mixed scene does not collide.
#[test]
fn a_middle_button_slot_does_not_collide_with_an_either_steer_button() {
    let (code, stdout) = validate_strict("mouse_slot_middle_with_either_steer");
    assert_eq!(code, 0, "{stdout}");
}

// ── Phase B: camera reset (R3 by default, optional key) ───────────────────────────────────

/// Two seats writing the same `camera_reset` key reset both cameras: `seats_share_key` (an error) through `KeyRole::ALL`.
#[test]
fn two_seats_on_one_camera_reset_key_is_a_seats_share_key_error() {
    let (code, stdout) = validate("seats_share_camera_reset");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("seats p1 and p2 both use KeyN for camera_reset in scene \"main\" (both write it)"), "{stdout}");
}

/// An action-bar slot `gamepad_key` on a seat's own pad button (the default camera reset, R3) is one press that does both.
#[test]
fn a_slot_gamepad_key_on_the_seats_camera_reset_button_is_a_strict_warning_and_none_frees_it() {
    let (code, stdout) = validate_strict("strict_pad_slot_collision");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("gamepad_camera_reset RightThumb (R3) is also ActionBar \"hud_bar\" slot \"KeyV\" gamepad_key -- one button press does both"),
        "{stdout}"
    );
    let (code, stdout) = validate_strict("pad_reset_freed_for_a_slot");
    assert_eq!(code, 0, "gamepad_camera_reset: None frees R3:\n{stdout}");
}

/// `global_claimed_gamepad_bindings` on R3 collides with the seat's default camera reset; `None` frees it.
#[test]
fn a_claimed_gamepad_binding_on_the_camera_reset_button_is_flagged_and_none_frees_it() {
    let (code, stdout) = validate_strict("strict_claimed_pad_collision_with_reset");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("collides with seat p1 gamepad_camera_reset"), "{stdout}");
    let (code, stdout) = validate_strict("claimed_pad_reset_freed");
    assert_eq!(code, 0, "{stdout}");
}

/// `query bindings` lists every pad role (including the new one) and every key role (including `camera_reset`).
#[test]
fn query_bindings_shows_the_pad_buttons_and_the_camera_reset() {
    let (code, stdout) = query_bindings("pad_reset_freed_for_a_slot", false);
    assert_eq!(code, 0, "{stdout}");
    let line = |field: &str| stdout.lines().find(|l| l.trim_start().starts_with(field)).unwrap_or_else(|| panic!("no {field} row:\n{stdout}")).to_string();
    assert!(line("gamepad_jump").contains("South") && line("gamepad_jump").contains("default"), "{}", line("gamepad_jump"));
    assert!(line("gamepad_camera_reset").contains("(unbound)") && line("gamepad_camera_reset").contains("seat_inputs"), "{}", line("gamepad_camera_reset"));
    assert!(line("camera_reset").contains("(unbound)"), "{}", line("camera_reset"));
    let (_, stdout) = query_bindings("strict_pad_slot_collision", false);
    assert!(stdout.lines().any(|l| l.trim_start().starts_with("gamepad_camera_reset") && l.contains("RightThumb") && l.contains("default")), "{stdout}");
}

/// `duplicate_pad_button`: two of a seat's pad roles on one button (here run and the default camera reset, R3). `None` on one of them is clean.
#[test]
fn two_pad_roles_on_one_button_are_a_strict_warning_and_none_frees_it() {
    let (code, stdout) = validate_strict("strict_duplicate_pad_button");
    assert_eq!(code, 1, "{stdout}");
    assert!(
        stdout.contains("seat p1: gamepad_run and gamepad_camera_reset are both bound to RightThumb (R3) -- one button press triggers both actions"),
        "{stdout}"
    );
    let (code, stdout) = validate_strict("duplicate_pad_button_freed");
    assert_eq!(code, 0, "{stdout}");
}

/// The camera reset only exists on an Orbit camera: a first-person seat is not told to free R3 for a slot.
#[test]
fn a_first_person_seat_with_a_slot_on_r3_gets_no_pad_warning() {
    let (code, stdout) = validate_strict("fp_seat_slot_on_r3_is_clean");
    assert_eq!(code, 0, "R3 does nothing for a first-person seat, so there is nothing to collide with:\n{stdout}");
}

/// A player created by `Action::Spawn` (not placed in the scene) is checked for the slot collision as well.
#[test]
fn a_spawned_players_pad_button_on_a_slot_is_flagged() {
    let (code, stdout) = validate_strict("strict_pad_slot_collision_spawned_player");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("gamepad_camera_reset RightThumb (R3) is also ActionBar \"hud_bar\" slot \"KeyV\" gamepad_key"), "{stdout}");
    assert_eq!(stdout.matches("hud_bar").count(), 1, "reported once:\n{stdout}");
}

// ── Stick filter: gamepad_deadzone split into left_stick_deadzone / right_stick_deadzone ────────

#[test]
fn the_removed_gamepad_deadzone_field_gets_a_hint_that_names_the_two_new_fields() {
    let (code, stdout) = validate("seat_inputs_removed_gamepad_deadzone");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("gamepad_deadzone") && stdout.contains("split into left_stick_deadzone (default 0.15) and right_stick_deadzone (default 0.22)") && stdout.contains("keep about the same zone"), "{stdout}");
}

#[test]
fn query_bindings_shows_the_effective_stick_zones_and_where_they_came_from() {
    let (code, stdout) = query_bindings("seat_inputs_stick_zones", false);
    assert_eq!(code, 0, "{stdout}");
    let line = |field: &str| stdout.lines().find(|l| l.trim_start().starts_with(field)).unwrap_or_else(|| panic!("no {field} row:\n{stdout}")).to_string();
    assert!(line("left_stick_deadzone").contains("0.15") && line("left_stick_deadzone").contains("default"), "{}", line("left_stick_deadzone"));
    assert!(line("right_stick_deadzone").contains("0.3") && line("right_stick_deadzone").contains("seat_inputs"), "{}", line("right_stick_deadzone"));
}

#[test]
fn query_bindings_marks_a_zone_that_equals_the_default_as_authored_when_written() {
    let (code, stdout) = query_bindings("seat_inputs_stick_zone_written_default", false);
    assert_eq!(code, 0, "{stdout}");
    let line = |field: &str| stdout.lines().find(|l| l.trim_start().starts_with(field)).unwrap_or_else(|| panic!("no {field} row:\n{stdout}")).to_string();
    assert!(line("left_stick_deadzone").contains("0.15") && line("left_stick_deadzone").contains("seat_inputs"), "written 0.15 is authored: {}", line("left_stick_deadzone"));
    assert!(line("right_stick_deadzone").contains("0.22") && line("right_stick_deadzone").contains("default"), "{}", line("right_stick_deadzone"));
}

#[test]
fn a_very_large_stick_zone_is_a_strict_warning_with_the_reason() {
    let (code, stdout) = validate_strict("seat_inputs_stick_zone_huge");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("right_stick_deadzone 0.6 is a very large dead zone") && stdout.contains("less than half of the stick's travel"), "{stdout}");
}

// ── Menu focus: the scene's `default_focus` must name a Button / IconButton ─────────────────────

#[test]
fn an_unknown_or_non_button_default_focus_is_an_error() {
    let (code, stdout) = validate("bad_default_focus_unknown");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("default_focus \"nope_button\" is not the id of a Button or IconButton"), "{stdout}");
    assert!(stdout.contains("the buttons of this scene are: play_button, quit_button"), "the message lists the valid ids:\n{stdout}");
    let (code, stdout) = validate("bad_default_focus_not_a_button");
    assert_eq!(code, 1, "a Label id is not a button:\n{stdout}");
    assert!(stdout.contains("default_focus \"title_label\""), "{stdout}");
}

#[test]
fn a_default_focus_naming_a_nested_button_is_clean() {
    let (code, stdout) = validate_strict("default_focus_valid");
    assert_eq!(code, 0, "{stdout}");
}

#[test]
fn two_buttons_with_one_id_are_a_strict_warning() {
    let (code, stdout) = validate_strict("strict_duplicate_button_id");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("two buttons in this scene have the id \"play_button\""), "{stdout}");
}

#[test]
fn enter_or_an_arrow_in_a_key_binding_of_a_scene_with_buttons_is_a_strict_warning() {
    let (code, stdout) = validate_strict("strict_menu_key_binding_enter");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("scene_key_bindings binds \"Enter\"") && stdout.contains("Use other keys for those bindings"), "{stdout}");
    let (code, stdout) = validate_strict("strict_menu_key_binding_global_arrow");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("global_key_bindings binds \"ArrowUp\""), "{stdout}");
    let (code, stdout) = validate_strict("menu_key_binding_other_key_is_clean");
    assert_eq!(code, 0, "{stdout}");
}

// ── Web-safe Quit: a Quit button needs `requires_quit: true` or an `app.quit_unsupported` rule ───

#[test]
fn a_quit_button_without_requires_quit_or_a_binding_is_a_strict_warning() {
    let (code, stdout) = validate_strict("strict_quit_button_unhandled");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("button \"quit_button\" runs Quit") && stdout.contains("requires_quit: true"), "{stdout}");
    // Plain validate stays clean: the warning is strict-only.
    let (code, stdout) = validate("strict_quit_button_unhandled");
    assert_eq!(code, 0, "{stdout}");
}

#[test]
fn a_quit_button_with_requires_quit_or_an_unsupported_binding_is_clean() {
    let (code, stdout) = validate_strict("quit_button_requires_quit_is_clean");
    assert_eq!(code, 0, "{stdout}");
    let (code, stdout) = validate_strict("quit_button_with_unsupported_binding_is_clean");
    assert_eq!(code, 0, "{stdout}");
}

#[test]
fn requires_quit_on_a_button_that_never_runs_quit_is_a_strict_warning() {
    let (code, stdout) = validate_strict("strict_requires_quit_without_quit");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("button \"quit_button\" has requires_quit: true but no rule in state_machine.ron runs Quit, so it would disappear on the web"), "{stdout}");
    // The positive case (a Quit button with requires_quit) stays clean.
    let (code, stdout) = validate_strict("quit_button_requires_quit_is_clean");
    assert_eq!(code, 0, "{stdout}");
}

#[test]
fn a_default_focus_on_a_requires_quit_button_is_a_strict_warning() {
    let (code, stdout) = validate_strict("strict_default_focus_requires_quit");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("default_focus \"quit_button\" has requires_quit: true, so it does not exist on the web"), "{stdout}");
}

#[test]
fn a_quit_reached_through_a_transition_counts_as_running_quit() {
    // The button's trigger takes a transition into a state whose entry_actions run Quit.
    let (code, stdout) = validate_strict("strict_quit_via_transition");
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("button \"quit_button\" runs Quit, which does nothing in a browser"), "{stdout}");
}

#[test]
fn an_unsupported_handler_counts_only_globally_or_in_the_quit_rules_own_state() {
    let (code, stdout) = validate_strict("quit_button_same_state_handler_is_clean");
    assert_eq!(code, 0, "a handler in the same state is enough:\n{stdout}");
    let (code, stdout) = validate_strict("quit_button_transition_handler_is_clean");
    assert_eq!(code, 0, "a transition from the same state on app.quit_unsupported is a handler too:\n{stdout}");
    let (code, stdout) = validate_strict("strict_quit_handler_in_wrong_state");
    assert_eq!(code, 1, "a handler in another state never fires where the Quit runs:\n{stdout}");
    assert!(stdout.contains("runs Quit, which does nothing in a browser"), "{stdout}");
}

#[test]
fn the_unsupported_handler_is_read_in_the_state_the_machine_is_in_after_a_transition() {
    // The FSM has already moved to the transition's target when `app.quit_unsupported` is read.
    for clean in ["quit_via_transition_handler_in_target_is_clean", "quit_rule_with_same_event_transition_handler_in_target_is_clean"] {
        let (code, stdout) = validate_strict(clean);
        assert_eq!(code, 0, "{clean}: a handler in the target state is enough:\n{stdout}");
    }
    for warns in ["strict_quit_via_transition_handler_only_in_source", "strict_quit_rule_with_same_event_transition_handler_only_in_source"] {
        let (code, stdout) = validate_strict(warns);
        assert_eq!(code, 1, "{warns}: a handler only in the source state never fires:\n{stdout}");
        assert!(stdout.contains("runs Quit, which does nothing in a browser"), "{stdout}");
    }
}
