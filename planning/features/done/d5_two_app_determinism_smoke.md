# Feature: D5 - in-process two-`App` determinism smoke test

_Status: Done (2026-12-03)_
_Planned at: `1d18ed4` (2026-12-03)_

## What
A test harness and a first set of scenarios that run one scripted input sequence through two or three `App`s in the same test process and assert that every
`SimTick` produces the same record: the events the interpreters read, the actions queued for the executor, and a bit-exact state digest. No RON or schema
change; a designer sees nothing. It is the cheap, in-process first step towards the cross-platform determinism harness and the Phase 5 state-hash hook.

## Why
The fixed-tick pipeline (Phases 1-4c) moved timers, the interpreters and the executor into `FixedUpdate`, but nothing yet *measures* that two runs agree. D1/D2
removed the hash-order sites we knew about and `determinism_lint.rs` stops new ones, but the lint only sees hash containers by name. It cannot see query
order, an `Entity`-id comparison, a `HashMap` inside an external type, or a scheduling race. This is the first test that fails when the sim stops being a
function of its inputs, and it gives the later harness (per-tick state hash across native and WASM) a record format and a scenario set to reuse.

## What the backlog entry assumed, and what changed (plan-review round 1)
The backlog item (2026-10-01) says: run one input sequence through two `App`s, assert identical `ActionQueue`/`GameEvent` sequences, and "the per-instance
`RandomState` keys catch every HashMap site". It lands after D1 and D4 because "before them it would flake rather than fail reliably". Facts that shape the plan:

1. **D1 and D2 are shipped, so the `RandomState` angle only guards against regressions.** Every iterated hash container on a gameplay path is already a
   `BTreeMap`/`IndexMap`/sorted `Vec` or annotated. One exception for the digest: `GameVariables` is a std `HashMap` (lookup-only), so its keys must be sorted
   when it is digested.
2. **Two fresh `App`s in one process get identical `Entity` ids, archetype order and table row order**, so a query-order dependence (the D4 class) is invisible
   to a naive two-`App` run. **Spawning and despawning throwaway entities does not fix that** (both reviewers checked bevy_ecs 0.18): the allocator reuses freed
   ids last-in-first-out, so it changes `Entity` ids only, while query iteration follows archetype creation order and then table row order. None of the D4 sites
   compares or sorts by `Entity`; each one inherits query order. The perturbation therefore has to move **rows and archetypes**, not ids (see Perturbation).
3. **Realism:** peers really do diverge in ids, rows and archetypes (render-rate cosmetic spawns shift ids; an asset that finishes loading on a different tick
   moves an entity between archetypes; behaviour-asymmetry B), so perturbing them is not an artificial stress.
4. **The raw event order is defined** (`docs/dev/40_determinism_and_networking.md`: a `Ready` step is read in four phases and the state-machine interpreter
   front-inserts the first part). The recorder must record events the way the interpreters read them.

## Approach
**Where it lives: test support plus one narrow engine hook (Open question 2, answer B).** `tests/support/determinism.rs` (a sibling of `support/mod.rs`) plus
`tests/two_app_determinism_tests.rs`. The recorder is a test-only system registered in the test `App`. The engine hook is an
`Option<ResMut<ExecutedActionLog>>` in `action_executor_system` that appends each popped action when the resource exists (no flag, no schedule change, no cost when
absent), landed as its own small commit with its own test.

**The record, keyed by `(SimTick, control_seq)`** (the control tick does not advance `SimTick`, so a record is keyed by the tick plus the control-tick sequence
number; a control tick is recorded only when it read an event, queued or ran an action, or changed the digest, so the number of idle held frames never shows):
- `events`: the events the interpreters read this step, via `scene_ready_order::collect_step_events` with the recorder's own readers and the
  `SceneReadyWatermark` (a raw read gives a different order on a `scene.ready` step). Record the watermark value too.
- `actions_queued`: a snapshot of `ActionQueue` taken `.after(default_panel_actions_system).before(action_executor_system)` in `Execute` (both interpreters,
  `flush_pending_intent` and `default_panel_actions` have pushed by then). **Named honestly:** it does not contain what the executor itself front-inserts
  (`UseItem`'s `use.do_actions`); those are captured by the new `ExecutedActionLog` (record field `actions_executed`) and by the digest.
- `digest`: taken in `FixedLast` (after `PostExecute`, `motion`, Rapier `Writeback` and the spawn drain's commands have applied), a pure `fn(&World) -> Digest`
  of sorted `(section, key, value)` rows with floats as `f32::to_bits` integers: `SimTick`; per `SpawnId` entity (sorted by `SpawnId`) translation and
  rotation; `LogicState`; each entity's `EntityFsmState.current`; `NpcAgent.state`; `PlayerTarget`/`CurrentTarget`; open panels and the active container's
  `SpawnId`; player and container inventories; stats; `GameVariables` (**keys sorted**); the live `SpawnId` set and `SpawnRegistry.counter`; pending delayed
  events and the pending-spawn queue by `SpawnId`; `SimClock`'s holds. No `Entity` id may appear (a unit test over the text form).
- A `stable_hash()` over a canonical byte encoding of the record (fixed field order, length-prefixed strings, little-endian integers; **never**
  `Hash`/`DefaultHasher`) so the same type serves Phase 5 and the native-versus-WASM harness: compare hashes per tick, fall back to the full record on a mismatch.

**The recorder stays ungated** (no `run_if`; a gated reader skips and later replays messages) and never runs in `Update`. It reads only (`Res<ActionQueue>`,
its own readers) and writes its own resource, with explicit edges on both sides, so it adds no ambiguity.

**Driving the Apps:** each App is `setup_test_app()` with the same `ManualDuration` clock (1/64 s: one tick per frame). Input is a script of steps (key edge,
mouse click, gamepad press, `UiEvent` button press, advance N frames) applied through the resources the capture layer reads. Keyboard needs a manual
release-and-clear each frame (no `InputPlugin`). **Run App A to completion, then App B, then App C** (never frame by frame: `RUNNER_LOCK_REPORT` is process-wide).
Backend and lobby stay out of the scenarios (`ManualDuration` advances `Time<Real>`).

**Perturbation (applied per App, with fixed seeds that are logged, never random):**
- **P1, rows within a table:** after the scene (and after every spawn burst) and after colliders exist, take the `SpawnId` entities in a seeded order and
  insert then remove an inert ZST marker on each. Removal appends the entity at the end of its table, so the query order becomes the seeded order. Reaches ties
  between entities of the same archetype (two corpses of one prefab, NPCs of one prefab).
- **P2, archetype order:** an inert `PerturbTag` on a seeded subset, added by an `On<Add, SpawnId>` observer so runtime `Spawn`s are covered too, **or** spawn the
  scene's entities in a permuted order. Reaches ties between entities of different prefabs. **Not applied to physics bodies** (see Risks).
- **P0, ids:** throwaway spawn/despawn churn, kept *only* to prove no `Entity` id leaks into a record and to cover code that compares `Entity` values.
- **P3, executor kind:** App A on `ExecutorKind::SingleThreaded` (a stand-in for web), App B multi-threaded. Races between unordered systems fail randomly, not
  every run; the docs must say so (Open question 5 decides whether this is in D5).
- Id and row changes are made directly on the `World`, never with extra `app.update()` frames: an idle held frame runs a control tick and advances `Time<Real>`.

**Scenarios:**
- **S1 synthetic ties:** a player and entities built to tie. Entity FSM outer loop (two entities sharing one pre-added behaviour, one `global_on` event that
  writes `{self}`-distinct variables or events), NPC events (two NPCs with equal `alerted_duration`, a hand-spawned player in both radii, `requires_los:
  false`), NPC nearest-player at bit-equal distance, two `StatMap` modifiers expiring on one tick and thresholds crossed by one `ModifyStat`, two same-prefab
  corpses in range of one interact press (`interactable_system`), tab-target at mirrored positions (registered in `SpawnRegistry`), two `SetDespawnTimer`s expiring
  on one tick, two entities with one behaviour asset resolving on one tick (`resolve_pending_behaviors`), and a `Spawn` burst over `SPAWNS_PER_TICK`.
  Event names must carry a distinguishing `{self}`/`SpawnId` where the schema allows it; an identical name hides a swap and makes the scenario blind.
- **S2 real-project slice:** real prefabs, behaviours and `state_machine.ron` read from `assets/projects/3rd_person_game_demo` **as pre-added `Assets::add`
  handles** (the `corpse_loot_interact_tests.rs` pattern). **Path-loaded behaviours and dialogues are inert in a headless App** (`AssetPlugin::default()` has
  no asset root, so the load fails and the behaviour is dropped: a false green) and **a load that does complete is timed by an IO thread** (a false red). Either
  use pre-added handles or wait with the clock held until every handle is loaded, in every App, before the first scripted step. Script a kill, a corpse, an
  interact and a loot.
- **S3 scene hop:** a Replace load with delayed events and spawns pending, via `spawn_scene_v2` with an injected `GameSceneV2` and primitive prefabs (the
  `spawn_tests.rs` pattern); the Decision 3 reset from the 4b/4c round must give the same record in every App.
- **Canaries (both must go red, both are acceptance criteria):** a std `HashMap` canary with **16 or more** entries (two entries give the same order half the
  time), and a **query-order canary** (a test system that emits one event per entity in query order) that P1 must turn red. Without the second one the
  harness's own blindness to query order would not show.

**Click-select is not reachable headless** (it runs in the capture layer, needs `PrimaryWindow` and a camera viewport the minimal test plugins lack); cover its
tie-break with a unit test of an extracted pure function (a D4 redesign candidate below), not with D5.

**Failure output:** the first differing key, both records, the scenario and the perturbation seeds. A diff, not a bare `assert_eq!`.

## Tasks
- [x] **Spike result (2026-12-03, throwaway `tests/d5_spike.rs`, deleted):**
      (a) YES: a `setup_test_app()` App runs the real `3rd_person_game_demo` `scenes/main.scene.ron` through `spawn_scene_v2` and spawns 14 `SpawnId` entities
      (anvil, chests, loot display, merchant, npc, seal door, 2 snakes, 2 spiders, 2 zombies, ground). Recipe (all four are needed): `init_asset::<ColorMaterial>()`
      (pixel stat bars panic without it); **one `app.update()` before setting `NextState(LoadingScene)`** (Startup sets `LoadingProject` and overrides it otherwise);
      insert `LoadedPrefabCatalog`/`LoadedAssetCatalog` parsed from the real RON (IMPLICIT_SOME options) plus `ProjectConfigHandle` and `SceneHandleV2` with
      pre-added assets; then `InGame` is reached on frame 1. The main scene has no player: spawn players by hand.
      (b) Path-loaded behaviours are dropped, not delayed: 6 `PendingBehavior` after the spawn frame, 0 pending and 0 resolved a frame later (load fails, entity
      silently loses its FSM). **Barrier recipe that works deterministically:** right after the spawn frame, before the next `update()`, replace each
      `PendingBehavior` with a pre-added `Assets<StateMachineAsset>` handle chosen via `PrefabKey` -> `prefab.behavior` (result: 6 resolved on the next frame, entry
      actions queued). Do this identically in every App. Dialogue assets load by path on first interact (`dialogue.rs:139` checks `Failed`) and are inert the same
      way: keep dialogue out of S2 unless the harness injects the handle too (decide when writing S2).
- [ ] Engine hook, separate commit: `ExecutedActionLog` resource plus `Option<ResMut<ExecutedActionLog>>` in `action_executor_system` (use an existing `SystemParam`
      bundle if the parameter limit is hit); test that nested `UseItem` actions appear in order and that the system is unchanged when the resource is absent. Update
      `runtime/CLAUDE.md`/`capabilities` docs as needed. Needs the usual code-review (alignment, architect, debug) since it is engine code.
- [ ] `tests/support/determinism.rs`: record and digest types, `stable_hash`, the recorder systems and their registration, the script runner, P0-P3, the diff.
- [ ] `tests/two_app_determinism_tests.rs`: S1, S2, S3, both canaries, one test per perturbation seed.
- [ ] A recorder-invariance test **inside the new file**: build an App with and one without the recorder, compare `support::inspect_schedule(FixedUpdate)` system
      order and conflicts for the `ironhold_core::` systems, and compare the action log of one scenario. (`schedule_order_tests` cannot prove this: it builds its
      own App without the recorder.)
- [ ] Dump `inspect_schedule(FixedUpdate)` conflicts on sim state (`StatMap`, `Transform`, `GameVariables`, `SpawnRegistry`, `PlayerTarget`, inventories, the
      NPC queues). `schedule_order_tests` only proves there are no unordered conflicts on the message and clock resources; a conflict elsewhere is a flake source.
- [ ] Sweep the D4 sites with the harness and record pass or fail per site (Open question 1 decides what happens to a failing one): entity FSM outer loop
      (`entity_fsm_interpreter.rs:30`), NPC events and nearest-player (`npc.rs:236`, `:118-160`), `StatMap` expiry and thresholds (`stats.rs:20`, `:116`),
      `interactable_system` (`interactable.rs:79`), tab-target (`targeting.rs:415`), **plus the sites D4 does not name yet**: `despawn_timer_system`
      (`despawn_timer.rs:53`), `resolve_pending_behaviors_system` (`entity_spawner.rs` ~582-616), `dialogue_tick_system` (inherits the interactable order),
      and `collectible`/`trigger_zone` (Rapier event order, collider insertion order). Add each to D4's task list in the backlog.
- [ ] Mutation checks: reintroduce a known-fixed D1 order dependence by a temporary patch (harness fails); break the `SpawnId` tie-break in
      `nearest_player_pos` (`npc.rs:~191`, reachable with two equidistant players plus `entity.attacked`) and confirm the perturbed App catches it.
      (No D4 site has a sort to remove yet, so "remove a `SpawnId` sort from a D4 site" is not possible.)
- [ ] Docs: `tests/CLAUDE.md` table row, root `CLAUDE.md` loop list, `docs/dev/40_determinism_and_networking.md` (what D5 does and does not prove, how to add a
      scenario, the expected-divergence list; also fix the stale "Dynamic spawn ids are not reproducible across runs" section, which still blames an
      `Update`/`FixedUpdate` split that ended with Phase 4c), the stale D5 note in `runtime/schedule.rs` ("after `flush_pending_intent_system`" misses
      `default_panel_actions_system`), `planning/backlog.md` (move D5 to Done; update D4 with the findings).
- [ ] Run the new file alone, then the full one-at-a-time loop once, then `cargo check -p ironhold_cli`.

## Expected divergences (not D4 findings; record them in the docs)
Asset arrival timing (behaviour-asymmetry B); Rapier contact and event order and float results when colliders are inserted in a different order (apply P1 only
after colliders exist, never P2 to physics bodies, or classify a Rapier difference as its own finding); `Entity`-index hardware sorts: **gamepad connection
order** (`connect_test_gamepad` uses `spawn_empty`, so id churn reverses the index order of two pads and flips `sort_by_key(e.index())` in `runtime/input.rs`
and the lowest-index `PendingJoinGamepad` rule; connect pads before any perturbation, or keep gamepad scenarios out of P0).

## Non-goals
- Cross-process, cross-platform or WASM comparison (the cross-platform harness item).
- A replay file format, input recording to disk, a state-hash hook in the engine (Phase 5 and the Beta 0.5 items).
- Fixing D4 sites. D5 finds them; D4 fixes them on its own branch.
- Cadence equivalence (30/60/144 Hz giving the same record) and any extra idle-frame perturbation: a follow-up item (Open question 4, both reviewers agree).
- Any RON, schema or CLI change; click-select through a real window.

## Risks
- **Recorder changes what it observes.** Mitigation: the in-file invariance test above (the earlier "`schedule_order_tests` still passes" criterion was vacuous).
- **Perturbation too weak.** Mitigation: the query-order canary must go red, and a third App with a different seed.
- **Rapier in two Apps.** Two `RapierContext`s are safe together (no `parallel` feature, no global state); see Expected divergences for insertion order.
- **Multithreaded executor.** Unordered-system races fail randomly; do not read a green run as proof (the conflict dump and P3 narrow this, they do not close it).
- **Run time.** A few hundred ticks, three Apps per scenario, debug build; run the file alone in the loop.
- **Global state.** Do not touch `cursor_capture`'s report channel; no frame-by-frame interleaving of Apps.

## Decisions (Frank, 2026-12-03: "I accept recommendations.")
1. **A**: D5 first with P1/P2; failing scenarios land as `#[ignore = "D4: <site>"]` tests that D4 removes.
2. **B**: the `ExecutedActionLog` engine hook, as a separate small commit with its own test.
3. S1 + S2 (pre-added handles) + S3.
4. Cadence equivalence and idle-frame perturbation: follow-up backlog item, not D5.
5. P3 (executor kind) and the sim-state conflict dump are in D5.
6. Log the shared tie-break helper and the sorted-collect pattern as D4's shape; D4's plan is written after D5's findings.

## Open questions (original wording, kept for the reasoning; all answered above)
1. **Order of D5 and D4.** Both reviewers agree with Option A *only after* the perturbation is fixed as above (with the original id-only perturbation it would have
   landed green against every D4 bug).
   - *A (recommended): D5 first, with P1/P2. Its failing scenarios are D4's task list, landed as `#[ignore = "D4: <site>"]` tests (one visible line per site, removed by D4).* Pros: D4 gets a failing test per site before any fix; we learn which sites are reachable from real content; the harness is proven against real bugs. Cons: D5 is not fully green until D4 lands (the ignored list is the debt); S-M plus the sweep. Impact: D4 becomes mechanical.
   - *B: D4 first, then D5.* Pros: D5 lands green with no ignored tests. Cons: D4 is done blind (no test fails before the fix); a missed site is found only afterwards.
   - *C: D5 without perturbation after D4 (the backlog's original shape).* Cons: cannot see the bug class at all. Not recommended.
2. **The executed-action stream: test-only (snapshot of the queue only) or one narrow engine hook?** (reviewers differ in emphasis)
   - *A: test-only, base plan.* The recorder sees `actions_queued`. Cons: it is blind to what the executor front-inserts (`UseItem`), which then shows only through the digest.
   - *B (system-architect's recommendation): an `Option<ResMut<ExecutedActionLog>>` in `action_executor_system` that appends each popped action when the resource exists* (tests and the future harness insert it; no feature flag, no schedule change, no cost when absent; put it in an existing `SystemParam` bundle if the parameter list is full). Pros: records the true executed stream, including nested `UseItem`; Phase 5 needs exactly this hook, so it is built once. Cons: engine code in a test-harness item; the executor is a hot, 16-parameter-limited system (small cost: one `Option` check per action).
   - *C (debug-detective's view): test-only now, log the hook as a Phase 5 item.* Pros: keeps D5 engine-free; the digest catches most of what the nested actions do. Cons: the nested-action blind spot stays until Phase 5.
   - My recommendation: B, as a separate small commit with its own test, because the design rule here prefers building the Phase 5 hook once over a second harness-only pass, and the cost is tiny. Say if you want A or C instead.
3. **Scenario source.** *Recommended (both reviewers agree): synthetic S1 plus a real-project slice S2 using pre-added asset handles, plus S3.* The docs say path-loaded behaviours are inert headless.
4. **Cadence equivalence and idle-frame perturbation.** *Recommended (both agree): follow-up item, not D5.*
5. **Include the executor-kind variant P3 and the sim-state conflict dump in D5?** *Recommended: yes, both are cheap* (P3 also previews native-versus-web, since web is single-threaded); the docs state that race failures are random, not guaranteed.
6. **Scope of D4's follow-up (a shared helper).** Reviewers' redesign candidate: one pure tie-break helper (distance then `SpawnId`, like `nearest_player_pos`) used by tab-target, click-select (testable without a window), NPC nearest-player and `interactable`, and one "collect into a `Vec` sorted by `SpawnId` before writing" pattern for the entity FSM interpreter, `resolve_pending_behaviors`, `despawn_timer` and the stat loops, recorded as a rule in `capabilities/CLAUDE.md`. *Recommended: log both as the shape of D4 (not part of D5); D4's plan is written after D5's findings.*

## Redesign candidates (not in D5; to log in the backlog once Frank has answered)
- R1 `ExecutedActionLog`/`SimTrace` in core (Open question 2 B or Phase 5). R2 a stable-hash `Digest` in core, published per tick into `DebugState` (shared by Phase 5, the
  cross-platform harness and the browser suite's `#debug-state`). R3 a runtime `PerturbOrder` debug facility so the native-versus-WASM harness can stress query
  order too. R4 `StatMap` threshold and expiry event names carrying the owner's `SpawnId` (today two entities' identical names hide who fired: a determinism
  blind spot and a designer-facing ambiguity). R5 a test harness that lets `add_message` own the message buffers (the non-rotating-buffer quirk the recorder
  must live with).

## Acceptance criteria
- Given scenario S1 and three Apps with different seeds for P1/P2 (and P0), when the same script runs, then every `(SimTick, control_seq)` has an identical record
  and digest, or the test fails naming the first differing key with both records.
- Given the `HashMap` canary (16 or more entries) and the query-order canary, when they run under the harness, then each is reported as a difference. (The
  harness can fail, and it can see query order.)
- Given a known-fixed D1 order dependence reintroduced by a temporary patch, then at least one test fails; given the `SpawnId` tie-break broken in `nearest_player_pos`,
  then the perturbed App fails the matching scenario.
- Given a record, then no `Entity` id appears in its text form, and `GameVariables` keys appear sorted.
- Given an App with and an App without the recorder, then `inspect_schedule(FixedUpdate)` order and conflicts for the engine's systems are identical and one scenario's
  action log is identical.
- Given the D4 sweep, then every named site (including the four the backlog does not name) has a recorded pass or an `#[ignore = "D4: <site>"]` test (per Question 1).
- Given the new files, then `cargo test -p ironhold_core --test two_app_determinism_tests` passes alone, the full one-at-a-time loop passes, and `cargo check -p ironhold_cli` is clean.

## Results (2026-12-03)
- Shipped as planned, with the Q2 B engine hook (`ExecutedActionLog`); S1 (synthetic ties) was folded into S2's tie scenarios on the real demo scene. 12 tests run green, 7 `#[ignore = "D4: ..."]` tests hold the findings (all 7 fail when run with `--ignored`).
- Sites found: stat threshold events, NPC event emission, NPC nearest visible player, `interactable_system`, Tab-target tie, and (after the review made the perturbation continuous) `despawn_timer_system` and `resolve_pending_behaviors` entry actions. Passing with a non-vacuous check: one zombie death and
  corpse swap (P1, P2, P0, P3), a Replace load with delayed events and spawns pending, an attacked NPC between two
  equidistant players (mutation check: removing the `SpawnId` tie-break in `nearest_player_pos` fails it).
- Lessons: two scenarios first passed vacuously (Tab picked nothing; physics bodies settle on different heights, which breaks a bit-equal tie), so every scenario asserts that it did something
  and places the tied entities right before the action. The recorder shifts the topological order of unordered systems when installed (the invariance test compares the set, the conflicts and the
  final state instead of the sequence). The conflict dump found no unordered engine pair that shares sim state.
- Not done (logged in the backlog): cadence equivalence, a gamepad scenario, click-select, `UseItem` through a scenario, the stat-modifier-expiry and `collectible`/`trigger_zone` sites.
- **Code-review round (2026-12-03):** the architect and debug-detective found that the one-shot perturbation was undone by the first runtime insert (the despawn-timer and burst tests were
  green by construction) and that runtime spawns had inert path-loaded behaviours. Fixed: P1/P2 re-apply every tick, a seed-0 full reverse, P0 before the scene, a `FixedFirst` swap of every
  `PendingBehavior` for a pre-added handle, a wider digest (global stats, current target, NPC state, modifier details, panels, container, watermark), vacuity checks on the NPC and interact
  tests, an entity-id leak test over every section of a real scene, the conflict dump asserted empty. Both tests then went red and are now ignored D4 sites. Mutation check re-run: killed.
- Sites D5 did not sweep (status unknown): entity FSM outer loop, `dialogue_tick_system`, stat modifier expiry, `collectible`/`trigger_zone`. Acceptance criterion "every named site has a pass or
  an ignored test" is therefore only partly met; the D4 backlog entry lists them.
