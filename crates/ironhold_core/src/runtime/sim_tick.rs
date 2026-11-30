//! `SimTick`: the number of fixed ticks the simulation has run (`planning/features/gameplay_fixed_tick_pipeline.md`, Phase 1).
//!
//! It is a stamp, not a clock. Timers keep counting seconds with the constant tick length
//! ([`crate::capabilities::physics::FIXED_DT`]); `SimTick` is for tagging things with the tick they happened on (latched
//! inputs, logs, the determinism harness's state hashes, replay). Fixed-tick systems read `Res<Time>::delta_secs()` or this
//! counter, **never `Time<Fixed>::elapsed()`** (it diverges from `Time<Virtual>::elapsed()` by the overstep).
//!
//! It advances in `FixedFirst`, the first thing of every tick, so every system of tick `n` sees `SimTick(n)`; the first tick
//! of a run is tick 1. A frame with no tick leaves it unchanged, a frame with two ticks advances it by two, and a held clock
//! freezes it: the control tick (Phase 4b) runs a tick that is not active and advances nothing.
//!
//! [`SimActive`] is the per-tick latch of "the simulation is running" (Phase 4a): written once in `FixedFirst`, before
//! `advance_sim_tick`, and read through [`sim_active`] / `resource_equals`, never live. A held clock runs zero normal ticks, so the
//! latch is `true` in every normal tick and `false` in the control tick ([`control_tick_system`], Phase 4b), which gates everything that must not move.

use bevy::prelude::*;
use bevy::app::FixedMain;

use crate::runtime::sim_clock::SimClock;

/// Whether this tick is an active simulation tick: the clock is running and `Time<Virtual>` is not paused. Latched once per tick in
/// `FixedFirst` ([`latch_sim_active`]); defaults to `true` so a minimal test app that never pauses still ticks.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimActive(pub bool);

impl Default for SimActive {
    fn default() -> Self {
        SimActive(true)
    }
}

/// Run condition: this tick is active (the latch, not a live read of the clock).
pub fn sim_active(active: Res<SimActive>) -> bool {
    active.0
}

/// Writes [`SimActive`] for this tick. Runs first in `FixedFirst`, before [`advance_sim_tick`]. Missing resources read as running
/// (a minimal test app without a `SimClock` or a time plugin never pauses).
pub fn latch_sim_active(
    clock: Option<Res<SimClock>>,
    virtual_time: Option<Res<Time<Virtual>>>,
    mut active: ResMut<SimActive>,
) {
    let running = clock.is_none_or(|c| c.is_running()) && !virtual_time.is_some_and(|t| t.is_paused());
    if active.0 != running {
        active.0 = running;
    }
}

/// Fixed ticks run so far. `SimTick(0)` before the first tick.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimTick(pub u64);

/// Advances [`SimTick`] by one. Runs first in every active fixed tick (right after [`latch_sim_active`]).
pub fn advance_sim_tick(mut tick: ResMut<SimTick>) {
    tick.0 += 1;
}

/// The clock is held: `SimClock` says stopped, or `Time<Virtual>` is paused. A **live** read, the control tick's trigger (never the latch, which is
/// written inside the tick). Engine plumbing: an allowed exception to "gameplay never reads `Time<Virtual>::is_paused()`". A missing clock or
/// time resource reads as running (a minimal test app).
pub fn sim_held(world: &World) -> bool {
    let stopped = world.get_resource::<SimClock>().is_some_and(|c| !c.is_running());
    let paused = world.get_resource::<Time<Virtual>>().is_some_and(|t| t.is_paused());
    stopped || paused
}

/// The control tick (fixed-tick plan, Phase 4b): **one `FixedMain` run per rendered frame while the clock is held**, so the always-run row
/// (`target_auto_clear`, `resolve_pending_behaviors`, the dialogue sim half) keeps working while the normal loop runs no tick. Runs in
/// `BeforeFixedMainLoop`, last of the capture layer (`CaptureSet::Control`), so a Resume click captured this frame is processed this frame.
/// `run_schedule(FixedMain)` runs the same systems the loop does, with the generic `Time` still `Time<Virtual>` (delta 0 while paused);
/// every sim-only group sits behind the `SimActive` latch, which is `false` here, and `SimTick` does not advance. A frame where the hold was just
/// taken (clock stopped, `Time<Virtual>` not yet paused) runs this **and** the normal ticks: correct, each tick latches on its own.
pub fn control_tick_system(world: &mut World) {
    if sim_held(world) {
        world.run_schedule(FixedMain);
    }
}

/// The payload rule (fixed-tick plan, Phase 4c, Approach 3): **a payload is pushed in capture together with its event, consumed by whoever
/// handles that event in the tick, and every leftover is cleared at the end of every tick's `Execute`.** Capture writes only before a frame's first
/// tick, so the first tick (a control tick included) after capture reads the events and the payloads, and nothing outlives it: a rule-owned event,
/// a dropped event, an event no rule binds and a keyboard-triggered `JoinPlayer` all leave nothing behind for a later click to inherit.
/// Clears the bag menu's quantities and the pad that triggered a hot join (`PendingJoinGamepad`, which replaces the old reset at the top of
/// `unclaimed_gamepad_trigger_system`; capture takes no new join while it is set, so one join is served per tick window). The assign-mode
/// handoffs are cleared by `default_panel_actions_system` itself, the same way. Runs last in `GameplaySet::Execute`.
pub fn clear_tick_payloads_system(
    mut inventory_ui: ResMut<crate::capabilities::inventory::LoadedInventoryUi>,
    mut join_pad: ResMut<crate::runtime::scene_manager::PendingJoinGamepad>,
) {
    // Checked through the shared borrow so a tick with nothing to clear does not mark the resources changed.
    if !inventory_ui.menu_action.is_empty() {
        inventory_ui.menu_action.clear();
    }
    if join_pad.0.is_some() {
        join_pad.0 = None;
    }
}

/// Inserts [`SimTick`] and advances it in `FixedFirst`, and runs the control tick.
pub struct SimTickPlugin;

impl Plugin for SimTickPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimTick>()
            .init_resource::<SimActive>()
            .add_systems(FixedFirst, (latch_sim_active, advance_sim_tick.run_if(resource_equals(SimActive(true)))).chain())
            .add_systems(RunFixedMainLoop, control_tick_system.in_set(crate::runtime::schedule::CaptureSet::Control));
    }
}
