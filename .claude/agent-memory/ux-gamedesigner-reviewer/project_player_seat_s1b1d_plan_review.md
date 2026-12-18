---
name: player-seat-s1b1d-plan-review
description: S1b-1d local_coop_demo prefab rename/merge plan review r1 (2026-12-18) - display_name "Player N" still leaks seat numbers; grid tint = seat label colour; acceptance grep misses unquoted comment names
metadata:
  type: project
---

Plan-review r1 of `planning/features/player_seat_s1b1d.md` (integration a6d35c5). Scope A (Frank): renames + safe merges, 17 -> 12-14 player prefabs, no baseline change.

Findings worth keeping for the impl review:
- `display_name: "Player 1".."Player 4"` stays on the renamed prefabs: a seat number inside the prefab, visible on nameplates (room10 `show_player_nameplate`). The key rename alone does not remove the seat leak.
- Grid tints (`tint_blue/pink/dark_green/red`) match the engine's per-seat P-label palette, so `player_male_green` dropped into seat p1 gives a green body with a blue P1 label: the prefab comment must say which seat the colour matches.
- Plan Design 3 says merging `player_p2` into `player_female` changes main/room2, but docs/20 "Players and seats" says only the lowest seat's `camera:` tuning is read under Shared. Unverified either way: treat it as a gated merge, not a fact.
- Acceptance grep `'"player_p[0-9]'` needs the leading quote removed, or comments like `player_p1_split's` survive.
- `3rd_person_game_demo` already has its own `player_male`/`player_female` keys (different project): docs examples should name the project.

Impl review (worktree player_seat_s1b1d): 14 prefabs, G1+G3 merged (no _blending/_no_camera), no player_p* left, hint uses "hero_green". Open: wide_zoom comment contradicts itself (old "never re-derives radius" vs wheel clamp); "Player 3's character. Its keys..." comments still on grid prefabs; docs/20 ~3312 presents seat-addressed targeting as existing; docs/20 ~299 Spawn("player_male") names no project.

**How to apply:** at the S1b-1d impl review, check display_name handling, the tint/seat comment, the gated-merge outcomes recorded in Tasks, and grep for unquoted old names. Related: [[player-seat-redesign-s1-plan-review]], [[split-switch-prefab-duplication]].
