//! The declared order of the message -> interpreter -> executor pipeline (D3,
//! `planning/features/done/gameplay_pipeline_system_sets.md`).
//!
//! **Unstable:** these sets are `pub` only so tests (and the future two-`App` determinism test) can read the graph; do not
//! order gameplay systems against them from outside `ironhold_core`.
//!
//! ```text
//! FixedUpdate (the simulation, since Phase 4c): Emit  ->  Interpret  ->  Execute  ->  PostExecute
//!          One tick: movement chain -> `Emit` (`World` first, then `Targeting`: click, Tab, auto-clear, crosshair; `ActionBar`: cooldowns, slot input;
//!          `Interact`; `DelayedEvents`; `Stats`; then `DirectActions`: behaviour activation, despawn timers; then `Dialogue`: the sim half) ->
//!          `Interpret` (`fsm_interpreter_system`, `entity_fsm_interpreter_system`) -> `Execute` (`flush_pending_intent`, `default_panel_actions`, the
//!          executor, `apply_sim_clock`, `stat_effective_value`, `stat_threshold`, the spawn drain, `reconcile_player_slots`, `clear_tick_payloads`) -> `PostExecute`
//!          (`npc_hit_relay`, `apply_bar_assignments`) -> `motion` -> `mark_dirty_trees` -> Rapier. The edges there are normal ones (sync points as
//!          before), not `*_ignore_deferred`. **The `SimActive` latch gates the groups with no always-run member as a set condition** (`World`,
//!          `ActionBar`, `Interact`, `DelayedEvents`, `Stats`, the movement and `motion` chains, the Rapier sets); `Targeting`, `DirectActions` and
//!          `Dialogue` are mixed groups with per-system conditions (`target_auto_clear`, `resolve_pending_behaviors` and the dialogue sim half are
//!          always-run), and **`Interpret`, `Execute` and `PostExecute` are the always-run row**: they also run in the control tick, with the latch off.
//!
//! Update (render rate): Emit  ->  Execute  ->  PostExecute   (`Interpret` is not configured there any more)
//!          Emit    = `Scene` (`check_project_loaded` -> `spawn_scene_v2`), then `Game`'s `Backend` (`backend_glue`, Phase 4d, deferred): both write
//!                    messages the next tick's interpreters read.
//!          Execute = the render-rate tail that drains persistent queues the executor filled (dynamic stat widgets, particle effects, decals, the pool).
//!          PostExecute = the projections of sim state (bag, container, slot menu, action-bar slot visuals, the audio mirrors, scene-event readers).
//!          (`EmitSet::{DirectActions, Dialogue}` and the other `GameStreamSet`s stay configured, with no members, so edges pass through.)
//!
//! Before the tick, once per frame (`RunFixedMainLoop`, `BeforeFixedMainLoop`), the capture layer (fixed-tick plan, Phases 3 and 4b):
//!          CaptureSet::Latch (`sim_input_capture_system`) -> CaptureSet::Ui -> CaptureSet::Cursor (`cursor_capture_system`) -> CaptureSet::Control
//!          Ui = global_input -> unclaimed/claimed gamepad -> button -> icon_button -> inventory_slot_click -> bar_assign_click
//!              -> action_bar_click_capture -> click_select_capture -> aim_target_capture
//!          The UI systems write `UiEvent`s and payloads that the fixed tick's interpreters read in the frame's first tick (or the control tick); the rest record into `SimInput`
//!          (slot clicks, click-to-target, the crosshair sample). They read the sim state as of the last tick (the clock, the open panels, the bindings
//!          of the previous frame's load). `Control` is the control tick: one `FixedMain` run per frame while the clock is held.
//! ```
//!
//! # Why
//! The FSM takes the *first matching transition* per event and applies it immediately, so the order in which same-frame
//! events and actions reach the interpreters can change the final `LogicState`. Before D3 the writers of
//! `UiEvent`/`GameEvent`/`SceneEvent` and the direct `ActionQueue` pushers were ordered against the interpreter but not
//! against *each other*: native (multi-threaded) and web (single-threaded) could disagree, and so could two native runs.
//!
//! # Rules
//! - **Every `Update` or `FixedUpdate` system that writes `UiEvent`/`GameEvent`/`SceneEvent`, pushes `ActionQueue` or writes `SimClock`
//!   (or reads those messages) belongs to exactly one of these sets** (the most specific one, never also directly to
//!   `GameplaySet::Emit`). `tests/schedule_order_tests.rs` checks this from each system's real access, so writers hidden
//!   inside `SystemParam` bundles are seen too, and fails on any unordered conflict on those resources.
//! - **Never write `.before/.after(stat_effective_value_system)`.** It is registered twice, both in `FixedUpdate` (the timer chain of `Stats`, and
//!   `GameplaySet::Execute`), and Bevy refuses to build a schedule that orders against a function that has two instances
//!   (`SystemTypeSetAmbiguity`). Order against `GameplaySet::Execute`, or against the neighbours in the fixed chain, instead.
//! - In `Update`, run conditions (`sim_running`, `any_action_slots`, `resource_changed::<SimClock>`) stay on their systems: Bevy
//!   evaluates a *set* condition once, at the first member's turn, and skips every member, which would change behaviour. In
//!   `FixedUpdate` the `SimActive` latch is a *set* condition on exactly the groups with no always-run member (`World`, `ActionBar`,
//!   `Interact`, `DelayedEvents`, `Stats`); a mixed group (`Targeting`, `DirectActions`, `Dialogue`) gets per-system conditions, or an in-body
//!   gate for a message reader (the dialogue sim half), because a gated reader would skip, and later replay, its messages.
//! - `keep_messages_flowing_while_held` stays in `Last`, outside every gameplay set: it must run after every `Update`
//!   reader and before `First`'s message update, touches only `MessageRegistry` and is not a writer. Since Phase 4c it is redundant next to the
//!   control tick (the signal is idempotent: one swap per frame), and it stays in `Last`.
//! - Accepted, unordered: first-person and flycam look (`first_person_camera_system`, `fly_camera_system`) and the orbit camera's right-drag steer gate (`camera_orbit_system`) read `SimClock`
//!   inside the camera chain, which is not ordered against the clock's writers (`spawn_scene_v2`, `action_executor_system`);
//!   the deferred `CameraChainSet` follow-up orders that chain after `GameplaySet::Execute` and removes the allowlist.
//! - **The pause clock** (`SimClock`) is written by `spawn_scene_v2` (`EmitSet::Scene`, `Update`, the Replace-load auto-resume) and
//!   `action_executor_system` (`GameplaySet::Execute`, `FixedUpdate`); `apply_sim_clock_system` runs right after the executor in the tick and is the only
//!   caller of `Time<Virtual>::pause()`/`unpause()`. A release written by `spawn_scene_v2` after the tick is applied by the next frame's tick, or by the
//!   **control tick** when `Time<Virtual>` is still paused (the `|| paused` leg of its trigger): time then resumes the frame after.
//!
//! # Order the docs promise (designer view: `docs/30_runtime_events_and_logic.md`, "Same-step event order")
//! A *step* is one fixed tick (1/64 s), or the control tick of a frame while the clock is held.
//! - `ActionQueue` push order in a step: `DirectActions` (behaviour activation, despawn timers) -> `Dialogue` -> FSM ->
//!   entity FSM -> action-bar flush -> `default_panel_actions_system` (the built-in `BuyItem`/`UseItem` for a click no rule owns).
//!   An action-bar slot's built-in `do_actions` therefore run *after* every
//!   `state_machine.ron` reaction, and dialogue actions run *before* them. **One exception, the step in which a new scene becomes ready:** the FSM's
//!   first part of that step (the old scene's leftover events, then the scene events including `scene.ready`) is pushed to the *front* of the queue, so
//!   the scene's `scene.ready` rules run before the behaviours' `entry_actions` (`scene_manager/scene_ready_order.rs`).
//! - The events the interpreters read in a step: UI events (captured before the tick), then game events: (1) the carry-over from the previous step's `Execute`
//!   (action-bar `activated`, executor events, then `game.paused`/`game.resumed`, then stat-threshold crossings), (2) `cursor.lock_lost`, written by the
//!   capture layer before the tick, then this tick's events in D3's order: the world events (movement, pickups, trigger zones, NPCs), then targeting,
//!   the action bar and interact, then the delayed events, then the modifier expiries; the backend's replies (`Update`, after the frame's ticks) are
//!   read by the next step; then scene events (written in `Update` after the ticks and by the executor). **A step that contains `scene.ready` reads, in
//!   order: the old scene's UI and game leftovers, the scene events, then the UI and game events captured since the load**
//!   (`SceneReadyWatermark`). Stat thresholds and the pause events are always interpreted one step after the action that caused them.
//! - Accepted consequences: the action-bar cost gate sees this tick's regen (`.current`, counted by the tick); on a Replace-load frame the capture layer
//!   still sees the old scene's bindings and nothing fires (`InGame` starts the frame after); `scene.ready` is written by `spawn_scene_v2` (`Update`)
//!   after the frame's ticks and first read by the next frame's first tick (or the control tick), the new scene having been drawn once meanwhile (a
//!   `SetUiVisible` in `scene.ready` flashes for about 1/60 s); **time resumes the step after** the executor released the pause (`Time<Virtual>` is
//!   unpaused by `apply_sim_clock_system` in the control tick or the tick that follows the load).
//!
//! # Observation points for a two-`App` determinism test (D5, shipped: `tests/support/determinism.rs`)
//! The recorder's event reader sits `.after(GameplaySet::Emit).before(GameplaySet::Interpret)` and reads the streams through
//! `scene_ready_order::collect_step_events` with the `SceneReadyWatermark` (the interpreters reorder a `scene.ready` step; a raw read would not match).
//! Its `ActionQueue` snapshot sits `.after(default_panel_actions_system).before(action_executor_system)` and sees the step's complete push order,
//! but not what the executor front-inserts (`UseItem`): the opt-in `ExecutedActionLog` resource records the actions the executor really ran.
//! The digest runs in `FixedLast`. All of them are ungated, so a control tick is recorded too.

use bevy::prelude::*;

/// The four phases of the pipeline, chained in `FixedUpdate` (the simulation) and, without `Interpret`, in `Update` (the render-rate side).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameplaySet {
    /// Everything that *produces* messages or direct actions for the interpreters.
    Emit,
    /// `fsm_interpreter_system` -> `entity_fsm_interpreter_system`.
    Interpret,
    /// `FixedUpdate`: `flush_pending_intent_system` -> `default_panel_actions_system` -> `action_executor_system` -> `apply_sim_clock_system` ->
    /// `stat_effective_value_system` (2nd instance) -> `stat_threshold_system` -> `drain_spawn_queue_system` -> `reconcile_player_slots_system` -> `clear_tick_payloads_system`.
    /// `Update`: the render-rate tail (the dynamic stat widgets, the particle effects, the pool, decals).
    Execute,
    /// `FixedUpdate`: `npc_hit_relay_system`, `apply_bar_assignments_system`. `Update`: the projections of what `Execute` produced
    /// (inventory/container UI, audio mirrors, scene-event readers).
    PostExecute,
}

/// The independent streams inside [`GameplaySet::Emit`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmitSet {
    /// `check_project_loaded` -> `spawn_scene_v2`: runs first so input on a load frame sees one consistent world.
    Scene,
    /// `GameEvent` writers, ordered by [`GameStreamSet`].
    Game,
    /// Direct `ActionQueue` pushers that are not interpreters: behaviour activation, despawn timers.
    DirectActions,
    /// `dialogue_tick_system`: reads both streams and pushes actions, so it runs last in `Emit`.
    Dialogue,
}

/// The capture layer: what reads input once per frame, before the fixed tick, in `RunFixedMainLoop`'s `BeforeFixedMainLoop`.
/// `Latch` (the `SimInput` edge latch) runs first: the unclaimed-pad join trigger consumes its press from the latch, which only works when
/// the latch already holds it. Then `Ui`: the UI/input systems that write `UiEvent`s and the slot-click and click-to-target capture. Then
/// `Cursor` (`cursor_capture_system`: after `Latch` has recorded the lock state as the previous frame left it, so the click that grabs the
/// cursor is recorded as an uncaptured one). Last, `Control`: the control tick (`sim_tick::control_tick_system`), so a Resume click captured
/// this frame is processed this frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureSet {
    Latch,
    Ui,
    Cursor,
    Control,
}

/// The chained sub-streams of [`EmitSet::Game`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameStreamSet {
    /// Physics-tick events: `collectible_system`, `trigger_zone_system`, `npc_behavior_system`. First in `Emit` because they were read before
    /// targeting, the action bar and interact when `FixedUpdate` simply ran before `Update` (docs/30, "Same-frame event order").
    World,
    Targeting,
    ActionBar,
    Interact,
    DelayedEvents,
    /// `backend_glue_system`: online replies become `GameEvent`s and engine-written variables.
    Backend,
    Stats,
}

/// Defines the sets and their order. Systems join them with `.in_set(...)` at their own registration sites, so each
/// system keeps its registration position (insertion order breaks ties on the single-threaded web executor; a few
/// registrations were merged into set tuples, which is harmless for pipeline systems because their order is fixed by edges).
/// `tests/schedule_order_tests.rs` is the manifest of which systems belong to which set. The plugin must be added
/// together with the plugins whose systems are members (`ActionBarPlugin`, `TargetingPlugin`): without it the sets exist
/// but are unordered. Adding it first is only tie-break hygiene.
pub struct GameplaySchedulePlugin;

impl Plugin for GameplaySchedulePlugin {
    fn build(&self, app: &mut App) {
        // `Update`, the render-rate side (fixed-tick plan, Phase 4c): the interpreters moved to `FixedUpdate`, so `Interpret` is not configured here
        // (an empty set with edges is a dead edge). `Emit` (the scene stream, the backend glue) -> `Execute` (the render-rate tail) -> `PostExecute`
        // (the projections), normal edges.
        app.configure_sets(
            Update,
            (
                GameplaySet::Emit,
                GameplaySet::Execute,
                GameplaySet::PostExecute,
            )
                .chain(),
        );

        // The capture layer runs before the fixed loop: the latch first, then the UI systems (see `CaptureSet`). Configured in this
        // schedule only: the same set is never configured in two schedules (a set's configuration is per schedule).
        app.configure_sets(
            RunFixedMainLoop,
            (CaptureSet::Latch, CaptureSet::Ui, CaptureSet::Cursor, CaptureSet::Control)
                .chain()
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        );

        // Inside `Emit`: `Scene` first (normal edges: one sync so Game sees the new scene's bindings and the released
        // clock); the rest use `*_ignore_deferred` so the intra-`Emit` command visibility is unchanged (their commands still
        // flush at the next normal edge).
        app.configure_sets(
            Update,
            (
                EmitSet::Scene.in_set(GameplaySet::Emit),
                EmitSet::Game.in_set(GameplaySet::Emit).after(EmitSet::Scene),
                EmitSet::DirectActions
                    .in_set(GameplaySet::Emit)
                    .after_ignore_deferred(EmitSet::Game),
                EmitSet::Dialogue
                    .in_set(GameplaySet::Emit)
                    .after_ignore_deferred(EmitSet::Game)
                    .after_ignore_deferred(EmitSet::DirectActions),
            ),
        );

        // The game stream, in the order the interpreters should see it: input first, then delayed events, then stat events.
        app.configure_sets(
            Update,
            (
                GameStreamSet::World,
                GameStreamSet::Targeting,
                GameStreamSet::ActionBar,
                GameStreamSet::Interact,
                GameStreamSet::DelayedEvents,
                GameStreamSet::Backend,
                GameStreamSet::Stats,
            )
                .chain_ignore_deferred()
                .in_set(EmitSet::Game),
        );

        // The same sets in `FixedUpdate` (fixed-tick plan, Phases 4a-4c): the whole pipeline lives there. The normal edges between the four
        // phases keep the sync point before `Interpret`, so commands queued during `Emit` (a freshly loaded behaviour, a despawn) are applied before
        // the interpreters run, and the sync points of the old single chain (a despawn or an inserted component from one system visible to the
        // next) stay exactly as they were.
        app.configure_sets(
            FixedUpdate,
            (
                GameplaySet::Emit,
                GameplaySet::Interpret,
                GameplaySet::Execute,
                GameplaySet::PostExecute,
            )
                .chain(),
        );
        app.configure_sets(
            FixedUpdate,
            (
                EmitSet::Game.in_set(GameplaySet::Emit),
                EmitSet::DirectActions.in_set(GameplaySet::Emit).after(EmitSet::Game),
                EmitSet::Dialogue
                    .in_set(GameplaySet::Emit)
                    .after(EmitSet::Game)
                    .after(EmitSet::DirectActions),
            ),
        );
        app.configure_sets(
            FixedUpdate,
            (
                GameStreamSet::World,
                GameStreamSet::Targeting,
                GameStreamSet::ActionBar,
                GameStreamSet::Interact,
                GameStreamSet::DelayedEvents,
                GameStreamSet::Backend,
                GameStreamSet::Stats,
            )
                .chain()
                .in_set(EmitSet::Game),
        );
        // The whitelist (plan, Approach 6): a tick that runs while the clock is held (the control tick of Phase 4b) moves nothing that is not
        // on the always-run list, so the groups with no always-run member carry the `SimActive` latch as a *set* condition (Bevy evaluates it
        // once per schedule run, at the first member's turn, which is exactly one tick). `Targeting`, `DirectActions` and `Dialogue` are mixed
        // groups: they get per-system conditions, never a set condition.
        app.configure_sets(
            FixedUpdate,
            (
                GameStreamSet::World,
                GameStreamSet::ActionBar,
                GameStreamSet::Interact,
                GameStreamSet::DelayedEvents,
                GameStreamSet::Stats,
            )
                // Distributive: each set carries its own copy of the condition (a plain `run_if` on a tuple hangs one condition on an anonymous
                // set around all of them, which is the same behaviour but invisible to the schedule tests).
                .distributive_run_if(crate::runtime::sim_tick::sim_active),
        );
    }
}
