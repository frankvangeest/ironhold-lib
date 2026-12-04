---
name: sim-hidden-marker-plan-review
description: R1b GameplayHidden plan review (2026-12-04) - what "hidden" means for targeting/NPC, which shipped hide/show paths are real, playtest mapping errors, doc lines to change
metadata:
  type: project
---

Plan: planning/features/sim_hidden_marker.md (planned at bf8b647). Plan-reviewed 2026-12-04, verdict Needs-work (small).

Facts verified in assets (reuse for impl review):
- Corpse swap does NOT hide the monster: dead state -> Spawn corpse + SetDespawnTimer(1.0) on the monster. Target clears via
  registry-despawn, not hidden. The dead monster stays targetable for ~4 s (by design).
- 3rd_person_game_demo target_next is "KeyT", not Tab. Corpses are click_selectable only (not targetable).
- stats_demo / primitive_world attack dummies are NOT targetable/click_selectable -> R1b changes nothing there.
- Real hide/show + targeting paths: local_coop_demo click_target_test (targetable+click_selectable, rooms 3/9/10, hides 5 s),
  first_person_starter training_dummy (aim_target crosshair, hides 3 s). Both are Primitive (no animation_policy).
- No shipped SetEntityVisible(false) on an animation_policy entity -> reveal-guard fix has no playtest path.
- All 3 monster behaviors run SetEntityVisible(true) in `alive` entry at spawn: inserts Visibility::Visible during the guard
  window (likely bind-pose flash; NPC already acts today) - needs verification; inverse of decision 2.
- Only 3rd_person monsters are NPCs behind the animation guard (primitive_world NPCs are Primitive).
- docs/20 ~2068 says a 404 animation_policy leaves the entity "permanently hidden" but a 5 s failsafe force-reveals.

Doc lines to change: docs/20 511, 2083, 2084 (targetable row has no hidden rule), 2359, 4048, NPC rows; docs/30 120, 216, 738,
495 ("nearest visible player" = sight, ambiguous), 972, 1188-1193 (names Visibility::Hidden).

Redesign candidate: one presentation system derives Visibility from GameplayHidden + awaiting_reveal + OwnBodyHidden.

**How to apply:** at impl review re-check the doc list, the playtest lines above, and whether SetEntityVisible(true) still
force-reveals during the guard window. Related: [[interact-nearest-only-plan-review]], [[d4-spawnid-tiebreak-plan-review]].
