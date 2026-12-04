# Feature: Interact with the nearest interactable only (D4 redesign R1)

_Status: Done (shipped 2026-12-04; plan-review and code-review round 1 done, Frank accepted every recommendation, playtest passed 2026-12-04)_
_Planned at: `8599d41` (2026-12-04)_

## What

One press of the interact key does one thing: it acts on the **nearest** `interactable` in range of the pressing player (3D distance from the player to the interactable's
origin, `<= radius`). A tie goes to the id that sorts first (D4 rule). Today every interactable in range fires on one press (D4 only put them in id order), so two chests
in range both emit `entity.interacted`, the later `OpenContainer` wins, and the `stats_demo` shrines both fire.

Per player: each player who pressed resolves their own nearest (co-op unchanged otherwise; two players in range of one interactable each fire it, in player id order).
`player.attack_missed` stays "pressed with no interactable in range at all".

## Why

Designers expect "the thing in front of me". Multi-fire forces them to keep every pair of interactables further apart than the sum of their radii (a rule that is
written in `docs/30` and in scene comments), and the exclusive actions (`OpenContainer`, `StartDialogue`) have a hidden winner. D4 made the outcome deterministic; R1 makes
it sensible. No shipped project relies on multi-fire, but `stats_demo` (shrines/dummies 3 m apart, radius 2) and `primitive_world` change visibly, and `3rd_person_game_demo` corpses beside each other now open the nearer one.

## Approach

`interactable_system` (`capabilities/interactable.rs`): per pressing player, pick the one interactable minimising `cmp_dist_then_id` among those with
`dist <= radius`, then emit for that one only. No schema change, no new events. The sort of all interactables added by D4 becomes a single min-scan (no `Vec`, no sort).
`cmp_dist_then_id` and its non-finite-distance filter come from `runtime/ordering.rs`.

Open design points (decisions below): the item gate, hidden interactables, the distance metric.

## Decisions (Frank accepted every recommendation, 2026-12-04; plan-review round 1: system-architect + ux-gamedesigner-reviewer)

1. **Gated nearest swallows the press (A).** The nearest wins whatever its gate; a missing item gives `entity.interact_blocked:<nearest>` and nothing farther fires.
2. **Hidden interactables are skipped through a sim-owned marker (C), not `Visibility`.** The architect showed `Visibility` is not sim state: every `animation_policy` entity
   (merchant, dialogue NPC, corpses) is inserted `Hidden` at spawn and revealed by `animation_playback_system` (Update) when its asset is ready or after a 5 s failsafe, so
   reading it would make interact depend on asset IO timing (non-deterministic, native vs WASM). New marker component (working name `GameplayHidden`), inserted/removed
   only by `Action::SetEntityVisible` next to `Visibility`; `interactable_system` skips entities that carry it. Required, not optional: dead `stats_demo` and
   `primitive_world` dummies hide via `SetEntityVisible` and would swallow the press meant for a live neighbour. Moving targeting/aim/NPC (`is_hidden_target`) onto the
   marker is a separate backlog item.
3. **Raw 3D distance (A)**, measured from the middle of the player's capsule to the interactable's origin (pivot); docs say so (origins sit at different heights).
4. **Drop R4** (overlap warning): overlap is harmless now. Rewrite the scene comments and docs instead.
5. **No multi-fire opt-out.** docs/30 documents the recipe: fire a group from one interactable's `.behavior.ron`.
6. **A press with only hidden interactables in range fires `player.attack_missed`** (hidden ones do not count). `primitive_world`: pressing F next to a dead dummy goes from
   silence to "Miss!".
7. **Co-op shared key:** each pressing player acts on their own nearest; when two players share a key (`local_coop_demo` default `KeyF`), one keystroke acts once per player.
   Documented; per-player keys are a later item.
8. **Playtest mapping fixed** (see Playtest).

## Approach (final)

`interactable_system`: per pressing player, scan the interactables that are `dist.is_finite() && dist <= radius` and not `GameplayHidden`, keep the minimum by
`cmp_dist_then_id`, emit for that one (`interacted` or `interact_blocked` by the gate); none -> `player.attack_missed`. The D4 `Vec` of all interactables is replaced by the
min-scan. `SetEntityVisible` (`action_executor.rs` ~833) inserts/removes `GameplayHidden`. No schema change.

## Tasks

- [x] Sweep done by the reviewers (below); fix scenes: rewrite the `3rd_person_game_demo/scenes/main.scene.ron` comments (~186, ~217-222, and the wrong "~5.8m" -> ~7.07 m)
- [x] `GameplayHidden` marker + `SetEntityVisible` wiring + tests (hidden at spawn by the animation guard does NOT set it)
- [x] `interactable_system` nearest-per-player (+ decisions 1, 3, 6, 7); tests: nearest wins, exact tie by id, gated nearest, hidden nearest skipped, only-hidden -> `attack_missed`,
      two players, exactly one `entity.interacted` per press; mutation checks (revert to fire-all fails; dist-only `<` fails under P1; marker check removed fails)
- [x] D5 `s2_interact_with_two_chests_in_range`: split into an exact-tie scenario (re-place the chests right before the press, expect `chest_01` only) and a nearer-wins one
- [x] `corpse_loot_interact_tests::two_corpses_in_range_does_not_soft_lock_interact`: rewrite (the nearer corpse opens)
- [x] Docs: docs/20 `interactable` row (~2082), `inputs.interact` (~2298), `gamepad_interact` (~2305), `SetEntityVisible` row (~4048); docs/30 ~100, ~104, ~495, ~502-506 (incl.
      the recipe and the co-op shared-key note), ~923, corpse key note ~1176-1181; `STATUS.md` ~57, ~116; `docs/dev/40` ~155 (+ the residual: hidden-at-spawn corpses are
      interactable from spawn because the marker is sim-owned); `runtime/scene_manager/CLAUDE.md` ~110; `capabilities/CLAUDE.md` (Interactable section is stale); the
      `interactable.rs` doc comment; `tests/CLAUDE.md` rows
- [x] Backlog: R1 shipped, drop R4, log the new items (see below); R9's example mostly disappears
- [x] `cargo check -p ironhold_cli`, full one-file-at-a-time loop, `ron_lint`/`ron_validation` if any RON changes (the `local_coop_demo` room2 prop)

## Results (2026-12-04)

- `interactable_system` acts on the nearest interactable per pressing player (`cmp_dist_then_id`, `dist.is_finite() && dist <= radius`); a locked nearest swallows the press;
  a new sim-owned `GameplayHidden` marker (set only by `Action::SetEntityVisible`) hides interactables from interact, `Visibility` is never read; a press with only hidden ones
  in range is `player.attack_missed`.
- Tests: four new D5 scenarios (exact tie, nearer wins, hidden by the action, presentation-only `Visibility::Hidden`) plus hide-then-show, all under P0-P3; the corpse test is
  rewritten (the nearer corpse opens); `GameplayHidden` is in the D5 digest. Four reversions of the logic each turn a test red.
- Code review round 1 (alignment, architecture, debug-detective, UX): no blockers; fixed the per-box counters in `local_coop_demo` room2, a missing re-show test, stale
  comments and doc wording. Follow-ups (R1b and others) are in `planning/backlog.md`.
- Playtest passed (Frank, 2026-12-04).

## Playtest (step 8 mapping)

- `stats_demo`: stand halfway between `shrine_mana_01` and `shrine_speed_01`, press F: only the nearer fires; kill a dummy, stand beside it and its live neighbour: the live one is hit.
- `primitive_world`: kill `dummy_02`, press F next to it while `dummy_01` is in range: `dummy_01` is hit (or "Miss!" if none in range).
- `3rd_person_game_demo`: Spawn Chest, then stand between the chest and the Stranger: the nearer acts; kill two monsters side by side: the nearer corpse opens; merchant and
  Stranger dialogue still start.
- `local_coop_demo` room2: add a second `interact_test_prop` ~3 m from the first (step-3 aid, `ron_lint` covers it); each player stands at a different one.

## Acceptance criteria

- Given two interactables in range, one F press emits `entity.interacted` for the nearest only, and exactly one event; at equal distance, the id that sorts first.
- Given a gated nearest interactable the player cannot open, the press emits `entity.interact_blocked` for it and nothing for the farther one.
- Given a nearer interactable hidden with `SetEntityVisible(false)`, the press goes to the visible farther one; with only hidden ones in range it emits `player.attack_missed`.
- Given a freshly spawned corpse the animation guard still has `Visibility::Hidden`, it is interactable (the marker, not `Visibility`, decides).
- Given two players, each in range of a different interactable, each fires their own; the D5 scenarios stay green under P0-P3.

## Backlog items to log (not R1 scope)

Targeting/aim/NPC move onto the sim-owned hidden marker (R1b); bug: the animation reveal guard overwrites a designer `SetEntityVisible(false)` (`animation.rs` ~83-108); interact
prompt showing each player's nearest (+ facing bias); per-player interact keys in `local_coop_demo`; presser identity on `entity.interacted` (R7); R8 composite children.
