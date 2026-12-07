---
name: sim-digest-engine
description: Beta 0.5 P2 sim_digest.rs (FixedLast exclusive, opt-in) perf profile - disabled path free on WASM; enabled ~2-4 ms/tick at 500 SpawnId entities
metadata:
  type: project
---

`runtime/sim_digest.rs` (reviewed 2026-12-07, feature/sim_digest_engine): exclusive `sim_digest_system` in `FixedLast`, `run_if(SimDigestConfig.enabled)`, off by default; nothing in production enables it (only tests/harness).

- Disabled: on WASM Bevy picks SingleThreadedExecutor, so the cost is one Res read per tick; no barrier, no auto ApplyDeferred (no ordering edges). On native multi-threaded, an exclusive system waits for running systems before evaluating its condition, but FixedLast only holds trivial systems.
- Enabled: estimated ~4-7 us/entity on wasm32 (fmt dispatch dominates, FNV byte loop x2 lanes, id re-hashed per field). Allocates `format!("stat.{k}")` per stat per entity, `world.query()` rebuilt each tick, and a `format!` per delayed row. Catch-up bursts (up to 16 ticks at max_delta 250 ms) multiply it.
- Size: compute() is linked even though disabled (the gate is a runtime check). The extra Debug impls and DebugIter code are estimated at <=40 KB; Velocity is already linked through scene_manager npc_velocities.

**Why:** the digest becomes the replay/P6 drift checker, so it may later be enabled in web builds.
**How to apply:** if a later phase turns it on by default or on web, re-flag the per-tick cost and the stat-name format!. [[project-deterministic-fixed-timestep]] [[project-wasm-size]]
