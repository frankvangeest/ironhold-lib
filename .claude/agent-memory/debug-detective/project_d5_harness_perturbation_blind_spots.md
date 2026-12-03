---
name: d5-harness-perturbation-blind-spots
description: D5 two-App harness perturbs only entities alive at perturb time; a component inserted later re-sorts rows in insertion order (despawn-timer tie is structurally vacuous); runtime spawns have inert path-loaded behaviours
metadata:
  type: project
---

Read from code 2026-12-03 (D5 review, `tests/support/determinism.rs`, `two_app_determinism_tests.rs`); not run.

- P1/P2/P0 are applied once, after setup. Any component the *script* inserts later (e.g. `DespawnTimer` via
  `SetDespawnTimer`) moves its holders into a new table/archetype in **command order**, so a query filtered on that
  component walks insertion order in every App: the perturbation cannot reach it. `s2_two_despawn_timers_expire_on_one_tick`
  passes regardless of whether `despawn_timer_system` is order-dependent.
- Runtime spawns (corpse swap, spawn burst) are never perturbed, and their prefab `behavior:` is path-loaded, which fails
  headless ([[headless-behavior-path-loads-fail]]): corpse/burst-snake FSMs are inert in every App, and the async `Failed`
  removal of `PendingBehavior` is IO-timed (an uncontrolled row shuffle).
- P0 despawns its throwaway entities in reverse, so LIFO reuse hands back the *same indices in the same order*: only the
  generation of the next n spawns changes; pre-existing entities keep their ids.
- P1 with a random seed flips a given pair with p=1/2; a fixed reverse permutation would flip every same-table pair.
- Digest omits `LoadedStats` (global stats), `CurrentTarget`, `NpcAgent.state`, open panels, modifier keys/remaining,
  `regen_cooldown`, `prev_threshold_states`, the watermark (plan asked for most of these).

**How to apply:** when a D5/D4 tie test passes, check that the tied component existed before the perturbation and that
the tied entities were alive (and had their behaviour) at perturb time; otherwise the green is vacuous.
Related: [[query-order-vs-entity-id-perturbation]].
