---
name: menu-focus-core-pattern
description: Gamepad UI navigation phase 1 review (2026-12-24) - runtime/menu_focus.rs, MenuFocusable layer marker, menu context, join-press consumption, default_focus; the overlay-detection and id-lookup traps
metadata:
  type: project
---

Phase 1: `MenuFocusable { layer, order }` only on loader Button/IconButton arms; `MenuFocus` per `FocusOwner` (Shared); `menu_focus_sync_system` + `menu_nav_system` in CaptureSet::Ui (after `global_input_system`, before `unclaimed_gamepad_trigger_system`), visual in Update (sole `Outline` writer). Menu context = `Menu` hold or no `CharacterController`. Consumption (`MenuInputConsumed`) only filters UNCLAIMED pad bindings. `default_focus` scene field -> `MenuDefaultFocus` on the scene UI root (one root per scene); validate `unknown_default_focus`.

Verdict ALIGNED (zero-RON design, activation = same UiEvent as a click).

**Traps found:** "overlay open" = any Overlay-layer BUTTON exists, so a pausing overlay with no buttons leaves the base scene's HUD buttons navigable behind the backdrop; the default-focus id lookup searches MenuFocusable ids of all layers (duplicate id between scene and overlay can resolve to the wrong layer and silently fall back); keyboard nav keys and claimed pad bindings are not consumed (`global_input_system` runs first), so a `scene_key_bindings` on Space/Enter/arrows or a claimed "South" binding double-fires in a menu context (none shipped).

See [[ui-trigger-reachability-pattern]], [[gamepad-hot-join-pattern]].
