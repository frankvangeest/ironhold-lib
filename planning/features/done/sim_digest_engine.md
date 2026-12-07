# Feature: Engine-owned sim digest (Beta 0.5, phase P2)

_Status: Done (2026-12-07, `2094fa0`; design reviewed in the umbrella plan, rounds 1-4, Decision 4; this file is the phase detail)_
_Planned at: `a19bf79` (2026-12-07)_

Phase P2 of `planning/features/beta_0_5_deterministic_replay.md`. Promotes the D5 recorder's digest (`tests/support/determinism.rs`, test-only) into the engine so a replay checkpoint, the cross-platform harness (P6) and the snapshot stub (P5) all hash the same thing. No schema, RON, or designer-visible change. No dependency on S1.

## What

`ironhold_core::runtime::sim_digest`: an **opt-in**, **streaming** digest of the simulation state in two lanes, with per-section sub-hashes and an optional row sink for diagnosing a divergence.

- **Logic lane:** game clock and FSM state, per-entity FSM, NPC agent state, target, stats, inventories, variables, spawn registry and pending spawns, delayed events, panel/container state, "scene ready stamped" (derived from `SceneReadyWatermark`: `ui.is_some()`, `game.is_some()`, never the message counts).
- **Physics lane:** per `SpawnId` entity: translation, rotation, scale and Rapier `Velocity` (`linvel`, `angvel`) as `to_bits`.
- Lanes matter because P6 will report native vs WASM drift in the physics lane separately from logic divergence.

## API (core, no file I/O, no `Entity` in any hash)

```rust
pub struct SimDigestConfig { pub enabled: bool }       // resource, default off
pub struct DigestReport { pub tick: u64, pub active: bool, pub logic: u64, pub physics: u64, pub sections: Vec<(&'static str, u64)> }
pub const DIGEST_FORMAT_VERSION: u32 = 1;              // stored in a replay header (P4a)
pub trait DigestSink { fn row(&mut self, scope: &'static str, text: &str); }   // verbose/bisect only; scope = "entity" or a section name (an entity row mixes lanes)
pub fn compute(world: &mut World, sink: Option<&mut dyn DigestSink>) -> DigestReport;
pub fn compute_with(world, &mut EntityIds, sink) -> DigestReport;   // the system keeps its QueryState
pub struct LatestDigest(pub Option<DigestReport>);     // resource, written by the system
```

- `sim_digest_system` (exclusive, `FixedLast`) runs `compute_with` and stores `LatestDigest` **only when `SimDigestConfig.enabled`** (`run_if`: one resource read per tick when disabled, no allocation). It also runs in a held (control) tick, where `DigestReport::active` is `false` and `tick` is unchanged; `LatestDigest` keeps only the last tick of a frame, so P4a's consumer runs in `FixedLast` after it or drains a buffer.
- A `DigestWriter` does the hashing: values are written through `fmt::Write` (`format_args!`, floats as `to_bits` hex, composite values through `Debug`) straight into FNV-1a (the same algorithm as D5's `Fnv`) for the lane and section hashes; framing bytes inside a value are escaped. **No `String` is built unless a sink is present**; with a sink, the same calls also format the row text, so the hash path and the verbose path cannot drift apart.
- Entities are visited sorted by `SpawnId` (never query order). Two entities with the same `SpawnId` (a bug elsewhere) are ordered by a hash of their own values and counted in `registry`; every entity's presence is hashed into `registry`; the digest never reads `Entity` ids. Maps are sorted (`GameVariables` is a std `HashMap`: sort keys).
- Floats are `to_bits` integers (never `{:?}`, never rounded).
- Rows keep the D5 text shape (`ent[<id>] pos=... target=... stat.x=...`, `var[k]=v`, `tick=`, `logic=`, ...), so the D5 tests that grep rows (`ent[snake_01]`, `target=Some`) keep working.
- New versus D5: velocities, scale, and the derived ready-stamped row replacing the watermark message counts (counts are an artefact of how many events a machine emitted before the stamp and must not be in a cross-machine checkpoint).

## Test migration

`tests/support/determinism.rs::digest(world)` becomes a thin wrapper that calls `compute` with a row-collecting sink and returns the rows; `Fnv` is re-exported from the engine (one FNV implementation). The recorder, perturbations and `first_diff` stay in the test crate. D5 therefore now exercises the engine digest under row, archetype, id and executor perturbations.

## Tests (each fails on a mutation of the thing it guards)

- FNV known vectors (empty, "a", "foobar") and a pinned digest of a small fixed world (a golden hash, bump deliberately).
- Same world twice gives equal reports; changing one stat changes only the `stats` section and the logic lane; moving one entity changes only the physics lane; changing a velocity changes only the physics lane.
- Perturbing query order and `Entity` ids (reuse the D5 perturbations on a minimal world) leaves every hash equal.
- Opt-in: disabled leaves `LatestDigest` empty and writes nothing; enabled writes one report per tick; a held control tick does not advance the tick but still reports (decide and pin: report only when `SimTick` advanced or sim state changed, as D5 records).
- Verbose rows equal the hashed fields: hashing the rows' text with the same framing is **not** required, but the section list and row count from a sink run equal the non-sink run's.
- `determinism_lint` covers the new file (no `HashMap` iteration, `// det:` annotated where used).
- The D5 two-app tests stay green and un-ignored; the canaries still report differences.

## Docs

- `crates/ironhold_core/src/runtime/CLAUDE.md`: a short "sim digest" paragraph (opt-in, lanes, what is and is not in it, how to add a field: add it in `compute` in both lanes' discipline and a test).
- `crates/ironhold_core/tests/CLAUDE.md`: the `two_app_determinism_tests.rs` row notes the engine digest.
- `docs/dev/40_determinism_and_networking.md`: one factual paragraph that the digest now lives in the engine (the larger rewrite and the overclaims at :109 and :218 stay in P7).
- No `docs/20` or designer docs: nothing designer-visible.

## Review triggers (step 4)

`alignment-reviewer`, `system-architect`, `debug-detective` always; `wasm-perf-reviewer` yes (a per-tick system, hashing every sim entity: confirm the disabled path is free and the enabled cost is small); `ux-gamedesigner-reviewer` skipped (only `docs/dev/` and `runtime/` change, no `assets/`, no `docs/` designer pages, no schema). Step 6 (schema/CLI spot-check) skipped: no `schema/` change; `cargo check -p ironhold_cli` still runs.

## Playtest (step 8)

Nothing designer-visible changes and the digest is off in `play.html`, so the playtest is a regression smoke on the paths the digest reads (transform, velocity, FSM, NPC, stats, inventory, targets, variables, registry, delayed events, clock). Mapping, checked by grep on 2026-12-07: `3rd_person_game_demo` `main.scene.ron` has `zombie_01` and `chest_01` and its `logic/state_machine.ron` has `LoadScene` (start menu, character select, options, pause); `local_coop_demo` `room8` has `join_prefab_keys` and the `join` button. Expect behaviour identical to `integration` and no console errors. The digest itself is verified by `sim_digest_tests` and the D5 two-app tests (20 digest tests, 9 of 9 mutations killed), not by hand.

## Out of scope (other phases)

The replay format and checkpoint stream (P4a), `#debug-state` digest output (P6), the snapshot field list reuse (P5), `DigestContributor` per capability (redesign candidate).

## Results (code review, 2026-12-07)

- Review found one real bug before merge: the verbose text of three list-valued rows (registry ids, delayed queue, pending spawns) came out empty because a single-use iterator was formatted twice (hash, then text), which would have made the D5 tests blind to those fields. Fixed with a re-entrant `DebugIter` and a test that reads the rows.
- Also fixed from review: framing bytes escaped, entity presence hashed into `registry`, duplicate-id ordering by value, `LogicState` moved to the `fsm` section, `active` flag and `DIGEST_FORMAT_VERSION`, the golden world widened to one value per `Debug`-hashed kind, no `String` built per stat or delayed event, the query state cached.
- Logged to the backlog (P2 follow-ups): per-tick digest stream, explicit typed encoding instead of `Debug`, `DigestContributor`, `every_n_ticks`, hashing the id once per row, P5 coverage gaps.
