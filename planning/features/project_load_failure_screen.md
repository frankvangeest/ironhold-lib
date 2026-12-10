# Feature: Fatal load-failure screen for the project file and its catalogs (S1b-0)

_Status: Draft revision 1 (design consult 2026-12-10: architect and UX reviewer; Frank accepted Decisions 1-3 the same day; awaiting plan-review)_
_Planned at: `31159b6` (2026-12-10)_
_Part of: `planning/features/player_seat_redesign_s1.md` (phase S1b-0, the prerequisite of S1b; Decision 17). Fixes the backlog Bug "A stale `rules_path:` ... hangs the loading screen forever"._

## What

When a file that the project names fails to load, the game stops on one engine-built error screen that says which file failed, where (line and column) and what the parser said, instead of showing a black canvas forever (project file) or running with a silently empty catalog (state machine, asset catalog, prefab catalog, stats, items, model fixes). A field that is absent is fine; a field that is **configured and fails to load is fatal**.

## Why

- Designers edit `.project.ron` and the catalogs by hand. Today a mistake the parser rejects (an unknown or removed field such as a leftover `rules_path:`) gives no signal in the browser: `play.html` hides its loading overlay at the engine's first frame, so the page is a black canvas; only the console has the error.
- A failed catalog runs the game degraded (no logic, no prefabs) with a flood of misleading follow-on warnings that point away from the one real cause.
- S1b changes the `.project.ron` shape (a new `seat_inputs:`), so a designer will hit parse errors in that file very soon.

## Decisions (Frank, 2026-12-10, accepted every recommendation)

1. **Scope: `.project.ron` plus the six project catalogs** (model fixes, state machine, asset catalog, prefab catalog, stats, items), all through one mechanism. Scene files (the start scene, `LoadScene`, mid-game loads), `.behavior.ron` and `.dialogue.ron` are a later item.
2. **Panel wording and docs follow the UX reviewer's rules** (ASCII only, designer-visible path, "line N, col M", the parser message word for word, a specific hint for known cases, "reload the page", docs/15 and docs/20 edits).
3. **Deferred items are logged** (see "Backlog items to log").

## Approach

**Primitive (architect, "A+").** Do not leave the app in a never-ending `LoadingProject`:

- `AppState::LoadFailed` (new variant, `schema/project.rs`): terminal, meaning "a required load failed". No code does an exhaustive `match` on `AppState` (only `==`, `!=`, `in_state`), so adding it is cheap; `DebugState.app_state` then reads `"LoadFailed"`, so the test harness and the page can tell a failure from a hang.
- `LoadFailure` resource (runtime-only, not schema, in `runtime/scene_manager/`): a list of entries `{ what: &'static str, path: String, line_col: Option<(u32, u32)>, message: String, hint: Option<String> }`. A phase can collect several failures (the catalogs load in parallel), and the panel lists up to about 3 plus "+N more, see the browser console".
- One helper, `report_load_failure(...)`: `error!()` the same text, push the entry, set `NextState(LoadFailed)`. It is the only way into the state (the later fail-loud policy only adds call sites).

**Where it hooks in.** `check_project_loaded` (`project_loader.rs`):

- Before `configs.get(&config_handle.0)`, read `asset_server.load_state(&config_handle.0)`; on `Failed`, call the helper (this is the hang fix).
- In Phase 2, the six `LoadState::Failed` arms (today: `error!` and proceed with an empty catalog) call the helper instead. Collect the failures of all pending handles in the same pass, and enter `LoadFailed` once all pending loads have either loaded or failed (so one typo in two files lists both). An **absent** field still means no handle and no failure.
- `ProjectConfig::validate()` errors (today `error!` and carry on) stay as they are in S1b-0 (logged as a follow-up).

**The panel.** An `OnEnter(AppState::LoadFailed)` system spawns a full-screen UI node on the persistent overlay camera that `setup()` already spawns before the config loads (`Camera2d`, order 1000). It uses only engine defaults (no project font, `ui_scale`, colours or catalogs: the project may be what failed) and Bevy's built-in default font, and wraps text in a box about 90 % of the screen width (long "expected one of ..." text last, so it can be cut). It is hardcoded engine UI on purpose and is not styleable; do not add a schema hook for it.

Panel text (ASCII only; an em-dash draws an empty box in the engine font):

```
The game cannot start: a project file has an error

<path as the designer sees it, e.g. assets/projects/<name>/<name>.project.ron>
line N, col M: <the ron message, word for word>
<hint, if known>

Fix the file, save it, then reload this page.
Optional: ironhold validate assets/projects/<name> checks every file at once.
```

- Path: the designer's folder path, not the asset-server URL.
- Hint for known cases (a small table in code): `rules_path` / `rules` -> "renamed to `state_machine_path`; see 'Removed: rules.ron' in docs/20_data_formats.md".
- No Retry button (the page has no hot reload; "reload the page", never "press F5").
- The `error!()` log carries the same text (Bevy UI text cannot be selected, and the console is searchable); its dashes are written as ASCII too.

**Exposure.** `DebugState` / `debug_state_json` gets `load_error` (a string, empty when none); the function is pure and already escapes JSON, so it is testable natively. `play.html` is not changed (one surface only); `test_web.py` can assert on it. No `schema/` RON change, no CLI change (`validate` already reports the same error; the panel's hint points to it).

**Determinism / WASM.** The sim never starts in `LoadFailed`; the panel is presentation. Everything stays in `ironhold_core` on Bevy UI, identical in both runners.

**Not changed.** Scenes, `.behavior.ron`, `.dialogue.ron`, `backend.rs`, retry policy, hot reload.

## Tasks

- [ ] Reproduce (done by static inspection at `31159b6`: `project_loader.rs` l.60 returns early and never reads `LoadState`); the headless test below must fail on the current code (mutation check).
- [ ] Check no shipped project relies on a configured catalog failing to load: `ironhold validate --strict` over every `assets/projects/*`, and a headless load of each (the existing project-loading tests).
- [ ] `AppState::LoadFailed`, `LoadFailure` resource, `report_load_failure`, the project-handle check and the six catalog arms, the `OnEnter` panel, the hint table, `DebugState.load_error`.
- [ ] Tests (headless, fixture projects): an unknown field in `.project.ron` -> `LoadFailed`, `LoadFailure` has the path, line/col and message, the panel `Text` contains the path, `check_project_loaded` stops running; one failing catalog (state machine) -> `LoadFailed` (was: empty and carry on); two failing files list both; an absent field and a valid project still reach `LoadingScene`/`InGame` (regression); `debug_state_json` carries `load_error`; panel text is ASCII.
- [ ] Docs: `docs/15_authoring_tools.md` (the "If you only have the web build" box at ~l.9-11, replacing "open the console", and a new section-7 entry "The game shows an error screen" quoting the panel text word for word, saying one typo disables the whole file); `docs/20_data_formats.md` ~4399-4404 ("shows only as a loading screen that never finishes") and one line in the `.project.ron` section and each catalog's section; grep `docs/` for "empty catalog", "proceeding without", "never finishes"; `docs/STATUS.md` if it keeps a diagnostics list; the `runtime/scene_manager/CLAUDE.md` loading notes; `docs/dev/` if a loading page exists.
- [ ] Backlog: move the Bug to Done; log the items below.
- [ ] Own `/ship-feature` run.

## Backlog items to log (Decision 3)

1. **One fail-loud policy for the rest**: scenes (start scene, `LoadScene`, mid-game, the Replace teardown timing), `.behavior.ron` (`entity_spawner.rs` ~l.590), `.dialogue.ron` (`dialogue.rs` ~l.139); each site a written "fatal or degrade" choice. Upgrades item 11 of the S1 follow-ups and the "no retry or timeout for a failed scene asset load" bug.
2. **Retry policy for transient fetch failures** (network error, 429/5xx retry; 404 and parse errors never), one generic system.
3. **Hot reload plus a Retry button** on the error screen (native first; pairs with `ironhold watch`).
4. **A dev-only warning banner or counter** for non-fatal problems that are console-only today (missing prefab keys, unknown key names).
5. **`ProjectConfig::validate()` errors become panel errors.**
6. A copyable DOM mirror of the error in `play.html`; the panel and `validate` printing one message format; a prebuilt `ironhold` download so the "validate" hint works for designers; drop the "optional catalog" wording in the docs.

## Open questions

None open (Decisions 1-3 answered). To confirm in the playtest: what the designer actually sees during the old hang (probably a blank canvas, not a spinner), so the docs describe the symptom right.

## Playtest (to fill at step 8)

Map each engine path to a project: break a copy of a shipped project's `.project.ron` (add `rules_path: "logic/rules.ron"`), break its `state_machine.ron`, and break two files at once; plus the normal projects load as before. Run from the feature worktree with `python serve.py`.

## Acceptance criteria

- Given a `.project.ron` that fails to parse, when the project loads, then the app enters `AppState::LoadFailed`, the panel shows the designer path, line, column and the parser message, and `DebugState.load_error` is set; the sim never starts.
- Given a configured catalog (state machine, asset, prefab, stats, items, model fixes) that fails to parse, then the same, and no catalog is silently replaced by an empty one.
- Given two failing files, then both are listed (up to 3, then "+N more").
- Given a field that is absent, then loading is unchanged.
- Given every shipped project under `assets/projects/`, then it still loads to `InGame` (no regression).
- The panel text is ASCII only and works with no project loaded.
