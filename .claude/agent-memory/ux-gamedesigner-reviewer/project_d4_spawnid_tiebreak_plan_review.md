---
name: d4-spawnid-tiebreak-plan-review
description: D4 plan-review (2026-12-04) - fire-for-all + SpawnId order means HIGHEST id wins the container panel; joined-player ids are {prefab_key}_{counter}; stats_demo has real interactable overlap slivers
metadata:
  type: project
---

Plan: planning/features/d4_spawnid_tiebreak_sim_loops.md (planned at 094eff6). Reviewed 2026-12-04.

Non-obvious facts found (verify before reuse):
- `interactable_system` fires for every interactable in range; a second `OpenContainer`/`OpenShop` re-targets the
  open panel. So "fire all in SpawnId order" (decision 4 option A) makes the panel show the id that sorts LAST,
  contradicting a headline "lowest SpawnId wins" for chests.
- Corpse ids are `{self}_corpse_{new_id}` (unpadded counter, resets on LoadScene): byte order puts `_10` before `_9`,
  so "which corpse opens" is deterministic but not predictable by a designer. Naming tips cannot help runtime ids.
- Hot-joined player SpawnId = `"{prefab_key}_{registry.counter}"` (action_executor.rs JoinPlayer arm). Undocumented in
  docs/20 hot-join section. A join prefab whose key sorts before the authored player ids (e.g. `hero_*` vs
  `player_01`) wins co-op ties over P1.
- Every shipped player id is zero-padded `player_01..04`; no co-op project has NPCs (only 3rd_person_game_demo and
  primitive_world have `detection_radius`), so the co-op nearest-player tie has no demo.
- Interactable range is 3D distance from the player's capsule centre, so radius 2.0 reaches ~1.79 m on the ground
  for a 1.8 m capsule. stats_demo shrines and dummies (3 m spacing, r 2.0) have real double-fire slivers;
  primitive_world dummies (3.5 m) overlap by a few cm; primitive_world shrines (3.6 m diagonal) just miss.
- The "fires for every interactable in range" rule is only stated in docs/30 corpse key notes (~1151) and a
  3rd_person main.scene.ron comment; docs/20 interactable row and docs/30 event/trigger tables omit it.
- `hint_text` is not rendered, so the player gets no cue which interactable a press hits.
- docs/30 ~110 already states a tie rule as "sorts first alphabetically (player10 before player2)" - wording must
  be aligned with whatever D4 documents (byte order is not alphabetical, and Windows Explorer sorts naturally).

**How to apply:** on the D4 implementation review, check docs/30 372-380, 644, 646, 110, 897 and the docs/20
`targetable`/`target_next`/NPC rows all say the same tie rule; check the container-panel claim. Related:
[[npc-attacked-coop-attribution]], [[same-frame-event-order]], [[panel-world-blocking]].
