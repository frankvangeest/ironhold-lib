---
name: project-sim-input-latch
description: Fixed-tick Phase 2 SimInput (runtime/sim_input.rs) - per-frame edge capture + per-tick clear/guard systems; idle alloc-free, InFixedMain is debug-only guard
metadata:
  type: project
---

Fixed-tick Phase 2 (reviewed 2026-11-19, feature/sim_input): `sim_input_capture_system` once/frame in
`RunFixedMainLoop`/`BeforeFixedMainLoop`; `enter_fixed_main` (FixedFirst) + `clear_sim_input_edges` -> `leave_fixed_main`
(FixedLast, chained) per tick. Verdict: no regression.

- Idle frame: `collect()` of an empty iterator and `Vec::new()`+empty `extend` do NOT allocate; ResMut only deref-mut'd when
  there is an edge, so `SimInput` is not marked changed on idle frames. Temp `new_keys` Vec allocs only on press frames.
- `SimInput.keys`/`pad_buttons` keep capacity across `clear()` -> amortized zero steady state.
- `InFixedMain` flag systems: FIXED by 4b (registered under `cfg(debug_assertions)`; release has neither systems nor check).
- Phase 4b (2026-12-01): SimInput grew mouse/slot_clicks/target_clicks (edges) + `aim` (a LEVEL kept across ticks, not
  cleared by clear_edges). `clear_sim_input_edges` now `run_if(sim_active)`. Idle still alloc-free.
- `Vec::contains` on <=handful elems in input_translator is cheaper than ButtonInput's HashSet lookup it replaced.
- Catch-up burst: 3 trivial systems x <=16 ticks, negligible next to the per-tick SyncBackend transform pass ([[project-deterministic-fixed-timestep]]).
- Phase 4 will move Update readers (interact, action bar, targeting) onto SimInputRead - re-check then.
