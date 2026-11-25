//! `SimTick`: the number of fixed ticks the simulation has run (`planning/features/gameplay_fixed_tick_pipeline.md`, Phase 1).
//!
//! It is a stamp, not a clock. Timers keep counting seconds with the constant tick length
//! ([`crate::capabilities::physics::FIXED_DT`]); `SimTick` is for tagging things with the tick they happened on (latched
//! inputs, logs, the determinism harness's state hashes, replay). Fixed-tick systems read `Res<Time>::delta_secs()` or this
//! counter, **never `Time<Fixed>::elapsed()`** (it diverges from `Time<Virtual>::elapsed()` by the overstep).
//!
//! It advances in `FixedFirst`, the first thing of every tick, so every system of tick `n` sees `SimTick(n)`; the first tick
//! of a run is tick 1. A frame with no tick leaves it unchanged, a frame with two ticks advances it by two, and a held clock
//! (which runs zero ticks) freezes it. The pause control tick of a later phase advances it only when the tick is active.
//!
//! [`SimActive`] is the per-tick latch of "the simulation is running" (Phase 4a): written once in `FixedFirst`, before
//! `advance_sim_tick`, and read through [`sim_active`] / `resource_equals`, never live. A held clock runs zero ticks today, so the
//! latch is always `true` in a real tick; it exists so the control tick of Phase 4b (a tick that runs while the clock is held)
//! can gate everything that must not move.

use bevy::prelude::*;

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

/// Inserts [`SimTick`] and advances it in `FixedFirst`.
pub struct SimTickPlugin;

impl Plugin for SimTickPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimTick>()
            .init_resource::<SimActive>()
            .add_systems(FixedFirst, (latch_sim_active, advance_sim_tick.run_if(resource_equals(SimActive(true)))).chain());
    }
}
