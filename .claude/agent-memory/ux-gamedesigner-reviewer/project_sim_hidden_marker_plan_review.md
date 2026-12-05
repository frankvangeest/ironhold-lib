---
name: sim-hidden-marker-plan-review
description: R1b GameplayHidden plan + impl doc review (2026-12-04/05) - what "hidden" means for targeting/NPC, which shipped hide/show paths are real, NPC death-drop trap, doc lines still open
metadata:
  type: project
---

Plan: planning/features/sim_hidden_marker.md (planned at bf8b647). Plan-reviewed 2026-12-04 (Needs-work small); impl docs reviewed 2026-12-05.

Facts verified in assets/engine (reuse):
- Corpse swap does NOT hide the monster: dead state -> Spawn corpse + SetDespawnTimer(1.0). Target clears via registry-despawn.
- 3rd_person_game_demo target_next is "KeyT". Corpses are click_selectable only.
- No shipped project hides an NPC with SetEntityVisible(false) (only dummies, gems, click_target, training_dummy). NPC hide rules are doc-only.
- A hidden NPC's driver drops hits (entity.attacked), deaths (npc.dead / stat.{id}.health.depleted) and npc.revive drained that tick.
  So hiding an NPC in its own `dead` entry (same list as npc.dead) drops the death -> NPC never enters Dead, later npc.revive is a no-op.
  The R1b doc "Trap" advises hiding "only from its own death flow" = walks into this. Pre-existing (old Visibility check did the same).
- SetEntityVisible(true) inserts Visibility::Visible immediately, overriding the loading guard (bind-pose flash risk); monsters'
  alive entries + docs/20 ~3926 example do it at spawn.
- docs/20 ~2068 "404 policy = permanently invisible" is CORRECT: failsafe timer is only stamped after the policy loads
  (awaiting_reveal_since None at spawn). My earlier plan-review claim that it was stale was wrong.

Still-open doc items after impl (2026-12-05): docs/30 495 "nearest visible player" unchanged; docs/30 216/738 "skipped by NPC AI" reads
as NPCs ignore hidden players (opposite); docs/30 1188-1193 names GameplayHidden/target_auto_clear_system; docs/20 2068 says
"targeting does not wait" but click/crosshair do; NPC section (docs/20 ~3433) has no hidden rule; STATUS.md 108 lacks skip list.

Redesign candidates: one presentation system derives Visibility (R-a); NPC queues should survive while hidden or death should
apply regardless of hidden; SetEntityVisible(true) should respect awaiting_reveal.

**How to apply:** any future SetEntityVisible / NPC / targeting doc change: re-check these lines. Related: [[interact-nearest-only-plan-review]], [[d4-spawnid-tiebreak-plan-review]].
