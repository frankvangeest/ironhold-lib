---
name: co-op-ties-player-index-plan-review
description: R2 plan+impl review (2026-12-06) - player ties by player_index, lowest-free-index hot join; doc spots that went stale; gap-without-entry trap; lobby_full keyed on viewport count
metadata:
  type: project
---

Feature `planning/features/co_op_ties_by_player_index.md` (R2 of the D4 redesign): NPC detection, `entity.attacked`
attribution, interact visiting order and every "which player" picker tie by `(player_index, SpawnId)` (missing = 0).
`JoinPlayer` now takes the LOWEST FREE `player_index` (live + queued player spawns); camera/viewport slot is the
separate contiguous count. `Action::Spawn` of a player whose index is taken warns and keeps it. Scene load warns on ANY
duplicate index. validate unchanged (`duplicate_player_index` still --strict only).

Impl review findings (2026-12-06 docs review):
- MISSED stale line: docs/20 NPC "Reacting to hits" paragraph (~3445) still said "spawn id that sorts first wins, here
  and when an NPC picks which player to detect" - not on the plan's doc list. Lesson: grep "sorts first" in docs/20 NPC
  section, not just docs/30, for any tie-rule change.
- Trap: lowest free seat with NO `join_prefab_keys` entry refuses the join AND blocks every later seat (authored 0,2 +
  `[None,None,"p3","p4"]` = nobody can ever join). Runtime warn only; no validate check (backlog `join_seat_without_prefab`).
- `coop.lobby_full` fires when the VIEWPORT count reaches 4, not when no joinable seat remains.
- Dev docs still stating the old rule: docs/dev/split-screen-cameras-and-widgets.md ~69-70 ("same next_slot value"),
  player-spawn-sites.md ~61 ("target slot"); CLI validate.rs comment ~1985 says next_slot.
- Mixed "slot"/"seat" wording remains (docs/20 player_index row "player slot ... seat", join_prefab_keys row "Per-slot").

Long-term (unchanged, backlog): ONE designer concept, 1-based seat P1-P4 in a scene `seats:` table; rename once in the
seat redesign, not in R2. Mixed 0-based (player_index, owner_player, join_prefab_keys) vs 1-based (P{n},
player_N_start) numbering is a standing trap.

Related: [[hot-join-input-prefab-coupling]], [[npc-attacked-coop-attribution]], [[player-count-change-assumptions]],
[[d4-spawnid-tiebreak-plan-review]].
