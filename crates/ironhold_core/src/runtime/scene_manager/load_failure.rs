//! The fatal load-failure screen (S1b-0): a file the project names that fails to load stops the game on one
//! engine-built error panel instead of a black canvas (project file) or a silently empty catalog.
//!
//! Everything here is runtime-only and deliberately not styleable: the panel uses engine defaults (built-in font,
//! fixed colours) so it works with no project loaded. `report_load_failure` is the only way into
//! `AppState::LoadFailed`. See `planning/features/done/project_load_failure_screen.md`.

use std::sync::Arc;
use std::time::Duration;

use bevy::asset::{AssetLoadError, UntypedAssetId, io::AssetReaderError};
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;
use bevy::ui::Overflow;

use crate::schema::AppState;
use crate::schema::ron_loader::RonLoadError;

/// How long after the first failure the loader keeps waiting for sibling files that are still loading. A web
/// fetch has no timeout, so waiting for every file could stall the panel forever.
pub const SETTLE_SECS: f32 = 2.0;

/// Most entries shown in full on the panel; the next few get one short line each.
pub const PANEL_FULL_ENTRIES: usize = 3;
/// Most short lines after the full entries; anything further is counted in "+N more".
pub const PANEL_SHORT_ENTRIES: usize = 3;
/// A message longer than this is cut with "..." on the panel only (the log keeps the full text).
pub const PANEL_MESSAGE_MAX_CHARS: usize = 200;
/// A hint is our own ASCII text, so it is not cut at the message limit (a cut hint loses its docs pointer); this cap only
/// guards against a runaway string. A test checks every table hint fits.
pub const PANEL_HINT_MAX_CHARS: usize = 500;

/// The text of a sibling file that had not settled when the settle timeout hit.
pub const STILL_LOADING_TEXT: &str = "still loading - not checked, reload to check it";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    /// The file was read but RON rejected it; `line_col` is set.
    Parse,
    /// The file does not exist.
    NotFound,
    /// The file could not be fetched (an HTTP status, or a network error on the web).
    Download,
    /// Anything else (loader panic, missing loader, a read error on native, ...); `message` is the error text.
    Other,
    /// Not a failure: a sibling file that had not settled when the settle timeout hit.
    StillLoading,
}

#[derive(Clone, Debug)]
pub struct LoadFailureEntry {
    /// What kind of file this is ("project file", "state machine", ...).
    pub what: &'static str,
    /// The `.project.ron` field that named the file; empty for the project file itself.
    pub field: &'static str,
    /// The path as the designer sees it: `"assets/" + asset path`.
    pub path: String,
    pub kind: FailureKind,
    /// 1-based `(line, col)` of a parse error.
    pub line_col: Option<(u32, u32)>,
    /// The parser message only (`ron::Error`'s `Display`; line and column are in `line_col`), the HTTP status for a
    /// download failure, or the error text for the other kinds.
    pub message: String,
    pub hint: Option<String>,
}

/// Where the project lives, for hints and the footer. Both parts may be empty (unknown).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectContext {
    /// The project folder as the designer sees it (`assets/projects/<name>`); empty when unknown.
    pub dir: String,
    /// The project file name (`<name>.project.ron`); empty when unknown.
    pub file: String,
}

impl ProjectContext {
    /// `project_root` is `ProjectRoot.0` (`projects/<name>`), `config_asset_path` the asset path of the project file.
    pub fn new(project_root: &str, config_asset_path: &str) -> Self {
        let dir = if project_root.is_empty() { String::new() } else { designer_path(project_root) };
        let file = config_asset_path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        Self { dir, file }
    }
}

/// Every file that failed in this load, set by `report_load_failure` just before entering `AppState::LoadFailed` and
/// removed when the state is left.
#[derive(Resource, Clone, Debug, Default)]
pub struct LoadFailure {
    pub entries: Vec<LoadFailureEntry>,
    pub project: ProjectContext,
}

// ---------------------------------------------------------------------------------------------------------------
// Hints
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintCase {
    /// `rules_path` / `rules` in the project file (renamed to `state_machine_path`).
    RulesFieldInProjectFile,
    /// A `rules:` body pasted into `state_machine.ron` (`rules.ron` was removed; rules became `global_on`).
    RulesBodyInStateMachine,
    /// A catalog file that does not exist.
    NotFoundCatalog,
    /// The `.project.ron` itself does not exist.
    NotFoundProject,
    /// A fetch failed (web only).
    Download,
    /// `split:` / `party:` on a player prefab (moved to the scene's `screen_layout:`).
    SplitPartyMovedToScene,
    /// `split:` / `party:` written at the top level of a scene (`validate` only).
    SplitPartyOnScene,
    /// `player_index:` on a prefab (replaced by `seat:` on the scene entity or `Spawn`).
    PlayerIndexMovedToSeat,
    /// `owner_player:` on an `ActionBar`, `CameraShake` or `SetCameraMode` (renamed `seat:`).
    OwnerPlayerRenamedToSeat,
    /// `inputs:` on a player prefab (keys and controller moved to the project's `seat_inputs:`, the scheme to `components.controls`).
    PrefabInputsMovedToSeatInputs,
    /// `controls:` inside a `seat_inputs:` entry (a trait of the character: `components.controls`).
    SeatControlsBelongsToPrefab,
    /// `gamepad_index:` inside a `seat_inputs:` entry (renamed `gamepad:`, counted from 1).
    SeatGamepadIndexRenamed,
    /// `target_range:` inside a `seat_inputs:` entry (moved to the prefab).
    SeatTargetRangeMovedToPrefab,
    /// `join_prefab_keys:` on a scene (moved to `seats:`, one entry per open seat).
    JoinPrefabKeysMovedToSeats,
    /// `left:` / `right:` inside a `seat_inputs:` entry (removed: `turn_left`/`turn_right` or `strafe_left`/`strafe_right`).
    SeatLeftRightRemoved,
    /// `strafe_mouse_button:` inside a `seat_inputs:` entry (removed: A/D always strafe).
    SeatStrafeMouseButtonRemoved,
    /// `look_left` ... `look_down` inside a `seat_inputs:` entry (renamed `camera_*`).
    SeatLookRenamedToCamera,
    /// `gamepad_deadzone:` inside a `seat_inputs:` entry (split into `left_stick_deadzone` / `right_stick_deadzone`).
    SeatGamepadDeadzoneSplit,
}

pub struct Hint {
    pub case: HintCase,
    /// ASCII only (tested). `{field}` and `{project_file}` are replaced.
    pub text: &'static str,
    /// Where the designer reads more; appended to the panel hint.
    pub docs: &'static str,
}

/// The known hints, one const table keyed by case. Every entry points at a docs section and is ASCII (a test checks it).
pub const HINTS: &[Hint] = &[
    Hint {
        case: HintCase::RulesFieldInProjectFile,
        text: "rules_path / rules were removed: point state_machine_path at a state_machine.ron",
        docs: "docs/20_data_formats.md, Removed: rules.ron",
    },
    Hint {
        case: HintCase::RulesBodyInStateMachine,
        text: "rules.ron was removed: put the rules under global_on in state_machine.ron",
        docs: "docs/20_data_formats.md, Removed: rules.ron",
    },
    Hint {
        case: HintCase::NotFoundCatalog,
        text: "check {field} in {project_file}; paths are relative to the project folder and upper/lower case matters on the web",
        docs: "docs/20_data_formats.md, .project.ron",
    },
    Hint {
        case: HintCase::NotFoundProject,
        text: "the folder name and the file name {project_file} must match the ?project= name in the address",
        docs: "docs/20_data_formats.md, .project.ron",
    },
    Hint {
        case: HintCase::Download,
        text: "check your connection, then reload this page",
        docs: "docs/15_authoring_tools.md, The error screen",
    },
    Hint {
        case: HintCase::SplitPartyMovedToScene,
        text: "split / party moved to the scene: write screen_layout: Split(...) or Shared(...) at the top level of every scene that uses this prefab as its first player",
        docs: "docs/20_data_formats.md, Removed: split/party on the player prefab",
    },
    Hint {
        case: HintCase::PlayerIndexMovedToSeat,
        text: "player_index was removed: write seat: \"p1\" to \"p4\" on each player entity in the scene (and on Spawn); player_index 0 is \"p1\", 1 is \"p2\"",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::OwnerPlayerRenamedToSeat,
        text: "owner_player was renamed seat: write seat: \"p1\" to \"p4\" (owner_player 0 is \"p1\", 1 is \"p2\")",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::PrefabInputsMovedToSeatInputs,
        text: "keys and controller now live in the project's seat_inputs: [(seat: \"p1\", ..)]; the control scheme is components.controls and target_range is components.target_range. gamepad_index: 0 is now gamepad: 1 (controllers count from 1; the seat's own number is the default). Only the first prefab is reported; search prefabs.ron for \"inputs:\"",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SeatControlsBelongsToPrefab,
        text: "the control scheme belongs to the character: write components.controls on the prefab",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SeatGamepadIndexRenamed,
        text: "renamed gamepad:, counted from 1 (gamepad_index: 0 is gamepad: 1); leave it out for the seat's own number",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SeatTargetRangeMovedToPrefab,
        text: "target_range moved to the prefab: components.target_range",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SeatLeftRightRemoved,
        text: "removed: write turn_left/turn_right (Q/E by default) for keys that turn the character, or strafe_left/strafe_right (A/D by default) for keys that move it sideways",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SeatStrafeMouseButtonRemoved,
        text: "removed: strafe_left/strafe_right (A/D) always strafe; hold the right mouse button to turn the character with the camera, or the left button to orbit the camera only",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SeatGamepadDeadzoneSplit,
        text: "removed: split into left_stick_deadzone (default 0.15) and right_stick_deadzone (default 0.22); write your old value into both to keep about the same zone, or raise right_stick_deadzone if the camera keeps turning after you let go",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SeatLookRenamedToCamera,
        text: "renamed to camera_left, camera_right, camera_up, camera_down",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::JoinPrefabKeysMovedToSeats,
        text: "join_prefab_keys moved to seats:. The list position counts from 0 and the seat from 1 (position 2 is seat p3): write one entry per Some slot, e.g. seats: [(seat: \"p3\", prefab: \"my_player_prefab\")], and drop the None entries",
        docs: "docs/20_data_formats.md, Players and seats",
    },
    Hint {
        case: HintCase::SplitPartyOnScene,
        text: "split / party are not scene fields: write screen_layout: Split(...) or Shared(...) at the top level of the scene instead",
        docs: "docs/20_data_formats.md, Camera layout (screen_layout)",
    },
];

/// The hint for a field that was removed from a struct, or `None` for any other unknown field. The one source of
/// this text: the error screen (`classify_ron_error`) and the `ironhold validate` parse-error path both call it, so the
/// two cannot drift.
///
/// The seat hints (`player_index`, `owner_player`) are keyed on `outer` alone and work in every file kind (`SEAT_HINTS`).
///
/// The split/party hints need three keys, all required: `file_kind` (what is being parsed: `"prefab_catalog"` is the project field name the error
/// screen already has, `"scene"` is passed by `validate` and by `classify_scene_failure`, the error screen's entry for a failed `LoadScene`), `found` in
/// `{split, party}` and `outer` (the innermost struct RON reports): `{PrefabComponents, CameraConfig}` for a prefab
/// catalog (`camera_mode: Orbit((split: ..))` also reports `CameraConfig`), `GameSceneV2` for a scene. Matching on
/// `found` alone would put a wrong hint on any other struct that gains a same-named field.
pub fn removed_field_hint(file_kind: &str, found: &str, outer: Option<&str>) -> Option<String> {
    // The seat hints are keyed on the unique `outer` struct (or action variant) name, in any file kind: the same `Action` sits in five kinds of file
    // (state machine, behaviors, dialogues, items, project), so a file-kind key would miss most of them. `SEAT_HINTS` is checked for unique `outer` names.
    if let Some((_, _, case)) = SEAT_HINTS.iter().find(|(f, o, _)| *f == found && Some(*o) == outer) {
        let hint = HINTS.iter().find(|h| h.case == *case).expect("every HintCase has a table entry");
        return Some(format!("{} (see {})", hint.text, hint.docs));
    }
    if !matches!(found, "split" | "party") {
        return None;
    }
    let (case, tail) = match (file_kind, outer) {
        ("prefab_catalog", Some("PrefabComponents") | Some("CameraConfig")) => (
            HintCase::SplitPartyMovedToScene,
            ". Only one prefab is reported at a time: search prefabs.ron for split: and party:",
        ),
        ("scene", Some("GameSceneV2")) => (HintCase::SplitPartyOnScene, ""),
        _ => return None,
    };
    let hint = HINTS.iter().find(|h| h.case == case).expect("every HintCase has a table entry");
    Some(format!("{} (see {}){}", hint.text, hint.docs, tail))
}

/// `(removed field, the struct or action variant RON reports as `outer`, hint)`. Every `outer` name is unique across the engine's schema (a test
/// checks the table: no `outer` twice, none shared with the split/party hints), so a same-named field on another struct never gets the wrong hint.
pub const SEAT_HINTS: &[(&str, &str, HintCase)] = &[
    ("player_index", "PrefabDef", HintCase::PlayerIndexMovedToSeat),
    ("owner_player", "ActionBarDef", HintCase::OwnerPlayerRenamedToSeat),
    ("owner_player", "CameraShake", HintCase::OwnerPlayerRenamedToSeat),
    ("owner_player", "SetCameraMode", HintCase::OwnerPlayerRenamedToSeat),
    ("inputs", "PrefabComponents", HintCase::PrefabInputsMovedToSeatInputs),
    ("controls", "SeatInputsDef", HintCase::SeatControlsBelongsToPrefab),
    ("gamepad_index", "SeatInputsDef", HintCase::SeatGamepadIndexRenamed),
    ("target_range", "SeatInputsDef", HintCase::SeatTargetRangeMovedToPrefab),
    ("left", "SeatInputsDef", HintCase::SeatLeftRightRemoved),
    ("right", "SeatInputsDef", HintCase::SeatLeftRightRemoved),
    ("strafe_mouse_button", "SeatInputsDef", HintCase::SeatStrafeMouseButtonRemoved),
    ("look_left", "SeatInputsDef", HintCase::SeatLookRenamedToCamera),
    ("look_right", "SeatInputsDef", HintCase::SeatLookRenamedToCamera),
    ("look_up", "SeatInputsDef", HintCase::SeatLookRenamedToCamera),
    ("look_down", "SeatInputsDef", HintCase::SeatLookRenamedToCamera),
    ("gamepad_deadzone", "SeatInputsDef", HintCase::SeatGamepadDeadzoneSplit),
    ("join_prefab_keys", "GameSceneV2", HintCase::JoinPrefabKeysMovedToSeats),
];

pub fn hint_for(case: HintCase, field: &str, ctx: &ProjectContext) -> String {
    let hint = HINTS.iter().find(|h| h.case == case).expect("every HintCase has a table entry");
    let project_file = if !ctx.file.is_empty() {
        ctx.file.clone()
    } else if case == HintCase::NotFoundProject {
        "<name>.project.ron".to_string()
    } else {
        "the .project.ron file".to_string()
    };
    let text = hint.text.replace("{field}", field).replace("{project_file}", &project_file);
    format!("{} (see {})", text, hint.docs)
}

// ---------------------------------------------------------------------------------------------------------------
// Classification
// ---------------------------------------------------------------------------------------------------------------

/// The designer-visible path of an asset path: `"assets/"` + the path, forward slashes.
pub fn designer_path(asset_path: &str) -> String {
    format!("assets/{}", asset_path.replace('\\', "/").trim_start_matches('/'))
}

/// What a classifier found out about one error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Classified {
    pub kind: FailureKind,
    pub line_col: Option<(u32, u32)>,
    pub message: String,
    pub hint: Option<String>,
}

/// Classifies an error from our RON loader. `field` is empty for the project file.
pub fn classify_ron_error(error: &RonLoadError, field: &str, ctx: &ProjectContext) -> Classified {
    match error {
        RonLoadError::Ron(spanned) => {
            let mut hint = None;
            if let ron::Error::NoSuchStructField { found, outer, .. } = &spanned.code {
                // Keyed by file kind: `rules_path` / `rules` mean a stale project file; a `rules` field in the state
                // machine means a pasted `rules.ron` body.
                if field.is_empty() && (found == "rules_path" || found == "rules") {
                    hint = Some(hint_for(HintCase::RulesFieldInProjectFile, field, ctx));
                } else if field == "state_machine_path" && found == "rules" {
                    hint = Some(hint_for(HintCase::RulesBodyInStateMachine, field, ctx));
                } else {
                    hint = removed_field_hint(field, found, outer.as_deref());
                }
            }
            Classified {
                kind: FailureKind::Parse,
                line_col: Some((spanned.span.start.line as u32, spanned.span.start.col as u32)),
                // `SpannedError`'s own `Display` prints "L:C: msg"; keep the code's text only.
                message: spanned.code.to_string(),
                hint,
            }
        }
        RonLoadError::Io(io) => Classified {
            kind: FailureKind::Other,
            line_col: None,
            message: format!("could not be read ({})", io),
            hint: None,
        },
    }
}

/// Classifies an error from the asset reader (file or HTTP). `field` is empty for the project file.
pub fn classify_reader_error(error: &AssetReaderError, field: &str, ctx: &ProjectContext) -> Classified {
    let web = cfg!(target_arch = "wasm32");
    match error {
        AssetReaderError::NotFound(_) => {
            let case = if field.is_empty() { HintCase::NotFoundProject } else { HintCase::NotFoundCatalog };
            Classified {
                kind: FailureKind::NotFound,
                line_col: None,
                message: "file not found".to_string(),
                hint: Some(hint_for(case, field, ctx)),
            }
        }
        AssetReaderError::HttpError(status) => Classified {
            kind: FailureKind::Download,
            line_col: None,
            message: status.to_string(),
            hint: web.then(|| hint_for(HintCase::Download, field, ctx)),
        },
        AssetReaderError::Io(io) => {
            if web {
                Classified {
                    kind: FailureKind::Download,
                    line_col: None,
                    message: io.to_string(),
                    hint: Some(hint_for(HintCase::Download, field, ctx)),
                }
            } else {
                Classified {
                    kind: FailureKind::Other,
                    line_col: None,
                    message: format!("could not be read ({})", io),
                    hint: None,
                }
            }
        }
    }
}

/// Builds the entry for one failed asset load. `asset_path` is the asset path without the `assets/` prefix;
/// `field` is empty for the project file.
pub fn classify_failure(
    what: &'static str,
    field: &'static str,
    asset_path: &str,
    error: &AssetLoadError,
    ctx: &ProjectContext,
) -> LoadFailureEntry {
    let classified = match error {
        AssetLoadError::AssetLoaderError(loader_error) => loader_error
            .error()
            .downcast_ref::<RonLoadError>()
            .map(|e| classify_ron_error(e, field, ctx)),
        AssetLoadError::AssetReaderError(e) => Some(classify_reader_error(e, field, ctx)),
        _ => None,
    }
    .unwrap_or_else(|| Classified {
        kind: FailureKind::Other,
        line_col: None,
        message: error.to_string(),
        hint: None,
    });
    LoadFailureEntry {
        what,
        field,
        path: designer_path(asset_path),
        kind: classified.kind,
        line_col: classified.line_col,
        message: classified.message,
        hint: classified.hint,
    }
}

/// The scene a Replace `LoadScene` could not load (`detect_failed_scene_load_system`). `classify_failure`'s project-file hints do not fit a scene, so the
/// hint is replaced: a not-found scene points at the path, and a removed field gets the scene-keyed hint `validate` shows (`removed_field_hint("scene", ..)`).
pub fn classify_scene_failure(asset_path: &str, error: &AssetLoadError, ctx: &ProjectContext) -> LoadFailureEntry {
    let mut entry = classify_failure("scene", "", asset_path, error, ctx);
    entry.hint = match entry.kind {
        FailureKind::NotFound => Some("check the scene path in the LoadScene action or the project's initial_scene; paths are relative to the project folder and upper/lower case matters on the web".to_string()),
        FailureKind::Parse => match error {
            AssetLoadError::AssetLoaderError(e) => e.error().downcast_ref::<RonLoadError>().and_then(scene_hint),
            _ => None,
        },
        _ => None,
    };
    entry
}

/// The scene-keyed removed-field hint of a RON parse error (`None` for any other error).
pub fn scene_hint(error: &RonLoadError) -> Option<String> {
    match error {
        RonLoadError::Ron(spanned) => match &spanned.code {
            ron::Error::NoSuchStructField { found, outer, .. } => removed_field_hint("scene", found, outer.as_deref()),
            _ => None,
        },
        RonLoadError::Io(_) => None,
    }
}

/// The entry for a sibling file that had not settled when the settle timeout hit.
pub fn still_loading_entry(what: &'static str, field: &'static str, asset_path: &str) -> LoadFailureEntry {
    LoadFailureEntry {
        what,
        field,
        path: designer_path(asset_path),
        kind: FailureKind::StillLoading,
        line_col: None,
        message: STILL_LOADING_TEXT.to_string(),
        hint: None,
    }
}

/// What a catalog check does after looking at every pending file this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settle {
    /// Nothing failed (yet): carry on with the normal load, or keep waiting.
    NoFailure,
    /// A file failed but others are still loading and the timeout has not passed: look again next frame.
    Wait,
    /// Report now: everything settled, or the timeout passed.
    Report,
}

/// The settle rule: once a file has failed, report when every pending file has settled, or `SETTLE_SECS` after the first
/// failure (listing the unsettled as "still loading"). `since_first_failure` is `None` on the frame the first failure is seen.
pub fn settle_decision(failed: usize, still_pending: usize, since_first_failure: Option<f32>) -> Settle {
    if failed == 0 {
        return Settle::NoFailure;
    }
    if still_pending == 0 || since_first_failure.is_some_and(|s| s >= SETTLE_SECS) {
        Settle::Report
    } else {
        Settle::Wait
    }
}

/// How one pending catalog file stands this frame.
#[derive(Clone, Debug)]
pub enum FileState {
    Loaded,
    Failed(Arc<AssetLoadError>),
    Pending,
}

/// One file `check_project_loaded` waits for. `what` and `field` label it; they must match the `.project.ron` field that
/// named it (a test fixture per field checks that).
#[derive(Clone, Debug)]
pub struct FileCheck {
    pub what: &'static str,
    pub field: &'static str,
    pub id: UntypedAssetId,
    pub state: FileState,
}

#[derive(Debug)]
pub enum PassOutcome {
    /// Every file loaded: go on to Phase 3.
    Proceed,
    /// Something is still loading (or a failure is waiting out the settle time): look again next frame.
    Wait,
    /// Enter `LoadFailed` with these entries.
    Report(Vec<LoadFailureEntry>),
}

/// One Phase-2 pass over the pending files. `first_failure_at` is the clock reading when the first failure was seen
/// (kept by the caller between frames); `now` the current reading. Entries (paths, classification, "still loading") are
/// built only when the result is `Report`, not on the frames spent waiting. Resets `first_failure_at` when it reports.
pub fn evaluate_pass(
    files: &[FileCheck],
    first_failure_at: &mut Option<Duration>,
    now: Duration,
    path_of: &dyn Fn(UntypedAssetId) -> String,
    ctx: &ProjectContext,
) -> PassOutcome {
    let failed = files.iter().filter(|f| matches!(f.state, FileState::Failed(_))).count();
    let pending = files.iter().filter(|f| matches!(f.state, FileState::Pending)).count();
    let since_first = first_failure_at.map(|t| now.saturating_sub(t).as_secs_f32());
    match settle_decision(failed, pending, since_first) {
        Settle::NoFailure => {
            if pending > 0 { PassOutcome::Wait } else { PassOutcome::Proceed }
        }
        Settle::Wait => {
            first_failure_at.get_or_insert(now);
            PassOutcome::Wait
        }
        Settle::Report => {
            *first_failure_at = None;
            let mut entries = Vec::new();
            let mut unsettled = Vec::new();
            for f in files {
                match &f.state {
                    FileState::Loaded => {}
                    FileState::Failed(e) => {
                        entries.push(classify_failure(f.what, f.field, &path_of(f.id), e, ctx));
                    }
                    FileState::Pending => unsettled.push(still_loading_entry(f.what, f.field, &path_of(f.id))),
                }
            }
            entries.extend(unsettled);
            PassOutcome::Report(entries)
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------------------------------------------

/// `s` with every non-ASCII or control character replaced by `?`: the engine's default font draws other characters as an
/// empty box. Panel only; the log keeps the original.
pub fn ascii_only(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '?' }).collect()
}

/// `ascii_only(s)`, cut at `max` characters with a trailing "...".
pub fn panel_text(s: &str, max: usize) -> String {
    let clean = ascii_only(s);
    if clean.len() <= max {
        clean
    } else {
        format!("{}...", &clean[..max])
    }
}

impl LoadFailureEntry {
    /// The "line N, col M: msg" / "file not found" / ... line (raw, un-truncated).
    pub fn detail_line(&self) -> String {
        match (self.kind, self.line_col) {
            (FailureKind::Parse, Some((line, col))) => format!("line {}, col {}: {}", line, col, self.message),
            (FailureKind::Download, _) => format!("could not be downloaded ({})", self.message),
            _ => self.message.clone(),
        }
    }

    /// A few words for the short panel lines (entries beyond the first three).
    pub fn short_reason(&self) -> String {
        match (self.kind, self.line_col) {
            (FailureKind::Parse, Some((line, col))) => format!("line {}, col {}", line, col),
            (FailureKind::NotFound, _) => "file not found".to_string(),
            (FailureKind::Download, _) => "download failed".to_string(),
            (FailureKind::StillLoading, _) => "still loading".to_string(),
            _ => "error".to_string(),
        }
    }

    /// One log line with everything (un-truncated, ASCII punctuation).
    pub fn log_text(&self) -> String {
        let mut s = format!("{} failed to load: {}", self.what, self.path);
        if !self.field.is_empty() {
            s.push_str(&format!(" (named by {})", self.field));
        }
        s.push_str(&format!(" - {}", self.detail_line()));
        if let Some(h) = &self.hint {
            s.push_str(&format!(" - {}", h));
        }
        s
    }
}

impl LoadFailure {
    /// All entries as one string (for `DebugState.load_error` and the log), full text.
    pub fn log_text(&self) -> String {
        self.entries.iter().map(|e| e.log_text()).collect::<Vec<_>>().join("; ")
    }
}

/// Which text style a panel line uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelLineKind {
    Title,
    Instruction,
    Path,
    Detail,
    Hint,
    Footer,
}

/// The panel's lines, ASCII only, in order. Pure so a test can read every line without a UI.
pub fn panel_lines(failure: &LoadFailure) -> Vec<(PanelLineKind, String)> {
    // A failed `LoadScene` while a game was running is not a startup failure: its entries are all `scene`.
    let title = if !failure.entries.is_empty() && failure.entries.iter().all(|e| e.what == "scene") {
        "A scene could not be loaded, so the game stopped"
    } else {
        "The game cannot start: a project file is missing or has an error"
    };
    let mut lines = vec![
        (PanelLineKind::Title, title.to_string()),
        (PanelLineKind::Instruction, "Fix the file, save it, then reload this page.".to_string()),
        (PanelLineKind::Instruction, "(If the error stays after your fix, do a hard reload.)".to_string()),
    ];
    for (i, e) in failure.entries.iter().enumerate() {
        if i < PANEL_FULL_ENTRIES {
            lines.push((PanelLineKind::Path, panel_text(&e.path, PANEL_MESSAGE_MAX_CHARS)));
            if !e.field.is_empty() && e.kind != FailureKind::StillLoading {
                lines.push((PanelLineKind::Detail, format!("named by {}", panel_text(e.field, 60))));
            }
            lines.push((PanelLineKind::Detail, panel_text(&e.detail_line(), PANEL_MESSAGE_MAX_CHARS)));
            if let Some(h) = &e.hint {
                lines.push((PanelLineKind::Hint, panel_text(h, PANEL_HINT_MAX_CHARS)));
            }
        } else if i < PANEL_FULL_ENTRIES + PANEL_SHORT_ENTRIES {
            let short = format!("{} ({})", e.path, e.short_reason());
            lines.push((PanelLineKind::Path, panel_text(&short, PANEL_MESSAGE_MAX_CHARS)));
        }
    }
    let shown = PANEL_FULL_ENTRIES + PANEL_SHORT_ENTRIES;
    if failure.entries.len() > shown {
        lines.push((
            PanelLineKind::Detail,
            format!("+{} more, see the browser console", failure.entries.len() - shown),
        ));
    }
    if !failure.project.dir.is_empty() {
        lines.push((
            PanelLineKind::Footer,
            format!("Optional: ironhold validate {} checks every file at once.", panel_text(&failure.project.dir, 120)),
        ));
    }
    lines
}

// ---------------------------------------------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------------------------------------------

/// The only way into `AppState::LoadFailed`: logs each entry once, stores the failure, writes `DebugState.load_error` and
/// sets the next state. Idempotent: a call while the app is already in `LoadFailed`, or while that transition is pending
/// (the same frame), changes nothing.
pub fn report_load_failure(
    commands: &mut Commands,
    next_state: &mut NextState<AppState>,
    state: &State<AppState>,
    debug: &mut crate::DebugState,
    failure: LoadFailure,
) {
    if *state.get() == AppState::LoadFailed
        || matches!(*next_state, NextState::Pending(AppState::LoadFailed))
        || failure.entries.is_empty()
    {
        return;
    }
    for e in &failure.entries {
        error!("{}", e.log_text());
    }
    debug.load_error = failure.log_text();
    commands.insert_resource(failure);
    next_state.set(AppState::LoadFailed);
}

const PANEL_BG: Color = Color::srgb(0.10, 0.03, 0.03);
const PANEL_TEXT: Color = Color::srgb(0.95, 0.92, 0.90);
const PANEL_TITLE: Color = Color::srgb(1.0, 0.55, 0.45);
const PANEL_PATH: Color = Color::srgb(0.60, 0.80, 1.0);
const PANEL_HINT: Color = Color::srgb(0.95, 0.85, 0.45);
const PANEL_FONT_SIZE: f32 = 16.0;

/// `OnEnter(AppState::LoadFailed)`: the full-screen error panel. Engine defaults only (built-in font, fixed colours,
/// percent sizes, no project data), opaque so it covers whatever the overlay camera draws over. A catalog failure happens
/// after the project's `UiScale` is applied, so the font size is divided by it to stay about 16 px on screen.
pub fn spawn_load_failure_panel(
    mut commands: Commands,
    failure: Option<Res<LoadFailure>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
) {
    let Some(failure) = failure else { return; };
    let scale = ui_scale.map(|s| s.0).filter(|s| *s > 0.0).unwrap_or(1.0);
    let font_size = PANEL_FONT_SIZE / scale;
    commands
        .spawn((
            Name::new("LoadFailurePanel"),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                // Top-aligned, not centred: if the text is ever taller than the screen only the bottom is cut, never the
                // title and the fix-and-reload line.
                justify_content: JustifyContent::FlexStart,
                align_items: AlignItems::Center,
                padding: UiRect::top(Val::Vh(4.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            GlobalZIndex(i32::MAX - 1),
            // Swallow clicks: Node's FocusPolicy defaults to Pass, and without an Interaction the Block is never evaluated (see the overlay backdrop in `scene_loader.rs`).
            bevy::ui::FocusPolicy::Block,
            Interaction::default(),
            DespawnOnExit(AppState::LoadFailed),
        ))
        .with_children(|root| {
            root.spawn((
                Name::new("LoadFailureText"),
                Node {
                    width: Val::Percent(90.0),
                    flex_direction: FlexDirection::Column,
                    // Viewport units, not percent: a percent margin or gap is resolved against the parent's width and was
                    // left out of this column's auto height, so the column came out shorter than its content and its own
                    // `overflow: clip` hid the last line (the footer). No clip and no max height here: the root clips.
                    row_gap: Val::Vh(1.2),
                    ..default()
                },
            ))
            .with_children(|col| {
                for (kind, text) in panel_lines(&failure) {
                    let color = match kind {
                        PanelLineKind::Title => PANEL_TITLE,
                        PanelLineKind::Path => PANEL_PATH,
                        PanelLineKind::Hint => PANEL_HINT,
                        _ => PANEL_TEXT,
                    };
                    // A path has no spaces to wrap at: break it by character; prose wraps at words.
                    let linebreak = if kind == PanelLineKind::Path { LineBreak::AnyCharacter } else { LineBreak::WordOrCharacter };
                    // A gap above each entry's path line (and the footer) so entries do not run together.
                    let top = if matches!(kind, PanelLineKind::Path | PanelLineKind::Footer) { Val::Vh(3.0) } else { Val::Px(0.0) };
                    col.spawn((
                        Text::new(text),
                        TextFont { font_size, ..default() },
                        TextColor(color),
                        TextLayout::new_with_linebreak(linebreak),
                        Node { margin: UiRect::top(top), ..default() },
                    ));
                }
            });
        });
}

/// `OnExit(AppState::LoadFailed)`: the failure list belongs to the screen (a later retry would leave the state).
pub fn clear_load_failure(mut commands: Commands, mut debug: ResMut<crate::DebugState>) {
    commands.remove_resource::<LoadFailure>();
    debug.load_error.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn ctx() -> ProjectContext {
        ProjectContext::new("projects/demo", "projects/demo/demo.project.ron")
    }

    fn id(n: u128) -> UntypedAssetId {
        UntypedAssetId::Uuid { type_id: std::any::TypeId::of::<u8>(), uuid: bevy::asset::uuid::Uuid::from_u128(n) }
    }

    fn not_found() -> FileState {
        FileState::Failed(Arc::new(AssetLoadError::AssetReaderError(AssetReaderError::NotFound(PathBuf::from("x")))))
    }

    fn file(what: &'static str, field: &'static str, n: u128, state: FileState) -> FileCheck {
        FileCheck { what, field, id: id(n), state }
    }

    fn path_of(i: UntypedAssetId) -> String {
        format!("projects/demo/{:?}.ron", i).chars().filter(|c| !c.is_whitespace()).collect::<String>()
    }

    #[test]
    fn hint_table_is_ascii_complete_and_points_at_docs() {
        for case in [
            HintCase::RulesFieldInProjectFile,
            HintCase::RulesBodyInStateMachine,
            HintCase::NotFoundCatalog,
            HintCase::NotFoundProject,
            HintCase::Download,
            HintCase::SplitPartyMovedToScene,
            HintCase::SplitPartyOnScene,
            HintCase::PlayerIndexMovedToSeat,
            HintCase::OwnerPlayerRenamedToSeat,
            HintCase::PrefabInputsMovedToSeatInputs,
            HintCase::SeatControlsBelongsToPrefab,
            HintCase::SeatGamepadIndexRenamed,
            HintCase::SeatTargetRangeMovedToPrefab,
            HintCase::JoinPrefabKeysMovedToSeats,
            HintCase::SeatLeftRightRemoved,
            HintCase::SeatStrafeMouseButtonRemoved,
            HintCase::SeatLookRenamedToCamera,
            HintCase::SeatGamepadDeadzoneSplit,
        ] {
            let h = HINTS.iter().find(|h| h.case == case).expect("every case has an entry");
            assert!(h.text.is_ascii(), "hint text must be ASCII: {}", h.text);
            assert!(h.docs.is_ascii() && h.docs.starts_with("docs/"), "hint needs an ASCII docs pointer: {}", h.docs);
            let full = hint_for(case, "stats_path", &ctx());
            assert!(full.ends_with(&format!("(see {})", h.docs)), "the docs pointer is appended: {full}");
            assert_eq!(panel_text(&full, PANEL_HINT_MAX_CHARS), full, "the panel must show the whole hint, docs pointer included");
            assert!(!full.contains("\u{7b}"), "every placeholder is replaced: {full}");
        }
        // The pointers name headings that exist.
        assert!(hint_for(HintCase::Download, "", &ctx()).contains("The error screen"));
        assert!(!hint_for(HintCase::Download, "", &ctx()).contains("section 7"));
    }

    /// Parses `text` as `T` the way the engine does (`implicit_some`) and returns the error's `(found, outer)` pair.
    fn no_such_field<T: serde::de::DeserializeOwned>(text: &str) -> (String, Option<String>) {
        let err = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str::<T>(text)
            .err()
            .unwrap_or_else(|| panic!("`{text}` should not parse"));
        match err.code {
            ron::Error::NoSuchStructField { found, outer, .. } => (found, outer),
            other => panic!("expected an unknown field, got {other:?}"),
        }
    }

    /// One test per `outer`: real RON for each removed seat field, parsed by the real type, must report the `outer` the table keys on and get the hint.
    #[test]
    fn each_removed_seat_field_gets_its_hint_from_the_real_parse_error() {
        use crate::schema::{actions::Action, catalog::PrefabCatalog};
        let cases: Vec<(&str, (String, Option<String>), &str)> = vec![
            (
                "PrefabDef",
                no_such_field::<PrefabCatalog>("(schema_version: 1, prefabs: {\"p\": (kind: Actor, player_index: 1)})"),
                "player_index was removed: write seat:",
            ),
            (
                "ActionBarDef",
                no_such_field::<crate::schema::scene_v2::ActionBarDef>("(id: \"bar\", owner_player: 1)"),
                "owner_player was renamed seat:",
            ),
            (
                "CameraShake",
                no_such_field::<Action>("CameraShake(duration_secs: 0.4, intensity: 0.1, owner_player: 1)"),
                "owner_player was renamed seat:",
            ),
            (
                "SetCameraMode",
                no_such_field::<Action>("SetCameraMode(mode: \"x\", owner_player: 1)"),
                "owner_player was renamed seat:",
            ),
        ];
        for (outer, (found, reported_outer), text) in cases {
            assert_eq!(reported_outer.as_deref(), Some(outer), "RON reports this outer for {found}");
            // Any file kind gets the hint: the same `Action` sits in five kinds of file.
            for kind in ["", "prefab_catalog", "state_machine_path", "items_path", "scene"] {
                let hint = removed_field_hint(kind, &found, Some(outer)).unwrap_or_else(|| panic!("no hint for {found} in {outer} ({kind})"));
                assert!(hint.contains(text) && hint.is_ascii() && hint.contains("\"p1\""), "{hint}");
            }
        }
    }

    #[test]
    fn the_seat_hint_does_not_fire_on_another_struct_or_field() {
        assert!(removed_field_hint("scene", "player_index", Some("GameSceneV2")).is_none());
        assert!(removed_field_hint("prefab_catalog", "player_index", Some("PrefabComponents")).is_none());
        assert!(removed_field_hint("prefab_catalog", "player_index", None).is_none());
        assert!(removed_field_hint("scene", "owner_player", Some("SceneEntityDef")).is_none());
        assert!(removed_field_hint("scene", "owner_player", Some("PrefabDef")).is_none(), "player_index lives on PrefabDef, owner_player does not");
        assert!(removed_field_hint("scene", "player_index", Some("ActionBarDef")).is_none());
    }

    /// The seat hints are keyed on `(found, outer)` in any file kind, so no pair may appear twice. `PrefabComponents` is also the `outer` of the split/party hint:
    /// the two never clash because their `found` fields differ (a test pins that `split` on `PrefabComponents` still gets its own hint).
    #[test]
    fn the_seat_hint_keys_are_unique() {
        for (i, (found, outer, _)) in SEAT_HINTS.iter().enumerate() {
            for (found2, outer2, _) in &SEAT_HINTS[i + 1..] {
                assert!(outer != outer2 || found != found2, "({found}, {outer}) is listed twice");
            }
            assert!(!matches!(*found, "split" | "party"), "({found}, {outer}) steals a split/party key");
        }
        // The split/party hints on the same struct still match after the `inputs` row was added.
        assert!(removed_field_hint("prefab_catalog", "split", Some("PrefabComponents")).unwrap().contains("split / party moved to the scene"));
        assert!(removed_field_hint("prefab_catalog", "inputs", Some("PrefabComponents")).unwrap().contains("seat_inputs"));
    }

    /// Real RON, parsed by the real types: each removed input field reports the `outer` the table keys on and gets its own hint.
    #[test]
    fn the_removed_input_fields_get_their_hints_from_the_real_parse_error() {
        use crate::schema::{catalog::PrefabCatalog, ProjectConfig};
        let cases: Vec<(String, Option<String>, &str)> = {
            let (f1, o1) = no_such_field::<PrefabCatalog>("(schema_version: 1, prefabs: {\"p\": (kind: Actor, components: (tags: [\"player\"], inputs: (forward: \"KeyW\")))})");
            let p = |field: &str| no_such_field::<ProjectConfig>(&format!("(schema_version: 1, initial_scene: \"s\", seat_inputs: [(seat: \"p1\", {field})])"));
            let (f2, o2) = p("controls: FirstPerson");
            let (f3, o3) = p("gamepad_index: 0");
            let (f4, o4) = p("target_range: 20.0");
            let (f5, o5) = no_such_field::<crate::schema::GameSceneV2>("(schema_version: 2, join_prefab_keys: [None, \"hero\"])");
            let (f6, o6) = p("left: \"KeyA\"");
            let (f7, o7) = p("right: \"KeyD\"");
            let (f8, o8) = p("strafe_mouse_button: None");
            let (f9, o9) = p("look_left: \"KeyZ\"");
            let (f10, o10) = p("look_down: \"KeyV\"");
            let (f11, o11) = p("gamepad_deadzone: 0.2");
            vec![
                (f1, o1, "keys and controller now live in the project's seat_inputs"),
                (f2, o2, "write components.controls on the prefab"),
                (f3, o3, "renamed gamepad:, counted from 1"),
                (f4, o4, "components.target_range"),
                (f5, o5, "join_prefab_keys moved to seats:"),
                (f6, o6, "turn_left/turn_right (Q/E by default)"),
                (f7, o7, "turn_left/turn_right (Q/E by default)"),
                (f8, o8, "A/D) always strafe"),
                (f9, o9, "renamed to camera_left, camera_right"),
                (f10, o10, "renamed to camera_left, camera_right"),
                (f11, o11, "split into left_stick_deadzone"),
            ]
        };
        for (found, outer, text) in cases {
            for kind in ["", "prefab_catalog", "scene", "state_machine_path"] {
                let hint = removed_field_hint(kind, &found, outer.as_deref()).unwrap_or_else(|| panic!("no hint for {found} in {outer:?} ({kind})"));
                assert!(hint.contains(text) && hint.is_ascii(), "{hint}");
            }
        }
    }

    #[test]
    fn settle_rule() {
        assert_eq!(settle_decision(0, 2, None), Settle::NoFailure);
        assert_eq!(settle_decision(1, 0, None), Settle::Report);
        assert_eq!(settle_decision(1, 1, Some(0.5)), Settle::Wait);
        assert_eq!(settle_decision(1, 1, Some(SETTLE_SECS)), Settle::Report);
    }

    #[test]
    fn a_failure_with_a_never_settling_sibling_reports_after_the_timeout_listing_it_as_still_loading() {
        let files = [
            file("state machine", "state_machine_path", 1, not_found()),
            file("asset catalog", "asset_catalog", 2, FileState::Pending),
            file("prefab catalog", "prefab_catalog", 3, FileState::Loaded),
        ];
        let mut first = None;
        let t0 = Duration::from_secs(10);
        // The first pass sees the failure and waits; it remembers when.
        assert!(matches!(evaluate_pass(&files, &mut first, t0, &path_of, &ctx()), PassOutcome::Wait));
        assert_eq!(first, Some(t0), "the first failure's time is kept");
        // Still inside the settle time: keeps waiting and keeps the original time.
        let mid = t0 + Duration::from_secs_f32(SETTLE_SECS - 0.5);
        assert!(matches!(evaluate_pass(&files, &mut first, mid, &path_of, &ctx()), PassOutcome::Wait));
        assert_eq!(first, Some(t0));
        // Past the settle time: reports the failure and the sibling, and resets the clock.
        let late = t0 + Duration::from_secs_f32(SETTLE_SECS);
        let PassOutcome::Report(entries) = evaluate_pass(&files, &mut first, late, &path_of, &ctx()) else {
            panic!("must report after the settle time");
        };
        assert_eq!(entries.len(), 2, "the failure and the unsettled sibling (the loaded one is not listed)");
        assert_eq!(entries[0].kind, FailureKind::NotFound);
        assert_eq!(entries[0].field, "state_machine_path");
        assert_eq!(entries[1].kind, FailureKind::StillLoading);
        assert_eq!(entries[1].field, "asset_catalog");
        assert_eq!(entries[1].message, STILL_LOADING_TEXT);
        assert_eq!(first, None, "the timer is reset when it reports");
    }

    #[test]
    fn everything_settled_reports_at_once_and_all_loaded_proceeds() {
        let mut first = None;
        let now = Duration::from_secs(1);
        let both = [file("a", "asset_catalog", 1, not_found()), file("b", "prefab_catalog", 2, not_found())];
        let PassOutcome::Report(entries) = evaluate_pass(&both, &mut first, now, &path_of, &ctx()) else { panic!() };
        assert_eq!(entries.len(), 2);
        let ok = [file("a", "asset_catalog", 1, FileState::Loaded)];
        assert!(matches!(evaluate_pass(&ok, &mut first, now, &path_of, &ctx()), PassOutcome::Proceed));
        let waiting = [file("a", "asset_catalog", 1, FileState::Pending)];
        assert!(matches!(evaluate_pass(&waiting, &mut first, now, &path_of, &ctx()), PassOutcome::Wait));
        assert_eq!(first, None, "no failure, no timer");
    }

    #[test]
    fn reader_errors_keep_their_real_text() {
        let http = classify_reader_error(&AssetReaderError::HttpError(500), "asset_catalog", &ctx());
        assert_eq!(http.kind, FailureKind::Download);
        assert_eq!(http.message, "500");
        let io = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied by test");
        let c = classify_reader_error(&AssetReaderError::Io(Arc::new(io)), "asset_catalog", &ctx());
        assert!(c.message.contains("denied by test"), "the real io error text is kept: {}", c.message);
        if cfg!(target_arch = "wasm32") {
            assert_eq!(c.kind, FailureKind::Download);
            assert!(c.hint.is_some());
        } else {
            assert_eq!(c.kind, FailureKind::Other);
            assert!(c.message.starts_with("could not be read ("), "{}", c.message);
            assert!(c.hint.is_none(), "no 'check your connection' on native");
        }
        let ron_io = classify_ron_error(&RonLoadError::Io(std::io::Error::other("disk gone")), "stats_path", &ctx());
        assert_eq!(ron_io.kind, FailureKind::Other);
        assert!(ron_io.message.contains("disk gone"), "{}", ron_io.message);
        assert!(ron_io.hint.is_none());
    }

    #[test]
    fn the_rules_hint_depends_on_the_file_kind() {
        let found = |name: &str| {
            RonLoadError::Ron(ron::error::SpannedError {
                code: ron::Error::NoSuchStructField { expected: &["a"], found: name.to_string(), outer: None },
                span: ron::error::Span {
                    start: ron::error::Position { line: 4, col: 5 },
                    end: ron::error::Position { line: 4, col: 5 },
                },
            })
        };
        let in_project = |name: &str| classify_ron_error(&found(name), "", &ctx()).hint;
        let in_machine = |name: &str| classify_ron_error(&found(name), "state_machine_path", &ctx()).hint;
        assert!(in_project("rules_path").unwrap().contains("state_machine_path at a state_machine.ron"));
        assert!(in_project("rules").unwrap().contains("rules_path / rules were removed"));
        assert!(in_machine("rules").unwrap().contains("global_on"));
        assert!(in_machine("rules_path").is_none(), "rules_path is a project-file field, not a state-machine one");
        assert!(in_project("other").is_none());
        assert!(classify_ron_error(&found("rules"), "asset_catalog", &ctx()).hint.is_none());
        let c = classify_ron_error(&found("rules_path"), "", &ctx());
        assert_eq!(c.line_col, Some((4, 5)));
    }

    #[test]
    fn the_removed_field_hint_needs_all_three_keys() {
        let hint = removed_field_hint("prefab_catalog", "split", Some("PrefabComponents")).expect("sibling placement");
        assert!(hint.contains("split / party moved to the scene: write screen_layout:"), "{hint}");
        assert!(hint.contains("(see docs/20_data_formats.md, Removed: split/party on the player prefab)"), "{hint}");
        assert!(hint.ends_with("search prefabs.ron for split: and party:"), "{hint}");
        assert!(hint.is_ascii(), "the hint is ASCII: {hint}");
        assert_eq!(removed_field_hint("prefab_catalog", "party", Some("CameraConfig")).as_deref(), Some(hint.as_str()), "one text for both fields and both structs");
        // Each key on its own is not enough.
        assert!(removed_field_hint("", "split", Some("PrefabComponents")).is_none(), "wrong file kind (project file)");
        assert!(removed_field_hint("scene", "split", Some("PrefabComponents")).is_none(), "a prefab struct in a scene file");
        assert!(removed_field_hint("prefab_catalog", "split", Some("GameSceneV2")).is_none(), "a scene struct in a prefab file");
        // The scene hint: file kind scene, found split/party, outer GameSceneV2 (only `validate` passes "scene").
        let scene = removed_field_hint("scene", "split", Some("GameSceneV2")).expect("scene-level split");
        assert!(scene.contains("write screen_layout:") && scene.contains("Camera layout (screen_layout)") && scene.is_ascii(), "{scene}");
        assert_eq!(removed_field_hint("scene", "party", Some("GameSceneV2")).as_deref(), Some(scene.as_str()));
        assert!(removed_field_hint("scene", "splitt", Some("GameSceneV2")).is_none());
        assert!(removed_field_hint("scene", "split", Some("CameraConfig")).is_none(), "a camera_modes entry inside a scene gets no scene hint");
        assert!(removed_field_hint("state_machine_path", "split", Some("PrefabComponents")).is_none(), "wrong file kind (state machine)");
        assert!(removed_field_hint("prefab_catalog", "splitt", Some("PrefabComponents")).is_none(), "wrong field");
        assert!(removed_field_hint("prefab_catalog", "rules", Some("PrefabComponents")).is_none(), "wrong field");
        assert!(removed_field_hint("prefab_catalog", "split", Some("PrefabDef")).is_none(), "another prefab struct that gains a same-named field");
        assert!(removed_field_hint("prefab_catalog", "split", Some("MovementConfig")).is_none(), "another prefab struct");
        assert!(removed_field_hint("prefab_catalog", "split", None).is_none(), "no struct reported");
    }

    #[test]
    fn the_error_screen_classifier_uses_the_shared_removed_field_hint() {
        let found = |name: &str, outer: Option<&str>| {
            RonLoadError::Ron(ron::error::SpannedError {
                code: ron::Error::NoSuchStructField { expected: &["a"], found: name.to_string(), outer: outer.map(str::to_string) },
                span: ron::error::Span {
                    start: ron::error::Position { line: 9, col: 17 },
                    end: ron::error::Position { line: 9, col: 17 },
                },
            })
        };
        let c = classify_ron_error(&found("split", Some("PrefabComponents")), "prefab_catalog", &ctx());
        assert_eq!(c.hint, removed_field_hint("prefab_catalog", "split", Some("PrefabComponents")));
        assert_eq!(c.line_col, Some((9, 17)));
        assert!(classify_ron_error(&found("split", Some("PrefabComponents")), "asset_catalog", &ctx()).hint.is_none());
        assert!(classify_ron_error(&found("split", Some("PrefabDef")), "prefab_catalog", &ctx()).hint.is_none());
    }

    #[test]
    fn a_missing_project_file_names_the_expected_file_name() {
        let ctx = ProjectContext::new("projects/demo", "projects/demo/demo.project.ron");
        assert_eq!(ctx.file, "demo.project.ron");
        assert_eq!(ctx.dir, "assets/projects/demo");
        let e = classify_failure(
            "project file",
            "",
            "projects/demo/demo.project.ron",
            &AssetLoadError::AssetReaderError(AssetReaderError::NotFound(PathBuf::from("x"))),
            &ctx,
        );
        let hint = e.hint.unwrap();
        assert!(hint.contains("the file name demo.project.ron must match the ?project= name"), "{hint}");
        // An unknown project (no root, no file) never prints "in .project.ron" or a bare name.
        let unknown = ProjectContext::new("", "");
        let c = hint_for(HintCase::NotFoundCatalog, "stats_path", &unknown);
        assert!(c.contains("check stats_path in the .project.ron file"), "{c}");
        assert!(unknown.dir.is_empty());
    }

    #[test]
    fn the_footer_names_the_project_folder_not_the_failing_files_folder() {
        let entry = |path: &str| LoadFailureEntry {
            what: "state machine",
            field: "state_machine_path",
            path: path.to_string(),
            kind: FailureKind::NotFound,
            line_col: None,
            message: "file not found".to_string(),
            hint: None,
        };
        let failure = LoadFailure {
            entries: vec![entry("assets/projects/demo/logic/state_machine.ron")],
            project: ProjectContext::new("projects/demo", "projects/demo/demo.project.ron"),
        };
        let footer: Vec<String> = panel_lines(&failure)
            .into_iter()
            .filter(|(k, _)| *k == PanelLineKind::Footer)
            .map(|(_, t)| t)
            .collect();
        assert_eq!(footer, vec!["Optional: ironhold validate assets/projects/demo checks every file at once."]);
        let unknown = LoadFailure { entries: vec![entry("x")], project: ProjectContext::default() };
        assert!(panel_lines(&unknown).iter().all(|(k, _)| *k != PanelLineKind::Footer), "no footer for an unknown folder");
    }

    #[test]
    fn panel_text_is_ascii_and_cut() {
        assert_eq!(ascii_only("a\u{2014}b\u{e9}"), "a?b?");
        let long = "x".repeat(500);
        let cut = panel_text(&long, PANEL_MESSAGE_MAX_CHARS);
        assert_eq!(cut.len(), PANEL_MESSAGE_MAX_CHARS + 3);
        assert!(cut.ends_with("..."));
    }

    #[test]
    fn designer_path_is_assets_prefixed() {
        assert_eq!(designer_path("projects/a/a.project.ron"), "assets/projects/a/a.project.ron");
        assert_eq!(designer_path("projects\\a\\b.ron"), "assets/projects/a/b.ron");
    }

    #[test]
    fn a_removed_scene_field_shows_the_scene_hint_on_the_error_screen_entry() {
        let err = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str::<crate::schema::GameSceneV2>("(schema_version: 2, name: \"x\", entities: [], ui: [], split: Shared)")
            .err()
            .expect("split on a scene does not parse");
        let hint = scene_hint(&RonLoadError::Ron(err)).expect("a scene hint for split:");
        assert!(hint.contains("split / party are not scene fields") && hint.is_ascii(), "{hint}");
        // An error that is not a removed field has no hint.
        let other = ron::Options::default().from_str::<crate::schema::GameSceneV2>("(").err().unwrap();
        assert!(scene_hint(&RonLoadError::Ron(other)).is_none());
    }

    #[test]
    fn a_scene_failure_has_its_own_title_and_a_startup_failure_keeps_the_old_one() {
        let scene = LoadFailure { entries: vec![still_loading_entry("scene", "", "projects/demo/scenes/a.scene.ron")], project: ctx() };
        let startup = LoadFailure { entries: vec![still_loading_entry("state machine", "state_machine_path", "p/x.ron")], project: ctx() };
        let title = |f: &LoadFailure| panel_lines(f).into_iter().find(|(k, _)| *k == PanelLineKind::Title).unwrap().1;
        assert_eq!(title(&scene), "A scene could not be loaded, so the game stopped");
        assert_eq!(title(&startup), "The game cannot start: a project file is missing or has an error");
    }
}

