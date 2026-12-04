---
name: interact-nearest-only-plan-review
description: R1 interact-nearest-only plan review (2026-12-04) - which shipped interactables overlap, hidden-dummy swallow in stats_demo, attack_missed vs hidden, shared-KeyF co-op still multi-fires, 9 doc surfaces
metadata:
  type: project
---

Plan: planning/features/interact_nearest_only.md (planned at 8599d41). Plan-reviewed 2026-12-04, verdict Needs-work (small).

Overlap sweep (horizontal centre spacing vs r1+r2; the player capsule middle sits ~1 m up, so the real reach is a bit smaller):
- stats_demo: 4 shrines AND 4 dummies at 3 m, radius 2 -> clear overlap; the biggest behaviour change. Dead dummies hide 8 s,
  so without the "skip hidden" rule a hidden dummy swallows the press meant for its neighbour (dead state has no interacted handler).
- primitive_world: dummies 3.5 m (marginal overlap), shrines ~3.6 m (borderline); goblins (r 2.5, chase the player) can enter
  the dummy area. primitive_world binds player.attack_missed -> "Miss!" + swing sound, so skipping hidden dummies changes
  silence into "Miss!" there.
- 3rd_person_game_demo: corpses overlap in fights; spawned chest_02_spawned (4,10.5) vs npc_01 (6,6, r 3) ~4.9 m, near-overlap.
  seal_door comment says merchant is "~5.8m" away; real distance is ~7.07 m.
- entity_logic_demo, effect_mayhem_demo, particles_demo main: no overlap; particles2 frost_p2_02/rune_p2_02 marginal.
- local_coop_demo: a single interact_test_prop -> cannot show per-player nearest. Both players default to KeyF, so one physical
  press counts as two presses (one per player): multi-fire survives in co-op.

Doc surfaces that must change for R1: docs/20 interactable row (~2082), inputs.interact + gamepad_interact rows (~2298, ~2305),
SetEntityVisible row (~4048); docs/30 attack_missed (~100), entity.interacted (~104), "When two things tie" (~495, ~502-506),
table row (~923), corpse key note (~1177-1180); STATUS.md ~57/116. docs/30 ~972 already ASSUMES hidden = not interactable.

Impl review 2026-12-04: every doc surface above landed, no stale "fires every"/"keep apart" text left. Open: room2 aid uses ONE
interact_status variable, so a shared-KeyF press by both players overwrites in the same step (only the 2nd player's box shows);
suggested per-box counters. Residual: corpse hidden at spawn by animation guard IS interactable (marker is sim-owned).

**How to apply:** at impl review, check the doc list above, the attack_missed/hidden decision, and the stats_demo playtest.
Related: [[d4-spawnid-tiebreak-plan-review]], [[dialogue-system-doc-gaps]], [[panel-world-blocking]].
