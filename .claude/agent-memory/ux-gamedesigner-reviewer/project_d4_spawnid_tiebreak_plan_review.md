---
name: d4-spawnid-tiebreak-plan-review
description: D4 plan+impl review (2026-12-04) - fire-all => HIGHEST id wins panel (only if both handlers in same layer); joined id {prefab}_{n}; "timers" means despawn timers only; docs/20 interactable spacing advice wrong (needs > r1+r2)
metadata:
  type: project
---

Plan: planning/features/d4_spawnid_tiebreak_sim_loops.md (planned at 094eff6). Plan-reviewed and impl-reviewed 2026-12-04.

Non-obvious facts (verified against the D4 branch code; re-verify before reuse):
- `interactable_system` fires for every interactable in range, players and interactables in id order. A second
  `OpenContainer`/`OpenShop` re-targets the open panel, so the panel ends on the id that sorts LAST - but only when
  both handlers live in the same layer: all state_machine.ron actions queue before all .behavior.ron actions, so a
  behavior-driven chest beats a global-rule-driven chest whatever the ids. docs/30 "When two things tie" omits this.
- Corpse ids `{self}_corpse_{new_id}` and no-id `Spawn` ids `{prefab}_{counter}` share one counter (resets on
  LoadScene); hot-joined player id = `{prefab_key}_{counter}` too. The D4 tie section lists corpse + hot-join, not
  the plain no-id Spawn.
- "Several timers that run out together, in id order" is only true for `SetDespawnTimer`; `EmitEventAfterDelay`
  is a plain Vec in queue order (no id). Global/shared stats' threshold events are written BEFORE all per-entity
  ones (IndexMap order), not in id order.
- `npc_hit_relay_system` = "which player the NPC investigates", not kill credit; docs/30 tie bullet says "credited".
- Interactable range = 3D distance from the player's Transform (capsule middle). docs/20 interactable row (~2082)
  advises "at least their radius apart", which still double-fires; correct advice is centres > r1 + r2 apart.
- Every shipped player id is zero-padded `player_01..04`; no co-op project has NPCs, so the co-op tie has no demo.
- `hint_text` is not rendered, so the player gets no cue which interactable a press hits (motivates R1 nearest-only).

**How to apply:** when R1 (nearest-interactable-only) lands, the "id that sorts last wins the panel" text in docs/30
~500 and ~1174 and docs/20 ~2082 must be rewritten. Related: [[npc-attacked-coop-attribution]],
[[same-frame-event-order]], [[panel-world-blocking]].
