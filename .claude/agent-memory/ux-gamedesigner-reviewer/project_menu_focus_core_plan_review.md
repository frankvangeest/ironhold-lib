---
name: menu-focus-core-plan-review
description: Gamepad/keyboard menu focus phase 1 plan review (2026-12-24) - default focus top-left lands on "< Back" in 3rd_person character_select; room8 uses scene_unclaimed South join; pad dead ends in shop/dialogue
metadata:
  type: project
---

Plan-review of `planning/features/menu_focus_core.md` (1b12a83). Zero-RON focus over `Button`/`IconButton`, geometry navigation, South/Enter activates, overlay layer, menu context = Menu pause hold or no live player.

Verified traps:
- `3rd_person_game_demo/scenes/character_select.scene.ron`: "< Back" at (16,16) is the top-left-most button, so the default focus is Back and the first South press leaves the screen. options.scene.ron: the top button is the "25%" volume button.
- The plan's fact "no shipped project binds unclaimed pad bindings" misses `local_coop_demo` room8 `scene_unclaimed_gamepad_bindings: { "South": "join" }`.
- Pad players can open the shop/container/dialogue (interact = West) but have no pad way to close them until phase 4. Interim: bind a built-in panel trigger (e.g. `close_shop`) in `global_claimed_gamepad_bindings`.
- primitive_world game_over buttons are "Try Again"/"Quit Game".

Impl review (worktree menu_focus_core): default_focus shipped (select_male_button, vol_100), docs section docs/20 ~1650. Open: the interim exit example `"East": "close_shop"` collides with the default gamepad_run (East) and claimed_gamepad_collision; suggest Select; the validate msg could list the scene's button ids.

**How to apply:** at the impl review, check default focus on character_select/options, the room8 South consumption, the docs' "mouse-only in v1" list, and a ring that is revealed by the first press without moving. Related: [[pause-is-cosmetic]], [[ui-trigger-wiring]].
