---
name: query-order-vs-entity-id-perturbation
description: Bevy 0.18 query order is archetype-creation then table-row order, not Entity id; throwaway spawn/despawn only recycles indices (LIFO) and never reorders a scene's rows
metadata:
  type: project
---

Verified 2026-12-03 (D5 two-App determinism plan review, bevy_ecs-0.18.0 source): `EntityAllocator::free` pushes onto a Vec and
`alloc` pops from its end, so freed indices come back **LIFO** (reversed). Query iteration is matched-archetype/table order (creation
order) then table row (spawn order; a removal swap_removes the last row into the hole).

Consequences for any "perturb App B so query order differs" harness:
- Spawning and despawning throwaway entities before a scene loads changes the scene's `Entity` ids but **not** its query order
  (throwaway tables are separate; empty after despawn). It reaches nothing that iterates a query; it only reaches code that sorts or
  compares `Entity` (gamepad `sort_by_key(e.index())` in `runtime/input.rs`, `PendingJoinGamepad` lowest index, `camera_priority_key`),
  where the LIFO reuse can *reverse* two pads' index order: a false red, not a D4 finding.
- What does reorder rows: insert then remove a throwaway marker component on an entity (two archetype moves, it lands at the end of
  its original table). Cross-archetype order needs a different spawn order (archetype creation order).
- Permuting spawn order of physics bodies also permutes Rapier handle allocation (bevy_rapier inits colliders in query order), which can
  change contact/event order and float results: expected divergence under that perturbation, not a gameplay bug.

**How to apply:** when a test or plan claims a perturbation exposes query-order dependence, check which of the two mechanisms it uses.
Related: [[determinism-lint-blind-spots]], [[test-harness-message-buffers-never-rotate]].
