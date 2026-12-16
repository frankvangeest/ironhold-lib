# Gamepad navigation of the UI

_Investigation note (read-only research by a Claude agent, 2026-12-16; found at `86f9b18`). Written after the S1b-1b play-test (Frank: menu not navigable with a pad, camera-stick drift, camera should stay behind the character in `primitive_world`). Claims marked unverified in the text were not checked. Frank accepted the recommendations on 2026-12-17; the accepted decisions are listed here and the work is split into the backlog items named below. Each item needs its own plan and `/plan-review` before code._

**Decisions (Frank, 2026-12-17):**
- Accepted: Bevy auto-navigation plus our own pad and keyboard driver; every `Button` focusable by default (no RON edits for existing projects); optional `focusable`, `nav`, scene `default_focus`, `cancel`; any pad drives the menu in v1 (per-seat ownership later); shop, inventory and other self-reading windows not in v1.
- Phase 0 (one line, do with the camera item): `"Start": "toggle_pause"` in `primitive_world.project.ron` `global_claimed_gamepad_bindings`.
- Backlog item: `Gamepad UI navigation` (phases 1-4).

---

Read-only investigation. Paths are relative to `C:\workspace\frank\projects\Ironhold\ironhold-lib`. "Verified" = read in code; "Unverified" = from memory/web.

## Summary

- There is no gamepad-to-UI path at all, and no keyboard one either. A button fires only when Bevy's mouse/touch hit-test (`ui_focus_system`) sets `Interaction::Pressed`; `button_system` (`crates/ironhold_core/src/lib.rs:698-734`) turns that edge into `UiEvent::ButtonPressed(trigger)`. No focus, selection, or neighbour concept exists (grep for `InputFocus`, `DirectionalNavigation`, `AutoDirectional`, `TabIndex` in `crates/` finds nothing).
- Bevy 0.18.0 (Cargo.toml:12) already ships what is needed and it is already compiled in (bevy_ui depends on bevy_input_focus; Cargo.lock lists it): `InputFocus` resource, `AutoFocus`, `DirectionalNavigationMap` (manual edges), `AutoDirectionalNavigation` component + `AutoDirectionalNavigator` param in bevy_ui (geometry-based, per target camera), `InputFocusVisible`. It does NOT bind any gamepad button to "navigate/activate": that mapping is hand-written (the Bevy example does it).
- Second, independent gap: `primitive_world.project.ron` has no `global_claimed_gamepad_bindings`, so a pad cannot even open the pause menu there (only `"Escape": "toggle_pause"`, line 22). `first_person_starter` and `local_coop_demo` do have `"Start": "toggle_pause"`. So Frank's observation is two bugs: pad cannot open pause, and pad cannot drive any menu (start menu has no player yet, so no pad is "claimed").
- Recommendation: a small engine-owned "menu focus" layer, built on Bevy's `AutoDirectionalNavigation` + a hand-written pad/keyboard driver that emits the same `UiEvent::ButtonPressed` as a click. Default-on with zero RON for the common case (every `Button` focusable, auto neighbours, first button auto-focused when a menu appears, Cancel closes via a designer-declared trigger). Opt-outs and overrides as small optional RON fields.
- Determinism: pad-driven UI events enter the same capture layer as clicks (`CaptureSet::Ui`, once per rendered frame, before the tick). They are not new nondeterminism relative to mouse clicks, but they are not recorded in `SimInput` either (clicks on `Button` are not latched; only slot clicks are). Pause freezes the sim, not the capture layer, so the menu keeps responding while paused. Identical to today's mouse path.

## Current state (file:line, verified)

UI input today
- Button spawn: `runtime/scene_manager/scene_loader.rs:2013-2035` (`Button`, `UiAction::Trigger(trigger)`, `ui.` prefix stripped line 2015). IconButton: `:2036-2075`. `Interaction` is added by Bevy's required components for `Button`.
- Click to event: `lib.rs:698-734` (`button_system`, `Changed<Interaction>`, `Pressed` -> `UiEvent::ButtonPressed`; also recolours hover/pressed at 0.25/0.15 grey, hard-coded, lines 726-731). IconButton: `lib.rs:739-760`. Both skip when the inspector is open.
- Registration: `lib.rs:341-354`, `RunFixedMainLoop`, `CaptureSet::Ui`, chained after `global_input_system` and `unclaimed_gamepad_trigger_system`. Runs every rendered frame, also while paused (docs `crates/ironhold_core/src/runtime/CLAUDE.md` ~l.64: "capture systems that read `Interaction` keep running while held").
- Message: `runtime/messages.rs:5` `UiEvent::ButtonPressed(String)` (single variant). FSM matches `ui.button_pressed:<trigger>` (e.g. `schema/project.rs:133`).
- Overlay/pause: `LoadSceneOverlay` spawns a full-screen `FocusPolicy::Block` + `Interaction` backdrop at `GlobalZIndex(100)` so base UI is not clickable (`scene_loader.rs:1284-1311`). `OverlayEntity` tags it. Pause = FSM state `paused` with `entry_actions: [LoadSceneOverlay(..), PauseGame]`, `exit_actions: [UnloadOverlay, ResumeGame]` (`assets/projects/primitive_world/logic/state_machine.ron`, state "paused"); transitions on `ui.button_pressed:toggle_pause` / `resume`.
- Keys/pad triggers that are not buttons: `global_input_system` (`runtime/input.rs:~25-60`, InGame only, keyboard) and `unclaimed_gamepad_trigger_system` (`input.rs:~100-185`): claimed-pad bindings (`global_claimed_gamepad_bindings`, line ~150-165, works while paused) and unclaimed join bindings (one per tick window). Both fire only in `AppState::InGame` and only for configured button names; they are a trigger list, not a UI-navigation mechanism. Claimed = a pad bound to a live player (`BoundGamepad`); on a start menu no player exists, so every pad is "unclaimed".
- Layout: `ui_panel` (centred flex column, e.g. `primitive_world/scenes/pause.scene.ron`), `Group`, absolute `position`. Panels/windows (inventory, shop, container, slot menu, dialogue choices, action bar) are separate click paths that read `Interaction` themselves (`capabilities/panel_defaults.rs`, `slot_menu.rs`, `bar_assign.rs`, `dialogue.rs:315`), so a generic focus layer must cover them later, not in v1.
- Seat/pad model (S1b-1b): `SeatInputsDef.gamepad: Option<Option<GamepadNumber>>` (`schema/player.rs:490-518`), resolved to `InputMap.gamepad_index` as a one-time seed; `BoundGamepad(Option<Entity>)` is the truth (`docs/dev/gamepad-routing.md`). Backlog already lists the gap: `planning/backlog.md:58` (this item) and `:73` (Escape/cancel layer, "gamepad B").

Bevy 0.18.0 facts (read in `~/.cargo/registry/src/.../bevy_input_focus-0.18.0`, `bevy_ui-0.18.0`)
- `InputFocus(Option<Entity>)` global resource (`lib.rs:95`); `InputFocusVisible(bool)` for showing the indicator (`lib.rs:141`; doc says console UIs keep it always visible); `AutoFocus` component sets focus on spawn (`autofocus.rs`); `TabIndex` + tab navigation (`tab_navigation.rs`); `DirectionalNavigationMap` + `DirectionalNavigation::navigate(CompassOctant)` (`directional_navigation.rs`).
- `bevy_ui::auto_directional_navigation`: `AutoDirectionalNavigation` component and `AutoDirectionalNavigator` param; geometry search among entities with the component, uses `ComputedUiTargetCamera` so it is per-camera (relevant to split-screen) and `InheritedVisibility`. Requires `DirectionalNavigationPlugin` to be added (it only inits the map + `AutoNavigationConfig`). Bevy does not add the plugin to DefaultPlugins (Unverified; no `DirectionalNavigationPlugin` hit in bevy_internal/bevy_ui src). The doc itself notes it treats all tagged entities as one flat set regardless of UI layer, so overlay-over-menu needs us to add/remove the component per active layer (its doc says exactly that).
- `ui_focus_system` writes `Interaction` from mouse/touch each frame (`bevy_ui focus.rs:149-161`), so we must not fake `Interaction::Pressed` for pad presses; emit `UiEvent` directly.
- Web search (Bevy 0.18 release notes and examples "directional-navigation", "auto-directional-navigation", "directional-navigation-overrides") confirms the same: built-in, opt-in, gamepad/keyboard-friendly, input binding left to the app. Sources: https://bevy.org/news/bevy-0-18/ , https://bevy.org/examples/ui-user-interface/auto-directional-navigation , https://bevy.org/examples/ui-user-interface/directional-navigation-overrides/ , https://docs.rs/bevy_input_focus .
- Other engines (Unverified, general knowledge): Godot has `focus_neighbor_*` per Control plus `grab_focus()` and `ui_accept`/`ui_cancel` actions; Unity EventSystem has `Selectable` with automatic/explicit navigation, `firstSelected`, Submit/Cancel axes; console convention is always-visible focus ring, A = accept, B = back, d-pad and left stick navigate with repeat on hold, first item pre-focused, focus remembered when returning to a layer.

## What a gamepad-navigable UI needs (design analysis)

1. Focus model: one `MenuFocus` per input owner. Bevy's `InputFocus` is a single global; fine for a single menu, wrong for per-seat focus. See Decision 3.
2. Drawing focus: a visible state on the focused button (border colour/scale) distinct from hover and pressed. Today hover/press colours are hard-coded in `button_system`; add a focused colour (border) with designer-overridable colours later.
3. Navigation: d-pad and left stick (stick needs deadzone + threshold + repeat; reuse gamepad deadzone work from the drift item), plus keyboard arrows/Tab for free. Auto neighbours by geometry (`AutoDirectionalNavigation`), optional explicit overrides.
4. Activate: South (A) and Enter/Space emit `UiEvent::ButtonPressed(trigger)` exactly as a click (and a pressed flash). Back: East (B) fires a layer's cancel trigger; Start fires the pause toggle via existing `global_claimed_gamepad_bindings`.
5. Pause and overlays: when a `LoadSceneOverlay` opens, focus moves to the overlay's default button and only overlay buttons are navigable (backdrop already blocks mouse); on `UnloadOverlay` focus returns to the previous layer's last focused node. Pause itself needs nothing special because the capture layer runs while paused. State transitions that rebuild the scene (`LoadScene`) clear focus, then auto-focus the new scene's default.
6. Mouse: hover should move focus (so mouse and pad do not fight and the highlight is not stale); pad input makes the focus indicator visible, mouse movement hides it (desktop style) or keep it always on (console style: project option). Do not change what a mouse click does.
7. Multi-seat/split-screen: which pad drives a menu? Menus without a player (start menu, lobby): any pad (first pad that presses a nav button becomes the menu owner, or any pad can drive). Pause overlay in local co-op: the pad that pressed Start owns it (record the pad entity at the toggle), others are ignored, so P2's stick does not move P1's menu. Needs the pad entity to be known at overlay open: `unclaimed_gamepad_trigger_system` already iterates pads and could record "last pad that fired a UI trigger" in a resource. Keyboard is always allowed.
8. Interaction with `claimed`/seat logic: while a menu is open the owner pad must not also steer the character. Pause already freezes movement (sim held). The start menu has no player, so no conflict. A non-paused overlay (map, stats, inventory via `ToggleOverlay`) leaves the sim running, so pad nav must suppress the owner's movement/action input while a focus layer is modal, or those overlays stay mouse-only in v1. `unclaimed` join triggers: a press of A on the start menu would both activate a button and be a join trigger if the project binds "South" to join; document and make the join trigger win only outside a menu layer (decision 4).
9. Reachability: the pad must be able to open the pause menu in `primitive_world`: add `global_claimed_gamepad_bindings: {"Start": "toggle_pause"}` (a RON-only change, one line, same as the two other demos). Note a player-less start menu "Start" press does nothing, fine.

## Options and recommendation

Option A - RON-only workaround (no engine): map pad buttons to the trigger names via `global_*_gamepad_bindings` (e.g. South -> start_game). Pros: free. Cons: no navigation, only fixed shortcuts, unclaimed bindings fire once per frame globally and only for join-style; not a menu. Rejected as the solution; fine for adding Start -> toggle_pause now.

Option B - Hand-written minimal focus layer on our own components (`MenuFocusable`, `MenuFocused`), own geometry search. Pros: full control, per-seat focus easy, no Bevy plugin coupling. Cons: re-implements what Bevy 0.18 ships, more code and tests, more to maintain.

Option C (recommended) - Use Bevy's navigation pieces for the geometry and focus bookkeeping, hand-write only the input driver and the RON surface: add `DirectionalNavigationPlugin`; spawn every `Button`/`IconButton` (opt-out `focusable: false`) with `AutoDirectionalNavigation`; a `menu_nav_system` in `CaptureSet::Ui` before `button_system` reads pad d-pad/stick/South/East + keyboard arrows/Enter/Escape and calls `AutoDirectionalNavigator::navigate`; activation writes `UiEvent::ButtonPressed`. Layer management (which entities carry the component) driven by overlay load/unload. Pros: least code, future Bevy improvements free, matches Bevy guidance, per-camera aware. Cons: single global `InputFocus` (per-seat focus needs one layer of our own on top, see Decision 3); 0.18's auto-nav is flat across layers, so we manage the component per layer; API is new (young) and may change in 0.19 (churn risk is low, our surface is small).

Option D - Virtual mouse cursor driven by the stick. Pros: works for every click path (inventory, slots) without new code. Cons: slow, imprecise, the Bevy docs themselves advise against it, fights the cursor-capture work; good only as a later fallback for the windows (drag/drop).

Recommendation: C, with RON-only Start binding fix immediately.

## Proposed RON surface (minimal)

Button/IconButton (all optional, defaults give the working menu with no edits):
- `focusable: bool` (default `true`).
- `nav: (up: Some("id"), down: ..., left: ..., right: ...)` overrides by node id (default: geometry). Only needed for odd layouts.
- Scene level: `default_focus: Some("resume_button")` (default: first focusable in spec order), `cancel: Some("resume")` (trigger fired on East/Escape in this scene when it is the top layer; absent = B does nothing). `cancel` also resolves backlog item l.73 (Escape/cancel layer) for menus.
- Project level: `menu_focus: (visible: Auto | Always, nav_stick: true, repeat_ms: 250)` and optional `menu_pad: Any | Seat(p1)` for who drives a player-less menu. All defaulted.
- Colours: `focus_color`/`focus_border` on Button (defaults to a bright border), consistent with the existing `color`/`hover_color` style.
- `ironhold validate` checks: `nav` target ids exist, `default_focus` exists, `cancel` trigger is bound (reuse `unreachable_trigger`), a scene with buttons but all `focusable: false` warns.
No change to `ui.button_pressed:<trigger>`: a pad press emits the identical event, so every existing state machine works unchanged.

## Determinism and WASM

- UI actions feed the ActionQueue only through the interpreters; a pad-driven `UiEvent` is the same type as a click. The capture layer runs once per rendered frame before the tick (`runtime/CLAUDE.md`, `docs/dev/40_determinism_and_networking.md:289-293`). Mouse clicks on plain `Button`s are not in `SimInput` today, so a deterministic replay already cannot reproduce menu clicks from `SimInput` alone; pad-driven menu presses are equal in that respect. If replay/lockstep later records UI events, the pad press should be recorded as a `UiEvent` at capture, same as a click (list as a follow-up, not a regression).
- Anything we add must not touch sim state: focus is presentation (components on UI entities), stored outside `sim_digest`. Do not iterate a `HashMap` for navigation order (use geometry + spec order, ties by `Entity` order or spec index).
- Pause: `SimActive` latches per tick (`runtime/sim_tick.rs:33-46`); the capture layer is not gated by it, so pad menus work while paused, and the press that unpauses is delivered the same way as an Escape (`global_claimed_gamepad_bindings` "works while paused").
- WASM: bevy_input_focus has no platform-specific code; `gilrs`/browser gamepad quirks (duplicate pad entries, `docs/dev/gamepad-routing.md`, `GAMEPAD_STABLE_CONNECT_SECS`) matter: nav must read pads through the same sorted/stable set and ignore phantom pads (they report zero, so edge-based input is already safe). A pad that wakes on the web needs a first press; not swallowed by the menu is a thing to test.
- Perf: negligible (a handful of nodes; auto-nav is brute force per press, not per frame).

## Risks

- Per-seat focus vs Bevy's single `InputFocus` (Decision 3). Largest design risk.
- Existing window UIs (inventory, shop, container, slot menu, dialogue, action bar) read `Interaction` directly; they will not be pad-navigable in v1 and need their own phase. A pad player cannot use the shop today at all; this is a known larger gap.
- Modal vs non-modal overlays: map/stats overlays run while the sim runs; pad nav there must suppress movement or stay mouse-only.
- Stick drift: stick navigation will expose the same drift the camera stick shows (backlog item part 2). Nav stick must use a deadzone with hysteresis, and the deadzone work should land first or together.
- Join-trigger collision: South bound to `join` in a project + South as activate on a start menu.
- Bevy API churn: `AutoDirectionalNavigation`/`AutoDirectionalNavigator` are new in 0.18; a 0.19 upgrade may rename. Keep our use behind one module.
- Hover/focus visual conflict with `button_system` hard-coded colours; must add a focused state without breaking current baselines (screenshot baselines for menus change when a default focus ring shows; baselines are re-captured in their own commit).
- Unverified: whether `Interaction` changes on `Changed` for a button that gains focus while the mouse rests on it (only matters for hover-moves-focus); test it.

## Suggested phasing into features

0. Quick RON fix (no engine; can ship now): `global_claimed_gamepad_bindings: {"Start": "toggle_pause"}` in `primitive_world.project.ron`, also confirm the demo's pause path with a pad (document: Start while a player is claimed).
1. `menu_focus_core` (S): add `DirectionalNavigationPlugin`; component marking and layer rule (base scene vs top overlay); `menu_nav_system` (d-pad + keyboard arrows + Enter/South -> `UiEvent`), default focus, focus visual. Tests: layer switch, activate emits the event, overlay hides base focus, determinism lint passes. Works for `primitive_world`, `3rd_person_game_demo` menus.
2. `menu_focus_stick_and_cancel` (S): left-stick nav with deadzone + repeat; `cancel` field and East/Escape (merge with backlog l.73); `nav` overrides, validate checks, docs (`docs/20_data_formats.md` UI section, `docs/dev/` page), `menu_pad` owner rule.
3. `menu_focus_multiseat` (M): per-owner focus, pad-ownership for the pause overlay in `local_coop_demo`; split-screen per-camera nav.
4. Windows (L, later): inventory/shop/container/slot menu/dialogue choices, action bar editing; either via the same layer or a virtual-cursor fallback (Option D).

## Open decisions for Frank

1. Approach: (A) RON bindings only; (B) own focus system; (C) Bevy auto-nav + our driver; (D) virtual cursor. Pros/cons above. Impact: A none for designers but no real menus; B most code/risk; C least code, small API surface, default-on RON; D bad feel. Recommendation: C (+ the one-line Start binding now).
2. Default-on or opt-in: every `Button` focusable by default (recommended; zero RON edits, matches console conventions) vs a `focusable: true` per button. Breaks nothing (events unchanged); only a visible focus ring appears on first pad/keyboard input if `visible: Auto`. Recommendation: default-on, `visible: Auto` (hidden until pad/keyboard used, then shown; mouse hides it).
3. Who owns the menu in split-screen/co-op: (a) any pad drives any menu (simple, P2 can steer P1's pause), (b) the pad that opened it owns it (recommended; needs the opener pad recorded), (c) per-seat focus on seat-specific UI. Recommendation: (b) for overlays, (a) for player-less menus, defer (c) to phase 3 with split-screen UI. Impact: some extra state, no determinism effect.
4. Input conflicts: should the owner pad's gameplay input be suppressed while a non-pausing overlay is modal, and should an unclaimed `join` binding on the same button win outside menus? Recommendation: modal layers consume nav/activate/back; join triggers fire only when no focus layer is active. Needs a short "input layer stack" definition shared with backlog l.73 (Escape/cancel layer).
5. Cancel: designer-declared `cancel:` per scene (recommended, explicit) vs engine-inferred ("first button whose trigger is resume/close"). Recommendation: explicit.
6. Redesign candidates (separate): replace the hard-coded hover colours in `button_system` with a styled button state (normal/hover/focused/pressed, `lib.rs:726-731`); give plain `Button`-reading windows a common `Activated` message instead of each reading `Interaction`; record UI events in `SimInput` for replay; fold `global_claimed/unclaimed_gamepad_bindings` into one input-layer-aware binding table.

## Menus that would exercise it (play-test checklist, verified by grep for `Button((`)

- `primitive_world` (start_menu: Play/Quit; pause: Resume/Quit Game; game_over: Retry/Quit; map and character_stats overlays) - primary target; needs the Start binding first.
- `3rd_person_game_demo` (start_menu, character_select, options, pause, main; 22 buttons) - biggest menu graph, options/character select exercise navigation across rows.
- `local_coop_demo` and `first_person_starter` (pause, with `Start` already bound) - overlay ownership, split-screen/pad ownership.
- `ui_demo` (5 buttons in one scene), `quick_scene` (4), `integration_tests` start_menu (3) - flat layouts; `backend_demo*` sign-in/leaderboard/lobby (8 to 24 buttons, text inputs would need separate handling) - later.
- Checklist: (1) pad plugged before load; start menu: d-pad down/up moves focus ring, A starts; (2) in game press Start: pause opens with Resume focused, B resumes, Start resumes; (3) mouse hover moves focus, click still works; (4) hold stick: repeat, no drift movement at rest; (5) co-op: P2 stick does not move P1's pause menu; (6) web build with a real pad (phantom duplicate pad entries).
