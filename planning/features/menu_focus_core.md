# Feature: Menu focus core (gamepad and keyboard navigation of UI buttons, phase 1)

_Status: In Progress (phase 1 Done 2026-12-25, `97671ca`; phases 2-4 Queued). Phase 1: Ready 2026-12-24; plan-review done 2026-12-24 (architect + UX, one cross-read round); step-4 reviews 2026-12-24 (alignment, architect, debug-detective, UX, wasm-perf, one cross-read round); playtest passed 2026-12-25_
_Planned at: `1c100e9` (2026-12-24)_

Sources: `planning/investigations/gamepad_ui_navigation.md` (research 2026-12-16, Frank's decisions 2026-12-17). Backlog item: "Gamepad UI navigation" (multi-phase). Code and Bevy facts below were re-checked against `integration` at `1c100e9` and `bevy_input_focus` / `bevy_ui` 0.18.0.

## Phases

| Phase | Backlog item | Status | Completed |
|---|---|---|---|
| 0 | `Start` -> `toggle_pause` in `primitive_world` (pad can open the pause menu) | Done (already in `primitive_world.project.ron:27`) | 2026-12 |
| 1 | **This plan:** focus core, d-pad and keyboard, activate, default focus (`default_focus` scene field), focus ring, overlay layer, join-press consumption | Done | `97671ca` (2026-12-25) |
| 2 | Left-stick navigation with repeat (`NavInput::Move` from the stick, hysteresis), `cancel` (East / Escape) with shop and container close, `nav` overrides, `focusable: false`, more validate checks (scene `menu_navigation: Auto \| On \| Off` already shipped in phase 1) | Queued | - |
| 3 | Per-owner focus (which pad drives a pause menu in co-op), split-screen per camera | Queued | - |
| 4 | Windows: shop, inventory, container, slot menu, dialogue choices (`MenuLayer::Window`) | Queued | - |

## What

A game made with the engine can be played from a gamepad (or the keyboard) through its menus **with no RON changes**: the d-pad (and arrow keys) move a visible focus ring between the `Button` / `IconButton` widgets of the current menu, `A` (South) or `Enter` / `Space` presses the focused button, and the press is exactly the event a mouse click already produces (`ui.button_pressed:<trigger>`), so every existing state machine works unchanged. When a pause or other overlay opens, only the overlay's buttons are navigable, and focus returns to the button that was focused before when the overlay closes. A scene can say which button starts focused with one optional field, `default_focus`. Mouse and touch behave as today.

## Why

Frank's S1b-1b play-test: the `primitive_world` start and pause menus cannot be driven with a pad. No focus concept exists, so a pad player cannot start the game. It is also the first step of the console-style UI story (shop, inventory, dialogue later) and the stick filter just shipped the dead-zone constants phase 2 will share.

## Facts (verified at `1c100e9`; corrected after plan-review)

- No focus code exists anywhere in `crates/` (grep for `InputFocus`, `DirectionalNavigation`, `AutoDirectional`, `TabIndex` is empty).
- A button fires only from Bevy's mouse/touch hit-test: `button_system` (`lib.rs:701`, `Changed<Interaction>`, `Interaction::Pressed` -> `UiEvent::ButtonPressed(trigger)`; also paints hover/pressed grey, hard-coded; **it owns the button colours**) and `icon_button_click_system` (`lib.rs:742`). Both skip while the inspector is open. Both are in the `CaptureSet::Ui` chain (`lib.rs:343-352`, `RunFixedMainLoop`: `global_input_system`, `unclaimed_gamepad_trigger_system`, `button_system`, `icon_button_click_system`, ...), which runs every rendered frame, also while paused, with no state gate.
- `UiNodeDef::Button` spawns `Button`, `UiNodeId`, `UiAction::Trigger`, a 5 px black `BorderColor` (`scene_loader.rs:2023-2050`); `IconButton` spawns `Button` + `UiNodeId` + `IconButtonRoot` + `UiAction::Trigger` (`:2052-2082`). Other `Button` entities exist with **no** `UiAction` (inventory slots, slot-menu rows, `:2517`, `:2756`, `:2805`): separate click paths that must **not** become focusable in phase 1.
- Overlays: `LoadSceneOverlay` spawns a full-screen backdrop (`FocusPolicy::Block`, `GlobalZIndex(100)`, `OverlayEntity`) and the overlay UI roots carry `OverlayEntity`; descendants are untagged (`scene_loader.rs:1298-1337`, `:113`). `UnloadOverlay` removes **all** overlay roots (no stack). The `primitive_world` pause and game-over overlays are `LoadSceneOverlay` + `PauseGame`, so they set the `Menu` hold; the `map` and `character_stats` overlays are `ToggleOverlay` with no pause.
- `PauseGame` touches only the `Menu` hold of `SimClock` (`sim_clock.rs:25-65`, `is_held(PauseHold::Menu)`); the capture layer keeps running while held.
- Bevy 0.18: the crate `bevy_input_focus` is in Bevy's default feature set (no Cargo change; confirm with a compile). `InputFocus` / `InputFocusVisible` only exist once `InputDispatchPlugin` is added (which starts focus on the window entity), so **we do not use them (D1)**. We use only the pure, public `navigator::find_best_candidate(origin, CompassOctant, &[FocusableArea], &AutoNavigationConfig)` and `FocusableArea { entity, position, size }`. On a tie it returns the first candidate of the slice (`score < best_score`). Bevy's own auto-nav skips nodes whose `ComputedNode` is empty (so a `Display::None` button from `SetUiVisible` is excluded) or whose `InheritedVisibility` is false; we apply the same filters.
- `Gamepad::just_pressed` and `ButtonInput::just_pressed` are legal in the capture layer (`CaptureSet::Ui`); only `FixedUpdate` systems must go through `SimInputRead`.
- **Unclaimed pad bindings exist in a shipped project (corrected):** `local_coop_demo` `room8.scene.ron:67` has `scene_unclaimed_gamepad_bindings: { "South": "join" }` (the project files bind only `Start` -> `toggle_pause` as claimed bindings). `JoinPlayer` runs in the control tick, so with the pause overlay open a free pad pressing South would activate the focused button **and** join: the menu must consume that press (D4).
- Scenes with buttons (counts of `Button((`/`IconButton((`): `primitive_world` start_menu 2, pause 2, game_over 2, main 1, map 1; `3rd_person_game_demo` start_menu 3, character_select 3, options 6, pause 3, main 7; `local_coop_demo` pause 1; `first_person_starter` pause 1; `ui_demo` 5; `quick_scene` 4; `integration_tests` start_menu 3. In `3rd_person_game_demo` `character_select` the "< Back" button is at (16, 16) and the character buttons at y=520, so a top-left default focus would land on Back.

## Approach

**One new runtime module, `runtime/menu_focus.rs`**, presentation only (no sim state, nothing in `sim_digest`, not in `SimInput`): a click on a plain `Button` is not latched today either, so a pad press is equal to a click in that respect.

1. **Marker with the layer stored at spawn (architect S2).** `MenuFocusable { layer: MenuLayer }`, `MenuLayer::{Base, Overlay}`, inserted by the two scene-loader arms (`Button`, `IconButton`) only, with the layer taken from whether the loader is spawning an overlay. No ancestor walk per press; phase 4 adds `MenuLayer::Window`. Inventory slots and slot-menu rows are untouched. No per-button RON field in phase 1 (`focusable: false` arrives in phase 2).
2. **Our own focus resource (D1).** `MenuFocus` (a `Shared` owner in phase 1; the owner key is the phase-3 seam) holds the focused `Entity`, a `visible` flag, the remembered base focus, and the activation pulse timer. Bevy's `InputFocus` / `InputDispatchPlugin` are not used.
3. **Layer rule (pure function, unit-tested).** The navigable set is the `MenuFocusable` entities whose layer is `Overlay` when any overlay root exists, otherwise those whose layer is `Base`. A button outside the active layer is never reachable.
4. **Navigation input seam (architect A4).** `NavInput::{Move(CompassOctant), Activate, Cancel}`. Phase 1 produces `Move` from the d-pad and the arrow keys and `Activate` from South and Enter / Space (`Cancel` is declared, produced in phase 2). The focus logic only consumes `NavInput`; the stick (phase 2) is another producer.
5. **Candidate search.** Collect the active layer's visible, non-empty buttons on the origin's `ComputedUiTargetCamera` as `FocusableArea`s, **sorted by position (top-to-bottom, then left-to-right), then by spawn order, never by `Entity` order**, and call `find_best_candidate`.
6. **Default focus and `default_focus` (D3).** New optional scene field `default_focus: "<button id>"` on the scene (`GameSceneV2`, resolved against the scene's `UiNodeId`s; an overlay scene uses its own field; authored without `Some(...)`). Fallback order when focus must be (re)chosen: the remembered base button if still valid, then the active scene's `default_focus`, then the top-left-most button. An unknown id warns once and falls back. `ironhold validate`: the id must exist and be a `Button` / `IconButton` (walk with `walk_ui_nodes`). Add it to `character_select` (the character buttons, not Back) and `options` in `3rd_person_game_demo`.
7. **Focus lifecycle** (`menu_focus_sync_system`): if focus is `None`, despawned, or outside the active layer, choose per step 6. When an overlay opens, save the current base focus; when it closes, restore it (D5).
8. **Driver** (`menu_nav_system`, `CaptureSet::Ui`, placed **right after `global_input_system` and before `unclaimed_gamepad_trigger_system`**, same inspector-open skip): reads, on every connected `Gamepad`, d-pad and South `just_pressed`, and the keyboard arrows and Enter / Space `just_pressed`, produces `NavInput`, and acts only in a **menu context** (D2). **While the ring is hidden, the first navigation input of any kind (a direction or an activate) only shows the ring** and does nothing else. A direction moves focus; an activate writes `UiEvent::ButtonPressed(trigger)` from the focused button's `UiAction`, exactly the event a click writes, and starts the pulse. It never touches `Interaction`.
9. **Menu context (D2).** Navigation is active when `SimClock::is_held(PauseHold::Menu)` **or** no live player exists (start menu, character select, game over, lobbies, a flycam-only scene). HUD buttons while a player is in play and non-pausing overlays (`map`, `character_stats`) stay mouse-only in phase 1, so gameplay keeps the d-pad, South and the arrow keys.
10. **Join-press consumption (D4).** The driver records the pad buttons it consumed this frame (`MenuInputConsumed`: pad `Entity` + `GamepadButton`, cleared at the start of the driver each frame) whenever it consumes a press in a menu context, including the press that only shows the ring. `unclaimed_gamepad_trigger_system` skips a consumed (pad, button). Outside a menu context nothing is consumed and join works as today.
11. **Focus visual (D5).** Bevy `Outline` (no layout change; works on `Button` and `IconButton`) on the focused node, bright yellow, 3 px (`Val::Px`, so it follows `UiScale`), contrasting with both the grey fill and the black border, shown only while `MenuFocus.visible`. Set visible by any pad or keyboard navigation input; hidden by a mouse move or click. A mouse hover moves the focus to the hovered button. **Activation pulse:** the ring brightens or thickens for about 0.1 s (`Time<Real>`) on a pad or keyboard activate; the menu-focus system owns the `Outline`, so there is no second writer of `BackgroundColor`. Existing hover and pressed colours in `button_system` are untouched.
12. **Schedule.** The new systems join the `CaptureSet::Ui` chain (`schedule_order_tests` must stay green); the focus visual runs in `Update`.
13. No `Action`, no new `UiEvent` variant, no dependency. Schema change: one optional scene field (`default_focus`); run the step-6 `query actions` check.

## Decisions (Frank, 2026-12-24: "i agree with recommendations")

1. **D1 Focus resource:** our own `MenuFocus` (owner-keyed, one `Shared` owner), not Bevy's `InputFocus`; keep Bevy's pure `find_best_candidate`. Reason: phase 3 per-owner / per-split-camera focus does not fit one global `Option<Entity>`; `InputFocus` also needs `InputDispatchPlugin`, which starts focus on the window.
2. **D2 When navigation is active:** menu context only (`Menu` hold, or no live player). Alternatives (b) always and (c) overlays only rejected. A scene `menu_navigation: Auto | On | Off` comes in phase 2 for a non-pausing overlay.
3. **D3 Default focus:** optional scene field `default_focus` in phase 1, fallback remembered base focus, then `default_focus`, then top-left. A text heuristic ("skip Back") rejected as fragile.
4. **D4 South vs join:** the menu consumes the press (required by `local_coop_demo` room8).
5. **D5 Feedback and focus memory:** pad / keyboard activation pulses the focus ring (about 0.1 s, not `BackgroundColor`); an overlay close restores the previously focused base button.
6. **D6 Keyboard and exits:** arrows and Enter / Space in phase 1; shop and container close move into phase 2 with `cancel`; phase 1 documents the interim exit (a `global_claimed_gamepad_bindings` entry such as `"East": "close_shop"`). **Amended by R1/R4 below:** Space is not an activate key; the interim exit example uses `Select`.

### Step-4 review decisions (Frank, 2026-12-24: "i accept the recommendations")

Review: alignment, architect, debug-detective, UX, wasm-perf, one cross-read round. Blocker found: flycam-only scenes counted as a menu context, so Space (activate key and default flycam "up") pressed a scene's only button (Quit in `terrain_demo`, `custom_materials`).

- **R1 (amends D2): `menu_navigation: Auto | On | Off` joins phase 1** (optional scene field, default `Auto`; `Auto` = Menu hold, or no live player and no live flycam camera; `Off` never navigates; `On` always; an overlay's field applies while it is the active layer). Phase 2 keeps stick navigation and `cancel`.
- **R2: a button-less overlay blocks navigation.** "Overlay open" is decided by `OverlayEntity` roots; with no overlay button nothing is navigable and nothing is consumed (a non-blocking overlay uses `menu_navigation: On` on the base scene or `Off`).
- **R3: keyboard-bound keys:** document that a key bound in `scene_key_bindings` / `global_key_bindings` to Enter or an arrow also presses the focused button, plus a `validate --strict` warning for a scene with buttons that binds one. Claimed pad bindings skip a menu-consumed press (like the unclaimed ones).
- **R4: interim exit example is `"Select": "close_shop"`** (East is the default run button). Phase 2 `cancel` must claim its button only while a window is open.
- Fixes without a question: a live flycam counts as play; Space dropped as activate (Enter, NumpadEnter, South stay); on leaving the menu context clear focus, hide the ring and drop `remembered_base`; sync early-outs outside a menu context with guarded writes (no `shared_mut()` unless a field changes), pulse countdown moved into the sync system, visual system `run_if` changed; `default_focus` id looked up only in the active layer; mouse-move threshold about 2 px; validate message lists the valid ids; validate `--strict` warning for duplicate button ids in a scene; docs: first press only shows the ring; test for the unknown-`default_focus` warning.
- Backlog (not this feature): input table across layers (incl. keys), `MenuRole` bindings, styled button states, `default_focus` that follows state, per-layer focus stack, layer marker components (phase 4), skip clipped buttons, `vol_100` start following the current preset.

## Tasks

- [ ] `MenuFocusable` / `MenuLayer` marker, inserted by the two loader arms with the layer
- [ ] `runtime/menu_focus.rs`: `MenuFocus`, `NavInput`, `MenuInputConsumed`, pure layer rule, candidate collection and sort, default-focus choice; `menu_focus_sync_system`, `menu_nav_system`, focus visual and pulse, hover-moves-focus
- [ ] `unclaimed_gamepad_trigger_system` skips consumed (pad, button); chain order in `lib.rs`; confirm `bevy::input_focus` pure items import with no Cargo change
- [ ] Schema: scene `default_focus: Option<String>` (+ `schema/CLAUDE.md` note); CLI `validate` check; `character_select` and `options` in `3rd_person_game_demo` set it (pick the button a player would expect on options and say which)
- [ ] Tests (below), then `ron_lint` / `ron_validation` re-run after any `assets/projects/` change
- [ ] Docs: `docs/20_data_formats.md` (UI section "Gamepad and keyboard navigation": zero RON, default focus and `default_focus`, ring behaviour, **"Mouse-only in v1" list** covering HUD buttons while a player is in play, non-pausing overlays, shop, inventory, container, dialogue choices, and the interim exit binding), `docs/15_authoring_tools.md` validate row, `docs/dev/menu_focus.md` (layer rule, menu context, consumption, schedule, the `NavInput` and owner seams), `runtime/CLAUDE.md` rule, `schema/CLAUDE.md`, `docs/STATUS.md`
- [ ] Playtest mapping verified by grep (below)

## Tests

- Pure unit tests: layer rule (base only, overlay present), default-focus order (remembered, `default_focus`, top-left; unknown id), candidate sort (position then spawn order; no `Entity` order), candidate filters (empty node, hidden, other camera).
- Integration tests (headless harness; inject `Gamepad` / keyboard presses like `first_person_tests.rs`): the first press while the ring is hidden only shows the ring (focus unchanged, no `UiEvent`); d-pad down then moves focus on a 3-button scene; South emits exactly `UiEvent::ButtonPressed(trigger)`; an overlay opening restricts focus to the overlay and the base buttons are unreachable; overlay close restores the previous base focus (and falls back when that button is gone); a `SetUiVisible` hidden button is skipped; an inventory slot `Button` (no `UiAction`) is never focusable; menu-context gate (ignored while playing with a live player and no hold; active under the `Menu` hold and on a player-less scene; flycam-only scene counts as no player); South in a menu context does **not** fire a `scene_unclaimed_gamepad_bindings` join (room8 shape) and outside a menu context it still does; the pad press does not alter `Interaction`; the activation pulse starts and ends; `default_focus` resolves, warns once on an unknown id; `validate` fixture for an unknown / non-button `default_focus`; `determinism_lint` and `schedule_order_tests` stay green; golden digests unchanged (no `DIGEST_FORMAT_VERSION` bump).

## Acceptance criteria

- Given `primitive_world` loaded with a pad, when the start menu shows and I press a d-pad direction, then the ring appears on Play without moving; the next press moves it; South on Play starts the game.
- Given the game is running, when I press Start and the pause overlay opens, then Resume is focused, only the overlay's buttons are reachable, and South resumes; after it closes, focus is restored.
- Given `3rd_person_game_demo` character_select, when I press South after the ring shows, then a character is chosen, not Back.
- Given gameplay with a live player and no menu, when I press the d-pad, South or arrow keys, then no ring appears and gameplay input is unchanged.
- Given `local_coop_demo` room8 with the pause overlay open, when a free pad presses South, then the focused button activates and nobody joins.
- Given a mouse, when I click or hover a button, then it behaves as today (hover also moves focus) and the ring hides on a mouse move.
- Only three `assets/projects/` files change: `default_focus` in `3rd_person_game_demo` `character_select` and `options`, and (added after the first playtest, 2026-12-25, Frank: yes) `global_claimed_gamepad_bindings: { "Start": "toggle_pause" }` in `3rd_person_game_demo.project.ron` (that project had no pad pause, so its pause menu could not be reached with a pad).

## Playtest mapping (verify each by playing; not from memory)

| Project | Check |
|---|---|
| `primitive_world` (pad) | start menu: first d-pad press shows the ring on Play, next moves to Quit, South on Play starts; Start opens pause with Resume focused, South resumes and focus is restored; game over: "Try Again" / "Quit Game" reachable; ring pulses on a press; keyboard arrows + Enter work |
| `3rd_person_game_demo` (pad) | `start_menu`, `character_select` (default focus is a character, not "< Back"), `options` (6 buttons across rows: geometry order feels right, `default_focus` button), `pause` |
| `local_coop_demo` room8 (two pads) | pause overlay open, a free pad presses South: the button activates, nobody joins; while playing, the d-pad / South do gameplay input |
| `local_coop_demo`, `first_person_starter` pause | Resume reachable by pad; any player's pad navigates in v1 (phase 3 adds an owner) |
| `3rd_person_game_demo` merchant / container (pad) | open with West: documented as mouse-only in v1; add `global_claimed_gamepad_bindings: { "Select": "close_shop" }` to the demo's project RON locally (not shipped), then Select closes the shop |
| `ui_demo` (5 buttons) | geometry navigation between buttons of a flat layout (menu context applies only without a player) |
| mouse | click and hover unchanged; hover moves the focus; the ring hides on a mouse move |
| web build with a real pad | no phantom duplicate pad moves focus twice; the first press after the page wakes only shows the ring |

## Redesign candidates (not in this feature)

- Styled button states (normal / hover / focused / pressed) replacing the hard-coded colours in `button_system`; a common `Activated` message for the windows that read `Interaction` themselves (phase 4).
- Recording UI events (clicks and pad presses) in `SimInput` for replay.
- One input-layer-aware binding table merging `global_claimed` / `global_unclaimed` / `scene_unclaimed` bindings with menu consumption (replaces `MenuInputConsumed` long term), and a shared input-layer stack with the Escape/cancel item.
- Scene field `menu_navigation: Auto | On | Off` and a stick-to-direction quantiser with hysteresis (phase 2); per-seat focus owner (phase 3).
- Per-menu focus memory (returning from an options overlay focuses the button that opened it).
