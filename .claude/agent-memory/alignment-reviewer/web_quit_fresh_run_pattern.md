---
name: web-quit-fresh-run-pattern
description: Traps found reviewing QuitSupport/requires_quit/ClearInventory (2026-12-25) - run-start rules run before the player exists, per-run reset lists miss modifiers, Quit reached by paths other than a button rule
metadata:
  type: project
---

Reviewed at `feature/pause_main_menu_web_quit` (2026-12-25). Check whether these were fixed before citing them.

- **A `scene.ready` rule runs before a `Spawn`ed or terrain-deferred player exists.** Any action guarded on `primary_player_id()` can be a silent no-op at run start; it only works on a second run because the stale `PlayerInventory.player_spawn_id` fallback survives. Tests that spawn the player first hide it.
- **"Fresh run" reset lists:** global stat modifiers (`ApplyModifier`) survive a Replace load; `SetStat` does not clear them. `primitive_world` has four. Delayed events, queued spawns and merchant stock are cleared by the engine.
- **`Quit` is reachable without a button rule:** key bindings (`"Escape": "quit"` in 3 demos), a transition into a state with `Quit` in `entry_actions`, behaviors, dialogue. `quit_button_unhandled` only sees `ui.button_pressed` bindings in `state_machine.ron`.
- **Docs sweep for an Action semantics change:** docs/20 action table, docs/30 (three separate `Quit` lists), README, STATUS, `assets/projects/CLAUDE.md`.

**Why:** the engine has no session/new-run concept, so each project hand-lists its resets.
**How to apply:** for any run-start action, ask "does it need a player entity, and does one exist yet?". Related: [[real-pause-pattern]], [[restriction-lift-doc-sweep]].
