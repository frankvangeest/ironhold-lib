# Feature: "Main Menu" in pause and game-over menus, a web-safe `Quit`, and `ClearInventory`

_Status: Done (2026-12-26, playtest passed 2026-12-26; plan-review 2026-12-25: architect + UX, one cross-read round; step-4 reviews: alignment, architect, debug-detective, UX plus a targeted re-review; decisions D1-D11 answered 2026-12-25)_
_Planned at: `d7b337b` (2026-12-25)_

Sources: Frank's `menu_focus_core` playtest, 2026-12-25 ("in the pause menu it says quit, but if that is done the game freezes; a quit option should go back to the starting menu"). Backlog item: "Pause / game-over 'Main Menu' and a web-safe `Quit`".

## What

(1) The pause overlays (and the `primitive_world` game-over overlay) get a **Main Menu** button that returns to the project's start menu, so a web player has a working way out of a run. (2) `Action::Quit` stops freezing the web build: today it only writes `AppExit::Success`, which ends the native app, but a browser tab cannot close itself, so on wasm the frame loop stops and the page freezes. The runner says whether quitting works; where it does not, `Quit` emits an event instead, and a button can opt out with `requires_quit: true` so it is not shown. (3) A small `ClearInventory` action so a new run (Main Menu, then Play) does not keep the previous run's loot.

## Why

Every shipped demo with a Quit button freezes the page on web, which is where most people play. Part 1 is the designer-facing way out in RON; part 2 is the engine fix so a designer who writes `Quit` never gets a dead page or a dead button; part 3 closes the "old loot in the next run" gap that Main Menu (and today's Retry) exposes.

## Facts (verified at `d7b337b`)

- `Action::Quit` -> `exit.write(AppExit::Success)` (`action_executor.rs:144-147`); nothing else handles `AppExit` (`lib.rs:274` only registers the message). No `cfg(target_arch = "wasm32")` branch for it.
- `Quit` is used in the `state_machine.ron` of `primitive_world` (start menu 50, pause 121, game over 132), `3rd_person_game_demo` (start 91, pause 282), `custom_materials`, `terrain_demo`, `quick_scene`, `dynamic_animation_control`, `integration_tests`; Quit buttons are in those projects' scenes (start menus, pause, game over, flycam demos).
- Pause is the FSM state `paused`: `entry_actions: [.., LoadSceneOverlay("scenes/pause.scene.ron"), PauseGame]`, `exit_actions: [UnloadOverlay, ResumeGame]`. Both demos have the any-state transition `scene.ready:start_menu -> menu` (`primitive_world` state_machine.ron:138, `3rd_person_game_demo` :290), so the leave path needs no new transition. A Replace-mode `LoadScene` releases the `Menu` hold itself and removes any overlay; the `paused` exit actions then run idempotently on that transition.
- A Replace load does **not** reset per-run state: `GameVariables` (`lib.rs:140`), the player's `PlayerInventory` (created once at project load, `project_loader.rs:369`), global stats and modifiers, and `ActionBarAssignments` survive. `primitive_world` resets variables and `player_health` in its `scene.ready:main` rule; `3rd_person_game_demo` has no RON way to empty the bag, so Retry already keeps loot today.
- Executor arms already write `GameEvent`s (`container.looted`, `coop.*`); a `GameEvent` written in `GameplaySet::Execute` is read by the interpreters in the next tick, including the control tick while paused (the interpreters are in the always-run row).
- `start_app` builds `AppOptions` in place at `lib.rs:1086`; that literal gets the new field.
- A new `Button` with a `UiAction` is automatically pad- and keyboard-navigable (menu focus core, merged `d7b337b`).
- `local_coop_demo` and `first_person_starter` have no start menu and no Quit button: left out (a "Main Menu" there would mean "restart the level").

## Approach

**Part 1 (RON):**
- `primitive_world` `pause.scene.ron` and `game_over.scene.ron`, `3rd_person_game_demo` `pause.scene.ron`: add a `Button` "Main Menu" (`ui.pause_main_menu` / `ui.game_over_main_menu`) between Resume / Try Again and Quit Game (`3rd_person_game_demo`: Resume, Toggle Mute, Main Menu, Quit Game). Set `default_focus: "resume_button"` (game over: the Try Again button) on each so the destructive button is never the default.
- `state_machine.ron`: in `paused` (and `game_over`) `on:` add `( event: "ui.button_pressed:pause_main_menu", do_actions: [ LoadScene("scenes/start_menu.scene.ron") ] )`. **Keep it in `on:` (a `LoadScene`), never a transition straight to `menu`**: a transition would run `ResumeGame` before the load and unpause the old world.
- Run start: `3rd_person_game_demo`'s run-start rule calls `ClearInventory` (and resets what else needs it; list each demo's reset list in the test and the playtest table: variables/score, `player_health`/mana, the bag, action-bar assignments).
- Both demos' start menus: check the music (the start menu must set its own music or silence, not inherit the gameplay track) and add `StopMusic` / `PlayMusicLoop` in its `scene.ready` rule if needed.

**Part 2 (engine, no `cfg` in `ironhold_core`):**
- `AppOptions.quit_supported: bool` -> resource `QuitSupport(bool)`. The native runner sets true; `ironhold_web` sets false; the `lib.rs:1086` literal and any other `AppOptions` construction gets the field (default true for tests/native).
- `Action::Quit` arm: supported -> write `AppExit` (as today); not supported -> `warn_once`/`info!` and emit `GameEvent::Trigger("app.quit_unsupported")` (designers may bind it, e.g. `LoadScene` of the start menu).
- `Button` and `IconButton` get `requires_quit: bool` (default false, written without `Some`): "this button only makes sense where the app can quit". The loader does **not spawn** such a button when `QuitSupport` is false (never `Display::None`: `SetUiVisible` stays the only writer of `Node.display`). Set `requires_quit: true` on every demo Quit button.
- `ironhold validate --strict`: warn when a button's trigger runs `Quit` (the CLI maps `ui.button_pressed:<trigger>` to rules like its existing trigger scans) and the button has neither `requires_quit: true` nor the project binds `app.quit_unsupported`. Strict-only (a native-only project is a known false positive).

**Part 3 (engine):** `Action::ClearInventory` (the primary player's bag, through the item-transaction path `item_actions.rs`/`item_txn::plan`, never `remove_from_slots` directly; `ActionBarAssignments` is untouched; emits no failure event on an empty bag). Substitution sites, `query actions`, docs, `schema/CLAUDE.md`.

## Decisions (Frank, 2026-12-25: "i accept the recommendations")

1. **D1 Web `Quit`:** runner flag `AppOptions.quit_supported` / `QuitSupport`; unsupported -> `app.quit_unsupported` event, no `cfg` in core. (b) load `initial_scene`, (c) `quit_scene` field, (d) host callback rejected for v1.
2. **D2 Dead Quit button:** `requires_quit: bool` on `Button` / `IconButton` (loader does not spawn it where quit is unsupported); strict warning as above. `hide_on_web` / `hide_if_cannot_quit` / a platform signal rejected (platform name in RON; clumsy without FSM conditions).
3. **D3 Fresh run:** `ClearInventory` action now, called from `3rd_person_game_demo`'s run-start rule (option b, "document only", rejected).
4. **D4 Pause key right after Main Menu:** accept the 1-2 frame window for v1 (a `leaving` state only if a playtest shows it); note it in the docs/plan.
5. **D5 Strict warning for an unhandled `Quit`:** yes.
6. Menus: "Main Menu" in the three overlays, no confirm dialog in v1, `local_coop_demo` / `first_person_starter` left out.

### Review-round decisions (Frank, 2026-12-25: accepted all recommendations)

- **D4 (corrected):** the pause-key window after Main Menu is not 1-2 frames: it lasts as long as the scene fetch (the old world keeps ticking until the new scene is loaded).
- **D6:** block `ResumeGame` and `TogglePause` while a Replace load is pending, closing that window. Implemented (after D10); the docs say "Once Main Menu is pressed, the pause key and Resume do nothing until the start menu appears".
- **D7:** typed runner field `AppOptions.quit_support: QuitSupport` (one default, `true`), plus a `QuitParams` system param in the executor. Done.
- **D8:** one shared trigger-to-actions resolver for the strict Quit checks, plus the `requires_quit_without_quit` and `default_focus_requires_quit` warnings; an `app.quit_unsupported` handler counts only when global or in the Quit rule's own state; behavior files are not scanned; keys bound to `Quit` are docs-only. Done.
- **D9 (replay):** no code now. A replay must record `QuitSupport` in its header, and playback never writes `AppExit` (noted in `beta_0_5_deterministic_replay.md`). Redesign candidates below stay logged.
- **ClearInventory (review):** needs no player entity (the bag is the `PlayerInventory` resource; a run-start rule fires before the player spawns).
- **D10 (Frank, 2026-12-25, Option B):** a failed Replace scene load enters the existing `AppState::LoadFailed` error screen (`detect_failed_scene_load_system` -> `report_load_failure`, entry labelled `scene`) and resets `ReplaceLoad` to `Idle`, so D6 cannot trap a paused player. Before this, `ReplaceLoad` returned to `Idle` only when `spawn_scene_v2` finished a teardown and a failed scene asset was not detected at all. Not covered: the first scene, overlay loads.

- **D11 (re-review fixes G1-G5, 2026-12-25):** (G1) a failed scene load now removes the old world (level, overlay, music, menu focus) in `detect_failed_scene_load_system` (not on every `OnEnter(LoadFailed)`: the test harness's own project failure must not wipe a test's entities) and the error panel blocks clicks, so nothing behind it answers input; (G2) the strict Quit handler scope is the state the machine is in after a transition (the target), also for `on:` / `global_on` rules whose event triggers a transition; (G3) a scene failure's hint uses the scene file kind, so the `split:` / `party:` hint shows; (G4) a failed scene load has its own panel title; (G5) `requires_quit_without_quit` says "no rule in state_machine.ron" (behavior files are not scanned).

## Tasks

- [x] `AppOptions.quit_supported` + `QuitSupport`; native runner true, web runner false; `Quit` arm splits; `app.quit_unsupported` event
- [x] `requires_quit` on `Button` / `IconButton` (schema, loader skip, docs); strict validate warning with fixtures
- [x] `Action::ClearInventory` (executor through the txn path, four substitution sites, `query`, docs)
- [x] RON: Main Menu buttons + bindings (3 scenes, 2 state machines), `default_focus`, `requires_quit: true` on the demo Quit buttons, `3rd_person_game_demo` run-start reset, start menu music check; `ron_lint` / `ron_validation` re-run
- [x] Tests (below), docs (docs/20 `Quit` and `ClearInventory` rows, `Button` / `IconButton` tables, docs/30 event list: `app.quit_unsupported`, a "Menus on the web" note, `schema/CLAUDE.md`, `runtime/scene_manager/CLAUDE.md` only if short)
- [x] Playtest mapping verified by grep (below)

## Tests

- `Quit` with `QuitSupport(true)` writes `AppExit`; with `QuitSupport(false)` it writes no `AppExit` and emits `app.quit_unsupported` once (no `cfg`; both arms on native). A rule bound to the event can `LoadScene` from a paused state.
- `requires_quit` button: spawned with support, not spawned without (and not focusable by menu focus, no layout gap); `SetUiVisible` untouched.
- `ClearInventory`: empties the primary player's bag, leaves assignments, no-op on an empty bag, never partially applies.
- Main Menu leave path (patterns of `pause_tests` / `menu_focus_tests`): pause -> Main Menu loads the start menu, the pause overlay is gone, the `Menu` hold is released, `game.resumed` fires once, the player and world are gone, a second start gives a clean run (the reset lists above).
- `validate` fixtures: warning fires for a Quit button without `requires_quit` and without a binding; silent with either.
- `determinism_lint`, `schedule_order_tests`, golden digests unchanged (no `DIGEST_FORMAT_VERSION` bump).

## Acceptance criteria

- Given `primitive_world` running, when I open pause and choose Main Menu, then the start menu shows, nothing is frozen, and Play starts a fresh run.
- Given the web build, when a `Quit` action runs, then the page keeps rendering and `app.quit_unsupported` fires; a `requires_quit` button is not shown on web and is shown natively.
- Given `3rd_person_game_demo`, when I collect items, go Main Menu and Play again, then the bag is empty.
- Given a pad, when the pause menu opens, then the ring is on Resume, d-pad down reaches Main Menu, South activates it; after the return the start menu's ring is on Play.
- Given native, `Quit` still closes the window.

## Playtest mapping (verify each by playing; not from memory)

| Project | Check |
|---|---|
| `primitive_world` (web, keyboard and pad) | pause -> Main Menu returns to the start menu with its own music; Play again is a clean run (score, health, variables); game over -> Main Menu; no Quit button on web (start menu, pause, game over) |
| `3rd_person_game_demo` (web) | pause (Resume, Toggle Mute, Main Menu; no Quit on web) -> Main Menu; character select and play again: bag empty, health, music as expected; start menu has no Quit on web |
| `terrain_demo` / `custom_materials` / `quick_scene` (web) | no Quit button on web |
| `dynamic_animation_control` (web) | has no Quit button; pressing Escape (bound to `Quit`) does not freeze the page |
| `primitive_world` (web) | temporarily break the start menu path in `state_machine.ron` and press Main Menu: the error screen names the scene instead of hanging |
| `primitive_world` / `3rd_person_game_demo` (web) | gold and an active shrine buff / poison across Main Menu then Play: `3rd_person_game_demo` gold is back to 200, `primitive_world` has no poison / overheal left and mana is 80; Main Menu then Escape / Resume before the start menu appears does nothing (D6) |
| native build (`cargo run -p ironhold_native`, any demo) | Quit buttons shown and close the window |
| `validate --strict` on a scratch scene | a plain Quit button warns |

Main Menu then Escape / Resume does nothing until the start menu appears (D6).

## Redesign candidates (not in this feature)

- One `InGame`-only gate for all designer input (buttons, icon buttons, menu focus, keys), instead of the `LoadFailed` sweep of G1.
- A Replace-load loading state with a timeout and a "try again" choice (a hung or failed load today ends on the terminal error screen).
- Extend the scene error screen to `initial_scene`, `?scene=` and overlay loads.

- A session / new-run concept (`ResetRun`: variables, stats, bag, bar assignments to project defaults), replacing per-project reset lists.
- A confirm dialog widget ("Leave the run? Yes / No").
- A boot-time platform signal (`platform.quit_supported` variable or `app.ready:web|native` event) for other capabilities.
- A host-page callback through the runner contract (redirect on quit).
- Record `QuitSupport` in the replay header once replays compare native and web runs.
- Per-platform UI visibility beyond one bool (web, desktop, touch) if more platform differences appear.
