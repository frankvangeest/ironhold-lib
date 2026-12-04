# Feature: D4 - tie-break simulation loops by `SpawnId`

_Status: Done (shipped 2026-12-04; plan-review round 1 and code-review round 1 done, Frank accepted every recommendation, playtest passed 2026-12-04)_
_Planned at: `094eff6` (2026-12-04)_

## What

Every simulation loop that decides an outcome, or orders its writes, by the order a query returns entities in gets an explicit tie-break by id, so the same
scripted scenario gives the same events, actions and state whatever the table-row or archetype order of the entities is. Nothing a designer authors changes
except in cases that were already undefined:

- two Tab targets at the same distance, two players at the same distance from a monster, two monsters spotting the player or dying in the same step: the one whose
  id sorts first wins (or acts first);
- two interactables in range of one press: **every one still fires, now in id order**. For an exclusive outcome (two `OpenContainer`s) the later action
  overrides the earlier one, so the panel ends on the chest whose id sorts **last** (round-1 UX/architect correction: the plan first said "lowest wins", which is
  false for this case).

## Why

D5 (`tests/two_app_determinism_tests.rs`) proved the problem and pinned it: seven failing `#[ignore = "D4: ..."]` tests. This is the last blocker of the
"same input gives the same outcome" promise (`docs/30_runtime_events_and_logic.md`) and of every later replay, lockstep or cross-platform harness
(`docs/dev/40_determinism_and_networking.md`). D3 fixed the *system* order; D4 fixes the *entity* order inside a system.

## Approach

**One pure `&str` helper, one pattern.**

- `runtime/ordering.rs` (new, pure, no ECS types): `cmp_id(a: Option<&str>, b: Option<&str>) -> Ordering` (byte order of the string; no id sorts last; two
  equal or missing ids compare `Equal`, so a stable sort keeps query order, the only residual) and `cmp_dist_then_id` (`f32::total_cmp` on the distance, then
  `cmp_id`; never `partial_cmp().unwrap_or(Equal)`, which is not a total order with NaN and may panic a Rust >= 1.81 `sort_by`). It takes `&str` because not every key
  is a `SpawnId` (`NpcAgent.npc_id`, `TriggerZoneId`, `TargetClick`). It **absorbs the existing copies**: `nearest_player_pos` (`npc.rs` ~166-196), the aim-target
  comparator (`targeting.rs` ~525) and the new sites, so there is one source of truth. `SpawnId` gains `Ord`/`Eq` derives with a doc line "`Ord` is the engine's
  tie-break order". Unit-tested without Bevy.
- **Pattern, in order of preference:**
  1. *Collect the writes, stable-sort, write.* Mutate in query order, push `(id, payload)` for every event or action into a `Vec`, `sort_by` (stable, never
     `sort_unstable`: `stat_threshold_system` relies on stability to keep `stats.ron` declaration order inside one entity) only when the `Vec` is non-empty, then
     write. Free on a quiet tick, which matters because the stat systems run every tick.
  2. *Sorted entity list.* Where a write depends on per-entity state that changes during the loop (the entity FSM), build a `Vec<Entity>` sorted by id once per step,
     only when there is work, then `get_mut`.
  3. **Not** `query.iter_mut().sort::<&SpawnId>()`: `SpawnId` was not `Ord`, a lens outside the query's access panics, an `Option` lens sorts `None` first (contradicts
     "no id sorts last"), every call builds a `QueryState` and allocates, and `Changed`/`Added` inside it use the world tick, not the system's.
- **Nearest-wins loops** compare `(distance, id)` explicitly (`cmp_dist_then_id`), they do not rely on a pre-sorted input feeding a strict `<`.
- Sorting the loops that issue `Commands` (`resolve_pending_behaviors`, `despawn_timer`) also normalises downstream row order; that is a side effect and must not
  become load-bearing (said in the rule).

**Sites. Known (8; the entity FSM outer loop was "unswept" in the first draft, and is a co-cause of several D5 tests):**

| # | Site | Fix |
|---|---|---|
| 1 | `entity_fsm_interpreter_system` (`entity_fsm_interpreter.rs` ~30-34): entity-major, so action order follows query order whatever the event order is | sorted `Vec<Entity>` by `SpawnId`, built only when `events` is non-empty (**fix first**; the zombie, NPC and spawn-burst D5 tests need it) |
| 2 | `stat_threshold_system` (`stats.rs` ~116) | collect `(owner id, event)`, stable-sort, write (global `LoadedStats` first, as today) |
| 3 | `npc_behavior_system` event emission (`npc.rs` ~236) | collect `(npc_id, event)`, stable-sort, write |
| 4 | `find_nearest_visible_player` (`npc.rs` ~107-160) | `(distance, id)` comparison; add `Option<&SpawnId>` to `player_query` |
| 5 | `interactable_system` (`interactable.rs` ~46-91): outer player loop and inner interactable loop | players and interactables visited in id order (fire-all kept, see decision 4) |
| 6 | Tab-target tie (`targeting.rs` ~415) and click-select (`targeting.rs` ~263-272, capture layer) | `cmp_dist_then_id`; click-select has no D5 test, so a helper unit test covers it |
| 7 | `despawn_timer_system` (`despawn_timer.rs` ~53) | collect the expired, stable-sort, push `Despawn` |
| 8 | `resolve_pending_behaviors_system` (`entity_spawner.rs` ~582-616) | collect `(id, actions)`, stable-sort, push |

**By construction, no D5 scenario can see them (Rapier handle order does not move under P1/P2, so a perturbed run would be green and vacuous):** the stat modifier
expiry loop (`stats.rs` ~20, same mechanism as site 2), `collectible_system` (~45) and `trigger_zone_system` (~38): collect `(zone or collectible id, event)`, stable-sort,
write. They are tested by feeding the `CollisionEventQueue` directly in two orders. Residuals documented, not fixed: trigger sensors carry `TriggerZoneId`, not a
`SpawnId`, and the events carry no player, so an enter and an exit of one zone by two co-op players on one tick stay in Rapier order; Rapier's own contact order
stays on the expected-divergence list. `dialogue_tick_system` is order-free by inspection (a lookup with a `break`); closed by citation plus site 5.

Already safe (no change): `target_auto_clear_system`, the primary-player-only target events, the action bar (D1), `input_translator_system` per-player messages,
nameplates and other `Update` cosmetics.

**Tests.** D5's seven tests are un-ignored, but one D5 test can need several sites, so the mutation check is **per site** with a site-targeted test (or a helper unit
test), not "its" D5 test. Plus the queue-permutation tests above.

**Docs.**
- `docs/30_runtime_events_and_logic.md`: **one** new subsection "When two things tie" (under Same-frame event order): the rule in designer wording (ids sort
  character by character, not like Explorer: `player_10` before `player_2`; tip: zero-padded lowercase ids, which every shipped project already uses;
  ids the engine generates, `{new_id}` corpses and hot-joined players, follow the rule but cannot be chosen; ties only happen at exactly equal distance, e.g.
  same `spawn_point` or mirrored layouts; fire-all interactables in id order, the last exclusive action wins). One-clause links from every place that
  describes ties: docs/30 lines ~110 (also align "alphabetically"), ~377, ~644, ~646, ~897; docs/20 `targetable`, `target_next`, the NPC rows and the
  `interactable` row (add the fire-all rule and that "within radius" is the 3D distance from the capsule centre); the hot-join section (the joined-player id
  format `{prefab_key}_{counter}`, undocumented today); `docs/STATUS.md`.
- `capabilities/CLAUDE.md` (the rule: a loop whose writes follow iteration order collects and stable-sorts by the helper), `src/CLAUDE.md` "Deterministic
  iteration order" (point to the helper), `docs/dev/40_determinism_and_networking.md` (D4 section, the "Not swept" list), the backlog (fix the stale line numbers
  `targeting.rs:321` -> `:415`, entity FSM `:30`), and removal of every `#[ignore = "D4: ..."]`.

**Redesign candidates (to backlog, not in D4):** R1 nearest-interactable-only per press (decision 4B); R2 co-op ties by `PlayerIndex`; R3 a designer-addressable id for
hot-joined players (an id template on `join_prefab_keys`); R4 a `validate --strict` warning for overlapping interactable radii; R5 entity FSM dispatch
event-major instead of entity-major (decision 7); R6 owner ids in stat events; R7 player identity on collision-derived events.

## Tasks

- [x] `runtime/ordering.rs` helper (`&str`), `Ord` on `SpawnId`, migrate `nearest_player_pos` and the aim comparator; unit tests
- [x] Fix sites 1-8, then modifier expiry, `collectible`, `trigger_zone`; un-ignore the seven D5 tests
- [x] Per-site mutation checks; queue-permutation tests for the collision readers
- [x] Tests: full one-file-at-a-time loop, `cargo check -p ironhold_cli`
- [x] Docs as listed above

## Playtest (step 8 mapping, to confirm at that step)

`stats_demo`: stand between `shrine_mana_01` and `shrine_speed_01`, press F (both fire, mana first). `3rd_person_game_demo`: kill `zombie_02` and `spider_01` next to
each other, press F between the corpses (the same corpse panel every run). No shipped demo needs a data change (UX review: no project relies on which entity wins).

## Open questions (decisions for Frank, 2026-12-04)

1. **Scope.** (A) One branch: sites 1-8 plus the three by-construction sites. (B) Sites 1-8 now, the three as a follow-up. **Recommendation A, now required:** the entity
   FSM is a co-cause of several D5 tests, and the others are small.
2. **Tie-break key.** (A) Byte order of the id string. (B) Natural/numeric order. (C) `PlayerIndex` for players. **Recommendation A** (both reviewers); C logged as R2.
3. **No id.** (A) Sorts last, query order among themselves, documented, no per-tick log. (B) `debug_assert`. **Recommendation A.**
4. **Interactables.** (A) Fire-all in id order (the docs say the last exclusive action wins). (B) Nearest only, tie by id. **Recommendation A now**; both reviewers
   agree B is probably the better design and the UX review wants it queued right behind D4. Your call: queue R1 behind D4, or Icebox.
5. **Ordering mechanism.** (A) Collect writes, stable-sort when non-empty (the entity FSM gets a sorted entity list). (B) A `SimOrder` resource. **Recommendation A.**
6. **Guard.** (A) The un-ignored D5 tests, per-site mutation checks, queue-permutation tests, helper unit tests and the rule in `capabilities/CLAUDE.md`. (B) A
   source-scan lint too (not reliably scannable). **Recommendation A.**
7. **Entity FSM dispatch order (new).** (A) Keep entity-major, entities in id order (smallest change). (B) Event-major: for each event, for each entity in id order
   (actions then follow causal event order, so upstream event-order fixes propagate; cross-entity order changes, but it is undefined today). **Recommendation A in
   D4, B logged as R5** (it is a semantic decision with its own doc change).

**Answers (Frank, 2026-12-04): "I accept recommendations."** 1 A, 2 A, 3 A, 4 A (fire-all in id order; the nearest-only redesign R1 is queued directly behind D4, the
UX reviewer's preference, since Frank accepted the recommendation without naming Icebox), 5 A, 6 A, 7 A (event-major dispatch logged as R5).

## Results (2026-12-04)

- Ten sites fixed: the eight named ones (entity FSM interpreter, NPC event emission, NPC nearest visible player, `interactable_system`, tab-target and click-select, stat
  threshold events, `despawn_timer_system`, `resolve_pending_behaviors_system`) plus modifier expiry, `collectible` and `trigger_zone` (exits first, then enters, each in
  zone-id order). The seven D5 `ignore`s are gone (20 two-App tests pass); `tests/entity_order_tests.rs` (4 tests) covers the collision readers and the stat events.
- One `&str` helper in `runtime/ordering.rs` (`cmp_id`, `cmp_dist_then_id`), `Ord` on `SpawnId`, collect-and-stable-sort everywhere; every site is mutation-killed.
- Code review round 1 (alignment, architecture, debug-detective, UX): trigger-zone exits-first, a NaN-distance guard, a click-select tie unit test, a two-player interact
  scenario and doc corrections were fixed; the redesign candidates R1-R10 are in `planning/backlog.md`.
- Playtest passed (Frank, 2026-12-04).

## Acceptance criteria

- Given the seven D5 scenarios, run under P1, P2, P0 and P3, every record matches the unperturbed run and no `#[ignore = "D4: ..."]` is left.
- Given two equidistant Tab targets, two players equidistant from an NPC, or two interactables in range, the same input gives the same outcome every time: the first
  id wins a nearest-wins tie, and fire-all interactables act in id order.
- Given the collision readers fed the same events in two orders, the emitted events are identical.
- Reverting one site's fix turns that site's test red.
