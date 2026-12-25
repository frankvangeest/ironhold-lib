# Menu focus (gamepad and keyboard navigation of UI buttons)

Phase 1 of the gamepad UI navigation backlog item (`planning/features/menu_focus_core.md`). Code: `crates/ironhold_core/src/runtime/menu_focus.rs`.
Designer view: "Gamepad and keyboard navigation" in `docs/20_data_formats.md`.

## What it is

A presentation and capture-layer feature. Nothing here is simulation state: not in `SimInput`, not in the sim digest. It writes the same
`UiEvent::ButtonPressed(trigger)` a mouse click writes (`button_system` / `icon_button_click_system`), so every state machine works unchanged. It never
touches `Interaction`, never writes `BackgroundColor` (`button_system` owns the colours), and does not use Bevy's `InputFocus` (that needs
`InputDispatchPlugin`, which starts focus on the window, and it is one global `Option<Entity>`). Only Bevy's pure `find_best_candidate`,
`FocusableArea` and `AutoNavigationConfig` are reused.

## Pieces

- `MenuFocusable { layer, order }`: inserted by the two scene-loader arms (`Button`, `IconButton`) only. `layer` is `Overlay` when the scene being
  spawned is an overlay (`LoadSceneOverlay` / `ToggleOverlay`), else `Base`. `order` is the spawn order within the scene (the tie-break of the sort).
  Inventory slots, slot-menu rows and the close buttons of the shop / inventory / container panels are `Button`s without it: mouse-only in phase 1.
- `MenuDefaultFocus(id)`: on a scene's UI root when the scene has a valid `default_focus` (an unknown id warns once at load and is dropped).
- `MenuFocus` resource: one `OwnerFocus` per `FocusOwner` (only `Shared` in phase 1; the owner key is the phase-3 seam for per-seat and per-camera
  focus). Holds the focused entity, the `visible` ring flag, the remembered base focus and the pulse timer.
- `NavInput::{Move(CompassOctant), Activate, Cancel}`: the seam between producers and the focus logic. Phase 1 produces `Move` and `Activate`; the
  stick (phase 2) is another producer; `Cancel` is declared and produced in phase 2.
- `MenuInputConsumed`: the (pad entity, button) presses the driver consumed this frame.

## The layer rule

The navigable set is the `MenuFocusable` buttons of the active layer: `Overlay` while an overlay is open (an `OverlayEntity` root exists, with or without buttons), otherwise `Base`. An open overlay without buttons therefore leaves nothing navigable and nothing consumed. A button outside the
active layer is never reachable. Candidates are visible (`InheritedVisibility`, not `Display::None`), laid out (non-empty `ComputedNode`) and on the
origin's UI camera, sorted by position (top to bottom, then left to right) then spawn order. **Never sorted by `Entity`.** `find_best_candidate` picks the
neighbour; on a tie the first of the sorted slice wins. There is no wrap-around.

## Menu context

The driver acts only in a menu context: the `Menu` pause hold is set (`PauseGame`, so the pause and game-over overlays) or no live player exists
(`CharacterController` query empty AND no live flycam camera, `FlycamCameraMode`: start menu, character select, lobbies). A flying flycam counts as play (its keys are WASD / Space / Q / E). While a player is in play and no hold is set,
gameplay keeps the d-pad, South and the arrow keys and the menu does nothing and consumes nothing (HUD buttons and non-pausing overlays such as `map` and
`character_stats` stay mouse-only). A scene with no navigable button consumes nothing either. The scene field `menu_navigation: Auto | On | Off` overrides the rule (`On` always, `Off` never, `Auto` as above); it is stored on each scene's UI root (`MenuNavigationMode`), and the open overlay's own mode applies while an overlay is open, otherwise the base scene's.

## The first input and the ring

While the ring is hidden the first navigation input of any kind (a direction or an activate) only shows the ring. A mouse move (the frame's summed `MouseMotion` over about 2 px) or click (any mouse button `just_pressed`) hides it; a hover (`Interaction::Hovered`) moves the focus to that button. The ring is an `Outline`
(3 px, bright yellow; 6 px white for about 0.1 s of `Time<Real>` after an activate) written only by `menu_focus_visual_system` and only on change.

## Join-press consumption

`unclaimed_gamepad_trigger_system` (global and scene `unclaimed` bindings, one merged map) skips a (pad, button) in `MenuInputConsumed`, so South on a
focused button does not also trigger a `join` (`local_coop_demo` room8 binds `South: join`). Consumption includes the press that only shows the ring.
Outside a menu context nothing is consumed and join works as before. Claimed-pad bindings (`global_claimed_gamepad_bindings`) skip a consumed (pad, button) too (South on a focused button does not also fire a claimed South
binding); a button the menu does not use, such as Start, still fires.

## Schedule position

`CaptureSet::Ui`, in this order: `global_input_system`, `menu_focus_sync_system`, `menu_nav_system`, `unclaimed_gamepad_trigger_system`,
`button_system`, ... The driver must come before the join trigger (it records the consumed presses the trigger reads). The visual system is in `Update`, runs only when `MenuFocus` changed, and the sync system counts the pulse down (its own write would not re-trigger a `resource_changed` run condition). Outside a menu context the sync system only clears the focus, ring and remembered base focus once (the exit edge) and writes nothing else, so gameplay frames do not mark `MenuFocus` changed.
The driver skips while the inspector is open, like `button_system`. `Gamepad::just_pressed` and `ButtonInput::just_pressed` are legal in the capture layer.

## Focus lifecycle

`menu_focus_sync_system` keeps the focus valid: focus that is `None`, despawned, hidden or outside the active layer is re-chosen: the remembered base
button, then the scene's `default_focus`, then the top-left-most button. When an overlay opens the current base focus is remembered; when it closes
focus returns to it (falling back when that button is gone).

## Later phases (the seams)

Stick navigation with repeat and `cancel` (East / Escape) with shop and container close, `nav` overrides and `focusable: false` (phase 2); per-owner
focus, which pad drives a pause menu in co-op, split-screen per camera (phase 3: the `FocusOwner` key); windows, dialogue choices, `MenuLayer::Window`
(phase 4).
