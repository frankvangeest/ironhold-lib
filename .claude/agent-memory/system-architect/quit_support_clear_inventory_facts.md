---
name: quit-support-clear-inventory-facts
description: pause_main_menu_web_quit code review (2026-12-25) - player entity is absent when a run-start rule executes, player_spawn_id fallback, gold survives a run, QuitSupport polarity and replay impact
metadata:
  type: project
---

Reviewed `5e1f226..b664642` (`feature/pause_main_menu_web_quit`).

- **The player usually does not exist when a `scene.ready:<level>` rule executes** if a rule spawns it: `global_on` actions run before the
  state's `on:` `Spawn`, and a spawn is queued and drained later. `primary_player_id` then only answers through `player_spawn_id`, which
  only `Action::Spawn` sets (None for scene-placed players). Any action guarded by "is there a player" silently no-ops in a run-start or
  start-menu rule. `PlayerInventory` is a resource: bag actions (`AddItem`, `RemoveItem`, `TransferItem`) need no player.
- Tests that `spawn_player` before writing `SceneEvent::Ready` hide this order.
- `3rd_person_game_demo` gold is a global stat (base 200): coins become a stat, so clearing the bag does not clear money.
- `AppOptions::default().quit_supported` is false while `QuitSupport::default()` is true (opposite polarity).
- `Quit` with `QuitSupport(false)` emits a `GameEvent`, so native and web runs of one input stream can diverge in `LogicState`.

**Why:** these were not visible from the diff alone and will recur for new run-start actions and runner flags.
**How to apply:** for a new action meant for run start, check it with no player entity. For a new runner flag, check default polarity and
whether it feeds the rules. See [[item-system-facts]], [[replay-seam-facts]], [[real-pause-review-facts]].
