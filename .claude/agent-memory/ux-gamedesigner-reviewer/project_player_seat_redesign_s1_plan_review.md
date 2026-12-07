---
name: player-seat-redesign-s1-plan-review
description: Plan-review r1 (2026-12-07) of player_seat_redesign_s1 (seats: table) - prefab collapse claim false unless split/party move to the scene; ids, char select, joinable semantics, layouts location undefined
metadata:
  type: project
---

Round-1 plan-review of `planning/features/player_seat_redesign_s1.md` (S1b = designer `seats:` table). Verdict: Needs more design work.

Key findings to re-check in later rounds / at implementation:
- **Collapse claim ("~20 prefabs to one or two") is false as written.** local_coop_demo player prefabs differ by model, tint `material`, `display_name`, `stat_templates`, per-room camera tuning and the first-player-only `split:`/`party:` block, NOT mainly by inputs. Moving only `inputs`/`gamepad_index`/`player_index` collapses ~1-3 of ~19. Real collapse needs `split:`/`party:` on the scene (kills the "first player wins" trap too); ~10 left; ~4 with seat cosmetic overrides + camera tuning off the prefab. See [[split-switch-prefab-duplication]].
- Undefined in the plan: seat player entity id (3rd_person_game_demo and stats_demo hard-code `"player_01"` in ~30 action strings), character select (3rd_person spawns `player_male`/`player_female` via `Spawn(..., id: "player_01", spawn_point: "player_start")`), where named `inputs: "wasd"` layouts are defined, whether `joinable` means "starts empty" or "can be re-joined after leave", list-vs-map shape (positional list makes `duplicate_seat` impossible).
- Plan RON example uses `Some(...)` - violates implicit_some house style / ron_lint.
- gamepad numbering stays 0-based next to 1-based seats -> `(seat p1, gamepad: 0)` off-by-one trap.
- ~12 existing validate rows in docs/15 key off prefab `inputs`/`gamepad_index`/`player_index`/`join_prefab_keys`/`owner_player` and must be re-pointed, not just the 5 new checks.
- Party rooms must not bind look keys; a shared layout used in both party and split rooms leaks look keys.

**How to apply:** in round 2, check each of the above has a decision; verify migration covers every project with a player (≈12 projects incl. blank_project template), not just local_coop_demo. Related: [[hot-join-input-prefab-coupling]], [[player-count-change-assumptions]], [[player-index-owner-player]].
