---
name: co-op-ties-player-index-plan-review
description: R2 plan-review (2026-12-06) - player ties by player_index; hot-join next_slot = live count so authored index gaps create a silent shared index; doc surfaces that go stale
metadata:
  type: project
---

Plan `planning/features/co_op_ties_by_player_index.md` (R2 of the D4 redesign): NPC detection, `entity.attacked`
attribution and the interact visiting order tie by `(player_index, SpawnId)` instead of SpawnId.

Key facts verified at review:
- `JoinPlayer` sets index = `ActiveSplitSlotCount + queued joins` (count-based, NOT "lowest free index"). Scene
  players authored with a gap (0 and 2, or 1 and 2) make the next joiner DUPLICATE an index. No runtime warn
  (own_viewport_only modulo warn is scene-load only) and `duplicate_player_index` validate is entities-only, so it
  is silent. Contiguous `0..n-1` authored indices are an unstated precondition of hot join.
- room8 (canonical hot-join demo) already sorts correctly by id (`player_01` < `player_02` < `player_p3_grid_N`),
  so the bug is latent: no shipped demo shows the difference; inversion needs a reused join prefab (counter
  digits) or a join prefab key sorting before scene ids.
- Two "primary player" definitions exist: targeting `is_primary_player` (index==0 or missing) vs item
  `pick_primary_player` (lowest index, then id). R2 adopts the latter's shape.
- Other player orderings still by SpawnId: per-player stat threshold events, player behaviors/entry_actions,
  action-bar owner resolution (`.find` = query order on shared index).
- Doc lines that state the old rule for players: docs/30 ~110 (entity.attacked, "player_10 before player_2"),
  ~495, ~505-506 ("in player id order"); docs/20 hot-join step 3 (~3258-3260); docs/20 player_index row (~2094)
  lists readers but not ties.

Follow-up (decision 3, R-B fold-in): I recommended the SEAT model - JoinPlayer takes the lowest free
`player_index` that has a `join_prefab_keys` entry (seat = P-number, viewport slot stays layout-only); count-based
assignment duplicates indices after any hot-leave (players {0,1,3} -> count 3 -> dup 3), so lowest-free is a
prerequisite for hot-leave v2. Scene-load warn on any duplicate; Spawn keeps its authored index if free, else
lowest free + warn; validate: duplicate_player_index -> error (not strict), new check "free seat without join prefab".

Long-term identity follow-up: recommended ONE designer concept, a 1-based `seat` (P1-P4) defined in a scene/project
`seats:` table (prefab, spawn point, inputs, gamepad seed, joinable) instead of prefab `player_index` + `join_prefab_keys`
+ `player_N_start` + per-prefab gamepad_index; rules address players as `p1`..`p4` aliases and a `{player}` actor token;
networking session id is engine-only and maps to a seat. Mixed 0-based (player_index, owner_player, join_prefab_keys)
vs 1-based (P{n} label, player_N_start) numbering is a standing designer trap. R2 must NOT rename (rename once, in
the seat redesign); R2 docs say "P1 before P2 (`player_index: 0` before `1`)".

**How to apply:** when R2 is implemented, check all those doc lines changed; push for a validate check
(contiguous authored indices when join_prefab_keys set) or a join-time warn. Related: [[hot-join-input-prefab-coupling]],
[[npc-attacked-coop-attribution]], [[player-count-change-assumptions]], [[d4-spawnid-tiebreak-plan-review]].
