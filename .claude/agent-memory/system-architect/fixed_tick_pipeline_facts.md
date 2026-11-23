---
name: fixed_tick_pipeline_facts
description: Verified Bevy 0.18 facts + recurring traps for moving the gameplay pipeline into FixedUpdate (gameplay_fixed_tick_pipeline.md review 2026-10-02)
metadata:
  type: project
---

Verified against vendored bevy_time/bevy_ecs/bevy_app 0.18.0 during plan-review of `planning/features/gameplay_fixed_tick_pipeline.md` (verdict: needs more design work, 5 blocking).

Bevy facts:
- `run_fixed_main_schedule` swaps generic `Time` to `Time<Fixed>` per tick, restores Virtual after (fixed.rs:240-256).
- Message buffers flip only when `MessageRegistry.should_update == Ready`, set by `signal_message_update_system` in FixedPostUpdate → max one flip per frame, none on 0-tick frames. Cross-schedule delivery exactly-once; a *gated* reader (run_if false) across 2 flips loses messages.
- Every schedule run applies final deferred commands (`apply_final_deferred` default true) → FixedUpdate commands visible to Update same frame.
- `TimeUpdateStrategy::ManualDuration`: FIRST `app.update()` runs 0 ticks (Real::update_with_instant returns early on first call). `FixedTimesteps(n)` strategy exists for N-tick tests.
- `accumulate_overstep(period)` while Virtual paused → one tick per frame with dt=1/64 AND advances Time<Fixed>::elapsed. `world.run_schedule(FixedMain)` from an exclusive system instead keeps generic Time = Virtual (dt 0).
- `.before/.after(fn)` against a system absent from that schedule is silently a no-op → moving a system across schedules kills edges without error.

Recurring traps found:
- D3's `Execute` chain includes cosmetic particle systems (simulate_pool, rebuild_pool_meshes, decals) — never re-home it wholesale.
- "Pause control tick" must whitelist control sets (Interpret/Execute), not blacklist sim sets; cooldown_tick/despawn_timer/dialogue timer are dt-consumers hidden in "control-looking" sets.
- A SimInput latch cleared at end of each tick is invisible to Update readers.
- `audio_state_system.before(fsm_interpreter_system)` exists for mute_on_start ordering — easy to forget.

**How to apply:** when reviewing any schedule-move plan, check these before trusting cross-schedule claims. Related: [[schedule_update_vs_fixedupdate]], [[schedule_ordering_mechanism]], [[time_and_animation_advance]].

**Round-2 review (2026-11-19, plan rev 2 at ef169e7; verdict: needs more design work):**
- Control-tick trigger must NOT be `!SimClock::is_running()` alone: `spawn_scene_v2` (Update) releases `Menu` while `Time<Virtual>` is still paused; with `apply_sim_clock` in FixedUpdate, zero ticks run and nothing ever unpauses (deadlock). Trigger on `Time<Virtual>::is_paused() || !running`; latch `SimActive = running && !virtual_paused`.
- Rapier `TimestepMode::Fixed` steps its own `dt` (bevy_rapier3d-0.33 context/mod.rs:809), ignoring `Time` → "dt=0 second line of defence" is false for physics; ticks k+1..N after a mid-frame pause also run with generic Time = Time<Fixed> (dt 1/64).
- bevy_ecs 0.18 `Dag::flatten` (graph/dag.rs ~585): an EMPTY set that has configured neighbours passes edges through (a->S->b becomes a->b); an unconfigured set in that schedule is a silent no-op. A dead-edge test must check set targets too, not only system-type targets.
- Hidden capture->executor channels beyond LoadedInventoryUi: `PendingJoinGamepad` (Entity, reset to None at the top of every `unclaimed_gamepad_trigger_system` run, input.rs:105, taken by JoinPlayer action_executor.rs:1669); `menu_action` is a single `Option` (overwritten across a 0-tick frame); `backend_glue_system` writes `GameVariables` directly (wall-clock lobby expiry); `aim_target`/`click_select`/`tab_targeting` write PlayerTarget+CurrentTarget+GameVariables+GameEvent.
- `dialogue_tick_system` reads UiEvent+GameEvent: putting its sim half under a set run_if = gated message reader.
- `drain_spawn_queue_system` is one monolith (players, cameras, nameplates, stat UI); GLB colliders depend on scene instancing → "logical spawn incl. collider" split is a large refactor, not a sub-bullet.

**Round-3 review (2026-11-19, plan rev 3 at 9084c75; verdict: Phases 1-2 Ready, 3-4 need more design):**
- `keep_messages_flowing_while_held` only re-arms `should_update = Ready` (sim_clock.rs:106) -> still max one flip/frame, so "redundant but harmless" next to a control tick is TRUE. But its doc invariant "FixedUpdate readers only read FixedUpdate-written messages" breaks for ANY capture->FixedUpdate message while no control tick exists (e.g. a Phase-3 BackendReply applier): lost after 2 held frames.
- `BackendReply` is already an enum in runtime/backend.rs:142 (adapter reply payload); `apply_reply` needs `&mut BackendHub` (in_flight, lobby gens) which the executor also writes -> a capture/apply split shares hub state.
- cursor_capture.rs: with no runner report (native) it sets `lock.locked = true` on the click itself; action_bar.rs:283-291 relies on running BEFORE it so the capturing click does not fire a mouse-button slot. Moving cursor_capture ahead of action_bar_input (capture layer) breaks that.
- real_pause.md:109/116 explicitly: `target_auto_clear_system` must NOT be gated and a condition on `GameStreamSet::Targeting` is forbidden for that reason.
- PendingJoinGamepad's consumer is the JoinPlayer executor arm (rule-driven), not default_panel_actions; today's `assign_handoff` end-of-Execute stale-clear (panel_defaults.rs:143-151) is already the right per-tick FIFO pattern.
- Phase 1 code review (2026-11-19, feature/fixed_tick_timers, verdict sound): until Phase 4 a timer ARMED by the executor (Update) starts counting at the next frame's first tick, so absolute expiry SimTick is still frame-cadence-dependent; only the duration in ticks (ceil(d*64)) is fixed. A rule-re-armed repeating timer that fires on a non-last tick of a multi-tick frame loses that frame's remaining ticks (not "one step"). Test harness: `Messages<GameEvent>` is init_resource'd before GamePlugin so it is NOT in MessageRegistry (never flips in tests; pause_tests.rs comment). Generic `Time::advance_by` before `app.update()` is overwritten in `First` (dead in action_tests/local_coop).
- Phase 2 code review (2026-11-19, feature/sim_input, verdict sound design, 1 blocking test break): any `run_system_once(input_translator_system)` test now reads an EMPTY latch unless it runs `sim_input_capture_system` first -> `first_person_tests::toggle_run_mode_only_reports_the_press` fails and `gamepad_binding_tests::test_none_key_binding_is_unbound`'s jump half went vacuous. Harness facts: no `InputPlugin` (ButtonInput never cleared/edges persist); re-sending `RawGamepadButtonChangedEvent` at the same value while held is filtered (no new edge) - a retry loop must release first. `ButtonInput::release` keeps `just_pressed` (press+release in one frame still an edge). Keyboard edge Vec order follows ButtonInput's HashSet -> sort before Phase 5 records it.
**Round-4 review (2026-11-23, Phase 3 only, plan rev 4 at 08e81e0; verdict: needs more design work, UI-only part is sound):**
- auto_insert_apply_deferred.rs:150-166: a sync point is ALWAYS inserted before an exclusive target, even across `*_ignore_deferred` -> any `BeforeFixedMainLoop` system's Commands are applied before `run_fixed_main_schedule`. So moving `spawn_scene_v2` there makes the new world visible to the SAME frame's tick(s), with `GlobalTransform` = IDENTITY (Transform `require(GlobalTransform)` default, bevy_transform transform.rs:71) until Rapier's propagate in SyncBackend; `npc_behavior` reads GT of NPCs and players before that (npc.rs:254,313) -> everyone at origin, distance 0 on the load tick. Not "identical timing".
- Rapier 0.33 registers `sync_removals` in the fixed SyncBackend chain too (plugin.rs:149), not only PostUpdate (:295); old bodies still in the query context for systems before SyncBackend in that tick.
- `global_input_system`/`unclaimed_gamepad_trigger_system` return unless `AppState::InGame` (input.rs:48,108); a Replace spawn only happens in LoadingScene/LoadingProject and sets InGame via NextState (applied next frame) -> no global key fires on the load frame, today or after; docs/30:403-404 "keys work on the very first frame" is false. New UI nodes have no Interaction edge until next PreUpdate.
- Once `unclaimed_gamepad_trigger` (consume_pad_button) and `sim_input_capture` share `BeforeFixedMainLoop`, both write `SimInput`: capture MUST be ordered first or the Phase 2 join-edge fix silently regresses.
- RunFixedMainLoop and Main/FixedMain executors are SingleThreaded (bevy_app main_schedule.rs:306-310); BeforeFixedMainLoop runs every frame, including 0-tick frames.
- Dead-edge test mechanism: `schedule.graph().system_sets.iter()` + `graph().dependency().graph().neighbors_directed(NodeId::Set(k), ..)` + `systems_in_set` after initialize; flag every empty set that is an ordering endpoint (SystemTypeSet or named) unless allowlisted. "member OR configured neighbour" is too lax (an empty set whose neighbours are empty passes nothing).
**Round-5 review (2026-11-23, Phase 3 rev 5 at 726db64; verdict Ready with small fixes):**
- Dead-edge scan facts: `update_graphs` adds every dependency-target set to the hierarchy too, so `systems_in_set` returns Ok(empty) (not SetNotFound) for a `.after(fn_in_other_schedule)`; `ambiguous_with` sets are NOT in hierarchy (SetNotFound) but have no dependency edges; `SystemSets::iter` still yields after build (conditions are `mem::take`n, entry kept); `dependency()` keeps set nodes after build (flatten works on a clone); `neighbors_directed` on an absent node is empty, no panic.
- Bevy's `RunFixedMainLoopSystems::AfterFixedMainLoop` is a configured chain endpoint and EMPTY in Ironhold -> must be allowlisted. `inspect_schedule` panics on a scratch App (tracked-resource `unwrap_or_else` panic) and calls `app.finish()` each time (not idempotent) -> the dead-edge scan needs its own helper.
- `#[derive(SystemParam)]` folds >16 fields into nested tuples (bevy_ecs_macros 0.18 lib.rs:339-347): bundles have no 16-field ceiling.
- During an ordinary LoadScene the clock is NOT held; the executor clears `open_panels` so the bag hides before the load frame; `spawn_scene_v2` resets `LoadedInventoryUi::default()` (scene_loader.rs:1196), so payloads written by capture on the load frame are wiped (assign handoffs then no-op; `take_menu_quantity` falls back to `(1, true)` = ALL units, harmless only because the bag is already hidden).
- Moving the UI chain out of `Update` kills `dialogue_tick.after(button_system)` (lib.rs:467) and `action_bar ... .after(bar_assign_click_system)` (action_bar.rs:156) in the same commit: a dead-edge test landed first turns that commit red unless they go with it.

- Bevy 0.18 single_threaded executor evaluates set conditions lazily at first member (single_threaded.rs:83-105); `FixedFirst`/`FixedLast`/`RunFixedMainLoopSystems::BeforeFixedMainLoop`/`resource_equals` all exist. Rapier nests RapierTransformPropagateSet/RapierBevyComponentApply in SyncBackend, so a SyncBackend run_if gates them too; `sync_removals` stays ungated in PostUpdate.
