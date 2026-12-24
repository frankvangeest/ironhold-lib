---
name: menu-focus-facts
description: Gamepad UI navigation plan-review facts (2026-12-24, 1b12a83) - bevy_input_focus 0.18 crate is in default_app but InputDispatchPlugin is NOT in DefaultPlugins; find_best_candidate is pub and pure (first-in-slice wins ties); room8 binds South=join as a SCENE unclaimed binding
metadata:
  type: project
---

Verified at `1b12a83` (2026-12-24) reviewing `planning/features/menu_focus_core.md`:

- `bevy_input_focus` 0.18 is compiled in through bevy's `default_app` feature (`bevy-0.18.0/Cargo.toml` ~2440), re-exported as
  `bevy::input_focus`. But `InputDispatchPlugin` (which inits `InputFocus`/`InputFocusVisible` and sets the initial focus to the primary WINDOW in
  PostStartup) is not part of DefaultPlugins: using `InputFocus` means init_resource or adding that plugin (then focus starts on the window entity).
- `navigator::find_best_candidate(origin, CompassOctant, &[FocusableArea], &AutoNavigationConfig)` is pub and pure; ties go to the FIRST
  candidate in the slice (`score < best`), so the caller's sort order decides ties. `FocusableArea { entity, position (centre), size }`.
- The `CaptureSet::Ui` chain (`lib.rs` ~343-352): global_input_system -> unclaimed_gamepad_trigger_system -> button_system ->
  icon_button_click_system -> inventory_slot_click_system -> bar_assign_click_system. A pad-nav driver that should consume South before a join
  binding must sit before `unclaimed_gamepad_trigger_system`.
- `local_coop_demo` room8 binds `scene_unclaimed_gamepad_bindings: { "South": "join" }`; the executor runs JoinPlayer in the control tick, so a
  join can happen while paused. An unclaimed pad pressing South on a pause menu would both activate and join.
- primitive_world `paused` and `game_over` states both run `LoadSceneOverlay(..) + PauseGame` (Menu hold); `map`/`character_stats` are
  `ToggleOverlay` without a pause.

Related: [[panel-input-blocking]], [[ui-hover-and-tooltip]], [[gamepad-input-pattern]]
