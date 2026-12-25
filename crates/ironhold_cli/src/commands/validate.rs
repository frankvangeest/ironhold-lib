use std::collections::HashSet;
use std::path::Path;

use ironhold_core::capabilities::camera::MAX_SPLIT_PLAYERS;
use ironhold_core::capabilities::player::{PlayerSlot, PlayerSlots};
use ironhold_core::schema::SeatRef;
use ironhold_core::schema::catalog::DEFAULT_TARGET_RANGE;
use ironhold_core::schema::player::{ControlScheme, SeatInputsDef};
use ironhold_core::schema::scene_v2::SceneEntityDef;
use ironhold_core::schema::camera::CameraModeDef;
use ironhold_core::schema::catalog::{
    AssetCatalog, FlyCamDef, MerchantDef, PrefabCatalog, PrefabDef, PrefabKind, WorldStatBarStyle,
};
use ironhold_core::schema::backend::BackendConfig;
use ironhold_core::schema::items::ItemCatalog;
use ironhold_core::schema::scene_v2::{ui_layout_diagnostics, walk_ui_nodes, GameSceneV2, UiDiagnosticSeverity, UiNodeDef};
use ironhold_core::schema::player::{CameraConfig, InputMap, KeyRole, PadRole, RecenterWhen, ScreenLayoutDef, SplitOrientation};
use ironhold_core::schema::stats::StatCatalog;
use ironhold_core::schema::dialogue::{DialogueCondition, DialogueDef};
use ironhold_core::schema::material::MaterialKind;
use ironhold_core::schema::{Action, FsmTransition, ModelFixesAsset, ProjectConfig, StateMachineAsset};
use ironhold_core::runtime::scene_manager::load_failure::removed_field_hint;
use ironhold_core::runtime::scene_manager::open_seats::{check_open_seats, OpenSeatProblem};

use super::utils::{find_project_ron, glob_dir, rel, ron_from_str};
use crate::output::OutputMode;

// ── Internal data structures ──────────────────────────────────────────────────

struct FileResult {
    rel_path: String,
    errors: Vec<String>,
}

impl FileResult {
    fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
}

struct CrossFileError {
    source_file: String,
    message: String,
    error_type: &'static str,
}

struct StrictWarning {
    source_file: String,
    message: String,
    kind: &'static str,
}

struct ValidationRun {
    project_name: String,
    file_results: Vec<FileResult>,
    cross_errors: Vec<CrossFileError>,
    strict_warnings: Vec<StrictWarning>,
    all_valid: bool,
}

/// Everything `do_validate` parses for one project, bundled once and passed by (cheap, `Copy`)
/// value to `cross_file_checks`/`check_ui_trigger_reachability`/`strict_checks` instead of each
/// taking its own hand-picked subset of parameters. Grew organically, one field at a time, across
/// three unrelated features (`cli_validate_hardening.md`, `orphan_rule_check`,
/// `unreachable_trigger_panel_buttons`) until `strict_checks` alone reached 10 parameters —
/// this struct is that accumulated signature, named and collected in one place instead of
/// threaded positionally through every call site. `state_machine` carries its source path
/// (resolved by `resolve_logic_files` from `ProjectConfig.state_machine_path` --
/// falling back to the `"logic/state_machine.ron"` convention path only when
/// there's no `.project.ron` at all -- see that function's own doc comment) alongside the parsed
/// asset (the richest form any consumer needs — `strict_checks` uses both
/// halves; `check_ui_trigger_reachability` only needs the parsed asset and discards the path
/// itself, right after destructuring). Not every consumer uses every field — that's expected for
/// a shared context struct, not a code smell to fix.
///
/// `Copy` is sound only because every field is a shared borrow or `bool`; if a future field ever
/// needs to accumulate results (e.g. an owned `Vec` or a `&mut`), this derive has to go.
#[derive(Clone, Copy)]
struct LoadedProject<'a> {
    project_dir: &'a Path,
    project_config: Option<&'a ProjectConfig>,
    asset_catalog: Option<&'a AssetCatalog>,
    prefab_catalog: Option<&'a PrefabCatalog>,
    stat_catalog: Option<&'a StatCatalog>,
    item_catalog: Option<&'a ItemCatalog>,
    scenes: &'a [(String, GameSceneV2)],
    dialogues: &'a [(String, DialogueDef)],
    actions: &'a [(String, Action)],
    state_machine: Option<(&'a str, &'a StateMachineAsset)>,
    behaviors: &'a [(String, StateMachineAsset)],
    /// `true` iff `logic/state_machine.ron`/every `behaviors/*.behavior.ron`
    /// parsed without error. Gates `check_ui_trigger_reachability` and (combined with
    /// `scenes_parsed_cleanly`) `strict_checks`'s `orphan_binding` check — both skip entirely rather
    /// than fabricate a wave of secondary noise once a source file's bindings/transitions
    /// are entirely absent from the data they compare against.
    logic_files_parsed_cleanly: bool,
    /// `true` iff every `scenes/*.scene.ron` parsed without error. Only `strict_checks`'s
    /// `orphan_binding` check needs this half — a malformed scene silently drops its buttons from
    /// the reachable-trigger set, which could make an otherwise-live binding look orphaned; the
    /// forward `unreachable_trigger` check has no equivalent exposure (a dropped scene just
    /// contributes no buttons to check, not a false positive), so it doesn't gate on this.
    scenes_parsed_cleanly: bool,
    /// The project's `backend.ron` (resolved from `backend_path`, which has no convention-path fallback) and the path it
    /// was read from, for diagnostics. `None` when the project runs offline or the file failed to parse.
    backend: Option<&'a BackendConfig>,
    backend_source: &'a str,
}

// ── Public result type (used by watch) ───────────────────────────────────────

pub struct ValidateResult {
    pub all_valid: bool,
    pub file_count: usize,
    /// Flat list of error strings in "path: message" format.
    pub errors: Vec<String>,
}

// ── RON parsing ───────────────────────────────────────────────────────────────

/// `file_kind` names what is being parsed (`"prefab_catalog"`, `"scene"`, or `""` for any other file) and keys the
/// removed-field hint (`load_failure::removed_field_hint`), so a stray `split:` in a scene gets the scene hint and one in a
/// prefab catalog the prefab hint, never the other way round.
fn parse_file<T: serde::de::DeserializeOwned>(
    full_path: &Path,
    rel_path: &str,
    file_kind: &str,
    results: &mut Vec<FileResult>,
) -> Option<T> {
    let content = match std::fs::read_to_string(full_path) {
        Ok(c) => c,
        Err(e) => {
            results.push(FileResult {
                rel_path: rel_path.to_string(),
                errors: vec![format!("IO error: {e}")],
            });
            return None;
        }
    };
    match ron_from_str::<T>(&content) {
        Ok(val) => {
            results.push(FileResult { rel_path: rel_path.to_string(), errors: Vec::new() });
            Some(val)
        }
        Err(e) => {
            let mut message = format!("line {}, col {}: {}", e.span.start.line, e.span.start.col, e.code);
            // The same removed-field hint the error screen prints (one source, so the two texts cannot drift).
            if let ron::Error::NoSuchStructField { found, outer, .. } = &e.code {
                if let Some(hint) = removed_field_hint(file_kind, found, outer.as_deref()) {
                    message.push_str(&format!("\n  hint: {hint}"));
                }
            }
            results.push(FileResult { rel_path: rel_path.to_string(), errors: vec![message] });
            None
        }
    }
}

fn try_parse<T: serde::de::DeserializeOwned>(
    project_dir: &Path,
    rel_path: &str,
    file_kind: &str,
    results: &mut Vec<FileResult>,
) -> Option<T> {
    let full = project_dir.join(rel_path);
    if !full.exists() {
        return None;
    }
    parse_file(&full, rel_path, file_kind, results)
}

/// Resolves a project catalog whose path comes from an optional `ProjectConfig` field --
/// `asset_catalog`, `prefab_catalog`, `stats_path`, `items_path` are all treated identically by
/// the runtime's `project_loader.rs` (each just `.map()`'d into an asset load; no convention-path
/// fallback if unset -- an unset field means the runtime loads nothing at all for that catalog).
///
/// `validate` deliberately does NOT mirror that "nothing at all" runtime behavior when the field
/// is unset: it falls back to `convention_path` instead, via the same tolerant `try_parse` every
/// other convention-path file in this module already uses (silently `None` if that file doesn't
/// exist either -- e.g. every project without a stat system). This keeps every project-config-less
/// or field-less fixture/project validating exactly as before this catalog became configurable
/// (confirmed: no shipped project or existing test fixture has a stray, undeclared catalog file
/// sitting at a convention path it doesn't use, so the fallback is inert for existing content)
/// while still closing the actual reported gap: an explicitly *configured* path is honored exactly,
/// and a configured-but-missing path is a hard error (unlike a merely-absent convention-path file),
/// since the runtime unconditionally tries to load whatever's configured. `try_parse` alone can't
/// express that last distinction -- it silently returns `None` for a missing file with no
/// `FileResult` pushed at all, since it's designed for "this convention path might not apply to
/// this project," not "this configured path should exist."
///
/// A `--strict` warning (`unset_catalog_path_with_convention_file`, in `strict_checks`) reports the
/// one case this fallback deliberately leaves otherwise-silent: a real project with a convention-path
/// file on disk but no matching field set, which validates clean here while the runtime loads
/// nothing for it at all.
fn load_configured_catalog<T: serde::de::DeserializeOwned>(
    project_dir: &Path,
    field: Option<&str>,
    convention_path: &str,
    field_name: &str,
    results: &mut Vec<FileResult>,
) -> Option<T> {
    match field {
        Some(path) => parse_configured_path(project_dir, path, field_name, results),
        None => try_parse(project_dir, convention_path, field_name, results),
    }
}

/// Parses an explicitly-configured `.project.ron` path -- the shared "explicit path is
/// authoritative" contract every configurable-path field in this file uses (`asset_catalog`,
/// `prefab_catalog`, `stats_path`, `items_path`, `state_machine_path`, ...):
/// - A configured-but-missing path is a hard error, unlike a merely-absent convention-path file --
///   the runtime unconditionally tries to load whatever's configured, so `try_parse`'s silent
///   `None`-on-missing (designed for "this convention path might not apply to this project") is
///   the wrong contract here.
/// - A case/separator mismatch is reported but still parsed, not treated as missing -- a mis-cased
///   reference shouldn't also silently disable every downstream check that depends on this file
///   having loaded (a designer who fixes the casing shouldn't then be ambushed by a fresh wave of
///   unrelated errors that were there all along).
/// - A path already attempted by an earlier step this same run (any `rel_path` already in
///   `results`, regardless of what it was parsed as) is not re-parsed under a different type --
///   without this, e.g. a `state_machine_path` typo'd onto `prefabs/prefabs.ron` would be re-parsed as a
///   `StateMachineAsset`, fail, and report a perfectly valid file as broken (found live during
///   `configurable_logic_paths.md`'s review).
fn parse_configured_path<T: serde::de::DeserializeOwned>(
    project_dir: &Path,
    path: &str,
    field_name: &str,
    results: &mut Vec<FileResult>,
) -> Option<T> {
    if results.iter().any(|r| r.rel_path == path) {
        return None;
    }
    if !project_dir.join(path).is_file() {
        results.push(FileResult {
            rel_path: path.to_string(),
            errors: vec![format!("{field_name} in .project.ron does not exist on disk")],
        });
        return None;
    }
    if let Some(problem) = path_case_mismatch(project_dir, path) {
        results.push(FileResult {
            rel_path: path.to_string(),
            errors: vec![format!("{field_name} {problem}")],
        });
    }
    try_parse(project_dir, path, field_name, results)
}

/// Checks whether `authored_path` (relative to `project_dir`) resolves to the exact same path a
/// browser's case-sensitive HTTP file server would see. `Path::exists()`/`Path::join` are both
/// case-insensitive and separator-tolerant on Windows/NTFS, so an authored path with wrong case
/// or a backslash separator (e.g. `"Scenes\\Main.scene.ron"`) silently validates clean here while
/// 404ing in the actual WASM/browser build. Returns `Some(problem)` describing the mismatch, or
/// `None` if the path matches exactly or doesn't exist at all -- the caller's own
/// `exists()`/`is_file()` check already reports the latter case, so callers should only invoke
/// this after that check has passed.
/// Known non-coverage (deliberately left silent, i.e. treated as "no problem", rather than risking
/// a false positive): a `.`/`..`/empty path segment (e.g. `"scenes/../scenes/main.scene.ron"`,
/// `"scenes//main.scene.ron"`) bails out of the walk below via `?` before ever reaching the
/// mismatch comparison; no shipped project or fixture authors paths this way. Case-folding for the
/// exact-match fallback uses `str::to_lowercase` (full Unicode), but the *authored* string is
/// compared byte-for-byte, so a non-ASCII filename that differs only in Unicode normalization form
/// (NFC vs NFD, e.g. on a macOS volume) could still slip through as a false negative.
/// `tools/asset_checker/check.py`'s `find_case_mismatch` is an independent Python port of this
/// same logic (byte-exact match first, case-insensitive fallback, same `.`/`..`/empty
/// non-coverage) for `assets.ron`-only spot-checks without a Rust build -- keep the two in sync.
fn path_case_mismatch(project_dir: &Path, authored_path: &str) -> Option<String> {
    if authored_path.contains('\\') {
        return Some(
            "uses a backslash (`\\`) path separator — author with forward slashes (`/`) only; \
             Windows resolves either locally, but the web build serves assets over HTTP, which \
             only understands `/`"
                .to_string(),
        );
    }
    let mut current_dir = project_dir.to_path_buf();
    let mut real_components: Vec<String> = Vec::new();
    for component in authored_path.split('/') {
        let entries: Vec<_> = std::fs::read_dir(&current_dir).ok()?.flatten().collect();
        // Prefer a byte-exact match so a project that legitimately has both `Main.scene.ron` and
        // `main.scene.ron` on a case-sensitive filesystem never has its correct reference flagged
        // just because a case-insensitively-equal sibling also exists.
        let real_name = entries
            .iter()
            .find(|entry| entry.file_name().to_string_lossy() == component)
            .or_else(|| {
                entries.iter().find(|entry| {
                    entry.file_name().to_string_lossy().to_lowercase() == component.to_lowercase()
                })
            })
            .map(|entry| entry.file_name().to_string_lossy().into_owned())?;
        current_dir.push(&real_name);
        real_components.push(real_name);
    }
    let real_path = real_components.join("/");
    (real_path != authored_path).then(|| {
        format!(
            "resolves on disk to {real_path:?} instead — the web build serves assets over a \
             case-sensitive HTTP path and will 404 on this casing; either rename the reference to \
             match, or rename the file on disk"
        )
    })
}

/// Finds the shared assets root: the nearest ancestor of `project_dir` literally named
/// `"assets"` AND containing a `projects/` or `shared/` child as corroboration -- the name check
/// alone (an earlier draft of this function) fabricates a false assets root, and therefore false
/// `missing_file` errors, for a project living anywhere under a directory that merely happens to
/// be named `assets` for an unrelated reason (e.g. a repo cloned to `D:\assets\...`) -- debug-
/// detective reproduced this live. `AssetCatalog`/material/terrain paths are authored relative to
/// this directory, not `project_dir` itself, since multiple projects reference the same `shared/`
/// files. Walking ancestors (rather than assuming a fixed "exactly two levels up
/// `assets/projects/{name}/`" distance, an even earlier draft) is what makes the single most
/// common real invocation shape work at all -- `ironhold validate .` (or `watch .`) run from
/// inside a project's own directory: an uncanonicalized relative `.` has no resolvable second
/// parent at all, so a fixed-depth `project_dir.parent().parent()` returned `None` before a
/// resolved path even entered the picture (debug-detective/system-architect finding, verified
/// live: a genuinely broken texture path validated clean when invoked as `ironhold validate .`
/// from inside the project). `std::path::absolute()` first (lexical only, no filesystem access,
/// no symlink resolution) so a relative/`.`/`..`-containing `project_dir` still resolves to
/// something `ancestors()` can walk -- deliberately not `Path::canonicalize()`, which does hit
/// the filesystem and follows symlinks, neither of which this function needs. Returns `None` for
/// anything with no corroborated `assets`-named ancestor at all (e.g. this crate's own bare
/// `tests/fixtures/{name}/` fixtures -- the fixtures for these specific checks deliberately live
/// under `tests/fixtures/assets/projects/{name}/` instead, so they have one) rather than guessing
/// wrong and resolving asset paths against some unrelated directory -- callers must treat `None`
/// as "skip these checks", not as a problem to report.
fn find_assets_root(project_dir: &Path) -> Option<std::path::PathBuf> {
    let project_dir = std::path::absolute(project_dir).ok()?;
    project_dir
        .ancestors()
        .find(|a| {
            a.file_name().is_some_and(|n| n == "assets")
                && (a.join("projects").is_dir() || a.join("shared").is_dir())
        })
        .map(|a| a.to_path_buf())
}

/// Checks a single raw asset-relative file path (e.g. `AssetCatalog.models[key].path`,
/// `TerrainConfigV2.heightmap`) for existence and case/separator correctness, resolved against
/// `assets_root` (see `find_assets_root`). A GLB `#Scene0`-style sub-asset fragment, if any, is
/// stripped before the on-disk check -- it names a scene inside the file, not part of the file
/// path itself, matching the identical `path.split('#').next()` idiom `entity_spawner.rs`/
/// `model_spawner.rs` already use when actually loading these paths.
fn check_asset_catalog_path(
    assets_root: &Path,
    source_file: &str,
    context: &str,
    authored_path: &str,
    errors: &mut Vec<CrossFileError>,
) {
    // An empty (or fragment-only, e.g. "#Scene0") path is NOT special-cased here -- it falls
    // through to the ordinary `is_file()` check below (a directory is never a file, so
    // `assets_root.join("")` correctly fails it) and is reported like any other missing file,
    // rather than silently ignored. The one legitimate empty-path case in this schema
    // (`CustomMaterialDef.shader`'s documented "empty means built-in magenta fallback") is
    // filtered at its own call site before reaching this function, not here.
    let file_part = authored_path.split('#').next().unwrap_or("");
    // An absolute path (e.g. pasted from a file-browser "copy path" on the author's own machine,
    // `C:/Users/.../shared/models/hero.glb`) must be rejected explicitly, not silently joined --
    // `Path::join` with an absolute RHS *discards* the LHS entirely, so `assets_root.join(abs)`
    // would resolve to the author's own local file and report a perfect false negative: valid
    // only on that one machine, and never over the actual asset-relative HTTP path a real build
    // serves from (debug-detective finding).
    if Path::new(file_part).is_absolute() || Path::new(file_part).has_root() {
        errors.push(CrossFileError {
            source_file: source_file.to_string(),
            message: format!(
                "{context}: path {authored_path:?} is an absolute path -- author it relative to \
                 the asset root `assets/` instead (e.g. \"shared/models/character-01.glb\"), or \
                 it will only resolve on this machine, never in the actual build"
            ),
            error_type: "absolute_asset_path",
        });
    } else if !assets_root.join(file_part).is_file() {
        errors.push(CrossFileError {
            source_file: source_file.to_string(),
            message: format!(
                "{context}: path {authored_path:?} not found on disk (paths are relative to \
                 the asset root `assets/`, e.g. \"shared/models/character-01.glb\" or \
                 \"projects/{{name}}/terrain/heightmap.png\")"
            ),
            error_type: "missing_file",
        });
    } else if let Some(problem) = path_case_mismatch(assets_root, file_part) {
        errors.push(CrossFileError {
            source_file: source_file.to_string(),
            message: format!("{context}: path {authored_path:?} {problem}"),
            error_type: "path_case_mismatch",
        });
    }
}

/// Checks a designer-authored `AssetCatalog.textures` key (not a raw file path -- the runtime
/// resolves the key to a path itself, e.g. `asset_catalog.textures.get(key)`). Used for the new
/// icon/texture-sheet checks this pass adds: `InventoryPanelDef`/`ContainerPanelDef.icon_sheet`,
/// `ActionBarDef.icon_sheet`/`ActionSlotDef.icon`, and `WorldStatBarStyle::Icon.icon_sheet`/
/// `::Textured.texture_sheet` -- a miss silently renders a blank/unchanged image node with no
/// runtime warning at all for every one of these EXCEPT `Textured.texture_sheet`, which does
/// `warn!` and skips spawning the bar entirely (`stat_display.rs`) -- still worth a design-time
/// check (a hard error beats discovering it via a runtime log line), just not claimed as silent
/// here. Deliberately NOT used to retrofit the two pre-existing sibling
/// checks of this same shape (`FoliageMaterialDef.leaf_texture`, which has its own empty-string
/// guard whose full reasoning wasn't re-verified here; `ItemDef.icon_sheet`, which already
/// resolves a relocation-aware `assets.ron` name this helper doesn't parametrize) -- left as-is
/// to keep this batch additive rather than a refactor. `error_type: "missing_catalog_key"`
/// matches the pre-existing `leaf_texture` check's own error_type, distinct from
/// `"missing_reference"` (used elsewhere in this file for cross-entity references like
/// `currency_stat`/`item_key`, not a same-catalog key lookup) -- `ItemDef.icon_sheet` uses
/// `"missing_reference"` instead, a pre-existing inconsistency not addressed here.
fn check_texture_key(
    asset_catalog: Option<&AssetCatalog>,
    source_file: &str,
    context: &str,
    key: &str,
    errors: &mut Vec<CrossFileError>,
) {
    let Some(assets) = asset_catalog else { return };
    if !assets.textures.contains_key(key) {
        errors.push(CrossFileError {
            source_file: source_file.to_string(),
            message: format!("{context}: texture key {key:?} not found in assets.ron's textures"),
            error_type: "missing_catalog_key",
        });
    }
}

/// A `Fixed(...)` camera mode with both `look_at`/`look_at_entity` set, or neither, only warned
/// at runtime for prefab-authored `camera_mode:` (`entity_spawner.rs`'s spawn-time match arm) --
/// no `ironhold_cli validate` counterpart at either the prefab or the `camera_modes:` registry
/// level. `--strict`-gated, not a hard error: both shapes are *working*, not broken --
/// `fixed_camera_system` (`capabilities/camera.rs`) resolves `look_at_entity` when it's live and
/// falls back to `look_at` otherwise (a legitimate "track this entity, or this static point if it
/// isn't around" pattern), and a `Fixed` camera with neither field set simply holds whatever
/// rotation it already has -- identity rotation if freshly spawned into this mode, or its
/// previous rotation if reached via `SetCameraMode` (deliberately not claiming a single fixed
/// facing here, since that differs between the two paths and an earlier draft of this message
/// was found to be wrong on the registry path). Shared between both call sites since the
/// condition and message don't otherwise depend on where the mode came from.
fn camera_mode_fixed_look_at_problem(mode: &CameraModeDef, context: &str) -> Option<(String, &'static str)> {
    let CameraModeDef::Fixed(fx) = mode else { return None };
    if fx.look_at.is_some() && fx.look_at_entity.is_some() {
        Some((
            format!(
                "{context}: `Fixed(...)` has both `look_at` and `look_at_entity` set — \
                 `look_at_entity` wins whenever it resolves to a live entity, falling back to \
                 `look_at` otherwise; this is fine if that fallback is intentional, otherwise \
                 remove whichever field you don't want used"
            ),
            "camera_mode_fixed_ambiguous_look_at",
        ))
    } else if fx.look_at.is_none() && fx.look_at_entity.is_none() {
        Some((
            format!(
                "{context}: `Fixed(...)` has neither `look_at` nor `look_at_entity` set — the \
                 camera never turns to look at anything; it just holds whatever rotation it \
                 already has (identity rotation if freshly spawned into this mode, its prior \
                 rotation if switched into it via SetCameraMode)"
            ),
            "camera_mode_fixed_missing_look_at",
        ))
    } else {
        None
    }
}

/// Unrecognized string-vocabulary/key fields inside a `CameraModeDef` payload -- shared between
/// prefab-authored `camera_mode:` and a scene's `camera_modes:` registry entries, same pattern as
/// `camera_mode_fixed_look_at_problem` above. Two
/// payload types have fields whose runtime parser only ever `warn!`s and silently substitutes a
/// default on an unrecognized value, with no `ironhold_cli validate` counterpart until now:
/// `Orbit(CameraConfig)`'s `orbit_button`/`character_rotate_button` (`parse_orbit_button`, valid:
/// `"Left"`/`"Right"`/`"Either"`/`"None"`) and `Flycam(FlyCamDef)`'s `look_button`
/// (`parse_flycam_look_button`, valid: `"Left"`/`"Right"`/`"Either"`, no `"None"`). `Flycam`'s six
/// movement-key fields (`forward`/`backward`/`left`/`right`/`up`/`down`) are a stricter, worse
/// gap: they go through `InputMap::parse_key(..).unwrap_or(KeyCode::KeyW)` with **no warning at
/// all**, not even a runtime one -- a typo'd flycam movement key is completely silent at both
/// design time and runtime before this check existed.
const ORBIT_BUTTON_VALUES: &[&str] = &["Left", "Right", "Either", "None"];
const LOOK_BUTTON_VALUES: &[&str] = &["Left", "Right", "Either"];

/// Checks a `CameraConfig` payload's own vocabulary fields -- shared by every place one can be
/// authored: `camera_mode: Orbit(...)`, and the legacy `components.camera` field it superseded
/// (`entity_spawner.rs`'s `orbit_state_from_config` reads either one identically via the same
/// `parse_orbit_button`, and the legacy field is still the ONLY place these values appear in
/// several shipped projects -- `local_coop_demo` alone authors 12 `camera:` blocks and 2
/// `camera_mode: Orbit(...)` blocks, so a `CameraModeDef`-only check would miss the majority of
/// real authored `orbit_button`/`character_rotate_button` values, system-architect finding).
fn orbit_config_vocab_problems(cfg: &CameraConfig, context: &str) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    if !ORBIT_BUTTON_VALUES.contains(&cfg.orbit_button.as_str()) {
        out.push((
            format!(
                "{context}: orbit_button {:?} is not one of \"Left\"/\"Right\"/\"Either\"/\
                 \"None\" -- the runtime warns and falls back to \"Either\"",
                cfg.orbit_button
            ),
            "invalid_binding",
        ));
    }
    if let Some(rot) = &cfg.character_rotate_button {
        if !ORBIT_BUTTON_VALUES.contains(&rot.as_str()) {
            out.push((
                format!(
                    "{context}: character_rotate_button {:?} is not one of \"Left\"/\"Right\"/\
                     \"Either\"/\"None\" -- the runtime warns and falls back to \"Either\"",
                    rot
                ),
                "invalid_binding",
            ));
        }
    }
    // `recenter` ranges (third_person_camera_controls, Phase A): a negative delay or a non-positive
    // speed would make the camera never settle (or swing the wrong way), so both are errors.
    for problem in cfg.recenter.problems() {
        out.push((format!("{context}: {problem}"), "invalid_recenter"));
    }
    out
}

/// The Orbit tuning a player prefab authors (`camera_mode: Orbit(...)`, else the legacy `camera:` block).
fn prefab_orbit_config(def: &PrefabDef) -> Option<&CameraConfig> {
    match &def.components.camera_mode {
        Some(CameraModeDef::Orbit(cfg)) => Some(cfg),
        Some(_) => None,
        None => def.components.camera.as_ref(),
    }
}

/// Every keyboard key field of an `InputMap` that is *set* (not `None`/unbound), as
/// `(field name, authored value)`. The one list every `InputMap` key diagnostic walks, so a new key
/// field only has to be added here (`input_strafe_bindings.md`).
fn input_map_key_fields(inputs: &InputMap) -> Vec<(&'static str, &str)> {
    let mut out = Vec::new();
    for role in KeyRole::ALL {
        if let Some(v) = inputs.field(role).as_deref() {
            out.push((role.field(), v));
        }
    }
    out
}

/// Prefab-level `InputMap` key-name problems that are definitely wrong: an authored key name the
/// runtime does not recognise (`InputMap::key` silently treats it as unbound, so the binding does
/// nothing and nothing says why). An empty string is a softer `--strict` warning
/// (`empty_key_binding`, in `strict_checks`): write `None` to unbind a key on purpose.
fn input_map_unknown_key_problems(inputs: &InputMap, context: &str) -> Vec<String> {
    input_map_key_fields(inputs)
        .into_iter()
        .filter(|(_, v)| !v.is_empty() && InputMap::parse_key(v).is_none())
        .map(|(name, v)| if name == "target_next" {
            format!(
                "{context}: target_next {v:?} is not a recognised key name -- keyboard \
                 target cycling falls back to Tab (write `None` to turn keyboard cycling off)"
            )
        } else {
            format!(
                "{context}: {name} {v:?} is not a recognised key name -- the binding is \
                 silently ignored (write `None` to unbind it on purpose)"
            )
        })
        .collect()
}

/// Checks a `FlyCamDef` payload's own vocabulary/key fields -- shared by `camera_mode:
/// Flycam(...)` and the legacy `components.flycam` field it superseded (both resolved by the
/// identical `parse_flycam_look_button`/`InputMap::parse_key` calls at every flycam-camera spawn
/// site; `camera_modes`/`dynamic_animation_control`/`foliage_demo` all still author `flycam:
/// (...)`, never `camera_mode: Flycam(...)`, so this is the dominant real authoring surface, not
/// the `CameraModeDef` variant). The six movement-key fields are the more severe check: they go
/// through `InputMap::parse_key(..).unwrap_or(<per-field default>)` with **no warning at all**,
/// not even a runtime one -- a typo'd flycam movement key was completely silent at both design
/// time and runtime before this check existed. Defaults verified against
/// `scene_loader.rs`'s/`entity_spawner.rs`'s flycam-spawn sites, NOT assumed to all be `KeyW`
/// (an earlier draft of this message wrongly claimed that for every field).
fn flycam_def_vocab_problems(fc: &FlyCamDef, context: &str) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    if !LOOK_BUTTON_VALUES.contains(&fc.look_button.as_str()) {
        out.push((
            format!(
                "{context}: look_button {:?} is not one of \"Left\"/\"Right\"/\"Either\" -- the \
                 runtime warns and falls back to \"Either\"",
                fc.look_button
            ),
            "invalid_binding",
        ));
    }
    for (field_name, key, default_key) in [
        ("forward", &fc.forward, "KeyW"), ("backward", &fc.backward, "KeyS"),
        ("left", &fc.left, "KeyA"), ("right", &fc.right, "KeyD"),
        ("up", &fc.up, "Space"), ("down", &fc.down, "KeyQ"),
    ] {
        if InputMap::parse_key(key).is_none() {
            out.push((
                format!(
                    "{context}: {field_name} {:?} is not a recognised key -- the runtime \
                     silently falls back to {default_key} with NO warning at all, not even at \
                     runtime",
                    key
                ),
                "invalid_key",
            ));
        }
    }
    out
}

/// Delegates to whichever of the two payload-specific checks above applies to this
/// `CameraModeDef` variant -- see their doc comments for the runtime behavior each closes.
fn camera_mode_vocab_problems(mode: &CameraModeDef, context: &str) -> Vec<(String, &'static str)> {
    match mode {
        CameraModeDef::Orbit(cfg) => orbit_config_vocab_problems(cfg, context),
        CameraModeDef::Flycam(fc) => flycam_def_vocab_problems(fc, context),
        _ => Vec::new(),
    }
}

/// A subset of non-ASCII characters common enough in pasted-in text to warrant a specific,
/// actionable name in the diagnostic, rather than the generic "non-ASCII character" fallback --
/// dash-like characters (the originally-reported em-dash tofu-box incident) plus the curly quotes
/// and ellipsis a word processor's "smart punctuation" autocorrect is most likely to introduce.
/// Not an exhaustive allowlist: `find_unrenderable_char` below flags every non-ASCII character,
/// named or not (debug-detective finding, `cli_validate_small_wins` review, 2026-09-07: the
/// embedded UI font, `FiraMono-subset.ttf`, was confirmed via its cmap to cover ONLY
/// U+0020..U+007E -- so a dash-only allowlist missed real shipped tofu strings using `·`/`→`/`×`/
/// `°`, e.g. `particles_demo`'s `"Campfire ×4"` and `effect_mayhem_demo`'s
/// `"Walk in → full-sphere burst"`).
const NAMED_NON_ASCII_CHARS: &[(char, &str)] = &[
    ('\u{2010}', "hyphen"),
    ('\u{2011}', "non-breaking hyphen"),
    ('\u{2013}', "en dash"),
    ('\u{2014}', "em dash"),
    ('\u{2015}', "horizontal bar"),
    ('\u{2212}', "minus sign"),
    ('\u{FF0D}', "fullwidth hyphen-minus"),
    ('\u{2018}', "left single quote"),
    ('\u{2019}', "right single quote"),
    ('\u{201C}', "left double quote"),
    ('\u{201D}', "right double quote"),
    ('\u{2026}', "ellipsis"),
    ('\u{00A0}', "non-breaking space"),
];

/// Returns the first character in `text` the embedded UI font has no glyph for (any non-ASCII
/// character -- the font's cmap covers only U+0020..U+007E, see `NAMED_NON_ASCII_CHARS`'s doc
/// comment), along with a human-readable name: a specific one from `NAMED_NON_ASCII_CHARS` for the
/// common cases, or a generic fallback for anything else.
fn find_unrenderable_char(text: &str) -> Option<(char, &'static str)> {
    let ch = text.chars().find(|c| !c.is_ascii())?;
    let name = NAMED_NON_ASCII_CHARS.iter()
        .find(|(named, _)| *named == ch)
        .map_or("non-ASCII character", |(_, name)| name);
    Some((ch, name))
}

/// Keep-first-on-collision: like `HashMap::insert`, but the FIRST value inserted for a key wins
/// and is what's returned on a later collision, instead of the immediately-preceding one --
/// matching the runtime's own `seen.get()`-then-insert-only-when-absent pattern, so a 3rd+
/// colliding entry cites the SAME first-seen entry as its partner the runtime console does
/// (system-architect + debug-detective finding, `gamepad_action_bar_slots.md` review).
fn first_seen<K: std::hash::Hash + Eq, V: Clone>(
    seen: &mut std::collections::HashMap<K, V>,
    key: K,
    value: V,
) -> Option<V> {
    match seen.entry(key) {
        std::collections::hash_map::Entry::Occupied(e) => Some(e.get().clone()),
        std::collections::hash_map::Entry::Vacant(e) => {
            e.insert(value);
            None
        }
    }
}

// ── File discovery ────────────────────────────────────────────────────────────
//
// `find_project_ron` moved to `super::utils` so `query.rs`/`stats.rs` can share it too (both
// previously never parsed `.project.ron` at all, hardcoding every catalog's convention path even
// when a project relocated it -- system-architect finding, `feature/configurable_catalog_paths`'s
// review, 2026-09-04). Imported below alongside this file's other `utils` helpers.

/// A scene path authored outside the `scenes/` convention (`Action::LoadScene`/
/// `LoadSceneOverlay`/`PreloadScene`/`ToggleOverlay`, or `ProjectConfig.initial_scene`) was
/// previously only existence/case-checked, never parsed -- so its contents (entities, ui,
/// camera_modes, spawn_points, ...) were invisible to every cross-file check that walks `scenes`.
/// Parses and folds in any such path, so it participates exactly like a conventionally-placed
/// scene from this point on. Returns the rel_paths actually attempted (whether or not the parse
/// succeeded), for the caller's `scenes_parsed_cleanly` computation.
///
/// Every candidate is filtered before it ever reaches `try_parse`, since this is the first place
/// in this file that hands a *designer-authored* string (rather than a hardcoded convention path)
/// to a parse-then-record helper, and each of the following was reproduced as a real bug during
/// review before this filtering was added:
/// - empty, or containing a `.`/`..`/empty path segment -- `project_dir.join("")` is the project
///   root itself, and `..` can walk outside it entirely, reading and cross-checking a *different*
///   project's file and attributing its errors to this one. Declining to discover these mirrors
///   `path_case_mismatch`'s own documented non-coverage of the same shapes -- silently missing a
///   mistake here is far safer than acting on an attacker-shaped path.
/// - already present in `file_results` (i.e. *any* file this run already attempted to parse as
///   something else, successfully or not -- a catalog, `logic/state_machine.ron`, a behavior, whatever
///   the `scenes/` glob already covered) -- otherwise a `LoadScene` typo'd onto an existing
///   non-scene file (e.g. `LoadScene("prefabs/prefabs.ron")`) would be re-parsed as a `GameSceneV2`,
///   fail, and report a perfectly valid file as broken; worse, that spurious `FileResult` would
///   also cascade into `scenes_parsed_cleanly` going false and silently disabling the `orphan_binding`
///   `--strict` check. Comparing against `file_results` (not just `scenes`, which holds only
///   *successful* scene parses) also closes the same duplicate-report risk for a genuinely broken
///   `scenes/*.scene.ron` that's also referenced by an action -- without this it would be parsed
///   and reported twice for one mistake.
/// - flagged by `path_case_mismatch` -- that's already reported as its own error; also attempting
///   to parse under the wrong spelling would additionally duplicate the real file's diagnostics
///   under a second, mis-cased name.
/// - not `is_file()` (covers "doesn't exist" *and* "is a directory") -- `try_parse` only guards
///   `exists()`, which is true for a directory too and previously produced a confusing raw IO
///   error ("Access is denied") instead of a clean skip. A missing path is still reported
///   separately by the existing action/`initial_scene` exists()-check in `cross_file_checks`.
fn discover_extra_scenes(
    project_dir: &Path,
    initial_scene: Option<&str>,
    actions: &[(String, Action)],
    scenes: &mut Vec<(String, GameSceneV2)>,
    file_results: &mut Vec<FileResult>,
) -> Vec<String> {
    let is_unsafe_shape =
        |path: &str| path.is_empty() || path.split('/').any(|c| c.is_empty() || c == "." || c == "..");

    let mut candidates: Vec<&str> = Vec::new();
    if let Some(path) = initial_scene {
        candidates.push(path);
    }
    for (_, action) in actions {
        if let Action::LoadScene(path)
        | Action::LoadSceneOverlay(path)
        | Action::PreloadScene(path)
        | Action::ToggleOverlay(path) = action
        {
            candidates.push(path);
        }
    }

    let already_attempted: HashSet<String> = file_results.iter().map(|r| r.rel_path.clone()).collect();
    let mut attempted_this_pass: HashSet<String> = HashSet::new();
    for path in candidates {
        if is_unsafe_shape(path) {
            continue;
        }
        if already_attempted.contains(path) || !attempted_this_pass.insert(path.to_string()) {
            continue;
        }
        if !project_dir.join(path).is_file() {
            continue;
        }
        if path_case_mismatch(project_dir, path).is_some() {
            continue;
        }
        if let Some(scene) = try_parse::<GameSceneV2>(project_dir, path, "scene", file_results) {
            scenes.push((path.to_string(), scene));
        }
    }
    attempted_this_pass.into_iter().collect()
}

/// Resolved `state_machine.ron` content plus the rel_path it should be attributed to (for
/// `source_file`/`error_type` messages and the `logic_files_parsed_cleanly` filter) -- see
/// `resolve_logic_files`'s doc comment for why the source path isn't always a literal
/// `"logic/state_machine.ron"`. The `state_machine_source` string is a filter key for
/// `logic_files_parsed_cleanly`, not an attribution of a real asset -- it's still populated (to
/// the project.ron's own name) even when `state_machine` is `None` (an unset `state_machine_path`),
/// so do not "simplify"
/// this into `Option<(String, Asset)>` pairs: the filter specifically needs to see a project.ron
/// whose *configured* path failed to parse, which requires the source to outlive a failed parse.
struct ResolvedLogicFiles {
    state_machine: Option<StateMachineAsset>,
    state_machine_source: String,
}

/// Mirrors the runtime's actual resolution (`project_loader.rs::check_project_loaded`) instead of
/// a hardcoded convention-path literal this function used to always parse: once a `.project.ron`
/// exists, `state_machine_path` is the ONLY source -- an unset `state_machine_path` means no state
/// machine at all, full stop (no fallback to a convention-path guess). This function predates the
/// rules.ron/state_machine.ron consolidation (2026-09) -- back when both fields coexisted, getting
/// this wrong is exactly how a project that set only `state_machine_path` (e.g.
/// `3rd_person_game_demo`, `terrain_demo`) had its unrelated, dead-at-runtime `logic/rules.ron`
/// silently counted as live by every cross-file check; `rules_path`/`ProjectConfig.rules` no
/// longer exist, but the fallback-free contract that fixed that bug still applies to the one
/// remaining field.
///
/// Two deliberate divergences from the runtime:
/// - When there's no *parseable* `.project.ron` (either none exists, or the one that does failed
///   to parse -- `project_config` is `None` either way), still fall back to checking the
///   convention-path files, matching the existing `load_configured_catalog` precedent -- there's
///   no config to consult, so there's no "wrong field" to get out of sync with, and refusing to
///   look would silently stop checking logic entirely for every fixture/project that predates
///   configurable paths.
/// - A configured path containing a `..` segment IS followed (unlike `discover_extra_scenes`,
///   which refuses to discover one) -- this is intentional, not an oversight: `state_machine_path`
///   is an exactly-one-hardcoded-field value the runtime resolves with the identical plain
///   `format!("{root}/{path}")` (`resolve_project_path`), so following it here is runtime-faithful,
///   whereas `discover_extra_scenes`'s candidates are arbitrary designer-authored strings from
///   inside action bodies, a materially different trust boundary.
///
/// A configured-but-missing path is a hard error (see `parse_configured_path`), not `try_parse`'s
/// silent `None` -- correct for a convention-path guess, but this is a `.project.ron`-authored
/// field the runtime unconditionally tries to load.
fn resolve_logic_files(
    project_dir: &Path,
    project_config: Option<&ProjectConfig>,
    file_results: &mut Vec<FileResult>,
) -> ResolvedLogicFiles {
    let Some(config) = project_config else {
        // No .project.ron at all -- fall back to state_machine convention path.
        return ResolvedLogicFiles {
            state_machine: try_parse::<StateMachineAsset>(
                project_dir, "logic/state_machine.ron", "state_machine", file_results,
            ),
            state_machine_source: "logic/state_machine.ron".to_string(),
        };
    };

    let (state_machine, state_machine_source) = match config.state_machine_path.as_deref() {
        Some(path) => (
            parse_configured_path::<StateMachineAsset>(
                project_dir, path, "state_machine_path", file_results,
            ),
            path.to_string(),
        ),
        // No inline V1 equivalent exists for the state machine -- an unset state_machine_path
        // means no state machine at all, matching the runtime exactly.
        None => (None, find_project_ron(project_dir).unwrap_or_default()),
    };

    ResolvedLogicFiles { state_machine, state_machine_source }
}

// ── Player bag vs InventoryPanel size (item system S2b) ─────────────────────────

/// Every `InventoryPanel` (nested ones too) against the player's bag (`player_inventory.max_slots`, default 20): a panel with
/// fewer cells than the bag hides items (error); one with more draws the extra cells faded (`--strict` warning). Same pure
/// check the scene loader logs at runtime (`inventory_panel_bag_issue`). Skipped when the `.project.ron` exists but did not
/// parse: the real bag size is unknown then, and its parse error is already reported.
/// Returns `(scene path, message head, issue, panel cells)`.
fn inventory_bag_issues(
    project_dir: &Path,
    project_config: Option<&ProjectConfig>,
    scenes: &[(String, GameSceneV2)],
) -> Vec<(String, String, ironhold_core::schema::scene_v2::InventoryBagIssue, usize)> {
    use ironhold_core::schema::scene_v2::inventory_panel_bag_issue;
    if project_config.is_none() && find_project_ron(project_dir).is_some() {
        return Vec::new();
    }
    let def = project_config.map(|c| c.player_inventory.clone()).unwrap_or_default();
    let bag = def.effective_slots();
    let default_slots = ironhold_core::schema::project::DEFAULT_PLAYER_SLOTS;
    let bag_text = format!("the bag holds {bag} slots (player_inventory.max_slots, default {default_slots} when not set)");
    let mut out = Vec::new();
    for (scene_path, scene) in scenes {
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::InventoryPanel(panel) = node else { continue };
            // usize math: columns and rows are u32 and nothing caps them.
            let cells = (panel.columns as usize).saturating_mul(panel.rows as usize);
            if let Some(issue) = inventory_panel_bag_issue(cells, bag) {
                let head = format!("InventoryPanel {:?} shows {} x {} = {cells} cells but {bag_text}", panel.id, panel.columns, panel.rows);
                out.push((scene_path.clone(), head, issue, cells));
            }
        }
    }
    out
}

fn inventory_bag_errors(project_dir: &Path, project_config: Option<&ProjectConfig>, scenes: &[(String, GameSceneV2)], errors: &mut Vec<CrossFileError>) {
    use ironhold_core::schema::scene_v2::InventoryBagIssue;
    for (scene_path, head, issue, cells) in inventory_bag_issues(project_dir, project_config, scenes) {
        if let InventoryBagIssue::PanelSmaller { hidden } = issue {
            errors.push(CrossFileError {
                source_file: scene_path,
                message: format!(
                    "{head}; items in the last {hidden} bag slots would be invisible and unusable. Either put `player_inventory: (max_slots: {cells})` in your .project.ron, or make the panel bigger"
                ),
                error_type: "inventory_panel_smaller_than_bag",
            });
        }
    }
}

fn inventory_bag_warnings(project_dir: &Path, project_config: Option<&ProjectConfig>, scenes: &[(String, GameSceneV2)]) -> Vec<StrictWarning> {
    use ironhold_core::schema::scene_v2::InventoryBagIssue;
    inventory_bag_issues(project_dir, project_config, scenes)
        .into_iter()
        .filter_map(|(scene_path, head, issue, cells)| match issue {
            InventoryBagIssue::PanelLarger { faded } => Some(StrictWarning {
                source_file: scene_path,
                message: format!(
                    "{head}; {faded} cells will show faded and unusable. Fine for locked slots; otherwise put `player_inventory: (max_slots: {cells})` in your .project.ron"
                ),
                kind: "inventory_panel_larger_than_bag",
            }),
            _ => None,
        })
        .collect()
}

// ── Action bar item slots (item system S5) ──────────────────────────────────────

/// An `item:` slot fires `UseItem(item)` itself, so `do_actions` next to it is dead: at load the item wins and the engine logs it;
/// `validate` makes it an error. (The unknown-item and no-`use:` checks come from the synthesized `UseItem`.)
fn action_slot_item_errors(scenes: &[(String, GameSceneV2)], errors: &mut Vec<CrossFileError>) {
    for (scene_path, scene) in scenes {
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::ActionBar(bar) = node else { continue };
            for slot in &bar.slots {
                if slot.item.is_some() && !slot.do_actions.is_empty() {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "slot {:?} on bar {:?} has both item: and do_actions: - use one (item: uses the item's use: block; the item wins at runtime)",
                            slot.key, bar.id
                        ),
                        error_type: "action_slot_item_and_actions",
                    });
                }
            }
        }
    }
}

/// One fixed simulation step in seconds (`FIXED_TICK_RATE` is 64 Hz). Delayed events, cooldowns, regeneration and modifier durations
/// are counted in whole steps and rounded up (`docs/20_data_formats.md`, "Timing resolution").
const SIM_STEP_SECS: f32 = 1.0 / 64.0;

/// `--strict` note for a timer shorter than one step: `delay_secs` / `cooldown_secs` above `0` and below 1/64 s is rounded up to one step
/// (15.6 ms), so the author's 5 ms is really 15.6 ms. Not an error: it still works. `0.0` is left alone (it means "next step").
fn sub_step_duration_warnings(actions: &[(String, Action)], scenes: &[(String, GameSceneV2)]) -> Vec<StrictWarning> {
    let mut out = Vec::new();
    for (source, action) in actions {
        if let Action::EmitEventAfterDelay { event, delay_secs } = action {
            if *delay_secs > 0.0 && *delay_secs < SIM_STEP_SECS {
                out.push(StrictWarning {
                    source_file: source.clone(),
                    message: format!(
                        "EmitEventAfterDelay {event:?}: delay_secs {delay_secs} is shorter than one simulation step (1/64 s = 0.0156 s) and is rounded up to one step; use 0.0 for \"next step\", or a delay of at least 0.016"
                    ),
                    kind: "sub_step_duration",
                });
            }
        }
    }
    for (scene_path, scene) in scenes {
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::ActionBar(bar) = node else { continue };
            for slot in &bar.slots {
                if let Some(cd) = slot.cooldown_secs {
                    if cd > 0.0 && cd < SIM_STEP_SECS {
                        out.push(StrictWarning {
                            source_file: scene_path.clone(),
                            message: format!(
                                "slot {:?} on bar {:?}: cooldown_secs {cd} is shorter than one simulation step (1/64 s = 0.0156 s) and is rounded up to one step; omit it for no cooldown, or use at least 0.016",
                                slot.key, bar.id
                            ),
                            kind: "sub_step_duration",
                        });
                    }
                }
            }
        }
    }
    out
}

/// `--strict` hygiene for item slots: a currency item never sits in the bag (the slot always reads 0); the item's icon is read from the
/// scene's `InventoryPanel`, so an item slot with no own `icon:` in a scene with no panel has no picture; `{self}` in the item's `use:`
/// is always the primary player, so an item slot on a player-2+ bar acts on player 1.
fn action_slot_item_warnings(item_catalog: Option<&ItemCatalog>, scenes: &[(String, GameSceneV2)]) -> Vec<StrictWarning> {
    let mut out = Vec::new();
    // Any scene's panel counts: a bar in a HUD overlay reads the icon atlases a base scene's panel loaded (and the reverse).
    let has_panel = scenes.iter().any(|(_, sc)| walk_ui_nodes(&sc.ui).any(|n| matches!(n, UiNodeDef::InventoryPanel(_))));
    // A bag that is always on screen is always edit mode for assignable slots: a click picks the item up instead of using it.
    let bag_always_open = scenes.iter().any(|(_, sc)| walk_ui_nodes(&sc.ui).any(|n| matches!(n, UiNodeDef::InventoryPanel(p) if !p.initially_hidden)));
    for (scene_path, scene) in scenes {
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::ActionBar(bar) = node else { continue };
            for slot in &bar.slots {
                // An assignable slot needs a way to be filled (item system S6): the bag menu (an InventoryPanel) or an action.
                if slot.assignable && !has_panel {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("slot {:?} on bar {:?} is assignable, and no scene of this project has an InventoryPanel: the player has no way to fill it except an AssignBarSlot action", slot.key, bar.id),
                        kind: "assignable_slot_no_panel",
                    });
                }
                if slot.assignable && bag_always_open {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("slot {:?} on bar {:?} is assignable, and an InventoryPanel is always on screen (`initially_hidden: false`): with the bag open a click on an assignable slot picks its item up instead of using it, so the mouse can never use it (keys and the gamepad still do)", slot.key, bar.id),
                        kind: "assignable_slot_bag_always_open",
                    });
                }
                if slot.assignable && bar.seat.is_some_and(|s| s.index() > 0) {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("slot {:?} on bar {:?} (seat {}) is assignable: using an item always acts on p1 (`{{self}}` in its `use:` is the primary player)", slot.key, bar.id, seat_text(bar_slot(bar.seat))),
                        kind: "assignable_slot_other_player",
                    });
                }
                let Some(item) = &slot.item else { continue };
                if item_catalog.and_then(|c| c.items.get(item)).is_some_and(|d| d.currency_stat.is_some()) {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("slot {:?} on bar {:?}: item {item:?} is a currency item, which never sits in the bag: the slot always reads 0", slot.key, bar.id),
                        kind: "action_slot_currency_item",
                    });
                }
                if slot.icon.is_empty() && !has_panel {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("slot {:?} on bar {:?}: item {item:?} takes its icon from the scene's InventoryPanel, and no scene of this project has one: set `icon:` on the slot", slot.key, bar.id),
                        kind: "action_slot_item_no_icon_source",
                    });
                }
                if bar.seat.is_some_and(|s| s.index() > 0) {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("slot {:?} on bar {:?} (seat {}): using an item always acts on p1 (`{{self}}` in its `use:` is the primary player)", slot.key, bar.id, seat_text(bar_slot(bar.seat))),
                        kind: "action_slot_item_other_player",
                    });
                }
            }
        }
    }
    out
}

// ── Assignable action bar slots (item system S6) ───────────────────────────────

/// `assignable: true` slots and `AssignBarSlot` / `ClearBarSlot`: an assignable slot fires the item it holds, so `do_actions` next to it never run
/// and an own `icon:` would cover every assigned item; two bars of one scene sharing an `id` collide in the assignment map (keyed by bar id and slot
/// key) when either has an assignable slot; the two actions must name a bar and slot that some scene has as an assignable slot, and `AssignBarSlot` an
/// item that can be used.
fn assignable_slot_errors(
    scenes: &[(String, GameSceneV2)],
    actions: &[(String, Action)],
    item_catalog: Option<&ItemCatalog>,
    errors: &mut Vec<CrossFileError>,
) {
    let mut assignable: std::collections::BTreeSet<(String, String)> = std::collections::BTreeSet::new();
    for (scene_path, scene) in scenes {
        let mut seen_ids: std::collections::BTreeMap<&str, bool> = std::collections::BTreeMap::new();
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::ActionBar(bar) = node else { continue };
            let bar_has_assignable = bar.slots.iter().any(|s| s.assignable);
            match seen_ids.get(bar.id.as_str()) {
                Some(&prev_assignable) if prev_assignable || bar_has_assignable => errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "two ActionBars in this scene share the id {:?}, and one has an assignable slot: the player's assignments are kept per bar id and slot key, so they would collide; give each bar its own id",
                        bar.id
                    ),
                    error_type: "action_bar_duplicate_id",
                }),
                _ => {}
            }
            seen_ids.entry(bar.id.as_str()).and_modify(|a| *a |= bar_has_assignable).or_insert(bar_has_assignable);
            for slot in &bar.slots {
                if !slot.assignable {
                    continue;
                }
                assignable.insert((bar.id.clone(), slot.key.clone()));
                if !slot.do_actions.is_empty() {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "slot {:?} on bar {:?} is assignable and has do_actions: an assignable slot fires the item it holds, so the do_actions never run",
                            slot.key, bar.id
                        ),
                        error_type: "action_slot_assignable_and_actions",
                    });
                }
                if !slot.icon.is_empty() {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "slot {:?} on bar {:?} is assignable and has its own icon:, which would cover every item assigned to it: remove icon: (the item's own icon is shown)",
                            slot.key, bar.id
                        ),
                        error_type: "action_slot_assignable_with_icon",
                    });
                }
            }
        }
    }
    for (source, action) in actions {
        let (bar, slot, item) = match action {
            Action::AssignBarSlot { bar, slot, item_key } => (bar, slot, Some(item_key)),
            Action::ClearBarSlot { bar, slot } => (bar, slot, None),
            _ => continue,
        };
        let verb = if item.is_some() { "AssignBarSlot" } else { "ClearBarSlot" };
        if !assignable.contains(&(bar.clone(), slot.clone())) {
            errors.push(CrossFileError {
                source_file: source.clone(),
                message: format!("{verb}(bar: {bar:?}, slot: {slot:?}): no scene has an assignable slot with that bar id and key (assignable: true), so it is always refused"),
                error_type: "assign_unknown_slot",
            });
        }
        let (Some(item), Some(catalog)) = (item, item_catalog) else { continue };
        match catalog.items.get(item) {
            None => errors.push(CrossFileError {
                source_file: source.clone(),
                message: format!("item_key {:?} not found in items.ron", item),
                error_type: "missing_reference",
            }),
            Some(def) if def.use_def.is_none() => errors.push(CrossFileError {
                source_file: source.clone(),
                message: format!("AssignBarSlot(item_key: {item:?}): the item has no `use:` block, so it is always refused"),
                error_type: "assign_item_without_use_block",
            }),
            Some(def) if def.currency_stat.is_some() => errors.push(CrossFileError {
                source_file: source.clone(),
                message: format!("AssignBarSlot(item_key: {item:?}): a currency item never sits in the bag, so it is always refused"),
                error_type: "assign_currency_item",
            }),
            Some(_) => {}
        }
    }
}

// ── Item `use:` checks (item system S3) ─────────────────────────────────────────

/// `use:` blocks in items.ron: a `UseItem` inside any item's `do_actions` could loop forever inside one executor drain (the
/// runtime skips it, this reports it), and `{target}` is not available in an item's actions (only `{self}`, the primary player).
fn item_use_errors(item_catalog: Option<&ItemCatalog>, source: &str, errors: &mut Vec<CrossFileError>) {
    let Some(catalog) = item_catalog else { return };
    for (key, def) in &catalog.items {
        let Some(use_def) = &def.use_def else { continue };
        for action in &use_def.do_actions {
            if matches!(action, Action::UseItem(_)) {
                errors.push(CrossFileError {
                    source_file: source.to_string(),
                    message: format!(
                        "item {key:?}: `use:` contains a UseItem; it is skipped at runtime because it could loop forever (an item's effects run inside one frame)"
                    ),
                    error_type: "use_item_inside_use",
                });
            }
            // The bag is addressed by the literal "player"; `{self}` becomes the player's spawn id, which names no inventory.
            let bag_via_self = match action {
                Action::AddItem { entity, .. } | Action::RemoveItem { entity, .. } => entity == "{self}",
                Action::TransferItem { from, to, .. } => from == "{self}" || to == "{self}",
                _ => false,
            };
            if bag_via_self {
                errors.push(CrossFileError {
                    source_file: source.to_string(),
                    message: format!(
                        "item {key:?}: an item verb in `use:` addresses the bag as `{{self}}`; use \"player\" (`{{self}}` becomes the player's spawn id, which is not an inventory)"
                    ),
                    error_type: "use_item_self_bag_address",
                });
            }
            if format!("{action:?}").contains("{target}") {
                errors.push(CrossFileError {
                    source_file: source.to_string(),
                    message: format!("item {key:?}: `{{target}}` is not available in an item's `use:` actions (only `{{self}}`, the player)"),
                    error_type: "use_item_target_token",
                });
            }
        }
    }
}

/// `--strict` hygiene for `use:` blocks: an empty `do_actions` does nothing but consume the item, and `use:` on a currency item
/// can never run (a currency item becomes its stat and never sits in the bag).
fn item_use_warnings(item_catalog: Option<&ItemCatalog>, source: &str) -> Vec<StrictWarning> {
    let mut out = Vec::new();
    let Some(catalog) = item_catalog else { return out };
    for (key, def) in &catalog.items {
        let Some(use_def) = &def.use_def else { continue };
        if use_def.do_actions.is_empty() {
            out.push(StrictWarning {
                source_file: source.to_string(),
                message: format!("item {key:?}: `use:` has an empty do_actions, so using it only consumes the item"),
                kind: "empty_item_use",
            });
        }
        if def.currency_stat.is_some() {
            out.push(StrictWarning {
                source_file: source.to_string(),
                message: format!("item {key:?}: `use:` on a currency item can never run (it becomes its stat and never sits in the bag)"),
                kind: "use_on_currency_item",
            });
        }
    }
    out
}

/// `--strict` hygiene for selling and destroying (item system S4): a `sell_price` on a currency item can never be used (it
/// becomes its stat and never sits in the bag); `SellItem` on an item no merchant would ever buy, and `DestroyItem` on a
/// `destroyable: false` item, can only ever be refused; an item named by an interactable's `requires_item` that the player can
/// sell or destroy soft-locks its quest; a merchant that pays more for an item than it charges for it is a gold exploit.
fn item_sell_warnings(
    item_catalog: Option<&ItemCatalog>,
    prefab_catalog: Option<&PrefabCatalog>,
    actions: &[(String, Action)],
    items_source: &str,
) -> Vec<StrictWarning> {
    use ironhold_core::capabilities::item_txn::sell_price_for;
    let mut out = Vec::new();
    let Some(items) = item_catalog else { return out };
    let merchants: Vec<(&String, &MerchantDef)> = prefab_catalog
        .map(|c| c.prefabs.iter().filter_map(|(k, p)| p.merchant.as_ref().map(|m| (k, m))).collect())
        .unwrap_or_default();
    // Does any merchant in the project pay for this item?
    let sold_somewhere = |key: &str, def: &ironhold_core::schema::items::ItemDef| {
        merchants.iter().any(|(_, m)| sell_price_for(m, key, def.sell_price).is_some())
            || (prefab_catalog.is_none() && def.sell_price.is_some_and(|p| p > 0))
    };
    for (key, def) in &items.items {
        if def.currency_stat.is_some() && def.sell_price.is_some_and(|p| p > 0) {
            out.push(StrictWarning {
                source_file: items_source.to_string(),
                message: format!("item {key:?}: `sell_price` on a currency item can never be used (it becomes its stat and never sits in the bag)"),
                kind: "sell_price_on_currency_item",
            });
        }
    }
    for (source, action) in actions {
        match action {
            Action::SellItem { item_key, .. } => {
                if let Some(def) = items.items.get(item_key) {
                    if !sold_somewhere(item_key, def) {
                        out.push(StrictWarning {
                            source_file: source.clone(),
                            message: format!("SellItem({item_key:?}): no merchant in this project buys it (no `sell_price` on the item or on any ShopEntry), so it is always refused"),
                            kind: "sell_item_never_succeeds",
                        });
                    }
                }
            }
            Action::DestroyItem { item_key, .. } => {
                if items.items.get(item_key).is_some_and(|d| !d.destroyable) {
                    out.push(StrictWarning {
                        source_file: source.clone(),
                        message: format!("DestroyItem({item_key:?}): the item is `destroyable: false`, so it is always refused"),
                        kind: "destroy_item_not_destroyable",
                    });
                }
            }
            _ => {}
        }
    }
    let mut prefab_keys: Vec<&String> = prefab_catalog.map(|c| c.prefabs.keys().collect()).unwrap_or_default();
    prefab_keys.sort();
    for prefab_key in prefab_keys {
        let prefab = &prefab_catalog.expect("keys came from it").prefabs[prefab_key];
        if let Some(required) = prefab.interactable.as_ref().and_then(|i| i.requires_item.as_ref()) {
            if let Some(def) = items.items.get(required) {
                if def.destroyable {
                    out.push(StrictWarning {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!("prefab {prefab_key:?}: requires_item {required:?} can be destroyed by the player (set `destroyable: false` on it in items.ron), which soft-locks the interaction"),
                        kind: "key_item_destroyable",
                    });
                }
                if sold_somewhere(required, def) {
                    out.push(StrictWarning {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!("prefab {prefab_key:?}: requires_item {required:?} can be sold to a merchant (remove its `sell_price`, or set the merchant's ShopEntry `sell_price: 0`), which soft-locks the interaction"),
                        kind: "key_item_sellable",
                    });
                }
            }
        }
    }
    // Gold exploit: the most any merchant pays for an item against the least any merchant charges for it (buy from one, sell to
    // another, or back to the same one).
    for key in items.items.keys() {
        let item_price = items.items.get(key).and_then(|d| d.sell_price);
        let cheapest = merchants
            .iter()
            .filter_map(|(k, m)| m.stock.iter().find(|e| &e.item_key == key).map(|e| (e.buy_price, *k)))
            .min_by_key(|(price, _)| *price);
        let best = merchants
            .iter()
            .filter_map(|(k, m)| sell_price_for(m, key, item_price).map(|p| (p, *k)))
            .max_by_key(|(price, _)| *price);
        if let (Some((buy, seller)), Some((sell, buyer))) = (cheapest, best) {
            if sell > buy {
                out.push(StrictWarning {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "item {key:?}: merchant on prefab {buyer:?} pays {sell} for it but merchant on prefab {seller:?} sells it for {buy}: buying and selling it back makes gold; lower that `sell_price` or raise the `buy_price`"
                    ),
                    kind: "sell_price_above_buy_price",
                });
            }
        }
    }
    out
}

/// `--strict` hygiene for item events in rules: a rule on `item.used:{k}` that runs `UseItem(k)` re-uses the item every frame
/// (with `consume: 0` forever; it never freezes a frame because the event is read next frame), and a `buy_item:` / `use_item:`
/// click bound in a transition or a behavior file does not stop the built-in action, so the click does the built-in action AND
/// the binding (only `global_on` and in-state `on:` bindings in `state_machine.ron` own the event).
fn item_event_rule_warnings(
    state_machine: Option<(&str, &StateMachineAsset)>,
    behaviors: &[(String, StateMachineAsset)],
) -> Vec<StrictWarning> {
    fn is_panel_click(event: &str) -> bool {
        event
            .strip_prefix("ui.button_pressed:")
            .is_some_and(ironhold_core::capabilities::panel_defaults::is_default_backed_trigger)
    }
    fn scan(out: &mut Vec<StrictWarning>, source: &str, fsm: &StateMachineAsset, is_behavior: bool) {
        for b in fsm.global_on.iter().chain(fsm.states.iter().flat_map(|s| s.on.iter())) {
            if let Some(key) = b.event.strip_prefix("item.used:") {
                if b.do_actions.iter().any(|a| matches!(a, Action::UseItem(k) if k == key)) {
                    out.push(StrictWarning {
                        source_file: source.to_string(),
                        message: format!("a rule on {:?} runs UseItem({key:?}): the item is used again every frame, forever with `consume: 0`", b.event),
                        kind: "item_use_reuse_loop",
                    });
                }
            }
            if is_behavior && is_panel_click(&b.event) {
                out.push(StrictWarning {
                    source_file: source.to_string(),
                    message: format!("{:?} is bound in a behavior file, which does not stop the built-in Buy/Use: a click runs both; bind it in state_machine.ron `global_on` or a state's `on:`", b.event),
                    kind: "panel_click_bound_outside_rules",
                });
            }
        }
        for t in &fsm.transitions {
            if is_panel_click(&t.on) {
                out.push(StrictWarning {
                    source_file: source.to_string(),
                    message: format!("{:?} is the `on:` of a transition, which does not stop the built-in Buy/Use: a click runs both; bind it in `global_on` or a state's `on:` as well", t.on),
                    kind: "panel_click_bound_outside_rules",
                });
            }
        }
    }
    let mut out = Vec::new();
    if let Some((src, fsm)) = state_machine {
        scan(&mut out, src, fsm, false);
    }
    for (path, fsm) in behaviors {
        scan(&mut out, path, fsm, true);
    }
    out
}

/// Where a rule runs: in every state (`global_on`, a transition with no `from`) or only while the machine is in one state (that state's `on:`,
/// a transition `from` it, its `exit_actions`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum RuleScope {
    Global,
    State(String),
}

/// The shared trigger-to-actions resolver of the Quit checks: every action that runs when `event` arrives, with the scope in which the machine
/// stands **when the action runs**, which is where `app.quit_unsupported` is read next (the FSM has already moved to a transition's target by then).
/// Covers `global_on`, a state's `on:` and the transitions on the event: a transition's `entry_actions` and the `exit_actions` of its source state(s)
/// all run in `State(t.to)`, and a `global_on` / `on:` rule whose event also triggers a transition runs in the transition's target(s) too (plus the
/// state it was in, when some state it applies in has no transition). Behavior files are not scanned.
fn resolve_event_actions<'a>(fsm: &'a StateMachineAsset, event: &str) -> Vec<(RuleScope, &'a Action)> {
    let transitions: Vec<&FsmTransition> = fsm.transitions.iter().filter(|t| t.on == event).collect();
    let mut out = Vec::new();
    // Scopes a binding's actions run in. `state` is the binding's own state (`None` for `global_on`).
    let binding_scopes = |state: Option<&str>| -> Vec<RuleScope> {
        let applicable: Vec<&&FsmTransition> = transitions.iter().filter(|t| state.is_none() || t.from.is_none() || t.from.as_deref() == state).collect();
        let own = state.map_or(RuleScope::Global, |n| RuleScope::State(n.to_string()));
        if applicable.is_empty() {
            return vec![own];
        }
        let mut scopes: Vec<RuleScope> = applicable.iter().map(|t| RuleScope::State(t.to.clone())).collect();
        // `global_on` applies in every state: one without a transition stays where it is. A state binding is covered when its transition is from-less or from it.
        let covered = state.is_some() || applicable.iter().any(|t| t.from.is_none());
        if !covered {
            scopes.push(own);
        }
        scopes
    };
    for b in fsm.global_on.iter().filter(|b| b.event == event) {
        for scope in binding_scopes(None) {
            out.extend(b.do_actions.iter().map(|a| (scope.clone(), a)));
        }
    }
    for st in &fsm.states {
        for b in st.on.iter().filter(|b| b.event == event) {
            for scope in binding_scopes(Some(&st.name)) {
                out.extend(b.do_actions.iter().map(|a| (scope.clone(), a)));
            }
        }
    }
    for t in &transitions {
        let scope = RuleScope::State(t.to.clone());
        if let Some(target) = fsm.states.iter().find(|s| s.name == t.to) {
            out.extend(target.entry_actions.iter().map(|a| (scope.clone(), a)));
        }
        for source in fsm.states.iter().filter(|s| t.from.as_ref().is_none_or(|f| *f == s.name)) {
            out.extend(source.exit_actions.iter().map(|a| (scope.clone(), a)));
        }
    }
    out
}

/// Whether the project answers `app.quit_unsupported` where a `Quit` runs in `scope`: a global rule always does, a state rule only in that state.
fn has_quit_unsupported_handler(fsm: &StateMachineAsset, scope: &RuleScope) -> bool {
    const EVENT: &str = "app.quit_unsupported";
    let global = fsm.global_on.iter().any(|b| b.event == EVENT) || fsm.transitions.iter().any(|t| t.on == EVENT && t.from.is_none());
    if global {
        return true;
    }
    match scope {
        RuleScope::Global => false,
        RuleScope::State(name) => {
            fsm.states.iter().any(|s| &s.name == name && s.on.iter().any(|b| b.event == EVENT))
                || fsm.transitions.iter().any(|t| t.on == EVENT && t.from.as_deref() == Some(name.as_str()))
        }
    }
}

/// `--strict` Quit checks on `Button` / `IconButton`s (they use `resolve_event_actions`, so a Quit reached through a transition counts):
///  * `quit_button_unhandled`: the button runs Quit, has no `requires_quit: true`, and some Quit scope has no `app.quit_unsupported` handler
///    (a global handler, or one in the same state). On the web Quit cannot close the tab and only emits that event.
///  * `requires_quit_without_quit`: `requires_quit: true` on a button that no rule in `state_machine.ron` runs Quit for (it would vanish on the web for no reason; behavior files are not scanned).
///  * `default_focus_requires_quit`: a scene's `default_focus` is a `requires_quit` button (it does not exist on the web).
/// Strict-only: a native-only project has no problem. Keys and pad buttons bound to Quit and behavior files are not looked at.
fn quit_button_warnings(
    scenes: &[(String, GameSceneV2)],
    state_machine: Option<(&str, &StateMachineAsset)>,
) -> Vec<StrictWarning> {
    let mut out = Vec::new();
    for (scene_path, scene) in scenes {
        for node in walk_ui_nodes(&scene.ui) {
            let (id, action, requires_quit) = match node {
                UiNodeDef::Button(b) => (&b.id, &b.action, b.requires_quit),
                UiNodeDef::IconButton(b) => (&b.id, &b.action, b.requires_quit),
                _ => continue,
            };
            if scene.default_focus.as_deref() == Some(id.as_str()) && requires_quit {
                out.push(StrictWarning {
                    source_file: scene_path.clone(),
                    message: format!("default_focus {id:?} has requires_quit: true, so it does not exist on the web; choose another button"),
                    kind: "default_focus_requires_quit",
                });
            }
            let Some((_, fsm)) = state_machine else { continue };
            let trigger = action.strip_prefix("ui.").unwrap_or(action);
            let quit_scopes: Vec<RuleScope> = resolve_event_actions(fsm, &format!("ui.button_pressed:{trigger}"))
                .into_iter()
                .filter(|(_, a)| matches!(a, Action::Quit))
                .map(|(scope, _)| scope)
                .collect();
            if quit_scopes.is_empty() {
                if requires_quit {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("button {id:?} has requires_quit: true but no rule in state_machine.ron runs Quit, so it would disappear on the web; remove requires_quit or bind Quit"),
                        kind: "requires_quit_without_quit",
                    });
                }
            } else if !requires_quit && quit_scopes.iter().any(|scope| !has_quit_unsupported_handler(fsm, scope)) {
                out.push(StrictWarning {
                    source_file: scene_path.clone(),
                    message: format!("button {id:?} runs Quit, which does nothing in a browser: add requires_quit: true to the button (it is then left out on the web), or add a rule for app.quit_unsupported"),
                    kind: "quit_button_unhandled",
                });
            }
        }
    }
    out
}

// ── Action collection ─────────────────────────────────────────────────────────

fn collect_actions(
    state_machine: Option<(&str, &StateMachineAsset)>,
    behaviors: &[(String, StateMachineAsset)],
    dialogues: &[(String, DialogueDef)],
) -> Vec<(String, Action)> {
    let mut out = Vec::new();

    if let Some((src, fsm)) = state_machine {
        for action in fsm_actions(fsm) {
            out.push((src.to_string(), action));
        }
    }
    for (path, behavior) in behaviors {
        for action in fsm_actions(behavior) {
            out.push((path.clone(), action));
        }
    }
    for (path, dialogue) in dialogues {
        for node in &dialogue.nodes {
            for choice in &node.choices {
                for action in &choice.do_actions {
                    out.push((path.clone(), action.clone()));
                }
            }
        }
    }
    out
}

pub(crate) fn fsm_actions(fsm: &StateMachineAsset) -> Vec<Action> {
    let mut out = Vec::new();
    for state in &fsm.states {
        out.extend(state.entry_actions.iter().cloned());
        out.extend(state.exit_actions.iter().cloned());
        for binding in &state.on {
            out.extend(binding.do_actions.iter().cloned());
        }
    }
    for binding in &fsm.global_on {
        out.extend(binding.do_actions.iter().cloned());
    }
    out
}

// ── SetUiVisible checks ───────────────────────────────────────────────────────

/// Name of a panel/ActionBar node kind `SetUiVisible` must not hide (see `ui_set_visible.md`).
fn unhideable_kind(node: &UiNodeDef) -> Option<(&'static str, &str)> {
    match node {
        UiNodeDef::ActionBar(d) => Some(("ActionBar", &d.id)),
        UiNodeDef::DialoguePanel(d) => Some(("DialoguePanel", &d.id)),
        UiNodeDef::InventoryPanel(d) => Some(("InventoryPanel", &d.id)),
        UiNodeDef::ShopPanel(d) => Some(("ShopPanel", &d.id)),
        UiNodeDef::ContainerPanel(d) => Some(("ContainerPanel", &d.id)),
        _ => None,
    }
}

/// `SetUiVisible` checks: non-empty id, id exists in some scene/overlay `ui:` tree (nested
/// Groups included), and no occurrence is or contains a panel/ActionBar. `actions` is the shared
/// collection, which includes ActionBar slot `do_actions` (added in `do_validate`).
fn set_ui_visible_checks(
    scenes: &[(String, GameSceneV2)],
    actions: &[(String, Action)],
    scenes_parsed_cleanly: bool,
    errors: &mut Vec<CrossFileError>,
) {
    let mut found: Vec<(&str, &str)> = actions
        .iter()
        .filter_map(|(src, a)| match a {
            Action::SetUiVisible { id, .. } => Some((src.as_str(), id.as_str())),
            _ => None,
        })
        .collect();

    let mut reported: HashSet<(String, String, String)> = HashSet::new(); // det: lookup-only
    for (source, id) in found {
        if id.is_empty() {
            errors.push(CrossFileError {
                source_file: source.to_string(),
                message: "SetUiVisible has an empty id; use the id of a UI node (Groups and leaves need a non-empty id to be addressable)".to_string(),
                error_type: "set_ui_visible_empty_id",
            });
            continue;
        }
        let mut occurrences = 0usize;
        for (scene_path, scene) in scenes {
            for node in walk_ui_nodes(&scene.ui) {
                if node.id() != id {
                    continue;
                }
                occurrences += 1;
                for inner in walk_ui_nodes(std::slice::from_ref(node)) {
                    let Some((kind, inner_id)) = unhideable_kind(inner) else { continue };
                    if !reported.insert((id.to_string(), scene_path.clone(), inner_id.to_string())) {
                        continue;
                    }
                    let is_target = inner_id == id;
                    let message = if kind == "ActionBar" && is_target {
                        format!(
                            "SetUiVisible target {:?} (scene {}) is an ActionBar; an ActionBar cannot be hidden at runtime yet (its keys would keep firing while hidden).",
                            id, scene_path
                        )
                    } else if kind == "ActionBar" {
                        format!(
                            "SetUiVisible target {:?} (scene {}) contains ActionBar {:?}; move the bar out of this Group (its keys would keep firing while it is hidden).",
                            id, scene_path, inner_id
                        )
                    } else {
                        let (open, close) = match kind {
                            "DialoguePanel" => ("StartDialogue", "EndDialogue"),
                            "ShopPanel" => ("OpenShop", "CloseShop"),
                            "ContainerPanel" => ("OpenContainer", "CloseContainer"),
                            _ => ("OpenInventory", "CloseInventory"),
                        };
                        format!(
                            "SetUiVisible target {:?} (scene {}) {} {} {:?}; panels open and close with {}/{}, not SetUiVisible.",
                            id, scene_path, if is_target { "is" } else { "contains" }, kind, inner_id,
                            open, close
                        )
                    };
                    errors.push(CrossFileError {
                        source_file: source.to_string(),
                        message,
                        error_type: "set_ui_visible_unhideable_target",
                    });
                }
            }
        }
        if occurrences == 0 && scenes_parsed_cleanly && !scenes.is_empty() {
            errors.push(CrossFileError {
                source_file: source.to_string(),
                message: format!(
                    "SetUiVisible id {:?} matches no UI node in any scene or overlay (check for a typo)",
                    id
                ),
                error_type: "set_ui_visible_unknown_id",
            });
        }
    }
}

// ── Cross-file checks ─────────────────────────────────────────────────────────

/// The number of `tags: ["player"]` entities a scene places and whether it places a
/// `tags: ["flycam"]` entity: the same tag rule the runtime uses to decide whether a scene
/// is a co-op scene (`scene_loader.rs`). Open seats (`seats:` entries) are not placed players. A prefab
/// tagged both `flycam` and `player` counts as a flycam (the runtime branches on the flycam tag first).
///
/// Known small difference from the runtime, deliberately not modelled: the runtime also skips a
/// primitive-shaped player in a terrain scene and a player whose model key is missing from the asset
/// catalog (neither spawns), while this counts them as placed players. `validate` reports those
/// two cases with their own errors.
fn scene_player_count(scene: &GameSceneV2, catalog: &PrefabCatalog) -> (usize, bool) {
    let mut players = 0;
    let mut has_flycam = false;
    for entity in &scene.entities {
        let Some(prefab) = catalog.prefabs.get(&entity.prefab) else { continue };
        if prefab.is_flycam() {
            has_flycam = true;
        } else if prefab.is_player() {
            players += 1;
        }
    }
    (players, has_flycam)
}

/// One player a scene places in `entities:` (a `tags: ["player"]` prefab, not a flycam), with the seat the runtime will give it. The slot comes
/// from the engine's own `PlayerSlots::reserve_scene` (explicit seats first, then seatless players take the lowest free seats), so `validate` and the
/// scene loader can never disagree about who is p1.
struct ScenePlayer<'a> {
    entity_id: &'a str,
    seat: Option<SeatRef>,
    prefab: &'a PrefabDef,
    slot: u32,
}

fn scene_players<'a>(scene: &'a GameSceneV2, catalog: &'a PrefabCatalog) -> Vec<ScenePlayer<'a>> {
    let placed: Vec<(&SceneEntityDef, &PrefabDef)> = scene
        .entities
        .iter()
        .filter_map(|e| catalog.prefabs.get(&e.prefab).map(|p| (e, p)))
        .filter(|(_, p)| p.is_player() && !p.is_flycam())
        .collect();
    let requested: Vec<Option<u32>> = placed.iter().map(|(e, _)| e.seat.map(|s| s.index())).collect();
    let assigned = PlayerSlots::default().reserve_scene(&requested, false);
    placed
        .into_iter()
        .zip(assigned)
        .map(|((e, prefab), (slot, _))| ScenePlayer { entity_id: &e.id, seat: e.seat, prefab, slot })
        .collect()
}

/// The prefab of the player that sits in `slot` of this scene (`None` when no placed player does).
fn scene_prefab_for_slot<'a>(scene: &'a GameSceneV2, catalog: &'a PrefabCatalog, slot: u32) -> Option<&'a PrefabDef> {
    scene_players(scene, catalog).into_iter().find(|p| p.slot == slot).map(|p| p.prefab)
}

/// The seat an `ActionBar` (or camera action) names, as an index: no `seat:` counts as p1, like the runtime's `owns_slot`.
fn bar_slot(seat: Option<SeatRef>) -> u32 {
    seat.map_or(0, |s| s.index())
}

/// `open seat p3` or `open seats p3 and p4`: how a message names the open seats of one scene.
fn open_seats_text(scene: &GameSceneV2) -> String {
    let mut names: Vec<String> = scene.open_seats().iter().map(|o| seat_text(o.seat.index())).collect();
    names.dedup();
    if names.len() == 1 { format!("open seat {}", names[0]) } else { format!("open seats {}", names.join(" and ")) }
}

fn seat_text(slot: u32) -> String {
    ironhold_core::schema::seat_name(slot)
}

/// How a message names a scene: its `name:`, or its file path when it has none.
fn scene_label<'a>(scene: &'a GameSceneV2, path: &'a str) -> &'a str {
    if scene.name.is_empty() { path } else { &scene.name }
}

/// Every `Action::Spawn` of a player prefab across the project's logic files: `(source file, prefab key, seat)`. Players a `Spawn` creates are not tied to
/// one scene, so every seat check treats them project-wide.
pub(crate) fn player_spawns<'a>(actions: &'a [(String, Action)], catalog: &'a PrefabCatalog) -> Vec<(&'a str, &'a str, Option<SeatRef>)> {
    actions
        .iter()
        .filter_map(|(src, a)| match a {
            Action::Spawn { prefab, seat, .. } if catalog.prefabs.get(prefab).is_some_and(|p| p.is_player()) => Some((src.as_str(), prefab.as_str(), *seat)),
            _ => None,
        })
        .collect()
}

/// Seat checks that are hard errors (S1b-1a identity): `duplicate_seat`, `missing_seat`, `seat_on_non_player`, `unknown_seat_ref`.
fn seat_errors(project: LoadedProject, errors: &mut Vec<CrossFileError>) {
    let LoadedProject { prefab_catalog, asset_catalog, scenes, actions, .. } = project;
    let Some(catalog) = prefab_catalog else { return };
    let spawns = player_spawns(actions, catalog);

    for (scene_path, scene) in scenes {
        let label = scene_label(scene, scene_path);
        // seat_on_non_player: a `seat:` only means something on a player.
        for e in &scene.entities {
            let Some(prefab) = catalog.prefabs.get(&e.prefab) else { continue };
            if let Some(seat) = e.seat {
                if !prefab.is_player() || prefab.is_flycam() {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "entity {:?} has seat: \"{seat}\", but prefab {:?} is not a player (no `tags: [\"player\"]`); a seat belongs on a player (a prefab tagged both \"player\" and \"flycam\" spawns as a flycam). Remove the seat: or fix the tags",
                            e.id, e.prefab
                        ),
                        error_type: "seat_on_non_player",
                    });
                }
            }
        }

        let players = scene_players(scene, catalog);
        // duplicate_seat: two explicit equal seats.
        let mut seen: std::collections::BTreeMap<u32, &str> = std::collections::BTreeMap::new();
        for p in &players {
            let Some(seat) = p.seat else { continue };
            if let Some(first) = seen.get(&seat.index()) {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "two players in scene {label:?} ask for seat {seat} (entity {first} and entity {}); give each player its own seat:",
                        p.entity_id
                    ),
                    error_type: "duplicate_seat",
                });
            } else {
                seen.insert(seat.index(), p.entity_id);
            }
        }
        // duplicate_seat, open-seat half: a `seats:` entry for a seat a placed player holds (it can never be joined), and two `seats:` entries for one seat.
        let mut open_seen: Vec<u32> = Vec::new();
        for open in scene.open_seats() {
            let slot = open.seat.index();
            let seat = seat_text(slot);
            if let Some(p) = players.iter().find(|p| p.slot == slot) {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "seat {seat} is filled twice in scene {label:?} (entity {} and an open seat entry in seats:); an open seat starts empty, so a placed player cannot sit in it. Remove the seats: entry, or give entity {} another seat:",
                        p.entity_id, p.entity_id
                    ),
                    error_type: "duplicate_seat",
                });
            } else if open_seen.contains(&slot) {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "seat {seat} is filled twice in scene {label:?} (two open seat entries in seats:); the second one can never be used. Remove one of them, or give it another seat:"
                    ),
                    error_type: "duplicate_seat",
                });
            }
            open_seen.push(slot);
        }
        // missing_seat: with two or more placed players every player needs a seat. (A seatless `Spawn` of a player prefab is a `--strict` warning,
        // see `seat_warnings`: a `Spawn` is not tied to one scene.)
        if players.len() >= 2 {
            for p in players.iter().filter(|p| p.seat.is_none()) {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "scene {label:?} has {} players and entity {} has no seat (write seat: \"p1\" to \"p{MAX_SPLIT_PLAYERS}\" on every player)",
                        players.len(), p.entity_id
                    ),
                    error_type: "missing_seat",
                });
            }
        }
    }

    // seat_on_non_player for `Spawn`.
    for (src, action) in actions {
        if let Action::Spawn { prefab, seat: Some(seat), .. } = action {
            if catalog.prefabs.get(prefab).is_some_and(|p| !p.is_player()) {
                errors.push(CrossFileError {
                    source_file: src.clone(),
                    message: format!("Spawn of prefab {prefab:?} has seat: \"{seat}\", but the prefab is not a player (no `tags: [\"player\"]`); remove the seat: or tag the prefab"),
                    error_type: "seat_on_non_player",
                });
            }
        }
    }

    // join_seat_not_open: `JoinPlayerBySeat(s)` names a seat that no scene of the project opens in `seats:`, so every such join is refused at run time.
    // Project-wide (the rule is not tied to one scene); the strict `join_seat_not_open_here` covers the scene-scoped case.
    let declared: std::collections::BTreeSet<u32> = scenes
        .iter()
        .flat_map(|(_, scene)| {
            let placed: Vec<u32> = scene_players(scene, catalog).iter().map(|p| p.slot).collect();
            check_open_seats(scene, &placed, catalog, asset_catalog).0 .0.into_iter().map(|o| o.slot)
        })
        .collect();
    let mut reported_not_open: Vec<(String, u32)> = Vec::new();
    for (src, action) in actions {
        let Action::JoinPlayerBySeat(seat) = action else { continue };
        if declared.contains(&seat.index()) || reported_not_open.contains(&(src.clone(), seat.index())) {
            continue;
        }
        reported_not_open.push((src.clone(), seat.index()));
        errors.push(CrossFileError {
            source_file: src.clone(),
            message: format!(
                "JoinPlayerBySeat(\"{seat}\") names seat {seat}, but no scene in this project opens it (no usable seats: entry for {seat}: a seat a placed player holds is not open), so the join is always refused. Add a seats: entry for {seat} to the scene that should open it, or fix the seat"
            ),
            error_type: "join_seat_not_open",
        });
    }

    // unknown_seat_ref: an ActionBar or camera action that names a seat nobody in the project fills. Project-wide on purpose (any scene, any Spawn,
    // any open seat in `seats:`): a per-scene check would need `LoadScene` reachability.
    let filled = filled_seats(scenes, catalog, &spawns);
    for (scene_path, scene) in scenes {
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::ActionBar(bar) = node else { continue };
            if let Some(seat) = bar.seat {
                if !filled.contains(&seat.index()) {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!("ActionBar {:?} is for seat {seat}, but no player in this project can fill that seat (no scene places one, no Spawn names it, no seats: entry opens it)", bar.id),
                        error_type: "unknown_seat_ref",
                    });
                }
            }
        }
    }
    for (src, action) in actions {
        let (name, seat) = match action {
            Action::CameraShake { seat: Some(seat), .. } => ("CameraShake", *seat),
            Action::SetCameraMode { seat: Some(seat), .. } => ("SetCameraMode", *seat),
            _ => continue,
        };
        if !filled.contains(&seat.index()) {
            errors.push(CrossFileError {
                source_file: src.clone(),
                message: format!("{name} is for seat {seat}, but no player in this project can fill that seat (no scene places one, no Spawn names it, no seats: entry opens it)"),
                error_type: "unknown_seat_ref",
            });
        }
    }
}

/// Every seat some player can fill: placed players (as the runtime assigns them), `Spawn`s (a seatless one is p1) and the open seats of a scene (`seats:`).
fn filled_seats(scenes: &[(String, GameSceneV2)], catalog: &PrefabCatalog, spawns: &[(&str, &str, Option<SeatRef>)]) -> std::collections::BTreeSet<u32> {
    let mut filled = std::collections::BTreeSet::new();
    for (_, scene) in scenes {
        filled.extend(scene_players(scene, catalog).iter().map(|p| p.slot));
        filled.extend(scene.open_seats().iter().map(|o| o.seat.index()));
    }
    filled.extend(spawns.iter().map(|(_, _, seat)| bar_slot(*seat)));
    filled
}

/// `--strict` seat checks: `seat_gap` and `action_bar_without_seat`.
fn seat_warnings(project: LoadedProject) -> Vec<StrictWarning> {
    let LoadedProject { prefab_catalog, asset_catalog, scenes, actions, state_machine, behaviors, .. } = project;
    let mut out = Vec::new();
    let Some(catalog) = prefab_catalog else { return out };
    let spawns = player_spawns(actions, catalog);
    let triggers = join_triggers(state_machine);
    let any_join_player = actions.iter().any(|(_, a)| matches!(a, Action::JoinPlayer));
    for (scene_path, scene) in scenes {
        let label = scene_label(scene, scene_path);
        let players = scene_players(scene, catalog);
        // open_seat_no_join_action: no join action for this open seat exists anywhere in the project's actions: the state machine, the behaviors, the dialogues,
        // the items and the scenes' action bar slots (`project.actions`). The trigger that runs the action is not checked (so it is "no join action found", never
        // "unreachable"), and an `EmitEvent` chain is not followed.
        let unreachable: Vec<String> = scene
            .open_seats()
            .iter()
            .filter(|o| !any_join_player && !actions.iter().any(|(_, a)| matches!(a, Action::JoinPlayerBySeat(s) if *s == o.seat)))
            .map(|o| seat_text(o.seat.index()))
            .collect();
        if !unreachable.is_empty() {
            let (noun, verb) = if unreachable.len() == 1 { ("open seat", "has") } else { ("open seats", "have") };
            out.push(StrictWarning {
                source_file: scene_path.clone(),
                message: format!(
                    "scene {label:?}: {noun} {} {verb} no join action: no JoinPlayer and no JoinPlayerBySeat for {} was found anywhere in the project's actions (state machine, behaviors, dialogues, items and action bar slots; the trigger is not checked and an EmitEvent chain is not followed), so nobody can fill {}. Add a rule that runs JoinPlayer, or JoinPlayerBySeat(\"{}\")",
                    unreachable.join(" and "),
                    if unreachable.len() == 1 { "it" } else { "them" },
                    if unreachable.len() == 1 { "it" } else { "them" },
                    unreachable[0]
                ),
                kind: "open_seat_no_join_action",
            });
        }
        // (the coop.player_joined:<seat> bindings are checked once per project, after the scene loop)
        // join_seat_not_open_here: a join by seat that this scene itself triggers (an action bar slot of the scene, or one of its own key or unclaimed
        // pad bindings whose rule runs it) for a seat this scene does not open. A rule in the state machine can run in any scene, so only the scene's
        // own triggers are judged.
        {
            let opens = |seat: SeatRef| scene.open_seats().iter().any(|o| o.seat == seat);
            let mut here: Vec<SeatRef> = Vec::new();
            for node in walk_ui_nodes(&scene.ui) {
                let UiNodeDef::ActionBar(bar) = node else { continue };
                for slot in &bar.slots {
                    for action in &slot.do_actions {
                        if let Action::JoinPlayerBySeat(seat) = action {
                            here.push(*seat);
                        }
                    }
                }
            }
            let mut scene_triggers: Vec<&String> = scene.scene_key_bindings.values().chain(scene.scene_unclaimed_gamepad_bindings.values()).collect();
            scene_triggers.sort();
            for trigger in scene_triggers {
                for (jt, jseat) in &triggers {
                    if jt == trigger {
                        if let Some(seat) = jseat {
                            here.push(*seat);
                        }
                    }
                }
            }
            let mut warned: Vec<SeatRef> = Vec::new();
            for seat in here {
                if opens(seat) || warned.contains(&seat) {
                    continue;
                }
                warned.push(seat);
                out.push(StrictWarning {
                    source_file: scene_path.clone(),
                    message: format!(
                        "scene {label:?} triggers JoinPlayerBySeat(\"{seat}\"), but this scene does not open seat {seat} (no seats: entry for {seat}), so the join is refused here. Add a seats: entry for {seat} to this scene, or trigger the join from a scene that opens it"
                    ),
                    kind: "join_seat_not_open_here",
                });
            }
        }
        // missing_seat, the `Spawn` half: a seatless `Spawn` of a player prefab means p1, and this scene already places a player. A `Spawn` is not tied to
        // one scene, so this is a project-wide guess and only a warning.
        if !players.is_empty() {
            for (src, prefab, _) in spawns.iter().filter(|(_, _, s)| s.is_none()) {
                out.push(StrictWarning {
                    source_file: (*src).to_string(),
                    message: format!(
                        "Spawn of player prefab {prefab:?} has no seat, and scene {label:?} already places a player; a Spawn without a seat means p1. Write seat: \"p1\" to \"p{MAX_SPLIT_PLAYERS}\" on the Spawn"
                    ),
                    kind: "missing_seat",
                });
            }
        }
        // seat_gap: p1 and p3 placed, nobody in p2. A seat a `Spawn(seat:)` fills is not a gap; a seatless player takes the lowest gap itself. A scene with
        // no placed players has nothing to leave a gap in.
        if !players.is_empty() && players.iter().all(|p| p.seat.is_some()) {
            let mut seats: std::collections::BTreeSet<u32> = players.iter().map(|p| p.slot).collect();
            seats.extend(spawns.iter().filter(|(_, _, s)| s.is_some()).map(|(_, _, s)| bar_slot(*s)));
            seats.extend(scene.open_seats().iter().map(|o| o.seat.index()));
            if let Some(&max) = seats.iter().next_back() {
                let gaps: Vec<String> = (0..max).filter(|n| !seats.contains(n)).map(seat_text).collect();
                if !gaps.is_empty() {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!(
                            "scene {label:?} fills seat {} but leaves {} empty; the viewports stay next to each other, so the viewport of the seat {} player is labelled {}; seat {} has no seats: entry, so nobody can join it later either. Fill the gap, open it in seats:, or move the player down",
                            seat_text(max), gaps.join(", "), seat_text(max), PlayerSlot(max).label(), gaps.join(", ")
                        ),
                        kind: "seat_gap",
                    });
                }
            }
        }
        // action_bar_without_seat: with two or more players a bar with no seat: belongs to p1 (a false positive on a deliberate shared bar).
        if players.len() >= 2 {
            for node in walk_ui_nodes(&scene.ui) {
                let UiNodeDef::ActionBar(bar) = node else { continue };
                if bar.seat.is_none() {
                    out.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!(
                            "ActionBar {:?} has no seat in a scene with {} players, so it belongs to p1; write seat: \"p1\" to say so, or give each player their own bar",
                            bar.id, players.len()
                        ),
                        kind: "action_bar_without_seat",
                    });
                }
            }
        }
    }
    // coop_player_joined_unknown_seat: a `coop.player_joined:<seat>` event binding (a state machine or behavior rule, or a transition) whose suffix is not
    // a seat (`p1` to `p4`, spelled exactly like everywhere else in RON), or names a seat no scene opens in `seats:` (so the event can never fire).
    let opened: std::collections::BTreeSet<u32> = scenes
        .iter()
        .flat_map(|(_, scene)| {
            let placed: Vec<u32> = scene_players(scene, catalog).iter().map(|p| p.slot).collect();
            check_open_seats(scene, &placed, catalog, asset_catalog).0 .0.into_iter().map(|o| o.slot)
        })
        .collect();
    let mut logic: Vec<(&str, &StateMachineAsset)> = Vec::new();
    if let Some((src, fsm)) = state_machine {
        logic.push((src, fsm));
    }
    logic.extend(behaviors.iter().map(|(path, fsm)| (path.as_str(), fsm)));
    for (src, fsm) in logic {
        for event in fsm_bound_events(fsm) {
            let Some(suffix) = event.strip_prefix("coop.player_joined:") else { continue };
            let message = match SeatRef::parse(suffix) {
                Err(_) => format!(
                    "binding {event:?}: {suffix:?} is not a seat, so the event never fires. Name a seat exactly as in seats: (\"p1\" to \"p{MAX_SPLIT_PLAYERS}\"), e.g. \"coop.player_joined:p3\""
                ),
                Ok(seat) if !opened.contains(&seat.index()) => format!(
                    "binding {event:?}: no scene in this project opens seat {seat} in seats:, so nobody ever joins it and the event never fires. Add a seats: entry for {seat}, or bind the seat a scene opens"
                ),
                Ok(_) => continue,
            };
            out.push(StrictWarning { source_file: src.to_string(), message, kind: "coop_player_joined_unknown_seat" });
        }
    }
    out
}

/// Every event name an FSM file binds: in-state bindings, global bindings and transitions.
fn fsm_bound_events(fsm: &StateMachineAsset) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for state in &fsm.states {
        out.extend(state.on.iter().map(|b| b.event.clone()));
    }
    out.extend(fsm.global_on.iter().map(|b| b.event.clone()));
    out.extend(fsm.transitions.iter().map(|t| t.on.clone()));
    out
}

// ── Seat inputs (S1b-1b): which keys and controller each seat uses ─────────────

/// How a seat is filled in a scene, for the input checks: placed by the scene, created by a project-wide `Spawn`, or only ever filled by `JoinPlayer`
/// (an open seat of the scene, a `seats:` entry, whose seat no placed player holds; its configured controller is ignored at run time).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SeatUseKind {
    Placed,
    Spawned,
    JoinOnly,
}

/// One seat as a scene uses it, with the inputs it resolves to (`InputMap::resolve`: the seat's entry in `seat_inputs`, then the prefab's `controls`).
pub(crate) struct SeatUse {
    pub(crate) slot: u32,
    /// The prefab key of the player in this seat.
    pub(crate) prefab_key: String,
    /// For messages: `entity player_02`, `a Spawn of prefab "x"`, `open seat p3 (prefab "y")`.
    who: String,
    pub(crate) kind: SeatUseKind,
    pub(crate) inputs: InputMap,
    pub(crate) controls: ControlScheme,
    pub(crate) has_entry: bool,
}

fn seat_inputs_entry(config: Option<&ProjectConfig>, slot: u32) -> Option<&SeatInputsDef> {
    config.and_then(|c| c.seat_inputs.iter().find(|e| e.seat.index() == slot))
}

/// Every seat a scene uses. `Spawn`s count project-wide (a `Spawn` is not tied to one scene, like `missing_seat`).
pub(crate) fn scene_seat_uses(
    scene: &GameSceneV2,
    catalog: &PrefabCatalog,
    spawns: &[(&str, &str, Option<SeatRef>)],
    config: Option<&ProjectConfig>,
) -> Vec<SeatUse> {
    let mut out = Vec::new();
    let mut push = |slot: u32, who: String, kind: SeatUseKind, prefab_key: &str, prefab: &PrefabDef| {
        let entry = seat_inputs_entry(config, slot);
        let controls = prefab.components.controls;
        out.push(SeatUse { slot, prefab_key: prefab_key.to_string(), who, kind, inputs: InputMap::resolve(entry, controls, slot), controls, has_entry: entry.is_some() });
    };
    let placed = scene_players(scene, catalog);
    for p in &placed {
        let key = scene.entities.iter().find(|e| e.id == p.entity_id).map_or("", |e| e.prefab.as_str());
        push(p.slot, format!("entity {}", p.entity_id), SeatUseKind::Placed, key, p.prefab);
    }
    for (_, prefab_key, seat) in spawns {
        if let Some(prefab) = catalog.prefabs.get(*prefab_key) {
            push(bar_slot(*seat), format!("a Spawn of prefab {prefab_key:?}"), SeatUseKind::Spawned, prefab_key, prefab);
        }
    }
    let mut open_done: Vec<u32> = Vec::new();
    for open in scene.open_seats() {
        let slot = open.seat.index();
        let prefab_key = &open.prefab;
        let Some(prefab) = catalog.prefabs.get(prefab_key) else { continue };
        if !prefab.is_player() || prefab.is_flycam() || placed.iter().any(|p| p.slot == slot) || open_done.contains(&slot) {
            continue;
        }
        open_done.push(slot);
        push(slot, format!("open seat {} (prefab {prefab_key:?})", seat_text(slot)), SeatUseKind::JoinOnly, prefab_key, prefab);
    }
    out
}

/// The `(field, key)` pairs two seats are compared on: the keyboard keys of an `InputMap` except `interact` (one shared interact key is the design:
/// Decision 15 of the seat redesign).
fn seat_compared_keys(inputs: &InputMap) -> Vec<(&'static str, String)> {
    input_map_key_fields(inputs)
        .into_iter()
        .filter(|(name, _)| *name != "interact")
        .filter_map(|(name, value)| InputMap::parse_key(value).map(|kc| (name, format!("{kc:?}"))))
        .collect()
}

fn project_file_name(project_dir: &Path) -> String {
    find_project_ron(project_dir).unwrap_or_else(|| "the project file".to_string())
}

/// Triggers (`ui.button_pressed:<trigger>`) whose rules run `Action::JoinPlayer` (`None`: the next free open seat) or `Action::JoinPlayerBySeat(seat)`.
pub(crate) fn join_triggers(state_machine: Option<(&str, &StateMachineAsset)>) -> Vec<(String, Option<SeatRef>)> {
    let mut out: Vec<(String, Option<SeatRef>)> = Vec::new();
    let Some((_, fsm)) = state_machine else { return out };
    let bindings = fsm.states.iter().flat_map(|s| s.on.iter()).chain(fsm.global_on.iter());
    for binding in bindings {
        let Some(trigger) = binding.event.strip_prefix("ui.button_pressed:") else { continue };
        for action in &binding.do_actions {
            let seat = match action {
                Action::JoinPlayer => None,
                Action::JoinPlayerBySeat(seat) => Some(*seat),
                _ => continue,
            };
            if !out.contains(&(trigger.to_string(), seat)) {
                out.push((trigger.to_string(), seat));
            }
        }
    }
    out
}

/// The seat-input checks that are hard errors: `seat_unconfigured`, `seats_share_key`, `duplicate_gamepad`, `gamepad_key_on_keyboard_seat`.
/// Skipped when the project has no `.project.ron` (there is nowhere to write a `seat_inputs:` entry, so nothing can be reported as missing).
fn seat_input_errors(project: LoadedProject, errors: &mut Vec<CrossFileError>) {
    let LoadedProject { project_dir, project_config, prefab_catalog, scenes, actions, .. } = project;
    let (Some(config), Some(catalog)) = (project_config, prefab_catalog) else { return };
    let spawns = player_spawns(actions, catalog);
    let project_file = project_file_name(project_dir);
    for (scene_path, scene) in scenes {
        let label = scene_label(scene, scene_path);
        let uses = scene_seat_uses(scene, catalog, &spawns, Some(config));
        // seat_unconfigured: p2 to p4 used without an entry (p1 takes the defaults silently).
        let mut reported: Vec<u32> = Vec::new();
        for u in &uses {
            if u.slot != 0 && !u.has_entry && !reported.contains(&u.slot) {
                reported.push(u.slot);
                let seat = seat_text(u.slot);
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "seat {seat} is used in scene {label:?} ({}) but has no entry in seat_inputs: of {project_file}; it would get the default keys, the same as seat p1. Add (seat: \"{seat}\", forward: .., run: .., target_next: ..) to seat_inputs.",
                        u.who
                    ),
                    error_type: "seat_unconfigured",
                });
            }
        }
        // seats_share_key: the same key for two seats (a seat with no entry is already `seat_unconfigured`).
        let mut seen: Vec<(u32, u32, String)> = Vec::new();
        for (i, a) in uses.iter().enumerate() {
            for b in &uses[i + 1..] {
                if a.slot == b.slot || (a.slot != 0 && !a.has_entry) || (b.slot != 0 && !b.has_entry) {
                    continue;
                }
                let (lo, hi) = if a.slot < b.slot { (a, b) } else { (b, a) };
                for (role_lo, key_lo) in seat_compared_keys(&lo.inputs) {
                    for (role_hi, key_hi) in seat_compared_keys(&hi.inputs) {
                        if key_lo != key_hi || seen.contains(&(lo.slot, hi.slot, key_lo.clone())) {
                            continue;
                        }
                        seen.push((lo.slot, hi.slot, key_lo.clone()));
                        let written = |u: &SeatUse, role: &str| matches!(u.inputs.sources.get(role), Some(ironhold_core::schema::player::BindingSource::Authored));
                        let (a_seat, b_seat) = (seat_text(lo.slot), seat_text(hi.slot));
                        let what = if role_lo == role_hi { format!("for {role_lo}") } else { format!("({a_seat} {role_lo}, {b_seat} {role_hi})") };
                        let why = if role_lo != role_hi {
                            String::new()
                        } else {
                            match (written(lo, role_lo), written(hi, role_hi)) {
                                (false, false) => format!(" (neither writes {role_lo}, so both use the default)"),
                                (true, false) => format!(" (seat {a_seat} writes it, seat {b_seat} uses the default)"),
                                (false, true) => format!(" (seat {b_seat} writes it, seat {a_seat} uses the default)"),
                                (true, true) => " (both write it)".to_string(),
                            }
                        };
                        let key_text = input_map_key_fields(&hi.inputs).into_iter().find(|(n, _)| *n == role_hi).map_or(key_hi.clone(), |(_, k)| k.to_string());
                        errors.push(CrossFileError {
                            source_file: scene_path.clone(),
                            message: format!(
                                "seats {a_seat} and {b_seat} both use {key_text} {what} in scene {label:?}{why}; one press drives both players. Write {role_hi}: \"..\" with another key in the seat_inputs entry of seat {b_seat}."
                            ),
                            error_type: "seats_share_key",
                        });
                    }
                }
            }
        }
        // duplicate_gamepad: two seats on one controller (join-only seats are left out: their controller is ignored).
        let mut by_pad: Vec<(usize, &SeatUse)> = Vec::new();
        for u in uses.iter().filter(|u| u.kind != SeatUseKind::JoinOnly) {
            let Some(pad) = u.inputs.gamepad_index else { continue };
            if let Some((_, first)) = by_pad.iter().find(|(p, f)| *p == pad && f.slot != u.slot) {
                let describe = |s: &SeatUse| match seat_inputs_entry(Some(config), s.slot).and_then(|e| e.gamepad).flatten() {
                    Some(n) => format!("{} writes gamepad: {n}", seat_text(s.slot)),
                    None => format!("{} by default", seat_text(s.slot)),
                };
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "seats {} and {} both use controller {} ({}, {}); write gamepad: None on {} if {} plays on the keyboard, or give {} another number.",
                        seat_text(first.slot), seat_text(u.slot), pad + 1, describe(first), describe(u),
                        seat_text(first.slot), seat_text(first.slot), seat_text(u.slot)
                    ),
                    error_type: "duplicate_gamepad",
                });
            } else if !by_pad.iter().any(|(p, f)| *p == pad && f.slot == u.slot) {
                by_pad.push((pad, u));
            }
        }
        // gamepad_key_on_keyboard_seat: a slot `gamepad_key` on a seat that writes `gamepad: None`.
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::ActionBar(bar) = node else { continue };
            let slot = bar_slot(bar.seat);
            if !matches!(seat_inputs_entry(Some(config), slot).map(|e| e.gamepad), Some(Some(None))) {
                continue;
            }
            for s in &bar.slots {
                let Some(gk) = &s.gamepad_key else { continue };
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "ActionBar {:?} slot {:?} declares gamepad_key {gk:?}, but seat {} writes gamepad: None in seat_inputs, so this binding will never fire from a controller (the slot's keyboard key, if any, still works). Remove gamepad: None from that seat, or remove gamepad_key.",
                        bar.id, s.key, seat_text(slot)
                    ),
                    error_type: "gamepad_key_on_keyboard_seat",
                });
            }
        }
    }
}

/// `--strict` seat-input checks: `gamepad_on_join_only_seat`, `unused_seat_inputs`, a `gamepad:` above the seat count, a duplicate key inside one
/// seat, and `components.controls`/`target_range` on a prefab that is not a player.
fn seat_input_warnings(project: LoadedProject) -> Vec<StrictWarning> {
    let LoadedProject { project_dir, project_config, prefab_catalog, scenes, actions, .. } = project;
    let mut out = Vec::new();
    let Some(catalog) = prefab_catalog else { return out };
    let spawns = player_spawns(actions, catalog);
    // join_scene_seat_seeds_pad: a scene with join slots whose placed
    // seats keep the default controller (no `gamepad:` written): a newcomer's controller can bind to such a seat instead of joining.
    // (Only with a project file: the entries that fix these cannot be written without one.)
    for (scene_path, scene) in scenes.iter().filter(|_| project_config.is_some()) {
        let label = scene_label(scene, scene_path);
        let uses = scene_seat_uses(scene, catalog, &spawns, project_config);
        if uses.iter().any(|u| u.kind == SeatUseKind::JoinOnly) {
            let mut seeds: Vec<u32> = uses.iter().filter(|u| u.kind == SeatUseKind::Placed && !matches!(seat_inputs_entry(project_config, u.slot).map(|e| e.gamepad), Some(Some(_)))).map(|u| u.slot).collect();
            seeds.sort();
            seeds.dedup();
            if !seeds.is_empty() {
                let names: Vec<String> = seeds.iter().map(|s| seat_text(*s)).collect();
                out.push(StrictWarning {
                    source_file: scene_path.clone(),
                    message: format!(
                        "scene {label:?} lets players join, but seat {} keep{} the default controller (no gamepad: written); a newcomer's controller can bind to such a seat instead of joining. Write gamepad: None on a keyboard seat, or the controller number you mean.",
                        names.join(" and "), if names.len() == 1 { "s" } else { "" }
                    ),
                    kind: "join_scene_seat_seeds_pad",
                });
            }
        }
    }
    if let Some(config) = project_config {
        let project_file = project_file_name(project_dir);
        let mut filled: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        let mut warned_join: Vec<u32> = Vec::new();
        for (scene_path, scene) in scenes {
            let label = scene_label(scene, scene_path);
            for u in scene_seat_uses(scene, catalog, &spawns, Some(config)) {
                filled.insert(u.slot);
                if u.kind == SeatUseKind::JoinOnly && !warned_join.contains(&u.slot) {
                    if let Some(n) = seat_inputs_entry(Some(config), u.slot).and_then(|e| e.gamepad).flatten() {
                        warned_join.push(u.slot);
                        out.push(StrictWarning {
                            source_file: project_file.clone(),
                            message: format!(
                                "seat {} only fills by joining in scene {label:?}, and a joiner binds the controller that pressed the join button, so gamepad: {n} in its seat_inputs entry is ignored there; remove it (the seat keeps gamepad: {n} if a scene places a player in it).",
                                seat_text(u.slot)
                            ),
                            kind: "gamepad_on_join_only_seat",
                        });
                    }
                }
            }
        }
        for entry in &config.seat_inputs {
            let seat = seat_text(entry.seat.index());
            if !filled.contains(&entry.seat.index()) {
                out.push(StrictWarning {
                    source_file: project_file.clone(),
                    message: format!("seat_inputs has an entry for seat {seat}, but no scene places or joins a player in seat {seat} and no Spawn names it"),
                    kind: "unused_seat_inputs",
                });
            }
            if let Some(Some(n)) = entry.gamepad {
                if u32::from(n.get()) > MAX_SPLIT_PLAYERS {
                    out.push(StrictWarning {
                        source_file: project_file.clone(),
                        message: format!("seat {seat}: gamepad: {n} is above the number of seats ({MAX_SPLIT_PLAYERS}); probably a typo (a controller {n} does work when {n} controllers are connected)"),
                        kind: "gamepad_number_above_seats",
                    });
                }
            }
            // The same key twice inside one seat (e.g. `turn_left` and `strafe_left` on one key turn **and** strafe at once), compared on the resolved
            // key. The control scheme changes no key, so one resolve covers both schemes.
            {
                let inputs = InputMap::resolve(Some(entry), ControlScheme::ThirdPerson, entry.seat.index());
                let mut seen: std::collections::BTreeMap<String, &str> = std::collections::BTreeMap::new();
                for (name, value) in input_map_key_fields(&inputs) {
                    let Some(kc) = InputMap::parse_key(value) else { continue };
                    if let Some(first) = seen.insert(format!("{kc:?}"), name) {
                        out.push(StrictWarning {
                            source_file: project_file.clone(),
                            message: format!("seat {seat}: {first} and {name} are both bound to {value:?} -- one key press triggers both actions"),
                            kind: "duplicate_input_key",
                        });
                    }
                }
            }
        }
    }
    for (key, def) in &catalog.prefabs {
        if def.is_player() {
            continue;
        }
        if def.components.controls != ControlScheme::ThirdPerson || (def.components.target_range - DEFAULT_TARGET_RANGE).abs() > f32::EPSILON {
            out.push(StrictWarning {
                source_file: "prefabs/prefabs.ron".to_string(),
                message: format!("prefab {key:?}: components.controls and components.target_range only mean something on a player (`tags: [\"player\"]`); this prefab is not one, so they do nothing"),
                kind: "controls_on_non_player",
            });
        }
    }
    out
}

fn cross_file_checks(project: LoadedProject) -> Vec<CrossFileError> {
    let LoadedProject {
        project_dir, project_config, asset_catalog, prefab_catalog, stat_catalog, item_catalog,
        scenes, dialogues, actions, scenes_parsed_cleanly, ..
    } = project;
    let mut errors = Vec::new();

    set_ui_visible_checks(scenes, actions, scenes_parsed_cleanly, &mut errors);
    item_use_errors(item_catalog, project_config.and_then(|c| c.items_path.as_deref()).unwrap_or("items/items.ron"), &mut errors);
    inventory_bag_errors(project_dir, project_config, scenes, &mut errors);
    action_slot_item_errors(scenes, &mut errors);
    assignable_slot_errors(scenes, actions, item_catalog, &mut errors);
    seat_errors(project, &mut errors);
    seat_input_errors(project, &mut errors);

    // All four catalog types have real schema-level invariants their own `.validate()` enforces
    // (e.g. `AssetCatalog::validate()` rejects an empty `models[]`/`decals[]` path,
    // `PrefabCatalog::validate()` rejects a Foliage prefab missing its `foliage` block,
    // `StatCatalog::validate()` rejects `min > max`/a modifier referencing an undefined stat,
    // `ItemCatalog::validate()` rejects `max_stack: 0`/an empty `display_name`) -- but
    // `do_validate` only ever calls `try_parse`/`load_configured_catalog`, never the parsed
    // catalog's own `.validate()`, so these invariants were runtime-only. Wiring all four in here
    // costs nothing further parse-side; verified against all 15 shipped projects (schema_version
    // 1/2 for asset/prefab catalogs respectively) before adding this. `source_file` resolves each
    // catalog's actually-configured path (mirroring the `items_source` idiom further below),
    // since all four are relocatable via `ProjectConfig` fields -- a hardcoded convention-path
    // literal would misattribute the error on a project that moved one.
    for (catalog_err, convention_path, field_name, error_type) in [
        (
            asset_catalog.and_then(|c| c.validate().err()),
            "assets.ron",
            project_config.and_then(|c| c.asset_catalog.as_deref()),
            "invalid_asset_catalog",
        ),
        (
            prefab_catalog.and_then(|c| c.validate().err()),
            "prefabs/prefabs.ron",
            project_config.and_then(|c| c.prefab_catalog.as_deref()),
            "invalid_prefab_catalog",
        ),
        (
            stat_catalog.and_then(|c| c.validate().err()),
            "stats/stats.ron",
            project_config.and_then(|c| c.stats_path.as_deref()),
            "invalid_stat_catalog",
        ),
        (
            item_catalog.and_then(|c| c.validate().err()),
            "items/items.ron",
            project_config.and_then(|c| c.items_path.as_deref()),
            "invalid_item_catalog",
        ),
    ] {
        let Some(message) = catalog_err else { continue };
        errors.push(CrossFileError {
            source_file: field_name.unwrap_or(convention_path).to_string(),
            message,
            error_type,
        });
    }

    for (source, action) in actions {
        match action {
            Action::SpawnEffect { key, .. } => {
                if let Some(c) = asset_catalog {
                    if !c.effects.contains_key(key) {
                        errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("effect key {:?} not found in assets.ron", key),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            Action::ProjectDecal { key, .. } => {
                if let Some(c) = asset_catalog {
                    if !c.decals.contains_key(key) {
                        errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("decal key {:?} not found in assets.ron", key),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            Action::PlaySound { key, .. } | Action::PlayMusicLoop { key, .. } => {
                if let Some(c) = asset_catalog {
                    if !c.audio.contains_key(key) {
                        errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("audio key {:?} not found in assets.ron", key),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            // See also: Action::Spawn's `spawn_point` reference check further below, in its own
            // loop over `actions` (grouped with the other scene-scoped "union across all scenes"
            // checks rather than here, since it needs `scenes`, not a catalog).
            Action::Spawn { prefab, .. } => {
                if let Some(c) = prefab_catalog {
                    match c.prefabs.get(prefab) {
                        None => errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("prefab key {:?} not found in prefabs.ron", prefab),
                            error_type: "missing_reference",
                        }),
                        // `Action::Spawn` builds its entity through the model path (`asset_catalog.models[prefab.model]`);
                        // primitive meshes and colliders are only built when a scene loads, so this would log a
                        // warning at runtime and spawn nothing.
                        Some(def)
                            if def.kind == ironhold_core::schema::catalog::PrefabKind::Primitive
                                && !asset_catalog.is_some_and(|a| a.models.contains_key(&def.model)) =>
                        {
                            errors.push(CrossFileError {
                                source_file: source.clone(),
                                message: format!(
                                    "Action::Spawn of prefab {:?}, which is `kind: Primitive` with no model in assets.ron: Spawn \
                                     cannot create a primitive-shaped prefab at runtime (it builds the entity from a `model`), so nothing would appear. \
                                     Place it in the scene's `entities:` instead (to bring one back, hide it with \
                                     `SetEntityVisible` and reset its stats), or give the prefab a model",
                                    prefab
                                ),
                                error_type: "spawn_primitive_prefab",
                            });
                        }
                        Some(_) => {}
                    }
                }
            }
            Action::PreloadPrefab(key) => {
                if let Some(c) = prefab_catalog {
                    if !c.prefabs.contains_key(key) {
                        errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("prefab key {:?} not found in prefabs.ron", key),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            Action::PreloadGlb(key) => {
                if let Some(c) = asset_catalog {
                    if !c.models.contains_key(key) {
                        errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("model key {:?} not found in assets.ron", key),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            Action::LoadScene(path)
            | Action::LoadSceneOverlay(path)
            | Action::PreloadScene(path)
            | Action::ToggleOverlay(path) => {
                if !project_dir.join(path).exists() {
                    errors.push(CrossFileError {
                        source_file: source.clone(),
                        message: format!(
                            "scene path {:?} not found on disk (paths are relative to the \
                             project folder, e.g. \"scenes/main.scene.ron\")",
                            path
                        ),
                        error_type: "missing_file",
                    });
                } else if let Some(problem) = path_case_mismatch(project_dir, path) {
                    errors.push(CrossFileError {
                        source_file: source.clone(),
                        message: format!("scene path {:?} {}", path, problem),
                        error_type: "path_case_mismatch",
                    });
                }
            }
            Action::StartDialogue { dialogue_path, .. } => {
                if !project_dir.join(dialogue_path).exists() {
                    errors.push(CrossFileError {
                        source_file: source.clone(),
                        message: format!(
                            "dialogue path {:?} not found on disk (paths are relative to the \
                             project folder, e.g. \"dialogues/npc_intro.dialogue.ron\")",
                            dialogue_path
                        ),
                        error_type: "missing_file",
                    });
                } else if let Some(problem) = path_case_mismatch(project_dir, dialogue_path) {
                    errors.push(CrossFileError {
                        source_file: source.clone(),
                        message: format!("dialogue path {:?} {}", dialogue_path, problem),
                        error_type: "path_case_mismatch",
                    });
                }
            }
            Action::ApplyModifier { modifier_key } | Action::RemoveModifier { modifier_key } => {
                if let Some(c) = stat_catalog {
                    if !c.modifiers.contains_key(modifier_key) {
                        errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!(
                                "modifier key {:?} not found in stats.ron",
                                modifier_key
                            ),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            Action::AddItem { item_key, .. }
            | Action::RemoveItem { item_key, .. }
            | Action::TransferItem { item_key, .. }
            | Action::BuyItem(item_key)
            | Action::UseItem(item_key) => {
                if let Some(c) = item_catalog {
                    match c.items.get(item_key) {
                        None => errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("item_key {:?} not found in items.ron", item_key),
                            error_type: "missing_reference",
                        }),
                        // UseItem on an item with no `use:` block can only ever fail (`item.use_failed`).
                        Some(def) if matches!(action, Action::UseItem(_)) && def.use_def.is_none() => {
                            errors.push(CrossFileError {
                                source_file: source.clone(),
                                message: format!(
                                    "UseItem({item_key:?}): the item has no `use:` block in items.ron, so using it always fails (`item.use_failed`)"
                                ),
                                error_type: "use_item_without_use_block",
                            });
                        }
                        Some(_) => {}
                    }
                }
            }
            Action::SellItem { item_key, count, all } | Action::DestroyItem { item_key, count, all } => {
                let verb = if matches!(action, Action::SellItem { .. }) { "SellItem" } else { "DestroyItem" };
                if let Some(c) = item_catalog {
                    if !c.items.contains_key(item_key) {
                        errors.push(CrossFileError {
                            source_file: source.clone(),
                            message: format!("item_key {:?} not found in items.ron", item_key),
                            error_type: "missing_reference",
                        });
                    }
                }
                if *count == 0 && !*all {
                    errors.push(CrossFileError {
                        source_file: source.clone(),
                        message: format!("{verb}({item_key:?}): `count: 0` without `all: true` does nothing and is always refused"),
                        error_type: "item_count_zero",
                    });
                }
            }
            Action::PlayAnimationOn { start_at_fraction: Some(fraction), .. } => {
                if !(0.0..=1.0).contains(fraction) {
                    errors.push(CrossFileError {
                        source_file: source.clone(),
                        message: format!(
                            "PlayAnimationOn: start_at_fraction {:?} is outside the valid \
                             [0.0, 1.0] range — it's a fraction of the clip's duration, not seconds",
                            fraction
                        ),
                        error_type: "animation_start_at_fraction_out_of_range",
                    });
                }
            }
            _ => {}
        }

        // `{new_id}` only resolves inside Action::Spawn's `id` field (action_executor.rs) --
        // anywhere else (a typo, or a misunderstanding of the token) it silently bakes a literal
        // "{new_id}" substring into a live runtime string instead of resolving, which then fails
        // to match whatever it was meant to reference.
        let misplaced_new_id = match action {
            Action::Spawn { .. } => false,
            other => format!("{:?}", other).contains("{new_id}"),
        };
        if misplaced_new_id {
            errors.push(CrossFileError {
                source_file: source.clone(),
                message: "{new_id} only resolves inside Action::Spawn's `id` field -- it will not \
                    be substituted here and will appear as a literal string at runtime"
                    .to_string(),
                error_type: "misplaced_new_id_token",
            });
        }
    }

    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            for entity in &scene.entities {
                if !catalog.prefabs.contains_key(&entity.prefab) {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "entity {:?}: prefab {:?} not found in prefabs.ron",
                            entity.id, entity.prefab
                        ),
                        error_type: "missing_reference",
                    });
                }
            }
        }
    }

    // A merchant's currency_stat/item_key are only ever read at the moment a player opens the
    // shop (Action::OpenShop) or attempts a purchase (Action::BuyItem) — a typo in either
    // otherwise only surfaces as a runtime no-op the first time someone actually tries to trade.
    // Catches it here instead, mirroring every other key-lookup check in this file.
    if let Some(catalog) = prefab_catalog {
        let mut prefab_keys: Vec<&String> = catalog.prefabs.keys().collect();
        prefab_keys.sort();
        for prefab_key in prefab_keys {
            let prefab = &catalog.prefabs[prefab_key];
            let Some(merchant) = &prefab.merchant else { continue };
            if let Some(stats) = stat_catalog {
                if !stats.stats.contains_key(&merchant.currency_stat) {
                    // currency_stat defaults to "gold" when omitted entirely -- if that's the
                    // value that's missing, the designer may not have authored it at all, so say
                    // so rather than implying they typed a bad stat key.
                    let default_note = if merchant.currency_stat == "gold" {
                        " (this is the schema default used when currency_stat is omitted -- \
                          either define a \"gold\" stat or set currency_stat explicitly)"
                    } else {
                        ""
                    };
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: merchant currency_stat {:?} not found in stats.ron{}",
                            prefab_key, merchant.currency_stat, default_note
                        ),
                        error_type: "missing_reference",
                    });
                }
            }
            if let Some(items) = item_catalog {
                for entry in &merchant.stock {
                    if !items.items.contains_key(&entry.item_key) {
                        errors.push(CrossFileError {
                            source_file: "prefabs/prefabs.ron".to_string(),
                            message: format!(
                                "prefab {:?}: merchant stock item_key {:?} not found in items.ron",
                                prefab_key, entry.item_key
                            ),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
        }
    }

    // A prefab's `inventory.initial_items[].item_key` is only read at spawn time -- a typo there
    // doesn't drop the item, it silently creates a stack with no catalog entry (the key misses the
    // lookup in `add_to_slots`, which falls back to `max_stack: 99` and the panel renders it at
    // icon_index 0 of the default sheet): a phantom, wrong-icon slot instead of a design-time
    // error. Same failure shape as the merchant stock check above.
    if let Some(catalog) = prefab_catalog {
        if let Some(items) = item_catalog {
            let mut prefab_keys: Vec<&String> = catalog.prefabs.keys().collect();
            prefab_keys.sort();
            for prefab_key in prefab_keys {
                let prefab = &catalog.prefabs[prefab_key];
                let Some(inventory) = &prefab.inventory else { continue };
                for entry in &inventory.initial_items {
                    if !items.items.contains_key(&entry.item_key) {
                        errors.push(CrossFileError {
                            source_file: "prefabs/prefabs.ron".to_string(),
                            message: format!(
                                "prefab {:?}: inventory initial_items item_key {:?} not found in \
                                 items.ron",
                                prefab_key, entry.item_key
                            ),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
        }
    }

    // A prefab's `interactable.requires_item` is only read at interact time -- a typo there fails
    // *closed*, not just cosmetically: the entity permanently emits `entity.interact_blocked:{id}`
    // for every player regardless of what they're carrying, since no item_key will ever match a
    // typo'd catalog reference. Same failure shape as the two item_key checks above, at higher
    // severity (an unopenable door vs. a wrong-icon slot).
    if let Some(catalog) = prefab_catalog {
        if let Some(items) = item_catalog {
            let mut prefab_keys: Vec<&String> = catalog.prefabs.keys().collect();
            prefab_keys.sort();
            for prefab_key in prefab_keys {
                let prefab = &catalog.prefabs[prefab_key];
                let Some(interactable) = &prefab.interactable else { continue };
                let Some(requires_item) = &interactable.requires_item else { continue };
                if !items.items.contains_key(requires_item) {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: interactable requires_item {:?} not found in items.ron",
                            prefab_key, requires_item
                        ),
                        error_type: "missing_reference",
                    });
                }
            }
        }
    }

    // `ItemDef.currency_stat`/`.icon_sheet` are both only read at the moment they'd actually
    // matter (looting the item; rendering its inventory slot) -- a typo in either doesn't stop
    // the item from being usable, it just silently loses the currency gain (currency_stat --
    // action_executor.rs does warn! at runtime, but only there, and only after the item is
    // already gone) or falls back to the panel's default icon sheet with no signal at all
    // (icon_sheet). Same failure shape as the merchant currency_stat check above, catching both
    // at design time instead.
    if let Some(items) = item_catalog {
        // items.ron's path is configurable via ProjectConfig.items_path (unlike stats.ron's
        // fixed convention path) -- pointing this diagnostic at a literal "items.ron" would
        // send the designer to a path that doesn't exist in every shipped project (they all
        // use "items/items.ron"). Fall back to the literal only in the unreachable case where
        // an item_catalog exists without items_path having been set.
        let items_source = project_config
            .and_then(|c| c.items_path.clone())
            .unwrap_or_else(|| "items.ron".to_string());
        let mut item_keys: Vec<&String> = items.items.keys().collect();
        item_keys.sort();
        for item_key in item_keys {
            let item = &items.items[item_key];
            if let Some(stats) = stat_catalog {
                if let Some(currency_stat) = &item.currency_stat {
                    if !stats.stats.contains_key(currency_stat) {
                        errors.push(CrossFileError {
                            source_file: items_source.clone(),
                            message: format!(
                                "item {:?}: currency_stat {:?} not found in stats.ron",
                                item_key, currency_stat
                            ),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            if let Some(assets) = asset_catalog {
                if let Some(icon_sheet) = &item.icon_sheet {
                    if !assets.textures.contains_key(icon_sheet) {
                        let assets_convention_name = project_config
                            .and_then(|c| c.asset_catalog.as_deref())
                            .unwrap_or("assets.ron");
                        errors.push(CrossFileError {
                            source_file: items_source.clone(),
                            message: format!(
                                "item {:?}: icon_sheet {:?} not found in {}'s textures",
                                item_key, icon_sheet, assets_convention_name
                            ),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
        }
    }

    // The open seats of a scene (`seats:`, `planning/features/done/player_seat_s1b1c.md`) are resolved once at scene load by core's pure `check_open_seats`;
    // a broken entry is dropped with a runtime warning, and a typo'd or missing entry would otherwise only surface as a silent no-op when a player presses
    // the join key. `validate` asks the SAME function (the runtime and the CLI cannot drift) and words each problem as an error. The spawn point check is
    // reported only for entries that are otherwise fine: demanding one for an entry that can never be joined would be a false positive. A seat listed twice
    // or held by a placed player is `duplicate_seat` (in `seat_errors`). `SeatRef` cannot name a seat beyond p4, so there is no "beyond the cap" case.
    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            let label = scene_label(scene, scene_path);
            let placed: Vec<u32> = scene_players(scene, catalog).iter().map(|p| p.slot).collect();
            let (_, problems) = check_open_seats(scene, &placed, catalog, asset_catalog);
            for (index, problem) in problems {
                let open = &scene.open_seats()[index];
                let seat = seat_text(open.seat.index());
                let prefab_key = &open.prefab;
                let (error_type, message) = match problem {
                    OpenSeatProblem::DuplicateEntry | OpenSeatProblem::HeldByPlacedPlayer => continue,
                    OpenSeatProblem::PrefabMissing => (
                        "missing_reference",
                        format!("scene {label:?}: open seat {seat} names prefab {prefab_key:?}, which is not in the prefab catalog, so nobody can join there. Fix the prefab name in seats:"),
                    ),
                    OpenSeatProblem::NotPlayer => (
                        "open_seat_prefab_not_player",
                        format!("scene {label:?}: open seat {seat} names prefab {prefab_key:?}, which has no `tags: [\"player\"]`, so a hot join there is refused. Point seats: at a player prefab"),
                    ),
                    OpenSeatProblem::Flycam => (
                        "open_seat_prefab_not_player",
                        format!("scene {label:?}: open seat {seat} names prefab {prefab_key:?}, which is tagged both player and flycam (it spawns as a flycam, not a player), so a hot join there is refused. Use a plain player prefab for seat {seat}"),
                    ),
                    OpenSeatProblem::Primitive => (
                        "open_seat_prefab_not_player",
                        format!("scene {label:?}: open seat {seat} names prefab {prefab_key:?}, which is primitive-shaped (kind: Primitive); a hot join supports GLB (Actor-kind) players only. Use a GLB player prefab for seat {seat}"),
                    ),
                    OpenSeatProblem::ModelMissing => {
                        let model = catalog.prefabs.get(prefab_key).map(|p| p.model.as_str()).unwrap_or("");
                        (
                            "missing_reference",
                            format!("scene {label:?}: open seat {seat} names prefab {prefab_key:?} whose model {model:?} is not in the asset catalog, so nobody can join there. Fix the model key of the prefab"),
                        )
                    }
                    OpenSeatProblem::SpawnPointMissing => {
                        let spawn_point = open.spawn_point_name();
                        (
                            "open_seat_spawn_point_missing",
                            format!("scene {label:?}: open seat {seat} appears at spawn point {spawn_point:?}, which this scene's spawn_points does not define, so the joiner would appear next to player 1. Add the spawn point, or name another one with spawn_point:"),
                        )
                    }
                };
                errors.push(CrossFileError { source_file: scene_path.clone(), message, error_type });
            }
        }
    }

    // The scene's `screen_layout:` (S1b-2): the co-op camera layout moved from the first player's
    // prefab to the scene. Three checks that need the scene alone plus the player count:
    //  * `missing_screen_layout`: 2 or more players and no layout. The runtime falls back to ONE
    //    camera on the first player with a warning; that is never what a co-op scene wants, and
    //    `screen_layout: Single` is the deliberate form. A flycam scene is exempt (spectator mode
    //    suppresses every player camera), and open seats (`seats:`) do not count as players.
    //  * `open_seat_needs_grid`: a hot join only ever happens on a `Split(orientation:
    //    Grid)` scene (`join_check` keys on `ActiveSplitSlotCount`), so entries on any other
    //    layout can never be used.
    //  * `grid_with_dynamic`: dynamic split is always 2-way; with `Grid` the runtime ignores the
    //    grid and warns.
    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            let (players, has_flycam) = scene_player_count(scene, catalog);
            if players >= 2 && !has_flycam && scene.screen_layout.is_none() {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "scene {:?} has {} players but no screen_layout; write screen_layout: \
                         Split(orientation: Vertical) (one viewport each), Shared(zoom_margin: \
                         6.0) (one shared camera) or Single (one camera on purpose)",
                        scene.name, players
                    ),
                    error_type: "missing_screen_layout",
                });
            }
        }
    }
    for (scene_path, scene) in scenes {
        let open_seats_text = open_seats_text(scene);
        let has_join_entry = !scene.open_seats().is_empty();
        let label = scene_label(scene, scene_path);
        let is_grid = matches!(
            &scene.screen_layout,
            Some(ScreenLayoutDef::Split { orientation: SplitOrientation::Grid, .. })
        );
        if has_join_entry && !is_grid {
            errors.push(CrossFileError {
                source_file: scene_path.clone(),
                message: format!(
                    "scene {label:?}: {open_seats_text} can never be joined: a hot join needs screen_layout: Split(orientation: Grid) and this scene has none. Add the Grid layout, or remove the seats: entries"
                ),
                error_type: "open_seat_needs_grid",
            });
        } else if has_join_entry && is_grid {
            // Grid layout, but the runtime resets the split resources below 2 placed players and a flycam suppresses every player camera, so
            // `ActiveSplitSlotCount` is never set and `join_check` refuses every join. Needs the prefab catalog to count placed players.
            if let Some(catalog) = prefab_catalog {
                let (players, has_flycam) = scene_player_count(scene, catalog);
                if players < 2 || has_flycam {
                    let (why, fix) = if has_flycam {
                        ("this scene has a flycam entity, and a hot join needs player cameras".to_string(), "Remove the flycam, or remove the seats: entries")
                    } else {
                        (
                            format!("a hot join needs screen_layout: Split(orientation: Grid) and at least 2 players placed in entities: (this scene places {players})"),
                            "Place a second player, or remove the seats: entries",
                        )
                    };
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!("scene {label:?}: {open_seats_text} can never be joined: {why}. {fix}"),
                        error_type: "open_seat_unjoinable",
                    });
                }
            }
        }
        if let Some(ScreenLayoutDef::Split { orientation: SplitOrientation::Grid, dynamic: Some(_), .. }) =
            &scene.screen_layout
        {
            errors.push(CrossFileError {
                source_file: scene_path.clone(),
                message: "screen_layout: Split(orientation: Grid, dynamic: ..) -- dynamic split is \
                          always a 2-way merge/split, so the runtime ignores the grid; remove \
                          `dynamic` for a static Grid, or use orientation: Vertical/Horizontal"
                    .to_string(),
                error_type: "grid_with_dynamic",
            });
        }
    }

    // A dialogue node `id` must be unique within its own file (the schema doc says so, but
    // nothing enforced it) -- `capabilities/dialogue.rs`'s `nodes.iter().position(...)` matches
    // only the FIRST node with a given id, so a duplicate makes the second one permanently
    // unreachable by any `jump_to` targeting it, with zero diagnostic anywhere. A `jump_to` that
    // names no node at all (and isn't the reserved `"__end__"`) is the milder sibling: the
    // runtime only `warn!`s and closes the dialogue panel mid-conversation, a visible and
    // confusing break with no design-time counterpart until now.
    for (dialogue_path, dialogue) in dialogues {
        let mut seen_ids: HashSet<&str> = HashSet::new();
        for node in &dialogue.nodes {
            if !seen_ids.insert(node.id.as_str()) {
                errors.push(CrossFileError {
                    source_file: dialogue_path.clone(),
                    message: format!(
                        "duplicate DialogueNode id {:?} — jump_to can only ever reach the FIRST \
                         node with this id; every later one is permanently unreachable",
                        node.id
                    ),
                    error_type: "duplicate_node_id",
                });
            }
        }
        let node_ids: HashSet<&str> = dialogue.nodes.iter().map(|n| n.id.as_str()).collect();
        for node in &dialogue.nodes {
            for (i, choice) in node.choices.iter().enumerate() {
                if let Some(jump_to) = &choice.jump_to {
                    if jump_to != "__end__" && !node_ids.contains(jump_to.as_str()) {
                        errors.push(CrossFileError {
                            source_file: dialogue_path.clone(),
                            message: format!(
                                "DialogueNode {:?} choice[{}]: jump_to {:?} names no node in \
                                 this dialogue (and isn't \"__end__\") — the conversation will \
                                 silently close when this choice is picked",
                                node.id, i, jump_to
                            ),
                            error_type: "missing_reference",
                        });
                    }
                }
                if let Some(DialogueCondition::StatAtLeast { stat_key, .. }) = &choice.condition {
                    if let Some(stats) = stat_catalog {
                        if !stats.stats.contains_key(stat_key) {
                            errors.push(CrossFileError {
                                source_file: dialogue_path.clone(),
                                message: format!(
                                    "DialogueNode {:?} choice[{}]: condition StatAtLeast \
                                     stat_key {:?} not found in stats.ron — this choice will \
                                     always be hidden",
                                    node.id, i, stat_key
                                ),
                                error_type: "missing_reference",
                            });
                        }
                    }
                }
            }
        }
    }

    // `ProjectConfig::validate()` covers schema_version and max_frame_delta_secs -- previously
    // runtime-only (project_loader.rs logs it via a bare `error!` at scene-load time), never
    // surfaced by this command. Wiring it here costs nothing further parse-side, same rationale
    // as the four-catalog loop above.
    if let Some(config) = project_config {
        if let Err(message) = config.validate() {
            errors.push(CrossFileError {
                source_file: find_project_ron(project_dir).unwrap_or_default(),
                message,
                error_type: "invalid_project_config",
            });
        }
    }

    // The project's own boot scene -- the highest-consequence scene path of all, since a typo
    // here means the project never gets past a blank/loading screen. Same on-disk-existence
    // check as the LoadScene/LoadSceneOverlay/PreloadScene/ToggleOverlay action arm above,
    // mirroring how the runtime resolves it (project_loader.rs's resolve_project_path).
    if let Some(config) = project_config {
        if !project_dir.join(&config.initial_scene).exists() {
            errors.push(CrossFileError {
                source_file: find_project_ron(project_dir).unwrap_or_default(),
                message: format!(
                    "initial_scene {:?} not found on disk (paths are relative to the project \
                     folder, e.g. \"scenes/main.scene.ron\")",
                    config.initial_scene
                ),
                error_type: "missing_file",
            });
        } else if let Some(problem) = path_case_mismatch(project_dir, &config.initial_scene) {
            errors.push(CrossFileError {
                source_file: find_project_ron(project_dir).unwrap_or_default(),
                message: format!("initial_scene {:?} {}", config.initial_scene, problem),
                error_type: "path_case_mismatch",
            });
        }
    }

    // `global_unclaimed_gamepad_bindings`/`scene_unclaimed_gamepad_bindings` (gamepad_hot_join.md)
    // button names are only checked at runtime (a `warn!` in
    // project_loader.rs/scene_loader.rs) — same design-time gap the open-seat checks above close
    // for its own field. Catch it here too, so a typo'd button name surfaces at validate time
    // instead of only as a silent no-op the first time someone presses it.
    if let Some(config) = project_config {
        for (field, keys) in [
            ("global_unclaimed_gamepad_bindings", config.global_unclaimed_gamepad_bindings.keys().collect::<Vec<_>>()),
            ("global_claimed_gamepad_bindings", config.global_claimed_gamepad_bindings.keys().collect::<Vec<_>>()),
        ] {
            for button_name in keys {
                if InputMap::parse_gamepad_button(button_name).is_none() {
                    errors.push(CrossFileError {
                        source_file: find_project_ron(project_dir).unwrap_or_default(),
                        message: format!(
                            "{field}: unrecognised button name {:?} — binding will have no effect",
                            button_name
                        ),
                        error_type: "invalid_binding",
                    });
                }
            }
        }
    }
    for (scene_path, scene) in scenes {
        for button_name in scene.scene_unclaimed_gamepad_bindings.keys() {
            if InputMap::parse_gamepad_button(button_name).is_none() {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "scene_unclaimed_gamepad_bindings: unrecognised button name {:?} — binding will have no effect",
                        button_name
                    ),
                    error_type: "invalid_binding",
                });
            }
        }
    }

    // A primitive-shaped (`kind: Primitive`) player prefab combined with `scene.terrain:
    // Some(...)` isn't supported yet — v3 of `player_model_source_unification.md`. Mirrors the
    // scene-load-time `warn!` in `scene_loader.rs`; this is the design-time counterpart so a
    // scene author sees it before ever running the project.
    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            if scene.terrain.is_none() { continue; }
            for entity in &scene.entities {
                let Some(prefab) = catalog.prefabs.get(&entity.prefab) else { continue };
                if prefab.kind == PrefabKind::Primitive
                    && prefab.is_player()
                {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "entity {:?}: primitive-shaped player prefab {:?} combined with \
                             scene.terrain — primitive players aren't supported on terrain-\
                             deferred spawn yet (v3 of player_model_source_unification.md); use a \
                             GLB (Actor-kind) player prefab for terrain scenes, or remove terrain \
                             from this scene",
                            entity.id, entity.prefab
                        ),
                        error_type: "unsupported_primitive_player_on_terrain",
                    });
                }
            }
        }
    }

    // A scene authoring 2+ `tags: ["flycam"]` entities silently keeps only the last one in
    // `entities:` order at runtime (`scene_loader.rs`) — this is the design-time counterpart so a
    // scene author sees it before ever running the project. See
    // `planning/features/flycam_scene_conflicts.md`.
    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            let mut flycam_ids: Vec<&str> = Vec::new();
            for entity in &scene.entities {
                let Some(prefab) = catalog.prefabs.get(&entity.prefab) else { continue };
                if prefab.is_flycam() {
                    flycam_ids.push(&entity.id);
                }
            }
            if flycam_ids.len() > 1 {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "scene has {} `tags: [\"flycam\"]` entities ({}) — only the last one in \
                         `entities:` order is used at runtime, the rest are silently discarded. \
                         Remove all but one flycam-tagged entity from this scene.",
                        flycam_ids.len(),
                        flycam_ids.join(", ")
                    ),
                    error_type: "duplicate_flycam_entity",
                });
            }
        }
    }

    // A `tags: ["flycam"]` prefab's `model`/`shape`/`primitive`/`children` are silently discarded
    // at scene load (`scene_loader.rs`'s `is_flycam` branch `continue`s before any of them are
    // ever consulted), and a prefab tagged both `"player"` and `"flycam"` never spawns its player
    // components at all — this is the design-time counterpart to both scene-load `warn!`s.
    // Prefab-catalog-scoped (not per-scene, unlike `duplicate_flycam_entity` above): the condition
    // is entirely prefab-local, so one bad prefab would otherwise report once per scene that
    // instantiates it. Both scoped to scene-`entities:`-placed flycams specifically — a flycam
    // prefab dynamically `Action::Spawn`ed at runtime doesn't go through this branch and isn't
    // covered (logged in `planning/claude_suggestions.md`).
    // See `planning/features/flycam_model_never_renders_warning.md`.
    if let Some(catalog) = prefab_catalog {
        let mut prefab_keys: Vec<&String> = catalog.prefabs.keys().collect();
        prefab_keys.sort();
        for prefab_key in prefab_keys {
            let prefab = &catalog.prefabs[prefab_key];
            if !prefab.is_flycam() {
                continue;
            }
            if prefab.is_player() {
                errors.push(CrossFileError {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "prefab '{}' has both \"player\" and \"flycam\" tags — the flycam tag \
                         makes it spawn as a camera-only entity and its player components never \
                         spawn at all. Use camera_mode: Flycam(...) on a \"player\"-only prefab \
                         instead if you want a flying player character, or remove the \"player\" \
                         tag if you wanted a plain camera-only flycam.",
                        prefab_key
                    ),
                    error_type: "flycam_player_tag_conflict",
                });
                continue;
            }
            let ignored_fields = prefab.flycam_ignored_fields();
            if !ignored_fields.is_empty() {
                let remedy = PrefabDef::flycam_ignored_fields_remedy(&ignored_fields);
                errors.push(CrossFileError {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "flycam prefab '{}' sets {} — a flycam is camera-only and never renders \
                         a body, so that body will never appear. To silence this, {}. To give a \
                         flying camera a visible body, use camera_mode: Flycam(...) on a \
                         \"player\" prefab instead, or spawn the body as a separate non-flycam \
                         entity at the same position.",
                        prefab_key, ignored_fields.join(", "), remedy
                    ),
                    error_type: "flycam_model_never_renders",
                });
            }
        }
    }

    for (scene_path, scene) in scenes {
        // `GameSceneV2::validate()` was test-only before (CI's assets_schema_version_regression);
        // wired in here so designers see empty/duplicate entity, world_label and UI ids (UI ids
        // are checked across nested `Group`s) and a wrong schema_version at design time. It is
        // fail-fast: one error per scene, with the offending UI node named by path.
        if let Err(e) = scene.validate() {
            errors.push(CrossFileError {
                source_file: scene_path.clone(),
                message: e,
                error_type: "invalid_scene",
            });
        }
        // `Group` layout mistakes that are definitely wrong (invalid values, content past the
        // depth cap that never spawns). The softer "this setting does nothing" findings are
        // `--strict` warnings in `strict_checks`.
        for d in ui_layout_diagnostics(scene) {
            if d.severity == UiDiagnosticSeverity::Error {
                errors.push(CrossFileError { source_file: scene_path.clone(), message: d.message, error_type: d.kind });
            }
        }
        // Scene-wide (not per-bar) so a slot key shared across two different `ActionBar`s is
        // also caught here, not just within one bar's own slots — per-player action bars
        // (`seat`, see `planning/features/per_player_split_screen_targeting.md` Phase 2)
        // are the first feature to author 2+ `ActionBar`s in one scene, and a cross-bar collision
        // is worse than "the wrong slot fires": `CooldownMap`/`PendingIntentActions`/
        // `HandledIntentSlots` are keyed by the literal slot_key string alone, scene-wide, so a
        // a `state_machine.ron` rule handling one bar's intent on a colliding key silently
        // suppresses the other bar's pending slot too.
        // `_` lets the compiler infer bevy's `KeyCode` from `InputMap::parse_key`'s return
        // type without this file needing its own `use`/import to name it (this crate already
        // links bevy transitively via ironhold_core — this only avoids one import line).
        //
        // Keyed by positional ui-node index, not `bar.id` — `id` is documented "Unique
        // identifier" but nothing actually enforces that, and comparing by `id` would
        // misclassify (or silently miss) a real cross-bar collision if two bars happened to
        // share an id (system-architect finding, per_player_split_screen_targeting.md Phase 2).
        let mut seen: std::collections::HashMap<_, (usize, &str, &str)> = std::collections::HashMap::new();
        for (node_index, node) in walk_ui_nodes(&scene.ui).enumerate() {
            let ironhold_core::schema::scene_v2::UiNodeDef::ActionBar(bar) = node else { continue };
            for slot in &bar.slots {
                match ironhold_core::schema::player::InputMap::parse_key(&slot.key) {
                    None => errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "ActionBar {:?}: slot {:?} has an unrecognised key {:?} — it will never fire from the keyboard (clicking the slot still works)",
                            bar.id, slot.key, slot.key
                        ),
                        error_type: "invalid_key",
                    }),
                    Some(kc) => {
                        let prev = first_seen(&mut seen, kc, (node_index, &bar.id, &slot.key));
                        if let Some((prev_node_index, prev_bar, prev_key)) = prev {
                            if prev_node_index == node_index {
                                errors.push(CrossFileError {
                                    source_file: scene_path.clone(),
                                    message: format!(
                                        "ActionBar {:?}: slots {:?} and {:?} both resolve to {:?} — they share one cooldown and one set of event names (first-listed: {:?}); give each a unique key",
                                        bar.id, prev_key, slot.key, kc, prev_key
                                    ),
                                    error_type: "duplicate_key",
                                });
                            } else {
                                errors.push(CrossFileError {
                                    source_file: scene_path.clone(),
                                    message: format!(
                                        "ActionBar {:?} slot {:?} and ActionBar {:?} slot {:?} both resolve to {:?} — \
                                         the intent/cooldown pipeline is keyed by slot_key alone, scene-wide, so a \
                                         state_machine.ron rule handling one bar's intent on this key will also silently \
                                         suppress the other bar's pending slot",
                                        prev_bar, prev_key, bar.id, slot.key, kc
                                    ),
                                    error_type: "cross_bar_duplicate_key",
                                });
                            }
                        }
                    }
                }
            }
        }

        // `Label`/`Button.font_size <= 0.0` — Bevy's text pipeline doesn't panic on this (guarded
        // before cosmic-text's own `assert_ne!(font_size, 0.0)`), it just silently renders
        // nothing, and the one `warn!` it does log fires via `once!` — a per-process flag, so
        // only the very first offending entity in the whole session is ever reported; a second
        // mis-authored label anywhere, or the same one on a scene reload, produces no diagnostic
        // at all. That "looks fine but is subtly wrong" failure mode is exactly what this CLI
        // check exists to catch at design time instead.
        for node in walk_ui_nodes(&scene.ui) {
            let (kind, id, font_size) = match node {
                ironhold_core::schema::scene_v2::UiNodeDef::Label(l) => ("Label", &l.id, l.font_size),
                ironhold_core::schema::scene_v2::UiNodeDef::Button(b) => ("Button", &b.id, b.font_size),
                _ => continue,
            };
            if font_size <= 0.0 {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "{kind} {id:?}: font_size {font_size} must be > 0.0 — the text will silently \
                         render nothing (Bevy only warns once, ever, for the whole process)"
                    ),
                    error_type: "invalid_font_size",
                });
            }
        }

        // `icon_sheet`/`icon` fields on the panel/bar UI nodes are `AssetCatalog.textures` keys
        // resolved at scene-load time (`scene_loader.rs`) -- a miss silently skips loading that
        // atlas (InventoryPanel/ContainerPanel) or leaves a slot's icon unresolved (ActionBar),
        // with no runtime `warn!` anywhere. `Option<String>` fields are only checked when actually
        // set — omitting them is a normal, working authoring choice (e.g. an ActionBar whose every
        // slot sets its own `icon` override, or a panel not showing icons at all).
        for node in walk_ui_nodes(&scene.ui) {
            match node {
                // `icon_on`/`icon_off` are required (non-`Option`) `String` fields resolved via
                // `asset_catalog.textures.get(...).unwrap_or_default()` with zero runtime warning
                // (`scene_loader.rs`) -- every `IconButton` in every scene authors both, so this
                // is the family's highest-density surface, not an edge case (debug-detective
                // finding).
                UiNodeDef::IconButton(btn) => {
                    check_texture_key(
                        asset_catalog, scene_path,
                        &format!("IconButton {:?}: icon_on", btn.id),
                        &btn.icon_on, &mut errors,
                    );
                    check_texture_key(
                        asset_catalog, scene_path,
                        &format!("IconButton {:?}: icon_off", btn.id),
                        &btn.icon_off, &mut errors,
                    );
                }
                UiNodeDef::InventoryPanel(panel) => {
                    if let Some(icon_sheet) = &panel.icon_sheet {
                        check_texture_key(
                            asset_catalog, scene_path,
                            &format!("InventoryPanel {:?}: icon_sheet", panel.id),
                            icon_sheet, &mut errors,
                        );
                    }
                }
                UiNodeDef::ContainerPanel(panel) => {
                    if let Some(icon_sheet) = &panel.icon_sheet {
                        check_texture_key(
                            asset_catalog, scene_path,
                            &format!("ContainerPanel {:?}: icon_sheet", panel.id),
                            icon_sheet, &mut errors,
                        );
                    }
                }
                UiNodeDef::ActionBar(bar) => {
                    // `scene_loader.rs`'s own slot-sheet resolution does
                    // `bar.icon_sheet.as_deref().filter(|s| !s.is_empty())` -- `Some("")` is
                    // treated identically to `None` (no default sheet for this bar), the same
                    // sentinel `ActionSlotDef.icon`'s own empty-string guard below already
                    // respects. Missing this on `bar.icon_sheet` too would hard-error a working,
                    // documented authoring form (debug-detective finding).
                    if let Some(icon_sheet) = bar.icon_sheet.as_deref().filter(|s| !s.is_empty()) {
                        check_texture_key(
                            asset_catalog, scene_path,
                            &format!("ActionBar {:?}: icon_sheet", bar.id),
                            icon_sheet, &mut errors,
                        );
                    }
                    for (i, slot) in bar.slots.iter().enumerate() {
                        if !slot.icon.is_empty() {
                            check_texture_key(
                                asset_catalog, scene_path,
                                &format!("ActionBar {:?} slot[{i}]: icon", bar.id),
                                &slot.icon, &mut errors,
                            );
                        }
                    }
                }
                _ => {}
            }
        }

        // `target_indicator.texture` is an `AssetCatalog.decals` key (NOT `.textures` -- despite
        // the field name, it's a ground-ring decal like `Action::ProjectDecal`), resolved at scene
        // load (`scene_loader.rs`'s `target_indicator` setup). A miss already `warn!`s at runtime
        // ("unknown decal key ... indicator disabled for this scene") but had no design-time
        // counterpart until now.
        if let Some(indicator) = &scene.target_indicator {
            if let Some(c) = asset_catalog {
                if !c.decals.contains_key(&indicator.texture) {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "target_indicator: texture {:?} not found in assets.ron's decals",
                            indicator.texture
                        ),
                        error_type: "missing_reference",
                    });
                }
            }
        }

        // `mouse_button` on a slot (`"Left"`/`"Right"`/`"Middle"`): an unrecognised name never fires, and two
        // slots of one player on the same button would both fire on a single click. Keyed by the owning
        // player like the gamepad pass below (the mouse is one shared device, but each bar's slots belong to
        // their own seat, and the same button on two different players' bars is the one-mouse
        // split-screen limitation, not something this check can resolve).
        let mut seen_mouse: std::collections::HashMap<(u32, String), (&str, &str)> = std::collections::HashMap::new();
        for node in walk_ui_nodes(&scene.ui) {
            let ironhold_core::schema::scene_v2::UiNodeDef::ActionBar(bar) = node else { continue };
            let owner_player = bar_slot(bar.seat);
            for slot in &bar.slots {
                let Some(mb) = &slot.mouse_button else { continue };
                if ironhold_core::schema::player::InputMap::parse_mouse_button(mb).is_none() {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "ActionBar {:?}: slot {:?} has an unrecognised mouse_button {:?} (expected \"Left\", \"Right\" or \"Middle\") \
                             — it will never fire from the mouse",
                            bar.id, slot.key, mb
                        ),
                        error_type: "invalid_mouse_button",
                    });
                    continue;
                }
                if let Some((prev_bar, prev_key)) = first_seen(&mut seen_mouse, (owner_player, mb.clone()), (&bar.id, &slot.key)) {
                    errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "Seat {} has 2+ ActionBar slots on mouse button {:?}: ActionBar {:?} slot {:?} and ActionBar {:?} \
                             slot {:?} -- one click would fire both",
                            seat_text(owner_player), mb, prev_bar, prev_key, bar.id, slot.key
                        ),
                        error_type: "duplicate_mouse_button",
                    });
                }
            }
        }

        // Same-player gamepad-slot collision — a different failure mode than the keyboard check
        // above, so a separate pass: the intent/cooldown pipeline is never keyed by `gamepad_key`,
        // so there's no cross-bar pipeline entanglement risk here. The risk is a same-player
        // double-fire (one physical button press activating 2 slots for the same player). Keyed
        // by `(seat index, GamepadButton)` (no `seat:` counts as p1) — matching the runtime's
        // `owns_slot`/`warn_missing_player_stat_templates` "no seat and p1 both mean the primary
        // player" normalization — so two *different* players' bars sharing a button name (each has
        // their own physical pad) is correctly not flagged. See
        // `planning/features/gamepad_action_bar_slots.md`.
        let mut seen_gamepad: std::collections::HashMap<(u32, _), (&str, &str)> = std::collections::HashMap::new();
        for node in walk_ui_nodes(&scene.ui) {
            let ironhold_core::schema::scene_v2::UiNodeDef::ActionBar(bar) = node else { continue };
            let owner_player = bar_slot(bar.seat);
            for slot in &bar.slots {
                let Some(gk) = &slot.gamepad_key else { continue };
                match ironhold_core::schema::player::InputMap::parse_gamepad_button(gk) {
                    None => errors.push(CrossFileError {
                        source_file: scene_path.clone(),
                        message: format!(
                            "ActionBar {:?}: slot {:?} has an unrecognised gamepad_key {:?} — it will never fire from gamepad",
                            bar.id, slot.key, gk
                        ),
                        error_type: "invalid_gamepad_key",
                    }),
                    Some(btn) => {
                        let prev = first_seen(&mut seen_gamepad, (owner_player, btn), (&bar.id, &slot.key));
                        if let Some((prev_bar, prev_key)) = prev {
                            errors.push(CrossFileError {
                                source_file: scene_path.clone(),
                                message: format!(
                                    "Seat {} has 2+ ActionBar slots bound to gamepad button {:?}: ActionBar {:?} \
                                     slot {:?} and ActionBar {:?} slot {:?} — one press of this button would \
                                     activate both slots for this player",
                                    seat_text(owner_player), btn, prev_bar, prev_key, bar.id, slot.key
                                ),
                                error_type: "same_player_gamepad_duplicate_key",
                            });
                        }
                    }
                }
            }
        }
    }

    // Per-player action-bar cost slots whose stat isn't declared on the owning player's own
    // `stat_templates` — the player clearly opted into a per-player pool (declares
    // `stat_templates` at all), so a slot costing an undeclared key would silently fall back to
    // the shared global `LoadedStats` pool for just that one stat. Deliberately does not error
    // when the owning player declares no `stat_templates` at all — that's the ordinary, unchanged
    // shared-pool fallback. A bar with no `seat:` counts as p1 (not an early-continue on `None`) — mirrors
    // `owns_slot`'s runtime "no seat and p1 both mean the primary player" resolution, so a default
    // (seat omitted) bar gets the same coverage as an explicit `seat: "p1"` one
    // (debug-detective finding). See `planning/features/per_player_stat_pools.md`.
    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            for node in walk_ui_nodes(&scene.ui) {
                let ironhold_core::schema::scene_v2::UiNodeDef::ActionBar(bar) = node else { continue };
                let owner_player = bar_slot(bar.seat);
                let player_prefab = scene_prefab_for_slot(scene, catalog, owner_player);
                let Some(prefab) = player_prefab else { continue };
                if prefab.stat_templates.is_empty() { continue; }
                for slot in &bar.slots {
                    let Some(cost) = &slot.cost else { continue };
                    if !prefab.stat_templates.iter().any(|t| t.key == cost.stat) {
                        errors.push(CrossFileError {
                            source_file: scene_path.clone(),
                            message: format!(
                                "ActionBar {:?} slot {:?} costs stat {:?}, but seat {}'s \
                                 prefab declares stat_templates without that key — this slot's \
                                 cost will silently fall back to the shared global LoadedStats \
                                 pool instead of this player's own pool",
                                bar.id, slot.key, cost.stat, seat_text(owner_player)
                            ),
                            error_type: "missing_player_stat_template",
                        });
                    }
                }
            }
        }
    }

    // `components.target_range` is a distance: a player prefab with a non-finite or non-positive one never finds a target. (The prefab loader warns too.)
    if let Some(catalog) = prefab_catalog {
        let mut keys: Vec<&String> = catalog.prefabs.keys().collect();
        keys.sort();
        for key in keys {
            let def = &catalog.prefabs[key];
            if def.is_player() && !(def.components.target_range.is_finite() && def.components.target_range > 0.0) {
                errors.push(CrossFileError {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!("prefab {key:?}: components.target_range {} must be a number above 0 -- otherwise target_next never finds a target", def.components.target_range),
                    error_type: "invalid_target_range",
                });
            }
        }
    }

    // `aim_target` numbers: `radius_deg` is an angle from the view axis and must be inside (0, 90) or the
    // catch-circle maths (tan) breaks and nothing is ever targeted; `range` must be positive.
    if let Some(catalog) = prefab_catalog {
        for (key, def) in &catalog.prefabs {
            let Some(CameraModeDef::FirstPerson(fp)) = &def.components.camera_mode else { continue };
            let Some(aim) = &fp.aim_target else { continue };
            if !(aim.radius_deg.is_finite() && aim.radius_deg > 0.0 && aim.radius_deg < 90.0) {
                errors.push(CrossFileError {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "prefab {key:?}: aim_target.radius_deg {} must be greater than 0 and less than 90 degrees -- \
                         otherwise the crosshair never targets anything",
                        aim.radius_deg
                    ),
                    error_type: "invalid_aim_target",
                });
            }
            if !(aim.range.is_finite() && aim.range > 0.0) {
                errors.push(CrossFileError {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!("prefab {key:?}: aim_target.range {} must be greater than 0 metres", aim.range),
                    error_type: "invalid_aim_target",
                });
            }
        }
    }

    // A scene's `lighting:` block holds unclamped RON numbers. A non-finite ambient value poisons the whole scene's
    // lighting and a negative one darkens it; a shadow-map size that is not a power of two within the 4096 cap exhausts
    // GPU memory or fails texture creation, and a cascade count / distance / overlap outside Bevy's asserts (`num_cascades` 0,
    // `shadow_distance` <= 0.1, `cascade_overlap` outside [0, 1)) panics the app. The scene loader warns and falls back to
    // the default for the same cases
    // (`SceneLightingV2::problems`), so this is the design-time signal for what would otherwise only be a log line.
    for (scene_path, scene) in scenes {
        let Some(lighting) = &scene.lighting else { continue };
        for message in lighting.problems() {
            errors.push(CrossFileError {
                source_file: scene_path.clone(),
                message,
                error_type: "invalid_lighting",
            });
        }
    }

    // Seat input key fields: an unrecognised key name is silently ignored at runtime (`InputMap::key` returns `None`, same as unbound), so a typo like
    // `"KeyWW"` or a Windows-only spelling never fires and never says why. One entry of `seat_inputs` is wrong by itself, no scene needed.
    if let Some(config) = project_config {
        let project_file = project_file_name(project_dir);
        for entry in &config.seat_inputs {
            let inputs = InputMap::resolve(Some(entry), ControlScheme::ThirdPerson, entry.seat.index());
            for message in input_map_unknown_key_problems(&inputs, &format!("seat_inputs: seat {}", seat_text(entry.seat.index()))) {
                errors.push(CrossFileError { source_file: project_file.clone(), message, error_type: "invalid_key" });
            }
        }
    }

    if let Some(catalog) = prefab_catalog {
        // Sorted, not the HashMap's arbitrary iteration order -- so error output (and any
        // snapshot/regression test asserting on it) is stable across runs instead of depending on
        // hash-seed-driven ordering.
        let mut prefab_keys: Vec<&String> = catalog.prefabs.keys().collect();
        prefab_keys.sort();
        for key in prefab_keys {
            let def = &catalog.prefabs[key];
            if let Some(behavior_path) = &def.behavior {
                if !project_dir.join(behavior_path).exists() {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: behavior {:?} not found on disk",
                            key, behavior_path
                        ),
                        error_type: "missing_file",
                    });
                } else if let Some(problem) = path_case_mismatch(project_dir, behavior_path) {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!("prefab {:?}: behavior {:?} {}", key, behavior_path, problem),
                        error_type: "path_case_mismatch",
                    });
                }
            }

            if let Some(dialogue_path) = &def.dialogue {
                if !project_dir.join(dialogue_path).exists() {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: dialogue {:?} not found on disk",
                            key, dialogue_path
                        ),
                        error_type: "missing_file",
                    });
                } else if let Some(problem) = path_case_mismatch(project_dir, dialogue_path) {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!("prefab {:?}: dialogue {:?} {}", key, dialogue_path, problem),
                        error_type: "path_case_mismatch",
                    });
                }
            }

            // Resolved the same way as `behavior`/`dialogue` just above (project-relative, not
            // assets-root-relative -- `entity_spawner.rs`'s `resolve_project_path`), and a 404 here
            // is worse than either: the entity is spawned `Visibility::Hidden` pending the policy
            // load (`entity_spawner.rs:186`) and never becomes visible again once that load fails.
            if let Some(policy_path) = &def.animation_policy {
                if !project_dir.join(policy_path).exists() {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: animation_policy {:?} not found on disk",
                            key, policy_path
                        ),
                        error_type: "missing_file",
                    });
                } else if let Some(problem) = path_case_mismatch(project_dir, policy_path) {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: animation_policy {:?} {}", key, policy_path, problem
                        ),
                        error_type: "path_case_mismatch",
                    });
                }
            }

            // `components.camera_mode` is only ever read for a player-tagged prefab
            // (`assemble_player_config`, `entity_spawner.rs`) -- gating here avoids a misleading
            // "the camera will..." diagnostic on a prefab whose `camera_mode` the runtime never
            // consumes at all (an untagged prop, or a `tags: ["flycam"]` prefab, whose non-Flycam
            // `camera_mode` gets its own dedicated check further below -- a real, different
            // mistake worded for its own failure mode, not this one).
            if def.is_player() {
                if let Some(mode) = &def.components.camera_mode {
                    // `Party(_)` authored directly on a player prefab has no meaning for a single
                    // player -- `entity_spawner.rs`'s `resolve_orbit_config_for_multiplayer` warns
                    // and silently falls back to Orbit at runtime. The `camera_modes:` registry
                    // loop already rejects this identical shape (`unsupported_registry_camera_mode`,
                    // below); the prefab-level loop had no equivalent until now.
                    if matches!(mode, CameraModeDef::Party(_)) {
                        errors.push(CrossFileError {
                            source_file: "prefabs/prefabs.ron".to_string(),
                            message: format!(
                                "prefab {key:?}: camera_mode: Party(...) has no meaning on a \
                                 single player prefab -- the runtime silently falls back to Orbit \
                                 at spawn time. Use camera_mode: Orbit(...) directly, or author \
                                 Party framing via the scene's screen_layout: Shared(..) / \
                                 Split(dynamic: ..) instead"
                            ),
                            error_type: "unsupported_prefab_camera_mode",
                        });
                    }
                }
            }

            // A `tags: ["flycam"]` prefab's `camera_mode`, UNLIKE `model`/`shape`/`primitive`/
            // `children` (which really are silently discarded by the same branch), is not
            // discarded at all -- `scene_loader.rs` passes it straight through as the flycam's
            // mode. It's only rejected one step later, where the flycam-spawn code itself
            // pattern-matches on `CameraModeDef::Flycam(_)` specifically: anything else already
            // gets its own runtime `warn!` ("has no defined behavior for a standalone flycam...
            // falling back to Flycam defaults") and a `FlyCamDef::default()` fallback -- verified
            // directly against that match arm before writing this check, since an earlier
            // (uncommitted) draft of this comment wrongly assumed a silent discard. This is the
            // design-time counterpart to that existing runtime warn, same twin-check pattern used
            // throughout this file. Deliberately NOT folded into the player-tagged check above:
            // this is a different authoring mistake (wrong mode shape on a flycam prefab, not a
            // nested-split/Party mistake on a player prefab), worded for its own failure mode.
            if def.is_flycam() {
                if let Some(mode) = &def.components.camera_mode {
                    if !matches!(mode, CameraModeDef::Flycam(_)) {
                        errors.push(CrossFileError {
                            source_file: "prefabs/prefabs.ron".to_string(),
                            message: format!(
                                "prefab {key:?}: has tags: [\"flycam\"] but its camera_mode is not \
                                 Flycam(...) -- the flycam spawn code already warns about this at \
                                 runtime and falls back to FlyCamDef::default(), silently \
                                 discarding every field this camera_mode actually set"
                            ),
                            error_type: "unsupported_prefab_camera_mode",
                        });
                    }
                }
            }

            // `camera_mode_vocab_problems` runs exactly once per prefab, on whichever mode the
            // runtime actually ends up consuming -- computed here rather than duplicated inside
            // both `if def.is_player()`/`if def.is_flycam()` blocks above, since those two tags are
            // NOT mutually exclusive (a real, runtime-warned authoring shape: `scene_loader.rs`'s
            // "has both \"player\" and \"flycam\" tags" warn). Two bugs a naive "call it in both
            // blocks" version would have: (1) a dual-tagged prefab with a correctly-shaped
            // `camera_mode: Flycam(...)` would get every vocab error reported TWICE; (2) a
            // dual-tagged prefab with `camera_mode: Orbit(...)` would get Orbit's fields
            // vocab-checked under the `is_player()` gate even though the flycam tag makes the
            // runtime discard this camera_mode entirely (it never reaches `orbit_state_from_config`
            // at all) -- exactly the "misleading diagnostic on a payload the runtime never
            // consumes" class the `is_player()` gate's own comment above says it exists to prevent.
            // `consumed` mirrors the runtime's own precedence: flycam-tagged wins over player-tagged
            // (`scene_loader.rs`'s `if is_flycam { ... continue; }` runs before player assembly),
            // and even then only a `Flycam(_)`-shaped mode is actually read (system-architect
            // finding).
            if let Some(mode) = &def.components.camera_mode {
                let consumed = if def.is_flycam() {
                    matches!(mode, CameraModeDef::Flycam(_))
                } else {
                    def.is_player()
                };
                if consumed {
                    for (message, error_type) in camera_mode_vocab_problems(
                        mode, &format!("prefab {key:?}: camera_mode"),
                    ) {
                        errors.push(CrossFileError {
                            source_file: "prefabs/prefabs.ron".to_string(),
                            message,
                            error_type,
                        });
                    }
                }
            }

            // Legacy `components.camera`/`components.flycam` fields carry the identical
            // vocabulary/key fields as their `camera_mode: Orbit(...)`/`Flycam(...)` successors
            // and are resolved through the exact same runtime parsers (`entity_spawner.rs`'s
            // `orbit_state_from_config`/flycam-spawn sites) -- and are, in practice, the DOMINANT
            // authoring surface: `local_coop_demo` alone authors 12 `camera:` blocks and 2
            // `camera_mode: Orbit(...)` blocks; `camera_modes`/`dynamic_animation_control`/
            // `foliage_demo` all still author `flycam: (...)`, never `camera_mode: Flycam(...)`.
            // A `camera_mode`-only check would miss almost every real shipped occurrence of this
            // vocabulary (system-architect finding). Gated the same way as their modern
            // equivalents (`camera`: player-only; `flycam`: flycam-tagged-only) -- the two legacy
            // fields can't collide with each other the way `camera_mode` collides across both
            // tags, since each is read only by its own capability.
            if def.is_player() {
                if let Some(cfg) = &def.components.camera {
                    for (message, error_type) in orbit_config_vocab_problems(
                        cfg, &format!("prefab {key:?}: camera"),
                    ) {
                        errors.push(CrossFileError {
                            source_file: "prefabs/prefabs.ron".to_string(),
                            message,
                            error_type,
                        });
                    }
                }
            }
            if def.is_flycam() {
                if let Some(fc) = &def.components.flycam {
                    for (message, error_type) in flycam_def_vocab_problems(
                        fc, &format!("prefab {key:?}: flycam"),
                    ) {
                        errors.push(CrossFileError {
                            source_file: "prefabs/prefabs.ron".to_string(),
                            message,
                            error_type,
                        });
                    }
                }
            }

            if def.kind == PrefabKind::Foliage {
                if let Some(foliage) = &def.foliage {
                    if let Some(ac) = asset_catalog {
                        let tex_key = &foliage.material.leaf_texture;
                        if !tex_key.is_empty() && !ac.textures.contains_key(tex_key) {
                            errors.push(CrossFileError {
                                source_file: "prefabs/prefabs.ron".to_string(),
                                message: format!(
                                    "prefab {:?}: foliage leaf_texture key {:?} not found in assets.ron textures",
                                    key, tex_key
                                ),
                                error_type: "missing_catalog_key",
                            });
                        }
                    }
                }
            }

            // stat_label/world_stat_bar authored with an entity-local ("{self}.<stat>") key
            // require a matching entry in this SAME prefab's stat_templates, or the widget
            // silently renders empty forever with no runtime feedback. Generic across every
            // prefab kind (players included, since a player prefab is just a prefab with
            // `tags: ["player"]`) — NPCs/props have had this exact silent-failure mode all
            // along; `player_stat_widgets` just makes it far more likely a designer hits it on
            // a player prefab for the first time (carrying over a `{self}.mana` habit onto a
            // player prefab with no matching `stat_templates` entry).
            // See `planning/features/player_stat_widgets.md` Part C.
            for (widget_kind, stat_key) in [
                ("stat_label", def.stat_label.as_ref().map(|sl| &sl.stat_key)),
                ("world_stat_bar", def.world_stat_bar.as_ref().map(|wb| &wb.stat_key)),
            ] {
                let Some(stat_key) = stat_key else { continue };
                let Some(local_stat) = stat_key.strip_prefix("{self}.") else { continue };
                if !def.stat_templates.iter().any(|t| t.key == local_stat) {
                    errors.push(CrossFileError {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: {} keyed {:?}, but this prefab's stat_templates has no \
                             entry for {:?} — the widget will render empty with no further warning",
                            key, widget_kind, stat_key, local_stat
                        ),
                        error_type: "missing_stat_widget_template",
                    });
                }
            }

            // `WorldStatBarStyle::Icon.icon_sheet`/`::Textured.texture_sheet` are both
            // `AssetCatalog.textures` keys resolved at spawn time (`stat_display.rs`) -- `Icon`
            // silently renders nothing on a miss, no runtime `warn!` at all; `Textured` DOES
            // `warn!` and skips spawning the bar entirely, so it's not silent, just still worth a
            // design-time hard error over discovering it via a runtime log line.
            if let Some(bar) = &def.world_stat_bar {
                match &bar.style {
                    WorldStatBarStyle::Icon { icon_sheet, .. } => check_texture_key(
                        asset_catalog, "prefabs/prefabs.ron",
                        &format!("prefab {key:?}: world_stat_bar Icon"), icon_sheet, &mut errors,
                    ),
                    WorldStatBarStyle::Textured { texture_sheet, .. } => check_texture_key(
                        asset_catalog, "prefabs/prefabs.ron",
                        &format!("prefab {key:?}: world_stat_bar Textured"), texture_sheet, &mut errors,
                    ),
                    WorldStatBarStyle::Ascii { .. } | WorldStatBarStyle::Pixel { .. } => {}
                }
            }
        }
    }

    // `camera_modes:` registry authoring mistakes (planning/features/camera_modes.md v2, "Named
    // mode registry" resolution) — mirrors the load-time `warn!`s in `warn_camera_modes_registry`
    // (scene_loader.rs), as the design-time counterpart.
    for (scene_path, scene) in scenes {
        for (key, mode) in &scene.camera_modes {
            if key == "default" {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "camera_modes: preset {:?} uses the reserved key \"default\" — \
                         SetCameraMode(mode: \"default\") always restores a camera's own \
                         scene-authored starting mode, never a designer-defined preset; rename \
                         this entry",
                        key
                    ),
                    error_type: "reserved_camera_mode_key",
                });
            }
            if matches!(mode, CameraModeDef::Party(_)) {
                errors.push(CrossFileError {
                    source_file: scene_path.clone(),
                    message: format!(
                        "camera_modes: preset {:?} is Party(...), which cannot be reached via \
                         SetCameraMode (no per-camera meaning when targeting a single camera) — \
                         remove it or replace it with a different mode",
                        key
                    ),
                    error_type: "unsupported_registry_camera_mode",
                });
            }
            if let CameraModeDef::Fixed(fx) = mode {
                if let Some(target_id) = &fx.look_at_entity {
                    if !scene.entities.iter().any(|e| &e.id == target_id) {
                        errors.push(CrossFileError {
                            source_file: scene_path.clone(),
                            message: format!(
                                "camera_modes: preset {:?}: Fixed's look_at_entity {:?} does not \
                                 match any entity id in this scene's entities — the camera will \
                                 silently fail to find it and hold its last known rotation \
                                 (or none, if it never resolved) every frame",
                                key, target_id
                            ),
                            error_type: "missing_reference",
                        });
                    }
                }
            }
            for (message, error_type) in camera_mode_vocab_problems(
                mode, &format!("camera_modes: preset {key:?}"),
            ) {
                errors.push(CrossFileError { source_file: scene_path.clone(), message, error_type });
            }
        }
    }

    // `Action::SetCameraMode(mode:)` must be either the reserved "default" or a key present in
    // SOME scene's camera_modes registry. Weaker than the project-scoped catalog checks above
    // (state_machine.ron is project-scoped, but camera_modes is scene-scoped, so
    // "defined in scene A, fired only while scene B is active" isn't caught) — still catches the
    // dominant failure, a typo'd key, which today only surfaces as a silent runtime warn!+no-op.
    for (source, action) in actions {
        let Action::SetCameraMode { mode, .. } = action else { continue };
        if mode == "default" {
            continue;
        }
        let found_in_any_scene = scenes.iter().any(|(_, scene)| scene.camera_modes.contains_key(mode));
        if !found_in_any_scene {
            errors.push(CrossFileError {
                source_file: source.clone(),
                message: format!(
                    "SetCameraMode: mode {:?} is not \"default\" and not found in any scene's \
                     camera_modes registry — this will silently warn+no-op at runtime",
                    mode
                ),
                error_type: "missing_reference",
            });
        }
    }

    // `Action::Spawn`'s `spawn_point` must match a key in SOME scene's `spawn_points` map. Same
    // weaker-than-project-scoped caveat as the `SetCameraMode` check above:
    // state_machine.ron actions are project-scoped but `spawn_points` is scene-scoped, so "defined
    // in scene A, fired only while scene B is active" isn't caught — still catches the dominant
    // failure, a typo'd spawn_point name, which today only warns and falls back to the world
    // origin at runtime (`action_executor.rs`). `at_entity` is deliberately not checked here — it
    // needs harder reachability reasoning about which entities exist when the action fires (and,
    // like `spawn_point` itself, is `{self}`/`{target}`-substituted, so a literal check on it
    // would have the same false-positive problem this check guards against below) and stays
    // deferred; see `planning/backlog.md`'s "CLI validate: no reference check for `Action::Spawn`'s
    // `spawn_point`".
    for (source, action) in actions {
        let Action::Spawn { spawn_point: Some(spawn_point), .. } = action else { continue };
        // `spawn_point` is substituted at interpret time for `{self}`/`{target}` tokens
        // (action_substitution.rs, dialogue.rs) — see the substitution-sites rule in
        // `crates/ironhold_core/src/schema/CLAUDE.md` (the four substitution sites). The authored string here is pre-substitution, so a
        // templated value (e.g. `"{self}_spawn"`, used to share one behavior rule across several
        // named spawn points) is not the literal key that will be looked up at runtime; skip it
        // rather than false-positive on a legal pattern.
        if spawn_point.contains('{') {
            continue;
        }
        let found_in_any_scene =
            scenes.iter().any(|(_, scene)| scene.spawn_points.contains_key(spawn_point));
        if !found_in_any_scene {
            errors.push(CrossFileError {
                source_file: source.clone(),
                message: format!(
                    "Spawn: spawn_point {:?} not found in any scene's spawn_points map — this \
                     will silently warn and fall back to the world origin at runtime",
                    spawn_point
                ),
                error_type: "missing_reference",
            });
        }
    }

    // `label_depth_scale.min_scale` outside the documented [0.0, 1.0] range — design-time
    // counterpart of the scene-load clamp+warn! in `scene_loader.rs::
    // warn_label_depth_scale_min_scale_out_of_range`. Without this fix, a value > 1.0 would pin
    // every depth-scaled widget in this scene at that factor forever, regardless of camera
    // distance (the engine clamps it to 1.0 instead); a negative value is inert (never binds
    // against an already-non-negative ratio) rather than doing anything useful. See
    // `planning/features/label_depth_scale_validation.md`.
    for (scene_path, scene) in scenes {
        let Some(cfg) = &scene.label_depth_scale else { continue };
        let Some(min_scale) = cfg.min_scale else { continue };
        if min_scale.is_finite() && (0.0..=1.0).contains(&min_scale) {
            continue;
        }
        let message = if !min_scale.is_finite() {
            format!(
                "label_depth_scale.min_scale is {} (not a finite number) — must be in [0.0, 1.0]",
                min_scale
            )
        } else if min_scale > 1.0 {
            format!(
                "label_depth_scale.min_scale is {} — outside [0.0, 1.0]. Without this fix, every \
                 nameplate/stat label/bar in this scene would pin at {:.0}% size forever, \
                 regardless of camera distance — the engine now clamps it to 1.0 (100%) instead",
                min_scale, min_scale * 100.0
            )
        } else {
            format!(
                "label_depth_scale.min_scale is {} — outside [0.0, 1.0]. Negative values are \
                 silently inert (no effect on scaling) rather than doing anything useful",
                min_scale
            )
        };
        errors.push(CrossFileError {
            source_file: scene_path.clone(),
            message,
            error_type: "label_depth_scale_min_scale_out_of_range",
        });
    }

    // `default_focus` (menu focus): the id of the button that starts focused must name a `Button` / `IconButton` of the same scene. Design-time
    // counterpart of the scene-load `warn!` (an unknown id makes the focus fall back to the top-left-most button). Walks the whole UI tree.
    for (scene_path, scene) in scenes {
        let Some(id) = &scene.default_focus else { continue };
        let button_ids: Vec<&str> = walk_ui_nodes(&scene.ui).filter_map(|n| match n {
            UiNodeDef::Button(b) => Some(b.id.as_str()),
            UiNodeDef::IconButton(b) => Some(b.id.as_str()),
            _ => None,
        }).collect();
        if !button_ids.contains(&id.as_str()) {
            let valid = if button_ids.is_empty() { "this scene has no Button or IconButton".to_string() } else { format!("the buttons of this scene are: {}", button_ids.join(", ")) };
            errors.push(CrossFileError {
                source_file: scene_path.clone(),
                message: format!(
                    "default_focus {id:?} is not the id of a Button or IconButton in this scene's ui (nested Groups included); at run time the focus \
                     falls back to the top-left-most button. Write the id of a button ({valid})"
                ),
                error_type: "unknown_default_focus",
            });
        }
    }

    errors
}

// ── UI trigger reachability ───────────────────────────────────────────────────

/// Every event string any binding/transition in the project's logic matches against —
/// `state_machine.ron`'s in-state `on:`/`transitions[].on`/`global_on:`, and the same three
/// fields in every behavior file. Takes the same already-parsed
/// `state_machine`/`behaviors` `do_validate` builds for `collect_actions` above, rather
/// than re-reading the files from disk — a malformed logic file then degrades exactly like every
/// other check in this module (an incomplete `handled` set alongside the file's own already-
/// reported parse error), instead of `check_ui_trigger_reachability` silently swallowing that
/// same parse error a second time and fabricating an `unreachable_trigger` report against every
/// button in the project on top of the real error.
fn collect_handled_events(
    state_machine: Option<&StateMachineAsset>,
    behaviors: &[(String, StateMachineAsset)],
) -> HashSet<String> {
    let mut events = HashSet::new();

    if let Some(fsm) = state_machine {
        collect_fsm_events(fsm, &mut events);
    }
    for (_, fsm) in behaviors {
        collect_fsm_events(fsm, &mut events);
    }

    events
}

fn collect_fsm_events(fsm: &StateMachineAsset, events: &mut HashSet<String>) {
    for state in &fsm.states {
        for binding in &state.on {
            events.insert(binding.event.clone());
        }
    }
    for t in &fsm.transitions {
        events.insert(t.on.clone());
    }
    for binding in &fsm.global_on {
        events.insert(binding.event.clone());
    }
}

/// Existence/case checks for every raw asset-relative file path this schema authors -- see
/// `check_asset_catalog_path`'s doc comment for exactly which fields these are and why (raw
/// `asset_server.load()` paths, not `AssetCatalog` keys -- `AssetCatalog.models[key].path`,
/// `.textures[key]`, `.audio[key].path`, `.decals[key]`; every `MaterialDef` variant's nested
/// texture/shader/splatmap paths; `ProjectConfig.global_environment`'s IBL paths; and a scene's
/// `terrain.heightmap`/`.splatmap`/`.material_paths`). Extracted from `cross_file_checks` (which
/// was pushing 1,200+ lines) into its own function, matching the `check_ui_trigger_reachability`
/// precedent below -- `find_assets_root` is resolved exactly once here, rather than once per
/// path-family the way the original inline version did.
fn check_asset_root_paths(project: LoadedProject) -> Vec<CrossFileError> {
    let LoadedProject { project_dir, project_config, asset_catalog, scenes, .. } = project;
    let mut errors = Vec::new();
    let Some(assets_root) = find_assets_root(project_dir) else { return errors };

    if let Some(catalog) = asset_catalog {
        // Mirrors the `items_source` pattern elsewhere in this file: `asset_catalog` is itself a
        // configurable `ProjectConfig` field, so a project that relocates it must still get
        // diagnostics pointing at the real file, not always the convention-path literal.
        let assets_source = project_config
            .and_then(|c| c.asset_catalog.clone())
            .unwrap_or_else(|| "assets.ron".to_string());
        let mut model_keys: Vec<&String> = catalog.models.keys().collect();
        model_keys.sort();
        for key in model_keys {
            check_asset_catalog_path(
                &assets_root, &assets_source, &format!("model {key:?}"),
                &catalog.models[key].path, &mut errors,
            );
        }

        let mut texture_keys: Vec<&String> = catalog.textures.keys().collect();
        texture_keys.sort();
        for key in texture_keys {
            check_asset_catalog_path(
                &assets_root, &assets_source, &format!("texture {key:?}"),
                &catalog.textures[key], &mut errors,
            );
        }

        let mut audio_keys: Vec<&String> = catalog.audio.keys().collect();
        audio_keys.sort();
        for key in audio_keys {
            check_asset_catalog_path(
                &assets_root, &assets_source, &format!("audio {key:?}"),
                &catalog.audio[key].path, &mut errors,
            );
        }

        let mut decal_keys: Vec<&String> = catalog.decals.keys().collect();
        decal_keys.sort();
        for key in decal_keys {
            check_asset_catalog_path(
                &assets_root, &assets_source, &format!("decal {key:?}"),
                &catalog.decals[key], &mut errors,
            );
        }

        // `MaterialDef`'s own nested path fields -- these are raw `asset_server.load()` paths
        // (`material_factory.rs`), NOT `AssetCatalog.textures` keys, unlike e.g.
        // `FoliageMaterialDef.leaf_texture` or `EffectDef.sprite`, which genuinely are catalog
        // keys and are correctly left alone here.
        let mut material_keys: Vec<&String> = catalog.materials.keys().collect();
        material_keys.sort();
        for key in material_keys {
            match &catalog.materials[key].kind {
                MaterialKind::Standard(std_def) => {
                    let texture_fields = [
                        ("base_color_texture", &std_def.base_color_texture),
                        ("normal_map_texture", &std_def.normal_map_texture),
                        ("metallic_roughness_texture", &std_def.metallic_roughness_texture),
                        ("occlusion_texture", &std_def.occlusion_texture),
                        ("emissive_texture", &std_def.emissive_texture),
                    ];
                    for (field_name, path) in texture_fields {
                        let Some(path) = path else { continue };
                        check_asset_catalog_path(
                            &assets_root, &assets_source, &format!("material {key:?}.{field_name}"),
                            path, &mut errors,
                        );
                    }
                }
                MaterialKind::Terrain(terrain_def) => {
                    check_asset_catalog_path(
                        &assets_root, &assets_source, &format!("material {key:?}.splatmap"),
                        &terrain_def.splatmap, &mut errors,
                    );
                    for (i, layer) in terrain_def.layers.iter().enumerate() {
                        check_asset_catalog_path(
                            &assets_root, &assets_source, &format!("material {key:?}.layers[{i}]"),
                            layer, &mut errors,
                        );
                    }
                }
                MaterialKind::Custom(custom_def) => {
                    // Empty/absent shader path is a deliberate, already-warned-about fallback to
                    // the built-in magenta shader (`material_factory.rs`), not a missing file.
                    if let Some(shader) = &custom_def.shader {
                        if !shader.is_empty() {
                            check_asset_catalog_path(
                                &assets_root, &assets_source, &format!("material {key:?}.shader"),
                                shader, &mut errors,
                            );
                        }
                    }
                    let mut slot_keys: Vec<&String> = custom_def.textures.keys().collect();
                    slot_keys.sort();
                    for slot in slot_keys {
                        check_asset_catalog_path(
                            &assets_root, &assets_source, &format!("material {key:?}.textures[{slot:?}]"),
                            &custom_def.textures[slot], &mut errors,
                        );
                    }
                }
            }
        }
    }

    // `ProjectConfig.global_environment`'s IBL paths -- same raw-`asset_server.load()` shape as
    // the `AssetCatalog` material paths above, just project-scoped instead of catalog-scoped.
    if let Some(config) = project_config {
        if let Some(env) = &config.global_environment {
            let source_file = find_project_ron(project_dir).unwrap_or_default();
            if let Some(path) = &env.diffuse_path {
                check_asset_catalog_path(
                    &assets_root, &source_file, "global_environment.diffuse_path", path, &mut errors,
                );
            }
            if let Some(path) = &env.specular_path {
                check_asset_catalog_path(
                    &assets_root, &source_file, "global_environment.specular_path", path, &mut errors,
                );
            }
        }
    }

    // `TerrainConfigV2`'s heightmap/splatmap/material_paths -- same raw-path shape again,
    // scene-scoped this time (`GameSceneV2.terrain`).
    for (scene_path, scene) in scenes {
        let Some(terrain) = &scene.terrain else { continue };
        check_asset_catalog_path(
            &assets_root, scene_path, "terrain.heightmap", &terrain.heightmap, &mut errors,
        );
        check_asset_catalog_path(
            &assets_root, scene_path, "terrain.splatmap", &terrain.splatmap, &mut errors,
        );
        for (i, path) in terrain.material_paths.iter().enumerate() {
            check_asset_catalog_path(
                &assets_root, scene_path, &format!("terrain.material_paths[{i}]"), path, &mut errors,
            );
        }
    }

    errors
}

/// For every scene `Button`/`IconButton`, every `global_key_bindings`/`scene_key_bindings` entry,
/// and every `global_unclaimed_gamepad_bindings`/`scene_unclaimed_gamepad_bindings` entry, derive
/// the `ui.button_pressed:{trigger}` event it fires at runtime
/// (`scene_manager/scene_loader.rs`'s `strip_prefix("ui.")` derivation for buttons; every binding
/// map's value is used as the trigger directly, no `ui.` stripping — see `ProjectConfig.
/// global_key_bindings`'s doc comment) and confirm at least one rule/transition/binding anywhere
/// in the project's logic actually matches it. A mismatch means the button/binding is live and
/// fires a `UiEvent` that is matched against zero rules and silently dropped — "I clicked the
/// button and nothing happened" (or "I pressed the key/gamepad button and nothing happened"),
/// with no other symptom. Not gated behind `--strict`: this is "referenced but never resolves,"
/// the same severity class as every other missing-key check above, not an orphan-detection
/// question.
///
/// Deliberately not extended to dialogue choice buttons (`dialogue_choice:{n}`) — those are
/// spawned dynamically by `dialogue.rs` from `DialogueChoiceDef`, never appear as a `UiNodeDef`
/// in scene RON, and are matched directly by `dialogue_tick_system`, not through
/// `state_machine.ron`. Nothing here walks `scene.ui` for them, so there is no
/// false-positive risk from that surface.
///
/// **Known latent gap, no shipped project hits it today:** an entity `.behavior.ron`'s event
/// pattern can contain a `{self}` token, substituted against the owning entity's spawn id at
/// match time (`action_substitution.rs`) — `collect_handled_events` stores the raw,
/// pre-substitution literal, so a behavior authored as `on: "ui.button_pressed:{self}_open"`
/// would never string-match a button's already-concrete derived event and would be wrongly
/// reported as unreachable. No shipped behavior file currently handles a `ui.button_pressed:*`
/// event, so this is theoretical; if one ever does, this check will need `{self}`-aware matching.
///
/// This function's own site enumeration is mirrored by `collect_reachable_ui_triggers` below (the
/// reverse-direction `orphan_binding` check's data source) — keep both in sync if a new UI trigger
/// site type is ever added here. The `{self}`/`dialogue_choice:` false-positive exclusions above
/// are also handled there, in `check_orphan_event`.
fn check_ui_trigger_reachability(project: LoadedProject) -> Vec<CrossFileError> {
    let LoadedProject {
        project_dir, project_config, scenes, state_machine, item_catalog,
        behaviors, logic_files_parsed_cleanly, ..
    } = project;
    // collect_handled_events/the checks below only need the parsed asset, not its source path.
    let state_machine = state_machine.map(|(_, s)| s);

    // A malformed state_machine.ron/behavior file already reports its own parse error
    // in the per-file results above. Treating that file's "nothing parsed" state as "this project
    // handles nothing" would flood every button/binding in the project with a derived
    // `unreachable_trigger` report piled on top of the one real root cause. Skip entirely until
    // the parse error is fixed rather than fabricate a wave of secondary noise.
    if !logic_files_parsed_cleanly {
        return Vec::new();
    }

    let mut errors = Vec::new();
    let handled = collect_handled_events(state_machine, behaviors);

    // `verb`/`consequence` phrase the message correctly for each trigger source — a key/gamepad
    // binding is never "clicked," and saying so is actively misleading (a designer debugging a
    // broken Escape binding would go looking for a nonexistent button).
    let check = |errors: &mut Vec<CrossFileError>,
                 source: &str,
                 describe: String,
                 trigger: &str,
                 verb: &str,
                 consequence: &str| {
        if trigger.is_empty() {
            errors.push(CrossFileError {
                source_file: source.to_string(),
                message: format!("{describe} has no action configured — {consequence}"),
                error_type: "unreachable_trigger",
            });
            return;
        }
        // `buy_item:{key}` and `use_item:{key}` are default-backed (item system S3): the engine runs `BuyItem` / `UseItem` itself
        // for them unless a rule binds the event, so an authored Button/key/gamepad binding with such a trigger works with no
        // rule. `use_item:{key}` only does something for an item that has a `use:` block.
        // `sell_item:`, `sell_stack:` and `destroy_item:` (item system S4) are default-backed the same way.
        use ironhold_core::capabilities::panel_defaults::{is_default_backed_trigger, USE_ITEM_PREFIX};
        let default_backed = match trigger.strip_prefix(USE_ITEM_PREFIX) {
            Some(k) => item_catalog.map_or(true, |c| c.items.get(k).is_some_and(|d| d.use_def.is_some())),
            None => is_default_backed_trigger(trigger),
        };
        if default_backed {
            return;
        }
        let event = format!("ui.button_pressed:{trigger}");
        if !handled.contains(&event) {
            errors.push(CrossFileError {
                source_file: source.to_string(),
                message: format!(
                    "{describe} fires {event:?} {verb}, but no binding/transition in \
                     state_machine.ron or a behavior file handles it — {consequence}"
                ),
                error_type: "unreachable_trigger",
            });
        }
    };

    if let Some(config) = project_config {
        let source = find_project_ron(project_dir).unwrap_or_default();
        for (key, trigger) in &config.global_key_bindings {
            check(
                &mut errors, &source, format!("global_key_bindings[{key:?}]"), trigger,
                "when the key is pressed", "pressing this key will do nothing",
            );
        }
        for (button, trigger) in &config.global_unclaimed_gamepad_bindings {
            check(
                &mut errors, &source, format!("global_unclaimed_gamepad_bindings[{button:?}]"), trigger,
                "when the gamepad button is pressed", "pressing it will do nothing",
            );
        }
        for (button, trigger) in &config.global_claimed_gamepad_bindings {
            check(
                &mut errors, &source, format!("global_claimed_gamepad_bindings[{button:?}]"), trigger,
                "when the gamepad button is pressed", "pressing it will do nothing",
            );
        }
    }

    for (scene_path, scene) in scenes {
        for (key, trigger) in &scene.scene_key_bindings {
            check(
                &mut errors, scene_path, format!("scene_key_bindings[{key:?}]"), trigger,
                "when the key is pressed", "pressing this key will do nothing",
            );
        }
        for (button, trigger) in &scene.scene_unclaimed_gamepad_bindings {
            check(
                &mut errors, scene_path, format!("scene_unclaimed_gamepad_bindings[{button:?}]"), trigger,
                "when the gamepad button is pressed", "pressing it will do nothing",
            );
        }
        for node in walk_ui_nodes(&scene.ui) {
            match node {
                UiNodeDef::Button(btn) => {
                    let trigger = btn.action.strip_prefix("ui.").unwrap_or(&btn.action);
                    check(
                        &mut errors, scene_path, format!("Button {:?}", btn.id), trigger,
                        "when clicked", "clicking it will do nothing",
                    );
                }
                UiNodeDef::IconButton(btn) => {
                    let trigger = btn.action.strip_prefix("ui.").unwrap_or(&btn.action);
                    check(
                        &mut errors, scene_path, format!("IconButton {:?}", btn.id), trigger,
                        "when clicked", "clicking it will do nothing",
                    );
                }
                // The engine-hardcoded panel triggers (scene_loader.rs's panel-spawn sites,
                // action_executor.rs's per-MerchantDef.stock[] entry) are UiAction::Trigger
                // strings a designer never types as a Button.action -- they're emitted internally
                // by the panel's own built-in close/buy button. A project that adds one of these
                // panels and forgets the matching rule ships a panel whose close/buy button is
                // silently dead -- worse than the authored-button case above, since there's no
                // action: string in the designer's own RON to spot the mistake from. Mirrors
                // collect_reachable_ui_triggers's identical panel-presence-gated derivation
                // (the reverse check's data source) -- keep both in sync.
                UiNodeDef::InventoryPanel(panel) => {
                    check(
                        &mut errors, scene_path, format!("InventoryPanel {:?}", panel.id), "close_inventory",
                        "when its close button is clicked", "clicking it will do nothing",
                    );
                }
                UiNodeDef::ShopPanel(panel) => {
                    check(
                        &mut errors, scene_path, format!("ShopPanel {:?}", panel.id), "close_shop",
                        "when its close button is clicked", "clicking it will do nothing",
                    );
                    // A Buy click needs no rule: the engine runs `BuyItem` itself for `buy_item:{key}` unless this state machine
                    // binds that exact event (item system S3), so there is no per-item check here any more.
                }
                UiNodeDef::ContainerPanel(panel) => {
                    check(
                        &mut errors, scene_path, format!("ContainerPanel {:?}", panel.id), "close_container",
                        "when its close button is clicked", "clicking it will do nothing",
                    );
                    check(
                        &mut errors, scene_path, format!("ContainerPanel {:?}", panel.id), "take_all_from_container",
                        "when its take-all button is clicked", "clicking it will do nothing",
                    );
                }
                _ => {}
            }
        }
    }

    errors
}

/// Every `ui.button_pressed:{trigger}` event derivable from this project's buttons/key/gamepad
/// bindings, unioned across all scenes — mirrors `check_ui_trigger_reachability`'s own site
/// enumeration exactly (global/scene key bindings, global/scene unclaimed gamepad bindings,
/// scene `Button`/`IconButton` nodes, and its `InventoryPanel`/`ShopPanel`/`ContainerPanel` match
/// arms below); keep both in sync if a new UI trigger site type is ever added. Feeds
/// `check_orphan_ui_bindings` below — the same "same two data sets" backing both directions of the
/// reachability question (forward: does a button/binding's fire resolve to a handled rule;
/// reverse: does a rule's `on:` resolve to some button/binding that can fire it).
///
/// Also includes the five engine-hardcoded panel triggers (`close_inventory`/`close_shop`/
/// `close_container`/`take_all_from_container`/`buy_item:{item_key}`, `scene_loader.rs`'s
/// panel-spawn sites and `action_executor.rs`'s per-`MerchantDef.stock[]` entry) — a designer
/// never authors these as a `Button.action` string, they're emitted internally whenever a
/// panel's own built-in close/buy button is clicked, so they'd otherwise false-positive as
/// orphaned every time `check_orphan_ui_bindings` sees the (correct, live) state-machine rule that
/// handles one — confirmed against `3rd_person_game_demo`'s real `ShopPanel`/`InventoryPanel`/
/// `ContainerPanel` usage before this was added. The *forward* direction
/// (`check_ui_trigger_reachability`'s own panel match arms, above) now also covers these five,
/// checking the opposite question: does a scene with one of these panels have a matching rule?
fn collect_reachable_ui_triggers(
    project_config: Option<&ProjectConfig>,
    scenes: &[(String, GameSceneV2)],
    prefab_catalog: Option<&PrefabCatalog>,
    item_catalog: Option<&ItemCatalog>,
) -> HashSet<String> {
    use ironhold_core::capabilities::panel_defaults::{
        ASSIGN_SLOT_PREFIX, CLEAR_SLOT_PREFIX, DESTROY_ALL_PREFIX, DESTROY_ITEM_PREFIX, SELL_ALL_PREFIX, SELL_ITEM_PREFIX,
        SELL_STACK_PREFIX,
    };
    let mut reachable = HashSet::new();
    let mut insert = |trigger: &str| {
        if !trigger.is_empty() {
            reachable.insert(format!("ui.button_pressed:{trigger}"));
        }
    };

    if let Some(config) = project_config {
        for trigger in config.global_key_bindings.values() {
            insert(trigger);
        }
        for trigger in config.global_unclaimed_gamepad_bindings.values() {
            insert(trigger);
        }
        for trigger in config.global_claimed_gamepad_bindings.values() {
            insert(trigger);
        }
    }
    for (_, scene) in scenes {
        for trigger in scene.scene_key_bindings.values() {
            insert(trigger);
        }
        for trigger in scene.scene_unclaimed_gamepad_bindings.values() {
            insert(trigger);
        }
        for node in walk_ui_nodes(&scene.ui) {
            match node {
                UiNodeDef::Button(btn) => insert(btn.action.strip_prefix("ui.").unwrap_or(&btn.action)),
                UiNodeDef::IconButton(btn) => insert(btn.action.strip_prefix("ui.").unwrap_or(&btn.action)),
                UiNodeDef::InventoryPanel(_) => {
                    insert("close_inventory");
                    // A click on an inventory slot emits `use_item:{key}` for the item in it (item system S3), so a rule
                    // binding it to override the built-in Use is reachable, not an orphan.
                    if let Some(items) = item_catalog {
                        // Every item, not only those with `use:`: a slot click fires the event for any non-empty slot, so a
                        // rule on `use_item:iron_sword` is reachable (over-approximating only suppresses a --strict warning).
                        for key in items.items.keys() {
                            insert(&format!("use_item:{key}"));
                            // The bag menu (item system S4) fires these for any item, so a rule that overrides one is reachable.
                            for prefix in [SELL_ITEM_PREFIX, SELL_STACK_PREFIX, SELL_ALL_PREFIX, DESTROY_ITEM_PREFIX, DESTROY_ALL_PREFIX] {
                                insert(&format!("{prefix}{key}"));
                            }
                        }
                    }
                }
                UiNodeDef::ShopPanel(_) => {
                    insert("close_shop");
                    if let Some(catalog) = prefab_catalog {
                        for prefab in catalog.prefabs.values() {
                            if let Some(merchant) = &prefab.merchant {
                                for entry in &merchant.stock {
                                    insert(&format!("buy_item:{}", entry.item_key));
                                }
                            }
                        }
                    }
                }
                UiNodeDef::ContainerPanel(_) => {
                    insert("close_container");
                    insert("take_all_from_container");
                }
                UiNodeDef::ActionBar(bar) => {
                    // The bag's "Put on bar" / pick-up gestures fire these for an assignable slot (item system S6).
                    for slot in bar.slots.iter().filter(|s| s.assignable) {
                        insert(&format!("{ASSIGN_SLOT_PREFIX}{}", slot.key));
                        insert(&format!("{CLEAR_SLOT_PREFIX}{}", slot.key));
                    }
                }
                _ => {}
            }
        }
    }
    reachable
}

/// `--strict` reverse of `check_ui_trigger_reachability` above: a rule/transition/binding whose
/// `on:`/`event:` matches the `ui.button_pressed:{trigger}` shape but no button/key/gamepad
/// binding anywhere in the project can ever produce that exact trigger — dead code left over from
/// a scene rewrite (a renamed/removed button, a rule nobody wired up). Only ever inspects
/// `ui.button_pressed:*`-shaped strings; every other event shape (`scene.ready:*`,
/// `entity.entered:*`, a custom `EmitEvent` name, dialogue events, etc.) has no button/binding
/// origin at all and is out of scope for this check, not merely unreachable-by-this-analysis.
/// Same "union across all scenes, not project-scoped" approximation as `collect_reachable_ui_triggers`,
/// and the same scene-parse-failure blind spot already accepted for `SetCameraMode`/`spawn_point`
/// elsewhere in this file (a scene that fails to parse silently drops its buttons from the
/// reachable set, which could make an otherwise-live rule look orphaned) — not fixed here, see
/// `planning/claude_suggestions.md`.
fn check_orphan_ui_bindings(
    reachable: &HashSet<String>,
    state_machine: Option<(&str, &StateMachineAsset)>,
    behaviors: &[(String, StateMachineAsset)],
) -> Vec<StrictWarning> {
    let mut warnings = Vec::new();
    if let Some((src, fsm)) = state_machine {
        check_fsm_orphans(&mut warnings, reachable, src, fsm);
    }
    for (path, fsm) in behaviors {
        check_fsm_orphans(&mut warnings, reachable, path, fsm);
    }
    warnings
}

fn check_fsm_orphans(
    warnings: &mut Vec<StrictWarning>,
    reachable: &HashSet<String>,
    source: &str,
    fsm: &StateMachineAsset,
) {
    for state in &fsm.states {
        for binding in &state.on {
            check_orphan_event(
                warnings, reachable, source,
                format!("state {:?}'s on: binding for {:?}", state.name, binding.event),
                &binding.event,
            );
        }
    }
    for t in &fsm.transitions {
        check_orphan_event(
            warnings, reachable, source,
            format!("transition to {:?} on {:?}", t.to, t.on),
            &t.on,
        );
    }
    for binding in &fsm.global_on {
        check_orphan_event(
            warnings, reachable, source,
            format!("global_on binding for {:?}", binding.event),
            &binding.event,
        );
    }
}

fn check_orphan_event(
    warnings: &mut Vec<StrictWarning>,
    reachable: &HashSet<String>,
    source: &str,
    describe: String,
    event: &str,
) {
    if !event.starts_with("ui.button_pressed:") {
        return;
    }
    // `dialogue_choice:{n}` is a sixth engine-emitted UiAction::Trigger source (dialogue.rs's
    // choice buttons), spawned dynamically and never appearing as a UiNodeDef in scene RON --
    // `collect_reachable_ui_triggers` has no way to enumerate it (there's no fixed set of choice
    // indices; a dialogue can have any number of nodes/choices), so a rule correctly handling one
    // would otherwise always look orphaned. Skip rather than false-positive on a working project.
    if event.starts_with("ui.button_pressed:dialogue_choice:") {
        return;
    }
    // Same false-positive class every other string-key check in this file already guards against
    // (e.g. stat_label's "{self}." skip): a behavior file's on:/event: pattern can contain a
    // `{self}` token, substituted against the owning entity's spawn id at match time
    // (action_substitution.rs) -- the raw, pre-substitution literal stored here would never
    // string-match the button's already-concrete derived event.
    if event.contains('{') {
        return;
    }
    if reachable.contains(event) {
        return;
    }
    warnings.push(StrictWarning {
        source_file: source.to_string(),
        message: format!(
            "{describe} — no button/key/gamepad binding anywhere in the project can ever fire \
             {event:?}. Dead code, or a stale event name left over from a rename/removal."
        ),
        kind: "orphan_binding",
    });
}

// ── Strict (orphan) checks ────────────────────────────────────────────────────

// ── Real-pause checks (`--strict` advisory) ──────────────────────────────────

fn has_pause(actions: &[Action]) -> bool {
    actions.iter().any(|a| matches!(a, Action::PauseGame))
}
fn has_resume(actions: &[Action]) -> bool {
    actions.iter().any(|a| matches!(a, Action::ResumeGame))
}
fn has_toggle(actions: &[Action]) -> bool {
    actions.iter().any(|a| matches!(a, Action::TogglePause))
}
fn has_replace_load(actions: &[Action]) -> bool {
    actions.iter().any(|a| matches!(a, Action::LoadScene(_)))
}
fn has_delayed_event(actions: &[Action]) -> bool {
    actions.iter().any(|a| matches!(a, Action::EmitEventAfterDelay { .. }))
}

/// The `real_pause` advisory checks (`unrecoverable_pause`, `toggle_pause_in_entry_exit`,
/// `pause_in_behavior`, `pause_without_resume`, `delayed_event_while_paused`,
/// `claimed_gamepad_collision`, `overlay_scene_bindings_ignored`). All are `--strict` warnings,
/// never errors: the runtime's auto-resume on a Replace-mode `LoadScene` is the safety net.
///
/// `LoadedProject.actions` includes ActionBar slot `do_actions` (added in `do_validate`), so a pause/resume/
/// overlay load wired through a slot is seen here. `discover_extra_scenes` still does not follow a slot's
/// `LoadScene` (deliberately: that would make scene discovery a fixpoint loop).
fn pause_checks(project: LoadedProject) -> Vec<StrictWarning> {
    let LoadedProject {
        project_dir, project_config, prefab_catalog, scenes, actions, state_machine, behaviors,
        logic_files_parsed_cleanly, ..
    } = project;
    let mut warnings: Vec<StrictWarning> = Vec::new();

    // Every FSM (project state machine first, then entity behaviors) for the per-state checks.
    let mut fsms: Vec<(&str, &StateMachineAsset, bool)> = Vec::new();
    if let Some((src, fsm)) = state_machine {
        fsms.push((src, fsm, true));
    }
    for (path, b) in behaviors {
        fsms.push((path.as_str(), b, false));
    }

    for (src, fsm, is_main) in &fsms {
        for state in &fsm.states {
            // 1. unrecoverable_pause (project state machine only; behaviors get pause_in_behavior).
            if *is_main && has_pause(&state.entry_actions) && !has_resume(&state.exit_actions) {
                // A transition out of this state (own `from`, or any-state) on a non-`scene.*`
                // event (e.g. a Resume button) leaves without resuming, and the Replace-load
                // auto-resume does not cover it -- even if some other button does a LoadScene.
                let leaving_event = fsm
                    .transitions
                    .iter()
                    .filter(|t| t.from.as_deref().map_or(true, |f| f == state.name))
                    .find(|t| !t.on.starts_with("scene."))
                    .map(|t| t.on.as_str());
                let load_excuse = has_replace_load(&state.entry_actions)
                    || has_replace_load(&state.exit_actions)
                    || state.on.iter().any(|b| has_replace_load(&b.do_actions));
                if let Some(ev) = leaving_event {
                    warnings.push(StrictWarning {
                        source_file: src.to_string(),
                        message: format!(
                            "state {:?} pauses the game (PauseGame in entry_actions) but a transition on {:?} leaves it without resuming - add ResumeGame to its exit_actions",
                            state.name, ev
                        ),
                        kind: "unrecoverable_pause",
                    });
                } else if !load_excuse {
                    warnings.push(StrictWarning {
                        source_file: src.to_string(),
                        message: format!(
                            "state {:?} pauses the game (PauseGame in entry_actions) but leaving it never resumes - add ResumeGame to its exit_actions",
                            state.name
                        ),
                        kind: "unrecoverable_pause",
                    });
                }
            }
            // 2. toggle_pause_in_entry_exit
            for (list_name, list) in [("entry_actions", &state.entry_actions), ("exit_actions", &state.exit_actions)] {
                if has_toggle(list) {
                    warnings.push(StrictWarning {
                        source_file: src.to_string(),
                        message: format!(
                            "state {:?} has TogglePause in {list_name} - entering while already paused would unpause; use PauseGame/ResumeGame there",
                            state.name
                        ),
                        kind: "toggle_pause_in_entry_exit",
                    });
                }
            }
            // 5. delayed_event_while_paused (state-level: entry_actions + every own on: binding)
            let pause_here = has_pause(&state.entry_actions)
                || state.on.iter().any(|b| has_pause(&b.do_actions));
            let delay_here = has_delayed_event(&state.entry_actions)
                || state.on.iter().any(|b| has_delayed_event(&b.do_actions));
            if pause_here && delay_here {
                warnings.push(StrictWarning {
                    source_file: src.to_string(),
                    message: format!(
                        "state {:?} combines PauseGame with EmitEventAfterDelay - the delayed event never fires until the game is resumed (a permanent freeze if that event is the way out of the pause); use a non-delayed event or resume first",
                        state.name
                    ),
                    kind: "delayed_event_while_paused",
                });
            }
        }
        for binding in &fsm.global_on {
            if has_pause(&binding.do_actions) && has_delayed_event(&binding.do_actions) {
                warnings.push(StrictWarning {
                    source_file: src.to_string(),
                    message: format!(
                        "global_on binding {:?} combines PauseGame with EmitEventAfterDelay - the delayed event never fires until the game is resumed (a permanent freeze if that event is the way out of the pause); use a non-delayed event or resume first",
                        binding.event
                    ),
                    kind: "delayed_event_while_paused",
                });
            }
        }
    }

    // 3. pause_in_behavior
    for (path, fsm) in behaviors {
        let acts = fsm_actions(fsm);
        for (name, found) in [
            ("PauseGame", has_pause(&acts)),
            ("TogglePause", has_toggle(&acts)),
        ] {
            if found {
                warnings.push(StrictWarning {
                    source_file: path.clone(),
                    message: format!(
                        "behavior uses {name} - the entity may despawn while the game is paused and nothing would resume; pause from state_machine.ron instead"
                    ),
                    kind: "pause_in_behavior",
                });
            }
        }
    }

    // 4. pause_without_resume (needs the full logic picture: skip if a logic file failed to parse)
    if logic_files_parsed_cleanly {
        let any_resume = actions
            .iter()
            .any(|(_, a)| matches!(a, Action::ResumeGame | Action::TogglePause));
        if !any_resume {
            if let Some((src, fsm)) = state_machine {
                let bindings = fsm
                    .states
                    .iter()
                    .flat_map(|s| s.on.iter())
                    .chain(fsm.global_on.iter());
                for binding in bindings {
                    if has_pause(&binding.do_actions) {
                        warnings.push(StrictWarning {
                            source_file: src.to_string(),
                            message: format!(
                                "binding for {:?} runs PauseGame but no ResumeGame or TogglePause exists anywhere in the project's state machine, behaviors or dialogue - the game can never be resumed (except by a Replace-mode LoadScene)",
                                binding.event
                            ),
                            kind: "pause_without_resume",
                        });
                    }
                }
            }
        }
    }

    // 6. claimed_gamepad_collision
    if let Some(config) = project_config {
        if !config.global_claimed_gamepad_bindings.is_empty() {
            let project_ron = find_project_ron(project_dir).unwrap_or_default();
            // (description of the colliding control, effective button)
            let mut used = Vec::new();
            // Every seat the project uses: its resolved controller buttons (a seat without an entry has the defaults; p1 is always counted).
            // (seat text, resolved inputs, the seat's prefab key when known: its camera decides whether the camera reset applies)
            let mut seat_buttons: Vec<(String, InputMap, Option<String>)> = Vec::new();
            if let Some(catalog) = prefab_catalog {
                let spawns = player_spawns(actions, catalog);
                let mut by_slot: std::collections::BTreeMap<u32, (InputMap, Option<String>)> = std::collections::BTreeMap::new();
                for (_, scene) in scenes {
                    for u in scene_seat_uses(scene, catalog, &spawns, project_config) {
                        by_slot.entry(u.slot).or_insert((u.inputs, Some(u.prefab_key)));
                    }
                }
                by_slot.entry(0).or_insert_with(|| (InputMap::resolve(seat_inputs_entry(project_config, 0), ControlScheme::ThirdPerson, 0), None));
                seat_buttons = by_slot.into_iter().map(|(slot, (inputs, prefab))| (format!("seat {}", seat_text(slot)), inputs, prefab)).collect();
            }
            if seat_buttons.is_empty() {
                seat_buttons.push(("seat p1".to_string(), InputMap::resolve(seat_inputs_entry(project_config, 0), ControlScheme::ThirdPerson, 0), None));
            }
            for (who, inputs, prefab) in &seat_buttons {
                let camera_mode = prefab.as_deref().and_then(|k| prefab_catalog.and_then(|c| c.prefabs.get(k))).and_then(|p| p.components.camera_mode.as_ref());
                // Every pad role, from `PadRole::ALL` (a button written `None` is unbound and skipped; a role that does nothing for this seat's
                // camera, the camera reset on a first-person seat, is skipped too).
                for role in PadRole::ALL {
                    if !role.applies_to(camera_mode) { continue }
                    if let Some(btn) = inputs.pad_button(role) {
                        used.push((format!("{who} {}", role.field()), btn));
                    }
                }
            }
            for (scene_path, scene) in scenes {
                for node in walk_ui_nodes(&scene.ui) {
                    let UiNodeDef::ActionBar(bar) = node else { continue };
                    for slot in &bar.slots {
                        let Some(gk) = &slot.gamepad_key else { continue };
                        if let Some(btn) = InputMap::parse_gamepad_button(gk) {
                            used.push((
                                format!("ActionBar {:?} slot {:?} gamepad_key in {scene_path}", bar.id, slot.key),
                                btn,
                            ));
                        }
                    }
                }
            }
            for (button_name, trigger) in &config.global_claimed_gamepad_bindings {
                let Some(btn) = InputMap::parse_gamepad_button(button_name) else { continue };
                let label = InputMap::gamepad_button_label(button_name);
                for (what, used_btn) in &used {
                    if *used_btn == btn {
                        warnings.push(StrictWarning {
                            source_file: project_ron.clone(),
                            message: format!(
                                "global_claimed_gamepad_bindings[{label}] (-> {trigger:?}) collides with {what} - a joined player pressing it triggers both; pick a different button (note a gamepad-only player still cannot click Quit/Mute buttons)"
                            ),
                            kind: "claimed_gamepad_collision",
                        });
                    }
                }
            }
        }
    }

    // 7. overlay_scene_bindings_ignored
    // Normalised so `./scenes/x.scene.ron` and `scenes\x.scene.ron` match `scenes/x.scene.ron`.
    let norm = |p: &str| -> String {
        let p = p.replace('\\', "/");
        p.strip_prefix("./").unwrap_or(&p).to_string()
    };
    let mut base: HashSet<String> = HashSet::new();
    let mut overlay: HashSet<String> = HashSet::new();
    if let Some(config) = project_config {
        base.insert(norm(&config.initial_scene));
    }
    for (_, action) in actions {
        match action {
            Action::LoadScene(p) => {
                base.insert(norm(p));
            }
            Action::LoadSceneOverlay(p) | Action::ToggleOverlay(p) => {
                overlay.insert(norm(p));
            }
            _ => {}
        }
    }
    for (scene_path, scene) in scenes {
        let has_bindings =
            !scene.scene_key_bindings.is_empty() || !scene.scene_unclaimed_gamepad_bindings.is_empty();
        let key = norm(scene_path);
        if has_bindings && overlay.contains(&key) && !base.contains(&key) {
            warnings.push(StrictWarning {
                source_file: scene_path.clone(),
                message: "scene is only ever loaded as an overlay (LoadSceneOverlay/ToggleOverlay) but declares scene_key_bindings/scene_unclaimed_gamepad_bindings - the runtime ignores them for overlays; move them to global_key_bindings/global_unclaimed_gamepad_bindings in the project file".to_string(),
                kind: "overlay_scene_bindings_ignored",
            });
        }
    }

    warnings
}

fn strict_checks(project: LoadedProject) -> Vec<StrictWarning> {
    let LoadedProject {
        project_dir, project_config, asset_catalog, prefab_catalog, scenes, dialogues, actions,
        state_machine, behaviors, logic_files_parsed_cleanly, scenes_parsed_cleanly,
        ..
    } = project;
    let orphan_binding_prereqs_clean = logic_files_parsed_cleanly && scenes_parsed_cleanly;
    let mut warnings: Vec<StrictWarning> = Vec::new();

    // Seat input diagnostics, `--strict`-only: nothing crashes, the bindings just do something other than what the designer meant.
    //  * `empty_key_binding`: `""` is parsed as an unrecognised key, i.e. silently unbound. `None` is the deliberate way to unbind.
    //  * `controls_camera_mismatch`: `components.controls: FirstPerson` (hold-to-sprint) on a prefab whose camera is not first-person.
    // (`duplicate_input_key` lives in `seat_input_warnings`: it compares the keys of one seat.)
    if let Some(config) = project_config {
        let project_file = project_file_name(project_dir);
        for entry in &config.seat_inputs {
            // The stick dead zones (shared with the runtime seat-entry warnings): outside 0..1, or 0.5 and above (the stick barely responds).
            for message in entry.stick_zone_problems(&seat_text(entry.seat.index())) {
                warnings.push(StrictWarning { source_file: project_file.clone(), message, kind: "stick_deadzone_range" });
            }
            // Every key role, from `KeyRole::ALL`, so a new role cannot be missed.
            let empties: Vec<&str> = KeyRole::ALL.into_iter().filter(|r| entry.written_key(*r) == Some("")).map(|r| r.field()).collect();
            for name in empties {
                let effect = if name == "target_next" { "keyboard target cycling falls back to Tab" } else { "the binding is silently ignored" };
                warnings.push(StrictWarning {
                    source_file: project_file.clone(),
                    message: format!(
                        "seat_inputs: seat {}: {name} is an empty string -- it is treated as an unrecognised key, so {effect}; write `None` to unbind it on purpose",
                        seat_text(entry.seat.index())
                    ),
                    kind: "empty_key_binding",
                });
            }
        }
    }
    if let Some(catalog) = prefab_catalog {
        let mut prefab_keys: Vec<&String> = catalog.prefabs.keys().collect();
        prefab_keys.sort();
        for key in prefab_keys {
            // `recenter` only exists for an Orbit camera. A first-person, fixed or follow camera ignores a `camera:` block
            // entirely. (The Shared-layout case is per scene, below.)
            let prefab = &catalog.prefabs[key];
            let non_orbit = match prefab.components.camera_mode {
                Some(CameraModeDef::FirstPerson(_)) => Some("FirstPerson"),
                Some(CameraModeDef::Fixed(_)) => Some("Fixed"),
                Some(CameraModeDef::Follow(_)) => Some("Follow"),
                _ => None,
            };
            if let (true, Some(mode_name)) = (prefab.is_player(), non_orbit) {
                if prefab.components.camera.as_ref().is_some_and(|c| c.recenter.when != RecenterWhen::Never) {
                    warnings.push(StrictWarning {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {key:?}: camera.recenter is set, but its camera_mode is {mode_name}(...), which ignores `camera:` \
                             and has no recenter -- remove the recenter block, or use an Orbit camera"
                        ),
                        kind: "recenter_ignored",
                    });
                }
            }
            // `controls: FirstPerson` only makes sense seen through a first-person camera: its hold-to-sprint (`run_mode: Hold`) is
            // meant for one. Compared on the authored `camera_mode`; a runtime `SetCameraMode` switch is invisible to `validate`, so a
            // deliberate switch can ignore this. The reverse (the default `ThirdPerson` scheme with a first-person camera) is valid.
            let prefab = &catalog.prefabs[key];
            if prefab.is_player()
                && prefab.components.controls == ControlScheme::FirstPerson
                && !matches!(prefab.components.camera_mode, Some(CameraModeDef::FirstPerson(_)))
            {
                warnings.push(StrictWarning {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "prefab {key:?}: components.controls is FirstPerson but its camera_mode is not \
                         FirstPerson(...) -- controls: FirstPerson only makes the run key hold-to-sprint (run_mode: Hold), \
                         which is meant for a first-person camera. Give the \
                         prefab `camera_mode: FirstPerson(...)` (a later `SetCameraMode` switch is not \
                         visible to validate), or drop `controls`"
                    ),
                    kind: "controls_camera_mismatch",
                });
            }
        }
    }

    // First-person shooter wiring, per scene (the scene's instantiated players, like the checks around it):
    //  * `mouse_button_without_capture`: a slot on a mouse button fires only while the cursor is captured
    //    (`capture_cursor: true` on a first-person camera), so with no such player it never fires.
    //  * `mouse_button_shared_binding`: the same button also orbits (`orbit_button`) or, in a scene that also has a capturing first-person
    //    camera (the only way a mouse slot fires), steers the character (`character_rotate_button`) of an Orbit player, so a click does both.
    //  * `aim_target_without_targetable`: `aim_target` needs `targetable: true` entities to aim at; none is
    //    placed in the scene (a target created later by `Action::Spawn` is not seen by validate).
    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            let mut instantiated: Vec<&str> = scene.entities.iter().map(|e| e.prefab.as_str()).collect();
            instantiated.extend(scene.open_seats().iter().map(|o| o.prefab.as_str()));
            // Players created at runtime by `Action::Spawn` anywhere in the project count too (a spawn is not tied
            // to one scene), so a runtime-spawned first-person player does not make these warnings false.
            instantiated.extend(actions.iter().filter_map(|(_, a)| match a {
                Action::Spawn { prefab, .. } => Some(prefab.as_str()),
                _ => None,
            }));
            let players: Vec<&PrefabDef> = instantiated
                .iter()
                .filter_map(|k| catalog.prefabs.get(*k))
                .filter(|p| p.is_player())
                .collect();
            // A Shared screen layout frames everyone with one party camera, which has no yaw offset to recenter.
            if matches!(scene.screen_layout, Some(ScreenLayoutDef::Shared { .. })) {
                let mut offenders: Vec<String> = instantiated
                    .iter()
                    .filter(|k| catalog.prefabs.get(**k).is_some_and(|p| p.is_player() && prefab_orbit_config(p).is_some_and(|c| c.recenter.when != RecenterWhen::Never)))
                    .map(|k| format!("prefab {k:?}"))
                    .collect();
                offenders.sort();
                offenders.dedup();
                let mut presets: Vec<&String> = scene.camera_modes.iter()
                    .filter(|(_, m)| matches!(m, CameraModeDef::Orbit(c) if c.recenter.when != RecenterWhen::Never))
                    .map(|(k, _)| k)
                    .collect();
                presets.sort();
                offenders.extend(presets.into_iter().map(|k| format!("camera_modes preset {k:?}")));
                for who in offenders {
                    warnings.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!(
                            "scene {scene_path:?}: {who} sets `recenter`, but this scene's screen_layout is Shared: the one shared party \
                             camera has no yaw offset and ignores recenter -- remove the recenter block, or use a Split or Single layout"
                        ),
                        kind: "recenter_ignored",
                    });
                }
            }
            // The buttons that steer the character in this scene: each Orbit-camera player's `character_rotate_button` (a player with no
            // camera block keeps the default, Right). First-person, fixed and follow cameras have none.
            let steer_buttons: Vec<String> = players.iter()
                .filter(|p| matches!(p.components.camera_mode, None | Some(CameraModeDef::Orbit(_))))
                .filter_map(|p| prefab_orbit_config(p).cloned().unwrap_or_default().character_rotate_button)
                .collect();
            // A capturing first-person camera can also come from the scene's `camera_modes:` registry (reached with
            // `SetCameraMode`).
            let captures = players.iter().any(|p| {
                matches!(&p.components.camera_mode, Some(CameraModeDef::FirstPerson(fp)) if fp.capture_cursor)
            }) || scene.camera_modes.values().any(|m| matches!(m, CameraModeDef::FirstPerson(fp) if fp.capture_cursor));
            for node in walk_ui_nodes(&scene.ui) {
                let UiNodeDef::ActionBar(bar) = node else { continue };
                for slot in &bar.slots {
                    let Some(mb) = &slot.mouse_button else { continue };
                    if InputMap::parse_mouse_button(mb).is_none() { continue } // reported as an error above
                    if !captures {
                        warnings.push(StrictWarning {
                            source_file: scene_path.clone(),
                            message: format!(
                                "ActionBar {:?} slot {:?} uses mouse_button {:?}, but no player camera in this scene captures the cursor \
                                 (a FirstPerson camera with capture_cursor: true), so the slot never fires. Give the player a captured \
                                 first-person camera, or use a key",
                                bar.id, slot.key, mb
                            ),
                            kind: "mouse_button_without_capture",
                        });
                    }
                    // Once per bar slot for a steering button (`character_rotate_button`, default Right) ... but only in a mixed scene: a
                    // mouse slot fires only while the cursor is captured (a capturing FirstPerson camera), so without one the slot never
                    // fires and the collision cannot happen. `"Either"` means Left or Right, never Middle.
                    if captures && steer_buttons.iter().any(|b| b == mb || (b == "Either" && matches!(mb.as_str(), "Left" | "Right"))) {
                        warnings.push(StrictWarning {
                            source_file: scene_path.clone(),
                            message: format!(
                                "ActionBar {:?} slot {:?} uses the {} mouse button, which also steers the character (character_rotate_button); \
                                 one click both steers and fires. Use mouse_button: \"Middle\", or set character_rotate_button: None",
                                bar.id, slot.key, mb.to_lowercase()
                            ),
                            kind: "mouse_button_shared_binding",
                        });
                    }
                    // ... and once per bar slot for an Orbit camera (any player prefab of the scene with that orbit button).
                    let orbiting = players.iter().any(|p| match &p.components.camera_mode {
                        Some(CameraModeDef::Orbit(c)) => c.orbit_button == *mb || c.orbit_button == "Either",
                        _ => false,
                    });
                    if orbiting {
                        warnings.push(StrictWarning {
                            source_file: scene_path.clone(),
                            message: format!(
                                "ActionBar {:?} slot {:?}: mouse_button {:?} is also the orbit button of a player's Orbit \
                                 camera -- a click fires the slot and orbits",
                                bar.id, slot.key, mb
                            ),
                            kind: "mouse_button_shared_binding",
                        });
                    }
                }
            }
            let aims = players.iter().any(|p| {
                matches!(&p.components.camera_mode, Some(CameraModeDef::FirstPerson(fp)) if fp.aim_target.is_some())
            });
            if aims && !scene.entities.iter().any(|e| catalog.prefabs.get(&e.prefab).is_some_and(|p| p.targetable)) {
                warnings.push(StrictWarning {
                    source_file: scene_path.clone(),
                    message: "a player's first-person camera has `aim_target`, but no entity placed in this scene has a \
                              prefab with `targetable: true`, so the crosshair has nothing to aim at (targets created later by \
                              `Action::Spawn` are not seen by validate)".to_string(),
                    kind: "aim_target_without_targetable",
                });
            }
        }
    }

    // `movement_key_slot_collision`: a seat's movement/action key is also an `ActionBar` slot key (or a scene/global key binding) in a scene
    // that uses that seat -- the press both moves/acts and fires the slot. Scoped to each scene's seats (placed players and join slots), never
    // the whole prefab catalog, and keyed on the **seat's** resolved keys. Spawns are not compared (they are not tied to one scene), and flycam keys
    // are deliberately not compared: a flycam shares WASD with the player on purpose (`camera_modes`' spectator room).
    // `join_key_collides_with_seat` is the one exception: the key whose trigger runs `JoinPlayer` (any open seat) or `JoinPlayerBySeat(s)` (exactly seat s)
    // colliding with the keys of a *joining* seat.
    if let Some(catalog) = prefab_catalog {
        let join_triggers = join_triggers(state_machine);
        let spawns = player_spawns(actions, catalog);
        for (scene_path, scene) in scenes {
            // (key, owner text, trigger when it is a key binding)
            let mut slot_keys: Vec<(String, String, Option<String>)> = Vec::new();
            for node in walk_ui_nodes(&scene.ui) {
                let UiNodeDef::ActionBar(bar) = node else { continue };
                for slot in &bar.slots {
                    if let Some(kc) = InputMap::parse_key(&slot.key) {
                        slot_keys.push((format!("{kc:?}"), format!("ActionBar {:?} slot {:?}", bar.id, slot.key), None));
                    }
                }
            }
            for (binding, trigger) in scene.scene_key_bindings.iter() {
                if let Some(kc) = InputMap::parse_key(binding) {
                    slot_keys.push((
                        format!("{kc:?}"),
                        format!("scene_key_bindings[{binding:?}] (fires {trigger:?})"),
                        Some(trigger.clone()),
                    ));
                }
            }
            if let Some(config) = project_config {
                // Sorted: `global_key_bindings` is a HashMap, and warning order must be stable.
                let mut globals: Vec<(&String, &String)> = config.global_key_bindings.iter().collect();
                globals.sort();
                for (binding, trigger) in globals {
                    if let Some(kc) = InputMap::parse_key(binding) {
                        slot_keys.push((
                            format!("{kc:?}"),
                            format!("global_key_bindings[{binding:?}] (in the project's .project.ron, fires {trigger:?})"),
                            Some(trigger.clone()),
                        ));
                    }
                }
            }
            if slot_keys.is_empty() { continue }
            for u in scene_seat_uses(scene, catalog, &spawns, project_config) {
                if u.kind == SeatUseKind::Spawned { continue }
                let seat = seat_text(u.slot);
                for (name, value) in input_map_key_fields(&u.inputs) {
                    let Some(kc) = InputMap::parse_key(value) else { continue };
                    let text = format!("{kc:?}");
                    for (slot_text, owner, trigger) in &slot_keys {
                        if *slot_text != text { continue }
                        let runs_join = trigger.as_ref().is_some_and(|t| {
                            join_triggers.iter().any(|(jt, jseat)| jt == t && jseat.is_none_or(|js| js.index() == u.slot))
                        });
                        if runs_join && u.kind == SeatUseKind::JoinOnly {
                            let label = scene_label(scene, scene_path);
                            let action = if trigger.as_ref().is_some_and(|t| join_triggers.iter().any(|(jt, jseat)| jt == t && jseat.is_some())) { format!("JoinPlayerBySeat(\"{seat}\")") } else { "JoinPlayer".to_string() };
                            warnings.push(StrictWarning {
                                source_file: scene_path.clone(),
                                message: format!(
                                    "key {value} runs {action} in scene {label:?} and is also a key of seat {seat} ({name}); pressing it moves {seat}'s player and joins again. Give seat {seat} another key or bind the join to another key."
                                ),
                                kind: "join_key_collides_with_seat",
                            });
                            continue;
                        }
                        warnings.push(StrictWarning {
                            source_file: scene_path.clone(),
                            message: format!(
                                "seat {seat} ({}): {name} {value:?} is also {owner} -- one key press does both. Rebind one of them, or set the seat's key to `None`",
                                u.who
                            ),
                            kind: "movement_key_slot_collision",
                        });
                    }
                }
            }
        }
    }

    // Pad-button checks per scene, over `PadRole::ALL` (a button written `None` is unbound and skipped; a role that does nothing for the seat's
    // camera, the camera reset on a first-person/fixed/follow seat, is skipped too: `PadRole::applies_to`):
    //  * `duplicate_pad_button`: two of a seat's pad roles resolve to the same button (one press triggers both), like `duplicate_input_key`.
    //  * `pad_button_slot_collision`: a seat's pad button is also the `gamepad_key` of a slot of an `ActionBar` owned by that same seat (an omitted
    //    `seat:` is p1): one press does both. `gamepad_camera_reset: None` frees R3. A seat created only by an `Action::Spawn` (not placed in the
    //    scene) is checked too, but a Spawn counts only for a seat the scene itself does not use (a Spawn is project-wide, so counting it everywhere
    //    would flag every scene).
    if let Some(catalog) = prefab_catalog {
        let spawns = player_spawns(actions, catalog);
        let project_file = project_file_name(project_dir);
        let mut slot_reported: Vec<(String, String, String, &'static str)> = Vec::new();
        let mut dup_reported: Vec<(u32, &'static str, &'static str)> = Vec::new();
        for (scene_path, scene) in scenes {
            let uses = scene_seat_uses(scene, catalog, &spawns, project_config);
            let camera_of = |u: &SeatUse| catalog.prefabs.get(&u.prefab_key).and_then(|p| p.components.camera_mode.as_ref());
            for u in &uses {
                let mut seen: Vec<PadRole> = Vec::new();
                for role in PadRole::ALL {
                    if !role.applies_to(camera_of(u)) { continue }
                    let Some(btn) = u.inputs.pad_button(role) else { continue };
                    if let Some(first) = seen.iter().find(|r| u.inputs.pad_button(**r) == Some(btn)) {
                        if !dup_reported.contains(&(u.slot, first.field(), role.field())) {
                            dup_reported.push((u.slot, first.field(), role.field()));
                            warnings.push(StrictWarning {
                                source_file: project_file.clone(),
                                message: format!(
                                    "seat {}: {} and {} are both bound to {} -- one button press triggers both actions. Give one of them another button, or write `None`",
                                    seat_text(u.slot), first.field(), role.field(),
                                    InputMap::gamepad_button_label(u.inputs.pad_field(role).as_deref().unwrap_or(""))
                                ),
                                kind: "duplicate_pad_button",
                            });
                        }
                    } else {
                        seen.push(role);
                    }
                }
            }
            for node in walk_ui_nodes(&scene.ui) {
                let UiNodeDef::ActionBar(bar) = node else { continue };
                let bar_seat = bar.seat.map_or(0, |s| s.index());
                let mut bar_uses: Vec<&SeatUse> = uses.iter().filter(|u| u.kind != SeatUseKind::Spawned && u.slot == bar_seat).collect();
                if bar_uses.is_empty() {
                    bar_uses = uses.iter().filter(|u| u.kind == SeatUseKind::Spawned && u.slot == bar_seat).collect();
                }
                for slot in &bar.slots {
                    let Some(btn) = slot.gamepad_key.as_deref().and_then(InputMap::parse_gamepad_button) else { continue };
                    for u in &bar_uses {
                        for role in PadRole::ALL {
                            if !role.applies_to(camera_of(u)) || u.inputs.pad_button(role) != Some(btn) { continue }
                            let key = (scene_path.clone(), bar.id.clone(), slot.key.clone(), role.field());
                            if slot_reported.contains(&key) { continue }
                            slot_reported.push(key);
                            warnings.push(StrictWarning {
                                source_file: scene_path.clone(),
                                message: format!(
                                    "seat {} ({}): {} {} is also ActionBar {:?} slot {:?} gamepad_key -- one button press does both. Rebind one of them, or set the seat's button to `None`",
                                    seat_text(u.slot), u.who, role.field(),
                                    InputMap::gamepad_button_label(u.inputs.pad_field(role).as_deref().unwrap_or("")), bar.id, slot.key
                                ),
                                kind: "pad_button_slot_collision",
                            });
                        }
                    }
                }
            }
        }
    }

    // Menu focus (gamepad and keyboard navigation of buttons), `--strict`:
    //  * `duplicate_button_id`: two `Button` / `IconButton` with one id in a scene (`default_focus` and the validate checks resolve by id; the first wins).
    //  * `menu_key_binding_overlap`: a scene with buttons whose `scene_key_bindings` or the project's `global_key_bindings` bind Enter, NumpadEnter or an
    //    arrow key: in a menu those keys also press / move the focused button, so the binding would fire as well. Key names are compared through
    //    `InputMap::parse_key` (so `"Enter"` and any spelling it accepts count).
    for (scene_path, scene) in scenes {
        let button_ids: Vec<&str> = walk_ui_nodes(&scene.ui).filter_map(|n| match n {
            UiNodeDef::Button(b) => Some(b.id.as_str()),
            UiNodeDef::IconButton(b) => Some(b.id.as_str()),
            _ => None,
        }).collect();
        let mut seen: Vec<&str> = Vec::new();
        for id in &button_ids {
            if seen.contains(id) {
                if !warnings.iter().any(|w| w.kind == "duplicate_button_id" && w.source_file == *scene_path && w.message.contains(&format!("{id:?}"))) {
                    warnings.push(StrictWarning {
                        source_file: scene_path.clone(),
                        message: format!("two buttons in this scene have the id {id:?}; default_focus and navigation by id use the first one. Give each button its own id"),
                        kind: "duplicate_button_id",
                    });
                }
            } else {
                seen.push(id);
            }
        }
        if button_ids.is_empty() { continue }
        let nav_key = |name: &str| InputMap::parse_key(name).map(|kc| format!("{kc:?}")).is_some_and(|k| {
            matches!(k.as_str(), "Enter" | "NumpadEnter" | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight")
        });
        let mut keys: Vec<(String, &str)> = scene.scene_key_bindings.keys().filter(|k| nav_key(k)).map(|k| (k.clone(), "scene_key_bindings")).collect();
        if let Some(config) = project_config {
            let mut globals: Vec<&String> = config.global_key_bindings.keys().filter(|k| nav_key(k)).collect();
            globals.sort();
            keys.extend(globals.into_iter().map(|k| (k.clone(), "global_key_bindings")));
        }
        for (key, table) in keys {
            warnings.push(StrictWarning {
                source_file: scene_path.clone(),
                message: format!(
                    "{table} binds {key:?}, and this scene has buttons: in a menu (gamepad / keyboard navigation) Enter and the arrow keys also press and move the focused button, so the binding fires as well. Use other keys for those bindings"
                ),
                kind: "menu_key_binding_overlap",
            });
        }
    }

    // `Group` layout settings that are legal but inert or surprising (the always-on errors live
    // in `cross_file_checks`).
    for (scene_path, scene) in scenes {
        for d in ui_layout_diagnostics(scene) {
            if d.severity == UiDiagnosticSeverity::Warning {
                warnings.push(StrictWarning { source_file: scene_path.clone(), message: d.message, kind: d.kind });
            }
        }
    }

    // `load_configured_catalog` falls back to checking a catalog's convention-path file whenever
    // its ProjectConfig field is unset (see that function's doc comment for why) -- deliberately
    // diverging from the runtime, which loads nothing at all for an unset field. That divergence
    // is silent by design at the always-on error level (it exists specifically so a project with
    // no config, or a fixture, still gets checked), but it's a real, reportable authoring mistake
    // when it happens in a REAL project: a convention-path file left on disk without its matching
    // field set validates clean here while the runtime silently loads an empty/absent catalog.
    // Only fires when a .project.ron actually exists — a config-less project (every check above
    // this comment already treats that as the normal, expected fixture/bootstrap shape, not a
    // mistake) would otherwise light this up on every one of its convention-path files.
    if let Some(config) = project_config {
        for (field, convention_path, field_name) in [
            (config.asset_catalog.as_deref(), "assets.ron", "asset_catalog"),
            (config.prefab_catalog.as_deref(), "prefabs/prefabs.ron", "prefab_catalog"),
            (config.stats_path.as_deref(), "stats/stats.ron", "stats_path"),
            (config.items_path.as_deref(), "items/items.ron", "items_path"),
            (config.model_fixes_path.as_deref(), "overrides/model_fixes.ron", "model_fixes_path"),
        ] {
            if field.is_none() && project_dir.join(convention_path).is_file() {
                warnings.push(StrictWarning {
                    source_file: find_project_ron(project_dir).unwrap_or_default(),
                    message: format!(
                        "{convention_path} exists but {field_name} is not set in .project.ron — \
                         the runtime will not load it, even though this validate run just checked \
                         it via the convention-path fallback"
                    ),
                    kind: "unset_catalog_path_with_convention_file",
                });
            }
        }
    }

    // Unlike the catalog paths above, `state_machine_path` has NO convention-path
    // fallback at all once a `.project.ron` exists (`resolve_logic_files`) -- a
    // `logic/state_machine.ron` left on disk with its matching field unset is
    // not just unloaded by the runtime, it's not even parsed or cross-checked by THIS validate
    // run either (unlike the catalog case, whose message can truthfully say "checked via the
    // convention-path fallback"). Without this warning such a file gets zero signal from any
    // tool: this is exactly what happened to `3rd_person_game_demo`/`terrain_demo`'s dead
    // `logic/rules.ron` files when `resolve_logic_files` closed the false-orphan-warning bug they
    // used to (incorrectly) surface via `orphan_rule` -- that was a real bug fix, but it also
    // silently deleted the only signal pointing at those files, which this restores correctly.
    if let Some(config) = project_config {
        if config.state_machine_path.is_none() && project_dir.join("logic/state_machine.ron").is_file() {
            warnings.push(StrictWarning {
                source_file: find_project_ron(project_dir).unwrap_or_default(),
                message: format!(
                    "logic/state_machine.ron exists but state_machine_path is not set in .project.ron — \
                     the runtime never loads it, and this validate run never parsed or \
                     cross-checked it either; delete the file if it's leftover, or set \
                     state_machine_path if it's meant to be live"
                ),
                kind: "unset_logic_path_with_convention_file",
            });
        }
    }

    // `rules.ron` was folded into `state_machine.ron`'s `global_on` and the schema no longer has a `rules_path`, so a
    // `logic/rules.ron` left on disk (an old project, or a copy of one not yet migrated) is silently inert: nothing
    // loads it and nothing else warns about it. It is not broken, just dead, so this is `--strict` advisory like the
    // `unset_logic_path_with_convention_file` check above. Checked even without a `.project.ron`, since a stale file
    // is exactly what an unmigrated project looks like.
    // A project that kept the old file name for its live state machine (`state_machine_path: "logic/rules.ron"`) is
    // loading it, so the file is not leftover: skip it, or the advice below would have the author delete live logic.
    let rules_ron_is_the_state_machine = project_config
        .and_then(|c| c.state_machine_path.as_deref())
        .is_some_and(|p| p.replace('\\', "/").trim_start_matches("./") == "logic/rules.ron");
    if !rules_ron_is_the_state_machine && project_dir.join("logic/rules.ron").is_file() {
        warnings.push(StrictWarning {
            source_file: "logic/rules.ron".to_string(),
            message: "logic/rules.ron is no longer supported: nothing loads it, so its rules never run. Move them \
                      into logic/state_machine.ron (`global_on`, or a state's `on:` for rules with a `when:` guard) \
                      and delete the file (see \"Removed: rules.ron\" in docs/20_data_formats.md)"
                .to_string(),
            kind: "leftover_rules_ron",
        });
    }

    // A `Fixed(...)` camera_mode with both look_at/look_at_entity set, or neither, is working
    // (not broken) either way -- see `camera_mode_fixed_look_at_problem`'s doc comment -- so this
    // is `--strict` advisory. Player-tagged gate, because the runtime never reads `camera_mode` on
    // an untagged or flycam-tagged prefab.
    if let Some(catalog) = prefab_catalog {
        let mut keys: Vec<&String> = catalog.prefabs.keys().collect();
        keys.sort();
        for key in keys {
            let def = &catalog.prefabs[key];
            if !def.is_player() {
                continue;
            }
            let Some(mode) = &def.components.camera_mode else { continue };
            if let Some((message, kind)) =
                camera_mode_fixed_look_at_problem(mode, &format!("prefab {key:?}: camera_mode"))
            {
                warnings.push(StrictWarning {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message,
                    kind,
                });
            }
        }
    }
    for (scene_path, scene) in scenes {
        let mut keys: Vec<&String> = scene.camera_modes.keys().collect();
        keys.sort();
        for key in keys {
            let mode = &scene.camera_modes[key];
            if let Some((message, kind)) =
                camera_mode_fixed_look_at_problem(mode, &format!("camera_modes: preset {key:?}"))
            {
                warnings.push(StrictWarning { source_file: scene_path.clone(), message, kind });
            }
        }
    }

    // A `Split` or `Shared` screen layout on a scene with fewer than 2 players does nothing: the
    // runtime resets the split resources and spawns one camera when it places fewer than 2
    // players, silently. `--strict` advisory; `Single` is fine on any scene. Skipped for a flycam
    // scene and for a scene with no prefab catalog to count players against.
    if let Some(catalog) = prefab_catalog {
        for (scene_path, scene) in scenes {
            let Some(layout) = &scene.screen_layout else { continue };
            let name = match layout {
                ScreenLayoutDef::Split { .. } => "Split",
                ScreenLayoutDef::Shared { .. } => "Shared",
                ScreenLayoutDef::Single => continue,
            };
            let (players, has_flycam) = scene_player_count(scene, catalog);
            // Fewer than 2 placed players: the runtime resets the split resources and spawns one
            // camera (players from `Action::Spawn` get a full-window camera each).
            if players < 2 && !has_flycam {
                let advice = if !scene.open_seats().is_empty() {
                    "open seats (seats:) need 2 placed players in a `Split(orientation: Grid, ..)` layout to ever be used"
                } else {
                    "use `Single` or remove the field"
                };
                warnings.push(StrictWarning {
                    source_file: scene_path.clone(),
                    message: format!(
                        "scene {:?} has `screen_layout: {name}(..)` but fewer than 2 players -- the \
                         runtime ignores the layout below 2 players; {advice}",
                        scene.name
                    ),
                    kind: "screen_layout_needs_two_players",
                });
            }
        }
    }

    // Collect every key that appears on the "usage" side.
    let mut used_prefabs: HashSet<&str> = HashSet::new();
    let mut used_effects: HashSet<&str> = HashSet::new();
    let mut used_audio: HashSet<&str> = HashSet::new();
    let mut used_decals: HashSet<&str> = HashSet::new();

    for (_, scene) in scenes {
        for entity in &scene.entities {
            used_prefabs.insert(&entity.prefab);
        }
        for open in scene.open_seats() {
            used_prefabs.insert(&open.prefab);
        }
        // `target_indicator.texture` is a decal reference just like `Action::ProjectDecal`'s
        // `key` -- omitting it here would make a project using the indicator get a false
        // "decal defined but never used" warning below (debug-detective finding, reproduced
        // live against `local_coop_demo` and `3rd_person_game_demo`, both of which reference
        // `target_ring` this way).
        if let Some(indicator) = &scene.target_indicator {
            used_decals.insert(&indicator.texture);
        }
    }
    for (_, action) in actions {
        match action {
            Action::Spawn { prefab, .. } => { used_prefabs.insert(prefab); }
            Action::PreloadPrefab(key) => { used_prefabs.insert(key); }
            Action::SpawnEffect { key, .. } => { used_effects.insert(key); }
            Action::PlaySound { key, .. } | Action::PlayMusicLoop { key, .. } => {
                used_audio.insert(key);
            }
            Action::ProjectDecal { key, .. } => { used_decals.insert(key); }
            _ => {}
        }
    }

    // Report defined-but-never-used keys.
    if let Some(catalog) = prefab_catalog {
        let mut keys: Vec<&String> = catalog.prefabs.keys().collect();
        keys.sort();
        for key in keys {
            if !used_prefabs.contains(key.as_str()) {
                warnings.push(StrictWarning {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "prefab {:?} is defined but never referenced in any scene or action",
                        key
                    ),
                    kind: "unused_prefab",
                });
            }
        }

        // A player prefab's jump can never ballistically clear its own ground-detection
        // sensor's combined reach (collider_radius + ground_cast_length) — the design-time
        // counterpart of the scene-load `warn!` in `scene_loader.rs::
        // warn_jump_cannot_clear_ground_sensor`. Not slope-specific: even on flat ground the
        // ground-check can then never truthfully report "ungrounded", so the jump only re-arms
        // via the bounded jump_air_grace fallback rather than a real landing — a real, working
        // fallback, not a broken feature, which is why this is a `--strict`-only warning rather
        // than a hard error (matching the runtime side, which is also a `warn!`, not a panic or
        // rejected spawn). See `planning/features/uphill_jump_lock.md`. Resolves the jump-height
        // target directly (mirroring `resolve_jump_velocity`'s height resolution) rather than
        // round-tripping through velocity — `apex == height` by construction when the runtime
        // derives velocity from a target height via `v = sqrt(2*g*h)`.
        let mut keys: Vec<&String> = catalog.prefabs.keys().collect();
        keys.sort();
        for key in keys {
            let def = &catalog.prefabs[key];
            if !def.is_player() { continue }
            let player_height = if def.kind == PrefabKind::Primitive {
                def.primitive.as_ref().and_then(|p| p.height).unwrap_or(1.8)
            } else {
                def.components.movement.collider_height.unwrap_or(1.8)
            };
            let collider_radius = if def.kind == PrefabKind::Primitive {
                def.primitive.as_ref().and_then(|p| p.radius).unwrap_or(0.4)
            } else {
                def.components.movement.collider_radius.unwrap_or(0.4)
            };
            let reach = collider_radius + def.components.movement.ground_cast_length;
            let resolve_height = |config: Option<&ironhold_core::schema::catalog::JumpConfig>| -> f32 {
                use ironhold_core::schema::catalog::JumpConfig;
                match config {
                    None => player_height,
                    Some(JumpConfig::Fixed { height }) => *height,
                    Some(JumpConfig::RelativeToHeight { percent }) => player_height * percent / 100.0,
                }
            };
            let jump_apex = resolve_height(def.components.movement.jump.as_ref());
            let mut checks = vec![("jump", jump_apex)];
            if def.components.movement.double_jump {
                checks.push(("double_jump_height", resolve_height(def.components.movement.double_jump_height.as_ref())));
            }
            for (field_name, apex) in checks {
                // `!(apex > reach)`, not `apex <= reach`: a negative/zero authored height (or a
                // negative `RelativeToHeight` percent) makes the resolved velocity NaN at
                // runtime, and `NaN <= reach` is false — silently missing the exact
                // misconfiguration this check exists to catch.
                if !(apex > reach) {
                    warnings.push(StrictWarning {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: `{}` gives a jump apex of {:.2}m, which does not \
                             clear this player's ground-check reach of {:.2}m (collider_radius \
                             {:.2}m + ground_cast_length {:.2}m) — the ground sensor may never \
                             report \"ungrounded\" even on flat ground. Raise `{}` (or \
                             `double_jump_height`) or lower `ground_cast_length`",
                            key, field_name, apex, reach, collider_radius,
                            def.components.movement.ground_cast_length, field_name
                        ),
                        kind: "jump_cannot_clear_ground_sensor",
                    });
                }
            }

            // `max_walkable_slope_deg` outside a sane range silently breaks grounding entirely —
            // a value at or below 0 means no surface is ever walkable, and a player can then only
            // jump if `double_jump` is enabled (the grounded branch of `can_jump` never applies).
            // A value above 90 makes every surface (however overhanging) count as walkable, which
            // is likely not intended either. `90.0` itself is meaningful and valid — it's the
            // "disable this check, fall back to proximity-only grounding" escape hatch, matching
            // this project's pre-fix behavior — so the valid range is `(0.0, 90.0]`, not `(0.0,
            // 90.0)`. See `MovementConfig.max_walkable_slope_deg`'s doc comment.
            let slope_limit = def.components.movement.max_walkable_slope_deg;
            if !(slope_limit > 0.0 && slope_limit <= 90.0) {
                warnings.push(StrictWarning {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "prefab {:?}: `max_walkable_slope_deg` is {:.2}, outside the valid \
                         (0, 90] range — a value at or below 0 means no surface is ever walkable \
                         (jump only works via double_jump, if enabled at all); above 90 makes \
                         every surface, however overhanging, count as walkable",
                        key, slope_limit
                    ),
                    kind: "invalid_walkable_slope_limit",
                });
            }

            // Unlike `max_walkable_slope_deg`, `coyote_time_secs` has no invalid range that breaks
            // grounding outright — any non-negative value just makes the debounce buffer bigger or
            // smaller. It does have a practical, jump-height-dependent upper bound where a large
            // enough value can mask an entire jump's animation — checked separately below. A
            // negative value (or NaN, which `coyote_ticks()`'s `f32::max` clamp also silently
            // launders to `0.0`) is the one case worth flagging unconditionally here: it silently
            // launders to a zero-tick buffer (same as `0.0`) rather than doing anything with the
            // value, which is far more likely a sign-flip typo than an intentional way to spell
            // "disabled". `!(coyote_time_secs >= 0.0)`, not `coyote_time_secs < 0.0`: the latter is
            // false for NaN, silently missing it (debug-detective finding).
            let coyote_time_secs = def.components.movement.coyote_time_secs;
            if !(coyote_time_secs >= 0.0) {
                warnings.push(StrictWarning {
                    source_file: "prefabs/prefabs.ron".to_string(),
                    message: format!(
                        "prefab {:?}: `coyote_time_secs` is {:.3}, which is negative (or NaN) — \
                         this silently disables the coyote-time buffer entirely (same as `0.0`) \
                         rather than doing anything with the value. If you meant to disable it, \
                         use `0.0` instead",
                        key, coyote_time_secs
                    ),
                    kind: "negative_coyote_time_secs",
                });
            }

            // `coyote_time_secs` also has a real, jump-height-dependent upper bound: once it's
            // large enough relative to the time the ground sensor actually reports "ungrounded"
            // during the jump, the buffer can mask that whole window, suppressing the airborne
            // animation and `jump_exit` clip entirely. That window is NOT simply the jump's own
            // airtime (`2 * jump_velocity / GRAVITY`, the ballistic time from launch to landing at
            // ground level) -- the sensor keeps reporting "grounded" (per the sibling
            // `jump_cannot_clear_ground_sensor` check above) for as long as the player's height is
            // at or below `reach`, both on the way up and the way down, which shrinks the real
            // ungrounded window relative to the naive airtime formula by up to ~35% at realistic
            // apex/reach ratios (debug-detective finding, `cli_validate_small_wins` review, using
            // the same kinematic derivation with `(jump_apex - reach)` as the effective height
            // instead of `jump_apex`). `GRAVITY` itself is `pub(crate)` inside `ironhold_core`
            // (deliberately, so `capabilities/player.rs`'s jump-grace window and
            // `scene_loader.rs`'s velocity resolution can't drift apart) and not reachable from
            // this crate, so it's mirrored here as a plain constant — keep this in sync with
            // `scene_manager/scene_loader.rs::GRAVITY` if that ever changes. Guarded on
            // `jump_apex > reach`, not just `jump_apex > 0.0`: a non-positive/NaN apex, or one
            // that doesn't clear `reach` at all, is already flagged by the
            // `jump_cannot_clear_ground_sensor` check above on its own (clearer) terms — this
            // check would otherwise compare against a meaningless or double-reported window.
            const GRAVITY: f32 = 9.81;
            if jump_apex > reach {
                let effective_height = jump_apex - reach;
                let velocity_above_reach = (2.0 * GRAVITY * effective_height).sqrt();
                let airtime = 2.0 * velocity_above_reach / GRAVITY;
                // `!(coyote_time_secs <= airtime)`, not `coyote_time_secs > airtime`: the latter
                // is false for a NaN `coyote_time_secs`, silently missing it (debug-detective
                // finding, same reasoning as the negative-value check above).
                if !(coyote_time_secs <= airtime) {
                    warnings.push(StrictWarning {
                        source_file: "prefabs/prefabs.ron".to_string(),
                        message: format!(
                            "prefab {:?}: `coyote_time_secs` is {:.3}s, longer than the {:.3}s \
                             this player's ground sensor actually reports \"ungrounded\" during a \
                             `jump` (jump apex {:.2}m, ground-check reach {:.2}m) — the \
                             coyote-time buffer can mask that whole window, suppressing the \
                             airborne animation and jump_exit clip. Lower `coyote_time_secs` \
                             below that, or raise `jump` (this check compares against `jump` \
                             specifically, not `double_jump_height`)",
                            key, coyote_time_secs, airtime, jump_apex, reach
                        ),
                        kind: "coyote_time_exceeds_jump_airtime",
                    });
                }
            }
        }
    }

    // The embedded UI font has no glyph for any non-ASCII character at all (its cmap covers only
    // U+0020..U+007E) -- such a character renders as a tofu box rather than the intended
    // punctuation/letter. `--strict`-only: the rest of the text otherwise displays correctly,
    // just missing one glyph, so this is an authoring-hygiene lint rather than a load-time
    // regression. See `find_unrenderable_char`'s doc comment for the originating incident and the
    // cmap-enumeration finding behind this check's actual (non-dash-only) scope.
    for (scene_path, scene) in scenes {
        let check_text = |kind: &str, id: &str, text: &str, warnings: &mut Vec<StrictWarning>| {
            let Some((ch, name)) = find_unrenderable_char(text) else { return };
            let article = if matches!(name.chars().next(), Some('a' | 'e' | 'i' | 'o' | 'u')) {
                "an"
            } else {
                "a"
            };
            warnings.push(StrictWarning {
                source_file: scene_path.clone(),
                message: format!(
                    "{kind} {id:?}: `text` contains {article} {name} ({ch:?}, U+{:04X}) — the \
                     embedded UI font has no glyph for it and renders a tofu box instead. \
                     Replace it with plain ASCII",
                    ch as u32
                ),
                kind: "non_ascii_char_in_text",
            });
        };
        for node in walk_ui_nodes(&scene.ui) {
            let (kind, id, text) = match node {
                UiNodeDef::Label(l) => ("Label", l.id.as_str(), l.text.as_str()),
                UiNodeDef::Button(b) => ("Button", b.id.as_str(), b.text.as_str()),
                _ => continue,
            };
            check_text(kind, id, text, &mut warnings);
        }
        for entity in &scene.entities {
            let Some(label) = &entity.label else { continue };
            check_text("EntityLabel", &entity.id, &label.text, &mut warnings);
        }
        for wl in &scene.world_labels {
            check_text("WorldLabel", &wl.id, &wl.text, &mut warnings);
        }
    }

    // Same non-ASCII-glyph-coverage check as above, extended to dialogue prose -- the
    // highest-risk text surface for this lint, since `speaker`/`body`/choice `label` are free-form
    // narrative text a designer is far more likely to paste from a word processor (curly quotes,
    // em-dashes) than a short UI label (debug-detective finding, `cli_validate_small_wins` review).
    for (dialogue_path, dialogue) in dialogues {
        let check_dialogue_text = |kind: &str, id: &str, text: &str, warnings: &mut Vec<StrictWarning>| {
            let Some((ch, name)) = find_unrenderable_char(text) else { return };
            let article = if matches!(name.chars().next(), Some('a' | 'e' | 'i' | 'o' | 'u')) {
                "an"
            } else {
                "a"
            };
            warnings.push(StrictWarning {
                source_file: dialogue_path.clone(),
                message: format!(
                    "{kind} {id:?}: `text` contains {article} {name} ({ch:?}, U+{:04X}) — the \
                     embedded UI font has no glyph for it and renders a tofu box instead. \
                     Replace it with plain ASCII",
                    ch as u32
                ),
                kind: "non_ascii_char_in_text",
            });
        };
        for node in &dialogue.nodes {
            check_dialogue_text("DialogueNode.speaker", &node.id, &node.speaker, &mut warnings);
            check_dialogue_text("DialogueNode.body", &node.id, &node.body, &mut warnings);
            for (i, choice) in node.choices.iter().enumerate() {
                check_dialogue_text(
                    "DialogueChoice.label",
                    &format!("{}[{i}]", node.id),
                    &choice.label,
                    &mut warnings,
                );
            }
        }
    }

    // Seat hygiene (`seat_gap`, `action_bar_without_seat`); the hard seat errors (`duplicate_seat`, `missing_seat`, ...) are in `seat_errors`.
    warnings.extend(seat_warnings(project));
    warnings.extend(seat_input_warnings(project));

    // `label_depth_scale.reference_distance` far outside the scene's reachable player-camera
    // radius range — design-time counterpart of the scene-load `warn!` in `scene_loader.rs::
    // warn_label_depth_scale_reference_distance`. `--strict`-only (not a hard error, unlike
    // `min_scale` above): this is a heuristic band, not a provable misconfiguration — the CLI
    // can't prove scaling never engages, only that it's unlikely to at any camera distance this
    // scene's cameras can actually reach. See `planning/features/label_depth_scale_validation.md`.
    for (scene_path, scene) in scenes {
        let Some(cfg) = &scene.label_depth_scale else { continue };

        let mut overall_min = f32::INFINITY;
        let mut overall_max = f32::NEG_INFINITY;
        let mut widen = |range: Option<(f32, f32)>| {
            if let Some((min_r, max_r)) = range {
                overall_min = overall_min.min(min_r);
                overall_max = overall_max.max(max_r);
            }
        };

        // A `tags: ["flycam"]` entity suppresses every player camera entirely
        // (`SuppressPlayerCameras`, spectator mode) — a scene combining a flycam with
        // `label_depth_scale` (e.g. `custom_materials`) has no player camera to compare
        // `reference_distance` against, so player/open-seat collection is skipped when one
        // is present. Mirrors the runtime's identical `has_flycam` guard in `scene_loader.rs`.
        let has_flycam = prefab_catalog.is_some_and(|catalog| {
            scene.entities.iter().any(|e| {
                catalog.prefabs.get(&e.prefab).is_some_and(|p| p.is_flycam())
            })
        });
        if let (Some(catalog), false) = (prefab_catalog, has_flycam) {
            let mut widen_prefab_if_player = |prefab_key: &str| {
                let Some(prefab) = catalog.prefabs.get(prefab_key) else { return };
                if !prefab.is_player() { return }
                match &prefab.components.camera_mode {
                    Some(mode) => widen(mode.radius_range()),
                    None => {
                        let c = prefab.components.camera.clone().unwrap_or_default();
                        widen(Some((c.min_radius, c.max_radius)));
                    }
                }
            };
            for entity_def in &scene.entities {
                widen_prefab_if_player(&entity_def.prefab);
            }
            // The prefabs of the open seats (`seats:`, a hot join's character) are player-tagged
            // prefabs too, reachable independently of `scene.entities` — omitting them would
            // narrow the band and risk a false positive, the opposite direction of every other
            // tradeoff this check makes.
            for open in scene.open_seats() {
                widen_prefab_if_player(&open.prefab);
            }
            // A player is frequently *not* scene-placed — `3rd_person_game_demo`'s own player is
            // spawned entirely via `Action::Spawn` in `state_machine.ron`'s entry_actions, never
            // appearing in `scene.entities` at all. Without this, the flagship scene this feature
            // was written to protect would silently never trigger the check. Project-wide, not
            // scene-scoped (an action isn't reliably attributable to one scene file) — same
            // documented tradeoff as the `SetCameraMode` registry check above: weaker than a
            // scene-scoped check, but catches the dominant case, and erring toward more reachable
            // cameras only ever widens the acceptable band (fewer false positives), never narrows it.
            for (_, action) in actions {
                if let Action::Spawn { prefab, .. } = action {
                    widen_prefab_if_player(prefab);
                }
            }
        }
        for mode in scene.camera_modes.values() {
            widen(mode.radius_range());
        }

        if !overall_min.is_finite() || !overall_max.is_finite() {
            // No radius-bearing camera reachable from this scene (every camera is
            // Fixed/FirstPerson/Flycam, there's a flycam suppressing player cameras, or there
            // are no player prefabs at all) — no meaningful range to compare against; a false
            // warning here would be worse than no check.
            continue;
        }
        let rd = cfg.reference_distance;
        if !rd.is_finite() {
            warnings.push(StrictWarning {
                source_file: scene_path.clone(),
                message: format!(
                    "label_depth_scale.reference_distance is {} (not a finite number) — depth \
                     scaling will never engage",
                    rd
                ),
                kind: "label_depth_scale_reference_distance_outside_camera_range",
            });
        } else if rd < overall_min * 0.5 || rd > overall_max * 2.0 {
            let suggested = (overall_min + overall_max) / 2.0;
            warnings.push(StrictWarning {
                source_file: scene_path.clone(),
                message: format!(
                    "label_depth_scale.reference_distance is {:.1}, outside this scene's typical \
                     camera zoom range ({:.1}-{:.1}) — depth scaling may never visibly engage, or \
                     may engage immediately at max zoom-out. Try ~{:.1} (the range midpoint), \
                     then confirm in-browser",
                    rd, overall_min, overall_max, suggested
                ),
                kind: "label_depth_scale_reference_distance_outside_camera_range",
            });
        }
    }

    if let Some(catalog) = asset_catalog {
        let mut effect_keys: Vec<&String> = catalog.effects.keys().collect();
        effect_keys.sort();
        for key in effect_keys {
            if !used_effects.contains(key.as_str()) {
                warnings.push(StrictWarning {
                    source_file: "assets.ron".to_string(),
                    message: format!(
                        "effect {:?} is defined but never used in any SpawnEffect action",
                        key
                    ),
                    kind: "unused_effect",
                });
            }
        }
        let mut audio_keys: Vec<&String> = catalog.audio.keys().collect();
        audio_keys.sort();
        for key in audio_keys {
            if !used_audio.contains(key.as_str()) {
                warnings.push(StrictWarning {
                    source_file: "assets.ron".to_string(),
                    message: format!(
                        "audio {:?} is defined but never used in any PlaySound or PlayMusicLoop action",
                        key
                    ),
                    kind: "unused_audio",
                });
            }
        }
        let mut decal_keys: Vec<&String> = catalog.decals.keys().collect();
        decal_keys.sort();
        for key in decal_keys {
            if !used_decals.contains(key.as_str()) {
                warnings.push(StrictWarning {
                    source_file: "assets.ron".to_string(),
                    message: format!(
                        "decal {:?} is defined but never used in any ProjectDecal action or \
                         scene's target_indicator.texture",
                        key
                    ),
                    kind: "unused_decal",
                });
            }
        }
    }

    // Parse-failure protection, both directions: a malformed rules.ron/state_machine.ron/behavior
    // file already reports its own parse error, and would flood this check with secondary noise
    // once its rules/transitions/bindings are entirely absent from the two data sets below (same
    // reasoning as `check_ui_trigger_reachability`'s own gate). But unlike that forward check, an
    // unparseable SCENE is an equally real risk here: `do_validate` silently drops any scene that
    // fails to parse from the `scenes` list, shrinking `collect_reachable_ui_triggers`'s reachable
    // set -- so a live rule handling that scene's own (now-invisible) button could be wrongly
    // flagged orphaned. `orphan_binding_prereqs_clean` is true only when BOTH logic files and every
    // scene parsed cleanly.
    if orphan_binding_prereqs_clean {
        let reachable = collect_reachable_ui_triggers(project_config, scenes, prefab_catalog, project.item_catalog);
        warnings.extend(check_orphan_ui_bindings(&reachable, state_machine, behaviors));
    }

    warnings.extend(pause_checks(project));
    warnings.extend(item_event_rule_warnings(state_machine, behaviors));
    warnings.extend(quit_button_warnings(scenes, state_machine));
    warnings.extend(inventory_bag_warnings(project.project_dir, project.project_config, project.scenes));
    warnings.extend(action_slot_item_warnings(project.item_catalog, project.scenes));
    warnings.extend(sub_step_duration_warnings(actions, project.scenes));
    warnings.extend(item_sell_warnings(project.item_catalog, project.prefab_catalog, actions, project.project_config.and_then(|c| c.items_path.as_deref()).unwrap_or("items/items.ron")));
    warnings.extend(item_use_warnings(project.item_catalog, project.project_config.and_then(|c| c.items_path.as_deref()).unwrap_or("items/items.ron")));

    warnings.extend(
        super::backend_checks::strict_warnings(project_dir, project_config, project.backend_source, project.backend, actions)
            .into_iter()
            .map(|f| StrictWarning { source_file: f.source_file, message: f.message, kind: f.kind }),
    );

    // The lobby vocabulary is closed: an event a rule is bound to, or a variable a Label shows, that the engine never produces is a typo.
    // Skipped when a logic file or a scene failed to parse (it would report against an incomplete picture, like the orphan check).
    if orphan_binding_prereqs_clean {
        let mut events: Vec<(String, String)> = Vec::new();
        let mut fsm_events = |src: &str, fsm: &StateMachineAsset| {
            let mut found = HashSet::new();
            collect_fsm_events(fsm, &mut found);
            let mut found: Vec<String> = found.into_iter().collect();
            found.sort();
            events.extend(found.into_iter().map(|e| (src.to_string(), e)));
        };
        if let Some((src, fsm)) = state_machine {
            fsm_events(src, fsm);
        }
        for (src, fsm) in behaviors {
            fsm_events(src, fsm);
        }
        let mut bound: Vec<(String, String)> = Vec::new();
        for (src, scene) in scenes {
            for node in walk_ui_nodes(&scene.ui) {
                if let UiNodeDef::Label(l) = node {
                    if let Some(var) = &l.bind {
                        bound.push((src.clone(), var.clone()));
                    }
                }
            }
        }
        warnings.extend(
            super::backend_checks::lobby_vocabulary_warnings(&events, &bound)
                .into_iter()
                .map(|f| StrictWarning { source_file: f.source_file, message: f.message, kind: f.kind }),
        );
    }

    warnings
}

// ── Core validation (shared by `run` and `validate_project`) ─────────────────

fn do_validate(project_dir: &Path, strict: bool) -> ValidationRun {
    let project_name = project_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    let mut file_results: Vec<FileResult> = Vec::new();

    let project_config: Option<ProjectConfig> = find_project_ron(project_dir)
        .and_then(|name| try_parse(project_dir, &name, "project", &mut file_results));

    // asset_catalog/prefab_catalog/stats_path/items_path are all ProjectConfig-configured paths
    // (see load_configured_catalog's doc comment) -- every shipped project happens to set the
    // first two to the "assets.ron"/"prefabs/prefabs.ron" convention path, which is why hardcoding
    // those two literals here never surfaced as a bug: a project that relocates either (or omits
    // it, same as a project legitimately omitting stats_path/items_path today) would previously
    // have silently lost every check depending on that catalog, exactly the items_path gap this
    // helper was originally written to close.
    let asset_catalog: Option<AssetCatalog> = load_configured_catalog(
        project_dir,
        project_config.as_ref().and_then(|c| c.asset_catalog.as_deref()),
        "assets.ron",
        "asset_catalog",
        &mut file_results,
    );

    let prefab_catalog: Option<PrefabCatalog> = load_configured_catalog(
        project_dir,
        project_config.as_ref().and_then(|c| c.prefab_catalog.as_deref()),
        "prefabs/prefabs.ron",
        "prefab_catalog",
        &mut file_results,
    );

    let stat_catalog: Option<StatCatalog> = load_configured_catalog(
        project_dir,
        project_config.as_ref().and_then(|c| c.stats_path.as_deref()),
        "stats/stats.ron",
        "stats_path",
        &mut file_results,
    );

    let item_catalog: Option<ItemCatalog> = load_configured_catalog(
        project_dir,
        project_config.as_ref().and_then(|c| c.items_path.as_deref()),
        "items/items.ron",
        "items_path",
        &mut file_results,
    );

    // `backend_path` has no convention-path fallback (a project without it is an offline project), so only a configured path
    // is read, and a configured-but-missing one is a hard error like every other configurable path.
    let backend_source: String = project_config.as_ref().and_then(|c| c.backend_path.clone()).unwrap_or_default();
    let backend_config: Option<BackendConfig> = project_config
        .as_ref()
        .and_then(|c| c.backend_path.as_deref())
        .and_then(|p| parse_configured_path(project_dir, p, "backend_path", &mut file_results));

    let mut scenes: Vec<(String, GameSceneV2)> = Vec::new();
    for path in glob_dir(project_dir, "scenes", ".scene.ron") {
        let r = rel(project_dir, &path);
        if let Some(scene) = parse_file::<GameSceneV2>(&path, &r, "scene", &mut file_results) {
            scenes.push((r, scene));
        }
    }

    let ResolvedLogicFiles { state_machine, state_machine_source } =
        resolve_logic_files(project_dir, project_config.as_ref(), &mut file_results);

    // Validate project state machine if present
    if let Some(ref fsm) = state_machine {
        if let Err(e) = fsm.validate() {
            file_results.push(FileResult {
                rel_path: state_machine_source.clone(),
                errors: vec![format!("StateMachineAsset validation failed: {}", e)],
            });
        }
    }

    let mut behaviors: Vec<(String, StateMachineAsset)> = Vec::new();
    for path in glob_dir(project_dir, "behaviors", ".behavior.ron") {
        let r = rel(project_dir, &path);
        if let Some(b) = parse_file::<StateMachineAsset>(&path, &r, "state_machine", &mut file_results) {
            // Validate each behavior file
            if let Err(e) = b.validate() {
                file_results.push(FileResult {
                    rel_path: r.clone(),
                    errors: vec![format!("StateMachineAsset (behavior) validation failed: {}", e)],
                });
            }
            behaviors.push((r, b));
        }
    }

    let mut dialogues: Vec<(String, DialogueDef)> = Vec::new();
    for path in glob_dir(project_dir, "dialogues", ".dialogue.ron") {
        let r = rel(project_dir, &path);
        if let Some(d) = parse_file::<DialogueDef>(&path, &r, "dialogue", &mut file_results) {
            dialogues.push((r, d));
        }
    }

    let _model_fixes: Option<ModelFixesAsset> = load_configured_catalog(
        project_dir,
        project_config.as_ref().and_then(|c| c.model_fixes_path.as_deref()),
        "overrides/model_fixes.ron",
        "model_fixes_path",
        &mut file_results,
    );

    let mut all_actions = collect_actions(
        state_machine.as_ref().map(|s| (state_machine_source.as_str(), s)),
        &behaviors,
        &dialogues,
    );

    let extra_scene_paths = discover_extra_scenes(
        project_dir,
        project_config.as_ref().map(|c| c.initial_scene.as_str()),
        &all_actions,
        &mut scenes,
        &mut file_results,
    );

    // An action-bar slot's `do_actions` are real actions (they run through the same executor), so the checks that
    // ask "is this effect / sound / scene used anywhere?" must see them too; without this a fire slot's
    // `PlaySound`/`SpawnEffect` looks unused. Added after scene discovery so it cannot change which scenes are
    // loaded, and before the checks run.
    for (scene_path, scene) in &scenes {
        for node in walk_ui_nodes(&scene.ui) {
            let UiNodeDef::ActionBar(bar) = node else { continue };
            for slot in &bar.slots {
                for action in &slot.do_actions {
                    all_actions.push((scene_path.clone(), action.clone()));
                }
                // An item slot (item system S5) fires `UseItem(item)`: the unknown-item and `use:`-block checks must see it.
                if let Some(item) = &slot.item {
                    all_actions.push((scene_path.clone(), Action::UseItem(item.clone())));
                }
            }
        }
    }

    // An item's `use:` actions are real actions too (they run through the executor): the item/stat/sound/scene checks must see
    // them. Added after scene discovery for the same reason as the bar slots above.
    {
        let items_source = project_config.as_ref().and_then(|c| c.items_path.as_deref()).unwrap_or("items/items.ron");
        if let Some(catalog) = &item_catalog {
            for def in catalog.items.values() {
                if let Some(use_def) = &def.use_def {
                    for action in &use_def.do_actions {
                        all_actions.push((items_source.to_string(), action.clone()));
                    }
                }
            }
        }
    }

    let logic_files_parsed_cleanly = file_results
        .iter()
        .filter(|r| {
            r.rel_path == state_machine_source
                || r.rel_path.starts_with("behaviors/")
        })
        .all(|r| r.is_ok());
    let extra_scene_path_set: HashSet<&str> = extra_scene_paths.iter().map(String::as_str).collect();
    let scenes_parsed_cleanly = file_results
        .iter()
        .filter(|r| r.rel_path.starts_with("scenes/") || extra_scene_path_set.contains(r.rel_path.as_str()))
        .all(|r| r.is_ok());

    let project = LoadedProject {
        project_dir,
        project_config: project_config.as_ref(),
        asset_catalog: asset_catalog.as_ref(),
        prefab_catalog: prefab_catalog.as_ref(),
        stat_catalog: stat_catalog.as_ref(),
        item_catalog: item_catalog.as_ref(),
        scenes: &scenes,
        dialogues: &dialogues,
        actions: &all_actions,
        state_machine: state_machine.as_ref().map(|s| (state_machine_source.as_str(), s)),
        behaviors: &behaviors,
        logic_files_parsed_cleanly,
        scenes_parsed_cleanly,
        backend: backend_config.as_ref(),
        backend_source: backend_source.as_str(),
    };

    let mut cross_errors = cross_file_checks(project);
    cross_errors.extend(
        super::backend_checks::errors(
            project.backend_source,
            project.backend,
            project.project_config.and_then(|c| c.project_id.as_deref()),
            project.actions,
        )
            .into_iter()
            .map(|f| CrossFileError { source_file: f.source_file, message: f.message, error_type: f.kind }),
    );
    cross_errors.extend(check_ui_trigger_reachability(project));
    cross_errors.extend(check_asset_root_paths(project));

    let strict_warnings = if strict { strict_checks(project) } else { Vec::new() };

    let all_valid = file_results.iter().all(|r| r.is_ok())
        && cross_errors.is_empty()
        && strict_warnings.is_empty();

    ValidationRun { project_name, file_results, cross_errors, strict_warnings, all_valid }
}

// ── Public: used by `watch` ───────────────────────────────────────────────────

pub fn validate_project(project_dir: &Path) -> ValidateResult {
    let vr = do_validate(project_dir, false);

    let mut errors = Vec::new();
    for fr in &vr.file_results {
        for e in &fr.errors {
            errors.push(format!("{}: {}", fr.rel_path, e));
        }
    }
    for ce in &vr.cross_errors {
        errors.push(format!("{}: {}", ce.source_file, ce.message));
    }

    ValidateResult {
        all_valid: vr.all_valid,
        file_count: vr.file_results.len(),
        errors,
    }
}

// ── Output ────────────────────────────────────────────────────────────────────

fn print_human(
    project_dir: &Path,
    file_results: &[FileResult],
    cross_errors: &[CrossFileError],
    strict_warnings: &[StrictWarning],
    all_valid: bool,
) {
    println!("Validating: {}", project_dir.display());
    println!();

    const CROSS_LABEL: &str = "Cross-file checks";
    const STRICT_LABEL: &str = "Strict checks";
    let col_width = file_results
        .iter()
        .map(|r| r.rel_path.len())
        .chain(std::iter::once(CROSS_LABEL.len()))
        .chain(std::iter::once(STRICT_LABEL.len()))
        .max()
        .unwrap_or(24)
        + 4;

    for result in file_results {
        let status = if result.is_ok() { "OK" } else { "ERROR" };
        println!("  {:<width$} {}", result.rel_path, status, width = col_width);
        if !result.is_ok() {
            for err in &result.errors {
                println!("    {err}");
            }
            println!();
        }
    }

    println!();

    let cross_status = match cross_errors.len() {
        0 => "OK".to_string(),
        1 => "1 error".to_string(),
        n => format!("{n} errors"),
    };
    println!("  {:<width$} {}", CROSS_LABEL, cross_status, width = col_width);
    for err in cross_errors {
        println!("    {}: {}", err.source_file, err.message);
    }

    if !strict_warnings.is_empty() {
        println!();
        let strict_status = match strict_warnings.len() {
            1 => "1 warning".to_string(),
            n => format!("{n} warnings"),
        };
        println!("  {:<width$} {}", STRICT_LABEL, strict_status, width = col_width);
        for w in strict_warnings {
            println!("    {}: {}", w.source_file, w.message);
        }
    }

    println!();

    let file_error_count = file_results.iter().filter(|r| !r.is_ok()).count();
    let total = file_results.len();

    if all_valid {
        println!("{total} files checked — all valid.");
    } else {
        let mut parts = Vec::new();
        if file_error_count > 0 {
            parts.push(format!(
                "{} file error{}",
                file_error_count,
                if file_error_count == 1 { "" } else { "s" }
            ));
        }
        if !cross_errors.is_empty() {
            parts.push(format!(
                "{} cross-file error{}",
                cross_errors.len(),
                if cross_errors.len() == 1 { "" } else { "s" }
            ));
        }
        if !strict_warnings.is_empty() {
            parts.push(format!(
                "{} strict warning{}",
                strict_warnings.len(),
                if strict_warnings.len() == 1 { "" } else { "s" }
            ));
        }
        println!("{total} files checked — {}.", parts.join(", "));
    }
}

fn print_json(
    project_name: &str,
    file_results: &[FileResult],
    cross_errors: &[CrossFileError],
    strict_warnings: &[StrictWarning],
    all_valid: bool,
) {
    let val = serde_json::json!({
        "valid": all_valid,
        "project": project_name,
        "files": file_results.iter().map(|r| serde_json::json!({
            "path": r.rel_path,
            "valid": r.is_ok(),
            "errors": r.errors.iter().map(|e| serde_json::json!({
                "type": "parse_error",
                "message": e,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "cross_file_errors": cross_errors.iter().map(|e| serde_json::json!({
            "type": e.error_type,
            "source": e.source_file,
            "message": e.message,
        })).collect::<Vec<_>>(),
        "strict_warnings": strict_warnings.iter().map(|w| serde_json::json!({
            "type": w.kind,
            "source": w.source_file,
            "message": w.message,
        })).collect::<Vec<_>>(),
    });
    println!("{}", serde_json::to_string_pretty(&val).unwrap());
}

// ── Entry point ───────────────────────────────────────────────────────────────

pub fn run(
    project_dir: &Path,
    mode: &OutputMode,
    strict: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if !project_dir.is_dir() {
        return Err(format!("{}: not a directory", project_dir.display()).into());
    }

    let vr = do_validate(project_dir, strict);

    if mode.json {
        print_json(
            &vr.project_name,
            &vr.file_results,
            &vr.cross_errors,
            &vr.strict_warnings,
            vr.all_valid,
        );
    } else {
        print_human(
            project_dir,
            &vr.file_results,
            &vr.cross_errors,
            &vr.strict_warnings,
            vr.all_valid,
        );
    }

    if !vr.all_valid {
        std::process::exit(1);
    }

    Ok(())
}
