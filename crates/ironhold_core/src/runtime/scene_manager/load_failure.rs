//! The fatal load-failure screen (S1b-0): a file the project names that fails to load stops the game on one
//! engine-built error panel instead of a black canvas (project file) or a silently empty catalog.
//!
//! Everything here is runtime-only and deliberately not styleable: the panel uses engine defaults (built-in font,
//! fixed colours) so it works with no project loaded. `report_load_failure` is the only way into
//! `AppState::LoadFailed`. See `planning/features/project_load_failure_screen.md`.

use bevy::asset::{AssetLoadError, io::AssetReaderError};
use bevy::prelude::*;
use bevy::state::state_scoped::DespawnOnExit;
use bevy::ui::Overflow;

use crate::schema::AppState;
use crate::schema::ron_loader::RonLoadError;

/// How long after the first failure the loader keeps waiting for sibling files that are still loading. A web
/// fetch has no timeout, so waiting for every file could stall the panel forever.
pub const SETTLE_SECS: f32 = 2.0;

/// Most entries shown in full on the panel; the next few get one short path line each.
pub const PANEL_FULL_ENTRIES: usize = 3;
/// Most short path lines after the full entries; anything further is counted in "+N more".
pub const PANEL_SHORT_ENTRIES: usize = 3;
/// A message longer than this is cut with "..." on the panel only (the log keeps the full text).
pub const PANEL_MESSAGE_MAX_CHARS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    /// The file was read but RON rejected it; `line_col` is set.
    Parse,
    /// The file does not exist.
    NotFound,
    /// The file could not be fetched (network error, HTTP status).
    Download,
    /// Anything else (loader panic, missing loader, ...); `message` is the error text as is.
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
    /// download failure, or the error text for `Other`.
    pub message: String,
    pub hint: Option<String>,
}

/// Every file that failed in this load, set by `report_load_failure` just before entering `AppState::LoadFailed` and
/// removed when the state is left.
#[derive(Resource, Clone, Debug, Default)]
pub struct LoadFailure {
    pub entries: Vec<LoadFailureEntry>,
}

// ---------------------------------------------------------------------------------------------------------------
// Hints
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintCase {
    /// A parse error naming a field that was removed or renamed (`rules_path`, `rules`).
    RemovedRulesField,
    /// A catalog file that does not exist.
    NotFoundCatalog,
    /// The `.project.ron` itself does not exist.
    NotFoundProject,
    /// A fetch failed.
    Download,
}

pub struct Hint {
    pub case: HintCase,
    /// ASCII only (tested). `{field}` and `{name}` are replaced.
    pub text: &'static str,
    /// Where the designer reads more; appended to the panel hint.
    pub docs: &'static str,
}

/// The known hints, one const table keyed by case. Every entry points at a docs section and is ASCII (a test checks it).
pub const HINTS: &[Hint] = &[
    Hint {
        case: HintCase::RemovedRulesField,
        text: "rules_path was renamed to state_machine_path",
        docs: "docs/20_data_formats.md, Removed: rules.ron",
    },
    Hint {
        case: HintCase::NotFoundCatalog,
        text: "check {field} in {name}.project.ron; paths are relative to the project folder and upper/lower case matters on the web",
        docs: "docs/20_data_formats.md, .project.ron",
    },
    Hint {
        case: HintCase::NotFoundProject,
        text: "the folder name and the file name {name}.project.ron must match the ?project= name in the address",
        docs: "docs/15_authoring_tools.md, section 7",
    },
    Hint {
        case: HintCase::Download,
        text: "check your connection, then reload this page",
        docs: "docs/15_authoring_tools.md, section 7",
    },
];

fn hint_for(case: HintCase, field: &str, name: &str) -> String {
    let hint = HINTS.iter().find(|h| h.case == case).expect("every HintCase has a table entry");
    let text = hint.text.replace("{field}", field).replace("{name}", name);
    format!("{} (see {})", text, hint.docs)
}

// ---------------------------------------------------------------------------------------------------------------
// Classification
// ---------------------------------------------------------------------------------------------------------------

/// The project name of `path` for a hint: the file name without `.project.ron` (or without its extension for a
/// catalog), `""` when there is none.
fn project_name_of(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.strip_suffix(".project.ron")
        .or_else(|| file.rsplit_once('.').map(|(stem, _)| stem))
        .unwrap_or(file)
        .to_string()
}

/// The designer-visible path of an asset path: `"assets/"` + the path, forward slashes.
pub fn designer_path(asset_path: &str) -> String {
    format!("assets/{}", asset_path.replace('\\', "/").trim_start_matches('/'))
}

/// Builds the entry for one failed asset load. `asset_path` is the asset path without the `assets/` prefix;
/// `field` is empty for the project file. Pure: the only input is the asset server's error.
pub fn classify_failure(
    what: &'static str,
    field: &'static str,
    asset_path: &str,
    error: &AssetLoadError,
    project_name: &str,
) -> LoadFailureEntry {
    let path = designer_path(asset_path);
    let is_project_file = field.is_empty();
    // `project_name` is the project root folder (e.g. "projects/quick_scene"); its last segment is the project name.
    let name = if is_project_file {
        project_name_of(asset_path)
    } else {
        project_name.rsplit('/').next().unwrap_or(project_name).to_string()
    };
    let mut entry = LoadFailureEntry {
        what,
        field,
        path,
        kind: FailureKind::Other,
        line_col: None,
        message: error.to_string(),
        hint: None,
    };
    match error {
        AssetLoadError::AssetLoaderError(loader_error) => {
            match loader_error.error().downcast_ref::<RonLoadError>() {
                Some(RonLoadError::Ron(spanned)) => {
                    entry.kind = FailureKind::Parse;
                    entry.line_col = Some((spanned.span.start.line as u32, spanned.span.start.col as u32));
                    // `SpannedError`'s own `Display` prints "L:C: msg"; keep the code's text only.
                    entry.message = spanned.code.to_string();
                    if let ron::Error::NoSuchStructField { found, .. } = &spanned.code {
                        if found == "rules_path" || found == "rules" {
                            entry.hint = Some(hint_for(HintCase::RemovedRulesField, field, &name));
                        }
                    }
                }
                Some(RonLoadError::Io(io)) => {
                    entry.message = io.to_string();
                }
                None => {}
            }
        }
        AssetLoadError::AssetReaderError(AssetReaderError::NotFound(_)) => {
            entry.kind = FailureKind::NotFound;
            entry.message = "file not found".to_string();
            let case = if is_project_file { HintCase::NotFoundProject } else { HintCase::NotFoundCatalog };
            entry.hint = Some(hint_for(case, field, &name));
        }
        AssetLoadError::AssetReaderError(AssetReaderError::HttpError(status)) => {
            entry.kind = FailureKind::Download;
            entry.message = status.to_string();
            entry.hint = Some(hint_for(HintCase::Download, field, &name));
        }
        AssetLoadError::AssetReaderError(AssetReaderError::Io(_)) => {
            entry.kind = FailureKind::Download;
            entry.message = "network error".to_string();
            entry.hint = Some(hint_for(HintCase::Download, field, &name));
        }
        _ => {}
    }
    entry
}

/// The entry for a sibling file that had not settled when the settle timeout hit.
pub fn still_loading_entry(what: &'static str, field: &'static str, asset_path: &str) -> LoadFailureEntry {
    LoadFailureEntry {
        what,
        field,
        path: designer_path(asset_path),
        kind: FailureKind::StillLoading,
        line_col: None,
        message: "still loading".to_string(),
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
    let mut lines = vec![
        (PanelLineKind::Title, "The game cannot start: a project file is missing or has an error".to_string()),
        (PanelLineKind::Instruction, "Fix the file, save it, then reload this page.".to_string()),
        (PanelLineKind::Instruction, "(If the error stays after your fix, do a hard reload.)".to_string()),
    ];
    let mut project_dir = None;
    for (i, e) in failure.entries.iter().enumerate() {
        if project_dir.is_none() {
            project_dir = e.path.rsplit_once('/').map(|(dir, _)| dir.to_string());
        }
        if i < PANEL_FULL_ENTRIES {
            lines.push((PanelLineKind::Path, panel_text(&e.path, PANEL_MESSAGE_MAX_CHARS)));
            if !e.field.is_empty() {
                lines.push((PanelLineKind::Detail, format!("named by {}", panel_text(e.field, 60))));
            }
            lines.push((PanelLineKind::Detail, panel_text(&e.detail_line(), PANEL_MESSAGE_MAX_CHARS)));
            if let Some(h) = &e.hint {
                lines.push((PanelLineKind::Hint, panel_text(h, PANEL_MESSAGE_MAX_CHARS)));
            }
        } else if i < PANEL_FULL_ENTRIES + PANEL_SHORT_ENTRIES {
            lines.push((PanelLineKind::Path, panel_text(&e.path, PANEL_MESSAGE_MAX_CHARS)));
        }
    }
    let shown = PANEL_FULL_ENTRIES + PANEL_SHORT_ENTRIES;
    if failure.entries.len() > shown {
        lines.push((
            PanelLineKind::Detail,
            format!("+{} more, see the browser console", failure.entries.len() - shown),
        ));
    }
    if let Some(dir) = project_dir {
        lines.push((
            PanelLineKind::Footer,
            format!("Optional: ironhold validate {} checks every file at once.", panel_text(&dir, 120)),
        ));
    }
    lines
}

// ---------------------------------------------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------------------------------------------

/// The only way into `AppState::LoadFailed`: logs each entry once, stores them and sets the next state. Idempotent: a
/// second call while the transition is still pending (the same frame) changes nothing.
pub fn report_load_failure(
    commands: &mut Commands,
    next_state: &mut NextState<AppState>,
    entries: Vec<LoadFailureEntry>,
) {
    if matches!(*next_state, NextState::Pending(AppState::LoadFailed)) || entries.is_empty() {
        return;
    }
    for e in &entries {
        error!("{}", e.log_text());
    }
    commands.insert_resource(LoadFailure { entries });
    next_state.set(AppState::LoadFailed);
}

const PANEL_BG: Color = Color::srgb(0.10, 0.03, 0.03);
const PANEL_TEXT: Color = Color::srgb(0.95, 0.92, 0.90);
const PANEL_TITLE: Color = Color::srgb(1.0, 0.55, 0.45);
const PANEL_HINT: Color = Color::srgb(0.95, 0.85, 0.45);
const PANEL_FONT_SIZE: f32 = 16.0;

/// `OnEnter(AppState::LoadFailed)`: the full-screen error panel. Engine defaults only (built-in font, fixed colours,
/// percent sizes, no project data), opaque so it covers whatever the overlay camera draws over.
pub fn spawn_load_failure_panel(mut commands: Commands, failure: Option<Res<LoadFailure>>) {
    let Some(failure) = failure else { return; };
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
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(PANEL_BG),
            GlobalZIndex(i32::MAX - 1),
            DespawnOnExit(AppState::LoadFailed),
        ))
        .with_children(|root| {
            root.spawn((
                Name::new("LoadFailureText"),
                Node {
                    width: Val::Percent(90.0),
                    max_height: Val::Percent(96.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Percent(1.5),
                    overflow: Overflow::clip(),
                    ..default()
                },
            ))
            .with_children(|col| {
                for (kind, text) in panel_lines(&failure) {
                    let color = match kind {
                        PanelLineKind::Title => PANEL_TITLE,
                        PanelLineKind::Hint => PANEL_HINT,
                        _ => PANEL_TEXT,
                    };
                    // A path has no spaces to wrap at: break it by character; prose wraps at words.
                    let linebreak = if kind == PanelLineKind::Path { LineBreak::AnyCharacter } else { LineBreak::WordOrCharacter };
                    col.spawn((
                        Text::new(text),
                        TextFont { font_size: PANEL_FONT_SIZE, ..default() },
                        TextColor(color),
                        TextLayout::new_with_linebreak(linebreak),
                    ));
                }
            });
        });
}

/// `OnExit(AppState::LoadFailed)`: the failure list belongs to the screen (a later retry would leave the state).
pub fn clear_load_failure(mut commands: Commands) {
    commands.remove_resource::<LoadFailure>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_table_is_ascii_and_complete() {
        for case in [HintCase::RemovedRulesField, HintCase::NotFoundCatalog, HintCase::NotFoundProject, HintCase::Download] {
            let h = HINTS.iter().find(|h| h.case == case).expect("every case has an entry");
            assert!(h.text.is_ascii(), "hint text must be ASCII: {}", h.text);
            assert!(h.docs.is_ascii() && h.docs.starts_with("docs/"), "hint needs an ASCII docs pointer: {}", h.docs);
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
}
