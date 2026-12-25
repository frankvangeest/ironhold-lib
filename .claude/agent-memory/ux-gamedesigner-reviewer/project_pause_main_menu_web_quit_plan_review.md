---
name: pause-main-menu-web-quit-plan-review
description: Pause/game-over "Main Menu" + web-safe Quit plan review (2026-12-25) - Quit freezes the web page; recommended no-op+event plus a hide_on_web button flag; check run state (score, stats, bag) resets on return
metadata:
  type: project
---

Plan-review of `planning/features/pause_main_menu_web_quit.md` (d7b337b). `Action::Quit` writes `AppExit` only, which freezes the page on web.

Positions taken:
- Web Quit: a no-op that raises `app.quit_unsupported` is right for the engine, but a start-menu Quit that does nothing is a dead button for web players. Recommended a `hide_on_web: bool` on `Button`/`IconButton` (bool house style), set on the demos' Quit buttons, plus a `--strict` warning when a reachable Quit has neither `hide_on_web` nor a binding for the event.
- Existing menu wording: start "Play"/"Quit", pause "Resume"/"Quit Game" (3rd_person also "Toggle Mute"), game over "Try Again"/"Quit Game". "Main Menu" fits.
- `local_coop_demo` / `first_person_starter` start in gameplay (no start menu), so "Main Menu" would mean "restart": leave them out.
- Playtest must check that score, stats and the player's bag reset on a second run after Main Menu (the bag is a project-level resource).

Impl review (2026-12-25): field shipped as `requires_quit` (not `hide_on_web`). Open findings raised then, verify before repeating: run-start reset lists missed the global `gold` stat (3rd_person) and active modifiers / mana (primitive_world); `ClearInventory` has no docs/20 row; "no layout gap" is untrue for `position:`-placed buttons; web Escape -> quit in three flycam demos does nothing and strict validate only scans buttons.

**Why it matters:** `LoadedStats` (values and active modifiers) is global, so "a clean run" always needs a stat-by-stat check against `stats.ron`.

**How to apply:** for any "new run" work, diff the reset list against stats.ron, modifiers, variables, bag, bar assignments. Also check the event and field names in the docs/20 action table and the Button table, the demo bindings, and the reset-on-return checks. Related: [[menu-focus-core-plan-review]], [[real-pause-plan-review]].
