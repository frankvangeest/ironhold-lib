---
name: sim-digest-engine-pattern
description: Beta 0.5 P2 engine-owned sim digest (runtime/sim_digest.rs) - opt-in, no RON surface; what to check when a field is added or the replay format (P4a) leans on it
metadata:
  type: project
---

`runtime/sim_digest.rs` (Beta 0.5 P2, reviewed 2026-12-07) is engine-internal and deliberately has **no RON/designer surface**:
`SimDigestConfig.enabled` (default false) is only set from code (tests, later the harness/P6). Registered via `SimDigestPlugin`
in lib.rs; `sim_digest_system` is exclusive in `FixedLast` behind `run_if(sim_digest_enabled)`, writes only `LatestDigest`.
Aligned: no ActionQueue, no paths, no gameplay effect when off.

**Why:** replay checkpoints (P4a) and the cross-platform harness (P6) hash the same thing; designers never author it.

**How to apply (future reviews):**
- A new sim field goes in `compute` in the right `Section` (Transform/Velocity = physics lane, everything else logic).
  Check its container ordering: StatMap/LoadedStats are IndexMap (stats.ron order, see [[same-frame-order-determinism]]),
  SpawnRegistry is BTreeMap, open_panels BTreeSet, GameVariables std HashMap (must be sorted before hashing).
- Composite values are hashed via `{:?}` (ItemStack, NpcState, SimClock/PauseHold, threshold Vec). The golden-hash test's
  world only has Transform/Velocity/FSM/PlayerTarget/registry/vars, so a Debug-derive change on the other types silently
  changes checkpoints without tripping the golden test. Flag this when P4a ships a stored checkpoint format.
- Redesign candidate (logged in plan): explicit per-type encoding / `DigestContributor` per capability instead of Debug.
- `GameVariables` carries `// det: lookup-only` but the digest iterates it (sorted, so harmless); the marker is no longer
  literally true. See [[determinism-lint-annotation-pattern]].
