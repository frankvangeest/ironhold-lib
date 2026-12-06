# Feature: one sim-owned "hidden" rule for targeting, aim and NPC (D4 redesign R1b)

_Status: Done (shipped 2026-12-06 after playtest; plan-review round 1 done, Frank accepted every recommendation 2026-12-04)_
_Planned at: `bf8b647` (2026-12-04)_

## What

R1 made `interactable_system` skip entities carrying the simulation-owned `GameplayHidden` marker (set only by `Action::SetEntityVisible(visible: false)`), because
`Visibility` is presentation state: the animation guard inserts `Visibility::Hidden` on every `animation_policy` entity at spawn and reveals it when its asset is ready (or
after a 5 s failsafe), so a fixed-tick system that reads it depends on asset IO timing (not replay-deterministic, different on native and WASM). More fixed-tick
readers still read `Visibility`:

- `targeting.rs`: click-select (~265 `click_select_capture_system`), Tab (`is_hidden_target` ~320, used at ~438), the crosshair/aim pick (~548 `aim_target_capture_system`),
  `valid_target` (~327) and `target_auto_clear_system` (~732);
- `npc.rs` ~247/275: a hidden NPC stands still, zeroes linvel and `continue`s after `mem::take` of its queues.

R1b moves the tick-side readers to `GameplayHidden`, so "hidden" means one thing in the simulation. The capture side (click, crosshair) additionally keeps skipping
`Visibility::Hidden` ("pick what you can see").

## Why

Same determinism argument as R1 (the D5 harness cannot see it because the tests spawn `Visible`), and today "hidden" means two things: a corpse or merchant that the loading
guard still hides is interactable but not targetable. It also closes the reveal-guard bug (the guard overwrites a designer's `SetEntityVisible(false)`), which after R1 leaves
an animated entity visible but unusable.

## Decisions (Frank, 2026-12-04: accepted every recommendation)

1. **NPCs move to the marker (A).** `npc.rs` uses `Has<GameplayHidden>`. New hazard, accepted and tested: NPC edge events (e.g. `npc.player_reached`) fire only on a state
   change, so an NPC acting before its `PendingBehavior` resolves can lose them (a zombie then does not attack until the player leaves and returns). Today's `Visibility` check
   masks most of this by accident of load timing. The earlier "loading screen covers it" claim was wrong. Logged as redesign R-c ("events before the behaviour resolves are
   dropped"; preload behaviours).
2. **Fix the reveal guard at all THREE sites (yes).** `animation.rs` ~107 (failsafe) and ~394 (pose confirmed) and `entity_spawner.rs` ~540
   (`animation_policy_loader_system`, which covers merchants, NPCs, monsters and players) skip the `Visibility::Inherited` insert for a `GameplayHidden` entity, through one
   shared `reveal_blocked: Query<(), Or<(With<OwnBodyHidden>, With<GameplayHidden>)>>`. Tests mirror the `OwnBodyHidden` ones (`tests/animation_seek_freeze_tests.rs` ~320/~345).
3. **Capture vs tick split (A).** The capture systems (click-select, aim) skip `Visibility::Hidden || GameplayHidden` (replay-safe: the choice is recorded by id). The tick side
   (`valid_target`, `is_hidden_target` in Tab, `target_auto_clear_system`, NPC) uses the marker only. Documented in `capabilities/CLAUDE.md` as the capture-vs-tick rule.
4. **Guard (B): an access-based test**, not a file-name scan. In `tests/schedule_order_tests.rs`: no `FixedUpdate` system reads `Visibility` (via `support::inspect_schedule`
   and `component_id::<Visibility>()`), with a short allowlist, one reason each (panel queries, slot-menu/bar-assign).
5. **Marker home (A):** `runtime/scene_manager/mod.rs` next to `SpawnId`. Every `crate::capabilities::GameplayHidden` path is updated directly, no re-export shim.
6. **`SetEntityActive` deferred.** Logged as a candidate (also: the hidden `training_dummy` keeps its collider, `training_dummy.behavior.ron` 16-17).
7. **Leave the monsters' leftover `SetEntityVisible(true)` in `alive` entries alone** (unverified bind-pose flash, RON change). Logged with redesign R-a.

## Approach

1. Move `GameplayHidden` to `runtime/scene_manager/mod.rs`; update every import/path (`interactable.rs`, `action_executor.rs`, `tests/support/determinism.rs`, docs).
2. `targeting.rs`: `is_hidden_target` becomes a marker check (`Query<(), With<GameplayHidden>>` replaces `Query<&Visibility>` on the tick side); the two capture systems also
   skip `Visibility::Hidden`.
3. `npc.rs`: the `Option<&Visibility>` column becomes `Has<GameplayHidden>`.
4. Reveal guard at the three sites (decision 2).
5. Guard test (decision 4).
6. Tests:
   - tests that hide by `Visibility::Hidden` to mean "dead/hidden" (`aim_target_tests` ~176/300/320, `local_coop_tests` ~4423, `corpse_loot_interact_tests` finding-2 test ~787) insert `GameplayHidden` instead;
   - one test per tick system that a presentation-only `Visibility::Hidden` does NOT hide a target or an NPC (and one that capture skips it);
   - `npc_tests`: marker stops the NPC, bare `Visibility::Hidden` does not; a test for the lost-edge-event hazard (decision 1);
   - D5 scenario with a guard-hidden NPC: insert `Visibility::Hidden` after behaviour activation (follow `two_app_determinism_tests.rs` ~470); `GameplayHidden` is already in the digest (R1);
   - reveal-guard tests (decision 2);
   - mutation check per site.
7. Docs: `docs/20` ~511, ~2083 (`click_selectable`), ~2084 (`targetable`), ~2359, ~4048 (`SetEntityVisible`, incl. a warning that hiding an NPC mid-attack leaves an invisible
   frozen monster still hurting), NPC rows, fix the stale ~2068 "permanently hidden"; `docs/30` ~120, ~216, ~738, ~495 ("nearest player it can see"), ~1188-1193;
   `capabilities/CLAUDE.md` (Targeting and `target_auto_clear` sections plus the capture-vs-tick rule); `docs/dev/animation-pipeline.md`. Scope the "hidden" wording: colliders,
   `trigger_zone`, `collectible` and NPC detection of a hidden player ignore the marker. Note that a hidden NPC drops queued events after `mem::take`.
8. Backlog: R1b done, reveal-guard bug fixed; log redesign candidates R-a, R-b, R-c below.

## Redesign candidates (logged, not in this feature)

- R-a: one presentation system derives `Visibility` from `GameplayHidden`/`OwnBodyHidden`/`awaiting_reveal`; then remove vestigial revive actions from monster `alive` entries.
- R-b: `SetEntityActive`; NPC detection of hidden players; colliders on hidden entities.
- R-c: entity-FSM events dropped before `PendingBehavior` resolves; preload behaviours.

## Tasks

- [x] Marker to `scene_manager/mod.rs`; update every path
- [x] `targeting.rs` (capture + tick split), `npc.rs` on the marker
- [x] Reveal guard at the three sites
- [x] Tests (list above) + mutation checks per site + the access-based guard
- [x] Docs, backlog (R1b done, bug fixed, R-a/R-b/R-c logged)
- [x] `cargo check -p ironhold_cli`, the one-file-at-a-time loop

## Results (2026-12-06)

- `GameplayHidden` lives in `scene_manager/mod.rs`; the tick side of targeting and `npc_behavior_system` read it, the capture systems also skip `Visibility::Hidden`; the three
  reveal sites skip a `GameplayHidden` entity; `schedule_order_tests::fixed_update_systems_do_not_read_visibility` guards the rest (allowlist: `action_executor_system`).
- Mutation check: five of six reversions turn a test red. The survivor (aim capture without its marker check) is redundant by design: `valid_target` on the tick side rejects
  the same entity.
- Not built: a dedicated test for the lost-edge-event hazard (needs a real behaviour setup; logged as R-c), a click-capture test for a presentation-hidden entity.

## Playtest (step 8 mapping)

wasm-perf review skipped (no new per-frame work).

- `local_coop_demo` room3 `click_target_test`: T-cycle to the sphere, kill it; both targets clear; T skips it while hidden; selectable again after 5 s.
- `first_person_starter` training_dummy: the crosshair does not pick it while hidden and picks it again once shown.
- `3rd_person_game_demo`: T-target a zombie, kill it (despawned after the corpse swap, not hidden): regression check only.
- Cold-cache "Slow 3G" web load: accepted that a monster may move before its model shows.
- The reveal-guard fix is engine-test-only (nothing shipped hides an animated entity).

## Acceptance criteria

- Given an entity hidden by `SetEntityVisible(false)`, it cannot be Tab-, click- or crosshair-targeted, a held target on it clears, and an NPC carrying it does not act; shown again it does.
- Given an entity with only `Visibility::Hidden` (what the loading guard sets), Tab and a held target still work and an NPC still acts; click and crosshair skip it (not yet visible).
- Given a designer-hidden animated entity whose asset finishes loading (any of the three reveal sites), it stays hidden.
- No `FixedUpdate` system outside the allowlist reads `Visibility`.
- The D5 scenarios stay green under P0-P3.
