# Feature: Fatal load-failure screen for the project file and its catalogs (S1b-0)

_Status: Ready (revision 2; plan-review round 1 applied; Frank accepted Decisions 1-4 on 2026-12-10)_
_Planned at: `31159b6` (2026-12-10)_
_Part of: `planning/features/player_seat_redesign_s1.md` (phase S1b-0, the prerequisite of S1b; Decision 17). Fixes the backlog Bug "A stale `rules_path:` ... hangs the loading screen forever"._

## What

When a file that the project names fails to load, the game stops on one engine-built error screen that says which file failed, where (line and column) and what the parser said, instead of showing a black canvas forever (project file) or running with a silently empty catalog (state machine, asset catalog, prefab catalog, stats, items, model fixes). A field that is absent is fine; a field that is **configured and fails to load is fatal**. The rule covers the six catalogs only: `backend_path` (`backend.ron`) deliberately degrades to offline with a reason (`backend.last_error`) and is not changed.

## Why

- Designers edit `.project.ron` and the catalogs by hand. Today a mistake the parser rejects (an unknown or removed field such as a leftover `rules_path:`) gives no signal in the browser: `play.html` hides its loading overlay at the engine's first frame, so the page is a black canvas; only the console has the error.
- A failed catalog runs the game degraded (no logic, no prefabs) with a flood of misleading follow-on warnings that point away from the one real cause.
- S1b changes the `.project.ron` shape (a new `seat_inputs:`), so a designer will hit parse errors in that file very soon.

## Decisions (Frank, 2026-12-10, accepted every recommendation)

1. **Scope: `.project.ron` plus the six project catalogs** (model fixes, state machine, asset catalog, prefab catalog, stats, items), all through one mechanism. Scene files (the start scene, `LoadScene`, mid-game loads), `.behavior.ron` and `.dialogue.ron` are a later item.
2. **Panel wording and docs follow the UX reviewer's rules** (ASCII only, designer-visible path, "line N, col M", the parser message word for word, a specific hint for known cases, "reload the page", docs/15 and docs/20 edits).
3. **Deferred items are logged** (see "Backlog items to log").
4. **The headless harness keeps its unreachable project and passes cleanly through `LoadFailed`** (architect, plan-review B1). `tests/support/mod.rs` `setup_test_app` resolves the asset root to `crates/ironhold_core/assets`, which does not exist, so all 37 test files that use it already fail their config load with `NotFound` today (silently: the app just stays in `LoadingProject`). After this change each harness app would log an `error!` and spawn the panel at a varying frame. Options: (a) keep the harness; the panel is `DespawnOnExit(AppState::LoadFailed)`, `LoadFailure` is removed `OnExit`, the whole suite runs twice with the determinism tests checked, `tests/CLAUDE.md` documents it (small; the harness stays unrealistic and every test logs a misleading error; "terminal" becomes "terminal unless something leaves it", which the later Retry item needs anyway); (b) point the harness at the real `assets/` (realistic, but the real catalogs and start scene spawn into every test: large and risky); (c) an explicit "no project" harness mode (cleanest, a redesign candidate, logged). Frank chose (a) now, (c) logged (2026-12-10).

## Approach

**Primitive (architect, "A+").** Do not leave the app in a never-ending `LoadingProject`:

- `AppState::LoadFailed` (new variant, `schema/project.rs`): terminal, meaning "a required load failed". No code does an exhaustive `match` on `AppState` (only `==`, `!=`, `in_state`), so adding it is cheap; `DebugState.app_state` then reads `"LoadFailed"`, so the test harness and the page can tell a failure from a hang.
- `LoadFailure` resource (runtime-only, not schema, in `runtime/scene_manager/`): a list of entries `{ what: &'static str, field: &'static str, path: String, kind: FailureKind, line_col: Option<(u32, u32)>, message: String, hint: Option<String> }` (`field` names the `.project.ron` field that named the file, so a missing file can be told from a field typo). `FailureKind` is `Parse`, `NotFound`, `Download` or `Other`. A phase can collect several failures (the catalogs load in parallel), and the panel lists up to about 3 plus "+N more, see the browser console".
- One helper, `report_load_failure(...)`: `error!()` the same text, push the entry, set `NextState(LoadFailed)`. It is the only way into the state (the later fail-loud policy only adds call sites).

**Failure kinds (architect B2, UX B1).** Classified from `LoadState::Failed(Arc<AssetLoadError>)`:

| Kind | Source | Panel line | Hint |
|---|---|---|---|
| Parse | `AssetLoaderError` -> `RonLoadError::Ron(SpannedError)` (ours; same shape on native and web) | `line N, col M: <code>` | structural match on `ron::Error::NoSuchStructField { field: "rules_path" \| "rules" }` -> renamed to `state_machine_path`, see docs/20 "Removed: rules.ron" |
| NotFound | `AssetReaderError::NotFound` | `file not found` | catalog: "check `<field>` in `<name>.project.ron`; paths are relative to the project folder and upper/lower case matters on the web". Project file: "the folder name and the file name `<name>.project.ron` must match the `?project=` name in the address" |
| Download | `Io` / `HttpError(status)` | `could not be downloaded (<status>)` | "check your connection, then reload this page" |
| Other | `AssetLoaderPanic`, `MissingAssetLoader`, ... | the error text as is, `line_col: None` | none |

`SpannedError`'s `Display` already prints `L:C: msg`, so `message` holds `code.to_string()` only (else the panel shows line and column twice). The hints are one `const` table keyed by (file kind, pattern), each entry pointing at a docs section; a test checks every entry is ASCII; the docs/15 section 7 entry lists the known hints.

**Where it hooks in.** `check_project_loaded` (`project_loader.rs`):

- Before `configs.get(&config_handle.0)`, read `asset_server.load_state(&config_handle.0)`; on `Failed`, call the helper (this is the hang fix).
- In Phase 2, the six `LoadState::Failed` arms (today: `error!` and proceed with an empty catalog) call the helper instead. Collect the failures of all pending handles in the same pass, and enter `LoadFailed` once every pending handle has settled (loaded or failed), or about 2 s after the first failure with any still-pending file listed as "still loading" (a web fetch has no timeout, so waiting for all could stall forever). One typo in two files lists both. `report_load_failure` is idempotent within a frame (logged once, not every frame); `check_project_loaded` stops running in `LoadFailed`. Handles made with `Assets::add` report `NotLoaded`, never `Failed`, so reading the load state first is safe for them. An **absent** field still means no handle and no failure.
- `ProjectConfig::validate()` errors (today `error!` and carry on) stay as they are in S1b-0 (logged as a follow-up).

**The panel.** An `OnEnter(AppState::LoadFailed)` system (in `OnEnter`, not in `Update` with a `run_if`, so `schedule_order_tests` and the conflict tests never see it) spawns a full-screen UI node on the persistent overlay camera that `setup()` already spawns before the config loads (`Camera2d`, order 1000, `clear_color: None`, so the node has an explicit **opaque `BackgroundColor`**). It is `DespawnOnExit(AppState::LoadFailed)` and `LoadFailure` is removed `OnExit` (Decision 4a). It uses only engine defaults (no project font, colours or catalogs; after a catalog failure the project's `UiScale` does apply, so sizes are percentages and the panel does not claim to ignore `ui_scale`) and Bevy's built-in default font at a fixed size, with overflow clipped. Text is in a box about 90 % of the screen width. Phone rules (UX B2): the "fix and reload" line comes right after the title so the instructions are never the part that is cut; each message is cut at about 200 characters with "..." **on the panel only** (the log keeps the full text); the path line breaks by character (a 70-character path has no spaces to wrap at); at 360x640 CSS px the panel is about 30 characters wide. Non-ASCII characters from the author's file are replaced by `?` on the panel only. It is hardcoded engine UI on purpose and is not styleable; do not add a schema hook for it.

Panel text (ASCII only; an em-dash draws an empty box in the engine font):

```
The game cannot start: a project file is missing or has an error

Fix the file, save it, then reload this page.
(If the error stays after your fix, do a hard reload.)

<path as the designer sees it: "assets/" + the asset path, e.g.
assets/projects/<name>/<name>.project.ron>
named by <field>            (catalog failures)
line N, col M: <ron message>   |   file not found   |   could not be downloaded (<status>)
<hint, if known>

Optional: ironhold validate assets/projects/<name> checks every file at once.
```

- Path: the literal `"assets/" + AssetPath`, not the asset-server URL and not native's absolute assets folder.
- Up to 3 entries in full, then one short path line per remaining failure, then "+N more, see the browser console".
- No Retry button (the page has no hot reload; "reload the page", never "press F5").
- The `error!()` log carries the same text (Bevy UI text cannot be selected, and the console is searchable); its dashes are written as ASCII too.

**Not a spinner.** `play.html` hides its loading overlay at the engine's first frame, so the old hang was a black canvas, not a loading screen; the docs are corrected to say so.

**Exposure.** `DebugState` / `debug_state_json` gets `load_error` (a string, empty when none); the function is pure and already escapes JSON, so it is testable natively. `play.html` is not changed (one surface only); `test_web.py` can assert on it. No `schema/` RON change, no CLI change (`validate` already reports the same error; the panel's hint points to it).

**Determinism / WASM.** The sim never starts in `LoadFailed`; the panel is presentation. Everything stays in `ironhold_core` on Bevy UI, identical in both runners.

**Not changed.** Scenes, `.behavior.ron`, `.dialogue.ron`, `backend.rs`, retry policy, hot reload, and the `LoadingProject` leg of `can_spawn_state` in `scene_loader.rs` (do not add `LoadFailed` to it). `InitialSceneOverride` is only read at the tail of `check_project_loaded` and is unaffected (a `?scene=` typo is still a hang: backlog item 1).

## Tasks

- [ ] Reproduce (static inspection at `31159b6`: `project_loader.rs` l.60 returns early and never reads `LoadState`); the new headless test must fail on the current code (it times out in `LoadingProject`: the mutation check).
- [ ] Check no shipped project relies on a configured catalog failing: `ironhold validate --strict` over every `assets/projects/*` (the architect checked that all 79 catalog paths of the 22 `.project.ron` files exist and none uses `rules_path`/`rules`; parse validity is this task) plus the `test_web.py` smoke step, which waits for `InGame` on every project. (No existing test loads a project through the `AssetServer`.)
- [ ] Code: `AppState::LoadFailed`; `LoadFailure` + `FailureKind`; `report_load_failure` (idempotent per frame); the project-handle check; the six catalog arms; the settle rule (all settled, or ~2 s after the first failure); the failure-kind classification (extract line/col via `AssetLoadError::AssetLoaderError` -> `RonLoadError::Ron(SpannedError)`, `code.to_string()` only); the hint table (one const table, ASCII test, docs section per entry); the `OnEnter` panel with opaque background, `DespawnOnExit`, `OnExit` cleanup, panel-only truncation and `?` replacement; `DebugState.load_error` + `debug_state_json`.
- [ ] Test harness (architect B3): a `setup_test_app_at(file_path, config_path)` variant with fixtures under `tests/fixtures/load_failure/`; wait for the real async load with a bounded wall-clock loop (until the state is not `LoadingProject`, about a 5 s deadline, never a fixed frame count). Decision 4a: the existing harness stays; run the whole suite twice and check `two_app_determinism_tests` and `sim_digest_tests` specifically; document in `tests/CLAUDE.md` that the harness project is deliberately unreachable and its app passes through `LoadFailed`; fix the false comment in `scene_lifecycle_tests.rs` ~l.760 ("let the real integration_tests project finish its normal boot").
- [ ] Tests: unknown field in `.project.ron` -> `LoadFailed`, entry has path, line/col and `code` only, panel `Text` contains the path; a catalog path that does not exist (`NotFound`, names the field); one failing catalog (state machine; was: empty and carry on); two failing files list both; a sibling still loading at the settle timeout is listed "still loading"; absent field and a valid fixture still reach the scene load (regression); no `SceneHandleV2` or `SceneEvent::Requested` in `LoadFailed` and `check_project_loaded` stops; `debug_state_json` carries `load_error`; the error is logged once; panel text is ASCII including a non-ASCII author message (`?`) and the hint table; the exit path (`LoadFailed` -> another state despawns the panel and removes the resource).
- [ ] Docs: `docs/15_authoring_tools.md` (the "web build" box at l.9-11; the `parse_error` row at l.70: "project file and catalogs: the game stops on an error screen; scenes, behaviors, dialogues: the file is ignored"; a new section-7 entry quoting the panel text word for word, listing the known hints, saying one typo disables the whole file, and "if the error stays after your fix, do a hard reload"); `docs/20_data_formats.md` ~3996-4006 (split the "one typo ... open the browser console" paragraph: still true for behaviors, dialogues and scenes, now an error screen for `state_machine.ron` and the catalogs), ~4399-4404 (the "loading screen that never finishes" text; the symptom was a black canvas), and the six "When absent" rows of the `.project.ron` table (l.105-108, 114-115) with the "configured but fails = error screen" line; `docs/dev/browser_tests.md` l.82 (a failed load shows as `app_state == "LoadFailed"` / `load_error`, not a timeout); `runtime/scene_manager/CLAUDE.md` loading notes; `tests/CLAUDE.md`. `docs/STATUS.md` needs no edit. Grep `docs/` once more for "never finishes", "empty catalog", "proceeding without", "open the console", "loading screen". Say in the docs that `backend.ron` stays offline-with-reason by design.
- [ ] Backlog: move the Bug to Done; log the items below.
- [ ] Own `/ship-feature` run.

## Backlog items to log (Decision 3)

1. **One fail-loud policy for the rest**: scenes (start scene, `LoadScene`, mid-game, the Replace teardown timing), `.behavior.ron` (`entity_spawner.rs` ~l.590), `.dialogue.ron` (`dialogue.rs` ~l.139); each site a written "fatal or degrade" choice. Upgrades item 11 of the S1 follow-ups and the "no retry or timeout for a failed scene asset load" bug.
2. **Retry policy for transient fetch failures** (network error, 429/5xx retry; 404 and parse errors never), one generic system.
3. **Hot reload plus a Retry button** on the error screen (native first; pairs with `ironhold watch`).
4. **A dev-only warning banner or counter** for non-fatal problems that are console-only today (missing prefab keys, unknown key names).
5. **`ProjectConfig::validate()` errors become panel errors.**
6. **A "no project" mode for the headless harness** (`setup_test_app` that never loads a project file; the `LoadingProject` leg of `can_spawn_state` may then go) and the fixture-root harness variant as the standard way to test real asset loading (feeds items 1 and 2).
7. A copyable DOM mirror of the error in `play.html`; the panel and `validate` printing one message format; a prebuilt `ironhold` download so the "validate" hint works for designers; drop the "optional catalog" wording in the docs.

## Open questions

None open (Decisions 1-4 answered, 2026-12-10). The old hang is a black canvas (architect and UX confirm from `play.html`), to be eyeballed once in the playtest.

## Playtest (to fill at step 8)

Recipe (UX review): copy `assets/projects/quick_scene/` to `assets/projects/load_fail_test/` and rename the project file to `load_fail_test.project.ron` (its paths are relative, so nothing else changes); open `play.html?project=load_fail_test` under `python serve.py` from the feature worktree (it serves the repo root). `quick_scene` covers the project file, state machine, asset catalog, prefab catalog and model fixes; it has no stats or items catalog (the headless tests cover those two). Breaks:

1. Add `rules_path: "logic/rules.ron",` to the project file: the panel names the file, line, column and the `state_machine_path` hint.
2. A field typo in `logic/state_machine.ron`.
3. Break `state_machine.ron` and `prefabs/prefabs.ron` together: both are listed.
4. A wrong `state_machine_path` (a missing file): "file not found", "named by state_machine_path".
5. Recovery: fix the file, reload: the start scene appears and the panel is gone (`serve.py` sends no-cache headers).
6. Phone width (a 360x640 DPR-1 emulated device, see `docs/dev/browser_tests.md`): the "fix and reload" line is visible, the long message is cut with "...".
7. Phone width with a project `ui_scale` (UX review): copy `assets/projects/ui_demo/` to `assets/projects/load_fail_ui/` (rename the project file to `load_fail_ui.project.ron`), break its `state_machine.ron`, open `play.html?project=load_fail_ui` at 360x640: the text must stay readable (about 16 px, not about 8 px) and the footer must say `ironhold validate assets/projects/load_fail_ui`, not a subfolder.
8. A missing project file: open `play.html?project=does_not_exist`: the panel says the file was not found and that the folder name, file name and `?project=` must match.
9. Normal projects (`local_coop_demo`, `3rd_person_game_demo`, `quick_scene` unbroken) load as before.

Delete the `load_fail_test` and `load_fail_ui` copies afterwards and never commit it. Also confirm what the old hang looked like on `integration`'s `pkg` if cheap (a blank canvas expected).

## Acceptance criteria

- Given a `.project.ron` that fails to parse, when the project loads, then the app enters `AppState::LoadFailed`, the panel shows the designer path, line, column and the parser message, and `DebugState.load_error` is set; the sim never starts.
- Given a configured catalog (state machine, asset, prefab, stats, items, model fixes) that fails to parse, then the same, and no catalog is silently replaced by an empty one.
- Given a configured catalog path that does not exist, then the panel says "file not found" and names the field.
- Given two failing files, then both are listed (up to 3 in full, then one short line each and "+N more").
- Given a sibling file still loading when the settle timeout hits, then it is listed as "still loading".
- The error is logged once, not every frame, and leaving `LoadFailed` despawns the panel and removes `LoadFailure`.
- Given a field that is absent, then loading is unchanged.
- Given every shipped project under `assets/projects/`, then it still loads to `InGame` (no regression).
- The panel text is ASCII only (author text replaced by `?` on the panel, full in the log), has an opaque background, shows the fix-and-reload line first, and works with no project loaded.
- `backend.ron` behaviour is unchanged (offline with a reason).
