# Determinism and Networking

> **Doc type:** Design Notes (vision)
>
> **Status legend:**
> - ✅ **Implemented** — exists in code today
> - 🧪 **Prototype / Partial** — exists but incomplete or unstable
> - 🧭 **Planned** — intended design; not implemented yet

## Status
🧭 Mostly planned (design notes; not implemented yet) — see "Physics determinism" below for the
sub-area with real ✅ items already in place, most recently the fixed-tick physics schedule
(`planning/features/deterministic_fixed_timestep.md`, v1, 2026-09-15).

## Why we care
Multiplayer (especially rollback/prediction) becomes far simpler if gameplay simulation is **deterministic**:

> Given the same initial state and the same input stream per tick, results should match across platforms.

Determinism also improves:
- Debugging (replayable runs)
- Testing (golden replays)
- Tooling (record/rewind)

## Scope and philosophy
We do **not** require the entire engine to be deterministic from day 1.

We split the runtime into two conceptual layers:

1. **Deterministic gameplay core (truth)** 🧭
   - Fixed-step simulation
   - Uses only deterministic data types and algorithms
   - Driven by an input stream

2. **Non-deterministic presentation (effects)** 🧭
   - Rendering, animation blending, audio, particles
   - Can be platform-specific or frame-rate dependent
   - Reads from the deterministic state, but does not affect it

This separation allows the project to ship playable builds early while still enabling a clean path to multiplayer.

## What “deterministic” means (practically)
For Ironhold, determinism means:

- **Fixed tick** for gameplay ✅ — 64Hz, not the 60Hz originally sketched here (`FIXED_TICK_RATE`,
  `capabilities/physics.rs`; matches Bevy's own `FixedUpdate` default exactly, see
  `planning/features/deterministic_fixed_timestep.md`). Physics now steps on this same tick
  (`TimestepMode::Fixed`) instead of a variable, wall-clock-driven one.
- **Ordered, explicit inputs** per tick 🧭
- **No hidden sources of entropy** in the gameplay core 🧭
  - no wall-clock time
  - no nondeterministic iteration ordering
  - no floating-point differences without mitigation

## Common pitfalls (and mitigations)

### RNG in gameplay capabilities 🧭

_(No current violations, verified 2026-09-15: `ironhold_core` has zero `rand` usage today. This
section is a forward-looking guardrail for the first capability that needs randomness, not a
fix for existing code.)_

Any gameplay capability that uses randomness (loot rolls, procedural decisions, AI variance) must use an explicit seeded RNG — never `rand::thread_rng()` or any `from_entropy()` call.

Rules:
- Use `rand_chacha::ChaCha8Rng` — its algorithm is stable across `rand` major versions and is WASM-safe (no OS entropy call, no `getrandom` dependency required)
- Expose it as a named `Resource` (e.g. `LootRng(ChaCha8Rng)`) so multiple systems share and advance the same stream
- Seed from a fixed constant for v1 builds; at Beta 0.5 re-seed from the replay header so replays reproduce identical rolls
- Write the rolling function as `fn roll(&self, rng: &mut impl Rng)` so the seed source can be swapped without touching the logic

`thread_rng()` is banned from `ironhold_core`: it is non-deterministic and panics in WASM without a `getrandom = { features = ["js"] }` feature flag, which pulls in an unnecessary dependency. A seeded `ChaCha8Rng` sidesteps both problems.

### Floating-point differences 🧪
Different CPUs and WASM runtimes can produce tiny float differences that amplify over time.

_(Updated 2026-09-15, `deterministic_fixed_timestep.md` v1 review.)_ Not just theoretical:
`glam`'s `Quat`/`Vec4`/`Mat3A`/`Affine3A` types have a **per-SIMD-backend implementation** (`sse2`
on native x86_64 in this project, `scalar` on `wasm32-unknown-unknown`, since no `simd128` target
feature is configured) — e.g. `Quat::mul_quat` associates its multiply-adds in a different order
per backend. Routing the underlying transcendental *scalar* calls (`sin`/`cos`/`acos`) through
`libm` (`crates/ironhold_core/src/det_math.rs`) closes one real divergence source, but the
quaternion/affine *composition* that follows is not itself guaranteed bit-identical — see
`det_math.rs`'s "Known residual" doc comment. This is exactly the kind of gap
`deterministic_fixed_timestep.md`'s v2 harness exists to detect with evidence, not assumption.

Mitigations:
- Prefer integer/fixed-point math for core state where feasible
- Quantize/round at boundaries (e.g., store positions in fixed precision)
- Keep floating-point usage in presentation
- Route known per-tick gameplay transcendental call sites through `libm` (`det_math`) rather than
  each platform's own `std`/SIMD backend — closes the scalar-math half of this problem, not the
  glam backend-split half

### Iteration order / hash maps 🧭
Unordered collections can produce different iteration order.

Mitigations:
- Use stable ordering (Vec + sort, BTreeMap)
- Avoid relying on iteration order for gameplay decisions
- Enforced in code: `crates/ironhold_core/tests/determinism_lint.rs` fails on any std `HashMap`/`HashSet` in
  `ironhold_core/src` that is not marked `// det: lookup-only` or `// det: order-independent` (rules and limits:
  `crates/ironhold_core/src/CLAUDE.md`, "Deterministic iteration order on gameplay paths"). Shipped so far:
  the gameplay maps (D1) and the guard plus ordered catalogs (D2); schedule/writer order (D3, `runtime/schedule.rs`) has shipped; entity/query
  order (D4) has shipped (below). The two-`App` smoke test (D5, below) found seven query-order sites, now fixed and un-ignored

### Dynamic spawn ids and the spawn counter 🧪
`SpawnRegistry.counter` (backing both `Action::Spawn`'s auto-generated id and the `{new_id}` RON substitution token) is a plain increment. Since the
fixed-tick pipeline (Phase 4c) every writer of the `ActionQueue` except the scene load's reset (`spawn_scene_v2`, `Update`) runs in `FixedUpdate`, so the value a spawn gets depends only on the queue order, which
the pipeline fixes; the D5 smoke test compares the registry counter and the live id set per tick. The queue order itself is only as deterministic as
the systems that fill it: a tie between same-prefab entities is broken by `SpawnId` since D4, so the counter follows a fixed order.

Mitigations:
- Never use a dynamically-generated spawn id (auto-generated or `{new_id}`-derived) as a save-file or network-sync key: key on something author-stable
  instead (prefab key + a designer-authored slot id).

### The engine-owned sim digest (Beta 0.5 P2) 🧪
`runtime/sim_digest.rs` hashes the simulation state in a **logic lane** and a **physics lane** (transform and velocity bits) with a sub-hash per section, streaming FNV-1a (no row strings unless a `DigestSink` is passed). It is opt-in (`SimDigestConfig.enabled`, off by default; the system runs in `FixedLast` and writes `LatestDigest`) and is what replay checkpoints (P4a), the cross-platform harness (P6) and the snapshot stub (P5) will compare. The D5 recorder below calls it with a row sink. The full rewrite of this page, including the claims that overreach, is Beta 0.5 P7.

### The two-`App` determinism smoke test (D5) 🧪
`crates/ironhold_core/tests/two_app_determinism_tests.rs` (recorder and perturbations in `tests/support/determinism.rs`) runs one scripted scenario in
several fresh `App`s that differ only in things that must not matter, and compares a per-tick record:

- **The record**, keyed by `(SimTick, control_seq)` (a control tick does not advance `SimTick`; a tick with nothing to record is skipped, so the number of
  idle held frames never shows): the events the interpreters read (through `collect_step_events` with the `SceneReadyWatermark`, so a `scene.ready`
  step is in interpretation order), a snapshot of the `ActionQueue` just before the executor (`queued`), the actions the executor dispatched
  (`executed`, from the opt-in `ExecutedActionLog` resource: it includes what `UseItem` front-inserts inside the drain, and also actions it then refused or deferred), and a digest of sim state
  (from the engine's `runtime/sim_digest.rs` since Beta 0.5 P2, as rows: transforms with scale, velocities, FSM states, NPC state, stats with modifiers and thresholds, global stats, inventories, targets, open panels and the active container,
  `GameVariables` with sorted keys, the spawn registry and counter, delayed events, pending spawns, the clock, and whether the scene-ready point is stamped (not the message counts); **not** `ActiveDialogue`,
  the merchant stock, cooldowns or entities without a `SpawnId`). Floats are compared as bits; no `Entity` id may appear. `Record::hash` is FNV-1a over a canonical encoding, never `DefaultHasher`.
- **Perturbations**, applied **every tick** (a one-shot perturbation is undone by the first component or spawn the script adds: the despawn-timer and spawn-burst
  scenarios were green by construction until this was fixed): P1 re-appends every `SpawnId` entity's table row (insert then remove an inert marker; seed 0 is a
  full reverse, which flips every pair, other seeds shuffle), which changes the order a query walks within an archetype; P2 puts an inert tag on a subset chosen by
  a hash of the `SpawnId` and the seed (runtime spawns included), which changes the archetype order; P0 churns entity ids before the scene exists (it changes ids
  only and must change nothing: a test pins that it does not move query order, which is why P0 alone cannot find D4 bugs); P3 runs `FixedUpdate` on the
  single-threaded executor in one `App` and the multi-threaded one in another (a stand-in for the web build).
- **Canaries**: a std `HashMap` loop (24 entries) and a query-order loop must both be reported as differences, so the harness can fail and can see query
  order. A recorder-invariance test checks the recorder adds no conflict and does not change the final state.
- **Scenarios**: S2 loads the real `3rd_person_game_demo` main scene headless (recipe: `init_asset::<ColorMaterial>()`, one `app.update()` before
  `LoadingScene`, the real catalogs, and path-loaded behaviours **replaced by pre-added handles**: a path load is dropped in a headless `App`, which
  would leave every behaviour inert and the test falsely green). Ties are built by mirroring entities around a player at bit-equal distances.
  S3 is a Replace load with delayed events and spawns pending.

What a green run does **not** prove: only the listed scenarios are covered; `Commands` apply order and system topology are not perturbed (installing the recorder
itself shifts the topological order of unordered systems; the invariance test compares the end state); fresh `App`s share no archetype history; a race between unordered systems on the multi-threaded executor fails at
random, not every time (the conflict dump `conflict_dump_unordered_fixed_update_pairs_on_sim_state` lists unordered engine pairs that share sim state:
none today); gamepad connection order (it sorts by `Entity` index on purpose, so P0 changes it: connect pads before perturbing), asset
arrival timing (behavior-asymmetry B) and Rapier contact order are outside it. Add a scenario by writing a setup (with `load_demo_scene`) and a script
and calling `check_ties(setup, script)`; assert in the test that the scenario did something (the tab-target and NPC tests first passed vacuously).

Sites D5 found, fixed by D4 (above): stat threshold events, NPC event emission, the NPC's nearest visible player, `interactable_system`, the Tab-target
distance tie, `despawn_timer_system` and the entry actions of behaviours resolving on one tick (`resolve_pending_behaviors_system`).

### Entity order: ties go to the id that sorts first (D4) 🧭
`runtime/ordering.rs` is the one pure rule (`cmp_id`: byte order of the id string, no id last; `cmp_dist_then_id`: `f32::total_cmp` on the distance, then the id);
`SpawnId` derives `Ord` with the same order. A loop whose **writes** (events, actions) follow iteration order **collects them and stable-sorts by the owner's id
before writing** (`sort_by`, never `sort_unstable`; only when there are two or more, so a quiet tick pays nothing). A loop that **picks a winner** compares
`(distance, id)`. Fixed: the entity FSM interpreter (entity-major: entities are visited in id order; each entity's own event order is untouched), stat
threshold events and modifier expiry (per-entity events by owner id, global stats first), NPC event emission and nearest visible player (a tie between players: the lower seat, then the id; R2), `interactable_system`
(players in player-number order, then id; each acts on its nearest interactable, a tie going to the first id; one hidden by `SetEntityVisible` is skipped through the sim-owned `GameplayHidden`, not `Visibility`, which the animation guard sets at spawn and reveals after asset IO), Tab and click select and the crosshair, despawn timers,
behaviour entry actions, and the `collectible`/`trigger_zone` readers (collectible id; zone events exits first, then enters, each in zone id order, so Rapier's handle order no longer decides). Not Bevy's
`iter_mut().sort::<&SpawnId>()` (needs a lens inside the query's access, sorts `None` first, allocates a `QueryState` per call and misreads `Changed`/`Added`).
**Players tie by number (R2):** `cmp_player`/`cmp_dist_then_player`/`pick_player` (`runtime/ordering.rs`) compare the player's number (`player::slot_of`: the unique `PlayerSlot`, missing = 0; decided through the `PlayerSlots` resource, so two live players never share it, and hashed by the digest as `Section::Player`) before the id, in monster detection, `entity.attacked` attribution, the interact visiting order and every "which player" picker (click capture, `SetTarget`/`ClearTarget`, the `seat:` of bars and camera actions, `gamepad_bind_system`, `pick_primary_player`), so a hot-joined id (`{prefab}_{counter}`) never decides. The slot (`PlayerSlot`, S1a of the seat redesign) is the session-wide player key the network and the replay will use; the designer's authored `seat:` (`SeatRef`, `"p1"` to `"p4"`, S1b-1a) is only the request that `PlayerSlots::reserve_scene` turns into a slot (explicit seats first, then seatless players into the lowest free slots), and `scene_loader` sorts the scene's players by slot once at load, so the order is total and the digest is unchanged; `LocalSeat` (ring layer, colour, viewport) is machine-local and never hashed. `Section::Player` of the sim digest hashes the set of slots, reserved or live, without that state (a terrain-deferred player turns live at a wall-clock moment). The replay key still reads the old number until P3a-1.
Residuals, documented rather than fixed: an entity without an id keeps query order among its kind (composite nested children have none; backlog R8); duplicate ids (a warned collision) keep query order;
a trigger-zone event carries no player, so two co-op players entering and leaving one zone in a step stay in Rapier order; Rapier's own contact order; and
entity FSM dispatch is entity-major (event-major would make actions follow the causal event order: backlog). `dialogue_tick_system` is order-free by
inspection (a lookup with a `break`). `tests/entity_order_tests.rs` feeds the collision queue and the stat systems directly (D5's perturbations do not move
Rapier handles, so a D5 scenario would pass vacuously); every site was mutation-checked against its test.

### Backend responses are per-client inputs 🧭
Replies from the online backend (sign-in, leaderboard rows, later cloud saves and lobbies) arrive when the server answers, at a
different frame on every machine. They are external input, like a key press: they must never change state that lockstep or a
replay shares between peers on one peer only (for example a cloud load must not restore variables mid-session on one machine).
Today the engine writes only `backend.*`/`leaderboard.*` variables and emits events; a rule that reacts to them runs on that
player's machine only. When replay exists, replies are recorded like input. The glue system sorts each frame's replies by request
id, so the order the interpreters see does not depend on the adapter's threads (`runtime/backend.rs`, `GameStreamSet::Backend`).

### Physics determinism 🧪
_(Updated 2026-09-15 — system-architect investigation into
`planning/stakeholder_priority_list.md`'s "Rapier cross-platform float divergence" item, then v1
of `planning/features/deterministic_fixed_timestep.md`.)_

✅ Rapier's `enhanced-determinism` feature is already enabled
(`crates/ironhold_core/Cargo.toml:16`) — it unifies transcendental math (`sin`/`cos`/`acos`/etc.)
across platforms via `libm` and disables the native-only MXCSR denormal-flush-to-zero
optimization, both of which are real, verified sources of native-vs-WASM divergence that this
feature closes (it also, as a side effect, makes rapier's joint wake-up iteration order
deterministic, and is mutually exclusive with rapier's SIMD feature — `enhanced-determinism` and
SIMD cannot both be enabled, so this class of regression cannot be introduced silently, but it is
a standing SIMD-throughput cost paid today). Per Rapier's own documentation this gives bit-level
cross-platform determinism under normal use — same rapier version, same feature flags, on
IEEE-754-2008-compliant platforms (conditions this engine already meets) — but **not
independently proven for this engine's specific usage yet**, hence 🧪 not ✅ for the section as a
whole.

✅ **Fixed timestep** — `capabilities/physics.rs` now steps Rapier via `TimestepMode::Fixed` in
`FixedUpdate` (`dt = 1.0 / FIXED_TICK_RATE`, 64Hz) instead of a variable, wall-clock-driven
`PostUpdate` step. Every device now feeds the solver the same `dt` regardless of frame rate.
`ProjectConfig.max_frame_delta_secs` (`docs/20_data_formats.md#max_frame_delta_secs`) only bounds
how many ticks a single frame may run to catch up after a stall — `dt` per tick is unaffected, so
it cannot desync `jump_air_grace_ticks()`/`coyote_ticks()` or any other tick-derived constant.

✅ **Known per-tick transcendental call sites routed through `libm`** — `player.rs`'s slope-angle
`acos` (feeding a grounded/airborne branch) and turn rotation, and `motion.rs`'s
`Quat::from_rotation_*`/bob `sin`, now go through `crates/ironhold_core/src/det_math.rs` instead
of glam's default (`std`) math backend. See the Floating-point-differences section above for the
residual this does *not* close (glam's per-SIMD-backend quaternion/affine composition).

What's actually left, in priority order:

- 🧭 **One-time, spawn-time rotation construction is still `std`-backed** — `Quat::from_euler`,
  `to_radians()`/`.cos()` threshold checks, etc. in `scene_loader.rs`/`entity_spawner.rs`/
  `action_executor.rs` set the *initial* orientation of every authored entity, including static
  colliders (slopes, ramps, walls) — a 1-ULP difference here diverges the simulation from frame 0
  and never converges back, a larger determinism hole than the per-tick sites above. Not yet
  widened to `det_math`; a candidate v1.x/v2 follow-up, not required for v1's own goal (fixing the
  variable timestep).
- 🧭 **Unverified in practice** — no harness yet actually compares native vs. WASM-Chrome vs.
  WASM-Firefox state over time. See `planning/features/deterministic_fixed_timestep.md` (v2) —
  now more valuable than originally scoped, since it's also the only mechanism that would catch
  the glam backend-split residual noted above.

✅ Authoritative gameplay logic is already effectively separate from raw physics: the engine has no
free-body dynamic rigid-body gameplay (dynamic bodies are only rotation-locked player/NPC
capsules) and gameplay overwrites velocity every tick rather than trusting accumulated physics
state — this is the property that makes the rest of this section tractable at all.

Mitigations (remaining):
- Widen `det_math` coverage to spawn-time rotation construction (static collider orientation)
- Measure with a real divergence harness before committing a networking model to bit-determinism

## Networking models (planned)

### 1) Lockstep 🧭
- All peers run the same deterministic simulation
- Everyone advances tick N only when they have all inputs for tick N

Pros:
- Simple and bandwidth-light

Cons:
- High latency sensitivity

### 2) Client-side prediction + server reconciliation 🧭
- Client predicts locally using its inputs
- Server is authoritative and sends corrections

Pros:
- Responsive controls

Cons:
- Requires correction smoothing and authoritative state sync

### 3) Rollback netcode 🧭
- Predict missing remote inputs
- When real inputs arrive, rewind to the divergence tick and resimulate

Pros:
- Very responsive, good for action games

Cons:
- Requires deterministic core + rewindable state

## How this ties into Ironhold’s runtime model
This doc depends on the **Messages → Actions → Execution** model described elsewhere.

### Determinism hooks (planned)
- **InputAction** messages become the canonical per-tick input stream 🧭
- The **Action executor** becomes the single place to apply gameplay side effects 🧭
- A **fixed-tick scheduler** runs gameplay actions deterministically ✅ — `FixedUpdate` at 64Hz,
  now shared with physics (`planning/features/deterministic_fixed_timestep.md`, v1)

### The input seam: `SimInput` 🧪
A polled edge (`just_pressed`) is not safe to read from a `FixedUpdate` system: `ButtonInput` is cleared every frame, but the fixed loop runs 0 to
16 times per frame, so a press made on a frame with no tick is lost and one made on a frame with two ticks is seen twice (messages do not have
this problem: their buffers flip only after a tick has run). `runtime/sim_input.rs` is the seam:
- `sim_input_capture_system` runs once per frame in `RunFixedMainLoop` / `BeforeFixedMainLoop` and unions the frame's key, mouse and gamepad edges into
  `SimInput` (gamepad edges per pad `Entity`, resolved to the owning player in the tick through `BoundGamepad`; each mouse edge with the cursor-lock state
  at capture time). The capture layer also records the slot clicks, the click-to-target decisions and the crosshair sample (`TargetClick`, `AimSample`, by
  `SpawnId`, never `Entity`);
- `clear_sim_input_edges` runs last in every active tick (`FixedLast`), so only the first tick of a frame sees an edge (the crosshair is a level sample and
  stays for every tick of the frame);
- while the clock is held, or `Time<Virtual>` is paused, capture skips and clears (the control tick runs only the always-run row, so latched edges would
  otherwise fire after Resume);
- held state (`pressed`, sticks) is not latched: it is sampled live at tick time;
- fixed-tick systems read edges through `SimInputRead`, which panics in debug builds outside `FixedMain` (`InFixedMain`, set in `FixedFirst`,
  cleared in `FixedLast`). The readers are `input_translator_system` (jump, run toggle), `interactable_system`, `tab_targeting_system`,
  `action_bar_input_system` and the two target appliers (`planning/features/gameplay_fixed_tick_pipeline.md`, Phase 4b).

### The capture layer 🧪
The six UI/input systems that turn a click or key into a `UiEvent` (`global_input`, `unclaimed_gamepad_trigger`, `button`, `icon_button_click`,
`inventory_slot_click`, `bar_assign_click`) run once per frame in `RunFixedMainLoop` / `BeforeFixedMainLoop`, in `CaptureSet::Ui`, after
`CaptureSet::Latch` (`sim_input_capture_system`); the slot-click, click-to-target and crosshair capture follow them in the same set, then
`cursor_capture_system` (`CaptureSet::Cursor`) and the control tick (`CaptureSet::Control`). The order is load-bearing: the join trigger consumes its press from the latch, which only works
when the latch already holds it. Rules:
- capture reads the sim state **as of the last tick** (the clock, open panels, the bindings of the previous frame's load) and writes only
  messages and payload resources; the fixed tick's interpreters read them in the frame's first tick (or the control tick);
- a Replace-mode scene load clears the latch (`spawn_scene_v2`): a key of the old scene must not reach the new world's first step;
- no system in the layer queues `Commands` (the sync point before the fixed loop would apply them before the tick);
- the scene stream and `backend_glue` stay in `Update`, after the tick (the interpreters, the executor, `apply_sim_clock`, the stat recompute and the spawn
  drain moved into the tick in Phase 4c); what they write is read by the next tick. **`scene.ready` is first:** `spawn_scene_v2` stamps one watermark per
  stream where it writes `Ready` (`SceneReadyWatermark`), and the interpreters read a `Ready` step in four phases (old UI/game leftovers, the scene events, new
  UI, new game); the state-machine interpreter front-inserts the first part into the `ActionQueue`. The D5 recorder reads through the same step reader, so it sees interpretation order;
- **payloads** travel with their event and nothing outlives the first tick that reads it: the bag menu's quantities (`menu_action`, a `Vec`) and the hot-join
  pad (`PendingJoinGamepad`, one join per tick window) are cleared at the end of every tick's `Execute` (`clear_tick_payloads_system`);
- **the control tick** (`sim_tick::control_tick_system`) runs `FixedMain` once per frame while the clock is held (`!SimClock::is_running() ||
  Time<Virtual>::is_paused()`, a live read), so the always-run row (`target_auto_clear`, `resolve_pending_behaviors`, the dialogue sim half, the collision
  drain) keeps working; everything else sits behind the `SimActive` latch, `SimTick` does not advance, and `FixedPostUpdate`'s message-update signal still
  fires. Events handled in a control tick have no `SimTick` of their own (the D5 recorder keys a record by `(SimTick, control_seq)`);
- `tests/schedule_order_tests.rs` scans `Update`, `FixedUpdate`, `RunFixedMainLoop`, `FixedFirst` and `FixedLast` for ordering edges whose target
  has no system in that schedule (Bevy drops them silently), with a short allowlist.

`SimInput` plus the message streams is the command stream a replay or lockstep layer records.

### Replay / debugging (planned)
- Record: initial snapshot + inputs per tick
- Replay: run simulation from snapshot using recorded inputs
- Verify: hash state per tick to detect divergence

## Implementation snapshot (today)
This is intentionally short and factual.

- 🧪 The runtime has a real fixed-tick gameplay+physics schedule (`FixedUpdate`, 64Hz, as of
  `deterministic_fixed_timestep.md` v1) but no canonical input-stream format, snapshot/replay, or
  RNG determinism yet.
- 🧪 `tests/two_app_determinism_tests.rs` is the in-process determinism smoke test (D5, above); the cross-platform and replay pieces are still planned.
- 🧭 No networking layer, rollback, or replay tooling is implemented yet.

## Milestone suggestions
- **Milestone A: Fixed tick gameplay loop** 🧪 — the schedule itself is done (gameplay +
  physics both on `FixedUpdate` @ 64Hz); still missing a canonical input-stream format
  - Establish a deterministic update stage ✅
  - Define canonical input stream format 🧭

- **Milestone B: Replay tooling** 🧭
  - Record/replay input streams
  - Tick-level state hashing — scoped concretely as
    `planning/features/deterministic_fixed_timestep.md` v2

- **Milestone C: Networking prototype** 🧭
  - Start with lockstep or authoritative server
  - Add prediction/rollback after determinism + replay are stable

## Non-goals (for now)
- Deterministic rendering/audio
- Cross-platform determinism guarantees before the fixed-tick core exists
