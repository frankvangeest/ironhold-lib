# Feature: Menu focus core (gamepad and keyboard navigation of UI buttons, phase 1)

_Status: Draft (plan-review pending)_
_Planned at: `1c100e9` (2026-12-24)_

Sources: `planning/investigations/gamepad_ui_navigation.md` (research 2026-12-16, Frank's decisions 2026-12-17). Backlog item: "Gamepad UI navigation" (multi-phase). Code and Bevy facts below were re-checked against `integration` at `1c100e9` and `bevy_input_focus` / `bevy_ui` 0.18.0.

## Phases

| Phase | Backlog item | Status | Completed |
|---|---|---|---|
| 0 | `Start` -> `toggle_pause` in `primitive_world` (pad can open the pause menu) | Done (already in `primitive_world.project.ron:27`) | 2026-12 |
| 1 | **This plan:** focus core, d-pad and keyboard, activate, default focus, focus ring, overlay layer | Draft | - |
| 2 | Left-stick navigation with repeat, `cancel` (East / Escape), `nav` overrides, scene `default_focus`, validate checks | Queued | - |
| 3 | Per-owner focus (which pad drives a pause menu in co-op), split-screen per camera | Queued | - |
| 4 | Windows: shop, inventory, container, slot menu, dialogue choices | Queued | - |

## What

A game made with the engine can be played from a gamepad (or the keyboard) through its menus **with no RON changes**: the d-pad (and arrow keys) move a visible focus ring between the `Button` / `IconButton` widgets of the current menu, `A` (South) or `Enter` / `Space` presses the focused button, and the press is exactly the event a mouse click already produces (`ui.button_pressed:<trigger>`), so every existing state machine works unchanged. When a pause or other overlay opens, only the overlay's buttons are navigable, and focus returns to a sensible button when the overlay closes. Mouse and touch behave as today.

## Why

Frank's S1b-1b play-test: the `primitive_world` start and pause menus cannot be driven with a pad. No focus concept exists, so a pad player cannot start the game. It is also the first step of the console-style UI story (shop, inventory, dialogue later) and the stick filter just shipped the dead-zone constants it will share in phase 2.

## Facts (verified at `1c100e9`)

- No focus code exists anywhere in `crates/` (grep for `InputFocus`, `DirectionalNavigation`, `AutoDirectional`, `TabIndex` is empty).
- A button fires only from Bevy's mouse/touch hit-test: `button_system` (`lib.rs:701`, `Changed<Interaction>`, `Interaction::Pressed` -> `UiEvent::ButtonPressed(trigger)`; also paints hover/pressed grey, hard-coded) and `icon_button_click_system` (`lib.rs:742`). Both skip while the inspector is open. Both are in the `CaptureSet::Ui` chain (`lib.rs:343-352`, `RunFixedMainLoop`), which runs every rendered frame, also while paused, and has no state gate.
- `UiNodeDef::Button` spawns `Button`, `UiNodeId`, `UiAction::Trigger`, a 5 px black `BorderColor` (`scene_loader.rs:2023-2050`); `IconButton` spawns `Button` + `IconButtonRoot` + `UiAction::Trigger` (`:2052-2082`). Other `Button` entities exist with **no** `UiAction` (inventory slots, slot-menu rows, `:2517`, `:2756`, `:2805`): they are separate click paths and must **not** become focusable in phase 1.
- Overlays: `LoadSceneOverlay` spawns a full-screen backdrop (`FocusPolicy::Block`, `GlobalZIndex(100)`, `OverlayEntity`) and the overlay UI roots carry `OverlayEntity`; **descendants are untagged** (`scene_loader.rs:1298-1337`, `:113`). `UnloadOverlay` removes **all** overlay roots (no overlay stack exists). The pause overlay in `primitive_world` is `entry_actions: [LoadSceneOverlay, PauseGame]`.
- `PauseGame` touches only the `Menu` hold of `SimClock` (`sim_clock.rs:25-65`, `is_held(PauseHold::Menu)`); the capture layer keeps running while held.
- Bevy 0.18: `bevy::input_focus` is re-exported by the default feature set (`bevy/Cargo.toml` lists `bevy_input_focus` in its default group; our `Cargo.toml:12` only adds features) -> **no Cargo change expected, confirm with a compile**. Available: `InputFocus(Option<Entity>)` resource, `InputFocusVisible`, `DirectionalNavigationPlugin` (only inits `DirectionalNavigationMap` + `AutoNavigationConfig`), `FocusableArea` + the pure `navigator::find_best_candidate(origin, CompassOctant, &[FocusableArea], &AutoNavigationConfig)`, and in `bevy_ui` the `AutoDirectionalNavigation` component + `AutoDirectionalNavigator` param. The navigator **only works from an existing focus** (`NoFocus` error otherwise), skips nodes whose `ComputedNode` is empty (so a `Display::None` button from `SetUiVisible` is already excluded) or whose `InheritedVisibility` is false, and treats every tagged node on one camera as one flat set (no layers). Nothing binds a pad button to navigate or activate; that is ours.
- `Gamepad::just_pressed` and `ButtonInput::just_pressed` are legal in the capture layer (`CaptureSet::Ui`); only `FixedUpdate` systems must go through `SimInputRead`.
- No shipped project binds `global_unclaimed_gamepad_bindings` (grep of `*.project.ron`); `Start` -> `toggle_pause` is bound as `global_claimed_gamepad_bindings` in `primitive_world`, `first_person_starter`, `local_coop_demo`. The South-as-join collision is therefore an author-project risk, not a shipped one.
- Scenes with buttons (counts of `Button((`/`IconButton((`): `primitive_world` start_menu 2, pause 2, game_over 2, main 1, map 1; `3rd_person_game_demo` start_menu 3, character_select 3, options 6, pause 3, main 7; `local_coop_demo` pause 1; `first_person_starter` pause 1; `ui_demo` 5; `quick_scene` 4; `integration_tests` start_menu 3.

## Approach

**One new runtime module, `runtime/menu_focus.rs`**, presentation only (no sim state, nothing in `sim_digest`, not in `SimInput`): a click on a plain `Button` is not latched today either, so a pad press is equal to a click in that respect.

1. **Marker.** `MenuFocusable` is inserted by the two scene-loader arms (`Button`, `IconButton`) only. Nothing else gets it, so inventory slots and slot-menu rows are untouched. No RON field in phase 1 (every button is focusable; `focusable: false` arrives with phase 2).
2. **Layer rule (pure function, unit-tested).** The navigable set is: if any `OverlayEntity` root exists, the `MenuFocusable` entities that are descendants of an overlay root; otherwise the `MenuFocusable` entities that are not. (An ancestor walk through `ChildOf`; a handful of nodes, per press.) A button outside the active layer is never reachable, even though the mouse backdrop already blocks it.
3. **Candidate search.** Collect the active layer's visible, non-empty buttons as `FocusableArea`s (same filters as Bevy's own: `!ComputedNode::is_empty()`, `InheritedVisibility`, same `ComputedUiTargetCamera` as the origin) and call Bevy's pure `find_best_candidate`. Ties and the initial default focus use position, never `Entity` order: top-to-bottom, then left-to-right (see Q1).
4. **Focus lifecycle** (`menu_focus_sync_system`): if `InputFocus` is `None`, points at a despawned entity, or at a button outside the active layer, set it to the default of the active layer (first by position). This covers scene load, overlay open and close (focus returns to the top-left-most button of the base menu in phase 1; remembering the last focused button is a candidate, see Q4).
5. **Driver** (`menu_nav_system`, `CaptureSet::Ui`, **before** `button_system`, same inspector-open skip): reads, on every connected `Gamepad`, d-pad up/down/left/right and South `just_pressed`; on the keyboard, arrow keys and Enter / Space `just_pressed`. A direction press navigates; an activate press writes `UiEvent::ButtonPressed(trigger)` from the focused button's `UiAction`, exactly the event a click writes. It never touches `Interaction` (Bevy's `ui_focus_system` owns it).
6. **Focus visual.** Bevy `Outline` (no layout change; works on `Button` and `IconButton`) on the focused node, a fixed bright colour (engine constant for now, designer colours later), removed when focus leaves. Shown only while `InputFocusVisible` is true: set true by any pad or keyboard navigation input, set false by a mouse move or click (desktop style, "Auto"). A mouse hover moves `InputFocus` to the hovered button so the two inputs never disagree. Existing hover / pressed colours in `button_system` are left alone.
7. **When navigation is active** (Q2): the driver acts only in a *menu context*, so it never steals the d-pad, South or arrow keys from gameplay.
8. **Schedule.** `menu_nav_system` and `menu_focus_sync_system` join the `CaptureSet::Ui` chain before `button_system` (a system that writes `UiEvent` joins the right set; `schedule_order_tests` must stay green).
9. No `Action`, no new `UiEvent` variant, no schema change in phase 1 (so no step-6 `query actions` change expected, still run it). No new dependency.

## Open questions (for plan-review; options with pros and cons come back as numbered decisions)

- **Q1 Candidate search and layering.** (a) Our own candidate collection plus Bevy's pure `find_best_candidate` (layer filter in our code, no component churn, one place that decides the layer). (b) `AutoDirectionalNavigation` component added and removed per layer, Bevy's `AutoDirectionalNavigator` param (less code, but the flat-set doc says we then manage the component on every overlay open and close, and the `bevy_ui` API is new in 0.18). Plan leans (a).
- **Q2 When is navigation active (modality)?** (a) Only in a *menu context*: the `Menu` hold is on the `SimClock` (a pause overlay is open) **or** no live player exists (start menu, lobby, game over). (b) Whenever any visible focusable button exists (conflicts with gameplay d-pad, arrow keys and South while playing, and with the action-bar pad slots). (c) Only while an overlay exists. Plan leans (a); non-pausing overlays (`map`, `character_stats`) stay mouse-only in v1.
- **Q3 South vs a join binding** (`global_unclaimed_gamepad_bindings`, author projects only): (a) document it, the author avoids binding South; (b) the nav driver runs before `unclaimed_gamepad_trigger_system` and marks the press consumed in a small resource the join system respects while a menu context is active; (c) nothing. Plan leans (b) if cheap, else (a).
- **Q4 Focus return after an overlay closes:** top-left-most button (simple) vs remember the last focused base button (nicer, a little state).
- **Q5 Activation feedback:** none beyond the event (the scene normally changes) vs a one-frame pressed colour flash through `BackgroundColor`.
- **Q6 Keyboard in phase 1:** arrows + Enter/Space as listed vs gamepad only (keyboard arrows may be bound to camera look or movement; Q2(a) already limits it to menu contexts).

## Tasks

- [ ] `MenuFocusable` marker + insertion in the two loader arms
- [ ] `runtime/menu_focus.rs`: pure layer rule, candidate collection, default focus pick; `menu_focus_sync_system`, `menu_nav_system`, focus visual, hover-moves-focus, `InputFocusVisible` handling
- [ ] Register in the `CaptureSet::Ui` chain; confirm `bevy::input_focus` compiles with no Cargo change
- [ ] Tests (below)
- [ ] Docs: `docs/20_data_formats.md` UI section ("Gamepad and keyboard navigation": no RON needed, default focus, what each button does), `docs/dev/menu_focus.md` (layer rule, modality rule, schedule), `runtime/CLAUDE.md` rule, `docs/STATUS.md`
- [ ] Playtest mapping verified by grep (below)

## Tests

- Pure unit tests: layer rule (base only, overlay present, overlay descendants only), default-focus pick (position order, ties), candidate filters (empty node, hidden, other camera).
- Integration tests (headless harness; inject `Gamepad` / keyboard presses like `first_person_tests.rs` does): d-pad down moves focus on a 3-button scene; South emits exactly `UiEvent::ButtonPressed(trigger)`; overlay open restricts focus to the overlay and base buttons are unreachable; overlay close restores a valid focus; a `SetUiVisible` hidden button is skipped; an inventory slot `Button` (no `UiAction`) is never focusable; menu-context gate (nav ignored while playing with a live player, active while the `Menu` hold is on and on a player-less scene); the pad press does not alter `Interaction`; `determinism_lint` and `schedule_order_tests` stay green; golden digests unchanged (no `DIGEST_FORMAT_VERSION` bump).

## Acceptance criteria

- Given `primitive_world` loaded with a pad, when the start menu shows, then Play is focused with a visible ring, d-pad down moves to Quit, South on Play starts the game.
- Given the game is running, when I press Start (pause) and the pause overlay opens, then Resume is focused, only the overlay's buttons are reachable, and South resumes.
- Given gameplay with a live player and no menu, when I press the d-pad, South or arrow keys, then no focus ring appears and gameplay input is unchanged.
- Given a mouse, when I click a button or hover it, then it behaves as today and the ring hides on a mouse move.
- No RON file in `assets/projects/` needs editing.

## Playtest mapping (verify each by playing; not from memory)

| Project | Check |
|---|---|
| `primitive_world` (pad) | start menu: ring on Play, d-pad moves, South starts; Start opens pause with Resume focused, South resumes; game over: Retry / Quit reachable |
| `3rd_person_game_demo` (pad) | start_menu, character_select, options (6 buttons across rows), pause: navigation order follows the layout |
| `local_coop_demo`, `first_person_starter` (pad) | pause overlay: Resume reachable by pad; while playing the d-pad still does gameplay input |
| mouse | click and hover unchanged; ring hides on mouse move |
| web build with a real pad | no phantom duplicate pad moves focus twice; first press after the page wakes is not lost |

## Redesign candidates (not in this feature)

- Styled button states (normal / hover / focused / pressed) replacing the hard-coded colours in `button_system`; a common `Activated` message for the windows that read `Interaction` themselves (phase 4).
- Recording UI events in `SimInput` for replay (applies to clicks as well).
- Folding `global_claimed/unclaimed_gamepad_bindings` into one input-layer-aware binding table; a shared input-layer stack with the Escape/cancel item.
- Per-seat focus owner (phase 3).
